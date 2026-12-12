#![forbid(unsafe_code)]
#![deny(clippy::all)]

use crate::plugin::bindings::generated::pumpkin::plugin::uuid::Uuid;
use calcite_protocol::play;

use super::{
    NativeServerbound, PacketWriter, Reader, decode, encode, fields, java, packet_id, serverbound,
};
use java::ServerboundPacket as Packet;

fn decoded(body: &[u8]) -> Packet {
    let mut reader = Reader::new(body);
    decode(reader.varint().unwrap(), reader.rest())
}

fn round_trip(packet: &Packet) {
    let body = encode(packet).unwrap_or_else(|error| panic!("{packet:?}: {error}"));
    let native = NativeServerbound::decode(&body).unwrap();
    let projected = decoded(&body);
    assert!(!matches!(projected, Packet::Unknown), "{packet:?}");
    let rebuilt = encode(&projected).unwrap();
    assert_eq!(
        NativeServerbound::decode(&rebuilt).unwrap(),
        native,
        "{packet:?}"
    );
    assert_eq!(encode(&decoded(&rebuilt)).unwrap(), rebuilt, "{packet:?}");
    if !matches!(native, NativeServerbound::Ignored) {
        let mut reader = Reader::new(&body);
        assert_eq!(packet_id(&native), reader.varint().unwrap());
    }
}

