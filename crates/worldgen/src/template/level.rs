use calcite_data::{Block, BlockState};
use calcite_nbt::{Compound, Tag};

use crate::block_entity::BlockEntity;
use crate::feature::traits::{Fluid, FluidKind};
use crate::feature::{FeatureLevel, Region, WorldgenRandom};
use crate::seeding::AnyRandom;
use crate::template::classes::{LiquidContainer, is_randomizable_container, liquid_container};
use crate::template::entities::{Bystanders, Nobody, SpawnedEntity};
use crate::template::states::{value, with};

const UPDATE_ALL: u32 = 3;
const GENERATING_INHABITED_TIME: i64 = 0;
const LOOT_TABLE_SEED: &str = "LootTableSeed";

pub trait TemplateLevel: FeatureLevel {
    fn set_barrier(&mut self, random: &mut Self::Random, position: [i32; 3]);

    fn load_block_entity(&mut self, position: [i32; 3], state: BlockState, tag: Compound, loot_seed: &mut dyn FnMut() -> i64);

    fn place_liquid(&mut self, random: &mut Self::Random, position: [i32; 3], state: BlockState, fluid: Fluid) -> bool;

    fn update_neighbors_at(&mut self, random: &mut Self::Random, position: [i32; 3], block: Block);

    fn set_changed(&mut self, position: [i32; 3]);

    fn add_template_entity(&mut self, entity: SpawnedEntity);

    fn skip_entity(&mut self, id: &str);

    fn join(&mut self, entity: SpawnedEntity) -> Option<SpawnedEntity> {
        Some(entity)
    }

    fn with_level_random<T>(&mut self, random: &mut Self::Random, draw: impl FnOnce(&mut AnyRandom) -> T) -> T;

    fn inhabited_time(&self, position: [i32; 3]) -> i64;

    fn with_bystanders<T>(&mut self, random: &mut Self::Random, draw: impl FnOnce(&mut AnyRandom, &dyn Bystanders) -> T) -> T {
        self.with_level_random(random, |level_random| draw(level_random, &Nobody))
    }

    fn structures_standing_at(&self, _position: [i32; 3]) -> Vec<usize> {
        Vec::new()
    }
}

impl TemplateLevel for Region<'_> {
    fn skip_entity(&mut self, id: &str) {
        self.log_warning(format!("Skipping Entity with id {id}"));
    }

    fn set_barrier(&mut self, _random: &mut WorldgenRandom, _position: [i32; 3]) {}

    fn load_block_entity(&mut self, position: [i32; 3], state: BlockState, mut tag: Compound, loot_seed: &mut dyn FnMut() -> i64) {
        let Some(kind) = state.block_entity_type() else {
            return;
        };
        if self.block_entity(position).is_none() {
            return;
        }
        if is_randomizable_container(kind) {
            tag.insert(LOOT_TABLE_SEED.to_owned(), Tag::Long(loot_seed()));
        }
        if let Some(entity) = self.block_entity(position) {
            *entity = BlockEntity::Loaded { kind, data: Box::new(tag) };
        }
    }

    fn place_liquid(&mut self, _random: &mut WorldgenRandom, position: [i32; 3], state: BlockState, fluid: Fluid) -> bool {
        match liquid_container(state.block()) {
            LiquidContainer::None | LiquidContainer::Inert => false,
            LiquidContainer::Waterlogged => waterlog(self, position, state, fluid, false),
            LiquidContainer::Slab => value(state, "type") != Some("double") && waterlog(self, position, state, fluid, false),
            LiquidContainer::Unlit => waterlog(self, position, state, fluid, true),
        }
    }

    fn update_neighbors_at(&mut self, _random: &mut WorldgenRandom, _position: [i32; 3], _block: Block) {}

    fn set_changed(&mut self, _position: [i32; 3]) {}

    fn add_template_entity(&mut self, _entity: SpawnedEntity) {
        unreachable!("a template placed without spawning is a feature's, and no template a feature places holds entities")
    }

    fn with_level_random<T>(&mut self, _random: &mut WorldgenRandom, draw: impl FnOnce(&mut AnyRandom) -> T) -> T {
        draw(self.level_random())
    }

    fn inhabited_time(&self, _position: [i32; 3]) -> i64 {
        GENERATING_INHABITED_TIME
    }
}

fn waterlog(region: &mut Region, pos: [i32; 3], state: BlockState, fluid: Fluid, unlit: bool) -> bool {
    if value(state, "waterlogged") == Some("true") || !fluid.is_source_of(FluidKind::Water) {
        return false;
    }
    let mut placed = with(state, "waterlogged", "true");
    if unlit {
        placed = with(placed, "lit", "false");
    }
    region.set_block(pos, placed, UPDATE_ALL);
    region.schedule_fluid_tick(pos, FluidKind::Water);
    true
}
