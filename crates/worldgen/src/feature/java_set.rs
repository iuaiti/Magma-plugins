mod tree;

pub(super) const NIL: u32 = u32::MAX;
const DEFAULT_CAPACITY: usize = 16;
const TREEIFY_THRESHOLD: usize = 8;
const MIN_TREEIFY_CAPACITY: usize = 64;

#[derive(Clone, Copy)]
struct Node {
    pos: [i32; 3],
    hash: i32,
    next: u32,
    prev: u32,
    parent: u32,
    left: u32,
    right: u32,
    red: bool,
    tree: bool,
}

#[derive(Default)]
pub struct PosSet {
    table: Vec<u32>,
    nodes: Vec<Node>,
    size: usize,
    threshold: usize,
}

fn spread([x, y, z]: [i32; 3]) -> i32 {
    let hash = y.wrapping_add(z.wrapping_mul(31)).wrapping_mul(31).wrapping_add(x);
    hash ^ ((hash as u32) >> 16) as i32
}

impl PosSet {
    pub fn is_empty(&self) -> bool {
        self.size == 0
    }

    fn bucket(&self, hash: i32) -> usize {
        hash as u32 as usize & (self.table.len() - 1)
    }

    pub fn contains(&self, pos: [i32; 3]) -> bool {
        self.find(pos, spread(pos)) != NIL
    }

    fn find(&self, pos: [i32; 3], hash: i32) -> u32 {
        if self.table.is_empty() {
            return NIL;
        }
        let mut node = self.table[self.bucket(hash)];
        if node != NIL && self.nodes[node as usize].tree {
            return self.find_tree(self.root(node), hash, pos);
        }
        while node != NIL {
            let entry = &self.nodes[node as usize];
            if entry.hash == hash && entry.pos == pos {
                return node;
            }
            node = entry.next;
        }
        NIL
    }

    fn allocate(&mut self, pos: [i32; 3], hash: i32, tree: bool) -> u32 {
        let node = Node { pos, hash, next: NIL, prev: NIL, parent: NIL, left: NIL, right: NIL, red: false, tree };
        self.nodes.push(node);
        (self.nodes.len() - 1) as u32
    }

    pub fn insert(&mut self, pos: [i32; 3]) -> bool {
        let hash = spread(pos);
        if self.table.is_empty() {
            self.resize();
        }
        let bucket = self.bucket(hash);
        let first = self.table[bucket];
        if first == NIL {
            let node = self.allocate(pos, hash, false);
            self.table[bucket] = node;
        } else if self.nodes[first as usize].hash == hash && self.nodes[first as usize].pos == pos {
            return false;
        } else if self.nodes[first as usize].tree {
            if !self.put_tree(bucket, hash, pos) {
                return false;
            }
        } else {
            let mut last = first;
            let mut bin_count = 0;
            loop {
                let next = self.nodes[last as usize].next;
                if next == NIL {
                    let node = self.allocate(pos, hash, false);
                    self.nodes[last as usize].next = node;
                    self.nodes[node as usize].prev = last;
                    if bin_count >= TREEIFY_THRESHOLD - 1 {
                        self.treeify_bin(hash);
                    }
                    break;
                }
                let entry = &self.nodes[next as usize];
                if entry.hash == hash && entry.pos == pos {
                    return false;
                }
                last = next;
                bin_count += 1;
            }
        }
        self.size += 1;
        if self.size > self.threshold {
            self.resize();
        }
        true
    }

    fn treeify_bin(&mut self, hash: i32) {
        if self.table.len() < MIN_TREEIFY_CAPACITY {
            self.resize();
            return;
        }
        let bucket = self.bucket(hash);
        let mut node = self.table[bucket];
        while node != NIL {
            self.nodes[node as usize].tree = true;
            node = self.nodes[node as usize].next;
        }
        self.treeify(bucket);
    }

    fn resize(&mut self) {
        let old_capacity = self.table.len();
        let capacity = if old_capacity == 0 { DEFAULT_CAPACITY } else { old_capacity * 2 };
        self.threshold = capacity / 4 * 3;
        let old = std::mem::replace(&mut self.table, vec![NIL; capacity]);
        for (index, first) in old.into_iter().enumerate() {
            if first == NIL {
                continue;
            }
            if self.nodes[first as usize].next == NIL {
                let bucket = self.bucket(self.nodes[first as usize].hash);
                self.table[bucket] = first;
                continue;
            }
            let tree = self.nodes[first as usize].tree;
            let [low, high] = self.split_chain(first, old_capacity);
            for (head, at) in [(low, index), (high, index + old_capacity)] {
                if head.0 == NIL {
                    continue;
                }
                self.table[at] = head.0;
                if !tree {
                    continue;
                }
                if head.1 <= 6 {
                    self.untreeify(head.0);
                } else if low.0 != NIL && high.0 != NIL {
                    self.treeify(at);
                }
            }
        }
    }

    fn split_chain(&mut self, first: u32, bit: usize) -> [(u32, usize); 2] {
        let mut heads = [(NIL, 0); 2];
        let mut tails = [NIL; 2];
        let mut node = first;
        while node != NIL {
            let next = self.nodes[node as usize].next;
            let side = usize::from(self.nodes[node as usize].hash as u32 as usize & bit != 0);
            self.nodes[node as usize].next = NIL;
            self.nodes[node as usize].prev = tails[side];
            if tails[side] == NIL {
                heads[side].0 = node;
            } else {
                self.nodes[tails[side] as usize].next = node;
            }
            tails[side] = node;
            heads[side].1 += 1;
            node = next;
        }
        heads
    }

    fn untreeify(&mut self, mut node: u32) {
        while node != NIL {
            let entry = &mut self.nodes[node as usize];
            entry.tree = false;
            entry.parent = NIL;
            entry.left = NIL;
            entry.right = NIL;
            entry.red = false;
            node = entry.next;
        }
    }

    pub fn iter(&self) -> impl Iterator<Item = [i32; 3]> + '_ {
        self.table
            .iter()
            .flat_map(move |&first| {
                std::iter::successors(Some(first).filter(|&node| node != NIL), move |&node| {
                    Some(self.nodes[node as usize].next).filter(|&next| next != NIL)
                })
            })
            .map(move |node| self.nodes[node as usize].pos)
    }

    pub fn to_vec(&self) -> Vec<[i32; 3]> {
        self.iter().collect()
    }
}
