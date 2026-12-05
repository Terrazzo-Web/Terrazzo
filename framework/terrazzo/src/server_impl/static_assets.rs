//! Server-side assets

use std::collections::HashMap;
use std::ffi::OsStr;
use std::future::ready;
use std::path::Path;
#[cfg(feature = "debug")]
use std::path::PathBuf;
use std::sync::RwLock;

use axum::body::Body;
#[cfg(not(feature = "debug"))]
use axum::body::Bytes;
use axum::response::Response;
use http::HeaderValue;
use http::header;
use tracing::debug;
use tracing::warn;

static ASSETS: RwLock<Option<HashMap<String, Asset>>> = RwLock::new(None);

/// Server-side asset.
#[must_use]
pub struct AssetBuilder {
    pub asset_name: String,

    mime: Option<HeaderValue>,

    #[cfg(feature = "debug")]
    full_path: PathBuf,

    #[cfg(not(feature = "debug"))]
    content: &'static AssetContent,
}

impl AssetBuilder {
    /// Create a file-backed asset for development.
    #[cfg(feature = "debug")]
    pub fn new(full_path: impl AsRef<Path>) -> Self {
        let full_path = full_path.as_ref().to_owned();
        let asset_name = asset_name(&full_path);
        Self {
            asset_name,
            full_path,
            mime: None,
        }
    }

    /// Create an asset from bytes compressed by the declaration macros.
    #[cfg(not(feature = "debug"))]
    pub fn new(full_path: impl AsRef<Path>, content: &'static AssetContent) -> Self {
        let asset_name = asset_name(full_path);
        Self {
            asset_name,
            mime: None,
            content,
        }
    }

    /// Tweaks the name of the asset.
    pub fn asset_name(self, asset_name: impl Into<String>) -> Self {
        Self {
            asset_name: asset_name.into(),
            ..self
        }
    }

    /// Tweaks the file extension of the asset file.
    pub fn extension(self, extension: impl AsRef<OsStr>) -> Self {
        Self {
            asset_name: Path::new(&self.asset_name)
                .with_extension(extension)
                .to_str()
                .unwrap()
                .to_owned(),
            ..self
        }
    }

    /// Tweaks the mime type of the asset.
    /// This affects the "Content-Type" header.
    pub fn mime<M>(self, mime: M) -> Self
    where
        HeaderValue: TryFrom<M>,
        <HeaderValue as TryFrom<M>>::Error: Into<http::Error>,
    {
        let mime = Some(mime.try_into().map_err(Into::into).unwrap());
        Self { mime, ..self }
    }

    /// Records the asset in a static table.
    pub fn install(self) {
        #[cfg(feature = "debug")]
        debug!("Installing {:?} => {:?}", self.asset_name, self.full_path);
        let mime = if let Some(mime) = self.mime {
            mime
        } else {
            mime_guess::from_path(&self.asset_name)
                .first_raw()
                .map(HeaderValue::from_static)
                .unwrap_or_else(|| {
                    HeaderValue::from_str(mime::APPLICATION_OCTET_STREAM.as_ref()).unwrap()
                })
        };

        #[cfg(not(feature = "debug"))]
        add(
            self.asset_name,
            Asset {
                mime,
                content: self.content,
            },
        );

        #[cfg(feature = "debug")]
        add(
            self.asset_name,
            Asset {
                mime,
                full_path: self.full_path,
            },
        );
    }
}

fn asset_name(full_path: impl AsRef<Path>) -> String {
    let full_path = full_path.as_ref().to_owned();
    let asset_name = full_path.file_name().unwrap();
    asset_name.to_str().unwrap().to_owned()
}

/// Declares a file as a static asset.
///
/// Non-debug builds embed Zstandard-compressed bytes.
/// Debug builds read the original file from disk.
#[macro_export]
#[cfg(not(feature = "debug"))]
macro_rules! declare_asset {
    ($file:expr $(,)?) => {
        $crate::static_assets::AssetBuilder::new(
            concat!(env!("CARGO_MANIFEST_DIR"), "/", $file),
            $crate::static_assets::__macro_support::include_compressed!(
                $crate::static_assets::AssetContent,
                concat!(env!("CARGO_MANIFEST_DIR"), "/", $file)
            ),
        )
    };
}

#[macro_export]
#[cfg(feature = "debug")]
macro_rules! declare_asset {
    ($file:expr $(,)?) => {
        $crate::static_assets::AssetBuilder::new(concat!(env!("CARGO_MANIFEST_DIR"), "/", $file))
    };
}

