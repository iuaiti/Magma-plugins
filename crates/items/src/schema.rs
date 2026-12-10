use calcite_codec::DataResult;
use calcite_nbt::Tag;
use calcite_protocol::{DecodeError, Reader};

use crate::decode::Context;
use crate::value::{Patch, Value};

pub enum Schema {
    Unit,
    Bool,
    Int { min: i32, max: i32, wire: IntWire, check: Check },
    UnsignedByte,
    Long,
    Float(Option<FloatRange>),
    Double,
    String { max: usize, rule: StringRule },
    Identifier,
    Text,
    Compound { flattened_first: bool },
    Ints { len: usize, packed: bool },
    Item,
    Reference { registry: &'static str, holder: bool },
    Holder { registry: &'static str, inline: &'static Schema },
    HolderSet { registry: &'static str },
    Enum(&'static [(&'static str, i32)], EnumWire),
    List(ListShape),
    CompactList(ListShape),
    Map { key: &'static Schema, value: &'static Schema },
    Record(&'static [Field]),
    Either { first: &'static Schema, second: &'static Schema, tagged: bool },
    Legacy { legacy: &'static Schema, inner: &'static Schema },
    Checked { inner: &'static Schema, check: fn(&Value) -> Result<(), String> },
    Lift { inner: &'static Schema, into: fn(Value) -> Result<Value, String> },
    Dispatch { key: &'static str, by: DispatchKey, cases: &'static [Case] },
    Components { exact: bool },
    Custom(&'static dyn Custom),
}

#[derive(Clone, Copy, PartialEq, Eq)]
pub enum IntWire {
    VarInt,
    Fixed,
}

#[derive(Clone, Copy)]
pub enum Check {
    Within,
    NonNegative,
    Positive,
    Outside,
}

#[derive(Clone, Copy)]
pub struct FloatRange {
    pub min: f32,
    pub max: f32,
    pub exclusive: bool,
    pub check: Check,
}

#[derive(Clone, Copy, PartialEq, Eq)]
pub enum EnumWire {
    Zero,
    Clamp,
    Wrap,
    Bool,
}

#[derive(Clone, Copy)]
pub enum DispatchKey {
    Registry(&'static str),
    Name,
}

#[derive(Clone, Copy, PartialEq, Eq)]
pub enum Bounds {
    Range,
    NonEmpty,
    Exact(usize),
}

#[derive(Clone, Copy, PartialEq, Eq)]
pub enum StringRule {
    Any,
    PlayerName,
}

pub struct ListShape {
    pub element: &'static Schema,
    pub min: usize,
    pub max: usize,
    pub bounds: Bounds,
    pub distinct: bool,
    pub counted: bool,
}

pub struct Field {
    pub name: &'static str,
    pub schema: &'static Schema,
    pub presence: Presence,
}

pub enum Presence {
    Required,
    Optional,
    Lenient,
    Default(Preset),
    Always(Preset),
    LenientDefault(Preset),
    Fallback(usize),
    Inline,
}

pub enum Preset {
    Bool(bool),
    Int(i32),
    Long(i64),
    Float(f32),
    Enum(u16),
    EmptyList,
    EmptyPatch,
    Built(fn() -> Value),
}

pub struct Case {
    pub name: &'static str,
    pub wire: i32,
    pub body: &'static Schema,
}

pub trait Custom: Sync {
    fn decode<'a>(&self, context: &dyn Context, tag: &'a Tag) -> DataResult<'a, Value>;
    fn write(&self, value: &Value, out: &mut Vec<u8>);
    fn to_nbt(&self, value: &Value) -> Tag;
    fn read(&self, reader: &mut Reader) -> Result<Value, DecodeError>;

    fn hash(&self, value: &Value) -> u32 {
        crate::hash::nbt(&self.to_nbt(value))
    }
}

impl Preset {
    pub fn value(&self) -> Value {
        match *self {
            Preset::Bool(value) => Value::Bool(value),
            Preset::Int(value) => Value::Int(value),
            Preset::Long(value) => Value::Long(value),
            Preset::Float(value) => Value::Float(value),
            Preset::Enum(index) => Value::Enum(index),
            Preset::EmptyList => Value::List(Vec::new()),
            Preset::EmptyPatch => Value::Patch(Patch::default()),
            Preset::Built(build) => build(),
        }
    }
}

impl Presence {
    pub fn optional_on_wire(&self) -> bool {
        matches!(self, Presence::Optional | Presence::Lenient)
    }
}

pub const fn required(name: &'static str, schema: &'static Schema) -> Field {
    Field {
        name,
        schema,
        presence: Presence::Required,
    }
}

pub const fn optional(name: &'static str, schema: &'static Schema) -> Field {
    Field {
        name,
        schema,
        presence: Presence::Optional,
    }
}

pub const fn lenient(name: &'static str, schema: &'static Schema) -> Field {
    Field {
        name,
        schema,
        presence: Presence::Lenient,
    }
}

pub const fn defaulted(name: &'static str, schema: &'static Schema, preset: Preset) -> Field {
    Field {
        name,
        schema,
        presence: Presence::Default(preset),
    }
}

pub const fn always(name: &'static str, schema: &'static Schema, preset: Preset) -> Field {
    Field {
        name,
        schema,
        presence: Presence::Always(preset),
    }
}

pub const fn fallback(name: &'static str, schema: &'static Schema, index: usize) -> Field {
    Field {
        name,
        schema,
        presence: Presence::Fallback(index),
    }
}

pub const fn lenient_defaulted(name: &'static str, schema: &'static Schema, preset: Preset) -> Field {
    Field {
        name,
        schema,
        presence: Presence::LenientDefault(preset),
    }
}

pub const fn inline(schema: &'static Schema) -> Field {
    Field {
        name: "",
        schema,
        presence: Presence::Inline,
    }
}

pub const fn list(element: &'static Schema) -> Schema {
    Schema::List(ListShape {
        element,
        min: 0,
        max: usize::MAX,
        bounds: Bounds::Range,
        distinct: false,
        counted: true,
    })
}

pub const fn list_up_to(element: &'static Schema, max: usize) -> Schema {
    Schema::List(ListShape {
        element,
        min: 0,
        max,
        bounds: Bounds::Range,
        distinct: false,
        counted: true,
    })
}

pub const fn reference(registry: &'static str) -> Schema {
    Schema::Reference {
        registry,
        holder: false,
    }
}

pub const fn string(max: usize) -> Schema {
    Schema::String {
        max,
        rule: StringRule::Any,
    }
}

pub const fn int_range(min: i32, max: i32) -> Schema {
    checked_int(min, max, Check::Within)
}

pub const fn checked_int(min: i32, max: i32, check: Check) -> Schema {
    Schema::Int {
        min,
        max,
        wire: IntWire::VarInt,
        check,
    }
}

pub const fn float_range(min: f32, max: f32) -> Schema {
    checked_float(min, max, false, Check::Within)
}

pub const fn checked_float(min: f32, max: f32, exclusive: bool, check: Check) -> Schema {
    Schema::Float(Some(FloatRange {
        min,
        max,
        exclusive,
        check,
    }))
}
