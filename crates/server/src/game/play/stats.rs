use std::path::{Path, PathBuf};
use std::sync::LazyLock;

use calcite_world::{StatKey, load_stats, locate_stats, save_stats, stat_types, stat_values};

use super::stat_counter::StatCounter;
use super::super::scoreboard::stat_criteria;
use crate::log;

const CUSTOM_TYPE: &str = "minecraft:custom";
const CENTIMETERS_PER_BLOCK: f32 = 100.0;
const SPRINT_EXHAUSTION: f32 = 0.1;
const WALK_EXHAUSTION: f32 = 0.0;
const SWIM_EXHAUSTION: f32 = 0.01;
const EXHAUSTION_PER_CENTIMETER: f32 = 0.01;
const MIN_FLY_CENTIMETERS: i32 = 25;

#[derive(Clone, Copy)]
pub enum Custom {
    LeaveGame,
    PlayTime,
    TotalWorldTime,
    TimeSinceDeath,
    TimeSinceRest,
    SneakTime,
    WalkOneCm,
    CrouchOneCm,
    SprintOneCm,
    FlyOneCm,
    AviateOneCm,
    Jump,
    DamageTaken,
    DamageAbsorbed,
    DamageResisted,
    Deaths,
    PlayerKills,
    FallOneCm,
    MobKills,
    DamageDealt,
    AnimalsBred,
    DamageDealtResisted,
    SwimOneCm,
    WalkUnderWaterOneCm,
    WalkOnWaterOneCm,
    ClimbOneCm,
    PigOneCm,
    DamageBlockedByShield,
    BoatOneCm,
    MinecartOneCm,
    DamageDealtAbsorbed,
    HorseOneCm,
    StriderOneCm,
    HappyGhastOneCm,
    NautilusOneCm,
}

const CUSTOM_COUNT: usize = 35;

const CUSTOM_NAMES: [&str; CUSTOM_COUNT] = [
    "minecraft:leave_game",
    "minecraft:play_time",
    "minecraft:total_world_time",
    "minecraft:time_since_death",
    "minecraft:time_since_rest",
    "minecraft:sneak_time",
    "minecraft:walk_one_cm",
    "minecraft:crouch_one_cm",
    "minecraft:sprint_one_cm",
    "minecraft:fly_one_cm",
    "minecraft:aviate_one_cm",
    "minecraft:jump",
    "minecraft:damage_taken",
    "minecraft:damage_absorbed",
    "minecraft:damage_resisted",
    "minecraft:deaths",
    "minecraft:player_kills",
    "minecraft:fall_one_cm",
    "minecraft:mob_kills",
    "minecraft:damage_dealt",
    "minecraft:animals_bred",
    "minecraft:damage_dealt_resisted",
    "minecraft:swim_one_cm",
    "minecraft:walk_under_water_one_cm",
    "minecraft:walk_on_water_one_cm",
    "minecraft:climb_one_cm",
    "minecraft:pig_one_cm",
    "minecraft:damage_blocked_by_shield",
    "minecraft:boat_one_cm",
    "minecraft:minecart_one_cm",
    "minecraft:damage_dealt_absorbed",
    "minecraft:horse_one_cm",
    "minecraft:strider_one_cm",
    "minecraft:happy_ghast_one_cm",
    "minecraft:nautilus_one_cm",
];

static CUSTOM_CRITERIA: LazyLock<[String; CUSTOM_COUNT]> = LazyLock::new(|| CUSTOM_NAMES.map(|name| stat_criteria(CUSTOM_TYPE, name)));

pub fn custom_criteria(stat: Custom) -> &'static str {
    &CUSTOM_CRITERIA[stat as usize]
}

