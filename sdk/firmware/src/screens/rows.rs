//! A list of rows, one of them chosen: settings, apps.
use super::*;
use crate::art;
use crate::draw::{Area, PictureSize, W};
use h92::program::Icon;

pub enum Mark<'a> {
    Picture(Picture),
    Icon(&'a Icon),
}
pub struct Row<'a> {
    pub mark: Mark<'a>,
    pub colour: Colour,
    pub text: &'a str,
    /// On the right
    pub value: String,
}

pub const ROW: i32 = 40;
pub const SHOWN: usize = 5;
const TOP: i32 = 36;
/// Where the text starts, and what is kept free on the right
pub const TEXT_AT: i32 = 50;
pub const RIGHT: i32 = W - 24 + 8 - 12;

/// Moves by `step` in a list of `count` that goes round.
pub fn round_trip(at: usize, step: i32, count: usize) -> usize {
    (at as i32 + step).rem_euclid(count.max(1) as i32) as usize
}
/// The first row to show so that `chosen` is in sight, near the middle if it can be.
pub fn first_shown(chosen: usize, count: usize, shown: usize) -> usize {
    chosen.saturating_sub(shown / 2).min(count.saturating_sub(shown))
}

/// The whole screen, below the bar.
pub fn draw_list<'a>(
    c: &mut Canvas,
    title: &str,
    look: Look,
    count: usize,
    chosen: usize,
    row: impl Fn(usize) -> Row<'a>,
) {
    c.centred(&art::TEXT, W / 2, 14, title, look.colour);
    let first = first_shown(chosen, count, SHOWN);
    for i in (first..count).take(SHOWN) {
        let y = TOP + (i - first) as i32 * ROW;
        let (area, r) = (Area::new(8, y, W - 24, ROW - 4), row(i));
        let is_chosen = i == chosen;
        c.round(area, 12, if is_chosen { r.colour } else { NIGHT });
        let (ink, faint) = if is_chosen { (BLACK, BLACK) } else { (WHITE, r.colour) };
        let middle = y + area.h / 2;
        match r.mark {
            Mark::Picture(p) => c.picture(p, PictureSize::Middle, 28, middle, faint),
            Mark::Icon(icon) => c.icon(icon, 32, 28, middle),
        }
        let free = RIGHT - TEXT_AT - art::TEXT.width(&r.value);
        let text = art::TEXT.fitted(r.text, free);
        c.text(&art::TEXT, TEXT_AT, middle - art::TEXT.height / 2, &text, ink);
        c.ending(&art::TEXT, RIGHT, middle, &r.value, faint);
    }
    if count <= SHOWN {
        return;
    }
    // Where in the list these rows are
    let (track, part) = (SHOWN as i32 * ROW - 4, count as i32);
    c.round(Area::new(W - 10, TOP, 4, track), 2, NIGHT);
    let thumb = Area::new(
        W - 10,
        TOP + track * first as i32 / part,
        4,
        (track * SHOWN as i32 / part).max(8),
    );
    c.round(thumb, 2, GREY);
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn the_chosen_row_is_in_sight() {
        for chosen in 0..9 {
            let first = first_shown(chosen, 9, 5);
            assert!((first..first + 5).contains(&chosen) && first + 5 <= 9);
        }
        assert_eq!(first_shown(1, 2, 4), 0);
        assert_eq!((round_trip(0, -1, 3), round_trip(0, 1, 0)), (2, 0));
    }
}
