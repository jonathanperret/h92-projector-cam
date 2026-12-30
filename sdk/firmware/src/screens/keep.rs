//! The numbers of new files.
use super::Context;
use crate::board::FileError;
use crate::names::{after, Kind};

/// Gives each new file the number after the highest one on the card, which it reads only once for each card.
pub struct Counter {
    kind: &'static Kind,
    /// The next number, and the card that it is for
    next: Option<(u32, u32)>,
}
impl Counter {
    pub fn new(kind: &'static Kind) -> Counter {
        Counter { kind, next: None }
    }
    /// `make` makes the file with this path, or says [`FileError::Exists`]: no file is written over. Gives its number.
    pub fn create(
        &mut self,
        cx: &mut Context,
        mut make: impl FnMut(&mut Context, &str) -> Result<(), FileError>,
    ) -> Result<u32, FileError> {
        for _ in 0..2 {
            let number = match self.next.take() {
                Some((number, card)) if card == cx.card => number,
                _ => match cx.board.files().list(self.kind.folder) {
                    Ok(names) => self
                        .kind
                        .next(names.iter().map(|n| n.as_str()))
                        .ok_or(FileError::Full)?,
                    Err(FileError::NotFound) => 0,
                    Err(e) => return Err(e),
                },
            };
            match make(cx, &self.kind.path(number)) {
                // Another card than thought
                Err(FileError::Exists) => {}
                Err(e) => return Err(e),
                Ok(()) => {
                    // The last number has none after it: the next file looks for a gap
                    self.next = after(number).map(|n| (n, cx.card));
                    return Ok(number);
                }
            }
        }
        Err(FileError::Failed)
    }
}
