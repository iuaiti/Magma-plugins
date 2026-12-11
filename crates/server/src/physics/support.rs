use calcite_physics::{Aabb, CollisionContext};

use super::level::LevelView;
use crate::world::World;
use crate::world::recall::Recall;

#[derive(Clone)]
pub struct SupportKey {
    area: Aabb,
    position: [f64; 3],
    context: CollisionContext,
}

impl PartialEq for SupportKey {
    fn eq(&self, other: &SupportKey) -> bool {
        self.area == other.area && self.position == other.position && self.context.same(&other.context)
    }
}

pub type SupportMemo = Option<Box<Recall<SupportKey, Option<[i32; 3]>>>>;

pub fn remembered_supporting_block(world: &World, level: usize, context: &CollisionContext, area: Aabb, position: [f64; 3], memo: &mut SupportMemo) -> Option<[i32; 3]> {
    let key = SupportKey { area, position, context: context.clone() };
    world.levels[level].recall(memo, key, || calcite_physics::find_supporting_block(LevelView { world, level }, context, area, position))
}
