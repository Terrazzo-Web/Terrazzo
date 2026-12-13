use std::cell::Cell;
use std::cell::RefCell;
use std::collections::BTreeSet;
use std::collections::VecDeque;
use std::pin::Pin;
use std::rc::Rc;

use base64::Engine as _;
use base64::prelude::BASE64_STANDARD;
use futures::FutureExt as _;
use futures::Stream;
use futures::StreamExt as _;
use futures::channel::mpsc;
use futures::future::AbortHandle;
use futures::future::Abortable;
// Enable the JavaScript random providers used by IronRDP's authentication crates.
use getrandom02 as _;
use getrandom03 as _;
use getrandom04 as _;
use ironrdp::connector::ClientConnector;
use ironrdp::connector::ClientConnectorState;
use ironrdp::connector::Sequence as _;
use ironrdp::connector::State as _;
use ironrdp::core::WriteBuf;
use ironrdp::pdu::input::MousePdu;
use ironrdp::pdu::input::fast_path::FastPathInputEvent;
use ironrdp::pdu::input::fast_path::KeyboardFlags;
use ironrdp::pdu::input::mouse::PointerFlags;
use ironrdp::session::ActiveStageBuilder;
use ironrdp::session::ActiveStageOutput;
use ironrdp::session::image::DecodedImage;
use terrazzo::envelope;
use terrazzo::prelude::*;
use wasm_bindgen::Clamped;
use wasm_bindgen::JsCast as _;
use wasm_bindgen_futures::spawn_local;
use web_sys::CanvasRenderingContext2d;
use web_sys::HtmlCanvasElement;
use web_sys::ImageData;

use super::RdpConfig;
use super::RdpConfigPtr;
use super::api;
use crate::frontend::remotes::Remote;
use crate::utils::ndjson::NdjsonBuffer;

// TODO: Document the enum
pub enum Input {
    Key {
        code: String,
        key: String,
        pressed: bool,
    },
    Mouse {
        x: u16,
        y: u16,
        button: Option<(i16, bool)>,
    },
    Wheel {
        x: u16,
        y: u16,
        delta: i16,
    },
    Resize,
    Release,
}

#[derive(Default)]
struct RdpClientState {
    abort: RefCell<Option<AbortHandle>>,
    input: RefCell<Option<mpsc::UnboundedSender<Input>>>,
    generation: Cell<usize>,
    pending: RefCell<Option<(Remote, RdpConfigPtr, HtmlCanvasElement)>>,
}

// TODO: Add doc-comments for public types/structs/enums, public fields, public methods
#[envelope(ptr = Rc)]
pub struct RdpClient {
    state: RdpClientState,
    pub connected: XSignal<bool>,
    pub busy: XSignal<bool>,
    // TODO: The status should be an enum with a From<> implementation that returns the XString representation for each to display.
    pub status: XSignal<XString>,
    pub certificate: XSignal<Option<String>>,
}

impl RdpClientPtr {
    // TODO: Add doc-comments for public types/structs/enums, public fields, public methods
    pub fn new() -> Self {
        RdpClient {
            state: RdpClientState::default(),
            connected: XSignal::new("rdp-connected", false),
            busy: XSignal::new("rdp-connecting", false),
            status: XSignal::new("rdp-status", XString::from("Disconnected")),
            certificate: XSignal::new("rdp-certificate", None),
        }
        .into()
    }

    // TODO: Add doc-comments for public types/structs/enums, public fields, public methods
    pub fn stop(&self) {
        self.state.generation.set(self.state.generation.get() + 1);
        if let Some(abort) = self.state.abort.borrow_mut().take() {
            abort.abort();
        }
        self.state.input.borrow_mut().take();
        self.connected.set(false);
        self.busy.set(false);
        self.status.set("Disconnected");
    }

