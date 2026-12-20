//! Certificate-pinned mTLS policy for a configured hostname.

use std::net::IpAddr;
use std::sync::Arc;
use std::task::Context;
use std::task::Poll;

use axum::extract::Request;
use axum::extract::State;
use axum::http::StatusCode;
use axum::http::uri::Authority;
use axum::middleware::Next;
use axum::response::Response;
use axum_server::accept::Accept;
use axum_server::tls_rustls::RustlsConfig;
use rustls::DigitallySignedStruct;
use rustls::DistinguishedName;
use rustls::Error;
use rustls::ServerConfig;
use rustls::SignatureScheme;
use rustls::client::danger::HandshakeSignatureValid;
use rustls::pki_types::CertificateDer;
use rustls::pki_types::UnixTime;
use rustls::server::danger::ClientCertVerified;
use rustls::server::danger::ClientCertVerifier;
use tokio::sync::watch;
use tower::Service;
use tracing::warn;
use trz_gateway_common::crypto_provider::crypto_provider;

use super::gateway_config::mtls::MtlsClient;
use super::gateway_config::mtls::MtlsConfigPtr;
use super::http_or_https::PeekStream;

fn certificate_sha256(der: &[u8]) -> String {
    openssl::sha::sha256(der)
        .iter()
        .map(|byte| format!("{byte:02x}"))
        .collect()
}

#[derive(Debug)]
struct PinnedClientVerifier {
    clients: Vec<MtlsClient>,
    peer_ip: IpAddr,
}

impl ClientCertVerifier for PinnedClientVerifier {
    fn root_hint_subjects(&self) -> &[DistinguishedName] {
        &[]
    }

    fn verify_client_cert(
        &self,
        end_entity: &CertificateDer<'_>,
        _intermediates: &[CertificateDer<'_>],
        _now: UnixTime,
    ) -> Result<ClientCertVerified, Error> {
        // The exact certificate is the trust anchor. No CA-chain or expiry policy
        // is applied; TLS signature verification below still proves key ownership.
        let rejected =
            || Error::InvalidCertificate(rustls::CertificateError::ApplicationVerificationFailure);
        let client_certificate_sha256 = certificate_sha256(end_entity.as_ref());
        let cert = openssl::x509::X509::from_der(end_entity.as_ref())
            .map_err(|_| Error::InvalidCertificate(rustls::CertificateError::BadEncoding))?;
        let mut common_names = cert
            .subject_name()
            .entries_by_nid(openssl::nid::Nid::COMMONNAME);
        let cn = common_names.next().ok_or_else(rejected)?;
        // Require exactly one CN and an exact, case-sensitive match.
        let cn = cn.data().to_string().map_err(|_| rejected())?;
        if common_names.next().is_some()
            || !self.clients.iter().any(|client| {
                !client.cn.is_empty()
                    && client.cn == cn
                    && client.sha256 == client_certificate_sha256
                    && client.allows_source(self.peer_ip)
            })
        {
            warn!("Invalid client certificate");
            return Err(rejected());
        }
        Ok(ClientCertVerified::assertion())
    }

    fn verify_tls12_signature(
        &self,
        message: &[u8],
        cert: &CertificateDer<'_>,
        dss: &DigitallySignedStruct,
    ) -> Result<HandshakeSignatureValid, Error> {
        rustls::crypto::verify_tls12_signature(
            message,
            cert,
            dss,
            &crypto_provider().signature_verification_algorithms,
        )
    }

    fn verify_tls13_signature(
        &self,
        message: &[u8],
        cert: &CertificateDer<'_>,
        dss: &DigitallySignedStruct,
    ) -> Result<HandshakeSignatureValid, Error> {
        rustls::crypto::verify_tls13_signature(
            message,
            cert,
            dss,
            &crypto_provider().signature_verification_algorithms,
        )
    }

    fn supported_verify_schemes(&self) -> Vec<SignatureScheme> {
        crypto_provider()
            .signature_verification_algorithms
            .supported_schemes()
    }
}

#[derive(Clone)]
struct MtlsAuthenticated(Option<MtlsConfigPtr>);

#[derive(Clone)]
pub(super) struct HostnameTlsAcceptor {
    pub tls: RustlsConfig,
    pub mtls: watch::Receiver<Option<MtlsConfigPtr>>,
}

impl<S: Send + 'static> Accept<PeekStream, S> for HostnameTlsAcceptor {
    type Stream = tokio_rustls::server::TlsStream<PeekStream>;
    type Service = AddMtlsInfo<S>;
    type Future = std::pin::Pin<
        Box<dyn Future<Output = std::io::Result<(Self::Stream, Self::Service)>> + Send>,
    >;

