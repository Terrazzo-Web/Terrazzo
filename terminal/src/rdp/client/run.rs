use std::cell::Cell;
use std::collections::BTreeSet;
use std::rc::Rc;

use futures::FutureExt as _;
use futures::StreamExt as _;
use futures::channel::mpsc;
use ironrdp::connector::ClientConnector;
use ironrdp::connector::ClientConnectorState;
use ironrdp::connector::Config as ConnectorConfig;
use ironrdp::connector::ConnectionResult;
use ironrdp::connector::DesktopSize;
use ironrdp::connector::Sequence as _;
use ironrdp::connector::State as _;
use ironrdp::connector::connection_activation::ConnectionActivationFactory;
use ironrdp::connector::connection_activation::ConnectionActivationState;
use ironrdp::displaycontrol::client::DisplayControlClient;
use ironrdp::dvc::DrdynvcClient;
use ironrdp::graphics::image_processing::PixelFormat;
use ironrdp::pdu::RDP_HINT;
use ironrdp::pdu::find_size;
use ironrdp::session::ActiveStage;
use ironrdp::session::ActiveStageBuilder;
use ironrdp::session::ActiveStageOutput;
use ironrdp::session::DrawingOrdersConfig;
use ironrdp::session::image::DecodedImage;
use wasm_bindgen::JsCast as _;
use wasm_bindgen::closure::Closure;
use web_sys::Element;
use web_sys::HtmlCanvasElement;
use web_sys::ResizeObserver;

use super::Input;
use super::RdpClientPtr;
use super::RdpConnectionStatus;
use super::animation_frame::AnimationFrame;
use super::clipboard::Clipboard;
use super::draw::CanvasRenderer;
use super::draw::canvas_error;
use super::input_events::input_events;
use super::transport::Transport;
use crate::frontend::remotes::Remote;
use crate::rdp::OBFUSCATED_PREFIX;
use crate::rdp::RdpConfigPtr;
use crate::rdp::api::cleartext_password;
use crate::rdp::connector_config::create_connector_config;

/// Opens the node relay, activates RDP, then processes graphics and input until closure.
pub(super) async fn run(
    remote: Remote,
    config: RdpConfigPtr,
    canvas: HtmlCanvasElement,
    mut input: mpsc::UnboundedReceiver<Input>,
    client: &RdpClientPtr,
) -> Result<(), String> {
    let mut transport = Transport::open(remote, &config, client.certificate.clone()).await?;
    let viewport = DesktopViewport::watch(&canvas, client)?;
    let password = if config.password.starts_with(OBFUSCATED_PREFIX) {
        cleartext_password(config.password.clone())
            .await
            .unwrap_or_default()
    } else {
        config.password.clone()
    };
    let mut connector_config = create_connector_config(&config, password);
    if let Some((width, height)) = viewport.size() {
        connector_config.desktop_size = DesktopSize { width, height };
    }
    let (clipboard, channel) = Clipboard::new(canvas.clone(), client.clone());
    let connection_result = activate_connection(&mut transport, connector_config, channel).await?;
    let mut desktop_session = DesktopSession::new(transport, connection_result, canvas, clipboard)?;
    client.connected.set(true);
    client.busy.set(false);
    client.status.set(RdpConnectionStatus::Connected);
    desktop_session.process_events(&mut input, &viewport).await
}

async fn activate_connection(
    transport: &mut Transport,
    connector_config: ConnectorConfig,
    clipboard: ironrdp::cliprdr::CliprdrClient,
) -> Result<ConnectionResult, String> {
    // The configuration is moved once; upstream owns any activation-factory copies.
    let mut connector = ClientConnector::new(connector_config, "0.0.0.0:0".parse().unwrap());
    connector.attach_static_channel(
        DrdynvcClient::new().with_dynamic_channel(DisplayControlClient::new(|_| Ok(Vec::new()))),
    );
    connector.attach_static_channel(clipboard);
    while !connector.state.is_terminal() {
        if connector.should_perform_security_upgrade() {
            transport.upgrade_tls().await?;
            connector.mark_security_upgrade_as_done();
        } else {
            transport.advance_sequence(&mut connector, Ok).await?;
        }
    }
    match connector.state {
        ClientConnectorState::Connected { result } => Ok(result),
        _ => Err("RDP server redirected the connection; redirection is not supported yet".into()),
    }
}

