use std::sync::OnceLock;

use calcite_nbt::Tag;

use crate::components::id_of;
use crate::prototypes::prototype;
use crate::registries;
use crate::stack::{EquipmentSlot, ItemStack};
use crate::value::{Patch, Value};

const DEFAULT_MAX_STACK_SIZE: i32 = 1;
const ITEMS: &str = "minecraft:item";
const ENTITY_TYPES: &str = "minecraft:entity_type";
const DAMAGE_TYPES: &str = "minecraft:damage_type";
const ALLOWED_ENTITIES_FIELD: usize = 4;
const DISPENSABLE_FIELD: usize = 5;
const SWAPPABLE_FIELD: usize = 6;
const DAMAGE_ON_HURT_FIELD: usize = 7;
const EQUIP_ON_INTERACT_FIELD: usize = 8;
const CAN_BE_SHEARED_FIELD: usize = 9;
const SHEARING_SOUND_FIELD: usize = 10;
const AIR: &str = "minecraft:air";

fn air() -> u32 {
    static AIR_ID: OnceLock<u32> = OnceLock::new();
    *AIR_ID.get_or_init(|| registries::id_of(ITEMS, AIR).expect("vanilla has air"))
}
const BLOCK_ENTITY_TYPES: &str = "minecraft:block_entity_type";
const SHULKER_BOX: &str = "minecraft:shulker_box";
const COMMON: u16 = 0;
const UNCOMMON: u16 = 1;
const RARE: u16 = 2;
const EPIC: u16 = 3;

struct Known {
    max_stack_size: u16,
    max_damage: u16,
    damage: u16,
    unbreakable: u16,
    custom_name: u16,
    item_name: u16,
    rarity: u16,
    enchantments: u16,
    custom_data: u16,
    equippable: u16,
    written_book_content: u16,
    container: u16,
    bundle_contents: u16,
    charged_projectiles: u16,
    damage_resistant: u16,
    mob_visibility: u16,
}

fn known() -> &'static Known {
    static KNOWN: OnceLock<Known> = OnceLock::new();
    KNOWN.get_or_init(|| {
        let id = |name: &str| id_of(name).unwrap_or_else(|| panic!("vanilla has the {name} component"));
        Known {
            max_stack_size: id("minecraft:max_stack_size"),
            max_damage: id("minecraft:max_damage"),
            damage: id("minecraft:damage"),
            unbreakable: id("minecraft:unbreakable"),
            custom_name: id("minecraft:custom_name"),
            item_name: id("minecraft:item_name"),
            rarity: id("minecraft:rarity"),
            enchantments: id("minecraft:enchantments"),
            custom_data: id("minecraft:custom_data"),
            equippable: id("minecraft:equippable"),
            written_book_content: id("minecraft:written_book_content"),
            container: id("minecraft:container"),
            bundle_contents: id("minecraft:bundle_contents"),
            charged_projectiles: id("minecraft:charged_projectiles"),
            damage_resistant: id("minecraft:damage_resistant"),
            mob_visibility: id("minecraft:mob_visibility"),
        }
    })
}

pub(crate) fn component_of(item: u32, patch: &Patch, id: u16) -> Option<&Value> {
    match patch.get(id) {
        Some(value) => value.as_ref(),
        None if item == BARE => None,
        None => prototype(item).get(id).and_then(Option::as_ref),
    }
}

const BARE: u32 = u32::MAX;

fn max_stack_size_of(item: u32, patch: &Patch) -> i32 {
    match component_of(item, patch, known().max_stack_size) {
        Some(Value::Int(size)) => *size,
        _ => DEFAULT_MAX_STACK_SIZE,
    }
}

pub struct Equippable<'a> {
    pub slot: EquipmentSlot,
    pub sound: Option<EquipSound<'a>>,
    pub dispensable: bool,
    pub swappable: bool,
    pub damage_on_hurt: bool,
    pub equip_on_interact: bool,
    pub can_be_sheared: bool,
    pub shearing_sound: Option<EquipSound<'a>>,
    allowed_entities: &'a Value,
}