#[cfg(feature = "debug")]
#[macro_export]
macro_rules! declare_scss_asset {
    ($file:expr $(,)?) => {
        $crate::static_assets::AssetBuilder::new(concat!(env!("CARGO_MANIFEST_DIR"), "/", $file))
            .mime($crate::mime::TEXT_CSS_UTF_8.as_ref())
            .extension("css")
    };
}

#[cfg(all(not(feature = "rustdoc"), not(feature = "debug")))]
#[macro_export]
macro_rules! declare_scss_asset {
    ($file:expr $(,)?) => {
        $crate::static_assets::AssetBuilder::new(
            concat!(env!("CARGO_MANIFEST_DIR"), "/", $file),
            $crate::static_assets::__macro_support::include_compressed_scss!(
                $crate::static_assets::AssetContent,
                concat!(env!("CARGO_MANIFEST_DIR"), "/", $file)
            ),
        )
        .mime($crate::mime::TEXT_CSS_UTF_8.as_ref())
        .extension("css")
    };
}

/// Declares a scss file as a static asset.
///
/// The content of the file is compiled from SCSS into CSS and included in the server binary.
#[cfg(all(feature = "rustdoc", not(feature = "debug")))]
#[macro_export]
macro_rules! declare_scss_asset {
    ($file:expr $(,)?) => {
        // An empty Zstandard frame stands in for generated CSS when building docs.
        $crate::static_assets::AssetBuilder::new($file, {
            static CONTENT: $crate::static_assets::AssetContent =
                $crate::static_assets::AssetContent {
                    bytes: b"\x28\xb5\x2f\xfd\x20\x00\x01\x00\x00",
                    etag: "\"empty\"",
                };
            &CONTENT
        })
        .mime($crate::mime::TEXT_CSS_UTF_8.as_ref())
        .extension("css")
    };
}

#[doc(hidden)]
pub mod __macro_support {
    pub use terrazzo_macro::include_compressed;
    pub use terrazzo_macro::include_compressed_dir;
    pub use terrazzo_macro::include_compressed_scss;
}

/// Compile-time compressed asset data emitted by the declaration macros.
#[doc(hidden)]
#[cfg(not(feature = "debug"))]
pub struct AssetContent {
    pub bytes: &'static [u8],
    pub etag: &'static str,
}

struct Asset {
    mime: HeaderValue,

    #[cfg(feature = "debug")]
    full_path: PathBuf,

    #[cfg(not(feature = "debug"))]
    content: &'static AssetContent,
}

fn add(name: String, value: Asset) {
    let mut assets = ASSETS.write().unwrap();
    if let Some(assets) = &mut *assets {
        let old = assets.insert(name.clone(), value);
        assert!(old.is_none(), "Duplicate asset '{name}'");
        return;
    }

    let mut map = HashMap::new();
    map.insert(name, value);
    *assets = Some(map);
}

