//! The microphone.
use crate::board::camera;
use core::cell::RefCell;
use core::ffi::c_int;
use h92::microphone::{Listening, Microphone};

struct Recording(RefCell<Option<Listening<'static>>>);
// SAFETY: one processor, and only the program uses it, never an interrupt
unsafe impl Sync for Recording {}
static RECORDING: Recording = Recording(RefCell::new(None));

/// The microphone, for as long as the program runs.
fn microphone() -> &'static mut Microphone {
    // It is a token without content: two references to it cannot get in each other's way
    const { assert!(size_of::<Microphone>() == 0) };
    let microphone: *mut Microphone = &mut camera().microphone;
    // SAFETY: the camera stays in its place until the end, and see above
    unsafe { &mut *microphone }
}
unsafe fn room<'a>(samples: *mut i16, count: usize) -> &'a mut [i16] {
    match samples.is_null() || count == 0 {
        true => &mut [],
        // SAFETY: the caller's samples, for as long as the call
        false => unsafe { core::slice::from_raw_parts_mut(samples, count) },
    }
}

#[no_mangle]
pub extern "C" fn h92_mic_gain(gain: c_int) {
    microphone().set_gain(gain.clamp(0, 31) as u8)
}
#[no_mangle]
pub extern "C" fn h92_mic_start(rate: u32) -> bool {
    h92_mic_stop();
    let listening = microphone().listen(rate).ok();
    let started = listening.is_some();
    *RECORDING.0.borrow_mut() = listening;
    started
}
#[no_mangle]
pub unsafe extern "C" fn h92_mic_read(samples: *mut i16, count: usize) -> usize {
    // SAFETY: as the caller promises
    let samples = unsafe { room(samples, count) };
    RECORDING.0.borrow_mut().as_mut().map_or(0, |r| r.read(samples))
}
#[no_mangle]
pub extern "C" fn h92_mic_lost() -> u32 {
    RECORDING.0.borrow().as_ref().map_or(0, Listening::lost)
}
#[no_mangle]
pub extern "C" fn h92_mic_stop() {
    // Its end stops it
    *RECORDING.0.borrow_mut() = None;
}
#[no_mangle]
pub unsafe extern "C" fn h92_mic_record(samples: *mut i16, count: usize, rate: u32) -> bool {
    h92_mic_stop();
    // SAFETY: as the caller promises
    let samples = unsafe { room(samples, count) };
    microphone().record(samples, rate).is_ok()
}
