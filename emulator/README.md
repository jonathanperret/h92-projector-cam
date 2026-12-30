# Emulator

An interpreter in Rust for the camera's processor (Generalplus GPCV2247F), with as much of the chip
as the home menu needs. It runs the BootROM from its reset vector, then the stock firmware from the
flash dump: logo, start-up sound, home menu, buttons, memory card, and the card updater. The code
follows [CONTRIBUTING.md](../CONTRIBUTING.md).

The hardware itself is described in the [hardware reference](../docs/hardware/README.md), which is
kept in sync with this emulator: change both together.

Facts are marked *seen* (on the camera), *run* (what the firmware does in this emulator), *read* (in
the code of a dump) or *inferred*. Guesses have [their own list](#guesses). Addresses are those of
the stock firmware in memory (flash offset = address + `0x200`).

## The web page

```
cd emulator
./build-web.sh           # once, and after a change in Rust; needs: rustup target add wasm32-unknown-unknown
./serve.py               # http://127.0.0.1:8692/
```

The page shows the screen, the projection, the six buttons, the sound and the firmware's debug
messages, and can put files on a card. The camera's clock starts at this computer's local time. The
page reloads itself when a file of [web](web) changes. The server listens on this computer only,
since it hands the dumps to the page: do not publish them.

### The camera's back

The screen and buttons sit in an original drawing of the camera's back ([skin.svg](web/skin.svg),
[skin.css](web/skin.css)), as wide as 1040 units. Where it comes from:

