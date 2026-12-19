//! Viewer/editor session. `session` is plain Rust, tested natively; `bindings` exposes it to JavaScript.

#[cfg(target_arch = "wasm32")]
mod bindings;
pub mod session;
