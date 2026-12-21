use std::cmp::Reverse;
use std::collections::HashMap;
use std::ffi::OsString;
use std::path::Path;
use std::path::PathBuf;
use std::sync::Arc;
use std::time::SystemTime;

use base64::Engine as _;
use base64::prelude::BASE64_STANDARD;
use jiff::Timestamp;
use jiff::tz::TimeZone;
use nameth::NamedEnumValues as _;
use nameth::nameth;
use tokio::io::AsyncWriteExt as _;
use tonic::Code;
use tracing::debug;
use tracing::warn;

use super::File;
use super::FileMetadata;
use super::git;
use crate::backend::client_service::grpc_error::IsGrpcError;
use crate::backend::config::DynConfig;
use crate::text_editor::file_path::FilePath;
use crate::text_editor::fsio::ROOT_FILE_PATH;
use crate::text_editor::search::service::reconcile_touched_path;
use crate::text_editor::side::SideViewList;
use crate::text_editor::side::SideViewNode;
use crate::text_editor::side::SvnItem;

const MAX_FILES_SORTED: usize = 5000;

pub async fn load_file(
    path: FilePath<Arc<Path>>,
    config: Arc<DynConfig>,
) -> Result<Option<File>, FsioError> {
    let path = path.full_path();
    if let Ok(metadata) = tokio::fs::metadata(&path).await {
        if metadata.is_file() {
            // SVGs keep their text editor alongside the rendered preview.
            if super::image_mime_type(&path).is_some_and(|mime| mime != "image/svg+xml") {
                return Ok(Some(File::ImageFile {
                    metadata: FileMetadata::single(&path, &metadata).await.into(),
                }));
            }
            if path.extension() == Some("pdf".as_ref()) {
                debug!("Loading PDF file {path:?}");
                let data = tokio::fs::read(&path).await?;
                let base64 = BASE64_STANDARD.encode(data).into();
                reconcile_touched_path(&path).await;
                return Ok(Some(File::PdfFile {
                    metadata: FileMetadata::single(&path, &metadata).await.into(),
                    base64,
                }));
            }
            #[cfg(feature = "converter")]
            if super::pfx::is_pfx(&path) {
                let content = super::pfx::load_pfx(&path, "")?.into();
                reconcile_touched_path(&path).await;
                return Ok(Some(File::TextFile {
                    metadata: FileMetadata::single(&path, &metadata).await.into(),
                    original: None,
                    original_is_content: false,
                    read_only: true,
                    content,
                }));
            }
            debug!("Loading text file {path:?}");
            let content: Arc<str> = tokio::fs::read_to_string(&path).await?.into();
            // Omit duplicate text; the client shares `content` for a clean Git baseline.
            let original = if git::git_repo_root(&path).await.is_some() {
                git::file_content_at_commit(&path, "HEAD")
                    .await
                    .inspect_err(|error| warn!("Failed to load git file: {error}"))
                    .ok()
            } else {
                None
            };
            let original_is_content = original.as_deref() == Some(content.as_ref());
            let original = if original_is_content {
                None
            } else {
                original.map(Arc::from)
            };
            reconcile_touched_path(&path).await;
            return Ok(Some(File::TextFile {
                metadata: FileMetadata::single(&path, &metadata).await.into(),
                original,
                original_is_content,
                read_only: false,
                content,
            }));
        }
        let max_files_list = config.server.borrow().editor.max_entries;
        if metadata.is_dir() {
            debug!("Loading file {path:?}");
            let mut files = vec![];
            let mut uids = HashMap::default();
            let mut gids = HashMap::default();
            let mut directory = tokio::fs::read_dir(&path).await?;
            while files.len() < MAX_FILES_SORTED.max(max_files_list) {
                let Some(file) = directory.next_entry().await? else {
                    break;
                };
                files.push(FileMetadata::of(file, &mut uids, &mut gids).await);
                if files.len() % 64 == 0 {
                    tokio::task::yield_now().await;
                }
            }
            files.sort_by_key(|f| Reverse(f.modified));
            let mut files = files.into_iter().take(max_files_list).collect::<Vec<_>>();
            files.sort_by_key(|f| (!f.is_dir, f.name.to_lowercase()));
            return Ok(Some(File::Folder(Arc::from(files))));
        }
    }
    debug!("Not found {path:?}");
    Ok(None)
}

