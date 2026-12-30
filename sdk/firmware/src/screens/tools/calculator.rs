//! Calculator: a pointer moves over the keys on the screen.
use super::*;
use crate::draw::{Area, W};
use h92::keys::Key;

/// Numbers are counted in millionths: 3 x 0.1 is 0.3 here.
const ONE: i128 = 1_000_000;
const DECIMALS: usize = 6;
/// Figures of the largest number, without its decimals
const DIGITS: u32 = 10;
const LIMIT: i128 = 10i128.pow(DIGITS) * ONE;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Operator {
    Plus,
    Minus,
    Times,
    By,
}
impl Operator {
    fn sign(self) -> char {
        match self {
            Operator::Plus => '+',
            Operator::Minus => '-',
            Operator::Times => '×',
            Operator::By => '÷',
        }
    }
    /// `None` if there is no result, or none that fits.
    fn apply(self, a: i128, b: i128) -> Option<i128> {
        let half_away = |n: i128, d: i128| (2 * n + n.signum() * d.signum() * d) / (2 * d);
        let result = match self {
            Operator::Plus => a + b,
            Operator::Minus => a - b,
            Operator::Times => half_away(a * b, ONE),
            Operator::By if b == 0 => return None,
            Operator::By => half_away(a * ONE, b),
        };
        (result.abs() < LIMIT).then_some(result)
    }
}

