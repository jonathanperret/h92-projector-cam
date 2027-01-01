//! Peripherals. Each module says what its behaviour is based on. "Read" = read in the code of a dump,
//! "GUESS" = not backed by anything we have; every guess is also in the README's list.

pub mod adc;
pub mod cdsp;
pub mod codec;
pub mod converter;
pub mod dac;
pub mod display;
pub mod dma;
pub mod flash;
pub mod i2c;
pub mod intc;
pub mod mic;
pub mod names;
pub mod panel;
pub mod pins;
pub mod pmu;
pub mod rtc;
pub mod scaler;
pub mod sdc;
pub mod spi;
pub mod spifc;
pub mod sysctl;
pub mod timebase;
pub mod timer;
pub mod uart;
pub mod usb;
pub mod usb_host;

use crate::log::Model;
pub use dma::{Dma, End};
pub use names::name;
use std::collections::HashMap;

/// CPU clock cycles per instruction. GUESS: about the average of an ARM7TDMI. The loop of tools/ram/examples/loop.s,
/// all in the cache, takes this on the camera (seen); what a miss costs is not known, and not counted. It only sets how
/// fast the timers run against the code. Reads that pass by the cache cost more: `bus::UNCACHED_READ`.
pub const CYCLES_PER_INSTRUCTION: u64 = 2;

/// The card controller's DMA request and its data register (read, 0x1AB14 to 0x1AB64)
const SDC_REQUEST: u32 = 0x18;
const SDC_DATA_IN: u32 = 0xc026_0004;

pub struct Peripherals {
    /// Last value written to each register that has no model
    latch: HashMap<u32, u32>,
    pub flash: flash::Flash,
    pub sys: sysctl::SysCtl,
    pub timer: timer::Timers,
    pub timebase: timebase::TimeBases,
    pub intc: intc::IntC,
    pub uart: uart::Uart,
    pub spifc: spifc::Spifc,
    pub spi0: spi::Spi0,
    pub pmu: pmu::Pmu,
    pub rtc: rtc::Rtc,
    pub dma: dma::DmaCtl,
    pub conv: converter::ImageConverter,
    pub sdc: sdc::Sdc,
    pub dac: dac::Dac,
    pub mic: mic::Mic,
    pub adc: adc::Adc,
    pub display: display::Display,
    pub panel: panel::Panel,
    /// CODEC0 at 0xD0700000, CODEC1 at 0xD0400000: numbered as in the stock firmware
    pub codec: [codec::Codec; 2],
    pub scaler: [scaler::Scaler; 2],
    pub i2c: i2c::I2c,
    pub cdsp: cdsp::Cdsp,
    /// Work on the memory is due, for the bus: bits 0 and 1 codecs, 2 and 3 scalers, 4 a frame of the
    /// camera, 5 a buffer of the microphone, 6 a picture for the panel
    pub memory_work: u32,
    pub usb: usb::Usb,
    pub dma_request: Vec<Dma>,
    /// Set by a write that changes what is at address 0
    pub remap: Option<bool>,
    last_step: u64,
}

impl Peripherals {
    pub fn new(flash: Vec<u8>) -> Self {
        Peripherals {
            latch: HashMap::new(),
            flash: flash::Flash::new(flash),
            sys: Default::default(),
            timer: Default::default(),
            timebase: Default::default(),
            intc: Default::default(),
            uart: Default::default(),
            spifc: Default::default(),
            spi0: Default::default(),
            pmu: Default::default(),
            rtc: Default::default(),
            dma: Default::default(),
            conv: Default::default(),
            sdc: Default::default(),
            dac: Default::default(),
            mic: Default::default(),
            adc: Default::default(),
            display: Default::default(),
            panel: Default::default(),
            codec: Default::default(),
            scaler: Default::default(),
            i2c: Default::default(),
            cdsp: Default::default(),
            memory_work: 0,
            usb: Default::default(),
            dma_request: Vec::new(),
            remap: None,
            last_step: 0,
        }
    }

    pub fn latched(&self, a: u32) -> u32 {
        self.latch.get(&a).copied().unwrap_or(0)
    }

    /// Sound samples a second, as timer 4 is set now
    pub fn sound_rate(&self) -> Option<u64> {
        let hz = self.timer.rate(dac::TIMER, self.sys.cpu_hz())?;
        Some(hz / dac::OVERFLOWS)
    }

    /// The part of full loudness that the volume leaves. GUESS: in proportion to the register.
    pub fn volume(&self) -> f32 {
        (self.latched(dac::VOLUME) & 63) as f32 / 63.0
    }

