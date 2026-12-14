#![forbid(unsafe_code)]
#![deny(clippy::all)]

use calcite_data::BlockState as DataBlockState;
use calcite_items::ItemStack;
use calcite_protocol::PacketWriter;
use wasmtime::component::{Accessor, HasSelf, Linker, Resource};

use crate::messages::ConnectionId;
use crate::plugin::bridge::{
    AbilitiesUpdate, EntityTarget, ExpOp, HostQuery, HostReply, LivePlayerState, ParticleRequest,
    PlayerEquipSlot, RaycastBlockHit, ResourcePackRequest, SoundRequest, StatusEffectWire,
    TitleKind,
};
use crate::plugin::host_entity::entity_handle_from_snapshot;
use crate::plugin::host_entity::handle_to_target;
use crate::plugin::host_media::{
    encode_particle_wire, particle_name_from_debug, sound_name_from_debug,
};
use crate::plugin::host_server::{eval_permission, unexpected_reply, unsupported};
use crate::plugin::host_text::PluginText;
use crate::plugin::state::{
    HostAction, InventoryTarget, PlayerSnapshot, PluginState, ScoreboardTarget, WorldHandle,
};
use crate::plugin::v2::bindings::generated::pumpkin::plugin::{
    advancement::AdvancementProgress,
    bedrock_packets::ClientboundPacket as BedrockPacket,
    common::{BlockPos, GameMode, Hand},
    damage_types::DamageType,
    entity_statuses::EntityStatus,
    forms::Form,
    gui::Gui,
    inventory::{Inventory, PlayerInventory},
    item_stack::ItemStack as WitItemStack,
    java_dialogs::{Dialog, DialogBody, DialogInput, LinkLabel},
    java_packets::ClientboundPacket as JavaPacket,
    particles::Particle,
    permission::PermissionLevel,
    player::{
        self, BanIpOptions, BanPlayerOptions, BedrockAbility, BedrockMinecraftVersion,
        BedrockPlayer, BedrockPlayerSettings, BedrockResourcePacksInfo, BedrockStatusFlag,
        ChatMode, ClientGameEvent, Host, HostBedrockPlayer, HostBedrockPlayerWithStore,
        HostJavaPlayer, HostJavaPlayerWithStore, HostPlayer, HostPlayerWithStore,
        JavaMinecraftVersion, JavaPlayer, JavaPlayerSettings, JavaResourcePack, Player,
        PlayerAbilities, PlayerSkin, PlayerWeather, ProjectileType, ServerLink, SkinParts,
    },
    scoreboard::{BedrockScoreboard, Scoreboard},
    sounds::{Sound, SoundCategory},
    statistics::{CustomStatistic, StatisticCategory},
    status_effect::{StatusEffectInstance, StatusEffectType},
    text::TextComponent,
    uuid::Uuid,
    world::{
        BlockDirection, Entity, EquipmentSlot, RayTraceBlockResult, RayTraceEntityResult, World,
    },
};
use crate::plugin::v2::host_core::{push_v2_text, take_v2_text};
use crate::plugin::v2::host_server::{
    ban_ip_by_options_v2, ban_player_by_options_v2, game_mode_from_v2, game_mode_to_v2,
    permission_level_from_v2, permission_level_to_v2, push_v2_player, require_live_unit_v2,
    server_links_from_v2, take_v2_player, u128_from_wit_uuid_v2, wit_uuid_from_u128_v2,
};

pub(crate) fn register_player_v2(linker: &mut Linker<PluginState>) -> wasmtime::Result<()> {
    player::add_to_linker::<_, HasSelf<PluginState>>(linker, |state| state)
}

fn push_v2_world(state: &mut PluginState, handle: WorldHandle) -> Resource<World> {
    Resource::new_own(state.worlds.insert(handle))
}

fn take_v2_world(
    state: &mut PluginState,
    handle: Resource<World>,
) -> wasmtime::Result<WorldHandle> {
    state
        .worlds
        .remove(handle.rep())
        .ok_or_else(|| wasmtime::format_err!("stale world handle"))
}

fn push_v2_entity_from_snapshot(
    state: &mut PluginState,
    snap: &crate::plugin::bridge::EntitySnapshot,
) -> Resource<Entity> {
    Resource::new_own(state.entities.insert(entity_handle_from_snapshot(snap)))
}

fn take_optional_v2_item(
    state: &mut PluginState,
    item: Option<Resource<WitItemStack>>,
) -> wasmtime::Result<Option<Box<ItemStack>>> {
    match item {
        Some(handle) => {
            let stack = state
                .item_stacks
                .remove(handle.rep())
                .ok_or_else(|| wasmtime::format_err!("stale item-stack handle"))?;
            if stack.is_empty() {
                Ok(None)
            } else {
                Ok(Some(Box::new(stack)))
            }
        }
        None => Ok(None),
    }
}

fn push_v2_item_stack(state: &mut PluginState, stack: ItemStack) -> Resource<WitItemStack> {
    Resource::new_own(state.item_stacks.insert(stack))
}

fn query_inventory_get_item_v2(
    state: &mut PluginState,
    method: &str,
    target: InventoryTarget,
    slot: u32,
) -> wasmtime::Result<Option<Resource<WitItemStack>>> {
    match state.require_live(method, HostQuery::InventoryGetItem { target, slot })? {
        HostReply::Item(opt) => Ok(opt.map(|stack| push_v2_item_stack(state, *stack))),
        other => Err(unexpected_reply(method, other)),
    }
}

fn query_inventory_set_item_v2(
    state: &mut PluginState,
    method: &str,
    target: InventoryTarget,
    slot: u32,
    item: Option<Resource<WitItemStack>>,
) -> wasmtime::Result<()> {
    let taken = take_optional_v2_item(state, item)?;
    require_live_unit_v2(
        state,
        method,
        HostQuery::InventorySetItem {
            target,
            slot,
            item: taken,
        },
    )
}

fn equip_slot_from_hand_v2(hand: Hand) -> PlayerEquipSlot {
    match hand {
        Hand::Right => PlayerEquipSlot::MainHand,
        Hand::Left => PlayerEquipSlot::OffHand,
    }
}

fn query_equip_get_v2(
    state: &mut PluginState,
    method: &str,
    conn_id: ConnectionId,
    slot: PlayerEquipSlot,
) -> wasmtime::Result<Option<Resource<WitItemStack>>> {
    match state.require_live(method, HostQuery::PlayerGetEquip { conn_id, slot })? {
        HostReply::Item(opt) => Ok(opt.map(|stack| push_v2_item_stack(state, *stack))),
        other => Err(unexpected_reply(method, other)),
    }
}

fn query_equip_set_v2(
    state: &mut PluginState,
    method: &str,
    conn_id: ConnectionId,
    slot: PlayerEquipSlot,
    item: Option<Resource<WitItemStack>>,
) -> wasmtime::Result<()> {
    let taken = take_optional_v2_item(state, item)?;
    require_live_unit_v2(
        state,
        method,
        HostQuery::PlayerSetEquip {
            conn_id,
            slot,
            item: taken,
        },
    )
}

fn block_direction_from_u8_v2(face: u8) -> BlockDirection {
    match face {
        0 => BlockDirection::Down,
        1 => BlockDirection::Up,
        2 => BlockDirection::North,
        3 => BlockDirection::South,
        4 => BlockDirection::West,
        _ => BlockDirection::East,
    }
}

fn ray_block_hit_to_v2(hit: RaycastBlockHit) -> RayTraceBlockResult {
    RayTraceBlockResult {
        pos: BlockPos {
            x: hit.pos[0],
            y: hit.pos[1],
            z: hit.pos[2],
        },
        face: block_direction_from_u8_v2(hit.face),
        hit_pos: (hit.hit_pos[0], hit.hit_pos[1], hit.hit_pos[2]),
    }
}

fn ray_entity_hit_to_v2(
    state: &mut PluginState,
    hit: crate::plugin::bridge::RaycastEntityHit,
) -> RayTraceEntityResult {
    let entity = push_v2_entity_from_snapshot(state, &hit.entity);
    RayTraceEntityResult {
        entity,
        hit_pos: (hit.hit_pos[0], hit.hit_pos[1], hit.hit_pos[2]),
        distance: hit.distance,
    }
}

fn chat_mode_from_i32_v2(mode: i32) -> ChatMode {
    match mode {
        0 => ChatMode::Enabled,
        1 => ChatMode::CommandsOnly,
        _ => ChatMode::Hidden,
    }
}

fn sound_name_v2(sound: Sound) -> String {
    sound_name_from_debug(&format!("{sound:?}"))
}

fn particle_name_v2(particle: Particle) -> String {
    particle_name_from_debug(&format!("{particle:?}"))
}

fn sound_category_id_v2(category: SoundCategory) -> i32 {
    match category {
        SoundCategory::Master => 0,
        SoundCategory::Music => 1,
        SoundCategory::Records => 2,
        SoundCategory::Weather => 3,
        SoundCategory::Blocks => 4,
        SoundCategory::Hostile => 5,
        SoundCategory::Neutral => 6,
        SoundCategory::Players => 7,
        SoundCategory::Ambient => 8,
        SoundCategory::Voice => 9,
        SoundCategory::Ui => 10,
    }
}

fn status_effect_name_v2(effect: StatusEffectType) -> &'static str {
    match effect {
        StatusEffectType::Speed => "minecraft:speed",
        StatusEffectType::Slowness => "minecraft:slowness",
        StatusEffectType::Haste => "minecraft:haste",
        StatusEffectType::MiningFatigue => "minecraft:mining_fatigue",
        StatusEffectType::Strength => "minecraft:strength",
        StatusEffectType::InstantHealth => "minecraft:instant_health",
        StatusEffectType::InstantDamage => "minecraft:instant_damage",
        StatusEffectType::JumpBoost => "minecraft:jump_boost",
        StatusEffectType::Nausea => "minecraft:nausea",
        StatusEffectType::Regeneration => "minecraft:regeneration",
        StatusEffectType::Resistance => "minecraft:resistance",
        StatusEffectType::FireResistance => "minecraft:fire_resistance",
        StatusEffectType::WaterBreathing => "minecraft:water_breathing",
        StatusEffectType::Invisibility => "minecraft:invisibility",
        StatusEffectType::Blindness => "minecraft:blindness",
        StatusEffectType::NightVision => "minecraft:night_vision",
        StatusEffectType::Hunger => "minecraft:hunger",
        StatusEffectType::Weakness => "minecraft:weakness",
        StatusEffectType::Poison => "minecraft:poison",
        StatusEffectType::Wither => "minecraft:wither",
        StatusEffectType::HealthBoost => "minecraft:health_boost",
        StatusEffectType::Absorption => "minecraft:absorption",
        StatusEffectType::Saturation => "minecraft:saturation",
        StatusEffectType::Glowing => "minecraft:glowing",
        StatusEffectType::Levitation => "minecraft:levitation",
        StatusEffectType::Luck => "minecraft:luck",
        StatusEffectType::Unluck => "minecraft:unluck",
        StatusEffectType::SlowFalling => "minecraft:slow_falling",
        StatusEffectType::ConduitPower => "minecraft:conduit_power",
        StatusEffectType::DolphinsGrace => "minecraft:dolphins_grace",
        StatusEffectType::BadOmen => "minecraft:bad_omen",
        StatusEffectType::HeroOfTheVillage => "minecraft:hero_of_the_village",
        StatusEffectType::Darkness => "minecraft:darkness",
        StatusEffectType::TrialOmen => "minecraft:trial_omen",
        StatusEffectType::RaidOmen => "minecraft:raid_omen",
        StatusEffectType::WindCharged => "minecraft:wind_charged",
        StatusEffectType::Weaving => "minecraft:weaving",
        StatusEffectType::Oozing => "minecraft:oozing",
        StatusEffectType::Infested => "minecraft:infested",
    }
}

fn status_effect_from_name_v2(name: &str) -> Option<StatusEffectType> {
    let bare = name.strip_prefix("minecraft:").unwrap_or(name);
    Some(match bare {
        "speed" => StatusEffectType::Speed,
        "slowness" => StatusEffectType::Slowness,
        "haste" => StatusEffectType::Haste,
        "mining_fatigue" => StatusEffectType::MiningFatigue,
        "strength" => StatusEffectType::Strength,
        "instant_health" => StatusEffectType::InstantHealth,
        "instant_damage" => StatusEffectType::InstantDamage,
        "jump_boost" => StatusEffectType::JumpBoost,
        "nausea" => StatusEffectType::Nausea,
        "regeneration" => StatusEffectType::Regeneration,
        "resistance" => StatusEffectType::Resistance,
        "fire_resistance" => StatusEffectType::FireResistance,
        "water_breathing" => StatusEffectType::WaterBreathing,
        "invisibility" => StatusEffectType::Invisibility,
        "blindness" => StatusEffectType::Blindness,
        "night_vision" => StatusEffectType::NightVision,
        "hunger" => StatusEffectType::Hunger,
        "weakness" => StatusEffectType::Weakness,
        "poison" => StatusEffectType::Poison,
        "wither" => StatusEffectType::Wither,
        "health_boost" => StatusEffectType::HealthBoost,
        "absorption" => StatusEffectType::Absorption,
        "saturation" => StatusEffectType::Saturation,
        "glowing" => StatusEffectType::Glowing,
        "levitation" => StatusEffectType::Levitation,
        "luck" => StatusEffectType::Luck,
        "unluck" => StatusEffectType::Unluck,
        "slow_falling" => StatusEffectType::SlowFalling,
        "conduit_power" => StatusEffectType::ConduitPower,
        "dolphins_grace" => StatusEffectType::DolphinsGrace,
        "bad_omen" => StatusEffectType::BadOmen,
        "hero_of_the_village" => StatusEffectType::HeroOfTheVillage,
        "darkness" => StatusEffectType::Darkness,
        "trial_omen" => StatusEffectType::TrialOmen,
        "raid_omen" => StatusEffectType::RaidOmen,
        "wind_charged" => StatusEffectType::WindCharged,
        "weaving" => StatusEffectType::Weaving,
        "oozing" => StatusEffectType::Oozing,
        "infested" => StatusEffectType::Infested,
        _ => return None,
    })
}

fn damage_type_name_v2(damage_type: DamageType) -> &'static str {
    match damage_type {
        DamageType::Arrow => "minecraft:arrow",
        DamageType::BadRespawnPoint => "minecraft:bad_respawn_point",
        DamageType::Cactus => "minecraft:cactus",
        DamageType::Campfire => "minecraft:campfire",
        DamageType::Cramming => "minecraft:cramming",
        DamageType::DragonBreath => "minecraft:dragon_breath",
        DamageType::Drown => "minecraft:drown",
        DamageType::DryOut => "minecraft:dry_out",
        DamageType::EnderPearl => "minecraft:ender_pearl",
        DamageType::Explosion => "minecraft:explosion",
        DamageType::Fall => "minecraft:fall",
        DamageType::FallingAnvil => "minecraft:falling_anvil",
        DamageType::FallingBlock => "minecraft:falling_block",
        DamageType::FallingStalactite => "minecraft:falling_stalactite",
        DamageType::Fireball => "minecraft:fireball",
        DamageType::Fireworks => "minecraft:fireworks",
        DamageType::FlyIntoWall => "minecraft:fly_into_wall",
        DamageType::Freeze => "minecraft:freeze",
        DamageType::Generic => "minecraft:generic",
        DamageType::GenericKill => "minecraft:generic_kill",
        DamageType::HotFloor => "minecraft:hot_floor",
        DamageType::InFire => "minecraft:in_fire",
        DamageType::InWall => "minecraft:in_wall",
        DamageType::IndirectMagic => "minecraft:indirect_magic",
        DamageType::Lava => "minecraft:lava",
        DamageType::LightningBolt => "minecraft:lightning_bolt",
        DamageType::MaceSmash => "minecraft:mace_smash",
        DamageType::Magic => "minecraft:magic",
        DamageType::MobAttack => "minecraft:mob_attack",
        DamageType::MobAttackNoAggro => "minecraft:mob_attack_no_aggro",
        DamageType::MobProjectile => "minecraft:mob_projectile",
        DamageType::OnFire => "minecraft:on_fire",
        DamageType::OutOfWorld => "minecraft:out_of_world",
        DamageType::OutsideBorder => "minecraft:outside_border",
        DamageType::PlayerAttack => "minecraft:player_attack",
        DamageType::PlayerExplosion => "minecraft:player_explosion",
        DamageType::SonicBoom => "minecraft:sonic_boom",
        DamageType::Spear => "minecraft:spear",
        DamageType::Spit => "minecraft:spit",
        DamageType::Stalagmite => "minecraft:stalagmite",
        DamageType::Starve => "minecraft:starve",
        DamageType::Sting => "minecraft:sting",
        DamageType::SulfurCubeHot => "minecraft:sulfur_cube_hot",
        DamageType::SweetBerryBush => "minecraft:sweet_berry_bush",
        DamageType::Thorns => "minecraft:thorns",
        DamageType::Thrown => "minecraft:thrown",
        DamageType::Trident => "minecraft:trident",
        DamageType::UnattributedFireball => "minecraft:unattributed_fireball",
        DamageType::WindCharge => "minecraft:wind_charge",
        DamageType::Wither => "minecraft:wither",
        DamageType::WitherSkull => "minecraft:wither_skull",
    }
}

