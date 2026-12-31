//! Shards: a small ship turns and glides among splinters that drift about, and what leaves the field on one side comes
//! back on the other. Shots split the large ones. Three ships; each wave has one large splinter more.
//!
//! It is made for a remote control whose buttons come 50 to 100 ms late: turns begin slowly, shots go on while A is held,
//! the ship is smaller than it looks.
//!
//! [`Game::step`] advances by 1/64 s, [`Game::draw`] draws 320 x 240 palette indices, [`colour`] gives their colours.
//! Positions are in 1/256 pixel. [`receiver`] hears the remote control.
#![cfg_attr(target_os = "none", no_std)]

extern crate alloc;

pub mod receiver;

use alloc::vec::Vec;
use core::fmt::Write;
use games_kit::fixed::{Rng, cos, sin};
use games_kit::letters::{Line, Size::*};
use games_kit::raster::{Raster, disc, line, rect};
use games_kit::text::Fonts;
use games_kit::{HEIGHT, Pixels, WIDTH};

/// The buttons of the remote control, as bits.
pub const LEFT: u8 = 1;
pub const RIGHT: u8 = 2;
pub const UP: u8 = 4;
pub const DOWN: u8 = 8;
pub const A: u8 = 16;
pub const B: u8 = 32;
pub const C: u8 = 64;
pub const START: u8 = 128;

const BLACK: u8 = 0;
const WHITE: u8 = 1;
const PANEL: u8 = 2;
const TEXT: u8 = 3;
const ORANGE: u8 = 4;
const RED: u8 = 5;
const YELLOW: u8 = 6;
const BLUE: u8 = 7;
const GREEN: u8 = 8;
const DIM: u8 = 9;
/// Four kinds: the edge, one side, the other side
const SHARDS: u8 = 10;
static COLOURS: [(u8, u8, u8); 22] = [
    (0, 0, 0),
    (255, 255, 255),
    (30, 36, 52),
    (232, 236, 242),
    (240, 120, 40),
    (236, 64, 60),
    (250, 212, 72),
    (84, 160, 250),
    (80, 210, 110),
    (96, 106, 130),
    (120, 220, 220),
    (24, 110, 124),
    (16, 74, 90),
    (230, 150, 240),
    (124, 56, 140),
    (82, 34, 98),
    (250, 190, 120),
    (150, 84, 40),
    (102, 54, 26),
    (160, 230, 130),
    (62, 124, 48),
    (38, 84, 32),
];
/// Red, green and blue of a palette index.
pub fn colour(i: u8) -> (u8, u8, u8) {
    COLOURS.get(i as usize).copied().unwrap_or_default()
}

/// A pixel.
const P: i32 = 256;
/// Rows above and below the field
const BAR: i32 = 18;
const STRIP: i32 = 20;
const WIDE: i32 = WIDTH as i32 * P;
const HIGH: i32 = (HEIGHT as i32 - BAR - STRIP) * P;

/// The angle of a step at the start of a turn, what each step adds, and the most: half a turn a second
const TURN: (i32, i32, i32) = (150, 20, 512);
const THRUST: i32 = 9;
const FASTEST: i32 = 2 * P;
/// Steps between two shots, their life, and the most at a time
const FIRE: u32 = 14;
const RANGE: u32 = 46;
const SHOTS: usize = 5;
/// Steps of shield in all: 3 s
pub const SHIELD: u32 = 192;
/// Steps between two jumps
const JUMP: u32 = 96;
/// Radii in pixels, the largest first, and the points for each
const SIZES: [(i32, u32); 3] = [(23, 20), (14, 50), (8, 100)];

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Screen {
    Title,
    Play,
    Pause,
    Over,
}

/// What the player does.
#[derive(Clone, Copy, Default, Debug)]
pub struct Input {
    /// The buttons heard from the remote control, or a moment ago
    pub remote: u8,
    /// Its pilot's level above the noise in decibels, `None` without a pilot
    pub pilot: Option<u32>,
    /// The camera's own buttons, with the same bits; START leaves too, when the game rests
    pub camera: u8,
}

