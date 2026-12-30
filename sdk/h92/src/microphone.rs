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
use alloc::boxed::Box;
use core::cell::RefCell;
use core::marker::PhantomData;
use critical_section::Mutex;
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

/// The two buffers that the DMA fills in turn. Read past the cache only.
#[repr(C, align(16))]
struct Blocks([[u32; MAX_BLOCK]; 2]);

struct State {
    mic: Option<Mic>,
    blocks: Blocks,
    words: usize,
    /// The block that is being filled
    now: usize,
    ring: Option<Box<[i16; ROOM]>>,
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
    ring: None,
    came: 0,
    gone: 0,
    lost: 0,
}));

fn with<R>(f: impl FnOnce(&mut State) -> R) -> R {
    critical_section::with(|cs| f(&mut STATE.borrow(cs).borrow_mut()))
}

/// The interrupt: a block is full.
fn block_full() {
    with(|s| {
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
        let ring = alloc::vec![0; ROOM].into_boxed_slice().try_into().ok();
        with(|s| {
            (s.came, s.gone, s.lost, s.now) = (0, 0, 0, 0);
            s.words = ((rate / BLOCKS_PER_SECOND / 2) as usize).next_multiple_of(4);
            s.ring = ring;
            let State { mic, blocks, words, .. } = s;
            let [a, b] = &mut blocks.0;
            match mic {
                // SAFETY: `block_full` reads a block only while the other is being filled
                Some(mic) => unsafe { mic.begin([a.as_mut_ptr(), b.as_mut_ptr()], *words, rate) },
                None => Err(TimedOut),
            }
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
            let taken = with(|s| {
                let Some(ring) = &s.ring else { return 0 };
                let taken = part.len().min(s.came.wrapping_sub(s.gone) as usize);
                for sample in &mut part[..taken] {
                    *sample = ring[s.gone as usize % ROOM];
                    s.gone = s.gone.wrapping_add(1);
                }
                taken
            });
            n += taken;
            if taken < part.len() {
                break;
            }
        }
        n
    }
    /// How many samples there are to read.
    pub fn len(&self) -> usize {
        with(|s| s.came.wrapping_sub(s.gone) as usize)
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
        let hz = gpcv2247f::clock::cpu_hz();
        hz as u64 * 1000 / 64 / (gpcv2247f::mic::pace(hz, self.rate) as u64 + 1)
    }
}
impl Drop for Listening<'_> {
    fn drop(&mut self) {
        let _ring = with(|s| {
            if let Some(mic) = &s.mic {
                mic.stop();
            }
            s.ring.take()
        });
    }
}
