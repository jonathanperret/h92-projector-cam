//! La Grande Pagaille on the camera: keys, screen and sound around the game in `core/`.
#![no_std]
#![no_main]

use games_shell::sound::{Change, Note, Silent, Sound, Tone, Wave, note};
use games_shell::{Palette, Shell};
use h92::chip::display::random;
use h92::prelude::*;
use pagaille_core::{Cue, Game, SoundState, talk::Who};

h92::entry!(main);

const ENGINE: usize = 0;
/// Slides, dust, turbo
const NOISE: usize = 1;
/// Horn, bumps, tunes
const EFFECT: usize = 2;
/// The commentators: nobody understands them on the real circuits either
const VOICE: usize = 3;

static LAP: [Note; 3] = [note(784, 80), note(988, 80), note(1175, 160)];
static GO: [Note; 4] = [note(392, 90), note(523, 90), note(659, 90), note(784, 200)];
static WON: [Note; 9] = [
    note(523, 120),
    note(523, 60),
    note(523, 60),
    note(659, 120),
    note(587, 120),
    note(659, 120),
    note(784, 300),
    note(659, 100),
    note(1047, 500),
];
static LOST: [Note; 4] = [note(392, 220), note(370, 220), note(349, 220), note(330, 600)];
static GEGE: [[Note; 9]; 4] = [
    [
        note(147, 90),
        note(165, 70),
        note(139, 100),
        note(0, 40),
        note(156, 80),
        note(185, 70),
        note(147, 90),
        note(131, 110),
        note(123, 140),
    ],
    [
        note(165, 70),
        note(156, 70),
        note(196, 90),
        note(147, 80),
        note(0, 60),
        note(139, 90),
        note(165, 60),
        note(175, 80),
        note(220, 130),
    ],
    [
        note(131, 110),
        note(147, 70),
        note(147, 60),
        note(175, 90),
        note(156, 70),
        note(0, 50),
        note(139, 100),
        note(123, 90),
        note(117, 160),
    ],
    [
        note(175, 60),
        note(165, 60),
        note(156, 60),
        note(0, 30),
        note(185, 100),
        note(147, 70),
        note(165, 70),
        note(139, 80),
        note(131, 120),
    ],
];
static MONIQUE: [[Note; 9]; 4] = [
    [
        note(294, 70),
        note(330, 60),
        note(392, 90),
        note(0, 40),
        note(311, 70),
        note(349, 60),
        note(294, 80),
        note(277, 70),
        note(262, 130),
    ],
    [
        note(349, 60),
        note(330, 60),
        note(294, 80),
        note(370, 70),
        note(0, 50),
        note(392, 90),
        note(330, 60),
        note(349, 70),
        note(440, 140),
    ],
    [
        note(277, 80),
        note(294, 60),
        note(330, 70),
        note(311, 60),
        note(294, 60),
        note(0, 60),
        note(349, 90),
        note(311, 70),
        note(247, 150),
    ],
    [
        note(392, 70),
        note(370, 60),
        note(349, 70),
        note(0, 30),
        note(294, 60),
        note(330, 70),
        note(311, 60),
        note(370, 80),
        note(330, 120),
    ],
];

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
        Cue::Go => Change::Melody(&GO, Wave::Pulse, 130),
        Cue::Beep(false) => tone(Wave::Square, 523, 523, 160, 130),
        Cue::Beep(true) => tone(Wave::Square, 1047, 1047, 500, 130),
        Cue::Crash(n) => {
            let hard = n.min(3);
            tone(
                Wave::Noise,
                900 + hard as u16 * 700,
                120,
                120 + hard as u16 * 110,
                120 + hard * 40,
            )
        }
        Cue::Knock => tone(Wave::Square, 260, 1300, 320, 120),
        Cue::Land => tone(Wave::Triangle, 160, 50, 140, 220),
        Cue::Splash => tone(Wave::Noise, 6000, 700, 500, 170),
        Cue::Lap => Change::Melody(&LAP, Wave::Pulse, 140),
        Cue::Fanfare(good) => Change::Melody(if good { &WON } else { &LOST }, Wave::Pulse, 150),
        Cue::Talk(Who::Gege, n) => Change::Melody(&GEGE[n as usize & 3], Wave::Pulse, 120),
        Cue::Talk(Who::Monique, n) => Change::Melody(&MONIQUE[n as usize & 3], Wave::Pulse, 100),
    };
    let voice = if matches!(c, Cue::Talk(..)) { VOICE } else { EFFECT };
    sound.change(voice, change);
}

/// The sounds that last.
fn follow(sound: &mut impl Sound, now: SoundState, was: &mut SoundState) {
    if now.engine != 0 {
        if now.engine != was.engine {
            sound.change(ENGINE, Change::Hold(Wave::Saw, was.engine_hz.max(30), now.engine));
        }
        if now.engine != was.engine || now.engine_hz != was.engine_hz {
            sound.change(ENGINE, Change::Glide(now.engine_hz, 60));
        }
    } else if was.engine != 0 {
        sound.change(ENGINE, Change::Release(80));
    }
    // Small changes are not worth starting the noise again
    let level = |s: &SoundState| if s.turbo { 110 } else { s.noise };
    let (new, old) = (level(&now), level(was));
    let mut noise = now.noise;
    if new > 6 {
        if new.abs_diff(old) > 12 || old <= 6 || now.turbo != was.turbo {
            let hz = if now.turbo { 7000 } else { 1500 + new as u16 * 25 };
            sound.change(NOISE, Change::Hold(Wave::Noise, hz, new));
        } else {
            noise = was.noise;
        }
    } else if old > 6 {
        sound.change(NOISE, Change::Release(100));
    }
    if now.horn != was.horn {
        let change = match now.horn {
            true => Change::Hold(Wave::Pulse, 370, 150),
            false => Change::Release(40),
        };
        sound.change(EFFECT, change);
    }
    *was = SoundState { noise, ..now };
}

fn main(h: H92) {
    let mut shell = Shell::new(h);
    let mut sound = Silent;
    let mut game = Box::new(Game::new(random() << 15 | random()));
    let mut sounding = SoundState::default();
    let mut circuit = game.colours();
    let mut colours = Palette::new(game.palette());
    while !game.quit {
        let held = shell.keys();
        for _ in 0..shell.steps() {
            game.step(held);
            game.cues.into_iter().flatten().for_each(|c| cue(&mut sound, c));
        }
        follow(&mut sound, game.sound(), &mut sounding);
        game.draw(&mut shell.picture.0);
        if circuit != game.colours() {
            circuit = game.colours();
            colours = Palette::new(game.palette());
        }
        shell.show(&colours);
    }
}
