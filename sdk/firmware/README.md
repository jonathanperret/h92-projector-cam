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

A photo is what the image sensor gives, never enlarged: 960 x 720 pixels, which fill the screen, or
all of the sensor's 1280 x 720, with black bars above and below on the screen. Settings has the
choice, for photos and for videos. The zoom keeps the middle of it, so the photo has fewer pixels.
Without a memory card none is taken. The number of a new photo follows the highest one on the card,
and no file is written over.

In Video:

| Key | |
|---|---|
| Camera, Check mark | Starts a recording, and ends it |
| Power | Ends a recording and keeps it, then goes back |

A video has 960 x 720 or 1280 x 720 pixels, as chosen in Settings, and the microphone's sound. Its
rate is the one at which the pictures can be compressed and written. A long one is cut into files of
10 minutes, or of the 3, 5 or 10 minutes of the loop recording. When the card is nearly full, a loop
deletes the oldest files of this same recording and goes on; any other recording ends, and is kept.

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

## Updates

Our firmware, once it is [in the flash](#in-the-flash), takes a new version from the card:

1. `python3 sdk/image.py update FIRMWARE.elf H92.UPD` makes the file.
2. Copy it to the card's folder `SYSTEM`, under this name: `SYSTEM/H92.UPD`.
3. Settings, Update. The camera checks the file, shows its version and asks; the question begins on
   No. It wants a cable, or three of the battery's five steps.
4. Leave it on until it says that it is done, then switch it off and on.

Nothing is erased before the whole file is checked: its format, the camera it is for, its size, its
CRC-32. The new version takes the place of the one that is not running, so the one that runs stays,
and the projector's key at the start brings it back. If the power fails on the way, that one starts
by itself. If the running program was not started from the flash, or is not found there, nothing is
written.

The checksum finds damage. It is no signature: anybody can make a file that the camera takes.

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
| Settings | Date and time, volume, photo size, video size, loop recording, time-outs, language, defaults, version, format | Done | |
| Update | [From the card](#updates), after a question; the version before stays | Done | A trial on the camera |
| Photos | `PHOTO/PHOnnnnn.JPG`, burst of 3 and 5, self-timer of 3, 5 and 10 s, zoom, colour effects of our own. The stock firmware's Album shows them | Done | A trial on the camera, for 1280 x 720 |
| Video | `VIDEO/MOVnnnnn.AVI`, Motion JPEG with sound, loop recording. The stock firmware's Album plays them | Done | A trial on the camera, for the pictures in a second and for 1280 x 720 |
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
| Settings in the flash | `SYSTEM/H92.CFG` on the card, a text file | The flash is not written for a setting |
| An alarm rings on any day, and does not come back the next day | It keeps to its days | [Faults](../../emulator/README.md#date-and-time) of the stock firmware |
| Photos of 1M to 48M, all enlarged; videos of 720P, and of 1080P, enlarged | 960 x 720 and 1280 x 720, the pixels that the sensor gives | Enlarged ones show no more, and take more of the card |
| The slide show changes pictures with effects | It simply shows the next one | |
| A deleted photo stays in the favourites | It goes from both | Fault |
| Updates itself from any `xno_upgrade.bin` without a question | Never: our firmware ignores `xno_upgrade.bin`. It has [its own update](#updates), which asks | Safety |

### Left out

| Feature | Why |
|---|---|
| The five games | Apps on the card take their place |
| My card, the alphabet with its voice | |
| My Creations, a video made of eight photos with music | The videos that are in `Myvideo` can still be played |
| Photos with shapes cut into them (hearts, stars) | |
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
| `SYSTEM/H92.UPD` | [An update](#updates) | Ours |
| `APPS/*.elf` | Apps | Ours |

## For those who change it

| File | What |
|---|---|
| [main.rs](src/main.rs) | The camera's side: drivers, start, switching off |
| [app.rs](src/app.rs) | What holds on every screen: bar, projector's and power key, battery, time-outs |
| [screens](src/screens) | A module for each screen; `Screen` is what the app asks of one |
| [update.rs](src/update.rs) | The update: format of the file, choice of the slot, order of the writing |
| [board.rs](src/board.rs) | What the firmware needs from the camera, and stand-ins for drivers that do not exist yet |
| [text.rs](src/text.rs) | All texts, in English and French; a language is one more column |
| [make_art.py](tools/make_art.py) | Makes the letters and pictures. The font is Fredoka, under the [Open Font License](assets/Fredoka-OFL.txt). Some of the pictures come from the owner's vision-print-cam project |

The background is black because black is no light: in the projection only the shapes are seen.

Tests, from the repository's main folder: the logic on the computer, then the firmware in the
emulator, which leaves pictures of the screens in `sdk/target/pictures`.

```sh
cargo test --manifest-path sdk/Cargo.toml --target-dir sdk/target/host -p firmware --lib
(cd sdk/tests && cargo test --test firmware)
(cd sdk/tests && cargo test --release --test update --test boot)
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
flash, and writes nothing else. Our firmware replaces the stock firmware completely: nothing of it
stays, and no key starts it.

| Offset | Size | What |
|---|---|---|
| `0x000000` | 4 KiB | The BootROM's header, which loads the first stage |
| `0x001000` | 4 KiB | The first day that the clock counts from, taken from the camera's own flash, so that the date stays right |
| `0x100000` | 3 MiB | A version of our firmware |
| `0x400000` | 3 MiB | Another version; the same one after the first installation |
| `0x7FC000` | 4 KiB | The [first stage](../boot/src/main.rs) |

The first stage never changes, and writes nothing. It takes the version with the highest number, or
the other one while the projector's key (top left) is held, checks its CRC-32, copies it to address
0 and starts it. It passes over a version that is not whole. With none left, it goes to the
BootROM's USB mode. The chip's security registers are not touched.

An [update](#updates) writes one of the two versions. It has no access to the first stage, the
header or the clock's settings.

### How a camera is repaired

[write_flash.py](../../tools/write_flash.py) writes an image over USB, from the BootROM's USB mode:
one that `image.py` made, or the copy of the stock firmware that was saved before.

| What is wrong | What happens | The repair |
|---|---|---|
| One version is damaged, or was written in part | The other one starts by itself | None at once; an [update](#updates) writes the damaged one again |
| The newest version is whole, but does not work | It starts each time | Switch on with the projector's key held: the other version starts |
| Both versions are whole, but neither works | It starts each time, and the key changes nothing | Case open, the needle, `write_flash.py` |
| No version is whole | USB mode | `write_flash.py` |
| The header is blank or damaged, as when the power fails while an image is written | USB mode | `write_flash.py` |
| The first stage is damaged, under a good header | Nothing on the screen, no USB | Case open, the needle, `write_flash.py` |

[The needle](../../docs/notes/bootrom.md#how-it-chooses-its-mode) holds a pin of the flash chip to
ground at the start, which leads to the USB mode whatever the flash holds. `write_flash.py` erases
the header first and writes it last, so that an interruption leads to the USB mode by itself.

**The same version twice.** `image.py` puts the first version in both places. This protects against
damage to one of them: a bad sector, an update that was cut short. It does not protect against a
fault in the firmware itself, which is then in both, nor against damage to the header or the first
stage. Until an update has brought a second version, such a fault needs the needle: rehearse this
same build from RAM first. Later, an update takes the place of the version that is not running: run
the version that is known to be good when starting one.

How far each way is known to work:

| Way | On a camera |
|---|---|
| The needle leads to the USB mode | Yes |
| `write_flash.py` writes a sector | Yes |
| `write_flash.py` writes a whole image | Not tried |
| A blank or damaged header leads to the USB mode | Not tried; the needle gives the BootROM the same thing to read |
| The first stage starts from the flash, checks, and passes over a damaged version | Not tried |
| The first stage reads the projector's key | Not tried |
| The first stage calls the BootROM's USB mode | Not tried |
| Our firmware writes the flash, for an update | Not tried |

All of them work in the emulator. The [tests of the start](../tests/tests/boot.rs) go through every
row of the first table that does not take the needle, from the chip's reset on. The
[tests of the update](../tests/tests/update.rs) cut the power at each stage of the writing.

### Before the first time

1. Save the flash of the camera itself: `write_flash.py` does it. Keep the file: it is the only way
   back to the stock firmware. Give it to `image.py` as `--flash`, for the date.
2. Rehearse from RAM, which writes nothing. Both files are apps for
   [run_app.py](../../tools/run_app.py), which asks for `--sound` where one may be heard:
   - `image.py rehearse` brings along our firmware, built with `mute` or not, and a newer version
     that is damaged. The first stage must pass over that one and start the other.
   - `image.py rehearse-flash` reads what is in the flash, still the stock firmware, checks it and
     starts it, with its sound. It shows that the flash can be read as the first stage does.
3. Check the entry into the USB mode, and that `write_flash.py` finds no difference with the copy.

The header and the start from the flash itself are the parts that no rehearsal reaches.

### Apps

An app that ends does not go through the first stage: a copy of our firmware waits at the end of the
memory, and starts again at the list of apps, whether the power key is held or not. If the app has
damaged the copy, the camera restarts, and goes off unless the key is held.
