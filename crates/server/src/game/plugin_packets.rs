#![forbid(unsafe_code)]

//! Packet events operate on unframed bodies (packet ID + payload), before compression.

use calcite_protocol::play::Serverbound;
use calcite_protocol::{MAX_FRAME_BODY, PacketWriter, Reader};
use wasmtime::component::Val;

use super::Game;
use crate::log;
use crate::messages::ConnectionId;
use crate::plugin::bindings::generated::pumpkin::plugin::{event::EventType, java_packets as java};
use crate::plugin::dynamic_event::PluginEvent;
use crate::plugin::java_packets::{clientbound, dynamic, serverbound};

impl Game {
    pub(super) fn dispatch_plugin_packet_received(
        &mut self,
        id: ConnectionId,
        native: &mut Serverbound,
        raw_packet: Option<&[u8]>,
    ) -> bool {
        // Packets already queued before the subscription became visible have no captured bytes.
        let Some(bytes) = raw_packet else {
            return false;
        };
        let Some(player) = self
            .player(id)
            .map(|player| self.player_snapshot_for(id, player))
        else {
            return false;
        };
        let mut reader = Reader::new(bytes);
        let Ok(packet_id) = reader.varint() else {
            return false;
        };
        let raw_payload = reader.rest().to_vec();
        let packet = serverbound::decode(packet_id, &raw_payload);
        let original_packet = dynamic::serverbound_to_val(&packet);
        let custom_payload = match &packet {
            java::ServerboundPacket::SCustomPayload(payload) => {
                Some((payload.channel.clone(), payload.data.clone()))
            }
            _ => None,
        };
        let mut event = PluginEvent::PacketReceived {
            player,
            packet_id,
            packet,
            raw_payload,
            custom_payload,
            cancelled: false,
        };
        self.dispatch_plugin_event(&mut event);
        match apply_received_result(bytes, &original_packet, event, native) {
            Ok(cancelled) => cancelled,
            Err(error) => {
                log::warn(&format!(
                    "Discarding invalid plugin serverbound packet: {error}"
                ));
                true
            }
        }
    }

    pub(super) fn filter_plugin_outgoing_packet(
        &mut self,
        id: ConnectionId,
        bytes: Vec<u8>,
    ) -> Option<Vec<u8>> {
        if !self.plugin_has_event(EventType::PacketSentEvent) {
            return Some(bytes);
        }
        let Some(player) = self
            .player(id)
            .map(|player| self.player_snapshot_for(id, player))
        else {
            return Some(bytes);
        };
        let mut reader = Reader::new(&bytes);
        let Ok(packet_id) = reader.varint() else {
            return Some(bytes);
        };
        let raw_payload = reader.rest().to_vec();
        let packet = clientbound::decode(packet_id, &raw_payload);
        let original_packet = dynamic::clientbound_to_val(&packet);
        let custom_payload = match &packet {
            java::ClientboundPacket::CCustomPayload(payload) => {
                Some((payload.channel.clone(), payload.data.clone()))
            }
            _ => None,
        };
        let mut event = PluginEvent::PacketSent {
            player,
            packet_id,
            packet,
            raw_payload,
            custom_payload,
            extra_packets: Vec::new(),
            cancelled: false,
        };
        // Includes synchronous host queries and action batches, for every target connection.
        crate::outbox::without_packet_events(|| self.dispatch_plugin_event(&mut event));
        let extra = match &event {
            PluginEvent::PacketSent { extra_packets, .. } => extra_packets.clone(),
            _ => Vec::new(),
        };
        let result = match apply_sent_result(bytes, &original_packet, event) {
            Ok(packet) => packet,
            Err(error) => {
                log::warn(&format!(
                    "Discarding invalid plugin clientbound packet: {error}"
                ));
                None
            }
        };
        if !extra.is_empty()
            && let Some(peer) = self.peers.get(&id)
        {
            for (extra_id, payload) in extra {
                match raw_body(extra_id, &payload) {
                    Ok(extra_bytes) => {
                        let _ = peer
                            .commands
                            .send(crate::messages::Command::BypassPacketEvents(Box::new(
                                crate::messages::Command::Send(extra_bytes),
                            )));
                    }
                    Err(error) => log::warn(&format!(
                        "Discarding invalid plugin extra clientbound packet: {error}"
                    )),
                }
            }
        }
        result
    }
}

fn raw_body(packet_id: i32, payload: &[u8]) -> Result<Vec<u8>, String> {
    if packet_id < 0 || payload.len() > MAX_FRAME_BODY {
        return Err("invalid packet ID or payload length".to_owned());
    }
    let mut writer = PacketWriter::new(packet_id);
    writer.bytes(payload);
    let bytes = writer.finish();
    if bytes.len() > MAX_FRAME_BODY {
        return Err("packet exceeds the frame limit".to_owned());
    }
    Ok(bytes)
}

fn apply_received_result(
    bytes: &[u8],
    original_packet: &Val,
    event: PluginEvent,
    native: &mut Serverbound,
) -> Result<bool, String> {
    let PluginEvent::PacketReceived {
        packet,
        packet_id,
        raw_payload,
        cancelled,
        ..
    } = event
    else {
        return Ok(false);
    };
    if cancelled {
        return Ok(true);
    }
    let mut reader = Reader::new(bytes);
    let original_id = reader.varint().map_err(|error| format!("{error:?}"))?;
    let replacement = if !matches!(packet, java::ServerboundPacket::Unknown)
        && dynamic::serverbound_to_val(&packet) != *original_packet
    {
        Some(serverbound::encode(&packet)?)
    } else if packet_id != original_id || raw_payload != reader.rest() {
        Some(raw_body(packet_id, &raw_payload)?)
    } else {
        None
    };
    if let Some(replacement) = replacement {
        *native = Serverbound::decode(&replacement).map_err(|error| error.java_message())?;
    }
    Ok(false)
}

fn apply_sent_result(
    bytes: Vec<u8>,
    original_packet: &Val,
    event: PluginEvent,
) -> Result<Option<Vec<u8>>, String> {
    let PluginEvent::PacketSent {
        packet,
        packet_id,
        raw_payload,
        cancelled,
        ..
    } = event
    else {
        return Ok(Some(bytes));
    };
    if cancelled {
        return Ok(None);
    }
    if !matches!(packet, java::ClientboundPacket::Unknown)
        && dynamic::clientbound_to_val(&packet) != *original_packet
    {
        return clientbound::encode(&packet).map(Some);
    }
    let mut reader = Reader::new(&bytes);
    let original_id = reader.varint().map_err(|error| format!("{error:?}"))?;
    if packet_id != original_id || raw_payload != reader.rest() {
        return raw_body(packet_id, &raw_payload).map(Some);
    }
    Ok(Some(bytes))
}

#[cfg(test)]
mod tests;
