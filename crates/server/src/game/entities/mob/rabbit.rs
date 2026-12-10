use calcite_ai::{
    BreedGoal, ClimbOnTopOfPowderSnowGoal, FloatGoal, HopperAvoidGoal, HopperPanicGoal, Hops, HurtByTargetGoal, LookAtPlayerGoal, MeleeAttackGoal,
    MoveStyle, NearestAttackableTargetGoal, Prey, RaidGardenGoal, RandomStrollGoal, TemptGoal, Threats,
};
use calcite_data::attribute_ids::{ARMOR, ATTACK_DAMAGE};
use calcite_data::entity_data_ids::RABBIT_DATA_TYPE_ID;
use calcite_nbt::{Compound, Tag};
use calcite_protocol::play::{self, EntityValue};
use calcite_random::{LegacyRandom, RandomSource};

use super::ageable::{Animal, in_item_tag};
use super::offspring::Inherit;
use super::sheep::in_biome_tag;
use super::voice::{Voice, sound_id};
use super::{MobKind, MobState, SpawnGroup};
use crate::game::component::{self, Component, Contents};
use crate::game::entities::data::{CUSTOM_NAME, SILENT, SynchedData};
use crate::game::entities::entity::{Behavior, Entity};
use crate::game::entities::tick::Effect;
use crate::game::play::body::{Body, Footstep, Physique, Place};
use crate::physics::Dimensions;

pub const RABBIT: &str = "minecraft:rabbit";
pub const BABY_DIMENSIONS: Dimensions = Dimensions {
    width: 0.24,
    height: 0.4,
    eye_height: 0.39,
};
const RABBIT_FOOD: &str = "minecraft:rabbit_food";
const AMBIENT: &str = "minecraft:entity.rabbit.ambient";
const HURT: &str = "minecraft:entity.rabbit.hurt";
const DEATH: &str = "minecraft:entity.rabbit.death";
pub const JUMP_SOUND: &str = "minecraft:entity.rabbit.jump";
const JUMP_PITCH_SCALE: f32 = 0.8;
const JUMP_PITCH_SPREAD: f32 = 0.2;
const JUMP_PITCH: f32 = 1.0;
const KILLER_BUNNY: &str = "entity.minecraft.killer_bunny";
const EVIL_MODIFIER: &str = "minecraft:evil";
const EVIL_ATTACK_BONUS: f64 = 5.0;
const EVIL_ARMOR: f64 = 8.0;
const EVIL_ATTACK_SPEED: f64 = 1.4;
const WOLVES: &[&str] = &["minecraft:wolf"];
const ATTACK_SOUND: &str = "minecraft:entity.rabbit.attack";
const ATTACK_PITCH_SPREAD: f32 = 0.2;
const ADD_VALUE: u8 = 0;
const RABBIT_TYPE: &str = "RabbitType";
const MORE_CARROT_TICKS: &str = "MoreCarrotTicks";
const WHITE_BIOMES: &str = "minecraft:spawns_white_rabbits";
const GOLD_BIOMES: &str = "minecraft:spawns_gold_rabbits";
const BROWN: i32 = 0;
const WHITE: i32 = 1;
const BLACK: i32 = 2;
const WHITE_SPLOTCHED: i32 = 3;
const GOLD: i32 = 4;
const SALT: i32 = 5;
const EVIL: i32 = 99;
const VARIANTS: [i32; 7] = [BROWN, WHITE, BLACK, WHITE_SPLOTCHED, GOLD, SALT, EVIL];
const VARIANT_NAMES: [&str; 7] = ["brown", "white", "black", "white_splotched", "gold", "salt", "evil"];
const VARIANT_ROLL: i32 = 100;
const GROUP_BABY_CHANCE: f32 = 1.0;
const WHITE_SHARE: i32 = 80;
const BROWN_SHARE: i32 = 50;
const SALT_SHARE: i32 = 90;
const MUTATION_CHANCE: i32 = 20;
const HOP_EVENT: u8 = 1;
const IDLE_ANIMATION_SPREAD: i32 = 40;
const PANIC_SPEED: f64 = 2.2;
const BREED_SPEED: f64 = 0.8;
const TEMPT_SPEED: f64 = 1.0;
const FLEE_SPEED: f64 = 2.2;
const PLAYER_DISTANCE: f32 = 8.0;
const WOLF_DISTANCE: f32 = 10.0;
const MONSTER_DISTANCE: f32 = 4.0;
const STROLL_SPEED: f64 = 0.6;
const LOOK_DISTANCE: f32 = 10.0;
const SLOW_JUMP: f32 = 0.2;
const FAST_JUMP: f32 = 0.3;
const HIGH_JUMP: f32 = 0.5;
const HIGH_STEP: f64 = 0.5;
const SLOW_SPEED: f64 = 0.6;
const DEFAULT_JUMP: f32 = 0.42;
const STANDING_SQR: f64 = 0.01;
const PUSH_SPEED: f32 = 0.1;
const BABY_PUSH: f32 = 0.5;
const ADULT_PUSH: f32 = 1.5;

