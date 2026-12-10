mod attached;
mod building;
mod chests;
mod facing;
mod growing;
mod natural;
mod plants;
mod redstone;

use calcite_data::{Block, BlockState, Direction, PlaceRule};
use calcite_physics::{BoxShape, CollisionContext, collision_shape};
use calcite_worldgen::feature::shape::{connections_from_neighbours, fire_state, potent_sulfur_state};

use super::super::Level;
use super::super::blocks::{Pos, UPDATE_CLIENTS};
use calcite_items::{ItemStack, Value};
use crate::physics::Aabb;
use super::rules::candles;
use super::scaffolding::scaffolding_state;
use super::sign_placement::{ceiling_hanging_sign, standing_sign, wall_hanging_sign, wall_sign};
use super::{NotPorted, PlaceContext, with, with_bool};

pub use chests::{chest_from_copper_block, copper_weather_state};
pub use growing::roll_for_placement;
pub use plants::{has_vacant_face, segment_property, solidified_powder, upper_half};

const WATERLOGGED: &str = "waterlogged";
const FACING: &str = "facing";
const HALF: &str = "half";
const CANDLES: &str = "candles";
const BLOCK_STATE: &str = "minecraft:block_state";
const FULL_FLUID: u8 = 8;

pub fn update_block_state_from_item(level: &mut Level, pos: Pos, state: BlockState, stack: &ItemStack) -> BlockState {
    let Some(Value::Map(entries)) = stack.component(BLOCK_STATE) else {
        return state;
    };
    let modified = entries.iter().fold(state, |state, entry| match entry {
        (Value::String(name), Value::String(value)) => state.with_named(name, value).unwrap_or(state),
        _ => state,
    });
    if modified != state {
        level.set_block(pos, modified, UPDATE_CLIENTS);
    }
    modified
}

pub fn unobstructed(level: &Level, state: BlockState, pos: Pos, obstacles: &[Aabb], context: &CollisionContext) -> bool {
    let shape = collision_shape(state, level, pos, context);
    if shape.is_empty() {
        return true;
    }
    let placed = shape.moved_to_block(pos);
    let bounds = placed.bounds();
    !obstacles.iter().any(|entity| entity.intersects(&bounds) && BoxShape::new(*entity).overlaps(&placed))
}

