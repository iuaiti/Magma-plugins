use calcite_data::{
    Block as DataBlock, BlockState as DataBlockState, Direction, GameRuleKind, PushReaction,
    game_rules, identifier,
};
use calcite_physics::{
    BlockGetter, CollisionContext, VoxelShape, outline_shape, state_collision_shape,
};
use calcite_world::{ABSOLUTE_MAX_SIZE, MAX_SIZE};
use calcite_worldgen::feature::traits::{burn_odds, can_be_replaced, ignite_odds, is_flammable};
use wasmtime::component::{HasSelf, Linker, Resource};

use crate::plugin::bindings::generated::pumpkin::plugin::{
    attributes::{Attribute, AttributeModifier},
    biomes::Biome,
    block_entity::BlockEntityType,
    common::{BlockPos, EntityPose, NbtEntry, NbtTag, NbtTree},
    damage_types::DamageType,
    entity_types::EntityType,
    game_rules::{GameRule, GameRuleValue},
    item_stack::ItemStack,
    particles::Particle,
    scoreboard::Scoreboard,
    sounds::{Sound, SoundCategory},
    text::TextComponent,
    uuid::Uuid,
    world::{
        self, Block, BlockFlags, BlockState, BlockStateInfo, BoundingBox, BuiltinAiGoal, Chunk,
        ChunkBuffer, Entity, EquipmentSlot, ExplosionInteraction, Flammable, Host, HostChunk,
        HostChunkBuffer, HostEntity, HostLivingEntity, HostMob, HostWorld, HostWorldBorder,
        LivingEntity, Mob, MobData, NoteblockInstrument, PathNodeType, PistonBehavior,
        RayTraceBlockResult, RayTraceEntityResult, RaycastResult, World, WorldBorder,
        WorldSpawnLocation,
    },
};
use crate::plugin::bridge::{
    BorderSnapshot, GameRuleQueryValue, HostQuery, HostReply, LivePlayerState, ParticleRequest,
    SoundRequest, WorldSnapshot,
};
use crate::plugin::host_media::{particle_name, sound_category_id, sound_name};
use crate::plugin::host_server::wit_from_u128;
use crate::plugin::host_text::PluginText;
use crate::plugin::state::{
    PluginState, ScoreboardTarget, StoredNbtTag, StoredNbtTree, WorldHandle,
};
use crate::world::blocks;

const TICKS_PER_SECOND: i32 = 20;
const TICKS_PER_SECOND_U64: u64 = 20;
const MIN_BORDER_SIZE: f64 = 1.0;

pub(crate) fn register_world(linker: &mut Linker<PluginState>) -> wasmtime::Result<()> {
    world::add_to_linker::<_, HasSelf<_>>(linker, |state| state)
}

fn unsupported(method: &str) -> wasmtime::Error {
    wasmtime::format_err!("unsupported in Magma-plugins (Phase 3): {method}")
}

fn unexpected_reply(method: &str, reply: HostReply) -> wasmtime::Error {
    wasmtime::format_err!("unexpected host bridge reply for {method}: {reply:?}")
}

struct StaticBlockGetter;

impl BlockGetter for StaticBlockGetter {
    fn block_state(&self, _pos: [i32; 3]) -> DataBlockState {
        DataBlockState::AIR
    }
}

fn lookup_block_by_name(name: &str) -> Option<DataBlock> {
    DataBlock::from_name(name).or_else(|| {
        identifier::parse(name)
            .as_deref()
            .and_then(DataBlock::from_name)
    })
}

fn map_block_flags(flags: BlockFlags) -> u32 {
    let mut out = 0u32;
    if flags.contains(BlockFlags::NOTIFY_NEIGHBORS) {
        out |= blocks::UPDATE_NEIGHBORS;
    }
    if flags.contains(BlockFlags::NOTIFY_LISTENERS) {
        out |= blocks::UPDATE_CLIENTS;
    }
    if flags.contains(BlockFlags::SKIP_DROPS) {
        out |= blocks::UPDATE_SUPPRESS_DROPS;
    }
    if flags.contains(BlockFlags::MOVED) {
        out |= blocks::UPDATE_MOVE_BY_PISTON;
    }
    if flags.contains(BlockFlags::SKIP_REDSTONE_WIRE_STATE_REPLACEMENT) {
        out |= blocks::UPDATE_SKIP_SHAPE_UPDATE_ON_WIRE;
    }
    if flags.contains(BlockFlags::SKIP_BLOCK_ENTITY_REPLACED_CALLBACK) {
        out |= blocks::UPDATE_SKIP_BLOCK_ENTITY_SIDE_EFFECTS;
    }
    if flags.contains(BlockFlags::SKIP_BLOCK_ADDED_CALLBACK) {
        out |= blocks::UPDATE_SKIP_ON_PLACE;
    }
    out
}

fn map_push_reaction(reaction: PushReaction) -> PistonBehavior {
    match reaction {
        PushReaction::PushPull => PistonBehavior::Normal,
        PushReaction::Push => PistonBehavior::PushOnly,
        PushReaction::Popped => PistonBehavior::Destroy,
        PushReaction::Immoveable => PistonBehavior::Block,
        PushReaction::IgnoreEntity => PistonBehavior::Ignore,
    }
}

fn map_instrument(name: &str) -> NoteblockInstrument {
    match name {
        "harp" => NoteblockInstrument::Harp,
        "basedrum" => NoteblockInstrument::Basedrum,
        "snare" => NoteblockInstrument::Snare,
        "hat" => NoteblockInstrument::Hat,
        "bass" => NoteblockInstrument::Bass,
        "flute" => NoteblockInstrument::Flute,
        "bell" => NoteblockInstrument::Bell,
        "guitar" => NoteblockInstrument::Guitar,
        "chime" => NoteblockInstrument::Chime,
        "xylophone" => NoteblockInstrument::Xylophone,
        "iron_xylophone" => NoteblockInstrument::IronXylophone,
        "cow_bell" => NoteblockInstrument::CowBell,
        "didgeridoo" => NoteblockInstrument::Didgeridoo,
        "bit" => NoteblockInstrument::Bit,
        "banjo" => NoteblockInstrument::Banjo,
        "pling" => NoteblockInstrument::Pling,
        "trumpet" => NoteblockInstrument::Trumpet,
        "trumpet_exposed" => NoteblockInstrument::TrumpetExposed,
        "trumpet_oxidized" => NoteblockInstrument::TrumpetOxidized,
        "trumpet_weathered" => NoteblockInstrument::TrumpetWeathered,
        "zombie" => NoteblockInstrument::Zombie,
        "skeleton" => NoteblockInstrument::Skeleton,
        "creeper" => NoteblockInstrument::Creeper,
        "dragon" => NoteblockInstrument::Dragon,
        "wither_skeleton" => NoteblockInstrument::WitherSkeleton,
        "piglin" => NoteblockInstrument::Piglin,
        "custom_head" => NoteblockInstrument::CustomHead,
        _ => NoteblockInstrument::Harp,
    }
}

fn shape_boxes(shape: VoxelShape) -> Vec<BoundingBox> {
    shape
        .boxes()
        .map(|aabb| BoundingBox {
            min: (aabb.min[0], aabb.min[1], aabb.min[2]),
            max: (aabb.max[0], aabb.max[1], aabb.max[2]),
        })
        .collect()
}

fn block_state_properties(state: DataBlockState) -> Vec<(String, String)> {
    state
        .block()
        .properties()
        .filter_map(|prop| {
            let value_idx = state.value(prop)?;
            let value = prop.values().get(value_idx)?;
            Some((prop.name().to_owned(), (*value).to_owned()))
        })
        .collect()
}

fn wit_block(block: DataBlock) -> Block {
    let default_state = block.default_state();
    let first_id = block.first_state().id();
    let state_ids = (0..block.state_count())
        .map(|offset| first_id + offset)
        .collect();
    let spread = u8::try_from(ignite_odds(block).max(0)).unwrap_or(u8::MAX);
    let burn = u8::try_from(burn_odds(block).max(0)).unwrap_or(u8::MAX);
    let is_flammable_block = spread > 0 || burn > 0;
    Block {
        id: block.id(),
        name: block.name().to_owned(),
        hardness: block.destroy_time(),
        blast_resistance: block.explosion_resistance(),
        map_color: default_state.map_color(),
        slipperiness: default_state.friction(),
        velocity_multiplier: default_state.speed_factor(),
        jump_velocity_multiplier: default_state.jump_factor(),
        item_id: u16::try_from(block.item()).unwrap_or(0),
        default_state_id: default_state.id(),
        state_ids,
        is_solid: default_state.is_solid(),
        is_air: default_state.is_air(),
        is_flammable: is_flammable_block,
        flammable: is_flammable_block.then_some(Flammable {
            spread_chance: spread,
            burn_chance: burn,
        }),
    }
}

fn wit_block_state(state: DataBlockState) -> BlockState {
    let block = state.block();
    let light = state.light();
    let outline = outline_shape(
        state,
        &StaticBlockGetter,
        [0, 0, 0],
        &CollisionContext::empty(),
    );
    BlockState {
        id: state.id(),
        block_id: block.id(),
        block_name: block.name().to_owned(),
        luminance: light.emission(),
        opacity: light.dampening(),
        hardness: block.destroy_time(),
        is_air: state.is_air(),
        is_liquid: state.is_liquid(),
        is_solid: state.is_solid(),
        is_full_cube: state.is_collision_shape_full_block(),
        piston_behavior: map_push_reaction(block.push_reaction()),
        has_random_ticks: state.is_randomly_ticking(),
        burnable: is_flammable(state),
        tool_required: block.requires_correct_tool(),
        sided_transparency: light.uses_shape(),
        replaceable: can_be_replaced(state),
        is_solid_block: state.is_redstone_conductor(),
        block_entity_type: state.block_entity_type().unwrap_or(u16::MAX),
        instrument: map_instrument(block.instrument().name),
        collision_shapes: shape_boxes(state_collision_shape(state)),
        outline_shapes: shape_boxes(outline),
        down_side_solid: state.is_face_sturdy(Direction::Down),
        up_side_solid: state.is_face_sturdy(Direction::Up),
        north_side_solid: state.is_face_sturdy(Direction::North),
        south_side_solid: state.is_face_sturdy(Direction::South),
        west_side_solid: state.is_face_sturdy(Direction::West),
        east_side_solid: state.is_face_sturdy(Direction::East),
        down_center_solid: state.is_face_sturdy_center(Direction::Down),
        up_center_solid: state.is_face_sturdy_center(Direction::Up),
        map_color: state.map_color(),
        properties: block_state_properties(state),
    }
}

fn biome_from_name(name: &str) -> Biome {
    let key = name.strip_prefix("minecraft:").unwrap_or(name);
    match key {
        "badlands" => Biome::Badlands,
        "bamboo_jungle" => Biome::BambooJungle,
        "basalt_deltas" => Biome::BasaltDeltas,
        "beach" => Biome::Beach,
        "birch_forest" => Biome::BirchForest,
        "cherry_grove" => Biome::CherryGrove,
        "cold_ocean" => Biome::ColdOcean,
        "crimson_forest" => Biome::CrimsonForest,
        "dappled_forest" => Biome::DappledForest,
        "dark_forest" => Biome::DarkForest,
        "deep_cold_ocean" => Biome::DeepColdOcean,
        "deep_dark" => Biome::DeepDark,
        "deep_frozen_ocean" => Biome::DeepFrozenOcean,
        "deep_lukewarm_ocean" => Biome::DeepLukewarmOcean,
        "deep_ocean" => Biome::DeepOcean,
        "desert" => Biome::Desert,
        "dripstone_caves" => Biome::DripstoneCaves,
        "end_barrens" => Biome::EndBarrens,
        "end_highlands" => Biome::EndHighlands,
        "end_midlands" => Biome::EndMidlands,
        "eroded_badlands" => Biome::ErodedBadlands,
        "flower_forest" => Biome::FlowerForest,
        "forest" => Biome::Forest,
        "frozen_ocean" => Biome::FrozenOcean,
        "frozen_peaks" => Biome::FrozenPeaks,
        "frozen_river" => Biome::FrozenRiver,
        "grove" => Biome::Grove,
        "ice_spikes" => Biome::IceSpikes,
        "jagged_peaks" => Biome::JaggedPeaks,
        "jungle" => Biome::Jungle,
        "lukewarm_ocean" => Biome::LukewarmOcean,
        "lush_caves" => Biome::LushCaves,
        "mangrove_swamp" => Biome::MangroveSwamp,
        "meadow" => Biome::Meadow,
        "mushroom_fields" => Biome::MushroomFields,
        "nether_wastes" => Biome::NetherWastes,
        "ocean" => Biome::Ocean,
        "old_growth_birch_forest" => Biome::OldGrowthBirchForest,
        "old_growth_pine_taiga" => Biome::OldGrowthPineTaiga,
        "old_growth_spruce_taiga" => Biome::OldGrowthSpruceTaiga,
        "pale_garden" => Biome::PaleGarden,
        "plains" => Biome::Plains,
        "river" => Biome::River,
        "savanna" => Biome::Savanna,
        "savanna_plateau" => Biome::SavannaPlateau,
        "small_end_islands" => Biome::SmallEndIslands,
        "snowy_beach" => Biome::SnowyBeach,
        "snowy_plains" => Biome::SnowyPlains,
        "snowy_slopes" => Biome::SnowySlopes,
        "snowy_taiga" => Biome::SnowyTaiga,
        "soul_sand_valley" => Biome::SoulSandValley,
        "sparse_jungle" => Biome::SparseJungle,
        "stony_peaks" => Biome::StonyPeaks,
        "stony_shore" => Biome::StonyShore,
        "sulfur_caves" => Biome::SulfurCaves,
        "sunflower_plains" => Biome::SunflowerPlains,
        "swamp" => Biome::Swamp,
        "taiga" => Biome::Taiga,
        "the_end" => Biome::TheEnd,
        "the_void" => Biome::TheVoid,
        "warm_ocean" => Biome::WarmOcean,
        "warped_forest" => Biome::WarpedForest,
        "windswept_forest" => Biome::WindsweptForest,
        "windswept_gravelly_hills" => Biome::WindsweptGravellyHills,
        "windswept_hills" => Biome::WindsweptHills,
        "windswept_savanna" => Biome::WindsweptSavanna,
        "wooded_badlands" => Biome::WoodedBadlands,
        _ => Biome::Plains,
    }
}

