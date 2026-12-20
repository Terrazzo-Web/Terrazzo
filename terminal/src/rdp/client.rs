use std::cell::Cell;
use std::cell::RefCell;
use std::rc::Rc;

use futures::channel::mpsc;
use futures::future::AbortHandle;
use futures::future::Abortable;
// Unify the browser entropy feature missing from picky/rsa's getrandom 0.4 dependency.
use getrandom as _;
use terrazzo::envelope;
use terrazzo::prelude::*;
use wasm_bindgen_futures::spawn_local;
use web_sys::HtmlCanvasElement;

use super::RdpConfig;
use super::RdpConfigPtr;
use crate::frontend::remotes::Remote;
use crate::tiles::id::TileId;

mod animation_frame;
mod clipboard;
mod draw;
mod input_events;
mod run;
mod scancode;
mod transport;

/// Connection state presented by the header and central connect action.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum RdpConnectionStatus {
    /// No connection is active.
    Disconnected,
    /// TCP, TLS or RDP activation is in progress.
    Connecting,
    /// The remote desktop is ready for input and graphics.
    Connected,
    /// The server certificate needs explicit user verification.
    CertificateUntrusted,
    /// Connection, validation or certificate-persistence failure.
    Failed(XString),
}

impl From<RdpConnectionStatus> for XString {
    fn from(status: RdpConnectionStatus) -> Self {
        match status {
            RdpConnectionStatus::Disconnected => "Disconnected".into(),
            RdpConnectionStatus::Connecting => "Connecting…".into(),
            RdpConnectionStatus::Connected => "Connected".into(),
            RdpConnectionStatus::CertificateUntrusted => {
                "Verify the RDP server certificate before connecting.".into()
            }
            RdpConnectionStatus::Failed(error) => error,
        }
    }
}

/// Browser input and viewport changes queued for the active RDP session.
pub enum Input {
    /// A physical key press or release, with a Unicode fallback.
    Key {
        /// Browser KeyboardEvent.code identifying the physical key.
        code: String,
        /// Browser KeyboardEvent.key used when no scan code is mapped.
        key: String,
        /// True for key-down, false for key-up.
        pressed: bool,
    },
    /// Pointer movement or a mouse-button transition in desktop pixels.
    Mouse {
        /// Horizontal coordinate in the remote framebuffer.
        x: u16,
        /// Vertical coordinate in the remote framebuffer.
        y: u16,
        /// Optional browser button number and whether it is pressed.
        button: Option<(i16, bool)>,
    },
    /// Vertical wheel rotation at the given desktop coordinates.
    Wheel {
        /// Horizontal coordinate in the remote framebuffer.
        x: u16,
        /// Vertical coordinate in the remote framebuffer.
        y: u16,
        /// Signed RDP wheel rotation units (120 per notch).
        delta: i16,
    },
    /// Local text to advertise through CLIPRDR before issuing the remote paste shortcut.
    Paste { text: String, shift: bool },
    /// A browser copy/cut/paste shortcut translated to the remote Control modifier.
    ClipboardShortcut { code: &'static str, shift: bool },
    /// Recheck the latest nonzero viewport dimensions.
    Resize,
    /// Release all tracked keys when the canvas loses focus.
    Release,
}

#[derive(Default)]
struct RdpClientState {
    abort: RefCell<Option<AbortHandle>>,
    input: RefCell<Option<mpsc::UnboundedSender<Input>>>,
    generation: Cell<usize>,
    pending: RefCell<Option<(Remote, RdpConfigPtr, HtmlCanvasElement)>>,
}

/// Shared state and controls for one tile's RDP connection.
#[envelope(ptr = Rc)]
pub struct RdpClient {
    state: RdpClientState,
    /// Whether RDP activation has completed and the desktop is interactive.
    pub connected: XSignal<bool>,
    /// Whether a connection attempt is in progress.
    pub busy: XSignal<bool>,
    /// Connection progress or the most recent failure, formatted by the UI.
    pub status: XSignal<RdpConnectionStatus>,
    /// SHA-256 fingerprint awaiting explicit certificate trust.
    pub certificate: XSignal<Option<String>>,
    /// Latest Unicode text offered by the remote clipboard.
    pub clipboard_text: XSignal<Option<String>>,
    /// Clipboard failures are recoverable and do not disconnect the desktop.
    pub clipboard_error: XSignal<Option<XString>>,
}

impl RdpClientPtr {
    /// Creates a disconnected client with no active transport.
    pub fn new() -> Self {
        RdpClient {
            state: RdpClientState::default(),
            connected: XSignal::new("rdp-connected", false),
            busy: XSignal::new("rdp-connecting", false),
            status: XSignal::new("rdp-status", RdpConnectionStatus::Disconnected),
            certificate: XSignal::new("rdp-certificate", None),
            clipboard_text: XSignal::new("rdp-clipboard-text", None),
            clipboard_error: XSignal::new("rdp-clipboard-error", None),
        }
        .into()
    }

