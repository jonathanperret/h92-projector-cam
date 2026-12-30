//! What the user chooses, and the text file that keeps it: `SYSTEM/H92.CFG`, a line `name=value` for each choice.
use crate::text::Texts;
use alloc::format;
use alloc::string::{String, ToString};

pub const FILE: &str = "SYSTEM/H92.CFG";
pub const VOLUME_MAX: u8 = 10;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Item {
    Volume,
    PhotoSize,
    VideoSize,
    /// Length of the pieces of a recording that replaces the oldest ones
    Loop,
    ScreenOff,
    AutoOff,
    Language,
}

/// Name in the file, its values there, and which of them is the first.
struct Choice {
    name: &'static str,
    values: &'static [&'static str],
    default: u8,
}

/// In the order of [`Item`]. The values and defaults are the stock firmware's, but for the volume's default.
const CHOICES: [Choice; Item::ALL.len()] = [
    Choice {
        name: "volume",
        values: &["0", "1", "2", "3", "4", "5", "6", "7", "8", "9", "10"],
        default: 5,
    },
    Choice {
        name: "photo",
        values: &["1M", "3M", "5M", "8M", "10M", "12M", "20M", "40M", "48M"],
        default: 0,
    },
    Choice {
        name: "video",
        values: &["720P", "1080P"],
        default: 0,
    },
    Choice {
        name: "loop",
        values: &["0", "3", "5", "10"],
        default: 0,
    },
    Choice {
        name: "screen-off",
        values: &["0", "1", "2", "3"],
        default: 3,
    },
    Choice {
        name: "auto-off",
        values: &["0", "1", "3", "5"],
        default: 3,
    },
    Choice {
        name: "language",
        values: &["en", "fr"],
        default: 0,
    },
];

impl Item {
    pub const ALL: [Item; 7] = [
        Item::Volume,
        Item::PhotoSize,
        Item::VideoSize,
        Item::Loop,
        Item::ScreenOff,
        Item::AutoOff,
        Item::Language,
    ];
    fn choice(self) -> &'static Choice {
        &CHOICES[self as usize]
    }
    pub fn count(self) -> u8 {
        self.choice().values.len() as u8
    }
    /// A value as the screen shows it.
    pub fn label(self, value: u8, t: &Texts) -> String {
        let v = self.choice().values[value as usize];
        match self {
            Item::Loop if v == "0" => t.no.to_string(),
            Item::ScreenOff | Item::AutoOff if v == "0" => t.off.to_string(),
            Item::Loop | Item::ScreenOff | Item::AutoOff => format!("{v} min"),
            Item::Language => Texts::of(value).own_name.to_string(),
            _ => v.to_string(),
        }
    }
}

/// For each item the place of its value in the list.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Settings([u8; Item::ALL.len()]);

impl Default for Settings {
    fn default() -> Settings {
        Settings(core::array::from_fn(|i| CHOICES[i].default))
    }
}

impl Settings {
    pub fn get(&self, item: Item) -> u8 {
        self.0[item as usize]
    }
    pub fn set(&mut self, item: Item, value: u8) {
        self.0[item as usize] = value.min(item.count() - 1);
    }
    /// The value of an item that is a number of minutes; 0 is never.
    pub fn minutes(&self, item: Item) -> u64 {
        item.choice().values[self.get(item) as usize].parse().unwrap_or(0)
    }
    pub fn texts(&self) -> &'static Texts {
        Texts::of(self.get(Item::Language))
    }
    pub fn to_file(&self) -> String {
        let lines = CHOICES.iter().zip(self.0);
        lines
            .map(|(c, v)| format!("{}={}\r\n", c.name, c.values[v as usize]))
            .collect()
    }
    /// What the file says; the defaults for what it does not say, or says wrongly.
    pub fn from_file(content: &[u8]) -> Settings {
        let mut s = Settings::default();
        let text = core::str::from_utf8(content).unwrap_or("");
        for (name, value) in text.lines().filter_map(|l| l.split_once('=')) {
            if let Some(i) = CHOICES.iter().position(|c| c.name == name.trim()) {
                if let Some(v) = CHOICES[i].values.iter().position(|v| *v == value.trim()) {
                    s.0[i] = v as u8;
                }
            }
        }
        s
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn there_and_back() {
        let mut s = Settings::default();
        s.set(Item::Volume, 0);
        s.set(Item::PhotoSize, 8);
        s.set(Item::Language, 1);
        assert_eq!(Settings::from_file(s.to_file().as_bytes()), s);
        assert!(s.to_file().contains("photo=48M\r\n"));
    }
    #[test]
    fn a_damaged_file_gives_defaults() {
        let s = Settings::from_file(b"volume=99\nnonsense\nphoto = 5M\n=\nauto-off=");
        assert_eq!((s.get(Item::Volume), s.get(Item::PhotoSize)), (5, 2));
        assert_eq!(Settings::from_file(&[0xff, 0xfe]), Settings::default());
    }
    #[test]
    fn minutes() {
        let s = Settings::default();
        assert_eq!((s.minutes(Item::AutoOff), s.minutes(Item::Loop)), (5, 0));
    }
}
