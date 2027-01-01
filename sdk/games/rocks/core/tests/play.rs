//! Rocks is played by a script, two buttons at a time, and by random buttons.
use games_kit::fixed::Rng;
use games_kit::{HEIGHT, Held, Pixels, WIDTH};
use rocks_core::{Cue, Game, Screen, colour};

fn picture() -> Box<Pixels> {
    vec![0u8; WIDTH * HEIGHT].try_into().unwrap()
}
/// Keeps the picture as a PPM file in the folder named by the environment variable `SHOTS`.
fn shot(g: &Game, name: &str) {
    if let Ok(folder) = std::env::var("SHOTS") {
        let mut b = picture();
        g.draw(&mut b);
        let mut file = format!("P6 {WIDTH} {HEIGHT} 255\n").into_bytes();
        file.extend(b.iter().flat_map(|&i| <[u8; 3]>::from(colour(i))));
        std::fs::write(format!("{folder}/rocks-{name}.ppm"), file).unwrap();
    }
}
/// A game that has begun, no button held.
fn begun(seed: u32) -> Game {
    let mut g = Game::new(seed);
    for button in [0, Held::OK, 0] {
        g.step(Held(button));
    }
    assert_eq!(g.screen, Screen::Play);
    g
}
/// Steps until the end, with the buttons that `button` presses.
fn play(g: &mut Game, mut button: impl FnMut(&Game) -> u8) -> u32 {
    let mut time = 0;
    while g.screen == Screen::Play {
        g.step(Held(button(g)));
        time += 1;
        assert!(time < 64 * 1800, "never ends");
    }
    time
}

#[test]
fn a_player_does_better_than_nobody() {
    let (mut idle, mut played) = (0, 0);
    for seed in 1..=20 {
        let mut g = begun(seed);
        play(&mut g, |_| 0);
        idle += g.score;
        let mut g = begun(seed);
        let (mut t, mut button) = (0, 0);
        let time = play(&mut g, |g| {
            t += 1;
            if t % 8 == 0 {
                // In line with the nearest rock, to shoot it; away from one that is close
                let first = g.rocks.iter().filter(|r| r.x > 40 * 32).min_by_key(|r| r.x);
                button = first.map_or(0, |r| {
                    let (off, close) = ((r.y - g.y) / 32, r.x < 90 * 32);
                    match off {
                        ..-4 => Held::OK | [Held::UP, Held::DOWN][close as usize],
                        5.. => Held::OK | [Held::DOWN, Held::UP][close as usize],
                        _ => Held::OK,
                    }
                });
            }
            button
        });
        played += g.score;
        if seed == 1 {
            shot(&g, "over");
        }
        assert!(g.lives == 0 && time > 64 * 10);
    }
    println!("mean score {} idle, {} played", idle / 20, played / 20);
    assert!(played > 2 * idle);
}

#[test]
fn pause_and_leave() {
    let mut g = begun(3);
    (0..64 * 5).for_each(|_| g.step(Held(0)));
    shot(&g, "play");
    g.step(Held(Held::POWER));
    assert_eq!(g.screen, Screen::Pause);
    shot(&g, "pause");
    let before = (g.score, g.rocks.len());
    (0..64 * 5).for_each(|_| g.step(Held(Held::POWER)));
    assert!(before == (g.score, g.rocks.len()) && !g.quit);
    g.step(Held(0));
    g.step(Held(Held::OK));
    assert_eq!(g.screen, Screen::Play);
    for button in [0, Held::POWER, 0, Held::POWER] {
        g.step(Held(button));
    }
    assert!(g.quit);
}

#[test]
fn fires_while_it_flies() {
    let play = |button| {
        let mut g = begun(5);
        let (y, mut shots) = (g.y, 0);
        for _ in 0..64 {
            g.step(Held(button));
            shots += g.cues.contains(&Some(Cue::Shot)) as u32;
        }
        (shots, (g.y - y).signum())
    };
    assert_eq!(play(0), (0, 0));
    assert_eq!(play(Held::OK), (6, 0));
    assert_eq!(play(Held::OK | Held::UP), (6, -1));
    assert_eq!(play(Held::OK | Held::DOWN), (6, 1));
}

#[test]
fn random_buttons() {
    let mut b = picture();
    for seed in 1..8 {
        let (mut g, mut rng, mut button) = (Game::new(seed), Rng(seed * 99 + 1), 0);
        for t in 0..64 * 600 {
            if rng.below(12) == 0 {
                button = [0, 1, 2, 4, 17, 20, 16, 32][rng.below(8) as usize];
            }
            g.step(Held(button));
            if t % 16 == 0 {
                g.draw(&mut b);
            }
        }
        assert!(g.best > 0);
    }
}