fn projectile_type_name_v2(kind: ProjectileType) -> &'static str {
    match kind {
        ProjectileType::Arrow => "minecraft:arrow",
        ProjectileType::Snowball => "minecraft:snowball",
        ProjectileType::Egg => "minecraft:egg",
        ProjectileType::EnderPearl => "minecraft:ender_pearl",
        ProjectileType::SplashPotion => "minecraft:splash_potion",
        ProjectileType::Fireball => "minecraft:fireball",
        ProjectileType::SmallFireball => "minecraft:small_fireball",
        ProjectileType::Trident => "minecraft:trident",
        ProjectileType::WindCharge => "minecraft:wind_charge",
    }
}

fn skin_parts_from_u8_v2(bits: u8) -> SkinParts {
    let mut parts = SkinParts::empty();
    if bits & 0x01 != 0 {
        parts |= SkinParts::CAPE;
    }
    if bits & 0x02 != 0 {
        parts |= SkinParts::JACKET;
    }
    if bits & 0x04 != 0 {
        parts |= SkinParts::LEFT_SLEEVE;
    }
    if bits & 0x08 != 0 {
        parts |= SkinParts::RIGHT_SLEEVE;
    }
    if bits & 0x10 != 0 {
        parts |= SkinParts::LEFT_PANTS_LEG;
    }
    if bits & 0x20 != 0 {
        parts |= SkinParts::RIGHT_PANTS_LEG;
    }
    if bits & 0x40 != 0 {
        parts |= SkinParts::HAT;
    }
    parts
}

fn skin_parts_to_u8_v2(parts: SkinParts) -> u8 {
    let mut bits = 0_u8;
    if parts.contains(SkinParts::CAPE) {
        bits |= 0x01;
    }
    if parts.contains(SkinParts::JACKET) {
        bits |= 0x02;
    }
    if parts.contains(SkinParts::LEFT_SLEEVE) {
        bits |= 0x04;
    }
    if parts.contains(SkinParts::RIGHT_SLEEVE) {
        bits |= 0x08;
    }
    if parts.contains(SkinParts::LEFT_PANTS_LEG) {
        bits |= 0x10;
    }
    if parts.contains(SkinParts::RIGHT_PANTS_LEG) {
        bits |= 0x20;
    }
    if parts.contains(SkinParts::HAT) {
        bits |= 0x40;
    }
    bits
}

fn statistic_category_id_v2(category: StatisticCategory) -> u8 {
    match category {
        StatisticCategory::Mined => 0,
        StatisticCategory::Crafted => 1,
        StatisticCategory::Used => 2,
        StatisticCategory::Broken => 3,
        StatisticCategory::PickedUp => 4,
        StatisticCategory::Dropped => 5,
        StatisticCategory::Killed => 6,
        StatisticCategory::KilledBy => 7,
        StatisticCategory::Custom => 8,
    }
}

fn custom_statistic_id_v2(stat: CustomStatistic) -> i32 {
    match stat {
        CustomStatistic::LeaveGame => 0,
        CustomStatistic::PlayTime => 1,
        CustomStatistic::TotalWorldTime => 2,
        CustomStatistic::TimeSinceDeath => 3,
        CustomStatistic::TimeSinceRest => 4,
        CustomStatistic::SneakTime => 5,
        CustomStatistic::WalkOneCm => 6,
        CustomStatistic::CrouchOneCm => 7,
        CustomStatistic::SprintOneCm => 8,
        CustomStatistic::WalkOnWaterOneCm => 9,
        CustomStatistic::FallOneCm => 10,
        CustomStatistic::ClimbOneCm => 11,
        CustomStatistic::FlyOneCm => 12,
        CustomStatistic::WalkUnderWaterOneCm => 13,
        CustomStatistic::MinecartOneCm => 14,
        CustomStatistic::BoatOneCm => 15,
        CustomStatistic::PigOneCm => 16,
        CustomStatistic::HappyGhastOneCm => 17,
        CustomStatistic::HorseOneCm => 18,
        CustomStatistic::AviateOneCm => 19,
        CustomStatistic::SwimOneCm => 20,
        CustomStatistic::StriderOneCm => 21,
        CustomStatistic::NautilusOneCm => 22,
        CustomStatistic::Jump => 23,
        CustomStatistic::Drop => 24,
        CustomStatistic::DamageDealt => 25,
        CustomStatistic::DamageDealtAbsorbed => 26,
        CustomStatistic::DamageDealtResisted => 27,
        CustomStatistic::DamageTaken => 28,
        CustomStatistic::DamageBlockedByShield => 29,
        CustomStatistic::DamageAbsorbed => 30,
        CustomStatistic::DamageResisted => 31,
        CustomStatistic::Deaths => 32,
        CustomStatistic::MobKills => 33,
        CustomStatistic::AnimalsBred => 34,
        CustomStatistic::PlayerKills => 35,
        CustomStatistic::FishCaught => 36,
        CustomStatistic::TalkedToVillager => 37,
        CustomStatistic::TradedWithVillager => 38,
        CustomStatistic::EatCakeSlice => 39,
        CustomStatistic::FillCauldron => 40,
        CustomStatistic::UseCauldron => 41,
        CustomStatistic::CleanArmor => 42,
        CustomStatistic::CleanBanner => 43,
        CustomStatistic::CleanShulkerBox => 44,
        CustomStatistic::InteractWithBrewingstand => 45,
        CustomStatistic::InteractWithBeacon => 46,
        CustomStatistic::InspectDropper => 47,
        CustomStatistic::InspectHopper => 48,
        CustomStatistic::InspectDispenser => 49,
        CustomStatistic::PlayNoteblock => 50,
        CustomStatistic::TuneNoteblock => 51,
        CustomStatistic::PotFlower => 52,
        CustomStatistic::TriggerTrappedChest => 53,
        CustomStatistic::OpenEnderchest => 54,
        CustomStatistic::EnchantItem => 55,
        CustomStatistic::PlayRecord => 56,
        CustomStatistic::InteractWithFurnace => 57,
        CustomStatistic::InteractWithCraftingTable => 58,
        CustomStatistic::OpenChest => 59,
        CustomStatistic::SleepInBed => 60,
        CustomStatistic::SleepInStrawBed => 61,
        CustomStatistic::OpenShulkerBox => 62,
        CustomStatistic::OpenBarrel => 63,
        CustomStatistic::InteractWithBlastFurnace => 64,
        CustomStatistic::InteractWithSmoker => 65,
        CustomStatistic::InteractWithLectern => 66,
        CustomStatistic::InteractWithCampfire => 67,
        CustomStatistic::InteractWithCartographyTable => 68,
        CustomStatistic::InteractWithLoom => 69,
        CustomStatistic::InteractWithStonecutter => 70,
        CustomStatistic::BellRing => 71,
        CustomStatistic::RaidTrigger => 72,
        CustomStatistic::RaidWin => 73,
        CustomStatistic::InteractWithAnvil => 74,
        CustomStatistic::InteractWithGrindstone => 75,
        CustomStatistic::TargetHit => 76,
        CustomStatistic::InteractWithSmithingTable => 77,
    }
}

fn client_game_event_id_v2(event: ClientGameEvent) -> u8 {
    match event {
        ClientGameEvent::NoRespawnBlockAvailable => 0,
        ClientGameEvent::BeginRaining => 1,
        ClientGameEvent::EndRaining => 2,
        ClientGameEvent::ChangeGameMode => 3,
        ClientGameEvent::WinGame => 4,
        ClientGameEvent::DemoEvent => 5,
        ClientGameEvent::ArrowHitPlayer => 6,
        ClientGameEvent::RainLevelChange => 7,
        ClientGameEvent::ThunderLevelChange => 8,
        ClientGameEvent::PlayPufferfishStringSound => 9,
        ClientGameEvent::PlayElderGuardianMobAppearance => 10,
        ClientGameEvent::EnabledRespawnScreen => 11,
        ClientGameEvent::LimitedCrafting => 12,
        ClientGameEvent::StartWaitingChunks => 13,
    }
}

fn entity_status_id_v2(status: EntityStatus) -> u8 {
    match status {
        EntityStatus::Jump => 1,
        EntityStatus::KineticHit => 2,
        EntityStatus::Death => 3,
        EntityStatus::StartAttacking => 4,
        EntityStatus::StopAttacking => 5,
        EntityStatus::TamingFailed => 6,
        EntityStatus::TamingSucceeded => 7,
        EntityStatus::ShakeWetness => 8,
        EntityStatus::UseItemComplete => 9,
        EntityStatus::EatGrass => 10,
        EntityStatus::OfferFlower => 11,
        EntityStatus::LoveHearts => 12,
        EntityStatus::VillagerAngry => 13,
        EntityStatus::VillagerHappy => 14,
        EntityStatus::WitchHatMagic => 15,
        EntityStatus::ZombieConverting => 16,
        EntityStatus::FireworksExplode => 17,
        EntityStatus::InLoveHearts => 18,
        EntityStatus::SquidAnimSynch => 19,
        EntityStatus::SilverfishMergeAnim => 20,
        EntityStatus::GuardianAttackSound => 21,
        EntityStatus::ReducedDebugInfo => 22,
        EntityStatus::FullDebugInfo => 23,
        EntityStatus::PermissionLevelAll => 24,
        EntityStatus::PermissionLevelModerators => 25,
        EntityStatus::PermissionLevelGamemasters => 26,
        EntityStatus::PermissionLevelAdmins => 27,
        EntityStatus::PermissionLevelOwners => 28,
        EntityStatus::FishingRodReelIn => 31,
        EntityStatus::ArmorstandWobble => 32,
        EntityStatus::StopOfferFlower => 34,
        EntityStatus::ProtectedFromDeath => 35,
        EntityStatus::DolphinLookingForTreasure => 38,
        EntityStatus::RavagerStunned => 39,
        EntityStatus::TrustingFailed => 40,
        EntityStatus::TrustingSucceeded => 41,
        EntityStatus::VillagerSweat => 42,
        EntityStatus::FoxEat => 45,
        EntityStatus::Teleport => 46,
        EntityStatus::MainhandBreak => 47,
        EntityStatus::OffhandBreak => 48,
        EntityStatus::HeadBreak => 49,
        EntityStatus::ChestBreak => 50,
        EntityStatus::LegsBreak => 51,
        EntityStatus::FeetBreak => 52,
        EntityStatus::HoneySlide => 53,
        EntityStatus::HoneyJump => 54,
        EntityStatus::SwapHands => 55,
        EntityStatus::CancelShakeWetness => 56,
        EntityStatus::StartRam => 58,
        EntityStatus::EndRam => 59,
        EntityStatus::Poof => 60,
        EntityStatus::TendrilsShiver => 61,
        EntityStatus::SonicCharge => 62,
        EntityStatus::SnifferDiggingSound => 63,
        EntityStatus::ArmadilloPeek => 64,
        EntityStatus::BodyBreak => 65,
        EntityStatus::Shake => 66,
        EntityStatus::DrownParticles => 67,
        EntityStatus::SaddleBreak => 68,
        EntityStatus::RavagerRoared => 69,
        EntityStatus::TntPrime => 70,
        EntityStatus::BoatSink => 71,
        EntityStatus::BoatLaunch => 72,
    }
}

fn consume_v2_dialog(state: &mut PluginState, dialog: Dialog) {
    state.texts.remove(dialog.title.rep());
    if let Some(ext) = dialog.external_title {
        state.texts.remove(ext.rep());
    }
    for body in dialog.body {
        match body {
            DialogBody::PlainMessage(tc) => {
                state.texts.remove(tc.rep());
            }
            DialogBody::Item(item) => {
                state.item_stacks.remove(item.rep());
            }
        }
    }
    for input in dialog.inputs {
        match input {
            DialogInput::Bool(b) => {
                state.texts.remove(b.label.rep());
            }
            DialogInput::Text(t) => {
                state.texts.remove(t.label.rep());
                state.texts.remove(t.placeholder.rep());
            }
            DialogInput::NumberRange(n) => {
                state.texts.remove(n.label.rep());
            }
            DialogInput::SingleOption(s) => {
                state.texts.remove(s.label.rep());
                for opt in s.options {
                    state.texts.remove(opt.rep());
                }
            }
        }
    }
    for button in dialog.buttons {
        state.texts.remove(button.text.rep());
        if let Some(tooltip) = button.tooltip {
            state.texts.remove(tooltip.rep());
        }
    }
    for link in dialog.links {
        if let LinkLabel::Custom(tc) = link.label {
            state.texts.remove(tc.rep());
        }
    }
}

impl PluginState {
    fn player_snapshot_v2(&self, handle: &Resource<Player>) -> wasmtime::Result<PlayerSnapshot> {
        self.players
            .get(handle.rep())
            .cloned()
            .ok_or_else(|| wasmtime::format_err!("stale player handle"))
    }

    fn require_player_state_v2(
        &self,
        method: &str,
        handle: &Resource<Player>,
    ) -> wasmtime::Result<LivePlayerState> {
        let snap = self.player_snapshot_v2(handle)?;
        match self.require_live(method, HostQuery::PlayerGetState(snap.conn_id))? {
            HostReply::PlayerState(Some(live)) => Ok(*live),
            HostReply::PlayerState(None) => Err(wasmtime::format_err!(
                "{method}: player '{}' is no longer online",
                snap.name
            )),
            other => Err(unexpected_reply(method, other)),
        }
    }

    fn java_player_snapshot_v2(
        &self,
        handle: &Resource<JavaPlayer>,
    ) -> wasmtime::Result<PlayerSnapshot> {
        self.java_players
            .get(handle.rep())
            .cloned()
            .ok_or_else(|| wasmtime::format_err!("stale java-player handle"))
    }

    fn require_java_player_state_v2(
        &self,
        method: &str,
        handle: &Resource<JavaPlayer>,
    ) -> wasmtime::Result<LivePlayerState> {
        let snap = self.java_player_snapshot_v2(handle)?;
        match self.require_live(method, HostQuery::PlayerGetState(snap.conn_id))? {
            HostReply::PlayerState(Some(live)) => Ok(*live),
            HostReply::PlayerState(None) => Err(wasmtime::format_err!(
                "{method}: player '{}' is no longer online",
                snap.name
            )),
            other => Err(unexpected_reply(method, other)),
        }
    }

    fn require_player_bool_v2(&self, method: &str, query: HostQuery) -> wasmtime::Result<bool> {
        match self.require_live(method, query)? {
            HostReply::Bool(value) => Ok(value),
            other => Err(unexpected_reply(method, other)),
        }
    }

    fn player_raycast_block_v2(
        &self,
        method: &str,
        handle: &Resource<Player>,
        max_distance: f64,
        include_fluids: bool,
    ) -> wasmtime::Result<Option<RaycastBlockHit>> {
        let conn_id = self.player_snapshot_v2(handle)?.conn_id;
        match self.require_live(
            method,
            HostQuery::EntityRaycastBlock {
                target: EntityTarget::Player(conn_id),
                max_distance,
                include_fluids,
            },
        )? {
            HostReply::RaycastBlock(opt) => Ok(opt),
            other => Err(unexpected_reply(method, other)),
        }
    }
}

impl Host for PluginState {
    fn get_world_players(
        &mut self,
        world_ref: Resource<World>,
    ) -> wasmtime::Result<Vec<Resource<Player>>> {
        let world = take_v2_world(self, world_ref)?;
        match self.require_live(
            "player.get-world-players",
            HostQuery::GetPlayersInWorld(world.level_index),
        )? {
            HostReply::Players(players) => Ok(players
                .into_iter()
                .map(|p| push_v2_player(self, p))
                .collect()),
            other => Err(unexpected_reply("player.get-world-players", other)),
        }
    }
}

impl HostPlayer for PluginState {
    fn as_entity(&mut self, self_: Resource<Player>) -> wasmtime::Result<Resource<Entity>> {
        let snap = self.player_snapshot_v2(&self_)?;
        Ok(Resource::new_own(
            self.entities
                .insert(crate::plugin::state::EntityHandle::Player(snap)),
        ))
    }

    fn get_id(&mut self, self_: Resource<Player>) -> wasmtime::Result<Uuid> {
        Ok(wit_uuid_from_u128_v2(self.player_snapshot_v2(&self_)?.uuid))
    }

    fn get_name(&mut self, self_: Resource<Player>) -> wasmtime::Result<String> {
        Ok(self.player_snapshot_v2(&self_)?.name)
    }

    fn get_position(&mut self, self_: Resource<Player>) -> wasmtime::Result<(f64, f64, f64)> {
        Ok(self
            .require_player_state_v2("player.get-position", &self_)?
            .position)
    }

    fn get_yaw(&mut self, self_: Resource<Player>) -> wasmtime::Result<f32> {
        Ok(self.require_player_state_v2("player.get-yaw", &self_)?.yaw)
    }

    fn get_pitch(&mut self, self_: Resource<Player>) -> wasmtime::Result<f32> {
        Ok(self
            .require_player_state_v2("player.get-pitch", &self_)?
            .pitch)
    }

