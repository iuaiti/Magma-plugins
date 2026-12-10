use std::path::Path;

use calcite_data::Direction;

use super::commands::run;
use super::interaction::{MAIN_HAND, Sequence};
use super::waits::STEP;
use super::datapacks::add_later;
use super::join::Session;
use super::loot::run_giving;
use super::pair::Pair;
use super::players::OPERATOR;
use super::scenario::compare_scenarios;

const COMMANDS: &[&str] = &[
    "loot give @s loot edits:tooltips",
    "loot give @s loot edits:model",
    "loot give @s loot edits:colors",
    "loot give @s loot edits:colors",
    "loot give @s loot edits:colors",
    "loot give @s loot edits:decorations",
    "loot give @s loot edits:books",
    "loot give @s loot edits:attributes",
    "loot give @s loot edits:names",
    "weather clear",
    "loot give @s loot edits:entries",
    "loot give @s loot edits:entries",
    "forceload add 0 0",
    "setblock 5 -62 5 barrel{CustomName:\"Box\",Items:[{Slot:0b,id:\"minecraft:apple\",count:3}]}",
    "loot give @s mine 5 -62 5",
    "loot give @s mine 5 -62 5 diamond_pickaxe[enchantments={efficiency:2}]",
    "loot give @s loot edits:contents",
    "loot give @s loot edits:components",
    "scoreboard objectives add points dummy",
    "scoreboard players set @s points 7",
    "data modify storage edits:data points set value 12",
    "loot give @s loot edits:resolved",
    "item modify entity @s hotbar.0 {type:\"minecraft:set_lore\",entity:\"this\",lore:[{selector:\"@s\"}],mode:\"append\"}",
    "loot give @s loot {pools:[{rolls:1,entries:[{type:\"minecraft:item\",name:\"minecraft:emerald\",modifier:[{type:\"minecraft:set_name\",entity:\"this\",name:{selector:\"@s\"}}]}]}]}",
    "loot spawn ~ ~ ~ loot {pools:[{rolls:\"x\"}]}",
    "loot spawn ~ ~ ~ loot {pools:[]}",
    "loot spawn ~ ~ ~ fish {pools:[]} ~ ~ ~",
    "loot spawn ~ ~ ~ loot edits:missing",
    "data get entity @s Inventory",
];

const BROKEN_COMMANDS: &[&str] = &["reload", "loot give @s loot edits:names"];

const CHEST: [i32; 3] = [2, -60, 0];
const CHEST_TOP: [f32; 3] = [0.5, 0.875, 0.5];
const OPENING: &[&str] = &["tp @s 0.5 -60 0.5 -90 0", "clear", "setblock 2 -60 0 chest[facing=west]{LootTable:\"edits:resolved\"}"];

const REJECTED: &[&str] = &["loot give @s loot edits:contents", "loot give @s loot edits:resolved"];

fn gives(commands: &[&'static str]) -> Vec<&'static str> {
    commands.iter().copied().filter(|command| command.starts_with("loot give") && !REJECTED.contains(command)).collect()
}

pub fn compare(pair: &mut Pair) -> Vec<String> {
    let (vanilla, ours) = pair.addresses();
    let dirs = [pair.vanilla.dir.clone(), pair.ours.dir.clone()];
    let servers: [&Path; 2] = [dirs[0].as_path(), dirs[1].as_path()];
    let mut failures = compare_scenarios((vanilla, None), (ours, None), "loot functions", &[(OPERATOR, edited)]);
    add_later("loot-functions", "broken", servers);
    failures.extend(compare_scenarios((vanilla, None), (ours, None), "broken loot functions", &[(OPERATOR, broken)]));
    failures
}

fn broken(session: &mut Session) {
    run_giving(session, BROKEN_COMMANDS, &gives(BROKEN_COMMANDS));
}

fn edited(session: &mut Session) {
    run_giving(session, COMMANDS, &gives(COMMANDS));
    run(session, OPENING);
    session.step("opens a chest whose loot names the opener", &[Sequence::default().click(MAIN_HAND, CHEST, Direction::Up, CHEST_TOP)], STEP);
    run(session, &["data get block 2 -60 0 Items"]);
}