fn game_rule_name(rule: GameRule) -> &'static str {
    match rule {
        GameRule::AdvanceTime => "advance_time",
        GameRule::AdvanceWeather => "advance_weather",
        GameRule::AllowEnteringNetherUsingPortals => "allow_entering_nether_using_portals",
        GameRule::BlockDrops => "block_drops",
        GameRule::BlockExplosionDropDecay => "block_explosion_drop_decay",
        GameRule::CommandBlockOutput => "command_block_output",
        GameRule::CommandBlocksWork => "command_blocks_work",
        GameRule::DrowningDamage => "drowning_damage",
        GameRule::ElytraMovementCheck => "elytra_movement_check",
        GameRule::EnderPearlsVanishOnDeath => "ender_pearls_vanish_on_death",
        GameRule::EntityDrops => "entity_drops",
        GameRule::FallDamage => "fall_damage",
        GameRule::FireDamage => "fire_damage",
        GameRule::FireSpreadRadiusAroundPlayer => "fire_spread_radius_around_player",
        GameRule::ForgiveDeadPlayers => "forgive_dead_players",
        GameRule::FreezeDamage => "freeze_damage",
        GameRule::GlobalSoundEvents => "global_sound_events",
        GameRule::ImmediateRespawn => "immediate_respawn",
        GameRule::KeepInventory => "keep_inventory",
        GameRule::LavaSourceConversion => "lava_source_conversion",
        GameRule::LimitedCrafting => "limited_crafting",
        GameRule::LocatorBar => "locator_bar",
        GameRule::LogAdminCommands => "log_admin_commands",
        GameRule::MaxBlockModifications => "max_block_modifications",
        GameRule::MaxCommandForks => "max_command_forks",
        GameRule::MaxCommandSequenceLength => "max_command_sequence_length",
        GameRule::MaxEntityCramming => "max_entity_cramming",
        GameRule::MaxMinecartSpeed => "max_minecart_speed",
        GameRule::MaxSnowAccumulationHeight => "max_snow_accumulation_height",
        GameRule::MobDrops => "mob_drops",
        GameRule::MobExplosionDropDecay => "mob_explosion_drop_decay",
        GameRule::MobGriefing => "mob_griefing",
        GameRule::NaturalHealthRegeneration => "natural_health_regeneration",
        GameRule::PlayerMovementCheck => "player_movement_check",
        GameRule::PlayersNetherPortalCreativeDelay => "players_nether_portal_creative_delay",
        GameRule::PlayersNetherPortalDefaultDelay => "players_nether_portal_default_delay",
        GameRule::PlayersSleepingPercentage => "players_sleeping_percentage",
        GameRule::ProjectilesCanBreakBlocks => "projectiles_can_break_blocks",
        GameRule::Pvp => "pvp",
        GameRule::Raids => "raids",
        GameRule::RandomTickSpeed => "random_tick_speed",
        GameRule::ReducedDebugInfo => "reduced_debug_info",
        GameRule::RespawnRadius => "respawn_radius",
        GameRule::SendCommandFeedback => "send_command_feedback",
        GameRule::ShowAdvancementMessages => "show_advancement_messages",
        GameRule::ShowDeathMessages => "show_death_messages",
        GameRule::SpawnMobs => "spawn_mobs",
        GameRule::SpawnMonsters => "spawn_monsters",
        GameRule::SpawnPatrols => "spawn_patrols",
        GameRule::SpawnPhantoms => "spawn_phantoms",
        GameRule::SpawnWanderingTraders => "spawn_wandering_traders",
        GameRule::SpawnWardens => "spawn_wardens",
        GameRule::SpawnerBlocksWork => "spawner_blocks_work",
        GameRule::SpectatorsGenerateChunks => "spectators_generate_chunks",
        GameRule::SpreadVines => "spread_vines",
        GameRule::TntExplodes => "tnt_explodes",
        GameRule::TntExplosionDropDecay => "tnt_explosion_drop_decay",
        GameRule::UniversalAnger => "universal_anger",
        GameRule::WaterSourceConversion => "water_source_conversion",
    }
}

fn validate_and_convert_game_rule(
    name: &str,
    value: GameRuleValue,
) -> wasmtime::Result<GameRuleQueryValue> {
    let query_value = match value {
        GameRuleValue::Bool(flag) => GameRuleQueryValue::Bool(flag),
        GameRuleValue::Int(number) => GameRuleQueryValue::Int(number),
    };
    if let Some(def) = game_rules().iter().find(|def| def.name == name) {
        match (def.kind, query_value) {
            (GameRuleKind::Bool { .. }, GameRuleQueryValue::Bool(_)) => {}
            (GameRuleKind::Int { min, max, .. }, GameRuleQueryValue::Int(number)) => {
                if !(min..=max).contains(&number) {
                    return Err(wasmtime::format_err!(
                        "invalid game rule '{name}': value {number} outside [{min}..={max}]"
                    ));
                }
            }
            _ => {
                return Err(wasmtime::format_err!(
                    "type mismatch for game rule '{name}'"
                ));
            }
        }
    }
    Ok(query_value)
}

pub(crate) fn stored_nbt_from_wit(tree: NbtTree) -> wasmtime::Result<StoredNbtTree> {
    if usize::try_from(tree.root)
        .ok()
        .is_none_or(|idx| idx >= tree.tags.len())
    {
        return Err(wasmtime::format_err!(
            "invalid nbt-tree root index {} (len {})",
            tree.root,
            tree.tags.len()
        ));
    }
    let tags = tree
        .tags
        .into_iter()
        .map(|tag| match tag {
            NbtTag::Byte(v) => StoredNbtTag::Byte(v),
            NbtTag::Short(v) => StoredNbtTag::Short(v),
            NbtTag::Int(v) => StoredNbtTag::Int(v),
            NbtTag::Long(v) => StoredNbtTag::Long(v),
            NbtTag::Float(v) => StoredNbtTag::Float(v),
            NbtTag::Double(v) => StoredNbtTag::Double(v),
            NbtTag::ByteArray(v) => StoredNbtTag::ByteArray(v),
            NbtTag::StringTag(v) => StoredNbtTag::String(v),
            NbtTag::ListTag(v) => StoredNbtTag::List(v),
            NbtTag::Compound(entries) => StoredNbtTag::Compound(
                entries
                    .into_iter()
                    .map(|entry| (entry.key, entry.value))
                    .collect(),
            ),
            NbtTag::IntArray(v) => StoredNbtTag::IntArray(v),
            NbtTag::LongArray(v) => StoredNbtTag::LongArray(v),
        })
        .collect();
    Ok(StoredNbtTree {
        root: tree.root,
        tags,
    })
}

pub(crate) fn wit_nbt_from_stored(tree: StoredNbtTree) -> NbtTree {
    let tags = tree
        .tags
        .into_iter()
        .map(|tag| match tag {
            StoredNbtTag::Byte(v) => NbtTag::Byte(v),
            StoredNbtTag::Short(v) => NbtTag::Short(v),
            StoredNbtTag::Int(v) => NbtTag::Int(v),
            StoredNbtTag::Long(v) => NbtTag::Long(v),
            StoredNbtTag::Float(v) => NbtTag::Float(v),
            StoredNbtTag::Double(v) => NbtTag::Double(v),
            StoredNbtTag::ByteArray(v) => NbtTag::ByteArray(v),
            StoredNbtTag::String(v) => NbtTag::StringTag(v),
            StoredNbtTag::List(v) => NbtTag::ListTag(v),
            StoredNbtTag::Compound(entries) => NbtTag::Compound(
                entries
                    .into_iter()
                    .map(|(key, value)| NbtEntry { key, value })
                    .collect(),
            ),
            StoredNbtTag::IntArray(v) => NbtTag::IntArray(v),
            StoredNbtTag::LongArray(v) => NbtTag::LongArray(v),
        })
        .collect();
    NbtTree {
        root: tree.root,
        tags,
    }
}

impl PluginState {
    fn border_level(&self, border: &Resource<WorldBorder>) -> wasmtime::Result<usize> {
        self.world_borders
            .get(border.rep())
            .copied()
            .ok_or_else(|| wasmtime::format_err!("stale world-border handle"))
    }

    fn require_unit(&self, method: &str, query: HostQuery) -> wasmtime::Result<()> {
        match self.require_live(method, query)? {
            HostReply::Unit | HostReply::Bool(_) | HostReply::Result(Ok(())) => Ok(()),
            HostReply::Result(Err(err)) => Err(wasmtime::format_err!("{method}: {err}")),
            other => Err(unexpected_reply(method, other)),
        }
    }

    fn require_bool(&self, method: &str, query: HostQuery) -> wasmtime::Result<bool> {
        match self.require_live(method, query)? {
            HostReply::Bool(value) => Ok(value),
            other => Err(unexpected_reply(method, other)),
        }
    }

    fn require_u8(&self, method: &str, query: HostQuery) -> wasmtime::Result<u8> {
        match self.require_live(method, query)? {
            HostReply::U8(value) => Ok(value),
            other => Err(unexpected_reply(method, other)),
        }
    }

    fn require_i32(&self, method: &str, query: HostQuery) -> wasmtime::Result<i32> {
        match self.require_live(method, query)? {
            HostReply::I32(value) => Ok(value),
            other => Err(unexpected_reply(method, other)),
        }
    }

    fn require_u64(&self, method: &str, query: HostQuery) -> wasmtime::Result<u64> {
        match self.require_live(method, query)? {
            HostReply::U64(value) => Ok(value),
            other => Err(unexpected_reply(method, other)),
        }
    }

    fn require_string(&self, method: &str, query: HostQuery) -> wasmtime::Result<String> {
        match self.require_live(method, query)? {
            HostReply::String(value) => Ok(value),
            other => Err(unexpected_reply(method, other)),
        }
    }

    fn require_world_info(&self, method: &str, level: usize) -> wasmtime::Result<WorldSnapshot> {
        match self.require_live(method, HostQuery::WorldInfo(level))? {
            HostReply::World(Some(snapshot)) => Ok(snapshot),
            HostReply::World(None) => Err(wasmtime::format_err!(
                "{method}: unknown world level index {level}"
            )),
            other => Err(unexpected_reply(method, other)),
        }
    }

    fn require_border(&self, method: &str, level: usize) -> wasmtime::Result<BorderSnapshot> {
        match self.require_live(method, HostQuery::WorldBorderGet(level))? {
            HostReply::Border(snapshot) => Ok(*snapshot),
            other => Err(unexpected_reply(method, other)),
        }
    }
}

impl Host for PluginState {
    fn resolve_block_state(
        &mut self,
        name: String,
        properties: Vec<(String, String)>,
    ) -> wasmtime::Result<Option<u16>> {
        let Some(block) = lookup_block_by_name(&name) else {
            return Ok(None);
        };
        let mut state = block.default_state();
        for (key, value) in properties {
            let Some(next) = state.with_named(&key, &value) else {
                return Ok(None);
            };
            state = next;
        }
        Ok(Some(state.id()))
    }

    fn block_state_to_info(&mut self, state_id: u16) -> wasmtime::Result<Option<BlockStateInfo>> {
        Ok(
            DataBlockState::from_id(state_id).map(|state| BlockStateInfo {
                name: state.block().name().to_owned(),
                properties: block_state_properties(state),
            }),
        )
    }

    fn get_block_by_id(&mut self, id: u16) -> wasmtime::Result<Option<Block>> {
        Ok(DataBlock::from_id(id).map(wit_block))
    }

    fn get_block_by_name(&mut self, name: String) -> wasmtime::Result<Option<Block>> {
        Ok(lookup_block_by_name(&name).map(wit_block))
    }

    fn get_all_blocks(&mut self) -> wasmtime::Result<Vec<Block>> {
        Ok((0..DataBlock::count())
            .filter_map(|id| u16::try_from(id).ok().and_then(DataBlock::from_id))
            .map(wit_block)
            .collect())
    }

    fn get_all_block_names(&mut self) -> wasmtime::Result<Vec<String>> {
        Ok((0..DataBlock::count())
            .filter_map(|id| u16::try_from(id).ok().and_then(DataBlock::from_id))
            .map(|block| block.name().to_owned())
            .collect())
    }

