//! `../../blood/board.blood`, function by function.
use crate::zobrist::*;

pub const BLACK: u8 = 0;
pub const WHITE: u8 = 1;
pub const NO_LINE: usize = 255;

#[derive(Clone, Copy, PartialEq, Eq)]
pub struct Point {
    pub x: u8,
    pub y: u8,
}

#[derive(Clone, Copy, PartialEq, Eq)]
pub struct Index {
    pub d: u8,
    pub i: u8,
    pub j: u8,
}

impl Point {
    #[inline]
    pub fn code(self) -> u8 {
        self.x * 15 + self.y
    }

    #[inline]
    pub fn to_index(self, d: u8) -> Index {
        let p = self;
        match d {
            0 => Index { d, i: p.x, j: p.y },
            1 => Index { d, i: p.y, j: p.x },
            2 => {
                let i = p.x + 14 - p.y;
                Index {
                    d,
                    i,
                    j: if i < 14 { p.x } else { p.y },
                }
            }
            _ => {
                let i = p.x + p.y;
                Index {
                    d,
                    i,
                    j: if i < 14 { p.x } else { 14 - p.y },
                }
            }
        }
    }
}

impl Index {
    #[inline]
    pub fn to_point(self) -> Point {
        let (i, j) = (self.i, self.j);
        match self.d {
            0 => Point { x: i, y: j },
            1 => Point { x: j, y: i },
            2 => {
                if i < 14 {
                    Point {
                        x: j,
                        y: 14 - i + j,
                    }
                } else {
                    Point {
                        x: i + j - 14,
                        y: j,
                    }
                }
            }
            _ => {
                if i < 14 {
                    Point { x: j, y: i - j }
                } else {
                    Point {
                        x: i + j - 14,
                        y: 14 - j,
                    }
                }
            }
        }
    }

    #[inline]
    pub fn max_j(self) -> u8 {
        if self.d < 2 || self.i == 14 {
            14
        } else if self.i < 14 {
            self.i
        } else {
            28 - self.i
        }
    }
}

#[inline]
pub fn line_key(d: u8, i: u8) -> usize {
    let k = i as usize;
    match d {
        0 => k,
        1 => 15 + k,
        2 => {
            if i >= 4 && i < 25 {
                26 + k
            } else {
                NO_LINE
            }
        }
        _ => {
            if i >= 4 && i < 25 {
                47 + k
            } else {
                NO_LINE
            }
        }
    }
}

#[inline]
pub fn line_from_key(k: u8) -> Index {
    if k < 15 {
        Index { d: 0, i: k, j: 0 }
    } else if k < 30 {
        Index {
            d: 1,
            i: k - 15,
            j: 0,
        }
    } else if k < 51 {
        Index {
            d: 2,
            i: k - 26,
            j: 0,
        }
    } else {
        Index {
            d: 3,
            i: k - 47,
            j: 0,
        }
    }
}

#[derive(Clone, Copy)]
pub struct Line {
    pub blacks: u16,
    pub whites: u16,
    pub size: u8,
}

#[derive(Clone, Copy, PartialEq, Eq)]
pub enum RowKind {
    Two,
    Three,
    Sword,
    Four,
    Five,
    Overlining,
    Overlined,
}
use RowKind::*;

impl RowKind {
    #[inline]
    pub fn stones(self) -> u8 {
        match self {
            Two => 2,
            Three | Sword => 3,
            Four | Overlining => 4,
            Five | Overlined => 5,
        }
    }
}

impl Line {
    #[inline]
    pub fn mine(self, r: u8) -> u16 {
        if r == BLACK { self.blacks } else { self.whites }
    }
    #[inline]
    pub fn theirs(self, r: u8) -> u16 {
        if r == BLACK { self.whites } else { self.blacks }
    }

    #[inline]
    pub fn count_mask(self, r: u8, n: u8) -> u16 {
        let my = self.mine(r);
        let op = self.theirs(r);
        let segments = (1u16 << (self.size - 4)) - 1;
        let blocked = op | op >> 1 | op >> 2 | op >> 3 | op >> 4;
        let (b, c, d, e) = (my >> 1, my >> 2, my >> 3, my >> 4);
        let s1 = my ^ b ^ c;
        let c1 = (my & b) | (c & (my ^ b));
        let s2 = d ^ e;
        let c2 = d & e;
        let ones = s1 ^ s2;
        let c3 = s1 & s2;
        let twos = c1 ^ c2 ^ c3;
        let fours = (c1 & c2) | (c3 & (c1 ^ c2));
        let x = if n & 1 != 0 { ones } else { !ones };
        let y = if n & 2 != 0 { twos } else { !twos };
        let z = if n & 4 != 0 { fours } else { !fours };
        x & y & z & !blocked & segments
    }

