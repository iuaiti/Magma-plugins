#![forbid(unsafe_code)]
#![deny(clippy::all)]

use calcite_protocol::PacketWriter;

use super::fields::*;
use super::{java, serverbound};
use java::ServerboundPacket as Packet;

pub(super) fn write(packet: &Packet) -> Result<Vec<u8>, String> {
    let id = id(packet)?;
    let mut w = PacketWriter::new(id);
    match packet {
        Packet::SAttack(p) => {
            w.varint(p.entity_id);
        }
        Packet::SBlockEntityTagQuery(p) => {
            w.varint(p.transaction_id);
            write_position(&mut w, p.location)?;
        }
        Packet::SBundleItemSelected(p) => {
            if p.selected_item_index < -1 {
                return Err("bundle item selection must be -1 or non-negative".to_owned());
            }
            w.varint(p.slot_id).varint(p.selected_item_index);
        }
        Packet::SChangeDifficulty(p) => {
            w.varint(named_ordinal(
                &p.difficulty,
                &["peaceful", "easy", "normal", "hard"],
            )?);
        }
        Packet::SChangeGameMode(p) => {
            w.varint(named_ordinal(
                &p.game_mode,
                &["survival", "creative", "adventure", "spectator"],
            )?);
        }
        Packet::SChatAck(p) => {
            w.varint(p.offset);
        }
        Packet::SChatCommand(p) => {
            string(&mut w, &p.command, MAX_STRING)?;
        }
        Packet::SChatCommandSigned(p) => {
            string(&mut w, &p.command, MAX_STRING)?;
            w.i64(p.timestamp).i64(p.salt);
            count(&mut w, p.argument_signatures.len(), 8)?;
            for argument in &p.argument_signatures {
                string(&mut w, &argument.name, 16)?;
                fixed(&mut w, &argument.signature, 256)?;
            }
            last_seen(&mut w, p.message_count, &p.acknowledged, p.checksum)?;
        }
        Packet::SChatMessage(p) => {
            string(&mut w, &p.message, 256)?;
            w.i64(p.timestamp).i64(p.salt).bool(p.signature.is_some());
            if let Some(signature) = &p.signature {
                fixed(&mut w, signature, 256)?;
            }
            last_seen(&mut w, p.message_count, &p.acknowledged, p.checksum)?;
        }
        Packet::SChunkBatch(p) => {
            w.f32(p.chunks_per_tick);
        }
        Packet::SClickSlot(p) => {
            if usize::try_from(p.length_of_array).ok() != Some(p.array_of_changed_slots.len()) {
                return Err("click-slot length-of-array does not match changed slots".to_owned());
            }
            w.varint(p.sync_id)
                .varint(p.revision)
                .i16(short(p.slot)?)
                .u8(p.button)
                .varint(match p.mode {
                    java::SlotActionType::Pickup => 0,
                    java::SlotActionType::QuickMove => 1,
                    java::SlotActionType::Swap => 2,
                    java::SlotActionType::Clone => 3,
                    java::SlotActionType::Throw => 4,
                    java::SlotActionType::QuickCraft => 5,
                    java::SlotActionType::PickupAll => 6,
                });
            count(&mut w, p.array_of_changed_slots.len(), 128)?;
            for (slot, item) in &p.array_of_changed_slots {
                w.i16(short(*slot)?);
                write_hashed_item(&mut w, item)?;
            }
            write_hashed_item(&mut w, &p.carried_item)?;
        }
        Packet::SClientCommand(p) => {
            w.varint(p.action_id);
        }
        Packet::SClientInformationPlay(p) => {
            string(&mut w, &p.locale, 16)?;
            w.u8(p.view_distance)
                .varint(p.chat_mode)
                .bool(p.chat_colors)
                .u8(p.skin_parts)
                .varint(p.main_hand)
                .bool(p.text_filtering)
                .bool(p.server_listing);
            // v0.1 omits particle-status. Vanilla's default is ALL (ordinal 0).
            w.varint(0);
        }
        Packet::SClientTickEnd | Packet::SConfigurationAcknowledged | Packet::SPlayerLoaded => {}
        Packet::SCloseContainer(p) => {
            w.varint(p.window_id);
        }
        Packet::SCommandSuggestion(p) => {
            w.varint(p.id);
            string(&mut w, &p.command, 32500)?;
        }
        Packet::SContainerButtonClick(p) => {
            w.varint(p.window_id).varint(p.button_id);
        }
        Packet::SContainerSlotStateChanged(p) => {
            w.varint(p.slot_id).varint(p.container_id).bool(p.new_state);
        }
        Packet::SCookieResponse(p) => {
            write_identifier(&mut w, &p.key)?;
            w.bool(p.payload.is_some());
            if let Some(payload) = &p.payload {
                bytes(&mut w, payload, 5120)?;
            }
        }
        Packet::SCustomClickAction(p) => {
            write_identifier(&mut w, &p.action_id)?;
            let payload = p.payload.as_deref().unwrap_or(&[0]);
            let mut quota = calcite_nbt::Accounter::with_max_depth(32768, 16);
            let (tag, size) = calcite_nbt::read_any_prefix(payload, &mut quota)
                .map_err(|error| format!("invalid custom click NBT: {error:?}"))?;
            if size != payload.len() {
                return Err("trailing bytes in custom click NBT".to_owned());
            }
            if p.payload.is_some() && tag.is_none() {
                return Err("present custom click payload must contain an NBT value".to_owned());
            }
            bytes(&mut w, payload, 65536)?;
        }
        Packet::SCustomPayload(p) => {
            write_identifier(&mut w, &p.channel)?;
            w.bytes(&p.data);
        }
        Packet::SDebugSampleSubscription(p) => {
            w.varint(1).varint(p.sample_type);
        }
        Packet::SDebugSubscriptionRequest(p) => {
            w.varint(1).varint(p.sample_type);
        }
        Packet::SEditBook(p) => {
            w.varint(p.slot);
            count(&mut w, p.pages.len(), 100)?;
            for page in &p.pages {
                string(&mut w, page, 1024)?;
            }
            w.bool(p.title.is_some());
            if let Some(title) = &p.title {
                string(&mut w, title, 32)?;
            }
        }
        Packet::SEntityTagQuery(p) => {
            w.varint(p.transaction_id).varint(p.entity_id);
        }
        Packet::SInteract(p) => {
            if p.r_type != 2 {
                return Err(
                    "26.4 interact requires interact-at (r-type 2); attacks use s-attack"
                        .to_owned(),
                );
            }
            let hand = p.hand.ok_or("26.4 interact requires a hand")?;
            ordinal(hand, 2)?;
            let (x, y, z) = p
                .target_position
                .ok_or("26.4 interact requires target-position")?;
            if ![x, y, z]
                .iter()
                .all(|axis| axis.is_finite() && axis.abs() <= 1.7179869183E10)
            {
                return Err("interact target is outside the LP Vec3 range".to_owned());
            }
            // Reuse the native LP Vec3 writer; it is private outside the native interact helper.
            return Ok(calcite_protocol::play::interact(
                &calcite_protocol::play::InteractRequest {
                    entity: p.entity_id,
                    hand,
                    location: [x, y, z],
                    secondary: p.sneaking,
                },
            ));
        }
        Packet::SJigsawGenerate(p) => {
            write_position(&mut w, p.pos)?;
            w.varint(p.levels).bool(p.keep_jigsaws);
        }
        Packet::SKeepAlive(p) => {
            w.i64(p.keep_alive_id);
        }
        Packet::SLockDifficulty(p) => {
            w.bool(p.locked);
        }
        Packet::SMoveVehicle(p) => {
            w.f64(p.x)
                .f64(p.y)
                .f64(p.z)
                .f32(p.yaw)
                .f32(p.pitch)
                .bool(p.on_ground);
        }
        Packet::SPaddleBoat(p) => {
            w.bool(p.left_paddle).bool(p.right_paddle);
        }
        Packet::SPickItemFromBlock(p) => {
            write_position(&mut w, p.pos)?;
            w.bool(p.include_data);
        }
        Packet::SPickItemFromEntity(p) => {
            w.varint(p.id).bool(p.include_data);
        }
        Packet::SPlayPingRequest(p) => {
            w.i64(p.payload);
        }
        Packet::SPlaceRecipe(p) => {
            w.varint(i32::from(p.container_id))
                .varint(p.recipe_display_id)
                .bool(p.use_max_items);
        }
        Packet::SPlayerAbilities(p) => {
            if p.fly_speed.is_some() || p.walk_speed.is_some() {
                return Err(
                    "serverbound abilities contain only flags in 26.4, not movement speeds"
                        .to_owned(),
                );
            }
            w.u8(p.flags);
        }
        Packet::SPlayerAction(p) => {
            ordinal(p.status, 10)?;
            w.varint(p.status);
            write_position(&mut w, p.position)?;
            w.u8(p.face).varint(p.sequence);
        }
        Packet::SPlayerCommand(p) => {
            let action = match p.action {
                java::Action::LeaveBed => 0,
                java::Action::StartSprinting => 1,
                java::Action::StopSprinting => 2,
                java::Action::StartHorseJump => 3,
                java::Action::StopHorseJump => 4,
                java::Action::OpenVehicleInventory => 5,
                java::Action::StartFlyingElytra => 6,
                java::Action::StartSneaking | java::Action::StopSneaking => {
                    return Err(
                        "26.4 sends sneaking through player-input, not player-command".to_owned(),
                    );
                }
            };
            w.varint(p.entity_id).varint(action).varint(p.jump_boost);
        }
        Packet::SSetPlayerGround(p) => {
            w.bool(p.on_ground);
        }
        Packet::SPlayerInput(p) => {
            w.u8(p.input);
        }
        Packet::SPlayerPosition(p) => {
            write_vec3(&mut w, p.position);
            w.u8(p.collision);
        }
        Packet::SPlayerPositionRotation(p) => {
            write_vec3(&mut w, p.position);
            w.f32(p.yaw).f32(p.pitch).u8(p.collision);
        }
        Packet::SPlayerRotation(p) => {
            w.f32(p.yaw).f32(p.pitch).bool(p.ground);
        }
        Packet::SPlayerSession(p) => {
            w.uuid(native_uuid(&p.session_id)).i64(p.expires_at);
            bytes(&mut w, &p.public_key, 512)?;
            bytes(&mut w, &p.key_signature, 4096)?;
        }
        Packet::SPlayPong(p) => {
            w.i32(p.id);
        }
        Packet::SRecipeBookChangeSettings(p) => {
            ordinal(p.book_type, 4)?;
            w.varint(p.book_type).bool(p.is_open).bool(p.is_filtering);
        }
        Packet::SRecipeBookSeenRecipe(p) => {
            w.varint(p.recipe_display_id);
        }
        Packet::SRenameItem(p) => {
            string(&mut w, &p.item_name, MAX_STRING)?;
        }
        Packet::SPlayResourcePack(p) => {
            ordinal(p.result, 8)?;
            w.uuid(native_uuid(&p.uuid)).varint(p.result);
        }
        Packet::SSeenAdvancement(p) => match p {
            java::SSeenAdvancement::OpenTab(tab) => {
                w.varint(0);
                write_identifier(&mut w, tab)?;
            }
            java::SSeenAdvancement::CloseTab => {
                w.varint(1);
            }
        },
        Packet::SSelectTrade(p) => {
            w.varint(p.selected_slot);
        }
        Packet::SSetBeacon(p) => {
            write_optional_id(&mut w, p.primary_effect);
            write_optional_id(&mut w, p.secondary_effect);
        }
        Packet::SSetCommandBlock(p) => {
            write_position(&mut w, p.pos)?;
            string(&mut w, &p.command, MAX_STRING)?;
            ordinal(p.mode, 3)?;
            w.varint(p.mode).u8(p.flags);
        }
        Packet::SSetCommandMinecart(p) => {
            w.varint(p.entity_id);
            string(&mut w, &p.command, MAX_STRING)?;
            w.bool(p.track_output);
        }
        Packet::SSetCreativeSlot(p) => {
            w.i16(short(p.slot)?)
                .bytes(&write_creative_item(&p.clicked_item)?);
        }
        Packet::SSetGameRule(p) => {
            count(&mut w, p.entries.len(), i32::MAX as usize)?;
            for entry in &p.entries {
                write_identifier(&mut w, &entry.game_rule_key)?;
                string(&mut w, &entry.value, MAX_STRING)?;
            }
        }
        Packet::SSetHeldItem(p) => {
            w.i16(short(p.slot)?);
        }
        Packet::SSetJigsawBlock(p) => {
            write_position(&mut w, p.pos)?;
            for identifier in [&p.name, &p.target, &p.pool] {
                write_identifier(&mut w, identifier)?;
            }
            string(&mut w, &p.final_state, MAX_STRING)?;
            string(&mut w, &p.joint, MAX_STRING)?;
            w.varint(p.selection_priority).varint(p.placement_priority);
        }
        Packet::SSetStructureBlock(p) => {
            write_position(&mut w, p.location)?;
            ordinal(p.action, 4)?;
            ordinal(p.mode, 4)?;
            ordinal(p.mirror, 3)?;
            w.varint(p.action).varint(p.mode);
            string(&mut w, &p.name, MAX_STRING)?;
            w.u8(p.offset_x)
                .u8(p.offset_y)
                .u8(p.offset_z)
                .u8(p.size_x)
                .u8(p.size_y)
                .u8(p.size_z)
                .varint(p.mirror)
                .varint(p.rotation);
            string(&mut w, &p.metadata, 128)?;
            w.f32(p.integrity).varlong(p.seed).u8(p.flags);
        }
        Packet::SSetTestBlock(p) => {
            write_position(&mut w, p.position)?;
            w.varint(match p.mode {
                java::TestBlockMode::Start => 0,
                java::TestBlockMode::Log => 1,
                java::TestBlockMode::Fail => 2,
                java::TestBlockMode::Accept => 3,
            });
            string(&mut w, &p.message, MAX_STRING)?;
        }
        Packet::SSpectateEntity(p) => {
            w.varint(p.target);
        }
        Packet::STeleportToEntity(p) => {
            w.uuid(native_uuid(&p.target));
        }
        Packet::STestInstanceBlockAction(p) => {
            write_position(&mut w, p.pos)?;
            w.varint(match p.action {
                java::TestInstanceBlockAction::Init => 0,
                java::TestInstanceBlockAction::Query => 1,
                java::TestInstanceBlockAction::Set => 2,
                java::TestInstanceBlockAction::Reset => 3,
                java::TestInstanceBlockAction::Save => 4,
                java::TestInstanceBlockAction::Export => 5,
                java::TestInstanceBlockAction::Run => 6,
            })
            .bool(p.data.test.is_some());
            if let Some(test) = &p.data.test {
                write_identifier(&mut w, test)?;
            }
            w.varint(p.data.size.x)
                .varint(p.data.size.y)
                .varint(p.data.size.z)
                .varint(named_ordinal(&p.data.rotation, &ROTATIONS)?)
                .bool(p.data.ignore_entities)
                .varint(match p.data.status {
                    java::TestInstanceBlockStatus::Cleared => 0,
                    java::TestInstanceBlockStatus::Running => 1,
                    java::TestInstanceBlockStatus::Success => 2,
                    java::TestInstanceBlockStatus::Failed => {
                        return Err("26.4 test-instance status has no failed ordinal".to_owned());
                    }
                })
                .bool(p.data.error_message.is_some());
            if let Some(message) = &p.data.error_message {
                write_component(&mut w, message)?;
            }
        }
        Packet::SUpdateSign(p) => {
            write_position(&mut w, p.location)?;
            for line in [&p.line_1, &p.line_2, &p.line_3, &p.line_4] {
                string(&mut w, line, 384)?;
            }
            w.varint(i32::from(p.is_front_text));
        }
        Packet::SUseItem(p) => {
            w.varint(p.hand).varint(p.sequence).f32(p.yaw).f32(p.pitch);
        }
        Packet::SUseItemOn(p) => {
            w.varint(p.hand);
            write_position(&mut w, p.position)?;
            w.varint(p.face)
                .f32(p.cursor_pos.0 as f32)
                .f32(p.cursor_pos.1 as f32)
                .f32(p.cursor_pos.2 as f32)
                .bool(p.inside_block)
                .bool(p.is_against_world_border)
                .varint(p.sequence);
        }
        _ => return Err("only frozen serverbound Play packets can be encoded".to_owned()),
    }
    Ok(w.finish())
}