pub async fn load_file_metadata(path: FilePath<Arc<Path>>) -> Result<Option<File>, FsioError> {
    let path = path.full_path();
    if let Ok(metadata) = tokio::fs::metadata(&path).await {
        if metadata.is_file() {
            let file_metadata = Arc::new(FileMetadata::single(&path, &metadata).await);
            if super::image_mime_type(&path).is_some_and(|mime| mime != "image/svg+xml") {
                return Ok(Some(File::ImageFile {
                    metadata: file_metadata,
                }));
            }
            if path.extension() == Some("pdf".as_ref()) {
                return Ok(Some(File::PdfFile {
                    metadata: file_metadata,
                    base64: Arc::from(""),
                }));
            }
            return Ok(Some(File::TextFile {
                metadata: file_metadata,
                original: None,
                original_is_content: false,
                read_only: {
                    #[cfg(feature = "converter")]
                    {
                        super::pfx::is_pfx(&path)
                    }
                    #[cfg(not(feature = "converter"))]
                    {
                        false
                    }
                },
                content: Arc::from(""),
            }));
        }
        if metadata.is_dir() {
            return Ok(Some(File::Folder(Arc::default())));
        }
    }
    debug!("Not found {path:?}");
    Ok(None)
}

pub async fn list_folder(
    path: FilePath<Arc<Path>>,
    config: Arc<DynConfig>,
) -> Result<Option<Arc<Vec<FileMetadata>>>, FsioError> {
    match load_file(path, config).await? {
        Some(File::Folder(list)) => Ok(Some(list)),
        _ => Ok(None),
    }
}

pub async fn file_exists(path: FilePath<Arc<Path>>) -> Result<bool, FsioError> {
    Ok(tokio::fs::try_exists(path.full_path()).await?)
}

pub async fn prune_side_view(
    base: Arc<Path>,
    node: Arc<SideViewNode<()>>,
) -> Result<Option<Arc<SideViewNode<()>>>, FsioError> {
    let Some((node, changed)) = prune_side_view_rec(&base, &ROOT_FILE_PATH, &node).await else {
        return Err(FsioError::BaseFolderNotFound { base });
    };
    Ok(changed.then(|| Arc::new(node)))
}

async fn prune_side_view_rec(
    base: &Arc<Path>,
    file_path: &Path,
    node: &SideViewNode<()>,
) -> Option<(SideViewNode<()>, bool)> {
    {
        let file_path = FilePath {
            base,
            file: file_path,
        };
        if !(tokio::fs::try_exists(file_path.full_path())
            .await
            .unwrap_or(false))
        {
            return None;
        }
    }
    let mut changed = false;
    let item = match &node.item {
        SvnItem::Folder { folder, notify: () } => {
            let mut pruned_folder = SideViewList::default();
            for (index, (name, child)) in folder.iter().enumerate() {
                if index % 64 == 0 {
                    tokio::task::yield_now().await;
                }
                let Some((child, child_changed)) =
                    Box::pin(prune_side_view_rec(base, &file_path.join(name), child)).await
                else {
                    continue;
                };
                changed |= child_changed;
                pruned_folder.insert(name.clone(), child.into());
            }
            SvnItem::Folder {
                folder: pruned_folder.into(),
                notify: (),
            }
        }
        item @ (SvnItem::File { .. } | SvnItem::SearchFile { .. }) => item.clone(),
    };
    let node = SideViewNode {
        properties: node.properties.clone(),
        item,
    };
    Some((node, changed))
}

