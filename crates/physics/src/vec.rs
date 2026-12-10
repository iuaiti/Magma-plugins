use calcite_data::Direction;

pub fn add(first: [f64; 3], second: [f64; 3]) -> [f64; 3] {
    [first[0] + second[0], first[1] + second[1], first[2] + second[2]]
}

pub fn subtract(first: [f64; 3], second: [f64; 3]) -> [f64; 3] {
    [first[0] - second[0], first[1] - second[1], first[2] - second[2]]
}

pub fn scale(vector: [f64; 3], factor: f64) -> [f64; 3] {
    [vector[0] * factor, vector[1] * factor, vector[2] * factor]
}

pub fn length_squared(vector: [f64; 3]) -> f64 {
    vector[0] * vector[0] + vector[1] * vector[1] + vector[2] * vector[2]
}

pub fn horizontal_squared(vector: [f64; 3]) -> f64 {
    vector[0] * vector[0] + vector[2] * vector[2]
}

pub fn distance_squared(first: [f64; 3], second: [f64; 3]) -> f64 {
    length_squared(subtract(first, second))
}

pub fn approximate_nearest([x, y, z]: [f64; 3]) -> Direction {
    let (x, y, z) = (x as f32, y as f32, z as f32);
    let mut nearest = Direction::North;
    let mut highest = f32::NEG_INFINITY;
    for direction in Direction::ALL {
        let [nx, ny, nz] = direction.offset().map(|step| step as f32);
        let dot = x * nx + y * ny + z * nz;
        if dot > highest {
            highest = dot;
            nearest = direction;
        }
    }
    nearest
}
