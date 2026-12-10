mod hive;
mod life;
mod sting;
mod view;

pub use hive::{BeeEntering, Leaving, leave_hive, provoke_released, without_ignored_tags};
pub use view::attracts_bees;
pub use life::{Moment, after_think, ai_step, custom_server_ai_step, is_bee, mind, nectar_drips};
pub use sting::{StingBackup, feed_flower, sting_missed, stung, tentative_sting};

use calcite_ai::{
    BeeAttackGoal, BeeBecomeAngryTargetGoal, BeeEnterHiveGoal, BeeGoToHiveGoal, BeeGoToKnownFlowerGoal, BeeGrowCropGoal, BeeHurtByOtherGoal, BeeLocateHiveGoal, BeeMind,
    BeePollinateGoal, BeeWanderGoal, BreedGoal, FloatGoal, FollowParentGoal, LookStyle, MoveStyle, ResetUniversalAngerTargetGoal, TemptGoal, ValidateFlowerGoal,
    ValidateHiveGoal,
};
use calcite_data::attribute_ids::FOLLOW_RANGE;
use calcite_data::entity_data_ids::{BEE_DATA_ANGER_END_TIME, BEE_DATA_FLAGS_ID};
use calcite_nbt::{Compound, Tag};
use calcite_pathfinding::{NavigationKind, PathType};
use calcite_protocol::play::EntityValue;
use calcite_random::RandomSource;

use super::super::MobState;
use super::super::ageable::{Animal, in_item_tag};
use super::super::navigation::Navigation;
use super::super::voice::{Voice, sound_id};
use super::anger::Anger;
use crate::game::entities::data::SynchedData;
use crate::game::entities::load_codecs;
use crate::physics::Dimensions;

pub const BEE: &str = "minecraft:bee";
pub const CLASS_NAME: &str = "Bee";
pub const BABY_DIMENSIONS: Dimensions = Dimensions {
    width: 0.275,
    height: 0.25,
    eye_height: 0.15,
};
pub const ANGER_SLOT: u8 = BEE_DATA_ANGER_END_TIME;
pub const TOO_FAR_DISTANCE: i32 = 48;
pub const SOUND_VOLUME: f32 = 0.4;
pub const FLAG_ROLL: u8 = 2;
pub const FLAG_HAS_STUNG: u8 = 4;
pub const FLAG_HAS_NECTAR: u8 = 8;
const TICKS_PER_FLAP: i32 = 2;
const BEE_FOOD: &str = "minecraft:bee_food";
const HURT_SOUND: &str = "minecraft:entity.bee.hurt";
const DEATH_SOUND: &str = "minecraft:entity.bee.death";
const FLYING_MAX_TURN: i32 = 20;
const REQUIRED_PATH_LENGTH: f32 = 48.0;
const BREED_SPEED: f64 = 1.0;
const TEMPT_SPEED: f64 = 1.25;
const FOLLOW_PARENT_SPEED: f64 = 1.25;
const AIR_WALK_TARGET: f32 = 10.0;
const HIVE_POS: &str = "hive_pos";
const FLOWER_POS: &str = "flower_pos";
const HAS_NECTAR: &str = "HasNectar";
const HAS_STUNG: &str = "HasStung";
const TICKS_SINCE_POLLINATION: &str = "TicksSincePollination";
const CANNOT_ENTER_HIVE_TICKS: &str = "CannotEnterHiveTicks";
const CROPS_GROWN_SINCE_POLLINATION: &str = "CropsGrownSincePollination";

#[derive(Default)]
pub struct Bee {
    pub animal: Animal,
    pub anger: Anger,
    pub mind: BeeMind,
}

pub fn is_food(item: u32) -> bool {
    in_item_tag(item, BEE_FOOD)
}

