//! CPU + bus, and the ways to start them.
use crate::bus::Bus;
use crate::cardimage;
use crate::cpu::{Cpu, Event, Memory};
use crate::elf::App;
use crate::image::{FW_OFFSET, FW_SIZE};
use crate::periph::adc::BUTTONS;
use crate::periph::sdc::Card;
use crate::periph::sysctl::End;
use crate::periph::CYCLES_PER_INSTRUCTION;

pub struct Machine {
    pub cpu: Cpu,
    pub bus: Bus,
    /// The last program counters, to describe where the code is when it stops
    recent: Vec<u32>,
    /// Undefined instructions do not stop the run: the program handles the exception, as on the camera.
    pub undefined_handled: bool,
}

const RECENT: usize = 4096;

/// Supervisor mode, ARM state, IRQ and FIQ off
const SUPERVISOR: u32 = 0xd3;
/// How ../tools/ram/load.s stops the sound first: register, bits cleared, bits set. The volume at 0, timer 4 off, and
/// the output as the stock firmware leaves it after a sound (read, 0x197C8, 0x197B4, 0x19464)
const SILENCE: [(u32, u32, u32); 3] = [
    (0xc00e_002c, 0x3f, 0),
    (0xc002_0080, 0x6000, 0),
    (0xc00e_0000, 0xffff_000f, 0x40),
];
/// What ../tools/ram/load.s writes before it starts an app: interrupts masked, all together, one by one, FIQ, and the
/// external lines off; the four DMA channels reset and their flags cleared
const HAND_OVER: [(u32, u32); 10] = [
    (0xd010_0038, 1),
    (0xd010_0030, !0),
    (0xd010_0054, !0),
    (0xd010_0034, 0xf),
    (0xd010_0020, 0x1c0),
    (0xd030_0000, 1 << 9),
    (0xd030_0040, 1 << 9),
    (0xd030_0080, 1 << 9),
    (0xd030_00c0, 1 << 9),
    (0xd030_01fc, 0xff),
];

#[derive(Debug, PartialEq, Eq)]
pub enum Stop {
    Limit,
    Breakpoint(u32),
    /// Program counter outside all memories
    Lost(u32),
    Undefined(u32, u32),
    Unpredictable(u32, u32),
    /// `b .`: nothing but an interrupt can leave it, and interrupts are masked; nor will the watchdog
    DeadLoop(u32),
    /// The stock firmware switched the camera off
    Off,
    /// The watchdog restarts the chip: `restart` goes on
    Reset,
}

impl Machine {
    /// As at power-on: BootROM at address 0, supervisor mode, interrupts masked.
    pub fn from_reset(rom: Vec<u8>, flash: Vec<u8>) -> Self {
        Machine {
            cpu: Cpu::new(),
            bus: Bus::new(rom, flash),
            recent: vec![0; RECENT],
            undefined_handled: false,
        }
    }

    /// SHORTCUT, not what the hardware does: the stock firmware is copied to the SDRAM and started at 0, without the
    /// BootROM. Registers that the BootROM or the flash header would have set keep their reset values.
    pub fn direct(rom: Vec<u8>, flash: Vec<u8>) -> Self {
        let mut m = Self::from_reset(rom, flash);
        m.bus.sdram[..FW_SIZE]
            .copy_from_slice(&m.bus.per.flash.data[FW_OFFSET..FW_OFFSET + FW_SIZE]);
        m.bus.sdram_at_0 = true;
        m
    }

    /// SHORTCUT: an app of ours, an ELF file, in the SDRAM at address 0 of a camera otherwise as at power-on. No
    /// BootROM ran: the clock is at its lowest and the watchdog off, where a real start sets both. Of what the BootROM
    /// does, only the bit that keeps the camera on without the power button is set.
    pub fn app(rom: Vec<u8>, flash: Vec<u8>, elf: &[u8]) -> Result<Self, String> {
        let mut m = Self::from_reset(rom, flash);
        m.start_app(elf)?;
        Ok(m)
    }

    /// The same for a machine just made or restarted, which may have its card, date and scene already.
    pub fn start_app(&mut self, elf: &[u8]) -> Result<(), String> {
        let app = App::new(elf)?;
        self.bus.step = self.cpu.steps;
        // Not zeros, so that an app that forgets to clear its .bss fails here too
        self.bus.sdram.fill(0xa5);
        self.bus.sdram_at_0 = true;
        // R_SYSTEM_POWER_CTRL0, as the BootROM leaves it: or the camera goes off when the power button is let go
        self.bus.write32(0xd000_0064, 1);
        self.enter(&app);
        Ok(())
    }

