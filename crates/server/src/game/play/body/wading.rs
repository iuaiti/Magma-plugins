use super::Body;
use crate::physics::Aabb;
use crate::world::Level;
use crate::world::fluids::{FluidContact, lava, water};

const MARGIN: f64 = 0.001;
const WATER_PUSH: f64 = 0.014;
const LAVA_PUSH: f64 = 0.002_333_333_333_333_333_5;
const FAST_LAVA_PUSH: f64 = 0.007;

#[derive(Clone, Copy, PartialEq, Eq)]
pub enum Pushing {
    Entity,
    Player,
    None,
}

#[derive(Clone, Copy)]
pub struct Wading {
    pub cover: Option<Aabb>,
    pub pushing: Pushing,
    pub first_tick: bool,
}

fn covered(mut area: Aabb, cover: Option<Aabb>) -> Option<Aabb> {
    let Some(cover) = cover else {
        return Some(area);
    };
    if cover.max[1] >= area.max[1] {
        return None;
    }
    area.min[1] = area.min[1].max(cover.max[1]);
    Some(area)
}

fn flow_scale(level: &Level, kind: calcite_data::FluidType) -> f64 {
    if kind == water() {
        WATER_PUSH
    } else if kind == lava() {
        if level.dimension_flag(calcite_data::env_ids::FAST_LAVA) { FAST_LAVA_PUSH } else { LAVA_PUSH }
    } else {
        0.0
    }
}

impl Body {
    pub fn wade(&mut self, level: &Level, contact: &mut FluidContact, (area, eye_height): (Aabb, f32), wading: &Wading) -> Option<[f64; 3]> {
        let [x, y, z] = self.position;
        let eye = [x, y + f64::from(eye_height), z];
        let covered = covered(area.deflate(MARGIN), wading.cover);
        level.update_fluid_contact(contact, covered.as_ref().map(|covered| (covered, area.min[1])), eye, wading.pushing != Pushing::None, &mut self.fluid_memo);
        let splashed = (!wading.first_tick && contact.entered().any(|kind| kind == water())).then_some(self.delta);
        if wading.pushing != Pushing::None
            && let Some(impulse) = contact.current_impulse(self.delta, wading.pushing == Pushing::Player, |kind| flow_scale(level, kind))
            && impulse.iter().all(|axis| axis.is_finite())
        {
            self.delta = [0, 1, 2].map(|axis| self.delta[axis] + impulse[axis]);
        }
        splashed
    }
}
