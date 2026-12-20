use server_fn::Http;
use server_fn::ServerFnError;
use server_fn::codec::Json;
use terrazzo::server;

use crate::api::client_address::ClientAddress;

#[derive(Clone, Debug, PartialEq, Eq, serde::Serialize, serde::Deserialize)]
pub struct ListeningPort {
    pub port: u16,
    pub process_name: Option<String>,
}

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
#[cfg_attr(feature = "port-forward-server", nameth::nameth)]
pub async fn listening_ports(
    remote: ClientAddress,
    destination: ClientAddress,
    host: String,
) -> Result<Vec<ListeningPort>, ServerFnError> {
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

#[cfg(feature = "port-forward-server")]
mod backend {
    use std::collections::BTreeMap;
    use std::collections::BTreeSet;
    use std::net::IpAddr;

    use netstat2::AddressFamilyFlags;
    use netstat2::ProtocolFlags;
    use netstat2::ProtocolSocketInfo;
    use netstat2::TcpState;
    use netstat2::get_sockets_info;
    use sysinfo::Pid;
    use sysinfo::ProcessesToUpdate;
    use sysinfo::System;

    use crate::backend::client_service::remote_fn_service;

    remote_fn_service::unary::declare_remote_fn!(
        LISTENING_PORTS_FN,
        super::LISTENING_PORTS,
        String,
        Vec<super::ListeningPort>,
        |_server, host| async move {
            if !super::is_localhost(&host) {
                return Err(tonic::Status::invalid_argument("Expected a loopback host"));
            }
            tokio::task::spawn_blocking(move || discover(&host))
                .await
                .map_err(|error| tonic::Status::internal(error.to_string()))?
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

    fn discover(host: &str) -> std::io::Result<Vec<super::ListeningPort>> {
        let sockets = get_sockets_info(
            AddressFamilyFlags::IPV4 | AddressFamilyFlags::IPV6,
            ProtocolFlags::TCP,
        )
        .map_err(std::io::Error::other)?;
        let mut processes = System::new().map_err(std::io::Error::other)?;
        processes.refresh_processes(ProcessesToUpdate::All, true);

        let mut listeners = BTreeMap::<u16, BTreeSet<String>>::new();
        for socket in sockets {
            let netstat2::SocketInfo {
                protocol_socket_info,
                associated_pids,
                ..
            } = socket;
            let ProtocolSocketInfo::Tcp(tcp) = protocol_socket_info else {
                continue;
            };
            if tcp.state != TcpState::Listen
                || tcp.local_port == 0
                || !reachable(tcp.local_addr, host)
            {
                continue;
            }
            let names = listeners.entry(tcp.local_port).or_default();
            for pid in associated_pids {
                if let Some(process) = processes.process(Pid::from_u32(pid)) {
                    let name = process.name();
                    if !name.is_empty() {
                        names.insert(name.to_string_lossy().into_owned());
                    }
                }
            }
        }
        Ok(listeners
            .into_iter()
            .map(|(port, names)| super::ListeningPort {
                port,
                process_name: (!names.is_empty())
                    .then(|| names.into_iter().collect::<Vec<_>>().join(", ")),
            })
            .collect())
    }

    #[cfg(test)]
    mod tests {
        use super::*;

        #[test]
        fn localhost_matches_loopback_and_wildcard_addresses() {
            assert!(reachable(
                IpAddr::V4(std::net::Ipv4Addr::LOCALHOST),
                "localhost"
            ));
            assert!(reachable(
                IpAddr::V6(std::net::Ipv6Addr::LOCALHOST),
                "localhost"
            ));
            assert!(reachable(
                IpAddr::V4(std::net::Ipv4Addr::UNSPECIFIED),
                "127.0.0.1"
            ));
            assert!(!reachable(
                IpAddr::V4(std::net::Ipv4Addr::new(192, 168, 1, 2)),
                "127.0.0.1"
            ));
        }

        #[test]
        fn identifies_process_for_local_listener() {
            let listener = std::net::TcpListener::bind("127.0.0.1:0").unwrap();
            let port = listener.local_addr().unwrap().port();

            let discovered = discover("localhost").unwrap();
            let listener = discovered.iter().find(|listener| listener.port == port);

            assert!(listener.is_some_and(|listener| listener.process_name.is_some()));
        }
    }
}