#[test]
fn all_frozen_play_cases_encode_project_and_redecode_natively() {
    let uuid = || Uuid {
        high: 0x12345678_abcdef01,
        low: 0x23456789_abcdef01,
    };
    let packets = vec![
        Packet::SAttack(java::SAttack { entity_id: 300 }),
        Packet::SBlockEntityTagQuery(java::SBlockEntityTagQuery { transaction_id: 17, location: (-33_554_432, -2048, 33_554_431) }),
        Packet::SBundleItemSelected(java::SBundleItemSelected { slot_id: 8, selected_item_index: -1 }),
        Packet::SChangeDifficulty(java::SChangeDifficulty { difficulty: "hard".to_owned() }),
        Packet::SChangeGameMode(java::SChangeGameMode { game_mode: "spectator".to_owned() }),
        Packet::SChatAck(java::SChatAck { offset: 5 }),
        Packet::SChatCommand(java::SChatCommand { command: "say hello".to_owned() }),
        Packet::SChatCommandSigned(java::SChatCommandSigned { command: "say hello".to_owned(), timestamp: i64::MAX, salt: -1, argument_signatures: vec![java::ArgumentSignature { name: "message".to_owned(), signature: vec![0x42; 256] }], message_count: 7, acknowledged: vec![0x55, 0xaa, 0x0f], checksum: 255 }),
        Packet::SChatMessage(java::SChatMessage { message: "hello 😀".to_owned(), timestamp: 123, salt: 456, signature: Some(vec![0x37; 256]), message_count: 7, acknowledged: vec![1, 2, 3], checksum: 4 }),
        Packet::SChunkBatch(java::SChunkBatch { chunks_per_tick: 12.5 }),
        Packet::SClickSlot(java::SClickSlot { sync_id: 128, revision: 30, slot: -999, button: 255, mode: java::SlotActionType::QuickCraft, length_of_array: 1, array_of_changed_slots: vec![(36, "{id:'minecraft:stone',count:2,added:{'minecraft:custom_name':-123},removed:['minecraft:lore']}".to_owned())], carried_item: "{}".to_owned() }),
        Packet::SClientCommand(java::SClientCommand { action_id: 1 }),
        Packet::SClientInformationPlay(java::SClientInformationPlay { locale: "en_us".to_owned(), view_distance: 255, chat_mode: 2, chat_colors: true, skin_parts: 127, main_hand: 1, text_filtering: false, server_listing: true }),
        Packet::SClientTickEnd,
        Packet::SCloseContainer(java::SCloseContainer { window_id: 400 }),
        Packet::SCommandSuggestion(java::SCommandSuggestion { id: 400, command: "/help".to_owned() }),
        Packet::SConfigurationAcknowledged,
        Packet::SContainerButtonClick(java::SContainerButtonClick { window_id: 400, button_id: -1 }),
        Packet::SContainerSlotStateChanged(java::SContainerSlotStateChanged { slot_id: 15, container_id: 400, new_state: true }),
        Packet::SCookieResponse(java::SCookieResponse { key: "example:session".to_owned(), payload: Some(vec![0, 255, 42]) }),
        Packet::SCustomClickAction(java::SCustomClickAction { action_id: "example:action".to_owned(), payload: Some(vec![10, 0]) }),
        Packet::SCustomPayload(java::SCustomPayload { channel: "example:arbitrary/path".to_owned(), data: vec![0, 255, 37] }),
        Packet::SDebugSampleSubscription(java::SDebugSampleSubscription { sample_type: 0 }),
        Packet::SDebugSubscriptionRequest(java::SDebugSubscriptionRequest { sample_type: 0 }),
        Packet::SEditBook(java::SEditBook { slot: 0, pages: vec!["page one".to_owned(), "page two".to_owned()], title: Some("Title".to_owned()) }),
        Packet::SEntityTagQuery(java::SEntityTagQuery { transaction_id: 15, entity_id: 300 }),
        Packet::SInteract(java::SInteract { entity_id: 300, r_type: 2, target_position: Some((0.25, -0.5, 12.0)), hand: Some(1), sneaking: true }),
        Packet::SJigsawGenerate(java::SJigsawGenerate { pos: (-9, 64, 19), levels: 7, keep_jigsaws: true }),
        Packet::SKeepAlive(java::SKeepAlive { keep_alive_id: i64::MIN }),
        Packet::SLockDifficulty(java::SLockDifficulty { locked: true }),
        Packet::SMoveVehicle(java::SMoveVehicle { x: 1.5, y: -64.25, z: 30_000_000.0, yaw: 12.5, pitch: -90.0, on_ground: true }),
        Packet::SPaddleBoat(java::SPaddleBoat { left_paddle: true, right_paddle: false }),
        Packet::SPickItemFromBlock(java::SPickItemFromBlock { pos: (12, 64, -13), include_data: true }),
        Packet::SPickItemFromEntity(java::SPickItemFromEntity { id: 300, include_data: false }),
        Packet::SPlayPingRequest(java::SPlayPingRequest { payload: i64::MAX }),
        Packet::SPlaceRecipe(java::SPlaceRecipe { container_id: 255, recipe_display_id: 600, use_max_items: true }),
        Packet::SPlayerAbilities(java::SPlayerAbilities { flags: 0x82, fly_speed: None, walk_speed: None }),
        Packet::SPlayerAction(java::SPlayerAction { status: 9, position: (-1, -64, 1), face: 5, sequence: 999 }),
        Packet::SPlayerCommand(java::SPlayerCommand { entity_id: 300, action: java::Action::StartFlyingElytra, jump_boost: 6 }),
        Packet::SSetPlayerGround(java::SSetPlayerGround { on_ground: true }),
        Packet::SPlayerInput(java::SPlayerInput { input: 0xff }),
        Packet::SPlayerLoaded,
        Packet::SPlayerPosition(java::SPlayerPosition { position: (0.125, -64.25, 30_000_000.0), collision: 3 }),
        Packet::SPlayerPositionRotation(java::SPlayerPositionRotation { position: (-1.0, 64.0, 1.0), yaw: 45.0, pitch: -20.0, collision: 3 }),
        Packet::SPlayerRotation(java::SPlayerRotation { yaw: 180.0, pitch: -90.0, ground: false }),
        Packet::SPlayerSession(java::SPlayerSession { session_id: uuid(), expires_at: i64::MAX, public_key: signing_key(), key_signature: vec![0xaa; 256] }),
        Packet::SPlayPong(java::SPlayPong { id: i32::MIN }),
        Packet::SRecipeBookChangeSettings(java::SRecipeBookChangeSettings { book_type: 3, is_open: true, is_filtering: false }),
        Packet::SRecipeBookSeenRecipe(java::SRecipeBookSeenRecipe { recipe_display_id: -1 }),
        Packet::SRenameItem(java::SRenameItem { item_name: "renamed".to_owned() }),
        Packet::SPlayResourcePack(java::SPlayResourcePack { uuid: uuid(), result: 7 }),
        Packet::SSeenAdvancement(java::SSeenAdvancement::OpenTab("minecraft:story/root".to_owned())),
        Packet::SSelectTrade(java::SSelectTrade { selected_slot: 4 }),
        Packet::SSetBeacon(java::SSetBeacon { primary_effect: Some(1), secondary_effect: None }),
        Packet::SSetCommandBlock(java::SSetCommandBlock { pos: (1, 64, 3), command: "say hello".to_owned(), mode: 2, flags: 0x87 }),
        Packet::SSetCommandMinecart(java::SSetCommandMinecart { entity_id: 300, command: "say hello".to_owned(), track_output: true }),
        Packet::SSetCreativeSlot(java::SSetCreativeSlot { slot: 36, clicked_item: "{id:'minecraft:stone',count:2,components:{'minecraft:custom_name':{text:'hello'}}}".to_owned() }),
        Packet::SSetGameRule(java::SSetGameRule { entries: vec![java::GameRuleEntry { game_rule_key: "minecraft:keep_inventory".to_owned(), value: "true".to_owned() }] }),
        Packet::SSetHeldItem(java::SSetHeldItem { slot: -1 }),
        Packet::SSetJigsawBlock(java::SSetJigsawBlock { pos: (1, 64, -2), name: "example:start".to_owned(), target: "example:end".to_owned(), pool: "minecraft:empty".to_owned(), final_state: "minecraft:air".to_owned(), joint: "rollable".to_owned(), selection_priority: 6, placement_priority: -6 }),
        Packet::SSetStructureBlock(java::SSetStructureBlock { location: (1, 64, -2), action: 1, mode: 2, name: "example:test".to_owned(), offset_x: (-48i8) as u8, offset_y: 0, offset_z: 48, size_x: 48, size_y: 1, size_z: 3, mirror: 2, rotation: 3, metadata: "metadata".to_owned(), integrity: 0.75, seed: i64::MIN, flags: 0x8f }),
        Packet::SSetTestBlock(java::SSetTestBlock { position: (1, 64, 2), mode: java::TestBlockMode::Accept, message: "accepted".to_owned() }),
        Packet::SSpectateEntity(java::SSpectateEntity { target: 301 }),
        Packet::STeleportToEntity(java::STeleportToEntity { target: uuid() }),
        Packet::STestInstanceBlockAction(java::STestInstanceBlockAction { pos: (1, 64, -2), action: java::TestInstanceBlockAction::Run, data: java::TestInstanceBlockData { test: Some("example:test".to_owned()), size: java::VarIntVector3 { x: 3, y: 4, z: 5 }, rotation: "counterclockwise_90".to_owned(), ignore_entities: true, status: java::TestInstanceBlockStatus::Success, error_message: Some("'diagnostic'".to_owned()) } }),
        Packet::SUpdateSign(java::SUpdateSign { location: (-1, 64, 1), is_front_text: true, line_1: "one".to_owned(), line_2: "two".to_owned(), line_3: "three".to_owned(), line_4: "four".to_owned() }),
        Packet::SUseItem(java::SUseItem { hand: 1, sequence: 900, yaw: 45.0, pitch: -20.0 }),
        Packet::SUseItemOn(java::SUseItemOn { hand: 1, position: (-1, 64, 1), face: 5, cursor_pos: (0.125, 0.5, 1.0), inside_block: true, is_against_world_border: true, sequence: 900 }),
    ];
    assert_eq!(packets.len(), 68);
    for packet in &packets {
        round_trip(packet);
    }
    for packet in [
        Packet::SSeenAdvancement(java::SSeenAdvancement::CloseTab),
        Packet::SCookieResponse(java::SCookieResponse {
            key: "example:absent".to_owned(),
            payload: None,
        }),
        Packet::SCustomClickAction(java::SCustomClickAction {
            action_id: "example:absent".to_owned(),
            payload: None,
        }),
        Packet::SSetCreativeSlot(java::SSetCreativeSlot {
            slot: -1,
            clicked_item: "{}".to_owned(),
        }),
        Packet::SEditBook(java::SEditBook {
            slot: 0,
            pages: vec![],
            title: None,
        }),
        Packet::SChatMessage(java::SChatMessage {
            message: String::new(),
            timestamp: 0,
            salt: 0,
            signature: None,
            message_count: 0,
            acknowledged: vec![0; 3],
            checksum: 0,
        }),
    ] {
        round_trip(&packet);
    }
}

