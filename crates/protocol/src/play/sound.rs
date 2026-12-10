use calcite_data::packets::play::clientbound;

use crate::reader::MAX_STRING;
use crate::writer::{EncodeError, PacketWriter};

const LOCATION_ACCURACY: f64 = 8.0;
const DIRECT_HOLDER: i32 = 0;
const HAS_SOURCE: u8 = 1;
const HAS_SOUND: u8 = 2;

pub struct Sound {
    pub source: i32,
    pub position: [f64; 3],
    pub volume: f32,
    pub pitch: f32,
    pub seed: i64,
}

pub fn sound(event: i32, sound: &Sound) -> Vec<u8> {
    let mut writer = PacketWriter::new(clientbound::SOUND);
    writer.varint(event + 1);
    placed(&mut writer, sound)
}

pub fn sound_entity(event: i32, source: i32, entity: i32, volume: f32, pitch: f32, seed: i64) -> Vec<u8> {
    let mut writer = PacketWriter::new(clientbound::SOUND_ENTITY);
    writer.varint(event + 1).varint(source).varint(entity).f32(volume).f32(pitch).i64(seed).finish()
}

pub fn direct_sound(name: &str, range: Option<f32>, sound: &Sound) -> Result<Vec<u8>, EncodeError> {
    let mut writer = PacketWriter::new(clientbound::SOUND);
    writer.varint(DIRECT_HOLDER).utf(name, MAX_STRING)?.bool(range.is_some());
    if let Some(range) = range {
        writer.f32(range);
    }
    Ok(placed(&mut writer, sound))
}

pub fn direct_sound_entity(name: &str, range: Option<f32>, (source, entity): (i32, i32), (volume, pitch): (f32, f32), seed: i64) -> Result<Vec<u8>, EncodeError> {
    let mut writer = PacketWriter::new(clientbound::SOUND_ENTITY);
    writer.varint(DIRECT_HOLDER).utf(name, MAX_STRING)?.bool(range.is_some());
    if let Some(range) = range {
        writer.f32(range);
    }
    Ok(writer.varint(source).varint(entity).f32(volume).f32(pitch).i64(seed).finish())
}

fn placed(writer: &mut PacketWriter, sound: &Sound) -> Vec<u8> {
    let [x, y, z] = sound.position.map(|axis| (axis * LOCATION_ACCURACY) as i32);
    writer
        .varint(sound.source)
        .i32(x)
        .i32(y)
        .i32(z)
        .f32(sound.volume)
        .f32(sound.pitch)
        .i64(sound.seed)
        .finish()
}

pub fn stop_sound(name: Option<&str>, source: Option<i32>) -> Result<Vec<u8>, EncodeError> {
    let flags = source.map_or(0, |_| HAS_SOURCE) | name.map_or(0, |_| HAS_SOUND);
    let mut writer = PacketWriter::new(clientbound::STOP_SOUND);
    writer.u8(flags);
    if let Some(source) = source {
        writer.varint(source);
    }
    if let Some(name) = name {
        writer.utf(name, MAX_STRING)?;
    }
    Ok(writer.finish())
}
