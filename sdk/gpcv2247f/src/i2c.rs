//! I2C, byte by byte, as [`embedded_hal::i2c::I2c`] (`soc/i2c.md`).
//!
//! **Between a write and a read there is a stop and a start**, as in the stock firmware, and not a repeated start.
use crate::regs::i2c::*;
use crate::time::{wait_until, Micros};
use crate::{clock, peripherals, TimedOut};
use embedded_hal::i2c::{Error, ErrorKind, ErrorType, NoAcknowledgeSource, Operation, SevenBitAddress};

/// Of `R_I2C_ICCR`
const BYTE_DONE: u32 = 1 << 4;
const ACKNOWLEDGE: u32 = 1 << 7;
/// Of `R_I2C_ICSR`, with the block on
const SEND: u32 = 0xD0;
const RECEIVE: u32 = 0x90;
const BUSY: u32 = 1 << 5;
const NOT_ACKNOWLEDGED: u32 = 1 << 0;
/// Of `R_I2C_MISC`: the pins belong to the I2C, and its queue is off
const PINS: u32 = 1 << 0;

/// A byte takes 0.09 ms at 100 kHz.
const LIMIT: Micros = Micros(10_000);
/// The stock firmware too gives the acknowledge time to show after the byte is done
const ACKNOWLEDGE_LIMIT: Micros = Micros(500);

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum I2cError {
    /// The bus stays busy, or a byte does not end
    TimedOut,
    /// Nobody answers at this address, or a byte was refused
    NoAcknowledge(NoAcknowledgeSource),
}
impl From<TimedOut> for I2cError {
    fn from(_: TimedOut) -> I2cError {
        I2cError::TimedOut
    }
}
impl Error for I2cError {
    fn kind(&self) -> ErrorKind {
        match self {
            I2cError::TimedOut => ErrorKind::Bus,
            I2cError::NoAcknowledge(source) => ErrorKind::NoAcknowledge(*source),
        }
    }
}

/// The clock setting for a rate, as the stock firmware computes it.
const fn divider(cpu_hz: u32, khz: u32) -> u32 {
    let d = cpu_hz / (if khz == 0 { 1 } else { khz } * 2000);
    match d {
        0 => 0,
        1..=0x1000 => d - 1,
        _ => 0xFFF,
    }
}

pub struct I2c {
    divider: u32,
    ready: bool,
}

impl I2c {
    /// At 100 kHz. Touches nothing before the first transfer.
    pub fn new(_: peripherals::I2c) -> I2c {
        I2c {
            divider: divider(144_000_000, 100),
            ready: false,
        }
    }
    /// From 18 kHz at 144 MHz.
    pub fn set_rate(&mut self, khz: u32) {
        self.divider = divider(clock::cpu_hz(), khz);
    }

    fn control(&self, bits: u32) {
        R_I2C_ICCR.write(self.divider >> 8 | bits);
    }
    /// Sends the address.
    fn start(&mut self, address: u8, mode: u32) -> Result<(), I2cError> {
        if !self.ready {
            // The stock firmware leaves the queue on, perhaps with a transfer under way
            let _ = R_I2C_ICSR.wait_clear(BUSY, LIMIT);
            R_I2C_MISC.write(PINS);
            R_I2C_ICCR.write(0);
            R_I2C_IDEBCLK.write(0x10);
            self.ready = true;
        }
        R_I2C_ICSR.wait_clear(BUSY, LIMIT)?;
        R_I2C_TXCLKLSB.write(self.divider & 0xFF);
        self.control(if mode == RECEIVE { ACKNOWLEDGE } else { 0 });
        R_I2C_ICSR.write(mode);
        R_I2C_IDSR.write((address as u32) << 1 | (mode == RECEIVE) as u32);
        R_I2C_ICSR.set(BUSY);
        R_I2C_ICCR.wait_set(BYTE_DONE, LIMIT)?;
        self.acknowledged(NoAcknowledgeSource::Address)
    }
    fn acknowledged(&self, source: NoAcknowledgeSource) -> Result<(), I2cError> {
        wait_until(ACKNOWLEDGE_LIMIT, || !R_I2C_ICSR.any(NOT_ACKNOWLEDGED)).map_err(|_| I2cError::NoAcknowledge(source))
    }
    fn send(&mut self, byte: u8) -> Result<(), I2cError> {
        R_I2C_IDSR.write(byte as u32);
        self.control(BYTE_DONE);
        R_I2C_ICCR.wait_set(BYTE_DONE, LIMIT)?;
        self.acknowledged(NoAcknowledgeSource::Data)
    }
    /// The last byte before a stop is not acknowledged: the device then lets the bus go.
    fn receive(&mut self, last: bool) -> Result<u8, I2cError> {
        self.control(BYTE_DONE | if last { 0 } else { ACKNOWLEDGE });
        R_I2C_ICCR.wait_set(BYTE_DONE, LIMIT)?;
        Ok(R_I2C_IDSR.read() as u8)
    }
    fn stop(&mut self, mode: u32) -> Result<(), I2cError> {
        R_I2C_ICSR.write(mode);
        Ok(R_I2C_ICSR.wait_clear(BUSY, LIMIT)?)
    }

    /// Operations of one direction, from start to stop.
    fn run(&mut self, address: u8, operations: &mut [Operation<'_>], mode: u32) -> Result<(), I2cError> {
        let mut left: usize = operations.iter().map(length).sum();
        let transfer = || {
            self.start(address, mode)?;
            for operation in operations {
                match operation {
                    Operation::Write(bytes) => bytes.iter().try_for_each(|b| self.send(*b))?,
                    Operation::Read(bytes) => {
                        for b in bytes.iter_mut() {
                            left -= 1;
                            *b = self.receive(left == 0)?;
                        }
                    }
                }
            }
            Ok(())
        };
        let done = transfer();
        // After an error too, and the first error counts
        done.and(self.stop(mode))
    }
}

fn length(operation: &Operation<'_>) -> usize {
    match operation {
        Operation::Write(bytes) => bytes.len(),
        Operation::Read(bytes) => bytes.len(),
    }
}
fn mode(operation: &Operation<'_>) -> u32 {
    match operation {
        Operation::Write(_) => SEND,
        Operation::Read(_) => RECEIVE,
    }
}

impl ErrorType for I2c {
    type Error = I2cError;
}
impl embedded_hal::i2c::I2c<SevenBitAddress> for I2c {
    fn transaction(&mut self, address: u8, operations: &mut [Operation<'_>]) -> Result<(), I2cError> {
        operations
            .chunk_by_mut(|a, b| mode(a) == mode(b))
            .try_for_each(|same| self.run(address, same, mode(&same[0])))
    }
}

#[cfg(test)]
mod tests {
    #[test]
    fn known_rates() {
        assert_eq!(super::divider(144_000_000, 100), 0x2CF);
        assert_eq!(super::divider(144_000_000, 1), 0xFFF);
        assert_eq!(super::divider(144_000_000, 0), 0xFFF);
        assert_eq!(super::divider(144_000_000, 100_000), 0);
    }
}
