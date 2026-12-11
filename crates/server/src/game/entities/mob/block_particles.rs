use crate::game::entities::entity::Entity;
use crate::game::play::body::{Body, Place};
use calcite_data::BlockState;
use calcite_random::RandomSource;

const LEGACY_OFFSET: f32 = 0.2;
const INVISIBLE: [&str; 12] = [
    "minecraft:air",
    "minecraft:cave_air",
    "minecraft:void_air",
    "minecraft:barrier",
    "minecraft:bubble_column",
    "minecraft:end_gateway",
    "minecraft:end_portal",
    "minecraft:light",
    "minecraft:water",
    "minecraft:lava",
    "minecraft:moving_piston",
    "minecraft:structure_void",
];

fn invisible(state: BlockState) -> bool {
    let name = state.block().name();
    INVISIBLE.contains(&name)
}

pub fn particle_draws(entity: &mut Entity, place: &Place) {
    body_particle_draws(&entity.body, &mut entity.random, place);
}

pub fn body_particle_draws(body: &Body, random: &mut impl RandomSource, place: &Place) {
    let on = body.on_pos_below(place, LEGACY_OFFSET);
    if invisible(place.world.block_state(place.level, on)) {
        return;
    }
    random.next_double();
    random.next_double();
}
