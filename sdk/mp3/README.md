# mp3

Decodes MP3 (MPEG-1, 2 and 2.5 audio, layer 3) with integers only, in safe Rust without heap or
panics. `Decoder::frame` turns a frame into samples of 16 bits, `next` finds the frames in a part of
a file, `Length` tells how long it plays.

```rust
let mut decoder = Box::new(mp3::Decoder::new());                // 27 KiB
match mp3::next(data, last, known.as_ref()) {                   // a part of a file, 3 KiB or more
    mp3::Next::Frame { skip, header } => {
        decoder.frame(&data[skip..], &mut out);                 // left and right in turn
        let samples = header.samples() * header.channels as usize;
    }
    mp3::Next::Skip(n) => {}                                    // go on n bytes further
    mp3::Next::End => {}
}
```

- All sample rates (8 to 48 kHz), mono, stereo and joint stereo, constant and variable bit rates. A
  free bit rate, which hardly any file has, is not decoded.
- Tags are left out: ID3 before the sound, anything behind it. After damage the next sound frame is
  found.
- After a jump in the file, call `reset`. The first frames may then give silence, since a frame can
  use up to 511 bytes of those before it.

## Cost

For a second of sound, in a simulation of the ARM7TDMI's cycles where every access hits the cache:

| Sound | Cycles | Of 144 MHz |
|---|---|---|
| 44.1 kHz stereo, 128 kbit/s | 43.5 million | 30 % |
| 44.1 kHz stereo, 320 kbit/s | 48.3 million | 34 % |
| 22.05 kHz mono | 11.9 million | 8 % |

With 16 KiB of cache about 0.2 million accesses a second miss it, which adds to this. The code and
its tables take about 40 KiB.

## Origin and licence

This is pvmp3, which PacketVideo wrote and Android used
([frameworks/av](https://android.googlesource.com/platform/frameworks/av/), in
`media/module/codecs/mp3dec`), under the Apache License, Version 2.0: see [NOTICE](NOTICE). Unlike
the rest of this repository, this folder stays under that licence.

Changed from the original:

- Written in Rust. Each module names the files that it comes from.
- The bits of the main data are read from a ring of 32-bit words, not of bytes.
- Left out: the equalizer, the check of the CRC, and the search for frames. [file.rs](src/file.rs)
  is new.
- Some errors are corrected. But for the last one, they concern things that common encoders do not
  make:
  - A granule may name more scale factor bands than there are. The original reads past its table.
  - Mixed blocks: the first band's scale factor counts too. At 8 kHz the long part has 4 subbands,
    not 2.
  - MPEG-1 intensity stereo: the last band is left alone if the right channel reaches it, and if the
    band before it is not for intensity stereo.
  - MPEG-2 intensity stereo: the last short band's position, and positions of a right channel with
    other blocks than the left one, came from memory used for something else.
  - A frame that lacks earlier bytes gives silence in its second granule too, not noise.

[original.patch](original.patch) makes the same corrections in the original. With it, every sample is
the same as the original's.

## Tests

`cargo test --release --test mp3` in [tests](../tests) decodes files and random streams, and compares
the checksums of the samples with the original's. `FUZZ_SECONDS=60` before it makes the run with
damaged files longer. To compare every sample with the original itself, download it, then in its
folder:

```sh
patch -p1 < /path/to/sdk/mp3/original.patch
clang++ -O2 -fwrapv -shared -fPIC "-DOSCL_UNUSED_ARG(x)=(void)(x)" -Iinclude -Isrc src/*.cpp -o pvmp3.dylib
```

and `PVMP3=/path/to/pvmp3.dylib cargo test --release --test mp3 -- --ignored --nocapture`.
