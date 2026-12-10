use calcite_codec::{self as codec, DataResult, Either, either};
use calcite_data::{Block, BlockState};
use calcite_nbt::{Compound, Tag};
use calcite_protocol::{DecodeError, Reader, write_varint};

use crate::components::shared::{ARGB, DOUBLE, FLOAT, INT, NON_NEGATIVE_FLOAT, POSITIVE_INT, RGB, TEMPLATE, UUID};
use crate::decode::{Context, decode, identifier, lookup_built_in};
use crate::registries;
use crate::schema::{
    Bounds, Case, Check, Custom, DispatchKey, IntWire, ListShape, Preset, Schema, always, defaulted, float_range, required,
};
use crate::value::Value;
use crate::to_nbt::to_nbt;
use crate::write::write;

const PARTICLE_TYPES: &str = "minecraft:particle_type";
const BLOCKS: &str = "minecraft:block";
const ID: &str = "id";
const TYPE: &str = "type";
const PROPERTIES: &str = "properties";

static SIMPLE: Schema = Schema::Record(&[]);
static BLOCK: Schema = Schema::Record(&[required("block_state", &PARTICLE_STATE)]);
static COLOR: Schema = Schema::Record(&[required("color", &ARGB)]);
static SCALE: Schema = float_range(0.01, 4.0);
static DUST: Schema = Schema::Record(&[required("color", &RGB), required("scale", &SCALE)]);
static DUST_TRANSITION: Schema = Schema::Record(&[
    required("from_color", &RGB),
    required("to_color", &RGB),
    required("scale", &SCALE),
]);
static SPELL: Schema = Schema::Record(&[
    defaulted("color", &RGB, Preset::Int(-1)),
    defaulted("power", &FLOAT, Preset::Float(1.0)),
]);
static POWER: Schema = Schema::Record(&[always("power", &FLOAT, Preset::Float(1.0))]);
static SCULK_CHARGE: Schema = Schema::Record(&[required("roll", &FLOAT)]);
static SHRIEK: Schema = Schema::Record(&[required("delay", &INT)]);
static WATER_BLOCKS: Schema = Schema::Int {
    min: 1,
    max: i32::MAX,
    wire: IntWire::Fixed,
    check: Check::Positive,
};
static GEYSER: Schema = Schema::Record(&[required("water_blocks", &WATER_BLOCKS)]);
static GEYSER_BASE: Schema = Schema::Record(&[
    required("water_blocks", &WATER_BLOCKS),
    required("burst_impulse_base", &FLOAT),
]);
static POP_CHANCE: Schema = float_range(0.0, 1.0);
static BUBBLE_COLUMN_UP: Schema = Schema::Record(&[defaulted("pop_chance", &POP_CHANCE, Preset::Float(0.0))]);
static CURRENT_DOWN: Schema = Schema::Record(&[required("radius", &NON_NEGATIVE_FLOAT)]);
static ITEM: Schema = Schema::Record(&[required("item", &TEMPLATE)]);
pub(crate) static VEC3: Schema = Schema::List(ListShape {
    element: &DOUBLE,
    min: 0,
    max: usize::MAX,
    bounds: Bounds::Exact(3),
    distinct: false,
    counted: false,
});
static TRAIL: Schema = Schema::Record(&[
    required("target", &VEC3),
    required("color", &RGB),
    required("duration", &POSITIVE_INT),
]);
static BLOCK_POS: Schema = Schema::Ints { len: 3, packed: true };
static POSITION_SOURCE: Schema = Schema::Dispatch {
    key: "type",
    by: DispatchKey::Registry("minecraft:position_source_type"),
    cases: &[
        Case {
            name: "minecraft:block",
            wire: 0,
            body: &Schema::Record(&[required("pos", &BLOCK_POS)]),
        },
        Case {
            name: "minecraft:entity",
            wire: 1,
            body: &Schema::Record(&[required("source_entity", &UUID), defaulted("y_offset", &FLOAT, Preset::Float(0.0))]),
        },
    ],
};
static SAFE_POSITION_SOURCE: Schema = Schema::Lift {
    inner: &POSITION_SOURCE,
    into: block_sources_only,
};
static VIBRATION: Schema = Schema::Record(&[
    required("destination", &SAFE_POSITION_SOURCE),
    required("arrival_in_ticks", &INT),
]);
static PARTICLE_STATE: Schema = Schema::Custom(&ParticleState);

const OPTIONS: &[(&str, &Schema)] = &[
    ("minecraft:block", &BLOCK),
    ("minecraft:block_marker", &BLOCK),
    ("minecraft:falling_dust", &BLOCK),
    ("minecraft:dust_pillar", &BLOCK),
    ("minecraft:block_crumble", &BLOCK),
    ("minecraft:geyser", &GEYSER),
    ("minecraft:geyser_plume", &GEYSER),
    ("minecraft:geyser_base", &GEYSER_BASE),
    ("minecraft:geyser_poof", &GEYSER_BASE),
    ("minecraft:dragon_breath", &POWER),
    ("minecraft:dust", &DUST),
    ("minecraft:dust_color_transition", &DUST_TRANSITION),
    ("minecraft:effect", &SPELL),
    ("minecraft:instant_effect", &SPELL),
    ("minecraft:entity_effect", &COLOR),
    ("minecraft:tinted_leaves", &COLOR),
    ("minecraft:flash", &COLOR),
    ("minecraft:sculk_charge", &SCULK_CHARGE),
    ("minecraft:item", &ITEM),
    ("minecraft:vibration", &VIBRATION),
    ("minecraft:trail", &TRAIL),
    ("minecraft:shriek", &SHRIEK),
    ("minecraft:bubble_column_up", &BUBBLE_COLUMN_UP),
    ("minecraft:current_down", &CURRENT_DOWN),
];

