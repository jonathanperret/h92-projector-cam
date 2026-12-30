//! Timers: C functions called in interrupts.
use crate::board::camera;
use core::cell::Cell;
use core::ffi::{c_int, c_void};
use critical_section::Mutex;
use h92::Micros;

type Tick = unsafe extern "C" fn(data: *mut c_void);
#[derive(Clone, Copy)]
struct Call(Tick, *mut c_void);
// SAFETY: the header says that `call` is called in an interrupt; what it does there is the caller's business
unsafe impl Send for Call {}

static CALLS: Mutex<[Cell<Option<Call>>; 3]> = Mutex::new([const { Cell::new(None) }; 3]);

fn tick<const N: usize>() {
    if let Some(Call(call, data)) = critical_section::with(|cs| CALLS.borrow(cs)[N].get()) {
        // SAFETY: the caller's function, with the caller's data
        unsafe { call(data) }
    }
}
const TICKS: [fn(); 3] = [tick::<0>, tick::<1>, tick::<2>];

/// Starts a timer with `start`, which has the timer and what it calls.
fn begin(
    timer: c_int,
    call: Option<Tick>,
    data: *mut c_void,
    start: impl FnOnce(&mut h92::chip::timer::Timer, fn()) -> bool,
) -> bool {
    let (Ok(n), Some(call)) = (usize::try_from(timer), call) else {
        return false;
    };
    let mut h = camera();
    let Some(t) = h.timers.get_mut(n) else {
        return false;
    };
    // Not the new function at the old pace
    t.stop();
    critical_section::with(|cs| CALLS.borrow(cs)[n].set(Some(Call(call, data))));
    start(t, TICKS[n])
}

#[no_mangle]
pub extern "C" fn h92_timer_every(timer: c_int, us: u32, call: Option<Tick>, data: *mut c_void) -> bool {
    begin(timer, call, data, |t, tick| t.every(Micros(us.into()), tick).is_ok())
}
#[no_mangle]
pub extern "C" fn h92_timer_at_hz(timer: c_int, hz: u32, call: Option<Tick>, data: *mut c_void) -> bool {
    begin(timer, call, data, |t, tick| t.at_hz(hz, tick).is_ok())
}
#[no_mangle]
pub extern "C" fn h92_timer_stop(timer: c_int) {
    let mut h = camera();
    if let Some(t) = usize::try_from(timer).ok().and_then(|n| h.timers.get_mut(n)) {
        t.stop()
    }
}
