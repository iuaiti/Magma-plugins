use std::net::SocketAddr;
use std::time::Duration;

use calcite_data::entity_data_ids::BEE_DATA_ANGER_END_TIME;
use calcite_protocol::play;

use super::commands::{self, step_ticks_at_once, step_ticks_in_phase, synced_command};
use super::join::Session;
use super::players::OPERATOR;
use super::scenario::compare_scattered_scenarios;
use super::sight::punch;
use super::spawned::type_id;

const SETTLE: Duration = Duration::from_millis(1500);
const BEE: &str = "minecraft:bee";
const SETUP: &[&str] = &[
    "gamerule random_tick_speed 0",
    "gamerule mob_drops false",
    "gamerule natural_health_regeneration false",
    "difficulty easy",
    "gamemode creative",
    "tp @s 20.5 -60 0.5 -90 0",
    "tick freeze",
];
const FULL_HIVE: &str = concat!(
    "setblock 30 -60 4 minecraft:beehive[facing=west,honey_level=4]{bees:[",
    "{entity_data:{id:\"minecraft:bee\",NoAI:1b,Silent:1b,HasNectar:1b,Age:300,InLove:20,flower_pos:[I;26,-60,4]},ticks_in_hive:2401,min_ticks_in_hive:2400},",
    "{entity_data:{id:\"minecraft:bee\",NoAI:1b,Silent:1b,Age:-200,flower_pos:[I;28,-60,6]},ticks_in_hive:601,min_ticks_in_hive:600}",
    "],flower_pos:[I;27,-60,5]}"
);
const RELEASE_TICKS: u64 = 2;
const WARM_UP_TICKS: u64 = 40;
const RELEASE_CHECKS: &[&str] = &[
    "data get block 30 -60 4",
    "execute if block 30 -60 4 minecraft:beehive[honey_level=5]",
    "execute if entity @e[type=bee,nbt={Age:0,InLove:0,HasNectar:0b,flower_pos:[I;26,-60,4]}]",
    "execute if entity @e[type=bee,nbt={Age:0,InLove:0,flower_pos:[I;28,-60,6]}]",
];
const EMPTY_HIVE: &str = "setblock 30 -60 -4 minecraft:beehive[facing=west]";
const VISITOR: &str = "summon bee 29.5 -60 -3.5 {Silent:1b,HasNectar:1b,hive_pos:[I;30,-60,-4],flower_pos:[I;25,-60,-4],Rotation:[0f,0f],Age:100,InLove:50}";
const ENTER_TICKS: u64 = 2;
const ENTER_CHECK: &str = "data get block 30 -60 -4";
const CLEAR_BEES: &str = "kill @e[type=bee]";
const CLEAR_HIVE: &str = "setblock 30 -60 -4 minecraft:air";
const MEADOW: &[&str] = &[
    "fill 35 -61 -10 39 -57 -6 minecraft:glass hollow",
    "setblock 37 -60 -8 minecraft:poppy",
    "setblock 37 -61 -8 minecraft:grass_block",
];
const POLLINATOR: &str = "summon bee 36.5 -59 -8.5 {Silent:1b,NoGravity:1b,Rotation:[0f,0f],UUID:[I;1,2,3,40]}";
const POLLINATE_TICKS: u64 = 100;
const POLLINATE_CHECK: &str = "data get entity 00000001-0000-0002-0000-000300000028 flower_pos";
const TUBE: &[&str] = &[
    "fill 19 -61 -1 27 -57 1 minecraft:glass hollow",
    "fill 19 -60 0 26 -58 0 minecraft:air",
    "gamemode survival",
    "item replace entity @s weapon.mainhand with minecraft:dandelion",
];
const STINGER: &str = concat!(
    "summon bee 23.5 -59 0.5 {NoAI:1b,Silent:1b,Rotation:[90f,0f],UUID:[I;1,2,3,30],anger_end_time:9000000000L,",
    "angry_at:[I;-982590778,288635462,-1486187044,-1744291595]}"
);
const AWAKE_TICKS: u64 = 2;
const WAKE: &str = "data merge entity 00000001-0000-0002-0000-00030000001e {NoAI:0b,Invulnerable:1b}";
const STING_TICKS: u64 = 60;
const STING_CHECKS: &[&str] = &[
    "data get entity 00000001-0000-0002-0000-00030000001e HasStung",
    "data get entity @s active_effects",
    "data get entity @s Health",
];
const FLOWER_FED: &str = "summon bee 22.5 -59 0.5 {NoAI:1b,Silent:1b,Rotation:[90f,0f],UUID:[I;1,2,3,31]}";
const ROSE: &str = "item replace entity @s weapon.mainhand with minecraft:wither_rose 2";
const FED_CHECK: &str = "data get entity 00000001-0000-0002-0000-00030000001f active_effects";
const RESAVE: &[&str] = &[
    "gamemode creative",
    "setblock 24 -64 -8 minecraft:obsidian",
    "setblock 24 -64 -8 minecraft:bedrock",
    "setblock 24 -64 8 minecraft:obsidian",
    "setblock 24 -64 8 minecraft:bedrock",
    "setblock 40 -64 -8 minecraft:obsidian",
    "setblock 40 -64 -8 minecraft:bedrock",
];

pub fn compare(vanilla: SocketAddr, ours: SocketAddr) -> Vec<String> {
    compare_scattered_scenarios((vanilla, None), (ours, None), "beehives", &[(OPERATOR, keep)])
}

fn bees(session: &Session) -> Vec<i32> {
    let kind = type_id(BEE);
    session.transcript.spawned.iter().filter(|(_, spawned)| *spawned == kind).map(|(id, _)| *id).collect()
}

fn hand_over(target: i32) -> Vec<u8> {
    play::interact(&play::InteractRequest { entity: target, hand: 0, location: [0.0, 0.2, 0.0], secondary: false })
}

fn keep(session: &mut Session) {
    session.transcript.confirm_teleports = true;
    session.transcript.masked_data = Some(BEE_DATA_ANGER_END_TIME);
    commands::run(session, SETUP);
    step_ticks_at_once(session, WARM_UP_TICKS);
    commands::run(session, &[FULL_HIVE]);
    step_ticks_at_once(session, RELEASE_TICKS);
    commands::run(session, RELEASE_CHECKS);
    commands::run(session, &[EMPTY_HIVE, VISITOR]);
    step_ticks_at_once(session, ENTER_TICKS);
    commands::run(session, &[ENTER_CHECK, CLEAR_HIVE, CLEAR_BEES]);
    commands::run(session, MEADOW);
    let summoned = synced_command(session, POLLINATOR, SETTLE);
    step_ticks_in_phase(session, summoned, POLLINATE_TICKS);
    commands::run(session, &[POLLINATE_CHECK, CLEAR_BEES]);
    commands::run(session, TUBE);
    let summoned = synced_command(session, STINGER, SETTLE);
    let stinger = bees(session).last().copied().expect("the stinger was summoned");
    step_ticks_at_once(session, AWAKE_TICKS);
    session.step("hits the bee", &[play::attack(stinger), punch()], SETTLE);
    commands::run(session, &[WAKE]);
    step_ticks_in_phase(session, summoned, STING_TICKS);
    commands::run(session, STING_CHECKS);
    commands::run(session, &[CLEAR_BEES, FLOWER_FED, ROSE]);
    let fed = bees(session).last().copied().expect("the fed bee was summoned");
    session.step("feeds the bee a wither rose", &[hand_over(fed)], SETTLE);
    commands::run(session, &[FED_CHECK, CLEAR_BEES]);
    commands::run(session, RESAVE);
}
