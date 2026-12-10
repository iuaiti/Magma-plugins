use std::net::SocketAddr;
use std::time::Duration;

use calcite_protocol::play::{self, MovePlayer};

use super::commands::synced_command;
use super::farm::{alone, commands};
use super::interaction::{Sequence, select};
use super::party::{Party, compare_parties};
use super::players::OPERATOR;
use super::stepping::synced_step;

const SETTLE: Duration = Duration::from_millis(1500);
const DYING: Duration = Duration::from_millis(3500);
const FAST_PICKAXE: i16 = 0;
const SILK_PICKAXE: i16 = 1;
const STONE: [i32; 3] = [3, -60, 0];
const COBBLESTONE: [i32; 3] = [3, -60, 1];
const SETUP: &[&str] = &[
    "difficulty normal",
    "gamerule advance_time false",
    "time set midnight",
    "tp @s 0 -60 0 -90 30",
    "gamemode survival",
    "clear @s",
    "effect give @s minecraft:haste infinite 19 true",
    "give @s minecraft:netherite_pickaxe",
    "give @s minecraft:netherite_pickaxe[minecraft:enchantments={silk_touch:1}]",
    "fill 3 -61 -2 4 -61 1 minecraft:stone",
    "setblock 3 -60 0 minecraft:infested_stone",
    "setblock 3 -60 1 minecraft:infested_cobblestone",
];
const FREEZE: &[&str] = &["tick freeze"];
const MINED: &[&str] = &[
    "gamerule send_command_feedback false",
    "data merge entity @e[type=silverfish,x=3,y=-60,z=0,distance=..1,limit=1] {Silent:1b,NoAI:1b,Rotation:[90f,0f]}",
    "gamerule send_command_feedback true",
];
const DEEPSLATE: &[&str] = &["setblock 4 -60 -2 minecraft:infested_deepslate[axis=x]"];
const DESTROY: &str = "setblock 4 -60 -2 minecraft:air destroy";
const DESTROYED: &[&str] = &[
    "gamerule send_command_feedback false",
    "data merge entity @e[type=silverfish,x=4,y=-60,z=-2,distance=..1,limit=1] {Silent:1b,NoAI:1b,Rotation:[90f,0f]}",
    "gamerule send_command_feedback true",
];
const UNDROPPED: &[&str] = &[
    "gamerule block_drops false",
    "setblock 4 -60 -1 minecraft:infested_stone_bricks",
    "setblock 4 -60 -1 minecraft:air destroy",
    "gamerule block_drops true",
];
const UNFREEZE: &str = "tick unfreeze";
const THAW: &[&str] = &["gamerule mob_drops false", "kill @e[type=silverfish]", "gamerule mob_drops true"];
const SAVED: &[&str] = &[
    "summon silverfish ~3 ~ ~3 {NoAI:1b,Silent:1b,Rotation:[30f,0f]}",
    "kill @e[type=silverfish]",
];

pub fn compare(vanilla: SocketAddr, ours: SocketAddr) -> Vec<String> {
    compare_parties((vanilla, None), (ours, None), "silverfish", infest)
}

fn stand(party: &mut Party<'_>) {
    let grounded = MovePlayer { position: None, rotation: None, on_ground: true, horizontal_collision: false };
    party.step_for(OPERATOR, "stands on the ground", &[play::move_player(&grounded)], SETTLE);
}

fn infest(party: &mut Party<'_>) {
    alone(party);
    party.confirm_teleports(OPERATOR);
    party.mask_mob_heads(true);
    commands(party, SETUP, SETTLE);
    stand(party);
    commands(party, FREEZE, SETTLE);
    let miner = Sequence::default();
    party.step_for(OPERATOR, "takes the fast pickaxe", &[select(FAST_PICKAXE)], SETTLE);
    synced_step(party.session(OPERATOR), "mines infested stone", &[miner.start(STONE)], SETTLE);
    commands(party, MINED, SETTLE);
    party.step_for(OPERATOR, "takes the silk touch pickaxe", &[select(SILK_PICKAXE)], SETTLE);
    synced_step(party.session(OPERATOR), "mines infested cobblestone with silk touch", &[miner.start(COBBLESTONE)], SETTLE);
    commands(party, DEEPSLATE, SETTLE);
    synced_command(party.session(OPERATOR), DESTROY, SETTLE);
    commands(party, DESTROYED, SETTLE);
    commands(party, UNDROPPED, SETTLE);
    synced_command(party.session(OPERATOR), UNFREEZE, SETTLE);
    commands(party, THAW, DYING);
    commands(party, SAVED, DYING);
}
