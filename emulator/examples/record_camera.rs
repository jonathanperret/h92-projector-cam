//! Prints the stock firmware's accesses to the registers of the camera input, in order, while it starts the image sensor
//! or opens Video: instruction, program counter, R or W, address, value, in hexadecimal but for the first.
//! For ../tools/camera_writes.py, which turns them into tables for the H92 SDK.
//!
//!     record_camera start|adjust|video [READ]
//!
//! With READ, a hexadecimal number, reads of the registers in `STORED` give that instead of what was written: two runs
//! then tell which bits of a later write come from the read, and which from the code.
use h92emu::image;
use h92emu::log::Access;
use h92emu::machine::{Machine, Stop};
use std::io::Write;

/// Button codes: Right, OK
const NEXT: u32 = 8;
const OK: u32 = 1;
/// The first write of the start of the sensor, and the last, which lets MIPI in
const START: [u32; 2] = [0x33f6c, 0x1cc08];
/// The routine that sets noise reduction, sharpness and colour strength for the exposure, after the first pictures, and
/// its last write
const ADJUST: [u32; 2] = [0x2f9e0, 0x521c0];
/// From the part of the picture that Video takes (0x5223C) to the start of its scaler
const VIDEO: [u32; 2] = [0x5223c, 0x62854];

/// Blocks whose accesses are printed
const BLOCKS: [u32; 5] = [0xd080, 0xd0f0, 0xd140, 0xc00b, 0xd000];
const SENSOR_CLOCK: u32 = 0xd050_0244;
const WATCHDOG: u32 = 0xd000_002c;
const POWER_INPUTS: u32 = 0xd000_0068;

/// Registers that give back what was written, as far as the code's use of them shows: not flags or measurements.
fn stored(a: u32) -> bool {
    match a >> 16 {
        0xd080 => {
            !matches!(a & 0xffff, 0x164 | 0x67c | 0x248 | 0x340..=0x360 | 0x468..=0x4b8 | 0x800..)
        }
        0xd0f0 => a & 0xffff != 0x80,
        0xd140 => !matches!(a & 0xffff, 0x84 | 0xa0),
        0xd000 => matches!(a & 0xffff, 0x8 | 0xc | 0x10 | 0x1c | 0x58 | 0xe0),
        _ => a == SENSOR_CLOCK,
    }
}

fn of_interest(a: &Access) -> bool {
    a.addr == SENSOR_CLOCK
        || BLOCKS.contains(&(a.addr >> 16)) && ![WATCHDOG, POWER_INPUTS].contains(&a.addr)
}

fn run(m: &mut Machine, n: u64) {
    assert_eq!(m.run(n, &[], |_| ()), Stop::Limit);
}

/// Runs until the instruction at `pc` has been reached.
fn run_to(m: &mut Machine, pc: u32) {
    assert_eq!(m.run(400_000_000, &[pc], |_| ()), Stop::Breakpoint(pc));
}

/// The same, with every read of a stored register giving `read`.
fn record_to(m: &mut Machine, pc: u32, read: Option<u32>) {
    let mut seen = m.bus.log.record.as_ref().map_or(0, Vec::len);
    let stop = m.run(400_000_000, &[pc], |m| {
        let new = &mut m.bus.log.record.as_mut().unwrap()[seen..];
        seen += new.len();
        if let (Some(value), [a]) = (read, new) {
            if !a.write && a.size == 4 && stored(a.addr) {
                a.value = value;
                // Bits 15:12 of an ARM load: where the value goes
                let to = m.bus.peek32(m.bus.pc) >> 12 & 15;
                m.cpu.set_reg(to as usize, value);
            }
        }
    });
    assert_eq!(stop, Stop::Breakpoint(pc));
}

fn main() -> std::io::Result<()> {
    let args: Vec<String> = std::env::args().skip(1).collect();
    let [first, last] = match args.first().map(String::as_str) {
        Some("start") => START,
        Some("adjust") => ADJUST,
        Some("video") => VIDEO,
        _ => panic!("record_camera start|adjust|video [READ]"),
    };
    let read = args
        .get(1)
        .map(|v| u32::from_str_radix(v, 16).expect("a hexadecimal number"));

    let load = |f: &str| image::load(&image::dumps_dir().join(f)).unwrap();
    let mut m = Machine::from_reset(load("bootrom.bin"), load("flash.bin"));
    m.bus
        .per
        .flash
        .set_identity(&load("flash-identity.bin"))
        .unwrap();
    m.power_button(true);
    run(&mut m, 100_000_000);
    m.power_button(false);
    if first == VIDEO[0] {
        run(&mut m, 260_000_000);
        for (code, then) in [(NEXT, 30_000_000), (OK, 0)] {
            m.hold(Some(code));
            run(&mut m, 10_000_000);
            m.hold(None);
            run(&mut m, then);
        }
    }
    run_to(&mut m, first);
    m.bus.log.record = Some(Vec::new());
    record_to(&mut m, last, read);
    // The write at `last` itself
    run(&mut m, 1);
    let mut out = std::io::BufWriter::new(std::io::stdout().lock());
    for a in m
        .bus
        .log
        .record
        .take()
        .unwrap()
        .iter()
        .filter(|a| of_interest(a))
    {
        let kind = if a.write { 'W' } else { 'R' };
        writeln!(
            out,
            "{} {:x} {kind} {:x} {:x}",
            a.step, a.pc, a.addr, a.value
        )?;
    }
    out.flush()
}
