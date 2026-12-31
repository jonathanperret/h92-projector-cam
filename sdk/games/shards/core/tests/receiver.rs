//! The receiver with made-up sound: the tones of the remote, ramps of 3 ms, noise, clicks. No sound is played.
use shards_core::receiver::{Change, Receiver};
use std::f64::consts::TAU;

/// As the camera's microphone has it.
const RATE: f64 = 47_872.0;
const MS: f64 = RATE / 1000.0;

struct Random(u64);
impl Random {
    /// From 0 to 1
    fn next(&mut self) -> f64 {
        self.0 = self
            .0
            .wrapping_mul(6_364_136_223_846_793_005)
            .wrapping_add(1_442_695_040_888_963_407);
        (self.0 >> 11) as f64 / (1u64 << 53) as f64
    }
    fn normal(&mut self) -> f64 {
        (-2.0 * (1.0 - self.next()).ln()).sqrt() * (TAU * self.next()).cos()
    }
}

/// What the remote does from a time on, in milliseconds: is it there, and which buttons are held.
type Script<'a> = &'a [(f64, bool, u8)];

/// The sound of the remote, `loud` in all, and noise of this deviation. `clock`: how much too fast the remote is.
fn sound(script: Script, ms: f64, loud: f64, noise: f64, clock: f64, random: &mut Random) -> Vec<f64> {
    let mut gains = [0.0f64; 9];
    let samples = (0..(ms * MS) as usize).map(|n| {
        let now = script.iter().rfind(|s| n as f64 / MS >= s.0);
        let (there, held) = now.map_or((false, 0), |s| (s.1, s.2));
        let on = |i: usize| there && (i == 0 || held >> (i - 1) & 1 != 0);
        let count = (0..9).filter(|i| on(*i)).count().max(1) as f64;
        let mut sum = 0.0;
        for (i, gain) in gains.iter_mut().enumerate() {
            let to = if on(i) { 1.0 / count } else { 0.0 };
            *gain += (to - *gain).clamp(-1.0 / (3.0 * MS), 1.0 / (3.0 * MS));
            let hz = (18_000.0 + 375.0 * i as f64) * clock;
            sum += *gain * (TAU * hz * n as f64 / RATE + i as f64).sin();
        }
        loud * sum + noise * random.normal()
    });
    samples.collect()
}

struct Heard {
    receiver: Receiver,
    /// With their times in milliseconds
    changes: Vec<(f64, Change)>,
}
fn hear(sound: &[f64]) -> Heard {
    let mut receiver = Receiver::new((RATE * 1000.0) as u64);
    let mut changes = vec![];
    // Not in step with anything
    for (i, part) in sound.chunks(77).enumerate() {
        let part: Vec<i16> = part.iter().map(|s| *s as i16).collect();
        let ms = ((i + 1) * 77) as f64 / MS;
        receiver.add(&part, |c| changes.push((ms, c)));
    }
    Heard { receiver, changes }
}
/// Fails unless exactly the script's changes were heard, each within `late` ms.
fn check(what: &str, script: Script, heard: &Heard, late: f64) {
    let mut left = heard.changes.clone();
    let (mut before, mut worst) = (0, 0.0f64);
    for (at, _, held) in script {
        for button in (0..8).filter(|b| (before ^ held) >> b & 1 != 0) {
            let pressed = held >> button & 1 != 0;
            let i = left.iter().position(|(_, c)| *c == Change { button, pressed });
            let i = i.unwrap_or_else(|| panic!("{what}: {button} {pressed} at {at} not heard: {:?}", heard.changes));
            let (ms, _) = left.remove(i);
            assert!(
                ms >= *at && ms - at <= late,
                "{what}: {button} {pressed} of {at} at {ms}"
            );
            worst = worst.max(ms - at);
        }
        before = *held;
    }
    assert!(left.is_empty(), "{what}: heard as well {left:?}");
    println!("{what}: {worst:.1} ms at most, pilot {} dB", heard.receiver.pilot_db());
}

const LATE: f64 = 25.0;

#[test]
fn each_button_alone_and_with_others() {
    let mut random = Random(1);
    let mut script = vec![(100.0, true, 0)];
    let mut at = 300.0;
    let singles = (0..8).map(|b| 1 << b);
    for held in singles.chain([0b11, 0b10101, 0b1101_0110, 0xff, 0xfe, 0b0001_0110]) {
        script.extend([(at, true, held), (at + 83.0, true, 0)]);
        at += 166.0;
    }
    // Loud in a quiet room, soft in a noisy one, and full scale
    for (what, loud, noise) in [("loud", 3000.0, 5.0), ("soft", 300.0, 30.0), ("full", 32_000.0, 1.0)] {
        let heard = hear(&sound(&script, at, loud, noise, 1.0, &mut random));
        check(what, &script, &heard, LATE);
        assert!(heard.receiver.is_there());
        assert_eq!(heard.receiver.held(), 0);
    }
}

