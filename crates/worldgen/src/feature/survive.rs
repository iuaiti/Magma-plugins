use calcite_data::{BlockState, Direction};
use calcite_physics::SupportType;

use crate::feature::blocks::{HORIZONTAL, above, below, block, property, tag};
use crate::feature::level::LevelReader;
use crate::feature::shape::{has_vine_faces, vine_state};
use crate::feature::traits::{
    FluidKind, is_flammable, is_liquid, is_solid, survive_rule,
};
use crate::tags::fluid_tag;

const CROP_LIGHT: i32 = 8;
const UNSTABLE_SCAFFOLDING: i32 = 7;
const MUSHROOM_LIGHT_LIMIT: i32 = 13;

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum SurviveClass {
    BlockBehaviour,
    SnowLayerBlock,
    VegetationBlock,
    CropBlock,
    DoublePlantBlock,
    PitcherCropBlock,
    ChorusPlantBlock,
    ChorusFlowerBlock,
    FrogspawnBlock,
    SmallDripleafBlock,
    TallSeagrassBlock,
    MushroomBlock,
    LeafLitterBlock,
    CarpetBlock,
    SeaPickleBlock,
    MangrovePropaguleBlock,
    SugarCaneBlock,
    CactusBlock,
    GrowingPlantBlock,
    SporeBlossomBlock,
    BigDripleafBlock,
    BigDripleafStemBlock,
    SoulFireBlock,
    BambooStalkBlock,
    BambooSaplingBlock,
    MossyCarpetBlock,
    BaseCoralPlantTypeBlock,
    BaseCoralWallFanBlock,
    FireBlock,
    CocoaBlock,
    ShelfMushroomBlock,
    VineBlock,
    HangingRootsBlock,
    MultifaceBlock,
    BaseTorchBlock,
    WallTorchBlock,
    RedstoneWallTorchBlock,
    LadderBlock,
    WallSignBlock,
    WallBannerBlock,
    StandingSignBlock,
    BannerBlock,
    DoorBlock,
    SpeleothemBlock,
    FarmlandBlock,
    FaceAttachedHorizontalDirectionalBlock,
    LanternBlock,
    AbstractCrystalClusterBlock,
    TripWireHookBlock,
    CakeBlock,
    CandleCakeBlock,
    CeilingHangingSignBlock,
    CandleBlock,
    BasePressurePlateBlock,
    GrindstoneBlock,
    BellBlock,
    PistonHeadBlock,
    BubbleColumnBlock,
    HangingMossBlock,
    BaseRailBlock,
    PathBlock,
    DiodeBlock,
    RedstoneWireBlock,
    ScaffoldingBlock,
}

fn has(state: BlockState, name: &'static str) -> bool {
    tag(name).contains(state.block())
}

fn facing(state: BlockState) -> Direction {
    property(state, "facing").and_then(Direction::from_name).expect("the block faces a direction")
}

pub fn face_connected(state: BlockState) -> Direction {
    match property(state, "face") {
        Some("ceiling") => Direction::Down,
        Some("floor") => Direction::Up,
        _ => facing(state),
    }
}

pub fn bell_support(state: BlockState) -> Direction {
    match property(state, "attachment") {
        Some("floor") => Direction::Down,
        Some("ceiling") => Direction::Up,
        _ => facing(state),
    }
}

fn piston_head<L: LevelReader + ?Sized>(state: BlockState, level: &L, position: [i32; 3]) -> bool {
    let base = level.block(facing(state).opposite().relative(position));
    let piston = if property(state, "type") == Some("sticky") { "minecraft:sticky_piston" } else { "minecraft:piston" };
    let same_facing = property(base, "facing") == property(state, "facing");
    let fitting = base.block() == block(piston) && property(base, "extended") == Some("true");
    same_facing && (fitting || base.block() == block("minecraft:moving_piston"))
}

pub fn lantern_connected(state: BlockState) -> Direction {
    if property(state, "hanging") == Some("true") { Direction::Down } else { Direction::Up }
}

fn sturdy<L: LevelReader + ?Sized>(level: &L, position: [i32; 3], direction: Direction, support: SupportType) -> bool {
    level.face_sturdy(level.block(position), position, direction, support)
}

fn sturdy_toward<L: LevelReader + ?Sized>(level: &L, position: [i32; 3], toward: Direction) -> bool {
    sturdy(level, toward.relative(position), toward.opposite(), SupportType::Full)
}

