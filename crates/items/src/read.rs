use calcite_nbt::{Accounter, Tag, read_any_prefix};
use calcite_protocol::{DecodeError, Reader};

use crate::components;
use crate::decode::{Stored, decode};
use crate::registries;
use crate::schema::{Bounds, DispatchKey, EnumWire, IntWire, Schema};
use crate::value::{Patch, Value};

const ITEMS: &str = "minecraft:item";
const COMPONENT_TYPES: &str = "minecraft:data_component_type";
pub const UNBOUNDED: usize = i32::MAX as usize;
const WIRE_STRING_MAX: usize = 32767;

pub fn read(schema: &Schema, reader: &mut Reader) -> Result<Value, DecodeError> {
    Ok(match schema {
        Schema::Unit => Value::Unit,
        Schema::Bool => Value::Bool(reader.bool()?),
        Schema::Int {
            wire: IntWire::Fixed, ..
        } => Value::Int(reader.i32()?),
        Schema::Int { .. } | Schema::UnsignedByte => Value::Int(reader.varint()?),
        Schema::Long => Value::Long(reader.i64()?),
        Schema::Float(_) => Value::Float(reader.f32()?),
        Schema::Double => Value::Double(reader.f64()?),
        Schema::String { max, .. } => Value::String(reader.utf((*max).min(WIRE_STRING_MAX))?),
        Schema::Identifier => Value::String(reader.identifier()?),
        Schema::Text | Schema::Compound { .. } => decoded(schema, &tag(reader)?)?,
        Schema::Ints { len, packed: false } => {
            Value::List((0..*len).map(|_| reader.i32().map(Value::Int)).collect::<Result<_, _>>()?)
        }
        Schema::Ints { packed: true, .. } => {
            let packed = reader.i64()?;
            let [x, y, z] = [packed >> 38, packed << 52 >> 52, packed << 26 >> 38];
            Value::List([x, y, z].map(|axis| Value::Int(axis as i32)).to_vec())
        }
        Schema::Item => Value::Reference(entry(ITEMS, reader.varint()?)?),
        Schema::Reference { registry, holder } => {
            Value::Reference(entry(registry, reader.varint()? - i32::from(*holder))?)
        }
        Schema::Holder { registry, inline } => match reader.varint()? {
            0 => Value::Inline(Box::new(read(inline, reader)?)),
            id => Value::Reference(entry(registry, id - 1)?),
        },
        Schema::HolderSet { registry } => match reader.varint()? {
            0 => Value::Named(reader.identifier()?),
            count => {
                let mut entries = Vec::new();
                for _ in 1..count {
                    entries.push(Value::Reference(entry(registry, reader.varint()?)?));
                }
                Value::List(entries)
            }
        },
        Schema::Enum(names, form) => Value::Enum(enum_index(names, *form, reader)?),
        Schema::List(shape) | Schema::CompactList(shape) => {
            let count = match shape.bounds {
                Bounds::Exact(count) if !shape.counted => count,
                _ => reader.length(shape.max.min(UNBOUNDED))?,
            };
            Value::List((0..count).map(|_| read(shape.element, reader)).collect::<Result<_, _>>()?)
        }
        Schema::Map { key, value } => {
            let count = reader.length(UNBOUNDED)?;
            let mut entries: Vec<(Value, Value)> = Vec::new();
            for _ in 0..count {
                let (entry_key, entry_value) = (read(key, reader)?, read(value, reader)?);
                match entries.iter_mut().find(|(existing, _)| *existing == entry_key) {
                    Some((_, slot)) => *slot = entry_value,
                    None => entries.push((entry_key, entry_value)),
                }
            }
            Value::Map(entries)
        }
        Schema::Record(fields) => {
            let mut values = Vec::with_capacity(fields.len());
            for field in *fields {
                if field.presence.optional_on_wire() && !reader.bool()? {
                    values.push(Value::Absent);
                } else {
                    values.push(read(field.schema, reader)?);
                }
            }
            Value::Record(values)
        }
        Schema::Either { first, tagged: false, .. } => read(first, reader)?,
        Schema::Either { first, second, .. } => match reader.bool()? {
            true => Value::Choice(0, Box::new(read(first, reader)?)),
            false => Value::Choice(1, Box::new(read(second, reader)?)),
        },
        Schema::Legacy { inner, .. } | Schema::Checked { inner, .. } => read(inner, reader)?,
        Schema::Lift { inner, into } => into(read(inner, reader)?).map_err(|_| DecodeError::BadNbt)?,
        Schema::Dispatch { cases, by, .. } => {
            let wire = reader.varint()?;
            let index = match cases.iter().position(|case| case.wire == wire) {
                Some(index) => index,
                None if matches!(by, DispatchKey::Name) => zero_index(cases.iter().map(|case| case.wire)),
                None => return Err(DecodeError::BadEnum),
            };
            Value::Choice(index as u16, Box::new(read(cases[index].body, reader)?))
        }
        Schema::Components { exact } => Value::Patch(patch(reader, *exact, false)?),
        Schema::Custom(custom) => custom.read(reader)?,
    })
}

