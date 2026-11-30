use super::Player::*;
use super::RowKind::*;
use super::*;

/// What a stone of one player at an empty point would make on one line
/// through it, from nothing to a five, as the rules tell it:
/// [`Board::shape_at`].
///
/// The variants are ordered from weakest to strongest. The VCT search's
/// move ordering weighs a shape by how far it is from a five: the three
/// kinds of four alike, and a dead cell and Black's overline as
/// [`Self::Nothing`].
///
/// [`Board::shape_at`]: super::Board::shape_at
#[derive(Debug, PartialEq, Eq, PartialOrd, Ord, Clone, Copy, Default)]
pub enum Shape {
    /// No five can ever pass through the point this way: every five cells
    /// through it hold an opponent stone or run off the line.
    Dead,
    #[default]
    Nothing,
    /// Two stones that can become a three: the point is within three cells
    /// of an own stone, on an open stretch of line.
    Two,
    /// A [`RowKind::Sword`], three stones that can become a four: the point
    /// is in a segment already holding two.
    Sword,
    /// A [`RowKind::Three`]: the point is an eye of a [`RowKind::Two`].
    Three,
    /// A [`RowKind::Four`], one five point: the point is an eye of a
    /// [`RowKind::Sword`], and the other eyes of the swords it is in are
    /// all one cell.
    Four,
    /// Two or more five points on the line that are not an open four,
    /// e.g. `o.ooo.o`: the swords the point is in have other eyes in
    /// different cells.
    DoubleFour,
    /// A [`RowKind::Straight`], an open four: the point is an eye of a
    /// [`RowKind::Three`].
    Straight,
    /// Black only: six or more in a row. The point is the eye of a
    /// [`RowKind::Overlining`], or next to a five.
    Overline,
    /// A five: the point is the eye of a [`RowKind::Four`].
    Five,
}

impl Shape {
    /// How far the shape is from a five, as the move ordering counts it:
    /// 1 for a two, 2 for a sword, 3 for a three, 4 for a four of any kind
    /// and 5 for a five; 0 for nothing, a dead cell and an overline, which
    /// make nothing that can become a five.
    #[inline]
    pub(crate) const fn rank(self) -> u8 {
        match self {
            Shape::Dead | Shape::Nothing | Shape::Overline => 0,
            Shape::Two => 1,
            Shape::Sword => 2,
            Shape::Three => 3,
            Shape::Four | Shape::DoubleFour | Shape::Straight => 4,
            Shape::Five => 5,
        }
    }

    /// What `r` would make at cell `j` of `line`, which must be empty: the
    /// strongest shape that applies. The same as the VCT search's shape map
    /// keeps for the point.
    ///
    /// Only cell `j` is worked out, strongest shape first, so this costs
    /// less than working out the whole line when a caller asks about a few
    /// cells and keeps no map.
    pub(crate) fn at(line: &Line, j: u8, r: Player) -> Self {
        debug_assert!(line.stone(j).is_none());
        let bit = 1u16 << j;
        let has = |mask: u16| mask & bit != 0;
        let mine = line.stone_mask(r).count_ones();
        if mine >= 4 && has(line.row_eyes(r, Four)) {
            return Shape::Five;
        }
        if mine >= 5 && has(overline_cells(line, r)) {
            return Shape::Overline;
        }
        if mine >= 3 {
            if has(line.row_eyes(r, Three)) {
                return Shape::Straight;
            }
            if let Some(shape) = four_at(line, j, r) {
                return shape;
            }
        }
        if mine >= 2 {
            if has(line.row_eyes(r, Two)) {
                return Shape::Three;
            }
            if has(line.eyes_of(line.score_mask(r, 2), Sword.eye_cells())) {
                return Shape::Sword;
            }
        }
        if mine >= 1 && has(line.eyes_of(line.open_starts(r, 1), Two.eye_cells())) {
            return Shape::Two;
        }
        let theirs = line.stone_mask(r.opponent());
        if (theirs != 0 || line.size < FIVE) && has(dead_cells(line, theirs)) {
            return Shape::Dead;
        }
        Shape::Nothing
    }
}

