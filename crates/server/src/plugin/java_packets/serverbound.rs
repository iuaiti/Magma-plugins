#![forbid(unsafe_code)]
#![deny(clippy::all)]

//! Frozen java-packets v0.1 projections of the native 26.4 Play protocol.
//! Decode always starts from captured wire bytes: native packets deliberately discard fields.
//! Unrepresentable fields stay Unknown so the event bridge can preserve their original bytes.

mod decode;
mod encode;
mod fields;
#[cfg(test)]
mod tests;

use calcite_data::packets::play::serverbound;
use calcite_protocol::play::Serverbound as NativeServerbound;
use calcite_protocol::{PacketWriter, Reader};

use crate::plugin::bindings::generated::pumpkin::plugin::java_packets as java;

pub(crate) fn decode(packet_id: i32, payload: &[u8]) -> java::ServerboundPacket {
    if payload.len()
        > calcite_protocol::MAX_FRAME_BODY.saturating_sub(calcite_protocol::varint_size(packet_id))
    {
        return java::ServerboundPacket::Unknown;
    }
    let mut body = PacketWriter::new(packet_id);
    body.bytes(payload);
    let body = body.finish();
    if NativeServerbound::decode(&body).is_err() {
        return java::ServerboundPacket::Unknown;
    }
    let mut reader = Reader::new(payload);
    match decode::read(packet_id, &mut reader) {
        Ok(packet) if reader.remaining() == 0 => packet,
        _ => java::ServerboundPacket::Unknown,
    }
}

/// Returns packet ID + payload; never adds length/compression/encryption framing.
pub(crate) fn encode(packet: &java::ServerboundPacket) -> Result<Vec<u8>, String> {
    let body = encode::write(packet)?;
    if body.len() > calcite_protocol::MAX_FRAME_BODY {
        return Err("serverbound Play packet exceeds the frame limit".to_owned());
    }
    NativeServerbound::decode(&body).map_err(|error| error.java_message())?;
    Ok(body)
}

