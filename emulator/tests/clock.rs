//! The clocks: the model alone, then the stock firmware's alarm clock tool.
#[path = "common/camera.rs"]
mod camera;
use camera::Camera;
use h92emu::periph::rtc::{counter_seconds, parse_date};
use h92emu::periph::{Peripherals, CYCLES_PER_INSTRUCTION};

const RTC: u32 = 0xc004_0000;
const EXT_RTC: u32 = 0xc005_0000;
const INTC: u32 = 0xd010_0000;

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
    /// The serial registers, as the stock firmware's routines at 0x13BF4 and 0x13E34 use them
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

/// With the camera off, the flag comes with bit 1 alone, but only bits 1 and 2 together switch it on (seen on the camera).
#[test]
fn alarm_of_a_camera_that_is_off() {
    for (enable, wakes, flags) in [(2, false, 2), (6, true, 6), (0, false, 0)] {
        let mut c = Clocks::new(1000);
        for i in 1..6 {
            c.put(0x20 + i, (1020u64 << 15 >> (8 * i)) as u8);
        }
        c.put(0x50, enable);
        assert_eq!((c.per.pmu.sleep(30.0), c.get(0x40)), (wakes, flags));
    }
}

/// Tool, Alarm clock: sets 01:00 on Wednesdays, on Wednesday 2027-02-17 at 00:59, and waits for it.
#[test]
fn alarm_clock_rings() {
    let mut c = Camera::new("2027-02-17T00:59:32", None);
    let start = c.m.bus.per.pmu.seconds();
    c.switch_on();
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
    c.samples.clear();
    c.run(3.0);
    assert!(c.out.contains("dialog : open"), "no alarm:\n{}", c.out);
    assert_eq!(c.clock()[..3], [days, 1, 0]);
    assert!(c.samples.iter().any(|s| *s != 0), "silent");
}
