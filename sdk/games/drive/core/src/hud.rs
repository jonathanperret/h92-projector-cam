//! Instruments, little map, signs, title and menu, drawn over the town.
use crate::city::{GROUND, MASK, NAMES};
use crate::game::{Game, ITEMS, Item, Screen};
use crate::map::{self, TILE};
use crate::palette::hud::*;
use core::fmt::Write;
use games_kit::fixed::{cos, heading, hypot, sin};
use games_kit::letters::{Line, Size::*};
use games_kit::raster::{Raster, disc, line, rect};
use games_kit::{HEIGHT, Pixels};

macro_rules! line_of {
    ($($a:tt)*) => {{ let mut l = Line::new(); let _ = write!(l, $($a)*); l }};
}

pub fn draw(g: &Game, buf: &mut Pixels) {
    match g.screen {
        Screen::Title => {
            g.fonts.shadowed_centred(buf, "BALADE DU DIMANCHE", 160, 34, Big, WHITE);
            g.fonts.shadowed_centred(
                buf,
                "petite ville, petite voiture, rien ne presse",
                160,
                56,
                Small,
                LIGHT,
            );
            rect(buf, 0, 184, 320, 56, PANEL);
            help(g, buf, 188, "▣ ▷ tourner   ✓ klaxon   ⏻ menu");
            if g.time / 40 % 3 != 0 {
                g.fonts.centred(buf, "✓ JOUER     ⏻ QUITTER", 160, 222, Bold, YELLOW);
            }
        }
        Screen::Menu => {
            instruments(g, buf);
            menu(g, buf);
        }
        Screen::Drive => {
            if g.view == 1 {
                cockpit(g, buf);
            }
            instruments(g, buf);
            notes(g, buf);
        }
    }
}

fn notes(g: &Game, buf: &mut Pixels) {
    // a street sign when the street changes
    if g.sign.1 > g.time {
        let s = NAMES[g.sign.0 as usize];
        let w = g.fonts.width(s, Bold) + 14;
        // French names are long: beside the errand's panel, the sign sits between it and the clock
        let x = if g.errand.is_some() && g.settings.errands {
            195
        } else {
            160
        };
        rect(buf, x - w / 2 - 1, 5, w + 2, 19, WHITE);
        rect(buf, x - w / 2, 6, w, 17, BLUE);
        g.fonts.centred(buf, s, x, 8, Bold, WHITE);
    }
    if let Some((s, _)) = g.message.filter(|m| m.1 > g.time) {
        g.fonts.shadowed_centred(buf, s, 160, 46, Bold, YELLOW);
    }
    // where the lane goes at the junction
    if let (Some((d, turn)), true) = (g.junction, g.settings.help > 0)
        && d < 60
    {
        let on = g.turn == 0 || g.time / 16 % 2 == 0;
        arrow(
            buf,
            160,
            34,
            [0, 0x4000, 0x8000, 0xC000][turn as usize & 3],
            9,
            if on { WHITE } else { GREEN },
        );
    }
    if let Some(e) = g.errand.filter(|_| g.settings.errands) {
        let (x, z) = (g.car.x >> 8, g.car.z >> 8);
        let d = hypot(e.x - x, e.z - z) >> 8;
        rect(buf, 4, 4, 104, 27, PANEL);
        g.fonts.put(
            buf,
            if e.loaded { "À LIVRER" } else { "À PRENDRE" },
            8,
            7,
            Small,
            YELLOW,
        );
        g.fonts.put(buf, NAMES[e.name as usize], 8, 18, Small, WHITE);
        let l = if d < 14 {
            line_of!("STOP")
        } else {
            line_of!("{}m", d / 10 * 10)
        };
        g.fonts
            .put(buf, l.str(), 104 - g.fonts.width(l.str(), Small), 7, Small, GREEN);
        arrow(buf, 18, 46, heading(e.x - x, e.z - z) - g.car.angle(), 12, YELLOW);
        let l = line_of!("{}", g.delivered);
        g.fonts.put(buf, l.str(), 34, 41, Small, WHITE);
    }
}

/// An arrow pointing to `a` (0 up, clockwise), `r` pixels from the middle.
fn arrow(buf: &mut Pixels, x: i32, y: i32, a: i32, r: i32, colour: u8) {
    let (s, c) = (sin(a), cos(a));
    let p = |f: i32, w: i32| (x * 16 + (s * f + c * w) / 1024, y * 16 + (s * w - c * f) / 1024);
    let mut ras = Raster::new();
    for (grow, colour) in [(2, BLACK), (0, colour)] {
        let r = r + grow;
        ras.fill(
            buf,
            &[p(r, 0), p(-grow / 2, r * 3 / 4), p(-grow / 2, -r * 3 / 4)],
            colour,
            false,
        );
        ras.fill(
            buf,
            &[
                p(0, -r / 4 - grow / 2),
                p(0, r / 4 + grow / 2),
                p(-r, r / 4 + grow / 2),
                p(-r, -r / 4 - grow / 2),
            ],
            colour,
            false,
        );
    }
}

