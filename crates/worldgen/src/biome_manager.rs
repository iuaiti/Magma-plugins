use sha2::{Digest, Sha256};

use crate::biome::{Biome, biome_names};

const MULTIPLIER: i64 = 6_364_136_223_846_793_005;
const INCREMENT: i64 = 1_442_695_040_888_963_407;
const CORNERS: i32 = 8;
const FIDDLE_RANGE: i64 = 1024;
const FIDDLE_SCALE: f64 = 0.9;
const WORD_BITS: usize = 64;

#[derive(Clone, PartialEq, Eq)]
pub struct BiomeMask(Box<[u64]>);

impl BiomeMask {
    pub fn empty() -> BiomeMask {
        BiomeMask(vec![0; biome_names().len().div_ceil(WORD_BITS)].into_boxed_slice())
    }

    pub fn all() -> BiomeMask {
        BiomeMask(vec![u64::MAX; biome_names().len().div_ceil(WORD_BITS)].into_boxed_slice())
    }

    pub fn of(biomes: impl IntoIterator<Item = Biome>) -> BiomeMask {
        let mut mask = BiomeMask::empty();
        for biome in biomes {
            mask.insert(biome);
        }
        mask
    }

    pub fn insert(&mut self, biome: Biome) {
        let biome = usize::from(biome);
        self.0[biome / WORD_BITS] |= 1 << (biome % WORD_BITS);
    }

    pub fn has(&self, biome: Biome) -> bool {
        let biome = usize::from(biome);
        self.0.get(biome / WORD_BITS).is_some_and(|word| word & (1 << (biome % WORD_BITS)) != 0)
    }

    pub fn intersects(&self, other: &BiomeMask) -> bool {
        self.0.iter().zip(other.0.iter()).any(|(word, other)| word & other != 0)
    }

    pub fn is_within(&self, other: &BiomeMask) -> bool {
        self.0.iter().enumerate().all(|(index, word)| word & !other.0.get(index).copied().unwrap_or(0) == 0)
    }
}

pub fn obfuscate_seed(seed: i64) -> i64 {
    let digest = Sha256::digest(seed.to_le_bytes());
    i64::from_le_bytes(digest[..8].try_into().expect("a SHA-256 digest has 32 bytes"))
}

#[derive(Clone, Copy, Default)]
struct Remembered {
    filled: bool,
    block: [i32; 3],
    seed: i64,
    quart: [i32; 3],
}

const REMEMBERED: usize = 4096;

thread_local! {
    static REMEMBERED_QUARTS: std::cell::RefCell<Box<[Remembered]>> = std::cell::RefCell::new(vec![Remembered::default(); REMEMBERED].into_boxed_slice());
}

pub fn remembered_zoomed_quart(block: [i32; 3], seed: i64) -> [i32; 3] {
    let [x, y, z] = block;
    let mixed = (x.wrapping_mul(73_856_093) ^ y.wrapping_mul(19_349_663) ^ z.wrapping_mul(83_492_791)) as u32;
    let slot = mixed as usize % REMEMBERED;
    REMEMBERED_QUARTS.with(|remembered| {
        let mut remembered = remembered.borrow_mut();
        let entry = &mut remembered[slot];
        if !(entry.filled && entry.block == block && entry.seed == seed) {
            *entry = Remembered { filled: true, block, seed, quart: zoomed_quart(block, seed) };
        }
        entry.quart
    })
}

pub fn zoomed_quart([x, y, z]: [i32; 3], seed: i64) -> [i32; 3] {
    let shifted = [x - 2, y - 2, z - 2];
    let parent = shifted.map(|value| value >> 2);
    let fraction = shifted.map(|value| f64::from(value & 3) / 4.0);
    let mut closest = 0;
    let mut closest_distance = f64::INFINITY;
    for corner in 0..CORNERS {
        let even = [corner & 4 == 0, corner & 2 == 0, corner & 1 == 0];
        let cell = [0, 1, 2].map(|axis| parent[axis] + i32::from(!even[axis]));
        let offset = [0, 1, 2].map(|axis| if even[axis] { fraction[axis] } else { fraction[axis] - 1.0 });
        let distance = fiddled_distance(seed, cell, offset);
        if closest_distance > distance {
            closest = corner;
            closest_distance = distance;
        }
    }
    [
        parent[0] + i32::from(closest & 4 != 0),
        parent[1] + i32::from(closest & 2 != 0),
        parent[2] + i32::from(closest & 1 != 0),
    ]
}

fn next(value: i64, addend: i64) -> i64 {
    value
        .wrapping_mul(value.wrapping_mul(MULTIPLIER).wrapping_add(INCREMENT))
        .wrapping_add(addend)
}

fn fiddled_distance(seed: i64, cell: [i32; 3], [dx, dy, dz]: [f64; 3]) -> f64 {
    let [fiddle_x, fiddle_y, fiddle_z] = fiddles(seed, cell);
    square(dz + fiddle_z) + square(dy + fiddle_y) + square(dx + fiddle_x)
}

pub(crate) fn fiddles(seed: i64, [x, y, z]: [i32; 3]) -> [f64; 3] {
    let mut value = seed;
    for coordinate in [x, y, z, x, y, z] {
        value = next(value, i64::from(coordinate));
    }
    let fiddle_x = fiddle(value);
    value = next(value, seed);
    let fiddle_y = fiddle(value);
    value = next(value, seed);
    [fiddle_x, fiddle_y, fiddle(value)]
}

fn fiddle(value: i64) -> f64 {
    let uniform = (value >> 24).rem_euclid(FIDDLE_RANGE) as f64 / FIDDLE_RANGE as f64;
    (uniform - 0.5) * FIDDLE_SCALE
}

pub(crate) fn square(value: f64) -> f64 {
    value * value
}
