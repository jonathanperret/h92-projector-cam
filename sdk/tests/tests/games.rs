//! The games: each starts, is played with the keys, and its picture changes.
//!
//! With the environment variable `SHOTS`, a folder, the pictures are kept there as PPM files.
use h92_app_tests::{alone, game, run, section};
use h92emu::machine::{Machine, Stop};

/// The codes of the keys, by what they do in games.
#[derive(Clone, Copy)]
enum Key {
    Up = 2,
    Down = 12,
    Left = 7,
    Right = 8,
    Ok = 1,
}

struct Play {
    name: &'static str,
    m: Machine,
    shots: Vec<Vec<u8>>,
    /// The loudest sample so far
    loudest: u16,
}

impl Play {
    fn start(name: &'static str) -> Play {
        let mut m = alone(&game(name, false));
        // The sound of the longest wait, not only of its last two seconds
        m.bus.per.dac.kept = 16_000 * 60;
        run(&mut m, 1.0);
        Play {
            name,
            m,
            shots: vec![],
            loudest: 0,
        }
    }
    fn wait(&mut self, seconds: f64) {
        run(&mut self.m, seconds);
        let sound = self.m.take_sound();
        self.loudest = sound.iter().map(|s| s.unsigned_abs()).fold(self.loudest, u16::max);
        let text = self.m.serial();
        assert!(!text.contains("panicked"), "{}: {text}", self.name);
        assert_eq!(self.m.bus.refused, None);
    }
    /// Holds a key for a time, then lets go for a moment.
    fn hold(&mut self, key: Key, seconds: f64) {
        self.m.hold(Some(key as u32));
        self.wait(seconds);
        self.m.hold(None);
        self.wait(0.1);
    }
    fn hold_two(&mut self, keys: [Key; 2], seconds: f64) {
        self.m.hold_two(keys.map(|k| k as u32));
        self.wait(seconds);
        self.m.hold(None);
        self.wait(0.1);
    }
    fn power(&mut self) {
        self.m.power_key(true);
        self.wait(0.1);
        self.m.power_key(false);
        self.wait(0.1);
    }
    /// Keeps the picture; it must have changed since the last one kept.
    fn shot(&mut self, what: &str) {
        let picture = self.m.bus.screen.rgb();
        assert!(self.shots.last() != Some(&picture), "{what}: the same");
        self.shots.push(picture);
        if let Ok(folder) = std::env::var("SHOTS") {
            let file = format!("{folder}/{}-{what}.ppm", self.name);
            std::fs::write(file, self.m.bus.screen.ppm()).unwrap();
        }
    }
    /// Pictures per second from now on, for a time.
    fn rate(&mut self, seconds: f64) -> f64 {
        let n = self.m.bus.screen.count;
        self.wait(seconds);
        let rate = (self.m.bus.screen.count - n) as f64 / seconds;
        println!("{}: {rate:.1} pictures per second", self.name);
        rate
    }
    /// The game ends by itself, and with it the app: the camera restarts.
    fn ends(mut self) {
        println!("{}: loudest sample {}", self.name, self.loudest);
        assert!(self.loudest > 2000);
        self.m.power_key(true);
        assert_eq!(self.m.run_for(1.5), Stop::Reset, "{}", self.m.serial());
    }
}

#[test]
fn windup() {
    let mut p = Play::start("windup");
    p.shot("title");
    p.hold(Key::Right, 0.1);
    p.shot("title-english");
    p.hold(Key::Ok, 0.1);
    p.shot("start");
    p.hold(Key::Up, 1.0);
    p.shot("walk");
    p.m.hold(Some(Key::Left as u32));
    assert!(p.rate(3.0) > 30.0);
    p.shot("street");
    p.hold(Key::Ok, 0.1);
    p.hold(Key::Down, 1.5);
    p.shot("south");
    p.power();
    p.shot("pause");
    p.hold(Key::Ok, 0.1);
    p.wait(0.5);
    p.shot("on");
    p.power();
    p.ends();
}

/// The feature `mute` of each game reaches the SDK, which marks the file.
#[test]
fn games_can_be_muted() {
    for name in ["windup", "pagaille", "drive", "rocks"] {
        for (mute, mark) in [(true, "mute"), (false, "sound")] {
            assert_eq!(
                section(&game(name, mute), ".h92.sound"),
                Some(mark.as_bytes()),
                "{name}"
            );
        }
    }
}

