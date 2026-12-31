//! The screens, a module each, and what they have in common.
pub mod album;
pub mod apps;
pub mod camera;
pub mod computer;
pub mod date;
pub mod grid;
pub mod home;
mod keep;
pub mod music;
pub mod notice;
pub mod player;
pub mod rows;
pub mod settings;
pub mod tools;
mod update;
pub mod video;

use crate::art::{self, Picture};
use crate::board::Board;
use crate::draw::{rgb, Area, Canvas, Colour, PictureSize, H, W};
use crate::input::Input;
use crate::settings::{Item, Settings};
use crate::text::Texts;
use alloc::boxed::Box;
use alloc::format;
use alloc::string::String;
use h92::clock::DateTime;
use h92::Micros;

/// Black is no light: in the projection only the shapes are seen, on the wall itself.
pub const BLACK: Colour = 0;
pub const WHITE: Colour = rgb(255, 255, 255);
pub const GREY: Colour = rgb(140, 146, 160);
/// Behind a row that is not chosen
pub const NIGHT: Colour = rgb(30, 32, 48);
pub const RED: Colour = rgb(255, 82, 82);
pub const ORANGE: Colour = rgb(255, 150, 40);
pub const YELLOW: Colour = rgb(255, 208, 50);
pub const GREEN: Colour = rgb(70, 210, 110);
pub const TEAL: Colour = rgb(40, 200, 205);
pub const BLUE: Colour = rgb(80, 150, 255);
pub const VIOLET: Colour = rgb(165, 120, 255);
pub const PINK: Colour = rgb(255, 110, 190);

/// Height of the bar with the time and the battery, which the app draws over each screen
pub const BAR: i32 = 26;

/// What a screen draws from, beside its own state.
pub struct View<'a> {
    pub settings: &'a Settings,
    pub date: Option<DateTime>,
    pub now: Micros,
}
impl View<'_> {
    pub fn texts(&self) -> &'static Texts {
        self.settings.texts()
    }
}
/// What a screen can look at and change.
pub struct Context<'a> {
    pub settings: &'a mut Settings,
    pub board: &'a mut dyn Board,
    pub date: Option<DateTime>,
    pub now: Micros,
    /// Another number after each change of the memory card
    pub card: u32,
}
impl Context<'_> {
    pub fn texts(&self) -> &'static Texts {
        self.settings.texts()
    }
}

pub enum Action {
    /// Nothing has changed
    None,
    /// Something has: draw again
    Draw,
    Open(Box<dyn Screen>),
    /// To the screen before; from the home menu, nothing
    Back,
    /// Back to the screen before, with a few words for two seconds
    BackSaying(fn(&Texts) -> &'static str),
    /// A few words for two seconds
    Say(fn(&Texts) -> &'static str),
}

pub trait Screen {
    /// Puts a whole picture under what [`Screen::draw`] adds, just before it. If it gives false, that begins on black.
    fn backdrop(&mut self, _: &mut dyn Board) -> bool {
        false
    }
    /// The whole picture; it is black when this is called, but for a [`Screen::backdrop`].
    fn draw(&self, c: &mut Canvas, v: &View);
    /// A key. The app itself takes the long presses of the projector's and the power key, and the short one of the power
    /// key, which goes back.
    fn input(&mut self, input: Input, cx: &mut Context) -> Action;
    /// Called about 60 times a second, for what moves by itself.
    fn tick(&mut self, _: &mut Context) -> Action {
        Action::None
    }
    /// The screen is closed, or the camera goes off.
    fn leave(&mut self, _: &mut dyn Board) {}
    /// While true, the bar at the top is left out: a photo is seen whole.
    fn hides_bar(&self) -> bool {
        false
    }
    fn allows_projector(&self) -> bool {
        true
    }
    /// While true, neither the light nor the camera goes off by itself.
    fn keeps_awake(&self) -> bool {
        false
    }
    /// While true, the camera does not go off by itself, but the light does: music needs no screen.
    fn keeps_on(&self) -> bool {
        false
    }
    /// The page of the alarm clock comes over this one: what plays pauses.
    fn covered(&mut self, _: &mut dyn Board) {}
    /// While true, the alarm clock waits.
    fn holds_alarm(&self) -> bool {
        false
    }
    /// While true, a dark screen lights up.
    fn wakes(&self) -> bool {
        false
    }
}

/// A screen reads as a picture and a colour first: both follow it from the home menu.
#[derive(Clone, Copy)]
pub struct Look {
    pub picture: Picture,
    pub colour: Colour,
}

/// `3:05`
fn minutes_seconds(seconds: u64) -> String {
    format!("{}:{:02}", seconds / 60, seconds % 60)
}

/// At the bottom of what plays: how far it is, in milliseconds, what the check mark does now, and the volume.
fn draw_progress(c: &mut Canvas, v: &View, colour: Colour, paused: bool, at: u64, all: u64) {
    let (row, at) = (H - 16, at.min(all));
    let sign = if paused { Picture::Play } else { Picture::Pause };
    c.picture(sign, PictureSize::Small, 19, row, colour);
    let time = format!("{} / {}", minutes_seconds(at / 1000), minutes_seconds(all / 1000));
    c.text(&art::TEXT, 36, row - art::TEXT.height / 2, &time, WHITE);
    let volume = format!("{}", v.settings.get(Item::Volume));
    c.ending(&art::TEXT, W - 12, row, &volume, WHITE);
    c.picture(Picture::Speaker, PictureSize::Small, W - 48, row, GREY);
    let line = Area::new(12, H - 36, W - 24, 6);
    c.round(line, 3, GREY);
    let done = (line.w as u64 * at / all.max(1)) as i32;
    c.round(Area::new(line.x, line.y, done.clamp(6, line.w), line.h), 3, colour);
}
/// The volume, while something plays
fn louder(cx: &mut Context, step: i8) {
    let volume = cx.settings.get(Item::Volume).saturating_add_signed(step);
    cx.settings.set(Item::Volume, volume.min(10));
}

/// A question with its two answers, the chosen one lit.
fn draw_question(c: &mut Canvas, t: &Texts, question: &str, chosen: bool) {
    c.centred(&art::TEXT, W / 2, 104, question, WHITE);
    for (yes, x, text, colour) in [(true, 20, t.yes, RED), (false, 170, t.no, GREEN)] {
        let area = Area::new(x, 144, 130, 56);
        c.round(area, 18, if yes == chosen { colour } else { NIGHT });
        let (x, y) = area.middle();
        c.centred(&art::BIG, x, y, text, if yes == chosen { BLACK } else { colour });
    }
}