/// WIT `custom-statistic` order (pumpkin v0.1), used to resolve plugin stat ids.
const WIT_CUSTOM_NAMES: [&str; 78] = [
    "minecraft:leave_game",
    "minecraft:play_time",
    "minecraft:total_world_time",
    "minecraft:time_since_death",
    "minecraft:time_since_rest",
    "minecraft:sneak_time",
    "minecraft:walk_one_cm",
    "minecraft:crouch_one_cm",
    "minecraft:sprint_one_cm",
    "minecraft:walk_on_water_one_cm",
    "minecraft:fall_one_cm",
    "minecraft:climb_one_cm",
    "minecraft:fly_one_cm",
    "minecraft:walk_under_water_one_cm",
    "minecraft:minecart_one_cm",
    "minecraft:boat_one_cm",
    "minecraft:pig_one_cm",
    "minecraft:happy_ghast_one_cm",
    "minecraft:horse_one_cm",
    "minecraft:aviate_one_cm",
    "minecraft:swim_one_cm",
    "minecraft:strider_one_cm",
    "minecraft:nautilus_one_cm",
    "minecraft:jump",
    "minecraft:drop",
    "minecraft:damage_dealt",
    "minecraft:damage_dealt_absorbed",
    "minecraft:damage_dealt_resisted",
    "minecraft:damage_taken",
    "minecraft:damage_blocked_by_shield",
    "minecraft:damage_absorbed",
    "minecraft:damage_resisted",
    "minecraft:deaths",
    "minecraft:mob_kills",
    "minecraft:animals_bred",
    "minecraft:player_kills",
    "minecraft:fish_caught",
    "minecraft:talked_to_villager",
    "minecraft:traded_with_villager",
    "minecraft:eat_cake_slice",
    "minecraft:fill_cauldron",
    "minecraft:use_cauldron",
    "minecraft:clean_armor",
    "minecraft:clean_banner",
    "minecraft:clean_shulker_box",
    "minecraft:interact_with_brewingstand",
    "minecraft:interact_with_beacon",
    "minecraft:inspect_dropper",
    "minecraft:inspect_hopper",
    "minecraft:inspect_dispenser",
    "minecraft:play_noteblock",
    "minecraft:tune_noteblock",
    "minecraft:pot_flower",
    "minecraft:trigger_trapped_chest",
    "minecraft:open_enderchest",
    "minecraft:enchant_item",
    "minecraft:play_record",
    "minecraft:interact_with_furnace",
    "minecraft:interact_with_crafting_table",
    "minecraft:open_chest",
    "minecraft:sleep_in_bed",
    "minecraft:sleep_in_straw_bed",
    "minecraft:open_shulker_box",
    "minecraft:open_barrel",
    "minecraft:interact_with_blast_furnace",
    "minecraft:interact_with_smoker",
    "minecraft:interact_with_lectern",
    "minecraft:interact_with_campfire",
    "minecraft:interact_with_cartography_table",
    "minecraft:interact_with_loom",
    "minecraft:interact_with_stonecutter",
    "minecraft:bell_ring",
    "minecraft:raid_trigger",
    "minecraft:raid_win",
    "minecraft:interact_with_anvil",
    "minecraft:interact_with_grindstone",
    "minecraft:target_hit",
    "minecraft:interact_with_smithing_table",
];

pub fn custom_key_by_wit_id(id: usize) -> Option<StatKey> {
    let name = *WIT_CUSTOM_NAMES.get(id)?;
    let kind = stat_types().id_of(CUSTOM_TYPE)?;
    let value = stat_values(kind).id_of(name)?;
    Some(StatKey { kind, value })
}

static CUSTOM_KEYS: LazyLock<[StatKey; CUSTOM_COUNT]> = LazyLock::new(|| {
    let kind = stat_types()
        .id_of(CUSTOM_TYPE)
        .expect("the custom stat type exists");
    CUSTOM_NAMES.map(|name| StatKey {
        kind,
        value: stat_values(kind)
            .id_of(name)
            .expect("vanilla custom stats exist"),
    })
});

pub struct Stats {
    path: PathBuf,
    counter: StatCounter,
}

impl Stats {
    pub fn load(world: &Path, uuid: &str, name: &str) -> Stats {
        let path = match locate_stats(world, uuid, name) {
            Ok(path) => path,
            Err((by_name, by_uuid)) => {
                log::warn(&format!(
                    "Failed to copy file {name}.json to {}",
                    by_uuid.display()
                ));
                by_name
            }
        };
        let mut counter = StatCounter::default();
        match load_stats(&path) {
            Ok(file) => {
                if let Some(problem) = &file.problem {
                    log::error(&format!("Failed to parse statistics for {}: {problem}", path.display()));
                }
                counter.load(&file.stats);
            }
            Err(error) => log::error(&error.to_string()),
        }
        Stats { path, counter }
    }

