//! Camera and Video with the test picture in front of the image sensor, then Album.
use h92emu::cardimage;
use h92emu::image;
use h92emu::machine::{Machine, Stop};
use h92emu::periph::adc::BUTTONS;
use h92emu::periph::sdc::Card;
use h92emu::periph::CYCLES_PER_INSTRUCTION;

const NEXT: u32 = 8;
const OK: u32 = 1;
const BACK: u32 = 9;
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
    // Camera has awakened the sensor before it sent its settings, 0xB1E22: some that nothing changes later
    let sensor = &c.0.bus.per.i2c.sensor;
    assert!(sensor.awake);
    assert_eq!(
        [0x0e, 0x2e, 0x76].map(|r| sensor.regs[r]),
        [0x11, 0xba, 0x40]
    );
    c.shows_the_test_picture();
    c.press(&[SHUTTER]);
    c.wait(4.0);
    assert_eq!(size(c.on_card(&[0xff, 0xd8, 0xff])), (1152, 864));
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
    // Whole seconds of 16000 samples only, as the stock firmware's recorder does it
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

/// 48M, the largest: the stock firmware enlarges a picture of 640x480, 32 lines at a time.
#[test]
fn takes_the_largest_photo() {
    let mut c = Camera::on();
    c.press(&[NEXT; 5]);
    c.press(&[OK]);
    c.press(&[NEXT; 5]);
    c.press(&[OK]);
    c.press(&[NEXT; 8]);
    c.press(&[OK]);
    c.home();
    // The home menu is still at Setting, its last entry
    c.press(&[NEXT, OK]);
    c.wait(2.0);
    c.press(&[SHUTTER]);
    c.wait(3.0);
    let photo = c.on_card(&[0xff, 0xd8, 0xff]);
    assert_eq!(size(photo), (8000, 6000));
}

/// 1080P, which the codec enlarges from 960x720; and Cyclic Record of 10 minutes, which wants 2000 MiB free
#[test]
fn records_in_1080p_and_cyclic() {
    let mut c = Camera::on();
    c.press(&[NEXT; 5]);
    c.press(&[OK]);
    c.press(&[NEXT; 4]);
    c.press(&[OK, NEXT, OK, BACK]);
    c.press(&[NEXT; 5]);
    c.press(&[OK, NEXT, NEXT, NEXT, OK]);
    c.home();
    c.press(&[NEXT, NEXT, OK]);
    c.wait(2.0);
    c.press(&[SHUTTER, SHUTTER]);
    c.wait(2.0);
    let video = c.on_card(b"RIFF");
    let picture = video.windows(3).position(|w| w == [0xff, 0xd8, 0xff]);
    assert_eq!(size(&video[picture.unwrap()..]), (1440, 1080));
}

/// Width and height in the frame header of a JPEG picture
fn size(jpeg: &[u8]) -> (u16, u16) {
    let at = jpeg.windows(4).position(|w| w == [0xff, 0xc0, 0, 17]);
    let d = &jpeg[at.expect("no frame header") + 5..];
    (
        u16::from_be_bytes([d[2], d[3]]),
        u16::from_be_bytes([d[0], d[1]]),
    )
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
