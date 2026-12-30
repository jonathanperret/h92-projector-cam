//! Rocks drift in from the right. The ship steers up and down and fires by itself, faster while the check mark is held:
//! as one key is seen at a time, that is instead of steering. Big rocks split in two. Three ships; the rocks get faster
//! every 250 points.
//!
//! [`Game::step`] advances by 1/64 s, [`Game::draw`] draws 320 x 240 palette indices, [`colour`] gives their colours.
//! Positions are in 1/32 pixel.
#![cfg_attr(target_os = "none", no_std)]

extern crate alloc;

use alloc::vec::Vec;
use core::fmt::Write;
use games_kit::fixed::{Rng, cos, sin};
use games_kit::letters::{Line, Size::*};
use games_kit::raster::{Raster, disc, rect};
use games_kit::text::Fonts;
use games_kit::{Held, Pixels};

const BLACK: u8 = 0;
const WHITE: u8 = 1;
const PANEL: u8 = 2;
const DIM: u8 = 3;
const TEXT: u8 = 4;
const ORANGE: u8 = 5;
const RED: u8 = 6;
const YELLOW: u8 = 7;
const BLUE: u8 = 8;
/// Three, the far ones first
const STARS: u8 = 9;
/// Four kinds, two shades each
const ROCKS: u8 = 12;
static COLOURS: [(u8, u8, u8); 20] = [
    (0, 0, 0),
    (255, 255, 255),
    (30, 36, 52),
    (140, 150, 170),
    (232, 236, 242),
    (236, 110, 40),
    (232, 64, 60),
    (250, 212, 72),
    (84, 150, 250),
    (78, 84, 104),
    (128, 136, 156),
    (200, 210, 230),
    (104, 88, 72),
    (150, 130, 106),
    (90, 84, 96),
    (136, 128, 146),
    (120, 76, 56),
    (170, 116, 84),
    (80, 96, 88),
    (124, 146, 132),
];
/// Red, green and blue of a palette index.
pub fn colour(i: u8) -> (u8, u8, u8) {
    COLOURS.get(i as usize).copied().unwrap_or_default()
}

/// A pixel.
const P: i32 = 32;
const SHIP_X: i32 = 40 * P;
/// The room between the two bars
const TOP: i32 = 22 * P;
const BOTTOM: i32 = 240 * P;
/// Steps between two shots, and with the check mark held
const FIRE: u32 = 24;
const FAST_FIRE: u32 = 11;
const LEVEL: u32 = 250;

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Screen {
    Title,
    Play,
    Pause,
    Over,
}
/// Something to hear once.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Cue {
    Shot,
    Break,
    Crash,
    Level,
    Over,
}

#[derive(Clone, Copy)]
pub struct Rock {
    pub x: i32,
    pub y: i32,
    vx: i32,
    vy: i32,
    /// Pixels
    pub r: i32,
    kind: u8,
    /// Where its craters are
    turn: i32,
}
struct Spark {
    x: i32,
    y: i32,
    vx: i32,
    vy: i32,
    left: u8,
    colour: u8,
}

pub struct Game {
    pub screen: Screen,
    /// The player wants to leave the game.
    pub quit: bool,
    pub y: i32,
    vy: i32,
    pub lives: u32,
    pub score: u32,
    pub best: u32,
    pub level: u32,
    /// Steps during which nothing hits the ship
    safe: u32,
    reload: u32,
    next_rock: u32,
    time: u32,
    /// Steps on this screen
    since: u32,
    pub rocks: Vec<Rock>,
    shots: Vec<(i32, i32)>,
    sparks: Vec<Spark>,
    stars: [(i32, i32); 70],
    pub cues: [Option<Cue>; 4],
    before: Held,
    rng: Rng,
    fonts: Fonts,
}

fn near(dx: i32, dy: i32, pixels: i32) -> bool {
    let (dx, dy) = (dx / P, dy / P);
    dx * dx + dy * dy < pixels * pixels
}

