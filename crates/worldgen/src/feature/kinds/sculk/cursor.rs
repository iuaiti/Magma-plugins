use calcite_data::{BlockState, Direction};
use calcite_physics::SupportType;

use super::behaviour::{discharge, spread_vein, use_charge};
use super::{Behaviour, SculkConfig, SculkLevel, available_faces, known};
use crate::feature::blocks::{flag, offset, shuffle};
use crate::feature::level::LevelReader;

const MAX_WORLDGEN_SPREAD_SQUARED: i32 = 144;

const NON_CORNER_NEIGHBOURS: [[i32; 3]; 18] = {
    let mut offsets = [[0; 3]; 18];
    let mut index = 0;
    let mut z = -1;
    while z <= 1 {
        let mut y = -1;
        while y <= 1 {
            let mut x = -1;
            while x <= 1 {
                if (x == 0 || y == 0 || z == 0) && !(x == 0 && y == 0 && z == 0) {
                    offsets[index] = [x, y, z];
                    index += 1;
                }
                x += 1;
            }
            y += 1;
        }
        z += 1;
    }
    offsets
};

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Cursor {
    pub position: [i32; 3],
    pub charge: i32,
    pub update_delay: i32,
    pub decay_delay: i32,
    pub facings: Option<u8>,
}

impl Cursor {
    pub fn new(position: [i32; 3], charge: i32) -> Cursor {
        Cursor { position, charge, update_delay: 0, decay_delay: 1, facings: None }
    }

    pub(super) fn is_unreasonable(&self, origin: [i32; 3]) -> bool {
        (0..3).map(|axis| (self.position[axis] - origin[axis]).abs()).max().expect("three axes") > super::spreader::MAX_CURSOR_DISTANCE
    }

    pub(super) fn merge_with(&mut self, other: &mut Cursor) {
        self.charge += other.charge;
        other.charge = 0;
        self.update_delay = self.update_delay.min(other.update_delay);
    }

    fn should_update<L: SculkLevel>(&self, level: &L, origin: [i32; 3], config: &SculkConfig) -> bool {
        self.charge > 0 && (config.world_generation || level.should_tick_blocks_at(origin))
    }

    pub(super) fn update<L: SculkLevel>(&mut self, level: &mut L, random: &mut L::Random, origin: [i32; 3], spread_veins: bool, config: &SculkConfig) {
        if !self.should_update(level, origin, config) {
            return;
        }
        if self.update_delay > 0 {
            self.update_delay -= 1;
            return;
        }
        let mut state = LevelReader::block(level, self.position);
        let mut kind = Behaviour::of(state);
        if spread_veins && spread_vein(level, random, kind, self.position, state, self.facings, config) {
            if kind.can_change_state_on_spread() {
                state = LevelReader::block(level, self.position);
                kind = Behaviour::of(state);
            }
            level.play_sound(self.position, known().spread_sound.into());
        }
        self.charge = use_charge(level, random, kind, self, origin, spread_veins, config);
        if self.charge <= 0 {
            discharge(level, random, kind, state, self.position);
            return;
        }
        match movement(level, self.position, random, origin, config) {
            Some(target) => {
                discharge(level, random, kind, state, self.position);
                self.position = target;
                state = LevelReader::block(level, target);
            }
            None if config.world_generation => {
                discharge(level, random, kind, state, self.position);
                self.charge = 0;
                return;
            }
            None => {}
        }
        if Behaviour::of(state) != Behaviour::Default {
            self.facings = Some(available_faces(state));
        }
        self.decay_delay = kind.updated_decay_delay(self.decay_delay);
        self.update_delay = 1;
    }
}

fn movement<L: SculkLevel>(level: &L, position: [i32; 3], random: &mut L::Random, origin: [i32; 3], config: &SculkConfig) -> Option<[i32; 3]> {
    let mut offsets = NON_CORNER_NEIGHBOURS;
    shuffle(&mut offsets, random);
    let mut target = position;
    for [dx, dy, dz] in offsets {
        let neighbour = offset(position, dx, dy, dz);
        if !can_move_to(origin, neighbour, config) {
            continue;
        }
        let state = LevelReader::block(level, neighbour);
        if Behaviour::of(state) == Behaviour::Default || !unobstructed(level, position, neighbour) {
            continue;
        }
        target = neighbour;
        if substrate_access(level, state, neighbour) {
            break;
        }
    }
    (target != position).then_some(target)
}

fn can_move_to(origin: [i32; 3], target: [i32; 3], config: &SculkConfig) -> bool {
    !config.world_generation || (origin[0] - target[0]).pow(2) + (origin[2] - target[2]).pow(2) <= MAX_WORLDGEN_SPREAD_SQUARED
}

fn unobstructed<L: LevelReader>(level: &L, from: [i32; 3], to: [i32; 3]) -> bool {
    let delta: [i32; 3] = std::array::from_fn(|axis| to[axis] - from[axis]);
    if delta.iter().map(|value| value.abs()).sum::<i32>() == 1 {
        return true;
    }
    let x = if delta[0] < 0 { Direction::West } else { Direction::East };
    let y = if delta[1] < 0 { Direction::Down } else { Direction::Up };
    let z = if delta[2] < 0 { Direction::North } else { Direction::South };
    let open = |direction: Direction| {
        let test = direction.relative(from);
        !level.face_sturdy(level.block(test), test, direction.opposite(), SupportType::Full)
    };
    if delta[0] == 0 {
        open(y) || open(z)
    } else if delta[1] == 0 {
        open(x) || open(z)
    } else {
        open(x) || open(y)
    }
}

fn substrate_access<L: LevelReader>(level: &L, state: BlockState, position: [i32; 3]) -> bool {
    state.block() == known().vein
        && Direction::ALL
            .iter()
            .any(|direction| flag(state, direction.name()) && known().replaceable.contains(level.block(direction.relative(position)).block()))
}
