use std::env;

use scopeguard::defer;

const SERVER_FEATURE: &str = "CARGO_FEATURE_SERVER";
const CLIENT_FEATURE: &str = "CARGO_FEATURE_CLIENT";
const RUSTDOC_FEATURE: &str = "CARGO_FEATURE_RUSTDOC";
const DEBUG_FEATURE: &str = "CARGO_FEATURE_DEBUG";

fn main() {
    if env::var(RUSTDOC_FEATURE).is_ok() {
        return;
    }

    let Ok(server_feature) = env::var(SERVER_FEATURE) else {
        return;
    };
    unsafe { env::remove_var(SERVER_FEATURE) };
    defer!(unsafe { std::env::set_var(SERVER_FEATURE, server_feature) });

    if env::var(CLIENT_FEATURE).is_ok() {
        println!("cargo::warning=Can't enable both 'client' and 'server' features");
    }

    let debug = env::var(DEBUG_FEATURE).is_ok();
    if debug {
        // Release builds also generate common.scss. Keep the live debug asset
        // separate so a release build cannot replace its debug class names.
        let status = std::process::Command::new("terrazzo-css")
            .current_dir(env::var("CARGO_MANIFEST_DIR").unwrap())
            .args([
                "--debug",
                "--output-file",
                "target/css/common-debug.scss",
                ".",
            ])
            .status()
            .expect("generate shared debug styles");
        assert!(status.success());
    } else {
        terrazzo_build::build_css(false);
    }
}
