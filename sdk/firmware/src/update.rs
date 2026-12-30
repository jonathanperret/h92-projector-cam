//! A new version of this firmware, from the card into the flash. `image.py update` makes the file.
//!
//! `versions` has the format and the order of the writing.
use crate::board::{Board, Reading};
use alloc::vec;
pub use versions::{place, Header, Refusal, HEADER};
use versions::{text, Broken, Writing, SECTOR};

pub const FILE: &str = "SYSTEM/H92.UPD";

/// Of this program. `image.py` reads it by its name in the ELF file's table of symbols, and puts it in the file.
#[no_mangle]
pub static VERSION: [u8; 16] = {
    let (mut v, text) = ([0; 16], env!("CARGO_PKG_VERSION").as_bytes());
    let mut i = 0;
    while i < text.len() {
        v[i] = text[i];
        i += 1;
    }
    v
};
/// The version of this program
pub fn version() -> &'static str {
    text(&VERSION)
}

/// Writes the file's program into the slot that does not run. `on_the_way` is told how many bytes are done, now and then.
pub fn install(
    file: &mut dyn Reading,
    h: &Header,
    board: &mut dyn Board,
    on_the_way: &mut dyn FnMut(&mut dyn Board, usize),
) -> Result<(), Broken> {
    let mut writing = Writing::new(place(board.flash()).ok_or(Broken)?, *h);
    let mut sector = vec![0; SECTOR];
    while writing.wants() > 0 {
        let data = &mut sector[..writing.wants()];
        file.read_at((HEADER + writing.done()) as u64, data)
            .map_err(|_| Broken)?;
        writing.add(board.flash(), data)?;
        on_the_way(board, writing.done());
    }
    writing.finish(board.flash())
}
