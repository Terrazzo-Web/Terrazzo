use std::error::Error;
use std::io::ErrorKind;
use std::sync::Arc;
use std::sync::Mutex;
use std::time::Duration;
use std::time::Instant;

use futures::SinkExt as _;
use futures::StreamExt as _;
use mime::APPLICATION_JSON;
use openssl::asn1::Asn1Time;
use openssl::pkey::HasPublic;
use openssl::pkey::PKeyRef;
use reqwest::Response;
use reqwest::StatusCode;
use reqwest::header::CONTENT_TYPE;
use tempfile::TempDir;
use terrazzo_fixture::Fixture;
use tokio::io::AsyncReadExt as _;
use tokio::io::AsyncWriteExt as _;
use tokio::net::TcpStream;
use tokio::sync::watch;
use tracing::debug;
use tracing::info;
use trz_gateway_common::api::tunnel::GetCertificateRequest;
use trz_gateway_common::certificate_info::CertificateInfo;
use trz_gateway_common::consts::HEALTH_CHECK_PERIOD;
use trz_gateway_common::consts::HEALTH_CHECK_TIMEOUT;
use trz_gateway_common::crypto_provider::crypto_provider;
use trz_gateway_common::p2p::peer_connection::LocalIceEvent;
use trz_gateway_common::p2p::peer_connection::PeerConnectionBuilder;
use trz_gateway_common::p2p::protocol::FailureCode;
use trz_gateway_common::p2p::protocol::PROTOCOL_VERSION;
use trz_gateway_common::p2p::protocol::SessionDescription;
use trz_gateway_common::p2p::protocol::SignalMessage;
use trz_gateway_common::security_configuration::SecurityConfig;
use trz_gateway_common::security_configuration::certificate::CertificateConfig;
use trz_gateway_common::security_configuration::certificate::pem::PemCertificate;
use trz_gateway_common::security_configuration::trusted_store::pem::PemTrustedStore;
use trz_gateway_common::security_configuration::trusted_store::root_cert_store::ToRootCertStore as _;
use trz_gateway_common::tracing::test_utils::enable_tracing_for_tests;
use trz_gateway_common::x509::PemString as _;
use trz_gateway_common::x509::ca::make_intermediate;
use trz_gateway_common::x509::cert::make_cert;
use trz_gateway_common::x509::key::make_key;
use trz_gateway_common::x509::name::CertitficateName;
use trz_gateway_common::x509::validity::Validity;

use super::Server;
use super::gateway_config::GatewayConfig;
use super::gateway_config::Ports;
use super::gateway_config::mtls::MtlsConfigPtr;
use super::gateway_config::p2p::P2pRegistrationConfig;
use super::root_ca_configuration;
use super::root_ca_configuration::RootCaConfigError;
use crate::auth_code::AuthCode;
use crate::server::HTTP_TIMEOUT;

const ROOT_CA_FILENAME: CertificateInfo<&str> = CertificateInfo {
    certificate: "root-ca-cert.pem",
    private_key: "root-ca-key.pem",
};

#[tokio::test]
async fn status() -> Result<(), Box<dyn Error>> {
    let _use_temp_dir = use_temp_dir();
    let config = TestConfig::new();
    let (_server, handle, _crash) = Server::run(config.clone()).await?;

    let _client = make_client(&config).await?;

    let () = handle.stop("End of test").await?;
    Ok(())
}

#[tokio::test]
async fn mtls_hostname_policy() -> Result<(), Box<dyn Error>> {
    let _use_temp_dir = use_temp_dir();
    let config = TestConfig::new();
    let (_server, handle, _crash) = Server::run(config.clone()).await?;
    let _client = make_client(&config).await?;

    let client = reqwest::Client::builder()
        .no_proxy()
        .danger_accept_invalid_certs(true)
        .resolve(
            "mtls.terrazzo.pavy.one",
            ([127, 0, 0, 1], config.port).into(),
        )
        .timeout(Duration::from_secs(3))
        .build()?;
    for scheme in ["http", "https"] {
        let response = client
            .get(format!("{scheme}://localhost:{}/status", config.port))
            .header("host", "mtls.terrazzo.pavy.one")
            .send()
            .await?;
        assert_eq!(StatusCode::FORBIDDEN, response.status());
    }
    let response = client
        .get(format!(
            "https://mtls.terrazzo.pavy.one:{}/status",
            config.port
        ))
        .send()
        .await;
    assert!(
        response.is_err(),
        "Protected SNI must require a client certificate"
    );
    let () = handle.stop("End of test").await?;
    Ok(())
}