    // TODO: Add doc-comments for public types/structs/enums, public fields, public methods
    pub fn input(&self, input: Input) {
        if let Some(sender) = self.state.input.borrow().as_ref() {
            let _ = sender.unbounded_send(input);
        }
    }

    // TODO: Add doc-comments for public types/structs/enums, public fields, public methods
    pub fn start(&self, remote: Remote, config: RdpConfigPtr, canvas: HtmlCanvasElement) {
        self.stop();
        self.certificate.set(None);
        self.busy.set(true);
        self.status.set("Connecting…");
        *self.state.pending.borrow_mut() = Some((remote.clone(), config.clone(), canvas.clone()));
        let generation = self.state.generation.get();
        let (abort, registration) = AbortHandle::new_pair();
        *self.state.abort.borrow_mut() = Some(abort);
        let (tx, rx) = mpsc::unbounded();
        *self.state.input.borrow_mut() = Some(tx);
        let client = self.clone();
        spawn_local(async move {
            let result =
                Abortable::new(run(remote, config, canvas, rx, &client), registration).await;
            if client.state.generation.get() != generation {
                return;
            }
            client.connected.set(false);
            client.busy.set(false);
            client.state.input.borrow_mut().take();
            if let Ok(result) = result {
                match result {
                    Ok(()) => client.status.set("Disconnected"),
                    Err(error) => client.status.set(error),
                }
            }
        });
    }

    // TODO: Add doc-comments for public types/structs/enums, public fields, public methods
    pub fn certificate_target(&self) -> String {
        self.state
            .pending
            .borrow()
            .as_ref()
            .map(|(_, config, _)| format!("{}:{}", config.host, config.port))
            .unwrap_or_default()
    }

    // TODO: Add doc-comments for public types/structs/enums, public fields, public methods
    pub fn trust(&self, tile: crate::tiles::id::TileId) {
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
                Err(error) => client
                    .status
                    .set(format!("Cannot save certificate trust: {error}")),
            }
        });
    }
}

// TODO: Split Transport to client/transport.rs
struct Transport {
    remote: Remote,
    id: String,
    stream: Pin<Box<dyn Stream<Item = Result<String, server_fn::ServerFnError>>>>,
    parser: NdjsonBuffer<api::Event>,
    events: VecDeque<api::Event>,
    bytes: Vec<u8>,
    certificate: XSignal<Option<String>>,
}

impl Transport {
    // TODO: add doc-comment and use intention-revealing name
    async fn event(&mut self) -> Result<api::Event, String> {
        loop {
            if let Some(event) = self.events.pop_front() {
                return Ok(event);
            }
            let chunk = self
                .stream
                .next()
                .await
                .ok_or("RDP transport closed")?
                .map_err(|e| e.to_string())?;
            for event in self.parser.push_chunk(&chunk) {
                self.events.push_back(event.map_err(|e| e.to_string())?);
            }
        }
    }

    // TODO: add doc-comment and use intention-revealing name
    async fn more(&mut self) -> Result<(), String> {
        match self.event().await? {
            api::Event::Data(data) => {
                self.bytes
                    .extend(BASE64_STANDARD.decode(data).map_err(|e| e.to_string())?);
                if self.bytes.len() > 16 * 1024 * 1024 {
                    return Err("RDP receive buffer limit exceeded".into());
                }
                Ok(())
            }
            api::Event::Certificate { sha256 } => {
                self.certificate.set(Some(sha256));
                Err("Verify the RDP server certificate before connecting.".into())
            }
            api::Event::Error(error) => Err(error),
            _ => Err("RDP transport closed".into()),
        }
    }

    // TODO: add doc-comment
    async fn pdu(&mut self, hint: &dyn ironrdp::pdu::PduHint) -> Result<Vec<u8>, String> {
        loop {
            if let Some((matching, length)) =
                hint.find_size(&self.bytes).map_err(|e| e.to_string())?
            {
                if length > 16 * 1024 * 1024 {
                    return Err("RDP PDU limit exceeded".into());
                }
                if self.bytes.len() >= length {
                    let frame = self.bytes.drain(..length).collect();
                    if matching {
                        return Ok(frame);
                    }
                    continue;
                }
            }
            self.more().await?;
        }
    }

