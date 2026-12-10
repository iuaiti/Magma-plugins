use wasmtime::component::{HasSelf, Linker, Resource};

use crate::plugin::bindings::generated::pumpkin::plugin::common::NamedColor;
use crate::plugin::bindings::generated::pumpkin::plugin::scoreboard::{
    self, BedrockDisplaySlot, BedrockScoreboard, BedrockSortOrder, CollisionRule, DisplaySlot,
    Host, HostBedrockScoreboard, HostScoreboard, NametagVisibility, NumberFormat, RenderType,
    Scoreboard, TeamSettings,
};
use crate::plugin::bindings::generated::pumpkin::plugin::text::TextComponent;
use crate::plugin::bridge::{
    HostQuery, HostReply, ScoreboardNumberFormatWire, ScoreboardTeamSettingsWire,
};
use crate::plugin::host_server::{require_live_unit, unexpected_reply, unsupported};
use crate::plugin::host_text::PluginText;
use crate::plugin::state::PluginState;

pub(crate) fn register_scoreboard(linker: &mut Linker<PluginState>) -> wasmtime::Result<()> {
    scoreboard::add_to_linker::<_, HasSelf<_>>(linker, |state| state)
}

fn display_slot_index(slot: DisplaySlot) -> usize {
    match slot {
        DisplaySlot::PlayerList => 0,
        DisplaySlot::Sidebar => 1,
        DisplaySlot::BelowName => 2,
        DisplaySlot::SidebarTeamBlack => 3,
        DisplaySlot::SidebarTeamDarkBlue => 4,
        DisplaySlot::SidebarTeamDarkGreen => 5,
        DisplaySlot::SidebarTeamDarkAqua => 6,
        DisplaySlot::SidebarTeamDarkRed => 7,
        DisplaySlot::SidebarTeamDarkPurple => 8,
        DisplaySlot::SidebarTeamGold => 9,
        DisplaySlot::SidebarTeamGray => 10,
        DisplaySlot::SidebarTeamDarkGray => 11,
        DisplaySlot::SidebarTeamBlue => 12,
        DisplaySlot::SidebarTeamGreen => 13,
        DisplaySlot::SidebarTeamAqua => 14,
        DisplaySlot::SidebarTeamRed => 15,
        DisplaySlot::SidebarTeamLightPurple => 16,
        DisplaySlot::SidebarTeamYellow => 17,
        DisplaySlot::SidebarTeamWhite => 18,
    }
}

fn render_type_id(render_type: RenderType) -> i32 {
    match render_type {
        RenderType::Integer => 0,
        RenderType::Hearts => 1,
    }
}

fn nametag_visibility_id(visibility: NametagVisibility) -> i32 {
    match visibility {
        NametagVisibility::Always => 0,
        NametagVisibility::Never => 1,
        NametagVisibility::HideForOtherTeams => 2,
        NametagVisibility::HideForOwnTeam => 3,
    }
}

fn nametag_visibility_from_id(id: i32) -> NametagVisibility {
    match id {
        1 => NametagVisibility::Never,
        2 => NametagVisibility::HideForOtherTeams,
        3 => NametagVisibility::HideForOwnTeam,
        _ => NametagVisibility::Always,
    }
}

fn collision_rule_id(rule: CollisionRule) -> i32 {
    match rule {
        CollisionRule::Always => 0,
        CollisionRule::Never => 1,
        CollisionRule::PushOtherTeams => 2,
        CollisionRule::PushOwnTeam => 3,
    }
}

fn collision_rule_from_id(id: i32) -> CollisionRule {
    match id {
        1 => CollisionRule::Never,
        2 => CollisionRule::PushOtherTeams,
        3 => CollisionRule::PushOwnTeam,
        _ => CollisionRule::Always,
    }
}

pub(crate) fn named_color_id(color: NamedColor) -> i32 {
    match color {
        NamedColor::Black => 0,
        NamedColor::DarkBlue => 1,
        NamedColor::DarkGreen => 2,
        NamedColor::DarkAqua => 3,
        NamedColor::DarkRed => 4,
        NamedColor::DarkPurple => 5,
        NamedColor::Gold => 6,
        NamedColor::Gray => 7,
        NamedColor::DarkGray => 8,
        NamedColor::Blue => 9,
        NamedColor::Green => 10,
        NamedColor::Aqua => 11,
        NamedColor::Red => 12,
        NamedColor::LightPurple => 13,
        NamedColor::Yellow => 14,
        NamedColor::White => 15,
    }
}