    /// Advance the timers to instruction number `step`.
    pub fn tick(&mut self, step: u64) {
        let cycles = step.saturating_sub(self.last_step) * CYCLES_PER_INSTRUCTION;
        self.last_step = step.max(self.last_step);
        self.sys.advance(cycles);
        let span = self.timebase.advance(cycles, self.sys.cpu_hz());
        self.timer
            .advance(cycles, self.sys.cpu_hz(), &span, &self.timebase);
        self.rtc
            .advance(self.pmu.advance(cycles, self.sys.cpu_hz()));
        self.usb.advance(cycles, self.sys.cpu_hz());
        self.sdc.advance(cycles);
        self.adc.advance(cycles, self.sys.cpu_hz());
        self.flash.advance(cycles, self.sys.cpu_hz());
        self.display.advance(cycles, self.sys.cpu_hz());
        for (line, high) in self.display.refreshes().into_iter().enumerate() {
            self.intc.level(line as u32, high);
        }
        self.timer.refresh(self.display.refreshes()[1]);
        self.memory_work |= (self.display.begun as u32) << 6;
        self.memory_work |= (self.conv.advance(cycles) as u32) << 7;
        for (i, c) in self.codec.iter_mut().enumerate() {
            self.memory_work |= (c.advance(cycles) as u32) << i;
        }
        for (i, s) in self.scaler.iter_mut().enumerate() {
            self.memory_work |= (s.advance(cycles) as u32) << (2 + i);
        }
        self.memory_work |= (self.cdsp.advance(cycles, self.sys.cpu_hz()) as u32) << 4;
        self.memory_work |= (self.mic.advance(cycles, self.latched(mic::PACE)) as u32) << 5;
        let overflows = self.timer.overflows(dac::TIMER);
        if overflows > 0 {
            if let Some(ch) = self.dac.advance(overflows) {
                self.dma.buffer_done(ch);
            }
        }
    }

    pub fn read(&mut self, a: u32, step: u64) -> (u32, Model) {
        self.tick(step);
        let old = self.latched(a);
        let o = a & 0xffff;
        let v = match a >> 16 {
            0xd000 => self.sys.read(o, old),
            0xd010 => {
                let p = self.pending();
                self.intc.read(o, old, p)
            }
            0xd020 => sysctl::sdram_read(o, old),
            0xd030 => self.dma.read(o, old),
            0xc000 => sysctl::gpio_read(o, old).or_else(|| self.input(o, old)),
            0xc001 => self.spifc.read(o, old),
            0xc002 => self.timer.read(o),
            0xc003 => self.timebase.read(o),
            0xc004 => self.rtc.read(o),
            0xc005 => self.pmu.read(o, old),
            0xc007 => self.uart.read(o, old),
            0xc009 => self.spi0.read(o, old),
            0xc00b => self.i2c.read(o),
            0xc00d => self.adc.read(o),
            0xc024 => self.conv.read(o),
            0xc026 => self.sdc.read(o),
            0xd050 => self.display.read(o, old),
            0xd070 => self.codec[0].read(o),
            0xd040 => self.codec[1].read(o),
            0xd080 => self.cdsp.read(o),
            0xd130 => self.scaler[0].read(o),
            0xd140 => self.scaler[1].read(o),
            0xd110 => self.usb.read(o, old),
            _ => None,
        };
        v.unwrap_or((old, Model::Unmodelled))
    }

    /// `v` is the whole register, `mask` the bits that this access writes.
    pub fn write(&mut self, a: u32, v: u32, mask: u32, step: u64) -> Model {
        self.tick(step);
        let old = self.latched(a);
        self.latch.insert(a, v);
        if i2c::WAKE.iter().any(|(r, _)| *r == a) {
            let on = i2c::WAKE.iter().all(|(r, b)| self.latched(*r) & b == *b);
            self.i2c.wake(on);
        }
        let o = a & 0xffff;
        match a >> 16 {
            0xd000 => {
                if o == 8 {
                    self.usb.transceiver(v);
                }
                self.sys.write(o, v)
            }
            0xd010 => self.intc.write(o, v),
            0xd020 => {
                if o == 0x304 && v & 1 != 0 {
                    // GUESS. No write in the boot code is recognisably a remap: 0x46BC simply jumps to 0. That the
                    // start of the SDRAM controller is what replaces the BootROM at 0 is the simplest reading.
                    // Interrupts are masked in between, so the exact moment does not matter to this boot.
                    self.remap = Some(true);
                    return Model::Guess;
                }
                sysctl::sdram_write(o)
            }
            0xd030 => {
                let m = self.dma.write(o, v);
                self.start_dma();
                m
            }
            0xc000 => {
                self.spi0
                    .chip_select(&mut self.flash, &self.latch, a, old, v);
                if o < 0x40 {
                    let pins = panel::Pins::new(self.port(0), self.port(1));
                    self.panel.pins(pins, self.display.leaves_the_pins());
                }
                Model::Unmodelled
            }
            0xc001 => self.spifc.write(&mut self.flash, o, v),
            0xc002 => self.timer.write(o, v, mask, &self.timebase),
            0xc003 => self.timebase.write(o, v, mask),
            0xc004 => self.rtc.write(o, v, mask),
            0xc005 => self.pmu.write(o, v),
            0xc007 => self.uart.write(o, v, self.timebase.seconds()),
            0xc00b => self.i2c.write(o, v),
            0xc00d => self.adc.write(o, v),
            0xc024 => self.conv.write(o, v),
            0xc026 => self.sdc.write(o, v),
            0xd050 => self.display.write(o, v),
            0xd070 => self.codec[0].write(o, v),
            0xd040 => self.codec[1].write(o, v),
            0xd080 => self.cdsp.write(o, v),
            0xd0f0 => self.cdsp.mipi_write(o, v),
            0xd130 => self.scaler[0].write(o, v),
            0xd140 => self.scaler[1].write(o, v),
            0xd110 => self.usb.write(o, v),
            0xf850 => Model::Modelled, // scratch address: the BootROM writes there to wait; nothing reads it
            _ => Model::Unmodelled,
        }
    }

