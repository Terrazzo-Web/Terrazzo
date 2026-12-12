# Terrazzo

**Your terminals, files, and developer tools. One browser workspace.**

Terrazzo Terminal brings a code editor, interactive shells, data conversion tools,
and port forwarding together in a workspace you can arrange to fit the task.
Run it on your machine, open your browser, and keep the code you're changing
beside the commands and data you need to understand it.

[**Download Terrazzo Terminal →**](https://github.com/Terrazzo-Web/Terrazzo/releases)
· [Getting started](#get-started)
· [Documentation](terminal/README.md)
· [Rust UI framework](#build-with-terrazzo)

[![Build Status](https://github.com/Terrazzo-Web/Terrazzo/actions/workflows/ci.yml/badge.svg)](https://github.com/Terrazzo-Web/Terrazzo/actions/workflows/ci.yml)
[![Crates.io](https://img.shields.io/crates/v/terrazzo.svg)](https://crates.io/crates/terrazzo)

<table role="presentation">
  <tr>
    <td>
      <img src="docs/images/terrazzo-workspace.png" alt="Terrazzo workspace with a source editor and file tree above a terminal and JWT decoder, plus a floating metrics and logs panel">
    </td>
  </tr>
</table>

*Edit code, run commands, decode a JWT, and watch metrics and logs side by side.*

## What can you do with Terrazzo?

- **Work with real shells in your browser.** Run commands, follow build output,
  and keep multiple terminal tabs open. Start a shell from the editor in your
  project's folder so the next command is close at hand.
- **Explore and edit your projects.** Browse folders, search files, edit source
  code, inspect file diffs, and preview PDFs. File watching keeps the workspace
  aware of changes made by your other tools.
- **Make sense of the text you paste.** Inspect JWT headers and claims, decode
  Base64, format JSON and YAML, and interpret timestamps and X.509 certificates.
  The converter recognizes useful representations as you type.
- **Work across machines.** Connect Terrazzo instances through its remote
  gateway, then select a remote for your tools. Manage port-forward rules and
  see whether each connection is active, pending, offline, or failed.
- **Build your own layout.** Split the workspace into panes, group tools in
  tabs, and float panels where you need them. Keep an editor prominent, a shell
  underneath, and a converter or metrics panel within reach. Persisted layout
  and tool state help you return to your work.

## From a question to an answer, in one workspace

Debugging an API? Keep the source open, run a request in a terminal, and paste
its token into the converter to inspect the claims. Working on a remote
service? Edit its files, follow shell output, and manage its port forwards
without losing your place.

Terrazzo runs the tools on the machine hosting the server or the selected
remote; the browser is your workspace. The standalone executable includes the
web client, so you don't need a separate frontend installation.

## Get started

Download the latest release for Linux (x86-64 or ARM64) or macOS Apple Silicon,
verify its checksum, and run `--help`:

```sh
curl --proto '=https' --tlsv1.2 -fsSL https://raw.githubusercontent.com/Terrazzo-Web/Terrazzo/main/scripts/install.sh | sh
```

The archive is saved as `$HOME/.terrazzo/terrazzo-terminal-<platform>-<version>.tar.gz`
and extracted into `$HOME/.terrazzo`. Run `$HOME/.terrazzo/terrazzo-terminal` to start.

Or download manually:

1. Open the [GitHub releases](https://github.com/Terrazzo-Web/Terrazzo/releases)
   and download the archive for **Linux x86-64/ARM64** or **macOS Apple Silicon**,
   along with `SHA256SUMS` to verify your download.
2. Extract the archive and run the executable from its folder:

   ```sh
   ./terrazzo-terminal
   ```

3. Open the address printed by the server in your browser. Open a project,
   add a terminal, and arrange the tools around what you're working on.

For checksum commands, configuration, and build options, see the
[Terrazzo Terminal documentation](terminal/README.md).
Run `./terrazzo-terminal --help` to explore the command-line options.

Prefer to build from source? The [Cargo instructions](terminal/README.md#running-with-cargo)
cover the prerequisites and production build. [Bazel builds](terminal/README.md#building-with-bazel)
are available too.

## Build with Terrazzo

The workspace is built with **Terrazzo**, the Rust and WebAssembly UI framework
in this repository. Use it to build your own interactive web applications with
Rust templates, reactive signals, reusable widgets, and scoped SCSS styles.

- [Framework guide](framework/terrazzo/README.md): components, signals, events,
  styling, and examples.
- [Hello World demo](demo/README.md): a small application to start exploring.
- [HTML macros](framework/macro/README.md),
  [client runtime](framework/client/README.md), and
  [build tooling](framework/build/README.md): the pieces behind the framework.

Terrazzo is open source under the [MIT license](LICENSE).
