//! The example `letters`: what the Mac's program makes, through a room, into the camera's decoder. No sound is played.
extern crate alloc;
use h92_app_tests::{Camera, SECOND, amplitude, built};
use std::process::Command;

#[path = "../../h92/examples/letters/code.rs"]
mod code;
use code::{Decoder, Heard, LETTERS, SHIFTS, SLOTS};

const MAC: f64 = 48_000.0;
/// What the camera's clock gives, in thousandths
const CAMERA: u64 = 47_872_340;
/// The bandwidth in which the noise was measured
const BAND: f64 = 40.0;

/// `tools/letters/letters.py`, at full scale, with this lowest tone and these slots.
fn made(text: &str, lowest: f64, slot_ms: u32) -> Vec<f64> {
    const PROGRAM: &str = "import sys; sys.path.insert(0,sys.argv[1]); import letters
low,slot=map(float,sys.argv[3:])
sys.stdout.buffer.write(letters.samples(sys.argv[2],0,lowest=low,slot=slot/1000).tobytes())";
    let tools = concat!(env!("CARGO_MANIFEST_DIR"), "/../../tools/letters");
    let done = Command::new("python3")
        .args(["-Bc", PROGRAM, tools, text, &lowest.to_string(), &slot_ms.to_string()])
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
fn heard(sound: &[f64], db: f64, random: &mut Random) -> Vec<Heard> {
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
    let (mut decoder, mut all) = (Decoder::new(CAMERA), vec![]);
    for part in samples.chunks(333) {
        decoder.add(part, |h| all.push(h));
    }
    all
}
/// The letters alone, `~` for a damaged one.
fn text(heard: &[Heard]) -> String {
    heard.iter().map(|h| h.letter.map_or('~', |l| l as char)).collect()
}

/// All letters as the camera has got them already; nothing lower than the tones is sent, so there are no clicks.
#[test]
fn from_the_mac_to_the_camera() {
    let all = std::str::from_utf8(LETTERS).unwrap();
    let sound = made(all, 18_187.5, 60);
    assert_eq!(sound.len(), 64 * 12 * 2880);
    for slot in sound.chunks(2880).take(11) {
        let slot: Vec<i16> = slot.iter().map(|s| (s * 32_767.0).round() as i16).collect();
        for hz in (100..17_500).step_by(200) {
            assert!(amplitude(&slot, hz as f64, MAC) < 33.0, "{hz} Hz");
        }
    }
    let heard = heard(&room(&sound, 2.3), 10.0, &mut Random(1));
    assert_eq!(text(&heard), all);
    assert!(heard.iter().all(|h| (h.lowest, h.slot_ms) == (181_875, 60)));
}

/// Each length of the slots, at places of the lowest tone all over the range, one after the other in the same sound.
#[test]
fn follows_frequency_and_speed() {
    let mut random = Random(3);
    for (slot, db) in SLOTS.iter().zip([16.0, 13.0, 10.0, 10.0, 10.0]) {
        let slot = 10 * *slot as u32;
        let (mut sound, mut right) = (vec![], vec![]);
        for shift in (0..SHIFTS).step_by(4) {
            let lowest = 3187.5 + 750.0 * shift as f64;
            let part = [b'A', b'8', LETTERS[3 * shift + 2]];
            sound.extend(made(std::str::from_utf8(&part).unwrap(), lowest, slot));
            right.extend(part.map(|l| Heard {
                letter: Some(l),
                lowest: (10.0 * lowest) as u32,
                slot_ms: slot,
            }));
        }
        let heard = heard(&room(&sound, 1.6 + random.next()), db, &mut random);
        let good = right.iter().filter(|r| heard.contains(r)).count();
        println!(
            "slots of {slot} ms, {db} dB: {good} of {}, {}",
            right.len(),
            text(&heard)
        );
        let wrong = |h: &&Heard| h.letter.is_some() && !right.contains(h);
        assert_eq!(heard.iter().find(wrong), None);
        assert!(good + 1 >= right.len());
    }
}

/// Two minutes of noise.
#[test]
fn noise_alone_gives_no_letters() {
    let silence = vec![0.0; 120 * 47_872];
    assert_eq!(heard(&silence, 10.0, &mut Random(2)), []);
}

/// The emulator's room has a tone of 3 kHz at this rate: no letters, no sample is lost, and the app is silent.
#[test]
fn the_app_listens() {
    let elf = std::fs::read(built("h92", "--example", "letters")).unwrap();
    let mut c = Camera::with_app(None, &elf);
    c.m.power_key(false);
    c.until_said(2 * SECOND, "listens\n");
    c.run(4 * SECOND);
    println!("{}", c.said());
    let said = c.said();
    let after = said.split_once("listens\n").unwrap().1;
    assert!(
        after.lines().count() >= 2 && after.lines().all(|l| l.ends_with(" %, 0 samples lost")),
        "{after}"
    );
    assert!(c.m.take_sound().iter().all(|s| *s == 0));
}
