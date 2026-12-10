use std::sync::atomic::{AtomicU64, Ordering};

use wasmtime::component::{HasSelf, Linker, Resource};

use crate::plugin::bindings::generated::pumpkin::plugin::boss_bar::{
    self, BossBar, BossBarColor, BossBarDivision, BossBarMetadata, Host, HostBossBar,
};
use crate::plugin::bindings::generated::pumpkin::plugin::player::Player;
use crate::plugin::bindings::generated::pumpkin::plugin::text::TextComponent;
use crate::plugin::bridge::{BossBarSnapshot, HostQuery, HostReply};
use crate::plugin::host_server::{require_live_unit, unexpected_reply};
use crate::plugin::host_text::PluginText;
use crate::plugin::state::PluginState;

const PLUGIN_BOSS_BAR_PREFIX: u128 = 0x504c_4742_4152_0000 << 64;
static NEXT_BOSS_BAR_ID: AtomicU64 = AtomicU64::new(1);

pub(crate) fn register_boss_bar(linker: &mut Linker<PluginState>) -> wasmtime::Result<()> {
    boss_bar::add_to_linker::<_, HasSelf<_>>(linker, |state| state)
}

fn next_boss_bar_uuid() -> u128 {
    PLUGIN_BOSS_BAR_PREFIX | u128::from(NEXT_BOSS_BAR_ID.fetch_add(1, Ordering::Relaxed))
}

fn color_id(color: BossBarColor) -> i32 {
    match color {
        BossBarColor::Pink => 0,
        BossBarColor::Blue => 1,
        BossBarColor::Red => 2,
        BossBarColor::Green => 3,
        BossBarColor::Yellow => 4,
        BossBarColor::Purple => 5,
        BossBarColor::White => 6,
    }
}

fn color_from_id(id: i32) -> BossBarColor {
    match id {
        0 => BossBarColor::Pink,
        1 => BossBarColor::Blue,
        2 => BossBarColor::Red,
        3 => BossBarColor::Green,
        4 => BossBarColor::Yellow,
        5 => BossBarColor::Purple,
        _ => BossBarColor::White,
    }
}

fn division_id(division: BossBarDivision) -> i32 {
    match division {
        BossBarDivision::NoDivision => 0,
        BossBarDivision::Notches6 => 1,
        BossBarDivision::Notches10 => 2,
        BossBarDivision::Notches12 => 3,
        BossBarDivision::Notches20 => 4,
    }
}

fn division_from_id(id: i32) -> BossBarDivision {
    match id {
        1 => BossBarDivision::Notches6,
        2 => BossBarDivision::Notches10,
        3 => BossBarDivision::Notches12,
        4 => BossBarDivision::Notches20,
        _ => BossBarDivision::NoDivision,
    }
}

impl PluginState {
    fn require_boss_bar_snapshot(
        &self,
        method: &str,
        bar: &Resource<BossBar>,
    ) -> wasmtime::Result<BossBarSnapshot> {
        let id = self.get_boss_bar_id(bar)?;
        match self.require_live(method, HostQuery::BossBarGet(id))? {
            HostReply::BossBar(Some(snapshot)) => Ok(*snapshot),
            HostReply::BossBar(None) => {
                Err(wasmtime::format_err!("boss bar no longer exists for {method}"))
            }
            other => Err(unexpected_reply(method, other)),
        }
    }
}

impl Host for PluginState {}

impl HostBossBar for PluginState {
    fn new(
        &mut self,
        title: Resource<TextComponent>,
        color: BossBarColor,
        division: BossBarDivision,
    ) -> wasmtime::Result<Resource<BossBar>> {
        let title = self.take_text(title)?.to_nbt();
        let id = next_boss_bar_uuid();
        require_live_unit(
            self,
            "boss-bar.new",
            HostQuery::BossBarCreate {
                id,
                title,
                color: color_id(color),
                division: division_id(division),
            },
        )?;
        Ok(self.push_boss_bar(id))
    }

    fn get_title(&mut self, self_: Resource<BossBar>) -> wasmtime::Result<Resource<TextComponent>> {
        let snapshot = self.require_boss_bar_snapshot("boss-bar.get-title", &self_)?;
        Ok(self.push_text(PluginText::from_nbt_tag(snapshot.title)))
    }

    fn set_title(
        &mut self,
        self_: Resource<BossBar>,
        title: Resource<TextComponent>,
    ) -> wasmtime::Result<()> {
        let id = self.get_boss_bar_id(&self_)?;
        let title = self.take_text(title)?.to_nbt();
        require_live_unit(
            self,
            "boss-bar.set-title",
            HostQuery::BossBarSetTitle { id, title },
        )
    }

