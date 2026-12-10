use calcite_data::BlockState;
use crate::{CopyOperation, EntityTarget, LightningFacts, LootTable, PackedLoot, PlayerFacts, SlotItems, StoredNumber};
use calcite_items::{ItemStack, Value};
use calcite_nbt::{Compound, Tag};
use crate::exploration::FoundMap;
use crate::random::LootRandom;

const CUSTOM_NAME: &str = "minecraft:custom_name";

pub trait BlockSource {
    fn loaded_state(&self, pos: [i32; 3]) -> Option<BlockState>;

    fn is_loaded(&self, pos: [i32; 3]) -> bool {
        self.loaded_state(pos).is_some()
    }

    fn loaded_biome(&self, pos: [i32; 3]) -> Option<u32>;

    fn exploration_map(&self, request: &ExplorationRequest<'_>) -> Option<FoundMap>;

    fn log_error(&self, _message: &str) {}

    fn log_warn(&self, _message: &str) {}

    fn weather(&self) -> (bool, bool);

    fn score(&self, holder: &str, objective: &str) -> Option<i32>;

    fn stored_number(&self, access: &StoredNumber) -> Option<Tag>;

    fn clock_ticks(&self, clock: u32) -> Option<i64>;

    fn dimension_attribute(&self, attribute: usize) -> calcite_data::EnvValue {
        calcite_data::attribute_default(attribute).clone()
    }

    fn attribute_at(&self, attribute: usize, _pos: [f64; 3]) -> calcite_data::EnvValue {
        calcite_data::attribute_default(attribute).clone()
    }

    fn storage(&self, _id: &str) -> Tag {
        Tag::Compound(Compound::new())
    }

    fn copy_custom_data(&self, _operations: &[CopyOperation], _source: &Tag, _target: Option<&Compound>) -> Option<Compound> {
        None
    }

    fn dimension(&self) -> &str {
        "minecraft:overworld"
    }

    fn structure_piece_at(&self, _pos: [i32; 3], _structures: &[u16]) -> bool {
        false
    }

    fn smokey(&self, _pos: [i32; 3]) -> bool {
        false
    }

    fn max_local_raw_brightness(&self, _pos: [i32; 3]) -> i32 {
        0
    }

    fn can_see_sky(&self, _pos: [i32; 3]) -> bool {
        false
    }

    fn block_entity_data(&self, _pos: [i32; 3]) -> Option<Compound> {
        None
    }

    fn block_entity_components(&self, _pos: [i32; 3]) -> Option<Vec<(u16, Value)>> {
        None
    }

    fn team(&self, _holder: &str) -> Option<String> {
        None
    }

    fn unpacked_slots(&self, _packed: &PackedLoot, items: &SlotItems, _outer: &mut dyn LootRandom) -> SlotItems {
        items.clone()
    }
}

pub struct ExplorationRequest<'a> {
    pub origin: [f64; 3],
    pub destination: &'a [u16],
    pub decoration: &'a str,
    pub zoom: i32,
    pub search_radius: i32,
    pub skip_existing_chunks: bool,
}

#[derive(Clone, Debug, Default)]
pub struct EntityFacts {
    pub kind: u32,
    pub on_fire: bool,
    pub baby: bool,
    pub mainhand: Option<ItemStack>,
    pub head: Option<ItemStack>,
    pub position: [f64; 3],
    pub dimension: Option<String>,
    pub vehicle: Option<Box<EntityFacts>>,
    pub sheared: Option<bool>,
    pub cube_size: Option<i32>,
    pub raider: Option<(bool, bool)>,
    pub open_water: Option<bool>,
    pub components: Vec<(u16, Value)>,
    pub custom_name: Option<Value>,
    pub profile: Option<Value>,
    pub score_name: String,
    pub uuid: u128,
    pub saved: Option<Compound>,
    pub living: bool,
    pub state: EntityState,
    pub worn: Option<Box<[ItemStack; 6]>>,
    pub effects: Vec<EffectFacts>,
    pub tags: Vec<String>,
    pub passengers: Vec<EntityFacts>,
    pub target: Option<Box<EntityFacts>>,
    pub slots: SlotItems,
    pub player: Option<Box<PlayerFacts>>,
    pub lightning: Option<Box<LightningFacts>>,
}

