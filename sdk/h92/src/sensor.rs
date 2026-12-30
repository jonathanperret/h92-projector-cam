//! The image sensor's part that is known: how to make it answer on `h.i2c` (`camera/board.md`, Image sensor).
use gpcv2247f::i2c::{I2c, I2cError};
use gpcv2247f::regs::csi::R_CSI_TG_CTRL1;
use gpcv2247f::regs::system::{R_SYSTEM_CTRL, R_SYSTEM_MIPI_CTRL};
use gpcv2247f::time::{sleep, Micros};

/// Its address on the bus, 7 bits.
pub const ADDRESS: u8 = 0x40;

/// Whether it answers.
pub fn is_awake(i2c: &mut I2c) -> bool {
    use embedded_hal::i2c::I2c;
    i2c.write(ADDRESS, &[]).is_ok()
}

/// Gives it its clock and switches the image processor's input on, for 20 ms. It answers from then on, until the camera
/// is switched off.
pub fn awaken(i2c: &mut I2c) -> Result<(), I2cError> {
    use embedded_hal::i2c::I2c;
    let old = [R_SYSTEM_CTRL, R_CSI_TG_CTRL1, R_SYSTEM_MIPI_CTRL].map(|r| (r, r.read()));
    R_SYSTEM_CTRL.set(0x2900);
    R_CSI_TG_CTRL1.set(0x4800);
    // The bits above belong to the USB
    R_SYSTEM_MIPI_CTRL.modify(|v| v & !0x1F | 0x19);
    sleep(Micros::from_millis(20));
    let answer = i2c.write(ADDRESS, &[]);
    for (register, value) in old {
        register.write(value);
    }
    answer
}