    fn get_world(&mut self, self_: Resource<Player>) -> wasmtime::Result<Resource<World>> {
        let live = self.require_player_state_v2("player.get-world", &self_)?;
        Ok(push_v2_world(
            self,
            WorldHandle {
                level_index: live.level_index,
                name: live.world_name,
            },
        ))
    }

    fn get_gamemode(&mut self, self_: Resource<Player>) -> wasmtime::Result<GameMode> {
        let live = self.require_player_state_v2("player.get-gamemode", &self_)?;
        Ok(game_mode_from_v2(live.game_mode))
    }

    fn get_locale(&mut self, self_: Resource<Player>) -> wasmtime::Result<String> {
        Ok(self
            .require_player_state_v2("player.get-locale", &self_)?
            .locale)
    }

    fn get_ping(&mut self, self_: Resource<Player>) -> wasmtime::Result<u32> {
        Ok(self
            .require_player_state_v2("player.get-ping", &self_)?
            .ping)
    }

    fn get_permission_level(
        &mut self,
        self_: Resource<Player>,
    ) -> wasmtime::Result<PermissionLevel> {
        let level = match self.query_live(HostQuery::PlayerGetState(
            self.player_snapshot_v2(&self_)?.conn_id,
        )) {
            Some(HostReply::PlayerState(Some(live))) => live.snapshot.op_level,
            _ => self.player_snapshot_v2(&self_)?.op_level,
        };
        Ok(permission_level_from_v2(level))
    }

    fn set_permission(
        &mut self,
        self_: Resource<Player>,
        node: String,
        value: bool,
    ) -> wasmtime::Result<()> {
        let conn_id = self.player_snapshot_v2(&self_)?.conn_id;
        require_live_unit_v2(
            self,
            "player.set-permission",
            HostQuery::PlayerSetPermission {
                conn_id,
                node,
                value: Some(value),
            },
        )
    }

    fn unset_permission(&mut self, self_: Resource<Player>, node: String) -> wasmtime::Result<()> {
        let conn_id = self.player_snapshot_v2(&self_)?.conn_id;
        require_live_unit_v2(
            self,
            "player.unset-permission",
            HostQuery::PlayerSetPermission {
                conn_id,
                node,
                value: None,
            },
        )
    }

    fn has_permission_set(
        &mut self,
        self_: Resource<Player>,
        node: String,
    ) -> wasmtime::Result<Option<bool>> {
        let conn_id = self.player_snapshot_v2(&self_)?.conn_id;
        match self.require_live(
            "player.has-permission-set",
            HostQuery::PlayerGetPermissionOverride { conn_id, node },
        )? {
            HostReply::OptBool(value) => Ok(value),
            other => Err(unexpected_reply("player.has-permission-set", other)),
        }
    }

    fn get_display_name(
        &mut self,
        self_: Resource<Player>,
    ) -> wasmtime::Result<Resource<TextComponent>> {
        let tag = match self.query_live(HostQuery::PlayerGetState(
            self.player_snapshot_v2(&self_)?.conn_id,
        )) {
            Some(HostReply::PlayerState(Some(live))) => live.snapshot.display_name,
            _ => self.player_snapshot_v2(&self_)?.display_name,
        };
        Ok(push_v2_text(self, PluginText::from_nbt_tag(tag)))
    }

    fn set_display_name(
        &mut self,
        self_: Resource<Player>,
        display_name: Resource<TextComponent>,
    ) -> wasmtime::Result<()> {
        let name = take_v2_text(self, display_name)?.to_nbt();
        let conn_id = self.player_snapshot_v2(&self_)?.conn_id;
        require_live_unit_v2(
            self,
            "player.set-display-name",
            HostQuery::PlayerSetDisplayName { conn_id, name },
        )
    }

    fn get_tab_list_name(
        &mut self,
        self_: Resource<Player>,
    ) -> wasmtime::Result<Option<Resource<TextComponent>>> {
        let live = self.require_player_state_v2("player.get-tab-list-name", &self_)?;
        Ok(live
            .tab_list_name
            .map(|tag| push_v2_text(self, PluginText::from_nbt_tag(tag))))
    }

    fn set_tab_list_name(
        &mut self,
        self_: Resource<Player>,
        name: Option<Resource<TextComponent>>,
    ) -> wasmtime::Result<()> {
        let tag = name
            .map(|tc| take_v2_text(self, tc).map(|t| t.to_nbt()))
            .transpose()?;
        let conn_id = self.player_snapshot_v2(&self_)?.conn_id;
        require_live_unit_v2(
            self,
            "player.set-tab-list-name",
            HostQuery::PlayerSetTabListName { conn_id, name: tag },
        )
    }

    fn add_custom_chat_completions(
        &mut self,
        self_: Resource<Player>,
        completions: Vec<String>,
    ) -> wasmtime::Result<()> {
        let conn_id = self.player_snapshot_v2(&self_)?.conn_id;
        match self.require_live(
            "player.add-custom-chat-completions",
            HostQuery::PlayerSendCustomChatCompletions {
                conn_id,
                action: 0,
                entries: completions,
            },
        )? {
            HostReply::Unit => Ok(()),
            HostReply::Result(Err(err)) => Err(wasmtime::format_err!("{err}")),
            other => Err(unexpected_reply(
                "player.add-custom-chat-completions",
                other,
            )),
        }
    }

    fn remove_custom_chat_completions(
        &mut self,
        self_: Resource<Player>,
        completions: Vec<String>,
    ) -> wasmtime::Result<()> {
        let conn_id = self.player_snapshot_v2(&self_)?.conn_id;
        match self.require_live(
            "player.remove-custom-chat-completions",
            HostQuery::PlayerSendCustomChatCompletions {
                conn_id,
                action: 1,
                entries: completions,
            },
        )? {
            HostReply::Unit => Ok(()),
            HostReply::Result(Err(err)) => Err(wasmtime::format_err!("{err}")),
            other => Err(unexpected_reply(
                "player.remove-custom-chat-completions",
                other,
            )),
        }
    }

    fn set_custom_chat_completions(
        &mut self,
        self_: Resource<Player>,
        completions: Vec<String>,
    ) -> wasmtime::Result<()> {
        let conn_id = self.player_snapshot_v2(&self_)?.conn_id;
        match self.require_live(
            "player.set-custom-chat-completions",
            HostQuery::PlayerSendCustomChatCompletions {
                conn_id,
                action: 2,
                entries: completions,
            },
        )? {
            HostReply::Unit => Ok(()),
            HostReply::Result(Err(err)) => Err(wasmtime::format_err!("{err}")),
            other => Err(unexpected_reply(
                "player.set-custom-chat-completions",
                other,
            )),
        }
    }

    fn send_system_message(
        &mut self,
        self_: Resource<Player>,
        text: Resource<TextComponent>,
        overlay: bool,
    ) -> wasmtime::Result<()> {
        let message = take_v2_text(self, text)?.to_nbt();
        let conn_id = self.player_snapshot_v2(&self_)?.conn_id;
        match self.query_live(HostQuery::PlayerSendSystemMessage {
            conn_id,
            message: message.clone(),
            overlay,
        }) {
            Some(HostReply::Unit) => Ok(()),
            Some(other) => Err(unexpected_reply("player.send-system-message", other)),
            None => {
                self.actions.push(HostAction::SendToPlayer {
                    conn_id,
                    message,
                    overlay,
                });
                Ok(())
            }
        }
    }

    fn set_tab_list_header_footer(
        &mut self,
        self_: Resource<Player>,
        header: Resource<TextComponent>,
        footer: Resource<TextComponent>,
    ) -> wasmtime::Result<()> {
        let header = take_v2_text(self, header)?.to_nbt();
        let footer = take_v2_text(self, footer)?.to_nbt();
        let conn_id = self.player_snapshot_v2(&self_)?.conn_id;
        require_live_unit_v2(
            self,
            "player.set-tab-list-header-footer",
            HostQuery::PlayerSetTabListHeaderFooter {
                conn_id,
                header,
                footer,
            },
        )
    }

    fn set_tab_list_order(&mut self, self_: Resource<Player>, order: i32) -> wasmtime::Result<()> {
        let conn_id = self.player_snapshot_v2(&self_)?.conn_id;
        require_live_unit_v2(
            self,
            "player.set-tab-list-order",
            HostQuery::PlayerSetTabListOrder { conn_id, order },
        )
    }

    fn set_tab_list_latency(
        &mut self,
        self_: Resource<Player>,
        latency: i32,
    ) -> wasmtime::Result<()> {
        let conn_id = self.player_snapshot_v2(&self_)?.conn_id;
        require_live_unit_v2(
            self,
            "player.set-tab-list-latency",
            HostQuery::PlayerSetTabListLatency { conn_id, latency },
        )
    }

    fn set_tab_list_listed(
        &mut self,
        self_: Resource<Player>,
        listed: bool,
    ) -> wasmtime::Result<()> {
        let conn_id = self.player_snapshot_v2(&self_)?.conn_id;
        require_live_unit_v2(
            self,
            "player.set-tab-list-listed",
            HostQuery::PlayerSetTabListListed { conn_id, listed },
        )
    }

    fn show_title(
        &mut self,
        self_: Resource<Player>,
        text: Resource<TextComponent>,
    ) -> wasmtime::Result<()> {
        let tag = take_v2_text(self, text)?.to_nbt();
        let conn_id = self.player_snapshot_v2(&self_)?.conn_id;
        require_live_unit_v2(
            self,
            "player.show-title",
            HostQuery::PlayerShowTitle {
                conn_id,
                kind: TitleKind::Title,
                text: tag,
            },
        )
    }

    fn show_subtitle(
        &mut self,
        self_: Resource<Player>,
        text: Resource<TextComponent>,
    ) -> wasmtime::Result<()> {
        let tag = take_v2_text(self, text)?.to_nbt();
        let conn_id = self.player_snapshot_v2(&self_)?.conn_id;
        require_live_unit_v2(
            self,
            "player.show-subtitle",
            HostQuery::PlayerShowTitle {
                conn_id,
                kind: TitleKind::Subtitle,
                text: tag,
            },
        )
    }

    fn show_actionbar(
        &mut self,
        self_: Resource<Player>,
        text: Resource<TextComponent>,
    ) -> wasmtime::Result<()> {
        let tag = take_v2_text(self, text)?.to_nbt();
        let conn_id = self.player_snapshot_v2(&self_)?.conn_id;
        require_live_unit_v2(
            self,
            "player.show-actionbar",
            HostQuery::PlayerShowTitle {
                conn_id,
                kind: TitleKind::ActionBar,
                text: tag,
            },
        )
    }

    fn send_title_animation(
        &mut self,
        self_: Resource<Player>,
        fade_in: i32,
        stay: i32,
        fade_out: i32,
    ) -> wasmtime::Result<()> {
        let conn_id = self.player_snapshot_v2(&self_)?.conn_id;
        require_live_unit_v2(
            self,
            "player.send-title-animation",
            HostQuery::PlayerSendTitleAnimation {
                conn_id,
                fade_in,
                stay,
                fade_out,
            },
        )
    }

    fn set_camera(
        &mut self,
        self_: Resource<Player>,
        entity: Option<Resource<Entity>>,
    ) -> wasmtime::Result<()> {
        let target = match entity {
            Some(ent) => {
                let handle = self
                    .entities
                    .remove(ent.rep())
                    .ok_or_else(|| wasmtime::format_err!("stale entity handle"))?;
                Some(handle_to_target(&handle))
            }
            None => None,
        };
        let conn_id = self.player_snapshot_v2(&self_)?.conn_id;
        require_live_unit_v2(
            self,
            "player.set-camera",
            HostQuery::PlayerSetCamera { conn_id, target },
        )
    }

    fn set_camera_entity_id(
        &mut self,
        self_: Resource<Player>,
        entity_id: u32,
    ) -> wasmtime::Result<()> {
        let conn_id = self.player_snapshot_v2(&self_)?.conn_id;
        let entity_id = i32::try_from(entity_id)
            .map_err(|_| wasmtime::format_err!("entity ID out of i32 range"))?;
        require_live_unit_v2(
            self,
            "player.set-camera-entity-id",
            HostQuery::PlayerSetCameraEntityId { conn_id, entity_id },
        )
    }

    fn get_camera_entity_id(&mut self, self_: Resource<Player>) -> wasmtime::Result<u32> {
        Ok(self
            .require_player_state_v2("player.get-camera-entity-id", &self_)?
            .camera_entity_id)
    }

    fn reset_camera(&mut self, self_: Resource<Player>) -> wasmtime::Result<()> {
        let conn_id = self.player_snapshot_v2(&self_)?.conn_id;
        require_live_unit_v2(
            self,
            "player.reset-camera",
            HostQuery::PlayerSetCamera {
                conn_id,
                target: None,
            },
        )
    }

    fn play_sound(
        &mut self,
        self_: Resource<Player>,
        sound: Sound,
        category: SoundCategory,
        volume: f32,
        pitch: f32,
    ) -> wasmtime::Result<()> {
        let conn_id = self.player_snapshot_v2(&self_)?.conn_id;
        require_live_unit_v2(
            self,
            "player.play-sound",
            HostQuery::PlayerPlaySound {
                conn_id,
                request: Box::new(SoundRequest {
                    sound_name: sound_name_v2(sound),
                    is_custom: false,
                    category: sound_category_id_v2(category),
                    pos: None,
                    volume,
                    pitch,
                }),
            },
        )
    }

    fn play_sound_at(
        &mut self,
        self_: Resource<Player>,
        pos: (f64, f64, f64),
        sound: Sound,
        category: SoundCategory,
        volume: f32,
        pitch: f32,
    ) -> wasmtime::Result<()> {
        let conn_id = self.player_snapshot_v2(&self_)?.conn_id;
        require_live_unit_v2(
            self,
            "player.play-sound-at",
            HostQuery::PlayerPlaySound {
                conn_id,
                request: Box::new(SoundRequest {
                    sound_name: sound_name_v2(sound),
                    is_custom: false,
                    category: sound_category_id_v2(category),
                    pos: Some([pos.0, pos.1, pos.2]),
                    volume,
                    pitch,
                }),
            },
        )
    }

    fn stop_sound(
        &mut self,
        self_: Resource<Player>,
        sound: Option<Sound>,
        category: Option<SoundCategory>,
    ) -> wasmtime::Result<()> {
        let conn_id = self.player_snapshot_v2(&self_)?.conn_id;
        require_live_unit_v2(
            self,
            "player.stop-sound",
            HostQuery::PlayerStopSound {
                conn_id,
                sound_name: sound.map(sound_name_v2),
                category: category.map(sound_category_id_v2),
            },
        )
    }

    fn play_custom_sound(
        &mut self,
        self_: Resource<Player>,
        sound_name: String,
        category: SoundCategory,
        volume: f32,
        pitch: f32,
    ) -> wasmtime::Result<()> {
        let conn_id = self.player_snapshot_v2(&self_)?.conn_id;
        require_live_unit_v2(
            self,
            "player.play-custom-sound",
            HostQuery::PlayerPlaySound {
                conn_id,
                request: Box::new(SoundRequest {
                    sound_name,
                    is_custom: true,
                    category: sound_category_id_v2(category),
                    pos: None,
                    volume,
                    pitch,
                }),
            },
        )
    }

    fn play_custom_sound_at(
        &mut self,
        self_: Resource<Player>,
        pos: (f64, f64, f64),
        sound_name: String,
        category: SoundCategory,
        volume: f32,
        pitch: f32,
    ) -> wasmtime::Result<()> {
        let conn_id = self.player_snapshot_v2(&self_)?.conn_id;
        require_live_unit_v2(
            self,
            "player.play-custom-sound-at",
            HostQuery::PlayerPlaySound {
                conn_id,
                request: Box::new(SoundRequest {
                    sound_name,
                    is_custom: true,
                    category: sound_category_id_v2(category),
                    pos: Some([pos.0, pos.1, pos.2]),
                    volume,
                    pitch,
                }),
            },
        )
    }

    fn stop_custom_sound(
        &mut self,
        self_: Resource<Player>,
        sound_name: Option<String>,
        category: Option<SoundCategory>,
    ) -> wasmtime::Result<()> {
        let conn_id = self.player_snapshot_v2(&self_)?.conn_id;
        require_live_unit_v2(
            self,
            "player.stop-custom-sound",
            HostQuery::PlayerStopSound {
                conn_id,
                sound_name,
                category: category.map(sound_category_id_v2),
            },
        )
    }

    fn stop_all_sounds(&mut self, self_: Resource<Player>) -> wasmtime::Result<()> {
        let conn_id = self.player_snapshot_v2(&self_)?.conn_id;
        require_live_unit_v2(
            self,
            "player.stop-all-sounds",
            HostQuery::PlayerStopAllSounds(conn_id),
        )
    }

    fn spawn_particles(
        &mut self,
        self_: Resource<Player>,
        particle: Particle,
        pos: (f64, f64, f64),
        count: u32,
        offset: (f64, f64, f64),
        max_speed: f32,
    ) -> wasmtime::Result<()> {
        let conn_id = self.player_snapshot_v2(&self_)?.conn_id;
        require_live_unit_v2(
            self,
            "player.spawn-particles",
            HostQuery::PlayerSpawnParticles {
                conn_id,
                request: Box::new(ParticleRequest {
                    particle_name: particle_name_v2(particle),
                    pos: [pos.0, pos.1, pos.2],
                    offset: [offset.0 as f32, offset.1 as f32, offset.2 as f32],
                    max_speed,
                    count: i32::try_from(count).unwrap_or(i32::MAX),
                }),
            },
        )
    }

