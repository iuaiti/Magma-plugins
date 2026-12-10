use calcite_ai::brain::mobs::breeze::{INHALING, SHOOTING, STANDING};
use calcite_pathfinding::PathType;
use calcite_random::RandomSource;

use super::super::voice::{Voice, sound_id};
use super::super::{MobKind, MobState, mob_mut, state};
use super::Hostile;
use crate::game::entities::entity::Entity;
use crate::game::play::DamageSource;

pub const BREEZE: &str = "minecraft:breeze";
pub const EXPERIENCE: i32 = 10;
pub const MAX_HEAD_Y_ROT: i32 = 30;
pub const HEAD_ROT_SPEED: i32 = 25;
pub const LAND_SOUND: &str = "minecraft:entity.breeze.land";
const FALL_DISTANCE_SOUND_TRIGGER_THRESHOLD: f64 = 3.0;
const WHIRL_SOUND_FREQUENCY: (i32, i32) = (1, 80);
const IDLE_PARTICLES_BOUND: i32 = 1;

#[derive(Default)]
pub struct Breeze {
    sound_tick: i32,
}

impl Breeze {
    pub fn voice(&self, voice: Voice) -> Option<u32> {
        let name = match voice {
            Voice::Hurt => "minecraft:entity.breeze.hurt",
            Voice::Death => "minecraft:entity.breeze.death",
            Voice::Ambient | Voice::Step | Voice::Eat => return None,
        };
        Some(sound_id(name))
    }
}

pub fn is_breeze(entity: &Entity) -> bool {
    matches!(state(entity).map(|mob| &mob.kind), Some(MobKind::Hostile(Hostile::Breeze(_))))
}

static BREEZE_KIND: std::sync::LazyLock<Option<usize>> = std::sync::LazyLock::new(|| calcite_data::entity_type_id(BREEZE));

pub fn is_breeze_kind(kind: usize) -> bool {
    *BREEZE_KIND == Some(kind)
}

pub fn immune_to(entity: &Entity, source: &DamageSource) -> bool {
    is_breeze(entity) && source.causing.as_ref().is_some_and(|causing| is_breeze_kind(causing.kind))
}

pub fn lands_loudly(fall_distance: f64) -> bool {
    fall_distance > FALL_DISTANCE_SOUND_TRIGGER_THRESHOLD
}

pub fn register_goals(mob: &mut MobState) {
    mob.navigation.malus.set(PathType::OnTopOfDropDown, -1.0);
    mob.navigation.malus.set(PathType::Fire, -1.0);
}

pub fn tick_start(entity: &mut Entity) {
    let pose = entity.data.pose();
    let Entity { random, behavior, .. } = entity;
    let MobKind::Hostile(Hostile::Breeze(breeze)) = &mut mob_mut(behavior).kind else {
        return;
    };
    if matches!(pose, SHOOTING | INHALING | STANDING) {
        random.next_int_bounded(IDLE_PARTICLES_BOUND);
    }
    let (min, max) = WHIRL_SOUND_FREQUENCY;
    breeze.sound_tick = if breeze.sound_tick == 0 { random.next_int_between_inclusive(min, max) } else { breeze.sound_tick - 1 };
    if breeze.sound_tick == 0 {
        random.next_float();
        random.next_float();
    }
}
