use calcite_math::JavaFloat;
use calcite_java::mth;
use calcite_worldgen::feature::LevelReader;

use crate::world::Level;
use crate::world::rails::{RailShape, in_rails_tag, is_rail};

const SLIDE_SPEED: f64 = 0.0078125;
const WATER_SLIDE: f64 = 0.2;
const MAX_ALIGNED_SPEED: f64 = 2.0;
const RIDER_THRESHOLD: f64 = 0.01;
const RIDER_PUSH: f64 = 0.001;
const HALT_SPEED: f64 = 0.03;
const HALT_DAMPING: f64 = 0.5;
const RIDDEN_SCALE: f64 = 0.75;
const RAIL_HEIGHT: f64 = 0.0625;
const SLOPE_FALL: f64 = 0.05;
const POWER_THRESHOLD: f64 = 0.01;
const POWER_BOOST: f64 = 0.06;
const START_PUSH: f64 = 0.02;
const POWERED_RAIL: &str = "minecraft:powered_rail";
const POWERED: &str = "powered";

pub fn exits(shape: RailShape) -> ([i32; 3], [i32; 3]) {
    const NORTH: [i32; 3] = [0, 0, -1];
    const SOUTH: [i32; 3] = [0, 0, 1];
    const WEST: [i32; 3] = [-1, 0, 0];
    const EAST: [i32; 3] = [1, 0, 0];
    let below = |[x, y, z]: [i32; 3]| [x, y - 1, z];
    match shape {
        RailShape::NorthSouth => (NORTH, SOUTH),
        RailShape::EastWest => (WEST, EAST),
        RailShape::AscendingEast => (below(WEST), EAST),
        RailShape::AscendingWest => (WEST, below(EAST)),
        RailShape::AscendingNorth => (NORTH, below(SOUTH)),
        RailShape::AscendingSouth => (below(NORTH), SOUTH),
        RailShape::SouthEast => (SOUTH, EAST),
        RailShape::SouthWest => (SOUTH, WEST),
        RailShape::NorthWest => (NORTH, WEST),
        RailShape::NorthEast => (NORTH, EAST),
    }
}

pub fn rail_or_below(level: &Level, [x, y, z]: [f64; 3]) -> [i32; 3] {
    let (xt, yt, zt) = (mth::floor(x), mth::floor(y), mth::floor(z));
    if in_rails_tag(level.block([xt, yt - 1, zt])) { [xt, yt - 1, zt] } else { [xt, yt, zt] }
}

pub fn rail_position(level: &Level, [x, y, z]: [f64; 3]) -> Option<[f64; 3]> {
    let pos = rail_or_below(level, [x, y, z]);
    let state = level.block(pos);
    if !is_rail(state) {
        return None;
    }
    let (exit0, exit1) = exits(RailShape::of(state));
    let [xt, yt, zt] = pos.map(f64::from);
    let x0 = xt + 0.5 + f64::from(exit0[0]) * 0.5;
    let y0 = yt + RAIL_HEIGHT + f64::from(exit0[1]) * 0.5;
    let z0 = zt + 0.5 + f64::from(exit0[2]) * 0.5;
    let x1 = xt + 0.5 + f64::from(exit1[0]) * 0.5;
    let y1 = yt + RAIL_HEIGHT + f64::from(exit1[1]) * 0.5;
    let z1 = zt + 0.5 + f64::from(exit1[2]) * 0.5;
    let (xd, yd, zd) = (x1 - x0, (y1 - y0) * 2.0, z1 - z0);
    let progress = progress([x, z], [x0, z0], [xd, zd], [xt, zt]);
    let mut y = y0 + yd * progress;
    if yd < 0.0 {
        y += 1.0;
    } else if yd > 0.0 {
        y += 0.5;
    }
    Some([x0 + xd * progress, y, z0 + zd * progress])
}

fn progress([x, z]: [f64; 2], [x0, z0]: [f64; 2], [xd, zd]: [f64; 2], [xt, zt]: [f64; 2]) -> f64 {
    if xd == 0.0 {
        z - zt
    } else if zd == 0.0 {
        x - xt
    } else {
        ((x - x0) * xd + (z - z0) * zd) * 2.0
    }
}

pub fn horizontal_length([x, _, z]: [f64; 3]) -> f64 {
    (x * x + z * z).sqrt()
}

pub fn powered_rail(state: calcite_data::BlockState) -> Option<bool> {
    (state.block().name() == POWERED_RAIL).then(|| crate::world::interaction::is_true(state, POWERED))
}

pub struct Rider {
    pub intent: Option<[f64; 3]>,
}

pub struct Track<'a> {
    pub level: &'a Level,
    pub pos: [i32; 3],
    pub in_water: bool,
    pub ridden: bool,
    pub rider: Rider,
}

pub struct Aligned {
    pub start: [f64; 3],
    pub delta: [f64; 3],
    pub step: [f64; 3],
    pub old_rail: Option<[f64; 3]>,
    pub exits: ([i32; 3], [i32; 3]),
    pub shape: RailShape,
    pub power: Option<bool>,
}