    /// Persists the displayed certificate fingerprint for this tile, then retries the connection.
    pub fn trust(&self, tile: TileId) {
        let Some(pin) = self.certificate.get_value_untracked() else {
            return;
        };
        let Some((remote, config, canvas)) = self.state.pending.borrow().clone() else {
            return;
        };
        let config = RdpConfigPtr::from(RdpConfig {
            certificate_sha256: Some(pin),
            ..config.as_ref().clone()
        });
        let client = self.clone();
        spawn_local(async move {
            match crate::tiles::api::set_rdp_config(tile, remote.clone(), config.clone()).await {
                Ok(tree) => {
                    crate::tiles::ui::RootTree::update(Ok::<_, server_fn::ServerFnError>(tree));
                    client.start(remote, config, canvas);
                }
                Err(error) => client.status.set(RdpConnectionStatus::Failed(
                    format!("Cannot save certificate trust: {error}").into(),
                )),
            }
        });
    }

    /// Replaces any current session and connects through the selected Terrazzo node.
    pub fn start(&self, remote: Remote, config: RdpConfigPtr, canvas: HtmlCanvasElement) {
        self.stop();
        self.certificate.set(None);
        self.busy.set(true);
        self.status.set(RdpConnectionStatus::Connecting);
        *self.state.pending.borrow_mut() = Some((remote.clone(), config.clone(), canvas.clone()));
        let generation = self.state.generation.get();
        let (abort, registration) = AbortHandle::new_pair();
        *self.state.abort.borrow_mut() = Some(abort);
        let (tx, rx) = mpsc::unbounded();
        *self.state.input.borrow_mut() = Some(tx);
        let client = self.clone();
        spawn_local(async move {
            let result =
                Abortable::new(run::run(remote, config, canvas, rx, &client), registration).await;
            if client.state.generation.get() != generation {
                return;
            }
            client.connected.set(false);
            client.busy.set(false);
            client.state.input.borrow_mut().take();
            if let Ok(result) = result {
                match result {
                    Ok(()) => client.status.set(RdpConnectionStatus::Disconnected),
                    Err(error) => {
                        client
                            .status
                            .set(if client.certificate.get_value_untracked().is_some() {
                                RdpConnectionStatus::CertificateUntrusted
                            } else {
                                RdpConnectionStatus::Failed(error.into())
                            })
                    }
                }
            }
        });
    }

    /// Cancels the current attempt or session and closes its transport.
    pub fn stop(&self) {
        self.state.generation.set(self.state.generation.get() + 1);
        if let Some(abort) = self.state.abort.borrow_mut().take() {
            abort.abort();
        }
        self.state.input.borrow_mut().take();
        self.clipboard_text.set(None);
        self.clipboard_error.set(None);
        self.connected.set(false);
        self.busy.set(false);
        self.status.set(RdpConnectionStatus::Disconnected);
    }

    /// Queues browser input for the active session; ignores input while disconnected.
    pub fn input(&self, input: Input) {
        if let Some(sender) = self.state.input.borrow().as_ref() {
            let _ = sender.unbounded_send(input);
        }
    }

    /// Copies cached remote text, also usable from an explicit browser user gesture.
    pub fn copy_remote_text(&self) {
        let Some(text) = self.clipboard_text.get_value_untracked() else {
            return;
        };
        let Some(window) = web_sys::window() else {
            return;
        };
        let clipboard = window.navigator().clipboard();
        let value: &wasm_bindgen::JsValue = clipboard.as_ref();
        if value.is_undefined() || value.is_null() {
            self.clipboard_error.set(Some(
                "This browser requires HTTPS to access the clipboard.".into(),
            ));
            return;
        }
        let promise = clipboard.write_text(&text);
        let client = self.clone();
        let generation = self.state.generation.get();
        spawn_local(async move {
            let result = wasm_bindgen_futures::JsFuture::from(promise).await;
            if client.state.generation.get() != generation {
                return;
            }
            client.clipboard_error.set(result.err().map(|_| {
                "Clipboard access was denied. Click Copy remote text to try again.".into()
            }));
        });
    }

    /// Returns the host and port whose certificate is awaiting verification.
    pub fn certificate_target(&self) -> String {
        self.state
            .pending
            .borrow()
            .as_ref()
            .map(|(_, config, _)| format!("{}:{}", config.host, config.port))
            .unwrap_or_default()
    }
}
