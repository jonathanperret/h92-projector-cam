//! How far the processor's clock goes above 144 MHz, in steps of 4.5 MHz (`docs/hardware/soc/clocks-power.md`). Each step
//! lasts some 0.1 s, with interrupts off: work in the cache, and patterns through the memory. 144 MHz again after each.
//! Uses neither the flash nor the card. `remote.py text` has the results.
#![no_std]
#![no_main]
use core::hint::black_box;
use h92::chip::regs::{system::*, timer::*};
use h92::chip::system::feed_watchdog;
use h92::chip::{cache, mem};
use h92::prelude::*;

h92::entry!(main);

/// 144 and 166.5 MHz; at 171 MHz the camera hung, and the watchdog restarted it
const FIRST: u32 = 0x1D;
const LAST: u32 = 0x22;
/// 162 MHz
const LONG: u32 = 0x21;
/// Timer G, from the 32768 Hz clock, which does not follow the processor's
const G: usize = 6;
const WORDS: usize = 64 * 1024;

fn khz(n: u32) -> u32 {
    (n * 18_000 + 54_000) / 4
}
fn settled() {
    for _ in 0..1_000_000 {
        if R_SYSTEM_POWER_STATE.read() != 0 {
            break;
        }
    }
}
fn set(n: u32) {
    cache::drain();
    settled();
    R_SYSTEM_PLLEN.modify(|v| v & !0x3F | n);
    settled();
}
fn slow_count() -> u32 {
    R_TIMERA_UPCOUNT.step(G, STRIDE).read() & 0xFFFF
}
/// How often `work` runs in 512 counts, 1/64 s
fn often(mut work: impl FnMut()) -> u32 {
    let first = slow_count();
    while slow_count() == first {}
    let start = slow_count();
    let mut n = 0;
    while slow_count().wrapping_sub(start) & 0xFFFF < 512 {
        work();
        n += 1;
    }
    n
}
/// Multiplications, shifts and additions, in the cache
#[inline(never)]
fn sum(mut x: u32) -> u32 {
    let mut s = 0u32;
    for _ in 0..1000 {
        x = x.wrapping_mul(1_664_525).wrapping_add(1_013_904_223);
        s = s.rotate_left(5) ^ (x >> 7);
    }
    s
}

struct Found {
    cached: u32,
    uncached: u32,
    wrong_sums: u32,
    wrong_words: u32,
}

fn step(memory: &mut [u32], right: u32, seed: u32) -> Found {
    let mut wrong_sums = 0;
    let cached = often(|| wrong_sums += (sum(black_box(1)) != right) as u32);
    let p = mem::uncached(memory.as_ptr());
    let uncached = often(|| {
        for i in 0..16 {
            // SAFETY: inside
            unsafe { p.add(i * 64).read_volatile() };
        }
    });
    feed_watchdog();
    let pattern = |i: usize| (i as u32).wrapping_mul(0x9E37_79B9) ^ seed;
    let mut wrong_words = 0;
    for invert in [0, !0] {
        for (i, w) in memory.iter_mut().enumerate() {
            *w = pattern(i) ^ invert;
        }
        cache::drain();
        cache::invalidate(memory.as_ptr(), 4 * WORDS);
        wrong_words += memory
            .iter()
            .enumerate()
            .filter(|(i, w)| **w != pattern(*i) ^ invert)
            .count() as u32;
        feed_watchdog();
    }
    Found {
        cached,
        uncached,
        wrong_sums,
        wrong_words,
    }
}

fn main(mut h: H92) {
    let mut memory = vec![0u32; WORDS];
    let right = sum(black_box(1));
    let control = R_TIMERA_CTRL.step(G, STRIDE);
    let mut run = |n: u32| {
        critical_section::with(|_| {
            control.write(1 << 15);
            R_TIMERA_PRELOAD.step(G, STRIDE).write(0);
            control.write(0x2062);
            set(n);
            let found = step(&mut memory, right, n);
            set(FIRST);
            control.write(1 << 15);
            found
        })
    };
    println!("PLLEN {:x}", R_SYSTEM_PLLEN.read());
    for n in [FIRST, LAST] {
        println!("{} kHz:", khz(n));
        // Time for the computer to read that, in case it is the last
        sleep(Micros(1_500_000));
        let found = run(n);
        println!(
            "  cached {}, uncached {}, wrong: {} sums, {} words",
            found.cached, found.uncached, found.wrong_sums, found.wrong_words
        );
        if found.wrong_sums + found.wrong_words > 0 {
            break;
        }
    }
    // Is it the change of the clock, or the clock?
    for n in [FIRST + 1, LONG] {
        println!("2000 changes to {} kHz and back", khz(n));
        sleep(Micros(1_000_000));
        for _ in 0..200 {
            critical_section::with(|_| {
                for _ in 0..10 {
                    set(n);
                    set(FIRST);
                }
            });
        }
    }
    for n in [FIRST + 3, LONG] {
        println!("{} kHz for some 12 s:", khz(n));
        sleep(Micros(1_000_000));
        let (sums, words) = critical_section::with(|_| {
            control.write(1 << 15);
            R_TIMERA_PRELOAD.step(G, STRIDE).write(0);
            control.write(0x2062);
            set(n);
            let (mut sums, mut words) = (0, 0);
            for _ in 0..100 {
                let found = step(&mut memory, right, n);
                sums += found.wrong_sums;
                words += found.wrong_words;
            }
            set(FIRST);
            control.write(1 << 15);
            (sums, words)
        });
        println!("  wrong: {sums} sums, {words} words");
    }
    // As a program would use it: interrupts, USB and the screen go on. The time runs faster by as much
    for n in [FIRST + 3, LONG] {
        println!("{} kHz with interrupts and the screen:", khz(n));
        control.write(1 << 15);
        R_TIMERA_PRELOAD.step(G, STRIDE).write(0);
        control.write(0x2062);
        critical_section::with(|_| set(n));
        let (mut sums, mut words) = (0, 0);
        for i in 1..=300u32 {
            let found = step(&mut memory, right, i);
            sums += found.wrong_sums;
            words += found.wrong_words;
            h.screen.frame().fill(i as u16 * 77);
            if h.screen.show().is_err() {
                println!("  the screen did not answer");
            }
            if i % 60 == 0 {
                println!("  {i} times, wrong: {sums} sums, {words} words");
            }
        }
        critical_section::with(|_| set(FIRST));
        control.write(1 << 15);
    }
    println!("-- done, PLLEN {:x}", R_SYSTEM_PLLEN.read());
    sleep(Micros(5_000_000));
}