pub fn can_support_center<L: LevelReader + ?Sized>(level: &L, position: [i32; 3], direction: Direction) -> bool {
    let state = level.block(position);
    let unstable = direction == Direction::Down && has(state, "minecraft:unstable_bottom_center");
    !unstable && level.face_sturdy(state, position, direction, SupportType::Center)
}

pub fn can_attach_to<L: LevelReader + ?Sized>(level: &L, direction: Direction, position: [i32; 3]) -> bool {
    let neighbor = direction.relative(position);
    attaches_to(level, direction, neighbor, level.block(neighbor))
}

pub fn attaches_to<L: LevelReader + ?Sized>(level: &L, direction: Direction, neighbor_position: [i32; 3], neighbor: BlockState) -> bool {
    let face = direction.opposite();
    level.face_sturdy(neighbor, neighbor_position, face, SupportType::Full) || level.collision_face_full(neighbor, neighbor_position, face)
}

pub fn has_any_face(state: BlockState) -> bool {
    Direction::ALL.iter().any(|direction| property(state, direction.name()) == Some("true"))
}

fn multiface<L: LevelReader + ?Sized>(state: BlockState, level: &L, position: [i32; 3]) -> bool {
    let mut any = false;
    for direction in Direction::ALL {
        if property(state, direction.name()) == Some("true") {
            if !can_attach_to(level, direction, position) {
                return false;
            }
            any = true;
        }
    }
    any
}

pub fn mushroom_can_spread_to<L: LevelReader + ?Sized>(level: &L, position: [i32; 3]) -> bool {
    if !level.is_empty_block(position) {
        return false;
    }
    has(level.block(below(position)), "minecraft:overrides_mushroom_light_requirement")
        || level.raw_brightness(position) < MUSHROOM_LIGHT_LIMIT && sturdy(level, below(position), Direction::Up, SupportType::Center)
}

