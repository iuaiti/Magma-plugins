use calcite_ai::{DolphinPlayView, DolphinView, MotionView, Ridden, RiddenFollowerView, Rider};
use calcite_data::effect_ids::DOLPHINS_GRACE;
use calcite_data::damage_type_ids::DRY_OUT;
use calcite_items::{EquipmentSlot, ItemStack};
use calcite_java::mth;
use calcite_pathfinding::{BlockPathTypes, PathComputationType};
use calcite_physics::FluidState;
use calcite_protocol::play;
use calcite_random::{LegacyRandom, RandomSource};
use calcite_structures::definition::structure_tag;

use super::super::ageable::{Ageable, feeding_seconds};
use super::super::hurt::{Place as HurtPlace, hurt};
use super::super::interact::{Held, Interacted, Interactor, Swing};
use super::super::living::no_ai;
use super::super::view::MobCtx;
use super::super::wearing::set_item_slot;
use super::super::{MobKind, mob_mut};
use super::Aquatic;
use super::dolphin::{self, Dolphin, Drying};
use crate::game::entities::data::SILENT;
use crate::game::entities::entity::{Behavior, Entity};
use crate::game::entities::tick::Effect;
use crate::game::play::DamageSource;
use crate::game::play::body::{Footstep, Place};
use crate::game::play::EffectInstance;
use crate::world::Level;

const BUBBLE_COLUMN: &str = "minecraft:bubble_column";
const BLOCKS_DOLPHIN_JUMP: &str = "minecraft:blocks_dolphin_jump";
const DOLPHIN_TRIES_TO_FIND: &str = "minecraft:dolphin_tries_to_find";
const GRACE_TICKS: i32 = 100;
const ABSTRACT_BOAT: &str = "AbstractBoat";
const MOVED: f64 = 1.0e-5f32 as f64;
const NEUTRAL: i32 = 6;
const ITEM_REACH: f64 = 8.0;
const HAND_DROP: f32 = 0.3;
const THROW_POWER: f32 = 0.3;
const THROW_LIFT: f32 = 1.5;
const THROW_SPREAD: f32 = 0.02;
const THROW_PICKUP_DELAY: i32 = 40;
const DRY_OUT_DAMAGE: f32 = 1.0;

pub struct Thrown {
    pub stack: ItemStack,
    pub position: [f64; 3],
    pub delta: [f64; 3],
    pub pickup_delay: i32,
    pub thrower: u128,
}

fn dolphin_of(entity: &mut Entity) -> Option<&mut Dolphin> {
    match &mut entity.behavior {
        Behavior::Mob(mob) => match &mut mob.kind {
            MobKind::Aquatic(Aquatic::Dolphin(dolphin)) => Some(dolphin),
            _ => None,
        },
        _ => None,
    }
}

impl MobCtx<'_> {
    fn dolphin(&self) -> Option<&Dolphin> {
        match self.aquatic.as_deref() {
            Some(Aquatic::Dolphin(dolphin)) => Some(dolphin),
            _ => None,
        }
    }

    fn dolphin_mut(&mut self) -> Option<&mut Dolphin> {
        match self.aquatic.as_deref_mut() {
            Some(Aquatic::Dolphin(dolphin)) => Some(dolphin),
            _ => None,
        }
    }

    fn fixed_sound(&mut self, name: &str) {
        if self.data.boolean(SILENT) {
            return;
        }
        let sound = crate::game::sounds::sound_id(name);
        let step = Footstep { sound: sound.into(), volume: 1.0, pitch: 1.0, position: self.me.body.position };
        self.effects.push(Effect::Sound(step, NEUTRAL));
    }

    fn state_at(&self, block: [i32; 3]) -> calcite_data::BlockState {
        self.me.world.block_state(self.me.level, block)
    }
}

impl MotionView for MobCtx<'_> {
    fn move_relative(&mut self, speed: f32) {
        let living = &self.me.living;
        let input = [living.xxa, living.yya, living.zza];
        self.me.body.move_relative(speed, input);
    }

    fn move_self(&mut self) {
        let place = Place { world: self.me.world, level: self.me.level, size: self.me.size };
        let delta = self.me.body.delta;
        let physique = self.physique.expect("only dolphins move themselves while thinking");
        self.me.body.move_by(&place, &physique, delta);
    }
}

impl RiddenFollowerView for MobCtx<'_> {
    fn controlling_riders(&self, ridden: Ridden, inflate: f64) -> Vec<Rider> {
        let area = self.nearby_box([inflate; 3]);
        let carriers = self.store.search(&area).into_iter().filter_map(|id| self.store.get(id));
        let is_player = |id: i32| self.players.iter().any(|player| player.glimpse.id == id);
        match ridden {
            Ridden::Boats => carriers
                .filter(|entity| calcite_data::entity_is(entity.kind, ABSTRACT_BOAT))
                .filter_map(|boat| boat.passengers.first().and_then(|&rider| self.rider(rider)))
                .collect(),
            Ridden::Nautiluses => carriers
                .filter_map(|nautilus| super::super::nautilus::controller(nautilus, is_player))
                .filter_map(|rider| self.rider(rider))
                .collect(),
        }
    }

    fn rider(&self, id: i32) -> Option<Rider> {
        let player = self.players.iter().find(|player| player.glimpse.id == id)?;
        let [x, _, z] = player.known_movement;
        Some(Rider { glimpse: player.glimpse, passenger: player.vehicle.is_some(), moved_recently: (x * x + z * z).sqrt().abs() > MOVED })
    }
}

