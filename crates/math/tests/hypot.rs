use calcite_parity::{compare_lines, double_bits, run_java};

#[test]
fn hypot_matches_strict_math() {
    let vanilla = run_java(env!("CARGO_MANIFEST_DIR"), "tests/HypotParity.java", &["2000000"], &[]);
    let ours: Vec<String> = vanilla
        .iter()
        .map(|line| {
            let (label, _) = line.split_once('=').expect("line has a value");
            let mut inputs = label.split(' ').skip(1).map(|bits| f64::from_bits(bits.parse::<i64>().expect("input is bits") as u64));
            let (x, y) = (inputs.next().expect("label has x"), inputs.next().expect("label has y"));
            format!("{label}={}", double_bits(calcite_math::hypot(x, y)))
        })
        .collect();
    compare_lines(&vanilla, &ours);
}
