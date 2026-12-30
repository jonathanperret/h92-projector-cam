//! The crate `h92` for programs in C. What each function does is in `include/h92.h`, the C library's part in the other
//! headers beside it.
//!
//! The runtime of `h92` starts the program and calls `main`. There are no threads: the camera is kept in one place, and
//! the functions here may be called from the program only, not from an interrupt.
#![cfg_attr(target_os = "none", no_std)]
// What a function wants of its pointers is C's own rule, or is said in the header.
#![allow(clippy::missing_safety_doc)]
extern crate alloc;

mod board;
mod card;
mod clock;
mod draw;
mod heap;
mod microphone;
mod printf;
mod sound;
mod stdlib;
mod string;
mod timers;
mod usb;

/// Text from C, for messages: bytes that are not UTF-8 are replaced. Null is an empty text.
unsafe fn text<'a>(s: *const core::ffi::c_char) -> alloc::borrow::Cow<'a, str> {
    if s.is_null() {
        return "".into();
    }
    // SAFETY: a C string, as the caller promises
    unsafe { core::ffi::CStr::from_ptr(s) }.to_string_lossy()
}
