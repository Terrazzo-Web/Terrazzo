pub mod static_assets;

/// Installs assets from the shared library
///
/// i.e. `common.scss` used by the widgets library.
pub fn install_assets() {
    #[cfg(feature = "debug")]
    crate::declare_scss_asset!("target/css/common-debug.scss")
        .asset_name("common.css")
        .install();
    #[cfg(not(feature = "debug"))]
    crate::declare_scss_asset!("target/css/common.scss").install();
}

pub use ::axum;
pub use ::http;
pub use ::mime;
#[cfg(all(feature = "server", not(feature = "client")))]
pub use terrazzo_macro::server;
