//! 0xC0000000: what the camera has on its pins, seen from the outside. A pin's number is 16 * port + bit; each port
//! takes 0x20 bytes, with the output level at +4 and the direction at +8 (read, 0x1B9FC and 0x1B960).
//!
//! IOC5, the firmware's device "lcd" (0x20180, 0x201B4): 1 while the screen is lit. Its backlight (inferred).
//! IOC6, the device "power" (0x20670, 0x206A0): 1 while the projector is on. The firmware turns it over (0x2106C) when
//! button 2 has been held for 90 ticks of 10 ms (0x71660); it refuses during its first 500 ticks (0x20FE8), and in
//! Camera and Video, where it also switches the projector off (0x20F50). (Read and run. Holding that key starts
//! the projector on the camera: seen; that this pin does it is inferred.) Nothing else changes then, so the pin
//! must feed the lamp, and the fan if the processor has a hand in it.
//!
//! The firmware knows one panel only: one table of commands (up to 0xB219C), sent once at the start with one chip
//! select, and one stream of pictures. So the projector's panel is on the same bus (inferred); it shows what the
//! screen shows (seen).
use super::Peripherals;

pub const BACKLIGHT: u32 = 0x25;
pub const PROJECTOR: u32 = 0x26;

const OUTPUT: u32 = 0xc000_0004;
const DIRECTION: u32 = 0xc000_0008;

impl Peripherals {
    /// Whether the processor drives this pin to 1.
    pub fn drives(&self, pin: u32) -> bool {
        let port = 0x20 * (pin >> 4);
        (self.latched(OUTPUT + port) & self.latched(DIRECTION + port)) >> (pin & 15) & 1 != 0
    }
}
