use calcite_protocol::play::{self, SimpleParticles};
use calcite_random::RandomSource;

use super::Outcome;
use crate::game::Game;
use crate::game::play::body::Footstep;
use crate::game::sounds::sound_id;
use crate::world::blocks::UPDATE_LIMIT;

const HONEY_CHANCE: i32 = 5;
const HONEY_EVENT: u8 = 53;
const HONEY_SLIDE_SOUND: &str = "minecraft:block.honey_block.slide";
const SNOW_SPEED: f32 = 0.083_333_336;
const SNOW_RISE: f32 = 0.05;
const BUBBLE_PAIRS: usize = 2;
const SPLASH_SPEED: f32 = 1.0;
const BUBBLE_RISE: f32 = 0.01;
const BUBBLE_SPEED: f32 = 0.2;

impl Game {
    pub(in crate::game) fn apply_inside_outcome(&mut self, level: usize, entity: Option<i32>, outcome: Outcome) {
        match outcome {
            Outcome::Sound(sound, source) => self.play_footstep(level, &sound, source, None),
            Outcome::DestroyBlock(pos) => {
                self.shared.world.levels[level].destroy_block(pos, false, UPDATE_LIMIT);
            }
            Outcome::TiltDripleaf(pos, state) => self.shared.world.levels[level].tilt_dripleaf_under_entity(state, pos),
            Outcome::TrampleCrop(pos) => {
                if let Some(id) = entity {
                    self.destroy_block_by_mob(level, id, pos);
                }
            }
            Outcome::BreakBlock(pos) => match entity {
                Some(id) => self.destroy_block_by_mob(level, id, pos),
                None => {
                    self.shared.world.levels[level].destroy_block(pos, true, UPDATE_LIMIT);
                    self.send_level_events(level);
                }
            },
            Outcome::DrainCauldron(pos, state) => self.shared.world.levels[level].douse_burning_entity(state, pos),
            Outcome::SnowParticle(at) => self.snow_particle(level, at),
            Outcome::BubbleParticles(pos) => self.bubble_particles(level, pos),
            Outcome::HoneySlide(at, source, silent) => self.honey_slide(level, entity, (at, source, silent)),
            Outcome::Pressed(pos, state, source) => self.press(level, pos, state, source),
            Outcome::Shriek(pos, source) => {
                if let Some(player) = self.online_source(source).player {
                    self.try_shriek(level, pos, player);
                }
            }
            Outcome::LightOre(pos) => {
                self.shared.world.levels[level].step_on_redstone_ore(pos);
                self.send_level_events(level);
            }
            Outcome::StampEgg(pos) => self.stamp_turtle_egg(level, pos),
            Outcome::CrackIce(pos) => {
                self.shared.world.levels[level].step_on_brittle_ice(pos);
                self.send_level_events(level);
            }
            Outcome::SensorStep(pos, position, source) => {
                let source = self.online_source(source);
                self.shared.world.levels[level].step_on_sensor(pos, position, source);
            }
            Outcome::Splash(at) => self.controller_splash(level, entity, at),
            Outcome::Hopper(pos) => {
                if let Some(id) = entity {
                    self.catch_in_hopper(level, id, pos);
                }
            }
            Outcome::EnteredBlock(state) => {
                if let Some(id) = entity {
                    self.pearl_owner_entered(level, id, state);
                }
            }
            Outcome::SlidDown(_) | Outcome::Portal(..) => {}
        }
    }

    fn honey_slide(&mut self, level: usize, entity: Option<i32>, (at, source, silent): ([f64; 3], i32, bool)) {
        let random = &mut self.shared.world.levels[level].random;
        if random.next_int_bounded(HONEY_CHANCE) == 0 && !silent {
            let sound = Footstep { sound: sound_id(HONEY_SLIDE_SOUND).into(), volume: 1.0, pitch: 1.0, position: at };
            self.play_footstep(level, &sound, source, None);
        }
        let random = &mut self.shared.world.levels[level].random;
        if random.next_int_bounded(HONEY_CHANCE) == 0
            && let Some(id) = entity
        {
            self.send_to_entity_trackers(level, id, &play::entity_event(id, HONEY_EVENT));
        }
    }

    fn snow_particle(&mut self, level: usize, at: [f64; 3]) {
        let random = &mut self.shared.world.levels[level].random;
        if !random.next_boolean() {
            return;
        }
        let mut between = || (random.next_float() * 2.0 - 1.0) * SNOW_SPEED;
        let x = between();
        let z = between();
        let particles = SimpleParticles { particle: calcite_data::particle_id("minecraft:snowflake"), position: at, spread: [0.0; 3], speed: [x, SNOW_RISE, z], count: 1 };
        self.send_nearby_packet(level, at, play::alternative_particles(&particles));
    }

    fn bubble_particles(&mut self, level: usize, pos: [i32; 3]) {
        let (splash, bubble) = (calcite_data::particle_id("minecraft:splash"), calcite_data::particle_id("minecraft:bubble"));
        for _ in 0..BUBBLE_PAIRS {
            let random = &mut self.shared.world.levels[level].random;
            let at = |random: &mut calcite_random::LegacyRandom| {
                let x = f64::from(pos[0]) + random.next_double();
                let z = f64::from(pos[2]) + random.next_double();
                [x, f64::from(pos[1] + 1), z]
            };
            let splash_at = at(random);
            let bubble_at = at(random);
            let first = SimpleParticles { particle: splash, position: splash_at, spread: [0.0; 3], speed: [SPLASH_SPEED; 3], count: 1 };
            self.send_nearby_particles(level, splash_at, &first);
            let second = SimpleParticles { particle: bubble, position: bubble_at, spread: [0.0, BUBBLE_RISE, 0.0], speed: [BUBBLE_SPEED; 3], count: 1 };
            self.send_nearby_particles(level, bubble_at, &second);
        }
    }
}
