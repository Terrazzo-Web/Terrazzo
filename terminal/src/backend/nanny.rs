//! Foreground supervisor. Verified updates atomically replace the installed executable.
use std::ffi::OsString;
use std::io;
use std::os::unix::fs::PermissionsExt as _;
use std::path::Path;
use std::path::PathBuf;
use std::sync::Arc;
use std::time::Duration;

use semver::Version;
use serde::Deserialize;
use sha2::Digest as _;
use sha2::Sha256;
use tokio::process::Child;
use tokio::process::Command;
use tokio::signal::unix::SignalKind;
use tokio::signal::unix::signal;
use tracing::debug;
use tracing::info;
use tracing::warn;

use crate::backend::config::server::ServerConfig;

type Error = Box<dyn std::error::Error + Send + Sync>;
type Result<T> = std::result::Result<T, Error>;

const RELEASES: &str = "https://api.github.com/repos/Terrazzo-Web/Terrazzo/releases?per_page=100";
const MAX_DOWNLOAD: u64 = 512 * 1024 * 1024;

#[cfg(all(target_os = "linux", target_arch = "x86_64"))]
const RELEASE_PLATFORM: &str = "x86_64-musl";

#[cfg(all(target_os = "linux", target_arch = "aarch64"))]
const RELEASE_PLATFORM: &str = "aarch64-musl";

#[cfg(all(target_os = "macos", target_arch = "aarch64"))]
const RELEASE_PLATFORM: &str = "aarch64-macos";

fn sha256(bytes: &[u8]) -> String {
    Sha256::digest(bytes)
        .iter()
        .map(|byte| format!("{byte:02x}"))
        .collect()
}

#[derive(Deserialize)]
struct Release {
    tag_name: String,
    draft: bool,
    prerelease: bool,
    assets: Vec<Asset>,
}

#[derive(Deserialize)]
struct Asset {
    name: String,
    browser_download_url: String,
}

struct Github {
    client: reqwest::Client,
    url: String,
}

impl Github {
    async fn download(&self, url: &str) -> Result<Vec<u8>> {
        let mut response = self.client.get(url).send().await?.error_for_status()?;
        let mut bytes = Vec::new();
        while let Some(chunk) = response.chunk().await? {
            if bytes.len() as u64 + chunk.len() as u64 > MAX_DOWNLOAD {
                return Err("Release download exceeds size limit".into());
            }
            bytes.extend_from_slice(&chunk);
        }
        Ok(bytes)
    }

    async fn check(
        &self,
        current: Version,
        directory: &Path,
    ) -> Result<Option<(Version, PathBuf)>> {
        let releases: Vec<Release> = serde_json::from_slice(&self.download(&self.url).await?)?;
        // Releases for other components, incomplete uploads and prereleases are ignored.
        let mut latest = None;
        let mut releases: Vec<_> = releases
            .into_iter()
            .filter_map(|release| {
                debug!("Found release {}", release.tag_name);
                let version = Version::parse(release.tag_name.strip_prefix('v')?).ok()?;
                if release.draft || release.prerelease || !version.pre.is_empty() {
                    return None;
                }
                if latest
                    .as_ref()
                    .map(|latest| latest < &version)
                    .unwrap_or(true)
                {
                    latest = Some(version.clone());
                }
                if version <= current {
                    return None;
                }

                // Prefer xz when both formats are published; keep accepting gzip releases.
                let archive = ["xz", "gz"].into_iter().find_map(|extension| {
                    let name =
                        format!("terrazzo-terminal-{RELEASE_PLATFORM}-{version}.tar.{extension}");
                    release.assets.iter().find(|asset| asset.name == name)
                })?;
                let checksum = release
                    .assets
                    .iter()
                    .find(|asset| asset.name == "SHA256SUMS")?;
                Some((
                    version,
                    archive.name.clone(),
                    archive.browser_download_url.clone(),
                    checksum.browser_download_url.clone(),
                ))
            })
            .collect();

        if let Some(latest) = latest
            && current <= latest
        {
            debug!("Current version {current} is up-to-date with latest {latest}");
        }

        releases.sort_by(|a, b| Ord::cmp(&b.0, &a.0));
        let Some((version, name, archive, checksum)) = releases.into_iter().next() else {
            return Ok(None);
        };

        info!("A new version is available: {version}");

        let sums = String::from_utf8(self.download(&checksum).await?)?;
        let expected = sums
            .lines()
            .find_map(|line| {
                let mut fields = line.split_whitespace();
                let hash = fields.next()?;
                (fields.next()?.trim_start_matches('*') == name).then_some(hash)
            })
            .ok_or("Missing archive checksum")?;
        let archive = self.download(&archive).await?;
        if sha256(&archive) != expected.to_ascii_lowercase() {
            return Err("Release checksum mismatch".into());
        }
        let path = directory.join(format!("terrazzo-terminal-{version}"));
        // Never unpack paths, symlinks or permissions supplied by the archive.
        let reader: Box<dyn io::Read> = if name.ends_with(".tar.xz") {
            Box::new(lzma_rust2::XzReader::new(archive.as_slice(), false))
        } else {
            Box::new(flate2::read::GzDecoder::new(archive.as_slice()))
        };
        let mut archive = tar::Archive::new(reader);
        let mut binary = None;
        for entry in archive.entries()? {
            let mut entry = entry?;
            if entry.path()?.as_ref() != Path::new("terrazzo-terminal") {
                continue;
            }
            if !entry.header().entry_type().is_file()
                || entry.size() > MAX_DOWNLOAD
                || binary.is_some()
            {
                return Err("Invalid terminal executable in archive".into());
            }
            let mut file = tempfile::NamedTempFile::new_in(directory)?;
            io::copy(&mut entry, &mut file)?;
            file.as_file()
                .set_permissions(std::fs::Permissions::from_mode(0o700))?;
            file.as_file().sync_all()?;
            binary = Some(file);
        }
        binary
            .ok_or("Release archive has no terminal executable")?
            .persist(&path)?;
        Ok(Some((version, path)))
    }
}

