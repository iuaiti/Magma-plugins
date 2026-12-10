pub fn floor_f32(value: f32) -> i32 {
    let truncated = value as i32;
    if value < truncated as f32 { truncated - 1 } else { truncated }
}
