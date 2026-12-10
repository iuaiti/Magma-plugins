use calcite_math::JavaFloat;
use calcite_ai::{
    BreedGoal, FloatGoal, FollowParentGoal, LookAtPlayerGoal, PanicGoal, RandomLookAroundGoal, RandomStrollGoal, TemptGoal,
};
use calcite_data::entity_data_ids::{PIG_DATA_SOUND_VARIANT_ID, PIG_DATA_VARIANT_ID};
use calcite_data::registry;
use calcite_items::EquipmentSlot;

use super::ageable::{Animal, in_item_tag};
use super::steering::ItemSteering;
use super::variants::Variants;
use super::voice::sound_id;
use super::MobState;
use crate::game::entities::entity::{Behavior, Entity};
use crate::physics::Dimensions;

pub const PIG: &str = "minecraft:pig";
pub const BABY_DIMENSIONS: Dimensions = Dimensions {
    width: 0.45,
    height: 0.45,
    eye_height: 0.406_25,
};
pub const VARIANTS: Variants = Variants {
    variant: PIG_DATA_VARIANT_ID,
    variant_registry: "minecraft:pig_variant",
    sound: PIG_DATA_SOUND_VARIANT_ID,
    sound_registry: "minecraft:pig_sound_variant",
};
const ITEM_REGISTRY: &str = "minecraft:item";
const CARROT_ON_A_STICK: &str = "minecraft:carrot_on_a_stick";
const PIG_FOOD: &str = "minecraft:pig_food";
const PANIC_SPEED: f64 = 1.25;
const BREED_SPEED: f64 = 1.0;
const TEMPT_SPEED: f64 = 1.2;
const FOLLOW_SPEED: f64 = 1.1;
const STROLL_SPEED: f64 = 1.0;
const LOOK_DISTANCE: f32 = 6.0;
const SADDLE_SOUND: &str = "minecraft:entity.pig.saddle";

const RIDDEN_PITCH: f32 = 0.5;
const MAX_PITCH: f32 = 90.0;
const FULL_TURN: f32 = 360.0;

#[derive(Default)]
pub struct Pig {
    pub animal: Animal,
    pub steering: ItemSteering,
}

impl Pig {
    pub fn new() -> Pig {
        Pig::default()
    }
}

fn item_id(name: &str) -> Option<u32> {
    registry(ITEM_REGISTRY)?.id_of(name).map(|id| id as u32)
}

pub fn register_goals(mob: &mut MobState) {
    let carrot_on_a_stick = item_id(CARROT_ON_A_STICK);
    let goals = &mut mob.selectors.goals;
    goals.add_goal(0, Box::new(FloatGoal::new()));
    mob.navigation.path.set_can_float(true);
    goals.add_goal(1, Box::new(PanicGoal::new(PANIC_SPEED)));
    goals.add_goal(3, Box::new(BreedGoal::new(BREED_SPEED)));
    goals.add_goal(4, Box::new(TemptGoal::new(TEMPT_SPEED, Box::new(move |item| Some(item) == carrot_on_a_stick), false)));
    goals.add_goal(4, Box::new(TemptGoal::new(TEMPT_SPEED, Box::new(is_food), false)));
    goals.add_goal(5, Box::new(FollowParentGoal::new(FOLLOW_SPEED)));
    goals.add_goal(6, Box::new(RandomStrollGoal::water_avoiding(STROLL_SPEED)));
    goals.add_goal(7, Box::new(LookAtPlayerGoal::new(LOOK_DISTANCE)));
    goals.add_goal(8, Box::new(RandomLookAroundGoal::default()));
}

pub fn is_food(item: u32) -> bool {
    in_item_tag(item, PIG_FOOD)
}

pub fn can_use_slot(slot: EquipmentSlot, alive: bool, baby: bool) -> bool {
    slot != EquipmentSlot::Saddle || alive && !baby
}

pub fn equip_sound(slot: EquipmentSlot) -> Option<u32> {
    (slot == EquipmentSlot::Saddle).then(|| sound_id(SADDLE_SOUND))
}

fn turn_with_rider(entity: &mut Entity, [y_rot, x_rot]: [f32; 2]) {
    let Behavior::Mob(mob) = &mut entity.behavior else {
        return;
    };
    let body = &mut entity.body;
    if y_rot.is_finite() {
        body.rotation[0] = y_rot;
    }
    let pitch = x_rot * RIDDEN_PITCH;
    if pitch.is_finite() {
        body.rotation[1] = (pitch % FULL_TURN).java_clamp(-MAX_PITCH, MAX_PITCH);
    }
    mob.living.y_body_rot = body.rotation[0];
    body.head = body.rotation[0];
}

pub fn tick_ridden(entity: &mut Entity, rotation: [f32; 2]) {
    turn_with_rider(entity, rotation);
    super::steering::tick_boost(entity);
}
