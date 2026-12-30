//! Sound output (`soc/audio.md`): signed 16-bit samples, sent by DMA at the pace of timer 4.
//!
//! The order of the steps is that of the stock firmware, but for one: the output's last stage stays on between sounds,
//! as it does there before the first one. Each switch could be heard.
//!
//! With the feature `mute` the timer and the DMA run as usual, but the samples are zeros ([`crate::dma`] sees to that),
//! the volume is 0, and the last stage, its supply and its reference voltage are never switched on.
use crate::dma::{Channel, Request, Token, Unit};
use crate::regs::{dac::*, system::R_SYSTEM_POWER_CTRL0, timer};
use crate::time::{sleep, Micros};
use crate::{clock, peripherals};

const INTERRUPT_ENABLE: u32 = 1 << 14;
const FLAG: u32 = 1 << 15;
const ON: u32 = 1 << 13;
const REFERENCE: u32 = 1 << 12;
const SIGNED: u32 = 1 << 11;
/// Set while no sound plays
const REST: u32 = 1 << 6;
/// Raised step by step at start
const LEVEL: u32 = 0xF;
const BUSY: u32 = 1 << 8;
const FIFO_EMPTY: u32 = 1 << 8;
/// Bit 8 of the power control: set by the stock firmware before anything else here
const SUPPLY: u32 = 1 << 8;

const TIMER: usize = 4;
/// Source: half the processor's clock; always gated on; run
const PACE: u32 = 0x2060;
const RUN: u32 = 0x6000;

const MUTE: bool = cfg!(feature = "mute");
pub const VOLUME_MAX: u8 = 63;

/// The timer's preload for `rate` samples a second: it overflows twice for each.
pub const fn preload(cpu_hz: u32, rate: u32) -> u32 {
    (cpu_hz / 2 / (2 * rate)).wrapping_neg() & 0xFFFF
}

pub struct Dac {
    dma: Channel,
}

impl Dac {
    /// Sets the converter up, silent. This takes 25 ms, unless the stock firmware has done it before.
    pub fn new(_: peripherals::Dac, _: peripherals::Timer4, dma: impl Token) -> Dac {
        let dac = Dac { dma: Channel::new(dma) };
        if !MUTE {
            critical_section::with(|_| R_SYSTEM_POWER_CTRL0.set(SUPPLY));
        }
        // Setting up again what is on already could be heard
        if R_DAC_CHA_CTRL.read() & (ON | REFERENCE) != ON | REFERENCE {
            set_up();
        }
        dac.set_volume(0);
        dac.stop();
        if MUTE {
            dac.rest();
        }
        dac
    }
    /// 0, silent, to [`VOLUME_MAX`].
    pub fn set_volume(&self, volume: u8) {
        let volume = if MUTE { 0 } else { volume };
        R_DAC_PGA.modify(|v| v & !0x3F | volume.min(VOLUME_MAX) as u32);
    }
    /// 1100 samples a second at least.
    fn set_rate(&self, rate: u32) {
        let (ctrl, first) = (timer::R_TIMERA_CTRL, timer::R_TIMERA_PRELOAD);
        first.step(TIMER, timer::STRIDE).write(preload(clock::cpu_hz(), rate));
        ctrl.step(TIMER, timer::STRIDE).write(PACE);
    }
    /// Calls `handler` in the interrupt when a buffer is over: time for [`Dac::go_on`].
    pub fn on_done(&self, handler: fn()) {
        self.dma.on_done(handler)
    }
    /// Starts to play.
    ///
    /// # Safety
    /// The samples must stay as they are until their end.
    pub unsafe fn begin(&mut self, samples: *const i16, count: usize, rate: u32) {
        R_DAC_CHB_CTRL.set(1 << 10);
        R_DAC_CHB_CTRL.set(SIGNED);
        self.set_rate(rate);
        if !MUTE {
            R_DAC_CHA_CTRL.set(LEVEL);
            R_DAC_CHA_CTRL.clear(REST);
        }
        self.dma.begin_send(samples.cast(), count, Unit::Halfword, Request::DAC);
    }
    /// The next buffer. The converter's queue holds 16 samples: to be called within that time after the end of the one
    /// before.
    ///
    /// # Safety
    /// As for [`Dac::begin`].
    pub unsafe fn go_on(&mut self, samples: *const i16, count: usize) {
        self.dma.continue_send(samples.cast(), count, Request::DAC);
    }
    /// Stops at once. The output keeps the last sample: let it be 0. The last stage stays on.
    pub fn stop(&self) {
        timer::R_TIMERA_CTRL.step(TIMER, timer::STRIDE).clear(RUN);
        self.dma.reset();
    }
    /// Switches the last stage off, as the stock firmware does after each sound; [`Dac::begin`] switches it on.
    pub fn rest(&self) {
        R_DAC_CHA_CTRL.set(REST);
        R_DAC_CHA_CTRL.clear(LEVEL);
    }
}

fn set_up() {
    let (a, b) = (R_DAC_CHA_CTRL, R_DAC_CHB_CTRL);
    let reference = if MUTE { 0 } else { REFERENCE };
    a.write(0x30);
    b.write(0);
    a.set(FLAG);
    b.set(FLAG);
    a.clear(INTERRUPT_ENABLE);
    b.clear(INTERRUPT_ENABLE);
    a.set(reference);
    R_DAC_PGA.write(0);
    a.set(ON | SIGNED);
    a.clear(0x10);
    a.set(0x20);
    b.set(ON | reference);
    // Without an answer there is no sound, but the app can go on
    let _ = R_DAC_PGA.wait_clear(BUSY, Micros(10_000));
    R_DAC_PGA.write(0x10);
    for fifo in [R_DAC_CHA_FIFO, R_DAC_CHB_FIFO] {
        fifo.set(FIFO_EMPTY);
        fifo.modify(|v| v & !0xF0 | 8 << 4);
    }
    if MUTE {
        return;
    }
    for level in (1..=LEVEL).step_by(2) {
        a.modify(|v| v & !LEVEL | level);
        sleep(Micros(3000));
    }
    a.modify(|v| v & !0x30 | LEVEL);
}

#[cfg(test)]
mod tests {
    #[test]
    fn preload_of_the_stock_firmware() {
        assert_eq!(super::preload(144_000_000, 16_000), 0xF736);
    }
}