    fn get_block_count(&mut self) -> wasmtime::Result<u32> {
        Ok(u32::try_from(DataBlock::count()).unwrap_or(u32::MAX))
    }

    fn get_block_state_count(&mut self) -> wasmtime::Result<u32> {
        Ok(u32::try_from(DataBlockState::count()).unwrap_or(u32::MAX))
    }

    fn get_states_for_block(&mut self, block: Block) -> wasmtime::Result<Vec<BlockState>> {
        let Some(resolved) =
            DataBlock::from_id(block.id).or_else(|| lookup_block_by_name(&block.name))
        else {
            return Ok(Vec::new());
        };
        self.get_states_for_block_id(resolved.id())
    }

    fn get_states_for_block_id(&mut self, block_id: u16) -> wasmtime::Result<Vec<BlockState>> {
        let Some(block) = DataBlock::from_id(block_id) else {
            return Ok(Vec::new());
        };
        let first_id = block.first_state().id();
        Ok((0..block.state_count())
            .filter_map(|offset| DataBlockState::from_id(first_id + offset))
            .map(wit_block_state)
            .collect())
    }

    fn get_state_ids_for_block_id(&mut self, block_id: u16) -> wasmtime::Result<Vec<u16>> {
        let Some(block) = DataBlock::from_id(block_id) else {
            return Ok(Vec::new());
        };
        let first_id = block.first_state().id();
        Ok((0..block.state_count())
            .map(|offset| first_id + offset)
            .collect())
    }

    fn get_block_properties(&mut self, state_id: u16) -> wasmtime::Result<Vec<(String, String)>> {
        Ok(DataBlockState::from_id(state_id)
            .map(block_state_properties)
            .unwrap_or_default())
    }

    fn get_block_from_state_id(&mut self, state_id: u16) -> wasmtime::Result<Option<Block>> {
        Ok(DataBlockState::from_id(state_id).map(|state| wit_block(state.block())))
    }

    fn get_block_from_state(&mut self, state: BlockState) -> wasmtime::Result<Block> {
        let block = DataBlockState::from_id(state.id)
            .map(DataBlockState::block)
            .or_else(|| DataBlock::from_id(state.block_id))
            .or_else(|| lookup_block_by_name(&state.block_name))
            .ok_or_else(|| wasmtime::format_err!("unknown block state id {}", state.id))?;
        Ok(wit_block(block))
    }

    fn get_default_state_from_block(&mut self, block: Block) -> wasmtime::Result<BlockState> {
        let resolved = DataBlock::from_id(block.id)
            .or_else(|| lookup_block_by_name(&block.name))
            .ok_or_else(|| wasmtime::format_err!("unknown block id {}", block.id))?;
        Ok(wit_block_state(resolved.default_state()))
    }

    fn get_default_state_from_block_id(
        &mut self,
        block_id: u16,
    ) -> wasmtime::Result<Option<BlockState>> {
        Ok(DataBlock::from_id(block_id).map(|block| wit_block_state(block.default_state())))
    }

    fn get_block_state_by_id(&mut self, state_id: u16) -> wasmtime::Result<Option<BlockState>> {
        Ok(DataBlockState::from_id(state_id).map(wit_block_state))
    }
}

impl HostWorld for PluginState {
    fn get_id(&mut self, self_: Resource<World>) -> wasmtime::Result<String> {
        let handle = self.world_ref(&self_)?.clone();
        match self.query_live(HostQuery::WorldInfo(handle.level_index)) {
            Some(HostReply::World(Some(info))) => Ok(info.name),
            Some(HostReply::World(None)) => Err(wasmtime::format_err!(
                "world.get-id: unknown world level index {}",
                handle.level_index
            )),
            _ => Ok(handle.name),
        }
    }

    fn get_border(&mut self, self_: Resource<World>) -> wasmtime::Result<Resource<WorldBorder>> {
        self.get_world_border(self_)
    }

    fn get_world_border(
        &mut self,
        self_: Resource<World>,
    ) -> wasmtime::Result<Resource<WorldBorder>> {
        let level_index = self.world_ref(&self_)?.level_index;
        Ok(self.push_world_border(level_index))
    }

    fn get_chunk(
        &mut self,
        _self_: Resource<World>,
        _x: i32,
        _z: i32,
    ) -> wasmtime::Result<Option<Resource<Chunk>>> {
        Err(unsupported("world.get-chunk"))
    }

    fn get_block_state_id(
        &mut self,
        self_: Resource<World>,
        pos: BlockPos,
    ) -> wasmtime::Result<u16> {
        let level = self.world_ref(&self_)?.level_index;
        match self.require_live(
            "world.get-block-state-id",
            HostQuery::WorldGetBlockStateId {
                level,
                pos: [pos.x, pos.y, pos.z],
            },
        )? {
            HostReply::U16(id) => Ok(id),
            other => Err(unexpected_reply("world.get-block-state-id", other)),
        }
    }

    fn get_block_state(
        &mut self,
        self_: Resource<World>,
        pos: BlockPos,
    ) -> wasmtime::Result<BlockState> {
        let state_id = HostWorld::get_block_state_id(self, self_, pos)?;
        let state = DataBlockState::from_id(state_id)
            .ok_or_else(|| wasmtime::format_err!("unknown block state id {state_id}"))?;
        Ok(wit_block_state(state))
    }

    fn set_block_state(
        &mut self,
        self_: Resource<World>,
        pos: BlockPos,
        state: u16,
        update_flags: BlockFlags,
    ) -> wasmtime::Result<()> {
        if DataBlockState::from_id(state).is_none() {
            return Err(wasmtime::format_err!("unknown block state id {state}"));
        }
        let level = self.world_ref(&self_)?.level_index;
        let flags = map_block_flags(update_flags);
        self.require_unit(
            "world.set-block-state",
            HostQuery::WorldSetBlockState {
                level,
                pos: [pos.x, pos.y, pos.z],
                state_id: state,
                flags,
            },
        )
    }

    fn get_block(&mut self, self_: Resource<World>, pos: BlockPos) -> wasmtime::Result<Block> {
        let state_id = HostWorld::get_block_state_id(self, self_, pos)?;
        let state = DataBlockState::from_id(state_id)
            .ok_or_else(|| wasmtime::format_err!("unknown block state id {state_id}"))?;
        Ok(wit_block(state.block()))
    }

    fn get_block_id(&mut self, self_: Resource<World>, pos: BlockPos) -> wasmtime::Result<u16> {
        let state_id = HostWorld::get_block_state_id(self, self_, pos)?;
        let state = DataBlockState::from_id(state_id)
            .ok_or_else(|| wasmtime::format_err!("unknown block state id {state_id}"))?;
        Ok(state.block().id())
    }

    fn set_block(
        &mut self,
        self_: Resource<World>,
        pos: BlockPos,
        block: Block,
        update_flags: BlockFlags,
    ) -> wasmtime::Result<()> {
        let resolved = DataBlock::from_id(block.id)
            .filter(|found| found.name() == block.name)
            .or_else(|| lookup_block_by_name(&block.name))
            .or_else(|| DataBlock::from_id(block.id))
            .ok_or_else(|| {
                wasmtime::format_err!("unknown block '{}' (id {})", block.name, block.id)
            })?;
        HostWorld::set_block_state(
            self,
            self_,
            pos,
            resolved.default_state().id(),
            update_flags,
        )
    }

    fn set_block_by_id(
        &mut self,
        self_: Resource<World>,
        pos: BlockPos,
        block_id: u16,
        update_flags: BlockFlags,
    ) -> wasmtime::Result<()> {
        let block = DataBlock::from_id(block_id)
            .ok_or_else(|| wasmtime::format_err!("unknown block id {block_id}"))?;
        HostWorld::set_block_state(self, self_, pos, block.default_state().id(), update_flags)
    }

    fn set_block_by_name(
        &mut self,
        self_: Resource<World>,
        pos: BlockPos,
        name: String,
        update_flags: BlockFlags,
    ) -> wasmtime::Result<bool> {
        let _ = self.world_ref(&self_)?;
        let Some(block) = lookup_block_by_name(&name) else {
            return Ok(false);
        };
        HostWorld::set_block_state(self, self_, pos, block.default_state().id(), update_flags)?;
        Ok(true)
    }

    fn get_time_of_day(&mut self, self_: Resource<World>) -> wasmtime::Result<u64> {
        let level = self.world_ref(&self_)?.level_index;
        self.require_u64("world.get-time-of-day", HostQuery::WorldGetTimeOfDay(level))
    }

    fn set_time_of_day(&mut self, self_: Resource<World>, time: u64) -> wasmtime::Result<()> {
        let level = self.world_ref(&self_)?.level_index;
        self.require_unit(
            "world.set-time-of-day",
            HostQuery::WorldSetTimeOfDay { level, time },
        )
    }

    fn get_world_age(&mut self, self_: Resource<World>) -> wasmtime::Result<u64> {
        let _ = self.world_ref(&self_)?;
        self.require_u64("world.get-world-age", HostQuery::WorldGetAge)
    }

    fn get_dimension(&mut self, self_: Resource<World>) -> wasmtime::Result<String> {
        let level = self.world_ref(&self_)?.level_index;
        Ok(self
            .require_world_info("world.get-dimension", level)?
            .dimension)
    }

    fn get_spawn_location(
        &mut self,
        self_: Resource<World>,
    ) -> wasmtime::Result<WorldSpawnLocation> {
        let level = self.world_ref(&self_)?.level_index;
        match self.require_live(
            "world.get-spawn-location",
            HostQuery::WorldGetSpawnLocation(level),
        )? {
            HostReply::SpawnLocation(loc) => Ok(WorldSpawnLocation {
                pos: BlockPos {
                    x: loc.x,
                    y: loc.y,
                    z: loc.z,
                },
                yaw: loc.yaw,
                pitch: loc.pitch,
            }),
            other => Err(unexpected_reply("world.get-spawn-location", other)),
        }
    }

    fn get_top_block_y(&mut self, self_: Resource<World>, x: i32, z: i32) -> wasmtime::Result<i32> {
        let level = self.world_ref(&self_)?.level_index;
        self.require_i32(
            "world.get-top-block-y",
            HostQuery::WorldGetHeight {
                level,
                x,
                z,
                motion_blocking: false,
            },
        )
    }

    fn get_motion_blocking_height(
        &mut self,
        self_: Resource<World>,
        x: i32,
        z: i32,
    ) -> wasmtime::Result<i32> {
        let level = self.world_ref(&self_)?.level_index;
        self.require_i32(
            "world.get-motion-blocking-height",
            HostQuery::WorldGetHeight {
                level,
                x,
                z,
                motion_blocking: true,
            },
        )
    }

    fn is_raining(&mut self, self_: Resource<World>) -> wasmtime::Result<bool> {
        let level = self.world_ref(&self_)?.level_index;
        self.require_bool("world.is-raining", HostQuery::WorldIsRaining(level))
    }

    fn set_raining(&mut self, self_: Resource<World>, raining: bool) -> wasmtime::Result<()> {
        let level = self.world_ref(&self_)?.level_index;
        self.require_unit(
            "world.set-raining",
            HostQuery::WorldSetRaining { level, raining },
        )
    }

    fn is_thundering(&mut self, self_: Resource<World>) -> wasmtime::Result<bool> {
        let level = self.world_ref(&self_)?.level_index;
        self.require_bool("world.is-thundering", HostQuery::WorldIsThundering(level))
    }

    fn set_thundering(&mut self, self_: Resource<World>, thundering: bool) -> wasmtime::Result<()> {
        let level = self.world_ref(&self_)?.level_index;
        self.require_unit(
            "world.set-thundering",
            HostQuery::WorldSetThundering { level, thundering },
        )
    }

    fn broadcast_system_message(
        &mut self,
        self_: Resource<World>,
        message: Resource<TextComponent>,
        overlay: bool,
    ) -> wasmtime::Result<()> {
        let level = self.world_ref(&self_)?.level_index;
        let tag = self.take_text(message)?.to_nbt();
        self.require_unit(
            "world.broadcast-system-message",
            HostQuery::WorldBroadcastSystemMessage {
                level,
                message: tag,
                overlay,
            },
        )
    }

    fn get_scoreboard(&mut self, self_: Resource<World>) -> wasmtime::Result<Resource<Scoreboard>> {
        let level = self.world_ref(&self_)?.level_index;
        Ok(self.push_scoreboard(ScoreboardTarget::World(level)))
    }

    fn play_sound(
        &mut self,
        self_: Resource<World>,
        sound: Sound,
        category: SoundCategory,
        pos: (f64, f64, f64),
        volume: f32,
        pitch: f32,
    ) -> wasmtime::Result<()> {
        let level = self.world_ref(&self_)?.level_index;
        self.require_unit(
            "world.play-sound",
            HostQuery::WorldPlaySound {
                level,
                request: Box::new(SoundRequest {
                    sound_name: sound_name(sound),
                    is_custom: false,
                    category: sound_category_id(category),
                    pos: Some([pos.0, pos.1, pos.2]),
                    volume,
                    pitch,
                }),
            },
        )
    }

