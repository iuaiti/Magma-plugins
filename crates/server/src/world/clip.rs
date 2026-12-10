use calcite_physics::{BlockHitResult, ClipBlock, ClipContext, CollisionContext};

pub use calcite_physics::ClipFluid;

use super::Level;

static EMPTY: CollisionContext = CollisionContext::Empty { fluids: false };

impl Level {
    pub fn clip_colliders(&self, from: [f64; 3], to: [f64; 3]) -> BlockHitResult {
        self.clip_with(from, to, ClipBlock::Collider, ClipFluid::None)
    }

    pub fn clip_colliders_for(&self, from: [f64; 3], to: [f64; 3], collision: &CollisionContext) -> BlockHitResult {
        self.clip_for(from, to, (ClipBlock::Collider, ClipFluid::None), collision)
    }

    pub fn clip_with(&self, from: [f64; 3], to: [f64; 3], block: ClipBlock, fluid: ClipFluid) -> BlockHitResult {
        self.clip_for(from, to, (block, fluid), &EMPTY)
    }

    pub fn clip_for(&self, from: [f64; 3], to: [f64; 3], (block, fluid): (ClipBlock, ClipFluid), collision: &CollisionContext) -> BlockHitResult {
        let context = ClipContext {
            from,
            to,
            block,
            fluid,
            collision,
        };
        calcite_physics::clip(self, &context)
    }
}
