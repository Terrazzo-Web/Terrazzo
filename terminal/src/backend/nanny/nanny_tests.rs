use std::io::Read as _;
use std::io::Write as _;
use std::net::TcpListener;
use std::sync::Arc;
use std::sync::Mutex;
use std::thread;
use std::time::Instant;

use super::*;

fn config(check_interval: Duration) -> Arc<ServerConfig> {
    let config = crate::backend::config::ConfigFile::default().merge(&Default::default());
    let mut config = config.server.clone();
    let server = Arc::make_mut(&mut config);
    server.nanny_check_interval = check_interval;
    server.nanny_restart_delay = Duration::from_millis(20);
    config
}

// A real local HTTP server mocks GitHub metadata and assets. The upgraded program
// is a shell script, so these tests never launch the web server or contact GitHub.
struct Mock {
    extension: &'static str,
    url: String,
    response: Arc<Mutex<Vec<u8>>>,
    checksum: Arc<Mutex<Vec<u8>>>,
}

impl Mock {
    fn new(script: &[u8], extension: &'static str) -> Self {
        let mut archive = tar::Builder::new(Vec::new());
        let mut header = tar::Header::new_gnu();
        header.set_size(script.len() as u64);
        header.set_mode(0o755);
        header.set_cksum();
        archive
            .append_data(&mut header, "terrazzo-terminal", script)
            .unwrap();
        let archive = archive.into_inner().unwrap();
        let archive = match extension {
            "gz" => {
                let mut gzip =
                    flate2::write::GzEncoder::new(Vec::new(), flate2::Compression::default());
                gzip.write_all(&archive).unwrap();
                gzip.finish().unwrap()
            }
            "xz" => {
                let mut xz =
                    lzma_rust2::XzWriter::new(Vec::new(), lzma_rust2::XzOptions::with_preset(1))
                        .unwrap();
                xz.write_all(&archive).unwrap();
                xz.finish().unwrap()
            }
            _ => panic!("Unsupported test archive format"),
        };
        let checksum = format!(
            "{}  terrazzo-terminal-{RELEASE_PLATFORM}-9.0.0.tar.{extension}\n",
            sha256(&archive),
        );
        let listener = TcpListener::bind("127.0.0.1:0").unwrap();
        let url = format!("http://{}", listener.local_addr().unwrap());
        let response = Arc::new(Mutex::new(b"[]".to_vec()));
        let metadata = response.clone();
        let data = archive.clone();
        let checksum = Arc::new(Mutex::new(checksum.into_bytes()));
        let sums = checksum.clone();
        // Bounded server lifetime, even if a test assertion panics.
        listener.set_nonblocking(true).unwrap();
        thread::spawn(move || {
            let deadline = Instant::now() + Duration::from_secs(20);
            while Instant::now() < deadline {
                let Ok((mut stream, _)) = listener.accept() else {
                    thread::sleep(Duration::from_millis(5));
                    continue;
                };
                // Accepted sockets inherit nonblocking mode on macOS.
                stream.set_nonblocking(false).unwrap();
                stream
                    .set_read_timeout(Some(Duration::from_secs(1)))
                    .unwrap();
                // TCP reads can split the request anywhere, including inside its path.
                let mut reader = std::io::BufReader::new(&mut stream);
                let mut request = Vec::new();
                while !request.ends_with(b"\r\n\r\n") && request.len() < 4096 {
                    let mut byte = [0];
                    if reader.read(&mut byte).unwrap_or(0) == 0 {
                        break;
                    }
                    request.extend_from_slice(&byte);
                }
                let request = String::from_utf8_lossy(&request);
                let body = if request.starts_with("GET /archive ") {
                    data.clone()
                } else if request.starts_with("GET /checksum ") {
                    sums.lock().unwrap().clone()
                } else {
                    metadata.lock().unwrap().clone()
                };
                let _ = write!(
                    stream,
                    "HTTP/1.1 200 OK\r\nContent-Length: {}\r\nConnection: close\r\n\r\n",
                    body.len()
                );
                let _ = stream.write_all(&body);
            }
        });
        Self {
            extension,
            url,
            response,
            checksum,
        }
    }

    fn publish(&self) {
        let extension = self.extension;
        *self.response.lock().unwrap() = serde_json::to_vec(&serde_json::json!([{
            "tag_name": "v9.0.0", "draft": false, "prerelease": false,
            "assets": [
                {"name": format!("terrazzo-terminal-{RELEASE_PLATFORM}-9.0.0.tar.{extension}"), "browser_download_url": format!("{}/archive", self.url)},
                {"name": "SHA256SUMS", "browser_download_url": format!("{}/checksum", self.url)}
            ]
        }])).unwrap();
    }