impl Equippable<'_> {
    pub fn can_be_equipped_by(&self, entity_type: u32) -> bool {
        holder_set_contains(self.allowed_entities, ENTITY_TYPES, entity_type).unwrap_or(true)
    }
}

fn holder_set_contains(set: &Value, registry: &str, id: u32) -> Option<bool> {
    match set {
        Value::Named(tag) => Some(registries::tag_entries(registry, tag).is_some_and(|entries| entries.contains(&id))),
        Value::List(entries) => Some(entries.contains(&Value::Reference(id))),
        _ => None,
    }
}

pub enum EquipSound<'a> {
    Registered(u32),
    Direct(&'a str, Option<f32>),
}

fn sound_holder(holder: &Value) -> Option<EquipSound<'_>> {
    Some(match holder {
        Value::Absent => return None,
        Value::Reference(id) => EquipSound::Registered(*id),
        Value::Inline(sound) => match (sound.field(0), sound.field(1)) {
            (Value::String(name), Value::Float(range)) => EquipSound::Direct(name, Some(*range)),
            (Value::String(name), _) => EquipSound::Direct(name, None),
            _ => unreachable!("an inline sound has an id"),
        },
        _ => unreachable!("an equippable's sound is a holder"),
    })
}

pub fn normalized(item: u32, patch: Patch) -> Patch {
    let defaults = prototype(item);
    let mut result = Patch(Vec::with_capacity(patch.0.len()));
    for (id, value) in patch.0 {
        let default = defaults.get(id).and_then(Option::as_ref);
        let keep = match &value {
            Some(value) => Some(value) != default,
            None => default.is_some(),
        };
        let existing = result.0.iter().position(|(existing, _)| *existing == id);
        match (keep, existing) {
            (true, Some(index)) => result.0[index].1 = value,
            (true, None) => result.0.push((id, value)),
            (false, Some(index)) => {
                result.0.remove(index);
            }
            (false, None) => {}
        }
    }
    result
}

impl ItemStack {
    pub fn new(item: u32, count: i32, patch: Patch) -> ItemStack {
        ItemStack {
            item,
            count,
            patch: normalized(item, patch),
            bundle_selection: crate::stack::NO_BUNDLE_SELECTION,
        }
    }

    pub fn empty() -> ItemStack {
        ItemStack::new(0, 0, Patch::default())
    }

    pub fn with_components(components: &[(u16, Value)]) -> ItemStack {
        let patch = Patch(components.iter().map(|(id, value)| (*id, Some(value.clone()))).collect());
        ItemStack { item: BARE, count: 1, patch, bundle_selection: crate::stack::NO_BUNDLE_SELECTION }
    }

    pub fn is_empty(&self) -> bool {
        self.count <= 0 || self.item == air()
    }

    pub fn type_item(&self) -> u32 {
        if self.is_empty() { air() } else { self.item }
    }

    pub fn copy_with_count(&self, count: i32) -> ItemStack {
        ItemStack {
            item: self.item,
            count,
            patch: self.patch.clone(),
            bundle_selection: self.bundle_selection,
        }
    }

    pub fn split(&mut self, amount: i32) -> ItemStack {
        let count = amount.min(self.count);
        self.count -= count;
        self.copy_with_count(count)
    }

    pub(crate) fn get(&self, id: u16) -> Option<&Value> {
        component_of(self.item, &self.patch, id)
    }

    pub fn has_exact_component(&self, id: u16, expected: &Value) -> bool {
        self.get(id) == Some(expected)
    }

    pub(crate) fn damage_component(&self) -> Option<i32> {
        match self.get(known().damage) {
            Some(Value::Int(damage)) => Some(*damage),
            _ => None,
        }
    }

    pub fn max_damage_or_zero(&self) -> i32 {
        match self.get(known().max_damage) {
            Some(Value::Int(max)) => *max,
            _ => 0,
        }
    }

    pub(crate) fn custom_data(&self) -> Option<&Tag> {
        match self.get(known().custom_data) {
            Some(Value::Nbt(data)) => Some(data),
            _ => None,
        }
    }

