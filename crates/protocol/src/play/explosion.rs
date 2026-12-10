use calcite_data::packets::play::clientbound;

use crate::reader::MAX_STRING;
use crate::writer::{EncodeError, PacketWriter};

const DIRECT_HOLDER: i32 = 0;

#[derive(Clone, Copy)]
pub enum ExplosionSound<'a> {
    Registered(i32),
    Direct(&'a str, Option<f32>),
}

pub struct ExplosionParticle<'a> {
    pub particle: &'a [u8],
    pub scaling: f32,
    pub speed: f32,
    pub weight: i32,
}

pub struct Explode<'a> {
    pub center: [f64; 3],
    pub radius: f32,
    pub block_count: i32,
    pub particle: Option<&'a [u8]>,
    pub sound: Option<ExplosionSound<'a>>,
    pub block_particles: &'a [ExplosionParticle<'a>],
}

pub fn explode(explode: &Explode) -> Result<Vec<u8>, EncodeError> {
    let [x, y, z] = explode.center;
    let mut writer = PacketWriter::new(clientbound::EXPLODE);
    writer
        .f64(x)
        .f64(y)
        .f64(z)
        .f32(explode.radius)
        .i32(explode.block_count)
        .bool(explode.particle.is_some());
    if let Some(particle) = explode.particle {
        writer.bytes(particle);
    }
    writer.bool(explode.sound.is_some());
    match explode.sound {
        None => {}
        Some(ExplosionSound::Registered(event)) => {
            writer.varint(event + 1);
        }
        Some(ExplosionSound::Direct(name, range)) => {
            writer.varint(DIRECT_HOLDER).utf(name, MAX_STRING)?.bool(range.is_some());
            if let Some(range) = range {
                writer.f32(range);
            }
        }
    }
    writer.varint(explode.block_particles.len() as i32);
    for particle in explode.block_particles {
        writer
            .bytes(particle.particle)
            .f32(particle.scaling)
            .f32(particle.speed)
            .varint(particle.weight);
    }
    Ok(writer.finish())
}
