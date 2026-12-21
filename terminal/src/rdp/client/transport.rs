use std::collections::VecDeque;
use std::pin::Pin;

use base64::Engine as _;
use base64::prelude::BASE64_STANDARD;
use futures::Stream;
use futures::StreamExt as _;
use ironrdp::core::WriteBuf;
use scopeguard::ScopeGuard;
use terrazzo::prelude::*;
use wasm_bindgen_futures::spawn_local;

use crate::frontend::remotes::Remote;
use crate::rdp::RdpConfigPtr;
use crate::rdp::api;
use crate::utils::ndjson::NdjsonBuffer;

/// RDP framing and TLS control over Terrazzo's streamed node relay.
pub(super) struct Transport {
    remote: Remote,
    id: String,
    stream: Pin<Box<dyn Stream<Item = Result<String, server_fn::ServerFnError>>>>,
    parser: NdjsonBuffer<api::Event>,
    events: VecDeque<api::Event>,
    bytes: Vec<u8>,
    certificate: XSignal<Option<String>>,
    _cleanup: ScopeGuard<(Remote, String), fn((Remote, String))>,
}

impl Transport {
    /// Opens a node TCP relay and subscribes to its output, closing it on drop.
    pub(super) async fn open(
        remote: Remote,
        config: &RdpConfigPtr,
        certificate: XSignal<Option<String>>,
    ) -> Result<Self, String> {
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
        let cleanup = scopeguard::guard(
            (remote.clone(), id.clone()),
            close_transport as fn((Remote, String)),
        );
        let stream = api::stream(remote.clone(), id.clone())
            .await
            .map_err(|e| e.to_string())?
            .into_inner();
        Ok(Self {
            remote,
            id,
            stream: Box::pin(stream),
            parser: NdjsonBuffer::default(),
            events: VecDeque::default(),
            bytes: Vec::new(),
            certificate,
            _cleanup: cleanup,
        })
    }

    /// Reads the next required PDU, advances the sequence, and sends its response.
    pub(super) async fn advance_sequence(
        &mut self,
        sequence: &mut dyn ironrdp::connector::Sequence,
    ) -> Result<(), String> {
        self.advance_sequence_with(sequence, Ok).await
    }

    /// Normalizes incoming reactivation PDUs before the connector decodes them.
    pub(super) async fn advance_sequence_with(
        &mut self,
        sequence: &mut dyn ironrdp::connector::Sequence,
        normalize: impl FnOnce(Vec<u8>) -> Result<Vec<u8>, String>,
    ) -> Result<(), String> {
        let frame = if let Some(hint) = sequence.next_pdu_hint() {
            normalize(self.read_pdu(hint).await?)?
        } else {
            Vec::new()
        };
        let mut output = WriteBuf::new();
        sequence
            .step(&frame, None, &mut output)
            .map_err(|e| e.to_string())?;
        self.write(output.filled()).await
    }

    /// Requests server-side TLS negotiation before any further RDP bytes are sent.
    pub(super) async fn upgrade_tls(&mut self) -> Result<(), String> {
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
        match self.next_transport_event().await? {
            api::Event::TlsReady => Ok(()),
            api::Event::Certificate { sha256 } => {
                self.certificate.set(Some(sha256));
                Err("Verify the RDP server certificate before connecting.".into())
            }
            api::Event::Error(error) => Err(error),
            _ => Err("RDP TLS upgrade failed".into()),
        }
    }

    /// Buffers input until a complete PDU matches the current IronRDP sequence hint.
    pub(super) async fn read_pdu(
        &mut self,
        hint: &dyn ironrdp::pdu::PduHint,
    ) -> Result<Vec<u8>, String> {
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
            self.receive_data_chunk().await?;
        }
    }

    /// Sends RDP bytes to the node, which writes them to the TCP/TLS socket.
    pub(super) async fn write(&self, bytes: &[u8]) -> Result<(), String> {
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

    /// Appends one decoded data event, or reports transport/certificate failures.
    async fn receive_data_chunk(&mut self) -> Result<(), String> {
        match self.next_transport_event().await? {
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

    /// Reads the next decoded event from the node's NDJSON output stream.
    async fn next_transport_event(&mut self) -> Result<api::Event, String> {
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
}

fn close_transport((remote, id): (Remote, String)) {
    spawn_local(async move {
        let _ = api::command(remote, id, api::TransportCommand::Close).await;
    });
}