    fn start_dma(&mut self) {
        let mut rx = None;
        let mut tx = None;
        for ch in 0..4 {
            if !self.dma.running(ch) {
                self.dac.stop(ch);
                self.mic.stop(ch);
            }
            match self.dma.ready(ch) {
                Some(dma::Start::Memory(d)) => {
                    self.dma_request.push(d);
                    self.dma.done(ch);
                }
                Some(dma::Start::Peripheral(7, d)) => rx = Some((ch, d)),
                Some(dma::Start::Peripheral(6, d)) => tx = Some((ch, d)),
                Some(dma::Start::Peripheral(dac::REQUEST, d)) => {
                    self.dma_request.push(Dma {
                        dst: End::Dac(ch),
                        ..d
                    });
                    self.dma.begin(ch);
                }
                Some(dma::Start::Peripheral(SDC_REQUEST, d)) => {
                    let d = match d.src {
                        End::Memory(SDC_DATA_IN) => Dma { src: End::Sdc, ..d },
                        _ => Dma { dst: End::Sdc, ..d },
                    };
                    self.dma_request.push(d);
                    self.sdc.late = self.dma.card_done(ch);
                }
                Some(dma::Start::Peripheral(_, d)) if matches!(d.src, End::Memory(mic::DATA)) => {
                    if let End::Memory(to) = d.dst {
                        self.mic.take(ch, to, d.len / 2);
                    }
                    self.dma.begin(ch);
                }
                _ => {} // other requests have no peripheral behind them: the transfer never ends
            }
        }
        // SPI0 is full duplex: it runs once both sides are set up, as the BootROM does it.
        if let (Some((r, rd)), Some((t, td))) = (rx, tx) {
            self.spi0.expect_rx = rd.len;
            self.dma_request.push(Dma {
                src: End::Spi0,
                dst: rd.dst,
                len: rd.len,
            });
            self.dma_request.push(Dma {
                src: td.src,
                dst: End::Spi0,
                len: td.len,
            }); // popped first
            self.dma.done(r);
            self.dma.done(t);
        }
    }
    pub fn spi_give(&mut self, d: &[u8]) {
        self.spi0.transfer(&mut self.flash, &self.latch, d);
    }
    pub fn spi_take(&mut self, n: usize) -> Vec<u8> {
        self.spi0.take(n)
    }

    fn pending(&self) -> u64 {
        let mut p = self.timer.pending() | self.timebase.pending() | self.intc.external();
        if self.rtc.pending() {
            p |= 1 << 0x11;
        }
        if self.pmu.pending() {
            p |= 1 << 0x23;
        }
        if self.dma.pending() {
            p |= 1 << 0x38;
        }
        if self.display.pending() {
            p |= 1 << 0x3b;
        }
        if self.i2c.pending() {
            p |= 1 << 0x28;
        }
        if self.cdsp.pending() {
            p |= 1 << 0x2c;
        }
        if self.usb.pending() {
            p |= 1 << 0x35;
        }
        if self.adc.pending() {
            p |= 1 << 0x3d;
        }
        for (i, irq) in [0x37, 0x34].into_iter().enumerate() {
            p |= (self.codec[i].pending() as u64) << irq;
        }
        for (i, irq) in [0x20, 0x1f].into_iter().enumerate() {
            p |= (self.scaler[i].pending() as u64) << irq;
        }
        if self.conv.pending() {
            p |= 1; // IRQ 0x40
        }
        p
    }
    pub fn irq(&self) -> bool {
        self.intc.irq(self.pending()) != 0
    }
    pub fn fiq(&self) -> bool {
        false // no FIQ source is modelled
    }
}
