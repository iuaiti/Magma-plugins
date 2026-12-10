use calcite_data::GameEvent;
use calcite_items::ItemStack;

use super::super::PlayListener;
use super::{Held, Swing, UseOrigin, UseResult};
use crate::game::entities::{Behavior, create_entity};
use crate::game::spawn_eggs::egg_type;
use crate::physics::no_collision_for;
use crate::world::clip::ClipFluid;
use crate::world::game_events::Context;

const ENTITY_PLACE: &str = "minecraft:entity_place";

impl PlayListener {
    pub(super) fn place_boat(&mut self, stack: &mut ItemStack, origin: &mut UseOrigin) -> UseResult {
        let hit = self.pov_hit(origin.shared, ClipFluid::Any);
        if hit.miss {
            return UseResult::Pass;
        }
        let eye = self.eye_position(origin.shared, true);
        if origin.pickables.iter().any(|area| area.contains(eye)) {
            return UseResult::Pass;
        }
        let Some(mut boat) = egg_type(stack).and_then(|kind| create_entity(kind, 0)).filter(|boat| matches!(boat.behavior, Behavior::Boat(_))) else {
            return UseResult::Fail;
        };
        boat.body.position = hit.location;
        boat.apply_stack_config(stack);
        boat.body.rotation[0] = self.movement.body.rotation[0];
        let area = boat.bounding_box();
        if !no_collision_for(&origin.shared.world, self.level, area, &boat.collision_context()) || origin.blockers.iter().any(|blocker| blocker.intersects(&area)) {
            return UseResult::Fail;
        }
        boat.id = origin.shared.next_entity_id();
        self.spawn_dropped(boat, origin.commands);
        let source = Some(self.vibration_source());
        origin.shared.world.levels[self.level].game_event(GameEvent::named(ENTITY_PLACE), hit.location, Context::of(source, None));
        if !self.has_infinite_materials() {
            stack.count -= 1;
        }
        self.award_item_used(stack.item, origin.commands, origin.scores);
        UseResult::Success { swing: Swing::Predicted, held: Held::Same }
    }
}
