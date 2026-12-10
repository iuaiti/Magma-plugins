use std::sync::OnceLock;

use crate::{FloatProvider, HolderSet, LocationEffect, SoundEvent};

pub struct ArchetypeModifier {
    pub attribute: usize,
    pub id: &'static str,
    pub amount: f64,
    pub operation: u8,
}

#[derive(Clone, Copy)]
pub struct ArchetypeExplosion {
    pub power: i32,
    pub causes_fire: bool,
    pub fuse: i32,
}

#[derive(Clone, Copy)]
pub struct ContactDamage {
    pub damage_type: u32,
    pub amount: FloatProvider,
    pub attribute_to_source: bool,
}

#[derive(Clone, Copy)]
pub struct ArchetypeSounds {
    pub hit: Option<SoundEvent>,
    pub push: Option<SoundEvent>,
    pub push_threshold: f32,
    pub push_cooldown: f32,
}

pub struct SulfurCubeArchetype {
    pub items: HolderSet,
    pub modifiers: &'static [ArchetypeModifier],
    pub buoyant: bool,
    pub explosion: Option<ArchetypeExplosion>,
    pub contact_damage: Option<ContactDamage>,
    pub knockback: [f32; 2],
    pub sounds: ArchetypeSounds,
    pub location_effects: &'static [LocationEffect],
}

static ARCHETYPES: OnceLock<Vec<SulfurCubeArchetype>> = OnceLock::new();

pub fn install_sulfur_cube_archetypes(archetypes: Vec<SulfurCubeArchetype>) {
    if ARCHETYPES.set(archetypes).is_err() {
        panic!("the sulfur cube archetypes are installed once per process");
    }
}

pub fn sulfur_cube_archetypes() -> &'static [SulfurCubeArchetype] {
    ARCHETYPES.get().expect("the world registries are loaded before sulfur cube archetypes are read")
}