/// Walks about until a car is near enough to get in, drives it and gets out.
#[test]
fn windup_driving() {
    let mut p = Play::start("windup");
    p.hold(Key::Ok, 0.1);
    let ways = [Key::Right, Key::Up, Key::Left, Key::Down];
    // The last place the game told, and whether that was in a car
    let told = |p: &Play| -> Option<(bool, Vec<i32>)> {
        let text = p.m.serial();
        let line = text
            .lines()
            .rfind(|l| l.contains(" at ") && l.ends_with(char::is_numeric))?;
        let (what, place) = line.split_once(" at ")?;
        let place = place.split(' ').map(|n| n.parse().unwrap()).collect();
        Some((what.starts_with("in car"), place))
    };
    let mut tries = 0;
    while told(&p).is_none() {
        assert!(tries < 60, "no car to be found");
        // A little further each time round
        p.hold(ways[tries % 4], 0.5 + tries as f64 * 0.05);
        p.hold(Key::Ok, 0.1);
        tries += 1;
    }
    p.shot("in-car");
    // One way or the other is free. Out of the car the game tells where it is
    let mut most = 0;
    for way in ways {
        let (_, from) = told(&p).unwrap();
        p.hold(way, 2.0);
        p.shot("driving");
        while told(&p).unwrap().0 {
            p.wait(1.0);
            p.hold(Key::Ok, 0.1);
        }
        let (_, to) = told(&p).unwrap();
        most = most.max((to[0] - from[0]).abs() + (to[1] - from[1]).abs());
        if most > 60 {
            break;
        }
        p.hold(Key::Ok, 0.1);
        assert!(told(&p).unwrap().0, "not in the car again");
    }
    println!("a car after {tries} tries, driven {most} pixels");
    assert!(most > 60);
    p.shot("out-of-car");
}

#[test]
fn pagaille() {
    let mut p = Play::start("pagaille");
    p.wait(1.0);
    p.shot("title");
    p.hold(Key::Ok, 0.1);
    p.wait(1.0);
    p.shot("menu");
    p.hold(Key::Down, 0.1);
    p.hold(Key::Right, 0.1);
    p.shot("menu-cup");
    p.hold(Key::Left, 0.1);
    p.hold(Key::Ok, 0.1);
    p.wait(2.0);
    p.shot("lights");
    p.wait(2.5);
    p.m.hold(Some(Key::Up as u32));
    assert!(p.rate(3.0) > 30.0);
    p.shot("turbo");
    p.hold(Key::Left, 0.5);
    p.shot("left");
    p.power();
    p.shot("pause");
    p.hold(Key::Down, 0.1);
    p.hold(Key::Ok, 0.1);
    p.hold(Key::Up, 0.1);
    p.hold(Key::Ok, 0.1);
    p.wait(1.0);
    p.shot("inside");
    p.power();
    p.power();
    p.wait(0.5);
    p.shot("menu-again");
    p.ends();
}

#[test]
fn drive() {
    let mut p = Play::start("drive");
    p.wait(1.0);
    p.shot("title");
    p.hold(Key::Ok, 0.1);
    p.shot("menu");
    p.hold(Key::Ok, 0.1);
    p.wait(0.5);
    p.shot("start");
    p.m.hold(Some(Key::Up as u32));
    assert!(p.rate(6.0) > 30.0);
    p.shot("street");
    p.hold_two([Key::Up, Key::Left], 0.5);
    p.shot("left");
    p.hold(Key::Down, 1.0);
    p.shot("brake");
    p.power();
    p.shot("pause");
    p.ends();
}

#[test]
fn rocks() {
    let mut p = Play::start("rocks");
    p.wait(0.5);
    p.shot("title");
    p.hold(Key::Ok, 0.1);
    p.hold(Key::Up, 0.5);
    p.shot("up");
    p.hold_two([Key::Left, Key::Ok], 0.8);
    p.shot("down-and-fire");
    p.m.hold(Some(Key::Ok as u32));
    assert!(p.rate(6.0) > 45.0);
    p.shot("fire");
    p.m.hold(None);
    p.wait(0.1);
    // The rocks lie elsewhere each time, by the time that the start took: until one is hit, which is loud
    for _ in 0..30 {
        if p.loudest > 2000 {
            break;
        }
        p.hold_two([Key::Left, Key::Ok], 0.3);
        p.hold(Key::Ok, 0.6);
    }
    p.power();
    p.shot("pause");
    p.hold(Key::Ok, 0.1);
    p.wait(0.5);
    p.shot("on");
    p.power();
    p.ends();
}
