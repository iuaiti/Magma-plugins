use std::sync::OnceLock;

use crate::generated::{ITEM_COMPONENT_BYTES, ITEM_COMPONENT_RANGES};
use crate::enchantment_effects::{Disk, LocationEffect, ParticleSpawn};
use crate::loot_kinds::FloatProvider;
use crate::enchantment_values::{ValueEffect, ValueRequirement};
use crate::tags::tags;

pub enum LevelValue {
    Constant(f32),
    Linear {
        base: f32,
        per_level_above_first: f32,
    },
    LevelsSquared {
        added: f32,
    },
    Fraction {
        numerator: &'static LevelValue,
        denominator: &'static LevelValue,
    },
    Lookup {
        values: &'static [f32],
        fallback: &'static LevelValue,
    },
    Clamped {
        value: &'static LevelValue,
        min: f32,
        max: f32,
    },
    Exponent {
        base: &'static LevelValue,
        power: &'static LevelValue,
    },
}

impl LevelValue {
    pub fn calculate(&self, level: i32) -> f32 {
        match self {
            LevelValue::Constant(value) => *value,
            LevelValue::Linear {
                base,
                per_level_above_first,
            } => base + per_level_above_first * level.wrapping_sub(1) as f32,
            LevelValue::LevelsSquared { added } => level.wrapping_mul(level) as f32 + added,
            LevelValue::Clamped { value, min, max } => {
                let value = value.calculate(level);
                if value < *min {
                    *min
                } else if value > *max {
                    *max
                } else {
                    value
                }
            }
            LevelValue::Lookup { values, fallback } => match usize::try_from(level) {
                Ok(level) if (1..=values.len()).contains(&level) => values[level - 1],
                _ => fallback.calculate(level),
            },
            LevelValue::Exponent { base, power } => calcite_math::pow(f64::from(base.calculate(level)), f64::from(power.calculate(level))) as f32,
            LevelValue::Fraction {
                numerator,
                denominator,
            } => {
                let denominator = denominator.calculate(level);
                if denominator == 0.0 {
                    0.0
                } else {
                    numerator.calculate(level) / denominator
                }
            }
        }
    }
}

pub struct AttributeEffect {
    pub attribute: usize,
    pub id: &'static str,
    pub amount: LevelValue,
    pub operation: u8,
}

