use calcite_data::{BedBehavior, BedRule, EnvValue, TriState, biome_attributes, env_ids};

use super::super::Level;
use super::super::blocks::Pos;
pub use super::super::interaction::block_center;
use super::Weather;

pub trait AttributeBiomes {
    fn attribute_biome(&self, block: [i32; 3]) -> Option<u32>;
}

fn floored(pos: [f64; 3]) -> [i32; 3] {
    pos.map(calcite_java::mth::floor)
}

pub fn biome_layer(attribute: usize, base: EnvValue, pos: [f64; 3], biomes: &dyn AttributeBiomes) -> EnvValue {
    let Some(biome) = biomes.attribute_biome(floored(pos)) else {
        return base;
    };
    match biome_attributes(biome).iter().find(|entry| entry.attribute == attribute) {
        Some(entry) => calcite_world::apply_modifier(entry.operation, &base, &entry.argument),
        None => base,
    }
}

impl AttributeBiomes for Level {
    fn attribute_biome(&self, block: [i32; 3]) -> Option<u32> {
        self.level_biome(block)
    }
}

impl Level {
    fn attribute_weather(&self) -> Weather {
        Weather { rain: self.weather.rain_level(), thunder: self.weather.thunder_level() }
    }

    pub fn dimension_attribute(&self, attribute: usize) -> EnvValue {
        self.environment.dimension_value(attribute, &self.attribute_weather())
    }

    pub fn attribute(&self, attribute: usize, pos: [f64; 3]) -> EnvValue {
        self.environment.value(attribute, pos, &self.attribute_weather(), self)
    }

    pub fn block_attribute(&self, attribute: usize, pos: Pos) -> EnvValue {
        self.attribute(attribute, block_center(pos))
    }

    pub fn attribute_flag(&self, attribute: usize, pos: [f64; 3]) -> bool {
        self.attribute(attribute, pos).boolean()
    }

    pub fn block_flag(&self, attribute: usize, pos: Pos) -> bool {
        self.block_attribute(attribute, pos).boolean()
    }

    pub fn block_tri_state(&self, attribute: usize, pos: Pos) -> TriState {
        self.block_attribute(attribute, pos).tri_state()
    }

    pub fn bed_behavior(&self, rule: BedRule, pos: Pos) -> BedBehavior {
        let attribute = match rule {
            BedRule::Bed => env_ids::BED_RULE,
            BedRule::Straw => env_ids::STRAW_BED_RULE,
        };
        self.block_attribute(attribute, pos).bed_rule()
    }

    pub fn dimension_flag(&self, attribute: usize) -> bool {
        self.dimension_attribute(attribute).boolean()
    }

    pub fn invalidate_attributes(&self, clocks: &calcite_world::Clocks) {
        self.environment.invalidate(clocks);
    }
}
