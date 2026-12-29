//! `../../blood/solver.blood`, function by function. The memo is std's
//! `HashMap` with the pass-through hasher of `src/mate/memo.rs`.
use crate::board::{RowKind::*, *};
use crate::zobrist::*;
use std::collections::HashMap;
use std::hash::{BuildHasherDefault, Hasher};

#[derive(Default)]
pub struct Pass(u64);
impl Hasher for Pass {
    fn finish(&self) -> u64 {
        self.0
    }
    fn write(&mut self, _: &[u8]) {
        unreachable!()
    }
    fn write_u64(&mut self, n: u64) {
        self.0 = n
    }
}

#[derive(Clone, Copy)]
pub struct Keys {
    lo: u64,
    hi: u64,
}

impl Keys {
    #[inline]
    fn set(&mut self, k: u8) {
        if k < 64 {
            self.lo |= 1 << k
        } else {
            self.hi |= 1 << (k - 64)
        }
    }
    #[inline]
    fn unset(&mut self, k: u8) {
        if k < 64 {
            self.lo &= !(1 << k)
        } else {
            self.hi &= !(1 << (k - 64))
        }
    }
    #[inline]
    fn is_empty(self) -> bool {
        self.lo | self.hi == 0
    }
    #[inline]
    fn pop(&mut self) -> u8 {
        if self.lo != 0 {
            let k = self.lo.trailing_zeros() as u8;
            self.lo &= self.lo - 1;
            k
        } else {
            let k = self.hi.trailing_zeros() as u8 + 64;
            self.hi &= self.hi.wrapping_sub(1);
            k
        }
    }
}

#[derive(Clone, Copy)]
struct Swords {
    starts: [u16; 72],
    lines: Keys,
}

pub struct SwordMap {
    players: [Swords; 2],
    stale: Keys,
}

impl SwordMap {
    fn new() -> SwordMap {
        let empty = Swords {
            starts: [0; 72],
            lines: Keys { lo: 0, hi: 0 },
        };
        SwordMap {
            players: [empty; 2],
            stale: Keys {
                lo: u64::MAX,
                hi: 255,
            },
        }
    }

    #[inline]
    fn mark_stale(&mut self, p: Point) {
        for d in 0..4 {
            let k = line_key(d, p.to_index(d).i);
            if k != NO_LINE {
                self.stale.set(k as u8)
            }
        }
    }

    fn sync(&mut self, g: &Grid) {
        while !self.stale.is_empty() {
            let k = self.stale.pop();
            let l = g.lines[k as usize];
            for r in 0..2 {
                let s = l.row_starts(r, Sword);
                let m = &mut self.players[r as usize];
                m.starts[k as usize] = s;
                if s != 0 {
                    m.lines.set(k)
                } else {
                    m.lines.unset(k)
                }
            }
        }
    }

    #[inline]
    fn starts_on(&self, r: u8, k: usize, j: u8) -> u16 {
        let lo = if j > 4 { j - 4 } else { 0 };
        self.players[r as usize].starts[k] & starts_between(lo, j)
    }
}

#[derive(Clone, Copy)]
pub struct Pair {
    attack: Point,
    defence: Point,
}

#[inline]
fn sword_eyes(l: Line, r: u8, x: Index, j: u8) -> Pair {
    let eyes = !l.stone_bits(r, j) & 31;
    let e1 = low_u16(eyes);
    let e2 = low_u16(drop_u16(eyes));
    Pair {
        attack: Index {
            d: x.d,
            i: x.i,
            j: j + e1,
        }
        .to_point(),
        defence: Index {
            d: x.d,
            i: x.i,
            j: j + e2,
        }
        .to_point(),
    }
}

#[inline]
fn push_pairs(out: &mut Vec<Pair>, l: Line, r: u8, x: Index, mut starts: u16) {
    while starts != 0 {
        let e = sword_eyes(l, r, x, low_u16(starts));
        starts = drop_u16(starts);
        out.push(e);
        out.push(Pair {
            attack: e.defence,
            defence: e.attack,
        });
    }
}

