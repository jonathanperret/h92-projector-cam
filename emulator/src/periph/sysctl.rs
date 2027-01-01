//! 0xD0000000 clocks and power, 0xD0200000 SDRAM controller, 0xC0000000 pins.
use crate::log::Model;

pub struct SysCtl {
    pll: u32,
    /// Bits 0-2 of +0x68, the power inputs: 0 the power button, 2 the charger or USB (inferred)
    pub power: u32,
    /// The stock firmware took its supply away: it cleared bit 0 of +0x64
    off: bool,
    /// +0x28: bits 2-0 period, 15 on
    watchdog: u32,
    /// +0x88 and +0x8C, which unlock +0x28
    keys: [u32; 2],
    /// Clock cycles since the watchdog was last fed
    hungry: u64,
    /// +0x3C. The code waits for "not 0" around clock changes (BootROM 0x3B70, firmware 0x15DF4). 2 on the camera, with
    /// the stock firmware running (seen); tests of programs that wait set 0.
    pub power_state: u32,
    /// +0x74
    screen: u32,
}

/// Inputs of `power` that keep the camera supplied by themselves
const BUTTON: u32 = 1;
const CHARGER: u32 = 1 << 2;
/// Bit 15 of +0x5C is a plain bit, and 1 on the camera with the stock firmware (seen). That it is 1 at reset is inferred:
/// all the code found keeps it as it is. What it does is not known.
const PLL_AT_RESET: u32 = 1 << 15;
const WATCHDOG_ON: u32 = 1 << 15;
const FEED: u32 = 0xa005;
const UNLOCKED: [u32; 2] = [0xa12b, 0x2495];

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum End {
    /// The supply is gone
    Off,
    /// The watchdog restarts the chip
    Reset,
}

impl Default for SysCtl {
    fn default() -> Self {
        // Bit 0, the power button, is held at power-on. When it is not, the stock firmware goes to standby (seen in a
        // run).
        SysCtl {
            pll: PLL_AT_RESET,
            power: BUTTON,
            off: false,
            watchdog: 0,
            keys: [0; 2],
            hungry: 0,
            power_state: 2,
            screen: 0,
        }
    }
}

type R = Option<(u32, Model)>;

impl SysCtl {
    /// Bits 6 and 7 of +0x74, 0 after a reset: without them a program had a blank, lit screen (seen on the camera). GUESS: both are
    /// needed, and the panel gets no picture, but its commands.
    pub fn screen_on(&self) -> bool {
        self.screen & 0xc0 == 0xc0
    }
    /// Read in the BootROM (0x24D4) and the stock firmware (0x987DC): (18 MHz * n + 54 MHz) / 4, n = +0x5C bits 5-0.
    pub fn cpu_hz(&self) -> u64 {
        ((self.pll & 0x3f) as u64 * 18_000_000 + 54_000_000) / 4
    }
    pub fn advance(&mut self, cycles: u64) {
        self.hungry += cycles;
    }
    /// The stock firmware has given up the 3.3 V supply: the camera is off to its owner, even if the chip still runs.
    pub fn given_up(&self) -> bool {
        self.off
    }
    /// Something in the USB socket gives power
    pub fn plugged_in(&self) -> bool {
        self.power & CHARGER != 0
    }
    pub fn watchdog_on(&self) -> bool {
        self.watchdog & WATCHDOG_ON != 0
    }
    /// Whether the chip stops here. GUESS: the supply lasts as long as the power button is held or the charger is in,
    /// for the stock firmware waits there for the button, and restarts by the watchdog (read, 0x98634).
    /// GUESS: the watchdog's period doubles at each step from 0.5 s for 2, the only one that the maker's code states.
    pub fn end(&self) -> Option<End> {
        if self.off && self.power & (BUTTON | CHARGER) == 0 {
            return Some(End::Off);
        }
        let period = (self.cpu_hz() << (self.watchdog & 7)) / 8;
        (self.watchdog_on() && self.hungry > period).then_some(End::Reset)
    }
    pub fn read(&self, o: u32, _old: u32) -> R {
        match o {
            0x3c => Some((self.power_state, Model::Modelled)),
            0x5c => Some((self.pll, Model::Modelled)),
            0x74 => Some((self.screen, Model::Modelled)),
            0x68 => Some((self.power, Model::Guess)),
            _ => None,
        }
    }
    pub fn write(&mut self, o: u32, v: u32) -> Model {
        match o {
            0x5c => {
                self.pll = v;
                Model::Modelled
            }
            0x74 => {
                self.screen = v;
                Model::Modelled
            }
            // Without the two values the watchdog did not start (seen on the camera). GUESS: they hold until others are written
            0x28 if self.keys != UNLOCKED => Model::Guess,
            0x88 | 0x8c => {
                self.keys[(o == 0x8c) as usize] = v;
                Model::Guess
            }
            0x28 => {
                self.watchdog = v;
                self.hungry = 0;
                Model::Guess
            }
            0x2c => {
                if v == FEED {
                    self.hungry = 0;
                }
                Model::Modelled
            }
            // "LDO 3.3 V off" in the maker's code (sys_ldo33_off); the stock firmware's at 0x9861C
            0x64 => {
                self.off = v & 1 == 0;
                Model::Modelled
            }
            _ => Model::Unmodelled,
        }
    }
}

/// +0x304 and +0x380: bit 0 starts something and falls when it is over (read, BootROM 0x3C30 and 0x3C46).
pub fn sdram_read(o: u32, old: u32) -> R {
    matches!(o, 0x304 | 0x380).then_some((old & !1, Model::Modelled))
}
pub fn sdram_write(o: u32) -> Model {
    if matches!(o, 0x304 | 0x380) {
        Model::Modelled
    } else {
        Model::Unmodelled
    }
}

/// +0x140 holds the startup pins (read, BootROM 0x39FC); all 0 in the camera's own SRAM dump, at 0xF80001EC (seen).
pub fn gpio_read(o: u32, _old: u32) -> R {
    (o == 0x140).then_some((0, Model::Modelled))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_watchdog_is_locked() {
        let mut s = SysCtl::default();
        s.write(0x28, WATCHDOG_ON);
        assert!(!s.watchdog_on());
        s.write(0x88, 0xa12b);
        s.write(0x8c, 0x2495);
        s.write(0x28, WATCHDOG_ON);
        assert!(s.watchdog_on());
    }
}
