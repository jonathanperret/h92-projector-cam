//! What the firmware needs from the camera. `main.rs` has the real one.
//!
//! A part whose driver does not exist yet says so with its answer (no date): the screens are made for that case anyway.
use alloc::string::String;
use alloc::vec::Vec;
use h92::keys::Event;
use h92::program::Icon;
use h92::screen::Frame;
use h92::Micros;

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
    /// Starts an app in the place of this firmware, which starts again when the app ends: [`Board::returned`] is then
    /// `state`. Comes back from here only if the app cannot start.
    fn start_app(&mut self, path: &str, state: u32);
    fn returned(&self) -> Option<u32>;
    /// `None` while the clock is not set
    fn date(&self) -> Option<Date>;
}

/// What is in the USB socket.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Cable {
    None,
    Charger,
    Computer,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Date {
    pub year: u16,
    pub month: u8,
    pub day: u8,
    pub hour: u8,
    pub minute: u8,
    pub second: u8,
}

/// The memory card. Paths are like `SYSTEM/H92.CFG`.
pub trait Files {
    fn read(&mut self, path: &str) -> Result<Vec<u8>, FileError>;
    /// Makes the file, or replaces it.
    fn write(&mut self, path: &str, content: &[u8]) -> Result<(), FileError>;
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
    Full,
    Failed,
}
