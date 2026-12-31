//! The game Shards in the emulator, played over its remote control: the microphone hears made-up tones.
//!
//! With the environment variable `SHOTS`, a folder, a picture is kept there as a PPM file.
use h92_app_tests::{alone, game, no_mistake, run};

/// The samples in a second that the camera really has at 48000.
const RATE: f64 = 47_872.0;

#[test]
fn shards() {
    let mut m = alone(&game("shards"));
    // The buttons held, in turn, each for so many milliseconds: START, then left and A, then up and B
    let script = [(0, 700), (0x80, 100), (0, 300), (0x11, 700), (0x24, 500), (0, 700)];
    let mut n = 0;
    let mut noise = 1u32;
    for (held, ms) in script {
        let on = (0..9).filter(|i| *i == 0 || held >> (i - 1) & 1 != 0);
        let tones: Vec<f64> = on.map(|i| 18_000.0 + 375.0 * i as f64).collect();
        for _ in 0..ms * 48 {
            let sum: f64 = tones
                .iter()
                .map(|hz| (std::f64::consts::TAU * hz * n as f64 / RATE).sin())
                .sum();
            noise = noise.wrapping_mul(1_664_525).wrapping_add(1_013_904_223);
            let hiss = (noise >> 24) as f64 / 8.0 - 16.0;
            let sample = 2000.0 * sum / tones.len() as f64 + hiss;
            m.bus.per.mic.first.push_back(sample as i16);
            n += 1;
        }
    }
    run(&mut m, 2.4);
    if let Ok(folder) = std::env::var("SHOTS") {
        std::fs::write(format!("{folder}/shards-emulator.ppm"), m.bus.screen.ppm()).unwrap();
    }
    run(&mut m, 0.8);
    no_mistake(&m);
    assert_eq!(m.bus.refused, None);
    let said = m.serial();
    println!("{said}");
    let changes: Vec<&str> = said
        .lines()
        .filter(|l| l.starts_with("press ") || l.starts_with("release "))
        .map(|l| l.split(" at ").next().unwrap())
        .collect();
    let mut sorted = changes.clone();
    sorted.sort_unstable();
    let names = ["A", "B", "START", "left", "up"];
    let all = ["press", "release"].map(|what| names.map(|n| format!("{what} {n}")));
    assert_eq!(sorted, all.concat());
    assert_eq!(changes[0], "press START");
    let lines: Vec<&str> = said.lines().filter(|l| l.starts_with("load ")).collect();
    assert!(lines.len() >= 2 && lines.iter().all(|l| l.contains(" 0 samples lost")));
    // Silent: its sound would disturb the microphone
    assert!(m.take_sound().iter().all(|s| *s == 0));
}
