use std::collections::BTreeMap;
use std::sync::LazyLock;

use serde::Deserialize;
use calcite_data::{entity_type_id, entity_types, mob_category, spawn_type};

const BUILT_IN: &str = include_str!("../../../data/spawning.toml");

#[derive(Deserialize)]
#[serde(rename_all = "kebab-case", deny_unknown_fields)]
struct File {
    natural: Natural,
    generation: Generation,
    custom: Custom,
    slime: Slime,
    light: Light,
    rules: BTreeMap<String, RuleFile>,
}

#[derive(Deserialize)]
#[serde(rename_all = "kebab-case", deny_unknown_fields)]
pub struct Natural {
    pub min_player_distance_sqr: f64,
    pub min_spawn_point_distance: f64,
    pub cap_chunk_area: i32,
    pub spawn_block_distance_sqr: f64,
    pub persistent_period: i64,
    pub packs: i32,
    pub pack_spread: i32,
    pub reduced_water_ambient_chance: f32,
    pub max_cluster_size: i32,
}

#[derive(Deserialize)]
#[serde(rename_all = "kebab-case", deny_unknown_fields)]
pub struct Generation {
    category: String,
    pub attempts: i32,
    pub walk_spread: i32,
    #[serde(skip)]
    category_index: usize,
}

impl Generation {
    pub fn category(&self) -> usize {
        self.category_index
    }
}

#[derive(Deserialize)]
#[serde(rename_all = "kebab-case", deny_unknown_fields)]
pub struct Custom {
    pub ticks_per_second: i32,
    pub full_sky: i32,
    pub village_sections: i32,
    pub loaded_reach: i32,
    pub phantom: String,
    pub phantom_delay: i32,
    pub phantom_darkness: i32,
    pub phantom_difficulty_roll: f32,
    pub phantom_rest_ticks: i32,
    pub phantom_height: i32,
    pub phantom_height_spread: i32,
    pub phantom_reach: i32,
    pub pillager: String,
    pub patrol_delay: i32,
    pub patrol_delay_spread: i32,
    pub patrol_one_in: i32,
    pub patrol_distance: i32,
    pub patrol_spread: i32,
    pub cat: String,
    pub cat_delay: i32,
    pub cat_distance: i32,
    pub cat_distance_spread: i32,
    pub cat_village_radius: i32,
    pub cat_village_homes: usize,
    pub cat_village_cats: usize,
    pub cat_hut_radius: i32,
    pub cat_search_height: i32,
    pub cat_huts: String,
    pub trader_tick_delay: i32,
    pub trader_spawn_delay: i32,
    pub trader_chance_step: i32,
    pub trader_min_chance: i32,
    pub trader_max_chance: i32,
    pub trader_chance_roll: i32,
    pub trader_spawn_one_in: i32,
    pub trader_meeting_poi: String,
    pub trader_radius: i32,
    pub trader_position_attempts: i32,
    pub trader_space_width: i32,
    pub trader_space_height: i32,
    pub trader_excluded_biomes: String,
    pub trader_llamas: i32,
    pub trader_llama_radius: i32,
    pub trader_despawn_delay: i32,
    pub trader_home_radius: i32,
    pub siege_marker: String,
    pub siege_one_in: i32,
    pub siege_zombie: String,
    pub siege_excluded_biomes: String,
    pub siege_setup_attempts: i32,
    pub siege_radius: f32,
    pub siege_zombies: i32,
    pub siege_spawn_delay: i32,
    pub siege_spot_attempts: i32,
    pub siege_spot_spread: i32,
}

#[derive(Deserialize)]
#[serde(rename_all = "kebab-case", deny_unknown_fields)]
pub struct Slime {
    pub surface_min_y: i32,
    pub surface_max_y: i32,
    pub surface_light_roll: i32,
    pub chunk_one_in: i32,
    pub chunk_max_y: i32,
    pub x_square: i32,
    pub x_factor: i32,
    pub z_square: i64,
    pub z_factor: i32,
    pub salt: i64,
}

