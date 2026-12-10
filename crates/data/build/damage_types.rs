use std::fmt::Write;
use crate::network::Network;

const REGISTRY: &str = "minecraft:damage_type";
pub const TAGS: [&str; 34] = [
    "bypasses_invulnerability",
    "is_fire",
    "is_fall",
    "is_drowning",
    "is_freezing",
    "bypasses_cooldown",
    "damages_helmet",
    "no_impact",
    "no_knockback",
    "bypasses_armor",
    "bypasses_effects",
    "bypasses_resistance",
    "bypasses_enchantments",
    "always_most_significant_fall",
    "no_anger",
    "panic_causes",
    "is_projectile",
    "is_lightning",
    "is_explosion",
    "can_break_armor_stand",
    "always_kills_armor_stands",
    "burns_armor_stands",
    "ignites_armor_stands",
    "burn_from_stepping",
    "no_wolf_retaliation",
    "panic_environmental_causes",
    "bypasses_wolf_armor",
    "always_triggers_silverfish",
    "avoids_guardian_thorns",
    "witch_resistant_to",
    "wither_immune_to",
    "sulfur_cube_with_block_immune_to",
    "no_hurt_sound",
    "cannot_hurt_perching_ender_dragon",
];

pub fn generate(network: &Network, out: &mut String) {
    let entries = &network.entries[REGISTRY];
    let mut constants = String::new();
    for (bit, tag) in TAGS.iter().enumerate() {
        write!(constants, "pub const {}: crate::DamageTag = 1 << {bit};", tag.to_uppercase()).unwrap();
    }
    writeln!(out, "pub mod damage_tags {{ {constants} }}").unwrap();
    writeln!(out, "pub static DAMAGE_TAG_NAMES: [&str; {}] = {TAGS:?};", TAGS.len()).unwrap();
    let mut ids = String::new();
    for name in entries {
        let file = name.trim_start_matches("minecraft:");
        write!(ids, "pub static {}: super::RuntimeId = super::RuntimeId::new({REGISTRY:?}, {name:?});", file.to_uppercase()).unwrap();
    }
    writeln!(out, "pub mod damage_type_ids {{ {ids} }}").unwrap();
}
