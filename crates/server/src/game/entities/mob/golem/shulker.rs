use calcite_math::JavaFloat;
use calcite_data::entity_data_ids::{SHULKER_DATA_ATTACH_FACE_ID, SHULKER_DATA_COLOR_ID, SHULKER_DATA_PEEK_ID};
use calcite_data::{Direction, data_serializers};
use calcite_java::mth;
use calcite_nbt::{Compound, Tag};
use calcite_protocol::play::EntityValue;

use super::super::voice::{Voice, sound_id};
use crate::game::entities::data::SynchedData;
use crate::physics::{Aabb, Dimensions};

pub const SHULKER: &str = "minecraft:shulker";
pub const EXPERIENCE: i32 = 5;
pub const MAX_HEAD_ROT: i32 = 180;
pub const NO_COLOR: u8 = 16;
const ATTACH_FACE: u8 = SHULKER_DATA_ATTACH_FACE_ID;
const PEEK: u8 = SHULKER_DATA_PEEK_ID;
const COLOR: u8 = SHULKER_DATA_COLOR_ID;
const ATTACH_KEY: &str = "AttachFace";
const PEEK_KEY: &str = "Peek";
const COLOR_KEY: &str = "Color";
const PEEK_PER_TICK: f32 = 0.05;
const PEEK_UNIT: f32 = 0.01;
const MAX_SCALE: f32 = 3.0;
const HALF: f32 = 0.5;

#[derive(Default)]
pub struct Shulker {
    pub current_peek: f32,
    pub current_peek_o: f32,
    pub on_team: bool,
    pub block: Option<[i32; 3]>,
}

pub fn attach_face(data: &SynchedData) -> Direction {
    match data.get(ATTACH_FACE) {
        EntityValue::Id(_, ordinal) => Direction::ALL[*ordinal as usize % Direction::ALL.len()],
        _ => Direction::Down,
    }
}

pub fn face_value(face: Direction) -> EntityValue {
    EntityValue::Id(i32::from(data_serializers::DIRECTION), face as i32)
}

pub fn set_attach_face(data: &mut SynchedData, face: Direction) {
    data.set(ATTACH_FACE, face_value(face));
}

pub fn raw_peek(data: &SynchedData) -> i32 {
    i32::from(data.byte(PEEK) as i8)
}

pub fn peek_value(amount: i32) -> (u8, EntityValue) {
    (PEEK, EntityValue::Byte(amount as u8))
}

pub fn closed(data: &SynchedData) -> bool {
    raw_peek(data) == 0
}

pub fn color(data: &SynchedData) -> u8 {
    data.byte(COLOR)
}

pub fn dye(data: &SynchedData) -> Option<usize> {
    let color = color(data) as i8;
    (color != NO_COLOR as i8 && color <= 15).then(|| usize::try_from(color).unwrap_or(0))
}

pub fn set_color(data: &mut SynchedData, color: u8) {
    data.set(COLOR, EntityValue::Byte(color));
}

pub fn scale(scale: f32) -> f32 {
    scale.min(MAX_SCALE)
}

pub fn physical_peek(amount: f32) -> f32 {
    HALF - mth::sin(f64::from((HALF + amount) * std::f32::consts::PI)) * HALF
}

pub fn progress_delta_box(size: f32, direction: Direction, (from, to): (f32, f32), [x, y, z]: [f64; 3]) -> Aabb {
    let size = f64::from(size);
    let (most, least) = (f64::from(from.max(to)), f64::from(from.min(to)));
    let step = direction.offset().map(f64::from);
    let mut low = [-size * 0.5, 0.0, -size * 0.5];
    let mut high = [size * 0.5, size, size * 0.5];
    for axis in 0..3 {
        let grow = step[axis] * most * size;
        if grow < 0.0 {
            low[axis] += grow;
        } else {
            high[axis] += grow;
        }
        let shrink = -step[axis] * (1.0 + least) * size;
        if shrink < 0.0 {
            low[axis] -= shrink;
        } else if shrink > 0.0 {
            high[axis] -= shrink;
        }
    }
    Aabb::new([low[0] + x, low[1] + y, low[2] + z], [high[0] + x, high[1] + y, high[2] + z])
}

