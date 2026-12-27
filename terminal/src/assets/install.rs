#![cfg(feature = "server")]

use terrazzo::declare_asset;
use terrazzo::declare_scss_asset;

pub fn install_assets() {
    terrazzo::install_assets();
    declare_asset!("/assets/index.html")
        .mime(terrazzo::mime::TEXT_HTML_UTF_8.as_ref())
        .install();
    declare_asset!("/assets/bootstrap.js").install();
    declare_asset!("/assets/jsdeps/dist/jsdeps.js").install();
    declare_asset!("/assets/images/favicon.ico").install();
    declare_scss_asset!("target/css/terrazzo-terminal.scss").install();
    install_icons();
    install_pdfjs();
    install_xterm();
    install_wasm();
}

fn install_icons() {
    #[cfg(not(feature = "client"))]
    fn install_icon(mut asset: terrazzo::static_assets::AssetBuilder) {
        let path = std::path::Path::new("icons").join(asset.asset_name);
        let path = path.as_os_str().to_str().unwrap();
        asset.asset_name = path.into();
        asset.install();
    }

    #[cfg(feature = "client")]
    fn install_icon(_: &'static str) {}

    install_icon(super::icons::close_tab());
    install_icon(super::icons::key_icon());
    install_icon(super::icons::menu());
    install_icon(super::icons::favorite_off());
    install_icon(super::icons::favorite_on());
    install_icon(super::icons::favorites());

    install_icon(super::icons::add_tab());

    #[cfg(feature = "terminal")]
    install_icon(super::icons::terminal());

    #[cfg(any(feature = "terminal", feature = "text-editor"))]
    {
        install_icon(super::icons::mic_fill());
        install_icon(super::icons::mic_mute_fill());
        install_icon(super::icons::paragraph());
        install_icon(super::icons::refresh());
        install_icon(super::icons::send_fill());
    }

    #[cfg(feature = "text-editor")]
    {
        install_icon(super::icons::chevron_double_right());
        install_icon(super::icons::collapse_vert());
        install_icon(super::icons::diff());
        install_icon(super::icons::download());
        install_icon(super::icons::filetype_rust());
        install_icon(super::icons::filetype_javascript());
        install_icon(super::icons::filetype_typescript());
        install_icon(super::icons::filetype_react());
        install_icon(super::icons::filetype_python());
        install_icon(super::icons::filetype_java());
        install_icon(super::icons::filetype_c());
        install_icon(super::icons::filetype_cpp());
        install_icon(super::icons::filetype_csharp());
        install_icon(super::icons::filetype_go());
        install_icon(super::icons::filetype_ruby());
        install_icon(super::icons::filetype_php());
        install_icon(super::icons::filetype_swift());
        install_icon(super::icons::filetype_kotlin());
        install_icon(super::icons::filetype_scala());
        install_icon(super::icons::filetype_lua());
        install_icon(super::icons::filetype_console());
        install_icon(super::icons::filetype_powershell());
        install_icon(super::icons::filetype_html());
        install_icon(super::icons::filetype_css());
        install_icon(super::icons::filetype_sass());
        install_icon(super::icons::filetype_less());
        install_icon(super::icons::filetype_json());
        install_icon(super::icons::filetype_yaml());
        install_icon(super::icons::filetype_toml());
        install_icon(super::icons::filetype_xml());
        install_icon(super::icons::filetype_markdown());
        install_icon(super::icons::filetype_pdf());
        install_icon(super::icons::filetype_word());
        install_icon(super::icons::filetype_table());
        install_icon(super::icons::filetype_powerpoint());
        install_icon(super::icons::filetype_image());
        install_icon(super::icons::filetype_audio());
        install_icon(super::icons::filetype_video());
        install_icon(super::icons::filetype_zip());
        install_icon(super::icons::filetype_font());
        install_icon(super::icons::filetype_database());
        install_icon(super::icons::filetype_docker());
        install_icon(super::icons::filetype_git());
        install_icon(super::icons::filetype_lock());
        install_icon(super::icons::filetype_settings());
        install_icon(super::icons::filetype_exe());
        install_icon(super::icons::filetype_document());
        install_icon(super::icons::filetype_folder_base());

        install_icon(super::icons::git());
        install_icon(super::icons::viewed());
        install_icon(super::icons::unviewed());
        install_icon(super::icons::hdd());
        install_icon(super::icons::loading());
        install_icon(super::icons::new_file());
        install_icon(super::icons::new_folder());
        install_icon(super::icons::previous_file());
        install_icon(super::icons::search());
        install_icon(super::icons::slash());
        install_icon(super::icons::text_editor());
    }

    #[cfg(feature = "converter")]
    {
        install_icon(super::icons::converter());
    }

    #[cfg(feature = "metrics")]
    {
        install_icon(super::icons::bar_chart());
    }

    #[cfg(feature = "rdp")]
    {
        install_icon(super::icons::rdp());
        install_icon(super::icons::rdp_save());
        install_icon(super::icons::rdp_connected());
        install_icon(super::icons::rdp_disconnected());
    }

    #[cfg(any(feature = "converter", feature = "text-editor"))]
    {
        install_icon(super::icons::copy());
        install_icon(super::icons::done());
    }

    #[cfg(feature = "port-forward")]
    {
        install_icon(super::icons::add_port_forward());
        install_icon(super::icons::hub());
        install_icon(super::icons::port_forward_loading());
        install_icon(super::icons::port_forward_pending());
        install_icon(super::icons::port_forward_synchronized());
    }

    #[cfg(any(
        feature = "port-forward",
        feature = "text-editor",
        feature = "geometry"
    ))]
    install_icon(super::icons::trash());

    #[cfg(feature = "logs-panel")]
    {
        install_icon(super::icons::chevron_bar_up());
        install_icon(super::icons::chevron_bar_down());
    }

    #[cfg(feature = "text-editor")]
    {
        install_icon(super::icons::chevron_bar_contract());
        install_icon(super::icons::chevron_bar_expand());
    }

    install_icon(super::icons::close_app());
    install_icon(super::icons::collection());
    install_icon(super::icons::drag_handle_corner());
    install_icon(super::icons::split_horz());
    install_icon(super::icons::split_vert());
    install_icon(super::icons::window_stack());

    #[cfg(feature = "geometry")]
    {
        install_icon(super::icons::geometry());
    }
}