    fn send_block_change(
        &mut self,
        self_: Resource<Player>,
        pos: BlockPos,
        block_id: u16,
    ) -> wasmtime::Result<()> {
        if DataBlockState::from_id(block_id).is_none() {
            return Err(wasmtime::format_err!("unknown block state id {block_id}"));
        }
        let conn_id = self.player_snapshot_v2(&self_)?.conn_id;
        require_live_unit_v2(
            self,
            "player.send-block-change",
            HostQuery::PlayerSendBlockChange {
                conn_id,
                pos: [pos.x, pos.y, pos.z],
                state_id: Some(block_id),
            },
        )
    }

    fn reset_block_change(
        &mut self,
        self_: Resource<Player>,
        pos: BlockPos,
    ) -> wasmtime::Result<()> {
        let conn_id = self.player_snapshot_v2(&self_)?.conn_id;
        require_live_unit_v2(
            self,
            "player.reset-block-change",
            HostQuery::PlayerSendBlockChange {
                conn_id,
                pos: [pos.x, pos.y, pos.z],
                state_id: None,
            },
        )
    }

    fn send_hurt_animation(&mut self, self_: Resource<Player>, yaw: f32) -> wasmtime::Result<()> {
        let conn_id = self.player_snapshot_v2(&self_)?.conn_id;
        require_live_unit_v2(
            self,
            "player.send-hurt-animation",
            HostQuery::PlayerSendHurtAnimation { conn_id, yaw },
        )
    }

    fn send_block_damage(
        &mut self,
        self_: Resource<Player>,
        pos: BlockPos,
        progress: f32,
    ) -> wasmtime::Result<()> {
        if !progress.is_finite() {
            return Err(wasmtime::format_err!(
                "invalid block damage progress {progress}"
            ));
        }
        let conn_id = self.player_snapshot_v2(&self_)?.conn_id;
        require_live_unit_v2(
            self,
            "player.send-block-damage",
            HostQuery::PlayerSendBlockDamage {
                conn_id,
                pos: [pos.x, pos.y, pos.z],
                progress,
            },
        )
    }

    fn look_at(
        &mut self,
        self_: Resource<Player>,
        target: (f64, f64, f64),
    ) -> wasmtime::Result<()> {
        let conn_id = self.player_snapshot_v2(&self_)?.conn_id;
        require_live_unit_v2(
            self,
            "player.look-at",
            HostQuery::PlayerLookAt {
                conn_id,
                target: [target.0, target.1, target.2],
            },
        )
    }

    fn open_book(&mut self, self_: Resource<Player>, hand: Hand) -> wasmtime::Result<()> {
        let conn_id = self.player_snapshot_v2(&self_)?.conn_id;
        require_live_unit_v2(
            self,
            "player.open-book",
            HostQuery::PlayerOpenBook {
                conn_id,
                hand: i32::from(matches!(hand, Hand::Left)),
            },
        )
    }

    fn open_sign_editor(
        &mut self,
        self_: Resource<Player>,
        pos: BlockPos,
        is_front_text: bool,
    ) -> wasmtime::Result<()> {
        let conn_id = self.player_snapshot_v2(&self_)?.conn_id;
        require_live_unit_v2(
            self,
            "player.open-sign-editor",
            HostQuery::PlayerOpenSignEditor {
                conn_id,
                pos: [pos.x, pos.y, pos.z],
                is_front_text,
            },
        )
    }

    fn set_velocity(
        &mut self,
        self_: Resource<Player>,
        velocity: (f64, f64, f64),
    ) -> wasmtime::Result<()> {
        if !velocity.0.is_finite() || !velocity.1.is_finite() || !velocity.2.is_finite() {
            return Err(wasmtime::format_err!("non-finite velocity component"));
        }
        let conn_id = self.player_snapshot_v2(&self_)?.conn_id;
        require_live_unit_v2(
            self,
            "player.set-velocity",
            HostQuery::PlayerSetVelocity {
                conn_id,
                velocity: [velocity.0, velocity.1, velocity.2],
            },
        )
    }

    fn apply_knockback(
        &mut self,
        self_: Resource<Player>,
        strength: f64,
        x: f64,
        z: f64,
    ) -> wasmtime::Result<()> {
        if !strength.is_finite() || !x.is_finite() || !z.is_finite() {
            return Err(wasmtime::format_err!("non-finite knockback parameter"));
        }
        let conn_id = self.player_snapshot_v2(&self_)?.conn_id;
        require_live_unit_v2(
            self,
            "player.apply-knockback",
            HostQuery::PlayerApplyKnockback {
                conn_id,
                strength,
                x,
                z,
            },
        )
    }

    fn is_sneaking(&mut self, self_: Resource<Player>) -> wasmtime::Result<bool> {
        Ok(self
            .require_player_state_v2("player.is-sneaking", &self_)?
            .sneaking)
    }

    fn set_sneaking(&mut self, self_: Resource<Player>, sneaking: bool) -> wasmtime::Result<()> {
        let conn_id = self.player_snapshot_v2(&self_)?.conn_id;
        require_live_unit_v2(
            self,
            "player.set-sneaking",
            HostQuery::PlayerSetSneaking { conn_id, sneaking },
        )
    }

    fn is_sprinting(&mut self, self_: Resource<Player>) -> wasmtime::Result<bool> {
        Ok(self
            .require_player_state_v2("player.is-sprinting", &self_)?
            .sprinting)
    }

    fn set_sprinting(&mut self, self_: Resource<Player>, sprinting: bool) -> wasmtime::Result<()> {
        let conn_id = self.player_snapshot_v2(&self_)?.conn_id;
        require_live_unit_v2(
            self,
            "player.set-sprinting",
            HostQuery::PlayerSetSprinting { conn_id, sprinting },
        )
    }

    fn is_on_ground(&mut self, self_: Resource<Player>) -> wasmtime::Result<bool> {
        Ok(self
            .require_player_state_v2("player.is-on-ground", &self_)?
            .on_ground)
    }

    fn is_sleeping(&mut self, self_: Resource<Player>) -> wasmtime::Result<bool> {
        Ok(self
            .require_player_state_v2("player.is-sleeping", &self_)?
            .sleeping)
    }

    fn is_sleeping_ignored(&mut self, _self_: Resource<Player>) -> wasmtime::Result<bool> {
        Err(unsupported("player.is-sleeping-ignored"))
    }

    fn set_sleeping_ignored(
        &mut self,
        _self_: Resource<Player>,
        _ignored: bool,
    ) -> wasmtime::Result<()> {
        Err(unsupported("player.set-sleeping-ignored"))
    }

    fn set_movement_locked(
        &mut self,
        self_: Resource<Player>,
        locked: bool,
    ) -> wasmtime::Result<()> {
        let conn_id = self.player_snapshot_v2(&self_)?.conn_id;
        require_live_unit_v2(
            self,
            "player.set-movement-locked",
            HostQuery::PlayerSetMovementLocked { conn_id, locked },
        )
    }

    fn is_movement_locked(&mut self, self_: Resource<Player>) -> wasmtime::Result<bool> {
        let conn_id = self.player_snapshot_v2(&self_)?.conn_id;
        self.require_player_bool_v2(
            "player.is-movement-locked",
            HostQuery::PlayerIsMovementLocked(conn_id),
        )
    }

    fn set_freeze_ticks(&mut self, self_: Resource<Player>, ticks: i32) -> wasmtime::Result<()> {
        let conn_id = self.player_snapshot_v2(&self_)?.conn_id;
        require_live_unit_v2(
            self,
            "player.set-freeze-ticks",
            HostQuery::PlayerSetFreezeTicks { conn_id, ticks },
        )
    }

    fn get_freeze_ticks(&mut self, self_: Resource<Player>) -> wasmtime::Result<i32> {
        Ok(self
            .require_player_state_v2("player.get-freeze-ticks", &self_)?
            .freeze_ticks)
    }

    fn set_server_links(
        &mut self,
        self_: Resource<Player>,
        links: Vec<ServerLink>,
    ) -> wasmtime::Result<()> {
        let wire = server_links_from_v2(self, links)?;
        let conn_id = self.player_snapshot_v2(&self_)?.conn_id;
        require_live_unit_v2(
            self,
            "player.set-server-links",
            HostQuery::PlayerSetServerLinks {
                conn_id,
                links: wire,
            },
        )
    }

    fn has_open_inventory(&mut self, _self_: Resource<Player>) -> wasmtime::Result<bool> {
        Err(unsupported("player.has-open-inventory"))
    }

    fn remove_effect(
        &mut self,
        self_: Resource<Player>,
        effect: StatusEffectType,
    ) -> wasmtime::Result<()> {
        let conn_id = self.player_snapshot_v2(&self_)?.conn_id;
        require_live_unit_v2(
            self,
            "player.remove-effect",
            HostQuery::PlayerRemoveEffect {
                conn_id,
                effect_name: status_effect_name_v2(effect).to_owned(),
            },
        )
    }

    fn clear_effects(&mut self, self_: Resource<Player>) -> wasmtime::Result<()> {
        let conn_id = self.player_snapshot_v2(&self_)?.conn_id;
        require_live_unit_v2(
            self,
            "player.clear-effects",
            HostQuery::PlayerClearEffects(conn_id),
        )
    }

    fn has_effect(
        &mut self,
        self_: Resource<Player>,
        effect: StatusEffectType,
    ) -> wasmtime::Result<bool> {
        let conn_id = self.player_snapshot_v2(&self_)?.conn_id;
        self.require_player_bool_v2(
            "player.has-effect",
            HostQuery::PlayerHasEffect {
                conn_id,
                effect_name: status_effect_name_v2(effect).to_owned(),
            },
        )
    }

    fn get_effect(
        &mut self,
        self_: Resource<Player>,
        effect: StatusEffectType,
    ) -> wasmtime::Result<Option<StatusEffectInstance>> {
        let conn_id = self.player_snapshot_v2(&self_)?.conn_id;
        match self.require_live(
            "player.get-effect",
            HostQuery::PlayerGetEffect {
                conn_id,
                effect_name: status_effect_name_v2(effect).to_owned(),
            },
        )? {
            HostReply::StatusEffect(None) => Ok(None),
            HostReply::StatusEffect(Some(wire)) => Ok(status_effect_from_name_v2(
                &wire.effect_name,
            )
            .map(|ty| StatusEffectInstance {
                effect_type: ty,
                duration: wire.duration,
                amplifier: wire.amplifier,
                ambient: wire.ambient,
                show_particles: wire.show_particles,
                show_icon: wire.show_icon,
            })),
            other => Err(unexpected_reply("player.get-effect", other)),
        }
    }

    fn get_active_effects(
        &mut self,
        self_: Resource<Player>,
    ) -> wasmtime::Result<Vec<StatusEffectInstance>> {
        let conn_id = self.player_snapshot_v2(&self_)?.conn_id;
        match self.require_live(
            "player.get-active-effects",
            HostQuery::PlayerGetActiveEffects(conn_id),
        )? {
            HostReply::StatusEffects(list) => Ok(list
                .into_iter()
                .filter_map(|wire| {
                    Some(StatusEffectInstance {
                        effect_type: status_effect_from_name_v2(&wire.effect_name)?,
                        duration: wire.duration,
                        amplifier: wire.amplifier,
                        ambient: wire.ambient,
                        show_particles: wire.show_particles,
                        show_icon: wire.show_icon,
                    })
                })
                .collect()),
            other => Err(unexpected_reply("player.get-active-effects", other)),
        }
    }

    fn get_post_effects(&mut self, _self_: Resource<Player>) -> wasmtime::Result<Vec<String>> {
        Err(unsupported("player.get-post-effects"))
    }

    fn has_post_effect(
        &mut self,
        _self_: Resource<Player>,
        _effect: String,
    ) -> wasmtime::Result<bool> {
        Err(unsupported("player.has-post-effect"))
    }

    fn get_statistic(
        &mut self,
        self_: Resource<Player>,
        category: StatisticCategory,
        stat_id: i32,
    ) -> wasmtime::Result<i32> {
        let conn_id = self.player_snapshot_v2(&self_)?.conn_id;
        match self.require_live(
            "player.get-statistic",
            HostQuery::PlayerGetStatistic {
                conn_id,
                category: statistic_category_id_v2(category),
                stat_id,
            },
        )? {
            HostReply::I32(value) => Ok(value),
            HostReply::Result(Err(err)) => {
                Err(wasmtime::format_err!("player.get-statistic: {err}"))
            }
            other => Err(unexpected_reply("player.get-statistic", other)),
        }
    }

    fn set_statistic(
        &mut self,
        self_: Resource<Player>,
        category: StatisticCategory,
        stat_id: i32,
        value: i32,
    ) -> wasmtime::Result<()> {
        let conn_id = self.player_snapshot_v2(&self_)?.conn_id;
        match self.require_live(
            "player.set-statistic",
            HostQuery::PlayerSetStatistic {
                conn_id,
                category: statistic_category_id_v2(category),
                stat_id,
                value,
            },
        )? {
            HostReply::Unit => Ok(()),
            HostReply::Result(Err(err)) => {
                Err(wasmtime::format_err!("player.set-statistic: {err}"))
            }
            other => Err(unexpected_reply("player.set-statistic", other)),
        }
    }

    fn increment_statistic(
        &mut self,
        self_: Resource<Player>,
        category: StatisticCategory,
        stat_id: i32,
        amount: i32,
    ) -> wasmtime::Result<()> {
        let current = self.get_statistic(Resource::new_borrow(self_.rep()), category, stat_id)?;
        self.set_statistic(self_, category, stat_id, current.saturating_add(amount))
    }

    fn get_custom_statistic(
        &mut self,
        self_: Resource<Player>,
        stat: CustomStatistic,
    ) -> wasmtime::Result<i32> {
        let conn_id = self.player_snapshot_v2(&self_)?.conn_id;
        match self.require_live(
            "player.get-custom-statistic",
            HostQuery::PlayerGetCustomStatistic {
                conn_id,
                stat_id: custom_statistic_id_v2(stat),
            },
        )? {
            HostReply::I32(value) => Ok(value),
            HostReply::Result(Err(err)) => {
                Err(wasmtime::format_err!("player.get-custom-statistic: {err}"))
            }
            other => Err(unexpected_reply("player.get-custom-statistic", other)),
        }
    }

    fn set_custom_statistic(
        &mut self,
        self_: Resource<Player>,
        stat: CustomStatistic,
        value: i32,
    ) -> wasmtime::Result<()> {
        let conn_id = self.player_snapshot_v2(&self_)?.conn_id;
        match self.require_live(
            "player.set-custom-statistic",
            HostQuery::PlayerSetCustomStatistic {
                conn_id,
                stat_id: custom_statistic_id_v2(stat),
                value,
            },
        )? {
            HostReply::Unit => Ok(()),
            HostReply::Result(Err(err)) => {
                Err(wasmtime::format_err!("player.set-custom-statistic: {err}"))
            }
            other => Err(unexpected_reply("player.set-custom-statistic", other)),
        }
    }

    fn increment_custom_statistic(
        &mut self,
        self_: Resource<Player>,
        stat: CustomStatistic,
        amount: i32,
    ) -> wasmtime::Result<()> {
        let current = self.get_custom_statistic(Resource::new_borrow(self_.rep()), stat)?;
        self.set_custom_statistic(self_, stat, current.saturating_add(amount))
    }

    fn send_stats(&mut self, self_: Resource<Player>) -> wasmtime::Result<()> {
        let conn_id = self.player_snapshot_v2(&self_)?.conn_id;
        require_live_unit_v2(
            self,
            "player.send-stats",
            HostQuery::PlayerSendStats(conn_id),
        )
    }

    fn get_team(&mut self, self_: Resource<Player>) -> wasmtime::Result<Option<String>> {
        Ok(self
            .require_player_state_v2("player.get-team", &self_)?
            .team)
    }

    fn start_cooldown(
        &mut self,
        self_: Resource<Player>,
        group: String,
        duration_ticks: i32,
    ) -> wasmtime::Result<()> {
        let conn_id = self.player_snapshot_v2(&self_)?.conn_id;
        require_live_unit_v2(
            self,
            "player.start-cooldown",
            HostQuery::PlayerStartCooldown {
                conn_id,
                group,
                ticks: duration_ticks,
            },
        )
    }

    fn get_cooldown(&mut self, self_: Resource<Player>, group: String) -> wasmtime::Result<f32> {
        let conn_id = self.player_snapshot_v2(&self_)?.conn_id;
        match self.require_live(
            "player.get-cooldown",
            HostQuery::PlayerGetCooldown { conn_id, group },
        )? {
            HostReply::F32(v) => Ok(v),
            other => Err(unexpected_reply("player.get-cooldown", other)),
        }
    }

    fn is_on_cooldown(&mut self, self_: Resource<Player>, group: String) -> wasmtime::Result<bool> {
        Ok(self.get_cooldown(self_, group)? > 0.0)
    }

