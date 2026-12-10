use calcite_data::{Block, BlockState, Direction};

use crate::feature::level::FeatureLevel;
use crate::feature::defs::SpringDef;
use crate::feature::traits::FluidKind;

const SIDES: [Direction; 5] = [Direction::West, Direction::East, Direction::North, Direction::South, Direction::Down];

pub fn place<L: FeatureLevel>(def: &SpringDef, region: &mut L, random: &mut L::Random, origin: [i32; 3]) -> bool {
    let [x, y, z] = origin;
    let valid = |state| def.valid.contains(state);
    if !valid(region.block([x, y + 1, z])) {
        return false;
    }
    if def.requires_block_below && !valid(region.block([x, y - 1, z])) {
        return false;
    }
    let current = region.block(origin);
    if !current.is_air() && !valid(current) {
        return false;
    }
    let rocks = SIDES.iter().filter(|side| valid(region.block(side.relative(origin)))).count() as i32;
    let holes = SIDES.iter().filter(|side| region.is_empty_block(side.relative(origin))).count() as i32;
    if rocks != def.rock_count || holes != def.hole_count {
        return false;
    }
    region.set_block(random, origin, legacy_block(def), 2);
    if def.fluid != FluidKind::Empty {
        region.schedule_fluid_tick(origin, def.fluid, 0);
    }
    true
}

fn legacy_block(def: &SpringDef) -> BlockState {
    let name = match def.fluid {
        FluidKind::Empty => return BlockState::AIR,
        FluidKind::Water => "minecraft:water",
        FluidKind::Lava => "minecraft:lava",
    };
    let block = Block::from_name(name).unwrap_or_else(|| panic!("{name} is a block"));
    if def.source {
        return block.default_state();
    }
    let falling = def.amount == 8;
    let level = 8 - def.amount.min(8) + if falling { 8 } else { 0 };
    let property = block.property("level").expect("liquids have a level");
    block.default_state().with(property, level as usize).expect("liquid levels run from 0 to 15")
}
