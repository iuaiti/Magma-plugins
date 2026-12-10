#[path = "support/beard.rs"]
mod beard;

use std::collections::{HashMap, HashSet};

use calcite_parity::{compare_lines, run_java};
use calcite_structures::definition::{structure_sets, structures};
use calcite_structures::geometry::{BoundingBox, Mirror, data_2d};
use calcite_structures::placement::is_structure_chunk;
use calcite_structures::references::summaries;
use calcite_structures::{Dimension, Piece, PieceData, StructureStart, StructureState, create_references, create_structures};
use calcite_worldgen::definition::settings;
use calcite_worldgen::{BiomeSource, LastResult, NoiseGenerator, ParameterList, RandomState};

struct Run {
    dimension: &'static str,
    seed: i64,
    radius: i32,
    rings: usize,
}

const RUNS: [Run; 8] = [
    Run { dimension: "overworld", seed: 0, radius: 160, rings: 128 },
    Run { dimension: "overworld", seed: 1, radius: 120, rings: 19 },
    Run { dimension: "overworld", seed: -8_935_476_845_738_935, radius: 120, rings: 19 },
    Run { dimension: "overworld", seed: 123_456_789, radius: 120, rings: 9 },
    Run { dimension: "nether", seed: 0, radius: 128, rings: 0 },
    Run { dimension: "nether", seed: 42, radius: 96, rings: 0 },
    Run { dimension: "end", seed: 0, radius: 160, rings: 0 },
    Run { dimension: "end", seed: 1, radius: 120, rings: 0 },
];
const REFERENCE_RADIUS: i32 = 64;

struct Lists {
    overworld: ParameterList,
    nether: ParameterList,
    overworld_last: LastResult,
    nether_last: LastResult,
    end_last: LastResult,
}

impl Lists {
    fn source(&mut self, name: &str) -> (BiomeSource<'_>, &mut LastResult) {
        match name {
            "nether" => (BiomeSource::MultiNoise(&self.nether), &mut self.nether_last),
            "end" => (BiomeSource::the_end(), &mut self.end_last),
            _ => (BiomeSource::MultiNoise(&self.overworld), &mut self.overworld_last),
        }
    }
}

fn level(name: &str) -> [i32; 2] {
    match name {
        "overworld" => [-64, 384],
        _ => [0, 256],
    }
}

fn box_text(bb: &BoundingBox) -> String {
    format!("{},{},{},{},{},{}", bb.min_x, bb.min_y, bb.min_z, bb.max_x, bb.max_y, bb.max_z)
}

fn pos_text([x, y, z]: [i32; 3]) -> String {
    format!("{x},{y},{z}")
}

fn mirror_name(mirror: Mirror) -> &'static str {
    match mirror {
        Mirror::None => "none",
        Mirror::LeftRight => "left_right",
        Mirror::FrontBack => "front_back",
    }
}

fn projection_name(projection: calcite_structures::definition::Projection) -> &'static str {
    match projection {
        calcite_structures::definition::Projection::Rigid => "rigid",
        calcite_structures::definition::Projection::TerrainMatching => "terrain_matching",
    }
}

fn piece_line(piece: &Piece) -> String {
    let mut line = format!(
        "{} bb={} o={} gd={}",
        piece.kind.id(),
        box_text(&piece.bb),
        piece.orientation.map_or(-1, data_2d),
        piece.gen_depth
    );
    match &piece.data {
        PieceData::Template(template) => {
            line += &format!(
                " template={} pos={} rot={} mirror={} pivot={}",
                piece.description().expect("template pieces have a template"),
                pos_text(template.position),
                template.rotation.name(),
                mirror_name(template.mirror),
                pos_text(template.pivot)
            );
        }
        PieceData::Jigsaw(jigsaw) => {
            let junctions: Vec<String> = jigsaw
                .junctions
                .iter()
                .map(|junction| {
                    format!(
                        "{},{},{},{},{}",
                        junction.source_x,
                        junction.source_ground_y,
                        junction.source_z,
                        junction.delta_y,
                        projection_name(junction.dest_projection)
                    )
                })
                .collect();
            line += &format!(
                " element={} proj={} pos={} rot={} gld={} junctions={}",
                jigsaw.description(),
                projection_name(calcite_structures::jigsaw::projection(jigsaw.element)),
                pos_text(jigsaw.position),
                jigsaw.rotation.name(),
                jigsaw.ground_level_delta,
                junctions.join(";")
            );
        }
        PieceData::Plain | PieceData::Legacy(_) => {}
    }
    line
}

fn candidates(state: &StructureState, run: &Run, rings: &[[i32; 2]], lines: &mut Vec<String>) -> Vec<[i32; 2]> {
    let mut order = Vec::new();
    let mut seen = HashSet::new();
    for x in -run.radius..run.radius {
        for z in -run.radius..run.radius {
            order.push([x, z]);
            seen.insert([x, z]);
        }
    }
    for &ring in rings {
        if seen.insert(ring) {
            order.push(ring);
        }
    }
    let mut chunks = Vec::new();
    for [x, z] in order {
        let names: Vec<&str> = state
            .possible_sets()
            .iter()
            .filter(|&&set| is_structure_chunk(state, set, x, z))
            .map(|&set| structure_sets()[set].name)
            .collect();
        if !names.is_empty() {
            chunks.push([x, z]);
            lines.push(format!("{x},{z} {}", names.join(",")));
        }
    }
    chunks
}

