use std::net::SocketAddr;

use super::combat::{HURT_COOLDOWN_TICKS, OPERATOR_STOPS, VICTIM, WATCHER_STOPS, command, creep, sprint};
use super::party::{Party, compare_parties};
use super::players::OPERATOR;
use super::sight::short_view;

const HURT_MEMORY_TICKS: u32 = 120;
const DEATH_TICKS: u32 = 25;
const SETUP: &[&str] = &[
    "difficulty normal",
    "attribute Victim minecraft:knockback_resistance base set 1",
    "gamerule keep_inventory true",
    "gamerule mob_drops false",
    "gamerule advance_time false",
    "time set midnight",
    "scoreboard objectives add totems minecraft.used:minecraft.totem_of_undying",
    "scoreboard objectives setdisplay sidebar totems",
    "item replace entity Victim armor.head with leather_helmet",
    "item replace entity Victim armor.chest with iron_chestplate[damage=239]",
    "item replace entity Victim armor.legs with golden_leggings[damage_resistant={types:\"#minecraft:is_fire\"}]",
    "item replace entity Victim armor.feet with diamond_boots[unbreakable={}]",
];
const HITS: &[&str] = &[
    "damage Victim 9 minecraft:mob_attack",
    "damage Victim 3 minecraft:falling_anvil",
    "damage Victim 2 minecraft:in_fire",
    "damage Victim 2 minecraft:magic",
    "damage Victim 1 minecraft:cactus",
];
const TOTEM: &[&str] = &[
    "item replace entity Victim weapon.offhand with totem_of_undying",
    "effect give Victim speed infinite",
    "damage Victim 100 minecraft:mob_attack",
    "effect clear Victim minecraft:regeneration",
    "effect clear Victim minecraft:absorption",
];
const ZOMBIE: &str = r#"summon zombie 3.5 -60 0.5 {NoAI:1b,Silent:1b,PersistenceRequired:1b,UUID:[I;1,2,3,8],attributes:[{id:"minecraft:knockback_resistance",base:1.0d}],equipment:{mainhand:{id:"minecraft:totem_of_undying",count:1}}}"#;
const GUARD: &str = r#"summon zombie 3.5 -60 2.5 {NoAI:1b,Silent:1b,PersistenceRequired:1b,UUID:[I;1,2,3,9],Tags:["guard"],attributes:[{id:"minecraft:knockback_resistance",base:1.0d}],equipment:{chest:{id:"minecraft:iron_chestplate",count:1,components:{"minecraft:enchantments":{"minecraft:protection":4}}}}}"#;
const ZOMBIE_HITS: &[&str] = &[
    "effect give @e[type=zombie] slowness infinite",
    "damage @e[type=zombie,tag=!guard,limit=1] 100",
    "effect clear @e[type=zombie,tag=!guard,limit=1] minecraft:regeneration",
    "effect clear @e[type=zombie,tag=!guard,limit=1] minecraft:absorption",
    "damage @e[tag=guard,limit=1] 5 minecraft:mob_attack",
    "damage @e[type=zombie,tag=!guard,limit=1] 100 minecraft:player_attack by Operator",
];
const BOATED: &[&str] = &[
    "execute at Victim run summon oak_boat ~ ~ ~ {NoGravity:1b,UUID:[I;1,2,3,10]}",
    r#"item replace entity Victim weapon.mainhand with totem_of_undying[death_protection={death_effects:[{type:"teleport_randomly",diameter:0.001}]}]"#,
    "damage Victim 100 minecraft:magic",
    "effect clear Victim minecraft:regeneration",
    "effect clear Victim minecraft:absorption",
    "kill @e[type=oak_boat]",
];
const RIDDEN: &[&str] = &[
    "execute at Victim run summon oak_boat ~ ~ ~ {NoGravity:1b,UUID:[I;1,2,3,11]}",
    "ride Victim mount @e[type=oak_boat,limit=1]",
    r#"item replace entity Victim weapon.mainhand with totem_of_undying[death_protection={death_effects:[{type:"teleport_randomly",diameter:10000000}]}]"#,
    "damage Victim 100 minecraft:magic",
    "effect clear Victim minecraft:regeneration",
    "effect clear Victim minecraft:absorption",
    "kill @e[type=oak_boat]",
];
const LAST_STAND: &[&str] = &[
    "item replace entity Victim weapon.mainhand with totem_of_undying",
    "damage Victim 100 minecraft:out_of_world by @e[tag=guard,limit=1]",
];

pub fn compare(vanilla: SocketAddr, ours: SocketAddr) -> Vec<String> {
    compare_parties((vanilla, None), (ours, None), "armor-wear", wear_and_survive)
}

fn hurt(party: &mut Party<'_>, lines: &[&str]) {
    for line in lines {
        command(party, OPERATOR, &[line]);
        sprint(party, HURT_COOLDOWN_TICKS);
    }
}

fn wear_and_survive(party: &mut Party<'_>) {
    party.join(OPERATOR);
    party.step(OPERATOR, "shortens view", &[short_view()]);
    command(party, OPERATOR, &["gamerule natural_health_regeneration false"]);
    creep(party, OPERATOR, &OPERATOR_STOPS);
    party.join(VICTIM);
    party.step(VICTIM, "shortens view", &[short_view()]);
    creep(party, VICTIM, &WATCHER_STOPS);
    for line in SETUP {
        command(party, OPERATOR, &[line]);
    }
    hurt(party, HITS);
    hurt(party, TOTEM);
    command(party, OPERATOR, &[ZOMBIE]);
    command(party, OPERATOR, &[GUARD]);
    hurt(party, ZOMBIE_HITS);
    hurt(party, BOATED);
    hurt(party, RIDDEN);
    hurt(party, LAST_STAND);
    sprint(party, HURT_MEMORY_TICKS);
    command(party, OPERATOR, &["kill @e[type=zombie]"]);
    sprint(party, DEATH_TICKS);
    party.leave(VICTIM);
}
