use std::sync::OnceLock;

#[derive(Clone, Copy, Debug, PartialEq)]
pub enum SoundEvent {
    Registered(u32),
    Direct(&'static str, Option<f32>),
}

impl From<u32> for SoundEvent {
    fn from(id: u32) -> SoundEvent {
        SoundEvent::Registered(id)
    }
}

pub struct ItemInstrument {
    pub sound_event: SoundEvent,
    pub use_duration: f32,
    pub range: f32,
    pub durability_damage: i32,
}

static ITEM_INSTRUMENTS: OnceLock<Vec<ItemInstrument>> = OnceLock::new();

pub fn install_instruments(instruments: Vec<ItemInstrument>) {
    if ITEM_INSTRUMENTS.set(instruments).is_err() {
        panic!("the instruments are installed once per process");
    }
}

pub fn item_instrument(id: u32) -> Option<&'static ItemInstrument> {
    ITEM_INSTRUMENTS.get().expect("the world registries are loaded before instruments are read").get(id as usize)
}