/// An activated desktop, with frame rendering and reactivation kept separate from transport setup.
struct DesktopSession {
    transport: Transport,
    activation: ConnectionActivationFactory,
    stage: ActiveStage,
    image: DecodedImage,
    renderer: CanvasRenderer,
    held_keys: BTreeSet<(u8, bool)>,
    requested_size: (u16, u16),
    pending_mouse: Option<Input>,
    animation_frame: Option<AnimationFrame>,
    clipboard: Clipboard,
}

impl DesktopSession {
    fn new(
        transport: Transport,
        result: ConnectionResult,
        canvas: HtmlCanvasElement,
        clipboard: Clipboard,
    ) -> Result<Self, String> {
        let mut active_stage = ActiveStageBuilder {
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
        active_stage.set_drawing_orders(
            result
                .drawing_orders_color_depth
                .map(|color_depth| DrawingOrdersConfig { color_depth }),
        );
        let image = DecodedImage::new(
            PixelFormat::RgbA32,
            result.desktop_size.width,
            result.desktop_size.height,
        );
        let renderer = CanvasRenderer::new(canvas)?;

        Ok(Self {
            transport,
            activation: result.activation_factory,
            stage: active_stage,
            image,
            renderer,
            held_keys: BTreeSet::new(),
            requested_size: (result.desktop_size.width, result.desktop_size.height),
            pending_mouse: None,
            animation_frame: None,
            clipboard,
        })
    }

    async fn process_events(
        &mut self,
        input: &mut mpsc::UnboundedReceiver<Input>,
        viewport: &DesktopViewport,
    ) -> Result<(), String> {
        loop {
            if self.animation_frame.is_none()
                && (self.renderer.needs_paint() || self.pending_mouse.is_some())
            {
                self.animation_frame = Some(AnimationFrame::request()?);
            }
            let outputs = futures::select! {
                frame = self.transport.read_pdu(&RDP_HINT).fuse() => self.process_server_frame(&frame?)?,
                event = input.next().fuse() => {
                    let Some(event) = event else { return Ok(()); };
                    self.queue_input(event)?
                },
                event = self.clipboard.next().fuse() => {
                    let (mut outputs, shortcut) = self.clipboard.process(&mut self.stage, event)?;
                    if let Some(shift) = shortcut {
                        outputs.extend(self.process_input(Input::ClipboardShortcut { code: "KeyV", shift })?);
                    }
                    outputs
                },
                () = async {
                    match &mut self.animation_frame {
                        Some(frame) => frame.ready().await,
                        None => futures::future::pending().await,
                    }
                }.fuse() => {
                    self.animation_frame = None;
                    let outputs = self.flush_mouse()?;
                    self.renderer.draw(&self.image)?;
                    outputs
                },
            };
            for output in outputs {
                if !self.handle_output(output).await? {
                    return Ok(());
                }
            }
            self.update_desktop_size(viewport).await?;
        }
    }

    fn process_server_frame(&mut self, frame: &[u8]) -> Result<Vec<ActiveStageOutput>, String> {
        let info = find_size(frame)
            .map_err(|e| e.to_string())?
            .ok_or("Incomplete RDP frame")?;
        self.stage
            .process(&mut self.image, info.action, frame, None)
            .map_err(|e| e.to_string())
    }

    /// Coalesces only movement; all other events flush it first to preserve ordering.
    fn queue_input(&mut self, input: Input) -> Result<Vec<ActiveStageOutput>, String> {
        let mut outputs = Vec::new();
        for input in batch_input(&mut self.pending_mouse, input)
            .into_iter()
            .flatten()
        {
            if let Input::Paste { text, shift } = input {
                outputs.extend(self.clipboard.paste(&mut self.stage, text, shift)?);
            } else {
                outputs.extend(self.process_input(input)?);
            }
        }
        Ok(outputs)
    }

    fn flush_mouse(&mut self) -> Result<Vec<ActiveStageOutput>, String> {
        match self.pending_mouse.take() {
            Some(input) => self.process_input(input),
            None => Ok(Vec::new()),
        }
    }

    fn process_input(&mut self, input: Input) -> Result<Vec<ActiveStageOutput>, String> {
        let events = input_events(input, &mut self.held_keys);
        self.stage
            .process_fastpath_input(&mut self.image, &events)
            .map_err(|e| e.to_string())
    }

    async fn handle_output(&mut self, output: ActiveStageOutput) -> Result<bool, String> {
        match output {
            ActiveStageOutput::ResponseFrame(frame) => self.transport.write(&frame).await?,
            ActiveStageOutput::GraphicsUpdate(region) => self.renderer.invalidate(region),
            ActiveStageOutput::DeactivateAll => self.reactivate_desktop().await?,
            ActiveStageOutput::Terminate(_) => return Ok(false),
            _ => {}
        }
        Ok(true)
    }

    async fn reactivate_desktop(&mut self) -> Result<(), String> {
        let mut sequence = self.activation.create();
        while !sequence.state().is_terminal() {
            let stage = &mut self.stage;
            self.transport
                .advance_sequence(&mut sequence, |frame| reactivation_frame(stage, frame))
                .await?;
        }
        let ConnectionActivationState::Finalized {
            desktop_size,
            share_id,
            enable_server_pointer,
            pointer_software_rendering,
            static_channel_chunk_size,
            drawing_orders_color_depth,
            ..
        } = sequence.connection_activation_state()
        else {
            return Err("RDP reactivation did not complete".into());
        };
        if !self.stage.reactivate(
            sequence.io_channel_id(),
            sequence.user_channel_id(),
            share_id,
            enable_server_pointer,
            pointer_software_rendering,
            static_channel_chunk_size,
        ) {
            return Err("Invalid RDP channel size".into());
        }
        self.stage.set_drawing_orders(
            drawing_orders_color_depth.map(|color_depth| DrawingOrdersConfig { color_depth }),
        );
        self.image =
            DecodedImage::new(PixelFormat::RgbA32, desktop_size.width, desktop_size.height);
        self.renderer.reset();
        Ok(())
    }

    async fn update_desktop_size(&mut self, viewport: &DesktopViewport) -> Result<(), String> {
        // Retry an early resize after the Display Control capabilities arrive.
        if let Some(size) = viewport.size()
            && size != self.requested_size
            && let Some(frame) =
                self.stage
                    .encode_resize(u32::from(size.0), u32::from(size.1), None, None)
        {
            self.transport
                .write(&frame.map_err(|e| e.to_string())?)
                .await?;
            self.requested_size = size;
        }
        Ok(())
    }
}

/// The connector has no bulk decoder. Decompress reactivation messages with the
/// active session's shared history, then give the connector an ordinary MCS PDU.
fn reactivation_frame(stage: &mut ActiveStage, frame: Vec<u8>) -> Result<Vec<u8>, String> {
    use std::borrow::Cow;

    use ironrdp::core::encode_vec;
    use ironrdp::pdu::mcs::SendDataIndication;
    use ironrdp::pdu::mcs::decode_send_data_indication;
    use ironrdp::pdu::rdp::headers::CompressionFlags;
    use ironrdp::pdu::rdp::headers::ShareControlHeader;
    use ironrdp::pdu::rdp::headers::ShareControlPdu;
    use ironrdp::pdu::rdp::headers::ShareDataHeader;
    use ironrdp::pdu::rdp::headers::ShareDataPdu;
    use ironrdp::pdu::rdp::headers::decode_share_control;
    use ironrdp::pdu::rdp::headers::decode_share_data;
    use ironrdp::pdu::x224::X224;

    let mcs = decode_send_data_indication(&frame).map_err(|error| error.to_string())?;
    let control = decode_share_control(mcs).map_err(|error| error.to_string())?;
    let ShareControlPdu::Data(header) = control.pdu else {
        return Ok(frame);
    };
    if !matches!(header.share_data_pdu, ShareDataPdu::Compressed { .. }) {
        return Ok(frame);
    }
    let ctx = decode_share_data(mcs).map_err(|error| error.to_string())?;
    let ctx = stage
        .decode_reactivation_share_data(ctx)
        .map_err(|error| error.to_string())?;
    let data = ShareControlHeader {
        pdu_source: ctx.pdu_source,
        share_id: ctx.share_id,
        share_control_pdu: ShareControlPdu::Data(ShareDataHeader {
            share_data_pdu: ctx.pdu,
            stream_priority: header.stream_priority,
            compression_flags: CompressionFlags::empty(),
            compression_type: ctx.compression_type,
        }),
    };
    let user_data = encode_vec(&data).map_err(|error| error.to_string())?;
    encode_vec(&X224(SendDataIndication {
        initiator_id: ctx.initiator_id,
        channel_id: ctx.channel_id,
        user_data: Cow::Owned(user_data),
    }))
    .map_err(|error| error.to_string())
}

/// Watches layout without treating a hidden tile as a request to resize or disconnect.
struct DesktopViewport {
    desired: Rc<Cell<Option<(u16, u16)>>>,
    observer: ResizeObserver,
    _callback: Closure<dyn FnMut()>,
}

impl DesktopViewport {
    fn watch(canvas: &HtmlCanvasElement, client: &RdpClientPtr) -> Result<Self, String> {
        let viewport = canvas.parent_element().ok_or("Missing desktop viewport")?;
        let desired = Rc::new(Cell::new(viewport_size(&viewport)));
        let callback = {
            let desired = desired.clone();
            let client = client.clone();
            let viewport = viewport.clone();
            Closure::<dyn FnMut()>::new(move || {
                if let Some(size) = viewport_size(&viewport)
                    && desired.replace(Some(size)) != Some(size)
                {
                    client.input(Input::Resize);
                }
            })
        };
        let observer =
            ResizeObserver::new(callback.as_ref().unchecked_ref()).map_err(canvas_error)?;
        observer.observe(&viewport);
        Ok(Self {
            desired,
            observer,
            _callback: callback,
        })
    }

