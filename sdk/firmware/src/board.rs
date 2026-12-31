//! What the firmware needs from the camera. `main.rs` has the real one.
use alloc::boxed::Box;
use alloc::string::String;
use alloc::vec::Vec;
use h92::clock::DateTime;
use h92::keys::Event;
use h92::program::Icon;
use h92::screen::Frame;
use h92::Micros;

use crate::alarm::Watch;
use crate::photo::{Effect, Size};
use versions::Flash;

pub trait Board {
    /// Time since the start
    fn now(&self) -> Micros;
    /// What the keys did since the last call
    fn key(&mut self) -> Option<Event>;
    /// The battery as the converter gives it (`docs/hardware/camera/keys.md`)
    fn battery(&self) -> u16;
    fn cable(&self) -> Cable;
    /// The picture to draw on. It keeps what was drawn before.
    fn frame(&mut self) -> &mut Frame;
    /// Sends the picture.
    fn show(&mut self);
    fn set_light(&mut self, on: bool);
    fn set_projector(&mut self, on: bool);
    fn projector(&self) -> bool;
    /// Starts a note, and does not wait for its end.
    fn tone(&mut self, hz: u32, ms: u32);
    /// 0, silent, to 10
    fn set_volume(&mut self, volume: u8);
    fn files(&mut self) -> &mut dyn Files;
    fn lens(&mut self) -> &mut dyn Lens;
    fn recorder(&mut self) -> &mut dyn Recorder;
    fn speaker(&mut self) -> &mut dyn Speaker;
    fn flash(&mut self) -> &mut dyn Flash;
    /// Starts an app in the place of this firmware, which starts again when the app ends: [`Board::returned`] is then
    /// `state`. Comes back from here only if the app cannot start.
    fn start_app(&mut self, path: &str, state: u32);
    fn returned(&self) -> Option<u32>;
    /// `None` if the clock does not know it
    fn date(&mut self) -> Option<DateTime>;
    /// Whether the clock has taken it
    fn set_date(&mut self, date: DateTime) -> bool;
    /// Arms the alarm that switches the camera on, in the place of the one before, or none. It stays over a power-off.
    fn arm(&mut self, at: Option<DateTime>);
    /// What is armed, over or not
    fn armed(&mut self) -> Option<DateTime>;
    /// Starts the rescue program that the flash holds, or if it is damaged the USB mode of the chip's BootROM: with either a computer can
    /// repair the flash. Does not return.
    fn repair(&mut self);
    /// Shows the card to a computer as a disk, until the computer ejects it or a key is pressed: returns only then. False
    /// if USB cannot do it now. The alarm clock rings meanwhile, at this volume, and leaves the disk to the computer.
    fn lend_card(&mut self, alarm: Watch, volume: u8) -> bool;
}

/// What is in the USB socket.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Cable {
    None,
    /// A charger or a computer: nothing depends on which
    In,
}

/// The image sensor, and photos on the screen. `zoom` is a place in [`Size::zooms`], of the size it was opened with.
pub trait Lens {
    /// Switches the sensor on, in 0.2 s; whether that works.
    fn open(&mut self, size: Size) -> bool;
    fn close(&mut self);
    /// Waits for the next live picture, and puts it in [`Board::frame`]. False if none comes.
    fn live(&mut self, zoom: usize, effect: Effect) -> bool;
    /// Takes a photo: a JPEG file.
    fn shoot(&mut self, zoom: usize, effect: Effect) -> Option<Vec<u8>>;
    /// Puts a JPEG file in [`Board::frame`], as large as fits, on black. False if it cannot be read.
    fn view(&mut self, file: &[u8]) -> bool;
}

/// Films with sound, from the open [`Lens`] to the card, in its size.
pub trait Recorder {
    /// Makes the file: [`FileError::Exists`] if there is one of this name.
    fn start(&mut self, path: &str) -> Result<(), FileError>;
    /// Waits for the next picture and keeps it, with the sound until now. Call it again and again. Gives the length of
    /// the film in milliseconds.
    fn roll(&mut self) -> Result<u32, FileError>;
    /// Ends the file. It can be played even if [`Recorder::roll`] has failed, unless the card is gone.
    fn stop(&mut self) -> Result<(), FileError>;
}

/// Sound that is handed over as it goes: that of a video, or music.
pub trait Speaker {
    /// `rate`: samples a second. Room for half a second of them or so.
    fn open(&mut self, rate: u32);
    /// How many samples [`Speaker::write`] would take; 0 if it is not open.
    fn room(&self) -> usize;
    fn write(&mut self, samples: &[i16]);
    /// Samples that are still to be heard. Where there are none, there is silence.
    fn waiting(&self) -> usize;
    /// Silent at once.
    fn close(&mut self);
}

/// An open file.
pub trait Reading {
    fn size(&self) -> u64;
    /// Fills `to` from this place on, or fails.
    fn read_at(&mut self, at: u64, to: &mut [u8]) -> Result<(), FileError>;
}

/// The memory card. Paths are like `SYSTEM/H92.CFG`.
pub trait Files {
    fn read(&mut self, path: &str) -> Result<Vec<u8>, FileError>;
    /// For a file that is read in parts.
    fn open(&mut self, path: &str) -> Result<Box<dyn Reading>, FileError>;
    /// Makes the file, or replaces it.
    fn write(&mut self, path: &str, content: &[u8]) -> Result<(), FileError>;
    /// Makes a new file, or none if that fails: [`FileError::Exists`] if there is one of this name.
    fn add(&mut self, path: &str, content: &[u8]) -> Result<(), FileError>;
    fn delete(&mut self, path: &str) -> Result<(), FileError>;
    /// Free bytes. The first call for a card can take seconds.
    fn free(&mut self) -> Result<u64, FileError>;
    /// The names of the files in a folder, hidden ones left out.
    fn list(&mut self, folder: &str) -> Result<Vec<String>, FileError>;
    /// Makes the card empty: all that it holds is lost.
    fn format(&mut self) -> Result<(), FileError>;
    /// Whether there is a card. Looks for a new one if there was none.
    fn present(&mut self) -> bool;
    fn apps(&mut self) -> Result<Vec<AppFile>, FileError>;
}

/// An app on the card.
#[derive(Clone, Debug)]
pub struct AppFile {
    pub path: String,
    pub title: String,
    pub icon: Option<Icon>,
    /// False for a file that this camera cannot start
    pub works: bool,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum FileError {
    NoCard,
    NotFound,
    Exists,
    Full,
    Failed,
}