#[tokio::test]
async fn certificate_http() -> Result<(), Box<dyn Error>> {
    certificate("http").await
}

#[tokio::test]
async fn certificate_https() -> Result<(), Box<dyn Error>> {
    certificate("https").await
}

async fn certificate(scheme: &str) -> Result<(), Box<dyn Error>> {
    let _use_temp_dir = use_temp_dir();
    let config = TestConfig::new();
    let (_server, handle, _crash) = Server::run(config.clone()).await?;

    let client = make_client(&config).await?;

    let private_key = make_key()?;
    let response = send_certificate_request(
        &config,
        client,
        scheme,
        GetCertificateRequest {
            auth_code: AuthCode::current(),
            public_key: &private_key,
            name: "Test client ID".into(),
        },
    )
    .await?;
    assert_eq!(StatusCode::OK, response.status());

    let pem = response.text().await?;
    let (rest, certificate) = x509_parser::pem::parse_x509_pem(pem.as_bytes())?;
    assert_eq!([0; 0], rest);
    let certificate = certificate.parse_x509()?;
    assert_eq!("CN=Test Root CA", certificate.issuer().to_string());
    assert_eq!("CN=Test client ID", certificate.subject().to_string());

    let () = handle.stop("End of test").await?;
    Ok(())
}

#[tokio::test]
async fn invalid_auth_code() -> Result<(), Box<dyn Error>> {
    let _use_temp_dir = use_temp_dir();
    let config = TestConfig::new();
    let (_server, handle, _crash) = Server::run(config.clone()).await?;

    let client = make_client(&config).await?;

    let private_key = make_key()?;
    let response = send_certificate_request(
        &config,
        client,
        "https",
        GetCertificateRequest {
            auth_code: AuthCode::from("invalid-code"),
            public_key: &private_key,
            name: "Test client ID".into(),
        },
    )
    .await?;
    assert_eq!(StatusCode::FORBIDDEN, response.status());

    let body = response.text().await?;
    assert_eq!("[InvalidAuthCode] AuthCode is invalid", body);

    let () = handle.stop("End of test").await?;
    Ok(())
}

#[tokio::test]
async fn tunnel() -> Result<(), Box<dyn Error>> {
    let _use_temp_dir = use_temp_dir();
    let config = TestConfig::new();
    let (_server, handle, _crash) = Server::run(config.clone()).await?;

    let client = make_client(&config).await?;

    let private_key = make_key()?;
    let response = send_certificate_request(
        &config,
        client,
        "https",
        GetCertificateRequest {
            auth_code: AuthCode::current(),
            public_key: &private_key,
            name: "Test client ID".into(),
        },
    )
    .await?;
    assert_eq!(StatusCode::OK, response.status());

    let _pem = response.text().await?;

    let () = handle.stop("End of test").await?;
    Ok(())
}