fn last_seen(
    w: &mut PacketWriter,
    count: i32,
    acknowledged: &[u8],
    checksum: u8,
) -> Result<(), String> {
    w.varint(count);
    fixed(w, acknowledged, 3)?;
    w.u8(checksum);
    Ok(())
}

fn id(packet: &Packet) -> Result<i32, String> {
    Ok(match packet {
        Packet::SAttack(_) => serverbound::ATTACK,
        Packet::SBlockEntityTagQuery(_) => serverbound::BLOCK_ENTITY_TAG_QUERY,
        Packet::SBundleItemSelected(_) => serverbound::BUNDLE_ITEM_SELECTED,
        Packet::SChangeDifficulty(_) => serverbound::CHANGE_DIFFICULTY,
        Packet::SChangeGameMode(_) => serverbound::CHANGE_GAME_MODE,
        Packet::SChatAck(_) => serverbound::CHAT_ACK,
        Packet::SChatCommand(_) => serverbound::CHAT_COMMAND,
        Packet::SChatCommandSigned(_) => serverbound::CHAT_COMMAND_SIGNED,
        Packet::SChatMessage(_) => serverbound::CHAT,
        Packet::SChunkBatch(_) => serverbound::CHUNK_BATCH_RECEIVED,
        Packet::SClickSlot(_) => serverbound::CONTAINER_CLICK,
        Packet::SClientCommand(_) => serverbound::CLIENT_COMMAND,
        Packet::SClientInformationPlay(_) => serverbound::CLIENT_INFORMATION,
        Packet::SClientTickEnd => serverbound::CLIENT_TICK_END,
        Packet::SCloseContainer(_) => serverbound::CONTAINER_CLOSE,
        Packet::SCommandSuggestion(_) => serverbound::COMMAND_SUGGESTION,
        Packet::SConfigurationAcknowledged => serverbound::CONFIGURATION_ACKNOWLEDGED,
        Packet::SContainerButtonClick(_) => serverbound::CONTAINER_BUTTON_CLICK,
        Packet::SContainerSlotStateChanged(_) => serverbound::CONTAINER_SLOT_STATE_CHANGED,
        Packet::SCookieResponse(_) => serverbound::COOKIE_RESPONSE,
        Packet::SCustomClickAction(_) => serverbound::CUSTOM_CLICK_ACTION,
        Packet::SCustomPayload(_) => serverbound::CUSTOM_PAYLOAD,
        Packet::SDebugSampleSubscription(_) | Packet::SDebugSubscriptionRequest(_) => {
            serverbound::DEBUG_SUBSCRIPTION_REQUEST
        }
        Packet::SEditBook(_) => serverbound::EDIT_BOOK,
        Packet::SEntityTagQuery(_) => serverbound::ENTITY_TAG_QUERY,
        Packet::SInteract(_) => serverbound::INTERACT,
        Packet::SJigsawGenerate(_) => serverbound::JIGSAW_GENERATE,
        Packet::SKeepAlive(_) => serverbound::KEEP_ALIVE,
        Packet::SLockDifficulty(_) => serverbound::LOCK_DIFFICULTY,
        Packet::SMoveVehicle(_) => serverbound::MOVE_VEHICLE,
        Packet::SPaddleBoat(_) => serverbound::PADDLE_BOAT,
        Packet::SPickItemFromBlock(_) => serverbound::PICK_ITEM_FROM_BLOCK,
        Packet::SPickItemFromEntity(_) => serverbound::PICK_ITEM_FROM_ENTITY,
        Packet::SPlayPingRequest(_) => serverbound::PING_REQUEST,
        Packet::SPlaceRecipe(_) => serverbound::PLACE_RECIPE,
        Packet::SPlayerAbilities(_) => serverbound::PLAYER_ABILITIES,
        Packet::SPlayerAction(_) => serverbound::PLAYER_ACTION,
        Packet::SPlayerCommand(_) => serverbound::PLAYER_COMMAND,
        Packet::SSetPlayerGround(_) => serverbound::MOVE_PLAYER_STATUS_ONLY,
        Packet::SPlayerInput(_) => serverbound::PLAYER_INPUT,
        Packet::SPlayerLoaded => serverbound::PLAYER_LOADED,
        Packet::SPlayerPosition(_) => serverbound::MOVE_PLAYER_POS,
        Packet::SPlayerPositionRotation(_) => serverbound::MOVE_PLAYER_POS_ROT,
        Packet::SPlayerRotation(_) => serverbound::MOVE_PLAYER_ROT,
        Packet::SPlayerSession(_) => serverbound::CHAT_SESSION_UPDATE,
        Packet::SPlayPong(_) => serverbound::PONG,
        Packet::SRecipeBookChangeSettings(_) => serverbound::RECIPE_BOOK_CHANGE_SETTINGS,
        Packet::SRecipeBookSeenRecipe(_) => serverbound::RECIPE_BOOK_SEEN_RECIPE,
        Packet::SRenameItem(_) => serverbound::RENAME_ITEM,
        Packet::SPlayResourcePack(_) => serverbound::RESOURCE_PACK,
        Packet::SSeenAdvancement(_) => serverbound::SEEN_ADVANCEMENTS,
        Packet::SSelectTrade(_) => serverbound::SELECT_TRADE,
        Packet::SSetBeacon(_) => serverbound::SET_BEACON,
        Packet::SSetCommandBlock(_) => serverbound::SET_COMMAND_BLOCK,
        Packet::SSetCommandMinecart(_) => serverbound::SET_COMMAND_MINECART,
        Packet::SSetCreativeSlot(_) => serverbound::SET_CREATIVE_MODE_SLOT,
        Packet::SSetGameRule(_) => serverbound::SET_GAME_RULE,
        Packet::SSetHeldItem(_) => serverbound::SET_CARRIED_ITEM,
        Packet::SSetJigsawBlock(_) => serverbound::SET_JIGSAW_BLOCK,
        Packet::SSetStructureBlock(_) => serverbound::SET_STRUCTURE_BLOCK,
        Packet::SSetTestBlock(_) => serverbound::SET_TEST_BLOCK,
        Packet::SSpectateEntity(_) => serverbound::SPECTATOR_ACTION,
        Packet::STeleportToEntity(_) => serverbound::TELEPORT_TO_ENTITY,
        Packet::STestInstanceBlockAction(_) => serverbound::TEST_INSTANCE_BLOCK_ACTION,
        Packet::SUpdateSign(_) => serverbound::SIGN_UPDATE,
        Packet::SUseItem(_) => serverbound::USE_ITEM,
        Packet::SUseItemOn(_) => serverbound::USE_ITEM_ON,
        Packet::Unknown => {
            return Err("Unknown has no serverbound Play wire representation".to_owned());
        }
        _ => return Err("non-Play serverbound packet is not supported in Play".to_owned()),
    })
}
