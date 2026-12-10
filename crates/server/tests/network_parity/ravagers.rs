use std::net::SocketAddr;
use std::time::Duration;

use super::commands::{self as console, step_ticks_in_phase, synced_command};
use super::join::Session;
use super::players::OPERATOR;
use super::scenario::compare_scattered_scenarios;

const SETTLE: Duration = Duration::from_millis(1500);
const DYING_TICKS: u64 = 25;
const ARENA: &[&str] = &[
    "gamerule random_tick_speed 0",
    "gamerule mob_drops false",
    "gamerule natural_health_regeneration false",
    "difficulty hard",
    "gamemode creative",
    "time set 18000",
    "tp @s 10.6 -60 0.5 -90 0",
    "tick freeze",
];
const ROARER: &str = r#"summon ravager 14.5 -60 0.5 {NoAI:1b,Rotation:[90f,0f],Tags:["roarer"],StunTick:2,AttackTick:5}"#;
const AROUND: &[&str] = &[
    r#"summon pig 16.5 -60 1.5 {NoAI:1b,Silent:1b,Rotation:[0f,0f],Tags:["shoved"]}"#,
    r#"summon vindicator 14.5 -60 3.5 {NoAI:1b,Silent:1b,Rotation:[0f,0f],Tags:["spared"]}"#,
    r#"summon ravager 18.5 -60 -2.5 {NoAI:1b,Silent:1b,Rotation:[0f,0f],Tags:["kin"]}"#,
    "gamemode survival",
];
const SAVED: &[&str] = &[
    "data get entity @e[tag=roarer,limit=1] AttackTick",
    "data get entity @e[tag=roarer,limit=1] StunTick",
    "data get entity @e[tag=roarer,limit=1] RoarTick",
];
const STUN_TICKS: u64 = 4;
const ROAR_TICKS: u64 = 10;
const ROARED: &[&str] = &[
    "gamemode creative",
    "data get entity @s Health",
    "data get entity @e[tag=shoved,limit=1] Health",
    "data get entity @e[tag=shoved,limit=1] Motion",
    "data get entity @e[tag=spared,limit=1] Health",
    "data get entity @e[tag=spared,limit=1] Motion",
    "data get entity @e[tag=kin,limit=1] Health",
    "data get entity @e[tag=roarer,limit=1] RoarTick",
];
const CLEAR: &[&str] = &["kill @e[type=!player]"];

pub fn compare(vanilla: SocketAddr, ours: SocketAddr) -> Vec<String> {
    compare_scattered_scenarios((vanilla, None), (ours, None), "ravagers", &[(OPERATOR, roar)])
}

fn roar(session: &mut Session) {
    session.transcript.confirm_teleports = true;
    console::run(session, ARENA);
    session.step("waits for the chunks", &[], SETTLE);
    let summoned = synced_command(session, ROARER, SETTLE);
    console::run(session, AROUND);
    console::run(session, SAVED);
    step_ticks_in_phase(session, summoned, STUN_TICKS);
    console::run(session, SAVED);
    step_ticks_in_phase(session, summoned, ROAR_TICKS);
    console::run(session, ROARED);
    console::run(session, CLEAR);
    step_ticks_in_phase(session, summoned, DYING_TICKS);
}
