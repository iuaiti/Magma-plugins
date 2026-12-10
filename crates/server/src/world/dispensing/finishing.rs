use std::sync::LazyLock;

use calcite_data::{DispenseBehavior, DispenseSound, FloatProvider, SoundEvent};
use calcite_random::RandomSource;

use super::super::Level;
use super::super::blocks::sound_event;
use super::{DISPENSE_FAILED, DISPENSE_SMOKE, DISPENSED, Source};

const SOUND_OFFSET: f64 = 0.5;
const LAUNCH_PITCH: f32 = 1.2;
const IGNITE_PITCH_BASE: f32 = 0.8;
const IGNITE_PITCH_SPREAD: f32 = 0.4;

static BOTTLE_FILL: LazyLock<u32> = LazyLock::new(|| sound_event("minecraft:item.bottle.fill"));
static FLINT_AND_STEEL: LazyLock<u32> = LazyLock::new(|| sound_event("minecraft:item.flintandsteel.use"));
static DISPENSER_LAUNCH: LazyLock<u32> = LazyLock::new(|| sound_event("minecraft:block.dispenser.launch"));

fn default_launch() -> DispenseSound {
    DispenseSound { sound: SoundEvent::Registered(*DISPENSER_LAUNCH), volume: FloatProvider::Constant(1.0), pitch: FloatProvider::Constant(LAUNCH_PITCH) }
}

impl Level {
    pub fn dispense_stopped(&mut self, source: Source, behavior: DispenseBehavior, success: bool) {
        if behavior == DispenseBehavior::InsertIntoContainer {
            return;
        }
        self.dispense_animation(source);
        if success {
            self.dispense_success_sound(source, behavior);
        } else {
            self.level_event(DISPENSE_FAILED, source.pos, 0);
        }
    }

    pub fn dispense_exhausted(&mut self, source: Source) {
        self.level_event(DISPENSE_FAILED, source.pos, 0);
        self.dispense_animation(source);
    }

    pub(super) fn dispensed_with_click(&mut self, source: Source) {
        self.level_event(DISPENSED, source.pos, 0);
        self.dispense_animation(source);
    }

    fn dispense_animation(&mut self, source: Source) {
        self.level_event(DISPENSE_SMOKE, source.pos, source.facing as i32);
    }

    fn dispense_success_sound(&mut self, source: Source, behavior: DispenseBehavior) {
        match behavior {
            DispenseBehavior::FillBottle => self.play_sound_at(*BOTTLE_FILL, source.toward_facing(SOUND_OFFSET), 1.0, 1.0, false),
            DispenseBehavior::Ignite => {
                let pitch = self.random.next_float() * IGNITE_PITCH_SPREAD + IGNITE_PITCH_BASE;
                self.play_sound(*FLINT_AND_STEEL, source.target(), 1.0, pitch);
            }
            DispenseBehavior::ShootProjectile(shot) => {
                let sound = shot.sound.unwrap_or_else(default_launch);
                let volume = sound.volume.sample(&mut self.random);
                let pitch = sound.pitch.sample(&mut self.random);
                self.play_sound_at(sound.sound, source.toward_facing(SOUND_OFFSET), volume, pitch, false);
            }
            _ => self.level_event(DISPENSED, source.pos, 0),
        }
    }
}
