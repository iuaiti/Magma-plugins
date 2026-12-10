use calcite_math::JavaFloat;
use calcite_ai::{
    BreedGoal, FloatGoal, FollowParentGoal, LookAtPlayerGoal, PanicGoal, RandomLookAroundGoal, RandomStrollGoal, TemptGoal,
};
use calcite_data::entity_data_ids::{CHICKEN_DATA_SOUND_VARIANT_ID, CHICKEN_DATA_VARIANT_ID};
use calcite_nbt::{Compound, Tag};
use calcite_pathfinding::PathType;
use calcite_random::{LegacyRandom, RandomSource};

use super::{MobKind, MobState};
use super::ageable::{Animal, in_item_tag};
use super::variants::Variants;
use super::voice::sound_id;
use crate::game::entities::data::{SILENT, SynchedData};
use crate::game::entities::entity::{Behavior, Entity};
use crate::game::entities::tick::Effect;
use crate::game::play::body::Footstep;
use crate::game::sounds::NEUTRAL;
use crate::physics::Dimensions;

pub const CHICKEN: &str = "minecraft:chicken";
pub const BABY_DIMENSIONS: Dimensions = Dimensions {
    width: 0.3,
    height: 0.4,
    eye_height: 0.281_25,
};
pub const VARIANTS: Variants = Variants {
    variant: CHICKEN_DATA_VARIANT_ID,
    variant_registry: "minecraft:chicken_variant",
    sound: CHICKEN_DATA_SOUND_VARIANT_ID,
    sound_registry: "minecraft:chicken_sound_variant",
};
pub const LAY_TABLE: &str = "minecraft:gameplay/chicken_lay";
const EGG_SOUND: &str = "minecraft:entity.chicken.egg";
const EGG_VOLUME: f32 = 1.0;
const EGG_PITCH: f32 = 1.0;
const EGG_PITCH_SPREAD: f32 = 0.2;
pub const JOCKEY_EXPERIENCE: i32 = 10;
const CHICKEN_FOOD: &str = "minecraft:chicken_food";
const EGG_TIME_MIN: i32 = 6000;
const EGG_TIME_SPREAD: i32 = 6000;
const FALL_SLOWDOWN: f64 = 0.6;
const FLAP_RISE: f32 = 4.0;
const FLAP_REST: f32 = -1.0;
const FLAP_STEP: f32 = 0.3;
const JOCKEY: &str = "IsChickenJockey";
const EGG_LAY_TIME: &str = "EggLayTime";
const PANIC_SPEED: f64 = 1.4;
const BREED_SPEED: f64 = 1.0;
const TEMPT_SPEED: f64 = 1.0;
const FOLLOW_SPEED: f64 = 1.1;
const STROLL_SPEED: f64 = 1.0;
const LOOK_DISTANCE: f32 = 6.0;

#[derive(Default)]
pub struct Chicken {
    pub animal: Animal,
    pub egg_time: i32,
    pub jockey: bool,
    pub flap_speed: f32,
}

pub fn next_egg_time(random: &mut LegacyRandom) -> i32 {
    random.next_int_bounded(EGG_TIME_SPREAD) + EGG_TIME_MIN
}

pub fn register_goals(mob: &mut MobState) {
    mob.navigation.malus.set(PathType::Water, 0.0);
    let goals = &mut mob.selectors.goals;
    goals.add_goal(0, Box::new(FloatGoal::new()));
    mob.navigation.path.set_can_float(true);
    goals.add_goal(1, Box::new(PanicGoal::new(PANIC_SPEED)));
    goals.add_goal(2, Box::new(BreedGoal::new(BREED_SPEED)));
    goals.add_goal(3, Box::new(TemptGoal::new(TEMPT_SPEED, Box::new(is_food), false)));
    goals.add_goal(4, Box::new(FollowParentGoal::new(FOLLOW_SPEED)));
    goals.add_goal(5, Box::new(RandomStrollGoal::water_avoiding(STROLL_SPEED)));
    goals.add_goal(6, Box::new(LookAtPlayerGoal::new(LOOK_DISTANCE)));
    goals.add_goal(7, Box::new(RandomLookAroundGoal::default()));
}

pub fn is_food(item: u32) -> bool {
    in_item_tag(item, CHICKEN_FOOD)
}

pub fn flap_speed(speed: f32, airborne: bool) -> f32 {
    (speed + if airborne { FLAP_RISE } else { FLAP_REST } * FLAP_STEP).java_clamp(0.0, 1.0)
}

pub fn slow_fall(on_ground: bool, delta: &mut [f64; 3]) {
    if !on_ground && delta[1] < 0.0 {
        delta[1] *= FALL_SLOWDOWN;
    }
}

impl Chicken {
    pub fn ready_to_lay(&mut self, alive: bool) -> bool {
        if !alive || self.animal.ageable.age < 0 || self.jockey {
            return false;
        }
        self.egg_time -= 1;
        self.egg_time <= 0
    }

    pub fn save(&self, put: &mut impl FnMut(&str, Tag)) {
        put(JOCKEY, Tag::Byte(i8::from(self.jockey)));
        put(EGG_LAY_TIME, Tag::Int(self.egg_time));
    }

    pub fn load(&mut self, tag: &Compound) {
        self.jockey = tag.boolean(JOCKEY).unwrap_or(false);
        if let Some(time) = tag.int(EGG_LAY_TIME) {
            self.egg_time = time;
        }
    }
}

pub fn egg_sound(data: &SynchedData, random: &mut LegacyRandom, position: [f64; 3]) -> Option<Effect> {
    let pitch = (random.next_float() - random.next_float()) * EGG_PITCH_SPREAD + EGG_PITCH;
    let sound = Footstep { sound: sound_id(EGG_SOUND).into(), volume: EGG_VOLUME, pitch, position };
    (!data.boolean(SILENT)).then_some(Effect::Sound(sound, NEUTRAL))
}

pub fn make_jockey(entity: &mut Entity) {
    if let Behavior::Mob(mob) = &mut entity.behavior
        && let MobKind::Chicken(chicken) = &mut mob.kind
    {
        chicken.jockey = true;
    }
}
