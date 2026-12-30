//! The examples of ../docs/hardware/examples.md, ../tools/ram/examples/*.bin: the same programs that
//! ../tools/examples.py
//! runs on the camera; and ../tools/ram/invert.bin, which is loaded in the same way. Reads the flash dump from
//! ../dumps. The stock firmware's routine that sends the answer over USB is replaced.
use h92emu::cpu::{Event, Memory};
use h92emu::machine::{Machine, Stop};
use h92emu::periph::i2c::WAKE;
use h92emu::periph::rtc::{counter_seconds, parse_date};
use h92emu::periph::usb_host::Transfer;
use h92emu::periph::{pins, CYCLES_PER_INSTRUCTION};
use h92emu::{debug, image};
#[path = "common/camera.rs"]
mod camera;

const ST: u32 = 0xbbb6c;
const CODE: u32 = 0x7f_e000;
const END: u32 = 0x3f_0000;
const SEND: u32 = 0x5_cfd0;

const R_CACHE_CTRL: u32 = 0xff00_0000;

struct Example {
    m: Machine,
    /// First bytes of the answer, and its length
    head: &'static [u8; 4],
    len: usize,
}

impl Example {
    fn new(name: &str) -> Self {
        let dumps = image::dumps_dir();
        let flash = image::load(&dumps.join("flash.bin")).unwrap();
        let mut m = Machine::direct(vec![0; image::ROM_SIZE], flash);
        let path = dumps.join(format!("../tools/ram/examples/{name}.bin"));
        let code = image::load(&path).unwrap();
        let size = code.len() as u32;
        m.bus.poke(CODE, &code);
        // The stock firmware's clock setting
        m.bus.per.write(0xd000_005c, 0x171d, !0, 0);
        // Its cache: on, with the write buffer, writing through
        m.bus.write32(R_CACHE_CTRL, 3);
        // As ../tools/run_ram.py reads the program back, which has the cache hold it
        for a in (CODE..CODE + size).step_by(4) {
            m.bus.read32(a);
        }
        Example {
            m,
            head: b"H92E",
            len: 32,
        }
    }
    /// One command 0xF1F1, as the stock firmware's dispatcher gives it. Returns the words of the answer, 0 for those
    /// not sent.
    fn ask(&mut self, arg: u32) -> [u32; 7] {
        self.ask_and(arg, |_| ())
    }
    /// The same; `each` is called before each instruction.
    fn ask_and(&mut self, arg: u32, mut each: impl FnMut(&mut Machine)) -> [u32; 7] {
        let m = &mut self.m;
        let mut command = vec![0xf1, 0xf1];
        command.extend(arg.to_be_bytes());
        m.bus.poke(ST + 0x3f, &command);
        m.bus.poke32(ST + 0x18, self.len as u32);
        for r in 4..12 {
            m.cpu.set_reg(r, r as u32);
        }
        m.cpu.set_reg(13, 0x3e_0000);
        m.cpu.set_reg(14, END);
        m.cpu.set_reg(0, 0xf1f1);
        m.cpu.set_pc_bx(CODE);
        let mut answer = None;
        for _ in 0..100_000_000 {
            each(m);
            match m.cpu.pc() {
                END => {
                    assert!((4..12).all(|r| m.cpu.reg(r) == r as u32));
                    assert_eq!((m.cpu.reg(13), m.bus.peek32(ST + 0x18)), (0x3e_0000, 0));
                    return answer.expect("nothing sent");
                }
                SEND => {
                    let d = m.bus.peek(m.cpu.reg(0), m.cpu.reg(1) as usize);
                    assert_eq!((d.len(), &d[..4]), (self.len, &self.head[..]));
                    let word = |i| {
                        d.get(4 * i..4 * i + 4)
                            .map_or(0, |w| u32::from_le_bytes(w.try_into().unwrap()))
                    };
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
    // A timer that the stock firmware uses is left alone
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
    // On the camera: 4014 and 68948
    assert!(r[1].abs_diff(4014) < 20 && r[2].abs_diff(68_948) < 200);
    assert_eq!(r[3], 3);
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
    // As on the camera: all 64 words read wrong through the cache
    assert_eq!(r[..4], [1, 64, 0, 64]);
    // The emulator has channels 0 to 3
    assert_eq!(e.ask(4)[0], 2);
    // Taken in the stock firmware's table
    e.m.bus.poke(0xb_c9b4 + 3, &[1]);
    assert_eq!(e.ask(3)[0], 0);
}

/// The sequence only: the emulator copies without the rectangle and without the transparent colour.
#[test]
fn sprite() {
    let mut e = Example::new("sprite");
    for arg in 1..4 {
        let r = e.ask(arg);
        println!("sprite {arg}: {r:x?}");
        assert_eq!((r[0], r[3]), (1, 8));
        assert_eq!(e.reg(0xd030_01fc), 0);
    }
    assert_eq!([0, 4].map(|arg| e.ask(arg)[0]), [0x10, 0x10]);
    e.m.bus.poke(0xb_c9b4 + 3, &[1]);
    assert_eq!(e.ask(1)[0], 0);
}

#[test]
fn invalidate() {
    let mut e = Example::new("invalidate");
    // Stale words without a command. On the camera 64, 996 and 3728: the rest is not explained
    for (words, stale) in [(64, 64), (1024, 1024), (4096, 3728)] {
        for arg in 0..4 {
            let r = e.ask(words << 8 | arg);
            println!("invalidate {words} {arg}: {r:?}");
            // None after each of the three commands, as on the camera
            let stale = if arg == 0 { stale } else { 0 };
            assert_eq!(r[..4], [1, words, stale, 0]);
        }
    }
    // No words, too many, an unknown command
    assert_eq!(
        [0, 4097 << 8, 64 << 8 | 4].map(|arg| e.ask(arg)[0]),
        [0x10; 3]
    );
}

/// The camera gave the same, but for argument 3: its tags of the three invalid ways read 0x7fe, and its two counters, which
/// are not modelled, both went up by 0x61.
#[test]
fn cache() {
    let mut e = Example::new("cache");
    let heap: Vec<u8> = (0..0x6000u32).map(|i| (i / 5) as u8).collect();
    e.m.bus.poke(CODE - 0x6000, &heap);
    let expected = [
        [16, 0, 16, 16, 0, 0],
        [0, 16, 16, 16, 0, 0],
        [1, 3, 3, 4, 0, 0],
        [0x8_07f8, 0, 0, 0, 0, 0],
    ];
    for (arg, want) in expected.iter().enumerate() {
        let r = e.ask(arg as u32);
        println!("cache {arg}: {r:x?}");
        assert_eq!((r[0], &r[1..]), (1, &want[..]));
        assert!(e.m.bus.peek(CODE - 0x6000, heap.len()) == heap);
    }
    assert_eq!(e.ask(4)[0], 0x10);
    e.m.bus.write32(R_CACHE_CTRL, 1);
    assert_eq!(e.ask(0)[0], 0x11);
}

/// As the camera gave it, twice
#[test]
fn replace() {
    let mut e = Example::new("replace");
    let heap: Vec<u8> = (0..0x6000u32).map(|i| (i / 7) as u8).collect();
    e.m.bus.poke(CODE - 0x6000, &heap);
    let expected = [
        [16, 16, 0, 16],
        [16, 0, 16, 16],
        [16, 0, 16, 16],
        [8, 0, 0, 0],
    ];
    for (arg, want) in expected.iter().enumerate() {
        let r = e.ask(arg as u32);
        println!("replace {arg}: {r:x?}");
        assert_eq!((r[0], &r[1..5]), (1, &want[..]));
        assert!(e.m.bus.peek(CODE - 0x6000, heap.len()) == heap);
    }
    assert_eq!(e.ask(4)[0], 0x10);
}

/// Against the camera's times. An instruction takes 2 cycles here, whatever it is: 1 too few for a load, 3 too few for
/// the multiplication, and 1 too many for a turn of the empty loop.
#[test]
fn cost() {
    // Cycles of the whole loop on the camera, the first and the second time; what the emulator leaves out of one access
    const CAMERA: [([u32; 2], f64); 11] = [
        ([332, 334], 0.),
        ([526, 524], 1.),
        ([1650, 526], 1.),
        ([1570, 1580], 1.),
        ([460, 462], 0.),
        ([460, 462], 0.),
        ([846, 844], 0.),
        ([844, 846], 1.),
        ([526, 524], 1.),
        ([846, 844], 1.),
        ([652, 654], 3.),
    ];
    let mut e = Example::new("cost");
    let base = e.ask(0);
    assert!(base[1].abs_diff(332 + 64) < 8, "{base:?}");
    for (arg, (camera, less)) in CAMERA.into_iter().enumerate() {
        let r = e.ask(arg as u32);
        println!("cost {arg}: {r:?}");
        assert_eq!(r[0], 1);
        for i in 0..2 {
            let here = (r[i + 1] as f64 - base[i + 1] as f64) / 64.;
            let there = (camera[i] as f64 - CAMERA[0].0[i] as f64) / 64.;
            assert!((here + less - there).abs() < 0.3, "{arg}: {here} {there}");
        }
    }
    assert_eq!(e.ask(11)[0], 0x10);
}

/// A program put in memory by something else than the CPU at its own address runs as it was before, if that was in the
/// cache. Reads of other addresses in the same set help only if each hits too: the line fills of single reads all replace
/// the same way. `flush` in ../tools/run_ram.py reads each address twice for this.
#[test]
fn stale_code() {
    const F: u32 = 0x70_0000;
    let mut m = Machine::direct(vec![0; image::ROM_SIZE], vec![0xff; image::FLASH_SIZE]);
    m.bus.write32(R_CACHE_CTRL, 3);
    let call = |m: &mut Machine| {
        m.cpu.set_reg(14, END);
        m.cpu.set_pc_bx(F);
        while m.cpu.pc() != END {
            assert_eq!(m.step(), Event::None);
        }
        m.cpu.reg(0)
    };
    let gives = |n: u32| [0xe3a0_0000 | n, 0xe12f_ff1e]; // mov r0, #n; bx lr
    m.bus.poke32(F, gives(1)[0]);
    m.bus.poke32(F + 4, gives(1)[1]);
    assert_eq!(call(&mut m), 1);
    // Written at its own address, as the stock firmware's USB commands do
    m.bus.write32(F, gives(2)[0]);
    assert_eq!(call(&mut m), 2);
    // By a bus master, or without the cache
    m.bus
        .master_write(0x2000_0000 | F, &gives(3)[0].to_le_bytes());
    assert_eq!(call(&mut m), 2);
    m.bus.write32(0xa000_0000 | F, gives(4)[0]);
    assert_eq!(call(&mut m), 2);
    for (times, result) in [(1, 2), (2, 4)] {
        for k in 1..9 {
            (0..times).for_each(|_| _ = m.bus.read32(F - k * 0x1000));
        }
        assert_eq!(call(&mut m), result);
    }
}

/// The stock firmware in its home menu, switched on at 01:11:41
fn home_menu() -> Machine {
    let load = |name| image::load(&image::dumps_dir().join(name)).unwrap();
    let mut m = Machine::from_reset(load("bootrom.bin"), load("flash.bin"));
    // Or the time that the start takes depends on a random number (see boot.rs, with_an_empty_card)
    let id = load("flash-identity.bin");
    m.bus.per.flash.set_identity(&id).unwrap();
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
    m
}

/// Beside the stock firmware, as on the camera: the clock runs only once the stock firmware has started it.
#[test]
fn rtc() {
    let mut m = home_menu();
    let first = ask_beside_firmware(&mut m, "examples/rtc", 0);
    let steps = 5 * m.bus.per.sys.cpu_hz() / CYCLES_PER_INSTRUCTION;
    assert_eq!(m.run(steps, &[], |_| ()), Stop::Limit);
    let second = ask_beside_firmware(&mut m, "examples/rtc", 0);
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

/// Runs a program with the stock firmware stopped, and gives everything back to the stock firmware.
fn ask_beside_firmware(m: &mut Machine, name: &str, arg: u32) -> [u32; 7] {
    let saved: Vec<u32> = (0..15).map(|r| m.cpu.reg(r)).collect();
    let (pc, cpsr) = (m.cpu.pc(), m.cpu.cpsr());
    let ram = m.bus.sdram.clone();
    m.cpu.set_cpsr(cpsr & !0x20 | 0xc0);
    let code = image::dumps_dir().join(format!("../tools/ram/{name}.bin"));
    m.bus.poke(CODE, &image::load(&code).unwrap());
    let mut e = Example {
        m: std::mem::replace(m, Machine::from_reset(vec![], vec![0; 16])),
        head: if name == "invert" { b"H92!" } else { b"H92E" },
        len: if name == "invert" { 24 } else { 32 },
    };
    let answer = e.ask(arg);
    *m = e.m;
    m.bus.sdram = ram;
    for (r, v) in saved.into_iter().enumerate() {
        m.cpu.set_reg(r, v);
    }
    m.cpu.set_pc_bx(pc | (cpsr >> 5 & 1));
    m.cpu.set_cpsr(cpsr);
    answer
}

/// ../tools/ram/invert.bin beside the stock firmware: it finds the pins and the controller as the stock firmware's own
/// set-up leaves them, puts
/// them back, and pictures go on, in inverted colours. The levels on the pins are the command's, and IOB0 reads 0, as on
/// the camera.
#[test]
fn invert() {
    // The stock firmware's: not 0 while its picture is on its way
    const SENDING: u32 = 0xd_1a5c;
    const REGS: [u32; 7] = [
        0xc000_0004,
        0xc000_0008,
        0xc000_000c,
        0xc000_0024,
        0xc000_0028,
        0xc000_002c,
        0xd050_02c0,
    ];
    let mut m = home_menu();
    let regs = |m: &mut Machine| REGS.map(|a| m.bus.per.read(a, m.cpu.steps).0);
    for (sending, command) in [(true, 0x21), (false, 0x21), (false, 0x20)] {
        // Each turn also shows that the stock firmware still sends pictures
        for want in [!sending, sending] {
            let last = m.cpu.steps + 100_000_000;
            while (m.bus.peek32(SENDING) != 0) != want {
                assert_eq!(m.run(1000, &[], |_| ()), Stop::Limit);
                assert!(m.cpu.steps < last, "no change of {SENDING:#x}");
            }
        }
        let before = regs(&mut m);
        let r = ask_beside_firmware(&mut m, "invert", command);
        println!("invert, {command:#x}: {r:x?}, registers {before:x?}");
        let want = if sending {
            [2, 0, 0]
        } else {
            [1, command, 0x2c]
        };
        assert_eq!((&r[..3], &r[3..5]), (&want[..], &[0x20d4; 2][..]));
        assert_eq!(regs(&mut m), before);
        assert_eq!(
            m.bus.per.panel.shows(),
            Some(!sending && command == 0x21),
            "{command:#x}"
        );
        let n = m.bus.screen.count;
        assert_eq!(m.run_for(1.5), Stop::Limit);
        assert!(m.bus.screen.count > n && m.bus.refused.is_none());
    }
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
const SENSOR_REGS: [(u32, u32); 10] = [
    (0xc00b_0000, 0x02),
    (0xc00b_0004, 0xd0),
    (0xc00b_0010, 0x33),
    (0xc00b_0014, 0x44),
    // Bit 7 as the Camera app leaves it
    (0xc00b_0018, 0x80),
    // The USB's bits, and one of the image processor's
    (0xd000_0008, 0x8102),
    (0xd000_000c, 0x0802),
    (0xd050_0244, 0x4080),
    (0xd0f0_0000, 0x20),
    (0xd0f0_0004, 0x10),
];

/// The image sensor's identification registers. Their values here are the test's own: this shows the I2C sequence only.
#[test]
fn sensor() {
    let mut e = Example::new("sensor");
    let set = |e: &mut Example, a, v| {
        e.m.bus.per.write(a, v, !0, e.m.cpu.steps);
    };
    let given = |e: &Example, a: u32| -> Vec<u32> {
        let log = e.m.bus.log.entries.iter().filter(|(k, _)| k.0 == a && k.1);
        log.flat_map(|(_, x)| x.values.clone()).collect()
    };
    // IOC4 is not set up: nothing is done
    assert_eq!(e.ask(0)[..3], [0, 0, 0]);
    // As the stock firmware leaves IOC4: output, plain, 1
    for a in [0xc000_0044, 0xc000_0048, 0xc000_004c] {
        set(&mut e, a, 1 << 4);
    }
    for (a, v) in SENSOR_REGS {
        set(&mut e, a, v);
    }
    e.m.bus.per.i2c.sensor.regs = std::array::from_fn(|i| i as u8 ^ 0x5a);
    let before = e.m.bus.per.i2c.sensor.regs;
    for arg in 0..8 {
        e.m.bus.log.entries.clear();
        let r = e.ask(arg);
        println!("sensor, argument {arg}: {r:x?}");
        // Asleep until its clock and the image processor's input are on together; both answers as on the camera
        let want = if arg < 3 {
            [3, 0x81_8181, 0xf118_1848]
        } else {
            [1, 0x51_5053, 0xf017_1717]
        };
        assert_eq!(r[..3], want);
        let [clock, input, mipi] = [1, 2, 4].map(|bit| arg & bit != 0);
        let ctrl = if clock { 0x2902 } else { 0x0802 };
        let source = if input { 0x8119 } else { 0x8102 };
        let tg = if clock { 0x4880 } else { 0x4080 };
        assert_eq!(r[3..], [0x800f, ctrl, source, tg]);
        assert_eq!(SENSOR_REGS.map(|(a, _)| (a, e.reg(a))), SENSOR_REGS);
        // Each value that differs from the one before is put back, and nothing else is written
        let on_and_off = |on, a, v, old| {
            let want = if on { vec![v, old] } else { vec![] };
            assert_eq!(given(&e, a), want, "{a:x}");
        };
        on_and_off(clock, 0xd000_000c, 0x2902, 0x0802);
        on_and_off(clock, 0xd050_0244, 0x4880, 0x4080);
        on_and_off(input, 0xd000_0008, 0x8119, 0x8102);
        on_and_off(mipi, 0xd0f0_0000, 0x21, 0x20);
        on_and_off(mipi, 0xd0f0_0004, 0x13, 0x10);
        for (a, write, ..) in e.m.bus.log.entries.keys() {
            let known = (0xc00b_0000..0xc00b_001c).contains(a)
                || SENSOR_REGS.iter().any(|(r, _)| r == a)
                || mipi && *a == 0xd0f0_0080;
            assert!(!write || known, "{a:x}");
        }
    }
    assert_eq!(e.m.bus.per.i2c.sensor.regs, before);
    // Another argument, or the stock firmware on the bus
    assert_eq!(e.ask(8)[..3], [0, 0, 0]);
    set(&mut e, 0xc00b_0018, 0x81);
    assert_eq!(e.ask(1)[..3], [0, 0, 0]);
    assert_eq!(e.reg(0xc00b_0018), 0x81);
    set(&mut e, 0xc00b_0018, 0x80);

    // The program changed to call an address where there is nothing, then never to start: two clear answers, all put back
    let patch = |e: &mut Example, from: u32, to: u32| {
        let code = e.m.bus.peek(CODE, 0x500);
        let mut words = code.chunks(4);
        let at = words.position(|w| w == from.to_le_bytes()).unwrap();
        e.m.bus.poke32(CODE + 4 * at as u32, to);
    };
    // mov r2, #0x80 to #0x60, and mov r2, #0x81 to #0x61
    patch(&mut e, 0xe3a0_2080, 0xe3a0_2060);
    patch(&mut e, 0xe3a0_2081, 0xe3a0_2061);
    let start = e.m.cpu.steps;
    let r = e.ask(7);
    let ms = (e.m.cpu.steps - start) * CYCLES_PER_INSTRUCTION / 144_000;
    println!("sensor, nobody there: {r:x?}, {ms} ms");
    // Bit 3: here, as perhaps on the camera, the bytes after a missing acknowledge do not end
    assert_eq!((r[0], r[2]), (3, 0xf118_1848));
    assert!(ms < 200);
    assert_eq!(SENSOR_REGS.map(|(a, _)| (a, e.reg(a))), SENSOR_REGS);
    // orr r0, r0, #0x20 to orr r0, r0, #0
    patch(&mut e, 0xe380_0020, 0xe380_0000);
    let r = e.ask(7);
    println!("sensor, no start: {r:x?}");
    assert_eq!(r[0], 3);
    assert!([0, 8, 16].iter().all(|s| r[2] >> s & 8 != 0));
    assert_eq!(SENSOR_REGS.map(|(a, _)| (a, e.reg(a))), SENSOR_REGS);
}

/// The sensor example in disk mode after Camera was open: the stock firmware has set the I2C up for its queue.
#[test]
fn sensor_beside_queue() {
    // The stock firmware's: the device's description, start, queue of pairs, interrupt handler, transfer under way
    const DEVICE: u32 = 0xb_1e04;
    const INIT: u32 = 0x1_beec;
    const QUEUE: u32 = 0x1_c458;
    const HANDLER: u32 = 0x1_c3bc;
    const UNDER_WAY: u32 = 0xb_ca19;
    const PAIRS: u32 = 0x3c_0000;
    const I2C: [u32; 5] = [
        0xc00b_0000,
        0xc00b_0004,
        0xc00b_0010,
        0xc00b_0014,
        0xc00b_0018,
    ];
    fn call(e: &mut Example, f: u32, args: &[u32]) -> u32 {
        let m = &mut e.m;
        for (r, v) in args.iter().enumerate() {
            m.cpu.set_reg(r, *v);
        }
        m.cpu.set_reg(13, 0x3e_0000);
        m.cpu.set_reg(14, END);
        m.cpu.set_pc_bx(f);
        for _ in 0..1_000_000 {
            if m.cpu.pc() == END {
                return m.cpu.reg(0);
            }
            assert_eq!(m.step(), Event::None);
        }
        panic!("{f:x} did not return");
    }
    fn queue(e: &mut Example, register: u8, value: u8) {
        e.m.bus.poke32(PAIRS, PAIRS + 4);
        e.m.bus.poke(PAIRS + 4, &[register, value, 0xff, 0xff]);
        assert_eq!(call(e, QUEUE, &[DEVICE, 0x10, PAIRS, 1]), 1);
        assert_eq!(e.m.bus.per.i2c.sensor.regs[register as usize], value);
        assert_eq!(e.m.bus.peek(UNDER_WAY, 1), [0x40]);
    }
    let mut e = Example::new("sensor");
    // Interrupts stay off, so that the test calls the handler itself
    let cpsr = e.m.cpu.cpsr();
    e.m.cpu.set_cpsr(cpsr | 0xc0);
    for a in [0xc000_0044, 0xc000_0048, 0xc000_004c] {
        e.m.bus.per.write(a, 1 << 4, !0, e.m.cpu.steps);
    }
    // Camera has been open
    for (a, v) in WAKE {
        e.m.bus.per.write(a, v, !0, e.m.cpu.steps);
    }
    // The CPU clock, for the speed
    e.m.bus.poke32(0xb_c89c, 144_000_000);
    call(&mut e, INIT, &[DEVICE]);
    // The values seen on the camera
    let read = [1, 0x48_0801, 0xf017_1717];
    // Without "byte done"
    let state = |e: &mut Example| {
        let mut v = I2C.map(|a| e.reg(a));
        v[0] &= !0x10;
        v
    };
    for round in 0..3 {
        queue(&mut e, 0xc0, round);
        // Under way for the stock firmware, or its interrupt waiting: not touched
        let busy = state(&mut e);
        assert_eq!(e.ask(0)[..3], [0, 0, 0]);
        e.m.bus.poke(UNDER_WAY, &[0]);
        assert_eq!(e.ask(0)[..3], [0, 0, 0]);
        e.m.bus.poke(UNDER_WAY, &[0x40]);
        assert_eq!(state(&mut e), busy);
        call(&mut e, HANDLER, &[]);
        assert_eq!(e.m.bus.peek(UNDER_WAY, 1), [0]);
        // As seen on the camera, but for the acknowledge bit
        assert_eq!(state(&mut e), [0xa2, 0xd0, 0x10, 0xcf, 0x81]);

        let r = e.ask(0);
        println!("sensor beside the queue: {r:x?}");
        assert_eq!(r[..3], read);
        assert_eq!(r[3], 0x810f);
        let left = state(&mut e);
        assert_eq!(left, [0x02, 0x90, 0x10, 0xcf, 0x01]);
        assert!(!e.m.bus.per.i2c.pending());
        // Once more, from the state it left; and the same as after the stock firmware's own read
        assert_eq!(e.ask(0)[..3], read);
        assert_eq!(state(&mut e), left);
        call(&mut e, 0x1_bf64, &[DEVICE, 0x0a, PAIRS]);
        assert_eq!(e.m.bus.peek(PAIRS, 1), [0x08]);
        assert_eq!(state(&mut e), left);
    }
    // The stock firmware goes on with its queue
    queue(&mut e, 0xc1, 0x77);
}

const PORT_C: u32 = 0xc000_0040;
const PORT_C_OUTPUT: u32 = PORT_C + 4;
/// IOC12 and IOC13 in the level of port C
const REFRESHES: u32 = 3 << 12;
/// As the stock firmware leaves the port in disk mode: output, direction, attribute
const PORT_C_USUAL: [u32; 3] = [0xb0, 0xf1, 0xf1];
const TIMERD_CTRL: u32 = 0xc002_0060;
/// The stock firmware's: depth of interrupts and of locks, then its ticks
const OS: u32 = 0xb_52bc;
const TICKS: u32 = OS + 0x30;
const DISPATCHER: u32 = 0xb_bbc4;

/// When the projector's pin changed: (its new level, the instruction)
#[derive(Default)]
struct Edges(Vec<(bool, u64)>);

impl Edges {
    fn look(&mut self, m: &Machine) {
        let on = m.bus.per.drives(pins::PROJECTOR);
        if on != self.0.last().is_some_and(|e| e.0) {
            self.0.push((on, m.cpu.steps));
        }
    }
    /// The seconds between on and off; nothing else may have happened.
    fn time_on(&self) -> f64 {
        let [(true, on), (false, off)] = self.0[..] else {
            panic!("{:?}", self.0)
        };
        ((off - on) * CYCLES_PER_INSTRUCTION) as f64 / 144e6
    }
}

/// The program alone, with what it needs of the stock firmware: port C, timer D and the ticks.
fn beside_port_c(name: &str) -> Example {
    let mut e = Example::new(name);
    let cpsr = e.m.cpu.cpsr();
    e.m.cpu.set_cpsr(cpsr & !0xc0);
    for (i, v) in PORT_C_USUAL.into_iter().enumerate() {
        let a = PORT_C_OUTPUT + 4 * i as u32;
        e.m.bus.per.write(a, v, !0, e.m.cpu.steps);
    }
    e.m.bus.per.write(TIMERD_CTRL, 0x2061, !0, e.m.cpu.steps);
    e.m.bus.poke32(TICKS, 1000);
    e
}

/// What the code wrote to the registers: (address, values)
fn written(m: &Machine) -> Vec<(u32, Vec<u32>)> {
    let log = m.bus.log.entries.iter().filter(|(k, _)| k.1);
    log.map(|(k, x)| (k.0, x.values.clone())).collect()
}

#[test]
fn projector() {
    let mut e = beside_port_c("projector");
    for (arg, seconds) in [(1, 0.2), (2, 1.0)] {
        e.m.bus.log.entries.clear();
        let mut pin = Edges::default();
        let r = e.ask_and(arg, |m| pin.look(m));
        let on = pin.time_on();
        println!("projector, argument {arg}: {r:x?}, {on:.4} s");
        assert!((on / seconds - 1.0).abs() < 0.001);
        assert_eq!((r[0], &r[1..4]), (1, &PORT_C_USUAL[..]));
        // Output and input: the pin is at the level that it is given
        assert_eq!([r[4], r[5]].map(|v| v & !REFRESHES), [0xf0_00f0, 0xb0_00b0]);
        assert!(((r[6] * 256) as f64 / 144e6 / on - 1.0).abs() < 0.001);
        // Nothing but that bit, once each way
        let port: Vec<_> = written(&e.m);
        assert_eq!(
            port,
            [(PORT_C_OUTPUT, vec![0xf0]), (PORT_C_OUTPUT, vec![0xb0])]
        );
    }
}

#[test]
fn backlight() {
    let mut e = beside_port_c("backlight");
    for (arg, before, after) in [(1, 0xb0, 0x90), (2, 0x90, 0xb0)] {
        e.m.bus.log.entries.clear();
        let r = e.ask(arg);
        assert_eq!((r[0], r[1], r[4]), (1, before, after));
        assert_eq!(e.m.bus.per.drives(pins::BACKLIGHT), arg == 2);
        assert_eq!(written(&e.m), [(PORT_C_OUTPUT, vec![after])]);
    }
    e.m.bus.log.entries.clear();
    for arg in [0, 3] {
        assert_eq!(e.ask(arg)[0], 0x10);
    }
    let input = 0xf1 & !0x20;
    e.m.bus.per.write(PORT_C + 8, input, !0, e.m.cpu.steps);
    e.m.bus.log.entries.clear();
    assert_eq!(e.ask(1)[0], 0x11);
    assert_eq!(written(&e.m), []);
}

#[test]
fn alternate() {
    let mut e = beside_port_c("alternate");
    for (arg, after) in [(1, 0xb0), (2, 0xd0), (3, 0xf0), (1, 0xb0)] {
        e.m.bus.log.entries.clear();
        let r = e.ask(arg);
        assert_eq!((r[0], r[4]), (1, after));
        let lit = [pins::BACKLIGHT, pins::PROJECTOR].map(|p| e.m.bus.per.drives(p));
        assert_eq!(lit, [arg & 1 != 0, arg & 2 != 0]);
        assert_eq!(written(&e.m), [(PORT_C_OUTPUT, vec![after])]);
    }
    e.m.bus.log.entries.clear();
    for arg in [0, 4] {
        assert_eq!(e.ask(arg)[0], 0x10);
    }
    for pin in [1 << 5, 1 << 6] {
        e.m.bus
            .per
            .write(PORT_C + 8, 0xf1 & !pin, !0, e.m.cpu.steps);
        e.m.bus.log.entries.clear();
        assert_eq!(e.ask(1)[0], 0x11);
        assert_eq!(written(&e.m), []);
    }
}

/// Timer D stops while the projector is on: the ticks end it, or the number of turns if they stand still too.
#[test]
fn projector_other_limits() {
    for (arg, ticks, result, most) in [
        (1, true, 2, 0.225),
        (2, true, 2, 1.025),
        (1, false, 3, 0.226),
        (2, false, 3, 1.13),
    ] {
        let mut e = beside_port_c("projector");
        let mut pin = Edges::default();
        let r = e.ask_and(arg, |m| {
            pin.look(m);
            if let Some((true, on)) = pin.0.last() {
                m.bus.per.write(TIMERD_CTRL, 0x61, !0, m.cpu.steps);
                if ticks {
                    let ms = (m.cpu.steps - on) * CYCLES_PER_INSTRUCTION / 144_000;
                    m.bus.poke32(TICKS, 1000 + ms as u32 / 10);
                }
            }
        });
        let on = pin.time_on();
        println!("projector, argument {arg}, timer D stopped: {r:x?}, {on:.4} s");
        assert_eq!(r[0], result);
        assert!(on < most && on > most * 0.85);
    }
}

#[test]
fn projector_refusals() {
    fn refuses(what: &str, arg: u32, result: u32, change: impl Fn(&mut Machine)) {
        let mut e = beside_port_c("projector");
        change(&mut e.m);
        e.m.bus.log.entries.clear();
        let r = e.ask(arg);
        assert_eq!((r[0], &r[4..]), (result, &[0; 3][..]), "{what}");
        assert_eq!(written(&e.m), [], "{what}");
    }
    fn set(a: u32, v: u32) -> impl Fn(&mut Machine) {
        move |m| {
            m.bus.per.write(a, v, !0, m.cpu.steps);
        }
    }
    for arg in [0, 3, 4, 0x100, 0x1_0001, 0xff_ffff] {
        refuses("argument", arg, 0x10, |_| ());
    }
    for arg in [1, 2] {
        refuses("on already", arg, 0x11, set(PORT_C_OUTPUT, 0xf0));
        refuses("an input", arg, 0x11, set(PORT_C + 8, 0xb1));
        refuses("attribute 0", arg, 0x11, set(PORT_C + 12, 0xb1));
        refuses("timer D stopped", arg, 0x12, set(TIMERD_CTRL, 0x61));
        refuses("its interrupt on", arg, 0x12, set(TIMERD_CTRL, 0x6061));
        refuses("another rate", arg, 0x12, set(TIMERD_CTRL, 0x2064));
        refuses("a preload", arg, 0x12, set(TIMERD_CTRL + 8, 0x8000));
        refuses("a slower CPU", arg, 0x12, set(0xd000_005c, 0x1702));
        refuses("an interrupt", arg, 0x13, |m| m.bus.poke(OS, &[1]));
        refuses("tasks locked", arg, 0x13, |m| m.bus.poke(OS + 1, &[1]));
        refuses("just started", arg, 0x13, |m| m.bus.poke32(TICKS, 500));
        refuses("interrupts off", arg, 0x13, |m| {
            let cpsr = m.cpu.cpsr();
            m.cpu.set_cpsr(cpsr | 0x80);
        });
    }
}

/// The stock firmware in disk mode, with everything running, and the program where its USB code will call it
fn disk_mode(name: &str) -> camera::Camera {
    let mut c = camera::Camera::new("2026-12-30T10:00", Some(&[]));
    c.switch_on();
    c.m.plug_in_computer();
    c.run_to("usb enter", 4.0);
    c.run(1.0);
    let m = &mut c.m;
    let device = m.bus.per.usb.host.device.as_ref();
    assert_eq!(device.unwrap().id(), (0x1b3f, 0x8301));
    let code = image::dumps_dir().join(format!("../tools/ram/examples/{name}.bin"));
    m.bus.poke(CODE, &image::load(&code).unwrap());
    m.bus.poke32(DISPATCHER, CODE);
    c.run(0.3);
    c
}

/// Sends the command over USB.
fn send(m: &mut Machine, arg: u32) -> [u64; 2] {
    let mut command = b"USBC\x07\0\0\0\x20\0\0\0\x80\0\x10\xf1\xf1".to_vec();
    command.extend(arg.to_be_bytes());
    command.resize(29, 0);
    command.extend(b"GP");
    let host = &mut m.bus.per.usb.host;
    host.submit(2, Transfer::Out(command, false));
    [32, 13].map(|n| host.submit(0x81, Transfer::In(n)))
}

/// The words that came back over USB
fn answer(m: &mut Machine, sent: [u64; 2]) -> [u32; 7] {
    let [data, status] = sent.map(|id| m.bus.per.usb.host.outcome(id).unwrap().unwrap());
    assert_eq!((data.len(), &data[..4]), (32, &b"H92E"[..]));
    assert_eq!(
        (status.len(), &status[..4], status[12]),
        (13, &b"USBS"[..], 0)
    );
    std::array::from_fn(|i| u32::from_le_bytes(data[4 * i + 4..][..4].try_into().unwrap()))
}

/// In disk mode, called through the stock firmware's own USB code and its task, with everything else running.
#[test]
fn projector_beside_firmware() {
    /// The stock firmware's routine that feeds the watchdog
    const FEED: u32 = 0x9_87c8;
    let mut c = disk_mode("projector");
    let m = &mut c.m;
    // Timers run, and the watchdog
    assert_eq!(m.bus.per.read(TIMERD_CTRL, m.cpu.steps).0 & 0x7fff, 0x2061);
    assert!(m.bus.per.sys.watchdog_on());
    for (arg, seconds) in [(1u32, 0.2), (2, 1.0)] {
        let port = [4, 8, 12].map(|o| m.bus.per.latched(PORT_C + o));
        assert_eq!(port, PORT_C_USUAL);
        m.bus.log.entries.clear();
        let sent = send(m, arg);
        let mut pin = Edges::default();
        let (mut fed, mut hungry, mut feeds) = (m.cpu.steps, 0, 0);
        let steps = (seconds + 0.5) * 144e6 / CYCLES_PER_INSTRUCTION as f64;
        let stop = m.run(steps as u64, &[], |m| {
            pin.look(m);
            if m.cpu.pc() == FEED {
                hungry = hungry.max(m.cpu.steps - fed);
                fed = m.cpu.steps;
                feeds += m.bus.per.drives(pins::PROJECTOR) as u32;
            }
        });
        assert_eq!(stop, Stop::Limit);
        let r = answer(m, sent);
        let (on, ms) = (pin.time_on(), hungry * CYCLES_PER_INSTRUCTION / 144_000);
        println!(
            "projector beside the stock firmware, argument {arg}: {on:.4} s, {} ticks, the watchdog fed {feeds} times \
             meanwhile, {ms} ms apart at most",
            r[6] >> 24
        );
        let levels = [r[4], r[5]].map(|v| v & !REFRESHES);
        assert_eq!((r[0], levels), (1, [0xf0_00f0, 0xb0_00b0]));
        assert!((on / seconds - 1.0).abs() < 0.01);
        assert!((r[6] >> 24).abs_diff((seconds * 100.0) as u32) <= 1);
        assert!(ms <= 70 && feeds >= (seconds * 15.0) as u32);
        // Nobody else wrote to the port
        let port: Vec<_> = written(m);
        let port: Vec<_> = port.iter().filter(|w| w.0 >> 5 == PORT_C >> 5).collect();
        assert_eq!(
            port,
            [&(PORT_C_OUTPUT, vec![0xf0]), &(PORT_C_OUTPUT, vec![0xb0])]
        );
    }
}

/// The image converter: each pixel in the seven modes, as tools/examples.py compares them, and that the program puts the
/// registers back.
#[test]
fn turn() {
    const W: u32 = 32;
    const H: u32 = 16;
    type From = fn(u32, u32) -> (u32, u32);
    let mut e = Example::new("turn");
    e.m.bus.per.write(TIMERD_CTRL, 0x2061, !0, e.m.cpu.steps);
    let regs = [0x00, 0x04, 0x08, 0x0c, 0x10, 0x20].map(|o| 0xc024_0000 + o);
    for (i, a) in regs.iter().enumerate() {
        let v = 0x1000 * (i as u32 + 1);
        e.m.bus.per.write(*a, v, !0, e.m.cpu.steps);
    }
    for mode in 0..7 {
        let r = e.ask(0x1_2800 | mode);
        assert_eq!((r[0], r[1], r[2]), (1, 0x70_0000, 0x70_4000));
        assert_eq!((r[4], r[5]), (0x5000, 0x1_2800 | mode));
        assert_eq!(r[6], 0x600f);
        // Width of the result, and where its pixel (x, y) comes from
        let (w, from): (u32, From) = match mode {
            0 => (H, |x, y| (y, H - 1 - x)),
            1 => (W, |x, y| (W - 1 - x, H - 1 - y)),
            2 => (H, |x, y| (W - 1 - y, x)),
            3 => (W, |x, y| (W - 1 - x, y)),
            4 => (W, |x, y| (x, H - 1 - y)),
            5 => (H, |x, y| (y, x)),
            _ => (H, |x, y| (W - 1 - y, H - 1 - x)),
        };
        let mut want: Vec<u16> = (0..W * H)
            .map(|i| from(i % w, i / w))
            .map(|(x, y)| (0x100 + y * W + x) as u16)
            .collect();
        want.extend([0xffff; 64]);
        let got = e.m.bus.peek(r[2], 2 * want.len());
        let got: Vec<u16> = got
            .as_chunks()
            .0
            .iter()
            .map(|p| u16::from_le_bytes(*p))
            .collect();
        assert_eq!(got, want, "mode {mode}");
        // 1792 to 2048 on the camera; the emulator goes by the time of a whole screen, a little longer for each pixel
        println!("turn, mode {mode}: {} cycles", r[3] * 256);
        assert!((1500..2900).contains(&(r[3] * 256)));
        for (i, a) in regs.iter().enumerate() {
            assert_eq!(e.reg(*a), 0x1000 * (i as u32 + 1));
        }
    }
    // Its interrupt, or an unknown bit
    assert_eq!([0x200, 0x1_2808].map(|arg| e.ask(arg)[0]), [0x10, 0x10]);
}

/// The bar of `tear`, sent in one way for 0.4 s instead of 1.4: all put back. Tearing itself is not modelled.
fn tear(arg: u32, pictures: u32) {
    let mut c = disk_mode("tear");
    let m = &mut c.m;
    // add r11, r11, #140: the length in ticks
    let length = (CODE..CODE + 0x400)
        .step_by(4)
        .find(|a| m.bus.peek32(*a) == 0xe28b_b08c);
    m.bus.poke32(length.unwrap(), 0xe28b_b028);
    let regs = |m: &mut Machine| {
        [KECON, IRQMASK, TFT2_CTRL, 0xd050_0188, 0xd050_01e0].map(|a| without_flags(m, a))
    };
    let before = regs(m);
    assert_eq!(ask_over_usb(m, 1 | 3 << 8, |_| ())[0], 1);
    // The bar is 32 pixels high in each line, the squares are 3 of 10 x 10
    let white = |m: &mut Machine| {
        [0x70_0000, 0x74_0000].map(|at| {
            let p = m.bus.peek(at, 153_600);
            p.chunks(2).filter(|p| *p == [0xff, 0xff]).count()
        })
    };
    assert_eq!(white(m), [300; 2]);
    m.bus.log.entries.clear();
    let r = ask_over_usb(m, arg, |_| ());
    println!("tear {arg:#x}: {r:?}");
    assert_eq!(r[0], 1);
    assert!(r[1].abs_diff(pictures) <= 2);
    assert_eq!(white(m), [32 * 320 + 300; 2]);
    assert_eq!(regs(m), before);
    let ours = [KECON, IRQMASK, PPU_STATUS, 0xd050_01e0, TFT2_CTRL];
    assert_eq!(written_by_program(m), ours);
    assert_eq!(ask_over_usb(m, 4, |_| ())[0], 1);
    m.bus.poke32(SENDING, 1);
    assert_eq!(ask_over_usb(m, 2, |_| ())[0], 0x14);
    m.bus.poke32(SENDING, 0);
    for arg in [0, 6, 1 | 10 << 8, 2 | 2001 << 8] {
        assert_eq!(ask_over_usb(m, arg, |_| ())[0], 0x10);
    }
    assert_eq!(regs(m), before);
}
/// At the screen's refresh
#[test]
fn tear_refresh() {
    tear(2, 19);
}
/// A picture every 16.04 ms
#[test]
fn tear_free() {
    tear(3, 25);
}
/// At the projector's refresh, a slower one
#[test]
fn tear_projector() {
    tear(5, 18);
}
#[test]
fn tear_late() {
    tear(2 | 100 << 8, 19);
}

/// Sends the command and runs until its answer is there; `each` is called before each instruction.
fn ask_over_usb(m: &mut Machine, arg: u32, mut each: impl FnMut(&mut Machine)) -> [u32; 7] {
    let sent = send(m, arg);
    // `tear` waits up to 1.6 s for a signal
    let last = m.cpu.steps + 130_000_000;
    while !m.bus.per.usb.host.done(sent[1]) {
        assert_eq!(m.run(100_000, &[], &mut each), Stop::Limit);
        assert!(m.cpu.steps < last, "no answer");
    }
    answer(m, sent)
}

/// The registers that the loaded program wrote, without those of the driver it calls
fn written_by_program(m: &Machine) -> Vec<u32> {
    let own = |k: &&(u32, bool, u32, u8, _)| k.1 && (CODE..CODE + 0x1000).contains(&k.2);
    let mut a: Vec<_> = m.bus.log.entries.keys().filter(own).map(|k| k.0).collect();
    a.dedup();
    a
}

const KECON: u32 = 0xd010_0020;
/// A register; of R_INT_KECON not the flags, which come and go with the panels' refreshes
fn without_flags(m: &mut Machine, a: u32) -> u32 {
    let v = m.bus.per.read(a, m.cpu.steps).0;
    if a == KECON {
        v & !0x1c0
    } else {
        v
    }
}
const IRQMASK: u32 = 0xd010_0030;
const PPU_STATUS: u32 = 0xd050_018c;
const TFT2_CTRL: u32 = 0xd050_02c0;
/// The stock firmware's: not 0 while its picture is on its way
const SENDING: u32 = 0xd_1a5c;
/// Units of the examples' times, 256 cycles, in a second
const UNITS: f64 = 144e6 / 256.0;

/// Beside the stock firmware: the times are those seen on the camera, and the program puts everything back.
#[test]
fn refresh() {
    let mut c = disk_mode("refresh");
    let m = &mut c.m;
    let regs = |m: &mut Machine| {
        [
            KECON,
            IRQMASK,
            0xd010_0054,
            TFT2_CTRL,
            0xd050_0188,
            0xd050_01e0,
        ]
        .map(|a| without_flags(m, a))
    };
    let before = regs(m);
    // As read on the camera, but for the bits of IRQs that this has nothing to do with
    assert_eq!((before[0] & 0x3f, before[1] & (1 << 26 | 1 << 5)), (9, 0));
    let feeds = |m: &Machine, n: &mut u32| *n += (m.cpu.pc() == 0x9_87c8) as u32;
    m.bus.log.entries.clear();
    let (mut fed, start) = (0, m.cpu.steps);
    let r = ask_over_usb(m, 1, |m| feeds(m, &mut fed));
    let ms = (m.cpu.steps - start) * CYCLES_PER_INSTRUCTION / 144_000;
    let (edges, close) = (r[1] & 0xffff, r[1] >> 16);
    let hz = UNITS * (edges - 1) as f64 / r[2] as f64;
    println!(
        "refresh: {r:x?}, {close} of {edges} edges, {hz:.2} Hz, {ms} ms, watchdog fed {fed} times"
    );
    assert_eq!((r[0], edges), (1, 25));
    // The rate moves on the camera; here it is steady
    assert!((40.0..55.0).contains(&hz) && close >= 12 && fed >= 6 && ms < 600);
    let (short, long) = (r[3] & 0xffff, r[3] >> 16);
    let mean = r[2] / (edges - 1);
    assert!(short <= long && short.abs_diff(mean) < 32 && long.abs_diff(mean) < 32);
    assert_eq!(regs(m), before);
    assert_eq!(written_by_program(m), [KECON, IRQMASK]);

    m.bus.log.entries.clear();
    let r = ask_over_usb(m, 2, |_| ());
    println!("refresh, two starts: {r:x?}");
    let near = |v: u32, ms: f64| assert!((v as f64 / UNITS * 1e3 - ms).abs() < 0.1, "{v}");
    assert_eq!((r[0], r[2] >> 16, r[3]), (1, 0, 1 << 16));
    near(r[1] & 0xffff, 5.0);
    near(r[2], 16.04);
    near(r[6], 16.04);
    assert_eq!((r[4], r[5]), (1 << 19, 0x20d4_20d4));
    assert_eq!(regs(m), before);
    // The flag "picture sent" went to the stock firmware's handler
    assert_eq!(m.bus.per.read(PPU_STATUS, m.cpu.steps).0, 0);
    let ours = [KECON, IRQMASK, PPU_STATUS, TFT2_CTRL];
    assert_eq!(written_by_program(m), ours);

    // The stock firmware's picture never ends
    m.bus.poke32(SENDING, 1);
    m.bus.log.entries.clear();
    assert_eq!(ask_over_usb(m, 2, |_| ())[0], 0x14);
    assert_eq!(regs(m), before);
    assert_eq!(written_by_program(m), [IRQMASK]);
    m.bus.poke32(SENDING, 0);
}

/// The program alone, with the registers and variables it looks at as they are beside the stock firmware
fn beside_registers(name: &str, set: &[(u32, u32)]) -> Example {
    let mut e = Example::new(name);
    let cpsr = e.m.cpu.cpsr();
    e.m.cpu.set_cpsr(cpsr & !0xc0);
    for (a, v) in set.iter().chain(&[(TIMERD_CTRL, 0x2061)]) {
        e.m.bus.per.write(*a, *v, !0, e.m.cpu.steps);
    }
    e.m.bus.poke32(TICKS, 1000);
    e.m.bus.log.entries.clear();
    e
}

/// The ticks go on, as the stock firmware's interrupt makes them
fn tick(m: &mut Machine) {
    m.bus.poke32(
        TICKS,
        1000 + (m.cpu.steps * CYCLES_PER_INSTRUCTION / 1_440_000) as u32,
    );
}

/// Changes of the common conditions, with the result that refuses them
const REFUSALS: [(u32, u32, u32); 5] = [
    (TIMERD_CTRL, 0x61, 0x12),
    (0xd000_005c, 0x1702, 0x12),
    (OS, 1, 0x13),
    (OS, 0x100, 0x13),
    (TICKS, 500, 0x13),
];

fn refuses(new: impl Fn() -> Example, more: &[(u32, u32, u32)]) {
    for arg in [0, 3, 0x100, 0xff_ffff] {
        let mut e = new();
        assert_eq!(e.ask(arg)[0], 0x10, "argument {arg:#x}");
        assert_eq!(written(&e.m), []);
    }
    for (a, v, result) in REFUSALS.iter().chain(more) {
        let mut e = new();
        if *a >> 28 == 0 {
            e.m.bus.poke32(*a, *v);
        } else {
            e.m.bus.per.write(*a, *v, !0, e.m.cpu.steps);
        }
        assert_eq!(e.ask(1)[0], *result, "{a:#x} = {v:#x}");
        assert_eq!(written(&e.m), []);
    }
    let mut e = new();
    let cpsr = e.m.cpu.cpsr();
    e.m.cpu.set_cpsr(cpsr | 0x80);
    assert_eq!(e.ask(1)[0], 0x13);
    assert_eq!(written(&e.m), []);
}

#[test]
fn refresh_limits() {
    // As read on the camera
    let new = || {
        let set = [(KECON, 9), (IRQMASK, 0xdaec_6650), (TFT2_CTRL, 0x20d4)];
        beside_registers("refresh", &set)
    };
    refuses(
        new,
        &[
            (TFT2_CTRL, 0x2084, 0x11),
            (KECON, 8, 0x11),
            (IRQMASK, 0xdeec_6650, 0x11),
            (IRQMASK, 0xdaec_6670, 0x11),
        ],
    );
    // No edge ever comes, or no picture is ever sent
    for (arg, flag, most) in [(1, KECON, 610), (2, PPU_STATUS, 130)] {
        let mut e = new();
        let start = e.m.cpu.steps;
        let r = e.ask_and(arg, |m| {
            tick(m);
            let v = if flag == KECON { 0x49 } else { 1 << 19 };
            // A little ahead of time: the instruction takes some, and must not see a new edge
            m.bus.per.write(flag, v, !0, m.cpu.steps + 128);
        });
        let ms = (e.m.cpu.steps - start) * CYCLES_PER_INSTRUCTION / 144_000;
        println!("refresh, argument {arg}, no flag: {r:x?}, {ms} ms");
        assert_eq!((r[0], r[1] & 0xffff == 0), (2, arg == 1));
        assert!(ms < most);
        assert_eq!(e.reg(IRQMASK), 0xdaec_6650);
        assert_eq!(e.reg(KECON) & 0x3f, 9);
    }
}

/// Line 1 follows the projector's refresh, IOC13, at the edge that the program asks for, and line 2 nothing, as on the
/// camera: there, 13 flags for 13 rises and 12 for 12 falls.
#[test]
fn lines() {
    let mut c = disk_mode("lines");
    let m = &mut c.m;
    let regs = |m: &mut Machine| {
        [KECON, IRQMASK, 0xd010_0054].map(|a| m.bus.per.read(a, m.cpu.steps).0 & !0x1c0)
    };
    let before = regs(m);
    for (arg, fall) in [(1, 0), (2, 1)] {
        m.bus.log.entries.clear();
        let r = ask_over_usb(m, arg, |_| ());
        println!("lines, argument {arg}: {r:x?}");
        let bytes = |i: usize| r[i].to_le_bytes();
        let [line_0, line_1, line_2, kecon] = bytes(1);
        assert_eq!((r[0], kecon), (1, if arg == 1 { 0x3f } else { 0x0f }));
        assert!((10..=13).contains(&line_0) && (10..=13).contains(&line_1));
        assert_eq!(line_2, 0);
        // Rises and falls of IOC12, then of IOC13
        let changes = bytes(2);
        assert!(changes.iter().all(|n| (10..=13).contains(n)));
        // Line 1 with each of these: with its own edge of IOC13, though one of IOC12 may come in the same look. The
        // first flag may have come just before the first look at the pin
        let with = bytes(3);
        assert!(line_1 - with[2 + fall] <= 1 && with[3 - fall] == 0);
        assert!(with[0] <= 1 && with[1] <= 1);
        // Line 0 with the rises of IOC12, whatever the argument
        assert!(line_0 - bytes(6)[0] <= 1);
        assert_eq!(r[4], 0);
        assert_eq!(regs(m), before);
        assert_eq!(written_by_program(m), [KECON, IRQMASK]);
    }
}

#[test]
fn lines_limits() {
    let set = [(KECON, 9), (IRQMASK, 0xdaec_6650), (0xd010_0054, !0)];
    let new = || beside_registers("lines", &set);
    refuses(
        new,
        &[
            (KECON, 8, 0x11),
            (KECON, 0xb, 0x11),
            (IRQMASK, 0xdeec_6650, 0x11),
            (0xd010_0054, !(1 << 10), 0x11),
            (0xd010_0054, !(1 << 11), 0x11),
        ],
    );
    // Timer D stands still: the ticks end it
    let mut e = new();
    let r = e.ask_and(1, |m| {
        tick(m);
        if m.bus.per.read(IRQMASK, m.cpu.steps).0 & 1 << 26 != 0 {
            m.bus.per.write(TIMERD_CTRL, 0, !0, m.cpu.steps);
        }
    });
    assert_eq!(r[0], 2);
    assert_eq!((e.reg(KECON) & 0x3f, e.reg(IRQMASK)), (9, 0xdaec_6650));
}

/// One interrupt for each refresh of the projector, with the pin still at 1, as on the camera.
#[test]
fn handler() {
    let mut c = disk_mode("handler");
    let m = &mut c.m;
    let state = |m: &mut Machine| {
        let r = [KECON, IRQMASK, 0xd010_0054].map(|a| m.bus.per.read(a, m.cpu.steps).0 & !0x1c0);
        (r, m.bus.peek32(0xb_ca10), m.bus.peek32(0xb_ca70))
    };
    let before = state(m);
    assert_eq!((before.1, before.2), (0, 0));
    let r = ask_over_usb(m, 1, |_| ());
    println!("handler: {r:x?}");
    assert_eq!((r[0], r[4]), (1, 0));
    assert!((10..=13).contains(&r[1]) && r[2] == r[1] && r[3].abs_diff(r[1]) <= 1);
    assert_eq!(state(m), before);
    // Edges far too fast, which the test adds: the routine switches the line off. The stock firmware's handler still
    // calls it with line 0's interrupts, as it looks at the flags only: up to 16 more
    let (mut last, start) = (0, m.cpu.steps);
    let r = ask_over_usb(m, 1, |m| {
        let n = (m.cpu.steps - start) * CYCLES_PER_INSTRUCTION / 72_000;
        if n != last {
            last = n;
            m.bus.per.intc.edge(1);
        }
    });
    println!("handler, too fast: {r:x?}");
    assert_eq!((r[0], r[4]), (1, 0));
    assert!((100..=117).contains(&r[1]));
    assert_eq!(state(m), before);
}

#[test]
fn handler_limits() {
    let new = || beside_registers("handler", &[(KECON, 9), (0xd010_0054, !0)]);
    let more = [
        (KECON, 0xb, 0x11),
        (0xd010_0054, !(1 << 10), 0x11),
        (0xb_ca10, 1, 0x11),
        (0xb_ca70, 1, 0x11),
    ];
    for (a, v, result) in REFUSALS.iter().chain(&more) {
        let mut e = new();
        if *a >> 28 == 0 {
            e.m.bus.poke32(*a, *v);
        } else {
            e.m.bus.per.write(*a, *v, !0, e.m.cpu.steps);
        }
        e.m.bus.log.entries.clear();
        assert_eq!(e.ask(1)[0], *result, "{a:#x}");
        assert_eq!(written(&e.m), []);
    }
    assert_eq!(new().ask(2)[0], 0x10);
}

/// The bytes on the panel's bus for a change of rate, and the times of both refreshes. The command itself is not
/// modelled.
#[test]
fn pace() {
    let pins = [
        (0xc000_0004, 0xff),
        (0xc000_0008, 0xff),
        (0xc000_000c, 0xff),
        (0xc000_0024, 0xd),
        (0xc000_0028, 0xf),
        (0xc000_002c, 0xf),
        (TFT2_CTRL, 0x20d4),
    ];
    let new = || beside_registers("pace", &pins);
    let mut e = new();
    let (mut sent, mut strobe) = (vec![], true);
    let r = e.ask_and(0x1_3f1f, |m| {
        let b = m.bus.per.read(0xc000_0024, m.cpu.steps).0;
        let write = b & 8 != 0;
        if strobe && !write {
            assert_eq!(b & 5, 1, "selected, and not reading");
            assert_eq!(m.bus.per.read(TFT2_CTRL, m.cpu.steps).0, 0);
            assert_eq!(m.cpu.cpsr() & 0xc0, 0xc0);
            sent.push((b >> 1 & 1, m.bus.per.read(0xc000_0004, m.cpu.steps).0));
        }
        strobe = write;
    });
    let want = [
        (0, 0xfd),
        (1, 0x06),
        (1, 0x08),
        (0, 0xb1),
        (1, 0x3f),
        (1, 0x1f),
        (1, 0x04),
        (0, 0xfd),
        (1, 0xfa),
        (1, 0xfc),
        (0, 0x2c),
    ];
    assert_eq!(sent, want);
    // Sent, not shown on the pins, the last one
    assert_eq!(r[..4], [1, 11, 0, 0x2c]);
    assert_eq!(e.m.cpu.cpsr() & 0xc0, 0);
    for (a, v) in pins {
        assert_eq!(e.reg(a), v, "{a:#x}");
    }

    let r = new().ask_and(0, tick);
    println!("pace: {r:x?}");
    assert_eq!(r[0], 1);
    let [screen, projector] =
        [(r[1], r[2]), (r[3], r[4])].map(|(n, t)| (n - 1) as f64 * UNITS / t as f64);
    println!("{screen:.2} and {projector:.2} Hz");
    // Two rates that differ, as on the camera
    assert!([screen, projector]
        .iter()
        .all(|hz| (40.0..55.0).contains(hz)));
    assert!((screen - projector).abs() > 1.0);

    for arg in [1, 0xffff, 0x2_0f02, 0x1_4002, 0x1_0f20] {
        let mut e = new();
        assert_eq!(e.ask(arg)[0], 0x10, "{arg:#x}");
        assert_eq!(written(&e.m), []);
    }
    for (a, v) in [
        (0xc000_0008, 0x7f),
        (0xc000_002c, 7),
        (0xc000_0024, 9),
        (TFT2_CTRL, 0x2084),
    ] {
        let mut e = new();
        e.m.bus.per.write(a, v, !0, e.m.cpu.steps);
        e.m.bus.log.entries.clear();
        let r = e.ask(0x1_0f02);
        assert_eq!((r[0], r[1]), (0x11, 0), "{a:#x}");
        assert_eq!(written(&e.m), []);
        assert_eq!(e.m.cpu.cpsr() & 0xc0, 0);
    }
    let mut e = new();
    e.m.bus.poke32(SENDING, 1);
    assert_eq!(e.ask(0x1_0f02)[..2], [2, 0]);
}

const DAC_CTRL: u32 = 0xc00e_0000;
const DAC_CHB_CTRL: u32 = 0xc00e_0020;
const DAC_PGA: u32 = 0xc00e_002c;
const TIMERE_CTRL: u32 = 0xc002_0080;
const TIMERE_PRELOAD: u32 = 0xc002_0088;
/// The stock firmware's: its player's state, the DMA channel of its sounds, the table of channels taken
const PLAYER: u32 = 0xc_cb6c;
const PLAYER_DMA: u32 = 0xc_cb22;
const CHANNELS: u32 = 0xb_c9b4;

/// What the tone example sends: a triangle of 11 periods in 400 samples, 12000 high, with fades of 256 samples
fn tone_samples() -> Vec<i16> {
    let sample = |i: i32| {
        let n = if i < 400 {
            i
        } else if i < 7600 {
            400 + i % 400
        } else {
            i - 6800
        };
        let p = i * 11 % 400;
        let v = if p <= 100 {
            p
        } else if p <= 300 {
            200 - p
        } else {
            p - 400
        };
        ((v * 120 * n.min(1152 - n).clamp(0, 256)) >> 8) as i16
    };
    (0..8000).map(sample).collect()
}

/// Beside the stock firmware, whose DMA driver it uses.
#[test]
fn tone() {
    let mut c = disk_mode("tone");
    let m = &mut c.m;
    let regs = |m: &mut Machine| {
        let r = [
            DAC_CTRL,
            DAC_CHB_CTRL,
            DAC_PGA,
            TIMERE_CTRL,
            TIMERE_PRELOAD,
            IRQMASK,
        ];
        r.map(|a| m.bus.per.read(a, m.cpu.steps).0)
    };
    let free = |m: &mut Machine| {
        assert_eq!(m.bus.peek32(CHANNELS), 0);
        assert!((0..4).all(|ch| !m.bus.per.dma.running(ch)));
    };
    // The lowest step of the volume, as in the dump, then a higher one
    for volume in [6, 0x25] {
        m.bus.per.write(DAC_PGA, volume, !0, m.cpu.steps);
        let before = regs(m);
        assert_eq!(before[..5], [0xb840, 0xbc00, volume, 0x60, 0xf736]);
        m.bus.per.dac.samples.clear();
        m.bus.log.entries.clear();
        let (mut fed, mut loudest, start) = (0, 0, m.cpu.steps);
        let r = ask_over_usb(m, 1, |m| {
            fed += (m.cpu.pc() == 0x9_87c8) as u32;
            let running = m.bus.per.latched(TIMERE_CTRL) & 0x2000 != 0;
            if let Some(rate) = m.bus.per.sound_rate().filter(|_| running) {
                assert_eq!(rate, 16000);
                loudest = loudest.max(m.bus.per.latched(DAC_PGA));
            }
        });
        let ms = (m.cpu.steps - start) * CYCLES_PER_INSTRUCTION / 144_000;
        let seconds = r[6] as f64 / UNITS;
        println!(
            "tone: {r:x?}, 19 buffers in {seconds:.4} s, {ms} ms in all, watchdog fed {fed} times"
        );
        assert_eq!(r[..5], [1, 0xb840, 0xbc00, volume, 0xf736_0060]);
        assert_eq!((r[5] & 0xff, loudest), (20, 6));
        // Up to 3 ms more when another task of the stock firmware runs at the end of the last buffer
        assert!((0.4745..0.479).contains(&seconds) && ms < 550 && fed >= 6);
        assert!(m.bus.per.dac.samples.make_contiguous() == tone_samples());
        assert_eq!(regs(m), before);
        free(m);
        let mut ours = vec![TIMERE_CTRL, TIMERE_PRELOAD, DAC_CTRL, DAC_CHB_CTRL, DAC_PGA];
        ours.sort();
        assert_eq!(written_by_program(m), ours);
    }
    let before = regs(m);

    // The timer stops, so the DMA never ends
    let stop_timer = |m: &mut Machine| {
        if m.bus.per.dac.samples.len() > 1000 {
            m.bus.per.write(TIMERE_CTRL, 0x60, !0, m.cpu.steps);
        }
    };
    m.bus.per.dac.samples.clear();
    let r = ask_over_usb(m, 1, stop_timer);
    println!("tone, timer 4 stopped: {r:x?}");
    assert_eq!((r[0], r[5] & 0xff), (2, 2));
    assert_eq!(regs(m), before);
    free(m);

    // No channel
    m.bus.poke(CHANNELS, &[1; 4]);
    let r = ask_over_usb(m, 1, |_| ());
    assert_eq!((r[0], r[5] & 0xffff), (5, 0x400));
    m.bus.poke(CHANNELS, &[0; 4]);
    assert_eq!(regs(m), before);
    free(m);

    // The stock firmware begins a sound of its own: the volume is put back, the timer and the output stay on
    m.bus.per.dac.samples.clear();
    let r = ask_over_usb(m, 1, |m| {
        if m.bus.per.dac.samples.len() > 1000 {
            m.bus.poke(PLAYER_DMA, &[3]);
        }
    });
    assert_eq!((r[0], r[5] & 0xff), (3, 20));
    let mut left = regs(m);
    left[3] &= !0x8000; // the overflow flag
    assert_eq!(left[..5], [0xb80f, 0xbc00, 0x25, 0x2060, 0xf736]);
    free(m);
    // Then its sound ends, as at 0x63DAC, and the next tone is as the first
    m.bus.poke(PLAYER_DMA, &[0xff]);
    m.bus.per.write(TIMERE_CTRL, 0x8060, !0, m.cpu.steps);
    m.bus.per.write(DAC_CTRL, 0xb840, !0, m.cpu.steps);
    assert_eq!(ask_over_usb(m, 1, |_| ())[0], 1);
    assert_eq!(regs(m), before);
}

#[test]
fn tone_refusals() {
    let new = || {
        let set = [
            (DAC_CTRL, 0xb840),
            (DAC_CHB_CTRL, 0xbc00),
            (DAC_PGA, 6),
            (TIMERE_PRELOAD, 0xf736),
            (TIMERE_CTRL, 0x60),
        ];
        let mut e = beside_registers("tone", &set);
        e.m.bus.poke(PLAYER, &[0]);
        e.m.bus.poke(PLAYER_DMA, &[0xff]);
        e
    };
    refuses(
        new,
        &[
            (TIMERE_CTRL, 0x2060, 0x11),
            (PLAYER, 1, 0x11),
            (PLAYER_DMA & !3, 0, 0x11),
            (TIMERE_CTRL, 0x61, 0x12),
            (DAC_CTRL, 0, 0x12),
            (DAC_CTRL, 0xf840, 0x12),
            (DAC_PGA, 0x106, 0x12),
        ],
    );
}
