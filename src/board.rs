mod area;
mod bits;
#[allow(clippy::module_inception)]
mod board;
mod error;
mod forbidden;
mod grid;
mod line;
mod player;
mod point;
mod row;
mod segment;
mod shape;
mod zobrist;

pub use area::{Area, AreaPoints};
pub use board::Board;
pub use error::ParseError;
pub use forbidden::ForbiddenKind;
pub use line::Line;
pub use player::Player;
pub use point::{Direction, Index, POINT_COUNT, Point, Points, SIZE};
pub use row::{Row, RowKind};
pub use segment::Segment;
pub use shape::Shape;

pub(crate) use bits::Bits;
pub(crate) use grid::{Grid, LINE_COUNT};
pub(crate) use segment::FIVE;
pub(crate) use shape::line_shapes;
// Search-key helpers: the turn, a search's attacker and the VCT search's
// threat limit are not properties of the board, so the mate solvers mix them
// into the position hash themselves.
pub(crate) use zobrist::{apply_attacker, apply_limit, apply_move, apply_threat_limit, apply_turn};
