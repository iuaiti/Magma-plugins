use calcite_data::BlockState;

use crate::chunk::HeightmapKind;
use crate::random_state::RandomState;
use crate::terrain::NoiseGenerator;
use crate::volume::Volume;

const WAY_BELOW_MIN_Y: i32 = -2032 << 4;

#[derive(Clone)]
pub struct NoiseColumn {
    pub(crate) min_y: i32,
    pub(crate) blocks: Vec<Option<BlockState>>,
    pub(crate) fluid_updates: Vec<bool>,
    pub(crate) top_index: i32,
    pub(crate) gradient: [i32; 2],
}

impl NoiseColumn {
    pub fn new(min_y: i32, size_y: usize) -> NoiseColumn {
        NoiseColumn { min_y, blocks: vec![Some(BlockState::AIR); size_y], fluid_updates: vec![false; size_y], top_index: -1, gradient: [0, 0] }
    }

    pub fn min_y(&self) -> i32 {
        self.min_y
    }

    pub fn max_y(&self) -> i32 {
        self.min_y + self.blocks.len() as i32 - 1
    }

    pub fn block(&self, y: i32) -> Option<BlockState> {
        usize::try_from(y - self.min_y).ok().and_then(|index| self.blocks.get(index).copied()).unwrap_or(Some(BlockState::AIR))
    }

    pub fn is_solid(&self, y: i32) -> bool {
        self.block(y).is_none()
    }

    pub fn is_empty(&self, y: i32) -> bool {
        self.block(y) == Some(BlockState::AIR)
    }

    pub fn top_block_y(&self) -> i32 {
        self.min_y + self.top_index
    }

    pub fn find_top_solid_block_y(&self) -> i32 {
        (0..=self.top_index).rev().find(|&index| self.blocks[index as usize].is_none()).map_or(self.min_y - 1, |index| self.min_y + index)
    }

    pub(crate) fn ceiling_below(&self, index: i32) -> i32 {
        (0..index).rev().find(|&probe| self.blocks[probe as usize].is_some()).map_or(WAY_BELOW_MIN_Y, |probe| probe + 1)
    }

    fn set_non_empty(&mut self, y: i32, block: Option<BlockState>) {
        assert!(block != Some(BlockState::AIR), "Cannot set air");
        let index = y - self.min_y;
        self.blocks[index as usize] = block;
        self.top_index = self.top_index.max(index);
    }

    pub fn set_solid(&mut self, y: i32) {
        self.set_non_empty(y, None);
    }

    pub fn set_fluid(&mut self, y: i32, block: BlockState) {
        self.set_non_empty(y, Some(block));
    }

    pub fn first_free_height(&self, kind: HeightmapKind) -> i32 {
        match kind {
            HeightmapKind::WorldSurface | HeightmapKind::WorldSurfaceWg => self.top_block_y() + 1,
            _ => self.find_top_solid_block_y() + 1,
        }
    }
}

impl NoiseGenerator {
    pub fn base_height(&self, state: &RandomState, position: [i32; 2], level: [i32; 2], kind: HeightmapKind) -> i32 {
        self.base_column(state, position, level).first_free_height(kind)
    }

    pub fn base_column(&self, state: &RandomState, [x, z]: [i32; 2], [level_min_y, level_height]: [i32; 2]) -> NoiseColumn {
        let settings = self.settings();
        let min_y = settings.min_y.max(level_min_y);
        let height = (settings.min_y + settings.height).min(level_min_y + level_height) - min_y;
        if height <= 0 {
            return NoiseColumn::new(min_y, 0);
        }
        let volume = Volume::blocks([1, height, 1], [x, min_y, z]);
        let mut noise = self.noise_chunk_in(state, volume, None, None);
        let mut column = NoiseColumn::new(min_y, height as usize);
        noise.prepare_column(0, 0, &mut column);
        column
    }
}
