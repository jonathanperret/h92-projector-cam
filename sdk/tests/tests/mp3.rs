//! The MP3 decoder against the original, pvmp3: what the original makes of these streams is kept here as checksums.
//!
//! To compare every sample with the original itself, make a library of it as sdk/mp3/README.md says, and
//! `PVMP3=/path/to/pvmp3.dylib cargo test --release --test mp3 -- --ignored --nocapture`. This also prints the checksums.

use mp3::{Decoded, Decoder, Header, LONGEST, Length, Next};
use std::time::{Duration, Instant};

/// Made with LAME from a sound of our own of 0.6 s
const FILES: [(&str, u64); 8] = [
    ("44k-stereo", 0xC9AA_7604_1C76_09C3),
    ("48k-joint-vbr", 0xC0C6_6ADB_C5DF_F24F),
    ("32k-mono-crc", 0xB799_1469_8F67_F41E),
    ("22k-joint", 0x860C_5473_9FF1_2204),
    ("24k-stereo-vbr", 0x8945_DD80_035C_0E1D),
    ("16k-mono-tags", 0x6F80_4A5B_4A51_D186),
    ("11k-joint", 0xCE1A_703E_43A4_7B04),
    ("8k-mono", 0xA310_EF3C_03E2_952C),
];
/// Of 40 random streams for each version (MPEG-1, 2, 2.5) and mode (stereo, joint, mono)
const RANDOM: [[u64; 3]; 3] = [
    [0xE4DB_A447_FD2F_03F9, 0xB5AF_D7DD_6F67_D046, 0xC844_6DA9_C625_3D9F],
    [0x1F23_2BD8_4F07_7EF8, 0xED70_AEBD_7F75_F51B, 0x216B_958D_E1E0_43F5],
    [0x5C34_7329_DDC6_DB1C, 0x406C_35E9_9C08_61D3, 0x2DE0_35C3_BB18_CCD4],
];

fn file(name: &str) -> Vec<u8> {
    std::fs::read(format!("{}/tests/mp3/{name}.mp3", env!("CARGO_MANIFEST_DIR"))).unwrap()
}

/// FNV-1a
fn checksum(samples: &[i16], sum: u64) -> u64 {
    let bytes = samples.iter().flat_map(|s| s.to_le_bytes());
    bytes.fold(sum, |sum, b| (sum ^ b as u64).wrapping_mul(0x100_0000_01B3))
}
const EMPTY: u64 = 0xCBF2_9CE4_8422_2325;

/// The frames of a file read in parts of 3 KiB, as a player does: where, and which
fn frames(data: &[u8]) -> Vec<(usize, &[u8])> {
    let (mut at, mut all, mut known) = (0, vec![], None);
    while at < data.len() {
        let end = (at + 3072).min(data.len());
        match mp3::next(&data[at..end], end == data.len(), known.as_ref()) {
            Next::Frame { skip, header } => {
                at += skip;
                all.push((at, &data[at..at + header.bytes]));
                at += header.bytes;
                known = Some(header);
            }
            Next::Skip(0) => panic!("no way on from {at}"),
            Next::Skip(n) => at += n,
            Next::End => break,
        }
    }
    all
}

struct Random(u64);
impl Random {
    fn next(&mut self) -> u32 {
        self.0 ^= self.0 << 13;
        self.0 ^= self.0 >> 7;
        self.0 ^= self.0 << 17;
        (self.0.wrapping_mul(0x2545_F491_4F6C_DD1D) >> 32) as u32
    }
    fn below(&mut self, n: u32) -> u32 {
        self.next() % n
    }
    fn one_in(&mut self, n: u32) -> bool {
        self.below(n) == 0
    }
}

struct Writer {
    bytes: Vec<u8>,
    at: usize,
}
impl Writer {
    fn put(&mut self, bits: u32, value: u32) {
        for i in (0..bits).rev() {
            self.bytes[self.at / 8] |= ((value >> i & 1) as u8) << (7 - self.at % 8);
            self.at += 1;
        }
    }
}

