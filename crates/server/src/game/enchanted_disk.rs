use super::Game;

use calcite_items::ItemStack;
use calcite_random::LegacyRandom;

use super::entities::{Behavior, Effect, Entity};
use super::entities::mob::{DiskPlacement, changed_block, sulfur_body_changed};
use super::play::{disk_reach, place_disk};
use crate::messages::ConnectionId;
use crate::physics::Aabb;
use crate::world::World;

impl Game {
    pub(in crate::game) fn place_mob_disk(&mut self, level: usize, placement: &DiskPlacement) {
        let obstacles = self.building_blockers(level, &disk_reach(placement.position));
        let world = &mut self.shared.world.levels[level];
        place_disk(world, &obstacles, (placement.disk, placement.enchantment_level), placement.position, placement.source);
        self.send_level_events(level);
    }

    pub(in crate::game) fn mob_changed_block(&mut self, level: usize, id: i32) {
        self.run_located(level, id, |entity, around, random, effects| {
            if matches!(entity.behavior, Behavior::Mob(_)) {
                changed_block(entity, around, random, effects);
            }
        });
    }

    pub(in crate::game) fn sulfur_body_changed(&mut self, level: usize, id: i32, previous: &ItemStack) {
        self.run_located(level, id, |entity, around, random, effects| sulfur_body_changed(entity, Some(previous), around, random, effects));
    }

    fn run_located(&mut self, level: usize, id: i32, run: impl FnOnce(&mut Entity, (&World, usize), &mut LegacyRandom, &mut Vec<Effect>)) {
        let Some(mut entity) = self.entities[level].take(id) else {
            return;
        };
        let world = &mut self.shared.world;
        let mut random = std::mem::replace(&mut *world.levels[level].random, LegacyRandom::new(0));
        let mut effects = Vec::new();
        run(&mut entity, (&*world, level), &mut random, &mut effects);
        *world.levels[level].random = random;
        let position = entity.body.position;
        self.entities[level].restore(entity);
        self.apply_entity_effects(level, id, position, effects);
    }

    pub(in crate::game) fn disk_obstacles(&self, id: ConnectionId) -> Vec<Aabb> {
        let Some(player) = self.player(id).filter(|player| player.wears_disk()) else {
            return Vec::new();
        };
        self.building_blockers(player.level_index(), &disk_reach(player.position()))
    }
}
