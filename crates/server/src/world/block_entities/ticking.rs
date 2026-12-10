use std::sync::Arc;

use calcite_data::BlockState;

use super::level::{block_pos, state_name};
use super::{Pos, type_name};
use crate::log;
use crate::world::{Level, World};
use crate::world::interaction::{self, is_true, within_border};
use crate::world::containers::ShulkerPush;
use crate::world::pistons::PistonStep;

const HAS_RECORD: &str = "has_record";
const PLAYLIST_MODE: &str = "playlist_mode";
const POTENT_SULFUR_STATE: &str = "potent_sulfur_state";
const DRY: &str = "dry";
const CREAKING_HEART_STATE: &str = "creaking_heart_state";
const UPROOTED: &str = "uprooted";

#[derive(Clone, Copy)]
pub struct PlayerSpot {
    pub uuid: u128,
    pub position: [f64; 3],
    pub alive: bool,
}

#[derive(Clone, Default)]
pub struct BlockEntityRules {
    pub spawner_blocks_work: bool,
    pub players: Vec<PlayerSpot>,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Ticker {
    MovingPiston,
    Hopper,
    ShulkerBox,
    Beacon,
    Crafter,
    Furnace,
    Brewing,
    Jukebox,
    JukeboxPlaylist,
    Campfire,
    Gateway,
    Vibrations,
    Catalyst,
    Sign,
    DaylightDetector,
    PotentSulfur,
    Spawner,
    Conduit,
    CreakingHeart,
    Vault,
    TrialSpawner,
    Beehive,
    Bell,
}

fn ticker(kind: u16, state: BlockState) -> Option<Ticker> {
    match type_name(kind) {
        "minecraft:jukebox" if is_true(state, HAS_RECORD) => Some(Ticker::Jukebox),
        "minecraft:jukebox" if is_true(state, PLAYLIST_MODE) => Some(Ticker::JukeboxPlaylist),
        "minecraft:piston" => Some(Ticker::MovingPiston),
        "minecraft:hopper" => Some(Ticker::Hopper),
        "minecraft:shulker_box" => Some(Ticker::ShulkerBox),
        "minecraft:furnace" | "minecraft:blast_furnace" | "minecraft:smoker" => Some(Ticker::Furnace),
        "minecraft:brewing_stand" => Some(Ticker::Brewing),
        "minecraft:beacon" => Some(Ticker::Beacon),
        "minecraft:crafter" => Some(Ticker::Crafter),
        "minecraft:campfire" => Some(Ticker::Campfire),
        "minecraft:end_gateway" => Some(Ticker::Gateway),
        "minecraft:sculk_sensor" | "minecraft:calibrated_sculk_sensor" | "minecraft:sculk_shrieker" => Some(Ticker::Vibrations),
        "minecraft:sculk_catalyst" => Some(Ticker::Catalyst),
        "minecraft:sign" | "minecraft:hanging_sign" => Some(Ticker::Sign),
        "minecraft:daylight_detector" => Some(Ticker::DaylightDetector),
        "minecraft:mob_spawner" => Some(Ticker::Spawner),
        "minecraft:conduit" => Some(Ticker::Conduit),
        "minecraft:vault" => Some(Ticker::Vault),
        "minecraft:trial_spawner" => Some(Ticker::TrialSpawner),
        "minecraft:beehive" => Some(Ticker::Beehive),
        "minecraft:bell" => Some(Ticker::Bell),
        "minecraft:creaking_heart" if interaction::value(state, CREAKING_HEART_STATE) != Some(UPROOTED) => Some(Ticker::CreakingHeart),
        "minecraft:potent_sulfur" if interaction::value(state, POTENT_SULFUR_STATE) != Some(DRY) => Some(Ticker::PotentSulfur),
        _ => None,
    }
}

struct Bound {
    pos: Pos,
    ticker: Option<Ticker>,
    kind: u16,
    warned: bool,
    cooking_hint: Option<Arc<str>>,
}

#[derive(Default)]
struct Pass {
    list: Vec<u64>,
    next: usize,
    kept: Vec<u64>,
}

#[derive(Default)]
pub struct Tickers {
    bound: Vec<Option<Bound>>,
    free: Vec<u64>,
    list: Vec<u64>,
    pending: Vec<u64>,
    at: crate::world::pos_hash::PosMap<Pos, u64>,
    ticking: bool,
    pass: Option<Pass>,
}

pub enum BlockEntityStep {
    Piston(PistonStep),
    Shulker(ShulkerPush),
    Hive(super::hive_ticking::HiveRelease),
    CreakingHeart(Pos),
    Spawner(Pos),
    TrialSpawner(Pos),
    Conduit(crate::world::conduit::ConduitPulse),
    Settle,
}

impl Tickers {
    pub(in crate::world) fn update(&mut self, pos: Pos, kind: u16, state: BlockState) {
        let Some(ticker) = ticker(kind, state) else {
            self.remove(pos);
            return;
        };
        if let Some(&id) = self.at.get(&pos)
            && let Some(bound) = self.bound_mut(id)
        {
            bound.ticker = Some(ticker);
            bound.kind = kind;
            bound.cooking_hint = None;
            return;
        }
        let id = self.free.pop().unwrap_or_else(|| {
            self.bound.push(None);
            self.bound.len() as u64 - 1
        });
        self.bound[id as usize] = Some(Bound { pos, ticker: Some(ticker), kind, warned: false, cooking_hint: None });
        self.at.insert(pos, id);
        if self.ticking { self.pending.push(id) } else { self.list.push(id) }
    }

