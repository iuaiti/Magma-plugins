use calcite_data::damage_type_ids::LIGHTNING_BOLT;
use calcite_data::game_rule_ids::ENTITY_DROPS;

use super::entity::{Behavior, Entity};
use super::lightning::ThunderHit;
use super::mob::{MobKind, dead_or_dying, ignite, struck_by_lightning, zombified_piglin};
use super::tick::Effect;
use super::Member;
use crate::game::Game;
use crate::game::commands::Target;
use crate::game::play::DamageSource;
use crate::messages::ConnectionId;
use crate::physics::Aabb;

const DAMAGE: f32 = 5.0;
const PEACEFUL: u8 = 0;
const PLAYER: &str = "minecraft:player";
const BURN_TICKS: i32 = 160;

fn alive(entity: &Entity) -> bool {
    !entity.removed && !matches!(entity.behavior, Behavior::Mob(_) if dead_or_dying(entity))
}

fn is_mooshroom(entity: &Entity) -> bool {
    matches!(&entity.behavior, Behavior::Mob(mob) if matches!(mob.kind, MobKind::Mooshroom(_)))
}

fn is_pig(entity: &Entity) -> bool {
    matches!(&entity.behavior, Behavior::Mob(mob) if matches!(mob.kind, MobKind::Pig(_)))
}

fn burn(entity: &mut Entity) {
    entity.fire_ticks += 1;
    if entity.fire_ticks == 0 {
        ignite(entity, BURN_TICKS);
    }
}

impl Game {
    pub(in crate::game) fn thunder_hit(&mut self, level: usize, bolt: i32, hit: &ThunderHit) {
        let members: Vec<Member> = self.entities[level].members_near(&hit.area).into_iter().filter(|member| *member != Member::Entity(bolt)).collect();
        let parts = self.parts_near(level, bolt, &hit.area);
        let struck: Vec<Member> =
            members.iter().copied().filter(|member| self.thunder_victim(level, *member, &hit.area).is_some()).chain(parts.iter().map(|&part| Member::Entity(part))).collect();
        let before: Vec<Option<calcite_loot::EntityFacts>> = match hit.cause {
            Some(_) => struck.iter().map(|member| self.member_facts(level, *member)).collect(),
            None => Vec::new(),
        };
        if let Some(entity) = self.entities[level].get_mut(bolt) {
            super::lightning::record_hits(entity, &struck);
        }
        for member in members {
            match member {
                Member::Player(connection) => self.strike_player(level, connection, hit),
                Member::Entity(id) => self.strike_entity(level, (id, bolt), hit),
            }
        }
        for part in parts {
            self.hurt_dragon_part(level, part, &DamageSource::of(LIGHTNING_BOLT.get()), DAMAGE);
        }
        if let Some(cause) = hit.cause {
            let victims: Vec<calcite_loot::EntityFacts> = struck.iter().zip(before).filter_map(|(member, before)| self.member_facts(level, *member).or(before)).collect();
            self.channeled_lightning(cause, &victims);
        }
    }

    fn parts_near(&self, level: usize, bolt: i32, area: &Aabb) -> Vec<i32> {
        self.entities[level].parts_in(area, Some(bolt)).into_iter().filter(|part| !part.removed).map(|part| part.id).collect()
    }

    fn member_facts(&self, level: usize, member: Member) -> Option<calcite_loot::EntityFacts> {
        match member {
            Member::Player(connection) => self.loot_facts(Target::Player(connection)),
            Member::Entity(id) => self.loot_facts(Target::Entity(level, id)),
        }
    }

    fn thunder_victim(&self, level: usize, member: Member, area: &Aabb) -> Option<usize> {
        match member {
            Member::Player(connection) => self.player(connection)
                .filter(|player| player.is_alive() && player.bounding_box(&self.shared).intersects(area))
                .and_then(|_| calcite_data::entity_type_id(PLAYER)),
            Member::Entity(id) => self.entities[level].get(id).filter(|entity| alive(entity) && entity.body.area(entity.size()).intersects(area)).map(|entity| entity.kind),
        }
    }

