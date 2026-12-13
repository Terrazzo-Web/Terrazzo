use std::collections::HashMap;
use std::sync::Arc;
use std::sync::Mutex;
use std::sync::OnceLock;
use std::time::Duration;

use base64::Engine as _;
use base64::prelude::BASE64_STANDARD;
use rustls::client::danger::HandshakeSignatureValid;
use rustls::client::danger::ServerCertVerified;
use rustls::client::danger::ServerCertVerifier;
use rustls::pki_types::CertificateDer;
use rustls::pki_types::ServerName;
use rustls::pki_types::UnixTime;
use tokio::io::AsyncRead;
use tokio::io::AsyncReadExt as _;
use tokio::io::AsyncWrite;
use tokio::io::AsyncWriteExt as _;
use tokio::net::TcpStream;
use tokio::sync::mpsc;
use tokio_rustls::TlsConnector;
use tokio_rustls::rustls;

use super::api::Event;
use super::api::OpenRequest;
use super::api::TransportCommand;
use crate::backend::client_service::remote_fn_service;
use crate::metrics::backend::MeteredStream as _;
use crate::metrics::backend::gauge;

trait Socket: AsyncRead + AsyncWrite + Unpin + Send {}
impl<T: AsyncRead + AsyncWrite + Unpin + Send> Socket for T {}

struct Session {
    commands: mpsc::Sender<TransportCommand>,
    events: Mutex<Option<mpsc::Receiver<Event>>>,
}

remote_fn_service::unary::declare_remote_fn!(
    OPEN,
    "rdp.open",
    OpenRequest,
    String,
    |_server, request: OpenRequest| async move {
        if request.host.trim().is_empty() || request.port == 0 {
            return Err(tonic::Status::invalid_argument("Invalid RDP destination"));
        }
        let tcp = tokio::time::timeout(
            Duration::from_secs(10),
            TcpStream::connect((request.host.as_str(), request.port)),
        )
        .await
        .map_err(|_| tonic::Status::deadline_exceeded("RDP TCP connection timed out"))?
        .map_err(|e| tonic::Status::unavailable(e.to_string()))?;
        tcp.set_nodelay(true)
            .map_err(|e| tonic::Status::internal(e.to_string()))?;
        let id = uuid::Uuid::new_v4().to_string();
        let (commands, rx) = mpsc::channel(64);
        let (tx, events) = mpsc::channel(32);
        sessions().lock().unwrap().insert(
            id.clone(),
            Arc::new(Session {
                commands,
                events: Mutex::new(Some(events)),
            }),
        );
        let task_id = id.clone();
        tokio::spawn(async move {
            let result = run(tcp, request, rx, tx.clone()).await;
            if let Err(error) = result {
                let _ = tx.send(Event::Error(error)).await;
            }
            let _ = tx.send(Event::Closed).await;
            sessions().lock().unwrap().remove(&task_id);
        });
        Ok::<_, tonic::Status>(id)
    }
);

remote_fn_service::unary::declare_remote_fn!(
    COMMAND,
    "rdp.command",
    (String, TransportCommand),
    (),
    |_server, (id, command): (String, TransportCommand)| async move {
        if matches!(&command, TransportCommand::Write(data) if data.len() > 2 * 1024 * 1024) {
            return Err(tonic::Status::resource_exhausted("RDP write too large"));
        }
        session(&id)?
            .commands
            .send(command)
            .await
            .map_err(|_| tonic::Status::not_found("RDP session closed"))
    }
);

remote_fn_service::streaming::declare_remote_fn!(
    STREAM,
    "rdp.stream",
    String,
    Event,
    |_server, id: String| {
        let result =
            session(&id).and_then(|session| {
                let rx =
                    session.events.lock().unwrap().take().ok_or_else(|| {
                        tonic::Status::already_exists("RDP stream already attached")
                    })?;
                Ok((
                    rx,
                    scopeguard::guard(session.commands.clone(), |commands| {
                        let _ = commands.try_send(TransportCommand::Close);
                    }),
                ))
            });
        futures::stream::try_unfold(result, |state| async move {
            let (mut rx, guard) = state?;
            Ok::<_, tonic::Status>(rx.recv().await.map(|event| (event, Ok((rx, guard)))))
        })
        .meter(gauge!(RdpSessions))
    }
);

