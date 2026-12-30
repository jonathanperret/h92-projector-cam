//! I2C, 0xC00B0000: the bus of the image sensor. The names are the maker's for related chips; +0x20 to +0x28 are not
//! among them. The same facts are in docs/hardware/soc/i2c.md.
//! Read in the stock firmware's driver, 0x1BB6C to 0x1C750, and its interrupt handler, 0x1C3BC.
//!
//! +0x00 R_I2C_ICCR: bit 7 transmitter, bit 5 interrupt enable, bit 4 a byte is done, bit 6 a queued
//!    transfer is done (write 1 to clear); IRQ 0x28
//! +0x04 R_I2C_ICSR: 0xD0 to write, 0x90 to read, with bit 5 to start; bit 5 reads 1 while busy, bit 0 no answer
//! +0x0C R_I2C_IDSR: the byte sent or received
//! +0x18 R_I2C_MISC: bit 7 queued mode; +0x20 the device's address; +0x24 bytes for the queue;
//!    +0x28 bit 0 empties the queue
//!
//! The sensor. The stock firmware writes the settings at 0xB1E24 to device 0x80, pairs of a register and a value. It
//! reads
//! each back, but does nothing with the answer: no identification number is checked. It is a JX-H63P of SOI (Silicon
//! Optronics), 1280x720: registers 0x09 to 0x0B read 0x01, 0x08, 0x48 on the camera (seen), the last two its number in
//! the driver of OpenIPC. It answers only once its clock and the image
//! processor's input have been on together, then also with both off (seen).
//! The other registers start at 0 here (GUESS).
//!
//! GUESS: transfers take no time.
use crate::log::Model;

const START: u32 = 1 << 5;
const NO_ANSWER: u32 = 1 << 0;
const BYTE_DONE: u32 = 1 << 4;
const QUEUE_DONE: u32 = 1 << 6;
const ENABLE: u32 = 1 << 5;
const QUEUED: u32 = 1 << 7;

/// Address of the sensor, with the read bit 0
const SENSOR: u32 = 0x80;

/// What awakens the sensor, as the stock firmware sets it (0x50634, 0x18F48, 0x18F74): the image processor's input in
/// R_SYSTEM_MIPI_CTRL, the sensor's clock in R_SYSTEM_CTRL and R_CSI_TG_CTRL1. Seen on the camera with exactly these
/// bits; which of them count is not known.
pub const WAKE: [(u32, u32); 3] = [
    (0xd000_0008, 0x19),
    (0xd000_000c, 0x2900),
    (0xd050_0244, 0x4800),
];

pub struct I2c {
    ctrl: u32,
    status: u32,
    data: u32,
    mode: u32,
    device: u32,
    queue: Vec<u8>,
    /// Bytes of the transfer in progress
    count: u32,
    pub sensor: Sensor,
}

pub struct Sensor {
    /// Whether it answers: `wake` has seen its clock and the image processor's input on together
    pub awake: bool,
    pub regs: [u8; 256],
    register: u8,
}

impl Default for I2c {
    fn default() -> Self {
        I2c {
            ctrl: 0,
            status: 0,
            data: 0,
            mode: 0,
            device: 0,
            queue: Vec::new(),
            count: 0,
            sensor: Sensor {
                awake: false,
                regs: std::array::from_fn(|r| match r {
                    0x09 => 0x01,
                    0x0a => 0x08,
                    0x0b => 0x48,
                    _ => 0,
                }),
                register: 0,
            },
        }
    }
}

impl I2c {
    /// The registers of `WAKE` have changed: `on` when they all have their bits.
    pub fn wake(&mut self, on: bool) {
        self.sensor.awake |= on;
    }

    pub fn read(&self, o: u32) -> Option<(u32, Model)> {
        let v = match o {
            0x00 => self.ctrl,
            0x04 => self.status,
            0x0c => self.data,
            0x18 => self.mode,
            0x20 => self.device,
            _ => return None,
        };
        Some((v, Model::Modelled))
    }

    pub fn write(&mut self, o: u32, v: u32) -> Model {
        match o {
            0x00 => {
                let next_byte = v & BYTE_DONE != 0 && self.count > 0;
                // The driver clears "byte done" by writing 1; the next byte is done at once
                self.ctrl = v & !(QUEUE_DONE | BYTE_DONE) | self.ctrl & !v & QUEUE_DONE;
                if next_byte {
                    self.byte();
                }
            }
            0x04 => {
                self.status = v & !(START | NO_ANSWER);
                self.count = 0;
                if v & START != 0 && self.mode & QUEUED != 0 {
                    self.run_queue();
                } else if v & START != 0 {
                    self.status |= START;
                    self.device = self.data;
                    self.byte();
                }
            }
            0x0c => self.data = v,
            0x18 => self.mode = v,
            0x20 => self.device = v,
            0x24 => self.queue.push(v as u8),
            0x28 if v & 1 != 0 => self.queue.clear(),
            _ => return Model::Unmodelled,
        }
        Model::Modelled
    }

    fn answers(&self) -> bool {
        self.device & 0xfe == SENSOR && self.sensor.awake
    }

    /// One byte without the queue: the address, a register's number, then values.
    fn byte(&mut self) {
        self.ctrl |= BYTE_DONE;
        if !self.answers() {
            self.status |= NO_ANSWER;
            return;
        }
        let s = &mut self.sensor;
        match (self.count, self.device & 1) {
            (0, _) => {}
            (_, 1) => {
                self.data = s.regs[s.register as usize] as u32;
                s.register = s.register.wrapping_add(1);
            }
            (1, _) => s.register = self.data as u8,
            _ => {
                s.regs[s.register as usize] = self.data as u8;
                s.register = s.register.wrapping_add(1);
            }
        }
        self.count += 1;
    }

    fn run_queue(&mut self) {
        let answers = self.answers();
        for p in std::mem::take(&mut self.queue).as_chunks().0 {
            let [register, value] = *p;
            if answers {
                self.sensor.regs[register as usize] = value;
            }
        }
        if !answers {
            self.status |= NO_ANSWER;
        }
        self.ctrl |= QUEUE_DONE;
    }

    pub fn pending(&self) -> bool {
        self.ctrl & ENABLE != 0 && self.ctrl & QUEUE_DONE != 0
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// As the driver does it, 0x1BD9C and 0x1C458
    #[test]
    fn queue_then_read_back() {
        let mut i = I2c::default();
        i.wake(true);
        for (o, v) in [(0x18, 0x81), (0x20, 0x80), (0, 0xa2), (0x28, 1)] {
            i.write(o, v);
        }
        for v in [0x12, 0x40, 0x48, 0x85] {
            i.write(0x24, v);
        }
        i.write(4, 0xf0);
        assert!(i.pending());
        assert_eq!(i.read(4).unwrap().0 & (START | NO_ANSWER), 0);
        i.write(0, 0xe2);
        assert!(!i.pending());

        i.write(0x18, 1);
        i.write(0x0c, 0x80);
        i.write(4, 0xf0);
        i.write(0x0c, 0x48);
        i.write(0, 0x92);
        i.write(4, 0xd0);
        i.write(0x0c, 0x81);
        i.write(4, 0xb0);
        assert_eq!(i.read(0).unwrap().0 & BYTE_DONE, BYTE_DONE);
        i.write(0, 0x12);
        assert_eq!(i.read(0x0c).unwrap().0, 0x85);
    }
}
