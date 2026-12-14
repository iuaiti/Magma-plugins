#![forbid(unsafe_code)]
#![deny(clippy::all)]

use calcite_data::BlockState as DataBlockState;
use wasmtime::component::{HasSelf, Linker, Resource};

use crate::plugin::bindings::generated::pumpkin::plugin::{
    advancement::AdvancementProgress,
    bedrock_packets::ClientboundPacket as BedrockPacket,
    common::{BlockPos, GameMode, Hand},
    damage_types::DamageType,
    entity_statuses::EntityStatus,
    forms::Form,
    gui::Gui,
    inventory::{Inventory, PlayerInventory},
    item_stack::ItemStack,
    java_dialogs::{Dialog, DialogBody, DialogInput, LinkLabel},
    java_packets::ClientboundPacket as JavaPacket,
    particles::Particle,
    permission::PermissionLevel,
    player::{
        self, BanIpOptions, BanPlayerOptions, BedrockAbility, BedrockMinecraftVersion,
        BedrockPlayer, BedrockPlayerSettings, BedrockResourcePacksInfo, BedrockStatusFlag,
        ChatMode, ClientGameEvent, Host, HostBedrockPlayer, HostJavaPlayer, HostPlayer,
        JavaMinecraftVersion, JavaPlayer, JavaPlayerSettings, JavaResourcePack, Player,
        PlayerAbilities, PlayerSkin, PlayerWeather, ProjectileType, ServerLink, SkinParts,
    },
    scoreboard::{BedrockScoreboard, Scoreboard},
    sounds::{Sound, SoundCategory},
    statistics::{CustomStatistic, StatisticCategory},
    status_effect::{StatusEffectInstance, StatusEffectType},
    text::TextComponent,
    uuid::Uuid,
    world::{Entity, RayTraceBlockResult, RayTraceEntityResult, World},
};
use crate::plugin::bridge::{
    AbilitiesUpdate, EntityTarget, ExpOp, HostQuery, HostReply, LivePlayerState, ParticleRequest,
    RaycastBlockHit, ResourcePackRequest, SoundRequest, StatusEffectWire, TitleKind,
};
use crate::plugin::host_entity::{
    entity_handle_from_snapshot, handle_to_target, ray_block_hit_to_wit, ray_entity_hit_to_wit,
};
use crate::plugin::host_inventory::{
    equip_slot_from_hand, query_equip_get, query_equip_set, query_inventory_get_item,
    query_inventory_set_item,
};
use crate::plugin::host_media::{
    client_game_event_id, entity_status_id, particle_name, server_links_from_wit,
    sound_category_id, sound_name, status_effect_from_name, status_effect_name,
};
use crate::plugin::host_server::{
    ban_ip_by_options, ban_player_by_options, eval_permission, game_mode_from_u8, game_mode_to_u8,
    permission_level_from_u8, permission_level_to_u8, require_live_unit, u128_from_wit,
    unexpected_reply, unsupported, wit_from_u128,
};
use crate::plugin::host_text::PluginText;
use crate::plugin::state::{
    HostAction, InventoryTarget, PlayerSnapshot, PluginState, ScoreboardTarget, WorldHandle,
};

pub(crate) fn register_player(linker: &mut Linker<PluginState>) -> wasmtime::Result<()> {
    player::add_to_linker::<_, HasSelf<_>>(linker, |state| state)
}

fn chat_mode_from_i32(mode: i32) -> ChatMode {
    match mode {
        0 => ChatMode::Enabled,
        1 => ChatMode::CommandsOnly,
        _ => ChatMode::Hidden,
    }
}

fn damage_type_name(damage_type: DamageType) -> &'static str {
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

fn projectile_type_name(kind: ProjectileType) -> &'static str {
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

fn validate_teleport_args(
    position: (f64, f64, f64),
    yaw: Option<f32>,
    pitch: Option<f32>,
) -> wasmtime::Result<()> {
    if !position.0.is_finite() || !position.1.is_finite() || !position.2.is_finite() {
        return Err(wasmtime::format_err!(
            "invalid player teleport coordinates ({}, {}, {})",
            position.0,
            position.1,
            position.2
        ));
    }
    if let Some(y) = yaw
        && !y.is_finite()
    {
        return Err(wasmtime::format_err!("invalid player yaw {y}"));
    }
    if let Some(p) = pitch
        && !p.is_finite()
    {
        return Err(wasmtime::format_err!("invalid player pitch {p}"));
    }
    Ok(())
}

fn drain_dialog_texts(state: &mut PluginState, dialog: Dialog) {
    let _ = state.take_text(dialog.title);
    if let Some(ext) = dialog.external_title {
        let _ = state.take_text(ext);
    }
    for body in dialog.body {
        if let DialogBody::PlainMessage(tc) = body {
            let _ = state.take_text(tc);
        }
    }
    for input in dialog.inputs {
        match input {
            DialogInput::Bool(cfg) => {
                let _ = state.take_text(cfg.label);
            }
            DialogInput::Text(cfg) => {
                let _ = state.take_text(cfg.label);
                let _ = state.take_text(cfg.placeholder);
            }
            DialogInput::NumberRange(cfg) => {
                let _ = state.take_text(cfg.label);
            }
            DialogInput::SingleOption(cfg) => {
                let _ = state.take_text(cfg.label);
                for opt in cfg.options {
                    let _ = state.take_text(opt);
                }
            }
        }
    }
    for btn in dialog.buttons {
        let _ = state.take_text(btn.text);
        if let Some(tip) = btn.tooltip {
            let _ = state.take_text(tip);
        }
    }
    for link in dialog.links {
        if let LinkLabel::Custom(tc) = link.label {
            let _ = state.take_text(tc);
        }
    }
}

const SKIN_PART_MASKS: [(u8, SkinParts); 7] = [
    (0x01, SkinParts::CAPE),
    (0x02, SkinParts::JACKET),
    (0x04, SkinParts::LEFT_SLEEVE),
    (0x08, SkinParts::RIGHT_SLEEVE),
    (0x10, SkinParts::LEFT_PANTS_LEG),
    (0x20, SkinParts::RIGHT_PANTS_LEG),
    (0x40, SkinParts::HAT),
];

fn skin_parts_from_u8(bits: u8) -> SkinParts {
    let mut parts = SkinParts::empty();
    for (mask, flag) in SKIN_PART_MASKS {
        if bits & mask != 0 {
            parts |= flag;
        }
    }
    parts
}

fn skin_parts_to_u8(parts: SkinParts) -> u8 {
    let mut bits = 0u8;
    for (mask, flag) in SKIN_PART_MASKS {
        if parts.contains(flag) {
            bits |= mask;
        }
    }
    bits
}

