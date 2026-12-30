//! Messages on the serial port: 115200 bauds, most likely on the board's pad `TX`. In the emulator they go to the
//! standard output.
use core::cell::RefCell;
use core::fmt::{Arguments, Write};
use critical_section::Mutex;
use gpcv2247f::{peripherals, uart::Uart};

static PORT: Mutex<RefCell<Option<Uart>>> = Mutex::new(RefCell::new(None));

pub(crate) fn start(token: peripherals::Uart1) {
    let port = Uart::new(token, 115_200);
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

/// Prints on the serial port. Interrupts wait meanwhile: 87 microseconds for each letter beyond what the port's queue
/// takes.
#[macro_export]
macro_rules! print {
    ($($arg:tt)*) => { $crate::serial::print(core::format_args!($($arg)*)) };
}
/// Prints a line on the serial port.
#[macro_export]
macro_rules! println {
    () => { $crate::print!("\n") };
    ($($arg:tt)*) => { $crate::serial::print(core::format_args!("{}\n", core::format_args!($($arg)*))) };
}