    fn set_allow_flight(&mut self, self_: Resource<Player>, allowed: bool) -> wasmtime::Result<()> {
        let conn_id = self.player_snapshot_v2(&self_)?.conn_id;
        require_live_unit_v2(
            self,
            "player.set-allow-flight",
            HostQuery::PlayerSetAbilities {
                conn_id,
                update: Box::new(AbilitiesUpdate {
                    allow_flying: Some(allowed),
                    ..AbilitiesUpdate::default()
                }),
            },
        )
    }

    fn set_fly_speed(&mut self, self_: Resource<Player>, speed: f32) -> wasmtime::Result<()> {
        if !speed.is_finite() {
            return Err(wasmtime::format_err!("invalid fly speed {speed}"));
        }
        let conn_id = self.player_snapshot_v2(&self_)?.conn_id;
        require_live_unit_v2(
            self,
            "player.set-fly-speed",
            HostQuery::PlayerSetAbilities {
                conn_id,
                update: Box::new(AbilitiesUpdate {
                    fly_speed: Some(speed),
                    ..AbilitiesUpdate::default()
                }),
            },
        )
    }

    fn set_walk_speed(&mut self, self_: Resource<Player>, speed: f32) -> wasmtime::Result<()> {
        if !speed.is_finite() {
            return Err(wasmtime::format_err!("invalid walk speed {speed}"));
        }
        let conn_id = self.player_snapshot_v2(&self_)?.conn_id;
        require_live_unit_v2(
            self,
            "player.set-walk-speed",
            HostQuery::PlayerSetAbilities {
                conn_id,
                update: Box::new(AbilitiesUpdate {
                    walk_speed: Some(speed),
                    ..AbilitiesUpdate::default()
                }),
            },
        )
    }

    fn set_invulnerable(
        &mut self,
        self_: Resource<Player>,
        invulnerable: bool,
    ) -> wasmtime::Result<()> {
        let conn_id = self.player_snapshot_v2(&self_)?.conn_id;
        require_live_unit_v2(
            self,
            "player.set-invulnerable",
            HostQuery::PlayerSetAbilities {
                conn_id,
                update: Box::new(AbilitiesUpdate {
                    invulnerable: Some(invulnerable),
                    ..AbilitiesUpdate::default()
                }),
            },
        )
    }

    fn get_inventory(
        &mut self,
        self_: Resource<Player>,
    ) -> wasmtime::Result<Resource<PlayerInventory>> {
        let conn_id = self.player_snapshot_v2(&self_)?.conn_id;
        Ok(Resource::new_own(self.player_inventories.insert(conn_id)))
    }

    fn get_ender_chest(
        &mut self,
        self_: Resource<Player>,
    ) -> wasmtime::Result<Resource<Inventory>> {
        let conn_id = self.player_snapshot_v2(&self_)?.conn_id;
        Ok(Resource::new_own(
            self.inventories
                .insert(InventoryTarget::PlayerEnder(conn_id)),
        ))
    }

    fn get_selected_slot(&mut self, self_: Resource<Player>) -> wasmtime::Result<u8> {
        Ok(self
            .require_player_state_v2("player.get-selected-slot", &self_)?
            .selected_slot)
    }

    fn get_item_in_hand(
        &mut self,
        self_: Resource<Player>,
        hand: Hand,
    ) -> wasmtime::Result<Option<Resource<WitItemStack>>> {
        let conn_id = self.player_snapshot_v2(&self_)?.conn_id;
        query_equip_get_v2(
            self,
            "player.get-item-in-hand",
            conn_id,
            equip_slot_from_hand_v2(hand),
        )
    }

    fn get_inventory_item(
        &mut self,
        self_: Resource<Player>,
        slot: u8,
    ) -> wasmtime::Result<Option<Resource<WitItemStack>>> {
        let conn_id = self.player_snapshot_v2(&self_)?.conn_id;
        query_inventory_get_item_v2(
            self,
            "player.get-inventory-item",
            InventoryTarget::PlayerMain(conn_id),
            u32::from(slot),
        )
    }

    fn can_harvest_block(
        &mut self,
        _self_: Resource<Player>,
        _pos: BlockPos,
    ) -> wasmtime::Result<bool> {
        Err(unsupported("player.can-harvest-block"))
    }

    fn get_mining_speed(
        &mut self,
        _self_: Resource<Player>,
        _pos: BlockPos,
    ) -> wasmtime::Result<f32> {
        Err(unsupported("player.get-mining-speed"))
    }

    fn get_ender_chest_item(
        &mut self,
        self_: Resource<Player>,
        slot: u8,
    ) -> wasmtime::Result<Option<Resource<WitItemStack>>> {
        let conn_id = self.player_snapshot_v2(&self_)?.conn_id;
        query_inventory_get_item_v2(
            self,
            "player.get-ender-chest-item",
            InventoryTarget::PlayerEnder(conn_id),
            u32::from(slot),
        )
    }

    fn get_health(&mut self, self_: Resource<Player>) -> wasmtime::Result<f32> {
        Ok(self
            .require_player_state_v2("player.get-health", &self_)?
            .health)
    }

    fn set_health(&mut self, self_: Resource<Player>, health: f32) -> wasmtime::Result<()> {
        if !health.is_finite() {
            return Err(wasmtime::format_err!("invalid player health {health}"));
        }
        let conn_id = self.player_snapshot_v2(&self_)?.conn_id;
        require_live_unit_v2(
            self,
            "player.set-health",
            HostQuery::PlayerSetHealth { conn_id, health },
        )
    }

    fn get_max_health(&mut self, self_: Resource<Player>) -> wasmtime::Result<f32> {
        Ok(self
            .require_player_state_v2("player.get-max-health", &self_)?
            .max_health)
    }

    fn set_max_health(&mut self, self_: Resource<Player>, max_health: f32) -> wasmtime::Result<()> {
        if !max_health.is_finite() || max_health <= 0.0 {
            return Err(wasmtime::format_err!(
                "invalid player max health {max_health}"
            ));
        }
        let conn_id = self.player_snapshot_v2(&self_)?.conn_id;
        require_live_unit_v2(
            self,
            "player.set-max-health",
            HostQuery::PlayerSetMaxHealth {
                conn_id,
                max_health,
            },
        )
    }

    fn get_food_level(&mut self, self_: Resource<Player>) -> wasmtime::Result<u8> {
        Ok(self
            .require_player_state_v2("player.get-food-level", &self_)?
            .food_level)
    }

    fn get_saturation(&mut self, self_: Resource<Player>) -> wasmtime::Result<f32> {
        Ok(self
            .require_player_state_v2("player.get-saturation", &self_)?
            .saturation)
    }

    fn set_saturation(&mut self, self_: Resource<Player>, saturation: f32) -> wasmtime::Result<()> {
        if !saturation.is_finite() {
            return Err(wasmtime::format_err!(
                "invalid player saturation {saturation}"
            ));
        }
        let conn_id = self.player_snapshot_v2(&self_)?.conn_id;
        require_live_unit_v2(
            self,
            "player.set-saturation",
            HostQuery::PlayerSetFood {
                conn_id,
                level: None,
                saturation: Some(saturation.max(0.0)),
                exhaustion: None,
            },
        )
    }

    fn get_exhaustion(&mut self, self_: Resource<Player>) -> wasmtime::Result<f32> {
        Ok(self
            .require_player_state_v2("player.get-exhaustion", &self_)?
            .exhaustion)
    }

    fn set_exhaustion(&mut self, self_: Resource<Player>, exhaustion: f32) -> wasmtime::Result<()> {
        if !exhaustion.is_finite() {
            return Err(wasmtime::format_err!(
                "invalid player exhaustion {exhaustion}"
            ));
        }
        let conn_id = self.player_snapshot_v2(&self_)?.conn_id;
        require_live_unit_v2(
            self,
            "player.set-exhaustion",
            HostQuery::PlayerSetFood {
                conn_id,
                level: None,
                saturation: None,
                exhaustion: Some(exhaustion.max(0.0)),
            },
        )
    }

    fn get_absorption(&mut self, self_: Resource<Player>) -> wasmtime::Result<f32> {
        Ok(self
            .require_player_state_v2("player.get-absorption", &self_)?
            .absorption)
    }

    fn set_absorption(&mut self, self_: Resource<Player>, absorption: f32) -> wasmtime::Result<()> {
        if !absorption.is_finite() {
            return Err(wasmtime::format_err!(
                "invalid player absorption {absorption}"
            ));
        }
        let conn_id = self.player_snapshot_v2(&self_)?.conn_id;
        require_live_unit_v2(
            self,
            "player.set-absorption",
            HostQuery::PlayerSetAbsorption {
                conn_id,
                amount: absorption.max(0.0),
            },
        )
    }

    fn get_experience_level(&mut self, self_: Resource<Player>) -> wasmtime::Result<i32> {
        Ok(self
            .require_player_state_v2("player.get-experience-level", &self_)?
            .exp_level)
    }

    fn get_experience_progress(&mut self, self_: Resource<Player>) -> wasmtime::Result<f32> {
        Ok(self
            .require_player_state_v2("player.get-experience-progress", &self_)?
            .exp_progress)
    }

    fn get_experience_points(&mut self, self_: Resource<Player>) -> wasmtime::Result<i32> {
        Ok(self
            .require_player_state_v2("player.get-experience-points", &self_)?
            .exp_points)
    }

    fn get_exp_to_level(&mut self, self_: Resource<Player>) -> wasmtime::Result<i32> {
        Ok(self
            .require_player_state_v2("player.get-exp-to-level", &self_)?
            .exp_to_level)
    }

    fn is_flying(&mut self, self_: Resource<Player>) -> wasmtime::Result<bool> {
        Ok(self
            .require_player_state_v2("player.is-flying", &self_)?
            .flying)
    }

    fn set_flying(&mut self, self_: Resource<Player>, flying: bool) -> wasmtime::Result<()> {
        let conn_id = self.player_snapshot_v2(&self_)?.conn_id;
        require_live_unit_v2(
            self,
            "player.set-flying",
            HostQuery::PlayerSetAbilities {
                conn_id,
                update: Box::new(AbilitiesUpdate {
                    flying: Some(flying),
                    ..AbilitiesUpdate::default()
                }),
            },
        )
    }

    fn get_abilities(&mut self, self_: Resource<Player>) -> wasmtime::Result<PlayerAbilities> {
        let live = self.require_player_state_v2("player.get-abilities", &self_)?;
        Ok(PlayerAbilities {
            invulnerable: live.invulnerable,
            flying: live.flying,
            allow_flying: live.allow_flying,
            creative: live.creative,
            allow_modify_world: live.allow_modify_world,
            fly_speed: live.fly_speed,
            walk_speed: live.walk_speed,
        })
    }

    fn set_abilities(
        &mut self,
        self_: Resource<Player>,
        abilities: PlayerAbilities,
    ) -> wasmtime::Result<()> {
        if !abilities.fly_speed.is_finite() || !abilities.walk_speed.is_finite() {
            return Err(wasmtime::format_err!("invalid player ability speed"));
        }
        let conn_id = self.player_snapshot_v2(&self_)?.conn_id;
        require_live_unit_v2(
            self,
            "player.set-abilities",
            HostQuery::PlayerSetAbilities {
                conn_id,
                update: Box::new(AbilitiesUpdate {
                    invulnerable: Some(abilities.invulnerable),
                    flying: Some(abilities.flying),
                    allow_flying: Some(abilities.allow_flying),
                    creative: Some(abilities.creative),
                    allow_modify_world: Some(abilities.allow_modify_world),
                    fly_speed: Some(abilities.fly_speed),
                    walk_speed: Some(abilities.walk_speed),
                }),
            },
        )
    }

    fn get_ip(&mut self, self_: Resource<Player>) -> wasmtime::Result<String> {
        Ok(self.require_player_state_v2("player.get-ip", &self_)?.ip)
    }

    fn get_skin(&mut self, self_: Resource<Player>) -> wasmtime::Result<Option<PlayerSkin>> {
        let conn_id = self.player_snapshot_v2(&self_)?.conn_id;
        match self.require_live("player.get-skin", HostQuery::PlayerGetSkin(conn_id))? {
            HostReply::Skin(opt) => {
                Ok(opt.map(|(value, signature)| PlayerSkin { value, signature }))
            }
            other => Err(unexpected_reply("player.get-skin", other)),
        }
    }

    fn set_skin(&mut self, self_: Resource<Player>, skin: PlayerSkin) -> wasmtime::Result<()> {
        let conn_id = self.player_snapshot_v2(&self_)?.conn_id;
        require_live_unit_v2(
            self,
            "player.set-skin",
            HostQuery::PlayerSetSkin {
                conn_id,
                value: skin.value,
                signature: skin.signature,
            },
        )
    }

    fn get_skin_parts(&mut self, self_: Resource<Player>) -> wasmtime::Result<SkinParts> {
        let bits = self
            .require_player_state_v2("player.get-skin-parts", &self_)?
            .skin_parts;
        Ok(skin_parts_from_u8_v2(bits))
    }

    fn set_skin_parts(
        &mut self,
        self_: Resource<Player>,
        parts: SkinParts,
    ) -> wasmtime::Result<()> {
        let conn_id = self.player_snapshot_v2(&self_)?.conn_id;
        require_live_unit_v2(
            self,
            "player.set-skin-parts",
            HostQuery::PlayerSetSkinParts {
                conn_id,
                parts: skin_parts_to_u8_v2(parts),
            },
        )
    }

    fn set_player_time(
        &mut self,
        self_: Resource<Player>,
        time: u64,
        relative: bool,
    ) -> wasmtime::Result<()> {
        let conn_id = self.player_snapshot_v2(&self_)?.conn_id;
        require_live_unit_v2(
            self,
            "player.set-player-time",
            HostQuery::PlayerSetTime {
                conn_id,
                time,
                relative,
            },
        )
    }

    fn reset_player_time(&mut self, self_: Resource<Player>) -> wasmtime::Result<()> {
        let conn_id = self.player_snapshot_v2(&self_)?.conn_id;
        require_live_unit_v2(
            self,
            "player.reset-player-time",
            HostQuery::PlayerResetTime(conn_id),
        )
    }

    fn get_player_time(&mut self, self_: Resource<Player>) -> wasmtime::Result<Option<u64>> {
        let conn_id = self.player_snapshot_v2(&self_)?.conn_id;
        match self.require_live("player.get-player-time", HostQuery::PlayerGetTime(conn_id))? {
            HostReply::PlayerTime(value) => Ok(value.map(|(time, _)| time)),
            other => Err(unexpected_reply("player.get-player-time", other)),
        }
    }

    fn is_player_time_relative(&mut self, self_: Resource<Player>) -> wasmtime::Result<bool> {
        let conn_id = self.player_snapshot_v2(&self_)?.conn_id;
        match self.require_live(
            "player.is-player-time-relative",
            HostQuery::PlayerGetTime(conn_id),
        )? {
            HostReply::PlayerTime(value) => Ok(value.is_some_and(|(_, relative)| relative)),
            other => Err(unexpected_reply("player.is-player-time-relative", other)),
        }
    }

    fn set_player_weather(
        &mut self,
        self_: Resource<Player>,
        weather: PlayerWeather,
    ) -> wasmtime::Result<()> {
        let conn_id = self.player_snapshot_v2(&self_)?.conn_id;
        require_live_unit_v2(
            self,
            "player.set-player-weather",
            HostQuery::PlayerSetWeather {
                conn_id,
                rain: matches!(weather, PlayerWeather::Downfall),
            },
        )
    }

    fn reset_player_weather(&mut self, self_: Resource<Player>) -> wasmtime::Result<()> {
        let conn_id = self.player_snapshot_v2(&self_)?.conn_id;
        require_live_unit_v2(
            self,
            "player.reset-player-weather",
            HostQuery::PlayerResetWeather(conn_id),
        )
    }

    fn get_player_weather(
        &mut self,
        self_: Resource<Player>,
    ) -> wasmtime::Result<Option<PlayerWeather>> {
        let conn_id = self.player_snapshot_v2(&self_)?.conn_id;
        match self.require_live(
            "player.get-player-weather",
            HostQuery::PlayerGetWeather(conn_id),
        )? {
            HostReply::OptBool(None) => Ok(None),
            HostReply::OptBool(Some(true)) => Ok(Some(PlayerWeather::Downfall)),
            HostReply::OptBool(Some(false)) => Ok(Some(PlayerWeather::Clear)),
            other => Err(unexpected_reply("player.get-player-weather", other)),
        }
    }

    fn set_compass_target(
        &mut self,
        self_: Resource<Player>,
        pos: (f64, f64, f64),
    ) -> wasmtime::Result<()> {
        let conn_id = self.player_snapshot_v2(&self_)?.conn_id;
        require_live_unit_v2(
            self,
            "player.set-compass-target",
            HostQuery::PlayerSetCompassTarget {
                conn_id,
                pos: [pos.0, pos.1, pos.2],
            },
        )
    }

