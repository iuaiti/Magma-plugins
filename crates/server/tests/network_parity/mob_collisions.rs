use std::net::SocketAddr;
use std::time::Duration;

use calcite_data::entity_data_ids::ABSTRACT_HORSE_DATA_ID_FLAGS;
use calcite_data::packets::play::clientbound as play_out;
use calcite_protocol::play;

use super::commands::{self, command_in_phase, step_ticks_in_phase, synced_command};
use super::join::Session;
use super::players::OPERATOR;
use super::scenario::compare_scattered_scenarios;
use super::spawned::type_id;

pub const GROUP: &str = "mob-collisions";
const SETTLE: Duration = Duration::from_millis(1500);
const ENDERMITE: &str = "minecraft:endermite";
const ZOMBIE: &str = "minecraft:zombie";
const SPIDER: &str = "minecraft:spider";
const LLAMA: &str = "minecraft:llama";

const FIELD: &[&str] = &[
    "gamerule random_tick_speed 0",
    "gamerule mob_drops false",
    "gamerule natural_health_regeneration false",
    "difficulty normal",
    "gamerule advance_time false",
    "time set midnight",
    "tp @s 0.5 -60 0.5 -90 0",
    "gamemode creative",
    "fill 10 -60 0 10 -59 0 minecraft:powder_snow",
    "setblock 14 -60 0 minecraft:powder_snow",
    "setblock 20 -60 0 minecraft:scaffolding[distance=0,bottom=false]",
    "fill 6 -60 10 6 -59 10 minecraft:scaffolding[distance=0,bottom=false]",
    "setblock 5 -59 10 minecraft:scaffolding[distance=1,bottom=true]",
    "tick freeze",
];
const CLIMBER: &str = r#"summon endermite 10.5 -60 0.5 {UUID:[I;7,7,13,1],Silent:1b,PersistenceRequired:1b,Tags:["climber"],attributes:[{id:"minecraft:movement_speed",base:0.0d}]}"#;
const CLIMB_TICKS: u64 = 40;
const CLIMBED: &[&str] = &["data get entity @e[tag=climber,limit=1] Pos"];
const SHELTERED: &str = r#"summon zombie 14.5 -60 0.5 {UUID:[I;7,7,13,2],NoAI:1b,Silent:1b,PersistenceRequired:1b,Tags:["sheltered"]}"#;
const SETTLING_TICKS: u64 = 4;
const NOON: &[&str] = &["time set noon"];
const SUN_TICKS: u64 = 100;
const UNBURNT: &[&str] = &["data get entity @e[tag=sheltered,limit=1] Fire", "time set midnight"];
const FIRST_GONE: &[&str] = &["kill @e[type=endermite]", "kill @e[tag=sheltered]"];
const DYING_TICKS: u64 = 25;
const BESIDE_SCAFFOLD: &[&str] = &["tp @s 20.5 -60 -1.0 0 0"];
const HIDDEN: &str = r#"summon spider 20.5 -60 0.5 {UUID:[I;7,7,13,3],Silent:1b,PersistenceRequired:1b,Rotation:[180f,0f],Tags:["hidden"],attributes:[{id:"minecraft:movement_speed",base:0.0d},{id:"minecraft:attack_damage",base:1.0d},{id:"minecraft:knockback_resistance",base:1.0d},{id:"minecraft:jump_strength",base:0.0d}]}"#;
const WARM_UP: u64 = 41;
const PROVOKE: &[&str] = &["gamemode survival", "damage @e[tag=hidden,limit=1] 1 minecraft:player_attack by @s"];
const FIGHT_TICKS: u64 = 30;
const STRUCK: &[&str] = &["data get entity @s Health"];
const CALM: &[&str] = &["gamemode creative", "effect give @s minecraft:instant_health 1 5 true", "kill @e[tag=hidden]"];
const BESIDE_STEED: &[&str] = &["tp @s 5.5 -60 8.5 0 0"];
const STEED: &str = r#"summon llama 5.5 -60 10.5 {UUID:[I;7,7,13,4],NoAI:1b,Silent:1b,PersistenceRequired:1b,Rotation:[0f,0f],Tags:["steed"]}"#;
const RIDDEN: &[&str] = &["ride @s mount @e[tag=steed,limit=1]"];
const STEED_GONE: &str = "kill @e[type=llama]";
const DISMOUNTED: &[&str] = &["data get entity @s Pos", "tp @s 0.5 -60 0.5"];

pub fn compare(vanilla: SocketAddr, ours: SocketAddr) -> Vec<String> {
    compare_scattered_scenarios((vanilla, None), (ours, None), GROUP, &[(OPERATOR, collide)])
}

fn collide(session: &mut Session) {
    session.transcript.confirm_teleports = true;
    session.transcript.mask_mob_heads = true;
    session.transcript.hidden_mover_kinds.extend([type_id(ENDERMITE), type_id(ZOMBIE), type_id(SPIDER), type_id(LLAMA)]);
    commands::run(session, FIELD);
    let summoned = synced_command(session, CLIMBER, SETTLE);
    step_ticks_in_phase(session, summoned, CLIMB_TICKS);
    commands::run(session, CLIMBED);
    command_in_phase(session, summoned, SHELTERED, SETTLE);
    step_ticks_in_phase(session, summoned, SETTLING_TICKS);
    commands::run(session, NOON);
    step_ticks_in_phase(session, summoned, SUN_TICKS);
    commands::run(session, UNBURNT);
    session.transcript.hide_system_chat = true;
    commands::run(session, FIRST_GONE);
    step_ticks_in_phase(session, summoned, DYING_TICKS);
    session.transcript.hide_system_chat = false;
    commands::run(session, BESIDE_SCAFFOLD);
    command_in_phase(session, summoned, HIDDEN, SETTLE);
    step_ticks_in_phase(session, summoned, WARM_UP);
    commands::run(session, PROVOKE);
    step_ticks_in_phase(session, summoned, FIGHT_TICKS);
    commands::run(session, STRUCK);
    session.transcript.hide_system_chat = true;
    commands::run(session, CALM);
    step_ticks_in_phase(session, summoned, DYING_TICKS);
    session.awaiting("waits until the fight is forgotten", &[], fight_forgotten, SETTLE);
    session.transcript.hide_system_chat = false;
    commands::run(session, BESIDE_STEED);
    command_in_phase(session, summoned, STEED, SETTLE);
    commands::run(session, RIDDEN);
    session.transcript.dropped_data = vec![ABSTRACT_HORSE_DATA_ID_FLAGS];
    session.awaiting("kills the llama under its rider", &[play::chat_command(STEED_GONE)], teleported, SETTLE);
    commands::run(session, DISMOUNTED);
    commands::run(session, &["tick unfreeze"]);
}

fn fight_forgotten(entry: &str) -> bool {
    entry.starts_with("player_combat_end")
}

fn teleported(entry: &str) -> bool {
    entry.starts_with(&format!("{:02x}", play_out::PLAYER_POSITION))
}
