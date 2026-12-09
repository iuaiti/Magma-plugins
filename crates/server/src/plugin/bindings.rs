#[allow(dead_code, clippy::all)]
pub mod generated {
    wasmtime::component::bindgen!({
        path: "wit/pumpkin/v0.1",
        world: "plugin",
        imports: { default: trappable },
    });
}

use wasmtime::component::{Component, Linker, ResourceType};

use crate::plugin::state::PluginState;

macro_rules! trap_resources {
    ($linker:expr, $iface:expr, $( ($wit_name:expr, $ty:ty) ),* $(,)?) => {{
        let mut instance = $linker.instance($iface)?;
        $(
            instance.resource($wit_name, ResourceType::host::<$ty>(), |_, _| Ok(()))?;
        )*
    }};
}

/// Registers host resource types for WIT interfaces whose methods are left
/// unimplemented so `define_unknown_imports_as_traps` traps method calls
/// cleanly without failing component instantiation on mismatched resource types.
pub fn register_trapped_resource_types(linker: &mut Linker<PluginState>) -> wasmtime::Result<()> {
    use generated::pumpkin::plugin as wit;

    trap_resources!(
        linker,
        "pumpkin:plugin/world@0.1.0",
        ("entity", wit::world::Entity),
        ("living-entity", wit::world::LivingEntity),
        ("mob", wit::world::Mob),
        ("chunk", wit::world::Chunk),
        ("world-border", wit::world::WorldBorder),
        ("world", wit::world::World),
        ("chunk-buffer", wit::world::ChunkBuffer),
    );
    trap_resources!(
        linker,
        "pumpkin:plugin/item-stack@0.1.0",
        ("item-stack", wit::item_stack::ItemStack),
    );
    trap_resources!(
        linker,
        "pumpkin:plugin/inventory@0.1.0",
        ("inventory", wit::inventory::Inventory),
        ("player-inventory", wit::inventory::PlayerInventory),
    );
    trap_resources!(
        linker,
        "pumpkin:plugin/boss-bar@0.1.0",
        ("boss-bar", wit::boss_bar::BossBar),
    );
    trap_resources!(linker, "pumpkin:plugin/gui@0.1.0", ("gui", wit::gui::Gui));
    trap_resources!(
        linker,
        "pumpkin:plugin/scoreboard@0.1.0",
        ("scoreboard", wit::scoreboard::Scoreboard),
        ("bedrock-scoreboard", wit::scoreboard::BedrockScoreboard),
    );
    trap_resources!(
        linker,
        "pumpkin:plugin/recipe@0.1.0",
        ("recipe-manager", wit::recipe::RecipeManager),
    );
    trap_resources!(
        linker,
        "pumpkin:plugin/enchantments@0.1.0",
        ("enchantment-manager", wit::enchantments::EnchantmentManager),
    );
    trap_resources!(
        linker,
        "pumpkin:plugin/datapack@0.1.0",
        ("datapack-manager", wit::datapack::DatapackManager),
    );
    trap_resources!(
        linker,
        "pumpkin:plugin/display@0.1.0",
        ("display-entity", wit::display::DisplayEntity),
        ("block-display-entity", wit::display::BlockDisplayEntity),
        ("item-display-entity", wit::display::ItemDisplayEntity),
        ("text-display-entity", wit::display::TextDisplayEntity),
        ("interaction-entity", wit::display::InteractionEntity),
    );
    trap_resources!(
        linker,
        "pumpkin:plugin/block-entity@0.1.0",
        ("block-entity", wit::block_entity::BlockEntity),
        (
            "container-block-entity",
            wit::block_entity::ContainerBlockEntity
        ),
        (
            "command-block-entity",
            wit::block_entity::CommandBlockEntity
        ),
        ("sign-block-entity", wit::block_entity::SignBlockEntity),
        (
            "jukebox-block-entity",
            wit::block_entity::JukeboxBlockEntity
        ),
        ("chest-block-entity", wit::block_entity::ChestBlockEntity),
        (
            "mob-spawner-block-entity",
            wit::block_entity::MobSpawnerBlockEntity
        ),
        ("map-block-entity", wit::block_entity::MapBlockEntity),
        (
            "hanging-sign-block-entity",
            wit::block_entity::HangingSignBlockEntity
        ),
        (
            "trapped-chest-block-entity",
            wit::block_entity::TrappedChestBlockEntity
        ),
        ("banner-block-entity", wit::block_entity::BannerBlockEntity),
        ("barrel-block-entity", wit::block_entity::BarrelBlockEntity),
        ("beacon-block-entity", wit::block_entity::BeaconBlockEntity),
        ("bed-block-entity", wit::block_entity::BedBlockEntity),
        (
            "beehive-block-entity",
            wit::block_entity::BeehiveBlockEntity
        ),
        ("bell-block-entity", wit::block_entity::BellBlockEntity),
        (
            "blasting-furnace-block-entity",
            wit::block_entity::BlastingFurnaceBlockEntity
        ),
        (
            "brewing-stand-block-entity",
            wit::block_entity::BrewingStandBlockEntity
        ),
        (
            "brushable-block-block-entity",
            wit::block_entity::BrushableBlockBlockEntity
        ),
        (
            "calibrated-sculk-sensor-block-entity",
            wit::block_entity::CalibratedSculkSensorBlockEntity
        ),
        (
            "campfire-block-entity",
            wit::block_entity::CampfireBlockEntity
        ),
        (
            "chiseled-bookshelf-block-entity",
            wit::block_entity::ChiseledBookshelfBlockEntity
        ),
        (
            "comparator-block-entity",
            wit::block_entity::ComparatorBlockEntity
        ),
        (
            "conduit-block-entity",
            wit::block_entity::ConduitBlockEntity
        ),
        (
            "copper-golem-statue-block-entity",
            wit::block_entity::CopperGolemStatueBlockEntity
        ),
        (
            "crafter-block-entity",
            wit::block_entity::CrafterBlockEntity
        ),
        (
            "creaking-heart-block-entity",
            wit::block_entity::CreakingHeartBlockEntity
        ),
        (
            "daylight-detector-block-entity",
            wit::block_entity::DaylightDetectorBlockEntity
        ),
        (
            "decorated-pot-block-entity",
            wit::block_entity::DecoratedPotBlockEntity
        ),
        (
            "dispenser-block-entity",
            wit::block_entity::DispenserBlockEntity
        ),
        (
            "dropper-block-entity",
            wit::block_entity::DropperBlockEntity
        ),
        (
            "enchanting-table-block-entity",
            wit::block_entity::EnchantingTableBlockEntity
        ),
        (
            "end-gateway-block-entity",
            wit::block_entity::EndGatewayBlockEntity
        ),
        (
            "end-portal-block-entity",
            wit::block_entity::EndPortalBlockEntity
        ),
        (
            "ender-chest-block-entity",
            wit::block_entity::EnderChestBlockEntity
        ),
        (
            "furnace-block-entity",
            wit::block_entity::FurnaceBlockEntity
        ),
        ("hopper-block-entity", wit::block_entity::HopperBlockEntity),
        ("jigsaw-block-entity", wit::block_entity::JigsawBlockEntity),
        (
            "lectern-block-entity",
            wit::block_entity::LecternBlockEntity
        ),
        ("piston-block-entity", wit::block_entity::PistonBlockEntity),
        (
            "potent-sulfur-block-entity",
            wit::block_entity::PotentSulfurBlockEntity
        ),
        (
            "sculk-catalyst-block-entity",
            wit::block_entity::SculkCatalystBlockEntity
        ),
        (
            "sculk-sensor-block-entity",
            wit::block_entity::SculkSensorBlockEntity
        ),
        (
            "sculk-shrieker-block-entity",
            wit::block_entity::SculkShriekerBlockEntity
        ),
        ("shelf-block-entity", wit::block_entity::ShelfBlockEntity),
        (
            "shulker-box-block-entity",
            wit::block_entity::ShulkerBoxBlockEntity
        ),
        ("skull-block-entity", wit::block_entity::SkullBlockEntity),
        ("smoker-block-entity", wit::block_entity::SmokerBlockEntity),
        (
            "structure-block-block-entity",
            wit::block_entity::StructureBlockBlockEntity
        ),
        (
            "test-block-block-entity",
            wit::block_entity::TestBlockBlockEntity
        ),
        (
            "test-instance-block-block-entity",
            wit::block_entity::TestInstanceBlockBlockEntity
        ),
        (
            "trial-spawner-block-entity",
            wit::block_entity::TrialSpawnerBlockEntity
        ),
        ("vault-block-entity", wit::block_entity::VaultBlockEntity),
    );
    Ok(())
}

