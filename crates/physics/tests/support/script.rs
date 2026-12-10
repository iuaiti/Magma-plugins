use std::collections::HashMap;

use calcite_data::{BlockState, entry_id};
use calcite_physics::{
    Aabb, BlockCollisions, BlockEntityShape, BooleanOp, ClipBlock, ClipContext, ClipFluid, CollidingEntity, CollisionContext, EntityContext,
    MovingPiston, Mover, VoxelShape, block_collision_shape, blocks_intersected_between, box_shape, clip, collide, collided_along_vector,
    collision_shape, create, find_supporting_block,
    interaction_shape, join, join_is_not_empty, join_unoptimized, offset, outline_shape, state_collision_shape, strider_liquid_shape,
    visual_shape,
};

use super::describe::{describe, hex, vec};
use super::layout::{Layout, View, direction, direction_name, parse_state};

#[derive(Clone, Copy, PartialEq, Eq)]
enum Kind {
    Mob,
    Falling,
    Player,
}

#[derive(Clone, Copy)]
struct Body {
    kind: Kind,
    descending: bool,
    ground: bool,
    lava: bool,
    boots: bool,
    step: f32,
    held: Option<u32>,
    fall: f64,
    y: f64,
}

impl Body {
    fn context(&self, placement: bool, fluids: bool) -> CollisionContext {
        let entity = CollidingEntity {
            fall_distance: self.fall,
            falling_block: self.kind == Kind::Falling,
            walks_on_powder_snow: self.boots,
            living: self.kind != Kind::Falling,
            stands_on_lava: self.lava,
            liquid_shape: if self.lava { strider_liquid_shape() } else { VoxelShape::empty() },
            player: self.kind == Kind::Player,
        };
        CollisionContext::Entity(EntityContext {
            descending: self.descending,
            placement,
            bottom: self.y,
            held_item: self.held,
            always_collide_with_fluid: fluids,
            entity: Some(entity),
            ignored: [None; 2],
        })
    }
}

#[derive(Default)]
pub struct Script {
    layout: Layout,
    bodies: HashMap<String, Body>,
}

fn number(text: &str) -> f64 {
    text.parse().unwrap_or_else(|_| panic!("{text} is not a number"))
}

fn int(text: &str) -> i32 {
    text.parse().unwrap_or_else(|_| panic!("{text} is not an integer"))
}

fn pos(words: &[&str], from: usize) -> [i32; 3] {
    [int(words[from]), int(words[from + 1]), int(words[from + 2])]
}

fn point(words: &[&str], from: usize) -> [f64; 3] {
    [number(words[from]), number(words[from + 1]), number(words[from + 2])]
}

fn area(words: &[&str], from: usize) -> Aabb {
    Aabb::new(point(words, from), point(words, from + 3))
}

fn item(name: &str) -> u32 {
    entry_id("minecraft:item", name).unwrap_or_else(|| panic!("unknown item {name}"))
}

fn op(name: &str) -> BooleanOp {
    match name {
        "or" => BooleanOp::OR,
        "and" => BooleanOp::AND,
        "only_first" => BooleanOp::ONLY_FIRST,
        "only_second" => BooleanOp::ONLY_SECOND,
        "not_same" => BooleanOp::NOT_SAME,
        "first" => BooleanOp::FIRST,
        "second" => BooleanOp::SECOND,
        "caused_by" => BooleanOp::CAUSED_BY,
        "causes" => BooleanOp::CAUSES,
        _ => panic!("unknown op {name}"),
    }
}

fn axis(name: &str) -> usize {
    match name {
        "x" => 0,
        "y" => 1,
        "z" => 2,
        _ => panic!("unknown axis {name}"),
    }
}

fn shape(text: &str) -> VoxelShape {
    let mut parts = text.split('+');
    let base = parts.next().expect("a shape has a base");
    let numbers = |list: &str| -> Vec<f64> { list.split(',').map(number).collect() };
    let mut shape = if let Some(corners) = base.strip_prefix("box:") {
        let corners = numbers(corners);
        box_shape([corners[0], corners[1], corners[2]], [corners[3], corners[4], corners[5]])
    } else if let Some(corners) = base.strip_prefix("create:") {
        let corners = numbers(corners);
        create([corners[0], corners[1], corners[2]], [corners[3], corners[4], corners[5]])
    } else if let Some(state) = base.strip_prefix("outline:") {
        outline_shape(parse_state(state), &View(&Layout::default()), [0; 3], &CollisionContext::empty())
    } else if base == "block" {
        VoxelShape::block()
    } else if base == "empty" {
        VoxelShape::empty()
    } else {
        state_collision_shape(parse_state(base))
    };
    for delta in parts {
        let delta = numbers(delta);
        shape = shape.moved([delta[0], delta[1], delta[2]]);
    }
    shape
}

