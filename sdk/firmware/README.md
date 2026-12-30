# Our firmware

A replacement for the stock firmware, in Rust on this [SDK](../README.md). It is an ordinary app: an
ELF file that runs from RAM, which leaves the flash as it is. Putting it in the flash is a separate
step, [prepared only](#in-the-flash).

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

In Camera:

| Key | |
|---|---|
| Camera | Takes a photo, or starts the self-timer or the burst |
| Check mark | One photo; after 3, 5 or 10 s; 3 or 5 photos in a row |
| Left, Right | The colours: as they are, grey, sepia, negative, vivid, warm, cold |
| Left, Right held | Zoom: 1, 1.5, 2 and 3 times |
| Any key | Stops the self-timer |

A photo is what the image sensor gives: 960 x 720 pixels, or the part that the zoom leaves of it,
not enlarged. Without a memory card none is taken. The number of a new photo follows the highest one
on the card, and no file is written over.

In Video:

| Key | |
|---|---|
| Camera, Check mark | Starts a recording, and ends it |
| Power | Ends a recording and keeps it, then goes back |

A video has 960 x 720 pixels and the microphone's sound, at the rate at which the pictures can be
compressed and written. A long one is cut into files of 10 minutes, or of the 3, 5 or 10 minutes
of the loop recording. When the card is nearly full, a loop deletes the oldest files of this same
recording and goes on; any other recording ends, and is kept.

In Album, which has Photos, Videos and Favourites:

| Key | |
|---|---|
| Left, Right | The one before, the one after; the newest comes first |
| Check mark | Photos: gives a star, or takes it back. Videos: plays |
| Check mark held | Deletes the photo or video, after a question |
| Camera | Starts the slide show; it also starts after 20 s without a key. Any key ends it |

While a video plays:

| Key | |
|---|---|
| Check mark | Pause, and on |
| Left, Right | 5 s back, 5 s forward |
| Projector, Camera | Louder, softer |
| Power | Back to the album |

In Music, a list of the MP3 files; while one plays:

| Key | |
|---|---|
| Check mark | Pause, and on |
| Left | To the start of the song; in its first 3 s, to the one before |
| Right | To the next one |
| Left, Right held | Back and forward in the song, 5 s at a time |
| Projector, Camera | Louder, softer |
| Power | Back to the list |

The files are those of `MP3`, then those of `STORY`, in the order of the alphabet. One follows the
other, and the list comes back after the last. The screen goes dark as usual and the music goes on:
the camera counts the time to switch itself off from the end of the music, or from a pause. Stereo
is mixed for the one loudspeaker. Any constant or variable bit rate is played, but for the "free"
one; a file that cannot be played is passed over after 2 s. In a file of variable bit rate a move
is only near the time shown, and the length of one without a header that tells it is a guess.

Favourites are the photos with a star. A photo that is deleted leaves them too. JPEG and AVI files
(Motion JPEG with PCM sound) from elsewhere are shown under any name, in the folders `PHOTO` and
`VIDEO`; a star is only for names like `PHO00012.JPG`, those that the stock firmware can show. A
slide show that began by itself lets the camera switch off as usual; one started with the key does
not.

In Settings, "Format the card" erases the whole card, after a question that begins on No. It also
makes a card usable that has another file system, or none. The card gets FAT32, or FAT16 up to 2 GB,
which the stock firmware reads too, and on it only our settings. If the card is taken out before the
end, format it once more.

## Features

What the stock firmware does was tried in the [emulator](../../emulator/README.md) and read in its
code ([notes](../../docs/notes/firmware.md)). *Waits for*: the driver that must come first;
"nothing" means that it can be written now.

### Kept as it is, or nearly

| Feature | In our firmware | State | Waits for |
|---|---|---|---|
| Start | Goes on only if the power key is still held after 0.3 s | Done | |
| Home menu | Eight pictures in place of six: Camera, Video, Album, Music, Apps, Tools, Settings, Computer. The key with the camera opens Camera | Done | |
| Projector key | Held for 0.9 s; not in Camera and Video, not on a charger | Done | |
| Screen time-out | Off, 1, 2 or 3 minutes. With the projector on, the screen goes dark after 2 minutes and the projection stays | Done | |
| Switching off | Power key, time-out (off, 1, 3 or 5 minutes), empty battery. The projector always goes out first | Done | |
| Battery, charger screen | Battery steps of the stock firmware; "Charging" when switched on with the charger in | Done | USB, to tell a charger from a computer |
| Settings | Date and time, volume, photo size, video size, loop recording, time-outs, language, defaults, version, format | Done, but for the sizes, which have no effect yet | |
| Photos | `PHOTO/PHOnnnnn.JPG`, burst of 3 and 5, self-timer of 3, 5 and 10 s, zoom, colour effects of our own. The stock firmware's Album shows them | Done, but for the sizes: the setting 1M to 48M has no effect yet | An encoder in the SDK that takes a photo in parts: one of 48M does not fit in the memory |
| Video | `VIDEO/MOVnnnnn.AVI`, Motion JPEG with sound, loop recording. The stock firmware's Album plays them | Done, but for the sizes: the setting 720P or 1080P has no effect yet | A trial on the camera, for the pictures in a second; the same encoder |
| Album | Photos, videos with sound, the stock firmware's creations among them, favourites (`SYSTEM/forva.bat`, same format), deletion, slide show after 20 s | Done | A trial on the camera, for the pictures in a second of a video |
| Music | MP3 files of `MP3`, and those of `STORY`, which the stock firmware's My music does not list | Done. The [decoder](../mp3/README.md) and all else take [about half of the processor](#the-processor-while-music-plays) | A trial on the camera, for this share |
| Alarm | A time, and days of the week | | A trial on the camera: can an alarm switch it on? ([open questions](../../docs/hardware/open-questions.md)) |
| Count down, stop watch, calculator | The count down keeps the camera on and rings | Done | |
| Calendar | A month at a time, today marked | Done | |
| Apps | The files `APPS/*.elf` of the card, in place of the built-in games. The list is ours, reading and starting them is the SDK's [launcher](../README.md#the-launcher). An app that ends brings the list back | Done | |
| USB disk | From Computer in the home menu, once after each start; not by itself when a cable comes, since a charger and a computer look the same until USB is on | Done | |
| Webcam | | | Image sensor; USB with isochronous endpoints |

### Changed

| Stock firmware | Ours | Why |
|---|---|---|
| Settings in the flash | `SYSTEM/H92.CFG` on the card, a text file | We do not write the flash |
| An alarm rings on any day, and does not come back the next day | It keeps to its days | [Faults](../../emulator/README.md#date-and-time) of the stock firmware |
| Photos above 1M are enlarged from 640x480 | The same sizes; the largest that has real detail is marked | It is honest |
| 1080P videos are enlarged by the chip | 960 x 720 only, for now | They show no more, and take more of the card |
| The slide show changes pictures with effects | It simply shows the next one | |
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
| `MP3/*.mp3` | Music | Both |
| `STORY/*.mp3` | Stories; the stock firmware makes the folder | Ours |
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

### The processor while music plays

Counted in the emulator, instruction by instruction, with the clock cycles of the ARM7TDMI's data
sheet, for the whole firmware: decoder, card, sound output, and a new picture each second. The time
that the main loop spends waiting is taken out.

| Song | Share of 144 MHz, all in the cache | With an estimate for the cache |
|---|---|---|
| 44.1 kHz, stereo, 128 kbit/s | 38 % | 48 % |
| 44.1 kHz, stereo, 320 kbit/s | 41 % | 52 % |
| 44.1 kHz, stereo, variable, 209 kbit/s on average | 39 % | 50 % |
| 22 kHz, mono | 13 % | 18 % |

The estimate: a model of the cache (16 KiB, 4 ways, lines of 16 bytes) and 50 clock cycles for each
line that is not in it. Both are *inferred*, and nothing of this was measured on a camera.

### Where it runs

A program that runs from RAM takes whatever is in the USB socket for a computer, one that was
started from the flash takes it for a charger, until the USB driver can tell them apart. The
variable `FROM_FLASH` tells the two starts apart.

## In the flash

**Prepared, and tried in the emulator only.** [image.py](../image.py) makes a file for the whole
flash, and writes nothing else. In both layouts a small [first stage](../boot/src/main.rs), one
sector of 4 KiB, starts first. It never changes, and writes nothing. It takes the program with the
highest number, or the next one while the projector's key (top left) is held, checks its CRC-32,
copies it to address 0 and starts it. It passes over a program that is not whole. With none left,
it goes to the BootROM's USB mode.

| | `beside` | `alone` |
|---|---|---|
| Programs | Ours, and the stock firmware by the key | Ours, in two versions: the last and the one before |
| Room for ours | 1008 KiB | 3 MiB for each version |
| Changed in the flash | The header, our 1008 KiB, the first stage, and one instruction of the stock firmware | Everything |
| The stock firmware's photos without a card | 18 in place of 34 | |
| Date | Kept | Lost: the clock takes its year from the stock firmware's settings, which are not there |
| Security registers | Not touched | Not touched |

The instruction: the stock firmware fills the end of the flash with
[photos taken without a card](../../docs/notes/firmware.md#what-it-writes-to-the-flash), and would
write over ours. Told that the flash has 7 MiB, it stops before. `image.py` refuses if photos are
already there, or if the stock firmware is another one.

### When it goes wrong

| What | `beside` | `alone` |
|---|---|---|
| Our firmware is damaged, or was written in part | The stock firmware starts by itself | The version before does |
| Our firmware is whole, but does not work | Switch on with the projector's key held | The same, if there is a version before |
| Both programs are damaged | USB mode, [write_flash.py](../../tools/write_flash.py) | The same |
| The power fails while the header is written | No header: USB mode, `write_flash.py` | The same |
| The first stage is damaged, under a good header | Case open, [the needle](../../docs/notes/bootrom.md#how-it-chooses-its-mode), `write_flash.py` | The same |

The last line is the only case that needs the case open. `write_flash.py` erases the header first
and writes it last, so a first stage written in part has no header above it.

### Which one

Other ways that were weighed:

- **Ours in the place of the stock firmware, without a first stage.** Simplest, but a fault in it
  needs the needle. No.
- **A first stage that starts a program from the card.** It needs the card driver and the file
  system, more code in the one part that must not fail. The stock firmware's updater
  ([xno_upgrade.bin](../../docs/notes/firmware.md#the-update-from-the-sd-card)) already does it in
  `beside`.
- **Our own update from the card.** It needs a driver that writes the flash, which the SDK leaves
  out on purpose. In `alone` it would write the older slot only, read it back, and its record last,
  so that the running version stays whole. Not written.

**Recommended: `beside`.** The stock firmware remains as a known good program, chosen by a key
without opening the case, and brings its own updater. `alone` is for later, if 1008 KiB become too
few.

### Before the first time

1. Save the flash of the camera itself: `write_flash.py` does it. Give it to `image.py` as
   `--flash`: its settings, photos and patches stay.
2. Rehearse from RAM, which writes nothing: `image.py rehearse` makes the first stage as an app for
   [run_app.py](../../tools/run_app.py), which starts the stock firmware from the flash. It shows
   that the key input, the check and the start work on the camera. This first stage is built apart:
   after its check it takes the sound out of the copy in RAM, so that the stock firmware is silent
   until the camera is switched off, music included. The first stage for the flash changes nothing
   in what it starts.
3. Check the entry into the USB mode, and that `write_flash.py` finds no difference.

[Tests](../tests/tests/boot.rs) run all of the table's cases but the last from the chip's reset:
`cd sdk/tests && cargo test --release --test boot`.

An app that ends does not go through the first stage: a copy of our firmware waits at the end of the
memory, and starts again at the list of apps, whether the power key is held or not. If the app has
damaged the copy, the camera restarts, and goes off unless the key is held.
