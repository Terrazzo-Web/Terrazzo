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

## Saved RDP passwords

RDP passwords are saved in the tile layout as `OBFUSCATED:<base64>` and returned
in that form to the settings UI. Encryption uses AES-256-GCM with a random nonce
and `SHA256` of the decoded server login hash as the key. Obfuscation happens on
save; existing plaintext values are left unchanged until saved. Values beginning
with `OBFUSCATED:` are preserved on save, so that prefix cannot be used for a
literal password.

The authenticated connection API resolves saved passwords only for the browser's
RDP connector; plaintext is not put back into tile state. Invalid saved values,
a changed login hash, or a missing server password resolve to empty without a
password error message. Without a configured server password, newly saved RDP
passwords also become empty. Anyone with both the server login hash and tile
layout can recover the saved passwords.

## Text editor terminal

The terminal button in the editor header opens a terminal in the current base
folder on the editor's remote. Closing its tab or exiting the shell turns the
button off. Turning the button off closes its terminals. Reopening the editor
restores existing terminals without changing their working directory.

Configure the directory command beside `shell` in the server terminal config:

```toml
[server.terminal]
cd_command = "cd -- {path}"
```

This is the default when omitted. `{path}` is an absolute path already quoted for
a POSIX shell; do not add quotes around the placeholder. The command runs before
`server.terminal.shell` (or the default interactive shell), only when creating a new
editor terminal. A custom command must be compatible with the startup Bash shell.
Config changes affect new terminals. Changing the editor base folder leaves
existing shells in their current directory.

Folder listings and Git change lists return at most `server.editor.max_entries` entries per
request, defaulting to 2,000. Set it in the serving remote's `[server.editor]` section;
config reloads apply to subsequent requests. A value of zero returns empty lists.

```toml
[server.editor]
max_entries = 2000
```

Config files use JSON for `.json`, YAML for `.yaml` or `.yml`, and TOML for
`.toml`. Extension matching ignores case; filenames with other extensions or no
extension use TOML. Reading and saving use the same format.

## Configuration layout

Configuration is grouped by purpose. Omitted values retain their defaults.
Config files must use the nested layout shown below.
JSON and YAML include unset fields as `null`; TOML omits them because it has no
null value. `--set-current-endpoint` is a CLI option and is never saved.

```yaml
server:
  host: localhost
  ports: [3100]
  pidfile: ~/.terrazzo/terminal-3100.pid
  nanny:
    interval: 1h
    restart_delay: 5s
  terminal:
    shell: null
    cd_command: null
    state_directory: null
    disconnect_timeout: 1m
  auth:
    password: null
    mtls: {}
    tokens:
      lifetime: 5m
      refresh_threshold: 4m 50s
  tls:
    private_root_ca: ~/.terrazzo/root_ca
    renewal_threshold: 30days
    letsencrypt: null
  editor:
    trash: ~/.terrazzo/trash
    git_trash: null
    max_entries: 2000
    search:
      cache_directory: .tantivy-cache
      refresh_interval: 1h
      stale_after: 5m
  tiles:
    file: tiles.json
  reload:
    watch: true
    poll_strategy: null
  p2p_registration: null
mesh: null
```

When enabled, `mesh` groups connection settings under `gateway` (`url`,
`sni_override`, `root_ca`) and certificate settings under `identity`
(`certificate`, `renewal_threshold`). `client_name`, `retry_strategy`, and
`web_rtc` remain directly under `mesh`. The token `refresh_threshold` is the
remaining lifetime at which refresh is allowed.

## Client certificate authentication

Configure each protected hostname with a list of accepted client certificates:

```toml
[server.auth.mtls]
"mtls.terrazzo.pavy.one" = [
  { cn = "FIRST_CLIENT", sha256 = "8f3a7c92d4e6b105f8a2c9d37e4b601a5c8f2d93b7e164a0c6d9f3b825e71a4c", source_ips = ["192.0.2.0/24", "2001:db8::1"] },
  { cn = "SECOND_CLIENT", sha256 = "aaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaa" },
]
"other.example" = []
```

An omitted or empty `server.auth.mtls` map disables mTLS. An empty list rejects every
client on that hostname. Both the CN and SHA-256 must match the same entry.
Each entry can include `source_ips`, a list of individual IPv4/IPv6 addresses or
CIDR ranges. An omitted or empty list accepts all source IPs. A nonempty list
requires the TCP peer address to match at least one address or range in the same
entry as the CN and SHA-256. Invalid addresses or ranges reject the configuration.
Forwarded headers do not affect this check; behind a proxy, the peer is the proxy's
address. Source restrictions apply during the TLS handshake, and changes apply live.

The SHA-256 is computed over the entire DER-encoded client certificate; hexadecimal
digits may be uppercase or lowercase and optionally colon-separated. The subject
CN must match exactly. The client must prove possession of the certificate's
private key. This pinning policy does not validate certificate expiry or a CA chain.

Changes apply live when configuration watching is enabled. Existing connections
using an outdated allowlist must reconnect. Plaintext requests and requests using
another TLS hostname cannot access a protected hostname.

## Standalone Linux and macOS downloads

Download the latest release, verify its checksum, extract it into `$HOME/.terrazzo`,
and display `--help`:

```sh
curl --proto '=https' --tlsv1.2 -fsSL https://raw.githubusercontent.com/Terrazzo-Web/Terrazzo/main/scripts/install.sh | sh
```

