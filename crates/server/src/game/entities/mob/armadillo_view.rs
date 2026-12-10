use calcite_math::JavaFloat;
use calcite_ai::brain::keys::DANGER_DETECTED_RECENTLY;
use calcite_ai::brain::mobs::armadillo::{ArmadilloSound, ArmadilloState, ArmadilloView, DANGER_TIME_TO_LIVE, update_activity};
use calcite_ai::brain::Living;
use calcite_data::GameEvent;
use calcite_data::damage_tags::PANIC_ENVIRONMENTAL_CAUSES;
use calcite_protocol::play;

use super::armadillo::{Shell, state_value};
use super::hurt::in_entity_tag;
use super::view::MobCtx;
use super::voice::{Voicing, base_pitch, sound_effect, sound_id};
use super::{MobKind, mob_mut};
use crate::game::entities::data::SILENT;
use crate::game::entities::entity::{Behavior, Entity};
use crate::game::entities::tick::Effect;
use crate::game::entities::game_event;
use crate::game::play::DamageSource;
use crate::game::play::body::Footstep;
use crate::game::sounds::NEUTRAL;
use crate::physics::Aabb;
use crate::world::game_events::{Context, Source};
use calcite_data::entity_data_ids::ARMADILLO_ARMADILLO_STATE;

const UNDEAD: &str = "minecraft:undead";
const SCARE_HORIZONTAL: f64 = 7.0;
const SCARE_VERTICAL: f64 = 2.0;
const PEEK_EVENT: u8 = 64;
const ENTITY_ACTION: &str = "minecraft:entity_action";
const ROLL: &str = "minecraft:entity.armadillo.roll";
const UNROLL_FINISH: &str = "minecraft:entity.armadillo.unroll_finish";
const LAND: &str = "minecraft:entity.armadillo.land";
const UNROLL_START: &str = "minecraft:entity.armadillo.unroll_start";
const VOLUME: f32 = 1.0;
const PITCH: f32 = 1.0;

impl MobCtx<'_> {
    fn shell(&self) -> &Shell {
        self.shell.as_deref().expect("only armadillos think as armadillos")
    }

    pub(super) fn own_event(&mut self, event: &str) {
        let source = Source {
            uuid: self.uuid,
            spectator: false,
            stepping_carefully: false,
            dampens_vibrations: false,
            projectile_owner: None,
            player: None,
            last_damager: None,
            stale: false,
        };
        self.effects.push(Effect::GameEvent(GameEvent::named(event), self.me.body.position, Context::of(Some(source), None)));
    }

    fn voiced(&mut self, sound: &str) {
        let voicing = Voicing { volume: VOLUME, baby: self.baby, pitch: base_pitch(self.baby), source: NEUTRAL, pitch_scale: 1.0 };
        let position = self.me.body.position;
        if let Some(effect) = sound_effect(self.data, self.random, position, sound_id(sound), &voicing) {
            self.effects.push(effect);
        }
    }

    pub fn armadillo_scared_by(&self, living: &Living) -> bool {
        let area = self.nearby_box([SCARE_HORIZONTAL, SCARE_VERTICAL, SCARE_HORIZONTAL]);
        let glimpse = living.glimpse;
        if !area.intersects(&Aabb::of_body(glimpse.position, glimpse.size[0], glimpse.size[1])) {
            return false;
        }
        if in_entity_tag(living.kind as usize, UNDEAD) || self.hurt_by_mob == Some(living.id()) {
            return true;
        }
        match self.players.iter().find(|player| player.glimpse.id == living.id()) {
            Some(player) => !player.spectator && (player.sprinting || player.vehicle.is_some()),
            None => false,
        }
    }
}

impl ArmadilloView for MobCtx<'_> {
    fn armadillo_state(&self) -> ArmadilloState {
        self.shell().state
    }

    fn in_state_ticks(&self) -> i64 {
        self.shell().in_state_ticks
    }

    fn switch_to_state(&mut self, state: ArmadilloState) {
        let shell = self.shell.as_deref_mut().expect("only armadillos think as armadillos");
        if shell.state == state {
            return;
        }
        shell.state = state;
        shell.in_state_ticks = 0;
        self.synched.push((ARMADILLO_ARMADILLO_STATE, state_value(state)));
    }

    fn roll_up(&mut self) {
        if self.shell().scared() {
            return;
        }
        self.stop_in_place();
        if let Some(animal) = self.animal.as_deref_mut() {
            animal.in_love = 0;
        }
        self.own_event(ENTITY_ACTION);
        self.voiced(ROLL);
        self.switch_to_state(ArmadilloState::Rolling);
    }

    fn roll_out(&mut self) {
        if !self.shell().scared() {
            return;
        }
        self.own_event(ENTITY_ACTION);
        self.voiced(UNROLL_FINISH);
        self.switch_to_state(ArmadilloState::Idle);
    }

    fn can_stay_rolled_up(&self) -> bool {
        !self.panicking_now() && !self.me.in_liquid && self.leash.is_none() && !self.passenger && !self.carrying
    }

    fn play_armadillo_sound(&mut self, sound: ArmadilloSound) {
        if self.data.boolean(SILENT) {
            return;
        }
        let name = match sound {
            ArmadilloSound::Land => LAND,
            ArmadilloSound::UnrollStart => UNROLL_START,
        };
        let step = Footstep { sound: sound_id(name).into(), volume: VOLUME, pitch: PITCH, position: self.me.body.position };
        self.effects.push(Effect::Sound(step, NEUTRAL));
    }

    fn broadcast_peek(&mut self) {
        self.effects.push(Effect::ToTrackers(play::entity_event(self.id, PEEK_EVENT)));
    }
}

