//! The camera's sound on this computer's output.
use cpal::traits::{DeviceTrait, HostTrait, StreamTrait};
use cpal::{FromSample, SampleFormat, SizedSample, Stream, StreamConfig};
use std::collections::VecDeque;
use std::sync::{Arc, Mutex, PoisonError};

/// Sound kept waiting, in seconds, so that none is missing when the emulator is a moment late
const LEAD: f64 = 0.06;
/// More than this is dropped
const MOST: f64 = 3.0;
/// By how much the sound may go faster or slower to keep `LEAD`: this computer's two clocks are not the same
const TRIM: f64 = 0.003;

#[derive(Clone)]
pub struct Sound(Arc<Mutex<Queue>>);

struct Queue {
    samples: VecDeque<f32>,
    /// Samples a second of `samples`, and of the output
    rate: f64,
    output: f64,
    /// Part of the camera's speed: slower, the sound goes on at a lower pitch, without gaps
    speed: f64,
    /// Where the output is between the first two samples
    at: f64,
    /// Output samples still to wait before the sound begins; `None` while it plays
    wait: Option<u32>,
    last: f32,
    /// The fewest samples that waited in this second, the output samples left of it, and what follows from the last one
    fewest: usize,
    left: u32,
    trim: f64,
}

impl Queue {
    fn new(output: u32) -> Self {
        Queue {
            samples: VecDeque::new(),
            rate: 16000.0,
            output: f64::from(output),
            speed: 1.0,
            at: 0.0,
            wait: Some((LEAD * f64::from(output)) as u32),
            last: 0.0,
            fewest: usize::MAX,
            left: output,
            trim: 1.0,
        }
    }

    fn next(&mut self) -> f32 {
        if self.samples.len() < 2 {
            self.samples.clear();
            self.wait = Some((LEAD * self.output) as u32);
            (self.fewest, self.left, self.at) = (usize::MAX, self.output as u32, 0.0);
        } else if let Some(n) = &mut self.wait {
            *n -= 1;
            if *n == 0 {
                self.wait = None;
            }
        }
        if self.wait.is_some() {
            self.last *= 0.995; // no click
            return self.last;
        }
        let (a, b) = (self.samples[0], self.samples[1]);
        self.last = a + (b - a) * self.at as f32;
        self.at += self.rate / self.output * self.speed * self.trim;
        let whole = (self.at as usize).min(self.samples.len());
        self.samples.drain(..whole);
        self.at -= whole as f64;

        self.fewest = self.fewest.min(self.samples.len());
        self.left -= 1;
        if self.left == 0 {
            let off = self.fewest as f64 / self.rate / LEAD - 1.0;
            self.trim = 1.0 + TRIM * off.clamp(-1.0, 1.0);
            (self.fewest, self.left) = (usize::MAX, self.output as u32);
        }
        self.last
    }
}

impl Sound {
    fn with<T>(&self, f: impl FnOnce(&mut Queue) -> T) -> T {
        f(&mut self.0.lock().unwrap_or_else(PoisonError::into_inner))
    }
    /// More samples, from -1 to 1, `rate` of them a second
    pub fn give(&self, samples: impl ExactSizeIterator<Item = f32>, rate: f64) {
        if samples.len() == 0 || rate == 0.0 {
            return;
        }
        self.with(|q| {
            q.rate = rate;
            q.samples.extend(samples);
            let extra = q.samples.len().saturating_sub((MOST * rate) as usize);
            q.samples.drain(..extra);
        })
    }
    pub fn set_speed(&self, speed: f64) {
        self.with(|q| q.speed = speed.max(0.05))
    }
}

/// Opens the computer's sound output. It plays for as long as the stream is kept.
pub fn open() -> Result<(Sound, Stream), String> {
    let device = cpal::default_host()
        .default_output_device()
        .ok_or("no output device")?;
    let config = device.default_output_config().map_err(|e| e.to_string())?;
    let format = config.sample_format();
    let config: StreamConfig = config.into();
    let sound = Sound(Arc::new(Mutex::new(Queue::new(config.sample_rate))));
    let stream = match format {
        SampleFormat::F32 => stream::<f32>(&device, config, sound.clone()),
        SampleFormat::I16 => stream::<i16>(&device, config, sound.clone()),
        SampleFormat::I32 => stream::<i32>(&device, config, sound.clone()),
        f => return Err(format!("output in the format {f}")),
    };
    let stream = stream.map_err(|e| e.to_string())?;
    stream.play().map_err(|e| e.to_string())?;
    Ok((sound, stream))
}

fn stream<T: SizedSample + FromSample<f32>>(
    device: &cpal::Device,
    config: StreamConfig,
    sound: Sound,
) -> Result<Stream, cpal::Error> {
    let channels = config.channels as usize;
    let fill = move |out: &mut [T], _: &cpal::OutputCallbackInfo| {
        sound.with(|q| {
            for frame in out.chunks_mut(channels) {
                frame.fill(T::from_sample(q.next()));
            }
        })
    };
    let trouble = |e: cpal::Error| {
        // A moment without sound, as when the computer is busy, is heard and needs no words
        if e.kind() != cpal::ErrorKind::Xrun {
            eprintln!("sound: {e}")
        }
    };
    device.build_output_stream(config, fill, trouble, None)
}

#[cfg(test)]
mod tests {
    use super::*;

    /// A second of a rising line at 16000 samples a second, given in pieces of 2048 as the camera's DMA does
    fn play(speed: f64) -> Vec<f32> {
        let mut q = Queue::new(48000);
        let mut out = vec![];
        q.speed = speed;
        for k in 0..8 {
            q.samples
                .extend((0..2048).map(|i| (k * 2048 + i) as f32 / 16384.0));
            out.extend((0..(2048.0 * 3.0 / speed) as usize).map(|_| q.next()));
        }
        out
    }

    #[test]
    fn without_gaps() {
        for speed in [1.0, 0.6] {
            let out = play(speed);
            let begun = out.iter().position(|v| *v > 0.0).unwrap();
            assert!(begun.abs_diff(2880) < 5, "{begun}");
            let step = speed as f32 / 3.0 / 16384.0;
            for v in out[begun..].windows(2) {
                let d = v[1] - v[0];
                assert!((d - step).abs() < step * 0.05, "{d} for {step}");
            }
        }
    }

    /// Of a sound that stops nothing stays behind, and the next one plays to its end.
    #[test]
    fn short_sounds() {
        let mut q = Queue::new(48000);
        for _ in 0..2 {
            q.samples.extend([0.5; 100]);
            let loud = (0..10000).filter(|_| q.next() == 0.5).count();
            assert!(loud.abs_diff(300) < 10, "{loud}");
            assert!(q.last.abs() < 1e-3);
        }
    }
}
