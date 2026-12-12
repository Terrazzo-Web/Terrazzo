//! Private framed control channel and raw output transport for detached PTYs.
//!
//! Parent-to-background messages use a four-byte, big-endian unsigned length,
//! followed by that many bytes: a one-byte opcode and its payload. The length
//! includes the opcode but excludes the length prefix. Opcodes and payloads are:
//! - 0 (data): raw terminal input bytes (length minus one bytes).
//! - 1 (resize): two big-endian u16 values, rows then columns (length five).
//! - 2 (close): no payload (length one).
//!
//! The background-to-parent direction carries raw PTY output without framing.
//! Each connection replays the retained output before streaming new output.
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

const DATA_OPCODE: u8 = 0;
const RESIZE_OPCODE: u8 = 1;
const CLOSE_OPCODE: u8 = 2;

/// Routes terminal input directly to a PTY or through its background owner.
pub enum ProcessInputTransport {
    LocalPty(OwnedWritePty),
    BackgroundTerminal(mpsc::UnboundedSender<Vec<u8>>),
}

impl ProcessInputTransport {
    pub fn resize(&self, size: Size) -> Result<(), PtyError> {
        match self {
            Self::LocalPty(input) => input.resize(size),
            Self::BackgroundTerminal(control_frames_tx) => {
                let size: libc::winsize = size.into();
                let mut frame = vec![RESIZE_OPCODE];
                frame.extend(size.ws_row.to_be_bytes());
                frame.extend(size.ws_col.to_be_bytes());
                let _ = control_frames_tx.send(frame);
                Ok(())
            }
        }
    }

    pub fn close(&self) {
        if let Self::BackgroundTerminal(control_frames_tx) = self {
            let _ = control_frames_tx.send(vec![CLOSE_OPCODE]);
        }
    }
}

impl AsyncWrite for ProcessInputTransport {
    fn poll_write(
        self: Pin<&mut Self>,
        cx: &mut Context<'_>,
        data: &[u8],
    ) -> Poll<io::Result<usize>> {
        match self.get_mut() {
            Self::LocalPty(input) => Pin::new(input).poll_write(cx, data),
            Self::BackgroundTerminal(control_frames_tx) => {
                let mut frame = vec![DATA_OPCODE];
                frame.extend(data);
                Poll::Ready(
                    control_frames_tx
                        .send(frame)
                        .map(|()| data.len())
                        .map_err(|_| io::ErrorKind::BrokenPipe.into()),
                )
            }
        }
    }

    fn poll_flush(self: Pin<&mut Self>, cx: &mut Context<'_>) -> Poll<io::Result<()>> {
        match self.get_mut() {
            Self::LocalPty(input) => Pin::new(input).poll_flush(cx),
            Self::BackgroundTerminal(_) => Poll::Ready(Ok(())),
        }
    }

    fn poll_shutdown(self: Pin<&mut Self>, cx: &mut Context<'_>) -> Poll<io::Result<()>> {
        match self.get_mut() {
            Self::LocalPty(input) => Pin::new(input).poll_shutdown(cx),
            Self::BackgroundTerminal(_) => Poll::Ready(Ok(())),
        }
    }
}

impl ProcessIO {
    pub async fn connect(
        socket_path: &Path,
        output_buffer_capacity: usize,
    ) -> Result<Self, OpenProcessError> {
        let socket = UnixStream::connect(socket_path).await?;
        let (reader, mut writer) = socket.into_split();
        let (control_frames_tx, mut control_frames_rx) = mpsc::unbounded_channel::<Vec<u8>>();
        tokio::spawn(async move {
            while let Some(frame) = control_frames_rx.recv().await {
                writer.write_u32(frame.len() as u32).await?;
                writer.write_all(&frame).await?;
            }
            Ok::<_, io::Error>(())
        });
        Ok(Self {
            input: ProcessInputTransport::BackgroundTerminal(control_frames_tx),
            output: TailStream::new(ReaderStream::new(reader), output_buffer_capacity),
            child_process: None,
        })
    }

    /// Own the PTY until it exits, is closed, or has no parent for the disconnect timeout.
    pub async fn serve(
        socket_path: &Path,
        disconnect_timeout: Duration,
        output_buffer_capacity: usize,
        terminal_shell: Option<String>,
    ) -> Result<(), OpenProcessError> {
        let listener = UnixListener::bind(socket_path)?;
        use std::os::unix::fs::PermissionsExt as _;
        std::fs::set_permissions(socket_path, std::fs::Permissions::from_mode(0o600))?;
        let _cleanup = scopeguard::guard(socket_path, |socket_path| {
            let _ = std::fs::remove_file(socket_path);
        });
        let process = Self::open(None::<String>, output_buffer_capacity, terminal_shell).await?;
        let (mut input, output) = process.split();
        loop {
            let Ok(connection) = tokio::time::timeout(disconnect_timeout, listener.accept()).await
            else {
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
                        DATA_OPCODE => input.write_all(&frame[1..]).await?,
                        RESIZE_OPCODE if length == 5 => input
                            .0
                            .resize(Size::new(
                                u16::from_be_bytes([frame[1], frame[2]]),
                                u16::from_be_bytes([frame[3], frame[4]]),
                            ))
                            .map_err(io::Error::other)?,
                        CLOSE_OPCODE => return Ok::<_, io::Error>(true),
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
