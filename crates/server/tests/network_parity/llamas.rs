use std::net::SocketAddr;
use std::time::Duration;

use super::commands::{step_ticks_in_phase, synced_command};
use super::farm::{alone, commands, freeze};
use super::interaction::select;
use super::mobs::{sneak_on, use_on};
use super::party::{Party, compare_parties};
use super::players::{OPERATOR, uuid_array};
use calcite_protocol::play;

const SETTLE: Duration = Duration::from_millis(1500);
const WHEAT: i16 = 0;
const HAY: i16 = 1;
const CHEST: i16 = 2;
const CARPET: i16 = 3;
const STICK: i16 = 4;
const EMPTY: i16 = 8;
const CONTAINER: i32 = 1;

const SETUP: &[&str] = &[
    "fill ~1 ~-1 ~-8 ~14 ~-1 ~8 minecraft:stone",
    "give @s minecraft:wheat 2",
    "give @s minecraft:hay_block",
    "give @s minecraft:chest",
    "give @s minecraft:white_carpet",
    "give @s minecraft:stick",
];
const SYNC_STEP: &str = "tick step 3";
const FIRST_STEP: &[&str] = &["tick step 20"];
const SPIT_TICKS: u64 = 12;
const LATER_STEP: &[&str] = &["tick step 40"];
const HURTS: &[&str] = &[
    "damage @e[tag=wild,limit=1] 2 minecraft:player_attack by @s",
    "damage @e[tag=tame,limit=1] 1",
    "data merge entity @e[tag=wild,limit=1] {Health:1024f}",
    "data merge entity @e[tag=tame,limit=1] {Health:1024f}",
];
const SLOTS: &[&str] = &[
    "item replace entity @e[tag=packed,limit=1] horse.3 with minecraft:stick 2",
    "item replace entity @e[tag=packed,limit=1] horse.7 with minecraft:stick",
    "item replace entity @e[tag=weak,limit=1] horse.chest with minecraft:chest",
    "item replace entity @e[tag=weak,limit=1] horse.2 with minecraft:apple",
    "item replace entity @e[tag=weak,limit=1] horse.3 with minecraft:apple",
];
const RIDES: &[&str] = &[
    "ride @s mount @e[tag=wild,limit=1]",
    "data get entity @s Pos[1]",
    "ride @s dismount",
    "ride @s mount @e[tag=cria,limit=1]",
    "data get entity @s Pos[1]",
    "ride @s dismount",
];
const LOOKS: &[&str] = &[
    "data get entity @e[tag=wild,limit=1] Temper",
    "data get entity @e[tag=wild,limit=1] Strength",
    "data get entity @e[tag=wild,limit=1] Variant",
    "data get entity @e[tag=tame,limit=1] Temper",
    "data get entity @e[tag=tame,limit=1] InLove",
    "data get entity @e[tag=tame,limit=1] ChestedHorse",
    "data get entity @e[tag=tame,limit=1] equipment",
    "data get entity @e[tag=tame,limit=1] Variant",
    "data get entity @e[tag=packed,limit=1] Items",
    "data get entity @e[tag=weak,limit=1] Strength",
    "data get entity @e[tag=weak,limit=1] Items",
    "data get entity @e[tag=strong,limit=1] Strength",
    "data get entity @e[tag=cria,limit=1] Age",
    "data get entity @e[tag=staying,limit=1] DespawnDelay",
    "data get entity @e[tag=kept,limit=1] DespawnDelay",
    "execute if entity @e[tag=leaving]",
    "data get entity @e[tag=target,limit=1] Health",
    "data get entity @e[tag=bystander,limit=1] Health",
    "execute if entity @e[type=llama_spit]",
];

