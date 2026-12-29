//! Blocks of later stages that the boot waits for. Only what ends the wait is here: they say "done" and do nothing.
use crate::log::Model;

/// 0xC0240000: image conversion, 320x240 (read in the firmware, 0x137A0 to 0x13AB8).
/// +0x10 bit 9 interrupt enable, +0x14 bit 0 start, reads 1 while busy, +0x18 bit 0 done (write 1 to clear), IRQ 64.
/// +0 source, +4 destination, +8 width, +0xC height; the pictures are 16 bits per pixel, RGB565 (seen in the
/// emulator: the source of each conversion is a complete screen). The last stage before the display.
/// GUESS: it is over at once. NOT DONE: no image is written to the destination.
#[derive(Default)]
pub struct ImageConverter {
    ctrl: u32,
    done: bool,
    pub runs: u32,
    source: u32,
    size: (u32, u32),
    /// A conversion has started, for the bus to collect: source, width and height
    pub started: Option<(u32, u32, u32)>,
}

impl ImageConverter {
    pub fn read(&self, o: u32) -> Option<(u32, Model)> {
        match o {
            0x14 => Some((0, Model::Guess)),
            0x18 => Some((self.done as u32, Model::Guess)),
            _ => None,
        }
    }
    pub fn write(&mut self, o: u32, v: u32) -> Model {
        match o {
            0 => self.source = v,
            8 => self.size.0 = v,
            0xc => self.size.1 = v,
            0x10 => self.ctrl = v,
            0x14 if v & 1 != 0 => {
                self.done = true;
                self.runs += 1;
                self.started = Some((self.source, self.size.0, self.size.1));
                return Model::Guess;
            }
            0x18 if v & 1 != 0 => {
                self.done = false;
                return Model::Modelled;
            }
            _ => {}
        }
        Model::Unmodelled
    }
    pub fn pending(&self) -> bool {
        self.done && self.ctrl & 1 << 9 != 0
    }
}

/// 0xD0400000 and 0xD0700000: two copies of one block, the picture or video codec (inferred).
/// +0x23DC bit 4: a reset; the firmware writes it and waits for it to fall (read, 0x56154).
/// GUESS: it falls at once.
pub fn codec_read(o: u32, old: u32) -> Option<(u32, Model)> {
    (o == 0x23dc).then_some((old & !0x10, Model::Guess))
}
