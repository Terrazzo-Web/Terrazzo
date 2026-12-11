use std::collections::HashMap;
use std::future::ready;
use std::path::Path;
use std::path::PathBuf;
use std::sync::Arc;
use std::time::Duration;

use futures::FutureExt as _;
use futures::Stream;
use futures::StreamExt as _;
use futures::TryStreamExt as _;
use nameth::NamedEnumValues as _;
use nameth::nameth;
use regex::Regex;
use server_fn::ServerFnError;
use server_fn::codec::TextStream;
use terrazzo::autoclone;
use tracing::Span;
use tracing::debug;
use tracing::info_span;
use tracing::warn;
use tracing_futures::Instrument as _;

use self::tantivy::IndexSettings;
use self::tantivy::SearchIndexError;
use crate::api::client_address::ClientAddress;
use crate::backend::client_service::grpc_error::GrpcError;
use crate::backend::client_service::grpc_error::IsGrpcError;
use crate::backend::client_service::remote_fn_service;
use crate::metrics::backend::MeteredStream as _;
use crate::metrics::backend::gauge;
use crate::text_editor::fsio::FileMetadata;
use crate::text_editor::fsio::git::git_repo_root;
use crate::utils::ndjson_utils::serialize_line;

static MAX_RESULTS: usize = 100;
static MAX_QUERY_TIME: Duration = Duration::from_secs(10);

mod filenames;
mod highlights;
pub mod tantivy;
mod utils;

pub use self::highlights::get_highlight_ranges;
pub use self::tantivy::reconcile_touched_path;

pub async fn search(
    remote: ClientAddress,
    base: Arc<Path>,
    input: String,
) -> Result<TextStream, ServerFnError> {
    debug!(%remote, "Calling search({base:?}, {input:?})");
    let stream = SEARCH_FN.call(remote, (base, input)).await?;
    let stream = stream.inspect_err(|error| warn!(%error, "Search stream failed"));
    let stream = stream.filter_map(|item| {
        let item = item.map(|item| {
            serialize_line(&item)
                .inspect_err(|error| warn!("Failed to serialize: {error}"))
                .ok()
        });
        let item = item.transpose();
        return ready(item);
    });
    Ok(TextStream::new(
        stream.map_err(Into::into).instrument(Span::current()),
    ))
}

remote_fn_service::streaming::declare_remote_fn!(
    SEARCH_FN,
    "texteditor.search",
    (Arc<Path>, String),
    FileMetadata,
    |server, (base, input)| {
        let settings = {
            let server = server.config().server.borrow();
            IndexSettings {
                cache_dir: server.tantivy_cache.clone(),
                refresh_interval: server.search_index_refresh,
                stale_after: server.search_index_stale_after,
            }
        };
        futures::stream::once(async move {
            let span = info_span!("Search", ?base, ?input);
            match search_impl(base, input, settings).instrument(span).await {
                Ok(stream) => stream.left_stream(),
                Err(error) => futures::stream::once(ready(Err(error))).right_stream(),
            }
        })
        .flatten()
        .map_err(GrpcError::from)
        .meter(gauge!(TantivySearches))
    }
);

#[nameth]
#[derive(thiserror::Error, Debug)]
pub enum SearchError {
    #[error("[{n}] Failed to parse regular expression '{0}': {1}", n = self.name())]
    Regex(String, regex::Error),

    #[error("[{n}] {0}", n = self.name())]
    NotGit(Arc<Path>),

    #[error("[{n}] {0}", n = self.name())]
    InvalidRepoRootPrefix(std::path::StripPrefixError),

    #[error("[{n}] {0}", n = self.name())]
    GitLsFilesError(std::io::Error),

    #[error("[{n}] {0}", n = self.name())]
    SearchIndex(Arc<SearchIndexError>),
}

impl IsGrpcError for SearchError {
    fn code(&self) -> tonic::Code {
        match self {
            Self::Regex { .. } => tonic::Code::InvalidArgument,
            Self::NotGit { .. } => tonic::Code::InvalidArgument,
            Self::InvalidRepoRootPrefix { .. } => tonic::Code::InvalidArgument,
            Self::GitLsFilesError { .. } => tonic::Code::FailedPrecondition,
            Self::SearchIndex { .. } => tonic::Code::Internal,
        }
    }
}

