//! The circuits can be driven, the commentators' lines fit in their box, and no button brings the game down.
use games_kit::{HEIGHT, Held, Pixels, WIDTH};
use pagaille_core::{Game, Mode, Race, Screen, talk, tracks::TRACKS, vehicles::KINDS, world::World};

fn land(n: usize) -> World {
    let mut w = World::empty();
    w.load(&TRACKS[n], n as i32 * 77 + 5);
    w
}
fn picture() -> Box<Pixels> {
    vec![0u8; WIDTH * HEIGHT].try_into().unwrap()
}

/// Keeps a picture as a PPM file in the folder named by the environment variable `SHOTS`.
fn shot(g: &Game, b: &Pixels, name: &str) {
    if let Ok(folder) = std::env::var("SHOTS") {
        let colour = g.palette();
        let mut file = format!("P6 {WIDTH} {HEIGHT} 255\n").into_bytes();
        file.extend(b.iter().flat_map(|&i| <[u8; 3]>::from(colour(i))));
        std::fs::write(format!("{folder}/pagaille-{name}.ppm"), file).unwrap();
    }
}

#[test]
fn every_vehicle_gets_round_every_circuit() {
    for (n, t) in TRACKS.iter().enumerate() {
        let w = land(n);
        assert!(t.allowed >> t.proposed & 1 == 1, "{}", t.name);
        for k in (0..KINDS.len() as u8).filter(|k| t.allowed >> k & 1 == 1) {
            let mut r = Race::new();
            r.line_up(&w, &[k], 0, 3);
            while r.racers[0].finish.is_none() {
                r.step(&w, None);
                assert!(r.time < 64 * 240, "{} never ends in {}", t.name, KINDS[k as usize].name);
            }
        }
    }
}

#[test]
fn six_of_them_finish_together() {
    for n in 0..TRACKS.len() {
        let w = land(n);
        let t = &TRACKS[n];
        let mut r = Race::new();
        r.line_up(&w, &[t.proposed; 6], 0, 9);
        while r.racers.iter().any(|r| r.finish.is_none()) {
            r.step(&w, None);
            assert!(
                r.time < 64 * 300,
                "{}: {:?}",
                t.name,
                r.racers.map(|r| (r.lap, r.at, r.stuck))
            );
        }
        let mut places = r.racers.map(|r| r.place);
        places.sort();
        assert_eq!(places, [0, 1, 2, 3, 4, 5]);
    }
}

#[test]
fn the_road_goes_nowhere_near_the_edge_and_is_dry_for_wheels() {
    for (n, t) in TRACKS.iter().enumerate() {
        let w = land(n);
        for s in &w.road {
            assert!(
                (40 * 256..600 * 256).contains(&s.x) && (40 * 256..600 * 256).contains(&s.z),
                "{} {} {}",
                t.name,
                s.x / 256,
                s.z / 256
            );
            assert!(!(s.wet && t.allowed & 1 == 1), "{}", t.name);
        }
        // no two parts of the road so close that they run into each other
        let l = w.road.len();
        for i in 0..l {
            for j in i + 8..l.min(i + l - 8) {
                let d = (((w.road[i].x - w.road[j].x) as f64).hypot((w.road[i].z - w.road[j].z) as f64) / 256.0) as i32;
                assert!(
                    d > t.half * 2 / 256 + 6,
                    "{}: points {i} and {j} are {d} m apart",
                    t.name
                );
            }
        }
    }
}

#[test]
fn lines_fit() {
    let long = pagaille_core::vehicles::DRIVERS
        .iter()
        .map(|d| d.0.chars().count())
        .max()
        .unwrap();
    for s in talk::all().map(|s| s.1).chain(TRACKS.iter().flat_map(|t| t.intro)) {
        assert!(s.lines().count() <= 2, "{s}");
        for l in s.lines() {
            let n = l.chars().count() + if l.contains("{}") { long - 2 } else { 0 };
            assert!(n <= 43, "{n}: {l}");
            assert!(
                l.chars().all(|c| (c as u32) < 256),
                "a letter the fonts do not have: {l}"
            );
        }
    }
    for t in &TRACKS {
        assert!(t.name.chars().count() <= 26 && t.name.chars().chain(t.place.chars()).all(|c| (c as u32) < 256));
    }
}