fn statistic_category_id(category: StatisticCategory) -> u8 {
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

fn custom_statistic_id(stat: CustomStatistic) -> i32 {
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

impl PluginState {
    fn player_snapshot_or_err(
        &self,
        handle: &Resource<Player>,
    ) -> wasmtime::Result<PlayerSnapshot> {
        self.get_player(handle).cloned()
    }

    fn require_player_state(
        &self,
        method: &str,
        handle: &Resource<Player>,
    ) -> wasmtime::Result<LivePlayerState> {
        let snap = self.player_snapshot_or_err(handle)?;
        match self.require_live(method, HostQuery::PlayerGetState(snap.conn_id))? {
            HostReply::PlayerState(Some(live)) => Ok(*live),
            HostReply::PlayerState(None) => Err(wasmtime::format_err!(
                "{method}: player '{}' is no longer online",
                snap.name
            )),
            other => Err(unexpected_reply(method, other)),
        }
    }

    fn require_java_player_state(
        &self,
        method: &str,
        handle: &Resource<JavaPlayer>,
    ) -> wasmtime::Result<LivePlayerState> {
        let snap = self.get_java_player(handle)?.clone();
        match self.require_live(method, HostQuery::PlayerGetState(snap.conn_id))? {
            HostReply::PlayerState(Some(live)) => Ok(*live),
            HostReply::PlayerState(None) => Err(wasmtime::format_err!(
                "{method}: player '{}' is no longer online",
                snap.name
            )),
            other => Err(unexpected_reply(method, other)),
        }
    }

    fn require_player_bool(&self, method: &str, query: HostQuery) -> wasmtime::Result<bool> {
        match self.require_live(method, query)? {
            HostReply::Bool(value) => Ok(value),
            other => Err(unexpected_reply(method, other)),
        }
    }

    fn player_raycast_block(
        &self,
        method: &str,
        handle: &Resource<Player>,
        max_distance: f64,
        include_fluids: bool,
    ) -> wasmtime::Result<Option<RaycastBlockHit>> {
        let conn_id = self.get_player(handle)?.conn_id;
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

    fn player_ban_action(
        &mut self,
        self_: Resource<Player>,
        options: BanPlayerOptions,
    ) -> wasmtime::Result<()> {
        let snap = self.player_snapshot_or_err(&self_)?;
        ban_player_by_options(self, "player.ban", snap.name, snap.uuid, options)
    }

    fn player_ban_ip_action(
        &mut self,
        self_: Resource<Player>,
        options: BanIpOptions,
    ) -> wasmtime::Result<()> {
        let live = self.require_player_state("player.ban-ip", &self_)?;
        ban_ip_by_options(self, "player.ban-ip", live.ip, options)
    }
}

impl Host for PluginState {
    fn get_world_players(
        &mut self,
        world_ref: Resource<World>,
    ) -> wasmtime::Result<Vec<Resource<Player>>> {
        let world = self.take_world(world_ref)?;
        match self.require_live(
            "player.get-world-players",
            HostQuery::GetPlayersInWorld(world.level_index),
        )? {
            HostReply::Players(players) => {
                Ok(players.into_iter().map(|p| self.push_player(p)).collect())
            }
            other => Err(unexpected_reply("player.get-world-players", other)),
        }
    }
}

impl HostPlayer for PluginState {
    fn as_entity(&mut self, self_: Resource<Player>) -> wasmtime::Result<Resource<Entity>> {
        let snap = self.player_snapshot_or_err(&self_)?;
        Ok(self.push_player_entity(snap))
    }

    fn get_id(&mut self, self_: Resource<Player>) -> wasmtime::Result<Uuid> {
        Ok(wit_from_u128(self.get_player(&self_)?.uuid))
    }

    fn get_name(&mut self, self_: Resource<Player>) -> wasmtime::Result<String> {
        Ok(self.get_player(&self_)?.name.clone())
    }

    fn get_position(&mut self, self_: Resource<Player>) -> wasmtime::Result<(f64, f64, f64)> {
        Ok(self
            .require_player_state("player.get-position", &self_)?
            .position)
    }

    fn get_yaw(&mut self, self_: Resource<Player>) -> wasmtime::Result<f32> {
        Ok(self.require_player_state("player.get-yaw", &self_)?.yaw)
    }

    fn get_pitch(&mut self, self_: Resource<Player>) -> wasmtime::Result<f32> {
        Ok(self.require_player_state("player.get-pitch", &self_)?.pitch)
    }

    fn get_world(&mut self, self_: Resource<Player>) -> wasmtime::Result<Resource<World>> {
        let live = self.require_player_state("player.get-world", &self_)?;
        Ok(self.push_world(WorldHandle {
            level_index: live.level_index,
            name: live.world_name,
        }))
    }

    fn get_gamemode(&mut self, self_: Resource<Player>) -> wasmtime::Result<GameMode> {
        let live = self.require_player_state("player.get-gamemode", &self_)?;
        Ok(game_mode_from_u8(live.game_mode))
    }

    fn set_gamemode(&mut self, self_: Resource<Player>, mode: GameMode) -> wasmtime::Result<bool> {
        let conn_id = self.get_player(&self_)?.conn_id;
        self.require_player_bool(
            "player.set-gamemode",
            HostQuery::PlayerSetGameMode {
                conn_id,
                mode: game_mode_to_u8(mode),
            },
        )
    }

    fn get_locale(&mut self, self_: Resource<Player>) -> wasmtime::Result<String> {
        Ok(self
            .require_player_state("player.get-locale", &self_)?
            .locale)
    }

    fn get_ping(&mut self, self_: Resource<Player>) -> wasmtime::Result<u32> {
        Ok(self.require_player_state("player.get-ping", &self_)?.ping)
    }

    fn get_permission_level(
        &mut self,
        self_: Resource<Player>,
    ) -> wasmtime::Result<PermissionLevel> {
        let snap = self.player_snapshot_or_err(&self_)?;
        let level = match self.query_live(HostQuery::PlayerGetState(snap.conn_id)) {
            Some(HostReply::PlayerState(Some(live))) => live.snapshot.op_level,
            _ => snap.op_level,
        };
        Ok(permission_level_from_u8(level))
    }

    fn set_permission_level(
        &mut self,
        self_: Resource<Player>,
        level: PermissionLevel,
    ) -> wasmtime::Result<()> {
        let conn_id = self.get_player(&self_)?.conn_id;
        require_live_unit(
            self,
            "player.set-permission-level",
            HostQuery::PlayerSetPermissionLevel {
                conn_id,
                level: permission_level_to_u8(level),
            },
        )
    }

    fn set_permission(
        &mut self,
        self_: Resource<Player>,
        node: String,
        value: bool,
    ) -> wasmtime::Result<()> {
        let conn_id = self.get_player(&self_)?.conn_id;
        require_live_unit(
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
        let conn_id = self.get_player(&self_)?.conn_id;
        require_live_unit(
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
        let conn_id = self.get_player(&self_)?.conn_id;
        match self.require_live(
            "player.has-permission-set",
            HostQuery::PlayerGetPermissionOverride { conn_id, node },
        )? {
            HostReply::OptBool(val) => Ok(val),
            other => Err(unexpected_reply("player.has-permission-set", other)),
        }
    }

    fn has_permission(&mut self, self_: Resource<Player>, node: String) -> wasmtime::Result<bool> {
        let snap = self.player_snapshot_or_err(&self_)?;
        if let Some(HostReply::OptBool(Some(val))) =
            self.query_live(HostQuery::PlayerGetPermissionOverride {
                conn_id: snap.conn_id,
                node: node.clone(),
            })
        {
            return Ok(val);
        }
        let op_level = match self.query_live(HostQuery::PlayerGetState(snap.conn_id)) {
            Some(HostReply::PlayerState(Some(live))) => live.snapshot.op_level,
            _ => snap.op_level,
        };
        Ok(eval_permission(&self.permissions, &node, op_level))
    }

    fn get_display_name(
        &mut self,
        self_: Resource<Player>,
    ) -> wasmtime::Result<Resource<TextComponent>> {
        let snap = self.player_snapshot_or_err(&self_)?;
        let tag = match self.query_live(HostQuery::PlayerGetState(snap.conn_id)) {
            Some(HostReply::PlayerState(Some(live))) => live.snapshot.display_name,
            _ => snap.display_name,
        };
        Ok(self.push_text(PluginText::from_nbt_tag(tag)))
    }

    fn set_display_name(
        &mut self,
        self_: Resource<Player>,
        display_name: Resource<TextComponent>,
    ) -> wasmtime::Result<()> {
        let conn_id = self.get_player(&self_)?.conn_id;
        let name = self.take_text(display_name)?.to_nbt();
        require_live_unit(
            self,
            "player.set-display-name",
            HostQuery::PlayerSetDisplayName { conn_id, name },
        )
    }

    fn get_tab_list_name(
        &mut self,
        self_: Resource<Player>,
    ) -> wasmtime::Result<Option<Resource<TextComponent>>> {
        let live = self.require_player_state("player.get-tab-list-name", &self_)?;
        Ok(live
            .tab_list_name
            .map(|tag| self.push_text(PluginText::from_nbt_tag(tag))))
    }

    fn set_tab_list_name(
        &mut self,
        self_: Resource<Player>,
        name: Option<Resource<TextComponent>>,
    ) -> wasmtime::Result<()> {
        let conn_id = self.get_player(&self_)?.conn_id;
        let name = name
            .map(|tc| self.take_text(tc).map(|t| t.to_nbt()))
            .transpose()?;
        require_live_unit(
            self,
            "player.set-tab-list-name",
            HostQuery::PlayerSetTabListName { conn_id, name },
        )
    }

    fn send_system_message(
        &mut self,
        self_: Resource<Player>,
        text: Resource<TextComponent>,
        overlay: bool,
    ) -> wasmtime::Result<()> {
        let conn_id = self.get_player(&self_)?.conn_id;
        let message = self.take_text(text)?.to_nbt();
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

    fn delete_message_by_signature(
        &mut self,
        self_: Resource<Player>,
        signature: Vec<u8>,
    ) -> wasmtime::Result<()> {
        if signature.len() != 256 {
            return Err(wasmtime::format_err!(
                "player.delete-message-by-signature: signature must be 256 bytes"
            ));
        }
        let conn_id = self.get_player(&self_)?.conn_id;
        require_live_unit(
            self,
            "player.delete-message-by-signature",
            HostQuery::PlayerDeleteMessage {
                conn_id,
                signature: Some(signature),
                signature_id: None,
            },
        )
    }

    fn delete_message_by_id(
        &mut self,
        self_: Resource<Player>,
        signature_id: i32,
    ) -> wasmtime::Result<()> {
        if signature_id <= 0 {
            return Err(wasmtime::format_err!(
                "player.delete-message-by-id: signature id must be positive"
            ));
        }
        let conn_id = self.get_player(&self_)?.conn_id;
        require_live_unit(
            self,
            "player.delete-message-by-id",
            HostQuery::PlayerDeleteMessage {
                conn_id,
                signature: None,
                signature_id: Some(signature_id),
            },
        )
    }

    fn set_tab_list_header_footer(
        &mut self,
        self_: Resource<Player>,
        header: Resource<TextComponent>,
        footer: Resource<TextComponent>,
    ) -> wasmtime::Result<()> {
        let conn_id = self.get_player(&self_)?.conn_id;
        let header = self.take_text(header)?.to_nbt();
        let footer = self.take_text(footer)?.to_nbt();
        require_live_unit(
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
        let conn_id = self.get_player(&self_)?.conn_id;
        require_live_unit(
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
        let conn_id = self.get_player(&self_)?.conn_id;
        require_live_unit(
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
        let conn_id = self.get_player(&self_)?.conn_id;
        require_live_unit(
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
        let conn_id = self.get_player(&self_)?.conn_id;
        let text = self.take_text(text)?.to_nbt();
        require_live_unit(
            self,
            "player.show-title",
            HostQuery::PlayerShowTitle {
                conn_id,
                kind: TitleKind::Title,
                text,
            },
        )
    }

    fn show_subtitle(
        &mut self,
        self_: Resource<Player>,
        text: Resource<TextComponent>,
    ) -> wasmtime::Result<()> {
        let conn_id = self.get_player(&self_)?.conn_id;
        let text = self.take_text(text)?.to_nbt();
        require_live_unit(
            self,
            "player.show-subtitle",
            HostQuery::PlayerShowTitle {
                conn_id,
                kind: TitleKind::Subtitle,
                text,
            },
        )
    }

    fn show_actionbar(
        &mut self,
        self_: Resource<Player>,
        text: Resource<TextComponent>,
    ) -> wasmtime::Result<()> {
        let conn_id = self.get_player(&self_)?.conn_id;
        let text = self.take_text(text)?.to_nbt();
        require_live_unit(
            self,
            "player.show-actionbar",
            HostQuery::PlayerShowTitle {
                conn_id,
                kind: TitleKind::ActionBar,
                text,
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
        let conn_id = self.get_player(&self_)?.conn_id;
        require_live_unit(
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
        let target = entity
            .map(|ent| {
                self.entities
                    .remove(ent.rep())
                    .ok_or_else(|| wasmtime::format_err!("stale entity handle"))
                    .map(|h| handle_to_target(&h))
            })
            .transpose()?;
        let conn_id = self.get_player(&self_)?.conn_id;
        require_live_unit(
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
        let conn_id = self.get_player(&self_)?.conn_id;
        require_live_unit(
            self,
            "player.set-camera-entity-id",
            HostQuery::PlayerSetCameraEntityId {
                conn_id,
                entity_id: i32::try_from(entity_id).unwrap_or(0),
            },
        )
    }

    fn get_camera_entity_id(&mut self, self_: Resource<Player>) -> wasmtime::Result<u32> {
        Ok(self
            .require_player_state("player.get-camera-entity-id", &self_)?
            .camera_entity_id)
    }

    fn reset_camera(&mut self, self_: Resource<Player>) -> wasmtime::Result<()> {
        let conn_id = self.get_player(&self_)?.conn_id;
        require_live_unit(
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
        let conn_id = self.get_player(&self_)?.conn_id;
        require_live_unit(
            self,
            "player.play-sound",
            HostQuery::PlayerPlaySound {
                conn_id,
                request: Box::new(SoundRequest {
                    sound_name: sound_name(sound),
                    is_custom: false,
                    category: sound_category_id(category),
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
        let conn_id = self.get_player(&self_)?.conn_id;
        require_live_unit(
            self,
            "player.play-sound-at",
            HostQuery::PlayerPlaySound {
                conn_id,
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

    fn stop_sound(
        &mut self,
        self_: Resource<Player>,
        sound: Option<Sound>,
        category: Option<SoundCategory>,
    ) -> wasmtime::Result<()> {
        let conn_id = self.get_player(&self_)?.conn_id;
        require_live_unit(
            self,
            "player.stop-sound",
            HostQuery::PlayerStopSound {
                conn_id,
                sound_name: sound.map(sound_name),
                category: category.map(sound_category_id),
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
        let conn_id = self.get_player(&self_)?.conn_id;
        require_live_unit(
            self,
            "player.play-custom-sound",
            HostQuery::PlayerPlaySound {
                conn_id,
                request: Box::new(SoundRequest {
                    sound_name,
                    is_custom: true,
                    category: sound_category_id(category),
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
        let conn_id = self.get_player(&self_)?.conn_id;
        require_live_unit(
            self,
            "player.play-custom-sound-at",
            HostQuery::PlayerPlaySound {
                conn_id,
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

    fn stop_custom_sound(
        &mut self,
        self_: Resource<Player>,
        sound_name: Option<String>,
        category: Option<SoundCategory>,
    ) -> wasmtime::Result<()> {
        let conn_id = self.get_player(&self_)?.conn_id;
        require_live_unit(
            self,
            "player.stop-custom-sound",
            HostQuery::PlayerStopSound {
                conn_id,
                sound_name,
                category: category.map(sound_category_id),
            },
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
        let conn_id = self.get_player(&self_)?.conn_id;
        require_live_unit(
            self,
            "player.spawn-particles",
            HostQuery::PlayerSpawnParticles {
                conn_id,
                request: Box::new(ParticleRequest {
                    particle_name: particle_name(particle),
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
        let conn_id = self.get_player(&self_)?.conn_id;
        require_live_unit(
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
        let conn_id = self.get_player(&self_)?.conn_id;
        require_live_unit(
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
        if !yaw.is_finite() {
            return Err(wasmtime::format_err!("invalid hurt animation yaw {yaw}"));
        }
        let conn_id = self.get_player(&self_)?.conn_id;
        require_live_unit(
            self,
            "player.send-hurt-animation",
            HostQuery::PlayerSendHurtAnimation { conn_id, yaw },
        )
    }

    fn open_book(&mut self, self_: Resource<Player>, hand: Hand) -> wasmtime::Result<()> {
        let conn_id = self.get_player(&self_)?.conn_id;
        require_live_unit(
            self,
            "player.open-book",
            HostQuery::PlayerOpenBook {
                conn_id,
                hand: match hand {
                    Hand::Right => 0,
                    Hand::Left => 1,
                },
            },
        )
    }

    fn open_sign_editor(
        &mut self,
        self_: Resource<Player>,
        pos: BlockPos,
        is_front_text: bool,
    ) -> wasmtime::Result<()> {
        let conn_id = self.get_player(&self_)?.conn_id;
        require_live_unit(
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
        let conn_id = self.get_player(&self_)?.conn_id;
        require_live_unit(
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
        let conn_id = self.get_player(&self_)?.conn_id;
        require_live_unit(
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

    fn set_movement_locked(
        &mut self,
        self_: Resource<Player>,
        locked: bool,
    ) -> wasmtime::Result<()> {
        let conn_id = self.get_player(&self_)?.conn_id;
        require_live_unit(
            self,
            "player.set-movement-locked",
            HostQuery::PlayerSetMovementLocked { conn_id, locked },
        )
    }

    fn is_movement_locked(&mut self, self_: Resource<Player>) -> wasmtime::Result<bool> {
        let conn_id = self.get_player(&self_)?.conn_id;
        self.require_player_bool(
            "player.is-movement-locked",
            HostQuery::PlayerIsMovementLocked(conn_id),
        )
    }

    fn set_freeze_ticks(&mut self, self_: Resource<Player>, ticks: i32) -> wasmtime::Result<()> {
        let conn_id = self.get_player(&self_)?.conn_id;
        require_live_unit(
            self,
            "player.set-freeze-ticks",
            HostQuery::PlayerSetFreezeTicks {
                conn_id,
                ticks: ticks.max(0),
            },
        )
    }

    fn get_freeze_ticks(&mut self, self_: Resource<Player>) -> wasmtime::Result<i32> {
        Ok(self
            .require_player_state("player.get-freeze-ticks", &self_)?
            .freeze_ticks)
    }

    fn set_server_links(
        &mut self,
        self_: Resource<Player>,
        links: Vec<ServerLink>,
    ) -> wasmtime::Result<()> {
        let conn_id = self.get_player(&self_)?.conn_id;
        let converted = server_links_from_wit(self, links)?;
        require_live_unit(
            self,
            "player.set-server-links",
            HostQuery::PlayerSetServerLinks {
                conn_id,
                links: converted,
            },
        )
    }

    fn teleport(
        &mut self,
        self_: Resource<Player>,
        position: (f64, f64, f64),
        yaw: Option<f32>,
        pitch: Option<f32>,
        world: Resource<World>,
    ) -> wasmtime::Result<()> {
        let world_handle = self.take_world(world)?;
        validate_teleport_args(position, yaw, pitch)?;
        let conn_id = self.get_player(&self_)?.conn_id;
        require_live_unit(
            self,
            "player.teleport",
            HostQuery::PlayerTeleport {
                conn_id,
                level: world_handle.level_index,
                pos: [position.0, position.1, position.2],
                yaw,
                pitch,
            },
        )
    }

    fn teleport_world(
        &mut self,
        self_: Resource<Player>,
        world_ref: Resource<World>,
        position: (f64, f64, f64),
        yaw: Option<f32>,
        pitch: Option<f32>,
    ) -> wasmtime::Result<()> {
        self.teleport(self_, position, yaw, pitch, world_ref)
    }

    fn respawn(&mut self, self_: Resource<Player>) -> wasmtime::Result<()> {
        let conn_id = self.get_player(&self_)?.conn_id;
        require_live_unit(self, "player.respawn", HostQuery::PlayerRespawn(conn_id))
    }

    fn open_gui(
        &mut self,
        self_: Resource<Player>,
        gui_ref: Resource<Gui>,
    ) -> wasmtime::Result<()> {
        let conn_id = self.get_player(&self_)?.conn_id;
        let gui_id = self.get_gui_id(&gui_ref)?;
        require_live_unit(
            self,
            "player.open-gui",
            HostQuery::PlayerOpenGui { conn_id, gui_id },
        )
    }

    fn ban(&mut self, self_: Resource<Player>, options: BanPlayerOptions) -> wasmtime::Result<()> {
        self.player_ban_action(self_, options)
    }

    fn ban_ip(&mut self, self_: Resource<Player>, options: BanIpOptions) -> wasmtime::Result<()> {
        self.player_ban_ip_action(self_, options)
    }

    fn transfer(
        &mut self,
        self_: Resource<Player>,
        host: String,
        port: u16,
    ) -> wasmtime::Result<()> {
        let conn_id = self.get_player(&self_)?.conn_id;
        require_live_unit(
            self,
            "player.transfer",
            HostQuery::PlayerTransfer {
                conn_id,
                host,
                port,
            },
        )
    }

    fn add_effect(
        &mut self,
        self_: Resource<Player>,
        effect: StatusEffectInstance,
    ) -> wasmtime::Result<()> {
        let conn_id = self.get_player(&self_)?.conn_id;
        require_live_unit(
            self,
            "player.add-effect",
            HostQuery::PlayerAddEffect {
                conn_id,
                effect: StatusEffectWire {
                    effect_name: status_effect_name(effect.effect_type).to_owned(),
                    duration: effect.duration,
                    amplifier: effect.amplifier,
                    ambient: effect.ambient,
                    show_particles: effect.show_particles,
                    show_icon: effect.show_icon,
                },
            },
        )
    }

    fn remove_effect(
        &mut self,
        self_: Resource<Player>,
        effect: StatusEffectType,
    ) -> wasmtime::Result<()> {
        let conn_id = self.get_player(&self_)?.conn_id;
        require_live_unit(
            self,
            "player.remove-effect",
            HostQuery::PlayerRemoveEffect {
                conn_id,
                effect_name: status_effect_name(effect).to_owned(),
            },
        )
    }

    fn clear_effects(&mut self, self_: Resource<Player>) -> wasmtime::Result<()> {
        let conn_id = self.get_player(&self_)?.conn_id;
        require_live_unit(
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
        let conn_id = self.get_player(&self_)?.conn_id;
        self.require_player_bool(
            "player.has-effect",
            HostQuery::PlayerHasEffect {
                conn_id,
                effect_name: status_effect_name(effect).to_owned(),
            },
        )
    }

    fn get_effect(
        &mut self,
        self_: Resource<Player>,
        effect: StatusEffectType,
    ) -> wasmtime::Result<Option<StatusEffectInstance>> {
        let conn_id = self.get_player(&self_)?.conn_id;
        match self.require_live(
            "player.get-effect",
            HostQuery::PlayerGetEffect {
                conn_id,
                effect_name: status_effect_name(effect).to_owned(),
            },
        )? {
            HostReply::StatusEffect(None) => Ok(None),
            HostReply::StatusEffect(Some(wire)) => Ok(Some(StatusEffectInstance {
                effect_type: status_effect_from_name(&wire.effect_name).unwrap_or(effect),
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
        let conn_id = self.get_player(&self_)?.conn_id;
        match self.require_live(
            "player.get-active-effects",
            HostQuery::PlayerGetActiveEffects(conn_id),
        )? {
            HostReply::StatusEffects(list) => Ok(list
                .into_iter()
                .filter_map(|wire| {
                    Some(StatusEffectInstance {
                        effect_type: status_effect_from_name(&wire.effect_name)?,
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

    fn heal(&mut self, self_: Resource<Player>, amount: f32) -> wasmtime::Result<()> {
        if !amount.is_finite() {
            return Err(wasmtime::format_err!("invalid heal amount {amount}"));
        }
        let conn_id = self.get_player(&self_)?.conn_id;
        require_live_unit(
            self,
            "player.heal",
            HostQuery::PlayerHeal {
                conn_id,
                amount: amount.max(0.0),
            },
        )
    }

    fn damage(
        &mut self,
        self_: Resource<Player>,
        amount: f32,
        damage_type: DamageType,
    ) -> wasmtime::Result<()> {
        if !amount.is_finite() {
            return Err(wasmtime::format_err!("invalid damage amount {amount}"));
        }
        let conn_id = self.get_player(&self_)?.conn_id;
        require_live_unit(
            self,
            "player.damage",
            HostQuery::PlayerDamage {
                conn_id,
                amount: amount.max(0.0),
                damage_type: damage_type_name(damage_type).to_owned(),
            },
        )
    }

    fn kill(&mut self, self_: Resource<Player>) -> wasmtime::Result<()> {
        let conn_id = self.get_player(&self_)?.conn_id;
        require_live_unit(self, "player.kill", HostQuery::PlayerKill(conn_id))
    }

    fn get_statistic(
        &mut self,
        self_: Resource<Player>,
        category: StatisticCategory,
        stat_id: i32,
    ) -> wasmtime::Result<i32> {
        let conn_id = self.get_player(&self_)?.conn_id;
        match self.require_live(
            "player.get-statistic",
            HostQuery::PlayerGetStatistic {
                conn_id,
                category: statistic_category_id(category),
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
        let conn_id = self.get_player(&self_)?.conn_id;
        match self.require_live(
            "player.set-statistic",
            HostQuery::PlayerSetStatistic {
                conn_id,
                category: statistic_category_id(category),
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
        let conn_id = self.get_player(&self_)?.conn_id;
        let current = match self.require_live(
            "player.increment-statistic",
            HostQuery::PlayerGetStatistic {
                conn_id,
                category: statistic_category_id(category),
                stat_id,
            },
        )? {
            HostReply::I32(value) => value,
            HostReply::Result(Err(err)) => {
                return Err(wasmtime::format_err!("player.increment-statistic: {err}"));
            }
            other => return Err(unexpected_reply("player.increment-statistic", other)),
        };
        let next = current.saturating_add(amount);
        match self.require_live(
            "player.increment-statistic",
            HostQuery::PlayerSetStatistic {
                conn_id,
                category: statistic_category_id(category),
                stat_id,
                value: next,
            },
        )? {
            HostReply::Unit => Ok(()),
            HostReply::Result(Err(err)) => {
                Err(wasmtime::format_err!("player.increment-statistic: {err}"))
            }
            other => Err(unexpected_reply("player.increment-statistic", other)),
        }
    }

    fn get_custom_statistic(
        &mut self,
        self_: Resource<Player>,
        stat: CustomStatistic,
    ) -> wasmtime::Result<i32> {
        let conn_id = self.get_player(&self_)?.conn_id;
        match self.require_live(
            "player.get-custom-statistic",
            HostQuery::PlayerGetCustomStatistic {
                conn_id,
                stat_id: custom_statistic_id(stat),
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
        let conn_id = self.get_player(&self_)?.conn_id;
        match self.require_live(
            "player.set-custom-statistic",
            HostQuery::PlayerSetCustomStatistic {
                conn_id,
                stat_id: custom_statistic_id(stat),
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
        let conn_id = self.get_player(&self_)?.conn_id;
        let stat_id = custom_statistic_id(stat);
        let current = match self.require_live(
            "player.increment-custom-statistic",
            HostQuery::PlayerGetCustomStatistic { conn_id, stat_id },
        )? {
            HostReply::I32(value) => value,
            HostReply::Result(Err(err)) => {
                return Err(wasmtime::format_err!(
                    "player.increment-custom-statistic: {err}"
                ));
            }
            other => {
                return Err(unexpected_reply("player.increment-custom-statistic", other));
            }
        };
        let next = current.saturating_add(amount);
        match self.require_live(
            "player.increment-custom-statistic",
            HostQuery::PlayerSetCustomStatistic {
                conn_id,
                stat_id,
                value: next,
            },
        )? {
            HostReply::Unit => Ok(()),
            HostReply::Result(Err(err)) => Err(wasmtime::format_err!(
                "player.increment-custom-statistic: {err}"
            )),
            other => Err(unexpected_reply("player.increment-custom-statistic", other)),
        }
    }

    fn send_stats(&mut self, self_: Resource<Player>) -> wasmtime::Result<()> {
        let conn_id = self.get_player(&self_)?.conn_id;
        require_live_unit(
            self,
            "player.send-stats",
            HostQuery::PlayerSendStats(conn_id),
        )
    }

    fn get_team(&mut self, self_: Resource<Player>) -> wasmtime::Result<Option<String>> {
        Ok(self.require_player_state("player.get-team", &self_)?.team)
    }

    fn start_cooldown(
        &mut self,
        self_: Resource<Player>,
        group: String,
        duration_ticks: i32,
    ) -> wasmtime::Result<()> {
        let conn_id = self.get_player(&self_)?.conn_id;
        require_live_unit(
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
        let conn_id = self.get_player(&self_)?.conn_id;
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
        let conn_id = self.get_player(&self_)?.conn_id;
        require_live_unit(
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
        let conn_id = self.get_player(&self_)?.conn_id;
        require_live_unit(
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
        let conn_id = self.get_player(&self_)?.conn_id;
        require_live_unit(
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
        let conn_id = self.get_player(&self_)?.conn_id;
        require_live_unit(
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
        let conn_id = self.get_player(&self_)?.conn_id;
        Ok(self.push_player_inventory(conn_id))
    }

    fn get_ender_chest(
        &mut self,
        self_: Resource<Player>,
    ) -> wasmtime::Result<Resource<Inventory>> {
        let conn_id = self.get_player(&self_)?.conn_id;
        Ok(self.push_inventory(InventoryTarget::PlayerEnder(conn_id)))
    }

    fn get_selected_slot(&mut self, self_: Resource<Player>) -> wasmtime::Result<u8> {
        Ok(self
            .require_player_state("player.get-selected-slot", &self_)?
            .selected_slot)
    }

    fn get_item_in_hand(
        &mut self,
        self_: Resource<Player>,
        hand: Hand,
    ) -> wasmtime::Result<Option<Resource<ItemStack>>> {
        let conn_id = self.get_player(&self_)?.conn_id;
        query_equip_get(
            self,
            "player.get-item-in-hand",
            conn_id,
            equip_slot_from_hand(hand),
        )
    }

    fn get_inventory_item(
        &mut self,
        self_: Resource<Player>,
        slot: u8,
    ) -> wasmtime::Result<Option<Resource<ItemStack>>> {
        let conn_id = self.get_player(&self_)?.conn_id;
        query_inventory_get_item(
            self,
            "player.get-inventory-item",
            InventoryTarget::PlayerMain(conn_id),
            u32::from(slot),
        )
    }

    fn set_item_in_hand(
        &mut self,
        self_: Resource<Player>,
        hand: Hand,
        stack: Option<Resource<ItemStack>>,
    ) -> wasmtime::Result<()> {
        let conn_id = self.get_player(&self_)?.conn_id;
        query_equip_set(
            self,
            "player.set-item-in-hand",
            conn_id,
            equip_slot_from_hand(hand),
            stack,
        )
    }

    fn set_inventory_item(
        &mut self,
        self_: Resource<Player>,
        slot: u8,
        stack: Option<Resource<ItemStack>>,
    ) -> wasmtime::Result<()> {
        let conn_id = self.get_player(&self_)?.conn_id;
        query_inventory_set_item(
            self,
            "player.set-inventory-item",
            InventoryTarget::PlayerMain(conn_id),
            u32::from(slot),
            stack,
        )
    }

    fn get_ender_chest_item(
        &mut self,
        self_: Resource<Player>,
        slot: u8,
    ) -> wasmtime::Result<Option<Resource<ItemStack>>> {
        let conn_id = self.get_player(&self_)?.conn_id;
        query_inventory_get_item(
            self,
            "player.get-ender-chest-item",
            InventoryTarget::PlayerEnder(conn_id),
            u32::from(slot),
        )
    }

    fn set_ender_chest_item(
        &mut self,
        self_: Resource<Player>,
        slot: u8,
        stack: Option<Resource<ItemStack>>,
    ) -> wasmtime::Result<()> {
        let conn_id = self.get_player(&self_)?.conn_id;
        query_inventory_set_item(
            self,
            "player.set-ender-chest-item",
            InventoryTarget::PlayerEnder(conn_id),
            u32::from(slot),
            stack,
        )
    }

    fn clear_ender_chest(&mut self, self_: Resource<Player>) -> wasmtime::Result<()> {
        let conn_id = self.get_player(&self_)?.conn_id;
        require_live_unit(
            self,
            "player.clear-ender-chest",
            HostQuery::InventoryClear(InventoryTarget::PlayerEnder(conn_id)),
        )
    }

    fn open_ender_chest(&mut self, self_: Resource<Player>) -> wasmtime::Result<()> {
        let conn_id = self.get_player(&self_)?.conn_id;
        require_live_unit(
            self,
            "player.open-ender-chest",
            HostQuery::PlayerOpenEnderChest(conn_id),
        )
    }

    fn get_health(&mut self, self_: Resource<Player>) -> wasmtime::Result<f32> {
        Ok(self
            .require_player_state("player.get-health", &self_)?
            .health)
    }

    fn set_health(&mut self, self_: Resource<Player>, health: f32) -> wasmtime::Result<()> {
        if !health.is_finite() {
            return Err(wasmtime::format_err!("invalid player health {health}"));
        }
        let conn_id = self.get_player(&self_)?.conn_id;
        require_live_unit(
            self,
            "player.set-health",
            HostQuery::PlayerSetHealth { conn_id, health },
        )
    }

    fn get_max_health(&mut self, self_: Resource<Player>) -> wasmtime::Result<f32> {
        Ok(self
            .require_player_state("player.get-max-health", &self_)?
            .max_health)
    }

    fn set_max_health(&mut self, self_: Resource<Player>, max_health: f32) -> wasmtime::Result<()> {
        if !max_health.is_finite() || max_health <= 0.0 {
            return Err(wasmtime::format_err!(
                "invalid player max health {max_health}"
            ));
        }
        let conn_id = self.get_player(&self_)?.conn_id;
        require_live_unit(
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
            .require_player_state("player.get-food-level", &self_)?
            .food_level)
    }

    fn set_food_level(&mut self, self_: Resource<Player>, food_level: u8) -> wasmtime::Result<()> {
        let conn_id = self.get_player(&self_)?.conn_id;
        require_live_unit(
            self,
            "player.set-food-level",
            HostQuery::PlayerSetFood {
                conn_id,
                level: Some(i32::from(food_level.min(20))),
                saturation: None,
                exhaustion: None,
            },
        )
    }

    fn get_saturation(&mut self, self_: Resource<Player>) -> wasmtime::Result<f32> {
        Ok(self
            .require_player_state("player.get-saturation", &self_)?
            .saturation)
    }

    fn set_saturation(&mut self, self_: Resource<Player>, saturation: f32) -> wasmtime::Result<()> {
        if !saturation.is_finite() {
            return Err(wasmtime::format_err!(
                "invalid player saturation {saturation}"
            ));
        }
        let conn_id = self.get_player(&self_)?.conn_id;
        require_live_unit(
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
            .require_player_state("player.get-exhaustion", &self_)?
            .exhaustion)
    }

    fn set_exhaustion(&mut self, self_: Resource<Player>, exhaustion: f32) -> wasmtime::Result<()> {
        if !exhaustion.is_finite() {
            return Err(wasmtime::format_err!(
                "invalid player exhaustion {exhaustion}"
            ));
        }
        let conn_id = self.get_player(&self_)?.conn_id;
        require_live_unit(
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
            .require_player_state("player.get-absorption", &self_)?
            .absorption)
    }

    fn set_absorption(&mut self, self_: Resource<Player>, absorption: f32) -> wasmtime::Result<()> {
        if !absorption.is_finite() {
            return Err(wasmtime::format_err!(
                "invalid player absorption {absorption}"
            ));
        }
        let conn_id = self.get_player(&self_)?.conn_id;
        require_live_unit(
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
            .require_player_state("player.get-experience-level", &self_)?
            .exp_level)
    }

    fn get_experience_progress(&mut self, self_: Resource<Player>) -> wasmtime::Result<f32> {
        Ok(self
            .require_player_state("player.get-experience-progress", &self_)?
            .exp_progress)
    }

    fn get_experience_points(&mut self, self_: Resource<Player>) -> wasmtime::Result<i32> {
        Ok(self
            .require_player_state("player.get-experience-points", &self_)?
            .exp_points)
    }

    fn set_experience_level(
        &mut self,
        self_: Resource<Player>,
        level: i32,
    ) -> wasmtime::Result<()> {
        let conn_id = self.get_player(&self_)?.conn_id;
        require_live_unit(
            self,
            "player.set-experience-level",
            HostQuery::PlayerModifyExp {
                conn_id,
                op: ExpOp::SetLevel(level.max(0)),
            },
        )
    }

    fn set_experience_progress(
        &mut self,
        self_: Resource<Player>,
        progress: f32,
    ) -> wasmtime::Result<()> {
        if !progress.is_finite() {
            return Err(wasmtime::format_err!(
                "invalid experience progress {progress}"
            ));
        }
        let conn_id = self.get_player(&self_)?.conn_id;
        require_live_unit(
            self,
            "player.set-experience-progress",
            HostQuery::PlayerModifyExp {
                conn_id,
                op: ExpOp::SetProgress(progress),
            },
        )
    }

    fn set_experience_points(
        &mut self,
        self_: Resource<Player>,
        points: i32,
    ) -> wasmtime::Result<()> {
        let conn_id = self.get_player(&self_)?.conn_id;
        require_live_unit(
            self,
            "player.set-experience-points",
            HostQuery::PlayerModifyExp {
                conn_id,
                op: ExpOp::SetPoints(points.max(0)),
            },
        )
    }

    fn add_experience_levels(
        &mut self,
        self_: Resource<Player>,
        levels: i32,
    ) -> wasmtime::Result<()> {
        let conn_id = self.get_player(&self_)?.conn_id;
        require_live_unit(
            self,
            "player.add-experience-levels",
            HostQuery::PlayerModifyExp {
                conn_id,
                op: ExpOp::AddLevels(levels),
            },
        )
    }

    fn add_experience_points(
        &mut self,
        self_: Resource<Player>,
        points: i32,
    ) -> wasmtime::Result<()> {
        let conn_id = self.get_player(&self_)?.conn_id;
        require_live_unit(
            self,
            "player.add-experience-points",
            HostQuery::PlayerModifyExp {
                conn_id,
                op: ExpOp::AddPoints(points),
            },
        )
    }

    fn is_flying(&mut self, self_: Resource<Player>) -> wasmtime::Result<bool> {
        Ok(self
            .require_player_state("player.is-flying", &self_)?
            .flying)
    }

    fn set_flying(&mut self, self_: Resource<Player>, flying: bool) -> wasmtime::Result<()> {
        let conn_id = self.get_player(&self_)?.conn_id;
        require_live_unit(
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
        let live = self.require_player_state("player.get-abilities", &self_)?;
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
        let conn_id = self.get_player(&self_)?.conn_id;
        require_live_unit(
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
        Ok(self.require_player_state("player.get-ip", &self_)?.ip)
    }

    fn get_skin(&mut self, self_: Resource<Player>) -> wasmtime::Result<Option<PlayerSkin>> {
        let conn_id = self.get_player(&self_)?.conn_id;
        match self.require_live("player.get-skin", HostQuery::PlayerGetSkin(conn_id))? {
            HostReply::Skin(opt) => {
                Ok(opt.map(|(value, signature)| PlayerSkin { value, signature }))
            }
            other => Err(unexpected_reply("player.get-skin", other)),
        }
    }

    fn set_skin(&mut self, self_: Resource<Player>, skin: PlayerSkin) -> wasmtime::Result<()> {
        let conn_id = self.get_player(&self_)?.conn_id;
        require_live_unit(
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
            .require_player_state("player.get-skin-parts", &self_)?
            .skin_parts;
        Ok(skin_parts_from_u8(bits))
    }

    fn set_skin_parts(
        &mut self,
        self_: Resource<Player>,
        parts: SkinParts,
    ) -> wasmtime::Result<()> {
        let conn_id = self.get_player(&self_)?.conn_id;
        require_live_unit(
            self,
            "player.set-skin-parts",
            HostQuery::PlayerSetSkinParts {
                conn_id,
                parts: skin_parts_to_u8(parts),
            },
        )
    }

    fn set_player_time(
        &mut self,
        self_: Resource<Player>,
        time: u64,
        relative: bool,
    ) -> wasmtime::Result<()> {
        let conn_id = self.get_player(&self_)?.conn_id;
        require_live_unit(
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
        let conn_id = self.get_player(&self_)?.conn_id;
        require_live_unit(
            self,
            "player.reset-player-time",
            HostQuery::PlayerResetTime(conn_id),
        )
    }

    fn get_player_time(&mut self, self_: Resource<Player>) -> wasmtime::Result<Option<u64>> {
        let conn_id = self.get_player(&self_)?.conn_id;
        match self.require_live("player.get-player-time", HostQuery::PlayerGetTime(conn_id))? {
            HostReply::PlayerTime(value) => Ok(value.map(|(time, _)| time)),
            other => Err(unexpected_reply("player.get-player-time", other)),
        }
    }

    fn is_player_time_relative(&mut self, self_: Resource<Player>) -> wasmtime::Result<bool> {
        let conn_id = self.get_player(&self_)?.conn_id;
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
        let conn_id = self.get_player(&self_)?.conn_id;
        require_live_unit(
            self,
            "player.set-player-weather",
            HostQuery::PlayerSetWeather {
                conn_id,
                rain: matches!(weather, PlayerWeather::Downfall),
            },
        )
    }

    fn reset_player_weather(&mut self, self_: Resource<Player>) -> wasmtime::Result<()> {
        let conn_id = self.get_player(&self_)?.conn_id;
        require_live_unit(
            self,
            "player.reset-player-weather",
            HostQuery::PlayerResetWeather(conn_id),
        )
    }

    fn get_player_weather(
        &mut self,
        self_: Resource<Player>,
    ) -> wasmtime::Result<Option<PlayerWeather>> {
        let conn_id = self.get_player(&self_)?.conn_id;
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
        let conn_id = self.get_player(&self_)?.conn_id;
        require_live_unit(
            self,
            "player.set-compass-target",
            HostQuery::PlayerSetCompassTarget {
                conn_id,
                pos: [pos.0, pos.1, pos.2],
            },
        )
    }

    fn get_compass_target(&mut self, self_: Resource<Player>) -> wasmtime::Result<(f64, f64, f64)> {
        let conn_id = self.get_player(&self_)?.conn_id;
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
        let conn_id = self.get_player(&self_)?.conn_id;
        require_live_unit(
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
        let conn_id = self.get_player(&self_)?.conn_id;
        match self.require_live(
            "player.get-respawn-location",
            HostQuery::PlayerGetRespawnLocation(conn_id),
        )? {
            HostReply::OptPosition(pos) => Ok(pos.map(|[x, y, z]| (x, y, z))),
            other => Err(unexpected_reply("player.get-respawn-location", other)),
        }
    }

    fn hide_player(
        &mut self,
        self_: Resource<Player>,
        other: Resource<Player>,
    ) -> wasmtime::Result<()> {
        let target = self.take_player(other)?.conn_id;
        let viewer = self.get_player(&self_)?.conn_id;
        require_live_unit(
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
        let target = self.take_player(other)?.conn_id;
        let viewer = self.get_player(&self_)?.conn_id;
        require_live_unit(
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
        let target = self.take_player(other)?.conn_id;
        let viewer = self.get_player(&self_)?.conn_id;
        self.require_player_bool("player.can-see", HostQuery::PlayerCanSee { viewer, target })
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
        let conn_id = self.get_player(&self_)?.conn_id;
        require_live_unit(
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
        let conn_id = self.get_player(&self_)?.conn_id;
        require_live_unit(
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
        let conn_id = self.get_player(&self_)?.conn_id;
        match self.require_live(
            "player.get-item-cooldown",
            HostQuery::PlayerGetItemCooldown { conn_id, item_id },
        )? {
            HostReply::OptI32(opt) => Ok(opt),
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
            .is_some_and(|t| t > 0))
    }

    fn ray_trace_block(
        &mut self,
        self_: Resource<Player>,
        max_distance: f64,
        include_fluids: bool,
    ) -> wasmtime::Result<Option<RayTraceBlockResult>> {
        self.player_raycast_block(
            "player.ray-trace-block",
            &self_,
            max_distance,
            include_fluids,
        )
        .map(|opt| opt.map(ray_block_hit_to_wit))
    }

    fn ray_trace_entity(
        &mut self,
        self_: Resource<Player>,
        max_distance: f64,
    ) -> wasmtime::Result<Option<RayTraceEntityResult>> {
        let conn_id = self.get_player(&self_)?.conn_id;
        match self.require_live(
            "player.ray-trace-entity",
            HostQuery::EntityRaycastEntity {
                target: EntityTarget::Player(conn_id),
                max_distance,
            },
        )? {
            HostReply::RaycastEntities(mut list) => Ok(if list.is_empty() {
                None
            } else {
                Some(ray_entity_hit_to_wit(self, list.swap_remove(0)))
            }),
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
        self.player_raycast_block(
            "player.get-target-block",
            &self_,
            f64::from(max_distance),
            false,
        )
        .map(|opt| {
            opt.map(|hit| {
                (
                    f64::from(hit.pos[0]),
                    f64::from(hit.pos[1]),
                    f64::from(hit.pos[2]),
                )
            })
        })
    }

    fn get_target_block_exact(
        &mut self,
        self_: Resource<Player>,
        max_distance: f64,
        include_fluids: bool,
    ) -> wasmtime::Result<Option<RayTraceBlockResult>> {
        self.ray_trace_block(self_, max_distance, include_fluids)
    }

    fn launch_projectile(
        &mut self,
        self_: Resource<Player>,
        type_: ProjectileType,
    ) -> wasmtime::Result<Option<Resource<Entity>>> {
        let conn_id = self.get_player(&self_)?.conn_id;
        let entity_type = projectile_type_name(type_).to_owned();
        match self.require_live(
            "player.launch-projectile",
            HostQuery::PlayerLaunchProjectile {
                conn_id,
                entity_type,
            },
        )? {
            HostReply::Entity(opt) => {
                Ok(opt.map(|snap| self.push_entity(entity_handle_from_snapshot(&snap))))
            }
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

    fn award_advancement_criterion(
        &mut self,
        _self_: Resource<Player>,
        _advancement_id: String,
        _criterion: String,
    ) -> wasmtime::Result<bool> {
        Err(unsupported("player.award-advancement-criterion"))
    }

    fn revoke_advancement_criterion(
        &mut self,
        _self_: Resource<Player>,
        _advancement_id: String,
        _criterion: String,
    ) -> wasmtime::Result<bool> {
        Err(unsupported("player.revoke-advancement-criterion"))
    }

    fn award_advancement(
        &mut self,
        _self_: Resource<Player>,
        _advancement_id: String,
    ) -> wasmtime::Result<bool> {
        Err(unsupported("player.award-advancement"))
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
        let snap = self.player_snapshot_or_err(&self_)?;
        Ok(Some(self.push_java_player(snap)))
    }

    fn as_bedrock(
        &mut self,
        _self_: Resource<Player>,
    ) -> wasmtime::Result<Option<Resource<BedrockPlayer>>> {
        Ok(None)
    }

    fn drop(&mut self, rep: Resource<Player>) -> wasmtime::Result<()> {
        self.players.remove(rep.rep());
        Ok(())
    }
}

impl HostJavaPlayer for PluginState {
    fn get_version(
        &mut self,
        self_: Resource<JavaPlayer>,
    ) -> wasmtime::Result<JavaMinecraftVersion> {
        let _ = self.get_java_player(&self_)?;
        Ok(JavaMinecraftVersion::Unknown)
    }

    fn get_brand(&mut self, self_: Resource<JavaPlayer>) -> wasmtime::Result<String> {
        Ok(self
            .require_java_player_state("java-player.get-brand", &self_)?
            .brand)
    }

    fn get_server_address(&mut self, self_: Resource<JavaPlayer>) -> wasmtime::Result<String> {
        let conn_id = self.get_java_player(&self_)?.conn_id;
        match self.require_live(
            "java-player.get-server-address",
            HostQuery::PlayerGetServerAddress(conn_id),
        )? {
            HostReply::String(s) => Ok(s),
            other => Err(unexpected_reply("java-player.get-server-address", other)),
        }
    }

    fn get_settings(
        &mut self,
        self_: Resource<JavaPlayer>,
    ) -> wasmtime::Result<JavaPlayerSettings> {
        let live = self.require_java_player_state("java-player.get-settings", &self_)?;
        Ok(JavaPlayerSettings {
            locale: live.locale,
            view_distance: live.view_distance,
            chat_mode: chat_mode_from_i32(live.chat_mode),
            chat_colors: live.chat_colors,
            skin_parts: skin_parts_from_u8(live.skin_parts),
            main_hand: if live.main_hand == 0 {
                Hand::Left
            } else {
                Hand::Right
            },
            text_filtering: live.text_filtering,
            server_listing: live.server_listing,
        })
    }

    fn send_packet(
        &mut self,
        self_: Resource<JavaPlayer>,
        packet: JavaPacket,
    ) -> wasmtime::Result<()> {
        let conn_id = self.get_java_player(&self_)?.conn_id;
        let bytes = super::java_packets::clientbound::encode(&packet)
            .map_err(|message| wasmtime::format_err!("java-player.send-packet: {message}"))?;
        match self.require_live(
            "java-player.send-packet",
            HostQuery::PlayerSendRawPacket { conn_id, bytes },
        )? {
            HostReply::Result(Ok(())) | HostReply::Unit => Ok(()),
            HostReply::Result(Err(message)) => Err(wasmtime::format_err!("{message}")),
            other => Err(unexpected_reply("java-player.send-packet", other)),
        }
    }

    fn send_custom_payload(
        &mut self,
        self_: Resource<JavaPlayer>,
        channel: String,
        data: Vec<u8>,
    ) -> wasmtime::Result<()> {
        let conn_id = self.get_java_player(&self_)?.conn_id;
        match self.require_live(
            "java-player.send-custom-payload",
            HostQuery::PlayerSendCustomPayload {
                conn_id,
                channel,
                data,
            },
        )? {
            HostReply::Result(Ok(())) | HostReply::Unit => Ok(()),
            HostReply::Result(Err(msg)) => Err(wasmtime::format_err!("{msg}")),
            other => Err(unexpected_reply("java-player.send-custom-payload", other)),
        }
    }

    fn show_dialog(
        &mut self,
        _self_: Resource<JavaPlayer>,
        dialog: Dialog,
    ) -> wasmtime::Result<()> {
        drain_dialog_texts(self, dialog);
        Err(unsupported("java-player.show-dialog"))
    }

    fn clear_dialog(&mut self, _self_: Resource<JavaPlayer>) -> wasmtime::Result<()> {
        Err(unsupported("java-player.clear-dialog"))
    }

    fn get_scoreboard(
        &mut self,
        self_: Resource<JavaPlayer>,
    ) -> wasmtime::Result<Resource<Scoreboard>> {
        let conn_id = self.get_java_player(&self_)?.conn_id;
        Ok(self.push_scoreboard(ScoreboardTarget::Player(conn_id)))
    }

    fn reset_scoreboard(&mut self, self_: Resource<JavaPlayer>) -> wasmtime::Result<()> {
        let conn_id = self.get_java_player(&self_)?.conn_id;
        require_live_unit(
            self,
            "java-player.reset-scoreboard",
            HostQuery::PlayerResetScoreboard(conn_id),
        )
    }

    fn send_resource_pack(
        &mut self,
        self_: Resource<JavaPlayer>,
        pack: JavaResourcePack,
    ) -> wasmtime::Result<()> {
        let conn_id = self.get_java_player(&self_)?.conn_id;
        let prompt = pack
            .prompt_message
            .map(|tc| self.take_text(tc).map(|t| t.to_nbt()))
            .transpose()?;
        require_live_unit(
            self,
            "java-player.send-resource-pack",
            HostQuery::PlayerSendResourcePack {
                conn_id,
                pack: Box::new(ResourcePackRequest {
                    id: u128_from_wit(pack.id),
                    url: pack.url,
                    hash: pack.hash,
                    required: pack.forced,
                    prompt,
                }),
            },
        )
    }

    fn remove_resource_pack(
        &mut self,
        self_: Resource<JavaPlayer>,
        id: Uuid,
    ) -> wasmtime::Result<()> {
        let conn_id = self.get_java_player(&self_)?.conn_id;
        require_live_unit(
            self,
            "java-player.remove-resource-pack",
            HostQuery::PlayerRemoveResourcePack {
                conn_id,
                id: u128_from_wit(id),
            },
        )
    }

    fn clear_resource_packs(&mut self, self_: Resource<JavaPlayer>) -> wasmtime::Result<()> {
        let conn_id = self.get_java_player(&self_)?.conn_id;
        require_live_unit(
            self,
            "java-player.clear-resource-packs",
            HostQuery::PlayerClearResourcePacks(conn_id),
        )
    }

    fn kick(
        &mut self,
        self_: Resource<JavaPlayer>,
        options: player::JavaKickOptions,
    ) -> wasmtime::Result<()> {
        let conn_id = self.get_java_player(&self_)?.conn_id;
        let reason = self.take_text(options.reason)?.to_nbt();
        require_live_unit(
            self,
            "java-player.kick",
            HostQuery::PlayerKick {
                conn_id,
                reason,
                log_to_console: options.log_to_console,
            },
        )
    }

    fn send_game_event(
        &mut self,
        self_: Resource<JavaPlayer>,
        event: ClientGameEvent,
        value: f32,
    ) -> wasmtime::Result<()> {
        let conn_id = self.get_java_player(&self_)?.conn_id;
        require_live_unit(
            self,
            "java-player.send-game-event",
            HostQuery::PlayerSendGameEvent {
                conn_id,
                event: client_game_event_id(event),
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
        let conn_id = self.get_java_player(&self_)?.conn_id;
        require_live_unit(
            self,
            "java-player.send-entity-status",
            HostQuery::PlayerSendEntityStatus {
                conn_id,
                entity_id,
                status: entity_status_id(status),
            },
        )
    }

    fn drop(&mut self, rep: Resource<JavaPlayer>) -> wasmtime::Result<()> {
        self.java_players.remove(rep.rep());
        Ok(())
    }
}

impl HostBedrockPlayer for PluginState {
    fn get_version(
        &mut self,
        _self_: Resource<BedrockPlayer>,
    ) -> wasmtime::Result<BedrockMinecraftVersion> {
        Err(unsupported("bedrock-player.get-version"))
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

    fn set_status_flag(
        &mut self,
        _self_: Resource<BedrockPlayer>,
        _flag: BedrockStatusFlag,
        _value: bool,
    ) -> wasmtime::Result<()> {
        Err(unsupported("bedrock-player.set-status-flag"))
    }

    fn send_packet(
        &mut self,
        _self_: Resource<BedrockPlayer>,
        _packet: BedrockPacket,
    ) -> wasmtime::Result<()> {
        Err(unsupported("bedrock-player.send-packet"))
    }

    fn open_form(&mut self, _self_: Resource<BedrockPlayer>, _form: Form) -> wasmtime::Result<u32> {
        Err(unsupported("bedrock-player.open-form"))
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

    fn send_resource_packs_info(
        &mut self,
        _self_: Resource<BedrockPlayer>,
        _info: BedrockResourcePacksInfo,
    ) -> wasmtime::Result<()> {
        Err(unsupported("bedrock-player.send-resource-packs-info"))
    }

    fn kick(
        &mut self,
        _self_: Resource<BedrockPlayer>,
        _options: player::BedrockKickOptions,
    ) -> wasmtime::Result<()> {
        Err(unsupported("bedrock-player.kick"))
    }

    fn drop(&mut self, _rep: Resource<BedrockPlayer>) -> wasmtime::Result<()> {
        Ok(())
    }
}

#[cfg(test)]
mod tests {
    use std::sync::{Arc, Mutex};

    use calcite_nbt::Tag;

    use super::*;
    use crate::plugin::IpcRouter;
    use crate::plugin::bindings::generated::pumpkin::plugin::{
        java_packets::CCustomPayload, world::BlockDirection,
    };
    use crate::plugin::bridge::{EntitySnapshot, HostBridge, RaycastEntityHit};
    use crate::plugin::state::{EntityHandle, ServerSnapshot};

    fn sample_entity_snapshot(entity_id: i32, entity_type: &str) -> EntitySnapshot {
        EntitySnapshot {
            entity_id,
            uuid: 99,
            entity_type: entity_type.to_owned(),
            level_index: 0,
            world_name: "minecraft:overworld".to_owned(),
            position: [1.0, 65.0, 2.0],
            velocity: [0.0, 0.0, 0.0],
            yaw: 0.0,
            pitch: 0.0,
            head_yaw: 0.0,
            eye_height: 0.25,
            width: 0.25,
            height: 0.25,
            on_ground: false,
            sneaking: false,
            sprinting: false,
            swimming: false,
            glowing: false,
            invisible: false,
            fall_flying: false,
            silent: false,
            no_gravity: false,
            invulnerable: false,
            on_fire: false,
            has_visual_fire: false,
            fire_ticks: 0,
            air: 300,
            max_air: 300,
            fall_distance: 0.0,
            portal_cooldown: 0,
            ticks_lived: 0,
            pose: 0,
            name: entity_type.to_owned(),
            custom_name: None,
            custom_name_visible: false,
            vehicle: None,
            passengers: Vec::new(),
            in_water: false,
            in_lava: false,
            is_living: false,
            is_mob: false,
            player_snapshot: None,
        }
    }

    fn sample_live_player() -> LivePlayerState {
        LivePlayerState {
            snapshot: PlayerSnapshot {
                conn_id: 7,
                uuid: 42,
                name: "Steve".to_owned(),
                op_level: 2,
                display_name: Tag::String("Steve".to_owned()),
            },
            position: (12.5, 64.0, -3.25),
            yaw: 45.0,
            pitch: -10.0,
            level_index: 0,
            world_name: "minecraft:overworld".to_owned(),
            game_mode: 0,
            locale: "en_us".to_owned(),
            ping: 24,
            ip: "127.0.0.1".to_owned(),
            tab_list_name: Some(Tag::String("[VIP] Steve".to_owned())),
            team: Some("blue".to_owned()),
            selected_slot: 3,
            health: 18.0,
            max_health: 20.0,
            food_level: 17,
            saturation: 4.0,
            exhaustion: 0.5,
            absorption: 2.0,
            freeze_ticks: 15,
            exp_level: 10,
            exp_progress: 0.5,
            exp_points: 12,
            invulnerable: false,
            flying: false,
            allow_flying: true,
            creative: false,
            allow_modify_world: true,
            fly_speed: 0.05,
            walk_speed: 0.1,
            brand: "vanilla".to_owned(),
            view_distance: 10,
            chat_mode: 0,
            chat_colors: true,
            skin_parts: 0x7f,
            main_hand: 1,
            text_filtering: false,
            server_listing: true,
            entity_id: 7,
            camera_entity_id: 7,
            head_yaw: 45.0,
            eye_height: 1.62,
            width: 0.6,
            height: 1.8,
            sneaking: false,
            sprinting: false,
            swimming: false,
            invisible: false,
            on_ground: true,
            sleeping: false,
            port: 25565,
            last_death: None,
            respawn_full: None,
            exp_to_level: 100,
        }
    }

    #[test]
    fn live_player_and_java_player_queries_route_through_bridge() {
        let log_queries: Arc<Mutex<Vec<String>>> = Arc::new(Mutex::new(Vec::new()));
        let recorded = Arc::clone(&log_queries);
        let bridge = HostBridge::from_fn(move |query| {
            let mut log = recorded.lock().expect("lock recorded queries");
            match query {
                HostQuery::PlayerGetState(7) => {
                    HostReply::PlayerState(Some(Box::new(sample_live_player())))
                }
                HostQuery::PlayerGetPermissionOverride { conn_id: 7, node } => {
                    log.push(format!("perm_get:{node}"));
                    HostReply::OptBool((node == "custom.fly").then_some(true))
                }
                HostQuery::PlayerSetGameMode { conn_id: 7, mode } => {
                    log.push(format!("gamemode:{mode}"));
                    HostReply::Bool(true)
                }
                HostQuery::PlayerTeleport {
                    conn_id: 7,
                    level,
                    pos,
                    yaw,
                    pitch,
                } => {
                    log.push(format!("tp:{level}:{pos:?}:{yaw:?}:{pitch:?}"));
                    HostReply::Unit
                }
                HostQuery::PlayerModifyExp { conn_id: 7, op } => {
                    log.push(format!("exp:{op:?}"));
                    HostReply::Unit
                }
                HostQuery::PlayerKick {
                    conn_id: 7,
                    log_to_console,
                    ..
                } => {
                    log.push(format!("kick:{log_to_console}"));
                    HostReply::Unit
                }
                _ => HostReply::Unavailable,
            }
        });

        let mut state = PluginState::new(
            "player_test".to_owned(),
            None,
            ServerSnapshot::default(),
            false,
            IpcRouter::default(),
            Some(bridge),
        )
        .expect("create PluginState");

        let player_res = state.push_player(sample_live_player().snapshot);
        assert_eq!(
            HostPlayer::get_name(&mut state, Resource::new_borrow(player_res.rep())).expect("name"),
            "Steve"
        );
        assert_eq!(
            HostPlayer::get_position(&mut state, Resource::new_borrow(player_res.rep()))
                .expect("pos"),
            (12.5, 64.0, -3.25)
        );
        assert_eq!(
            HostPlayer::get_team(&mut state, Resource::new_borrow(player_res.rep())).expect("team"),
            Some("blue".to_owned())
        );
        assert!(
            HostPlayer::has_permission(
                &mut state,
                Resource::new_borrow(player_res.rep()),
                "custom.fly".to_owned(),
            )
            .expect("has permission")
        );
        assert!(
            HostPlayer::set_gamemode(
                &mut state,
                Resource::new_borrow(player_res.rep()),
                GameMode::Creative,
            )
            .expect("set gamemode")
        );
        HostPlayer::add_experience_levels(&mut state, Resource::new_borrow(player_res.rep()), 3)
            .expect("add exp levels");

        let tab_name =
            HostPlayer::get_tab_list_name(&mut state, Resource::new_borrow(player_res.rep()))
                .expect("tab list name")
                .expect("has custom tab list name");
        let _ = state.take_text(tab_name).expect("take tab text");

        let world = HostPlayer::get_world(&mut state, Resource::new_borrow(player_res.rep()))
            .expect("get world");
        HostPlayer::teleport(
            &mut state,
            Resource::new_borrow(player_res.rep()),
            (100.0, 70.0, -50.0),
            Some(180.0),
            Some(0.0),
            world,
        )
        .expect("teleport");

        let java_player = HostPlayer::as_java(&mut state, Resource::new_borrow(player_res.rep()))
            .expect("as java")
            .expect("java handle");
        assert_eq!(
            HostJavaPlayer::get_brand(&mut state, Resource::new_borrow(java_player.rep()))
                .expect("brand"),
            "vanilla"
        );
        let settings =
            HostJavaPlayer::get_settings(&mut state, Resource::new_borrow(java_player.rep()))
                .expect("settings");
        assert_eq!(settings.view_distance, 10);
        assert_eq!(settings.main_hand, Hand::Right);
        assert_eq!(settings.chat_mode, ChatMode::Enabled);

        let reason = state.push_text(PluginText::plain("Bye".to_owned()));
        HostJavaPlayer::kick(
            &mut state,
            Resource::new_borrow(java_player.rep()),
            player::JavaKickOptions {
                reason,
                log_to_console: true,
                teardown_policy: player::SocketTeardownPolicy::Graceful,
            },
        )
        .expect("kick");

        HostJavaPlayer::drop(&mut state, java_player).expect("drop java");
        HostPlayer::drop(&mut state, player_res).expect("drop player");

        let log = log_queries.lock().expect("lock recorded");
        assert!(log.iter().any(|entry| entry == "gamemode:1"));
        assert!(log.iter().any(|entry| entry == "kick:true"));
        assert!(log.iter().any(|entry| entry.starts_with("tp:0:")));
    }

    #[test]
    fn phase_4_3_player_and_java_player_routes_work() {
        let log_queries: Arc<Mutex<Vec<String>>> = Arc::new(Mutex::new(Vec::new()));
        let recorded = Arc::clone(&log_queries);
        let bridge = HostBridge::from_fn(move |query| {
            let mut log = recorded.lock().expect("lock recorded queries");
            match query {
                HostQuery::PlayerSetCamera { conn_id: 7, target } => {
                    log.push(format!("cam:{target:?}"));
                    HostReply::Unit
                }
                HostQuery::PlayerSetCameraEntityId {
                    conn_id: 7,
                    entity_id,
                } => {
                    log.push(format!("cam_id:{entity_id}"));
                    HostReply::Unit
                }
                HostQuery::PlayerOpenBook { conn_id: 7, hand } => {
                    log.push(format!("book:{hand}"));
                    HostReply::Unit
                }
                HostQuery::PlayerOpenSignEditor {
                    conn_id: 7,
                    pos,
                    is_front_text,
                } => {
                    log.push(format!("sign:{pos:?}:{is_front_text}"));
                    HostReply::Unit
                }
                HostQuery::PlayerSetMovementLocked { conn_id: 7, locked } => {
                    log.push(format!("lock:{locked}"));
                    HostReply::Unit
                }
                HostQuery::PlayerIsMovementLocked(7) => HostReply::Bool(true),
                HostQuery::PlayerTransfer {
                    conn_id: 7,
                    host,
                    port,
                } => {
                    log.push(format!("transfer:{host}:{port}"));
                    HostReply::Unit
                }
                HostQuery::PlayerStartCooldown {
                    conn_id: 7,
                    group,
                    ticks,
                } => {
                    log.push(format!("cd_start:{group}:{ticks}"));
                    HostReply::Unit
                }
                HostQuery::PlayerGetCooldown { conn_id: 7, group } => {
                    log.push(format!("cd_get:{group}"));
                    HostReply::F32(0.5)
                }
                HostQuery::PlayerSetItemCooldown {
                    conn_id: 7,
                    item_id,
                    ticks,
                } => {
                    log.push(format!("item_cd_set:{item_id}:{ticks}"));
                    HostReply::Unit
                }
                HostQuery::PlayerGetItemCooldown {
                    conn_id: 7,
                    item_id,
                } => {
                    log.push(format!("item_cd_get:{item_id}"));
                    HostReply::OptI32(Some(12))
                }
                HostQuery::PlayerGetSkin(7) => {
                    HostReply::Skin(Some(("skin_val".to_owned(), Some("skin_sig".to_owned()))))
                }
                HostQuery::PlayerSetSkin {
                    conn_id: 7,
                    value,
                    signature,
                } => {
                    log.push(format!("skin_set:{value}:{signature:?}"));
                    HostReply::Unit
                }
                HostQuery::PlayerSetSkinParts { conn_id: 7, parts } => {
                    log.push(format!("skin_parts:{parts:#04x}"));
                    HostReply::Unit
                }
                HostQuery::EntityRaycastBlock {
                    target: EntityTarget::Player(7),
                    max_distance,
                    include_fluids,
                } => {
                    log.push(format!("ray_block:{max_distance}:{include_fluids}"));
                    HostReply::RaycastBlock(Some(RaycastBlockHit {
                        pos: [1, 64, 2],
                        face: 1,
                        hit_pos: [1.5, 65.0, 2.5],
                    }))
                }
                HostQuery::EntityRaycastEntity {
                    target: EntityTarget::Player(7),
                    max_distance,
                } => {
                    log.push(format!("ray_ent:{max_distance}"));
                    HostReply::RaycastEntities(vec![RaycastEntityHit {
                        entity: sample_entity_snapshot(100, "minecraft:pig"),
                        hit_pos: [2.0, 64.5, 3.0],
                        distance: 4.0,
                    }])
                }
                HostQuery::PlayerLaunchProjectile {
                    conn_id: 7,
                    entity_type,
                } => {
                    log.push(format!("launch:{entity_type}"));
                    HostReply::Entity(Some(Box::new(sample_entity_snapshot(99, &entity_type))))
                }
                HostQuery::PlayerGetServerAddress(7) => {
                    HostReply::String("play.example.com:25565".to_owned())
                }
                HostQuery::PlayerSendRawPacket { conn_id: 7, bytes } => {
                    let mut reader = calcite_protocol::Reader::new(&bytes);
                    let id = reader.varint().expect("packet ID");
                    match super::super::java_packets::clientbound::decode(id, reader.rest()) {
                        JavaPacket::CCustomPayload(payload) => {
                            log.push(format!(
                                "payload:{}:{}",
                                payload.channel,
                                payload.data.len()
                            ));
                        }
                        JavaPacket::CKeepAlive(_) => log.push("raw:keep-alive".to_owned()),
                        JavaPacket::CRemoveEntities(_) => {
                            log.push("raw:remove-entities".to_owned())
                        }
                        other => panic!("unexpected packet: {other:?}"),
                    }
                    HostReply::Unit
                }
                HostQuery::PlayerSendCustomPayload {
                    conn_id: 7,
                    channel,
                    data,
                } => {
                    log.push(format!("payload:{channel}:{}", data.len()));
                    HostReply::Unit
                }
                _ => HostReply::Unavailable,
            }
        });

        let mut state = PluginState::new(
            "player_4_3_test".to_owned(),
            None,
            ServerSnapshot::default(),
            false,
            IpcRouter::default(),
            Some(bridge),
        )
        .expect("create PluginState");

        let player_res = state.push_player(sample_live_player().snapshot);
        let cam_ent = state.push_entity(EntityHandle::World {
            level_index: 0,
            entity_id: 55,
            uuid: 77,
            entity_type: "minecraft:armor_stand".to_owned(),
            is_living: false,
            is_mob: false,
        });
        HostPlayer::set_camera(
            &mut state,
            Resource::new_borrow(player_res.rep()),
            Some(cam_ent),
        )
        .expect("set camera");
        HostPlayer::set_camera_entity_id(&mut state, Resource::new_borrow(player_res.rep()), 56)
            .expect("set camera entity id");
        HostPlayer::reset_camera(&mut state, Resource::new_borrow(player_res.rep()))
            .expect("reset camera");

        HostPlayer::open_book(
            &mut state,
            Resource::new_borrow(player_res.rep()),
            Hand::Right,
        )
        .expect("open book");
        HostPlayer::open_sign_editor(
            &mut state,
            Resource::new_borrow(player_res.rep()),
            BlockPos { x: 4, y: 64, z: -2 },
            true,
        )
        .expect("open sign editor");

        HostPlayer::set_movement_locked(&mut state, Resource::new_borrow(player_res.rep()), true)
            .expect("set movement locked");
        assert!(
            HostPlayer::is_movement_locked(&mut state, Resource::new_borrow(player_res.rep()))
                .expect("is movement locked")
        );
        HostPlayer::transfer(
            &mut state,
            Resource::new_borrow(player_res.rep()),
            "lobby.example.com".to_owned(),
            25565,
        )
        .expect("transfer");

        HostPlayer::start_cooldown(
            &mut state,
            Resource::new_borrow(player_res.rep()),
            "ender_pearl".to_owned(),
            40,
        )
        .expect("start cooldown");
        let cooldown = HostPlayer::get_cooldown(
            &mut state,
            Resource::new_borrow(player_res.rep()),
            "ender_pearl".to_owned(),
        )
        .expect("get cooldown");
        assert!((cooldown - 0.5).abs() < f32::EPSILON);
        assert!(
            HostPlayer::is_on_cooldown(
                &mut state,
                Resource::new_borrow(player_res.rep()),
                "ender_pearl".to_owned(),
            )
            .expect("is on cooldown")
        );

        HostPlayer::set_item_cooldown(
            &mut state,
            Resource::new_borrow(player_res.rep()),
            "minecraft:wind_charge".to_owned(),
            12,
        )
        .expect("set item cooldown");
        assert_eq!(
            HostPlayer::get_item_cooldown(
                &mut state,
                Resource::new_borrow(player_res.rep()),
                "minecraft:wind_charge".to_owned(),
            )
            .expect("get item cooldown"),
            Some(12)
        );
        assert!(
            HostPlayer::has_item_cooldown(
                &mut state,
                Resource::new_borrow(player_res.rep()),
                "minecraft:wind_charge".to_owned(),
            )
            .expect("has item cooldown")
        );

        let skin = HostPlayer::get_skin(&mut state, Resource::new_borrow(player_res.rep()))
            .expect("get skin")
            .expect("some skin");
        assert_eq!(skin.value, "skin_val");
        assert_eq!(skin.signature.as_deref(), Some("skin_sig"));
        HostPlayer::set_skin(&mut state, Resource::new_borrow(player_res.rep()), skin)
            .expect("set skin");

        let parts = SkinParts::CAPE | SkinParts::HAT;
        assert_eq!(skin_parts_to_u8(parts), 0x41);
        assert_eq!(skin_parts_from_u8(0x41), parts);
        HostPlayer::set_skin_parts(&mut state, Resource::new_borrow(player_res.rep()), parts)
            .expect("set skin parts");

        let block_hit = HostPlayer::ray_trace_block(
            &mut state,
            Resource::new_borrow(player_res.rep()),
            5.0,
            true,
        )
        .expect("ray trace block")
        .expect("block hit");
        assert_eq!(block_hit.pos.x, 1);
        assert_eq!(block_hit.face, BlockDirection::Up);
        assert_eq!(
            HostPlayer::get_target_block(&mut state, Resource::new_borrow(player_res.rep()), 5)
                .expect("get target block"),
            Some((1.0, 64.0, 2.0))
        );
        let exact_hit = HostPlayer::get_target_block_exact(
            &mut state,
            Resource::new_borrow(player_res.rep()),
            5.0,
            false,
        )
        .expect("get target block exact")
        .expect("exact hit");
        assert_eq!(exact_hit.hit_pos, (1.5, 65.0, 2.5));

        let ent_hit =
            HostPlayer::ray_trace_entity(&mut state, Resource::new_borrow(player_res.rep()), 8.0)
                .expect("ray trace entity")
                .expect("entity hit");
        assert!((ent_hit.distance - 4.0).abs() < f64::EPSILON);
        assert!(state.entities.remove(ent_hit.entity.rep()).is_some());
        let target_ent =
            HostPlayer::get_target_entity(&mut state, Resource::new_borrow(player_res.rep()), 8.0)
                .expect("get target entity")
                .expect("target entity");
        assert!(state.entities.remove(target_ent.rep()).is_some());

        let proj = HostPlayer::launch_projectile(
            &mut state,
            Resource::new_borrow(player_res.rep()),
            ProjectileType::WindCharge,
        )
        .expect("launch projectile")
        .expect("projectile entity");
        let proj_handle = state
            .entities
            .remove(proj.rep())
            .expect("projectile handle stored");
        assert_eq!(proj_handle.entity_type(), "minecraft:wind_charge");

        let java_player = HostPlayer::as_java(&mut state, Resource::new_borrow(player_res.rep()))
            .expect("as java")
            .expect("java handle");
        assert_eq!(
            HostJavaPlayer::get_server_address(&mut state, Resource::new_borrow(java_player.rep()))
                .expect("server address"),
            "play.example.com:25565"
        );
        HostJavaPlayer::send_packet(
            &mut state,
            Resource::new_borrow(java_player.rep()),
            JavaPacket::CCustomPayload(CCustomPayload {
                channel: "demo:chan".to_owned(),
                data: vec![1, 2, 3],
            }),
        )
        .expect("send custom payload packet");
        for packet in [
            JavaPacket::CKeepAlive(crate::plugin::bindings::generated::pumpkin::plugin::java_packets::CKeepAlive { keep_alive_id: 42 }),
            JavaPacket::CRemoveEntities(crate::plugin::bindings::generated::pumpkin::plugin::java_packets::CRemoveEntities { entity_ids: vec![7, 12] }),
        ] {
            HostJavaPlayer::send_packet(&mut state, Resource::new_borrow(java_player.rep()), packet)
                .expect("send Play packet");
        }
        assert!(
            HostJavaPlayer::send_packet(
                &mut state,
                Resource::new_borrow(java_player.rep()),
                JavaPacket::ConfigCFinishConfig,
            )
            .is_err()
        );
        assert!(
            HostJavaPlayer::send_packet(
                &mut state,
                Resource::new_borrow(java_player.rep()),
                JavaPacket::Unknown,
            )
            .is_err()
        );

        HostJavaPlayer::drop(&mut state, java_player).expect("drop java");
        HostPlayer::drop(&mut state, player_res).expect("drop player");

        let log = log_queries.lock().expect("lock recorded");
        assert!(
            log.iter()
                .any(|e| e == "cam:Some(Entity { level_index: 0, entity_id: 55 })")
        );
        assert!(log.iter().any(|e| e == "cam:None"));
        assert!(log.iter().any(|e| e == "cam_id:56"));
        assert!(log.iter().any(|e| e == "book:0"));
        assert!(log.iter().any(|e| e == "sign:[4, 64, -2]:true"));
        assert!(log.iter().any(|e| e == "lock:true"));
        assert!(log.iter().any(|e| e == "transfer:lobby.example.com:25565"));
        assert!(log.iter().any(|e| e == "cd_start:ender_pearl:40"));
        assert!(
            log.iter()
                .any(|e| e == "item_cd_set:minecraft:wind_charge:12")
        );
        assert!(log.iter().any(|e| e == "skin_parts:0x41"));
        assert!(log.iter().any(|e| e == "launch:minecraft:wind_charge"));
        assert!(log.iter().any(|e| e == "payload:demo:chan:3"));
        assert!(log.iter().any(|e| e == "raw:keep-alive"));
        assert!(log.iter().any(|e| e == "raw:remove-entities"));
    }

    #[test]
    fn statistics_and_delete_message_route_through_bridge() {
        let log_queries: Arc<Mutex<Vec<String>>> = Arc::new(Mutex::new(Vec::new()));
        let recorded = Arc::clone(&log_queries);
        let bridge = HostBridge::from_fn(move |query| {
            let mut log = recorded.lock().expect("lock recorded queries");
            match query {
                HostQuery::PlayerGetState(7) => {
                    HostReply::PlayerState(Some(Box::new(sample_live_player())))
                }
                HostQuery::PlayerGetStatistic {
                    conn_id: 7,
                    category,
                    stat_id,
                } => {
                    log.push(format!("stat_get:{category}:{stat_id}"));
                    HostReply::I32(42)
                }
                HostQuery::PlayerSetStatistic {
                    conn_id: 7,
                    category,
                    stat_id,
                    value,
                } => {
                    log.push(format!("stat_set:{category}:{stat_id}:{value}"));
                    HostReply::Unit
                }
                HostQuery::PlayerGetCustomStatistic {
                    conn_id: 7,
                    stat_id,
                } => {
                    log.push(format!("custom_get:{stat_id}"));
                    HostReply::I32(9)
                }
                HostQuery::PlayerSetCustomStatistic {
                    conn_id: 7,
                    stat_id,
                    value,
                } => {
                    log.push(format!("custom_set:{stat_id}:{value}"));
                    HostReply::Unit
                }
                HostQuery::PlayerSendStats(7) => {
                    log.push("send_stats".to_owned());
                    HostReply::Unit
                }
                HostQuery::PlayerDeleteMessage {
                    conn_id: 7,
                    signature,
                    signature_id,
                } => {
                    log.push(format!(
                        "delete:{}:{}",
                        signature.map_or(0, |sig| sig.len()),
                        signature_id.unwrap_or_default()
                    ));
                    HostReply::Unit
                }
                _ => HostReply::Unavailable,
            }
        });

        let mut state = PluginState::new(
            "player_test".to_owned(),
            None,
            ServerSnapshot::default(),
            false,
            IpcRouter::default(),
            Some(bridge),
        )
        .expect("create PluginState");
        let player_res = state.push_player(sample_live_player().snapshot);

        assert_eq!(
            HostPlayer::get_statistic(
                &mut state,
                Resource::new_borrow(player_res.rep()),
                StatisticCategory::Mined,
                12,
            )
            .expect("get statistic"),
            42
        );
        HostPlayer::set_statistic(
            &mut state,
            Resource::new_borrow(player_res.rep()),
            StatisticCategory::Crafted,
            5,
            77,
        )
        .expect("set statistic");
        HostPlayer::increment_statistic(
            &mut state,
            Resource::new_borrow(player_res.rep()),
            StatisticCategory::Used,
            3,
            4,
        )
        .expect("increment statistic");
        assert_eq!(
            HostPlayer::get_custom_statistic(
                &mut state,
                Resource::new_borrow(player_res.rep()),
                CustomStatistic::Jump,
            )
            .expect("get custom statistic"),
            9
        );
        HostPlayer::set_custom_statistic(
            &mut state,
            Resource::new_borrow(player_res.rep()),
            CustomStatistic::MobKills,
            11,
        )
        .expect("set custom statistic");
        HostPlayer::increment_custom_statistic(
            &mut state,
            Resource::new_borrow(player_res.rep()),
            CustomStatistic::Deaths,
            2,
        )
        .expect("increment custom statistic");
        HostPlayer::send_stats(&mut state, Resource::new_borrow(player_res.rep()))
            .expect("send stats");
        HostPlayer::delete_message_by_id(&mut state, Resource::new_borrow(player_res.rep()), 9)
            .expect("delete by id");
        HostPlayer::delete_message_by_signature(
            &mut state,
            Resource::new_borrow(player_res.rep()),
            vec![0u8; 256],
        )
        .expect("delete by signature");
        assert!(
            HostPlayer::delete_message_by_signature(
                &mut state,
                Resource::new_borrow(player_res.rep()),
                vec![0u8; 12],
            )
            .is_err()
        );
        HostPlayer::drop(&mut state, player_res).expect("drop player");

        let log = log_queries.lock().expect("lock recorded");
        assert!(log.iter().any(|e| e == "stat_get:0:12"));
        assert!(log.iter().any(|e| e == "stat_set:1:5:77"));
        assert!(log.iter().any(|e| e == "stat_get:2:3"));
        assert!(log.iter().any(|e| e == "stat_set:2:3:46"));
        assert!(log.iter().any(|e| e == "custom_get:23"));
        assert!(log.iter().any(|e| e == "custom_set:33:11"));
        assert!(log.iter().any(|e| e == "custom_get:32"));
        assert!(log.iter().any(|e| e == "custom_set:32:11"));
        assert!(log.iter().any(|e| e == "send_stats"));
        assert!(log.iter().any(|e| e == "delete:0:9"));
        assert!(log.iter().any(|e| e == "delete:256:0"));
    }
}