    pub fn max_stack_size(&self) -> i32 {
        max_stack_size_of(self.item, &self.patch)
    }

    pub fn is_damageable(&self) -> bool {
        let known = known();
        self.get(known.max_damage).is_some() && self.get(known.unbreakable).is_none() && self.get(known.damage).is_some()
    }

    pub fn is_damaged(&self) -> bool {
        self.is_damageable() && self.damage_value() > 0
    }

    pub fn damage_value(&self) -> i32 {
        let read = |id: u16| match self.get(id) {
            Some(Value::Int(value)) => *value,
            _ => 0,
        };
        let known = known();
        read(known.damage).clamp(0, read(known.max_damage).max(0))
    }

    pub fn is_stackable(&self) -> bool {
        self.max_stack_size() > 1 && (!self.is_damageable() || !self.is_damaged())
    }

    pub fn same_item_same_components(&self, other: &ItemStack) -> bool {
        self.item == other.item && self.patch.same_entries(&other.patch)
    }

    pub fn can_be_hurt_by(&self, damage_type: u32) -> bool {
        match self.get(known().damage_resistant) {
            Some(Value::Record(fields)) => !fields
                .first()
                .and_then(|types| holder_set_contains(types, DAMAGE_TYPES, damage_type))
                .unwrap_or(false),
            _ => true,
        }
    }

    pub fn mergable_with(&self, other: &ItemStack) -> bool {
        other.count + self.count <= other.max_stack_size() && self.same_item_same_components(other)
    }

    pub fn merged_from(&self, from: &mut ItemStack, max_count: i32) -> ItemStack {
        let moved = (self.max_stack_size().min(max_count) - self.count).min(from.count);
        from.count -= moved;
        self.copy_with_count(self.count + moved)
    }

    pub fn is_enchanted(&self) -> bool {
        matches!(self.get(known().enchantments), Some(Value::Map(entries)) if !entries.is_empty())
    }

    pub fn enchantment_level(&self, enchantment: u32) -> i32 {
        let Some(Value::Map(entries)) = self.get(known().enchantments) else {
            return 0;
        };
        entries
            .iter()
            .find_map(|entry| match entry {
                (Value::Reference(id), Value::Int(level)) if *id == enchantment => Some(*level),
                _ => None,
            })
            .unwrap_or(0)
    }

    pub fn enchantments(&self) -> Vec<(u32, i32)> {
        let Some(Value::Map(entries)) = self.get(known().enchantments) else {
            return Vec::new();
        };
        entries
            .iter()
            .filter_map(|entry| match entry {
                (Value::Reference(id), Value::Int(level)) => Some((*id, *level)),
                _ => None,
            })
            .collect()
    }

    pub fn enchantment_levels(&self) -> Vec<i32> {
        let Some(Value::Map(entries)) = self.get(known().enchantments) else {
            return Vec::new();
        };
        entries
            .iter()
            .filter_map(|entry| match entry {
                (_, Value::Int(level)) => Some(*level),
                _ => None,
            })
            .collect()
    }

    pub fn has_custom_name(&self) -> bool {
        self.get(known().custom_name).is_some()
    }

    pub fn custom_name(&self) -> Option<&Tag> {
        match self.get(known().custom_name) {
            Some(Value::Nbt(name)) => Some(name),
            _ => None,
        }
    }

    pub fn book_title(&self) -> Option<&str> {
        match self.get(known().written_book_content)?.field(0).field(0) {
            Value::String(title) if !title.trim_matches(char::is_whitespace).is_empty() => Some(title),
            _ => None,
        }
    }

    pub fn item_name(&self) -> Option<&Tag> {
        match self.get(known().item_name) {
            Some(Value::Nbt(name)) => Some(name),
            _ => None,
        }
    }