#[tokio::test]
async fn p2p_signaling_routes_offer_and_answer() -> Result<(), Box<dyn Error>> {
    use tokio_tungstenite::connect_async;

    let _use_temp_dir = use_temp_dir();
    let config = TestConfig::new();
    let (_server, handle, _crash) = Server::run(config.clone()).await?;
    let _client = make_client(&config).await?;
    let endpoint = |role: &str| {
        format!(
            "ws://{}:{}/p2p/{role}/integration-server",
            config.host(),
            config.port
        )
    };

    let (mut registered_server, _) = connect_async(endpoint("register")).await?;
    send_signal(
        &mut registered_server,
        SignalMessage::Hello {
            protocol_version: PROTOCOL_VERSION,
        },
    )
    .await?;
    send_signal(&mut registered_server, SignalMessage::Ping).await?;
    assert_eq!(
        SignalMessage::Pong,
        receive_signal(&mut registered_server).await?
    );
    let (mut connecting_client, _) = connect_async(endpoint("connect")).await?;
    send_signal(
        &mut connecting_client,
        SignalMessage::Hello {
            protocol_version: PROTOCOL_VERSION,
        },
    )
    .await?;

    let client_start = receive_signal(&mut connecting_client).await?;
    let server_start = receive_signal(&mut registered_server).await?;
    let connection_id = match (client_start, server_start) {
        (
            SignalMessage::Start {
                connection_id: client_id,
            },
            SignalMessage::Start {
                connection_id: server_id,
            },
        ) if client_id == server_id => client_id,
        messages => panic!("unexpected start messages: {messages:?}"),
    };

    let offer = SignalMessage::Description {
        connection_id,
        description: SessionDescription::Offer("offer".into()),
    };
    send_signal(&mut connecting_client, offer.clone()).await?;
    assert_eq!(offer, receive_signal(&mut registered_server).await?);

    let answer = SignalMessage::Description {
        connection_id,
        description: SessionDescription::Answer("answer".into()),
    };
    send_signal(&mut registered_server, answer.clone()).await?;
    assert_eq!(answer, receive_signal(&mut connecting_client).await?);

    tokio::time::pause();
    tokio::time::advance(Duration::from_secs(31)).await;
    let client_failure = receive_signal(&mut connecting_client).await?;
    let server_failure = loop {
        match receive_signal(&mut registered_server).await? {
            SignalMessage::Ping => {
                send_signal(&mut registered_server, SignalMessage::Pong).await?;
            }
            message => break message,
        }
    };
    for failure in [client_failure, server_failure] {
        assert!(matches!(
            failure,
            SignalMessage::Failure {
                connection_id: id,
                code: FailureCode::NegotiationFailed,
                ref detail,
            } if id == connection_id && detail.contains("TURN")
        ));
    }

    let _ = connecting_client.close(None).await;
    let _ = registered_server.close(None).await;
    let () = handle.stop("End of test").await?;
    Ok(())
}

#[tokio::test]
async fn p2p_signaling_closes_registration_without_pong() -> Result<(), Box<dyn Error>> {
    use tokio_tungstenite::connect_async;
    use tokio_tungstenite::tungstenite::Message;

    let _use_temp_dir = use_temp_dir();
    let config = TestConfig::new();
    let (_server, handle, _crash) = Server::run(config.clone()).await?;
    let url = format!(
        "ws://{}:{}/p2p/register/unresponsive-server",
        config.host(),
        config.port,
    );
    let (mut registered_server, _) = connect_async(url).await?;
    send_signal(
        &mut registered_server,
        SignalMessage::Hello {
            protocol_version: PROTOCOL_VERSION,
        },
    )
    .await?;

    tokio::time::pause();
    tokio::time::advance(HEALTH_CHECK_PERIOD).await;
    assert_eq!(
        SignalMessage::Ping,
        receive_signal(&mut registered_server).await?
    );
    tokio::time::advance(HEALTH_CHECK_TIMEOUT).await;
    tokio::task::yield_now().await;
    assert!(matches!(
        registered_server.next().await,
        None | Some(Ok(Message::Close(_)))
    ));

    let () = handle.stop("End of test").await?;
    Ok(())
}

