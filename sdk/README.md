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
last stage stays off, whatever the app asks of `h.sound` or of the drivers. Only an app that writes
the sound output's registers by itself could go around it.

```sh
cargo run --release --example sound --features h92/mute -- --camera
```

## Crates

| Crate | What it holds | Described in |
|---|---|---|
| [h92](h92) | The camera: start-up, screen, keys, projector, and what else is on its board | [hardware/camera](../docs/hardware/camera) |
| [h92-c](h92-c) | The camera for programs in C | [h92.h](h92-c/include/h92.h) |
| [gpcv2247f](gpcv2247f) | The chip: one module for each peripheral | [hardware/soc](../docs/hardware/soc) |

The drivers fit the usual crates: the screen is a `DrawTarget` of
[embedded-graphics](https://docs.rs/embedded-graphics), pins and delays are those of
[embedded-hal](https://docs.rs/embedded-hal). There is a heap: `alloc` works.

A picture held in rows (`screen::Rows`) goes to the screen with `h.screen.show_rows`, turned by the
chip in 2.7 ms ([example](h92/examples/rows.rs)).

## In C

[h92-c](h92-c) is the same for programs in C: a header, [h92.h](h92-c/include/h92.h), the common
functions of the C library, and a script that builds and runs.

```sh
python3 h92-c/build.py h92-c/examples/hello.c                 # makes target/c/hello/hello.elf
python3 h92-c/build.py h92-c/examples/hello.c --run           # and runs it in the emulator
python3 h92-c/build.py h92-c/examples/hello.c --run --camera  # or on the camera
```

It needs clang beside rustup; on a Mac, the one of Xcode's command line tools will do. Its
[README](h92-c/README.md) says more.

## For those who change the SDK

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
- [tests](tests) runs the examples, in Rust and in C, in the emulator, and looks at what comes out. In
  that folder: `cargo test --release`