async fn search_impl(
    base: Arc<Path>,
    input: String,
    settings: IndexSettings,
) -> Result<impl Stream<Item = Result<FileMetadata, SearchError>>, SearchError> {
    let repo_root = git_repo_root(base.clone())
        .await
        .ok_or_else(|| SearchError::NotGit(base.clone()))?;

    let mut tantivy_search = futures::stream::once(tantivy_search(
        base.clone(),
        input.clone(),
        settings,
        repo_root.clone(),
    ))
    .map(|tantivy_search| match tantivy_search {
        Ok(tantivy_search) => tantivy_search.boxed(),
        Err(error) => {
            warn!("Failed to run Tantivy search: {error}");
            futures::stream::empty().boxed()
        }
    })
    .flatten()
    .boxed()
    .peekable();
    let has_tantivy_search = std::pin::Pin::new(&mut tantivy_search)
        .peek()
        .await
        .is_some();

    Ok(if has_tantivy_search {
        tantivy_search.left_stream()
    } else {
        futures::stream::once(filename_search(base, input, repo_root))
            .map(|filename_search| match filename_search {
                Ok(filename_search) => filename_search.boxed(),
                Err(error) => {
                    warn!("Failed to run Filename search: {error}");
                    futures::stream::empty().boxed()
                }
            })
            .flatten()
            .right_stream()
    }
    .take(MAX_RESULTS)
    .take_until(tokio::time::sleep(MAX_QUERY_TIME)))
}

#[autoclone]
async fn filename_search(
    base: Arc<Path>,
    input: String,
    repo_root: Arc<Path>,
) -> Result<impl Stream<Item = Result<FileMetadata, SearchError>> + Send, SearchError> {
    let regex =
        Arc::new(Regex::new(&input).map_err(|error| SearchError::Regex(input.clone(), error))?);
    Ok(self::utils::git_files(repo_root.clone(), base.clone())
        .await?
        .filter_map(move |path| {
            autoclone!(base);
            filenames::process_path(base.clone(), path, regex.clone())
                .map(|maybe| maybe.transpose())
        }))
}

async fn tantivy_search(
    base: Arc<Path>,
    input: String,
    settings: IndexSettings,
    repo_root: Arc<Path>,
) -> Result<impl Stream<Item = Result<FileMetadata, SearchError>> + Send, SearchError> {
    let repository_index = tantivy::repository_index(repo_root.clone(), settings)
        .await
        .map_err(SearchError::SearchIndex)?;
    let content_paths = match repository_index
        .search(&escape(&input), MAX_RESULTS)
        .await
        .map_err(|error| SearchError::SearchIndex(Arc::new(error)))
    {
        Ok(content_paths) if !content_paths.is_empty() => content_paths,
        _ => repository_index
            .search(&input, MAX_RESULTS)
            .await
            .map_err(|error| SearchError::SearchIndex(Arc::new(error)))?,
    };
    repository_index.refresh_if_stale();
    let content_matches =
        futures::stream::iter(content_paths.into_iter().map(Ok)).filter_map(move |path| {
            process_index_path(repo_root.clone(), base.clone(), path).map(|maybe| maybe.transpose())
        });
    Ok(content_matches)
}

fn escape(input: &str) -> String {
    format!(r#""{}""#, input.replace('\\', r"\\").replace('"', r#"\\""#))
}

#[cfg(test)]
#[test]
fn test_escape() {
    assert_eq!(r#""abc""#, escape("abc"));
    assert_eq!(r#""abc\\\\"""#, escape(r#"abc\""#));
}

async fn process_index_path(
    repo_root: Arc<Path>,
    base: Arc<Path>,
    path: Result<PathBuf, SearchError>,
) -> Result<Option<FileMetadata>, SearchError> {
    let path = path?;
    let base_from_root = base
        .strip_prefix(&repo_root)
        .map_err(SearchError::InvalidRepoRootPrefix)?;
    let Ok(path_from_base) = path.strip_prefix(base_from_root) else {
        return Ok(None);
    };
    let full_path = repo_root.join(&path);
    let Some(metadata) = tokio::fs::symlink_metadata(&full_path).await.ok() else {
        reconcile_touched_path(&full_path).await;
        return Ok(None);
    };
    let result = FileMetadata::make(
        path_from_base.display().to_string().into(),
        Ok(&metadata),
        &mut HashMap::new(),
        &mut HashMap::new(),
    )
    .await;
    Ok(Some(result))
}

/// Search only indexed paths, keeping suggestions within the editor base directory.
pub async fn autocomplete_paths(
    base: &Path,
    input: &str,
    settings: IndexSettings,
    limit: usize,
) -> Result<Vec<PathBuf>, Arc<SearchIndexError>> {
    let Some(root) = git_repo_root(base).await else {
        return Ok(vec![]);
    };
    let repository_index = tantivy::repository_index(root.clone(), settings).await?;
    let relative_base = base.strip_prefix(&root).unwrap_or(base);
    let paths = repository_index
        .search_paths(input, relative_base, limit)
        .await
        .map_err(Arc::new)?;
    repository_index.refresh_if_stale();
    Ok(paths
        .into_iter()
        .map(|path| root.join(path))
        .filter(|path| path.starts_with(base))
        .collect())
}
