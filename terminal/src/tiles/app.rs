#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, serde::Serialize, serde::Deserialize)]
pub enum App {
    #[cfg_attr(not(feature = "diagnostics"), serde(rename = "Z"))]
    Default,

    #[cfg_attr(not(feature = "diagnostics"), serde(rename = "F"))]
    Favorites,

    #[cfg(feature = "terminal")]
    #[default]
    #[cfg_attr(not(feature = "diagnostics"), serde(rename = "T"))]
    Terminal,

    #[cfg(feature = "text-editor")]
    #[cfg_attr(not(feature = "terminal"), default)]
    #[cfg_attr(not(feature = "diagnostics"), serde(rename = "E"))]
    TextEditor,

    #[cfg(feature = "converter")]
    #[cfg_attr(not(any(feature = "terminal", feature = "text-editor")), default)]
    #[cfg_attr(not(feature = "diagnostics"), serde(rename = "C"))]
    Converter,

    #[cfg(feature = "port-forward")]
    #[cfg_attr(
        not(any(feature = "terminal", feature = "text-editor", feature = "converter")),
        default
    )]
    #[cfg_attr(not(feature = "diagnostics"), serde(rename = "P"))]
    PortForward,

    #[cfg(feature = "metrics")]
    #[cfg_attr(
        not(any(
            feature = "terminal",
            feature = "text-editor",
            feature = "converter",
            feature = "port-forward"
        )),
        default
    )]
    #[cfg_attr(not(feature = "diagnostics"), serde(rename = "M"))]
    Metrics,

    #[cfg(feature = "rdp")]
    #[cfg_attr(
        not(any(
            feature = "terminal",
            feature = "text-editor",
            feature = "converter",
            feature = "port-forward",
            feature = "metrics"
        )),
        default
    )]
    #[cfg_attr(not(feature = "diagnostics"), serde(rename = "R"))]
    Rdp,

    #[cfg(feature = "geometry")]
    #[cfg_attr(
        not(any(
            feature = "terminal",
            feature = "text-editor",
            feature = "converter",
            feature = "port-forward",
            feature = "metrics",
            feature = "rdp"
        )),
        default
    )]
    #[cfg_attr(not(feature = "diagnostics"), serde(rename = "G"))]
    Geometry,
}

impl App {
    /// Apps available for selection, excluding the Default app picker.
    pub const APPS: &'static [Self] = &[
        Self::Favorites,
        #[cfg(feature = "terminal")]
        Self::Terminal,
        #[cfg(feature = "text-editor")]
        Self::TextEditor,
        #[cfg(feature = "converter")]
        Self::Converter,
        #[cfg(feature = "port-forward")]
        Self::PortForward,
        #[cfg(feature = "metrics")]
        Self::Metrics,
        #[cfg(feature = "rdp")]
        Self::Rdp,
        #[cfg(feature = "geometry")]
        Self::Geometry,
    ];
}

impl std::fmt::Display for App {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        match self {
            App::Default => "Default",
            App::Favorites => "Favorites",
            #[cfg(feature = "terminal")]
            App::Terminal => "Terminal",
            #[cfg(feature = "text-editor")]
            App::TextEditor => "Text editor",
            #[cfg(feature = "converter")]
            App::Converter => "Converter",
            #[cfg(feature = "port-forward")]
            App::PortForward => "Port forward",
            #[cfg(feature = "metrics")]
            App::Metrics => "Metrics",
            #[cfg(feature = "rdp")]
            App::Rdp => "RDP",
            #[cfg(feature = "geometry")]
            App::Geometry => "Geometry",
        }
        .fmt(f)
    }
}

/// Persisted settings for the apps hosted by a tile.
#[derive(Clone, Debug, Default, PartialEq, Eq, serde::Serialize, serde::Deserialize)]
#[serde(default)]
pub struct AppConfig {
    #[cfg(feature = "rdp")]
    #[serde(skip_serializing_if = "Option::is_none")]
    pub rdp: Option<crate::rdp::RdpConfigPtr>,
    #[cfg(feature = "text-editor")]
    #[serde(skip_serializing_if = "Option::is_none")]
    pub editor_path:
        Option<crate::text_editor::file_path::FilePath<std::sync::Arc<std::path::Path>>>,
}