impl Game {
    pub fn new(seed: u32) -> Game {
        let mut rng = Rng(seed | 1);
        let stars = core::array::from_fn(|_| (rng.below(320) as i32, 22 + rng.below(218) as i32));
        Game {
            screen: Screen::Title,
            quit: false,
            y: (TOP + BOTTOM) / 2,
            vy: 0,
            lives: 3,
            score: 0,
            best: 0,
            level: 1,
            safe: 0,
            reload: 0,
            next_rock: 60,
            time: 0,
            since: 0,
            rocks: Vec::new(),
            shots: Vec::new(),
            sparks: Vec::new(),
            stars,
            cues: [None; 4],
            // What is held when the game starts is not a press
            before: Held(0xff),
            rng,
            fonts: Fonts::load(BLACK, WHITE),
        }
    }

    fn cue(&mut self, c: Cue) {
        if let Some(slot) = self.cues.iter_mut().find(|s| s.is_none()) {
            *slot = Some(c);
        }
    }
    fn range(&mut self, from: i32, to: i32) -> i32 {
        from + self.rng.below((to - from + 1) as u32) as i32
    }
    fn go(&mut self, screen: Screen) {
        (self.screen, self.since) = (screen, 0);
    }
    fn start(&mut self) {
        (self.y, self.vy) = ((TOP + BOTTOM) / 2, 0);
        (self.lives, self.score, self.level) = (3, 0, 1);
        (self.safe, self.reload, self.next_rock) = (0, 0, 60);
        self.rocks.clear();
        self.shots.clear();
        self.sparks.clear();
        self.go(Screen::Play);
    }

    /// 1/64 s with these keys down.
    pub fn step(&mut self, held: Held) {
        self.cues = [None; 4];
        let new = Held(held.0 & !self.before.0);
        self.before = held;
        self.since += 1;
        if self.screen != Screen::Pause {
            self.time += 1;
        }
        match self.screen {
            Screen::Title => {
                if new.has(Held::POWER) {
                    self.quit = true;
                } else if new.has(Held::OK) {
                    self.start();
                }
            }
            Screen::Pause => {
                if new.has(Held::POWER) {
                    self.quit = true;
                } else if new.0 != 0 {
                    self.go(Screen::Play);
                }
            }
            Screen::Play => {
                if new.has(Held::POWER) {
                    self.go(Screen::Pause);
                    return;
                }
                self.ship(held);
                self.fly();
                self.collide();
            }
            Screen::Over => {
                self.fly();
                if new.has(Held::POWER) {
                    self.quit = true;
                } else if new.has(Held::OK) && self.since > 64 {
                    self.start();
                }
            }
        }
    }

    fn ship(&mut self, held: Held) {
        self.vy += 3 * (held.has(Held::DOWN) as i32 - held.has(Held::UP) as i32);
        self.vy -= self.vy / 16 + self.vy.signum();
        self.y = (self.y + self.vy).clamp(TOP + 9 * P, BOTTOM - 9 * P);
        self.safe = self.safe.saturating_sub(1);
        self.reload = self.reload.saturating_sub(1);
        // Held, the check mark does not wait for the slow shot to be due
        if held.has(Held::OK) {
            self.reload = self.reload.min(FAST_FIRE);
        }
        if self.reload == 0 {
            self.reload = if held.has(Held::OK) { FAST_FIRE } else { FIRE };
            self.shots.push((SHIP_X + 12 * P, self.y));
            self.cue(Cue::Shot);
        }
        if self.time.is_multiple_of(64) {
            self.score += 1;
        }
        self.next_rock = self.next_rock.saturating_sub(1);
        if self.next_rock == 0 {
            let r = self.range(7, 18);
            let rock = Rock {
                x: (330 + r) * P,
                y: self.range(TOP + r * P, BOTTOM - r * P),
                vx: -(18 + self.range(0, 20) + self.level as i32 * 5),
                vy: self.range(-6, 6),
                r,
                kind: self.rng.below(4) as u8,
                turn: self.range(0, 0xffff),
            };
            self.rocks.push(rock);
            self.next_rock = 100u32.saturating_sub(self.level * 8).max(24) + self.rng.below(40);
        }
    }

