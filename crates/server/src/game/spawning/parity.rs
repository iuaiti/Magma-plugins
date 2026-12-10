use std::cell::Cell;
use std::path::Path;

use calcite_data::{mob_category, poi_types};
use calcite_nbt::{Compound, Tag};
use calcite_parity::{compare_lines, run_java};
use calcite_random::{LegacyRandom, RandomSource};
use calcite_world::Clocks;
use calcite_worldgen::seeding::AnyRandom;
use calcite_worldgen::template::Conditions;

use super::custom::{CustomRules, CustomSpawners, CustomWorld, Watcher};
use super::generation::spawn_original_mobs;
use super::natural::{Budget, Spawning};
use super::state::{NearPlayers, SpawnPlayer};
use crate::game::entities::mob::{cube_size, fish_of};
use crate::game::entities::{Behavior, Entities};
use crate::physics::Aabb;
use crate::world::shell::{Shell, state};
use crate::world::{Level, OriginalSpawn, registry_entries};

const MANIFEST_DIR: &str = env!("CARGO_MANIFEST_DIR");
const SCRIPT: &str = include_str!("../../../tests/spawning.txt");
const WORLD_CLOCKS: &str = "minecraft:world_clock";
const PEACEFUL: u8 = 0;
const UNTURNED: &str = "minecraft:camel_husk";
const DUMP: &str = "PARITY_DUMP";
const PASSENGERS: &str = "Passengers";

struct Unlimited;

impl Budget for Unlimited {
    fn can_spawn(&mut self, _level: &Level, _kind: usize, _block: [i32; 3]) -> bool {
        true
    }

    fn after_spawn(&mut self, _level: &Level, _players: &NearPlayers, _kind: usize, _block: [i32; 3]) {}
}

struct Scenario {
    name: String,
    shell: Shell,
    entities: Entities,
    players: Vec<SpawnPlayer>,
    respawn: [i32; 3],
    difficulty: u8,
    rest: i32,
    generated: usize,
    ids: Cell<i32>,
    out: Vec<String>,
}

fn bits(tag: &Compound, key: &str) -> Vec<u64> {
    tag.list(key).unwrap_or(&[]).iter().map(|value| match value {
        Tag::Double(value) => value.to_bits(),
        Tag::Float(value) => u64::from(value.to_bits()),
        _ => panic!("{key} holds numbers"),
    }).collect()
}

fn mob_line(label: &str, tag: &Compound) -> String {
    let position = bits(tag, "Pos").iter().map(|value| (*value as i64).to_string()).collect::<Vec<_>>().join(",");
    let yaw = bits(tag, "Rotation")[0] as u32 as i32;
    let baby = tag.int("Age").is_some_and(|age| age < 0);
    format!("{label} mob {} {position} yaw={yaw} baby={baby}", tag.string("id").unwrap_or(""))
}

fn push_tree(out: &mut Vec<String>, label: &str, tag: &Compound) -> usize {
    out.push(mob_line(label, tag));
    let riders = tag.list(PASSENGERS).unwrap_or(&[]);
    1 + riders.iter().map(|rider| match rider {
        Tag::Compound(rider) => push_tree(out, label, rider),
        _ => panic!("passengers are compounds"),
    }).sum::<usize>()
}

impl Scenario {
    fn spawn(&mut self, label: &str, act: impl FnOnce(&mut Spawning)) {
        let players = NearPlayers::only(self.players.clone());
        let clocks = Clocks::load(None, registry_entries(WORLD_CLOCKS).expect("world clocks are synchronized")).value;
        let mut spawning = Spawning {
            level: &mut self.shell.level,
            respawn: Some(self.respawn),
            entities: &mut self.entities,
            players: &players,
            difficulty: self.difficulty,
            clocks: &clocks,
            ids: &self.ids,
            spawned: Vec::new(),
        };
        act(&mut spawning);
        for id in spawning.spawned {
            let entity = self.entities.get(id).expect("spawned mobs stay in the store");
            let Behavior::Mob(mob) = &entity.behavior else {
                unreachable!("natural spawns are mobs");
            };
            let baby = mob.baby();
            let [x, y, z] = entity.body.position.map(|axis| axis.to_bits() as i64);
            let name = entity.definition().name;
            let size = cube_size(mob);
            let yaw = match size {
                Some(size) if size != 1 => "masked".to_owned(),
                _ if name == UNTURNED => "unturned".to_owned(),
                _ => (entity.body.rotation[0].to_bits() as i32).to_string(),
            };
            let size = size.map(|size| format!(" size={size}")).unwrap_or_default();
            self.out.push(format!("{label} mob {name} {x},{y},{z} yaw={yaw} baby={baby}{size}"));
        }
        let next = self.shell.level.random.next_long();
        self.out.push(format!("{label} random={next}"));
    }