/// Registers minimal synchronous WASI P2 imports actually present on `component`
/// (random seeds/bytes for Rust `std` `HashMap` and empty CLI environment) so
/// guests compiled for `wasm32-wasip2` instantiate without `wasmtime-wasi`.
pub fn register_minimal_wasi(
    linker: &mut Linker<PluginState>,
    engine: &wasmtime::Engine,
    component: &Component,
) -> wasmtime::Result<()> {
    let import_names: Vec<String> = component
        .component_type()
        .imports(engine)
        .map(|(name, _)| name.to_owned())
        .collect();

    for name in import_names {
        if name.starts_with("wasi:random/insecure-seed@0.2.") {
            let mut inst = linker.instance(&name)?;
            inst.func_wrap("get-insecure-seed", |_, (): ()| {
                let mut buf = [0u8; 16];
                getrandom::fill(&mut buf)
                    .map_err(|err| wasmtime::format_err!("getrandom: {err}"))?;
                let a = u64::from_le_bytes(buf[..8].try_into().unwrap_or([0; 8]));
                let b = u64::from_le_bytes(buf[8..].try_into().unwrap_or([0; 8]));
                Ok(((a, b),))
            })?;
        } else if name.starts_with("wasi:random/random@0.2.") {
            let mut inst = linker.instance(&name)?;
            inst.func_wrap("get-random-bytes", |_, (len,): (u64,)| {
                let capped = usize::try_from(len).unwrap_or(usize::MAX).min(1024 * 1024);
                let mut buf = vec![0u8; capped];
                getrandom::fill(&mut buf)
                    .map_err(|err| wasmtime::format_err!("getrandom: {err}"))?;
                Ok((buf,))
            })?;
            inst.func_wrap("get-random-u64", |_, (): ()| {
                let mut buf = [0u8; 8];
                getrandom::fill(&mut buf)
                    .map_err(|err| wasmtime::format_err!("getrandom: {err}"))?;
                Ok((u64::from_le_bytes(buf),))
            })?;
        } else if name.starts_with("wasi:cli/environment@0.2.") {
            let mut inst = linker.instance(&name)?;
            inst.func_wrap("get-environment", |_, (): ()| {
                Ok((Vec::<(String, String)>::new(),))
            })?;
            inst.func_wrap("get-arguments", |_, (): ()| Ok((Vec::<String>::new(),)))?;
            inst.func_wrap("initial-cwd", |_, (): ()| Ok((None::<String>,)))?;
        }
    }
    Ok(())
}
