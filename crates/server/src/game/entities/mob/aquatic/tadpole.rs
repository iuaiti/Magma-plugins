use calcite_ai::brain::behaviors::{
    AnimalPanic, CountDownCooldownTicks, FollowTemptation, LookAtTargetSink, Lookable, MoveToTargetSink, SetEntityLookTargetSometimes, SetWalkTargetFromLookTarget,
    SwimStroll, TriggerIf,
};
use calcite_ai::brain::keys::TEMPTATION_COOLDOWN_TICKS;
use calcite_ai::brain::mobs::tadpole::{IDLE_IN_WATER_SPEED, PANIC_SPEED, TEMPTED_SPEED, update_activity};
use calcite_ai::brain::sensors::{HurtBySensor, NearestLivingEntitySensor, PlayerSensor, TemptingSensor};
use calcite_ai::brain::{Activity, ActivityData, Brain, Fixed, GateBehavior, MemoryKind, MemoryStatus, OneShot, OrderPolicy, PackedMemory, RunningPolicy};
use calcite_ai::{LookStyle, MoveStyle, SmoothSwimming};
use calcite_data::entity_data_ids::TADPOLE_AGE_LOCKED;
use calcite_nbt::{Compound, Tag};
use calcite_protocol::play::EntityValue;
use calcite_random::{LegacyRandom, RandomSource};

use super::super::ageable::{AGE_LOCK_PARTICLE_TICKS, Spot, age_lock_particle, age_lock_sound, can_use_golden_dandelion, feeding_seconds};
use super::super::brain_build::{default_timed, timed, type_id};
use super::super::interact::{Held, Interacted, Interactor, Swing};
use super::super::thinker::Thinker;
use super::super::view::MobCtx;
use super::super::{Conversion, MobBehavior, MobKind, MobSensor as BoxedSensor, MobState, frog, mob_mut};
use super::Aquatic;
use super::fish::FishKind;
use crate::game::entities::data::{SILENT, SynchedData};
use crate::game::entities::entity::{Behavior, Entity};
use crate::game::entities::tick::Effect;
use crate::game::play::body::Footstep;

pub const TADPOLE: &str = "minecraft:tadpole";
pub const TICKS_TO_BE_FROG: i32 = 24000;
const AGE: &str = "Age";
const AGE_LOCKED: &str = "AgeLocked";
const PLAYER: &str = "minecraft:player";
const GROW_UP_SOUND: &str = "minecraft:entity.tadpole.grow_up";
const GROW_UP_VOLUME: f32 = 0.15;
const GROW_UP_PITCH: f32 = 1.0;
const TICKS_PER_SECOND: i32 = 20;
const LOOK_DURATION: (i32, i32) = (45, 90);
const WALK_DURATION: (i32, i32) = (150, 250);
const PANIC_DURATION: (i32, i32) = (100, 120);
const PLAYER_LOOK_DISTANCE: f32 = 6.0;
const PLAYER_LOOK_INTERVAL: (i32, i32) = (30, 60);
const LOOK_WALK_CLOSE_ENOUGH: i32 = 3;
const LOOK_FROM_CENTER: i32 = 10;
const WALK_ABSENT: [(MemoryKind, MemoryStatus); 1] = [(MemoryKind::WalkTarget, MemoryStatus::ValueAbsent)];
const SMOOTH_SWIMMING: SmoothSwimming =
    SmoothSwimming { max_turn_x: 85, max_turn_y: 10, in_water_speed_modifier: 0.02, outside_water_speed_modifier: 0.1, apply_gravity: true };

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct Tadpole {
    pub age: i32,
    pub age_lock_particle_timer: i32,
}

pub fn age_locked(data: &SynchedData) -> bool {
    data.boolean(TADPOLE_AGE_LOCKED)
}

fn set_age_locked(data: &mut SynchedData, locked: bool) {
    data.set(TADPOLE_AGE_LOCKED, EntityValue::Bool(locked));
}