pub async fn store_file(path: FilePath<Arc<Path>>, content: String) -> Result<(), FsioError> {
    let path = path.full_path();
    #[cfg(feature = "converter")]
    if super::pfx::is_pfx(&path) {
        return Err(std::io::Error::new(
            std::io::ErrorKind::PermissionDenied,
            "PFX certificate views are read-only",
        )
        .into());
    }
    return if tokio::fs::try_exists(&path).await? {
        let () = tokio::fs::write(&path, content).await?;
        reconcile_touched_path(&path).await;
        Ok(())
    } else {
        Err(FsioError::PathNotFound { path })
    };
}

pub async fn create_file(path: FilePath<Arc<Path>>, name: String) -> Result<(), FsioError> {
    let name = name.trim();
    let path = create_entry_path(path, name).await?;
    let mut file = tokio::fs::OpenOptions::new()
        .write(true)
        .create_new(true)
        .open(&path)
        .await?;
    file.write_all(&format!("-- {name} --").into_bytes())
        .await?;
    reconcile_touched_path(&path).await;
    Ok(())
}

pub async fn create_folder(path: FilePath<Arc<Path>>, name: String) -> Result<(), FsioError> {
    let name = name.trim();
    let path = create_entry_path(path, name).await?;
    tokio::fs::create_dir(path).await?;
    Ok(())
}

pub async fn move_file(
    source: FilePath<Arc<Path>>,
    destination_folder: FilePath<Arc<Path>>,
) -> Result<(), FsioError> {
    let source = source.full_path();
    if !tokio::fs::try_exists(&source).await? {
        return Err(FsioError::PathNotFound { path: source });
    }
    let Some(file_name) = source.file_name() else {
        return Err(FsioError::MissingFileName { path: source });
    };

    let destination_folder = destination_folder.full_path();
    if !tokio::fs::metadata(&destination_folder)
        .await
        .map(|metadata| metadata.is_dir())
        .unwrap_or(false)
    {
        return Err(FsioError::ParentNotFolder {
            path: destination_folder,
        });
    }
    let destination = destination_folder.join(file_name);
    if source == destination {
        return Ok(());
    }

    tokio::fs::rename(&source, &destination).await?;
    reconcile_touched_path(&source).await;
    reconcile_touched_path(&destination).await;
    Ok(())
}

async fn create_entry_path(path: FilePath<Arc<Path>>, name: &str) -> Result<PathBuf, FsioError> {
    if name.is_empty() || Path::new(name).components().count() != 1 {
        return Err(FsioError::InvalidEntryName {
            name: name.to_owned(),
        });
    }

    let folder = path.full_path();
    if tokio::fs::metadata(&folder)
        .await
        .map(|metadata| metadata.is_dir())
        .unwrap_or(false)
    {
        Ok(folder.join(name))
    } else {
        Err(FsioError::ParentNotFolder { path: folder })
    }
}

pub async fn delete_file(
    path: FilePath<Arc<Path>>,
    trash: impl AsRef<Path>,
    git_trash: Option<impl AsRef<Path>>,
) -> Result<(), FsioError> {
    let source = path.full_path();
    if !tokio::fs::try_exists(&source).await? {
        return Err(FsioError::PathNotFound { path: source });
    }
    let Some(file_name) = source.file_name() else {
        return Err(FsioError::MissingFileName { path: source });
    };

    let trash = delete_trash_path(
        &source,
        trash.as_ref(),
        git_trash.as_ref().map(AsRef::as_ref),
    )
    .await;
    if source.starts_with(&trash) {
        if tokio::fs::metadata(&source)
            .await
            .map(|metadata| metadata.is_dir())
            .unwrap_or(false)
        {
            tokio::fs::remove_dir_all(source).await?;
        } else {
            tokio::fs::remove_file(source).await?;
        }
        return Ok(());
    }
    tokio::fs::create_dir_all(&trash).await?;
    let destination = trash.join(file_name);
    if tokio::fs::try_exists(&destination).await? {
        let metadata = tokio::fs::metadata(&destination).await?;
        let modified = metadata.modified().unwrap_or(SystemTime::UNIX_EPOCH);
        let renamed_destination = available_trash_path(&trash, file_name, modified).await?;
        tokio::fs::rename(&destination, renamed_destination).await?;

        let new_destination = available_trash_path(&trash, file_name, SystemTime::now()).await?;
        tokio::fs::rename(source, new_destination).await?;
    } else {
        tokio::fs::rename(source, destination).await?;
    }
    Ok(())
}

