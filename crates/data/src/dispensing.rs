use std::sync::OnceLock;

use crate::{FloatProvider, SoundEvent};

#[derive(Clone, Copy, Debug, PartialEq)]
pub struct DispenseSound {
    pub sound: SoundEvent,
    pub volume: FloatProvider,
    pub pitch: FloatProvider,
}

#[derive(Clone, Copy, Debug, PartialEq)]
pub struct ShootProjectile {
    pub offset: [f64; 3],
    pub scale: f64,
    pub uncertainty: f32,
    pub power: f32,
    pub sound: Option<DispenseSound>,
}

impl ShootProjectile {
    pub const DEFAULT: ShootProjectile = ShootProjectile { offset: [0.0, 0.1, 0.0], scale: 0.7_f32 as f64, uncertainty: 6.0, power: 1.1, sound: None };
}

#[derive(Clone, Copy, Debug, PartialEq)]
pub enum DispenseBehavior {
    BrushArmadillo,
    ChargeRespawnAnchor,
    ConvertToMud,
    DropItem,
    EmptyBucket,
    Equip,
    EquipChest,
    EquipSulfurCube,
    FillBottle,
    FillBucket,
    GrowPlant,
    Ignite,
    InsertIntoContainer,
    PlaceArmorStand,
    PlaceBoat,
    PlaceMinecart,
    PlaceBlock,
    Shear,
    ShootProjectile(ShootProjectile),
    SpawnGolemFromCarvedPumpkin,
    SpawnMob,
    SpawnTnt,
    SpawnWitherFromWitherSkeletonSkull,
    TransformBlock(u32),
}

impl DispenseBehavior {
    pub fn unit(name: &str) -> Option<DispenseBehavior> {
        Some(match name {
            "minecraft:brush_armadillo" => DispenseBehavior::BrushArmadillo,
            "minecraft:charge_respawn_anchor" => DispenseBehavior::ChargeRespawnAnchor,
            "minecraft:convert_to_mud" => DispenseBehavior::ConvertToMud,
            "minecraft:drop_item" => DispenseBehavior::DropItem,
            "minecraft:empty_bucket" => DispenseBehavior::EmptyBucket,
            "minecraft:equip" => DispenseBehavior::Equip,
            "minecraft:equip_chest" => DispenseBehavior::EquipChest,
            "minecraft:equip_sulfur_cube" => DispenseBehavior::EquipSulfurCube,
            "minecraft:fill_bottle" => DispenseBehavior::FillBottle,
            "minecraft:fill_bucket" => DispenseBehavior::FillBucket,
            "minecraft:grow_plant" => DispenseBehavior::GrowPlant,
            "minecraft:ignite" => DispenseBehavior::Ignite,
            "minecraft:insert_into_container" => DispenseBehavior::InsertIntoContainer,
            "minecraft:place_armor_stand" => DispenseBehavior::PlaceArmorStand,
            "minecraft:place_boat" => DispenseBehavior::PlaceBoat,
            "minecraft:place_minecart" => DispenseBehavior::PlaceMinecart,
            "minecraft:place_block" => DispenseBehavior::PlaceBlock,
            "minecraft:shear" => DispenseBehavior::Shear,
            "minecraft:spawn_golem_from_carved_pumpkin" => DispenseBehavior::SpawnGolemFromCarvedPumpkin,
            "minecraft:spawn_mob" => DispenseBehavior::SpawnMob,
            "minecraft:spawn_tnt" => DispenseBehavior::SpawnTnt,
            "minecraft:spawn_wither_from_wither_skeleton_skull" => DispenseBehavior::SpawnWitherFromWitherSkeletonSkull,
            _ => return None,
        })
    }
}

static BEHAVIORS: OnceLock<Vec<&'static [DispenseBehavior]>> = OnceLock::new();

pub fn install_dispense_behaviors(behaviors: Vec<&'static [DispenseBehavior]>) {
    if BEHAVIORS.set(behaviors).is_err() {
        panic!("the dispense behaviors are installed once per process");
    }
}

pub fn dispense_behaviors(id: u32) -> &'static [DispenseBehavior] {
    BEHAVIORS.get().expect("the world registries are loaded before dispensing")[id as usize]
}
