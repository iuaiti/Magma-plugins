use std::sync::OnceLock;

use calcite_data::{Block, BlockState};

use crate::feature::level::FeatureLevel;
use crate::biome::Biome;
use crate::chunk::HeightmapKind;
use crate::feature::defs::biome_features;
use crate::feature::survive::can_survive;
use crate::feature::traits::FluidKind;
use crate::temperature::warm_enough_to_rain;

const MAX_FREEZE_LIGHT: i32 = 10;

struct Known {
    ice: BlockState,
    snow: BlockState,
}

fn known() -> &'static Known {
    static KNOWN: OnceLock<Known> = OnceLock::new();
    KNOWN.get_or_init(|| {
        let state = |name: &str| Block::from_name(name).unwrap_or_else(|| panic!("{name} is a block")).default_state();
        Known {
            ice: state("minecraft:ice"),
            snow: state("minecraft:snow"),
        }
    })
}

pub fn place<L: FeatureLevel>(region: &mut L, random: &mut L::Random, [origin_x, _, origin_z]: [i32; 3]) -> bool {
    let known = known();
    for dx in 0..16 {
        for dz in 0..16 {
            let x = origin_x + dx;
            let z = origin_z + dz;
            let y = region.height(HeightmapKind::MotionBlocking, x, z);
            let top = [x, y, z];
            let below = [x, y - 1, z];
            let biome = region.biome(top);
            if should_freeze(region, biome, below) {
                region.set_block(random, below, known.ice, 2);
            }
            if should_snow(region, biome, top) {
                region.set_block(random, top, known.snow, 2);
                let below_state = region.block(below);
                if let Some(snowy) = below_state.with_named("snowy", "true") {
                    region.set_block(random, below, snowy, 2);
                }
            }
        }
    }
    true
}

pub fn should_freeze<L: FeatureLevel>(region: &L, biome: Biome, position: [i32; 3]) -> bool {
    if warm_enough_to_rain(biome, position, region.sea_level()) || region.is_outside_build_height(position[1]) {
        return false;
    }
    if region.block_light(position) >= MAX_FREEZE_LIGHT {
        return false;
    }
    let state = region.block(position);
    region.fluid(position).is_source_of(FluidKind::Water) && state.is_liquid_block()
}

fn should_snow<L: FeatureLevel>(region: &L, biome: Biome, position: [i32; 3]) -> bool {
    if !biome_features(biome).precipitation || warm_enough_to_rain(biome, position, region.sea_level()) {
        return false;
    }
    if region.is_outside_build_height(position[1]) || region.block_light(position) >= MAX_FREEZE_LIGHT {
        return false;
    }
    let known = known();
    let state = region.block(position);
    (state.is_air() || state.block() == known.snow.block()) && can_survive(known.snow, region, position)
}