pub fn progress_box(size: f32, direction: Direction, to: f32, position: [f64; 3]) -> Aabb {
    progress_delta_box(size, direction, (-1.0, to), position)
}

pub fn snapped([x, y, z]: [f64; 3]) -> [f64; 3] {
    [x.floor() + 0.5, (y + 0.5).floor(), z.floor() + 0.5]
}

impl Shulker {
    pub fn bounding_box(&self, data: &SynchedData, size: f32, position: [f64; 3]) -> Aabb {
        progress_box(size, attach_face(data).opposite(), physical_peek(self.current_peek), position)
    }

    pub fn height_factor(&self, data: &SynchedData) -> f32 {
        if attach_face(data) != Direction::Down || self.current_peek <= 0.0 { 1.0 } else { 1.0 + self.current_peek }
    }

    pub fn dimensions(&self, adult: Dimensions, data: &SynchedData) -> Dimensions {
        let factor = self.height_factor(data);
        if factor == 1.0 {
            return adult;
        }
        Dimensions { width: adult.width, height: adult.height * factor, eye_height: adult.eye_height * factor }
    }

    pub fn update_peek(&mut self, data: &SynchedData) -> bool {
        self.current_peek_o = self.current_peek;
        let target = raw_peek(data) as f32 * PEEK_UNIT;
        if self.current_peek == target {
            return false;
        }
        self.current_peek = if self.current_peek > target {
            (self.current_peek - PEEK_PER_TICK).java_clamp(target, 1.0)
        } else {
            (self.current_peek + PEEK_PER_TICK).java_clamp(0.0, target)
        };
        true
    }

    pub fn voice(&self, data: &SynchedData, voice: Voice) -> Option<u32> {
        let name = match voice {
            Voice::Ambient if closed(data) => return None,
            Voice::Ambient => "minecraft:entity.shulker.ambient",
            Voice::Hurt if closed(data) => "minecraft:entity.shulker.hurt_closed",
            Voice::Hurt => "minecraft:entity.shulker.hurt",
            Voice::Death => "minecraft:entity.shulker.death",
            Voice::Step | Voice::Eat => return None,
        };
        Some(sound_id(name))
    }

    pub fn save(&self, data: &SynchedData, put: &mut impl FnMut(&str, Tag)) {
        put(ATTACH_KEY, Tag::Byte(attach_face(data) as i8));
        put(PEEK_KEY, Tag::Byte(data.byte(PEEK) as i8));
        put(COLOR_KEY, Tag::Byte(color(data) as i8));
    }

    pub fn load(&mut self, tag: &Compound, data: &mut SynchedData) {
        let face = tag.byte(ATTACH_KEY).map_or(Direction::Down, |value| Direction::ALL[(i32::from(value) % 6).unsigned_abs() as usize]);
        set_attach_face(data, face);
        data.set(PEEK, EntityValue::Byte(tag.byte(PEEK_KEY).unwrap_or(0) as u8));
        set_color(data, tag.byte(COLOR_KEY).map_or(NO_COLOR, |value| value as u8));
    }
}

#[cfg(test)]
mod tests {
    use calcite_data::Direction;

    use super::{physical_peek, progress_box, progress_delta_box};

    #[test]
    fn a_closed_shulker_is_a_block() {
        let area = progress_box(1.0, Direction::Up, physical_peek(0.0), [0.5, 0.0, 0.5]);
        assert_eq!((area.min, area.max), ([0.0, 0.0, 0.0], [1.0, 1.0, 1.0]));
    }

    #[test]
    fn an_opening_ceiling_shulker_grows_down() {
        let area = progress_box(1.0, Direction::Down, 0.5, [0.5, 4.0, 0.5]);
        assert_eq!((area.min, area.max), ([0.0, 3.5, 0.0], [1.0, 5.0, 1.0]));
        let pushed = progress_delta_box(1.0, Direction::Down, (0.25, 0.5), [0.5, 4.0, 0.5]);
        assert_eq!((pushed.min, pushed.max), ([0.0, 3.5, 0.0], [1.0, 3.75, 1.0]));
    }
}