    fn get_compass_target(&mut self, self_: Resource<Player>) -> wasmtime::Result<(f64, f64, f64)> {
        let conn_id = self.player_snapshot_v2(&self_)?.conn_id;
        match self.require_live(
            "player.get-compass-target",
            HostQuery::PlayerGetCompassTarget(conn_id),
        )? {
            HostReply::Position([x, y, z]) => Ok((x, y, z)),
            other => Err(unexpected_reply("player.get-compass-target", other)),
        }
    }

    fn set_respawn_location(
        &mut self,
        self_: Resource<Player>,
        pos: (f64, f64, f64),
    ) -> wasmtime::Result<()> {
        let conn_id = self.player_snapshot_v2(&self_)?.conn_id;
        require_live_unit_v2(
            self,
            "player.set-respawn-location",
            HostQuery::PlayerSetRespawnLocation {
                conn_id,
                pos: [pos.0, pos.1, pos.2],
            },
        )
    }

    fn get_respawn_location(
        &mut self,
        self_: Resource<Player>,
    ) -> wasmtime::Result<Option<(f64, f64, f64)>> {
        let conn_id = self.player_snapshot_v2(&self_)?.conn_id;
        match self.require_live(
            "player.get-respawn-location",
            HostQuery::PlayerGetRespawnLocation(conn_id),
        )? {
            HostReply::OptPosition(opt) => Ok(opt.map(|[x, y, z]| (x, y, z))),
            other => Err(unexpected_reply("player.get-respawn-location", other)),
        }
    }

    fn get_last_death_location(
        &mut self,
        self_: Resource<Player>,
    ) -> wasmtime::Result<Option<(String, BlockPos)>> {
        let live = self.require_player_state_v2("player.get-last-death-location", &self_)?;
        Ok(live
            .last_death
            .map(|(dim, [x, y, z])| (dim, BlockPos { x, y, z })))
    }

    fn get_client_view_distance(&mut self, self_: Resource<Player>) -> wasmtime::Result<u8> {
        Ok(self
            .require_player_state_v2("player.get-client-view-distance", &self_)?
            .view_distance)
    }

    fn hide_player(
        &mut self,
        self_: Resource<Player>,
        other: Resource<Player>,
    ) -> wasmtime::Result<()> {
        let viewer = self.player_snapshot_v2(&self_)?.conn_id;
        let target = take_v2_player(self, other)?.conn_id;
        require_live_unit_v2(
            self,
            "player.hide-player",
            HostQuery::PlayerHidePlayer { viewer, target },
        )
    }

    fn show_player(
        &mut self,
        self_: Resource<Player>,
        other: Resource<Player>,
    ) -> wasmtime::Result<()> {
        let viewer = self.player_snapshot_v2(&self_)?.conn_id;
        let target = take_v2_player(self, other)?.conn_id;
        require_live_unit_v2(
            self,
            "player.show-player",
            HostQuery::PlayerShowPlayer { viewer, target },
        )
    }

    fn can_see(
        &mut self,
        self_: Resource<Player>,
        other: Resource<Player>,
    ) -> wasmtime::Result<bool> {
        let viewer = self.player_snapshot_v2(&self_)?.conn_id;
        let target = take_v2_player(self, other)?.conn_id;
        self.require_player_bool_v2("player.can-see", HostQuery::PlayerCanSee { viewer, target })
    }

    fn can_see_player(
        &mut self,
        self_: Resource<Player>,
        other: Resource<Player>,
    ) -> wasmtime::Result<bool> {
        self.can_see(self_, other)
    }

    fn set_tab_list_ping(
        &mut self,
        self_: Resource<Player>,
        latency_ms: i32,
    ) -> wasmtime::Result<()> {
        let conn_id = self.player_snapshot_v2(&self_)?.conn_id;
        require_live_unit_v2(
            self,
            "player.set-tab-list-ping",
            HostQuery::PlayerSetTabListLatency {
                conn_id,
                latency: latency_ms,
            },
        )
    }

    fn set_item_cooldown(
        &mut self,
        self_: Resource<Player>,
        item_id: String,
        ticks: i32,
    ) -> wasmtime::Result<()> {
        let conn_id = self.player_snapshot_v2(&self_)?.conn_id;
        require_live_unit_v2(
            self,
            "player.set-item-cooldown",
            HostQuery::PlayerSetItemCooldown {
                conn_id,
                item_id,
                ticks,
            },
        )
    }

    fn get_item_cooldown(
        &mut self,
        self_: Resource<Player>,
        item_id: String,
    ) -> wasmtime::Result<Option<i32>> {
        let conn_id = self.player_snapshot_v2(&self_)?.conn_id;
        match self.require_live(
            "player.get-item-cooldown",
            HostQuery::PlayerGetItemCooldown { conn_id, item_id },
        )? {
            HostReply::OptI32(value) => Ok(value),
            other => Err(unexpected_reply("player.get-item-cooldown", other)),
        }
    }

    fn has_item_cooldown(
        &mut self,
        self_: Resource<Player>,
        item_id: String,
    ) -> wasmtime::Result<bool> {
        Ok(self
            .get_item_cooldown(self_, item_id)?
            .is_some_and(|ticks| ticks > 0))
    }

    fn ray_trace_block(
        &mut self,
        self_: Resource<Player>,
        max_distance: f64,
        include_fluids: bool,
    ) -> wasmtime::Result<Option<RayTraceBlockResult>> {
        if !max_distance.is_finite() || max_distance < 0.0 {
            return Err(wasmtime::format_err!(
                "invalid ray trace distance {max_distance}"
            ));
        }
        Ok(self
            .player_raycast_block_v2(
                "player.ray-trace-block",
                &self_,
                max_distance,
                include_fluids,
            )?
            .map(ray_block_hit_to_v2))
    }

    fn ray_trace_entity(
        &mut self,
        self_: Resource<Player>,
        max_distance: f64,
    ) -> wasmtime::Result<Option<RayTraceEntityResult>> {
        if !max_distance.is_finite() || max_distance < 0.0 {
            return Err(wasmtime::format_err!(
                "invalid ray trace distance {max_distance}"
            ));
        }
        let conn_id = self.player_snapshot_v2(&self_)?.conn_id;
        match self.require_live(
            "player.ray-trace-entity",
            HostQuery::EntityRaycastEntity {
                target: EntityTarget::Player(conn_id),
                max_distance,
            },
        )? {
            HostReply::RaycastEntities(hits) => Ok(hits
                .into_iter()
                .next()
                .map(|h| ray_entity_hit_to_v2(self, h))),
            other => Err(unexpected_reply("player.ray-trace-entity", other)),
        }
    }

    fn get_target_entity(
        &mut self,
        self_: Resource<Player>,
        max_distance: f64,
    ) -> wasmtime::Result<Option<Resource<Entity>>> {
        Ok(self
            .ray_trace_entity(self_, max_distance)?
            .map(|hit| hit.entity))
    }

    fn get_target_block(
        &mut self,
        self_: Resource<Player>,
        max_distance: u32,
    ) -> wasmtime::Result<Option<(f64, f64, f64)>> {
        Ok(self
            .player_raycast_block_v2(
                "player.get-target-block",
                &self_,
                f64::from(max_distance),
                false,
            )?
            .map(|hit| {
                (
                    f64::from(hit.pos[0]),
                    f64::from(hit.pos[1]),
                    f64::from(hit.pos[2]),
                )
            }))
    }

    fn get_target_block_exact(
        &mut self,
        self_: Resource<Player>,
        max_distance: f64,
        include_fluids: bool,
    ) -> wasmtime::Result<Option<RayTraceBlockResult>> {
        if !max_distance.is_finite() || max_distance < 0.0 {
            return Err(wasmtime::format_err!(
                "invalid target block distance {max_distance}"
            ));
        }
        Ok(self
            .player_raycast_block_v2(
                "player.get-target-block-exact",
                &self_,
                max_distance,
                include_fluids,
            )?
            .map(ray_block_hit_to_v2))
    }

    fn launch_projectile(
        &mut self,
        self_: Resource<Player>,
        kind: ProjectileType,
    ) -> wasmtime::Result<Option<Resource<Entity>>> {
        let conn_id = self.player_snapshot_v2(&self_)?.conn_id;
        match self.require_live(
            "player.launch-projectile",
            HostQuery::PlayerLaunchProjectile {
                conn_id,
                entity_type: projectile_type_name_v2(kind).to_owned(),
            },
        )? {
            HostReply::Entity(opt) => Ok(opt.map(|snap| push_v2_entity_from_snapshot(self, &snap))),
            other => Err(unexpected_reply("player.launch-projectile", other)),
        }
    }

    fn get_advancement_progress(
        &mut self,
        _self_: Resource<Player>,
        _advancement_id: String,
    ) -> wasmtime::Result<Option<AdvancementProgress>> {
        Err(unsupported("player.get-advancement-progress"))
    }

    fn revoke_advancement_criterion(
        &mut self,
        _self_: Resource<Player>,
        _advancement_id: String,
        _criterion: String,
    ) -> wasmtime::Result<bool> {
        Err(unsupported("player.revoke-advancement-criterion"))
    }

    fn revoke_advancement(
        &mut self,
        _self_: Resource<Player>,
        _advancement_id: String,
    ) -> wasmtime::Result<bool> {
        Err(unsupported("player.revoke-advancement"))
    }

    fn has_advancement(
        &mut self,
        _self_: Resource<Player>,
        _advancement_id: String,
    ) -> wasmtime::Result<bool> {
        Err(unsupported("player.has-advancement"))
    }

    fn get_completed_advancements(
        &mut self,
        _self_: Resource<Player>,
    ) -> wasmtime::Result<Vec<String>> {
        Err(unsupported("player.get-completed-advancements"))
    }

    fn get_selected_advancement_tab(
        &mut self,
        _self_: Resource<Player>,
    ) -> wasmtime::Result<Option<String>> {
        Err(unsupported("player.get-selected-advancement-tab"))
    }

    fn set_selected_advancement_tab(
        &mut self,
        _self_: Resource<Player>,
        _tab_id: Option<String>,
    ) -> wasmtime::Result<()> {
        Err(unsupported("player.set-selected-advancement-tab"))
    }

    fn as_java(
        &mut self,
        self_: Resource<Player>,
    ) -> wasmtime::Result<Option<Resource<JavaPlayer>>> {
        let snap = self.player_snapshot_v2(&self_)?;
        Ok(Some(Resource::new_own(self.java_players.insert(snap))))
    }

    fn as_bedrock(
        &mut self,
        _self_: Resource<Player>,
    ) -> wasmtime::Result<Option<Resource<BedrockPlayer>>> {
        Ok(None)
    }

    fn get_port(&mut self, self_: Resource<Player>) -> wasmtime::Result<u16> {
        Ok(self
            .require_player_state_v2("player.get-port", &self_)?
            .port)
    }

    fn clear_display_name(&mut self, self_: Resource<Player>) -> wasmtime::Result<()> {
        let conn_id = self.player_snapshot_v2(&self_)?.conn_id;
        require_live_unit_v2(
            self,
            "player.clear-display-name",
            HostQuery::PlayerClearDisplayName(conn_id),
        )
    }

    fn send_health(&mut self, self_: Resource<Player>) -> wasmtime::Result<()> {
        let conn_id = self.player_snapshot_v2(&self_)?.conn_id;
        require_live_unit_v2(
            self,
            "player.send-health",
            HostQuery::PlayerSendHealth(conn_id),
        )
    }

    fn reset_title(&mut self, self_: Resource<Player>) -> wasmtime::Result<()> {
        let conn_id = self.player_snapshot_v2(&self_)?.conn_id;
        require_live_unit_v2(
            self,
            "player.reset-title",
            HostQuery::PlayerResetTitle(conn_id),
        )
    }

    fn sleep(&mut self, _self_: Resource<Player>, _pos: BlockPos) -> wasmtime::Result<()> {
        Err(unsupported("player.sleep"))
    }

    fn clear_respawn_location(&mut self, self_: Resource<Player>) -> wasmtime::Result<()> {
        let conn_id = self.player_snapshot_v2(&self_)?.conn_id;
        require_live_unit_v2(
            self,
            "player.clear-respawn-location",
            HostQuery::PlayerClearRespawnLocation(conn_id),
        )
    }

    fn get_respawn_location_full(
        &mut self,
        self_: Resource<Player>,
    ) -> wasmtime::Result<Option<(String, BlockPos, f32, f32)>> {
        let live = self.require_player_state_v2("player.get-respawn-location-full", &self_)?;
        Ok(live
            .respawn_full
            .map(|(dim, [x, y, z], yaw, pitch)| (dim, BlockPos { x, y, z }, yaw, pitch)))
    }

    fn play_sound_at_with_seed(
        &mut self,
        self_: Resource<Player>,
        pos: (f64, f64, f64),
        sound: Sound,
        category: SoundCategory,
        volume: f32,
        pitch: f32,
        seed: i64,
    ) -> wasmtime::Result<()> {
        let conn_id = self.player_snapshot_v2(&self_)?.conn_id;
        require_live_unit_v2(
            self,
            "player.play-sound-at-with-seed",
            HostQuery::PlayerPlaySoundWithSeed {
                conn_id,
                sound: sound_name_v2(sound),
                category: sound_category_id_v2(category),
                pos: [pos.0, pos.1, pos.2],
                volume,
                pitch,
                seed,
            },
        )
    }

    fn play_entity_sound(
        &mut self,
        self_: Resource<Player>,
        entity_id: i32,
        sound: Sound,
        category: SoundCategory,
        volume: f32,
        pitch: f32,
        seed: i64,
    ) -> wasmtime::Result<()> {
        let conn_id = self.player_snapshot_v2(&self_)?.conn_id;
        require_live_unit_v2(
            self,
            "player.play-entity-sound",
            HostQuery::PlayerPlayEntitySound {
                conn_id,
                entity_id,
                sound: sound_name_v2(sound),
                category: sound_category_id_v2(category),
                volume,
                pitch,
                seed,
            },
        )
    }

    fn spawn_particle_raw(
        &mut self,
        self_: Resource<Player>,
        particle: Particle,
        _force: bool,
        pos: (f64, f64, f64),
        offset: (f64, f64, f64),
        max_speed: f32,
        count: i32,
        _data: Vec<u8>,
    ) -> wasmtime::Result<()> {
        let particle_name = particle_name_v2(particle);
        if encode_particle_wire(&particle_name).is_none() {
            return Err(wasmtime::format_err!("unknown particle '{particle_name}'"));
        }
        let conn_id = self.player_snapshot_v2(&self_)?.conn_id;
        require_live_unit_v2(
            self,
            "player.spawn-particle-raw",
            HostQuery::PlayerSpawnParticles {
                conn_id,
                request: Box::new(ParticleRequest {
                    particle_name,
                    pos: [pos.0, pos.1, pos.2],
                    offset: [offset.0 as f32, offset.1 as f32, offset.2 as f32],
                    max_speed,
                    count: count.max(0),
                }),
            },
        )
    }

    fn send_bossbar_raw(
        &mut self,
        self_: Resource<Player>,
        id: Uuid,
        action: u8,
        title: Option<Resource<TextComponent>>,
        health: f32,
        color: u8,
        division: u8,
        bossbar_flags: u8,
    ) -> wasmtime::Result<()> {
        let title_tag = title
            .map(|tc| take_v2_text(self, tc).map(|t| t.to_nbt()))
            .transpose()?;
        let conn_id = self.player_snapshot_v2(&self_)?.conn_id;
        require_live_unit_v2(
            self,
            "player.send-bossbar-raw",
            HostQuery::PlayerSendBossbarRaw {
                conn_id,
                id: u128_from_wit_uuid_v2(id),
                action,
                title: title_tag,
                health,
                color,
                division,
                flags: bossbar_flags,
            },
        )
    }

    fn drop(&mut self, rep: Resource<Player>) -> wasmtime::Result<()> {
        self.players.remove(rep.rep());
        Ok(())
    }
}

impl<T> HostPlayerWithStore<T> for HasSelf<PluginState> {
    async fn set_gamemode(
        accessor: &Accessor<T, Self>,
        self_: Resource<Player>,
        mode: GameMode,
    ) -> wasmtime::Result<bool> {
        accessor.with(|mut access| {
            let state = access.get();
            let conn_id = state.player_snapshot_v2(&self_)?.conn_id;
            state.require_player_bool_v2(
                "player.set-gamemode",
                HostQuery::PlayerSetGameMode {
                    conn_id,
                    mode: game_mode_to_v2(mode),
                },
            )
        })
    }

    async fn set_permission_level(
        accessor: &Accessor<T, Self>,
        self_: Resource<Player>,
        level: PermissionLevel,
    ) -> wasmtime::Result<()> {
        accessor.with(|mut access| {
            let state = access.get();
            let conn_id = state.player_snapshot_v2(&self_)?.conn_id;
            require_live_unit_v2(
                state,
                "player.set-permission-level",
                HostQuery::PlayerSetPermissionLevel {
                    conn_id,
                    level: permission_level_to_v2(level),
                },
            )
        })
    }

