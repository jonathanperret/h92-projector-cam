//! Messages for the computer: over USB, and in the emulator to the standard output, through the serial port. On the camera
//! that port stays off: while it is on, its output holds the screen's data line `IOA7` at 1, and no picture reaches the
//! panel, not even one of the stock firmware after it is started again (`soc/uart.md`).
use core::cell::RefCell;
use core::fmt::{Arguments, Write};
use critical_section::Mutex;
use gpcv2247f::{peripherals, uart::Uart};

static PORT: Mutex<RefCell<Option<Uart>>> = Mutex::new(RefCell::new(None));

pub(crate) fn start(token: peripherals::Uart1) {
    let port = Uart::off(token);
    critical_section::with(|cs| *PORT.borrow(cs).borrow_mut() = Some(port));
}

#[doc(hidden)]
pub fn print(args: Arguments) {
    crate::usb::print(args);
    critical_section::with(|cs| {
        // Busy only if a fault came in the middle of a message
        if let Ok(mut port) = PORT.borrow(cs).try_borrow_mut() {
            if let Some(port) = port.as_mut() {
                let _ = port.write_fmt(args);
            }
        }
    })
}

/// Prints a message for the computer.
#[macro_export]
macro_rules! print {
    ($($arg:tt)*) => { $crate::serial::print(core::format_args!($($arg)*)) };
}
/// Prints a line for the computer.
#[macro_export]
macro_rules! println {
    () => { $crate::print!("\n") };
    ($($arg:tt)*) => { $crate::serial::print(core::format_args!("{}\n", core::format_args!($($arg)*))) };
}