    fn play_custom_sound(
        &mut self,
        self_: Resource<World>,
        sound_name: String,
        category: SoundCategory,
        pos: (f64, f64, f64),
        volume: f32,
        pitch: f32,
    ) -> wasmtime::Result<()> {
        let level = self.world_ref(&self_)?.level_index;
        self.require_unit(
            "world.play-custom-sound",
            HostQuery::WorldPlaySound {
                level,
                request: Box::new(SoundRequest {
                    sound_name,
                    is_custom: true,
                    category: sound_category_id(category),
                    pos: Some([pos.0, pos.1, pos.2]),
                    volume,
                    pitch,
                }),
            },
        )
    }

    fn spawn_particle(
        &mut self,
        self_: Resource<World>,
        particle: Particle,
        pos: (f64, f64, f64),
        offset: (f64, f64, f64),
        max_speed: f32,
        count: i32,
    ) -> wasmtime::Result<()> {
        let level = self.world_ref(&self_)?.level_index;
        self.require_unit(
            "world.spawn-particle",
            HostQuery::WorldSpawnParticle {
                level,
                request: Box::new(ParticleRequest {
                    particle_name: particle_name(particle),
                    pos: [pos.0, pos.1, pos.2],
                    offset: [offset.0 as f32, offset.1 as f32, offset.2 as f32],
                    max_speed,
                    count: count.max(0),
                }),
            },
        )
    }

    fn create_explosion(
        &mut self,
        self_: Resource<World>,
        pos: (f64, f64, f64),
        power: f32,
        create_fire: bool,
        interaction: ExplosionInteraction,
    ) -> wasmtime::Result<()> {
        let level = self.world_ref(&self_)?.level_index;
        let interaction = match interaction {
            ExplosionInteraction::None => 0,
            ExplosionInteraction::Block => 1,
            ExplosionInteraction::Mob => 2,
            ExplosionInteraction::Tnt => 3,
            ExplosionInteraction::Trigger => 4,
        };
        self.require_unit(
            "world.create-explosion",
            HostQuery::WorldCreateExplosion {
                level,
                pos: [pos.0, pos.1, pos.2],
                power: power.max(0.0),
                create_fire,
                interaction,
            },
        )
    }

    fn get_sea_level(&mut self, self_: Resource<World>) -> wasmtime::Result<i32> {
        let level = self.world_ref(&self_)?.level_index;
        Ok(self
            .require_world_info("world.get-sea-level", level)?
            .sea_level)
    }

    fn get_min_y(&mut self, self_: Resource<World>) -> wasmtime::Result<i32> {
        let level = self.world_ref(&self_)?.level_index;
        Ok(self.require_world_info("world.get-min-y", level)?.min_y)
    }

    fn get_sky_light(&mut self, self_: Resource<World>, pos: BlockPos) -> wasmtime::Result<u8> {
        let level = self.world_ref(&self_)?.level_index;
        self.require_u8(
            "world.get-sky-light",
            HostQuery::WorldGetLight {
                level,
                pos: [pos.x, pos.y, pos.z],
                sky: true,
            },
        )
    }

    fn set_sky_light(
        &mut self,
        _self_: Resource<World>,
        _pos: BlockPos,
        _level: u8,
    ) -> wasmtime::Result<()> {
        Err(unsupported("world.set-sky-light"))
    }

    fn get_block_light(&mut self, self_: Resource<World>, pos: BlockPos) -> wasmtime::Result<u8> {
        let level = self.world_ref(&self_)?.level_index;
        self.require_u8(
            "world.get-block-light",
            HostQuery::WorldGetLight {
                level,
                pos: [pos.x, pos.y, pos.z],
                sky: false,
            },
        )
    }

    fn set_block_light(
        &mut self,
        _self_: Resource<World>,
        _pos: BlockPos,
        _level: u8,
    ) -> wasmtime::Result<()> {
        Err(unsupported("world.set-block-light"))
    }

    fn get_biome(&mut self, self_: Resource<World>, pos: BlockPos) -> wasmtime::Result<Biome> {
        let level = self.world_ref(&self_)?.level_index;
        let name = self.require_string(
            "world.get-biome",
            HostQuery::WorldGetBiomeName {
                level,
                pos: [pos.x, pos.y, pos.z],
            },
        )?;
        Ok(biome_from_name(&name))
    }

    fn spawn_entity(
        &mut self,
        _self_: Resource<World>,
        _entity_type: EntityType,
        _pos: (f64, f64, f64),
    ) -> wasmtime::Result<Resource<Entity>> {
        Err(unsupported("world.spawn-entity"))
    }

    fn get_entities(&mut self, _self_: Resource<World>) -> wasmtime::Result<Vec<Resource<Entity>>> {
        Err(unsupported("world.get-entities"))
    }

    fn strike_lightning(
        &mut self,
        self_: Resource<World>,
        pos: (f64, f64, f64),
        effect_only: bool,
    ) -> wasmtime::Result<()> {
        let level = self.world_ref(&self_)?.level_index;
        self.require_unit(
            "world.strike-lightning",
            HostQuery::WorldStrikeLightning {
                level,
                pos: [pos.0, pos.1, pos.2],
                effect_only,
            },
        )
    }

    fn ray_trace_blocks(
        &mut self,
        _self_: Resource<World>,
        _start: (f64, f64, f64),
        _end: (f64, f64, f64),
    ) -> wasmtime::Result<Option<(f64, f64, f64)>> {
        Err(unsupported("world.ray-trace-blocks"))
    }

    fn ray_trace_block(
        &mut self,
        _self_: Resource<World>,
        _start: (f64, f64, f64),
        _end: (f64, f64, f64),
        _include_fluids: bool,
    ) -> wasmtime::Result<Option<RayTraceBlockResult>> {
        Err(unsupported("world.ray-trace-block"))
    }

    fn ray_trace_entity(
        &mut self,
        _self_: Resource<World>,
        _start: (f64, f64, f64),
        _end: (f64, f64, f64),
    ) -> wasmtime::Result<Option<RayTraceEntityResult>> {
        Err(unsupported("world.ray-trace-entity"))
    }

    fn ray_trace_entities(
        &mut self,
        _self_: Resource<World>,
        _start: (f64, f64, f64),
        _end: (f64, f64, f64),
    ) -> wasmtime::Result<Vec<RayTraceEntityResult>> {
        Err(unsupported("world.ray-trace-entities"))
    }

    fn get_block_entity(
        &mut self,
        _self_: Resource<World>,
        _pos: BlockPos,
    ) -> wasmtime::Result<Option<BlockEntityType>> {
        Err(unsupported("world.get-block-entity"))
    }

    fn get_block_entity_nbt(
        &mut self,
        _self_: Resource<World>,
        _pos: BlockPos,
    ) -> wasmtime::Result<Option<Vec<u8>>> {
        Err(unsupported("world.get-block-entity-nbt"))
    }

    fn set_block_entity_nbt(
        &mut self,
        _self_: Resource<World>,
        _pos: BlockPos,
        _nbt_data: Vec<u8>,
    ) -> wasmtime::Result<Result<(), String>> {
        Err(unsupported("world.set-block-entity-nbt"))
    }

    fn get_name(&mut self, self_: Resource<World>) -> wasmtime::Result<String> {
        let handle = self.world_ref(&self_)?.clone();
        match self.query_live(HostQuery::WorldInfo(handle.level_index)) {
            Some(HostReply::World(Some(info))) => Ok(info.name),
            Some(HostReply::World(None)) => Err(wasmtime::format_err!(
                "world.get-name: unknown world level index {}",
                handle.level_index
            )),
            _ => Ok(handle.name),
        }
    }

    fn save(&mut self, self_: Resource<World>) -> wasmtime::Result<Result<(), String>> {
        let level = self.world_ref(&self_)?.level_index;
        match self.require_live("world.save", HostQuery::WorldSave(level))? {
            HostReply::Result(res) => Ok(res),
            HostReply::Unit => Ok(Ok(())),
            other => Err(unexpected_reply("world.save", other)),
        }
    }

    fn set_chunk_generator(
        &mut self,
        _self_: Resource<World>,
        _generator_id: u32,
    ) -> wasmtime::Result<()> {
        Err(unsupported("world.set-chunk-generator"))
    }

    fn set_custom_data(
        &mut self,
        self_: Resource<World>,
        namespace: String,
        key: String,
        value: NbtTree,
    ) -> wasmtime::Result<()> {
        let level = self.world_ref(&self_)?.level_index;
        let stored = Box::new(stored_nbt_from_wit(value)?);
        self.require_unit(
            "world.set-custom-data",
            HostQuery::WorldCustomDataSet {
                level,
                namespace,
                key,
                value: stored,
            },
        )
    }

    fn get_custom_data(
        &mut self,
        self_: Resource<World>,
        namespace: String,
        key: String,
    ) -> wasmtime::Result<Option<NbtTree>> {
        let level = self.world_ref(&self_)?.level_index;
        match self.require_live(
            "world.get-custom-data",
            HostQuery::WorldCustomDataGet {
                level,
                namespace,
                key,
            },
        )? {
            HostReply::CustomData(opt) => Ok(opt.map(|tree| wit_nbt_from_stored(*tree))),
            other => Err(unexpected_reply("world.get-custom-data", other)),
        }
    }

    fn remove_custom_data(
        &mut self,
        self_: Resource<World>,
        namespace: String,
        key: String,
    ) -> wasmtime::Result<()> {
        let level = self.world_ref(&self_)?.level_index;
        self.require_unit(
            "world.remove-custom-data",
            HostQuery::WorldCustomDataRemove {
                level,
                namespace,
                key,
            },
        )
    }

    fn has_custom_data(
        &mut self,
        self_: Resource<World>,
        namespace: String,
        key: String,
    ) -> wasmtime::Result<bool> {
        let level = self.world_ref(&self_)?.level_index;
        self.require_bool(
            "world.has-custom-data",
            HostQuery::WorldCustomDataHas {
                level,
                namespace,
                key,
            },
        )
    }

    fn get_game_rule(
        &mut self,
        self_: Resource<World>,
        rule: GameRule,
    ) -> wasmtime::Result<GameRuleValue> {
        let _ = self.world_ref(&self_)?;
        let name = game_rule_name(rule).to_owned();
        match self.require_live("world.get-game-rule", HostQuery::WorldGetGameRule(name))? {
            HostReply::GameRule(GameRuleQueryValue::Bool(v)) => Ok(GameRuleValue::Bool(v)),
            HostReply::GameRule(GameRuleQueryValue::Int(v)) => Ok(GameRuleValue::Int(v)),
            other => Err(unexpected_reply("world.get-game-rule", other)),
        }
    }

    fn set_game_rule(
        &mut self,
        self_: Resource<World>,
        rule: GameRule,
        value: GameRuleValue,
    ) -> wasmtime::Result<()> {
        let _ = self.world_ref(&self_)?;
        let name = game_rule_name(rule);
        let query_value = validate_and_convert_game_rule(name, value)?;
        self.require_unit(
            "world.set-game-rule",
            HostQuery::WorldSetGameRule {
                name: name.to_owned(),
                value: query_value,
            },
        )
    }

    fn drop(&mut self, rep: Resource<World>) -> wasmtime::Result<()> {
        self.worlds.remove(rep.rep());
        Ok(())
    }
}

impl HostWorldBorder for PluginState {
    fn get_center_x(&mut self, self_: Resource<WorldBorder>) -> wasmtime::Result<f64> {
        let level = self.border_level(&self_)?;
        Ok(self
            .require_border("world-border.get-center-x", level)?
            .center_x)
    }

    fn get_center_z(&mut self, self_: Resource<WorldBorder>) -> wasmtime::Result<f64> {
        let level = self.border_level(&self_)?;
        Ok(self
            .require_border("world-border.get-center-z", level)?
            .center_z)
    }

    fn get_center(&mut self, self_: Resource<WorldBorder>) -> wasmtime::Result<(f64, f64, f64)> {
        let level = self.border_level(&self_)?;
        let border = self.require_border("world-border.get-center", level)?;
        Ok((border.center_x, 0.0, border.center_z))
    }

    fn set_center(&mut self, self_: Resource<WorldBorder>, x: f64, z: f64) -> wasmtime::Result<()> {
        if !x.is_finite() || !z.is_finite() {
            return Err(wasmtime::format_err!(
                "invalid world border center ({x}, {z})"
            ));
        }
        let level = self.border_level(&self_)?;
        self.require_unit(
            "world-border.set-center",
            HostQuery::WorldBorderSetCenter {
                level,
                x: x.clamp(-ABSOLUTE_MAX_SIZE, ABSOLUTE_MAX_SIZE),
                z: z.clamp(-ABSOLUTE_MAX_SIZE, ABSOLUTE_MAX_SIZE),
            },
        )
    }

    fn get_diameter(&mut self, self_: Resource<WorldBorder>) -> wasmtime::Result<f64> {
        let level = self.border_level(&self_)?;
        Ok(self
            .require_border("world-border.get-diameter", level)?
            .size)
    }

    fn get_size(&mut self, self_: Resource<WorldBorder>) -> wasmtime::Result<f64> {
        let level = self.border_level(&self_)?;
        Ok(self.require_border("world-border.get-size", level)?.size)
    }

