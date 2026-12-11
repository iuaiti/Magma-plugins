use super::Level;
use super::chunk_reads::{Read, Trace};

#[derive(Clone, Copy, PartialEq, Eq)]
struct Stamp {
    level: usize,
    writes: u64,
    revision: u64,
}

const NEVER: Stamp = Stamp { level: 0, writes: 0, revision: 0 };

#[derive(Clone)]
pub struct Recall<K, T> {
    stamp: Stamp,
    key: K,
    trace: Trace,
    value: T,
}

impl Level {
    pub fn recall<K: PartialEq, T: Clone>(&self, memo: &mut Option<Box<Recall<K, T>>>, key: K, read: impl FnOnce() -> T) -> T {
        let stamp = Stamp { level: std::ptr::from_ref(self) as usize, writes: self.chunk_writes(), revision: self.chunk_map.revision() };
        if let Some(seen) = memo.as_deref()
            && seen.stamp == stamp
            && seen.key == key
        {
            self.replay(&seen.trace);
            return seen.value.clone();
        }
        let (value, trace) = self.chunk_reads.traced(read);
        let fresh = Recall { stamp: if trace.exact() { stamp } else { NEVER }, key, trace, value: value.clone() };
        match memo {
            Some(seen) => **seen = fresh,
            None => *memo = Some(Box::new(fresh)),
        }
        value
    }

    fn replay(&self, trace: &Trace) {
        for read in trace.reads() {
            match read {
                Read::Touch(chunk) => self.touch_chunk(chunk),
                Read::Peek(chunk, present) => self.chunk_reads.peek(chunk, present),
                Read::Miss(chunk) => self.chunk_reads.miss(chunk),
            }
        }
    }
}