    #[inline]
    pub fn score_mask(self, r: u8, n: u8) -> u16 {
        let over = if r == BLACK {
            self.blacks << 1 | self.blacks >> 5
        } else {
            0
        };
        self.count_mask(r, n) & !over
    }

    #[inline]
    pub fn row_starts(self, r: u8, k: RowKind) -> u16 {
        let n = k.stones();
        match k {
            Sword | Four | Five => self.score_mask(r, n),
            Two | Three => {
                let s = self.score_mask(r, n);
                s & s << 1 & !(self.mine(r) >> 4)
            }
            Overlining | Overlined => {
                let s = self.count_mask(r, n);
                s & s << 1
            }
        }
    }

    #[inline]
    pub fn row_starts_on(self, i: u8, r: u8, k: RowKind) -> u16 {
        let back = if matches!(k, Sword | Four | Five) {
            4
        } else {
            3
        };
        let first = if i > back { i - back } else { 0 };
        self.row_starts(r, k) & starts_between(first, i)
    }

    #[inline]
    pub fn may_have(self, r: u8, n: u8) -> bool {
        self.size as u16 >= self.theirs(r).count_ones() as u16 + 5
            && self.mine(r).count_ones() as u16 >= n as u16
    }

    #[inline]
    pub fn eyes_of(self, starts: u16) -> u16 {
        let spread = starts | starts << 1 | starts << 2 | starts << 3 | starts << 4;
        spread & !(self.blacks | self.whites) & ((1 << self.size) - 1)
    }

    #[inline]
    pub fn stone_bits(self, r: u8, j: u8) -> u16 {
        self.mine(r) >> j & 31
    }
}

#[inline]
pub fn starts_between(first: u8, last: u8) -> u16 {
    ((1u32 << (last + 1)) - (1u32 << first)) as u16
}
#[inline]
pub fn low_u16(x: u16) -> u8 {
    x.trailing_zeros() as u8
}
#[inline]
pub fn drop_u16(x: u16) -> u16 {
    x & x.wrapping_sub(1)
}

#[derive(Clone, Copy)]
pub struct Grid {
    pub lines: [Line; 72],
}

impl Grid {
    pub fn new() -> Grid {
        let mut lines = [Line {
            blacks: 0,
            whites: 0,
            size: 15,
        }; 72];
        for k in 30..72 {
            lines[k].size = line_from_key(k as u8).max_j() + 1;
        }
        Grid { lines }
    }

    #[inline]
    pub fn put(&mut self, r: u8, p: Point) {
        for d in 0..4 {
            let x = p.to_index(d);
            let k = line_key(d, x.i);
            if k != NO_LINE {
                let bit = 1u16 << x.j;
                if r == BLACK {
                    self.lines[k].blacks |= bit;
                    self.lines[k].whites &= !bit;
                } else {
                    self.lines[k].blacks &= !bit;
                    self.lines[k].whites |= bit;
                }
            }
        }
    }

    #[inline]
    pub fn remove(&mut self, p: Point) {
        for d in 0..4 {
            let x = p.to_index(d);
            let k = line_key(d, x.i);
            if k != NO_LINE {
                let bit = 1u16 << x.j;
                self.lines[k].blacks &= !bit;
                self.lines[k].whites &= !bit;
            }
        }
    }

    #[inline]
    pub fn stone(&self, p: Point) -> u8 {
        let l = self.lines[p.x as usize];
        if l.blacks >> p.y & 1 != 0 {
            BLACK
        } else if l.whites >> p.y & 1 != 0 {
            WHITE
        } else {
            2
        }
    }
}

#[derive(Clone, Copy)]
pub struct Board {
    pub grid: Grid,
    pub hash: u64,
}

#[inline]
pub fn hash_move(h: u64, r: u8, p: Point) -> u64 {
    h ^ CODE_TABLE[p.code() as usize * 2 + r as usize]
}

impl Board {
    pub fn put(&mut self, r: u8, p: Point) {
        let old = self.grid.stone(p);
        if old != 2 {
            self.hash = hash_move(self.hash, old, p)
        }
        self.grid.put(r, p);
        self.hash = hash_move(self.hash, r, p);
    }

    pub fn remove(&mut self, p: Point) {
        let old = self.grid.stone(p);
        if old != 2 {
            self.hash = hash_move(self.hash, old, p)
        }
        self.grid.remove(p);
    }

