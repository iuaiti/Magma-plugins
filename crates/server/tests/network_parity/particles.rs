use std::net::SocketAddr;

use super::combat::{MEDIC, OPERATOR_STOPS, WATCHER_STOPS, command, creep};
use super::commands::suggest;
use super::party::{Party, compare_parties};
use super::players::OPERATOR;
use super::sight::short_view;

const WATCHED_COMMANDS: &[&str] = &[
    "particle flame",
    "particle flame ~ ~1 ~ 1 1 1 0.5 10",
    "particle flame 100 -60 0",
    "particle flame 100 -60 0 0 0 0 0 1 force",
    "particle flame 100 -60 0 0 0 0 0 1 normal",
    "particle flame ~ ~ ~ 0 0 0 0 0 force Medic",
    "particle flame ~ ~ ~ 0 0 0 0 0 normal @a",
    "particle flame ~ ~ ~ 0 0 0 0 0 normal Nobody",
    "particle flame 20 -60 0 0 0 0 0 2",
    "particle flame -40 -60 0 0 0 0 0 2 normal @a",
    "execute in minecraft:the_nether run particle flame 0 -60 0",
];
const ALONE_COMMANDS: &[&str] = &[
    "particle minecraft:nonexistent",
    "particle Flame",
    "particle flame{}",
    "particle flame{foo:1b}",
    "particle flame ~ ~ ~ ~ ~ ~ 0 1",
    "particle flame 1 -60 2 1 1 1 0 1",
    "particle flame ^ ^ ^1",
    "particle flame ~ ~ ~ 1 2 3 -1 1",
    "particle flame ~ ~ ~ 1 2 3 0 -1",
    "particle flame ~ ~ ~ 1 2",
    "particle dust",
    "particle dust{color:[1.0,0.0,0.0],scale:1.0}",
    "particle dust{color:16711680,scale:5}",
    "particle dust{color:[1,0],scale:1}",
    "particle dust{color:[1,0,0,1],scale:1}",
    "particle dust{color:\"red\",scale:1}",
    "particle dust{color:[0.5f,0.25d,2],scale:0.01}",
    "particle dust_color_transition{from_color:[1,0,0],to_color:[0,0,1],scale:2}",
    "particle dust_color_transition{from_color:[1,0,0]}",
    "particle entity_effect{color:[1,0,0,0.5]}",
    "particle entity_effect{color:-1}",
    "particle entity_effect{color:[1,0,0]}",
    "particle tinted_leaves{color:[0.1,0.2,0.3,1.0]}",
    "particle flash",
    "particle block{block_state:\"minecraft:stone\"}",
    "particle block{block_state:{id:\"minecraft:oak_stairs\",properties:{facing:\"east\",half:\"top\"}}}",
    "particle block{block_state:{id:\"oak_stairs\",properties:{facing:\"up\",shape:1}}}",
    "particle block{block_state:{id:\"oak_stairs\",properties:\"none\"}}",
    "particle block{block_state:\"nope\"}",
    "particle block_marker{block_state:{Name:\"stone\"}}",
    "particle block_marker{block_state:{id:\"nope\"}}",
    "particle falling_dust{block_state:5}",
    "particle dust_pillar{block_state:\"sand\"}",
    "particle block_crumble",
    "particle item{item:\"minecraft:diamond\"}",
    "particle item{item:{id:\"stone\",count:2,components:{\"minecraft:custom_name\":\"Rock\"}}}",
    "particle item{item:\"air\"}",
    "particle item{item:{id:\"stone\",count:100}}",
    "particle item{item:{id:\"stone\",components:{\"minecraft:custom_name\":{bad:1}}}}",
    "particle vibration{destination:{type:\"block\",pos:[1,2,3]},arrival_in_ticks:20}",
    "particle vibration{destination:{type:\"entity\",source_entity:[I;1,2,3,4]},arrival_in_ticks:20}",
    "particle vibration{destination:{type:\"nope\"},arrival_in_ticks:20}",
    "particle vibration{destination:{type:\"block\",pos:[1,2]}}",
    "particle trail{target:[1.0,2.0,3.0],color:[0,1,0],duration:10}",
    "particle trail{target:[1.0,2.0],color:65280,duration:0}",
    "particle shriek{delay:5}",
    "particle shriek{delay:\"soon\"}",
    "particle sculk_charge{roll:0.5}",
    "particle dragon_breath{power:2}",
    "particle dragon_breath",
    "particle effect{color:[1,0,0],power:2}",
    "particle instant_effect",
    "particle geyser{water_blocks:3}",
    "particle geyser_plume{water_blocks:-1}",
    "particle geyser_base{water_blocks:0,burst_impulse_base:1}",
    "particle geyser_poof{water_blocks:2,burst_impulse_base:0.5f}",
    "particle bubble_column_up",
    "particle bubble_column_up{pop_chance:0.25}",
    "particle bubble_column_up{pop_chance:2}",
    "particle current_down{radius:0.5}",
    "particle current_down",
    "particle current_down{radius:-1}",
    "particle dust{color:[1,0,0],scale:1 ~ ~ ~",
    "particle dust{color:[1,0,0],scale:1}x",
];
const PARTICLE_SUGGESTIONS: &[&str] = &[
    "/particle ",
    "/particle fla",
    "/particle minecraft:dust",
    "/particle dust{",
    "/particle flame ",
    "/particle flame ~ ~ ~ ",
    "/particle flame ~ ~ ~ 0 0 0 0 1 ",
    "/particle flame ~ ~ ~ 0 0 0 0 1 force ",
];

pub fn compare(vanilla: SocketAddr, ours: SocketAddr) -> Vec<String> {
    compare_parties((vanilla, None), (ours, None), "particle", show)
}

fn show(party: &mut Party<'_>) {
    party.join(OPERATOR);
    party.step(OPERATOR, "shortens view", &[short_view()]);
    creep(party, OPERATOR, &OPERATOR_STOPS);
    party.join(MEDIC);
    party.step(MEDIC, "shortens view", &[short_view()]);
    creep(party, MEDIC, &WATCHER_STOPS);
    for line in WATCHED_COMMANDS {
        command(party, OPERATOR, &[line]);
    }
    party.leave(MEDIC);
    for line in ALONE_COMMANDS {
        command(party, OPERATOR, &[line]);
    }
    suggest(party.session(OPERATOR), PARTICLE_SUGGESTIONS);
}
