use calcite_data::{BlockState, GameEvent};
use calcite_items::item_tag;
use calcite_physics::HitResult;

use super::entity::{Behavior, Entity};
use super::projectile::Hit;
use super::tick::Effect;
use crate::game::Game;
use crate::world::Level;
use crate::world::game_events::{Context, Source};
use crate::world::interaction::block_center;

const DAMPENS_VIBRATIONS: &str = "minecraft:dampens_vibrations";
pub const ENTITY_DAMAGE: &str = "minecraft:entity_damage";
pub const ENTITY_DIE: &str = "minecraft:entity_die";
const PROJECTILE_SHOOT: &str = "minecraft:projectile_shoot";
pub const PROJECTILE_LAND: &str = "minecraft:projectile_land";

fn dampens(entity: &Entity) -> bool {
    match &entity.behavior {
        Behavior::Item(item) => item_tag(DAMPENS_VIBRATIONS).is_some_and(|items| items.contains(&item.stack.item)),
        _ => super::mob::is_warden(entity),
    }
}

pub fn projectile_owner(entity: &Entity) -> Option<u128> {
    match &entity.behavior {
        Behavior::Projectile(projectile) => projectile.owner,
        Behavior::Arrow(arrow) => arrow.owner,
        Behavior::Hook(hook) => Some(hook.owner),
        _ => None,
    }
}

fn owning_player(entity: &Entity) -> Option<u128> {
    match &entity.behavior {
        Behavior::Item(item) => item.thrower,
        _ => projectile_owner(entity),
    }
}

pub fn vibration_source(entity: &Entity) -> Source {
    Source {
        uuid: entity.uuid,
        spectator: false,
        stepping_carefully: super::mob::stepping_carefully(entity),
        dampens_vibrations: dampens(entity),
        projectile_owner: projectile_owner(entity),
        player: owning_player(entity),
        last_damager: None,
        stale: false,
    }
}

pub fn killed_event(entity: &Entity, source: &crate::game::play::DamageSource) -> Effect {
    let killed = Source { last_damager: source.causing.as_ref().map(|causing| causing.uuid), ..vibration_source(entity) };
    Effect::GameEvent(GameEvent::named(ENTITY_DIE), entity.body.position, Context::of(Some(killed), None))
}

pub fn game_event(entity: &Entity, event: &str) -> Effect {
    game_event_on(entity, GameEvent::named(event), entity.body.position, None)
}

pub fn shot(entity: &Entity, owner: Option<u128>) -> Effect {
    Effect::OwnerGameEvent(GameEvent::named(PROJECTILE_SHOOT), entity.body.position, owner)
}

pub fn projectile_land<T>(entity: &Entity, hit: &Hit<T>, level: &Level) -> Option<Effect> {
    match hit {
        HitResult::Entity(_) => Some(game_event_on(entity, GameEvent::named(PROJECTILE_LAND), hit.location(), None)),
        HitResult::Block(block) => Some(block_landed(entity, block.pos, level)),
        HitResult::Miss(_) => None,
    }
}

pub fn block_landed(entity: &Entity, pos: [i32; 3], level: &Level) -> Effect {
    game_event_on(entity, GameEvent::named(PROJECTILE_LAND), block_center(pos), Some(level.block(pos)))
}

pub fn game_event_on(entity: &Entity, event: GameEvent, position: [f64; 3], affected: Option<BlockState>) -> Effect {
    Effect::GameEvent(event, position, Context::of(Some(vibration_source(entity)), affected))
}

impl Game {
    pub(in crate::game) fn with_online_player(&self, context: Context) -> Context {
        Context { source: context.source.map(|source| self.online_source(source)), ..context }
    }

    pub(in crate::game) fn online_source(&self, source: Source) -> Source {
        Source {
            player: source
                .player
                .filter(|uuid| self.player_by_uuid(*uuid).is_some())
                .or_else(|| self.controlling_player(source.uuid))
                .or_else(|| source.last_damager.filter(|uuid| self.player_by_uuid(*uuid).is_some())),
            ..source
        }
    }

    fn controlling_player(&self, vehicle: u128) -> Option<u128> {
        self.entities.iter().find_map(|store| {
            let entity = store.get(store.entity_with_uuid(vehicle)?)?;
            let player_of = |id: i32| store.player_connection(id).and_then(|connection| self.player(connection));
            let controller = super::controlling::controlling_player(entity, |id| player_of(id).map(|player| player.hand_items()))?;
            player_of(controller).map(|player| player.uuid())
        })
    }

    pub(in crate::game) fn refresh_stale_vibrations(&mut self, level: usize) {
        for (pos, uuids) in self.shared.world.levels[level].take_stale_vibrations() {
            let fresh: Vec<Source> = uuids.into_iter().filter_map(|uuid| self.source_of(level, uuid)).map(|source| self.online_source(source)).collect();
            self.shared.world.levels[level].refresh_vibration_sources(pos, &fresh);
        }
    }

    pub(in crate::game) fn source_of(&self, level: usize, uuid: u128) -> Option<Source> {
        if let Some(player) = self.player_by_uuid(uuid).and_then(|id| self.player(id)) {
            return (player.level_index() == level).then(|| player.vibration_source());
        }
        let store = self.entities.get(level)?;
        store.entity_with_uuid(uuid).and_then(|id| store.get(id)).map(vibration_source)
    }
}

pub fn attributed_event(entity: &Entity, event: &str, source: &crate::game::play::DamageSource) -> Effect {
    Effect::OwnerGameEvent(GameEvent::named(event), entity.body.position, source.causing.as_ref().map(|causing| causing.uuid))
}