    fn source(&self) -> Github {
        Github {
            client: reqwest::Client::builder()
                .no_proxy()
                .timeout(Duration::from_secs(2))
                .build()
                .unwrap(),
            url: self.url.clone(),
        }
    }
}

async fn lines(path: &Path, count: usize) -> Vec<String> {
    tokio::time::timeout(Duration::from_secs(8), async {
        loop {
            let lines: Vec<_> = std::fs::read_to_string(path)
                .unwrap_or_default()
                .lines()
                .map(str::to_owned)
                .collect();
            if lines.len() >= count {
                return lines;
            }
            tokio::time::sleep(Duration::from_millis(10)).await;
        }
    })
    .await
    .expect("Timed out waiting for supervised process")
}

#[tokio::test]
async fn restarts_killed_child_then_downloads_and_runs_upgrade_with_same_arguments() {
    let directory = tempfile::tempdir().unwrap();
    let log = directory.path().join("launches");
    let old = directory.path().join("old");
    let script = |label| {
        format!(
            "#!/bin/sh\nprintf '%s %s %s\\n' '{label}' \"$$\" \"$*\" >> \"$1\"\nexec sleep 60\n"
        )
    };
    std::fs::write(&old, script("old")).unwrap();
    std::fs::set_permissions(&old, std::fs::Permissions::from_mode(0o700)).unwrap();
    let mock = Mock::new(script("new").as_bytes(), "gz");
    let (shutdown, stopped) = tokio::sync::oneshot::channel();
    let args = vec![
        log.as_os_str().to_owned(),
        "--config-file".into(),
        "a config.toml".into(),
        "--port".into(),
        "1234".into(),
    ];
    let task_directory = directory.path().to_owned();
    let source = mock.source();
    let task = tokio::spawn(async move {
        supervise(
            old,
            args,
            Version::new(1, 0, 0),
            source,
            &task_directory,
            config(Duration::from_millis(40)),
            async {
                let _ = stopped.await;
            },
        )
        .await
    });
    let first = lines(&log, 1).await;
    let pid: i32 = first[0].split_whitespace().nth(1).unwrap().parse().unwrap();
    nix::sys::signal::kill(
        nix::unistd::Pid::from_raw(pid),
        nix::sys::signal::Signal::SIGKILL,
    )
    .unwrap();
    let second = lines(&log, 2).await;
    assert!(second[1].starts_with("old "));
    mock.publish();
    let third = lines(&log, 3).await;
    assert!(third[2].starts_with("new "));
    assert!(
        std::fs::read_to_string(directory.path().join("old"))
            .unwrap()
            .contains("'new'")
    );
    let previous_pid: i32 = second[1]
        .split_whitespace()
        .nth(1)
        .unwrap()
        .parse()
        .unwrap();
    assert!(nix::sys::signal::kill(nix::unistd::Pid::from_raw(previous_pid), None).is_err());
    assert_eq!(
        third[0].splitn(3, ' ').nth(2),
        third[2].splitn(3, ' ').nth(2)
    );
    let upgraded_pid: i32 = third[2].split_whitespace().nth(1).unwrap().parse().unwrap();
    nix::sys::signal::kill(
        nix::unistd::Pid::from_raw(upgraded_pid),
        nix::sys::signal::Signal::SIGKILL,
    )
    .unwrap();
    assert!(lines(&log, 4).await[3].starts_with("new "));
    shutdown.send(()).unwrap();
    task.await.unwrap().unwrap();
    let launches = lines(&log, 4).await;
    let last_pid: i32 = launches[3]
        .split_whitespace()
        .nth(1)
        .unwrap()
        .parse()
        .unwrap();
    assert!(nix::sys::signal::kill(nix::unistd::Pid::from_raw(last_pid), None).is_err());
    let count = launches.len();
    tokio::time::sleep(Duration::from_millis(100)).await;
    assert_eq!(lines(&log, 4).await.len(), count);
}

#[tokio::test]
async fn rejects_bad_checksum_without_staging_and_ignores_old_or_incomplete_releases() {
    let directory = tempfile::tempdir().unwrap();
    let mock = Mock::new(b"#!/bin/sh\nexit 0\n", "gz");
    mock.publish();
    assert!(
        mock.source()
            .check(Version::new(9, 0, 0), directory.path())
            .await
            .unwrap()
            .is_none()
    );
    let mut metadata: serde_json::Value =
        serde_json::from_slice(&mock.response.lock().unwrap()).unwrap();
    metadata[0]["assets"][0]["name"] = "wrong-platform.tar.gz".into();
    *mock.response.lock().unwrap() = serde_json::to_vec(&metadata).unwrap();
    assert!(
        mock.source()
            .check(Version::new(1, 0, 0), directory.path())
            .await
            .unwrap()
            .is_none()
    );
    mock.publish();
    *mock.checksum.lock().unwrap() = format!(
        "{}  terrazzo-terminal-{RELEASE_PLATFORM}-9.0.0.tar.gz\n",
        "0".repeat(64)
    )
    .into_bytes();
    let error = mock
        .source()
        .check(Version::new(1, 0, 0), directory.path())
        .await
        .unwrap_err();
    assert!(error.to_string().contains("checksum mismatch"), "{error}");
    assert_eq!(std::fs::read_dir(directory.path()).unwrap().count(), 0);
}

