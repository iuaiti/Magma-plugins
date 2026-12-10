pub const DESTROY_BLOCK: i32 = 2001;
const DESTROY_BLOCK_SILENTLY: i32 = 2014;

pub fn destroyed_by(silent: bool) -> i32 {
    if silent { DESTROY_BLOCK_SILENTLY } else { DESTROY_BLOCK }
}
