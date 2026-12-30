//! The examples of ../docs/hardware/examples.md, ../tools/ram/examples/*.bin: the same programs that ../tools/examples.py
//! runs on the camera. Reads the flash dump from ../dumps. The firmware's routine that sends the answer over USB is replaced.
use h92emu::cpu::Event;
use h92emu::machine::{Machine, Stop};
use h92emu::periph::rtc::{counter_seconds, parse_date};
use h92emu::periph::CYCLES_PER_INSTRUCTION;
use h92emu::{debug, image};

const ST: u32 = 0xbbb6c;
const CODE: u32 = 0x7f_e000;
const END: u32 = 0x3f_0000;
const SEND: u32 = 0x5_cfd0;

struct Example {
    m: Machine,
}

impl Example {
    fn new(name: &str) -> Self {
        let dumps = image::dumps_dir();
        let flash = image::load(&dumps.join("flash.bin")).unwrap();
        let mut m = Machine::direct(vec![0; image::ROM_SIZE], flash);
        let path = dumps.join(format!("../tools/ram/examples/{name}.bin"));
        m.bus.poke(CODE, &image::load(&path).unwrap());
        // The stock firmware's clock setting
        m.bus.per.write(0xd000_005c, 0x171d, !0, 0);
        Example { m }
    }
    /// One command 0xF1F1, as the firmware's dispatcher gives it. Returns the seven words of the answer.
    fn ask(&mut self, arg: u32) -> [u32; 7] {
        let m = &mut self.m;
        let mut command = vec![0xf1, 0xf1];
        command.extend(arg.to_be_bytes());
        m.bus.poke(ST + 0x3f, &command);
        m.bus.poke32(ST + 0x18, 32);
        for r in 4..12 {
            m.cpu.set_reg(r, r as u32);
        }
        m.cpu.set_reg(13, 0x3e_0000);
        m.cpu.set_reg(14, END);
        m.cpu.set_reg(0, 0xf1f1);
        m.cpu.set_pc_bx(CODE);
        let mut answer = None;
        for _ in 0..20_000_000 {
            match m.cpu.pc() {
                END => {
                    assert!((4..12).all(|r| m.cpu.reg(r) == r as u32));
                    assert_eq!((m.cpu.reg(13), m.bus.peek32(ST + 0x18)), (0x3e_0000, 0));
                    return answer.expect("nothing sent");
                }
                SEND => {
                    let d = m.bus.peek(m.cpu.reg(0), m.cpu.reg(1) as usize);
                    assert_eq!((d.len(), &d[..4]), (32, &b"H92E"[..]));
                    let word = |i| u32::from_le_bytes(d[4 * i..][..4].try_into().unwrap());
                    answer = Some(std::array::from_fn(|i| word(i + 1)));
                    let lr = m.cpu.reg(14);
                    m.cpu.set_pc_bx(lr);
                }
                _ => assert_eq!(m.step(), Event::None),
            }
        }
        panic!("the example did not return");
    }
    fn reg(&mut self, a: u32) -> u32 {
        self.m.bus.per.read(a, self.m.cpu.steps).0
    }
}

#[test]
fn clock() {
    let mut e = Example::new("clock");
    for (source, hz) in [(2, 32768.), (3, 8192.), (4, 4096.)] {
        let r = e.ask(source);
        println!("clock, source {source}: {r:x?}");
        assert_eq!((r[0], r[3]), (1, 0x171d));
        let got = 144e6 * r[1] as f64 / (r[2] as f64 * 256.);
        assert!((got / hz - 1.).abs() < 0.01, "{got} Hz");
        assert_eq!((e.reg(0xc002_00a0), e.reg(0xc002_00c0)), (0, 0));
    }
    // A timer that the firmware uses is left alone
    e.m.bus.per.write(0xc002_00c0, 0x2061, !0, e.m.cpu.steps);
    assert_eq!(e.ask(2)[0], 0);
    assert_eq!(e.reg(0xc002_00c0) & 0x7fff, 0x2061);
}

#[test]
fn timer() {
    let r = Example::new("timer").ask(0);
    println!("timer: {r:x?}");
    assert_eq!(r[0], 1);
    assert_eq!(r[1..4], [0x8000, 0x8000, 0x8765_4321]);
}

#[test]
fn run_loop() {
    let r = Example::new("loop").ask(1000);
    println!("loop: {r:?}");
    assert_eq!(r[0], 1);
    // 2 cycles for each instruction, and no cache
    assert!(r[1].abs_diff(4000) < 200 && r[2].abs_diff(4000) < 200);
}

