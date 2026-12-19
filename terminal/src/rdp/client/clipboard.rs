use std::collections::VecDeque;

use futures::StreamExt as _;
use futures::channel::mpsc;
use ironrdp::cliprdr::CliprdrClient;
use ironrdp::cliprdr::backend::CliprdrBackend;
use ironrdp::cliprdr::pdu::ClipboardFormat;
use ironrdp::cliprdr::pdu::ClipboardFormatId;
use ironrdp::cliprdr::pdu::ClipboardGeneralCapabilityFlags;
use ironrdp::cliprdr::pdu::FileContentsRequest;
use ironrdp::cliprdr::pdu::FileContentsResponse;
use ironrdp::cliprdr::pdu::FormatDataRequest;
use ironrdp::cliprdr::pdu::FormatDataResponse;
use ironrdp::cliprdr::pdu::LockDataId;
use ironrdp::cliprdr::pdu::OwnedFormatDataResponse;
use ironrdp::session::ActiveStage;
use ironrdp::session::ActiveStageOutput;
use web_sys::HtmlCanvasElement;

use super::RdpClientPtr;

/// Text-only CLIPRDR bridge; browser APIs stay outside the Send backend.
pub(super) struct Clipboard {
    sender: mpsc::UnboundedSender<Event>,
    receiver: mpsc::UnboundedReceiver<Event>,
    ready: bool,
    local_text: String,
    pending: VecDeque<(String, bool)>,
    current: Option<Paste>,
    offers: VecDeque<bool>,
    canvas: HtmlCanvasElement,
    client: RdpClientPtr,
}

struct Paste {
    shift: bool,
    accepted: bool,
    served: bool,
}

pub(super) enum Event {
    Initialize,
    Ready,
    Formats(bool),
    Accepted(bool),
    Request(ClipboardFormatId),
    Response(OwnedFormatDataResponse),
    NextPaste,
}

impl Clipboard {
    pub(super) fn new(canvas: HtmlCanvasElement, client: RdpClientPtr) -> (Self, CliprdrClient) {
        let (sender, receiver) = mpsc::unbounded();
        let backend = Backend {
            sender: sender.clone(),
        };
        (
            Self {
                sender,
                receiver,
                ready: false,
                local_text: String::new(),
                pending: VecDeque::new(),
                current: None,
                offers: VecDeque::new(),
                canvas,
                client,
            },
            CliprdrClient::new(Box::new(backend)),
        )
    }

    pub(super) async fn next(&mut self) -> Event {
        self.receiver
            .next()
            .await
            .expect("clipboard owns its sender")
    }

    /// Advertises local text before triggering the remote application's paste shortcut.
    pub(super) fn paste(
        &mut self,
        stage: &mut ActiveStage,
        text: String,
        shift: bool,
    ) -> Result<Vec<ActiveStageOutput>, String> {
        if stage.get_svc_processor::<CliprdrClient>().is_none() {
            self.client.clipboard_error.set(Some(
                "The server did not enable clipboard redirection.".into(),
            ));
            return Ok(Vec::new());
        }
        self.client.clipboard_error.set(None);
        self.pending.push_back((text, shift));
        self.start_paste(stage)
    }

    /// Returns protocol responses and, after format acceptance, the requested paste shortcut.
    pub(super) fn process(
        &mut self,
        stage: &mut ActiveStage,
        event: Event,
    ) -> Result<(Vec<ActiveStageOutput>, Option<bool>), String> {
        let Some(channel) = stage.get_svc_processor_mut::<CliprdrClient>() else {
            self.client.clipboard_error.set(Some(
                "The server did not enable clipboard redirection.".into(),
            ));
            return Ok((Vec::new(), None));
        };
        let mut shortcut = None;
        let messages = match event {
            Event::Initialize => {
                self.offers.push_back(false);
                Some(channel.initiate_copy(&[]))
            }
            Event::Ready => {
                self.ready = true;
                let _ = self.sender.unbounded_send(Event::NextPaste);
                None
            }
            Event::Formats(true) if self.current.is_none() => {
                self.client.clipboard_text.set(None);
                Some(channel.initiate_paste(ClipboardFormatId::CF_UNICODETEXT))
            }
            Event::Formats(_) => {
                self.client.clipboard_text.set(None);
                None
            }
            Event::Accepted(ok) => {
                if self.offers.pop_front() == Some(true) {
                    if let Some(paste) = self.current.as_mut() {
                        if ok {
                            paste.accepted = true;
                            shortcut = Some(paste.shift);
                        } else {
                            self.client
                                .clipboard_error
                                .set(Some("The server rejected the clipboard text.".into()));
                            self.current = None;
                        }
                    }
                    self.finish_paste();
                }
                None
            }
            Event::Request(format) => {
                let response = if format == ClipboardFormatId::CF_UNICODETEXT {
                    if let Some(paste) = self.current.as_mut() {
                        paste.served = true;
                    }
                    FormatDataResponse::new_unicode_string(&windows_newlines(&self.local_text))
                } else {
                    FormatDataResponse::new_error()
                };
                self.finish_paste();
                Some(
                    stage
                        .get_svc_processor_mut::<CliprdrClient>()
                        .expect("checked channel")
                        .submit_format_data(response),
                )
            }
            Event::Response(response) => {
                if !response.is_error() {
                    match response.to_unicode_string() {
                        Ok(text) => {
                            self.client.clipboard_text.set(Some(text));
                            if self.canvas.matches(":focus").unwrap_or(false) {
                                self.client.copy_remote_text();
                            }
                        }
                        Err(_) => self.client.clipboard_error.set(Some(
                            "The remote clipboard did not contain valid Unicode text.".into(),
                        )),
                    }
                }
                None
            }
            Event::NextPaste => return self.start_paste(stage).map(|outputs| (outputs, None)),
        };
        let outputs = match messages {
            Some(messages) => {
                let messages = messages.map_err(|error| error.to_string())?;
                vec![ActiveStageOutput::ResponseFrame(
                    stage
                        .process_svc_processor_messages(messages)
                        .map_err(|error| error.to_string())?,
                )]
            }
            None => Vec::new(),
        };
        Ok((outputs, shortcut))
    }

