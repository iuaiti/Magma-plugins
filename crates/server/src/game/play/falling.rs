use calcite_data::attribute_ids::{FALL_DAMAGE_MULTIPLIER, SAFE_FALL_DISTANCE};
use calcite_data::GameEvent;

use super::PlayListener;
use super::body::Landing;
use super::combat::{Arena, DamageSource};
use super::enchanted_location::Grounds;
use super::fall_on::{BIG_FALL, SMALL_FALL};
use super::sight::Signal;
use super::stats::Custom;
use crate::game::fall_rules::{BIG_FALL_DAMAGE, HIT_GROUND, Impact, block_fall_sound, block_fall_sound_pos, fall_damage, fall_on, fall_particles, hit_ground_state};
use crate::game::send;

pub const PARTICLE_RANGE: f64 = 32.0;
pub const FORCED_PARTICLE_RANGE: f64 = 512.0;
const STAT_DISTANCE: f64 = 2.0;
const STAT_SCALE: f64 = 100.0;

impl PlayListener {
    pub fn land_pending(&mut self, grounds: &mut Grounds) {
        if let Some(landing) = self.movement.take_landing() {
            if landing.distance > 0.0 {
                let state = grounds.shared.world.block_state(self.level, landing.pos);
                if let Some((position, packet)) = self.take_extra_fall_particles(state, landing.pos, landing.distance) {
                    if self.movement.body.block_center_within(position, PARTICLE_RANGE) {
                        send(grounds.commands, packet.clone());
                    }
                    self.signal(Signal::Particles { position, packet });
                }
                self.changed_block(grounds);
            }
            self.land(&landing, &mut Arena { commands: grounds.commands, shared: grounds.shared, scores: grounds.scores });
        }
        self.settle_fall(&mut Arena { commands: grounds.commands, shared: grounds.shared, scores: grounds.scores });
    }

    fn land(&mut self, landing: &Landing, arena: &mut Arena) {
        let later = self.movement.body.swap_last_climbable(landing.climbed);
        self.fall_on_landing(landing, arena);
        self.movement.body.swap_last_climbable(later);
    }

    fn fall_on_landing(&mut self, landing: &Landing, arena: &mut Arena) {
        let world = &arena.shared.world;
        let state = world.block_state(self.level, landing.pos);
        let safe = self.attributes.value(SAFE_FALL_DISTANCE);
        if landing.distance > 0.0
            && let Some(particles) = fall_particles(landing.distance, safe, state, landing.pos, self.movement.body.position)
        {
            if self.movement.body.block_center_within(particles.position, PARTICLE_RANGE) {
                send(arena.commands, particles.packet.clone());
            }
            self.signal(Signal::Particles { position: particles.position, packet: particles.packet });
        }
        let distance = self.movement.body.fall_distance;
        if distance > 0.0 {
            let fall = fall_on(state, distance, self.entity_data.shift_key_down());
            self.fall_on_block(fall, landing.pos, arena);
            let affected = hit_ground_state(&arena.shared.world, self.level, self.movement.body.support(), state);
            self.vibrate_on(GameEvent::named(HIT_GROUND), self.movement.body.position, Some(affected));
        }
        self.movement.body.reset_fall();
    }

    pub fn cause_fall_damage(&mut self, impact: &Impact, arena: &mut Arena) -> bool {
        if self.abilities.may_fly() {
            return false;
        }
        if impact.distance >= STAT_DISTANCE {
            self.award_stat(Custom::FallOneCm, java_round(impact.distance * STAT_SCALE), arena.commands, arena.scores);
        }
        let distance = self.distance_past_impulse(impact.distance);
        let safe = self.attributes.value(SAFE_FALL_DISTANCE);
        let damage = fall_damage(distance, impact.modifier, safe, self.attributes.value(FALL_DAMAGE_MULTIPLIER));
        if damage <= 0 {
            return false;
        }
        self.reset_impulse();
        let voice = if damage > BIG_FALL_DAMAGE { BIG_FALL } else { SMALL_FALL };
        self.play_sound_to_others(voice, 1.0, 1.0, arena.shared);
        self.play_block_fall_sound(arena);
        self.hurt(&DamageSource::of(impact.source), damage as f32, arena);
        true
    }

    fn distance_past_impulse(&mut self, distance: f64) -> f64 {
        let Some(impact) = self.impulse_impact() else {
            return distance;
        };
        let effective = distance.min(impact[1] - self.movement.body.position[1]);
        if effective <= 0.0 {
            self.reset_impulse();
        } else {
            self.try_reset_impulse();
        }
        effective
    }

    fn play_block_fall_sound(&mut self, arena: &Arena) {
        if self.entity_data.silent() {
            return;
        }
        let below = block_fall_sound_pos(self.movement.body.position);
        let Some(sound) = block_fall_sound(arena.shared.world.block_state(self.level, below)) else {
            return;
        };
        self.play_event_to_others(sound.event, sound.volume, sound.pitch, arena.shared);
    }
}

fn java_round(value: f64) -> i32 {
    (value + 0.5).floor() as i64 as i32
}