fn signing_key() -> Vec<u8> {
    // A deterministic 512-bit modulus suffices to test the public-key wire codec (no private key).
    let mut modulus = [0xff; 64];
    modulus[63] = 0x43;
    let modulus = rsa::BoxedUint::from_be_slice(&modulus, 512).unwrap();
    let exponent = rsa::BoxedUint::from_be_slice(&[1, 0, 1], 24).unwrap();
    let key = rsa::PublicKey::new_with_size_limits(modulus, exponent, 512..=4096).unwrap();
    play::encoded_key(&key)
}

#[test]
fn custom_channels_keep_brand_and_mod_list_bytes() {
    let mut brand = Vec::new();
    calcite_protocol::write_utf(&mut brand, "custom brand 😀", 32767).unwrap();
    for (channel, data) in [
        ("minecraft:brand", brand),
        ("minecraft:mod_list", vec![0]),
        ("voicechat:request_secret", vec![0, 255, 1]),
    ] {
        let packet = Packet::SCustomPayload(java::SCustomPayload {
            channel: channel.to_owned(),
            data: data.clone(),
        });
        let body = encode(&packet).unwrap();
        let Packet::SCustomPayload(value) = decoded(&body) else {
            panic!("missing custom payload");
        };
        assert_eq!(value.channel, channel);
        assert_eq!(value.data, data);
        assert_eq!(encode(&Packet::SCustomPayload(value)).unwrap(), body);
    }
}