    fn size(&self) -> Option<(u16, u16)> {
        self.desired.get()
    }
}

impl Drop for DesktopViewport {
    fn drop(&mut self) {
        self.observer.disconnect();
    }
}

// Display Control requires an even width and dimensions between 200 and 8192.
fn viewport_size(viewport: &Element) -> Option<(u16, u16)> {
    // Favorites previews are inert, scaled views of the live desktop. Preserve
    // its full-size resolution instead of renegotiating RDP when it moves into
    // the sidebar (and back). Hidden tiles likewise keep their last size.
    if viewport.closest("[inert]").ok().flatten().is_some() {
        return None;
    }
    let width = viewport.client_width();
    let height = viewport.client_height();
    (width > 0 && height > 0).then(|| {
        (
            (width.clamp(200, 8192) as u16) & !1,
            height.clamp(200, 8192) as u16,
        )
    })
}

/// Keeps only consecutive moves; a non-move is emitted after the pending position.
fn batch_input(pending: &mut Option<Input>, input: Input) -> [Option<Input>; 2] {
    if matches!(input, Input::Mouse { button: None, .. }) {
        *pending = Some(input);
        [None, None]
    } else {
        [pending.take(), Some(input)]
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn resize_font_map_is_decompressed_before_connector_finalization() {
        use std::borrow::Cow;

        use ironrdp::connector::ConnectionFinalizationSequence;
        use ironrdp::connector::ConnectionFinalizationState;
        use ironrdp::connector::Sequence as _;
        use ironrdp::core::WriteBuf;
        use ironrdp::core::encode_vec;
        use ironrdp::pdu::mcs::SendDataIndication;
        use ironrdp::pdu::rdp::client_info::CompressionType;
        use ironrdp::pdu::rdp::headers::CompressionFlags;
        use ironrdp::pdu::rdp::headers::ShareControlHeader;
        use ironrdp::pdu::rdp::headers::ShareControlPdu;
        use ironrdp::pdu::rdp::headers::ShareDataHeader;
        use ironrdp::pdu::rdp::headers::ShareDataPdu;
        use ironrdp::pdu::rdp::headers::ShareDataPduType;
        use ironrdp::pdu::rdp::headers::StreamPriority;
        use ironrdp::pdu::x224::X224;

        let pdu =
            ShareDataPdu::decode_with_type(&[0, 0, 0, 0, 3, 0, 4, 0], ShareDataPduType::FontMap)
                .unwrap();
        let mut user_data = encode_vec(&ShareControlHeader {
            share_control_pdu: ShareControlPdu::Data(ShareDataHeader {
                share_data_pdu: pdu,
                stream_priority: StreamPriority::Medium,
                compression_flags: CompressionFlags::empty(),
                compression_type: CompressionType::Rdp61,
            }),
            pdu_source: 1002,
            share_id: 1,
        })
        .unwrap();
        // XRDP sends this FontMap with PACKET_FLUSHED after resizing. IronRDP's
        // encoder cannot emit compressed headers, so set the protocol's
        // compression-control byte directly in this regression fixture.
        user_data[15] = CompressionFlags::FLUSHED.bits() | CompressionType::Rdp61.as_u8();
        let frame = encode_vec(&X224(SendDataIndication {
            initiator_id: 1002,
            channel_id: 1003,
            user_data: Cow::Owned(user_data),
        }))
        .unwrap();
        let waiting = || {
            let mut sequence = ConnectionFinalizationSequence::new(1003, 1001, 1);
            sequence.state = ConnectionFinalizationState::WaitForResponse;
            sequence
        };
        assert!(waiting().step(&frame, None, &mut WriteBuf::new()).is_err());

        let mut stage = ActiveStageBuilder {
            static_channels: Default::default(),
            user_channel_id: 1001,
            io_channel_id: 1003,
            message_channel_id: None,
            share_id: 1,
            compression_type: Some(CompressionType::Rdp61),
            enable_server_pointer: false,
            pointer_software_rendering: false,
        }
        .build();
        let frame = reactivation_frame(&mut stage, frame).unwrap();
        let mut sequence = waiting();
        sequence.step(&frame, None, &mut WriteBuf::new()).unwrap();
        assert!(sequence.state().is_terminal());
    }

    #[test]
    fn mouse_moves_coalesce_without_crossing_clicks_or_keys() {
        let mut pending = None;
        for x in 0..100 {
            assert!(
                batch_input(
                    &mut pending,
                    Input::Mouse {
                        x,
                        y: 1,
                        button: None
                    }
                )
                .iter()
                .all(Option::is_none)
            );
        }
        let [movement, click] = batch_input(
            &mut pending,
            Input::Mouse {
                x: 100,
                y: 1,
                button: Some((0, true)),
            },
        );
        assert!(matches!(
            movement,
            Some(Input::Mouse {
                x: 99,
                button: None,
                ..
            })
        ));
        assert!(matches!(
            click,
            Some(Input::Mouse {
                x: 100,
                button: Some((0, true)),
                ..
            })
        ));
        assert!(pending.is_none());
        batch_input(
            &mut pending,
            Input::Mouse {
                x: 101,
                y: 1,
                button: None,
            },
        );
        let [movement, key] = batch_input(
            &mut pending,
            Input::Key {
                code: "KeyA".into(),
                key: "a".into(),
                pressed: true,
            },
        );
        assert!(matches!(movement, Some(Input::Mouse { x: 101, .. })));
        assert!(matches!(key, Some(Input::Key { pressed: true, .. })));
        assert!(pending.is_none());
        let [movement, release] = batch_input(&mut pending, Input::Release);
        assert!(movement.is_none());
        assert!(matches!(release, Some(Input::Release)));
    }
}
