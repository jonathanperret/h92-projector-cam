//! The six keys and the battery (`camera/keys.md`).
//!
//! Any two keys are seen at once, and the power key with them. But for the shutter: **it counts alone**, and the others
//! count as let go while it is held, as its pairs give nearly the same value. The third of three keys is not seen until
//! another goes up. A press is certain 8 to 12 ms after the input is steady, if [`Keys::poll`] is called every 4 ms.
//!
//! A program on the computer can press them too ([`crate::remote`]), beside the real ones.
use crate::remote;
use core::ops::BitOr;
use gpcv2247f::adc::Adc;
use gpcv2247f::time::{sleep, Instant, Micros};
use gpcv2247f::{peripherals, system};

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Key {
    /// Left, top: a projection screen. Up, in games
    Projector,
    /// Left, middle: a triangle
    Left,
    /// Left, bottom. Held for 3 seconds, it always restarts the camera
    Power,
    /// Right, top: a camera. Down, in games
    Shutter,
    /// Right, middle: a triangle
    Right,
    /// Right, bottom: a check mark
    Ok,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Event {
    Pressed(Key),
    /// With the time that the key was held
    Released(Key, Micros),
}

/// Some of the keys.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct KeySet(u8);

impl KeySet {
    /// In the order of their events when they come at once. The power key is first: held since the camera was switched on, it
    /// is then known before any other.
    const ALL: [Key; 6] = [Key::Power, Key::Projector, Key::Left, Key::Shutter, Key::Right, Key::Ok];

    pub fn has(self, key: Key) -> bool {
        self.0 & KeySet::from(key).0 != 0
    }
    pub fn iter(self) -> impl Iterator<Item = Key> {
        KeySet::ALL.into_iter().filter(move |k| self.has(*k))
    }
}
impl From<Key> for KeySet {
    fn from(key: Key) -> KeySet {
        KeySet(1 << key as u8)
    }
}
impl BitOr for KeySet {
    type Output = KeySet;
    fn bitor(self, other: KeySet) -> KeySet {
        KeySet(self.0 | other.0)
    }
}

/// Above this the input shows keys, below it the battery.
const NO_KEY: u16 = 1400;
/// Below this the stock firmware switches off.
const EMPTY: u16 = 415;
/// The stock firmware's steps of the battery's symbol.
const STEPS: [u16; 5] = [435, 455, 465, 485, 495];
const INPUT: u8 = 0;
/// Conversions for one look at the input, which counts as their median: one varies by 20.
const READINGS: usize = 5;
/// The input passes through the values of other keys on its way, so it counts once this many looks were alike.
const SAME: usize = 3;
/// Alike: no further apart than this.
const ALIKE: u16 = 20;
const PACE: Micros = Micros(4000);

/// The battery's value when those of the keys were measured.
const MEASURED_AT: u32 = 512;
/// 1 in fixed point.
const ONE: u32 = 1 << 14;
/// Each key is a resistor to the converter's reference: its conductance, that of the battery's divider being 1.
const fn conductance(value: u32) -> u32 {
    (value - MEASURED_AT) * ONE / (4096 - value)
}
/// The keys that can be told apart in pairs.
const PAIRED: [(Key, u32); 4] = [
    (Key::Projector, conductance(1781)),
    (Key::Right, conductance(2126)),
    (Key::Left, conductance(2473)),
    (Key::Ok, conductance(2938)),
];
const SHUTTER: u32 = conductance(3701);

/// The keys that give this steady value; `None` if they are more than two. `battery` is the value without a key, 0 if it
/// is not known.
fn keys_of(value: u16, battery: u16) -> Option<KeySet> {
    if value <= NO_KEY {
        return Some(KeySet::default());
    }
    let battery = if battery == 0 {
        MEASURED_AT
    } else {
        battery.clamp(EMPTY, 550) as u32
    };
    // Conductances add up
    let off = |g: u32| ((battery * ONE + 4096 * g) / (ONE + g)).abs_diff(value as u32);
    let some = (1..1 << PAIRED.len()).map(|some: u32| {
        let members = PAIRED.iter().enumerate().filter(move |(i, _)| some >> i & 1 != 0);
        let (keys, g) = members.fold((KeySet::default(), 0), |(keys, g), (_, k)| (keys | k.0.into(), g + k.1));
        (off(g), some.count_ones() <= 2, keys)
    });
    let shutter = (off(SHUTTER), true, Key::Shutter.into());
    let (_, certain, keys) = some.chain([shutter]).min_by_key(|s| s.0)?;
    certain.then_some(keys)
}

/// From looks at the inputs to the keys that are down.
struct Looks {
    /// The last ones: the value and the power key
    last: [(u16, bool); SAME],
    battery: u16,
    /// What is down for certain
    down: KeySet,
}

impl Looks {
    fn new(battery: u16) -> Looks {
        Looks {
            last: [(0, false); SAME],
            battery,
            down: KeySet::default(),
        }
    }
    /// The value, if the last looks agree: whether all are alike, or at least all without a key.
    fn steady(&self) -> Option<(u16, bool)> {
        let mut v = self.last.map(|l| l.0);
        v.sort_unstable();
        let alike = v[SAME - 1] - v[0] <= ALIKE;
        (alike || v[SAME - 1] <= NO_KEY).then_some((v[SAME / 2], alike))
    }
    fn power(&self) -> Option<bool> {
        let power = self.last[0].1;
        self.last.iter().all(|l| l.1 == power).then_some(power)
    }
    /// Whether nothing is about to change.
    fn settled(&self) -> bool {
        self.steady().is_some() && self.power().is_some()
    }
    /// One more look. The power key and the others change apart from each other.
    fn add(&mut self, value: u16, power: bool) {
        self.last.rotate_left(1);
        self.last[SAME - 1] = (value, power);
        let was_power = self.down.has(Key::Power);
        let others = KeySet(self.down.0 & !KeySet::from(Key::Power).0);
        let steady = self.steady();
        if let Some((value @ 1..=NO_KEY, true)) = steady {
            self.battery = value;
        }
        let others = steady.and_then(|(v, _)| keys_of(v, self.battery)).unwrap_or(others);
        let power = self.power().unwrap_or(was_power);
        self.down = if power { others | Key::Power.into() } else { others };
    }
}

/// The keys as the program knows them: one event for each change.
#[derive(Default)]
struct Held {
    keys: KeySet,
    /// When each went down, by its number
    since: [Micros; 6],
}

impl Held {
    /// The next event on the way to these keys, those let go first.
    fn next(&mut self, down: KeySet, now: Micros) -> Option<Event> {
        let changed = KeySet(self.keys.0 ^ down.0);
        let key = changed.iter().find(|k| self.keys.has(*k)).or(changed.iter().next())?;
        self.keys.0 ^= KeySet::from(key).0;
        let since = &mut self.since[key as usize];
        if down.has(key) {
            *since = now;
            return Some(Event::Pressed(key));
        }
        Some(Event::Released(key, now - *since))
    }
    /// The key that went down last of those held, and when.
    fn last(&self) -> Option<(Key, Micros)> {
        self.keys
            .iter()
            .map(|k| (k, self.since[k as usize]))
            .max_by_key(|k| k.1)
    }
}

pub struct Keys {
    adc: Adc,
    /// When the last look was
    at: Instant,
    looks: Looks,
    held: Held,
}

impl Keys {
    pub(crate) fn new(token: peripherals::Adc) -> Keys {
        let mut adc = Adc::new(token);
        let value = look(&mut adc).filter(|v| *v <= NO_KEY);
        Keys {
            adc,
            at: Instant::now(),
            looks: Looks::new(value.unwrap_or(0)),
            held: Held::default(),
        }
    }
    /// What has changed since the last call, one key at a time. Call it often, at least every 20 ms: it never waits.
    pub fn poll(&mut self) -> Option<Event> {
        remote::turn();
        let now = Instant::now();
        if now - self.at >= PACE {
            self.at = now;
            if let Some(value) = look(&mut self.adc) {
                self.looks.add(value, system::power_key());
            }
        }
        remote::battery(self.looks.battery);
        let down = self.looks.down | KeySet(remote::pressed(now));
        let event = self.held.next(down, Micros(now.as_micros()));
        if let Some(event) = event {
            remote::key_event(event);
        }
        event
    }
    /// As [`Keys::poll`], for a program that calls it only once a picture: while a key is changing it waits until that is
    /// certain, some 10 ms.
    pub fn poll_settled(&mut self) -> Option<Event> {
        for _ in 0..SAME {
            let event = self.poll();
            if event.is_some() || self.looks.settled() {
                return event;
            }
            sleep(PACE);
        }
        None
    }
    /// All the keys that are held, as of the last [`Keys::poll`].
    pub fn all_held(&self) -> KeySet {
        self.held.keys
    }
    /// The key that is held, the last to go down if there are several, as of the last [`Keys::poll`].
    pub fn held(&self) -> Option<Key> {
        self.held.last().map(|h| h.0)
    }
    /// How long it has been held.
    pub fn held_for(&self) -> Micros {
        let now = Micros(Instant::now().as_micros());
        self.held.last().map_or(Micros(0), |h| now - h.1)
    }
    /// Waits until a key is pressed.
    pub fn wait(&mut self) -> Key {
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
    /// Waits until no key is held.
    pub fn wait_released(&mut self) {
        while look(&mut self.adc).is_some_and(|v| v > NO_KEY) || system::power_key() {
            sleep(PACE)
        }
        while self.poll().is_some() || self.held.keys != KeySet::default() {}
    }
}
/// One look at the input.
fn look(adc: &mut Adc) -> Option<u16> {
    let mut v = [0; READINGS];
    for v in &mut v {
        *v = adc.read(INPUT).ok()?;
    }
    v.sort_unstable();
    Some(v[READINGS / 2])
}
fn level(raw: u16) -> Option<u8> {
    (raw >= EMPTY).then(|| STEPS.iter().filter(|s| raw >= **s).count() as u8)
}

#[cfg(test)]
mod tests {
    use super::*;
    use Event::*;
    use Key::*;

    /// All that was measured on the camera (`camera/keys.md`), but for the shutter's pairs.
    const SEEN: [(u16, &[Key]); 11] = [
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
    ];
    fn set(keys: &[Key]) -> KeySet {
        keys.iter().fold(KeySet::default(), |s, k| s | (*k).into())
    }
    /// What the resistors give for these keys, with this battery.
    fn value(keys: KeySet, battery: f64) -> f64 {
        let g = |v: f64| (v - 512.0) / (4096.0 - v);
        let singles = SEEN.iter().filter(|(_, k)| k.len() == 1 && keys.has(k[0]));
        let sum: f64 = singles.map(|(v, _)| g(*v as f64)).sum();
        (battery + 4096.0 * sum) / (1.0 + sum)
    }

    #[test]
    fn values_measured_on_the_camera() {
        for (v, keys) in SEEN {
            assert!((value(set(keys), 512.0) - v as f64).abs() < 1.5, "{keys:?}");
            for v in v - 8..=v + 8 {
                assert_eq!(keys_of(v, 512), Some(set(keys)), "{v}");
            }
        }
        for v in [3724, 3733, 3747, 3776, 4095] {
            assert_eq!(keys_of(v, 512), Some(Shutter.into()), "a pair with the shutter");
        }
        assert_eq!(keys_of(521, 512), Some(KeySet::default()));
    }
    #[test]
    fn whether_the_values_move_with_the_battery_or_not() {
        for battery in [EMPTY, 435, 465, 530] {
            for (v, keys) in SEEN {
                let moved = value(set(keys), battery as f64) as u16;
                assert_eq!(keys_of(moved, battery), Some(set(keys)), "{battery} {keys:?}");
                if keys.len() == 1 {
                    assert_eq!(keys_of(v, battery), Some(set(keys)), "{battery} {keys:?}");
                }
            }
        }
    }

    /// The keys' input: it goes to its value with a time constant, and every reading has noise.
    struct Input {
        now: f64,
        value: f64,
        constant: f64,
        noise: f64,
        seed: u32,
        looks: Looks,
        held: Held,
    }
    impl Input {
        /// Times are in ms; the first look comes at `phase`.
        fn new(constant: f64, noise: f64, phase: f64, seed: u32) -> Input {
            Input {
                now: phase,
                value: 512.0,
                constant,
                noise,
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
        /// These keys are down for a time; gives the events with their times since then.
        fn hold(&mut self, keys: &[Key], ms: f64) -> Vec<(Event, f64)> {
            let (from, to, mut events) = (self.value, value(set(keys), 512.0), vec![]);
            while self.now < ms {
                let at = to + (from - to) * (-self.now / self.constant).exp();
                let mut v: [u16; READINGS] =
                    core::array::from_fn(|_| (at + (self.random() * 2.0 - 1.0) * self.noise) as u16);
                v.sort_unstable();
                self.looks.add(v[READINGS / 2], keys.contains(&Power));
                while let Some(e) = self.held.next(self.looks.down, Micros(0)) {
                    events.push((e, self.now));
                }
                self.now += 4.0;
            }
            self.now -= ms;
            self.value = to + (from - to) * (-ms / self.constant).exp();
            events
        }
    }
    const ZERO: Micros = Micros(0);

    /// Each step gives its own event and no other, whatever the speed of the input, the noise and the moment of the looks.
    #[test]
    fn noisy_and_settling() {
        let four = [Projector, Right, Left, Ok];
        let mut latest: f64 = 0.0;
        for seed in 1..=300u32 {
            let (constant, noise) = (
                [0.3, 1.0, 2.0, 3.0][seed as usize % 4],
                [0.0, 10.0][seed as usize / 4 % 2],
            );
            let phase = (seed % 13) as f64 * 4.0 / 13.0;
            for a in four {
                for b in four.into_iter().chain([Power]).filter(|b| *b != a) {
                    for first_up in [a, b] {
                        let other = if first_up == a { b } else { a };
                        let mut i = Input::new(constant, noise, phase, seed * 77 + 1);
                        let steps: [(&[Key], Event); 4] = [
                            (&[a], Pressed(a)),
                            (&[a, b], Pressed(b)),
                            (&[other], Released(first_up, ZERO)),
                            (&[], Released(other, ZERO)),
                        ];
                        for (keys, want) in steps {
                            let got = i.hold(keys, 60.0);
                            assert!(
                                got.len() == 1 && got[0].0 == want,
                                "{constant} {noise} {keys:?}: {got:?}"
                            );
                            if constant <= 1.0 {
                                latest = latest.max(got[0].1);
                            }
                        }
                    }
                }
            }
        }
        println!("at most {latest:.1} ms after the key moved");
        assert!(latest <= 20.0);
    }
    #[test]
    fn two_keys_a_moment_apart() {
        for apart in 1..30 {
            let mut i = Input::new(1.0, 5.0, 0.0, 9);
            let mut got = i.hold(&[Left], apart as f64);
            got.extend(i.hold(&[Left, Ok], 60.0));
            got.sort_by_key(|e| e.0 == Pressed(Ok));
            let got: Vec<Event> = got.into_iter().map(|e| e.0).collect();
            assert_eq!(got, [Pressed(Left), Pressed(Ok)], "{apart}");
        }
    }
    #[test]
    fn the_third_key_waits() {
        for (pair, third) in [
            ([Projector, Right], Left),
            ([Projector, Right], Ok),
            ([Projector, Left], Ok),
            ([Left, Right], Ok),
        ] {
            let mut i = Input::new(1.0, 5.0, 0.0, 5);
            i.hold(&pair, 60.0);
            assert_eq!(i.hold(&[pair[0], pair[1], third], 200.0), [], "{pair:?} {third:?}");
            let got: Vec<Event> = i.hold(&[pair[0], third], 60.0).into_iter().map(|e| e.0).collect();
            assert_eq!(got, [Released(pair[1], ZERO), Pressed(third)]);
        }
    }
    #[test]
    fn the_shutter_counts_alone() {
        let mut i = Input::new(1.0, 10.0, 0.0, 5);
        let mut events = |keys: &[Key]| -> Vec<Event> { i.hold(keys, 60.0).into_iter().map(|e| e.0).collect() };
        assert_eq!(events(&[Right]), [Pressed(Right)]);
        assert_eq!(events(&[Right, Shutter]), [Released(Right, ZERO), Pressed(Shutter)]);
        assert_eq!(events(&[Right]), [Released(Shutter, ZERO), Pressed(Right)]);
        assert_eq!(events(&[Shutter, Power]).len(), 3);
        assert_eq!(events(&[Power]), [Released(Shutter, ZERO)]);
    }
    #[test]
    fn switched_on_with_another_key_held() {
        let mut i = Input::new(1.0, 5.0, 0.0, 5);
        let got = i.hold(&[Projector, Power], 60.0);
        assert!(
            got.len() == 2 && got[0].0 == Pressed(Power) && got[1].0 == Pressed(Projector),
            "{got:?}"
        );
    }
    #[test]
    fn times_of_each_key() {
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
