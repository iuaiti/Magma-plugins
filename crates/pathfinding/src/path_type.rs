use crate::tuning::tuning;

pub const PATH_TYPE_COUNT: usize = 27;

#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, PartialOrd, Ord)]
#[repr(u8)]
pub enum PathType {
    Blocked,
    Open,
    Walkable,
    WalkableDoor,
    DropDown,
    PowderSnow,
    OnTopOfPowderSnow,
    Fence,
    Lava,
    Water,
    WaterBorder,
    Rail,
    UnpassableRail,
    FireInNeighbor,
    Fire,
    DamagingInNeighbor,
    Damaging,
    DoorOpen,
    DoorWoodClosed,
    DoorIronClosed,
    Breach,
    Leaves,
    Sticky,
    AvoidInAir,
    DamageCautious,
    OnTopOfDropDown,
    BigMobsCloseToDanger,
}

impl PathType {
    pub const ALL: [PathType; PATH_TYPE_COUNT] = [
        PathType::Blocked,
        PathType::Open,
        PathType::Walkable,
        PathType::WalkableDoor,
        PathType::DropDown,
        PathType::PowderSnow,
        PathType::OnTopOfPowderSnow,
        PathType::Fence,
        PathType::Lava,
        PathType::Water,
        PathType::WaterBorder,
        PathType::Rail,
        PathType::UnpassableRail,
        PathType::FireInNeighbor,
        PathType::Fire,
        PathType::DamagingInNeighbor,
        PathType::Damaging,
        PathType::DoorOpen,
        PathType::DoorWoodClosed,
        PathType::DoorIronClosed,
        PathType::Breach,
        PathType::Leaves,
        PathType::Sticky,
        PathType::AvoidInAir,
        PathType::DamageCautious,
        PathType::OnTopOfDropDown,
        PathType::BigMobsCloseToDanger,
    ];

    pub fn id(self) -> u8 {
        self as u8
    }

    pub fn from_id(id: u8) -> Option<PathType> {
        PathType::ALL.get(usize::from(id)).copied()
    }

    pub fn name(self) -> &'static str {
        [
            "blocked",
            "open",
            "walkable",
            "walkable_door",
            "drop_down",
            "powder_snow",
            "on_top_of_powder_snow",
            "fence",
            "lava",
            "water",
            "water_border",
            "rail",
            "unpassable_rail",
            "fire_in_neighbor",
            "fire",
            "damaging_in_neighbor",
            "damaging",
            "door_open",
            "door_wood_closed",
            "door_iron_closed",
            "breach",
            "leaves",
            "sticky",
            "avoid_in_air",
            "damage_cautious",
            "on_top_of_drop_down",
            "big_mobs_close_to_danger",
        ][self as usize]
    }

    pub fn from_name(name: &str) -> Option<PathType> {
        PathType::ALL.into_iter().find(|path_type| path_type.name() == name)
    }

    pub fn default_malus(self) -> f32 {
        tuning().malus[self as usize]
    }

    pub(crate) fn bit(self) -> u32 {
        1 << self as u32
    }
}

#[derive(Clone, Debug, Default, PartialEq)]
pub struct PathfindingMalus {
    overrides: [Option<f32>; PATH_TYPE_COUNT],
}

impl PathfindingMalus {
    pub fn get(&self, path_type: PathType) -> f32 {
        self.overrides[path_type as usize].unwrap_or_else(|| path_type.default_malus())
    }

    pub fn set(&mut self, path_type: PathType, malus: f32) {
        self.overrides[path_type as usize] = Some(malus);
    }

    pub fn overridden(&self, path_type: PathType) -> Option<f32> {
        self.overrides[path_type as usize]
    }
}

#[derive(Clone, Copy, Debug, PartialEq)]
pub(crate) struct MalusTable([f32; PATH_TYPE_COUNT]);

impl MalusTable {
    pub(crate) fn read(malus: impl Fn(PathType) -> f32) -> MalusTable {
        MalusTable(PathType::ALL.map(malus))
    }

    pub(crate) fn get(&self, path_type: PathType) -> f32 {
        self.0[path_type as usize]
    }
}