#[derive(Clone, Copy, Default, PartialEq, Eq, Debug)]
pub struct Place {
    pub x: i32,
    pub y: i32,
}
impl Place {
    /// Moves on, round the edges.
    fn go(&mut self, by: Place) {
        self.x = (self.x + by.x).rem_euclid(WIDE);
        self.y = (self.y + by.y).rem_euclid(HIGH);
    }
    /// Whether another place is nearer than so many pixels, round the edges too.
    fn near(self, to: Place, pixels: i32) -> bool {
        let way = |a: i32, b: i32, all: i32| {
            let d = (a - b).abs();
            d.min(all - d) / P
        };
        let (dx, dy) = (way(self.x, to.x, WIDE), way(self.y, to.y, HIGH));
        dx * dx + dy * dy < pixels * pixels
    }
}
/// So far in the direction `angle`: 0 is up, clockwise, 65536 for a turn.
fn along(angle: i32, far: i32) -> Place {
    Place {
        x: (sin(angle) * far) >> 14,
        y: -(cos(angle) * far) >> 14,
    }
}

#[derive(Clone, Copy)]
pub struct Shard {
    pub at: Place,
    pub speed: Place,
    /// In [`SIZES`]
    pub size: usize,
    kind: u8,
    angle: i32,
    spin: i32,
    /// Where its seven corners are, out of step with a regular shape
    corners: [i16; 7],
}
struct Shot {
    at: Place,
    speed: Place,
    left: u32,
}
struct Spark {
    at: Place,
    speed: Place,
    left: u32,
    colour: u8,
}

pub struct Game {
    pub screen: Screen,
    /// The player wants to leave the game.
    pub quit: bool,
    pub at: Place,
    pub speed: Place,
    pub angle: i32,
    turn: i32,
    pub lives: u32,
    pub score: u32,
    pub best: u32,
    pub wave: u32,
    pub shield: u32,
    shielded: bool,
    thrust: bool,
    /// Steps during which nothing hits the ship
    safe: u32,
    reload: u32,
    jump: u32,
    /// Steps until the next wave
    rest: u32,
    time: u32,
    /// Steps on this screen
    since: u32,
    pub shards: Vec<Shard>,
    shots: Vec<Shot>,
    sparks: Vec<Spark>,
    stars: [(i32, i32); 50],
    before: u8,
    input: Input,
    /// The last button was one of the remote's
    by_remote: bool,
    rng: Rng,
    fonts: Fonts,
}

impl Game {
    pub fn new(seed: u32) -> Game {
        let mut rng = Rng(seed | 1);
        let high = (HIGH / P) as u32;
        let stars = core::array::from_fn(|_| (rng.below(320) as i32, BAR + rng.below(high) as i32));
        let mut game = Game {
            screen: Screen::Title,
            quit: false,
            at: Place::default(),
            speed: Place::default(),
            angle: 0,
            turn: 0,
            lives: 3,
            score: 0,
            best: 0,
            wave: 0,
            shield: SHIELD,
            shielded: false,
            thrust: false,
            safe: 0,
            reload: 0,
            jump: 0,
            rest: 0,
            time: 0,
            since: 0,
            shards: Vec::new(),
            shots: Vec::new(),
            sparks: Vec::new(),
            stars,
            // What is held when the game starts is not a press
            before: 0xff,
            input: Input::default(),
            by_remote: false,
            rng,
            fonts: Fonts::load(BLACK, WHITE),
        };
        game.next_wave();
        game
    }