#[test]
fn raw_only_and_default_fields_are_never_invented() {
    let info = calcite_protocol::configuration::ClientInformation {
        language: "en_us".to_owned(),
        view_distance: 12,
        chat_visibility: 0,
        chat_colors: true,
        model_customisation: 127,
        main_hand: 1,
        text_filtering: false,
        allows_listing: true,
        particle_status: 2,
    };
    let configuration = calcite_protocol::configuration::client_information(&info).unwrap();
    let mut r = Reader::new(&configuration);
    r.varint().unwrap();
    assert!(matches!(
        decode(serverbound::CLIENT_INFORMATION, r.rest()),
        Packet::Unknown
    ));
    for flags in [2, 3, 255] {
        assert!(matches!(
            decode(serverbound::MOVE_PLAYER_STATUS_ONLY, &[flags]),
            Packet::Unknown
        ));
        let body = PacketWriter::new(serverbound::MOVE_PLAYER_ROT)
            .f32(1.0)
            .f32(2.0)
            .u8(flags)
            .finish();
        assert!(matches!(decoded(&body), Packet::Unknown));
    }
    for subscriptions in [vec![], vec![0, 0]] {
        assert!(matches!(
            decoded(&play::debug_subscription_request(&subscriptions)),
            Packet::Unknown
        ));
    }
    assert!(matches!(decode(serverbound::PUNCH, &[]), Packet::Unknown));
    let teleport = PacketWriter::new(serverbound::ACCEPT_TELEPORTATION)
        .varint(1)
        .f64(0.0)
        .f64(0.0)
        .f64(0.0)
        .f32(0.0)
        .f32(0.0)
        .finish();
    assert!(matches!(decoded(&teleport), Packet::Unknown));
    let recipe = play::place_recipe(256, 1, false);
    assert!(matches!(decoded(&recipe), Packet::Unknown));
    let sign = play::sign_update([0, 64, 0], &["", "", "", ""], 2);
    assert!(matches!(decoded(&sign), Packet::Unknown));
}