fn enum_index(names: &[(&str, i32)], form: EnumWire, reader: &mut Reader) -> Result<u16, DecodeError> {
    let last = names.len() as i32 - 1;
    let wire = match form {
        EnumWire::Bool => i32::from(reader.bool()?),
        EnumWire::Clamp => reader.varint()?.clamp(0, last),
        EnumWire::Wrap => reader.varint()?.rem_euclid(last + 1),
        EnumWire::Zero => reader.varint()?,
    };
    Ok(match names.iter().position(|(_, id)| *id == wire) {
        Some(index) => index,
        None => zero_index(names.iter().map(|(_, id)| *id)),
    } as u16)
}

fn zero_index(mut wires: impl Iterator<Item = i32>) -> usize {
    wires.position(|wire| wire == 0).expect("an id-mapped enum has an entry with id 0")
}

pub fn tag(reader: &mut Reader) -> Result<Tag, DecodeError> {
    let mut accounter = Accounter::default_quota();
    let (tag, used) = read_any_prefix(reader.upcoming(), &mut accounter).map_err(|_| DecodeError::BadNbt)?;
    reader.bytes(used)?;
    tag.ok_or(DecodeError::BadNbt)
}

pub fn decoded(schema: &Schema, tag: &Tag) -> Result<Value, DecodeError> {
    decode(&Stored, schema, tag).into_result().map_err(|_| DecodeError::BadNbt)
}

fn entry(registry: &str, id: i32) -> Result<u32, DecodeError> {
    u32::try_from(id)
        .ok()
        .filter(|id| registries::contains(registry, *id))
        .ok_or(DecodeError::BadEnum)
}

pub fn patch(reader: &mut Reader, exact: bool, delimited: bool) -> Result<Patch, DecodeError> {
    let added = reader.varint()?;
    let removed = if exact { 0 } else { reader.varint()? };
    let mut patch = Patch::default();
    for _ in 0..added {
        let id = component_id(reader)?;
        let value = if delimited {
            let length = reader.length(UNBOUNDED)?;
            component_value(id, &mut Reader::new(reader.bytes(length)?))?
        } else {
            component_value(id, reader)?
        };
        put(&mut patch, id, Some(value));
    }
    for _ in 0..removed {
        let id = component_id(reader)?;
        put(&mut patch, id, None);
    }
    Ok(patch)
}

fn put(patch: &mut Patch, id: u16, value: Option<Value>) {
    match patch.0.iter_mut().find(|(existing, _)| *existing == id) {
        Some((_, slot)) => *slot = value,
        None => patch.0.push((id, value)),
    }
}

fn component_id(reader: &mut Reader) -> Result<u16, DecodeError> {
    Ok(entry(COMPONENT_TYPES, reader.varint()?)? as u16)
}

pub(crate) fn component_value(id: u16, reader: &mut Reader) -> Result<Value, DecodeError> {
    let component = components::component(id);
    if component.nbt_on_wire {
        decoded(component.schema, &tag(reader)?)
    } else {
        read(component.schema, reader)
    }
}

pub fn item(reader: &mut Reader) -> Result<u32, DecodeError> {
    entry(ITEMS, reader.varint()?)
}
