use calcite_ai::{CombatView, Combatant, MobView, valid_target};
use calcite_data::attribute_ids::MOVEMENT_SPEED;
use calcite_items::EquipmentSlot;
use calcite_nbt::{Compound, Tag};
use calcite_random::RandomSource;

use super::fauna::{Anger, AngerHost, update_anger};
use super::hostility::Alert;
use super::nether::NetherCtx;
use super::view::MobCtx;
use super::voice::{base_pitch, sound_id};
use super::{MobKind, MobState, state};
use crate::game::entities::data::SILENT;
use crate::game::entities::default_stack;
use crate::game::entities::entity::{Behavior, Entity};
use crate::game::entities::tick::Effect;
use crate::game::play::body::Footstep;
use crate::physics::Aabb;

pub const ZOMBIFIED_PIGLIN: &str = "minecraft:zombified_piglin";
pub const CLASS_NAME: &str = "ZombifiedPiglin";
pub const AMBIENT: &str = "minecraft:entity.zombified_piglin.ambient";
const ANGRY: &str = "minecraft:entity.zombified_piglin.angry";
pub const HURT: &str = "minecraft:entity.zombified_piglin.hurt";
pub const DEATH: &str = "minecraft:entity.zombified_piglin.death";
const ATTACKING: &str = "minecraft:attacking";
const ATTACKING_BONUS: f64 = 0.05;
const ADD_VALUE: u8 = 0;
const FIRST_ANGER_SOUND_DELAY: (i32, i32) = (0, 20);
const ALERT_INTERVAL: (i32, i32) = (80, 120);
const ALERT_RANGE_Y: f64 = 10.0;
const ANGER_VOLUME_SCALE: f32 = 2.0;
const ANGER_PITCH_SCALE: f32 = 1.8;
const PITCH_SPREAD: f32 = 0.2;
const HOSTILE: i32 = super::monster::HOSTILE;
const SPEAR_ONE_IN: i32 = 20;
const GOLDEN_SPEAR: &str = "minecraft:golden_spear";
const GOLDEN_SWORD: &str = "minecraft:golden_sword";
const PEACEFUL: u8 = 0;

#[derive(Default)]
pub struct ZombifiedPiglin {
    pub anger: Anger,
    pub alarm: Alarm,
}

#[derive(Default)]
pub struct Alarm {
    pub first_anger_sound_in: i32,
    pub ticks_until_next_alert: i32,
}

impl ZombifiedPiglin {
    pub fn save(&self, put: &mut impl FnMut(&str, Tag)) {
        self.anger.save_kept(put);
    }

    pub fn load(&mut self, tag: &Compound) {
        self.anger.load_kept(tag);
    }

    pub fn ambient_voice(&self, game_time: i64) -> u32 {
        sound_id(if super::fauna::is_angry(self.anger.end, game_time) { ANGRY } else { AMBIENT })
    }

    pub fn angry_at_player(&self, player: u128, game_time: i64, universal_anger: bool) -> bool {
        let angry = super::fauna::is_angry(self.anger.end, game_time);
        universal_anger && angry && self.anger.target.is_none() || self.anger.target == Some(player)
    }
}

pub fn populate_equipment(mob: &mut MobState, random: &mut impl RandomSource) {
    let weapon = if random.next_int_bounded(SPEAR_ONE_IN) == 0 { GOLDEN_SPEAR } else { GOLDEN_SWORD };
    mob.equipment.set(EquipmentSlot::MainHand, default_stack(weapon));
}

fn sample(random: &mut impl RandomSource, (min, max): (i32, i32)) -> i32 {
    random.next_int_between_inclusive(min, max)
}

pub fn alarm(ctx: &mut MobCtx<'_>, target: Option<i32>) {
    if target.is_none() || valid_target(ctx, ctx.target).is_some() {
        return;
    }
    let Some(NetherCtx::ZombifiedPiglin(alarm)) = ctx.nether.as_mut() else {
        return;
    };
    alarm.first_anger_sound_in = sample(ctx.random, FIRST_ANGER_SOUND_DELAY);
    alarm.ticks_until_next_alert = sample(ctx.random, ALERT_INTERVAL);
}

pub fn aim(entity: &mut Entity, target: i32) {
    let Entity { random, behavior, .. } = entity;
    let Behavior::Mob(mob) = behavior else {
        return;
    };
    if let MobKind::Zombie(zombie) = &mut mob.kind
        && let Some(piglin) = zombie.piglin.as_deref_mut()
    {
        piglin.alarm.first_anger_sound_in = sample(random, FIRST_ANGER_SOUND_DELAY);
        piglin.alarm.ticks_until_next_alert = sample(random, ALERT_INTERVAL);
    }
    mob.target = Some(target);
}

pub fn custom_server_ai_step(ctx: &mut MobCtx<'_>) {
    if !matches!(ctx.nether, Some(NetherCtx::ZombifiedPiglin(_))) {
        return;
    }
    let angry = ctx.angry();
    let attributes = &mut ctx.me.living.attributes;
    if angry {
        if !ctx.baby && attributes.modifier(MOVEMENT_SPEED, ATTACKING).is_none() {
            attributes.add_or_update_transient_modifier(MOVEMENT_SPEED, ATTACKING, ATTACKING_BONUS, ADD_VALUE);
        }
        maybe_play_first_anger_sound(ctx);
    } else if attributes.modifier(MOVEMENT_SPEED, ATTACKING).is_some() {
        attributes.remove_modifier(MOVEMENT_SPEED, ATTACKING);
    }
    update_anger(&mut CtxAnger(ctx), true);
    if valid_target(ctx, ctx.target).is_some() {
        maybe_alert_others(ctx);
    }
}

