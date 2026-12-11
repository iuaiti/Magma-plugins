use calcite_data::packets::play::clientbound;
use calcite_nbt::Tag;

use super::chat::{ChatSession, write_session};
use crate::component::Component;
use crate::configuration::ResourcePackPush;
use crate::profile::{Property, write_properties};
use crate::reader::MAX_STRING;
use crate::writer::{EncodeError, PacketWriter};

const MAX_NAME: usize = 16;
const MAX_PACK_HASH: usize = 40;
const ALL_PLAYER_INFO_ACTIONS: u8 = 0xff;
const INITIALIZE_CHAT: u8 = 0x02;
const UPDATE_GAME_MODE: u8 = 0x04;
const UPDATE_LISTED: u8 = 0x08;
const UPDATE_LATENCY: u8 = 0x10;
const UPDATE_DISPLAY_NAME: u8 = 0x20;
const UPDATE_LIST_ORDER: u8 = 0x40;
const UPDATE_HAT: u8 = 0x80;
const HAT_PART: u8 = 0x40;

pub enum ServerLinkLabel<'a> {
    Known(i32),
    Custom(&'a Tag),
}

pub struct SpawnInfo<'a> {
    pub dimension_type: Option<i32>,
    pub dimension: &'a str,
    pub hashed_seed: i64,
    pub game_type: i32,
    pub previous_game_type: Option<i32>,
    pub is_debug: bool,
    pub is_flat: bool,
    pub last_death: Option<(&'a str, i64)>,
    pub portal_cooldown: i32,
    pub sea_level: i32,
}

pub struct Login<'a> {
    pub entity_id: i32,
    pub hardcore: bool,
    pub levels: &'a [&'a str],
    pub max_players: i32,
    pub view_distance: i32,
    pub simulation_distance: i32,
    pub reduced_debug_info: bool,
    pub show_death_screen: bool,
    pub limited_crafting: bool,
    pub spawn: SpawnInfo<'a>,
    pub online_mode: bool,
    pub enforces_secure_chat: bool,
}

pub fn login(login: &Login) -> Result<Vec<u8>, EncodeError> {
    let mut packet = PacketWriter::new(clientbound::LOGIN);
    packet
        .i32(login.entity_id)
        .bool(login.hardcore)
        .varint(login.levels.len() as i32);
    for level in login.levels {
        packet.utf(level, MAX_STRING)?;
    }
    packet
        .varint(login.max_players)
        .varint(login.view_distance)
        .varint(login.simulation_distance)
        .bool(login.reduced_debug_info)
        .bool(login.show_death_screen)
        .bool(login.limited_crafting);
    write_spawn_info(&mut packet, &login.spawn)?;
    packet
        .bool(login.online_mode)
        .bool(login.enforces_secure_chat);
    Ok(packet.finish())
}

pub(super) fn write_spawn_info(packet: &mut PacketWriter, spawn: &SpawnInfo) -> Result<(), EncodeError> {
    packet
        .varint(spawn.dimension_type.ok_or(EncodeError::UnregisteredHolder)?)
        .utf(spawn.dimension, MAX_STRING)?
        .i64(spawn.hashed_seed)
        .varint(spawn.game_type)
        .varint(
            spawn
                .previous_game_type
                .map_or(0, |game_type| game_type + 1),
        )
        .bool(spawn.is_debug)
        .bool(spawn.is_flat)
        .bool(spawn.last_death.is_some());
    if let Some((dimension, position)) = spawn.last_death {
        packet.utf(dimension, MAX_STRING)?.i64(position);
    }
    packet.varint(spawn.portal_cooldown).varint(spawn.sea_level);
    Ok(())
}

pub fn change_difficulty(difficulty: u8, locked: bool) -> Vec<u8> {
    PacketWriter::new(clientbound::CHANGE_DIFFICULTY)
        .u8(difficulty)
        .bool(locked)
        .finish()
}

pub fn player_abilities(flags: u8, flying_speed: f32, walking_speed: f32) -> Vec<u8> {
    PacketWriter::new(clientbound::PLAYER_ABILITIES)
        .u8(flags)
        .f32(flying_speed)
        .f32(walking_speed)
        .finish()
}

pub fn set_held_slot(slot: i32) -> Vec<u8> {
    PacketWriter::new(clientbound::SET_HELD_SLOT)
        .varint(slot)
        .finish()
}

pub fn entity_event(entity_id: i32, event: u8) -> Vec<u8> {
    PacketWriter::new(clientbound::ENTITY_EVENT)
        .i32(entity_id)
        .u8(event)
        .finish()
}

pub struct Position {
    pub x: f64,
    pub y: f64,
    pub z: f64,
    pub yaw: f32,
    pub pitch: f32,
    pub relatives: i32,
}