pub fn can_survive<L: LevelReader + ?Sized>(state: BlockState, level: &L, position: [i32; 3]) -> bool {
    let rule = survive_rule(state.block());
    match rule.survive {
        SurviveClass::BlockBehaviour => true,
        SurviveClass::SnowLayerBlock => snow_layer(level, position),
        SurviveClass::VegetationBlock => may_place_on(state, level, below(position)),
        SurviveClass::CropBlock => level.raw_brightness(position) >= CROP_LIGHT && may_place_on(state, level, below(position)),
        SurviveClass::DoublePlantBlock => double_plant(state, level, position),
        SurviveClass::PitcherCropBlock => {
            let dark = property(state, "half") == Some("lower") && level.raw_brightness(position) < CROP_LIGHT;
            !dark && double_plant(state, level, position)
        }
        SurviveClass::ChorusPlantBlock => chorus_plant(state, level, position),
        SurviveClass::ChorusFlowerBlock => chorus_flower(level, position),
        SurviveClass::FrogspawnBlock => {
            let ground = below(position);
            let fluid = level.fluid(ground);
            let supports = fluid.is_source() && fluid_tag("minecraft:supports_frogspawn").contains(&(fluid.kind as u32));
            (supports || has(level.block(ground), "minecraft:supports_frogspawn")) && level.fluid(position).is_empty()
        }
        SurviveClass::SmallDripleafBlock => {
            if property(state, "half") == Some("upper") {
                let under = level.block(below(position));
                return under.block() == state.block() && property(under, "half") == Some("lower");
            }
            may_place_on(state, level, below(position))
        }
        SurviveClass::TallSeagrassBlock => {
            if property(state, "half") == Some("upper") {
                let under = level.block(below(position));
                return under.block() == state.block() && property(under, "half") == Some("lower");
            }
            let fluid = level.fluid(position);
            may_place_on(state, level, below(position)) && fluid.is_water() && fluid.amount == 8
        }
        SurviveClass::MushroomBlock => sturdy(level, below(position), Direction::Up, SupportType::Center),
        SurviveClass::LeafLitterBlock => sturdy(level, below(position), Direction::Up, SupportType::Full),
        SurviveClass::CarpetBlock => !level.is_empty_block(below(position)),
        SurviveClass::SeaPickleBlock => may_place_on(state, level, below(position)),
        SurviveClass::MangrovePropaguleBlock => {
            if property(state, "hanging") == Some("true") {
                has(level.block(above(position)), "minecraft:supports_hanging_mangrove_propagule")
            } else {
                may_place_on(state, level, below(position))
            }
        }
        SurviveClass::SugarCaneBlock => sugar_cane(state, level, position),
        SurviveClass::CactusBlock => cactus(state, level, position),
        SurviveClass::GrowingPlantBlock => growing_plant(state, level, position),
        SurviveClass::SporeBlossomBlock => {
            can_support_center(level, above(position), Direction::Down) && !level.fluid(position).is_water()
        }
        SurviveClass::BigDripleafBlock => {
            let under = level.block(below(position));
            under.block() == state.block()
                || under.block() == block("minecraft:big_dripleaf_stem")
                || has(under, "minecraft:supports_big_dripleaf")
        }
        SurviveClass::BigDripleafStemBlock => {
            let under = level.block(below(position));
            let over = level.block(above(position));
            (under.block() == state.block() || has(under, "minecraft:supports_big_dripleaf"))
                && (over.block() == state.block() || over.block() == block("minecraft:big_dripleaf"))
        }
        SurviveClass::SoulFireBlock => has(level.block(below(position)), "minecraft:soul_fire_base_blocks"),
        SurviveClass::BambooStalkBlock | SurviveClass::BambooSaplingBlock => has(level.block(below(position)), "minecraft:supports_bamboo"),
        SurviveClass::MossyCarpetBlock => crate::feature::kinds::mossy_carpet::can_survive(state, level, position),
        SurviveClass::BaseCoralPlantTypeBlock => sturdy(level, below(position), Direction::Up, SupportType::Full),
        SurviveClass::BaseCoralWallFanBlock => sturdy_toward(level, position, facing(state).opposite()),
        SurviveClass::FireBlock => {
            sturdy(level, below(position), Direction::Up, SupportType::Full)
                || Direction::ALL.iter().any(|direction| is_flammable(level.block(direction.relative(position))))
        }
        SurviveClass::CocoaBlock => has(level.block(facing(state).relative(position)), "minecraft:supports_cocoa"),
        SurviveClass::ShelfMushroomBlock => sturdy_toward(level, position, facing(state).opposite()),
        SurviveClass::VineBlock => has_vine_faces(vine_state(state, level, position)),
        SurviveClass::HangingRootsBlock => sturdy(level, above(position), Direction::Down, SupportType::Full),
        SurviveClass::MultifaceBlock => multiface(state, level, position),
        SurviveClass::BaseTorchBlock => can_support_center(level, below(position), Direction::Up),
        SurviveClass::WallTorchBlock | SurviveClass::RedstoneWallTorchBlock | SurviveClass::LadderBlock => sturdy_toward(level, position, facing(state).opposite()),
        SurviveClass::WallSignBlock | SurviveClass::WallBannerBlock => is_solid(level.block(facing(state).opposite().relative(position))),
        SurviveClass::StandingSignBlock | SurviveClass::BannerBlock => is_solid(level.block(below(position))),
        SurviveClass::DoorBlock => {
            if property(state, "half") == Some("lower") {
                sturdy(level, below(position), Direction::Up, SupportType::Full)
            } else {
                level.block(below(position)).block() == state.block()
            }
        }
        SurviveClass::SpeleothemBlock => crate::feature::shape::speleothem_survives(state, level, position),
        SurviveClass::FarmlandBlock => {
            let over = level.block(above(position));
            !is_solid(over) || has(over, "minecraft:maintains_farmland")
        }
        SurviveClass::FaceAttachedHorizontalDirectionalBlock => sturdy_toward(level, position, face_connected(state).opposite()),
        SurviveClass::LanternBlock => {
            let toward = lantern_connected(state).opposite();
            can_support_center(level, toward.relative(position), toward.opposite())
        }
        SurviveClass::AbstractCrystalClusterBlock => sturdy_toward(level, position, facing(state).opposite()),
        SurviveClass::TripWireHookBlock => facing(state).is_horizontal() && sturdy_toward(level, position, facing(state).opposite()),
        SurviveClass::CakeBlock | SurviveClass::CandleCakeBlock => is_solid(level.block(below(position))),
        SurviveClass::CeilingHangingSignBlock => sturdy(level, above(position), Direction::Down, SupportType::Center),
        SurviveClass::CandleBlock => can_support_center(level, below(position), Direction::Up),
        SurviveClass::BasePressurePlateBlock => {
            sturdy(level, below(position), Direction::Up, SupportType::Rigid) || can_support_center(level, below(position), Direction::Up)
        }
        SurviveClass::GrindstoneBlock => true,
        SurviveClass::BellBlock => match bell_support(state) {
            Direction::Up => can_support_center(level, above(position), Direction::Down),
            support => sturdy_toward(level, position, support),
        },
        SurviveClass::PistonHeadBlock => piston_head(state, level, position),
        SurviveClass::BubbleColumnBlock => crate::feature::shape::bubble_column_survives(level, position),
        SurviveClass::HangingMossBlock => {
            can_attach_to(level, Direction::Up, position) || level.block(above(position)).block() == state.block()
        }
        SurviveClass::BaseRailBlock => sturdy(level, below(position), Direction::Up, SupportType::Rigid),
        SurviveClass::PathBlock => {
            let over = level.block(above(position));
            !is_solid(over) || crate::feature::shape::shape_classes(over.block()).contains(&crate::feature::shape::ShapeClass::FenceGate)
        }
        SurviveClass::DiodeBlock => sturdy(level, below(position), Direction::Up, SupportType::Rigid),
        SurviveClass::RedstoneWireBlock => crate::feature::shape::wire::can_survive_on(level, below(position)),
        SurviveClass::ScaffoldingBlock => scaffolding_distance(level, position) < UNSTABLE_SCAFFOLDING,
    }
}

