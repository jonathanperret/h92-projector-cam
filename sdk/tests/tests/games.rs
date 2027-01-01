//! The games: each starts, is played with the buttons, and its picture changes.
//!
//! With the environment variable `SHOTS`, a folder, the pictures are kept there as PPM files.
use h92_app_tests::{alone, game, run};
use h92emu::machine::{Machine, Stop};

/// The codes of the buttons, by what they do in games.
#[derive(Clone, Copy)]
enum Button {
    Up = 2,
    Down = 7,
    Left = 12,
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
        let mut m = alone(&game(name));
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
    /// Holds a button for a time, then lets go for a moment.
    fn hold(&mut self, button: Button, seconds: f64) {
        self.m.hold(Some(button as u32));
        self.wait(seconds);
        self.m.hold(None);
        self.wait(0.1);
    }
    fn hold_two(&mut self, buttons: [Button; 2], seconds: f64) {
        self.m.hold_two(buttons.map(|k| k as u32));
        self.wait(seconds);
        self.m.hold(None);
        self.wait(0.1);
    }
    fn power(&mut self) {
        self.m.power_button(true);
        self.wait(0.1);
        self.m.power_button(false);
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
        self.m.power_button(true);
        assert_eq!(self.m.run_for(1.5), Stop::Reset, "{}", self.m.serial());
    }
}

#[test]
fn windup() {
    let mut p = Play::start("windup");
    p.shot("title");
    p.hold(Button::Up, 0.1);
    p.shot("title-english");
    p.hold(Button::Ok, 0.1);
    p.shot("start");
    p.hold(Button::Up, 1.0);
    p.shot("walk");
    p.m.hold_two([Button::Up, Button::Right].map(|k| k as u32));
    assert!(p.rate(3.0) > 30.0);
    p.shot("street");
    p.hold(Button::Ok, 0.1);
    p.hold(Button::Down, 1.5);
    p.shot("back");
    p.power();
    p.shot("pause");
    p.hold(Button::Ok, 0.1);
    p.wait(0.5);
    p.shot("on");
    p.power();
    p.ends();
}

/// What Windup Post told last: whether the postman is in a car, where, and the direction he faces.
fn told(p: &Play) -> Option<(bool, [i32; 3])> {
    let text = p.m.serial();
    let line = text
        .lines()
        .rfind(|l| l.contains(" heading ") && l.ends_with(char::is_numeric))?;
    let (what, place) = line.split_once(" at ")?;
    let mut numbers = place.split(' ').filter_map(|n| n.parse().ok());
    let place = [(); 3].map(|_| numbers.next().unwrap());
    Some((what.starts_with("in car"), place))
}

/// Walks about until a car is near enough to get in, drives it with one button and with two, and gets out.
#[test]
fn windup_driving() {
    let mut p = Play::start("windup");
    p.hold(Button::Ok, 0.1);
    let mut tries = 0;
    while told(&p).is_none() {
        assert!(tries < 60, "no car to be found");
        // A little further each time round, then a quarter turn
        p.hold(Button::Up, 0.5 + tries as f64 * 0.05);
        p.hold(Button::Ok, 0.1);
        if told(&p).is_none() {
            p.hold(Button::Right, 0.46);
        }
        tries += 1;
    }
    p.shot("in-car");
    // Holds the buttons, then gets out, as the game tells then where the car is, and in again.
    // Gives the pixels driven and the turn, clockwise, 65536 for a whole one
    let drive = |p: &mut Play, buttons: &[Button], seconds: f64| {
        let (_, from) = told(p).unwrap();
        match *buttons {
            [one, two] => p.hold_two([one, two], seconds),
            _ => p.hold(buttons[0], seconds),
        }
        p.shot("driving");
        let mut waits = 0;
        while told(p).unwrap().0 {
            assert!(waits < 10, "cannot get out");
            p.wait(1.0);
            p.hold(Button::Ok, 0.1);
            waits += 1;
        }
        let (_, to) = told(p).unwrap();
        p.hold(Button::Ok, 0.1);
        assert!(told(p).unwrap().0, "not in the car again");
        let driven = (to[0] - from[0]).abs() + (to[1] - from[1]).abs();
        (driven, i32::from((to[2] - from[2]) as i16))
    };
    // Its driver may have been under way: to a halt first
    drive(&mut p, &[Button::Down], 0.3);
    // Steering alone does not turn a car that stands: the turns below take both buttons at once
    let (_, turn) = drive(&mut p, &[Button::Right], 0.5);
    assert_eq!(turn, 0, "turns on the spot");
    let (_, left) = drive(&mut p, &[Button::Up, Button::Left], 0.8);
    assert!(left < -1000, "accelerating, steering left: turned {left}");
    // One way or the other is free
    let mut most = 0;
    for _ in 0..4 {
        let (_, right) = drive(&mut p, &[Button::Up, Button::Right], 0.8);
        assert!(right > 1000, "accelerating, steering right: turned {right}");
        most = most.max(drive(&mut p, &[Button::Up], 1.5).0);
        if most > 60 {
            break;
        }
    }
    println!("a car after {tries} tries, driven {most} pixels");
    assert!(most > 60);
    p.hold(Button::Ok, 0.1);
    p.shot("out-of-car");
}

#[test]
fn pagaille() {
    let mut p = Play::start("pagaille");
    p.wait(1.0);
    p.shot("title");
    p.hold(Button::Ok, 0.1);
    p.wait(1.0);
    p.shot("menu");
    p.hold(Button::Down, 0.1);
    p.hold(Button::Right, 0.1);
    p.shot("menu-cup");
    p.hold(Button::Left, 0.1);
    p.hold(Button::Ok, 0.1);
    p.wait(2.0);
    p.shot("lights");
    p.wait(2.5);
    p.m.hold(Some(Button::Up as u32));
    assert!(p.rate(3.0) > 30.0);
    p.shot("turbo");
    p.hold(Button::Left, 0.5);
    p.shot("left");
    p.power();
    p.shot("pause");
    p.hold(Button::Down, 0.1);
    p.hold(Button::Ok, 0.1);
    p.hold(Button::Up, 0.1);
    p.hold(Button::Ok, 0.1);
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
    p.hold(Button::Ok, 0.1);
    p.shot("menu");
    p.hold(Button::Ok, 0.1);
    p.wait(0.5);
    p.shot("start");
    p.m.hold(Some(Button::Up as u32));
    assert!(p.rate(6.0) > 30.0);
    p.shot("street");
    p.hold_two([Button::Up, Button::Left], 0.5);
    p.shot("left");
    p.hold(Button::Down, 1.0);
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
    p.hold(Button::Ok, 0.1);
    p.hold(Button::Up, 0.5);
    p.shot("up");
    p.hold_two([Button::Down, Button::Ok], 0.8);
    p.shot("down-and-fire");
    p.m.hold(Some(Button::Ok as u32));
    assert!(p.rate(6.0) > 45.0);
    p.shot("fire");
    p.m.hold(None);
    p.wait(0.1);
    // The rocks lie elsewhere each time, by the time that the start took: until one is hit, which is loud
    for _ in 0..30 {
        if p.loudest > 2000 {
            break;
        }
        p.hold_two([Button::Down, Button::Ok], 0.3);
        p.hold(Button::Ok, 0.6);
    }
    p.power();
    p.shot("pause");
    p.hold(Button::Ok, 0.1);
    p.wait(0.5);
    p.shot("on");
    p.power();
    p.ends();
}
