//! The games: each starts, is played with the keys, and its picture changes.
//!
//! With the environment variable `SHOTS`, a folder, the pictures are kept there as PPM files.
use h92emu::machine::{Machine, Stop};
use sdk_tests::{alone, game, run};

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
}

impl Play {
    fn start(name: &'static str) -> Play {
        let mut m = alone(&game(name));
        run(&mut m, 1.0);
        Play { name, m, shots: vec![] }
    }
    fn wait(&mut self, seconds: f64) {
        run(&mut self.m, seconds);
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
