use std::net::SocketAddr;
use std::time::Duration;

use super::farm::{alone, commands, freeze};
use super::interaction::select;
use super::mobs::{sneak_on, use_on};
use super::party::{Party, compare_parties};
use super::players::{OPERATOR, uuid_array};

pub const GROUP: &str = "gear-shearing";

const SETTLE: Duration = Duration::from_millis(1000);
const SHEARS: i16 = 0;
const SADDLE: &str = r#"{id:"minecraft:saddle"}"#;
const CURSED_ARMOR: &str = r#"{id:"minecraft:wolf_armor",components:{"minecraft:enchantments":{"minecraft:binding_curse":1}}}"#;
const STRANGER: &str = "[I;1,2,3,4]";

const SETUP: &[&str] = &[
    "fill ~1 ~-1 ~-5 ~8 ~-1 ~5 minecraft:stone",
    "gamemode survival",
    "clear @s",
    "item replace entity @s hotbar.0 with minecraft:shears",
];

fn herd() -> Vec<String> {
    let owner = uuid_array(OPERATOR);
    vec![
        format!("summon horse ~3 ~ ~2 {{NoAI:1b,UUID:[I;7,12,1,1],Tame:1b,Owner:{owner},Tags:[\"geared\"],equipment:{{saddle:{SADDLE},body:{{id:\"minecraft:iron_horse_armor\"}}}}}}"),
        format!("summon pig ~3 ~ ~-2 {{NoAI:1b,Silent:1b,UUID:[I;7,12,1,2],Tags:[\"quiet\"],equipment:{{saddle:{SADDLE}}}}}"),
        format!("summon pig ~5 ~ ~ {{NoAI:1b,UUID:[I;7,12,1,3],Tags:[\"ridden\"],equipment:{{saddle:{SADDLE}}},Passengers:[{{id:\"minecraft:chicken\",NoAI:1b,Silent:1b}}]}}"),
        format!("summon wolf ~1 ~ ~3 {{NoAI:1b,UUID:[I;7,12,1,4],Owner:{owner},Tags:[\"mine\"],equipment:{{body:{{id:\"minecraft:wolf_armor\"}}}}}}"),
        format!("summon wolf ~1 ~ ~-3 {{NoAI:1b,UUID:[I;7,12,1,5],Owner:{STRANGER},Tags:[\"theirs\"],equipment:{{body:{{id:\"minecraft:wolf_armor\"}}}}}}"),
        format!("summon llama ~4 ~ ~4 {{NoAI:1b,UUID:[I;7,12,1,6],Tame:1b,Owner:{owner},Tags:[\"decked\"],equipment:{{body:{{id:\"minecraft:red_carpet\"}}}}}}"),
        format!("summon wolf ~2 ~ ~ {{NoAI:1b,UUID:[I;7,12,1,7],Owner:{owner},Tags:[\"cursed\"],equipment:{{body:{CURSED_ARMOR}}}}}"),
    ]
}

const HORSE: usize = 0;
const QUIET_PIG: usize = 1;
const RIDDEN_PIG: usize = 2;
const MY_WOLF: usize = 3;
const THEIR_WOLF: usize = 4;
const LLAMA: usize = 5;
const CURSED_WOLF: usize = 6;

const SURVIVAL_LOOKS: &[&str] = &[
    "data get entity @e[tag=geared,limit=1] equipment",
    "data get entity @e[tag=quiet,limit=1] equipment",
    "data get entity @e[tag=ridden,limit=1] equipment",
    "data get entity @e[tag=mine,limit=1] equipment",
    "data get entity @e[tag=theirs,limit=1] equipment",
    "data get entity @e[tag=decked,limit=1] equipment",
    "data get entity @e[tag=cursed,limit=1] equipment",
    "data get entity @e[tag=cursed,limit=1] Sitting",
    "execute if entity @e[type=item]",
    "data get entity @s SelectedItem",
];
const CREATIVE: &[&str] = &["gamemode creative"];
const CREATIVE_LOOKS: &[&str] = &[
    "data get entity @e[tag=cursed,limit=1] equipment",
    "execute if entity @e[type=item]",
    "data get entity @s SelectedItem",
];
const CLEAN_UP: &[&str] = &["kill @e[type=item]"];
const HERD_TICK: &[&str] = &["tick step 1"];
const INLINE_GEAR: &str = r#"item replace entity @e[tag=inline,limit=1] armor.body with minecraft:stick[equippable={slot:"body",equip_sound:{sound_id:"custom:equip"},can_be_sheared:true,shearing_sound:{sound_id:"custom:snip",range:8f}}]"#;
const INLINE_TOTEM: &str = r#"item replace entity @e[tag=inline,limit=1] weapon.offhand with minecraft:totem_of_undying[death_protection={death_effects:[{type:"play_sound",sound:{sound_id:"custom:saved"}}]}]"#;
const INLINE_LOOKS: &[&str] = &["data get entity @e[tag=inline,limit=1] equipment", "execute if entity @e[type=item]"];
const SAVED: &[&str] = &["damage @e[tag=inline,limit=1] 100 minecraft:generic", "data get entity @e[tag=inline,limit=1] Health"];

const DROP_LOOKS: &[&str] = &["data get entity @e[type=item,limit=1] Pos", "kill @e[type=item]"];