    fn set_diameter(
        &mut self,
        self_: Resource<WorldBorder>,
        diameter: f64,
        speed: Option<u64>,
    ) -> wasmtime::Result<()> {
        if !diameter.is_finite() {
            return Err(wasmtime::format_err!(
                "invalid world border diameter {diameter}"
            ));
        }
        let level = self.border_level(&self_)?;
        let ticks = speed.map_or(0, |t| i64::try_from(t).unwrap_or(i64::MAX));
        self.require_unit(
            "world-border.set-diameter",
            HostQuery::WorldBorderSetSize {
                level,
                size: diameter.clamp(MIN_BORDER_SIZE, MAX_SIZE),
                ticks,
            },
        )
    }

    fn set_size(&mut self, self_: Resource<WorldBorder>, size: f64) -> wasmtime::Result<()> {
        self.set_diameter(self_, size, None)
    }

    fn set_size_transition(
        &mut self,
        self_: Resource<WorldBorder>,
        new_size: f64,
        time_seconds: u64,
    ) -> wasmtime::Result<()> {
        self.set_diameter(
            self_,
            new_size,
            Some(time_seconds.saturating_mul(TICKS_PER_SECOND_U64)),
        )
    }

    fn get_target_diameter(&mut self, self_: Resource<WorldBorder>) -> wasmtime::Result<f64> {
        let level = self.border_level(&self_)?;
        Ok(self
            .require_border("world-border.get-target-diameter", level)?
            .target_size)
    }

    fn get_target_speed(&mut self, self_: Resource<WorldBorder>) -> wasmtime::Result<i64> {
        let level = self.border_level(&self_)?;
        Ok(self
            .require_border("world-border.get-target-speed", level)?
            .target_speed)
    }

    fn get_warning_distance(&mut self, self_: Resource<WorldBorder>) -> wasmtime::Result<i32> {
        let level = self.border_level(&self_)?;
        Ok(self
            .require_border("world-border.get-warning-distance", level)?
            .warning_distance)
    }

    fn set_warning_distance(
        &mut self,
        self_: Resource<WorldBorder>,
        distance: i32,
    ) -> wasmtime::Result<()> {
        let level = self.border_level(&self_)?;
        self.require_unit(
            "world-border.set-warning-distance",
            HostQuery::WorldBorderSetWarningDistance {
                level,
                distance: distance.max(0),
            },
        )
    }

    fn get_warning_delay(&mut self, self_: Resource<WorldBorder>) -> wasmtime::Result<i32> {
        let level = self.border_level(&self_)?;
        let ticks = self
            .require_border("world-border.get-warning-delay", level)?
            .warning_time;
        Ok(ticks / TICKS_PER_SECOND)
    }

    fn set_warning_delay(
        &mut self,
        self_: Resource<WorldBorder>,
        delay: i32,
    ) -> wasmtime::Result<()> {
        let level = self.border_level(&self_)?;
        self.require_unit(
            "world-border.set-warning-delay",
            HostQuery::WorldBorderSetWarningTime {
                level,
                ticks: delay.max(0).saturating_mul(TICKS_PER_SECOND),
            },
        )
    }

    fn get_warning_time(&mut self, self_: Resource<WorldBorder>) -> wasmtime::Result<i32> {
        self.get_warning_delay(self_)
    }

    fn set_warning_time(
        &mut self,
        self_: Resource<WorldBorder>,
        time: i32,
    ) -> wasmtime::Result<()> {
        self.set_warning_delay(self_, time)
    }

    fn get_damage_buffer(&mut self, self_: Resource<WorldBorder>) -> wasmtime::Result<f64> {
        let level = self.border_level(&self_)?;
        Ok(self
            .require_border("world-border.get-damage-buffer", level)?
            .damage_buffer)
    }

    fn set_damage_buffer(
        &mut self,
        self_: Resource<WorldBorder>,
        buffer: f64,
    ) -> wasmtime::Result<()> {
        if !buffer.is_finite() {
            return Err(wasmtime::format_err!(
                "invalid world border damage buffer {buffer}"
            ));
        }
        let level = self.border_level(&self_)?;
        self.require_unit(
            "world-border.set-damage-buffer",
            HostQuery::WorldBorderSetDamageBuffer {
                level,
                buffer: buffer.max(0.0),
            },
        )
    }

    fn get_damage_amount(&mut self, self_: Resource<WorldBorder>) -> wasmtime::Result<f64> {
        let level = self.border_level(&self_)?;
        Ok(self
            .require_border("world-border.get-damage-amount", level)?
            .damage_amount)
    }

    fn set_damage_amount(
        &mut self,
        self_: Resource<WorldBorder>,
        damage: f64,
    ) -> wasmtime::Result<()> {
        if !damage.is_finite() {
            return Err(wasmtime::format_err!(
                "invalid world border damage amount {damage}"
            ));
        }
        let level = self.border_level(&self_)?;
        self.require_unit(
            "world-border.set-damage-amount",
            HostQuery::WorldBorderSetDamageAmount {
                level,
                damage: damage.max(0.0),
            },
        )
    }

    fn contains(&mut self, self_: Resource<WorldBorder>, x: f64, z: f64) -> wasmtime::Result<bool> {
        let level = self.border_level(&self_)?;
        self.require_bool(
            "world-border.contains",
            HostQuery::WorldBorderContains { level, x, z },
        )
    }

    fn contains_pos(
        &mut self,
        self_: Resource<WorldBorder>,
        pos: (f64, f64, f64),
    ) -> wasmtime::Result<bool> {
        self.contains(self_, pos.0, pos.2)
    }

    fn reset(&mut self, self_: Resource<WorldBorder>) -> wasmtime::Result<()> {
        let level = self.border_level(&self_)?;
        self.require_unit("world-border.reset", HostQuery::WorldBorderReset(level))
    }

    fn drop(&mut self, rep: Resource<WorldBorder>) -> wasmtime::Result<()> {
        self.world_borders.remove(rep.rep());
        Ok(())
    }
}

fn player_entity_state(
    state: &PluginState,
    method: &str,
    handle: &Resource<Entity>,
) -> wasmtime::Result<Box<LivePlayerState>> {
    let conn_id = state.get_entity(handle)?.conn_id;
    match state.require_live(method, HostQuery::PlayerGetState(conn_id))? {
        HostReply::PlayerState(Some(live)) => Ok(live),
        HostReply::PlayerState(None) => Err(wasmtime::format_err!("player is offline")),
        other => Err(unexpected_reply(method, other)),
    }
}

impl HostEntity for PluginState {
    fn get_id(&mut self, self_: Resource<Entity>) -> wasmtime::Result<u32> {
        Ok(player_entity_state(self, "entity.get-id", &self_)?.entity_id)
    }

    fn get_uuid(&mut self, self_: Resource<Entity>) -> wasmtime::Result<Uuid> {
        Ok(wit_from_u128(self.get_entity(&self_)?.uuid))
    }

    fn get_type(&mut self, self_: Resource<Entity>) -> wasmtime::Result<EntityType> {
        self.get_entity(&self_)?;
        Ok(EntityType::Player)
    }

    fn get_position(&mut self, self_: Resource<Entity>) -> wasmtime::Result<(f64, f64, f64)> {
        Ok(player_entity_state(self, "entity.get-position", &self_)?.position)
    }

    fn get_world(&mut self, self_: Resource<Entity>) -> wasmtime::Result<Resource<World>> {
        let live = player_entity_state(self, "entity.get-world", &self_)?;
        Ok(self.push_world(WorldHandle {
            level_index: live.level_index,
            name: live.world_name,
        }))
    }

    fn get_yaw(&mut self, self_: Resource<Entity>) -> wasmtime::Result<f32> {
        Ok(player_entity_state(self, "entity.get-yaw", &self_)?.yaw)
    }

    fn get_pitch(&mut self, self_: Resource<Entity>) -> wasmtime::Result<f32> {
        Ok(player_entity_state(self, "entity.get-pitch", &self_)?.pitch)
    }

    fn get_head_yaw(&mut self, self_: Resource<Entity>) -> wasmtime::Result<f32> {
        Ok(player_entity_state(self, "entity.get-head-yaw", &self_)?.head_yaw)
    }

    fn teleport(
        &mut self,
        _self_: Resource<Entity>,
        _pos: (f64, f64, f64),
        world_ref: Resource<World>,
    ) -> wasmtime::Result<()> {
        self.worlds.remove(world_ref.rep());
        Err(unsupported("entity.teleport"))
    }

    fn set_velocity(
        &mut self,
        _self_: Resource<Entity>,
        _velocity: (f64, f64, f64),
    ) -> wasmtime::Result<()> {
        Err(unsupported("entity.set-velocity"))
    }

    fn get_velocity(&mut self, _self_: Resource<Entity>) -> wasmtime::Result<(f64, f64, f64)> {
        Err(unsupported("entity.get-velocity"))
    }

    fn get_pose(&mut self, _self_: Resource<Entity>) -> wasmtime::Result<EntityPose> {
        Err(unsupported("entity.get-pose"))
    }

    fn get_name(&mut self, self_: Resource<Entity>) -> wasmtime::Result<Resource<TextComponent>> {
        let name = player_entity_state(self, "entity.get-name", &self_)?
            .snapshot
            .name;
        Ok(self.push_text(PluginText::plain(name)))
    }

    fn set_custom_name(
        &mut self,
        _self_: Resource<Entity>,
        name: Resource<TextComponent>,
    ) -> wasmtime::Result<()> {
        self.texts.remove(name.rep());
        Err(unsupported("entity.set-custom-name"))
    }

    fn get_custom_name(
        &mut self,
        _self_: Resource<Entity>,
    ) -> wasmtime::Result<Option<Resource<TextComponent>>> {
        Err(unsupported("entity.get-custom-name"))
    }

    fn set_custom_name_visible(
        &mut self,
        _self_: Resource<Entity>,
        _visible: bool,
    ) -> wasmtime::Result<()> {
        Err(unsupported("entity.set-custom-name-visible"))
    }

    fn is_custom_name_visible(&mut self, _self_: Resource<Entity>) -> wasmtime::Result<bool> {
        Err(unsupported("entity.is-custom-name-visible"))
    }

    fn is_invulnerable(&mut self, self_: Resource<Entity>) -> wasmtime::Result<bool> {
        Ok(player_entity_state(self, "entity.is-invulnerable", &self_)?.invulnerable)
    }

    fn set_invulnerable(
        &mut self,
        _self_: Resource<Entity>,
        _invulnerable: bool,
    ) -> wasmtime::Result<()> {
        Err(unsupported("entity.set-invulnerable"))
    }

    fn get_fire_ticks(&mut self, _self_: Resource<Entity>) -> wasmtime::Result<i32> {
        Err(unsupported("entity.get-fire-ticks"))
    }

    fn set_fire_ticks(&mut self, _self_: Resource<Entity>, _ticks: i32) -> wasmtime::Result<()> {
        Err(unsupported("entity.set-fire-ticks"))
    }

    fn get_fall_distance(&mut self, _self_: Resource<Entity>) -> wasmtime::Result<f32> {
        Err(unsupported("entity.get-fall-distance"))
    }

    fn set_fall_distance(
        &mut self,
        _self_: Resource<Entity>,
        _distance: f32,
    ) -> wasmtime::Result<()> {
        Err(unsupported("entity.set-fall-distance"))
    }

    fn get_ticks_lived(&mut self, _self_: Resource<Entity>) -> wasmtime::Result<i32> {
        Err(unsupported("entity.get-ticks-lived"))
    }

    fn set_ticks_lived(&mut self, _self_: Resource<Entity>, _ticks: i32) -> wasmtime::Result<()> {
        Err(unsupported("entity.set-ticks-lived"))
    }

    fn is_sneaking(&mut self, self_: Resource<Entity>) -> wasmtime::Result<bool> {
        Ok(player_entity_state(self, "entity.is-sneaking", &self_)?.sneaking)
    }

    fn set_sneaking(&mut self, _self_: Resource<Entity>, _sneaking: bool) -> wasmtime::Result<()> {
        Err(unsupported("entity.set-sneaking"))
    }

    fn is_sprinting(&mut self, self_: Resource<Entity>) -> wasmtime::Result<bool> {
        Ok(player_entity_state(self, "entity.is-sprinting", &self_)?.sprinting)
    }

    fn set_sprinting(
        &mut self,
        _self_: Resource<Entity>,
        _sprinting: bool,
    ) -> wasmtime::Result<()> {
        Err(unsupported("entity.set-sprinting"))
    }

    fn is_swimming(&mut self, self_: Resource<Entity>) -> wasmtime::Result<bool> {
        Ok(player_entity_state(self, "entity.is-swimming", &self_)?.swimming)
    }

    fn set_swimming(&mut self, _self_: Resource<Entity>, _swimming: bool) -> wasmtime::Result<()> {
        Err(unsupported("entity.set-swimming"))
    }

    fn is_invisible(&mut self, self_: Resource<Entity>) -> wasmtime::Result<bool> {
        Ok(player_entity_state(self, "entity.is-invisible", &self_)?.invisible)
    }

    fn set_invisible(
        &mut self,
        _self_: Resource<Entity>,
        _invisible: bool,
    ) -> wasmtime::Result<()> {
        Err(unsupported("entity.set-invisible"))
    }

    fn is_glowing(&mut self, _self_: Resource<Entity>) -> wasmtime::Result<bool> {
        Err(unsupported("entity.is-glowing"))
    }

    fn set_glowing(&mut self, _self_: Resource<Entity>, _glowing: bool) -> wasmtime::Result<()> {
        Err(unsupported("entity.set-glowing"))
    }