/// Frames that say sound things of random main data: all kinds of blocks, tables, scale factors and stereo, more than encoders use
fn random_stream(seed: u64, version: usize, mode: usize) -> Vec<Vec<u8>> {
    let r = &mut Random(seed.wrapping_mul(0x9E37_79B9_7F4A_7C15) | 1);
    let mpeg1 = version == 0;
    let (rate, checked) = (r.below(3), r.one_in(4));
    // How many of the blocks are short, how loud, how many values
    let (shorts, loudness, few) = (r.below(4), 40 + r.below(120), r.one_in(2));
    let short_right = r.one_in(2);
    let mut spare = 0;
    let mut stream = vec![];
    for _ in 0..12 {
        let head = 0xFFE2_0000
            | [3, 2, 0][version] << 19
            | (!checked as u32) << 16
            | (1 + r.below(14)) << 12
            | rate << 10
            | r.below(2) << 9
            | [0, 1, 3][mode] << 6
            | r.below(4) << 4;
        let header = Header::new(head.to_be_bytes()).unwrap();
        let channels = header.channels as u32;
        let mut w = Writer {
            bytes: vec![0; header.bytes],
            at: 0,
        };
        w.put(32, head);
        if checked {
            w.put(16, r.next());
        }
        let side = match (mpeg1, channels) {
            (true, 2) => 32,
            (false, 1) => 9,
            _ => 17,
        };
        let main = (header.bytes - w.at / 8) as u32 - side;
        let most = if mpeg1 { 511 } else { 255 };
        let back = match r.below(200) {
            // More than there is
            0 => most,
            1..70 => r.below(spare.min(most) + 1),
            _ => spare.min(most),
        };
        let mut left = (main + back) * 8;
        w.put(if mpeg1 { 9 } else { 8 }, back);
        w.put(if !mpeg1 { channels } else { 7 - 2 * channels }, 0);
        if mpeg1 {
            for _ in 0..channels {
                w.put(4, if r.one_in(2) { r.next() } else { 0 });
            }
        }
        for _ in 0..if mpeg1 { 2 } else { 1 } {
            let block = |r: &mut Random| if r.below(4) < shorts { 1 + r.below(3) } else { 0 };
            let (both, mixed) = (block(r), r.below(2));
            for channel in 0..channels {
                let block = if r.one_in(20) { block(r) } else { both };
                let most = if short_right && channel == 1 { 150 } else { 4095 };
                let bits = r.below(left.min(most) + 1);
                left -= bits;
                w.put(12, bits);
                let values = if few { 60 } else { 289 };
                w.put(
                    9,
                    if r.one_in(100) {
                        r.next()
                    } else {
                        r.below(values).min(bits / 4)
                    },
                );
                w.put(8, if r.one_in(50) { r.next() } else { loudness + r.below(40) });
                w.put(if mpeg1 { 4 } else { 9 }, r.next());
                let table = |r: &mut Random| if r.one_in(4) { r.below(32) } else { r.below(16) };
                w.put(1, (block != 0) as u32);
                if block != 0 {
                    w.put(2, block);
                    w.put(1, mixed);
                    (0..2).for_each(|_| w.put(5, table(r)));
                    w.put(9, r.next());
                } else {
                    (0..3).for_each(|_| w.put(5, table(r)));
                    w.put(7, r.next());
                }
                w.put(if mpeg1 { 3 } else { 2 }, r.next());
            }
        }
        (0..main).for_each(|_| w.put(8, r.next()));
        spare = left / 8;
        stream.push(w.bytes);
    }
    stream
}

/// All streams, by name, with the checksum of the original's samples
fn streams() -> Vec<(String, u64, Vec<Vec<u8>>)> {
    let mut all = vec![];
    for (name, sum) in FILES {
        let data = file(name);
        all.push((
            name.into(),
            sum,
            frames(&data).into_iter().map(|(_, f)| f.to_vec()).collect(),
        ));
    }
    for (version, sums) in RANDOM.iter().enumerate() {
        for (mode, sum) in sums.iter().enumerate() {
            let seeds = (0..40).map(|i| (version * 1000 + mode * 100 + i) as u64);
            let frames = seeds.flat_map(|seed| random_stream(seed, version, mode)).collect();
            all.push((format!("random {version} {mode}"), *sum, frames));
        }
    }
    all
}

#[test]
fn sounds_like_the_original() {
    let mut decoder = Box::new(Decoder::new());
    for (name, expected, frames) in streams() {
        decoder.reset();
        let (mut sum, mut loud) = (EMPTY, 0);
        for frame in &frames {
            let header = Header::new(*frame.first_chunk().unwrap()).unwrap();
            let mut out = [0; 2304];
            decoder.frame(frame, &mut out).unwrap();
            let out = &out[..header.samples() * header.channels as usize];
            sum = checksum(out, sum);
            loud += out.iter().filter(|s| s.unsigned_abs() > 100).count();
        }
        assert!(loud > 1000, "{name} is silent");
        assert_eq!(sum, expected, "{name}: {sum:#018x}");
    }
}

