use std::path::Path;
use std::sync::Arc;

use nameth::NamedEnumValues as _;
use nameth::nameth;
use server_fn::ServerFnError;
use terrazzo::graph;

use super::FileMetadata;
use crate::api::client_address::ClientAddress;
use crate::backend::client_service::grpc_error::GrpcError;
use crate::backend::client_service::grpc_error::IsGrpcError;
use crate::backend::client_service::remote_fn_service;
use crate::text_editor::fsio::git::git_repo_root;

pub async fn git_diff_ls(
    remote: ClientAddress,
    base: Arc<Path>,
    branch: Option<String>,
) -> Result<Option<Vec<FileMetadata>>, ServerFnError> {
    Ok(GIT_DIFF_LS_FN.call(remote, (base, branch)).await?)
}

remote_fn_service::unary::declare_remote_fn!(
    GIT_DIFF_LS_FN,
    "texteditor.git_diff_ls",
    (Arc<Path>, Option<String>),
    Option<Vec<FileMetadata>>,
    |server, (base, branch)| {
        let config = server.config().clone();
        async move {
            match git_diff_ls::run(&base, branch, config).await {
                Ok(files) => Ok(Some(files)),
                Err(GitDiffLsError::NotGit) => Ok(None),
                Err(error) => Err(GrpcError::from(error)),
            }
        }
    }
);

#[nameth]
#[derive(Debug, thiserror::Error)]
pub enum GitDiffLsError {
    #[error("[{n}] Not a Git repository", n = self.name())]
    NotGit,

    #[error("[{n}] {0}", n = self.name())]
    IoError(#[from] std::io::Error),

    #[error("[{n}] git status failed: {0}", n = self.name())]
    GitStatusError(String),
}

impl IsGrpcError for GitDiffLsError {
    fn code(&self) -> tonic::Code {
        tonic::Code::FailedPrecondition
    }
}

/// ```graph
/// base_from_root ──→ output ──→ paths ──→ files ──→ run
///        │                        │
///        └────────────────────────┘
/// ```
#[graph]
mod git_diff_ls {
    use std::collections::HashMap;
    use std::collections::HashSet;
    use std::path::Path;
    use std::path::PathBuf;
    use std::process::Output;
    use std::sync::Arc;

    use tokio::process::Command;
    use tracing::debug;

    use super::FileMetadata;
    use super::GitDiffLsError;
    use super::git_repo_root;
    use crate::backend::config::DynConfig;

    pub fn run(files: Vec<FileMetadata>) -> Result<Vec<FileMetadata>, GitDiffLsError> {
        Ok(files)
    }

    async fn files(base: &Path, paths: HashSet<PathBuf>) -> Vec<FileMetadata> {
        let mut gids = HashMap::new();
        let mut uids = HashMap::new();
        let mut files = Vec::with_capacity(paths.len());
        for (index, path) in paths.into_iter().enumerate() {
            let metadata = tokio::fs::symlink_metadata(base.join(&path)).await;
            files.push(
                FileMetadata::make(
                    path.display().to_string().into(),
                    metadata.as_ref(),
                    &mut gids,
                    &mut uids,
                )
                .await,
            );
            if index % 64 == 0 {
                tokio::task::yield_now().await;
            }
        }
        files.sort_by(|left, right| left.name.cmp(&right.name));
        files
    }

    fn paths(
        output: Output,
        base_from_root: &(Arc<Path>, PathBuf),
        config: Arc<DynConfig>,
    ) -> HashSet<PathBuf> {
        let max_files_list = config.server.borrow().editor.max_entries;

        let (_, base_from_root) = base_from_root;
        // Porcelain v1 with `-z` emits unquoted, NUL-terminated records:
        // - New: `?? PATH\0` when untracked, or `A  PATH\0` when staged.
        // - Changed: ` M PATH\0` in the worktree, `M  PATH\0` in the index, or `MM PATH\0` in both.
        // - Moved: `R  DESTINATION\0SOURCE\0`; copy records use `C` and the same two-path layout.
        // - Deleted: ` D PATH\0` from the worktree or `D  PATH\0` from the index.
        // The first and second status columns (`X` and `Y`) describe the index and worktree.
        let mut records = output.stdout.split(|byte| *byte == 0);
        let mut paths = HashSet::new();
        while let Some(record) = records.next()
            && paths.len() < max_files_list
        {
            // A valid record needs two status bytes, one separating space, and at least one path byte.
            // This also skips the empty field after the output's final NUL terminator.
            if record.len() < 4 {
                continue;
            }
            let status = &record[..2];
            let path = PathBuf::from(String::from_utf8_lossy(&record[3..]).into_owned());
            if let Ok(path) = path.strip_prefix(base_from_root) {
                paths.insert(path.to_owned());
            }
            if status.contains(&b'R') || status.contains(&b'C') {
                let _old_path = records.next();
            }
        }

        paths
    }

