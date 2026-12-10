use calcite_data::{SoundHolder, registry};
use calcite_items::SoundRef;
use calcite_protocol::play::{self, Sound};
use calcite_random::RandomSource;

use super::super::PlayListener;
use super::super::advancements::Broadcast;
use super::super::sight::Signal;
use super::Stage;
use crate::game::send;
use crate::game::sounds::{PlacedSound, SOUND_EVENTS};

pub const BLOCK_CENTER: f64 = 0.5;

pub fn registered(name: &str) -> SoundRef<'static> {
    let id = registry(SOUND_EVENTS)
        .and_then(|events| events.id_of(name))
        .unwrap_or_else(|| panic!("{name} is a vanilla sound event"));
    SoundRef::Registered(id as u32)
}

pub fn holder_ref(sound: SoundHolder) -> SoundRef<'static> {
    match sound {
        SoundHolder::Registered(name) => registered(name),
        SoundHolder::Direct(name, range) => SoundRef::Direct(name, range),
    }
}

impl PlayListener {
    pub(super) fn placed_sound<'b>(&self, sound: SoundRef, source: i32, position: [f64; 3], volume: f32, pitch: f32, context: &impl Stage<'b>) -> PlacedSound {
        let seed = context.shared().world.levels[self.level].sound_seeds.borrow_mut().next_long();
        let placed = Sound {
            source,
            position,
            volume,
            pitch,
            seed,
        };
        let (packet, range) = match sound {
            SoundRef::Registered(id) => (play::sound(id as i32, &placed), None),
            SoundRef::Direct(name, range) => (play::direct_sound(name, range, &placed).expect("an identifier fits a sound packet"), range),
        };
        PlacedSound {
            range,
            level: self.level,
            position,
            volume,
            packet,
        }
    }

    pub(super) fn sound_for_all<'b>(&mut self, sound: SoundRef, source: i32, volume: f32, pitch: f32, context: &mut impl Stage<'b>) {
        let placed = self.placed_sound(sound, source, self.movement.body.position, volume, pitch, context);
        send(context.commands(), placed.packet.clone());
        self.announce_sound(placed, context);
    }

    pub(super) fn entity_sound_for_all<'b>(&mut self, sound: SoundRef, source: i32, (entity, position): (i32, [f64; 3]), context: &mut impl Stage<'b>) {
        let seed = context.shared().world.levels[self.level].sound_seeds.borrow_mut().next_long();
        let (packet, range) = match sound {
            SoundRef::Registered(id) => (play::sound_entity(id as i32, source, entity, 1.0, 1.0, seed), None),
            SoundRef::Direct(name, range) => (play::direct_sound_entity(name, range, (source, entity), (1.0, 1.0), seed).expect("an identifier fits a sound packet"), range),
        };
        let placed = PlacedSound { range, level: self.level, position, volume: 1.0, packet };
        send(context.commands(), placed.packet.clone());
        self.announce_sound(placed, context);
    }

    pub(super) fn entity_sound_for_others<'b>(&mut self, packet: Vec<u8>, volume: f32, context: &mut impl Stage<'b>) {
        let placed = PlacedSound { range: None, level: self.level, position: self.movement.body.position, volume, packet };
        self.announce_sound(placed, context);
    }

    pub(super) fn sound_for_others<'b>(&mut self, sound: SoundRef, source: i32, volume: f32, pitch: f32, context: &mut impl Stage<'b>) {
        let placed = self.placed_sound(sound, source, self.movement.body.position, volume, pitch, context);
        self.announce_sound(placed, context);
    }

    pub(super) fn sound_at_for_others<'b>(&mut self, sound: SoundRef, source: i32, position: [f64; 3], context: &mut impl Stage<'b>) {
        let placed = self.placed_sound(sound, source, position, 1.0, 1.0, context);
        self.announce_sound(placed, context);
    }

    fn announce_sound<'b>(&mut self, placed: PlacedSound, context: &impl Stage<'b>) {
        match context.hearing() {
            Some(hearing) => hearing.send_sound(self.entity_id, &placed),
            None => self.signal(Signal::Announce(Broadcast::Sound(placed))),
        }
    }

    pub(super) fn sound_at_block<'b>(&mut self, sound: SoundRef, source: i32, (volume, pitch): (f32, f32), context: &mut impl Stage<'b>) {
        let position = self.movement.body.position.map(|axis| axis.floor() + BLOCK_CENTER);
        let placed = self.placed_sound(sound, source, position, volume, pitch, context);
        send(context.commands(), placed.packet.clone());
        self.announce_sound(placed, context);
    }
}
