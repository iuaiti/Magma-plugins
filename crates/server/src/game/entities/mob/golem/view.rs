use calcite_ai::brain::keys::{GOLEM_DETECTED_RECENTLY, LAST_SLEPT};
use calcite_ai::brain::village_sensors::GolemSummonerView;
use calcite_ai::{Combatant, Controlled, GolemView, MobView};
use calcite_data::attribute_ids::ATTACK_DAMAGE;
use calcite_items::{EquipmentSlot, ItemStack};
use calcite_protocol::play;
use calcite_random::RandomSource;

use super::super::hostility::mob_combatant;
use super::super::hurt::in_entity_tag;
use super::super::interact::stack_of;
use super::super::view::MobCtx;
use super::super::voice::sound_id;
use super::super::{MobKind, state};
use super::shulker_view::ShulkerCtx;
use super::iron::{ATTACK_ANIMATION_TICKS, ATTACK_EVENT, GolemTicks, OFFER_EVENT, OFFER_TICKS, WITHDRAW_EVENT};
use crate::game::entities::data::SILENT;
use crate::game::entities::entity::Entity;
use crate::game::entities::projectile::throw_of;
use crate::game::entities::tick::Effect;
use crate::game::play::body::Footstep;
use crate::physics::Aabb;

const GIFT_CANDIDATES: &str = "minecraft:candidate_for_iron_golem_gift";
const GIFT_TAKERS: &str = "minecraft:accepts_iron_golem_gift";
const VILLAGER: &str = "minecraft:villager";
const CREEPER: &str = "minecraft:creeper";
const ATTACK_SOUND: &str = "minecraft:entity.iron_golem.attack";
const SHOOT_SOUND: &str = "minecraft:entity.snow_golem.shoot";
const SNOWBALL: &str = "minecraft:snowball";
const SLEPT_RECENTLY: i64 = 24000;
const TARGET_EYE_DROP: f32 = 1.1;
const LIFT_PER_DISTANCE: f32 = 0.2;
const THROW_DROP: f32 = 0.1;
const SNOWBALL_POWER: f32 = 1.6;
const SNOWBALL_UNCERTAINTY: f32 = 12.0;
const SHOOT_PITCH: f32 = 0.4;
const SHOOT_PITCH_SPREAD: f32 = 0.4;
const SHOOT_PITCH_BASE: f32 = 0.8;

pub enum GolemCtx<'a> {
    Iron(&'a mut GolemTicks),
    Snow,
    Copper(&'a mut super::CopperGolem),
    Shulker(ShulkerCtx),
}

pub struct Lob {
    pub entity: usize,
    pub stack: Option<ItemStack>,
    pub position: [f64; 3],
    pub direction: [f64; 3],
    pub power: f32,
    pub uncertainty: f32,
}

pub fn wants_golem(entity: &Entity, game_time: i64) -> bool {
    let Some(thinker) = state(entity).and_then(|mob| mob.thinker.as_deref()) else {
        return false;
    };
    let memories = &thinker.mind.memories;
    let slept = memories.get(LAST_SLEPT).is_some_and(|slept| game_time - slept < SLEPT_RECENTLY);
    slept && memories.get(GOLEM_DETECTED_RECENTLY).is_none()
}

impl MobCtx<'_> {
    fn iron_ticks(&mut self) -> Option<&mut GolemTicks> {
        match self.golem.as_mut()? {
            GolemCtx::Iron(ticks) => Some(ticks),
            GolemCtx::Snow | GolemCtx::Copper(_) | GolemCtx::Shulker(_) => None,
        }
    }

    pub fn is_iron_golem(&self) -> bool {
        matches!(self.golem, Some(GolemCtx::Iron(_)))
    }

    fn entities_in(&self, area: [[f64; 3]; 2], keep: impl Fn(&Entity) -> bool) -> Vec<Combatant> {
        let area = Aabb::new(area[0], area[1]);
        self.store
            .search(&area)
            .into_iter()
            .filter(|&id| id != self.id)
            .filter_map(|id| self.store.get(id))
            .filter(|entity| keep(entity))
            .filter_map(|entity| mob_combatant(entity, Some(self.kind)))
            .collect()
    }

    pub fn villagers_wanting_golem(&self, inflate: f64) -> Vec<[f64; 3]> {
        let game_time = self.me.world.levels[self.me.level].game_time();
        let area = self.nearby_box([inflate; 3]);
        self.store
            .search(&area)
            .into_iter()
            .filter_map(|id| self.store.get(id))
            .filter(|entity| entity.definition().name == VILLAGER && wants_golem(entity, game_time))
            .map(|entity| entity.body.position)
            .collect()
    }

    pub fn golem_spares(&self, target: &Combatant) -> bool {
        if !self.is_iron_golem() {
            return false;
        }
        if target.player {
            return super::iron::player_created(self.data);
        }
        self.store.get(target.glimpse.id).is_some_and(|entity| entity.definition().name == CREEPER)
    }

    pub fn golem_hurt_target(&mut self, target: i32) {
        if let Some(ticks) = self.iron_ticks() {
            ticks.attack_animation = ATTACK_ANIMATION_TICKS;
        }
        self.effects.push(Effect::ToTrackers(play::entity_event(self.id, ATTACK_EVENT)));
        let attack_damage = self.me.living.attributes.value(ATTACK_DAMAGE) as f32;
        let whole = attack_damage as i32;
        let damage = if whole > 0 { attack_damage / 2.0 + self.random.next_int_bounded(whole) as f32 } else { attack_damage };
        let mut attack = self.melee_attack(target);
        attack.damage = damage;
        attack.lift = true;
        attack.own_strike = true;
        self.strike(Effect::Attack(Box::new(attack)));
        self.mob_sound(ATTACK_SOUND, 1.0);
    }

    pub(super) fn mob_sound(&mut self, sound: &str, pitch: f32) {
        if self.data.boolean(SILENT) {
            return;
        }
        let step = Footstep { sound: sound_id(sound).into(), volume: 1.0, pitch, position: self.me.body.position };
        self.effects.push(Effect::Sound(step, NEUTRAL));
    }
}

