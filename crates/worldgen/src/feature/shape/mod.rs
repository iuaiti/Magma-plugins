mod attached;
mod classes;
mod connect;
mod coral;
mod fire;
mod geyser;
mod growth;
mod mechanisms;
mod plants;
pub mod portal;
mod speleothem;
pub mod wire;

use std::sync::LazyLock;

use calcite_data::{Block, BlockState, Direction};

use crate::feature::blocks::{block, flag, property, with_flag};
use crate::feature::level::LevelReader;
use crate::feature::survive::can_survive;
use crate::feature::traits::{FluidKind, fluid};
use crate::tags::{BlockTag, fluid_tag};

pub use classes::{ShapeClass, shape_classes};
pub use connect::{chest_can_connect_to, chest_connection, connections_from_neighbours};
pub use coral::coral_has_water;
pub use fire::fire_state;
pub use geyser::potent_sulfur_state;
pub use plants::{has_vine_faces, vine_state};
pub use mechanisms::{alternate_signal, bubble_column_can_occupy, bubble_column_survives, concrete_powder_shape, note_instrument, tripwire_connects};
pub use speleothem::{placement_state as speleothem_placement, survives as speleothem_survives};

const BRUSHABLE_DELAY: i32 = 2;
const BUBBLE_COLUMN_DELAY: i32 = 20;

pub const UPDATE_SHAPE_ORDER: [Direction; 6] = [Direction::West, Direction::East, Direction::North, Direction::South, Direction::Down, Direction::Up];

static SNOW: LazyLock<BlockTag> = LazyLock::new(|| BlockTag::load("minecraft:snow"));
static BUBBLE_DRAG_DOWN: LazyLock<BlockTag> = LazyLock::new(|| BlockTag::load("minecraft:enables_bubble_column_drag_down"));
static BUBBLE_PUSH_UP: LazyLock<BlockTag> = LazyLock::new(|| BlockTag::load("minecraft:enables_bubble_column_push_up"));
static FIRE: LazyLock<Block> = LazyLock::new(|| block("minecraft:fire"));
static HAY: LazyLock<Block> = LazyLock::new(|| block("minecraft:hay_block"));
static JUKEBOX_CONTAINERS: LazyLock<BlockTag> = LazyLock::new(|| BlockTag::load("minecraft:jukebox_containers"));

pub trait ShapeLevel: LevelReader {
    fn schedule_block_tick(&mut self, position: [i32; 3], block: Block, delay: i32);
    fn schedule_fluid_tick(&mut self, position: [i32; 3], fluid: FluidKind);
    fn has_block_tick(&self, position: [i32; 3], block: Block) -> bool;
    fn reset_geyser_countdown(&mut self, position: [i32; 3]);
    fn next_int(&mut self, bound: i32) -> i32;
    fn control_input_signal(&self, position: [i32; 3], direction: Direction, only_diodes: bool) -> i32;
    fn release_bees(&mut self, position: [i32; 3]);
    fn jukebox_playlist_mode(&mut self, position: [i32; 3]) -> bool;
}

pub fn holds_jukebox_playlist(above: BlockState, container: bool) -> bool {
    container
        && JUKEBOX_CONTAINERS.contains(above.block())
        && (!shape_classes(above.block()).contains(&ShapeClass::Chest) || property(above, "type") == Some("single"))
}

pub fn is_smoke_source(state: BlockState) -> bool {
    state.block() == *HAY
}

pub fn update_shape<L: ShapeLevel + ?Sized>(
    level: &mut L,
    state: BlockState,
    position: [i32; 3],
    direction: Direction,
    neighbor: BlockState,
) -> BlockState {
    let update = Update { position, direction, neighbor };
    update.run(level, shape_classes(state.block()), state)
}

struct Update {
    position: [i32; 3],
    direction: Direction,
    neighbor: BlockState,
}

