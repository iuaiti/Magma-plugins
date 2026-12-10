use calcite_codec::{DataResult, Either, either, json};
use calcite_java::json::JsonElement;
use calcite_nbt::{Compound, Tag};

use super::ranges::InclusiveRange;
use crate::decode::{Decoding, decode};
use crate::encode::encode;
use crate::schema::Custom;
use crate::text::dynamic;
use crate::schema::{FLOAT, NON_NEGATIVE_INT, Preset, Schema, codec_float_range, codec_int_range, defaulted, lenient, list, optional, required};
use crate::value::Value;

const CONSUMABLES: &str = "minecraft:spawners/trial_chamber/consumables";
const KEY: &str = "minecraft:spawners/trial_chamber/key";
const OMINOUS_ITEMS: &str = "minecraft:spawners/trial_chamber/items_to_drop_when_ominous";

static COUNT: Schema = codec_float_range(0.0, f32::MAX);
static SPAWN_RANGE: Schema = codec_int_range(1, 128);
static TICKS: Schema = codec_int_range(0, i32::MAX);
static LIGHT: Schema = Schema::Custom(&InclusiveRange { min: i32::MIN, max: i32::MAX });
const FULL_LIGHT: Preset = Preset::Built(|| Value::List(vec![Value::Int(0), Value::Int(15)]));
static SPAWN_RULES: Schema = Schema::Record(&[lenient("block_light_limit", &LIGHT, FULL_LIGHT), lenient("sky_light_limit", &LIGHT, FULL_LIGHT)]);
const SLOTS: [&str; 8] = ["mainhand", "offhand", "feet", "legs", "chest", "head", "body", "saddle"];

pub struct EntityCompound;

impl Custom for EntityCompound {
    fn decode<'a>(&self, _: &Decoding, input: &'a JsonElement) -> DataResult<'a, Value> {
        match dynamic(input) {
            compound @ Tag::Compound(_) => DataResult::Success(Value::Nbt(compound)),
            other => DataResult::error(move || format!("Not a compound tag: {other}")),
        }
    }

    fn encode(&self, value: &Value) -> Tag {
        value.nbt().clone()
    }
}

pub struct DropChances;

fn slot(name: &str) -> DataResult<'_, &'static str> {
    match SLOTS.iter().find(|known| **known == name) {
        Some(known) => DataResult::Success(known),
        None => DataResult::error(move || format!("Unknown element name: {name}")),
    }
}

impl Custom for DropChances {
    fn decode<'a>(&self, decoding: &Decoding, input: &'a JsonElement) -> DataResult<'a, Value> {
        let all = decode(decoding, &FLOAT, input).map(|chance| SLOTS.iter().map(|name| (Value::String((*name).to_owned()), chance.clone())).collect::<Vec<_>>());
        let listed = || {
            json::keyed_map(input, slot, |_, chance| decode(decoding, &FLOAT, chance))
                .map(|entries| entries.into_iter().map(|(name, chance)| (Value::String(name.to_owned()), chance)).collect::<Vec<_>>())
        };
        either(all, listed).map(|found| Value::Map(Either::unwrap(found)))
    }

    fn encode(&self, value: &Value) -> Tag {
        let Value::Map(entries) = value else {
            panic!("drop chances decode to a map");
        };
        let covered = SLOTS.iter().all(|name| entries.iter().any(|(slot, _)| slot.text() == *name));
        match entries.first() {
            Some((_, first)) if covered && entries.iter().all(|(_, chance)| chance == first) => encode(&FLOAT, first),
            _ => Tag::Compound(entries.iter().map(|(slot, chance)| (slot.text().to_owned(), encode(&FLOAT, chance))).collect::<Compound>()),
        }
    }
}

static DROP_CHANCES: Schema = Schema::Custom(&DropChances);
const NO_CHANCES: Preset = Preset::Built(|| Value::Map(Vec::new()));
static EQUIPMENT: Schema = Schema::Record(&[required("loot_table", &Schema::Identifier), defaulted("slot_drop_chances", &DROP_CHANCES, NO_CHANCES)]);
static SPAWN_DATA: Schema = Schema::Record(&[
    required("entity", &Schema::Custom(&EntityCompound)),
    optional("custom_spawn_rules", &SPAWN_RULES),
    optional("equipment", &EQUIPMENT),
]);
static WEIGHTED_SPAWN: Schema = Schema::Record(&[required("data", &SPAWN_DATA), required("weight", &NON_NEGATIVE_INT)]);
static SPAWN_POTENTIALS: Schema = list(&WEIGHTED_SPAWN);
static WEIGHTED_TABLE: Schema = Schema::Record(&[required("data", &Schema::Identifier), required("weight", &NON_NEGATIVE_INT)]);
static LOOT_TABLES: Schema = list(&WEIGHTED_TABLE);

fn weighted(table: &str) -> Value {
    Value::Record(vec![Some(Value::String(table.to_owned())), Some(Value::Int(1))])
}

const EJECTED: Preset = Preset::Built(|| Value::List(vec![weighted(CONSUMABLES), weighted(KEY)]));

pub static TRIAL_SPAWNER_CONFIG: Schema = Schema::Record(&[
    defaulted("spawn_range", &SPAWN_RANGE, Preset::Int(4)),
    defaulted("total_mobs", &COUNT, Preset::Float(6.0)),
    defaulted("simultaneous_mobs", &COUNT, Preset::Float(2.0)),
    defaulted("total_mobs_added_per_player", &COUNT, Preset::Float(2.0)),
    defaulted("simultaneous_mobs_added_per_player", &COUNT, Preset::Float(1.0)),
    defaulted("ticks_between_spawn", &TICKS, Preset::Int(40)),
    defaulted("spawn_potentials", &SPAWN_POTENTIALS, Preset::EmptyList),
    defaulted("loot_tables_to_eject", &LOOT_TABLES, EJECTED),
    defaulted("items_to_drop_when_ominous", &Schema::Identifier, Preset::Str(OMINOUS_ITEMS)),
]);
