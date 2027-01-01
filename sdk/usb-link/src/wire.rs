//! The link: what our own programs on the computer ask of the camera (`tools/usb_link.py`), by control requests to an
//! interface of its own. It needs no driver, and no endpoint but 0.
//!
//! The interface has the class `0xFF`, subclass `0x92`, protocol [`VERSION`]: a program finds its number by these, as it
//! may change with the other functions. A request is of the type *vendor*, for the *interface*: `bmRequestType` `0xC1`
//! to the computer and `0x41` from it, `wIndex` the number of the interface.
//!
//! | `bRequest` | Way | `wValue` | Data |
//! |---|---|---|---|
//! | `0x00` | in | 0 | `H92`, [`VERSION`], then the most that a request can bring, 2 bytes: 4096 |
//! | `0x01` | in | 0 | What was printed since the last time, up to the length asked for; none if there is nothing |
//! | `0x02` | out | 0 | Text for the app (`h.usb.read`) |
//! | `0x03` | out | Where to go, 0.1 s later: 1 the loader; 2 the BootROM's USB mode; 3 a restart; 4 off | None. An app does not know 3 and 4, the rescue program not 1 |
//! | `0x10` | in | 0 | The loader: why the last request was refused ([`Trouble`](crate::load::Trouble)), 0, 0, 0; the largest image that there is room for; the size of the one that has begun |
//! | `0x11` | out | 0 | Size: a new image begins, all zeros |
//! | `0x12` | out | Place / 256 | A part of the image |
//! | `0x13` | out | 0: at once; or after so many seconds without a request | Entry point, CRC-32 of the image, 4 bytes each. The image goes to address 0 and starts |
//! | `0x14` | out | 0 | An address, 4 bytes, for `0x15` |
//! | `0x15` | in | Distance from there / 256 | What the memory or the registers hold, read as words |
//! | `0x16` | out | 0 | An address, then words to write there. Not to the flash, nor to its controller |
//! | `0x20` to `0x2F` | | | An app: the picture of the screen, presses of buttons (`../../h92/src/remote/mod.rs`) |
//! | `0x30` to `0x3F` | | | An app: pictures to show, and the lamp: the same |
//! | `0x40` to `0x4F` | | | An app: the clock: the same |
//! | `0x50` to `0x54` | | | The rescue program only: what changes the flash, and the stock firmware's disk (`../../rescue/src/lib.rs`) |
//! | `0x80` to `0xFF` | | | For apps |
//!
//! Numbers of more than one byte have their low byte first. An answer can have up to 65535 bytes, a request 4096. A
//! request that is refused, or that nobody knows, ends in a stall.
//!
//! This file is the framing only.
use usb_device::control::{Recipient, Request, RequestType};

/// Changes when a request does what it did not do before
pub const VERSION: u8 = 1;
/// Class, subclass and protocol of the interface
pub const CLASS: [u8; 3] = [0xFF, 0x92, VERSION];

pub const HELLO: u8 = 0x00;
pub const PRINTED: u8 = 0x01;
pub const TEXT: u8 = 0x02;
pub const LEAVE: u8 = 0x03;
pub const IMAGE: u8 = 0x10;
pub const BEGIN: u8 = 0x11;
pub const PUT: u8 = 0x12;
pub const START: u8 = 0x13;
pub const ADDRESS: u8 = 0x14;
pub const READ: u8 = 0x15;
pub const WRITE: u8 = 0x16;
/// Places and distances in `wValue` are multiples of it
pub const UNIT: usize = 256;

/// The answer to [`HELLO`]. `largest`: the most that a request can bring
pub const fn hello(largest: u16) -> [u8; 6] {
    let [low, high] = largest.to_le_bytes();
    [b'H', b'9', b'2', VERSION, low, high]
}
/// Whether a request is one of the link, whose interface has this number
pub fn is_for(r: &Request, interface: u8) -> bool {
    (r.request_type, r.recipient) == (RequestType::Vendor, Recipient::Interface) && r.index == interface as u16
}

/// Where to go from the program that runs
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Leave {
    Loader,
    DownloadMode,
    Restart,
    Off,
}
impl Leave {
    /// By the `wValue` of [`LEAVE`]
    pub const fn of(value: u16) -> Option<Leave> {
        match value {
            1 => Some(Leave::Loader),
            2 => Some(Leave::DownloadMode),
            3 => Some(Leave::Restart),
            4 => Some(Leave::Off),
            _ => None,
        }
    }
}
