use std::io::Cursor;
use std::io::ErrorKind;
use std::marker::PhantomData;
use std::pin::Pin;
use std::task::Context;
use std::task::Poll;
use std::task::ready;
use std::time::Duration;

use axum::http::Request;
use axum::http::uri::Scheme;
use axum_server::accept::Accept;
use futures::FutureExt as _;
use pin_project::pin_project;
use tokio::io::AsyncRead as _;
use tokio::io::ReadBuf;
use tokio::net::TcpStream;
use tokio::net::tcp::OwnedReadHalf;
use tokio::net::tcp::OwnedWriteHalf;
use tower::Service;
use tracing::trace;
use tracing::warn;
use trz_gateway_common::is_global::IsGlobal;

const HANDSHAKE_TIMEOUT: Duration = Duration::from_secs(1);

/// Transport facts captured from the accepted connection, before HTTP headers are parsed.
#[derive(Clone, Debug, Eq, PartialEq)]
pub struct HttpConnectionInfo {
    pub scheme: Scheme,
    pub is_localhost: bool,
}

#[derive(Clone)]
pub struct AddHttpConnectionInfo<S> {
    service: S,
    connection_info: HttpConnectionInfo,
}

impl<S, B> Service<Request<B>> for AddHttpConnectionInfo<S>
where
    S: Service<Request<B>>,
{
    type Response = S::Response;
    type Error = S::Error;
    type Future = S::Future;

    fn poll_ready(&mut self, context: &mut Context<'_>) -> Poll<Result<(), Self::Error>> {
        self.service.poll_ready(context)
    }

    fn call(&mut self, mut request: Request<B>) -> Self::Future {
        request
            .extensions_mut()
            .insert(self.connection_info.clone());
        self.service.call(request)
    }
}

/// The TLS acceptor may wrap its service to attach TLS connection metadata.
#[derive(Clone)]
pub enum TlsOrPlaintextService<T, P> {
    Tls(T),
    Plaintext(P),
}

impl<T, P, B> Service<Request<B>> for TlsOrPlaintextService<T, P>
where
    T: Service<Request<B>>,
    P: Service<Request<B>, Response = T::Response, Error = T::Error>,
{
    type Response = T::Response;
    type Error = T::Error;
    type Future = futures::future::Either<T::Future, P::Future>;

    fn poll_ready(&mut self, context: &mut Context<'_>) -> Poll<Result<(), Self::Error>> {
        match self {
            Self::Tls(service) => service.poll_ready(context),
            Self::Plaintext(service) => service.poll_ready(context),
        }
    }

    fn call(&mut self, request: Request<B>) -> Self::Future {
        match self {
            Self::Tls(service) => futures::future::Either::Left(service.call(request)),
            Self::Plaintext(service) => futures::future::Either::Right(service.call(request)),
        }
    }
}

pub struct HttpOrHttps<HOOKS, TLS, PLAIN> {
    tls: TLS,
    plaintext: PLAIN,
    _hooks: PhantomData<HOOKS>,
}

impl<HOOKS, TLS, PLAIN> HttpOrHttps<HOOKS, TLS, PLAIN> {
    pub fn new(tls: TLS, plaintext: PLAIN) -> Self {
        Self {
            tls,
            plaintext,
            _hooks: PhantomData,
        }
    }
}

impl<HOOKS, TLS: Clone, PLAIN: Clone> Clone for HttpOrHttps<HOOKS, TLS, PLAIN> {
    fn clone(&self) -> Self {
        Self {
            tls: self.tls.clone(),
            plaintext: self.plaintext.clone(),
            _hooks: PhantomData,
        }
    }
}

pub trait HttpOrHttpsHooks: IsGlobal + Unpin {
    type OnPending: Default + IsGlobal;
    type OnHttp: Default + IsGlobal;
    type OnHttps: Default + IsGlobal;
}

impl HttpOrHttpsHooks for () {
    type OnPending = ();
    type OnHttp = ();
    type OnHttps = ();
}