    fn generate(&mut self, chunk: (i32, i32), seed: i64) {
        let label = format!("{} generate {},{} seed={seed}", self.name, chunk.0, chunk.1);
        let mut random = AnyRandom::Legacy(std::mem::replace(&mut self.shell.level.random, LegacyRandom::new(0)));
        let level = &self.shell.level;
        let loaded = level.loaded_chunk(chunk.0, chunk.1).expect("the shell's chunks are loaded");
        let biome = loaded.biome([chunk.0 << 4, 0, chunk.1 << 4]);
        let biomes = move |_: [i32; 3]| biome;
        let spawn = OriginalSpawn {
            level,
            chunk: level.loaded_chunk(chunk.0, chunk.1).expect("the shell's chunks are loaded"),
            biomes: &biomes,
            region_random: &mut random,
            seed,
            pos: chunk,
            conditions: Conditions { difficulty: self.difficulty, clock_time: 0, moon_brightness: 0.0, game_time: 0, spawning_monsters: true, dimension: calcite_worldgen::names::intern(&level.name) },
        };
        let spawned = spawn_original_mobs(spawn);
        for tag in &spawned.tags {
            self.generated += push_tree(&mut self.out, &label, tag);
        }
        let AnyRandom::Legacy(back) = random else {
            unreachable!("the shell's random is legacy");
        };
        *self.shell.level.random = back;
        let next = self.shell.level.random.next_long();
        self.out.push(format!("{label} random={next}"));
    }

    fn custom(&mut self) {
        let label = format!("{} custom", self.name);
        let watchers: Vec<Watcher> = self
            .players
            .iter()
            .map(|player| Watcher { block: player.position.map(|value| value.floor() as i32), spectator: false, alive: true, rest: self.rest })
            .collect();
        let clocks = Clocks::load(None, registry_entries(WORLD_CLOCKS).expect("world clocks are synchronized")).value;
        let rules = CustomRules { difficulty: self.difficulty, spawn_enemies: true, spawn_phantoms: true, spawn_patrols: true, clocks: &clocks };
        let before = self.ids.get();
        let mut world = CustomWorld { level: &mut self.shell.level, entities: &mut self.entities, watchers: &watchers, ids: &self.ids, rules, spawned: Vec::new() };
        CustomSpawners::new().tick(&mut world);
        for id in world.spawned {
            self.entities.take(id);
        }
        let next = self.shell.level.random.next_long();
        self.out.push(format!("{label} ids={} random={next}", self.ids.get() - before));
    }
}

fn number(words: &[&str], index: usize) -> i32 {
    words[index].parse().unwrap_or_else(|_| panic!("{} is a number", words[index]))
}

fn category(name: &str) -> usize {
    mob_category(name).unwrap_or_else(|| panic!("{name} is a mob category"))
}

