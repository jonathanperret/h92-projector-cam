//! The microphone (`soc/audio.md`).
//!
//! ```ignore
//! let mut second = vec![0; 16000];
//! h.microphone.record(&mut second, 16000)?;
//!
//! let mut listening = h.microphone.listen(16000)?;
//! loop {
//!     let n = listening.read(&mut block); // what has come since the last time; never waits
//! }
//! ```
//!
//! **The computer can listen too**, over USB, once [`crate::usb::Usb::connect`] was called: the camera is then a sound input. It hears
//! silence until the app shows on the screen that the microphone is on, and whenever the app itself listens:
//!
//! ```ignore
//! if h92::microphone::sign_is_due() {          // it must come, or go
//!     draw_the_picture(&mut h.screen);
//!     h92::microphone::draw_sign(&mut h.screen); // last, in every picture; draws nothing when nobody listens
//!     h.screen.show()?;
//! }
//! ```
use alloc::boxed::Box;
use core::cell::RefCell;
use core::marker::PhantomData;
use critical_section::Mutex;
use embedded_graphics::mono_font::{ascii::FONT_9X15_BOLD, MonoTextStyle};
use embedded_graphics::pixelcolor::Rgb565;
use embedded_graphics::prelude::*;
use embedded_graphics::primitives::Rectangle;
use embedded_graphics::text::{Baseline, Text};
use gpcv2247f::dma::Token;
use gpcv2247f::mic::Mic;
use gpcv2247f::time::{Instant, Micros};
use gpcv2247f::{mem, peripherals, TimedOut};

const RATES: core::ops::RangeInclusive<u32> = 8_000..=48_000;
const BLOCKS_PER_SECOND: u32 = 100;
/// Words, of two samples each
const MAX_BLOCK: usize = 240;
/// What waits for [`Listening::read`]: a quarter of a second at 16000 a second. A power of 2
const ROOM: usize = 4096;
/// Longer than this without a sample, and there is something wrong
const PATIENCE: Micros = Micros(200_000);

type Ring = Box<[i16; ROOM]>;

/// Whose the samples are
#[derive(Clone, Copy, PartialEq, Eq)]
enum Listener {
    Nobody,
    App,
    Computer,
}

/// The two buffers that the DMA fills in turn. Read past the cache only.
#[repr(C, align(16))]
struct Blocks([[u32; MAX_BLOCK]; 2]);

struct State {
    mic: Option<Mic>,
    blocks: Blocks,
    words: usize,
    /// The block that is being filled
    now: usize,
    listener: Listener,
    ring: Option<Ring>,
    /// The computer's, while it is not in use: nothing is allocated or freed in an interrupt
    spare: Option<Ring>,
    /// When the computer last took samples
    heard: Option<Instant>,
    sign: Sign,
    /// Samples ever put in the ring, and taken out
    came: u32,
    gone: u32,
    lost: u32,
}

static STATE: Mutex<RefCell<State>> = Mutex::new(RefCell::new(State {
    mic: None,
    blocks: Blocks([[0; MAX_BLOCK]; 2]),
    words: 0,
    now: 0,
    listener: Listener::Nobody,
    ring: None,
    spare: None,
    heard: None,
    sign: Sign {
        asked: None,
        drawn: false,
    },
    came: 0,
    gone: 0,
    lost: 0,
}));

fn with<R>(f: impl FnOnce(&mut State) -> R) -> R {
    critical_section::with(|cs| f(&mut STATE.borrow(cs).borrow_mut()))
}

impl State {
    /// `ring` is there.
    fn begin(&mut self, rate: u32, listener: Listener) -> Result<(), TimedOut> {
        (self.came, self.gone, self.lost, self.now) = (0, 0, 0, 0);
        self.words = ((rate / BLOCKS_PER_SECOND / 2) as usize).next_multiple_of(4);
        let State { mic, blocks, words, .. } = self;
        let [a, b] = &mut blocks.0;
        let mic = mic.as_mut().ok_or(TimedOut)?;
        // SAFETY: `block_full` reads a block only while the other is being filled
        unsafe { mic.begin([a.as_mut_ptr(), b.as_mut_ptr()], *words, rate) }?;
        self.listener = listener;
        Ok(())
    }
    fn stop(&mut self) {
        if let Some(mic) = &self.mic {
            mic.stop();
        }
        self.listener = Listener::Nobody;
    }
    fn stop_computer(&mut self) {
        if self.listener == Listener::Computer {
            self.stop();
            self.spare = self.ring.take();
        }
    }
    fn waiting(&self) -> usize {
        self.came.wrapping_sub(self.gone) as usize
    }
    /// Takes samples out of the ring, and says how many.
    fn take(&mut self, to: &mut [i16]) -> usize {
        let n = to.len().min(self.waiting());
        let Some(ring) = &self.ring else { return 0 };
        for sample in &mut to[..n] {
            *sample = ring[self.gone as usize % ROOM];
            self.gone = self.gone.wrapping_add(1);
        }
        n
    }
}

