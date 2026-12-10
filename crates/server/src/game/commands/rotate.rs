use super::super::entities::Behavior;
use super::super::{Game, Listener};
use super::super::play::Relatives;
use super::super::text::Text;
use super::arguments::{anchor, entity, position};
use super::message::CommandError;
use super::source::Anchor;
use super::teleport::{Look, look_at};
use super::{Ctx, Executor, Target, View};

const TARGET: &str = "target";
const ROTATION: &str = "rotation";
const FACING_LOCATION: &str = "facingLocation";
const FACING_ENTITY: &str = "facingEntity";
const FACING_ANCHOR: &str = "facingAnchor";

pub const EXECUTORS: &[(&str, Executor)] = &[
    ("rotate target rotation", rotate),
    ("rotate target facing facingLocation", facing_location),
    ("rotate target facing entity facingEntity", facing_entity),
    ("rotate target facing entity facingEntity facingAnchor", facing_entity),
];

fn rotate(game: &mut Game, context: &Ctx) -> Result<i32, CommandError> {
    let target = game.get_entity(entity(context, TARGET), &context.source)?;
    let rotation = position(context, ROTATION);
    let [y_rot, x_rot] = rotation.rotation(&context.source);
    let [x_relative, y_relative, _] = rotation.relative_axes();
    let Some([current_y_rot, current_x_rot]) = game.view(target).map(View::rotation) else {
        return Ok(success(game, context, target));
    };
    let y_rot = if y_relative { y_rot - current_y_rot } else { y_rot };
    let x_rot = if x_relative { x_rot - current_x_rot } else { x_rot };
    let relatives = Relatives::rotation(y_relative, x_relative);
    match target {
        Target::Player(id) => {
            if let Some(peer) = game.peers.get_mut(&id)
                && let Listener::Play(player) = &mut peer.listener
            {
                player.force_set_rotation(&peer.commands, [y_rot, x_rot], relatives);
            }
        }
        Target::Entity(level, id) => {
            if let Some(entity) = game.entities[level].member_or_limb_mut(id) {
                entity.body.force_rotation([y_rot, x_rot], relatives);
                if let Behavior::Mob(mob) = &mut entity.behavior {
                    mob.living.look_overridden = true;
                }
            }
        }
    }
    Ok(success(game, context, target))
}

fn facing_location(game: &mut Game, context: &Ctx) -> Result<i32, CommandError> {
    let target = game.get_entity(entity(context, TARGET), &context.source)?;
    let look = Look::Position(position(context, FACING_LOCATION).position(&context.source));
    look_at(game, target, context.source.anchor == Anchor::Eyes, &look);
    Ok(success(game, context, target))
}

fn facing_entity(game: &mut Game, context: &Ctx) -> Result<i32, CommandError> {
    let target = game.get_entity(entity(context, TARGET), &context.source)?;
    let facing = game.get_entity(entity(context, FACING_ENTITY), &context.source)?;
    let to = context.argument(FACING_ANCHOR).map_or(Anchor::Feet, |_| anchor(context, FACING_ANCHOR));
    look_at(game, target, context.source.anchor == Anchor::Eyes, &Look::Entity(facing, to));
    Ok(success(game, context, target))
}

fn success(game: &Game, context: &Ctx, target: Target) -> i32 {
    let name = game.display_name_of(target);
    game.send_success(&context.source, || Text::translatable("commands.rotate.success", vec![name]).into_tag(), true);
    1
}
