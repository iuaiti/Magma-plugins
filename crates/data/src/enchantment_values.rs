use calcite_random::RandomSource;

use crate::damage_types::damage_types;
use crate::items::{HolderSet, LevelValue, enchantment_attributes};

const ITEMS: &str = "minecraft:item";
const ENTITY_TYPES: &str = "minecraft:entity_type";
const BINOMIAL_LIMIT: f32 = 128.0;
const NORMAL_APPROXIMATION: f32 = 20.0;

#[derive(Clone, Copy)]
pub enum Draw {
    Gaussian,
    Float,
}

pub fn draw_from(random: &mut impl RandomSource, draw: Draw) -> f64 {
    match draw {
        Draw::Gaussian => random.next_gaussian(),
        Draw::Float => f64::from(random.next_float()),
    }
}

pub trait ValueFilter {
    fn loot(&mut self, requirement: &'static str, level: i32) -> bool;
    fn draw(&mut self, draw: Draw) -> f64;
}

pub struct Checks<L, D> {
    pub loot: L,
    pub draw: D,
}

impl<L: FnMut(&'static str, i32) -> bool, D: FnMut(Draw) -> f64> ValueFilter for Checks<L, D> {
    fn loot(&mut self, requirement: &'static str, level: i32) -> bool {
        (self.loot)(requirement, level)
    }

    fn draw(&mut self, draw: Draw) -> f64 {
        (self.draw)(draw)
    }
}

pub fn without_loot<R: RandomSource>(random: &mut R) -> Checks<impl FnMut(&'static str, i32) -> bool, impl FnMut(Draw) -> f64 + '_> {
    Checks { loot: |_, _| false, draw: move |draw| draw_from(random, draw) }
}

pub struct ValueEffect {
    pub kind: &'static str,
    pub op: ValueOp,
    pub requirement: ValueRequirement,
    pub on_victim: bool,
}

pub enum ValueOp {
    Add(LevelValue),
    Set(LevelValue),
    Multiply(LevelValue),
    Exponential { base: LevelValue, exponent: LevelValue },
    RemoveBinomial(LevelValue),
    AllOf(&'static [ValueOp]),
}

#[derive(Clone, Copy, PartialEq, Eq)]
pub enum Subject {
    This,
    Attacker,
    DirectAttacker,
}

#[derive(Clone, Copy, PartialEq, Eq)]
pub enum EntityMatch {
    Type(u32),
    Tag(&'static str),
}

#[derive(Clone, Copy, PartialEq, Eq)]
pub enum ValueRequirement {
    None,
    Tool { items: HolderSet, inverted: bool },
    Entity { subject: Subject, matches: EntityMatch },
    DamageTags(&'static [(crate::DamageTag, bool)]),
    Loot(&'static str),
}

#[derive(Clone, Copy, Default)]
pub struct ValueScene {
    pub tool: Option<u32>,
    pub this: Option<usize>,
    pub attacker: Option<usize>,
    pub direct_attacker: Option<usize>,
    pub damage_type: Option<usize>,
}

fn remove_binomial(chance: f32, amount: f32, filter: &mut dyn ValueFilter) -> f32 {
    let mut removed = 0;
    if amount > BINOMIAL_LIMIT && amount * chance >= NORMAL_APPROXIMATION && amount * (1.0 - chance) >= NORMAL_APPROXIMATION {
        let mean = f64::from(amount * chance).floor();
        let deviation = f64::from(amount * chance * (1.0 - chance)).sqrt();
        removed = ((mean + filter.draw(Draw::Gaussian) * deviation + 0.5).floor() as i32).clamp(0, amount as i32);
    } else {
        let mut tried = 0;
        while (tried as f32) < amount {
            if (filter.draw(Draw::Float) as f32) < chance {
                removed += 1;
            }
            tried += 1;
        }
    }
    amount - removed as f32
}

impl ValueOp {
    pub fn apply(&self, level: i32, value: f32, filter: &mut dyn ValueFilter) -> f32 {
        match self {
            ValueOp::Add(amount) => value + amount.calculate(level),
            ValueOp::Set(amount) => amount.calculate(level),
            ValueOp::Multiply(factor) => value * factor.calculate(level),
            ValueOp::Exponential { base, exponent } => {
                (f64::from(value) * calcite_math::pow(f64::from(base.calculate(level)), f64::from(exponent.calculate(level)))) as f32
            }
            ValueOp::RemoveBinomial(chance) => remove_binomial(chance.calculate(level), value, filter),
            ValueOp::AllOf(ops) => ops.iter().fold(value, |value, op| op.apply(level, value, filter)),
        }
    }
}

impl ValueScene {
    fn subject(&self, subject: Subject) -> Option<usize> {
        match subject {
            Subject::This => self.this,
            Subject::Attacker => self.attacker,
            Subject::DirectAttacker => self.direct_attacker,
        }
    }
}

impl EntityMatch {
    fn matches(self, kind: usize) -> bool {
        match self {
            EntityMatch::Type(entity_type) => entity_type as usize == kind,
            EntityMatch::Tag(tag) => crate::tags::tagged(ENTITY_TYPES, tag, kind as u32),
        }
    }
}

impl ValueRequirement {
    pub fn holds(&self, scene: &ValueScene, level: i32, filter: &mut dyn ValueFilter) -> bool {
        match *self {
            ValueRequirement::None => true,
            ValueRequirement::Tool { items, inverted } => scene.tool.is_some_and(|tool| items.contains(ITEMS, tool)) != inverted,
            ValueRequirement::Entity { subject, matches } => scene.subject(subject).is_some_and(|kind| matches.matches(kind)),
            ValueRequirement::DamageTags(tests) => {
                scene.damage_type.is_some_and(|kind| tests.iter().all(|&(tag, expected)| damage_types()[kind].is(tag) == expected))
            }
            ValueRequirement::Loot(requirement) => filter.loot(requirement, level),
        }
    }
}

impl ValueEffect {
    pub fn apply(&self, (scene, level): (&ValueScene, i32), filter: &mut dyn ValueFilter, value: f32) -> f32 {
        if self.requirement.holds(scene, level, filter) { self.op.apply(level, value, filter) } else { value }
    }
}

pub fn enchantment_value(enchantment: u32, (kind, level): (&str, i32), scene: &ValueScene, filter: &mut dyn ValueFilter, value: f32) -> f32 {
    enchantment_attributes(enchantment).values.iter().filter(|effect| effect.kind == kind).fold(value, |value, effect| effect.apply((scene, level), filter, value))
}

pub fn modify_value(enchantments: &[(u32, i32)], kind: &str, scene: &ValueScene, filter: &mut dyn ValueFilter, value: f32) -> f32 {
    enchantments.iter().fold(value, |value, &(enchantment, level)| enchantment_value(enchantment, (kind, level), scene, filter, value))
}

pub fn reads_loot(enchantments: &[(u32, i32)], kind: &str) -> bool {
    enchantments.iter().any(|&(enchantment, _)| enchantment_attributes(enchantment).values.iter().any(|effect| effect.kind == kind && matches!(effect.requirement, ValueRequirement::Loot(_))))
}
