//! The six buttons and the battery (`camera/buttons.md`).
//!
//! Any two buttons are seen at once, and the power button with them. But for one pair: **the shutter with [`Button::Right`]
//! counts as the shutter alone**, as its value is too close to that of the shutter with [`Button::Projector`]. The third of
//! three buttons is not seen until another goes up. A press is certain 8 to 12 ms after the input is steady, if
//! [`Buttons::poll`] is called every 4 ms; the projector's button pressed while the shutter is held, or at once with it, after
//! 12 to 16 ms.
//!
//! **Power and the projector's button pressed together switch the projector on or off**, in every app
//! ([`Buttons::set_projector_buttons`]).
//!
//! A program on the computer can press them too ([`crate::remote`]), beside the real ones.
use crate::{lamp, remote};
use core::cmp::Ordering;
use core::ops::BitOr;
use gpcv2247f::adc::Adc;
use gpcv2247f::time::{sleep, Instant, Micros};
use gpcv2247f::{peripherals, system};

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Button {
    /// Left, top: a projection screen. Up, in games
    Projector,
    /// Left, middle: a triangle. Down, in games
    Left,
    /// Left, bottom. Held for 3 seconds, it always restarts the camera
    Power,
    /// Right, top: a camera. Left, in games
    Shutter,
    /// Right, middle: a triangle. Right, in games
    Right,
    /// Right, bottom: a check mark
    Ok,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Event {
    Pressed(Button),
    /// With the time that the button was held
    Released(Button, Micros),
}

/// Some of the buttons.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct ButtonSet(u8);

impl ButtonSet {
    /// In the order of their events when they come at once. The power button is first: held since the camera was switched on, it
    /// is then known before any other.
    const ALL: [Button; 6] = [
        Button::Power,
        Button::Projector,
        Button::Left,
        Button::Shutter,
        Button::Right,
        Button::Ok,
    ];

    pub fn has(self, button: Button) -> bool {
        self.0 & ButtonSet::from(button).0 != 0
    }
    pub fn iter(self) -> impl Iterator<Item = Button> {
        ButtonSet::ALL.into_iter().filter(move |k| self.has(*k))
    }
    fn without(self, other: ButtonSet) -> ButtonSet {
        ButtonSet(self.0 & !other.0)
    }
    /// The buttons that are in one of the two only.
    fn changed(self, other: ButtonSet) -> ButtonSet {
        ButtonSet(self.0 ^ other.0)
    }
    fn count(self) -> u32 {
        self.0.count_ones()
    }
}
impl From<Button> for ButtonSet {
    fn from(button: Button) -> ButtonSet {
        ButtonSet(1 << button as u8)
    }
}
impl BitOr for ButtonSet {
    type Output = ButtonSet;
    fn bitor(self, other: ButtonSet) -> ButtonSet {
        ButtonSet(self.0 | other.0)
    }
}

/// Above this the input shows buttons, below it the battery.
const NO_BUTTON: u16 = 1400;
/// Below this the stock firmware switches off.
const EMPTY: u16 = 415;
/// The stock firmware's steps of the battery's symbol.
const STEPS: [u16; 5] = [435, 455, 465, 485, 495];
const INPUT: u8 = 0;
/// Conversions for one look at the input, which counts as their median: one varies by 20.
const READINGS: usize = 5;
/// The same near the shutter, whose pairs are close to each other.
const MORE_READINGS: usize = 15;
/// From here on the shutter is held: all the others together give less.
const NEAR_SHUTTER: u16 = 3550;
/// The input passes through the values of other buttons on its way, so it counts once this many looks were alike.
const SAME: usize = 3;
/// As many beside the shutter for what is close to something else.
const CAREFUL: usize = 4;
/// Alike: no further apart than this.
const ALIKE: u16 = 20;
const ALIKE_NEAR_SHUTTER: u16 = 8;
const PACE: Micros = Micros(4000);
/// The slowest time constant of the input is 9.7 ms, without a button.
const RISE: Micros = Micros::from_millis(50);

/// The battery's value when those of the buttons were measured.
const MEASURED_AT: u32 = 512;
/// 1 in fixed point.
const ONE: u32 = 1 << 14;
/// Each button is a resistor to the converter's reference: its conductance, that of the battery's divider being 1.
const fn conductance(value: u32) -> u32 {
    (value - MEASURED_AT) * ONE / (4096 - value)
}
/// All but the power button and the shutter.
const OTHERS: [(Button, u32); 4] = [
    (Button::Projector, conductance(1781)),
    (Button::Right, conductance(2126)),
    (Button::Left, conductance(2473)),
    (Button::Ok, conductance(2938)),
];
const SHUTTER: u32 = conductance(3701);
/// How far another camera's may be from it, as resistors have tolerances: 3 %, some 9 in the value.
const SHUTTER_VARIES: u32 = SHUTTER * 3 / 100;
/// Moves the shutter's value by a third.
const SHUTTER_STEP: u32 = 125;
/// Between two readings of a value that fit equally well, the one with fewer changes is right, most likely: each button that
/// goes down or up weighs as much as this distance, in thirds. Those that go up count as one: what was wrong must be put
/// right by the next looks.
const CHANGE: u32 = 7;

/// From looks at the inputs to the buttons that are down.
struct Looks {
    /// The last ones: the value and the power button
    last: [(u16, bool); CAREFUL],
    /// The value without a button, 0 if it is not known
    battery: u16,
    /// This camera's, corrected whenever the shutter is held alone
    shutter: u32,
    /// The buttons but for the power button as the value has them, however many
    under: ButtonSet,
    /// The value is close to that of other buttons: one more look
    unsure: bool,
    /// What is down for certain, for the program
    down: ButtonSet,
}

impl Looks {
    fn new(battery: u16) -> Looks {
        Looks {
            last: [(0, false); CAREFUL],
            battery,
            shutter: SHUTTER,
            under: ButtonSet::default(),
            unsure: false,
            down: ButtonSet::default(),
        }
    }
    /// The lowest and the highest of the last `n` values.
    fn range(&self, n: usize) -> (u16, u16) {
        let values = self.last[CAREFUL - n..].iter().map(|l| l.0);
        values.fold((u16::MAX, 0), |(low, high), v| (low.min(v), high.max(v)))
    }
    fn alike(&self, n: usize) -> bool {
        let (low, high) = self.range(n);
        high - low <= if low > NEAR_SHUTTER { ALIKE_NEAR_SHUTTER } else { ALIKE }
    }
    /// Whether the last looks agree: all are alike, or at least all without a button.
    fn steady(&self) -> bool {
        self.alike(SAME) || self.range(SAME).1 <= NO_BUTTON
    }
    fn power(&self) -> Option<bool> {
        let last = &self.last[CAREFUL - SAME..];
        last.iter().all(|l| l.1 == last[0].1).then_some(last[0].1)
    }
    /// Whether nothing is about to change.
    fn settled(&self) -> bool {
        self.steady() && !self.unsure && self.power().is_some()
    }
    /// What the converter gives with buttons of this conductance, in thirds.
    fn level(&self, g: u32) -> u32 {
        let battery = if self.battery == 0 {
            MEASURED_AT
        } else {
            self.battery.clamp(EMPTY, 550) as u32
        };
        3 * (battery * ONE + 4096 * g) / (ONE + g)
    }
    /// The buttons that give this value, in thirds.
    fn buttons_of(&self, value: u32) -> ButtonSet {
        if value <= 3 * NO_BUTTON as u32 {
            return ButtonSet::default();
        }
        let all = OTHERS.into_iter().chain([(Button::Shutter, self.shutter)]);
        let sets = (1..1u32 << (OTHERS.len() + 1)).map(|some| {
            // Conductances add up
            let members = all.clone().enumerate().filter(|(i, _)| some >> i & 1 != 0);
            members.fold((ButtonSet::default(), 0), |(buttons, g), (_, k)| {
                (buttons | k.0.into(), g + k.1)
            })
        });
        let off = |(buttons, g): &(ButtonSet, u32)| {
            let (new, gone) = (buttons.without(self.under), self.under.without(*buttons));
            self.level(*g).abs_diff(value) + CHANGE * (new.count() + gone.count().min(1))
        };
        sets.min_by_key(off).unwrap_or_default().0
    }
    /// One more look. The power button and the others change apart from each other.
    fn add(&mut self, value: u16, power: bool) {
        self.last.rotate_left(1);
        self.last[CAREFUL - 1] = (value, power);
        let power = self.power().unwrap_or(self.down.has(Button::Power));
        let mut others = self.down.without(Button::Power.into());
        if self.steady() {
            self.look_at_value();
            others = told_apart(self.under).unwrap_or(others);
        }
        self.down = if power { others | Button::Power.into() } else { others };
    }
    fn look_at_value(&mut self) {
        let mut last = [(0, false); SAME];
        last.copy_from_slice(&self.last[CAREFUL - SAME..]);
        last.sort_unstable();
        let last = last.map(|l| l.0 as u32);
        // The mean has less noise; the median is nearer to the end of a slow rise
        let value = if last[0] > NEAR_SHUTTER as u32 {
            last.iter().sum()
        } else {
            3 * last[SAME / 2]
        };
        let buttons = self.buttons_of(value);
        // The first look may still be on the way: to a third button, or to the shutter with the other one of these two
        let (up, right) = (Button::Projector, Button::Right);
        let either = buttons.has(Button::Shutter)
            && (buttons.has(up) || buttons.has(right))
            && self.under.has(up) == self.under.has(right);
        let close = either || buttons.changed(self.under).count() > 1;
        self.unsure = buttons != ButtonSet::default() && close && !self.alike(CAREFUL);
        if self.unsure {
            return;
        }
        self.under = buttons;
        if buttons == ButtonSet::default() && self.alike(SAME) && value >= 3 {
            self.battery = (value / 3) as u16;
        }
        if buttons == Button::Shutter.into() && self.battery != 0 {
            let to = match self.level(self.shutter).cmp(&value) {
                Ordering::Less => self.shutter + SHUTTER_STEP,
                Ordering::Equal => self.shutter,
                Ordering::Greater => self.shutter - SHUTTER_STEP,
            };
            self.shutter = to.clamp(SHUTTER - SHUTTER_VARIES, SHUTTER + SHUTTER_VARIES);
        }
    }
}
/// What the program is told of these buttons; `None`, nothing new, if they are more than two.
fn told_apart(buttons: ButtonSet) -> Option<ButtonSet> {
    let shutter = ButtonSet::from(Button::Shutter);
    if buttons == shutter | Button::Right.into() {
        return Some(shutter);
    }
    (buttons.count() <= 2).then_some(buttons)
}

/// The buttons that switch the projector: Power and the projector's, if they go down together. The app does not get them then.
struct Together {
    wanted: bool,
    was: ButtonSet,
    /// When each of the two went down last
    projector_at: Micros,
    power_at: Micros,
    /// Whether the lamp was on before the first of them: an app may switch it with the projector's button
    lamp: bool,
    /// They have switched it, and are not both up yet
    taken: bool,
    /// The power button is down, which the app does not know yet; or was, and the app has still to get it
    hidden: bool,
    owed: bool,
}
/// The longest time between the two. For so long, a press of the power button is kept from the app.
const TOGETHER: Micros = Micros::from_millis(100);

impl Together {
    fn new() -> Together {
        Together {
            wanted: true,
            was: ButtonSet::default(),
            projector_at: Micros(0),
            power_at: Micros(0),
            lamp: false,
            taken: false,
            hidden: false,
            owed: false,
        }
    }
    /// From the buttons that are `down` to those for the app, which has got `known` so far; and what to do with the lamp.
    fn step(&mut self, down: ButtonSet, known: ButtonSet, now: Micros, lamp: bool) -> (ButtonSet, Option<bool>) {
        let (projector, power) = (down.has(Button::Projector), down.has(Button::Power));
        let two = ButtonSet::from(Button::Projector) | Button::Power.into();
        let new = down.without(self.was);
        let pressed = new.has(Button::Projector) || new.has(Button::Power);
        let first = !self.was.has(Button::Projector) && !self.was.has(Button::Power);
        if pressed && (first || now - self.projector_at.max(self.power_at) > TOGETHER) {
            self.lamp = lamp;
        }
        if new.has(Button::Projector) {
            self.projector_at = now;
        }
        if new.has(Button::Power) {
            self.power_at = now;
        }
        self.was = down;
        if !projector && !power {
            self.taken = false;
        }
        let apart = self.projector_at.0.abs_diff(self.power_at.0);
        if self.wanted && pressed && projector && power && !self.taken && apart <= TOGETHER.0 {
            (self.taken, self.hidden, self.owed) = (true, false, false);
            return (down.without(two), Some(!self.lamp));
        }
        if self.taken {
            return (down.without(two), None);
        }
        // Let go before the app knew of it: the press comes now, the release after
        self.owed = (self.owed || self.hidden && !power) && !known.has(Button::Power);
        self.hidden = self.wanted && power && !projector && !known.has(Button::Power) && now - self.power_at < TOGETHER;
        if self.owed {
            (down | Button::Power.into(), None)
        } else if self.hidden {
            (down.without(Button::Power.into()), None)
        } else {
            (down, None)
        }
    }
}

/// The buttons as the program knows them: one event for each change.
#[derive(Default)]
struct Held {
    buttons: ButtonSet,
    /// When each went down, by its number
    since: [Micros; 6],
}

impl Held {
    /// The next event on the way to these buttons, those let go first.
    fn next(&mut self, down: ButtonSet, now: Micros) -> Option<Event> {
        let changed = self.buttons.changed(down);
        let button = changed
            .iter()
            .find(|k| self.buttons.has(*k))
            .or(changed.iter().next())?;
        self.buttons = self.buttons.changed(button.into());
        let since = &mut self.since[button as usize];
        if down.has(button) {
            *since = now;
            return Some(Event::Pressed(button));
        }
        Some(Event::Released(button, now - *since))
    }
    /// The button that went down last of those held, and when.
    fn last(&self) -> Option<(Button, Micros)> {
        self.buttons
            .iter()
            .map(|k| (k, self.since[k as usize]))
            .max_by_key(|k| k.1)
    }
}

pub struct Buttons {
    adc: Adc,
    /// When the last look was
    at: Instant,
    looks: Looks,
    together: Together,
    held: Held,
}

impl Buttons {
    pub(crate) fn new(token: peripherals::Adc) -> Buttons {
        let mut adc = Adc::new(token);
        // After a reset the input rises from below, so that a full battery would look empty: five time constants
        sleep(RISE);
        let value = look(&mut adc).filter(|v| *v <= NO_BUTTON);
        Buttons {
            adc,
            at: Instant::now(),
            looks: Looks::new(value.unwrap_or(0)),
            together: Together::new(),
            held: Held::default(),
        }
    }
    /// Power and the projector's button, pressed together (at most 0.1 s apart, whichever comes first), switch the projector on
    /// or off. The app does not get that press: if it has got the projector's button already, that button is let go, and nothing
    /// more comes of the two until both are up. A press of the power button alone comes 0.1 s late for this, or when it is let
    /// go. `false` is for an app that needs these two buttons together.
    pub fn set_projector_buttons(&mut self, on: bool) {
        self.together.wanted = on;
    }
    /// What has changed since the last call, one button at a time. Call it often, at least every 20 ms: it never waits.
    pub fn poll(&mut self) -> Option<Event> {
        remote::turn();
        let now = Instant::now();
        if now - self.at >= PACE {
            self.at = now;
            if let Some(value) = look(&mut self.adc) {
                self.looks.add(value, system::power_button());
            }
        }
        remote::battery(self.looks.battery);
        let down = self.looks.down | ButtonSet(remote::pressed(now));
        let now = Micros(now.as_micros());
        let (down, switch) = self.together.step(down, self.held.buttons, now, lamp::is_on());
        if let Some(on) = switch {
            lamp::set(on);
            for button in [Button::Projector, Button::Power] {
                if !self.held.buttons.has(button) {
                    remote::seen_without_app(button);
                }
            }
        }
        let event = self.held.next(down, now);
        if event == Some(Event::Pressed(Button::Power)) {
            // Not when the app gets to know it
            self.held.since[Button::Power as usize] = self.together.power_at;
        }
        if let Some(event) = event {
            remote::button_event(event);
        }
        event
    }
    /// As [`Buttons::poll`], for a program that calls it only once a picture: while a button is changing it waits until that is
    /// certain, some 10 ms.
    pub fn poll_settled(&mut self) -> Option<Event> {
        for _ in 0..CAREFUL {
            let event = self.poll();
            if event.is_some() || self.looks.settled() {
                return event;
            }
            sleep(PACE);
        }
        None
    }
    /// All the buttons that are held, as of the last [`Buttons::poll`].
    pub fn all_held(&self) -> ButtonSet {
        self.held.buttons
    }
    /// The button that is held, the last to go down if there are several, as of the last [`Buttons::poll`].
    pub fn held(&self) -> Option<Button> {
        self.held.last().map(|h| h.0)
    }
    /// How long it has been held.
    pub fn held_for(&self) -> Micros {
        let now = Micros(Instant::now().as_micros());
        self.held.last().map_or(Micros(0), |h| now - h.1)
    }
    /// Waits until a button is pressed.
    pub fn wait(&mut self) -> Button {
        loop {
            if let Some(Event::Pressed(k)) = self.poll() {
                return k;
            }
        }
    }
    /// The battery as the converter gives it, when last seen: 495 and more is full, below 415 the stock firmware
    /// switches off.
    pub fn battery_raw(&self) -> u16 {
        self.looks.battery
    }
    /// The battery in the stock firmware's steps, 0 to 5; `None` when it is empty: switch off.
    pub fn battery_level(&self) -> Option<u8> {
        level(self.looks.battery)
    }
    /// Waits until no button is held.
    pub fn wait_released(&mut self) {
        while look(&mut self.adc).is_some_and(|v| v > NO_BUTTON) || system::power_button() {
            sleep(PACE)
        }
        while self.poll().is_some() || self.held.buttons != ButtonSet::default() {}
    }
}
/// One look at the input.
fn look(adc: &mut Adc) -> Option<u16> {
    look_with(|| adc.read(INPUT).ok())
}
fn look_with(mut read: impl FnMut() -> Option<u16>) -> Option<u16> {
    let mut v = [0; MORE_READINGS];
    for v in &mut v[..READINGS] {
        *v = read()?;
    }
    v[..READINGS].sort_unstable();
    if v[READINGS / 2] <= NEAR_SHUTTER {
        return Some(v[READINGS / 2]);
    }
    for v in &mut v[READINGS..] {
        *v = read()?;
    }
    v.sort_unstable();
    Some(v[MORE_READINGS / 2])
}
fn level(raw: u16) -> Option<u8> {
    (raw >= EMPTY).then(|| STEPS.iter().filter(|s| raw >= **s).count() as u8)
}

#[cfg(test)]
mod tests {
    use super::*;
    use Button::*;
    use Event::*;

    /// All that was measured on the camera (`camera/buttons.md`).
    const SEEN: [(u16, &[Button]); 15] = [
        (1781, &[Projector]),
        (2126, &[Right]),
        (2473, &[Left]),
        (2581, &[Projector, Right]),
        (2797, &[Projector, Left]),
        (2912, &[Left, Right]),
        (2938, &[Ok]),
        (3111, &[Projector, Ok]),
        (3180, &[Right, Ok]),
        (3264, &[Left, Ok]),
        (3701, &[Shutter]),
        (3724, &[Projector, Shutter]),
        (3733, &[Right, Shutter]),
        (3747, &[Left, Shutter]),
        (3776, &[Ok, Shutter]),
    ];
    fn set(buttons: &[Button]) -> ButtonSet {
        buttons.iter().fold(ButtonSet::default(), |s, k| s | (*k).into())
    }
    /// The conductance of these buttons, the battery's divider being 1; `shutter` is that of the shutter's button, 1 as measured.
    fn sum(buttons: ButtonSet, shutter: f64) -> f64 {
        let singles = SEEN.iter().filter(|(_, k)| k.len() == 1 && buttons.has(k[0]));
        let g = singles
            .map(|(v, k)| (*v as f64 - 512.0) / (4096.0 - *v as f64) * if k[0] == Shutter { shutter } else { 1.0 });
        g.sum()
    }
    /// What the resistors give for these buttons, with this battery.
    fn value(buttons: ButtonSet, battery: f64, shutter: f64) -> f64 {
        let sum = sum(buttons, shutter);
        (battery + 4096.0 * sum) / (1.0 + sum)
    }
    /// What this value means when nothing was held before.
    fn buttons_of(value: u16, battery: u16) -> ButtonSet {
        Looks::new(battery).buttons_of(3 * value as u32)
    }

    #[test]
    fn values_measured_on_the_camera() {
        for (v, buttons) in SEEN {
            assert!((value(set(buttons), 512.0, 1.0) - v as f64).abs() < 1.5, "{buttons:?}");
            let by = if v > NEAR_SHUTTER { 3 } else { 8 };
            for v in v - by..=v + by {
                assert_eq!(buttons_of(v, 512), set(buttons), "{v}");
            }
        }
        assert_eq!(buttons_of(521, 512), ButtonSet::default());
    }
    #[test]
    fn whether_the_values_move_with_the_battery_or_not() {
        for battery in [EMPTY, 435, 465, 530] {
            for (v, buttons) in SEEN {
                let moved = value(set(buttons), battery as f64, 1.0).round() as u16;
                assert_eq!(buttons_of(moved, battery), set(buttons), "{battery} {buttons:?}");
                if buttons.len() == 1 {
                    assert_eq!(buttons_of(v, battery), set(buttons), "{battery} {buttons:?}");
                }
            }
        }
    }

    /// The buttons' input. It goes to its value with a time constant, and every conversion has the noise of the camera's:
    /// mostly small, now and then large, so that one varies by 20 and a median of 9 by 2 (standard deviations).
    struct Input {
        now: f64,
        value: f64,
        /// `None`: as on the camera, 9.7 ms without a button, and less by the buttons' own conductance
        constant: Option<f64>,
        noise: f64,
        battery: f64,
        /// This camera's button against the one measured
        shutter: f64,
        seed: u32,
        looks: Looks,
        held: Held,
    }
    impl Input {
        /// Times are in ms; the first look comes at `phase`.
        fn new(constant: Option<f64>, noise: f64, phase: f64, seed: u32) -> Input {
            Input {
                now: phase,
                value: 512.0,
                constant,
                noise,
                battery: 512.0,
                shutter: 1.0,
                seed,
                looks: Looks::new(512),
                held: Held::default(),
            }
        }
        fn random(&mut self) -> f64 {
            self.seed ^= self.seed << 13;
            self.seed ^= self.seed >> 17;
            self.seed ^= self.seed << 5;
            self.seed as f64 / u32::MAX as f64
        }
        fn conversion(&mut self, value: f64) -> u16 {
            let bell: f64 = (0..12).map(|_| self.random()).sum::<f64>() - 6.0;
            let wide = if self.random() < 0.1 { 60.0 } else { 4.8 };
            (value + bell * wide * self.noise).clamp(0.0, 4095.0).round() as u16
        }
        /// These buttons are down for a time; gives the events with their times since then.
        fn hold(&mut self, buttons: &[Button], ms: f64) -> Vec<(Event, f64)> {
            let (from, to) = (self.value, value(set(buttons), self.battery, self.shutter));
            let constant = self.constant.unwrap_or(9.7 / (1.0 + sum(set(buttons), self.shutter)));
            let mut events = vec![];
            while self.now < ms {
                let at = to + (from - to) * (-self.now / constant).exp();
                let look = look_with(|| Some(self.conversion(at))).unwrap();
                self.looks.add(look, buttons.contains(&Power));
                while let Some(e) = self.held.next(self.looks.down, Micros(0)) {
                    events.push((e, self.now));
                }
                self.now += 4.0;
            }
            self.now -= ms;
            self.value = to + (from - to) * (-ms / constant).exp();
            events
        }
        fn events(&mut self, buttons: &[Button]) -> Vec<Event> {
            self.hold(buttons, 80.0).into_iter().map(|e| e.0).collect()
        }
    }
    const ZERO: Micros = Micros(0);

    #[test]
    fn the_noise_is_that_of_the_camera() {
        let mut i = Input::new(None, 1.0, 0.0, 3);
        let deviation = |v: Vec<f64>| {
            let mean = v.iter().sum::<f64>() / v.len() as f64;
            (v.iter().map(|x| (x - mean).powi(2)).sum::<f64>() / v.len() as f64).sqrt()
        };
        let one = deviation((0..20_000).map(|_| i.conversion(3000.0) as f64).collect());
        let mut median = |n: usize| {
            let mut v: Vec<u16> = (0..n).map(|_| i.conversion(3000.0)).collect();
            v.sort_unstable();
            v[n / 2] as f64
        };
        let nine = deviation((0..20_000).map(|_| median(9)).collect());
        let fifteen = deviation((0..20_000).map(|_| median(MORE_READINGS)).collect());
        println!("one {one:.1}, of 9 {nine:.2}, of {MORE_READINGS} {fifteen:.2}");
        assert!((18.0..22.0).contains(&one) && (1.8..2.6).contains(&nine) && fifteen < nine);
    }

    /// The pairs that are told apart, and the power button with each button.
    fn pairs() -> impl Iterator<Item = (Button, Button)> {
        let five = [Projector, Right, Left, Ok, Shutter];
        let all = five
            .into_iter()
            .flat_map(move |a| five.into_iter().chain([Power]).map(move |b| (a, b)));
        all.filter(|(a, b)| a != b && set(&[*a, *b]) != set(&[Right, Shutter]))
    }
    /// Presses `a`, `b`, lets go of `first_up` and of the other. Gives what was wrong, and the latest event.
    fn four_steps(i: &mut Input, (a, b): (Button, Button), first_up: Button) -> (Option<String>, f64) {
        let other = if first_up == a { b } else { a };
        let steps: [(&[Button], Event); 4] = [
            (&[a], Pressed(a)),
            (&[a, b], Pressed(b)),
            (&[other], Released(first_up, ZERO)),
            (&[], Released(other, ZERO)),
        ];
        let mut latest: f64 = 0.0;
        for (buttons, want) in steps {
            let got = i.hold(buttons, 80.0);
            if got.len() != 1 || got[0].0 != want {
                return (Some(format!("{buttons:?}, first up {first_up:?}: {got:?}")), latest);
            }
            latest = latest.max(got[0].1);
        }
        (None, latest)
    }

    /// Each step gives its own event and no other, whatever the speed of the input, the noise and the moment of the looks.
    #[test]
    fn noisy_and_settling() {
        let mut latest: f64 = 0.0;
        for seed in 1..=200u32 {
            let constant = [None, Some(0.3), Some(1.0), Some(2.0)][seed as usize % 4];
            let noise = [0.0, 1.0][seed as usize / 4 % 2];
            let phase = (seed % 13) as f64 * 4.0 / 13.0;
            for (a, b) in pairs() {
                for first_up in [a, b] {
                    let mut i = Input::new(constant, noise, phase, seed * 77 + 1);
                    let (wrong, last) = four_steps(&mut i, (a, b), first_up);
                    assert_eq!(wrong, None, "{constant:?} {noise} {seed}");
                    if constant.is_some_and(|c| c <= 1.0) {
                        latest = latest.max(last);
                    }
                }
            }
        }
        println!("at most {latest:.1} ms after the button moved");
        assert!(latest <= 24.0);
    }
    /// Other cameras, and a battery from empty to full: the shutter's button is off by as much as resistors of 1 % allow, and the
    /// camera has seen it alone once.
    #[test]
    fn other_cameras() {
        for battery in [415.0, 465.0, 530.0] {
            for shutter in [0.98, 1.02] {
                for seed in 1..=20 {
                    for pair in pairs() {
                        let mut i = Input::new(None, 1.0, seed as f64 / 6.0, seed * 91 + 1);
                        (i.battery, i.shutter) = (battery, shutter);
                        i.value = battery;
                        i.hold(&[], 40.0);
                        assert_eq!(i.hold(&[Shutter], 200.0).len(), 1);
                        i.hold(&[], 80.0);
                        let (wrong, _) = four_steps(&mut i, pair, pair.0);
                        assert_eq!(wrong, None, "{battery} {shutter} {seed}");
                    }
                }
            }
        }
    }
    #[test]
    fn two_buttons_a_moment_apart() {
        for (first, second) in [
            (Left, Ok),
            (Projector, Shutter),
            (Shutter, Projector),
            (Shutter, Left),
            (Left, Shutter),
        ] {
            for apart in 1..30 {
                let mut i = Input::new(None, 1.0, 0.0, 9 + apart);
                let mut got = i.hold(&[first], apart as f64);
                got.extend(i.hold(&[first, second], 80.0));
                let got: Vec<Event> = got.into_iter().map(|e| e.0).collect();
                let right = got.len() == 2 && got.contains(&Pressed(first)) && got.contains(&Pressed(second));
                assert!(right, "{first:?} {second:?} {apart}: {got:?}");
            }
        }
    }
    #[test]
    fn the_third_button_waits() {
        for (pair, third) in [
            ([Projector, Right], Left),
            ([Projector, Right], Ok),
            ([Projector, Left], Ok),
            ([Left, Right], Ok),
            ([Projector, Right], Shutter),
            ([Left, Right], Shutter),
            ([Projector, Ok], Shutter),
            ([Projector, Shutter], Left),
            ([Projector, Shutter], Ok),
            ([Left, Shutter], Projector),
            ([Left, Shutter], Ok),
        ] {
            for seed in 1..50 {
                let mut i = Input::new(None, 1.0, 0.0, seed);
                i.hold(&pair, 60.0);
                assert_eq!(i.hold(&[pair[0], pair[1], third], 200.0), [], "{pair:?} {third:?}");
                let got = i.events(&[pair[0], third]);
                assert_eq!(got, [Released(pair[1], ZERO), Pressed(third)], "{pair:?} {third:?}");
            }
        }
    }
    /// The thumb on the right goes from one direction to the other while the one on the left holds up or down.
    #[test]
    fn rolling_from_left_to_right_and_back() {
        for seed in 1..200 {
            for hold in [Projector, Left] {
                for (from, to) in [(Shutter, Right), (Right, Shutter)] {
                    let mut i = Input::new(None, 1.0, seed as f64 / 50.0, seed);
                    i.events(&[hold]);
                    assert_eq!(i.events(&[hold, from]), [Pressed(from)]);
                    assert_eq!(i.events(&[hold, from, to]), [], "{hold:?} {from:?} {to:?}");
                    assert_eq!(i.events(&[hold, to]), [Released(from, ZERO), Pressed(to)]);
                }
            }
        }
    }
    #[test]
    fn the_shutter_with_right_counts_as_the_shutter() {
        for seed in 1..300 {
            let mut i = Input::new(None, 1.0, seed as f64 / 75.0, seed);
            assert_eq!(i.events(&[Right]), [Pressed(Right)]);
            assert_eq!(i.events(&[Right, Shutter]), [Released(Right, ZERO), Pressed(Shutter)]);
            assert_eq!(i.events(&[Shutter]), []);
            assert_eq!(i.events(&[Right, Shutter]), []);
            assert_eq!(i.events(&[Right]), [Released(Shutter, ZERO), Pressed(Right)]);
            assert_eq!(i.events(&[Shutter, Power]).len(), 3);
            assert_eq!(i.events(&[Power]), [Released(Shutter, ZERO)]);
        }
    }

    /// The buttons for the app, with [`Together`] before it: each step holds buttons for some milliseconds.
    fn app_gets(wanted: bool, steps: &[(&[Button], u64)]) -> (Vec<(Event, u64)>, Vec<bool>) {
        let (mut t, mut held, mut now) = (Together::new(), Held::default(), 1_000);
        let (mut events, mut switched, mut lamp) = (vec![], vec![], false);
        t.wanted = wanted;
        for (buttons, ms) in steps.iter().chain(&[(&[] as &[Button], 200)]) {
            for _ in 0..*ms {
                now += 1;
                let (down, switch) = t.step(set(buttons), held.buttons, Micros::from_millis(now), lamp);
                if let Some(on) = switch {
                    lamp = on;
                    switched.push(on);
                }
                if let Some(e) = held.next(down, Micros::from_millis(now)) {
                    events.push((e, now - 1_000));
                }
            }
        }
        (events, switched)
    }
    #[test]
    fn projector_and_power_together() {
        let names = |steps: &[(&[Button], u64)]| {
            let (events, switched) = app_gets(true, steps);
            let names: Vec<String> = events
                .iter()
                .map(|(e, _)| match e {
                    Pressed(k) => format!("+{k:?}"),
                    Released(k, _) => format!("-{k:?}"),
                })
                .collect();
            (names.join(" "), switched)
        };
        let both: &[Button] = &[Projector, Power];
        for last in [Projector, Power] {
            // The projector's button first: the app has got it, and it goes up at once
            let got = names(&[(&[Projector], 60), (both, 300), (&[last], 300)]);
            assert_eq!(got, ("+Projector -Projector".into(), vec![true]));
            // The power button first, and both at once
            for wait in [0, 60, 99] {
                let got = names(&[(&[Power], wait), (both, 300), (&[last], 300)]);
                assert_eq!(got, (String::new(), vec![true]), "{wait}");
            }
        }
        // On and off again; a button pressed again while the other is still down does nothing
        let got = names(&[(both, 100), (&[], 50), (both, 100), (&[Power], 50), (both, 50)]);
        assert_eq!(got, (String::new(), vec![true, false]));
        // Too far apart
        let got = names(&[(&[Projector], 150), (both, 80), (&[Projector], 50)]);
        assert_eq!(got, ("+Projector +Power -Power -Projector".into(), vec![]));
        let got = names(&[(&[Power], 150), (both, 80), (&[Power], 50)]);
        assert_eq!(got, ("+Power +Projector -Projector -Power".into(), vec![]));
        // Beside a pair with the shutter: the direction stays
        let got = names(&[
            (&[Shutter], 200),
            (&[Shutter, Projector], 50),
            (&[Shutter, Projector, Power], 100),
            (&[Shutter], 50),
        ]);
        assert_eq!(got, ("+Shutter +Projector -Projector -Shutter".into(), vec![true]));
        let got = names(&[(&[Shutter, Projector], 300), (&[Shutter, Projector, Power], 60)]);
        assert_eq!(got.0, "+Projector +Shutter +Power -Power -Projector -Shutter");
        assert_eq!(got.1, []);
    }
    #[test]
    fn the_power_button_alone() {
        let ms = Micros::from_millis;
        // A press shorter than the wait comes whole when it is over, a longer one after the wait
        assert_eq!(
            app_gets(true, &[(&[Power], 40)]),
            (vec![(Pressed(Power), 41), (Released(Power, ms(1)), 42)], vec![])
        );
        assert_eq!(app_gets(true, &[(&[Power], 400)]).0[0], (Pressed(Power), 101));
        // Beside a button held for long, and in an app that wants both buttons, at once
        let got = app_gets(true, &[(&[Projector], 300), (&[Projector, Power], 40)]);
        assert_eq!(got.0[1], (Pressed(Power), 301));
        let got = app_gets(false, &[(&[Power], 20), (&[Power, Projector], 40)]);
        assert_eq!(
            (got.0[0], got.0[1], got.1),
            ((Pressed(Power), 1), (Pressed(Projector), 21), vec![])
        );
    }
    /// An app that switches the projector by its button alone, as the example `hello` does, on the press: with Power beside it
    /// the lamp still ends up on.
    #[test]
    fn agrees_with_an_app_that_switches_it_too() {
        let mut t = Together::new();
        let at = Micros::from_millis;
        assert_eq!(t.step(set(&[Projector]), set(&[]), at(1000), false).1, None);
        assert_eq!(
            t.step(set(&[Projector, Power]), set(&[Projector]), at(1050), true).1,
            Some(true)
        );
    }
    #[test]
    fn switched_on_with_another_button_held() {
        let mut i = Input::new(None, 1.0, 0.0, 5);
        let got = i.hold(&[Projector, Power], 60.0);
        assert!(
            got.len() == 2 && got[0].0 == Pressed(Power) && got[1].0 == Pressed(Projector),
            "{got:?}"
        );
    }
    #[test]
    fn times_of_each_button() {
        let mut h = Held::default();
        let ms = Micros::from_millis;
        assert_eq!(h.next(set(&[Right]), ms(10)), Some(Pressed(Right)));
        assert_eq!(h.next(set(&[Right, Projector]), ms(30)), Some(Pressed(Projector)));
        assert_eq!(h.last(), Some((Projector, ms(30))));
        assert_eq!(h.next(set(&[Projector]), ms(70)), Some(Released(Right, ms(60))));
        assert_eq!(h.next(set(&[]), ms(100)), Some(Released(Projector, ms(70))));
        assert_eq!((h.next(set(&[]), ms(110)), h.last()), (None, None));
    }
    #[test]
    fn battery() {
        assert_eq!((level(414), level(415), level(510)), (None, Some(0), Some(5)));
    }
}
