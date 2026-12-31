//! Sound: up to [`VOICES`] voices, mixed in an interrupt every 10 ms (`soc/audio.md`).
//!
//! ```ignore
//! h.sound.set_volume(5);
//! h.sound.tone(440, 200);
//! h.sound.play(&BOING, 16000);
//! let engine = h.sound.play_with(&ENGINE, Play { looping: true, ..Play::at(16000) });
//! engine.set_rate(20000);
//! engine.stop();
//! ```
//!
//! What is started is heard within 30 ms; the first sound takes 25 ms more, to set the output up. While nothing plays, neither the timer, the DMA nor the mixer run.
use alloc::boxed::Box;
use alloc::rc::Rc;
use alloc::vec::Vec;
use core::cell::RefCell;
use core::marker::PhantomData;
use critical_section::Mutex;
use gpcv2247f::dac::{Dac, VOLUME_MAX};
use gpcv2247f::dma::Token;
use gpcv2247f::peripherals;
use gpcv2247f::time::Instant;

/// How many sounds can play at a time. One more takes the place of the oldest that has an end.
pub const VOICES: usize = 12;
/// The volume of a voice that leaves its samples as they are.
pub const FULL: u16 = 256;
const LOUDEST: u16 = 1024;
const DEFAULT_RATE: u32 = 16_000;
const RATES: core::ops::RangeInclusive<u32> = 8_000..=96_000;
const BLOCKS_PER_SECOND: u32 = 100;
const MAX_BLOCK: usize = 960;
/// Silent blocks before the output is switched off
const REST_AFTER: u32 = 100;
/// Samples that share one volume, and by how much it can change from one such group to the next
const GROUP: usize = 16;
const GLIDE: i32 = 32;

/// Samples of a sound, signed, 16 bits, one channel: a static array, or a `Vec` or `Rc` that the voice keeps alive.
#[derive(Clone)]
pub struct Samples(Data);
#[derive(Clone)]
enum Data {
    Static(&'static [i16]),
    Shared(Rc<[i16]>),
}
impl From<&'static [i16]> for Samples {
    fn from(s: &'static [i16]) -> Samples {
        Samples(Data::Static(s))
    }
}
impl<const N: usize> From<&'static [i16; N]> for Samples {
    fn from(s: &'static [i16; N]) -> Samples {
        Samples(Data::Static(s))
    }
}
impl From<Rc<[i16]>> for Samples {
    fn from(s: Rc<[i16]>) -> Samples {
        Samples(Data::Shared(s))
    }
}
impl From<Vec<i16>> for Samples {
    fn from(s: Vec<i16>) -> Samples {
        Samples(Data::Shared(s.into()))
    }
}
impl From<&Samples> for Samples {
    fn from(s: &Samples) -> Samples {
        s.clone()
    }
}
impl core::ops::Deref for Samples {
    type Target = [i16];
    fn deref(&self) -> &[i16] {
        match &self.0 {
            Data::Static(s) => s,
            Data::Shared(s) => s,
        }
    }
}

/// How to play samples.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Play {
    /// Samples a second. Other than those of the recording, it changes the pitch
    pub rate: u32,
    /// [`FULL`] as recorded, up to 4 times that
    pub volume: u16,
    /// Again and again, until [`Voice::stop`]
    pub looping: bool,
}
impl Play {
    pub const fn at(rate: u32) -> Play {
        Play {
            rate,
            volume: FULL,
            looping: false,
        }
    }
}

type Filler = Box<dyn FnMut(&mut [i16]) -> bool + Send>;

enum Source {
    None,
    Samples(Samples),
    Filler(Filler),
    Queue(Ring),
}
// SAFETY: only `Samples` is not `Send`, for the count in its `Rc`. That changes outside of interrupts alone: the mixer
// only reads the samples, and `Sound`, which makes and drops the sources, cannot go into an interrupt's handler.
unsafe impl Send for Source {}