pub(crate) fn named_color_from_id(id: i32) -> NamedColor {
    match id {
        0 => NamedColor::Black,
        1 => NamedColor::DarkBlue,
        2 => NamedColor::DarkGreen,
        3 => NamedColor::DarkAqua,
        4 => NamedColor::DarkRed,
        5 => NamedColor::DarkPurple,
        6 => NamedColor::Gold,
        7 => NamedColor::Gray,
        8 => NamedColor::DarkGray,
        9 => NamedColor::Blue,
        10 => NamedColor::Green,
        11 => NamedColor::Aqua,
        12 => NamedColor::Red,
        13 => NamedColor::LightPurple,
        14 => NamedColor::Yellow,
        _ => NamedColor::White,
    }
}

fn convert_number_format(
    state: &mut PluginState,
    format: Option<NumberFormat>,
) -> wasmtime::Result<Option<ScoreboardNumberFormatWire>> {
    match format {
        None => Ok(None),
        Some(NumberFormat::Blank) => Ok(Some(ScoreboardNumberFormatWire::Blank)),
        Some(NumberFormat::Fixed(text)) => {
            let tag = state.take_text(text)?.to_nbt();
            Ok(Some(ScoreboardNumberFormatWire::Fixed(tag)))
        }
    }
}

fn convert_team_settings(
    state: &mut PluginState,
    settings: TeamSettings,
) -> wasmtime::Result<ScoreboardTeamSettingsWire> {
    let display_name = state.take_text(settings.display_name)?.to_nbt();
    let prefix = state.take_text(settings.prefix)?.to_nbt();
    let suffix = state.take_text(settings.suffix)?.to_nbt();
    Ok(ScoreboardTeamSettingsWire {
        display_name,
        friendly_fire: settings.friendly_fire,
        see_friendly_invisibles: settings.see_friendly_invisibles,
        nametag_visibility: nametag_visibility_id(settings.nametag_visibility),
        collision_rule: collision_rule_id(settings.collision_rule),
        color: named_color_id(settings.color),
        prefix,
        suffix,
    })
}

impl Host for PluginState {}

impl HostScoreboard for PluginState {
    fn add_objective(
        &mut self,
        self_: Resource<Scoreboard>,
        name: String,
        display_name: Resource<TextComponent>,
        render_type: RenderType,
        number_format: Option<NumberFormat>,
    ) -> wasmtime::Result<()> {
        let target = self.get_scoreboard(&self_)?;
        let display_name = self.take_text(display_name)?.to_nbt();
        let number_format = convert_number_format(self, number_format)?;
        require_live_unit(
            self,
            "scoreboard.add-objective",
            HostQuery::ScoreboardAddObjective {
                target,
                name,
                display_name,
                render_type: render_type_id(render_type),
                number_format,
            },
        )
    }

    fn update_objective(
        &mut self,
        self_: Resource<Scoreboard>,
        name: String,
        display_name: Resource<TextComponent>,
        render_type: RenderType,
        number_format: Option<NumberFormat>,
    ) -> wasmtime::Result<()> {
        let target = self.get_scoreboard(&self_)?;
        let display_name = self.take_text(display_name)?.to_nbt();
        let number_format = convert_number_format(self, number_format)?;
        require_live_unit(
            self,
            "scoreboard.update-objective",
            HostQuery::ScoreboardUpdateObjective {
                target,
                name,
                display_name,
                render_type: render_type_id(render_type),
                number_format,
            },
        )
    }

    fn remove_objective(
        &mut self,
        self_: Resource<Scoreboard>,
        name: String,
    ) -> wasmtime::Result<()> {
        let target = self.get_scoreboard(&self_)?;
        require_live_unit(
            self,
            "scoreboard.remove-objective",
            HostQuery::ScoreboardRemoveObjective { target, name },
        )
    }

    fn set_display_slot(
        &mut self,
        self_: Resource<Scoreboard>,
        slot: DisplaySlot,
        objective_name: String,
    ) -> wasmtime::Result<()> {
        let target = self.get_scoreboard(&self_)?;
        require_live_unit(
            self,
            "scoreboard.set-display-slot",
            HostQuery::ScoreboardSetDisplaySlot {
                target,
                slot: display_slot_index(slot),
                objective: Some(objective_name),
            },
        )
    }

    fn clear_display_slot(
        &mut self,
        self_: Resource<Scoreboard>,
        slot: DisplaySlot,
    ) -> wasmtime::Result<()> {
        let target = self.get_scoreboard(&self_)?;
        require_live_unit(
            self,
            "scoreboard.clear-display-slot",
            HostQuery::ScoreboardSetDisplaySlot {
                target,
                slot: display_slot_index(slot),
                objective: None,
            },
        )
    }

    fn update_score(
        &mut self,
        self_: Resource<Scoreboard>,
        entity_name: String,
        objective_name: String,
        value: i32,
        number_format: Option<NumberFormat>,
    ) -> wasmtime::Result<()> {
        let target = self.get_scoreboard(&self_)?;
        let number_format = convert_number_format(self, number_format)?;
        require_live_unit(
            self,
            "scoreboard.update-score",
            HostQuery::ScoreboardUpdateScore {
                target,
                entity: entity_name,
                objective: objective_name,
                value,
                number_format,
            },
        )
    }