fn instruments(g: &Game, buf: &mut Pixels) {
    // the clock
    let m = g.minutes();
    let l = line_of!("{:02}:{:02}", m / 60, m % 60);
    rect(buf, 282, 4, 34, 13, PANEL);
    g.fonts.put(buf, l.str(), 284, 6, Small, WHITE);
    minimap(g, buf);
    // the dial: 0 at half past seven, 120 at half past four
    let (x, y, r) = (288, 206, 29);
    disc(buf, x, y, r + 1, LIGHT);
    disc(buf, x, y, r, PANEL);
    let place = |kmh: i32, r: i32| {
        let a = -0x6000 + kmh * 0xC000 / 120;
        (x + ((sin(a) * r) >> 14), y - ((cos(a) * r) >> 14))
    };
    for k in 0..=6 {
        let (a, b) = (place(k * 20, r - 1), place(k * 20, r - 6));
        line(buf, a.0, a.1, b.0, b.1, WHITE);
    }
    if !g.settings.pedals && g.settings.help < 2 {
        let c = place(g.cruise, r - 4);
        disc(buf, c.0, c.1, 2, GREEN);
    }
    let v = g.car.kmh().abs();
    let (a, b) = (place(v.min(125), r - 5), place(v.min(125), 9));
    line(buf, b.0, b.1, a.0, a.1, RED);
    line(buf, b.0 + 1, b.1, a.0, a.1, ORANGE);
    let l = line_of!("{v}");
    g.fonts.centred(buf, l.str(), x, y - 7, Bold, WHITE);
    let gear = if g.car.gear == 0 {
        line_of!("R")
    } else if g.cruise == 0 && g.car.stopped() {
        line_of!("P")
    } else {
        line_of!("{}", g.car.gear)
    };
    g.fonts.centred(buf, gear.str(), x, y + 14, Small, YELLOW);
    // indicators
    let (l, r) = g.blinking();
    if g.time / 22 % 2 == 0 {
        if l {
            arrow(buf, 252, 186, 0xC000, 6, GREEN);
        }
        if r {
            arrow(buf, 268, 176, 0x4000, 6, GREEN);
        }
    }
}

/// The streets around, north up.
fn minimap(g: &Game, buf: &mut Pixels) {
    const S: i32 = 58;
    let (x0, y0) = (6, HEIGHT as i32 - S - 6);
    let (cx, cz) = (g.car.x >> 8, g.car.z >> 8);
    rect(buf, x0 - 1, y0 - 1, S + 2, S + 2, LIGHT);
    rect(buf, x0, y0, S, S, DARK);
    // 6 pixels to the tile
    let (px, pz) = (cx * 6 / TILE, cz * 6 / TILE);
    let clip = |buf: &mut Pixels, x: i32, y: i32, w: i32, h: i32, c: u8| {
        let (a, b) = (x.max(x0), y.max(y0));
        rect(buf, a, b, (x + w).min(x0 + S) - a, (y + h).min(y0 + S) - b, c);
    };
    for tz in pz / 6 - 6..=pz / 6 + 6 {
        for tx in px / 6 - 6..=px / 6 + 6 {
            let Some(t) = map::tile(tx, tz) else { continue };
            let (x, y) = (x0 + S / 2 + tx * 6 - px, y0 + S / 2 - 6 - tz * 6 + pz);
            if GROUND[t] == 3 {
                clip(buf, x, y, 6, 6, BLUE);
            }
            let m = MASK[t];
            if m & 15 != 0 {
                for (bit, a, b, w, h) in [(1, 2, 0, 2, 4), (2, 2, 2, 4, 2), (4, 2, 2, 2, 4), (8, 0, 2, 4, 2)] {
                    if m & bit != 0 {
                        clip(buf, x + a, y + b, w, h, GREY);
                    }
                }
            }
        }
    }
    let at = |x: i32, z: i32| (x0 + S / 2 + (x - cx) * 6 / TILE, y0 + S / 2 - (z - cz) * 6 / TILE);
    for c in &g.traffic.cars {
        let p = at(c.x, c.z);
        clip(buf, p.0, p.1, 1, 1, WHITE);
    }
    if let Some(e) = g.errand.filter(|_| g.settings.errands) {
        let p = at(e.x, e.z);
        let p = (p.0.clamp(x0 + 2, x0 + S - 3), p.1.clamp(y0 + 2, y0 + S - 3));
        clip(buf, p.0 - 2, p.1 - 2, 5, 5, BLACK);
        clip(buf, p.0 - 1, p.1 - 1, 3, 3, YELLOW);
    }
    let (s, c) = (sin(g.car.angle()), cos(g.car.angle()));
    let p = |f: i32, w: i32| {
        (
            (x0 + S / 2) * 16 + (s * f + c * w) / 1024,
            (y0 + S / 2) * 16 + (s * w - c * f) / 1024,
        )
    };
    Raster::new().fill(buf, &[p(6, 0), p(-4, 4), p(-4, -4)], RED, false);
}