/// Buttons at random for a long time, with overflow checks, and pictures from wherever that leads.
#[test]
fn random_buttons() {
    let mut b = picture();
    for seed in 1..=8u32 {
        let mut g = Box::new(Game::new(seed * 77));
        let mut r = seed.wrapping_mul(0x9E37_79B9) | 1;
        let mut held = 0;
        for t in 0..64 * 60 * 6 {
            if t % 13 == 0 {
                r ^= r << 13;
                r ^= r >> 17;
                r ^= r << 5;
                held = match r % 16 {
                    2 => Held::OK,
                    0 | 3 | 4 => Held::LEFT,
                    1 | 5 | 6 => Held::RIGHT,
                    7 | 8 => Held::UP,
                    9 => Held::DOWN,
                    11 if r >> 8 & 15 == 0 => Held::POWER,
                    _ => 0,
                };
            }
            if t % 16 == 0 {
                g.draw(&mut b);
            }
            g.step(Held(held));
        }
    }
}

#[test]
fn a_cup_from_start_to_ham() {
    let mut b = picture();
    let mut g = Box::new(Game::new(5));
    g.draw(&mut b);
    g.autopilot = true;
    g.mode = Mode::Cup;
    g.track = 0;
    let (mut races, mut last, mut t) = (0, Screen::Title, 0u32);
    loop {
        g.draw(&mut b);
        for _ in 0..32 {
            t += 1;
            // The check mark now and then goes on everywhere but in the race, where it is the horn
            g.step(Held(if g.screen != Screen::Race && t % 64 == 0 {
                Held::OK
            } else {
                0
            }));
            if g.screen != last {
                if g.screen == Screen::Results {
                    races += 1;
                    g.draw(&mut b);
                    shot(&g, &b, &format!("result{races}"));
                }
                last = g.screen;
                if races == 8 && g.screen == Screen::Menu {
                    assert_eq!(g.points.iter().sum::<i32>(), 8 * 28);
                    return;
                }
            }
        }
        assert!(t < 64 * 60 * 60, "after {races} races");
    }
}

/// Which button somebody with one finger would press.
fn finger(g: &Game) -> u8 {
    let r = &g.race.racers[0];
    let road = &g.world.road;
    let s = &road[(r.at + 2 + (r.speed >> 16).max(0) as usize / 14) % road.len()];
    let to = games_kit::fixed::heading(s.x - (r.x >> 8), s.z - (r.z >> 8));
    match games_kit::fixed::wrap(to - r.angle()) {
        ..-600 => Held::LEFT,
        601.. => Held::RIGHT,
        _ => Held::UP,
    }
}

#[test]
fn one_button_at_a_time_is_enough() {
    let mut b = picture();
    for track in 0..TRACKS.len() {
        let mut g = Box::new(Game::new(3));
        g.draw(&mut b);
        (0..30).for_each(|_| g.step(Held(0)));
        g.step(Held(Held::OK));
        (g.track, g.vehicle) = (track, TRACKS[track].proposed);
        g.draw(&mut b);
        g.step(Held(0));
        g.step(Held(Held::OK));
        g.draw(&mut b);
        assert_eq!((g.screen, g.track), (Screen::Race, track));
        let (mut t, mut button, mut boosted) = (0, 0, 0);
        while g.screen == Screen::Race {
            // a new button eight times a second at most, as people do
            if t % 8 == 0 {
                button = finger(&g);
            }
            g.step(Held(button));
            boosted += g.race.racers[0].boosting as u32;
            t += 1;
            if t % 1024 == 0 {
                g.draw(&mut b);
                shot(&g, &b, &format!("race{track}-{}", t / 1024));
            }
            assert!(t < 64 * 240, "{} never ends", TRACKS[track].name);
        }
        let place = g.race.racers[0].place;
        println!(
            "{}: {} s, place {}, turbo {} s",
            TRACKS[track].name,
            t / 64,
            place + 1,
            boosted / 64
        );
        assert!(place < 5 && boosted > 64);
    }
}

#[test]
fn the_power_button_leads_out() {
    let mut b = picture();
    let mut g = Box::new(Game::new(3));
    let mut press = |g: &mut Game, button: u8| {
        g.draw(&mut b);
        (0..30).for_each(|_| g.step(Held(0)));
        g.step(Held(button));
        g.draw(&mut b);
        g.screen
    };
    assert_eq!(press(&mut g, Held::OK), Screen::Menu);
    assert_eq!(press(&mut g, Held::OK), Screen::Race);
    assert_eq!(press(&mut g, Held::POWER), Screen::Pause);
    assert_eq!(press(&mut g, Held::OK), Screen::Race);
    assert_eq!(press(&mut g, Held::POWER), Screen::Pause);
    assert_eq!(press(&mut g, Held::POWER), Screen::Menu);
    assert!(!g.quit);
    press(&mut g, Held::POWER);
    assert!(g.quit);
}