#[cfg(test)]
pub(crate) fn packet_id(packet: &NativeServerbound) -> i32 {
    match packet {
        NativeServerbound::AcceptTeleportation { .. } => serverbound::ACCEPT_TELEPORTATION,
        NativeServerbound::ChunkBatchReceived(_) => serverbound::CHUNK_BATCH_RECEIVED,
        NativeServerbound::MovePlayer(req) => {
            match (req.position.is_some(), req.rotation.is_some()) {
                (true, false) => serverbound::MOVE_PLAYER_POS,
                (true, true) => serverbound::MOVE_PLAYER_POS_ROT,
                (false, true) => serverbound::MOVE_PLAYER_ROT,
                (false, false) => serverbound::MOVE_PLAYER_STATUS_ONLY,
            }
        }
        NativeServerbound::MoveVehicle(_) => serverbound::MOVE_VEHICLE,
        NativeServerbound::PaddleBoat { .. } => serverbound::PADDLE_BOAT,
        NativeServerbound::SpectatorAction(_) => serverbound::SPECTATOR_ACTION,
        NativeServerbound::TeleportToEntity(_) => serverbound::TELEPORT_TO_ENTITY,
        NativeServerbound::ClientTickEnd => serverbound::CLIENT_TICK_END,
        NativeServerbound::PlayerLoaded => serverbound::PLAYER_LOADED,
        NativeServerbound::KeepAlive(_) => serverbound::KEEP_ALIVE,
        NativeServerbound::ClientInformation(_) => serverbound::CLIENT_INFORMATION,
        NativeServerbound::PlayerInput { .. } => serverbound::PLAYER_INPUT,
        NativeServerbound::PlayerCommand(..) => serverbound::PLAYER_COMMAND,
        NativeServerbound::SetCarriedItem(_) => serverbound::SET_CARRIED_ITEM,
        NativeServerbound::PlayerAbilities { .. } => serverbound::PLAYER_ABILITIES,
        NativeServerbound::Chat(_) => serverbound::CHAT,
        NativeServerbound::ChatAck(_) => serverbound::CHAT_ACK,
        NativeServerbound::ChatCommand(_) => serverbound::CHAT_COMMAND,
        NativeServerbound::ChatCommandSigned(_) => serverbound::CHAT_COMMAND_SIGNED,
        NativeServerbound::ChatSessionUpdate(_) => serverbound::CHAT_SESSION_UPDATE,
        NativeServerbound::CommandSuggestion { .. }
        | NativeServerbound::UnreadCommandSuggestion => serverbound::COMMAND_SUGGESTION,
        NativeServerbound::Punch => serverbound::PUNCH,
        NativeServerbound::ClientCommand(_) => serverbound::CLIENT_COMMAND,
        NativeServerbound::ContainerClick(_) => serverbound::CONTAINER_CLICK,
        NativeServerbound::ContainerClose(_) => serverbound::CONTAINER_CLOSE,
        NativeServerbound::ContainerButtonClick { .. } => serverbound::CONTAINER_BUTTON_CLICK,
        NativeServerbound::RenameItem(_) => serverbound::RENAME_ITEM,
        NativeServerbound::SelectTrade(_) => serverbound::SELECT_TRADE,
        NativeServerbound::SetBeacon { .. } => serverbound::SET_BEACON,
        NativeServerbound::ContainerSlotStateChanged { .. } => {
            serverbound::CONTAINER_SLOT_STATE_CHANGED
        }
        NativeServerbound::SetCreativeModeSlot { .. } => serverbound::SET_CREATIVE_MODE_SLOT,
        NativeServerbound::PlaceRecipe { .. } => serverbound::PLACE_RECIPE,
        NativeServerbound::Action(_) => serverbound::PLAYER_ACTION,
        NativeServerbound::UseItemOn(_) => serverbound::USE_ITEM_ON,
        NativeServerbound::UseItem(_) => serverbound::USE_ITEM,
        NativeServerbound::PickItemFromBlock { .. } => serverbound::PICK_ITEM_FROM_BLOCK,
        NativeServerbound::Attack(_) => serverbound::ATTACK,
        NativeServerbound::Interact(_) => serverbound::INTERACT,
        NativeServerbound::SignUpdate { .. } => serverbound::SIGN_UPDATE,
        NativeServerbound::BundleItemSelected { .. } => serverbound::BUNDLE_ITEM_SELECTED,
        NativeServerbound::SetCommandBlock(_) => serverbound::SET_COMMAND_BLOCK,
        NativeServerbound::SetCommandMinecart { .. } => serverbound::SET_COMMAND_MINECART,
        NativeServerbound::SetStructureBlock(_) => serverbound::SET_STRUCTURE_BLOCK,
        NativeServerbound::TestInstanceBlockAction(_) => serverbound::TEST_INSTANCE_BLOCK_ACTION,
        NativeServerbound::ChangeGameMode(_) => serverbound::CHANGE_GAME_MODE,
        NativeServerbound::ChangeDifficulty(_) => serverbound::CHANGE_DIFFICULTY,
        NativeServerbound::LockDifficulty(_) => serverbound::LOCK_DIFFICULTY,
        NativeServerbound::RecipeBookSettings { .. } => serverbound::RECIPE_BOOK_CHANGE_SETTINGS,
        NativeServerbound::RecipeSeen(_) => serverbound::RECIPE_BOOK_SEEN_RECIPE,
        NativeServerbound::SeenAdvancements(_) => serverbound::SEEN_ADVANCEMENTS,
        NativeServerbound::BlockEntityTagQuery { .. } => serverbound::BLOCK_ENTITY_TAG_QUERY,
        NativeServerbound::EntityTagQuery { .. } => serverbound::ENTITY_TAG_QUERY,
        NativeServerbound::SetGameRule(_) => serverbound::SET_GAME_RULE,
        NativeServerbound::EditBook { .. } => serverbound::EDIT_BOOK,
        NativeServerbound::PickItemFromEntity { .. } => serverbound::PICK_ITEM_FROM_ENTITY,
        NativeServerbound::ConfigurationAcknowledged => serverbound::CONFIGURATION_ACKNOWLEDGED,
        NativeServerbound::SetJigsawBlock(_) => serverbound::SET_JIGSAW_BLOCK,
        NativeServerbound::JigsawGenerate(_) => serverbound::JIGSAW_GENERATE,
        NativeServerbound::SetTestBlock { .. } => serverbound::SET_TEST_BLOCK,
        NativeServerbound::DebugSubscriptionRequest(_) => serverbound::DEBUG_SUBSCRIPTION_REQUEST,
        NativeServerbound::PingRequest(_) => serverbound::PING_REQUEST,
        NativeServerbound::CookieResponse => serverbound::COOKIE_RESPONSE,
        NativeServerbound::ResourcePack { .. } => serverbound::RESOURCE_PACK,
        NativeServerbound::CustomPayload(_) => serverbound::CUSTOM_PAYLOAD,
        NativeServerbound::Ignored => -1,
    }
}