#[test]
fn malformed_and_non_play_values_fail_closed() {
    assert!(matches!(decode(-1, &[]), Packet::Unknown));
    assert!(matches!(decode(i32::MAX, &[]), Packet::Unknown));
    assert!(matches!(
        decode(serverbound::KEEP_ALIVE, &[0; 7]),
        Packet::Unknown
    ));
    assert!(matches!(
        decode(serverbound::CLIENT_TICK_END, &[0]),
        Packet::Unknown
    ));
    assert!(matches!(
        decode(serverbound::RENAME_ITEM, &[1, 255]),
        Packet::Unknown
    ));
    assert!(encode(&Packet::Unknown).unwrap_err().contains("Unknown"));
    assert!(
        encode(&Packet::StatusSStatusRequest)
            .unwrap_err()
            .contains("non-Play")
    );
    assert!(
        encode(&Packet::SChatMessage(java::SChatMessage {
            message: "hello".to_owned(),
            timestamp: 0,
            salt: 0,
            signature: Some(vec![0; 255]),
            message_count: 0,
            acknowledged: vec![0; 3],
            checksum: 0
        }))
        .is_err()
    );
    assert!(
        encode(&Packet::SPlayerAbilities(java::SPlayerAbilities {
            flags: 2,
            fly_speed: Some(0.05),
            walk_speed: None
        }))
        .is_err()
    );
    assert!(
        encode(&Packet::SPlayerCommand(java::SPlayerCommand {
            entity_id: 1,
            action: java::Action::StartSneaking,
            jump_boost: 0
        }))
        .is_err()
    );
    assert!(
        encode(&Packet::SInteract(java::SInteract {
            entity_id: 1,
            r_type: 0,
            target_position: None,
            hand: Some(0),
            sneaking: false
        }))
        .is_err()
    );
    assert!(encode(&Packet::SSetHeldItem(java::SSetHeldItem { slot: 32768 })).is_err());
    assert!(
        encode(&Packet::SCustomClickAction(java::SCustomClickAction {
            action_id: "example:action".to_owned(),
            payload: Some(vec![10, 0, 0])
        }))
        .is_err()
    );
    let invalid_click = PacketWriter::new(serverbound::CUSTOM_CLICK_ACTION)
        .utf("example:action", 32767)
        .unwrap()
        .varint(3)
        .bytes(&[10, 0, 0])
        .finish();
    assert!(matches!(decoded(&invalid_click), Packet::Unknown));
}

#[test]
fn native_id_mapping_preserves_collapsed_and_movement_variants() {
    assert_eq!(packet_id(&NativeServerbound::Ignored), -1);
    assert_eq!(
        packet_id(&NativeServerbound::UnreadCommandSuggestion),
        serverbound::COMMAND_SUGGESTION
    );
    assert_eq!(
        packet_id(&NativeServerbound::CookieResponse),
        serverbound::COOKIE_RESPONSE
    );
    assert_eq!(packet_id(&NativeServerbound::Punch), serverbound::PUNCH);
    for (position, rotation, expected) in [
        (None, None, serverbound::MOVE_PLAYER_STATUS_ONLY),
        (Some([0.0; 3]), None, serverbound::MOVE_PLAYER_POS),
        (None, Some([0.0; 2]), serverbound::MOVE_PLAYER_ROT),
        (
            Some([0.0; 3]),
            Some([0.0; 2]),
            serverbound::MOVE_PLAYER_POS_ROT,
        ),
    ] {
        assert_eq!(
            packet_id(&NativeServerbound::MovePlayer(play::MovePlayer {
                position,
                rotation,
                on_ground: true,
                horizontal_collision: true
            })),
            expected
        );
    }
    assert!(fields::write_creative_item("{id:'minecraft:stone',count:1}").is_ok());
}