async fn delete_trash_path(source: &Path, trash: &Path, git_trash: Option<&Path>) -> PathBuf {
    if let Some(git_trash) = git_trash
        && let Some(repo_root) = git::git_repo_root(source).await
    {
        return repo_root.join(git_trash);
    }
    trash.to_owned()
}

async fn available_trash_path(
    trash: &Path,
    file_name: &std::ffi::OsStr,
    time: SystemTime,
) -> Result<PathBuf, FsioError> {
    let file_name = file_name
        .to_str()
        .ok_or_else(|| FsioError::NonUnicodeFileName {
            file_name: file_name.into(),
        })?;
    let date = Timestamp::try_from(time)
        .map_err(std::io::Error::other)?
        .to_zoned_datetime(TimeZone::UTC)
        .date();
    let (name, extension) = split_archive_extension(file_name);
    for suffix in std::iter::once(String::new()).chain((1..).map(|index| format!("-{index}"))) {
        let candidate = if extension.is_empty() {
            format!("{name}_{date}{suffix}")
        } else {
            format!("{name}_{date}{suffix}.{extension}")
        };
        tokio::task::yield_now().await;
        let candidate = trash.join(candidate);
        if !tokio::fs::try_exists(&candidate).await? {
            return Ok(candidate);
        }
    }
    unreachable!()
}

fn split_archive_extension(file_name: &str) -> (&str, &str) {
    match file_name
        .char_indices()
        .find(|(index, c)| *index > 0 && *c == '.')
    {
        Some((index, _)) => (&file_name[..index], &file_name[index + 1..]),
        None => (file_name, ""),
    }
}

#[nameth]
#[derive(thiserror::Error, Debug)]
pub enum FsioError {
    #[error("[{n}] {0}", n = self.name())]
    IO(#[from] std::io::Error),

    #[error("[{n}] Path not found: {path:?}", n = self.name())]
    PathNotFound { path: PathBuf },

    #[error("[{n}] Path has no file name: {path:?}", n = self.name())]
    MissingFileName { path: PathBuf },

    #[error("[{n}] Invalid entry name: {name:?}", n = self.name())]
    InvalidEntryName { name: String },

    #[error("[{n}] Parent is not a folder: {path:?}", n = self.name())]
    ParentNotFolder { path: PathBuf },

    #[error("[{n}] File name is not valid Unicode: {file_name:?}", n = self.name())]
    NonUnicodeFileName { file_name: OsString },

    #[error("[{n}] Base folder does not exist: {base:?}", n = self.name())]
    BaseFolderNotFound { base: Arc<Path> },
}

impl IsGrpcError for FsioError {
    fn code(&self) -> Code {
        match self {
            Self::IO { .. } => Code::FailedPrecondition,
            Self::PathNotFound { .. } => Code::NotFound,
            Self::MissingFileName { .. } => Code::InvalidArgument,
            Self::InvalidEntryName { .. } => Code::InvalidArgument,
            Self::ParentNotFolder { .. } => Code::FailedPrecondition,
            Self::NonUnicodeFileName { .. } => Code::InvalidArgument,
            Self::BaseFolderNotFound { .. } => Code::NotFound,
        }
    }
}

#[cfg(test)]
#[test]
fn check_option_order() {
    assert!(None < Some(-2));
    assert!(Some(1) < Some(2));
}

#[cfg(test)]
mod tests {
    use std::path::Path;
    use std::sync::Arc;

    use crate::backend::config::ConfigFile;
    use crate::backend::config::DynConfig;
    use crate::text_editor::file_path::FilePath;

