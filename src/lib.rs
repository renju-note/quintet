#![warn(unreachable_pub)]

pub mod board;
pub mod mate;
pub mod wasm;

mod feature;

pub use mate::{solve, solve_with_stats};