#[derive(Default)]
pub struct Rabbit {
    pub animal: Animal,
    pub hops: Hops,
}

pub fn register_goals(mob: &mut MobState) {
    let goals = &mut mob.selectors.goals;
    goals.add_goal(1, Box::new(FloatGoal::new()));
    mob.navigation.path.set_can_float(true);
    goals.add_goal(1, Box::new(ClimbOnTopOfPowderSnowGoal));
    goals.add_goal(1, Box::new(HopperPanicGoal::new(PANIC_SPEED)));
    goals.add_goal(2, Box::new(BreedGoal::new(BREED_SPEED)));
    goals.add_goal(3, Box::new(TemptGoal::new(TEMPT_SPEED, Box::new(is_food), false)));
    goals.add_goal(4, Box::new(HopperAvoidGoal::new(Threats::Players, PLAYER_DISTANCE, FLEE_SPEED, FLEE_SPEED)));
    goals.add_goal(4, Box::new(HopperAvoidGoal::new(Threats::Wolves, WOLF_DISTANCE, FLEE_SPEED, FLEE_SPEED)));
    goals.add_goal(4, Box::new(HopperAvoidGoal::new(Threats::Monsters, MONSTER_DISTANCE, FLEE_SPEED, FLEE_SPEED)));
    goals.add_goal(5, Box::new(RaidGardenGoal::default()));
    goals.add_goal(6, Box::new(RandomStrollGoal::water_avoiding(STROLL_SPEED)));
    goals.add_goal(11, Box::new(LookAtPlayerGoal::new(LOOK_DISTANCE)));
    let movement = &mut mob.controls.movement;
    movement.style = MoveStyle::Hopping { next_jump_speed: 0.0, in_water: false };
    mob.navigation.path.set_speed_modifier(0.0);
    let wanted = movement.wanted();
    movement.set_wanted_position(wanted, 0.0);
}

pub fn constructed(random: &mut LegacyRandom) {
    random.next_int_bounded(IDLE_ANIMATION_SPREAD);
}

pub fn is_food(item: u32) -> bool {
    in_item_tag(item, RABBIT_FOOD)
}

pub fn variant(data: &SynchedData) -> i32 {
    data.int(RABBIT_DATA_TYPE_ID)
}

pub fn variant_at(index: usize) -> Option<i32> {
    VARIANTS.get(index).copied()
}

pub fn variant_name(data: &SynchedData) -> &'static str {
    let id = by_id(variant(data));
    VARIANTS.iter().position(|&known| known == id).map_or(VARIANT_NAMES[0], |index| VARIANT_NAMES[index])
}

fn by_id(id: i32) -> i32 {
    if VARIANTS.contains(&id) { id } else { BROWN }
}

pub fn set_variant(entity: &mut Entity, variant: i32) {
    let evil = variant == EVIL;
    let named = entity.custom_name.is_some();
    let Entity { data, behavior, custom_name, .. } = entity;
    let Behavior::Mob(mob) = behavior else {
        return;
    };
    let attributes = &mut mob.living.attributes;
    if evil {
        attributes.set_base(ARMOR, EVIL_ARMOR);
        mob.selectors.goals.add_goal(4, Box::new(MeleeAttackGoal::new(EVIL_ATTACK_SPEED, true)));
        let targets = &mut mob.selectors.targets;
        targets.add_goal(1, Box::new(HurtByTargetGoal::alerting_others(&[])));
        targets.add_goal(2, Box::new(NearestAttackableTargetGoal::new(Prey::Players, true)));
        targets.add_goal(2, Box::new(NearestAttackableTargetGoal::new(Prey::Kinds(WOLVES), true)));
        let attributes = &mut mob.living.attributes;
        attributes.replace_modifier(ATTACK_DAMAGE, EVIL_MODIFIER, EVIL_ATTACK_BONUS, ADD_VALUE);
        if !named {
            let name = Component::from(Contents::Translatable { key: KILLER_BUNNY.to_owned(), fallback: None, args: Vec::new() });
            data.set(CUSTOM_NAME, EntityValue::Name(Some(component::encode(&name))));
            *custom_name = Some(name);
        }
    } else {
        attributes.remove_modifier(ATTACK_DAMAGE, EVIL_MODIFIER);
    }
    if let MobKind::Rabbit(rabbit) = &mut mob.kind {
        rabbit.hops.evil = evil;
    }
    data.set(RABBIT_DATA_TYPE_ID, EntityValue::Int(variant));
}

pub fn spawn_variant(biome: Option<u32>, random: &mut impl RandomSource) -> i32 {
    let roll = random.next_int_bounded(VARIANT_ROLL);
    if in_biome_tag(WHITE_BIOMES, biome) {
        if roll < WHITE_SHARE { WHITE } else { WHITE_SPLOTCHED }
    } else if in_biome_tag(GOLD_BIOMES, biome) {
        GOLD
    } else if roll < BROWN_SHARE {
        BROWN
    } else if roll < SALT_SHARE {
        SALT
    } else {
        BLACK
    }
}