    fn range(&mut self, from: i32, to: i32) -> i32 {
        from + self.rng.below((to - from + 1) as u32) as i32
    }
    fn anywhere(&mut self) -> Place {
        Place {
            x: self.range(0, WIDE / P - 1) * P,
            y: self.range(0, HIGH / P - 1) * P,
        }
    }
    fn go(&mut self, screen: Screen) {
        (self.screen, self.since) = (screen, 0);
    }
    fn start(&mut self) {
        (self.lives, self.score, self.wave) = (3, 0, 0);
        self.shards.clear();
        self.sparks.clear();
        self.new_ship();
        self.next_wave();
        self.go(Screen::Play);
    }
    fn new_ship(&mut self) {
        self.at = Place {
            x: WIDE / 2,
            y: HIGH / 2,
        };
        (self.speed, self.angle, self.turn) = (Place::default(), 0, 0);
        (self.safe, self.reload, self.jump, self.shield) = (160, 0, 0, SHIELD);
        self.shots.clear();
    }
    fn next_wave(&mut self) {
        self.wave += 1;
        for _ in 0..(self.wave + 2).min(8) {
            let mut at = self.anywhere();
            while at.near(self.at, 90) {
                at = self.anywhere();
            }
            self.shard(at, 0);
        }
    }
    fn shard(&mut self, at: Place, size: usize) {
        let angle = self.range(0, 0xffff);
        let far = self.range(60, 110) + 30 * size as i32 + 8 * self.wave.min(10) as i32;
        let spin = self.range(-260, 260);
        let kind = self.rng.below(4) as u8;
        let corners = core::array::from_fn(|i| (i as i32 * 0x1_0000 / 7 + self.range(-3300, 3300)) as i16);
        self.shards.push(Shard {
            at,
            speed: along(angle, far),
            size,
            kind,
            angle,
            spin,
            corners,
        });
    }

    /// Whether the remote control was in use, and is gone.
    pub fn waits(&self) -> bool {
        self.by_remote && self.input.pilot.is_none()
    }

    /// 1/64 s with this.
    pub fn step(&mut self, input: Input) {
        self.input = input;
        let held = input.remote | input.camera;
        let new = held & !self.before;
        self.before = held;
        if new & input.camera != 0 {
            self.by_remote = false;
        } else if new != 0 {
            self.by_remote = true;
        }
        self.since += 1;
        let leaves = new & input.camera & START != 0;
        let go = new & (START | A) != 0;
        match self.screen {
            Screen::Play => {
                if new & START != 0 {
                    return self.go(Screen::Pause);
                }
                if self.waits() {
                    return;
                }
                self.time += 1;
                self.ship(held, new);
                self.fly();
                self.collide();
            }
            _ if leaves => self.quit = true,
            Screen::Pause => {
                if go {
                    self.go(Screen::Play);
                }
            }
            Screen::Title | Screen::Over => {
                self.time += 1;
                self.fly();
                // Not by a shot that was meant for the game before
                if go && (self.screen == Screen::Title || self.since > 64) {
                    self.start();
                }
            }
        }
    }

    fn ship(&mut self, held: u8, new: u8) {
        let on = |b: u8| held & b != 0;
        let way = on(RIGHT) as i32 - on(LEFT) as i32;
        self.turn = match way {
            0 => 0,
            _ if self.turn * way <= 0 => way * TURN.0,
            _ => (self.turn + way * TURN.1).clamp(-TURN.2, TURN.2),
        };
        self.angle = (self.angle + self.turn) & 0xffff;
        self.thrust = on(UP);
        if self.thrust {
            let push = along(self.angle, THRUST);
            self.speed.x = (self.speed.x + push.x).clamp(-FASTEST, FASTEST);
            self.speed.y = (self.speed.y + push.y).clamp(-FASTEST, FASTEST);
        }
        // It slows down a little by itself, and soon with the brake
        let part = if on(DOWN) { 20 } else { 160 };
        for v in [&mut self.speed.x, &mut self.speed.y] {
            *v -= (*v + v.signum() * (part - 1)) / part;
        }
        self.at.go(self.speed);

        self.safe = self.safe.saturating_sub(1);
        self.reload = self.reload.saturating_sub(1);
        self.jump = self.jump.saturating_sub(1);
        self.shielded = on(B) && self.shield > 0;
        if self.shielded {
            self.shield -= 1;
        } else if !on(B) && self.time.is_multiple_of(6) {
            self.shield = (self.shield + 1).min(SHIELD);
        }
        if on(A) && self.reload == 0 && self.shots.len() < SHOTS {
            self.reload = FIRE;
            let (mut at, mut speed) = (self.at, along(self.angle, 4 * P));
            at.go(along(self.angle, 9 * P));
            speed.x += self.speed.x;
            speed.y += self.speed.y;
            self.shots.push(Shot { at, speed, left: RANGE });
        }
        if new & C != 0 && self.jump == 0 {
            self.jump = JUMP;
            self.burst(self.at, 12, &[BLUE, WHITE]);
            // A random place, but not on a splinter
            for _ in 0..20 {
                self.at = self.anywhere();
                if self.shards.iter().all(|s| !s.at.near(self.at, 45)) {
                    break;
                }
            }
            self.speed = Place::default();
            self.safe = self.safe.max(40);
            self.burst(self.at, 12, &[BLUE, WHITE]);
        }
    }