/// The samples of a [`Queue`]: `len` of them from `at` on.
struct Ring {
    samples: Box<[i16]>,
    at: usize,
    len: usize,
    /// The last one has been written
    closed: bool,
}
impl Ring {
    fn write(&mut self, new: &[i16]) -> usize {
        let n = new.len().min(self.samples.len() - self.len);
        let mut to = (self.at + self.len) % self.samples.len();
        for s in &new[..n] {
            self.samples[to] = *s;
            to = if to + 1 == self.samples.len() { 0 } else { to + 1 };
        }
        self.len += n;
        n
    }
}

/// Where a voice is in its samples.
struct Place {
    at: usize,
    /// 16 bits of fraction, and what is added to the place for each sample of the output, with 16 bits of fraction too
    fraction: u32,
    step: u32,
    looping: bool,
}
const ONE: u32 = 1 << 16;

/// The value between two samples.
#[inline(always)]
fn between(a: i16, b: i16, fraction: u32) -> i32 {
    a as i32 + (((b as i32 - a as i32) * (fraction >> 1) as i32) >> 15)
}

impl Place {
    /// Whole samples to go on by.
    #[inline(always)]
    fn advance(&mut self) -> usize {
        self.fraction += self.step & (ONE - 1);
        let whole = (self.step >> 16) + (self.fraction >> 16);
        self.fraction &= ONE - 1;
        whole as usize
    }
    /// Adds samples to `sum`. False at their end.
    fn add(&mut self, sum: &mut [i32], samples: &[i16], volume: i32) -> bool {
        let mut rest = sum;
        while !rest.is_empty() {
            if self.at >= samples.len() {
                if !self.looping || samples.is_empty() {
                    return false;
                }
                self.at %= samples.len();
            }
            if self.step == ONE && self.fraction == 0 {
                let n = rest.len().min(samples.len() - self.at);
                let (now, later) = rest.split_at_mut(n);
                for (sum, s) in now.iter_mut().zip(&samples[self.at..]) {
                    *sum += *s as i32 * volume;
                }
                self.at += n;
                rest = later;
                continue;
            }
            // The usual case, quickly: all of the rest is within the samples, neighbours included
            let span = (self.fraction as u64 + self.step as u64 * rest.len() as u64) >> 16;
            if span + 1 < (samples.len() - self.at).min(ONE as usize) as u64 {
                let samples = &samples[self.at..];
                let mut place = self.fraction;
                for sum in rest.iter_mut() {
                    let i = (place >> 16) as usize;
                    // SAFETY: i is never more than `span`, and there is a sample after that one
                    let (a, b) = unsafe { (*samples.get_unchecked(i), *samples.get_unchecked(i + 1)) };
                    *sum += between(a, b, place & (ONE - 1)) * volume;
                    place += self.step;
                }
                self.at += (place >> 16) as usize;
                self.fraction = place & (ONE - 1);
                return true;
            }
            let (now, later) = rest.split_at_mut(1);
            let a = samples[self.at];
            let b = match samples.get(self.at + 1) {
                Some(b) => *b,
                None if self.looping => samples[0],
                None => a,
            };
            now[0] += between(a, b, self.fraction) * volume;
            self.at += self.advance();
            rest = later;
        }
        true
    }
    /// The same for the samples of a queue, which are gone then. Where they are missing, silence. False once all have
    /// been played and no more will come.
    fn add_queue(&mut self, sum: &mut [i32], ring: &mut Ring, volume: i32) -> bool {
        let size = ring.samples.len();
        for sum in sum {
            if ring.len < 2 {
                return !ring.closed;
            }
            let next = if ring.at + 1 == size { 0 } else { ring.at + 1 };
            *sum += between(ring.samples[ring.at], ring.samples[next], self.fraction) * volume;
            let n = self.advance().min(ring.len);
            ring.len -= n;
            ring.at += n;
            if ring.at >= size {
                ring.at -= size;
            }
        }
        true
    }
}

