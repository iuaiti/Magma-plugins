use std::net::SocketAddr;
use std::time::Duration;

use super::commands::{self as console, step_ticks_at_once, step_ticks_in_phase, synced_command};
use super::join::Session;
use super::players::OPERATOR;
use super::scenario::compare_scattered_scenarios;

const SETTLE: Duration = Duration::from_millis(1500);
const SETTLE_TICKS: u64 = 2;
const DYING_TICKS: u64 = 25;
const ARENA: &[&str] = &[
    "gamerule random_tick_speed 0",
    "gamerule mob_drops false",
    "gamemode creative",
    "time set 18000",
    "tp @s 10.6 -60 0.5 -90 0",
    "tick freeze",
];

const CALM: &[&str] = &["difficulty normal"];
const FANGS: &str = r#"summon evoker_fangs 14.5 -60 0.5 {Warmup:3}"#;
const STILL: &[&str] = &[
    r#"summon pig 14.5 -60 0.5 {NoAI:1b,Silent:1b,Rotation:[0f,0f],Tags:["bitten"]}"#,
    r#"summon evoker 18.5 -60 -2.5 {NoAI:1b,UUID:[I;7,7,6,1],Rotation:[0f,0f],Tags:["caster"],SpellTicks:30}"#,
    r#"summon illusioner 18.5 -60 3.5 {NoAI:1b,Rotation:[0f,0f],Tags:["mirror"],SpellTicks:12}"#,
    r#"summon vex 16.5 -58 4.5 {NoAI:1b,NoGravity:1b,Silent:1b,Rotation:[0f,0f],Tags:["starving"],life_ticks:3,bound_pos:[I;16,-58,4],owner:[I;7,7,6,1]}"#,
];
const STILL_LOOKS: &[&str] = &[
    "data get entity @e[type=evoker_fangs,limit=1] Warmup",
    "data get entity @e[type=evoker_fangs,limit=1] Owner",
    "data get entity @e[tag=caster,limit=1] SpellTicks",
    "data get entity @e[tag=mirror,limit=1] SpellTicks",
    "data get entity @e[tag=starving,limit=1] life_ticks",
    "data get entity @e[tag=starving,limit=1] bound_pos",
    "data get entity @e[tag=starving,limit=1] owner",
];
const BITE_TICKS: u64 = 30;
const OWN_PHASE_TICKS: u64 = 3;
const BITTEN: &[&str] = &[
    "data get entity @e[tag=bitten,limit=1] Health",
    "data get entity @e[tag=starving,limit=1] Health",
    "data get entity @e[tag=starving,limit=1] life_ticks",
    "execute if entity @e[type=evoker_fangs]",
    "kill @e[type=!player]",
];

const CELLS: &[&str] = &[
    "fill 19 -61 -1 21 -58 1 minecraft:stone",
    "fill 20 -60 0 20 -59 0 minecraft:air",
    "fill 19 -61 3 21 -58 5 minecraft:stone",
    "fill 20 -60 4 20 -59 4 minecraft:air",
];
const SWARM: &str = r#"summon vex 20.5 -60 4.5 {NoAI:1b,NoGravity:1b,Silent:1b,Rotation:[0f,0f],Passengers:[{id:"minecraft:vex",NoAI:1b,NoGravity:1b,Silent:1b},{id:"minecraft:vex",NoAI:1b,NoGravity:1b,Silent:1b},{id:"minecraft:vex",NoAI:1b,NoGravity:1b,Silent:1b},{id:"minecraft:vex",NoAI:1b,NoGravity:1b,Silent:1b},{id:"minecraft:vex",NoAI:1b,NoGravity:1b,Silent:1b},{id:"minecraft:vex",NoAI:1b,NoGravity:1b,Silent:1b},{id:"minecraft:vex",NoAI:1b,NoGravity:1b,Silent:1b}]}"#;
const SWARM_TICKS: u64 = 3;
const PROVOKE: &[&str] = &["gamemode survival", "damage @e[tag=spellcaster,limit=1] 1 minecraft:generic by @s"];
const EVOKER: &str = r#"summon evoker 20.5 -60 0.5 {Rotation:[90f,0f],PersistenceRequired:1b,Tags:["spellcaster"]}"#;
const ILLUSIONER: &str = r#"summon illusioner 20.5 -60 0.5 {Rotation:[90f,0f],PersistenceRequired:1b,Tags:["spellcaster"]}"#;
const CAST_TICKS: u64 = 90;
const THAW: &[&str] = &["tick unfreeze"];
const CAST_LOOKS: &[&str] = &[
    "gamemode creative",
    "data get entity @s Health",
    r#"execute if entity @s[nbt={active_effects:[{id:"minecraft:blindness"}]}]"#,
    "effect clear @s",
    "data get entity @e[tag=spellcaster,limit=1] active_effects",
    "data get entity @e[tag=spellcaster,limit=1] SpellTicks",
    "execute if entity @e[type=evoker_fangs]",
    "execute if entity @e[type=vex]",
    "kill @e[type=!player]",
];

pub fn compare(vanilla: SocketAddr, ours: SocketAddr) -> Vec<String> {
    compare_scattered_scenarios((vanilla, None), (ours, None), "evokers", &[(OPERATOR, still), (OPERATOR, fangs), (OPERATOR, mirror), (OPERATOR, summons)])
}

fn still(session: &mut Session) {
    session.transcript.confirm_teleports = true;
    console::run(session, ARENA);
    console::run(session, CALM);
    for mob in STILL {
        let summoned = synced_command(session, mob, SETTLE);
        step_ticks_in_phase(session, summoned, OWN_PHASE_TICKS);
    }
    let summoned = synced_command(session, FANGS, SETTLE);
    console::run(session, STILL_LOOKS);
    step_ticks_in_phase(session, summoned, BITE_TICKS);
    console::run(session, BITTEN);
    step_ticks_in_phase(session, summoned, DYING_TICKS);
    console::run(session, THAW);
}

fn cast(session: &mut Session, caster: &str, swarm: bool) {
    session.transcript.confirm_teleports = true;
    console::run(session, ARENA);
    console::run(session, &["difficulty hard"]);
    session.step("waits for the chunks", &[], SETTLE);
    console::run(session, CELLS);
    if swarm {
        let swarmed = synced_command(session, SWARM, SETTLE);
        step_ticks_in_phase(session, swarmed, SWARM_TICKS);
    }
    let summoned = synced_command(session, caster, SETTLE);
    step_ticks_in_phase(session, summoned, SETTLE_TICKS);
    console::run(session, PROVOKE);
    step_ticks_at_once(session, CAST_TICKS);
    console::run(session, CAST_LOOKS);
    step_ticks_in_phase(session, summoned, DYING_TICKS);
    console::run(session, THAW);
}

fn fangs(session: &mut Session) {
    cast(session, EVOKER, true);
}

fn mirror(session: &mut Session) {
    cast(session, ILLUSIONER, true);
}

fn summons(session: &mut Session) {
    cast(session, EVOKER, false);
}