    async fn has_permission(
        accessor: &Accessor<T, Self>,
        self_: Resource<Player>,
        node: String,
    ) -> wasmtime::Result<bool> {
        accessor.with(|mut access| {
            let state = access.get();
            let snap = state.player_snapshot_v2(&self_)?;
            let op_level = match state.query_live(HostQuery::PlayerGetState(snap.conn_id)) {
                Some(HostReply::PlayerState(Some(live))) => live.snapshot.op_level,
                _ => snap.op_level,
            };
            if let Some(HostReply::OptBool(Some(granted))) =
                state.query_live(HostQuery::PlayerGetPermissionOverride {
                    conn_id: snap.conn_id,
                    node: node.clone(),
                })
            {
                return Ok(granted);
            }
            Ok(eval_permission(&state.permissions, &node, op_level))
        })
    }

    async fn perform_command(
        accessor: &Accessor<T, Self>,
        self_: Resource<Player>,
        command: String,
    ) -> wasmtime::Result<bool> {
        accessor.with(|mut access| {
            let state = access.get();
            let conn_id = state.player_snapshot_v2(&self_)?.conn_id;
            state.require_player_bool_v2(
                "player.perform-command",
                HostQuery::PlayerPerformCommand { conn_id, command },
            )
        })
    }

    async fn chat(
        accessor: &Accessor<T, Self>,
        self_: Resource<Player>,
        message: String,
    ) -> wasmtime::Result<()> {
        accessor.with(|mut access| {
            let state = access.get();
            let conn_id = state.player_snapshot_v2(&self_)?.conn_id;
            require_live_unit_v2(
                state,
                "player.chat",
                HostQuery::PlayerChat { conn_id, message },
            )
        })
    }

    async fn delete_message_by_signature(
        accessor: &Accessor<T, Self>,
        self_: Resource<Player>,
        signature: Vec<u8>,
    ) -> wasmtime::Result<()> {
        accessor.with(|mut access| {
            let state = access.get();
            if signature.len() != 256 {
                return Err(wasmtime::format_err!(
                    "player.delete-message-by-signature: signature must be 256 bytes"
                ));
            }
            let conn_id = state.player_snapshot_v2(&self_)?.conn_id;
            require_live_unit_v2(
                state,
                "player.delete-message-by-signature",
                HostQuery::PlayerDeleteMessage {
                    conn_id,
                    signature: Some(signature),
                    signature_id: None,
                },
            )
        })
    }

    async fn delete_message_by_id(
        accessor: &Accessor<T, Self>,
        self_: Resource<Player>,
        signature_id: i32,
    ) -> wasmtime::Result<()> {
        accessor.with(|mut access| {
            let state = access.get();
            if signature_id <= 0 {
                return Err(wasmtime::format_err!(
                    "player.delete-message-by-id: signature id must be positive"
                ));
            }
            let conn_id = state.player_snapshot_v2(&self_)?.conn_id;
            require_live_unit_v2(
                state,
                "player.delete-message-by-id",
                HostQuery::PlayerDeleteMessage {
                    conn_id,
                    signature: None,
                    signature_id: Some(signature_id),
                },
            )
        })
    }

    async fn send_equipment_change(
        accessor: &Accessor<T, Self>,
        _self_: Resource<Player>,
        _entity_id: u32,
        _slot: EquipmentSlot,
        item: Option<Resource<WitItemStack>>,
    ) -> wasmtime::Result<()> {
        accessor.with(|mut access| {
            if let Some(handle) = item {
                access.get().item_stacks.remove(handle.rep());
            }
            Err(unsupported("player.send-equipment-change"))
        })
    }

    async fn swing_hand(
        accessor: &Accessor<T, Self>,
        self_: Resource<Player>,
        hand: Hand,
    ) -> wasmtime::Result<()> {
        accessor.with(|mut access| {
            let state = access.get();
            let conn_id = state.player_snapshot_v2(&self_)?.conn_id;
            require_live_unit_v2(
                state,
                "player.swing-hand",
                HostQuery::PlayerSwingHand {
                    conn_id,
                    offhand: matches!(hand, Hand::Left),
                },
            )
        })
    }

    async fn teleport(
        accessor: &Accessor<T, Self>,
        self_: Resource<Player>,
        position: (f64, f64, f64),
        yaw: Option<f32>,
        pitch: Option<f32>,
        world: Resource<World>,
    ) -> wasmtime::Result<()> {
        accessor.with(|mut access| {
            let state = access.get();
            let level = take_v2_world(state, world)?.level_index;
            let conn_id = state.player_snapshot_v2(&self_)?.conn_id;
            require_live_unit_v2(
                state,
                "player.teleport",
                HostQuery::PlayerTeleport {
                    conn_id,
                    level,
                    pos: [position.0, position.1, position.2],
                    yaw,
                    pitch,
                },
            )
        })
    }

    async fn teleport_world(
        accessor: &Accessor<T, Self>,
        self_: Resource<Player>,
        world_ref: Resource<World>,
        position: (f64, f64, f64),
        yaw: Option<f32>,
        pitch: Option<f32>,
    ) -> wasmtime::Result<()> {
        Self::teleport(accessor, self_, position, yaw, pitch, world_ref).await
    }

    async fn respawn(
        accessor: &Accessor<T, Self>,
        self_: Resource<Player>,
    ) -> wasmtime::Result<()> {
        accessor.with(|mut access| {
            let state = access.get();
            let conn_id = state.player_snapshot_v2(&self_)?.conn_id;
            require_live_unit_v2(state, "player.respawn", HostQuery::PlayerRespawn(conn_id))
        })
    }

    async fn open_gui(
        accessor: &Accessor<T, Self>,
        self_: Resource<Player>,
        gui_ref: Resource<Gui>,
    ) -> wasmtime::Result<()> {
        accessor.with(|mut access| {
            let state = access.get();
            let gui_id = state
                .guis
                .remove(gui_ref.rep())
                .ok_or_else(|| wasmtime::format_err!("stale gui handle"))?;
            let conn_id = state.player_snapshot_v2(&self_)?.conn_id;
            require_live_unit_v2(
                state,
                "player.open-gui",
                HostQuery::PlayerOpenGui { conn_id, gui_id },
            )
        })
    }

    async fn close_inventory(
        _accessor: &Accessor<T, Self>,
        _self_: Resource<Player>,
    ) -> wasmtime::Result<()> {
        Err(unsupported("player.close-inventory"))
    }

    async fn drop_held_item(
        _accessor: &Accessor<T, Self>,
        _self_: Resource<Player>,
        _drop_all: bool,
    ) -> wasmtime::Result<()> {
        Err(unsupported("player.drop-held-item"))
    }

    async fn drop_item(
        accessor: &Accessor<T, Self>,
        _self_: Resource<Player>,
        item: Resource<WitItemStack>,
    ) -> wasmtime::Result<()> {
        accessor.with(|mut access| {
            access.get().item_stacks.remove(item.rep());
            Err(unsupported("player.drop-item"))
        })
    }

    async fn ban(
        accessor: &Accessor<T, Self>,
        self_: Resource<Player>,
        options: BanPlayerOptions,
    ) -> wasmtime::Result<()> {
        accessor.with(|mut access| {
            let state = access.get();
            let snap = state.player_snapshot_v2(&self_)?;
            ban_player_by_options_v2(state, "player.ban", snap.name, snap.uuid, options)
        })
    }

    async fn ban_ip(
        accessor: &Accessor<T, Self>,
        self_: Resource<Player>,
        options: BanIpOptions,
    ) -> wasmtime::Result<()> {
        accessor.with(|mut access| {
            let state = access.get();
            let live = state.require_player_state_v2("player.ban-ip", &self_)?;
            ban_ip_by_options_v2(state, "player.ban-ip", live.ip, options)
        })
    }

    async fn transfer(
        accessor: &Accessor<T, Self>,
        self_: Resource<Player>,
        host: String,
        port: u16,
    ) -> wasmtime::Result<bool> {
        accessor.with(|mut access| {
            let state = access.get();
            let conn_id = state.player_snapshot_v2(&self_)?.conn_id;
            match state.require_live(
                "player.transfer",
                HostQuery::PlayerTransfer {
                    conn_id,
                    host,
                    port,
                },
            )? {
                HostReply::Unit => Ok(true),
                HostReply::Bool(ok) => Ok(ok),
                other => Err(unexpected_reply("player.transfer", other)),
            }
        })
    }

    async fn add_effect(
        accessor: &Accessor<T, Self>,
        self_: Resource<Player>,
        effect: StatusEffectInstance,
    ) -> wasmtime::Result<()> {
        accessor.with(|mut access| {
            let state = access.get();
            let conn_id = state.player_snapshot_v2(&self_)?.conn_id;
            require_live_unit_v2(
                state,
                "player.add-effect",
                HostQuery::PlayerAddEffect {
                    conn_id,
                    effect: StatusEffectWire {
                        effect_name: status_effect_name_v2(effect.effect_type).to_owned(),
                        duration: effect.duration,
                        amplifier: effect.amplifier,
                        ambient: effect.ambient,
                        show_particles: effect.show_particles,
                        show_icon: effect.show_icon,
                    },
                },
            )
        })
    }

    async fn add_post_effect(
        _accessor: &Accessor<T, Self>,
        _self_: Resource<Player>,
        _effect: String,
    ) -> wasmtime::Result<bool> {
        Err(unsupported("player.add-post-effect"))
    }

    async fn remove_post_effect(
        _accessor: &Accessor<T, Self>,
        _self_: Resource<Player>,
        _effect: String,
    ) -> wasmtime::Result<bool> {
        Err(unsupported("player.remove-post-effect"))
    }

    async fn clear_post_effects(
        _accessor: &Accessor<T, Self>,
        _self_: Resource<Player>,
    ) -> wasmtime::Result<u32> {
        Err(unsupported("player.clear-post-effects"))
    }

    async fn send_post_effects(
        _accessor: &Accessor<T, Self>,
        _self_: Resource<Player>,
    ) -> wasmtime::Result<()> {
        Err(unsupported("player.send-post-effects"))
    }

    async fn heal(
        accessor: &Accessor<T, Self>,
        self_: Resource<Player>,
        amount: f32,
    ) -> wasmtime::Result<()> {
        accessor.with(|mut access| {
            let state = access.get();
            if !amount.is_finite() {
                return Err(wasmtime::format_err!("invalid heal amount {amount}"));
            }
            let conn_id = state.player_snapshot_v2(&self_)?.conn_id;
            require_live_unit_v2(
                state,
                "player.heal",
                HostQuery::PlayerHeal { conn_id, amount },
            )
        })
    }

    async fn damage(
        accessor: &Accessor<T, Self>,
        self_: Resource<Player>,
        amount: f32,
        damage_type: DamageType,
    ) -> wasmtime::Result<()> {
        accessor.with(|mut access| {
            let state = access.get();
            if !amount.is_finite() {
                return Err(wasmtime::format_err!("invalid damage amount {amount}"));
            }
            let conn_id = state.player_snapshot_v2(&self_)?.conn_id;
            require_live_unit_v2(
                state,
                "player.damage",
                HostQuery::PlayerDamage {
                    conn_id,
                    amount,
                    damage_type: damage_type_name_v2(damage_type).to_owned(),
                },
            )
        })
    }

    async fn kill(accessor: &Accessor<T, Self>, self_: Resource<Player>) -> wasmtime::Result<()> {
        accessor.with(|mut access| {
            let state = access.get();
            let conn_id = state.player_snapshot_v2(&self_)?.conn_id;
            require_live_unit_v2(state, "player.kill", HostQuery::PlayerKill(conn_id))
        })
    }

    async fn set_item_in_hand(
        accessor: &Accessor<T, Self>,
        self_: Resource<Player>,
        hand: Hand,
        stack: Option<Resource<WitItemStack>>,
    ) -> wasmtime::Result<()> {
        accessor.with(|mut access| {
            let state = access.get();
            let conn_id = state.player_snapshot_v2(&self_)?.conn_id;
            query_equip_set_v2(
                state,
                "player.set-item-in-hand",
                conn_id,
                equip_slot_from_hand_v2(hand),
                stack,
            )
        })
    }

    async fn set_inventory_item(
        accessor: &Accessor<T, Self>,
        self_: Resource<Player>,
        slot: u8,
        stack: Option<Resource<WitItemStack>>,
    ) -> wasmtime::Result<()> {
        accessor.with(|mut access| {
            let state = access.get();
            let conn_id = state.player_snapshot_v2(&self_)?.conn_id;
            query_inventory_set_item_v2(
                state,
                "player.set-inventory-item",
                InventoryTarget::PlayerMain(conn_id),
                u32::from(slot),
                stack,
            )
        })
    }

    async fn damage_item_in_slot(
        _accessor: &Accessor<T, Self>,
        _self_: Resource<Player>,
        _slot: EquipmentSlot,
        _amount: i32,
    ) -> wasmtime::Result<bool> {
        Err(unsupported("player.damage-item-in-slot"))
    }

    async fn damage_held_item(
        _accessor: &Accessor<T, Self>,
        _self_: Resource<Player>,
        _amount: i32,
    ) -> wasmtime::Result<bool> {
        Err(unsupported("player.damage-held-item"))
    }

    async fn damage_item_stack(
        accessor: &Accessor<T, Self>,
        _self_: Resource<Player>,
        item: Resource<WitItemStack>,
        _amount: i32,
    ) -> wasmtime::Result<bool> {
        accessor.with(|mut access| {
            access.get().item_stacks.remove(item.rep());
            Err(unsupported("player.damage-item-stack"))
        })
    }

    async fn break_block(
        _accessor: &Accessor<T, Self>,
        _self_: Resource<Player>,
        _pos: BlockPos,
    ) -> wasmtime::Result<bool> {
        Err(unsupported("player.break-block"))
    }

    async fn set_ender_chest_item(
        accessor: &Accessor<T, Self>,
        self_: Resource<Player>,
        slot: u8,
        stack: Option<Resource<WitItemStack>>,
    ) -> wasmtime::Result<()> {
        accessor.with(|mut access| {
            let state = access.get();
            let conn_id = state.player_snapshot_v2(&self_)?.conn_id;
            query_inventory_set_item_v2(
                state,
                "player.set-ender-chest-item",
                InventoryTarget::PlayerEnder(conn_id),
                u32::from(slot),
                stack,
            )
        })
    }

    async fn clear_ender_chest(
        accessor: &Accessor<T, Self>,
        self_: Resource<Player>,
    ) -> wasmtime::Result<()> {
        accessor.with(|mut access| {
            let state = access.get();
            let conn_id = state.player_snapshot_v2(&self_)?.conn_id;
            require_live_unit_v2(
                state,
                "player.clear-ender-chest",
                HostQuery::InventoryClear(InventoryTarget::PlayerEnder(conn_id)),
            )
        })
    }

    async fn open_ender_chest(
        accessor: &Accessor<T, Self>,
        self_: Resource<Player>,
    ) -> wasmtime::Result<()> {
        accessor.with(|mut access| {
            let state = access.get();
            let conn_id = state.player_snapshot_v2(&self_)?.conn_id;
            require_live_unit_v2(
                state,
                "player.open-ender-chest",
                HostQuery::PlayerOpenEnderChest(conn_id),
            )
        })
    }

    async fn set_food_level(
        accessor: &Accessor<T, Self>,
        self_: Resource<Player>,
        food_level: u8,
    ) -> wasmtime::Result<()> {
        accessor.with(|mut access| {
            let state = access.get();
            let conn_id = state.player_snapshot_v2(&self_)?.conn_id;
            require_live_unit_v2(
                state,
                "player.set-food-level",
                HostQuery::PlayerSetFood {
                    conn_id,
                    level: Some(i32::from(food_level.min(20))),
                    saturation: None,
                    exhaustion: None,
                },
            )
        })
    }

    async fn set_experience_level(
        accessor: &Accessor<T, Self>,
        self_: Resource<Player>,
        level: i32,
    ) -> wasmtime::Result<()> {
        accessor.with(|mut access| {
            let state = access.get();
            let conn_id = state.player_snapshot_v2(&self_)?.conn_id;
            require_live_unit_v2(
                state,
                "player.set-experience-level",
                HostQuery::PlayerModifyExp {
                    conn_id,
                    op: ExpOp::SetLevel(level.max(0)),
                },
            )
        })
    }

    async fn set_experience_progress(
        accessor: &Accessor<T, Self>,
        self_: Resource<Player>,
        progress: f32,
    ) -> wasmtime::Result<()> {
        accessor.with(|mut access| {
            let state = access.get();
            if !progress.is_finite() {
                return Err(wasmtime::format_err!(
                    "invalid experience progress {progress}"
                ));
            }
            let conn_id = state.player_snapshot_v2(&self_)?.conn_id;
            require_live_unit_v2(
                state,
                "player.set-experience-progress",
                HostQuery::PlayerModifyExp {
                    conn_id,
                    op: ExpOp::SetProgress(progress),
                },
            )
        })
    }

    async fn set_experience_points(
        accessor: &Accessor<T, Self>,
        self_: Resource<Player>,
        points: i32,
    ) -> wasmtime::Result<()> {
        accessor.with(|mut access| {
            let state = access.get();
            let conn_id = state.player_snapshot_v2(&self_)?.conn_id;
            require_live_unit_v2(
                state,
                "player.set-experience-points",
                HostQuery::PlayerModifyExp {
                    conn_id,
                    op: ExpOp::SetPoints(points.max(0)),
                },
            )
        })
    }

