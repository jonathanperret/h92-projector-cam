//! 0xC0000000: what the camera has on its pins, seen from the outside. A pin's number is 16 * port + bit; each port
//! takes 0x20 bytes, with the output level at +4 and the direction at +8 (read, 0x1B9FC and 0x1B960).
//!
//! IOC5, the stock firmware's device "lcd" (0x20180, 0x201B4): 1 while the screen is lit. Its backlight (seen).
//! IOC6, the device "power" (0x20670, 0x206A0): 1 while the projector is on. The stock firmware turns it over (0x2106C)
//! when
//! button 2 has been held for 90 ticks of 10 ms (0x71660); it refuses during its first 500 ticks (0x20FE8), and in
//! Camera and Video, where it also switches the projector off (0x20F50). (Read and run. Holding that button starts
//! the projector on the camera: seen.) Set by our own code, this pin alone lights the lamp and turns the fan, and the
//! projection shows the screen's picture (seen).
//!
//! The stock firmware knows one panel only: one table of commands (up to 0xB219C), sent once at the start with one chip
//! select, and one stream of pictures. The projector's panel is on the same bus: one command inverts both, and
//! it shows what the screen shows (seen). IOB0 reads 0 though it is set to 1; the panel's other pins read as set (seen).
//!
//! IOC7, the device "led" (0x20130, 0x20160): 1 from 0.3 s after the start, 0 for 0.4 s when a photo is taken, one
//! second 0 and one second 1 while a video is recorded (run); it blinks during an update too (read). The blue LED at
//! the power button (inferred). The stock firmware leaves the pin at 1 when it switches off (run), and with a charger
//! in, the chip still runs then; on the camera only the red LED is lit (seen). So the blue one needs the 3.3 V too
//! (inferred).
//!
//! The red LED: no pin changes when a charger comes or goes (run), and it is lit with the camera off (seen). So the
//! charger chip drives it (inferred): the TP4056's datasheet has a red LED on its output CHRG, lit while it charges.
//! On the camera it goes out when the battery is full (seen). Not modelled: the battery here
//! never fills up, so the red LED stays lit. GUESS: a computer charges like a charger.
//!
//! IOC12 and IOC13, inputs: the refreshes of the screen and of the projector (seen; see `display`).
use super::Peripherals;
use crate::log::Model;

pub const BACKLIGHT: u32 = 0x25;
pub const PROJECTOR: u32 = 0x26;
pub const LED: u32 = 0x27;

pub const OUTPUT: u32 = 0xc000_0004;
pub const DIRECTION: u32 = 0xc000_0008;
pub const ATTRIBUTE: u32 = 0xc000_000c;

/// Bit 7 of port A, a data line of the screen, which the serial port holds at 1 while it is on (seen)
const IOA7: u32 = 1 << 7;
/// The bit of IOC12; IOC13 follows
const REFRESHES: u32 = 12;

impl Peripherals {
    /// Output, direction and attribute of a port as they work on its pins.
    pub fn port(&self, port: u32) -> [u32; 3] {
        let held = if port == 0 && self.uart.holds_ioa7() {
            IOA7
        } else {
            0
        };
        [OUTPUT, DIRECTION, ATTRIBUTE].map(|r| self.latched(r + 0x20 * port) | held)
    }
    /// The levels read on a port's pins, at +0 of each. Those that nothing drives give what was written there, 0 at first
    /// (GUESS).
    pub fn input(&self, o: u32, old: u32) -> Option<(u32, Model)> {
        if !matches!(o, 0 | 0x20 | 0x40 | 0x60) {
            return None;
        }
        let [output, direction, attribute] = self.port(o / 0x20);
        let mut known = direction & attribute;
        let mut level = output & known;
        if o == 0x20 {
            level &= !1;
        }
        if o == 0x40 {
            let [screen, projector] = self.display.refreshes().map(u32::from);
            known |= 3 << REFRESHES;
            level = level & !(3 << REFRESHES) | (screen | projector << 1) << REFRESHES;
        }
        let model = if known & 0xffff == 0xffff {
            Model::Modelled
        } else {
            Model::Guess
        };
        Some((level | old & !known, model))
    }
    /// Whether the processor drives this pin to 1.
    pub fn drives(&self, pin: u32) -> bool {
        let port = 0x20 * (pin >> 4);
        (self.latched(OUTPUT + port) & self.latched(DIRECTION + port)) >> (pin & 15) & 1 != 0
    }
    /// The two LEDs shine through one hole, purple when both are lit (seen).
    pub fn blue_led(&self) -> bool {
        self.drives(LED) && !self.sys.given_up()
    }
    pub fn red_led(&self) -> bool {
        self.sys.plugged_in()
    }
}
