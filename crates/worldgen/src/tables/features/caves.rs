use calcite_registries::value::Value;

use crate::feature::defs::{
    BlockId, ClusterDef, ClusterMode, ClusterPlacement, CrevasseDef, FeatureDef, GeodeDef, LargeSpeleothemDef, PatchDef, RootSystemDef, SpeleothemDef,
};
use crate::tables::features::Features;
use crate::tables::features::blocks::{block_set, predicate, state_id, states};
use crate::tables::leak;
use crate::tables::values::{float_def, int_def};

fn block_of(value: &Value) -> BlockId {
    BlockId(state_id(value).get().block())
}

impl Features<'_, '_> {
    pub(super) fn caves(&mut self, kind: &str, body: &Value) -> Option<FeatureDef> {
        Some(match kind {
            "speleothem" => FeatureDef::Speleothem(leak::value(SpeleothemDef {
                base: block_of(body.at(0)),
                pointed: block_of(body.at(1)),
                replaceable: block_set(body.at(2)),
                taller: body.at(3).float(),
                directional: body.at(4).float(),
                radius2: body.at(5).float(),
                radius3: body.at(6).float(),
            })),
            "speleothem_cluster" => FeatureDef::SpeleothemCluster(leak::value(cluster(body))),
            "large_speleothem" => FeatureDef::LargeSpeleothem(leak::value(LargeSpeleothemDef {
                base: block_of(body.at(0)),
                replaceable: block_set(body.at(1)),
                search_range: body.at(2).int(),
                column_radius: int_def(body.at(3)),
                height_scale: float_def(body.at(4)),
                radius_ratio: body.at(5).float(),
                stalactite_bluntness: float_def(body.at(6)),
                stalagmite_bluntness: float_def(body.at(7)),
                wind_speed: float_def(body.at(8)),
                wind_radius: body.at(9).int(),
                wind_bluntness: body.at(10).float(),
            })),
            "crevasse" => FeatureDef::Crevasse(leak::value(CrevasseDef {
                max_width: body.at(0).int(),
                max_length: body.at(1).int(),
                min_footprint: body.at(2).int(),
                cursor_search_range: body.at(3).int(),
                column_search_range: body.at(4).int(),
                twistiness: body.at(5).float(),
                tapering: body.at(6).float(),
                turn_factor: body.at(7).float(),
                carve_depth: int_def(body.at(8)),
                fill_depth: int_def(body.at(9)),
                surface: self.providers.provider(body.at(10)),
                fill: self.providers.provider(body.at(11)),
                carvable: predicate(body.at(12)),
                barrier: predicate(body.at(13)),
            })),
            "vegetation_patch" | "waterlogged_vegetation_patch" => FeatureDef::VegetationPatch(leak::value(PatchDef {
                waterlogged: kind == "waterlogged_vegetation_patch",
                replaceable: block_set(body.at(0)),
                ground: self.providers.provider(body.at(1)),
                vegetation: self.placed(body.at(2)),
                ceiling: body.at(3).text() == "ceiling",
                depth: int_def(body.at(4)),
                extra_bottom: body.at(5).float(),
                vertical_range: body.at(6).int(),
                vegetation_chance: body.at(7).float(),
                xz_radius: int_def(body.at(8)),
                extra_edge: body.at(9).float(),
            })),
            "root_system" => FeatureDef::RootSystem(leak::value(self.root_system(body))),
            _ => return None,
        })
    }

    fn root_system(&mut self, body: &Value) -> RootSystemDef {
        RootSystemDef {
            tree: self.placed(body.at(0)),
            tree_space: body.at(1).int(),
            level_distance: body.at(2).int(),
            level_deviation: body.at(3).int(),
            root_radius: body.at(4).int(),
            root_replaceable: block_set(body.at(5)),
            roots: self.providers.provider(body.at(6)),
            root_attempts: body.at(7).int(),
            column_max: body.at(8).int(),
            hanging_radius: body.at(9).int(),
            hanging_span: body.at(10).int(),
            hanging: self.providers.provider(body.at(11)),
            hanging_attempts: body.at(12).int(),
            water_allowed: body.at(13).int(),
            allowed: predicate(body.at(14)),
        }
    }

    pub(super) fn geode(&mut self, body: &Value) -> GeodeDef {
        let (blocks, layers, crack) = (body.at(0), body.at(1), body.at(2));
        GeodeDef {
            providers: [0, 1, 2, 3, 4].map(|index| self.providers.provider(blocks.at(index))),
            inner_placements: states(blocks.at(5)),
            cannot_replace: block_set(blocks.at(6)),
            invalid: block_set(blocks.at(7)),
            layers: [0, 1, 2, 3].map(|index| layers.at(index).double()),
            crack_chance: crack.at(0).double(),
            crack_size: crack.at(1).double(),
            crack_point_offset: crack.at(2).int(),
            potential_placements_chance: body.at(3).double(),
            alternate_layer_chance: body.at(4).double(),
            placements_require_alternate: body.at(5).boolean(),
            outer_wall_distance: int_def(body.at(6)),
            distribution_points: int_def(body.at(7)),
            point_offset: int_def(body.at(8)),
            min_offset: body.at(9).int(),
            max_offset: body.at(10).int(),
            noise_multiplier: body.at(11).double(),
            invalid_threshold: body.at(12).int(),
        }
    }
}

fn cluster(body: &Value) -> ClusterDef {
    ClusterDef {
        base: block_of(body.at(0)),
        pointed: block_of(body.at(1)),
        replaceable: block_set(body.at(2)),
        search_range: body.at(3).int(),
        height: int_def(body.at(4)),
        radius: int_def(body.at(5)),
        max_height_diff: body.at(6).int(),
        height_deviation: body.at(7).int(),
        layer_thickness: int_def(body.at(8)),
        density: float_def(body.at(9)),
        wetness: float_def(body.at(10)),
        edge_chance: body.at(11).float(),
        edge_distance: body.at(12).int(),
        center_distance: body.at(13).int(),
        placement: cluster_placement(body.at(14)),
    }
}

fn cluster_placement(options: &Value) -> ClusterPlacement {
    ClusterPlacement {
        mode: match options.at(0).text() {
            "floor_only" => ClusterMode::FloorOnly,
            "ceiling_only" => ClusterMode::CeilingOnly,
            _ => ClusterMode::FloorAndCeiling,
        },
        set_attached: options.at(1).text() == "set_attached",
        allow_water: options.at(2).boolean(),
    }
}
