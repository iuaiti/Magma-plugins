use calcite_data::{damage_types, entity_type_id};
use calcite_parity::{compare_lines, run_java};
use calcite_protocol::play::EntityValue;
use calcite_random::{LegacyRandom, RandomSource};

use super::flight::{Airspace, Candidate, Party, Struck, aim, with_source_movement};
use super::{Impact, Throwable, burst, hatchlings, impacts, shoot, state, tick};
use crate::game::entities::data::NO_GRAVITY;
use crate::game::entities::mob::CHICKEN_VARIANTS;
use crate::game::entities::arrow::{self, Flight};
use crate::game::entities::tick::Effect;
use crate::game::entities::orb::orb_value;
use crate::game::entities::{Behavior, Entities, Entity, awarded, create_entity, unstick_orb};
use crate::physics::Aabb;
use crate::world::Level;
use crate::world::shell::{Shell, number, script_lines, vector};

const MANIFEST_DIR: &str = env!("CARGO_MANIFEST_DIR");
const SCRIPT: &str = include_str!("../../../../tests/projectiles.txt");
const MARKER: &str = "minecraft:marker";
const EXPERIENCE_ORB: &str = "minecraft:experience_orb";

type Scenario = (String, Shell, Vec<Aabb>, Option<Entity>, i32);

struct Space<'a> {
    level: &'a Level,
    targets: &'a [Aabb],
}

impl Airspace for Space<'_> {
    type Target = usize;

    fn level(&self) -> &Level {
        self.level
    }

    fn candidates(&self, area: &Aabb) -> Vec<Candidate<usize>> {
        let kind = entity_type_id(MARKER).expect("vanilla has markers");
        self.targets
            .iter()
            .enumerate()
            .filter(|(_, target)| target.intersects(area))
            .map(|(index, target)| Candidate { struck: Struck { target: index, kind }, area: *target, position: [target.center()[0], target.min[1], target.center()[2]], root: index, no_physics: false })
            .collect()
    }
}

fn bits(vector: [f64; 3]) -> String {
    vector.map(|axis| (axis.to_bits() as i64).to_string()).join(",")
}

fn report(name: &str, tick: i32, entity: &Entity) -> String {
    let [y_rot, x_rot] = entity.body.rotation;
    format!(
        "{name} tick {tick} pos={} delta={} rot={},{} water={} removed={}",
        bits(entity.body.position),
        bits(entity.body.delta),
        y_rot.to_bits() as i32,
        x_rot.to_bits() as i32,
        entity.in_water(),
        entity.removed
    )
}

fn projectile(throwable: Throwable, words: &[&str]) -> Entity {
    let kind = entity_type_id(throwable.name()).expect("vanilla has this projectile");
    let mut entity = create_entity(kind, 1).expect("projectiles can be created");
    entity.body.position = vector(words, 1);
    entity.random = LegacyRandom::new(number(words, 4));
    entity
}

fn tick_arrow(entity: &mut Entity, level: &Level, targets: &[Aabb], label: &str, out: &mut Vec<String>) {
    let mut effects = Vec::new();
    match arrow::tick(entity, &Space { level, targets }, None, &[], &mut effects) {
        Flight::Lodged => {}
        Flight::Flew => arrow::finish_tick(entity, level, &mut effects),
        Flight::Portal(..) => {}
        Flight::Struck(hits, _) => out.push(format!("{label} arrow strikes {}", hits[0].struck.target)),
    }
    if effects.iter().any(|effect| matches!(effect, Effect::Discard)) {
        entity.removed = true;
    }
}

