//! Private framed control channel and raw output transport for detached PTYs.
//!
use std::io;
use std::path::Path;
use std::pin::Pin;
use std::task::Context;
use std::task::Poll;
use std::time::Duration;

use futures::StreamExt as _;
use tokio::io::AsyncReadExt as _;
use tokio::io::AsyncWrite;
use tokio::io::AsyncWriteExt as _;
use tokio::net::UnixListener;
use tokio::net::UnixStream;
use tokio::sync::mpsc;
use tokio_util::io::ReaderStream;

use crate::OpenProcessError;
use crate::ProcessIO;
use crate::TailStream;
use crate::pty::OwnedWritePty;
use crate::pty::PtyError;
use crate::size::Size;

// TODO: use intention-revealing names
pub enum Input {
    Pty(OwnedWritePty),
    Socket(mpsc::UnboundedSender<Vec<u8>>),
}

impl Input {
    pub fn resize(&self, size: Size) -> Result<(), PtyError> {
        match self {
            Self::Pty(input) => input.resize(size),
            Self::Socket(tx) => {
                let size: libc::winsize = size.into();
                let mut frame = vec![1];
                frame.extend(size.ws_row.to_be_bytes());
                frame.extend(size.ws_col.to_be_bytes());
                let _ = tx.send(frame);
                Ok(())
            }
        }
    }

    pub fn close(&self) {
        if let Self::Socket(tx) = self {
            let _ = tx.send(vec![2]);
        }
    }
}

impl AsyncWrite for Input {
    fn poll_write(
        self: Pin<&mut Self>,
        cx: &mut Context<'_>,
        data: &[u8],
    ) -> Poll<io::Result<usize>> {
        match self.get_mut() {
            Self::Pty(input) => Pin::new(input).poll_write(cx, data),
            Self::Socket(tx) => {
                let mut frame = vec![0];
                // TODO: document the protoco: 1 is for resize, 0 is for data? How does the receiver know the length of the data frame?
                frame.extend(data);
                Poll::Ready(
                    tx.send(frame)
                        .map(|()| data.len())
                        .map_err(|_| io::ErrorKind::BrokenPipe.into()),
                )
            }
        }
    }

    fn poll_flush(self: Pin<&mut Self>, cx: &mut Context<'_>) -> Poll<io::Result<()>> {
        match self.get_mut() {
            Self::Pty(input) => Pin::new(input).poll_flush(cx),
            Self::Socket(_) => Poll::Ready(Ok(())),
        }
    }

    fn poll_shutdown(self: Pin<&mut Self>, cx: &mut Context<'_>) -> Poll<io::Result<()>> {
        match self.get_mut() {
            Self::Pty(input) => Pin::new(input).poll_shutdown(cx),
            Self::Socket(_) => Poll::Ready(Ok(())),
        }
    }
}

impl ProcessIO {
    pub async fn connect(path: &Path, scrollback: usize) -> Result<Self, OpenProcessError> {
        let socket = UnixStream::connect(path).await?;
        let (reader, mut writer) = socket.into_split();
        let (tx, mut rx) = mpsc::unbounded_channel::<Vec<u8>>();
        tokio::spawn(async move {
            while let Some(frame) = rx.recv().await {
                writer.write_u32(frame.len() as u32).await?;
                writer.write_all(&frame).await?;
            }
            Ok::<_, io::Error>(())
        });
        Ok(Self {
            input: Input::Socket(tx),
            output: TailStream::new(ReaderStream::new(reader), scrollback),
            child_process: None,
        })
    }

    /// Own the PTY until it exits, is closed, or has no parent for the TTL.
    // TODO: use intention-revealing names for arguments.
    pub async fn serve(
        path: &Path,
        ttl: Duration,
        scrollback: usize,
        shell: Option<String>,
    ) -> Result<(), OpenProcessError> {
        let listener = UnixListener::bind(path)?;
        use std::os::unix::fs::PermissionsExt as _;
        std::fs::set_permissions(path, std::fs::Permissions::from_mode(0o600))?;
        let _cleanup = scopeguard::guard(path, |path| {
            let _ = std::fs::remove_file(path);
        });
        let process = Self::open(None::<String>, scrollback, shell).await?;
        let (mut input, output) = process.split();
        loop {
            let Ok(connection) = tokio::time::timeout(ttl, listener.accept()).await else {
                return Ok(());
            };
            let (socket, _) = connection?;
            let (mut reader, mut writer) = socket.into_split();
            let mut output = output.0.clone();
            let send = async {
                while let Some(bytes) = output.next().await {
                    writer.write_all(&bytes?).await?;
                }
                Ok::<_, io::Error>(())
            };
            let receive = async {
                loop {
                    let length = reader.read_u32().await? as usize;
                    if length == 0 || length > 1024 * 1024 {
                        return Err(io::ErrorKind::InvalidData.into());
                    }
                    let mut frame = vec![0; length];
                    reader.read_exact(&mut frame).await?;
                    match frame[0] {
                        0 => input.write_all(&frame[1..]).await?,
                        1 if length == 5 => input
                            .0
                            .resize(Size::new(
                                u16::from_be_bytes([frame[1], frame[2]]),
                                u16::from_be_bytes([frame[3], frame[4]]),
                            ))
                            .map_err(io::Error::other)?,
                        2 => return Ok::<_, io::Error>(true),
                        _ => return Err(io::ErrorKind::InvalidData.into()),
                    }
                }
            };
            tokio::select! {
                result = send => { if result.is_ok() { return Ok(()); } },
                result = receive => { if matches!(result, Ok(true)) { return Ok(()); } },
            }
        }
    }
}