    fn config(max_files_list: usize) -> Arc<DynConfig> {
        let config: ConfigFile = toml::from_str(&format!(
            "[server]\nports = []\n[server.editor]\nmax_entries = {max_files_list}"
        ))
        .unwrap();
        let cli = Arc::default();
        config.merge(&cli).into_dyn(cli)
    }

    #[tokio::test]
    async fn trash_dates_use_utc_across_unix_epoch() {
        use std::ffi::OsStr;
        use std::time::Duration;
        use std::time::SystemTime;

        let tempdir = tempfile::tempdir().unwrap();
        for (time, expected) in [
            (SystemTime::UNIX_EPOCH, "file_1970-01-01.txt"),
            (
                SystemTime::UNIX_EPOCH - Duration::from_secs(1),
                "file_1969-12-31.txt",
            ),
            (
                SystemTime::UNIX_EPOCH + Duration::from_secs(86_400),
                "file_1970-01-02.txt",
            ),
        ] {
            let path = super::available_trash_path(tempdir.path(), OsStr::new("file.txt"), time)
                .await
                .unwrap();
            assert_eq!(path, tempdir.path().join(expected));
        }
    }

    #[tokio::test]
    async fn folder_listings_respect_configured_limit() {
        let folder = tempfile::tempdir().unwrap();
        for name in ["a.txt", "b.txt", "c.txt"] {
            tokio::fs::write(folder.path().join(name), name)
                .await
                .unwrap();
        }
        let path = FilePath {
            base: Arc::from(folder.path()),
            file: Arc::from(Path::new("")),
        };
        for limit in [0, 1, 2, 10] {
            let config = config(limit);
            let Some(super::File::Folder(files)) = super::load_file(path.clone(), config.clone())
                .await
                .unwrap()
            else {
                panic!("expected folder");
            };
            assert_eq!(files.len(), limit.min(3));
            let files = super::list_folder(path.clone(), config)
                .await
                .unwrap()
                .unwrap();
            assert_eq!(files.len(), limit.min(3));
        }
    }

    #[tokio::test]
    async fn images_load_as_metadata_and_transfer_as_base64() {
        use base64::Engine as _;
        use base64::prelude::BASE64_STANDARD;

        use crate::text_editor::fsio::File;

        let tempdir = tempfile::tempdir().unwrap();
        let bytes = [0, 255, 128, 13, 10, 42];
        for (extension, mime) in [
            ("gif", "image/gif"),
            ("PNG", "image/png"),
            ("bmp", "image/bmp"),
            ("ico", "image/vnd.microsoft.icon"),
            ("jpeg", "image/jpeg"),
            ("jpg", "image/jpeg"),
        ] {
            let name = format!("image.{extension}");
            let path = FilePath {
                base: Arc::from(tempdir.path()),
                file: Arc::from(Path::new(&name)),
            };
            tokio::fs::write(path.full_path(), bytes).await.unwrap();
            assert_eq!(super::super::image_mime_type(&path.file), Some(mime));
            assert!(matches!(
                super::load_file(path.clone(), config(2000)).await.unwrap(),
                Some(File::ImageFile { .. })
            ));
            assert!(matches!(
                super::load_file_metadata(path.clone()).await.unwrap(),
                Some(File::ImageFile { .. })
            ));
            let base64 = super::load_image(path).await.unwrap();
            assert_eq!(BASE64_STANDARD.decode(&base64).unwrap(), bytes);
            assert!(serde_json::to_string(&base64).unwrap().starts_with('"'));
        }
        assert_eq!(super::super::image_mime_type(Path::new("source.txt")), None);
    }

