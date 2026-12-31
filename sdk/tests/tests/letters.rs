//! The example `letters` and `tools/letters/page.html`: both ends talk to each other through a room. No sound is played.
extern crate alloc;
use h92_app_tests::{Camera, SECOND, amplitude, built};
use std::io::{Read, Write};
use std::process::{Command, Stdio};

#[path = "../../h92/examples/letters/code.rs"]
mod code;
use code::{Decoder, Frame, Heard, LETTERS, Player, Receiver};

const MAC: f64 = 48_000.0;
/// What the camera's clock gives, in thousandths
const CAMERA: u64 = 47_872_340;
/// The bandwidth in which the noise was measured
const BAND: f64 = 40.0;
/// The amplitude of the tones where they are heard
const TONE: f64 = 30.0;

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
    let near = (middle - 15..=middle + 16).filter(|i| (0..s.len() as i64).contains(i));
    near.map(|i| {
        let x = std::f64::consts::PI * (at - i as f64);
        let sinc = if x.abs() < 1e-9 { 1.0 } else { x.sin() / x };
        s[i as usize] * sinc * (0.5 + 0.5 * (x / 16.5).cos())
    })
    .sum()
}
/// `seconds` at the other end: the sound from `start` on, its echo, and the clocks 0.02 percent off. Then noise that is `db` below
/// the tones, in 40 Hz.
fn room(sound: &[f64], from: f64, to: f64, start: f64, seconds: f64, db: f64, random: &mut Random) -> Vec<f64> {
    let density = TONE * TONE / 2.0 / 10f64.powf(db / 10.0) / BAND;
    let deviation = (density * to / 2.0).sqrt();
    let rate = to * 1.0002;
    (0..(seconds * to) as usize)
        .map(|n| {
            let at = (n as f64 / rate - start) * from;
            let heard = between(sound, at) + 0.5 * between(sound, at - 0.023 * from);
            250.0 + TONE * heard + deviation * random.normal()
        })
        .collect()
}
fn whole(samples: &[f64]) -> Vec<i16> {
    samples.iter().map(|s| s.round() as i16).collect()
}
/// A frame as the camera plays it, at full scale.
fn played(frame: &Frame) -> Vec<f64> {
    let mut player = Player::new(frame, &code::TO_COMPUTER, 1000);
    let mut all = vec![];
    loop {
        let mut block = [0i16; 480];
        let more = player.fill(&mut block);
        all.extend(block.map(|s| s as f64 / 1000.0));
        if !more {
            return all;
        }
    }
}

/// What goes wrong with one transmission
#[derive(Clone, Copy, Debug, PartialEq)]
enum Fault {
    None,
    /// The camera hears nothing of it
    Lost,
    /// So many seconds of loud noise in the frame
    Burst(f64),
    /// The confirmation is not heard
    Unconfirmed,
}
#[derive(Debug, Default)]
struct Talk {
    shown: String,
    /// What the page says: state, from, to and try
    said: Vec<String>,
    /// From the first tone to the last confirmation
    seconds: f64,
    damaged: usize,
    confirmations: usize,
    page_sound: Vec<f64>,
}

