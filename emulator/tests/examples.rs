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
        m.bus.per.write(0xd000_005c, 0x971d, !0, 0);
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
        panic!(
            "the example did not return, pc {:#x} cpsr {:#x}",
            m.cpu.pc(),
            m.cpu.cpsr()
        );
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
        assert_eq!((r[0], r[3]), (1, 0x971d));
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
    e.m.bus.per.adc.settle();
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

/// The camera gave the same, but for its two counters, which are not modelled: both went up by 0x61 with argument 3, and
/// argument 6 gave 88 to 104 accesses.
#[test]
fn cache() {
    let mut e = Example::new("cache");
    let heap: Vec<u8> = (0..0x6000u32).map(|i| (i / 5) as u8).collect();
    e.m.bus.poke(CODE - 0x6000, &heap);
    let expected = [
        [16, 0, 16, 16, 0, 0],
        [0, 16, 16, 16, 0, 0],
        [1, 3, 3, 4, 0, 0],
        [0x8_07f8, 0x7fe, 0x7fe, 0x7fe, 0, 0],
    ];
    for (arg, want) in expected.iter().enumerate() {
        let r = e.ask(arg as u32);
        println!("cache {arg}: {r:x?}");
        assert_eq!((r[0], &r[1..]), (1, &want[..]));
        assert!(e.m.bus.peek(CODE - 0x6000, heap.len()) == heap);
    }
    // The tags of all lines, read by the program's page and by another: both times the invalid ones hold the page of the
    // program, which invalidated them
    for (arg, want) in [
        (4, [1, 17, 1007, 0, 0, 0, 0]),
        (5, [1, 16, 0, 1008, 0, 0, 0]),
    ] {
        let r = e.ask(arg);
        println!("cache {arg}: {r:?}");
        assert_eq!(r, want);
        assert!(e.m.bus.peek(CODE - 0x6000, heap.len()) == heap);
    }
    // The two counters have no model
    assert_eq!(e.ask(6), [1, 0, 0, 0, 0, 0, 0]);
    assert!(e.m.bus.peek(CODE - 0x6000, heap.len()) == heap);
    assert_eq!(e.ask(7)[0], 0x10);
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
    // One word of a line fetched, then two
    for (arg, c) in [(4, 8), (5, 0)] {
        let r = e.ask(arg);
        println!("replace {arg}: {r:x?}");
        assert_eq!(r, [1, 8, 0, c, 8, 8, 0]);
        assert!(e.m.bus.peek(CODE - 0x6000, heap.len()) == heap);
    }
    assert_eq!(e.ask(6)[0], 0x10);
}