/// One voice, as the mixer sees it.
struct Channel {
    /// 0 for one that is free; its source is dropped later, outside of the interrupt
    id: u32,
    source: Source,
    rate: u32,
    place: Place,
    volume: i32,
    target: i32,
    /// Samples of the output until the end, for a tone
    left: Option<u32>,
    ending: bool,
}

impl Channel {
    const FREE: Channel = Channel {
        id: 0,
        source: Source::None,
        rate: 0,
        place: Place {
            at: 0,
            fraction: 0,
            step: 0,
            looping: false,
        },
        volume: 0,
        target: 0,
        left: None,
        ending: false,
    };

    fn set_rate(&mut self, rate: u32, output: u32) {
        self.rate = rate;
        self.place.step = (((rate as u64) << 16) / output as u64).min(u32::MAX as u64) as u32;
    }

    /// Adds the voice to `sum`, which has 8 bits of fraction. False at its end.
    fn mix(&mut self, sum: &mut [i32], scratch: &mut [i16]) -> bool {
        let mut alive = true;
        if let Source::Filler(fill) = &mut self.source {
            scratch.fill(0);
            alive = fill(scratch);
        }
        for (group, given) in sum.chunks_mut(GROUP).zip(scratch.chunks(GROUP)) {
            if let Some(left) = &mut self.left {
                // So early that the volume is 0 at the end
                self.ending |= *left <= (self.volume * GROUP as i32 / GLIDE) as u32;
                *left = left.saturating_sub(GROUP as u32);
            }
            let target = if self.ending { 0 } else { self.target };
            self.volume += (target - self.volume).clamp(-GLIDE, GLIDE);
            if self.ending && self.volume == 0 {
                return false;
            }
            let more = match &mut self.source {
                Source::None => false,
                Source::Samples(s) => self.place.add(group, s, self.volume),
                Source::Filler(_) => {
                    for (sum, s) in group.iter_mut().zip(given) {
                        *sum += *s as i32 * self.volume;
                    }
                    true
                }
                Source::Queue(ring) => self.place.add_queue(group, ring, self.volume),
            };
            if !more {
                return false;
            }
        }
        alive
    }
}

struct Mixer {
    channels: [Channel; VOICES],
    /// Of the voice started last
    last: u32,
    output: u32,
}

impl Mixer {
    const fn new() -> Mixer {
        Mixer {
            channels: [Channel::FREE; VOICES],
            last: 0,
            output: DEFAULT_RATE,
        }
    }
    /// Samples in 10 ms, or a little more: whole lines of the cache.
    fn block(&self) -> usize {
        ((self.output / BLOCKS_PER_SECOND) as usize).next_multiple_of(8)
    }
    /// Whether there was anything to hear.
    fn mix(&mut self, out: &mut [i16], work: &mut Work) -> bool {
        let sum = &mut work.sum[..out.len()];
        sum.fill(0);
        let mut any = false;
        for c in self.channels.iter_mut().filter(|c| c.id != 0) {
            any = true;
            if !c.mix(sum, &mut work.scratch[..out.len()]) {
                c.id = 0;
            }
        }
        if any {
            for (out, sum) in out.iter_mut().zip(sum) {
                *out = (*sum >> 8).clamp(i16::MIN as i32, i16::MAX as i32) as i16;
            }
        } else {
            out.fill(0);
        }
        any
    }
    /// Puts a new voice in a free channel, or in that of the oldest voice that has an end. Gives its number, and what
    /// was in the channel: to be dropped outside of critical sections.
    fn start(&mut self, mut new: Channel) -> (Voice, Channel) {
        let last = self.last;
        let age = |c: &Channel| last.wrapping_sub(c.id);
        let free = self.channels.iter().position(|c| c.id == 0);
        let slot = free.or_else(|| {
            let ends = |c: &&Channel| matches!(c.source, Source::Samples(_)) && (!c.place.looping || c.left.is_some());
            let oldest = self.channels.iter().filter(ends).max_by_key(|c| age(c))?.id;
            self.channels.iter().position(|c| c.id == oldest)
        });
        let Some(slot) = slot else {
            return (Voice { id: 0 }, new);
        };
        self.last = self.last.wrapping_add(1).max(1);
        new.id = self.last;
        new.set_rate(new.rate, self.output);
        let old = core::mem::replace(&mut self.channels[slot], new);
        (Voice { id: self.last }, old)
    }
    fn find(&mut self, id: u32) -> Option<&mut Channel> {
        self.channels.iter_mut().find(|c| id != 0 && c.id == id)
    }
}