const NEUTRAL: i32 = 6;

pub fn perform_ranged_attack(ctx: &mut MobCtx<'_>, target: i32) {
    let Some(glimpse) = ctx.glimpse(target) else {
        return;
    };
    let [x, _, z] = ctx.me.body.position;
    let xd = glimpse.position[0] - x;
    let yd = glimpse.eye_y - f64::from(TARGET_EYE_DROP);
    let zd = glimpse.position[2] - z;
    let yo = (xd * xd + zd * zd).sqrt() * f64::from(LIFT_PER_DISTANCE);
    let stack = stack_of(SNOWBALL);
    let entity = throw_of(stack.item).expect("snowballs are thrown").entity;
    let position = [x, ctx.me.eye_y() - f64::from(THROW_DROP), z];
    let direction = [xd, yd + yo - position[1], zd];
    ctx.effects.push(Effect::Lob(Box::new(Lob { entity, stack: Some(stack), position, direction, power: SNOWBALL_POWER, uncertainty: SNOWBALL_UNCERTAINTY })));
    let pitch = SHOOT_PITCH / (ctx.random.next_float() * SHOOT_PITCH_SPREAD + SHOOT_PITCH_BASE);
    ctx.mob_sound(SHOOT_SOUND, pitch);
}

impl GolemSummonerView for MobCtx<'_> {
    fn spawn_golem_if_needed(&mut self, villagers_needed: i32) {
        self.strike(Effect::SpawnGolem(villagers_needed));
    }
}

impl GolemView for MobCtx<'_> {
    fn gift_candidates(&self, area: [[f64; 3]; 2]) -> Vec<Combatant> {
        self.entities_in(area, |entity| in_entity_tag(entity.kind, GIFT_CANDIDATES))
    }

    fn offer_flower(&mut self, offer: bool) {
        let (ticks, event) = if offer { (OFFER_TICKS, OFFER_EVENT) } else { (0, WITHDRAW_EVENT) };
        if let Some(golem) = self.iron_ticks() {
            golem.offer_flower = ticks;
        }
        self.effects.push(Effect::ToTrackers(play::entity_event(self.id, event)));
    }

    fn accepts_gift(&self, id: i32) -> bool {
        self.store.get(id).is_some_and(|entity| {
            in_entity_tag(entity.kind, GIFT_TAKERS) && state(entity).is_some_and(|mob| mob.kind.is_mob() && mob.equipment.get(EquipmentSlot::Saddle).is_none())
        })
    }

    fn give_flower(&mut self, id: i32) {
        self.effects.push(Effect::GiveFlower(id));
    }

    fn villagers_in(&self, area: [[f64; 3]; 2]) -> Vec<Combatant> {
        self.entities_in(area, |entity| matches!(state(entity).map(|mob| &mob.kind), Some(MobKind::Villager(_))))
    }

    fn reputation(&self, villager: i32, player: i32) -> i32 {
        let Some(uuid) = self.players.iter().find(|seen| seen.glimpse.id == player).map(|seen| seen.uuid) else {
            return 0;
        };
        match self.store.get(villager).and_then(state).map(|mob| &mob.kind) {
            Some(MobKind::Villager(villager)) => villager.gossips.reputation(uuid, |_| true),
            _ => 0,
        }
    }
}