    /// All that moves by itself.
    fn fly(&mut self) {
        for s in &mut self.shards {
            s.at.go(s.speed);
            s.angle = (s.angle + s.spin) & 0xffff;
        }
        for s in &mut self.shots {
            s.at.go(s.speed);
            s.left -= 1;
        }
        self.shots.retain(|s| s.left > 0);
        for s in &mut self.sparks {
            s.at.go(s.speed);
            s.left -= 1;
        }
        self.sparks.retain(|s| s.left > 0);
    }

    fn collide(&mut self) {
        let mut shot = 0;
        while let Some(s) = self.shots.get(shot) {
            let at = s.at;
            // A little larger than it looks
            match self.shards.iter().position(|s| at.near(s.at, SIZES[s.size].0 + 3)) {
                Some(i) => {
                    self.shots.swap_remove(shot);
                    self.split(i);
                }
                None => shot += 1,
            }
        }
        if self.shards.is_empty() {
            self.rest += 1;
            if self.rest > 90 {
                self.rest = 0;
                self.next_wave();
            }
        }
        let at = self.at;
        if self.shielded {
            for s in &mut self.shards {
                if at.near(s.at, SIZES[s.size].0 + 14) {
                    // Away from the ship, by the shorter way round
                    let away = |a: i32, b: i32, all: i32| (a - b + all * 3 / 2).rem_euclid(all) - all / 2;
                    let (dx, dy) = (away(s.at.x, at.x, WIDE), away(s.at.y, at.y, HIGH));
                    s.speed.x = if dx < 0 { -s.speed.x.abs() } else { s.speed.x.abs() };
                    s.speed.y = if dy < 0 { -s.speed.y.abs() } else { s.speed.y.abs() };
                }
            }
        } else if self.safe == 0
            && let Some(i) = self.shards.iter().position(|s| at.near(s.at, SIZES[s.size].0 + 2))
        {
            self.split(i);
            self.burst(at, 28, &[RED, ORANGE, YELLOW, WHITE]);
            self.lives -= 1;
            if self.lives == 0 {
                self.best = self.best.max(self.score);
                self.shots.clear();
                self.go(Screen::Over);
            } else {
                self.new_ship();
            }
        }
    }
    fn split(&mut self, i: usize) {
        let s = self.shards.swap_remove(i);
        self.score += SIZES[s.size].1;
        self.burst(s.at, 10, &[SHARDS + 3 * s.kind, YELLOW]);
        if s.size + 1 < SIZES.len() {
            for _ in 0..2 {
                self.shard(s.at, s.size + 1);
                if let Some(new) = self.shards.last_mut() {
                    new.kind = s.kind;
                }
            }
        }
    }
    fn burst(&mut self, at: Place, n: usize, colours: &[u8]) {
        for &colour in colours.iter().cycle().take(n) {
            let speed = along(self.range(0, 0xffff), self.range(60, 380));
            let left = self.range(16, 44) as u32;
            self.sparks.push(Spark {
                at,
                speed,
                left,
                colour,
            });
        }
    }

