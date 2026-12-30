//! Sunday Drive on the camera: keys, screen and sound around the game in `core/`.
#![no_std]
#![no_main]

use drive_core::{Cue, Game, SoundState};
use games_shell::sound::{Change, Note, Silent, Sound, Tone, Wave, note};
use games_shell::{Palette, Shell};
use h92::chip::display::random;
use h92::prelude::*;

h92::entry!(main);

const ENGINE: usize = 0;
const ROAD: usize = 1;
const HORN: usize = 2;
const EFFECT: usize = 3;

static PARCEL: [Note; 2] = [note(660, 90), note(880, 160)];
static DELIVERED: [Note; 5] = [
    note(523, 100),
    note(659, 100),
    note(784, 100),
    note(0, 50),
    note(1047, 260),
];
static BELL: [Note; 2] = [note(784, 260), note(622, 260)];

fn cue(sound: &mut impl Sound, c: Cue) {
    let tone = |wave, hz, to_hz, ms, volume| {
        Change::Play(Tone {
            wave,
            hz,
            to_hz,
            ms,
            volume,
        })
    };
    let change = match c {
        Cue::Click => tone(Wave::Square, 1200, 1200, 18, 70),
        Cue::Deny => tone(Wave::Square, 180, 180, 120, 90),
        Cue::Tick(true) => tone(Wave::Square, 1500, 1500, 7, 60),
        Cue::Tick(false) => tone(Wave::Square, 1100, 1100, 7, 60),
        Cue::Bump(n) => {
            let hard = n.min(3);
            tone(
                Wave::Noise,
                700 + hard as u16 * 500,
                150,
                60 + hard as u16 * 60,
                90 + hard * 40,
            )
        }
        Cue::Parcel => Change::Melody(&PARCEL, Wave::Triangle, 170),
        Cue::Delivered => Change::Melody(&DELIVERED, Wave::Triangle, 180),
        Cue::Bell => Change::Melody(&BELL, Wave::Triangle, 90),
    };
    sound.change(EFFECT, change);
}

/// The sounds that last. `was` is what was asked for last: small changes are not worth a new one.
fn follow(sound: &mut impl Sound, now: SoundState, was: &mut SoundState) {
    if now.engine == 0 {
        if was.engine != 0 {
            sound.change(ENGINE, Change::Release(80));
        }
        (was.engine, was.engine_hz) = (0, 0);
    } else {
        if was.engine == 0 || now.engine.abs_diff(was.engine) > 3 {
            let hz = if was.engine == 0 { now.engine_hz } else { was.engine_hz };
            sound.change(ENGINE, Change::Hold(Wave::Saw, hz.max(40), now.engine));
            was.engine = now.engine;
        }
        // Less than a sixth of a semitone is not heard
        if now.engine_hz.abs_diff(was.engine_hz) > was.engine_hz / 100 {
            sound.change(ENGINE, Change::Glide(now.engine_hz, 60));
            was.engine_hz = now.engine_hz;
        }
    }
    // The tyres: noise that gets sharp when they slide
    let noise = |s: &SoundState| match s.skid {
        ..=8 => (900 + s.road as u16 * 12, s.road / 2),
        skid => (5200, skid),
    };
    let ((hz, volume), (old_hz, old)) = (noise(&now), noise(was));
    if volume <= 2 && old > 2 {
        sound.change(ROAD, Change::Release(100));
        (was.road, was.skid) = (now.road, now.skid);
    } else if volume > 2 && (old <= 2 || volume.abs_diff(old) > 3 || hz.abs_diff(old_hz) > 100) {
        sound.change(ROAD, Change::Hold(Wave::Noise, hz, volume));
        (was.road, was.skid) = (now.road, now.skid);
    }
    if now.horn != was.horn {
        let change = match now.horn {
            true => Change::Hold(Wave::Pulse, 415, 150),
            false => Change::Release(40),
        };
        sound.change(HORN, change);
        was.horn = now.horn;
    }
}

fn main(h: H92) {
    let mut shell = Shell::new(h);
    let mut sound = Silent;
    let mut game = Box::new(Game::new(random() << 15 | random()));
    let mut sounding = SoundState::default();
    let mut minute = game.minutes();
    let mut colours = Palette::new(game.palette());
    while !game.quit {
        let held = shell.keys();
        for _ in 0..shell.steps() {
            game.step(held);
            game.cues.into_iter().flatten().for_each(|c| cue(&mut sound, c));
        }
        follow(&mut sound, game.sound(), &mut sounding);
        // The light changes with the time of the day
        if minute != game.minutes() {
            minute = game.minutes();
            colours = Palette::new(game.palette());
        }
        game.draw(&mut shell.picture.0);
        shell.show(&colours);
    }
}
