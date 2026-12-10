use std::sync::OnceLock;

use crate::{Direction, SoundEvent};

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum TransformParticle {
    None,
    Scrape,
    WaxOn,
    WaxOff,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum DropStrategy {
    FromMiddle,
    ClickedFace,
}

pub struct TransformData {
    pub block_state_provider: &'static str,
    pub sound: Option<SoundEvent>,
    pub particle: TransformParticle,
    pub disallowed_faces: &'static [Direction],
    pub loot: Option<&'static str>,
    pub drop_strategy: DropStrategy,
    pub update_from_neighbors: bool,
    pub copper_chest: bool,
    pub consume_on_use: bool,
    pub item_damage_per_use: i32,
}

static BLOCK_TRANSFORMERS: OnceLock<Vec<&'static [TransformData]>> = OnceLock::new();

pub fn install_block_transformers(transformers: Vec<&'static [TransformData]>) {
    if BLOCK_TRANSFORMERS.set(transformers).is_err() {
        panic!("the block transformers are installed once per process");
    }
}

pub fn block_transformer(id: u32) -> &'static [TransformData] {
    BLOCK_TRANSFORMERS.get().expect("the world registries are loaded before block transformers are read").get(id as usize).copied().unwrap_or(&[])
}
