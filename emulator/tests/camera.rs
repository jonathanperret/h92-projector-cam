//! Camera and Video with the test picture in front of the image sensor, then Album.
use h92emu::cardimage;
use h92emu::image;
use h92emu::machine::{Machine, Stop};
use h92emu::periph::adc::BUTTONS;
use h92emu::periph::sdc::Card;
use h92emu::periph::CYCLES_PER_INSTRUCTION;

const NEXT: u32 = 8;
const OK: u32 = 1;
const SHUTTER: u32 = 12;

struct Camera(Machine);

impl Camera {
    /// At the home menu, with an empty card
    fn on() -> Self {
        let load = |f: &str| image::load(&image::dumps_dir().join(f)).unwrap();
        let mut m = Machine::from_reset(load("bootrom.bin"), load("flash.bin"));
        let id = load("flash-identity.bin");
        m.bus.per.flash.set_identity(&id).unwrap();
        m.bus.per.sdc.card = Some(Card::new(cardimage::with_files(&[]).unwrap()));
        m.bus.per.sys.power = 1;
        let mut c = Camera(m);
        // In steps, since the clock changes at start-up
        for _ in 0..40 {
            c.wait(0.03);
        }
        c.0.bus.per.sys.power = 0;
        c.wait(3.2);
        c
    }
    fn wait(&mut self, seconds: f64) {
        let n = seconds * self.0.bus.per.sys.cpu_hz() as f64 / CYCLES_PER_INSTRUCTION as f64;
        assert_eq!(self.0.run(n as u64, &[], |_| ()), Stop::Limit);
    }
    fn press(&mut self, codes: &[u32]) {
        for code in codes {
            self.0.bus.per.adc.button = BUTTONS.iter().position(|b| b == code);
            self.wait(0.15);
            self.0.bus.per.adc.button = None;
            self.wait(1.5);
        }
    }
    fn home(&mut self) {
        self.0.bus.per.sys.power = 1;
        self.wait(0.15);
        self.0.bus.per.sys.power = 0;
        self.wait(1.5);
    }
    /// The colour bars, the band under them and the grey ramp, where nothing is drawn over them
    fn shows_the_test_picture(&self) {
        let s = &self.0.bus.screen;
        let rgba = s.rgba();
        for (x, y, colour) in [
            (60, 90, [255, 255, 0]),
            (100, 90, [0, 255, 255]),
            (140, 90, [0, 255, 0]),
            (180, 90, [255, 0, 255]),
            (220, 90, [255, 0, 0]),
            (260, 90, [0, 0, 255]),
            (160, 135, [40, 70, 110]),
            (160, 195, [128, 128, 128]),
        ] {
            let p = &rgba[4 * (y * s.width + x)..][..3];
            let close = p.iter().zip(&colour).all(|(a, b)| a.abs_diff(*b) < 24);
            assert!(close, "({x}, {y}) is {p:?}, not {colour:?}");
        }
    }
    /// What the card holds from the first place where `start` is
    fn on_card(&self, start: &[u8]) -> &[u8] {
        let d = &self.0.bus.per.sdc.card.as_ref().unwrap().data;
        let at = d.windows(start.len()).position(|w| w == start);
        &d[at.unwrap_or_else(|| panic!("no {start:x?} on the card"))..]
    }
}

fn word(d: &[u8], at: usize) -> usize {
    u32::from_le_bytes(d[at..at + 4].try_into().unwrap()) as usize
}

#[test]
fn takes_a_photo() {
    let mut c = Camera::on();
    c.press(&[OK]);
    c.wait(3.0);
    c.shows_the_test_picture();
    c.press(&[SHUTTER]);
    c.wait(4.0);
    // The size is in the frame header
    let photo = c.on_card(&[0xff, 0xd8, 0xff]);
    let frame = photo.windows(4).position(|w| w == [0xff, 0xc0, 0, 17]);
    let size = &photo[frame.expect("no frame header") + 5..][..4];
    assert_eq!(size, [864u16.to_be_bytes(), 1152u16.to_be_bytes()].concat());
    c.home();
    // Album, My photos, the photo
    c.press(&[NEXT, NEXT, OK, OK, OK]);
    c.shows_the_test_picture();
}

#[test]
fn records_a_video() {
    let mut c = Camera::on();
    c.press(&[NEXT, OK]);
    c.wait(3.0);
    c.shows_the_test_picture();
    c.press(&[SHUTTER]);
    c.wait(2.0);
    c.shows_the_test_picture();
    c.press(&[SHUTTER]);
    c.wait(2.0);
    let video = c.on_card(b"RIFF");
    let video = &video[..word(video, 4) + 8];
    assert_eq!(&video[8..12], b"AVI ");
    // The index counts from the name of the list of pictures
    let start = video.windows(4).position(|w| w == b"movi").unwrap();
    let index = video.windows(4).rposition(|w| w == b"idx1").unwrap();
    let entries = &video[index + 8..][..word(video, index + 4)];
    let pictures: Vec<_> = entries
        .chunks(16)
        .filter(|e| &e[2..4] == b"dc")
        .map(|e| word(e, 12))
        .collect();
    println!("{} pictures", pictures.len());
    // 3.65 s at 30 pictures a second, with some time to start
    assert!((90..=112).contains(&pictures.len()), "{}", pictures.len());
    assert!(pictures.iter().all(|n| *n > 1000), "empty pictures");
    // Whole seconds of 16000 samples only, as the firmware's recorder does it
    let sound: Vec<i16> = entries
        .chunks(16)
        .filter(|e| &e[2..4] == b"wb")
        .flat_map(|e| video[start + word(e, 8) + 8..][..word(e, 12)].chunks(2))
        .map(|b| i16::from_le_bytes([b[0], b[1]]))
        .collect();
    assert_eq!(sound.len(), 48000);
    assert_eq!(longest_tone(&sound), 48000);
    c.home();
    // Album, My videos, the video
    c.press(&[NEXT, OK, NEXT, OK, OK]);
    c.shows_the_test_picture();
    let heard: Vec<i16> = c.0.bus.per.dac.samples.iter().copied().collect();
    assert!(longest_tone(&heard) > 16000);
}

/// How many samples the microphone's tone goes on without a break, at its longest: it comes back every 16 samples
fn longest_tone(samples: &[i16]) -> usize {
    let (mut best, mut run) = (0, 0);
    for w in samples.windows(17) {
        let goes_on = w.contains(&8192) && w[0] == w[16];
        run = if goes_on { run + 1 } else { 0 };
        best = best.max(run + 16);
    }
    best
}