fn run_script(script: &str) -> Vec<String> {
    let mut out = Vec::new();
    let mut current: Option<Scenario> = None;
    for line in script.lines() {
        let text = line.split('#').next().unwrap_or("").trim();
        if text.is_empty() {
            continue;
        }
        let words: Vec<&str> = text.split_whitespace().collect();
        if words[0] == "scenario" {
            if let Some(done) = current.take() {
                out.extend(done.out);
            }
            current = Some(Scenario {
                name: words[1].to_owned(),
                shell: Shell::with(words[2], words[3], number(&words, 4)),
                entities: Entities::default(),
                players: Vec::new(),
                respawn: [1000, 0, 1000],
                difficulty: PEACEFUL,
                rest: 0,
                generated: 0,
                ids: Cell::new(0),
                out: Vec::new(),
            });
            continue;
        }
        let scenario = current.as_mut().expect("commands follow a scenario");
        let pos = |first: usize| [number(&words, first), number(&words, first + 1), number(&words, first + 2)];
        match words[0] {
            "fill" => {
                let (from, to, filler) = (pos(1), pos(4), state(words[7]));
                for y in from[1]..=to[1] {
                    for z in from[2]..=to[2] {
                        for x in from[0]..=to[0] {
                            scenario.shell.raw_set([x, y, z], filler);
                        }
                    }
                }
            }
            "set" => scenario.shell.raw_set(pos(1), state(words[4])),
            "start" => scenario.shell.start(),
            "seed" => *scenario.shell.level.random = LegacyRandom::new(words[1].parse().expect("a seed is a long")),
            "worldseed" => scenario.shell.level.world_seed = words[1].parse().expect("a world seed is a long"),
            "difficulty" => scenario.difficulty = number(&words, 1) as u8,
            "rest" => scenario.rest = number(&words, 1),
            "darken" => scenario.shell.level.sky_darken = number(&words, 1),
            "poi" => {
                let kind = poi_types().iter().position(|kind| kind.name == words[1]).expect("a vanilla point of interest type");
                scenario.shell.level.poi.borrow_mut().add(pos(2), kind as u16);
            }
            "claim" => {
                let claimed = pos(1);
                scenario.shell.level.poi.borrow_mut().take(&|_| true, |_, at| at == claimed, claimed, 1);
            }
            "hut" => scenario.shell.add_hut([number(&words, 1), number(&words, 2)], words[3].parse().expect("a hut seed is a long")),
            "generate" => scenario.generate((number(&words, 1), number(&words, 2)), words[3].parse().expect("a world seed is a long")),
            "custom" => scenario.custom(),
            "time" => {}
            "player" => {
                let position: [f64; 3] = [1, 2, 3].map(|index| words[index].parse().expect("a player coordinate"));
                scenario.players.push(SpawnPlayer { connection: None, position, area: Aabb::new(position, position), spectator: false, creative: false, alive: true });
            }
            "respawn" => scenario.respawn = pos(1),
            "position" => {
                let label = format!("{} position {},{},{}", scenario.name, words[2], words[3], words[4]);
                let (kind, start) = (category(words[1]), pos(2));
                scenario.spawn(&label, |spawning| {
                    spawning.spawn_category_for_position(&mut Unlimited, kind, (start[0] >> 4, start[2] >> 4), start);
                });
            }
            "chunk" => {
                let label = format!("{} chunk {},{}", scenario.name, words[2], words[3]);
                let (kind, chunk) = (category(words[1]), (number(&words, 2), number(&words, 3)));
                scenario.spawn(&label, |spawning| spawning.spawn_category_for_chunk(&mut Unlimited, kind, chunk));
            }
            "golem" => {
                let label = format!("{} golem {},{},{}", scenario.name, words[1], words[2], words[3]);
                let start = pos(1);
                scenario.spawn(&label, |spawning| {
                    spawning.try_spawn_golem(start);
                });
            }
            "schools" => {
                for (index, entity) in scenario.entities.members_in_order().enumerate() {
                    if let Some(fish) = fish_of(entity).filter(|fish| fish.schooling()) {
                        scenario.out.push(format!("{} school {index} follower={} followed={}", scenario.name, fish.leader.is_some(), fish.school_size > 1));
                    }
                }
            }
            "end" => {
                let count = scenario.entities.members_in_order().count() + scenario.generated;
                scenario.out.push(format!("{} end mobs={count}", scenario.name));
            }
            other => panic!("unknown spawning script command {other}"),
        }
    }
    if let Some(done) = current {
        out.extend(done.out);
    }
    out
}

#[test]
fn natural_spawning_matches_vanilla() {
    let vanilla = run_java(MANIFEST_DIR, "tests/SpawnParity.java", &[], SCRIPT.as_bytes());
    let ours = run_script(SCRIPT);
    if let Ok(folder) = std::env::var(DUMP) {
        std::fs::create_dir_all(&folder).expect("the dump folder can be made");
        std::fs::write(Path::new(&folder).join("spawning.vanilla"), vanilla.join("\n")).expect("the vanilla lines can be written");
        std::fs::write(Path::new(&folder).join("spawning.ours"), ours.join("\n")).expect("our lines can be written");
    }
    compare_lines(&vanilla, &ours);
}