    pub fn parse(s: &[u8]) -> Board {
        let mut b = Board {
            grid: Grid::new(),
            hash: EMPTY_CODE,
        };
        for i in 0..225 {
            let p = Point {
                x: (i % 15) as u8,
                y: (14 - i / 15) as u8,
            };
            if s[i] == b'o' {
                b.put(BLACK, p)
            }
            if s[i] == b'x' {
                b.put(WHITE, p)
            }
        }
        b
    }
}

pub fn forbidden_strict(g: &Grid, p: Point) -> bool {
    if g.stone(p) != 2 {
        return false;
    }
    for d in 0..4 {
        let x = p.to_index(d);
        let k = line_key(d, x.i);
        if k != NO_LINE {
            let l = g.lines[k];
            if l.may_have(BLACK, 4) && l.row_starts_on(x.j, BLACK, Four) != 0 {
                return false;
            }
        }
    }
    forbidden(g, p)
}

pub fn forbidden(g: &Grid, p: Point) -> bool {
    let mut over = 0;
    let mut swords = [0u16; 4];
    let mut twos = [0u16; 4];
    for d in 0..4 {
        let x = p.to_index(d);
        let k = line_key(d, x.i);
        if k != NO_LINE {
            let l = g.lines[k];
            over |= l.row_starts_on(x.j, BLACK, Overlining);
            swords[d as usize] = l.row_starts_on(x.j, BLACK, Sword);
            twos[d as usize] = l.row_starts_on(x.j, BLACK, Two);
        }
    }
    if over != 0 || multiple_starts(swords) {
        return true;
    }
    if !multiple_starts(twos) {
        return false;
    }
    let mut next = *g;
    next.put(BLACK, p);
    real_double_three(&next, p)
}

#[inline]
fn multiple_starts(starts: [u16; 4]) -> bool {
    let mut found = false;
    for n in 0..4 {
        let s = starts[n];
        if s != 0 {
            if found || s & !(3u16 << s.trailing_zeros()) != 0 {
                return true;
            }
            found = true;
        }
    }
    false
}

fn real_double_three(next: &Grid, p: Point) -> bool {
    let mut first: Option<Index> = None;
    for d in 0..4 {
        let x = p.to_index(d);
        let k = line_key(d, x.i);
        if k != NO_LINE {
            let l = next.lines[k];
            if l.may_have(BLACK, 3) {
                let mut starts = l.row_starts_on(x.j, BLACK, Three);
                while starts != 0 {
                    let j = low_u16(starts);
                    starts = drop_u16(starts);
                    let eye = low_u16(!l.stone_bits(BLACK, j) & 15);
                    if !forbidden_strict(
                        next,
                        Index {
                            d,
                            i: x.i,
                            j: j + eye,
                        }
                        .to_point(),
                    ) {
                        if let Some(f) = first {
                            if f.d != d || f.i != x.i || f.j + 1 != j {
                                return true;
                            }
                        } else {
                            first = Some(Index { d, i: x.i, j });
                        }
                    }
                }
            }
        }
    }
    false
}

#[derive(Clone, Copy)]
pub struct Area {
    pub w: [u64; 4],
}

impl Area {
    #[inline]
    pub const fn new() -> Area {
        Area { w: [0; 4] }
    }
    #[inline]
    pub fn insert(&mut self, p: Point) {
        let c = p.code();
        self.w[(c >> 6) as usize] |= 1 << (c & 63);
    }
    #[inline]
    pub fn add(&mut self, b: &Area) {
        for i in 0..4 {
            self.w[i] |= b.w[i];
        }
    }
}

static AROUND_5: [Area; 225] = around_table();

const fn around_table() -> [Area; 225] {
    let mut out = [Area::new(); 225];
    let mut i = 0;
    while i < 225 {
        let (x, y) = (i as i32 / 15, i as i32 % 15);
        let mut k = -5;
        while k <= 5 {
            let ps = [(x, y + k), (x + k, y), (x + k, y + k), (x + k, y - k)];
            let mut n = 0;
            while n < 4 {
                let (a, b) = ps[n];
                if a >= 0 && a < 15 && b >= 0 && b < 15 {
                    let c = (a * 15 + b) as usize;
                    out[i].w[c / 64] |= 1 << (c % 64);
                }
                n += 1;
            }
            k += 1;
        }
        i += 1;
    }
    out
}

#[inline]
pub fn around(p: Point) -> &'static Area {
    &AROUND_5[p.code() as usize]
}
