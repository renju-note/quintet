#![warn(unreachable_pub)]

pub mod board;
pub mod mate;

mod feature;
// The JS API, not part of the Rust one: built for wasm only, and natively
// for its tests. Its items are `pub` for `wasm-bindgen`.
#[cfg(any(target_arch = "wasm32", test))]
#[allow(unreachable_pub)]
mod wasm;
