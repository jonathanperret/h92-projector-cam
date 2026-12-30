//! The serial port, output only, polled (`soc/uart.md`).
use crate::regs::uart::*;
use crate::{clock, peripherals};
use core::fmt;

const FULL: u32 = 1 << 5;

pub struct Uart(#[allow(dead_code)] peripherals::Uart1);

impl Uart {
    /// 8 bits, no parity.
    pub fn new(token: peripherals::Uart1, baud: u32) -> Uart {
        CTRL.write(0);
        BAUD_RATE.write(clock::cpu_hz() / baud);
        CTRL.write(0x1060);
        Uart(token)
    }
    pub fn write_byte(&mut self, b: u8) {
        // A limit, in case the port does not run: a message must never stop the program
        for _ in 0..100_000 {
            if !STATUS.any(FULL) {
                break;
            }
        }
        DATA.write(b as u32);
    }
}
impl fmt::Write for Uart {
    fn write_str(&mut self, s: &str) -> fmt::Result {
        for b in s.bytes() {
            if b == b'\n' {
                self.write_byte(b'\r');
            }
            self.write_byte(b);
        }
        Ok(())
    }
}