| Part | From |
|---|---|
| Outline, end caps, strap lugs, place and spacing of the buttons | Measured on [our camera without its rear part](../photos/button-boards-screwed-in.jpg), the photo straightened by the six switches (*seen*; a few units of error) |
| Screen | The lit area's place in its white frame, from [a photo of it lit](../photos/hello-h92-onscreen.jpg): 344 by 258 units, 4:3, in the middle of the shell within 2 units. The module as a whole reaches further right, by its connector |
| Glass, its frame, symbols and shape of the keys | [Our camera's rear part](../photos/rear-part-clips.jpg), seen at a slant (*seen*); the glass's height and the keys' size are estimates. The drawing in the top right key is hardly readable: a camera and a video camera with a slash between them, probably |
| Colours | The same photos, corrected for the warm light by the screen's white frame: approximate |
| Hole under each group of keys | A shop's picture of the same case ([Amazon listing B0DRJ72MLR](https://www.amazon.com/dp/B0DRJ72MLR), read on 2026-12-30). Behind the left one our camera has two small parts, probably LEDs; not checked on our rear part |

On narrow windows the buttons are drawn larger than in proportion.

The symbols on the keys are *seen*; which key sends which code is *inferred* from what the firmware
does with each, not tested on the camera ([keys](../docs/hardware/camera/keys.md)). The shop's names
are in brackets:

| Key | Code | Why |
|---|---|---|
| Top left, projection screen (Projector) | 2 | Held for 0.9 s, it switches the projector (*run*) |
| Middle left, triangle (Left) | 7 | Moves back in the home menu (*run*) |
| Bottom left, power (Power / Back) | 9 | The power key's own input (*read*); leaves Setting for the home menu (*run*) |
| Top right, probably photo and video ("Shuttle") | 12 | Opens the camera from the home menu (*run*) |
| Middle right, triangle (Right) | 8 | Moves forward in the home menu (*run*) |
| Bottom right, check mark (Ok) | 1 | Opens the selected icon (*run*) |

## Command line

Needs a Rust toolchain; no other crate. The dumps are read from [../dumps](../dumps), never changed.

```
cargo build --release
target/release/h92emu --limit 400M --debug-print --log off --card-file some.bin --screen home.ppm
target/release/h92emu --limit 400M --release-power 100M --press 320M:1:15M --debug-print --log off   # OK
target/release/h92emu --limit 600M --release-power 100M --press 480M:2:90M --projection wall.ppm --log off   # projector
target/release/h92emu --break 0xb80 --log new    # stop at the idle task, log registers as they are used
target/release/h92emu --date 2027-02-17T13:58:50 --screen home.ppm    # default: 2026-01-01T00:00
target/release/h92emu --help
cargo test --release
cargo test --release -- --ignored                # the whole card update, about 2 minutes
```

Serial output goes to standard output, the rest to standard error. At the end comes a table of the
accesses to registers that are guessed or not modelled. A changed flash or card is kept only with
`--save-flash` or `--save-card`.

## Parts

| File | Contents |
|---|---|
| [src/cpu](src/cpu/mod.rs) | ARM and Thumb interpreter (ARMv4T), modes, exceptions; knows nothing of the camera |
| [src/bus.rs](src/bus.rs) | Address map, memories, DMA copies, the last picture sent to the display |
| [src/periph](src/periph/mod.rs) | One file per peripheral: what is modelled, and how it is known |
| [src/jpeg.rs](src/jpeg.rs), [src/pixels.rs](src/pixels.rs) | JPEG compression and decompression, and pixel formats, for the [codec](src/periph/codec.rs) and the [scaler](src/periph/scaler.rs) |
| [src/scene.rs](src/scene.rs) | What the image sensor sees |
| [src/cardimage.rs](src/cardimage.rs) | Makes a FAT16 card image holding given files, in folders too |
| [src/machine.rs](src/machine.rs) | The two ways to start, the run loop, why it stopped |
| [src/debug.rs](src/debug.rs) | Task list; the debug messages, which the camera itself discards |
| [src/main.rs](src/main.rs) | Command line |
| [src/bin/usbhost.rs](src/bin/usbhost.rs) | The BootROM's USB mode, for a program that plays the computer |
| [web-core](web-core/src/lib.rs), [web](web), [serve.py](serve.py) | The web page: WebAssembly module, page, local server |

## What runs, and what does not

| | State |
|---|---|
| Start-up to the home menu | *run*, with and without a card, 3 s of the camera's time |
| Buttons | *run*: five on one analogue input, codes 2, 8, 7, 1 and 12, and the power key, code 9. In the home menu 7 goes back, 8 goes forward, 1 opens, 12 opens the camera. Which physical button sends which code is [inferred](#the-cameras-back) |
| Memory card | *run*: FAT16 recognised, folders created |
| Card update | *run* with the firmware's own updater: see [the tests](#tests) |
| Sound | The samples are taken at the right pace; the page plays them. The output block is not modelled |
| Microphone | *run*: a steady tone of 1000 Hz at the right pace, so that sound can be followed into the files and back. A video's sound [ends with a whole second](../docs/hardware/soc/audio.md#microphone) |
| Date and time | *run*: right in the home menu, in Setting and past midnight; can be set in Setting. [More below](#date-and-time) |
| Tool menu | *run*: Alarm clock rings and shows its window, Count down, Calendar and Stop watch work. Count down and Stop watch do not use the clocks |
| Home menu | *run*: six icons, the selection moves and blinks. Album, Entertainment, Tool and Setting open and draw their screens |
| Camera | *run*: live preview, photos of 1152x864 that other programs open, bursts of 3 and 5, self-timers of 3, 5 and 10 s, and one of 5 s with a burst (button 1), zoom (hold 8 or 7), colour and shape effects (short 8 or 7). The camera sees the [scene](#what-the-camera-sees) |
| Video | *run*: preview, recording and stopping (button 12). The file is an AVI, 960x720 Motion JPEG at 30 pictures a second, with sound. A new card has 512 MiB, since the app wants 400 MiB free; only the part in use takes memory. With less, or in Camera with less than 3 MiB, "Memory card full !" |
| Album | *run*: shows the photos and plays the videos taken here, with pause (1) and volume (12); favourites (1) and deletion (hold 1); a slide show after 20 s without a button (*read*, `0x28240`); button 12 in My photos chooses eight photos and makes a video of them with music, which My Creations plays. [What it does by itself](#oddities-of-the-firmware) |
| Backgrounds and photos | *run*: the JPEG codec and scaler 0. The screens of Tool, Entertainment and Setting have the right pictures. Album also shows JPEG files put in the card's `PHOTO` folder as `PHO00001.JPG`, with [limits of its own](#photos-from-elsewhere) |
| Compressing pictures | *run*: photos and videos |
| USB in the BootROM | *run*: its disk mode and vendor commands, through [usbhost](src/bin/usbhost.rs). Bulk pipes only: the enumeration is skipped |
| Projector | *run*: button 2 held for 0.9 s switches it on and off, by pin `IOC6`. It shows the same pictures as the screen: the firmware drives one panel only ([screen.md](../docs/hardware/camera/screen.md#the-projector)). The page darkens the panel that is not lit |
| USB in the firmware, the projector's fan | Not modelled |

**The flash chip's numbers.** At start, `0x71250` derives a value from the chip's unique number
(command `0x4B`) and compares it with its security registers (command `0x48`) (*read*). When they do
not match, `0x6EE00` limits the screen to 8 drawn objects instead of 128, and only two of the home
menu's six icons fit (*run*). It looks like a protection against copied flash chips (*inferred*). On
the camera the check passes: `0xB39C4` is 1 and `0xB36C0` is 128 (*seen*). The numbers are not in
the flash dump; [read_identity.py](../tools/read_identity.py) read them from the camera into
`dumps/flash-identity.bin`, which the page and the command line load by themselves.
How the check works: [docs/firmware.md](../docs/firmware.md#the-check-of-the-flash-chip).

### What the camera sees

By default a test picture: eight colour bars, a band with a white square that crosses it in 64
pictures, a grey ramp, and a red corner at the top left. `--scene FILE` puts a picture in its place
(binary PPM). The page also takes a picture file, or this computer's camera, which is on only from a
click on its button until another choice; its pictures stay in the page. What does not fit the
proportions that the firmware asks for is cut off evenly.

### Photos from elsewhere

Album lists only names like the camera's own: `PHOTO/PHO00000.JPG` for photos, `VIDEO/MOV00000.AVI`
for videos, always with five digits (*read*, `0x43D34`; *run*: `holiday at sea.jpg` and `ABC.JPG`
are passed over). The page and `--card-file` therefore put JPEG and AVI files there under such
names. What Album then does with a JPEG file (*run*):

| File | Result |
|---|---|
| Width a multiple of 16, from 16 to 8000 pixels, any height; sampling 4:4:4, 4:2:2 or 4:2:0, with or without restart markers | Shown. From 3000 pixels across, the codec gets the file in parts of 32 KiB |
| Any other width, such as 1000x750 | Refused: the firmware tests the width's low four bits before it starts the codec (*read*, `0x66558`) |
| Grey, CMYK or progressive JPEG; not a JPEG; empty | Refused (*run*) |

For a refused file the counter moves on, but the picture shown before stays on the screen: the
firmware only prints `player : image decode fail.` to its debug output (*read*, `0x291EC`). A
program that makes photos for the camera must therefore give them a width that is a multiple of 16.

An AVI file from ffmpeg (Motion JPEG 640x480, 25 pictures a second, 16-bit sound) plays, but its
thumbnail is black: the reader for thumbnails (`0x66928`, `0x8C4E8`) knows fewer kinds of block than
the player, and prints `parse fail.-2` (*run*).

### Card images

`--save-card` and the page's "Save card image" write a FAT16 disk image that ends after the part of
the card in use: a few MiB, not 512. The partition table and the file system still say 512 MiB.
macOS mounts such an image, with all its files, but read-only and with no free space shown (*run*,
`hdiutil attach -readonly`). `--card`, and the page's "Card with files…" when given one `.img`
file, take it back: what lies beyond its end reads as zeros. The camera itself should accept a card
of 512 MiB or more that the image was copied to (*inferred*, not tried).

### Oddities of the firmware

Seen in the emulator, and explained by the firmware's code; the camera should do the same
(*inferred*).

- A video's sound stops up to 1 s before its pictures; a video of less than 1 s has none
  ([why](../docs/hardware/soc/audio.md#microphone)).
- Pure magenta turns black in the slide show: its transitions use RGB565 `0xF81F` as their
  transparent colour (*read*, `0x2CDDC`).
- A favourite whose photo was deleted stays in My favorites: the counter counts it, the picture
  before it stays on the screen.
- Without a card, taking a photo prints `sdc pulled in`, then `sdc mount error 1` and
  `sdc pulled out`: while a file is being written the firmware does not ask the card but reads an
  error flag, `0xC6D78`, which is 0 (*read*, `0x245C4`, `0x55570`). The photo is stored all the
  same.
- `sdc free space` is printed in KiB with the unit MB (*run*).

### Date and time

Two clocks: the counter of [`EXT_RTC`](src/periph/pmu.rs), which goes on while the camera is off,
and the [real-time clock](src/periph/rtc.rs), which only gives the time of day and an interrupt each
second. At start the firmware copies the first to the second (*read*, `0x14320`), then counts in RAM
at `0xCCB50`.

- The year is not in the clock but in the settings, in the flash; the counter holds the time since
  that year began (*read*, `0x7ECC8`). The dump's year is 2026, and `--date` and the page count from
  there. A year set in the camera's Setting menu and kept in the flash therefore shifts the next
  `--date`; on the page, until it is loaded again.
- The alarm rings on every day, whatever days are chosen (*run*: one for Monday rang on a
  Wednesday). The firmware looks for the time of the alarm in registers `0xC0040010` to
  `0xC0040018`, which no code fills (*read*, `0x3BA30`, `0x1467C`), finds 0:00, and skips its test
  of the day. The camera should do the same (*inferred*). It then sets the same alarm for the same
  moment, already past (*read*, `0x64548`), so the next day it may not ring unless the camera was
  switched on again (*inferred*).
- In Alarm clock, codes 2 and 12 change the hour and the minute, 1 accepts each, 8 and 7 move, and 1
  on "Next step" saves.

## Tests

- [tests/boot.rs](tests/boot.rs): from the reset vector to the home menu, with and without a card; a
  button opens the camera; the flash is not changed; the home menu shows its six icons; the
  projector goes on and off with button 2, and off in Camera. The stock updater takes a 64 KiB
  `xno_upgrade.bin`: it erases the whole chip and leaves the rest blank. Ignored by default because
  it is slow: it writes the whole file of [mkupdate.py](../tools/mkupdate.py), and the flash then
  equals that file.
- [tests/boot.rs](tests/boot.rs) also opens the calculator and checks the colours of its background.
  The JPEG code, the codec's registers and the scaler have their own tests, beside the code.
- [tests/camera.rs](tests/camera.rs): Camera shows the test picture, takes a photo, and Album shows it
  with the right colours; Video records and stops, the file has its pictures, and Album plays it.
- [tests/clock.rs](tests/clock.rs): both clocks alone; the alarm clock tool, from setting an alarm
  to its sound.
- [tests/examples.rs](tests/examples.rs): the [examples](../docs/hardware/examples.md) of the hardware
  reference, with the results that the camera gave where the emulator models them.
- [tests/usb_unlock.rs](tests/usb_unlock.rs): the firmware's USB command code refuses memory reads
  as it is, and allows them with the one-byte patch. The routines that drive the USB hardware are
  replaced.
- [../tools/test_write_flash.py](../tools/test_write_flash.py): the BootROM in USB mode, with the
  real tool that rewrites the flash at the other end
  ([docs/bootrom.md](../docs/bootrom.md#writing-the-flash)). Build with `cargo build --release`
  first.
- [tests/unicorn.rs](tests/unicorn.rs): 10000 random instructions compared with Unicorn's ARMv4T
  model ([tools/gen_vectors.py](tools/gen_vectors.py)); [tests/cpu.rs](tests/cpu.rs): by hand, what
  that cannot show.

## Guesses

Nothing on the camera or in the dumps settles these. In the code they are marked `GUESS`, or
described so.

| Guess | Effect if wrong |
|---|---|
| A write of `0xD0200304` with bit 0 set puts the SDRAM at address 0 | Only the moment of the switch |
| `EXT_RTC`: registers all 0 at power-on, but for the counter | Start-up path |
| `R_EXTRTC_CTRL`, `0x00`: bit 4, busy, always reads 0 | Little |
| Writing `R_EXTRTC_LOAD_TIME5`, `0x15`, moves `0x10`-`0x15` to the counter; reading `R_EXTRTC_TIME0`, `0x30`, holds `0x31`-`0x35` | Little: this is the firmware's order |
| `R_EXTRTC_INT_STATUS`, `0x40`: a 0 clears a bit, a 1 leaves it | A false alarm at start |
| The alarm comes when the counter reaches it, if enabled then; one already past does not ring | When the alarm rings |
| Real-time clock: bit 15 of `R_RTC_CTRL` runs it; its seconds change together with the counter's | Up to 1 s between the time shown and the alarm |
| Fuses, startup straps and every stored register read 0 at first | See the end-of-run table |
| 2 clock cycles per instruction | All delays, and the speed that the page calls the camera's |
| Interrupts masked at reset; lowest number first | Order of handlers |
| Flash ID `85 60 17`, from the P25D64SH data sheet; erase and program take no time | Little |
| DMA, SPI, card and analogue conversions take no time | Races are hidden |
| A DMA channel left enabled goes on with the next buffer when its count is written, the last of the three registers that the firmware writes | Sound |
| One sound sample is taken each time timer 4 overflows | Speed of the sound |
| Card controller: status bit 9 is "no answer", as in the SDK of related chips | Little: the firmware treats the three error bits alike |
| The panel gives a pulse on external interrupt line 0 at each refresh, 60 times a second | How often the screen can change |
| `IOC6` switches the projector, lamp included; its panel hangs on the screen's bus and shows the same picture, not mirrored | What the projection shows, and when |
| `IOC5` is the screen's backlight | When the screen is dark |
| Battery value 512, full | The battery icon |
| The picture on the display is the image converter's source | The screen shown |
| The JPEG codec and the scalers handle one pixel per clock cycle; the codec's stop is immediate | Little |
| The codec ends the data it compresses with the end marker; colours use the full range, as in JPEG files | Photos taken, colours |
| The scalers interpolate linearly | Sharpness of scaled pictures |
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

1. Press each button on the camera and see what it does in the home menu, to check
   [which code it sends](#the-cameras-back).
2. Compare a photo and a video of the camera with those made here: size, pictures a second, colours.