    fn start_paste(&mut self, stage: &mut ActiveStage) -> Result<Vec<ActiveStageOutput>, String> {
        if !self.ready || self.current.is_some() {
            return Ok(Vec::new());
        }
        let Some((text, shift)) = self.pending.pop_front() else {
            return Ok(Vec::new());
        };
        let Some(channel) = stage.get_svc_processor_mut::<CliprdrClient>() else {
            return Ok(Vec::new());
        };
        self.local_text = text;
        self.current = Some(Paste {
            shift,
            accepted: false,
            served: false,
        });
        self.offers.push_back(true);
        let messages = channel
            .initiate_copy(&[ClipboardFormat::new(ClipboardFormatId::CF_UNICODETEXT)])
            .map_err(|error| error.to_string())?;
        Ok(vec![ActiveStageOutput::ResponseFrame(
            stage
                .process_svc_processor_messages(messages)
                .map_err(|error| error.to_string())?,
        )])
    }

    fn finish_paste(&mut self) {
        if self
            .current
            .as_ref()
            .is_some_and(|paste| paste.accepted && paste.served)
        {
            self.current = None;
        }
        if self.current.is_none() {
            let _ = self.sender.unbounded_send(Event::NextPaste);
        }
    }
}

#[derive(Debug)]
struct Backend {
    sender: mpsc::UnboundedSender<Event>,
}

ironrdp::core::impl_as_any!(Backend);

impl CliprdrBackend for Backend {
    fn temporary_directory(&self) -> &str {
        "."
    }
    fn client_capabilities(&self) -> ClipboardGeneralCapabilityFlags {
        ClipboardGeneralCapabilityFlags::empty()
    }
    #[cfg(target_arch = "wasm32")]
    fn now_ms(&self) -> u64 {
        web_sys::window()
            .and_then(|window| window.performance())
            .map_or(0, |performance| performance.now() as u64)
    }

    fn on_ready(&mut self) {
        self.send(Event::Ready);
    }
    fn on_request_format_list(&mut self) {
        self.send(Event::Initialize);
    }
    fn on_process_negotiated_capabilities(&mut self, _: ClipboardGeneralCapabilityFlags) {}
    fn on_remote_copy(&mut self, formats: &[ClipboardFormat]) {
        self.send(Event::Formats(
            formats
                .iter()
                .any(|format| format.id == ClipboardFormatId::CF_UNICODETEXT),
        ));
    }
    fn on_format_list_response(&mut self, ok: bool) {
        self.send(Event::Accepted(ok));
    }
    fn on_format_data_request(&mut self, request: FormatDataRequest) {
        self.send(Event::Request(request.format));
    }
    fn on_format_data_response(&mut self, response: FormatDataResponse<'_>) {
        self.send(Event::Response(if response.is_error() {
            FormatDataResponse::new_error()
        } else {
            FormatDataResponse::new_data(response.data().to_vec())
        }));
    }
    fn on_file_contents_request(&mut self, _: FileContentsRequest) {}
    fn on_file_contents_response(&mut self, _: FileContentsResponse<'_>) {}
    fn on_lock(&mut self, _: LockDataId) {}
    fn on_unlock(&mut self, _: LockDataId) {}
}

impl Backend {
    fn send(&self, event: Event) {
        let _ = self.sender.unbounded_send(event);
    }
}

fn windows_newlines(text: &str) -> String {
    text.replace("\r\n", "\n").replace('\n', "\r\n")
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn unicode_clipboard_roundtrip_preserves_text_and_normalizes_newlines() {
        let text = "Grüße 👋\n第二行\r\n";
        let response = FormatDataResponse::new_unicode_string(&windows_newlines(text));
        assert_eq!(
            response.to_unicode_string().unwrap(),
            "Grüße 👋\r\n第二行\r\n"
        );
        assert_eq!(
            windows_newlines(&windows_newlines(text)),
            windows_newlines(text)
        );
    }

    #[test]
    fn backend_requests_only_unicode_text_and_preserves_failed_responses() {
        let (sender, mut receiver) = mpsc::unbounded();
        let mut backend = Backend { sender };
        backend.on_remote_copy(&[ClipboardFormat::new(ClipboardFormatId::CF_UNICODETEXT)]);
        assert!(matches!(receiver.try_recv().unwrap(), Event::Formats(true)));
        backend.on_remote_copy(&[]);
        assert!(matches!(
            receiver.try_recv().unwrap(),
            Event::Formats(false)
        ));
        backend.on_format_data_response(FormatDataResponse::new_error());
        let Event::Response(response) = receiver.try_recv().unwrap() else {
            panic!("expected data response")
        };
        assert!(response.is_error());
    }
}
