use std::path::Path;
use std::time::Duration;

use super::datapacks::{add_later, run_reloading};
use super::commands::run;
use super::join::Session;
use super::loot::run_giving;
use super::pair::Pair;
use super::players::OPERATOR;
use super::scenario::compare_scenarios;

const GROUP: &str = "loot-entities";
const VANISH: Duration = Duration::from_millis(1500);
const COPIED: &str = "loot give @s loot entities:copied";
const BARREL: &str = "loot give @s mine 5 -62 5";
const UNCHECKED_SOURCE: &str = r#"loot give @s loot {pools:[{rolls:1,entries:[{type:"minecraft:item",name:"minecraft:stick",modifier:[{type:"minecraft:copy_custom_data",source:"block_entity",ops:[{source:"id",target:"id",op:"replace"}]}]}]}]}"#;
const STEPS: &[&str] = &[
    "forceload add 0 0",
    "setblock 5 -62 5 barrel{CustomName:\"Box\",Items:[{Slot:0b,id:\"minecraft:apple\",count:3}]}",
    COPIED,
    UNCHECKED_SOURCE,
    "data merge storage entities:source {a:1b,numbers:[1,2,3],deep:{x:\"y\",old:2}}",
    COPIED,
    BARREL,
    "data modify storage entities:source a set value {nested:[I;1,2]}",
    COPIED,
];
const BAREFOOT: &[&str] = &["item replace entity @s armor.feet with air"];
const BROKEN: &[&str] = &["reload", COPIED];
const TOOLS: &[&str] = &[
    "setblock 6 -62 6 coal_ore",
    "loot give @s mine 6 -62 6 diamond_pickaxe[damage=10,custom_data={tag:1b},enchantments={efficiency:3}]",
    "loot give @s mine 6 -62 6 diamond_pickaxe[damage=2,enchantments={efficiency:1}]",
    "loot give @s mine 6 -62 6 stick[rarity=epic]",
    "loot give @s mine 6 -62 6 potion[potion_contents={potion:\"minecraft:swiftness\"}]",
    "loot give @s mine 6 -62 6 stick[custom_data={n:1b,f:1.5f}]",
    "loot give @s mine 6 -62 6 stick[custom_data={n:1,f:1.5d}]",
    "item replace entity @s weapon.mainhand with stick 5",
    "loot give @s mine 6 -62 6 mainhand",
];
const SOURCED_KILL: &str = "loot give @s kill @e[tag=sourced,limit=1]";
const SOURCED_LOOT: &str = "loot give @s loot entities:sourced";
const SOURCED: &[&str] = &[
    "forceload add 400 400",
    "summon pig 400.5 -60 400.5 {NoAI:1b,Silent:1b,Tags:[\"sourced\"],DeathLootTable:\"entities:sourced\"}",
    SOURCED_KILL,
    SOURCED_LOOT,
    "forceload remove 400 400",
];
const NAMED: &str = "execute as @e[tag=wool] run loot give @a loot entities:named";
const PREDICATES: &[&str] = &[
    "gamerule random_tick_speed 0",
    "execute if predicate entities:standing",
    "execute if predicate entities:placed",
    "execute if predicate entities:nether",
    "execute if predicate entities:on_grass",
    "execute if predicate entities:booted",
    "item replace entity @s armor.feet with diamond_boots",
    "item replace entity @s weapon.offhand with shield",
    "item replace entity @s armor.chest with elytra",
    "execute if predicate entities:booted",
    "execute if predicate entities:quick",
    "effect give @s speed 100 1",
    "execute if predicate entities:quick",
    "execute if predicate entities:slow",
    "effect clear @s",
    "execute if predicate entities:fed",
    "execute if predicate entities:starving",
    "execute if predicate entities:red",
    "team add red",
    "team join red @s",
    "execute if predicate entities:red",
    "team leave @s",
    "execute if predicate entities:red",
    "execute if predicate entities:marked",
    "tag @s add marked",
    "execute if predicate entities:marked",
    "tag @s add banned",
    "execute if predicate entities:marked",
    "execute if predicate entities:every_tick",
    "execute if predicate entities:still",
    "execute if predicate entities:hunting",
    "execute if predicate entities:any_entity",
    "execute if predicate entities:present",
    "execute if predicate entities:sheep",
    "summon pig 20 -60 20 {NoAI:1b,Tags:[\"mount\"],Passengers:[{id:\"minecraft:chicken\",NoAI:1b,Tags:[\"rider\"]}]}",
    "summon marker 22 -60 22 {Tags:[\"spot\"]}",
    "execute as @e[tag=mount] if predicate entities:carries_chicken",
    "execute as @e[tag=rider] if predicate entities:carries_chicken",
    "execute as @e[tag=rider] if predicate entities:rides_pig",
    "execute as @e[tag=mount] if predicate entities:rides_pig",
    "execute as @e[tag=mount] if predicate entities:hunting",
    "execute as @e[tag=spot] if predicate entities:baby_flag",
    "execute as @e[tag=spot] if predicate entities:present",
    "execute as @e[tag=mount] if predicate entities:baby_flag",
    "summon sheep 24 -60 24 {NoAI:1b,Color:14b,Tags:[\"wool\"],CustomName:\"Shaun\"}",
    "execute as @e[tag=wool] if predicate entities:red_sheep",
    "execute as @e[tag=mount] if predicate entities:red_sheep",
];
const IMPLICIT: &[&str] = &[
    "setblock 36 -57 20 stone",
    "summon rabbit 26 -60 20 {NoAI:1b,Tags:[\"implicit\",\"bunny\"],RabbitType:99}",
    "summon fox 28 -60 20 {NoAI:1b,Tags:[\"implicit\",\"vixen\"],Type:\"snow\"}",
    "summon wolf 30 -60 20 {NoAI:1b,Tags:[\"implicit\",\"dog\"],variant:\"minecraft:rusty\",sound_variant:\"minecraft:big\",CollarColor:11b}",
    "summon cat 32 -60 20 {NoAI:1b,Tags:[\"implicit\",\"kitten\"],variant:\"minecraft:tabby\",sound_variant:\"minecraft:royal\"}",
    "summon parrot 34 -60 20 {NoAI:1b,Tags:[\"implicit\",\"polly\"],Variant:4}",
    "summon zombie_villager 36 -60 20 {NoAI:1b,PersistenceRequired:1b,Tags:[\"implicit\",\"walker\"],VillagerData:{type:\"minecraft:desert\",profession:\"minecraft:none\",level:1}}",
    "execute as @e[tag=bunny] if predicate entities:evil_rabbit",
    "execute as @e[tag=vixen] if predicate entities:evil_rabbit",
    "execute as @e[tag=vixen] if predicate entities:snow_fox",
    "execute as @e[tag=dog] if predicate entities:rusty_blue_wolf",
    "execute as @e[tag=kitten] if predicate entities:rusty_blue_wolf",
    "execute as @e[tag=kitten] if predicate entities:royal_red_cat",
    "execute as @e[tag=polly] if predicate entities:gray_parrot",
    "execute as @e[tag=walker] if predicate entities:desert_villager",
    "execute as @e[tag=polly] if predicate entities:desert_villager",
    "gamerule mob_drops false",
    "kill @e[tag=implicit]",
];
const LATER: &[&str] = &[
    "gamerule mob_drops true",
    "setblock 36 -57 20 air",
    NAMED,
    "execute as @e[tag=mount] run loot give @a loot entities:named",
    "tick freeze",
    "setblock 5 -60 5 barrel",
    "execute positioned 5 -59 5 if predicate entities:barrel_here",
    "execute positioned 5 -58 5 if predicate entities:barrel_here",
    "execute positioned 5 -59 5 if predicate entities:named_barrel",
    "execute positioned 5 -61 5 if predicate entities:named_barrel",
    "execute positioned 5 -61 5 if predicate entities:listed_structures",
    "execute positioned 5 -61 5 if predicate entities:village_tag",
    "setblock 40 -60 41 stone",
    "summon painting 40 -60 40 {Tags:[\"art\"],facing:2b,variant:\"minecraft:kebab\"}",
    "summon area_effect_cloud 44 -60 44 {Tags:[\"mist\"],potion_duration_scale:0.25f}",
    "execute as @e[tag=art] if predicate entities:kebab_painting",
    "execute as @e[tag=mist] if predicate entities:kebab_painting",
    "execute as @e[tag=mist] if predicate entities:scaled_cloud",
    "kill @e[tag=art]",
    "kill @e[tag=mist]",
    "setblock 40 -60 41 air",
    "setblock 7 -60 7 wheat[age=5]",
    "execute positioned 7 -60 7 if predicate entities:ripe",
    "setblock 7 -60 7 wheat[age=7]",
    "execute positioned 7 -60 7 if predicate entities:ripe",
    "setblock 9 -61 9 water",
    "execute positioned 9 -61 9 if predicate entities:source_water",
    "execute positioned 9 -61 9 if predicate entities:flowing_water",
    "setblock 11 -61 11 water[level=3]",
    "execute positioned 11 -61 11 if predicate entities:source_water",
    "execute positioned 11 -61 11 if predicate entities:flowing_water",
    "setblock 13 -61 13 campfire[lit=true]",
    "execute positioned 13 -60 13 if predicate entities:smoke",
    "execute positioned 15 -60 15 if predicate entities:smoke",
    "fill 5 -60 5 13 -60 13 air",
    "setblock 13 -61 13 grass_block",
    "setblock 9 -61 9 grass_block",
    "setblock 11 -61 11 grass_block",
    "tick unfreeze",
    "execute if predicate entities:village",
    "execute if predicate entities:anywhere",
];

