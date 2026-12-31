//! Shards is played by a script that sees and acts late, as over the remote control.
use games_kit::fixed::{Rng, heading, wrap};
use games_kit::{HEIGHT, Pixels, WIDTH};
use shards_core::*;
use std::collections::VecDeque;

fn input(remote: u8) -> Input {
    Input {
        remote,
        pilot: Some(30),
        camera: 0,
    }
}
/// Keeps the picture as a PPM file in the folder named by the environment variable `SHOTS`.
fn shot(g: &Game, name: &str) {
    let mut b: Box<Pixels> = vec![0u8; WIDTH * HEIGHT].try_into().unwrap();
    g.draw(&mut b);
    if let Ok(folder) = std::env::var("SHOTS") {
        let mut file = format!("P6 {WIDTH} {HEIGHT} 255\n").into_bytes();
        file.extend(b.iter().flat_map(|&i| <[u8; 3]>::from(colour(i))));
        std::fs::write(format!("{folder}/shards-{name}.ppm"), file).unwrap();
    }
}
fn begun(seed: u32) -> Game {
    let mut g = Game::new(seed);
    [0, START, 0].into_iter().for_each(|b| g.step(input(b)));
    assert_eq!(g.screen, Screen::Play);
    g
}
/// Turns to the nearest splinter and fires.
fn aim(g: &Game) -> u8 {
    let to = |s: &Shard| {
        let wide = (WIDTH * 256) as i32;
        let high = (HEIGHT - 38) as i32 * 256;
        let way = |d: i32, all: i32| (d + all * 3 / 2) % all - all / 2;
        (way(s.at.x - g.at.x, wide), way(s.at.y - g.at.y, high))
    };
    let far = |(x, y): (i32, i32)| (x / 256).pow(2) + (y / 256).pow(2);
    let Some((x, y)) = g.shards.iter().map(to).min_by_key(|p| far(*p)) else {
        return 0;
    };
    let off = wrap(heading(x, -y) - g.angle);
    let turn = if off.abs() < 1500 {
        0
    } else if off < 0 {
        LEFT
    } else {
        RIGHT
    };
    let shield = if far((x, y)) < 45 * 45 { B } else { 0 };
    turn | shield | A
}

#[test]
fn a_late_player_does_better_than_nobody() {
    let (mut idle, mut played, mut waves) = (0, 0, 0);
    for seed in 1..=12 {
        for plays in [false, true] {
            let mut g = begun(seed);
            // 100 ms
            let mut late = VecDeque::from([0; 6]);
            let mut time = 0;
            while g.screen == Screen::Play && time < 64 * 600 {
                late.push_back(if plays { aim(&g) } else { 0 });
                g.step(input(late.pop_front().unwrap()));
                time += 1;
                if seed == 1 && plays && time == 500 {
                    shot(&g, "play");
                }
            }
            *(if plays { &mut played } else { &mut idle }) += g.score;
            waves += g.wave;
        }
    }
    println!("idle {idle}, played {played}, waves {waves}");
    assert!(played > 5 * idle);
}

#[test]
fn any_buttons_at_any_time() {
    let mut rng = Rng(7);
    let mut g = Game::new(3);
    let mut held = 0;
    let mut camera = 0;
    for t in 0..64 * 300 {
        if t % 9 == 0 {
            held ^= 1 << rng.below(8);
            camera = 1 << rng.below(7);
        }
        g.step(Input {
            remote: held,
            pilot: (rng.below(50) > 0).then_some(20),
            camera,
        });
        if t % 100 == 0 {
            shot(&g, "random");
        }
    }
    assert!(!g.quit);
}

#[test]
fn shield_pause_and_a_lost_remote() {
    let mut g = begun(5);
    shot(&g, "start");
    (0..SHIELD).for_each(|_| g.step(input(B)));
    assert_eq!((g.shield, g.lives), (0, 3));
    let waves = |g: &Game| (g.shards.iter().map(|s| s.at).collect::<Vec<_>>(), g.at);
    // The remote goes, and comes back
    let before = waves(&g);
    (0..50).for_each(|_| g.step(Input::default()));
    assert!(g.waits() && before == waves(&g));
    shot(&g, "waits");
    g.step(input(0));
    assert!(!g.waits() && before != waves(&g));
    // Without it, the camera's buttons do
    g.step(Input {
        camera: UP,
        ..Input::default()
    });
    assert!(!g.waits());
    g.step(input(0));
    g.step(input(START));
    assert_eq!(g.screen, Screen::Pause);
    shot(&g, "pause");
    g.step(input(0));
    g.step(input(START));
    assert_eq!(g.screen, Screen::Play);
    // The camera's power button: pause, then leave
    for _ in 0..2 {
        g.step(input(0));
        g.step(Input {
            camera: START,
            ..input(0)
        });
    }
    assert!(g.quit);
}
