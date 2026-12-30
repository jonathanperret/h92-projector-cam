//! Small tools.
pub mod calculator;
pub mod calendar;
pub mod countdown;
pub mod stopwatch;

use super::grid::{entry, Entry, Grid};
use super::notice::Notice;
use super::*;
use crate::art;
use crate::draw::{PictureSize, H};
use alloc::format;
use alloc::string::String;

static ENTRIES: [Entry; 5] = [
    entry(
        Picture::Calculator,
        ORANGE,
        |t| t.calculator,
        |_, _| Box::new(calculator::Calculator::default()),
    ),
    entry(
        Picture::StopWatch,
        GREEN,
        |t| t.stop_watch,
        |_, _| Box::new(stopwatch::StopWatch::default()),
    ),
    entry(
        Picture::Hourglass,
        PINK,
        |t| t.count_down,
        |_, _| Box::new(countdown::CountDown::default()),
    ),
    // Whether it can switch the camera on is not known yet
    entry(Picture::Clock, YELLOW, |t| t.alarm, Notice::being_made),
    entry(
        Picture::Calendar,
        TEAL,
        |t| t.calendar,
        |_, _| Box::new(calendar::Calendar::default()),
    ),
];

pub fn menu() -> Grid {
    Grid::new(&ENTRIES, 3)
}

/// `3:05`
fn minutes_seconds(seconds: u64) -> String {
    format!("{}:{:02}", seconds / 60, seconds % 60)
}

/// What a key does, at the bottom: its sign, then a word. Gives the place after it.
fn hint(c: &mut Canvas, x: i32, key: Picture, words: &str) -> i32 {
    let y = H - 20;
    c.picture(key, PictureSize::Small, x + 9, y, GREY);
    c.text(&art::TEXT, x + 24, y - art::TEXT.height / 2, words, WHITE)
}
fn hint_width(words: &str) -> i32 {
    24 + art::TEXT.width(words)
}
/// Two hints, or one, in the middle.
fn hints(c: &mut Canvas, all: &[(Picture, &str)]) {
    const GAP: i32 = 28;
    let width: i32 = all.iter().map(|h| hint_width(h.1) + GAP).sum::<i32>() - GAP;
    let mut x = (crate::draw::W - width) / 2;
    for (key, words) in all {
        x = hint(c, x, *key, words) + GAP;
    }
}
