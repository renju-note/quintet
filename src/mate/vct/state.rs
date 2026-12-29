use crate::board::Area;
use crate::board::RowKind::*;
use crate::board::Shape;
use crate::board::*;
use crate::feature::shape::ShapeMap;
use crate::feature::sword::SwordMap;
use crate::mate::game::*;
use crate::mate::mate::Mate;
use crate::mate::state::{Key, State};
use crate::mate::vcf::VCFState;

pub struct VCTState {
    game: Game,
    attacker: Player,
    limit: u8,
    /// How many attacker moves the nested VCF that decides whether a move
    /// is a threat may take. Part of the question, like `limit`: it is in
    /// [`State::key`], so one solver can answer under several.
    threat_limit: u8,
    shapes: ShapeMap,
    /// The swords, kept only to hand to the nested VCF states.
    swords: SwordMap,
}

impl VCTState {
    pub(crate) fn new(game: Game, limit: u8, threat_limit: u8) -> Self {
        let swords = SwordMap::from_board(game.board());
        let shapes = ShapeMap::from_board(game.board());
        Self {
            attacker: game.turn,
            game,
            limit,
            threat_limit,
            shapes,
            swords,
        }
    }

    pub fn from_board(board: &Board, attacker: Player, limit: u8, threat_limit: u8) -> Self {
        let game = Game::new(board, attacker);
        Self::new(game, limit, threat_limit)
    }

    /// The defender to move on `board`, asked whether `attacker` has a VCT
    /// of at most `limit` moves whatever the defender plays: the root of an
    /// AND node, for [`VCTSolver::search`] and
    /// [`VCTSolver::root_report`], whose moves are then the defences worth
    /// trying.
    ///
    /// It is the attacker's state after a pass, with one attack more to
    /// make up for it, so `limit` counts the attacker's moves after the
    /// defence. Unlike an attacker's root, it is not checked for a game
    /// already over ([`trivial_result`](crate::mate::trivial_result)):
    /// that is the caller's to do.
    ///
    /// [`VCTSolver::search`]: crate::mate::VCTSolver::search
    /// [`VCTSolver::root_report`]: crate::mate::VCTSolver::root_report
    pub fn defending(board: &Board, attacker: Player, limit: u8, threat_limit: u8) -> Self {
        let mut state = Self::from_board(board, attacker, limit.saturating_add(1), threat_limit);
        state.play(None);
        state
    }

    /// How many attacker moves the nested VCF that decides whether a move
    /// is a threat may take (docs/06-solver-vct.en.md §1).
    pub fn threat_limit(&self) -> u8 {
        self.threat_limit
    }

    pub(crate) fn vcf_state(&mut self, max_limit: u8) -> VCFState {
        let limit = self.limit.min(max_limit);
        // Two plies per attack.
        let game = self.game.fork(2 * limit as usize);
        VCFState::with_swords(game, limit, self.synced_swords())
    }

    pub(crate) fn threat_state(&mut self, max_limit: u8) -> VCFState {
        let swords = self.synced_swords();
        let limit = if self.attacking() {
            self.limit - 1
        } else {
            self.limit
        }
        .min(max_limit);
        // The pass, and two plies per attack.
        let mut game = self.game.fork(1 + 2 * limit as usize);
        game.play(None);
        // A pass puts no stone, so the swords are still those of the board.
        VCFState::with_swords(game, limit, swords)
    }

    /// A copy of the swords for a nested VCF state. Synced here rather than
    /// in the copy, so that the next copy starts from what this one computed.
    fn synced_swords(&mut self) -> SwordMap {
        self.swords.sync(self.game.board());
        self.swords.clone()
    }

    /// The key the child after `next_move` would have, without building it.
    /// Must stay in step with [`State::key`]. `next_move` must be an empty
    /// point: the stone is XORed into the board's hash, not played.
    pub(crate) fn next_key(&mut self, next_move: Option<Point>) -> Key {
        let limit = self.limit;
        let next_limit = if !self.attacking() { limit - 1 } else { limit };
        let attacker = self.attacker;
        let turn = self.game.turn;
        let stones = match next_move {
            Some(p) => apply_move(self.game.board().zobrist_hash(), turn, p),
            None => self.game.board().zobrist_hash(),
        };
        // The child has the other side to move.
        let position = apply_turn(stones, turn.opponent());
        let position = apply_threat_limit(apply_attacker(position, attacker), self.threat_limit);
        Key::new(position, next_limit)
    }