    fn get_health(&mut self, self_: Resource<BossBar>) -> wasmtime::Result<f32> {
        Ok(self
            .require_boss_bar_snapshot("boss-bar.get-health", &self_)?
            .health)
    }

    fn set_health(&mut self, self_: Resource<BossBar>, health: f32) -> wasmtime::Result<()> {
        if !health.is_finite() {
            return Err(wasmtime::format_err!("invalid boss bar health {health}"));
        }
        let id = self.get_boss_bar_id(&self_)?;
        require_live_unit(
            self,
            "boss-bar.set-health",
            HostQuery::BossBarSetHealth {
                id,
                health: health.clamp(0.0, 1.0),
            },
        )
    }

    fn get_color(&mut self, self_: Resource<BossBar>) -> wasmtime::Result<BossBarColor> {
        Ok(color_from_id(
            self.require_boss_bar_snapshot("boss-bar.get-color", &self_)?
                .color,
        ))
    }

    fn set_color(&mut self, self_: Resource<BossBar>, color: BossBarColor) -> wasmtime::Result<()> {
        let id = self.get_boss_bar_id(&self_)?;
        require_live_unit(
            self,
            "boss-bar.set-color",
            HostQuery::BossBarSetColor {
                id,
                color: color_id(color),
            },
        )
    }

    fn get_division(&mut self, self_: Resource<BossBar>) -> wasmtime::Result<BossBarDivision> {
        Ok(division_from_id(
            self.require_boss_bar_snapshot("boss-bar.get-division", &self_)?
                .division,
        ))
    }

    fn set_division(
        &mut self,
        self_: Resource<BossBar>,
        division: BossBarDivision,
    ) -> wasmtime::Result<()> {
        let id = self.get_boss_bar_id(&self_)?;
        require_live_unit(
            self,
            "boss-bar.set-division",
            HostQuery::BossBarSetDivision {
                id,
                division: division_id(division),
            },
        )
    }

    fn get_metadata(&mut self, self_: Resource<BossBar>) -> wasmtime::Result<BossBarMetadata> {
        let snap = self.require_boss_bar_snapshot("boss-bar.get-metadata", &self_)?;
        Ok(BossBarMetadata {
            darken_sky: snap.darken_sky,
            dragon_bar: snap.dragon_bar,
            create_fog: snap.create_fog,
        })
    }

    fn set_metadata(
        &mut self,
        self_: Resource<BossBar>,
        metadata: BossBarMetadata,
    ) -> wasmtime::Result<()> {
        let id = self.get_boss_bar_id(&self_)?;
        require_live_unit(
            self,
            "boss-bar.set-metadata",
            HostQuery::BossBarSetMetadata {
                id,
                darken_sky: metadata.darken_sky,
                dragon_bar: metadata.dragon_bar,
                create_fog: metadata.create_fog,
            },
        )
    }

    fn add_player(
        &mut self,
        self_: Resource<BossBar>,
        player: Resource<Player>,
    ) -> wasmtime::Result<()> {
        let player = self.take_player(player)?;
        let id = self.get_boss_bar_id(&self_)?;
        require_live_unit(
            self,
            "boss-bar.add-player",
            HostQuery::BossBarAddPlayer {
                id,
                conn_id: player.conn_id,
            },
        )
    }

    fn remove_player(
        &mut self,
        self_: Resource<BossBar>,
        player: Resource<Player>,
    ) -> wasmtime::Result<()> {
        let player = self.take_player(player)?;
        let id = self.get_boss_bar_id(&self_)?;
        require_live_unit(
            self,
            "boss-bar.remove-player",
            HostQuery::BossBarRemovePlayer {
                id,
                conn_id: player.conn_id,
            },
        )
    }

    fn get_players(&mut self, self_: Resource<BossBar>) -> wasmtime::Result<Vec<Resource<Player>>> {
        let id = self.get_boss_bar_id(&self_)?;
        match self.require_live("boss-bar.get-players", HostQuery::BossBarGetPlayers(id))? {
            HostReply::Players(players) => Ok(players
                .into_iter()
                .map(|snap| Resource::new_own(self.players.insert(snap)))
                .collect()),
            other => Err(unexpected_reply("boss-bar.get-players", other)),
        }
    }

    fn remove_all(&mut self, self_: Resource<BossBar>) -> wasmtime::Result<()> {
        let id = self.get_boss_bar_id(&self_)?;
        require_live_unit(self, "boss-bar.remove-all", HostQuery::BossBarRemoveAll(id))
    }

    fn drop(&mut self, rep: Resource<BossBar>) -> wasmtime::Result<()> {
        self.boss_bars.remove(rep.rep());
        Ok(())
    }
}
