use calcite_math::JavaFloat;
use calcite_data::BlockState;
use calcite_data::attribute_ids::KNOCKBACK_RESISTANCE;
use calcite_protocol::play::{self, BlockParticles};

use super::PlayListener;
use crate::game::mace::can_smash;

const SMASH_LIFT: f32 = 0.01;
const BLOCK_PARTICLE: &str = "minecraft:block";
const PARTICLES_PER_BLOCK: f64 = 50.0;
const MAX_PARTICLES: f64 = 200.0;
const PARTICLE_SPREAD: f32 = 0.3;
const PARTICLE_SPEED: f32 = 0.15;

pub struct Nudged {
    pub position: [f64; 3],
    pub knockback_resistance: f64,
    pub spectator: bool,
    pub creative_flying: bool,
}

impl PlayListener {
    pub fn can_smash(&self) -> bool {
        can_smash(self.movement.body.fall_distance, self.entity_data.fall_flying())
    }

    pub fn smash_lift(&mut self) -> Vec<u8> {
        let body = &mut self.movement.body;
        body.delta[1] = f64::from(SMASH_LIFT);
        let position = body.position;
        let impact = self.impulse_impact().filter(|impact| impact[1] <= position[1]).unwrap_or(position);
        self.ignore_fall_damage_from(impact);
        play::set_entity_motion(self.entity_id, self.movement.body.delta)
    }

    pub fn mark_extra_fall_particles(&mut self) {
        self.extra_fall_particles = true;
    }

    pub fn reset_fall_distance(&mut self) {
        self.movement.body.reset_fall();
    }

    pub fn nudged(&self) -> Nudged {
        Nudged {
            position: self.position(),
            knockback_resistance: self.attributes.value(KNOCKBACK_RESISTANCE),
            spectator: self.is_spectator(),
            creative_flying: self.is_creative() && self.abilities.flying(),
        }
    }

    pub fn nudge(&mut self, impulse: [f64; 3]) -> Option<Vec<u8>> {
        if !impulse.iter().all(|axis| axis.is_finite()) {
            return None;
        }
        let body = &mut self.movement.body;
        body.delta = [0, 1, 2].map(|axis| body.delta[axis] + impulse[axis]);
        body.needs_sync = true;
        Some(play::set_entity_motion(self.entity_id, body.delta))
    }

    pub(super) fn take_extra_fall_particles(&mut self, state: BlockState, pos: [i32; 3], fall_distance: f64) -> Option<([f64; 3], Vec<u8>)> {
        if !std::mem::take(&mut self.extra_fall_particles) {
            return None;
        }
        let count = (PARTICLES_PER_BLOCK * fall_distance).java_clamp(0.0, MAX_PARTICLES) as i32;
        let particle = calcite_data::particle_id(BLOCK_PARTICLE);
        let position = [f64::from(pos[0]) + 0.5, f64::from(pos[1]) + 1.0, f64::from(pos[2]) + 0.5];
        let packet = play::block_particles(&BlockParticles {
            particle,
            state: i32::from(state.id()),
            position,
            spread: [PARTICLE_SPREAD; 3],
            speed: PARTICLE_SPEED,
            count,
        });
        Some((position, packet))
    }
}
