use std::collections::BTreeMap;
use std::sync::OnceLock;

use serde::Deserialize;
use calcite_data::Block;

use crate::path_type::{PATH_TYPE_COUNT, PathType};

const FILE: &str = include_str!("../data/pathfinding.toml");

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct TuningFile {
    malus: BTreeMap<String, f32>,
    tagged: BTreeMap<String, String>,
    blocks: BlockNames,
    fluids: FluidNames,
    finder: FinderTuning,
    walk: WalkTuning,
    swim: SwimTuning,
    fly: FlyTuning,
    amphibious: AmphibiousTuning,
    creaking: CreakingTuning,
    cache: CacheTuning,
    navigation: NavigationTuning,
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
pub struct BlockNames {
    pub burning_tags: Vec<String>,
    pub burning_blocks: Vec<String>,
    pub campfire_tags: Vec<String>,
    pub fence_tags: Vec<String>,
    pub cauldron_tags: Vec<String>,
    pub water: String,
    pub lava: String,
    pub frog_prefer_jump_to_tags: Vec<String>,
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
pub struct CreakingTuning {
    pub max_home_distance_sqr: f64,
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
pub struct FluidNames {
    pub water: String,
    pub lava: String,
    pub floatable: String,
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
pub struct FinderTuning {
    pub heuristic_weight: f32,
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
pub struct WalkTuning {
    pub jump_height: f64,
    pub post_gap_width: f64,
    pub wide_width: f32,
    pub jump_floor_clearance: f64,
    pub jump_head_clearance: f64,
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
pub struct SwimTuning {
    pub dry_breach_malus: f32,
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
pub struct FlyTuning {
    pub walkable_malus: f32,
    pub small_mob_size: f32,
    pub start_box_size: f32,
    pub start_candidates: u32,
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
pub struct AmphibiousTuning {
    pub water_malus: f32,
    pub walkable_malus: f32,
    pub water_border_malus: f32,
    pub shallow_depth: i32,
    pub deep_water_malus: f32,
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
pub struct CacheTuning {
    pub size: usize,
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
pub struct NavigationTuning {
    pub recompute_cooldown: i64,
    pub stuck_check_interval: i32,
    pub stuck_distance_factor: f32,
    pub required_path_length: f32,
    pub nodes_per_block: i32,
    pub position_radius: i32,
    pub entity_radius: i32,
    pub waypoint_distance: f32,
    pub waypoint_width: f32,
    pub vertical_waypoint_distance: f32,
    pub water_vertical_waypoint_distance: f32,
    pub corner_distance: f64,
    pub corner_block_distance: f64,
    pub ticks_per_second: f64,
    pub timeout_factor: f64,
    pub surface_search_steps: i32,
}

pub struct Tuning {
    pub malus: [f32; PATH_TYPE_COUNT],
    pub tagged: Vec<(PathType, String)>,
    pub blocks: BlockNames,
    pub fluids: FluidNames,
    pub finder: FinderTuning,
    pub walk: WalkTuning,
    pub swim: SwimTuning,
    pub fly: FlyTuning,
    pub amphibious: AmphibiousTuning,
    pub creaking: CreakingTuning,
    pub cache: CacheTuning,
    pub navigation: NavigationTuning,
}

pub fn tuning() -> &'static Tuning {
    static LOADED: OnceLock<Tuning> = OnceLock::new();
    LOADED.get_or_init(load)
}

fn load() -> Tuning {
    let file: TuningFile =
        toml::from_str(FILE).unwrap_or_else(|error| panic!("data/pathfinding.toml is invalid: {error}"));
    let mut malus = [0.0; PATH_TYPE_COUNT];
    for path_type in PathType::ALL {
        malus[path_type as usize] = *file
            .malus
            .get(path_type.name())
            .unwrap_or_else(|| panic!("data/pathfinding.toml has no malus for {}", path_type.name()));
    }
    for name in file.malus.keys() {
        assert!(PathType::from_name(name).is_some(), "data/pathfinding.toml gives a malus to the unknown path type {name}");
    }
    let tagged = PathType::ALL.into_iter().filter_map(|path_type| file.tagged.get(path_type.name()).map(|tag| (path_type, tag.clone()))).collect::<Vec<_>>();
    for name in file.tagged.keys() {
        assert!(PathType::from_name(name).is_some(), "data/pathfinding.toml tags the unknown path type {name}");
    }
    check_blocks(&file.blocks);
    assert!(
        file.cache.size.is_power_of_two() && file.cache.size > PATH_TYPE_COUNT,
        "data/pathfinding.toml needs a power of two cache size above the path type count"
    );
    assert!(file.fly.start_candidates > 0, "data/pathfinding.toml needs at least one fly start candidate");
    Tuning {
        malus,
        tagged,
        blocks: file.blocks,
        fluids: file.fluids,
        finder: file.finder,
        walk: file.walk,
        swim: file.swim,
        fly: file.fly,
        amphibious: file.amphibious,
        creaking: file.creaking,
        cache: file.cache,
        navigation: file.navigation,
    }
}

fn check_blocks(names: &BlockNames) {
    for name in names.burning_blocks.iter().chain([&names.water, &names.lava]) {
        assert!(Block::from_name(name).is_some(), "data/pathfinding.toml names the unknown block {name}");
    }
}
