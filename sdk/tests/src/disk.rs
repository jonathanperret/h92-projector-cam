//! What a computer does with a disk, over USB.
use crate::Camera;

const IN: u8 = 0x81;
const OUT: u8 = 2;

/// A SCSI command to a disk, with data to the computer (`Ok(length)`) or from it: the data, and whether it worked
pub fn command(c: &mut Camera, command: &[u8], data: Result<usize, &[u8]>) -> (Vec<u8>, bool) {
    let length = data.unwrap_or_else(|d| d.len());
    let mut w = b"USBC\x01\x02\x03\x04".to_vec();
    w.extend((length as u32).to_le_bytes());
    w.extend([(data.is_ok() as u8) << 7, 0, command.len() as u8]);
    w.extend(command);
    w.resize(31, 0);
    c.m.usb_out(OUT, &w, 1.0).unwrap();
    let got = match data {
        Ok(0) => vec![],
        Ok(n) => c.m.usb_in(IN, n, 2.0).unwrap(),
        Err(d) => c.m.usb_out(OUT, d, 2.0).unwrap(),
    };
    let status = c.m.usb_in(IN, 13, 2.0).unwrap();
    assert_eq!(status[..8], *b"USBS\x01\x02\x03\x04");
    let rest = u32::from_le_bytes(status[8..12].try_into().unwrap()) as usize;
    if data.is_ok() {
        assert_eq!(rest, length - got.len());
    }
    (got, status[12] == 0)
}
/// The command to read (`0x28`) or write (`0x2A`) `n` blocks
pub fn move_blocks(command: u8, block: u32, n: u16) -> Vec<u8> {
    let mut c = vec![command, 0];
    c.extend(block.to_be_bytes());
    c.push(0);
    c.extend(n.to_be_bytes());
    c.push(0);
    c
}
