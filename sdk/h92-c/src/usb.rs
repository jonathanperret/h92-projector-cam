//! The camera as a serial port of the computer.
use crate::board::camera;
use core::ffi::c_void;
use h92::usb::Serial;

/// Starts it, if it was not.
fn serial() -> Serial {
    camera().usb.serial()
}

#[no_mangle]
pub extern "C" fn h92_usb_start(print_too: bool) {
    serial();
    h92::usb::print_too(print_too)
}
#[no_mangle]
pub extern "C" fn h92_usb_is_open() -> bool {
    serial().is_open()
}
#[no_mangle]
pub unsafe extern "C" fn h92_usb_read(to: *mut c_void, size: usize) -> usize {
    if to.is_null() || size == 0 {
        return 0;
    }
    // SAFETY: the caller's block, not null
    serial().read(unsafe { core::slice::from_raw_parts_mut(to.cast(), size) })
}
#[no_mangle]
pub unsafe extern "C" fn h92_usb_write(from: *const c_void, size: usize) -> usize {
    if from.is_null() || size == 0 {
        return 0;
    }
    // SAFETY: the caller's block, not null
    serial().write(unsafe { core::slice::from_raw_parts(from.cast(), size) })
}
#[no_mangle]
pub extern "C" fn h92_usb_room() -> usize {
    serial().room()
}
