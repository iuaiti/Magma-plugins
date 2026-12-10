use calcite_ai::{FloatGoal, FollowMobGoal, FollowOwnerGoal, LandOnOwnersShoulderGoal, LookAtPlayerGoal, MoveStyle, ParrotWanderGoal, SitWhenOrderedToGoal, TamablePanicGoal};
use calcite_data::entity_data_ids::PARROT_DATA_VARIANT_ID;
use calcite_nbt::{Compound, Tag};
use calcite_pathfinding::{NavigationKind, PathType};
use calcite_protocol::play::EntityValue;
use calcite_random::RandomSource;

use super::super::MobState;
use super::super::ageable::{Animal, in_item_tag};
use super::super::navigation::Navigation;
use super::super::voice::{Voice, sound_id};
use super::pet::Pet;
use crate::game::entities::Entities;
use crate::game::entities::data::{SILENT, SynchedData};
use crate::physics::{Aabb, Dimensions};

pub const PARROT: &str = "minecraft:parrot";
pub const CLASS_NAME: &str = "Parrot";
pub const DIMENSIONS: Dimensions = Dimensions { width: 0.5, height: 0.9, eye_height: 0.54 };
pub const STEP_VOLUME: f32 = 0.15;
pub const IMITATION_VOLUME: f32 = 0.7;
pub const IMITATION_ODDS: i32 = 400;
pub const RIDE_COOLDOWN: i32 = 100;
pub const VARIANT: &str = "Variant";
const VARIANTS: i32 = 5;
const VARIANT_NAMES: [&str; VARIANTS as usize] = ["red_blue", "blue", "green", "yellow_blue", "gray"];
const PARROT_FOOD: &str = "minecraft:parrot_food";
const POISONOUS_FOOD: &str = "minecraft:parrot_poisonous_food";
const PANIC_SPEED: f64 = 1.25;
const LOOK_DISTANCE: f32 = 8.0;
const FOLLOW_SPEED: f64 = 1.0;
const FOLLOW_START: f32 = 5.0;
const FOLLOW_STOP: f32 = 1.0;
const WANDER_SPEED: f64 = 1.0;
const FOLLOW_MOB_SPEED: f64 = 1.0;
const FOLLOW_MOB_STOP: f32 = 3.0;
const FOLLOW_MOB_AREA: f32 = 7.0;
const FLYING_MAX_TURN: i32 = 10;
const IMITATION_RANGE: f64 = 20.0;
const RARE_IMITATION_ODDS: i32 = 1000;
const PITCH_SPREAD: f32 = 0.2;
const AMBIENT: &str = "minecraft:entity.parrot.ambient";
const FLY: &str = "minecraft:entity.parrot.fly";
const FLY_VOLUME: f32 = 0.15;
const IMITATIONS: &[(&str, &str)] = &[
    ("minecraft:blaze", "minecraft:entity.parrot.imitate.blaze"),
    ("minecraft:bogged", "minecraft:entity.parrot.imitate.bogged"),
    ("minecraft:breeze", "minecraft:entity.parrot.imitate.breeze"),
    ("minecraft:camel_husk", "minecraft:entity.parrot.imitate.camel_husk"),
    ("minecraft:cave_spider", "minecraft:entity.parrot.imitate.spider"),
    ("minecraft:creaking", "minecraft:entity.parrot.imitate.creaking"),
    ("minecraft:creeper", "minecraft:entity.parrot.imitate.creeper"),
    ("minecraft:drowned", "minecraft:entity.parrot.imitate.drowned"),
    ("minecraft:elder_guardian", "minecraft:entity.parrot.imitate.elder_guardian"),
    ("minecraft:ender_dragon", "minecraft:entity.parrot.imitate.ender_dragon"),
    ("minecraft:endermite", "minecraft:entity.parrot.imitate.endermite"),
    ("minecraft:evoker", "minecraft:entity.parrot.imitate.evoker"),
    ("minecraft:frostbite", "minecraft:entity.parrot.imitate.frostbite"),
    ("minecraft:ghast", "minecraft:entity.parrot.imitate.ghast"),
    ("minecraft:guardian", "minecraft:entity.parrot.imitate.guardian"),
    ("minecraft:hoglin", "minecraft:entity.parrot.imitate.hoglin"),
    ("minecraft:husk", "minecraft:entity.parrot.imitate.husk"),
    ("minecraft:illusioner", "minecraft:entity.parrot.imitate.illusioner"),
    ("minecraft:magma_cube", "minecraft:entity.parrot.imitate.magma_cube"),
    ("minecraft:parched", "minecraft:entity.parrot.imitate.parched"),
    ("minecraft:phantom", "minecraft:entity.parrot.imitate.phantom"),
    ("minecraft:piglin", "minecraft:entity.parrot.imitate.piglin"),
    ("minecraft:piglin_brute", "minecraft:entity.parrot.imitate.piglin_brute"),
    ("minecraft:pillager", "minecraft:entity.parrot.imitate.pillager"),
    ("minecraft:ravager", "minecraft:entity.parrot.imitate.ravager"),
    ("minecraft:shulker", "minecraft:entity.parrot.imitate.shulker"),
    ("minecraft:silverfish", "minecraft:entity.parrot.imitate.silverfish"),
    ("minecraft:skeleton", "minecraft:entity.parrot.imitate.skeleton"),
    ("minecraft:slime", "minecraft:entity.parrot.imitate.slime"),
    ("minecraft:spider", "minecraft:entity.parrot.imitate.spider"),
    ("minecraft:stray", "minecraft:entity.parrot.imitate.stray"),
    ("minecraft:vex", "minecraft:entity.parrot.imitate.vex"),
    ("minecraft:vindicator", "minecraft:entity.parrot.imitate.vindicator"),
    ("minecraft:warden", "minecraft:entity.parrot.imitate.warden"),
    ("minecraft:witch", "minecraft:entity.parrot.imitate.witch"),
    ("minecraft:wither", "minecraft:entity.parrot.imitate.wither"),
    ("minecraft:wither_skeleton", "minecraft:entity.parrot.imitate.wither_skeleton"),
    ("minecraft:zoglin", "minecraft:entity.parrot.imitate.zoglin"),
    ("minecraft:zombie", "minecraft:entity.parrot.imitate.zombie"),
    ("minecraft:zombie_horse", "minecraft:entity.parrot.imitate.zombie_horse"),
    ("minecraft:zombie_nautilus", "minecraft:entity.parrot.imitate.zombie_nautilus"),
    ("minecraft:zombie_villager", "minecraft:entity.parrot.imitate.zombie_villager"),
];