    fn is_fall_flying(&mut self, _self_: Resource<Entity>) -> wasmtime::Result<bool> {
        Err(unsupported("entity.is-fall-flying"))
    }

    fn set_fall_flying(
        &mut self,
        _self_: Resource<Entity>,
        _fall_flying: bool,
    ) -> wasmtime::Result<()> {
        Err(unsupported("entity.set-fall-flying"))
    }

    fn is_silent(&mut self, _self_: Resource<Entity>) -> wasmtime::Result<bool> {
        Err(unsupported("entity.is-silent"))
    }

    fn set_silent(&mut self, _self_: Resource<Entity>, _silent: bool) -> wasmtime::Result<()> {
        Err(unsupported("entity.set-silent"))
    }

    fn has_gravity(&mut self, _self_: Resource<Entity>) -> wasmtime::Result<bool> {
        Err(unsupported("entity.has-gravity"))
    }

    fn set_has_gravity(
        &mut self,
        _self_: Resource<Entity>,
        _gravity: bool,
    ) -> wasmtime::Result<()> {
        Err(unsupported("entity.set-has-gravity"))
    }

    fn get_width(&mut self, self_: Resource<Entity>) -> wasmtime::Result<f32> {
        Ok(player_entity_state(self, "entity.get-width", &self_)?.width)
    }

    fn get_height(&mut self, self_: Resource<Entity>) -> wasmtime::Result<f32> {
        Ok(player_entity_state(self, "entity.get-height", &self_)?.height)
    }

    fn set_rotation(
        &mut self,
        _self_: Resource<Entity>,
        _yaw: f32,
        _pitch: f32,
    ) -> wasmtime::Result<()> {
        Err(unsupported("entity.set-rotation"))
    }

    fn is_on_ground(&mut self, self_: Resource<Entity>) -> wasmtime::Result<bool> {
        Ok(player_entity_state(self, "entity.is-on-ground", &self_)?.on_ground)
    }

    fn is_on_fire(&mut self, _self_: Resource<Entity>) -> wasmtime::Result<bool> {
        Err(unsupported("entity.is-on-fire"))
    }

    fn set_on_fire(&mut self, _self_: Resource<Entity>, _on_fire: bool) -> wasmtime::Result<()> {
        Err(unsupported("entity.set-on-fire"))
    }

    fn has_visual_fire(&mut self, _self_: Resource<Entity>) -> wasmtime::Result<bool> {
        Err(unsupported("entity.has-visual-fire"))
    }

    fn set_visual_fire(
        &mut self,
        _self_: Resource<Entity>,
        _visual_fire: bool,
    ) -> wasmtime::Result<()> {
        Err(unsupported("entity.set-visual-fire"))
    }

    fn get_portal_cooldown(&mut self, _self_: Resource<Entity>) -> wasmtime::Result<u32> {
        Err(unsupported("entity.get-portal-cooldown"))
    }

    fn set_portal_cooldown(
        &mut self,
        _self_: Resource<Entity>,
        _cooldown: u32,
    ) -> wasmtime::Result<()> {
        Err(unsupported("entity.set-portal-cooldown"))
    }

    fn get_remaining_air(&mut self, _self_: Resource<Entity>) -> wasmtime::Result<i32> {
        Err(unsupported("entity.get-remaining-air"))
    }

    fn set_remaining_air(&mut self, _self_: Resource<Entity>, _air: i32) -> wasmtime::Result<()> {
        Err(unsupported("entity.set-remaining-air"))
    }

    fn get_max_air(&mut self, _self_: Resource<Entity>) -> wasmtime::Result<i32> {
        Err(unsupported("entity.get-max-air"))
    }

    fn get_eye_height(&mut self, self_: Resource<Entity>) -> wasmtime::Result<f32> {
        Ok(player_entity_state(self, "entity.get-eye-height", &self_)?.eye_height)
    }

    fn get_eye_position(&mut self, self_: Resource<Entity>) -> wasmtime::Result<(f64, f64, f64)> {
        let live = player_entity_state(self, "entity.get-eye-position", &self_)?;
        let (x, y, z) = live.position;
        Ok((x, y + f64::from(live.eye_height), z))
    }

    fn get_nearby_entities(
        &mut self,
        _self_: Resource<Entity>,
        _x: f64,
        _y: f64,
        _z: f64,
    ) -> wasmtime::Result<Vec<Resource<Entity>>> {
        Err(unsupported("entity.get-nearby-entities"))
    }

    fn get_vehicle(
        &mut self,
        _self_: Resource<Entity>,
    ) -> wasmtime::Result<Option<Resource<Entity>>> {
        Err(unsupported("entity.get-vehicle"))
    }

    fn set_vehicle(
        &mut self,
        _self_: Resource<Entity>,
        _vehicle: Option<Resource<Entity>>,
    ) -> wasmtime::Result<()> {
        Err(unsupported("entity.set-vehicle"))
    }

    fn get_passengers(
        &mut self,
        _self_: Resource<Entity>,
    ) -> wasmtime::Result<Vec<Resource<Entity>>> {
        Err(unsupported("entity.get-passengers"))
    }

    fn add_passenger(
        &mut self,
        _self_: Resource<Entity>,
        _passenger: Resource<Entity>,
    ) -> wasmtime::Result<()> {
        Err(unsupported("entity.add-passenger"))
    }

    fn remove_passenger(
        &mut self,
        _self_: Resource<Entity>,
        _passenger: Resource<Entity>,
    ) -> wasmtime::Result<()> {
        Err(unsupported("entity.remove-passenger"))
    }

    fn eject_passengers(&mut self, _self_: Resource<Entity>) -> wasmtime::Result<()> {
        Err(unsupported("entity.eject-passengers"))
    }

    fn get_bounding_box(&mut self, _self_: Resource<Entity>) -> wasmtime::Result<BoundingBox> {
        Err(unsupported("entity.get-bounding-box"))
    }

    fn is_in_water(&mut self, _self_: Resource<Entity>) -> wasmtime::Result<bool> {
        Err(unsupported("entity.is-in-water"))
    }

    fn is_in_lava(&mut self, _self_: Resource<Entity>) -> wasmtime::Result<bool> {
        Err(unsupported("entity.is-in-lava"))
    }

    fn remove(&mut self, _self_: Resource<Entity>) -> wasmtime::Result<()> {
        Err(unsupported("entity.remove"))
    }

    fn raycast(
        &mut self,
        _self_: Resource<Entity>,
        _max_distance: f64,
        _fluid_handling: bool,
    ) -> wasmtime::Result<Option<RaycastResult>> {
        Err(unsupported("entity.raycast"))
    }

    fn ray_trace_block(
        &mut self,
        _self_: Resource<Entity>,
        _max_distance: f64,
        _include_fluids: bool,
    ) -> wasmtime::Result<Option<RayTraceBlockResult>> {
        Err(unsupported("entity.ray-trace-block"))
    }

    fn ray_trace_entity(
        &mut self,
        _self_: Resource<Entity>,
        _max_distance: f64,
    ) -> wasmtime::Result<Option<RayTraceEntityResult>> {
        Err(unsupported("entity.ray-trace-entity"))
    }

    fn get_target_entity(
        &mut self,
        _self_: Resource<Entity>,
        _max_distance: f64,
    ) -> wasmtime::Result<Option<Resource<Entity>>> {
        Err(unsupported("entity.get-target-entity"))
    }

    fn set_custom_data(
        &mut self,
        _self_: Resource<Entity>,
        _namespace: String,
        _key: String,
        _value: NbtTree,
    ) -> wasmtime::Result<()> {
        Err(unsupported("entity.set-custom-data"))
    }

    fn get_custom_data(
        &mut self,
        _self_: Resource<Entity>,
        _namespace: String,
        _key: String,
    ) -> wasmtime::Result<Option<NbtTree>> {
        Err(unsupported("entity.get-custom-data"))
    }

    fn remove_custom_data(
        &mut self,
        _self_: Resource<Entity>,
        _namespace: String,
        _key: String,
    ) -> wasmtime::Result<()> {
        Err(unsupported("entity.remove-custom-data"))
    }

    fn has_custom_data(
        &mut self,
        _self_: Resource<Entity>,
        _namespace: String,
        _key: String,
    ) -> wasmtime::Result<bool> {
        Err(unsupported("entity.has-custom-data"))
    }

    fn as_living(
        &mut self,
        _self_: Resource<Entity>,
    ) -> wasmtime::Result<Option<Resource<LivingEntity>>> {
        Err(unsupported("entity.as-living"))
    }

    fn as_mob(&mut self, _self_: Resource<Entity>) -> wasmtime::Result<Option<Resource<Mob>>> {
        Err(unsupported("entity.as-mob"))
    }

    fn is_living(&mut self, self_: Resource<Entity>) -> wasmtime::Result<bool> {
        self.get_entity(&self_)?;
        Ok(true)
    }

    fn is_mob(&mut self, self_: Resource<Entity>) -> wasmtime::Result<bool> {
        self.get_entity(&self_)?;
        Ok(false)
    }

    fn drop(&mut self, rep: Resource<Entity>) -> wasmtime::Result<()> {
        self.entities.remove(rep.rep());
        Ok(())
    }
}

impl HostLivingEntity for PluginState {
    fn as_entity(&mut self, _self_: Resource<LivingEntity>) -> wasmtime::Result<Resource<Entity>> {
        Err(unsupported("living-entity.as-entity"))
    }

    fn as_mob(
        &mut self,
        _self_: Resource<LivingEntity>,
    ) -> wasmtime::Result<Option<Resource<Mob>>> {
        Err(unsupported("living-entity.as-mob"))
    }

    fn is_mob(&mut self, _self_: Resource<LivingEntity>) -> wasmtime::Result<bool> {
        Err(unsupported("living-entity.is-mob"))
    }

    fn get_health(&mut self, _self_: Resource<LivingEntity>) -> wasmtime::Result<f32> {
        Err(unsupported("living-entity.get-health"))
    }

    fn set_health(&mut self, _self_: Resource<LivingEntity>, _health: f32) -> wasmtime::Result<()> {
        Err(unsupported("living-entity.set-health"))
    }

    fn get_max_health(&mut self, _self_: Resource<LivingEntity>) -> wasmtime::Result<f32> {
        Err(unsupported("living-entity.get-max-health"))
    }

    fn set_max_health(
        &mut self,
        _self_: Resource<LivingEntity>,
        _max_health: f32,
    ) -> wasmtime::Result<()> {
        Err(unsupported("living-entity.set-max-health"))
    }

    fn damage(
        &mut self,
        _self_: Resource<LivingEntity>,
        _amount: f32,
        _damage_type: DamageType,
    ) -> wasmtime::Result<()> {
        Err(unsupported("living-entity.damage"))
    }

    fn is_dead(&mut self, _self_: Resource<LivingEntity>) -> wasmtime::Result<bool> {
        Err(unsupported("living-entity.is-dead"))
    }

    fn get_absorption(&mut self, _self_: Resource<LivingEntity>) -> wasmtime::Result<f32> {
        Err(unsupported("living-entity.get-absorption"))
    }

    fn set_absorption(
        &mut self,
        _self_: Resource<LivingEntity>,
        _amount: f32,
    ) -> wasmtime::Result<()> {
        Err(unsupported("living-entity.set-absorption"))
    }

    fn get_attribute_value(
        &mut self,
        _self_: Resource<LivingEntity>,
        _attr: Attribute,
    ) -> wasmtime::Result<f64> {
        Err(unsupported("living-entity.get-attribute-value"))
    }

    fn get_attribute_base(
        &mut self,
        _self_: Resource<LivingEntity>,
        _attr: Attribute,
    ) -> wasmtime::Result<f64> {
        Err(unsupported("living-entity.get-attribute-base"))
    }

    fn set_attribute_base(
        &mut self,
        _self_: Resource<LivingEntity>,
        _attr: Attribute,
        _value: f64,
    ) -> wasmtime::Result<()> {
        Err(unsupported("living-entity.set-attribute-base"))
    }

    fn add_attribute_modifier(
        &mut self,
        _self_: Resource<LivingEntity>,
        _attr: Attribute,
        _modifier: AttributeModifier,
    ) -> wasmtime::Result<()> {
        Err(unsupported("living-entity.add-attribute-modifier"))
    }

    fn remove_attribute_modifier(
        &mut self,
        _self_: Resource<LivingEntity>,
        _attr: Attribute,
        _id: String,
    ) -> wasmtime::Result<()> {
        Err(unsupported("living-entity.remove-attribute-modifier"))
    }

    fn get_attribute_modifiers(
        &mut self,
        _self_: Resource<LivingEntity>,
        _attr: Attribute,
    ) -> wasmtime::Result<Vec<AttributeModifier>> {
        Err(unsupported("living-entity.get-attribute-modifiers"))
    }

    fn reset_attribute(
        &mut self,
        _self_: Resource<LivingEntity>,
        _attr: Attribute,
    ) -> wasmtime::Result<()> {
        Err(unsupported("living-entity.reset-attribute"))
    }

    fn reset_all_attributes(&mut self, _self_: Resource<LivingEntity>) -> wasmtime::Result<()> {
        Err(unsupported("living-entity.reset-all-attributes"))
    }

