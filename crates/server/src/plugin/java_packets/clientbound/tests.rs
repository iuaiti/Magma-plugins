#![forbid(unsafe_code)]
#![deny(clippy::all)]

use super::{decode, encode};
use crate::plugin::bindings::generated::pumpkin::plugin::java_packets as wit;
use calcite_protocol::Reader;
use wit::ClientboundPacket as P;

fn round_trip(packet: P) {
    let bytes = encode(&packet).unwrap_or_else(|e| panic!("{packet:?}: {e}"));
    let mut reader = Reader::new(&bytes);
    let decoded = decode(reader.varint().unwrap(), reader.rest());
    assert!(!matches!(decoded, P::Unknown), "{packet:?}");
    assert_eq!(encode(&decoded).unwrap(), bytes, "{packet:?}");
}

#[test]
fn representative_play_categories_round_trip() {
    let packets = [
        P::CDisguisedChatMessage(wit::CDisguisedChatMessage {
            message: "{text:'hello'}".into(),
            chat_type: 1,
            sender_name: "{text:'server'}".into(),
            target_name: Some("{text:'player'}".into()),
        }),
        P::CEntityAnimation(wit::CEntityAnimation {
            entity_id: 300,
            animation: 2,
        }),
        P::CBlockUpdate(wit::CBlockUpdate {
            location: (-33_554_432, -2048, 33_554_431),
            state_id: 123,
        }),
        P::CUpdateScore(wit::CUpdateScore {
            entity_name: "player".into(),
            objective_name: "kills".into(),
            value: 17,
            display_name: Some("{text:'Player'}".into()),
            number_format: Some("fixed:{text:'★'}".into()),
        }),
        P::COpenScreen(wit::COpenScreen {
            sync_id: 4,
            window_type: 17,
            window_title: "{text:'Chest'}".into(),
        }),
        P::CSoundEffect(wit::CSoundEffect {
            sound_event: "minecraft:entity.player.levelup".into(),
            sound_category: 0,
            position: (1.25, 64.0, -2.5),
            volume: 1.0,
            pitch: 0.8,
            seed: i64::MIN,
        }),
        P::CParticle(wit::CParticle {
            force_spawn: true,
            important: false,
            position: (1.0, 2.0, 3.0),
            offset: (0.25, 0.5, 0.75),
            max_speed: 0.2,
            particle_count: 4,
            particle_id: calcite_data::entry_id(
                "minecraft:particle_type",
                "minecraft:ambient_entity_effect",
            )
            .unwrap() as i32,
            data: vec![],
        }),
        P::CTitleText(wit::CTitleText {
            title: "{text:'Title'}".into(),
        }),
        P::CInitializeWorldBorder(wit::CInitializeWorldBorder {
            x: 1.0,
            z: -2.0,
            old_diameter: 100.0,
            new_diameter: 50.0,
            speed: 120,
            portal_teleport_boundary: 29999984,
            warning_blocks: 5,
            warning_time: 15,
        }),
        P::CKeepAlive(wit::CKeepAlive {
            keep_alive_id: i64::MAX,
        }),
    ];
    for packet in packets {
        round_trip(packet);
    }
}

#[test]
fn rejects_unknown_non_play_and_malformed_packets() {
    assert!(encode(&P::Unknown).is_err());
    assert!(encode(&P::ConfigCFinishConfig).is_err());
    assert!(matches!(decode(i32::MAX, &[]), P::Unknown));
    assert!(matches!(
        decode(calcite_data::packets::play::clientbound::KEEP_ALIVE, &[0]),
        P::Unknown
    ));
}