fn install_xterm() {
    declare_asset!("/assets/jsdeps/node_modules/@xterm/xterm/css/xterm.css").install();
}

fn install_pdfjs() {
    #[cfg(feature = "text-editor")]
    {
        declare_asset!("/assets/pdfjs/pdf.min.mjs")
            .asset_name("pdfjs/pdf.min.mjs")
            .mime("text/javascript; charset=utf-8")
            .install();
        declare_asset!("/assets/pdfjs/pdf.worker.min.mjs")
            .asset_name("pdfjs/pdf.worker.min.mjs")
            .mime("text/javascript; charset=utf-8")
            .install();
        declare_asset!("/assets/pdfjs/pdfjs-loader.js")
            .asset_name("pdfjs/pdfjs-loader.js")
            .mime("text/javascript; charset=utf-8")
            .install();
    }
}

fn install_wasm() {
    declare_asset!("/target/assets/wasm/terrazzo_terminal.js")
        .asset_name("wasm/terrazzo_terminal.js")
        .install();
    declare_asset!("/target/assets/wasm/terrazzo_terminal_bg.wasm")
        .asset_name("wasm/terrazzo_terminal_bg.wasm")
        .install();
    #[cfg(all(
        not(feature = "client"),
        any(feature = "terminal", feature = "text-editor")
    ))]
    terrazzo::declare_assets_dir!(
        "wasm/snippets",
        "$CARGO_MANIFEST_DIR/target/assets/wasm/snippets"
    );
}
