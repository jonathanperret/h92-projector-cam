//! The rotation engine and a scaler on pictures from the memory, `docs/hardware/examples.md`: alignment, times and the
//! order of reading of the first; formats, interpolation and placement of the second. `remote.py text` has the results.
#![no_std]
#![no_main]
use h92::chip::image_conv::{ImageConverter, Turn};
use h92::chip::regs::scaler::{INT_FLAG, R_SCALER_CTRL};
use h92::chip::{cache, mem, Peripherals};
use h92::prelude::*;

h92::entry!(main);

const W: usize = 240;
const H: usize = 160;
const OLD: u16 = 0x1234;

/// Pixels at a multiple of 64 bytes, and what is behind them
struct Area(Vec<u16>, usize);
impl Area {
    fn new(n: usize) -> Area {
        let v = vec![0u16; n + 64];
        let skip = (v.as_ptr() as usize).wrapping_neg() % 64 / 2;
        Area(v, skip)
    }
    fn all(&mut self) -> &mut [u16] {
        &mut self.0[self.1..]
    }
}
/// Past the cache
fn get(p: *const u16, i: usize) -> u16 {
    // SAFETY: the callers stay inside their areas
    unsafe { mem::uncached(p.wrapping_add(i)).read_volatile() }
}
fn put(p: *mut u16, i: usize, v: u16) {
    // SAFETY: the same
    unsafe { mem::uncached_mut(p.wrapping_add(i)).write_volatile(v) }
}

fn turn(c: &mut ImageConverter, from: *const u16, to: *mut u16) {
    // SAFETY: W * H pixels at both
    if unsafe { c.start(from, W, H, to, Turn::Right) }.is_err() {
        println!("rotation: busy before");
    }
}
/// One run of `SCALER0`, register by register
#[derive(Clone, Copy)]
struct Run {
    /// Input format, bits of the control register
    input: u32,
    background: u32,
    /// Pixels before the picture in the line
    at: u32,
    steps: (u32, u32),
}
/// As the driver does it: known to work, with VYUY in and RGB565 out
const KNOWN: Run = Run {
    input: 4 << 4,
    background: 0x8000_8080,
    at: 0,
    steps: (0xAAAA, 0xC000),
};
const LIMIT: Micros = Micros(20_000);

fn start(r: &Run, from: *const u16, to: *mut u16) {
    use h92::chip::regs::scaler::*;
    cache::drain();
    R_SCALER_CTRL.write(4);
    INT_CTRL.write(0);
    INT_FLAG.write(0xFFFE_FFFF);
    R_SCALER_CTRL.write(0);
    for reg in [
        R_SCALER_X_START,
        R_SCALER_Y_START,
        SCALER_50,
        SCALER_60,
        SCALER_34,
        FACTOR_CTRL,
        SCALER_C0,
        SCALER_C4,
        SCALER_D0,
        SCALER_D4,
        SCALER_B0,
        SCALER_B4,
    ] {
        reg.write(0);
    }
    SOURCE.write(1 << 16);
    R_SCALER_IN_WIDTH.write(H as u32 - 1);
    R_SCALER_IN_HEIGHT.write(W as u32 - 1);
    R_SCALER_OUT_WIDTH.write(r.at << 16 | 239);
    R_SCALER_OUT_HEIGHT.write(319);
    R_SCALER_X_FACTOR.write(r.steps.0);
    R_SCALER_Y_FACTOR.write(r.steps.1);
    IN_ADDR.write(mem::low_address(from));
    OUT_ADDR_A.write(mem::low_address(to));
    OUT_ADDR_B.write(mem::low_address(to));
    OUT_LINES.write(320);
    let formats = r.input | 4 << 8;
    R_SCALER_CTRL.write(r.input);
    R_SCALER_CTRL.write(formats);
    R_SCALER_OUT_BOND_COLOR.write(r.background);
    SCALER_38.write(0x8020);
    INT_CTRL.write(0xFFFF_BFFF);
    R_SCALER_CTRL.write(formats | 1);
}
/// Until `busy` ends; the time, or `None` after the limit
fn end(busy: impl Fn() -> bool) -> Option<u64> {
    let start = Instant::now();
    while busy() {
        if start.elapsed() > LIMIT {
            return None;
        }
    }
    Some(start.elapsed().0)
}
fn scaling() -> bool {
    !INT_FLAG.any(2)
}

