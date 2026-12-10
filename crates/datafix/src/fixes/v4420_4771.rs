use calcite_nbt::{Compound, Tag};

use crate::fix::{Cx, FixFn};
use crate::fixes::shared::{fix_component, remove_feature_flags, rename_advancements, rename_blocks, rename_items, renamer};
use crate::layout::Ty;
use crate::raw::restore;
use crate::read::reread;
use crate::tables::{GAME_RULE_RENAMES, RuleValue, STONECUTTER_ADVANCEMENTS, STONECUTTER_RECIPES};
use crate::tag::{
    as_string, boolean, compound, get, get_mut, list_of, number_bool, number_float, number_int, number_long, remove, rename_and_fix, rename_field, set, string, text,
    update,
};

pub fn register(out: &mut Vec<(u32, FixFn)>) {
    out.push((44200, |cx| {
        cx.entity("minecraft:area_effect_cloud", |cloud| {
            if let Some(particle) = get(cloud, "Particle").cloned() {
                set(cloud, "custom_particle", particle);
                restore(cloud, "Particle");
            }
        });
    }));
    out.push((44240, |cx| remove_feature_flags(cx, &["minecraft:locator_bar"])));
    out.push((44240, |cx| cx.each(Ty::Player, locator_bar_style)));
    out.push((44240, |cx| cx.each(Ty::Entity, locator_bar_style)));
    out.push((45350, |cx| {
        cx.entity("minecraft:copper_golem", |golem| {
            update(golem, "weather_state", |state| {
                string(match number_int(Some(&state), 0) {
                    1 => "exposed",
                    2 => "weathered",
                    3 => "oxidized",
                    _ => "unaffected",
                })
            });
        });
    }));
    out.push((45370, |cx| {
        cx.each(Ty::Chunk, |chunk| {
            remove(chunk, "isLightOn");
            if let Some(Tag::List(sections)) = get_mut(chunk, "sections") {
                for section in sections {
                    remove(section, "BlockLight");
                    remove(section, "SkyLight");
                }
            }
        });
    }));
    out.push((45410, |cx| rename_blocks(cx, renamer(&[("minecraft:chain", "minecraft:iron_chain")]))));
    out.push((45410, |cx| rename_items(cx, renamer(&[("minecraft:chain", "minecraft:iron_chain")]))));
    out.push((45440, |cx| cx.each(Ty::Level, world_border)));
    out.push((45480, |cx| cx.each(Ty::Level, world_spawn)));
    out.push((45480, |cx| {
        cx.each(Ty::Player, |player| {
            if let Some(respawn) = get_mut(player, "respawn") {
                let dimension = as_string(get(respawn, "dimension"), "minecraft:overworld");
                set(respawn, "dimension", Tag::String(dimension));
                let yaw = number_float(get(respawn, "angle"), 0.0);
                set(respawn, "yaw", Tag::Float(yaw));
                set(respawn, "pitch", Tag::Float(0.0));
                remove(respawn, "angle");
            }
        });
    }));
    out.push((46490, |cx| {
        fix_component(cx, "minecraft:consumable", "minecraft:consumable", |mut consumable| {
            update(&mut consumable, "animation", |animation| if text(Some(&animation)) == Some("spear") { string("trident") } else { animation });
            Some(consumable)
        });
    }));
    out.push((46570, |cx| {
        cx.each(Ty::SavedWorldBorder, |border| {
            if let Some(data) = get_mut(border, "data") {
                update(data, "warning_time", |time| Tag::Int(number_int(Some(&time), 15).wrapping_mul(20)));
            }
        });
    }));
    out.push((46580, |cx| {
        cx.each(Ty::Level, |level| rename_and_fix(level, "GameRules", "game_rules", game_rules));
    }));
    out.push((47630, |cx| cx.entity("minecraft:villager", |villager| set(villager, "VillagerDataFinalized", boolean(true)))));
    out.push((47630, |cx| cx.entity("minecraft:zombie_villager", |villager| set(villager, "VillagerDataFinalized", boolean(true)))));
    out.push((47660, |cx| cx.each(Ty::Level, day_time_to_clock)));
    out.push((47690, |cx| {
        let rename = renamer(STONECUTTER_RECIPES);
        cx.each(Ty::Recipe, |recipe| {
            if let Tag::String(id) = recipe
                && let Some(new) = rename(id)
            {
                *id = new;
            }
        });
    }));
    out.push((47690, |cx| rename_advancements(cx, renamer(STONECUTTER_ADVANCEMENTS))));
    out.push((47710, |cx| cx.each(Ty::LightweightLevel, difficulty_settings)));
    out.push((47710, level_to_saved_data_preparation));
}

