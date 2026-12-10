#[allow(dead_code, clippy::all)]
pub mod generated {
    wasmtime::component::bindgen!({
        path: "wit/pumpkin/v0.1",
        world: "plugin",
        imports: { default: trappable },
    });
}

use wasmtime::component::types::ComponentItem;
use wasmtime::component::{Component, Linker, ResourceType};

use crate::plugin::state::PluginState;

const WASI_P2_PREFIXES: &[&str] = &[
    "wasi:clocks/wall-clock@0.2.",
    "wasi:clocks/monotonic-clock@0.2.",
    "wasi:filesystem/preopens@0.2.",
    "wasi:filesystem/types@0.2.",
    "wasi:random/random@0.2.",
    "wasi:random/insecure@0.2.",
    "wasi:random/insecure-seed@0.2.",
    "wasi:cli/exit@0.2.",
    "wasi:cli/environment@0.2.",
    "wasi:cli/stdin@0.2.",
    "wasi:cli/stdout@0.2.",
    "wasi:cli/stderr@0.2.",
    "wasi:cli/terminal-input@0.2.",
    "wasi:cli/terminal-output@0.2.",
    "wasi:cli/terminal-stdin@0.2.",
    "wasi:cli/terminal-stdout@0.2.",
    "wasi:cli/terminal-stderr@0.2.",
    "wasi:io/error@0.2.",
    "wasi:io/poll@0.2.",
    "wasi:io/streams@0.2.",
    "wasi:sockets/tcp-create-socket@0.2.",
    "wasi:sockets/instance-network@0.2.",
    "wasi:sockets/network@0.2.",
    "wasi:sockets/tcp@0.2.",
    "wasi:sockets/udp@0.2.",
    "wasi:sockets/udp-create-socket@0.2.",
    "wasi:sockets/ip-name-lookup@0.2.",
    "wasi:http/types@0.2.",
    "wasi:http/outgoing-handler@0.2.",
];

pub(crate) fn is_provided_wasi_p2(name: &str) -> bool {
    WASI_P2_PREFIXES
        .iter()
        .any(|prefix| name.starts_with(prefix))
}

fn is_fully_implemented_pumpkin(name: &str, skip_ipc: bool) -> bool {
    matches!(
        name,
        "pumpkin:plugin/logging@0.1.0"
            | "pumpkin:plugin/context@0.1.0"
            | "pumpkin:plugin/server@0.1.0"
            | "pumpkin:plugin/text@0.1.0"
            | "pumpkin:plugin/scheduler@0.1.0"
            | "pumpkin:plugin/command@0.1.0"
    ) || (!skip_ipc && name == "pumpkin:plugin/ipc@0.1.0")
}

fn define_trap_func(
    linker_inst: &mut wasmtime::component::LinkerInstance<'_, PluginState>,
    name: &str,
    fqn: String,
) {
    let _ = linker_inst.func_new(name, move |_, _, _, _| {
        wasmtime::bail!("unknown import: `{fqn}` has not been defined")
    });
}

fn define_trap_resource(
    linker_inst: &mut wasmtime::component::LinkerInstance<'_, PluginState>,
    seen_resources: &mut Vec<ResourceType>,
    name: &str,
    rty: ResourceType,
) {
    if !seen_resources.contains(&rty) {
        seen_resources.push(rty);
        let _ = linker_inst.resource(name, ResourceType::host::<()>(), |_, _| Ok(()));
    }
}

fn record_instance_resources(
    engine: &wasmtime::Engine,
    inst_ty: &wasmtime::component::types::ComponentInstance,
    seen_resources: &mut Vec<ResourceType>,
) {
    for (_, ext) in inst_ty.exports(engine) {
        if let ComponentItem::Resource(rty) = ext.ty
            && !seen_resources.contains(&rty)
        {
            seen_resources.push(rty);
        }
    }
}

/// Defines any unimplemented component imports as traps while preserving linked
/// WASI P2 and implemented Pumpkin interfaces and any pre-registered stubs.
pub fn define_unknown_imports_as_traps_preserving_wasi(
    linker: &mut Linker<PluginState>,
    engine: &wasmtime::Engine,
    component: &Component,
    skip_ipc: bool,
) -> wasmtime::Result<()> {
    let imports = component
        .component_type()
        .imports(engine)
        .map(|(name, ext)| (name.to_owned(), ext.ty))
        .collect::<Vec<_>>();
    let mut seen_resources: Vec<ResourceType> = Vec::new();

    for (import_name, import_ty) in imports {
        if is_provided_wasi_p2(&import_name) || is_fully_implemented_pumpkin(&import_name, skip_ipc)
        {
            match &import_ty {
                ComponentItem::ComponentInstance(inst_ty) => {
                    record_instance_resources(engine, inst_ty, &mut seen_resources);
                }
                ComponentItem::Resource(rty) => {
                    if !seen_resources.contains(rty) {
                        seen_resources.push(*rty);
                    }
                }
                _ => {}
            }
            continue;
        }
        match import_ty {
            ComponentItem::ComponentInstance(inst_ty) => {
                let mut linker_inst = linker.instance(&import_name)?;
                let exports = inst_ty
                    .exports(engine)
                    .map(|(n, ext)| (n.to_owned(), ext.ty))
                    .collect::<Vec<_>>();
                for (export_name, export_ty) in exports {
                    match export_ty {
                        ComponentItem::ComponentFunc(_) => {
                            let fqn = format!("{import_name}#{export_name}");
                            define_trap_func(&mut linker_inst, &export_name, fqn);
                        }
                        ComponentItem::Resource(rty) => {
                            define_trap_resource(
                                &mut linker_inst,
                                &mut seen_resources,
                                &export_name,
                                rty,
                            );
                        }
                        _ => {}
                    }
                }
            }
            ComponentItem::ComponentFunc(_) => {
                let mut root = linker.root();
                let fqn = import_name.clone();
                define_trap_func(&mut root, &import_name, fqn);
            }
            ComponentItem::Resource(rty) => {
                let mut root = linker.root();
                define_trap_resource(&mut root, &mut seen_resources, &import_name, rty);
            }
            ComponentItem::Component(_) | ComponentItem::Module(_) => {
                wasmtime::bail!(
                    "unable to define unknown component/module import `{import_name}` as trap"
                );
            }
            _ => {}
        }
    }

    Ok(())
}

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
