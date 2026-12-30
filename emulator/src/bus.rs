//! Address map, memories, and the way to the peripherals.
use crate::cache::{Cache, Command};
use crate::cpu::Memory;
use crate::log::{AccessLog, Model};
use crate::periph::cdsp::Cdsp;
use crate::periph::converter::upright;
use crate::periph::usb::Copy;
use crate::periph::{pins, Dma, End, Peripherals, CYCLES_PER_INSTRUCTION};
use crate::scene::Scene;

pub const SDRAM_SIZE: usize = 0x80_0000; // 8 MiB: from the flash header through the BootROM's 0x33D8 (read)
pub const SRAM_SIZE: usize = 0x1_0000; // the first 4 KiB are RAM (seen); the rest up to 64 KiB is a guess
pub const VECRAM_SIZE: usize = 0x1000; // size is a guess

/// What a read of the SDRAM without the cache costs beyond the 2 cycles of an instruction, in hundredths of a CPU
/// cycle. Seen with tools/ram/examples/loop.s, 1000 turns: 4014 cycles with the cache, 68948 without, for 4 fetches a
/// turn, as an ARM7TDMI fetches 3 times for a branch taken.
pub const UNCACHED_READ: u64 = (68_948 - 4_014) * 100 / 4_001;
/// The same for others, as tools/ram/examples/cost.s saw them, 64 at a time: a line fill, against a hit
pub const LINE_FILL: u64 = (1_650 - 526) * 100 / 64;
/// A write to the SDRAM without the cache, against one through it: 846 or 844 cycles, 460 or 462
pub const UNCACHED_WRITE: u64 = 600;
/// A read, a write or a fetch of the internal RAM, against a hit: 844 cycles against 526, 784 against 460; 64
/// instructions there, 67 fetches with those after the two branches, 414 against 78
pub const SRAM_ACCESS: u64 = 500;
/// A read of a timer's register: as long. GUESS: the same for the other peripherals below 0xD0000000
pub const REGISTER_READ: u64 = 500;
/// A read of R_SYSTEM_PLLEN: 784 cycles. GUESS: the same for the others from 0xD0000000 on
pub const SYSTEM_READ: u64 = 400;
/// A write to a timer's register: 720 cycles. GUESS: the same for all others but the cache's, which cost nothing (seen)
pub const REGISTER_WRITE: u64 = 400;
const OWED_PER_STEP: u64 = 100 * CYCLES_PER_INSTRUCTION;

pub struct Bus {
    pub rom: Vec<u8>,
    pub sdram: Box<[u8; SDRAM_SIZE]>,
    pub sram: Vec<u8>,
    /// 0xF8400000: exception vectors and three status bytes of the BootROM
    pub vecram: Vec<u8>,
    /// What is at address 0: the BootROM at reset, the SDRAM later
    pub sdram_at_0: bool,
    pub cache: Cache,
    /// Time that accesses took beyond the instructions' own and that has not passed yet, in hundredths of a CPU cycle
    owed: u64,
    /// Where the next instruction is fetched if there is no branch, when the last came without the cache
    next_fetch: u32,
    pub per: Peripherals,
    pub log: AccessLog,
    pub screen: Screen,
    /// Why the last picture that was sent did not get to the panel, if so
    pub refused: Option<&'static str>,
    /// Why what was sent last is not the picture in the memory, if so
    pub spoilt: Option<&'static str>,
    /// What the camera looks at
    pub scene: Scene,
    /// Set by the machine before each instruction, for the log
    pub pc: u32,
    pub step: u64,
}

pub const SCREEN_WIDTH: usize = 320;
pub const SCREEN_HEIGHT: usize = 240;

/// What the panel shows, upright, RGB565. Its light is not in it: see `pins::BACKLIGHT`.
pub struct Screen {
    pub width: usize,
    pub height: usize,
    pub pixels: Vec<u8>,
    /// How many pictures the panel has taken
    pub count: u64,
    /// How many times `pixels` may have changed: by a picture, or by a command to the panel
    pub changes: u64,
    /// The panel's memory: its last picture, also while it is off
    memory: Vec<u8>,
}