/// Prints the registered asset dependencies in a Bazel-loadable format.
#[cfg(feature = "debug")]
pub fn echo_asset_dependencies(cargo_manifest_dir: impl AsRef<Path>) {
    let cargo_manifest_dir = cargo_manifest_dir.as_ref();
    println!(r#""""Generated assets dependencies constants.""""#);
    println!();
    println!("ASSETS = [");
    for asset_path in asset_paths() {
        if let Ok(asset_path) = asset_path.strip_prefix(cargo_manifest_dir)
            && asset_path.starts_with("assets")
        {
            println!("{asset_path:?},");
        }
    }
    println!("]");
}

/// Lists the source paths of all registered static assets.
#[cfg(feature = "debug")]
fn asset_paths() -> Vec<PathBuf> {
    let assets = ASSETS.read().unwrap();
    let Some(assets) = assets.as_ref() else {
        return Vec::new();
    };
    let mut asset_paths = assets
        .values()
        .map(|asset| asset.full_path.clone())
        .collect::<Vec<_>>();
    asset_paths.sort();
    asset_paths
}

/// Axum handler that serves all the registered static assets.
pub fn get(path: &str) -> std::future::Ready<Response<Body>> {
    get_with_cache_control(path, "public, max-age=31536000, immutable", None)
}

/// Serve an asset with an explicit release-mode cache policy.
/// Debug responses omit Cache-Control.
pub fn get_with_cache_control(
    path: &str,
    cache: &'static str,
    if_none_match: Option<&HeaderValue>,
) -> std::future::Ready<Response<Body>> {
    debug!("Getting {path}");
    let assets = ASSETS.read().expect(path);
    let Some(asset) = assets.as_ref().and_then(|assets| assets.get(path)) else {
        warn!("Not found: {path}");
        return ready(Response::builder().status(404).body(Body::empty()).unwrap());
    };

    #[cfg(not(feature = "debug"))]
    return ready(compressed_response(asset, cache, if_none_match));

    #[cfg(feature = "debug")]
    {
        let _ = (cache, if_none_match);
        let content = get_asset_content(path, asset);
        return ready(
            Response::builder()
                .header(header::CONTENT_TYPE, asset.mime.clone())
                .header(header::CONTENT_LENGTH, content.len())
                .body(Body::from(content))
                .expect(path),
        );
    }
}

#[cfg(not(feature = "debug"))]
fn compressed_response(
    asset: &Asset,
    cache: &'static str,
    if_none_match: Option<&HeaderValue>,
) -> Response<Body> {
    let response = Response::builder()
        .header(header::CONTENT_TYPE, asset.mime.clone())
        .header(header::CONTENT_ENCODING, "zstd")
        .header(header::CACHE_CONTROL, cache)
        .header(header::ETAG, asset.content.etag);
    if if_none_match.is_some_and(|etag| etag == asset.content.etag) {
        return response.status(304).body(Body::empty()).unwrap();
    }
    response
        .header(header::CONTENT_LENGTH, asset.content.bytes.len())
        .body(Body::from(Bytes::from_static(asset.content.bytes)))
        .unwrap()
}

#[cfg(feature = "debug")]
fn get_asset_content(path: &str, asset: &Asset) -> Vec<u8> {
    #[cfg(all(feature = "debug", not(feature = "client")))]
    {
        let asset_extension = || {
            asset
                .full_path
                .extension()
                .unwrap_or_default()
                .to_ascii_lowercase()
        };
        let path_extension = || {
            Path::new(path)
                .extension()
                .unwrap_or_default()
                .to_ascii_lowercase()
        };
        if asset_extension() == "scss" && path_extension() == "css" {
            use rsass::output::Format;
            use rsass::output::Style;
            return rsass::compile_scss_path(
                &asset.full_path,
                Format {
                    style: Style::Expanded,
                    precision: 10,
                },
            )
            .unwrap();
        }
    }
    return std::fs::read(&asset.full_path).unwrap_or_else(|_| {
        panic!(
            "path:{path} full_path:{}",
            asset.full_path.to_string_lossy()
        )
    });
}

/// Macro to load a folder of static assets.
///
/// Debug builds register source paths; release builds precompress each file.
#[macro_export]
#[cfg(feature = "debug")]
macro_rules! declare_assets_dir {
    ($prefix:literal, $dir:tt) => {{
        let root = $crate::static_assets::resolve_root($dir);
        $crate::static_assets::install_dir($prefix, &root, &root);
    }};
}

#[macro_export]
#[cfg(not(feature = "debug"))]
macro_rules! declare_assets_dir {
    ($prefix:literal, $dir:tt) => {{
        for &(name, full_path, content) in
            $crate::static_assets::__macro_support::include_compressed_dir!($crate::static_assets::AssetContent, $dir)
        {
            $crate::static_assets::AssetBuilder::new(full_path, content)
                .asset_name(format!("{}/{}", $prefix, name))
                .install();
        }
    }};
}

/// Registers a directory's source paths for uncompressed development assets.
#[cfg(feature = "debug")]
pub fn install_dir(prefix: &str, root: &Path, dir: &Path) {
    for entry in std::fs::read_dir(dir).expect("asset directory") {
        let path = entry.expect("asset entry").path();
        if path.is_dir() {
            install_dir(prefix, root, &path);
        } else {
            let asset_name = Path::new(prefix).join(path.strip_prefix(root).unwrap());
            AssetBuilder::new(&path)
                .asset_name(asset_name.to_str().unwrap())
                .install();
        }
    }
}

#[cfg(feature = "debug")]
pub fn resolve_root(root: impl AsRef<Path>) -> PathBuf {
    let mut result = PathBuf::new();
    for leg in root.as_ref().iter() {
        if leg.as_encoded_bytes().starts_with(b"$") {
            let leg = std::env::var(&leg.to_string_lossy().as_ref()[1..]);
            result.push(
                leg.inspect_err(|error| {
                    eprintln!(
                        "Failed to resolve root for {:?}. ERROR={error}",
                        root.as_ref()
                    )
                })
                .unwrap(),
            );
        } else {
            result.push(leg);
        }
    }
    return result;
}
