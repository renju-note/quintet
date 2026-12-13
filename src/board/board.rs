use super::error::ParseError;
use super::forbidden::*;
use super::grid::*;
use super::line::*;
use super::player::*;
use super::point::*;
use super::row::*;
use super::shape::Shape;
use super::zobrist;
use std::fmt;
use std::str::FromStr;

#[derive(Clone)]
pub struct Board {
    grid: Grid,
    z_hash: u64,
}

impl Board {
    pub fn new() -> Self {
        Self::from_grid(Grid::new(), zobrist::empty())
    }

    pub fn from_stones(blacks: &Points, whites: &Points) -> Self {
        let grid = Grid::from_stones(blacks, whites);
        let z_hash = zobrist::from_stones(blacks, whites);
        Self::from_grid(grid, z_hash)
    }

    fn from_grid(grid: Grid, z_hash: u64) -> Self {
        Self { grid, z_hash }
    }

    pub fn put(&mut self, r: Player, p: Point) {
        // Only the hash has to be told about a stone that was already here:
        // `Grid::put` sets this player's bit and clears the other's, so
        // it overwrites whatever was there by itself. Taking the stone off
        // first meant writing all four lines twice, at every move a search
        // makes.
        if let Some(previous) = self.stone(p) {
            self.update_z_hash(previous, p);
        }
        self.grid.put(r, p);
        self.update_z_hash(r, p);
    }

    pub fn remove(&mut self, p: Point) {
        if let Some(r) = self.stone(p) {
            self.update_z_hash(r, p)
        }
        self.grid.remove(p);
    }

    pub fn with_stone(&self, r: Player, p: Point) -> Self {
        let mut result = self.clone();
        result.put(r, p);
        result
    }

    pub fn without_stone(&self, p: Point) -> Self {
        let mut result = self.clone();
        result.remove(p);
        result
    }

    pub fn stone(&self, p: Point) -> Option<Player> {
        self.grid.stone(p)
    }

    pub fn stones(&self, r: Player) -> impl Iterator<Item = Point> + '_ {
        self.grid.stones(r)
    }

    pub fn empty_points(&self) -> impl Iterator<Item = Point> + '_ {
        self.grid.empty_points()
    }

    pub fn neighbors(
        &self,
        p: Point,
        distance: u8,
        only_empty: bool,
    ) -> impl Iterator<Item = Point> + '_ {
        self.grid.neighbors(p, distance, only_empty)
    }

    /// Line `i` in direction `d` ([`Index`]), or `None` for the diagonals
    /// shorter than five, which are not stored.
    pub fn line(&self, d: Direction, i: u8) -> Option<&Line> {
        self.grid.line(d, i)
    }

    /// The line through `p` in direction `d`; `p` is its cell
    /// `p.to_index(d).j`.
    pub fn line_on(&self, p: Point, d: Direction) -> Option<&Line> {
        self.grid.line_on(p, d)
    }

    /// Every stored line as `(d, i, line)`, direction by direction in the
    /// order of [`Direction::ALL`], `i` ascending.
    pub fn lines(&self) -> impl Iterator<Item = (Direction, u8, &Line)> {
        self.grid.lines()
    }

    /// The stored lines through `p`, as `(d, i, line)`.
    pub fn lines_on(&self, p: Point) -> impl Iterator<Item = (Direction, u8, &Line)> {
        self.grid.lines_on(p)
    }

    /// `r`'s rows of kind `k` on the board. As for [`Self::rows_on`], two
    /// `Four` rows can share their eye.
    pub fn rows(&self, r: Player, k: RowKind) -> impl Iterator<Item = Row> + '_ {
        self.grid.rows(r, k)
    }

    /// `r`'s rows of kind `k` through `p`.
    ///
    /// One row per segment, so a count of `Four` rows is not a count of
    /// fours: White's `xxxx.x` has two segments scoring 4 with the same eye,
    /// which makes six. To count the points that complete a five, use
    /// [`Self::four_eyes_on`].
    pub fn rows_on(&self, p: Point, r: Player, k: RowKind) -> impl Iterator<Item = Row> + '_ {
        self.grid.rows_on(p, r, k)
    }

    /// The eyes of `r`'s fours through `p`, line by line: the points
    /// where `r` makes a five, each once per line.
    ///
    /// Two lines through `p` share no point but `p`, so the points are
    /// distinct when `p` holds a stone. Two of them mean `r` has two ways to
    /// a five, a double four or a straight four.
    pub fn four_eyes_on(&self, p: Point, r: Player) -> impl Iterator<Item = Point> + '_ {
        self.grid.four_eyes_on(p, r)
    }

    /// What `r` would make on the line through `p` in direction `d` by
    /// playing at `p`, which must be empty: the strongest [`Shape`] that
    /// applies. A diagonal shorter than five holds no five, so every point
    /// on it is [`Shape::Dead`] that way.
    ///
    /// ```
    /// use quintet::board::{Board, Direction, Player, Shape};
    ///
    /// let board: Board = "H8,A1,I8,A2,J8".parse().unwrap();
    /// let k8 = "K8".parse().unwrap();
    /// assert_eq!(board.shape_at(k8, Direction::Horizontal, Player::Black), Shape::Straight);
    /// assert_eq!(board.shape_at(k8, Direction::Vertical, Player::Black), Shape::Nothing);
    /// ```
    pub fn shape_at(&self, p: Point, d: Direction, r: Player) -> Shape {
        let index = p.to_index(d);
        match self.line(d, index.i) {
            Some(line) => Shape::at(line, index.j, r),
            None => Shape::Dead,
        }
    }

    pub fn to_pretty_string(&self) -> String {
        self.grid.to_pretty_string()
    }

    pub fn forbidden_points(&self) -> Vec<(ForbiddenKind, Point)> {
        forbidden_points(&self.grid)
    }

    pub fn forbidden_strict(&self, p: Point) -> Option<ForbiddenKind> {
        forbidden_strict(&self.grid, p)
    }

    pub fn forbidden(&self, p: Point) -> Option<ForbiddenKind> {
        forbidden(&self.grid, p)
    }

    pub fn zobrist_hash(&self) -> u64 {
        self.z_hash
    }

    fn update_z_hash(&mut self, r: Player, p: Point) {
        self.z_hash = zobrist::apply_move(self.z_hash, r, p);
    }
}

