//! Sound output (`soc/audio.md`): signed 16-bit samples, sent by DMA at the pace of timer 4.
//!
//! The order of the steps is that of the stock firmware, but for one: the output's last stage stays on between sounds,
//! as it does there before the first one. Each switch could be heard.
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
const FIFO_FULL: u32 = 1 << 15;
/// Bit 8 of the power control: set by the stock firmware before anything else here
pub(crate) const SUPPLY: u32 = 1 << 8;

const TIMER: usize = 4;
/// Source: half the processor's clock; always gated on; run
const PACE: u32 = 0x2060;
const RUN: u32 = 0x6000;

pub const VOLUME_MAX: u8 = 63;

/// The timer's preload for `rate` samples a second: it overflows twice for each.
pub const fn preload(cpu_hz: u32, rate: u32) -> u32 {
    (cpu_hz / 2 / (2 * rate)).wrapping_neg() & 0xFFFF
}

/// The same pace at another clock of the processor, for what plays.
pub(crate) fn follow_clock(before: u32, now: u32) {
    let first = timer::R_TIMERA_PRELOAD.step(TIMER, timer::STRIDE);
    first.write(at_clock(first.read() & 0xFFFF, before, now));
}
const fn at_clock(preload: u32, before: u32, now: u32) -> u32 {
    let counts = (0x1_0000 - preload) as u64;
    let counts = (counts * now as u64 + before as u64 / 2) / before as u64;
    0x1_0000_u64.saturating_sub(counts) as u32
}

pub struct Dac {
    dma: Channel,
    ready: bool,
}

impl Dac {
    /// Stops what plays, which only the stock firmware can have started, and leaves the output alone: see
    /// [`Dac::prepare`].
    pub fn new(_: peripherals::Dac, _: peripherals::Timer4, dma: impl Token) -> Dac {
        let dac = Dac {
            dma: Channel::new(dma),
            ready: false,
        };
        // In the middle of a sound, or before the first: it may hold a sample that is not 0
        if R_DAC_CHA_CTRL.read() & (ON | REST) == ON {
            dac.fade_out();
        }
        dac.stop();
        dac
    }
    /// Sets the converter up, silent, before the first sound. This takes 25 ms, or 3 ms if the stock firmware has done
    /// it before: setting up again what is on already could be heard.
    pub fn prepare(&mut self) {
        if core::mem::replace(&mut self.ready, true) {
            return;
        }
        self.fade_out();
        critical_section::with(|_| R_SYSTEM_POWER_CTRL0.set(SUPPLY));
        if R_DAC_CHA_CTRL.read() & (ON | REFERENCE) != ON | REFERENCE {
            set_up();
        }
        // From here on it holds a 0, whatever it held; heard at volume 0 only
        self.set_rate(16_000);
        for _ in 0..32 {
            let _ = R_DAC_CHA_FIFO.wait_clear(FIFO_FULL, Micros(1000));
            R_DAC_CHA_DATA.write(0);
        }
        sleep(Micros(1500));
        self.stop();
    }
    /// 0, silent, to [`VOLUME_MAX`].
    pub fn set_volume(&self, volume: u8) {
        let volume = volume.min(VOLUME_MAX) as u32;
        if R_DAC_PGA.read() & 0x3F != volume {
            R_DAC_PGA.modify(|v| v & !0x3F | volume);
        }
    }
    /// The volume to 0, step by step, within 3 ms.
    pub fn fade_out(&self) {
        for volume in (0..R_DAC_PGA.read() & 0x3F).rev() {
            R_DAC_PGA.modify(|v| v & !0x3F | volume);
            sleep(Micros(50));
        }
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
    /// Starts to play, after [`Dac::prepare`].
    ///
    /// # Safety
    /// The samples must stay as they are until their end.
    pub unsafe fn begin(&mut self, samples: *const i16, count: usize, rate: u32) {
        R_DAC_CHB_CTRL.set(1 << 10);
        R_DAC_CHB_CTRL.set(SIGNED);
        self.set_rate(rate);
        R_DAC_CHA_CTRL.set(LEVEL);
        R_DAC_CHA_CTRL.clear(REST);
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
}

fn empty_queues() {
    for fifo in [R_DAC_CHA_FIFO, R_DAC_CHB_FIFO] {
        fifo.set(FIFO_EMPTY);
        fifo.modify(|v| v & !0xF0 | 8 << 4);
    }
}

fn set_up() {
    let (a, b) = (R_DAC_CHA_CTRL, R_DAC_CHB_CTRL);
    a.write(0x30);
    b.write(0);
    a.set(FLAG);
    b.set(FLAG);
    a.clear(INTERRUPT_ENABLE);
    b.clear(INTERRUPT_ENABLE);
    a.set(REFERENCE);
    R_DAC_PGA.write(0);
    a.set(ON | SIGNED);
    a.clear(0x10);
    a.set(0x20);
    b.set(ON | REFERENCE);
    // Without an answer there is no sound, but the app can go on
    let _ = R_DAC_PGA.wait_clear(BUSY, Micros(10_000));
    R_DAC_PGA.write(0x10);
    empty_queues();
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
        // There and back, for the rates in use
        for rate in [8_000, 16_000, 16_384, 44_100, 48_000] {
            let normal = super::preload(144_000_000, rate);
            let fast = super::at_clock(normal, 144_000_000, 157_500_000);
            assert!(fast.abs_diff(super::preload(157_500_000, rate)) <= 1);
            assert_eq!(super::at_clock(fast, 157_500_000, 144_000_000), normal);
        }
    }
}
