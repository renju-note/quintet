use super::Player::*;
use super::RowKind::*;
use super::*;
use std::sync::OnceLock;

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
    /// Looked up in a table by the five cells on each side of `j`, all a
    /// shape depends on ([`window`]).
    #[inline]
    pub(crate) fn at(line: &Line, j: u8, r: Player) -> Self {
        debug_assert!(line.stone(j).is_none());
        table(r)[window(line, r, j)]
    }

    /// [`Self::at`] worked out from the line's rows, strongest shape first:
    /// what the table holds.
    pub(crate) fn scan(line: &Line, j: u8, r: Player) -> Self {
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
/// occupied ones, and beyond the line's end. [`Shape::at`] at every empty
/// cell.
pub(crate) fn line_shapes(line: &Line, r: Player) -> [Shape; SIZE as usize] {
    let mut cells = [Shape::Nothing; SIZE as usize];
    let table = table(r);
    let (my, op) = walled(line, r);
    for j in line.empty_cells() {
        cells[j as usize] = table[key(my, op, j)];
    }
    cells
}

/// Cells on each side of a point that its shape depends on: a five
/// through it with the cell beyond, or an open row's six cells with
/// theirs.
const REACH: u32 = 5;
/// The contents of the `2 * REACH` cells around a point, each empty, `r`'s
/// or not `r`'s: 3^10.
const KEYS: usize = 59049;

/// [`Shape::at`] for every [`window`], for `r`.
fn table(r: Player) -> &'static [Shape; KEYS] {
    static TABLES: OnceLock<[Box<[Shape; KEYS]>; 2]> = OnceLock::new();
    let tables = TABLES.get_or_init(|| [build_table(Black), build_table(White)]);
    &tables[r.is_white() as usize]
}

/// Works out the table of [`table`] on a line of `2 * REACH + 1` cells,
/// the point in the middle.
fn build_table(r: Player) -> Box<[Shape; KEYS]> {
    let mut table = vec![Shape::Nothing; KEYS];
    for (k, shape) in table.iter_mut().enumerate() {
        let mut line = Line::new(2 * REACH as u8 + 1);
        let mut rest = k;
        for c in (0..2 * REACH).map(|c| if c < REACH { c } else { c + 1 }) {
            match rest % 3 {
                1 => line.put(r, c as u8),
                2 => line.put(r.opponent(), c as u8),
                _ => {}
            }
            rest /= 3;
        }
        *shape = Shape::scan(&line, REACH as u8, r);
    }
    table.into_boxed_slice().try_into().unwrap()
}

/// The table index of the cells around cell `j` of `line`: base 3, one
/// digit per cell in order along the line, cell `j` left out, `1` for `r`'s stone and `2` for the opponent's. A cell off
/// the line reads as the opponent's stone: neither holds a five of `r`'s,
/// and neither makes Black's five an overline.
#[inline]
fn window(line: &Line, r: Player, j: u8) -> usize {
    let (my, op) = walled(line, r);
    key(my, op, j)
}

/// `r`'s stones and the opponent's on `line`, shifted up by [`REACH`],
/// the cells off the line counted as the opponent's.
#[inline]
fn walled(line: &Line, r: Player) -> (u32, u32) {
    let inside = ((1u32 << line.size) - 1) << REACH;
    let my = (line.stone_mask(r) as u32) << REACH;
    let op = (line.stone_mask(r.opponent()) as u32) << REACH | !inside;
    (my, op)
}

/// [`window`] from [`walled`]'s masks.
#[inline]
fn key(my: u32, op: u32, j: u8) -> usize {
    let pick = |m: u32| {
        let w = m >> j;
        (w & 0b11111 | (w >> 6 & 0b11111) << 5) as usize
    };
    TERNARY[pick(my)] as usize + 2 * TERNARY[pick(op)] as usize
}

/// Bit `k` of the index read as the digit `1` of `3^k`.
static TERNARY: [u16; 1024] = {
    let mut t = [0u16; 1024];
    let mut b = 1;
    while b < 1024 {
        let low = b & (b - 1);
        t[b] = t[low] + 3u16.pow((b ^ low).trailing_zeros());
        b += 1;
    }
    t
};

/// What `r` makes at the empty cell `j` from the swords through it, as
/// the line's swords tell it for that one cell: a four if every sword it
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

#[cfg(test)]
mod tests {
    use super::*;

    /// The table agrees with the rows on every line of 5 to 11 cells,
    /// where every cell's window meets the line's ends, and on random
    /// longer ones.
    #[test]
    fn test_table_matches_scan() {
        let check = |line: &Line| {
            for r in [Black, White] {
                for j in line.empty_cells() {
                    let want = Shape::scan(line, j, r);
                    assert_eq!(Shape::at(line, j, r), want, "{line} {r:?} {j}");
                }
            }
        };
        let fill = |size: u8, mut code: u64| {
            let mut line = Line::new(size);
            for c in 0..size {
                match code % 3 {
                    1 => line.put(Black, c),
                    2 => line.put(White, c),
                    _ => {}
                }
                code /= 3;
            }
            line
        };
        for size in 5..=11 {
            for code in 0..3u64.pow(size as u32) {
                check(&fill(size, code));
            }
        }
        let mut x = 0x9E37_79B9_7F4A_7C15u64;
        for n in 0..300_000 {
            x ^= x << 13;
            x ^= x >> 7;
            x ^= x << 17;
            check(&fill(12 + (n % 4) as u8, x % 3u64.pow(15)));
        }
    }
}