fn hit_text(hit: &calcite_physics::BlockHitResult) -> String {
    format!(
        "{} {} {} {},{},{} {}",
        if hit.miss { "MISS" } else { "BLOCK" },
        vec(hit.location),
        direction_name(hit.direction),
        hit.pos[0],
        hit.pos[1],
        hit.pos[2],
        hit.inside
    )
}

impl Script {
    fn context(&self, name: &str) -> CollisionContext {
        let parts: Vec<&str> = name.split(':').collect();
        match parts[0] {
            "empty" => CollisionContext::empty(),
            "fluids" => CollisionContext::empty_with_fluid_collisions(),
            "position" => CollisionContext::position(number(parts[1])),
            body => {
                let body = self.bodies.get(body).unwrap_or_else(|| panic!("unknown body {body}"));
                body.context(parts.contains(&"placement"), parts.contains(&"fluids"))
            }
        }
    }

    fn body(&mut self, words: &[&str]) {
        let kind = match words[2] {
            "falling" => Kind::Falling,
            "player" => Kind::Player,
            _ => Kind::Mob,
        };
        let mut body = Body { kind, descending: false, ground: false, lava: false, boots: false, step: 0.0, held: None, fall: 0.0, y: 0.0 };
        for option in &words[3..] {
            let (key, value) = option.split_once('=').unwrap_or((option, ""));
            match key {
                "fall" => body.fall = number(value),
                _ if kind == Kind::Falling => {}
                "descending" => body.descending = true,
                "ground" => body.ground = true,
                "lava" => body.lava = true,
                "boots" => body.boots = true,
                "held" => body.held = Some(item(value)),
                "step" => body.step = value.parse().expect("a step is a float"),
                _ => {}
            }
        }
        self.bodies.insert(words[1].to_owned(), body);
    }

