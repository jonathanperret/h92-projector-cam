//! The clocks: the model alone, then the firmware's alarm clock tool.
use h92emu::machine::{Machine, Stop};
use h92emu::periph::adc::BUTTONS;
use h92emu::periph::rtc::{counter_seconds, parse_date};
use h92emu::periph::{Peripherals, CYCLES_PER_INSTRUCTION};
use h92emu::{debug, image};

const RTC: u32 = 0xc004_0000;
const EXT_RTC: u32 = 0xc005_0000;
const INTC: u32 = 0xd010_0000;
/// The firmware's own clock: days (16 bits), hours, minutes, seconds (read, 0x646CC)
const FIRMWARE_CLOCK: u32 = 0xccb50;

/// The peripherals alone, with a time that the test moves
struct Clocks {
    per: Peripherals,
    step: u64,
}

impl Clocks {
    fn new(seconds: u64) -> Self {
        let mut c = Clocks {
            per: Peripherals::new(vec![0; 16]),
            step: 0,
        };
        c.per.pmu.set_seconds(seconds);
        // Nothing masked
        c.write(INTC + 0x30, 0);
        c.write(INTC + 0x54, 0);
        c.write(INTC + 0x38, 0);
        c
    }
    fn write(&mut self, a: u32, v: u32) {
        self.per.write(a, v, !0, self.step);
    }
    fn read(&mut self, a: u32) -> u32 {
        self.per.read(a, self.step).0
    }
    /// The serial registers, as the firmware's routines at 0x13BF4 and 0x13E34 use them
    fn get(&mut self, n: u32) -> u8 {
        self.write(EXT_RTC + 4, n);
        self.write(EXT_RTC + 0xc, 2);
        self.read(EXT_RTC + 0x14) as u8
    }
    fn put(&mut self, n: u32, v: u8) {
        self.write(EXT_RTC + 4, n);
        self.write(EXT_RTC + 8, v as u32);
        self.write(EXT_RTC + 0xc, 3);
    }
    fn wait(&mut self, thousandths: u64) {
        self.step += self.per.sys.cpu_hz() * thousandths / 1000 / CYCLES_PER_INSTRUCTION;
        self.per.tick(self.step);
    }
    fn counter(&mut self) -> u64 {
        (0..6).fold(0, |v, i| v | (self.get(0x30 + i) as u64) << (8 * i))
    }
    fn time(&mut self) -> [u32; 3] {
        [8, 4, 0].map(|o| self.read(RTC + o))
    }
    fn irq(&mut self) -> u32 {
        self.read(INTC + 0x28)
    }
}

#[test]
fn dates() {
    let days = |d: &str| parse_date(&format!("{d} 00:00")).unwrap() / 86400;
    assert_eq!(days("1970-01-01"), 0);
    assert_eq!(days("2000-03-01") - days("2000-02-28"), 2);
    assert_eq!(days("2026-01-01") * 86400, 1_767_225_600);
    assert_eq!(days("2027-03-01") - days("2027-02-28"), 1);
    assert_eq!(
        parse_date("2026-01-02T03:04:05").and_then(counter_seconds),
        Ok(86400 + 3 * 3600 + 4 * 60 + 5)
    );
    for bad in [
        "2027-02-29 00:00",
        "2027-13-01 00:00",
        "2027-01-01 24:00",
        "2027-01-01",
        "2027-01-01 1",
    ] {
        assert!(parse_date(bad).is_err(), "{bad}");
    }
    for (date, ok) in [
        ("2025-12-31T23:59:59", false),
        ("2037-03-19T23:59:59", true),
        ("2037-03-20T00:00", false),
    ] {
        assert_eq!(
            parse_date(date).and_then(counter_seconds).is_ok(),
            ok,
            "{date}"
        );
    }
}

#[test]
fn counter_runs_at_32768_hz_and_can_be_set() {
    let mut c = Clocks::new(100);
    c.wait(10_000);
    assert!(c.counter().abs_diff(110 << 15) <= 1);
    let new = 0x1234_5678_8000u64;
    for i in 0..6 {
        c.put(0x10 + i, (new >> (8 * i)) as u8);
        assert_eq!(c.get(0) & 0x10, 0, "busy");
    }
    assert_eq!(c.counter(), new);
    c.wait(500);
    assert!(c.counter().abs_diff(new + (1 << 14)) <= 1);
}

