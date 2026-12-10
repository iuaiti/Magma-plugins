use calcite_registries::codecs::features::FEATURE_DIRECT;
use calcite_registries::value::Value;

use crate::feature::defs::{
    BlockColumnDef, DiskDef, FeatureDef, LakeDef, MultifaceDef, MushroomDef, OreDef, PlacedId, Replacement, SculkPatchDef, SpikeDef, SpringDef,
};
use crate::feature::traits::FluidKind;
use crate::tables::features::Features;
use crate::tables::features::blocks::{block, block_set, direction, offset, predicate, rule_test, state_id};
use crate::tables::leak;
use crate::tables::values::int_def;

impl Features<'_, '_> {
    pub(super) fn feature_body(&mut self, value: &Value) -> FeatureDef {
        let (index, body) = value.case();
        let kind = FEATURE_DIRECT.case_name(index);
        let kind = kind.strip_prefix("minecraft:").unwrap_or(kind);
        self.selector(kind, body)
            .or_else(|| self.plants(kind, body))
            .or_else(|| self.caves(kind, body))
            .or_else(|| self.nether(kind, body))
            .or_else(|| self.templates(kind, body))
            .unwrap_or_else(|| self.ground(kind, body))
    }

    fn selector(&mut self, kind: &str, body: &Value) -> Option<FeatureDef> {
        Some(match kind {
            "random_selector" => FeatureDef::RandomSelector {
                features: leak::slice(body.at(0).items().iter().map(|entry| (self.placed(entry.at(0)), entry.at(1).float())).collect()),
                default: self.placed(body.at(1)),
            },
            "weighted_random_selector" => {
                let entries: Vec<(PlacedId, i32)> = body.at(0).items().iter().map(|entry| (self.placed(entry.at(0)), entry.at(1).int())).collect();
                let total = entries.iter().map(|(_, weight)| weight).sum();
                FeatureDef::WeightedSelector(crate::feature::defs::Weighted { entries: leak::slice(entries), total })
            }
            "simple_random_selector" => FeatureDef::SimpleSelector(self.placed_set(body.at(0))),
            "sequence" => FeatureDef::Sequence(self.placed_set(body.at(0))),
            "overlay" => FeatureDef::Overlay(self.placed_set(body.at(0))),
            "random_boolean_selector" => FeatureDef::BooleanSelector(self.placed(body.at(0)), self.placed(body.at(1))),
            "coral_tree" => FeatureDef::CoralTree(self.placed(body.at(0))),
            "coral_claw" => FeatureDef::CoralClaw(self.placed(body.at(0))),
            "no_op" => FeatureDef::NoOp,
            _ => return None,
        })
    }

    fn plants(&mut self, kind: &str, body: &Value) -> Option<FeatureDef> {
        Some(match kind {
            "simple_block" => FeatureDef::SimpleBlock { state: self.providers.provider(body.at(0)), schedule_tick: body.at(1).boolean() },
            "block_column" => FeatureDef::BlockColumn(leak::value(BlockColumnDef {
                layers: leak::slice(body.at(0).items().iter().map(|layer| (int_def(layer.at(0)), self.providers.provider(layer.at(1)))).collect()),
                direction: direction(body.at(1)),
                allowed: predicate(body.at(2)),
                prioritize_tip: body.at(3).boolean(),
            })),
            "multiface_growth" => FeatureDef::MultifaceGrowth(leak::value(MultifaceDef {
                block: block(body.at(0).text()),
                sculk: body.at(0).text() == "minecraft:sculk_vein",
                search_range: body.at(1).int(),
                floor: body.at(2).boolean(),
                ceiling: body.at(3).boolean(),
                wall: body.at(4).boolean(),
                spread_chance: body.at(5).float(),
                placed_on: block_set(body.at(6)),
            })),
            "vines" => FeatureDef::Vines,
            "bamboo" => FeatureDef::Bamboo(body.at(0).float()),
            "huge_brown_mushroom" | "huge_red_mushroom" => FeatureDef::HugeMushroom(leak::value(MushroomDef {
                red: kind == "huge_red_mushroom",
                cap: self.providers.provider(body.at(0)),
                stem: self.providers.provider(body.at(1)),
                radius: body.at(2).int(),
                can_place_on: predicate(body.at(3)),
            })),
            "block_pile" => FeatureDef::BlockPile(self.providers.provider(body.at(0))),
            "block_blob" => FeatureDef::BlockBlob { state: state_id(body.at(0)), can_place_on: predicate(body.at(1)) },
            "tree" => FeatureDef::Tree(leak::value(self.tree(body))),
            "fallen_tree" => FeatureDef::FallenTree(leak::value(self.fallen_tree(body))),
            _ => return None,
        })
    }

