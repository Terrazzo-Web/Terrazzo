//! Hostname-specific client certificate authentication settings.

/// The exact client certificate and subject CN accepted on one TLS hostname.
#[derive(Clone, Debug)]
pub struct MtlsConfig {
    pub host: String,
    pub client_cn: String,
    /// Hexadecimal SHA-256 of the entire DER-encoded leaf certificate.
    pub client_sha256: String,
}

impl MtlsConfig {
    /// An empty host disables mTLS. Empty client settings reject every certificate.
    pub fn from_settings(host: Option<&str>, client_cn: &str, client_sha256: &str) -> Option<Self> {
        let Some(host) = host else {
            return None;
        };
        Some(Self {
            host: host.trim_end_matches('.').to_ascii_lowercase(),
            client_cn: client_cn.to_owned(),
            client_sha256: client_sha256.replace(':', "").to_ascii_lowercase(),
        })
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
        assert!(MtlsConfig::from_settings("", "", "").is_none());
        let config = MtlsConfig::from_settings("secure.example", "", "").unwrap();
        assert!(config.client_cn.is_empty());
        assert!(config.client_sha256.is_empty());
        let config =
            MtlsConfig::from_settings("Secure.Example.", "client", &["AB"; 32].join(":")).unwrap();
        assert_eq!("ab".repeat(32), config.client_sha256);
        assert_eq!("client", config.client_cn);
        assert!(config.requires_mtls("SECURE.EXAMPLE."));
        assert!(!config.requires_mtls("secure.example.attacker.example"));
    }
}