    pub fn draw(&self, b: &mut Pixels) {
        b.fill(BLACK);
        for &(x, y) in &self.stars {
            rect(b, x, y, 1, 1, DIM);
        }
        let mut raster = Raster::new();
        for s in &self.shards {
            let r = SIZES[s.size].0;
            twice(s.at, r, |x, y| draw_shard(b, &mut raster, s, x, y, r));
        }
        for s in &self.shots {
            disc(b, s.at.x / P, BAR + s.at.y / P, 1, YELLOW);
        }
        if matches!(self.screen, Screen::Play | Screen::Pause) && self.safe / 8 % 2 == 0 {
            twice(self.at, 14, |x, y| self.ship_at(b, &mut raster, x, y));
        }
        for s in &self.sparks {
            rect(b, s.at.x / P, BAR + s.at.y / P, 2, 2, s.colour);
        }
        self.bar(b);
        self.strip(b, &mut raster);
        let middle = |b: &mut Pixels, s, y, size, colour| self.fonts.centred(b, s, 160, y, size, colour);
        match self.screen {
            Screen::Play if self.waits() => {
                rect(b, 40, 92, 240, 56, PANEL);
                middle(b, "WAITS FOR THE REMOTE", 98, Big, YELLOW);
                middle(b, "or press a button here", 124, Bold, TEXT);
            }
            Screen::Play => {}
            Screen::Title => {
                rect(b, 34, 40, 252, 160, PANEL);
                middle(b, "S H A R D S", 46, Big, ORANGE);
                let there = self.input.pilot.is_some();
                let (text, colour) = if there {
                    ("the remote is there", GREEN)
                } else {
                    ("waits for the remote", YELLOW)
                };
                middle(b, text, 68, Bold, colour);
                middle(b, "arrows: turn, thrust, brake", 90, Bold, TEXT);
                middle(b, "A fire   B shield   C jump", 106, Bold, TEXT);
                middle(b, "here: ▣ ▷ turn   ⏏ thrust", 128, Bold, TEXT);
                middle(b, "◁ brake   ✓ fire   ⏻ pause", 146, Bold, TEXT);
                middle(b, "START or ✓ play    ⏻ leave", 174, Bold, YELLOW);
            }
            Screen::Pause => {
                rect(b, 60, 84, 200, 72, PANEL);
                middle(b, "PAUSE", 90, Big, YELLOW);
                middle(b, "START or ✓ go on", 114, Bold, TEXT);
                middle(b, "⏻ leave", 134, Bold, TEXT);
            }
            Screen::Over => {
                rect(b, 60, 70, 200, 100, PANEL);
                middle(b, "GAME OVER", 76, Big, RED);
                let mut l = Line::new();
                let _ = write!(l, "score {}   best {}", self.score, self.best);
                middle(b, l.str(), 102, Bold, TEXT);
                middle(b, "START or ✓ again", 126, Bold, TEXT);
                middle(b, "⏻ leave", 146, Bold, TEXT);
            }
        }
    }

    fn ship_at(&self, b: &mut Pixels, raster: &mut Raster, x: i32, y: i32) {
        // In 1/16 pixel: so far ahead and to the right
        let corner = |ahead: i32, right: i32| {
            let (a, r) = (along(self.angle, ahead), along(self.angle + 0x4000, right));
            (x * 16 + 8 + a.x + r.x, y * 16 + 8 + a.y + r.y)
        };
        if self.thrust && self.time & 4 != 0 {
            raster.fill(b, &[corner(-90, 60), corner(-210, 0), corner(-90, -60)], ORANGE, false);
        }
        raster.fill(b, &[corner(180, 0), corner(-130, 120), corner(-80, 0)], TEXT, false);
        raster.fill(b, &[corner(180, 0), corner(-80, 0), corner(-130, -120)], BLUE, false);
        if self.shielded {
            // It flickers before it ends
            let colour = if self.shield < 48 && self.time & 4 != 0 {
                DIM
            } else {
                GREEN
            };
            let mut from = along(0, 15);
            for i in 1..=16 {
                let to = along(i * 0x1000, 15);
                line(b, x + from.x, y + from.y, x + to.x, y + to.y, colour);
                from = to;
            }
        }
    }