fn run(run: &Run, lists: &mut Lists, out: &mut Vec<String>) {
    let settings = settings(&format!("minecraft:{}", run.dimension)).expect("the settings exist");
    let state = RandomState::new(run.seed, settings);
    let noise = NoiseGenerator::new(settings);
    let [min_y, height] = level(run.dimension);
    let (source, last) = lists.source(run.dimension);
    let dimension = Dimension::noise(&state, &noise, &source, [min_y, height]);
    let prefix = format!("{} {}", run.dimension, run.seed);
    let structure_state = StructureState::new(&dimension, run.seed);
    let names: Vec<&str> = structure_state.possible_sets().iter().map(|&set| structure_sets()[set].name).collect();
    out.push(format!("{prefix} sets {}", names.join(",")));
    let mut rings = Vec::new();
    for &set in structure_state.possible_sets() {
        if let Some(positions) = structure_state.rings(set) {
            let text: Vec<String> = positions.positions.iter().map(|[x, z]| format!("{x},{z}")).collect();
            out.push(format!("{prefix} rings {} {}", structure_sets()[set].name, text.join(";")));
            rings.extend(positions.positions.iter().take(run.rings).copied());
        }
    }
    let mut candidate_lines = Vec::new();
    let chunks = candidates(&structure_state, run, &rings, &mut candidate_lines);
    let mut generated: HashMap<[i32; 2], Vec<StructureStart>> = HashMap::new();
    let mut order = Vec::new();
    for (chunk, candidate) in chunks.iter().zip(&candidate_lines) {
        out.push(format!("{prefix} candidate {candidate}"));
        let starts = create_structures(&dimension, &structure_state, *chunk, last);
        for start in &starts {
            let start_prefix = format!("{prefix} {},{} {}", chunk[0], chunk[1], structures()[start.structure].name);
            out.push(format!(
                "{start_prefix} start refs={} bb={} pieces={}",
                start.references,
                box_text(&start.bounding_box()),
                start.pieces.len()
            ));
            for (index, piece) in start.pieces.iter().enumerate() {
                out.push(format!("{start_prefix} piece {index} {}", piece_line(piece)));
            }
            let saved = start.save(*chunk);
            out.push(format!("{start_prefix} saved {saved}"));
            let reloaded = StructureStart::load(start.structure, &saved, run.seed, &mut Vec::new()).map_or_else(|| "INVALID".to_owned(), |start| start.save(*chunk).to_string());
            out.push(format!("{start_prefix} reloaded {reloaded}"));
        }
        order.extend((0..starts.len()).map(|index| (*chunk, index)));
        generated.insert(*chunk, starts);
    }
    references(&prefix, &generated, REFERENCE_RADIUS.min(run.radius - 8), out);
    if run.dimension != "end" {
        let all: Vec<&StructureStart> = order.iter().map(|(chunk, index)| &generated[chunk][*index]).collect();
        beard::run(out, &prefix, &dimension, &generated, &all, run.seed, last);
    }
}

fn references(prefix: &str, generated: &HashMap<[i32; 2], Vec<StructureStart>>, radius: i32, out: &mut Vec<String>) {
    for x in -radius..radius {
        for z in -radius..radius {
            let references = create_references([x, z], |chunk| summaries(generated.get(&chunk).map_or(&[], Vec::as_slice)));
            let mut lines: Vec<(&str, String)> = references
                .structures()
                .map(|(structure, sources)| {
                    let sources: Vec<String> = sources.map(|[source_x, source_z]| format!("{source_x},{source_z}")).collect();
                    (structures()[structure].name, sources.join(";"))
                })
                .collect();
            lines.sort_by_key(|(name, _)| *name);
            for (name, sources) in lines {
                out.push(format!("{prefix} refs {x},{z} {name} {sources}"));
            }
        }
    }
}

#[test]
fn structure_starts_match_vanilla() {
    calcite_parity::install_reference();
    let mut lists = Lists {
        overworld: ParameterList::preset("minecraft:overworld").expect("the overworld preset exists"),
        nether: ParameterList::preset("minecraft:nether").expect("the nether preset exists"),
        overworld_last: LastResult::default(),
        nether_last: LastResult::default(),
        end_last: LastResult::default(),
    };
    let mut out = vec![beard::kernel_line()];
    for each in &RUNS {
        run(each, &mut lists, &mut out);
    }
    let vanilla = run_java(env!("CARGO_MANIFEST_DIR"), "tests/StructureParity.java", &[], &[]);
    let mut counts = std::collections::BTreeMap::new();
    for line in &vanilla {
        if line.split(' ').nth(4) == Some("start") {
            *counts.entry(line.split(' ').nth(3).unwrap_or("").to_owned()).or_insert(0) += 1;
        }
    }
    println!("starts per structure: {counts:?}");
    let differing: Vec<_> = vanilla.iter().zip(&out).filter(|(expected, actual)| expected != actual).collect();
    for (expected, actual) in differing.iter().take(40) {
        println!("vanilla: {expected}\nours:    {actual}");
    }
    println!("{} of {} lines differ", differing.len(), vanilla.len());
    compare_lines(&vanilla, &out);
}
