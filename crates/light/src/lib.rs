//! Kilnlight lighting: pure, integer-only functions from (pixels, normal hints, lights, palette) to lit pixels.
//! Source pixels are never modified; every function returns a new buffer.

pub mod normals;
pub mod render;
pub mod shade;
pub mod snap;
