//! The image sensor's registers, over I2C, byte by byte (`soc/i2c.md`). Nothing else is on this bus that we know.
use gpcv2247f::reg::Reg;
use gpcv2247f::time::Micros;
use gpcv2247f::{peripherals, TimedOut};

// SAFETY: addresses of the hardware reference
const fn reg(offset: u32) -> Reg {
    unsafe { Reg::at(0xC00B_0000 + offset) }
}
const R_I2C_ICCR: Reg = reg(0x0);
const R_I2C_ICSR: Reg = reg(0x4);
const R_I2C_IDSR: Reg = reg(0xC);
const R_I2C_IDEBCLK: Reg = reg(0x10);
const R_I2C_TXCLKLSB: Reg = reg(0x14);
const R_I2C_MISC: Reg = reg(0x18);

/// 100 kHz at 144 MHz: bits 11:8 in `R_I2C_ICCR`, 7:0 in `R_I2C_TXCLKLSB`
const CLOCK: u32 = 0x2CF;
/// In `R_I2C_ICCR`: a byte is done; written 1, the next one goes
const BYTE_DONE: u32 = 1 << 4;
const QUEUE_DONE: u32 = 1 << 6;
/// In `R_I2C_ICSR`: written 1 a start, 0 a stop; read, a transfer is under way
const BUSY: u32 = 1 << 5;
const NO_ANSWER: u32 = 1;
const MASTER_SENDS: u32 = 0xD0;
const SENSOR: u32 = 0x80;
/// A byte takes 0.09 ms
const LIMIT: Micros = Micros(2_000);

pub struct Bus {
    _token: peripherals::I2c,
}

impl Bus {
    pub fn new(token: peripherals::I2c) -> Bus {
        Bus { _token: token }
    }
    /// Pins to the I2C, no queue, no interrupt, whatever was set before.
    pub fn set_up(&mut self) {
        // The stock firmware may have been in a transfer
        let _ = R_I2C_ICSR.wait_clear(BUSY, Micros(20_000));
        R_I2C_MISC.write(1);
        R_I2C_ICCR.write(QUEUE_DONE | CLOCK >> 8);
        R_I2C_IDEBCLK.write(0x10);
        R_I2C_TXCLKLSB.write(CLOCK & 0xFF);
    }
    /// Writes a register. `Ok(false)` when the sensor did not answer.
    pub fn write(&mut self, register: u8, value: u8) -> Result<bool, TimedOut> {
        R_I2C_ICCR.write(CLOCK >> 8);
        R_I2C_ICSR.write(MASTER_SENDS);
        R_I2C_IDSR.write(SENSOR);
        R_I2C_ICSR.set(BUSY);
        let sent = self.bytes(&[register, value]);
        R_I2C_ICSR.write(MASTER_SENDS);
        R_I2C_ICSR.wait_clear(BUSY, LIMIT)?;
        sent
    }
    /// Waits for the address to go, then sends the rest.
    fn bytes(&mut self, bytes: &[u8]) -> Result<bool, TimedOut> {
        for b in bytes {
            if !self.answered()? {
                return Ok(false);
            }
            R_I2C_IDSR.write(*b as u32);
            R_I2C_ICCR.write(BYTE_DONE | CLOCK >> 8);
        }
        self.answered()
    }
    fn answered(&self) -> Result<bool, TimedOut> {
        R_I2C_ICCR.wait_set(BYTE_DONE, LIMIT)?;
        // The stock firmware too gives the bit time to fall
        Ok(R_I2C_ICSR.wait_clear(NO_ANSWER, Micros(200)).is_ok())
    }
}
