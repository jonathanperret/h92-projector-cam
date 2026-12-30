//! Microphone (`soc/audio.md`): signed 16-bit samples, taken by DMA, two in each word.
//!
//! The order of the steps is that of the stock firmware.
use crate::dac::{MUTE, SUPPLY};
use crate::dma::{Channel, Request, Token, Unit};
use crate::regs::{adc, mic::*, system};
use crate::time::Micros;
use crate::{clock, peripherals, TimedOut};

const ON: u32 = 1;
const EMPTY: u32 = 1 << 18;
/// What the stock firmware sets, but for [`ON`] and [`EMPTY`]; the bits' roles are not known
const SETTINGS: u32 = 0x28_4820;
/// Bits 4:0 of the set-up, for the microphone rather than the other input
const INPUT: u32 = 0x17;
/// The stock firmware's gain
pub const GAIN: u8 = 15;
pub const GAIN_MAX: u8 = 31;
const GAIN_ON: u32 = 1 << 8;
const PACE_ON: u32 = 1 << 10;

/// The pace register's bits 9:0 for `rate` samples a second: 64 clocks for each unit, one unit more than the number.
pub const fn pace(cpu_hz: u32, rate: u32) -> u32 {
    let units = (cpu_hz / 64 + rate / 2) / rate;
    (if units > 0x400 { 0x400 } else { units }) - 1
}

pub struct Mic {
    dma: Channel,
    gain: u8,
}

impl Mic {
    /// Touches nothing yet.
    pub fn new(_: peripherals::Mic, dma: impl Token) -> Mic {
        Mic {
            dma: Channel::new(dma),
            gain: GAIN,
        }
    }
    /// 0 to [`GAIN_MAX`]; [`GAIN`] at first. Takes effect with the next [`Mic::begin`].
    pub fn set_gain(&mut self, gain: u8) {
        self.gain = gain.min(GAIN_MAX);
    }
    /// Calls `handler` in the interrupt when a buffer is full: time for [`Mic::go_on`].
    pub fn on_done(&self, handler: fn()) {
        self.dma.on_done(handler)
    }
    /// Starts to fill the first buffer, then the second, of `words` words each, at `rate` samples a second, 2200 at
    /// least.
    ///
    /// # Safety
    /// Nothing else may use a buffer until it is full, or [`Mic::stop`].
    pub unsafe fn begin(&mut self, buffers: [*mut u32; 2], words: usize, rate: u32) -> Result<(), TimedOut> {
        // The sound output has the same supply. The stock firmware leaves it on; a muted app does not switch it on.
        if !MUTE {
            critical_section::with(|_| system::R_SYSTEM_POWER_CTRL0.set(SUPPLY));
        }
        adc::R_MIC_SETUP.modify(|v| v & !0x1F | INPUT);
        adc::MIC_GAIN.modify(|v| v & !0x1F | GAIN_ON | self.gain as u32);
        self.dma
            .begin_receive(buffers[0].cast(), words, Unit::Word, Request::MIC);
        self.go_on(buffers[1], words);
        CTRL.write(SETTINGS);
        system::MIC_CLOCK.modify(|v| v & !0x3FF | PACE_ON | pace(clock::cpu_hz(), rate));
        empty();
        CTRL.set(ON);
        let on = CTRL.wait_set(ON, Micros(10_000));
        if on.is_err() {
            self.stop();
        }
        on
    }
    /// One more buffer, once the first is full: the second is being filled meanwhile.
    ///
    /// # Safety
    /// As for [`Mic::begin`].
    pub unsafe fn go_on(&mut self, buffer: *mut u32, words: usize) {
        self.dma.continue_receive(buffer.cast(), words, Request::MIC);
    }
    /// Stops at once.
    pub fn stop(&self) {
        system::MIC_CLOCK.clear(PACE_ON);
        empty();
        CTRL.clear(ON);
        self.dma.reset();
    }
}

fn empty() {
    CTRL.set(EMPTY);
    CTRL.clear(EMPTY);
}

#[cfg(test)]
mod tests {
    #[test]
    fn paces() {
        // 140.6 units, which the stock firmware rounds too
        assert_eq!(super::pace(144_000_000, 16_000), 140);
        assert_eq!(super::pace(144_000_000, 8_000), 280);
        assert_eq!(super::pace(144_000_000, 1), 0x3FF);
    }
}
