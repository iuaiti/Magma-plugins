use calcite_ai::{MoveControl, PlayerGlimpse};
use calcite_data::{BlockState, FluidType};
use calcite_data::attribute_ids::{FOLLOW_RANGE, STEP_HEIGHT};
use calcite_physics::BlockEntityShape;
use calcite_pathfinding::{
    Aabb, MobBody as PathBody, NavigationKind, NavigationLevel, NavigationMob, PathNavigation, PathType, PathWorld,
    Path, PathfinderMob, PathfindingMalus,
};
use calcite_random::{LegacyRandom, RandomSource};

use super::MobState;
use super::living::Living;
use crate::game::entities::Entities;
use crate::game::entities::entity::Entity;
use crate::game::entities::leash::Leash;
use crate::game::entities::wetness::Wetness;
use crate::game::play::body::Body;
use crate::physics::Dimensions;
use crate::world::{ChunkState, World};

pub const IDLE_FALL_DISTANCE: i32 = 3;
const SACRIFICED_HEALTH: f32 = 0.33;
const HARD: i32 = 3;
const SACRIFICE_PER_DIFFICULTY: i32 = 4;
const CREEPER: &str = "minecraft:creeper";

pub struct Fall {
    pub kind: usize,
    pub targeting: bool,
    pub health: f32,
    pub max_health: f32,
    pub difficulty: u8,
}

pub fn stop_in_place(path: &mut PathNavigation, living: &mut Living, delta: &mut [f64; 3], leash: Option<&mut Leash>) {
    path.stop();
    living.xxa = 0.0;
    living.yya = 0.0;
    living.speed = 0.0;
    living.zza = 0.0;
    *delta = [0.0; 3];
    if let Some(leash) = leash {
        leash.angular_momentum = 0.0;
    }
}

pub fn stop_entity_in_place(entity: &mut Entity) {
    let Entity { behavior, body, leash, .. } = entity;
    let mob = super::mob_mut(behavior);
    stop_in_place(&mut mob.navigation.path, &mut mob.living, &mut body.delta, leash.as_mut());
}

fn comfortable_fall_distance(allowed_damage: f32) -> i32 {
    (allowed_damage + 3.0).floor() as i32
}

pub fn max_fall_distance(fall: &Fall) -> i32 {
    if !fall.targeting {
        return comfortable_fall_distance(0.0);
    }
    if calcite_data::entity_types()[fall.kind].name == CREEPER {
        return comfortable_fall_distance(fall.health - 1.0);
    }
    let sacrifice = (fall.health - fall.max_health * SACRIFICED_HEALTH) as i32 - (HARD - i32::from(fall.difficulty)) * SACRIFICE_PER_DIFFICULTY;
    comfortable_fall_distance(sacrifice.max(0) as f32)
}

#[repr(C)]
pub struct Navigation {
    pub stands_on_lava: bool,
    pub restored_water_malus: Option<f32>,
    pub path: PathNavigation,
    pub created: Option<Path>,
    pub malus: PathfindingMalus,
}

#[derive(Clone, Copy)]
pub struct WaterHooks {
    pub lifted: bool,
    pub restored: f32,
}

pub fn water_hooks(restored: Option<f32>, on_fire: bool, soaking: &Soaking) -> Option<WaterHooks> {
    restored.map(|restored| WaterHooks { lifted: on_fire || soaking.in_water, restored })
}

impl Navigation {
    pub fn ground(living: &Living) -> Navigation {
        Navigation::of(NavigationKind::Ground, living)
    }

    pub fn wall_climber(living: &Living) -> Navigation {
        Navigation::of(NavigationKind::WallClimber, living)
    }

    pub fn of(kind: NavigationKind, living: &Living) -> Navigation {
        Navigation::with_range(kind, follow_range(living))
    }

    pub fn lent() -> Navigation {
        Navigation::with_range(NavigationKind::Ground, 0.0)
    }

    fn with_range(kind: NavigationKind, follow_range: f64) -> Navigation {
        Navigation {
            path: PathNavigation::new(kind, follow_range),
            malus: PathfindingMalus::default(),
            created: None,
            restored_water_malus: None,
            stands_on_lava: false,
        }
    }
}

pub struct Footing {
    pub size: Dimensions,
    pub passenger: bool,
    pub soaking: Soaking,
    pub walks_on_powder_snow: bool,
    pub on_fire: bool,
    pub max_fall_distance: i32,
}