#[derive(Deserialize)]
#[serde(rename_all = "kebab-case", deny_unknown_fields)]
pub struct Light {
    pub animal_min_brightness: i32,
    pub sky_roll: i32,
    pub thunder_darkening: i32,
    pub patrol_max_block_light: i32,
}

#[derive(Deserialize, Clone, Copy, PartialEq, Eq, Debug)]
#[serde(rename_all = "kebab-case")]
pub enum RuleKind {
    Always,
    Mob,
    Animal,
    BrightOn,
    SkeletonHorse,
    BelowTag,
    Monster,
    AnyLightMonster,
    SurfaceMonster,
    NotPeaceful,
    NotOnWart,
    ZombifiedPiglin,
    Patrolling,
    LonePest,
    Ghast,
    Chance,
    Bat,
    SurfaceWater,
    TropicalFish,
    GlowSquid,
    Drowned,
    Guardian,
    PolarBear,
    Turtle,
    ColdVariant,
    Strider,
    Slime,
}

#[derive(Deserialize)]
#[serde(rename_all = "kebab-case", deny_unknown_fields)]
struct RuleFile {
    rule: RuleKind,
    #[serde(default)]
    tag: Option<String>,
    #[serde(default)]
    depth: i32,
    #[serde(default)]
    min_depth: i32,
    #[serde(default)]
    one_in: i32,
}

#[derive(Clone, Debug)]
pub struct Rule {
    pub kind: RuleKind,
    pub tag: String,
    pub depth: i32,
    pub min_depth: i32,
    pub one_in: i32,
}

pub struct Tuning {
    pub natural: Natural,
    pub generation: Generation,
    pub custom: Custom,
    pub slime: Slime,
    pub light: Light,
    rules: Vec<Option<Rule>>,
}

impl Tuning {
    pub fn rule(&self, entity_type: usize) -> Option<&Rule> {
        self.rules.get(entity_type).and_then(Option::as_ref)
    }
}

fn parse(text: &str) -> Result<Tuning, String> {
    let mut file: File = toml::from_str(text).map_err(|error| error.to_string())?;
    file.generation.category_index =
        mob_category(&file.generation.category).ok_or_else(|| format!("{} is not a mob category", file.generation.category))?;
    let mut rules = vec![None; entity_types().len()];
    for (name, rule) in file.rules {
        let kind = entity_type_id(&name).ok_or_else(|| format!("{name} is not an entity type"))?;
        if !spawn_type(kind).registered {
            return Err(format!("{name} has a spawn rule but no spawn placement"));
        }
        let needs_tag = matches!(rule.rule, RuleKind::Animal | RuleKind::BrightOn | RuleKind::SkeletonHorse | RuleKind::BelowTag);
        if needs_tag != rule.tag.is_some() {
            return Err(format!("{name}'s rule {:?} takes a tag only when it tests the block below", rule.rule));
        }
        rules[kind] = Some(Rule {
            kind: rule.rule,
            tag: rule.tag.unwrap_or_default(),
            depth: rule.depth,
            min_depth: rule.min_depth,
            one_in: rule.one_in,
        });
    }
    if let Some(missing) = (0..entity_types().len()).find(|&kind| spawn_type(kind).registered && rules[kind].is_none()) {
        return Err(format!("{} has a spawn placement but no spawn rule", entity_types()[missing].name));
    }
    Ok(Tuning {
        natural: file.natural,
        generation: file.generation,
        custom: file.custom,
        slime: file.slime,
        light: file.light,
        rules,
    })
}

pub fn check() -> Result<(), String> {
    parse(BUILT_IN).map(|_| ()).map_err(|error| format!("data/spawning.toml: {error}"))
}

pub fn tuning() -> &'static Tuning {
    static TUNING: LazyLock<Tuning> = LazyLock::new(|| parse(BUILT_IN).expect("data/spawning.toml was checked at startup"));
    &TUNING
}
