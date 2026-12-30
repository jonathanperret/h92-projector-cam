//! 0xC0000000: what the camera has on its pins, seen from the outside. A pin's number is 16 * port + bit; each port
//! takes 0x20 bytes, with the output level at +4 and the direction at +8 (read, 0x1B9FC and 0x1B960).
//!
//! IOC5, the stock firmware's device "lcd" (0x20180, 0x201B4): 1 while the screen is lit. Its backlight (inferred).
//! IOC6, the device "power" (0x20670, 0x206A0): 1 while the projector is on. The stock firmware turns it over (0x2106C)
//! when
//! button 2 has been held for 90 ticks of 10 ms (0x71660); it refuses during its first 500 ticks (0x20FE8), and in
//! Camera and Video, where it also switches the projector off (0x20F50). (Read and run. Holding that key starts
//! the projector on the camera: seen; that this pin does it is inferred.) Nothing else changes then, so the pin
//! must feed the lamp, and the fan too (inferred): it runs with the projector and stops at once with it (seen).
//!
//! The stock firmware knows one panel only: one table of commands (up to 0xB219C), sent once at the start with one chip
//! select, and one stream of pictures. The projector's panel is on the same bus: one command inverts both, and
//! it shows what the screen shows (seen). On the camera IOB0 reads 0 though it is set to 1 (seen); here it reads 1.
//!
//! IOC7, the device "led" (0x20130, 0x20160): 1 from 0.3 s after the start, 0 for 0.4 s when a photo is taken, one
//! second 0 and one second 1 while a video is recorded (run); it blinks during an update too (read). The blue LED at
//! the power key (inferred). The stock firmware leaves the pin at 1 when it switches off (run), and with a charger in,
//! the
//! chip still runs then; on the camera only the red LED is lit (seen). So the blue one needs the 3.3 V too (inferred).
//!
//! The red LED: no pin changes when a charger comes or goes (run), and it is lit with the camera off (seen). So the
//! charger chip drives it (inferred): the TP4056's data sheet has a red LED on its output CHRG, lit while it charges.
//! On the camera it goes out when the battery is full (seen). Not modelled: the battery here
//! never fills up, so the red LED stays lit. GUESS: a computer charges like a charger.
use super::Peripherals;

pub const BACKLIGHT: u32 = 0x25;
pub const PROJECTOR: u32 = 0x26;
pub const LED: u32 = 0x27;

const OUTPUT: u32 = 0xc000_0004;
const DIRECTION: u32 = 0xc000_0008;

impl Peripherals {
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
