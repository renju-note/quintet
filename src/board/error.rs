use std::fmt;

/// Why a value could not be read: a board, a point, a player or a line
/// from text, a point from its `u8` code, a [`SolveMode`] from its name
/// or code.
///
/// What went wrong is in its [`Display`](fmt::Display) message, which is
/// for a person to read: its wording is not part of the API.
///
/// [`SolveMode`]: crate::mate::SolveMode
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ParseError {
    message: &'static str,
}

impl ParseError {
    pub(crate) const fn new(message: &'static str) -> Self {
        Self { message }
    }
}

impl fmt::Display for ParseError {
    fn fmt(&self, f: &mut fmt::Formatter) -> fmt::Result {
        f.write_str(self.message)
    }
}

impl std::error::Error for ParseError {}

#[cfg(test)]
mod tests {
    use crate::board::{Board, Point};

    #[test]
    fn test_error() {
        let e = "Z1".parse::<Point>().unwrap_err();
        assert_eq!(e.to_string(), "Failed to parse x part.");
        let e: Box<dyn std::error::Error> = Box::new(e);
        assert_eq!(e.to_string(), "Failed to parse x part.");
        assert!(Point::try_from(225).is_err());
        assert!("H8,H8,Z1".parse::<Board>().is_err());
    }
}