    pub fn run(&mut self, line: &str, number_of_line: usize, out: &mut Vec<String>) {
        let words: Vec<&str> = line.split_whitespace().collect();
        let label = format!("{number_of_line} {}", words[0]);
        let view = View(&self.layout);
        match words[0] {
            "reset" => *self = Script::default(),
            "set" => {
                self.layout.set(pos(&words, 1), parse_state(words[4]));
            }
            "fill" => {
                let (from, to) = (pos(&words, 1), pos(&words, 4));
                let state = parse_state(words[7]);
                for x in from[0].min(to[0])..=from[0].max(to[0]) {
                    for y in from[1].min(to[1])..=from[1].max(to[1]) {
                        for z in from[2].min(to[2])..=from[2].max(to[2]) {
                            self.layout.set([x, y, z], state);
                        }
                    }
                }
            }
            "unload" => {
                self.layout.unloaded.insert((int(words[1]), int(words[2])));
            }
            "piston" => {
                let at = pos(&words, 1);
                self.layout.set(at, parse_state("minecraft:moving_piston"));
                let piston = MovingPiston {
                    moved_state: parse_state(words[4]),
                    direction: direction(words[5]),
                    extending: words[6] == "1",
                    source: words[7] == "1",
                    progress: words[8].parse().expect("a progress is a float"),
                    no_clip: None,
                };
                self.layout.entities.insert(at, BlockEntityShape::MovingPiston(piston));
            }
            "noclip" => self.layout.no_clip = (words[1] != "none").then(|| direction(words[1])),
            "shulker" => {
                let progress_old = words[4].parse().expect("a progress is a float");
                let progress = words[5].parse().expect("a progress is a float");
                self.layout.entities.insert(pos(&words, 1), BlockEntityShape::ShulkerBox { progress_old, progress, closed: false });
            }
            "body" => self.body(&words),
            "collisions" => {
                let context = self.context(words[1]);
                let found: Vec<String> = BlockCollisions::new(view, &context, area(&words, 2))
                    .map(|(at, shape)| format!("{},{},{} {}", at[0], at[1], at[2], describe(&shape)))
                    .collect();
                out.push(format!("{label} {}", found.len()));
                out.extend(found.into_iter().map(|entry| format!("{label} {entry}")));
            }
            "support" => {
                let context = self.context(words[1]);
                let best = find_supporting_block(view, &context, area(&words, 2), point(&words, 8));
                out.push(format!("{label} {}", best.map_or("none".to_owned(), |at| format!("{},{},{}", at[0], at[1], at[2]))));
            }
            "collide" => {
                let moving = area(&words, 2);
                let body = self.bodies.get_mut(words[1]).expect("the body exists");
                body.y = moving.min[1];
                let context = body.context(false, false);
                let mover = Mover {
                    getter: View(&self.layout),
                    context: &context,
                    area: moving,
                    on_ground: body.ground,
                    max_up_step: body.step,
                    support: None,
                    entity_colliders: &[],
                    border: None,
                };
                out.push(format!("{label} {}", vec(collide(&mover, point(&words, 8)))));
            }
            "clip" => {
                let context = self.context(words[1]);
                let (block, fluid) = (clip_block(words[2]), clip_fluid(words[3]));
                let clip_context =
                    ClipContext { from: point(&words, 4), to: point(&words, 7), block, fluid, collision: &context };
                out.push(format!("{label} {}", hit_text(&clip(&view, &clip_context))));
            }
            "walk" => {
                let limit: usize = words[13].parse().expect("the visit limit is a number");
                let mut visits = String::new();
                let mut count = 0;
                let done = blocks_intersected_between(point(&words, 1), point(&words, 4), &area(&words, 7), &mut |pos, iteration, _| {
                    visits.push_str(&format!(" {},{},{}@{iteration}", pos[0], pos[1], pos[2]));
                    count += 1;
                    count < limit
                }, &mut Vec::new());
                out.push(format!("{label} {done}{visits}"));
            }
            "along" => {
                let parts: Vec<Aabb> = (10..words.len()).step_by(6).filter(|index| index + 5 < words.len()).map(|index| area(&words, index)).collect();
                out.push(format!("{label} {}", collided_along_vector(&area(&words, 1), point(&words, 7), parts)));
            }
            "shape" => out.push(format!("{label} {}", describe(&shape(words[1])))),
            "join" => {
                let (first, second, op) = (shape(words[1]), shape(words[2]), op(words[3]));
                out.push(format!("{label} raw {}", describe(&join_unoptimized(&first, &second, op))));
                out.push(format!("{label} optimized {}", describe(&join(&first, &second, op))));
            }
            "nonempty" => out.push(format!("{label} {}", join_is_not_empty(&shape(words[1]), &shape(words[2]), op(words[3])))),
            "collideshape" => {
                let distance = shape(words[1]).collide(axis(words[2]), &area(&words, 3), number(words[9]));
                out.push(format!("{label} {}", hex(distance)));
            }
            "clipshape" => {
                let hit = shape(words[1]).clip(point(&words, 2), point(&words, 5), pos(&words, 8));
                let text = hit.map_or("none".to_owned(), |hit| format!("{} {} {}", vec(hit.location), direction_name(hit.direction), hit.inside));
                out.push(format!("{label} {text}"));
            }
            "closest" => {
                let closest = shape(words[1]).closest_point_to(point(&words, 2));
                out.push(format!("{label} {}", closest.map_or("none".to_owned(), vec)));
            }
            "offset" => out.push(format!("{label} {}", vec(offset(parse_state(words[1]), pos(&words, 2))))),
            "shapes" => {
                let context = self.context(words[1]);
                let at = pos(&words, 2);
                let state = self.layout.get(at);
                for (name, shape) in shapes(state, view, at, &context) {
                    out.push(format!("{label} {name} {}", describe(&shape)));
                }
            }
            "allstates" => {
                let context = self.context(words[1]);
                let at = pos(&words, 2);
                for id in 0..BlockState::count() {
                    let state = BlockState::from_id(id as u16).expect("a state id");
                    self.layout.set(at, state);
                    let view = View(&self.layout);
                    let text: String = shapes(state, view, at, &context).iter().map(|(_, shape)| describe(shape)).collect();
                    out.push(format!("{label} {id} {}", calcite_java::string_hash(&text)));
                }
                self.layout.set(at, BlockState::AIR);
            }
            other => panic!("unknown command {other}"),
        }
    }
}

fn clip_block(name: &str) -> ClipBlock {
    match name {
        "collider" => ClipBlock::Collider,
        "outline" => ClipBlock::Outline,
        "visual" => ClipBlock::Visual,
        other => panic!("unknown clip block {other}"),
    }
}

fn clip_fluid(name: &str) -> ClipFluid {
    match name {
        "none" => ClipFluid::None,
        "source_only" => ClipFluid::SourceOnly,
        "any" => ClipFluid::Any,
        "water" => ClipFluid::Water,
        other => panic!("unknown clip fluid {other}"),
    }
}

fn shapes(state: BlockState, view: View, at: [i32; 3], context: &CollisionContext) -> [(&'static str, VoxelShape); 5] {
    [
        ("collision", collision_shape(state, &view, at, context)),
        ("outline", outline_shape(state, &view, at, context)),
        ("visual", visual_shape(state, &view, at, context)),
        ("interaction", interaction_shape(state)),
        ("plain", block_collision_shape(state, &view, at)),
    ]
}
