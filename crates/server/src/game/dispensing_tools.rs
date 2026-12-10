use calcite_data::{DropStrategy, block_transformer};
use calcite_items::ItemStack;
use calcite_loot::{EntityParams, loot_table};
use calcite_random::RandomSource;

use super::Game;
use super::block_drops::interact_drops;
use super::dispensing::block_area;
use super::entities::{Member, mob};
use super::play::{InteractDrop, chest_partner, optional_state, particle_event};
use crate::physics::Aabb;
use crate::world::blocks::UPDATE_ALL_IMMEDIATE;
use crate::world::dispensing::{Outcome, Source};
use crate::world::game_events::{BLOCK_CHANGE, Context};

const BRUSH_WEAR: i32 = 16;
const CHEST_PITCH_SPREAD: f32 = 0.2;

impl Game {
    fn mobs_in(&self, level: usize, area: &Aabb, wanted: impl Fn(&super::entities::Entity) -> bool) -> Vec<i32> {
        self.entities[level]
            .members_near(area)
            .into_iter()
            .filter_map(|member| match member {
                Member::Entity(id) => Some(id),
                Member::Player(_) => None,
            })
            .filter(|id| self.entities[level].get(*id).is_some_and(|entity| entity.bounding_box().intersects(area) && wanted(entity)))
            .collect()
    }

    pub(super) fn chest_from_dispenser(&mut self, level: usize, source: Source, stack: &mut ItemStack) -> Outcome {
        let target = source.target();
        for id in self.mobs_in(level, &block_area(target), mob::equine::takes_dispensed_chest) {
            let Some(entity) = self.entities[level].get_mut(id) else {
                continue;
            };
            if mob::equine::set_steed_slot(entity, mob::equine::CHEST_SLOT, stack.clone()) != Some(true) {
                continue;
            }
            let sound = mob::equine::chest_sound(entity);
            let world = &mut self.shared.world.levels[level];
            let pitch = (world.random.next_float() - world.random.next_float()) * CHEST_PITCH_SPREAD + 1.0;
            if let Some(sound) = sound {
                world.play_sound(sound, target, 1.0, pitch);
            }
            stack.count -= 1;
            return Outcome::Success;
        }
        Outcome::Failure
    }

    pub(super) fn brush_from_dispenser(&mut self, level: usize, source: Source, stack: &mut ItemStack) -> Outcome {
        let armadillos = self.mobs_in(level, &block_area(source.target()), mob::is_mob);
        let tool = stack.clone();
        let brushed = armadillos.into_iter().any(|id| self.affect_mob(level, id, |entity, _, effects| mob::brush_by_dispenser(entity, &tool, effects)) == Some(true));
        if !brushed {
            return Outcome::Failure;
        }
        self.wear_dispensed(level, stack, BRUSH_WEAR);
        Outcome::Success
    }

    pub(super) fn transform_from_dispenser(&mut self, level: usize, source: Source, stack: &mut ItemStack, transformer: u32) -> Outcome {
        let pos = source.target();
        let face = source.facing.opposite();
        let obstacles = self.building_blockers(level, &block_area(pos));
        for data in block_transformer(transformer) {
            if data.disallowed_faces.contains(&face) {
                continue;
            }
            let world = &mut self.shared.world.levels[level];
            let Some(state) = optional_state(data, world, pos, &obstacles) else {
                continue;
            };
            let updated = if data.update_from_neighbors { world.update_from_neighbour_shapes_ticking(state, pos) } else { state };
            let old = world.block(pos);
            if let Some(table) = data.loot.and_then(loot_table) {
                let face = (data.drop_strategy == DropStrategy::ClickedFace).then_some(face);
                let drop = InteractDrop { table, state: old, pos, face, tool: stack.clone(), user: EntityParams::default() };
                for entity in interact_drops(&mut self.shared, level, &drop) {
                    self.spawn_entity(level, entity);
                }
            }
            if stack.is_stackable() {
                stack.consume(i32::from(data.consume_on_use), false);
            } else {
                self.wear_dispensed(level, stack, data.item_damage_per_use);
            }
            let world = &mut self.shared.world.levels[level];
            world.set_block(pos, updated, UPDATE_ALL_IMMEDIATE);
            if let Some(sound) = data.sound {
                world.play_sound(sound, pos, 1.0, 1.0);
            }
            let particle = particle_event(data.particle);
            if let Some(kind) = particle {
                world.level_event(kind, pos, 0);
            }
            world.block_game_event(BLOCK_CHANGE, pos, Context::of(None, Some(updated)));
            if let Some(partner) = chest_partner(old, pos).filter(|_| data.copper_chest) {
                let changed = world.block(partner);
                world.block_game_event(BLOCK_CHANGE, partner, Context::of(None, Some(changed)));
                if let Some(kind) = particle {
                    world.level_event(kind, partner, 0);
                }
            }
            return Outcome::Success;
        }
        Outcome::Failure
    }
}