#[test]
fn time_of_day_and_its_interrupts() {
    let mut c = Clocks::new(0);
    c.write(RTC + 0x58, 0xe);
    c.wait(2000);
    assert_eq!(c.time(), [0, 0, 0], "runs before it is started");
    c.write(RTC + 0x50, 0x8200);
    for (o, v) in [(8, 23), (4, 58), (0, 58)] {
        c.write(RTC + o, v);
    }
    c.wait(1010);
    assert_eq!((c.time(), c.irq()), ([23, 58, 59], 0x11));
    assert_eq!(c.read(RTC + 0x54), 2, "a second");
    c.write(RTC + 0x54, 2);
    assert_eq!((c.read(RTC + 0x54), c.irq()), (0, 0));
    c.wait(1000);
    assert_eq!(c.time(), [23, 59, 0]);
    assert_eq!(c.read(RTC + 0x54), 6, "a second and a minute");
    c.wait(60_000);
    assert_eq!(c.time(), [0, 0, 0]);
    assert_eq!(c.read(RTC + 0x54), 0xe, "an hour too");
}

#[test]
fn alarm_of_the_counter() {
    let mut c = Clocks::new(1000);
    let set = |c: &mut Clocks, seconds: u64| {
        for i in 1..6 {
            c.put(0x20 + i, (seconds << 15 >> (8 * i)) as u8);
        }
    };
    set(&mut c, 1002);
    c.put(0x50, 2);
    c.wait(1900);
    assert_eq!(c.irq(), 0);
    c.wait(200);
    assert_eq!((c.irq(), c.get(0x40)), (0x23, 2));
    c.put(0x40, 0x3f); // a 1 leaves the bit
    assert_eq!(c.get(0x40), 2);
    c.put(0x40, 0);
    c.wait(5000);
    assert_eq!(c.irq(), 0, "rings once");
    set(&mut c, 1001);
    c.wait(5000);
    assert_eq!(c.irq(), 0, "a time gone by does not ring");
}

/// The camera, and what the firmware printed
struct Camera {
    m: Machine,
    out: String,
}

impl Camera {
    fn run(&mut self, seconds: f64) {
        let n = seconds * self.m.bus.per.sys.cpu_hz() as f64 / CYCLES_PER_INSTRUCTION as f64;
        let out = &mut self.out;
        let stop = self.m.run(n as u64, &[], |m| {
            if let Some(t) = debug::debug_print(m) {
                *out += &t;
            }
        });
        assert_eq!(stop, Stop::Limit, "{out}");
    }
    fn press(&mut self, codes: &[u32]) {
        for code in codes {
            self.m.bus.per.adc.button = BUTTONS.iter().position(|b| b == code);
            self.run(0.15);
            self.m.bus.per.adc.button = None;
            self.run(0.5);
        }
    }
    /// Days, hours, minutes, seconds
    fn clock(&mut self) -> [u32; 4] {
        let d = self.m.bus.peek(FIRMWARE_CLOCK, 5);
        [
            d[0] as u32 | (d[1] as u32) << 8,
            d[2] as u32,
            d[3] as u32,
            d[4] as u32,
        ]
    }
}

/// Tool, Alarm clock: sets 01:00 on Wednesdays, on Wednesday 2027-02-17 at 00:59, and waits for it.
#[test]
fn alarm_clock_rings() {
    let load = |name| image::load(&image::dumps_dir().join(name)).unwrap();
    let mut m = Machine::from_reset(load("bootrom.bin"), load("flash.bin"));
    let id = load("flash-identity.bin");
    m.bus.per.flash.set_identity(&id).unwrap();
    let start = parse_date("2027-02-17T00:59:32")
        .and_then(counter_seconds)
        .unwrap();
    m.bus.per.pmu.set_seconds(start);
    m.bus.per.sys.power = 1;
    let mut c = Camera {
        m,
        out: String::new(),
    };
    while !c.out.contains("home : start") {
        c.run(0.03);
        assert!(c.m.cpu.steps < 400_000_000, "{}", c.out);
    }
    c.m.bus.per.sys.power = 0;
    c.run(1.0);
    let [days, hours, minutes, seconds] = c.clock();
    assert_eq!([days, hours, minutes], [365 + 31 + 16, 0, 59]);
    let now = c.m.bus.per.pmu.seconds();
    assert_eq!((now - start) as u32 + 32, seconds);

    c.press(&[8, 8, 8, 8, 1]);
    c.run(1.0);
    c.press(&[1]);
    c.run(1.0);
    // Hour up and OK, minute OK, Wednesday, "Next step"
    c.press(&[2, 1, 8, 1, 8, 8, 8, 1, 8, 8, 8, 8, 8, 1]);
    assert!(c.out.contains("alarm : set 184,1:0"), "{}", c.out);
    let left = 60 - c.clock()[3];
    c.run(left as f64 - 1.5);
    assert!(!c.out.contains("dialog : open"), "too early:\n{}", c.out);
    c.m.bus.per.dac.samples.clear();
    c.run(3.0);
    assert!(c.out.contains("dialog : open"), "no alarm:\n{}", c.out);
    assert_eq!(c.clock()[..3], [days, 1, 0]);
    assert!(c.m.bus.per.dac.samples.iter().any(|s| *s != 0), "silent");
}