fn locator_bar_style(entity: &mut Tag) {
    if let Some(icon) = get_mut(entity, "locator_bar_icon") {
        set(icon, "style", string("minecraft:default"));
    }
}

fn world_border(level: &mut Tag) {
    let double = |key: &str, default: f64| Tag::Double(get(level, key).and_then(Tag::double_value).unwrap_or(default));
    let border = compound([
        ("center_x", double("BorderCenterX", 0.0)),
        ("center_z", double("BorderCenterZ", 0.0)),
        ("size", double("BorderSize", f64::from(5.999997e7_f32))),
        ("lerp_time", Tag::Long(number_long(get(level, "BorderSizeLerpTime"), 0))),
        ("lerp_target", double("BorderSizeLerpTarget", 0.0)),
        ("safe_zone", double("BorderSafeZone", 5.0)),
        ("damage_per_block", double("BorderDamagePerBlock", 0.2)),
        ("warning_blocks", Tag::Int(number_int(get(level, "BorderWarningBlocks"), 5))),
        ("warning_time", Tag::Int(number_int(get(level, "BorderWarningTime"), 15))),
    ]);
    for key in [
        "BorderCenterX",
        "BorderCenterZ",
        "BorderSize",
        "BorderSizeLerpTime",
        "BorderSizeLerpTarget",
        "BorderSafeZone",
        "BorderDamagePerBlock",
        "BorderWarningBlocks",
        "BorderWarningTime",
    ] {
        remove(level, key);
    }
    set(level, "world_border", border);
}

fn world_spawn(level: &mut Tag) {
    let position = ["SpawnX", "SpawnY", "SpawnZ"].map(|key| number_int(get(level, key), 0));
    let spawn = compound([
        ("dimension", string("minecraft:overworld")),
        ("pos", Tag::IntArray(position.to_vec())),
        ("yaw", Tag::Float(number_float(get(level, "SpawnAngle"), 0.0))),
        ("pitch", Tag::Float(0.0)),
    ]);
    for key in ["SpawnX", "SpawnY", "SpawnZ", "SpawnAngle"] {
        remove(level, key);
    }
    set(level, "spawn", spawn);
}

fn game_rules(mut rules: Tag) -> Tag {
    let flag = |rules: &Tag, key: &str, default: &str| as_string(get(rules, key), default).eq_ignore_ascii_case("true");
    let fire_spread = if !flag(&rules, "doFireTick", "true") {
        0
    } else if !flag(&rules, "allowFireTicksAwayFromPlayer", "false") {
        128
    } else {
        -1
    };
    if fire_spread != 128 {
        set(&mut rules, "minecraft:fire_spread_radius_around_player", Tag::Int(fire_spread));
    }
    for key in ["spawnChunkRadius", "entitiesWithPassengersCanUsePortals", "gameLoopFunction", "doFireTick", "allowFireTicksAwayFromPlayer"] {
        remove(&mut rules, key);
    }
    for (old, new, value) in GAME_RULE_RENAMES {
        rename_and_fix(&mut rules, old, new, |old_value| {
            let text = as_string(Some(&old_value), "");
            match value {
                RuleValue::Boolean => boolean(text.eq_ignore_ascii_case("true")),
                RuleValue::InvertedBoolean => boolean(!text.eq_ignore_ascii_case("true")),
                RuleValue::Integer(min, max) => match text.parse::<i32>() {
                    Ok(number) => Tag::Int(i64::from(number).clamp(*min, *max) as i32),
                    Err(_) => old_value,
                },
            }
        });
    }
    rules
}