/// Two blocks: one is played while the other is mixed.
#[repr(C, align(16))]
struct Blocks([[i16; MAX_BLOCK]; 2]);
/// What the mixer needs for one block
struct Work {
    sum: [i32; MAX_BLOCK],
    scratch: [i16; MAX_BLOCK],
}
impl Work {
    const fn new() -> Work {
        Work {
            sum: [0; MAX_BLOCK],
            scratch: [0; MAX_BLOCK],
        }
    }
}
/// Apart from [`STATE`], whose first value is not all zeros: that would put these into the program's file.
static BUFFERS: Mutex<RefCell<(Blocks, Work)>> = Mutex::new(RefCell::new((Blocks([[0; MAX_BLOCK]; 2]), Work::new())));
/// Where a block is
fn block_at(block: usize) -> *const i16 {
    critical_section::with(|cs| BUFFERS.borrow(cs).borrow().0 .0[block].as_ptr())
}

struct State {
    mixer: Mixer,
    dac: Option<Dac>,
    playing: bool,
    /// The block that comes next
    next: usize,
    /// Blocks in a row without a voice
    silent: u32,
    /// Microseconds of mixing, and blocks, since `load` was worked out
    busy: u32,
    mixed: u32,
    load: u32,
}

static STATE: Mutex<RefCell<State>> = Mutex::new(RefCell::new(State {
    mixer: Mixer::new(),
    dac: None,
    playing: false,
    next: 0,
    silent: 0,
    busy: 0,
    mixed: 0,
    load: 0,
}));

fn with<R>(f: impl FnOnce(&mut State) -> R) -> R {
    critical_section::with(|cs| {
        let mut state = STATE.borrow(cs).try_borrow_mut();
        f(state.as_mut().expect("the source of a sound may not use h.sound"))
    })
}

impl State {
    fn mix(&mut self, block: usize) {
        let start = Instant::now();
        let n = self.mixer.block();
        let any = critical_section::with(|cs| {
            let (blocks, work) = &mut *BUFFERS.borrow(cs).borrow_mut();
            self.mixer.mix(&mut blocks.0[block][..n], work)
        });
        self.silent = if any { 0 } else { self.silent + 1 };
        self.busy += start.elapsed().0 as u32;
        self.mixed += 1;
        if self.mixed == BLOCKS_PER_SECOND {
            self.load = self.busy / 1000;
            (self.busy, self.mixed) = (0, 0);
        }
    }
    fn wake(&mut self) {
        if self.playing {
            return;
        }
        self.mix(0);
        self.mix(1);
        let (n, rate) = (self.mixer.block(), self.mixer.output);
        if let Some(dac) = &mut self.dac {
            // SAFETY: a block is written again only once it has been played
            unsafe { dac.begin(block_at(0), n, rate) };
            (self.playing, self.next) = (true, 1);
        }
    }
    fn rest(&mut self) {
        if let Some(dac) = &self.dac {
            dac.stop();
        }
        (self.playing, self.load, self.busy, self.mixed) = (false, 0, 0, 0);
    }
    fn block_over(&mut self) {
        if !self.playing {
            return;
        }
        if self.silent > REST_AFTER {
            return self.rest();
        }
        let n = self.mixer.block();
        if let Some(dac) = &mut self.dac {
            // SAFETY: as in `wake`
            unsafe { dac.go_on(block_at(self.next), n) };
        }
        self.next ^= 1;
        self.mix(self.next);
    }
}

