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

## Crates

| Crate | What it holds | Described in |
|---|---|---|
| [h92](h92) | The camera: start-up, screen, keys, projector, and what else is on its board | [hardware/camera](../docs/hardware/camera) |
| [gpcv2247f](gpcv2247f) | The chip: one module for each peripheral | [hardware/soc](../docs/hardware/soc) |

The drivers fit the usual crates: the screen is a `DrawTarget` of
[embedded-graphics](https://docs.rs/embedded-graphics), pins and delays are those of
[embedded-hal](https://docs.rs/embedded-hal). There is a heap: `alloc` works.

## The card's blocks

`h.card.start()?` finds the card, `h.card.read_blocks(number, &mut buffer)?` and `write_blocks` move
blocks of 512 bytes. The calls return when the card is done. A card that was taken out gives `Gone`,
an empty slot `NoCard`.

## A serial port on the computer

```rust
let mut serial = h.usb.serial();
h92::usb::print_too(true);              // println! goes to the computer too
let n = serial.read(&mut buffer);       // 0 if nothing has come
serial.write(&buffer[..n]);             // how much found room
```

The camera is then a USB serial port, which needs no driver: `/dev/cu.usbmodem...` on macOS,
`/dev/ttyACM0` on Linux. Nothing waits for the computer; while nobody reads, the last 4 KiB of
printed text are kept.

**The next app, without touching the camera**: open the port at 1200 bauds and close it
(`stty -f /dev/cu.usbmodem... 1200`), and the stock firmware's disk comes back, ready to be sent
another app. Tested in the emulator only.

The camera identifies itself as `1209:0001`, which [pid.codes](https://pid.codes/1209/0001/) keeps for
tests of one's own. A device that is given to others needs an identity of its own.

## A disk of the computer

`h.usb.disk(&mut h.card, || h.keys.poll().is_some())` shows the card to the computer until it is
ejected or a key is pressed: [card_reader.rs](h92/examples/card_reader.rs). Anything made of blocks
of 512 bytes can take the card's place: implement `h92::usb::Blocks`. USB does one thing at a time,
the serial port or the disk.

## Other USB devices

`h.usb.bus(speed)` is the bus for any other class made for the crate
[usb-device](https://docs.rs/usb-device). The hardware has three bulk endpoints each way and three
interrupt endpoints to the computer; isochronous ones are not supported.

**At the start of every app the camera leaves the USB bus**, so that the computer sees the stock
firmware's disk go.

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
- Apps are tested in the emulator by [tests](tests), a crate for the computer: `cd sdk/tests && cargo test`. It needs
  the dumps. Apps made only for that are in [test-apps](test-apps).
