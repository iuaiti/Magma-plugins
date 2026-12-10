use calcite_math::JavaFloat;
use calcite_ai::{CombatTargeting, CombatView, Combatant, MobView, WitherView, can_attack};
use calcite_data::entity_data_ids::{LIVING_ENTITY_DATA_HEALTH_ID, WITHER_BOSS_DATA_ID_INV};
use calcite_data::game_rule_ids::MOB_GRIEFING;
use calcite_protocol::play::EntityValue;
use calcite_random::RandomSource;

use super::super::view::MobCtx;
use super::Hostile;
use super::wither::{INVULNERABLE_TICKS, TARGETS, WITHER_FRIENDS, Wither};
use super::wither_life::{SkullShot, WitherBreak, head_position};
use crate::game::entities::data::SILENT;
use crate::game::entities::tick::Effect;

const NORMAL: u8 = 2;
const HARD: u8 = 3;
const HEAD_UPDATE_DELAY: i32 = 10;
const HEAD_UPDATE_SPREAD: i32 = 10;
const ATTACK_DELAY: i32 = 40;
const ATTACK_SPREAD: i32 = 20;
const IDLE_SHOT_AFTER: i32 = 15;
const IDLE_REACH: [f64; 3] = [10.0, 5.0, 10.0];
const HEAD_SIGHT_SQR: f64 = 900.0;
const SEARCH_INFLATE: [f64; 3] = [20.0, 8.0, 20.0];
const SEARCH_RANGE: f64 = 20.0;
const DANGEROUS_CHANCE: f32 = 0.001;
const INVULNERABLE_HEAL: f32 = 10.0;
const INVULNERABLE_HEAL_INTERVAL: i32 = 10;
const HEAL: f32 = 1.0;
const HEAL_INTERVAL: i32 = 20;
const SPAWN_EVENT: i32 = 1023;
const SHOOT_EVENT: i32 = 1024;

fn next_double(random: &mut impl RandomSource, min: f64, max: f64) -> f64 {
    if min >= max { min } else { random.next_double() * (max - min) + min }
}