impl DolphinView for MobCtx<'_> {
    fn air_supply(&self) -> i32 {
        self.data.air()
    }

    fn gives_air(&self, block: [i32; 3]) -> bool {
        let state = self.state_at(block);
        (state.fluid().is_empty() || state.block().name() == BUBBLE_COLUMN) && BlockPathTypes::current().is_pathfindable(state, PathComputationType::Land)
    }

    fn liquid_to_find(&self, block: [i32; 3]) -> bool {
        FluidState::of(self.state_at(block)).is_source_of(DOLPHIN_TRIES_TO_FIND)
    }

    fn blocks_jump(&self, block: [i32; 3]) -> bool {
        self.state_at(block).is_in_tag(BLOCKS_DOLPHIN_JUMP)
    }

    fn is_air(&self, block: [i32; 3]) -> bool {
        self.state_at(block).is_air()
    }

    fn jump_sound(&mut self) {
        self.fixed_sound(dolphin::JUMP_SOUND);
    }

    fn swimming(&self, player: i32) -> bool {
        self.players.iter().any(|glimpse| glimpse.glimpse.id == player && glimpse.swimming)
    }

    fn give_dolphins_grace(&mut self, player: i32) {
        let grace = EffectInstance::new(DOLPHINS_GRACE, GRACE_TICKS, 0, false, true);
        self.effects.push(Effect::Afflict(player, Box::new(grace)));
    }

    fn level_random(&mut self) -> &mut LegacyRandom {
        self.level_random
    }
}

impl DolphinPlayView for MobCtx<'_> {
    fn got_fish(&self) -> bool {
        match self.synched.iter().rev().find(|(slot, _)| *slot == calcite_data::entity_data_ids::DOLPHIN_GOT_FISH) {
            Some((_, calcite_protocol::play::EntityValue::Bool(got))) => *got,
            _ => dolphin::got_fish(self.data),
        }
    }

    fn set_got_fish(&mut self, got_fish: bool) {
        self.synched.push((calcite_data::entity_data_ids::DOLPHIN_GOT_FISH, calcite_protocol::play::EntityValue::Bool(got_fish)));
    }

    fn treasure_pos(&self) -> Option<[i32; 3]> {
        self.dolphin().and_then(|dolphin| dolphin.treasure_pos)
    }

    fn set_treasure_pos(&mut self, treasure: [i32; 3]) {
        if let Some(dolphin) = self.dolphin_mut() {
            dolphin.treasure_pos = Some(treasure);
        }
    }

    fn locate_treasure(&mut self) -> Option<[i32; 3]> {
        let block = self.me.body.block_position();
        self.dolphin().and_then(|dolphin| dolphin.probed(block))
    }

    fn broadcast_event(&mut self, event: u8) {
        self.effects.push(Effect::ToTrackers(play::entity_event(self.id, event)));
    }

    fn water_pathfindable(&self, block: [i32; 3]) -> bool {
        BlockPathTypes::current().is_pathfindable(self.state_at(block), PathComputationType::Water)
    }

    fn allowed_items(&self) -> Vec<i32> {
        let area = self.nearby_box([ITEM_REACH; 3]);
        self.store
            .search(&area)
            .into_iter()
            .filter(|&id| {
                self.store.get(id).is_some_and(|entity| {
                    matches!(&entity.behavior, Behavior::Item(item) if item.pickup_delay == 0) && !entity.removed && entity.in_water()
                })
            })
            .collect()
    }

    fn holds_item(&self) -> bool {
        self.equipment.get(EquipmentSlot::MainHand).is_some() && !self.dolphin().is_some_and(|dolphin| dolphin.drops_held)
    }

    fn drop_held_item(&mut self) -> bool {
        if !self.holds_item() {
            return false;
        }
        let Some(stack) = self.equipment.get(EquipmentSlot::MainHand).cloned() else {
            return false;
        };
        let thrown = self.thrown(stack);
        self.effects.push(Effect::Throw(Box::new(thrown)));
        if let Some(dolphin) = self.dolphin_mut() {
            dolphin.drops_held = true;
        }
        true
    }

    fn play_sound(&mut self) {
        self.fixed_sound(dolphin::PLAY_SOUND);
    }

    fn navigation_target(&self) -> Option<[i32; 3]> {
        self.navigation.path.target_pos()
    }
}

