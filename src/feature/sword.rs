use super::stale::StaleLines;
use crate::board::Player::*;
use crate::board::RowKind::Sword;
use crate::board::*;

/// Where each player's swords are, kept alongside a [`Board`].
///
/// A sword is three own stones in a five-cell window with no opponent stone
/// (see [`RowKind::Sword`]); its two empty eyes are what a VCF search
/// plays. The search asks for them at nearly every node, and scanning every
/// line for them was most of its cost. This keeps, per player and per line
/// (by [`Grid::line_key`]), the cells where a sword's window starts.
///
/// Updates are lazy ([`StaleLines`]): [`Self::mark_stale`] notes the lines
/// through a move, and [`Self::sync`] recomputes them from the board before
/// the next read.
///
/// [`Self::swords`] / [`Self::swords_on`] return what
/// `Board::rows(r, Sword)` / `rows_on(p, r, Sword)` would, in
/// the same order, so a search reading either explores the same tree.
#[derive(Clone)]
pub(crate) struct SwordMap {
    /// Black's and White's, in that order.
    players: [Swords; 2],
    /// Lines changed since the last [`Self::sync`].
    stale: StaleLines,
}

/// One player's swords.
#[derive(Clone)]
struct Swords {
    /// Per line, bit `j` is set if a sword's window starts at cell `j`.
    starts: [u16; LINE_COUNT],
    /// The lines with at least one sword, one bit per line.
    lines: u128,
}

impl SwordMap {
    /// A map that knows nothing yet: every line is stale.
    pub(crate) fn new() -> Self {
        let empty = Swords {
            starts: [0; LINE_COUNT],
            lines: 0,
        };
        Self {
            players: [empty.clone(), empty],
            stale: StaleLines::all(),
        }
    }

    /// Notes that a stone was put on or taken off `p`.
    pub(crate) fn mark_stale(&mut self, p: Point) {
        self.stale.mark(p);
    }

    pub(crate) fn is_synced(&self) -> bool {
        self.stale.is_empty()
    }

    /// A map in sync with `board`.
    pub(crate) fn from_board(board: &Board) -> Self {
        let mut result = Self::new();
        result.sync(board);
        result
    }

    /// Recomputes the stale lines from `board`.
    pub(crate) fn sync(&mut self, board: &Board) {
        for k in self.stale.take() {
            self.update(k as usize, board);
        }
    }

    /// `r`'s swords. The map must be in sync with `board`.
    pub(crate) fn swords<'a>(
        &'a self,
        board: &'a Board,
        r: Player,
    ) -> impl Iterator<Item = Row> + 'a {
        debug_assert!(self.is_synced());
        let swords = &self.players[r.index()];
        Bits(swords.lines).flat_map(move |k| {
            let k = k as usize;
            swords_in(board, r, k, swords.starts[k])
        })
    }

    /// `r`'s swords with `p` in their window. The map must be in sync with
    /// `board`.
    pub(crate) fn swords_on<'a>(
        &'a self,
        board: &'a Board,
        p: Point,
        r: Player,
    ) -> impl Iterator<Item = Row> + 'a {
        debug_assert!(self.is_synced());
        let swords = &self.players[r.index()];
        Direction::ALL
            .into_iter()
            .filter_map(move |d| {
                let index = p.to_index(d);
                let k = Grid::line_key(d, index.i)?;
                // Windows starting at `j - 4` to `j`.
                let j = index.j;
                let lo = j.saturating_sub(FIVE - 1);
                let mask = ((1u32 << (j + 1)) - (1u32 << lo)) as u16;
                Some(swords_in(board, r, k, swords.starts[k] & mask))
            })
            .flatten()
    }

    fn update(&mut self, k: usize, board: &Board) {
        let (d, i) = Grid::line_from_key(k);
        let line = board.line(d, i).unwrap();
        for r in [Black, White] {
            let swords = &mut self.players[r.index()];
            swords.starts[k] = line.row_starts(r, Sword);
            if swords.starts[k] != 0 {
                swords.lines |= 1 << k;
            } else {
                swords.lines &= !(1 << k);
            }
        }
    }
}

impl Default for SwordMap {
    fn default() -> Self {
        Self::new()
    }
}

/// The swords of line `k` whose windows start at the bits of `starts`.
fn swords_in(board: &Board, r: Player, k: usize, starts: u16) -> impl Iterator<Item = Row> + '_ {
    let (d, i) = Grid::line_from_key(k);
    let line = board.line(d, i).unwrap();
    Bits(starts).map(move |j| Row::new(Index::new(d, i, j), r, Sword, line.segment(j)))
}

#[cfg(test)]
mod tests {
    use super::*;

    /// The map has to say what a scan of the grid says, point for point
    /// and in the same order.
    fn assert_matches_a_scan(map: &mut SwordMap, board: &Board) {
        map.sync(board);
        for r in [Black, White] {
            let scanned: Vec<_> = board.rows(r, Sword).collect();
            assert_eq!(map.swords(board, r).collect::<Vec<_>>(), scanned, "{r:?}");
            for x in 0..SIZE {
                for y in 0..SIZE {
                    let p = Point(x, y);
                    let scanned: Vec<_> = board.rows_on(p, r, Sword).collect();
                    assert_eq!(
                        map.swords_on(board, p, r).collect::<Vec<_>>(),
                        scanned,
                        "{r:?} on {p}"
                    );
                }
            }
        }
    }

    #[test]
    fn test_swords() -> Result<(), ParseError> {
        // Swords in all four directions, some blocked, some along the edges
        // and the short diagonals, and Black's overline margin (A1-E5 is
        // next to F6).
        let mut board = "A1,B2,D4,F6,H8,H9,H11,J8,K8,M8,N14,M13,L12,C12,C13,C15/O1,N2,L4,O14,O13,O11,D12,E8,F8,G8"
            .parse::<Board>()?;
        let mut map = SwordMap::new();
        assert!(!map.is_synced());
        map.sync(&board);
        assert!(map.swords(&board, Black).count() >= 7);
        assert!(map.swords(&board, White).count() >= 4);
        assert_matches_a_scan(&mut map, &board);

        // Kept up to date as stones come and go, synced only every other
        // move so that several are stale at once.
        let moves = "H10,G9,J10,H7,I8,E4,C14,A15".parse::<Points>()?.into_vec();
        let mut turn = Black;
        for (n, &p) in moves.iter().enumerate() {
            board.put(turn, p);
            map.mark_stale(p);
            assert!(!map.is_synced());
            if n % 2 == 1 {
                assert_matches_a_scan(&mut map, &board);
            }
            turn = turn.opponent();
        }
        for (n, &p) in moves.iter().enumerate().rev() {
            board.remove(p);
            map.mark_stale(p);
            if n % 3 == 0 {
                assert_matches_a_scan(&mut map, &board);
            }
        }
        assert_matches_a_scan(&mut map, &board);
        Ok(())
    }
}