pub fn footing(entity: &Entity, mob: &MobState, around: (&Entities, &[PlayerGlimpse]), difficulty: u8) -> Footing {
    let fall = Fall {
        kind: entity.kind,
        targeting: super::hostility::checked_target(entity, around, difficulty).is_some(),
        health: super::living::health(&entity.data),
        max_health: mob.living.max_health(),
        difficulty,
    };
    Footing {
        size: entity.size(),
        passenger: entity.vehicle.is_some(),
        soaking: Soaking::of(&entity.wetness),
        walks_on_powder_snow: entity.collider().walks_on_powder_snow,
        on_fire: entity.on_fire(),
        max_fall_distance: max_fall_distance(&fall),
    }
}

fn follow_range(living: &Living) -> f64 {
    if living.attributes.has_attribute(FOLLOW_RANGE) { living.attributes.base(FOLLOW_RANGE) } else { 0.0 }
}

#[derive(Clone, Copy)]
pub struct LevelView<'a> {
    pub world: &'a World,
    pub level: usize,
}

impl LevelView<'_> {
    fn loaded(&self, chunk_x: i32, chunk_z: i32) -> bool {
        matches!(self.world.chunk(self.level, chunk_x, chunk_z), ChunkState::Loaded(_))
    }
}

impl PathWorld for LevelView<'_> {
    fn block_state(&self, x: i32, y: i32, z: i32) -> BlockState {
        let rewound = self.world.levels[self.level].rewound.as_ref().and_then(|rewound| rewound.block([x, y, z]));
        rewound.unwrap_or_else(|| self.world.block_state(self.level, [x, y, z]))
    }

    fn min_y(&self) -> i32 {
        self.world.levels[self.level].dimension_type.min_y
    }

    fn sea_level(&self) -> i32 {
        self.world.levels[self.level].sea_level
    }

    fn block_entity_shape(&self, pos: [i32; 3]) -> Option<BlockEntityShape> {
        let level = &self.world.levels[self.level];
        let rewound = level.rewound.as_ref().and_then(|rewound| rewound.block_entity_shape(pos));
        rewound.unwrap_or_else(|| level.block_entity_collision(pos))
    }

    fn capture_path_debug(&self) -> bool {
        self.world.levels[self.level].captures_paths.get()
    }
}

pub struct Region<'a> {
    view: LevelView<'a>,
    min_chunk: [i32; 2],
    max_chunk: [i32; 2],
}

impl PathWorld for Region<'_> {
    fn block_state(&self, x: i32, y: i32, z: i32) -> BlockState {
        let (chunk_x, chunk_z) = (x >> 4, z >> 4);
        let inside = (self.min_chunk[0]..=self.max_chunk[0]).contains(&chunk_x)
            && (self.min_chunk[1]..=self.max_chunk[1]).contains(&chunk_z);
        if inside && self.view.loaded(chunk_x, chunk_z) {
            PathWorld::block_state(&self.view, x, y, z)
        } else {
            BlockState::AIR
        }
    }

    fn min_y(&self) -> i32 {
        PathWorld::min_y(&self.view)
    }

    fn sea_level(&self) -> i32 {
        self.view.sea_level()
    }

    fn block_entity_shape(&self, pos: [i32; 3]) -> Option<BlockEntityShape> {
        let (chunk_x, chunk_z) = (pos[0] >> 4, pos[2] >> 4);
        let inside = (self.min_chunk[0]..=self.max_chunk[0]).contains(&chunk_x) && (self.min_chunk[1]..=self.max_chunk[1]).contains(&chunk_z);
        if inside { PathWorld::block_entity_shape(&self.view, pos) } else { None }
    }

    fn capture_path_debug(&self) -> bool {
        self.view.capture_path_debug()
    }
}

