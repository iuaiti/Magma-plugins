#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Volume {
    pub size_x: i32,
    pub size_y: i32,
    pub size_z: i32,
    pub min_x: i32,
    pub min_y: i32,
    pub min_z: i32,
    pub step_x: i32,
    pub step_y: i32,
    pub step_z: i32,
}

impl Volume {
    pub fn blocks(size: [i32; 3], min: [i32; 3]) -> Volume {
        Volume::stepped(size, min, [1, 1, 1])
    }

    pub fn stepped(size: [i32; 3], min: [i32; 3], step: [i32; 3]) -> Volume {
        assert!(
            size.iter().all(|&size| size > 0),
            "Size must be positive, was: {}x{}x{}",
            size[0],
            size[1],
            size[2]
        );
        assert!(
            step.iter().all(|&step| step > 0),
            "Step must be positive, was: {}; {}; {}",
            step[0],
            step[1],
            step[2]
        );
        Volume {
            size_x: size[0],
            size_y: size[1],
            size_z: size[2],
            min_x: min[0],
            min_y: min[1],
            min_z: min[2],
            step_x: step[0],
            step_y: step[1],
            step_z: step[2],
        }
    }

    pub fn len(&self) -> usize {
        (self.size_x * self.size_y * self.size_z) as usize
    }

    pub fn is_empty(&self) -> bool {
        self.len() == 0
    }

    pub fn index(&self, x: i32, y: i32, z: i32) -> usize {
        (y + (z + x * self.size_z) * self.size_y) as usize
    }

    pub fn stride_x(&self) -> usize {
        (self.size_z * self.size_y) as usize
    }

    pub fn stride_z(&self) -> usize {
        self.size_y as usize
    }

    pub fn fits_on_grid(&self, step: [i32; 3]) -> bool {
        (self.size_x == 1 || self.step_x % step[0] == 0)
            && (self.size_y == 1 || self.step_y % step[1] == 0)
            && (self.size_z == 1 || self.step_z % step[2] == 0)
            && self.min_x.rem_euclid(step[0]) == 0
            && self.min_y.rem_euclid(step[1]) == 0
            && self.min_z.rem_euclid(step[2]) == 0
    }

    pub fn block_x(&self, x: i32) -> i32 {
        self.min_x.wrapping_add(x.wrapping_mul(self.step_x))
    }

    pub fn block_y(&self, y: i32) -> i32 {
        self.min_y.wrapping_add(y.wrapping_mul(self.step_y))
    }

    pub fn block_z(&self, z: i32) -> i32 {
        self.min_z.wrapping_add(z.wrapping_mul(self.step_z))
    }

    pub fn max_x(&self) -> i32 {
        self.block_x(self.size_x - 1)
    }

    pub fn max_y(&self) -> i32 {
        self.block_y(self.size_y - 1)
    }

    pub fn max_z(&self) -> i32 {
        self.block_z(self.size_z - 1)
    }

    pub fn index_of_block(&self, x: i32, y: i32, z: i32) -> Option<usize> {
        let relative_x = x.wrapping_sub(self.min_x);
        let relative_y = y.wrapping_sub(self.min_y);
        let relative_z = z.wrapping_sub(self.min_z);
        if self.step_x == 1 && self.step_y == 1 && self.step_z == 1 {
            let inside = relative_x >= 0
                && relative_y >= 0
                && relative_z >= 0
                && relative_x < self.size_x
                && relative_y < self.size_y
                && relative_z < self.size_z;
            return inside.then(|| self.index(relative_x, relative_y, relative_z));
        }
        let inside = relative_x >= 0
            && relative_y >= 0
            && relative_z >= 0
            && relative_x < self.size_x.wrapping_mul(self.step_x)
            && relative_y < self.size_y.wrapping_mul(self.step_y)
            && relative_z < self.size_z.wrapping_mul(self.step_z)
            && relative_x.rem_euclid(self.step_x) == 0
            && relative_y.rem_euclid(self.step_y) == 0
            && relative_z.rem_euclid(self.step_z) == 0;
        inside.then(|| {
            self.index(
                relative_x.div_euclid(self.step_x),
                relative_y.div_euclid(self.step_y),
                relative_z.div_euclid(self.step_z),
            )
        })
    }
}
