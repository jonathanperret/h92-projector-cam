use super::*;
use crate::buttons::Button;
use alloc::vec;

/// The critical sections of the tests, each of which runs in a thread of its own
mod section {
    use std::cell::Cell;
    use std::sync::atomic::{AtomicBool, Ordering};
    static TAKEN: AtomicBool = AtomicBool::new(false);
    std::thread_local!(static INSIDE: Cell<bool> = const { Cell::new(false) });
    struct Section;
    critical_section::set_impl!(Section);
    // SAFETY: one thread at a time, which may enter again
    unsafe impl critical_section::Impl for Section {
        unsafe fn acquire() -> u32 {
            let again = INSIDE.replace(true);
            while !again && TAKEN.swap(true, Ordering::Acquire) {
                std::thread::yield_now();
            }
            again as u32
        }
        unsafe fn release(again: u32) {
            if again == 0 {
                INSIDE.set(false);
                TAKEN.store(false, Ordering::Release);
            }
        }
    }
}

fn at(ms: u64) -> Instant {
    // SAFETY: a number of microseconds. Without the camera there is no clock to ask
    unsafe { core::mem::transmute::<u64, Instant>(ms * 1000) }
}
fn ask(s: &mut State, request: u8, value: u16, most: usize) -> Option<Vec<u8>> {
    s.give(request, value, most, at(5000))
}

#[test]
fn a_file_in_parts() {
    let mut s = State::new();
    let mut order = |o, v, d: &[u8]| s.take(o, v, d, at(0));
    // Without a file; of no length; too long
    assert!(!order(DATA, 0, b"x") && !order(SHOW, 1, b""));
    assert!(!order(FILE, 0, &0u32.to_le_bytes()) && !order(FILE, 0, &0x1_0001u32.to_le_bytes()));
    assert!(!order(FILE, 0, b"abc"));
    assert!(order(FILE, 0, &6u32.to_le_bytes()));
    assert!(!order(DATA, 0, b"") && !order(DATA, 1, b"x") && !order(DATA, 0, b"1234567"));
    assert!(order(DATA, 0, b"123") && order(DATA, 0, b"123") && !order(SHOW, 1, b""));
    assert!(!order(DATA, 3, b"4567") && order(DATA, 3, b"456"));
    assert!(order(SHOW, 1, b"") && !order(SHOW, 1, b""));
    // The next file can come while that one waits
    assert!(order(FILE, 0, &1u32.to_le_bytes()) && order(DATA, 0, b"x") && !order(SHOW, 1, b""));
    assert!(matches!(&s.job, Some(Job::Show(f)) if f == b"123456"));
    s.uncover();
    assert!(s.job.is_none() && !s.wanted);
}

#[test]
fn refused_orders() {
    let mut s = State::new();
    let mut order = |o, v, d: &[u8]| s.take(o, v, d, at(0));
    assert!(!order(0, 0, b"") && !order(STATUS, 0, b"") && !order(0xFF, 0, b"1234"));
    assert!(!order(LAMP, 2, b"") && !order(LAMP, 1, b"x") && !order(TAKE, 2, b"") && !order(SHOW, 2, b""));
    assert!(!order(BUTTONS, 0, &[1, 0, 0x11, 0x27]) && order(BUTTONS, 0, &[1, 0, 0x10, 0x27]));
    assert!(!order(BUTTONS, 0, &[1, 1, 1, 0]) && !order(BUTTONS, 0, &[1, 0, 1]));
    assert!(!order(SET_TIME, 0, &[0; 7]) && !order(SET_TIME, 0, &[0xFF; 8]));
    // One job at a time
    assert!(order(SET_TIME, 0, &[0; 8]) && !order(SET_TIME, 0, &[0; 8]) && !order(ASK_TIME, 0, b""));
}

#[test]
fn answers() {
    let mut s = State::new();
    assert_eq!(ask(&mut s, BUTTONS, 0, 64), None);
    assert_eq!(ask(&mut s, PICTURE, 0, 64), None);
    let mut picture = Pixels::new(PIXELS).unwrap();
    picture.as_mut_slice()[PIXELS - 2..].copy_from_slice(&[1, 2]);
    s.taken = Taken::Copy(picture);
    assert_eq!(ask(&mut s, PICTURE, 0, 64), Some(vec![0xFF, 0x9F, 0, 0]));
    assert_eq!(
        ask(&mut s, PICTURE, (PIXELS / 2 - 1) as u16, 64),
        Some(vec![1, 0, 1, 0, 2, 0])
    );
    assert_eq!(ask(&mut s, PICTURE, (PIXELS / 2) as u16, 64), None);
    assert_eq!(ask(&mut s, PICTURE, 0xFFFF, 64), None);
    // No room for anything
    assert_eq!(ask(&mut s, PICTURE, 0, 2), None);
    assert_eq!(ask(&mut s, TIME, 0, 64), Some(vec![0; 4]));
}

#[test]
fn status() {
    let mut s = State::new();
    (s.pictures, s.changes, s.changed, s.battery, s.events) = (3, 2, Micros::from_millis(4000), 512, 7);
    s.take(BUTTONS, 0, &[1 << Button::Ok as u8, 0, 80, 0], at(4990));
    s.trouble = Trouble::NoYear;
    let d = ask(&mut s, STATUS, 0, 4096).unwrap();
    let numbers = [
        3,
        2,
        1000,
        5000,
        512 | 7 << 16,
        CABLE as u32 | (LIGHT as u32) | 4 << 16 | 32 << 24,
        0,
    ];
    assert_eq!(d, numbers.map(u32::to_le_bytes).concat());
    assert_eq!(ask(&mut s, STATUS, 0, 5), Some(d[..5].to_vec()));
}

#[test]
fn nothing_is_left_when_the_computer_goes() {
    let mut s = State::new();
    s.asked = Some(at(0));
    s.take(BUTTONS, 0, &[1, 0, 80, 0], at(4990));
    s.take(FILE, 0, &6u32.to_le_bytes(), at(0));
    s.take(LAMP, 1, b"", at(0));
    s.taken = Taken::Live(0);
    s.gone();
    let d = ask(&mut s, STATUS, 0, 32).unwrap();
    assert_eq!((d[21], d[23]), (0, 0));
    assert!(!s.lamp && s.asked.is_none() && s.file.capacity() == 0);
    assert_eq!(ask(&mut s, PICTURE, 0, 64), None);
}
