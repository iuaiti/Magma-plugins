use calcite_java::{grown_capacity, hash_map_order_in, sized_capacity};

use crate::blocks::BlockPathTypes;
use crate::cache::PathTypeCache;
use crate::evaluator::{NodeEvaluator, Search};
use crate::heap::BinaryHeap;
use calcite_math::java_min;
use crate::mob::{MobView, PathfinderMob};
use crate::node::{NO_NODE, Node, Nodes, node_hash};
use crate::path::{Path, PathDebug};
use crate::tuning::tuning;
use crate::world::PathWorld;

const NEIGHBOR_SLOTS: usize = 32;
const DEFAULT_CAPACITY: usize = 16;

struct Target {
    pos: [i32; 3],
    node: [i32; 3],
    best_heuristic: f32,
    best_node: u32,
}

#[derive(Clone, Copy)]
struct Budget {
    max_visited_nodes: i32,
    xz_distance: bool,
}

pub struct PathFinder {
    neighbors: [u32; NEIGHBOR_SLOTS],
    max_visited_nodes: i32,
    evaluator: NodeEvaluator,
    open_set: BinaryHeap,
    xz_distance: bool,
}

pub struct SearchLimits {
    pub max_path_length: f32,
    pub reach_range: i32,
    pub max_visited_nodes_multiplier: f32,
}

impl PathFinder {
    pub fn new(evaluator: NodeEvaluator, max_visited_nodes: i32) -> PathFinder {
        PathFinder {
            neighbors: [NO_NODE; NEIGHBOR_SLOTS],
            max_visited_nodes,
            evaluator,
            open_set: BinaryHeap::default(),
            xz_distance: false,
        }
    }

    pub fn set_xz_distance(&mut self, xz_distance: bool) {
        self.xz_distance = xz_distance;
    }

    pub fn set_max_visited_nodes(&mut self, max_visited_nodes: i32) {
        self.max_visited_nodes = max_visited_nodes;
    }

    pub fn max_visited_nodes(&self) -> i32 {
        self.max_visited_nodes
    }

    pub fn evaluator(&self) -> &NodeEvaluator {
        &self.evaluator
    }

    pub fn evaluator_mut(&mut self) -> &mut NodeEvaluator {
        &mut self.evaluator
    }

    pub fn find_path<W: PathWorld, M: PathfinderMob>(
        &mut self,
        world: &W,
        cache: Option<&mut PathTypeCache>,
        mob: &mut M,
        targets: &[[i32; 3]],
        limits: &SearchLimits,
    ) -> Option<Path> {
        self.open_set.clear();
        self.evaluator.prepare(mob);
        let blocks = BlockPathTypes::current();
        let view = MobView::read(mob);
        let mut search = Search::new(&mut self.evaluator, world, &blocks, cache, view);
        let from = search.start(&mut |bound| mob.next_int(bound));
        let mut goals: Vec<Target> = targets
            .iter()
            .map(|&pos| Target {
                pos,
                node: search.target(pos),
                best_heuristic: f32::MAX,
                best_node: NO_NODE,
            })
            .collect();
        let budget = Budget { max_visited_nodes: self.max_visited_nodes, xz_distance: self.xz_distance };
        let mut closed = world.capture_path_debug().then(Vec::new);
        let path = Self::run(&mut self.open_set, &mut self.neighbors, budget, &mut search, from, &mut goals, limits, closed.as_mut());
        let path = match closed {
            Some(closed) => path.map(|path| path.with_debug(debug_data(&self.open_set, search.nodes(), &closed, &goals))),
            None => path,
        };
        self.evaluator.done(mob);
        path
    }