pub fn align(track: &Track, position: [f64; 3], mut delta: [f64; 3], max_speed: f64) -> Aligned {
    let state = track.level.block(track.pos);
    let old_rail = rail_position(track.level, position);
    let power = powered_rail(state);
    let mut halt = power == Some(false);
    let slide = if track.in_water { SLIDE_SPEED * WATER_SLIDE } else { SLIDE_SPEED };
    let shape = RailShape::of(state);
    let mut y = f64::from(track.pos[1]);
    match shape {
        RailShape::AscendingEast => delta[0] += -slide,
        RailShape::AscendingWest => delta[0] += slide,
        RailShape::AscendingNorth => delta[2] += slide,
        RailShape::AscendingSouth => delta[2] += -slide,
        _ => {}
    }
    if shape.is_slope() {
        y += 1.0;
    }
    let (exit0, exit1) = exits(shape);
    let (mut xd, mut zd) = (f64::from(exit1[0] - exit0[0]), f64::from(exit1[2] - exit0[2]));
    let length = (xd * xd + zd * zd).sqrt();
    if delta[0] * xd + delta[2] * zd < 0.0 {
        xd = -xd;
        zd = -zd;
    }
    let pow = MAX_ALIGNED_SPEED.min(horizontal_length(delta));
    delta = [pow * xd / length, delta[1], pow * zd / length];
    if let Some(intent) = track.rider.intent.filter(|intent| intent.iter().map(|axis| axis * axis).sum::<f64>() > 0.0) {
        let own = delta[0] * delta[0] + delta[2] * delta[2];
        if normalized_length_squared(intent) > 0.0 && own < RIDER_THRESHOLD {
            delta = [delta[0] + intent[0] * RIDER_PUSH, delta[1], delta[2] + intent[2] * RIDER_PUSH];
            halt = false;
        }
    }
    if halt {
        delta = if horizontal_length(delta) < HALT_SPEED { [0.0; 3] } else { [delta[0] * HALT_DAMPING, delta[1] * 0.0, delta[2] * HALT_DAMPING] };
    }
    let [px, _, pz] = track.pos.map(f64::from);
    let (x0, z0) = (px + 0.5 + f64::from(exit0[0]) * 0.5, pz + 0.5 + f64::from(exit0[2]) * 0.5);
    let (x1, z1) = (px + 0.5 + f64::from(exit1[0]) * 0.5, pz + 0.5 + f64::from(exit1[2]) * 0.5);
    let (xd, zd) = (x1 - x0, z1 - z0);
    let progress = progress([position[0], position[2]], [x0, z0], [xd, zd], [px, pz]);
    let start = [x0 + xd * progress, y, z0 + zd * progress];
    let scale = if track.ridden { RIDDEN_SCALE } else { 1.0 };
    let step = [(scale * delta[0]).java_clamp(-max_speed, max_speed), 0.0, (scale * delta[2]).java_clamp(-max_speed, max_speed)];
    Aligned { start, delta, step, old_rail, exits: (exit0, exit1), shape, power }
}

fn normalized_length_squared(vector: [f64; 3]) -> f64 {
    let length = vector.iter().map(|axis| axis * axis).sum::<f64>().sqrt();
    if length < f64::from(1.0e-5_f32) {
        return 0.0;
    }
    vector.map(|axis| axis / length).iter().map(|axis| axis * axis).sum()
}

pub fn exit_height(pos: [i32; 3], (exit0, exit1): ([i32; 3], [i32; 3]), [x, _, z]: [f64; 3]) -> i32 {
    let (dx, dz) = (mth::floor(x) - pos[0], mth::floor(z) - pos[2]);
    if exit0[1] != 0 && dx == exit0[0] && dz == exit0[2] {
        exit0[1]
    } else if exit1[1] != 0 && dx == exit1[0] && dz == exit1[2] {
        exit1[1]
    } else {
        0
    }
}

pub fn slope_speed(delta: [f64; 3], old_rail: [f64; 3], new_rail: [f64; 3]) -> [f64; 3] {
    let speed = (old_rail[1] - new_rail[1]) * SLOPE_FALL;
    let pow = horizontal_length(delta);
    if pow <= 0.0 {
        return delta;
    }
    let factor = (pow + speed) / pow;
    [delta[0] * factor, delta[1], delta[2] * factor]
}

pub fn turn_at_border(delta: [f64; 3], pos: [i32; 3], [x, _, z]: [f64; 3]) -> [f64; 3] {
    let (xn, zn) = (mth::floor(x), mth::floor(z));
    if xn == pos[0] && zn == pos[2] {
        return delta;
    }
    let pow = horizontal_length(delta);
    [pow * f64::from(xn - pos[0]), delta[1], pow * f64::from(zn - pos[2])]
}

pub fn boost(level: &Level, pos: [i32; 3], shape: RailShape, delta: [f64; 3]) -> [f64; 3] {
    let speed = horizontal_length(delta);
    if speed > POWER_THRESHOLD {
        return [delta[0] + delta[0] / speed * POWER_BOOST, delta[1], delta[2] + delta[2] / speed * POWER_BOOST];
    }
    let conductor = |offset: [i32; 3]| {
        let at = [pos[0] + offset[0], pos[1], pos[2] + offset[2]];
        level.redstone_conductor(level.block(at), at)
    };
    let [mut dx, dy, mut dz] = delta;
    match shape {
        RailShape::EastWest => {
            if conductor([-1, 0, 0]) {
                dx = START_PUSH;
            } else if conductor([1, 0, 0]) {
                dx = -START_PUSH;
            }
        }
        RailShape::NorthSouth => {
            if conductor([0, 0, -1]) {
                dz = START_PUSH;
            } else if conductor([0, 0, 1]) {
                dz = -START_PUSH;
            }
        }
        _ => return delta,
    }
    [dx, dy, dz]
}
