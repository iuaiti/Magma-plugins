use calcite_data::packets::play::clientbound as play_out;
use calcite_data::{BlockState, is_plant_head};
use calcite_protocol::{Reader, write_varint, write_varlong};

const AGE: &str = "age";
const UNAGED: &str = "0";
const SECTION_POSITION_BITS: u32 = 12;
const DESTROY_BLOCK_EVENT: i32 = 2001;
const SECTION_POSITION_MASK: i64 = (1 << SECTION_POSITION_BITS) - 1;

fn unaged(state: i64) -> i64 {
    let Some(placed) = u16::try_from(state).ok().and_then(BlockState::from_id) else {
        return state;
    };
    if !is_plant_head(placed.block()) {
        return state;
    }
    placed.with_named(AGE, UNAGED).map_or(state, |young| i64::from(young.id()))
}

fn varlong(reader: &mut Reader) -> Option<i64> {
    let mut value = 0u64;
    for index in 0..10 {
        let byte = reader.u8().ok()?;
        value |= u64::from(byte & 0x7f) << (index * 7);
        if byte & 0x80 == 0 {
            return Some(value as i64);
        }
    }
    None
}

pub fn masked(packet: &[u8]) -> Option<Vec<u8>> {
    let mut reader = Reader::new(packet);
    let id = reader.varint().ok()?;
    let position = reader.i64().ok()?;
    let mut out = Vec::new();
    write_varint(&mut out, id);
    out.extend(position.to_be_bytes());
    if id == play_out::BLOCK_UPDATE {
        let state = reader.varint().ok()?;
        write_varint(&mut out, i32::try_from(unaged(i64::from(state))).ok()?);
        return Some(out);
    }
    if id != play_out::SECTION_BLOCKS_UPDATE {
        return None;
    }
    let count = reader.varint().ok()?;
    write_varint(&mut out, count);
    for _ in 0..count {
        let change = varlong(&mut reader)?;
        let state = unaged(change >> SECTION_POSITION_BITS);
        write_varlong(&mut out, state << SECTION_POSITION_BITS | change & SECTION_POSITION_MASK);
    }
    Some(out)
}

pub fn masked_event(packet: &[u8]) -> Option<Vec<u8>> {
    let mut reader = Reader::new(packet);
    let id = reader.varint().ok()?;
    let kind = reader.i32().ok()?;
    if id != play_out::LEVEL_EVENT || kind != DESTROY_BLOCK_EVENT {
        return None;
    }
    let position = reader.i64().ok()?;
    let state = reader.i32().ok()?;
    let global = reader.u8().ok()?;
    let mut out = Vec::new();
    write_varint(&mut out, id);
    out.extend(kind.to_be_bytes());
    out.extend(position.to_be_bytes());
    out.extend(i32::try_from(unaged(i64::from(state))).ok()?.to_be_bytes());
    out.push(global);
    Some(out)
}
