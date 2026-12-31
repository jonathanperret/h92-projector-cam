# Our firmware

A replacement for the stock firmware, in Rust on this [H92 SDK](../README.md). It is an ordinary
app: an ELF file that runs from RAM, which leaves the flash as it is. Putting it in the flash is a
separate step, [prepared only](#in-the-flash).

It keeps most of what the stock firmware does. The built-in games are left out: games are apps on
the memory card.

```sh
cd sdk
cargo run --release -p firmware                # in the emulator
cargo run --release -p firmware -- --camera    # on the camera, from RAM
```

## Keys

| Key | In the menus | Held |
|---|---|---|
| Left, Right | Move | Move on and on |
| Check mark | Open, choose | |
| Camera (top right) | Opens the camera; the next lower value where a value is set | |
| Projector (top left) | The next higher value where a value is set | 0.9 s: projector on or off |
| Power | Back; nothing in the home menu | 1 s: switches off |

When the screen is dark, the first key only lights it.

The check mark held while the USB cable is plugged in leads to the
[repair over USB](#repair-over-usb).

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

In Tools, Alarm clock:

| Key | |
|---|---|
| Left, Right | From the hour to the minute, the switch, and the days |
| Projector, Camera | Later, earlier |
| Check mark | Switches the alarm on or off; on a day, chooses it or takes it back |

There is one alarm. It rings at its time on each day chosen, until it is switched off. Without any
day it cannot be on: taking back the last one switches it off. A small clock in the home menu shows
that it is on. "Reset settings" leaves it as it is.

It rings over any page until a key is pressed, for 5 minutes at most, at the volume chosen but never
below 5. A song or a video pauses. While a video is recorded or an app runs it waits, and rings
after that if it is at most 5 minutes late. While the card is lent to a computer it rings without
its page: the first key ends the disk, and a second one the alarm.

It also rings when the camera is off, on the battery or with a cable in. If no key is pressed, the
camera then goes off again. An app that sets an alarm of its own and then switches the camera off
takes the place of this one until the next start.

Favourites are the photos with a star. A photo that is deleted leaves them too. JPEG and AVI files
(Motion JPEG with PCM sound) from elsewhere are shown under any name, in the folders `PHOTO` and
`VIDEO`; a star is only for names like `PHO00012.JPG`, those that the stock firmware can show. A
slide show that began by itself lets the camera switch off as usual; one started with the key does
not.

In Settings, "Format the card" erases the whole card, after a question that begins on No. It also
makes a card usable that has another file system, or none. The card gets FAT32, or FAT16 up to 2 GB,
which the stock firmware reads too, and is empty then. If it is taken out before the end, format it
once more.

The settings are kept in the camera's flash, not on the card, and an update leaves them. They are
written when Settings is left, if something has changed; if the power fails just then, those from
before are still there. When our firmware runs from RAM on a camera with another firmware in its
flash, it writes nothing there: the settings hold until it goes off, and it says so.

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
| Start | Goes on only if the power key is still held after 0.3 s, or if the alarm is due | Done | |
| Home menu | Eight pictures in place of six: Camera, Video, Album, Music, Apps, Tools, Settings, Computer. The key with the camera opens Camera | Done | |
| Projector key | Held for 0.9 s; on a charger, in Camera and in Video too, unlike the stock firmware; not on the Computer and Update pages | Done | |
| Screen time-out | Off, 1, 2 or 3 minutes. With the projector on, the screen goes dark after 2 minutes and the projection stays | Done | |
| Switching off | Power key, time-out (off, 1, 3 or 5 minutes), empty battery. The projector always goes out first | Done | |
| Battery | Battery steps of the stock firmware; a bolt while a cable is in. A charger changes nothing else: no page "Charging", unlike the stock firmware | Done | |
| Settings | Date and time, volume, photo size, video size, loop recording, time-outs, language, defaults, version, format | Done | |
| Update | [From the card](#updates), after a question; the version before stays | Done | A trial on the camera |
| Photos | `PHOTO/PHOnnnnn.JPG`, burst of 3 and 5, self-timer of 3, 5 and 10 s, zoom, colour effects of our own. The stock firmware's Album shows them | Done | A trial on the camera, for 1280 x 720 |
| Video | `VIDEO/MOVnnnnn.AVI`, Motion JPEG with sound, loop recording. The stock firmware's Album plays them | Done | A trial on the camera, for the pictures in a second and for 1280 x 720 |
| Album | Photos, videos with sound, the stock firmware's creations among them, favourites (`SYSTEM/forva.bat`, same format), deletion, slide show after 20 s | Done | A trial on the camera, for the pictures in a second of a video |
| Music | MP3 files of `MP3`, and those of `STORY`, which the stock firmware's My music does not list | Done. The [decoder](../mp3/README.md) and all else take [about half of the processor](#the-processor-while-music-plays) | A trial on the camera, for this share |
| Alarm | A time, and days of the week; it switches the camera on ([how](#the-alarm-clock)) | Done | A trial on the camera |
| Count down, stop watch, calculator | The count down keeps the camera on and rings | Done | |
| Calendar | A month at a time, today marked | Done | |
| Apps | The files `APPS/*.elf` of the card, in place of the built-in games. The list is ours, reading and starting them is the H92 SDK's [launcher](../README.md#the-launcher). An app that ends brings the list back | Done | |
| USB disk | From Computer in the home menu, once after each start; not by itself when a cable comes, since a charger and a computer look the same until USB is on | Done | |
| Webcam | | | Image sensor; USB with isochronous endpoints |

### Changed

| Stock firmware | Ours | Why |
|---|---|---|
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
| Photos in the camera itself, when there is no card | The flash is for the firmware and its settings |
| Themes | One look of our own |
| Frequency, 50 or 60 Hz | It has no effect in the stock firmware; it comes back if our exposure control needs it |
| Check of the flash chip | It is a protection against copies |
| Vendor commands over USB | Replaced by the loader of the H92 SDK |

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
| `SYSTEM/H92.UPD` | [An update](#updates) | Ours |
| `APPS/*.elf` | Apps | Ours |

## For those who change it

| File | What |
|---|---|
| [main.rs](src/main.rs) | The camera's side: drivers, start, switching off |
| [app.rs](src/app.rs) | What holds on every screen: bar, projector's and power key, battery, time-outs, the alarm |
| [alarm.rs](src/alarm.rs) | When the alarm rings next, and whether it is due |
| [screens](src/screens) | A module for each screen; `Screen` is what the app asks of one |
| [flash.rs](src/flash.rs), [store.rs](src/store.rs) | What is ours in the flash, and the check before anything is written; the settings there |
| [update.rs](src/update.rs) | The update from the card. Format of the file, choice of the slot and order of the writing are in [versions](../versions/src/lib.rs), shared with the rescue program |
| [board.rs](src/board.rs) | What the firmware needs from the camera, and stand-ins for drivers that do not exist yet |
| [text.rs](src/text.rs) | All texts, in English and French; a language is one more column |
| [make_art.py](tools/make_art.py) | Makes the letters and pictures. The font is Fredoka, under the [Open Font License](assets/Fredoka-OFL.txt). Some of the pictures come from the owner's vision-print-cam project |

The background is black because black is no light: in the projection only the shapes are seen.

Tests, from the repository's main folder: the logic on the computer, then the firmware in the
emulator, which leaves pictures of the screens in `sdk/target/pictures`.

```sh
cargo test --manifest-path sdk/Cargo.toml --target-dir sdk/target/host -p firmware -p versions --lib
(cd sdk/tests && cargo test --test firmware)
(cd sdk/tests && cargo test --release --test update --test boot)
```

### The processor while music plays

Counted in the emulator, instruction by instruction, with the clock cycles of the ARM7TDMI's
datasheet, for the whole firmware: decoder, card, sound output, and a new picture each second. The
time that the main loop spends waiting is taken out.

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

### The alarm clock

The clock alone decides whether the alarm rings ([alarm.rs](src/alarm.rs)). The power unit's alarm
only [powers the chip on](../../docs/hardware/soc/clocks-power.md#switching-off-and-on-again), and
may come early or at a wrong time.

- While the alarm is on, its next time is always armed in the power unit, so that it also holds when
  an app switches the camera off. It is armed anew at each start, when the alarm or the clock
  changes, when it rings, and before the camera goes off.
- At a start without the power key the camera stays on only from 5 seconds before to 5 minutes after
  the alarm's time. It waits in the dark for the time itself. At any other time it arms the next one
  and goes off, whatever has started it: a cable, or an alarm that came at a wrong time.
- The time armed also tells whether the alarm has rung already: it is then that of the next day.
- With a cable in, the chip does not lose its supply. It waits with a dark screen for the power key
  or for the alarm, looks at the clock four times a second, and goes on without a restart.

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
| `0x700000` | 8 KiB | Our settings: two sectors, written in turn |
| `0x7DC000` | 128 KiB | The rescue program, which writes versions that come over USB |
| `0x7FC000` | 4 KiB | The [first stage](../boot/src/main.rs) |

The first stage never changes, and writes nothing. With the check mark held and a cable in, it goes
to the [repair](#repair-over-usb) before it looks at any version. Else it takes the version with the
highest number, or the other one while the projector's key (top left) is held, checks its CRC-32,
copies it to address 0 and starts it. It passes over a version that is not whole. With none left, it
goes to the repair by itself. The chip's security registers are not touched.

An [update](#updates) writes one of the two versions, and the settings have their own place. The
firmware has no access to the first stage, the rescue program, the header or the clock's settings.
Before each change it checks that the header, the first stage and a version of ours are there; else
it writes nothing. `image.py` takes our settings over from the `--flash` file, if they are in it.

### Repair over USB

Three things can repair the flash. The first is meant to do in all common cases, the others stand
behind it:

1. **The rescue program**, in a place of its own that no update writes. It takes a version of our
   firmware over USB and writes it into one of the two slots.
2. **The USB mode of the chip's BootROM**, which the first stage calls if the rescue program is
   damaged. A computer finds the device `1b3f:8006`, and
   [write_flash.py](../../tools/write_flash.py) writes the whole flash: an image that `image.py`
   made, or the copy of the stock firmware that was saved before. It erases the header first and
   writes it last, so that an interruption leads to the USB mode again.
3. **[The needle](../../docs/notes/bootrom.md#how-it-chooses-its-mode)**, with the case open. It holds
   a pin of the flash chip to ground at the start, and leads to the same USB mode whatever the flash
   holds.

Three ways lead to the first, or to the second in its place:

- **The camera is off:** plug in the cable, hold the check mark (bottom right) and press the power
  key. Plugging in alone does not switch the camera on.
- **Our firmware runs:** hold the check mark and plug in the cable.
- By itself, if the flash holds no whole version.

To leave either, or after any hang, press the button behind the small hole marked `Reset`, then the
power key. The cable can stay in.

| What is wrong | What happens | The repair |
|---|---|---|
| One version is damaged, or was written in part | The other one starts by itself | None at once; an [update](#updates) writes the damaged one again |
| The newest version is whole, but does not work | It starts each time | Switch on with the projector's key held: the other version starts |
| Both versions are whole, but neither works | One starts each time | Check mark and power key, with the cable in: the rescue program |
| No version is whole | The rescue program starts by itself | A version over USB |
| The rescue program is damaged | Nothing, until it is wanted; then the BootROM's USB mode | `write_flash.py` |
| The header is blank or damaged, as when the power fails while an image is written | The BootROM goes to its USB mode by itself | `write_flash.py` |
| The first stage is damaged or faulty, under a good header | Nothing on the screen, no USB | **Case open, the needle** |
| The rescue program is whole but does not work, and neither does any version | The rescue program starts each time | **Case open, the needle** |
| The check mark's button, or its input, does not work, and neither version does | One starts each time | **Case open, the needle** |

The first stage and the rescue program are written once, with the first installation, and never by
our firmware.

How far each way is known to work:

| Way | On a camera |
|---|---|
| The needle leads to the USB mode | Yes |
| `write_flash.py` writes a sector | Yes |
| `write_flash.py` writes a whole image | Yes |
| A blank or damaged header leads to the USB mode | Not tried; the needle gives the BootROM the same thing to read |
| The first stage starts from the flash and starts our firmware, with the cable and on the battery | Yes |
| The first stage passes over a damaged version | Not tried |
| The first stage reads the check mark and the cable, and starts the rescue program | Yes |
| The rescue program writes a version | Not tried |
| A program calls the BootROM's USB mode, as the first stage and our firmware do | Yes, from the rescue program |
| Our firmware writes the flash, for an update or for the settings | Not tried |

All of them work in the emulator. The [tests of the start](../tests/tests/boot.rs) go through the
rows of the first table that do not take the needle, from the chip's reset on. The
[tests of the update](../tests/tests/update.rs) cut the power at each stage of the writing.

**The same version twice.** `image.py` puts the first version in both places. This protects against
damage to one of them: a bad sector, an update that was cut short. It does not protect against a
fault in the firmware itself, which is then in both, nor against damage to the header or the first
stage. A fault in both needs the repair over USB. Later, an update takes the place of the version
that is not running: run the version that is known to be good when starting one.

### Before the first time

1. Save the flash of the camera itself: `write_flash.py` does it. Keep the file: it is the only way
   back to the stock firmware. Give it to `image.py` as `--flash`, for the date.
2. Rehearse from RAM, which writes nothing. Both files are apps for
   [run_app.py](../../tools/run_app.py):
   - `image.py rehearse` brings along our firmware, and a newer version that is damaged. The first
     stage must pass over that one and start the other.
   - `image.py rehearse-flash` reads what is in the flash, still the stock firmware, checks it and
     starts it, with its sound. It shows that the flash can be read as the first stage does.
3. Rehearse twice more with the check mark held and the cable in: after `image.py rehearse` the
   rescue program must start, and after `image.py rehearse --damaged-rescue` the computer must find
   `1b3f:8006`. **Do not install this firmware before the first of the two has worked on the
   camera.** Until the second has worked too, a fault of the rescue program costs opening the case.

The header and the start from the flash itself are the parts that no rehearsal reaches. For these
there is a trial that writes little and keeps the stock firmware: `image.py trial` makes an image in
which the stock firmware starts as before, but through the first stage, with the rescue program
beside it. The check mark then leads to the rescue program, which writes nothing there. Whatever
fails behind the first stage, the stock firmware is still there. Install only after it has worked.
All the steps, with their commands: [first-installation.md](../../docs/notes/first-installation.md).

### Apps

An app that ends does not go through the first stage: a copy of our firmware waits at the end of the
memory, and starts again at the list of apps, whether the power key is held or not. An app that
needs the copy's memory can have it: the copy is then written anew from the flash. If the app has
damaged the copy, the camera restarts, and goes off unless the key is held.
