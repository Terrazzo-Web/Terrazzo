# Terrazzo Terminal

Terrazzo Terminal is a browser-based developer workspace built in Rust and
WebAssembly with the [Terrazzo](https://docs.rs/terrazzo) UI framework. It pairs
a server process with a WASM client so a browser tab can host terminals, file
editing, conversion tools, and port-forward management.

## Features

- **Terminal**: PTY-backed terminal sessions streamed between the browser and
  server. Terminals support multiple tabs, tab titles, resize handling, input
  buffering, reconnect behavior, and close/list/write/resize operations.
- **Text editor**: remote-aware folder browser and file editor. It supports text
  editing, synchronized save state, file watching, search, side-view history,
  file diffs, PDF preview, folder browsing, creating entries, deleting entries,
  download actions, and drag-and-drop moves in the folder view.
- **Converter**: paste text and get useful derived representations. Recognizers
  include X509 PEM, JWT, Base64, JSON, YAML, escaped/unescaped text, TLS info,
  DNS output, and timestamps.
- **Port forwarding**: define port-forward rules for the selected remote and
  track whether each rule is pending, up, offline, or failed.
- **Tiles**: organize the workspace into split panes. The app menu can switch a
  tile between Terminal, Text editor, Converter, and Port forward, split the
  current tile horizontally or vertically, or close a tile.
- **Remotes and persisted state**: selected remotes, tile state, editor paths,
  converter input, and related UI state are kept through the app's state layer.

## Text editor terminal

The terminal button in the editor header opens a terminal in the current base
folder on the editor's remote. Closing its tab or exiting the shell turns the
button off. Turning the button off closes its terminals. Reopening the editor
restores existing terminals without changing their working directory.

Configure the directory command beside `terminal-shell` in the server config (currently TOML):

```toml
[server]
terminal-cd = "cd -- {path}"
```

This is the default when omitted. `{path}` is an absolute path already quoted for
a POSIX shell; do not add quotes around the placeholder. The command runs before
`terminal-shell` (or the default interactive shell), only when creating a new
editor terminal. A custom command must be compatible with the startup Bash shell.
Config changes affect new terminals. Changing the editor base folder leaves
existing shells in their current directory.

## Standalone Linux download

Download `terrazzo-terminal-x86_64-musl-0.2.25.tar.gz` and `SHA256SUMS`
from the [GitHub releases](https://github.com/Terrazzo-Web/Terrazzo/releases),
then run:

```sh
sha256sum --check SHA256SUMS
tar -xzf terrazzo-terminal-x86_64-musl-0.2.25.tar.gz
./terrazzo-terminal --help
./terrazzo-terminal
```

The executable includes the web client and statically links musl and OpenSSL.
It targets x86-64 Linux, including glibc and musl distributions; ARM and other
CPU architectures need separate builds. Normal runtime tools such as Bash and
the commands you run in terminals must still be installed. TLS connections use
the system's CA certificates.

The `Standalone Linux terminal` GitHub Actions workflow runs only on demand
using `workflow_dispatch`. The archive version comes from
`[workspace.package].version` in the root `Cargo.toml`; replace `0.2.25` above
with the downloaded release's version. Manually dispatch the workflow on a
`v*` tag (for example `gh workflow run terminal-release.yml --ref v0.2.25`) to
publish the archive and checksum to a GitHub release. Runs on a branch provide
downloadable build artifacts without publishing a release. Pull requests and
tag pushes do not trigger this workflow. Builds reject executables that require
a dynamic loader or shared libraries and smoke-test `--help` on Ubuntu and Alpine.

To reproduce the build on an x86-64 Linux Docker host:

```sh
docker build --file .github/docker/terminal-musl.Dockerfile \
  --target executable --output type=local,dest=dist .
./dist/terrazzo-terminal --help
```

## Running with Cargo

Prerequisites:

```sh
cargo install --locked wasm-pack
cargo install --locked terrazzo-css-cli
```

Build and run a production-style server:

```sh
cargo run --locked --bin terrazzo-terminal --release --features prod
```

Open the address printed by the process, for example:

```text
Listening on http://127.0.0.1:3001
```

Install the binary from crates.io:

```sh
cargo install --locked terrazzo-terminal --features prod
terrazzo-terminal
```

Useful Cargo validation commands, matching the merge-validation workflow:

```sh
cargo build --bins --features=server,server-all,max_level_debug,debug,diagnostics
cargo build --bins --features=server,server-all,max_level_info --release
RUSTFLAGS="-A unused-crate-dependencies" cargo test --workspace --all-features
```

## Building with Bazel

The Bazel build creates separate client WASM and server binary targets. The main
production and debug targets are generated by `terminal_rules` in
`terminal/BUILD.bazel`.

Common targets:

```sh
bazel build //terminal:server
bazel build //terminal:server-debug
bazel run //terminal:server-debug
```

Feature-specific server targets are also generated:

```sh
bazel build //terminal:terminal-server-debug
bazel build //terminal:text-editor-server-debug
bazel build //terminal:converter-server-debug
```

Run the normal Bazel validation set:

```sh
bazel build //...
bazel test --test_output=errors --verbose_failures //...
bazel test --test_output=errors --verbose_failures -c opt \
  --flaky_test_attempts=3 $(bazel query 'attr("tags", "opt_mode", //...)')
bazel run //bazel:buildifier_check
```

The merge-validation workflow also refreshes checked-in generated files with:

```sh
bazel query 'attr("tags", "auto-generated", //...)' | xargs -r -n1 bazel run
```

## Integration tests

Playwright tests live in `terminal/tests/` and cover the converter, terminal,
password update flow, and text editor. Bazel wraps these tests with
`playwright_matrix_test`, running debug and release/optimized variants:

```sh
bazel test --test_output=errors --verbose_failures //terminal:terminal-integration-test-debug
bazel test --test_output=errors --verbose_failures //terminal:text-editor-integration-test-debug
bazel test --test_output=errors --verbose_failures -c opt //terminal:text-editor-integration-test-release
```

Cargo-side demo integration validation is also part of merge validation:

```sh
./demo/scripts/integration-test.sh target/debug/demo-server
./demo/scripts/integration-test.sh target/release/demo-server
```

## Editing CSS

Terminal styles are authored as SCSS files under `terminal/src/`. Do not edit
`terminal/target/css/terrazzo-terminal.scss` or the CSS served at
`/static/terrazzo-terminal.css` directly: they are generated files.

### Match rendered classes to SCSS classes

`terrazzo-css` scopes SCSS class names by appending a generated hash. For
example, this rendered class:

```text
tile-tab-title-yzRarmGI
```

comes from:

```scss
.tile-tab-title {
    // ...
}
```

Use the browser inspector to find the class on the rendered element, then match
the unhashed name with an SCSS selector under `terminal/src/`. The generated
selector can also be found in `terminal/target/css/terrazzo-terminal.scss` or
the served `/static/terrazzo-terminal.css` when the mapping is ambiguous. Use
the element type, parent classes, and nearby selectors to disambiguate repeated
short names such as `.title` or `.item`.

### Edit and regenerate the stylesheet

Edit the source `.scss` file, then run the CSS CLI from the repository root:

```sh
terrazzo-css --debug terminal
```

The command reads the `[package.metadata.css]` configuration in
`terminal/Cargo.toml` and regenerates:

```text
terminal/target/css/terrazzo-terminal.scss
```

The running development server exposes the compiled result at:

```text
http://localhost:3100/static/terrazzo-terminal.css
```

Reload the page after regenerating the stylesheet. Run `terrazzo-css --help`
for the complete CLI usage, including `--output-file`.

### Prefer CSS custom properties

Use the existing CSS custom properties when changing theme-related values. Set
the property at the narrowest shared ancestor that needs the override and keep
the actual declaration expressed through `var(...)`:

```scss
li.tile-tab-title {
    --background-color: gray;
    background-color: var(--background-color);

    &.selected {
        background-color: var(--selected-background-color);
    }
}
```

Custom properties inherit, so a local override changes descendants without
duplicating every declaration. Do not replace a selected, hover, or component
state variable unless that state is also intended to use the new value.

### Common CSS custom properties

These properties form the shared theme and layout vocabulary in
`terminal/src/_common.scss`:

| Property | Default | Purpose |
| --- | --- | --- |
| `--font-family` | `courier-new, courier, monospace` | Application font stack |
| `--font-size` | `15px` | Base application font size |
| `--font-kerning` | `none` | Base font kerning |
| `--color` | `green` | Primary foreground and border color |
| `--link-color` | `green` | Links, hover fills, and interactive accents |
| `--background-color` | `black` | Base surface background |
| `--padding` | `5px` | Shared spacing unit |
| `--header-height` | `30px` | Height established by the `trz-header` mixin |

The following properties are also already declared by terminal components:

| Property | Current value or definition | Scope and purpose |
| --- | --- | --- |
| `--link-underline-thickness` | `4px` | Tile, terminal, and converter tab spacing |
| `--half-padding` | `calc(var(--padding) / 2)` | Port-forward component spacing |
| `--width` | `5px` | Resize bars and the logs-panel resize handle |
| `--height` | `5px` | Horizontal resize bar |
| `--size` | `20px` or `24px` | Port-forward controls and status indicators |
| `--scale-round-x` | `1px` | PDF text-layer horizontal scale rounding |
| `--scale-round-y` | `1px` | PDF text-layer vertical scale rounding |
| `--min-font-size` | `1` | PDF text-layer minimum font scaling |
| `--min-font-size-inv` | `calc(1 / var(--min-font-size))` | Inverse PDF minimum font scale |
| `--text-scale-factor` | `calc(var(--total-scale-factor) * var(--min-font-size))` | PDF text-layer scale |

Some SCSS rules consume custom properties supplied by a state, parent, or
third-party renderer rather than defining a terminal-wide default:

| Property | Used for |
| --- | --- |
| `--selected-color` | Selected and hovered tab foreground |
| `--selected-background-color` | Selected and hovered tab background |
| `--total-scale-factor` | PDF text rendering |
| `--scale-x` | PDF text horizontal scaling |
| `--rotate` | PDF text rotation |
| `--font-height` | PDF text line height |

When adding a reusable visual value, prefer extending this custom-property
vocabulary over repeating literal colors, sizes, or spacing throughout the
SCSS.

## Source map

- `src/terminal/`: terminal UI, xterm.js attachment, terminal tabs, and terminal
  client API wiring.
- `src/text_editor/`: editor manager, folder browser, CodeMirror integration,
  PDF viewer, drag/drop behavior, file I/O, search, notifications, and side
  views.
- `src/converter/`: converter UI, API, service recognizers, and conversion tabs.
- `src/portforward/`: port-forward UI, manager, persisted state, schema, and
  engine.
- `src/frontend/`: menu, remotes UI, resize bars, login, and shared frontend
  controls.
- `src/tiles/`: tile model, tile state, splitting, app selection, and layout.
- `assets/`: HTML bootstrap, JavaScript assets, icons, PDF.js files, and static
  browser assets.
- `tests/`: Playwright integration tests and test configs.

## Automatic upgrades with the nanny

On x86-64 Linux, run the terminal under its foreground supervisor:

```sh
./terrazzo-terminal --action nanny --config-file /path/to/config.toml
```

The nanny starts a separate terminal process with the same arguments (changing
`--action nanny` to `--action run`), environment and working directory. It restarts the child after an
exit or kill, with a one-second delay, and checks GitHub releases at startup and
every five minutes. SIGINT or SIGTERM stops both the nanny and its child.
Use your service manager to background the nanny.

Only newer stable `v<version>` releases containing the matching
`terrazzo-terminal-x86_64-musl-<version>.tar.gz` and `SHA256SUMS` assets qualify.
Branch workflow artifacts, drafts, prereleases and releases for other platforms
are ignored. Download and checksum failures leave the running child alone.
After verifying SHA-256, the nanny stages the executable in a private directory
beside the installed binary, stops and reaps the old child, atomically replaces
the installed executable, and launches the replacement. If launching fails, it restores and restarts the
previous binary. Upgrades survive nanny restarts. The binary's directory must be
writable. The nanny itself continues running until you stop it; subsequent
terminal children use the new binary.
Active terminal sessions are interrupted by an upgrade.

The supervisor tests use a localhost HTTP release server and shell scripts as
terminal binaries, without accessing GitHub or starting the terminal UI:

```sh
bazel test //terminal:nanny-test --test_output=errors
```
