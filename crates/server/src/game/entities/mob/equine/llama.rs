use calcite_ai::{
    BreedGoal, FloatGoal, FollowParentGoal, LlamaFollowCaravanGoal, LlamaHurtByTargetGoal, LookAtPlayerGoal, NearestAttackableTargetGoal, PanicGoal, Prey, RandomLookAroundGoal,
    RandomStrollGoal, RangedAttackGoal, RunAroundLikeCrazyGoal, TemptGoal, TraderLlamaDefendWanderingTraderGoal,
};
use calcite_data::attribute_ids::MAX_HEALTH;
use calcite_data::entity_data_ids::{LLAMA_DATA_STRENGTH_ID, LLAMA_DATA_VARIANT_ID};
use calcite_nbt::{Compound, Tag};
use calcite_protocol::play::EntityValue;
use calcite_random::RandomSource;

use super::super::ageable::in_item_tag;
use super::super::spawn::SpawnGroup;
use super::super::{MobState, mob_mut};
use super::{Breed, stats};
use crate::game::entities::data::SynchedData;
use crate::game::entities::entity::Entity;

pub const LLAMA: &str = "minecraft:llama";
pub const TRADER_LLAMA: &str = "minecraft:trader_llama";
pub const MAX_TEMPER: i32 = 30;
pub const LEASH_SPEED: f64 = 2.0;
pub const VARIANT_NAMES: [&str; 4] = ["creamy", "white", "brown", "gray"];
const MAX_STRENGTH: i32 = 5;
const COMMON_STRENGTH: i32 = 3;
const STRONG_CHANCE: f32 = 0.04;
const STRONGER_CHANCE: f32 = 0.03;
const DESPAWN_DELAY: i32 = 47999;
const STRENGTH: &str = "Strength";
const VARIANT: &str = "Variant";
const DESPAWN_DELAY_KEY: &str = "DespawnDelay";
const TEMPT_ITEMS: &str = "minecraft:llama_tempt_items";
const BABY_START_AGE: i32 = -24000;
const BABY_CHANCE: f32 = 0.05;
const CRAZY_SPEED: f64 = 1.2;
const CARAVAN_SPEED: f32 = 2.1;
const SPIT_SPEED: f64 = 1.25;
const SPIT_INTERVAL: i32 = 40;
const SPIT_RADIUS: f32 = 20.0;
const PANIC_SPEED: f64 = 1.2;
const TRADER_PANIC_SPEED: f64 = 2.0;
const BREED_SPEED: f64 = 1.0;
const TEMPT_SPEED: f64 = 1.25;
const FOLLOW_SPEED: f64 = 1.0;
const STROLL_SPEED: f64 = 0.7;
const LOOK_DISTANCE: f32 = 6.0;
const WOLF_INTERVAL: i32 = 16;
const WOLF_FOLLOW_SCALE: f64 = 0.25;
const WOLVES: &[&str] = &["minecraft:wolf"];
const TRADER_ZOMBIES: &[&str] = &["minecraft:zombie", "minecraft:husk", "minecraft:drowned", "minecraft:zombie_villager", "minecraft:frostbite"];
const ILLAGER: &str = "AbstractIllager";
const REQUIRED_PATH_LENGTH: f32 = 40.0;

pub struct Pack {
    pub caravan_head: Option<i32>,
    pub caravan_tail: Option<i32>,
    pub did_spit: bool,
    pub despawn_delay: i32,
}

impl Default for Pack {
    fn default() -> Pack {
        Pack { caravan_head: None, caravan_tail: None, did_spit: false, despawn_delay: DESPAWN_DELAY }
    }
}

pub fn strength(data: &SynchedData) -> i32 {
    data.int(LLAMA_DATA_STRENGTH_ID)
}

pub fn set_strength(data: &mut SynchedData, strength: i32) {
    data.set(LLAMA_DATA_STRENGTH_ID, EntityValue::Int(strength.clamp(1, MAX_STRENGTH)));
}

pub fn variant(data: &SynchedData) -> i32 {
    data.int(LLAMA_DATA_VARIANT_ID)
}

pub fn set_variant(data: &mut SynchedData, variant: i32) {
    data.set(LLAMA_DATA_VARIANT_ID, EntityValue::Int(variant.clamp(0, VARIANT_NAMES.len() as i32 - 1)));
}

pub fn variant_name(entity: &Entity) -> Option<&'static str> {
    super::equine(entity).filter(|equine| equine.breed.llama()).map(|_| VARIANT_NAMES[variant(&entity.data) as usize])
}

pub fn apply_variant(entity: &mut Entity, variant: i32) {
    if super::equine(entity).is_some_and(|equine| equine.breed.llama()) {
        set_variant(&mut entity.data, variant);
    }
}

pub fn save(breed: Breed, pack: &Pack, data: &SynchedData, put: &mut impl FnMut(&str, Tag)) {
    put(VARIANT, Tag::Int(variant(data)));
    put(STRENGTH, Tag::Int(strength(data)));
    if breed == Breed::TraderLlama {
        put(DESPAWN_DELAY_KEY, Tag::Int(pack.despawn_delay));
    }
}

pub fn load_strength(tag: &Compound, data: &mut SynchedData) {
    set_strength(data, tag.int(STRENGTH).unwrap_or(0));
}

pub fn load(breed: Breed, pack: &mut Pack, tag: &Compound, data: &mut SynchedData) {
    set_variant(data, tag.int(VARIANT).unwrap_or(0));
    if breed == Breed::TraderLlama {
        pack.despawn_delay = tag.int(DESPAWN_DELAY_KEY).unwrap_or(DESPAWN_DELAY);
    }
}

fn tempts(item: u32) -> bool {
    in_item_tag(item, TEMPT_ITEMS)
}