/// No sound any more: before a restart. Does nothing if nothing was played.
#[cfg(target_os = "none")]
pub(crate) fn silence() {
    critical_section::with(|cs| {
        if let Ok(mut s) = STATE.borrow(cs).try_borrow_mut() {
            s.playing = false;
            if let Some(dac) = &s.dac {
                dac.fade_out();
                dac.stop();
            }
        }
    })
}

/// The interrupt: a block is over.
fn block_over() {
    with(State::block_over)
}

/// A sound that was started. Dropping it changes nothing; after the end of the sound its functions do nothing.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Voice {
    id: u32,
}
impl Voice {
    /// A number for it, to be kept where there are no types: in C. 0 is a sound for which there was no voice.
    pub const fn number(self) -> u32 {
        self.id
    }
    pub const fn from_number(id: u32) -> Voice {
        Voice { id }
    }
    fn change(self, f: impl FnOnce(&mut Channel, u32)) {
        with(|s| {
            let output = s.mixer.output;
            if let Some(c) = s.mixer.find(self.id) {
                f(c, output)
            }
        })
    }
    /// Ends it, within 8 ms at volume [`FULL`]: at once would click.
    pub fn stop(self) {
        self.change(|c, _| c.ending = true)
    }
    /// [`FULL`] as recorded, up to 4 times that.
    pub fn set_volume(self, volume: u16) {
        self.change(|c, _| c.target = volume.min(LOUDEST) as i32)
    }
    /// Samples a second. For what [`Sound::stream`] started it has no effect.
    pub fn set_rate(self, rate: u32) {
        self.change(|c, output| c.set_rate(rate, output))
    }
    pub fn is_playing(self) -> bool {
        with(|s| s.mixer.find(self.id).is_some())
    }
}

/// Samples that the app hands over as it goes: music, the sound of a video. When it is dropped, what is in it is played
/// to the end.
pub struct Queue {
    voice: Voice,
}
impl Queue {
    /// Takes as many samples as there is room for, and says how many. Never waits.
    pub fn write(&mut self, samples: &[i16]) -> usize {
        let mut written = 0;
        // In small parts, so that interrupts do not wait
        for part in samples.chunks(64) {
            let n = self.ring(|r| r.write(part));
            written += n;
            if n < part.len() {
                break;
            }
        }
        written
    }
    /// How many samples [`Queue::write`] would take.
    pub fn room(&self) -> usize {
        self.ring(|r| r.samples.len() - r.len)
    }
    /// How many samples are still to be played.
    pub fn len(&self) -> usize {
        self.ring(|r| r.len)
    }
    pub fn is_empty(&self) -> bool {
        self.len() == 0
    }
    /// For its volume and rate. To stop it at once, use [`Voice::stop`].
    pub fn voice(&self) -> Voice {
        self.voice
    }
    fn ring(&self, f: impl FnOnce(&mut Ring) -> usize) -> usize {
        with(|s| match s.mixer.find(self.voice.id).map(|c| &mut c.source) {
            Some(Source::Queue(r)) => f(r),
            _ => 0,
        })
    }
}
impl Drop for Queue {
    fn drop(&mut self) {
        self.ring(|r| {
            r.closed = true;
            0
        });
    }
}

/// 64 samples of a sine, a quarter of full scale.
#[rustfmt::skip]
static SINE: [i16; 64] = [
    0, 803, 1598, 2378, 3135, 3862, 4551, 5197, 5793, 6333, 6811, 7225, 7568, 7839, 8035, 8153,
    8192, 8153, 8035, 7839, 7568, 7225, 6811, 6333, 5793, 5197, 4551, 3862, 3135, 2378, 1598, 803,
    0, -803, -1598, -2378, -3135, -3862, -4551, -5197, -5793, -6333, -6811, -7225, -7568, -7839, -8035, -8153,
    -8192, -8153, -8035, -7839, -7568, -7225, -6811, -6333, -5793, -5197, -4551, -3862, -3135, -2378, -1598, -803,
];