    #[tokio::test]
    async fn svg_loads_as_text_and_transfers_as_image() {
        use base64::Engine as _;
        use base64::prelude::BASE64_STANDARD;

        use crate::text_editor::fsio::File;

        let tempdir = tempfile::tempdir().unwrap();
        let content = "<svg xmlns=\"http://www.w3.org/2000/svg\"/>";
        for name in ["image.svg", "image.SVG"] {
            let path = FilePath {
                base: Arc::from(tempdir.path()),
                file: Arc::from(Path::new(name)),
            };
            tokio::fs::write(path.full_path(), content).await.unwrap();
            assert_eq!(
                super::super::image_mime_type(&path.file),
                Some("image/svg+xml")
            );
            assert!(matches!(
                super::load_file(path.clone(), config(2000)).await.unwrap(),
                Some(File::TextFile { content: loaded, .. }) if loaded.as_ref() == content
            ));
            assert!(matches!(
                super::load_file_metadata(path.clone()).await.unwrap(),
                Some(File::TextFile { .. })
            ));
            let base64 = super::load_image(path).await.unwrap();
            assert_eq!(BASE64_STANDARD.decode(base64).unwrap(), content.as_bytes());
        }
    }

    #[tokio::test]
    async fn create_file_in_folder() {
        let tempdir = tempfile::tempdir().unwrap();
        let path = FilePath {
            base: Arc::from(tempdir.path()),
            file: Arc::from("".as_ref()),
        };

        super::create_file(path, "  hello world.txt  ".to_owned())
            .await
            .unwrap();

        assert!(tempdir.path().join("hello world.txt").is_file());
    }

    #[tokio::test]
    async fn create_folder_in_folder() {
        let tempdir = tempfile::tempdir().unwrap();
        let path = FilePath {
            base: Arc::from(tempdir.path()),
            file: Arc::from("".as_ref()),
        };

        super::create_folder(path, "new folder".to_owned())
            .await
            .unwrap();

        assert!(tempdir.path().join("new folder").is_dir());
    }

    #[tokio::test]
    async fn move_file_into_folder() {
        let tempdir = tempfile::tempdir().unwrap();
        tokio::fs::create_dir(tempdir.path().join("destination"))
            .await
            .unwrap();
        tokio::fs::write(tempdir.path().join("source.txt"), "hello")
            .await
            .unwrap();
        let base: Arc<Path> = Arc::from(tempdir.path());

        super::move_file(
            FilePath {
                base: base.clone(),
                file: Arc::from("source.txt".as_ref()),
            },
            FilePath {
                base,
                file: Arc::from("destination".as_ref()),
            },
        )
        .await
        .unwrap();

        assert!(!tempdir.path().join("source.txt").exists());
        assert_eq!(
            "hello",
            tokio::fs::read_to_string(tempdir.path().join("destination/source.txt"))
                .await
                .unwrap()
        );
    }

    #[tokio::test]
    async fn move_folder_into_folder() {
        let tempdir = tempfile::tempdir().unwrap();
        tokio::fs::create_dir(tempdir.path().join("destination"))
            .await
            .unwrap();
        tokio::fs::create_dir(tempdir.path().join("source"))
            .await
            .unwrap();
        tokio::fs::write(tempdir.path().join("source/child.txt"), "hello")
            .await
            .unwrap();
        let base: Arc<Path> = Arc::from(tempdir.path());

        super::move_file(
            FilePath {
                base: base.clone(),
                file: Arc::from("source".as_ref()),
            },
            FilePath {
                base,
                file: Arc::from("destination".as_ref()),
            },
        )
        .await
        .unwrap();

        assert!(!tempdir.path().join("source").exists());
        assert_eq!(
            "hello",
            tokio::fs::read_to_string(tempdir.path().join("destination/source/child.txt"))
                .await
                .unwrap()
        );
    }

    #[tokio::test]
    async fn create_entry_rejects_nested_names() {
        let tempdir = tempfile::tempdir().unwrap();
        let path = FilePath {
            base: Arc::from(tempdir.path()),
            file: Arc::from("".as_ref()),
        };

        let error = super::create_file(path, "a/b.txt".to_owned())
            .await
            .unwrap_err();

        assert!(matches!(error, super::FsioError::InvalidEntryName { .. }));
    }

