use calcite_ai::{PANDA_ROLLING, PANDA_SITTING, PANDA_SNEEZING, PandaGene, PlayerGlimpse};
use calcite_data::attribute_ids::{MAX_HEALTH, MOVEMENT_SPEED};
use calcite_items::{EquipmentSlot, ItemStack};
use calcite_java::mth;
use calcite_random::{LegacyRandom, RandomSource};

use super::super::ageable::in_item_tag;
use super::super::spawn::{Circumstances, SpawnGroup};
use super::super::wearing::set_item_slot;
use super::super::{MobKind, mob_mut, state};
use super::Fauna;
use super::panda::{self, EATS_FROM_GROUND, Panda, SNEEZE_TABLE};
use crate::game::entities::Entities;
use crate::game::entities::data::{SILENT, SynchedData};
use crate::game::entities::entity::Entity;
use crate::game::entities::tick::Effect;
use crate::game::entities::vibrations::game_event;
use crate::game::play::body::Footstep;
use crate::game::sounds::{NEUTRAL, sound_id};
use crate::world::Level;

const LOOK_LIMIT: f32 = 90.0;
const CANT_BREED_TICKS: [i32; 2] = [29, 14];
const SNEEZE_TICKS: i32 = 20;
const ROLL_STEPS: i32 = 32;
const ROLL_HOPS: [i32; 3] = [7, 15, 23];
const ROLL_LIFT: f64 = 0.27;
const ROLL_PUSH: f32 = 0.2;
const BABY_ROLL_PUSH: f32 = 0.1;
const EAT_ODDS: i32 = 80;
const EAT_DONE_AFTER: i32 = 80;
const EAT_DONE_ODDS: i32 = 20;
const SWALLOW_AFTER: i32 = 100;
const EAT_SOUND_PERIOD: i32 = 5;
const EAT_VOLUME: f32 = 0.5;
const EAT_PITCH_SPREAD: f32 = 0.2;
const EAT_PARTICLES: usize = 6;
const PARTICLE_DRAWS: usize = 6;
const SNEEZE_REACH: f64 = 10.0;
const MUTATION_ODDS: i32 = 32;
const EAT: &str = "minecraft:eat";

pub fn is_panda(entity: &Entity) -> bool {
    matches!(state(entity).map(|mob| &mob.kind), Some(MobKind::Fauna(Fauna::Panda(_))))
}

fn panda_mut(entity: &mut Entity) -> Option<&mut Panda> {
    match &mut mob_mut(&mut entity.behavior).kind {
        MobKind::Fauna(Fauna::Panda(panda)) => Some(panda),
        _ => None,
    }
}

fn held(entity: &Entity) -> Option<&ItemStack> {
    state(entity)?.equipment.get(EquipmentSlot::MainHand).filter(|stack| !stack.is_empty())
}

fn sound(entity: &Entity, name: &str, volume: f32, pitch: f32) -> Option<Effect> {
    let step = Footstep { sound: sound_id(name).into(), volume, pitch, position: entity.body.position };
    (!entity.data.boolean(SILENT)).then_some(Effect::Sound(step, NEUTRAL))
}

pub fn tick_end(entity: &mut Entity, around: (&Entities, &[PlayerGlimpse]), (level, difficulty): (&Level, u8), effects: &mut Vec<Effect>) {
    if !is_panda(entity) {
        return;
    }
    let thundering = level.is_thundering();
    if panda::variant(&entity.data) == PandaGene::Worried {
        if thundering && !entity.in_water() {
            panda::set_flag(&mut entity.data, PANDA_SITTING, true);
            panda::set_eating(&mut entity.data, false);
        } else if panda::eat_counter(&entity.data) <= 0 {
            panda::set_flag(&mut entity.data, PANDA_SITTING, false);
        }
    }
    let target = super::super::hostility::checked_target(entity, around, difficulty).map(|target| target.glimpse);
    if target.is_none()
        && let Some(panda) = panda_mut(entity)
    {
        panda.mind.got_bamboo = false;
        panda.mind.did_bite = false;
    }
    tick_unhappy(entity, target, effects);
    tick_sneeze(entity, around.0, effects);
    if panda::has(&entity.data, PANDA_ROLLING) {
        handle_roll(entity);
    } else if let Some(panda) = panda_mut(entity) {
        panda.roll_counter = 0;
    }
    if panda::has(&entity.data, PANDA_SITTING) {
        entity.body.rotation[1] = 0.0;
    }
    handle_eating(entity, thundering, effects);
}

