use calcite_ai::{
    BreedGoal, FloatGoal, FollowParentGoal, LookAtPlayerGoal, PanicGoal, RandomLookAroundGoal, RandomStrollGoal, TemptGoal,
};
use calcite_data::entity_data_ids::{COW_DATA_SOUND_VARIANT_ID, COW_DATA_VARIANT_ID};

use super::MobState;
use super::ageable::{Animal, in_item_tag};
use super::interact::{Held, Interacted, Interactor, Swing, held_is, stack_of};
use super::variants::Variants;
use crate::game::entities::tick::{Effect, Heard};
use crate::game::play::body::Footstep;
use crate::game::sounds::{PLAYERS, sound_id};
use crate::physics::Dimensions;

pub const COW: &str = "minecraft:cow";
pub const BABY_DIMENSIONS: Dimensions = Dimensions {
    width: 0.45,
    height: 0.7,
    eye_height: 0.69,
};
pub const VARIANTS: Variants = Variants {
    variant: COW_DATA_VARIANT_ID,
    variant_registry: "minecraft:cow_variant",
    sound: COW_DATA_SOUND_VARIANT_ID,
    sound_registry: "minecraft:cow_sound_variant",
};
pub const SOUND_VOLUME: f32 = 0.4;
const COW_FOOD: &str = "minecraft:cow_food";
const BUCKET: &str = "minecraft:bucket";
const MILK_BUCKET: &str = "minecraft:milk_bucket";
const MILK_SOUND: &str = "minecraft:entity.cow.milk";
const MILK_VOLUME: f32 = 1.0;
const MILK_PITCH: f32 = 1.0;
const PANIC_SPEED: f64 = 2.0;
const BREED_SPEED: f64 = 1.0;
const TEMPT_SPEED: f64 = 1.25;
const FOLLOW_SPEED: f64 = 1.25;
const STROLL_SPEED: f64 = 1.0;
const LOOK_DISTANCE: f32 = 6.0;

#[derive(Default)]
pub struct Cow {
    pub animal: Animal,
}

pub fn register_goals(mob: &mut MobState) {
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
    in_item_tag(item, COW_FOOD)
}

pub fn milk(baby: bool, player: &Interactor) -> Option<Interacted> {
    milk_with(baby, player, MILK_SOUND)
}

pub fn milk_with(baby: bool, player: &Interactor, milk_sound: &str) -> Option<Interacted> {
    if !held_is(player.held, BUCKET) || baby {
        return None;
    }
    let sound = Footstep {
        sound: sound_id(milk_sound).into(),
        volume: MILK_VOLUME,
        pitch: MILK_PITCH,
        position: player.position,
    };
    let heard = Heard { sound, source: PLAYERS, entity: false, except: Some(player.uuid) };
    Some(Interacted {
        swing: Some(Swing::Predicted),
        held: Held::Filled { result: stack_of(MILK_BUCKET), limit_creative: true },
        effects: vec![Effect::Heard(heard)],
    })
}