    /// An app of ours takes the place of the stock firmware, in the state in which ../tools/ram/load.s starts it on the
    /// camera: the last picture sent, interrupts masked, sound off, DMA channels reset, all the rest as the stock firmware left
    /// it, watchdog on.
    pub fn take_over(&mut self, elf: &[u8]) -> Result<(), String> {
        let app = App::new(elf)?;
        self.bus.step = self.cpu.steps;
        self.bus.sdram_at_0 = true;
        self.cpu.set_cpsr(SUPERVISOR);
        for (a, clear, set) in SILENCE {
            let v = self.bus.read32(a) & !clear | set;
            self.bus.write32(a, v);
        }
        for (a, v) in HAND_OVER {
            self.bus.write32(a, v);
        }
        while self.bus.per.display.sending() {
            self.cpu.steps += 64;
            self.bus.tick(self.cpu.steps);
        }
        self.enter(&app);
        Ok(())
    }

    fn enter(&mut self, app: &App) {
        for (at, d) in &app.segments {
            self.bus.poke(*at, d);
        }
        self.cpu.set_cpsr(SUPERVISOR);
        self.cpu.set_pc_bx(app.entry);
    }

    /// Runs for `seconds` of the camera's time, also when its clock changes, or until something stops it.
    pub fn run_for(&mut self, seconds: f64) -> Stop {
        let mut left = seconds;
        while left > 0.0 {
            let step = left.min(0.01);
            left -= step;
            let n = step * self.bus.per.sys.cpu_hz() as f64 / CYCLES_PER_INSTRUCTION as f64;
            let stop = self.run(n as u64, &[], |_| ());
            if stop != Stop::Limit {
                return stop;
            }
        }
        Stop::Limit
    }

    /// Holds one of the five buttons, by its code (2, 7, 8, 12 or 1), or lets go. The power button is `power_button`.
    pub fn hold(&mut self, code: Option<u32>) {
        self.bus.per.adc.button = code.map(|c| {
            let i = BUTTONS.iter().position(|b| *b == c);
            i.unwrap_or_else(|| panic!("no button {c}"))
        });
        self.bus.per.adc.second = None;
    }
    /// Holds two of them at once.
    pub fn hold_two(&mut self, codes: [u32; 2]) {
        self.hold(Some(codes[1]));
        let second = self.bus.per.adc.button;
        self.hold(Some(codes[0]));
        self.bus.per.adc.second = second;
    }
    pub fn power_button(&mut self, down: bool) {
        self.bus.per.sys.power = self.bus.per.sys.power & !1 | down as u32;
    }

    /// All that was sent to the serial port
    pub fn serial(&self) -> String {
        String::from_utf8_lossy(&self.bus.per.uart.out).into_owned()
    }

    /// The sound samples given to the output since the last call, before the volume. Only the last 32768 are kept
    /// unless `bus.per.dac.kept` is raised.
    pub fn take_sound(&mut self) -> Vec<i16> {
        self.bus.per.dac.samples.drain(..).collect()
    }

    /// Puts in a new card of 2 GiB with these files (name, contents); a name may begin with a folder's.
    pub fn insert_card(&mut self, files: &[(String, Vec<u8>)]) -> Result<(), String> {
        self.bus.per.sdc.card = Some(Card::new(cardimage::with_files(files)?));
        Ok(())
    }
    /// All the files on the card, as `insert_card` takes them, in the order of their folders
    pub fn card_files(&self) -> Result<Vec<(String, Vec<u8>)>, String> {
        let card = self.bus.per.sdc.card.as_ref().ok_or("no card")?;
        cardimage::files(&card.data)
    }

    /// Starts again from reset, as after a power-off or by the watchdog. What outlives the supply stays: flash, card,
    /// the counter of EXT_RTC and its registers. So does what is outside the camera: buttons, cable, scene.
    pub fn restart(&mut self) {
        let flash = std::mem::take(&mut self.bus.per.flash.data);
        let mut new = Self::from_reset(std::mem::take(&mut self.bus.rom), flash);
        let (old, per) = (&mut self.bus.per, &mut new.bus.per);
        per.flash.keep_identity(&mut old.flash);
        std::mem::swap(&mut per.pmu, &mut old.pmu);
        per.sdc.card = old.sdc.card.take().map(Card::restarted);
        per.sys.power = old.sys.power;
        (per.adc.button, per.adc.second) = (old.adc.button, old.adc.second);
        per.adc.battery = old.adc.battery;
        per.usb.computer = old.usb.computer;
        per.usb.host = std::mem::take(&mut old.usb.host);
        per.uart.keep_output(&old.uart);
        std::mem::swap(&mut new.bus.scene, &mut self.bus.scene);
        std::mem::swap(&mut new.bus.log, &mut self.bus.log);
        *self = new;
    }