pub fn scaffolding_distance<L: LevelReader + ?Sized>(level: &L, position: [i32; 3]) -> i32 {
    let under = level.block(below(position));
    let mut distance = UNSTABLE_SCAFFOLDING;
    if is_scaffolding(under) {
        distance = scaffolding_stability(under);
    } else if level.face_sturdy(under, below(position), Direction::Up, SupportType::Full) {
        return 0;
    }
    for direction in HORIZONTAL {
        let beside = level.block(direction.relative(position));
        if is_scaffolding(beside) {
            distance = distance.min(scaffolding_stability(beside) + 1);
            if distance == 1 {
                break;
            }
        }
    }
    distance
}

pub fn is_scaffolding(state: BlockState) -> bool {
    state.block() == block("minecraft:scaffolding")
}

pub fn scaffolding_stability(state: BlockState) -> i32 {
    property(state, "distance").and_then(|distance| distance.parse().ok()).unwrap_or(UNSTABLE_SCAFFOLDING)
}

fn double_plant<L: LevelReader + ?Sized>(state: BlockState, level: &L, position: [i32; 3]) -> bool {
    if property(state, "half") != Some("upper") {
        return may_place_on(state, level, below(position));
    }
    let under = level.block(below(position));
    under.block() == state.block() && property(under, "half") == Some("lower")
}

fn chorus_plant<L: LevelReader + ?Sized>(state: BlockState, level: &L, position: [i32; 3]) -> bool {
    let under = level.block(below(position));
    let above_or_below = !level.block(above(position)).is_air() && !under.is_air();
    for direction in HORIZONTAL {
        let side = direction.relative(position);
        if level.block(side).block() != state.block() {
            continue;
        }
        if above_or_below {
            return false;
        }
        let side_below = level.block(below(side));
        if side_below.block() == state.block() || has(side_below, "minecraft:supports_chorus_plant") {
            return true;
        }
    }
    under.block() == state.block() || has(under, "minecraft:supports_chorus_plant")
}

fn chorus_flower<L: LevelReader + ?Sized>(level: &L, position: [i32; 3]) -> bool {
    let plant = block("minecraft:chorus_plant");
    let under = level.block(below(position));
    if under.block() == plant || has(under, "minecraft:supports_chorus_flower") {
        return true;
    }
    if !under.is_air() {
        return false;
    }
    let mut one_neighbor = false;
    for direction in HORIZONTAL {
        let side = level.block(direction.relative(position));
        if side.block() == plant {
            if one_neighbor {
                return false;
            }
            one_neighbor = true;
        } else if !side.is_air() {
            return false;
        }
    }
    one_neighbor
}

