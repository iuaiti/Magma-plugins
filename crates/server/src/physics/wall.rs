use calcite_physics::{BooleanOp, CollisionContext, collision_shape, create, join_is_not_empty};
use calcite_worldgen::feature::LevelReader;

use super::level::LevelView;
use crate::world::World;
use crate::world::recall::Recall;

pub type WallMemo = Option<Box<Recall<([f64; 3], f32), bool>>>;

static EMPTY: CollisionContext = CollisionContext::Empty { fluids: false };
const WIDTH_SHARE: f32 = 0.8;
const EYE_BOX_HEIGHT: f64 = 1.0e-6;

pub fn remembered_in_wall(world: &World, level: usize, eye: [f64; 3], width: f32, memo: &mut WallMemo) -> bool {
    world.levels[level].recall(memo, (eye, width), || in_wall(world, level, eye, width))
}

pub fn in_wall(world: &World, level: usize, eye: [f64; 3], width: f32) -> bool {
    let half = f64::from(width * WIDTH_SHARE) / 2.0;
    let extent = [half, EYE_BOX_HEIGHT / 2.0, half];
    let min: [f64; 3] = std::array::from_fn(|axis| eye[axis] - extent[axis]);
    let max: [f64; 3] = std::array::from_fn(|axis| eye[axis] + extent[axis]);
    let eye_box = std::cell::OnceCell::new();
    let view = LevelView { world, level };
    let [low, high] = [min, max].map(|corner| corner.map(|value| value.floor() as i32));
    (low[2]..=high[2]).any(|z| {
        (low[1]..=high[1]).any(|y| {
            (low[0]..=high[0]).any(|x| {
                let pos = [x, y, z];
                let state = world.block_state(level, pos);
                !state.is_air()
                    && world.levels[level].suffocating(state, pos)
                    && join_is_not_empty(&collision_shape(state, &view, pos, &EMPTY).moved_to_block(pos), eye_box.get_or_init(|| create(min, max)), BooleanOp::AND)
            })
        })
    })
}