#[tokio::test]
async fn p2p_server_answers_and_serves_tls_http() -> Result<(), Box<dyn Error>> {
    use rustls::pki_types::ServerName;
    use tokio_tungstenite::connect_async;

    let _use_temp_dir = use_temp_dir();
    let signaling_config = TestConfig::new();
    let (_signaling, signaling_handle, _crash) = Server::run(signaling_config.clone()).await?;
    let _signaling_client = make_client(&signaling_config).await?;

    let p2p = P2pRegistrationConfig {
        ice_servers: vec![],
        retry_strategy: Duration::from_secs(5).into(),
        handshake_timeout: Duration::from_secs(10),
        ..P2pRegistrationConfig::new(
            format!("ws://{}:{}", signaling_config.host(), signaling_config.port),
            "nat-server".into(),
        )
    };
    let target_config = TestConfig::new_with_p2p(p2p);
    let (_target, target_handle, _crash) = Server::run(target_config.clone()).await?;
    let _target_client = make_client(&target_config).await?;

    let connect_url = format!(
        "ws://{}:{}/p2p/connect/nat-server",
        signaling_config.host(),
        signaling_config.port,
    );
    let (mut cancelled, _) = connect_async(&connect_url).await?;
    send_signal(
        &mut cancelled,
        SignalMessage::Hello {
            protocol_version: PROTOCOL_VERSION,
        },
    )
    .await?;
    let cancelled_id = match receive_signal(&mut cancelled).await? {
        SignalMessage::Start { connection_id } => connection_id,
        message => panic!("unexpected signaling message: {message:?}"),
    };
    send_signal(
        &mut cancelled,
        SignalMessage::Cancel {
            connection_id: cancelled_id,
        },
    )
    .await?;
    let _ = cancelled.close(None).await;
    tokio::time::sleep(Duration::from_millis(50)).await;

    let (mut signaling, _) =
        tokio::time::timeout(Duration::from_secs(1), connect_async(&connect_url)).await??;
    send_signal(
        &mut signaling,
        SignalMessage::Hello {
            protocol_version: PROTOCOL_VERSION,
        },
    )
    .await?;
    let connection_id = match receive_signal(&mut signaling).await? {
        SignalMessage::Start { connection_id } => connection_id,
        message => panic!("unexpected signaling message: {message:?}"),
    };

    let (local_ice_tx, mut local_ice_rx) = tokio::sync::mpsc::channel(64);
    let peer = PeerConnectionBuilder::new(vec![], local_ice_tx)
        .build()
        .await?;
    let pending = peer.create_reliable_data_channel().await?;
    let offer = peer.create_offer().await?;
    send_signal(
        &mut signaling,
        SignalMessage::Description {
            connection_id,
            description: offer,
        },
    )
    .await?;

    let open = pending.wait_open();
    tokio::pin!(open);
    let io = tokio::time::timeout(Duration::from_secs(10), async {
        loop {
            tokio::select! {
                local_ice = local_ice_rx.recv() => match local_ice.expect("local ICE") {
                    LocalIceEvent::Candidate(candidate) => {
                        send_signal(&mut signaling, SignalMessage::IceCandidate {
                            connection_id,
                            candidate,
                        }).await?;
                    }
                    LocalIceEvent::EndOfCandidates => {
                        send_signal(&mut signaling, SignalMessage::EndOfCandidates {
                            connection_id,
                        }).await?;
                    }
                    LocalIceEvent::Error(error) => return Err(error.into()),
                },
                incoming = receive_signal(&mut signaling) => match incoming? {
                    SignalMessage::Description {
                        connection_id: id,
                        description: answer @ SessionDescription::Answer(_),
                    } if id == connection_id => peer.set_remote_description(answer).await?,
                    SignalMessage::IceCandidate {
                        connection_id: id,
                        candidate,
                    } if id == connection_id => peer.add_remote_candidate(candidate).await?,
                    SignalMessage::EndOfCandidates { connection_id: id }
                        if id == connection_id => peer.end_remote_candidates().await?,
                    SignalMessage::Failure { detail, .. } => return Err(detail.into()),
                    message => panic!("unexpected signaling message: {message:?}"),
                },
                opened = &mut open => break Ok::<_, Box<dyn Error>>(opened?),
            }
        }
    })
    .await??;

    let roots = target_config
        .tls_config
        .trusted_store
        .to_root_cert_store()?;
    let tls_client = rustls::ClientConfig::builder_with_provider(crypto_provider().clone())
        .with_safe_default_protocol_versions()?
        .with_root_certificates(roots)
        .with_no_client_auth();
    let connector = tokio_rustls::TlsConnector::from(Arc::new(tls_client));
    let mut tls = connector
        .connect(ServerName::try_from("localhost")?, io)
        .await?;
    send_plaintext_keep_alive_request_to(&mut tls, &target_config, "/status").await?;
    assert_eq!(StatusCode::OK, read_http_response_status(&mut tls).await?);

    let _ = signaling.close(None).await;
    peer.close().await?;
    let () = target_handle.stop("End of test").await?;
    let () = signaling_handle.stop("End of test").await?;
    Ok(())
}