    fn accept(&self, stream: PeekStream, service: S) -> Self::Future {
        let public_config = self.tls.get_inner();
        let policy = self.mtls.borrow().clone();
        Box::pin(async move {
            let peer_ip = stream.peer_addr()?.ip();
            tokio::time::timeout(std::time::Duration::from_secs(10), async move {
                let start = tokio_rustls::LazyConfigAcceptor::new(
                    rustls::server::Acceptor::default(),
                    stream,
                )
                .await?;
                let hostname = start.client_hello().server_name().map(str::to_owned);
                let policy = policy.and_then(|policy| {
                    let host = hostname.as_deref()?;
                    let clients = policy.clients(host)?.clone();
                    MtlsConfigPtr::from_hosts(&std::collections::BTreeMap::from([(
                        host.to_owned(),
                        clients,
                    )]))
                });
                let mtls = policy.clone();
                let config = if let Some(policy) = policy {
                    let clients = policy.clients(hostname.as_deref().unwrap()).unwrap();
                    if !clients.iter().any(|client| client.allows_source(peer_ip)) {
                        return Err(std::io::Error::new(
                            std::io::ErrorKind::PermissionDenied,
                            "Source IP is not allowed for this mTLS hostname",
                        ));
                    }
                    let mut config = ServerConfig::builder_with_provider(crypto_provider().clone())
                        .with_safe_default_protocol_versions()
                        .map_err(std::io::Error::other)?
                        .with_client_cert_verifier(Arc::new(PinnedClientVerifier {
                            peer_ip,
                            clients: clients.clone(),
                        }))
                        .with_cert_resolver(public_config.cert_resolver.clone());
                    config.alpn_protocols = public_config.alpn_protocols.clone();
                    // Each protected handshake has independent resumption state.
                    // Public sessions cannot resume into the authenticated policy.
                    Arc::new(config)
                } else {
                    public_config
                };
                let stream = start.into_stream(config).await?;
                Ok((
                    stream,
                    AddMtlsInfo {
                        service,
                        authenticated: MtlsAuthenticated(mtls),
                    },
                ))
            })
            .await
            .map_err(|_| {
                std::io::Error::new(std::io::ErrorKind::TimedOut, "TLS handshake timed out")
            })?
        })
    }
}

#[derive(Clone)]
pub(super) struct AddMtlsInfo<S> {
    service: S,
    authenticated: MtlsAuthenticated,
}

impl<S, B> Service<axum::http::Request<B>> for AddMtlsInfo<S>
where
    S: Service<axum::http::Request<B>>,
{
    type Response = S::Response;
    type Error = S::Error;
    type Future = S::Future;

    fn poll_ready(&mut self, cx: &mut Context<'_>) -> Poll<Result<(), Self::Error>> {
        self.service.poll_ready(cx)
    }

    fn call(&mut self, mut request: axum::http::Request<B>) -> Self::Future {
        request.extensions_mut().insert(self.authenticated.clone());
        self.service.call(request)
    }
}

