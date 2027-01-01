//! The example `sweep`: its tones and requests alone, then the app with a computer. The emulator's room has a steady
//! tone.
extern crate alloc;
use h92_app_tests::{Camera, SECOND, amplitude, built};

#[path = "../../h92/examples/sweep/tones.rs"]
mod tones;
use tones::{CEILING, Command, Lines, MOST, crc32, tone};

const RATE: f64 = tones::RATE as f64;
const VOLUME: u32 = 0xC00E_002C;

#[test]
fn a_tone_is_pure_and_fades() {
    for hz in [15_000, 18_500, 22_000] {
        let t = tone(hz, CEILING, 600);
        assert_eq!((t.len(), t[0], t[t.len() - 1]), (28_800, 0, 0));
        let steady = &t[1440..][..24_000];
        let level = amplitude(steady, hz as f64, RATE);
        assert!((level - CEILING as f64).abs() < 1.0, "{hz} Hz: {level}");
        // Nothing where people hear well. What rounding to whole numbers leaves is below 1
        for low in (500..14_000).step_by(500) {
            assert!(amplitude(steady, low as f64, RATE) < 0.5, "{low} Hz in {hz} Hz");
        }
        // It rises over 30 ms: half way after 15, and next to nothing at first
        let highest = |from: usize| t[from..from + 48].iter().map(|s| s.unsigned_abs()).max().unwrap();
        assert!(highest(0) < 10 && highest(t.len() - 48) < 10);
        assert!((450..600).contains(&highest(696)), "{}", highest(696));
    }
}
#[test]
fn never_louder_than_the_ceiling() {
    let command = Command::Tone {
        hz: 15_000,
        amplitude: CEILING,
        ms: 600,
    };
    assert_eq!(Command::of(b"t 15000 32767 600"), Some(command));
    let highest = |t: Vec<i16>| t.iter().map(|s| s.unsigned_abs()).max().unwrap() as u32;
    assert!(highest(tone(15_000, 32_767, 600)) <= CEILING);
    assert_eq!(tone(15_000, 100, 9_999).len(), 48_000);
}
#[test]
fn the_crc_is_the_usual_one() {
    let text: Vec<i16> = b"12345678"
        .chunks(2)
        .map(|b| i16::from_le_bytes([b[0], b[1]]))
        .collect();
    assert_eq!(crc32(&text), 0x9AE0_DAAF);
}
#[test]
fn what_is_no_request() {
    for line in [
        "",
        "t",
        "t 14999 9 600",
        "t 22001 9 600",
        "t 20000 9 1001",
        "t 20000 9 99",
        "t 20000 -9 600",
        "t 20000 9 600 1",
        "r 0",
        "r",
        "x",
        "q q",
    ] {
        assert_eq!(Command::of(line.as_bytes()), None, "{line}");
    }
    assert_eq!(Command::of(format!("r {}", MOST + 1).as_bytes()), None);
    assert_eq!(Command::of(b"r 14400"), Some(Command::Record(14_400)));
    let mut lines = Lines::default();
    let got: Vec<_> = b"q\nr 5\n".iter().filter_map(|b| lines.add(*b)).collect();
    assert_eq!(got, [b"q".to_vec(), b"r 5".to_vec()]);
}

/// Sends a request, and gives the answer that begins with `answer`.
fn ask(c: &mut Camera, request: &str, answer: &str) -> String {
    let from = c.said().len();
    c.m.control_out([0x41, 2, 0, 0, 0, 0], format!("{request}\n").as_bytes())
        .unwrap();
    let mut line = None;
    c.until(2 * SECOND, |c| {
        let said = c.said();
        let whole = said[from..].split_inclusive('\n').filter(|l| l.ends_with('\n'));
        line = whole.map(str::trim).find(|l| l.starts_with(answer)).map(String::from);
        line.is_some()
    });
    line.unwrap()
}

/// The app with a computer, which knows it by now.
fn app() -> Camera {
    let elf = std::fs::read(built("h92", "--example", "sweep")).unwrap();
    let mut c = Camera::with_app(None, &elf);
    c.m.power_button(false);
    c.m.plug_in_computer();
    c.m.enumerated(3.0).unwrap();
    c.until_said(2 * SECOND, "sweep 1 ready\n");
    c
}

#[test]
fn the_app_with_a_computer() {
    let mut c = app();
    // Silent by itself
    assert!(c.m.take_sound().iter().all(|s| *s == 0));

    assert_eq!(ask(&mut c, "t 20000 9999 200", "tone"), "tone 20000 1036 200");
    c.run(SECOND * 3 / 10);
    let sound = c.m.take_sound();
    assert_eq!(c.m.bus.per.sound_rate(), Some(48_000));
    assert_eq!(c.m.bus.per.latched(VOLUME) & 63, 12);
    let heard = h92_app_tests::heard(&sound);
    assert!((9_000..=9_600).contains(&heard.len()), "{}", heard.len());
    assert!((amplitude(&heard[2400..][..4800], 20_000.0, RATE) - 1036.0).abs() < 2.0);

    // The samples, as the computer reads them
    let line = ask(&mut c, "r 4800", "recorded");
    let n: Vec<i64> = line.split(' ').skip(1).map(|n| n.parse().unwrap()).collect();
    assert_eq!(
        (n[1], n[2], n[3], n[4], n[5]),
        (4800, 47_872_340, 0, -8192, 8192),
        "{line}"
    );
    let at = (n[0] as u32).to_le_bytes();
    c.m.control_out([0x41, 0x14, 0, 0, 0, 0], &at).unwrap();
    let mut bytes = vec![];
    for (place, length) in [(0u8, [0, 16]), (16, [0, 16]), (32, [0x80, 5])] {
        let part =
            c.m.control_in([0xC1, 0x15, place, 0, 0, 0, length[0], length[1]])
                .unwrap();
        bytes.extend(part);
    }
    let samples: Vec<i16> = bytes.chunks(2).map(|b| i16::from_le_bytes([b[0], b[1]])).collect();
    assert_eq!((samples.len(), crc32(&samples) as i64), (4800, n[7]));
    // The emulated tone comes back every 16 samples at any rate: none is missing or doubled, between the blocks either
    assert!(samples.contains(&8192) && samples.windows(17).all(|w| w[0] == w[16]));

    assert_eq!(ask(&mut c, "t 1000 9 200", "refused"), "refused");
    // The computer goes in the middle of a tone: silence
    ask(&mut c, "t 20000 100 1000", "tone");
    c.run(SECOND / 10);
    c.m.bus.per.sys.power &= !(1 << 2);
    c.run(SECOND / 10);
    c.m.take_sound();
    c.run(SECOND / 5);
    assert!(c.m.take_sound().iter().all(|s| *s == 0));
}

/// `remote.py leave` in the middle of a tone: silence, and a loader for the computer, since there is no home.
#[test]
fn leaves_when_asked() {
    let mut c = app();
    ask(&mut c, "t 20000 100 1000", "tone");
    c.m.control_out([0x41, 3, 1, 0, 0, 0], &[]).unwrap();
    assert!(c.m.usb_until(1.0, |m| m.bus.per.usb.host.device.is_none()).unwrap());
    c.m.take_sound();
    let loader = c.m.enumerated(3.0).unwrap();
    assert_eq!(loader.strings[1].as_deref(), Some("H92 loader"));
    assert!(c.m.take_sound().iter().all(|s| *s == 0));
}