fn options(particle: u32) -> &'static Schema {
    let name = registries::name_of(PARTICLE_TYPES, particle);
    OPTIONS
        .iter()
        .find(|(candidate, _)| *candidate == name)
        .map_or(&SIMPLE, |(_, schema)| schema)
}

pub fn decode_particle<'a>(context: &dyn Context, particle: u32, tag: &'a Tag) -> DataResult<'a, Value> {
    decode(context, options(particle), tag)
}

pub fn decode_typed_particle<'a>(context: &dyn Context, tag: &'a Tag) -> DataResult<'a, (u32, Value)> {
    codec::map(tag)
        .flat_map(|map| codec::field(map, TYPE, |name| identifier(name).flat_map(|name| lookup_built_in(PARTICLE_TYPES, name))))
        .flat_map(|particle| decode(context, options(particle), tag).map(|value| (particle, value)))
}

pub fn encode_typed_particle(particle: u32, value: &Value) -> Tag {
    let mut tag = Compound::new();
    tag.insert(TYPE.to_owned(), Tag::String(registries::name_of(PARTICLE_TYPES, particle).to_owned()));
    if let Tag::Compound(options) = to_nbt(options(particle), value) {
        tag.merge(&options);
    }
    Tag::Compound(tag.into_java_order())
}

pub fn write_particle(particle: u32, value: &Value, out: &mut Vec<u8>) {
    write_varint(out, particle as i32);
    write(options(particle), value, out);
}

pub fn check() -> Result<(), String> {
    match OPTIONS.iter().find(|(name, _)| registries::id_of(PARTICLE_TYPES, name).is_none()) {
        Some((name, _)) => Err(format!("{name} is not a particle type")),
        None => Ok(()),
    }
}

fn block_sources_only(source: Value) -> Result<Value, String> {
    match source {
        Value::Choice(1, _) => Err("Entity position sources are not allowed".to_owned()),
        block => Ok(block),
    }
}

struct ParticleState;

impl Custom for ParticleState {
    fn decode<'a>(&self, _: &dyn Context, tag: &'a Tag) -> DataResult<'a, Value> {
        let constant = || block_by_name(tag).map(Block::default_state);
        let primary = either(block_by_name(tag).map(Block::default_state), || full_state(tag)).map(Either::unwrap);
        either(primary, constant).map(|state| Value::Int(i32::from(Either::unwrap(state).id())))
    }

    fn write(&self, value: &Value, out: &mut Vec<u8>) {
        write_varint(out, state_id(value));
    }

    fn to_nbt(&self, value: &Value) -> Tag {
        let state = BlockState::from_id(state_id(value) as u16).expect("a decoded state exists");
        let block = state.block();
        if state == block.default_state() {
            return Tag::String(block.name().to_owned());
        }
        let mut properties = Compound::new();
        for property in block.properties() {
            if let Some(index) = state.value(property) {
                properties.insert(property.name().to_owned(), Tag::String(property.values()[index].to_owned()));
            }
        }
        let mut tag = Compound::new();
        tag.insert(ID.to_owned(), Tag::String(block.name().to_owned()));
        tag.insert(PROPERTIES.to_owned(), Tag::Compound(properties));
        Tag::Compound(tag)
    }

    fn read(&self, reader: &mut Reader) -> Result<Value, DecodeError> {
        Ok(Value::Int(reader.varint()?))
    }
}

fn state_id(value: &Value) -> i32 {
    match value {
        Value::Int(id) => *id,
        _ => unreachable!("a particle's block state is its id"),
    }
}

fn block_by_name(tag: &Tag) -> DataResult<'_, Block> {
    identifier(tag)
        .flat_map(|name| lookup_built_in(BLOCKS, name))
        .map(|id| Block::from_id(id as u16).expect("a registered block exists"))
}

fn full_state(tag: &Tag) -> DataResult<'_, BlockState> {
    codec::map(tag).flat_map(|map| {
        codec::field(map, ID, block_by_name).map(|block| {
            let default = block.default_state();
            let Some(Tag::Compound(properties)) = map.get(PROPERTIES) else {
                return default;
            };
            block.properties().fold(default, |state, property| {
                let chosen = match properties.get(property.name()) {
                    Some(Tag::String(value)) => state.with_named(property.name(), value),
                    _ => None,
                };
                chosen.unwrap_or_else(|| {
                    let value = default.value(property).expect("the default state has every property");
                    state.with(property, value).expect("a property value fits its block")
                })
            })
        })
    })
}
