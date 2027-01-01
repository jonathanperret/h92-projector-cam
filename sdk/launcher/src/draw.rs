//! The look of the launcher.
use crate::App;
use alloc::format;
use alloc::string::String;
use alloc::vec::Vec;
use embedded_graphics::mono_font::iso_8859_1::{FONT_10X20, FONT_6X13};
use embedded_graphics::mono_font::{MonoFont, MonoTextStyle};
use embedded_graphics::pixelcolor::raw::RawU16;
use embedded_graphics::pixelcolor::Rgb565;
use embedded_graphics::prelude::*;
use embedded_graphics::primitives::{PrimitiveStyle, Rectangle, RoundedRectangle};
use embedded_graphics::text::{Alignment, Baseline, Text, TextStyleBuilder};
use h92::embedded_graphics;
use h92::program::Icon;

const fn rgb(r: u8, g: u8, b: u8) -> Rgb565 {
    Rgb565::new(r >> 3, g >> 2, b >> 3)
}
const BACK: Rgb565 = rgb(14, 18, 32);
const BAR: Rgb565 = rgb(28, 36, 60);
const CHOSEN: Rgb565 = rgb(40, 84, 160);
const WHITE: Rgb565 = rgb(255, 255, 255);
const GREY: Rgb565 = rgb(150, 164, 190);
const PALE: Rgb565 = rgb(205, 220, 245);
const WARNING: Rgb565 = rgb(255, 176, 80);
const LOW: Rgb565 = rgb(240, 70, 60);
/// Behind the first letter of an app without an icon
const COLOURS: [Rgb565; 6] = [
    rgb(200, 72, 72),
    rgb(210, 130, 40),
    rgb(60, 150, 80),
    rgb(40, 140, 160),
    rgb(120, 90, 200),
    rgb(180, 70, 140),
];

const WIDTH: i32 = 320;
const HEIGHT: i32 = 240;
const HEADER: i32 = 28;
const FOOTER: i32 = 20;
/// Height of an app in the list
pub const ROW: i32 = 48;
const ROWS: usize = ((HEIGHT - HEADER - FOOTER) / ROW) as usize;

fn fill(to: &mut impl DrawTarget<Color = Rgb565>, x: i32, y: i32, w: i32, h: i32, round: u32, colour: Rgb565) {
    let area = Rectangle::new(Point::new(x, y), Size::new(w as u32, h as u32));
    let style = PrimitiveStyle::with_fill(colour);
    match round {
        0 => to.fill_solid(&area, colour).ok(),
        n => RoundedRectangle::with_equal_corners(area, Size::new_equal(n))
            .into_styled(style)
            .draw(to)
            .ok(),
    };
}
/// `y` is the middle of the line.
fn text(
    to: &mut impl DrawTarget<Color = Rgb565>,
    text: &str,
    (x, y): (i32, i32),
    font: &MonoFont,
    colour: Rgb565,
    alignment: Alignment,
) {
    let place = TextStyleBuilder::new()
        .alignment(alignment)
        .baseline(Baseline::Middle)
        .build();
    Text::with_text_style(text, Point::new(x, y), MonoTextStyle::new(font, colour), place)
        .draw(to)
        .ok();
}
/// Cut to `most` letters, so that one sees it.
fn short(text: &str, most: usize) -> String {
    if text.chars().count() <= most {
        return text.into();
    }
    text.chars().take(most - 2).chain("..".chars()).collect()
}

fn frame(to: &mut impl DrawTarget<Color = Rgb565>, title: &str, hint: &str) {
    to.clear(BACK).ok();
    fill(to, 0, 0, WIDTH, HEADER, 0, BAR);
    text(
        to,
        &short(title, 26),
        (10, HEADER / 2),
        &FONT_10X20,
        WHITE,
        Alignment::Left,
    );
    text(
        to,
        hint,
        (WIDTH / 2, HEIGHT - FOOTER / 2),
        &FONT_6X13,
        GREY,
        Alignment::Center,
    );
}

/// The battery at the top right, by [`h92::buttons::Buttons::battery_level`].
pub fn battery(to: &mut impl DrawTarget<Color = Rgb565>, level: Option<u8>) {
    let (x, y) = (WIDTH - 38, 8);
    let colour = if level.unwrap_or(0) == 0 { LOW } else { PALE };
    fill(to, x, y, 26, 12, 2, colour);
    fill(to, x + 26, y + 3, 2, 6, 0, colour);
    fill(to, x + 1, y + 1, 24, 10, 0, BAR);
    fill(to, x + 3, y + 3, 4 * level.unwrap_or(0) as i32, 6, 0, colour);
}