/// The interrupt: a block is full.
fn block_full() {
    with(|s| {
        if s.listener == Listener::Computer && s.heard.is_none_or(|t| t.elapsed() > PATIENCE) {
            // The cable is out, or the computer sleeps
            return s.stop_computer();
        }
        let State { mic, ring, blocks, .. } = s;
        let (Some(mic), Some(ring)) = (mic, ring) else { return };
        let block = blocks.0[s.now].as_mut_ptr();
        let samples: *const i16 = mem::uncached(block).cast();
        for i in 0..2 * s.words {
            if s.came.wrapping_sub(s.gone) as usize == ROOM {
                s.lost += (2 * s.words - i) as u32;
                break;
            }
            // SAFETY: within the block, which the DMA has left
            ring[s.came as usize % ROOM] = unsafe { samples.add(i).read_volatile() };
            s.came = s.came.wrapping_add(1);
        }
        // SAFETY: its samples have been copied
        unsafe { mic.go_on(block, s.words) };
        s.now ^= 1;
    })
}

/// The microphone, at rest.
pub struct Microphone {
    /// Not `Send`: the ring is allocated and dropped here, never in an interrupt
    _here: PhantomData<*const ()>,
}

impl Microphone {
    pub(crate) fn new(mic: peripherals::Mic, dma: impl Token) -> Microphone {
        let mic = Mic::new(mic, dma);
        mic.on_done(block_full);
        critical_section::with(|cs| {
            // Taken only when a panic came in the interrupt
            if let Ok(mut s) = STATE.borrow(cs).try_borrow_mut() {
                s.mic = Some(mic);
            }
        });
        Microphone { _here: PhantomData }
    }
    /// 0 to 31; 15 at first, as in the stock firmware. For the next recording.
    pub fn set_gain(&mut self, gain: u8) {
        with(|s| {
            if let Some(mic) = &mut s.mic {
                mic.set_gain(gain)
            }
        })
    }
    /// Fills `samples`, `rate` of them a second, 8000 to 48000, and waits for the end.
    pub fn record(&mut self, samples: &mut [i16], rate: u32) -> Result<(), TimedOut> {
        let mut listening = self.listen(rate)?;
        let (mut n, mut last) = (0, Instant::now());
        while n < samples.len() {
            match listening.read(&mut samples[n..]) {
                0 if last.elapsed() > PATIENCE => return Err(TimedOut),
                0 => {}
                new => (n, last) = (n + new, Instant::now()),
            }
        }
        Ok(())
    }
    /// Records from now on, until what this returns is dropped. The rate can be off by 0.3 percent at 16000, more at
    /// higher ones: see [`Listening::millihertz`].
    pub fn listen(&mut self, rate: u32) -> Result<Listening<'_>, TimedOut> {
        let rate = rate.clamp(*RATES.start(), *RATES.end());
        let mut ring = Some(new_ring());
        // What is left of a failure is freed outside
        with(|s| {
            s.stop_computer();
            core::mem::swap(&mut s.ring, &mut ring);
            let begun = s.begin(rate, Listener::App);
            if begun.is_err() {
                core::mem::swap(&mut s.ring, &mut ring);
            }
            begun
        })?;
        Ok(Listening {
            rate,
            _microphone: self,
        })
    }
}

/// A recording under way. It ends when this is dropped.
pub struct Listening<'a> {
    rate: u32,
    _microphone: &'a mut Microphone,
}
impl Listening<'_> {
    /// Takes the samples that have come, as many as fit, and says how many. Never waits. New ones come every 10 ms;
    /// up to 4096 are kept.
    pub fn read(&mut self, samples: &mut [i16]) -> usize {
        let mut n = 0;
        // In small parts, so that interrupts do not wait
        for part in samples.chunks_mut(64) {
            let taken = with(|s| s.take(part));
            n += taken;
            if taken < part.len() {
                break;
            }
        }
        n
    }
    /// How many samples there are to read.
    pub fn len(&self) -> usize {
        with(|s| s.waiting())
    }
    pub fn is_empty(&self) -> bool {
        self.len() == 0
    }
    /// Samples that came while there was no room for them.
    pub fn lost(&self) -> u32 {
        with(|s| s.lost)
    }
    /// The samples that really come in a second, in thousandths: the clock divides by whole numbers only.
    pub fn millihertz(&self) -> u64 {
        millihertz(self.rate)
    }
}
impl Drop for Listening<'_> {
    fn drop(&mut self) {
        let _ring = with(|s| {
            s.stop();
            s.ring.take()
        });
    }
}