fn shaped() -> Vec<(&'static str, String)> {
    vec![
        ("a baby pig", format!("summon pig ~2 ~ ~1 {{NoAI:1b,Silent:1b,Age:-24000,UUID:[I;7,12,2,1],equipment:{{saddle:{SADDLE}}}}}")),
        ("a baby horse", format!("summon horse ~2 ~ ~-1 {{NoAI:1b,Silent:1b,Age:-24000,UUID:[I;7,12,2,2],equipment:{{saddle:{SADDLE}}}}}")),
        ("a baby donkey", format!("summon donkey ~1 ~ ~2 {{NoAI:1b,Silent:1b,Age:-24000,UUID:[I;7,12,2,3],equipment:{{saddle:{SADDLE}}}}}")),
        ("a baby llama", "summon llama ~1 ~ ~-2 {NoAI:1b,Silent:1b,Age:-24000,UUID:[I;7,12,2,4],equipment:{body:{id:\"minecraft:red_carpet\"}}}".to_owned()),
        ("a sitting camel", format!("summon camel ~3 ~ ~1 {{NoAI:1b,Silent:1b,LastPoseTick:-1L,UUID:[I;7,12,2,5],equipment:{{saddle:{SADDLE}}}}}")),
        ("a sitting baby camel", format!("summon camel ~3 ~ ~-1 {{NoAI:1b,Silent:1b,Age:-24000,LastPoseTick:-1L,UUID:[I;7,12,2,6],equipment:{{saddle:{SADDLE}}}}}")),
        ("a baby strider", format!("summon strider ~2 ~ ~3 {{NoAI:1b,Silent:1b,Age:-24000,UUID:[I;7,12,2,7],equipment:{{saddle:{SADDLE}}}}}")),
        ("a grown pig", format!("summon pig ~2 ~ ~-3 {{NoAI:1b,Silent:1b,UUID:[I;7,12,2,8],attributes:[{{id:\"minecraft:scale\",base:1.5d}}],equipment:{{saddle:{SADDLE}}}}}")),
        ("a small baby zombie horse", format!("summon zombie_horse ~1 ~ ~1 {{NoAI:1b,Silent:1b,Age:-24000,UUID:[I;7,12,2,9],attributes:[{{id:\"minecraft:scale\",base:0.75d}}],equipment:{{saddle:{SADDLE}}}}}")),
    ]
}

fn shapes(party: &mut Party<'_>) {
    for (name, summon) in shaped() {
        let mob = commands(party, &[summon.as_str()], SETTLE);
        party.step_for(OPERATOR, &format!("shears the gear off {name}"), &[use_on(mob[0])], SETTLE);
        commands(party, DROP_LOOKS, SETTLE);
    }
}

pub fn compare(vanilla: SocketAddr, ours: SocketAddr) -> Vec<String> {
    compare_parties((vanilla, None), (ours, None), GROUP, strip)
}

fn strip(party: &mut Party<'_>) {
    alone(party);
    commands(party, SETUP, SETTLE);
    freeze(party);
    let mut herd_ids = Vec::new();
    for summon in herd() {
        herd_ids.extend(commands(party, &[summon.as_str()], SETTLE));
    }
    party.step_for(OPERATOR, "takes the shears", &[select(SHEARS)], SETTLE);
    party.step_for(OPERATOR, "shears the armor off a horse", &[use_on(herd_ids[HORSE])], SETTLE);
    party.step_for(OPERATOR, "shears the saddle off it", &[use_on(herd_ids[HORSE])], SETTLE);
    party.step_for(OPERATOR, "sneaks with shears on a saddled pig", &[sneak_on(herd_ids[QUIET_PIG])], SETTLE);
    party.step_for(OPERATOR, "shears the saddle off a silent pig", &[use_on(herd_ids[QUIET_PIG])], SETTLE);
    party.step_for(OPERATOR, "uses shears on a ridden pig", &[use_on(herd_ids[RIDDEN_PIG])], SETTLE);
    party.step_for(OPERATOR, "shears the armor off an owned wolf", &[use_on(herd_ids[MY_WOLF])], SETTLE);
    party.step_for(OPERATOR, "uses shears on another player's wolf", &[use_on(herd_ids[THEIR_WOLF])], SETTLE);
    party.step_for(OPERATOR, "shears the carpet off a llama", &[use_on(herd_ids[LLAMA])], SETTLE);
    party.step_for(OPERATOR, "uses shears on a wolf in cursed armor", &[use_on(herd_ids[CURSED_WOLF])], SETTLE);
    commands(party, SURVIVAL_LOOKS, SETTLE);
    commands(party, CREATIVE, SETTLE);
    party.step_for(OPERATOR, "shears the cursed armor in creative", &[use_on(herd_ids[CURSED_WOLF])], SETTLE);
    commands(party, CREATIVE_LOOKS, SETTLE);
    commands(party, CLEAN_UP, SETTLE);
    inline_sounds(party);
    shapes(party);
}

fn inline_sounds(party: &mut Party<'_>) {
    commands(party, HERD_TICK, SETTLE);
    let summon = format!("summon wolf ~2 ~ ~-4 {{NoAI:1b,UUID:[I;7,12,1,8],Owner:{},Tags:[\"inline\"]}}", uuid_array(OPERATOR));
    let wolf = commands(party, &[summon.as_str(), "tick step 1", INLINE_GEAR], SETTLE);
    party.step_for(OPERATOR, "shears inline gear off a wolf", &[use_on(wolf[0])], SETTLE);
    commands(party, INLINE_LOOKS, SETTLE);
    commands(party, &[INLINE_TOTEM], SETTLE);
    commands(party, SAVED, SETTLE);
    commands(party, CLEAN_UP, SETTLE);
}