    fn add_score(
        &mut self,
        self_: Resource<Scoreboard>,
        entity_name: String,
        objective_name: String,
        delta: i32,
    ) -> wasmtime::Result<i32> {
        let target = self.get_scoreboard(&self_)?;
        match self.require_live(
            "scoreboard.add-score",
            HostQuery::ScoreboardAddScore {
                target,
                entity: entity_name,
                objective: objective_name,
                delta,
            },
        )? {
            HostReply::I32(value) => Ok(value),
            other => Err(unexpected_reply("scoreboard.add-score", other)),
        }
    }

    fn remove_score(
        &mut self,
        self_: Resource<Scoreboard>,
        entity_name: String,
        objective_name: String,
    ) -> wasmtime::Result<()> {
        let target = self.get_scoreboard(&self_)?;
        require_live_unit(
            self,
            "scoreboard.remove-score",
            HostQuery::ScoreboardRemoveScore {
                target,
                entity: entity_name,
                objective: objective_name,
            },
        )
    }

    fn reset_entity_scores(
        &mut self,
        self_: Resource<Scoreboard>,
        entity_name: String,
    ) -> wasmtime::Result<()> {
        let target = self.get_scoreboard(&self_)?;
        require_live_unit(
            self,
            "scoreboard.reset-entity-scores",
            HostQuery::ScoreboardResetEntityScores {
                target,
                entity: entity_name,
            },
        )
    }

    fn create_team(
        &mut self,
        self_: Resource<Scoreboard>,
        name: String,
        settings: TeamSettings,
    ) -> wasmtime::Result<()> {
        let target = self.get_scoreboard(&self_)?;
        let settings = convert_team_settings(self, settings)?;
        require_live_unit(
            self,
            "scoreboard.create-team",
            HostQuery::ScoreboardCreateTeam {
                target,
                name,
                settings: Box::new(settings),
            },
        )
    }

    fn remove_team(&mut self, self_: Resource<Scoreboard>, name: String) -> wasmtime::Result<()> {
        let target = self.get_scoreboard(&self_)?;
        require_live_unit(
            self,
            "scoreboard.remove-team",
            HostQuery::ScoreboardRemoveTeam { target, name },
        )
    }

    fn update_team(
        &mut self,
        self_: Resource<Scoreboard>,
        name: String,
        settings: TeamSettings,
    ) -> wasmtime::Result<()> {
        let target = self.get_scoreboard(&self_)?;
        let settings = convert_team_settings(self, settings)?;
        require_live_unit(
            self,
            "scoreboard.update-team",
            HostQuery::ScoreboardUpdateTeam {
                target,
                name,
                settings: Box::new(settings),
            },
        )
    }

    fn add_player_to_team(
        &mut self,
        self_: Resource<Scoreboard>,
        team_name: String,
        player_name: String,
    ) -> wasmtime::Result<()> {
        let target = self.get_scoreboard(&self_)?;
        require_live_unit(
            self,
            "scoreboard.add-player-to-team",
            HostQuery::ScoreboardAddPlayerToTeam {
                target,
                team: team_name,
                player: player_name,
            },
        )
    }

    fn remove_player_from_team(
        &mut self,
        self_: Resource<Scoreboard>,
        team_name: String,
        player_name: String,
    ) -> wasmtime::Result<()> {
        let target = self.get_scoreboard(&self_)?;
        require_live_unit(
            self,
            "scoreboard.remove-player-from-team",
            HostQuery::ScoreboardRemovePlayerFromTeam {
                target,
                team: team_name,
                player: player_name,
            },
        )
    }

    fn clear_team_players(
        &mut self,
        self_: Resource<Scoreboard>,
        team_name: String,
    ) -> wasmtime::Result<()> {
        let target = self.get_scoreboard(&self_)?;
        require_live_unit(
            self,
            "scoreboard.clear-team-players",
            HostQuery::ScoreboardClearTeamPlayers {
                target,
                team: team_name,
            },
        )
    }

    fn get_teams(&mut self, self_: Resource<Scoreboard>) -> wasmtime::Result<Vec<String>> {
        let target = self.get_scoreboard(&self_)?;
        match self.require_live(
            "scoreboard.get-teams",
            HostQuery::ScoreboardGetTeams(target),
        )? {
            HostReply::Strings(teams) => Ok(teams),
            other => Err(unexpected_reply("scoreboard.get-teams", other)),
        }
    }