impl Default for Screen {
    fn default() -> Self {
        let black = vec![0; 2 * SCREEN_WIDTH * SCREEN_HEIGHT];
        Screen {
            width: SCREEN_WIDTH,
            height: SCREEN_HEIGHT,
            pixels: black.clone(),
            count: 0,
            changes: 0,
            memory: black,
        }
    }
}

impl Screen {
    pub fn ppm(&self) -> Vec<u8> {
        let mut out = format!("P6 {} {} 255\n", self.width, self.height).into_bytes();
        out.extend(self.rgb());
        out
    }
    /// Red, green, blue, a byte each, line by line from the top left
    pub fn rgb(&self) -> Vec<u8> {
        let rgba = self.rgba();
        rgba.chunks(4).flat_map(|p| [p[0], p[1], p[2]]).collect()
    }
    /// The same for one pixel
    pub fn pixel(&self, x: usize, y: usize) -> [u8; 3] {
        assert!(x < self.width && y < self.height, "no pixel ({x}, {y})");
        let at = 2 * (y * self.width + x);
        let [r, g, b, _] = rgba([self.pixels[at], self.pixels[at + 1]]);
        [r, g, b]
    }
    pub fn rgba(&self) -> Vec<u8> {
        let pixels = self.pixels.as_chunks().0;
        pixels.iter().flat_map(|p| rgba(*p)).collect()
    }
}

fn rgba(rgb565: [u8; 2]) -> [u8; 4] {
    let wide = |v: u16, bits: u32| (v as u32 * 255 / ((1 << bits) - 1)) as u8;
    let v = u16::from_le_bytes(rgb565);
    [wide(v >> 11, 5), wide(v >> 5 & 63, 6), wide(v & 31, 5), 255]
}

/// Where an address is in the SDRAM; accesses are aligned, and written so the compiler knows that they stay inside.
#[inline(always)]
fn offset(a: u32, n: usize) -> usize {
    a as usize & (SDRAM_SIZE - n)
}

#[inline(always)]
fn get(m: &[u8], o: usize, n: usize) -> u32 {
    let mut v = 0;
    for (i, b) in m[o..o + n].iter().enumerate() {
        v |= (*b as u32) << (8 * i);
    }
    v
}

enum Place {
    Rom(usize),
    Flash(usize),
    Sdram(usize),
    Sram(usize),
    Vec(usize),
    Reg,
    None,
}

impl Bus {
    pub fn new(rom: Vec<u8>, flash: Vec<u8>) -> Self {
        let per = Peripherals::new(flash);
        Bus {
            rom,
            sdram: vec![0; SDRAM_SIZE].try_into().expect("the size is right"),
            sram: vec![0; SRAM_SIZE],
            vecram: vec![0; VECRAM_SIZE],
            sdram_at_0: false,
            cache: Cache::default(),
            owed: 0,
            next_fetch: 1,
            per,
            log: AccessLog::default(),
            screen: Screen::default(),
            refused: None,
            spoilt: None,
            scene: Scene::default(),
            pc: 0,
            step: 0,
        }
    }