/// As short as it can be: no zeros after the last decimal.
fn written(v: i128) -> String {
    let sign = if v < 0 { "-" } else { "" };
    let (whole, part) = (v.unsigned_abs() / ONE as u128, v.unsigned_abs() % ONE as u128);
    let part = format!("{part:06}");
    let part = part.trim_end_matches('0');
    let dot = if part.is_empty() { "" } else { "." };
    format!("{sign}{whole}{dot}{part}")
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Button {
    Figure(char),
    Operator(Operator),
    Equals,
    Clear,
    Rub,
    Sign,
}

const ACROSS: usize = 5;
const DOWN: usize = 4;
#[rustfmt::skip] // as on the screen
const BUTTONS: [Button; ACROSS * DOWN] = {
    use self::Button::{Clear, Equals, Figure, Rub, Sign};
    use self::Operator::{By, Minus, Plus, Times};
    const fn sign(o: Operator) -> Button {
        Button::Operator(o)
    }
    [
        Figure('7'), Figure('8'), Figure('9'), sign(By),    Clear,
        Figure('4'), Figure('5'), Figure('6'), sign(Times), Rub,
        Figure('1'), Figure('2'), Figure('3'), sign(Minus), Equals,
        Figure('0'), Figure('.'), Sign,        sign(Plus),  Equals,
    ]
};
/// `=` is as high as two keys, and this place is its lower half
const EQUALS: usize = 14;
const SPARE: usize = EQUALS + ACROSS;

/// Works from left to right, as a simple pocket calculator does.
#[derive(Default)]
struct Sum {
    /// What is being typed; empty when a result is shown
    typed: String,
    shown: i128,
    waiting: Option<(i128, Operator)>,
    error: bool,
}

impl Sum {
    fn value(&self) -> i128 {
        if self.typed.is_empty() {
            return self.shown;
        }
        let (sign, text) = match self.typed.strip_prefix('-') {
            Some(rest) => (-1, rest),
            None => (1, self.typed.as_str()),
        };
        let (whole, part) = text.split_once('.').unwrap_or((text, ""));
        let whole: i128 = whole.parse().unwrap_or(0);
        let part: i128 = format!("{part:0<DECIMALS$}").parse().unwrap_or(0);
        sign * (whole * ONE + part)
    }
    fn text(&self) -> String {
        if self.typed.is_empty() {
            written(self.shown)
        } else {
            self.typed.clone()
        }
    }
    fn press(&mut self, button: Button) {
        if self.error {
            *self = Sum::default();
        }
        match button {
            Button::Clear => *self = Sum::default(),
            Button::Figure(c) => self.figure(c),
            Button::Rub => {
                self.typed.pop();
                if self.typed.is_empty() || self.typed == "-" {
                    (self.typed, self.shown) = (String::new(), 0);
                }
            }
            Button::Sign => {
                if self.typed.is_empty() {
                    self.shown = -self.shown;
                } else if self.typed.starts_with('-') {
                    self.typed.remove(0);
                } else {
                    self.typed.insert(0, '-');
                }
            }
            Button::Operator(operator) => {
                // Two in a row: the second one counts
                if self.waiting.is_none() || !self.typed.is_empty() {
                    self.finish();
                }
                if !self.error {
                    self.waiting = Some((self.shown, operator));
                }
            }
            Button::Equals => self.finish(),
        }
    }
    fn figure(&mut self, c: char) {
        if c == '.' {
            if self.typed.contains('.') {
                return;
            }
            if self.typed.is_empty() {
                self.typed.push('0');
            }
        } else {
            let room = match self.typed.split_once('.') {
                Some((_, part)) => part.len() < DECIMALS,
                None => self.typed.trim_start_matches('-').len() < DIGITS as usize,
            };
            if !room {
                return;
            }
            if self.typed.trim_start_matches('-') == "0" {
                self.typed.pop();
            }
        }
        self.typed.push(c);
    }
    fn finish(&mut self) {
        let value = self.value();
        let result = match self.waiting.take() {
            Some((first, operator)) => operator.apply(first, value),
            None => Some(value),
        };
        self.typed.clear();
        self.error = result.is_none();
        self.shown = result.unwrap_or(0);
    }
}

pub struct Calculator {
    sum: Sum,
    at: usize,
}
impl Default for Calculator {
    fn default() -> Calculator {
        // The middle: 5
        Calculator {
            sum: Sum::default(),
            at: 6,
        }
    }
}

const LEFT: i32 = 10;
/// For the number, beside the operator's sign
const ROOM: i32 = W - 20 - LEFT - 40;
const TOP: i32 = 82;
const STEP: (i32, i32) = (61, 39);

fn place(i: usize) -> Area {
    let (column, row) = ((i % ACROSS) as i32, (i / ACROSS) as i32);
    Area::new(LEFT + column * STEP.0, TOP + row * STEP.1, STEP.0 - 5, STEP.1 - 5)
}

impl Screen for Calculator {
    fn draw(&self, c: &mut Canvas, v: &View) {
        c.round(Area::new(LEFT, 30, W - 2 * LEFT - 1, 44), 10, NIGHT);
        if let Some((_, operator)) = self.sum.waiting {
            let mut sign = [0; 4];
            c.centred(&art::BIG, LEFT + 22, 52, operator.sign().encode_utf8(&mut sign), ORANGE);
        }
        if self.sum.error {
            c.ending(&art::BIG, W - 20, 52, v.texts().no_result, RED);
        } else {
            let text = self.sum.text();
            let fits = art::BIG.width(&text) <= ROOM;
            c.ending(if fits { &art::BIG } else { &art::TEXT }, W - 20, 52, &text, WHITE);
        }
        for (i, button) in BUTTONS.iter().enumerate().filter(|(i, _)| *i != SPARE) {
            let mut area = place(i);
            if i == EQUALS {
                area.h += STEP.1;
            }
            let (x, y) = area.middle();
            let chosen = i == self.at;
            let colour = match button {
                Button::Figure(_) => WHITE,
                Button::Operator(_) => ORANGE,
                Button::Equals => GREEN,
                Button::Clear | Button::Rub => RED,
                Button::Sign => ORANGE,
            };
            c.round(area, 11, if chosen { colour } else { NIGHT });
            let ink = if chosen { BLACK } else { colour };
            let mut letters = [0; 4];
            let text = match button {
                Button::Figure(f) => f.encode_utf8(&mut letters),
                Button::Operator(o) => o.sign().encode_utf8(&mut letters),
                Button::Equals => "=",
                Button::Clear => "C",
                Button::Sign => "+/-",
                Button::Rub => {
                    c.picture(Picture::Rub, PictureSize::Middle, x, y, ink);
                    continue;
                }
            };
            c.centred(&art::BIG, x, y, text, ink);
        }
    }
    fn input(&mut self, input: Input, _: &mut Context) -> Action {
        use Input::{Click, Press, Repeat};
        let (column, row) = (self.at % ACROSS, self.at / ACROSS);
        let to = |column: usize, row: usize| (row % DOWN) * ACROSS + column % ACROSS;
        let at = match input {
            Press(Key::Right) | Repeat(Key::Right) => to(column + 1, row),
            Press(Key::Left) | Repeat(Key::Left) => to(column + ACROSS - 1, row),
            Click(Key::Projector) => to(column, row + DOWN - 1),
            Press(Key::Shutter) | Repeat(Key::Shutter) if self.at == EQUALS => to(column, 0),
            Press(Key::Shutter) | Repeat(Key::Shutter) => to(column, row + 1),
            Press(Key::Ok) => {
                self.sum.press(BUTTONS[self.at]);
                return Action::Draw;
            }
            _ => return Action::None,
        };
        self.at = if at == SPARE { EQUALS } else { at };
        Action::Draw
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    fn sum(keys: &str) -> String {
        let mut s = Sum::default();
        for k in keys.chars() {
            s.press(match k {
                '+' => Button::Operator(Operator::Plus),
                '-' => Button::Operator(Operator::Minus),
                '*' => Button::Operator(Operator::Times),
                '/' => Button::Operator(Operator::By),
                '=' => Button::Equals,
                'C' => Button::Clear,
                '<' => Button::Rub,
                '~' => Button::Sign,
                c => Button::Figure(c),
            });
        }
        if s.error {
            String::from("error")
        } else {
            s.text()
        }
    }
    #[test]
    fn sums() {
        assert_eq!(sum("12+30="), "42");
        assert_eq!(sum("2+3*4="), "20");
        assert_eq!(sum(".1*3="), "0.3");
        assert_eq!(sum("1/3="), "0.333333");
        assert_eq!(sum("2/3="), "0.666667");
        assert_eq!(sum("2/3~="), "-0.666667");
        assert_eq!(sum("5-8="), "-3");
        assert_eq!(sum("5+-2="), "3");
        assert_eq!(sum("5=+1="), "6");
    }
    #[test]
    fn typing() {
        assert_eq!(sum("007"), "7");
        assert_eq!(sum("1.50"), "1.50");
        assert_eq!(sum("1.50="), "1.5");
        assert_eq!(sum("1.2.3"), "1.23");
        assert_eq!(sum("12<<<4"), "4");
        assert_eq!(sum("5~"), "-5");
        assert_eq!(sum("12345678901"), "1234567890");
        assert_eq!(sum("2+2=7"), "7");
    }
    #[test]
    fn no_result() {
        assert_eq!(sum("5/0="), "error");
        assert_eq!(sum("5/0=3"), "3");
        assert_eq!(sum("9999999999*9999999999="), "error");
        assert_eq!(sum("5/0+1="), "1");
    }
    #[test]
    fn the_longest_number_fits() {
        assert!(art::TEXT.width("-1234567890.123456") <= ROOM);
    }
}
