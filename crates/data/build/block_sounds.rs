use std::env;
use std::fmt::Write;
use std::path::Path;

use serde_json::{Map, Value};

use crate::extractor::Extraction;
use crate::read_json;

pub const EXTRACTION: Extraction = Extraction { source: "build/BlockSounds.java", outputs: &["block_sounds.json"] };
const NO_SET: &str = "u16::MAX";

pub fn generate(
    state_count: usize,
    out: &mut String,
) {
    let out_dir = env::var("OUT_DIR").expect("cargo sets OUT_DIR");
    let extracted = Path::new(&out_dir).join(EXTRACTION.outputs[0]);
    let sounds: Map<String, Value> = read_json(&extracted);
    let sets: Vec<String> = sounds["sets"]
        .as_array()
        .expect("sound sets are a list")
        .iter()
        .map(|set| format!("{:?}", set.as_str().expect("a sound set is its key")))
        .collect();
    assert!(sets.len() < usize::from(u16::MAX), "sound set ids fit a u16 below the empty marker");
    let states: Vec<String> = sounds["states"]
        .as_array()
        .expect("sound states are a list")
        .iter()
        .map(|state| match state.as_i64().expect("a sound state is a set index") {
            -1 => NO_SET.to_owned(),
            index => index.to_string(),
        })
        .collect();
    assert_eq!(
        states.len(),
        state_count,
        "the sound extractor and blocks.json disagree on the state count"
    );
    writeln!(
        out,
        "pub static SOUND_SET_KEYS: [&str; {}] = [{}];",
        sets.len(),
        sets.join(",")
    )
    .unwrap();
    writeln!(
        out,
        "pub static STATE_SOUND_SETS: [u16; {}] = [{}];",
        states.len(),
        states.join(",")
    )
    .unwrap();
}
