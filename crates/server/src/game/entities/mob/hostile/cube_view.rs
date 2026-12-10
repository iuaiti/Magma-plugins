use calcite_ai::{CubeView, Glimpse};
use calcite_data::effect_ids::LEVITATION;
use calcite_items::EquipmentSlot;

use super::super::view::MobCtx;
use super::Hostile;
use super::cube::Cube;
use super::sulfur::swallowable;
use crate::game::entities::data::SILENT;
use crate::game::entities::entity::{Behavior, Entity};
use crate::game::entities::tick::Effect;
use crate::game::play::body::Footstep;

const SWALLOW_SEARCH: [f64; 3] = [8.0, 8.0, 8.0];

impl MobCtx<'_> {
    fn cube(&self) -> Option<&Cube> {
        match self.hostile.as_deref() {
            Some(Hostile::Cube(cube)) => Some(cube),
            _ => None,
        }
    }
}

fn swallow_glimpse(entity: &Entity) -> Option<Glimpse> {
    let Behavior::Item(item) = &entity.behavior else {
        return None;
    };
    if entity.removed || item.pickup_delay > 0 || !swallowable(&item.stack) {
        return None;
    }
    let area = entity.bounding_box();
    let size = entity.size();
    Some(Glimpse {
        id: entity.id,
        position: entity.body.position,
        eye_y: (area.min[1] + area.max[1]) / 2.0,
        rotation: entity.body.rotation,
        alive: true,
        size: [size.width, size.height],
    })
}

impl CubeView for MobCtx<'_> {
    fn cube_jump_delay(&mut self) -> i32 {
        match self.hostile.as_deref() {
            Some(Hostile::Cube(cube)) => cube.jump_delay(&mut *self.random),
            _ => 0,
        }
    }

    fn play_cube_jump_sound(&mut self) {
        let Some(Hostile::Cube(cube)) = self.hostile.as_deref() else {
            return;
        };
        let (sound, volume) = (cube.jump_sound(), cube.sound_volume());
        let pitch = cube.jump_pitch(&mut *self.random);
        if self.data.boolean(SILENT) {
            return;
        }
        let step = Footstep { sound: sound.into(), volume, pitch, position: self.me.body.position };
        self.effects.push(Effect::Sound(step, self.sound_source));
    }

    fn cube_deals_damage(&self) -> bool {
        self.cube().is_some_and(|cube| cube.deals_damage(true))
    }

    fn levitating(&self) -> bool {
        self.me.living.effects.has(LEVITATION)
    }

    fn riding(&self) -> bool {
        self.passenger
    }

    fn swallowed(&self) -> bool {
        self.cube().is_some_and(|cube| cube.sulfur().is_some()) && self.equipment.get(EquipmentSlot::Body).is_some()
    }

    fn swallow_candidate(&mut self) -> Option<Glimpse> {
        let sulfur = self.cube()?.sulfur()?;
        if self.baby || sulfur.pickup_timer > 0 {
            return None;
        }
        let area = self.nearby_box(SWALLOW_SEARCH);
        let origin = self.me.body.position;
        let mut nearest: Option<(f64, Glimpse)> = None;
        for id in self.store.search(&area) {
            let Some(entity) = self.store.get(id) else {
                continue;
            };
            if !entity.bounding_box().intersects(&area) {
                continue;
            }
            let Some(glimpse) = swallow_glimpse(entity) else {
                continue;
            };
            let distance = glimpse.distance_to_sqr(origin);
            if nearest.as_ref().is_none_or(|(best, _)| distance < *best) {
                nearest = Some((distance, glimpse));
            }
        }
        nearest.map(|(_, glimpse)| glimpse)
    }
}
