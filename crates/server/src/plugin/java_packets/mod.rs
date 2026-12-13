#![forbid(unsafe_code)]
#![deny(clippy::all)]

//! Frozen Pumpkin v0.1 packet values translated at the native Play wire boundary.

pub(crate) mod clientbound;
pub(crate) mod dynamic;
pub(crate) mod serverbound;
