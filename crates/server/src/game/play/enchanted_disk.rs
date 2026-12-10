use calcite_data::{Block, BlockState, Disk, DiskTest, GameEvent, LevelValue};
use calcite_java::mth::floor;

use super::PlayListener;
use super::enchanted_location::Grounds;
use crate::physics::Aabb;
use crate::world::Level;
use crate::world::blocks::UPDATE_ALL;
use crate::world::game_events::{Context, Source};
use crate::world::interaction::has_tag;

const CENTER: f64 = 0.5;

fn placed_state(disk: &Disk) -> BlockState {
    let block = u16::try_from(disk.block).ok().and_then(Block::from_id).expect("disk blocks are registered");
    disk.properties
        .iter()
        .try_fold(block.default_state(), |state, (property, value)| state.with_named(property, value))
        .expect("disk states name real properties")
}

fn offset(pos: [i32; 3], by: [i32; 3]) -> [i32; 3] {
    std::array::from_fn(|axis| pos[axis] + by[axis])
}

fn holds(level: &Level, obstacles: &[Aabb], test: &DiskTest, pos: [i32; 3]) -> bool {
    match test {
        DiskTest::All(tests) => tests.iter().all(|test| holds(level, obstacles, test, pos)),
        DiskTest::BlockTag { offset: by, tag } => has_tag(level.block(offset(pos, *by)), tag),
        DiskTest::Blocks { offset: by, blocks } => blocks.contains(&u32::from(level.block(offset(pos, *by)).block().id())),
        DiskTest::Fluids { offset: by, fluids, state } => {
            let fluid = level.block(offset(pos, *by)).fluid_state();
            fluids.contains(&fluid.kind().id()) && state.matches(fluid)
        }
        DiskTest::Unobstructed { .. } => {
            let cell = Aabb::of_block(pos);
            !obstacles.iter().any(|obstacle| obstacle.intersects(&cell))
        }
    }
}

pub fn disk_reach(position: [f64; 3]) -> Aabb {
    let [x, y, z] = position;
    Aabb::new([x - 18.0, y - 3.0, z - 18.0], [x + 18.0, y + 3.0, z + 18.0])
}

impl PlayListener {
    pub(super) fn replace_disk(&mut self, disk: &Disk, enchantment_level: i32, grounds: &mut Grounds) {
        let source = self.vibration_source();
        let (level, position, obstacles) = (self.level, self.position(), grounds.obstacles);
        grounds.shared.world.reading_loaded(level, |world| {
            for pos in disk_positions((&disk.radius, &disk.height), disk.offset, enchantment_level, position) {
                if disk.predicate.as_ref().is_none_or(|test| holds(&world.levels[level], obstacles, test, pos)) {
                    world.levels[level].block(pos);
                }
            }
        });
        place_disk(&mut grounds.shared.world.levels[level], obstacles, (disk, enchantment_level), position, source);
    }
}

pub fn disk_positions((radius, height): (&LevelValue, &LevelValue), by: [i32; 3], enchantment_level: i32, [x, y, z]: [f64; 3]) -> Vec<[i32; 3]> {
    let center = offset([floor(x), floor(y), floor(z)], by);
    let dist = radius.calculate(enchantment_level) as i32;
    let height = height.calculate(enchantment_level) as i32;
    let low = [center[0] - dist, center[1], center[2] - dist];
    let high = [center[0] + dist, center[1] + (height - 1).min(0), center[2] + dist];
    let mut positions = Vec::new();
    for pos_z in low[2].min(high[2])..=low[2].max(high[2]) {
        for pos_y in low[1].min(high[1])..=low[1].max(high[1]) {
            for pos_x in low[0].min(high[0])..=low[0].max(high[0]) {
                let dx = f64::from(pos_x) + CENTER - x;
                let dz = f64::from(pos_z) + CENTER - z;
                if dx * dx + dz * dz < f64::from(dist * dist) {
                    positions.push([pos_x, pos_y, pos_z]);
                }
            }
        }
    }
    positions
}

pub fn place_disk(level: &mut Level, obstacles: &[Aabb], (disk, enchantment_level): (&Disk, i32), position: [f64; 3], source: Source) {
    let state = placed_state(disk);
    for pos in disk_positions((&disk.radius, &disk.height), disk.offset, enchantment_level, position) {
        if disk.predicate.as_ref().is_some_and(|test| !holds(level, obstacles, test, pos)) {
            continue;
        }
        if level.set_block(pos, state, UPDATE_ALL)
            && let Some(event) = disk.game_event
        {
            let at = pos.map(|axis| f64::from(axis) + CENTER);
            level.game_event(GameEvent::named(event), at, Context::of(Some(source), None));
        }
    }
}