impl Default for Board {
    fn default() -> Self {
        Self::new()
    }
}

impl fmt::Display for Board {
    fn fmt(&self, f: &mut fmt::Formatter) -> fmt::Result {
        f.write_str(&self.grid.to_string())
    }
}

impl FromStr for Board {
    type Err = ParseError;

    fn from_str(s: &str) -> Result<Self, Self::Err> {
        let grid = s.parse::<Grid>()?;
        let blacks = grid.stones(Black).collect();
        let whites = grid.stones(White).collect();
        let z_hash = zobrist::from_stones(&Points(blacks), &Points(whites));

        Ok(Self::from_grid(grid, z_hash))
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// The hash is kept up to date move by move; it has to stay the hash
    /// of the stones on the board, however they got there.
    fn assert_hash_is_of_the_stones(board: &Board) {
        let blacks = Points(board.stones(Black).collect());
        let whites = Points(board.stones(White).collect());
        let from_scratch = Board::from_stones(&blacks, &whites);
        assert_eq!(board.zobrist_hash(), from_scratch.zobrist_hash());
    }

    /// `shape_at` is `Shape::at` on the line through the point, and a
    /// diagonal too short to hold a five is dead everywhere.
    #[test]
    fn test_shape_at() {
        use crate::board::Shape;
        let board: Board = "F6,A1,G7,A2,H8,O15".parse().unwrap();
        for p in board.empty_points() {
            for d in Direction::ALL {
                for r in [Black, White] {
                    let index = p.to_index(d);
                    let expected = board
                        .line(d, index.i)
                        .map_or(Shape::Dead, |line| Shape::at(line, index.j, r));
                    assert_eq!(board.shape_at(p, d, r), expected, "{p} {d:?} {r:?}");
                }
            }
        }
        // F6-G7-H8 is Black's three on the long diagonal: I9 makes it open.
        let i9 = "I9".parse().unwrap();
        assert_eq!(
            board.shape_at(i9, Direction::Ascending, Black),
            Shape::Straight
        );
        // B1 and A2 make a diagonal of two cells.
        let b1 = "B1".parse().unwrap();
        assert_eq!(
            board.shape_at(b1, Direction::Descending, Black),
            Shape::Dead
        );
    }

    #[test]
    fn test_zobrist_hash() {
        let mut board = Board::new();
        let empty = board.zobrist_hash();

        board.put(Black, Point(7, 7));
        board.put(White, Point(8, 8));
        board.put(Black, Point(9, 8));
        assert_hash_is_of_the_stones(&board);
        let three_stones = board.zobrist_hash();
        assert_ne!(three_stones, empty);

        // Taking a stone off and putting it back restores the hash.
        board.remove(Point(8, 8));
        assert_hash_is_of_the_stones(&board);
        assert_ne!(board.zobrist_hash(), three_stones);
        board.put(White, Point(8, 8));
        assert_eq!(board.zobrist_hash(), three_stones);

        // Putting over a stone replaces it, in the hash too.
        board.put(White, Point(7, 7));
        assert_eq!(board.stone(Point(7, 7)), Some(White));
        assert_hash_is_of_the_stones(&board);

        // Removing from an empty point changes nothing.
        let before = board.zobrist_hash();
        board.remove(Point(0, 0));
        assert_eq!(board.zobrist_hash(), before);

        // The copying versions leave the original alone.
        let next = board.with_stone(Black, Point(0, 0));
        assert_eq!(board.zobrist_hash(), before);
        assert_eq!(next.without_stone(Point(0, 0)).zobrist_hash(), before);
    }

    #[test]
    fn test_parse() -> Result<(), ParseError> {
        let result = "H8,J9/I9".parse::<Board>()?;
        let mut expected = Board::new();
        expected.put(Black, Point(7, 7));
        expected.put(White, Point(8, 8));
        expected.put(Black, Point(9, 8));
        assert_eq!(result.grid, expected.grid);
        assert_eq!(result.z_hash, expected.z_hash);

        Ok(())
    }
}