    #[inline(always)]
    fn place(&self, a: u32) -> Place {
        let o = a as usize;
        match a >> 24 {
            0x00..=0x0f => {
                if self.sdram_at_0 {
                    if o < SDRAM_SIZE {
                        Place::Sdram(o)
                    } else {
                        Place::None
                    }
                } else if o < 0x10000 {
                    Place::Rom(o & 0x7fff)
                } else {
                    Place::None
                }
            }
            // 0xA0000000 shows the same contents as 0x20000000 (seen, first 4 KiB)
            0x20 | 0xa0 => {
                let o = o & 0xff_ffff;
                if o < SDRAM_SIZE {
                    Place::Sdram(o)
                } else {
                    Place::None
                }
            }
            // Seen at 0xB0000000; the header's source address 0x30000200 is the same flash (inferred, as for 0x20/0xA0)
            0x30 | 0xb0 => {
                let o = o & 0xff_ffff;
                if o < self.per.flash.data.len() {
                    Place::Flash(o)
                } else {
                    Place::None
                }
            }
            0xc0..=0xdf | 0xff => Place::Reg,
            0xf0 if o & 0xff_ffff < 0x10000 => Place::Rom(o & 0x7fff),
            0xf8 => match a & 0xff_ffff {
                x if (x as usize) < SRAM_SIZE => Place::Sram(x as usize),
                x @ 0x40_0000.. if ((x - 0x40_0000) as usize) < VECRAM_SIZE => {
                    Place::Vec((x - 0x40_0000) as usize)
                }
                x if x & !3 == 0x50_0000 => Place::Reg,
                _ => Place::None,
            },
            _ => Place::None,
        }
    }

    fn slice(&mut self, a: u32) -> Option<(&mut [u8], bool)> {
        Some(match self.place(a) {
            Place::Sdram(o) => (&mut self.sdram[o..], true),
            Place::Sram(o) => (&mut self.sram[o..], true),
            Place::Vec(o) => (&mut self.vecram[o..], true),
            Place::Rom(o) => (&mut self.rom[o..], false),
            Place::Flash(o) => (&mut self.per.flash.data[o..], false),
            _ => return None,
        })
    }

    #[inline(always)]
    fn read(&mut self, a: u32, n: usize) -> u32 {
        if self.cache.reads_through(a) {
            return get(&self.sdram[..], offset(a, n), n);
        }
        if self.cache.caches(a) {
            return self.search(a, n);
        }
        self.read_memory(a, n)
    }

    /// Reads through the cache.
    #[inline(never)]
    fn search(&mut self, a: u32, n: usize) -> u32 {
        if let Some(v) = self.cache.read(a, n, self.pc, &self.sdram[..]) {
            return v;
        }
        // Read again after it: the line that had to go may have been written to this same memory
        if self.fill(a) {
            if let Some(v) = self.cache.present(a, n, self.pc, &self.sdram[..]) {
                return v;
            }
        }
        self.read_memory(a, n)
    }

    /// Line fill. False if there is no memory there, or no way for it.
    fn fill(&mut self, a: u32) -> bool {
        let Some((m, _)) = self.slice(a & !15) else {
            return false;
        };
        let line = *m.first_chunk::<16>().expect("memories end with a line");
        let done = self.cache.fill(a, &line, &mut self.sdram[..]);
        if done {
            self.owed += LINE_FILL;
        }
        done
    }

    /// Reads without the cache.
    #[inline(always)]
    fn read_memory(&mut self, a: u32, n: usize) -> u32 {
        let get = |m: &[u8], o: usize| get(m, o, n);
        match self.place(a) {
            Place::Sdram(o) => {
                if a >= 0x8000_0000 {
                    self.owed += UNCACHED_READ;
                }
                get(&self.sdram[..], o)
            }
            Place::Rom(o) => get(&self.rom, o),
            Place::Sram(o) => {
                self.owed += SRAM_ACCESS;
                get(&self.sram, o)
            }
            Place::Vec(o) => get(&self.vecram, o),
            Place::Flash(_) if self.per.flash.working() => {
                self.per.flash.window_too_early += 1;
                !0 >> (32 - 8 * n)
            }
            Place::Flash(o) => get(&self.per.flash.data, o),
            Place::Reg => {
                let v = self.reg_read(a, n);
                self.owed += match a >> 24 {
                    0xff => 0,
                    0xd0..=0xdf => SYSTEM_READ,
                    _ => REGISTER_READ,
                };
                v
            }
            Place::None => {
                let tag = (a >> 24 == 0xf7).then(|| self.cache.tag(a & 0xff_ffff));
                let (v, model) = match tag.flatten() {
                    Some(v) => (v, Model::Modelled),
                    None => (0, Model::Unmapped),
                };
                self.log
                    .add(self.step, self.pc, a, n as u8, false, v, model);
                v
            }
        }
    }