#[tokio::test]
async fn failed_upgrade_launch_restores_previous_binary() {
    let directory = tempfile::tempdir().unwrap();
    let log = directory.path().join("launches");
    let binary = directory.path().join("old");
    std::fs::write(&binary, "#!/bin/sh\necho old >> \"$1\"\nexec sleep 60\n").unwrap();
    std::fs::set_permissions(&binary, std::fs::Permissions::from_mode(0o700)).unwrap();
    let mock = Mock::new(b"#!/nonexistent/interpreter\n", "gz");
    let source = mock.source();
    let task_directory = directory.path().to_owned();
    let args = vec![log.as_os_str().to_owned()];
    let (shutdown, stopped) = tokio::sync::oneshot::channel();
    let task = tokio::spawn(async move {
        supervise(
            binary,
            args,
            Version::new(1, 0, 0),
            source,
            &task_directory,
            config(Duration::from_millis(100)),
            async {
                let _ = stopped.await;
            },
        )
        .await
    });
    lines(&log, 1).await;
    mock.publish();
    assert!(lines(&log, 2).await.iter().all(|line| line == "old"));
    shutdown.send(()).unwrap();
    task.await.unwrap().unwrap();
}

#[test]
fn child_action_runs_terminal_instead_of_another_nanny() {
    for action in [
        vec!["--action", "nanny"],
        vec!["-a", "nanny"],
        vec!["--action=nanny"],
        vec!["-ananny"],
        vec!["-a=nanny"],
    ] {
        let mut args = vec!["--config-file", "nanny", "--terminal-shell=echo nanny"];
        args.extend(action);
        let child = child_args(args.into_iter().map(OsString::from));
        assert_eq!(
            &child[..3],
            ["--config-file", "nanny", "--terminal-shell=echo nanny"]
        );
        assert!(
            child[3..] == ["--action", "run"]
                || child[3..] == ["-a", "run"]
                || child[3..] == ["--action=run"]
        );
    }
}

#[tokio::test]
async fn xz_updates_are_verified_extracted_and_preferred_over_gzip() {
    let directory = tempfile::tempdir().unwrap();
    let script = b"#!/bin/sh\necho upgraded\n";
    let mock = Mock::new(script, "xz");
    mock.publish();
    let (_, path) = mock
        .source()
        .check(Version::new(1, 0, 0), directory.path())
        .await
        .unwrap()
        .unwrap();
    assert_eq!(std::fs::read(&path).unwrap(), script);
    std::fs::remove_file(path).unwrap();
    let mut metadata: serde_json::Value =
        serde_json::from_slice(&mock.response.lock().unwrap()).unwrap();
    // Put gzip first so asset ordering cannot accidentally determine preference.
    metadata[0]["assets"].as_array_mut().unwrap().insert(
        0,
        serde_json::json!({
            "name": format!("terrazzo-terminal-{RELEASE_PLATFORM}-9.0.0.tar.gz"),
            "browser_download_url": format!("{}/not-an-archive", mock.url),
        }),
    );
    *mock.response.lock().unwrap() = serde_json::to_vec(&metadata).unwrap();
    let (version, path) = mock
        .source()
        .check(Version::new(1, 0, 0), directory.path())
        .await
        .unwrap()
        .unwrap();
    assert_eq!(version, Version::new(9, 0, 0));
    assert_eq!(std::fs::read(&path).unwrap(), script);
    assert_eq!(
        std::fs::metadata(&path).unwrap().permissions().mode() & 0o777,
        0o700
    );
    std::fs::remove_file(path).unwrap();
    *mock.checksum.lock().unwrap() = format!(
        "{}  terrazzo-terminal-{RELEASE_PLATFORM}-9.0.0.tar.xz\n",
        "0".repeat(64)
    )
    .into_bytes();
    let error = mock
        .source()
        .check(Version::new(1, 0, 0), directory.path())
        .await
        .unwrap_err();
    assert!(error.to_string().contains("checksum mismatch"), "{error}");
    assert_eq!(std::fs::read_dir(directory.path()).unwrap().count(), 0);
}