    #[inline(always)]
    pub fn step(&mut self) -> Event {
        if self.cpu.steps & 63 != 0 {
            return self.step_only();
        }
        self.cpu.steps += self.bus.take_owed();
        self.bus.step = self.cpu.steps;
        self.bus.pc = self.cpu.pc();
        self.bus.tick(self.cpu.steps);
        self.cpu.irq_line = self.bus.per.irq();
        self.cpu.fiq_line = self.bus.per.fiq();
        self.step_only()
    }

    /// An instruction between two of those before which the time passes for the rest of the chip: every 64
    #[inline(always)]
    fn step_only(&mut self) -> Event {
        let pc = self.cpu.pc();
        self.bus.pc = pc;
        self.bus.step = self.cpu.steps;
        self.recent[self.cpu.steps as usize % RECENT] = pc;
        self.cpu.step(&mut self.bus)
    }

    /// Run until something stops it. `trace` is called before each instruction. It may go up to 1024 instructions, or
    /// the time of a slow access, beyond `limit`; into how many calls a run is divided changes nothing.
    pub fn run(&mut self, limit: u64, breaks: &[u32], mut trace: impl FnMut(&mut Machine)) -> Stop {
        let end = self.cpu.steps.saturating_add(limit);
        let mut first = true;
        while self.cpu.steps < end {
            let pc = self.cpu.pc();
            if !first && breaks.contains(&pc) {
                return Stop::Breakpoint(pc);
            }
            first = false;
            if self.cpu.steps & 63 == 0 {
                match self.bus.per.sys.end() {
                    Some(End::Off) => return Stop::Off,
                    Some(End::Reset) => return Stop::Reset,
                    None => {}
                }
                if self.bus.per.sdc.awaited() {
                    if self.hop() {
                        first = true; // still at the same instruction
                        continue;
                    }
                    self.bus.per.sdc.interrupted();
                }
            }
            if let Some(stop) = self.first_of_64(pc, &mut trace) {
                return stop;
            }
            // Up to the next multiple of 64 there is nothing else to look at
            let until = end.min((self.cpu.steps + 63) & !63);
            while self.cpu.steps < until {
                let pc = self.cpu.pc();
                if !breaks.is_empty() && breaks.contains(&pc) {
                    return Stop::Breakpoint(pc);
                }
                if let Some(stop) = self.one::<false>(pc, &mut trace) {
                    return stop;
                }
            }
        }
        Stop::Limit
    }

    /// Apart, so that the loop of the others is small
    #[inline(never)]
    fn first_of_64(&mut self, pc: u32, trace: &mut impl FnMut(&mut Machine)) -> Option<Stop> {
        self.one::<true>(pc, trace)
    }

    /// One instruction, for `run`; `FIRST` if the number of those before it may be a multiple of 64.
    #[inline(always)]
    fn one<const FIRST: bool>(
        &mut self,
        pc: u32,
        trace: &mut impl FnMut(&mut Machine),
    ) -> Option<Stop> {
        if !self.executable(pc) {
            return Some(Stop::Lost(pc));
        }
        trace(self);
        let event = if FIRST { self.step() } else { self.step_only() };
        match event {
            Event::Undefined(op) if !self.undefined_handled => {
                return Some(Stop::Undefined(pc, op))
            }
            Event::Unpredictable(op) => return Some(Stop::Unpredictable(pc, op)),
            _ => {}
        }
        if self.cpu.pc() == pc {
            let masked = self.cpu.cpsr() & (crate::cpu::I | crate::cpu::F);
            if masked == 0xc0 && !self.bus.per.sys.watchdog_on() {
                return Some(Stop::DeadLoop(pc));
            }
            // `b .` with interrupts on: the idle task
            if masked & crate::cpu::I == 0 {
                self.hop();
            }
        }
        None
    }

    /// Lets the time pass to the next multiple of 1024 instructions, for code that does nothing but wait; or gives
    /// false if an interrupt waits. How far depends on the state alone, never on where `run` is to end: so the same
    /// machine always does the same.
    fn hop(&mut self) -> bool {
        const HOP: u64 = 1024;
        let free = !self.bus.per.irq();
        if free {
            self.cpu.steps = (self.cpu.steps / HOP + 1) * HOP;
            self.bus.tick(self.cpu.steps);
        }
        self.cpu.irq_line = self.bus.per.irq();
        free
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