fn cockpit(g: &Game, buf: &mut Pixels) {
    let mut r = Raster::new();
    let mut f = |b: &mut Pixels, p: &[(i32, i32)], c: u8| {
        let mut q = [(0, 0); 8];
        for (q, p) in q.iter_mut().zip(p) {
            *q = (p.0 * 16, p.1 * 16);
        }
        r.fill(b, &q[..p.len()], c, false);
    };
    // bonnet, window frame, dashboard, wheel
    f(
        buf,
        &[(30, 186), (90, 172), (300, 172), (320, 178), (320, 200), (0, 200)],
        crate::palette::CAR as u8 + 2,
    );
    f(buf, &[(0, 0), (22, 0), (0, 60)], DARK);
    f(buf, &[(298, 0), (320, 0), (320, 60)], DARK);
    f(
        buf,
        &[(0, 196), (40, 188), (290, 188), (320, 194), (320, 240), (0, 240)],
        PANEL,
    );
    f(
        buf,
        &[
            (0, 196),
            (40, 188),
            (290, 188),
            (320, 194),
            (320, 197),
            (290, 191),
            (40, 191),
            (0, 199),
        ],
        GREY,
    );
    let (x, y) = (124, 240);
    let a = g.car.steer / 2;
    for i in 0..24 {
        let (s, c) = (sin(i * 0x0AAA), cos(i * 0x0AAA));
        let (s2, c2) = (sin((i + 1) * 0x0AAA), cos((i + 1) * 0x0AAA));
        f(
            buf,
            &[
                (x + ((s * 46) >> 14), y - ((c * 46) >> 14)),
                (x + ((s2 * 46) >> 14), y - ((c2 * 46) >> 14)),
                (x + ((s2 * 39) >> 14), y - ((c2 * 39) >> 14)),
                (x + ((s * 39) >> 14), y - ((c * 39) >> 14)),
            ],
            BLACK,
        );
    }
    for spoke in [a - 0x3800, a + 0x3800] {
        let (s, c) = (sin(spoke), cos(spoke));
        f(
            buf,
            &[
                (x, y - 7),
                (x + ((s * 41) >> 14), y - ((c * 41) >> 14) - 4),
                (x + ((s * 41) >> 14), y - ((c * 41) >> 14) + 5),
                (x, y + 7),
            ],
            BLACK,
        );
    }
    disc(buf, x, y, 13, BLACK);
}

fn menu(g: &Game, buf: &mut Pixels) {
    let n = ITEMS.len() as i32;
    let (x, y, w) = (52, 24, 216);
    rect(buf, x - 1, y - 1, w + 2, n * 17 + 84, LIGHT);
    rect(buf, x, y, w, n * 17 + 82, PANEL);
    g.fonts.centred(buf, "BALADE DU DIMANCHE", 160, y + 5, Big, WHITE);
    let s = &g.settings;
    for (i, item) in ITEMS.iter().enumerate() {
        let yy = y + 30 + i as i32 * 17;
        let here = i == g.item;
        if here {
            rect(buf, x + 6, yy - 1, w - 12, 15, BLUE);
        }
        let (a, b) = match item {
            Item::Go => (if g.drove { "REPRENDRE" } else { "ROULER" }, ""),
            Item::Trip => ("TRAJET", if s.errands { "LIVRAISONS" } else { "BALADE" }),
            Item::Help => (
                "CONDUITE",
                ["SANS AIDE", "AIDE DE VOIE", "AUTOMATIQUE"][s.help as usize],
            ),
            Item::Light => (
                "LUMIÈRE",
                ["JOUR", "CRÉPUSCULE", "NUIT", "24 H EN 12 MIN"][s.light as usize],
            ),
            Item::Pedals => ("VITESSE", if s.pedals { "⏏ ENFONCÉ" } else { "RÉGULATEUR" }),
            Item::Tow => ("REMORQUAGE", "SUR LA ROUTE"),
            Item::View => ("VUE", ["DERRIÈRE", "DU VOLANT"][g.view as usize]),
        };
        g.fonts.put(buf, a, x + 12, yy, Bold, if here { WHITE } else { LIGHT });
        g.fonts.put(
            buf,
            b,
            x + w - 12 - g.fonts.width(b, Bold),
            yy,
            Bold,
            if here { YELLOW } else { WHITE },
        );
    }
    let end = help(g, buf, y + 34 + n * 17, "▣ ▷ tourner   ✓ klaxon");
    g.fonts.centred(buf, "⏻ quitter", 160, end, Small, LIGHT);
}

/// The buttons while driving, in two lines from `y` down. Returns where the next would be.
fn help(g: &Game, buf: &mut Pixels, y: i32, second: &str) -> i32 {
    g.fonts
        .centred(buf, "⏏ avancer   ◁ freiner, reculer", 160, y, Small, LIGHT);
    g.fonts.centred(buf, second, 160, y + 17, Small, LIGHT);
    y + 34
}