async fn send_signal<S>(
    socket: &mut tokio_tungstenite::WebSocketStream<S>,
    message: SignalMessage,
) -> Result<(), Box<dyn Error>>
where
    S: tokio::io::AsyncRead + tokio::io::AsyncWrite + Unpin,
{
    use tokio_tungstenite::tungstenite::Message;
    socket
        .send(Message::Text(serde_json::to_string(&message)?.into()))
        .await?;
    Ok(())
}

async fn receive_signal<S>(
    socket: &mut tokio_tungstenite::WebSocketStream<S>,
) -> Result<SignalMessage, Box<dyn Error>>
where
    S: tokio::io::AsyncRead + tokio::io::AsyncWrite + Unpin,
{
    use tokio_tungstenite::tungstenite::Message;
    let message = socket.next().await.ok_or("WebSocket closed")??;
    let Message::Text(text) = message else {
        return Err("Expected text signaling message".into());
    };
    Ok(serde_json::from_str(&text)?)
}

#[tokio::test]
async fn idle_tcp_connection_times_out() -> Result<(), Box<dyn Error>> {
    let _use_temp_dir = use_temp_dir();
    let config = TestConfig::new();
    let (_server, handle, _crash) = Server::run(config.clone()).await?;

    let _client = make_client(&config).await?;

    let mut stream =
        TcpStream::connect((config.host().as_str(), *config.ports().first().unwrap())).await?;
    let start = Instant::now();
    let mut buffer = [0; 1];
    let read_result = tokio::time::timeout(Duration::from_secs(3), stream.read(&mut buffer)).await;
    let elapsed = start.elapsed();

    debug!("Read result: {read_result:?}, elapsed time: {elapsed:?}");
    match read_result {
        Ok(Err(error))
            if matches!(
                error.kind(),
                ErrorKind::ConnectionReset | ErrorKind::ConnectionAborted
            ) => {}
        other => {
            panic!("Expected the idle TCP connection to fail with RST after timeout, got {other:?}")
        }
    }
    assert!(
        elapsed >= Duration::from_millis(900),
        "Connection closed too early after {elapsed:?}",
    );

    let () = handle.stop("End of test").await?;
    Ok(())
}

#[tokio::test]
async fn http_connection_times_out() -> Result<(), Box<dyn Error>> {
    let _use_temp_dir = use_temp_dir();
    let config = TestConfig::new();
    let (_server, handle, _crash) = Server::run(config.clone()).await?;

    let _client = make_client(&config).await?;

    let mut stream =
        TcpStream::connect((config.host().as_str(), *config.ports().first().unwrap())).await?;
    send_plaintext_keep_alive_request(&mut stream, &config).await?;
    assert_eq!(
        StatusCode::NOT_FOUND,
        read_http_response_status(&mut stream).await?
    );

    let start = Instant::now();
    let mut buffer = [0; 1];
    let idle_read_result = tokio::time::timeout(
        HTTP_TIMEOUT + Duration::from_secs(1),
        stream.read(&mut buffer),
    )
    .await;
    let elapsed = start.elapsed();
    info!("Timeout: {idle_read_result:?}, elapsed: {elapsed:?}");

    assert!(
        elapsed >= HTTP_TIMEOUT - Duration::from_millis(100),
        "Connection closed too early after {elapsed:?}",
    );

    if let Ok(Ok(0)) = idle_read_result {
    } else {
        panic!("Unexpected read result: {idle_read_result:?}")
    }

    let () = handle.stop("End of test").await?;
    Ok(())
}

async fn make_client(config: &TestConfig) -> Result<reqwest::Client, Box<dyn Error>> {
    let client = {
        use reqwest::tls::Certificate;
        let trusted_root = Certificate::from_pem(
            config
                .tls_config
                .trusted_store
                .root_certificates_pem
                .as_bytes(),
        )?;
        reqwest::ClientBuilder::new()
            .add_root_certificate(trusted_root)
            .build()?
    };
    let mut wait = Duration::from_millis(1);
    while wait < Duration::from_secs(5) {
        let t = Instant::now();
        let request = client.get(format!("https://{}:{}/status", config.host(), config.port));
        match request.send().await {
            Ok(response) => match response.text().await.as_deref() {
                Ok("UP") => return Ok(client),
                response => debug!("Unexpected response: {response:?}"),
            },
            Err(error) => debug!("Failed: {error:?}"),
        }
        tokio::time::sleep(wait).await;
        wait = Duration::max(t.elapsed(), wait) * 2;
    }
    panic!("Failed to connect")
}