fn new_ring() -> Ring {
    // A vector of that length always becomes the array
    alloc::vec![0; ROOM]
        .into_boxed_slice()
        .try_into()
        .unwrap_or_else(|_| unreachable!())
}
/// See [`Listening::millihertz`].
pub(crate) fn millihertz(rate: u32) -> u64 {
    let hz = gpcv2247f::clock::cpu_hz();
    hz as u64 * 1000 / 64 / (gpcv2247f::mic::pace(hz, rate) as u64 + 1)
}

/// The microphone for the computer, which the USB interrupt serves. Nothing here waits for samples, or uses the heap but
/// to make and to drop it. The app comes first: while it listens, the computer cannot.
pub(crate) struct ForComputer(());
impl ForComputer {
    pub fn new() -> ForComputer {
        let mut ring = Some(new_ring());
        with(|s| core::mem::swap(&mut s.spare, &mut ring));
        ForComputer(())
    }
    /// Takes `samples` if there are that many, else none. Starts the microphone if it is off; it goes off by itself when
    /// this has not been called for `PATIENCE`. An error if it does not start.
    pub fn read(&mut self, rate: u32, samples: &mut [i16]) -> Result<bool, TimedOut> {
        with(|s| {
            s.heard = Some(Instant::now());
            if s.listener == Listener::Nobody && s.spare.is_some() {
                s.ring = s.spare.take();
                if let Err(e) = s.begin(rate, Listener::Computer) {
                    s.spare = s.ring.take();
                    return Err(e);
                }
            }
            let enough = s.listener == Listener::Computer && s.waiting() >= samples.len();
            Ok(enough && s.take(samples) == samples.len())
        })
    }
    /// Samples that wait, and how many come at once; `None` while the microphone is off or the app's.
    pub fn waiting(&self) -> Option<(usize, usize)> {
        with(|s| (s.listener == Listener::Computer).then(|| (s.waiting(), 2 * s.words)))
    }
    pub fn stop(&mut self) {
        with(State::stop_computer)
    }
    /// The computer takes what the microphone gives, now, or no more. Whether the app shows it.
    pub fn listens(&mut self, on: bool) -> bool {
        with(|s| {
            s.sign.asked = on.then(Instant::now);
            s.sign.drawn
        })
    }
}
impl Drop for ForComputer {
    fn drop(&mut self) {
        let _ring = with(|s| {
            s.stop_computer();
            s.sign.asked = None;
            s.spare.take()
        });
    }
}

/// What tells the people in the room that the computer listens
struct Sign {
    /// The computer had the sound input open and not muted
    asked: Option<Instant>,
    drawn: bool,
}
impl Sign {
    fn wanted(&self) -> bool {
        // Longer than the microphone takes to go off by itself
        self.asked.is_some_and(|t| t.elapsed() < Micros(2 * PATIENCE.0))
    }
}
/// Whether the picture must be drawn again: the computer has begun to listen or has ended, and [`draw_sign`] was not
/// called since.
pub fn sign_is_due() -> bool {
    with(|s| s.sign.wanted() != s.sign.drawn)
}
/// Draws the sign that the microphone is on in the top right corner, if the computer listens. It hears nothing before
/// this was called, so show the picture at once.
pub fn draw_sign<D: DrawTarget<Color = Rgb565>>(on: &mut D) -> Result<(), D::Error> {
    const TEXT: &str = "MIC ON";
    const SIZE: Size = Size::new(9 * TEXT.len() as u32 + 10, 23);
    if !with(|s| s.sign.wanted()) {
        with(|s| s.sign.drawn = false);
        return Ok(());
    }
    let screen = on.bounding_box();
    let corner = screen.top_left + Point::new(screen.size.width as i32 - SIZE.width as i32, 0);
    on.fill_solid(&Rectangle::new(corner, SIZE), Rgb565::RED)?;
    let style = MonoTextStyle::new(&FONT_9X15_BOLD, Rgb565::WHITE);
    Text::with_baseline(TEXT, corner + Point::new(5, 4), style, Baseline::Top).draw(on)?;
    with(|s| s.sign.drawn = true);
    Ok(())
}