impl Tadpole {
    pub fn save(&self, data: &SynchedData, put: &mut impl FnMut(&str, Tag)) {
        put(AGE, Tag::Int(self.age));
        put(AGE_LOCKED, Tag::Byte(i8::from(age_locked(data))));
    }

    pub fn load(&mut self, tag: &Compound, data: &mut SynchedData) {
        self.age = tag.int(AGE).unwrap_or(0);
        set_age_locked(data, tag.boolean(AGE_LOCKED).unwrap_or(false));
    }

    pub fn bucket_tags(&self, data: &SynchedData, tag: &mut Compound) {
        tag.insert(AGE.to_owned(), Tag::Int(self.age));
        tag.insert(AGE_LOCKED.to_owned(), Tag::Byte(i8::from(age_locked(data))));
    }

    pub fn load_bucket_tags(&mut self, tag: &Compound, data: &mut SynchedData) {
        if let Some(age) = tag.int(AGE) {
            self.set_age(age);
        }
        set_age_locked(data, tag.boolean(AGE_LOCKED).unwrap_or(false));
    }

    fn ticks_left_until_adult(&self) -> i32 {
        (TICKS_TO_BE_FROG - self.age).max(0)
    }

    fn set_age(&mut self, age: i32) -> bool {
        self.age = age;
        self.age >= TICKS_TO_BE_FROG
    }
}

pub fn constructed(mob: &mut MobState) {
    mob.controls.movement.style = MoveStyle::SmoothSwimming(SMOOTH_SWIMMING);
    mob.controls.look.style = LookStyle::SmoothSwimming { max_y_rot_from_center: LOOK_FROM_CENTER };
}

fn tadpole_mut(entity: &mut Entity) -> Option<&mut Tadpole> {
    let Behavior::Mob(mob) = &mut entity.behavior else {
        return None;
    };
    match &mut mob.kind {
        MobKind::Aquatic(Aquatic::Fish(fish)) => match &mut fish.kind {
            FishKind::Tadpole(tadpole) => Some(tadpole),
            FishKind::Cod | FishKind::Salmon | FishKind::Pufferfish | FishKind::TropicalFish => None,
        },
        _ => None,
    }
}

fn grow_up(entity: &mut Entity) -> Effect {
    let mut after = Vec::new();
    if !entity.data.boolean(SILENT) {
        let source = mob_mut(&mut entity.behavior).voicing().source;
        let sound = Footstep { sound: super::super::voice::sound_id(GROW_UP_SOUND).into(), volume: GROW_UP_VOLUME, pitch: GROW_UP_PITCH, position: entity.body.position };
        after.push(Effect::Sound(sound, source));
    }
    Effect::Convert(Box::new(Conversion { kind: frog::FROG, keep: false, after, grown_from: Some(entity.size()), finalized: true }))
}

pub fn grows_on_load(entity: &mut Entity) -> bool {
    tadpole_mut(entity).is_some_and(|tadpole| tadpole.age >= TICKS_TO_BE_FROG)
}

pub fn grown_on_load(entity: &mut Entity) -> Option<Effect> {
    grows_on_load(entity).then(|| grow_up(entity))
}

pub fn ai_step(entity: &mut Entity, effects: &mut Vec<Effect>) {
    let locked = age_locked(&entity.data);
    let size = entity.size();
    let spot = Spot { position: entity.body.position, width: size.width, height: size.height };
    let Some(tadpole) = tadpole_mut(entity) else {
        return;
    };
    let grows = !locked && tadpole.set_age(tadpole.age + 1);
    let mut timer = tadpole.age_lock_particle_timer;
    if grows {
        effects.push(grow_up(entity));
    }
    effects.extend(age_lock_particle(&mut timer, locked, &mut entity.random, &spot).map(|(particle, at)| Effect::Particle(particle, at)));
    if let Some(tadpole) = tadpole_mut(entity) {
        tadpole.age_lock_particle_timer = timer;
    }
}