#[test]
fn a_clock_that_is_off() {
    let script = [
        (100.0, true, 0),
        (300.0, true, 1),
        (400.0, true, 0b1000_0001),
        (500.0, true, 0b1001_0010),
        (900.0, true, 0),
    ];
    for clock in [0.997, 1.003] {
        let heard = hear(&sound(&script, 1100.0, 2000.0, 20.0, clock, &mut Random(2)));
        check("clock", &script, &heard, 30.0);
    }
}

#[test]
fn noise_and_clicks_press_nothing() {
    let mut random = Random(3);
    // Without a remote: hiss of all levels, on and off
    let mut hiss = vec![];
    for i in 0..80 {
        let loud = [3.0, 300.0, 30.0, 6000.0][i % 4];
        hiss.extend((0..12_000).map(|_| loud * random.normal()));
    }
    let heard = hear(&hiss);
    assert!(heard.changes.is_empty() && !heard.receiver.is_there());
    // Clicks and hiss while one button is held, and while none is
    let script = [(100.0, true, 0), (4000.0, true, 1 << 4), (8000.0, true, 0)];
    let mut all = sound(&script, 8300.0, 2000.0, 10.0, 1.0, &mut random);
    for click in 0..60 {
        let at = ((400.0 + 130.0 * click as f64) * MS) as usize;
        if (3900.0..4100.0).contains(&(at as f64 / MS)) || at as f64 / MS > 7900.0 {
            continue;
        }
        let (loud, decay) = (1000.0 * (1 + click % 10) as f64, 20.0 * (1 << (click % 5)) as f64);
        for (i, s) in all[at..].iter_mut().take(2000).enumerate() {
            *s = (*s + loud * (-(i as f64) / decay).exp() * random.normal()).clamp(-32_768.0, 32_767.0);
        }
    }
    check("clicks", &script, &hear(&all), LATE);
}

#[test]
fn an_echo_does_not_hold_a_button() {
    let script = [
        (100.0, true, 0),
        (300.0, true, 4),
        (500.0, true, 0),
        (620.0, true, 4),
        (760.0, true, 0),
    ];
    let dry = sound(&script, 1000.0, 3000.0, 0.0, 1.0, &mut Random(4));
    // 60 dB less after 0.25 s
    let mut random = Random(5);
    let echoes: Vec<(usize, f64)> = (0..150)
        .map(|_| {
            let ms = 250.0 * random.next();
            (
                (ms * MS) as usize,
                0.15 * random.normal() * 10f64.powf(-3.0 * ms / 250.0),
            )
        })
        .collect();
    let wet: Vec<f64> = (0..dry.len())
        .map(|n| {
            let echo = |(late, gain): &(usize, f64)| n.checked_sub(*late).map_or(0.0, |i| gain * dry[i]);
            dry[n] + echoes.iter().map(echo).sum::<f64>() + 5.0 * random.normal()
        })
        .collect();
    // The echo is only 12 dB weaker after 50 ms
    check("echo", &script, &hear(&wet), 80.0);
}

#[test]
fn without_the_pilot_nothing_is_held() {
    let mut random = Random(6);
    let script = [(100.0, true, 0), (300.0, true, 9)];
    let mut all = sound(&script, 600.0, 2000.0, 10.0, 1.0, &mut random);
    let heard = hear(&all);
    assert_eq!((heard.receiver.is_there(), heard.receiver.held()), (true, 9));
    // A button's tone alone goes on
    let tone = |n: usize| 1000.0 * (TAU * 18_375.0 * n as f64 / RATE).sin();
    all.extend((0..(400.0 * MS) as usize).map(tone));
    let heard = hear(&all);
    assert_eq!((heard.receiver.is_there(), heard.receiver.held()), (false, 0));
    assert!(heard.changes.iter().all(|(ms, _)| *ms < 830.0));
    all.extend(sound(&[(0.0, true, 2)], 200.0, 2000.0, 10.0, 1.0, &mut random));
    let heard = hear(&all);
    assert_eq!((heard.receiver.is_there(), heard.receiver.held()), (true, 2));
}
