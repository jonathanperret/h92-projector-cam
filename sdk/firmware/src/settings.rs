//! What the user chooses, and the text that keeps it, a line `name=value` for each choice, and one for the alarm clock:
//! [`crate::store`]. A version of the firmware passes over the names and values that it does not know.
use crate::alarm::Alarm;
use crate::text::Texts;
use alloc::format;
use alloc::string::{String, ToString};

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

/// Name in the text, its values there, and which of them is the first.
struct Choice {
    name: &'static str,
    values: &'static [&'static str],
    default: u8,
}

/// In the order of [`Item`]. The sizes are those of [`crate::photo::Size`]. The other values and defaults are the stock
/// firmware's, but for the volume's default.
const CHOICES: [Choice; Item::ALL.len()] = [
    Choice {
        name: "volume",
        values: &["0", "1", "2", "3", "4", "5", "6", "7", "8", "9", "10"],
        default: 5,
    },
    Choice {
        name: "photo",
        values: &["960x720", "1280x720"],
        default: 0,
    },
    Choice {
        name: "video",
        values: &["960x720", "1280x720"],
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
            Item::PhotoSize | Item::VideoSize => v.replace('x', "×"),
            Item::Language => Texts::of(value).own_name.to_string(),
            _ => v.to_string(),
        }
    }
}

const ALARM: &str = "alarm";

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Settings {
    /// For each item the place of its value in the list
    values: [u8; Item::ALL.len()],
    pub alarm: Alarm,
}

impl Default for Settings {
    fn default() -> Settings {
        Settings {
            values: core::array::from_fn(|i| CHOICES[i].default),
            alarm: Alarm::default(),
        }
    }
}

impl Settings {
    pub fn get(&self, item: Item) -> u8 {
        self.values[item as usize]
    }
    pub fn set(&mut self, item: Item, value: u8) {
        self.values[item as usize] = value.min(item.count() - 1);
    }
    /// The value of an item that is a number of minutes; 0 is never.
    pub fn minutes(&self, item: Item) -> u64 {
        item.choice().values[self.get(item) as usize].parse().unwrap_or(0)
    }
    pub fn texts(&self) -> &'static Texts {
        Texts::of(self.get(Item::Language))
    }
    pub fn to_file(&self) -> String {
        let lines = CHOICES.iter().zip(self.values);
        let mut text: String = lines
            .map(|(c, v)| format!("{}={}\r\n", c.name, c.values[v as usize]))
            .collect();
        text += &format!("{ALARM}={}\r\n", self.alarm.to_text());
        text
    }
    /// What the text says; the defaults for what it does not say, or says wrongly.
    pub fn from_file(content: &[u8]) -> Settings {
        let mut s = Settings::default();
        let text = core::str::from_utf8(content).unwrap_or("");
        for (name, value) in text.lines().filter_map(|l| l.split_once('=')) {
            if let Some(i) = CHOICES.iter().position(|c| c.name == name.trim()) {
                if let Some(v) = CHOICES[i].values.iter().position(|v| *v == value.trim()) {
                    s.values[i] = v as u8;
                }
            } else if name.trim() == ALARM {
                s.alarm = Alarm::from_text(value).unwrap_or_default();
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
        s.set(Item::PhotoSize, 1);
        s.set(Item::Language, 1);
        assert_eq!(Settings::from_file(s.to_file().as_bytes()), s);
        assert!(s.to_file().contains("photo=1280x720\r\n"));
        assert!(s.to_file().ends_with("\r\nalarm=off 07:00 1234567\r\n"));
        s.alarm = Alarm::from_text("on 06:45 12345").unwrap();
        assert_eq!(Settings::from_file(s.to_file().as_bytes()), s);
    }
    #[test]
    fn a_damaged_file_gives_defaults() {
        let s = Settings::from_file(b"volume=99\nnonsense\nalarm=on 25:00 1\nphoto = 1280x720\n=\nauto-off=");
        assert_eq!((s.get(Item::Volume), s.get(Item::PhotoSize)), (5, 1));
        assert_eq!(s.alarm, Alarm::default());
        assert_eq!(Settings::from_file(&[0xff, 0xfe]), Settings::default());
    }
    /// Files of former versions name sizes that are no longer there
    #[test]
    fn sizes_that_are_gone() {
        for old in ["1M", "5M", "48M"] {
            let s =
                Settings::from_file(format!("volume=7\r\nphoto={old}\r\nvideo=1080P\r\nlanguage=fr\r\n").as_bytes());
            assert_eq!((s.get(Item::PhotoSize), s.get(Item::VideoSize)), (0, 0));
            assert_eq!((s.get(Item::Volume), s.get(Item::Language)), (7, 1));
        }
    }
    #[test]
    fn sizes() {
        use crate::photo::{label, Size};
        for item in [Item::PhotoSize, Item::VideoSize] {
            for v in 0..item.count() {
                let size = label(Size::of(v).pixels());
                assert_eq!(item.label(v, Settings::default().texts()), size);
            }
            assert_eq!(item.count() as usize, Size::ALL.len());
        }
    }
    #[test]
    fn minutes() {
        let s = Settings::default();
        assert_eq!((s.minutes(Item::AutoOff), s.minutes(Item::Loop)), (5, 0));
    }
}
