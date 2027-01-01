//! Board support for the H92 projector camera: everything an app needs, in Rust.
//!
//! ```ignore
//! #![no_std]
//! #![no_main]
//! use h92::prelude::*;
//!
//! h92::entry!(main);
//!
//! fn main(mut h: H92) {
//!     h.screen.clear(Rgb565::BLACK).ok();
//!     h.screen.show().unwrap();
//!     while h.keys.wait() != Key::Ok {}
//! }
//! ```
//!
//! The app has the whole camera: the stock firmware does not run beside it. When `main` returns, whoever started
//! the app comes back: the launcher, or the camera restarts with the program in its flash ([`exec`]). **Holding the power
//! key for 3 seconds does the same at any time**, as long as interrupts are served.
#![cfg_attr(target_os = "none", no_std)]
extern crate alloc;

pub mod card;
pub mod clock;
#[cfg(target_os = "none")]
pub mod exec;
pub mod flash;
pub mod image;
pub mod keys;
pub mod lamp;
pub mod microphone;
mod panel;
pub mod program;
pub mod remote;
#[cfg(target_os = "none")]
mod rt;
pub mod screen;
pub mod sensor;
pub mod serial;
pub mod sound;
pub mod usb;

pub use embedded_graphics;
pub use gpcv2247f as chip;
pub use gpcv2247f::display::random;
pub use gpcv2247f::system::external_power;
pub use gpcv2247f::time::{sleep, Delay, Instant, Micros};
pub use gpcv2247f::TimedOut;

use gpcv2247f::i2c::I2c;
use gpcv2247f::timer::Timer;
use gpcv2247f::{dma, gpio, Peripherals};
#[cfg(target_os = "none")]
pub use rt::heap_free;

/// Restarts the camera, with the projector off.
pub fn restart() -> ! {
    lamp::set(false);
    gpcv2247f::system::restart()
}
/// Switches the camera off. With a charger or a computer on USB the chip keeps its supply: it then restarts, and the
/// stock firmware decides.
pub fn power_off() -> ! {
    lamp::set(false);
    gpcv2247f::system::power_off()
}

/// Names the app's main function, `fn(H92)`. When it returns, whoever started the app comes back: the launcher, or the
/// camera restarts. `entry!(main, home)` is for programs like the launcher, see [`exec`].
#[macro_export]
macro_rules! entry {
    ($main:path) => {
        $crate::entry!(@ $main, false);
    };
    ($main:path, home) => {
        $crate::entry!(@ $main, true);
    };
    (@ $main:path, $home:expr) => {
        #[no_mangle]
        static H92_IS_HOME: bool = $home;
        #[no_mangle]
        extern "C" fn h92_main(h: $crate::H92) {
            let main: fn($crate::H92) = $main;
            main(h)
        }
    };
}

/// What the launcher shows for the app: a title of 40 bytes at most, and an icon if there is one. Without this it shows
/// the file's name. `h92 icon` (`sdk/icon.py`) makes the icon's file from a picture.
///
/// ```ignore
/// h92::about!("Snake");
/// h92::about!("Snake", icon: include_bytes!("snake.565"));
/// ```
#[macro_export]
macro_rules! about {
    ($title:expr) => {
        $crate::about!($title, icon: b"");
    };
    ($title:expr, icon: $icon:expr) => {
        #[used]
        #[link_section = ".h92.about"]
        static H92_ABOUT: [u8; 2 + $title.len() + $icon.len()] = $crate::program::about_section($title, $icon);
    };
}

/// The usual names.
pub mod prelude {
    pub use crate::clock::DateTime;
    pub use crate::keys::{Event, Key, KeySet, Keys};
    pub use crate::screen::Screen;
    pub use crate::sound::{Play, Voice};
    pub use crate::{println, sleep, Instant, Micros, H92};
    pub use alloc::{boxed::Box, format, string::String, vec, vec::Vec};
    pub use embedded_graphics::pixelcolor::Rgb565;
    pub use embedded_graphics::prelude::*;
}

/// The camera, given to the app's `main`.
#[non_exhaustive]
pub struct H92 {
    /// 320 x 240 pixels; the projector shows the same picture
    pub screen: screen::Screen,
    pub keys: keys::Keys,
    pub projector: lamp::Projector,
    /// JPEG files, and pictures in other sizes
    pub images: image::Images,
    pub sensor: sensor::Sensor,
    /// The blue LED below the power button
    pub led: lamp::Led,
    /// The socket, as a device of the computer at the other end of the cable
    pub usb: usb::Usb,
    pub card: card::Card,
    /// For reading only
    pub flash: flash::Flash,
    pub sound: sound::Sound,
    pub microphone: microphone::Microphone,
    /// Date and time
    pub clock: clock::Clock,
    /// The bus of the image sensor, which `h.sensor` borrows. Its driver is an `embedded_hal::i2c::I2c`
    pub i2c: I2c,
    /// Three timers for the app
    pub timers: [Timer; 3],
}

impl H92 {
    /// The processor at 157.5 MHz instead of 144, and the memory as much faster, or back; gives what it was. **The
    /// datasheet allows 144 MHz at most**: on one camera 157.5 MHz worked for minutes, and 171 MHz not at all. Go back
    /// to 144 MHz before the card is used. The time, the sound and the pictures keep their pace; timers, the
    /// microphone and the sensor are to be started again. The end of the app goes back to 144 MHz by itself.
    pub fn set_fast(&mut self, on: bool) -> bool {
        // Nothing is on its way to the panel meanwhile
        let _ = self.screen.wait();
        gpcv2247f::clock::set_fast(on)
    }
    /// Sets the board up. The runtime calls it once, with the clock, the interrupts and the time running.
    pub fn new(p: Peripherals) -> H92 {
        #[cfg(target_os = "none")]
        let (lamp_on, set_up) = (exec::lamp_at_start(), exec::goes_on());
        #[cfg(not(target_os = "none"))]
        let (lamp_on, set_up) = (false, false);
        let light_on = set_up && remote::light();
        // SAFETY: these pins are the board's, each taken once: docs/hardware/camera/board.md
        let (light, lamp, led, sensor) = unsafe {
            (
                p.pins.output(gpio::number('C', 5), light_on),
                p.pins.output(gpio::number('C', 6), lamp_on),
                p.pins.output(gpio::number('C', 7), true),
                p.pins.output(gpio::number('C', 4), true),
            )
        };
        serial::start(p.uart1);
        let flash = flash::Flash::new(p.spifc);
        let settings = versions::settings::newest(flash.contents());
        let sound = sound::Sound::new(p.dac, p.timer4, p.dma1, settings);
        let card = card::Card::new(p.sdc0, dma::Channel::new(p.dma0), &p.pins);
        H92 {
            screen: screen::Screen::new(p.display, p.image_conv, &p.pins, light, set_up),
            keys: keys::Keys::new(p.adc),
            projector: lamp::Projector::new(lamp),
            images: image::Images::new(p.codec1, p.scaler0),
            sensor: sensor::Sensor::new(p.scaler1, p.codec0, (p.cdsp, p.mipi), sensor),
            led: lamp::Led::new(led),
            usb: usb::Usb::new(p.usb),
            card,
            flash,
            sound,
            microphone: microphone::Microphone::new(p.mic, p.dma2),
            clock: clock::Clock::new(p.rtc, p.ext_rtc),
            i2c: I2c::new(p.i2c),
            timers: [p.timer5.into(), p.timer6.into(), p.timer7.into()],
        }
    }
}