/// The page sends a text to the camera; the page's own code runs in node.
fn talk(text: &str, to_camera: f64, to_page: f64, faults: &[Fault], seed: u64) -> Talk {
    const PROGRAM: &str = r#"
const fs=require('fs'),html=fs.readFileSync(process.argv[1],'utf8'),code=html.split('<script>')[1].split("if(typeof document")[0]
const {converse,readable}=new Function(code+';return {converse,readable}')()
const put=(n,b)=>{const h=Buffer.alloc(4); h.writeUInt32LE(n); let all=Buffer.concat([h,b]),at=0; while(at<all.length) at+=fs.writeSync(1,all,at)}
const get=n=>{const b=Buffer.alloc(n); let at=0; while(at<n) at+=fs.readSync(0,b,at,n-at); return b}
const seconds=s=>{const b=Buffer.alloc(8); b.writeDoubleLE(s); return b}
converse(readable(process.argv[2]),{number:63},{rate:48000,stopped:()=>false,tell:(...a)=>put(3,Buffer.from(a.join(' ').padEnd(32))),
  play:async s=>put(0,Buffer.concat([seconds(s.length),Buffer.from(s.buffer)])),pause:async s=>put(1,seconds(s)),
  hear:async(s,take)=>{put(2,seconds(s)); const n=Math.floor(s*48000),b=get(4*n),all=new Float32Array(b.buffer,b.byteOffset,n)
    let at=0,good=false; while(at<n&&!good) good=take(all.subarray(at,at+=128)); put(1,seconds(at/48000)); return good}}).then(()=>put(4,Buffer.alloc(0)))"#;
    let page = concat!(env!("CARGO_MANIFEST_DIR"), "/../../tools/letters/page.html");
    let mut node = Command::new("node")
        .args(["-e", PROGRAM, page, text])
        .stdin(Stdio::piped())
        .stdout(Stdio::piped())
        .spawn()
        .unwrap();
    let (mut to, mut from) = (node.stdin.take().unwrap(), node.stdout.take().unwrap());
    let mut bytes = |n: usize| {
        let mut b = vec![0; n];
        from.read_exact(&mut b).unwrap();
        b
    };
    let camera = CAMERA as f64 / 1000.0;
    let (mut random, mut talk) = (Random(seed), Talk::default());
    let (mut decoder, mut receiver) = (Decoder::new(&code::TO_CAMERA, CAMERA), Receiver::default());
    decoder.add(
        &whole(&room(&[], MAC, camera, 0.0, 1.6, to_camera, &mut random)),
        |_| {},
    );
    let (mut answer, mut own, mut count) = (vec![], vec![], 0);
    loop {
        let what = u32::from_le_bytes(bytes(4).try_into().unwrap());
        match what {
            0 => {
                let n = f64::from_le_bytes(bytes(8).try_into().unwrap()) as usize;
                let floats = bytes(4 * n);
                let floats = floats.chunks(4).map(|b| f32::from_le_bytes(b.try_into().unwrap()));
                let mut sound: Vec<f64> = floats.map(|s| s as f64).collect();
                let seconds = n as f64 / MAC;
                talk.seconds += seconds;
                let fault = faults.get(count).copied().unwrap_or(Fault::None);
                count += 1;
                let start = 0.2 + 0.05 * random.next();
                let there: &[f64] = if fault == Fault::Lost { &[] } else { &sound };
                let mut heard = room(there, MAC, camera, start, seconds + 0.4, to_camera, &mut random);
                if let Fault::Burst(length) = fault {
                    let from = (start + 0.45 * (seconds - length)) * camera;
                    for s in &mut heard[from as usize..][..(length * camera) as usize] {
                        *s += 3000.0 * random.normal();
                    }
                }
                answer.clear();
                let mut frames = vec![];
                for part in whole(&heard).chunks(333) {
                    decoder.add(part, |h| match h {
                        Heard::Whole(frame) => frames.push(frame),
                        Heard::Damaged => talk.damaged += 1,
                        Heard::Begin => {}
                    });
                }
                for frame in frames {
                    let (confirmation, letters) = receiver.take(frame).unwrap();
                    talk.shown += &String::from_utf8(letters.unwrap_or_default()).unwrap();
                    talk.confirmations += 1;
                    if fault != Fault::Unconfirmed {
                        answer = played(&confirmation);
                    }
                }
                own = sound.split_off(n - n.min(24_000));
                talk.page_sound = sound;
            }
            1 => talk.seconds += f64::from_le_bytes(bytes(8).try_into().unwrap()),
            2 => {
                let seconds = f64::from_le_bytes(bytes(8).try_into().unwrap());
                // The browser's delays: its own sound is still in the room for that time, and 20 dB louder
                let late = 0.05 + 0.35 * random.next();
                let start = late + 0.01 * code::GAP as f64;
                let mut heard = room(&answer, MAC, MAC, start, seconds + 0.001, to_page, &mut random);
                let tail = own.len() - (late * MAC) as usize;
                for (i, s) in own[tail..].iter().enumerate() {
                    heard[i] += 10.0 * TONE * s;
                    heard[i + 1104] += 5.0 * TONE * s;
                }
                let n = (seconds * MAC).floor() as usize;
                let floats = whole(&heard[..n]).into_iter();
                let sent: Vec<u8> = floats.flat_map(|s| (s as f32 / 32_768.0).to_le_bytes()).collect();
                to.write_all(&sent).unwrap();
            }
            3 => talk.said.push(String::from_utf8(bytes(32)).unwrap().trim().into()),
            _ => break,
        }
    }
    assert!(node.wait().unwrap().success());
    talk
}

/// For choosing among settings: how often a frame gets through, and how fast a text is.
#[test]
#[ignore]
fn rates() {
    let number = |name: &str, or: f64| std::env::var(name).map_or(or, |v| v.parse().unwrap());
    let (down, up) = (number("DOWN", 10.0), number("UP", 9.0));
    let text: String = "THE QUICK BROWN FOX JUMPS OVER THE LAZY DOG 0123456789 ".repeat(2);
    for length in [20, 100] {
        let (mut seconds, mut sent, mut damaged, mut confirmed, mut good) = (0.0, 0, 0, 0, 0);
        let runs = number("RUNS", 10.0) as u64;
        for seed in 0..runs {
            let text = format!("{}\n", &text[..length]);
            let t = talk(&text, down, up, &[], seed + 100);
            seconds += t.seconds;
            sent += t.said.iter().filter(|s| s.starts_with("sending")).count();
            damaged += t.damaged;
            confirmed += t.confirmations;
            good += (t.shown == text) as usize;
            assert!(text.starts_with(&t.shown), "{:?}", t.shown);
        }
        println!(
            "{length} letters, {down} and {up} dB: {:.1} s, {:.1} letters a second; {sent} frames sent, {damaged} damaged, {confirmed} \
             confirmed; {good} of {runs} right",
            seconds / runs as f64,
            (length as u64 * runs) as f64 / seconds
        );
    }
}