pub(super) async fn enforce_hostname(
    State(policy): State<watch::Receiver<Option<MtlsConfigPtr>>>,
    request: Request,
    next: Next,
) -> Result<Response, StatusCode> {
    let Some(policy) = policy.borrow().clone() else {
        return Ok(next.run(request).await);
    };
    let authenticated = request
        .extensions()
        .get::<MtlsAuthenticated>()
        .and_then(|info| info.0.as_ref());
    let allowed = |host: &str| {
        !policy.requires_mtls(host)
            || authenticated
                .is_some_and(|authenticated| authenticated.clients(host) == policy.clients(host))
    };
    // Check both HTTP/2 :authority and every HTTP/1 Host, even if they disagree.
    if request.uri().host().is_some_and(|host| !allowed(host))
        || request
            .headers()
            .get_all(axum::http::header::HOST)
            .iter()
            .any(|host| {
                host.to_str()
                    .ok()
                    .and_then(|host| host.parse::<Authority>().ok())
                    .is_some_and(|authority| !allowed(authority.host()))
            })
    {
        return Err(StatusCode::FORBIDDEN);
    }
    Ok(next.run(request).await)
}

#[cfg(test)]
mod tests {
    use axum::Router;
    use axum::body::Body;
    use axum::routing::get;
    use tower::ServiceExt as _;
    use trz_gateway_common::crypto_provider::crypto_provider;

    use super::*;

    const MTLS_HOSTNAME: &str = "mtls.terrazzo.pavy.one";

    #[tokio::test]
    async fn protected_authorities_require_authenticated_transport() {
        let policy = MtlsConfigPtr::from_settings(MTLS_HOSTNAME.into(), "client", &"ab".repeat(32));
        let app = Router::new().route("/", get(|| async { "OK" })).layer(
            axum::middleware::from_fn_with_state(
                watch::channel(policy.clone()).1,
                enforce_hostname,
            ),
        );
        for (uri, host, authenticated, expected) in [
            ("/", "public.example", false, StatusCode::OK),
            ("/", MTLS_HOSTNAME, false, StatusCode::FORBIDDEN),
            (
                "/",
                "MTLS.TERRAZZO.PAVY.ONE.:443",
                false,
                StatusCode::FORBIDDEN,
            ),
            (
                "https://mtls.terrazzo.pavy.one/",
                "public.example",
                false,
                StatusCode::FORBIDDEN,
            ),
            (
                "https://public.example/",
                MTLS_HOSTNAME,
                false,
                StatusCode::FORBIDDEN,
            ),
            ("/", MTLS_HOSTNAME, true, StatusCode::OK),
        ] {
            let mut request = Request::builder()
                .uri(uri)
                .header("host", host)
                .body(Body::empty())
                .unwrap();
            if authenticated {
                request
                    .extensions_mut()
                    .insert(MtlsAuthenticated(policy.clone()));
            }
            assert_eq!(
                app.clone().oneshot(request).await.unwrap().status(),
                expected
            );
        }
    }

    #[tokio::test]
    async fn authentication_is_scoped_to_the_tls_hostname() {
        let first =
            MtlsConfigPtr::from_settings(Some(MTLS_HOSTNAME), "client", &"ab".repeat(32)).unwrap();
        let mut hosts = first.hosts.clone();
        hosts.insert("second.example".into(), hosts[MTLS_HOSTNAME].clone());
        hosts.insert("locked.example".into(), vec![]);
        let policy = MtlsConfigPtr::from_hosts(&hosts);
        let app = Router::new().route("/", get(|| async { "OK" })).layer(
            axum::middleware::from_fn_with_state(watch::channel(policy).1, enforce_hostname),
        );
        for (host, expected) in [
            (MTLS_HOSTNAME, StatusCode::OK),
            ("second.example", StatusCode::FORBIDDEN),
            ("locked.example", StatusCode::FORBIDDEN),
            ("public.example", StatusCode::OK),
        ] {
            let mut request = Request::builder()
                .header("host", host)
                .body(Body::empty())
                .unwrap();
            request
                .extensions_mut()
                .insert(MtlsAuthenticated(Some(first.clone())));
            assert_eq!(
                app.clone().oneshot(request).await.unwrap().status(),
                expected
            );
        }
    }