    fn get_equipment(
        &mut self,
        _self_: Resource<LivingEntity>,
        _slot: EquipmentSlot,
    ) -> wasmtime::Result<Option<Resource<ItemStack>>> {
        Err(unsupported("living-entity.get-equipment"))
    }

    fn set_equipment(
        &mut self,
        _self_: Resource<LivingEntity>,
        _slot: EquipmentSlot,
        _stack: Option<Resource<ItemStack>>,
    ) -> wasmtime::Result<()> {
        Err(unsupported("living-entity.set-equipment"))
    }

    fn clear_equipment(&mut self, _self_: Resource<LivingEntity>) -> wasmtime::Result<()> {
        Err(unsupported("living-entity.clear-equipment"))
    }

    fn get_age(&mut self, _self_: Resource<LivingEntity>) -> wasmtime::Result<i32> {
        Err(unsupported("living-entity.get-age"))
    }

    fn set_age(&mut self, _self_: Resource<LivingEntity>, _age: i32) -> wasmtime::Result<()> {
        Err(unsupported("living-entity.set-age"))
    }

    fn send_system_message(
        &mut self,
        _self_: Resource<LivingEntity>,
        message: Resource<TextComponent>,
    ) -> wasmtime::Result<()> {
        self.texts.remove(message.rep());
        Err(unsupported("living-entity.send-system-message"))
    }

    fn drop(&mut self, _rep: Resource<LivingEntity>) -> wasmtime::Result<()> {
        Ok(())
    }
}

impl HostMob for PluginState {
    fn as_entity(&mut self, _self_: Resource<Mob>) -> wasmtime::Result<Resource<Entity>> {
        Err(unsupported("mob.as-entity"))
    }

    fn as_living(&mut self, _self_: Resource<Mob>) -> wasmtime::Result<Resource<LivingEntity>> {
        Err(unsupported("mob.as-living"))
    }

    fn add_ai_goal(
        &mut self,
        _self_: Resource<Mob>,
        _priority: u8,
        _goal: BuiltinAiGoal,
    ) -> wasmtime::Result<()> {
        Err(unsupported("mob.add-ai-goal"))
    }

    fn add_custom_ai_goal(
        &mut self,
        _self_: Resource<Mob>,
        _priority: u8,
        _goal_id: u32,
    ) -> wasmtime::Result<()> {
        Err(unsupported("mob.add-custom-ai-goal"))
    }

    fn clear_ai_goals(&mut self, _self_: Resource<Mob>) -> wasmtime::Result<()> {
        Err(unsupported("mob.clear-ai-goals"))
    }

    fn set_ai_disabled(&mut self, _self_: Resource<Mob>, _disabled: bool) -> wasmtime::Result<()> {
        Err(unsupported("mob.set-ai-disabled"))
    }

    fn is_ai_disabled(&mut self, _self_: Resource<Mob>) -> wasmtime::Result<bool> {
        Err(unsupported("mob.is-ai-disabled"))
    }

    fn set_target(
        &mut self,
        _self_: Resource<Mob>,
        _target: Option<Resource<Entity>>,
    ) -> wasmtime::Result<()> {
        Err(unsupported("mob.set-target"))
    }

    fn get_target(&mut self, _self_: Resource<Mob>) -> wasmtime::Result<Option<Resource<Entity>>> {
        Err(unsupported("mob.get-target"))
    }

    fn navigate_to_pos(
        &mut self,
        _self_: Resource<Mob>,
        _pos: (f64, f64, f64),
        _speed: f64,
    ) -> wasmtime::Result<bool> {
        Err(unsupported("mob.navigate-to-pos"))
    }

    fn navigate_to_entity(
        &mut self,
        _self_: Resource<Mob>,
        _target: Resource<Entity>,
        _speed: f64,
    ) -> wasmtime::Result<bool> {
        Err(unsupported("mob.navigate-to-entity"))
    }

    fn stop_navigation(&mut self, _self_: Resource<Mob>) -> wasmtime::Result<()> {
        Err(unsupported("mob.stop-navigation"))
    }

    fn is_navigating(&mut self, _self_: Resource<Mob>) -> wasmtime::Result<bool> {
        Err(unsupported("mob.is-navigating"))
    }

    fn has_reached_destination(&mut self, _self_: Resource<Mob>) -> wasmtime::Result<bool> {
        Err(unsupported("mob.has-reached-destination"))
    }

    fn set_navigation_speed(&mut self, _self_: Resource<Mob>, _speed: f64) -> wasmtime::Result<()> {
        Err(unsupported("mob.set-navigation-speed"))
    }

    fn can_reach(
        &mut self,
        _self_: Resource<Mob>,
        _pos: (f64, f64, f64),
        _max_distance: f32,
    ) -> wasmtime::Result<bool> {
        Err(unsupported("mob.can-reach"))
    }

    fn set_pathfinding_malus(
        &mut self,
        _self_: Resource<Mob>,
        _node_type: PathNodeType,
        _malus: f32,
    ) -> wasmtime::Result<()> {
        Err(unsupported("mob.set-pathfinding-malus"))
    }

    fn get_pathfinding_malus(
        &mut self,
        _self_: Resource<Mob>,
        _node_type: PathNodeType,
    ) -> wasmtime::Result<f32> {
        Err(unsupported("mob.get-pathfinding-malus"))
    }

    fn look_at(&mut self, _self_: Resource<Mob>, _pos: (f64, f64, f64)) -> wasmtime::Result<()> {
        Err(unsupported("mob.look-at"))
    }

    fn look_at_entity(
        &mut self,
        _self_: Resource<Mob>,
        _target: Resource<Entity>,
    ) -> wasmtime::Result<()> {
        Err(unsupported("mob.look-at-entity"))
    }

    fn get_mob_data(&mut self, _self_: Resource<Mob>) -> wasmtime::Result<MobData> {
        Err(unsupported("mob.get-mob-data"))
    }

    fn set_mob_data(&mut self, _self_: Resource<Mob>, _data: MobData) -> wasmtime::Result<bool> {
        Err(unsupported("mob.set-mob-data"))
    }

    fn set_freeze_ticks(&mut self, _self_: Resource<Mob>, _ticks: i32) -> wasmtime::Result<()> {
        Err(unsupported("mob.set-freeze-ticks"))
    }

    fn get_freeze_ticks(&mut self, _self_: Resource<Mob>) -> wasmtime::Result<i32> {
        Err(unsupported("mob.get-freeze-ticks"))
    }

    fn drop(&mut self, _rep: Resource<Mob>) -> wasmtime::Result<()> {
        Ok(())
    }
}

impl HostChunk for PluginState {
    fn get_x(&mut self, _self_: Resource<Chunk>) -> wasmtime::Result<i32> {
        Err(unsupported("chunk.get-x"))
    }

    fn get_z(&mut self, _self_: Resource<Chunk>) -> wasmtime::Result<i32> {
        Err(unsupported("chunk.get-z"))
    }

    fn get_block_state_id(
        &mut self,
        _self_: Resource<Chunk>,
        _pos: BlockPos,
    ) -> wasmtime::Result<u16> {
        Err(unsupported("chunk.get-block-state-id"))
    }

    fn get_block_state(
        &mut self,
        _self_: Resource<Chunk>,
        _pos: BlockPos,
    ) -> wasmtime::Result<BlockState> {
        Err(unsupported("chunk.get-block-state"))
    }

    fn set_block_state(
        &mut self,
        _self_: Resource<Chunk>,
        _pos: BlockPos,
        _state: u16,
    ) -> wasmtime::Result<()> {
        Err(unsupported("chunk.set-block-state"))
    }

    fn get_block(&mut self, _self_: Resource<Chunk>, _pos: BlockPos) -> wasmtime::Result<Block> {
        Err(unsupported("chunk.get-block"))
    }

    fn set_block(
        &mut self,
        _self_: Resource<Chunk>,
        _pos: BlockPos,
        _block: Block,
    ) -> wasmtime::Result<()> {
        Err(unsupported("chunk.set-block"))
    }

    fn set_block_by_id(
        &mut self,
        _self_: Resource<Chunk>,
        _pos: BlockPos,
        _block_id: u16,
    ) -> wasmtime::Result<()> {
        Err(unsupported("chunk.set-block-by-id"))
    }

    fn get_biome(&mut self, _self_: Resource<Chunk>, _pos: BlockPos) -> wasmtime::Result<Biome> {
        Err(unsupported("chunk.get-biome"))
    }

    fn get_block_entity(
        &mut self,
        _self_: Resource<Chunk>,
        _pos: BlockPos,
    ) -> wasmtime::Result<Option<BlockEntityType>> {
        Err(unsupported("chunk.get-block-entity"))
    }

    fn get_top_block_y(
        &mut self,
        _self_: Resource<Chunk>,
        _x: i32,
        _z: i32,
    ) -> wasmtime::Result<i32> {
        Err(unsupported("chunk.get-top-block-y"))
    }

    fn get_sky_light(&mut self, _self_: Resource<Chunk>, _pos: BlockPos) -> wasmtime::Result<u8> {
        Err(unsupported("chunk.get-sky-light"))
    }

    fn get_block_light(&mut self, _self_: Resource<Chunk>, _pos: BlockPos) -> wasmtime::Result<u8> {
        Err(unsupported("chunk.get-block-light"))
    }

    fn set_custom_data(
        &mut self,
        _self_: Resource<Chunk>,
        _namespace: String,
        _key: String,
        _value: NbtTree,
    ) -> wasmtime::Result<()> {
        Err(unsupported("chunk.set-custom-data"))
    }

    fn get_custom_data(
        &mut self,
        _self_: Resource<Chunk>,
        _namespace: String,
        _key: String,
    ) -> wasmtime::Result<Option<NbtTree>> {
        Err(unsupported("chunk.get-custom-data"))
    }

    fn remove_custom_data(
        &mut self,
        _self_: Resource<Chunk>,
        _namespace: String,
        _key: String,
    ) -> wasmtime::Result<()> {
        Err(unsupported("chunk.remove-custom-data"))
    }

    fn has_custom_data(
        &mut self,
        _self_: Resource<Chunk>,
        _namespace: String,
        _key: String,
    ) -> wasmtime::Result<bool> {
        Err(unsupported("chunk.has-custom-data"))
    }

    fn drop(&mut self, _rep: Resource<Chunk>) -> wasmtime::Result<()> {
        Ok(())
    }
}

impl HostChunkBuffer for PluginState {
    fn get_x(&mut self, _self_: Resource<ChunkBuffer>) -> wasmtime::Result<i32> {
        Err(unsupported("chunk-buffer.get-x"))
    }

    fn get_z(&mut self, _self_: Resource<ChunkBuffer>) -> wasmtime::Result<i32> {
        Err(unsupported("chunk-buffer.get-z"))
    }

    fn get_min_y(&mut self, _self_: Resource<ChunkBuffer>) -> wasmtime::Result<i32> {
        Err(unsupported("chunk-buffer.get-min-y"))
    }

    fn get_height(&mut self, _self_: Resource<ChunkBuffer>) -> wasmtime::Result<u32> {
        Err(unsupported("chunk-buffer.get-height"))
    }

    fn set_block_state_id(
        &mut self,
        _self_: Resource<ChunkBuffer>,
        _x: u8,
        _y: i32,
        _z: u8,
        _state_id: u16,
    ) -> wasmtime::Result<()> {
        Err(unsupported("chunk-buffer.set-block-state-id"))
    }

    fn get_block_state_id(
        &mut self,
        _self_: Resource<ChunkBuffer>,
        _x: u8,
        _y: i32,
        _z: u8,
    ) -> wasmtime::Result<u16> {
        Err(unsupported("chunk-buffer.get-block-state-id"))
    }

    fn fill_layer(
        &mut self,
        _self_: Resource<ChunkBuffer>,
        _y: i32,
        _state_id: u16,
    ) -> wasmtime::Result<()> {
        Err(unsupported("chunk-buffer.fill-layer"))
    }

    fn fill_range(
        &mut self,
        _self_: Resource<ChunkBuffer>,
        _x: u8,
        _min_y: i32,
        _max_y: i32,
        _z: u8,
        _state_id: u16,
    ) -> wasmtime::Result<()> {
        Err(unsupported("chunk-buffer.fill-range"))
    }

    fn fill_cuboid(
        &mut self,
        _self_: Resource<ChunkBuffer>,
        _min_x: u8,
        _min_y: i32,
        _min_z: u8,
        _max_x: u8,
        _max_y: i32,
        _max_z: u8,
        _state_id: u16,
    ) -> wasmtime::Result<()> {
        Err(unsupported("chunk-buffer.fill-cuboid"))
    }

    fn set_biome(
        &mut self,
        _self_: Resource<ChunkBuffer>,
        _x: u8,
        _y: i32,
        _z: u8,
        _biome: Biome,
    ) -> wasmtime::Result<()> {
        Err(unsupported("chunk-buffer.set-biome"))
    }

    fn fill_biome(&mut self, _self_: Resource<ChunkBuffer>, _biome: Biome) -> wasmtime::Result<()> {
        Err(unsupported("chunk-buffer.fill-biome"))
    }

    fn drop(&mut self, _rep: Resource<ChunkBuffer>) -> wasmtime::Result<()> {
        Ok(())
    }
}

#[cfg(test)]
mod tests {
    use std::sync::{Arc, Mutex};