impl<H, T, P, S> Accept<TcpStream, S> for HttpOrHttps<H, T, P>
where
    H: HttpOrHttpsHooks,
    T: Accept<PeekStream, S> + Clone + Unpin,
    P: Accept<PeekStream, S> + Clone + Unpin,
    S: Unpin,
{
    type Service = AddHttpConnectionInfo<TlsOrPlaintextService<T::Service, P::Service>>;
    type Stream = TlsOrPlaintextStream<
        H,
        <T as Accept<PeekStream, S>>::Stream,
        <P as Accept<PeekStream, S>>::Stream,
    >;
    type Future = FuturePeekStream<H, T, P, S>;

    fn accept(&self, stream: TcpStream, service: S) -> Self::Future {
        FuturePeekStream(FuturePeekStreamImpl::Header {
            stream,
            service,
            buffer: Default::default(),
            pos: 0,
            accept: self.clone(),
            timeout: Box::pin(tokio::time::sleep(HANDSHAKE_TIMEOUT)),
        })
    }
}

pub struct FuturePeekStream<H, T, P, S>(FuturePeekStreamImpl<H, T, P, S>)
where
    H: HttpOrHttpsHooks,
    T: Accept<PeekStream, S>,
    P: Accept<PeekStream, S>;

#[derive(Default)]
enum FuturePeekStreamImpl<H, T, P, S>
where
    H: HttpOrHttpsHooks,
    T: Accept<PeekStream, S>,
    P: Accept<PeekStream, S>,
{
    Header {
        stream: TcpStream,
        service: S,
        buffer: StreamHeader,
        pos: usize,
        accept: HttpOrHttps<H, T, P>,
        timeout: Pin<Box<tokio::time::Sleep>>,
    },

    AcceptTls {
        future: Pin<Box<T::Future>>,
        is_localhost: bool,
    },

    AcceptPlaintext {
        future: Pin<Box<P::Future>>,
        is_localhost: bool,
    },

    #[default]
    Undefined,
}

type StreamHeader = [u8; 11];