    #[inline(always)]
    fn fetch(&mut self, a: u32, n: usize) -> u32 {
        let v = if self.cache.reads_through(a) {
            get(&self.sdram[..], offset(a, n), n)
        } else {
            self.fetch_slowly(a, n)
        };
        // The CPU fetches two instructions ahead: in the next line, when this is one of the last two of its line
        let ahead = a.wrapping_add(2 * n as u32);
        if a as usize & 15 >= 16 - 2 * n && !self.cache.reads_through(ahead) {
            // Its second word: the first was fetched just before
            self.fetch_line(ahead, ahead & 15 != 0);
        }
        v
    }
    /// The CPU fetches at `a`. A line fill is a use of the way only if `used`: that for one word ahead is not, and when two
    /// words are fetched, the second hits (seen with replace.s, arguments 4 and 5).
    #[inline(never)]
    fn fetch_line(&mut self, a: u32, used: bool) {
        if self.cache.caches(a) && !self.cache.hit(a) && self.fill(a) && used {
            self.cache.hit(a);
        }
    }
    #[inline(never)]
    fn fetch_slowly(&mut self, a: u32, n: usize) -> u32 {
        let each = match a >> 16 {
            0xa000..=0xa0ff => UNCACHED_READ,
            0xf800 => SRAM_ACCESS,
            _ => 0,
        };
        if each != 0 {
            // A branch taken costs two fetches more, of the instructions after it
            if a != self.next_fetch {
                self.owed += 2 * each;
            }
            self.next_fetch = a.wrapping_add(n as u32);
        }
        // The instructions after it are fetched too. If it is the last of its line, no other word is: a use all the same,
        // as invalidate.s found (3728 words; 3752 if not), for a reason not known
        self.fetch_line(a, true);
        if self.cache.caches(a) {
            if let Some(v) = self.cache.present(a, n, self.pc, &self.sdram[..]) {
                return v;
            }
        }
        self.read_memory(a, n)
    }

    /// Whole instructions of the time that is owed, to be let pass in steps of 64
    #[inline(always)]
    pub fn take_owed(&mut self) -> u64 {
        if self.owed < 64 * OWED_PER_STEP {
            return 0;
        }
        let n = self.owed / (64 * OWED_PER_STEP);
        self.owed %= 64 * OWED_PER_STEP;
        64 * n
    }
    fn now(&self) -> u64 {
        self.step + self.owed / OWED_PER_STEP
    }

    #[inline(always)]
    fn write(&mut self, a: u32, n: usize, v: u32) {
        let b = v.to_le_bytes();
        if self.cache.writes_through(a) {
            let o = offset(a, n);
            self.sdram[o..o + n].copy_from_slice(&b[..n]);
            return;
        }
        match self.place(a) {
            Place::Sdram(o) => {
                if a >= 0x8000_0000 {
                    self.owed += UNCACHED_WRITE;
                }
                if self.cache.idle() || !self.cache.write(a, o, &b[..n], &mut self.sdram[..]) {
                    self.sdram[o..o + n].copy_from_slice(&b[..n])
                }
            }
            Place::Sram(o) => {
                self.owed += SRAM_ACCESS;
                self.sram[o..o + n].copy_from_slice(&b[..n])
            }
            Place::Vec(o) => self.vecram[o..o + n].copy_from_slice(&b[..n]),
            Place::Reg => {
                self.reg_write(a, n, v);
                if a >> 24 != 0xff {
                    self.owed += REGISTER_WRITE;
                }
            }
            // Writes to the ROM and to the flash window have no known effect: logged, not done.
            _ => self
                .log
                .add(self.step, self.pc, a, n as u8, true, v, Model::Unmapped),
        }
    }