pub struct State {
    board: Board,
    moves: Vec<Point>,
    turn: u8,
    attacker: u8,
    limit: u8,
    swords: SwordMap,
}

#[derive(Clone, Copy)]
enum Event {
    None,
    Forced(Point),
    Fours(Point, Point),
    Forbidden(Point),
}

impl State {
    fn new(board: &Board, attacker: u8, limit: u8) -> State {
        let mut swords = SwordMap::new();
        swords.sync(&board.grid);
        State {
            board: *board,
            moves: vec![],
            turn: attacker,
            attacker,
            limit,
            swords,
        }
    }

    fn play(&mut self, p: Point) {
        self.board.put(self.turn, p);
        self.moves.push(p);
        self.turn = 1 - self.turn;
        if self.turn == self.attacker {
            self.limit -= 1
        }
        self.swords.mark_stale(p);
    }

    fn undo(&mut self) {
        let n = self.moves.len() - 1;
        let p = self.moves[n];
        if self.turn == self.attacker {
            self.limit += 1
        }
        self.turn = 1 - self.turn;
        self.moves.truncate(n);
        self.board.remove(p);
        self.swords.mark_stale(p);
    }

    #[inline]
    fn key(&self) -> u64 {
        self.board.hash ^ TURN_TABLE[self.turn as usize] ^ ATTACKER_TABLE[self.attacker as usize]
    }

    fn check_event(&self) -> Event {
        let op = 1 - self.turn;
        let mut first: Option<Point> = None;
        let n = self.moves.len();
        if n > 0 {
            let p = self.moves[n - 1];
            for d in 0..4 {
                let x = p.to_index(d);
                let k = line_key(d, x.i);
                if k != NO_LINE {
                    let l = self.board.grid.lines[k];
                    if l.may_have(op, 4) {
                        let mut eyes = l.eyes_of(l.row_starts_on(x.j, op, Four));
                        while eyes != 0 {
                            let e = Index {
                                d,
                                i: x.i,
                                j: low_u16(eyes),
                            }
                            .to_point();
                            eyes = drop_u16(eyes);
                            if let Some(f) = first {
                                if f != e {
                                    return Event::Fours(f, e);
                                }
                            } else {
                                first = Some(e);
                            }
                        }
                    }
                }
            }
        } else {
            for k in 0..72u8 {
                let l = self.board.grid.lines[k as usize];
                let x = line_from_key(k);
                let mut starts = l.row_starts(op, Four);
                while starts != 0 {
                    let j = low_u16(starts);
                    starts = drop_u16(starts);
                    let eye = low_u16(!l.stone_bits(op, j) & 31);
                    let e = Index {
                        d: x.d,
                        i: x.i,
                        j: j + eye,
                    }
                    .to_point();
                    if let Some(f) = first {
                        if f != e {
                            return Event::Fours(f, e);
                        }
                    } else {
                        first = Some(e);
                    }
                }
            }
        }
        if let Some(f) = first {
            if self.turn == BLACK && forbidden(&self.board.grid, f) {
                Event::Forbidden(f)
            } else {
                Event::Forced(f)
            }
        } else {
            Event::None
        }
    }

    fn forced_move_pair(&mut self, p: Point) -> Option<Pair> {
        self.swords.sync(&self.board.grid);
        let r = self.turn;
        for d in 0..4 {
            let x = p.to_index(d);
            let k = line_key(d, x.i);
            if k != NO_LINE {
                let mut starts = self.swords.starts_on(r, k, x.j);
                while starts != 0 {
                    let e = sword_eyes(self.board.grid.lines[k], r, x, low_u16(starts));
                    starts = drop_u16(starts);
                    if e.attack == p {
                        return Some(e);
                    }
                    if e.defence == p {
                        return Some(Pair {
                            attack: e.defence,
                            defence: e.attack,
                        });
                    }
                }
            }
        }
        None
    }

