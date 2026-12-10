use crate::outbox::Outbox;
use std::collections::{HashMap, HashSet};

use calcite_ai::brain::keys::{ATTACK_TARGET, BREEZE_JUMP_TARGET};
use calcite_pathfinding::Node;
use calcite_protocol::play;
use calcite_protocol::play::{DebugNode, DebugPath};


use super::chunk_values::Subscribers;
use crate::game::entities::{Entity, mob};
use crate::game::Game;
use crate::messages::{Command, ConnectionId};

struct Source {
    id: i32,
    last: Option<Vec<u8>>,
    last_key: u64,
    viewers: Vec<ConnectionId>,
}

pub(super) type ValueOf = fn(&Game, usize, &Entity) -> Option<Vec<u8>>;

pub(super) struct EntityValues {
    pub(super) subscribers: Subscribers,
    is_source: fn(&Entity) -> bool,
    value: ValueOf,
    key: fn(&Entity) -> u64,
    sources: HashMap<u128, Source>,
}

impl EntityValues {
    pub(super) fn new(subscription: i32, is_source: fn(&Entity) -> bool, value: ValueOf) -> EntityValues {
        EntityValues { subscribers: Subscribers::new(subscription), is_source, value, key: |_| 0, sources: HashMap::new() }
    }

    pub(super) fn keyed(mut self, key: fn(&Entity) -> u64) -> EntityValues {
        self.key = key;
        self
    }

    pub(super) fn clear(&mut self) {
        self.sources.clear();
    }

    pub(super) fn send_initial(&self, viewer: ConnectionId, uuid: u128, commands: &Outbox) {
        for source in self.sources.values().filter(|source| source.viewers.contains(&viewer)) {
            self.send_last(source, uuid, commands);
        }
    }

    fn send_last(&self, source: &Source, uuid: u128, commands: &Outbox) {
        if let Some(last) = &source.last
            && self.subscribers.is_subscribed(uuid)
        {
            let _ = commands.send(Command::Send(play::debug_entity_value(source.id, self.subscribers.subscription(), Some(last))));
        }
    }
}

impl Game {
    pub(super) fn sync_entity_values(&self, values: &mut EntityValues, level: usize) {
        let sight = &self.sights[level];
        let mut present = HashSet::new();
        for entity in self.entities[level].all() {
            let viewers = sight.trackers(entity.id);
            if viewers.is_empty() || !(values.is_source)(entity) {
                continue;
            }
            present.insert(entity.uuid);
            let source = values.sources.entry(entity.uuid).or_insert(Source { id: entity.id, last: None, last_key: 0, viewers: Vec::new() });
            let fresh: Vec<ConnectionId> = viewers.iter().copied().filter(|viewer| !source.viewers.contains(viewer)).collect();
            source.viewers = viewers.to_vec();
            for viewer in fresh {
                if let Some(player) = self.player(viewer) {
                    let source = &values.sources[&entity.uuid];
                    values.send_last(source, player.uuid(), &self.peers[&viewer].commands);
                }
            }
        }
        values.sources.retain(|uuid, _| present.contains(uuid));
        if !values.subscribers.has_any() {
            return;
        }
        for entity in self.entities[level].all() {
            let Some(source) = values.sources.get_mut(&entity.uuid) else {
                continue;
            };
            let now = (values.value)(self, level, entity);
            let key = (values.key)(entity);
            if source.last == now && source.last_key == key {
                continue;
            }
            source.last = now;
            source.last_key = key;
            let packet = play::debug_entity_value(source.id, values.subscribers.subscription(), source.last.as_deref());
            for &viewer in &source.viewers {
                if let Some(player) = self.player(viewer)
                    && values.subscribers.is_subscribed(player.uuid())
                {
                    let _ = self.peers[&viewer].commands.send(Command::Send(packet.clone()));
                }
            }
        }
    }
}

pub(super) fn is_mob(entity: &Entity) -> bool {
    mob::state(entity).is_some()
}

pub(super) fn bee(_: &Game, _: usize, entity: &Entity) -> Option<Vec<u8>> {
    let mind = mob::bee_mind(entity)?;
    Some(play::debug_bee(mind.hive_pos, mind.saved_flower_pos, mind.travelling_ticks(), &mind.blacklisted_hives))
}

pub(super) fn breeze(_: &Game, _: usize, entity: &Entity) -> Option<Vec<u8>> {
    let memories = &mob::state(entity)?.thinker.as_ref()?.mind.memories;
    Some(play::debug_breeze(memories.get(ATTACK_TARGET).map(|target| target.0), memories.get(BREEZE_JUMP_TARGET).copied()))
}

pub(super) fn path(_: &Game, _: usize, entity: &Entity) -> Option<Vec<u8>> {
    let navigation = &mob::state(entity)?.navigation.path;
    let path = navigation.path()?;
    let debug = path.debug()?;
    let nodes = |nodes: &[Node]| -> Vec<DebugNode> { nodes.iter().map(debug_node).collect() };
    let (route, open_set, closed_set, targets) = (nodes(path.nodes()), nodes(&debug.open_set), nodes(&debug.closed_set), nodes(&debug.targets));
    Some(play::debug_path(&DebugPath {
        reached: path.can_reach(),
        next_node_index: path.next_node_index() as i32,
        target: path.target(),
        nodes: &route,
        open_set: &open_set,
        closed_set: &closed_set,
        targets: &targets,
        max_node_distance: navigation.max_distance_to_waypoint(),
        stuck_countdown: navigation.stuck_countdown(),
    }))
}

pub(super) fn path_key(entity: &Entity) -> u64 {
    mob::state(entity).and_then(|mob| mob.navigation.path.path()?.debug().map(|debug| debug.serial)).unwrap_or(0)
}

fn debug_node(node: &Node) -> DebugNode {
    DebugNode {
        position: node.position(),
        walked_distance: node.walked_distance,
        cost_malus: node.cost_malus,
        closed: node.closed,
        path_type: i32::from(node.path_type.id()),
        f: node.f,
    }
}

pub(super) fn goals(_: &Game, _: usize, entity: &Entity) -> Option<Vec<u8>> {
    let mob = mob::state(entity)?;
    let goals: Vec<(i32, bool, &str)> = mob.selectors.goals.entries().map(|(priority, running, goal)| (priority, running, goal.debug_name())).collect();
    Some(play::debug_goals(&goals))
}
