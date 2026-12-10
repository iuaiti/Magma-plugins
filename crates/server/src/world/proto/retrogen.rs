use calcite_nbt::{Compound, Tag};
use calcite_worldgen::retrogen::Retrogen;

use crate::world::chunk_map::ChunkStatus;

pub const KEY: &str = "retrogen";
const TARGET: &str = "target_status";
const RERUN: &str = "statuses_to_rerun";
const BELOW_ZERO: &str = "has_below_zero_retrogen";
const MISSING_BEDROCK: &str = "missing_bedrock";

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct SavedRetrogen {
    pub target: ChunkStatus,
    rerun: Vec<ChunkStatus>,
    below_zero: bool,
    missing_bedrock: Vec<i64>,
}

fn non_empty_status(tag: &Tag) -> Option<ChunkStatus> {
    let Tag::String(name) = tag else {
        return None;
    };
    let named = match name.contains(':') {
        true => ChunkStatus::named(name),
        false => ChunkStatus::named(&format!("minecraft:{name}")),
    };
    named.filter(|&status| status != ChunkStatus::Empty)
}

impl SavedRetrogen {
    pub fn read(nbt: &Compound) -> Option<SavedRetrogen> {
        let saved = nbt.compound(KEY)?;
        let target = non_empty_status(saved.get(TARGET)?)?;
        let Some(Tag::List(rerun)) = saved.get(RERUN) else {
            return None;
        };
        let rerun = rerun.iter().map(non_empty_status).collect::<Option<Vec<_>>>()?;
        let below_zero = match saved.get(BELOW_ZERO) {
            None => false,
            Some(tag) => tag.long_value()? != 0,
        };
        let mut missing_bedrock = saved.get(MISSING_BEDROCK).and_then(longs).unwrap_or_default();
        while missing_bedrock.last() == Some(&0) {
            missing_bedrock.pop();
        }
        Some(SavedRetrogen { target, rerun, below_zero, missing_bedrock })
    }

    pub fn write(&self, tag: &mut Compound) {
        let mut saved = Compound::new();
        saved.insert(TARGET.to_owned(), Tag::String(self.target.name().to_owned()));
        saved.insert(RERUN.to_owned(), Tag::List(self.rerun.iter().map(|status| Tag::String(status.name().to_owned())).collect()));
        if self.below_zero {
            saved.insert(BELOW_ZERO.to_owned(), Tag::Byte(1));
        }
        if !self.missing_bedrock.is_empty() {
            saved.insert(MISSING_BEDROCK.to_owned(), Tag::LongArray(self.missing_bedrock.clone()));
        }
        tag.insert(KEY.to_owned(), Tag::Compound(saved));
    }

    pub fn raw(&self) -> Retrogen {
        Retrogen::new(self.missing_bedrock.iter().map(|&word| word as u64).collect())
    }

    pub fn next_status(&self, mut status: ChunkStatus) -> ChunkStatus {
        while status < self.target {
            let Some(next) = status.next() else {
                return status;
            };
            if self.rerun.contains(&next) {
                return status;
            }
            status = next;
        }
        self.target
    }

    pub fn keeps_light(&self) -> bool {
        self.target >= ChunkStatus::InitializeLight && !self.rerun.contains(&ChunkStatus::InitializeLight)
    }
}

fn longs(tag: &Tag) -> Option<Vec<i64>> {
    match tag {
        Tag::LongArray(longs) => Some(longs.clone()),
        Tag::IntArray(ints) => Some(ints.iter().map(|&int| i64::from(int)).collect()),
        Tag::ByteArray(bytes) => Some(bytes.iter().map(|&byte| i64::from(byte)).collect()),
        Tag::List(list) => list.iter().map(Tag::long_value).collect(),
        _ => None,
    }
}