#[derive(Debug)]
struct CertificateVerifier {
    default: Arc<dyn ServerCertVerifier>,
    pin: Option<String>,
    seen: Arc<Mutex<Option<String>>>,
}

impl ServerCertVerifier for CertificateVerifier {
    fn verify_server_cert(
        &self,
        end: &CertificateDer<'_>,
        intermediates: &[CertificateDer<'_>],
        name: &ServerName<'_>,
        ocsp: &[u8],
        now: UnixTime,
    ) -> Result<ServerCertVerified, rustls::Error> {
        let hash = openssl::sha::sha256(end.as_ref())
            .iter()
            .map(|b| format!("{b:02x}"))
            .collect::<String>();
        if let Some(pin) = &self.pin {
            if pin == &hash {
                return Ok(ServerCertVerified::assertion());
            }
            *self.seen.lock().unwrap() = Some(hash);
            return Err(rustls::Error::InvalidCertificate(
                rustls::CertificateError::ApplicationVerificationFailure,
            ));
        }
        let result = self
            .default
            .verify_server_cert(end, intermediates, name, ocsp, now);
        if result.is_err() {
            *self.seen.lock().unwrap() = Some(hash);
        }
        result
    }

    fn verify_tls12_signature(
        &self,
        message: &[u8],
        cert: &CertificateDer<'_>,
        signature: &rustls::DigitallySignedStruct,
    ) -> Result<HandshakeSignatureValid, rustls::Error> {
        self.default
            .verify_tls12_signature(message, cert, signature)
    }

    fn verify_tls13_signature(
        &self,
        message: &[u8],
        cert: &CertificateDer<'_>,
        signature: &rustls::DigitallySignedStruct,
    ) -> Result<HandshakeSignatureValid, rustls::Error> {
        self.default
            .verify_tls13_signature(message, cert, signature)
    }

    fn supported_verify_schemes(&self) -> Vec<rustls::SignatureScheme> {
        self.default.supported_verify_schemes()
    }
}

async fn run(
    tcp: TcpStream,
    request: OpenRequest,
    mut commands: mpsc::Receiver<TransportCommand>,
    tx: mpsc::Sender<Event>,
) -> Result<(), String> {
    let mut socket: Box<dyn Socket> = Box::new(tcp);
    let mut upgraded = false;
    let mut buf = vec![0; 32 * 1024];
    // An abandoned open request must not leave a socket in the registry.
    let attach_deadline = tokio::time::sleep(Duration::from_secs(30));
    tokio::pin!(attach_deadline);
    let mut active = false;
    loop {
        tokio::select! {
            _ = tx.closed() => return Ok(()),
            _ = &mut attach_deadline, if !active => return Err("RDP session was never started".into()),
            command = commands.recv() => match command {
                Some(TransportCommand::Write(data)) => {
                    active = true;
                    let bytes = BASE64_STANDARD.decode(data).map_err(|e| e.to_string())?;
                    socket.write_all(&bytes).await.map_err(|e| e.to_string())?;
                    socket.flush().await.map_err(|e| e.to_string())?;
                }
                Some(TransportCommand::UpgradeTls) if !upgraded => {
                    let seen = Arc::new(Mutex::new(None));
                    let config = tls_config(request.certificate_sha256.clone(), seen.clone())?;
                    let name = ServerName::try_from(request.host.clone()).map_err(|e| e.to_string())?;
                    match tokio::time::timeout(Duration::from_secs(10), TlsConnector::from(Arc::new(config)).connect(name, socket)).await {
                        Ok(Ok(stream)) => { socket = Box::new(stream); upgraded = true; let _ = tx.send(Event::TlsReady).await; }
                        result => {
                            let fingerprint = seen.lock().unwrap().clone();
                            if let Some(sha256) = fingerprint { let _ = tx.send(Event::Certificate { sha256 }).await; }
                            return Err(match result { Ok(Err(e)) => e.to_string(), _ => "RDP TLS handshake timed out".into() });
                        }
                    }
                }
                Some(TransportCommand::UpgradeTls) => return Err("RDP transport already uses TLS".into()),
                Some(TransportCommand::Close) | None => return Ok(()),
            },
            result = socket.read(&mut buf) => {
                let size = result.map_err(|e| e.to_string())?;
                if size == 0 { return Ok(()); }
                if tx.send(Event::Data(BASE64_STANDARD.encode(&buf[..size]))).await.is_err() { return Ok(()); }
            }
        }
    }
}

fn tls_config(
    pin: Option<String>,
    seen: Arc<Mutex<Option<String>>>,
) -> Result<rustls::ClientConfig, String> {
    let mut roots = rustls::RootCertStore::empty();
    for certificate in rustls_native_certs::load_native_certs().certs {
        let _ = roots.add(certificate);
    }
    let provider = trz_gateway_common::crypto_provider::crypto_provider();
    let verifier = rustls::client::WebPkiServerVerifier::builder_with_provider(
        Arc::new(roots),
        provider.clone(),
    )
    .build()
    .map_err(|e| e.to_string())?;
    Ok(
        rustls::ClientConfig::builder_with_provider(provider.clone())
            .with_safe_default_protocol_versions()
            .map_err(|e| e.to_string())?
            .dangerous()
            .with_custom_certificate_verifier(Arc::new(CertificateVerifier {
                default: verifier,
                pin,
                seen,
            }))
            .with_no_client_auth(),
    )
}

fn session(id: &str) -> Result<Arc<Session>, tonic::Status> {
    sessions()
        .lock()
        .unwrap()
        .get(id)
        .cloned()
        .ok_or_else(|| tonic::Status::not_found("RDP session closed"))
}

fn sessions() -> &'static Mutex<HashMap<String, Arc<Session>>> {
    static SESSIONS: OnceLock<Mutex<HashMap<String, Arc<Session>>>> = OnceLock::new();
    SESSIONS.get_or_init(Default::default)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[tokio::test]
    async fn relay_writes_reads_and_closes_when_stream_is_dropped() {
        let listener = tokio::net::TcpListener::bind("127.0.0.1:0").await.unwrap();
        let tcp = TcpStream::connect(listener.local_addr().unwrap())
            .await
            .unwrap();
        let (mut peer, _) = listener.accept().await.unwrap();
        let (commands, rx) = mpsc::channel(4);
        let (tx, mut events) = mpsc::channel(4);
        let actor = tokio::spawn(run(
            tcp,
            OpenRequest {
                host: "localhost".into(),
                port: 3389,
                certificate_sha256: None,
            },
            rx,
            tx,
        ));
        commands
            .send(TransportCommand::Write(
                BASE64_STANDARD.encode(b"client packet"),
            ))
            .await
            .unwrap();
        let mut bytes = [0; 13];
        peer.read_exact(&mut bytes).await.unwrap();
        assert_eq!(&bytes, b"client packet");
        peer.write_all(b"server packet").await.unwrap();
        let Some(Event::Data(data)) = events.recv().await else {
            panic!("expected data")
        };
        assert_eq!(BASE64_STANDARD.decode(data).unwrap(), b"server packet");
        drop(events);
        tokio::time::timeout(Duration::from_secs(2), actor)
            .await
            .unwrap()
            .unwrap()
            .unwrap();
        assert_eq!(peer.read(&mut bytes).await.unwrap(), 0);
    }
}
