//! Validated source IP addresses and CIDR ranges for mTLS client entries.

use std::net::IpAddr;

use ipnet::IpNet;
use serde::Deserialize;
use serde::Serialize;

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(try_from = "String", into = "String")]
pub struct SourceIp(IpNet);

impl SourceIp {
    pub(super) fn contains(&self, ip: IpAddr) -> bool {
        self.0.contains(&ip.to_canonical())
    }
}

impl TryFrom<String> for SourceIp {
    type Error = ipnet::AddrParseError;

    fn try_from(value: String) -> Result<Self, Self::Error> {
        let network = match value.parse::<IpAddr>() {
            Ok(ip) => IpNet::from(ip.to_canonical()),
            Err(_) => value.parse::<IpNet>()?,
        };
        // Treat IPv4-mapped IPv6 peers and ranges consistently with native IPv4.
        let network = match network {
            IpNet::V6(network) if network.prefix_len() >= 96 => {
                match network.addr().to_ipv4_mapped() {
                    Some(ip) => IpNet::new(ip.into(), network.prefix_len() - 96)
                        .expect("mapped IPv4 prefix is within 0..=32"),
                    None => network.into(),
                }
            }
            network => network,
        };
        Ok(Self(network))
    }
}

impl From<SourceIp> for String {
    fn from(value: SourceIp) -> Self {
        value.0.to_string()
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn exact_addresses_and_cidr_boundaries() {
        for (source, allowed, denied) in [
            ("192.0.2.7", "192.0.2.7", "192.0.2.8"),
            ("192.0.2.0/24", "192.0.2.255", "192.0.3.0"),
            ("192.0.2.7/32", "192.0.2.7", "192.0.2.8"),
            ("2001:db8::7", "2001:db8::7", "2001:db8::8"),
            ("2001:db8::/32", "2001:db8:ffff::1", "2001:db9::1"),
            ("2001:db8::7/128", "2001:db8::7", "2001:db8::8"),
            ("0.0.0.0/0", "203.0.113.1", "2001:db8::1"),
            ("::/0", "2001:db8::1", "192.0.2.7"),
            ("192.0.2.0/24", "::ffff:192.0.2.7", "::ffff:192.0.3.7"),
            ("::ffff:192.0.2.0/120", "192.0.2.7", "192.0.3.7"),
        ] {
            let source = SourceIp::try_from(source.to_owned()).unwrap();
            assert!(
                source.contains(allowed.parse().unwrap()),
                "{source:?}: {allowed}"
            );
            assert!(
                !source.contains(denied.parse().unwrap()),
                "{source:?}: {denied}"
            );
        }
        for invalid in [
            "",
            "example.com",
            "192.0.2.1/33",
            "::1/129",
            "192.0.2.1/no",
            "192.0.2.1/24/1",
        ] {
            assert!(SourceIp::try_from(invalid.to_owned()).is_err(), "{invalid}");
        }
    }
}