fn feed(entity: &mut Entity) -> Interacted {
    let tadpole = tadpole_mut(entity).expect("only tadpoles are fed as tadpoles");
    let seconds = feeding_seconds(tadpole.ticks_left_until_adult());
    let grows = tadpole.set_age(tadpole.age + seconds * TICKS_PER_SECOND);
    let mut effects = Vec::new();
    if grows {
        effects.push(grow_up(entity));
    }
    for _ in 0..3 {
        entity.random.next_double();
    }
    Interacted { swing: Some(Swing::Predicted), held: Held::Consumed, effects }
}

fn lock_age(entity: &mut Entity) -> Interacted {
    let locked = !age_locked(&entity.data);
    set_age_locked(&mut entity.data, locked);
    let tadpole = tadpole_mut(entity).expect("only tadpoles lock their age as tadpoles");
    tadpole.set_age(0);
    tadpole.age_lock_particle_timer = AGE_LOCK_PARTICLE_TICKS;
    if locked {
        mob_mut(&mut entity.behavior).persistence_required = true;
    }
    Interacted { swing: Some(Swing::Predicted), held: Held::Consumed, effects: age_lock_sound(locked, entity.body.position, entity.silent()).into_iter().collect() }
}

pub fn interact(entity: &mut Entity, player: &Interactor) -> Option<Interacted> {
    let timer = tadpole_mut(entity)?.age_lock_particle_timer;
    let held = player.held;
    if !held.is_empty() && frog::is_food(held.item) && !age_locked(&entity.data) {
        return Some(feed(entity));
    }
    if can_use_golden_dandelion(held, true, timer, entity.kind) {
        return Some(lock_age(entity));
    }
    None
}

fn in_water(mob: &MobCtx) -> bool {
    mob.me.in_water
}

fn core() -> ActivityData<MobBehavior> {
    let behaviors: Vec<Box<MobBehavior>> = vec![
        timed(AnimalPanic::new(PANIC_SPEED), PANIC_DURATION),
        timed(LookAtTargetSink, LOOK_DURATION),
        timed(MoveToTargetSink::default(), WALK_DURATION),
        default_timed(CountDownCooldownTicks::new(TEMPTATION_COOLDOWN_TICKS)),
    ];
    ActivityData::ranked(Activity::Core, 0, behaviors)
}

fn idle() -> ActivityData<MobBehavior> {
    let choices: Vec<(Box<MobBehavior>, i32)> = vec![
        (Box::new(OneShot::new(SwimStroll::new(IDLE_IN_WATER_SPEED))), 2),
        (Box::new(OneShot::new(SetWalkTargetFromLookTarget::new(Fixed(IDLE_IN_WATER_SPEED), LOOK_WALK_CLOSE_ENOUGH))), 3),
        (Box::new(OneShot::new(TriggerIf::new(in_water))), 5),
    ];
    let gate = GateBehavior::new(&WALK_ABSENT, &[], OrderPolicy::Ordered, RunningPolicy::TryAll, choices);
    let look = SetEntityLookTargetSometimes::new(Lookable::Kind(type_id(PLAYER)), PLAYER_LOOK_DISTANCE, PLAYER_LOOK_INTERVAL);
    let behaviors: Vec<(i32, Box<MobBehavior>)> = vec![
        (0, Box::new(OneShot::new(look))),
        (1, default_timed(FollowTemptation::new(Fixed(TEMPTED_SPEED)))),
        (2, Box::new(gate)),
    ];
    ActivityData::prioritized(Activity::Idle, behaviors)
}

pub fn make_brain(packed: Vec<PackedMemory>, random: &mut LegacyRandom) -> Thinker {
    let sensors: Vec<Box<BoxedSensor>> = vec![Box::new(NearestLivingEntitySensor), Box::new(PlayerSensor), Box::new(HurtBySensor), Box::new(TemptingSensor)];
    let (brain, mind) = Brain::build::<MobCtx<'_>>(sensors, vec![core(), idle()], packed, random);
    Thinker { mind, brain }
}

pub fn after_brain(ctx: &mut MobCtx<'_>) {
    update_activity(ctx);
}