fn may_place_on<L: LevelReader + ?Sized>(state: BlockState, level: &L, position: [i32; 3]) -> bool {
    let rule = survive_rule(state.block());
    let ground = level.block(position);
    match rule.place_on {
        "VegetationBlock" => has(ground, "minecraft:supports_vegetation"),
        "AzaleaBlock" => has(ground, "minecraft:supports_azalea"),
        "CropBlock" | "PitcherCropBlock" => has(ground, "minecraft:supports_crops"),
        "NetherWartBlock" => has(ground, "minecraft:supports_nether_wart"),
        "WitherRoseBlock" => has(ground, "minecraft:supports_wither_rose"),
        "StemBlock" | "AttachedStemBlock" => tag(rule.support).contains(ground.block()),
        "DryVegetationBlock" => has(ground, "minecraft:supports_dry_vegetation"),
        "NetherSproutsBlock" => has(ground, "minecraft:supports_nether_sprouts"),
        "MangrovePropaguleBlock" => has(ground, "minecraft:supports_mangrove_propagule"),
        "NetherFungusBlock" | "NetherRootsBlock" => tag(rule.support).contains(ground.block()),
        "CactusFlowerBlock" => {
            has(ground, "minecraft:support_override_cactus_flower") || level.face_sturdy(ground, position, Direction::Up, SupportType::Center)
        }
        "SeagrassBlock" | "TallSeagrassBlock" => {
            level.face_sturdy(ground, position, Direction::Up, SupportType::Full) && !has(ground, "minecraft:cannot_support_seagrass")
        }
        "SeaPickleBlock" => level.collision_top(ground, position) || level.face_sturdy(ground, position, Direction::Up, SupportType::Full),
        "LilyPadBlock" => {
            let fluid = level.fluid(position);
            let supports = fluid.is_source() && fluid_tag("minecraft:supports_lily_pad").contains(&(fluid.kind as u32));
            (supports || has(ground, "minecraft:supports_lily_pad")) && level.fluid(above(position)).is_empty()
        }
        "SmallDripleafBlock" => {
            let water_above = level.fluid(above(position)).is_source_of(FluidKind::Water);
            has(ground, "minecraft:supports_small_dripleaf") || water_above && has(ground, "minecraft:supports_vegetation")
        }
        class => panic!("mayPlaceOn of {class} isn't ported"),
    }
}

fn sugar_cane<L: LevelReader + ?Sized>(state: BlockState, level: &L, position: [i32; 3]) -> bool {
    let under = level.block(below(position));
    if under.block() == state.block() {
        return true;
    }
    if !has(under, "minecraft:supports_sugar_cane") {
        return false;
    }
    let adjacent = fluid_tag("minecraft:supports_sugar_cane_adjacently");
    HORIZONTAL.iter().any(|direction| {
        let side = direction.relative(below(position));
        adjacent.contains(&(level.fluid(side).kind as u32)) || has(level.block(side), "minecraft:supports_sugar_cane_adjacently")
    })
}

fn cactus<L: LevelReader + ?Sized>(state: BlockState, level: &L, position: [i32; 3]) -> bool {
    for direction in HORIZONTAL {
        let side = direction.relative(position);
        if is_solid(level.block(side)) || level.fluid(side).is_lava() {
            return false;
        }
    }
    let under = level.block(below(position));
    (under.block() == state.block() || has(under, "minecraft:supports_cactus")) && !is_liquid(level.block(above(position)))
}

fn growing_plant<L: LevelReader + ?Sized>(state: BlockState, level: &L, position: [i32; 3]) -> bool {
    let name = state.block().name();
    let (head, body, growth) = match name {
        "minecraft:kelp" | "minecraft:kelp_plant" => ("minecraft:kelp", "minecraft:kelp_plant", Direction::Up),
        "minecraft:twisting_vines" | "minecraft:twisting_vines_plant" => {
            ("minecraft:twisting_vines", "minecraft:twisting_vines_plant", Direction::Up)
        }
        "minecraft:weeping_vines" | "minecraft:weeping_vines_plant" => {
            ("minecraft:weeping_vines", "minecraft:weeping_vines_plant", Direction::Down)
        }
        "minecraft:cave_vines" | "minecraft:cave_vines_plant" => ("minecraft:cave_vines", "minecraft:cave_vines_plant", Direction::Down),
        other => panic!("{other} isn't a known growing plant"),
    };
    let attached_position = growth.opposite().relative(position);
    let attached = level.block(attached_position);
    let attaches = head != "minecraft:kelp" || !has(attached, "minecraft:cannot_support_kelp");
    attaches && (attached.block() == block(head) || attached.block() == block(body) || level.face_sturdy(attached, attached_position, growth, SupportType::Full))
}

fn snow_layer<L: LevelReader + ?Sized>(level: &L, position: [i32; 3]) -> bool {
    let under = level.block(below(position));
    if has(under, "minecraft:cannot_support_snow_layer") {
        return false;
    }
    if has(under, "minecraft:support_override_snow_layer") {
        return true;
    }
    level.collision_face_full(under, below(position), Direction::Up) || under.block() == block("minecraft:snow") && property(under, "layers") == Some("8")
}
