use std::path::Path;

use trz_gateway_common::p2p::GOOGLE_STUN;

pub fn server_toml(pid_file: &Path, _port: u16, root_ca: &Path, trash: &Path) -> String {
    format!(
        r#"
[server]
host = "localhost"
ports = [0, 0]
pidfile = "{pid_file}"

[server.terminal]
state_directory = "terminals"
shell = "echo \"Welcome to Test Environment\"; exec /bin/bash -i"

[server.editor]
trash = "{trash}"

[server.tls]
private_root_ca = "{root_ca}"
renewal_threshold = "30days"

[server.auth.tokens]
lifetime = "5m"
refresh_threshold = "4m 50s"

[server.reload]
watch = true

[server.reload.poll_strategy]
fixed = "1h"
	"#,
        pid_file = toml_path(pid_file),
        root_ca = toml_path(root_ca),
        trash = toml_path(trash),
    )
}

pub fn client_toml(
    pid_file: &Path,
    root_ca: &Path,
    root_ca_cert: &Path,
    client_cert: &Path,
    gateway_endpoint: &str,
    trash: &Path,
) -> String {
    format!(
        r#"
[server]
host = "localhost"
ports = [0, 0]
pidfile = "{pid_file}"

[server.terminal]
state_directory = "terminals"

[server.editor]
trash = "{trash}"

[server.tls]
private_root_ca = "{root_ca}"
renewal_threshold = "30days"

[server.auth.tokens]
lifetime = "5m"
refresh_threshold = "4m 50s"

[server.reload]
watch = true

[server.reload.poll_strategy]
fixed = "1h"

[mesh]
client_name = "{client_name}"

[mesh.gateway]
url = "https://{gateway_endpoint}"
root_ca = "{root_ca_cert}"

[mesh.identity]
certificate = "{client_cert}"
renewal_threshold = "30days"

[mesh.retry_strategy]
fixed = "1s"
"#,
        pid_file = toml_path(pid_file),
        root_ca = toml_path(root_ca),
        client_name = "test-client",
        gateway_endpoint = gateway_endpoint,
        root_ca_cert = toml_path(root_ca_cert),
        client_cert = toml_path(client_cert),
        trash = toml_path(trash),
    )
}

pub fn server_p2p_toml(
    pid_file: &Path,
    port: u16,
    root_ca: &Path,
    trash: &Path,
    signaling_endpoint: &str,
    server_name: &str,
) -> String {
    format!(
        r#"{}

[server.p2p_registration]
signaling_url = "http://{signaling_endpoint}"
server_name = "{server_name}"
handshake_timeout = "30s"
max_sessions = 8

[[server.p2p_registration.ice_servers]]
urls = ["{GOOGLE_STUN}"]

[server.p2p_registration.retry_strategy]
fixed = "250ms"
"#,
        server_toml(pid_file, port, root_ca, trash),
    )
}

pub fn client_p2p_toml(
    pid_file: &Path,
    root_ca: &Path,
    gateway_pki: &Path,
    client_cert: &Path,
    signaling_endpoint: &str,
    server_name: &str,
    trash: &Path,
) -> String {
    format!(
        r#"
[server]
host = "localhost"
ports = [0, 0]
pidfile = "{pid_file}"

[server.terminal]
state_directory = "terminals"

[server.editor]
trash = "{trash}"

[server.tls]
private_root_ca = "{root_ca}"
renewal_threshold = "30days"

[server.auth.tokens]
lifetime = "5m"
refresh_threshold = "4m 50s"

[server.reload]
watch = true

[server.reload.poll_strategy]
fixed = "1h"

[mesh]
client_name = "test-client"
# Used as the gateway's TLS hostname. WebRTC provides the connection,
# so this URL intentionally does not specify a directly reachable TCP port.
[mesh.gateway]
url = "https://localhost"
root_ca = "{gateway_pki}"

[mesh.identity]
certificate = "{client_cert}"
renewal_threshold = "30days"

[mesh.web_rtc]
signaling_url = "http://{signaling_endpoint}"
server_name = "{server_name}"
signaling_timeout = "10s"
handshake_timeout = "30s"
connect_timeout = "45s"

[[mesh.web_rtc.ice_servers]]
urls = ["{GOOGLE_STUN}"]

[mesh.retry_strategy]
fixed = "1s"
"#,
        pid_file = toml_path(pid_file),
        root_ca = toml_path(root_ca),
        gateway_pki = toml_path(gateway_pki),
        client_cert = toml_path(client_cert),
        signaling_endpoint = signaling_endpoint,
        server_name = server_name,
        trash = toml_path(trash),
    )
}

fn toml_path(path: &Path) -> String {
    path.display().to_string().replace('\\', "\\\\")
}
