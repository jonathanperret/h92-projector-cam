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
//! | `0x03` | out | 1: for the loader; 2: for the BootROM's download mode | None. The app is left 0.1 s later |
//! | `0x10` to `0x1F` | | | Kept for the loader |
//! | `0x20` to `0x2F` | | | Kept for tests: the picture of the screen, presses of keys |
//! | `0x30` to `0x3F` | | | Kept for pictures to show |
//! | `0x40` to `0x4F` | | | Kept for the clock |
//! | `0x80` to `0xFF` | | | For apps |
//!
//! Numbers of more than one byte have their low byte first. An answer can have up to 65535 bytes, a request 4096. A
//! request that is refused, or that nobody knows, ends in a stall.
//!
//! This file is the framing only. It needs no heap and no interrupt, for programs that have neither; what an app does with
//! the requests is in the module above.
use usb_device::control::{Recipient, Request, RequestType};

/// Changes when a request does what it did not do before
pub const VERSION: u8 = 1;
/// Class, subclass and protocol of the interface
pub const CLASS: [u8; 3] = [0xFF, 0x92, VERSION];

pub const HELLO: u8 = 0x00;
pub const PRINTED: u8 = 0x01;
pub const TEXT: u8 = 0x02;
pub const LEAVE: u8 = 0x03;

/// The answer to [`HELLO`]. `largest`: the most that a request can bring
pub const fn hello(largest: u16) -> [u8; 6] {
    let [low, high] = largest.to_le_bytes();
    [b'H', b'9', b'2', VERSION, low, high]
}
/// Whether a request is one of the link, whose interface has this number
pub fn is_for(r: &Request, interface: u8) -> bool {
    (r.request_type, r.recipient) == (RequestType::Vendor, Recipient::Interface) && r.index == interface as u16
}

/// Where to go from the app
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Leave {
    Loader,
    DownloadMode,
}
impl Leave {
    /// By the `wValue` of [`LEAVE`]
    pub const fn of(value: u16) -> Option<Leave> {
        match value {
            1 => Some(Leave::Loader),
            2 => Some(Leave::DownloadMode),
            _ => None,
        }
    }
}
