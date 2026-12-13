#![forbid(unsafe_code)]
#![deny(clippy::all)]

use calcite_protocol::{DecodeError, Reader};

use super::fields::*;
use super::{java, serverbound};
use java::ServerboundPacket as Packet;

pub(super) fn read(id: i32, r: &mut Reader<'_>) -> Result<Packet, DecodeError> {
    Ok(match id {
        serverbound::ATTACK => Packet::SAttack(java::SAttack {
            entity_id: r.varint()?,
        }),
        serverbound::BLOCK_ENTITY_TAG_QUERY => {
            Packet::SBlockEntityTagQuery(java::SBlockEntityTagQuery {
                transaction_id: r.varint()?,
                location: position(r)?,
            })
        }
        serverbound::BUNDLE_ITEM_SELECTED => {
            Packet::SBundleItemSelected(java::SBundleItemSelected {
                slot_id: r.varint()?,
                selected_item_index: r.varint()?,
            })
        }
        serverbound::CHANGE_DIFFICULTY => Packet::SChangeDifficulty(java::SChangeDifficulty {
            difficulty: named(r, &["peaceful", "easy", "normal", "hard"])?,
        }),
        serverbound::CHANGE_GAME_MODE => Packet::SChangeGameMode(java::SChangeGameMode {
            game_mode: named(r, &["survival", "creative", "adventure", "spectator"])?,
        }),
        serverbound::CHAT_ACK => Packet::SChatAck(java::SChatAck {
            offset: r.varint()?,
        }),
        serverbound::CHAT_COMMAND => Packet::SChatCommand(java::SChatCommand {
            command: text(r, MAX_STRING)?,
        }),
        serverbound::CHAT_COMMAND_SIGNED => {
            let command = text(r, MAX_STRING)?;
            let timestamp = r.i64()?;
            let salt = r.i64()?;
            let mut argument_signatures = Vec::new();
            for _ in 0..r.length(8)? {
                argument_signatures.push(java::ArgumentSignature {
                    name: text(r, 16)?,
                    signature: r.bytes(256)?.to_vec(),
                });
            }
            Packet::SChatCommandSigned(java::SChatCommandSigned {
                command,
                timestamp,
                salt,
                argument_signatures,
                message_count: r.varint()?,
                acknowledged: r.bytes(3)?.to_vec(),
                checksum: r.u8()?,
            })
        }
        serverbound::CHAT => Packet::SChatMessage(java::SChatMessage {
            message: text(r, 256)?,
            timestamp: r.i64()?,
            salt: r.i64()?,
            signature: if boolean(r)? {
                Some(r.bytes(256)?.to_vec())
            } else {
                None
            },
            message_count: r.varint()?,
            acknowledged: r.bytes(3)?.to_vec(),
            checksum: r.u8()?,
        }),
        serverbound::CHUNK_BATCH_RECEIVED => Packet::SChunkBatch(java::SChunkBatch {
            chunks_per_tick: r.f32()?,
        }),
        serverbound::CONTAINER_CLICK => {
            let sync_id = r.varint()?;
            let revision = r.varint()?;
            let slot = i32::from(r.u16()? as i16);
            let button = r.u8()?;
            let mode = match r.varint()? {
                0 => java::SlotActionType::Pickup,
                1 => java::SlotActionType::QuickMove,
                2 => java::SlotActionType::Swap,
                3 => java::SlotActionType::Clone,
                4 => java::SlotActionType::Throw,
                5 => java::SlotActionType::QuickCraft,
                6 => java::SlotActionType::PickupAll,
                _ => return Err(DecodeError::BadEnum),
            };
            let length_of_array = r.length(128)?;
            let mut array_of_changed_slots = Vec::new();
            for _ in 0..length_of_array {
                array_of_changed_slots.push((i32::from(r.u16()? as i16), hashed_item(r)?));
            }
            Packet::SClickSlot(java::SClickSlot {
                sync_id,
                revision,
                slot,
                button,
                mode,
                length_of_array: length_of_array as i32,
                array_of_changed_slots,
                carried_item: hashed_item(r)?,
            })
        }
        serverbound::CLIENT_COMMAND => Packet::SClientCommand(java::SClientCommand {
            action_id: r.varint()?,
        }),
        serverbound::CLIENT_INFORMATION => {
            let information = java::SClientInformationPlay {
                locale: text(r, 16)?,
                view_distance: r.u8()?,
                chat_mode: r.varint()?,
                chat_colors: boolean(r)?,
                skin_parts: r.u8()?,
                main_hand: r.varint()?,
                text_filtering: boolean(r)?,
                server_listing: boolean(r)?,
            };
            // v0.1 has no particle-status: only the vanilla "all" default is representable.
            if r.varint()? != 0 {
                return Err(DecodeError::Rejected);
            }
            Packet::SClientInformationPlay(information)
        }
        serverbound::CLIENT_TICK_END => Packet::SClientTickEnd,
        serverbound::CONTAINER_CLOSE => Packet::SCloseContainer(java::SCloseContainer {
            window_id: r.varint()?,
        }),
        serverbound::COMMAND_SUGGESTION => Packet::SCommandSuggestion(java::SCommandSuggestion {
            id: r.varint()?,
            command: text(r, 32500)?,
        }),
        serverbound::CONFIGURATION_ACKNOWLEDGED => Packet::SConfigurationAcknowledged,
        serverbound::CONTAINER_BUTTON_CLICK => {
            Packet::SContainerButtonClick(java::SContainerButtonClick {
                window_id: r.varint()?,
                button_id: r.varint()?,
            })
        }
        serverbound::CONTAINER_SLOT_STATE_CHANGED => {
            Packet::SContainerSlotStateChanged(java::SContainerSlotStateChanged {
                slot_id: r.varint()?,
                container_id: r.varint()?,
                new_state: boolean(r)?,
            })
        }
        serverbound::COOKIE_RESPONSE => Packet::SCookieResponse(java::SCookieResponse {
            key: identifier(r)?,
            payload: if boolean(r)? {
                Some(r.byte_array(5120)?.to_vec())
            } else {
                None
            },
        }),
        serverbound::CUSTOM_CLICK_ACTION => {
            let action_id = identifier(r)?;
            // The 26.4 optional NBT is a length-delimited ANY_TAG (TAG_End means absent).
            let payload = r.byte_array(65536)?.to_vec();
            let (_, size) = calcite_nbt::read_any_prefix(
                &payload,
                &mut calcite_nbt::Accounter::with_max_depth(32768, 16),
            )
            .map_err(|_| DecodeError::BadNbt)?;
            if size != payload.len() {
                return Err(DecodeError::Rejected);
            }
            let payload = if payload == [0] { None } else { Some(payload) };
            Packet::SCustomClickAction(java::SCustomClickAction { action_id, payload })
        }
        serverbound::CUSTOM_PAYLOAD => Packet::SCustomPayload(java::SCustomPayload {
            channel: identifier(r)?,
            data: r.rest().to_vec(),
        }),
        serverbound::DEBUG_SUBSCRIPTION_REQUEST => {
            // Both frozen debug records alias this packet; the newer name is canonical.
            if r.varint()? != 1 {
                return Err(DecodeError::Rejected);
            }
            Packet::SDebugSubscriptionRequest(java::SDebugSubscriptionRequest {
                sample_type: r.varint()?,
            })
        }
        serverbound::EDIT_BOOK => {
            let slot = r.varint()?;
            let mut pages = Vec::new();
            for _ in 0..r.length(100)? {
                pages.push(text(r, 1024)?);
            }
            Packet::SEditBook(java::SEditBook {
                slot,
                pages,
                title: if boolean(r)? {
                    Some(text(r, 32)?)
                } else {
                    None
                },
            })
        }
        serverbound::ENTITY_TAG_QUERY => Packet::SEntityTagQuery(java::SEntityTagQuery {
            transaction_id: r.varint()?,
            entity_id: r.varint()?,
        }),
        serverbound::INTERACT => Packet::SInteract(java::SInteract {
            entity_id: r.varint()?,
            r_type: 2,
            hand: Some(r.varint()?),
            target_position: Some(lp_vec3(r)?),
            sneaking: boolean(r)?,
        }),
        serverbound::JIGSAW_GENERATE => Packet::SJigsawGenerate(java::SJigsawGenerate {
            pos: position(r)?,
            levels: r.varint()?,
            keep_jigsaws: boolean(r)?,
        }),
        serverbound::KEEP_ALIVE => Packet::SKeepAlive(java::SKeepAlive {
            keep_alive_id: r.i64()?,
        }),
        serverbound::LOCK_DIFFICULTY => Packet::SLockDifficulty(java::SLockDifficulty {
            locked: boolean(r)?,
        }),
        serverbound::MOVE_VEHICLE => Packet::SMoveVehicle(java::SMoveVehicle {
            x: r.f64()?,
            y: r.f64()?,
            z: r.f64()?,
            yaw: r.f32()?,
            pitch: r.f32()?,
            on_ground: boolean(r)?,
        }),
        serverbound::PADDLE_BOAT => Packet::SPaddleBoat(java::SPaddleBoat {
            left_paddle: boolean(r)?,
            right_paddle: boolean(r)?,
        }),
        serverbound::PICK_ITEM_FROM_BLOCK => Packet::SPickItemFromBlock(java::SPickItemFromBlock {
            pos: position(r)?,
            include_data: boolean(r)?,
        }),
        serverbound::PICK_ITEM_FROM_ENTITY => {
            Packet::SPickItemFromEntity(java::SPickItemFromEntity {
                id: r.varint()?,
                include_data: boolean(r)?,
            })
        }
        serverbound::PING_REQUEST => {
            Packet::SPlayPingRequest(java::SPlayPingRequest { payload: r.i64()? })
        }
        serverbound::PLACE_RECIPE => Packet::SPlaceRecipe(java::SPlaceRecipe {
            container_id: u8::try_from(r.varint()?).map_err(|_| DecodeError::Rejected)?,
            recipe_display_id: r.varint()?,
            use_max_items: boolean(r)?,
        }),
        serverbound::PLAYER_ABILITIES => Packet::SPlayerAbilities(java::SPlayerAbilities {
            flags: r.u8()?,
            fly_speed: None,
            walk_speed: None,
        }),
        serverbound::PLAYER_ACTION => Packet::SPlayerAction(java::SPlayerAction {
            status: r.varint()?,
            position: position(r)?,
            face: r.u8()?,
            sequence: r.varint()?,
        }),
        serverbound::PLAYER_COMMAND => {
            let entity_id = r.varint()?;
            let action = match r.varint()? {
                0 => java::Action::LeaveBed,
                1 => java::Action::StartSprinting,
                2 => java::Action::StopSprinting,
                3 => java::Action::StartHorseJump,
                4 => java::Action::StopHorseJump,
                5 => java::Action::OpenVehicleInventory,
                6 => java::Action::StartFlyingElytra,
                _ => return Err(DecodeError::BadEnum),
            };
            Packet::SPlayerCommand(java::SPlayerCommand {
                entity_id,
                action,
                jump_boost: r.varint()?,
            })
        }
        serverbound::MOVE_PLAYER_STATUS_ONLY => Packet::SSetPlayerGround(java::SSetPlayerGround {
            on_ground: boolean(r)?,
        }),
        serverbound::PLAYER_INPUT => Packet::SPlayerInput(java::SPlayerInput { input: r.u8()? }),
        serverbound::PLAYER_LOADED => Packet::SPlayerLoaded,
        serverbound::MOVE_PLAYER_POS => Packet::SPlayerPosition(java::SPlayerPosition {
            position: vec3(r)?,
            collision: r.u8()?,
        }),
        serverbound::MOVE_PLAYER_POS_ROT => {
            Packet::SPlayerPositionRotation(java::SPlayerPositionRotation {
                position: vec3(r)?,
                yaw: r.f32()?,
                pitch: r.f32()?,
                collision: r.u8()?,
            })
        }
        serverbound::MOVE_PLAYER_ROT => Packet::SPlayerRotation(java::SPlayerRotation {
            yaw: r.f32()?,
            pitch: r.f32()?,
            ground: boolean(r)?,
        }),
        serverbound::CHAT_SESSION_UPDATE => Packet::SPlayerSession(java::SPlayerSession {
            session_id: uuid(r)?,
            expires_at: r.i64()?,
            public_key: r.byte_array(512)?.to_vec(),
            key_signature: r.byte_array(4096)?.to_vec(),
        }),
        serverbound::PONG => Packet::SPlayPong(java::SPlayPong { id: r.i32()? }),
        serverbound::RECIPE_BOOK_CHANGE_SETTINGS => {
            Packet::SRecipeBookChangeSettings(java::SRecipeBookChangeSettings {
                book_type: r.varint()?,
                is_open: boolean(r)?,
                is_filtering: boolean(r)?,
            })
        }
        serverbound::RECIPE_BOOK_SEEN_RECIPE => {
            Packet::SRecipeBookSeenRecipe(java::SRecipeBookSeenRecipe {
                recipe_display_id: r.varint()?,
            })
        }
        serverbound::RENAME_ITEM => Packet::SRenameItem(java::SRenameItem {
            item_name: text(r, MAX_STRING)?,
        }),
        serverbound::RESOURCE_PACK => Packet::SPlayResourcePack(java::SPlayResourcePack {
            uuid: uuid(r)?,
            result: r.varint()?,
        }),
        serverbound::SEEN_ADVANCEMENTS => Packet::SSeenAdvancement(match r.varint()? {
            0 => java::SSeenAdvancement::OpenTab(identifier(r)?),
            1 => java::SSeenAdvancement::CloseTab,
            _ => return Err(DecodeError::BadEnum),
        }),
        serverbound::SELECT_TRADE => Packet::SSelectTrade(java::SSelectTrade {
            selected_slot: r.varint()?,
        }),
        serverbound::SET_BEACON => Packet::SSetBeacon(java::SSetBeacon {
            primary_effect: optional_id(r)?,
            secondary_effect: optional_id(r)?,
        }),
        serverbound::SET_COMMAND_BLOCK => Packet::SSetCommandBlock(java::SSetCommandBlock {
            pos: position(r)?,
            command: text(r, MAX_STRING)?,
            mode: r.varint()?,
            flags: r.u8()?,
        }),
        serverbound::SET_COMMAND_MINECART => {
            Packet::SSetCommandMinecart(java::SSetCommandMinecart {
                entity_id: r.varint()?,
                command: text(r, MAX_STRING)?,
                track_output: boolean(r)?,
            })
        }
        serverbound::SET_CREATIVE_MODE_SLOT => Packet::SSetCreativeSlot(java::SSetCreativeSlot {
            slot: i32::from(r.u16()? as i16),
            clicked_item: creative_item(r.rest())?,
        }),
        serverbound::SET_GAME_RULE => {
            let mut entries = Vec::new();
            for _ in 0..r.length(r.remaining())? {
                entries.push(java::GameRuleEntry {
                    game_rule_key: identifier(r)?,
                    value: text(r, MAX_STRING)?,
                });
            }
            Packet::SSetGameRule(java::SSetGameRule { entries })
        }
        serverbound::SET_CARRIED_ITEM => Packet::SSetHeldItem(java::SSetHeldItem {
            slot: i32::from(r.u16()? as i16),
        }),
        serverbound::SET_JIGSAW_BLOCK => Packet::SSetJigsawBlock(java::SSetJigsawBlock {
            pos: position(r)?,
            name: identifier(r)?,
            target: identifier(r)?,
            pool: identifier(r)?,
            final_state: text(r, MAX_STRING)?,
            joint: text(r, MAX_STRING)?,
            selection_priority: r.varint()?,
            placement_priority: r.varint()?,
        }),
        serverbound::SET_STRUCTURE_BLOCK => Packet::SSetStructureBlock(java::SSetStructureBlock {
            location: position(r)?,
            action: r.varint()?,
            mode: r.varint()?,
            name: text(r, MAX_STRING)?,
            offset_x: r.u8()?,
            offset_y: r.u8()?,
            offset_z: r.u8()?,
            size_x: r.u8()?,
            size_y: r.u8()?,
            size_z: r.u8()?,
            mirror: r.varint()?,
            rotation: r.varint()?,
            metadata: text(r, 128)?,
            integrity: r.f32()?,
            seed: r.varlong()?,
            flags: r.u8()?,
        }),
        serverbound::SET_TEST_BLOCK => Packet::SSetTestBlock(java::SSetTestBlock {
            position: position(r)?,
            mode: match r.varint()? {
                0 => java::TestBlockMode::Start,
                1 => java::TestBlockMode::Log,
                2 => java::TestBlockMode::Fail,
                3 => java::TestBlockMode::Accept,
                _ => return Err(DecodeError::BadEnum),
            },
            message: text(r, MAX_STRING)?,
        }),
        serverbound::SPECTATOR_ACTION => Packet::SSpectateEntity(java::SSpectateEntity {
            target: r.varint()?,
        }),
        serverbound::TELEPORT_TO_ENTITY => {
            Packet::STeleportToEntity(java::STeleportToEntity { target: uuid(r)? })
        }
        serverbound::TEST_INSTANCE_BLOCK_ACTION => {
            let pos = position(r)?;
            let action = match r.varint()? {
                0 => java::TestInstanceBlockAction::Init,
                1 => java::TestInstanceBlockAction::Query,
                2 => java::TestInstanceBlockAction::Set,
                3 => java::TestInstanceBlockAction::Reset,
                4 => java::TestInstanceBlockAction::Save,
                5 => java::TestInstanceBlockAction::Export,
                6 => java::TestInstanceBlockAction::Run,
                _ => return Err(DecodeError::BadEnum),
            };
            let test = if boolean(r)? {
                Some(identifier(r)?)
            } else {
                None
            };
            let size = java::VarIntVector3 {
                x: r.varint()?,
                y: r.varint()?,
                z: r.varint()?,
            };
            let rotation = named(r, &ROTATIONS)?;
            let ignore_entities = boolean(r)?;
            let status = match r.varint()? {
                0 => java::TestInstanceBlockStatus::Cleared,
                1 => java::TestInstanceBlockStatus::Running,
                2 => java::TestInstanceBlockStatus::Success,
                _ => return Err(DecodeError::BadEnum),
            };
            let error_message = if boolean(r)? {
                Some(component(r)?)
            } else {
                None
            };
            Packet::STestInstanceBlockAction(java::STestInstanceBlockAction {
                pos,
                action,
                data: java::TestInstanceBlockData {
                    test,
                    size,
                    rotation,
                    ignore_entities,
                    status,
                    error_message,
                },
            })
        }
        serverbound::SIGN_UPDATE => {
            let location = position(r)?;
            let line_1 = text(r, 384)?;
            let line_2 = text(r, 384)?;
            let line_3 = text(r, 384)?;
            let line_4 = text(r, 384)?;
            let is_front_text = match r.varint()? {
                0 => false,
                1 => true,
                _ => return Err(DecodeError::Rejected),
            };
            Packet::SUpdateSign(java::SUpdateSign {
                location,
                is_front_text,
                line_1,
                line_2,
                line_3,
                line_4,
            })
        }
        serverbound::USE_ITEM => Packet::SUseItem(java::SUseItem {
            hand: r.varint()?,
            sequence: r.varint()?,
            yaw: r.f32()?,
            pitch: r.f32()?,
        }),
        serverbound::USE_ITEM_ON => Packet::SUseItemOn(java::SUseItemOn {
            hand: r.varint()?,
            position: position(r)?,
            face: r.varint()?,
            cursor_pos: (
                f64::from(r.f32()?),
                f64::from(r.f32()?),
                f64::from(r.f32()?),
            ),
            inside_block: boolean(r)?,
            is_against_world_border: boolean(r)?,
            sequence: r.varint()?,
        }),
        // The frozen variant omits ACCEPT_TELEPORTATION and PUNCH entirely.
        _ => return Err(DecodeError::UnknownPacket(id)),
    })
}

fn named(r: &mut Reader<'_>, names: &[&str]) -> Result<String, DecodeError> {
    usize::try_from(r.varint()?)
        .ok()
        .and_then(|index| names.get(index))
        .map(|name| (*name).to_owned())
        .ok_or(DecodeError::BadEnum)
}
