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
    AbilitiesUpdate, ExpOp, HostQuery, HostReply, LivePlayerState, TitleKind,
};
use crate::plugin::host_server::{
    ban_ip_by_options, ban_player_by_options, drain_server_links, eval_permission,
    game_mode_from_u8, game_mode_to_u8, permission_level_from_u8, permission_level_to_u8,
    require_live_unit, unexpected_reply, unsupported, wit_from_u128,
};
use crate::plugin::host_text::PluginText;
use crate::plugin::state::{HostAction, PlayerSnapshot, PluginState, WorldHandle};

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

fn skin_parts_from_u8(bits: u8) -> SkinParts {
    let mut parts = SkinParts::empty();
    for (mask, flag) in [
        (0x01, SkinParts::CAPE),
        (0x02, SkinParts::JACKET),
        (0x04, SkinParts::LEFT_SLEEVE),
        (0x08, SkinParts::RIGHT_SLEEVE),
        (0x10, SkinParts::LEFT_PANTS_LEG),
        (0x20, SkinParts::RIGHT_PANTS_LEG),
        (0x40, SkinParts::HAT),
    ] {
        if bits & mask != 0 {
            parts |= flag;
        }
    }
    parts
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
    fn as_entity(&mut self, _self_: Resource<Player>) -> wasmtime::Result<Resource<Entity>> {
        Err(unsupported("player.as-entity"))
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
        _self_: Resource<Player>,
        _signature: Vec<u8>,
    ) -> wasmtime::Result<()> {
        Err(unsupported("player.delete-message-by-signature"))
    }

    fn delete_message_by_id(
        &mut self,
        _self_: Resource<Player>,
        _signature_id: i32,
    ) -> wasmtime::Result<()> {
        Err(unsupported("player.delete-message-by-id"))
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

    fn set_tab_list_order(
        &mut self,
        _self_: Resource<Player>,
        _order: i32,
    ) -> wasmtime::Result<()> {
        Err(unsupported("player.set-tab-list-order"))
    }

    fn set_tab_list_latency(
        &mut self,
        _self_: Resource<Player>,
        _latency: i32,
    ) -> wasmtime::Result<()> {
        Err(unsupported("player.set-tab-list-latency"))
    }

    fn set_tab_list_listed(
        &mut self,
        _self_: Resource<Player>,
        _listed: bool,
    ) -> wasmtime::Result<()> {
        Err(unsupported("player.set-tab-list-listed"))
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
        _self_: Resource<Player>,
        _entity: Option<Resource<Entity>>,
    ) -> wasmtime::Result<()> {
        Err(unsupported("player.set-camera"))
    }

    fn set_camera_entity_id(
        &mut self,
        _self_: Resource<Player>,
        _entity_id: u32,
    ) -> wasmtime::Result<()> {
        Err(unsupported("player.set-camera-entity-id"))
    }

    fn get_camera_entity_id(&mut self, _self_: Resource<Player>) -> wasmtime::Result<u32> {
        Err(unsupported("player.get-camera-entity-id"))
    }

    fn reset_camera(&mut self, _self_: Resource<Player>) -> wasmtime::Result<()> {
        Err(unsupported("player.reset-camera"))
    }

    fn play_sound(
        &mut self,
        _self_: Resource<Player>,
        _sound: Sound,
        _category: SoundCategory,
        _volume: f32,
        _pitch: f32,
    ) -> wasmtime::Result<()> {
        Err(unsupported("player.play-sound"))
    }

    fn play_sound_at(
        &mut self,
        _self_: Resource<Player>,
        _pos: (f64, f64, f64),
        _sound: Sound,
        _category: SoundCategory,
        _volume: f32,
        _pitch: f32,
    ) -> wasmtime::Result<()> {
        Err(unsupported("player.play-sound-at"))
    }

    fn stop_sound(
        &mut self,
        _self_: Resource<Player>,
        _sound: Option<Sound>,
        _category: Option<SoundCategory>,
    ) -> wasmtime::Result<()> {
        Err(unsupported("player.stop-sound"))
    }

    fn play_custom_sound(
        &mut self,
        _self_: Resource<Player>,
        _sound_name: String,
        _category: SoundCategory,
        _volume: f32,
        _pitch: f32,
    ) -> wasmtime::Result<()> {
        Err(unsupported("player.play-custom-sound"))
    }

    fn play_custom_sound_at(
        &mut self,
        _self_: Resource<Player>,
        _pos: (f64, f64, f64),
        _sound_name: String,
        _category: SoundCategory,
        _volume: f32,
        _pitch: f32,
    ) -> wasmtime::Result<()> {
        Err(unsupported("player.play-custom-sound-at"))
    }

    fn stop_custom_sound(
        &mut self,
        _self_: Resource<Player>,
        _sound_name: Option<String>,
        _category: Option<SoundCategory>,
    ) -> wasmtime::Result<()> {
        Err(unsupported("player.stop-custom-sound"))
    }

    fn spawn_particles(
        &mut self,
        _self_: Resource<Player>,
        _particle: Particle,
        _pos: (f64, f64, f64),
        _count: u32,
        _offset: (f64, f64, f64),
        _max_speed: f32,
    ) -> wasmtime::Result<()> {
        Err(unsupported("player.spawn-particles"))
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

    fn open_book(&mut self, _self_: Resource<Player>, _hand: Hand) -> wasmtime::Result<()> {
        Err(unsupported("player.open-book"))
    }

    fn open_sign_editor(
        &mut self,
        _self_: Resource<Player>,
        _pos: BlockPos,
        _is_front_text: bool,
    ) -> wasmtime::Result<()> {
        Err(unsupported("player.open-sign-editor"))
    }

    fn set_velocity(
        &mut self,
        _self_: Resource<Player>,
        _velocity: (f64, f64, f64),
    ) -> wasmtime::Result<()> {
        Err(unsupported("player.set-velocity"))
    }

    fn apply_knockback(
        &mut self,
        _self_: Resource<Player>,
        _strength: f64,
        _x: f64,
        _z: f64,
    ) -> wasmtime::Result<()> {
        Err(unsupported("player.apply-knockback"))
    }

    fn set_movement_locked(
        &mut self,
        _self_: Resource<Player>,
        _locked: bool,
    ) -> wasmtime::Result<()> {
        Err(unsupported("player.set-movement-locked"))
    }

    fn is_movement_locked(&mut self, _self_: Resource<Player>) -> wasmtime::Result<bool> {
        Err(unsupported("player.is-movement-locked"))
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
        _self_: Resource<Player>,
        links: Vec<ServerLink>,
    ) -> wasmtime::Result<()> {
        drain_server_links(self, links);
        Err(unsupported("player.set-server-links"))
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

    fn respawn(&mut self, _self_: Resource<Player>) -> wasmtime::Result<()> {
        Err(unsupported("player.respawn"))
    }

    fn open_gui(
        &mut self,
        _self_: Resource<Player>,
        _gui_ref: Resource<Gui>,
    ) -> wasmtime::Result<()> {
        Err(unsupported("player.open-gui"))
    }

    fn ban(&mut self, self_: Resource<Player>, options: BanPlayerOptions) -> wasmtime::Result<()> {
        self.player_ban_action(self_, options)
    }

    fn ban_ip(&mut self, self_: Resource<Player>, options: BanIpOptions) -> wasmtime::Result<()> {
        self.player_ban_ip_action(self_, options)
    }

    fn transfer(
        &mut self,
        _self_: Resource<Player>,
        _host: String,
        _port: u16,
    ) -> wasmtime::Result<()> {
        Err(unsupported("player.transfer"))
    }

    fn add_effect(
        &mut self,
        _self_: Resource<Player>,
        _effect: StatusEffectInstance,
    ) -> wasmtime::Result<()> {
        Err(unsupported("player.add-effect"))
    }

    fn remove_effect(
        &mut self,
        _self_: Resource<Player>,
        _effect: StatusEffectType,
    ) -> wasmtime::Result<()> {
        Err(unsupported("player.remove-effect"))
    }

    fn clear_effects(&mut self, _self_: Resource<Player>) -> wasmtime::Result<()> {
        Err(unsupported("player.clear-effects"))
    }

    fn has_effect(
        &mut self,
        _self_: Resource<Player>,
        _effect: StatusEffectType,
    ) -> wasmtime::Result<bool> {
        Err(unsupported("player.has-effect"))
    }

    fn get_effect(
        &mut self,
        _self_: Resource<Player>,
        _effect: StatusEffectType,
    ) -> wasmtime::Result<Option<StatusEffectInstance>> {
        Err(unsupported("player.get-effect"))
    }

    fn get_active_effects(
        &mut self,
        _self_: Resource<Player>,
    ) -> wasmtime::Result<Vec<StatusEffectInstance>> {
        Err(unsupported("player.get-active-effects"))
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
        _self_: Resource<Player>,
        _category: StatisticCategory,
        _stat_id: i32,
    ) -> wasmtime::Result<i32> {
        Err(unsupported("player.get-statistic"))
    }

    fn set_statistic(
        &mut self,
        _self_: Resource<Player>,
        _category: StatisticCategory,
        _stat_id: i32,
        _value: i32,
    ) -> wasmtime::Result<()> {
        Err(unsupported("player.set-statistic"))
    }

    fn increment_statistic(
        &mut self,
        _self_: Resource<Player>,
        _category: StatisticCategory,
        _stat_id: i32,
        _amount: i32,
    ) -> wasmtime::Result<()> {
        Err(unsupported("player.increment-statistic"))
    }

    fn get_custom_statistic(
        &mut self,
        _self_: Resource<Player>,
        _stat: CustomStatistic,
    ) -> wasmtime::Result<i32> {
        Err(unsupported("player.get-custom-statistic"))
    }

    fn set_custom_statistic(
        &mut self,
        _self_: Resource<Player>,
        _stat: CustomStatistic,
        _value: i32,
    ) -> wasmtime::Result<()> {
        Err(unsupported("player.set-custom-statistic"))
    }

    fn increment_custom_statistic(
        &mut self,
        _self_: Resource<Player>,
        _stat: CustomStatistic,
        _amount: i32,
    ) -> wasmtime::Result<()> {
        Err(unsupported("player.increment-custom-statistic"))
    }

    fn send_stats(&mut self, _self_: Resource<Player>) -> wasmtime::Result<()> {
        Err(unsupported("player.send-stats"))
    }

    fn get_team(&mut self, self_: Resource<Player>) -> wasmtime::Result<Option<String>> {
        Ok(self.require_player_state("player.get-team", &self_)?.team)
    }

    fn start_cooldown(
        &mut self,
        _self_: Resource<Player>,
        _group: String,
        _duration_ticks: i32,
    ) -> wasmtime::Result<()> {
        Err(unsupported("player.start-cooldown"))
    }

    fn get_cooldown(&mut self, _self_: Resource<Player>, _group: String) -> wasmtime::Result<f32> {
        Err(unsupported("player.get-cooldown"))
    }

    fn is_on_cooldown(
        &mut self,
        _self_: Resource<Player>,
        _group: String,
    ) -> wasmtime::Result<bool> {
        Err(unsupported("player.is-on-cooldown"))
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
        _self_: Resource<Player>,
    ) -> wasmtime::Result<Resource<PlayerInventory>> {
        Err(unsupported("player.get-inventory"))
    }

    fn get_ender_chest(
        &mut self,
        _self_: Resource<Player>,
    ) -> wasmtime::Result<Resource<Inventory>> {
        Err(unsupported("player.get-ender-chest"))
    }

    fn get_selected_slot(&mut self, self_: Resource<Player>) -> wasmtime::Result<u8> {
        Ok(self
            .require_player_state("player.get-selected-slot", &self_)?
            .selected_slot)
    }

    fn get_item_in_hand(
        &mut self,
        _self_: Resource<Player>,
        _hand: Hand,
    ) -> wasmtime::Result<Option<Resource<ItemStack>>> {
        Err(unsupported("player.get-item-in-hand"))
    }

    fn get_inventory_item(
        &mut self,
        _self_: Resource<Player>,
        _slot: u8,
    ) -> wasmtime::Result<Option<Resource<ItemStack>>> {
        Err(unsupported("player.get-inventory-item"))
    }

    fn set_item_in_hand(
        &mut self,
        _self_: Resource<Player>,
        _hand: Hand,
        _stack: Option<Resource<ItemStack>>,
    ) -> wasmtime::Result<()> {
        Err(unsupported("player.set-item-in-hand"))
    }

    fn set_inventory_item(
        &mut self,
        _self_: Resource<Player>,
        _slot: u8,
        _stack: Option<Resource<ItemStack>>,
    ) -> wasmtime::Result<()> {
        Err(unsupported("player.set-inventory-item"))
    }

    fn get_ender_chest_item(
        &mut self,
        _self_: Resource<Player>,
        _slot: u8,
    ) -> wasmtime::Result<Option<Resource<ItemStack>>> {
        Err(unsupported("player.get-ender-chest-item"))
    }

    fn set_ender_chest_item(
        &mut self,
        _self_: Resource<Player>,
        _slot: u8,
        _stack: Option<Resource<ItemStack>>,
    ) -> wasmtime::Result<()> {
        Err(unsupported("player.set-ender-chest-item"))
    }

    fn clear_ender_chest(&mut self, _self_: Resource<Player>) -> wasmtime::Result<()> {
        Err(unsupported("player.clear-ender-chest"))
    }

    fn open_ender_chest(&mut self, _self_: Resource<Player>) -> wasmtime::Result<()> {
        Err(unsupported("player.open-ender-chest"))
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

    fn get_skin(&mut self, _self_: Resource<Player>) -> wasmtime::Result<Option<PlayerSkin>> {
        Err(unsupported("player.get-skin"))
    }

    fn set_skin(&mut self, _self_: Resource<Player>, _skin: PlayerSkin) -> wasmtime::Result<()> {
        Err(unsupported("player.set-skin"))
    }

    fn get_skin_parts(&mut self, self_: Resource<Player>) -> wasmtime::Result<SkinParts> {
        let bits = self
            .require_player_state("player.get-skin-parts", &self_)?
            .skin_parts;
        Ok(skin_parts_from_u8(bits))
    }

    fn set_skin_parts(
        &mut self,
        _self_: Resource<Player>,
        _parts: SkinParts,
    ) -> wasmtime::Result<()> {
        Err(unsupported("player.set-skin-parts"))
    }

    fn set_player_time(
        &mut self,
        _self_: Resource<Player>,
        _time: u64,
        _relative: bool,
    ) -> wasmtime::Result<()> {
        Err(unsupported("player.set-player-time"))
    }

    fn reset_player_time(&mut self, _self_: Resource<Player>) -> wasmtime::Result<()> {
        Err(unsupported("player.reset-player-time"))
    }

    fn get_player_time(&mut self, _self_: Resource<Player>) -> wasmtime::Result<Option<u64>> {
        Err(unsupported("player.get-player-time"))
    }

    fn is_player_time_relative(&mut self, _self_: Resource<Player>) -> wasmtime::Result<bool> {
        Err(unsupported("player.is-player-time-relative"))
    }

    fn set_player_weather(
        &mut self,
        _self_: Resource<Player>,
        _weather: PlayerWeather,
    ) -> wasmtime::Result<()> {
        Err(unsupported("player.set-player-weather"))
    }

    fn reset_player_weather(&mut self, _self_: Resource<Player>) -> wasmtime::Result<()> {
        Err(unsupported("player.reset-player-weather"))
    }

    fn get_player_weather(
        &mut self,
        _self_: Resource<Player>,
    ) -> wasmtime::Result<Option<PlayerWeather>> {
        Err(unsupported("player.get-player-weather"))
    }

    fn set_compass_target(
        &mut self,
        _self_: Resource<Player>,
        _pos: (f64, f64, f64),
    ) -> wasmtime::Result<()> {
        Err(unsupported("player.set-compass-target"))
    }

    fn get_compass_target(
        &mut self,
        _self_: Resource<Player>,
    ) -> wasmtime::Result<(f64, f64, f64)> {
        Err(unsupported("player.get-compass-target"))
    }

    fn set_respawn_location(
        &mut self,
        _self_: Resource<Player>,
        _pos: (f64, f64, f64),
    ) -> wasmtime::Result<()> {
        Err(unsupported("player.set-respawn-location"))
    }

    fn get_respawn_location(
        &mut self,
        _self_: Resource<Player>,
    ) -> wasmtime::Result<Option<(f64, f64, f64)>> {
        Err(unsupported("player.get-respawn-location"))
    }

    fn hide_player(
        &mut self,
        _self_: Resource<Player>,
        other: Resource<Player>,
    ) -> wasmtime::Result<()> {
        self.players.remove(other.rep());
        Err(unsupported("player.hide-player"))
    }

    fn show_player(
        &mut self,
        _self_: Resource<Player>,
        other: Resource<Player>,
    ) -> wasmtime::Result<()> {
        self.players.remove(other.rep());
        Err(unsupported("player.show-player"))
    }

    fn can_see(
        &mut self,
        _self_: Resource<Player>,
        other: Resource<Player>,
    ) -> wasmtime::Result<bool> {
        self.players.remove(other.rep());
        Err(unsupported("player.can-see"))
    }

    fn can_see_player(
        &mut self,
        _self_: Resource<Player>,
        other: Resource<Player>,
    ) -> wasmtime::Result<bool> {
        self.players.remove(other.rep());
        Err(unsupported("player.can-see-player"))
    }

    fn set_tab_list_ping(
        &mut self,
        _self_: Resource<Player>,
        _latency_ms: i32,
    ) -> wasmtime::Result<()> {
        Err(unsupported("player.set-tab-list-ping"))
    }

    fn set_item_cooldown(
        &mut self,
        _self_: Resource<Player>,
        _item_id: String,
        _ticks: i32,
    ) -> wasmtime::Result<()> {
        Err(unsupported("player.set-item-cooldown"))
    }

    fn get_item_cooldown(
        &mut self,
        _self_: Resource<Player>,
        _item_id: String,
    ) -> wasmtime::Result<Option<i32>> {
        Err(unsupported("player.get-item-cooldown"))
    }

    fn has_item_cooldown(
        &mut self,
        _self_: Resource<Player>,
        _item_id: String,
    ) -> wasmtime::Result<bool> {
        Err(unsupported("player.has-item-cooldown"))
    }

    fn ray_trace_block(
        &mut self,
        _self_: Resource<Player>,
        _max_distance: f64,
        _include_fluids: bool,
    ) -> wasmtime::Result<Option<RayTraceBlockResult>> {
        Err(unsupported("player.ray-trace-block"))
    }

    fn ray_trace_entity(
        &mut self,
        _self_: Resource<Player>,
        _max_distance: f64,
    ) -> wasmtime::Result<Option<RayTraceEntityResult>> {
        Err(unsupported("player.ray-trace-entity"))
    }

    fn get_target_entity(
        &mut self,
        _self_: Resource<Player>,
        _max_distance: f64,
    ) -> wasmtime::Result<Option<Resource<Entity>>> {
        Err(unsupported("player.get-target-entity"))
    }

    fn get_target_block(
        &mut self,
        _self_: Resource<Player>,
        _max_distance: u32,
    ) -> wasmtime::Result<Option<(f64, f64, f64)>> {
        Err(unsupported("player.get-target-block"))
    }

    fn get_target_block_exact(
        &mut self,
        _self_: Resource<Player>,
        _max_distance: f64,
        _include_fluids: bool,
    ) -> wasmtime::Result<Option<RayTraceBlockResult>> {
        Err(unsupported("player.get-target-block-exact"))
    }

    fn launch_projectile(
        &mut self,
        _self_: Resource<Player>,
        _type_: ProjectileType,
    ) -> wasmtime::Result<Option<Resource<Entity>>> {
        Err(unsupported("player.launch-projectile"))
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

    fn get_server_address(&mut self, _self_: Resource<JavaPlayer>) -> wasmtime::Result<String> {
        Err(unsupported("java-player.get-server-address"))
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
        _self_: Resource<JavaPlayer>,
        _packet: JavaPacket,
    ) -> wasmtime::Result<()> {
        Err(unsupported("java-player.send-packet"))
    }

    fn send_custom_payload(
        &mut self,
        _self_: Resource<JavaPlayer>,
        _channel: String,
        _data: Vec<u8>,
    ) -> wasmtime::Result<()> {
        Err(unsupported("java-player.send-custom-payload"))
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
        _self_: Resource<JavaPlayer>,
    ) -> wasmtime::Result<Resource<Scoreboard>> {
        Err(unsupported("java-player.get-scoreboard"))
    }

    fn reset_scoreboard(&mut self, _self_: Resource<JavaPlayer>) -> wasmtime::Result<()> {
        Err(unsupported("java-player.reset-scoreboard"))
    }

    fn send_resource_pack(
        &mut self,
        _self_: Resource<JavaPlayer>,
        pack: JavaResourcePack,
    ) -> wasmtime::Result<()> {
        if let Some(prompt) = pack.prompt_message {
            let _ = self.take_text(prompt);
        }
        Err(unsupported("java-player.send-resource-pack"))
    }

    fn remove_resource_pack(
        &mut self,
        _self_: Resource<JavaPlayer>,
        _id: Uuid,
    ) -> wasmtime::Result<()> {
        Err(unsupported("java-player.remove-resource-pack"))
    }

    fn clear_resource_packs(&mut self, _self_: Resource<JavaPlayer>) -> wasmtime::Result<()> {
        Err(unsupported("java-player.clear-resource-packs"))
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
        _self_: Resource<JavaPlayer>,
        _event: ClientGameEvent,
        _value: f32,
    ) -> wasmtime::Result<()> {
        Err(unsupported("java-player.send-game-event"))
    }

    fn send_entity_status(
        &mut self,
        _self_: Resource<JavaPlayer>,
        _entity_id: i32,
        _status: EntityStatus,
    ) -> wasmtime::Result<()> {
        Err(unsupported("java-player.send-entity-status"))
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
    use crate::plugin::bridge::HostBridge;
    use crate::plugin::state::ServerSnapshot;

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
}
