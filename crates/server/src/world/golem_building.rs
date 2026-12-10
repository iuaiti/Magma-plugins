use calcite_data::{Block, BlockState, Direction};

use super::Level;
use super::blocks::{Pos, UPDATE_CLIENTS};
use super::interaction::{Effect, chest_from_copper_block, copper_weather_state, facing};
use crate::world::destroy_event::DESTROY_BLOCK;

const CARVED_PUMPKIN: &str = "minecraft:carved_pumpkin";
const JACK_O_LANTERN: &str = "minecraft:jack_o_lantern";
const SNOW_BLOCK: &str = "minecraft:snow_block";
const IRON_BLOCK: &str = "minecraft:iron_block";
const SNOW_GOLEM: &str = "minecraft:snow_golem";
const IRON_GOLEM: &str = "minecraft:iron_golem";
const COPPER_GOLEM: &str = "minecraft:copper_golem";
const COPPER_TAG: &str = "minecraft:copper";
const WITHER: &str = "minecraft:wither";
const WITHER_SKULL: &str = "minecraft:wither_skeleton_skull";
const WITHER_WALL_SKULL: &str = "minecraft:wither_skeleton_wall_skull";
const WITHER_BASE: &str = "minecraft:wither_summon_base_blocks";
const SPAWN_LIFT: f64 = 0.05;
const WITHER_SPAWN_LIFT: f64 = 0.55;
const WITHER_DISPENSE_DEPTH: i32 = 2;
const ALONG_X: f32 = 0.0;
const ALONG_Z: f32 = 90.0;

#[derive(Clone, Copy)]
enum Cell {
    Pumpkin,
    Snow,
    Iron,
    Copper,
    Skull,
    SoulBase,
    Air,
    Any,
}

struct Pattern {
    rows: &'static [&'static [Cell]],
    golem: &'static str,
    spawn: [i32; 2],
    player_created: bool,
}

const SNOW_GOLEM_PATTERN: Pattern = Pattern { rows: &[&[Cell::Pumpkin], &[Cell::Snow], &[Cell::Snow]], golem: SNOW_GOLEM, spawn: [0, 2], player_created: false };
const IRON_GOLEM_PATTERN: Pattern = Pattern {
    rows: &[&[Cell::Air, Cell::Pumpkin, Cell::Air], &[Cell::Iron, Cell::Iron, Cell::Iron], &[Cell::Air, Cell::Iron, Cell::Air]],
    golem: IRON_GOLEM,
    spawn: [1, 2],
    player_created: true,
};
const COPPER_GOLEM_PATTERN: Pattern = Pattern { rows: &[&[Cell::Pumpkin], &[Cell::Copper]], golem: COPPER_GOLEM, spawn: [0, 0], player_created: false };
const SNOW_GOLEM_BASE: Pattern = Pattern { rows: &[&[Cell::Any], &[Cell::Snow], &[Cell::Snow]], ..SNOW_GOLEM_PATTERN };
const IRON_GOLEM_BASE: Pattern =
    Pattern { rows: &[&[Cell::Air, Cell::Any, Cell::Air], &[Cell::Iron, Cell::Iron, Cell::Iron], &[Cell::Air, Cell::Iron, Cell::Air]], ..IRON_GOLEM_PATTERN };
const COPPER_GOLEM_BASE: Pattern = Pattern { rows: &[&[Cell::Any], &[Cell::Copper]], ..COPPER_GOLEM_PATTERN };
const WITHER_PATTERN: Pattern = Pattern {
    rows: &[&[Cell::Skull, Cell::Skull, Cell::Skull], &[Cell::SoulBase, Cell::SoulBase, Cell::SoulBase], &[Cell::Air, Cell::SoulBase, Cell::Air]],
    golem: WITHER,
    spawn: [1, 2],
    player_created: false,
};
const WITHER_BASE_PATTERN: Pattern = Pattern {
    rows: &[&[Cell::Any, Cell::Any, Cell::Any], &[Cell::SoulBase, Cell::SoulBase, Cell::SoulBase], &[Cell::Air, Cell::SoulBase, Cell::Air]],
    golem: WITHER,
    spawn: [1, 2],
    player_created: false,
};

pub struct BuiltGolem {
    pub kind: &'static str,
    pub position: [f64; 3],
    pub player_created: bool,
    pub boss_rotation: Option<f32>,
    pub weather: Option<usize>,
}

pub struct ReleasedGolem {
    pub pos: Pos,
    pub facing: Direction,
    pub name: Option<calcite_nbt::Tag>,
}

struct Found {
    origin: Pos,
    forwards: Direction,
    up: Direction,
}

fn cross([ax, ay, az]: [i32; 3], [bx, by, bz]: [i32; 3]) -> [i32; 3] {
    [ay * bz - az * by, az * bx - ax * bz, ax * by - ay * bx]
}

fn translate(origin: Pos, forwards: Direction, up: Direction, right: i32, down: i32) -> Pos {
    let ahead = forwards.offset();
    let upward = up.offset();
    let side = cross(ahead, upward);
    std::array::from_fn(|axis| origin[axis] + upward[axis] * -down + side[axis] * right)
}