fn alarm_of<'a>(ctx: &'a mut MobCtx<'_>) -> &'a mut Alarm {
    match ctx.nether.as_mut() {
        Some(NetherCtx::ZombifiedPiglin(alarm)) => alarm,
        _ => unreachable!("only zombified piglins keep an alarm"),
    }
}

fn maybe_play_first_anger_sound(ctx: &mut MobCtx<'_>) {
    let alarm = alarm_of(ctx);
    if alarm.first_anger_sound_in <= 0 {
        return;
    }
    alarm.first_anger_sound_in -= 1;
    if alarm.first_anger_sound_in == 0 {
        play_anger_sound(ctx);
    }
}

fn play_anger_sound(ctx: &mut MobCtx<'_>) {
    let pitch = ((ctx.random.next_float() - ctx.random.next_float()) * PITCH_SPREAD + base_pitch(ctx.baby)) * ANGER_PITCH_SCALE;
    if ctx.data.boolean(SILENT) {
        return;
    }
    let sound = Footstep { sound: sound_id(ANGRY).into(), volume: ANGER_VOLUME_SCALE, pitch, position: ctx.me.body.position };
    ctx.effects.push(Effect::Sound(sound, HOSTILE));
}

fn maybe_alert_others(ctx: &mut MobCtx<'_>) {
    let alarm = alarm_of(ctx);
    if alarm.ticks_until_next_alert > 0 {
        alarm.ticks_until_next_alert -= 1;
        return;
    }
    let target = valid_target(ctx, ctx.target).and_then(|id| ctx.glimpse(id));
    if target.is_some_and(|target| ctx.has_line_of_sight(&target)) {
        alert_others(ctx);
    }
    let next = sample(ctx.random, ALERT_INTERVAL);
    alarm_of(ctx).ticks_until_next_alert = next;
}

fn alert_others(ctx: &mut MobCtx<'_>) {
    let Some(target) = valid_target(ctx, ctx.target) else {
        return;
    };
    let within = ctx.follow_range();
    let [x, y, z] = ctx.me.body.position;
    let area = Aabb::new([x - within, y - ALERT_RANGE_Y, z - within], [x + 1.0 + within, y + 1.0 + ALERT_RANGE_Y, z + 1.0 + within]);
    let mobs = ctx
        .store
        .search(&area)
        .into_iter()
        .filter(|&id| id != ctx.id)
        .filter_map(|id| ctx.store.get(id))
        .filter(|other| other.kind == ctx.kind)
        .filter(|other| state(other).is_some())
        .map(|other| other.id)
        .collect();
    ctx.effects.push(Effect::Alert(Box::new(Alert { mobs, target, alert_others: true })));
}

struct CtxAnger<'a, 'b>(&'a mut MobCtx<'b>);

impl CtxAnger<'_, '_> {
    fn anger(&self) -> Option<&Anger> {
        self.0.anger.as_ref().map(|anger| &*anger.anger)
    }
}

impl AngerHost for CtxAnger<'_, '_> {
    fn slain_held_target(&self) -> bool {
        let Some(previous) = self.0.target.and_then(|id| self.0.store.get(id)) else {
            return false;
        };
        let mob = state(previous).is_some_and(|mob| mob.kind.is_mob());
        mob && super::hurt::dead_or_dying(previous) && self.held_anger() == Some(previous.uuid)
    }

    fn valid_target(&self) -> Option<(Combatant, Option<u128>)> {
        let target = valid_target(self.0, self.0.target)?;
        let combatant = self.0.combatant(target)?;
        Some((combatant, self.0.uuid_of(target)))
    }

    fn held_anger(&self) -> Option<u128> {
        self.anger().and_then(|anger| anger.target)
    }

    fn hold_anger(&mut self, uuid: Option<u128>) {
        if let Some(anger) = self.0.anger.as_mut() {
            anger.anger.target = uuid;
        }
    }

    fn restart_anger_timer(&mut self) {
        self.0.start_anger_timer();
    }

    fn still_angry(&self) -> bool {
        self.0.angry()
    }

    fn calm_down(&mut self) {
        self.0.stop_being_angry();
    }

    fn attackable_player(&self, target: &Combatant) -> bool {
        self.0.valid_player_target(target)
    }

    fn held_player_calm(&self, uuid: u128) -> bool {
        let Some(keeper) = self.0.keepers.iter().find(|keeper| keeper.uuid == uuid) else {
            return false;
        };
        let peaceful = self.0.me.world.difficulty == PEACEFUL;
        self.0.players.iter().find(|player| player.glimpse.id == keeper.id).is_some_and(|player| player.creative || player.spectator || peaceful)
    }
}

pub fn piglin_of(entity: &Entity) -> Option<&ZombifiedPiglin> {
    match &state(entity)?.kind {
        MobKind::Zombie(zombie) => zombie.piglin.as_deref(),
        _ => None,
    }
}