fn tick_unhappy(entity: &mut Entity, target: Option<calcite_ai::Glimpse>, effects: &mut Vec<Effect>) {
    let unhappy = panda::unhappy_counter(&entity.data);
    if unhappy <= 0 {
        return;
    }
    if let Some(target) = target {
        let eye_y = entity.body.position[1] + f64::from(entity.size().eye_height);
        entity.body.rotation = calcite_ai::look_at_rotation(entity.body.position, eye_y, &target, entity.body.rotation, LOOK_LIMIT);
    }
    if CANT_BREED_TICKS.contains(&unhappy) {
        effects.extend(sound(entity, "minecraft:entity.panda.cant_breed", 1.0, 1.0));
    }
    let (slot, value) = panda::unhappy_value(unhappy - 1);
    entity.data.set(slot, value);
}

fn tick_sneeze(entity: &mut Entity, store: &Entities, effects: &mut Vec<Effect>) {
    if !panda::has(&entity.data, PANDA_SNEEZING) {
        return;
    }
    let count = panda::sneeze_counter(&entity.data) + 1;
    panda::set_sneeze_counter(&mut entity.data, count);
    if count > SNEEZE_TICKS {
        panda::set_flag(&mut entity.data, PANDA_SNEEZING, false);
        panda::set_sneeze_counter(&mut entity.data, 0);
        after_sneeze(entity, store, effects);
    } else if count == 1 {
        effects.extend(sound(entity, "minecraft:entity.panda.pre_sneeze", 1.0, 1.0));
    }
}

fn jumps_at_sneeze(entity: &Entity) -> bool {
    let baby = state(entity).is_some_and(|mob| mob.baby());
    !baby && entity.body.on_ground && !entity.in_water() && panda::can_perform_action(&entity.data, false)
}

fn after_sneeze(entity: &mut Entity, store: &Entities, effects: &mut Vec<Effect>) {
    effects.extend(sound(entity, "minecraft:entity.panda.sneeze", 1.0, 1.0));
    let area = entity.bounding_box().inflate([SNEEZE_REACH; 3]);
    let others = store.search(&area).into_iter().filter(|id| *id != entity.id);
    let mut jumpers: Vec<i32> = others.filter(|id| store.get(*id).is_some_and(|other| is_panda(other) && jumps_at_sneeze(other))).collect();
    if jumps_at_sneeze(entity) {
        jumpers.push(entity.id);
    }
    effects.push(Effect::Jump(jumpers));
    effects.push(Effect::Gift(SNEEZE_TABLE));
}

fn handle_roll(entity: &mut Entity) {
    let baby = state(entity).is_some_and(|mob| mob.baby());
    let on_ground = entity.body.on_ground;
    let yaw = entity.body.rotation[0];
    let movement = entity.body.delta;
    let Some(panda) = panda_mut(entity) else {
        return;
    };
    panda.roll_counter += 1;
    let counter = panda.roll_counter;
    if counter > ROLL_STEPS {
        panda::set_flag(&mut entity.data, PANDA_ROLLING, false);
        return;
    }
    let delta = if counter == 1 {
        let angle = yaw * mth::DEG_TO_RAD;
        let push = if baby { BABY_ROLL_PUSH } else { ROLL_PUSH };
        let x = movement[0] + f64::from(-mth::sin(f64::from(angle)) * push);
        let z = movement[2] + f64::from(mth::cos(f64::from(angle)) * push);
        panda.roll_delta = [x, 0.0, z];
        [x, ROLL_LIFT, z]
    } else if !ROLL_HOPS.contains(&counter) {
        [panda.roll_delta[0], movement[1], panda.roll_delta[2]]
    } else {
        [0.0, if on_ground { ROLL_LIFT } else { movement[1] }, 0.0]
    };
    entity.body.delta = delta;
}

fn handle_eating(entity: &mut Entity, thundering: bool, effects: &mut Vec<Effect>) {
    let holding = held(entity).is_some();
    let sitting = panda::has(&entity.data, PANDA_SITTING);
    let eating = panda::eat_counter(&entity.data) > 0;
    if !eating && sitting && !panda::scared(&entity.data, thundering) && holding && entity.random.next_int_bounded(EAT_ODDS) == 1 {
        panda::set_eating(&mut entity.data, true);
    } else if !holding || !sitting {
        panda::set_eating(&mut entity.data, false);
    }
    let count = panda::eat_counter(&entity.data);
    if count <= 0 {
        return;
    }
    if count % EAT_SOUND_PERIOD == 0 {
        eating_noise(entity, holding, effects);
    }
    if count > EAT_DONE_AFTER && entity.random.next_int_bounded(EAT_DONE_ODDS) == 1 {
        if count > SWALLOW_AFTER && held(entity).is_some_and(|stack| in_item_tag(stack.item, EATS_FROM_GROUND)) {
            set_item_slot(entity, EquipmentSlot::MainHand, None, effects);
            effects.push(game_event(entity, EAT));
            panda::set_flag(&mut entity.data, PANDA_SITTING, false);
        }
        panda::set_eating(&mut entity.data, false);
        return;
    }
    panda::set_eat_counter(&mut entity.data, count + 1);
}

