#[allow(dead_code, clippy::all)]
pub mod generated {
    wasmtime::component::bindgen!({
        path: "wit/pumpkin/v0.2",
        world: "plugin",
        imports: { default: trappable },
    });
}

use wasmtime::component::types::ComponentItem;
use wasmtime::component::{Component, Linker, ResourceType};

use crate::plugin::state::PluginState;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum PluginAbi {
    V1,
    V2,
}

pub fn detect_plugin_abi(engine: &wasmtime::Engine, component: &Component) -> PluginAbi {
    let ty = component.component_type();
    if ty
        .imports(engine)
        .chain(ty.exports(engine))
        .any(|(name, _)| name.starts_with("pumpkin:plugin/") && name.contains("@0.2."))
    {
        PluginAbi::V2
    } else {
        PluginAbi::V1
    }
}

const WASI_P3_PREFIXES: &[&str] = &[
    "wasi:cli/environment@0.3.",
    "wasi:cli/exit@0.3.",
    "wasi:cli/stdin@0.3.",
    "wasi:cli/stdout@0.3.",
    "wasi:cli/stderr@0.3.",
    "wasi:cli/terminal-input@0.3.",
    "wasi:cli/terminal-output@0.3.",
    "wasi:cli/terminal-stdin@0.3.",
    "wasi:cli/terminal-stdout@0.3.",
    "wasi:cli/terminal-stderr@0.3.",
    "wasi:clocks/monotonic-clock@0.3.",
    "wasi:clocks/system-clock@0.3.",
    "wasi:filesystem/preopens@0.3.",
    "wasi:filesystem/types@0.3.",
    "wasi:random/random@0.3.",
    "wasi:random/insecure@0.3.",
    "wasi:random/insecure-seed@0.3.",
    "wasi:sockets/ip-name-lookup@0.3.",
    "wasi:sockets/types@0.3.",
    "wasi:http/client@0.3.",
    "wasi:http/types@0.3.",
];

pub(crate) fn is_provided_wasi_p3(name: &str) -> bool {
    WASI_P3_PREFIXES
        .iter()
        .any(|prefix| name.starts_with(prefix))
}

fn is_fully_implemented_pumpkin_v2(name: &str, skip_ipc: bool) -> bool {
    matches!(
        name,
        "pumpkin:plugin/logging@0.2.0"
            | "pumpkin:plugin/uuid@0.2.0"
            | "pumpkin:plugin/scheduler@0.2.0"
            | "pumpkin:plugin/context@0.2.0"
            | "pumpkin:plugin/text@0.2.0"
            | "pumpkin:plugin/command@0.2.0"
            | "pumpkin:plugin/event@0.2.0"
            | "pumpkin:plugin/server@0.2.0"
            | "pumpkin:plugin/player@0.2.0"
    ) || (!skip_ipc && name == "pumpkin:plugin/ipc@0.2.0")
}

fn define_trap_func_v2(
    linker_inst: &mut wasmtime::component::LinkerInstance<'_, PluginState>,
    name: &str,
    func_ty: &wasmtime::component::types::ComponentFunc,
    fqn: String,
) {
    if func_ty.async_() {
        let _ = linker_inst.func_new_concurrent(name, move |_, _, _, _| {
            let fqn = fqn.clone();
            Box::pin(async move {
                wasmtime::bail!("unknown async import: `{fqn}` has not been defined")
            })
        });
    } else {
        let _ = linker_inst.func_new(name, move |_, _, _, _| {
            wasmtime::bail!("unknown import: `{fqn}` has not been defined")
        });
    }
}