fn untamed(target: &calcite_ai::Combatant) -> bool {
    !target.tame
}

pub fn register_goals(mob: &mut MobState, breed: Breed) {
    register_llama_goals(mob, breed);
    let follow_range = mob.living.attributes.value(calcite_data::attribute_ids::FOLLOW_RANGE);
    mob.navigation.path.set_required_path_length_for(REQUIRED_PATH_LENGTH, follow_range);
}

fn register_llama_goals(mob: &mut MobState, breed: Breed) {
    let goals = &mut mob.selectors.goals;
    goals.add_goal(0, Box::new(FloatGoal::new()));
    mob.navigation.path.set_can_float(true);
    goals.add_goal(1, Box::new(RunAroundLikeCrazyGoal::new(CRAZY_SPEED)));
    goals.add_goal(2, Box::new(LlamaFollowCaravanGoal::new(f64::from(CARAVAN_SPEED))));
    goals.add_goal(3, Box::new(RangedAttackGoal::new(SPIT_SPEED, SPIT_INTERVAL, SPIT_RADIUS)));
    goals.add_goal(3, Box::new(PanicGoal::new(PANIC_SPEED)));
    goals.add_goal(4, Box::new(BreedGoal::new(BREED_SPEED)));
    goals.add_goal(5, Box::new(TemptGoal::new(TEMPT_SPEED, Box::new(tempts), false)));
    goals.add_goal(6, Box::new(FollowParentGoal::new(FOLLOW_SPEED)));
    goals.add_goal(7, Box::new(RandomStrollGoal::water_avoiding(STROLL_SPEED)));
    goals.add_goal(8, Box::new(LookAtPlayerGoal::new(LOOK_DISTANCE)));
    goals.add_goal(9, Box::new(RandomLookAroundGoal::default()));
    let targets = &mut mob.selectors.targets;
    targets.add_goal(1, Box::new(LlamaHurtByTargetGoal::default()));
    let wolves = NearestAttackableTargetGoal::with(Prey::Kinds(WOLVES), WOLF_INTERVAL, false, Some(untamed)).follow_scaled(WOLF_FOLLOW_SCALE);
    targets.add_goal(2, Box::new(wolves));
    if breed == Breed::TraderLlama {
        mob.selectors.goals.add_goal(1, Box::new(PanicGoal::new(TRADER_PANIC_SPEED)));
        let targets = &mut mob.selectors.targets;
        targets.add_goal(1, Box::new(TraderLlamaDefendWanderingTraderGoal::default()));
        targets.add_goal(2, Box::new(NearestAttackableTargetGoal::new(Prey::Kinds(TRADER_ZOMBIES), true)));
        targets.add_goal(2, Box::new(NearestAttackableTargetGoal::new(Prey::Class(ILLAGER), true)));
    }
}

fn random_strength(random: &mut impl RandomSource) -> i32 {
    let max = if random.next_float() < STRONG_CHANCE { MAX_STRENGTH } else { COMMON_STRENGTH };
    1 + random.next_int_bounded(max)
}

pub fn finalize(entity: &mut Entity, random: &mut impl RandomSource, group: &mut Option<SpawnGroup>) {
    let strength = random_strength(random);
    set_strength(&mut entity.data, strength);
    let (variant, mut size) = match group {
        Some(SpawnGroup::Llamas { variant, size }) => (*variant, *size),
        _ => (random.next_int_bounded(VARIANT_NAMES.len() as i32), 0),
    };
    set_variant(&mut entity.data, variant);
    let health = stats::max_health(|bound| random.next_int_bounded(bound));
    mob_mut(&mut entity.behavior).living.attributes.set_base(MAX_HEALTH, f64::from(health));
    if size > 0
        && random.next_float() <= BABY_CHANCE
        && let Some(ageable) = mob_mut(&mut entity.behavior).kind.ageable_mut()
    {
        ageable.set_age(&mut entity.data, BABY_START_AGE);
    }
    size += 1;
    *group = Some(SpawnGroup::Llamas { variant, size });
}

pub fn offspring_strength(random: &mut impl RandomSource, strengths: [i32; 2]) -> i32 {
    let mut strength = random.next_int_bounded(strengths[0].max(strengths[1])) + 1;
    if random.next_float() < STRONGER_CHANCE {
        strength += 1;
    }
    strength
}

fn can_despawn(entity: &Entity, leashed_elsewhere: bool, store: &crate::game::entities::Entities) -> bool {
    let persistent = super::super::state(entity).is_some_and(|mob| mob.persistence_required);
    !super::tamed(&entity.data) && !leashed_elsewhere && store.player_riders(&entity.passengers) != 1 && !super::super::ageable::Ageable::age_locked(&entity.data) && !persistent
}

pub fn despawn_due(entity: &mut Entity, store: &crate::game::entities::Entities) -> bool {
    if super::equine(entity).is_none_or(|equine| equine.breed != Breed::TraderLlama) {
        return false;
    }
    let holder = entity.leash.as_ref().and_then(crate::game::entities::leash::Leash::holder);
    let trader = holder.and_then(|id| store.get(id)).filter(|holder| super::llama_view::is_wandering_trader(holder));
    if !can_despawn(entity, holder.is_some() && trader.is_none(), store) {
        return false;
    }
    let trader_delay = trader.and_then(super::llama_view::trader_despawn_delay);
    let pack = pack_of(entity);
    pack.despawn_delay = trader_delay.unwrap_or(pack.despawn_delay) - 1;
    pack.despawn_delay <= 0
}

fn pack_of(entity: &mut Entity) -> &mut Pack {
    match &mut mob_mut(&mut entity.behavior).kind {
        super::super::MobKind::Equine(equine) => &mut equine.pack,
        _ => unreachable!("only llamas have a pack"),
    }
}
