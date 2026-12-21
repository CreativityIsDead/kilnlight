//! Kilnlight lighting: pure, integer-only functions from (pixels, normal hints, lights, palette) to lit pixels.
//! Source pixels are never modified; every function returns a new buffer.

pub mod bloom;
pub mod color_oklab;
pub mod dither;
pub mod dust;
pub mod haze;
pub mod normals;
pub mod passes;
pub mod presets;
pub mod render;
pub mod rim;
pub mod shade;
pub mod shadow;
pub mod shafts;
pub mod snap;