pub fn commands(tree: &[u8]) -> Vec<u8> {
    PacketWriter::new(clientbound::COMMANDS)
        .bytes(tree)
        .finish()
}

pub fn player_position(teleport_id: i32, position: &Position) -> Vec<u8> {
    PacketWriter::new(clientbound::PLAYER_POSITION)
        .varint(teleport_id)
        .f64(position.x)
        .f64(position.y)
        .f64(position.z)
        .f64(0.0)
        .f64(0.0)
        .f64(0.0)
        .f32(position.yaw)
        .f32(position.pitch)
        .i32(position.relatives)
        .finish()
}

pub fn server_data(motd: &Component, favicon: Option<&[u8]>) -> Vec<u8> {
    let mut packet = PacketWriter::new(clientbound::SERVER_DATA);
    packet.nbt(&motd.to_nbt()).bool(favicon.is_some());
    if let Some(favicon) = favicon {
        packet.varint(favicon.len() as i32).bytes(favicon);
    }
    packet.finish()
}

pub struct PlayerEntry<'a> {
    pub id: u128,
    pub name: &'a str,
    pub properties: &'a [Property],
    pub chat_session: Option<&'a ChatSession>,
    pub game_type: i32,
    pub latency: i32,
    pub skin_parts: u8,
}

pub fn player_info_add(entries: &[PlayerEntry]) -> Result<Vec<u8>, EncodeError> {
    let mut packet = PacketWriter::new(clientbound::PLAYER_INFO_UPDATE);
    packet
        .u8(ALL_PLAYER_INFO_ACTIONS)
        .varint(entries.len() as i32);
    for entry in entries {
        packet.uuid(entry.id).utf(entry.name, MAX_NAME)?;
        write_properties(&mut packet, entry.properties)?;
        write_nullable_session(&mut packet, entry.chat_session);
        packet
            .varint(entry.game_type)
            .bool(true)
            .varint(entry.latency)
            .bool(false)
            .varint(0)
            .bool(shows_hat(entry.skin_parts));
    }
    Ok(packet.finish())
}

pub fn player_info_initialize_chat(id: u128, session: Option<&ChatSession>) -> Vec<u8> {
    let mut packet = PacketWriter::new(clientbound::PLAYER_INFO_UPDATE);
    packet.u8(INITIALIZE_CHAT).varint(1).uuid(id);
    write_nullable_session(&mut packet, session);
    packet.finish()
}

fn write_nullable_session(packet: &mut PacketWriter, session: Option<&ChatSession>) {
    packet.bool(session.is_some());
    if let Some(session) = session {
        write_session(packet, session);
    }
}

pub fn player_info_game_mode(id: u128, game_mode: i32) -> Vec<u8> {
    PacketWriter::new(clientbound::PLAYER_INFO_UPDATE)
        .u8(UPDATE_GAME_MODE)
        .varint(1)
        .uuid(id)
        .varint(game_mode)
        .finish()
}

pub fn player_info_latency(entries: &[(u128, i32)]) -> Vec<u8> {
    let mut packet = PacketWriter::new(clientbound::PLAYER_INFO_UPDATE);
    packet.u8(UPDATE_LATENCY).varint(entries.len() as i32);
    for &(id, latency) in entries {
        packet.uuid(id).varint(latency);
    }
    packet.finish()
}

pub fn player_info_remove(ids: &[u128]) -> Vec<u8> {
    let mut packet = PacketWriter::new(clientbound::PLAYER_INFO_REMOVE);
    packet.varint(ids.len() as i32);
    for &id in ids {
        packet.uuid(id);
    }
    packet.finish()
}

pub fn shows_hat(skin_parts: u8) -> bool {
    skin_parts & HAT_PART != 0
}

pub fn player_info_hat(id: u128, shown: bool) -> Vec<u8> {
    PacketWriter::new(clientbound::PLAYER_INFO_UPDATE)
        .u8(UPDATE_HAT)
        .varint(1)
        .uuid(id)
        .bool(shown)
        .finish()
}

pub fn player_info_display_name(id: u128, name: Option<&calcite_nbt::Tag>) -> Vec<u8> {
    let mut packet = PacketWriter::new(clientbound::PLAYER_INFO_UPDATE);
    packet.u8(UPDATE_DISPLAY_NAME).varint(1).uuid(id);
    packet.bool(name.is_some());
    if let Some(tag) = name {
        packet.nbt(tag);
    }
    packet.finish()
}