    fn get_team(
        &mut self,
        self_: Resource<Scoreboard>,
        name: String,
    ) -> wasmtime::Result<Option<TeamSettings>> {
        let target = self.get_scoreboard(&self_)?;
        match self.require_live(
            "scoreboard.get-team",
            HostQuery::ScoreboardGetTeam { target, name },
        )? {
            HostReply::TeamSettings(None) => Ok(None),
            HostReply::TeamSettings(Some(wire)) => Ok(Some(TeamSettings {
                display_name: self.push_text(PluginText::from_nbt_tag(wire.display_name)),
                friendly_fire: wire.friendly_fire,
                see_friendly_invisibles: wire.see_friendly_invisibles,
                nametag_visibility: nametag_visibility_from_id(wire.nametag_visibility),
                collision_rule: collision_rule_from_id(wire.collision_rule),
                color: named_color_from_id(wire.color),
                prefix: self.push_text(PluginText::from_nbt_tag(wire.prefix)),
                suffix: self.push_text(PluginText::from_nbt_tag(wire.suffix)),
            })),
            other => Err(unexpected_reply("scoreboard.get-team", other)),
        }
    }

    fn get_team_players(
        &mut self,
        self_: Resource<Scoreboard>,
        team_name: String,
    ) -> wasmtime::Result<Vec<String>> {
        let target = self.get_scoreboard(&self_)?;
        match self.require_live(
            "scoreboard.get-team-players",
            HostQuery::ScoreboardGetTeamPlayers {
                target,
                team: team_name,
            },
        )? {
            HostReply::Strings(players) => Ok(players),
            other => Err(unexpected_reply("scoreboard.get-team-players", other)),
        }
    }

    fn get_player_team(
        &mut self,
        self_: Resource<Scoreboard>,
        player_name: String,
    ) -> wasmtime::Result<Option<String>> {
        let target = self.get_scoreboard(&self_)?;
        match self.require_live(
            "scoreboard.get-player-team",
            HostQuery::ScoreboardGetPlayerTeam {
                target,
                player: player_name,
            },
        )? {
            HostReply::OptString(team) => Ok(team),
            other => Err(unexpected_reply("scoreboard.get-player-team", other)),
        }
    }

    fn drop(&mut self, rep: Resource<Scoreboard>) -> wasmtime::Result<()> {
        self.scoreboards.remove(rep.rep());
        Ok(())
    }
}

impl HostBedrockScoreboard for PluginState {
    fn add_objective(
        &mut self,
        _self_: Resource<BedrockScoreboard>,
        _name: String,
        _display_name: String,
        _sort_order: BedrockSortOrder,
    ) -> wasmtime::Result<()> {
        Err(unsupported("bedrock-scoreboard.add-objective"))
    }

    fn update_objective(
        &mut self,
        _self_: Resource<BedrockScoreboard>,
        _name: String,
        _display_name: String,
        _sort_order: BedrockSortOrder,
    ) -> wasmtime::Result<()> {
        Err(unsupported("bedrock-scoreboard.update-objective"))
    }

    fn remove_objective(
        &mut self,
        _self_: Resource<BedrockScoreboard>,
        _name: String,
    ) -> wasmtime::Result<()> {
        Err(unsupported("bedrock-scoreboard.remove-objective"))
    }

    fn set_display_slot(
        &mut self,
        _self_: Resource<BedrockScoreboard>,
        _slot: BedrockDisplaySlot,
        _objective_name: String,
    ) -> wasmtime::Result<()> {
        Err(unsupported("bedrock-scoreboard.set-display-slot"))
    }

    fn clear_display_slot(
        &mut self,
        _self_: Resource<BedrockScoreboard>,
        _slot: BedrockDisplaySlot,
    ) -> wasmtime::Result<()> {
        Err(unsupported("bedrock-scoreboard.clear-display-slot"))
    }

    fn update_score(
        &mut self,
        _self_: Resource<BedrockScoreboard>,
        _entity_name: String,
        _objective_name: String,
        _value: i32,
    ) -> wasmtime::Result<()> {
        Err(unsupported("bedrock-scoreboard.update-score"))
    }

    fn add_score(
        &mut self,
        _self_: Resource<BedrockScoreboard>,
        _entity_name: String,
        _objective_name: String,
        _delta: i32,
    ) -> wasmtime::Result<i32> {
        Err(unsupported("bedrock-scoreboard.add-score"))
    }

    fn remove_score(
        &mut self,
        _self_: Resource<BedrockScoreboard>,
        _entity_name: String,
        _objective_name: String,
    ) -> wasmtime::Result<()> {
        Err(unsupported("bedrock-scoreboard.remove-score"))
    }

    fn reset_entity_scores(
        &mut self,
        _self_: Resource<BedrockScoreboard>,
        _entity_name: String,
    ) -> wasmtime::Result<()> {
        Err(unsupported("bedrock-scoreboard.reset-entity-scores"))
    }

    fn drop(&mut self, rep: Resource<BedrockScoreboard>) -> wasmtime::Result<()> {
        self.remove_bedrock_scoreboard(rep);
        Ok(())
    }
}
