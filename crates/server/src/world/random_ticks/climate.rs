use calcite_lighting::LightLayer;
use calcite_world::HeightmapKind;
use calcite_worldgen::Biome;
use calcite_worldgen::feature::defs::biome_features;
use calcite_worldgen::temperature::warm_enough_to_rain;

use super::super::Level;
use super::super::blocks::Pos;
use super::super::interaction::can_survive;
use super::known;

const WORLD_BOUND: i32 = 30_000_000;
const FREEZE_LIGHT: i32 = 10;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Precipitation {
    None,
    Rain,
    Snow,
}

impl Level {
    pub fn height(&self, kind: HeightmapKind, x: i32, z: i32) -> i32 {
        let horizontal = |value: i32| (-WORLD_BOUND..WORLD_BOUND).contains(&value);
        if !horizontal(x) || !horizontal(z) {
            return self.sea_level + 1;
        }
        match self.loaded_chunk(x >> 4, z >> 4) {
            Some(chunk) => chunk.height(kind, (x & 15) as usize, (z & 15) as usize) + 1,
            None => self.min_y(),
        }
    }

    pub fn biome_at(&self, pos: Pos) -> Option<Biome> {
        Biome::try_from(self.biome_id(pos)?).ok()
    }

    pub fn level_biome(&self, pos: Pos) -> Option<u32> {
        self.stored_biome((pos[0] >> 4, pos[2] >> 4), pos).or_else(|| self.uncached_biome(pos))
    }

    pub fn uncached_biome(&self, pos: Pos) -> Option<u32> {
        Some(self.generator.worldgen()?.uncached_biome(self.worldgen_level(), pos))
    }

    pub fn worldgen_level(&self) -> usize {
        self.link.as_ref().map_or(0, |link| link.level())
    }

    pub fn biome_id(&self, pos: Pos) -> Option<u32> {
        Some(self.loaded_chunk(pos[0] >> 4, pos[2] >> 4)?.biome(pos))
    }

    pub fn precipitation(&self, biome: Biome, pos: Pos) -> Precipitation {
        if !biome_features(biome).precipitation {
            Precipitation::None
        } else if warm_enough_to_rain(biome, pos, self.sea_level) {
            Precipitation::Rain
        } else {
            Precipitation::Snow
        }
    }

    pub fn precipitation_at(&self, pos: Pos) -> Precipitation {
        if !self.weather.is_raining() || !self.can_see_sky(pos) || self.height(HeightmapKind::MotionBlocking, pos[0], pos[2]) > pos[1] {
            return Precipitation::None;
        }
        self.biome_at(pos).map_or(Precipitation::None, |biome| self.precipitation(biome, pos))
    }

    pub(super) fn should_freeze(&self, biome: Biome, pos: Pos) -> bool {
        if warm_enough_to_rain(biome, pos, self.sea_level) {
            return false;
        }
        if !self.is_inside_build_height(pos[1]) || self.brightness(LightLayer::Block, pos) >= FREEZE_LIGHT {
            return false;
        }
        let state = self.block(pos);
        if !state.fluid().is_water_source() || !state.is_liquid_block() {
            return false;
        }
        let [x, y, z] = pos;
        let water = |pos: Pos| self.block(pos).fluid().is_water();
        !(water([x - 1, y, z]) && water([x + 1, y, z]) && water([x, y, z - 1]) && water([x, y, z + 1]))
    }

    pub(super) fn should_snow(&self, biome: Biome, pos: Pos) -> bool {
        if self.precipitation(biome, pos) != Precipitation::Snow {
            return false;
        }
        if !self.is_inside_build_height(pos[1]) || self.brightness(LightLayer::Block, pos) >= FREEZE_LIGHT {
            return false;
        }
        let state = self.block(pos);
        let snow = known().snow;
        (state.is_air() || state.block() == snow.block()) && can_survive(self, snow, pos).unwrap_or(false)
    }
}
