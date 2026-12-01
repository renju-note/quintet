#![warn(unreachable_pub)]

pub mod board;
pub mod mate;
pub mod wasm;

pub use mate::{solve, solve_with_stats};

mod feature;