impl MobCtx<'_> {
    fn panicking_now(&self) -> bool {
        self.mind.as_deref().is_some_and(|mind| mind.memories.has(calcite_ai::brain::MemoryKind::IsPanicking))
    }
}

pub fn after_brain(ctx: &mut MobCtx<'_>) {
    update_activity(ctx);
    let alive = ctx.me.living.death_time == 0 && super::living::health(ctx.data) > 0.0;
    let shell = ctx.shell.as_deref_mut().expect("only armadillos think as armadillos");
    if !alive {
        return;
    }
    shell.scute_time -= 1;
    shell.shed_due = shell.scute_time <= 0 && !ctx.baby && ctx.mob_drops;
}

pub(super) fn shell_mut(entity: &mut Entity) -> Option<&mut Shell> {
    match &mut mob_mut(&mut entity.behavior).kind {
        MobKind::Armadillo(armadillo) => Some(&mut armadillo.shell),
        _ => None,
    }
}

pub fn hurt_amount(entity: &Entity, amount: f32) -> f32 {
    match super::state(entity).map(|mob| &mob.kind) {
        Some(MobKind::Armadillo(armadillo)) => super::armadillo::hurt_amount(&armadillo.shell, amount),
        _ => amount,
    }
}

fn entity_voiced(entity: &mut Entity, sound: &str, effects: &mut Vec<Effect>) {
    let baby = mob_mut(&mut entity.behavior).baby();
    let voicing = Voicing { volume: VOLUME, baby, pitch: base_pitch(baby), source: NEUTRAL, pitch_scale: 1.0 };
    let position = entity.body.position;
    if let Some(effect) = sound_effect(&entity.data, &mut entity.random, position, sound_id(sound), &voicing) {
        effects.push(effect);
    }
}

fn can_stay_rolled_up(entity: &Entity) -> bool {
    let panicking = super::state(entity)
        .and_then(|mob| mob.thinker.as_deref())
        .is_some_and(|thinker| thinker.mind.memories.has(calcite_ai::brain::MemoryKind::IsPanicking));
    let in_liquid = entity.in_water() || entity.in_lava();
    !panicking && !in_liquid && entity.leash.is_none() && entity.vehicle.is_none() && entity.passengers.is_empty()
}

fn switch_entity_state(entity: &mut Entity, state: ArmadilloState) {
    let Entity { data, behavior, .. } = entity;
    if let MobKind::Armadillo(armadillo) = &mut mob_mut(behavior).kind {
        armadillo.shell.switch_to_state(data, state);
    }
}

fn roll_up_entity(entity: &mut Entity, effects: &mut Vec<Effect>) {
    if shell_mut(entity).is_none_or(|shell| shell.scared()) {
        return;
    }
    super::navigation::stop_entity_in_place(entity);
    if let Some(animal) = mob_mut(&mut entity.behavior).kind.animal_mut() {
        animal.in_love = 0;
    }
    effects.push(game_event(entity, ENTITY_ACTION));
    entity_voiced(entity, ROLL, effects);
    switch_entity_state(entity, ArmadilloState::Rolling);
}

fn roll_out_entity(entity: &mut Entity, effects: &mut Vec<Effect>) {
    if shell_mut(entity).is_none_or(|shell| !shell.scared()) {
        return;
    }
    effects.push(game_event(entity, ENTITY_ACTION));
    entity_voiced(entity, UNROLL_FINISH, effects);
    switch_entity_state(entity, ArmadilloState::Idle);
}

pub fn after_hurt(entity: &mut Entity, source: &DamageSource, effects: &mut Vec<Effect>) {
    if shell_mut(entity).is_none() || super::no_ai(&entity.data) || super::dead_or_dying(entity) {
        return;
    }
    let by_living = source.causing.as_ref().is_some_and(|causing| causing.mob || causing.player);
    if by_living {
        if let Some(thinker) = mob_mut(&mut entity.behavior).thinker.as_deref_mut() {
            thinker.mind.memories.set_with_expiry(DANGER_DETECTED_RECENTLY, true, DANGER_TIME_TO_LIVE);
        }
        if can_stay_rolled_up(entity) {
            roll_up_entity(entity, effects);
        }
    } else if source.is(PANIC_ENVIRONMENTAL_CAUSES) {
        roll_out_entity(entity, effects);
    }
}

pub fn tick(entity: &mut Entity) {
    let Entity { body, behavior, .. } = entity;
    let Behavior::Mob(mob) = behavior else {
        return;
    };
    let MobKind::Armadillo(armadillo) = &mut mob.kind else {
        return;
    };
    if armadillo.shell.scared() {
        body.head = clamped_head(body.head, mob.living.y_body_rot, armadillo.shell.max_head_y_rot() as f32);
    }
    armadillo.shell.in_state_ticks += 1;
}

pub(super) fn clamped_head(head: f32, body: f32, limit: f32) -> f32 {
    let delta = calcite_java::mth::wrap_degrees(body - head);
    let target = calcite_java::mth::wrap_degrees(body - head).java_clamp(-limit, limit);
    head + delta - target
}