    pub fn default_item_name(&self) -> Option<&'static Tag> {
        match crate::prototypes::prototype(self.item).get(known().item_name) {
            Some(Some(Value::Nbt(name))) => Some(name),
            _ => None,
        }
    }

    pub fn can_fit_inside_containers(&self) -> bool {
        let block = calcite_data::item_interaction(self.item).block;
        !u16::try_from(block)
            .ok()
            .and_then(calcite_data::Block::from_id)
            .and_then(|block| block.default_state().block_entity_type())
            .and_then(|kind| calcite_data::registry(BLOCK_ENTITY_TYPES)?.name_of(usize::from(kind)))
            .is_some_and(|kind| kind == SHULKER_BOX)
    }

    pub fn rarity(&self) -> u16 {
        let base = match self.get(known().rarity) {
            Some(Value::Enum(rarity)) => *rarity,
            _ => COMMON,
        };
        if !self.is_enchanted() {
            return base;
        }
        match base {
            COMMON | UNCOMMON => RARE,
            RARE => EPIC,
            other => other,
        }
    }

    pub fn equippable(&self) -> Option<Equippable<'_>> {
        let equippable = self.get(known().equippable)?;
        let Value::Enum(slot) = equippable.field(0) else {
            unreachable!("an equippable names its slot");
        };
        Some(Equippable {
            slot: EquipmentSlot::from_index(*slot),
            sound: sound_holder(equippable.field(1)),
            can_be_sheared: matches!(equippable.field(CAN_BE_SHEARED_FIELD), Value::Bool(true)),
            shearing_sound: sound_holder(equippable.field(SHEARING_SOUND_FIELD)),
            dispensable: matches!(equippable.field(DISPENSABLE_FIELD), Value::Bool(true)),
            swappable: matches!(equippable.field(SWAPPABLE_FIELD), Value::Bool(true)),
            damage_on_hurt: matches!(equippable.field(DAMAGE_ON_HURT_FIELD), Value::Bool(true)),
            equip_on_interact: matches!(equippable.field(EQUIP_ON_INTERACT_FIELD), Value::Bool(true)),
            allowed_entities: equippable.field(ALLOWED_ENTITIES_FIELD),
        })
    }

    pub fn has_mob_visibility(&self) -> bool {
        self.get(known().mob_visibility).is_some()
    }

    pub fn mob_visibility(&self, slot: EquipmentSlot, viewer: u32) -> Option<f64> {
        let visibility = self.get(known().mob_visibility)?;
        let worn_there = self.equippable().is_some_and(|equippable| equippable.slot == slot);
        let targets = holder_set_contains(visibility.field(0), ENTITY_TYPES, viewer).unwrap_or(false);
        let Value::Float(multiplier) = visibility.field(1) else {
            unreachable!("a mob visibility has a float multiplier");
        };
        (worn_there && targets).then_some(f64::from(*multiplier))
    }

    pub fn validate_strict(&self) -> Result<(), String> {
        let known = known();
        if self.get(known.max_damage).is_some() && self.max_stack_size() > 1 {
            return Err("Item cannot be both damageable and stackable".to_owned());
        }
        let sizes = |id: u16| match self.get(id) {
            Some(Value::List(items)) => contained_sizes(items),
            _ => Ok(()),
        };
        sizes(known.container)?;
        sizes(known.bundle_contents)?;
        crate::bundle::check_weight(self)?;
        sizes(known.charged_projectiles)?;
        let max = self.max_stack_size();
        if self.count > max {
            return Err(format!(
                "Item stack with stack size of {} was larger than maximum: {max}",
                self.count
            ));
        }
        if self.is_broken() {
            return Err(format!(
                "Item stack damage {} was equal to or greater than maximum: {}",
                self.damage_value(),
                self.max_damage_or_zero()
            ));
        }
        Ok(())
    }
}

fn contained_sizes(items: &[Value]) -> Result<(), String> {
    for item in items {
        let (Value::Reference(id), Value::Int(count), Value::Patch(patch)) = (item.field(0), item.field(1), item.field(2))
        else {
            continue;
        };
        let max = max_stack_size_of(*id, patch);
        if *count > max {
            return Err(format!("Item stack with count of {count} was larger than maximum: {max}"));
        }
    }
    Ok(())
}
