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
                "minecraft:happy_villager",
            )
            .unwrap() as i32,
            data: vec![],
        }),
        P::CSpawnEntity(wit::CSpawnEntity {
            entity_id: 42,
            entity_uuid: wit::Uuid::from_u128(1),
            r_type: 2,
            position: (12.5, 64.0, -8.25),
            velocity: "[0.25,0.0,-0.5]".into(),
            pitch: 16,
            yaw: 32,
            head_yaw: 48,
            data: 7,
        }),
        P::CSetEntityMetadata(wit::CSetEntityMetadata {
            entity_id: 42,
            metadata: vec![0, 0, 7, 255],
        }),
        P::CEntityVelocity(wit::CEntityVelocity {
            entity_id: 42,
            velocity: "[0.25,0.0,-0.5]".into(),
        }),
        P::CTeleportEntity(wit::CTeleportEntity {
            entity_id: 42,
            position: (12.5, 64.0, -8.25),
            delta: (0.25, 0.0, -0.5),
            yaw: 45.0,
            pitch: -10.0,
            relatives: vec!["x".into(), "delta_z".into()],
            on_ground: true,
        }),
        P::CRemoveEntities(wit::CRemoveEntities {
            entity_ids: vec![42, 300],
        }),
        P::CPlayerInfoUpdate(wit::CPlayerInfoUpdate {
            actions: 1,
            players: vec![wit::Player {
                uuid: wit::Uuid::from_u128(2),
                actions: vec![wit::PlayerAction::AddPlayer(wit::PlayerActionAddPlayer {
                    name: "Alice".into(),
                    properties: vec![],
                })],
            }],
        }),
        P::CSetPlayerTeam(wit::CSetPlayerTeam {
            team_name: "red".into(),
            method: wit::TeamMethod::AddPlayers,
            parameters: None,
            players: vec!["Alice".into(), "Bob".into()],
        }),
        P::CSetContainerSlot(wit::CSetContainerSlot {
            window_id: 3,
            state_id: 12,
            slot: 5,
            slot_data: "{}".into(),
        }),
        P::CSetContainerContent(wit::CSetContainerContent {
            window_id: 3,
            state_id: 13,
            slot_data: vec!["{}".into(), "{}".into()],
            carried_item: "{}".into(),
        }),
        P::CActionBar(wit::CActionBar {
            action_bar: "{text:'Ready'}".into(),
        }),
        P::CTabList(wit::CTabList {
            header: "{text:'Players'}".into(),
            footer: "{text:'Online'}".into(),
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
fn entity_packets_match_native_wire_encoders() {
    let uuid = wit::Uuid::from_u128(1);
    assert_eq!(
        encode(&P::CSpawnEntity(wit::CSpawnEntity {
            entity_id: 42,
            entity_uuid: uuid,
            r_type: 2,
            position: (12.5, 64.0, -8.25),
            velocity: "[0.25,0.0,-0.5]".into(),
            pitch: 16,
            yaw: 32,
            head_yaw: 48,
            data: 7,
        }))
        .unwrap(),
        calcite_protocol::play::tracking::add_entity(&calcite_protocol::play::tracking::Spawned {
            id: 42,
            uuid: uuid.as_u128(),
            entity_type: 2,
            position: [12.5, 64.0, -8.25],
            movement: [0.25, 0.0, -0.5],
            x_rot: 16,
            y_rot: 32,
            head: 48,
            data: 7,
        })
    );
    assert_eq!(
        encode(&P::CActionBar(wit::CActionBar {
            action_bar: "\"Ready\"".into()
        }))
        .unwrap(),
        calcite_protocol::play::set_action_bar_text(&calcite_nbt::Tag::String("Ready".into()))
    );
    assert_eq!(
        encode(&P::CTabList(wit::CTabList {
            header: "\"Players\"".into(),
            footer: "\"Online\"".into(),
        }))
        .unwrap(),
        calcite_protocol::play::tab_list(
            &calcite_nbt::Tag::String("Players".into()),
            &calcite_nbt::Tag::String("Online".into()),
        )
    );
    assert_eq!(
        encode(&P::CRemoveEntities(wit::CRemoveEntities {
            entity_ids: vec![42, 300]
        }))
        .unwrap(),
        calcite_protocol::play::tracking::remove_entities(&[42, 300])
    );
    assert_eq!(
        encode(&P::CTeleportEntity(wit::CTeleportEntity {
            entity_id: 42,
            position: (12.5, 64.0, -8.25),
            delta: (0.25, 0.0, -0.5),
            yaw: 45.0,
            pitch: -10.0,
            relatives: vec!["x".into(), "delta_z".into()],
            on_ground: true,
        }))
        .unwrap(),
        calcite_protocol::play::tracking::teleport_entity(
            42,
            [12.5, 64.0, -8.25],
            [0.25, 0.0, -0.5],
            [45.0, -10.0],
            129,
            true,
        )
    );
    assert_eq!(
        encode(&P::CSetContainerSlot(wit::CSetContainerSlot {
            window_id: 3,
            state_id: 12,
            slot: 5,
            slot_data: "{}".into(),
        }))
        .unwrap(),
        calcite_protocol::play::container::container_set_slot(3, 12, 5, &[0])
    );
    assert_eq!(
        encode(&P::CSetEntityMetadata(wit::CSetEntityMetadata {
            entity_id: 42,
            metadata: vec![0, 0, 7, 255],
        }))
        .unwrap(),
        calcite_protocol::play::entity::set_entity_data(
            42,
            &[(0, calcite_protocol::play::entity::DataValue::Byte(7))],
        )
    );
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