fn eating_noise(entity: &mut Entity, holding: bool, effects: &mut Vec<Effect>) {
    let random = &mut entity.random;
    let volume = EAT_VOLUME + EAT_VOLUME * random.next_int_bounded(2) as f32;
    let pitch = (random.next_float() - random.next_float()) * EAT_PITCH_SPREAD + 1.0;
    if holding {
        for _ in 0..EAT_PARTICLES * PARTICLE_DRAWS {
            random.next_float();
        }
    }
    effects.extend(sound(entity, "minecraft:entity.panda.eat", volume, pitch));
}

pub fn hurt_server(entity: &mut Entity) {
    if is_panda(entity) {
        panda::set_flag(&mut entity.data, PANDA_SITTING, false);
    }
}

pub fn attack_sound(entity: &Entity) -> Option<(Footstep, i32)> {
    if !is_panda(entity) || entity.data.boolean(SILENT) {
        return None;
    }
    Some((Footstep { sound: sound_id("minecraft:entity.panda.bite").into(), volume: 1.0, pitch: 1.0, position: entity.body.position }, NEUTRAL))
}

pub fn after_think(entity: &mut Entity, effects: &mut Vec<Effect>) {
    let Some(panda) = panda_mut(entity) else {
        return;
    };
    if !std::mem::take(&mut panda.mind.drops_held) {
        return;
    }
    if let Some(stack) = held(entity).cloned() {
        effects.push(Effect::Drop(stack));
        set_item_slot(entity, EquipmentSlot::MainHand, None, effects);
    }
}

fn can_pick_up_and_eat(stack: &ItemStack) -> bool {
    in_item_tag(stack.item, EATS_FROM_GROUND)
}

pub fn pick_up(entity: &mut Entity, item: i32, stack: &ItemStack, effects: &mut Vec<Effect>) -> Option<()> {
    if !is_panda(entity) {
        return None;
    }
    if held(entity).is_some() || !can_pick_up_and_eat(stack) {
        return Some(());
    }
    effects.push(Effect::ThrownPickup(item));
    set_item_slot(entity, EquipmentSlot::MainHand, Some(stack.clone()), effects);
    mob_mut(&mut entity.behavior).equipment.set_guaranteed_drop(EquipmentSlot::MainHand);
    effects.push(Effect::PickedUp(item, stack.count));
    Some(())
}

pub fn set_attributes(entity: &mut Entity) {
    let gene = panda::variant(&entity.data);
    let attributes = &mut mob_mut(&mut entity.behavior).living.attributes;
    if gene == PandaGene::Weak {
        attributes.set_base(MAX_HEALTH, panda::WEAK_HEALTH);
    }
    if gene == PandaGene::Lazy {
        attributes.set_base(MOVEMENT_SPEED, panda::LAZY_SPEED);
    }
}

pub fn finalize(entity: &mut Entity, _spawn: &Circumstances, random: &mut impl RandomSource, group: &mut Option<SpawnGroup>) {
    let main = panda::random_gene(random);
    panda::set_main_gene(&mut entity.data, main);
    let hidden = panda::random_gene(random);
    panda::set_hidden_gene(&mut entity.data, hidden);
    set_attributes(entity);
    group.get_or_insert(SpawnGroup::Ageable { size: 0, babies: true, baby_chance: panda::BABY_CHANCE });
}

fn one_of_genes(parent: &SynchedData, random: &mut LegacyRandom) -> PandaGene {
    if random.next_boolean() { panda::main_gene(parent) } else { panda::hidden_gene(parent) }
}

pub fn spend_gene_pick(parent: &mut Entity) {
    if is_panda(parent) {
        parent.random.next_boolean();
    }
}

pub fn inherit_genes(child: &mut Entity, mother: &Entity, father: &Entity) {
    if !is_panda(child) {
        return;
    }
    let mut randoms = vec![(mother.id, mother.random.clone())];
    if father.id != mother.id {
        randoms.push((father.id, father.random.clone()));
    }
    let mut pick = |parent: &Entity| {
        let random = randoms.iter_mut().find(|(id, _)| *id == parent.id).map(|(_, random)| random).expect("both parents have a random");
        one_of_genes(&parent.data, random)
    };
    let (main_parent, hidden_parent) = if child.random.next_boolean() { (mother, father) } else { (father, mother) };
    let main = pick(main_parent);
    let hidden = pick(hidden_parent);
    panda::set_main_gene(&mut child.data, main);
    panda::set_hidden_gene(&mut child.data, hidden);
    if child.random.next_int_bounded(MUTATION_ODDS) == 0 {
        let gene = panda::random_gene(&mut child.random);
        panda::set_main_gene(&mut child.data, gene);
    }
    if child.random.next_int_bounded(MUTATION_ODDS) == 0 {
        let gene = panda::random_gene(&mut child.random);
        panda::set_hidden_gene(&mut child.data, gene);
    }
    set_attributes(child);
}
