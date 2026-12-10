use calcite_data::packets::play::{clientbound, serverbound};

use super::{Serverbound, pack_position};
use crate::reader::{DecodeError, Reader};
use crate::writer::PacketWriter;

const MAX_SUBSCRIPTIONS: i32 = 32;
const SUBSCRIPTIONS: &str = "minecraft:debug_subscription";

pub(super) fn read_debug_subscription_request(reader: &mut Reader) -> Result<Serverbound, DecodeError> {
    let count = reader.varint()?;
    if count > MAX_SUBSCRIPTIONS {
        return Err(DecodeError::TooLarge);
    }
    let known = calcite_data::registry(SUBSCRIPTIONS).map_or(0, |registry| registry.entries.len());
    let mut subscriptions: Vec<i32> = Vec::new();
    for _ in 0..count {
        let id = reader.varint()?;
        if usize::try_from(id).is_ok_and(|id| id < known) {
            if !subscriptions.contains(&id) {
                subscriptions.push(id);
            }
        } else {
            return Err(DecodeError::BadEnum);
        }
    }
    Ok(Serverbound::DebugSubscriptionRequest(subscriptions))
}

pub fn debug_subscription_request(subscriptions: &[i32]) -> Vec<u8> {
    let mut packet = PacketWriter::new(serverbound::DEBUG_SUBSCRIPTION_REQUEST);
    packet.varint(subscriptions.len() as i32);
    for &subscription in subscriptions {
        packet.varint(subscription);
    }
    packet.finish()
}

fn update(packet: &mut PacketWriter, subscription: i32, value: Option<&[u8]>) -> Vec<u8> {
    packet.varint(subscription).bool(value.is_some());
    if let Some(value) = value {
        packet.bytes(value);
    }
    packet.finish()
}

pub fn debug_chunk_value((x, z): (i32, i32), subscription: i32, value: Option<&[u8]>) -> Vec<u8> {
    let mut packet = PacketWriter::new(clientbound::DEBUG_CHUNK_VALUE);
    packet.i64(i64::from(x as u32) | (i64::from(z as u32) << 32));
    update(&mut packet, subscription, value)
}

pub fn debug_block_value(position: [i32; 3], subscription: i32, value: Option<&[u8]>) -> Vec<u8> {
    let mut packet = PacketWriter::new(clientbound::DEBUG_BLOCK_VALUE);
    packet.i64(pack_position(position));
    update(&mut packet, subscription, value)
}

pub fn debug_entity_value(entity: i32, subscription: i32, value: Option<&[u8]>) -> Vec<u8> {
    let mut packet = PacketWriter::new(clientbound::DEBUG_ENTITY_VALUE);
    packet.varint(entity);
    update(&mut packet, subscription, value)
}

pub fn debug_event(subscription: i32, value: &[u8]) -> Vec<u8> {
    let mut packet = PacketWriter::new(clientbound::DEBUG_EVENT);
    packet.varint(subscription).bytes(value);
    packet.finish()
}

pub fn debug_sample(sample: &[i64], kind: i32) -> Vec<u8> {
    let mut packet = PacketWriter::new(clientbound::DEBUG_SAMPLE);
    packet.varint(sample.len() as i32);
    for &value in sample {
        packet.i64(value);
    }
    packet.varint(kind);
    packet.finish()
}

pub fn debug_hive(block: i32, occupants: i32, honey: i32, sedated: bool) -> Vec<u8> {
    let mut value = Vec::new();
    crate::writer::write_varint(&mut value, block);
    crate::writer::write_varint(&mut value, occupants);
    crate::writer::write_varint(&mut value, honey);
    value.push(u8::from(sedated));
    value
}

pub fn debug_poi(position: [i32; 3], kind: i32, free_tickets: i32) -> Vec<u8> {
    let mut value = pack_position(position).to_be_bytes().to_vec();
    crate::writer::write_varint(&mut value, kind);
    crate::writer::write_varint(&mut value, free_tickets);
    value
}

pub fn debug_game_event(event: i32, position: [f64; 3]) -> Vec<u8> {
    let mut value = Vec::with_capacity(29);
    crate::writer::write_varint(&mut value, event);
    for axis in position {
        value.extend_from_slice(&axis.to_be_bytes());
    }
    value
}

pub fn debug_varint(number: i32) -> Vec<u8> {
    let mut value = Vec::with_capacity(5);
    crate::writer::write_varint(&mut value, number);
    value
}

pub fn debug_goals(goals: &[(i32, bool, &str)]) -> Vec<u8> {
    let mut value = Vec::new();
    crate::writer::write_varint(&mut value, goals.len() as i32);
    for &(priority, running, name) in goals {
        crate::writer::write_varint(&mut value, priority);
        value.push(u8::from(running));
        crate::writer::write_varint(&mut value, name.len() as i32);
        value.extend_from_slice(name.as_bytes());
    }
    value
}

pub struct DebugBrain {
    pub name: String,
    pub profession: String,
    pub xp: i32,
    pub health: f32,
    pub max_health: f32,
    pub inventory: String,
    pub wants_golem: bool,
    pub anger_level: i32,
    pub activities: Vec<String>,
    pub behaviors: Vec<String>,
    pub memories: Vec<String>,
    pub gossips: Vec<String>,
    pub pois: Vec<[i32; 3]>,
    pub potential_pois: Vec<[i32; 3]>,
}