The versioned `.tar.gz` archive is kept in `$HOME/.terrazzo` alongside the executable.
Requires `curl`, `tar` with gzip support, and `sha256sum` (Linux) or `shasum` (macOS).
Run `$HOME/.terrazzo/terrazzo-terminal` to start, or download manually:

Download `terrazzo-terminal-x86_64-musl-0.2.25.tar.gz` and `SHA256SUMS`
from the [GitHub releases](https://github.com/Terrazzo-Web/Terrazzo/releases),
then run:

```sh
sha256sum --check SHA256SUMS
tar -xzf terrazzo-terminal-x86_64-musl-0.2.25.tar.gz
./terrazzo-terminal --help
./terrazzo-terminal
```

Available archives (replace `0.2.25` with the release version):

| Platform | Archive |
| --- | --- |
| Linux x86-64 (glibc or musl) | `terrazzo-terminal-x86_64-musl-0.2.25.tar.gz` |
| Linux ARM64 (glibc or musl) | `terrazzo-terminal-aarch64-musl-0.2.25.tar.gz` |
| macOS Apple Silicon | `terrazzo-terminal-aarch64-macos-0.2.25.tar.gz` |

On macOS, download the matching archive and use `shasum -a 256` to compare its
checksum with its entry in `SHA256SUMS`, then extract and run it as above.
The macOS executable is built on macOS 26, statically links OpenSSL, and uses
only system dynamic libraries. It is ad-hoc signed, without notarization.

All executables include the web client. The Linux executable statically links
musl and OpenSSL. Normal runtime tools such
as Bash and the commands you run in terminals must still be installed. TLS
connections use the system's CA certificates.

The `Standalone terminal` GitHub Actions workflow runs only on demand
using `workflow_dispatch`. The archive version comes from
`[workspace.package].version` in the root `Cargo.toml`; replace `0.2.25` above
with the downloaded release's version. Manually dispatch the workflow on the
branch to release (for example `gh workflow run terminal-release.yml --ref main`).
It checks that the version has no existing GitHub release, builds both platforms,
then creates the matching `v<version>` tag at the workflow's commit and publishes
both archives and a combined `SHA256SUMS`. An existing release fails the workflow
before building. An existing tag is accepted only if it points to the same commit.
Release runs are serialized to prevent concurrent publishing. Pull requests and
tag pushes do not trigger this workflow. Linux builds
reject executables that require a dynamic loader or shared libraries and
smoke-test `--help` on Ubuntu and Alpine. The macOS build verifies the
architecture, signature, and system-only dynamic dependencies, then smoke-tests
`--help` on its native runner.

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
bazel test --test_output=errors --verbose_failures //terminal:text-editor-basic-integration-test-debug
bazel test --test_output=errors --verbose_failures -c opt //terminal:text-editor-basic-integration-test-release
```

Small suites using the same feature-specific server share targets:

- `//terminal:tile-layout-integration-test-{debug,release}` runs floating,
  moving, and nesting tile specs.
- `//terminal:converter-ui-integration-test-{debug,release}` runs converter
  and favorites specs.

Each group starts the gateway/client pair and Playwright once. The specs remain
separate files, and their shared layout helper restores one tile before each test.
Password-changing and P2P suites remain isolated. Longer editor suites retain
separate targets so they can run in parallel and be cached independently.

Use Playwright's `--grep` to run a case within a group:

```sh
bazel test //terminal:tile-layout-integration-test-debug \
  --test_arg=--grep --test_arg='moves an existing tile'
```

All callers pass a list through `tests`, for example
`tests = ["tests/first.spec.mjs", "tests/second.spec.mjs"]`. A single-spec target
uses the same argument with one list entry.

Cargo-side demo integration validation is also part of merge validation:

```sh
./demo/scripts/integration-test.sh target/debug/demo-server
./demo/scripts/integration-test.sh target/release/demo-server
```

## Embedded assets

Existing `declare_asset!`, `declare_scss_asset!`, and `declare_assets_dir!` declarations
compress each file with Zstandard 22 during compilation. Release responses
always use `Content-Encoding: zstd`, regardless of the request's `Accept-Encoding`.
Debug builds read files from disk without compression or cache headers.

Release responses use `Cache-Control: no-cache` and a content-based ETag.
A matching `If-None-Match` returns 304; otherwise the complete Zstandard asset
is returned. Browsers fetch changed content after a server upgrade. Old responses cached under the previous year-long `immutable`
policy may require a one-time hard reload.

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

On x86-64 Linux (glibc or musl) or Apple Silicon macOS:

```sh
./terrazzo-terminal --action nanny --config-file /path/to/config.toml
```

The nanny restarts the terminal when it exits and installs newer stable GitHub
releases for its OS and architecture, keeping the same configuration.
The nanny accepts `.tar.gz` and `.tar.xz` archives, preferring xz when both are
available. Releases currently use gzip so older nannies can continue updating.
Upgrades interrupt active sessions
and require a writable binary directory. SIGINT or SIGTERM stops both processes.

Configure timings in the `[server.nanny]` section (defaults shown):

```toml
[server.nanny]
interval = "1h"
restart_delay = "5s"
```

Override these with `--nanny-check-interval 10m` or `--nanny-restart-delay 500ms`.
The check interval must be positive. Restart the nanny to apply config changes.

Run the mocked upgrade tests with:

```sh
bazel test //terminal:nanny-test --test_output=errors
```