    #[cold]
    fn reg_read(&mut self, a: u32, n: usize) -> u32 {
        let sh = (a & 3) * 8;
        let (w, model) = match (a >> 24 == 0xff).then(|| self.cache.register(a & 0xff_fffc)) {
            Some(Some(v)) => (v, Model::Modelled),
            _ => self.per.read(a & !3, self.now()),
        };
        // Before the program can see that it is done
        self.convert();
        let v = if n == 4 {
            w
        } else {
            w >> sh & ((1u32 << (8 * n)) - 1)
        };
        self.log
            .add(self.step, self.pc, a, n as u8, false, v, model);
        v
    }

    #[cold]
    fn reg_write(&mut self, a: u32, n: usize, v: u32) {
        let sh = (a & 3) * 8;
        // Lanes not written keep the value last written: registers are taken as 32 bits wide.
        let mask = if n == 4 {
            !0
        } else {
            ((1u32 << (8 * n)) - 1) << sh
        };
        let w = self.per.latched(a & !3) & !mask | v << sh & mask;
        let mut model = self.per.write(a & !3, w, mask, self.now());
        if a >> 24 == 0xff {
            model = self.cache_write(a & 0xff_fffc, w);
        }
        if self.per.display.begun && !self.send_picture() {
            model = Model::Unmodelled;
        }
        self.log.add(self.step, self.pc, a, n as u8, true, v, model);
        if let Some(r) = self.per.remap.take() {
            self.sdram_at_0 = r;
        }
        while let Some(d) = self.per.dma_request.pop() {
            self.dma(d);
        }
        if std::mem::take(&mut self.per.panel.changed) {
            self.show();
        }
        if let Some((from, len)) = self.per.spifc.write_from.take() {
            // From the internal RAM the controller gets zeros (seen: tools/write_flash.py's first trial)
            let data = if from >> 24 == 0xf8 {
                vec![0; len]
            } else {
                self.peek(from, len)
            };
            self.per.spifc.finish_write(&mut self.per.flash, &data);
        }
        if a >> 16 == 0xd110 {
            self.usb_transfer();
        }
    }

    /// The display controller begins a picture: the panel gets it from the frame buffer. False if it cannot take it.
    /// GUESS: the whole picture is read at that moment.
    fn send_picture(&mut self) -> bool {
        self.per.display.begun = false;
        let off = !self.per.sys.screen_on();
        let zeros = off || self.per.display.sends_zeros();
        let held = self.per.uart.holds_ioa7();
        self.spoilt = if held {
            Some("the serial port is on (bit 12 of 0xC0070008) and holds the screen's data line IOA7 at 1")
        } else if off {
            Some("bits 6 and 7 of 0xD0000074 are not set, so the screen stays blank")
        } else {
            zeros.then_some("R_PPU_ENABLE is 0, so zeros are sent")
        };
        let at = self.per.display.source;
        let len = 2 * SCREEN_WIDTH * SCREEN_HEIGHT;
        let in_ram = matches!(self.place(at), Place::Sdram(o) if o + len <= SDRAM_SIZE);
        self.refused = if in_ram {
            let display = self.per.display.trouble();
            display.or_else(|| self.per.panel.trouble())
        } else {
            Some("R_TV_FBI_ADDR is not in the SDRAM")
        };
        if self.refused.is_some() {
            return false;
        }
        let mut sent = if zeros {
            vec![0; len]
        } else {
            self.peek(at, len)
        };
        if held {
            sent.iter_mut().for_each(|b| *b |= 0x80);
        }
        self.screen.memory = upright(&sent, SCREEN_WIDTH, SCREEN_HEIGHT);
        self.screen.count += 1;
        self.show();
        true
    }

    /// Makes what is seen from the panel's memory and state.
    fn show(&mut self) {
        let s = &mut self.screen;
        s.changes += 1;
        s.pixels = match self.per.panel.shows() {
            Some(inverted) => {
                let turn = if inverted { 0xff } else { 0 };
                s.memory.iter().map(|b| b ^ turn).collect()
            }
            None => vec![0; s.memory.len()],
        };
    }

