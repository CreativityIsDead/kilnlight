//! Kilnlight studio: deterministic blueprint → layered `.kiln` scene tooling. No model, network or clock.

mod aim;
pub mod animate;
pub mod blueprint;
pub mod build;
mod checks;
pub mod critic;
pub mod error;
pub mod eval_calibrate;
pub mod generators;
pub mod hash;
pub mod look;
pub mod next;
mod num;
pub mod patch;
pub mod plan_check;
pub mod quantize;
pub mod repair_scene;
pub mod research;
pub mod rig;
pub mod run;
pub mod scene;
mod staging;
mod tint;
pub mod validate;
pub mod validate_scene;