/// Against the camera's times. An instruction takes 2 cycles here, whatever it is: 1 too few for a load, 3 too few for
/// the multiplication, and 1 too many for a turn of the empty loop.
#[test]
fn cost() {
    // Cycles of the whole loop on the camera, the first and the second time; what the emulator leaves out of one access
    const CAMERA: [([u32; 2], f64); 15] = [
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
        ([784, 784], 0.),
        ([720, 720], 0.),
        ([464, 464], 0.),
        ([784, 784], 1.),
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
    assert_eq!(e.ask(17)[0], 0x10);
}

/// The stock firmware's semaphore for the flash, free
fn free_flash(e: &mut Example) {
    e.m.bus.poke32(0xb_8278, 0x31_0000);
    e.m.bus.poke(0x31_0000, &[3, 0, 0, 0, 0, 0, 0, 0, 1, 0]);
}

/// What cost.s puts back; reads of the flash; code in the internal RAM; and writes in a row, of which the camera takes 8 cycles for each past the cache, and 2 for each of the first 11 through it.
#[test]
fn cost_others() {
    const SRAM: u32 = 0xf800_0400;
    const TIMER_G: u32 = 0xc002_00c0;
    let mut e = Example::new("cost");
    let old: Vec<u8> = (0..512u32).map(|i| (i / 3) as u8).collect();
    e.m.bus.poke(SRAM, &old);
    e.m.bus.per.write(TIMER_G + 8, 0x1234, !0, 0);
    let base = e.ask(0);
    assert_eq!(e.ask(15)[0], 0x12); // no semaphore
    free_flash(&mut e);
    for arg in 11..17 {
        let r = e.ask(arg);
        let each = (r[1] as f64 - base[1] as f64) / 64.;
        println!("cost {arg}: {r:?}, {each:.2} each");
        assert_eq!(r[0], 1);
        // The camera: 414, 78 from the cache. For 15, the flash, it has 39214 and 39972, which is not modelled
        if arg == 16 {
            assert!((r[2] - r[3]).abs_diff(414 - 78) <= 4);
        }
        assert!(e.m.bus.peek(SRAM, 512) == old);
        assert_eq!(e.reg(TIMER_G + 8), 0x1234);
        assert_eq!(e.m.bus.read32(R_CACHE_CTRL + 4), 0);
    }
    for kind in [0x100, 0x200] {
        let t = [0, 1, 11, 64].map(|n| e.ask(kind + n)[1]);
        println!("cost 0x{kind:x} + 0, 1, 11, 64: {t:?}");
        let each = if kind == 0x100 { 2 } else { 8 };
        assert!((t[2] - t[0]).abs_diff(11 * each) <= 2, "{t:?}");
        // The camera: 284 to 294 through the cache, as its write buffer is full. The model has none
        assert!((t[3] - t[0]).abs_diff(64 * each) <= 10, "{t:?}");
        assert_eq!(e.ask(kind + 65)[0], 0x10);
    }
    // What the other arguments give is as before
    assert!(e.ask(10)[1].abs_diff(e.ask(0)[1]) < 200);
    // Another task has the flash; timer G runs
    e.m.bus.poke(0x31_0008, &[0]);
    assert_eq!(e.ask(15)[0], 0x12);
    e.m.bus.per.write(TIMER_G, 0x2061, !0, 0);
    assert_eq!(e.ask(12)[0], 0x12);
}

/// Write back, the flash through the cache, lockdown, as on the camera, but for the times of the flash, which are not
/// modelled: 466, 560, 12 and 13870 cycles there.
#[test]
fn modes() {
    let mut e = Example::new("modes");
    let heap: Vec<u8> = (0..0xe000u32).map(|i| (i / 11) as u8).collect();
    e.m.bus.poke(CODE - 0xe000, &heap);
    assert_eq!(e.ask(1)[0], 0x12);
    free_flash(&mut e);
    for arg in 0..3 {
        let r = e.ask(arg);
        println!("modes {arg}: {r:x?}");
        match arg {
            0 => assert_eq!(r, [1, 7, 1, 2, 2, 2, 0x203]),
            1 => assert_eq!((r[0], r[5], r[6]), (1, 1, 4)),
            _ => assert_eq!(r, [1, 0xc_07f1, 1, 1, 0x7fe, 4, 2]),
        }
        assert!(e.m.bus.peek(CODE - 0xe000, heap.len()) == heap);
        assert_eq!(e.m.bus.read32(R_CACHE_CTRL), 3);
        assert_eq!(e.m.bus.read32(R_CACHE_CTRL + 4), 0);
    }
    assert_eq!(e.ask(3)[0], 0x10);
    e.m.bus.write32(R_CACHE_CTRL + 4, 1);
    assert_eq!(e.ask(0)[0], 0x11);
}

/// Of the loads from the flash: the address, the cycle without the time of accesses, whether the cache had the line
fn watch_flash(e: &mut Example, arg: u32) -> ([u32; 7], Vec<(u32, u64, bool)>, u64) {
    let (mut reads, mut off, mut cycle) = (vec![], 0, 0);
    let r = e.ask_and(arg, |m| {
        cycle += CYCLES_PER_INSTRUCTION;
        off += (m.cpu.cpsr() & 0xc0 == 0xc0) as u64 * CYCLES_PER_INSTRUCTION;
        let pc = m.cpu.pc();
        let w = m.bus.peek32(pc);
        // ldr with an offset of 0, or with r8 added after it, as all reads of the flash here
        if !matches!(w & 0x0ff0_0fff, 0x0590_0000 | 0x0690_0008) {
            return;
        }
        let a = m.cpu.reg(w as usize >> 16 & 15);
        if !matches!(a >> 28, 3 | 0xb) {
            return;
        }
        m.bus.write32(R_CACHE_CTRL + 4, 4);
        let tag = |w: u32| m.bus.read32(0xf700_0000 + w * 0x10_0000 + (a & 0xff0));
        let held = (0..4).map(tag).any(|t| t == 1 << 19 | (a >> 12 & 0x3_ffff));
        m.bus.write32(R_CACHE_CTRL + 4, 0);
        reads.push((a, cycle, held));
    });
    (r, reads, off)
}

/// Which words of the flash readahead.s reads, how long after one another, and from a line that the cache has or not. The
/// time of a read of the flash is not modelled: on the camera it is 22 to 618 cycles, by the order. The rest is put back, and nothing
/// is written to the flash controller.
#[test]
fn readahead() {
    const TIMER_F: u32 = 0xc002_00a0;
    const CFG: u32 = R_CACHE_CTRL + 4;
    let mut e = Example::new("readahead");
    let size = std::fs::metadata(image::dumps_dir().join("../tools/ram/examples/readahead.bin"));
    assert!(size.unwrap().len() <= 0x800); // the lines under test are in the sets after it
    let cpsr = e.m.cpu.cpsr();
    e.m.cpu.set_cpsr(cpsr & !0xc0);
    assert_eq!(e.ask(0)[0], 0x12);
    free_flash(&mut e);
    e.m.bus.per.write(TIMER_F + 8, 0x1234, !0, e.m.cpu.steps);
    let memory = e.m.bus.peek(0, 0x80_0000);
    e.m.bus.log.entries.clear();
    let mut before = 0;
    for (kind, further) in [0, 12, 16, 4, 0x1_0000].into_iter().enumerate() {
        for n in [0, 1, 8, 200, 496, 1000] {
            let (r, reads, off) = watch_flash(&mut e, (kind as u32) << 16 | n);
            println!("readahead {kind}, {n}: {r:?}, interrupts off for {off} cycles");
            assert_eq!((r[0], reads.len()), (1, 4));
            assert!(off < 72_000);
            for (i, two) in reads.chunks(2).enumerate() {
                let (first, second) = (two[0], two[1]);
                let window = if kind < 3 { 3 } else { 0xb };
                assert_eq!((first.0 >> 28, first.0 & 0x800), (window, 0x800));
                assert_eq!(second.0, first.0 + further);
                assert_ne!(first.0, before);
                before = first.0;
                // The cache has the line of the first read at the second, and no other
                assert_eq!((first.2, second.2), (false, kind < 2));
                // From read to read: the loop, and three instructions more
                assert_eq!(second.1 - first.1, 4 * (n as u64 + 1) + 6);
                // The program's own measure of the wait: the loop, and one read of the timer, 7 cycles
                let waited = r[2 + 3 * i];
                assert!(waited.abs_diff(4 * (n + 1) + 7) <= 1, "{waited} for {n}");
                assert!(r[1 + 3 * i] <= 40 && r[3 + 3 * i] <= 40, "{r:?}");
            }
            assert!(reads[2].1 - reads[1].1 > 5000);
        }
    }
    for (order, step) in [0, 4, -4, 16, 0x1_c710].into_iter().enumerate() {
        let (r, reads, off) = watch_flash(&mut e, 0x5_0000 | order as u32);
        println!("readahead, order {order}: {r:x?}, interrupts off for {off} cycles");
        assert_eq!((r[0], reads.len()), (1, 64));
        // The camera takes up to some 610 cycles more for each of the 64
        assert!(off + 64 * 610 < 72_000);
        for (row, start) in reads.chunks(32).zip([0xb001_0000u32, 0xb004_0000]) {
            for (i, x) in row.iter().enumerate() {
                assert_eq!(x.0, start.wrapping_add_signed(step * i as i32));
                assert!(x.0 < 0xb080_0000);
            }
        }
        assert!(reads[32].1 - reads[31].1 > 5000);
        // The loop's own time is right: a read of the flash takes no time here
        assert!((r[1].abs_diff(r[3])).max(r[2].abs_diff(r[3])) < 32 * 30);
    }
    // Written: timer F, and of the cache the commands only, but for the watch above
    let mut a = written_by_program(&e.m);
    a.retain(|a| *a != CFG);
    println!("written: {a:x?}");
    assert!(a.iter().all(|a| [
        TIMER_F,
        TIMER_F + 8,
        R_CACHE_CTRL + 0x10,
        R_CACHE_CTRL + 0x18
    ]
    .contains(a)));
    assert_eq!((e.reg(TIMER_F), e.reg(TIMER_F + 8)), (0, 0x1234));
    assert_eq!(e.m.bus.read32(R_CACHE_CTRL), 3);
    assert_eq!(e.m.cpu.cpsr() & 0xc0, 0);
    // The memory: only the stack, the state of the USB code and the answer have changed
    let now = e.m.bus.peek(0, 0x80_0000);
    let answer = CODE + 0x90..CODE + 0xc0;
    let own = |a: u32| (0x3d_ff00..0x3e_0000).contains(&a) || (ST..ST + 0x5c).contains(&a);
    for (a, _) in (0u32..)
        .zip(memory.iter().zip(&now))
        .filter(|(_, (x, y))| x != y)
    {
        assert!(own(a) || answer.contains(&a), "{a:#x}");
    }

    for arg in [1001, 0x5_0005, 0x6_0000, 0xff_ffff] {
        assert_eq!(e.ask(arg)[0], 0x10);
    }
    e.m.bus.write32(CFG, 1);
    assert_eq!(e.ask(0)[0], 0x11);
    e.m.bus.write32(CFG, 0);
    e.m.bus.per.write(TIMER_F, 0x2061, !0, e.m.cpu.steps);
    assert_eq!(e.ask(0)[0], 0);
    assert_eq!(e.reg(TIMER_F) & 0x7fff, 0x2061);
}

/// Which words of the flash readahead2.s reads, and when; the time of a read is not modelled. The rest is put back, as
/// for readahead.s, with which it shares the code for this.
#[test]
fn readahead2() {
    const TIMER_F: u32 = 0xc002_00a0;
    const STARTS: [u32; 5] = [0, 4, 8, 0xc, 0xfc];
    let pack = |kind: u32, start: u32, d: i32, n: u32| {
        kind << 22 | start << 19 | (d as u32 & 0xff) << 11 | n
    };
    let halves = |r: &[u32; 7]| -> [u32; 12] {
        std::array::from_fn(|i| r[1 + i / 2] >> (16 * (i % 2)) & 0xffff)
    };
    let mut e = Example::new("readahead2");
    let cpsr = e.m.cpu.cpsr();
    e.m.cpu.set_cpsr(cpsr & !0xc0);
    assert_eq!(e.ask(0)[0], 0x12);
    free_flash(&mut e);
    e.m.bus.per.write(TIMER_F + 8, 0x1234, !0, e.m.cpu.steps);
    let memory = e.m.bus.peek(0, 0x80_0000);
    e.m.bus.log.entries.clear();
    let mut before = 0;
    for (start, d, n) in [
        (0, 0, 0),
        (0, 4, 24),
        (4, -4, 749),
        (3, 64, 1250),
        (1, 127, 49),
        (2, -128, 9),
    ] {
        let (r, reads, off) = watch_flash(&mut e, pack(0, start, d, n));
        let v = halves(&r);
        println!("readahead2, pairs {start} {d} {n}: {v:?}, interrupts off for {off} cycles");
        assert_eq!((r[0], reads.len()), (1, 8));
        assert!(off + 8 * 610 < 72_000);
        for (i, two) in reads.chunks(2).enumerate() {
            let (a, b) = (two[0].0, two[1].0);
            assert_eq!((a >> 24, a & 0xff), (0xb0, STARTS[start as usize]));
            assert_eq!(b, a.wrapping_add_signed(4 * (d + i as i32)));
            assert!(a < 0xb080_0000 && b < 0xb080_0000 && a & !0xff != before & !0xff);
            before = a;
            assert_eq!(two[1].1 - two[0].1, 4 * (n as u64 + 1) + 6);
            assert!(
                v[3 * i + 1].abs_diff(4 * (n + 1) + 7) <= 1 && v[3 * i] <= 40 && v[3 * i + 2] <= 40
            );
            assert!(i == 0 || two[0].1 - reads[2 * i - 1].1 > 5000);
        }
    }
    for (kind, start, d, n) in [
        (1, 0, 1, 0),
        (2, 0, 1, 0),
        (1, 4, -4, 1249),
        (2, 1, 64, 199),
    ] {
        let (r, reads, off) = watch_flash(&mut e, pack(kind, start, d, n));
        let v = halves(&r);
        println!("readahead2, 24 in a row, {kind} {start} {d} {n}: {v:?}, interrupts off for {off} cycles");
        assert_eq!((r[0], reads.len()), (1, 25));
        assert!(off + 25 * 620 < 72_000);
        for (i, x) in reads.iter().enumerate() {
            assert_eq!(x.0, reads[0].0.wrapping_add_signed(4 * d * i as i32));
        }
        assert_eq!(reads[0].0 & 0xff, STARTS[start as usize]);
        assert!((reads[1].1 - reads[0].1).abs_diff(4 * (n as u64 + 1)) <= 10);
        assert!(v.iter().all(|t| (10..40).contains(t)));
    }
    for d in [1i32, -1, 4, 256, -256] {
        let (r, reads, off) = watch_flash(&mut e, 3 << 22 | d as u32 & 0x7ff);
        println!("readahead2, 32 in a row, {d}: {r:x?}, interrupts off for {off} cycles");
        assert_eq!((r[0], reads.len()), (1, 64));
        assert!(off + 64 * 620 < 72_000);
        for (row, start) in reads.chunks(32).zip([0xb004_0000u32, 0xb030_0000]) {
            for (i, x) in row.iter().enumerate() {
                assert_eq!(x.0, start.wrapping_add_signed(4 * d * i as i32));
            }
        }
        assert!(r[1].abs_diff(r[3]).max(r[2].abs_diff(r[3])) < 32 * 30);
    }
    let mut a = written_by_program(&e.m);
    a.retain(|a| *a != R_CACHE_CTRL + 4);
    assert_eq!(
        a,
        [
            TIMER_F,
            TIMER_F + 8,
            R_CACHE_CTRL + 0x10,
            R_CACHE_CTRL + 0x18
        ]
    );
    assert_eq!((e.reg(TIMER_F), e.reg(TIMER_F + 8)), (0, 0x1234));
    assert_eq!(e.m.bus.read32(R_CACHE_CTRL), 3);
    assert_eq!(e.m.cpu.cpsr() & 0xc0, 0);
    // The memory outside the program: only the stack and the state of the USB code have changed
    let now = e.m.bus.peek(0, 0x80_0000);
    let own = |a: u32| {
        (0x3d_ff00..0x3e_0000).contains(&a)
            || (ST..ST + 0x5c).contains(&a)
            || (CODE..CODE + 0x1000).contains(&a)
    };
    let changed = (0u32..)
        .zip(memory.iter().zip(&now))
        .find(|(a, (x, y))| x != y && !own(*a));
    assert_eq!(changed, None);
    for arg in [
        1251,
        pack(0, 5, 0, 0),
        pack(2, 7, 0, 0),
        3 << 22 | 1 << 11,
        0xff_ffff,
    ] {
        assert_eq!(e.ask(arg)[0], 0x10, "{arg:#x}");
    }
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

const RTC: u32 = 0xc004_0000;
const RTC_CTRL: u32 = RTC + 0x50;
/// The stock firmware's copy of the time: days, 16 bits, then a byte each for hours, minutes, seconds
const RTC_COPY: u32 = 0xc_cb50;

/// Beside the stock firmware. That bit 15 alone runs the clock, and that a write keeps the second, are the emulator's
/// guesses: this shows only that the program tells, and puts the clock and the stock firmware's copy back.
#[test]
fn rtcbits() {
    let mut c = disk_mode("rtcbits");
    let m = &mut c.m;
    let regs = |m: &mut Machine| {
        [0x50, 0x58, 0x10, 0x14, 0x18, 0xd010_0054 - RTC]
            .map(|o| m.bus.per.read(RTC + o, m.cpu.steps).0)
    };
    let packed = |s: u64| ((s % 60) | ((s / 60 % 60) << 8) | ((s / 3600 % 24) << 16)) as u32;
    // Both clocks and the copy, against the power unit's counter, which the program never touches
    let right = |m: &mut Machine| {
        let truth = packed(m.bus.per.pmu.seconds());
        let rtc = [0, 4, 8].map(|o| m.bus.per.read(RTC + o, m.cpu.steps).0);
        assert_eq!(rtc[0] | (rtc[1] << 8) | (rtc[2] << 16), truth);
        let [_, _, h, min, s] = m.bus.peek(RTC_COPY, 5)[..] else {
            panic!()
        };
        assert_eq!([s, min, h, 0], truth.to_le_bytes());
    };
    let since = |a: &[u32], b: &[u32]| {
        let d = b[1].wrapping_sub(a[1]) as u16 as f64;
        let ticks = (b[0] - a[0]) as f64 * 5625.0;
        (d + 65536.0 * ((ticks - d) / 65536.0).round()) / UNITS
    };
    let before = regs(m);
    // An hour ends during the first pause
    let start = 9 * 3600 + 59 * 60 + 57;
    m.bus.per.pmu.set_seconds(start);
    for (i, v) in [57, 59, 9].into_iter().enumerate() {
        let steps = m.cpu.steps;
        m.bus.per.write(RTC + 4 * i as u32, v, !0, steps);
        m.bus.poke(RTC_COPY + 4 - i as u32, &[v as u8]);
    }
    let begin = |m: &mut Machine, bit| {
        for _ in 0..4 {
            let r = ask_over_usb(m, 0x2_0000 | bit, |_| ());
            if r[0] != 2 {
                return r;
            }
        }
        panic!("no new second");
    };
    // The changes of the time in the seconds after a moment
    let watch = |m: &mut Machine, from: [u32; 2], seconds: f64| {
        let mut found = vec![];
        loop {
            let r = ask_over_usb(m, 0x1_0000, |_| ());
            assert!(r[0] == 1 || r[0] == 2);
            let t = since(&from, &r[1..3]);
            if r[0] == 1 {
                found.push((t, r[4], r[3]));
            }
            if t > seconds {
                return found;
            }
        }
    };
    for (bit, runs) in [(0, true), (0x8000, false), (0x200, true)] {
        m.bus.log.entries.clear();
        let r = begin(m, bit);
        println!("rtcbits, bit {bit:#x}: {r:x?}");
        assert_eq!((r[0], r[5], r[3]), (1, 0x8200 & !bit, r[4]));
        assert_eq!(regs(m)[0], 0x8200 & !bit);
        let found = watch(m, [r[1], r[2]], 3.2);
        println!("  changes: {found:x?}");
        assert_eq!(found.len(), if runs { 3 } else { 0 });
        for (i, f) in found.iter().enumerate() {
            assert!((f.0 - 1.0 - i as f64).abs() < 0.02);
        }
        let r = ask_over_usb(m, 0x4_0000, |_| ());
        println!("  put back: {r:x?}");
        assert_eq!(
            (r[0], r[3], r[4], r[6]),
            (1, r[4], r[4], if runs { 0 } else { 3 })
        );
        right(m);
        assert_eq!(regs(m), before);
        let mut touched = vec![];
        if !runs {
            touched.extend([RTC, RTC + 4, RTC + 8]);
        }
        if bit != 0 {
            touched.push(RTC_CTRL);
        }
        assert_eq!(written_by_program(m), touched);
        assert_eq!(ask_over_usb(m, 0x4_0000, |_| ())[0], 0x11);
    }
    for n in [30, 70] {
        let start = begin(m, 0);
        assert_eq!(start[0], 1);
        let mut w = ask_over_usb(m, 0x3_0000 | n, |_| ());
        if n > 55 {
            assert_eq!(w[0], 2, "too early");
            let steps = 144_000_000 / 5 / CYCLES_PER_INSTRUCTION;
            assert_eq!(m.run(steps, &[], |_| ()), Stop::Limit);
            w = ask_over_usb(m, 0x3_0000 | n, |_| ());
        }
        println!("rtcbits, written after {n} ticks: {w:x?}");
        assert_eq!((w[0], w[5]), (1, w[4] + 10));
        let after = since(&start[1..3], &w[1..3]);
        assert!((after - n as f64 / 100.0).abs() < 0.02);
        let found = watch(m, [w[1], w[2]], 1.4);
        println!("  changes: {found:x?}");
        assert!((found[0].0 + after - 1.0).abs() < 0.02);
        // A new start must wait until the time is back
        assert_eq!(ask_over_usb(m, 0x2_0000, |_| ())[0], 0x11);
        let r = ask_over_usb(m, 0x4_0000, |_| ());
        println!("  put back: {r:x?}");
        assert_eq!(
            (r[0], r[3], r[6]),
            (1, r[4], 1),
            "the copy went on by itself"
        );
        right(m);
        assert_eq!(regs(m), before);
    }
}

#[test]
fn rtcbits_limits() {
    let new = || beside_registers("rtcbits", &[(RTC_CTRL, 0x8200)]);
    for arg in [
        0, 1, 0x1_0001, 0x2_0001, 0x2_8200, 0x2_0400, 0x3_0009, 0x3_005b, 0x4_0001, 0x5_0000,
    ] {
        let mut e = new();
        assert_eq!(e.ask(arg)[0], 0x10, "{arg:#x}");
        assert_eq!(written(&e.m), []);
    }
    let start = 0x2_8000;
    for (arg, a, v, result) in REFUSALS
        .iter()
        .flat_map(|r| [0x1_0000, start, 0x3_0020].map(|arg| (arg, r.0, r.1, r.2)))
        .chain([
            (start, RTC_CTRL, 0x8000, 0x11),
            (start, RTC_CTRL, 0x200, 0x11),
            (start, RTC_COPY + 4, 7, 0x11),
            (0x3_0020, RTC_CTRL, 0x8200, 0x11),
            (0x4_0000, RTC_CTRL, 0x8200, 0x11),
        ])
    {
        let mut e = new();
        if a >> 28 == 0 {
            e.m.bus.poke32(a, v);
        } else {
            e.m.bus.per.write(a, v, !0, e.m.cpu.steps);
        }
        e.m.bus.log.entries.clear();
        assert_eq!(e.ask(arg)[0], result, "{arg:#x}, {a:#x}");
        assert_eq!(written(&e.m), []);
    }
    // Near midnight
    let mut e = new();
    for (o, v) in [(4, 50), (8, 23)] {
        e.m.bus.per.write(RTC + o, v, !0, e.m.cpu.steps);
    }
    e.m.bus.poke(RTC_COPY + 2, &[23, 50, 0]);
    e.m.bus.log.entries.clear();
    assert_eq!(e.ask(start)[0], 0x11);
    assert_eq!(written(&e.m), []);
    // The ticks stand still: the number of turns ends each command, and the control register is back all the same
    let mut e = beside_registers("rtcbits", &[(RTC_CTRL, 0x200)]);
    assert_eq!(e.ask(0x1_0000)[0], 2);
    let mut e = new();
    let r = (0..4).map(|_| e.ask(start)).find(|r| r[0] != 2).unwrap();
    println!("rtcbits, no ticks: {r:x?}");
    assert_eq!((r[0], e.reg(RTC_CTRL)), (1, 0x200));
    let r = e.ask(0x4_0000);
    println!("rtcbits, put back without ticks: {r:x?}");
    assert_eq!((r[0], e.reg(RTC_CTRL)), (2, 0x8200));
}

const TIMERF_CTRL: u32 = 0xc002_00a0;
const TIMEBASEA_CTRL: u32 = 0xc003_0000;
const IRQMASK_LOW: u32 = 0xd010_0054;

/// What the timers example must put back: timers F to H, time bases A and B, and the masks. Not the overflow flags.
fn timers_state(m: &mut Machine) -> Vec<u32> {
    let timers = (0..3).flat_map(|i| [(i * 0x20, 0x7fff), (i * 0x20 + 8, !0)]);
    let mut regs: Vec<_> = timers.map(|(o, mask)| (TIMERF_CTRL + o, mask)).collect();
    regs.extend([(TIMEBASEA_CTRL, 0x7fff), (TIMEBASEA_CTRL + 4, 0x7fff)]);
    regs.extend([(IRQMASK, !0), (IRQMASK_LOW, !0)]);
    let read = |(a, mask)| m.bus.per.read(a, m.cpu.steps).0 & mask;
    regs.into_iter().map(read).collect()
}

fn milliseconds(m: &Machine, start: u64) -> u64 {
    (m.cpu.steps - start) * CYCLES_PER_INSTRUCTION / 144_000
}

/// Lets time base A, at 2 Hz, begin a half of its period: `high`, or not
fn wait_for_base_a(c: &mut camera::Camera, high: bool) {
    const HALF: u64 = 8192;
    for wanted in [!high, high] {
        while c.m.bus.per.timebase.is_high(HALF) != wanted {
            c.run(0.005);
        }
    }
}

/// Beside the stock firmware, with the results of the camera, and everything put back.
#[test]
fn timers() {
    let mut c = disk_mode("timers");
    // So that what is put back is not only zeros
    for i in 0..3 {
        let (m, a) = (&mut c.m, TIMERF_CTRL + i * 0x20);
        m.bus.per.write(a, 0x61 + i, !0, m.cpu.steps);
        m.bus.per.write(a + 8, 0x1234_5600 + i, !0, m.cpu.steps);
    }
    let m = &mut c.m;
    m.bus.per.write(TIMEBASEA_CTRL + 4, 2, !0, m.cpu.steps);
    let before = timers_state(m);
    // Time base A runs, as on the camera
    assert_eq!(before[6..8], [0x2002, 2]);

    // Source B, with source A 1, clock / 256, then 5, constantly 1
    for b in 0..16 {
        // Time base A was at 1 for the whole of the first, and gave no count in the second
        if b == 4 {
            wait_for_base_a(&mut c, true);
        }
        let m = &mut c.m;
        let start = m.cpu.steps;
        let r = ask_over_usb(m, 0x110 | b, |_| ());
        println!("timers, source B {b}: {r:x?}");
        let part = r[1] as f64 / r[2] as f64;
        assert_eq!((r[0], r[5] & 0x7fff), (1, 0x2001 | b << 4));
        assert!((35156..35400).contains(&r[2]) && milliseconds(m, start) < 200);
        let periods = [128, 64, 16].get(b as usize).copied();
        match (b, periods) {
            (_, Some(n)) => {
                assert!((part - 0.5).abs() < 0.04, "{part}");
                assert!((n - 1..=n + 1).contains(&r[3]));
                assert!(r[4].abs_diff(35156 / n / 2) < 12);
            }
            (4 | 6 | 12 | 13 | 15, _) => {
                assert!((part - 1.0).abs() < 0.001, "{part}");
                assert_eq!((r[3], r[4]), (0, 0));
            }
            (7, _) => assert!((2..=4).contains(&r[1])),
            _ => assert_eq!((r[1], r[3]), (0, 0)),
        }
        assert_eq!(timers_state(m), before);

        if b == 4 {
            wait_for_base_a(&mut c, false);
        }
        let m = &mut c.m;
        let r = ask_over_usb(m, 0x150 | b, |_| ());
        println!("timers, source B {b}, source A 5: {r:x?}");
        assert_eq!(r[0], 1);
        match (b, periods) {
            // One more if the wave is at 1 at the start
            (_, Some(n)) => assert!((n..=n + 1).contains(&r[1])),
            (6 | 12 | 13 | 15, _) => assert_eq!(r[1], 1),
            (7, _) => assert!((2..=4).contains(&r[1])),
            _ => assert_eq!(r[1], 0),
        }
        assert_eq!(timers_state(m), before);
    }

    let m = &mut c.m;
    for arg in 0x200..=0x202 {
        let r = ask_over_usb(m, arg, |_| ());
        println!("timers, width: {r:x?}");
        assert_eq!(r[..4], [1, 0xfff0, 0xffff, 0xfff0]);
        // 16 counts at 4096 Hz
        assert!(r[4].abs_diff(2197) < 30 && r[5].abs_diff(r[4]) < 2);
        assert_eq!((r[6] & 0xffff, r[6] >> 16), (4, 0xa064));
        assert_eq!(timers_state(m), before);
    }

    // Time base B. The first flag comes at any moment of a period, as the divider goes on
    for setting in 0..4 {
        let start = m.cpu.steps;
        let r = ask_over_usb(m, 0x310 | setting, |_| ());
        println!("timers, time base B: {r:x?}, {} ms", milliseconds(m, start));
        let period = 562_500 / (8 << setting);
        assert_eq!((r[0], r[4], r[6]), (1, 0, 0x2000 | setting));
        assert!(milliseconds(m, start) < 600);
        assert!(r[2] <= period + 30);
        assert!(r[1] == (146_250 - r[2]) / period + 1);
        assert!(r[3].abs_diff((r[1] - 1) * period) < 30);
        assert_eq!(timers_state(m), before);
    }
    // A runs, so its own test does nothing; once it is off, 4 Hz, a flag or two in 0.26 s
    assert_eq!(ask_over_usb(m, 0x303, |_| ())[0], 0x11);
    m.bus.per.write(TIMEBASEA_CTRL, 0x8000, !0, m.cpu.steps);
    let r = ask_over_usb(m, 0x303, |_| ());
    println!("timers, time base A: {r:x?}");
    assert_eq!((r[0], r[4], r[6]), (1, 0, 0x2003));
    assert!((1..=2).contains(&r[1]));
    m.bus.per.write(TIMEBASEA_CTRL, 0x2002, !0, m.cpu.steps);

    // The highest number, whatever the order in which they were raised
    for (arg, numbers) in [
        (0x400, 0x001c_1c1c),
        (0x401, 0x001c_1c1c),
        (0x402, 0x0017_181c),
        (0x403, 0x0017_181c),
    ] {
        m.bus.log.entries.clear();
        let mut waiting = 0;
        let r = ask_over_usb(m, arg, |m| {
            let mut up =
                |i: u32| m.bus.per.read(TIMERF_CTRL + i * 0x20, m.cpu.steps).0 & 0x4000 != 0;
            if (0..3).any(&mut up) {
                waiting += 1;
                assert_eq!(m.cpu.cpsr() & 0xc0, 0xc0, "at {:#x}", m.cpu.pc());
            }
        });
        println!("timers, which IRQ: {r:x?}");
        assert!(waiting > 0);
        assert_eq!((r[0], r[1], r[5]), (1, 0, 7));
        assert_eq!((r[2], r[3]), (numbers, numbers));
        assert!(r[4] < 20, "interrupts off for {} units", r[4]);
        assert_eq!(timers_state(m), before);
        let ours = written_by_program(m);
        assert!(ours
            .iter()
            .all(|a| { *a == IRQMASK_LOW || (TIMERF_CTRL..TIMERF_CTRL + 0x60).contains(a) }));
    }
    // The stock firmware goes on: its ticks
    let ticks = m.bus.peek32(TICKS);
    c.run(0.1);
    assert!(c.m.bus.peek32(TICKS) - ticks >= 9);
}

#[test]
fn timers_limits() {
    let new = || {
        // The interrupt of external line 0 is masked: there is no handler
        let set = [
            (IRQMASK, 0xdeec_6650),
            (IRQMASK_LOW, !0),
            (0xd010_0038, 0),
            (KECON, 9),
        ];
        beside_registers("timers", &set)
    };
    let groups = [0x116, 0x200, 0x310, 0x400, 0x500];
    for arg in [
        0, 1, 0xff, 0x106, 0x126, 0x203, 0x210, 0x304, 0x320, 0x404, 0x501, 0x1_0116, 0xff_ffff,
    ] {
        let mut e = new();
        assert_eq!(e.ask(arg)[0], 0x10, "argument {arg:#x}");
        assert_eq!(written(&e.m), []);
    }
    let mut more = vec![
        (IRQMASK, 0x9eec_6650, 0x11),
        (0xd010_0038, 1, 0x11),
        (TIMEBASEA_CTRL + 4, 0x4000, 0x11),
    ];
    more.extend([4, 8, 9, 12].map(|b| (IRQMASK_LOW, !(1 << b), 0x11)));
    for i in 0..3 {
        more.extend([0x2061, 0x4061].map(|v| (TIMERF_CTRL + i * 0x20, v, 0x11)));
    }
    for (a, v, result) in REFUSALS.iter().chain(&more) {
        for arg in groups {
            let mut e = new();
            if *a >> 28 == 0 {
                e.m.bus.poke32(*a, *v);
            } else {
                e.m.bus.per.write(*a, *v, !0, e.m.cpu.steps);
            }
            e.m.bus.log.entries.clear();
            assert_eq!(e.ask(arg)[0], *result, "{a:#x} = {v:#x}, {arg:#x}");
            assert_eq!(written(&e.m), []);
        }
    }
    // Time base A runs on the camera: only its own test needs it free, and nothing else touches it
    for (arg, refused) in [
        (0x116, false),
        (0x200, false),
        (0x400, false),
        (0x303, true),
    ] {
        let mut e = new();
        e.m.bus.per.write(TIMEBASEA_CTRL, 0xa002, !0, e.m.cpu.steps);
        e.m.bus.log.entries.clear();
        assert_eq!(e.ask(arg)[0] == 0x11, refused, "{arg:#x}");
        assert!(
            written(&e.m).iter().all(|w| w.0 != TIMEBASEA_CTRL),
            "{arg:#x}"
        );
    }
    let mut e = new();
    let cpsr = e.m.cpu.cpsr();
    e.m.cpu.set_cpsr(cpsr | 0x80);
    assert_eq!(e.ask(0x400)[0], 0x13);
    assert_eq!(written(&e.m), []);

    // Timer D stands still once the program has begun: the ticks end it, or the number of turns
    for arg in [0x116, 0x200, 0x310] {
        for ticks in [true, false] {
            let mut e = new();
            let before = timers_state(&mut e.m);
            let start = e.m.cpu.steps;
            let r = e.ask_and(arg, |m| {
                if ticks {
                    tick(m);
                }
                let mut on = |a| m.bus.per.read(a, m.cpu.steps).0 & 1 << 13 != 0;
                if on(TIMERF_CTRL) || on(TIMEBASEA_CTRL + 4) {
                    m.bus.per.write(TIMERD_CTRL, 0, !0, m.cpu.steps);
                }
            });
            let ms = milliseconds(&e.m, start);
            println!("timers, {arg:#x}, timer D stopped, ticks {ticks}: {ms} ms");
            assert_eq!(r[0], 2);
            // 605 for the time bases, whose loop writes a register in each turn
            assert!(ms < 650);
            assert_eq!(timers_state(&mut e.m), before);
            assert_eq!(e.m.cpu.cpsr() & 0xc0, 0);
        }
    }
    // Another interrupt waits, the external line 1's, with a lower number: it is given last, and all is put back
    let mut e = new();
    e.m.bus.per.write(KECON, 0xb, !0, e.m.cpu.steps);
    e.m.bus.per.intc.edge(1);
    let r = e.ask_and(0x400, |m| {
        let ours = m.bus.per.read(IRQMASK_LOW, m.cpu.steps).0 | 1 << 10;
        let other = if ours & 1 << 4 == 0 { 1 << 10 } else { 0 };
        // The emulator looks at the controller every 64 instructions only, and there is no handler here
        m.cpu.irq_line = false;
        let mask = ours & !other;
        m.bus.per.write(IRQMASK_LOW, mask, !0, m.cpu.steps);
    });
    assert_eq!((r[0], r[1], r[2], r[5]), (1, 0, 0x161c_1c1c, 7));
    assert_eq!(e.reg(IRQMASK_LOW), !0);

    // An edge of external line 0 waits and is never served: nothing raised
    let mut e = new();
    e.m.bus.per.write(KECON, 9, !0, e.m.cpu.steps);
    e.m.bus.per.intc.edge(0);
    e.m.bus.log.entries.clear();
    assert_eq!(e.ask_and(0x400, tick)[0], 2);
    assert_eq!(written(&e.m), []);
    assert_eq!(e.m.cpu.cpsr() & 0xc0, 0);
}

const EXT_RTC: u32 = 0xc005_0000;
const EXT_RTC_ADDR: u32 = EXT_RTC + 4;
const EXT_RTC_WR_DATA: u32 = EXT_RTC + 8;
const EXT_RTC_REQ: u32 = EXT_RTC + 0xc;
const EXT_RTC_RD_DATA: u32 = EXT_RTC + 0x14;
/// The stock firmware's: address of the semaphore for the power unit
const LOCK: u32 = 0xb_c86c;
const PLLEN: u32 = 0xd000_005c;
/// The bit of IRQ 0x23
const ALARM_IRQ: u32 = 1 << 29;
const RING: u32 = 0x4_0000;
const PAST: u32 = 0x4_0001;
const PUT_BACK: u32 = 0x4_0002;

/// The program alone, with the semaphore free
fn extrtc_alone() -> Example {
    const SEMAPHORE: u32 = 0x3f_1000;
    let set = [(IRQMASK, 0xdeec_6650 & !ALARM_IRQ), (PLLEN, 0x971d)];
    let mut e = beside_registers("extrtc", &set);
    e.m.bus.poke32(LOCK, SEMAPHORE);
    e.m.bus.poke32(SEMAPHORE, 3);
    e.m.bus.poke32(SEMAPHORE + 8, 1);
    let pmu = &mut e.m.bus.per.pmu;
    pmu.set_seconds(5000);
    for (i, r) in pmu.regs.iter_mut().enumerate().take(0x30) {
        *r = i as u8 ^ 0x40;
    }
    pmu.regs[0] = 5;
    e
}

/// Reads or writes a register behind the window, as the stock firmware does
fn stock_access(m: &mut Machine, n: u32, write: Option<u32>) {
    let steps = m.cpu.steps;
    let mut put = |a, v| m.bus.per.write(a, v, !0, steps);
    put(EXT_RTC_ADDR, n);
    if let Some(v) = write {
        put(EXT_RTC_WR_DATA, v);
    }
    put(EXT_RTC_REQ, if write.is_some() { 3 } else { 2 });
}

/// What an interrupted task would find in the window: number, datum to write, datum read
fn window(m: &mut Machine) -> [u32; 3] {
    [EXT_RTC_ADDR, EXT_RTC_WR_DATA, EXT_RTC_RD_DATA].map(|a| m.bus.per.read(a, m.cpu.steps).0)
}

/// All that alarmflags must put back
fn alarm_state(m: &mut Machine) -> (Vec<u8>, u32) {
    let regs = m.bus.per.pmu.regs;
    let kept = [0].into_iter().chain(0x20..0x30).chain(0x40..0x100);
    let kept = kept.map(|i| regs[i]).collect();
    (kept, m.bus.per.read(IRQMASK, m.cpu.steps).0)
}

/// Beside the stock firmware: each register as the model has it, and nothing written but the number and the command.
/// The model has no delay, and its registers are mostly plain memory: this says nothing of the chip.
#[test]
fn extrtc() {
    let mut c = disk_mode("extrtc");
    // Nothing of the stock firmware uses the window in disk mode, with no button pressed
    c.m.bus.log.entries.clear();
    c.run(3.0);
    let log = &c.m.bus.log.entries;
    assert!(!log.is_empty() && log.keys().all(|k| k.0 >> 16 != EXT_RTC >> 16));

    let m = &mut c.m;
    let before = window(m);
    let regs = m.bus.per.pmu.regs;
    m.bus.log.entries.clear();
    let r = ask_over_usb(m, 0x1_0000, |_| ());
    println!("extrtc, window: {r:x?}");
    assert_eq!((r[0], r[1], r[5]), (1, 1, 1));
    assert_eq!([r[2], r[3], r[6]], before);
    let r = ask_over_usb(m, 0x3_0000, |_| ());
    assert_eq!(r, [1, 0, 0, 0, 0, 0, 0], "not modelled");
    assert_eq!(written_by_program(m), []);
    for (first, n) in [
        (0, 1),
        (2, 5),
        (8, 2),
        (0x21, 5),
        (0x40, 1),
        (0x50, 1),
        (0x60, 1),
        (0x62, 8),
        (0x81, 2),
    ] {
        let r = ask_over_usb(m, 0x2_0000 | n << 8 | first, |_| ());
        println!("extrtc, {first:#x}: {r:x?}");
        let bytes: Vec<u8> = r[1..].iter().flat_map(|w| w.to_le_bytes()).collect();
        let want = &regs[first as usize..][..n as usize];
        assert_eq!(r[0], 1);
        assert_eq!(
            (&bytes[..n as usize], &bytes[8..][..n as usize]),
            (want, want)
        );
        let old = before[0] as u8;
        assert_eq!(bytes[20..], [old, (first + n - 1) as u8, old, 1]);
        assert!(r[5] < 4);
    }
    // The counter, which 0x10 to 0x15 give too
    for arg in [0x2_0630, 0x2_0610] {
        let r = ask_over_usb(m, arg, |_| ());
        let seconds = m.bus.per.pmu.seconds() as u32;
        assert_eq!((r[0], r[3] >> 15 | (r[4] & 0xffff) << 17), (1, seconds));
    }
    assert_eq!(written_by_program(m), [EXT_RTC_ADDR, EXT_RTC_REQ]);
    assert_eq!(window(m)[..2], before[..2]);
    // R_EXTRTC_TIME0 to 5 are copies that a read brings up to date
    for i in (0..0x30).chain(0x36..0x100) {
        assert_eq!(m.bus.per.pmu.regs[i], regs[i], "{i:#x}");
    }
}

/// A task stopped halfway finds the window as it left it, and interrupts are off whenever it is not so.
#[test]
fn extrtc_restores_the_window() {
    for (n, write) in [(0x64, None), (0x13, None), (0x62, Some(0x77))] {
        for arg in [0x2_0862, 0x2_0121, RING] {
            let mut e = extrtc_alone();
            stock_access(&mut e.m, n, write);
            let before = window(&mut e.m);
            let mut changed = 0;
            let r = e.ask_and(arg, |m| {
                tick(m);
                if m.cpu.cpsr() & 0x80 == 0 {
                    let now = window(m);
                    assert_eq!(now[..2], before[..2], "at {:#x}", m.cpu.pc());
                    // A write leaves the datum read alone, and no task waits for one then
                    if write.is_none() {
                        assert_eq!(now[2], before[2], "at {:#x}", m.cpu.pc());
                    }
                } else {
                    changed += (window(m)[0] != n) as u32;
                }
            });
            assert_eq!(r[0], 1, "{arg:#x}");
            assert!(changed > 0);
        }
    }
}

#[test]
fn extrtc_limits() {
    let read = 0x2_0540;
    for arg in [
        0, 1, 0x1_0001, 0x2_0000, 0x2_0021, 0x2_0921, 0x2_0480, 0x2_0183, 0x3_0001, 0x4_0003,
        0x5_0001, 0x6_0e11, 0xff_ffff,
    ] {
        let mut e = extrtc_alone();
        assert_eq!(e.ask(arg)[0], 0x10, "{arg:#x}");
        assert_eq!(written(&e.m), []);
    }
    let all = [0x1_0000, read, 0x3_0000, RING, PAST, PUT_BACK, 0x5_0000];
    for (a, v, result) in REFUSALS {
        for arg in all {
            let mut e = extrtc_alone();
            if a >> 28 == 0 {
                e.m.bus.poke32(a, v);
            } else {
                e.m.bus.per.write(a, v, !0, e.m.cpu.steps);
            }
            e.m.bus.log.entries.clear();
            assert_eq!(e.ask(arg)[0], result, "{arg:#x}, {a:#x}");
            assert_eq!(written(&e.m), []);
        }
    }
    for arg in all {
        let mut e = extrtc_alone();
        let cpsr = e.m.cpu.cpsr();
        e.m.cpu.set_cpsr(cpsr | 0x80);
        assert_eq!(e.ask(arg)[0], 0x13);
        assert_eq!(written(&e.m), []);
    }
    for arg in [read, RING, PAST] {
        // No semaphore, then something else in its place
        for v in [0, 0x3f_1001, 0x90_0000, 0x3f_2000] {
            let mut e = extrtc_alone();
            e.m.bus.poke32(LOCK, v);
            assert_eq!(e.ask(arg)[0], 0x11, "{v:#x}");
            assert_eq!(written(&e.m), []);
        }
        for ticks in [true, false] {
            // Another task holds the semaphore
            let mut e = extrtc_alone();
            e.m.bus.poke32(0x3f_1008, 0);
            let start = e.m.cpu.steps;
            let r = e.ask_and(arg, |m| {
                if ticks {
                    tick(m);
                }
            });
            assert_eq!(r[0], 2);
            assert!(milliseconds(&e.m, start) < 600);
            assert_eq!(written(&e.m), []);
            // No access ends
            let mut e = extrtc_alone();
            stock_access(&mut e.m, 0x24, None);
            let before = window(&mut e.m);
            e.m.bus.per.pmu.stuck = true;
            let (start, mut off, mut longest) = (e.m.cpu.steps, 0, 0);
            let r = e.ask_and(arg, |m| {
                if ticks {
                    tick(m);
                }
                off = if m.cpu.cpsr() & 0x80 == 0 { 0 } else { off + 1 };
                longest = longest.max(off);
            });
            let us = longest * CYCLES_PER_INSTRUCTION / 144;
            let ms = milliseconds(&e.m, start);
            println!(
                "extrtc, {arg:#x}, no access ends, ticks {ticks}: {ms} ms, interrupts off {us} us"
            );
            assert_eq!(r[0], 3);
            assert!(us < 3200 && ms < 600);
            assert_eq!(window(&mut e.m), before);
            let mut touched: Vec<_> = written(&e.m).into_iter().map(|w| w.0).collect();
            touched.dedup();
            assert_eq!(touched, [EXT_RTC_ADDR, EXT_RTC_REQ]);
        }
    }
}

/// How the flag clears, and that a time gone by does not ring, are guesses of the emulator: this shows only that the
/// program sees them, and puts everything back.
#[test]
fn alarmflags() {
    let mut c = disk_mode("extrtc");
    let m = &mut c.m;
    m.bus.per.pmu.regs[0x21..0x26].copy_from_slice(&[9, 8, 7, 0, 0]);
    let before = alarm_state(m);
    assert_eq!(before.1 & ALARM_IRQ, 0);
    let number = window(m)[0];
    for (arg, rings) in [(RING, true), (PAST, false)] {
        m.bus.log.entries.clear();
        let start = m.cpu.steps;
        let mut enabled = 0;
        let r = ask_over_usb(m, arg, |m| {
            if m.bus.per.pmu.regs[0x50] != 0 {
                enabled += 1;
                assert_ne!(m.bus.per.read(IRQMASK, m.cpu.steps).0 & ALARM_IRQ, 0);
            }
        });
        println!(
            "alarmflags, {arg:#x}: {r:x?}, {} ms",
            milliseconds(m, start)
        );
        assert!(enabled > 0 && milliseconds(m, start) < 600);
        let status: Vec<u8> = r[1..3].iter().flat_map(|w| w.to_le_bytes()).collect();
        if rings {
            assert_eq!(status, [0, 0, 2, 2, 0, 0, 5, 0]);
            assert!((24..28).contains(&(r[4] & 0xffff)) && r[4] >> 16 == 1);
        } else {
            assert_eq!(status, [0, 0, 0, 0, 0, 0, 5, 0]);
            assert_eq!(r[4], 40);
        }
        assert_eq!(r[0], 1);
        assert_eq!(alarm_state(m), before);
        assert_eq!(window(m)[0], number);
        let ours = [EXT_RTC_ADDR, EXT_RTC_WR_DATA, EXT_RTC_REQ, IRQMASK];
        assert_eq!(written_by_program(m), ours);
        assert_eq!(ask_over_usb(m, PUT_BACK, |_| ())[0], 0x11);
    }
    // The stock firmware goes on
    let ticks = m.bus.peek32(TICKS);
    c.run(0.1);
    assert!(c.m.bus.peek32(TICKS) - ticks >= 9);
}

#[test]
fn alarmflags_limits() {
    // An alarm is set, or was; the unit is busy; the counter was just started, or is about to end
    for (i, v) in [(0x50, 2), (0x50, 4), (0x40, 2), (0x40, 4), (0, 0x15)] {
        for arg in [RING, PAST] {
            let mut e = extrtc_alone();
            e.m.bus.per.pmu.regs[i] = v;
            let before = alarm_state(&mut e.m);
            assert_eq!(e.ask(arg)[0], 0x11, "{i:#x}");
            assert_eq!(alarm_state(&mut e.m), before);
            let log = written(&e.m);
            assert!(log
                .iter()
                .all(|w| [EXT_RTC_ADDR, EXT_RTC_REQ].contains(&w.0)));
        }
    }
    for seconds in [3, 0x1_ff00_0000] {
        let mut e = extrtc_alone();
        e.m.bus.per.pmu.set_seconds(seconds);
        assert_eq!(e.ask(RING)[0], 0x11, "{seconds}");
    }
    let mut e = extrtc_alone();
    assert_eq!(e.ask(PUT_BACK)[0], 0x11);
    assert_eq!(written(&e.m), []);

    // The IRQ was masked, and stays so
    let mut e = extrtc_alone();
    e.m.bus.per.write(IRQMASK, !0, !0, e.m.cpu.steps);
    let before = alarm_state(&mut e.m);
    let r = e.ask_and(RING, tick);
    assert_eq!((r[0], r[2] >> 24), (1, 1));
    assert_eq!(alarm_state(&mut e.m), before);

    // The ticks stand still: the number of turns ends the wait
    let mut e = extrtc_alone();
    let before = alarm_state(&mut e.m);
    let start = e.m.cpu.steps;
    let r = e.ask(PAST);
    let ms = milliseconds(&e.m, start);
    println!("alarmflags, no ticks: {r:x?}, {ms} ms");
    assert_eq!((r[0], r[4]), (1, 0));
    assert!(ms < 1500);
    assert_eq!(alarm_state(&mut e.m), before);

    // The flag comes back as long as the alarm is on, as a comparison would have it: neither value clears it
    let mut e = extrtc_alone();
    let r = e.ask_and(PAST, |m| {
        tick(m);
        let regs = &mut m.bus.per.pmu.regs;
        regs[0x40] |= regs[0x50] & 2;
    });
    println!("alarmflags, the flag comes back: {r:x?}");
    assert_eq!((r[0], r[4] >> 16, r[1] >> 24, r[2] & 0xffff), (1, 1, 2, 2));
    assert_eq!(alarm_state(&mut e.m), before);

    // It stays for ever: the IRQ is left masked, until the flag can be cleared
    let mut e = extrtc_alone();
    let mut on = false;
    let r = e.ask_and(PAST, |m| {
        tick(m);
        on |= m.bus.per.pmu.regs[0x50] != 0;
        m.bus.per.pmu.regs[0x40] |= (on as u8) << 1;
    });
    assert_eq!((r[0], r[2] >> 8 & 0xff), (4, 2));
    assert_eq!(e.reg(IRQMASK), before.1 | ALARM_IRQ);
    assert_eq!(e.m.bus.per.pmu.regs[0x50], 0);
    assert_eq!(e.ask(RING)[0], 0x11);
    assert_eq!(e.ask(PUT_BACK)[0], 1);
    assert_eq!(alarm_state(&mut e.m), before);

    // The window fails once the alarm is on, or halfway through its five bytes; then it works again
    for halfway in [false, true] {
        let mut e = extrtc_alone();
        let start = e.m.cpu.steps;
        let old = e.m.bus.per.pmu.regs[0x23];
        let r = e.ask_and(RING, |m| {
            tick(m);
            let regs = &m.bus.per.pmu.regs;
            m.bus.per.pmu.stuck |= regs[0x50] != 0 || halfway && regs[0x23] != old;
        });
        let ms = milliseconds(&e.m, start);
        println!("alarmflags, the window fails: {r:x?}, {ms} ms");
        assert_eq!(r[0], 4);
        assert!(ms < 1500);
        assert_eq!(e.reg(IRQMASK), before.1 | ALARM_IRQ);
        assert_eq!(e.ask_and(PUT_BACK, tick)[0], 4);
        e.m.bus.per.pmu.stuck = false;
        assert_eq!(e.ask(PUT_BACK)[0], 1);
        assert_eq!(alarm_state(&mut e.m), before);
    }
}

/// The emulator keeps what is written, bit 15 too, as the camera does.
#[test]
fn pllen() {
    let mut c = disk_mode("extrtc");
    let m = &mut c.m;
    // As on the camera: 1 at reset, and the stock firmware keeps it
    assert_eq!(m.bus.per.read(PLLEN, m.cpu.steps).0, 0x971d);
    for kept in [false, true] {
        m.bus.log.entries.clear();
        let mut without = 0;
        let r = ask_over_usb(m, 0x5_0000, |m| {
            let v = m.bus.per.read(PLLEN, m.cpu.steps).0;
            assert_eq!(v & 0x7fff, 0x171d);
            if v >> 15 == 0 {
                without += 1;
                assert_eq!(m.cpu.cpsr() & 0xc0, 0xc0);
                if kept {
                    m.bus.per.write(PLLEN, 0x971d, !0, m.cpu.steps);
                }
            }
        });
        println!("pllen, bit kept {kept}: {r:x?}, {without} instructions without it");
        let read = if kept { 0x971d } else { 0x171d };
        assert_eq!(r[..6], [1, 0x971d, read, read, 0x971d, 0x02_0202]);
        assert_eq!(r[6] >> 16, 0x971d);
        assert!(without > 0 && without < 20 && r[6] & 0xffff < 4);
        assert_eq!(m.bus.per.read(PLLEN, m.cpu.steps).0, 0x971d);
        assert_eq!(written_by_program(m), [PLLEN]);
    }
}

#[test]
fn pllen_limits() {
    for v in [0x171d, 0x951d, 0x1_971d] {
        let mut e = extrtc_alone();
        e.m.bus.per.write(PLLEN, v, !0, e.m.cpu.steps);
        e.m.bus.log.entries.clear();
        assert_eq!(e.ask(0x5_0000)[0], 0x11, "{v:#x}");
        assert_eq!(written(&e.m), []);
        assert_eq!(e.m.cpu.cpsr() & 0xc0, 0);
    }
    // R_SYSTEM_POWER_STATE at 0 from the start, or once bit 15 was written
    let mut e = extrtc_alone();
    e.m.bus.per.sys.power_state = 0;
    assert_eq!(e.ask(0x5_0000)[0], 6);
    assert_eq!(written(&e.m), []);
    let mut e = extrtc_alone();
    let start = e.m.cpu.steps;
    let r = e.ask_and(0x5_0000, |m| {
        if m.bus.per.read(PLLEN, m.cpu.steps).0 == 0x171d {
            m.bus.per.sys.power_state = 0;
        }
    });
    println!("pllen, no R_SYSTEM_POWER_STATE: {r:x?}");
    assert_eq!((r[0], r[4], r[5]), (1, 0x971d, 2));
    assert!(milliseconds(&e.m, start) < 10);
    assert_eq!((e.reg(PLLEN), e.m.cpu.cpsr() & 0xc0), (0x971d, 0));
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

/// Source B 7 counts the falls of IOC13, the projector's refresh signal, and no other edge.
#[test]
fn panel() {
    let mut c = disk_mode("timers");
    let m = &mut c.m;
    let before = timers_state(m);
    let (mut n, mut near) = (0, [0; 4]);
    for _ in 0..4 {
        let r = ask_over_usb(m, 0x500, |_| ());
        println!("panel: {r:x?}");
        assert_eq!((r[0], r[5]), (1, 0x2075));
        let edges = r[2].to_le_bytes();
        assert!(edges.iter().all(|e| (10..14).contains(e)));
        assert!(r[1].abs_diff(edges[3] as u32) <= 1);
        n += r[1];
        for (sum, k) in near.iter_mut().zip(r[3].to_le_bytes()) {
            *sum += k as u32;
        }
        assert_eq!(timers_state(m), before);
    }
    assert!(near[3] == n && near[..3].iter().all(|k| *k <= n / 2));
}

/// The alarm that `wake` leaves on starts a camera that went off as its cable was pulled; the stock firmware then goes
/// off again by itself. `wakeoff` takes the alarm off.
#[test]
fn wake() {
    let mut c = disk_mode("extrtc");
    let before = c.m.bus.per.pmu.seconds();
    let r = ask_over_usb(&mut c.m, 0x6_003c, |_| ());
    println!("wake: {r:x?}");
    assert_eq!((r[0], r[2] - r[1], r[3]), (1, 60 * 128, 2));
    assert_eq!(ask_over_usb(&mut c.m, 0x6_003c, |_| ())[0], 0x11);
    let r = ask_over_usb(&mut c.m, 0x6_0000, |_| ());
    assert_eq!((r[0], r[2], r[3]), (1, 0, 0));
    assert_eq!(c.m.bus.per.pmu.regs[0x21..0x26], [0; 5]);
    assert_eq!(ask_over_usb(&mut c.m, 0x6_0e11, |_| ())[0], 0x10);

    assert_eq!(ask_over_usb(&mut c.m, 0x6_003c, |_| ())[0], 1);
    c.m.bus.per.sys.power = 0;
    assert_eq!(c.go(10.0), Stop::Off, "{}", c.out);
    let left = 60 - (c.m.bus.per.pmu.seconds() - before);
    println!(
        "wake: off with {left} s left, enable {:#x}",
        c.m.bus.per.pmu.regs[0x50]
    );
    assert!(!c.m.bus.per.pmu.sleep(left as f64 - 2.0));
    assert!(c.m.bus.per.pmu.sleep(5.0));
    c.m.restart();
    // Nothing outside shows it: off again before the blue LED would be lit
    let (mut off, mut lit) = (false, false);
    for _ in 0..100 {
        off = c.go(0.01) == Stop::Off;
        lit |= c.m.bus.per.blue_led() || c.m.bus.per.drives(pins::BACKLIGHT);
        if off {
            break;
        }
    }
    assert!(off && !lit);
}
