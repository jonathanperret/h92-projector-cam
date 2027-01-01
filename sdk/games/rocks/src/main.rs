//! Rocks on the camera: buttons, screen and sound around the game in `core/`.
#![no_std]
#![no_main]

use games_kit::synth::{Change, Note, Tone, Wave, note};
use games_shell::{Palette, Shell};
use h92::chip::display::random;
use h92::prelude::*;
use rocks_core::{Cue, Game, colour};

h92::entry!(main);

static LEVEL: [Note; 4] = [note(784, 70), note(988, 70), note(1175, 70), note(1568, 160)];
static OVER: [Note; 6] = [
    note(523, 160),
    note(494, 160),
    note(466, 160),
    note(440, 320),
    note(0, 80),
    note(220, 400),
];

/// Each on a voice of its own: they often come together.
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
    let (voice, change) = match c {
        Cue::Level => (0, Change::Melody(&LEVEL, Wave::Square, 110)),
        Cue::Over => (0, Change::Melody(&OVER, Wave::Triangle, 170)),
        Cue::Shot => (1, tone(Wave::Pulse, 1400, 500, 70, 50)),
        Cue::Break => (2, tone(Wave::Noise, 2400, 150, 220, 150)),
        Cue::Crash => (3, tone(Wave::Noise, 700, 40, 500, 220)),
    };
    shell.sound(voice, change);
}

fn main(h: H92) {
    let mut shell = Shell::new(h);
    let colours = Palette::new(colour);
    let mut game = Box::new(Game::new(random() << 15 | random()));
    while !game.quit {
        let held = shell.buttons();
        for _ in 0..shell.steps() {
            game.step(held);
            game.cues.into_iter().flatten().for_each(|c| cue(&mut shell, c));
        }
        game.draw(&mut shell.picture.0);
        shell.show(&colours);
    }
}
