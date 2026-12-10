use std::path::Path;

use super::commands::suggest;
use super::datapacks::{add_later, remove_file};
use super::join::Session;
use super::loot::run_giving;
use super::pair::Pair;
use super::players::OPERATOR;
use super::scenario::compare_scenarios;

const GROUP: &str = "loot-tables";
const BROKEN: &str = "broken";
const LOOPED: &str = "looped";
const GIFT: &str = "loot give @s loot custom:gift";
const INNER: &str = "loot give @s loot custom:inner";
const PICKED: &str = "loot give @s mine 5 -62 5 diamond_pickaxe";
const LOOPED_COMMANDS: &[&str] = &["reload", GIFT];
const BROKEN_FILES: [&str; 9] = [
    "broken/data/broken/loot_table/untagged.json",
    "broken/data/broken/loot_table/stateless.json",
    "broken/data/broken/loot_table/levelled.json",
    "broken/data/broken/loot_table/syntax.json",
    "broken/data/broken/loot_table/codec.json",
    "broken/data/broken/loot_table/unknown.json",
    "broken/data/broken/predicate/dangling.json",
    "broken/data/broken/predicate/subkey.json",
    "broken/data/broken/predicate/badkey.json",
];

const START_COMMANDS: &[&str] = &[
    "gamerule random_tick_speed 0",
    "forceload add -32 -32 31 31",
    "setblock 5 -62 5 stone",
    "setblock 6 -62 6 dirt",
    "loot give @s mine 5 -62 5",
    PICKED,
    "loot give @s mine 5 -62 5 stone_pickaxe",
    "loot give @s mine 6 -62 6",
    GIFT,
    GIFT,
    GIFT,
    INNER,
    "loot give @s loot custom:missing",
    NUMBERS,
    NUMBERS,
    NUMBERS,
    TAGGED,
    TAGGED,
    INLINE_TAGGED,
    NESTED,
    NESTED,
    NESTED,
    "loot give @s loot custom:thrown",
    "loot give @s loot custom:thrown_pair",
    "summon pig ~2 ~ ~ {Tags:[\"doomed\"],NoAI:1b,DeathLootTable:\"custom:thrown_small\"}",
    "summon pig ~3 ~ ~ {Tags:[\"doomed\"],NoAI:1b,DeathLootTable:\"custom:thrown_small\"}",
    "kill @e[tag=doomed]",
    "execute if entity @e[tag=doomed]",
    "data get entity @e[tag=doomed,limit=1,sort=nearest] Health",
    "data get entity @e[tag=doomed,limit=1,sort=furthest] Health",
    "damage @e[tag=doomed,limit=1,sort=furthest] 100",
    "kill @e[tag=doomed]",
    "execute if entity @e[tag=doomed]",
    "setblock 7 -62 7 chest",
    "loot replace block 7 -62 7 25 3 loot custom:inner",
    "data get block 7 -62 7 Items",
    "setblock 7 -62 7 air",
    "loot spawn ~ ~ ~ loot {pools:[{rolls:{type:\"minecraft:add\",inputs:\"#custom:none\"},entries:[]}]}",
];
const TAGGED: &str = "loot give @s loot custom:tagged";
const INLINE_TAGGED: &str = "loot give @s loot {random_sequence:\"custom:inline\",pools:[{rolls:{type:\"minecraft:add\",inputs:\"#custom:counts\"},entries:[{type:\"minecraft:item\",name:\"minecraft:flint\"}]}]}";
const NESTED: &str = "loot give @s loot custom:nested";
const NUMBERS: &str = "loot give @s loot custom:numbers";
const START_GIVES: &[&str] = &["loot give @s mine 5 -62 5", PICKED, "loot give @s mine 5 -62 5 stone_pickaxe", "loot give @s mine 6 -62 6", GIFT, INNER, NUMBERS, TAGGED, INLINE_TAGGED, NESTED];

const START_SUGGESTIONS: &[&str] = &["/loot give @s loot custom:"];

const BROKEN_COMMANDS: &[&str] = &["reload", GIFT, PICKED, "datapack list enabled"];

const FIXED_COMMANDS: &[&str] = &[
    "reload",
    "datapack list enabled",
    "datapack disable \"file/custom\"",
    PICKED,
    GIFT,
    "datapack enable \"file/custom\"",
    INNER,
];

pub fn compare(pair: &mut Pair) -> Vec<String> {
    let (vanilla, ours) = pair.addresses();
    let dirs = [pair.vanilla.dir.clone(), pair.ours.dir.clone()];
    let servers: [&Path; 2] = [dirs[0].as_path(), dirs[1].as_path()];
    let mut failures = compare_scenarios((vanilla, None), (ours, None), "custom loot", &[(OPERATOR, started)]);
    add_later(GROUP, BROKEN, servers);
    failures.extend(compare_scenarios((vanilla, None), (ours, None), "broken loot", &[(OPERATOR, broken)]));
    for file in BROKEN_FILES {
        remove_file(servers, file);
    }
    failures.extend(compare_scenarios((vanilla, None), (ours, None), "fixed loot", &[(OPERATOR, fixed)]));
    add_later(GROUP, LOOPED, servers);
    failures.extend(compare_scenarios((vanilla, None), (ours, None), "looped loot", &[(OPERATOR, looped)]));
    failures
}

fn started(session: &mut Session) {
    run_giving(session, START_COMMANDS, START_GIVES);
    suggest(session, START_SUGGESTIONS);
}

fn broken(session: &mut Session) {
    run_giving(session, BROKEN_COMMANDS, &[GIFT, PICKED]);
}

fn looped(session: &mut Session) {
    run_giving(session, LOOPED_COMMANDS, &[GIFT]);
}

fn fixed(session: &mut Session) {
    run_giving(session, FIXED_COMMANDS, &[PICKED, INNER]);
}