/// A title, a text in the middle, and a line at the bottom.
pub fn message(to: &mut impl DrawTarget<Color = Rgb565>, title: &str, body: &str, hint: &str) {
    frame(to, title, hint);
    let lines = wrap(body, 28);
    let top = (HEADER + HEIGHT - FOOTER) / 2 - 12 * (lines.len() as i32 - 1);
    for (i, line) in lines.iter().enumerate() {
        text(
            to,
            line,
            (WIDTH / 2, top + 24 * i as i32),
            &FONT_10X20,
            PALE,
            Alignment::Center,
        );
    }
}
fn wrap(body: &str, most: usize) -> Vec<String> {
    let mut lines: Vec<String> = Vec::new();
    for word in body.split_whitespace() {
        match lines.last_mut() {
            Some(line) if line.chars().count() + 1 + word.chars().count() <= most => {
                line.push(' ');
                line.push_str(word);
            }
            _ => lines.push(word.into()),
        }
    }
    lines
}

fn icon(to: &mut impl DrawTarget<Color = Rgb565>, icon: &Icon, x: i32, y: i32) {
    // 32 pixels on the screen, whatever there is
    const SIDE: u32 = 32;
    let pixels = (0..SIDE * SIDE).filter_map(|i| {
        let (px, py) = (i % SIDE, i / SIDE);
        let at = py * icon.side / SIDE * icon.side + px * icon.side / SIDE;
        let p = *icon.pixels.get(at as usize)?;
        let point = Point::new(x + px as i32, y + py as i32);
        (p != Icon::CLEAR).then(|| Pixel(point, Rgb565::from(RawU16::new(p))))
    });
    to.draw_iter(pixels).ok();
}
fn letter(to: &mut impl DrawTarget<Color = Rgb565>, app: &App, x: i32, y: i32) {
    let sum = app.title.bytes().fold(0, |s: usize, b| s * 7 % 1021 + b as usize);
    let colour = if app.problem.is_some() {
        BAR
    } else {
        COLOURS[sum % COLOURS.len()]
    };
    fill(to, x, y, 32, 32, 7, colour);
    let first: String = app.title.chars().take(1).flat_map(char::to_uppercase).collect();
    let first = if app.problem.is_some() { "!" } else { &first };
    text(to, first, (x + 16, y + 16), &FONT_10X20, WHITE, Alignment::Center);
}

fn size(bytes: u64) -> String {
    match bytes.div_ceil(1024) {
        k @ 0..1000 => format!("{k} KB"),
        k => format!("{}.{} MB", k / 1024, k % 1024 * 10 / 1024),
    }
}

/// One app, [`ROW`] pixels high, across the screen from `y` on.
pub fn draw_row(to: &mut impl DrawTarget<Color = Rgb565>, app: &App, y: i32, selected: bool) {
    if selected {
        fill(to, 4, y + 2, WIDTH - 14, ROW - 4, 8, CHOSEN);
    }
    match &app.icon {
        Some(i) => icon(to, i, 12, y + 8),
        None => letter(to, app, 12, y + 8),
    }
    let colour = if app.problem.is_some() { GREY } else { WHITE };
    text(
        to,
        &short(&app.title, 25),
        (54, y + 16),
        &FONT_10X20,
        colour,
        Alignment::Left,
    );
    let (below, colour) = match app.problem {
        Some(e) => (format!("{e}"), WARNING),
        None => {
            let file = app.path.rsplit('/').next().unwrap_or_default();
            (
                format!("{}, {}", short(file, 28), size(app.size)),
                if selected { PALE } else { GREY },
            )
        }
    };
    text(
        to,
        &short(&below, 42),
        (54, y + 35),
        &FONT_6X13,
        colour,
        Alignment::Left,
    );
}

/// The list with the selected app in view; `first` was the first one shown before. Gives the first one shown now.
pub fn list(
    to: &mut impl DrawTarget<Color = Rgb565>,
    title: &str,
    apps: &[App],
    selected: usize,
    first: usize,
) -> usize {
    frame(to, title, "Up, down: choose   OK: start   Power: leave");
    let first = first
        .clamp((selected + 1).saturating_sub(ROWS), selected)
        .min(apps.len().saturating_sub(ROWS));
    for (i, app) in apps.iter().enumerate().skip(first).take(ROWS) {
        draw_row(to, app, HEADER + ROW * (i - first) as i32, i == selected);
    }
    if apps.len() > ROWS {
        let (height, all) = (ROW * ROWS as i32 - 8, apps.len() as i32);
        let bar = (height * ROWS as i32 / all).max(12);
        let at = (height - bar) * first as i32 / (all - ROWS as i32);
        fill(to, WIDTH - 6, HEADER + 4, 3, height, 0, BAR);
        fill(to, WIDTH - 6, HEADER + 4 + at, 3, bar, 0, GREY);
    }
    first
}