async fn send_certificate_request(
    config: &TestConfig,
    client: reqwest::Client,
    scheme: &str,
    request: GetCertificateRequest<AuthCode, &PKeyRef<impl HasPublic>>,
) -> Result<Response, Box<dyn Error>> {
    let public_key = request.public_key.public_key_to_pem().pem_string()?;
    let request = client
        .get(format!(
            "{scheme}://{}:{}/remote/certificate",
            config.host(),
            config.port
        ))
        .header(CONTENT_TYPE, APPLICATION_JSON.as_ref())
        .body(serde_json::to_string(&GetCertificateRequest {
            auth_code: request.auth_code,
            public_key,
            name: request.name,
        })?);
    Ok(request.send().await?)
}

async fn send_plaintext_keep_alive_request(
    stream: &mut (impl tokio::io::AsyncWrite + Unpin),
    config: &TestConfig,
) -> Result<(), Box<dyn Error>> {
    send_plaintext_keep_alive_request_to(stream, config, "/404-not-found").await
}

async fn send_plaintext_keep_alive_request_to(
    stream: &mut (impl tokio::io::AsyncWrite + Unpin),
    config: &TestConfig,
    path: &str,
) -> Result<(), Box<dyn Error>> {
    stream
        .write_all(
            format!(
                "GET {path} HTTP/1.1\r\nHost: {}\r\nConnection: keep-alive\r\n\r\n",
                config.host(),
            )
            .as_bytes(),
        )
        .await?;
    stream.flush().await?;
    Ok(())
}

async fn read_http_response_status(
    stream: &mut (impl tokio::io::AsyncRead + Unpin),
) -> Result<StatusCode, Box<dyn Error>> {
    let mut response = Vec::new();
    let header_end = loop {
        let mut chunk = [0; 1024];
        let bytes_read =
            tokio::time::timeout(Duration::from_secs(3), stream.read(&mut chunk)).await??;
        if bytes_read == 0 {
            return Err("Connection closed before complete HTTP response".into());
        }
        response.extend_from_slice(&chunk[..bytes_read]);
        if let Some(header_end) = response.windows(4).position(|window| window == b"\r\n\r\n") {
            break header_end + 4;
        }
    };

    let header_text = std::str::from_utf8(&response[..header_end])?;
    let mut lines = header_text.split("\r\n");
    let status_line = lines.next().ok_or("Missing HTTP status line")?;
    let status = status_line
        .split_whitespace()
        .nth(1)
        .ok_or("Missing HTTP status code")?
        .parse::<u16>()?;
    let content_length = lines
        .filter_map(|line| line.split_once(':'))
        .find_map(|(name, value)| {
            name.eq_ignore_ascii_case("content-length")
                .then(|| value.trim().parse::<usize>())
        })
        .transpose()?
        .unwrap_or(0);

    while response.len() < header_end + content_length {
        let mut chunk = [0; 1024];
        let bytes_read =
            tokio::time::timeout(Duration::from_secs(3), stream.read(&mut chunk)).await??;
        if bytes_read == 0 {
            return Err("Connection closed before complete HTTP body".into());
        }
        response.extend_from_slice(&chunk[..bytes_read]);
    }

    Ok(StatusCode::from_u16(status)?)
}

#[derive(Debug)]
struct TestConfig {
    port: u16,
    root_ca: Arc<PemCertificate>,
    tls_config: <TestConfig as GatewayConfig>::TlsConfig,
    p2p_registration: Option<P2pRegistrationConfig>,
}

impl TestConfig {
    fn new() -> Arc<Self> {
        Self::new_impl(None)
    }

    fn new_with_p2p(p2p_registration: P2pRegistrationConfig) -> Arc<Self> {
        Self::new_impl(Some(p2p_registration))
    }

    fn new_impl(p2p_registration: Option<P2pRegistrationConfig>) -> Arc<Self> {
        enable_tracing_for_tests();
        let root_ca = make_root_ca().expect("root_ca_config()");
        let tls_config = make_tls_config().expect("tls_config()");
        Arc::new(Self {
            port: portpicker::pick_unused_port().expect("pick_unused_port()"),
            root_ca,
            tls_config,
            p2p_registration,
        })
    }
}