pub fn finalize_spawn(entity: &mut Entity, biome: Option<u32>, random: &mut impl RandomSource, group: &mut Option<SpawnGroup>) {
    let drawn = spawn_variant(biome, random);
    let (variant, size) = match group {
        Some(SpawnGroup::Rabbits { variant, size }) => (*variant, *size),
        _ => (drawn, 0),
    };
    set_variant(entity, variant);
    if size > 0
        && random.next_float() <= GROUP_BABY_CHANCE
        && let Some(ageable) = super::mob_mut(&mut entity.behavior).kind.ageable_mut()
    {
        ageable.set_age(&mut entity.data, super::ageable::baby_start_age(entity.kind));
    }
    *group = Some(SpawnGroup::Rabbits { variant, size: size + 1 });
}

pub fn offspring(random: &mut LegacyRandom, _mother: &SynchedData, _father: &SynchedData) -> Inherit {
    if random.next_int_bounded(MUTATION_CHANCE) == 0 {
        Inherit::Mutant
    } else if random.next_boolean() {
        Inherit::Father
    } else {
        Inherit::Mother
    }
}

pub fn inherited(mother: &SynchedData, father: &SynchedData, inherit: Inherit, biome_variant: i32) -> i32 {
    match inherit {
        Inherit::Mutant => biome_variant,
        Inherit::Father => variant(father),
        Inherit::Mother | Inherit::Mixed | Inherit::Foal(_) => variant(mother),
    }
}

pub fn voice(voice: Voice) -> Option<u32> {
    match voice {
        Voice::Ambient => Some(sound_id(AMBIENT)),
        Voice::Hurt => Some(sound_id(HURT)),
        Voice::Death => Some(sound_id(DEATH)),
        Voice::Eat | Voice::Step => None,
    }
}

pub fn jump_pitch(random: &mut LegacyRandom) -> f32 {
    ((random.next_float() - random.next_float()) * JUMP_PITCH_SPREAD + JUMP_PITCH) * JUMP_PITCH_SCALE
}

pub fn jump_from_ground(entity: &mut Entity, place: &Place, physique: &Physique) -> Option<Effect> {
    let width = entity.size().width;
    let id = entity.id;
    let Entity { body, behavior, .. } = entity;
    let mob = super::mob_mut(behavior);
    if !matches!(mob.kind, MobKind::Rabbit(_)) {
        body.jump_from_ground(place, physique);
        return None;
    }
    body.jump_from_ground_scaled(place, physique, jump_multiplier(mob, body, width));
    Some(after_jump(mob, body, id))
}

fn jump_multiplier(mob: &MobState, body: &Body, width: f32) -> f32 {
    let speed = mob.controls.movement.speed_modifier();
    let mut power = if speed <= SLOW_SPEED { SLOW_JUMP } else { FAST_JUMP };
    let y = body.position[1];
    if let Some(path) = mob.navigation.path.path()
        && !path.is_done()
        && path.next_entity_pos(width)[1] > y + HIGH_STEP
    {
        power = HIGH_JUMP;
    }
    let [_, horizontal] = body.collisions();
    if horizontal || mob.living.jumping && mob.controls.movement.wanted()[1] > y + HIGH_STEP {
        power = HIGH_JUMP;
    }
    power / DEFAULT_JUMP
}

fn after_jump(mob: &MobState, body: &mut Body, id: i32) -> Effect {
    if mob.controls.movement.speed_modifier() > 0.0 {
        let [x, _, z] = body.delta;
        if x * x + z * z < STANDING_SQR {
            let lift = if mob.baby() { BABY_PUSH } else { ADULT_PUSH };
            body.move_relative(PUSH_SPEED, [0.0, lift, 1.0]);
        }
    }
    Effect::ToTrackers(play::entity_event(id, HOP_EVENT))
}

impl Rabbit {
    pub fn save(&self, data: &SynchedData, put: &mut impl FnMut(&str, Tag)) {
        put(RABBIT_TYPE, Tag::Int(variant(data)));
        put(MORE_CARROT_TICKS, Tag::Int(self.hops.more_carrot_ticks));
    }

    pub fn load(&mut self, tag: &Compound, data: &mut SynchedData) {
        let variant = tag.int(RABBIT_TYPE).map_or(BROWN, by_id);
        data.set(RABBIT_DATA_TYPE_ID, EntityValue::Int(variant));
        self.hops.more_carrot_ticks = tag.int(MORE_CARROT_TICKS).unwrap_or(0);
    }
}

pub fn attack_sound(entity: &mut Entity) -> Option<(Footstep, i32)> {
    let evil = matches!(&super::state(entity)?.kind, MobKind::Rabbit(rabbit) if rabbit.hops.evil);
    if !evil {
        return None;
    }
    let pitch = (entity.random.next_float() - entity.random.next_float()) * ATTACK_PITCH_SPREAD + 1.0;
    if entity.data.boolean(SILENT) {
        return None;
    }
    let position = entity.body.position;
    Some((Footstep { sound: sound_id(ATTACK_SOUND).into(), volume: 1.0, pitch, position }, super::monster::HOSTILE))
}
