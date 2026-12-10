use calcite_items::{EquipSound, EquipmentSlot, SoundRef};
use calcite_protocol::play::{self, Sound};

use crate::game::sounds::sound_id;

const DEFAULT_SADDLE_SOUND: &str = "minecraft:entity.horse.saddle";

pub enum HeldSound {
    Registered(u32),
    Direct(String, Option<f32>),
}

impl HeldSound {
    pub fn packet(&self, sound: &Sound) -> (Vec<u8>, Option<f32>) {
        match self {
            HeldSound::Registered(id) => (play::sound(*id as i32, sound), None),
            HeldSound::Direct(name, range) => (play::direct_sound(name, *range, sound).expect("an identifier fits a sound packet"), *range),
        }
    }
}

pub fn held_sound(sound: SoundRef) -> HeldSound {
    match sound {
        SoundRef::Registered(id) => HeldSound::Registered(id),
        SoundRef::Direct(name, range) => HeldSound::Direct(name.to_owned(), range),
    }
}

pub fn held_equip_sound(sound: EquipSound) -> HeldSound {
    match sound {
        EquipSound::Registered(id) => HeldSound::Registered(id),
        EquipSound::Direct(name, range) => HeldSound::Direct(name.to_owned(), range),
    }
}

pub fn equip_sound_on(slot: EquipmentSlot, sound: EquipSound, saddle: Option<u32>) -> HeldSound {
    let default_saddle = slot == EquipmentSlot::Saddle && matches!(sound, EquipSound::Registered(id) if id == sound_id(DEFAULT_SADDLE_SOUND));
    match saddle.filter(|_| default_saddle) {
        Some(custom) => HeldSound::Registered(custom),
        None => held_equip_sound(sound),
    }
}
