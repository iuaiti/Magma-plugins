#![forbid(unsafe_code)]
#![deny(clippy::all)]

use calcite_brigadier::StringReader;
use calcite_items::ItemStack;
use calcite_nbt::{Accounter, Compound, Tag};
use calcite_protocol::{DecodeError, PacketWriter, Reader};

use crate::plugin::bindings::generated::pumpkin::plugin::uuid::Uuid;

pub(super) const MAX_STRING: usize = 32767;

// Reader::utf deliberately replaces malformed UTF-8. A plugin projection must not lose it.
pub(super) fn text(reader: &mut Reader<'_>, max: usize) -> Result<String, DecodeError> {
    let size = reader.length(max * 3)?;
    let value = std::str::from_utf8(reader.bytes(size)?).map_err(|_| DecodeError::Rejected)?;
    if value.encode_utf16().count() > max {
        return Err(DecodeError::StringTooLong);
    }
    Ok(value.to_owned())
}

pub(super) fn identifier(reader: &mut Reader<'_>) -> Result<String, DecodeError> {
    let value = text(reader, MAX_STRING)?;
    calcite_data::identifier::parse(&value).ok_or(DecodeError::BadIdentifier)?;
    Ok(value)
}

pub(super) fn string(writer: &mut PacketWriter, value: &str, max: usize) -> Result<(), String> {
    writer
        .utf(value, max)
        .map_err(|error| format!("invalid packet string: {error:?}"))?;
    Ok(())
}

pub(super) fn write_identifier(writer: &mut PacketWriter, value: &str) -> Result<(), String> {
    calcite_data::identifier::parse(value).ok_or_else(|| format!("invalid identifier: {value}"))?;
    string(writer, value, MAX_STRING)
}

pub(super) fn boolean(reader: &mut Reader<'_>) -> Result<bool, DecodeError> {
    match reader.u8()? {
        0 => Ok(false),
        1 => Ok(true),
        _ => Err(DecodeError::Rejected),
    }
}

pub(super) fn position(reader: &mut Reader<'_>) -> Result<(i32, i32, i32), DecodeError> {
    let [x, y, z] = calcite_protocol::play::unpack_block_position(reader.i64()?);
    Ok((x, y, z))
}

pub(super) fn write_position(
    writer: &mut PacketWriter,
    (x, y, z): (i32, i32, i32),
) -> Result<(), String> {
    if !(-33_554_432..=33_554_431).contains(&x)
        || !(-33_554_432..=33_554_431).contains(&z)
        || !(-2048..=2047).contains(&y)
    {
        return Err("block position is outside the packed coordinate range".to_owned());
    }
    writer.i64(calcite_protocol::play::pack_position([x, y, z]));
    Ok(())
}

pub(super) fn vec3(reader: &mut Reader<'_>) -> Result<(f64, f64, f64), DecodeError> {
    Ok((reader.f64()?, reader.f64()?, reader.f64()?))
}

pub(super) fn write_vec3(writer: &mut PacketWriter, (x, y, z): (f64, f64, f64)) {
    writer.f64(x).f64(y).f64(z);
}

pub(super) fn uuid(reader: &mut Reader<'_>) -> Result<Uuid, DecodeError> {
    let id = reader.uuid()?;
    Ok(Uuid {
        high: (id >> 64) as u64,
        low: id as u64,
    })
}

pub(super) fn native_uuid(id: &Uuid) -> u128 {
    u128::from(id.high) << 64 | u128::from(id.low)
}

pub(super) fn optional_id(reader: &mut Reader<'_>) -> Result<Option<i32>, DecodeError> {
    Ok(if boolean(reader)? {
        Some(reader.varint()?)
    } else {
        None
    })
}

pub(super) fn write_optional_id(writer: &mut PacketWriter, value: Option<i32>) {
    writer.bool(value.is_some());
    if let Some(value) = value {
        writer.varint(value);
    }
}

pub(super) fn count(writer: &mut PacketWriter, value: usize, max: usize) -> Result<(), String> {
    if value > max {
        return Err(format!("too many packet entries: {value} (maximum {max})"));
    }
    writer
        .varint(i32::try_from(value).map_err(|_| "packet entry count exceeds VarInt".to_owned())?);
    Ok(())
}