#[derive(Clone, Copy, Debug, Default)]
pub struct EntityState {
    pub on_ground: bool,
    pub crouching: bool,
    pub sprinting: bool,
    pub swimming: bool,
    pub flying: bool,
    pub fall_flying: bool,
    pub in_water: bool,
    pub motion: [f64; 3],
    pub fall_distance: f64,
    pub tick_count: i32,
    pub support: Option<[i32; 3]>,
}

#[derive(Clone, Copy, Debug)]
pub struct EffectFacts {
    pub effect: u32,
    pub amplifier: i32,
    pub duration: i32,
    pub ambient: bool,
    pub visible: bool,
}

#[derive(Clone, Debug, Default)]
pub struct BlockEntityFacts {
    pub components: Vec<(u16, Value)>,
    pub name: Option<Option<Value>>,
    pub saved: Option<Compound>,
    pub slots: SlotItems,
}

impl EntityFacts {
    pub fn component(&self, id: u16) -> Option<&Value> {
        if Some(id) == calcite_items::component_id(CUSTOM_NAME) {
            return self.custom_name.as_ref();
        }
        self.components.iter().find(|(known, _)| *known == id).map(|(_, value)| value)
    }

    pub fn enchantment_level(&self, enchantment: u32) -> i32 {
        self.mainhand.as_ref().map_or(0, |stack| stack.enchantment_level(enchantment))
    }
}

#[derive(Clone, Debug, Default)]
pub struct EntityParams {
    pub this: EntityFacts,
    pub attacker: Option<EntityFacts>,
    pub direct_attacker: Option<EntityFacts>,
    pub attacking_player: Option<EntityFacts>,
    pub target_entity: Option<EntityFacts>,
    pub interacting_entity: Option<EntityFacts>,
    pub this_absent: bool,
    pub damage_type: Option<usize>,
    pub luck: f32,
    pub texts: Vec<crate::ResolvedText>,
}

impl EntityParams {
    pub fn target(&self, target: EntityTarget) -> Option<&EntityFacts> {
        match target {
            EntityTarget::This => (!self.this_absent).then_some(&self.this),
            EntityTarget::Attacker => self.attacker.as_ref(),
            EntityTarget::DirectAttacker => self.direct_attacker.as_ref(),
            EntityTarget::AttackingPlayer => self.attacking_player.as_ref(),
            EntityTarget::TargetEntity => self.target_entity.as_ref(),
            EntityTarget::InteractingEntity => self.interacting_entity.as_ref(),
        }
    }
}

#[derive(Clone, Copy, Debug)]
pub struct Enchanted {
    pub level: i32,
    pub active: Option<bool>,
}

pub struct LootParams<'a> {
    pub state: Option<BlockState>,
    pub origin: [f64; 3],
    pub tool: Option<&'a ItemStack>,
    pub breaker: bool,
    pub block_entity: Option<&'a BlockEntityFacts>,
    pub explosion_radius: Option<f32>,
    pub entity: Option<&'a EntityParams>,
    pub level: &'a dyn BlockSource,
    pub dynamic: &'a [(&'a str, Vec<ItemStack>)],
    pub container: Option<&'a SlotItems>,
    pub additional_cost: bool,
    pub enchantment: Option<Enchanted>,
}

pub(crate) struct LootContext<'a, R: LootRandom> {
    pub params: &'a LootParams<'a>,
    pub random: &'a mut R,
    pub visited: Vec<*const LootTable>,
    pub thrown: Option<String>,
}

#[derive(Debug)]
pub struct Escaped(pub String);

impl<'a, R: LootRandom> LootContext<'a, R> {
    pub fn new(params: &'a LootParams<'a>, random: &'a mut R) -> Self {
        LootContext { params, random, visited: Vec::new(), thrown: None }
    }

    pub fn finish<T>(self, value: T) -> Result<T, Escaped> {
        match self.thrown {
            Some(exception) => Err(Escaped(exception)),
            None => Ok(value),
        }
    }
}

impl<R: LootRandom> LootContext<'_, R> {
    pub fn luck(&self) -> f32 {
        self.params.entity.map_or(0.0, |entity| entity.luck)
    }

    pub fn attacker_level(&self, enchantment: u32) -> i32 {
        self.params
            .entity
            .and_then(|entity| entity.attacker.as_ref())
            .map_or(0, |attacker| attacker.enchantment_level(enchantment))
    }
}