fn define_trap_resource_v2(
    linker_inst: &mut wasmtime::component::LinkerInstance<'_, PluginState>,
    seen_resources: &mut Vec<ResourceType>,
    pre_registered: &[(&'static str, &'static str)],
    import_name: &str,
    name: &str,
    rty: ResourceType,
) {
    if pre_registered
        .iter()
        .any(|&(iface, res)| iface == import_name && res == name)
    {
        if !seen_resources.contains(&rty) {
            seen_resources.push(rty);
        }
        return;
    }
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

fn record_pre_registered_resources(
    engine: &wasmtime::Engine,
    import_name: &str,
    inst_ty: &wasmtime::component::types::ComponentInstance,
    pre_registered: &[(&'static str, &'static str)],
    seen_resources: &mut Vec<ResourceType>,
) {
    for (export_name, ext) in inst_ty.exports(engine) {
        if let ComponentItem::Resource(rty) = ext.ty
            && pre_registered
                .iter()
                .any(|&(iface, res)| iface == import_name && res == export_name)
            && !seen_resources.contains(&rty)
        {
            seen_resources.push(rty);
        }
    }
}

macro_rules! trap_resources_v2 {
    ($linker:expr, $pre:expr, $iface:expr, $( ($wit_name:expr, $ty:ty) ),* $(,)?) => {{
        let mut instance = $linker.instance($iface)?;
        $(
            instance.resource($wit_name, ResourceType::host::<$ty>(), |_, _| Ok(()))?;
            $pre.push(($iface, $wit_name));
        )*
    }};
}

/// Registers host resource types for unimplemented `pumpkin:plugin@0.2.0` interfaces
/// referenced by implemented interfaces or guest imports, so unknown methods trap cleanly
/// without resource type mismatches at instantiation time.
pub fn register_trapped_resource_types_v2(
    linker: &mut Linker<PluginState>,
) -> wasmtime::Result<Vec<(&'static str, &'static str)>> {
    use generated::pumpkin::plugin as wit;

    let mut pre: Vec<(&'static str, &'static str)> = Vec::new();

    trap_resources_v2!(
        linker,
        pre,
        "pumpkin:plugin/world@0.2.0",
        ("entity", wit::world::Entity),
        ("living-entity", wit::world::LivingEntity),
        ("mob", wit::world::Mob),
        ("chunk", wit::world::Chunk),
        ("world-border", wit::world::WorldBorder),
        ("world", wit::world::World),
        ("chunk-buffer", wit::world::ChunkBuffer),
    );
    trap_resources_v2!(
        linker,
        pre,
        "pumpkin:plugin/block-entity@0.2.0",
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
    trap_resources_v2!(
        linker,
        pre,
        "pumpkin:plugin/boss-bar@0.2.0",
        ("boss-bar", wit::boss_bar::BossBar),
    );
    trap_resources_v2!(
        linker,
        pre,
        "pumpkin:plugin/datapack@0.2.0",
        ("datapack-manager", wit::datapack::DatapackManager),
    );
    trap_resources_v2!(
        linker,
        pre,
        "pumpkin:plugin/display@0.2.0",
        ("display-entity", wit::display::DisplayEntity),
        ("block-display-entity", wit::display::BlockDisplayEntity),
        ("item-display-entity", wit::display::ItemDisplayEntity),
        ("text-display-entity", wit::display::TextDisplayEntity),
        ("interaction-entity", wit::display::InteractionEntity),
    );
    trap_resources_v2!(
        linker,
        pre,
        "pumpkin:plugin/enchantments@0.2.0",
        ("enchantment-manager", wit::enchantments::EnchantmentManager),
    );
    trap_resources_v2!(
        linker,
        pre,
        "pumpkin:plugin/gametest@0.2.0",
        ("sculk-spreader", wit::gametest::SculkSpreader),
        ("registration-builder", wit::gametest::RegistrationBuilder),
        ("game-test-sequence", wit::gametest::GameTestSequence),
        ("simulated-player", wit::gametest::SimulatedPlayer),
        ("test", wit::gametest::Test),
    );
    trap_resources_v2!(
        linker,
        pre,
        "pumpkin:plugin/gui@0.2.0",
        ("gui", wit::gui::Gui),
    );
    trap_resources_v2!(
        linker,
        pre,
        "pumpkin:plugin/inventory@0.2.0",
        ("inventory", wit::inventory::Inventory),
        ("player-inventory", wit::inventory::PlayerInventory),
    );
    trap_resources_v2!(
        linker,
        pre,
        "pumpkin:plugin/item-stack@0.2.0",
        ("item-stack", wit::item_stack::ItemStack),
    );
    trap_resources_v2!(
        linker,
        pre,
        "pumpkin:plugin/recipe@0.2.0",
        ("recipe-manager", wit::recipe::RecipeManager),
    );
    trap_resources_v2!(
        linker,
        pre,
        "pumpkin:plugin/scoreboard@0.2.0",
        ("scoreboard", wit::scoreboard::Scoreboard),
        ("bedrock-scoreboard", wit::scoreboard::BedrockScoreboard),
    );

    Ok(pre)
}

/// Defines any unimplemented `pumpkin:plugin@0.2.0` imports as sync/async traps while preserving
/// linked WASI P3 and implemented Pumpkin v0.2 interfaces and pre-registered resource types.
pub fn define_unknown_imports_as_traps_v2(
    linker: &mut Linker<PluginState>,
    engine: &wasmtime::Engine,
    component: &Component,
    pre_registered: &[(&'static str, &'static str)],
    skip_ipc: bool,
) -> wasmtime::Result<()> {
    let imports = component
        .component_type()
        .imports(engine)
        .map(|(name, ext)| (name.to_owned(), ext.ty))
        .collect::<Vec<_>>();
    let mut seen_resources: Vec<ResourceType> = Vec::new();

    // Pass 1: record all ResourceType identities already registered by WASI P3,
    // implemented Pumpkin interfaces, and pre-registered trapped interfaces so
    // aliases (such as root-level `use %world.{entity}`) never get bound with `()`.
    for (import_name, import_ty) in &imports {
        if is_provided_wasi_p3(import_name)
            || is_fully_implemented_pumpkin_v2(import_name, skip_ipc)
        {
            match import_ty {
                ComponentItem::ComponentInstance(inst_ty) => {
                    record_instance_resources(engine, inst_ty, &mut seen_resources);
                }
                ComponentItem::Resource(rty) if !seen_resources.contains(rty) => {
                    seen_resources.push(*rty);
                }
                _ => {}
            }
        } else {
            match import_ty {
                ComponentItem::ComponentInstance(inst_ty) => {
                    record_pre_registered_resources(
                        engine,
                        import_name,
                        inst_ty,
                        pre_registered,
                        &mut seen_resources,
                    );
                }
                ComponentItem::Resource(rty)
                    if pre_registered
                        .iter()
                        .any(|&(iface, res)| iface.is_empty() && res == import_name)
                        && !seen_resources.contains(rty) =>
                {
                    seen_resources.push(*rty);
                }
                _ => {}
            }
        }
    }

    // Pass 2: bind traps for remaining unknown functions and unaliased resources.
    for (import_name, import_ty) in imports {
        if is_provided_wasi_p3(&import_name)
            || is_fully_implemented_pumpkin_v2(&import_name, skip_ipc)
        {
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
                        ComponentItem::ComponentFunc(func_ty) => {
                            let fqn = format!("{import_name}#{export_name}");
                            define_trap_func_v2(&mut linker_inst, &export_name, &func_ty, fqn);
                        }
                        ComponentItem::Resource(rty) => {
                            define_trap_resource_v2(
                                &mut linker_inst,
                                &mut seen_resources,
                                pre_registered,
                                &import_name,
                                &export_name,
                                rty,
                            );
                        }
                        _ => {}
                    }
                }
            }
            ComponentItem::ComponentFunc(func_ty) => {
                let mut root = linker.root();
                let fqn = import_name.clone();
                define_trap_func_v2(&mut root, &import_name, &func_ty, fqn);
            }
            ComponentItem::Resource(rty) => {
                let mut root = linker.root();
                define_trap_resource_v2(
                    &mut root,
                    &mut seen_resources,
                    pre_registered,
                    "",
                    &import_name,
                    rty,
                );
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
