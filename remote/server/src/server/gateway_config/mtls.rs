//! Hostname-specific client certificate authentication settings.

use std::collections::BTreeMap;

use autoclone::envelope;
use serde::Deserialize;
use serde::Serialize;

/// One accepted certificate identity. Both fields must match the same certificate.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct MtlsClient {
    pub cn: String,
    /// Hexadecimal SHA-256 of the entire DER-encoded leaf certificate.
    pub sha256: String,
}

/// Client certificate allowlists indexed by TLS hostname.
#[envelope]
#[derive(Debug)]
pub struct MtlsConfig {
    pub hosts: BTreeMap<String, Vec<MtlsClient>>,
}

impl MtlsConfigPtr {
    /// An empty map disables mTLS. An empty client list rejects every certificate.
    pub fn from_hosts(hosts: &BTreeMap<String, Vec<MtlsClient>>) -> Option<Self> {
        if hosts.is_empty() {
            return None;
        }
        let mut normalized = BTreeMap::<String, Vec<MtlsClient>>::new();
        for (host, clients) in hosts {
            normalized
                .entry(host.trim_end_matches('.').to_ascii_lowercase())
                .or_default()
                .extend(clients.iter().map(|client| MtlsClient {
                    cn: client.cn.clone(),
                    sha256: client.sha256.replace(':', "").to_ascii_lowercase(),
                }));
        }
        Some(MtlsConfig { hosts: normalized }.into())
    }

    #[cfg(test)]
    pub fn from_settings(host: Option<&str>, cn: &str, sha256: &str) -> Option<Self> {
        Self::from_hosts(&BTreeMap::from([(
            host?.to_owned(),
            vec![MtlsClient {
                cn: cn.into(),
                sha256: sha256.into(),
            }],
        )]))
    }

    pub(crate) fn clients(&self, host: &str) -> Option<&Vec<MtlsClient>> {
        self.hosts
            .get(&host.trim_end_matches('.').to_ascii_lowercase())
    }

    pub(crate) fn requires_mtls(&self, host: &str) -> bool {
        self.clients(host).is_some()
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn hosts_and_fingerprints_are_normalized() {
        assert!(MtlsConfigPtr::from_hosts(&BTreeMap::new()).is_none());
        let config = MtlsConfigPtr::from_hosts(&BTreeMap::from([
            (
                "Secure.Example.".into(),
                vec![MtlsClient {
                    cn: "client".into(),
                    sha256: ["AB"; 32].join(":"),
                }],
            ),
            ("other.example".into(), vec![]),
        ]))
        .unwrap();
        assert_eq!(
            config.clients("SECURE.EXAMPLE.").unwrap()[0].sha256,
            "ab".repeat(32)
        );
        assert_eq!(config.clients("secure.example").unwrap()[0].cn, "client");
        assert!(config.requires_mtls("other.example"));
        assert!(!config.requires_mtls("secure.example.attacker.example"));
    }
}