/// Two frames, with something wrong with each transmission but the last ones. The first noise is short enough for the check words;
/// the second is not.
#[test]
fn a_text_gets_through_once() {
    use Fault::*;
    let text = std::str::from_utf8(&LETTERS[..60]).unwrap();
    let faults = [Lost, Burst(3.0), Unconfirmed, None, Burst(0.5)];
    let t = talk(text, 10.0, 6.0, &faults, 1);
    assert_eq!(t.shown, text, "{:?}", t.said);
    let mut said = vec![];
    for n in 1..5 {
        said.extend([format!("sending 0 52 {n}"), format!("waiting 0 52 {n}")]);
    }
    said.extend(
        [
            "received 0 52 0",
            "sending 52 60 1",
            "waiting 52 60 1",
            "received 52 60 0",
        ]
        .map(String::from),
    );
    assert_eq!(t.said, said);
    assert_eq!((t.damaged, t.confirmations), (1, 3));
    // Nothing that is lower than the tones, so no clicks
    let answer = played(&Frame {
        kind: code::CONFIRMATION,
        number: 9,
        letters: vec![],
    });
    for (sound, slot) in [(&t.page_sound, 1440), (&answer, 2880)] {
        for part in sound.chunks_exact(slot).step_by(7) {
            let part: Vec<i16> = part.iter().map(|s| (s * 32_767.0) as i16).collect();
            for hz in (100..16_000).step_by(200) {
                assert!(amplitude(&part, hz as f64, MAC) < 60.0, "{hz} Hz");
            }
        }
    }
}

#[test]
fn says_that_nobody_answers() {
    let t = talk("YO", 10.0, 6.0, &[Fault::Lost; 4], 2);
    assert_eq!((t.shown.as_str(), t.confirmations), ("", 0));
    assert_eq!(t.said.last().unwrap(), "lost 0 2 4");
}

/// Two minutes of noise.
#[test]
fn noise_alone_gives_nothing() {
    let (mut random, mut decoder) = (Random(2), Decoder::new(&code::TO_CAMERA, CAMERA));
    for _ in 0..12_000 {
        let noise: Vec<i16> = (0..479).map(|_| (100.0 * random.normal()) as i16).collect();
        decoder.add(&noise, |h| panic!("{h:?}"));
    }
}

/// In the emulator: the app is silent, shows a frame, confirms it, and is silent again. No sample is lost.
#[test]
fn the_app_answers() {
    let elf = std::fs::read(built("h92", "--example", "letters")).unwrap();
    let mut c = Camera::with_app(None, &elf);
    let sent = Frame {
        kind: code::TEXT,
        number: 5,
        letters: vec![8, 9, 63],
    };
    // In the camera's own time, its slots are as long as those of the computer
    let mut player = Player::new(&sent, &code::TO_CAMERA, 300);
    let mut sound = vec![0i16; 82 * 1440];
    player.fill(&mut sound);
    let sound: Vec<f64> = sound.iter().map(|s| *s as f64 / TONE).collect();
    let mut random = Random(4);
    let heard = room(&sound, MAC, CAMERA as f64 / 1000.0, 2.0, 9.0, 30.0, &mut random);
    c.m.bus.per.mic.first = whole(&heard).into();
    c.m.bus.per.dac.kept = usize::MAX;
    c.m.power_key(false);
    c.until_said(6 * SECOND, "frame 5: \"HI\\n\"\n");
    assert!(c.m.take_sound().iter().all(|s| *s == 0));
    c.run(7 * SECOND / 2);
    println!("{}", c.said());
    let loads = c.said().lines().filter(|l| l.starts_with("load")).count();
    let good = c.said().lines().filter(|l| l.ends_with(" %, 0 samples lost")).count();
    assert!(loads > 4 && good == loads, "{}", c.said());

    let answer = c.m.take_sound();
    assert!(answer.iter().all(|s| s.unsigned_abs() <= 330));
    assert!(answer[answer.len() - 4800..].iter().all(|s| *s == 0));
    let mut decoder = Decoder::new(&code::TO_COMPUTER, 48_000_000);
    let mut frames = vec![];
    let mut noise = |n: usize| (0..n).map(|_| (20.0 * random.normal()) as i16).collect::<Vec<_>>();
    decoder.add(&noise(100_000), |_| {});
    let answer: Vec<i16> = answer.iter().zip(noise(answer.len())).map(|(a, n)| a + n).collect();
    decoder.add(&answer, |h| frames.push(h));
    let confirmation = Frame {
        kind: code::CONFIRMATION,
        number: 5,
        letters: vec![],
    };
    assert_eq!(frames, [Heard::Begin, Heard::Whole(confirmation)]);
}