pub struct Parrot {
    pub animal: Animal,
    pub pet: Pet,
    pub flap_speed: f32,
}

impl Parrot {
    pub fn new() -> Parrot {
        let mut animal = Animal::default();
        animal.ageable.never_baby = true;
        Parrot { animal, pet: Pet::default(), flap_speed: 0.0 }
    }
}

pub fn is_food(item: u32) -> bool {
    in_item_tag(item, PARROT_FOOD)
}

pub fn wing_beat(parrot: &Parrot) -> crate::game::play::body::WingBeat {
    crate::game::play::body::WingBeat { speed: parrot.flap_speed, sound: Some((sound_id(FLY), FLY_VOLUME)) }
}

pub fn is_poisonous(item: u32) -> bool {
    in_item_tag(item, POISONOUS_FOOD)
}

pub fn register_goals(mob: &mut MobState) {
    mob.navigation = Navigation::of(NavigationKind::Flying, &mob.living);
    mob.navigation.path.set_can_open_doors(false);
    mob.navigation.path.set_can_float(true);
    let goals = &mut mob.selectors.goals;
    goals.add_goal(0, Box::new(TamablePanicGoal::new(PANIC_SPEED)));
    goals.add_goal(0, Box::new(FloatGoal::new()));
    goals.add_goal(1, Box::new(LookAtPlayerGoal::new(LOOK_DISTANCE)));
    goals.add_goal(2, Box::new(SitWhenOrderedToGoal));
    goals.add_goal(2, Box::new(FollowOwnerGoal::new(FOLLOW_SPEED, FOLLOW_START, FOLLOW_STOP)));
    goals.add_goal(2, Box::new(ParrotWanderGoal::new(WANDER_SPEED)));
    goals.add_goal(3, Box::new(LandOnOwnersShoulderGoal::default()));
    goals.add_goal(3, Box::new(FollowMobGoal::new(FOLLOW_MOB_SPEED, FOLLOW_MOB_STOP, FOLLOW_MOB_AREA)));
    mob.controls.movement.style = MoveStyle::Flying { max_turn: FLYING_MAX_TURN, hovers_in_place: false };
    for path_type in [PathType::FireInNeighbor, PathType::Fire, PathType::AvoidInAir] {
        mob.navigation.malus.set(path_type, -1.0);
    }
}

