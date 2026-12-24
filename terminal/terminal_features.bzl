"""Generated feature dependency constants."""

load("//bazel/feature_deps:feature_deps_rules.bzl", "base_compute_srcs")

_ALL_FEATURES = ["bazel", "client", "client-all", "client-prod", "concise-traces", "converter", "converter-client", "converter-server", "debug", "diagnostics", "geometry", "geometry-client", "geometry-server", "logs-panel", "logs-panel-client", "logs-panel-server", "max-level-debug", "max-level-info", "metrics", "metrics-client", "metrics-server", "no_wasm_build", "port-forward", "port-forward-client", "port-forward-server", "prod", "rdp", "rdp-client", "rdp-server", "remote-fn", "remote-fn-streaming", "remote-fn-unary", "remotes-ui", "rustdoc", "server", "server-all", "terminal", "terminal-client", "terminal-server", "text-editor", "text-editor-client", "text-editor-server", "tiles-state", "tiles-state-client", "tiles-state-server"]
BAZEL_DEPS = []
BAZEL_FEATURES = ["bazel"]
CLIENT_DEPS = [
    "//utils/css/css",
    "@crates//:wasm-bindgen",
    "@crates//:wasm-bindgen-futures",
    "@crates//:web-sys",
]
CLIENT_FEATURES = ["client"]
CONVERTER_DEPS = []
CONVERTER_FEATURES = ["converter"]
REMOTES_UI_DEPS = []
REMOTES_UI_FEATURES = ["remotes-ui"]
TILES_STATE_DEPS = []
TILES_STATE_FEATURES = ["tiles-state"]
TILES_STATE_CLIENT_DEPS = TILES_STATE_DEPS + ["@crates//:futures"]
TILES_STATE_CLIENT_FEATURES = TILES_STATE_FEATURES + ["tiles-state-client"]
CONVERTER_CLIENT_DEPS = CLIENT_DEPS + CONVERTER_DEPS + REMOTES_UI_DEPS + TILES_STATE_CLIENT_DEPS + ["@crates//:web-sys"]
CONVERTER_CLIENT_FEATURES = CLIENT_FEATURES + CONVERTER_FEATURES + REMOTES_UI_FEATURES + TILES_STATE_CLIENT_FEATURES + ["converter-client"]
GEOMETRY_DEPS = []
GEOMETRY_FEATURES = ["geometry"]
GEOMETRY_CLIENT_DEPS = CLIENT_DEPS + GEOMETRY_DEPS + REMOTES_UI_DEPS
GEOMETRY_CLIENT_FEATURES = CLIENT_FEATURES + GEOMETRY_FEATURES + REMOTES_UI_FEATURES + ["geometry-client"]
LOGS_PANEL_DEPS = []
LOGS_PANEL_FEATURES = ["logs-panel"]
LOGS_PANEL_CLIENT_DEPS = CLIENT_DEPS + LOGS_PANEL_DEPS + [
    "@crates//:futures",
    "@crates//:scopeguard",
]
LOGS_PANEL_CLIENT_FEATURES = CLIENT_FEATURES + LOGS_PANEL_FEATURES + ["logs-panel-client"]
METRICS_DEPS = []
METRICS_FEATURES = ["metrics"]
METRICS_CLIENT_DEPS = CLIENT_DEPS + METRICS_DEPS + REMOTES_UI_DEPS + [
    "@crates//:futures",
    "@crates//:scopeguard",
    "@crates//:web-sys",
]
METRICS_CLIENT_FEATURES = CLIENT_FEATURES + METRICS_FEATURES + REMOTES_UI_FEATURES + ["metrics-client"]
PORT_FORWARD_DEPS = []
PORT_FORWARD_FEATURES = ["port-forward"]
PORT_FORWARD_CLIENT_DEPS = CLIENT_DEPS + PORT_FORWARD_DEPS + REMOTES_UI_DEPS + [
    "@crates//:bitflags",
    "@crates//:scopeguard",
    "@crates//:web-sys",
]
PORT_FORWARD_CLIENT_FEATURES = CLIENT_FEATURES + PORT_FORWARD_FEATURES + REMOTES_UI_FEATURES + ["port-forward-client"]
RDP_DEPS = []
RDP_FEATURES = ["rdp"]
RDP_CLIENT_DEPS = CLIENT_DEPS + RDP_DEPS + REMOTES_UI_DEPS + [
    "@crates//:base64",
    "@crates//:futures",
    "@crates//:getrandom",
    "@crates//:ironrdp",
    "@crates//:scopeguard",
    "@crates//:web-sys",
]
RDP_CLIENT_FEATURES = CLIENT_FEATURES + RDP_FEATURES + REMOTES_UI_FEATURES + ["rdp-client"]
TERMINAL_DEPS = []
TERMINAL_FEATURES = ["terminal"]
TERMINAL_CLIENT_DEPS = CLIENT_DEPS + TERMINAL_DEPS + TILES_STATE_CLIENT_DEPS + [
    "@crates//:base64",
    "@crates//:futures",
    "@crates//:scopeguard",
    "@crates//:web-sys",
]
TERMINAL_CLIENT_FEATURES = CLIENT_FEATURES + TERMINAL_FEATURES + TILES_STATE_CLIENT_FEATURES + ["terminal-client"]
TEXT_EDITOR_DEPS = []
TEXT_EDITOR_FEATURES = ["text-editor"]
TEXT_EDITOR_CLIENT_DEPS = CLIENT_DEPS + REMOTES_UI_DEPS + TEXT_EDITOR_DEPS + TILES_STATE_CLIENT_DEPS + [
    "@crates//:base64",
    "@crates//:futures",
    "@crates//:scopeguard",
    "@crates//:serde-wasm-bindgen",
    "@crates//:web-sys",
]
TEXT_EDITOR_CLIENT_FEATURES = CLIENT_FEATURES + REMOTES_UI_FEATURES + TEXT_EDITOR_FEATURES + TILES_STATE_CLIENT_FEATURES + ["text-editor-client"]
CLIENT_ALL_DEPS = CONVERTER_CLIENT_DEPS + GEOMETRY_CLIENT_DEPS + LOGS_PANEL_CLIENT_DEPS + METRICS_CLIENT_DEPS + PORT_FORWARD_CLIENT_DEPS + RDP_CLIENT_DEPS + TERMINAL_CLIENT_DEPS + TEXT_EDITOR_CLIENT_DEPS
CLIENT_ALL_FEATURES = CONVERTER_CLIENT_FEATURES + GEOMETRY_CLIENT_FEATURES + LOGS_PANEL_CLIENT_FEATURES + METRICS_CLIENT_FEATURES + PORT_FORWARD_CLIENT_FEATURES + RDP_CLIENT_FEATURES + TERMINAL_CLIENT_FEATURES + TEXT_EDITOR_CLIENT_FEATURES + ["client-all"]
CONCISE_TRACES_DEPS = []
CONCISE_TRACES_FEATURES = ["concise-traces"]
MAX_LEVEL_INFO_DEPS = CONCISE_TRACES_DEPS
MAX_LEVEL_INFO_FEATURES = CONCISE_TRACES_FEATURES + ["max-level-info"]
CLIENT_PROD_DEPS = CLIENT_ALL_DEPS + MAX_LEVEL_INFO_DEPS
CLIENT_PROD_FEATURES = CLIENT_ALL_FEATURES + MAX_LEVEL_INFO_FEATURES + ["client-prod"]
REMOTE_FN_DEPS = []
REMOTE_FN_FEATURES = ["remote-fn"]
REMOTE_FN_UNARY_DEPS = REMOTE_FN_DEPS + ["@crates//:inventory"]
REMOTE_FN_UNARY_FEATURES = REMOTE_FN_FEATURES + ["remote-fn-unary"]
SERVER_DEPS = [
    "//remote/client",
    "//remote/common",
    "@crates//:axum-extra",
    "@crates//:base64",
    "@crates//:clap",
    "@crates//:flate2",
    "@crates//:futures",
    "@crates//:humantime",
    "@crates//:jsonwebtoken",
    "@crates//:lzma-rust2",
    "@crates//:mimalloc",
    "@crates//:nix",
    "@crates//:notify",
    "@crates//:openssl",
    "@crates//:pbkdf2",
    "@crates//:pin-project",
    "@crates//:prost",
    "@crates//:prost-types",
    "@crates//:reqwest",
    "@crates//:rpassword",
    "@crates//:scopeguard",
    "@crates//:semver",
    "@crates//:serde-saphyr",
    "@crates//:sha2",
    "@crates//:tar",
    "@crates//:tempfile",
    "@crates//:tokio",
    "@crates//:toml",
    "@crates//:tonic",
    "@crates//:tonic-prost",
    "@crates//:tower",
    "@crates//:tower-http",
    "@crates//:tracing",
    "@crates//:url",
    "@crates//:uuid",
]
SERVER_FEATURES = ["server"]
TILES_STATE_SERVER_DEPS = TILES_STATE_DEPS + ["@crates//:const_format"]
TILES_STATE_SERVER_FEATURES = TILES_STATE_FEATURES + ["tiles-state-server"]
CONVERTER_SERVER_DEPS = CONVERTER_DEPS + REMOTE_FN_UNARY_DEPS + SERVER_DEPS + TILES_STATE_SERVER_DEPS + [
    "@crates//:cms",
    "@crates//:hickory-client",
    "@crates//:oid-registry",
    "@crates//:regex",
    "@crates//:rustls-native-certs",
    "@crates//:serde-saphyr",
    "@crates//:simple_asn1",
    "@crates//:tls-parser",
    "@crates//:tokio-rustls",
    "@crates//:unescaper",
    "@crates//:x509-parser",
]
CONVERTER_SERVER_FEATURES = CONVERTER_FEATURES + REMOTE_FN_UNARY_FEATURES + SERVER_FEATURES + TILES_STATE_SERVER_FEATURES + ["converter-server"]
DEBUG_DEPS = []
DEBUG_FEATURES = ["debug"]
DIAGNOSTICS_DEPS = []
DIAGNOSTICS_FEATURES = ["diagnostics"]
GEOMETRY_SERVER_DEPS = GEOMETRY_DEPS + REMOTE_FN_UNARY_DEPS + SERVER_DEPS
GEOMETRY_SERVER_FEATURES = GEOMETRY_FEATURES + REMOTE_FN_UNARY_FEATURES + SERVER_FEATURES + ["geometry-server"]
REMOTE_FN_STREAMING_DEPS = REMOTE_FN_DEPS + [
    "@crates//:inventory",
    "@crates//:tracing-futures",
]
REMOTE_FN_STREAMING_FEATURES = REMOTE_FN_FEATURES + ["remote-fn-streaming"]
LOGS_PANEL_SERVER_DEPS = LOGS_PANEL_DEPS + REMOTE_FN_STREAMING_DEPS + SERVER_DEPS + ["@crates//:tracing-subscriber"]
LOGS_PANEL_SERVER_FEATURES = LOGS_PANEL_FEATURES + REMOTE_FN_STREAMING_FEATURES + SERVER_FEATURES + ["logs-panel-server"]
MAX_LEVEL_DEBUG_DEPS = []
MAX_LEVEL_DEBUG_FEATURES = ["max-level-debug"]
METRICS_SERVER_DEPS = METRICS_DEPS + REMOTE_FN_STREAMING_DEPS + SERVER_DEPS
METRICS_SERVER_FEATURES = METRICS_FEATURES + REMOTE_FN_STREAMING_FEATURES + SERVER_FEATURES + ["metrics-server"]
NO_WASM_BUILD_DEPS = []
NO_WASM_BUILD_FEATURES = ["no_wasm_build"]
PORT_FORWARD_SERVER_DEPS = PORT_FORWARD_DEPS + REMOTE_FN_UNARY_DEPS + SERVER_DEPS + [
    "@crates//:netstat2",
    "@crates//:sysinfo",
]
PORT_FORWARD_SERVER_FEATURES = PORT_FORWARD_FEATURES + REMOTE_FN_UNARY_FEATURES + SERVER_FEATURES + ["port-forward-server"]
RDP_SERVER_DEPS = RDP_DEPS + REMOTE_FN_STREAMING_DEPS + REMOTE_FN_UNARY_DEPS + SERVER_DEPS + [
    "@crates//:aes-gcm",
    "@crates//:getrandom",
    "@crates//:rustls-native-certs",
    "@crates//:tokio-rustls",
]
RDP_SERVER_FEATURES = RDP_FEATURES + REMOTE_FN_STREAMING_FEATURES + REMOTE_FN_UNARY_FEATURES + SERVER_FEATURES + ["rdp-server"]
TERMINAL_SERVER_DEPS = REMOTE_FN_STREAMING_DEPS + REMOTE_FN_UNARY_DEPS + SERVER_DEPS + TERMINAL_DEPS + TILES_STATE_SERVER_DEPS + [
    "//pty",
    "@crates//:dashmap",
    "@crates//:pin-project",
    "@crates//:tracing-futures",
]
TERMINAL_SERVER_FEATURES = REMOTE_FN_STREAMING_FEATURES + REMOTE_FN_UNARY_FEATURES + SERVER_FEATURES + TERMINAL_FEATURES + TILES_STATE_SERVER_FEATURES + ["terminal-server"]
TEXT_EDITOR_SERVER_DEPS = REMOTE_FN_STREAMING_DEPS + REMOTE_FN_UNARY_DEPS + SERVER_DEPS + TEXT_EDITOR_DEPS + TILES_STATE_SERVER_DEPS + [
    "@crates//:jiff",
    "@crates//:libc",
    "@crates//:lru",
    "@crates//:notify",
    "@crates//:quick_cache",
    "@crates//:regex",
    "@crates//:tantivy",
    "@crates//:tokio-stream",
]
TEXT_EDITOR_SERVER_FEATURES = REMOTE_FN_STREAMING_FEATURES + REMOTE_FN_UNARY_FEATURES + SERVER_FEATURES + TEXT_EDITOR_FEATURES + TILES_STATE_SERVER_FEATURES + ["text-editor-server"]
SERVER_ALL_DEPS = CONVERTER_SERVER_DEPS + GEOMETRY_SERVER_DEPS + LOGS_PANEL_SERVER_DEPS + METRICS_SERVER_DEPS + PORT_FORWARD_SERVER_DEPS + RDP_SERVER_DEPS + TERMINAL_SERVER_DEPS + TEXT_EDITOR_SERVER_DEPS
SERVER_ALL_FEATURES = CONVERTER_SERVER_FEATURES + GEOMETRY_SERVER_FEATURES + LOGS_PANEL_SERVER_FEATURES + METRICS_SERVER_FEATURES + PORT_FORWARD_SERVER_FEATURES + RDP_SERVER_FEATURES + TERMINAL_SERVER_FEATURES + TEXT_EDITOR_SERVER_FEATURES + ["server-all"]
PROD_DEPS = MAX_LEVEL_INFO_DEPS + SERVER_ALL_DEPS
PROD_FEATURES = MAX_LEVEL_INFO_FEATURES + SERVER_ALL_FEATURES + ["prod"]
RUSTDOC_DEPS = []
RUSTDOC_FEATURES = ["rustdoc"]
_EXCLUSION_MAP = [
    {"feature": "bazel", "delta": []},
    {"feature": "client-all", "delta": []},
    {"feature": "client-prod", "delta": []},
    {"feature": "concise-traces", "delta": []},
    {"feature": "converter-client", "delta": []},
    {"feature": "debug", "delta": []},
    {"feature": "diagnostics", "delta": []},
    {"feature": "logs-panel-server", "delta": []},
    {"feature": "max-level-debug", "delta": []},
    {"feature": "max-level-info", "delta": []},
    {"feature": "no_wasm_build", "delta": []},
    {"feature": "port-forward-client", "delta": []},
    {"feature": "prod", "delta": []},
    {"feature": "remotes-ui", "delta": []},
    {"feature": "rustdoc", "delta": []},
    {"feature": "server-all", "delta": []},
    {"feature": "tiles-state", "delta": []},
    {"feature": "tiles-state-client", "delta": []},
    {"feature": "tiles-state-server", "delta": []},
    {"feature": "geometry-server", "delta": [271]},
    {"feature": "metrics", "delta": [-269, 313]},
    {"feature": "metrics-client", "delta": [-311, 321]},
    {"feature": "metrics-server", "delta": [-319, 319]},
    {"feature": "converter-server", "delta": [-317, 186, 13]},
    {"feature": "converter", "delta": [178, 2, 185, 213]},
    {"feature": "logs-panel-client", "delta": [-212, 15, -180, 2, 293, 297]},
    {"feature": "logs-panel", "delta": [295, 299, 302, 5]},
    {"feature": "rdp", "delta": [-310, 5, -298, 4, 358, 17]},
    {"feature": "rdp-client", "delta": [-382, 3, -357]},
    {"feature": "rdp-server", "delta": [-390, 4, -376, 9, 380, 2]},
    {"feature": "remote-fn-streaming", "delta": [-382, 2, 90, 9]},
    {"feature": "remote-fn", "delta": [89, 108, 7, 665]},
    {"feature": "remote-fn-unary", "delta": [-663, -119, -106, 10]},
    {"feature": "port-forward-server", "delta": [-118, 6, 74, 7, 325]},
    {"feature": "geometry", "delta": [-323, -86, 7, 242, 10, 264, 13]},
    {"feature": "geometry-client", "delta": [-269, -241]},
    {"feature": "port-forward", "delta": [-288, 9, -268, 3, -260, 9, 322, 4, 332, 4]},
    {"feature": "terminal", "delta": [-338, 4, -328, 4, 394, 4, 404, 22, 603, 667]},
    {"feature": "terminal-client", "delta": [-665, -601, -436, 2, -426, 12, -393]},
    {"feature": "text-editor", "delta": [-446, 5, -432, 3, -400, 3, 450, 21, 494, 16, 530, 37]},
    {"feature": "terminal-server", "delta": [-602, 37, -524, 16, -490, 21, 340, 2, 346, 6, 404, 12, 437]},
    {"feature": "server", "delta": [-435, -426, 12, -356, 6, -342, 2, 16, 3, 34, 63, 162, 8, 315, 663]},
    {"feature": "text-editor-client", "delta": [-661, -313, -176, 8, -158, 63, -20, 3, 236, 3, 469, 483, 489, 533, 548, 3, 558, 5, 576, 14]},
    {"feature": "client", "delta": [-602, 14, -566, 5, -552, 3, -531, -487, -481, -467, 3, 6, 2, 214, 4, 224, 6, 632, 2, 639, 646, 2, 661, 667]},
    {"feature": "text-editor-server", "delta": [-665, -659, -648, 2, -637, -634, 2, -240, 9, -220, 4, -8, 2, -1, 52, 11, 128, 3, 459, 467, 470, 3, 478, 2, 487, 536, 6]},
]

def compute_srcs(features):
    return base_compute_srcs(features, _ALL_FEATURES, _EXCLUSION_MAP)
