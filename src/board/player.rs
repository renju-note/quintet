use super::error::ParseError;
use std::convert::{From, TryFrom};
use std::str::FromStr;

#[derive(Debug, PartialEq, Eq, Clone, Copy)]
pub enum Player {
    Black,
    White,
}

pub(super) use Player::*;

impl Player {
    pub fn opponent(&self) -> Self {
        if self.is_black() { White } else { Black }
    }

    pub fn is_black(&self) -> bool {
        *self == Black
    }

    pub fn is_white(&self) -> bool {
        *self == White
    }

    /// 0 for Black, 1 for White: where the player's half of a table kept
    /// for both players is.
    pub fn index(&self) -> usize {
        *self as usize
    }
}

impl From<bool> for Player {
    fn from(value: bool) -> Self {
        if value { Black } else { White }
    }
}

impl From<Player> for bool {
    fn from(value: Player) -> Self {
        value.is_black()
    }
}

impl TryFrom<char> for Player {
    type Error = ParseError;

    fn try_from(value: char) -> Result<Self, Self::Error> {
        match value {
            'o' => Ok(Black),
            'x' => Ok(White),
            _ => Err(ParseError::new("Invalid player")),
        }
    }
}

impl From<Player> for char {
    fn from(value: Player) -> Self {
        match value {
            Black => 'o',
            White => 'x',
        }
    }
}

impl FromStr for Player {
    type Err = ParseError;

    fn from_str(s: &str) -> Result<Self, Self::Err> {
        let c = s.trim().chars().next().ok_or(ParseError::new("empty"))?;
        Self::try_from(c)
    }
}