impl Update {
    fn run<L: ShapeLevel + ?Sized>(&self, level: &mut L, chain: &[ShapeClass], state: BlockState) -> BlockState {
        let Some((&class, rest)) = chain.split_first() else {
            return state;
        };
        let position = self.position;
        let direction = self.direction;
        let neighbor = self.neighbor;
        let finished = match class {
            ShapeClass::Waterlogged => {
                self.waterlogged_tick(level, state);
                None
            }
            ShapeClass::Snowy if direction == Direction::Up => Some(with_flag(state, "snowy", SNOW.contains(neighbor.block()))),
            ShapeClass::Snowy => None,
            ShapeClass::Liquid => {
                self.liquid(level, state);
                None
            }
            ShapeClass::Falling => {
                level.schedule_block_tick(position, state.block(), state.block().fall_delay().expect("a falling block has a delay"));
                None
            }
            ShapeClass::Brushable => {
                level.schedule_block_tick(position, state.block(), BRUSHABLE_DELAY);
                None
            }
            ShapeClass::CreakingHeart => {
                level.schedule_block_tick(position, state.block(), 1);
                None
            }
            ShapeClass::Campfire => {
                self.waterlogged_tick(level, state);
                (direction == Direction::Down).then(|| with_flag(state, "signal_fire", is_smoke_source(neighbor)))
            }
            ShapeClass::Beehive => {
                if level.block(direction.relative(position)).block() == *FIRE {
                    level.release_bees(position);
                }
                None
            }
            ShapeClass::Jukebox => Some(with_flag(state, "playlist_mode", level.jukebox_playlist_mode(position))),
            ShapeClass::Path => {
                if direction == Direction::Up && neighbor.is_solid() && !neighbor.is_fence_gate() {
                    level.schedule_block_tick(position, state.block(), 1);
                }
                None
            }
            ShapeClass::Stairs | ShapeClass::Fence | ShapeClass::IronBars | ShapeClass::Wall | ShapeClass::Chest => {
                self.waterlogged_tick(level, state);
                connect::update_shape(level, class, state, position, direction, neighbor)
            }
            ShapeClass::Door
            | ShapeClass::Bed
            | ShapeClass::StandsOnBelow
            | ShapeClass::WallTorch
            | ShapeClass::HangsOnWall
            | ShapeClass::Ladder
            | ShapeClass::FaceAttached
            | ShapeClass::FenceGate
            | ShapeClass::CeilingHangingSign
            | ShapeClass::WallHangingSign
            | ShapeClass::Lantern
            | ShapeClass::Amethyst
            | ShapeClass::Bell
            | ShapeClass::PistonHead => attached::update_shape(self, level, class, state),
            ShapeClass::PotentSulfur => Some(geyser::update_shape(level, state, position)),
            ShapeClass::Speleothem => {
                self.waterlogged_tick(level, state);
                Some(speleothem::update_shape(level, state, position, direction))
            }
            ShapeClass::Seagrass => {
                let result = self.run(level, rest, state);
                if !result.is_air() {
                    level.schedule_fluid_tick(position, FluidKind::Water);
                }
                Some(result)
            }
            ShapeClass::AttachedStem
            | ShapeClass::BambooSapling
            | ShapeClass::PlantHead
            | ShapeClass::PlantBody
            | ShapeClass::ChorusPlant
            | ShapeClass::ChorusFlower
            | ShapeClass::Frogspawn
            | ShapeClass::BigDripleaf
            | ShapeClass::PitcherCrop => growth::update_shape(self, level, class, state),
            ShapeClass::PressurePlate
            | ShapeClass::Comparator
            | ShapeClass::Repeater
            | ShapeClass::Observer
            | ShapeClass::Scaffolding
            | ShapeClass::BubbleColumn
            | ShapeClass::ConcretePowder
            | ShapeClass::NoteBlock
            | ShapeClass::Tripwire => mechanisms::update_shape(self, level, class, state),
            ShapeClass::Coral
            | ShapeClass::LivingCoralPlant
            | ShapeClass::LivingCoralWallFan
            | ShapeClass::CoralPlant
            | ShapeClass::CoralWallFan => coral::update_shape(self, level, class, state),
            ShapeClass::Fire => Some(fire::fire_shape(level, state, self.survives(level, state), position)),
            ShapeClass::SoulFire => Some(if self.survives(level, state) { state.block().default_state() } else { BlockState::AIR }),
            ShapeClass::CopperChest => {
                let shaped = self.run(level, rest, state);
                Some(connect::copper_chest_shape(shaped, direction, neighbor))
            }
            ShapeClass::RedstoneWire => Some(wire::update_shape(level, state, position, direction, neighbor)),
            ShapeClass::NetherPortal => portal::update_shape(self, level, state),
            _ => plants::update_shape(self, level, class, state),
        };
        finished.unwrap_or_else(|| self.run(level, rest, state))
    }

    fn survives<L: LevelReader + ?Sized>(&self, level: &L, state: BlockState) -> bool {
        can_survive(state, level, self.position)
    }

    fn waterlogged_tick<L: ShapeLevel + ?Sized>(&self, level: &mut L, state: BlockState) {
        if flag(state, "waterlogged") {
            level.schedule_fluid_tick(self.position, FluidKind::Water);
        }
    }

    fn liquid<L: ShapeLevel + ?Sized>(&self, level: &mut L, state: BlockState) {
        let own = fluid(state);
        if own.is_source() || fluid(self.neighbor).is_source() {
            level.schedule_fluid_tick(self.position, own.kind);
        }
        let occupiable =
            fluid_tag("minecraft:bubble_column_can_occupy").contains(&(own.kind as u32)) && own.is_source() && own.amount == 8;
        let bubbles = BUBBLE_DRAG_DOWN.contains(self.neighbor.block()) || BUBBLE_PUSH_UP.contains(self.neighbor.block());
        if self.direction == Direction::Down && occupiable && bubbles {
            level.schedule_block_tick(self.position, state.block(), BUBBLE_COLUMN_DELAY);
        }
    }
}