    pub(in crate::world) fn cooking_hint(&self, id: u64) -> Option<Arc<str>> {
        self.bound(id).and_then(|bound| bound.cooking_hint.clone())
    }

    pub(in crate::world) fn set_cooking_hint(&mut self, id: u64, hint: Option<Arc<str>>) {
        if let Some(bound) = self.bound_mut(id) {
            bound.cooking_hint = hint;
        }
    }

    pub(in crate::world) fn positions_of(&self, ticker: Ticker) -> Vec<Pos> {
        let passing = self.pass.iter().flat_map(|pass| &pass.list);
        self.list.iter().chain(&self.pending).chain(passing).filter_map(|&id| self.bound(id)).filter(|bound| bound.ticker == Some(ticker)).map(|bound| bound.pos).collect()
    }

    fn start_pass(&mut self) -> Pass {
        self.ticking = true;
        let pending = std::mem::take(&mut self.pending);
        self.list.extend(pending);
        let list = std::mem::take(&mut self.list);
        Pass { kept: Vec::with_capacity(list.len()), list, next: 0 }
    }

    pub(in crate::world) fn remove(&mut self, pos: Pos) {
        if let Some(id) = self.at.remove(&pos)
            && let Some(bound) = self.bound_mut(id)
        {
            bound.ticker = None;
        }
    }

    fn bound(&self, id: u64) -> Option<&Bound> {
        self.bound.get(id as usize)?.as_ref()
    }

    fn bound_mut(&mut self, id: u64) -> Option<&mut Bound> {
        self.bound.get_mut(id as usize)?.as_mut()
    }

