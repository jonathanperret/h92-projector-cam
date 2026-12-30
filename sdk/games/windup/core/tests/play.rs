//! The whole game without the camera, with overflow checks.
use games_kit::{HEIGHT, Held, Pixels, WIDTH};
use windup_core::{Driver, Game, Screen, town};

const ARROWS: [u8; 4] = [Held::UP, Held::RIGHT, Held::DOWN, Held::LEFT];
fn game(seed: u32, camera: bool) -> Box<Game> {
    Box::new(Game::new(seed, camera))
}
/// A grey picture.
fn grey(_: usize, _: usize) -> [i32; 3] {
    [90; 3]
}

fn press(g: &mut Game, k: u8) {
    g.step(Held(0));
    g.step(Held(k));
}
#[test]
fn every_crossing_can_be_reached_and_left() {
    for y in 0..8 {
        for x in 0..8 {
            assert!((0..4).filter(|&d| town::open(x, y, d)).count() >= 2, "{x} {y}");
        }
    }
    let g = game(1, true);
    let mut seen = [[false; 64]; 64];
    let mut todo = vec![(3usize, 3usize)];
    while let Some((x, y)) = todo.pop() {
        if !std::mem::replace(&mut seen[y][x], true) {
            for (dx, dy) in town::DIRS {
                let (nx, ny) = ((x as i32 + dx) as usize, (y as i32 + dy) as usize);
                if g.town.tiles[ny][nx] < town::tile::RIVER {
                    todo.push((nx, ny));
                }
            }
        }
    }
    for y in 0..8 {
        for x in 0..8 {
            let (px, py) = town::crossing(x, y);
            assert!(seen[py as usize / 32][px as usize / 32]);
            if x < 7 && y < 7 {
                assert!(
                    seen[(py + 48) as usize / 32][(px + 48) as usize / 32],
                    "no way to the shelf at {x} {y}"
                );
            }
        }
    }
}
/// Twenty minutes of random keys: no overflow, nobody in a wall, always something to do.
#[test]
fn random_keys() {
    let mut b: Box<Pixels> = vec![0u8; WIDTH * HEIGHT].try_into().unwrap();
    let mut r = 12345u32;
    let (mut rides, mut most, mut caught) = (0, 0, 0);
    for seed in 0..10 {
        let mut g = game(seed * 2 + 1, true);
        let mut held = 0;
        for t in 0..120 * 64 {
            if t % 20 == 0 {
                r = r.wrapping_mul(1103515245).wrapping_add(12345);
                let k = r >> 16;
                held = [1, 2, 4, 8, 1, 2, 4, 8, 16, 0][k as usize % 10];
            }
            let was = g.riding;
            g.step(Held(held));
            if g.snap {
                g.photographed(grey);
            }
            rides += (was.is_none() && g.riding.is_some()) as u32;
            caught += g
                .cues
                .iter()
                .flatten()
                .filter(|c| **c == windup_core::Cue::Caught)
                .count();
            assert!(!g.town.solid(g.x >> 16, g.y >> 16));
            if t % 40 == 0 {
                most = most.max(g.draw(&mut b));
            }
        }
    }
    println!("{rides} rides, caught {caught}, up to {most} polygons");
    assert!(rides > 5);
}
/// Left alone, the traffic keeps moving.
#[test]
fn traffic_flows() {
    let mut g = game(3, true);
    let (mut moving, mut all) = (0, 0);
    for t in 0..300 * 64 {
        g.step(Held(0));
        if t % 64 == 0 {
            for c in g.cars.iter().filter(|c| c.driver == Driver::Folk) {
                all += 1;
                moving += (c.speed() > 15) as u32;
            }
        }
    }
    println!("{moving} of {all} moving");
    assert!(moving * 10 > all * 6);
}
/// A postman carried from place to place delivers, and the spring runs down without that.
#[test]
fn jobs_and_the_end() {
    let mut g = game(5, true);
    press(&mut g, Held::OK);
    assert_eq!(g.screen, Screen::Play);
    for _ in 0..6 {
        (g.x, g.y) = (g.job.x << 16, g.job.y << 16);
        g.step(Held(0));
        if g.screen == Screen::Camera {
            // the second one is a picture postcard
            assert_eq!((g.delivered, g.portrait), (1, false));
            press(&mut g, Held::OK);
            assert!(g.snap);
            g.photographed(grey);
        }
    }
    assert_eq!((g.delivered, g.score, g.album.hung), (3, 100 + 200 + 150 + 300, 1));
    for _ in 0..121 * 64 {
        g.step(Held(0));
    }
    assert_eq!((g.screen, g.best), (Screen::Over, 750));
}
/// Standing still in a mess ends in the toy box.
#[test]
fn vacuums_find_the_postman() {
    let mut found = 0;
    for seed in 0..10 {
        let mut g = game(seed * 2 + 1, true);
        press(&mut g, Held::OK);
        g.mess = 250;
        for _ in 0..40 * 64 {
            g.step(Held(0));
            if g.cues.contains(&Some(windup_core::Cue::Caught)) {
                found += 1;
                break;
            }
        }
    }
    println!("{found} of 10");
    assert!(found >= 8);
}
/// Every make of car can be taken, driven, steered, stopped and left.
#[test]
fn borrowing_a_car() {
    for kind in 0..5 {
        let mut g = game(11, true);
        press(&mut g, Held::OK);
        // on the road south of the first crossing, nothing else near
        let (x, y) = town::crossing(3, 0);
        for (i, c) in g.cars.iter_mut().enumerate() {
            if i == 0 {
                (c.kind, c.driver, c.x, c.y, c.heading, c.vx, c.vy) =
                    (kind, Driver::Nobody, (x - 16) << 16, (y + 60) << 16, 0x8000, 0, 0);
            } else {
                (c.x, c.y) = ((x + 200 + 70 * i as i32) << 16, 30 << 16);
                c.driver = Driver::Nobody;
            }
        }
        (g.x, g.y) = ((x - 40) << 16, (y + 60) << 16);
        (g.cam_x, g.cam_y) = (g.x, g.y);
        press(&mut g, Held::OK);
        assert_eq!(g.riding, Some(0));
        let hold = |g: &mut Game, key: u8, steps: u32| {
            press(g, key);
            (1..steps).for_each(|_| g.step(Held(key)));
        };
        // down the road, straight
        hold(&mut g, Held::DOWN, 80);
        assert!(
            g.cars[0].speed() > 50 && g.heading == 0x8000,
            "{kind}: {}",
            g.cars[0].speed()
        );
        // across it and on, straight again
        hold(&mut g, Held::RIGHT, 12);
        assert!(g.heading < 0x8000, "{kind}: did not turn left");
        hold(&mut g, Held::DOWN, 40);
        assert_eq!(g.heading, 0x8000);
        // the way back: brakes, turns round, goes
        hold(&mut g, Held::UP, 150);
        assert!(g.cars[0].speed() > 30 && g.heading == 0, "{kind}: does not come back");
        for _ in 0..60 {
            g.step(Held(0));
        }
        press(&mut g, Held::OK);
        assert_eq!(g.riding, None, "{kind}");
    }
}
/// At speed the check mark is the horn, not the door.
#[test]
fn horn_at_speed() {
    let mut g = game(11, false);
    press(&mut g, Held::OK);
    let c = &mut g.cars[1];
    let (x, y) = town::crossing(3, 0);
    (c.kind, c.driver, c.x, c.y, c.heading) = (1, Driver::Postman, (x - 16) << 16, (y + 60) << 16, 0x8000);
    (c.vx, c.vy) = (0, 200 << 10);
    g.riding = Some(1);
    press(&mut g, Held::OK);
    assert!(g.riding == Some(1) && g.sound().horn);
}
/// Power: pause, then out; from the title, out.
#[test]
fn pause_and_leave() {
    let mut g = game(1, false);
    press(&mut g, Held::LEFT);
    assert_eq!(g.screen, Screen::Title, "no camera, no portrait");
    press(&mut g, Held::OK);
    press(&mut g, Held::POWER);
    assert_eq!((g.screen, g.quit), (Screen::Pause, false));
    press(&mut g, Held::OK);
    assert_eq!((g.screen, g.quit), (Screen::Play, false));
    press(&mut g, Held::POWER);
    press(&mut g, Held::POWER);
    assert!(g.quit);
    let mut g = game(1, false);
    press(&mut g, Held::POWER);
    assert!(g.quit);
}
/// A simple driver at the wheel gets parcels to their places in time.
#[test]
fn a_shift_at_the_wheel() {
    let mut total = 0;
    for seed in 0..6 {
        let mut g = game(seed * 2 + 1, true);
        press(&mut g, Held::OK);
        let mut way = vec![[u16::MAX; 64]; 64];
        let (mut job, mut fastest, mut t, mut stuck, mut backing) = (g.job, 0, 0, 0, 0);
        let mut arrow = 0;
        job.x = 0;
        while g.screen == Screen::Play && t < 240 * 64 {
            t += 1;
            if g.job != job {
                job = g.job;
                way.fill([u16::MAX; 64]);
                let mut todo = std::collections::VecDeque::from([(job.x as usize / 32, job.y as usize / 32)]);
                way[todo[0].1][todo[0].0] = 0;
                while let Some((x, y)) = todo.pop_front() {
                    for (dx, dy) in town::DIRS {
                        let (nx, ny) = ((x as i32 + dx) as usize, (y as i32 + dy) as usize);
                        if g.town.tiles[ny][nx] < town::tile::RIVER && way[ny][nx] == u16::MAX {
                            way[ny][nx] = way[y][x] + 1;
                            todo.push_back((nx, ny));
                        }
                    }
                }
            }
            // down the way from tile to tile; back to the middle of the tiles first. A key is kept for a tenth of a second
            if t % 6 == 1 {
                let (x, y) = ((g.x >> 21) as usize, (g.y >> 21) as usize);
                let nearer =
                    |&(dx, dy): &(i32, i32)| way[(y as i32 + dy) as usize][(x as i32 + dx) as usize] < way[y][x];
                let next = town::DIRS.iter().position(nearer).unwrap_or(0);
                let (dx, dy) = ((x as i32 * 32 + 16) - (g.x >> 16), (y as i32 * 32 + 16) - (g.y >> 16));
                let (across, less, more) = if next % 2 == 0 { (dx, 3, 1) } else { (dy, 0, 2) };
                arrow = if across.abs() <= 10 {
                    next
                } else if across > 0 {
                    more
                } else {
                    less
                };
            }
            let mut k = ARROWS[arrow];
            let speed = g.riding.map(|i| g.cars[i].speed());
            fastest = fastest.max(speed.unwrap_or(0));
            if t % 16 == 0 && speed.is_none() && g.cars.iter().any(|c| c.covers(g.x, g.y, 14)) {
                k = Held::OK;
            }
            stuck = if speed.is_some_and(|s| s.abs() < 8) {
                stuck + 1
            } else {
                0
            };
            if stuck > 60 {
                (stuck, backing) = (0, 50);
            }
            if backing > 0 {
                backing -= 1;
                k = ARROWS[(ARROWS.iter().position(|a| *a == k).unwrap_or(0) + 1) % 4];
            }
            g.step(Held(k));
            if g.screen == Screen::Camera {
                g.no_picture(false);
            }
        }
        println!(
            "seed {seed}: {} delivered, score {}, {} s, fastest {fastest}",
            g.delivered,
            g.score,
            t / 64
        );
        total += g.delivered;
    }
    assert!(total >= 24);
}
/// The portrait, from the title; its contrast is stretched.
#[test]
fn portrait() {
    let mut g = game(9, true);
    press(&mut g, Held::LEFT);
    assert_eq!((g.screen, g.portrait), (Screen::Camera, true));
    press(&mut g, Held::OK);
    assert!(g.snap);
    g.photographed(|x, _| [x as i32 + 60; 3]);
    assert_eq!((g.screen, g.album.portrait), (Screen::Title, true));
    let row = &g.album.small[windup_core::album::PORTRAIT][..48];
    let light = |i: usize| windup_core::palette::colour(row[i]).0;
    assert!(light(0) < 70 && light(47) > 185, "{} {}", light(0), light(47));
}
/// Nothing moves with no key held: the postman stops at once, the fastest car within a second and a half.
#[test]
fn letting_go_stops() {
    let mut g = game(11, true);
    press(&mut g, Held::OK);
    let start = (g.x, g.y);
    for _ in 0..32 {
        g.step(Held(Held::UP));
    }
    let there = (g.x, g.y);
    assert_ne!(there, start);
    for _ in 0..64 {
        g.step(Held(0));
        assert_eq!((g.x, g.y), there);
    }
    let c = &mut g.cars[1];
    let (x, y) = town::crossing(3, 0);
    (c.kind, c.driver, c.x, c.y, c.heading, c.vx, c.vy) =
        (1, Driver::Postman, (x - 16) << 16, (y + 60) << 16, 0x8000, 0, 200 << 10);
    g.riding = Some(1);
    for _ in 0..96 {
        g.step(Held(0));
    }
    let there = (g.x, g.y);
    assert!(g.cars[1].speed() == 0);
    for _ in 0..64 {
        g.step(Held(0));
    }
    assert!((g.x - there.0).abs() < 1 << 14 && (g.y - there.1).abs() < 1 << 14);
}
