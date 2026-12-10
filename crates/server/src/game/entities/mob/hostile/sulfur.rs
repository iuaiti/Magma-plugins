use calcite_data::entity_data_ids::{SULFUR_CUBE_FROM_BUCKET, SULFUR_CUBE_MAX_FUSE};
use calcite_data::{ArchetypeExplosion, ArchetypeSounds, ContactDamage, SulfurCubeArchetype, sulfur_cube_archetypes};
use calcite_items::ItemStack;
use calcite_nbt::{Compound, Tag};
use calcite_protocol::play::EntityValue;
use calcite_random::RandomSource;

use super::super::ageable::{Ageable, in_item_tag};
use super::super::voice::sound_id;
use crate::game::entities::data::SynchedData;
use crate::game::play::attributes::Attributes;

pub const FROM_BUCKET: u8 = SULFUR_CUBE_FROM_BUCKET;
pub const MAX_FUSE: u8 = SULFUR_CUBE_MAX_FUSE;
pub const PICKUP_TIMER_DURATION: i32 = 100;
pub const SWALLOWABLE: &str = "minecraft:sulfur_cube_swallowable";
pub const FOOD: &str = "minecraft:sulfur_cube_food";
pub const FLUID_JUMP_SCALE: f64 = 0.2;
const ITEMS: &str = "minecraft:item";
const NOT_PRIMED: i32 = -1;
const PICKUP_TIMER_KEY: &str = "pickup_timer";
const FROM_BUCKET_KEY: &str = "from_bucket";
const FUSE_KEY: &str = "fuse";
const DEFAULT_KNOCKBACK: [f32; 2] = [0.33, 0.06];
const DEFAULT_HIT_SOUND: &str = "minecraft:entity.sulfur_cube.regular.hit";
const DEFAULT_PUSH_SOUND: &str = "minecraft:entity.sulfur_cube.regular.push";
const DEFAULT_PUSH_THRESHOLD: f32 = 0.2;
const DEFAULT_PUSH_COOLDOWN: f32 = 0.5;
const EXPERIENCE_SPREAD: i32 = 2;

pub struct Sulfur {
    pub ageable: Ageable,
    pub pickup_timer: i32,
    pub push_sound_cooldown: i32,
    pub floats_in_liquids: bool,
    pub explosion: Option<ArchetypeExplosion>,
    pub knockback: [f32; 2],
    pub sounds: ArchetypeSounds,
    pub fuse: i32,
    pub contact_damages: Vec<ContactDamage>,
    pub active_locations: Vec<usize>,
}

fn default_sounds() -> ArchetypeSounds {
    ArchetypeSounds {
        hit: Some(sound_id(DEFAULT_HIT_SOUND).into()),
        push: Some(sound_id(DEFAULT_PUSH_SOUND).into()),
        push_threshold: DEFAULT_PUSH_THRESHOLD,
        push_cooldown: DEFAULT_PUSH_COOLDOWN,
    }
}

impl Default for Sulfur {
    fn default() -> Sulfur {
        Sulfur {
            ageable: Ageable::default(),
            pickup_timer: 0,
            push_sound_cooldown: 0,
            floats_in_liquids: false,
            explosion: None,
            knockback: DEFAULT_KNOCKBACK,
            sounds: default_sounds(),
            fuse: NOT_PRIMED,
            contact_damages: Vec::new(),
            active_locations: Vec::new(),
        }
    }
}

pub fn swallowable(stack: &ItemStack) -> bool {
    !stack.is_empty() && in_item_tag(stack.item, SWALLOWABLE)
}

pub fn is_food(stack: &ItemStack) -> bool {
    !stack.is_empty() && in_item_tag(stack.item, FOOD)
}

pub fn set_from_bucket(data: &mut SynchedData) {
    data.set(FROM_BUCKET, EntityValue::Bool(true));
}

pub fn experience(baby: bool, random: &mut impl RandomSource) -> i32 {
    if baby { 0 } else { 1 + random.next_int_bounded(EXPERIENCE_SPREAD) }
}

pub fn matching_archetypes(stack: Option<&ItemStack>) -> impl Iterator<Item = &'static SulfurCubeArchetype> {
    let item = stack.filter(|stack| !stack.is_empty()).map(|stack| stack.item);
    sulfur_cube_archetypes().iter().filter(move |archetype| item.is_some_and(|item| archetype.items.contains(ITEMS, item)))
}

impl Sulfur {
    pub fn primed(&self) -> bool {
        self.fuse >= 0
    }

    pub fn can_explode(&self, alive: bool) -> bool {
        self.explosion.is_some() && alive && !self.primed()
    }

    pub fn set_fuse(&mut self, data: &mut SynchedData, fuse: i32) {
        self.fuse = fuse;
        data.set(MAX_FUSE, EntityValue::Int(fuse));
    }

    pub fn tick_timers(&mut self) {
        if self.pickup_timer > 0 {
            self.pickup_timer -= 1;
        }
        if self.push_sound_cooldown > 0 {
            self.push_sound_cooldown -= 1;
        }
    }

    pub fn change_body(&mut self, previous: Option<&ItemStack>, current: Option<&ItemStack>, attributes: &mut Attributes) {
        for archetype in matching_archetypes(previous) {
            for modifier in archetype.modifiers {
                attributes.remove_modifier(modifier.attribute, modifier.id);
            }
        }
        self.floats_in_liquids = false;
        self.explosion = None;
        self.contact_damages.clear();
        self.knockback = DEFAULT_KNOCKBACK;
        self.sounds = default_sounds();
        for archetype in matching_archetypes(current) {
            self.floats_in_liquids |= archetype.buoyant;
            if archetype.explosion.is_some() {
                self.explosion = archetype.explosion;
            }
            self.contact_damages.extend(archetype.contact_damage);
            self.knockback = archetype.knockback;
            self.sounds = archetype.sounds;
            for modifier in archetype.modifiers {
                attributes.add_or_update_transient_modifier(modifier.attribute, modifier.id, modifier.amount, modifier.operation);
            }
        }
    }

    pub fn save(&self, data: &SynchedData, put: &mut impl FnMut(&str, Tag)) {
        put(PICKUP_TIMER_KEY, Tag::Int(self.pickup_timer));
        put(FROM_BUCKET_KEY, Tag::Byte(i8::from(data.boolean(FROM_BUCKET))));
        put(FUSE_KEY, Tag::Int(self.fuse));
    }

    pub fn load(&mut self, tag: &Compound, data: &mut SynchedData) {
        self.pickup_timer = tag.int(PICKUP_TIMER_KEY).unwrap_or(0);
        data.set(FROM_BUCKET, EntityValue::Bool(tag.boolean(FROM_BUCKET_KEY).unwrap_or(false)));
        let fuse = tag.int(FUSE_KEY).unwrap_or(NOT_PRIMED);
        self.set_fuse(data, fuse);
    }
}