pub fn compare(pair: &mut Pair) -> Vec<String> {
    let (vanilla, ours) = pair.addresses();
    let dirs = [pair.vanilla.dir.clone(), pair.ours.dir.clone()];
    let servers: [&Path; 2] = [dirs[0].as_path(), dirs[1].as_path()];
    let mut failures = compare_scenarios((vanilla, None), (ours, None), "loot entities", &[(OPERATOR, copied)]);
    failures.extend(compare_scenarios((vanilla, None), (ours, None), "entity predicates", &[(OPERATOR, predicates)]));
    add_later(GROUP, "broken", servers);
    failures.extend(compare_scenarios((vanilla, None), (ours, None), "broken loot entities", &[(OPERATOR, broken)]));
    failures
}

fn copied(session: &mut Session) {
    run_giving(session, STEPS, &[COPIED, BARREL]);
    run_giving(session, TOOLS, &TOOLS[1..]);
    run_giving(session, SOURCED, &[SOURCED_KILL]);
}

fn predicates(session: &mut Session) {
    run_giving(session, PREDICATES, &gives(PREDICATES));
    run_giving(session, IMPLICIT, &[]);
    session.step("lets the killed mobs vanish", &[], VANISH);
    run_giving(session, LATER, &gives(LATER));
    run(session, BAREFOOT);
}

fn gives<'a>(commands: &[&'a str]) -> Vec<&'a str> {
    commands.iter().copied().filter(|command| command.starts_with("item replace") || command.ends_with("loot entities:named")).collect()
}

fn broken(session: &mut Session) {
    run_reloading(session, BROKEN);
}