fn write_debug_string(value: &mut Vec<u8>, text: &str) {
    crate::writer::write_varint(value, text.len() as i32);
    value.extend_from_slice(text.as_bytes());
}

pub fn debug_brain(brain: &DebugBrain) -> Vec<u8> {
    let mut value = Vec::new();
    write_debug_string(&mut value, &brain.name);
    write_debug_string(&mut value, &brain.profession);
    value.extend_from_slice(&brain.xp.to_be_bytes());
    value.extend_from_slice(&brain.health.to_be_bytes());
    value.extend_from_slice(&brain.max_health.to_be_bytes());
    write_debug_string(&mut value, &brain.inventory);
    value.push(u8::from(brain.wants_golem));
    value.extend_from_slice(&brain.anger_level.to_be_bytes());
    for list in [&brain.activities, &brain.behaviors, &brain.memories, &brain.gossips] {
        crate::writer::write_varint(&mut value, list.len() as i32);
        for text in list {
            write_debug_string(&mut value, text);
        }
    }
    for positions in [&brain.pois, &brain.potential_pois] {
        crate::writer::write_varint(&mut value, positions.len() as i32);
        for &position in positions {
            value.extend_from_slice(&pack_position(position).to_be_bytes());
        }
    }
    value
}

pub fn debug_breeze(attack_target: Option<i32>, jump_target: Option<[i32; 3]>) -> Vec<u8> {
    let mut value = Vec::new();
    value.push(u8::from(attack_target.is_some()));
    if let Some(target) = attack_target {
        crate::writer::write_varint(&mut value, target);
    }
    write_optional_position(&mut value, jump_target);
    value
}

pub fn debug_bee(hive: Option<[i32; 3]>, flower: Option<[i32; 3]>, travel_ticks: i32, blacklisted_hives: &[[i32; 3]]) -> Vec<u8> {
    let mut value = Vec::new();
    write_optional_position(&mut value, hive);
    write_optional_position(&mut value, flower);
    crate::writer::write_varint(&mut value, travel_ticks);
    crate::writer::write_varint(&mut value, blacklisted_hives.len() as i32);
    for &hive in blacklisted_hives {
        value.extend_from_slice(&pack_position(hive).to_be_bytes());
    }
    value
}

fn write_optional_position(value: &mut Vec<u8>, position: Option<[i32; 3]>) {
    value.push(u8::from(position.is_some()));
    if let Some(position) = position {
        value.extend_from_slice(&pack_position(position).to_be_bytes());
    }
}

pub struct DebugNode {
    pub position: [i32; 3],
    pub walked_distance: f32,
    pub cost_malus: f32,
    pub closed: bool,
    pub path_type: i32,
    pub f: f32,
}

pub struct DebugPath<'a> {
    pub reached: bool,
    pub next_node_index: i32,
    pub target: [i32; 3],
    pub nodes: &'a [DebugNode],
    pub open_set: &'a [DebugNode],
    pub closed_set: &'a [DebugNode],
    pub targets: &'a [DebugNode],
    pub max_node_distance: f32,
    pub stuck_countdown: i32,
}

pub fn debug_path(path: &DebugPath<'_>) -> Vec<u8> {
    let mut value = Vec::new();
    value.push(u8::from(path.reached));
    value.extend_from_slice(&path.next_node_index.to_be_bytes());
    value.extend_from_slice(&pack_position(path.target).to_be_bytes());
    for nodes in [path.nodes, path.open_set, path.closed_set, path.targets] {
        crate::writer::write_varint(&mut value, nodes.len() as i32);
        for node in nodes {
            for axis in node.position {
                value.extend_from_slice(&axis.to_be_bytes());
            }
            value.extend_from_slice(&node.walked_distance.to_be_bytes());
            value.extend_from_slice(&node.cost_malus.to_be_bytes());
            value.push(u8::from(node.closed));
            crate::writer::write_varint(&mut value, node.path_type);
            value.extend_from_slice(&node.f.to_be_bytes());
        }
    }
    value.extend_from_slice(&path.max_node_distance.to_be_bytes());
    crate::writer::write_varint(&mut value, path.stuck_countdown);
    value
}

pub fn debug_position(position: [i32; 3]) -> Vec<u8> {
    pack_position(position).to_be_bytes().to_vec()
}

pub fn debug_positions(positions: &[[i32; 3]]) -> Vec<u8> {
    let mut value = Vec::with_capacity(1 + positions.len() * 8);
    crate::writer::write_varint(&mut value, positions.len() as i32);
    for &position in positions {
        value.extend_from_slice(&pack_position(position).to_be_bytes());
    }
    value
}

pub fn debug_structures(structures: &[([i32; 6], Vec<[i32; 6]>)]) -> Vec<u8> {
    let mut value = Vec::new();
    crate::writer::write_varint(&mut value, structures.len() as i32);
    for (bounds, pieces) in structures {
        write_box(&mut value, *bounds);
        crate::writer::write_varint(&mut value, pieces.len() as i32);
        for (index, &piece) in pieces.iter().enumerate() {
            write_box(&mut value, piece);
            value.push(u8::from(index == 0));
        }
    }
    value
}

fn write_box(value: &mut Vec<u8>, [min_x, min_y, min_z, max_x, max_y, max_z]: [i32; 6]) {
    value.extend_from_slice(&pack_position([min_x, min_y, min_z]).to_be_bytes());
    value.extend_from_slice(&pack_position([max_x, max_y, max_z]).to_be_bytes());
}
