#![forbid(unsafe_code)]
#![deny(clippy::all)]

use std::collections::{HashMap, HashSet};
use std::path::{Path, PathBuf};
use std::sync::{Arc, Mutex, mpsc};
use std::thread;

use calcite_items::ItemStack;
use calcite_nbt::Tag;

use crate::messages::ConnectionId;
use crate::plugin::bindings::generated::pumpkin::plugin::command::SuggestionRequest;
use crate::plugin::bindings::generated::pumpkin::plugin::event::EventType;
use crate::plugin::dynamic_event::PluginEvent;
use crate::plugin::state::{
    HostAction, InventoryTarget, OpSnapshot, PlayerSnapshot, PluginCommandArgValue,
    ScoreboardTarget, SenderSnapshot, ServerSnapshot, StoredNbtTree,
};
use crate::plugin::{PluginCommandError, PluginHost, PluginInfo, PluginSuggestionResult};

const PLUGIN_WORKER_STACK: usize = 16 * 1024 * 1024;

type QueryFn = dyn Fn(HostQuery) -> HostReply + Send + Sync;
type WorkerQueryTx = mpsc::Sender<WorkerMessage>;

#[derive(Clone)]
pub struct HostBridge {
    handler: Arc<QueryFn>,
}

impl HostBridge {
    pub fn from_fn<F>(handler: F) -> Self
    where
        F: Fn(HostQuery) -> HostReply + Send + Sync + 'static,
    {
        Self {
            handler: Arc::new(handler),
        }
    }

    pub fn query(&self, query: HostQuery) -> HostReply {
        (self.handler)(query)
    }
}

#[derive(Debug, Clone)]
pub struct ServerSummary {
    pub player_count: u32,
    pub difficulty: u8,
    pub whitelist: bool,
}

#[derive(Debug, Clone)]
pub struct ServerTickInfoWire {
    pub tick_rate: f32,
    pub is_frozen: bool,
    pub is_sprinting: bool,
    pub is_stepping: bool,
    pub average_tick_time: f64,
    pub tick_count: i32,
    pub tick_times_nanos: Vec<i64>,
}

#[derive(Debug, Clone)]
pub struct ServerExtendedInfo {
    pub difficulty_locked: bool,
    pub spawn_protection_radius: u32,
    pub port: u16,
    pub java_ip: String,
    pub pvp_enabled: bool,
    pub whitelist_enforced: bool,
    pub op_permission_level: u8,
    pub idle_timeout: i32,
    pub default_gamemode: u8,
}

#[derive(Debug, Clone)]
pub struct WorldSnapshot {
    pub level_index: usize,
    pub name: String,
    pub dimension: String,
    pub sea_level: i32,
    pub min_y: i32,
}

#[derive(Debug, Clone, Copy)]
pub struct SpawnLocationSnapshot {
    pub x: i32,
    pub y: i32,
    pub z: i32,
    pub yaw: f32,
    pub pitch: f32,
}