/// The volume in the text of our firmware's settings, read as that firmware does (`Settings::from_file`). Byte by byte: every
/// program has this, and the functions for `str` are large.
fn chosen(settings: &[u8]) -> Option<u8> {
    core::str::from_utf8(settings).ok()?;
    let mut step = None;
    for line in settings.split(|b| *b == b'\n') {
        let Some(at) = line.iter().position(|b| *b == b'=') else {
            continue;
        };
        if line[..at].trim_ascii() == b"volume" {
            step = match line[at + 1..].trim_ascii() {
                [d @ b'0'..=b'9'] => Some(d - b'0'),
                b"10" => Some(10),
                _ => step,
            }
        }
    }
    step
}

/// The loudspeaker.
pub struct Sound {
    volume: u8,
    /// Until the first sound. Then the interrupt has it
    dac: Option<Dac>,
    /// Not `Send`: sources are dropped where `Sound` is, never in an interrupt
    _here: PhantomData<*const ()>,
}

impl Sound {
    /// `settings`: the text that our firmware keeps in the flash, if it is there
    pub(crate) fn new(
        dac: peripherals::Dac,
        timer: peripherals::Timer4,
        dma: impl Token,
        settings: Option<&[u8]>,
    ) -> Sound {
        let dac = Dac::new(dac, timer, dma);
        Sound {
            volume: settings.and_then(chosen).unwrap_or(5),
            dac: Some(dac),
            _here: PhantomData,
        }
    }
    /// Before the first sound: until then the output is left alone, since setting it up takes time and may be heard.
    fn prepare(&mut self) {
        if let Some(mut dac) = self.dac.take() {
            dac.prepare();
            dac.on_done(block_over);
            with(|s| s.dac = Some(dac));
            self.set_volume(self.volume);
        }
    }
    /// 0, silent, to 10: the steps of the stock firmware's Setting menu. At first it is the volume chosen in
    /// our firmware's settings, or 5 if that firmware is not in the flash.
    pub fn set_volume(&mut self, step: u8) {
        self.volume = step.min(10);
        let v = self.volume as u16 * VOLUME_MAX as u16 / 10;
        with(|s| {
            if let Some(dac) = &s.dac {
                dac.set_volume(v as u8);
            }
        })
    }
    pub fn volume(&self) -> u8 {
        self.volume
    }
    /// Samples a second of the output, 8000 to 96000; 16000 at first. Voices keep their pitch. More samples sound
    /// clearer and take more of the processor's time.
    pub fn set_output_rate(&mut self, rate: u32) {
        let rate = rate.clamp(*RATES.start(), *RATES.end());
        with(|s| {
            let playing = s.playing;
            s.rest();
            s.mixer.output = rate;
            for c in &mut s.mixer.channels {
                c.set_rate(c.rate, rate);
            }
            if playing {
                s.wake();
            }
        })
    }
    pub fn output_rate(&self) -> u32 {
        with(|s| s.mixer.output)
    }

