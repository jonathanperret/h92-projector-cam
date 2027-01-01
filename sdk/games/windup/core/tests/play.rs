//! The whole game without the camera, with overflow checks.
use games_kit::{HEIGHT, Held, Pixels, WIDTH};
use windup_core::{Album, Driver, Game, Screen, town};

fn game(seed: u32, camera: bool) -> Box<Game> {
    Box::new(Game::new(seed, Box::leak(Box::new(Album::new())), camera))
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
/// Twenty minutes of random buttons: no overflow, nobody in a wall, always something to do.
#[test]
fn random_buttons() {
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
                held = [1, 1, 1, 4, 16, 5, 17, 2, 8, 16][k as usize % 10];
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
        let mut fastest = 0;
        for _ in 0..80 {
            g.step(Held(Held::UP));
            fastest = fastest.max(g.cars[0].speed());
        }
        assert!(fastest > 50, "{kind}: {fastest}");
        let before = g.heading;
        for _ in 0..12 {
            g.step(Held(Held::RIGHT));
        }
        assert_ne!(g.heading, before);
        for _ in 0..90 {
            g.step(Held(Held::DOWN));
        }
        assert!(g.cars[0].speed().abs() < 5);
        press(&mut g, Held::DOWN);
        for _ in 0..40 {
            g.step(Held(Held::DOWN));
        }
        assert!(g.cars[0].speed() < -15, "{kind}: does not back up");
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
/// A pause holds the view and the message too: the message is not shown during it.
#[test]
fn a_pause_holds_everything() {
    let mut g = game(11, false);
    press(&mut g, Held::OK);
    // half a second down a road at speed: the view lags behind the car
    let (x, y) = town::crossing(3, 0);
    let c = &mut g.cars[1];
    (c.kind, c.driver) = (1, Driver::Postman);
    (c.x, c.y, c.heading) = ((x - 16) << 16, (y + 60) << 16, 0x8000);
    (g.x, g.y, g.riding) = (c.x, c.y, Some(1));
    (g.cam_x, g.cam_y) = (c.x, c.y);
    (0..32).for_each(|_| g.step(Held(Held::UP)));
    press(&mut g, Held::POWER);
    assert_eq!(g.screen, Screen::Pause);
    let before = (g.cam_x, g.cam_y, g.message_left);
    assert!(before.2 > 0);
    (0..300).for_each(|_| g.step(Held(0)));
    assert_eq!((g.cam_x, g.cam_y, g.message_left), before);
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
            // three tiles down the way
            let (mut x, mut y) = ((g.x >> 21) as usize, (g.y >> 21) as usize);
            for _ in 0..3 {
                if let Some(&(dx, dy)) = town::DIRS
                    .iter()
                    .find(|&&(dx, dy)| way[(y as i32 + dy) as usize][(x as i32 + dx) as usize] < way[y][x])
                {
                    (x, y) = ((x as i32 + dx) as usize, (y as i32 + dy) as usize);
                }
            }
            let to = games_kit::fixed::heading((x as i32 * 32 + 16) - (g.x >> 16), (g.y >> 16) - (y as i32 * 32 + 16));
            let off = games_kit::fixed::wrap(to - g.heading);
            let steer = if off > 500 {
                Held::RIGHT
            } else if off < -500 {
                Held::LEFT
            } else {
                0
            };
            let speed = g.riding.map(|i| g.cars[i].speed());
            fastest = fastest.max(speed.unwrap_or(0));
            let mut k = steer;
            k |= if t % 16 == 0 && g.riding.is_none() && g.cars.iter().any(|c| c.covers(g.x, g.y, 14)) {
                Held::OK
            } else {
                Held::UP
            };
            if speed.is_some_and(|s| s > 60 && off.abs() > 5000) {
                k = steer | Held::DOWN;
            }
            stuck = if speed.is_some_and(|s| s.abs() < 8) {
                stuck + 1
            } else {
                0
            };
            if stuck > 60 {
                backing = 50;
                stuck = 0;
            }
            if backing > 0 {
                backing -= 1;
                k = if backing == 49 { 0 } else { Held::DOWN };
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
    assert!(total >= 18);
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
/// Nothing moves with no button held: the postman stops at once, the fastest car within a second and a half.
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