#[test]
fn adc() {
    let mut e = Example::new("adc");
    e.m.bus.per.write(0xc00d_0004, 0x4003, !0, e.m.cpu.steps);
    let r = e.ask(0);
    println!("adc: {r:x?}");
    assert_eq!((r[0], r[1]), (1, 512));
    assert_eq!(e.reg(0xc00d_0004) & 0xc007, 0x4003);
}

#[test]
fn dma() {
    let mut e = Example::new("dma");
    let r = e.ask(3);
    println!("dma: {r:x?}");
    assert_eq!(r[..4], [1, 64, 0, 0]);
    // The emulator has channels 0 to 3
    assert_eq!(e.ask(4)[0], 2);
    // Taken in the firmware's table
    e.m.bus.poke(0xb_c9b4 + 3, &[1]);
    assert_eq!(e.ask(3)[0], 0);
}

/// Beside the firmware, as on the camera: the clock runs only once the firmware has started it.
#[test]
fn rtc() {
    let load = |name| image::load(&image::dumps_dir().join(name)).unwrap();
    let mut m = Machine::from_reset(load("bootrom.bin"), load("flash.bin"));
    let start = parse_date("2026-12-30T01:11:41").and_then(counter_seconds);
    m.bus.per.pmu.set_seconds(start.unwrap());
    m.bus.per.sys.power = 1;
    let mut home = false;
    while !home {
        let stop = m.run(1_000_000, &[], |m| {
            home |= debug::debug_print(m).is_some_and(|t| t.contains("home : start"));
        });
        assert_eq!(stop, Stop::Limit);
        assert!(m.cpu.steps < 400_000_000, "no home menu");
    }
    m.bus.per.sys.power = 0;
    let first = ask_beside_firmware(&mut m);
    let steps = 5 * m.bus.per.sys.cpu_hz() / CYCLES_PER_INSTRUCTION;
    assert_eq!(m.run(steps, &[], |_| ()), Stop::Limit);
    let second = ask_beside_firmware(&mut m);
    println!("rtc: {first:x?}, 5 s later {second:x?}");
    let seconds = |r: [u32; 7]| {
        assert_eq!(r[0], 1);
        assert!(r[1] < 24 && r[2] < 60 && r[3] < 60);
        r[1] * 3600 + r[2] * 60 + r[3]
    };
    assert!((1..20).contains(&(seconds(first) - (3600 + 11 * 60 + 41))));
    // As on the camera
    assert_eq!(seconds(second) - seconds(first), 5);
}

/// Runs the rtc example with the firmware stopped, and gives everything back to the firmware.
fn ask_beside_firmware(m: &mut Machine) -> [u32; 7] {
    let saved: Vec<u32> = (0..15).map(|r| m.cpu.reg(r)).collect();
    let (pc, cpsr) = (m.cpu.pc(), m.cpu.cpsr());
    let ram = m.bus.sdram.clone();
    m.cpu.set_cpsr(cpsr & !0x20 | 0xc0);
    let code = image::dumps_dir().join("../tools/ram/examples/rtc.bin");
    m.bus.poke(CODE, &image::load(&code).unwrap());
    let mut e = Example {
        m: std::mem::replace(m, Machine::from_reset(vec![], vec![0; 16])),
    };
    let answer = e.ask(0);
    *m = e.m;
    m.bus.sdram = ram;
    for (r, v) in saved.into_iter().enumerate() {
        m.cpu.set_reg(r, v);
    }
    m.cpu.set_pc_bx(pc | (cpsr >> 5 & 1));
    m.cpu.set_cpsr(cpsr);
    answer
}

#[test]
fn square() {
    const FRAME: u32 = 0x2012_cfc0;
    let mut e = Example::new("square");
    e.m.bus.per.write(0xd050_01e0, FRAME, !0, e.m.cpu.steps);
    let before: Vec<u8> = (0..240 * 320 * 2u32)
        .map(|i| ((i * 31) >> 3) as u8)
        .collect();
    e.m.bus.per.write(0xd050_02c0, 0x20d4, !0, e.m.cpu.steps);
    e.m.bus.poke(FRAME, &before);
    let r = e.ask(0);
    println!("square: {r:x?}");
    assert_eq!(r[..2], [1, FRAME]);
    // As on the camera
    assert!((r[2] * 256).abs_diff(2_309_120) < 10_000 && r[3] == 0);
    let after = e.m.bus.peek(FRAME, before.len());
    for (i, (a, b)) in before.iter().zip(&after).enumerate() {
        let (x, y) = (i / 2 / 240, 239 - i / 2 % 240);
        let inside = (128..192).contains(&x) && (88..152).contains(&y);
        assert_eq!(*b, if inside { !a } else { *a }, "pixel {x}, {y}");
    }
    assert_eq!(e.ask(0)[0], 1);
    assert!(e.m.bus.peek(FRAME, before.len()) == before);
}