/// Whatever the bytes are: no panic, no endless loop, and a way on
#[test]
fn damaged_files_do_no_harm() {
    let seconds = std::env::var("FUZZ_SECONDS").map_or(5, |s| s.parse().unwrap());
    let end = Instant::now() + Duration::from_secs(seconds);
    let files = FILES.map(|(name, _)| file(name));
    let r = &mut Random(1);
    let mut decoder = Box::new(Decoder::new());
    let mut decoded = 0;
    while Instant::now() < end {
        let mut data = files[r.below(8) as usize].clone();
        for _ in 0..r.below(30) {
            let at = r.below(data.len() as u32) as usize;
            let to = (at + r.below(300) as usize).min(data.len());
            match r.below(4) {
                0 => data[at] ^= 1 << r.below(8),
                1 => data[at..to].iter_mut().for_each(|b| *b = r.next() as u8),
                2 => drop(data.drain(at..to)),
                _ => data.truncate(data.len() - r.below(50) as usize),
            }
            if data.len() < 100 {
                break;
            }
        }
        let started = Instant::now();
        for (_, frame) in frames(&data) {
            decoded += decoder.frame(frame, &mut [0; 2304]).is_some() as u32;
            Length::new(frame).unwrap().seconds(r.next());
        }
        // Frames that begin anywhere and are cut, and too little room
        for _ in 0..20 {
            let at = r.below(data.len() as u32) as usize;
            let to = (at + r.below(LONGEST as u32) as usize).min(data.len());
            decoder.frame(&data[at..to], &mut vec![0; r.below(2305) as usize]);
            Length::new(&data[at..to]);
            mp3::next(&data[at..to], r.one_in(2), None);
        }
        assert!(started.elapsed() < Duration::from_secs(2));
    }
    assert!(decoded > 1000);
}

#[test]
fn finds_the_frames_and_the_length() {
    for (name, _) in FILES {
        let data = file(name);
        let frames = frames(&data);
        let header = Header::new(*frames[0].1.first_chunk().unwrap()).unwrap();
        // One right after the other
        for pair in frames.windows(2) {
            assert_eq!(pair[0].0 + pair[0].1.len(), pair[1].0, "{name}");
        }
        let length = Length::new(frames[0].1).unwrap();
        // LAME puts its count into the first frame, if it fits
        let count = frames.len() - length.told.is_some() as usize;
        assert!(length.told.is_none_or(|n| n as usize == count), "{name}: {length:?}");
        assert_eq!(
            length.told.is_none(),
            ["16k-mono-tags", "8k-mono"].contains(&name),
            "{name}"
        );
        // 0.6 s, and what an encoder adds
        let seconds = count as f32 * header.samples() as f32 / header.sample_rate as f32;
        assert!((0.6..0.85).contains(&seconds), "{name}: {seconds} s");
        // Rubbish before and after
        let around = [&[0xFF; 5000][..], &data, &[0xFF, 0xFB, 0x90, 0, 1, 2, 3]].concat();
        assert_eq!(self::frames(&around).len(), frames.len(), "{name}");
    }
    let length = |told, bit_rate| Length {
        told,
        ..Length::new(&header_only(bit_rate)).unwrap()
    };
    assert_eq!(length(None, 9).seconds(16_000 * 60), 60);
    assert_eq!(length(Some(2297), 9).seconds(1), 60);
}
/// Of a frame of 44.1 kHz
fn header_only(bit_rate: u8) -> [u8; 4] {
    [0xFF, 0xFB, bit_rate << 4, 0]
}

#[test]
fn a_jump_gives_silence_first() {
    let data = file("48k-joint-vbr");
    let frames = frames(&data);
    let mut decoder = Decoder::new();
    let all: Vec<_> = frames
        .iter()
        .map(|(_, f)| decoder.frame(f, &mut [0; 2304]).unwrap())
        .collect();
    assert!(all.iter().all(|d| *d == Decoded::Sound));
    decoder.reset();
    let mut out = [1; 2304];
    let after: Vec<_> = frames[10..]
        .iter()
        .map(|(_, f)| decoder.frame(f, &mut out).unwrap())
        .collect();
    assert_eq!(after.last(), Some(&Decoded::Sound));
}

