use super::holders::around;
use super::rules::RULES;
use super::status::ChunkStatus;
use super::{ChunkMap, ChunkPos};

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub struct Step {
    pub pos: ChunkPos,
    pub status: ChunkStatus,
}

impl ChunkMap {
    pub(super) fn plan(&mut self) {
        let requested = self.requests.len();
        let holders = &self.holders;
        self.requests.retain(|pos, &mut status| holders.get(pos).is_some_and(|holder| !holder.reached_at_least(status)));
        self.demand_stale |= self.requests.len() != requested;
        if std::mem::take(&mut self.demand_stale) {
            self.demand = self.work_out_demand();
        }
        let covered = self.plan_features();
        let mut candidates: Vec<(u8, ChunkPos, ChunkStatus)> = self
            .demand
            .iter()
            .filter_map(|(&pos, &(level, needed))| {
                let holder = self.holders.get(&pos)?;
                let behind = holder.reached.is_none_or(|reached| reached < needed);
                (holder.is_read() && behind && !holder.busy && !holder.abandoned).then_some((level, pos, needed))
            })
            .collect();
        candidates.sort_unstable();
        let mut reserved: crate::world::pos_hash::PosSet<ChunkPos> = Default::default();
        for (_, pos, _) in candidates {
            let holder = &self.holders[&pos];
            if holder.busy {
                continue;
            }
            let reached = holder.reached;
            let Some(status) = reached.map_or(Some(ChunkStatus::Empty), ChunkStatus::next) else {
                continue;
            };
            if status == ChunkStatus::Features && covered.contains(&pos) {
                continue;
            }
            let touch = touch_radius(status);
            match self.can_run(pos, status) {
                Gate::Waiting => {}
                Gate::Blocked => reserved.extend(around(pos, touch)),
                Gate::Ready if around(pos, touch).any(|other| reserved.contains(&other)) => {}
                Gate::Ready => {
                    self.claim(pos, status);
                    self.steps.push(Step { pos, status });
                }
            }
        }
    }

    fn plan_features(&mut self) -> crate::world::pos_hash::PosSet<ChunkPos> {
        let mut tasks: Vec<(u8, u64, ChunkPos)> = self
            .pending_full
            .iter()
            .filter_map(|pos| Some((self.holders.get(pos)?.level, *self.task_order.get(pos)?, *pos)))
            .collect();
        tasks.sort_unstable();
        let mut covered: crate::world::pos_hash::PosSet<ChunkPos> = Default::default();
        let mut held: crate::world::pos_hash::PosSet<ChunkPos> = Default::default();
        for (_, _, target) in tasks {
            let mut waiting = false;
            for pos in x_then_z(target) {
                if !self.wants_features(pos) || !covered.insert(pos) {
                    continue;
                }
                if waiting || around(pos, 1).any(|other| held.contains(&other)) || !self.features_ready(pos) {
                    waiting = true;
                    held.extend(around(pos, 1));
                    continue;
                }
                self.claim(pos, ChunkStatus::Features);
                self.steps.push(Step { pos, status: ChunkStatus::Features });
            }
        }
        covered
    }

    fn wants_features(&self, pos: ChunkPos) -> bool {
        let wanted = self.demand.get(&pos).is_some_and(|&(_, needed)| needed >= ChunkStatus::Features);
        wanted && self.holders.get(&pos).is_some_and(|holder| !holder.abandoned && !holder.reached_at_least(ChunkStatus::Features))
    }

    fn features_ready(&self, pos: ChunkPos) -> bool {
        let holder = &self.holders[&pos];
        let next = holder.reached.map_or(Some(ChunkStatus::Empty), ChunkStatus::next);
        holder.is_read() && !holder.busy && next == Some(ChunkStatus::Features) && matches!(self.can_run(pos, ChunkStatus::Features), Gate::Ready)
    }

    fn work_out_demand(&mut self) -> crate::world::pos_hash::PosMap<ChunkPos, (u8, ChunkStatus)> {
        let mut targets: Vec<(u8, ChunkPos)> = self
            .pending_full
            .iter()
            .filter_map(|&pos| self.holders.get(&pos).map(|holder| (holder.level, pos)))
            .collect();
        targets.sort_unstable();
        let mut wanted: crate::world::pos_hash::PosMap<ChunkPos, (u8, ChunkStatus)> = Default::default();
        let requests: Vec<(ChunkPos, ChunkStatus)> = self.requests.iter().map(|(&pos, &status)| (pos, status)).collect();
        let requested = requests.into_iter().map(|(target, status)| (self.level(target), target, status));
        let full = targets.into_iter().map(|(level, target)| (level, target, ChunkStatus::Full));
        let all: Vec<(u8, ChunkPos, ChunkStatus)> = full.chain(requested).collect();
        let tasks: crate::world::pos_hash::PosSet<(ChunkPos, ChunkStatus)> = all.iter().map(|&(_, target, status)| (target, status)).collect();
        self.needs_generation.retain(|task, _| tasks.contains(task));
        for (level, target, status) in all {
            if self.can_generate && self.needs_generation(target, status) {
                self.demand_generation(&mut wanted, level, target, status);
            }
        }
        wanted
    }