impl MobCtx<'_> {
    fn wither(&mut self) -> Option<&mut Wither> {
        match self.hostile.as_deref_mut() {
            Some(Hostile::Wither(wither)) => Some(wither),
            _ => None,
        }
    }

    fn pending_health(&self) -> f32 {
        match self.pending(LIVING_ENTITY_DATA_HEALTH_ID) {
            EntityValue::Float(health) => *health,
            _ => 0.0,
        }
    }

    fn wither_heal(&mut self, amount: f32) {
        let health = self.pending_health();
        if health > 0.0 {
            let healed = (health + amount).java_clamp(0.0, self.me.living.max_health());
            self.synched.push((LIVING_ENTITY_DATA_HEALTH_ID, EntityValue::Float(healed)));
        }
    }

    fn set_bar_progress(&mut self, progress: f32) {
        if let Some(packet) = self.wither().and_then(|wither| wither.bar.set_progress(progress)) {
            self.effects.push(Effect::ToTrackers(packet));
        }
    }

    fn alternative_target(&self, head: usize) -> i32 {
        self.pending_int(TARGETS[head])
    }

    fn set_alternative_target(&mut self, head: usize, id: i32) {
        self.synched.push((TARGETS[head], EntityValue::Int(id)));
    }

    fn shoot_skull(&mut self, head: usize, aim: super::wither_life::Aim, dangerous: bool) {
        if !self.data.boolean(SILENT) {
            self.effects.push(Effect::LevelEvent(SHOOT_EVENT, self.me.body.block_position(), 0));
        }
        let position = head_position(self.me.body.position, self.me.living.y_body_rot, self.me.living.attributes.scale(), head);
        let rotation = self.me.body.rotation;
        self.effects.push(Effect::WitherSkull(Box::new(SkullShot { position, aim, dangerous, rotation })));
    }

    fn shoot_skull_at(&mut self, head: usize, target: i32) {
        let dangerous = head == 0 && self.random.next_float() < DANGEROUS_CHANCE;
        self.shoot_skull(head, super::wither_life::Aim::Entity(target), dangerous);
    }

    fn head_target_holds(&mut self, target: &Combatant) -> bool {
        can_attack(self, target) && self.distance_to_sqr(target.glimpse.position) <= HEAD_SIGHT_SQR && self.line_of_sight(&target.glimpse)
    }

    fn head_candidates(&mut self) -> Vec<Combatant> {
        let area = self.me.body.area(self.me.size).inflate(SEARCH_INFLATE);
        let conditions = CombatTargeting::new().range(SEARCH_RANGE);
        let candidates = self.attackable_living_in(&area, WITHER_FRIENDS);
        candidates.into_iter().filter(|candidate| conditions.test(self, candidate, |_| true)).collect()
    }

    fn update_head(&mut self, index: usize) {
        let tick_count = self.tick_count;
        let next = tick_count + HEAD_UPDATE_DELAY + self.random.next_int_bounded(HEAD_UPDATE_SPREAD);
        let Some(wither) = self.wither() else {
            return;
        };
        wither.next_head_update[index - 1] = next;
        let difficulty = self.me.world.difficulty;
        if difficulty == NORMAL || difficulty == HARD {
            let wither = self.wither().expect("the wither is still a wither");
            let idle = wither.idle_head_updates[index - 1];
            wither.idle_head_updates[index - 1] = idle + 1;
            if idle > IDLE_SHOT_AFTER {
                let [x, y, z] = self.me.body.position;
                let xt = next_double(self.random, x - IDLE_REACH[0], x + IDLE_REACH[0]);
                let yt = next_double(self.random, y - IDLE_REACH[1], y + IDLE_REACH[1]);
                let zt = next_double(self.random, z - IDLE_REACH[2], z + IDLE_REACH[2]);
                self.shoot_skull(index + 1, super::wither_life::Aim::Point([xt, yt, zt]), true);
                self.wither().expect("the wither is still a wither").idle_head_updates[index - 1] = 0;
            }
        }
        let head_target = self.alternative_target(index);
        if head_target > 0 {
            let current = self.combatant(head_target).filter(|_| self.store.accessible(head_target));
            if let Some(current) = current.filter(|current| self.head_target_holds(current)) {
                self.shoot_skull_at(index + 1, current.glimpse.id);
                let next = self.tick_count + ATTACK_DELAY + self.random.next_int_bounded(ATTACK_SPREAD);
                let wither = self.wither().expect("the wither is still a wither");
                wither.next_head_update[index - 1] = next;
                wither.idle_head_updates[index - 1] = 0;
            } else {
                self.set_alternative_target(index, 0);
            }
            return;
        }
        let candidates = self.head_candidates();
        if !candidates.is_empty() {
            let selected = candidates[self.random.next_int_bounded(candidates.len() as i32) as usize];
            self.set_alternative_target(index, selected.glimpse.id);
        }
    }

    fn count_down_block_breaking(&mut self) {
        let griefing = self.me.world.rules.boolean(MOB_GRIEFING);
        let Some(wither) = self.wither() else {
            return;
        };
        if wither.destroy_blocks_tick <= 0 {
            return;
        }
        wither.destroy_blocks_tick -= 1;
        if wither.destroy_blocks_tick != 0 || !griefing {
            return;
        }
        let width = (self.me.size.width / 2.0 + 1.0).floor() as i32;
        let height = self.me.size.height.floor() as i32;
        let [x, y, z] = self.me.body.block_position();
        let area = WitherBreak { min: [x - width, y, z - width], max: [x + width, y + height, z + width], event: [x, y, z] };
        self.effects.push(Effect::WitherBreak(Box::new(area)));
    }

    fn invulnerable_step(&mut self, invulnerable: i32) {
        let count = invulnerable - 1;
        self.set_bar_progress(1.0 - count as f32 / INVULNERABLE_TICKS as f32);
        if count <= 0 {
            let [x, _, z] = self.me.body.position;
            self.effects.push(Effect::WitherBlast([x, calcite_ai::Controlled::eye_y(&self.me), z]));
            if !self.data.boolean(SILENT) {
                self.effects.push(Effect::GlobalLevelEvent(SPAWN_EVENT, self.me.body.block_position(), 0));
            }
        }
        self.synched.push((WITHER_BOSS_DATA_ID_INV, EntityValue::Int(count)));
        if self.tick_count % INVULNERABLE_HEAL_INTERVAL == 0 {
            self.wither_heal(INVULNERABLE_HEAL);
        }
    }

    pub fn wither_custom_server_ai_step(&mut self) {
        if self.wither().is_none() {
            return;
        }
        let invulnerable = self.pending_int(WITHER_BOSS_DATA_ID_INV);
        if invulnerable > 0 {
            return self.invulnerable_step(invulnerable);
        }
        for index in 1..3 {
            let due = self.wither().expect("the wither is still a wither").next_head_update[index - 1];
            if self.tick_count >= due {
                self.update_head(index);
            }
        }
        let target = self.valid_own_target().unwrap_or(0);
        self.set_alternative_target(0, target);
        self.count_down_block_breaking();
        if self.tick_count % HEAL_INTERVAL == 0 {
            self.wither_heal(HEAL);
        }
        self.set_bar_progress(self.pending_health() / self.me.living.max_health());
    }

    pub fn wither_ranged_attack(&mut self, target: i32) {
        self.shoot_skull_at(0, target);
    }
}

impl WitherView for MobCtx<'_> {
    fn invulnerable_ticks(&self) -> i32 {
        self.pending_int(WITHER_BOSS_DATA_ID_INV)
    }
}