    fn neighbor_move_pairs(&mut self) -> Vec<Pair> {
        let mut out = vec![];
        let n = self.moves.len();
        if n >= 2 {
            let p = self.moves[n - 2];
            self.swords.sync(&self.board.grid);
            for d in 0..4 {
                let x = p.to_index(d);
                let k = line_key(d, x.i);
                if k != NO_LINE {
                    push_pairs(
                        &mut out,
                        self.board.grid.lines[k],
                        self.turn,
                        x,
                        self.swords.starts_on(self.turn, k, x.j),
                    );
                }
            }
        }
        out
    }

    fn move_pairs(&mut self) -> Vec<Pair> {
        let mut out = Vec::with_capacity(16);
        self.swords.sync(&self.board.grid);
        let m = &self.swords.players[self.turn as usize];
        let mut keys = m.lines;
        while !keys.is_empty() {
            let k = keys.pop();
            push_pairs(
                &mut out,
                self.board.grid.lines[k as usize],
                self.turn,
                line_from_key(k),
                m.starts[k as usize],
            );
        }
        out
    }
}

#[derive(Clone, Copy)]
pub struct DeadEnd {
    limit: u8,
    zone: Area,
    #[allow(dead_code)]
    generation: u32,
}

pub struct Solver {
    dead_ends: HashMap<u64, DeadEnd, BuildHasherDefault<Pass>>,
    generation: u32,
    nodes: u64,
    max_nodes: u64,
    exhausted: bool,
}

impl Solver {
    fn new() -> Solver {
        Solver {
            dead_ends: HashMap::default(),
            generation: 1,
            nodes: 0,
            max_nodes: std::hint::black_box(u64::MAX),
            exhausted: false,
        }
    }

    #[inline]
    fn consume(&mut self) -> bool {
        if self.exhausted {
            return false;
        }
        self.nodes += 1;
        if self.nodes > self.max_nodes {
            self.exhausted = true;
            return false;
        }
        true
    }
}

fn search_zone(v: &mut Solver, s: &mut State, zone: &mut Area) -> Option<Vec<Point>> {
    if s.limit == 0 {
        return None;
    }
    if !v.consume() {
        return None;
    }
    let key = s.key();
    let limit = s.limit;
    if let Some(e) = v.dead_ends.get(&key)
        && limit <= e.limit
    {
        zone.add(&e.zone);
        return None;
    }
    let mut own = Area::new();
    let result = search_move_pairs(v, s, &mut own);
    zone.add(&own);
    if result.is_none() && !v.exhausted {
        v.dead_ends.insert(
            key,
            DeadEnd {
                limit,
                zone: own,
                generation: v.generation,
            },
        );
    }
    result
}

fn search_move_pairs(v: &mut Solver, s: &mut State, zone: &mut Area) -> Option<Vec<Point>> {
    match s.check_event() {
        Event::Fours(e1, e2) => {
            zone.insert(e1);
            zone.insert(e2);
            return None;
        }
        Event::Forbidden(e) => {
            zone.add(around(e));
            return None;
        }
        Event::Forced(p) => {
            zone.insert(p);
            if let Some(e) = s.forced_move_pair(p) {
                return search_attack(v, s, e, zone);
            }
            return None;
        }
        Event::None => {}
    }
    let neighbors = s.neighbor_move_pairs();
    for i in 0..neighbors.len() {
        let result = search_attack(v, s, neighbors[i], zone);
        if result.is_some() {
            return result;
        }
        if v.exhausted {
            return None;
        }
    }
    let pairs = s.move_pairs();
    for i in 0..pairs.len() {
        let e = pairs[i];
        if !has_attack(&neighbors, e.attack) {
            let result = search_attack(v, s, e, zone);
            if result.is_some() {
                return result;
            }
            if v.exhausted {
                return None;
            }
        }
    }
    None
}