    // TODO: add doc-comment
    async fn write(&self, bytes: &[u8]) -> Result<(), String> {
        if bytes.is_empty() {
            return Ok(());
        }
        api::command(
            self.remote.clone(),
            self.id.clone(),
            api::TransportCommand::Write(BASE64_STANDARD.encode(bytes)),
        )
        .await
        .map_err(|e| e.to_string())
    }

    // TODO: add doc-comment
    async fn step(
        &mut self,
        sequence: &mut dyn ironrdp::connector::Sequence,
    ) -> Result<(), String> {
        let frame = if let Some(hint) = sequence.next_pdu_hint() {
            self.pdu(hint).await?
        } else {
            Vec::new()
        };
        let mut output = WriteBuf::new();
        sequence
            .step(&frame, None, &mut output)
            .map_err(|e| e.to_string())?;
        self.write(output.filled()).await
    }

    // TODO: add doc-comment
    async fn upgrade(&mut self) -> Result<(), String> {
        if !self.bytes.is_empty() {
            return Err("Unexpected bytes before TLS upgrade".into());
        }
        api::command(
            self.remote.clone(),
            self.id.clone(),
            api::TransportCommand::UpgradeTls,
        )
        .await
        .map_err(|e| e.to_string())?;
        match self.event().await? {
            api::Event::TlsReady => Ok(()),
            api::Event::Certificate { sha256 } => {
                self.certificate.set(Some(sha256));
                Err("Verify the RDP server certificate before connecting.".into())
            }
            api::Event::Error(error) => Err(error),
            _ => Err("RDP TLS upgrade failed".into()),
        }
    }
}