    #[tokio::test]
    async fn disabled_policy_allows_requests_without_client_authentication() {
        let app = Router::new().route("/", get(|| async { "OK" })).layer(
            axum::middleware::from_fn_with_state(watch::channel(None).1, enforce_hostname),
        );
        let request = Request::builder()
            .header("host", MTLS_HOSTNAME)
            .body(Body::empty())
            .unwrap();
        assert_eq!(StatusCode::OK, app.oneshot(request).await.unwrap().status());
    }

    #[tokio::test]
    async fn policy_updates_apply_to_existing_http_services() {
        let (updates, policy) = watch::channel(None);
        let app = Router::new().route("/", get(|| async { "OK" })).layer(
            axum::middleware::from_fn_with_state(policy, enforce_hostname),
        );
        let status = |authenticated| {
            let app = app.clone();
            async move {
                let mut request = Request::builder()
                    .header("host", MTLS_HOSTNAME)
                    .body(Body::empty())
                    .unwrap();
                request
                    .extensions_mut()
                    .insert(MtlsAuthenticated(authenticated));
                app.oneshot(request).await.unwrap().status()
            }
        };
        assert_eq!(StatusCode::OK, status(None).await);
        let initial = MtlsConfigPtr::from_settings(Some(MTLS_HOSTNAME), "client", &"ab".repeat(32));
        updates.send_replace(initial.clone());
        assert_eq!(StatusCode::FORBIDDEN, status(None).await);
        assert_eq!(StatusCode::OK, status(initial.clone()).await);
        for (host, cn, sha256) in [
            (MTLS_HOSTNAME, "client", "cd".repeat(32)),
            (MTLS_HOSTNAME, "another-client", "ab".repeat(32)),
        ] {
            let updated = MtlsConfigPtr::from_settings(Some(host), cn, &sha256);
            updates.send_replace(updated.clone());
            assert_eq!(StatusCode::FORBIDDEN, status(initial.clone()).await);
            assert_eq!(StatusCode::OK, status(updated).await);
        }
        let mut hosts = initial.as_ref().unwrap().hosts.clone();
        hosts.get_mut(MTLS_HOSTNAME).unwrap()[0].source_ips =
            vec!["192.0.2.0/24".to_owned().try_into().unwrap()];
        let updated = MtlsConfigPtr::from_hosts(&hosts);
        updates.send_replace(updated.clone());
        assert_eq!(StatusCode::FORBIDDEN, status(initial.clone()).await);
        assert_eq!(StatusCode::OK, status(updated).await);
        updates.send_replace(None);
        assert_eq!(StatusCode::OK, status(None).await);
    }