#[inline]
fn has_attack(pairs: &Vec<Pair>, a: Point) -> bool {
    for i in 0..pairs.len() {
        if pairs[i].attack == a {
            return true;
        }
    }
    false
}

fn search_attack(v: &mut Solver, s: &mut State, e: Pair, zone: &mut Area) -> Option<Vec<Point>> {
    add_attack_zone(zone, &s.board.grid, e.attack, s.attacker);
    s.play(e.attack);
    let result = search_defence(v, s, e.defence, zone);
    s.undo();
    if let Some(mut path) = result {
        if s.turn == BLACK && forbidden(&s.board.grid, e.attack) {
            zone.add(around(e.attack));
            return None;
        }
        path.push(e.attack);
        return Some(path);
    }
    None
}

fn search_defence(
    v: &mut Solver,
    s: &mut State,
    defence: Point,
    zone: &mut Area,
) -> Option<Vec<Point>> {
    match s.check_event() {
        Event::Fours(..) | Event::Forbidden(_) => return Some(vec![]),
        _ => {}
    }
    if s.turn == BLACK {
        zone.add(around(defence))
    }
    s.play(defence);
    let result = search_zone(v, s, zone);
    s.undo();
    if let Some(mut path) = result {
        path.push(defence);
        return Some(path);
    }
    None
}

fn add_attack_zone(zone: &mut Area, g: &Grid, attack: Point, attacker: u8) {
    let mut area = Area::new();
    for d in 0..4 {
        let x = attack.to_index(d);
        let k = line_key(d, x.i);
        if k != NO_LINE {
            let l = g.lines[k];
            let cells = (1u32 << (x.max_j() + 1)) - 1;
            let mine = l.mine(attacker) as u32;
            let theirs = l.theirs(attacker) as u32;
            let f = !theirs & cells;
            let free = f & f >> 1 & f >> 2 & f >> 3 & f >> 4;
            let held = mine | mine >> 1 | mine >> 2 | mine >> 3 | mine >> 4;
            let through = 31u32 << x.j >> 4;
            let st = free & held & through;
            let mut found = st | st << 1 | st << 2 | st << 3 | st << 4;
            found &= cells & !(mine | theirs | 1 << x.j);
            while found != 0 {
                area.insert(
                    Index {
                        d,
                        i: x.i,
                        j: found.trailing_zeros() as u8,
                    }
                    .to_point(),
                );
                found &= found - 1;
            }
        }
    }
    zone.add(&area);
}

pub struct Answer {
    pub nodes: u64,
    pub memo_len: usize,
    pub path: Vec<Point>,
}

pub fn solve(board: &Board, attacker: u8, limit: u8) -> Answer {
    for l in board.grid.lines {
        if l.row_starts(BLACK, Five) | l.row_starts(WHITE, Five) | l.row_starts(BLACK, Overlined)
            != 0
        {
            return Answer {
                nodes: 0,
                memo_len: 0,
                path: vec![],
            };
        }
    }
    for k in 0..72u8 {
        let l = board.grid.lines[k as usize];
        let starts = l.row_starts(attacker, Four);
        if starts != 0 {
            let x = line_from_key(k);
            let j = low_u16(starts);
            let eye = low_u16(!l.stone_bits(attacker, j) & 31);
            return Answer {
                nodes: 0,
                memo_len: 0,
                path: vec![
                    Index {
                        d: x.d,
                        i: x.i,
                        j: j + eye,
                    }
                    .to_point(),
                ],
            };
        }
    }
    let mut v = Solver::new();
    let mut s = State::new(board, attacker, limit);
    let mut path = search_zone(&mut v, &mut s, &mut Area::new()).unwrap_or_default();
    path.reverse();
    Answer {
        nodes: v.nodes,
        memo_len: v.dead_ends.len(),
        path,
    }
}
