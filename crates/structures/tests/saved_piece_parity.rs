use calcite_brigadier::StringReader;
use calcite_nbt::Tag;
use calcite_parity::{compare_lines, run_java};
use calcite_structures::definition::structure_index;
use calcite_structures::{Problem, StructureStart};

const CASES: &str = include_str!("saved_pieces.snbt");
const ERROR: &str = "ERROR]: ";
const PRINTED: &str = "INFO]: [STDOUT]: ";

fn without_identity(line: String) -> String {
    match (line.find('@'), line.find(" had no pieces")) {
        (Some(at), Some(end)) if at < end => format!("{}@identity{}", &line[..at], &line[end..]),
        _ => line,
    }
}

fn ours() -> Vec<String> {
    let mut out = Vec::new();
    for (index, line) in CASES.lines().enumerate() {
        let Ok(Tag::Compound(tag)) = calcite_snbt::parse::<calcite_snbt::Problem>(&mut StringReader::new(line)) else {
            panic!("case {index} is a compound");
        };
        out.push(format!("case {index} loads"));
        let mut problems = Vec::new();
        let id = tag.string("id").expect("every case names its structure");
        let structure = structure_index(id).unwrap_or_else(|| panic!("case {index} names a known structure"));
        let start = StructureStart::load(structure, &tag, 0, &mut problems);
        for problem in problems {
            match problem {
                Problem::Error(message) => out.push(without_identity(format!("error {message}"))),
                Problem::Warning(message) => out.push(format!("warning {message}")),
            }
        }
        let chunk = [tag.int("ChunkX").unwrap_or(0), tag.int("ChunkZ").unwrap_or(0)];
        out.push(format!("case {index} saved {}", start.map_or_else(|| "nothing".to_owned(), |start| start.save(chunk).to_string())));
    }
    out
}

fn vanilla() -> Vec<String> {
    run_java(env!("CARGO_MANIFEST_DIR"), "tests/SavedPieceParity.java", &[], CASES.as_bytes())
        .into_iter()
        .filter_map(|line| match line.split_once(ERROR) {
            Some((_, message)) => Some(without_identity(format!("error {message}"))),
            None => line.split_once(PRINTED).map(|(_, printed)| printed.to_owned()),
        })
        .collect()
}

#[test]
fn saved_pieces_load_like_vanilla() {
    calcite_parity::install_reference();
    calcite_registries::install_vanilla();
    let (vanilla, ours) = (vanilla(), ours());
    for (expected, actual) in vanilla.iter().zip(&ours).filter(|(expected, actual)| expected != actual) {
        println!("vanilla: {expected}\nours:    {actual}");
    }
    assert_eq!(vanilla.len(), ours.len(), "vanilla printed {} lines and ours {}", vanilla.len(), ours.len());
    compare_lines(&vanilla, &ours);
}