/// Registers that the sensor example changes, with values that it must put back
const SENSOR_REGS: [(u32, u32); 7] = [
    (0xc00b_0000, 0x02),
    (0xc00b_0004, 0xd0),
    (0xc00b_0010, 0x33),
    (0xc00b_0014, 0x44),
    // Bit 7 as the Camera app leaves it
    (0xc00b_0018, 0x80),
    (0xd000_000c, 0x0802),
    (0xd050_0244, 0x4080),
];

/// The image sensor's identification registers. Their values here are the test's own: this shows the I2C sequence only.
#[test]
fn sensor() {
    let mut e = Example::new("sensor");
    let set = |e: &mut Example, a, v| {
        e.m.bus.per.write(a, v, !0, e.m.cpu.steps);
    };
    // IOC4 is not set up: nothing is done
    assert_eq!(e.ask(0)[..3], [0, 0, 0]);
    // As the firmware leaves IOC4: output, plain, 1
    for a in [0xc000_0044, 0xc000_0048, 0xc000_004c] {
        set(&mut e, a, 1 << 4);
    }
    for (a, v) in SENSOR_REGS {
        set(&mut e, a, v);
    }
    e.m.bus.per.i2c.sensor.regs = std::array::from_fn(|i| i as u8 ^ 0x5a);
    let before = e.m.bus.per.i2c.sensor.regs;
    for clock in [0, 1] {
        e.m.bus.log.entries.clear();
        let r = e.ask(clock);
        println!("sensor, clock {clock}: {r:x?}");
        assert_eq!(r[..3], [1, 0x51_5053, 0]);
        assert_eq!(r[3..], [0x800e, 0x0802, 0, 0x4080]);
        assert_eq!(SENSOR_REGS.map(|(a, _)| (a, e.reg(a))), SENSOR_REGS);
        // Nothing is written outside the I2C and, when asked, the sensor's clock
        let clocks = [0xd000_000c, 0xd050_0244];
        let mut written = 0;
        for (a, write, ..) in e.m.bus.log.entries.keys() {
            let i2c = (0xc00b_0000..0xc00b_001c).contains(a);
            assert!(!write || i2c || clock == 1 && clocks.contains(a), "{a:x}");
            written += (*write && clocks.contains(a)) as u32;
        }
        assert_eq!(written, 4 * clock);
        let given = |a, v| {
            let log = &e.m.bus.log.entries;
            log.iter()
                .any(|(k, x)| k.0 == a && k.1 && x.values.contains(&v))
        };
        assert_eq!(given(0xd000_000c, 0x2902), clock == 1);
        assert_eq!(given(0xd050_0244, 0x4880), clock == 1);
    }
    assert_eq!(e.m.bus.per.i2c.sensor.regs, before);
    // Another argument, or the firmware on the bus
    assert_eq!(e.ask(2)[..3], [0, 0, 0]);
    set(&mut e, 0xc00b_0018, 0x81);
    assert_eq!(e.ask(1)[..3], [0, 0, 0]);
    assert_eq!(e.reg(0xc00b_0018), 0x81);
    set(&mut e, 0xc00b_0018, 0x80);

    // The program changed to call an address where there is nothing, then never to start: two clear answers, all put back
    let patch = |e: &mut Example, from: u32, to: u32| {
        let code = e.m.bus.peek(CODE, 0x400);
        let mut words = code.chunks(4);
        let at = words.position(|w| w == from.to_le_bytes()).unwrap();
        e.m.bus.poke32(CODE + 4 * at as u32, to);
    };
    // mov r2, #0x80 to mov r2, #0x60
    patch(&mut e, 0xe3a0_2080, 0xe3a0_2060);
    let r = e.ask(1);
    println!("sensor, nobody there: {r:x?}");
    assert_eq!((r[0], r[1], r[2] & 0xffff), (2, 0, 0x0901));
    assert_eq!(SENSOR_REGS.map(|(a, _)| (a, e.reg(a))), SENSOR_REGS);
    // orr r0, r0, #0x20 to orr r0, r0, #0
    patch(&mut e, 0xe380_0020, 0xe380_0000);
    let r = e.ask(1);
    println!("sensor, no start: {r:x?}");
    assert_eq!((r[0], r[1], r[2] & 0xffff), (3, 0, 0x0901));
    assert_eq!(SENSOR_REGS.map(|(a, _)| (a, e.reg(a))), SENSOR_REGS);
}