    /// The attacker's candidate moves, best first ([`Self::priority`]):
    /// the points where the attacker makes at least a [`Shape::Two`] on
    /// some line, or only those of `only`.
    /// A key for the move `p` from this state: [`Self::next_key`] with a
    /// stone of the other colour also at `p`. No real position has that, so
    /// the key tells apart two moves that lead to the same position, which
    /// `next_key` does not.
    pub(crate) fn move_key(&mut self, p: Point) -> u64 {
        let next = self.next_key(Some(p)).hash();
        apply_move(next, self.game.turn.opponent(), p)
    }

    #[cfg(test)]
    pub(crate) fn sorted_attacks(&mut self, only: Option<Vec<Point>>) -> Vec<Point> {
        self.attack_candidates_in(only, None)
            .into_iter()
            .map(|c| c.point)
            .collect()
    }

    /// Candidate attacks for [`VCTSolver::compute_attacks`], best first
    /// ([`Self::priority`]), each seeded with its initial proof-number
    /// estimate.
    ///
    /// With `zone` given (the zone of the attacker's failed VCF search),
    /// keeps the points that may be threats instead of those making a two:
    /// for a VCF to appear, the stone has to be in the zone or in a segment
    /// already holding two of the attacker's stones ([`Shape::Sword`] or
    /// more along some line). A quiet move with no two of its own can still
    /// make a VCF whose fours fill its line.
    ///
    /// Each estimate is seeded from the number of points making a two
    /// (`width`, counted before non-threats are ruled out: leaving out moves
    /// that would only be disproven at once does not make the others any
    /// easier to prove), divided by 4 for a four or a White three with an
    /// eye Black looks forbidden at (narrowing the replies like a four), by
    /// 2 for any other three, and by 1 otherwise.
    pub(crate) fn attack_candidates_in(
        &mut self,
        only: Option<Vec<Point>>,
        zone: Option<&Area>,
    ) -> Vec<super::generator::Candidate> {
        self.shapes.sync(self.game.board());
        let (shapes, attacker) = (&self.shapes, self.attacker);
        let mut twos = 0u32;
        let mut keep = |&p: &Point| {
            let shape = shapes.get(p, attacker);
            let two = shape.count_at_least(Shape::Two) > 0;
            twos += two as u32;
            match zone {
                Some(zone) => zone.contains(p) || shape.count_at_least(Shape::Sword) > 0,
                None => two,
            }
        };
        // Filtered in place or into room for every point: this runs at
        // every attacker node, and a `Vec` grown step by step was a good
        // part of its cost.
        let points = match only {
            Some(mut only) => {
                // Without duplicates, so that each point counts once.
                let mut seen = Area::new();
                only.retain(|p| seen.insert(*p) && keep(p));
                only
            }
            None => {
                let mut points = Vec::with_capacity(POINT_COUNT);
                points.extend(self.game.board().empty_points().filter(keep));
                points
            }
        };
        let mut scored: Vec<_> = points
            .into_iter()
            .map(|p| {
                let (key, div) = self.score_attack(p);
                (p, key, div)
            })
            .collect();
        scored.sort_by_key(|&(_, key, _)| std::cmp::Reverse(key));
        scored
            .into_iter()
            .map(|(p, _, div)| super::generator::Candidate::new(p, twos / div))
            .collect()
    }

    /// The defender's candidate moves `points`, best first
    /// ([`Self::priority`]).
    pub(crate) fn sorted_defences(&mut self, points: Vec<Point>) -> Vec<Point> {
        self.sort_by_priority(points)
    }

    /// `points` without duplicates, by [`Self::priority`], highest first;
    /// equal ones keep their order.
    fn sort_by_priority(&mut self, points: Vec<Point>) -> Vec<Point> {
        self.shapes.sync(self.game.board());
        let mut points = points;
        let mut seen = Area::new();
        points.retain(|&p| seen.insert(p));
        // Sized exactly, where a `filter` before the `map` left the `Vec`
        // to grow.
        let mut result: Vec<_> = points.into_iter().map(|p| (p, self.priority(p))).collect();
        result.sort_by_key(|&(_, key)| std::cmp::Reverse(key));
        result.into_iter().map(|(p, _)| p).collect()
    }

