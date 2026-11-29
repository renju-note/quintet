#![warn(unreachable_pub)]

pub mod board;
mod feature;
pub mod mate;
pub mod wasm;

pub use mate::{solve, solve_with_stats};