pub fn state_for_placement(level: &Level, block: Block, context: &PlaceContext) -> Result<Option<BlockState>, NotPorted> {
    let pos = context.pos();
    let default = block.default_state();
    let state = match block.place_rule() {
        PlaceRule::Plain => default,
        PlaceRule::Slab => building::slab(level, block, context),
        PlaceRule::Stairs => {
            let half = if building::bottom_half(context) { "bottom" } else { "top" };
            let state = with(with(default, FACING, context.horizontal_direction().name()), HALF, half);
            connections_from_neighbours(level, waterlogged(level, state, pos), pos)
        }
        PlaceRule::Pillar => with(default, "axis", axis_name(context.face())),
        PlaceRule::PillarWaterlogged => waterlogged(level, with(default, "axis", axis_name(context.face())), pos),
        PlaceRule::ClickedFace => with(default, FACING, context.face().name()),
        PlaceRule::Fence | PlaceRule::Wall | PlaceRule::Bars => connections_from_neighbours(level, waterlogged(level, default, pos), pos),
        PlaceRule::Door => return building::door(level, default, context),
        PlaceRule::TrapDoor => waterlogged(level, building::trapdoor(level, default, context), pos),
        PlaceRule::FenceGate => building::fence_gate(level, default, context),
        PlaceRule::FaceAttached => return attached::face_attached(level, default, context),
        PlaceRule::WallTorch => return attached::wall_torch(level, default, context),
        PlaceRule::CoralWallFan => return attached::coral_wall_fan(level, default, context),
        PlaceRule::Ladder => return attached::ladder(level, default, context),
        PlaceRule::Cocoa => return attached::cocoa(level, default, context),
        PlaceRule::Lantern => return attached::lantern(level, default, context),
        PlaceRule::Skull => attached::skull(level, default, context),
        PlaceRule::WallSkull => return attached::wall_skull(level, default, context),
        PlaceRule::Banner => attached::banner(default, context),
        PlaceRule::Bell => return attached::bell(level, default, context),
        PlaceRule::SnowLayer => building::snow_layer(level, block, context),
        PlaceRule::Snowy => with_bool(default, "snowy", level.block(Direction::Up.relative(pos)).in_snow()),
        PlaceRule::Bed => return building::bed(level, default, context),
        PlaceRule::Candle => {
            let clicked = level.block(pos);
            if clicked.block() == block {
                with(clicked, CANDLES, &(candles(clicked) + 1).to_string())
            } else {
                waterlogged(level, default, pos)
            }
        }
        PlaceRule::StandingSign => standing_sign(level, default, context),
        PlaceRule::WallSign => return wall_sign(level, default, context),
        PlaceRule::CeilingHangingSign => ceiling_hanging_sign(level, default, context),
        PlaceRule::WallHangingSign => return wall_hanging_sign(level, default, context),
        PlaceRule::Fire => fire_state(level, pos),
        PlaceRule::Chest => chests::chest(level, default, context),
        PlaceRule::Jukebox => level.playlist_mode_updated(default, pos),
        PlaceRule::CopperChest => chests::copper_chest(level, default, context),
        PlaceRule::DoublePlant => return plants::double_plant(level, default, context),
        PlaceRule::SmallDripleaf => return plants::small_dripleaf(level, default, context),
        PlaceRule::TallSeagrass => return plants::tall_seagrass(level, default, context),
        PlaceRule::Segmented => plants::segmented(level, default, context),
        PlaceRule::SeaPickle => plants::sea_pickle(level, default, context),
        PlaceRule::TurtleEgg => plants::stacked(level, default, context, "eggs"),
        PlaceRule::Seagrass => return Ok(full_water(level, pos).then_some(default)),
        PlaceRule::Propagule => plants::propagule(level, default, context),
        PlaceRule::BigDripleaf => plants::big_dripleaf(level, default, context),
        PlaceRule::Bamboo => return Ok(plants::bamboo(level, default, context)),
        PlaceRule::Vine => return Ok(plants::vine(level, default, context)),
        PlaceRule::Multiface => return Ok(plants::multiface(level, default, context)),
        PlaceRule::ConcretePowder => plants::concrete_powder(level, default, context),
        PlaceRule::Farmland => plants::farmland(level, default, context)?,
        PlaceRule::Leaves => plants::leaves(level, default, context),
        PlaceRule::Wire => redstone::wire(level, default, context),
        PlaceRule::Diode => redstone::diode(default, context),
        PlaceRule::Repeater => redstone::repeater(level, default, context),
        PlaceRule::Tripwire => redstone::tripwire(level, default, context),
        PlaceRule::Scaffolding => scaffolding_state(level, default, context),
        PlaceRule::Speleothem => return Ok(natural::speleothem(level, default, context)),
        PlaceRule::Icicle => return Ok(natural::icicle(level, default, context)),
        PlaceRule::ChorusPlant => natural::chorus_plant(level, context),
        PlaceRule::PaleMossCarpet => natural::pale_moss_carpet(level, default, context),
        PlaceRule::DirtPath => natural::dirt_path(level, default, context)?,
        PlaceRule::GrowingPlant => growing::growing_plant(level, default, context),
        PlaceRule::Kelp => return Ok(growing::kelp(level, default, context)),
        PlaceRule::Coral => default,
        PlaceRule::PotentSulfur => potent_sulfur_state(level, default, pos).0,
        PlaceRule::CreakingHeart => level.creaking_heart_state(with(default, "axis", axis_name(context.face())), pos),
        rule => facing::state(level, rule, default, context)?,
    };
    Ok(Some(state))
}

pub(super) fn waterlogged(level: &Level, state: BlockState, pos: Pos) -> BlockState {
    with_bool(state, WATERLOGGED, level.block(pos).fluid().is_water_source())
}

pub(super) fn full_water(level: &Level, pos: Pos) -> bool {
    let fluid = level.block(pos).fluid();
    fluid.is_water() && fluid.amount() == FULL_FLUID
}

pub(super) fn axis_name(direction: Direction) -> &'static str {
    ["x", "y", "z"][direction.axis()]
}