/// Runs of equal pixels in a line of 240 of the output
fn runs(to: *const u16, line: usize) -> String {
    let at = |x: usize| get(to, line * 240 + x);
    let mut said = String::new();
    for x in 0..240 {
        if x == 0 || at(x) != at(x - 1) {
            said += &format!(" {x}:{:04x}", at(x));
        }
    }
    said
}

fn main(_: H92) {
    // SAFETY: nothing else in this program uses the blocks taken here
    let p = unsafe { Peripherals::steal() };
    let mut converter = ImageConverter::new(p.image_conv);
    let (mut rows, mut turned, mut out) = (Area::new(W * H + 64), Area::new(W * H + 64), Area::new(320 * 240));
    let (from, mid, to) = (
        rows.all().as_mut_ptr(),
        turned.all().as_mut_ptr(),
        out.all().as_mut_ptr(),
    );

    println!("-- rotation, 240 x 160: offsets in bytes, time, wrong pixels");
    for (a, b) in [(0, 0), (16, 0), (0, 16), (8, 0), (0, 8), (4, 0), (0, 4), (2, 0), (0, 2)] {
        for i in 0..W * H {
            put(from, a + i, (i as u16).wrapping_mul(13));
        }
        for i in 0..W * H + 64 {
            put(mid, i, OLD);
        }
        turn(&mut converter, from.wrapping_add(a), mid.wrapping_add(b));
        let us = end(|| converter.is_busy());
        let wrong = (0..W * H + 64)
            .filter(|i| {
                let want = match i.checked_sub(b) {
                    Some(n) if n < W * H => (((H - 1 - n % H) * W + n / H) as u16).wrapping_mul(13),
                    _ => OLD,
                };
                get(mid, *i) != want
            })
            .count();
        println!("+{}, +{}: {us:?} us, {wrong}", 2 * a, 2 * b);
    }
    // The first pixels of all lines or columns change after 500 us: those already read stay as they were
    for (name, step, n) in [("lines", W, H), ("columns", 1, W)] {
        for i in 0..W * H {
            put(from, i, 0);
        }
        turn(&mut converter, from, mid);
        sleep(Micros(500));
        for i in 0..n {
            put(from, i * step, OLD);
        }
        end(|| converter.is_busy());
        let place = |i: usize| if step == 1 { i * H + H - 1 } else { H - 1 - i };
        let read = (0..n).filter(|i| get(mid, place(*i)) != OLD).count();
        println!("after 500 us, {read} of {n} {name} read");
    }

    println!("-- scaler, 160 x 240 to 240 x 320: time, flags, control, pixels of 3 bands");
    // Bands of 80 lines
    for i in 0..W * H {
        let colour = [0xF800, 0x07E0, if i % 2 == 0 { 0x1234 } else { 0xA55A }][i / H / 80];
        put(mid, i, colour);
    }
    let run = |name: &str, r: &Run| {
        for i in 0..320 * 240 {
            put(to, i, OLD);
        }
        start(r, mid, to);
        let us = end(scaling);
        let (flags, control) = (INT_FLAG.read(), R_SCALER_CTRL.read());
        let p = |y: usize, x: usize| get(to, y * 240 + x);
        println!(
            "{name}: {us:?} {flags:x} {control:x}; {:x} {:x} {:x} {:x}",
            p(50, 120),
            p(160, 120),
            p(270, 120),
            p(270, 121)
        );
    };
    for input in [0x40, 0x1_0040, 0x2_0040, 0x3_0040, 0x6_0040, 0] {
        run(&format!("in {input:x}"), &Run { input, ..KNOWN });
    }
    // White, then white on the pixels 40 and 41 of black lines; grey is the background
    println!("-- placed: runs of equal pixels in line 100");
    for only in [false, true] {
        for i in 0..W * H {
            let white = !only || i % H / 2 == 20;
            put(mid, i, if white { 0xFF80 } else { 0x0080 });
        }
        for at in [0, 1, 14, 16] {
            let placed = Run {
                at,
                steps: (0xC000, 0xC000),
                background: 0x8080_8080,
                ..KNOWN
            };
            start(&placed, mid, to);
            end(scaling);
            println!("at {at}:{}", runs(to, 100));
        }
    }
    println!("-- done");
}
