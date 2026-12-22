use base64::Engine as _;
use futures::Stream;
use futures::StreamExt as _;
use futures::TryStreamExt as _;
use server_fn::ServerFnError;
use server_fn::codec::TextStream;
use terrazzo_pty::OpenProcessError;
use terrazzo_pty::lease::LeaseItem;
use tonic::Status;
use tracing::debug;

use crate::api::shared::terminal_schema::RegisterTerminalMode;
use crate::api::shared::terminal_schema::STREAMING_WINDOW_SIZE;
use crate::api::shared::terminal_schema::TerminalDef;
use crate::api::shared::terminal_schema::TerminalSnapshot;
use crate::backend::client_service::remote_fn_service;
use crate::backend::throttling_stream::ThrottleProcessOutput;
use crate::metrics::backend::MeteredStream as _;
use crate::metrics::backend::gauge;
use crate::processes;
use crate::processes::get_processes;
use crate::terminal::api::LeaseMessage;
use crate::utils::ndjson_utils::serialize_line;

pub async fn stream(
    mode: RegisterTerminalMode,
    terminal_def: TerminalDef,
) -> Result<TextStream, ServerFnError> {
    let remote = terminal_def.address.via.clone();
    debug!(%remote, "Calling stream()");
    let stream = STREAM_FN.call(remote, (mode, terminal_def)).await?;
    let stream = stream.map_ok(|item| {
        serialize_line(&item).unwrap_or_else(|error| {
            serialize_line(&LeaseMessage::Error(error.to_string()))
                .expect("serializing a string cannot fail")
        })
    });
    let stream = stream.map_err(Into::into).meter(gauge!(TerminalStreams));
    Ok(TextStream::new(stream))
}

remote_fn_service::streaming::declare_remote_fn!(
    STREAM_FN,
    "terminal.stream",
    (RegisterTerminalMode, TerminalDef),
    LeaseMessage,
    |server, (mode, terminal_def)| {
        let server = server.to_owned();
        let terminal_id = terminal_def.address.id.clone();
        let create = mode == RegisterTerminalMode::Create;
        let base_path = terminal_def.base_path.clone();
        let process_terminal_id = terminal_id.clone();
        let stream = processes::stream::open_stream(terminal_def, create, move |_| async move {
            if !create {
                return Err(OpenProcessError::NotFound);
            }
            let server_config = &server.config().server;
            let shell = {
                let config = server_config.borrow();
                startup_shell(
                    // TODO: instead, pass the entire config which is cheap to clone (it is an Arc) and this way there is only one parameter to pass for the whole config
                    config.terminal.shell.clone(),
                    config.terminal.cd_command.as_deref(),
                    base_path.as_deref(),
                )
            };
            processes::persistence::open(&process_terminal_id, shell).await
        });
        let stream = {
            let terminal_id = terminal_id.clone();
            async move {
                match stream.await {
                    Ok(mut stream) => {
                        let process = get_processes()
                            .get(&terminal_id)
                            .ok_or_else(|| Status::not_found("ProcessGone"))?
                            .entry
                            .process_id;
                        let snapshot = if create {
                            stream.restore_snapshot()
                        } else {
                            None
                        };
                        let snapshot = snapshot.map(|snapshot| TerminalSnapshot {
                            process,
                            position: snapshot.position,
                            data: String::from_utf8(snapshot.data.to_vec())
                                .expect("snapshot is UTF-8"),
                        });
                        Ok((
                            ThrottleProcessOutput::new(terminal_id, stream),
                            LeaseMessage::Init {
                                process,
                                capacity: STREAMING_WINDOW_SIZE,
                                snapshot,
                            },
                        ))
                    }
                    Err(error) => Err(Status::internal(error.to_string())),
                }
            }
        };

        use futures::future::ready;
        use futures::stream::once;
        let stream = async move {
            let (stream, init) = stream.await?;
            let stream = stream.inspect(move |next| {
                if let LeaseItem::EOS = next {
                    let _removed = get_processes().remove(&terminal_id);
                    processes::persistence::save();
                }
            });
            let stream = stream.map(LeaseMessage::from);
            Ok(once(ready(init)).chain(stream).map(Ok))
        };

        let stream = helpers::is_future_stream(stream);
        let stream = once(stream).try_flatten();
        let stream = helpers::is_message_stream(stream);

        return stream;
    }
);

/// Helpers to make types more obvious
mod helpers {
    use super::*;

    pub fn is_future_stream<F, S>(future_stream: F) -> F
    where
        F: Future<Output = Result<S, Status>>,
        S: Stream<Item = Result<LeaseMessage, Status>>,
    {
        future_stream
    }

    pub fn is_message_stream<S>(message_stream: S) -> S
    where
        S: Stream<Item = Result<LeaseMessage, Status>>,
    {
        message_stream
    }
}

impl From<LeaseItem> for LeaseMessage {
    fn from(item: LeaseItem) -> Self {
        match item {
            LeaseItem::Data(data) => {
                let position = data.position;
                match String::from_utf8(Vec::from(data.bytes)) {
                    Ok(data) => Self::Utf8 { position, data },
                    Err(error) => Self::Base64 {
                        position,
                        data: base64::engine::general_purpose::STANDARD.encode(error.into_bytes()),
                    },
                }
            }
            LeaseItem::EOS => Self::Eos,
            LeaseItem::Error(error) => Self::Error(error.to_string()),
        }
    }
}

/// Run the configured directory command before the interactive shell, once per PTY.
fn startup_shell(
    shell: Option<String>,
    cd: Option<&str>,
    base_path: Option<&str>,
) -> Option<String> {
    let Some(base_path) = base_path else {
        return shell;
    };
    let path = format!("'{}'", base_path.replace('\'', "'\"'\"'"));
    let command = cd.unwrap_or("cd -- {path}").replace("{path}", &path);
    let shell = shell.unwrap_or_else(|| "exec \"${SHELL:-/bin/bash}\" -i".into());
    Some(format!("{command} && {{ {shell}\n}}"))
}

#[cfg(test)]
mod tests {
    use super::startup_shell;

    #[test]
    fn ordinary_terminals_keep_their_shell() {
        assert_eq!(startup_shell(None, None, None), None);
        assert_eq!(
            startup_shell(Some("custom".into()), None, None),
            Some("custom".into())
        );
    }

    #[test]
    fn editor_shell_starts_in_the_literal_directory() {
        let path =
            std::env::temp_dir().join(format!("editor's $(printf WRONG) {}", uuid::Uuid::new_v4()));
        std::fs::create_dir(&path).unwrap();
        let shell = startup_shell(
            Some("printf '%s' \"$PWD\"".into()),
            None,
            Some(path.to_str().unwrap()),
        )
        .unwrap();
        let output = std::process::Command::new("/bin/bash")
            .arg("-lc")
            .arg(shell)
            .output()
            .unwrap();
        let expected = path.canonicalize().unwrap();
        let actual = String::from_utf8(output.stdout.clone()).unwrap();
        let actual = std::fs::canonicalize(actual).unwrap();
        std::fs::remove_dir(&path).unwrap();
        assert!(output.status.success(), "{:?}", output);
        // macOS may canonicalize /var to /private/var in shell startup.
        assert_eq!(actual, expected);
    }

    #[test]
    fn editor_path_is_quoted_and_template_is_used() {
        assert_eq!(
            startup_shell(
                Some("exec /bin/bash -i".into()),
                Some("builtin cd -- {path}"),
                Some("/a'b $(whoami)")
            ),
            Some("builtin cd -- '/a'\"'\"'b $(whoami)' && { exec /bin/bash -i\n}".into()),
        );
    }
}
