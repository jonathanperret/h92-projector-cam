//! Start and end, buttons, time, lights, battery, messages.
use core::cell::{RefCell, RefMut};
use core::ffi::{c_char, c_int};
use h92::buttons::{Button, Event};
use h92::{Instant, Micros, H92};

struct Camera(RefCell<Option<H92>>);
// SAFETY: one processor, and only the program uses it, never an interrupt
unsafe impl Sync for Camera {}
static CAMERA: Camera = Camera(RefCell::new(None));

/// The camera. Each function gives it back before it returns.
pub fn camera() -> RefMut<'static, H92> {
    RefMut::map(CAMERA.0.borrow_mut(), |h| {
        h.as_mut().expect("the program has not started")
    })
}

#[cfg(target_os = "none")]
mod start {
    use super::*;
    extern "C" {
        fn main() -> c_int;
    }
    h92::entry!(start);

    fn start(h: H92) {
        *CAMERA.0.borrow_mut() = Some(h);
        // SAFETY: the C program's `int main(void)`
        unsafe { main() };
    }
}

/// `h92_button` of the header.
fn number(button: Button) -> c_int {
    match button {
        Button::Projector => 1,
        Button::Left => 2,
        Button::Power => 3,
        Button::Shutter => 4,
        Button::Right => 5,
        Button::Ok => 6,
    }
}

fn millis(t: Micros) -> u32 {
    t.as_millis() as u32
}

/// `h92_event` of the header.
#[repr(C)]
pub struct ButtonEvent {
    button: c_int,
    pressed: bool,
    held_ms: u32,
}

#[no_mangle]
pub unsafe extern "C" fn h92_button_event(event: *mut ButtonEvent) -> bool {
    let Some(e) = camera().buttons.poll() else {
        return false;
    };
    let e = match e {
        Event::Pressed(k) => ButtonEvent {
            button: number(k),
            pressed: true,
            held_ms: 0,
        },
        Event::Released(k, t) => ButtonEvent {
            button: number(k),
            pressed: false,
            held_ms: millis(t),
        },
    };
    if !event.is_null() {
        // SAFETY: the caller's, not null
        unsafe { event.write(e) }
    }
    true
}
#[no_mangle]
pub extern "C" fn h92_button_held() -> c_int {
    camera().buttons.held().map_or(0, number)
}
#[no_mangle]
pub extern "C" fn h92_button_held_ms() -> u32 {
    millis(camera().buttons.held_for())
}
#[no_mangle]
pub extern "C" fn h92_buttons_held() -> u32 {
    camera().buttons.all_held().iter().map(|k| 1 << number(k)).sum()
}
#[no_mangle]
pub extern "C" fn h92_button_wait() -> c_int {
    number(camera().buttons.wait())
}
#[no_mangle]
pub extern "C" fn h92_button_wait_released() {
    camera().buttons.wait_released()
}

#[no_mangle]
pub extern "C" fn h92_micros() -> u64 {
    Instant::now().as_micros()
}
#[no_mangle]
pub extern "C" fn h92_millis() -> u32 {
    (h92_micros() / 1000) as u32
}
#[no_mangle]
pub extern "C" fn h92_sleep_ms(ms: u32) {
    h92::sleep(Micros::from_millis(ms.into()))
}
#[no_mangle]
pub extern "C" fn h92_sleep_us(us: u32) {
    h92::sleep(Micros(us.into()))
}

#[no_mangle]
pub extern "C" fn h92_projector(on: bool) {
    let mut h = camera();
    if on {
        h.projector.on()
    } else {
        h.projector.off()
    }
}
#[no_mangle]
pub extern "C" fn h92_projector_is_on() -> bool {
    camera().projector.is_on()
}
#[no_mangle]
pub extern "C" fn h92_projector_buttons(on: bool) {
    camera().buttons.set_projector_buttons(on)
}
#[no_mangle]
pub extern "C" fn h92_led(on: bool) {
    camera().led.set(on)
}
#[no_mangle]
pub extern "C" fn h92_screen_light(on: bool) {
    camera().screen.set_light(on)
}

#[no_mangle]
pub extern "C" fn h92_battery_raw() -> c_int {
    camera().buttons.battery_raw().into()
}
#[no_mangle]
pub extern "C" fn h92_battery_level() -> c_int {
    camera().buttons.battery_level().map_or(-1, c_int::from)
}
#[no_mangle]
pub extern "C" fn h92_external_power() -> bool {
    h92::external_power()
}

#[no_mangle]
pub extern "C" fn h92_random() -> u32 {
    // The generator gives 15 bits
    let r = h92::random;
    (r() & 0x7FFF) << 17 ^ (r() & 0x7FFF) << 8 ^ r() & 0x7FFF
}

#[no_mangle]
pub unsafe extern "C" fn h92_print(s: *const c_char) {
    // SAFETY: the caller's text
    h92::print!("{}", unsafe { crate::text(s) })
}

#[cfg(target_os = "none")]
#[no_mangle]
pub extern "C" fn h92_leave() -> ! {
    h92::exec::leave()
}
#[cfg(target_os = "none")]
#[no_mangle]
pub extern "C" fn h92_leave_to_disk() -> ! {
    if h92::exec::has_home() || !h92::external_power() {
        h92::exec::leave()
    }
    h92::usb::restart_to_loader()
}
#[no_mangle]
pub extern "C" fn h92_restart() -> ! {
    h92::restart()
}
#[no_mangle]
pub extern "C" fn h92_power_off() -> ! {
    h92::power_off()
}
#[no_mangle]
pub unsafe extern "C" fn h92_panic(message: *const c_char) -> ! {
    // SAFETY: the caller's text
    panic!("{}", unsafe { crate::text(message) })
}
/// For `assert.h`.
#[no_mangle]
pub unsafe extern "C" fn h92_assert_failed(what: *const c_char, file: *const c_char, line: c_int) -> ! {
    // SAFETY: texts of the compiler's
    let (what, file) = unsafe { (crate::text(what), crate::text(file)) };
    panic!("{file}:{line}: assert({what}) failed")
}
