#![forbid(unsafe_code)]
#![deny(clippy::all)]
//! 26.4 wire details absent or differently shaped in the frozen v0.1 ABI.

use super::{wire::*, wit};
use calcite_protocol::PacketWriter;

pub(super) fn lp_write(w: &mut PacketWriter, s: &str) -> Result<()> {
    let v: [f64; 3] = serde_json::from_str(s).map_err(|_| "velocity must be JSON [x,y,z]")?;
    ensure(
        v.iter()
            .all(|v| v.is_finite() && v.abs() <= 1.7179869183E10),
        "velocity out of range",
    )?;
    let size = v.iter().fold(0.0f64, |a, b| a.max(b.abs()));
    if size < 3.051944088384301E-5 {
        w.u8(0);
        return Ok(());
    }
    let scale = size.ceil() as i64;
    let continuation = scale > 3;
    let mut bits = scale & 3 | if continuation { 4 } else { 0 };
    for (axis, shift) in v.into_iter().zip([3, 18, 33]) {
        bits |= (((axis / scale as f64 * 0.5 + 0.5) * 32766.0 + 0.5).floor() as i64) << shift;
    }
    w.u8(bits as u8)
        .u8((bits >> 8) as u8)
        .i32((bits >> 16) as i32);
    if continuation {
        w.varint((scale >> 2) as i32);
    }
    Ok(())
}
pub(super) fn lp_read(r: &mut R) -> Result<String> {
    let lo = i64::from(r.u8()?);
    if lo == 0 {
        return Ok("[0.0,0.0,0.0]".to_owned());
    }
    let mid = i64::from(r.u8()?);
    let hi = i64::from(r.i32()? as u32);
    let bits = hi << 16 | mid << 8 | lo;
    let mut scale = lo & 3;
    if lo & 4 != 0 {
        let high = r.vi()?;
        ensure(high >= 0, "invalid LP scale")?;
        scale |= i64::from(high) << 2;
    }
    ensure(scale > 0, "zero LP scale")?;
    let v = [3, 18, 33].map(|shift| {
        (((bits >> shift & 32767) as f64).min(32766.0) * 2.0 / 32766.0 - 1.0) * scale as f64
    });
    serde_json::to_string(&v).map_err(|e| e.to_string())
}
const RELATIVES: [&str; 9] = [
    "x",
    "y",
    "z",
    "y_rot",
    "x_rot",
    "delta_x",
    "delta_y",
    "delta_z",
    "rotate_delta",
];
pub(super) fn relatives_write(w: &mut PacketWriter, values: &[String]) -> Result<()> {
    let mut bits = 0;
    for value in values {
        let normalized = value.to_ascii_lowercase().replace('-', "_");
        let i = RELATIVES
            .iter()
            .position(|v| *v == normalized)
            .ok_or("unknown relative movement flag")?;
        ensure(bits & (1 << i) == 0, "duplicate relative movement flag")?;
        bits |= 1 << i;
    }
    w.i32(bits);
    Ok(())
}
pub(super) fn relatives_read(r: &mut R) -> Result<Vec<String>> {
    let bits = r.i32()?;
    ensure(bits & !0x1ff == 0, "unknown relative movement bits")?;
    Ok(RELATIVES
        .iter()
        .enumerate()
        .filter(|(i, _)| bits & (1 << i) != 0)
        .map(|(_, s)| (*s).to_owned())
        .collect())
}
pub(super) fn delta_write(w: &mut PacketWriter, v: (f64, f64, f64), on_ground: bool) -> Result<()> {
    w.varint(i32::from(on_ground));
    for v in [v.0, v.1, v.2] {
        let wire = v * 4096.0;
        ensure(
            wire.is_finite() && wire.fract() == 0.0 && (-32768.0..=32767.0).contains(&wire),
            "relative delta must be an exact signed short / 4096",
        )?;
        w.i16(wire as i16);
    }
    Ok(())
}
pub(super) fn delta_read(r: &mut R) -> Result<((f64, f64, f64), bool)> {
    let flags = r.vi()?;
    ensure(
        flags == 0 || flags == 1,
        "stepped entity movement is not representable in v0.1",
    )?;
    Ok((
        (
            f64::from(r.i16()?) / 4096.0,
            f64::from(r.i16()?) / 4096.0,
            f64::from(r.i16()?) / 4096.0,
        ),
        flags != 0,
    ))
}
pub(super) fn dimension_type(dimension: &str) -> Result<i32> {
    let name = match dimension {
        "minecraft:overworld" => "minecraft:overworld",
        "minecraft:the_nether" => "minecraft:the_nether",
        "minecraft:the_end" => "minecraft:the_end",
        _ => {
            return Err(
                "v0.1 omits dimension type: only vanilla dimension names can infer it".to_owned(),
            );
        }
    };
    registry_id("minecraft:dimension_type", name)
}
pub(super) fn spawn_write(w: &mut PacketWriter, p: &wit::PlayerSpawnData) -> Result<()> {
    ensure(
        p.hashed_seed == 0 && !p.debug,
        "26.4 has no hashed seed/debug spawn fields",
    )?;
    ensure(
        p.game_mode < 4 && (p.previous_gamemode < 4 || p.previous_gamemode == 255),
        "invalid game mode",
    )?;
    w.varint(dimension_type(&p.dimension)?);
    identifier(w, &p.dimension)?;
    w.varint(i32::from(p.game_mode))
        .varint(if p.previous_gamemode == 255 {
            0
        } else {
            i32::from(p.previous_gamemode) + 1
        })
        .bool(p.is_flat);
    optional(w, p.death_dimension_name.as_ref(), |w, (d, p)| {
        identifier(w, d)?;
        pos(w, *p)
    })?;
    w.varint(p.portal_cooldown).varint(p.sealevel);
    Ok(())
}
pub(super) fn spawn_read(r: &mut R) -> Result<wit::PlayerSpawnData> {
    let kind = r.vi()?;
    let dimension = r.id()?;
    ensure(
        kind == dimension_type(&dimension)?,
        "non-default dimension type not representable in v0.1",
    )?;
    let game_mode = r.vi()?;
    let previous = r.vi()?;
    ensure(
        (0..4).contains(&game_mode) && (0..=4).contains(&previous),
        "invalid game mode",
    )?;
    Ok(wit::PlayerSpawnData {
        dimension,
        hashed_seed: 0,
        game_mode: game_mode as u8,
        previous_gamemode: if previous == 0 {
            255
        } else {
            (previous - 1) as u8
        },
        debug: false,
        is_flat: r.boolean()?,
        death_dimension_name: r.optional(|r| Ok((r.id()?, r.pos()?)))?,
        portal_cooldown: r.vi()?,
        sealevel: r.vi()?,
    })
}
pub(super) fn light_write(w: &mut PacketWriter, p: &wit::LightData) -> Result<()> {
    ensure(!p.trust_edges, "26.4 has no trust-edges flag")?;
    for values in [
        &p.sky_light_mask,
        &p.block_light_mask,
        &p.empty_sky_light_mask,
        &p.empty_block_light_mask,
    ] {
        count(w, values.len())?;
        for value in values {
            w.i64(*value);
        }
    }
    for values in [&p.sky_light_arrays, &p.block_light_arrays] {
        count(w, values.len())?;
        for value in values {
            ensure(value.len() == 2048, "light arrays must have 2048 bytes")?;
            blob(w, value)?;
        }
    }
    Ok(())
}
pub(super) fn light_read(r: &mut R) -> Result<wit::LightData> {
    let sky_light_mask = r.list(8, R::i64)?;
    let block_light_mask = r.list(8, R::i64)?;
    let empty_sky_light_mask = r.list(8, R::i64)?;
    let empty_block_light_mask = r.list(8, R::i64)?;
    let arrays = |r: &mut R| {
        r.list(1, |r| {
            let v = r.blob()?;
            ensure(v.len() == 2048, "invalid light array")?;
            Ok(v)
        })
    };
    Ok(wit::LightData {
        trust_edges: false,
        sky_light_mask,
        block_light_mask,
        empty_sky_light_mask,
        empty_block_light_mask,
        sky_light_arrays: arrays(r)?,
        block_light_arrays: arrays(r)?,
    })
}
pub(super) fn sound_write(w: &mut PacketWriter, s: &str) -> Result<()> {
    if let Some(id) = s.strip_prefix("registry:") {
        let id = id.parse::<i32>().map_err(|_| "invalid sound registry ID")?;
        ensure((0..i32::MAX).contains(&id), "invalid sound registry ID")?;
        w.varint(id + 1);
    } else if s.starts_with('{') {
        let v: serde_json::Value = serde_json::from_str(s).map_err(|_| "invalid sound JSON")?;
        let name = v
            .get("id")
            .and_then(|v| v.as_str())
            .ok_or("sound JSON needs id")?;
        let range = v.get("range").and_then(|v| v.as_f64());
        w.varint(0);
        identifier(w, name)?;
        w.bool(range.is_some());
        if let Some(range) = range {
            ensure(
                range.is_finite() && range >= 0.0 && range <= f64::from(f32::MAX),
                "invalid sound range",
            )?;
            w.f32(range as f32);
        }
    } else {
        w.varint(0);
        identifier(w, s)?;
        w.bool(false);
    }
    Ok(())
}
pub(super) fn sound_read(r: &mut R) -> Result<String> {
    match r.vi()? {
        0 => {
            let name = r.id()?;
            if r.boolean()? {
                let range = r.f32()?;
                ensure(range.is_finite() && range >= 0.0, "invalid sound range")?;
                Ok(serde_json::json!({"id":name,"range":range}).to_string())
            } else {
                Ok(name)
            }
        }
        n if n > 0 => Ok(format!("registry:{}", n - 1)),
        _ => Err("invalid sound holder".to_owned()),
    }
}
pub(super) fn base64_encode(bytes: &[u8]) -> String {
    const ALPHABET: &[u8; 64] = b"ABCDEFGHIJKLMNOPQRSTUVWXYZabcdefghijklmnopqrstuvwxyz0123456789+/";
    let mut s = String::new();
    for bytes in bytes.chunks(3) {
        let n = (u32::from(bytes[0]) << 16)
            | (u32::from(*bytes.get(1).unwrap_or(&0)) << 8)
            | u32::from(*bytes.get(2).unwrap_or(&0));
        s.push(ALPHABET[(n >> 18) as usize] as char);
        s.push(ALPHABET[(n >> 12 & 63) as usize] as char);
        s.push(if bytes.len() > 1 {
            ALPHABET[(n >> 6 & 63) as usize] as char
        } else {
            '='
        });
        s.push(if bytes.len() > 2 {
            ALPHABET[(n & 63) as usize] as char
        } else {
            '='
        });
    }
    s
}
pub(super) fn base64_decode(s: &str) -> Result<Vec<u8>> {
    const ALPHABET: &[u8; 64] = b"ABCDEFGHIJKLMNOPQRSTUVWXYZabcdefghijklmnopqrstuvwxyz0123456789+/";
    ensure(s.len().is_multiple_of(4), "invalid base64 length")?;
    let mut bytes = Vec::new();
    for (i, part) in s.as_bytes().as_chunks::<4>().0.iter().enumerate() {
        let mut n = 0u32;
        let mut pads = 0;
        for &b in part {
            n <<= 6;
            if b == b'=' {
                pads += 1;
            } else {
                ensure(pads == 0, "invalid base64 padding")?;
                n |= ALPHABET
                    .iter()
                    .position(|v| *v == b)
                    .ok_or("invalid base64")? as u32;
            }
        }
        ensure(
            pads <= 2 && (pads == 0 || (i + 1) * 4 == s.len()),
            "invalid base64 padding",
        )?;
        bytes.push((n >> 16) as u8);
        if pads < 2 {
            bytes.push((n >> 8) as u8);
        }
        if pads == 0 {
            bytes.push(n as u8);
        }
    }
    ensure(base64_encode(&bytes) == s, "noncanonical base64")?;
    Ok(bytes)
}