    async fn output(
        base_from_root: &(Arc<Path>, PathBuf),
        branch: Option<String>,
    ) -> Result<Output, GitDiffLsError> {
        let (repo_root, relative) = base_from_root;
        if let Some(branch) = branch {
            let relative = if relative.as_os_str().is_empty() {
                Path::new(".")
            } else {
                relative.as_path()
            };
            let output = Command::new("git")
                .args([
                    "--literal-pathspecs",
                    "diff",
                    "--name-only",
                    "--no-renames",
                    "-z",
                ])
                .arg(format!("refs/heads/{branch}"))
                .arg("--")
                .arg(relative)
                .current_dir(repo_root)
                .output()
                .await?;
            if !output.status.success() {
                return Err(GitDiffLsError::GitStatusError(
                    String::from_utf8_lossy(&output.stderr).into_owned(),
                ));
            }
            // Reuse the porcelain parser for branch differences and untracked files.
            let untracked = Command::new("git")
                .args(["ls-files", "--others", "--exclude-standard", "-z", "--"])
                .arg(relative)
                .current_dir(repo_root)
                .output()
                .await?;
            let mut result = output.clone();
            result.stdout.clear();
            for path in output
                .stdout
                .split(|b| *b == 0)
                .chain(untracked.stdout.split(|b| *b == 0))
                .filter(|p| !p.is_empty())
            {
                result.stdout.extend_from_slice(b" M ");
                result.stdout.extend_from_slice(path);
                result.stdout.push(0);
            }
            return Ok(result);
        }
        let output = Command::new("git")
            .args([
                "--literal-pathspecs",
                "status",
                "--porcelain=v1",
                "-z",
                "--untracked-files=all",
                "--ignored=no",
                "--",
            ])
            .arg(if relative.as_os_str().is_empty() {
                Path::new(".")
            } else {
                relative.as_path()
            })
            .current_dir(repo_root)
            .output()
            .await?;
        if !output.status.success() {
            return Err(GitDiffLsError::GitStatusError(format!(
                "{}: repo_root={repo_root:?} {}",
                output.status,
                String::from_utf8_lossy(&output.stderr).trim_end(),
            )));
        }
        Ok(output)
    }

    async fn base_from_root(base: &Path) -> Result<(Arc<Path>, PathBuf), GitDiffLsError> {
        let repo_root = git_repo_root(base).await.ok_or(GitDiffLsError::NotGit)?;
        debug!("Found repo root:{repo_root:?} of base:{base:?}");
        let relative = base
            .strip_prefix(repo_root.as_ref())
            .map_err(|error| std::io::Error::new(std::io::ErrorKind::InvalidInput, error))?
            .to_owned();
        Ok((repo_root, relative))
    }
}

#[cfg(test)]
mod tests {
    use super::GitDiffLsError;
    use super::git_diff_ls;
    use crate::backend::config::ConfigFile;
    use crate::backend::config::DynConfig;

    fn config(max_files_list: usize) -> std::sync::Arc<DynConfig> {
        let config: ConfigFile = toml::from_str(&format!(
            "[server]\nports = []\n[server.editor]\nmax_entries = {max_files_list}"
        ))
        .unwrap();
        let cli = std::sync::Arc::default();
        config.merge(&cli).into_dyn(cli)
    }

    #[tokio::test]
    async fn empty_base_is_not_git() {
        assert!(matches!(
            git_diff_ls::run(std::path::Path::new(""), None, config(2000)).await,
            Err(GitDiffLsError::NotGit)
        ));
    }

    #[tokio::test]
    async fn compares_worktree_with_local_branch() {
        let folder = tempfile::tempdir().unwrap();
        let repo = folder.path();
        for args in [
            vec!["init"],
            vec!["config", "user.email", "test@example.com"],
            vec!["config", "user.name", "Test"],
        ] {
            assert!(
                tokio::process::Command::new("git")
                    .args(args)
                    .current_dir(repo)
                    .output()
                    .await
                    .unwrap()
                    .status
                    .success()
            );
        }
        std::fs::write(repo.join("changed.txt"), "branch").unwrap();
        std::fs::write(repo.join("deleted.txt"), "deleted baseline").unwrap();
        for args in [
            vec!["add", "."],
            vec!["commit", "-m", "baseline"],
            vec!["branch", "comparison"],
        ] {
            assert!(
                tokio::process::Command::new("git")
                    .args(args)
                    .current_dir(repo)
                    .output()
                    .await
                    .unwrap()
                    .status
                    .success()
            );
        }
        std::fs::write(repo.join("changed.txt"), "current").unwrap();
        std::fs::remove_file(repo.join("deleted.txt")).unwrap();
        std::fs::write(repo.join("new.txt"), "new").unwrap();
        let files = git_diff_ls::run(repo, Some("comparison".into()), config(2000))
            .await
            .unwrap();
        assert_eq!(
            files
                .iter()
                .map(|file| file.name.as_ref())
                .collect::<Vec<_>>(),
            vec!["changed.txt", "deleted.txt", "new.txt"]
        );
        assert_eq!(
            super::branch_original(&repo.join("changed.txt"), "comparison")
                .await
                .unwrap(),
            "branch"
        );
        assert_eq!(
            super::branch_original(&repo.join("deleted.txt"), "comparison")
                .await
                .unwrap(),
            "deleted baseline"
        );
        assert_eq!(
            super::branch_original(&repo.join("new.txt"), "comparison")
                .await
                .unwrap(),
            ""
        );
        assert!(
            super::branch_original(&repo.join("new.txt"), "missing")
                .await
                .is_err()
        );
    }

