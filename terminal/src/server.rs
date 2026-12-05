#![cfg_attr(not(feature = "bazel"), allow(unused_crate_dependencies))]

use tracing::Level;

// Use mimalloc for native server allocations, including on macOS and Linux musl.
#[global_allocator]
static ALLOCATOR: mimalloc::MiMalloc = mimalloc::MiMalloc;

fn main() {
    #[cfg(target_arch = "wasm32")]
    compile_error!();

    terrazzo_terminal::run_server().unwrap_or_else(|error| {
        if tracing::enabled!(Level::ERROR) {
            tracing::error!("{error}")
        } else {
            eprintln!("{error}")
        }
    })
}