    /// All that moves by itself.
    fn fly(&mut self) {
        for r in &mut self.rocks {
            r.x += r.vx;
            r.y += r.vy;
            if r.y < TOP + r.r * P && r.vy < 0 || r.y > BOTTOM - r.r * P && r.vy > 0 {
                r.vy = -r.vy;
            }
        }
        self.rocks.retain(|r| r.x > -(r.r + 10) * P);
        for s in &mut self.shots {
            s.0 += 9 * P / 2;
        }
        self.shots.retain(|s| s.0 < 330 * P);
        for p in &mut self.sparks {
            p.x += p.vx;
            p.y += p.vy;
            p.left -= 1;
        }
        self.sparks.retain(|p| p.left > 0);
    }

    fn collide(&mut self) {
        let mut shot = 0;
        while let Some(&(x, y)) = self.shots.get(shot) {
            match self.rocks.iter().position(|r| near(x - r.x, y - r.y, r.r + 1)) {
                Some(rock) => {
                    self.shots.swap_remove(shot);
                    self.split(rock);
                }
                None => shot += 1,
            }
        }
        if self.safe > 0 {
            return;
        }
        let y = self.y;
        if let Some(i) = self.rocks.iter().position(|r| near(SHIP_X - r.x, y - r.y, r.r + 7)) {
            self.rocks.swap_remove(i);
            self.burst(SHIP_X, y, 28, &[RED, ORANGE, YELLOW, WHITE]);
            self.lives -= 1;
            self.safe = 160;
            self.cue(Cue::Crash);
            if self.lives == 0 {
                self.best = self.best.max(self.score);
                self.cue(Cue::Over);
                self.go(Screen::Over);
            }
        }
    }
    fn split(&mut self, rock: usize) {
        let r = self.rocks.swap_remove(rock);
        let big = r.r >= 12;
        self.score += if big { 25 } else { 10 };
        self.burst(r.x, r.y, 10, &[YELLOW, ORANGE, ROCKS + 1]);
        self.cue(Cue::Break);
        if big {
            for way in [-1, 1] {
                self.rocks.push(Rock {
                    vx: r.vx - 6,
                    vy: way * 14,
                    r: r.r * 3 / 5,
                    turn: r.turn + way * 9000,
                    ..r
                });
            }
        }
        let level = 1 + self.score / LEVEL;
        if level > self.level {
            self.level = level;
            self.cue(Cue::Level);
        }
    }
    fn burst(&mut self, x: i32, y: i32, n: usize, colours: &[u8]) {
        for &colour in colours.iter().cycle().take(n) {
            let (a, speed, left) = (self.range(0, 0xffff), self.range(8, 48), self.range(24, 58) as u8);
            self.sparks.push(Spark {
                x,
                y,
                vx: (cos(a) * speed) >> 14,
                vy: (sin(a) * speed) >> 14,
                left,
                colour,
            });
        }
    }