impl<H, T, P, S> Future for FuturePeekStream<H, T, P, S>
where
    H: HttpOrHttpsHooks,
    T: Accept<PeekStream, S> + Unpin,
    P: Accept<PeekStream, S> + Unpin,
    S: Unpin,
{
    type Output = std::io::Result<(
        TlsOrPlaintextStream<
            H,
            <T as Accept<PeekStream, S>>::Stream,
            <P as Accept<PeekStream, S>>::Stream,
        >,
        AddHttpConnectionInfo<TlsOrPlaintextService<T::Service, P::Service>>,
    )>;

    fn poll(mut self: Pin<&mut Self>, cx: &mut std::task::Context<'_>) -> Poll<Self::Output> {
        loop {
            match &mut self.0 {
                FuturePeekStreamImpl::Header {
                    stream,
                    buffer,
                    pos,
                    timeout,
                    ..
                } => {
                    trace!(pos, ?buffer, "Polling stream header");

                    match timeout.poll_unpin(cx) {
                        Poll::Ready(()) => {
                            let FuturePeekStreamImpl::Header { stream, .. } =
                                std::mem::take(&mut self.0)
                            else {
                                unreachable!()
                            };
                            stream.set_zero_linger()?;
                            return Err(std::io::Error::new(
                                ErrorKind::TimedOut,
                                "TLS handshake timed out",
                            ))
                            .into();
                        }
                        Poll::Pending => (),
                    }

                    let mut buf = ReadBuf::new(buffer);
                    buf.advance(*pos);
                    let old_pos = *pos;
                    ready!(Pin::new(stream).poll_read(cx, &mut buf))?;
                    *pos = buf.filled().len();
                    if *pos == old_pos {
                        warn!("Failed to read a TLS header");
                        return Err(std::io::Error::new(
                            ErrorKind::ConnectionAborted,
                            "Failed to read a TLS header",
                        ))
                        .into();
                    }
                    if *pos < buffer.len() {
                        trace!(pos, ?buffer, "Polling stream header: Continue");
                        continue;
                    }
                    trace!(pos, ?buffer, "Polling stream header: Buffer full");

                    let is_tls = buffer[..3] == [0x16, 0x3, 0x1] // TLS 1.0 record header
                        && buffer[5] == 1 // Client hello
                        && buffer[9..11] == [3, 3]; // TLS 1.2

                    let FuturePeekStreamImpl::Header {
                        stream,
                        service,
                        accept,
                        buffer,
                        ..
                    } = std::mem::take(&mut self.0)
                    else {
                        unreachable!()
                    };
                    let is_localhost = stream.peer_addr()?.ip().is_loopback();
                    stream.set_nodelay(true)?;
                    let (read, write) = stream.into_split();
                    let stream = PeekStream {
                        read,
                        write,
                        header: Cursor::new(buffer),
                    };
                    self.0 = if is_tls {
                        trace!("Polling TLS stream");
                        FuturePeekStreamImpl::AcceptTls {
                            future: Box::pin(accept.tls.accept(stream, service)),
                            is_localhost,
                        }
                    } else {
                        trace!("Polling Plaintext stream");
                        FuturePeekStreamImpl::AcceptPlaintext {
                            future: Box::pin(accept.plaintext.accept(stream, service)),
                            is_localhost,
                        }
                    }
                }
                FuturePeekStreamImpl::AcceptTls {
                    future,
                    is_localhost,
                } => {
                    let (stream, service) = ready!(future.poll_unpin(cx))?;
                    let service = AddHttpConnectionInfo {
                        service: TlsOrPlaintextService::Tls(service),
                        connection_info: HttpConnectionInfo {
                            scheme: Scheme::HTTPS,
                            is_localhost: *is_localhost,
                        },
                    };
                    return Poll::Ready(Ok((
                        TlsOrPlaintextStream::Tls(H::OnHttps::default(), stream),
                        service,
                    )));
                }
                FuturePeekStreamImpl::AcceptPlaintext {
                    future,
                    is_localhost,
                } => {
                    let (stream, service) = ready!(future.poll_unpin(cx))?;
                    let service = AddHttpConnectionInfo {
                        service: TlsOrPlaintextService::Plaintext(service),
                        connection_info: HttpConnectionInfo {
                            scheme: Scheme::HTTP,
                            is_localhost: *is_localhost,
                        },
                    };
                    return Poll::Ready(Ok((
                        TlsOrPlaintextStream::Plaintext(H::OnHttp::default(), stream),
                        service,
                    )));
                }
                FuturePeekStreamImpl::Undefined => unreachable!(),
            }
        }
    }
}

#[pin_project]
pub struct PeekStream {
    #[pin]
    read: OwnedReadHalf,
    #[pin]
    write: OwnedWriteHalf,
    #[pin]
    header: Cursor<StreamHeader>,
}

impl PeekStream {
    pub(crate) fn peer_addr(&self) -> std::io::Result<std::net::SocketAddr> {
        self.read.peer_addr()
    }
}

impl tokio::io::AsyncRead for PeekStream {
    fn poll_read(
        self: Pin<&mut Self>,
        cx: &mut std::task::Context<'_>,
        buf: &mut ReadBuf<'_>,
    ) -> Poll<std::io::Result<()>> {
        let this = self.project();
        let () = ready!(this.header.poll_read(cx, buf))?;
        let () = ready!(this.read.poll_read(cx, buf))?;
        Poll::Ready(Ok(()))
    }
}

impl tokio::io::AsyncWrite for PeekStream {
    fn poll_write(
        self: Pin<&mut Self>,
        cx: &mut std::task::Context<'_>,
        buf: &[u8],
    ) -> Poll<Result<usize, std::io::Error>> {
        self.project().write.poll_write(cx, buf)
    }

    fn poll_flush(
        self: Pin<&mut Self>,
        cx: &mut std::task::Context<'_>,
    ) -> Poll<Result<(), std::io::Error>> {
        self.project().write.poll_flush(cx)
    }