    use super::*;
    use crate::plugin::IpcRouter;
    use crate::plugin::bridge::{HostBridge, SpawnLocationSnapshot};
    use crate::plugin::host_text::PluginText;
    use crate::plugin::state::{ServerSnapshot, WorldHandle};

    fn test_state(bridge: Option<HostBridge>) -> PluginState {
        PluginState::new(
            "world_test".to_owned(),
            None,
            ServerSnapshot::default(),
            false,
            IpcRouter::default(),
            bridge,
        )
        .expect("create PluginState")
    }

    #[test]
    fn static_block_registry_lookups_and_properties() {
        let mut state = test_state(None);

        assert!(Host::get_block_count(&mut state).expect("block count") > 900);
        assert!(Host::get_block_state_count(&mut state).expect("state count") > 20_000);

        let stone = Host::get_block_by_name(&mut state, "stone".to_owned())
            .expect("get stone")
            .expect("stone exists");
        assert_eq!(stone.name, "minecraft:stone");
        assert!(stone.is_solid);
        assert!(!stone.is_air);
        assert!(!stone.is_flammable);
        assert!(stone.flammable.is_none());

        let stone_by_id = Host::get_block_by_id(&mut state, stone.id)
            .expect("get stone by id")
            .expect("stone exists by id");
        assert_eq!(stone_by_id.name, "minecraft:stone");

        let planks = Host::get_block_by_name(&mut state, "minecraft:oak_planks".to_owned())
            .expect("get oak_planks")
            .expect("oak_planks exists");
        assert!(planks.is_flammable);
        let flammable = planks.flammable.expect("oak_planks flammable data");
        assert!(flammable.spread_chance > 0);
        assert!(flammable.burn_chance > 0);

        let obsidian = Host::get_block_by_name(&mut state, "obsidian".to_owned())
            .expect("get obsidian")
            .expect("obsidian exists");
        let obsidian_state = Host::get_default_state_from_block(&mut state, obsidian)
            .expect("obsidian default state");
        assert_eq!(obsidian_state.piston_behavior, PistonBehavior::Block);
        assert!(obsidian_state.tool_required);
        assert!(!obsidian_state.collision_shapes.is_empty());

        let stair_id = Host::resolve_block_state(
            &mut state,
            "oak_stairs".to_owned(),
            vec![
                ("facing".to_owned(), "south".to_owned()),
                ("half".to_owned(), "top".to_owned()),
            ],
        )
        .expect("resolve oak_stairs")
        .expect("valid oak_stairs state");
        let info = Host::block_state_to_info(&mut state, stair_id)
            .expect("state info")
            .expect("oak_stairs info");
        assert_eq!(info.name, "minecraft:oak_stairs");
        assert!(
            info.properties
                .contains(&("facing".to_owned(), "south".to_owned()))
        );
        assert!(
            info.properties
                .contains(&("half".to_owned(), "top".to_owned()))
        );

        let invalid_prop = Host::resolve_block_state(
            &mut state,
            "stone".to_owned(),
            vec![("facing".to_owned(), "north".to_owned())],
        )
        .expect("resolve invalid prop");
        assert!(invalid_prop.is_none());
    }

    #[test]
    fn live_world_and_border_queries_route_through_bridge() {
        let recorded: Arc<Mutex<Vec<String>>> = Arc::new(Mutex::new(Vec::new()));
        let recorded_cb = Arc::clone(&recorded);
        let bridge = HostBridge::from_fn(move |query| {
            let mut log = recorded_cb.lock().expect("lock recorded queries");
            match query {
                HostQuery::WorldInfo(0) => {
                    log.push("info".to_owned());
                    HostReply::World(Some(WorldSnapshot {
                        level_index: 0,
                        name: "minecraft:overworld".to_owned(),
                        dimension: "minecraft:overworld".to_owned(),
                        sea_level: 63,
                        min_y: -64,
                    }))
                }
                HostQuery::WorldGetBlockStateId { level: 0, pos } => {
                    log.push(format!("get_block:{pos:?}"));
                    HostReply::U16(1)
                }
                HostQuery::WorldSetBlockState {
                    level: 0,
                    pos,
                    state_id,
                    flags,
                } => {
                    log.push(format!("set_block:{pos:?}:{state_id}:{flags}"));
                    HostReply::Unit
                }
                HostQuery::WorldGetTimeOfDay(0) => HostReply::U64(6000),
                HostQuery::WorldSetTimeOfDay { level: 0, time } => {
                    log.push(format!("set_time:{time}"));
                    HostReply::Unit
                }
                HostQuery::WorldGetAge => HostReply::U64(12345),
                HostQuery::WorldGetSpawnLocation(0) => {
                    HostReply::SpawnLocation(SpawnLocationSnapshot {
                        x: 8,
                        y: 64,
                        z: -12,
                        yaw: 90.0,
                        pitch: 0.0,
                    })
                }
                HostQuery::WorldGetHeight {
                    level: 0,
                    x,
                    z,
                    motion_blocking,
                } => {
                    log.push(format!("height:{x},{z}:{motion_blocking}"));
                    HostReply::I32(72)
                }
                HostQuery::WorldIsRaining(0) => HostReply::Bool(true),
                HostQuery::WorldSetRaining { level: 0, raining } => {
                    log.push(format!("rain:{raining}"));
                    HostReply::Unit
                }
                HostQuery::WorldIsThundering(0) => HostReply::Bool(false),
                HostQuery::WorldSetThundering {
                    level: 0,
                    thundering,
                } => {
                    log.push(format!("thunder:{thundering}"));
                    HostReply::Unit
                }
                HostQuery::WorldBroadcastSystemMessage {
                    level: 0, overlay, ..
                } => {
                    log.push(format!("broadcast:{overlay}"));
                    HostReply::Unit
                }
                HostQuery::WorldGetLight { level: 0, sky, .. } => {
                    HostReply::U8(if sky { 15 } else { 7 })
                }
                HostQuery::WorldGetBiomeName { level: 0, .. } => {
                    HostReply::String("minecraft:sulfur_caves".to_owned())
                }
                HostQuery::WorldGetGameRule(ref name) if name == "keep_inventory" => {
                    HostReply::GameRule(GameRuleQueryValue::Bool(true))
                }
                HostQuery::WorldSetGameRule { ref name, value } => {
                    log.push(format!("gamerule:{name}:{value:?}"));
                    HostReply::Unit
                }
                HostQuery::WorldSave(0) => HostReply::Result(Ok(())),
                HostQuery::WorldCustomDataSet {
                    level: 0,
                    namespace,
                    key,
                    ..
                } => {
                    log.push(format!("nbt_set:{namespace}:{key}"));
                    HostReply::Unit
                }
                HostQuery::WorldCustomDataHas { level: 0, .. } => HostReply::Bool(true),
                HostQuery::WorldCustomDataGet { level: 0, .. } => {
                    HostReply::CustomData(Some(Box::new(StoredNbtTree {
                        root: 0,
                        tags: vec![StoredNbtTag::Int(42)],
                    })))
                }
                HostQuery::WorldCustomDataRemove { level: 0, .. } => HostReply::Unit,
                HostQuery::WorldBorderGet(0) => HostReply::Border(Box::new(BorderSnapshot {
                    center_x: 10.0,
                    center_z: -20.0,
                    size: 500.0,
                    target_size: 1000.0,
                    target_speed: 200,
                    warning_distance: 12,
                    warning_time: 300,
                    damage_buffer: 4.5,
                    damage_amount: 0.5,
                })),
                HostQuery::WorldBorderSetCenter { level: 0, x, z } => {
                    log.push(format!("border_center:{x},{z}"));
                    HostReply::Unit
                }
                HostQuery::WorldBorderSetSize {
                    level: 0,
                    size,
                    ticks,
                } => {
                    log.push(format!("border_size:{size}:{ticks}"));
                    HostReply::Unit
                }
                HostQuery::WorldBorderSetWarningTime { level: 0, ticks } => {
                    log.push(format!("border_warn_time:{ticks}"));
                    HostReply::Unit
                }
                HostQuery::WorldBorderSetWarningDistance { level: 0, distance } => {
                    log.push(format!("border_warn_dist:{distance}"));
                    HostReply::Unit
                }
                HostQuery::WorldBorderSetDamageBuffer { level: 0, buffer } => {
                    log.push(format!("border_buf:{buffer}"));
                    HostReply::Unit
                }
                HostQuery::WorldBorderSetDamageAmount { level: 0, damage } => {
                    log.push(format!("border_dmg:{damage}"));
                    HostReply::Unit
                }
                HostQuery::WorldBorderContains { level: 0, x, z } => {
                    HostReply::Bool(x.abs() <= 250.0 && z.abs() <= 250.0)
                }
                HostQuery::WorldBorderReset(0) => {
                    log.push("border_reset".to_owned());
                    HostReply::Unit
                }
                _ => HostReply::Unavailable,
            }
        });

        let mut state = test_state(Some(bridge));
        let world_res = state.push_world(WorldHandle {
            level_index: 0,
            name: "minecraft:overworld".to_owned(),
        });
        let borrow: Resource<World> = Resource::new_borrow(world_res.rep());

        assert_eq!(
            HostWorld::get_dimension(&mut state, Resource::new_borrow(borrow.rep()))
                .expect("dimension"),
            "minecraft:overworld"
        );
        assert_eq!(
            HostWorld::get_sea_level(&mut state, Resource::new_borrow(borrow.rep()))
                .expect("sea level"),
            63
        );
        assert_eq!(
            HostWorld::get_min_y(&mut state, Resource::new_borrow(borrow.rep())).expect("min y"),
            -64
        );
        assert_eq!(
            HostWorld::get_biome(
                &mut state,
                Resource::new_borrow(borrow.rep()),
                BlockPos { x: 0, y: 64, z: 0 }
            )
            .expect("biome"),
            Biome::SulfurCaves
        );
        assert_eq!(
            HostWorld::get_sky_light(
                &mut state,
                Resource::new_borrow(borrow.rep()),
                BlockPos { x: 0, y: 64, z: 0 }
            )
            .expect("sky light"),
            15
        );
        assert_eq!(
            HostWorld::get_block_light(
                &mut state,
                Resource::new_borrow(borrow.rep()),
                BlockPos { x: 0, y: 64, z: 0 }
            )
            .expect("block light"),
            7
        );
        let keep_inventory = HostWorld::get_game_rule(
            &mut state,
            Resource::new_borrow(borrow.rep()),
            GameRule::KeepInventory,
        )
        .expect("gamerule");
        assert!(matches!(keep_inventory, GameRuleValue::Bool(true)));
        assert!(
            HostWorld::set_game_rule(
                &mut state,
                Resource::new_borrow(borrow.rep()),
                GameRule::RandomTickSpeed,
                GameRuleValue::Int(-1)
            )
            .is_err()
        );
        HostWorld::set_game_rule(
            &mut state,
            Resource::new_borrow(borrow.rep()),
            GameRule::RandomTickSpeed,
            GameRuleValue::Int(5),
        )
        .expect("valid random_tick_speed");

        let flags = BlockFlags::NOTIFY_NEIGHBORS | BlockFlags::SKIP_DROPS;
        assert!(
            HostWorld::set_block_by_name(
                &mut state,
                Resource::new_borrow(borrow.rep()),
                BlockPos { x: 1, y: 64, z: 2 },
                "stone".to_owned(),
                flags
            )
            .expect("set stone")
        );
        assert!(
            !HostWorld::set_block_by_name(
                &mut state,
                Resource::new_borrow(borrow.rep()),
                BlockPos { x: 1, y: 64, z: 2 },
                "does_not_exist".to_owned(),
                flags
            )
            .expect("unknown block returns false")
        );

        let text = state.push_text(PluginText::plain("hi".to_owned()));
        HostWorld::broadcast_system_message(
            &mut state,
            Resource::new_borrow(borrow.rep()),
            text,
            true,
        )
        .expect("broadcast");

        let border_res =
            HostWorld::get_world_border(&mut state, Resource::new_borrow(borrow.rep()))
                .expect("border handle");
        assert_eq!(
            HostWorldBorder::get_warning_delay(&mut state, Resource::new_borrow(border_res.rep()))
                .expect("warning delay seconds"),
            15
        );
        HostWorldBorder::set_warning_delay(&mut state, Resource::new_borrow(border_res.rep()), 10)
            .expect("set warning delay");
        HostWorldBorder::set_size_transition(
            &mut state,
            Resource::new_borrow(border_res.rep()),
            200.0,
            5,
        )
        .expect("set size transition");
        assert!(
            HostWorldBorder::contains_pos(
                &mut state,
                Resource::new_borrow(border_res.rep()),
                (100.0, 64.0, -100.0)
            )
            .expect("contains pos")
        );
        HostWorldBorder::drop(&mut state, border_res).expect("drop border");
        HostWorld::drop(&mut state, world_res).expect("drop world");

        let log = recorded.lock().expect("lock recorded queries");
        let expected_flags = blocks::UPDATE_NEIGHBORS | blocks::UPDATE_SUPPRESS_DROPS;
        assert!(
            log.iter()
                .any(|entry| entry.ends_with(&format!(":{expected_flags}")))
        );
        assert!(log.iter().any(|entry| entry == "border_warn_time:200"));
        assert!(log.iter().any(|entry| entry == "border_size:200:100"));
        assert!(log.iter().any(|entry| entry == "broadcast:true"));
    }
}
