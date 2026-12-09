//! Hostname-specific client certificate authentication settings.

use std::sync::Arc;

use autoclone::envelope;

/// The exact client certificate and subject CN accepted on one TLS hostname.
#[envelope]
#[derive(Debug)]
pub struct MtlsConfig {
    pub host: Arc<str>,
    pub mtls_client_cn: Arc<str>,
    /// Hexadecimal SHA-256 of the entire DER-encoded leaf certificate.
    pub mtls_client_sha256: Arc<str>,
}

impl MtlsConfigPtr {
    /// An empty host disables mTLS. Empty client settings reject every certificate.
    pub fn from_settings(
        mtls_host: Option<&str>,
        mtls_client_cn: &str,
        mtls_client_sha256: &str,
    ) -> Option<Self> {
        Some(
            MtlsConfig {
                host: mtls_host?.trim_end_matches('.').to_ascii_lowercase().into(),
                mtls_client_cn: mtls_client_cn.into(),
                mtls_client_sha256: mtls_client_sha256
                    .replace(':', "")
                    .to_ascii_lowercase()
                    .into(),
            }
            .into(),
        )
    }

    pub(crate) fn requires_mtls(&self, host: &str) -> bool {
        host.trim_end_matches('.').eq_ignore_ascii_case(&self.host)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn only_an_empty_host_disables_mtls() {
        assert!(MtlsConfigPtr::from_settings(None, "", "").is_none());
        let config = MtlsConfigPtr::from_settings("secure.example".into(), "", "").unwrap();
        assert!(config.mtls_client_cn.is_empty());
        assert!(config.mtls_client_sha256.is_empty());
        let config =
            MtlsConfigPtr::from_settings("Secure.Example.".into(), "client", &["AB"; 32].join(":"))
                .unwrap();
        assert_eq!("ab".repeat(32), config.mtls_client_sha256.as_ref());
        assert_eq!("client", config.mtls_client_cn.as_ref());
        assert!(config.requires_mtls("SECURE.EXAMPLE."));
        assert!(!config.requires_mtls("secure.example.attacker.example"));
    }
}