    fn bar(&self, b: &mut Pixels) {
        rect(b, 0, 0, 320, BAR, PANEL);
        let mut l = Line::new();
        let _ = write!(l, "SCORE {}   WAVE {}", self.score, self.wave);
        self.fonts.put(b, l.str(), 8, 2, Bold, TEXT);
        self.fonts.put(b, "B", 180, 2, Bold, GREEN);
        rect(b, 190, 6, 50, 6, BLACK);
        rect(b, 190, 6, (self.shield * 50 / SHIELD) as i32, 6, GREEN);
        for i in 0..self.lives as i32 {
            let x = 306 - i * 16;
            let points = [(x, 3), (x + 5, 14), (x - 5, 14)];
            Raster::new().fill(b, &points.map(|p| (p.0 * 16, p.1 * 16)), BLUE, false);
        }
    }

    /// The buttons as they are heard, and the pilot.
    fn strip(&self, b: &mut Pixels, raster: &mut Raster) {
        let top = HEIGHT as i32 - STRIP;
        rect(b, 0, top, 320, STRIP, PANEL);
        for i in 0..8 {
            let (x, held) = (4 + 25 * i, self.input.remote >> i & 1 != 0);
            let (back, front) = if held { (YELLOW, BLACK) } else { (BLACK, DIM) };
            rect(b, x, top + 2, 23, 16, back);
            let (x, y) = (x + 11, top + 10);
            let arrow = match i {
                0 => [(-5, 0), (4, -5), (4, 5)],
                1 => [(5, 0), (-4, 5), (-4, -5)],
                2 => [(0, -5), (5, 4), (-5, 4)],
                3 => [(0, 5), (-5, -4), (5, -4)],
                _ => {
                    let name = ["A", "B", "C", "ST"][i as usize - 4];
                    self.fonts.centred(b, name, x, top + 3, Bold, front);
                    continue;
                }
            };
            raster.fill(
                b,
                &arrow.map(|p| ((x + p.0) * 16 + 8, (y + p.1) * 16 + 8)),
                front,
                false,
            );
        }
        let Some(db) = self.input.pilot else {
            return self.fonts.put(b, "no remote", 212, top + 3, Bold, RED);
        };
        let colour = if db < 18 { ORANGE } else { GREEN };
        rect(b, 212, top + 5, 50, 10, BLACK);
        rect(b, 212, top + 5, db.min(50) as i32, 10, colour);
        let mut l = Line::new();
        let _ = write!(l, "{db} dB");
        self.fonts.put(b, l.str(), 270, top + 3, Bold, TEXT);
    }
}

/// Draws a thing of `r` pixels, on the other side too when it goes over an edge of the field.
fn twice(at: Place, r: i32, mut draw: impl FnMut(i32, i32)) {
    let copy = |v: i32, all: i32| match v {
        _ if v < r => Some(v + all),
        _ if v >= all - r => Some(v - all),
        _ => None,
    };
    let (x, y) = (at.x / P, at.y / P);
    let (ox, oy) = (copy(x, WIDE / P), copy(y, HIGH / P));
    for x in [Some(x), ox].into_iter().flatten() {
        for y in [Some(y), oy].into_iter().flatten() {
            draw(x, BAR + y);
        }
    }
}

fn draw_shard(b: &mut Pixels, raster: &mut Raster, s: &Shard, x: i32, y: i32, r: i32) {
    let corners = s.corners.map(|c| {
        let p = along(s.angle + c as u16 as i32, r * 16);
        (x * 16 + 8 + p.x, y * 16 + 8 + p.y)
    });
    let base = SHARDS + 3 * s.kind;
    raster.fill(b, &corners, base + 1, false);
    // The half beyond the line from the first corner to the fourth is in the shade
    raster.fill(b, &corners[..4], base + 2, false);
    let mut from = corners[6];
    for to in corners {
        line(b, from.0 >> 4, from.1 >> 4, to.0 >> 4, to.1 >> 4, base);
        from = to;
    }
    line(
        b,
        corners[0].0 >> 4,
        corners[0].1 >> 4,
        corners[3].0 >> 4,
        corners[3].1 >> 4,
        base,
    );
}
