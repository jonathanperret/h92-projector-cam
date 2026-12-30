//! Flash controller (`soc/spi-flash.md`), **for reading only**: this driver has nothing that erases or programs.
use crate::regs::spifc::*;
use crate::time::{wait_until, Micros};
use crate::{peripherals, TimedOut};

/// Where the whole flash can be read like memory
const WINDOW: *const u8 = 0xB000_0000 as *const u8;

const READY: u32 = 1;
/// `R_SPIFC_CTRL`: number of wires for the address, the data and the command; one wire is 0
const WIRES: u32 = 0xFC;
const BY_COMMAND: u32 = 1 << 8;
const OUT: u32 = 1 << 10;
const EMPTY: u32 = 1 << 14;
const DONE: u32 = 1 << 15;
/// `R_SPIFC_PARA`
const NO_ADDRESS: u32 = 1 << 12;
const NO_DATA: u32 = 1 << 13;
const NO_ENHANCE: u32 = 1 << 14;
/// Far more than 24 bytes need
const LIMIT: Micros = Micros(10_000);

/// The questions that the driver can ask: none changes anything in the chip.
#[derive(Clone, Copy)]
#[repr(u32)]
enum Question {
    Id = 0x9F,
    UniqueNumber = 0x4B,
}

pub struct Spifc(());

impl Spifc {
    pub fn new(_: peripherals::Spifc) -> Spifc {
        Spifc(())
    }

    /// The first `len` bytes of the flash, as memory.
    ///
    /// # Safety
    /// The chip must have that many bytes, and nothing may erase or program it.
    pub unsafe fn window(&self, len: usize) -> &'static [u8] {
        core::slice::from_raw_parts(WINDOW, len)
    }
    /// Maker, kind and size of the chip.
    pub fn id(&mut self) -> Result<[u8; 3], TimedOut> {
        let [a, b, c, _] = self.ask::<1>(Question::Id)?[0].to_le_bytes();
        Ok([a, b, c])
    }
    /// The number that no other chip has.
    pub fn unique_number(&mut self) -> Result<[u8; 16], TimedOut> {
        // Four bytes come before it
        let words = self.ask::<5>(Question::UniqueNumber)?;
        let mut number = [0; 16];
        for (to, word) in number.as_chunks_mut().0.iter_mut().zip(&words[1..]) {
            *to = word.to_le_bytes();
        }
        Ok(number)
    }

    /// As the stock firmware (`0x152F8`), which puts the registers back afterwards for the window (`0x155B0`).
    fn ask<const WORDS: usize>(&mut self, question: Question) -> Result<[u32; WORDS], TimedOut> {
        // An interrupt handler might read the window
        critical_section::with(|_| {
            wait_until(LIMIT, || R_SPIFC_CTRL.any(READY))?;
            let (ctrl, cmd, para, ext) = (
                R_SPIFC_CTRL.read(),
                R_SPIFC_CMD.read(),
                R_SPIFC_PARA.read(),
                R_SPIFC_EXT_CTRL.read(),
            );
            R_SPIFC_CTRL.write(ctrl | DONE);
            R_SPIFC_ADDRL.write(0);
            R_SPIFC_ADDRH.write(0);
            R_SPIFC_EXT_CTRL.write(ext & !0xFF00 | 1);
            R_SPIFC_TX_BC.write(0);
            R_SPIFC_RX_BC.write(4 * WORDS as u32);
            R_SPIFC_PARA.write(para & !(0xFFF | NO_DATA) | NO_ADDRESS | NO_ENHANCE);
            R_SPIFC_CTRL.write(ctrl & !(WIRES | OUT | DONE) | BY_COMMAND);
            // Starts it. Bits 8, 9 and 13: other kinds of commands
            R_SPIFC_CMD.write(cmd & !0x23FF | question as u32);
            let answer = Self::answer();

            R_SPIFC_CTRL.write(ctrl);
            R_SPIFC_PARA.write(para);
            R_SPIFC_TX_BC.write(0);
            R_SPIFC_RX_BC.write(0x20);
            R_SPIFC_EXT_CTRL.write(ext);
            R_SPIFC_CMD.write(cmd);
            answer
        })
    }
    fn answer<const WORDS: usize>() -> Result<[u32; WORDS], TimedOut> {
        let mut words = [0; WORDS];
        for word in &mut words {
            wait_until(LIMIT, || R_SPIFC_CTRL.any(READY))?;
            wait_until(LIMIT, || !R_SPIFC_CTRL.any(EMPTY))?;
            // The stock firmware writes before each word that it reads
            R_SPIFC_RX_RD.write(0);
            *word = R_SPIFC_RX_RD.read();
        }
        Ok(words)
    }
}
