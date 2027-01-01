# Emulator

An interpreter in Rust for the camera's processor (Generalplus GPCV2247F), with as much of the chip
as the home menu needs. It runs the BootROM from its reset vector, then the stock firmware from the
flash dump: logo, start-up sound, home menu, buttons, memory card, and the card updater. The code
follows [CONTRIBUTING.md](../CONTRIBUTING.md).

The hardware itself is described in the [hardware reference](../docs/hardware/README.md), which is
kept in sync with this emulator: change both together.

Facts are marked *seen* (on the camera), *run* (what the stock firmware does in this emulator),
*read* (in the code of a dump) or *inferred*. Guesses have [their own list](#guesses). Addresses are
those of the stock firmware in memory (flash offset = address + `0x200`).

## The web page

```
cd emulator
./build-web.sh           # once, and after a change in Rust; needs: rustup target add wasm32-unknown-unknown
./build-apps.py          # the same for the apps of the H92 SDK; needs rustup and clang
./serve.py               # http://127.0.0.1:8692/
```

The page shows the screen, the projection, the six buttons, the sound and the stock firmware's debug
messages, can put files on a card, and a charger or a computer in the USB socket. The projection is
light on a wall behind the camera: the room darkens while the projector is on, and the wall is empty
while it is off. The controls and the messages are beside the camera, or below it in a window
narrower than 1000 pixels; the longer explanations are folded. The camera's clock
starts at this computer's local time, and goes on while the camera is off. Hold Power to switch off,
as on the camera, and press it to switch on again. The page reloads itself when a file of [web](web)
changes. The server listens on this computer only.

The same page is at <https://code.jonathanperret.net/h92-projector-cam/>. A push to `main` that
changes the emulator, the H92 SDK, DOOM, the dumps or the hardware reference publishes it again
([page.yml](../.github/workflows/page.yml)), with the apps built from their source, and
with the dumps ([whose they are](../README.md#third-party-material)) and the
[hardware reference](https://code.jonathanperret.net/h92-projector-cam/reference/);
[site.sh](site.sh) puts the files together. On this computer the link to the reference works after
`mdbook build docs/site`.

### The page's apps

The list under "Program" starts the stock firmware or an app of the [H92 SDK](../sdk/README.md): the
launcher, our own firmware, the games with [DOOM](../doom/README.md), and the examples. A line below
it says what the app does and which buttons it takes. An app is fetched when it is chosen. The
page's address then names it, `?app=rocks`, and starts it when it is opened again.

**DOOM and the launcher put in a new card**, since they need files on it: `doom1.wad`, or all the
apps and `doom1.wad`. What was on the card before is lost. If a card with these files is there
already, it stays, with DOOM's saved game. The other apps leave the card as it is. The launcher's
card does not hold our own firmware, which can write to the flash of a camera.

[build-apps.py](build-apps.py) builds the apps from source into `web/apps`, which is not in the
repository: about 10 MB, of which 4 MB are DOOM's data. With them come `list.json` for the page and
`LICENSES.txt`, the licences of all that is in them. The list is [apps.json](apps.json):

| Field | |
|---|---|
| `id` | The name of the file, and in the page's address |
| `from` | `sdk:` and a program of the H92 SDK's workspace, `example:` and one of the crate `h92`, `c:` and one of `h92-c`, or `doom` |
| `title` | Only if the app has none of its own, from `h92::about!`, or needs another one here |
| `say` | What the page says about it |
| `card` | The files that it needs in the card's folder `APPS`; `all` stands for all the apps |

**A new program of the H92 SDK must go into this list**, or its package, with the reason, into
`left_out`: the script stops otherwise. `build-apps.py --check` only compares, and the H92 SDK's
tests do so too.

### The camera's back

The screen and buttons sit in an original drawing of the camera's back ([skin.svg](web/skin.svg),
[skin.css](web/skin.css)), as wide as 1040 units. Where it comes from:

| Part | From |
|---|---|
| Outline, end caps, strap lugs | Measured on [our camera without its rear part](../photos/button-boards-screwed-in.jpg), the photo straightened by the six switches (*seen*; a few units of error) |
| Screen | The lit area's place in its white frame, from [a photo of it lit](../photos/hello-h92-onscreen.jpg): 344 by 258 units, 4:3, in the middle of the shell within 2 units. The module as a whole reaches further right, by its connector |
| Glass and buttons: size, place, symbols; the line where the rear part meets the shell | Measured on [the finished camera](../photos/charging-screen-power-led.jpg), the photo straightened by the lit screen (*seen*): glass 506 by 327, buttons 72 wide, 75 from one to the next. It was taken from above, so heights are a few units less sure than widths. The top right symbol: a camera and a video camera with a slash between them |
| Colours, slots of the dome | The same photos; the colours are matched by eye |
| Hole under the left group of buttons | A shop's picture of the same case ([Amazon listing B0DRJ72MLR](https://www.amazon.com/dp/B0DRJ72MLR)). Behind the left one our camera has two LEDs, blue (`IOC7`) and red (the charger), which shine through this pinhole ([photo](../photos/charging-screen-power-led.jpg)). None shows under the right one, so none is drawn there |

On a phone the drawing goes past both sides of the window, without its end caps, and the buttons are
drawn larger than in proportion. The wall, the table and the light are of the page
([style.css](web/style.css)), not of the drawing; they are still layers, not redrawn with each
picture, since the emulator needs the processor.

The symbols on the buttons and the code of each are *seen*
([buttons](../docs/hardware/camera/buttons.md)). The shop's names are in brackets:

| Button | Code | What it does |
|---|---|---|
| Top left, projection screen (Projector) | 2 | Held for 0.9 s, it switches the projector; moves up in a game whose screen shows this button's sign for up (*run*) |
| Middle left, triangle (Left) | 7 | Moves back in the home menu, and left in the games (*run*) |
| Bottom left, power (Power / Back) | 9 | The power button's own input (*read*); leaves Setting for the home menu (*run*) |
| Top right, probably photo and video ("Shuttle") | 12 | Opens the camera from the home menu; moves down in the same game, with the camera's sign (*run*) |
| Middle right, triangle (Right) | 8 | Moves forward in the home menu, and right in the games (*run*) |
| Bottom right, check mark (Ok) | 1 | Opens the selected icon (*run*) |

## Command line

Needs a Rust toolchain, and for [the window](#the-window) what its section says. The dumps are read
from [../dumps](../dumps), never changed.

```
cargo build --release
target/release/h92emu --app hello.elf                                  # an app, in the window
target/release/h92emu --card-file some.jpg                             # the stock firmware, the same
target/release/h92emu --limit 400M --debug-print --log off --card-file some.bin --screen home.ppm
target/release/h92emu --limit 400M --release-power 100M --press 320M:1:15M --debug-print --log off   # OK
target/release/h92emu --limit 600M --release-power 100M --press 480M:2:90M --projection wall.ppm --log off   # projector
target/release/h92emu --break 0xb80 --log new    # stop at the idle task, log registers as they are used
target/release/h92emu --date 2027-02-17T13:58:50 --screen home.ppm    # default: 2026-01-01T00:00
target/release/h92emu --limit 500M --release-power 100M --power 5 --computer --debug-print --log off    # USB screen
target/release/h92emu --app hello.elf --release-power 50M --limit 400M --log off --screen app.ppm      # an app
target/release/h92emu --app hello.elf --takeover 400M --release-power 100M --limit 700M --log off      # the same
target/release/h92emu --app hello.elf --times     # when each line was printed
target/release/h92emu --help
cargo test --release
cargo test --release -- --ignored                # the whole card update, about 2 minutes
```

**`h92emu` opens the window unless it is asked for something that ends by itself**: a limit, a
breakpoint, a trace, `--takeover`, buttons at given instructions, or a result at the end (a picture,
a dump of the memory, the tasks, the flash or the card). These options have a `*` in `--help`. With
one of them, and where there is no display, the program runs without a window, as fast as it can,
and stops after `--limit` instructions: 200 million if none is given, 360 million with `--app`,
which are 5 seconds of an app that runs at 144 MHz.

Serial output goes to standard output, the rest to standard error. With `--times` each line of it
begins with the camera's time, as `[   1.2345] text`: the seconds since the camera started, or
started again, when the line's first byte was written. At the end comes a table of the
accesses to registers that are guessed or not modelled. Lines that begin with `stale:` name the
instructions that read stale data from the [cache](#cache): a mistake of the program. A changed
flash or card is kept only with `--save-flash` or `--save-card`, but for
[the window's card](#the-windows-card).

### The window

It shows the camera's picture, plays its sound and takes its buttons, at the camera's speed:

| Camera, left side | Key | Camera, right side | Key |
|---|---|---|---|
| Projector | F | Shutter | C |
| Left | Left arrow | Right | Right arrow |
| Power | P | OK | Enter |

These are the keys of the web page. On macOS and Windows the letters are taken by their place on a
US keyboard; on a French one these three are in the same place. The camera takes two of its buttons
at a time, power aside. The picture is always enlarged by a whole factor; make the window larger for
a larger one. The small square below it is the power light, and the title says when the projector is
on: it shows the same picture. When the computer is too slow for the camera's speed, all goes on
evenly at the speed that the title gives, the sound at a lower pitch.

The stock firmware is started with a press on the power button, an app without. As on the camera,
the stock firmware starts when an app ends, and switches the camera off unless the power button is
held. The window closes when the camera goes off; closing it ends the program. The table of
registers and `--log` are off here unless asked for.

The code is in [src/window.rs](src/window.rs), [src/window/sound.rs](src/window/sound.rs) and
[src/kept.rs](src/kept.rs), behind the cargo feature `window`, which is on by default. It takes two
crates and what they need, 21 on macOS, 16 on Linux and 24 on Windows:
[minifb](https://crates.io/crates/minifb) for the window and [cpal](https://crates.io/crates/cpal)
for the sound; and the H92 SDK's own [fat](../sdk/fat), which needs no other, for the files on the
card. The page and the H92 SDK's tests do without, and so does the program built with
`--no-default-features`: it needs no other crate and always runs without a window.

| System | What it needs | Tried |
|---|---|---|
| macOS | Xcode's command line tools | Yes |
| Linux | A C compiler, `pkg-config` and ALSA's development package (`libasound2-dev` on Debian, `alsa-lib-devel` on Fedora). An X server, also that of a Wayland desktop | Checked by the compiler for x86-64; not linked or run |
| Windows | Nothing more | The same |

#### The window's card

The window has a memory card of 2 GiB that is kept from run to run, with saved games, photos and all
else. It is one file, for the stock firmware and all apps, made at the first start:

| System | File |
|---|---|
| macOS | `~/Library/Application Support/h92emu/card.img` |
| Linux | `$XDG_DATA_HOME/h92emu/card.img`, or `~/.local/share/h92emu/card.img` |
| Windows | `%APPDATA%\h92emu\card.img` |

The program prints the path when it starts. The unused part of the file takes no room on the disk.

- `--card-file FILE` puts a file on this card, and it stays there. If the card has a file of that
  name with other contents, the new one takes its place, **a saved game too, if you give a `.sav`
  file**. All other files stay. A photo or video whose name is not one of the camera's gets the
  first free number, unless it is on the card already.
- What the camera writes is in the file at once, block by block. When the window is closed the
  camera goes on until it has written nothing for 0.2 s of its time, for 2 s at most. A crash or a
  forced quit is like taking out a real card: a file that is just being written may be incomplete.
- Delete the file for a new, empty card. To take files off the card or remove some, close the window
  and open the file as a disk image; on macOS, a double-click does it. Eject it before the next
  start.
- A second window at the same time says that the card is in use, and runs with a new card that is
  not kept. The same happens if the file is damaged, which is then left as it is.
- With `--card IMAGE` the camera gets a copy of that card. The image is never changed, and what is
  written to the copy is lost at the end.

Runs without a window never use this card: they have none, or a new one with the files given.

### Apps of our own

`--app FILE` runs an app that has the whole camera: an ELF file as cargo makes it, 32 bits, little
endian, ARM, linked at address 0, whose vectors come first. Its segments are copied to the SDRAM;
`.bss` and the rest are not cleared, since the app has to do that itself. There are two ways:

- **`--app` alone is a shortcut**: RAM full of `0xA5`, the SDRAM at 0, supervisor mode, interrupts
  masked, and all else as at power-on, without the BootROM: the clock at its lowest, the watchdog
  off, the panel not set up. Only bit 0 of `R_SYSTEM_POWER_CTRL0` is set, as the BootROM leaves it:
  without it the camera goes off when the power button is let go.
- **With `--takeover N`** the stock firmware runs N instructions first. Then its last picture is
  sent to its end, the interrupts are masked, the sound is stopped with its volume at 0, the DMA
  channels are reset, and the app starts with all else as the stock firmware left it: clock at
  144 MHz, watchdog on, panel set up. [load.s](../tools/ram/load.s), the loader for the camera,
  leaves the same state.

The page runs apps the first way: those of [its list](#the-pages-apps), and with "App…" an ELF file
of one's own. The button that switches the camera on is not passed to the app. When the app restarts
the chip, as one of the H92 SDK does at its end, the stock firmware starts; with the power button
not held, it switches the camera off. The page goes on with the app at the next start, until "Stock
firmware" is chosen. An app that never waits for an interrupt may run slower than on the camera:
only the time spent waiting is skipped.

The power button counts as held until `--release-power`. When a picture that was sent is not shown,
or is not the one in the memory, a line at the end says why. Two mistakes that show nothing, or
wrong colours, on the camera do the same here:

- the [serial port](../docs/hardware/soc/uart.md) switched on: it holds a data line of the screen;
- [`R_PPU_ENABLE`](../docs/hardware/soc/display.md#tft-controller) left at 0: zeros are sent.

A third does not: a set-up of the panel without `0x20` after it, which has left the
[colours inverted](../docs/hardware/camera/screen.md#the-panel) on the camera, for a reason not known.

For tests in Rust, `Machine` ([src/machine.rs](src/machine.rs)) has `app`, `start_app` and
`take_over` for the two ways, `run_for`, and what an app's test looks at: `serial`, `hold` and
`power_button`, `take_sound`, `insert_card` and `card_files`; `bus.screen` has `pixel` and `rgb`.
[tests/app.rs](tests/app.rs) shows their use.

## Parts

| File | Contents |
|---|---|
| [src/cpu](src/cpu/mod.rs) | ARM and Thumb interpreter (ARMv4T), modes, exceptions; knows nothing of the camera |
| [src/bus.rs](src/bus.rs) | Address map, memories, DMA copies, the last picture sent to the display |
| [src/cache.rs](src/cache.rs) | The CPU's cache: which lines it holds, and the contents of those that differ from the memory |
| [src/periph](src/periph/mod.rs) | One file per peripheral: what is modelled, and how it is known |
| [src/jpeg.rs](src/jpeg.rs), [src/pixels.rs](src/pixels.rs) | JPEG compression and decompression, and pixel formats, for the [codec](src/periph/codec.rs) and the [scaler](src/periph/scaler.rs) |
| [src/scene.rs](src/scene.rs) | What the image sensor sees |
| [src/cardimage.rs](src/cardimage.rs) | Makes a FAT16 card image holding given files, in folders too; reads the files of a FAT16 or FAT32 one |
| [src/elf.rs](src/elf.rs) | Reads an app of ours |
| [src/machine.rs](src/machine.rs) | The ways to start, the run loop, why it stopped, helpers for tests |
| [src/computer.rs](src/computer.rs) | What a program on the computer does with the camera over USB, for tests |
| [src/kept.rs](src/kept.rs) | [The window's card](#the-windows-card): its file, and putting files on it |
| [src/debug.rs](src/debug.rs) | Task list; the debug messages, which the camera itself discards |
| [src/main.rs](src/main.rs) | Command line |
| [src/window.rs](src/window.rs), [src/window](src/window/sound.rs) | The window, its keys and the pace; the sound |
| [src/bin/usbhost.rs](src/bin/usbhost.rs) | The BootROM's USB mode, for a program that plays the computer |
| [web-core](web-core/src/lib.rs), [web](web), [serve.py](serve.py) | The web page: WebAssembly module, page, local server |
| [apps.json](apps.json), [build-apps.py](build-apps.py) | The apps that the page offers |

## What runs, and what does not

| | State |
|---|---|
| Start-up to the home menu | *run*, with and without a card, 4 s of the camera's time |
| Buttons | *run*: five on one analogue input, codes 2, 8, 7, 1 and 12, and the power button, code 9. In the home menu 7 goes back, 8 goes forward, 1 opens, 12 opens the camera. Each gives the value measured on the camera ([buttons](#the-cameras-back)) |
| Memory card | *run*: FAT16 recognised, folders created |
| Card update | *run* with the stock firmware's own updater: see [the tests](#tests) |
| Sound | *run*: button, game, alarm and music sounds, at their pace and with the volume of Setting; the page plays them |
| Microphone | *run*: a steady tone of 1000 Hz at the right pace, so that sound can be followed into the files and back. A video's sound [ends with a whole second](../docs/notes/firmware.md#the-sound-of-a-video) |
| Date and time | *run*: right in the home menu, in Setting and past midnight; can be set in Setting. [More below](#date-and-time) |
| Tool menu | *run*: Alarm clock rings and shows its window; Count down, Calculator, Calendar, Stop watch and the three themes work. Count down and Stop watch do not use the clocks |
| Entertainment | *run*: My music plays the MP3 files of the card's folder `MP3`; My card, the alphabet with its voice; My game, five games, played to the end but for the box-pushing one. The second game makes no sound |
| Setting | *run*: all twelve pages. What is chosen takes effect and is there after a power-off; Format makes a FAT32 card that the camera uses. Frequency has [no effect](#oddities-of-the-stock-firmware). With Cyclic Record at 3 minutes the recording goes on in a new file after 180 s |
| Power-off | *run*: by the power button, by the time-outs of Setting (screen dark, then off), and by an empty battery. [More below](#power-off) |
| Charger, computer | *run*: the charging screen and icon; the USB screen; an emulated computer enumerates the disk or the webcam, with the strings *seen* on the camera, and reads the card ([usb.md](../docs/hardware/soc/usb.md)). The webcam sends its JPEG frames; the sizes of its packets are *guesses* |
| Power light | *run*: blue follows `IOC7`: lit from 0.3 s after the start, out for 0.4 s at a photo, a second out and a second lit while a video is recorded, lit on the charging screen. Red is lit while the USB socket gives power, with the camera on or off; both together make purple, as *seen*. The page shows it, and `h92emu` prints it at the end |
| Home menu | *run*: six icons, the selection moves and blinks. Album, Entertainment, Tool and Setting open and draw their screens |
| Camera | *run*: live preview, photos of all nine sizes, 1152x864 (1M) to 8000x6000 (48M), that other programs open (those above 1M are enlarged from 640x480), bursts of 3 and 5, self-timers of 3, 5 and 10 s, and one of 5 s with a burst (button 1), zoom (hold 8 or 7), colour and shape effects (short 8 or 7). The camera sees the [scene](#what-the-camera-sees) |
| Video | *run*: preview, recording and stopping (button 12). The file is an AVI, Motion JPEG at 30 pictures a second, with sound: 960x720 at "720P", and 1440x1080, enlarged from 960x720, at "1080P". The app wants 400 MiB free, and Cyclic Record 200 MiB for each of its minutes (*read*, `0x27CC4`), so a new card has 2 GiB; only the part in use takes memory. With too little space, or in Camera with less than 3 MiB, "Memory card full !"; with Cyclic Record nothing is said |
| Album | *run*: shows the photos and plays the videos taken here, with pause (1) and volume (12); favourites (1) and deletion (hold 1); a slide show after 20 s without a button (*read*, `0x28240`); button 12 in My photos chooses eight photos and makes a video of them with music, which My Creations plays. [What it does by itself](#oddities-of-the-stock-firmware) |
| Backgrounds and photos | *run*: the JPEG codec and scaler 0. The screens of Tool, Entertainment and Setting have the right pictures. Album also shows JPEG files put in the card's `PHOTO` folder as `PHO00001.JPG`, with [limits of its own](#photos-from-elsewhere) |
| Compressing pictures | *run*: photos and videos |
| USB in the BootROM | *run*: its disk mode and vendor commands, through [usbhost](src/bin/usbhost.rs) |
| Projector | *run*: button 2 held for 0.9 s switches it on and off, by pin `IOC6`. It shows the same pictures as the screen: the stock firmware drives one panel only ([screen.md](../docs/hardware/camera/screen.md#the-projector)). The page darkens the panel that is not lit |
| The projector's fan | Not modelled: on the camera it runs while the projector is on (*seen*) |

**The flash chip's numbers.** At start, `0x71250` derives a value from the chip's unique number
(command `0x4B`) and compares it with its security registers (command `0x48`) (*read*). When they do
not match, `0x6EE00` limits the screen to 8 drawn objects instead of 128, and only two of the home
menu's six icons fit (*run*); one sound in four, at random, is dropped, the start-up sound
included, and after some 60 starts the stock firmware no longer starts
([details](../docs/notes/firmware.md#what-a-failed-check-does)). It looks like a protection against copied flash chips (*inferred*). On
the camera the check passes: `0xB39C4` is 1 and `0xB36C0` is 128 (*seen*). The numbers are not in
the flash dump; [read_identity.py](../tools/read_identity.py) read them from the camera into
`dumps/flash-identity.bin`, which the page and the command line load by themselves.
How the check works: [docs/notes/firmware.md](../docs/notes/firmware.md#the-check-of-the-flash-chip).

### Time

A run depends on nothing but the state it starts from: dividing it into several calls of
`Machine::run` changes nothing. While the code only waits (the idle task's `b .`, or the poll of a
card command that nothing answers) the time passes in steps, to the next multiple of 1024
instructions, so an interrupt can come up to 1024 instructions late there, and `run` can go as far
beyond its limit.

### Cache

The CPU reads code and data through a model of its
[cache](../docs/hardware/soc/clocks-power.md#cache), always on; the other parts of the chip read and
write the memory. A program that does not invalidate the lines after a DMA therefore fails here as
on the camera. The stock firmware always does: it never reads stale data (*run*), and the
[tests](#tests) check that it stays so. The fetches of the two instructions ahead go through the
model too, as they change which lines are there.

The cache writes through, so the model keeps contents only for the lines that differ from the memory,
which are few; for the others it keeps the tag. This is exact: a test compares it with a plain cache
in 400000 random accesses. It takes 4 to 8 % more of this computer's instructions. The WebAssembly
module needs up to 7 % more time in the heavy parts, preview and recording, about 60 % of one core
in all (measured with Node.js on a busy computer).

Not modelled:

- The counters of accesses and hits: they would need work at each instruction, and the stock
  firmware does not read them.
- The write buffer. On the camera more than 11 writes in a row cost
  [5 cycles each](../docs/hardware/soc/clocks-power.md#cache) instead of 2, so a loop that fills
  memory with `stm` is faster here. With 2 cycles for every instruction, an `stm` of eight registers
  included, a model of it would not make the time right.

- The time that the flash takes: a word through its window costs [16 to 1334
  cycles](../docs/hardware/soc/clocks-power.md#cache) on the camera, by the order of the reads, as
  the flash controller reads 8 words at a time, and a line fill some 900 in a row, at 144 MHz. How
  this changes with the clocks, as in the first moments of a start, is not known. Here the window is
  as fast as the SDRAM in the cache, so a program that copies itself from it starts too soon.

What the tests or the command line change from outside (`Bus::poke`) is seen by the CPU at once;
what a part of the chip writes goes through `Bus::master_write`.

### What the camera sees

By default a test picture: eight colour bars, a band with a white square that crosses it in 64
pictures, a grey ramp, and a red corner at the top left. `--scene FILE` puts a picture in its place
(binary PPM). The page also takes a picture file, or this computer's camera, which is on only from a
click on its button until another choice; its pictures stay in the page. What does not fit the
proportions that the stock firmware asks for is cut off evenly.

### Photos from elsewhere

Album lists only names like the camera's own: `PHOTO/PHO00000.JPG` for photos, `VIDEO/MOV00000.AVI`
for videos, always with five digits (*read*, `0x43D34`; *run*: `holiday at sea.jpg` and `ABC.JPG`
are passed over). The page and `--card-file` therefore put JPEG and AVI files there under such
names. What Album then does with a JPEG file (*run*):

| File | Result |
|---|---|
| Width a multiple of 16, from 16 to 8000 pixels, any height; sampling 4:4:4, 4:2:2 or 4:2:0, with or without restart markers | Shown. From 3000 pixels across, the codec gets the file in parts of 32 KiB |
| Any other width, such as 1000x750 | Refused: the stock firmware tests the width's low four bits before it starts the codec (*read*, `0x66558`) |
| Grey, CMYK or progressive JPEG; not a JPEG; empty | Refused (*run*) |

For a refused file the counter moves on, but the picture shown before stays on the screen: the
stock firmware only prints `player : image decode fail.` to its debug output (*read*, `0x291EC`). A
program that makes photos for the camera must therefore give them a width that is a multiple of 16.

An AVI file from ffmpeg (Motion JPEG 640x480, 25 pictures a second, 16-bit sound) plays, but its
thumbnail is black: the reader for thumbnails (`0x66928`, `0x8C4E8`) knows fewer kinds of block than
the player, and prints `parse fail.-2` (*run*). On the camera such a file plays from Album too, at
30 pictures a second with 16000 mono samples a second (*seen*,
[how it was made](../docs/notes/usb-and-card.md#a-video-from-elsewhere)).

### Card images

`--save-card` and the page's "Save card image" write a FAT16 disk image that ends after the part of
the card in use: a few MiB, not 2 GiB. The partition table and the file system still say 2 GiB.
macOS mounts such an image, with all its files, but read-only and with no free space shown (*run*,
`hdiutil attach -readonly`). `--card`, and the page's "Card with files…" when given one `.img`
file, take it back: what lies beyond its end reads as zeros. The camera itself should accept a card
of 2 GiB or more that the image was copied to (*inferred*, not tried).

### Oddities of the stock firmware

Seen in the emulator, and explained by the stock firmware's code; the camera should do the same
(*inferred*).

- A video's sound stops up to 1 s before its pictures; a video of less than 1 s has none
  ([why](../docs/notes/firmware.md#the-sound-of-a-video)).
- Pure magenta turns black in the slide show: its transitions use RGB565 `0xF81F` as their
  transparent colour (*read*, `0x2CDDC`).
- A favourite whose photo was deleted stays in My favorites: the counter counts it, the picture
  before it stays on the screen.
- Without a card, taking a photo prints `sdc pulled in`, then `sdc mount error 1` and `sdc pulled
  out`: while a file is being written the stock firmware does not ask the card but reads an error
  flag, `0xC6D78`, which is 0 (*read*, `0x245C4`, `0x55570`). The photo is stored all the same.
- Frequency has no effect: the menu passes on the place in its list, 0 or 1, where `0x647D4`
  compares with 60, so it always chooses 50 Hz (*read*, `0x24204`; *run*: the image sensor gets the
  same settings either way). [More](../docs/notes/firmware.md#the-frequency-setting)
- With Cyclic Record on and too little space, button 12 does nothing: the stock firmware looks for
  an old video to delete, and says nothing when there is none (*read*, `0x27CC4`, `0x27D1C`; *run*).
- `sdc free space` is printed in KiB with the unit MB (*run*).

### Date and time

Two clocks: the counter of [`EXT_RTC`](src/periph/pmu.rs), which goes on while the camera is off,
and the [real-time clock](src/periph/rtc.rs), which only gives the time of day and an interrupt each
second. At start the stock firmware copies the first to the second (*read*, `0x14320`), then counts
in RAM at `0xCCB50`.

- The year is not in the clock but in the settings, in the flash; the counter holds the time since
  that year began (*read*, `0x7ECC8`). The dump's year is 2026, and `--date` and the page count from
  there. A year set in the camera's Setting menu and kept with `--save-flash` therefore shifts the
  next `--date`. On the page the counter goes on from the first start, so the date stays right.
- The alarm rings on every day, whatever days are chosen: one for Monday rang on a Wednesday
  (*run*). The stock firmware reads the time of the alarm from registers `0xC0040010` to
  `0xC0040018`, finds 0:00, and skips its test of the day (*read*, `0x3BA30`; it prints
  "check.3,0:0", *run*). The one routine that fills these registers, `0x1467C`, is called from
  nowhere (*read*). This is the stock firmware's own fault, unless the chip copies the alarm there,
  for which nothing speaks (*inferred*).
- After ringing it sets the same alarm again within the same second. As "later than now" is not true
  of now, it takes the moment just past and not the next day (*read*, `0x64548`; *run*). So it does
  not ring the next day unless the camera was switched on again (*inferred*).
- The alarm starts the chip, but the stock firmware switches it off again at once:
  [the reference](../docs/hardware/soc/clocks-power.md#switching-off-and-on-again).
- In Alarm clock, codes 2 and 12 change the hour and the minute, 1 accepts each, 8 and 7 move, and 1
  on "Next step" saves.

### Power-off

What outlives a power-off here: the flash, the card, the counter and the registers of `EXT_RTC`. The
page lets the time pass for them; an alarm starts the camera, and the stock firmware switches it off
again at once. With a charger in, the chip goes on running with a dark screen, as the stock
firmware's code expects. The power button then starts it again if the camera was off when the
charger came, as on the camera (*seen*). If it was on, it does not here; that depends on the
watchdog's period, a guess. Take the charger out first.

## Tests

- [tests/boot.rs](tests/boot.rs): from the reset vector to the home menu, with and without a card; a
  button opens the camera; a run divided into slices of any length gives the same state; a flash
  chip that fails its check loses sounds; the flash is not changed; the home menu shows its six
  icons; the projector goes on and off with button 2, and off in Camera. The stock updater takes a
  64 KiB `xno_upgrade.bin`: it erases the whole chip and leaves the rest blank. Ignored by default
  because it is slow: it writes the whole file of [mkupdate.py](../tools/mkupdate.py), and the flash
  then equals that file.
- [tests/boot.rs](tests/boot.rs) also opens the calculator and checks the colours of its background.
  The JPEG code, the codec's registers and the scaler have their own tests, beside the code.
- [tests/camera.rs](tests/camera.rs): Camera shows the test picture, takes a photo, and Album shows
  it with the right colours; Video records and stops, the file has its pictures and its tone, and
  Album plays it; a photo of 48M; a video of 1080P with Cyclic Record on.
- [tests/app.rs](tests/app.rs): a small [app](tests/data/app.s) of ours, started both ways: it draws
  in the framebuffer, with and without the set-up of the panel, with the serial port on, and with
  the picture processor off. The loader for the camera,
  [load.s](../tools/ram/load.s), beside the stock firmware in its home menu: the same state as
  `take_over`. Its other half is tested by [test_run_ram.py](../tools/test_run_ram.py).
- [tests/clock.rs](tests/clock.rs): both clocks alone; the alarm clock tool, from setting an alarm
  to its sound.
- [tests/features.rs](tests/features.rs): the year, a theme and the volume set in the menus, and
  what is left after a power-off; music and a button's sound; the wait for a card; charger, computer
  and empty battery; the power light; the alarm of a camera that is off; the watchdog.
- [examples/record_camera.rs](examples/record_camera.rs): lists what the stock firmware writes to
  start the image sensor, for [camera_writes.py](../tools/camera_writes.py).
- [tests/examples.rs](tests/examples.rs): the [examples](../docs/hardware/examples.md) of the
  hardware reference, with the results that the camera gave where the emulator models them; and
  [invert.s](../tools/ram/invert.s) beside the stock firmware.
- [tests/usb.rs](tests/usb.rs): an emulated computer enumerates the disk and the webcam of the stock
  firmware and the disk of the BootROM, and reads from the disks. What it finds is what was seen on
  the camera.
- [src/cache.rs](src/cache.rs): each command, write back, locked lines, and the comparison with a
  plain cache. In [tests/examples.rs](tests/examples.rs), `stale_code` shows why
  [run_ram.py](../tools/run_ram.py) reads other addresses after it has loaded a program.
- [tests/usb_unlock.rs](tests/usb_unlock.rs): the stock firmware's USB command code refuses memory
  reads as it is, and allows them with the one-byte patch. The routines that drive the USB hardware
  are replaced.
- [../tools/test_write_flash.py](../tools/test_write_flash.py): the BootROM in USB mode, with the
  real tool that rewrites the flash at the other end
  ([docs/notes/bootrom.md](../docs/notes/bootrom.md#writing-the-flash)). Build with `cargo build --release`
  first.
- [tests/unicorn.rs](tests/unicorn.rs): 10000 random instructions compared with Unicorn's ARMv4T
  model ([tools/gen_vectors.py](tools/gen_vectors.py)); [tests/cpu.rs](tests/cpu.rs): by hand, what
  that cannot show.
- The window: how the picture is enlarged, the keys, and the sound without gaps, beside the code. The
  tests never open one.

## Guesses

What each part models: [hardware.md](hardware.md).

Nothing on the camera or in the dumps settles these. In the code they are marked `GUESS`, or
described so.

| Guess | Effect if wrong |
|---|---|
| A write of `0xD0200304` with bit 0 set puts the SDRAM at address 0 | Only the moment of the switch |
| `EXT_RTC`: registers all 0 without a battery, but for the counter; they outlive a power-off | Start-up path |
| The supply goes when `0xD0000064` bit 0 is cleared with neither button nor charger; an alarm with bits 1 and 2 of `R_EXTRTC_INT_ENABLE` brings it back | Power-off, alarm |
| The watchdog's period doubles at each step from 0.5 s for 2 | Restart of a camera on its charger; programs that forget to feed it |
| A computer resets the bus 0.1 s after the device connects, takes 20 ms for it, then does one packet for each pipe every 50 µs | Speed of transfers; programs that depend on the time between two packets |
| The reset of the USB controller (bit 18 of `0xD1100080`) stops all but the transceiver, and disconnects the device | An app that starts after the stock firmware |
| Random numbers have 15 bits, and depend on the time and on how many came before | The games |
| The loudness is in proportion to the volume register | Loudness on the page |
| `R_EXTRTC_CTRL`, `0x00`: bit 4, busy, always reads 0 | Little |
| Writing `R_EXTRTC_LOAD_TIME5`, `0x15`, moves `0x10`-`0x15` to the counter; reading `R_EXTRTC_TIME0`, `0x30`, holds `0x31`-`0x35` | Little: this is the stock firmware's order |
| `R_EXTRTC_INT_STATUS`, `0x40`: a 0 clears a bit, a 1 leaves it | A false alarm at start |
| The alarm comes when the counter reaches it, if enabled then. The camera's comes at another moment (*seen*), whose rule is not known; one already past does not ring there either (*seen*) | When the alarm rings |
| Real-time clock: bit 15 of `R_RTC_CTRL` runs it; its seconds change together with the counter's | Up to 1 s between the time shown and the alarm |
| Fuses, startup straps and every stored register read 0 at first | See the end-of-run table |
| 2 clock cycles per instruction, whatever it is, and more for [slow accesses](../docs/hardware/soc/clocks-power.md#cache). The camera takes 1 to 5 (*seen*) | All delays, and the speed that the page calls the camera's |
| A read of any peripheral below `0xD0000000` costs 5 cycles more, a write 4, as those of a timer (*seen*); from there on, 4 for both, as a read of `R_SYSTEM_PLLEN` (*seen*) | Waits that count their turns |
| Cache: of several invalid ways the lowest is filled. That a line fill otherwise replaces the way after the last used one, and that the line fill for a branch to the last word of a line is a use, is *inferred* from [what the camera did](../docs/hardware/soc/clocks-power.md#cache) | Which stale data is still seen |
| Cache: the invalidate commands on a line and on a way take locked lines too, as that on a range does (*seen*) | Little: the stock firmware locks nothing |
| Interrupts masked at reset. That the highest number comes first is *seen* with three lines, and *inferred* for the others | Order of handlers |
| Timers: a time base that runs is a square wave as source B; the slow clocks start at 0 at reset | Little: the stock firmware uses neither |
| Flash ID `85 60 17`, from the P25D64SH datasheet; erase and program take no time | Little |
| DMA, SPI, card and analogue conversions take no time, but for a card command that nothing answers: 112 clocks of the card | Races are hidden |
| A DMA channel left enabled goes on with the next buffer when its count is written, the last of the three registers that the stock firmware writes | Sound |
| One sound sample is taken every second time timer 4 overflows | Speed of the sound |
| Card controller: status bit 9 is "no answer", as in the Generalplus SDK | Little: the stock firmware treats the three error bits alike |
| `IOC6` switches the projector, lamp included. That its panel is on the screen's bus and shows the same picture, with both lit, is *seen* | When the projector is on |
| The stock firmware leaves `IOC7` at 1 when it switches off on a charger (*run*), but only red is lit then on the camera (*seen*): the blue LED is out once `0xD0000064` bit 0 is cleared | Power light |
| The red LED is lit as long as a charger or a computer is in: the emulated battery never gets full. No pin follows the charger (*run*), so its chip, marked `4056E`, should drive the LED (*inferred*). The [datasheet of the TP4056](https://dlnmh9ip6v2uc.cloudfront.net/datasheets/Prototyping/TP4056.pdf) has a red LED on its output CHRG, lit while it charges and out when it has finished | Power light |
| Battery value 512, full | The battery icon |
| The rotation engine takes 2.66 ms for a whole screen in modes 2, 5 and 6, 1.94 ms in mode 4, and less in proportion for a smaller picture; it writes its result whole at the end, and nothing without bit 11 of +0x10 | Speed of an app's pictures |
| A picture is read whole from the framebuffer when it is started | Tearing is hidden |
| Mode `0xC` sends pictures without end, sets bit 19 after each, and ends with any other write to `R_TFT2_CTRL` | Apps that use it |
| The panel at power-on is asleep, off, not inverted and not set to 16 bits a pixel; asleep or off it is black; a command sent during a picture is lost | An app's own set-up of the panel |
| The panel is as at power-on after `0x01` and after a reset of the chip | Colours after a restart |
| `R_PPU_ENABLE` is 0 at power-on, and any other value sends the picture | An app that writes a value of its own |
| The serial port's output is on `IOA7` whatever `R_FUNPOS1` says, and always at 1 | Programs that use both the port and the screen |
| The refreshes keep one rate each, 47.9 and 45.1 Hz, where the camera's move by several Hz (*seen*); `IOC12` and `IOC13` pulse even if the panels are not set up | Programs that count on a rate, or have no set-up |
| An external line's flag comes also while the line is switched off; line 0 follows its edge bit as line 1 does | Little |
| A pin that nothing drives counts as 1 for the panel, and reads 0 | Little |
| The JPEG codec handles one pixel per clock cycle; a scaler's time depends on its output alone; the codec's stop is immediate | Little; the stock firmware gives up a photo after 60 s |
| The codec enlarges a picture to be compressed by taking the nearest pixel | Sharpness of 1080P videos |
| The codec ends the data it compresses with the end marker; colours use the full range, as in JPEG files | Photos taken, colours |
| The scalers interpolate linearly when they make a picture smaller too | Sharpness of scaled pictures |
| Packed 4:2:0: Cb comes before Cr | Little: the blocks modelled here agree with each other |
| A scaler's buffer filled in part at the end of a picture counts as full | Last strip of photos and videos |
| 30 pictures a second from the sensor, their lines over 9/10 of that time | Pace of the preview and of videos |
| All the image processor's interrupts for a picture come together, at its end | Little |
| Whatever size the scaler asks for, it gets the middle of the scene in that shape | Field of view |
| The image processor's colour matrix works on the final brightness values | Shades of the colour effects |
| I2C transfers take no time | Little |
| The microphone's samples are signed; a tone at a quarter of full scale | Loudness of videos |
| Internal RAM 64 KiB, vector RAM 4 KiB; `0x30000000` is the flash | Little |

## Next steps

1. Compare a photo and a video of the camera with those made here: size, pictures a second, colours.
