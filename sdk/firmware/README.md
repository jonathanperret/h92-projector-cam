# Our firmware

A replacement for the stock firmware, in Rust on this [SDK](../README.md). It is an ordinary app: an
ELF file that runs from RAM, which leaves the flash as it is. Putting it in the flash is a separate
step, [not ready yet](#in-the-flash).

It keeps most of what the stock firmware does. The built-in games are left out: games are apps on
the memory card.

```sh
cd sdk
cargo run --release -p firmware                # in the emulator
cargo run --release -p firmware -- --camera    # on the camera, from RAM
```

`--features mute` builds it silent. Every sound of the firmware (keys, start, shutter, alarm, music)
goes through the SDK's `h.sound` and nothing else, so that this one switch is enough. A test
listens to the silent build.

## Keys

| Key | In the menus | Held |
|---|---|---|
| Left, Right | Move | Move on and on |
| Check mark | Open, choose | |
| Camera (top right) | Opens the camera; the next lower value where a value is set | |
| Projector (top left) | The next higher value where a value is set | 0.9 s: projector on or off |
| Power | Back; nothing in the home menu | 1 s: switches off |

When the screen is dark, the first key only lights it.

## Features

What the stock firmware does was tried in the [emulator](../../emulator/README.md) and read in its
code ([notes](../../docs/notes/firmware.md)). *Waits for*: the driver that must come first; "nothing"
means that it can be written now.

### Kept as it is, or nearly

| Feature | In our firmware | State | Waits for |
|---|---|---|---|
| Start | Goes on only if the power key is still held after 0.3 s | Done | |
| Home menu | Eight pictures in place of six: Camera, Video, Album, Music, Apps, Tools, Settings, Computer. The key with the camera opens Camera | Done | |
| Projector key | Held for 0.9 s; not in Camera and Video, not on a charger | Done | |
| Screen time-out | Off, 1, 2 or 3 minutes. With the projector on, the screen goes dark after 2 minutes and the projection stays | Done | |
| Switching off | Power key, time-out (off, 1, 3 or 5 minutes), empty battery. The projector always goes out first | Done | |
| Battery, charger screen | Battery steps of the stock firmware; "Charging" when switched on with the charger in | Done | USB, to tell a charger from a computer |
| Settings | Date and time, volume, photo size, video size, loop recording, time-outs, language, defaults, version, format | Choices done | Clock; card, for formatting |
| Photos | `PHOTO/PHOnnnnn.JPG`, 1M to 48M, burst of 3 and 5, self-timer of 3, 5 and 10 s, zoom, colour effects | | Image sensor, scaler, JPEG, card |
| Video | `VIDEO/MOVnnnnn.AVI`, Motion JPEG with sound, 720P and 1080P, loop recording | | The same, and microphone |
| Album | Photos, videos, favourites (`SYSTEM/forva.bat`, same format), deletion, slide show after 20 s | | JPEG, card, sound |
| Music | MP3 files of `MP3` | | Sound, card; an MP3 decoder fast enough for 144 MHz |
| Alarm | A time, and days of the week | | Clock, sound |
| Count down, stop watch, calculator | The count down keeps the camera on and rings | Done | |
| Calendar | | | Clock |
| USB disk and webcam | From Computer in the home menu, and when a computer is connected | | USB device |

### Changed

| Stock firmware | Ours | Why |
|---|---|---|
| Settings in the flash | `SYSTEM/H92.CFG` on the card, a text file | We do not write the flash |
| An alarm rings on any day, and does not come back the next day | It keeps to its days | [Faults](../../emulator/README.md#date-and-time) of the stock firmware |
| Photos above 1M are enlarged from 640x480 | The same sizes; the largest that has real detail is marked | It is honest |
| A deleted photo stays in the favourites | It goes from both | Fault |
| Updates itself from any `xno_upgrade.bin` without a question | A file of another name, checked before anything is erased, after a question | Safety. **Our firmware ignores `xno_upgrade.bin`** |
| Photos with shapes cut into them (hearts, stars) | Perhaps later, with our own drawings | We copy none of its pictures |

### Left out

| Feature | Why |
|---|---|
| The five games | Apps on the card take their place |
| My card, the alphabet with its voice | Its pictures and voice are the stock firmware's |
| My Creations, a video made of eight photos with music | The same, for its music; the videos in `Myvideo` can still be played |
| Themes | One look of our own |
| Frequency, 50 or 60 Hz | It has no effect in the stock firmware; it comes back if our exposure control needs it |
| Check of the flash chip | It is a protection against copies |
| Vendor commands over USB | Replaced by the loader of the SDK |

## The card

Both firmwares can use the same card, each with the other's photos and videos.

| Path | What | Used by |
|---|---|---|
| `PHOTO/PHO00000.JPG` | Photos, five digits | Both |
| `VIDEO/MOV00000.AVI` | Videos | Both |
| `Myvideo/MOV00000.AVI` | Videos made by the stock firmware from photos | Both |
| `MP3/*.mp3`, `STORY/*.mp3` | Music, stories | Both |
| `SYSTEM/forva.bat` | Favourites | Both |
| `SYSTEM/H92.CFG` | Our settings | Ours |
| `APPS/*.elf` | Apps | Ours |

## For those who change it

| File | What |
|---|---|
| [main.rs](src/main.rs) | The camera's side: drivers, start, switching off |
| [app.rs](src/app.rs) | What holds on every screen: bar, projector's and power key, battery, time-outs |
| [screens](src/screens) | A module for each screen; `Screen` is what the app asks of one |
| [board.rs](src/board.rs) | What the firmware needs from the camera, and stand-ins for drivers that do not exist yet |
| [text.rs](src/text.rs) | All texts, in English and French; a language is one more column |
| [make_art.py](tools/make_art.py) | Makes the letters and pictures. The font is Fredoka, under the [Open Font License](assets/Fredoka-OFL.txt). Some of the pictures come from the owner's vision-print-cam project |

The background is black because black is no light: in the projection only the shapes are seen.

Tests, from the repository's main folder: the logic on the computer, then the firmware in the
emulator, which leaves pictures of the screens in `sdk/target/pictures`.

```sh
cargo test --manifest-path sdk/Cargo.toml --target-dir sdk/target/host -p firmware --lib
(cd sdk/tests && cargo test --test firmware)
```

A program that runs from RAM takes whatever is in the USB socket for a computer, one that was
started from the flash takes it for a charger, until the USB driver can tell them apart. The
variable `FROM_FLASH` tells the two starts apart.

## In the flash

Not ready. The flash has little room beside the stock firmware: what looks blank after its settings
is where it keeps
[photos taken without a card](../../docs/notes/firmware.md#what-it-writes-to-the-flash). Only the
last 20 KiB are never written.

To solve first: an app ends with a restart, and our firmware, like the stock firmware, goes off
again if the power key is not held at the start. It must then know that an app has just ended.