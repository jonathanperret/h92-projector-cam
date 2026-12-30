//! The display controller: sends pictures from memory to a panel on an 8-bit bus (`soc/display.md`). The panel's own
//! set-up is the board's business.
use crate::regs::ppu::*;
use crate::time::{wait_until, Micros};
use crate::{cache, mem, peripherals, TimedOut};

const SENT: u32 = 1 << 19;
/// Memory mode, one picture for each start; speed and polarity as in the stock firmware
const ONE_PICTURE: u32 = 0x20D4;
const START: u32 = 1;
/// A picture takes 16.04 ms
const PICTURE: Micros = Micros(40_000);

pub struct Display {
    _token: peripherals::Display,
    sending: bool,
}

impl Display {
    /// The controller lets go of the pins until [`Display::start`].
    pub fn new(token: peripherals::Display) -> Display {
        R_PPU_ENABLE.write(0);
        R_PPU_IRQ_EN.write(0);
        PPU_3C8.clear(1 << 13);
        R_TFT2_CTRL.write(0);
        R_PPU_IRQ_STATUS.write(!0);
        Display {
            _token: token,
            sending: false,
        }
    }
    /// Takes the pins, for pictures of `lines` lines of `columns` pixels, in the panel's own directions.
    pub fn start(&mut self, columns: u32, lines: u32) {
        R_TFT2_V_PERIOD.write(columns - 1);
        R_TFT2_VS_WIDTH.write(2);
        R_TFT2_V_START.write(1);
        R_TFT2_H_PERIOD.write(lines - 1);
        R_TFT2_HS_WIDTH.write(2);
        R_TFT2_H_START.write(1);
        R_TFT2_LINE_RGB_ORDER.write(0);
        R_TFT2_CTRL.write(ONE_PICTURE);
    }
    /// Lets go of the pins, once the picture on its way is sent.
    pub fn stop(&mut self) {
        let _ = self.wait();
        R_TFT2_CTRL.write(0);
    }
    /// Whether a picture is on its way.
    pub fn busy(&self) -> bool {
        self.sending && !R_PPU_IRQ_STATUS.any(SENT)
    }
    /// Waits until the last picture is sent.
    pub fn wait(&mut self) -> Result<(), TimedOut> {
        let r = wait_until(PICTURE, || !self.busy());
        self.sending = false;
        r
    }
    /// Starts to send a picture, RGB565, after the one on its way.
    ///
    /// # Safety
    /// `picture` must have all its pixels, and must stay until the picture is sent.
    pub unsafe fn send(&mut self, picture: *const u16) -> Result<(), TimedOut> {
        self.wait()?;
        cache::drain();
        R_TV_FBI_ADDR.write(mem::bus_address(picture));
        R_PPU_IRQ_STATUS.write(SENT);
        R_TFT2_CTRL.set(START);
        self.sending = true;
        Ok(())
    }
}

/// A random number of 15 bits, a new one at each call: the generator that the stock firmware's games use.
pub fn random() -> u32 {
    R_RANDOM0.read()
}