    fn release(&mut self, id: u64) {
        if let Some(slot) = self.bound.get_mut(id as usize) && slot.take().is_some() {
            self.free.push(id);
        }
    }
}

impl World {
    pub fn tick_block_entities(&mut self, level: usize, runs: bool, entities_loaded: &crate::world::pos_hash::PosSet<(i32, i32)>) -> Option<BlockEntityStep> {
        self.levels[level].tick_block_entities(runs, |level, chunk| level.chunk_map.is_ticking(chunk) && entities_loaded.contains(&chunk))
    }
}

impl Level {
    fn tick_block_entities(&mut self, runs: bool, can_tick: impl Fn(&Level, (i32, i32)) -> bool) -> Option<BlockEntityStep> {
        let mut pass = self.tickers.pass.take().unwrap_or_else(|| self.tickers.start_pass());
        let mut last_chunk = None;
        loop {
            if runs && (self.has_reaching_effects() || self.has_touched_loose_items()) {
                self.tickers.pass = Some(pass);
                return Some(BlockEntityStep::Settle);
            }
            let Some(&id) = pass.list.get(pass.next) else {
                break;
            };
            pass.next += 1;
            let Some((pos, ticker, kind)) = self.tickers.bound(id).and_then(|bound| Some((bound.pos, bound.ticker?, bound.kind)))
            else {
                self.tickers.release(id);
                continue;
            };
            pass.kept.push(id);
            let chunk = (pos[0] >> 4, pos[2] >> 4);
            let ticking = match last_chunk {
                Some((cached, ticking)) if cached == chunk => ticking,
                _ => {
                    let ticking = runs && can_tick(self, chunk);
                    last_chunk = Some((chunk, ticking));
                    ticking
                }
            };
            if ticking && within_border(&self.border, pos)
                && let Some(step) = self.tick_bound(id, pos, ticker, kind)
            {
                self.tickers.pass = Some(pass);
                return Some(step);
            }
        }
        self.tickers.list = pass.kept;
        self.tickers.ticking = false;
        None
    }

    fn tick_bound(&mut self, id: u64, pos: Pos, ticker: Ticker, kind: u16) -> Option<BlockEntityStep> {
        let state = self.block(pos);
        if state.block_entity_type() != Some(kind) {
            if let Some(bound) = self.tickers.bound_mut(id)
                && !bound.warned
            {
                bound.warned = true;
                log::warn(&format!(
                    "Block entity {} @ {} state {} invalid for ticking:",
                    type_name(kind),
                    block_pos(pos),
                    state_name(state)
                ));
            }
            return None;
        }
        if let Some(bound) = self.tickers.bound_mut(id) {
            bound.warned = false;
        }
        match ticker {
            Ticker::MovingPiston => return self.tick_moving_piston(pos).map(BlockEntityStep::Piston),
            Ticker::Hopper => self.tick_hopper(pos, state),
            Ticker::ShulkerBox => return self.tick_shulker_box(pos).map(BlockEntityStep::Shulker),
            Ticker::Furnace => self.tick_furnace(pos),
            Ticker::Brewing => self.tick_brewing(pos),
            Ticker::Beacon => self.tick_beacon(pos),
            Ticker::Crafter => self.tick_crafter(pos),
            Ticker::Jukebox => self.tick_jukebox(pos),
            Ticker::JukeboxPlaylist => self.tick_jukebox_playlist(pos),
            Ticker::Campfire => self.tick_campfire(pos, id),
            Ticker::Gateway => self.tick_gateway(pos),
            Ticker::Vibrations => self.tick_vibrations(pos),
            Ticker::Catalyst => self.tick_catalyst(pos),
            Ticker::Sign => self.tick_sign(pos),
            Ticker::DaylightDetector => self.tick_daylight_detector(pos),
            Ticker::PotentSulfur => self.tick_potent_sulfur(pos),
            Ticker::Spawner => return self.tick_spawner(pos).map(BlockEntityStep::Spawner),
            Ticker::Conduit => return self.tick_conduit(pos).map(BlockEntityStep::Conduit),
            Ticker::CreakingHeart => return Some(BlockEntityStep::CreakingHeart(pos)),
            Ticker::Vault => self.tick_vault(pos),
            Ticker::TrialSpawner => return Some(BlockEntityStep::TrialSpawner(pos)),
            Ticker::Beehive => return self.tick_beehive(pos).map(BlockEntityStep::Hive),
            Ticker::Bell => self.tick_bell(pos),
        }
        None
    }
}