fn herd() -> Vec<String> {
    let owner = uuid_array(OPERATOR);
    vec![
        "summon llama ~3 ~ ~2 {NoAI:1b,Silent:1b,UUID:[I;7,10,1,1],Strength:4,Variant:2,Tags:[\"wild\"]}".to_owned(),
        format!("summon llama ~6 ~ ~2 {{NoAI:1b,Silent:1b,UUID:[I;7,10,1,2],Tame:1b,Owner:{owner},Strength:3,Variant:9,Tags:[\"tame\"]}}"),
        format!("summon llama ~6 ~ ~-2 {{NoAI:1b,Silent:1b,UUID:[I;7,10,1,3],Tame:1b,Owner:{owner},Strength:2,ChestedHorse:1b,Items:[{{Slot:1b,id:\"minecraft:apple\",count:3}},{{Slot:5b,id:\"minecraft:carrot\",count:2}},{{Slot:12b,id:\"minecraft:bread\",count:1}}],Tags:[\"packed\"]}}"),
        format!("summon trader_llama ~9 ~ ~2 {{NoAI:1b,Silent:1b,UUID:[I;7,10,1,4],Tame:1b,Owner:{owner},Strength:0,Tags:[\"weak\"]}}"),
        "summon llama ~9 ~ ~-2 {NoAI:1b,Silent:1b,UUID:[I;7,10,1,5],Strength:9,Variant:-3,Tags:[\"strong\"]}".to_owned(),
        "summon llama ~12 ~ ~2 {NoAI:1b,Silent:1b,UUID:[I;7,10,1,6],Age:-24000,Tags:[\"cria\"]}".to_owned(),
        "summon pig ~12 ~ ~6 {NoAI:1b,Silent:1b,UUID:[I;7,10,1,7],Tags:[\"target\"]}".to_owned(),
        "summon pig ~12 ~ ~-6 {NoAI:1b,Silent:1b,UUID:[I;7,10,1,8],Tags:[\"bystander\"]}".to_owned(),
    ]
}

const TRADERS: &[&str] = &[
    "summon trader_llama ~3 ~ ~-6 {NoAI:1b,Silent:1b,UUID:[I;7,10,2,1],DespawnDelay:30,Tags:[\"leaving\"]}",
    "summon trader_llama ~6 ~ ~-6 {NoAI:1b,Silent:1b,UUID:[I;7,10,2,2],DespawnDelay:30,PersistenceRequired:1b,Tags:[\"staying\"]}",
    "summon trader_llama ~9 ~ ~-6 {NoAI:1b,Silent:1b,UUID:[I;7,10,2,3],DespawnDelay:30,Age:-100,AgeLocked:1b,Tags:[\"kept\"]}",
];

fn spits() -> Vec<String> {
    vec![
        "summon llama_spit ~9 ~0.5 ~6 {Motion:[0.6d,0.1d,0.0d],Owner:[I;7,10,1,1]}".to_owned(),
        "summon llama_spit ~9 ~0.5 ~-6 {Motion:[0.6d,0.1d,0.0d]}".to_owned(),
        "summon llama_spit ~2 ~3 ~0 {Motion:[0.0d,-0.2d,0.0d]}".to_owned(),
    ]
}

pub fn compare(vanilla: SocketAddr, ours: SocketAddr) -> Vec<String> {
    compare_parties((vanilla, None), (ours, None), "llamas", pasture)
}

fn pasture(party: &mut Party<'_>) {
    alone(party);
    commands(party, SETUP, SETTLE);
    freeze(party);
    let mut llamas = Vec::new();
    for summon in herd() {
        llamas.extend(commands(party, &[summon.as_str(), SYNC_STEP], SETTLE));
    }
    commands(party, FIRST_STEP, SETTLE);
    party.step_for(OPERATOR, "offers the wild llama a stick", &[select(STICK), use_on(llamas[0])], SETTLE);
    party.step_for(OPERATOR, "feeds the wild llama wheat", &[select(WHEAT), use_on(llamas[0])], SETTLE);
    party.step_for(OPERATOR, "feeds the cria wheat", &[use_on(llamas[5])], SETTLE);
    party.step_for(OPERATOR, "feeds the tame llama hay", &[select(HAY), use_on(llamas[1])], SETTLE);
    party.step_for(OPERATOR, "puts a chest on the tame llama", &[select(CHEST), use_on(llamas[1])], SETTLE);
    party.step_for(OPERATOR, "puts a carpet on the tame llama", &[select(CARPET), use_on(llamas[1])], SETTLE);
    party.step_for(OPERATOR, "opens the packed llama", &[select(EMPTY), sneak_on(llamas[2])], SETTLE);
    party.step_for(OPERATOR, "closes it", &[play::container_close(CONTAINER)], SETTLE);
    commands(party, HURTS, SETTLE);
    commands(party, SLOTS, SETTLE);
    commands(party, RIDES, SETTLE);
    let spat: Vec<u64> = spits().iter().map(|summon| synced_command(party.session(OPERATOR), summon, SETTLE)).collect();
    step_ticks_in_phase(party.session(OPERATOR), spat[0], SPIT_TICKS);
    for summon in TRADERS {
        commands(party, &[summon, SYNC_STEP], SETTLE);
    }
    commands(party, LATER_STEP, SETTLE);
    commands(party, LOOKS, SETTLE);
}
