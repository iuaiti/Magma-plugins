#![forbid(unsafe_code)]
#![deny(clippy::all)]

use super::*;
use crate::plugin::state::PlayerSnapshot;

fn player() -> PlayerSnapshot {
    PlayerSnapshot {
        conn_id: 1,
        uuid: 1,
        name: "Alice".to_owned(),
        op_level: 0,
        display_name: calcite_nbt::Tag::String("Alice".to_owned()),
    }
}

fn received(bytes: &[u8]) -> (PluginEvent, Val) {
    let mut reader = Reader::new(bytes);
    let packet_id = reader.varint().expect("ID");
    let raw_payload = reader.rest().to_vec();
    let packet = serverbound::decode(packet_id, &raw_payload);
    let original = dynamic::serverbound_to_val(&packet);
    (
        PluginEvent::PacketReceived {
            player: player(),
            packet_id,
            packet,
            raw_payload,
            custom_payload: None,
            cancelled: false,
        },
        original,
    )
}

fn sent(bytes: &[u8]) -> (PluginEvent, Val) {
    let mut reader = Reader::new(bytes);
    let packet_id = reader.varint().expect("ID");
    let raw_payload = reader.rest().to_vec();
    let packet = clientbound::decode(packet_id, &raw_payload);
    let original = dynamic::clientbound_to_val(&packet);
    (
        PluginEvent::PacketSent {
            player: player(),
            packet_id,
            packet,
            raw_payload,
            custom_payload: None,
            extra_packets: Vec::new(),
            cancelled: false,
        },
        original,
    )
}

#[test]
fn received_typed_has_priority_then_raw_and_cancellation() {
    let bytes = serverbound::encode(&java::ServerboundPacket::SKeepAlive(java::SKeepAlive {
        keep_alive_id: 1,
    }))
    .expect("encode");
    let mut native = Serverbound::decode(&bytes).expect("native");
    let (mut event, original) = received(&bytes);
    if let PluginEvent::PacketReceived {
        packet,
        raw_payload,
        ..
    } = &mut event
    {
        *packet = java::ServerboundPacket::SKeepAlive(java::SKeepAlive { keep_alive_id: 2 });
        *raw_payload = 3_i64.to_be_bytes().to_vec();
    }
    assert!(!apply_received_result(&bytes, &original, event, &mut native).expect("typed"));
    assert_eq!(native, Serverbound::KeepAlive(2));

    let (mut event, original) = received(&bytes);
    if let PluginEvent::PacketReceived { raw_payload, .. } = &mut event {
        *raw_payload = 4_i64.to_be_bytes().to_vec();
    }
    assert!(!apply_received_result(&bytes, &original, event, &mut native).expect("raw"));
    assert_eq!(native, Serverbound::KeepAlive(4));

    let (mut event, original) = received(&bytes);
    if let PluginEvent::PacketReceived {
        cancelled,
        raw_payload,
        ..
    } = &mut event
    {
        *cancelled = true;
        raw_payload.clear();
    }
    assert!(apply_received_result(&bytes, &original, event, &mut native).expect("cancelled"));
    assert_eq!(native, Serverbound::KeepAlive(4));

    let (mut event, original) = received(&bytes);
    if let PluginEvent::PacketReceived { raw_payload, .. } = &mut event {
        raw_payload.clear();
    }
    assert!(apply_received_result(&bytes, &original, event, &mut native).is_err());
    assert_eq!(native, Serverbound::KeepAlive(4));
}

#[test]
fn sent_typed_has_priority_raw_id_changes_and_cancellation() {
    let bytes = clientbound::encode(&java::ClientboundPacket::CKeepAlive(java::CKeepAlive {
        keep_alive_id: 1,
    }))
    .expect("encode");
    let (mut event, original) = sent(&bytes);
    if let PluginEvent::PacketSent {
        packet,
        raw_payload,
        ..
    } = &mut event
    {
        *packet = java::ClientboundPacket::CKeepAlive(java::CKeepAlive { keep_alive_id: 2 });
        *raw_payload = 3_i64.to_be_bytes().to_vec();
    }
    let expected = clientbound::encode(&java::ClientboundPacket::CKeepAlive(java::CKeepAlive {
        keep_alive_id: 2,
    }))
    .expect("encode");
    assert_eq!(
        apply_sent_result(bytes.clone(), &original, event).expect("typed"),
        Some(expected)
    );
    let (mut event, original) = sent(&bytes);
    if let PluginEvent::PacketSent {
        packet_id,
        raw_payload,
        ..
    } = &mut event
    {
        *packet_id = calcite_data::packets::play::clientbound::PONG_RESPONSE;
        *raw_payload = 4_i64.to_be_bytes().to_vec();
    }
    let expected = raw_body(
        calcite_data::packets::play::clientbound::PONG_RESPONSE,
        &4_i64.to_be_bytes(),
    )
    .expect("raw");
    assert_eq!(
        apply_sent_result(bytes.clone(), &original, event).expect("raw"),
        Some(expected)
    );
    let (mut event, original) = sent(&bytes);
    if let PluginEvent::PacketSent {
        cancelled,
        packet_id,
        ..
    } = &mut event
    {
        *cancelled = true;
        *packet_id = -1;
    }
    assert!(
        apply_sent_result(bytes, &original, event)
            .expect("cancelled")
            .is_none()
    );
}

#[test]
fn unchanged_unknown_and_typed_packets_keep_the_original_bytes() {
    // No native case for this ID; it remains available for raw multiversion handlers.
    let bytes = raw_body(i32::MAX, &[0xff, 0x00, 0x80]).expect("body");
    let (event, original) = sent(&bytes);
    assert_eq!(
        apply_sent_result(bytes.clone(), &original, event).expect("unknown"),
        Some(bytes)
    );
    let bytes = clientbound::encode(&java::ClientboundPacket::CKeepAlive(java::CKeepAlive {
        keep_alive_id: 9,
    }))
    .expect("encode");
    let pointer = bytes.as_ptr();
    let (event, original) = sent(&bytes);
    let unchanged = apply_sent_result(bytes, &original, event)
        .expect("unchanged")
        .expect("kept");
    assert_eq!(pointer, unchanged.as_ptr());
}

#[test]
fn custom_payload_brand_and_voice_mutations_are_bidirectional() {
    for channel in ["minecraft:brand", "voicechat:secret"] {
        let data = if channel == "minecraft:brand" {
            let mut data = Vec::new();
            calcite_protocol::write_utf(&mut data, "vanilla", 32_767).expect("brand");
            data
        } else {
            vec![1, 2, 3]
        };
        let bytes = serverbound::encode(&java::ServerboundPacket::SCustomPayload(
            java::SCustomPayload {
                channel: channel.to_owned(),
                data,
            },
        ))
        .expect("encode");
        let mut native = Serverbound::decode(&bytes).expect("native");
        let (mut event, original) = received(&bytes);
        if let PluginEvent::PacketReceived { packet, .. } = &mut event {
            *packet = java::ServerboundPacket::SCustomPayload(java::SCustomPayload {
                channel: "voicechat:changed".to_owned(),
                data: vec![4, 5],
            });
        }
        assert!(!apply_received_result(&bytes, &original, event, &mut native).expect("payload"));
        assert_eq!(
            native,
            Serverbound::CustomPayload(calcite_protocol::custom_payload::Payload::Custom {
                channel: "voicechat:changed".to_owned(),
                data: vec![4, 5]
            })
        );
    }
}

#[test]
fn invalid_raw_bounds_are_rejected_without_allocating() {
    assert!(raw_body(-1, &[]).is_err());
}