    #[tokio::test]
    async fn pinned_certificate_handshakes() {
        use openssl::asn1::Asn1Time;
        use openssl::hash::MessageDigest;
        use openssl::pkey::PKey;
        use openssl::rsa::Rsa;
        use openssl::x509::X509;
        use rustls::pki_types::PrivateKeyDer;
        use rustls::pki_types::PrivatePkcs8KeyDer;
        use rustls::pki_types::ServerName;
        use tokio::io::AsyncReadExt as _;
        use tokio::io::AsyncWriteExt as _;

        let key = PKey::from_rsa(Rsa::generate(2048).unwrap()).unwrap();
        let mut name = openssl::x509::X509NameBuilder::new().unwrap();
        name.append_entry_by_text("CN", "localhost").unwrap();
        let name = name.build();
        let mut cert = X509::builder().unwrap();
        cert.set_version(2).unwrap();
        cert.set_subject_name(&name).unwrap();
        cert.set_issuer_name(&name).unwrap();
        cert.set_pubkey(&key).unwrap();
        cert.set_not_before(&Asn1Time::days_from_now(0).unwrap())
            .unwrap();
        cert.set_not_after(&Asn1Time::days_from_now(1).unwrap())
            .unwrap();
        let san = openssl::x509::extension::SubjectAlternativeName::new()
            .dns("localhost")
            .build(&cert.x509v3_context(None, None))
            .unwrap();
        cert.append_extension(san).unwrap();
        cert.sign(&key, MessageDigest::sha256()).unwrap();
        let cert = CertificateDer::from(cert.build().to_der().unwrap());
        let key = key.private_key_to_pkcs8().unwrap();
        let private_key = || PrivateKeyDer::Pkcs8(PrivatePkcs8KeyDer::from(key.clone()));
        crypto_provider();

        // Exercise both the configured fingerprint and CN on real TLS handshakes.
        let sha256 = certificate_sha256(cert.as_ref());
        let wrong_sha256 = "00".repeat(32);
        // CN and fingerprint from separate entries must never combine into a match.
        let mut verifier = PinnedClientVerifier {
            peer_ip: "127.0.0.1".parse().unwrap(),
            clients: vec![
                MtlsClient {
                    cn: "localhost".into(),
                    sha256: wrong_sha256.clone(),
                    source_ips: vec![],
                },
                MtlsClient {
                    cn: "wrong-client".into(),
                    sha256: sha256.clone(),
                    source_ips: vec![],
                },
            ],
        };
        assert!(
            verifier
                .verify_client_cert(&cert, &[], UnixTime::now())
                .is_err()
        );
        verifier.clients.push(MtlsClient {
            cn: "localhost".into(),
            sha256: sha256.clone(),
            source_ips: vec![],
        });
        assert!(
            verifier
                .verify_client_cert(&cert, &[], UnixTime::now())
                .is_ok()
        );
        // A permitted source on a different certificate entry must not grant access.
        for client in &mut verifier.clients {
            client.source_ips = vec!["192.0.2.0/24".to_owned().try_into().unwrap()];
        }
        verifier.clients[0].source_ips.clear(); // Wrong fingerprint, unrestricted source.
        assert!(
            verifier
                .verify_client_cert(&cert, &[], UnixTime::now())
                .is_err()
        );
        verifier.clients.last_mut().unwrap().source_ips =
            vec!["127.0.0.1".to_owned().try_into().unwrap()];
        assert!(
            verifier
                .verify_client_cert(&cert, &[], UnixTime::now())
                .is_ok()
        );
        verifier.clients.clear();
        assert!(
            verifier
                .verify_client_cert(&cert, &[], UnixTime::now())
                .is_err()
        );

        for version in [&rustls::version::TLS12, &rustls::version::TLS13] {
            for (pin, client_cn, present_certificate, succeeds) in [
                (sha256.as_str(), "localhost", true, true),
                (sha256.as_str(), "localhost", false, false),
                (wrong_sha256.as_str(), "localhost", true, false),
                ("", "localhost", true, false),
                ("invalid", "localhost", true, false),
                (sha256.as_str(), "wrong-client", true, false),
                (sha256.as_str(), "", true, false),
            ] {
                let verifier = PinnedClientVerifier {
                    peer_ip: "127.0.0.1".parse().unwrap(),
                    clients: vec![MtlsClient {
                        cn: client_cn.into(),
                        sha256: pin.into(),
                        source_ips: vec![],
                    }],
                };
                let config = ServerConfig::builder_with_provider(crypto_provider().clone())
                    .with_safe_default_protocol_versions()
                    .unwrap()
                    .with_client_cert_verifier(Arc::new(verifier))
                    .with_single_cert(vec![cert.clone()], private_key())
                    .unwrap();
                let mut roots = rustls::RootCertStore::empty();
                roots.add(cert.clone()).unwrap();
                let client = rustls::ClientConfig::builder_with_provider(crypto_provider().clone())
                    .with_protocol_versions(&[version])
                    .unwrap()
                    .with_root_certificates(roots);
                let client = if present_certificate {
                    client
                        .with_client_auth_cert(vec![cert.clone()], private_key())
                        .unwrap()
                } else {
                    client.with_no_client_auth()
                };
                let (client_io, server_io) = tokio::io::duplex(16 * 1024);
                let server = async {
                    let mut stream = tokio_rustls::TlsAcceptor::from(Arc::new(config))
                        .accept(server_io)
                        .await?;
                    stream.write_all(b"X").await
                };
                let client = async {
                    let mut stream = tokio_rustls::TlsConnector::from(Arc::new(client))
                        .connect(ServerName::try_from("localhost").unwrap(), client_io)
                        .await?;
                    stream.read_u8().await
                };
                let (server, client) = tokio::join!(server, client);
                assert_eq!(server.is_ok(), succeeds);
                assert_eq!(client.is_ok(), succeeds);
            }
        }

        for version in [&rustls::version::TLS12, &rustls::version::TLS13] {
            for (bind, sources, succeeds) in [
                ("127.0.0.1:0", vec![], true),
                ("127.0.0.1:0", vec!["127.0.0.1"], true),
                ("127.0.0.1:0", vec!["127.0.0.0/8"], true),
                ("127.0.0.1:0", vec!["192.0.2.1", "127.0.0.1"], true),
                ("127.0.0.1:0", vec!["192.0.2.0/24"], false),
                ("127.0.0.1:0", vec!["::1"], false),
                ("[::1]:0", vec!["::1"], true),
                ("[::1]:0", vec!["2001:db8::/32"], false),
            ] {
                let public_config = ServerConfig::builder_with_provider(crypto_provider().clone())
                    .with_safe_default_protocol_versions()
                    .unwrap()
                    .with_no_client_auth()
                    .with_single_cert(vec![cert.clone()], private_key())
                    .unwrap();
                let policy = MtlsConfigPtr::from_hosts(&std::collections::BTreeMap::from([(
                    "localhost".into(),
                    vec![MtlsClient {
                        cn: "localhost".into(),
                        sha256: sha256.clone(),
                        source_ips: sources
                            .iter()
                            .map(|source| source.to_string().try_into().unwrap())
                            .collect(),
                    }],
                )]));
                let acceptor = super::super::http_or_https::HttpOrHttps::<(), _, _>::new(
                    HostnameTlsAcceptor {
                        tls: RustlsConfig::from_config(Arc::new(public_config)),
                        mtls: watch::channel(policy).1,
                    },
                    axum_server::accept::DefaultAcceptor,
                );
                let listener = tokio::net::TcpListener::bind(bind).await.unwrap();
                let address = listener.local_addr().unwrap();
                let mut roots = rustls::RootCertStore::empty();
                roots.add(cert.clone()).unwrap();
                let client_config =
                    rustls::ClientConfig::builder_with_provider(crypto_provider().clone())
                        .with_protocol_versions(&[version])
                        .unwrap()
                        .with_root_certificates(roots)
                        .with_client_auth_cert(vec![cert.clone()], private_key())
                        .unwrap();
                let server = async {
                    let (stream, _) = listener.accept().await?;
                    let (mut stream, _) = acceptor.accept(stream, ()).await?;
                    stream.write_all(b"X").await
                };
                let client = async {
                    let stream = tokio::net::TcpStream::connect(address).await?;
                    let mut stream = tokio_rustls::TlsConnector::from(Arc::new(client_config))
                        .connect(ServerName::try_from("localhost").unwrap(), stream)
                        .await?;
                    stream.read_u8().await
                };
                let (server, client) =
                    tokio::time::timeout(std::time::Duration::from_secs(5), async {
                        tokio::join!(server, client)
                    })
                    .await
                    .unwrap();
                assert_eq!(server.is_ok(), succeeds, "{bind}: {sources:?}");
                assert_eq!(client.is_ok(), succeeds, "{bind}: {sources:?}");
            }
        }
    }
}
