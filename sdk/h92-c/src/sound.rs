//! Sound.
use crate::board::camera;
use core::ffi::{c_int, c_void};
use h92::sound::{Play, Voice};

#[no_mangle]
pub extern "C" fn h92_sound_volume(step: c_int) {
    camera().sound.set_volume(step.clamp(0, 10) as u8)
}
#[no_mangle]
pub extern "C" fn h92_sound_output_rate(rate: u32) -> u32 {
    let mut h = camera();
    if rate != 0 {
        h.sound.set_output_rate(rate);
    }
    h.sound.output_rate()
}
#[no_mangle]
pub extern "C" fn h92_sound_tone(hz: u32, ms: u32) -> u32 {
    camera().sound.tone(hz, ms).number()
}
#[no_mangle]
pub unsafe extern "C" fn h92_sound_play(
    samples: *const i16,
    count: usize,
    rate: u32,
    volume: c_int,
    looping: bool,
) -> u32 {
    if samples.is_null() || count == 0 {
        return 0;
    }
    // SAFETY: the caller's samples, which stay as long as they are played
    let samples: &'static [i16] = unsafe { core::slice::from_raw_parts(samples, count) };
    let volume = volume.clamp(0, u16::MAX.into()) as u16;
    let how = Play { rate, volume, looping };
    camera().sound.play_with(samples, how).number()
}

type Fill = unsafe extern "C" fn(samples: *mut i16, count: usize, data: *mut c_void) -> bool;
struct Stream(Fill, *mut c_void);
// SAFETY: the header says that `fill` is called in an interrupt; what it does there is the caller's business
unsafe impl Send for Stream {}
impl Stream {
    fn fill(&mut self, block: &mut [i16]) -> bool {
        // SAFETY: the caller's function, with a block that is all its own
        unsafe { (self.0)(block.as_mut_ptr(), block.len(), self.1) }
    }
}
#[no_mangle]
pub extern "C" fn h92_sound_stream(fill: Option<Fill>, data: *mut c_void) -> u32 {
    let Some(fill) = fill else {
        return 0;
    };
    let mut stream = Stream(fill, data);
    camera().sound.stream(move |block| stream.fill(block)).number()
}

#[no_mangle]
pub extern "C" fn h92_sound_stop(voice: u32) {
    Voice::from_number(voice).stop()
}
#[no_mangle]
pub extern "C" fn h92_sound_stop_all() {
    camera().sound.stop_all()
}
#[no_mangle]
pub extern "C" fn h92_sound_set(voice: u32, rate: u32, volume: c_int) {
    let v = Voice::from_number(voice);
    if rate != 0 {
        v.set_rate(rate);
    }
    v.set_volume(volume.clamp(0, u16::MAX.into()) as u16)
}
#[no_mangle]
pub extern "C" fn h92_sound_is_playing(voice: u32) -> bool {
    Voice::from_number(voice).is_playing()
}
#[no_mangle]
pub extern "C" fn h92_sound_load() -> u32 {
    camera().sound.load()
}

/// Keeps interrupts from coming, `fill` among them; whether they could before.
#[no_mangle]
pub extern "C" fn h92_interrupts_off() -> bool {
    let on = h92::chip::interrupt::enabled();
    h92::chip::interrupt::disable();
    on
}
#[no_mangle]
pub extern "C" fn h92_interrupts_restore(on: bool) {
    if on {
        // SAFETY: they were on before, as the caller says
        unsafe { h92::chip::interrupt::enable() }
    }
}