impl GatewayConfig for TestConfig {
    fn mtls(&self) -> watch::Receiver<Option<MtlsConfigPtr>> {
        watch::channel(MtlsConfigPtr::from_settings(
            "mtls.terrazzo.pavy.one".into(),
            "client",
            &"ab".repeat(32),
        ))
        .1
    }

    fn enable_tracing(&self) -> bool {
        false
    }

    fn host(&self) -> String {
        "localhost".into()
    }

    fn ports(&self) -> impl Ports + 'static {
        vec![self.port]
    }

    fn p2p_registration(&self) -> Option<P2pRegistrationConfig> {
        self.p2p_registration.clone()
    }

    type RootCaConfig = Arc<PemCertificate>;
    fn root_ca(&self) -> Self::RootCaConfig {
        self.root_ca.clone()
    }

    type TlsConfig = Arc<SecurityConfig<PemTrustedStore, PemCertificate>>;
    fn tls(&self) -> Self::TlsConfig {
        self.tls_config.clone()
    }

    type ClientCertificateIssuerConfig = watch::Receiver<Self::TlsConfig>;
    fn client_certificate_issuer(&self) -> Self::ClientCertificateIssuerConfig {
        watch::channel(self.tls_config.clone()).1
    }

    type ConnectionHooks = ();
}

fn make_root_ca() -> Result<Arc<PemCertificate>, RootCaConfigError> {
    let temp_dir = TEMP_DIR.get();

    static MUTEX: std::sync::Mutex<()> = Mutex::new(());
    let _lock = MUTEX.lock().unwrap();
    let root_ca = root_ca_configuration::load_root_ca(
        CertitficateName {
            common_name: Some("Test Root CA"),
            ..CertitficateName::default()
        },
        ROOT_CA_FILENAME.map(|filename| temp_dir.path().join(filename)),
        Validity { from: 0, to: 365 }
            .try_map(Asn1Time::days_from_now)
            .expect("Asn1Time::days_from_now")
            .as_deref()
            .try_into()
            .expect("Asn1Time to SystemTime"),
    )?;
    Ok(Arc::new(root_ca))
}

fn make_tls_config() -> Result<<TestConfig as GatewayConfig>::TlsConfig, Box<dyn Error>> {
    let root_ca = make_root_ca()?;
    let root_certificate = root_ca.certificate()?;
    let root_certificate_pem = root_ca.certificate_pem.clone();
    let validity = root_certificate.certificate.as_ref().try_into()?;

    let intermediate = make_intermediate(
        (*root_certificate).as_ref(),
        CertitficateName {
            organization: Some("Terrazzo Test"),
            common_name: Some("Intermediate CA"),
            ..CertitficateName::default()
        },
        validity,
    )?;

    let certificate_key = make_key()?;
    let certificate = make_cert(
        intermediate.as_ref(),
        CertitficateName {
            organization: Some("Terrazzo Test"),
            common_name: Some("localhost"),
            ..CertitficateName::default()
        },
        validity,
        &certificate_key.public_key_to_pem().pem_string()?,
        vec![],
    )?;

    Ok(Arc::new(SecurityConfig {
        trusted_store: PemTrustedStore {
            root_certificates_pem: root_certificate_pem,
        },
        certificate: PemCertificate {
            intermediates_pem: intermediate.certificate.to_pem()?.pem_string()?,
            certificate_pem: certificate.to_pem()?.pem_string()?,
            private_key_pem: certificate_key.private_key_to_pem_pkcs8()?.pem_string()?,
        },
    }))
}

static TEMP_DIR: Fixture<TempDir> = Fixture::new();

fn use_temp_dir() -> Arc<TempDir> {
    use std::sync::atomic::AtomicI32;
    use std::sync::atomic::Ordering::SeqCst;
    static NEXT: AtomicI32 = AtomicI32::new(0);
    TEMP_DIR.get_or_init(|| {
        tempfile::Builder::new()
            .suffix(&NEXT.fetch_add(1, SeqCst).to_string())
            .tempdir()
            .inspect(|temp_dir| debug!("Using tempprary folder {}", temp_dir.path().display()))
            .expect("TempDir::new()")
    })
}
