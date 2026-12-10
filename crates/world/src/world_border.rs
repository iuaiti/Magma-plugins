use calcite_math::JavaFloat;
use std::io;
use std::path::Path;

use calcite_codec::{DataResult, Fields, Number, field, int, long, number};
use calcite_java::double_to_string;
use calcite_nbt::{Compound, Tag};

use crate::saved_data::write_saved_data;
use crate::saved_maps::Parsed;

pub const WORLD_BORDER_FILE: &str = "world_border";
pub const ABSOLUTE_MAX_SIZE: f64 = 29_999_984.0;
pub const MAX_SIZE: f64 = 59_999_968.0;
const DEFAULT_DAMAGE_PER_BLOCK: f64 = 0.2;
const DEFAULT_SAFE_ZONE: f64 = 5.0;
const DEFAULT_WARNING_BLOCKS: i32 = 5;
const DEFAULT_WARNING_TIME: i32 = 300;

#[derive(Debug, Clone, Copy, PartialEq)]
enum Extent {
    Static { size: f64 },
    Moving { from: f64, to: f64, duration: f64, remaining: i64, size: f64, previous: f64 },
}

pub struct WorldBorder {
    center_x: f64,
    center_z: f64,
    damage_per_block: f64,
    safe_zone: f64,
    warning_blocks: i32,
    warning_time: i32,
    extent: Extent,
    absolute_max_size: i32,
    dirty: bool,
}

impl WorldBorder {
    pub fn load(saved: Option<&Compound>) -> Parsed<WorldBorder> {
        match saved {
            None => Parsed { value: WorldBorder::fresh(), problem: None },
            Some(saved) => Parsed::of(WorldBorder::decode(saved), WorldBorder::fresh),
        }
    }

    fn fresh() -> WorldBorder {
        WorldBorder::from_settings([0.0, 0.0], DEFAULT_DAMAGE_PER_BLOCK, DEFAULT_SAFE_ZONE, [DEFAULT_WARNING_BLOCKS, DEFAULT_WARNING_TIME], (MAX_SIZE, 0, 0.0))
    }

