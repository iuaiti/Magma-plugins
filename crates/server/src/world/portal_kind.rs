use std::sync::LazyLock;

use calcite_data::{Block, BlockState};

use super::blocks::named;

pub const OVERWORLD: &str = "minecraft:overworld";
pub const NETHER: &str = "minecraft:the_nether";
pub const END: &str = "minecraft:the_end";

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum PortalKind {
    Nether,
    End,
    Gateway,
}

static KINDS: LazyLock<[(Block, PortalKind); 3]> = LazyLock::new(|| {
    [
        (named("minecraft:nether_portal"), PortalKind::Nether),
        (named("minecraft:end_portal"), PortalKind::End),
        (named("minecraft:end_gateway"), PortalKind::Gateway),
    ]
});

pub fn portal_kind(state: BlockState) -> Option<PortalKind> {
    KINDS.iter().find(|(block, _)| *block == state.block()).map(|(_, kind)| *kind)
}

pub fn resets_player_fall(state: BlockState, instant_nether_portals: bool) -> bool {
    match portal_kind(state) {
        Some(PortalKind::Nether) => instant_nether_portals,
        Some(PortalKind::End | PortalKind::Gateway) => true,
        None => false,
    }
}
