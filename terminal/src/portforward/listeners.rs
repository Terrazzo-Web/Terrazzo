use server_fn::Http;
use server_fn::ServerFnError;
use server_fn::codec::Json;
use terrazzo::server;

use crate::api::client_address::ClientAddress;

pub fn is_localhost(host: &str) -> bool {
    let host = host.trim().trim_end_matches('.');
    host.eq_ignore_ascii_case("localhost")
        || host
            .trim_matches(['[', ']'])
            .parse::<std::net::IpAddr>()
            .is_ok_and(|ip| ip.is_loopback())
}

/// Query the destination relative to the node that owns this forwarding rule.
#[server(protocol = Http<Json, Json>)]
#[cfg_attr(feature = "server", nameth::nameth)]
pub async fn listening_ports(
    remote: ClientAddress,
    destination: ClientAddress,
    host: String,
) -> Result<Vec<u16>, ServerFnError> {
    // Routes consume hops from the end: reach the rule's node first, then its destination.
    let destination = destination
        .iter()
        .chain(remote.iter())
        .cloned()
        .collect::<Vec<_>>();
    Ok(backend::LISTENING_PORTS_FN
        .call(destination.into(), host)
        .await?)
}

#[cfg(feature = "server")]
mod backend {
    use std::collections::BTreeSet;
    use std::net::IpAddr;
    #[cfg(target_os = "macos")]
    use std::time::Duration;

    use crate::backend::client_service::remote_fn_service;

    remote_fn_service::unary::declare_remote_fn!(
        LISTENING_PORTS_FN,
        super::LISTENING_PORTS,
        String,
        Vec<u16>,
        |_server, host| async move {
            if !super::is_localhost(&host) {
                return Err(tonic::Status::invalid_argument("Expected a loopback host"));
            }
            discover(&host)
                .await
                .map_err(|error| tonic::Status::unavailable(error.to_string()))
        }
    );

    fn reachable(address: IpAddr, host: &str) -> bool {
        if address.is_unspecified() {
            return true;
        }
        let host = host.trim().trim_end_matches('.').trim_matches(['[', ']']);
        if host.eq_ignore_ascii_case("localhost") {
            address == IpAddr::V4(std::net::Ipv4Addr::LOCALHOST)
                || address == IpAddr::V6(std::net::Ipv6Addr::LOCALHOST)
        } else {
            host.parse::<IpAddr>().is_ok_and(|host| address == host)
        }
    }

    #[cfg(target_os = "linux")]
    async fn discover(host: &str) -> std::io::Result<Vec<u16>> {
        let mut ports = BTreeSet::new();
        let mut available = false;
        for path in ["/proc/net/tcp", "/proc/net/tcp6"] {
            if let Ok(table) = tokio::fs::read_to_string(path).await {
                available = true;
                ports.extend(parse_proc(&table, host));
            }
        }
        if !available {
            return Err(std::io::Error::other("TCP listener tables are unavailable"));
        }
        Ok(ports.into_iter().collect())
    }

    #[cfg(target_os = "macos")]
    async fn discover(host: &str) -> std::io::Result<Vec<u16>> {
        let mut command = tokio::process::Command::new("/usr/sbin/lsof");
        command
            .args(["-nP", "-a", "-iTCP", "-sTCP:LISTEN", "-Fn"])
            .kill_on_drop(true);
        let output = tokio::time::timeout(Duration::from_secs(3), command.output())
            .await
            .map_err(|_| std::io::Error::other("Listener discovery timed out"))??;
        // lsof returns 1 when no sockets match.
        if !output.status.success()
            && !(output.status.code() == Some(1) && output.stderr.is_empty())
        {
            return Err(std::io::Error::other("Listener discovery is unavailable"));
        }
        Ok(parse_lsof(&String::from_utf8_lossy(&output.stdout), host))
    }

    #[cfg(any(target_os = "linux", test))]
    fn parse_proc(table: &str, host: &str) -> Vec<u16> {
        table
            .lines()
            .filter_map(|line| {
                let columns = line.split_whitespace().collect::<Vec<_>>();
                if columns.get(3) != Some(&"0A") {
                    return None;
                }
                let (address, port) = columns.get(1)?.split_once(':')?;
                let port = u16::from_str_radix(port, 16).ok()?;
                let address = match address.len() {
                    8 => IpAddr::from(u32::from_str_radix(address, 16).ok()?.to_ne_bytes()),
                    32 => {
                        let mut bytes = [0; 16];
                        for (index, chunk) in bytes.chunks_mut(4).enumerate() {
                            chunk.copy_from_slice(
                                &u32::from_str_radix(&address[index * 8..index * 8 + 8], 16)
                                    .ok()?
                                    .to_ne_bytes(),
                            );
                        }
                        IpAddr::from(bytes)
                    }
                    _ => return None,
                };
                (port != 0 && reachable(address, host)).then_some(port)
            })
            .collect()
    }

    #[cfg(any(target_os = "macos", test))]
    fn parse_lsof(output: &str, host: &str) -> Vec<u16> {
        output
            .lines()
            .filter_map(|line| {
                let (address, port) = line.strip_prefix('n')?.rsplit_once(':')?;
                let port = port.parse::<u16>().ok()?;
                let matches = address == "*"
                    || address
                        .trim_matches(['[', ']'])
                        .parse::<IpAddr>()
                        .is_ok_and(|ip| reachable(ip, host));
                (port != 0 && matches).then_some(port)
            })
            .collect::<BTreeSet<_>>()
            .into_iter()
            .collect()
    }

    #[cfg(test)]
    mod tests {
        use super::*;

        #[test]
        fn lsof_filters_and_deduplicates_listeners() {
            let output = "p1\nn*:3100\nn127.0.0.1:8080\nn[::1]:8080\nn192.168.1.2:9090\nn*:3100\n";
            assert_eq!(parse_lsof(output, "localhost"), vec![3100, 8080]);
            assert_eq!(
                parse_lsof("n[::1]:8080\nn127.0.0.1:3000", "127.0.0.1"),
                vec![3000]
            );
        }

        #[test]
        fn proc_only_suggests_reachable_tcp_listeners() {
            let table = "sl local_address rem_address st\n0: 0100007F:1F90 00000000:0000 0A\n1: 00000000:0C1C 00000000:0000 0A\n2: 0201A8C0:2382 00000000:0000 0A\n3: 0100007F:0016 00000000:0000 01\n4: 00000000000000000000000001000000:20FB 00000000000000000000000000000000:0000 0A";
            assert_eq!(parse_proc(table, "localhost"), vec![8080, 3100, 8443]);
        }
    }
}
