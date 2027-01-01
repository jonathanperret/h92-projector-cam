//! Windup Post on the camera: buttons, screen and sound around the game in `core/`.
#![no_std]
#![no_main]

use games_kit::synth::{Change, Note, Tone, Wave, note};
use games_shell::{Palette, Shell};
use h92::chip::display::random;
use h92::prelude::*;
use windup_core::{Album, Cue, Game, SoundState, palette};

h92::entry!(main);

const MOTOR: usize = 0;
const VACUUM: usize = 1;
const HORN: usize = 2;
const EFFECT: usize = 3;

static PARCEL: [Note; 3] = [note(587, 70), note(740, 70), note(988, 140)];
static DELIVERED: [Note; 6] = [
    note(494, 80),
    note(740, 80),
    note(622, 80),
    note(988, 120),
    note(0, 40),
    note(1245, 220),
];
static ALARM: [Note; 4] = [note(880, 90), note(622, 90), note(880, 90), note(622, 160)];
static CAUGHT: [Note; 4] = [note(440, 120), note(370, 120), note(311, 120), note(220, 320)];
static OVER: [Note; 5] = [
    note(659, 160),
    note(554, 200),
    note(466, 240),
    note(392, 300),
    note(196, 500),
];

fn cue(shell: &mut Shell, c: Cue) {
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
        Cue::Bump => tone(Wave::Noise, 1500, 200, 110, 170),
        Cue::Topple => tone(Wave::Triangle, 1300, 300, 220, 170),
        Cue::Door => tone(Wave::Square, 300, 620, 60, 110),
        Cue::Marble => tone(Wave::Triangle, 700, 1700, 80, 150),
        Cue::Shutter => tone(Wave::Noise, 5200, 1800, 60, 170),
        Cue::Low => tone(Wave::Square, 1500, 1500, 30, 90),
        Cue::Parcel => Change::Melody(&PARCEL, Wave::Triangle, 170),
        Cue::Delivered => Change::Melody(&DELIVERED, Wave::Triangle, 180),
        Cue::Alarm => Change::Melody(&ALARM, Wave::Square, 100),
        Cue::Caught => Change::Melody(&CAUGHT, Wave::Triangle, 180),
        Cue::Over => Change::Melody(&OVER, Wave::Triangle, 180),
    };
    shell.sound(EFFECT, change);
}

/// The sounds that last.
fn follow(shell: &mut Shell, now: SoundState, was: &mut SoundState) {
    let hz = now.motor_hz as u16;
    if hz > 0 {
        if was.motor_hz == 0 {
            shell.sound(MOTOR, Change::Hold(Wave::Saw, hz, 60));
        }
        shell.sound(MOTOR, Change::Glide(hz, 60));
    } else if was.motor_hz > 0 {
        shell.sound(MOTOR, Change::Release(80));
    }
    // The vacuums: louder as they come, in steps, so that the voice is not started again at every picture
    let vacuum = now.vacuum / 8 * 8;
    if vacuum != was.vacuum {
        let change = match vacuum {
            0 => Change::Release(100),
            v => Change::Hold(Wave::Noise, 2600, v),
        };
        shell.sound(VACUUM, change);
    }
    if now.horn != was.horn {
        let change = match now.horn {
            true => Change::Hold(Wave::Pulse, 523, 140),
            false => Change::Release(40),
        };
        shell.sound(HORN, change);
    }
    *was = SoundState { vacuum, ..now };
}

fn main(h: H92) {
    let mut shell = Shell::new(h);
    let colours = Palette::new(palette::colour);
    let album = Box::leak(Box::new(Album::new()));
    let mut game = Box::new(Game::new(random() << 15 | random(), album, false));
    let mut sounding = SoundState::default();
    let mut riding = None;
    while !game.quit {
        let held = shell.buttons();
        for _ in 0..shell.steps() {
            game.step(held);
            game.cues.into_iter().flatten().for_each(|c| cue(&mut shell, c));
        }
        follow(&mut shell, game.sound(), &mut sounding);
        if riding != game.riding {
            riding = game.riding;
            let (x, y) = (game.x >> 16, game.y >> 16);
            match riding {
                Some(car) => println!("in car {car} at {x} {y} heading {}", game.heading),
                None => println!("on foot at {x} {y} heading {}", game.heading),
            }
        }
        game.draw(&mut shell.picture.0);
        shell.show(&colours);
    }
}