    #[tokio::test]
    async fn lists_changes_relative_to_base() {
        let folder = tempfile::tempdir().unwrap();
        let output = tokio::process::Command::new("git")
            .arg("init")
            .current_dir(folder.path())
            .output()
            .await
            .unwrap();
        assert!(output.status.success());
        let base = folder.path().join("nested[folder]");
        std::fs::create_dir(&base).unwrap();
        std::fs::write(base.join("changed.txt"), "changed").unwrap();
        std::fs::write(folder.path().join("outside.txt"), "outside").unwrap();

        let files = git_diff_ls::run(&base, None, config(2000)).await.unwrap();
        assert_eq!(files.len(), 1);
        assert_eq!(files[0].name.as_ref(), "changed.txt");
        std::fs::write(base.join("another.txt"), "new").unwrap();
        let files = git_diff_ls::run(&base, None, config(1)).await.unwrap();
        assert_eq!(files.len(), 1);
        assert_eq!(files[0].name.as_ref(), "another.txt");
        assert!(
            git_diff_ls::run(&base, None, config(0))
                .await
                .unwrap()
                .is_empty()
        );
    }
}

remote_fn_service::unary::declare_remote_fn!(
    GIT_BRANCHES_FN,
    "texteditor.git_branches",
    Arc<Path>,
    super::Branches,
    |_server, base| async move {
        let output = tokio::process::Command::new("git")
            .args(["for-each-ref", "--format=%(refname:strip=2)", "refs/heads/"])
            .current_dir(&base)
            .output()
            .await
            .map_err(GitDiffLsError::from)
            .map_err(GrpcError::from)?;
        let current = tokio::process::Command::new("git")
            .args(["rev-parse", "--abbrev-ref", "HEAD"])
            .current_dir(&base)
            .output()
            .await
            .map_err(GitDiffLsError::from)
            .map_err(GrpcError::from)?;
        Ok::<_, GrpcError<GitDiffLsError>>(super::Branches {
            current: if current.status.success() {
                String::from_utf8_lossy(&current.stdout).trim().to_owned()
            } else {
                String::new()
            },
            local: String::from_utf8_lossy(&output.stdout)
                .lines()
                .map(str::to_owned)
                .collect(),
        })
    }
);

remote_fn_service::unary::declare_remote_fn!(
    GIT_ORIGINAL_FN,
    "texteditor.git_original",
    (Arc<Path>, String),
    String,
    |_server, (path, branch)| async move {
        branch_original(&path, &branch)
            .await
            .map_err(GitDiffLsError::from)
            .map_err(GrpcError::from)
    }
);

async fn branch_original(path: &Path, branch: &str) -> std::io::Result<String> {
    let root = git_repo_root(path)
        .await
        .ok_or_else(|| std::io::Error::other("Not a Git repository"))?;
    let relative = path
        .strip_prefix(root.as_ref())
        .map_err(std::io::Error::other)?;
    let reference = format!("refs/heads/{branch}");
    let tree = tokio::process::Command::new("git")
        .args(["--literal-pathspecs", "ls-tree", "-z"])
        .arg(&reference)
        .arg("--")
        .arg(relative)
        .current_dir(&root)
        .output()
        .await?;
    if !tree.status.success() {
        return Err(std::io::Error::other(
            String::from_utf8_lossy(&tree.stderr).into_owned(),
        ));
    }
    if tree.stdout.is_empty() {
        return Ok(String::new());
    }
    let output = tokio::process::Command::new("git")
        .arg("show")
        .arg(format!("{reference}:{}", relative.display()))
        .current_dir(&root)
        .output()
        .await?;
    if !output.status.success() {
        return Err(std::io::Error::other(
            String::from_utf8_lossy(&output.stderr).into_owned(),
        ));
    }
    String::from_utf8(output.stdout).map_err(std::io::Error::other)
}
