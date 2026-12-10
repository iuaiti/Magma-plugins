use calcite_random::RandomSource;
use calcite_worldgen::HeightmapKind;
use calcite_worldgen::temperature::temperature;

use crate::context::Context;
use crate::definition::{PortalPlacement, PortalSetupDef};
use calcite_worldgen::template::template as template_data;
use crate::generate::Stub;
use crate::geometry::{BoundingBox, Mirror, Rotation, template_box};
use crate::kind::PieceKind;
use crate::legacy::LegacyData;
use crate::piece::{Piece, TemplatePiece};
use crate::random::random_between_inclusive;
use crate::tuning::{RuinedPortal, legacy};

#[derive(Clone, Copy, Debug)]
pub struct PortalProperties {
    pub cold: bool,
    pub mossiness: f32,
    pub air_pocket: bool,
    pub overgrown: bool,
    pub vines: bool,
    pub replace_with_blackstone: bool,
}

fn choose_setup<'s>(setups: &'s [PortalSetupDef], random: &mut impl RandomSource) -> &'s PortalSetupDef {
    if setups.len() == 1 {
        return &setups[0];
    }
    let total: f32 = setups.iter().map(|setup| setup.weight).sum();
    let mut pick = random.next_float();
    for setup in setups {
        pick -= setup.weight / total;
        if pick < 0.0 {
            return setup;
        }
    }
    panic!("no ruined portal setup was chosen")
}

fn sample(random: &mut impl RandomSource, limit: f32) -> bool {
    if limit == 0.0 {
        false
    } else if limit == 1.0 {
        true
    } else {
        random.next_float() < limit
    }
}

fn heightmap(placement: PortalPlacement) -> HeightmapKind {
    if placement == PortalPlacement::OnOceanFloor {
        HeightmapKind::OceanFloorWg
    } else {
        HeightmapKind::WorldSurfaceWg
    }
}

fn within_interval(random: &mut impl RandomSource, min_preferred: i32, max: i32) -> i32 {
    if min_preferred < max { random_between_inclusive(random, min_preferred, max) } else { max }
}

fn start_y(ctx: &mut Context, tuning: &RuinedPortal, placement: PortalPlacement, air_pocket: bool, surface_y: i32, y_span: i32) -> i32 {
    let min_y = ctx.dimension.min_y + tuning.min_y_above_bottom;
    let random = &mut ctx.random;
    let between = |random: &mut _, [min, max]: [i32; 2]| random_between_inclusive(random, min, max);
    match placement {
        PortalPlacement::InNether if air_pocket => between(random, tuning.nether_air_pocket_y),
        PortalPlacement::InNether if random.next_float() < tuning.nether_lava_level_chance => between(random, tuning.nether_lava_level_y),
        PortalPlacement::InNether => between(random, tuning.nether_open_y),
        PortalPlacement::InMountain => within_interval(random, tuning.mountain_min_y, surface_y - y_span),
        PortalPlacement::Underground => within_interval(random, min_y, surface_y - y_span),
        PortalPlacement::PartlyBuried => surface_y - y_span + between(random, tuning.partly_buried_rise),
        PortalPlacement::OnLandSurface | PortalPlacement::OnOceanFloor => surface_y,
    }
}

fn find_suitable_y(ctx: &mut Context, placement: PortalPlacement, air_pocket: bool, surface_y: i32, bb: &BoundingBox) -> i32 {
    let tuning = &legacy().ruined_portal;
    let min_y = ctx.dimension.min_y + tuning.min_y_above_bottom;
    let start = start_y(ctx, tuning, placement, air_pocket, surface_y, bb.y_span());
    let corners = [[bb.min_x, bb.min_z], [bb.max_x, bb.min_z], [bb.min_x, bb.max_z], [bb.max_x, bb.max_z]];
    let columns = corners.map(|[x, z]| ctx.dimension.base_column(x, z));
    let on_ocean_floor = placement == PortalPlacement::OnOceanFloor;
    let mut projected = start;
    while projected > min_y {
        let mut on_ground = 0;
        for column in &columns {
            let matches = if on_ocean_floor { column.is_solid(projected) } else { !column.is_empty(projected) };
            if matches {
                on_ground += 1;
                if on_ground == tuning.corners_on_ground {
                    return projected;
                }
            }
        }
        projected -= 1;
    }
    projected
}

pub fn ruined_portal<'g>(ctx: &mut Context, setups: &'static [PortalSetupDef]) -> Option<Stub<'g>> {
    let tuning = &legacy().ruined_portal;
    let setup = choose_setup(setups, &mut ctx.random);
    let air_pocket = sample(&mut ctx.random, setup.air_pocket_probability);
    let template = if ctx.random.next_float() < tuning.giant_chance {
        tuning.giant_portals[ctx.random.next_int_bounded(tuning.giant_portals.len() as i32) as usize]
    } else {
        tuning.portals[ctx.random.next_int_bounded(tuning.portals.len() as i32) as usize]
    };
    let size = template_data(template.0).size;
    let rotation = Rotation::random(&mut ctx.random);
    let mirror = if ctx.random.next_float() < tuning.front_back_mirror_chance { Mirror::None } else { Mirror::FrontBack };
    let pivot = [size[0] / 2, 0, size[2] / 2];
    let base = [ctx.min_block_x(), 0, ctx.min_block_z()];
    let bb = template_box(base, rotation, pivot, mirror, size);
    let [center_x, _, center_z] = bb.center();
    let surface_y = ctx.dimension.base_height(center_x, center_z, heightmap(setup.placement)) - 1;
    let projected = find_suitable_y(ctx, setup.placement, air_pocket, surface_y, &bb);
    let origin = [base[0], projected, base[2]];
    Some(Stub::new(origin, move |ctx| {
        let biome = ctx.noise_biome([origin[0] >> 2, origin[1] >> 2, origin[2] >> 2]);
        let sea_level = ctx.dimension.sea_level();
        let properties = PortalProperties {
            cold: setup.can_be_cold && temperature(biome, origin, sea_level) < tuning.snow_temperature,
            mossiness: setup.mossiness,
            air_pocket,
            overgrown: setup.overgrown,
            vines: setup.vines,
            replace_with_blackstone: setup.replace_with_blackstone,
        };
        let extra = LegacyData::RuinedPortal {
            placement: setup.placement,
            properties,
        };
        vec![Piece::template(
            PieceKind::RuinedPortal,
            0,
            TemplatePiece::new(template.0, origin, rotation, mirror, pivot).with(extra),
        )]
    }))
}