    fn cache_write(&mut self, o: u32, v: u32) -> Model {
        match self.cache.command(o, v, self.pc, &mut self.sdram[..]) {
            Command::Done => Model::Modelled,
            Command::Unknown => Model::Unmodelled,
            Command::Lock(a) => {
                if let Some((m, _)) = self.slice(a) {
                    let line = *m.first_chunk::<16>().expect("memories end with a line");
                    let way = v as usize >> 2 & 3;
                    self.cache.lock(a, way, &line, &mut self.sdram[..]);
                }
                Model::Guess
            }
        }
    }

    /// What the projector shows, if it is on: its panel gets the same pictures as the screen (see `pins`).
    pub fn projection(&self) -> Option<&Screen> {
        self.per.drives(pins::PROJECTOR).then_some(&self.screen)
    }

    /// Moves what the DMA of the USB controller has to move now.
    pub fn usb_transfer(&mut self) {
        while let Some(c) = self.per.usb.transfer() {
            match c {
                Copy::FromMemory(from, n) => {
                    let d = self.peek(from, n);
                    self.per.usb.fetched(d);
                }
                Copy::Sound(from, n) => {
                    let d = self.peek(from, n);
                    self.per.usb.sound_fetched(d);
                }
                Copy::ToMemory(to, d) => self.master_write(to, &d),
            }
        }
    }

    /// Advances the peripherals to instruction number `step`, and does the memory work that has come due.
    #[inline(always)]
    pub fn tick(&mut self, step: u64) {
        // Also when the time passes without instructions: an access from outside, as by `Machine::take_over`, comes now
        self.step = step;
        self.per.tick(self.now());
        if self.per.usb.computer {
            self.usb_transfer();
        }
        if self.per.memory_work != 0 {
            self.memory_work();
        }
    }

    /// Writes the result of the image converter, if it has just ended.
    fn convert(&mut self) {
        if let Some(c) = self.per.conv.ended.take() {
            let source = self.peek(c.from, 2 * c.width * c.height);
            self.master_write(c.to, &c.convert(&source));
        }
    }

    #[cold]
    fn memory_work(&mut self) {
        let due = std::mem::take(&mut self.per.memory_work);
        self.convert();
        if due & 1 << 6 != 0 && self.per.display.begun {
            self.send_picture();
        }
        if due & 1 << 4 != 0 {
            self.camera_frame();
        }
        if due & 1 << 5 != 0 {
            while let Some((b, samples)) = self.per.mic.full() {
                self.master_write(b.to, &samples);
                self.per.dma.buffer_done(b.ch);
            }
        }
        for i in 0..2 {
            // Taken out while it works, since it works on the bus
            if due & 1 << i != 0 {
                let mut c = std::mem::take(&mut self.per.codec[i]);
                c.work(self);
                self.per.codec[i] = c;
            }
            if due & 4 << i != 0 {
                let mut s = std::mem::take(&mut self.per.scaler[i]);
                s.work(self);
                self.per.scaler[i] = s;
            }
        }
    }

    /// A frame starts: the image processor gives it to the scalers that wait for one.
    /// GUESS: whatever size a scaler asks for, it gets the middle of the picture in that shape.
    fn camera_frame(&mut self) {
        let n = self.per.cdsp.frames;
        for i in 0..2 {
            if let Some((w, h)) = self.per.scaler[i].direct() {
                let mut lines = self.scene.take(n, w, h, (w, h));
                self.per.cdsp.colour(&mut lines);
                let time = Cdsp::lines_time(self.per.sys.cpu_hz());
                self.per.scaler[i].picture(lines, time);
            }
        }
    }

