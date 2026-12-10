use calcite_data::Direction;
use calcite_registries::value::Value;

use crate::feature::defs::{DecoratorDef, FallenTreeDef, FoliageDef, FoliageKind, RootsDef, SizeDef, TreeDef, TrunkDef, TrunkKind};
use crate::tables::features::Features;
use crate::tables::features::blocks::{block_set, direction};
use crate::tables::leak;
use crate::tables::values::int_def;

const PALE_MOSS_PATCH: &str = "minecraft:pale_moss_patch";

impl Features<'_, '_> {
    pub(super) fn tree(&mut self, body: &Value) -> TreeDef {
        TreeDef {
            trunk_provider: self.providers.provider(body.at(0)),
            trunk: trunk(body.at(1)),
            foliage_provider: self.providers.provider(body.at(2)),
            foliage: foliage(body.at(3)),
            roots: body.field(4).map(|roots| self.roots(roots)),
            size: size(body.at(5)),
            decorators: self.decorators(body.at(6)),
            ignore_vines: body.at(7).boolean(),
            below_trunk: self.providers.provider(body.at(8)),
        }
    }

    pub(super) fn fallen_tree(&mut self, body: &Value) -> FallenTreeDef {
        FallenTreeDef {
            trunk_provider: self.providers.provider(body.at(0)),
            log_length: int_def(body.at(1)),
            stump: self.decorators(body.at(2)),
            log: self.decorators(body.at(3)),
        }
    }

    fn roots(&mut self, value: &Value) -> RootsDef {
        let (_, body) = value.case();
        let placement = body.at(3);
        RootsDef {
            trunk_offset_y: int_def(body.at(0)),
            provider: self.providers.provider(body.at(1)),
            above: body.field(2).map(|above| (self.providers.provider(above.at(0)), above.at(1).float())),
            can_grow_through: block_set(placement.at(0)),
            muddy_roots_in: block_set(placement.at(1)),
            muddy_provider: self.providers.provider(placement.at(2)),
            max_width: placement.at(3).int(),
            max_length: placement.at(4).int(),
            skew_chance: placement.at(5).float(),
        }
    }

    fn decorators(&mut self, value: &Value) -> &'static [DecoratorDef] {
        leak::slice(value.items().iter().map(|decorator| self.decorator(decorator)).collect())
    }

    fn decorator(&mut self, value: &Value) -> DecoratorDef {
        let (kind, body) = value.case();
        let chance = || body.at(0).float();
        match kind {
            0 => DecoratorDef::TrunkVine,
            1 => DecoratorDef::LeaveVine(chance()),
            2 => DecoratorDef::PaleMoss { leaves: body.at(0).float(), trunk: body.at(1).float(), ground: body.at(2).float(), patch: self.named_feature(PALE_MOSS_PATCH) },
            3 => DecoratorDef::CreakingHeart(chance()),
            4 => DecoratorDef::Cocoa(chance()),
            5 => DecoratorDef::ShelfMushroom(chance()),
            6 => DecoratorDef::Beehive(chance()),
            7 => DecoratorDef::AlterGround(self.providers.provider(body.at(0))),
            8 => DecoratorDef::AttachedToLeaves {
                chance: chance(),
                exclusion_xz: body.at(1).int(),
                exclusion_y: body.at(2).int(),
                provider: self.providers.provider(body.at(3)),
                required_empty: body.at(4).int(),
                directions: directions(body.at(5)),
            },
            9 => DecoratorDef::PlaceOnGround { tries: body.at(0).int(), radius: body.at(1).int(), height: body.at(2).int(), provider: self.providers.provider(body.at(3)) },
            _ => DecoratorDef::AttachedToLogs { chance: chance(), provider: self.providers.provider(body.at(1)), directions: directions(body.at(2)) },
        }
    }
}

fn directions(value: &Value) -> &'static [Direction] {
    leak::slice(value.items().iter().map(direction).collect())
}

fn trunk(value: &Value) -> TrunkDef {
    let (kind, body) = value.case();
    let kind = match kind {
        0 => TrunkKind::Straight { width: int_def(body.at(3)) },
        1 => TrunkKind::Forking,
        2 => TrunkKind::Giant,
        3 => TrunkKind::MegaJungle,
        4 => TrunkKind::DarkOak,
        5 => TrunkKind::Fancy,
        6 => TrunkKind::Bending { min_height_for_leaves: body.at(3).int(), bend_length: int_def(body.at(4)) },
        7 => TrunkKind::UpwardsBranching {
            extra_branch_steps: int_def(body.at(3)),
            branch_chance: body.at(4).float(),
            extra_branch_length: int_def(body.at(5)),
            can_grow_through: block_set(body.at(6)),
        },
        8 => {
            let start = body.at(5);
            TrunkKind::Cherry {
                branch_count: int_def(body.at(3)),
                horizontal_length: int_def(body.at(4)),
                start_offset: [start.at(0).int(), start.at(1).int()],
                end_offset: int_def(body.at(6)),
            }
        }
        _ => TrunkKind::Poplar { above_branches: int_def(body.at(3)), branch_amount: int_def(body.at(4)) },
    };
    TrunkDef { base_height: body.at(0).int(), rand_a: body.at(1).int(), rand_b: body.at(2).int(), kind }
}

fn foliage(value: &Value) -> FoliageDef {
    let (kind, body) = value.case();
    let int = |index: usize| body.at(index).int();
    let float = |index: usize| body.at(index).float();
    let kind = match kind {
        0 => FoliageKind::Blob(int(2)),
        1 => FoliageKind::Spruce(int_def(body.at(2))),
        2 => FoliageKind::Pine(int_def(body.at(2))),
        3 => FoliageKind::Acacia,
        4 => FoliageKind::Bush(int(2)),
        5 => FoliageKind::Fancy(int(2)),
        6 => FoliageKind::Jungle(int(2)),
        7 => FoliageKind::MegaPine(int_def(body.at(2))),
        8 => FoliageKind::DarkOak,
        9 => FoliageKind::RandomSpread { height: int_def(body.at(2)), attempts: int(3) },
        10 => FoliageKind::Cherry { height: int_def(body.at(2)), wide_bottom_hole: float(3), corner_hole: float(4), hanging: float(5), hanging_extension: float(6) },
        _ => FoliageKind::Poplar { height: int_def(body.at(2)), side_hole: float(3) },
    };
    FoliageDef { radius: int_def(body.at(0)), offset: int_def(body.at(1)), kind }
}

fn size(value: &Value) -> SizeDef {
    let (kind, body) = value.case();
    let int = |index: usize| body.at(index).int();
    match kind {
        0 => SizeDef { min_clipped_height: body.field(3).map(Value::int), limit: int(0), upper_limit: None, lower: int(1), middle: 1, upper: int(2) },
        _ => SizeDef {
            min_clipped_height: body.field(5).map(Value::int),
            limit: int(0),
            upper_limit: Some(int(1)),
            lower: int(2),
            middle: int(3),
            upper: int(4),
        },
    }
}