    fn start(&mut self, source: Source, how: Play, glide: bool, left: Option<u32>) -> Voice {
        self.prepare();
        let volume = how.volume.min(LOUDEST) as i32;
        let new = Channel {
            source,
            rate: how.rate,
            place: Place {
                at: 0,
                fraction: 0,
                step: 0,
                looping: how.looping,
            },
            volume: if glide { 0 } else { volume },
            target: volume,
            left,
            ..Channel::FREE
        };
        let (voice, _old) = with(|s| {
            let started = s.mixer.start(new);
            s.wake();
            started
        });
        voice
    }
    /// Plays samples once, `rate` of them a second.
    pub fn play(&mut self, samples: impl Into<Samples>, rate: u32) -> Voice {
        self.play_with(samples, Play::at(rate))
    }
    pub fn play_with(&mut self, samples: impl Into<Samples>, how: Play) -> Voice {
        self.start(Source::Samples(samples.into()), how, false, None)
    }
    /// A sine of `hz` for `ms` milliseconds. Does not wait for its end.
    pub fn tone(&mut self, hz: u32, ms: u32) -> Voice {
        let how = Play {
            looping: true,
            ..Play::at(hz.saturating_mul(SINE.len() as u32))
        };
        let left = (ms as u64 * self.output_rate() as u64 / 1000).min(u32::MAX as u64) as u32;
        self.start(Source::Samples((&SINE).into()), how, true, Some(left))
    }
    /// Sound made on the way: `fill` is called in the interrupt, each 10 ms, with a block of silence to fill at the
    /// [output's rate](Sound::output_rate). It returns false with the last block. It must be quick, and cannot use
    /// `h.sound` or a [`Voice`].
    pub fn stream(&mut self, fill: impl FnMut(&mut [i16]) -> bool + Send + 'static) -> Voice {
        let rate = self.output_rate();
        self.start(Source::Filler(Box::new(fill)), Play::at(rate), true, None)
    }
    /// A queue for `room` samples, at `rate` a second. Where samples come too late there is silence.
    pub fn queue(&mut self, room: usize, rate: u32) -> Queue {
        let ring = Ring {
            samples: alloc::vec![0; room.max(2)].into(),
            at: 0,
            len: 0,
            closed: false,
        };
        let voice = self.start(Source::Queue(ring), Play::at(rate), true, None);
        Queue { voice }
    }
    /// Ends all voices.
    pub fn stop_all(&mut self) {
        with(|s| s.mixer.channels.iter_mut().for_each(|c| c.ending = true))
    }
    pub fn is_playing(&self) -> bool {
        with(|s| s.mixer.channels.iter().any(|c| c.id != 0))
    }
    /// The part of the processor's time that mixing takes, in thousandths, over the last second.
    pub fn load(&self) -> u32 {
        with(|s| s.load)
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use alloc::vec;

    fn voice(samples: Vec<i16>, how: Play) -> Channel {
        Channel {
            source: Source::Samples(samples.into()),
            rate: how.rate,
            place: Place {
                looping: how.looping,
                ..Channel::FREE.place
            },
            volume: how.volume as i32,
            target: how.volume as i32,
            ..Channel::FREE
        }
    }
    fn mix(m: &mut Mixer, n: usize) -> Vec<i16> {
        let mut out = vec![0; n];
        m.mix(&mut out, &mut Work::new());
        out
    }

    #[test]
    fn the_volume_chosen_in_the_settings() {
        for (text, volume) in [
            ("volume=0\r\nphoto=960x720\r\n", Some(0)),
            ("language=fr\r\nvolume=10\r\n", Some(10)),
            (" volume = 7 \n", Some(7)),
            ("volume=3\nvolume=11\nvolume=\nvolume=+4\nvolume=04", Some(3)),
            ("volume=3\nvolume=4", Some(4)),
            ("volume=99", None),
            ("Volume=3\nnonsense\n=", None),
            ("", None),
        ] {
            assert_eq!(chosen(text.as_bytes()), volume, "{text:?}");
        }
        assert_eq!(chosen(b"volume=3\n\xFF"), None);
    }
    #[test]
    fn voices_are_added_and_saturate() {
        let mut m = Mixer::new();
        for v in [30_000, 1000, 1500] {
            m.start(voice(vec![v; 20], Play::at(16_000)));
        }
        let out = mix(&mut m, 32);
        assert_eq!(out[0], 32_500);
        assert_eq!((out[19], out[20]), (32_500, 0));
        assert!(!m.mix(&mut [0; 16], &mut Work::new()));
        m.start(voice(vec![-30_000; 20], Play::at(16_000)));
        m.start(voice(vec![-30_000; 20], Play::at(16_000)));
        assert_eq!(mix(&mut m, 16)[0], i16::MIN);
    }
    #[test]
    fn other_rates_and_loops() {
        let mut m = Mixer::new();
        m.start(voice(vec![0, 100, 200, 300], Play::at(8_000)));
        assert_eq!(mix(&mut m, 9), [0, 50, 100, 150, 200, 250, 300, 300, 0]);
        let mut m = Mixer::new();
        let how = Play {
            looping: true,
            ..Play::at(32_000)
        };
        m.start(voice(vec![1, 2, 3], how));
        assert_eq!(mix(&mut m, 7), [1, 3, 2, 1, 3, 2, 1]);
    }
    /// The quick way and the careful one agree, up to the end of the samples and past it.
    #[test]
    fn groups_equal_single_samples() {
        let samples: Vec<i16> = (0..400).map(|i| (i * 7919 % 60_000 - 30_000) as i16).collect();
        for (step, looping) in [
            (ONE / 3, false),
            (ONE + 1, true),
            (3 * ONE + 77, true),
            (90 * ONE, true),
        ] {
            let place = || Place {
                at: 0,
                fraction: 5,
                step,
                looping,
            };
            let (mut one, mut many) = (place(), place());
            let (mut a, mut b) = ([0; 1600], [0; 1600]);
            let end = a.chunks_mut(1).position(|s| !one.add(s, &samples, 3));
            let end_of_groups = b.chunks_mut(GROUP).position(|s| !many.add(s, &samples, 3));
            assert_eq!(a, b);
            assert_eq!(end.map(|e| e / GROUP), end_of_groups);
        }
    }
    #[test]
    fn a_stopped_voice_fades() {
        let mut m = Mixer::new();
        let how = Play {
            looping: true,
            ..Play::at(16_000)
        };
        let (v, _) = m.start(voice(vec![1000; 3], how));
        m.find(v.id).unwrap().ending = true;
        let out = mix(&mut m, 160);
        assert_eq!((out[0], out[16], out[111], out[112]), (875, 750, 125, 0));
        assert!(m.find(v.id).is_none());
    }
    #[test]
    fn one_voice_too_many_replaces_the_oldest_that_ends() {
        let mut m = Mixer::new();
        let how = Play {
            looping: true,
            ..Play::at(16_000)
        };
        let (first, _) = m.start(voice(vec![1; 100], how));
        let (second, _) = m.start(voice(vec![1; 100], Play::at(16_000)));
        for _ in 2..VOICES {
            m.start(voice(vec![1; 100], Play::at(16_000)));
        }
        let (new, old) = m.start(voice(vec![1; 100], Play::at(16_000)));
        assert_eq!(old.id, second.id);
        assert!(m.find(first.id).is_some() && m.find(new.id).is_some() && m.find(second.id).is_none());
    }
    #[test]
    fn a_queue_goes_round_and_ends_when_closed() {
        let mut ring = Ring {
            samples: vec![0; 8].into(),
            at: 0,
            len: 0,
            closed: false,
        };
        let mut place = Channel::FREE.place;
        place.step = ONE;
        let mut heard = vec![];
        for part in 0..5i16 {
            let new: Vec<i16> = (0..6).map(|i| part * 6 + i).collect();
            assert_eq!(ring.write(&new), 6);
            let mut sum = [0; 6];
            assert!(place.add_queue(&mut sum, &mut ring, 1));
            heard.extend(sum);
        }
        // One sample always waits for the next
        assert_eq!(heard[..6], [0, 1, 2, 3, 4, 0]);
        assert_eq!(heard[6..12], [5, 6, 7, 8, 9, 10]);
        assert_eq!(ring.write(&[0; 20]), 8 - ring.len.min(1));
        ring.closed = true;
        assert!(!place.add_queue(&mut [0; 20], &mut ring, 1));
    }
}
