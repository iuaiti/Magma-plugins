use calcite_data::{SoundHolder, registry};
use calcite_protocol::play::{self, SimpleParticles, Sound};
use calcite_random::RandomSource;

use super::play::{HeldSound, PARTICLE_RANGE, ShieldSound};
use super::entities::Heard;
use super::play::body::Footstep;
use super::{Game, send};
use crate::messages::ConnectionId;

pub const SOUND_EVENTS: &str = "minecraft:sound_event";
const DEFAULT_RANGE: f32 = 16.0;
pub const HOSTILE: i32 = 5;
pub const BLOCKS: i32 = 4;
pub const NEUTRAL: i32 = 6;
pub const PLAYERS: i32 = 7;
pub const LEVEL_UP: SoundEvent = SoundEvent {
    name: "minecraft:entity.player.levelup",
    source: PLAYERS,
};
pub const LEVEL_UP_PITCH: f32 = 1.0;

pub struct SoundEvent {
    pub name: &'static str,
    pub source: i32,
}

pub struct PlacedSound {
    pub level: usize,
    pub position: [f64; 3],
    pub volume: f32,
    pub range: Option<f32>,
    pub packet: Vec<u8>,
}

impl PlacedSound {
    pub fn reach(&self) -> f64 {
        f64::from(self.range.unwrap_or_else(|| range(self.volume)))
    }
}

pub fn range(volume: f32) -> f32 {
    if volume > 1.0 { DEFAULT_RANGE * volume } else { DEFAULT_RANGE }
}

pub fn sound_id(name: &str) -> u32 {
    registry(SOUND_EVENTS)
        .and_then(|events| events.id_of(name))
        .unwrap_or_else(|| panic!("{name} is a vanilla sound event")) as u32
}

pub fn holder_packet(holder: SoundHolder, sound: &Sound) -> (Vec<u8>, Option<f32>) {
    match holder {
        SoundHolder::Registered(name) => (play::sound(sound_id(name) as i32, sound), None),
        SoundHolder::Direct(name, range) => (play::direct_sound(name, range, sound).expect("an identifier fits a sound packet"), range),
    }
}

pub fn event_packet(event: calcite_data::SoundEvent, sound: &Sound) -> (Vec<u8>, Option<f32>) {
    match event {
        calcite_data::SoundEvent::Registered(id) => (play::sound(id as i32, sound), None),
        calcite_data::SoundEvent::Direct(name, range) => {
            (play::direct_sound(name, range, sound).expect("an identifier fits a sound packet"), range)
        }
    }
}

pub fn entity_event_packet(event: calcite_data::SoundEvent, (source, entity): (i32, i32), (volume, pitch): (f32, f32), seed: i64) -> (Vec<u8>, Option<f32>) {
    match event {
        calcite_data::SoundEvent::Registered(id) => (play::sound_entity(id as i32, source, entity, volume, pitch, seed), None),
        calcite_data::SoundEvent::Direct(name, range) => (
            play::direct_sound_entity(name, range, (source, entity), (volume, pitch), seed).expect("an identifier fits a sound packet"),
            range,
        ),
    }
}

pub fn sound_packet(event: &SoundEvent, position: [f64; 3], volume: f32, pitch: f32, seed: i64) -> Vec<u8> {
    play::sound(sound_id(event.name) as i32, &Sound {
        source: event.source,
        position,
        volume,
        pitch,
        seed,
    })
}

impl Game {
    pub(super) fn play_sound(&self, level: usize, event: &SoundEvent, position: [f64; 3], volume: f32, pitch: f32) {
        let seed = self.shared.world.levels[level].sound_seeds.borrow_mut().next_long();
        let packet = sound_packet(event, position, volume, pitch, seed);
        self.send_sound(&PlacedSound { range: None, level, position, volume, packet }, None);
    }

    pub(super) fn play_footstep(&self, level: usize, step: &Footstep, source: i32, except: Option<ConnectionId>) {
        let seed = self.shared.world.levels[level].sound_seeds.borrow_mut().next_long();
        let sound = Sound {
            source,
            position: step.position,
            volume: step.volume,
            pitch: step.pitch,
            seed,
        };
        let (packet, range) = event_packet(step.sound, &sound);
        self.send_sound(&PlacedSound { range, level, position: step.position, volume: step.volume, packet }, except);
    }

    pub(super) fn play_heard(&self, level: usize, entity: i32, heard: &Heard) {
        let except = heard.except.and_then(|uuid| self.player_by_profile(uuid));
        let step = &heard.sound;
        let seed = self.shared.world.levels[level].sound_seeds.borrow_mut().next_long();
        let (packet, range) = if heard.entity {
            entity_event_packet(step.sound, (heard.source, entity), (step.volume, step.pitch), seed)
        } else {
            let sound = Sound { source: heard.source, position: step.position, volume: step.volume, pitch: step.pitch, seed };
            event_packet(step.sound, &sound)
        };
        self.send_sound(&PlacedSound { range, level, position: step.position, volume: step.volume, packet }, except);
    }

    pub(super) fn send_nearby_particles(&self, level: usize, position: [f64; 3], particles: &SimpleParticles) {
        self.send_nearby_packet(level, position, play::simple_particles(particles));
    }

    pub(super) fn send_nearby_packet(&self, level: usize, position: [f64; 3], packet: Vec<u8>) -> bool {
        let mut sent = false;
        for (id, player) in self.in_game() {
            if player.level_index() == level && player.block_center_within(position, PARTICLE_RANGE) {
                send(&self.peers[&id].commands, packet.clone());
                sent = true;
            }
        }
        sent
    }

    pub(super) fn send_sound(&self, sound: &PlacedSound, except: Option<ConnectionId>) {
        let reach = sound.reach();
        for (id, player) in self.in_game() {
            if player.level_index() != sound.level || Some(id) == except {
                continue;
            }
            let distance: f64 = sound
                .position
                .iter()
                .zip(player.position())
                .map(|(from, to)| (from - to) * (from - to))
                .sum();
            if distance < reach * reach {
                send(&self.peers[&id].commands, sound.packet.clone());
            }
        }
    }

    pub(super) fn play_shield_sound(&mut self, level: usize, shield: &ShieldSound) {
        let pitch = ShieldSound::pitch(self.shared.world.levels[level].random.next_float());
        self.play_held(level, &shield.sound, PLAYERS, shield.position, (shield.volume, pitch), None);
    }

    pub(super) fn play_held(&self, level: usize, sound: &HeldSound, source: i32, position: [f64; 3], (volume, pitch): (f32, f32), except: Option<ConnectionId>) {
        let seed = self.shared.world.levels[level].sound_seeds.borrow_mut().next_long();
        let placed = Sound { source, position, volume, pitch, seed };
        let (packet, range) = sound.packet(&placed);
        self.send_sound(&PlacedSound { range, level, position, volume, packet }, except);
    }
}
