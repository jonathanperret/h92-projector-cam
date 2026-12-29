//! CPU + bus, and the ways to start them.
use crate::bus::Bus;
use crate::cpu::{Cpu, Event};
use crate::image::{FW_OFFSET, FW_SIZE};

pub struct Machine {
    pub cpu: Cpu,
    pub bus: Bus,
    /// The last program counters, to describe where the code is when it stops
    recent: Vec<u32>,
}

const RECENT: usize = 4096;

#[derive(Debug, PartialEq, Eq)]
pub enum Stop {
    Limit,
    Breakpoint(u32),
    /// Program counter outside all memories
    Lost(u32),
    Undefined(u32, u32),
    Unpredictable(u32, u32),
    /// `b .`: nothing but an interrupt can leave it, and interrupts are masked
    DeadLoop(u32),
}

impl Machine {
    /// As at power-on: BootROM at address 0, supervisor mode, interrupts masked.
    pub fn from_reset(rom: Vec<u8>, flash: Vec<u8>) -> Self {
        Machine {
            cpu: Cpu::new(),
            bus: Bus::new(rom, flash),
            recent: vec![0; RECENT],
        }
    }

    /// SHORTCUT, not what the hardware does: the firmware is copied to the SDRAM and started at 0, without the
    /// BootROM. Registers that the BootROM or the flash header would have set keep their reset values.
    pub fn direct(rom: Vec<u8>, flash: Vec<u8>) -> Self {
        let mut m = Self::from_reset(rom, flash);
        m.bus.sdram[..FW_SIZE]
            .copy_from_slice(&m.bus.per.flash.data[FW_OFFSET..FW_OFFSET + FW_SIZE]);
        m.bus.sdram_at_0 = true;
        m
    }

    #[inline(always)]
    pub fn step(&mut self) -> Event {
        let pc = self.cpu.pc();
        self.bus.pc = pc;
        self.bus.step = self.cpu.steps;
        self.recent[self.cpu.steps as usize % RECENT] = pc;
        if self.cpu.steps & 63 == 0 {
            self.bus.per.tick(self.cpu.steps);
            self.cpu.irq_line = self.bus.per.irq();
            self.cpu.fiq_line = self.bus.per.fiq();
        }
        self.cpu.step(&mut self.bus)
    }

    /// Run until something stops it. `trace` is called before each instruction.
    pub fn run(&mut self, limit: u64, breaks: &[u32], mut trace: impl FnMut(&mut Machine)) -> Stop {
        let end = self.cpu.steps.saturating_add(limit);
        let mut first = true;
        while self.cpu.steps < end {
            let pc = self.cpu.pc();
            if !first && breaks.contains(&pc) {
                return Stop::Breakpoint(pc);
            }
            first = false;
            if !self.executable(pc) {
                return Stop::Lost(pc);
            }
            trace(self);
            match self.step() {
                Event::Undefined(op) => return Stop::Undefined(pc, op),
                Event::Unpredictable(op) => return Stop::Unpredictable(pc, op),
                _ => {}
            }
            if self.cpu.pc() == pc && self.cpu.cpsr() & (crate::cpu::I | crate::cpu::F) == 0xc0 {
                return Stop::DeadLoop(pc);
            }
            if self.cpu.pc() == pc && self.cpu.cpsr() & crate::cpu::I == 0 {
                self.wait_for_interrupt(end);
            }
        }
        Stop::Limit
    }

    /// `b .` with interrupts on, the idle task: let the time pass without running it.
    fn wait_for_interrupt(&mut self, end: u64) {
        const HOP: u64 = 1024;
        while self.cpu.steps + HOP < end && !self.bus.per.irq() {
            self.cpu.steps += HOP;
            self.bus.per.tick(self.cpu.steps);
        }
        self.cpu.irq_line = self.bus.per.irq();
    }

    #[inline(always)]
    fn executable(&self, pc: u32) -> bool {
        match pc >> 24 {
            0 => {
                (pc as usize)
                    < if self.bus.sdram_at_0 {
                        crate::bus::SDRAM_SIZE
                    } else {
                        0x10000
                    }
            }
            0x20 | 0x30 | 0xa0 | 0xb0 | 0xf0 | 0xf8 => true,
            _ => false,
        }
    }

    /// Where the last instructions were: (address, how many times among the last 4096), by address.
    pub fn recent(&self) -> Vec<(u32, u32)> {
        let n = (self.cpu.steps as usize).min(RECENT);
        let mut c = std::collections::BTreeMap::new();
        for pc in &self.recent[..n] {
            *c.entry(*pc).or_insert(0) += 1;
        }
        c.into_iter().collect()
    }
    /// The last `n` program counters, oldest first.
    pub fn last_pcs(&self, n: usize) -> Vec<u32> {
        let s = self.cpu.steps as usize;
        (s.saturating_sub(n.min(RECENT))..s)
            .map(|i| self.recent[i % RECENT])
            .collect()
    }
}