    /// [`Self::priority`] together with the initial proof-number divisor
    /// (`4`, `2`, or `1`) for an attack at `p`, sharing the `ShapeMap` and
    /// `forbidden_eyes` look-ups.
    fn score_attack(&self, p: Point) -> (i32, u32) {
        let mover = self.game.turn;
        let mine = self.shapes.get(p, mover);
        let fours_made = mine.count(Shape::Four);
        let threes_made = mine.count(Shape::Three);
        let mut value = mine.total() as i32
            + 5 * fours_made as i32
            + 2 * threes_made as i32
            + 5 * mine.count_at_least(Shape::Sword).saturating_sub(1) as i32;
        let (fours, threes) = self.shapes.forbidden_eyes(self.game.board(), p, mover);
        if mover.is_white() {
            value += 20 * fours as i32 + 10 * threes as i32;
        } else {
            value -= 2 * threes as i32;
            if mine.looks_forbidden() {
                value -= 20;
            }
        }
        let div = if mine.count_at_least(Shape::Four) > 0 || (mover.is_white() && threes > 0) {
            4
        } else if threes_made > 0 {
            2
        } else {
            1
        };
        (value, div)
    }

    /// How promising a move to `p` is for the side to move, for move
    /// ordering: what the move makes for the side to move ([`ShapeMap`]),
    /// the way a player sizes up a move:
    ///
    /// - every line counts by the shape it makes
    ///   ([`Shapes::total`](crate::feature::shape::Shapes::total)), a two
    ///   or a sword too, as the next threats are made of them;
    /// - a four or a three narrows the opponent's replies;
    /// - a move making threats along several lines at once is stronger
    ///   than its lines one by one;
    /// - for Black, a move that looks like a double-three or double-four,
    ///   or makes a three whose straight-four point does, is weak (the
    ///   move itself, if really forbidden, is disproven when it is first
    ///   searched);
    /// - for White, a four or three with an eye where Black's stone looks
    ///   forbidden is strong, as Black cannot answer there.
    ///
    /// A defence leaves out the first. Ordering defences by how much the
    /// attacker wants the point, by its stones or its shapes there, made
    /// the search larger on the benchmark than these terms alone.
    fn priority(&self, p: Point) -> i32 {
        let mover = self.game.turn;
        let mine = self.shapes.get(p, mover);
        let mut value = if self.attacking() {
            mine.total() as i32
        } else {
            0
        };
        value += 5 * mine.count(Shape::Four) as i32
            + 2 * mine.count(Shape::Three) as i32
            + 5 * mine.count_at_least(Shape::Sword).saturating_sub(1) as i32;
        let (fours, threes) = self.shapes.forbidden_eyes(self.game.board(), p, mover);
        if mover.is_white() {
            value += 20 * fours as i32 + 10 * threes as i32;
        } else {
            value -= 2 * threes as i32;
            if mine.looks_forbidden() {
                value -= 20;
            }
        }
        value
    }

    pub(crate) fn empty_points(&self) -> Vec<Point> {
        self.game().board().empty_points().collect()
    }

    pub fn threat_defences(&self, threat: &Mate) -> Vec<Point> {
        let mut result = threat.path.clone();
        result.extend(self.end_breakers(threat.end.clone()));
        result.extend(self.counter_defences(threat));
        result.extend(self.four_moves());
        result
    }

    fn end_breakers(&self, end: End) -> Vec<Point> {
        match end {
            Fours(p1, p2) => {
                vec![p1, p2]
            }
            Forbidden(p) => {
                let mut ds = vec![p];
                ds.extend(self.game().board().neighbors(p, 5, true));
                ds
            }
            _ => vec![],
        }
    }

    fn counter_defences(&self, threat: &Mate) -> Vec<Point> {
        let mut game = self.game().clone();
        game.play(None);
        let threatener = game.turn;
        let mut result = vec![];
        for &p in &threat.path {
            let turn = game.turn;
            game.play(Some(p));
            if turn == threatener {
                continue;
            }
            let swords = game.board().rows_on(p, turn, Sword);
            for s in swords {
                result.extend(s.eyes());
            }
        }
        result
    }

    fn four_moves(&self) -> Vec<Point> {
        self.game()
            .board()
            .rows(self.game().turn, Sword)
            .flat_map(|s| s.eyes())
            .collect()
    }
}

impl State for VCTState {
    fn game(&self) -> &Game {
        &self.game
    }

    fn game_mut(&mut self) -> &mut Game {
        &mut self.game
    }

    fn attacker(&self) -> Player {
        self.attacker
    }

    fn limit(&self) -> u8 {
        self.limit
    }

    fn set_limit(&mut self, limit: u8) {
        self.limit = limit
    }

    /// The default key with the `threat_limit` mixed into the position:
    /// under another `threat_limit` other moves count as threats, so the
    /// same position is another node, and nothing the search remembers about
    /// it under one may be read under another.
    fn key(&self) -> Key {
        let position = apply_attacker(self.game.position_hash(), self.attacker);
        Key::new(apply_threat_limit(position, self.threat_limit), self.limit)
    }

