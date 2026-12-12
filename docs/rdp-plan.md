# RDP tile plan

Status: initial investigation complete; scaffold awaits approval. IronRDP compatibility remains unresolved.

## Access and manual validation

- Default settings: TLS negotiation and RDP activation succeeded, then graphics decoding failed.
- `compression:i:0`: state remained `Connected`; received the XRDP login screen, visibly corrupted.
- Adding `session bpp:i:32` produced the same image.
- **Not yet validated:** clean rendering, authenticated desktop, keyboard/mouse interaction.
- Similar upstream report: [IronRDP #1693](https://github.com/Devolutions/IronRDP/issues/1693).
- Gate before relying on IronRDP interoperability: reproduce with a pinned newer build; resolve graphics failure; obtain a secure credential source; validate desktop and input once.
- Do not change XRDP configuration or an existing desktop session during investigation without agreement.

## 1. Scaffold `rdp` — first implementation after approval

Follow [metrics PR #653](https://github.com/Terrazzo-Web/Terrazzo/pull/653/changes).

- Add `terminal/src/rdp/{mod.rs,ui.rs,rdp.scss}` and shared configuration/state types.
- Add a monitor icon, asset installation, menu entry, tile rendering, and `App::Rdp`.
- Add stable serialization and default-app handling, including RDP-only builds.
- Add `rdp`, `rdp-client`, `rdp-server` Cargo features and corresponding Bazel wiring.
- Update `terminal/build.rs` and `terminal/build/client.rs`: disable server feature during nested WASM build; propagate `rdp-client`.
- Keep RDP out of `server-all`, `client-all`, `prod`, and `client-prod` initially. Enable explicitly.
- Header: existing tile menu, selected Terrazzo remote, host, port, username, masked password, Connect/Disconnect, status.
- Persist configuration in tile `AppConfig` through the existing layout mutation/persistence path.
- Defaults: host `localhost`, port `3389`, empty username/password.
- Store only encrypted password in `tiles.json`. Keep plaintext out of layout responses and diagnostic output.
- Add server-side secret setter with keep/replace/clear semantics; return only `password_saved` to UI.
- Use authenticated, versioned encryption tied to `PrivateRootCa` key material; decide the envelope after inspecting the actual key algorithm. Do not assume RSA.
- The layout-owning server owns encryption/decryption. Forward credentials only to the selected authenticated execution node when needed. Key replacement must fail explicitly for old ciphertext.
- Scaffold body shows connection placeholder; no IronRDP connection yet.

```text
┌───────────────────────────────────────────────────────────────┐
│ ☰  RDP   Remote [terrazzo-vm ▾]                  Disconnected │
│ Host [localhost       ] Port [3389 ]                          │
│ User [                ] Password [••••••••] [Connect]         │
├───────────────────────────────────────────────────────────────┤
│                                                               │
│                 Remote desktop canvas                         │
│                                                               │
└───────────────────────────────────────────────────────────────┘
```

Header wraps on narrow tiles. A saved password uses a saved indicator; it is not fetched back into the field.

## 2. Integrate IronRDP and the transport

Findings:

- IronRDP's protocol core is sans-I/O. The application supplies transport, rendering, and event handling ([architecture](https://github.com/Devolutions/IronRDP/blob/master/ARCHITECTURE.md)).
- Upstream web client uses `HtmlCanvasElement`, a session builder, and WebSocket/RDCleanPath transport. Its session implementation is not a ready-made public Rust `<div>` widget ([source](https://github.com/Devolutions/IronRDP/blob/master/crates/ironrdp-web/src/session.rs)).
- Compile connector/session/graphics/input crates into `terrazzo-terminal` WASM. Use upstream web implementation as a reference; avoid requiring a second WASM module.
- Existing `remote_fn` provides unary requests and server-to-client streams of serialized values. It is not directly an `AsyncRead + AsyncWrite` socket.
- Browser WASM cannot open TCP or directly upgrade a browser socket to RDP TLS.

Proposed flow:

```mermaid
flowchart LR
  UI[Tile header and canvas] <--> WASM[IronRDP connector and session\nterrazzo-terminal WASM]
  WASM <--> IO[Browser async byte-stream adapter]
  IO <-->|server_fn: open / write / read / close| S[Terrazzo server\nauthorized session handle]
  S <-->|remote_fn: unary writes + streaming reads| N[Selected remote node\nTCP and TLS adapter]
  N <-->|RDP over TLS| R[XRDP host:port]
```

- `localhost` means the selected execution node, not the browser or necessarily the layout server.
- Prototype open/write/read/close plus the RDP TLS-upgrade boundary first. Keep negotiation bytes ordered and preserve bytes read ahead during upgrade.
- Node opens TCP, performs TLS when requested, validates the peer, and supplies certificate/public-key metadata for browser CredSSP as needed. Do not silently disable verification.
- Wrap ordered chunks as browser `futures::io` traits; adapt to Tokio traits at the node. Choose exact traits against the pinned IronRDP version.
- Start with unary batched writes and one response stream. Bound queues/chunk sizes; propagate backpressure, EOF, errors, cancellation, and explicit close.
- Bind session handles to the authenticated caller, tile, and remote; enforce expiry and cleanup.
- If this pairing cannot meet transport needs, extend streaming infrastructure deliberately. Do not assume existing RPCs are bidirectional.
- Connect core, decode frames into canvas, translate pointer/keyboard events, and release pressed keys on focus loss.
- Add resize handling; negotiate display control where supported. Defer reconnect-based resize policy.
- Pin the validated IronRDP revision and record enabled codecs/features and WASM size.

## 3. Connection lifetime and later integrations

- Once connected, stay connected until explicit disconnect, tile removal, or connection failure.
- Process the connection identically when the tile is hidden. No visibility-based pause, disconnect, or idle timeout.
- Existing tabs retain content after first selection, so hiding a tile can preserve its session.
- Automatic reconnection remains deferred.
- Clipboard first: IronRDP CLIPRDR exists. Add browser clipboard permission/user-gesture handling.
- File drag/drop next: CLIPRDR file transfer and RDPDR provide building blocks. Add browser file adapters and verify XRDP channel support.
- Sound last: RDPSND exists. Add Web Audio playback and user-gesture activation; validate codecs/server support.
- These are feasible integration projects, not guarantees that every channel works on this XRDP instance ([upstream capabilities](https://github.com/Devolutions/IronRDP)).

## Testing and acceptance

- No XRDP dependency in CI.
- Focus automated tests on persisted configuration and password encryption: round trip, keep/replace/clear, wrong-key/tamper failure, and no plaintext in saved or returned layouts.
- Reuse existing streaming RPC tests and infrastructure. Add no separate transport or decoded-frame UI test suite.
- Build explicit client WASM and server RDP feature combinations; verify production builds still exclude RDP. Run relevant Cargo/Bazel checks from `terminal/AGENTS.md` and merge validation.
- One manual live acceptance against `terrazzo.pavy.one:13389`: clean desktop, login, keyboard/mouse, resize, remote routing, disconnect, and save/reload.
- During that check, switch to another tab and back; confirm the session stays connected and continues processing.
- Record client revision, settings, and result. After success, trust the pinned IronRDP dependency; no recurring live XRDP CI test. Revalidate manually for material IronRDP/transport upgrades.
- Current live result is partial and does **not** satisfy that acceptance gate.