    fn needs_generation(&mut self, target: ChunkPos, status: ChunkStatus) -> bool {
        let loading = RULES.loading.step_to(status).accumulated.radius();
        for pos in around(target, loading) {
            self.request_read(pos);
        }
        if !around(target, loading).all(|pos| self.holders.get(&pos).is_some_and(|holder| holder.is_read())) {
            return false;
        }
        if let Some(&decided) = self.needs_generation.get(&(target, status)) {
            return decided;
        }
        let decided = !self.loads_without_generation(target, status);
        self.needs_generation.insert((target, status), decided);
        decided
    }

    fn demand_generation(&mut self, wanted: &mut crate::world::pos_hash::PosMap<ChunkPos, (u8, ChunkStatus)>, level: u8, target: ChunkPos, status: ChunkStatus) {
        let radius = RULES.generation.step_to(status).accumulated.radius();
        for pos in around(target, radius) {
            let distance = (pos.0 - target.0).abs().max((pos.1 - target.1).abs());
            let Some(needed) = RULES.dependency(status, distance) else {
                continue;
            };
            self.request_read(pos);
            let entry = wanted.entry(pos).or_insert((level, needed));
            *entry = (entry.0.min(level), entry.1.max(needed));
        }
    }

    fn loads_without_generation(&self, target: ChunkPos, status: ChunkStatus) -> bool {
        let loading = &RULES.loading.step_to(status).accumulated;
        around(target, loading.radius()).all(|pos| {
            let distance = (pos.0 - target.0).abs().max((pos.1 - target.1).abs());
            let needed = if distance == 0 { Some(status) } else { loading.at(distance) };
            needed.is_some_and(|needed| self.holders.get(&pos).is_some_and(|holder| holder.saved_at_least(needed)))
        })
    }

    fn can_run(&self, pos: ChunkPos, status: ChunkStatus) -> Gate {
        let step = RULES.generation.step_to(status);
        let reach = step.direct.radius().max(step.write_radius);
        let touch = touch_radius(status);
        let near = touch.max(1).min(reach);
        let mut busy = false;
        for other in around(pos, near) {
            let distance = (other.0 - pos.0).abs().max((other.1 - pos.1).abs());
            let Some(holder) = self.holders.get(&other) else {
                return Gate::Waiting;
            };
            let needed = if distance == 0 { None } else { step.direct.at(distance) };
            if !needed.is_none_or(|needed| holder.reached_at_least(needed)) {
                return Gate::Waiting;
            }
            busy |= distance <= touch && holder.busy;
        }
        if reach > near && !self.far_ready.borrow().contains(&(pos, status)) {
            let far = around(pos, reach).all(|other| {
                let distance = (other.0 - pos.0).abs().max((other.1 - pos.1).abs());
                distance <= near
                    || step.direct.at(distance).is_none_or(|needed| {
                        self.holders.get(&other).is_some_and(|holder| holder.reached_at_least(needed))
                    })
            });
            if !far {
                return Gate::Waiting;
            }
            self.far_ready.borrow_mut().insert((pos, status));
        }
        if busy { Gate::Blocked } else { Gate::Ready }
    }

    fn claim(&mut self, pos: ChunkPos, status: ChunkStatus) {
        let radius = RULES.generation.step_to(status).write_radius;
        for other in around(pos, radius) {
            if let Some(holder) = self.holders.get_mut(&other) {
                holder.busy = true;
            }
        }
    }

    pub fn take_steps(&mut self) -> Vec<Step> {
        std::mem::take(&mut self.steps)
    }

    pub fn step_finished(&mut self, step: Step) {
        self.release(step);
        if let Some(holder) = self.holders.get_mut(&step.pos) {
            holder.reached = Some(step.status);
        }
    }

    pub fn step_abandoned(&mut self, step: Step) {
        self.release(step);
        if let Some(holder) = self.holders.get_mut(&step.pos) {
            holder.abandoned = true;
        }
    }

    fn release(&mut self, Step { pos, status }: Step) {
        let radius = RULES.generation.step_to(status).write_radius;
        for other in around(pos, radius) {
            if let Some(holder) = self.holders.get_mut(&other) {
                holder.busy = false;
            }
        }
        self.dirty.extend(around(pos, 1));
    }
}

enum Gate {
    Waiting,
    Blocked,
    Ready,
}

fn touch_radius(status: ChunkStatus) -> i32 {
    let step = RULES.generation.step_to(status);
    step.write_radius.max(step.direct.radius_above(ChunkStatus::Biomes))
}

fn x_then_z((x, z): ChunkPos) -> impl Iterator<Item = ChunkPos> {
    (x - 1..=x + 1).flat_map(move |x| (z - 1..=z + 1).map(move |z| (x, z)))
}
