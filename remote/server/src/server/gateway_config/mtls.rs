//! Hostname-specific client certificate authentication settings.

use std::collections::BTreeMap;
use std::net::IpAddr;

use autoclone::envelope;
use serde::Deserialize;
use serde::Serialize;

pub mod source_ip;

use self::source_ip::SourceIp;

/// One accepted certificate identity. Both fields must match the same certificate.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct MtlsClient {
    pub cn: String,
    /// Hexadecimal SHA-256 of the entire DER-encoded leaf certificate.
    pub sha256: String,
    /// Allowed TCP peer addresses or CIDR ranges. An omitted or empty list allows any source.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub source_ips: Vec<SourceIp>,
}

impl MtlsClient {
    pub(crate) fn allows_source(&self, ip: IpAddr) -> bool {
        self.source_ips.is_empty() || self.source_ips.iter().any(|source| source.contains(ip))
    }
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
                    source_ips: client.source_ips.clone(),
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
                source_ips: vec![],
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
    fn invalid_source_ranges_reject_the_config() {
        let config = r#"{"cn":"client","sha256":"abcdef","source_ips":["192.0.2.0/33"]}"#;
        assert!(serde_json::from_str::<MtlsClient>(config).is_err());
        for config in [
            r#"{"cn":"client","sha256":"abcdef"}"#,
            r#"{"cn":"client","sha256":"abcdef","source_ips":[]}"#,
        ] {
            let client: MtlsClient = serde_json::from_str(config).unwrap();
            assert!(client.allows_source("192.0.2.7".parse().unwrap()));
            assert!(client.allows_source("2001:db8::7".parse().unwrap()));
        }
    }

    #[test]
    fn hosts_and_fingerprints_are_normalized() {
        assert!(MtlsConfigPtr::from_hosts(&BTreeMap::new()).is_none());
        let config = MtlsConfigPtr::from_hosts(&BTreeMap::from([
            (
                "Secure.Example.".into(),
                vec![MtlsClient {
                    cn: "client".into(),
                    sha256: ["AB"; 32].join(":"),
                    source_ips: vec![],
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