pub(super) fn bytes(writer: &mut PacketWriter, value: &[u8], max: usize) -> Result<(), String> {
    count(writer, value.len(), max)?;
    writer.bytes(value);
    Ok(())
}

pub(super) fn fixed(writer: &mut PacketWriter, value: &[u8], size: usize) -> Result<(), String> {
    if value.len() != size {
        return Err(format!("expected {size} bytes, received {}", value.len()));
    }
    writer.bytes(value);
    Ok(())
}

pub(super) fn short(value: i32) -> Result<i16, String> {
    i16::try_from(value).map_err(|_| format!("slot {value} is outside the signed short range"))
}

pub(super) fn ordinal(value: i32, count: i32) -> Result<(), String> {
    if (0..count).contains(&value) {
        Ok(())
    } else {
        Err(format!("invalid enum ordinal {value}; expected 0..{count}"))
    }
}

pub(super) fn parse_snbt(value: &str) -> Result<Tag, String> {
    let mut reader = StringReader::new(value);
    let tag = calcite_snbt::parse::<calcite_snbt::Problem>(&mut reader)
        .map_err(|_| "invalid SNBT packet field".to_owned())?;
    reader.skip_whitespace();
    if reader.can_read() {
        return Err("trailing data in SNBT packet field".to_owned());
    }
    Ok(tag)
}

pub(super) fn component(reader: &mut Reader<'_>) -> Result<String, DecodeError> {
    let original = reader.upcoming();
    let (tag, size) = calcite_nbt::read_any_prefix(original, &mut Accounter::new(2_097_152))
        .map_err(|_| DecodeError::BadNbt)?;
    let tag = tag.ok_or(DecodeError::BadNbt)?;
    reader.bytes(size)?;
    let text = tag.to_string();
    let rebuilt = parse_snbt(&text).map_err(|_| DecodeError::BadNbt)?;
    let mut bytes = Vec::new();
    calcite_nbt::write_any(Some(&rebuilt), &mut bytes);
    // SNBT cannot retain duplicate compound keys, signed zero, or every NaN payload.
    if bytes != original[..size] {
        return Err(DecodeError::Rejected);
    }
    Ok(text)
}

pub(super) fn write_component(writer: &mut PacketWriter, value: &str) -> Result<(), String> {
    writer
        .checked_nbt(&parse_snbt(value)?)
        .map_err(|error| format!("invalid NBT component: {error:?}"))?;
    Ok(())
}

// Ordinary items use canonical SNBT {id,count,components}; {} is the empty stack.
pub(super) fn creative_item(bytes: &[u8]) -> Result<String, DecodeError> {
    let stack = ItemStack::read_untrusted(bytes)?;
    let text = stack
        .as_ref()
        .map_or_else(|| "{}".to_owned(), |stack| stack.encode().to_string());
    let rebuilt = write_creative_item(&text).map_err(|_| DecodeError::BadNbt)?;
    if rebuilt != bytes {
        return Err(DecodeError::Rejected);
    }
    Ok(text)
}

pub(super) fn write_creative_item(value: &str) -> Result<Vec<u8>, String> {
    let tag = parse_snbt(value)?;
    if matches!(&tag, Tag::Compound(compound) if compound.is_empty()) {
        return Ok(vec![0]);
    }
    let stack = match ItemStack::decode_reported(&tag) {
        calcite_codec::DataResult::Success(stack) => stack,
        calcite_codec::DataResult::Error(_, _) => return Err("invalid item stack SNBT".to_owned()),
    };
    let mut bytes = Vec::new();
    ItemStack::write_untrusted(Some(&stack), &mut bytes);
    ItemStack::read_untrusted(&bytes)
        .map_err(|error| format!("invalid creative item: {error:?}"))?;
    Ok(bytes)
}

fn registry_name(registry: &str, id: i32) -> Result<String, DecodeError> {
    usize::try_from(id)
        .ok()
        .and_then(|id| calcite_data::registry(registry)?.name_of(id))
        .map(str::to_owned)
        .ok_or(DecodeError::BadEnum)
}

fn registry_id(registry: &str, name: &str) -> Result<i32, String> {
    let normalized = calcite_data::identifier::parse(name)
        .ok_or_else(|| format!("invalid identifier: {name}"))?;
    calcite_data::registry(registry)
        .and_then(|registry| registry.id_of(&normalized))
        .and_then(|id| i32::try_from(id).ok())
        .ok_or_else(|| format!("unknown {registry} entry {name}"))
}