fn tick_once(entity: &mut Entity, level: &Level, targets: &[Aabb], label: &str, out: &mut Vec<String>) {
    entity.tick_count += 1;
    if matches!(entity.behavior, Behavior::Arrow(_)) {
        tick_arrow(entity, level, targets, label, out);
        return;
    }
    let owner = state(entity).owner_id.map(|index| Party { root: index as usize, areas: vec![targets[index as usize]] });
    let mut effects = Vec::new();
    let landing = tick(entity, &Space { level, targets }, owner.as_ref(), &mut effects);
    let Some(landing) = landing else {
        return;
    };
    let mut hatched = Vec::new();
    for impact in impacts(entity, &landing, false) {
        match impact {
            Impact::Strike { target, damage_type, amount } => {
                out.push(format!("{label} hurt {target} {} {}", damage_types()[damage_type].name, amount.to_bits() as i32));
            }
            Impact::Hatch(hatch) => {
                let mut ids = 1;
                for chick in hatchlings(level, &hatch, || {
                    ids += 1;
                    ids
                }) {
                    let variant = CHICKEN_VARIANTS.variant(&chick.data).unwrap_or("none");
                    let [y_rot, _] = chick.body.rotation;
                    let baby = chick.size().height < chick.definition().height;
                    hatched.push(format!("{label} chick {} y_rot={} baby={baby} variant={variant}", bits(chick.body.position), y_rot.to_bits() as i32));
                }
            }
            Impact::Event(event) => out.push(format!("{label} entity_event {event}")),
            Impact::LevelEvent { event, pos: [x, y, z], data } => out.push(format!("{label} event {event} {x},{y},{z}={data}")),
            Impact::Experience { at, toward, mut amount } => {
                let kind = entity_type_id(EXPERIENCE_ORB).expect("vanilla has experience orbs");
                while amount > 0 {
                    let value = orb_value(amount);
                    amount -= value;
                    let mut orb = awarded(0, kind, at, toward, value);
                    unstick_orb(&mut orb, level, &Entities::default());
                    hatched.push(format!("{label} orb {} value={value}", bits(orb.body.position)));
                }
            }
            Impact::Splash(..) | Impact::Breath(..) | Impact::Wither(_) | Impact::SkullBlast | Impact::Sound(..) => {}
            Impact::Burst(center) => out.push(format!("{label} burst {} radius={} TRIGGER", bits(center), burst(entity.kind).radius.to_bits() as i32)),
            Impact::TeleportOwner(to) => {
                if let Some(owner) = state(entity).owner_id {
                    out.push(format!("{label} teleport {owner} {}", bits(to)));
                }
            }
            Impact::Scorch { target, amount, burn_ticks } => out.push(format!("{label} scorch {target} {} burn={burn_ticks}", amount.to_bits() as i32)),
            Impact::Kindle([x, y, z]) => out.push(format!("{label} kindle {x},{y},{z}")),
            Impact::Fireblast => out.push(format!("{label} fireblast")),
            Impact::Land => {}
            Impact::Discard => entity.removed = true,
        }
    }
    out.extend(hatched);
}

fn run_script(script: &str) -> Vec<String> {
    let mut out = Vec::new();
    let mut current: Option<Scenario> = None;
    for words in script_lines(script) {
        if words[0] == "scenario" {
            current = Some((words[1].to_owned(), Shell::new(words[2]), Vec::new(), None, 0));
            continue;
        }
        let (name, shell, targets, flying, ticks) = current.as_mut().expect("commands follow a scenario");
        if shell.setup(&words) {
            continue;
        }
        match words[0] {
            "border" => {
                shell.level.border.set_center(number(&words, 1), number(&words, 2));
                shell.level.border.set_size(number(&words, 3));
            }
            "target" => targets.push(Aabb::new(vector(&words, 1), vector(&words, 4))),
            "snowball" => *flying = Some(projectile(Throwable::Snowball, &words)),
            "egg" => *flying = Some(projectile(Throwable::Egg, &words)),
            "pearl" => *flying = Some(projectile(Throwable::EnderPearl, &words)),
            "bottle" => *flying = Some(projectile(Throwable::ExperienceBottle, &words)),
            "splash" => *flying = Some(projectile(Throwable::SplashPotion, &words)),
            "lingering" => *flying = Some(projectile(Throwable::LingeringPotion, &words)),
            "wind" => *flying = Some(projectile(Throwable::WindCharge, &words)),
            "arrow" => {
                let kind = entity_type_id("minecraft:arrow").expect("vanilla has arrows");
                let mut entity = create_entity(kind, 1).expect("arrows can be created");
                entity.body.position = vector(&words, 1);
                entity.random = LegacyRandom::new(number(&words, 4));
                *flying = Some(entity);
            }
            "acceleration" => state(flying.as_mut().expect("a projectile flies")).acceleration = number(&words, 1),
            "owner" => {
                let entity = flying.as_mut().expect("a projectile flies");
                state(entity).owner_id = Some(number(&words, 1));
            }
            "shoot" => {
                let entity = flying.as_mut().expect("a projectile flies");
                let direction = aim(number(&words, 1), number(&words, 2), 0.0);
                shoot(entity, direction, number(&words, 3), number(&words, 4));
                entity.body.delta = with_source_movement(entity.body.delta, [0.0; 3], false);
                out.push(report(&format!("{name} shot"), 0, entity));
            }
            "motion" => flying.as_mut().expect("a projectile flies").body.delta = vector(&words, 1),
            "nogravity" => {
                let entity = flying.as_mut().expect("a projectile flies");
                entity.data.set(NO_GRAVITY, EntityValue::Bool(true));
            }
            "tick" => {
                let entity = flying.as_mut().expect("a projectile flies");
                for _ in 0..number::<i32>(&words, 1) {
                    if entity.removed {
                        break;
                    }
                    *ticks += 1;
                    let label = format!("{name} tick {ticks}");
                    tick_once(entity, &shell.level, targets, &label, &mut out);
                    out.push(report(name, *ticks, entity));
                }
            }
            "end" => {
                let entity = flying.as_mut().expect("a projectile flies");
                out.push(format!("{name} end random={}", entity.random.next_long()));
            }
            other => panic!("unknown projectile script command {other}"),
        }
    }
    out
}

#[test]
fn projectiles_match_vanilla() {
    let vanilla = run_java(MANIFEST_DIR, "tests/ProjectileParity.java", &[], SCRIPT.as_bytes());
    let ours = run_script(SCRIPT);
    compare_lines(&vanilla, &ours);
}