    pub fn award(&mut self, stat: Custom, count: i32) {
        self.add(CUSTOM_KEYS[stat as usize], count);
    }

    pub fn award_named(&mut self, kind: &str, value: &str, count: i32) {
        let kind = stat_types().id_of(kind).expect("vanilla stat types exist");
        let value = stat_values(kind).id_of(value).expect("stat values come from vanilla registries");
        self.add(StatKey { kind, value }, count);
    }

    fn add(&mut self, key: StatKey, count: i32) {
        let value = (i64::from(self.counter.get(key)) + i64::from(count)).min(i64::from(i32::MAX)) as i32;
        self.counter.set(key, value);
    }

    pub fn value(&self, key: StatKey) -> i32 {
        self.counter.get(key)
    }

    pub fn set_value(&mut self, key: StatKey, value: i32) {
        self.counter.set(key, value);
    }

    pub fn custom(&self, stat: Custom) -> i32 {
        self.counter.get(CUSTOM_KEYS[stat as usize])
    }

    pub fn reset(&mut self, stat: Custom) {
        self.counter.set(CUSTOM_KEYS[stat as usize], 0);
    }

    pub fn mark_all_dirty(&mut self) {
        self.counter.mark_all_dirty();
    }

    pub fn award_packet(&mut self) -> Vec<u8> {
        calcite_protocol::play::award_stats(&self.counter.take_dirty())
    }

    pub fn save(&self) {
        let stats = self.counter.entries();
        if let Err(error) = save_stats(&self.path, &stats) {
            log::error(&format!(
                "Couldn't save stats to {}\n{error}",
                self.path.display()
            ));
        }
    }
}

pub struct Gait {
    pub on_ground: bool,
    pub sprinting: bool,
    pub crouching: bool,
    pub fall_flying: bool,
    pub swimming: bool,
    pub eyes_in_water: bool,
    pub in_water: bool,
    pub climbing: bool,
}

pub fn movement_stat([dx, dy, dz]: [f64; 3], gait: &Gait) -> Option<(Custom, i32, Option<f32>)> {
    if dx == 0.0 && dy == 0.0 && dz == 0.0 {
        return None;
    }
    let horizontal = centimeters(dx * dx + dz * dz);
    let full = centimeters(dx * dx + dy * dy + dz * dz);
    let swum = |stat: Custom, distance: i32| (distance > 0).then_some((stat, distance, Some(SWIM_EXHAUSTION * distance as f32 * EXHAUSTION_PER_CENTIMETER)));
    if gait.swimming {
        return swum(Custom::SwimOneCm, full);
    }
    if gait.eyes_in_water {
        return swum(Custom::WalkUnderWaterOneCm, full);
    }
    if gait.in_water {
        return swum(Custom::WalkOnWaterOneCm, horizontal);
    }
    if gait.climbing {
        return (dy > 0.0).then(|| (Custom::ClimbOneCm, (dy * f64::from(CENTIMETERS_PER_BLOCK)).round() as i32, None));
    }
    if gait.on_ground {
        if horizontal <= 0 {
            return None;
        }
        let (stat, rate) = if gait.sprinting {
            (Custom::SprintOneCm, SPRINT_EXHAUSTION)
        } else if gait.crouching {
            (Custom::CrouchOneCm, WALK_EXHAUSTION)
        } else {
            (Custom::WalkOneCm, WALK_EXHAUSTION)
        };
        let exhaustion = rate * horizontal as f32 * EXHAUSTION_PER_CENTIMETER;
        return Some((stat, horizontal, Some(exhaustion)));
    }
    if gait.fall_flying {
        return Some((Custom::AviateOneCm, full, None));
    }
    (horizontal > MIN_FLY_CENTIMETERS).then_some((Custom::FlyOneCm, horizontal, None))
}

fn centimeters(squared: f64) -> i32 {
    (squared.sqrt() as f32 * CENTIMETERS_PER_BLOCK).round() as i32
}