// Hashed click items are not full stacks: SNBT {id,count,added:{component:hash},removed:[component]}.
pub(super) fn hashed_item(reader: &mut Reader<'_>) -> Result<String, DecodeError> {
    if !boolean(reader)? {
        return Ok("{}".to_owned());
    }
    let id = registry_name("minecraft:item", reader.varint()?)?;
    let count = reader.varint()?;
    let mut added = Compound::default();
    for _ in 0..reader.length(256)? {
        let component = registry_name("minecraft:data_component_type", reader.varint()?)?;
        if added.insert(component, Tag::Int(reader.i32()?)).is_some() {
            return Err(DecodeError::Rejected);
        }
    }
    let mut removed = Vec::new();
    for _ in 0..reader.length(256)? {
        removed.push(Tag::String(registry_name(
            "minecraft:data_component_type",
            reader.varint()?,
        )?));
    }
    Ok(Tag::Compound(
        [
            ("id".to_owned(), Tag::String(id)),
            ("count".to_owned(), Tag::Int(count)),
            ("added".to_owned(), Tag::Compound(added)),
            ("removed".to_owned(), Tag::List(removed)),
        ]
        .into_iter()
        .collect(),
    )
    .to_string())
}

pub(super) fn write_hashed_item(writer: &mut PacketWriter, value: &str) -> Result<(), String> {
    let Tag::Compound(root) = parse_snbt(value)? else {
        return Err("hashed item must be an SNBT compound".to_owned());
    };
    if root.is_empty() {
        writer.bool(false);
        return Ok(());
    }
    if root.len() != 4 {
        return Err("hashed item requires exactly id, count, added and removed".to_owned());
    }
    let item = registry_id(
        "minecraft:item",
        root.string("id").ok_or("hashed item requires id")?,
    )?;
    let Some(Tag::Int(amount)) = root.get("count") else {
        return Err("hashed item requires an integer count".to_owned());
    };
    let Some(Tag::Compound(added)) = root.get("added") else {
        return Err("hashed item requires added compound".to_owned());
    };
    let Some(Tag::List(removed)) = root.get("removed") else {
        return Err("hashed item requires removed list".to_owned());
    };
    writer.bool(true).varint(item).varint(*amount);
    count(writer, added.len(), 256)?;
    for (name, hash) in added.iter() {
        let Tag::Int(hash) = hash else {
            return Err("hashed component value must be an integer hash".to_owned());
        };
        writer
            .varint(registry_id("minecraft:data_component_type", name)?)
            .i32(*hash);
    }
    count(writer, removed.len(), 256)?;
    for name in removed {
        let Tag::String(name) = name else {
            return Err("removed component must be an identifier string".to_owned());
        };
        writer.varint(registry_id("minecraft:data_component_type", name)?);
    }
    Ok(())
}

// 26.4 INTERACT uses the native LP Vec3, not the old type + optional float target.
pub(super) fn lp_vec3(reader: &mut Reader<'_>) -> Result<(f64, f64, f64), DecodeError> {
    let low = i64::from(reader.u8()?);
    if low == 0 {
        return Ok((0.0, 0.0, 0.0));
    }
    let middle = i64::from(reader.u8()?);
    let high = i64::from(reader.i32()? as u32);
    let bits = high << 16 | middle << 8 | low;
    let mut scale = low & 3;
    if low & 4 != 0 {
        scale |= (i64::from(reader.varint()?) & 0xffff_ffff) << 2;
    }
    let unpack = |shift: u32| ((bits >> shift & 32767) as f64).min(32766.0) * 2.0 / 32766.0 - 1.0;
    Ok((
        unpack(3) * scale as f64,
        unpack(18) * scale as f64,
        unpack(33) * scale as f64,
    ))
}

pub(super) const ROTATIONS: [&str; 4] = [
    "none",
    "clockwise_90",
    "clockwise_180",
    "counterclockwise_90",
];

pub(super) fn named_ordinal(value: &str, names: &[&str]) -> Result<i32, String> {
    names
        .iter()
        .position(|&name| name == value)
        .map(|index| index as i32)
        .ok_or_else(|| format!("unknown enum value: {value}"))
}