/// What `r` would make at each cell of `line`: [`Shape::Nothing`] for the
/// occupied ones, and beyond the line's end.
pub(crate) fn line_shapes(line: &Line, r: Player) -> [Shape; SIZE as usize] {
    let mut cells = [Shape::Nothing; SIZE as usize];
    let empty = line.empty_cells().0;
    let theirs = line.stone_mask(r.opponent());
    if theirs != 0 || line.size < FIVE {
        for j in Bits(dead_cells(line, theirs) & empty) {
            cells[j as usize] = Shape::Dead;
        }
    }
    // Each shape needs so many of `r`'s stones on the line already: most
    // lines hold few, and most of the masks are then left out.
    let mine = line.stone_mask(r).count_ones();
    let mut put = |s: Shape, mask: u16| {
        for j in Bits(mask) {
            cells[j as usize] = s;
        }
    };
    // Lowest first, so that a cell gets the strongest shape it makes.
    if mine >= 1 {
        put(
            Shape::Two,
            line.eyes_of(line.open_starts(r, 1), Two.eye_cells()),
        );
    }
    if mine >= 2 {
        put(
            Shape::Sword,
            line.eyes_of(line.score_mask(r, 2), Sword.eye_cells()),
        );
        put(Shape::Three, line.row_eyes(r, Two));
    }
    if mine >= 3 {
        let (fours, double_fours) = four_cells(line, r);
        put(Shape::Four, fours);
        put(Shape::DoubleFour, double_fours);
        put(Shape::Straight, line.row_eyes(r, Three));
    }
    if mine >= 5 {
        put(Shape::Overline, overline_cells(line, r));
    }
    if mine >= 4 {
        put(Shape::Five, line.row_eyes(r, Four));
    }
    cells
}

/// What `r` makes at the empty cell `j` from the swords through it, as
/// [`four_cells`] tells it for that one cell: a four if every sword it
/// is an eye of has its other eye in the same cell, a double four if
/// they differ.
fn four_at(line: &Line, j: u8, r: Player) -> Option<Shape> {
    let empty = line.empty_cells().0;
    // The swords whose five cells hold `j`, which is then one of their
    // two empty cells.
    let starts = line.row_starts(r, Sword) & (0b11111u32 << j >> 4) as u16;
    let mut partner = None;
    for s in Bits(starts) {
        let other = (0b11111 << s) & empty & !(1 << j);
        match partner {
            None => partner = Some(other),
            Some(p) if p != other => return Some(Shape::DoubleFour),
            _ => {}
        }
    }
    partner.map(|_| Shape::Four)
}

/// The eyes of `r`'s swords on `line`, as [`Line::row_eyes`] of
/// [`Sword`], split by how many five points a stone there makes: one
/// (the first mask) or more (the second). A stone on one eye of a sword
/// makes the other its five point.
fn four_cells(line: &Line, r: Player) -> (u16, u16) {
    let empty = line.empty_cells().0;
    // Per cell, the other eye of the first sword seen through it.
    let mut partner = [u8::MAX; SIZE as usize];
    let (mut eyes, mut double) = (0u16, 0u16);
    for s in Bits(line.row_starts(r, Sword)) {
        // A sword's two empty cells, among its five.
        let pair = (0b11111 << s) & empty;
        eyes |= pair;
        let (a, b) = (pair.trailing_zeros() as u8, 15 - pair.leading_zeros() as u8);
        for (x, y) in [(a, b), (b, a)] {
            match partner[x as usize] {
                u8::MAX => partner[x as usize] = y,
                p if p != y => double |= 1 << x,
                _ => {}
            }
        }
    }
    (eyes & !double, double)
}

/// The cells where Black's stone would make six or more in a row: the eyes
/// of [`RowKind::Overlining`], and the cells next to a five. Empty for
/// White, whose six is a five.
fn overline_cells(line: &Line, r: Player) -> u16 {
    if r.is_white() {
        return 0;
    }
    let fives = line.count_mask(Black, FIVE);
    let beside = fives >> 1 | fives << FIVE;
    (line.row_eyes(Black, Overlining) | beside) & line.empty_cells().0
}

/// The cells that no five cells free of `theirs`, the opponent's stones,
/// pass through.
fn dead_cells(line: &Line, theirs: u16) -> u16 {
    let all = ((1u32 << line.size) - 1) as u16;
    if line.size < FIVE {
        return all;
    }
    let op = theirs;
    let starts = ((1u32 << (line.size + 1 - FIVE)) - 1) as u16;
    let free = !(op | op >> 1 | op >> 2 | op >> 3 | op >> 4) & starts;
    let covered = free | free << 1 | free << 2 | free << 3 | free << 4;
    all & !covered
}
