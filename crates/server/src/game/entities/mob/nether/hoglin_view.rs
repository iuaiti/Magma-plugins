use calcite_ai::brain::mobs::hoglin::{
    Grunt, HoglinView, Kin, NetherView, on_hit_target, sound_for_activity, update_activity, was_hurt_by, zoglin_hurt_by, zoglin_update_activity,
};
use calcite_ai::brain::{MemoryKind, MemoryValue};
use calcite_protocol::play;
use calcite_random::RandomSource;

use super::super::brain_mob::Remembered;
use super::super::conversion::Conversion;
use super::super::view::MobCtx;
use super::super::voice::{base_pitch, sound_id};
use super::super::living::no_ai;
use super::super::state;
use super::super::thinker::Thinker;
use super::{Nether, NetherCtx};
use crate::game::entities::data::SynchedData;
use super::hoglin::{self, ATTACK_ANIMATION, ATTACK_EVENT, CONVERSION_TIME, ZOGLIN};
use crate::game::entities::data::SILENT;
use crate::game::entities::tick::Effect;
use crate::game::play::body::Footstep;

const HOSTILE: i32 = super::super::monster::HOSTILE;
const PITCH_SPREAD: f32 = 0.2;
const VOLUME: f32 = 1.0;
const HOGLIN_REPELLENTS: &str = "minecraft:hoglin_repellents";
const PIGLIN_REPELLENTS: &str = "minecraft:piglin_repellents";
const SOUL_CAMPFIRE: &str = "minecraft:soul_campfire";
const LIT: &str = "lit";
const CONVERTED: &str = "minecraft:entity.hoglin.converted_to_zombified";

fn boar(ctx: &MobCtx<'_>) -> Option<bool> {
    match ctx.nether.as_ref() {
        Some(NetherCtx::Boar { overworld, .. }) => Some(overworld.is_some()),
        _ => None,
    }
}

pub fn make_sound(ctx: &mut MobCtx<'_>, sound: &str) {
    let pitch = (ctx.random.next_float() - ctx.random.next_float()) * PITCH_SPREAD + base_pitch(ctx.baby);
    if ctx.data.boolean(SILENT) {
        return;
    }
    let step = Footstep { sound: sound_id(sound).into(), volume: VOLUME, pitch, position: ctx.me.body.position };
    ctx.effects.push(Effect::Sound(step, HOSTILE));
}

fn grunt_sound(zoglin: bool, sound: Grunt) -> &'static str {
    match (zoglin, sound) {
        (false, Grunt::Ambient) => "minecraft:entity.hoglin.ambient",
        (false, Grunt::Angry) => "minecraft:entity.hoglin.angry",
        (false, Grunt::Retreat) => "minecraft:entity.hoglin.retreat",
        (true, Grunt::Ambient) => "minecraft:entity.zoglin.ambient",
        (true, Grunt::Angry | Grunt::Retreat) => "minecraft:entity.zoglin.angry",
    }
}

pub fn ambient_voice(nether: &Nether, thinker: Option<&Thinker>, data: &SynchedData, zombifies: bool) -> Option<Option<u32>> {
    let mind = thinker.map(|thinker| &thinker.mind);
    let sound = match nether {
        Nether::Hoglin(_) => {
            let converting = !hoglin::immune_to_zombification(data) && !no_ai(data) && zombifies;
            let activity = mind.and_then(|mind| mind.active_non_core_activity());
            let near_repellent = mind.is_some_and(|mind| mind.memories.has(MemoryKind::NearestRepellent));
            sound_for_activity(activity, converting, near_repellent).map(|sound| grunt_sound(false, sound))
        }
        Nether::Zoglin(_) => {
            let angry = mind.is_some_and(|mind| mind.memories.has(MemoryKind::AttackTarget));
            Some(grunt_sound(true, if angry { Grunt::Angry } else { Grunt::Ambient }))
        }
        Nether::Piglin(piglin) if idle(mind) => piglin.ambient.map(super::piglin::sound_name),
        Nether::Brute(_) if idle(mind) => Some(super::brute::AMBIENT),
        Nether::Piglin(_) | Nether::Brute(_) => None,
        _ => return None,
    };
    Some(sound.map(sound_id))
}

fn idle(mind: Option<&calcite_ai::brain::Mind>) -> bool {
    mind.is_some_and(|mind| mind.is_active(calcite_ai::brain::Activity::Idle))
}