// TODO: Split run to client/run.rs
// TODO: This method is too long. You need to split it into logical sub-units
async fn run(
    remote: Remote,
    config: RdpConfigPtr,
    canvas: HtmlCanvasElement,
    mut input: mpsc::UnboundedReceiver<Input>,
    client: &RdpClientPtr,
) -> Result<(), String> {
    let id = api::open(
        remote.clone(),
        api::OpenRequest {
            host: config.host.clone(),
            port: config.port,
            certificate_sha256: config.certificate_sha256.clone(),
        },
    )
    .await
    .map_err(|e| e.to_string())?;
    let cleanup = scopeguard::guard((remote.clone(), id.clone()), |(remote, id)| {
        spawn_local(async move {
            let _ = api::command(remote, id, api::TransportCommand::Close).await;
        });
    });
    let stream = api::stream(remote.clone(), id.clone())
        .await
        .map_err(|e| e.to_string())?
        .into_inner();
    let mut transport = Transport {
        remote,
        id,
        stream: Box::pin(stream),
        parser: Default::default(),
        events: Default::default(),
        bytes: Vec::new(),
        certificate: client.certificate.clone(),
    };
    let viewport = canvas.parent_element().ok_or("Missing desktop viewport")?;
    let desired = Rc::new(Cell::new(viewport_size(&viewport)));
    let observer_callback = {
        let desired = desired.clone();
        let viewport = viewport.clone();
        let client = client.clone();
        wasm_bindgen::closure::Closure::<dyn FnMut()>::new(move || {
            if let Some(size) = viewport_size(&viewport)
                && desired.replace(Some(size)) != Some(size)
            {
                client.input(Input::Resize);
            }
        })
    };
    let observer = web_sys::ResizeObserver::new(observer_callback.as_ref().unchecked_ref())
        .map_err(js_error)?;
    observer.observe(&viewport);
    let _observer = scopeguard::guard(observer, |observer| observer.disconnect());
    let mut config = super::connector_config::build(&config);
    if let Some((width, height)) = desired.get() {
        config.desktop_size = ironrdp::connector::DesktopSize { width, height };
    }
    let mut connector = ClientConnector::new(config, "0.0.0.0:0".parse().unwrap());
    connector.attach_static_channel(ironrdp::dvc::DrdynvcClient::new().with_dynamic_channel(
        ironrdp::displaycontrol::client::DisplayControlClient::new(|_| Ok(Vec::new())),
    ));
    while !connector.state.is_terminal() {
        if connector.should_perform_security_upgrade() {
            transport.upgrade().await?;
            connector.mark_security_upgrade_as_done();
        } else {
            transport.step(&mut connector).await?;
        }
    }
    let ClientConnectorState::Connected { result } = connector.state else {
        return Err(
            "RDP server redirected the connection; redirection is not supported yet".into(),
        );
    };
    let activation = result.activation_factory;
    let mut stage = ActiveStageBuilder {
        static_channels: result.static_channels,
        user_channel_id: result.user_channel_id,
        io_channel_id: result.io_channel_id,
        message_channel_id: result.message_channel_id,
        share_id: result.share_id,
        compression_type: result.compression_type,
        enable_server_pointer: result.enable_server_pointer,
        pointer_software_rendering: result.pointer_software_rendering,
    }
    .build();
    let mut depth = result.drawing_orders_color_depth;
    stage.set_drawing_orders(
        depth.map(|color_depth| ironrdp::session::DrawingOrdersConfig { color_depth }),
    );
    let mut image = DecodedImage::new(
        ironrdp::graphics::image_processing::PixelFormat::RgbA32,
        result.desktop_size.width,
        result.desktop_size.height,
    );
    let context = canvas
        .get_context("2d")
        .map_err(js_error)?
        .ok_or("Canvas 2D context unavailable")?
        .dyn_into::<CanvasRenderingContext2d>()
        .map_err(js_error)?;
    draw(&canvas, &context, &image)?;
    client.connected.set(true);
    client.busy.set(false);
    client.status.set("Connected");
    let mut held = BTreeSet::new();
    let mut requested_size = (image.width(), image.height());
    loop {
        let outputs = futures::select! {
            frame = transport.pdu(&ironrdp::pdu::RDP_HINT).fuse() => {
                let frame = frame?;
                let info = ironrdp::pdu::find_size(&frame).map_err(|e| e.to_string())?.ok_or("Incomplete RDP frame")?;
                stage.process(&mut image, info.action, &frame, None).map_err(|e| e.to_string())?
            },
            event = input.next().fuse() => {
                let Some(event) = event else { return Ok(()); };
                let events = input_events(event, &mut held);
                stage.process_fastpath_input(&mut image, &events).map_err(|e| e.to_string())?
            }
        };
        for output in outputs {
            // TODO: Nesting levels are too deep. Split implementation of each ActiveStageOutput case to a different function
            match output {
                ActiveStageOutput::ResponseFrame(frame) => transport.write(&frame).await?,
                ActiveStageOutput::GraphicsUpdate(_) => draw(&canvas, &context, &image)?,
                ActiveStageOutput::Terminate(_) => return Ok(()),
                ActiveStageOutput::DeactivateAll => {
                    let mut sequence = activation.create();
                    while !sequence.state().is_terminal() {
                        transport.step(&mut sequence).await?;
                    }
                    // TODO: import, don't fully qualify
                    if let ironrdp::connector::connection_activation::ConnectionActivationState::Finalized { desktop_size, share_id, enable_server_pointer, pointer_software_rendering, static_channel_chunk_size, drawing_orders_color_depth, .. } = sequence.connection_activation_state() {
                        if !stage.reactivate(sequence.io_channel_id(), sequence.user_channel_id(), share_id, enable_server_pointer, pointer_software_rendering, static_channel_chunk_size) { return Err("Invalid RDP channel size".into()); }
                        depth = drawing_orders_color_depth;
                        stage.set_drawing_orders(depth.map(|color_depth| ironrdp::session::DrawingOrdersConfig { color_depth }));
                        image = DecodedImage::new(ironrdp::graphics::image_processing::PixelFormat::RgbA32, desktop_size.width, desktop_size.height);
                        draw(&canvas, &context, &image)?;
                    }
                }
                _ => {}
            }
        }
        // Retry an early resize after the Display Control capabilities arrive.
        if let Some(size) = desired.get()
            && size != requested_size
            && let Some(frame) =
                stage.encode_resize(u32::from(size.0), u32::from(size.1), None, None)
        {
            transport.write(&frame.map_err(|e| e.to_string())?).await?;
            requested_size = size;
        }
        let _keep = (&cleanup, &observer_callback);
    }
}