impl NavigationLevel for LevelView<'_> {
    type Region<'b>
        = Region<'b>
    where
        Self: 'b;

    fn region(&self, from: [i32; 3], to: [i32; 3]) -> Region<'_> {
        Region {
            view: *self,
            min_chunk: [from[0] >> 4, from[2] >> 4],
            max_chunk: [to[0] >> 4, to[2] >> 4],
        }
    }

    fn block_state(&self, x: i32, y: i32, z: i32) -> BlockState {
        PathWorld::block_state(self, x, y, z)
    }

    fn block_entity_shape(&self, pos: [i32; 3]) -> Option<BlockEntityShape> {
        PathWorld::block_entity_shape(self, pos)
    }

    fn min_y(&self) -> i32 {
        PathWorld::min_y(self)
    }

    fn max_y(&self) -> i32 {
        let dimension = self.world.levels[self.level].dimension_type;
        dimension.min_y + dimension.height - 1
    }

    fn game_time(&self) -> i64 {
        let level = &self.world.levels[self.level];
        level.rewound.as_ref().map_or_else(|| level.game_time(), |rewound| rewound.game_time)
    }

    fn has_chunk(&self, chunk_x: i32, chunk_z: i32) -> bool {
        self.loaded(chunk_x, chunk_z)
    }

    fn can_see_sky(&self, x: i32, y: i32, z: i32) -> bool {
        self.world.levels[self.level].can_see_sky([x, y, z])
    }
}

#[derive(Clone, Copy, Default)]
pub struct Soaking {
    pub in_water: bool,
    pub in_lava: bool,
    pub in_floatable_fluid: bool,
}

impl Soaking {
    pub fn of(wetness: &Wetness) -> Soaking {
        Soaking {
            in_water: wetness.in_water(),
            in_lava: wetness.in_lava(),
            in_floatable_fluid: wetness.contact.is_in(FluidType::is_entity_floatable),
        }
    }

    pub fn in_liquid(&self) -> bool {
        self.in_water || self.in_lava
    }
}

pub struct Walker<'a> {
    pub body: &'a Body,
    pub living: &'a Living,
    pub size: Dimensions,
    pub movement: &'a mut MoveControl,
    pub random: &'a mut LegacyRandom,
    pub malus: &'a mut PathfindingMalus,
    pub passenger: bool,
    pub soaking: Soaking,
    pub walks_on_powder_snow: bool,
    pub stands_on_lava: bool,
    pub max_fall_distance: i32,
    pub water_hooks: Option<WaterHooks>,
    pub creaking_home: Option<[i32; 3]>,
}

const LIFTED_WATER_MALUS: f32 = 0.0;

impl PathfinderMob for Walker<'_> {
    fn path_body(&self) -> PathBody {
        let position = self.body.position;
        PathBody {
            position,
            bounding_box: Aabb::of_body(position, self.size.width, self.size.height),
            width: self.size.width,
            height: self.size.height,
            on_ground: self.body.on_ground,
            in_water: self.soaking.in_water,
            in_floatable_fluid: self.soaking.in_floatable_fluid,
            stands_on_lava: self.stands_on_lava,
            walks_on_powder_snow: self.walks_on_powder_snow,
            fall_distance: self.body.fall_distance,
            max_up_step: self.living.attributes.value(STEP_HEIGHT) as f32,
            max_fall_distance: self.max_fall_distance,
        }
    }

    fn pathfinding_malus(&self, path_type: PathType) -> f32 {
        self.malus.get(path_type)
    }

    fn set_pathfinding_malus(&mut self, path_type: PathType, malus: f32) {
        self.malus.set(path_type, malus);
    }

    fn on_pathfinding_start(&mut self) {
        if self.water_hooks.is_some_and(|hooks| hooks.lifted) {
            self.malus.set(PathType::Water, LIFTED_WATER_MALUS);
        }
    }

    fn on_pathfinding_done(&mut self) {
        if let Some(hooks) = self.water_hooks {
            self.malus.set(PathType::Water, hooks.restored);
        }
    }

    fn creaking_home(&self) -> Option<[i32; 3]> {
        self.creaking_home
    }

    fn next_int(&mut self, bound: i32) -> i32 {
        self.random.next_int_bounded(bound)
    }
}

impl NavigationMob for Walker<'_> {
    fn follow_range(&self) -> f64 {
        self.living.attributes.value(FOLLOW_RANGE)
    }

    fn speed(&self) -> f32 {
        self.living.speed
    }

    fn is_in_liquid(&self) -> bool {
        self.soaking.in_liquid()
    }

    fn is_passenger(&self) -> bool {
        self.passenger
    }

    fn set_wanted_position(&mut self, position: [f64; 3], speed_modifier: f64) {
        self.movement.set_wanted_position(position, speed_modifier);
    }
}
