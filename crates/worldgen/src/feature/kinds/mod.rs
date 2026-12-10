pub mod bonus_chest;
mod columns;
mod coral;
mod crevasse;
mod disk;
pub mod end;
mod freeze;
mod fungus;
mod geode;
mod ground;
mod ice;
mod iceberg;
mod lake;
mod large_speleothem;
mod magma;
mod monster_room;
pub(crate) mod mossy_carpet;
pub(crate) mod multiface;
mod mushroom;
mod nether;
mod ore;
pub mod sculk;
mod patch;
mod piles;
mod podium;
mod speleothem;
mod spring;
mod templates;
mod vegetation;

use crate::feature::defs::{FeatureDef, FeatureId, feature_def};
use sculk::SculkLevel;
use crate::template::TemplateLevel;
use crate::feature::random::WorldgenRandom;
use crate::feature::region::Region;
use crate::feature::tree;

pub fn place_on_any_level<L: SculkLevel + TemplateLevel>(feature: FeatureId, level: &mut L, random: &mut L::Random, origin: [i32; 3]) -> bool {
    match feature_def(feature) {
        FeatureDef::SimpleBlock { state, schedule_tick } => vegetation::simple_block(state, *schedule_tick, level, random, origin),
        FeatureDef::BlockColumn(def) => vegetation::block_column(def, level, random, origin),
        FeatureDef::RandomSelector { features, default } => vegetation::random_selector(features, *default, level, random, origin),
        FeatureDef::WeightedSelector(list) => vegetation::weighted_selector(list, level, random, origin),
        FeatureDef::SimpleSelector(features) => vegetation::simple_selector(&features.members(), level, random, origin),
        FeatureDef::BooleanSelector(when_true, when_false) => vegetation::boolean_selector(*when_true, *when_false, level, random, origin),
        FeatureDef::Sequence(features) => vegetation::sequence(&features.members(), level, random, origin),
        FeatureDef::Overlay(features) => vegetation::overlay(&features.members(), level, random, origin),
        FeatureDef::HugeMushroom(def) => mushroom::place(def, level, random, origin),
        FeatureDef::VegetationPatch(def) => patch::place_patch(def, level, random, origin),
        FeatureDef::RootSystem(def) => patch::place_root_system(def, level, random, origin),
        FeatureDef::Tree(def) => tree::place(def, level, random, origin),
        FeatureDef::HugeFungus(def) if def.planted => fungus::place(def, level, random, origin, None),
        FeatureDef::HugeFungus(def) => {
            let depth = level.gen_depth();
            fungus::place(def, level, random, origin, Some(depth))
        }
        FeatureDef::EndPodium { active } => podium::place(level, random, origin, *active),
        FeatureDef::NoOp => true,
        FeatureDef::Ore(def) => ore::place(def, level, random, origin),
        FeatureDef::ScatteredOre(def) => ore::place_scattered(def, level, random, origin),
        FeatureDef::FreezeTopLayer => freeze::place(level, random, origin),
        FeatureDef::Spring(def) => spring::place(def, level, random, origin),
        FeatureDef::Lake(def) => lake::place(def, level, random, origin),
        FeatureDef::Disk(def) => disk::place(def, level, random, origin),
        FeatureDef::UnderwaterMagma { floor_search_range, radius, probability } => {
            magma::place(level, random, origin, *floor_search_range, *radius, *probability)
        }
        FeatureDef::MonsterRoom => monster_room::place(level, random, origin),
        FeatureDef::Geode(def) => geode::place(def, level, random, origin),
        FeatureDef::MultifaceGrowth(def) => multiface::place(def, level, random, origin),
        FeatureDef::Vines => multiface::vines(level, random, origin),
        FeatureDef::Bamboo(probability) => piles::place_bamboo(*probability, level, random, origin),
        FeatureDef::BlockPile(provider) => piles::place_pile(provider, level, random, origin),
        FeatureDef::BlockBlob { state, can_place_on } => piles::place_blob(*state, can_place_on, level, random, origin),
        FeatureDef::Speleothem(def) => speleothem::place(def, level, random, origin),
        FeatureDef::SpeleothemCluster(def) => speleothem::place_cluster(def, level, random, origin),
        FeatureDef::LargeSpeleothem(def) => large_speleothem::place(def, level, random, origin),
        FeatureDef::Crevasse(def) => crevasse::place(def, level, random, origin),
        FeatureDef::SculkPatch(def) => sculk::place(def, level, random, origin),
        FeatureDef::CoralTree(placed) => coral::tree(*placed, level, random, origin),
        FeatureDef::CoralClaw(placed) => coral::claw(*placed, level, random, origin),
        FeatureDef::BlueIce => ice::blue_ice(level, random, origin),
        FeatureDef::Iceberg(state) => iceberg::place(state.get(), level, random, origin),
        FeatureDef::Spike { state, can_place_on, can_replace } => ice::spike(state.get(), can_place_on, can_replace, level, random, origin),
        FeatureDef::NeighborSpread(def) => nether::neighbor_spread(def, level, random, origin),
        FeatureDef::Pillar(def) => nether::pillar(def, level, random, origin),
        FeatureDef::PatchySquare(def) => nether::patchy_square(def, level, random, origin),
        FeatureDef::ReplaceBlobs { target, state, radius } => nether::replace_blobs(target.get(), state.get(), radius, level, random, origin),
        FeatureDef::Delta { contents, rim, size, rim_size } => nether::delta(contents.get(), rim.get(), size, rim_size, level, random, origin),
        FeatureDef::Columns(def) => columns::columns(def, level, random, origin),
        FeatureDef::EndIsland => end::island(level, random, origin),
        FeatureDef::EndPlatform => end::platform(level, random, origin),
        FeatureDef::BonusChest => bonus_chest::place(level, random, origin),
        FeatureDef::VoidStartPlatform => end::void_start_platform(level, random, origin),
        FeatureDef::ChorusPlant => end::chorus_plant(level, random, origin),
        FeatureDef::EndGateway { exit, exact } => end::gateway(level, random, origin, *exit, *exact),
        FeatureDef::EndSpike { spikes, invulnerable, beam_target } => end::spikes(spikes, (*invulnerable, *beam_target), level, random, origin),
        FeatureDef::FillLayer { height, state } => ground::fill_layer(level, random, origin, *height, state.get()),
        FeatureDef::ReplaceSingleBlock(targets) => ground::replace_single_block(targets, level, random, origin),
        FeatureDef::FallenTree(def) => tree::place_fallen(def, level, random, origin),
        FeatureDef::Template(def) => templates::place_template(def, level, random, origin),
        FeatureDef::Fossil(def) => templates::place_fossil(def, level, random, origin),
    }
}

pub fn place(feature: FeatureId, region: &mut Region, random: &mut WorldgenRandom, origin: [i32; 3]) -> bool {
    place_on_any_level(feature, region, random, origin)
}