    async fn add_experience_levels(
        accessor: &Accessor<T, Self>,
        self_: Resource<Player>,
        levels: i32,
    ) -> wasmtime::Result<()> {
        accessor.with(|mut access| {
            let state = access.get();
            let conn_id = state.player_snapshot_v2(&self_)?.conn_id;
            require_live_unit_v2(
                state,
                "player.add-experience-levels",
                HostQuery::PlayerModifyExp {
                    conn_id,
                    op: ExpOp::AddLevels(levels),
                },
            )
        })
    }

    async fn add_experience_points(
        accessor: &Accessor<T, Self>,
        self_: Resource<Player>,
        points: i32,
    ) -> wasmtime::Result<()> {
        accessor.with(|mut access| {
            let state = access.get();
            let conn_id = state.player_snapshot_v2(&self_)?.conn_id;
            require_live_unit_v2(
                state,
                "player.add-experience-points",
                HostQuery::PlayerModifyExp {
                    conn_id,
                    op: ExpOp::AddPoints(points),
                },
            )
        })
    }

    async fn award_advancement_criterion(
        _accessor: &Accessor<T, Self>,
        _self_: Resource<Player>,
        _advancement_id: String,
        _criterion: String,
    ) -> wasmtime::Result<bool> {
        Err(unsupported("player.award-advancement-criterion"))
    }

    async fn award_advancement(
        _accessor: &Accessor<T, Self>,
        _self_: Resource<Player>,
        _advancement_id: String,
    ) -> wasmtime::Result<bool> {
        Err(unsupported("player.award-advancement"))
    }

    async fn wake_up(
        accessor: &Accessor<T, Self>,
        self_: Resource<Player>,
    ) -> wasmtime::Result<()> {
        accessor.with(|mut access| {
            let state = access.get();
            let conn_id = state.player_snapshot_v2(&self_)?.conn_id;
            require_live_unit_v2(state, "player.wake-up", HostQuery::PlayerWakeUp(conn_id))
        })
    }

    async fn set_respawn_location_full(
        accessor: &Accessor<T, Self>,
        self_: Resource<Player>,
        world: Resource<World>,
        pos: BlockPos,
        yaw: f32,
        pitch: f32,
        force: bool,
    ) -> wasmtime::Result<()> {
        accessor.with(|mut access| {
            let state = access.get();
            let level = take_v2_world(state, world)?.level_index;
            let conn_id = state.player_snapshot_v2(&self_)?.conn_id;
            require_live_unit_v2(
                state,
                "player.set-respawn-location-full",
                HostQuery::PlayerSetRespawnLocationFull {
                    conn_id,
                    level,
                    pos: [pos.x, pos.y, pos.z],
                    yaw,
                    pitch,
                    force,
                },
            )
        })
    }
}

impl HostJavaPlayer for PluginState {
    fn get_version(
        &mut self,
        self_: Resource<JavaPlayer>,
    ) -> wasmtime::Result<JavaMinecraftVersion> {
        let _ = self.java_player_snapshot_v2(&self_)?;
        Ok(JavaMinecraftVersion::Unknown)
    }

    fn get_connection_id(&mut self, self_: Resource<JavaPlayer>) -> wasmtime::Result<u64> {
        Ok(u64::from(self.java_player_snapshot_v2(&self_)?.conn_id))
    }

    fn get_brand(&mut self, self_: Resource<JavaPlayer>) -> wasmtime::Result<String> {
        Ok(self
            .require_java_player_state_v2("java-player.get-brand", &self_)?
            .brand)
    }

    fn get_server_address(&mut self, self_: Resource<JavaPlayer>) -> wasmtime::Result<String> {
        let conn_id = self.java_player_snapshot_v2(&self_)?.conn_id;
        match self.require_live(
            "java-player.get-server-address",
            HostQuery::PlayerGetServerAddress(conn_id),
        )? {
            HostReply::String(addr) => Ok(addr),
            other => Err(unexpected_reply("java-player.get-server-address", other)),
        }
    }

    fn get_settings(
        &mut self,
        self_: Resource<JavaPlayer>,
    ) -> wasmtime::Result<JavaPlayerSettings> {
        let live = self.require_java_player_state_v2("java-player.get-settings", &self_)?;
        Ok(JavaPlayerSettings {
            locale: live.locale,
            view_distance: live.view_distance,
            chat_mode: chat_mode_from_i32_v2(live.chat_mode),
            chat_colors: live.chat_colors,
            skin_parts: skin_parts_from_u8_v2(live.skin_parts),
            main_hand: if live.main_hand == 0 {
                Hand::Left
            } else {
                Hand::Right
            },
            text_filtering: live.text_filtering,
            server_listing: live.server_listing,
        })
    }

    fn send_raw_packet(
        &mut self,
        self_: Resource<JavaPlayer>,
        packet_id: i32,
        payload: Vec<u8>,
    ) -> wasmtime::Result<()> {
        let conn_id = self.java_player_snapshot_v2(&self_)?.conn_id;
        let bytes = PacketWriter::new(packet_id).bytes(&payload).finish();
        match self.require_live(
            "java-player.send-raw-packet",
            HostQuery::PlayerSendRawPacket { conn_id, bytes },
        )? {
            HostReply::Result(Ok(())) | HostReply::Unit => Ok(()),
            HostReply::Result(Err(message)) => Err(wasmtime::format_err!("{message}")),
            other => Err(unexpected_reply("java-player.send-raw-packet", other)),
        }
    }

    fn send_raw_packet_data_unobserved(
        &mut self,
        self_: Resource<JavaPlayer>,
        data: Vec<u8>,
    ) -> wasmtime::Result<()> {
        let conn_id = self.java_player_snapshot_v2(&self_)?.conn_id;
        match self.require_live(
            "java-player.send-raw-packet-data-unobserved",
            HostQuery::PlayerSendRawPacketUnobserved {
                conn_id,
                bytes: data,
            },
        )? {
            HostReply::Result(Ok(())) | HostReply::Unit => Ok(()),
            HostReply::Result(Err(message)) => Err(wasmtime::format_err!("{message}")),
            other => Err(unexpected_reply(
                "java-player.send-raw-packet-data-unobserved",
                other,
            )),
        }
    }

    fn get_scoreboard(
        &mut self,
        self_: Resource<JavaPlayer>,
    ) -> wasmtime::Result<Resource<Scoreboard>> {
        let conn_id = self.java_player_snapshot_v2(&self_)?.conn_id;
        Ok(Resource::new_own(
            self.scoreboards.insert(ScoreboardTarget::Player(conn_id)),
        ))
    }

    fn reset_scoreboard(&mut self, self_: Resource<JavaPlayer>) -> wasmtime::Result<()> {
        let conn_id = self.java_player_snapshot_v2(&self_)?.conn_id;
        require_live_unit_v2(
            self,
            "java-player.reset-scoreboard",
            HostQuery::PlayerResetScoreboard(conn_id),
        )
    }

    fn send_game_event(
        &mut self,
        self_: Resource<JavaPlayer>,
        event: ClientGameEvent,
        value: f32,
    ) -> wasmtime::Result<()> {
        let conn_id = self.java_player_snapshot_v2(&self_)?.conn_id;
        require_live_unit_v2(
            self,
            "java-player.send-game-event",
            HostQuery::PlayerSendGameEvent {
                conn_id,
                event: client_game_event_id_v2(event),
                value,
            },
        )
    }

    fn send_entity_status(
        &mut self,
        self_: Resource<JavaPlayer>,
        entity_id: i32,
        status: EntityStatus,
    ) -> wasmtime::Result<()> {
        let conn_id = self.java_player_snapshot_v2(&self_)?.conn_id;
        require_live_unit_v2(
            self,
            "java-player.send-entity-status",
            HostQuery::PlayerSendEntityStatus {
                conn_id,
                entity_id,
                status: entity_status_id_v2(status),
            },
        )
    }

    fn drop(&mut self, rep: Resource<JavaPlayer>) -> wasmtime::Result<()> {
        self.java_players.remove(rep.rep());
        Ok(())
    }
}

impl<T> HostJavaPlayerWithStore<T> for HasSelf<PluginState> {
    async fn send_packet(
        _accessor: &Accessor<T, Self>,
        _self_: Resource<JavaPlayer>,
        _packet: JavaPacket,
    ) -> wasmtime::Result<()> {
        Err(unsupported("java-player.send-packet"))
    }

    async fn send_custom_payload(
        accessor: &Accessor<T, Self>,
        self_: Resource<JavaPlayer>,
        channel: String,
        data: Vec<u8>,
    ) -> wasmtime::Result<()> {
        accessor.with(|mut access| {
            let state = access.get();
            let conn_id = state.java_player_snapshot_v2(&self_)?.conn_id;
            match state.require_live(
                "java-player.send-custom-payload",
                HostQuery::PlayerSendCustomPayload {
                    conn_id,
                    channel,
                    data,
                },
            )? {
                HostReply::Result(Ok(())) | HostReply::Unit => Ok(()),
                HostReply::Result(Err(message)) => Err(wasmtime::format_err!("{message}")),
                other => Err(unexpected_reply("java-player.send-custom-payload", other)),
            }
        })
    }

    async fn show_dialog(
        accessor: &Accessor<T, Self>,
        _self_: Resource<JavaPlayer>,
        dialog: Dialog,
    ) -> wasmtime::Result<()> {
        accessor.with(|mut access| {
            consume_v2_dialog(access.get(), dialog);
            Err(unsupported("java-player.show-dialog"))
        })
    }

    async fn clear_dialog(
        _accessor: &Accessor<T, Self>,
        _self_: Resource<JavaPlayer>,
    ) -> wasmtime::Result<()> {
        Err(unsupported("java-player.clear-dialog"))
    }

    async fn send_resource_pack(
        accessor: &Accessor<T, Self>,
        self_: Resource<JavaPlayer>,
        pack: JavaResourcePack,
    ) -> wasmtime::Result<()> {
        accessor.with(|mut access| {
            let state = access.get();
            let prompt = pack
                .prompt_message
                .map(|tc| take_v2_text(state, tc).map(|t| t.to_nbt()))
                .transpose()?;
            let conn_id = state.java_player_snapshot_v2(&self_)?.conn_id;
            require_live_unit_v2(
                state,
                "java-player.send-resource-pack",
                HostQuery::PlayerSendResourcePack {
                    conn_id,
                    pack: Box::new(ResourcePackRequest {
                        id: u128_from_wit_uuid_v2(pack.id),
                        url: pack.url,
                        hash: pack.hash,
                        required: pack.forced,
                        prompt,
                    }),
                },
            )
        })
    }

    async fn remove_resource_pack(
        accessor: &Accessor<T, Self>,
        self_: Resource<JavaPlayer>,
        id: Uuid,
    ) -> wasmtime::Result<()> {
        accessor.with(|mut access| {
            let state = access.get();
            let conn_id = state.java_player_snapshot_v2(&self_)?.conn_id;
            require_live_unit_v2(
                state,
                "java-player.remove-resource-pack",
                HostQuery::PlayerRemoveResourcePack {
                    conn_id,
                    id: u128_from_wit_uuid_v2(id),
                },
            )
        })
    }

    async fn clear_resource_packs(
        accessor: &Accessor<T, Self>,
        self_: Resource<JavaPlayer>,
    ) -> wasmtime::Result<()> {
        accessor.with(|mut access| {
            let state = access.get();
            let conn_id = state.java_player_snapshot_v2(&self_)?.conn_id;
            require_live_unit_v2(
                state,
                "java-player.clear-resource-packs",
                HostQuery::PlayerClearResourcePacks(conn_id),
            )
        })
    }

    async fn kick(
        accessor: &Accessor<T, Self>,
        self_: Resource<JavaPlayer>,
        options: player::JavaKickOptions,
    ) -> wasmtime::Result<()> {
        accessor.with(|mut access| {
            let state = access.get();
            let reason = take_v2_text(state, options.reason)?.to_nbt();
            let conn_id = state.java_player_snapshot_v2(&self_)?.conn_id;
            require_live_unit_v2(
                state,
                "java-player.kick",
                HostQuery::PlayerKick {
                    conn_id,
                    reason,
                    log_to_console: options.log_to_console,
                },
            )
        })
    }
}

impl HostBedrockPlayer for PluginState {
    fn get_version(
        &mut self,
        _self_: Resource<BedrockPlayer>,
    ) -> wasmtime::Result<BedrockMinecraftVersion> {
        Err(unsupported("bedrock-player.get-version"))
    }

    fn get_protocol_version(&mut self, _self_: Resource<BedrockPlayer>) -> wasmtime::Result<u32> {
        Err(unsupported("bedrock-player.get-protocol-version"))
    }

    fn get_connection_id(&mut self, _self_: Resource<BedrockPlayer>) -> wasmtime::Result<u64> {
        Err(unsupported("bedrock-player.get-connection-id"))
    }

    fn get_settings(
        &mut self,
        _self_: Resource<BedrockPlayer>,
    ) -> wasmtime::Result<BedrockPlayerSettings> {
        Err(unsupported("bedrock-player.get-settings"))
    }

    fn get_ability(
        &mut self,
        _self_: Resource<BedrockPlayer>,
        _ability: BedrockAbility,
    ) -> wasmtime::Result<bool> {
        Err(unsupported("bedrock-player.get-ability"))
    }

    fn set_ability(
        &mut self,
        _self_: Resource<BedrockPlayer>,
        _ability: BedrockAbility,
        _value: bool,
    ) -> wasmtime::Result<()> {
        Err(unsupported("bedrock-player.set-ability"))
    }

    fn get_status_flag(
        &mut self,
        _self_: Resource<BedrockPlayer>,
        _flag: BedrockStatusFlag,
    ) -> wasmtime::Result<bool> {
        Err(unsupported("bedrock-player.get-status-flag"))
    }

    fn send_raw_packet(
        &mut self,
        _self_: Resource<BedrockPlayer>,
        _packet_id: u16,
        _payload: Vec<u8>,
    ) -> wasmtime::Result<()> {
        Err(unsupported("bedrock-player.send-raw-packet"))
    }

    fn get_scoreboard(
        &mut self,
        _self_: Resource<BedrockPlayer>,
    ) -> wasmtime::Result<Resource<BedrockScoreboard>> {
        Err(unsupported("bedrock-player.get-scoreboard"))
    }

    fn reset_scoreboard(&mut self, _self_: Resource<BedrockPlayer>) -> wasmtime::Result<()> {
        Err(unsupported("bedrock-player.reset-scoreboard"))
    }

    fn drop(&mut self, _rep: Resource<BedrockPlayer>) -> wasmtime::Result<()> {
        Ok(())
    }
}

impl<T> HostBedrockPlayerWithStore<T> for HasSelf<PluginState> {
    async fn set_status_flag(
        _accessor: &Accessor<T, Self>,
        _self_: Resource<BedrockPlayer>,
        _flag: BedrockStatusFlag,
        _value: bool,
    ) -> wasmtime::Result<()> {
        Err(unsupported("bedrock-player.set-status-flag"))
    }

    async fn send_packet(
        _accessor: &Accessor<T, Self>,
        _self_: Resource<BedrockPlayer>,
        _packet: BedrockPacket,
    ) -> wasmtime::Result<()> {
        Err(unsupported("bedrock-player.send-packet"))
    }

    async fn open_form(
        accessor: &Accessor<T, Self>,
        _self_: Resource<BedrockPlayer>,
        form: Form,
    ) -> wasmtime::Result<u32> {
        accessor.with(|mut access| {
            let state = access.get();
            match form {
                Form::Simple(simple) => {
                    state.texts.remove(simple.title.rep());
                    state.texts.remove(simple.content.rep());
                    for btn in simple.buttons {
                        state.texts.remove(btn.text.rep());
                    }
                }
                Form::Modal(modal) => {
                    state.texts.remove(modal.title.rep());
                    state.texts.remove(modal.content.rep());
                    state.texts.remove(modal.button1.rep());
                    state.texts.remove(modal.button2.rep());
                }
                Form::Custom(custom) => {
                    state.texts.remove(custom.title.rep());
                    for elem in custom.elements {
                        use crate::plugin::v2::bindings::generated::pumpkin::plugin::forms::CustomFormElement;
                        match elem {
                            CustomFormElement::Label(t) => {
                                state.texts.remove(t.rep());
                            }
                            CustomFormElement::Toggle((t, _))
                            | CustomFormElement::Slider((t, ..))
                            | CustomFormElement::StepSlider((t, ..))
                            | CustomFormElement::Dropdown((t, ..))
                            | CustomFormElement::Input((t, ..)) => {
                                state.texts.remove(t.rep());
                            }
                        }
                    }
                }
            }
            Err(unsupported("bedrock-player.open-form"))
        })
    }

    async fn send_resource_packs_info(
        _accessor: &Accessor<T, Self>,
        _self_: Resource<BedrockPlayer>,
        _info: BedrockResourcePacksInfo,
    ) -> wasmtime::Result<()> {
        Err(unsupported("bedrock-player.send-resource-packs-info"))
    }

    async fn kick(
        _accessor: &Accessor<T, Self>,
        _self_: Resource<BedrockPlayer>,
        _options: player::BedrockKickOptions,
    ) -> wasmtime::Result<()> {
        Err(unsupported("bedrock-player.kick"))
    }
}
