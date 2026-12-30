//! The emulated camera in its BootROM's USB mode, driven by a program at the other end of the USB cable:
//! ../tools/test_write_flash.py. One request a line on standard input, one answer a line on standard output.
use h92emu::image;
use h92emu::machine::{Machine, Stop};
use h92emu::periph::usb_host::{Failure, Outcome, Transfer};
use std::io::{BufRead, Write};

const USAGE: &str = "\
usbhost FLASH [ROM]
  out HEX      a packet to the camera; answers: ok, or timeout if it does not take it
  in N         up to N bytes from the camera; answers: ok HEX, stall (which it clears), or timeout
  peek A N     N bytes of memory at A (hexadecimal numbers), without the camera's knowledge
  poke A HEX   changes the memory, likewise
  save FILE    the flash as it is now
  stats        erases, page programs, commands sent to the busy flash, lowest stack pointer (hexadecimal)
  boot         switches off and on, and tells whether the stock firmware reaches its idle task";

/// The BootROM's USB loop (read)
const LOOP: u32 = 0xf000_37a8;
/// The stock firmware's idle task (read)
const IDLE: u32 = 0xb80;
const PATIENCE: u64 = 400_000_000;
/// The disk's endpoints (read)
const TO_HOST: u8 = 0x81;
const TO_DEVICE: u8 = 2;

struct Host {
    m: Machine,
    low: u32,
}

impl Host {
    fn new(rom: Vec<u8>, flash: Vec<u8>) -> Self {
        let mut m = Machine::from_reset(rom, flash);
        m.bus.per.flash.busy_reads = 3;
        Host { m, low: u32::MAX }
    }
    /// Runs until `done`, or gives up.
    fn until(&mut self, done: impl Fn(&Machine) -> bool) -> bool {
        let end = self.m.cpu.steps + PATIENCE;
        while !done(&self.m) {
            if self.m.cpu.steps > end {
                return false;
            }
            self.m.step();
            self.low = self.low.min(self.m.cpu.reg(13));
        }
        true
    }
    /// Does a transfer, or gives it up: what had come by then.
    fn transfer(&mut self, address: u8, t: Transfer) -> Outcome {
        let id = self.m.bus.per.usb.host.submit(address, t);
        if self.until(|m| m.bus.per.usb.host.done(id)) {
            return self.m.bus.per.usb.host.outcome(id).unwrap();
        }
        let got = self.m.bus.per.usb.host.cancel(id);
        Some(got).filter(|d| !d.is_empty()).ok_or(Failure::Timeout)
    }
    fn receive(&mut self, n: usize) -> String {
        match self.transfer(TO_HOST, Transfer::In(n)) {
            Ok(d) => format!("ok {}", hex(&d)),
            Err(Failure::Stall) => {
                let clear = [2, 1, 0, 0, TO_HOST, 0, 0, 0];
                match self.transfer(0, Transfer::Control(clear, vec![])) {
                    Ok(_) => "stall".into(),
                    Err(e) => format!("{e:?}"),
                }
            }
            Err(e) => format!("{e:?}").to_lowercase(),
        }
    }
    /// Until the computer has configured the device
    fn enumerate(&mut self) -> Result<(), String> {
        self.m.plug_in_computer();
        let done = |m: &Machine| m.bus.per.usb.host.device.is_some();
        match self.until(done) {
            true => Ok(()),
            false => Err("the computer does not see the camera".into()),
        }
    }
    fn answer(&mut self, line: &str) -> Result<String, String> {
        let w: Vec<&str> = line.split_whitespace().collect();
        let number = |s: &str| u32::from_str_radix(s, 16).map_err(|e| e.to_string());
        Ok(match w[..] {
            ["out", d] => match self.transfer(TO_DEVICE, Transfer::Out(bytes(d)?, false)) {
                Ok(_) => "ok".into(),
                Err(e) => format!("{e:?}").to_lowercase(),
            },
            ["in", n] => self.receive(n.parse().map_err(|_| "in N")?),
            ["peek", a, n] => {
                let d = self.m.bus.peek(number(a)?, number(n)? as usize);
                format!("ok {}", hex(&d))
            }
            ["poke", a, d] => {
                self.m.bus.poke(number(a)?, &bytes(d)?);
                "ok".into()
            }
            ["save", f] => {
                std::fs::write(f, &self.m.bus.per.flash.data).map_err(|e| e.to_string())?;
                "ok".into()
            }
            ["stats"] => {
                let f = &self.m.bus.per.flash;
                format!(
                    "ok {} {} {} {:x}",
                    f.erases, f.programs, f.too_early, self.low
                )
            }
            ["boot"] => {
                let flash = self.m.bus.per.flash.data.clone();
                *self = Host::new(self.m.bus.rom.clone(), flash);
                match self.m.run(PATIENCE, &[IDLE, LOOP], |_| {}) {
                    Stop::Breakpoint(IDLE) => "ok firmware".into(),
                    Stop::Breakpoint(LOOP) => "ok usb".into(),
                    s => format!("ok {s:?}"),
                }
            }
            _ => return Err("unknown request".into()),
        })
    }
}

fn hex(d: &[u8]) -> String {
    d.iter().map(|b| format!("{b:02x}")).collect()
}

fn bytes(s: &str) -> Result<Vec<u8>, String> {
    if !s.is_ascii() || !s.len().is_multiple_of(2) {
        return Err("not hexadecimal".into());
    }
    (0..s.len() / 2)
        .map(|i| u8::from_str_radix(&s[2 * i..2 * i + 2], 16).map_err(|e| e.to_string()))
        .collect()
}

fn main() -> Result<(), String> {
    let args: Vec<String> = std::env::args().skip(1).collect();
    let flash = args.first().ok_or(USAGE)?;
    let rom = match args.get(1) {
        Some(f) => f.into(),
        None => image::dumps_dir().join("bootrom.bin"),
    };
    let mut data = image::load(flash.as_ref())?;
    data.resize(image::FLASH_SIZE, 0xff);
    // As with the needle: the BootROM does not see the header, if there is one, until its USB mode has come
    let header = data[..4].to_vec();
    data[..4].fill(0);
    let mut h = Host::new(image::load(&rom)?, data);
    let say = |s: &str| {
        println!("{s}");
        std::io::stdout().flush().map_err(|e| e.to_string())
    };
    if h.m.run(PATIENCE, &[LOOP], |_| {}) != Stop::Breakpoint(LOOP) {
        return Err("the BootROM did not come to its USB mode".into());
    }
    h.m.bus.per.flash.data[..4].copy_from_slice(&header);
    h.enumerate()?;
    say("ready")?;
    for line in std::io::stdin().lock().lines() {
        let line = line.map_err(|e| e.to_string())?;
        say(&h.answer(&line).unwrap_or_else(|e| format!("error {e}")))?;
    }
    Ok(())
}
