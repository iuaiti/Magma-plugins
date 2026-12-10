use calcite_data::BlockState;
use calcite_random::{PositionalRandomFactory, RandomSource};

use crate::definition::{ConditionDef, ConditionId, material_conditions, material_rules, RuleDef, RuleId};
use crate::material::context::{BiomeAnswer, Context};
use crate::mth::map_f64;
use crate::temperature::warm_enough_to_rain;

impl Context<'_, '_> {
    pub(crate) fn apply(&mut self, rule: RuleId) -> Option<BlockState> {
        match &material_rules()[usize::from(rule)] {
            RuleDef::Block(state) => Some(*state),
            RuleDef::Bandlands => Some(self.system.band(self.block_x, self.block_y, self.block_z)),
            RuleDef::Sequence(children) => children.iter().find_map(|&child| self.apply(child)),
            RuleDef::Condition { if_true, then_run } => {
                if self.test(*if_true) {
                    self.apply(*then_run)
                } else {
                    None
                }
            }
            RuleDef::OreVein(def) => self.ore_vein(*def),
        }
    }

    fn ore_vein(&mut self, def: u16) -> Option<BlockState> {
        let system = self.system;
        let slot = system.ore_vein(def);
        let vein = &system.ore_veins[slot];
        let density = self.ore_density(slot, 0);
        if density <= 0.0 {
            return None;
        }
        let mut random = system.ore_random.at(self.block_x, self.block_y, self.block_z);
        if random.next_float() > density {
            return None;
        }
        let richness = self.ore_density(slot, 1);
        if random.next_float() < richness && self.sample(vein.filler_gap) < 0.0 {
            Some(if random.next_float() < vein.raw_ore_chance { vein.raw_ore } else { vein.ore })
        } else {
            Some(vein.filler)
        }
    }

    fn test(&mut self, condition: ConditionId) -> bool {
        match &material_conditions()[usize::from(condition)] {
            ConditionDef::Biome(_) => match self.biome_answers[usize::from(condition)] {
                BiomeAnswer::Never => false,
                BiomeAnswer::Always => true,
                BiomeAnswer::Lookup => {
                    let biome = self.biome();
                    self.biome_masks[usize::from(condition)].has(biome)
                }
            },
            ConditionDef::NoiseThreshold { noise, min, max, is_3d } => {
                let value = self.noise(*noise, *is_3d);
                value >= *min && value <= *max
            }
            ConditionDef::VerticalGradient { true_at_and_below, false_at_and_above, .. } => {
                let true_at = self.resolve(*true_at_and_below);
                let false_at = self.resolve(*false_at_and_above);
                let y = self.block_y;
                if y <= true_at {
                    return true;
                }
                if y >= false_at {
                    return false;
                }
                let probability = map_f64(f64::from(y), f64::from(true_at), f64::from(false_at), 1.0, 0.0);
                let factory = self.system.gradient_randoms[usize::from(condition)]
                    .as_ref()
                    .expect("every reachable gradient is prepared");
                f64::from(factory.at(self.block_x, y, self.block_z).next_float()) < probability
            }
            ConditionDef::YAbove { anchor, surface_depth_multiplier, add_stone_depth } => {
                let depth = if *add_stone_depth { self.stone_above } else { 0 };
                self.block_y + depth >= self.resolve(*anchor) + self.surface_depth * surface_depth_multiplier
            }
            ConditionDef::Water { offset, surface_depth_multiplier, add_stone_depth } => {
                let depth = if *add_stone_depth { self.stone_above } else { 0 };
                self.water_height == i32::MIN
                    || self.block_y + depth >= self.water_height + offset + self.surface_depth * surface_depth_multiplier
            }
            ConditionDef::StoneDepth { offset, add_surface_depth, secondary_depth_range, ceiling } => {
                let stone_depth = if *ceiling { self.stone_below } else { self.stone_above };
                let surface_depth = if *add_surface_depth { self.surface_depth } else { 0 };
                let secondary = if *secondary_depth_range == 0 {
                    0
                } else {
                    map_f64(self.surface_secondary(), -1.0, 1.0, 0.0, f64::from(*secondary_depth_range)) as i32
                };
                stone_depth <= 1 + offset + surface_depth + secondary
            }
            ConditionDef::Not(inner) => !self.test(*inner),
            ConditionDef::Hole => self.surface_depth <= 0,
            ConditionDef::Temperature => {
                let position = [self.block_x, self.block_y, self.block_z];
                !warm_enough_to_rain(self.biome(), position, self.system.sea_level)
            }
            ConditionDef::Steep => self.gradient_x <= -4 || self.gradient_z >= 4,
            ConditionDef::AbovePreliminarySurface => self.block_y >= self.min_surface_level(),
        }
    }
}