#[derive(Debug, Clone, Copy)]
pub struct BorderSnapshot {
    pub center_x: f64,
    pub center_z: f64,
    pub size: f64,
    pub target_size: f64,
    pub target_speed: i64,
    pub warning_distance: i32,
    pub warning_time: i32,
    pub damage_buffer: f64,
    pub damage_amount: f64,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum GameRuleQueryValue {
    Bool(bool),
    Int(i32),
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum TitleKind {
    Title,
    Subtitle,
    ActionBar,
}

#[derive(Debug, Clone, Copy)]
pub enum ExpOp {
    SetLevel(i32),
    SetProgress(f32),
    SetPoints(i32),
    AddLevels(i32),
    AddPoints(i32),
}

#[derive(Debug, Clone, Default)]
pub struct AbilitiesUpdate {
    pub invulnerable: Option<bool>,
    pub flying: Option<bool>,
    pub allow_flying: Option<bool>,
    pub creative: Option<bool>,
    pub allow_modify_world: Option<bool>,
    pub fly_speed: Option<f32>,
    pub walk_speed: Option<f32>,
}

#[derive(Debug, Clone)]
pub struct BanPlayerRequest {
    pub name: String,
    pub uuid: u128,
    pub reason: Option<Tag>,
    pub source: Option<String>,
    pub expires_at_utc: Option<String>,
    pub duration_seconds: Option<u64>,
    pub kick_if_online: bool,
    pub log_to_console: bool,
}

#[derive(Debug, Clone)]
pub struct BanIpRequest {
    pub ip: String,
    pub reason: Option<Tag>,
    pub source: Option<String>,
    pub expires_at_utc: Option<String>,
    pub duration_seconds: Option<u64>,
    pub kick_matching_players: bool,
    pub log_to_console: bool,
}

#[derive(Debug, Clone)]
pub struct BannedPlayerRecord {
    pub uuid: u128,
    pub name: String,
    pub created: String,
    pub source: String,
    pub expires: Option<String>,
    pub reason: String,
}

#[derive(Debug, Clone)]
pub struct BannedIpRecord {
    pub ip: String,
    pub created: String,
    pub source: String,
    pub expires: Option<String>,
    pub reason: String,
}

#[derive(Debug, Clone)]
pub struct WhitelistEntryRecord {
    pub uuid: u128,
    pub name: String,
}

#[derive(Debug, Clone)]
pub struct LivePlayerState {
    pub snapshot: PlayerSnapshot,
    pub position: (f64, f64, f64),
    pub yaw: f32,
    pub pitch: f32,
    pub level_index: usize,
    pub world_name: String,
    pub game_mode: u8,
    pub locale: String,
    pub ping: u32,
    pub ip: String,
    pub tab_list_name: Option<Tag>,
    pub team: Option<String>,
    pub selected_slot: u8,
    pub health: f32,
    pub max_health: f32,
    pub food_level: u8,
    pub saturation: f32,
    pub exhaustion: f32,
    pub absorption: f32,
    pub freeze_ticks: i32,
    pub exp_level: i32,
    pub exp_progress: f32,
    pub exp_points: i32,
    pub invulnerable: bool,
    pub flying: bool,
    pub allow_flying: bool,
    pub creative: bool,
    pub allow_modify_world: bool,
    pub fly_speed: f32,
    pub walk_speed: f32,
    pub brand: String,
    pub view_distance: u8,
    pub chat_mode: i32,
    pub chat_colors: bool,
    pub skin_parts: u8,
    pub main_hand: i32,
    pub text_filtering: bool,
    pub server_listing: bool,
    pub entity_id: u32,
    pub camera_entity_id: u32,
    pub head_yaw: f32,
    pub eye_height: f32,
    pub width: f32,
    pub height: f32,
    pub sneaking: bool,
    pub sprinting: bool,
    pub swimming: bool,
    pub invisible: bool,
    pub on_ground: bool,
    pub sleeping: bool,
    pub port: u16,
    pub last_death: Option<(String, [i32; 3])>,
    pub respawn_full: Option<(String, [i32; 3], f32, f32)>,
    pub exp_to_level: i32,
}

#[derive(Debug, Clone)]
pub enum ScoreboardNumberFormatWire {
    Blank,
    Fixed(Tag),
}

#[derive(Debug, Clone)]
pub struct ScoreboardTeamSettingsWire {
    pub display_name: Tag,
    pub friendly_fire: bool,
    pub see_friendly_invisibles: bool,
    pub nametag_visibility: i32,
    pub collision_rule: i32,
    pub color: i32,
    pub prefix: Tag,
    pub suffix: Tag,
}

#[derive(Debug, Clone)]
pub struct BossBarSnapshot {
    pub title: Tag,
    pub health: f32,
    pub color: i32,
    pub division: i32,
    pub darken_sky: bool,
    pub dragon_bar: bool,
    pub create_fog: bool,
}

#[derive(Debug, Clone)]
pub struct SoundRequest {
    pub sound_name: String,
    pub is_custom: bool,
    pub category: i32,
    pub pos: Option<[f64; 3]>,
    pub volume: f32,
    pub pitch: f32,
}

#[derive(Debug, Clone)]
pub struct ParticleRequest {
    pub particle_name: String,
    pub pos: [f64; 3],
    pub offset: [f32; 3],
    pub max_speed: f32,
    pub count: i32,
}

#[derive(Debug, Clone)]
pub struct StatusEffectWire {
    pub effect_name: String,
    pub duration: u32,
    pub amplifier: u8,
    pub ambient: bool,
    pub show_particles: bool,
    pub show_icon: bool,
}

#[derive(Debug, Clone)]
pub struct ServerLinkWire {
    pub known_id: Option<i32>,
    pub custom_label: Option<Tag>,
    pub url: String,
}

#[derive(Debug, Clone)]
pub struct ResourcePackRequest {
    pub id: u128,
    pub url: String,
    pub hash: String,
    pub required: bool,
    pub prompt: Option<Tag>,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum PlayerEquipSlot {
    MainHand,
    OffHand,
    Helmet,
    Chestplate,
    Leggings,
    Boots,
}

#[derive(Debug, Clone)]
pub struct GuiSnapshot {
    pub screen_id: u8,
    pub title: Tag,
    pub size: u32,
    pub allow_grab: bool,
    pub allow_put: bool,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum EntityTarget {
    Player(ConnectionId),
    Entity { level_index: usize, entity_id: i32 },
}

#[derive(Debug, Clone)]
pub struct AttributeModifierWire {
    pub id: String,
    pub amount: f64,
    pub operation: u8,
}

#[derive(Debug, Clone)]
pub struct AttributeWire {
    pub value: f64,
    pub base: f64,
    pub modifiers: Vec<AttributeModifierWire>,
}

#[derive(Debug, Clone)]
pub struct EntitySnapshot {
    pub entity_id: i32,
    pub uuid: u128,
    pub entity_type: String,
    pub level_index: usize,
    pub world_name: String,
    pub position: [f64; 3],
    pub velocity: [f64; 3],
    pub yaw: f32,
    pub pitch: f32,
    pub head_yaw: f32,
    pub eye_height: f32,
    pub width: f32,
    pub height: f32,
    pub on_ground: bool,
    pub sneaking: bool,
    pub sprinting: bool,
    pub swimming: bool,
    pub glowing: bool,
    pub invisible: bool,
    pub fall_flying: bool,
    pub silent: bool,
    pub no_gravity: bool,
    pub invulnerable: bool,
    pub on_fire: bool,
    pub has_visual_fire: bool,
    pub fire_ticks: i32,
    pub air: i32,
    pub max_air: i32,
    pub fall_distance: f32,
    pub portal_cooldown: u32,
    pub ticks_lived: i32,
    pub pose: i32,
    pub name: String,
    pub custom_name: Option<Tag>,
    pub custom_name_visible: bool,
    pub vehicle: Option<Box<EntitySnapshot>>,
    pub passengers: Vec<EntitySnapshot>,
    pub in_water: bool,
    pub in_lava: bool,
    pub is_living: bool,
    pub is_mob: bool,
    pub player_snapshot: Option<PlayerSnapshot>,
}

#[derive(Debug, Clone)]
pub struct LivingSnapshot {
    pub health: f32,
    pub max_health: f32,
    pub is_dead: bool,
    pub absorption: f32,
    pub age: i32,
}

#[derive(Debug, Clone)]
pub enum MobDataWire {
    Sheep {
        color: u8,
        is_sheared: bool,
    },
    Wolf {
        is_tamed: bool,
        owner: Option<u128>,
        is_sitting: bool,
        collar_color: u8,
        is_angry: bool,
        is_begging: bool,
    },
    Cat {
        is_tamed: bool,
        owner: Option<u128>,
        is_sitting: bool,
        collar_color: u8,
    },
    Villager {
        profession: u8,
        level: u8,
        experience: u32,
    },
    Creeper {
        is_powered: bool,
        fuse: i32,
        is_ignited: bool,
        explosion_radius: u8,
    },
    Slime {
        size: i32,
    },
    Enderman {
        carried_block_state: Option<u16>,
        is_screaming: bool,
        is_staring: bool,
    },
    IronGolem {
        is_player_created: bool,
    },
    Fox {
        is_sitting: bool,
        is_sleeping: bool,
        is_crouching: bool,
    },
    Ageable {
        is_baby: bool,
        age: i32,
        in_love_ticks: i32,
    },
    Zombie {
        is_baby: bool,
        can_break_doors: bool,
    },
    Shulker {
        attached_face: u8,
        peek_amount: u8,
        color: Option<u8>,
    },
    Generic,
}

#[derive(Debug, Clone)]
pub struct MobSnapshot {
    pub ai_disabled: bool,
    pub target: Option<Box<EntitySnapshot>>,
    pub is_navigating: bool,
    pub has_reached_destination: bool,
    pub freeze_ticks: i32,
    pub data: MobDataWire,
}

#[derive(Debug, Clone, Copy)]
pub enum BuiltinAiGoalWire {
    Swim,
    WanderAround(f32),
    MeleeAttack(f32),
    LookAtPlayer(f32),
    LookAround,
    EscapeDanger(f32),
    AvoidEntity(f32),
    BlazeAttack,
    CreeperIgnite,
    EatGrass,
    ZombieAttack(f32),
}

#[derive(Debug, Clone)]
pub enum EntityMutation {
    Teleport {
        level_index: usize,
        pos: [f64; 3],
    },
    SetVelocity([f64; 3]),
    SetCustomName(Tag),
    SetCustomNameVisible(bool),
    SetInvulnerable(bool),
    SetFireTicks(i32),
    SetFallDistance(f32),
    SetTicksLived(i32),
    SetSneaking(bool),
    SetSprinting(bool),
    SetSwimming(bool),
    SetInvisible(bool),
    SetGlowing(bool),
    SetFallFlying(bool),
    SetSilent(bool),
    SetHasGravity(bool),
    SetRotation {
        yaw: f32,
        pitch: f32,
    },
    SetOnFire(bool),
    SetVisualFire(bool),
    SetPortalCooldown(u32),
    SetRemainingAir(i32),
    SetVehicle(Option<EntityTarget>),
    AddPassenger(EntityTarget),
    RemovePassenger(EntityTarget),
    EjectPassengers,
    Remove,
    SetCustomData {
        namespace: String,
        key: String,
        value: Box<StoredNbtTree>,
    },
    RemoveCustomData {
        namespace: String,
        key: String,
    },
    SetHealth(f32),
    SetMaxHealth(f32),
    Damage {
        amount: f32,
        damage_type: String,
    },
    SetAbsorption(f32),
    SetAttributeBase {
        attribute: String,
        value: f64,
    },
    AddAttributeModifier {
        attribute: String,
        modifier: AttributeModifierWire,
    },
    RemoveAttributeModifier {
        attribute: String,
        id: String,
    },
    ResetAttribute(String),
    ResetAllAttributes,
    SetEquipment {
        slot: u8,
        item: Option<Box<ItemStack>>,
    },
    ClearEquipment,
    SetAge(i32),
    SendSystemMessage(Tag),
    AddAiGoal {
        priority: u8,
        goal: BuiltinAiGoalWire,
    },
    ClearAiGoals,
    SetAiDisabled(bool),
    SetTarget(Option<EntityTarget>),
    NavigateToPos {
        pos: [f64; 3],
        speed: f64,
    },
    NavigateToEntity {
        target: EntityTarget,
        speed: f64,
    },
    StopNavigation,
    SetNavigationSpeed(f64),
    SetPathfindingMalus {
        node_type: u8,
        malus: f32,
    },
    LookAtPos([f64; 3]),
    LookAtEntity(EntityTarget),
    SetMobData(MobDataWire),
    SetFreezeTicks(i32),
}

#[derive(Debug, Clone, Copy)]
pub struct RaycastBlockHit {
    pub pos: [i32; 3],
    pub face: u8,
    pub hit_pos: [f64; 3],
}

#[derive(Debug, Clone)]
pub struct RaycastEntityHit {
    pub entity: EntitySnapshot,
    pub hit_pos: [f64; 3],
    pub distance: f64,
}

#[derive(Debug, Clone)]
pub struct SignTextWire {
    pub messages: Vec<String>,
    pub color: u8,
    pub has_glowing_text: bool,
}

#[derive(Debug, Clone)]
pub struct BlockEntitySnapshot {
    pub level_index: usize,
    pub pos: [i32; 3],
    pub kind: String,
    pub id: u32,
    pub is_dirty: bool,
    pub viewer_count: u32,
    pub command_block: Option<CommandBlockSnapshot>,
    pub sign: Option<SignSnapshot>,
    pub jukebox_playing: Option<bool>,
    pub spawner: Option<(i32, i32, i32)>,
    pub banner_custom_name: Option<String>,
    pub beacon: Option<(i32, i32, i32)>,
    pub bee_count: Option<u32>,
    pub bell: Option<(bool, i32)>,
    pub furnace: Option<FurnaceSnapshot>,
    pub brewing: Option<(i32, i32)>,
    pub bookshelf_last_slot: Option<i8>,
    pub comparator_output: Option<u8>,
    pub crafter: Option<(i32, bool)>,
    pub creaking_uuid: Option<String>,
    pub gateway: Option<(i64, bool)>,
    pub hopper_cooldown: Option<i32>,
    pub jigsaw: Option<JigsawSnapshot>,
    pub lectern_page: Option<u32>,
    pub piston: Option<(f32, bool, bool)>,
    pub sculk_warning_level: Option<i32>,
    pub skull_note_sound: Option<String>,
    pub structure: Option<StructureBlockSnapshot>,
}

#[derive(Debug, Clone)]
pub struct CommandBlockSnapshot {
    pub last_output: String,
    pub track_output: bool,
    pub success_count: u32,
    pub command: String,
    pub auto: bool,
    pub condition_met: bool,
    pub powered: bool,
}

#[derive(Debug, Clone)]
pub struct SignSnapshot {
    pub front: SignTextWire,
    pub back: SignTextWire,
    pub waxed: bool,
}

#[derive(Debug, Clone, Copy)]
pub struct FurnaceSnapshot {
    pub cooking_time_spent: u16,
    pub cooking_total_time: u16,
    pub lit_time_remaining: u16,
    pub lit_total_time: u16,
    pub is_burning: bool,
}

#[derive(Debug, Clone)]
pub struct JigsawSnapshot {
    pub name: String,
    pub target: String,
    pub pool: String,
    pub final_state: String,
    pub selection_priority: i32,
    pub placement_priority: i32,
}

#[derive(Debug, Clone)]
pub struct StructureBlockSnapshot {
    pub name: String,
    pub author: String,
    pub mode: String,
    pub integrity: f32,
    pub seed: i64,
}

#[derive(Debug, Clone, Copy)]
pub struct DisplayTransformWire {
    pub translation: [f32; 3],
    pub scale: [f32; 3],
    pub left_rotation: [f32; 4],
    pub right_rotation: [f32; 4],
}

#[derive(Debug, Clone)]
pub struct DisplayEntitySnapshot {
    pub transform: DisplayTransformWire,
    pub interpolation_duration: i32,
    pub interpolation_start: i32,
    pub teleport_duration: i32,
    pub billboard: u8,
    pub view_range: f32,
    pub shadow_radius: f32,
    pub shadow_strength: f32,
    pub display_width: f32,
    pub display_height: f32,
    pub glow_color_override: i32,
    pub brightness: i32,
    pub block_state_id: u16,
    pub item: Option<Box<ItemStack>>,
    pub item_display_mode: u8,
    pub text: Tag,
    pub line_width: i32,
    pub background: i32,
    pub text_opacity: i8,
    pub shadow: bool,
    pub see_through: bool,
    pub default_background: bool,
    pub alignment: u8,
    pub interaction_width: f32,
    pub interaction_height: f32,
    pub interaction_response: bool,
    pub last_attacker: Option<u128>,
    pub last_interaction: Option<u128>,
}

#[derive(Debug, Clone)]
pub enum DisplayMutation {
    Transformation(DisplayTransformWire),
    InterpolationDuration(i32),
    InterpolationStart(i32),
    TeleportDuration(i32),
    Billboard(u8),
    ViewRange(f32),
    ShadowRadius(f32),
    ShadowStrength(f32),
    DisplayWidth(f32),
    DisplayHeight(f32),
    GlowColorOverride(i32),
    Brightness(i32),
    BlockStateId(u16),
    Item(Option<Box<ItemStack>>),
    ItemDisplayMode(u8),
    Text(Tag),
    LineWidth(i32),
    Background(i32),
    TextOpacity(i8),
    Shadow(bool),
    SeeThrough(bool),
    DefaultBackground(bool),
    Alignment(u8),
    InteractionWidth(f32),
    InteractionHeight(f32),
    InteractionResponse(bool),
}

#[derive(Debug, Clone)]
pub enum BlockEntityMutation {
    ClearDirty,
    SetCustomData {
        namespace: String,
        key: String,
        value: Box<StoredNbtTree>,
    },
    RemoveCustomData {
        namespace: String,
        key: String,
    },
    SetSignText {
        front: bool,
        text: SignTextWire,
    },
    SetSignWaxed(bool),
    JukeboxStartPlaying(u64),
    JukeboxStopPlaying,
    SetMapId(i32),
    SetMapColors(Vec<u8>),
    SetMapPixel {
        x: u32,
        y: u32,
        color: u8,
    },
}

#[derive(Debug, Clone)]
pub enum HostQuery {
    GetServerSummary,
    GetAllPlayers,
    GetPlayerByName(String),
    GetPlayerByUuid(u128),
    GetAllWorlds,
    GetWorldByName(String),
    HasWorld(String),
    GetPlayersInWorld(usize),
    GetPlayerCountInWorld(usize),
    SaveAll,
    BroadcastSystemMessage(Tag),
    BroadcastTabList {
        header: Tag,
        footer: Tag,
    },
    IsOp(u128),
    GetOp(u128),
    GetPermissionLevel(u128),
    OpPlayer {
        name: String,
        uuid: u128,
        level: u8,
        bypasses_player_limit: bool,
    },
    DeopPlayer(u128),
    ListOps,
    IsPlayerBanned(u128),
    GetPlayerBan(u128),
    BanPlayer(Box<BanPlayerRequest>),
    UnbanPlayer(u128),
    ListPlayerBans,
    IsIpBanned(String),
    GetIpBan(String),
    BanIp(Box<BanIpRequest>),
    UnbanIp(String),
    ListIpBans,
    WhitelistIsEnabled,
    WhitelistSetEnabled(bool),
    IsWhitelisted(u128),
    WhitelistAdd {
        name: String,
        uuid: u128,
    },
    WhitelistRemove(u128),
    WhitelistList,
    WorldInfo(usize),
    WorldGetBlockStateId {
        level: usize,
        pos: [i32; 3],
    },
    WorldSetBlockState {
        level: usize,
        pos: [i32; 3],
        state_id: u16,
        flags: u32,
    },
    WorldGetTimeOfDay(usize),
    WorldSetTimeOfDay {
        level: usize,
        time: u64,
    },
    WorldGetAge,
    WorldGetSpawnLocation(usize),
    WorldGetHeight {
        level: usize,
        x: i32,
        z: i32,
        motion_blocking: bool,
    },
    WorldIsRaining(usize),
    WorldSetRaining {
        level: usize,
        raining: bool,
    },
    WorldIsThundering(usize),
    WorldSetThundering {
        level: usize,
        thundering: bool,
    },
    WorldBroadcastSystemMessage {
        level: usize,
        message: Tag,
        overlay: bool,
    },
    WorldGetLight {
        level: usize,
        pos: [i32; 3],
        sky: bool,
    },
    WorldSetLight {
        level: usize,
        pos: [i32; 3],
        sky: bool,
        value: u8,
    },
    WorldGetBiomeName {
        level: usize,
        pos: [i32; 3],
    },
    WorldGetChunk {
        level: usize,
        x: i32,
        z: i32,
    },
    ChunkGetBlockStateId {
        level: usize,
        x: i32,
        z: i32,
        pos: [i32; 3],
    },
    ChunkSetBlockState {
        level: usize,
        x: i32,
        z: i32,
        pos: [i32; 3],
        state_id: u16,
    },
    ChunkGetBiomeName {
        level: usize,
        x: i32,
        z: i32,
        pos: [i32; 3],
    },
    ChunkGetTopBlockY {
        level: usize,
        x: i32,
        z: i32,
        local_x: i32,
        local_z: i32,
    },
    ChunkGetLight {
        level: usize,
        x: i32,
        z: i32,
        pos: [i32; 3],
        sky: bool,
    },
    WorldGetGameRule(String),
    WorldSetGameRule {
        name: String,
        value: GameRuleQueryValue,
    },
    WorldSave(usize),
    WorldCustomDataGet {
        level: usize,
        namespace: String,
        key: String,
    },
    WorldCustomDataSet {
        level: usize,
        namespace: String,
        key: String,
        value: Box<StoredNbtTree>,
    },
    WorldCustomDataRemove {
        level: usize,
        namespace: String,
        key: String,
    },
    WorldCustomDataHas {
        level: usize,
        namespace: String,
        key: String,
    },
    WorldBorderGet(usize),
    WorldBorderSetCenter {
        level: usize,
        x: f64,
        z: f64,
    },
    WorldBorderSetSize {
        level: usize,
        size: f64,
        ticks: i64,
    },
    WorldBorderSetWarningDistance {
        level: usize,
        distance: i32,
    },
    WorldBorderSetWarningTime {
        level: usize,
        ticks: i32,
    },
    WorldBorderSetDamageBuffer {
        level: usize,
        buffer: f64,
    },
    WorldBorderSetDamageAmount {
        level: usize,
        damage: f64,
    },
    WorldBorderContains {
        level: usize,
        x: f64,
        z: f64,
    },
    WorldBorderReset(usize),
    PlayerGetState(ConnectionId),
    PlayerSetGameMode {
        conn_id: ConnectionId,
        mode: u8,
    },
    PlayerSetPermissionLevel {
        conn_id: ConnectionId,
        level: u8,
    },
    PlayerSetPermission {
        conn_id: ConnectionId,
        node: String,
        value: Option<bool>,
    },
    PlayerGetPermissionOverride {
        conn_id: ConnectionId,
        node: String,
    },
    PlayerSetDisplayName {
        conn_id: ConnectionId,
        name: Tag,
    },
    PlayerSetTabListName {
        conn_id: ConnectionId,
        name: Option<Tag>,
    },
    PlayerSendSystemMessage {
        conn_id: ConnectionId,
        message: Tag,
        overlay: bool,
    },
    PlayerSetTabListHeaderFooter {
        conn_id: ConnectionId,
        header: Tag,
        footer: Tag,
    },
    PlayerShowTitle {
        conn_id: ConnectionId,
        kind: TitleKind,
        text: Tag,
    },
    PlayerSendTitleAnimation {
        conn_id: ConnectionId,
        fade_in: i32,
        stay: i32,
        fade_out: i32,
    },
    PlayerSendBlockChange {
        conn_id: ConnectionId,
        pos: [i32; 3],
        state_id: Option<u16>,
    },
    PlayerSendHurtAnimation {
        conn_id: ConnectionId,
        yaw: f32,
    },
    PlayerTeleport {
        conn_id: ConnectionId,
        level: usize,
        pos: [f64; 3],
        yaw: Option<f32>,
        pitch: Option<f32>,
    },
    PlayerKick {
        conn_id: ConnectionId,
        reason: Tag,
        log_to_console: bool,
    },
    PlayerSetHealth {
        conn_id: ConnectionId,
        health: f32,
    },
    PlayerSetMaxHealth {
        conn_id: ConnectionId,
        max_health: f32,
    },
    PlayerHeal {
        conn_id: ConnectionId,
        amount: f32,
    },
    PlayerDamage {
        conn_id: ConnectionId,
        amount: f32,
        damage_type: String,
    },
    PlayerKill(ConnectionId),
    PlayerSetFood {
        conn_id: ConnectionId,
        level: Option<i32>,
        saturation: Option<f32>,
        exhaustion: Option<f32>,
    },
    PlayerSetAbsorption {
        conn_id: ConnectionId,
        amount: f32,
    },
    PlayerSetFreezeTicks {
        conn_id: ConnectionId,
        ticks: i32,
    },
    PlayerModifyExp {
        conn_id: ConnectionId,
        op: ExpOp,
    },
    PlayerSetAbilities {
        conn_id: ConnectionId,
        update: Box<AbilitiesUpdate>,
    },
    ScoreboardAddObjective {
        target: ScoreboardTarget,
        name: String,
        display_name: Tag,
        render_type: i32,
        number_format: Option<ScoreboardNumberFormatWire>,
    },
    ScoreboardUpdateObjective {
        target: ScoreboardTarget,
        name: String,
        display_name: Tag,
        render_type: i32,
        number_format: Option<ScoreboardNumberFormatWire>,
    },
    ScoreboardRemoveObjective {
        target: ScoreboardTarget,
        name: String,
    },
    ScoreboardSetDisplaySlot {
        target: ScoreboardTarget,
        slot: usize,
        objective: Option<String>,
    },
    ScoreboardUpdateScore {
        target: ScoreboardTarget,
        entity: String,
        objective: String,
        value: i32,
        number_format: Option<ScoreboardNumberFormatWire>,
    },
    ScoreboardAddScore {
        target: ScoreboardTarget,
        entity: String,
        objective: String,
        delta: i32,
    },
    ScoreboardRemoveScore {
        target: ScoreboardTarget,
        entity: String,
        objective: String,
    },
    ScoreboardResetEntityScores {
        target: ScoreboardTarget,
        entity: String,
    },
    ScoreboardCreateTeam {
        target: ScoreboardTarget,
        name: String,
        settings: Box<ScoreboardTeamSettingsWire>,
    },
    ScoreboardRemoveTeam {
        target: ScoreboardTarget,
        name: String,
    },
    ScoreboardUpdateTeam {
        target: ScoreboardTarget,
        name: String,
        settings: Box<ScoreboardTeamSettingsWire>,
    },
    ScoreboardAddPlayerToTeam {
        target: ScoreboardTarget,
        team: String,
        player: String,
    },
    ScoreboardRemovePlayerFromTeam {
        target: ScoreboardTarget,
        team: String,
        player: String,
    },
    ScoreboardClearTeamPlayers {
        target: ScoreboardTarget,
        team: String,
    },
    ScoreboardGetTeams(ScoreboardTarget),
    ScoreboardGetTeam {
        target: ScoreboardTarget,
        name: String,
    },
    ScoreboardGetTeamPlayers {
        target: ScoreboardTarget,
        team: String,
    },
    ScoreboardGetPlayerTeam {
        target: ScoreboardTarget,
        player: String,
    },
    PlayerResetScoreboard(ConnectionId),
    BossBarCreate {
        id: u128,
        title: Tag,
        color: i32,
        division: i32,
    },
    BossBarGet(u128),
    BossBarSetTitle {
        id: u128,
        title: Tag,
    },
    BossBarSetHealth {
        id: u128,
        health: f32,
    },
    BossBarSetColor {
        id: u128,
        color: i32,
    },
    BossBarSetDivision {
        id: u128,
        division: i32,
    },
    BossBarSetMetadata {
        id: u128,
        darken_sky: bool,
        dragon_bar: bool,
        create_fog: bool,
    },
    BossBarAddPlayer {
        id: u128,
        conn_id: ConnectionId,
    },
    BossBarRemovePlayer {
        id: u128,
        conn_id: ConnectionId,
    },
    BossBarGetPlayers(u128),
    BossBarRemoveAll(u128),
    WorldPlaySound {
        level: usize,
        request: Box<SoundRequest>,
    },
    WorldSpawnParticle {
        level: usize,
        request: Box<ParticleRequest>,
    },
    WorldCreateExplosion {
        level: usize,
        pos: [f64; 3],
        power: f32,
        create_fire: bool,
        interaction: u8,
    },
    WorldStrikeLightning {
        level: usize,
        pos: [f64; 3],
        effect_only: bool,
    },
    ServerSetServerLinks(Vec<ServerLinkWire>),
    PlayerSetServerLinks {
        conn_id: ConnectionId,
        links: Vec<ServerLinkWire>,
    },
    PlayerPlaySound {
        conn_id: ConnectionId,
        request: Box<SoundRequest>,
    },
    PlayerStopSound {
        conn_id: ConnectionId,
        sound_name: Option<String>,
        category: Option<i32>,
    },
    PlayerSpawnParticles {
        conn_id: ConnectionId,
        request: Box<ParticleRequest>,
    },
    PlayerRespawn(ConnectionId),
    PlayerSetVelocity {
        conn_id: ConnectionId,
        velocity: [f64; 3],
    },
    PlayerApplyKnockback {
        conn_id: ConnectionId,
        strength: f64,
        x: f64,
        z: f64,
    },
    PlayerAddEffect {
        conn_id: ConnectionId,
        effect: StatusEffectWire,
    },
    PlayerRemoveEffect {
        conn_id: ConnectionId,
        effect_name: String,
    },
    PlayerClearEffects(ConnectionId),
    PlayerHasEffect {
        conn_id: ConnectionId,
        effect_name: String,
    },
    PlayerGetEffect {
        conn_id: ConnectionId,
        effect_name: String,
    },
    PlayerGetActiveEffects(ConnectionId),
    PlayerHidePlayer {
        viewer: ConnectionId,
        target: ConnectionId,
    },
    PlayerShowPlayer {
        viewer: ConnectionId,
        target: ConnectionId,
    },
    PlayerCanSee {
        viewer: ConnectionId,
        target: ConnectionId,
    },
    PlayerSetTime {
        conn_id: ConnectionId,
        time: u64,
        relative: bool,
    },
    PlayerResetTime(ConnectionId),
    PlayerGetTime(ConnectionId),
    PlayerSetWeather {
        conn_id: ConnectionId,
        rain: bool,
    },
    PlayerResetWeather(ConnectionId),
    PlayerGetWeather(ConnectionId),
    PlayerSetCompassTarget {
        conn_id: ConnectionId,
        pos: [f64; 3],
    },
    PlayerGetCompassTarget(ConnectionId),
    PlayerSetRespawnLocation {
        conn_id: ConnectionId,
        pos: [f64; 3],
    },
    PlayerGetRespawnLocation(ConnectionId),
    PlayerSetTabListLatency {
        conn_id: ConnectionId,
        latency: i32,
    },
    PlayerSetTabListListed {
        conn_id: ConnectionId,
        listed: bool,
    },
    PlayerSetTabListOrder {
        conn_id: ConnectionId,
        order: i32,
    },
    PlayerSendResourcePack {
        conn_id: ConnectionId,
        pack: Box<ResourcePackRequest>,
    },
    PlayerRemoveResourcePack {
        conn_id: ConnectionId,
        id: u128,
    },
    PlayerClearResourcePacks(ConnectionId),
    PlayerSendGameEvent {
        conn_id: ConnectionId,
        event: u8,
        value: f32,
    },
    PlayerSendEntityStatus {
        conn_id: ConnectionId,
        entity_id: i32,
        status: u8,
    },
    InventorySize(InventoryTarget),
    InventoryIsEmpty(InventoryTarget),
    InventoryGetItem {
        target: InventoryTarget,
        slot: u32,
    },
    InventorySetItem {
        target: InventoryTarget,
        slot: u32,
        item: Option<Box<ItemStack>>,
    },
    InventoryRemoveItem {
        target: InventoryTarget,
        slot: u32,
    },
    InventoryClear(InventoryTarget),
    InventoryGetAll(InventoryTarget),
    InventorySetAll {
        target: InventoryTarget,
        items: Vec<Option<ItemStack>>,
    },
    InventoryCountItem {
        target: InventoryTarget,
        item_id: String,
    },
    InventoryContainsItem {
        target: InventoryTarget,
        item_id: String,
    },
    PlayerGetEquip {
        conn_id: ConnectionId,
        slot: PlayerEquipSlot,
    },
    PlayerSetEquip {
        conn_id: ConnectionId,
        slot: PlayerEquipSlot,
        item: Option<Box<ItemStack>>,
    },
    PlayerSetSelectedSlot {
        conn_id: ConnectionId,
        slot: u8,
    },
    PlayerClearArmor(ConnectionId),
    PlayerClearAllInventory(ConnectionId),
    PlayerOpenEnderChest(ConnectionId),
    GuiCreate {
        screen_id: u8,
        title: Tag,
    },
    GuiGet(u64),
    GuiSetAllowGrab {
        gui_id: u64,
        allow: bool,
    },
    GuiSetAllowPut {
        gui_id: u64,
        allow: bool,
    },
    PlayerOpenGui {
        conn_id: ConnectionId,
        gui_id: u64,
    },
    PlayerSendCustomPayload {
        conn_id: ConnectionId,
        channel: String,
        data: Vec<u8>,
    },
    PlayerSendRawPacket {
        conn_id: ConnectionId,
        bytes: Vec<u8>,
    },
    SpawnEntity {
        level: usize,
        entity_type: String,
        pos: [f64; 3],
    },
    WorldGetEntities(usize),
    GetEntity(EntityTarget),
    EntityGetNearby {
        target: EntityTarget,
        half_extents: [f64; 3],
    },
    EntityGetCustomData {
        target: EntityTarget,
        namespace: String,
        key: String,
    },
    EntityHasCustomData {
        target: EntityTarget,
        namespace: String,
        key: String,
    },
    MutateEntity {
        target: EntityTarget,
        mutation: Box<EntityMutation>,
    },
    GetLiving(EntityTarget),
    LivingGetAttribute {
        target: EntityTarget,
        attribute: String,
    },
    LivingGetEquipment {
        target: EntityTarget,
        slot: u8,
    },
    GetMob(EntityTarget),
    MobCanReach {
        target: EntityTarget,
        pos: [f64; 3],
        max_distance: f32,
    },
    MobGetPathfindingMalus {
        target: EntityTarget,
        node_type: u8,
    },
    RaycastBlock {
        level: usize,
        start: [f64; 3],
        end: [f64; 3],
        include_fluids: bool,
    },
    RaycastEntities {
        level: usize,
        start: [f64; 3],
        end: [f64; 3],
        exclude_entity_id: Option<i32>,
    },
    EntityRaycastBlock {
        target: EntityTarget,
        max_distance: f64,
        include_fluids: bool,
    },
    EntityRaycastEntity {
        target: EntityTarget,
        max_distance: f64,
    },
    GetBlockEntity {
        level: usize,
        pos: [i32; 3],
    },
    GetBlockEntityNbt {
        level: usize,
        pos: [i32; 3],
    },
    SetBlockEntityNbt {
        level: usize,
        pos: [i32; 3],
        nbt: Vec<u8>,
    },
    BlockEntityGetCustomData {
        level: usize,
        pos: [i32; 3],
        namespace: String,
        key: String,
    },
    BlockEntityHasCustomData {
        level: usize,
        pos: [i32; 3],
        namespace: String,
        key: String,
    },
    BlockEntityMapGet {
        level: usize,
        pos: [i32; 3],
    },
    MutateBlockEntity {
        level: usize,
        pos: [i32; 3],
        mutation: Box<BlockEntityMutation>,
    },
    GetDisplayEntity(EntityTarget),
    MutateDisplayEntity {
        target: EntityTarget,
        mutation: Box<DisplayMutation>,
    },
    PlayerSetCamera {
        conn_id: ConnectionId,
        target: Option<EntityTarget>,
    },
    PlayerSetCameraEntityId {
        conn_id: ConnectionId,
        entity_id: i32,
    },
    PlayerOpenBook {
        conn_id: ConnectionId,
        hand: i32,
    },
    PlayerOpenSignEditor {
        conn_id: ConnectionId,
        pos: [i32; 3],
        is_front_text: bool,
    },
    PlayerSetMovementLocked {
        conn_id: ConnectionId,
        locked: bool,
    },
    PlayerIsMovementLocked(ConnectionId),
    PlayerTransfer {
        conn_id: ConnectionId,
        host: String,
        port: u16,
    },
    PlayerStartCooldown {
        conn_id: ConnectionId,
        group: String,
        ticks: i32,
    },
    PlayerGetCooldown {
        conn_id: ConnectionId,
        group: String,
    },
    PlayerSetItemCooldown {
        conn_id: ConnectionId,
        item_id: String,
        ticks: i32,
    },
    PlayerGetItemCooldown {
        conn_id: ConnectionId,
        item_id: String,
    },
    PlayerGetSkin(ConnectionId),
    PlayerSetSkin {
        conn_id: ConnectionId,
        value: String,
        signature: Option<String>,
    },
    PlayerSetSkinParts {
        conn_id: ConnectionId,
        parts: u8,
    },
    PlayerLaunchProjectile {
        conn_id: ConnectionId,
        entity_type: String,
    },
    PlayerGetServerAddress(ConnectionId),
    PlayerDeleteMessage {
        conn_id: ConnectionId,
        signature: Option<Vec<u8>>,
        signature_id: Option<i32>,
    },
    PlayerGetStatistic {
        conn_id: ConnectionId,
        category: u8,
        stat_id: i32,
    },
    PlayerSetStatistic {
        conn_id: ConnectionId,
        category: u8,
        stat_id: i32,
        value: i32,
    },
    PlayerGetCustomStatistic {
        conn_id: ConnectionId,
        stat_id: i32,
    },
    PlayerSetCustomStatistic {
        conn_id: ConnectionId,
        stat_id: i32,
        value: i32,
    },
    PlayerSendStats(ConnectionId),
    ReloadCommandsForEveryone,
    ServerGetExtendedInfo,
    ServerSetDifficulty(u8),
    ServerSetDifficultyLocked(bool),
    ServerSetIdleTimeout(i32),
    ServerSetDefaultGameMode(u8),
    ServerGetTickInfo,
    ServerSetTickRate(f32),
    ServerSetTickFrozen(bool),
    ServerShutdown {
        save: bool,
    },
    PlayerClearDisplayName(ConnectionId),
    PlayerSendHealth(ConnectionId),
    PlayerResetTitle(ConnectionId),
    PlayerStopAllSounds(ConnectionId),
    PlayerSendBlockDamage {
        conn_id: ConnectionId,
        pos: [i32; 3],
        progress: f32,
    },
    PlayerLookAt {
        conn_id: ConnectionId,
        target: [f64; 3],
    },
    PlayerSwingHand {
        conn_id: ConnectionId,
        offhand: bool,
    },
    PlayerClearRespawnLocation(ConnectionId),
    PlayerSetRespawnLocationFull {
        conn_id: ConnectionId,
        level: usize,
        pos: [i32; 3],
        yaw: f32,
        pitch: f32,
        force: bool,
    },
    PlayerWakeUp(ConnectionId),
    PlayerSendCustomChatCompletions {
        conn_id: ConnectionId,
        action: i32,
        entries: Vec<String>,
    },
    PlayerPlaySoundWithSeed {
        conn_id: ConnectionId,
        sound: String,
        category: i32,
        pos: [f64; 3],
        volume: f32,
        pitch: f32,
        seed: i64,
    },
    PlayerPlayEntitySound {
        conn_id: ConnectionId,
        entity_id: i32,
        sound: String,
        category: i32,
        volume: f32,
        pitch: f32,
        seed: i64,
    },
    PlayerSendBossbarRaw {
        conn_id: ConnectionId,
        id: u128,
        action: u8,
        title: Option<Tag>,
        health: f32,
        color: u8,
        division: u8,
        flags: u8,
    },
    PlayerPerformCommand {
        conn_id: ConnectionId,
        command: String,
    },
    PlayerChat {
        conn_id: ConnectionId,
        message: String,
    },
    PlayerSetSneaking {
        conn_id: ConnectionId,
        sneaking: bool,
    },
    PlayerSetSprinting {
        conn_id: ConnectionId,
        sprinting: bool,
    },
    PlayerSendRawPacketUnobserved {
        conn_id: ConnectionId,
        bytes: Vec<u8>,
    },
}

#[derive(Debug, Clone)]
pub enum HostReply {
    Unavailable,
    Unit,
    Bool(bool),
    OptBool(Option<bool>),
    OptI32(Option<i32>),
    Skin(Option<(String, Option<String>)>),
    DisplayEntity(Option<Box<DisplayEntitySnapshot>>),
    U8(u8),
    U16(u16),
    I32(i32),
    U32(u32),
    U64(u64),
    F32(f32),
    Bytes(Option<Vec<u8>>),
    MapData((i32, Vec<u8>)),
    String(String),
    OptString(Option<String>),
    Strings(Vec<String>),
    Result(Result<(), String>),
    Entity(Option<Box<EntitySnapshot>>),
    Entities(Vec<EntitySnapshot>),
    Living(Option<Box<LivingSnapshot>>),
    Attribute(Option<Box<AttributeWire>>),
    Mob(Option<Box<MobSnapshot>>),
    RaycastBlock(Option<RaycastBlockHit>),
    RaycastEntities(Vec<RaycastEntityHit>),
    BlockEntity(Option<Box<BlockEntitySnapshot>>),
    ServerSummary(Box<ServerSummary>),
    Player(Option<PlayerSnapshot>),
    Players(Vec<PlayerSnapshot>),
    World(Option<WorldSnapshot>),
    Worlds(Vec<WorldSnapshot>),
    Op(Option<OpSnapshot>),
    Ops(Vec<OpSnapshot>),
    PlayerBan(Option<Box<BannedPlayerRecord>>),
    PlayerBans(Vec<BannedPlayerRecord>),
    IpBan(Option<Box<BannedIpRecord>>),
    IpBans(Vec<BannedIpRecord>),
    Whitelist(Vec<WhitelistEntryRecord>),
    SpawnLocation(SpawnLocationSnapshot),
    GameRule(GameRuleQueryValue),
    CustomData(Option<Box<StoredNbtTree>>),
    Border(Box<BorderSnapshot>),
    PlayerState(Option<Box<LivePlayerState>>),
    TeamSettings(Option<Box<ScoreboardTeamSettingsWire>>),
    BossBar(Option<Box<BossBarSnapshot>>),
    StatusEffect(Option<StatusEffectWire>),
    StatusEffects(Vec<StatusEffectWire>),
    PlayerTime(Option<(u64, bool)>),
    Position([f64; 3]),
    OptPosition(Option<[f64; 3]>),
    Item(Option<Box<ItemStack>>),
    Items(Vec<Option<ItemStack>>),
    Gui(Option<Box<GuiSnapshot>>),
    ServerExtendedInfo(Box<ServerExtendedInfo>),
    ServerTickInfo(Box<ServerTickInfoWire>),
}

#[derive(Clone, Debug, Default)]
pub enum CachedPermissionDefault {
    Allow,
    #[default]
    Deny,
    Op(u8),
}

#[derive(Clone, Debug, Default)]
pub struct ClientCache {
    pub active_plugins: Vec<PluginInfo>,
    pub plugin_count: usize,
    pub subscribed_events: HashSet<EventType>,
    pub has_scheduled_tasks: bool,
    pub permissions: Vec<HashMap<String, CachedPermissionDefault>>,
}

impl ClientCache {
    pub fn check_command_permission(&self, plugin_id: usize, node: &str, op_level: u8) -> bool {
        if node.is_empty() {
            return true;
        }
        let Some(perms) = self.permissions.get(plugin_id) else {
            return op_level > 0;
        };
        match perms.get(node) {
            Some(CachedPermissionDefault::Allow) => true,
            Some(CachedPermissionDefault::Deny) => op_level > 0,
            Some(CachedPermissionDefault::Op(required)) => op_level >= *required,
            None => op_level > 0,
        }
    }
}

#[derive(Debug, Clone)]
pub struct CommandExecutionRequest {
    pub plugin_id: usize,
    pub command_id: u32,
    pub sender: SenderSnapshot,
    pub args: HashMap<String, PluginCommandArgValue>,
    pub snapshot: ServerSnapshot,
    pub current_tick: u64,
}

#[derive(Debug, Clone)]
pub struct CommandSuggestionRequest {
    pub plugin_id: usize,
    pub handler_id: u32,
    pub sender: SenderSnapshot,
    pub request: SuggestionRequest,
    pub snapshot: ServerSnapshot,
    pub current_tick: u64,
}

enum WorkerCommand {
    LoadDir {
        dir: PathBuf,
        snapshot: ServerSnapshot,
        current_tick: u64,
        reply_tx: mpsc::Sender<WorkerMessage>,
    },
    UnloadAll {
        snapshot: ServerSnapshot,
        current_tick: u64,
        reply_tx: mpsc::Sender<WorkerMessage>,
    },
    DispatchEvent {
        event: Box<PluginEvent>,
        snapshot: ServerSnapshot,
        current_tick: u64,
        reply_tx: mpsc::Sender<WorkerMessage>,
    },
    DrainDueTasks {
        current_tick: u64,
        reply_tx: mpsc::Sender<WorkerMessage>,
    },
    RunTask {
        plugin_id: usize,
        task_id: u32,
        snapshot: ServerSnapshot,
        current_tick: u64,
        reply_tx: mpsc::Sender<WorkerMessage>,
    },
    ExecuteCommand {
        req: CommandExecutionRequest,
        reply_tx: mpsc::Sender<WorkerMessage>,
    },
    SuggestCommand {
        req: CommandSuggestionRequest,
        reply_tx: mpsc::Sender<WorkerMessage>,
    },
    Shutdown,
}

enum WorkerMessage {
    Query {
        query: HostQuery,
        reply_tx: mpsc::Sender<HostReply>,
    },
    Done {
        result: WorkerResult,
        cache: ClientCache,
    },
}

#[derive(Debug)]
pub struct CommandExecutionOutcome {
    pub result: Result<(Result<i32, PluginCommandError>, Vec<HostAction>), String>,
    pub recovery_actions: Vec<(usize, Vec<HostAction>)>,
}

#[derive(Debug)]
pub struct CommandSuggestionOutcome {
    pub result: Result<(PluginSuggestionResult, Vec<HostAction>), String>,
    pub recovery_actions: Vec<(usize, Vec<HostAction>)>,
}

enum WorkerResult {
    Batches(Vec<(usize, Vec<HostAction>)>),
    Event {
        event: Box<PluginEvent>,
        batches: Vec<(usize, Vec<HostAction>)>,
    },
    DueTasks(Vec<(usize, u32)>),
    Actions(Vec<HostAction>),
    CommandOutcome(CommandExecutionOutcome),
    SuggestionOutcome(CommandSuggestionOutcome),
}

/// Runs `PluginHost` on a dedicated OS thread and services synchronous `HostQuery`
/// callbacks on the calling thread (`Game`'s server thread) without `unsafe`.
pub struct PluginClient {
    cmd_tx: Option<mpsc::Sender<WorkerCommand>>,
    handle: Option<thread::JoinHandle<()>>,
    cache: ClientCache,
}

impl PluginClient {
    pub fn spawn() -> wasmtime::Result<Self> {
        let (cmd_tx, cmd_rx) = mpsc::channel();
        let (init_tx, init_rx) = mpsc::channel();
        let handle = thread::Builder::new()
            .name("Plugin worker".to_owned())
            .stack_size(PLUGIN_WORKER_STACK)
            .spawn(move || run_worker(cmd_rx, init_tx))
            .map_err(|err| wasmtime::format_err!("failed to spawn plugin worker: {err}"))?;
        let cache = init_rx
            .recv()
            .map_err(|_| wasmtime::format_err!("plugin worker terminated during initialization"))?
            .map_err(|err| wasmtime::format_err!("{err}"))?;
        Ok(Self {
            cmd_tx: Some(cmd_tx),
            handle: Some(handle),
            cache,
        })
    }

    pub fn plugin_count(&self) -> usize {
        self.cache.plugin_count
    }

    pub fn active_plugins(&self) -> &[PluginInfo] {
        &self.cache.active_plugins
    }

    pub fn has_event(&self, event_type: EventType) -> bool {
        self.cache.subscribed_events.contains(&event_type)
    }

    pub fn has_scheduled_tasks(&self) -> bool {
        self.cache.has_scheduled_tasks
    }

    pub fn check_permission(&self, plugin_id: usize, node: &str, op_level: u8) -> bool {
        self.cache
            .check_command_permission(plugin_id, node, op_level)
    }

    pub fn load_dir<F>(
        &mut self,
        dir: &Path,
        snapshot: &ServerSnapshot,
        current_tick: u64,
        handler: F,
    ) -> Vec<(usize, Vec<HostAction>)>
    where
        F: FnMut(HostQuery) -> HostReply,
    {
        let (reply_tx, reply_rx) = mpsc::channel();
        let cmd = WorkerCommand::LoadDir {
            dir: dir.to_path_buf(),
            snapshot: snapshot.clone(),
            current_tick,
            reply_tx,
        };
        match self.call(cmd, &reply_rx, handler) {
            Ok(WorkerResult::Batches(batches)) => batches,
            _ => Vec::new(),
        }
    }

    pub fn unload_all<F>(
        &mut self,
        snapshot: &ServerSnapshot,
        current_tick: u64,
        handler: F,
    ) -> Vec<(usize, Vec<HostAction>)>
    where
        F: FnMut(HostQuery) -> HostReply,
    {
        let (reply_tx, reply_rx) = mpsc::channel();
        let cmd = WorkerCommand::UnloadAll {
            snapshot: snapshot.clone(),
            current_tick,
            reply_tx,
        };
        match self.call(cmd, &reply_rx, handler) {
            Ok(WorkerResult::Batches(batches)) => batches,
            _ => Vec::new(),
        }
    }

    pub fn dispatch_event<F>(
        &mut self,
        event: &mut PluginEvent,
        snapshot: &ServerSnapshot,
        current_tick: u64,
        handler: F,
    ) -> Vec<(usize, Vec<HostAction>)>
    where
        F: FnMut(HostQuery) -> HostReply,
    {
        if !self.has_event(event.event_type()) {
            return Vec::new();
        }
        let (reply_tx, reply_rx) = mpsc::channel();
        let cmd = WorkerCommand::DispatchEvent {
            event: Box::new(event.clone()),
            snapshot: snapshot.clone(),
            current_tick,
            reply_tx,
        };
        match self.call(cmd, &reply_rx, handler) {
            Ok(WorkerResult::Event {
                event: updated,
                batches,
            }) => {
                *event = *updated;
                batches
            }
            _ => Vec::new(),
        }
    }

    pub fn drain_due_tasks(&mut self, current_tick: u64) -> Vec<(usize, u32)> {
        if !self.cache.has_scheduled_tasks {
            return Vec::new();
        }
        let (reply_tx, reply_rx) = mpsc::channel();
        let cmd = WorkerCommand::DrainDueTasks {
            current_tick,
            reply_tx,
        };
        match self.call(cmd, &reply_rx, |_| HostReply::Unavailable) {
            Ok(WorkerResult::DueTasks(due)) => due,
            _ => Vec::new(),
        }
    }

    pub fn run_task<F>(
        &mut self,
        plugin_id: usize,
        task_id: u32,
        snapshot: &ServerSnapshot,
        current_tick: u64,
        handler: F,
    ) -> Vec<HostAction>
    where
        F: FnMut(HostQuery) -> HostReply,
    {
        let (reply_tx, reply_rx) = mpsc::channel();
        let cmd = WorkerCommand::RunTask {
            plugin_id,
            task_id,
            snapshot: snapshot.clone(),
            current_tick,
            reply_tx,
        };
        match self.call(cmd, &reply_rx, handler) {
            Ok(WorkerResult::Actions(actions)) => actions,
            _ => Vec::new(),
        }
    }

    pub fn execute_command<F>(
        &mut self,
        req: CommandExecutionRequest,
        handler: F,
    ) -> CommandExecutionOutcome
    where
        F: FnMut(HostQuery) -> HostReply,
    {
        let (reply_tx, reply_rx) = mpsc::channel();
        let cmd = WorkerCommand::ExecuteCommand { req, reply_tx };
        match self.call(cmd, &reply_rx, handler) {
            Ok(WorkerResult::CommandOutcome(outcome)) => outcome,
            Ok(_) => CommandExecutionOutcome {
                result: Err("unexpected plugin worker reply".to_owned()),
                recovery_actions: Vec::new(),
            },
            Err(err) => CommandExecutionOutcome {
                result: Err(err),
                recovery_actions: Vec::new(),
            },
        }
    }

    pub fn suggest_command<F>(
        &mut self,
        req: CommandSuggestionRequest,
        handler: F,
    ) -> CommandSuggestionOutcome
    where
        F: FnMut(HostQuery) -> HostReply,
    {
        let (reply_tx, reply_rx) = mpsc::channel();
        let cmd = WorkerCommand::SuggestCommand { req, reply_tx };
        match self.call(cmd, &reply_rx, handler) {
            Ok(WorkerResult::SuggestionOutcome(outcome)) => outcome,
            Ok(_) => CommandSuggestionOutcome {
                result: Err("unexpected plugin worker reply".to_owned()),
                recovery_actions: Vec::new(),
            },
            Err(err) => CommandSuggestionOutcome {
                result: Err(err),
                recovery_actions: Vec::new(),
            },
        }
    }

    fn call<F>(
        &mut self,
        cmd: WorkerCommand,
        reply_rx: &mpsc::Receiver<WorkerMessage>,
        mut handler: F,
    ) -> Result<WorkerResult, String>
    where
        F: FnMut(HostQuery) -> HostReply,
    {
        let Some(cmd_tx) = self.cmd_tx.as_ref() else {
            return Err("plugin worker is shut down".to_owned());
        };
        if cmd_tx.send(cmd).is_err() {
            return Err("plugin worker channel disconnected".to_owned());
        }
        loop {
            match reply_rx.recv() {
                Ok(WorkerMessage::Query { query, reply_tx }) => {
                    let reply = handler(query);
                    let _ = reply_tx.send(reply);
                }
                Ok(WorkerMessage::Done { result, cache }) => {
                    self.cache = cache;
                    return Ok(result);
                }
                Err(_) => {
                    return Err("plugin worker disconnected before completing call".to_owned());
                }
            }
        }
    }

    pub fn shutdown<F>(
        mut self,
        snapshot: &ServerSnapshot,
        current_tick: u64,
        handler: F,
    ) -> Vec<(usize, Vec<HostAction>)>
    where
        F: FnMut(HostQuery) -> HostReply,
    {
        let batches = self.unload_all(snapshot, current_tick, handler);
        if let Some(cmd_tx) = self.cmd_tx.take() {
            let _ = cmd_tx.send(WorkerCommand::Shutdown);
        }
        if let Some(handle) = self.handle.take() {
            let _ = handle.join();
        }
        batches
    }
}

impl Drop for PluginClient {
    fn drop(&mut self) {
        if let Some(cmd_tx) = self.cmd_tx.take() {
            let _ = cmd_tx.send(WorkerCommand::Shutdown);
        }
        if let Some(handle) = self.handle.take() {
            let _ = handle.join();
        }
    }
}

fn run_worker(
    cmd_rx: mpsc::Receiver<WorkerCommand>,
    init_tx: mpsc::Sender<Result<ClientCache, String>>,
) {
    let mut host = match PluginHost::new() {
        Ok(host) => host,
        Err(err) => {
            let _ = init_tx.send(Err(format!("{err:#}")));
            return;
        }
    };
    let active_tx: Arc<Mutex<Option<WorkerQueryTx>>> = Arc::new(Mutex::new(None));
    let bridge_tx = Arc::clone(&active_tx);
    let bridge = HostBridge::from_fn(move |query| {
        let tx = bridge_tx.lock().ok().and_then(|guard| guard.clone());
        let Some(tx) = tx else {
            return HostReply::Unavailable;
        };
        let (reply_tx, reply_rx) = mpsc::channel();
        if tx.send(WorkerMessage::Query { query, reply_tx }).is_err() {
            return HostReply::Unavailable;
        }
        reply_rx.recv().unwrap_or(HostReply::Unavailable)
    });
    host.set_bridge(Some(bridge));

    if init_tx.send(Ok(host.client_cache())).is_err() {
        return;
    }

    while let Ok(cmd) = cmd_rx.recv() {
        match cmd {
            WorkerCommand::LoadDir {
                dir,
                snapshot,
                current_tick,
                reply_tx,
            } => {
                let result = with_scoped_query(&active_tx, &reply_tx, || {
                    WorkerResult::Batches(host.load_dir(&dir, &snapshot, current_tick))
                });
                let _ = reply_tx.send(WorkerMessage::Done {
                    result,
                    cache: host.client_cache(),
                });
            }
            WorkerCommand::UnloadAll {
                snapshot,
                current_tick,
                reply_tx,
            } => {
                let result = with_scoped_query(&active_tx, &reply_tx, || {
                    WorkerResult::Batches(host.unload_all(&snapshot, current_tick))
                });
                let _ = reply_tx.send(WorkerMessage::Done {
                    result,
                    cache: host.client_cache(),
                });
            }
            WorkerCommand::DispatchEvent {
                mut event,
                snapshot,
                current_tick,
                reply_tx,
            } => {
                let batches = with_scoped_query(&active_tx, &reply_tx, || {
                    host.dispatch_event(&mut event, &snapshot, current_tick)
                });
                let _ = reply_tx.send(WorkerMessage::Done {
                    result: WorkerResult::Event { event, batches },
                    cache: host.client_cache(),
                });
            }
            WorkerCommand::DrainDueTasks {
                current_tick,
                reply_tx,
            } => {
                let due = host.drain_due_tasks(current_tick);
                let _ = reply_tx.send(WorkerMessage::Done {
                    result: WorkerResult::DueTasks(due),
                    cache: host.client_cache(),
                });
            }
            WorkerCommand::RunTask {
                plugin_id,
                task_id,
                snapshot,
                current_tick,
                reply_tx,
            } => {
                let result = with_scoped_query(&active_tx, &reply_tx, || {
                    WorkerResult::Actions(host.run_task(
                        plugin_id,
                        task_id,
                        &snapshot,
                        current_tick,
                    ))
                });
                let _ = reply_tx.send(WorkerMessage::Done {
                    result,
                    cache: host.client_cache(),
                });
            }
            WorkerCommand::ExecuteCommand { req, reply_tx } => {
                let result = with_scoped_query(&active_tx, &reply_tx, || {
                    WorkerResult::CommandOutcome(CommandExecutionOutcome {
                        result: host.execute_command(req),
                        recovery_actions: host.take_recovery_actions(),
                    })
                });
                let _ = reply_tx.send(WorkerMessage::Done {
                    result,
                    cache: host.client_cache(),
                });
            }
            WorkerCommand::SuggestCommand { req, reply_tx } => {
                let result = with_scoped_query(&active_tx, &reply_tx, || {
                    WorkerResult::SuggestionOutcome(CommandSuggestionOutcome {
                        result: host.suggest_command(req),
                        recovery_actions: host.take_recovery_actions(),
                    })
                });
                let _ = reply_tx.send(WorkerMessage::Done {
                    result,
                    cache: host.client_cache(),
                });
            }
            WorkerCommand::Shutdown => break,
        }
    }
}

fn with_scoped_query<R>(
    slot: &Mutex<Option<WorkerQueryTx>>,
    reply_tx: &mpsc::Sender<WorkerMessage>,
    f: impl FnOnce() -> R,
) -> R {
    if let Ok(mut guard) = slot.lock() {
        *guard = Some(reply_tx.clone());
    }
    let result = f();
    if let Ok(mut guard) = slot.lock() {
        *guard = None;
    }
    result
}