fn spawn(binary: &Path, args: &[OsString]) -> io::Result<Child> {
    Command::new(binary).args(args).kill_on_drop(true).spawn()
}

async fn stop(child: &mut Child) -> io::Result<()> {
    // Kill and reap before binding the same ports in the replacement process.
    child.kill().await
}

async fn supervise(
    binary: PathBuf,
    args: Vec<OsString>,
    mut version: Version,
    source: Github,
    directory: &Path,
    config: Arc<ServerConfig>,
    shutdown: impl Future<Output = ()>,
) -> Result<()> {
    tokio::pin!(shutdown);
    let mut child = spawn(&binary, &args)?;
    // The explicit startup check covers t0; periodic checks start at t0 + interval.
    let mut checks = tokio::time::interval_at(
        tokio::time::Instant::now() + config.nanny_check_interval,
        config.nanny_check_interval,
    );
    checks.set_missed_tick_behavior(tokio::time::MissedTickBehavior::Skip);
    // Keep supervision responsive while networking or unpacking an update.
    let mut update = Box::pin(source.check(version.clone(), directory));
    let mut checking = true;
    loop {
        tokio::select! {
            _ = &mut shutdown => {
                stop(&mut child).await?;
                return Ok(());
            }
            status = child.wait() => {
                warn!(?status, "Terminal exited; restarting");
                tokio::select! {
                    _ = &mut shutdown => return Ok(()),
                    _ = tokio::time::sleep(config.nanny_restart_delay) => {}
                }
                child = spawn(&binary, &args)?;
            }
            result = &mut update, if checking => {
                checking = false;
                match result {
                    Ok(Some((next_version, next_binary))) => {
                        // Preserve the installed inode for rollback before touching the child.
                        let backup = directory.join("previous");
                        if let Err(error) = std::fs::hard_link(&binary, &backup) {
                            warn!(%error, "Cannot back up executable; skipping update");
                            continue;
                        }
                        stop(&mut child).await?;
                        if let Err(error) = std::fs::rename(&next_binary, &binary) {
                            warn!(%error, "Cannot install update; restoring previous binary");
                            std::fs::remove_file(&backup)?;
                            child = spawn(&binary, &args)?;
                            continue;
                        }
                        // Launch at the final path, including for script-based test executables.
                        match spawn(&binary, &args) {
                            Ok(next_child) => {
                                child = next_child;
                                std::fs::remove_file(&backup)?;
                                version = next_version;
                                update = Box::pin(source.check(version.clone(), directory));
                                info!(%version, "Terminal upgraded");
                            }
                            Err(error) => {
                                warn!(%error, "Cannot launch update; restoring previous binary");
                                std::fs::rename(&backup, &binary)?;
                                child = spawn(&binary, &args)?;
                            }
                        }
                    }
                    Ok(None) => {}
                    Err(error) => warn!(%error, "Cannot check terminal update"),
                }
            }
            _ = checks.tick(), if !checking => {
                update = Box::pin(source.check(version.clone(), directory));
                checking = true;
            }
        }
    }
}

// Forward the original options verbatim, selecting run to avoid recursive supervision.
fn child_args(args: impl IntoIterator<Item = OsString>) -> Vec<OsString> {
    let mut args = args.into_iter();
    let mut child = Vec::new();
    while let Some(arg) = args.next() {
        if arg == "--action" || arg == "-a" {
            args.next();
            child.extend([arg, "run".into()]);
        } else if arg == "--action=nanny" || arg == "-ananny" || arg == "-a=nanny" {
            child.push("--action=run".into());
        } else {
            child.push(arg);
        }
    }
    child
}

#[tokio::main]
pub async fn run(config: Arc<ServerConfig>) -> Result<()> {
    let mut terminate = signal(SignalKind::terminate())?;
    let mut interrupt = signal(SignalKind::interrupt())?;
    let binary = std::env::current_exe()?;
    // Staging beside the executable guarantees an atomic same-filesystem rename.
    let directory = tempfile::Builder::new()
        .prefix(".terrazzo-nanny-")
        .tempdir_in(
            binary
                .parent()
                .ok_or("Executable has no parent directory")?,
        )?;
    let client = reqwest::Client::builder()
        .user_agent(concat!("terrazzo-terminal/", env!("CARGO_PKG_VERSION")))
        .https_only(true)
        .timeout(Duration::from_secs(120))
        .build()?;
    let args = child_args(std::env::args_os().skip(1));
    supervise(
        binary,
        args,
        Version::parse(env!("CARGO_PKG_VERSION"))?,
        Github {
            client,
            url: RELEASES.into(),
        },
        directory.path(),
        config,
        async {
            tokio::select! { _ = terminate.recv() => {}, _ = interrupt.recv() => {} }
        },
    )
    .await
}

#[cfg(test)]
mod nanny_tests;
