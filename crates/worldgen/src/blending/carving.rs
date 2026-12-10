use super::data::OldArea;
use super::shift_noise;

const OLD_CHUNK_XZ_RADIUS: f64 = 8.0;
const CARVING_DISTANCE: f64 = 4.0;

struct Cube {
    offset: [f64; 2],
    center_y: f64,
    radius_y: f64,
}

pub struct CarvingFilter {
    cubes: Vec<Cube>,
}

impl CarvingFilter {
    pub fn new(center: Option<OldArea>, sides: &[([i32; 2], OldArea)]) -> Option<CarvingFilter> {
        if center.is_none() && sides.is_empty() {
            return None;
        }
        let cubes = center
            .map(|area| ([0, 0], area))
            .into_iter()
            .chain(sides.iter().copied())
            .map(|([step_x, step_z], area)| {
                let radius_y = f64::from(area.height) / 2.0;
                Cube {
                    offset: [f64::from(step_x * 16), f64::from(step_z * 16)],
                    center_y: f64::from(area.min_y) + radius_y,
                    radius_y,
                }
            })
            .collect();
        Some(CarvingFilter { cubes })
    }

    pub fn test(&self, x: i32, y: i32, z: i32) -> bool {
        let noise = shift_noise();
        let (fx, fy, fz) = (f64::from(x), f64::from(y), f64::from(z));
        let shifted_x = fx + 0.5 + f64::from(noise.get(fx, fy, fz) * 4.0);
        let shifted_y = fy + 0.5 + f64::from(noise.get(fy, fz, fx) * 4.0);
        let shifted_z = fz + 0.5 + f64::from(noise.get(fz, fx, fy) * 4.0);
        self.distance(shifted_x, shifted_y, shifted_z) < CARVING_DISTANCE
    }

    fn distance(&self, x: f64, y: f64, z: f64) -> f64 {
        let mut closest = f64::INFINITY;
        for cube in &self.cubes {
            let distance = distance_to_cube(
                [x - OLD_CHUNK_XZ_RADIUS - cube.offset[0], y - cube.center_y, z - OLD_CHUNK_XZ_RADIUS - cube.offset[1]],
                [OLD_CHUNK_XZ_RADIUS, cube.radius_y, OLD_CHUNK_XZ_RADIUS],
            );
            if distance < closest {
                closest = distance;
            }
        }
        closest
    }
}

fn distance_to_cube(point: [f64; 3], radius: [f64; 3]) -> f64 {
    let [x, y, z] = [0, 1, 2].map(|axis| calcite_math::java_max(0.0, point[axis].abs() - radius[axis]));
    (x * x + y * y + z * z).sqrt()
}