pub fn register_goals(mob: &mut MobState) {
    let follow_range = mob.living.attributes.value(FOLLOW_RANGE);
    mob.navigation = Navigation::of(NavigationKind::Bee, &mob.living);
    mob.navigation.path.set_can_open_doors(false);
    mob.navigation.path.set_can_float(false);
    mob.navigation.path.set_required_path_length_for(REQUIRED_PATH_LENGTH, follow_range);
    mob.controls.movement.style = MoveStyle::Flying { max_turn: FLYING_MAX_TURN, hovers_in_place: true };
    mob.controls.look.style = LookStyle::Bee { angry: false, pollinating: false };
    for path_type in [PathType::Fire, PathType::Water, PathType::AvoidInAir, PathType::Fence] {
        mob.navigation.malus.set(path_type, -1.0);
    }
    mob.navigation.malus.set(PathType::WaterBorder, 16.0);
    let goals = &mut mob.selectors.goals;
    goals.add_goal(0, Box::new(BeeAttackGoal::default()));
    goals.add_goal(1, Box::new(BeeEnterHiveGoal));
    goals.add_goal(2, Box::new(BreedGoal::new(BREED_SPEED)));
    goals.add_goal(3, Box::new(TemptGoal::new(TEMPT_SPEED, Box::new(is_food), false)));
    goals.add_goal(3, Box::new(ValidateHiveGoal::default()));
    goals.add_goal(3, Box::new(ValidateFlowerGoal::default()));
    goals.add_goal(4, Box::new(BeePollinateGoal::default()));
    goals.add_goal(5, Box::new(FollowParentGoal::new(FOLLOW_PARENT_SPEED)));
    goals.add_goal(5, Box::new(BeeLocateHiveGoal));
    goals.add_goal(5, Box::new(BeeGoToHiveGoal::default()));
    goals.add_goal(6, Box::new(BeeGoToKnownFlowerGoal::default()));
    goals.add_goal(7, Box::new(BeeGrowCropGoal));
    goals.add_goal(8, Box::new(BeeWanderGoal));
    goals.add_goal(9, Box::new(FloatGoal::new()));
    mob.navigation.path.set_can_float(true);
    let targets = &mut mob.selectors.targets;
    targets.add_goal(1, Box::new(BeeHurtByOtherGoal::default()));
    targets.add_goal(2, Box::new(BeeBecomeAngryTargetGoal::default()));
    targets.add_goal(3, Box::new(ResetUniversalAngerTargetGoal::new(true)));
}

pub fn flag(data: &SynchedData, flag: u8) -> bool {
    data.byte(BEE_DATA_FLAGS_ID) & flag != 0
}

pub fn flagged(flags: u8, flag: u8, on: bool) -> u8 {
    if on { flags | flag } else { flags & !flag }
}

pub fn set_flag(data: &mut SynchedData, flag: u8, on: bool) {
    let flags = data.byte(BEE_DATA_FLAGS_ID);
    data.set(BEE_DATA_FLAGS_ID, EntityValue::Byte(flagged(flags, flag, on)));
}

pub fn voice(voice: Voice) -> Option<u32> {
    match voice {
        Voice::Hurt => Some(sound_id(HURT_SOUND)),
        Voice::Death => Some(sound_id(DEATH_SOUND)),
        Voice::Ambient | Voice::Eat | Voice::Step => None,
    }
}

pub fn flapping(tick_count: i32) -> bool {
    tick_count % TICKS_PER_FLAP == 0
}

pub fn walk_target_value(level: &dyn crate::game::spawning::SpawnView, block: [i32; 3]) -> f32 {
    if level.block(block).is_air() { AIR_WALK_TARGET } else { 0.0 }
}

impl Bee {
    pub fn constructed(&mut self, random: &mut impl RandomSource) {
        self.mind.constructed(random);
    }

    pub fn save(&self, data: &SynchedData, put: &mut impl FnMut(&str, Tag)) {
        if let Some(hive) = self.mind.hive_pos {
            put(HIVE_POS, Tag::IntArray(hive.to_vec()));
        }
        if let Some(flower) = self.mind.saved_flower_pos {
            put(FLOWER_POS, Tag::IntArray(flower.to_vec()));
        }
        put(HAS_NECTAR, Tag::Byte(i8::from(flag(data, FLAG_HAS_NECTAR))));
        put(HAS_STUNG, Tag::Byte(i8::from(flag(data, FLAG_HAS_STUNG))));
        put(TICKS_SINCE_POLLINATION, Tag::Int(self.mind.ticks_without_nectar));
        put(CANNOT_ENTER_HIVE_TICKS, Tag::Int(self.mind.stay_out_of_hive_countdown));
        put(CROPS_GROWN_SINCE_POLLINATION, Tag::Int(self.mind.crops_grown_since_pollination));
        self.anger.save(data, ANGER_SLOT, put);
    }

    pub fn load(&mut self, tag: &Compound, data: &mut SynchedData) {
        set_flag(data, FLAG_HAS_NECTAR, tag.boolean(HAS_NECTAR).unwrap_or(false));
        set_flag(data, FLAG_HAS_STUNG, tag.boolean(HAS_STUNG).unwrap_or(false));
        self.mind.ticks_without_nectar = tag.int(TICKS_SINCE_POLLINATION).unwrap_or(0);
        self.mind.stay_out_of_hive_countdown = tag.int(CANNOT_ENTER_HIVE_TICKS).unwrap_or(0);
        self.mind.crops_grown_since_pollination = tag.int(CROPS_GROWN_SINCE_POLLINATION).unwrap_or(0);
        self.mind.hive_pos = block_pos(tag, HIVE_POS);
        self.mind.saved_flower_pos = block_pos(tag, FLOWER_POS);
        self.anger.load(tag, data, ANGER_SLOT);
    }
}

fn block_pos(tag: &Compound, key: &str) -> Option<[i32; 3]> {
    tag.get(key).and_then(|pos| load_codecs::block_pos(pos).result_or_partial())
}
