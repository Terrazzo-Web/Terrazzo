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
use super::draw::CanvasRenderer;
use super::draw::canvas_error;
use super::input_events::input_events;
use super::transport::Transport;
use crate::frontend::remotes::Remote;
use crate::rdp::RdpConfigPtr;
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
    let mut connector_config = create_connector_config(&config);
    if let Some((width, height)) = viewport.size() {
        connector_config.desktop_size = DesktopSize { width, height };
    }
    let connection_result = activate_connection(&mut transport, connector_config).await?;
    let mut desktop_session = DesktopSession::new(transport, connection_result, canvas)?;
    client.connected.set(true);
    client.busy.set(false);
    client.status.set(RdpConnectionStatus::Connected);
    desktop_session.process_events(&mut input, &viewport).await
}

async fn activate_connection(
    transport: &mut Transport,
    connector_config: ConnectorConfig,
) -> Result<ConnectionResult, String> {
    // The configuration is moved once; upstream owns any activation-factory copies.
    let mut connector = ClientConnector::new(connector_config, "0.0.0.0:0".parse().unwrap());
    connector.attach_static_channel(
        DrdynvcClient::new().with_dynamic_channel(DisplayControlClient::new(|_| Ok(Vec::new()))),
    );
    while !connector.state.is_terminal() {
        if connector.should_perform_security_upgrade() {
            transport.upgrade_tls().await?;
            connector.mark_security_upgrade_as_done();
        } else {
            transport.advance_sequence(&mut connector).await?;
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
}

impl DesktopSession {
    fn new(
        transport: Transport,
        result: ConnectionResult,
        canvas: HtmlCanvasElement,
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
        renderer.draw(&image)?;
        Ok(Self {
            transport,
            activation: result.activation_factory,
            stage: active_stage,
            image,
            renderer,
            held_keys: BTreeSet::new(),
            requested_size: (result.desktop_size.width, result.desktop_size.height),
        })
    }

    async fn process_events(
        &mut self,
        input: &mut mpsc::UnboundedReceiver<Input>,
        viewport: &DesktopViewport,
    ) -> Result<(), String> {
        loop {
            let outputs = futures::select! {
                frame = self.transport.read_pdu(&RDP_HINT).fuse() => self.process_server_frame(&frame?)?,
                event = input.next().fuse() => {
                    let Some(event) = event else { return Ok(()); };
                    self.process_input(event)?
                }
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

    fn process_input(&mut self, input: Input) -> Result<Vec<ActiveStageOutput>, String> {
        let events = input_events(input, &mut self.held_keys);
        self.stage
            .process_fastpath_input(&mut self.image, &events)
            .map_err(|e| e.to_string())
    }

    async fn handle_output(&mut self, output: ActiveStageOutput) -> Result<bool, String> {
        match output {
            ActiveStageOutput::ResponseFrame(frame) => self.transport.write(&frame).await?,
            ActiveStageOutput::GraphicsUpdate(_) => self.renderer.draw(&self.image)?,
            ActiveStageOutput::DeactivateAll => self.reactivate_desktop().await?,
            ActiveStageOutput::Terminate(_) => return Ok(false),
            _ => {}
        }
        Ok(true)
    }

    async fn reactivate_desktop(&mut self) -> Result<(), String> {
        let mut sequence = self.activation.create();
        while !sequence.state().is_terminal() {
            self.transport.advance_sequence(&mut sequence).await?;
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
        self.renderer.draw(&self.image)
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
    let width = viewport.client_width();
    let height = viewport.client_height();
    (width > 0 && height > 0).then(|| {
        (
            (width.clamp(200, 8192) as u16) & !1,
            height.clamp(200, 8192) as u16,
        )
    })
}