pub struct EnchantmentAttributes {
    pub slots: &'static [u8],
    pub effect_kinds: &'static [&'static str],
    pub effects: &'static [AttributeEffect],
    pub values: &'static [ValueEffect],
    pub projectile_spawned: &'static [ConditionalHit],
    pub charging_sounds: &'static [ChargingSounds],
    pub trident_sounds: &'static [SoundHolder],
    pub post_attack: &'static [TargetedHit],
    pub hit_block: &'static [ConditionalHit],
    pub post_piercing_attack: &'static [ConditionalHit],
    pub damage_immunity: &'static [ValueRequirement],
    pub location_changed: &'static [LocationEffect],
    pub tick: &'static [LocationEffect],
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum HitTarget {
    Attacker,
    DamagingEntity,
    Victim,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum HitSubject {
    This,
    Attacker,
    DirectAttacker,
}

pub enum HitRequirement {
    Thundering(bool),
    EntityIs { subject: HitSubject, entity_type: u32 },
    SeesSky { subject: HitSubject, sees: bool },
    BlockIn { tag: &'static str, sees_sky: Option<bool> },
    Direct(bool),
    Chance(LevelValue),
    Flying { subject: HitSubject, flying: bool },
    FallDistanceAtLeast { subject: HitSubject, min: f64 },
    FallFlying { subject: HitSubject, flying: bool },
    InWater { subject: HitSubject, in_water: bool },
    Riding { subject: HitSubject },
    IsPlayer { subject: HitSubject },
    GameModeIn { subject: HitSubject, modes: &'static [&'static str] },
    FoodLevel { subject: HitSubject, min: Option<i32>, max: Option<i32> },
    Not(&'static [HitRequirement]),
    AnyOf(&'static [&'static [HitRequirement]]),
    Loot(&'static str),
}

#[derive(Clone, Copy)]
pub enum SoundHolder {
    Registered(&'static str),
    Direct(&'static str, Option<f32>),
}

#[derive(Clone, Copy, PartialEq, Eq)]
pub enum BlastInteraction {
    Keep,
    Block,
    Mob,
    Tnt,
    Trigger,
}

pub struct BlockParticle {
    pub particle: &'static str,
    pub scaling: f32,
    pub speed: f32,
    pub weight: i32,
}

pub struct Blasting {
    pub attribute_to_user: bool,
    pub damage_type: Option<&'static str>,
    pub knockback: Option<LevelValue>,
    pub immune_blocks: Option<HolderSet>,
    pub offset: [f64; 3],
    pub radius: LevelValue,
    pub create_fire: bool,
    pub interaction: BlastInteraction,
    pub small_particle: Option<&'static str>,
    pub large_particle: Option<&'static str>,
    pub block_particles: &'static [BlockParticle],
    pub sound: Option<SoundHolder>,
}

pub struct BlockReplacement {
    pub offset: [i32; 3],
    pub predicate: Option<&'static str>,
    pub block_state: &'static str,
    pub game_event: Option<&'static str>,
}

pub enum EntityEffect {
    Summon { kinds: HolderSet, join_team: bool },
    Sound { sounds: &'static [SoundHolder], volume: FloatProvider, pitch: FloatProvider },
    Particles(ParticleSpawn),
    Disk(Disk),
    ReplaceDisk { radius: LevelValue, height: LevelValue, replacement: BlockReplacement },
    ReplaceBlock(BlockReplacement),
    Explode(Blasting),
    Ignite(LevelValue),
    MobEffect { effects: HolderSet, min_duration: LevelValue, max_duration: LevelValue, min_amplifier: LevelValue, max_amplifier: LevelValue },
    Damage { damage_type: &'static str, min: LevelValue, max: LevelValue },
    ItemDamage(LevelValue),
    Exhaustion(LevelValue),
    Impulse { direction: [f64; 3], scale: [f64; 3], magnitude: LevelValue },
    RunFunction(&'static str),
    SetBlockProperties { properties: &'static [(&'static str, &'static str)], offset: [i32; 3], game_event: Option<&'static str> },
}

pub struct ConditionalHit {
    pub requirements: &'static [HitRequirement],
    pub effects: &'static [EntityEffect],
}

pub struct TargetedHit {
    pub enchanted: HitTarget,
    pub affected: HitTarget,
    pub hit: ConditionalHit,
}

static LOOT_REQUIREMENTS: std::sync::Mutex<Vec<&'static str>> = std::sync::Mutex::new(Vec::new());

pub fn note_loot_requirement(json: &'static str) -> &'static str {
    LOOT_REQUIREMENTS.lock().expect("the loot requirement lock is never poisoned").push(json);
    json
}

pub fn loot_requirements() -> Vec<&'static str> {
    LOOT_REQUIREMENTS.lock().expect("the loot requirement lock is never poisoned").clone()
}

pub struct ChargingSounds {
    pub start: Option<SoundHolder>,
    pub mid: Option<SoundHolder>,
    pub end: Option<SoundHolder>,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum HolderSet {
    Tag(&'static str),
    Direct(&'static [u32]),
}

impl HolderSet {
    pub fn contains(&self, registry: &str, id: u32) -> bool {
        match self {
            HolderSet::Tag(tag) => tags().get(registry, tag).is_some_and(|entries| entries.contains(&id)),
            HolderSet::Direct(entries) => entries.contains(&id),
        }
    }

    pub fn members(&self, registry: &str) -> Vec<u32> {
        match self {
            HolderSet::Tag(tag) => tags().get(registry, tag).map_or(Vec::new(), <[u32]>::to_vec),
            HolderSet::Direct(entries) => entries.to_vec(),
        }
    }
}

pub struct EnchantmentRules {
    pub description: calcite_nbt::Tag,
    pub max_level: i32,
    pub weight: i32,
    pub anvil_cost: i32,
    pub min_cost: (i32, i32),
    pub max_cost: (i32, i32),
    pub supported_items: HolderSet,
    pub primary_items: Option<HolderSet>,
    pub exclusive_set: HolderSet,
}

static ENCHANTMENTS: OnceLock<Vec<(EnchantmentRules, EnchantmentAttributes)>> = OnceLock::new();

pub fn install_enchantments(enchantments: Vec<(EnchantmentRules, EnchantmentAttributes)>) {
    if ENCHANTMENTS.set(enchantments).is_err() {
        panic!("the enchantments are installed once per process");
    }
}

fn enchantment(id: u32) -> &'static (EnchantmentRules, EnchantmentAttributes) {
    &ENCHANTMENTS.get().expect("the world registries are loaded before enchantments are read")[id as usize]
}

pub fn enchantment_rules(enchantment_id: u32) -> &'static EnchantmentRules {
    &enchantment(enchantment_id).0
}

pub fn item_count() -> usize {
    ITEM_COMPONENT_RANGES.len()
}

pub fn item_components(item: u32) -> &'static [u8] {
    let (start, end) = ITEM_COMPONENT_RANGES[item as usize];
    &ITEM_COMPONENT_BYTES[start as usize..end as usize]
}

pub fn enchantment_attributes(enchantment_id: u32) -> &'static EnchantmentAttributes {
    &enchantment(enchantment_id).1
}