    fn run<W: PathWorld>(
        open_set: &mut BinaryHeap,
        neighbors: &mut [u32; NEIGHBOR_SLOTS],
        budget: Budget,
        search: &mut Search<'_, W>,
        from: u32,
        goals: &mut [Target],
        limits: &SearchLimits,
        mut closed: Option<&mut Vec<u32>>,
    ) -> Option<Path> {
        let order = hash_map_order_in(&target_hashes(goals, 0..goals.len()), grown_capacity(DEFAULT_CAPACITY, goals.len()));
        let weight = tuning().finder.heuristic_weight;
        let from_pos = search.nodes()[from].position();
        let h = best_h(search.nodes(), from, goals, &order);
        let start = &mut search.nodes()[from];
        start.g = 0.0;
        start.h = h;
        start.f = h;
        open_set.clear();
        open_set.insert(search.nodes(), from);
        let mut count = 0;
        let mut reached = Vec::new();
        let adjusted = (budget.max_visited_nodes as f32 * limits.max_visited_nodes_multiplier) as i32;
        while !open_set.is_empty() {
            count += 1;
            if count >= adjusted {
                break;
            }
            let current = open_set.pop(search.nodes());
            search.nodes()[current].closed = true;
            let current_node = search.nodes()[current];
            for &target in &order {
                if current_node.distance_manhattan(goals[target].node) <= limits.reach_range as f32 {
                    reached.push(target);
                }
            }
            if !reached.is_empty() {
                break;
            }
            if let Some(closed) = closed.as_deref_mut()
                && !closed.contains(&current)
            {
                closed.push(current);
            }
            if current_node.distance_to(from_pos) >= limits.max_path_length {
                continue;
            }
            let found = search.neighbors(neighbors, current);
            let nodes = search.nodes();
            for &neighbor in &neighbors[..found] {
                let current_node = nodes[current];
                let distance = if budget.xz_distance {
                    current_node.distance_to_xz(nodes[neighbor].position())
                } else {
                    current_node.distance_to(nodes[neighbor].position())
                };
                nodes[neighbor].walked_distance = current_node.walked_distance + distance;
                let tentative = current_node.g + distance + nodes[neighbor].cost_malus;
                let in_open_set = nodes[neighbor].in_open_set();
                if nodes[neighbor].walked_distance < limits.max_path_length && (!in_open_set || tentative < nodes[neighbor].g) {
                    nodes[neighbor].came_from = current;
                    nodes[neighbor].g = tentative;
                    let h = best_h(nodes, neighbor, goals, &order) * weight;
                    nodes[neighbor].h = h;
                    let f = nodes[neighbor].g + h;
                    if in_open_set {
                        open_set.change_cost(nodes, neighbor, f);
                    } else {
                        nodes[neighbor].f = f;
                        open_set.insert(nodes, neighbor);
                    }
                }
            }
        }
        let nodes = search.nodes();
        if reached.is_empty() {
            let mut best: Option<(usize, f32, usize)> = None;
            for &target in &order {
                let length = chain_length(nodes, goals[target].best_node);
                let distance = nodes[goals[target].best_node].distance_manhattan(goals[target].pos);
                if best.is_none_or(|(_, best_distance, best_length)| {
                    distance < best_distance || distance == best_distance && length < best_length
                }) {
                    best = Some((target, distance, length));
                }
            }
            best.map(|(target, _, _)| reconstruct(nodes, &goals[target], false))
        } else {
            let capacity = sized_capacity(goals.len());
            let reached_order = hash_map_order_in(&target_hashes(goals, reached.iter().copied()), grown_capacity(capacity, reached.len()));
            let mut best: Option<(usize, usize)> = None;
            for index in reached_order {
                let target = reached[index];
                let length = chain_length(nodes, goals[target].best_node);
                if best.is_none_or(|(_, best_length)| length < best_length) {
                    best = Some((target, length));
                }
            }
            best.map(|(target, _)| reconstruct(nodes, &goals[target], true))
        }
    }
}

fn debug_data(open_set: &BinaryHeap, nodes: &Nodes, closed: &[u32], goals: &[Target]) -> PathDebug {
    let closed_hashes: Vec<i32> = closed.iter().map(|&id| node_hash(nodes[id].x, nodes[id].y, nodes[id].z)).collect();
    let closed_order = hash_map_order_in(&closed_hashes, grown_capacity(DEFAULT_CAPACITY, closed.len()));
    let target_order = hash_map_order_in(&target_hashes(goals, 0..goals.len()), grown_capacity(DEFAULT_CAPACITY, goals.len()));
    PathDebug {
        serial: 0,
        open_set: open_set.heap().iter().map(|&id| nodes[id]).collect(),
        closed_set: closed_order.into_iter().map(|index| nodes[closed[index]]).collect(),
        targets: target_order.into_iter().map(|index| {
            let [x, y, z] = goals[index].node;
            Node::new(x, y, z)
        }).collect(),
    }
}

fn target_hashes(goals: &[Target], indices: impl Iterator<Item = usize>) -> Vec<i32> {
    indices
        .map(|index| {
            let [x, y, z] = goals[index].node;
            node_hash(x, y, z)
        })
        .collect()
}

fn best_h(nodes: &Nodes, id: u32, goals: &mut [Target], order: &[usize]) -> f32 {
    let node = nodes[id];
    let mut best = f32::MAX;
    for &target in order {
        let goal = &mut goals[target];
        let h = node.distance_to(goal.node);
        if h < goal.best_heuristic {
            goal.best_heuristic = h;
            goal.best_node = id;
        }
        best = java_min(h, best);
    }
    best
}

fn chain_length(nodes: &Nodes, mut id: u32) -> usize {
    let mut length = 1;
    while nodes[id].came_from != NO_NODE {
        id = nodes[id].came_from;
        length += 1;
    }
    length
}

fn reconstruct(nodes: &Nodes, target: &Target, reached: bool) -> Path {
    let mut chain: Vec<Node> = Vec::new();
    let mut id = target.best_node;
    chain.push(nodes[id]);
    while nodes[id].came_from != NO_NODE {
        id = nodes[id].came_from;
        chain.push(nodes[id]);
    }
    chain.reverse();
    Path::new(chain, target.pos, reached)
}