    fn poll_shutdown(
        self: Pin<&mut Self>,
        cx: &mut std::task::Context<'_>,
    ) -> Poll<Result<(), std::io::Error>> {
        self.project().write.poll_shutdown(cx)
    }

    fn poll_write_vectored(
        self: Pin<&mut Self>,
        cx: &mut std::task::Context<'_>,
        bufs: &[std::io::IoSlice<'_>],
    ) -> Poll<Result<usize, std::io::Error>> {
        self.project().write.poll_write_vectored(cx, bufs)
    }

    fn is_write_vectored(&self) -> bool {
        self.write.is_write_vectored()
    }
}

#[pin_project(project = TlsOrPlaintextStreamProj)]
pub enum TlsOrPlaintextStream<HOOKS: HttpOrHttpsHooks, TLS, PLAIN> {
    Tls(HOOKS::OnHttps, #[pin] TLS),
    Plaintext(HOOKS::OnHttp, #[pin] PLAIN),
}

impl<H, T, P> tokio::io::AsyncRead for TlsOrPlaintextStream<H, T, P>
where
    H: HttpOrHttpsHooks,
    T: tokio::io::AsyncRead,
    P: tokio::io::AsyncRead,
{
    fn poll_read(
        self: Pin<&mut Self>,
        cx: &mut std::task::Context<'_>,
        buf: &mut ReadBuf<'_>,
    ) -> Poll<std::io::Result<()>> {
        match self.project() {
            TlsOrPlaintextStreamProj::Tls(_, s) => s.poll_read(cx, buf),
            TlsOrPlaintextStreamProj::Plaintext(_, s) => s.poll_read(cx, buf),
        }
    }
}
impl<H, T, P> tokio::io::AsyncWrite for TlsOrPlaintextStream<H, T, P>
where
    H: HttpOrHttpsHooks,
    T: tokio::io::AsyncWrite,
    P: tokio::io::AsyncWrite,
{
    fn poll_write(
        self: Pin<&mut Self>,
        cx: &mut std::task::Context<'_>,
        buf: &[u8],
    ) -> Poll<Result<usize, std::io::Error>> {
        match self.project() {
            TlsOrPlaintextStreamProj::Tls(_, s) => s.poll_write(cx, buf),
            TlsOrPlaintextStreamProj::Plaintext(_, s) => s.poll_write(cx, buf),
        }
    }

    fn poll_flush(
        self: Pin<&mut Self>,
        cx: &mut std::task::Context<'_>,
    ) -> Poll<Result<(), std::io::Error>> {
        match self.project() {
            TlsOrPlaintextStreamProj::Tls(_, s) => s.poll_flush(cx),
            TlsOrPlaintextStreamProj::Plaintext(_, s) => s.poll_flush(cx),
        }
    }

    fn poll_shutdown(
        self: Pin<&mut Self>,
        cx: &mut std::task::Context<'_>,
    ) -> Poll<Result<(), std::io::Error>> {
        match self.project() {
            TlsOrPlaintextStreamProj::Tls(_, s) => s.poll_shutdown(cx),
            TlsOrPlaintextStreamProj::Plaintext(_, s) => s.poll_shutdown(cx),
        }
    }

    fn poll_write_vectored(
        self: Pin<&mut Self>,
        cx: &mut std::task::Context<'_>,
        bufs: &[std::io::IoSlice<'_>],
    ) -> Poll<Result<usize, std::io::Error>> {
        match self.project() {
            TlsOrPlaintextStreamProj::Tls(_, s) => s.poll_write_vectored(cx, bufs),
            TlsOrPlaintextStreamProj::Plaintext(_, s) => s.poll_write_vectored(cx, bufs),
        }
    }

    fn is_write_vectored(&self) -> bool {
        match self {
            TlsOrPlaintextStream::Tls(_, s) => s.is_write_vectored(),
            TlsOrPlaintextStream::Plaintext(_, s) => s.is_write_vectored(),
        }
    }
}
