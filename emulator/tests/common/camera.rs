//! The camera with the stock firmware, for tests that use it as its owner does.
#![allow(dead_code)]
use h92emu::machine::{Machine, Stop};
use h92emu::periph::adc::BUTTONS;
use h92emu::periph::rtc::{counter_seconds, parse_date};
use h92emu::periph::{sdc::Card, CYCLES_PER_INSTRUCTION};
use h92emu::{cardimage, debug, image};

pub const UP: u32 = 2;
pub const RIGHT: u32 = 8;
pub const LEFT: u32 = 7;
pub const OK: u32 = 1;
/// The stock firmware's own clock: days (16 bits), hours, minutes, seconds (read, 0x646CC)
const FIRMWARE_CLOCK: u32 = 0xccb50;

pub struct Camera {
    pub m: Machine,
    /// What the stock firmware printed
    pub out: String,
    pub samples: Vec<i16>,
}

impl Camera {
    /// Off, with a card that holds the files given, or without a card
    pub fn new(date: &str, files: Option<&[(String, Vec<u8>)]>) -> Self {
        let load = |name| image::load(&image::dumps_dir().join(name)).unwrap();
        let mut m = Machine::from_reset(load("bootrom.bin"), load("flash.bin"));
        let id = load("flash-identity.bin");
        m.bus.per.flash.set_identity(&id).unwrap();
        let seconds = parse_date(date).and_then(counter_seconds).unwrap();
        m.bus.per.pmu.set_seconds(seconds);
        m.bus.per.sdc.card = files.map(|f| Card::new(cardimage::with_files(f).unwrap()));
        Camera {
            m,
            out: String::new(),
            samples: vec![],
        }
    }
    /// Runs until the time is over or something stops it.
    pub fn go(&mut self, seconds: f64) -> Stop {
        let mut left = seconds;
        while left > 0.0 {
            // In steps, since the stock firmware changes its clock
            let step = left.min(0.03);
            left -= step;
            let n = step * self.m.bus.per.sys.cpu_hz() as f64 / CYCLES_PER_INSTRUCTION as f64;
            let out = &mut self.out;
            let stop = self.m.run(n as u64, &[], |m| {
                if let Some(t) = debug::debug_print(m) {
                    *out += &t;
                }
            });
            self.samples.extend(self.m.bus.per.dac.samples.drain(..));
            if stop != Stop::Limit {
                return stop;
            }
        }
        Stop::Limit
    }
    pub fn run(&mut self, seconds: f64) {
        assert_eq!(self.go(seconds), Stop::Limit, "{}", self.out);
        // The stock firmware invalidates the cache's lines wherever another part of the chip writes
        assert_eq!(self.m.bus.cache.stale, Default::default());
    }
    /// Until the stock firmware has printed `text`
    pub fn run_to(&mut self, text: &str, seconds: f64) {
        let mut left = seconds;
        while !self.out.contains(text) {
            assert!(left > 0.0, "no {text:?} in:\n{}", self.out);
            self.run(0.03);
            left -= 0.03;
        }
    }
    /// Holds the power button until the home menu shows
    pub fn switch_on(&mut self) {
        self.out.clear();
        self.m.bus.per.sys.power |= 1;
        self.run(1.0);
        self.m.bus.per.sys.power &= !1;
        self.run_to("home : start", 6.0);
        self.run(1.0);
    }
    /// Holds the power button until the stock firmware switches off
    pub fn switch_off(&mut self) {
        self.m.bus.per.sys.power |= 1;
        self.run(1.5);
        self.m.bus.per.sys.power &= !1;
        assert_eq!(self.go(5.0), Stop::Off, "{}", self.out);
    }
    pub fn press(&mut self, codes: &[u32]) {
        for code in codes {
            self.m.bus.per.adc.button = BUTTONS.iter().position(|b| b == code);
            self.run(0.15);
            self.m.bus.per.adc.button = None;
            self.run(0.5);
        }
    }
    /// Presses OK and waits for the next screen
    pub fn open(&mut self) {
        self.press(&[OK]);
        self.run(1.0);
    }
    /// Days, hours, minutes, seconds
    pub fn clock(&mut self) -> [u32; 4] {
        let d = self.m.bus.peek(FIRMWARE_CLOCK, 5);
        [
            d[0] as u32 | (d[1] as u32) << 8,
            d[2] as u32,
            d[3] as u32,
            d[4] as u32,
        ]
    }
}