fn day_time_to_clock(level: &mut Tag) {
    let game_time = number_long(get(level, "Time"), 0);
    let day_time = number_long(get(level, "DayTime"), game_time);
    remove(level, "DayTime");
    let clock = compound([("total_ticks", Tag::Long(day_time)), ("paused", boolean(false))]);
    set(level, "world_clocks", compound([("minecraft:overworld", clock)]));
}

fn difficulty_settings(level: &mut Tag) {
    let difficulty = match number_int(get(level, "Difficulty"), 2) {
        0 => "peaceful",
        1 => "easy",
        3 => "hard",
        _ => "normal",
    };
    let settings = compound([
        ("difficulty", string(difficulty)),
        ("hardcore", boolean(number_bool(get(level, "hardcore"), false))),
        ("locked", boolean(number_bool(get(level, "DifficultyLocked"), false))),
    ]);
    set(level, "difficulty_settings", settings);
    for key in ["Difficulty", "hardcore", "DifficultyLocked"] {
        remove(level, key);
    }
}

fn level_to_saved_data_preparation(cx: &mut Cx) {
    let output = cx.output();
    cx.each(Ty::Level, |level| {
        rename_and_fix(level, "DragonFight", "dragon_fight", |mut fight| {
            for (old, new) in [
                ("NeedsStateScanning", "needs_state_scanning"),
                ("DragonKilled", "dragon_killed"),
                ("PreviouslyKilled", "previously_killed"),
                ("Dragon", "dragon_uuid"),
                ("ExitPortalLocation", "exit_portal_location"),
                ("Gateways", "gateways"),
            ] {
                rename_field(&mut fight, old, new);
            }
            if number_bool(get(&fight, "IsRespawning"), false) {
                set(&mut fight, "respawn_stage", string("start"));
                set(&mut fight, "respawn_time", Tag::Int(0));
            }
            remove(&mut fight, "IsRespawning");
            fight
        });
        let trader = compound([
            ("spawn_delay", Tag::Int(number_int(get(level, "WanderingTraderSpawnDelay"), 24000))),
            ("spawn_chance", Tag::Int(number_int(get(level, "WanderingTraderSpawnChance"), 25))),
        ]);
        set(level, "wandering_trader_migration_data", trader);
        for key in ["WanderingTraderSpawnDelay", "WanderingTraderSpawnChance", "WanderingTraderId"] {
            remove(level, key);
        }
        let weather = compound([
            ("clear_weather_time", Tag::Int(number_int(get(level, "clearWeatherTime"), 0))),
            ("rain_time", Tag::Int(number_int(get(level, "rainTime"), 0))),
            ("thunder_time", Tag::Int(number_int(get(level, "thunderTime"), 0))),
            ("raining", boolean(number_bool(get(level, "raining"), false))),
            ("thundering", boolean(number_bool(get(level, "thundering"), false))),
        ]);
        for key in ["clearWeatherTime", "rainTime", "thunderTime", "raining", "thundering"] {
            remove(level, key);
        }
        set(level, "weather_data", weather);
        let events: Vec<Tag> = list_of(get(level, "ScheduledEvents"))
            .into_iter()
            .map(|mut event| {
                rename_field(&mut event, "Name", "id");
                rename_field(&mut event, "TriggerTime", "trigger_time");
                rename_and_fix(&mut event, "Callback", "callback", |mut callback| {
                    rename_field(&mut callback, "Type", "type");
                    rename_field(&mut callback, "Name", "id");
                    callback
                });
                event
            })
            .collect();
        remove(level, "ScheduledEvents");
        let mut scheduled = Compound::new();
        scheduled.insert("events".to_owned(), Tag::List(events));
        set(level, "scheduled_events", Tag::Compound(scheduled));
        rename_and_fix(level, "WorldGenSettings", "world_gen_settings", |mut settings| {
            rename_field(&mut settings, "generate_features", "generate_structures");
            settings
        });
        reread(output, Ty::Level, level);
    });
}