    fn decode(saved: &Compound) -> DataResult<'_, WorldBorder> {
        let mut fields = Fields::new();
        let center_x = fields.take(field(saved, "center_x", center));
        let center_z = fields.take(field(saved, "center_z", center));
        let damage_per_block = fields.take(field(saved, "damage_per_block", double));
        let safe_zone = fields.take(field(saved, "safe_zone", double));
        let warning_blocks = fields.take(field(saved, "warning_blocks", int));
        let warning_time = fields.take(field(saved, "warning_time", int));
        let size = fields.take(field(saved, "size", double));
        let lerp_time = fields.take(field(saved, "lerp_time", long));
        let lerp_target = fields.take(field(saved, "lerp_target", double));
        fields.finish(|| {
            Some(WorldBorder::from_settings(
                [center_x?, center_z?],
                damage_per_block?,
                safe_zone?,
                [warning_blocks?, warning_time?],
                (size?, lerp_time?, lerp_target?),
            ))
        })
    }

    fn from_settings(center: [f64; 2], damage_per_block: f64, safe_zone: f64, warning: [i32; 2], (size, lerp_time, lerp_target): (f64, i64, f64)) -> WorldBorder {
        WorldBorder {
            center_x: center[0],
            center_z: center[1],
            damage_per_block,
            safe_zone,
            warning_blocks: warning[0],
            warning_time: warning[1],
            extent: if lerp_time > 0 { lerp_extent(size, lerp_target, lerp_time) } else { Extent::Static { size } },
            absolute_max_size: ABSOLUTE_MAX_SIZE as i32,
            dirty: true,
        }
    }

    pub fn set_absolute_max_size(&mut self, size: i32) {
        self.absolute_max_size = size;
    }

    pub fn absolute_max_size(&self) -> i32 {
        self.absolute_max_size
    }

    pub fn center(&self) -> (f64, f64) {
        (self.center_x, self.center_z)
    }

    pub fn damage_per_block(&self) -> f64 {
        self.damage_per_block
    }

    pub fn safe_zone(&self) -> f64 {
        self.safe_zone
    }

    pub fn warning_blocks(&self) -> i32 {
        self.warning_blocks
    }

    pub fn warning_time(&self) -> i32 {
        self.warning_time
    }

    pub fn size(&self) -> f64 {
        match self.extent {
            Extent::Static { size } | Extent::Moving { size, .. } => size,
        }
    }

    pub fn lerp_time(&self) -> i64 {
        match self.extent {
            Extent::Static { .. } => 0,
            Extent::Moving { remaining, .. } => remaining,
        }
    }

    pub fn lerp_target(&self) -> f64 {
        match self.extent {
            Extent::Static { size } => size,
            Extent::Moving { to, .. } => to,
        }
    }

    pub fn set_center(&mut self, x: f64, z: f64) {
        self.center_x = x;
        self.center_z = z;
        self.dirty = true;
    }

    pub fn set_size(&mut self, size: f64) {
        self.extent = Extent::Static { size };
        self.dirty = true;
    }

    pub fn lerp_size_between(&mut self, from: f64, to: f64, ticks: i64) {
        self.extent = lerp_extent(from, to, ticks);
        self.dirty = true;
    }

    pub fn set_damage_per_block(&mut self, damage: f64) {
        self.damage_per_block = damage;
        self.dirty = true;
    }

    pub fn set_safe_zone(&mut self, distance: f64) {
        self.safe_zone = distance;
        self.dirty = true;
    }

    pub fn set_warning_blocks(&mut self, blocks: i32) {
        self.warning_blocks = blocks;
        self.dirty = true;
    }

    pub fn set_warning_time(&mut self, ticks: i32) {
        self.warning_time = ticks;
        self.dirty = true;
    }

    pub fn tick(&mut self) {
        let Extent::Moving { from, to, duration, remaining, size, .. } = self.extent else {
            return;
        };
        let remaining = remaining - 1;
        self.dirty = true;
        self.extent = if remaining <= 0 {
            Extent::Static { size: to }
        } else {
            Extent::Moving { from, to, duration, remaining, size: lerped(from, to, duration, remaining), previous: size }
        };
    }

    fn edge_size(&self) -> f64 {
        match self.extent {
            Extent::Static { size } | Extent::Moving { previous: size, .. } => size,
        }
    }

    pub fn edges(&self) -> ([f64; 2], [f64; 2]) {
        let half = self.edge_size() / 2.0;
        let limit = f64::from(self.absolute_max_size);
        let edge = |value: f64| value.java_clamp(-limit, limit);
        let (x, z) = (self.center_x, self.center_z);
        ([edge(x - half), edge(x + half)], [edge(z - half), edge(z + half)])
    }

    pub fn distance_to_edge(&self, x: f64, z: f64) -> f64 {
        let ([min_x, max_x], [min_z, max_z]) = self.edges();
        let from_north = z - min_z;
        let from_south = max_z - z;
        let from_west = x - min_x;
        let from_east = max_x - x;
        from_west.min(from_east).min(from_north).min(from_south)
    }

    pub fn save_if_dirty(&mut self, folder: &Path) -> io::Result<()> {
        if !self.dirty {
            return Ok(());
        }
        self.dirty = false;
        let mut data = Compound::new();
        data.insert("center_x".to_owned(), Tag::Double(self.center_x));
        data.insert("center_z".to_owned(), Tag::Double(self.center_z));
        data.insert("damage_per_block".to_owned(), Tag::Double(self.damage_per_block));
        data.insert("safe_zone".to_owned(), Tag::Double(self.safe_zone));
        data.insert("warning_blocks".to_owned(), Tag::Int(self.warning_blocks));
        data.insert("warning_time".to_owned(), Tag::Int(self.warning_time));
        data.insert("size".to_owned(), Tag::Double(self.size()));
        data.insert("lerp_time".to_owned(), Tag::Long(self.lerp_time()));
        data.insert("lerp_target".to_owned(), Tag::Double(self.lerp_target()));
        write_saved_data(folder, WORLD_BORDER_FILE, data)
    }
}

fn lerp_extent(from: f64, to: f64, ticks: i64) -> Extent {
    if from == to { Extent::Static { size: to } } else { moving(from, to, ticks) }
}

fn moving(from: f64, to: f64, ticks: i64) -> Extent {
    let duration = ticks as f64;
    let size = lerped(from, to, duration, ticks);
    Extent::Moving { from, to, duration, remaining: ticks, size, previous: size }
}

fn lerped(from: f64, to: f64, duration: f64, remaining: i64) -> f64 {
    let progress = (duration - remaining as f64) / duration;
    if progress < 1.0 { from + progress * (to - from) } else { to }
}

fn double(tag: &Tag) -> DataResult<'_, f64> {
    number(tag).map(Number::double_value)
}

fn center(tag: &Tag) -> DataResult<'_, f64> {
    double(tag).flat_map(|value| {
        if (-ABSOLUTE_MAX_SIZE..=ABSOLUTE_MAX_SIZE).contains(&value) {
            DataResult::Success(value)
        } else {
            DataResult::error(move || {
                format!("Value {} outside of range [{}:{}]", double_to_string(value), double_to_string(-ABSOLUTE_MAX_SIZE), double_to_string(ABSOLUTE_MAX_SIZE))
            })
        }
    })
}