fn js_error(error: impl std::fmt::Debug) -> String {
    format!("Canvas error: {error:?}")
}

// TODO: Split run to client/draw.rs
fn draw(
    canvas: &HtmlCanvasElement,
    context: &CanvasRenderingContext2d,
    image: &DecodedImage,
) -> Result<(), String> {
    let width = u32::from(image.width());
    let height = u32::from(image.height());
    if canvas.width() != width {
        canvas.set_width(width);
    }
    if canvas.height() != height {
        canvas.set_height(height);
    }
    let image = ImageData::new_with_u8_clamped_array_and_sh(Clamped(image.data()), width, height)
        .map_err(js_error)?;
    context.put_image_data(&image, 0.0, 0.0).map_err(js_error)
}

// TODO: move to client/input_events.rs
fn input_events(input: Input, held: &mut BTreeSet<(u8, bool)>) -> Vec<FastPathInputEvent> {
    // TODO: Split implementation of each ActiveStageOutput case to a different function
    match input {
        Input::Key { code, key, pressed } => {
            if let Some((code, extended)) = scancode(&code) {
                if pressed {
                    held.insert((code, extended));
                } else {
                    held.remove(&(code, extended));
                }
                let mut flags = if pressed {
                    KeyboardFlags::empty()
                } else {
                    KeyboardFlags::RELEASE
                };
                if extended {
                    flags |= KeyboardFlags::EXTENDED;
                }
                vec![FastPathInputEvent::KeyboardEvent(flags, code)]
            } else if key.chars().count() == 1 {
                key.encode_utf16()
                    .map(|unit| {
                        FastPathInputEvent::UnicodeKeyboardEvent(
                            if pressed {
                                KeyboardFlags::empty()
                            } else {
                                KeyboardFlags::RELEASE
                            },
                            unit,
                        )
                    })
                    .collect()
            } else {
                Vec::new()
            }
        }
        Input::Mouse { x, y, button } => {
            let flags = match button {
                None => PointerFlags::MOVE,
                Some((button, pressed)) => {
                    let flag = match button {
                        0 => PointerFlags::LEFT_BUTTON,
                        1 => PointerFlags::MIDDLE_BUTTON_OR_WHEEL,
                        2 => PointerFlags::RIGHT_BUTTON,
                        _ => return Vec::new(),
                    };
                    flag | if pressed {
                        PointerFlags::DOWN
                    } else {
                        PointerFlags::empty()
                    }
                }
            };
            vec![FastPathInputEvent::MouseEvent(MousePdu {
                flags,
                x_position: x,
                y_position: y,
                number_of_wheel_rotation_units: 0,
            })]
        }
        Input::Wheel { x, y, delta } => vec![FastPathInputEvent::MouseEvent(MousePdu {
            flags: PointerFlags::VERTICAL_WHEEL,
            x_position: x,
            y_position: y,
            number_of_wheel_rotation_units: delta,
        })],
        Input::Resize => Vec::new(),
        Input::Release => std::mem::take(held)
            .into_iter()
            .map(|(code, extended)| {
                FastPathInputEvent::KeyboardEvent(
                    KeyboardFlags::RELEASE
                        | if extended {
                            KeyboardFlags::EXTENDED
                        } else {
                            KeyboardFlags::empty()
                        },
                    code,
                )
            })
            .collect(),
    }
}

