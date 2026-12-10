mod catalyst;
mod listeners;
mod sensor;
mod shrieker;
mod vibration;

use calcite_data::{BlockState, GameEvent};

pub use catalyst::is_catalyst;
pub use listeners::GameListeners;
pub use shrieker::is_shrieker;
pub use sensor::{avoided_vibration, valid_vibration_for};
pub use vibration::{VibrationInfo, Vibrations};

use super::Level;
use super::blocks::Pos;
use super::interaction::block_center;
use super::tags::block_tag;
use listeners::ListenerKind;

const DAMPENS_VIBRATIONS: &str = "minecraft:dampens_vibrations";
pub const BLOCK_CHANGE: &str = "minecraft:block_change";
pub const BLOCK_PLACE: &str = "minecraft:block_place";
pub const BLOCK_DESTROY: &str = "minecraft:block_destroy";

#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct Source {
    pub uuid: u128,
    pub spectator: bool,
    pub stepping_carefully: bool,
    pub dampens_vibrations: bool,
    pub projectile_owner: Option<u128>,
    pub player: Option<u128>,
    pub last_damager: Option<u128>,
    pub stale: bool,
}

#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct Blow {
    pub kind: u32,
    pub causing: Option<u128>,
    pub direct: Option<u128>,
}

#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct Dying {
    pub experience: i32,
    pub killer: Option<u128>,
    pub blow: Blow,
}

#[derive(Clone, Copy, Debug, PartialEq)]
pub struct CatalystKill {
    pub killer: u128,
    pub victim: u128,
    pub blow: Blow,
}

#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Posted {
    pub event: GameEvent,
    pub position: [f64; 3],
    pub context: Context,
    pub heard: bool,
}

#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct Context {
    pub source: Option<Source>,
    pub affected: Option<BlockState>,
    pub dying: Option<Dying>,
}

impl Context {
    pub fn of(source: Option<Source>, affected: Option<BlockState>) -> Context {
        Context { source, affected, dying: None }
    }

    pub fn dying(source: Source, dying: Dying) -> Context {
        Context { source: Some(source), affected: None, dying: Some(dying) }
    }

    fn dampened(&self) -> bool {
        self.affected.is_some_and(|state| block_tag(DAMPENS_VIBRATIONS).contains(state))
    }
}

pub fn containing(position: [f64; 3]) -> Pos {
    position.map(|axis| axis.floor() as i32)
}

fn distance_to(position: [f64; 3], pos: Pos) -> f64 {
    let center = block_center(pos);
    (0..3).map(|axis| (position[axis] - center[axis]).powi(2)).sum()
}

fn dist_sqr(a: Pos, b: Pos) -> f64 {
    (0..3).map(|axis| f64::from(a[axis] - b[axis]).powi(2)).sum()
}

struct Visit {
    pos: Pos,
    kind: ListenerKind,
}

impl Level {
    pub fn watch_game_listeners(&mut self, watched: bool) {
        self.game_listeners.watch(watched);
    }

    pub fn take_new_game_listeners(&mut self) -> Vec<(Pos, i32)> {
        self.game_listeners.take_announced()
    }

    pub fn take_posted(&mut self) -> Vec<Posted> {
        std::mem::take(&mut self.posted)
    }

    pub fn block_game_event(&mut self, event: &str, pos: Pos, context: Context) {
        self.game_event(GameEvent::named(event), block_center(pos), context);
    }

    fn listeners_in_range(&self, event: GameEvent, position: [f64; 3]) -> Vec<Visit> {
        let radius = event.notification_radius();
        let center = containing(position);
        let low = center.map(|axis| (axis - radius) >> 4);
        let high = center.map(|axis| (axis + radius) >> 4);
        let mut visits = Vec::new();
        for chunk_x in low[0]..=high[0] {
            for chunk_z in low[2]..=high[2] {
                if !self.has_chunk_now(chunk_x, chunk_z) {
                    continue;
                }
                for section in low[1]..=high[1] {
                    for &(pos, kind) in self.game_listeners.in_section(chunk_x, section, chunk_z) {
                        if dist_sqr(pos, center) <= f64::from(kind.radius() * kind.radius()) {
                            visits.push(Visit { pos, kind });
                        }
                    }
                }
            }
        }
        visits
    }

    pub fn game_event(&mut self, event: GameEvent, position: [f64; 3], context: Context) {
        let visits = self.listeners_in_range(event, position);
        let heard = !visits.is_empty();
        let (mut by_distance, immediate): (Vec<Visit>, Vec<Visit>) = visits.into_iter().partition(|visit| visit.kind.by_distance());
        for visit in immediate {
            self.hear_vibration(visit.pos, visit.kind, event, position, context);
        }
        self.posted.push(Posted { event, position, context, heard });
        by_distance.sort_by(|a, b| distance_to(position, a.pos).total_cmp(&distance_to(position, b.pos)));
        let mut consumed = false;
        for visit in by_distance {
            consumed |= self.catalyst_heard(visit.pos, event, context, position, consumed);
        }
    }
}