    fn ground(&mut self, kind: &str, body: &Value) -> FeatureDef {
        match kind {
            "ore" => FeatureDef::Ore(ore(body)),
            "scattered_ore" => FeatureDef::ScatteredOre(ore(body)),
            "replace_single_block" => FeatureDef::ReplaceSingleBlock(replacements(body.at(0))),
            "freeze_top_layer" => FeatureDef::FreezeTopLayer,
            "spring_feature" => FeatureDef::Spring(spring(body)),
            "lake" => FeatureDef::Lake(leak::value(LakeDef {
                fluid: self.providers.provider(body.at(0)),
                barrier: self.providers.provider(body.at(1)),
                can_place: predicate(body.at(2)),
                can_replace: predicate(body.at(3)),
                can_replace_with_barrier: predicate(body.at(4)),
            })),
            "disk" => FeatureDef::Disk(DiskDef {
                state: self.providers.provider(body.at(0)),
                target: predicate(body.at(1)),
                radius: int_def(body.at(2)),
                half_height: body.at(3).int(),
            }),
            "underwater_magma" => FeatureDef::UnderwaterMagma { floor_search_range: body.at(0).int(), radius: body.at(1).int(), probability: body.at(2).float() },
            "monster_room" => FeatureDef::MonsterRoom,
            "geode" => FeatureDef::Geode(leak::value(self.geode(body))),
            "sculk_patch" => FeatureDef::SculkPatch(SculkPatchDef {
                charge_count: body.at(0).int(),
                amount_per_charge: body.at(1).int(),
                spread_attempts: body.at(2).int(),
                growth_rounds: body.at(3).int(),
                spread_rounds: body.at(4).int(),
            }),
            "fill_layer" => FeatureDef::FillLayer { height: body.at(0).int(), state: state_id(body.at(1)) },
            "blue_ice" => FeatureDef::BlueIce,
            "iceberg" => FeatureDef::Iceberg(state_id(body.at(0))),
            "spike" => FeatureDef::Spike { state: state_id(body.at(0)), can_place_on: predicate(body.at(1)), can_replace: predicate(body.at(2)) },
            _ => self.end(kind, body),
        }
    }

    fn end(&mut self, kind: &str, body: &Value) -> FeatureDef {
        match kind {
            "end_island" => FeatureDef::EndIsland,
            "end_platform" => FeatureDef::EndPlatform,
            "void_start_platform" => FeatureDef::VoidStartPlatform,
            "chorus_plant" => FeatureDef::ChorusPlant,
            "end_gateway" => FeatureDef::EndGateway { exit: body.field(0).map(offset), exact: body.at(1).boolean() },
            "end_podium" => FeatureDef::EndPodium { active: body.at(0).boolean() },
            "end_spike" => FeatureDef::EndSpike {
                spikes: leak::slice(body.at(0).items().iter().map(spike).collect()),
                invulnerable: body.at(1).boolean(),
                beam_target: body.field(2).map(offset),
            },
            _ => FeatureDef::BonusChest,
        }
    }
}

fn replacements(value: &Value) -> &'static [Replacement] {
    leak::slice(value.items().iter().map(|entry| Replacement { target: rule_test(entry.at(0)), state: state_id(entry.at(1)) }).collect())
}

fn ore(body: &Value) -> OreDef {
    OreDef { targets: replacements(body.at(0)), size: body.at(1).int(), discard_chance: body.at(2).float() }
}

fn spring(body: &Value) -> SpringDef {
    let fluid = body.at(0);
    let kind = match fluid.at(0).text() {
        "minecraft:water" => FluidKind::Water,
        "minecraft:lava" => FluidKind::Lava,
        _ => FluidKind::Empty,
    };
    SpringDef {
        fluid: kind,
        source: fluid.at(1).boolean(),
        amount: fluid.at(2).int(),
        requires_block_below: body.at(1).boolean(),
        rock_count: body.at(2).int(),
        hole_count: body.at(3).int(),
        valid: block_set(body.at(4)),
    }
}

fn spike(value: &Value) -> SpikeDef {
    SpikeDef { x: value.at(0).int(), z: value.at(1).int(), radius: value.at(2).int(), height: value.at(3).int(), guarded: value.at(4).boolean() }
}