// TODO: Move to client/scancode.rs and document this function
fn scancode(code: &str) -> Option<(u8, bool)> {
    let (scan, extended) = match code {
        "Escape" => (1, false),
        "Digit1" => (2, false),
        "Digit2" => (3, false),
        "Digit3" => (4, false),
        "Digit4" => (5, false),
        "Digit5" => (6, false),
        "Digit6" => (7, false),
        "Digit7" => (8, false),
        "Digit8" => (9, false),
        "Digit9" => (10, false),
        "Digit0" => (11, false),
        "Minus" => (12, false),
        "Equal" => (13, false),
        "Backspace" => (14, false),
        "Tab" => (15, false),
        "KeyQ" => (16, false),
        "KeyW" => (17, false),
        "KeyE" => (18, false),
        "KeyR" => (19, false),
        "KeyT" => (20, false),
        "KeyY" => (21, false),
        "KeyU" => (22, false),
        "KeyI" => (23, false),
        "KeyO" => (24, false),
        "KeyP" => (25, false),
        "BracketLeft" => (26, false),
        "BracketRight" => (27, false),
        "Enter" => (28, false),
        "ControlLeft" => (29, false),
        "KeyA" => (30, false),
        "KeyS" => (31, false),
        "KeyD" => (32, false),
        "KeyF" => (33, false),
        "KeyG" => (34, false),
        "KeyH" => (35, false),
        "KeyJ" => (36, false),
        "KeyK" => (37, false),
        "KeyL" => (38, false),
        "Semicolon" => (39, false),
        "Quote" => (40, false),
        "Backquote" => (41, false),
        "ShiftLeft" => (42, false),
        "Backslash" => (43, false),
        "KeyZ" => (44, false),
        "KeyX" => (45, false),
        "KeyC" => (46, false),
        "KeyV" => (47, false),
        "KeyB" => (48, false),
        "KeyN" => (49, false),
        "KeyM" => (50, false),
        "Comma" => (51, false),
        "Period" => (52, false),
        "Slash" => (53, false),
        "ShiftRight" => (54, false),
        "AltLeft" => (56, false),
        "Space" => (57, false),
        "CapsLock" => (58, false),
        "ControlRight" => (29, true),
        "AltRight" => (56, true),
        "ArrowUp" => (72, true),
        "ArrowLeft" => (75, true),
        "ArrowRight" => (77, true),
        "ArrowDown" => (80, true),
        "Home" => (71, true),
        "End" => (79, true),
        "PageUp" => (73, true),
        "PageDown" => (81, true),
        "Insert" => (82, true),
        "Delete" => (83, true),
        "MetaLeft" => (91, true),
        "MetaRight" => (92, true),
        "F1" => (59, false),
        "F2" => (60, false),
        "F3" => (61, false),
        "F4" => (62, false),
        "F5" => (63, false),
        "F6" => (64, false),
        "F7" => (65, false),
        "F8" => (66, false),
        "F9" => (67, false),
        "F10" => (68, false),
        "F11" => (87, false),
        "F12" => (88, false),
        _ => return None,
    };
    Some((scan, extended))
}

// Display Control requires an even width and dimensions between 200 and 8192.
// Hidden tiles have no size; keep their current desktop and connection alive.
fn viewport_size(viewport: &web_sys::Element) -> Option<(u16, u16)> {
    let width = viewport.client_width();
    let height = viewport.client_height();
    (width > 0 && height > 0).then(|| {
        (
            (width.clamp(200, 8192) as u16) & !1,
            height.clamp(200, 8192) as u16,
        )
    })
}
