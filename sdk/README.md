# H92 SDK, for apps in Rust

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

When `main` returns, the program that started the app comes back: the [launcher](#the-launcher), or
the camera restarts. Holding the power key for 3 seconds does the same in any app.

## Building and running

Needs [rustup](https://rustup.rs), which fetches the toolchain of
[rust-toolchain.toml](rust-toolchain.toml) by itself. In this folder:

```sh
cargo build --release --example hello
cargo run --release --example hello                # in the emulator, in a window
cargo run --release --example hello -- --camera    # on the camera
```

An app is an ELF file, as cargo makes it, linked at address 0:
`target/armv4t-none-eabi/release/examples/hello`.

The [emulator's web page](../emulator/README.md#the-pages-apps) offers all the apps of this folder
in a list. A new example or game must be added to it, in [apps.json](../emulator/apps.json).

To run it on the camera, the camera needs the
[USB patch](../docs/notes/firmware.md#unlocking-the-usb-memory-commands), a card in it, and the
[broker](../README.md#tools) running.

### From a project of your own

An app can live in its own folder or repository, with four files. Beside [rustup](https://rustup.rs)
it needs two programs, installed once, outside the app's folder: the emulator, `h92emu`, with cargo,
and the command `h92`, with [uv](https://docs.astral.sh/uv/):

```sh
cargo install --locked --git https://github.com/jonathanperret/h92-projector-cam h92emu
uv tool install "git+https://github.com/jonathanperret/h92-projector-cam#subdirectory=sdk/cli"
```

`pipx install` takes the same address as `uv tool install`. For the camera, `h92` also needs libusb:
`brew install libusb` on a Mac. Cargo fetches the H92 SDK itself from GitHub.

`Cargo.toml`:

```toml
[package]
name = "my-app"
version = "0.1.0"
edition = "2021"

[dependencies]
h92 = { git = "https://github.com/jonathanperret/h92-projector-cam" }

[profile.dev]
opt-level = 2           # the drivers' busy loops are too slow without

[profile.release]
opt-level = 2
lto = true
codegen-units = 1
debug = true
```

`rust-toolchain.toml`, the same version as [the H92 SDK's](rust-toolchain.toml):

```toml
[toolchain]
channel = "nightly-2026-12-20"
components = ["rust-src"]
profile = "minimal"
```

`.cargo/config.toml`:

```toml
[build]
target = "armv4t-none-eabi"

[unstable]
build-std = ["core", "alloc"]

[target.armv4t-none-eabi]
runner = "h92 run"
rustflags = ["-Clink-arg=-Tlink.x"]
```

`src/main.rs`: the program at the top of this page, for a start. The crate `h92` brings the linker
script `link.x` with it: there is nothing to copy.

`cargo build --release` makes `target/armv4t-none-eabi/release/my-app`.

**In the emulator**, in the app's folder:

```sh
cargo run --release                                            # in a window
cargo run --release -- --screen a.ppm                          # 5 seconds, the last picture in a file
cargo run --release -- --card-file level.bin --press 100M:1:15M  # a file on the card, a key pressed
```

[The window](../emulator/README.md#the-window) has the camera's picture, sound and keys, and
[a card that is kept](../emulator/README.md#the-windows-card) from run to run; a run without a
window gets a new card each time. On Linux the window needs ALSA's development package;
`--no-default-features` installs the emulator without the window.
`h92emu --help` lists the options; [its README](../emulator/README.md#command-line) says more. It
reads the dumps from Cargo's copy of the repository: after `cargo clean gc` or the like, install it
again with `--force`. The "App…" button of the
[emulator's page](https://code.jonathanperret.net/h92-projector-cam/) runs the ELF file too, in the
browser, and sends it nowhere.

**On the camera.** While an app of the H92 SDK runs there, it takes the next one by itself:

```sh
cargo run --release -- --camera                # starts the app on the camera
h92 remote tap left still 0.5 shot a.png text  # presses Left, saves the screen, prints the text
h92 leave                                      # ends the app
```

While the stock firmware runs, the camera needs the
[USB patch](../docs/notes/firmware.md#unlocking-the-usb-memory-commands) and a card in it, and
`h92 broker` must run in another terminal. It is for macOS only, where only root can take a USB disk
from the system: it asks for your password through `sudo`. It passes only commands that read, and
writes to a few places of the RAM, and only its user can connect to it. The flash is never written.

[The computer looks and presses keys](#the-computer-looks-and-presses-keys) says more of
`h92 remote`. Its command `show` needs Pillow: add `--with pillow` to `uv tool install`.

**On a card**, for [the launcher](#the-launcher), with the files that the app needs, if any:

```sh
h92 install /Volumes/CARD target/armv4t-none-eabi/release/my-app level.bin
h92 icon my-app.png my-app.565       # an icon for h92::about!
```

`h92 --help` lists the commands, and `h92 COMMAND --help` tells more about one.
`uv tool upgrade h92` takes the latest version.

`Cargo.lock` keeps the version of the H92 SDK that the app was first built with; `cargo update h92`
takes the latest. The H92 SDK is not on crates.io, and its functions may still change. The other
[crates](#crates) are used in the same way, with the same `git` address. For an app in C, see
[h92-c](h92-c/README.md).

### Checking the drivers on the camera

The example `check` tries the timers, the clocks, the I2C and the microphone, one after the other,
in about 10 seconds. It plays nothing, sets no clock and writes nothing to the flash. Each line on the
screen starts with `ok` or `NO` and ends with what is expected.

```sh
cargo run --release --example check -- --camera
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
| [fat](fat) | The files of a card, for any kind of disk; used through `h92::card` | |
| [mp3](mp3) | Decodes MP3 with integers only | [its README](mp3/README.md) |
| [h92-c](h92-c) | The camera for programs in C | [h92.h](h92-c/include/h92.h) |
| [launcher](launcher) | The launcher, and its parts for other programs | |
| [gpcv2247f](gpcv2247f) | The chip: one module for each peripheral | [hardware/soc](../docs/hardware/soc) |
| [boot](boot) | The first stage for the flash, which chooses a program and checks it | [firmware](firmware/README.md#in-the-flash) |
| [rescue](rescue) | Repairs the flash over USB when no version of our firmware works | [below](#the-rescue-program) |
| [usb-link](usb-link) | What our tools on the computer ask of an app or of the rescue program | [wire.rs](usb-link/src/wire.rs) |
| [versions](versions) | How our firmware lies in the flash, and the format of its updates | |
| [firmware](firmware) | A replacement for the stock firmware, in progress | [its README](firmware/README.md) |

`h.keys` sees any two keys at once, and the power key with them. Only the shutter with Right counts
as the shutter alone, since those values are too close to others. `h.keys.poll()` gives an event for
each key that goes down or up, `h.keys.all_held().has(Key::Left)` tells whether one is held. An event
comes 10 to 20 ms after the key moved, and a third key is not seen until one of the two goes up.

**Power and the projector's key, pressed together, switch the projector on or off**, in every app,
which needs no code for it. The two may go down 0.1 s apart, whichever is first; a key held for
longer before the other is a press like any other. The app does not get the press: if it already has
the projector's key, that key is let go. For this, a press of the power key alone reaches the app
0.1 s late, or when the key is let go. An app that needs these two keys together calls
`h.keys.set_projector_keys(false)`. The projector stays as it is from the launcher to an app and
back, and goes off when the camera restarts.

A picture held in rows (`screen::Rows`) goes to the screen with `h.screen.show_rows`, turned by the
chip in 2.7 ms ([example](h92/examples/rows.rs)). `h.images` reads and makes JPEG files with the
chip's codec, and changes the size of pictures ([example](h92/examples/jpeg.rs)).

`h.sensor` gives live pictures of 320 x 240 for the screen ([example](h92/examples/viewfinder.rs))
and photos of 960 x 720 or 1280 x 720 as JPEG files ([example](h92/examples/photo.rs)). Exposure and
white balance follow the pictures, or are set by hand. The sensor is on the bus of `h.i2c`, which its
functions borrow for the time of a call. After `start_film`, `film_picture` gives one picture after
the other as JPEG files, for a video ([in our firmware](firmware/src/main.rs)).

[check_pictures](h92/examples/check_pictures.rs) tells whether all this works on the camera: aim it
at something lit that does not move.

```sh
cargo run --release --example check_pictures -- --camera
```

The drivers fit the usual crates: the screen is a `DrawTarget` of
[embedded-graphics](https://docs.rs/embedded-graphics), pins and delays are those of
[embedded-hal](https://docs.rs/embedded-hal). There is a heap: `alloc` works.

## The memory card

⚠️ **Programs built with an H92 SDK older than commit `05d5df1` damage the card when they write to
it**, and files can be lost. Build them again, and replace the apps on your card.

```rust
let fs = h.card.mount()?;                         // call it again at any time: it notices another card
let level = fs.read("GAMES/level 1.bin")?;        // the whole file, a Vec<u8>
fs.write("GAMES/score.txt", b"1200")?;            // makes or replaces it; `append` adds to it
for entry in fs.list("GAMES")? {
    println!("{} {}", entry.name, entry.size);
}
let mut film = fs.open("VIDEO/film.bin")?;        // piece by piece: read, seek; `create` to write
let n = film.read(&mut buffer)?;
```

- FAT16 and FAT32, long names, folders; FAT12 and exFAT work too. Small and capital letters in a
  path are the same.
- What `write`, `append`, `delete`, `rename` and `create_folder` do is on the card when they return.
  What goes to an open file is there after `flush` or `close`.
- An error has a text for the user: `println!("{e}")`. A card taken out gives `NoCard`; `mount`
  again when there is one.
- Large pieces are fast, small ones are not: read a file whole, or 32 KiB and more at a time.
- **Never write to `xno_upgrade.bin` in the root folder**: the stock firmware takes that file for an
  update.
- `h.card.format()` makes the card empty, without asking: **all that it holds is lost**.
- `h.card.read_blocks` and `write_blocks` move blocks of 512 bytes without the file system.

## The launcher

It shows the apps on the memory card, and starts them. Build it and send it to the camera:

```sh
cargo run --release --package launcher                  # in the emulator
cargo run --release --package launcher -- --camera      # on the camera
```

Put apps on a card, in this computer's card reader; `/Volumes/CARD` is the card's folder:

```sh
cargo build --release --example hello
python3 install.py /Volumes/CARD target/armv4t-none-eabi/release/examples/hello
```

Files that an app needs go with it, unchanged:
`python3 install.py /Volumes/CARD doom.elf doom1.wad`. Other files on the card stay as they are; the script stops before it copies anything if one has the
same name, or if there is not enough room.

The apps go to the folder `APPS`, as `NAME.ELF`. Any other ELF file of an app can be copied there by
hand too. Never put anything in the card's root folder: the stock firmware looks there for an
update.

| Key | |
|---|---|
| Projector or Left, Shutter or Right | Up, down |
| OK | Starts the app |
| Power | Leaves the launcher |
| Power and Projector together | Projector on or off |

The launcher makes no sound.

### Title and icon

Without them the launcher shows the file's name.

```rust
h92::about!("Snake", icon: include_bytes!("snake.565"));     // or only h92::about!("Snake");
```

`python3 icon.py snake.png snake.565` makes the icon from a picture of 32 x 32 pixels, transparent
where the icon is not.

### Starting apps from another program

```rust
h92::entry!(main, home);                                     // apps come back to this program

if h92_launcher::returned("GAMES").is_some() { .. }          // an app has just ended
Launcher::new("GAMES").run(&mut h);                          // the list, until the power key
```

`h92_launcher::list`, `draw_row` and `start` are the parts, for a menu of another look. Below them
is `h92::exec`: `exec::start(Program::read(file)?, state)` starts any app.

- **A home**, `entry!(main, home)`, puts a copy of itself at the end of the memory when it starts.
  An app that ends brings that copy back, without the card; the home then starts as at the first
  time, and `exec::returned()` gives it the `state` of before.
- The copy takes its size (the launcher: about 150 KiB) from the heap of every app that is started
  so.
- An app that writes over the copy by mistake loses the way back: the camera restarts.
- An app that needs that memory too calls `exec::take_homes_memory(&h.flash)`. It works if the home
  is our firmware, started from the flash: at the app's end the copy is written anew from there,
  which takes some 0.3 s (*estimated*). Otherwise it gives 0 and changes nothing.
- A driver whose peripheral writes to the memory by itself, as the image sensor's does, must stop it
  in a function given to `exec::before_leaving`.

## The flash

`h.flash` only reads: `contents()` is the whole flash as a slice, `id()` tells the kind of chip, and
`unique_number()` gives 16 bytes that no other camera has.

**The camera starts from the flash: a mistake there can leave it unable to start.** So the code that
writes is not in an app unless its `Cargo.toml` asks for it, and it must first name the part that
may change, in whole sectors of 4 KiB. Anything else is refused before the chip gets a command.

```toml
h92 = { path = "../h92", features = ["flash-write"] }
```

```rust
let mut w = h.flash.writer(0x7F_C000..0x7F_D000)?;   // checks the chip too
w.erase(0x7F_C000)?;                                 // one sector, to 0xFF
w.program(0x7F_C010, b"any length")?;                // where it is blank
w.replace(0x7F_C010, b"over the old")?;              // erases if it must, keeps what is around
w.contents()                                         // the whole flash, as before
```

- `Ok` means that the new bytes were read back and compared. `NotBlank` and `Differs` tell where.
- After `TimedOut` the chip may still be busy: until it has finished, the flash cannot be read.
- Interrupts are off for about 16 ms for each sector and 2 ms for each page of 256 bytes, so sound
  has gaps. No other code may read the flash meanwhile.
- There is no way to erase the whole chip, or to change its security registers, which the stock
  firmware checks. **Do not add one.**
- [flash-write-test](flash-write-test) tries all this in one blank sector, after a press of OK.

## In C

[h92-c](h92-c) is the same for programs in C: a header, [h92.h](h92-c/include/h92.h), the common
functions of the C library, and a script that builds and runs.

```sh
python3 h92-c/build.py h92-c/examples/hello.c                 # makes target/c/hello/hello.elf
python3 h92-c/build.py h92-c/examples/hello.c --run           # and runs it in the emulator
python3 h92-c/build.py h92-c/examples/hello.c --run --camera  # or on the camera
```

It needs clang beside rustup; on a Mac, the one of Xcode's command line tools will do. Its
[README](h92-c/README.md) says more. Large programs in C are [DOOM](../doom) and the
[Game Boy Advance](../gba).

## The computer looks and presses keys

Every app connects the camera to the computer when it starts, as a USB device with a link to our
tools. Through it the app can be driven from the computer, without any code of its own: its screen,
its keys, its printed text. So an app can be tested with nobody at the camera.
[remote.py](../tools/remote.py) needs pyusb, and Pillow to show pictures, but no root. The command
`h92 remote`, [installed](#from-a-project-of-your-own), is the same program:

```sh
uv pip install --python .venv/bin/python pyusb pillow
.venv/bin/python tools/remote.py tap right tap ok still 0.5 shot album.png text
.venv/bin/python tools/remote.py show slides 5          # a folder, 5 s for each picture
.venv/bin/python tools/remote.py set-time time          # the camera's clock, by this computer's
```

Without a command it lists them all. In a test in Python:

```python
import remote
camera = remote.Camera()
camera.tap('ok'); camera.still()                # until the screen has rested for half a second
picture = camera.picture(); picture.save('a.png'); print(picture.pixel(10, 20), camera.text())
with camera.holding('power+left'): ...
```

- **Keys** take the way of the real ones, `h.keys`, which go on working beside them. The time of a
  press counts from when the app has seen it. The pairs are those that a hand can press: any two but
  for the shutter with Right, and the power key with all of them. Power with the projector's key
  switches the projector. The power key held for 3 seconds ends the app.
- **The screen** is always one whole picture, the last that the app has sent. If the app has left no
  memory for a copy, it waits while the picture is read, a second at most.
- **Pictures** cover the app's screen, in the projection too; the app goes on behind them.
- **The lamp** is only lit by the command `lamp on`. **Make sure that nobody looks into the lens.**
- Pictures and the clock wait until the app looks at its keys.
- 3 seconds after the last request, or when the cable goes, the keys are let go, the app's screen is
  back, and the lamp that the computer had lit is off.

Any program on the computer can do all this while the camera is connected to it. The requests are
those of [remote](h92/src/remote/mod.rs); none gives access to files or to the flash.
[remote.rs](h92/examples/remote.rs) is an app to try them on.

[usb_link.py](../tools/usb_link.py) does less: it prints what the app prints, sends it text, which
the app takes with `h.usb.read(&mut buffer)`, and ends it, also when it hangs, unless it keeps the
interrupts off.

**An app that calls `h.usb.serial()` or `h.usb.bus(speed)` ends the link** and starts a device of
its own. The computer sees one device go and another come, and `remote.py` and `usb_link.py` do not
reach that app. After `h.usb.stop()`, `h.usb.connect()` brings the link back.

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

**The next app, without touching the camera**: `.venv/bin/python tools/run_app.py APP.elf`, in
the project's main folder. An app with the link, as every app has at its start, takes the next one
itself, into the memory beside it, checks it and starts it; neither the broker nor root is needed.
Tested in the emulator only.

**With the serial port**, the same command asks the app that runs to leave, sends the next one,
checks it and starts it. The sign to leave is the port opened at 1200 bauds and closed; any program
can give it (`stty -f /dev/cu.usbmodem... 1200`). What comes then depends on what the flash holds:

- **The stock firmware, whole and with its USB commands unlocked**: its disk, for which
  `run_app.py` needs the [broker](../tools/gpbroker.py). It is never the
  webcam, which takes no app; without a card, the disk comes some 7 seconds later.
- **Anything else**, our own firmware alone or nothing at all: the H92 SDK's loader. It is in every
  app, and needs neither broker, nor card, nor flash. The power key ends it, and so do ten seconds
  without a cable.

An app started by the H92 SDK's loader comes back, when it ends, to the same home as the one before
it. A transfer that was cut short or damaged starts nothing: run the command again. An app that
has panicked still gives way; one that keeps the interrupts off does not. Tested in the emulator
only.

For a firmware that a computer can always reach:

```rust
h.usb.connect();                         // when a cable comes; the start has done it the first time
if h92::usb::is_connected() { .. }       // a computer has answered: not a charger
h.usb.disk(&mut h.card, end);            // in the link's place, which comes back after it
h.usb.stop();                            // when the cable has gone
h92::usb::restart_to_loader();           // the same as when the computer asks for it
h92::usb::leave_for_home();              // the menu that started the app, or else the loader
h92::usb::start_own_loader();            // the H92 SDK's loader, whatever the flash holds
h92::usb::restart_to_download_mode();    // the BootROM's USB mode
```

The last one leads to `1b3f:8006`, where [write_flash.py](../tools/write_flash.py) repairs the
flash without opening the case; from the computer, `run_app.py --download-mode` does it through
the loader. Nothing is written by that. The way out is to switch the camera off. Tested in the
emulator only.

The camera identifies itself as `1209:0001`, which [pid.codes](https://pid.codes/1209/0001/) keeps for
tests of one's own. A device that is given to others needs an identity of its own.

## The rescue program

[rescue](rescue) is a program of its own, with a place of its own in the flash. The first stage
starts it by a key, whatever has become of our firmware; it uses no setting, no card and nothing of
the firmware. On the computer, [rescue.py](../tools/rescue.py), which needs neither the broker nor
root:

```sh
../.venv/bin/python ../tools/rescue.py status        # the versions in the flash, and whether they are whole
../.venv/bin/python ../tools/rescue.py save FILE     # a copy of the whole flash
../.venv/bin/python ../tools/rescue.py write H92.UPD # a new version of our firmware, which then starts
../.venv/bin/python ../tools/rescue.py first 1       # the version in slot 1 starts from now on
../.venv/bin/python ../tools/rescue.py run APP.elf   # starts an app from the memory
```

It writes the two slots and the settings, nothing else, and only if the flash is laid out for our
firmware. The whole file is checked in the memory first; a version that was cut short does not
start, the other one does. With no computer it switches off after a minute. A short press of the
power key leaves it; held for 3 seconds, the key leads to the BootROM's USB mode, as does a fault in
the program itself. Everything can be done without its screen.

**To try it without the flash**, start it from RAM like any app (`cargo build --release -p rescue`,
then `run_app.py`). Beside the stock firmware it refuses to write. The way back to that
firmware's disk is `rescue.py disk`, or, with `--after 60`, by itself once no request has come for a
minute. `restart` and the power key do not lead there: with a cable in, the stock firmware switches
the camera off after a restart, unless the power key is held.

macOS may ask whether the accessory `H92 rescue` may connect; until somebody allows it, no tool finds
it, though the system lists it.

Seen on the camera, from RAM: the screen, `status`, `save`, also after a `save` that was stopped half
way; `disk`, back after 6 s, and `disk --after 20`; `run`, with an app that came on USB and then went
back to the disk. Writing to the flash, and the start from the flash, are tested in the emulator only.

## A disk of the computer

`h.usb.disk(&mut h.card, || h.keys.poll().is_some())` shows the card to the computer until it is
ejected or a key is pressed: [card_reader.rs](h92/examples/card_reader.rs). Anything made of blocks
of 512 bytes can take the card's place: implement `h92::usb::Blocks`. USB does one thing at a time:
the link, the serial port or the disk. The link or the serial port, whichever was there, comes back
after the disk. The disk has high speed, 480 Mbit/s, if the computer and all hubs on the way have
it, and full speed if not; the others always have full speed. The disk has not been tried at high
speed on the camera yet ([notes](../docs/notes/usb-high-speed.md)).

## Other USB devices

`h.usb.bus(speed)` is the bus for any other class made for the crate
[usb-device](https://docs.rs/usb-device). The hardware has one bulk endpoint each way, which share a
queue, and three interrupt endpoints to the computer; isochronous ones are not supported.
`Speed::High` allows 480 Mbit/s: the class then asks for bulk endpoints of 512 bytes, sends packets
of `h92::chip::usb::bulk_packet()`, and answers for its descriptors at both speeds. `send_long` and
`receive_long`, in the same place, move multiples of 512 bytes by DMA. The disk,
[disk.rs](h92/src/usb/disk.rs), does all of it.

**At the start of every app the camera leaves the USB bus**, so that the computer sees the stock
firmware's disk go. A quarter of a second later it is back, with the link.

## Games

One folder each in [games](games). Start one in the emulator, or on the camera, by its name:

```sh
cargo run --release -p windup
cargo run --release -p windup -- --camera
```

| Game | What it is |
|---|---|
| [windup](games/windup) | Windup Post: carry parcels through a town of toys, on foot or in any car. In French and English |
| [pagaille](games/pagaille) | La Grande Pagaille: races in odd vehicles over land, water, snow and other planets, with two commentators. In French |
| [drive](games/drive) | Sunday Drive: a quiet drive through a small town, by day or night, with parcels to deliver or without. In French |
| [rocks](games/rocks) | Rocks: a small ship among drifting rocks. In English |
| [shards](games/shards) | Shards: a small ship that turns and glides among splinters, played with a remote control by sound, or with the camera's buttons. Silent. In English |

In all games Projector is up and the triangle below it, Left, is down; Shutter is left and the
triangle below it, Right, is right. So each thumb has one direction, and any two of them that are not
opposite go together, as does each with OK. The keys are shown on each game's first screen. A short
press on the power key is a pause; pressed again, it leaves the race or the game.

A game is a crate `core` with its rules and pictures, which knows no hardware, and a small app around it. They share
[games/kit](games/kit) (fixed point, polygons, letters, the keys' icons) and [games/shell](games/shell) (screen, keys and
time). The games come from vision-print-cam, a similar project for another camera, under the MIT licence
([its notice](games/LICENSE)). The controls are new, but for those of Windup Post.

## For those who change the H92 SDK

- [cli](cli) is the command `h92`, a Python package. The scripts `run.py`, `install.py` and
  `icon.py` here, and `run_app.py`, `remote.py`, `gpbroker.py` and others in [tools](../tools),
  use its modules: change them there. Nothing that writes the flash belongs in it.
  `python3 tools/test_h92.py` tests it.
- [stock.rs](h92/src/sensor/stock.rs), what the stock firmware writes to start the image sensor, is
  made by [camera_writes.py](../tools/camera_writes.py): change the script, not the file.
- A driver takes its peripheral's token from `Peripherals`, so that nothing is used twice. Register
  addresses go in [regs.rs](gpcv2247f/src/regs.rs), with the names of the hardware reference.
- **Every wait has a limit** (`Reg::wait_set`, `time::wait_until`) and returns `TimedOut` or the
  driver's own error.
- **DMA and the cache.** DMA wants `mem::bus_address`. Call `cache::drain` before it reads, and
  `cache::invalidate` after it has written; buffers it writes are aligned to 16 bytes, in address
  and in length. Read a buffer at its address from 0 only: the same memory at `0x20000000` has cache
  lines of its own, which `invalidate` leaves. The emulator models the cache, and `h92emu` names the
  instructions that read stale data, in lines that begin with `stale:`.
- Interrupt handlers are plain functions, given to `interrupt::listen`. State shared with them is in
  a `critical_section::Mutex`: this processor has no atomic instructions.
- What does not touch registers has unit tests. They run on the computer, from the repository's main
  folder, where this folder's cargo settings do not apply:
  `cargo test --manifest-path sdk/Cargo.toml --target-dir sdk/target/host --lib`
  (with `-p windup-core --test play` for a game's rules)
- Apps are tested in the emulator by [tests](tests), a crate for the computer:
  `cd sdk/tests && cargo test`. It needs the dumps. It runs the examples, in Rust and in C, the
  games, and apps made only for tests, in [test-apps](test-apps). [DOOM](../doom) is tested too if
  `DOOM_WAD` holds the whole path of [doom1.wad](../doom/shareware). The
  [Game Boy Advance](../gba) is tested with a cartridge made here, and with others if `GBA_TESTS`
  holds the path of
  [gba-tests](https://github.com/jsmolka/gba-tests).