    pub(in crate::game) fn lightning_seen(&mut self, level: usize, bolt: i32) {
        const SEEN_DISTANCE: f32 = 256.0;
        let Some(entity) = self.entities[level].get(bolt) else {
            return;
        };
        let position = entity.body.position;
        let hit = super::lightning::bolt_record(entity).map(|(_, hit)| hit.to_vec()).unwrap_or_default();
        let area = super::lightning::view_area(position);
        let viewers: Vec<Member> = self.entities[level]
            .members_near(&area)
            .into_iter()
            .filter(|member| *member != Member::Entity(bolt) && self.thunder_victim(level, *member, &area).is_some())
            .chain(self.parts_near(level, bolt, &area).into_iter().map(Member::Entity))
            .filter(|member| !hit.contains(member))
            .collect();
        let Some(bolt_facts) = self.loot_facts(Target::Entity(level, bolt)) else {
            return;
        };
        let bystanders: Vec<calcite_loot::EntityFacts> = viewers.iter().filter_map(|member| self.member_facts(level, *member)).collect();
        let near = |at: [f64; 3]| {
            let [dx, dy, dz] = [0, 1, 2].map(|axis| (at[axis] - position[axis]) as f32);
            (dx * dx + dy * dy + dz * dz).sqrt() < SEEN_DISTANCE
        };
        let watchers: Vec<ConnectionId> = self.level_players(level).into_iter().filter(|connection| self.player(*connection).is_some_and(|player| near(player.position()))).collect();
        for connection in watchers {
            self.player_suffers(connection, |player, arena| player.trigger_lightning_strike(&bolt_facts, &bystanders, arena));
        }
    }

    fn channeled_lightning(&mut self, cause: u128, victims: &[calcite_loot::EntityFacts]) {
        if let Some(connection) = self.player_by_uuid(cause) {
            self.player_suffers(connection, |player, arena| player.trigger_channeled(victims, arena));
        }
    }

    fn strike_player(&mut self, level: usize, connection: crate::messages::ConnectionId, hit: &ThunderHit) {
        let shared = &self.shared;
        let reached = self.player(connection).is_some_and(|player| player.is_alive() && player.bounding_box(shared).intersects(&hit.area));
        if !reached {
            return;
        }
        if let Some(player) = self.player_mut(connection) {
            player.struck_by_lightning();
        }
        self.hurt_member(level, Member::Player(connection), &DamageSource::of(LIGHTNING_BOLT.get()), DAMAGE);
    }

    fn strike_entity(&mut self, level: usize, (id, bolt): (i32, i32), hit: &ThunderHit) {
        let Some(entity) = self.entities[level].get_mut(id) else {
            return;
        };
        if !alive(entity) || !entity.body.area(entity.size()).intersects(&hit.area) || super::mob::armor_stand(entity).is_some() {
            return;
        }
        if matches!(entity.behavior, Behavior::Frame(_) | Behavior::Painting(_) | Behavior::Knot(_)) {
            return;
        }
        if super::cushion::is_cushion(entity) {
            let position = entity.body.position;
            let effects = super::cushion::thunder_hit(entity, self.shared.world.rules.boolean(ENTITY_DROPS));
            self.apply_entity_effects(level, id, position, effects);
            return;
        }
        if super::mob::is_turtle(entity) {
            self.hurt_member(level, Member::Entity(id), &DamageSource::of(LIGHTNING_BOLT.get()), f32::MAX);
            return;
        }
        if self.shared.difficulty() != PEACEFUL && is_pig(entity) {
            self.strike_pig(level, id);
            return;
        }
        if self.shared.difficulty() != PEACEFUL && super::mob::villager_of(entity).is_some() {
            self.strike_villager(level, id, bolt);
            return;
        }
        if is_mooshroom(entity) {
            if let Some(Effect::Sound(sound, source)) = struck_by_lightning(entity, hit.bolt) {
                self.play_footstep(level, &sound, source, None);
            }
            return;
        }
        burn(entity);
        self.hurt_member(level, Member::Entity(id), &DamageSource::of(LIGHTNING_BOLT.get()), DAMAGE);
        if let Some(entity) = self.entities[level].get_mut(id) {
            super::mob::charge_creeper(entity);
            super::mob::copper_thunder_hit(entity, hit.bolt);
        }
    }

    fn strike_pig(&mut self, level: usize, id: i32) {
        let Some(mut converting) = self.begin_conversion(level, id, zombified_piglin::ZOMBIFIED_PIGLIN, false) else {
            return;
        };
        let after = std::mem::take(&mut converting.after);
        let Some(pig) = self.entities[level].get_mut(id) else {
            return;
        };
        let position = pig.body.position;
        let loots = super::mob::state(pig).is_some_and(|mob| mob.can_pick_up_loot);
        if let Behavior::Mob(mob) = &mut converting.to.behavior {
            mob.can_pick_up_loot = loots;
            zombified_piglin::populate_equipment(mob, &mut pig.random);
            mob.persistence_required = true;
        }
        self.apply_entity_effects(level, id, position, after);
        self.end_conversion(level, id, converting);
    }

    fn strike_villager(&mut self, level: usize, id: i32, bolt: i32) {
        let Some(mut villager) = self.entities[level].take(id) else {
            return;
        };
        let place = super::mob::Place { world: &self.shared.world, level, store: None };
        let converted = self.entities[level].get(bolt).and_then(|bolt| super::mob::struck_into_witch(&mut villager, bolt, &place));
        let position = villager.body.position;
        self.entities[level].restore(villager);
        if let Some(conversion) = converted {
            self.apply_entity_effects(level, id, position, vec![conversion]);
        }
    }
}