fn holds(cell: Cell, state: BlockState) -> bool {
    let name = state.block().name();
    match cell {
        Cell::Pumpkin => name == CARVED_PUMPKIN || name == JACK_O_LANTERN,
        Cell::Snow => name == SNOW_BLOCK,
        Cell::Iron => name == IRON_BLOCK,
        Cell::Copper => state.is_in_tag(COPPER_TAG),
        Cell::Skull => name == WITHER_SKULL || name == WITHER_WALL_SKULL,
        Cell::SoulBase => super::interaction::has_tag(state, WITHER_BASE),
        Cell::Air => state.is_air(),
        Cell::Any => true,
    }
}

pub fn is_pumpkin_head(state: BlockState) -> bool {
    holds(Cell::Pumpkin, state)
}

impl Pattern {
    fn width(&self) -> i32 {
        self.rows[0].len() as i32
    }

    fn height(&self) -> i32 {
        self.rows.len() as i32
    }

    fn cells(&self) -> impl Iterator<Item = (i32, i32, Cell)> + '_ {
        (0..self.width()).flat_map(move |x| (0..self.height()).map(move |y| (x, y, self.rows[y as usize][x as usize])))
    }
}

impl Level {
    fn pattern_cell(&self, pos: Pos) -> Option<BlockState> {
        self.has_chunk_at(pos).then(|| self.block(pos))
    }

    fn matches(&self, pattern: &Pattern, origin: Pos, forwards: Direction, up: Direction) -> bool {
        pattern
            .cells()
            .all(|(x, y, cell)| matches!(cell, Cell::Any) || self.pattern_cell(translate(origin, forwards, up, x, y)).is_some_and(|state| holds(cell, state)))
    }

    pub fn can_spawn_golem(&self, pos: Pos) -> bool {
        [&SNOW_GOLEM_BASE, &IRON_GOLEM_BASE, &COPPER_GOLEM_BASE].into_iter().any(|pattern| self.find(pattern, pos).is_some())
    }

    fn find(&self, pattern: &Pattern, [x, y, z]: Pos) -> Option<Found> {
        let reach = pattern.width().max(pattern.height());
        for dz in 0..reach {
            for dy in 0..reach {
                for dx in 0..reach {
                    let origin = [x + dx, y + dy, z + dz];
                    for forwards in Direction::ALL {
                        for up in Direction::ALL.into_iter().filter(|&up| up != forwards && up != forwards.opposite()) {
                            if self.matches(pattern, origin, forwards, up) {
                                return Some(Found { origin, forwards, up });
                            }
                        }
                    }
                }
            }
        }
        None
    }

    pub(in crate::world) fn carved_pumpkin_placed(&mut self, state: BlockState, pos: Pos, old: BlockState) {
        if old.block() == state.block() {
            return;
        }
        for pattern in [&SNOW_GOLEM_PATTERN, &IRON_GOLEM_PATTERN, &COPPER_GOLEM_PATTERN] {
            if let Some(found) = self.find(pattern, pos) {
                return self.build_golem(pattern, &found);
            }
        }
    }

    pub(in crate::world) fn wither_skull_placed(&mut self, pos: Pos, peaceful: bool) {
        if pos[1] < self.min_y() || peaceful {
            return;
        }
        if let Some(found) = self.find(&WITHER_PATTERN, pos) {
            self.build_golem(&WITHER_PATTERN, &found);
        }
    }

    pub(in crate::world) fn can_spawn_wither(&self, pos: Pos, peaceful: bool) -> bool {
        pos[1] >= self.min_y() + WITHER_DISPENSE_DEPTH && !peaceful && self.find(&WITHER_BASE_PATTERN, pos).is_some()
    }

    fn build_golem(&mut self, pattern: &Pattern, found: &Found) {
        let cells: Vec<(Pos, BlockState)> = pattern
            .cells()
            .map(|(x, y, _)| translate(found.origin, found.forwards, found.up, x, y))
            .map(|pos| (pos, self.block(pos)))
            .collect();
        for &(pos, state) in &cells {
            self.set_block(pos, BlockState::AIR, UPDATE_CLIENTS);
            self.level_event(DESTROY_BLOCK, pos, i32::from(state.id()));
        }
        let [x, y, z] = translate(found.origin, found.forwards, found.up, pattern.spawn[0], pattern.spawn[1]);
        let boss = pattern.golem == WITHER;
        let lift = if boss { WITHER_SPAWN_LIFT } else { SPAWN_LIFT };
        let position = [f64::from(x) + 0.5, f64::from(y) + lift, f64::from(z) + 0.5];
        let boss_rotation = boss.then(|| if found.forwards.offset()[0] != 0 { ALONG_X } else { ALONG_Z });
        let weather = (pattern.golem == COPPER_GOLEM).then(|| copper_weather_state(cells[1].1.block()));
        self.queue_effect(Effect::Golem(Box::new(BuiltGolem { kind: pattern.golem, position, player_created: pattern.player_created, weather, boss_rotation })));
        let air = Block::from_name("minecraft:air").expect("vanilla has air");
        for &(pos, _) in &cells {
            self.update_neighbors_at(pos, air);
        }
        if weather.is_some() {
            self.replace_copper_with_chest(cells[0].1, cells[1]);
        }
    }

    fn replace_copper_with_chest(&mut self, pumpkin: BlockState, (pos, copper): (Pos, BlockState)) {
        let Some(facing_direction) = facing(pumpkin) else {
            return;
        };
        let chest = chest_from_copper_block(self, copper.block(), facing_direction, pos);
        self.set_block(pos, chest, UPDATE_CLIENTS);
    }
}
