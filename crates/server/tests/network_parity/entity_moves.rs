use std::collections::HashMap;

use calcite_data::packets::play::clientbound as play_out;
use calcite_protocol::Reader;

const ON_GROUND: i32 = 1;
const STEP_COUNT_SHIFT: u32 = 1;
const STEPPED_PATH: i32 = 1;
const UUID_BYTES: usize = 16;
const PACKED_MOVEMENT_BYTES: usize = 5;
const PARTIAL_SCALE: u8 = 4;
const TRUNCATION_STEPS: f64 = 4096.0;

type Point = [i64; 3];

#[derive(Clone, Copy, PartialEq, Eq)]
struct Place {
    position: Point,
    rotation: [u8; 2],
}

struct Path {
    stepped: Option<bool>,
    points: Vec<Point>,
}

#[derive(Default)]
pub struct Places {
    known: HashMap<i32, Place>,
}

impl Places {
    pub fn spawned(&mut self, packet: &[u8]) {
        let mut reader = Reader::new(packet);
        reader.varint().expect("packet id");
        let entity = reader.varint().expect("entity id");
        reader.bytes(UUID_BYTES).expect("entity uuid");
        reader.varint().expect("entity type");
        let position = point(&mut reader);
        let first = reader.u8().expect("movement");
        if first != 0 {
            reader.bytes(PACKED_MOVEMENT_BYTES).expect("packed movement");
            if first & PARTIAL_SCALE != 0 {
                reader.varint().expect("movement scale");
            }
        }
        let x_rot = reader.u8().expect("x rotation");
        let y_rot = reader.u8().expect("y rotation");
        self.known.insert(entity, Place { position, rotation: [y_rot, x_rot] });
    }

    pub fn teleported(&mut self, packet: &[u8]) {
        let mut reader = Reader::new(packet);
        reader.varint().expect("packet id");
        let entity = reader.varint().expect("entity id");
        let position = point(&mut reader);
        point(&mut reader);
        let rotation = packed_rotation(&mut reader);
        if reader.i32().expect("relative flags") != 0 {
            self.known.remove(&entity);
            return;
        }
        self.known.insert(entity, Place { position, rotation });
    }

    pub fn moved(&mut self, id: i32, packet: &[u8]) -> Option<String> {
        let mut reader = Reader::new(packet);
        reader.varint().expect("packet id");
        let entity = reader.varint().expect("entity id");
        let earlier = self.known.get(&entity).copied();
        let (path, rotation, ground) = match (id, earlier) {
            (play_out::ENTITY_POSITION_SYNC, _) => synced(&mut reader),
            (_, None) => return unplaced(id, reader),
            (play_out::MOVE_ENTITY_ROT, Some(place)) => {
                let ground = reader.bool().expect("on ground");
                let rotation = [reader.u8().expect("y rotation"), reader.u8().expect("x rotation")];
                (Path { stepped: None, points: vec![place.position] }, rotation, ground)
            }
            (_, Some(place)) => shifted(id, &mut reader, place),
        };
        let end = *path.points.last().expect("a path ends somewhere");
        self.known.insert(entity, Place { position: end, rotation });
        let still = earlier.is_some_and(|earlier| path.points.iter().all(|point| *point == earlier.position));
        if still && earlier.is_some_and(|earlier| earlier.rotation == rotation) {
            return None;
        }
        let kind = match (still, path.stepped) {
            (true, _) => "in place",
            (false, Some(true)) => "stepped at once",
            (false, Some(false)) => "stepped",
            (false, None) => "linear",
        };
        let points: Vec<[f64; 3]> = path.points.iter().map(|point| point.map(|axis| axis as f64 / TRUNCATION_STEPS)).collect();
        Some(format!("entity {entity} moves {kind} {points:?} rotation {} {} ground {ground}", rotation[0], rotation[1]))
    }
}

fn shifted(id: i32, reader: &mut Reader, place: Place) -> (Path, [u8; 2], bool) {
    let properties = reader.varint().expect("move properties");
    let ground = properties & ON_GROUND != 0;
    let steps = (properties as u32 >> STEP_COUNT_SHIFT) as i32;
    let mut at = place.position;
    let (start, deltas) = deltas(reader, steps);
    let points = deltas
        .into_iter()
        .map(|delta| {
            at = [0, 1, 2].map(|axis| at[axis] + i64::from(delta[axis]));
            at
        })
        .collect();
    let rotation = if id == play_out::MOVE_ENTITY_POS_ROT {
        [reader.u8().expect("y rotation"), reader.u8().expect("x rotation")]
    } else {
        place.rotation
    };
    (Path { stepped: start, points }, rotation, ground)
}

fn synced(reader: &mut Reader) -> (Path, [u8; 2], bool) {
    let path = if reader.varint().expect("path type") == STEPPED_PATH {
        let count = reader.varint().expect("step count");
        let points = (0..count)
            .map(|_| {
                let at = point(reader);
                reader.varint().expect("step ticks");
                at
            })
            .collect();
        Path { stepped: Some(reader.bool().expect("start immediately")), points }
    } else {
        Path { stepped: None, points: vec![point(reader)] }
    };
    let rotation = packed_rotation(reader);
    (path, rotation, reader.bool().expect("on ground"))
}

fn unplaced(id: i32, mut reader: Reader) -> Option<String> {
    if id == play_out::MOVE_ENTITY_ROT {
        let on_ground = reader.bool().expect("on ground");
        return Some(turn(on_ground, &mut reader));
    }
    let properties = reader.varint().expect("move properties");
    let on_ground = properties & ON_GROUND != 0;
    let steps = (properties as u32 >> STEP_COUNT_SHIFT) as i32;
    let (_, deltas) = deltas(&mut reader, steps);
    let still = deltas.iter().all(|delta| *delta == [0; 3]);
    match (id == play_out::MOVE_ENTITY_POS_ROT, still) {
        (false, true) => None,
        (true, true) => Some(turn(on_ground, &mut reader)),
        (false, false) => Some(format!("unplaced entity moves ground {on_ground} steps {steps} {deltas:?}")),
        (true, false) => {
            let turned = turn(on_ground, &mut reader);
            Some(format!("unplaced entity moves steps {steps} {deltas:?} and {turned}"))
        }
    }
}

fn deltas(reader: &mut Reader, steps: i32) -> (Option<bool>, Vec<[i16; 3]>) {
    let short = |reader: &mut Reader| reader.u16().expect("delta") as i16;
    if steps <= 0 {
        return (None, vec![[short(reader), short(reader), short(reader)]]);
    }
    let start = reader.bool().expect("start immediately");
    let deltas = (0..steps)
        .map(|_| {
            reader.varint().expect("step ticks");
            [short(reader), short(reader), short(reader)]
        })
        .collect();
    (Some(start), deltas)
}

fn turn(on_ground: bool, reader: &mut Reader) -> String {
    let y_rot = reader.u8().expect("y rotation");
    let x_rot = reader.u8().expect("x rotation");
    format!("unplaced entity turns ground {on_ground} rotation {y_rot} {x_rot}")
}

fn point(reader: &mut Reader) -> Point {
    [0; 3].map(|_| (reader.f64().expect("position") * TRUNCATION_STEPS).round() as i64)
}

fn packed_rotation(reader: &mut Reader) -> [u8; 2] {
    let degrees = [reader.f32().expect("y rotation"), reader.f32().expect("x rotation")];
    degrees.map(|degrees| (degrees * 256.0 / 360.0).floor() as i32 as u8)
}
