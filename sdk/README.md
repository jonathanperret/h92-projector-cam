# Rust SDK

Write apps for the camera in Rust alone. An app has the whole camera: the stock firmware does not run
beside it. The flash is not changed, and a restart brings the stock firmware back.

```rust
#![no_std]
#![no_main]
use h92::prelude::*;

h92::entry!(main);

fn main(mut h: H92) {
    h.screen.clear(Rgb565::BLUE).ok();
    h.screen.show().unwrap();
    while h.keys.wait() != Key::Ok {}
}
```

When `main` returns, the camera restarts. Holding the power key for 3 seconds does the same in any
app.

## Building and running

Needs [rustup](https://rustup.rs), which fetches the toolchain of
[rust-toolchain.toml](rust-toolchain.toml) by itself. In this folder:

```sh
cargo build --release --example hello
cargo run --release --example hello                # in the emulator
cargo run --release --example hello -- --camera    # on the camera
```

An app is an ELF file, as cargo makes it, linked at address 0:
`target/armv4t-none-eabi/release/examples/hello`.

To run it on the camera, the camera needs the
[USB patch](../docs/notes/firmware.md#unlocking-the-usb-memory-commands), a card in it, and the
[broker](../README.md#tools) running.

### Without sound

With the feature `mute` of the crate `h92`, off by default, an app runs as usual, with the same
timings, but **the loudspeaker stays silent**: the converter gets only zeros, at volume 0, and its
last stage is never switched on, whatever the app asks of `h.sound` or of the drivers. Only an app
that writes the sound output's registers by itself could go around it.

```sh
cargo run --release --example sound --features h92/mute -- --camera
```

The section `.h92.sound` of the ELF file says how an app was built: it holds `mute` or `sound`.

An app that plays nothing leaves the sound output alone, muted or not.

### Checking the drivers on the camera

The example `check` tries the timers, the clocks, the I2C and the microphone, one after the other,
in about 10 seconds. It plays nothing, sets no clock and writes nothing to the flash. Each line on the
screen starts with `ok` or `NO` and ends with what is expected.

```sh
cargo run --release --example check --features h92/mute -- --camera
```

Hum while it asks for it. Below each result of the microphone, a line gives the lowest and the
highest sample, the mean, the number of jumps from one end of the range to the other (`j`) and of
blocks of 10 ms equal to one of the two next (`t`). On the camera the mean is far from both ends, a
higher gain gives a wider range, and `j` and `t` are 0. In the emulator `t` is 98, since its tone
comes back every millisecond.

## Crates

| Crate | What it holds | Described in |
|---|---|---|
| [h92](h92) | The camera: start-up, screen, keys, projector, and what else is on its board | [hardware/camera](../docs/hardware/camera) |
| [gpcv2247f](gpcv2247f) | The chip: one module for each peripheral | [hardware/soc](../docs/hardware/soc) |

A picture held in rows (`screen::Rows`) goes to the screen with `h.screen.show_rows`, turned by the
chip in 2.7 ms ([example](h92/examples/rows.rs)). `h.images` reads and makes JPEG files with the
chip's codec, and changes the size of pictures ([example](h92/examples/jpeg.rs)).

`h.sensor` gives live pictures of 320 x 240 for the screen ([example](h92/examples/viewfinder.rs))
and photos of 960 x 720 or 1280 x 720 as JPEG files ([example](h92/examples/photo.rs)). Exposure and
white balance follow the pictures, or are set by hand. The sensor is on the bus of `h.i2c`, which its
functions borrow for the time of a call.

[check_pictures](h92/examples/check_pictures.rs) tells whether all this works on the camera: aim it
at something lit that does not move.

```sh
cargo run --release --example check_pictures --features h92/mute -- --camera
```

The drivers fit the usual crates: the screen is a `DrawTarget` of
[embedded-graphics](https://docs.rs/embedded-graphics), pins and delays are those of
[embedded-hal](https://docs.rs/embedded-hal). There is a heap: `alloc` works.

## For those who change the SDK

- [stock.rs](h92/src/sensor/stock.rs), what the stock firmware writes to start the image sensor, is
  made by [camera_writes.py](../tools/camera_writes.py): change the script, not the file.
- A driver takes its peripheral's token from `Peripherals`, so that nothing is used twice. Register
  addresses go in [regs.rs](gpcv2247f/src/regs.rs), with the names of the hardware reference.
- **Every wait has a limit** (`Reg::wait_set`, `time::wait_until`) and returns `TimedOut` or the
  driver's own error.
- **DMA and the cache.** DMA wants `mem::bus_address`. Call `cache::drain` before it reads, and
  `cache::invalidate` after it has written; buffers it writes are aligned to 16 bytes, in address and
  in length. The emulator has no cache, so it does not show a mistake here.
- Interrupt handlers are plain functions, given to `interrupt::listen`. State shared with them is in
  a `critical_section::Mutex`: this processor has no atomic instructions.
- What does not touch registers has unit tests. They run on the computer, from the repository's main
  folder, where this folder's cargo settings do not apply:
  `cargo test --manifest-path sdk/Cargo.toml --target-dir sdk/target/host --lib`
- [tests](tests) runs the examples in the emulator, and looks at what comes out. In that folder:
  `cargo test --release`
