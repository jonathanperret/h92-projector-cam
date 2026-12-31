//! The example `letters`: what the Mac's program makes, through a room, into the camera's decoder. No sound is played.
extern crate alloc;
use h92_app_tests::{Camera, SECOND, amplitude, built};
use std::process::Command;

#[path = "../../h92/examples/letters/code.rs"]
mod code;
use code::{Decoder, LETTERS};

const MAC: f64 = 48_000.0;
/// What the camera's clock gives, in thousandths
const CAMERA: u64 = 47_872_340;
/// The bandwidth in which the noise was measured
const BAND: f64 = 40.0;

/// `tools/letters/letters.py`, at full scale.
fn made(text: &str) -> Vec<f64> {
    const PROGRAM: &str = "import sys; sys.path.insert(0,sys.argv[1]); import letters
sys.stdout.buffer.write(letters.samples(sys.argv[2],0).tobytes())";
    let tools = concat!(env!("CARGO_MANIFEST_DIR"), "/../../tools/letters");
    let done = Command::new("python3")
        .args(["-Bc", PROGRAM, tools, text])
        .output()
        .unwrap();
    assert!(done.status.success(), "{}", String::from_utf8_lossy(&done.stderr));
    let floats = done.stdout.chunks(4);
    floats
        .map(|b| f32::from_le_bytes(b.try_into().unwrap()) as f64)
        .collect()
}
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
        (-2.0 * (1.0 - self.next()).ln()).sqrt() * (std::f64::consts::TAU * self.next()).cos()
    }
}
/// The value between two samples, by the samples around it.
fn between(s: &[f64], at: f64) -> f64 {
    let middle = at.floor() as i64;
    let near = (middle - 23..=middle + 24).filter(|i| (0..s.len() as i64).contains(i));
    near.map(|i| {
        let x = std::f64::consts::PI * (at - i as f64);
        let sinc = if x.abs() < 1e-9 { 1.0 } else { x.sin() / x };
        s[i as usize] * sinc * (0.5 + 0.5 * (x / 24.5).cos())
    })
    .sum()
}
/// At the camera, after `start` seconds: an echo, and the camera's own clock, 0.01 percent off.
fn room(sound: &[f64], start: f64) -> Vec<f64> {
    let rate = CAMERA as f64 / 1000.0 * 1.0001;
    let count = ((sound.len() as f64 / MAC + start + 0.5) * rate) as usize;
    let at = |n: usize| (n as f64 / rate - start) * MAC;
    (0..count)
        .map(|n| between(sound, at(n)) + 0.5 * between(sound, at(n) - 0.023 * MAC))
        .collect()
}
/// What the decoder hears of it, at an amplitude of 30, with a noise that is `db` below the tones, in 40 Hz; and the converter
/// settles first.
fn heard(sound: &[f64], db: f64, random: &mut Random) -> String {
    const TONE: f64 = 30.0;
    let density = TONE * TONE / 2.0 / 10f64.powf(db / 10.0) / BAND;
    let deviation = (density * CAMERA as f64 / 2000.0).sqrt();
    let samples: Vec<i16> = sound
        .iter()
        .enumerate()
        .map(|(n, s)| {
            let settling = 11_000.0 * (-(n as f64) / 2000.0).exp();
            (250.0 + settling + TONE * s + deviation * random.normal()).round() as i16
        })
        .collect();
    let (mut decoder, mut text) = (Decoder::new(CAMERA), String::new());
    for part in samples.chunks(333) {
        decoder.add(part, |l| text.push(l.map_or('~', |l| l as char)));
    }
    text
}

#[test]
fn from_the_mac_to_the_camera() {
    let all = std::str::from_utf8(LETTERS).unwrap();
    let sound = made(all);
    assert_eq!(sound.len(), 64 * 12 * 2880);
    // Nothing lower than the tones: no clicks
    for slot in sound.chunks(2880).take(11) {
        for hz in (100..17_500).step_by(100) {
            assert!(amplitude_of(slot, hz as f64) < 0.001, "{hz} Hz");
        }
    }
    let mut random = Random(1);
    let start = 1.6 + random.next();
    let sound = room(&sound, start);
    assert_eq!(heard(&sound, 10.0, &mut random), all);
    for db in [7.0, 4.0] {
        let (mut wrong, mut damaged, mut missed) = (0, 0, 0);
        for _ in 0..3 {
            // Damaged ones are marked, and none is wrong
            let text = heard(&sound, db, &mut random);
            damaged += text.matches('~').count();
            missed += 64 - text.len().min(64);
            if text.len() == 64 {
                wrong += text
                    .chars()
                    .zip(all.chars())
                    .filter(|(a, b)| a != b && *a != '~')
                    .count();
            }
        }
        println!("{db} dB: of 192 letters {wrong} wrong, {damaged} damaged, {missed} missed");
        assert_eq!(wrong, 0);
    }
}
fn amplitude_of(s: &[f64], hz: f64) -> f64 {
    let s: Vec<i16> = s.iter().map(|s| (s * 32_767.0).round() as i16).collect();
    amplitude(&s, hz, MAC) / 32_767.0
}

/// Four minutes of noise.
#[test]
fn noise_alone_gives_no_letters() {
    let silence = vec![0.0; 240 * 47_872];
    let text = heard(&silence, 10.0, &mut Random(2));
    assert_eq!(text, "");
}

/// The emulator's room has a tone of 3 kHz at this rate: no letters, no sample is lost, and the app is silent.
#[test]
fn the_app_listens() {
    let elf = std::fs::read(built("h92", "--example", "letters")).unwrap();
    let mut c = Camera::with_app(None, &elf);
    c.m.power_key(false);
    c.until_said(2 * SECOND, "listens\n");
    c.run(3 * SECOND);
    assert!(c.said().ends_with("listens\n"), "{}", c.said());
    assert!(c.m.take_sound().iter().all(|s| *s == 0));
}