pub fn set_default_spawn_position(
    dimension: &str,
    packed_position: i64,
    yaw: f32,
    pitch: f32,
) -> Result<Vec<u8>, EncodeError> {
    Ok(PacketWriter::new(clientbound::SET_DEFAULT_SPAWN_POSITION)
        .utf(dimension, MAX_STRING)?
        .i64(packed_position)
        .f32(yaw)
        .f32(pitch)
        .finish())
}

pub fn game_event(event: u8, value: f32) -> Vec<u8> {
    PacketWriter::new(clientbound::GAME_EVENT)
        .u8(event)
        .f32(value)
        .finish()
}

pub fn ticking_state(tick_rate: f32, frozen: bool) -> Vec<u8> {
    PacketWriter::new(clientbound::TICKING_STATE)
        .f32(tick_rate)
        .bool(frozen)
        .finish()
}

pub fn ticking_step(steps: i32) -> Vec<u8> {
    PacketWriter::new(clientbound::TICKING_STEP)
        .varint(steps)
        .finish()
}

pub fn post_effects(ids: &[String]) -> Vec<u8> {
    let mut packet = PacketWriter::new(clientbound::POST_EFFECTS);
    packet.varint(ids.len() as i32);
    for id in ids {
        packet.utf(id, crate::reader::MAX_STRING).expect("identifiers fit in a string");
    }
    packet.finish()
}

pub fn container_set_content(
    container: i32,
    state_id: i32,
    slot_count: usize,
    slots: &[u8],
    carried: &[u8],
) -> Vec<u8> {
    PacketWriter::new(clientbound::CONTAINER_SET_CONTENT)
        .varint(container)
        .varint(state_id)
        .varint(slot_count as i32)
        .bytes(slots)
        .bytes(carried)
        .finish()
}

pub fn set_health(health: f32, food: i32, saturation: f32) -> Vec<u8> {
    PacketWriter::new(clientbound::SET_HEALTH)
        .f32(health)
        .varint(food)
        .f32(saturation)
        .finish()
}

pub fn set_experience(progress: f32, level: i32, total: i32) -> Vec<u8> {
    PacketWriter::new(clientbound::SET_EXPERIENCE)
        .f32(progress)
        .varint(level)
        .varint(total)
        .finish()
}

pub fn player_info_listed(id: u128, listed: bool) -> Vec<u8> {
    PacketWriter::new(clientbound::PLAYER_INFO_UPDATE)
        .u8(UPDATE_LISTED)
        .varint(1)
        .uuid(id)
        .bool(listed)
        .finish()
}

pub fn player_info_list_order(id: u128, order: i32) -> Vec<u8> {
    PacketWriter::new(clientbound::PLAYER_INFO_UPDATE)
        .u8(UPDATE_LIST_ORDER)
        .varint(1)
        .uuid(id)
        .varint(order)
        .finish()
}

pub fn resource_pack_push(push: &ResourcePackPush) -> Result<Vec<u8>, EncodeError> {
    let mut packet = PacketWriter::new(clientbound::RESOURCE_PACK_PUSH);
    packet
        .uuid(push.id)
        .utf(push.url, MAX_STRING)?
        .utf(push.hash, MAX_PACK_HASH)?
        .bool(push.required)
        .bool(push.prompt.is_some());
    if let Some(prompt) = push.prompt {
        packet.nbt(prompt);
    }
    Ok(packet.finish())
}

pub fn resource_pack_pop(id: Option<u128>) -> Vec<u8> {
    let mut packet = PacketWriter::new(clientbound::RESOURCE_PACK_POP);
    packet.bool(id.is_some());
    if let Some(id) = id {
        packet.uuid(id);
    }
    packet.finish()
}

pub fn server_links(links: &[(ServerLinkLabel<'_>, &str)]) -> Result<Vec<u8>, EncodeError> {
    let mut packet = PacketWriter::new(clientbound::SERVER_LINKS);
    packet.varint(links.len() as i32);
    for (label, url) in links {
        match label {
            ServerLinkLabel::Known(kind) => {
                packet.bool(true).varint(*kind);
            }
            ServerLinkLabel::Custom(tag) => {
                packet.bool(false).nbt(tag);
            }
        }
        packet.utf(url, MAX_STRING)?;
    }
    Ok(packet.finish())
}

pub const MAX_CLIENTBOUND_CUSTOM_PAYLOAD: usize = 1_048_576;

pub fn custom_payload(channel: &str, data: &[u8]) -> Result<Vec<u8>, EncodeError> {
    if data.len() > MAX_CLIENTBOUND_CUSTOM_PAYLOAD {
        return Err(EncodeError::FrameTooLarge);
    }
    let mut packet = PacketWriter::new(clientbound::CUSTOM_PAYLOAD);
    packet.utf(channel, MAX_STRING)?;
    packet.bytes(data);
    Ok(packet.finish())
}
