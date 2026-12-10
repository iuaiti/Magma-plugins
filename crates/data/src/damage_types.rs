use std::sync::OnceLock;
use std::sync::atomic::{AtomicU64, Ordering};

use crate::generated::DAMAGE_TAG_NAMES;
use crate::tags::TagSet;

const REGISTRY: &str = "minecraft:damage_type";

pub type DamageTag = u64;

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum DamageScaling {
    Never,
    WhenCausedByLivingNonPlayer,
    Always,
}

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum DeathMessageType {
    Default,
    FallVariants,
    IntentionalGameDesign,
}

pub struct DamageTypeData {
    pub name: &'static str,
    pub message_id: &'static str,
    pub scaling: DamageScaling,
    pub exhaustion: f32,
    pub hurt_sound: &'static str,
    pub death_message: DeathMessageType,
    tags: AtomicU64,
}

impl DamageTypeData {
    pub fn new(name: String, message_id: String, scaling: DamageScaling, exhaustion: f32, hurt_sound: &'static str, death_message: DeathMessageType) -> DamageTypeData {
        DamageTypeData { name: name.leak(), message_id: message_id.leak(), scaling, exhaustion, hurt_sound, death_message, tags: AtomicU64::new(0) }
    }

    pub fn is(&self, tag: DamageTag) -> bool {
        self.tags.load(Ordering::Relaxed) & tag != 0
    }
}

static DAMAGE_TYPES: OnceLock<Vec<DamageTypeData>> = OnceLock::new();

pub fn install_damage_types(types: Vec<DamageTypeData>, tags: &TagSet) {
    if DAMAGE_TYPES.set(types).is_err() {
        panic!("the damage types are installed once per process");
    }
    refresh_damage_tags(tags);
}

pub fn damage_types() -> &'static [DamageTypeData] {
    DAMAGE_TYPES.get().expect("the world registries are loaded before damage types are read")
}

pub fn damage_tag_bit(tag: &str) -> Option<DamageTag> {
    DAMAGE_TAG_NAMES.iter().position(|known| *known == tag).map(|bit| 1 << bit)
}

pub fn damage_type_id(name: &str) -> Option<usize> {
    let types = damage_types();
    crate::memo::remembered(crate::memo::DAMAGE_TYPE_NAMES, name, |guess| types.get(guess).is_some_and(|damage_type| damage_type.name == name), || types.iter().position(|damage_type| damage_type.name == name))
}

pub(crate) fn refresh_damage_tags(tags: &TagSet) {
    let Some(types) = DAMAGE_TYPES.get() else {
        return;
    };
    let mut flags: Vec<DamageTag> = vec![0; types.len()];
    for (bit, tag) in DAMAGE_TAG_NAMES.iter().enumerate() {
        for &member in tags.get(REGISTRY, &format!("minecraft:{tag}")).unwrap_or_default() {
            if let Some(flag) = flags.get_mut(member as usize) {
                *flag |= 1 << bit;
            }
        }
    }
    for (damage_type, flag) in types.iter().zip(flags) {
        damage_type.tags.store(flag, Ordering::Relaxed);
    }
}
