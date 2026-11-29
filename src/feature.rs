/// [`Area`](crate::board::Area) now lives in [`board`](crate::board); this
/// is its old path.
pub mod area {
    pub use crate::board::{Area, AreaPoints};
}
pub mod shape;
pub mod stale;
pub mod sword;