/// The original's interface
mod original {
    use std::ffi::{CString, c_char, c_int, c_void};
    #[repr(C)]
    pub struct External {
        input: *const u8,
        length: i32,
        used: i32,
        frame: u32,
        equalizer: i32,
        most: i32,
        channels: i16,
        version: i16,
        rates: [i32; 2],
        samples: i32,
        check: i32,
        bits: u32,
        output: *mut i16,
    }
    unsafe extern "C" {
        fn dlopen(path: *const c_char, flags: c_int) -> *mut c_void;
        fn dlsym(library: *mut c_void, name: *const c_char) -> *mut c_void;
    }
    pub struct Original {
        reset: extern "C" fn(*mut u64),
        frame: extern "C" fn(*mut External, *mut u64) -> c_int,
        memory: Vec<u64>,
    }
    impl Original {
        pub fn new(path: &str) -> Self {
            // SAFETY: the functions of pvmp3decoder_api.h, in the library that the caller names
            unsafe {
                let name = |s: &str| CString::new(s).unwrap();
                let library = dlopen(name(path).as_ptr(), 2);
                assert!(!library.is_null(), "{path}");
                let symbol = |s| {
                    let symbol = dlsym(library, name(s).as_ptr());
                    assert!(!symbol.is_null(), "{s}");
                    symbol
                };
                type Init = extern "C" fn(*mut External, *mut u64);
                let init = std::mem::transmute::<*mut c_void, Init>(symbol("pvmp3_InitDecoder"));
                let mut memory = vec![0; 8192];
                init(&mut std::mem::zeroed(), memory.as_mut_ptr());
                Original {
                    reset: std::mem::transmute::<*mut c_void, extern "C" fn(*mut u64)>(symbol("pvmp3_resetDecoder")),
                    frame: std::mem::transmute::<*mut c_void, extern "C" fn(*mut External, *mut u64) -> c_int>(symbol(
                        "pvmp3_framedecoder",
                    )),
                    memory,
                }
            }
        }
        pub fn reset(&mut self) {
            (self.reset)(self.memory.as_mut_ptr());
        }
        /// How many samples, or `None`: an error
        pub fn frame(&mut self, frame: &[u8], out: &mut [i16; 2304]) -> Option<usize> {
            // SAFETY: all zeros are allowed
            let mut e: External = unsafe { std::mem::zeroed() };
            let input = [frame, &[0; 16]].concat();
            (e.input, e.length, e.most) = (input.as_ptr(), frame.len() as i32, frame.len() as i32);
            (e.output, e.samples) = (out.as_mut_ptr(), 2304);
            let error = (self.frame)(&mut e, self.memory.as_mut_ptr()) as u8;
            (error == 0).then_some(e.samples as usize)
        }
    }
}

#[test]
#[ignore = "needs a library of the original"]
fn every_sample_as_the_original() {
    let mut original = original::Original::new(&std::env::var("PVMP3").expect("PVMP3: path to the library"));
    let mut decoder = Box::new(Decoder::new());
    let mut compare = |name: &str, frames: &[Vec<u8>]| {
        original.reset();
        decoder.reset();
        let mut sum = EMPTY;
        for (i, frame) in frames.iter().enumerate() {
            let (mut ours, mut theirs) = ([0; 2304], [0; 2304]);
            let some = decoder.frame(frame, &mut ours).is_some();
            let samples = original.frame(frame, &mut theirs);
            assert_eq!(some, samples.is_some(), "{name}, frame {i}");
            assert!(ours == theirs, "{name}, frame {i}");
            sum = checksum(&theirs[..samples.unwrap_or(0)], sum);
        }
        sum
    };
    for (name, _, frames) in streams() {
        println!("{name}: {:#018x}", compare(&name, &frames));
    }
    let end = Instant::now() + Duration::from_secs(60);
    let mut seed = 1_000_000;
    while Instant::now() < end {
        seed += 1;
        let mut stream = random_stream(seed, seed as usize % 3, seed as usize / 3 % 3);
        // Every other one with wrong bits after the header
        if seed & 1 != 0 {
            let r = &mut Random(seed);
            for _ in 0..r.below(20) {
                let frame = &mut stream[r.below(12) as usize];
                let at = 4 + r.below(frame.len() as u32 - 4) as usize;
                frame[at] ^= 1 << r.below(8);
            }
        }
        compare(&format!("random stream {seed}"), &stream);
    }
    println!("and {} random streams", seed - 1_000_000);
}