    fn after_play(&mut self, next_move: Option<Point>) {
        if let Some(next_move) = next_move {
            self.shapes.mark_stale(next_move);
            self.swords.mark_stale(next_move);
        }
    }

    fn after_undo(&mut self, maybe_last_move: Option<Point>) {
        if let Some(last_move) = maybe_last_move {
            self.shapes.mark_stale(last_move);
            self.swords.mark_stale(last_move);
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::board::Player::{Black, White};

    fn board() -> Board {
        "H8,I9,J9,H7".parse::<Board>().unwrap()
    }

    /// `next_key` peeks at the child's key without building the child, so
    /// it has to agree with what the child itself would say.
    #[test]
    fn test_next_key_matches_the_child() {
        let moves: Vec<Point> = ["G7", "K9", "H9"]
            .iter()
            .map(|s| s.parse().unwrap())
            .collect();
        for attacker in [Black, White] {
            let mut state = VCTState::from_board(&board(), attacker, 4, 1);
            // Two plies, so that the turn and the limit have both moved.
            for &first in &moves {
                let predicted = state.next_key(Some(first));
                let actual = state.with_move(Some(first), |c| c.key());
                assert_eq!(predicted, actual, "{attacker:?} {first}");

                state.play(Some(first));
                for &second in &moves {
                    if second == first {
                        continue;
                    }
                    let predicted = state.next_key(Some(second));
                    let actual = state.with_move(Some(second), |c| c.key());
                    assert_eq!(predicted, actual, "{attacker:?} {first},{second}");
                }
                state.undo();
            }
        }
    }

    /// The shapes are only brought up to date when they are read, so after
    /// any run of plays and undos they have to read as fresh ones would.
    #[test]
    fn test_lazy_shapes_match_fresh_ones() -> Result<(), ParseError> {
        let moves = "G7,K9,H9,F6".parse::<Points>()?.into_vec();
        let mut state = VCTState::from_board(&board(), Black, 4, 1);
        for (k, &m) in moves.iter().enumerate() {
            state.play(Some(m));
            if k % 2 == 1 {
                // Read only every other move, so that several points are
                // stale at once.
                let fresh = &mut VCTState::from_board(state.game().board(), Black, 4, 1);
                assert_eq!(state.sorted_attacks(None), fresh.sorted_attacks(None));
            }
        }
        for _ in &moves {
            state.undo();
        }
        let fresh = &mut VCTState::from_board(&board(), Black, 4, 1);
        assert_eq!(state.sorted_attacks(None), fresh.sorted_attacks(None));
        Ok(())
    }

    /// The same position is another question under another `threat_limit`,
    /// so the two must not share a memo entry, and `next_key` must keep it
    /// as the child does.
    #[test]
    fn test_key_separates_the_threat_limit() {
        let one = &mut VCTState::from_board(&board(), Black, 4, 1);
        let three = &mut VCTState::from_board(&board(), Black, 4, 3);
        assert_eq!(one.key().limit, three.key().limit);
        assert_ne!(one.key().position, three.key().position);
        assert_ne!(one.zobrist_hash(), three.zobrist_hash());

        let next: Point = "G7".parse().unwrap();
        let predicted = three.next_key(Some(next));
        assert_eq!(predicted, three.with_move(Some(next), |c| c.key()));
        assert_ne!(predicted, one.next_key(Some(next)));
    }

    /// The same position is a win for one attacker and not the other, so the
    /// two must not share a memo entry.
    #[test]
    fn test_zobrist_hash_separates_the_attacker() {
        let board = board();
        let as_black = VCTState::from_board(&board, Black, 4, 1).zobrist_hash();
        let as_white = VCTState::from_board(&board, White, 4, 1).zobrist_hash();
        assert_ne!(as_black, as_white);

        // Those two also differ in whose turn it is, so pin the attacker on
        // its own: build one state that reaches the same board, turn and
        // limit while attacking as the other colour.
        let next: Point = "G7".parse().unwrap();
        let mut attacking_black = VCTState::from_board(&board, Black, 4, 1);
        attacking_black.play(Some(next));
        let attacking_white = VCTState::from_board(&board.with_stone(Black, next), White, 4, 1);
        assert_eq!(attacking_black.game().turn, attacking_white.game().turn);
        assert_eq!(attacking_black.limit(), attacking_white.limit());
        assert_eq!(
            attacking_black.game().board().zobrist_hash(),
            attacking_white.game().board().zobrist_hash()
        );
        assert_ne!(
            attacking_black.zobrist_hash(),
            attacking_white.zobrist_hash()
        );
    }
}