impl MobCtx<'_> {
    fn thrown(&mut self, stack: ItemStack) -> Thrown {
        let [x, y, z] = self.me.body.position;
        let eye_y = y + f64::from(self.me.size.eye_height);
        let [y_rot, x_rot] = self.me.body.rotation.map(|degrees| f64::from(degrees * mth::DEG_TO_RAD));
        let direction = self.random.next_float() * (std::f32::consts::PI * 2.0);
        let spread = THROW_SPREAD * self.random.next_float();
        let (sin_y, cos_y, sin_x, cos_x) = (mth::sin(y_rot), mth::cos(y_rot), mth::sin(x_rot), mth::cos(x_rot));
        let (cos_d, sin_d) = (mth::cos(f64::from(direction)), mth::sin(f64::from(direction)));
        let delta = [
            THROW_POWER * -sin_y * cos_x + cos_d * spread,
            THROW_POWER * sin_x * THROW_LIFT,
            THROW_POWER * cos_y * cos_x + sin_d * spread,
        ];
        Thrown {
            stack,
            position: [x, eye_y - f64::from(HAND_DROP), z],
            delta: delta.map(f64::from),
            pickup_delay: THROW_PICKUP_DELAY,
            thrower: self.uuid,
        }
    }
}

pub fn after_think(entity: &mut Entity, effects: &mut Vec<Effect>) {
    let Some(dolphin) = dolphin_of(entity) else {
        return;
    };
    if std::mem::take(&mut dolphin.drops_held) {
        set_item_slot(entity, EquipmentSlot::MainHand, None, effects);
    }
}

pub fn probe_treasure(entity: &mut Entity, level: &mut Level) {
    let block = entity.body.block_position();
    let Entity { data, behavior, .. } = entity;
    let Behavior::Mob(mob) = behavior else {
        return;
    };
    let MobKind::Aquatic(Aquatic::Dolphin(dolphin)) = &mut mob.kind else {
        return;
    };
    if !dolphin.probe_needed(data, block) {
        return;
    }
    let structures: Vec<usize> = structure_tag(dolphin::TREASURE_STRUCTURES).unwrap_or_default().iter().copied().map(usize::from).collect();
    let found = level.find_nearest_map_structure(&structures, block, dolphin::TREASURE_SEARCH_RADIUS, false).map(|(pos, _)| pos);
    dolphin.treasure_probe = Some((block, found));
}

pub fn tick_end(entity: &mut Entity, level: &Level, place: &HurtPlace, effects: &mut Vec<Effect>) {
    if dolphin_of(entity).is_none() {
        return;
    }
    if no_ai(&entity.data) {
        entity.data.set_air(dolphin::MAX_AIR);
        return;
    }
    let wet = entity.in_water() || entity.in_rain(level);
    let Drying::Drying { hurt: dried } = dolphin::dry(&mut entity.data, wet) else {
        return;
    };
    if dried {
        hurt(entity, &DamageSource::of(DRY_OUT.get()), DRY_OUT_DAMAGE, place, effects);
    }
    if entity.body.on_ground {
        dolphin::flop(&mut entity.body, &mut entity.random);
    }
}

pub fn attack_sound(entity: &mut Entity) -> Option<(Footstep, i32)> {
    dolphin_of(entity)?;
    if entity.data.boolean(SILENT) {
        return None;
    }
    let sound = crate::game::sounds::sound_id(dolphin::ATTACK_SOUND);
    Some((Footstep { sound: sound.into(), volume: 1.0, pitch: 1.0, position: entity.body.position }, NEUTRAL))
}

pub fn dolphin_interact(entity: &mut Entity, player: &Interactor) -> Option<Interacted> {
    dolphin_of(entity)?;
    if player.held.is_empty() || !dolphin::is_fish(player.held.item) {
        return None;
    }
    let mut effects = Vec::new();
    if !entity.data.boolean(SILENT) {
        let sound = crate::game::sounds::sound_id(dolphin::EAT_SOUND);
        effects.push(Effect::Sound(Footstep { sound: sound.into(), volume: 1.0, pitch: 1.0, position: entity.body.position }, NEUTRAL));
    }
    let Entity { data, behavior, .. } = entity;
    let mob = mob_mut(behavior);
    let ageable = mob.kind.ageable_mut().expect("dolphins age");
    if ageable.age < 0 && !Ageable::age_locked(data) {
        let seconds = feeding_seconds(-ageable.age);
        ageable.age_up(data, seconds, true);
    } else {
        dolphin::set_got_fish(data, true);
    }
    Some(Interacted { swing: Some(Swing::Predicted), held: Held::Consumed, effects })
}

pub fn dolphin_pick_up(entity: &mut Entity, item: i32, stack: &ItemStack, effects: &mut Vec<Effect>) -> Option<Option<i32>> {
    dolphin_of(entity)?;
    let mob = mob_mut(&mut entity.behavior);
    if mob.equipment.get(EquipmentSlot::MainHand).is_some() {
        return Some(None);
    }
    effects.push(Effect::ThrownPickup(item));
    set_item_slot(entity, EquipmentSlot::MainHand, Some(stack.clone()), effects);
    mob_mut(&mut entity.behavior).equipment.set_guaranteed_drop(EquipmentSlot::MainHand);
    Some(Some(stack.count))
}