    /// Transfers are done at once, when they are started.
    fn dma(&mut self, d: Dma) {
        let mut data = vec![0u8; d.len];
        match d.src {
            End::Memory(s) => {
                for (i, b) in data.iter_mut().enumerate() {
                    let a = s.wrapping_add(i as u32);
                    match self.slice(a) {
                        Some((m, _)) => *b = m[0],
                        None => self
                            .log
                            .add(self.step, self.pc, a, 1, false, 0, Model::Unmapped),
                    }
                }
            }
            End::Spi0 => data.copy_from_slice(&self.per.spi_take(d.len)),
            End::Sdc => data.copy_from_slice(&self.per.sdc.take(d.len)),
            End::Dac(_) => {}
        }
        match d.dst {
            End::Memory(t) => {
                self.master_write(t, &data);
            }
            End::Spi0 => self.per.spi_give(&data),
            End::Sdc => self.per.sdc.give(&data),
            End::Dac(ch) => self.per.dac.play(ch, &data),
        }
    }

    /// Read memory without side effects or logging: for the bus masters, the tests and the command line. The cache is
    /// passed by.
    pub fn peek32(&mut self, a: u32) -> u32 {
        let mut v = 0;
        for i in 0..4 {
            v |= (self
                .slice(a.wrapping_add(i))
                .map(|(m, _)| m[0])
                .unwrap_or(0) as u32)
                << (8 * i);
        }
        v
    }
    pub fn peek(&mut self, a: u32, n: usize) -> Vec<u8> {
        let mut out = Vec::with_capacity(n);
        while out.len() < n {
            let left = n - out.len();
            match self.slice(a.wrapping_add(out.len() as u32)) {
                Some((m, _)) => out.extend_from_slice(&m[..left.min(m.len())]),
                None => out.push(0),
            }
        }
        out
    }
    /// Changes memory from outside the camera, for the tests and the command line: in the cache too, so that the CPU
    /// sees it. What a part of the chip writes goes through `master_write`.
    pub fn poke(&mut self, a: u32, d: &[u8]) {
        self.store(a, d, false);
    }
    /// A bus master other than the CPU writes: the cache does not notice, and its lines may become stale.
    pub fn master_write(&mut self, a: u32, d: &[u8]) {
        self.store(a, d, true);
    }
    fn store(&mut self, a: u32, d: &[u8], master: bool) {
        let mut done = 0;
        while done < d.len() {
            let to = a.wrapping_add(done as u32);
            let rest = &d[done..];
            if let Place::Sdram(o) = self.place(to) {
                let n = rest.len().min(SDRAM_SIZE - o);
                if master {
                    self.cache.overwritten(o, n, &self.sdram[..]);
                } else {
                    self.cache.poked(o, &rest[..n]);
                }
                self.sdram[o..o + n].copy_from_slice(&rest[..n]);
                done += n;
                continue;
            }
            match self.slice(to) {
                Some((m, true)) => {
                    let n = m.len().min(rest.len());
                    m[..n].copy_from_slice(&rest[..n]);
                    done += n;
                }
                _ => {
                    if master {
                        let v = d[done] as u32;
                        self.log
                            .add(self.step, self.pc, to, 1, true, v, Model::Unmapped);
                    }
                    done += 1;
                }
            }
        }
    }
    pub fn poke32(&mut self, a: u32, v: u32) {
        self.poke(a, &v.to_le_bytes())
    }
}

impl Memory for Bus {
    #[inline(always)]
    fn fetch32(&mut self, a: u32) -> u32 {
        self.fetch(a, 4)
    }
    #[inline(always)]
    fn fetch16(&mut self, a: u32) -> u16 {
        self.fetch(a, 2) as u16
    }
    #[inline(always)]
    fn read8(&mut self, a: u32) -> u8 {
        self.read(a, 1) as u8
    }
    #[inline(always)]
    fn read16(&mut self, a: u32) -> u16 {
        self.read(a, 2) as u16
    }
    #[inline(always)]
    fn read32(&mut self, a: u32) -> u32 {
        self.read(a, 4)
    }
    #[inline(always)]
    fn write8(&mut self, a: u32, v: u8) {
        self.write(a, 1, v as u32)
    }
    #[inline(always)]
    fn write16(&mut self, a: u32, v: u16) {
        self.write(a, 2, v as u32)
    }
    #[inline(always)]
    fn write32(&mut self, a: u32, v: u32) {
        self.write(a, 4, v)
    }
}