    #[tokio::test]
    async fn create_entry_rejects_file_parent() {
        let tempdir = tempfile::tempdir().unwrap();
        tokio::fs::write(tempdir.path().join("parent.txt"), "")
            .await
            .unwrap();
        let path = FilePath {
            base: Arc::from(tempdir.path()),
            file: Arc::from("parent.txt".as_ref()),
        };

        let error = super::create_file(path, "child.txt".to_owned())
            .await
            .unwrap_err();

        assert!(matches!(error, super::FsioError::ParentNotFolder { .. }));
    }

    #[tokio::test]
    async fn store_file_rejects_missing_path() {
        let tempdir = tempfile::tempdir().unwrap();
        let path = FilePath {
            base: Arc::from(tempdir.path()),
            file: Arc::from("missing.txt".as_ref()),
        };

        let error = super::store_file(path, "content".to_owned())
            .await
            .unwrap_err();

        assert!(matches!(error, super::FsioError::PathNotFound { .. }));
    }

    #[tokio::test]
    async fn trash_conflicts_date_existing_and_new_entries() {
        let tempdir = tempfile::tempdir().unwrap();
        let source = tempdir.path().join("source");
        let trash = tempdir.path().join("trash");
        tokio::fs::create_dir(&source).await.unwrap();
        tokio::fs::create_dir(&trash).await.unwrap();
        tokio::fs::write(source.join("file.tar.gz"), "new")
            .await
            .unwrap();
        tokio::fs::write(trash.join("file.tar.gz"), "old")
            .await
            .unwrap();

        let today = super::Timestamp::now()
            .to_zoned_datetime(super::TimeZone::UTC)
            .date();
        tokio::fs::write(trash.join(format!("file_{today}.tar.gz")), "first")
            .await
            .unwrap();

        let path = FilePath {
            base: Arc::from(source.as_ref()),
            file: Arc::from("file.tar.gz".as_ref()),
        };

        super::delete_file(path, trash.clone(), None::<&Path>)
            .await
            .unwrap();

        assert!(!source.join("file.tar.gz").exists());
        assert_eq!(
            tokio::fs::read_to_string(trash.join(format!("file_{today}-1.tar.gz")))
                .await
                .unwrap(),
            "old"
        );
        assert_eq!(
            tokio::fs::read_to_string(trash.join(format!("file_{today}-2.tar.gz")))
                .await
                .unwrap(),
            "new"
        );
    }

    #[test]
    fn split_archive_extension_keeps_tar_gz_together() {
        assert_eq!(
            super::split_archive_extension("file.tar.gz"),
            ("file", "tar.gz")
        );
        assert_eq!(super::split_archive_extension("file"), ("file", ""));
        assert_eq!(super::split_archive_extension(".env"), (".env", ""));
    }

    #[tokio::test]
    async fn git_file_deletes_to_repo_relative_trash() {
        let tempdir = tempfile::tempdir().unwrap();
        let repo = tempdir.path().join("repo");
        let fallback_trash = tempdir.path().join("fallback-trash");
        tokio::fs::create_dir(&repo).await.unwrap();
        std::process::Command::new("git")
            .args(["init"])
            .current_dir(&repo)
            .status()
            .unwrap();
        tokio::fs::write(repo.join("file.txt"), "deleted")
            .await
            .unwrap();

        let path = FilePath {
            base: Arc::from(repo.as_ref()),
            file: Arc::from("file.txt".as_ref()),
        };

        super::delete_file(path, &fallback_trash, Some(Path::new(".editor.trash")))
            .await
            .unwrap();

        assert!(!repo.join("file.txt").exists());
        assert!(!fallback_trash.exists());
        assert_eq!(
            tokio::fs::read_to_string(repo.join(".editor.trash/file.txt"))
                .await
                .unwrap(),
            "deleted"
        );
    }
}

#[nameth]
pub(super) async fn load_image(path: FilePath<Arc<Path>>) -> Result<String, FsioError> {
    let data = tokio::fs::read(path.full_path()).await?;
    Ok(BASE64_STANDARD.encode(data))
}