pub fn kin_of_type(kind: u32) -> Kin {
    match calcite_data::entity_types()[kind as usize].name {
        "minecraft:piglin" => Kin::Piglin,
        "minecraft:piglin_brute" => Kin::PiglinBrute,
        "minecraft:hoglin" => Kin::Hoglin,
        "minecraft:zoglin" => Kin::Zoglin,
        "minecraft:zombified_piglin" => Kin::ZombifiedPiglin,
        "minecraft:creeper" => Kin::Creeper,
        "minecraft:wither_skeleton" | "minecraft:wither" => Kin::Nemesis,
        _ => Kin::Other,
    }
}

impl NetherView for MobCtx<'_> {
    fn kin(&self, kind: u32) -> Kin {
        kin_of_type(kind)
    }

    fn repels(&self, block: [i32; 3]) -> bool {
        let state = self.me.world.block_state(self.me.level, block);
        if !matches!(self.nether, Some(NetherCtx::Piglin(_))) {
            return state.is_in_tag(HOGLIN_REPELLENTS);
        }
        state.is_in_tag(PIGLIN_REPELLENTS) && (state.block().name() != SOUL_CAMPFIRE || crate::world::interaction::value(state, LIT) == Some("true"))
    }

    fn memory_of(&self, other: i32, kind: MemoryKind) -> Option<MemoryValue> {
        let thinker = self.store.get(other).and_then(state)?.thinker.as_deref()?;
        thinker.mind.memories.values().find(|(found, _, _)| *found == kind).map(|(_, value, _)| value.clone())
    }

    fn remember_expiring(&mut self, other: i32, kind: MemoryKind, value: MemoryValue, time_to_live: i64) {
        self.effects.push(Effect::Remember(Box::new(Remembered { other, kind, value: Some(value), time_to_live: Some(time_to_live) })));
    }
}

impl HoglinView for MobCtx<'_> {
    fn converting(&self) -> bool {
        boar(self) == Some(true) && hoglin::converting(self.data, &self.me.world.levels[self.me.level], self.me.body.position)
    }

    fn grunt(&mut self, sound: Grunt) {
        let zoglin = boar(self) == Some(false);
        make_sound(self, grunt_sound(zoglin, sound));
    }
}

pub fn hurt_by(ctx: &mut MobCtx<'_>, attacker: i32) {
    match boar(ctx) {
        Some(true) => was_hurt_by(ctx, attacker),
        Some(false) => zoglin_hurt_by(ctx, attacker),
        None => {}
    }
}

pub fn after_hoglin_brain(ctx: &mut MobCtx<'_>) {
    update_activity(ctx);
    let converting = ctx.converting();
    let Some(NetherCtx::Boar { overworld: Some(time), .. }) = ctx.nether.as_mut() else {
        return;
    };
    if !converting {
        **time = 0;
        return;
    }
    **time += 1;
    if **time > CONVERSION_TIME {
        make_sound(ctx, CONVERTED);
        ctx.effects.push(Effect::Convert(Box::new(Conversion { kind: ZOGLIN, keep: true, after: Vec::new(), grown_from: None, finalized: false })));
    }
}

pub fn after_zoglin_brain(ctx: &mut MobCtx<'_>) {
    zoglin_update_activity(ctx);
}

pub fn hurt_target(ctx: &mut MobCtx<'_>, target: i32) -> bool {
    let Some(NetherCtx::Boar { tusks, overworld }) = ctx.nether.as_mut() else {
        return false;
    };
    tusks.attack_animation = ATTACK_ANIMATION;
    let hoglin = overworld.is_some();
    ctx.effects.push(Effect::ToTrackers(play::entity_event(ctx.id, ATTACK_EVENT)));
    make_sound(ctx, if hoglin { "minecraft:entity.hoglin.attack" } else { "minecraft:entity.zoglin.attack" });
    if hoglin {
        on_hit_target(ctx, target);
    }
    let attack_damage = ctx.me.living.attributes.value(calcite_data::attribute_ids::ATTACK_DAMAGE) as f32;
    let whole = attack_damage as i32;
    let damage = if !ctx.baby && whole > 0 { attack_damage / 2.0 + ctx.level_random.next_int_bounded(whole) as f32 } else { attack_damage };
    let mut attack = ctx.melee_attack(target);
    attack.damage = damage;
    attack.throw = !ctx.baby;
    attack.own_strike = true;
    ctx.strike(Effect::Attack(Box::new(attack)));
    true
}