    pub fn draw(&self, b: &mut Pixels) {
        b.fill(BLACK);
        for (i, &(x, y)) in self.stars.iter().enumerate() {
            let near = 1 + i as i32 % 3;
            let x = (x * 4 - self.time as i32 * near) >> 2;
            rect(b, x.rem_euclid(320), y, 1, 1, STARS + near as u8 - 1);
        }
        for r in &self.rocks {
            let (x, y, base) = (r.x / P, r.y / P, ROCKS + r.kind * 2);
            disc(b, x, y, r.r, base + 1);
            disc(b, x, y, r.r - 2, base);
            for k in 0..3 {
                let a = r.turn + k * 21_845 + self.time as i32 * 150;
                let at = |v: i32| (v * r.r) >> 15;
                disc(b, x + at(cos(a)), y + at(sin(a)), r.r / 6, base + 1);
            }
        }
        for s in &self.shots {
            rect(b, s.0 / P - 4, s.1 / P - 1, 8, 2, YELLOW);
        }
        if self.screen != Screen::Title && self.lives > 0 && self.safe / 8 % 2 == 0 {
            self.ship_at(b, SHIP_X / P, self.y / P);
        }
        for p in &self.sparks {
            rect(b, p.x / P, p.y / P, 2, 2, p.colour);
        }
        match self.screen {
            Screen::Title => self.title(b),
            Screen::Play => self.bar(b),
            Screen::Pause => {
                self.bar(b);
                rect(b, 70, 88, 180, 72, PANEL);
                self.fonts.centred(b, "PAUSE", 160, 94, Big, YELLOW);
                self.fonts.centred(b, "✓ go on", 160, 119, Bold, TEXT);
                self.fonts.centred(b, "⏻ leave", 160, 138, Bold, TEXT);
            }
            Screen::Over => {
                self.bar(b);
                rect(b, 60, 66, 200, 116, PANEL);
                self.fonts.centred(b, "GAME OVER", 160, 72, Big, RED);
                let mut l = Line::new();
                let _ = write!(l, "score {}   best {}", self.score, self.best);
                self.fonts.centred(b, l.str(), 160, 100, Bold, TEXT);
                if self.score == self.best {
                    self.fonts.centred(b, "the best so far!", 160, 118, Small, YELLOW);
                }
                self.fonts.centred(b, "✓ again", 160, 138, Bold, TEXT);
                self.fonts.centred(b, "⏻ leave", 160, 157, Bold, TEXT);
            }
        }
    }
    fn ship_at(&self, b: &mut Pixels, x: i32, y: i32) {
        let mut r = Raster::new();
        let mut triangle = |p: [(i32, i32); 3], colour| r.fill(b, &p.map(|p| (p.0 * 16, p.1 * 16)), colour, false);
        let flame = 6 + self.time as i32 / 2 % 3 * 3;
        let hot = if self.time & 2 == 0 { ORANGE } else { YELLOW };
        triangle([(x - 10, y - 4), (x - 10, y + 4), (x - 10 - flame, y)], hot);
        triangle([(x - 10, y - 8), (x + 12, y), (x - 10, y + 8)], TEXT);
        rect(b, x - 4, y - 2, 6, 4, BLUE);
    }
    fn bar(&self, b: &mut Pixels) {
        rect(b, 0, 0, 320, 21, PANEL);
        let mut l = Line::new();
        let _ = write!(l, "SCORE {}   LEVEL {}", self.score, self.level);
        self.fonts.put(b, l.str(), 8, 4, Bold, TEXT);
        for i in 0..self.lives as i32 {
            let (x, mut r) = (304 - i * 16, Raster::new());
            let points = [(x - 6, 5), (x + 6, 10), (x - 6, 15)];
            r.fill(b, &points.map(|p| (p.0 * 16, p.1 * 16)), TEXT, false);
        }
    }
    fn title(&self, b: &mut Pixels) {
        self.ship_at(b, 60, 62);
        disc(b, 262, 62, 18, ROCKS + 1);
        disc(b, 262, 62, 16, ROCKS);
        disc(b, 256, 56, 3, ROCKS + 1);
        disc(b, 268, 66, 4, ROCKS + 1);
        self.fonts.centred(b, "R O C K S", 160, 52, Big, ORANGE);
        self.fonts.centred(b, "the ship fires by itself", 160, 96, Bold, DIM);
        self.fonts.centred(b, "△ ▽ steer", 160, 122, Bold, TEXT);
        self.fonts.centred(b, "✓ held: fire faster", 160, 142, Bold, TEXT);
        self.fonts.centred(b, "⏻ pause", 160, 162, Bold, TEXT);
        self.fonts.centred(b, "✓ PLAY     ⏻ LEAVE", 160, 204, Bold, YELLOW);
    }
}
