//! The example `chat` and `tools/letters/phone/decoder.js`: each hears what the other sends. No sound is played.
extern crate alloc;
use h92_app_tests::{Camera, SECOND, built};
use std::io::Write;
use std::process::{Command, Stdio};

#[path = "../../h92/examples/chat/code.rs"]
#[allow(dead_code)] // What only the app uses
mod code;
use code::{Decoder, Heard, LETTERS, Player};

const OK: u32 = 1;
const RIGHT: u32 = 8;

/// Runs a line of JavaScript with the phone's code, `x` being these samples.
fn node(program: &str, x: &[f32]) -> Vec<u8> {
    let start = "const {LETTERS,Decoder,samples}=require(process.argv[1]),b=require('fs').readFileSync(0),
        x=new Float32Array(b.buffer.slice(b.byteOffset,b.byteOffset+b.length));";
    let page = concat!(env!("CARGO_MANIFEST_DIR"), "/../../tools/letters/phone/decoder.js");
    let mut node = Command::new("node")
        .args(["-e", &format!("{start}{program}"), page])
        .stdin(Stdio::piped())
        .stdout(Stdio::piped())
        .spawn()
        .unwrap();
    let bytes: Vec<u8> = x.iter().flat_map(|s| s.to_le_bytes()).collect();
    node.stdin.take().unwrap().write_all(&bytes).unwrap();
    let done = node.wait_with_output().unwrap();
    assert!(done.status.success());
    done.stdout
}
/// What the phone hears: letters, and before them the slots and the lowest tone where these change.
fn phone(sound: &[f32]) -> String {
    let program = "const d=new Decoder(48000),r=[]; for(let i=0;i<x.length;i+=960) r.push(...d.add(x.subarray(i,i+960)))
        let was; process.stdout.write(r.map(h=>{const n=h.slot+' '+h.lowest,t=(n===was?'':`[${n}]`)+(h.letter??'~'); was=n; return t}).join(''))";
    String::from_utf8(node(program, sound)).unwrap()
}
/// The phone's samples of a text, at full scale.
fn sent(text: &str, lowest: f64, slot_ms: u32) -> Vec<f64> {
    let program = format!(
        "process.stdout.write(Buffer.concat([...{text:?}].map(c=>Buffer.from(samples(c,{lowest},48000,{slot_ms}/1000).buffer))))"
    );
    let floats = node(&program, &[]);
    let floats = floats.chunks(4);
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

/// What the camera hears of a sound, with echoes of 0.4 after so many ms, 26 dB above the noise in 40 Hz.
fn camera(sound: &[f64], echoes: &[usize], random: &mut Random) -> Vec<Heard> {
    let deviation = (300f64 * 300.0 / 2.0 / 400.0 / 40.0 * 24_000.0).sqrt();
    let (mut decoder, mut all) = (Decoder::new(48_000_000), vec![]);
    let start = 80_000 + (480.0 * random.next()) as usize;
    let at = |n: usize| sound.get(n).copied().unwrap_or(0.0);
    let samples: Vec<i16> = (0..start + sound.len() + 48_000)
        .map(|n| {
            let tone = n.checked_sub(start).map_or(0.0, at);
            let echo = |ms| n.checked_sub(start + 48 * ms).map_or(0.0, at);
            let echo: f64 = echoes.iter().map(|ms| echo(*ms)).sum();
            (300.0 * (tone + 0.4 * echo) + deviation * random.normal()) as i16
        })
        .collect();
    samples.chunks(333).for_each(|part| decoder.add(part, |h| all.push(h)));
    all
}
fn right(text: &str, lowest: f64, slot_ms: u32) -> Vec<Heard> {
    let heard = |l| Heard {
        letter: Some(l),
        lowest: (10.0 * lowest) as u32,
        slot_ms,
    };
    text.bytes().map(heard).collect()
}

/// Every letter; and echoes in slow letters, which look like fast ones.
#[test]
fn from_the_phone() {
    let mut random = Random(1);
    let all = std::str::from_utf8(LETTERS).unwrap();
    let heard = camera(&sent(all, 18_187.5, 30), &[12], &mut random);
    assert_eq!(heard, right(all, 18_187.5, 30));
    let mut wrong = 0;
    for (lowest, slot, echoes) in [
        (13_687.5, 60, &[30][..]),
        (13_687.5, 60, &[18]),
        (16_687.5, 40, &[8]),
        (18_187.5, 20, &[8, 12, 18]),
        (18_187.5, 20, &[12]),
        (18_187.5, 15, &[12, 18]),
        (18_187.5, 15, &[12]),
        (18_187.5, 10, &[4]),
        (18_187.5, 5, &[2]),
    ] {
        let text = "THE 7 FOXES";
        let heard = camera(&sent(text, lowest, slot), echoes, &mut random);
        let same = heard == right(text, lowest, slot);
        let letters: Vec<_> = heard
            .iter()
            .map(|h| (h.letter.map_or('~', char::from), h.slot_ms))
            .collect();
        println!("slots of {slot} ms, echoes of {echoes:?} ms: {same}");
        if !same {
            println!("{letters:?}");
            wrong += 1;
        }
    }
    assert_eq!(wrong, 0);
}
#[test]
fn noise_alone_gives_no_letters() {
    assert_eq!(camera(&vec![0.0; 20 * 48_000], &[], &mut Random(2)), []);
}

/// All speeds one after the other.
#[test]
fn to_the_phone() {
    let (mut random, mut sound) = (Random(3), vec![0i16; 80_000]);
    let mut right = String::new();
    for slot in [120, 90, 60, 40, 30, 20, 15, 10, 5] {
        let text = if slot > 30 { "H9" } else { "CAMERA" };
        let mut part = vec![0; text.len() * 12 * 48 * slot as usize + 20_000];
        assert!(!Player::new(text.as_bytes(), slot, 1036).fill(&mut part));
        sound.extend(part);
        right += &format!("[{slot} 18187.5]{text}");
    }
    sound.extend([0; 48_000]);
    let noisy = sound
        .iter()
        .map(|s| (*s as f64 + 60.0 * random.normal()) as f32 / 32_768.0);
    assert_eq!(phone(&noisy.collect::<Vec<_>>()), right);
}

/// In the emulator: silent before the key, then a line that the phone hears. A second line is stopped.
#[test]
fn the_app_sends() {
    let elf = std::fs::read(built("h92", "--example", "chat")).unwrap();
    let mut c = Camera::with_app(None, &elf);
    c.m.bus.per.dac.kept = usize::MAX;
    c.m.power_key(false);
    c.until_said(2 * SECOND, "listens\n");
    let press = |c: &mut Camera, key: u32| {
        c.m.hold(Some(key));
        c.run(SECOND / 10);
        c.m.hold(None);
        c.run(SECOND / 10);
    };
    for _ in 0..5 {
        press(&mut c, RIGHT);
    }
    assert!(c.m.take_sound().iter().all(|s| *s == 0));
    press(&mut c, OK);
    let line = |c: &Camera| {
        let said = c.said();
        said.lines()
            .filter_map(|l| l.strip_prefix("sends: "))
            .next_back()
            .unwrap()
            .to_string()
    };
    let text = line(&c);
    c.run(4 * SECOND);
    let sound = c.m.take_sound();
    assert!(sound.iter().all(|s| s.unsigned_abs() <= 1037));
    let mut random = Random(4);
    let mut noise = |n: usize| (0..n).map(|_| 60.0 * random.normal()).collect::<Vec<_>>();
    let mut heard = noise(80_000);
    heard.extend(sound.iter().zip(noise(sound.len())).map(|(s, n)| *s as f64 + n));
    heard.extend(noise(48_000));
    let heard: Vec<f32> = heard.iter().map(|s| (s / 32_768.0) as f32).collect();
    assert_eq!(phone(&heard), format!("[10 18187.5]{text}\n"));

    press(&mut c, OK);
    assert_ne!(line(&c), text);
    press(&mut c, OK);
    c.until_said(SECOND, "stopped\n");
    c.run(SECOND / 5);
    c.m.take_sound();
    c.run(SECOND / 2);
    assert!(c.m.take_sound().iter().all(|s| *s == 0));
    println!("{}", c.said());
    let loads = c.said().lines().filter(|l| l.starts_with("load")).count();
    let good = c.said().lines().filter(|l| l.ends_with(" 0 samples lost")).count();
    assert_eq!(loads, good);
}
