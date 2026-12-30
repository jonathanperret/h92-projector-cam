//! Flash controller (`soc/spi-flash.md`). **This part only reads.** What erases and programs is `Writer`, which is in the
//! program only with the feature `flash-write`.
use crate::regs::spifc::*;
use crate::time::{wait_until, Micros};
use crate::{peripherals, TimedOut};

#[cfg(feature = "flash-write")]
mod write;
#[cfg(feature = "flash-write")]
pub use write::{Error, Writer, PAGE, SECTOR};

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
/// `R_SPIFC_CMD`: nothing follows the command
#[cfg(feature = "flash-write")]
const ALONE: u32 = 1 << 9;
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
    /// The chip must have that many bytes, and nothing may erase or program them while the slice is in use.
    pub unsafe fn window(&self, len: usize) -> &[u8] {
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

    fn ask<const WORDS: usize>(&mut self, question: Question) -> Result<[u32; WORDS], TimedOut> {
        // An interrupt handler might read the window
        critical_section::with(|_| Commands::begin()?.ask(question as u8))
    }
}

/// What comes after the byte of a command.
enum Then {
    /// This many bytes from the chip
    Answer(usize),
    #[cfg(feature = "flash-write")]
    Nothing,
    #[cfg(feature = "flash-write")]
    Address(u32),
    /// An address, and this many bytes for the chip
    #[cfg(feature = "flash-write")]
    Data(u32, usize),
}

/// The controller while it takes commands. The window cannot be read until this is dropped, so interrupts must be off.
/// As the stock firmware (`0x152F8`), which puts the registers back afterwards for the window (`0x155B0`).
struct Commands {
    ctrl: u32,
    cmd: u32,
    para: u32,
    ext: u32,
}

impl Commands {
    fn begin() -> Result<Commands, TimedOut> {
        wait_until(LIMIT, || R_SPIFC_CTRL.any(READY))?;
        Ok(Commands {
            ctrl: R_SPIFC_CTRL.read(),
            cmd: R_SPIFC_CMD.read(),
            para: R_SPIFC_PARA.read(),
            ext: R_SPIFC_EXT_CTRL.read(),
        })
    }
    /// Starts one command.
    fn send(&mut self, command: u8, then: Then) -> Result<(), TimedOut> {
        wait_until(LIMIT, || R_SPIFC_CTRL.any(READY))?;
        // Address, bytes out, bytes in, bits 14 to 12 of `R_SPIFC_PARA`, bit 9 of `R_SPIFC_CMD`
        let (address, tx, rx, para, alone) = match then {
            Then::Answer(n) => (0, 0, n, NO_ADDRESS | NO_ENHANCE, 0),
            #[cfg(feature = "flash-write")]
            Then::Nothing => (0, 0, 0, self.para & (NO_ADDRESS | NO_DATA | NO_ENHANCE), ALONE),
            #[cfg(feature = "flash-write")]
            Then::Address(a) => (a, 0, 0, NO_DATA, 0),
            #[cfg(feature = "flash-write")]
            Then::Data(a, n) => (a, n, 0, NO_ENHANCE, 0),
        };
        R_SPIFC_CTRL.write(self.ctrl | DONE);
        R_SPIFC_ADDRL.write(address & 0xFFFF);
        R_SPIFC_ADDRH.write(address >> 16);
        R_SPIFC_EXT_CTRL.write(self.ext & !0xFF00 | 1);
        R_SPIFC_TX_BC.write(tx as u32);
        R_SPIFC_RX_BC.write(rx as u32);
        R_SPIFC_PARA.write(self.para & !(0xFFF | NO_ADDRESS | NO_DATA | NO_ENHANCE) | para);
        R_SPIFC_CTRL.write(self.ctrl & !(WIRES | OUT | DONE) | BY_COMMAND);
        // Starts it. Bits 8, 9 and 13: other kinds of commands
        R_SPIFC_CMD.write(self.cmd & !0x23FF | alone | command as u32);
        Ok(())
    }
    fn ask<const WORDS: usize>(&mut self, command: u8) -> Result<[u32; WORDS], TimedOut> {
        self.send(command, Then::Answer(4 * WORDS))?;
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
impl Drop for Commands {
    fn drop(&mut self) {
        // After a command without an answer the controller may still be sending it
        let _ = wait_until(LIMIT, || R_SPIFC_CTRL.any(READY));
        R_SPIFC_CTRL.write(self.ctrl);
        R_SPIFC_PARA.write(self.para);
        R_SPIFC_TX_BC.write(0);
        R_SPIFC_RX_BC.write(0x20);
        R_SPIFC_EXT_CTRL.write(self.ext);
        R_SPIFC_CMD.write(self.cmd);
    }
}