pub fn variant(data: &SynchedData) -> i32 {
    data.int(PARROT_DATA_VARIANT_ID).clamp(0, VARIANTS - 1)
}

pub fn variant_name(data: &SynchedData) -> &'static str {
    VARIANT_NAMES[variant(data) as usize]
}

pub fn set_variant(data: &mut SynchedData, variant: i32) {
    data.set(PARROT_DATA_VARIANT_ID, EntityValue::Int(variant.clamp(0, VARIANTS - 1)));
}

pub fn pick_variant(data: &mut SynchedData, random: &mut impl RandomSource) {
    set_variant(data, random.next_int_bounded(VARIANTS));
}

pub fn shoulder_variant(tag: &Compound) -> Option<i32> {
    if tag.string("id") != Some(PARROT) {
        return None;
    }
    tag.int(VARIANT).map(|variant| variant.clamp(0, VARIANTS - 1))
}

pub fn pitch(random: &mut impl RandomSource) -> f32 {
    (random.next_float() - random.next_float()) * PITCH_SPREAD + 1.0
}

fn imitation(kind: usize) -> Option<&'static str> {
    let name = calcite_data::entity_types()[kind].name;
    IMITATIONS.iter().find(|(mob, _)| *mob == name).map(|(_, sound)| *sound)
}

pub fn imitate_nearby_mobs(able: bool, store: &Entities, area: &Aabb, random: &mut impl RandomSource) -> Option<(&'static str, f32)> {
    if !able || random.next_int_bounded(2) != 0 {
        return None;
    }
    let mobs: Vec<_> = store
        .search(&area.inflate([IMITATION_RANGE; 3]))
        .into_iter()
        .filter_map(|id| store.get(id))
        .filter(|entity| super::super::is_mob(entity) && !entity.data.boolean(SILENT) && imitation(entity.kind).is_some())
        .collect();
    if mobs.is_empty() {
        return None;
    }
    let mob = mobs[random.next_int_bounded(mobs.len() as i32) as usize];
    let sound = imitation(mob.kind)?;
    Some((sound, pitch(random)))
}

pub fn ambient_sound(random: &mut impl RandomSource, peaceful: bool) -> &'static str {
    if !peaceful && random.next_int_bounded(RARE_IMITATION_ODDS) == 0 {
        let (_, sound) = IMITATIONS[random.next_int_bounded(IMITATIONS.len() as i32) as usize];
        return sound;
    }
    AMBIENT
}

pub fn voice(voice: Voice) -> Option<u32> {
    match voice {
        Voice::Ambient => Some(sound_id(AMBIENT)),
        Voice::Hurt => Some(sound_id("minecraft:entity.parrot.hurt")),
        Voice::Death => Some(sound_id("minecraft:entity.parrot.death")),
        Voice::Eat => Some(sound_id("minecraft:entity.parrot.eat")),
        Voice::Step => Some(sound_id("minecraft:entity.parrot.step")),
    }
}

impl Parrot {
    pub fn save(&self, data: &SynchedData, put: &mut impl FnMut(&str, Tag)) {
        self.pet.save(data, put);
        put(VARIANT, Tag::Int(variant(data)));
    }

    pub fn load(&mut self, tag: &Compound, data: &mut SynchedData) {
        self.pet.load(tag, data);
        set_variant(data, tag.int(VARIANT).unwrap_or(0));
    }
}
