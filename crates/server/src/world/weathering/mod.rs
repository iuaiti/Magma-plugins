mod copper;
mod coral;
mod farmland;
mod cracking;
mod leaves;
mod melting;
mod spread;

use std::sync::LazyLock;

pub use cracking::is_frosted_ice;

use calcite_data::Block;

use super::tags::{BLOCK_REGISTRY, FLUID_REGISTRY, Tag};

struct Known {
    snow: Block,
    netherrack: Block,
    maintains_farmland: Tag,
    water: Tag,
}

fn known() -> &'static Known {
    static KNOWN: LazyLock<Known> = LazyLock::new(|| Known {
        snow: Block::from_name("minecraft:snow").expect("snow is a vanilla block"),
        netherrack: Block::from_name("minecraft:netherrack").expect("netherrack is a vanilla block"),
        maintains_farmland: Tag::load(BLOCK_REGISTRY, "minecraft:maintains_farmland"),
        water: Tag::load(FLUID_REGISTRY, "minecraft:water"),
    });
    &KNOWN
}
