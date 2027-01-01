# Stock firmware

Read in [dumps/flash.bin](../../dumps/flash.bin) (not run on the camera unless said). The code is ARM,
loaded to `0x20000000` and mirrored at 0; an address in the code is its offset in `flash.bin` minus
`0x200`. Disassemble with [tools/disasm.py](../../tools/disasm.py) (`fw`, `rom`, `refs`, `callers`,
`str`), which reads the size from the `SPII` header.

- Header at 0: `SPII`, source `0x30000200`, destination `0x20000000`, start address 0, code size
  `0xB5400`. Build date `Jul 30 2026` at code `0x23860`, matching the version string
  `U80-H92-H63P-3030A-260730` at code `0x722f4` (flash `0x2C8E0`).
- The BootROM that loads it: [bootrom.md](bootrom.md).

## The update from the SD card

The file is **`C:\xno_upgrade.bin`**, in the card's root (`C:` is the card). All of this is *read*
in the code; the updater was also run in an emulator (its own instructions, with the SPI transfers,
files and display replaced by models), which gave the same results.

**What starts it.** When it has mounted a newly detected card, the card task (code `0x24790`) checks
the stock firmware's main state, once; in state 0 (start-up) or 2 (main screen) it calls `0x722bc`,
which opens the file and keeps the handle at `0xd1a2c`. If the file opens, an event sends the
start-up code (`0x23e14`) or the main screen (`0x20c80`) to state 10, the updater at `0x72518`. No
button press or confirmation is asked for.

**With USB plugged in**, the update does not start at power-on: it appears to start only when the
camera is started without USB (*seen* by the owner). The code has no explicit test for this. It is
a race (*read*; not timed) that USB normally wins (*inferred*):

- The card task (`0x245bc`, the lowest priority of the tasks involved) waits more than 10 timer
  ticks after it detects the card, mounts it, creates its folders, sets up the file lists and gets
  the free space, and only then checks the state.
- The USB check (`0x230c4`) also waits more than 10 ticks, then starts the USB controller and looks
  for a computer. When one answers, the start-up code (`0x23d10`) or the main screen (`0x21400`)
  goes to state 9, USB mode, where the card task does not look for the file.
- There is no second try: unplugging USB in that mode leads to state 1, the shutdown (`0x2a964`; *seen*:
  the camera switches off).
- With a charger and no computer, state 9 comes only after about 200 more ticks, so the card task
  has more time to come first. Not tried.

So start on battery, without USB, to update; and do not count on USB to prevent an update.

**What it checks.** Nothing about the file: no size, header, model, version, checksum or signature.
The only test is a comparison of each block read back from flash with the block read from the file.

**What it does**, in order:

1. Reads the flash's JEDEC ID (`0x498c`, command `9Fh`) and keeps the manufacturer byte.
2. If that byte is `0x5E` or `0xEF`, it erases 4 KiB sectors one at a time, as it goes. **For any
   other maker it erases the whole chip first** (`0x725d0` -> `0x64a18` -> `0x1582c`, command
   `60h`). This camera's flash is a Puya, whose manufacturer ID is `85h`
   ([datasheet](../../datasheets/P25D64SH_ds.pdf), 10.26; the ID has not been read from the chip), so
   **here the whole 8 MiB are erased** (*inferred* from the two).
3. Writes and verifies `ceil(length / 0x1000)` blocks of 4 KiB: blocks 1 to the last, then block 0
   (the `SPII` header) at the very end. File offset = flash offset.
4. If a block does not match, it starts again from step 2, for the whole file; 3 mismatches in all
   end the update.
5. On failure it prints `upgrade fail.` and erases sector 0, so there is no boot header left. On
   success it prints `upgrade success.`. In both cases it then goes to state 1, the shutdown code
   (`0x239a4`). It does not delete the file, so the update runs again at the next start.

Consequences on this camera:

- **The file must hold the whole flash image.** Whatever it leaves out is blank afterwards. A file
  cut after the patched block (`0x11000` bytes) would leave 1475 of the 1492 used blocks blank,
  with a valid header, and still report success.
- Any file of that name is accepted, even an empty one, and destroys the stock firmware.
- From the chip erase to the write of block 0, a loss of power leaves no boot header. The BootROM
  should then come up over USB (*inferred* from the entry with the SO pin grounded).

[tools/mkupdate.py](../../tools/mkupdate.py) builds the file: our whole dump with one byte changed.

## What it writes to the flash

Addresses in the code are those of the program in RAM; those of the flash are offsets.

| Flash | What | Written |
|---|---|---|
| `0x0` to `0x5C9000` | Header, program, its pictures and sounds | By the update only (*read*) |
| `0x5C9000` | Settings, one sector (`config: save`, `0x35C8C`) | When a setting changes (*read*). A copy read later than the dump differs here in two bytes: `0x5C9025`, a setting, 1 then 0, and `0x5C9044`, the sum, lower by 1 (*seen*); which setting is not known |
| about `0x5CA000` to `0x5DA000` | A picture for the home menu, "desktop" (`0x721C0`, erased by `0x72264`). Blank in our dump | When one is chosen (*read*) |
| `0x5DA000` | List of the photos in the flash, signature `nuph` | With each such photo (*run*) |
| `0x5DB000` to `0x7FB000` | **Photos taken without a card**, 34 places of 64 KiB; the oldest gives way when all are used | From the first photo without a card (*run*) |
| `0x7FB000` to `0x800000` | Nothing, 20 KiB | By the update only: it erases the whole chip (*read*) |

So **the blank space after `0x5EF000` in our dump is not free**. In the emulator, with no card, four
photos changed the sectors `0x5DA000`, `0x5EB000`, `0x5EC000`, `0x5FB000`, `0x5FC000`, `0x60B000`,
`0x60C000`, `0x61B000` and `0x61C000` (*run*). Our dump holds one photo at `0x5DB000`, which the list
names, and a JPEG at `0x5EB000`, which it does not: probably a deleted one (*inferred*).

The code (*read*): set-up `0x716A8`, open `0x71890`, write `0x71AC4`, delete `0x71C80`, format
`0x71E78`; its parameters are at `0xB39C8`, the size of a place among them. The size of the chip comes
from its ID (`0x6488C`). All writing goes through `0x649E8` (erase a sector), `0x649CC` (program) and
`0x64A18` (erase the chip); the last has one caller, `0x725D0`, in the update.

## `SYSTEM/forva.bat`: the list of favourite photos

"forva" is presumably a misspelling of "favor" (*inferred*). The file is not a batch file: it is the
data behind the **My favorites** screen, the fourth item of the play menu. The rest of this section
is *read* in the code, not tried on the camera, unless said. The label is string 70 of the
stock firmware's string table, decoded from `flash.bin`; the menu's table is at code `0xb27e8`.

**Format**: records of 16 bytes, no header, at most 8192 (128 KiB).

| Offset | Size | Content |
|---|---|---|
| 0 | 12 | File name without its folder, such as `PHO00000.JPG`; a first byte of 0 marks a free record |
| 12 | 1 | 0 (ends the name) |
| 13 | 1 | Flags: `0x80` is set when the photo is marked as a favourite |
| 14 | 1 | A number from the photo: its last byte, if its last 12 bytes begin with `MJPG` (`0x3f464`); otherwise 0. It is 1 for a photo of 1M (*run*). The code at `0x3e92c` counts it up, to 2 at most; what it counts is not known |
| 15 | 1 | 0 in the records the photo player adds |

A name that starts with `S` is opened in `C:\STICKER\`, any other in `C:\PHOTO\` (`0x3f5bc`).

**Use**, with a card in:

- The photo player (`0x27fbc`) shows one of two star icons, for a photo in the list or not. Button
  code `0x2001` adds the photo to the list or removes it. In the emulator button 1 does it (*run*).
- My favorites (`0x3f7c0`) shows the photos in the list. Its Delete removes the record, not the
  photo.
- Deleting a photo in the photo player does not touch the list, so its record stays, and My
  favorites then fails to open that photo: it counts it, and leaves the picture before it on the
  screen (*run*, in the emulator).

| Code | What |
|---|---|
| `0x3f230` | Allocate the 128 KiB buffer and load the file |
| `0x3f300` / `0x3f2c8` | Add / remove a record |
| `0x3f3d0` | Find a record by file name |
| `0x3f544` | Set the three bytes at offset 13 |
| `0x3f294` | On leaving the screen: save if the "modified" word is not 0, then free the buffer |
| `0x3f0bc` | Save: drop the free records and rewrite the whole file |

**Why the owner's file is empty** (*inferred*): a save with no records leaves a file of 0 bytes.
Removing the last favourite does that. Opening the photo player may be enough: `0x3f230` does not
initialize the "modified" word, which is on the stack, and its callers do not either.

The file is only read as names and flags; nothing in it is run, and the updater does not use it.

## The Frequency setting

Setting, Frequency offers 50 Hz and 60 Hz, but 60 Hz never reaches the image sensor's driver: a
fault of the stock firmware, which has a 60 Hz mode. Looked into on 2026-12-30, in the dump and in
the emulator, not on the camera.

What happens to the choice (*read*):

1. The menu's record, at code `0xB1738`, stores it as setting `0x13`, with the number of its label:
   `0x24` for 50 Hz, `0x25` for 60 Hz (*run*: the first and the second line of the list).
2. `0x23EF0` turns the label into its place in the list, 0 or 1.
3. `0x24204` gives that place to `0x647D4`, which compares it with 60 (`cmp r0, #0x3c`). It is never
   equal, so `0x647D4` passes on 0, which stands for 50 Hz.
4. `0x129F0` calls the driver's routine, `0x2EABC`, with 50.

`0x647D4` has one other direct caller, `0x647F4`, in the start of the sensor, with a fixed 50; it is
itself the only direct caller of `0x129F0`. No other code was found that asks for setting `0x13` by
its number.

The driver's routine knows both values (*read*). For 60 it takes the table at `0xA5F78` instead of
`0xA5354`, and other limits. They are presumably those of the automatic exposure, against flicker
under lamps on the mains (*inferred*).

**A fix**, tried in the emulator only: `cmp r0, #1` in `0x647D4`, one byte, `0x3C` to `0x01` at
`0x649D4` in `flash.bin`. The fixed 50 of the start still gives 50 Hz. With 60 Hz chosen, then
Camera opened (*run*):

| | Table, at `0xBD268` | Words at `0xBD288` to `0xBD294` |
|---|---|---|
| Stock firmware | `0xA5354`, as with 50 Hz | `0x67`, `0xA2`, `0xCA`, `0xCF`, as with 50 Hz |
| With the fix | `0xA5F78` | `0x64`, `0xA0`, `0xD2`, `0xD7` |

Not tried: whether the fixed setting is applied again after a power-off. The test on the camera is
in the [open questions](../hardware/open-questions.md#camera).

## The check of the flash chip

At start, `0x71250` checks that the flash chip was prepared by the manufacturer (*read*). The chip
has two areas outside its 8 MiB ([datasheet](../../datasheets/P25D64SH_ds.pdf), pages 37 to 39 and
44): a read-only unique number of 16 bytes, and three security registers of 1024 bytes, which the
maker of the product can write. The registers hold the unique number, encrypted:

1. The key is the sum, byte by byte, of the 16 bytes at `0xA84DE` and those at `0xA84EE`. It does
   not depend on the chip.
2. The unique number is read and, for a Puya chip, its bytes are reversed (`0x8AB28`): U.
3. The place of the encrypted number comes from U: register `0x49 * U[6] mod 3` (0 is the first),
   offset `0x25 * U[5]`, low byte, at most `0xF0`.
4. The 16 bytes there go through the substitution table at `0xB50A4`, then are decrypted with
   AES-128 (`0x8A908`). The result must be U.
5. If not, two more places are tried: the next register (after the third, the first), r, at offset
   `(r + 13) * previous offset`, low byte, at most `0xF0`. There, one bit of each byte is inverted
   first: bit `(0x47 * r + k + 13) mod 8`, where k is 1, then 2.

When the check passes, `0xB39C4` is 1. When it fails, the camera still starts, but not as it should:
[below](#what-a-failed-check-does).

- On the owner's chip all three places hold the right value (*computed* from
  `dumps/flash-identity.bin` with the steps above). The other bytes of the first 256 look random;
  they may be there to hide the places (*inferred*).
- Neither the unique number nor the registers' contents are in `flash.bin` (searched), so the same
  image probably goes on every camera of this version (*inferred*; only one was read).
- **A replacement flash chip can be made valid**, since AES uses the same key both ways. In the
  emulator, the stock firmware accepted an invented unique number with registers computed for it,
  only the first place filled, and refused that number with the registers of the owner's chip
  (*run*). Not tried on a real chip.
- Chips whose manufacturer code is not `0x85` (Puya) take other paths in `0x8AB28`, which knows
  `0x68`, `0x5E`, `0xEF`, `0x0B` and `0x0E`; the steps above were not tried for them.
- The card updater does not touch the registers. They are not locked on the owner's chip (*seen*:
  [dumps/README.md](../../dumps/README.md)), so an erase command (`44H`) would wipe them.

### What a failed check does

The result is kept at `0xB35BC`: 0 when the check passed (*read*, `0x677F0`, `0x67840`), as on the
camera (*seen*). `0x6782C` gives it to those who ask, for "resource" `0x5118` after a new check, for
`0x5119` as it was kept. When it is not 0:

| Where | Effect |
|---|---|
| `0x65B0C`, the start of every sound | A [random number](#random-numbers) is read, and when it is 1 modulo 4 the routine gives 0, as if all were well, without a sound (*read*, *run*) |
| `0x65874`, set-up of the sound, once in a start | Setting 12 is a count of such starts: it goes up by one, and at 64 the code stays in a loop at `0x65894`, before the logo (*read*, *run*) |
| `0x6EE00` | 8 drawn objects instead of 128: two of the home menu's six icons (*read*, *run*) |
| `0x68738` | A table read from the flash is taken to have 32 entries (*read*; not looked at further) |
| `0x7CC00` | Three times in four a routine, `0x7CB70`, leaves early (*read*; its purpose was not looked for) |

**The missing start-up sound.** Until 2026-12-30 some starts in the emulator had no start-up sound,
by the length of the slices given to `Machine::run`. The first difference that mattered was the
random number read at `0x65B1C`, after the logo came on (the caller is `0x21F5C`). The runs that
failed had not been given the numbers of the flash chip. With 60 lengths each (*run*):

| | Random number modulo 4: 0, 1, 2, 3 | Without the sound |
|---|---|---|
| Without the chip's numbers | 17, 14, 11, 18 | the 14 with 1, no other |
| With them | not read | none |

No sound also means no wait for its end, so the home menu came at instruction 32 million and not at
299 million, some 3.7 s sooner. It is no race, and no fault of the emulated hardware. The owner's
camera cannot lose its sound this way (*inferred*): its check passes (`0xB39C4` 1 and `0xB36C0` 128,
*seen*). The length of the slices did matter, by a fault of the emulator: it changed the time at
which waits ended, and with it the random number. That is corrected.

**The count of starts.** The settings begin with 4 there (*read*, the table at `0xB2298`), and the
dump holds 4 (*run*). In the emulator, without the chip's numbers, each start that ended with a
normal power-off added one; 60 starts worked, and the 61st stayed in the loop (*run*). **So a camera
with a flash chip that fails the check stops starting after some 60 uses** (*inferred*, not tried).
Writing the whole dump again would put the count back to 4 (*inferred*).

## Unlocking the USB memory commands

In disk mode (`1b3f:8301`) the stock firmware answers USB vendor commands through a dispatcher
(handshake at code `0x103e4`, command decode at `0x10778`):

| Command | Decoded at | What | Gated |
|---|---|---|---|
| `F0F0` + 7 bytes | `0x10784` | Handshake (sum XOR `0x4750`), needed first | no |
| `F0FF` | `0x10778` | Reset-ish; does **not** unlock | no |
| `FD28` / `FD2A` | `0x107d4` / `0x107e4` | Read / write a 32-bit word | **state == 2** |
| `FF28` / `FF2A` | `0x107f4` / `0x10804` | Read / write memory | **state == 2** |

The lock is a word at `[struct 0xbbb6c + 0x10]`. The handshake success path at code `0x10794` does
`mov r0, #1 ; str r0, [r6, #0x10]` — it sets the lock to **1**. The four memory commands require
**2** (`ldr r1, [r6, #0x10] ; cmp r1, #2 ; bne ...` at `0x107c8`). Nothing in the stock firmware
sets it to 2 (`F0FF` sets 2 only in the BootROM, not here), so the memory commands stay locked —
*seen* on the camera with the stock firmware: `FD28`/`FF28` return NOT READY.

**One-byte patch**: code `0x10794`, `mov r0, #1` -> `mov r0, #2`. In the file that is **offset
`0x10994`, `0x01` -> `0x02`**. The handshake then opens the lock, and the
memory commands become reachable over USB, but only the word commands are of use (below).

**On the camera since 2026-12-29**, flashed with the card updater: first the stock image, then the
patched one, and the camera started after each. The owner saw the second update succeed
([the screen during an update](../../photos/update-write-onscreen.jpg)). *Seen* over USB in disk mode,
after the handshake:

| Command | Result |
|---|---|
| `FD28` | Works. The word at `0x10794` is `02 00 a0 e3`, the patched instruction; the same at `0x20010794`, so RAM shows at both addresses |
| `FF28` | Accepted, but no data comes and the read times out: 512 bytes and 4 KiB, at `0x10600` and `0x10000` and the same plus `0x20000000`. `FD28` works again afterwards |
| `FD2A` | Works: the word at `0x14` (a reserved exception vector, never run) was written, read back and restored ([tools/test_ram_write.py](../../tools/test_ram_write.py)) |
| `FF2A` | Not tried; the broker does not pass it |

**Why `FF28` gives nothing**: its handler (`0x10490`) only stores the address and the count and sets
a request word, `[0xbbb6c + 0x28]`, to 3. The function that would send the data (`0x1010c`) acts on
requests 3 and 4, but no branch to it and no pointer to it was found in the image (*read*), so it
seems never to run (*inferred*). `FF2A` (`0x104e4`, request 4) depends on the same function: do not
count on it either. `FD28` sends its word in the handler itself (`0x10538`), and `FD2A` (`0x105b0`)
installs its own receive function (`0x1003c`), so neither has this problem.

The [emulator](../../emulator/README.md) confirms the patch: the command code then reads and writes
memory after the handshake. Writing the flash from the BootROM, to
repair a camera that no longer starts: [bootrom.md](bootrom.md#writing-the-flash).

## Running our own code from RAM

*Seen* on the camera on 2026-12-29, in disk mode with the patch: [tools/run_ram.py](../../tools/run_ram.py)
loaded [hello.s](../../tools/ram/hello.s) (196 bytes) at `0x7FE000`, called it three times with the
right results, and put the pointer and the memory back.

- The disk code (`0xf300`) sends commands from `0xF0` up to the pointer at `0xBBBC4` (stock value
  `0x10700`), with the command's first two bytes in `r0` (*read*). `hello.s` takes the unused
  command `F1F1` and passes the others on; `FD28` and `FD2A` went on working (*seen*).
- It runs in supervisor mode with interrupts enabled (`cpsr` = `0x60000013`), `sp` = `0xBC610`
  (*seen*): in a task, not in an interrupt handler (*inferred*).
- Free memory: the heap is a linked list from `0x12CEA0` to `0x800000`, its first block and bounds
  at `0xB52AC`. In disk mode the largest gap was `0x2B0710` to `0x7FFFF8` (*seen*).
- Cache control `0xFF000000` reads 3 (*seen*). The tool reads other addresses that
  share the code's cache lines before it runs it, so that the code is in RAM and not only in the
  [cache](../hardware/soc/clocks-power.md#cache); it should not be needed, as the stock
  firmware's `FD2A` writes with the CPU at the code's own address, and the cache holds code and data
  together and writes through (*seen* on 2026-12-30: a routine changed by a normal write gives its
  new result at once; changed through `0xA0000000`, only once its line is invalidated).
- **The cache, on 2026-12-30**: `cache` and `cost` of [examples.py](../../tools/examples.py) ran on
  the camera and put everything back. Which way is replaced was then found by trying rules in the
  emulator with the same programs, until one also gave the 3728 stale words of 4096 seen before; the
  results are in [clocks-power](../hardware/soc/clocks-power.md#cache). That rule needs the CPU's
  fetches of two instructions ahead, which the emulator did not have.
  `replace` ran later that day, twice with the same result, and showed that rule wrong in one point:
  the line fill of a read is no use of the way. With that of a fetch as a use, the 3728 fit again.
- **More on the cache, later on 2026-12-30**: ten more tests, the last ones of `cache`, `replace`
  and `cost` and all of `modes`, ran on the camera; all passed, put everything back, and needed no
  restart. `single` showed the rule wrong once more: a word fetched ahead is no use of the way. With
  no line fill as a use, though, the emulator gives 3752 stale words again, from any of 300 states
  of the cache before. The 24 words are in the two sets where a return goes to the last word of a
  line; with those line fills alone as uses it gives 3728, and all other results. Why is not known.
  `tags` was expected to show the page of the code that reads; it shows that of the program that
  invalidated the cache, also when a copy in another page reads.
- **The flash's speed, on 2026-12-30**: `readahead` ran twice on the camera, with the same result,
  and put everything back. It explains the 560 cycles that a second read of a word of the flash took
  after the first in `flashcache`: the CPU gets the first word before the line fill ends, and a line
  alone takes longer than one of several in a row, as the flash controller reads on by itself. The
  610 cycles of `window`, noted before as the cost of a word, are those of words 16 bytes apart, the
  slowest order of the five tried. `readahead2`, run twice after it, showed the rule behind all
  these times: the controller reads 8 words at a time, from the one asked for on, and a read of one
  of them waits for those before it.
- **`flush` in run_ram.py reads each of its addresses twice in a row**, for that rule: `FD28` loads
  its word once (*read*, `0x10558`), so with one read of each, as before, the eight line fills
  replaced the same way and the code's line could stay (*inferred*). Nothing was lost by it, as
  `FD2A` writes through the cache. In the emulator two reads of each evict the line, one does not
  (*run*).
- The broker passes `FD2A` only for `0x14`, the pointer (two values) and the 4 KiB at `0x7FE000`.

[tools/test_run_ram.py](../../tools/test_run_ram.py) tests the loader, the screen program, the
colour inversion, the loader for apps and the broker's rules against the stock firmware's own command code in an
emulator, without the cache.

### An app in the place of the stock firmware

[tools/run_app.py](../../tools/run_app.py) runs an app of ours, an ELF file linked at address 0, from
disk mode, until the camera is switched off. Tested in the emulator only, **not yet on the camera**.
With [load.s](../../tools/ram/load.s), loaded like `hello.s`:

1. It puts the app at the top of the free gap, below `0x7FE000`, 8 bytes in each command, since the
   broker passes no command that sends more. It looks again and again whether the gap is still free.
2. `load.s` gives the CRC-32 of the memory, read through `0xA0000000`, past the cache.
3. The last command is answered first. Then interrupts are masked, the sound is stopped as the stock
   firmware does after one (`0x63DAC`), with the volume at 0, and the DMA channels are reset. After
   29 ms, for the answer and the picture on its way, it copies the app to 0 and jumps there.

The copy is written through the cache, so that a line that holds an old word of the stock firmware
gets the new one; that the cache then agrees with the memory is *inferred* from its writing through
([cache](../hardware/soc/clocks-power.md#cache)). `load.s` refuses to start an app if bit 2 of
`R_CACHE_CTRL`, write back, is set. USB is left as it was, with nobody to answer the computer.

Before the last command, a failure puts back the pointer and the memory of `load.s`. The bytes
already written in the free gap stay.

All this is about the stock firmware's disk mode. If the camera shows the serial port of an app or
the loader of the [H92 SDK](../../sdk/README.md#a-serial-port-on-the-computer), `run_app.py` sends
the app there instead, without the broker.

## The screen

[tools/screen.py](../../tools/screen.py) draws with our own code,
[screen.s](../../tools/ram/screen.s), in disk mode with the patch: 91 frames started per second
(*seen* on 2026-12-29, from the computer's side; sending one takes 16 ms, so not all can have been
shown: [display](../hardware/soc/display.md)). The picture shows on the panel, upright (*seen*,
[photo](../../photos/hello-h92-onscreen.jpg)). With the projector then switched on by our own code
([projector.s](../../tools/ram/examples/projector.s)), the same picture is projected, upright
(*seen* by the owner, 2026-12-30).

- The framebuffer's address is in register `0xD05001E0` (*read*: `0x63ef8` writes it): `0x12CFC0`
  in disk mode (*seen*).
- It is 240 x 320, 16 bits a pixel, with the picture turned a quarter turn: the pixel (x, y) of the
  320 x 240 screen is at `x * 240 + 239 - y` (*seen*: read so, the stock firmware's picture is its
  USB logo, upright).
- The pixels are RGB565: `0xF800`, `0x07E0` and `0x001F` show as red, green and blue (*seen*, same
  photo). White looks light blue there, which may only be the photo's white balance (*inferred*).
- The stock firmware sends a frame by setting bit 0 of `0xD05002C0` with `0x15f4c` (*read*); the bit
  was back at 0 after our frames (*seen*).
- At the end of a frame, the handler `0x77960` takes the next one from a queue. The word at
  `0xD1A5C` is 0 when the stock firmware is not sending; the handler then gives no buffer back
  (*read*), so our frames do not disturb its queue. `screen.py` checks that word first.
- Our last picture stays until the stock firmware draws again.

**Inverting the colours**, to show whether the screen and the projector's panel share the bus and
the chip select: [tools/invert.py](../../tools/invert.py) with
[invert.s](../../tools/ram/invert.s). *Seen* on the camera on 2026-12-30: both pictures inverted
three times and came back to normal, so they share them. With the projector on, `python3 tools/invert.py [SECONDS [TIMES]]` sends the panel
`0x21`, waits (2 s by default) and sends `0x20`, also after an error or Ctrl-C.

- The code writes to the pins as the stock firmware does at start, with `R_TFT2_CTRL` at 0
  meanwhile, and interrupts off. It first waits for the word at `0xD1A5C` to be 0, for a limited
  time. It does not see a picture that a program of ours started.
- The routine at `0x63FA8` was not used: the stock firmware never calls it with this panel, and it
  leaves the controller in command mode ([display](../hardware/soc/display.md#tft-controller)).
- After each command it sends `0x2C`, or the panel would ignore the next pictures
  ([the panel](../hardware/camera/screen.md#the-panel)).
- The answer gives the levels read on the pins during the write strobe: `0x21` then `0x2C` on the
  camera, and in the emulator since it has levels on the pins. Bit 8 is `IOB0`, which reads 0 though
  it is set to 1; why is not known. The tool says so when the other pins differ.

## What the stock firmware does with the hardware

Choices of its software, not properties of the chip or the board. The words *seen*, *read* and *run*
are used [as in the hardware reference](../hardware/README.md#how-far-to-trust-it).

### The buttons

With v the [value of the ADC](../hardware/camera/buttons.md), up to 1400 there is no button. Above, v -
1400 gives the code, by the tables at `0xB1290` and `0xB12A8` (*read*): up to 500 code 2, 1000 code
8, 1500 code 7, 2000 code 1, 2500 code 12. The power button is code 9. Codes 1 and 7 are the closest
to a limit, 38 and 73 above it. A button counts after three equal readings (*read*, `0x203E0`).

A button held for 90 ticks of 10 ms sends its code with `0x4000` added, once (*read*, `0x71544`).

In the home menu 7 goes back, 8 forward, 1 opens, 12 opens the camera (*run*). The games' own start
screens draw the buttons beside what they do: the projector's sign for up, the camera's for down,
the triangles for left and right; in the box-pushing game code 2 moves up, 12 down, 7 left and 8
right (*run*).

The battery icon has steps at 435, 455, 465, 485 and 495. Below 415 the camera shuts down (*read*,
`0x206E0`), with "No Power" on the screen (*run*).

### The projector

- Code 2 held for 0.9 s turns `IOC6` over (*read*, *run*, *seen*); a short press does not. A third
  party's manual for the "Usteetic H92" describes the same: hold the projector button for a few
  seconds (from a search engine's summary; the page did not open).
- It refuses in its first 5 s (`0x20FE8`), and in Camera and Video (`0x20F50`); entering these
  switches the projector off. So does the shutdown (`0x239A4`).
- Connected to a computer, on the USB screen, the button works as usual: the projection shows that
  screen, the USB logo with "SS" (*seen*, *run*).
- With a charger (*read* only, `0x2140C`, `0x2AA74`): connecting it while the projector is on, or
  holding the button later, leads to the charging mode, which starts by writing 0 to the pin.
- After 120 s without a button (`0x20E68`; *read*, *run*), the screen's light (`IOC5`) goes out and
  the projector stays on; a button lights the screen again (*seen*, on the USB screen). The time-out
  that switches the camera off, 5 minutes at first, holds while it projects too (*run*).
- One table of set-up commands and one stream of pictures serve both panels. Switching the projector
  writes to no other register, but for lighting the screen (*read*, *run*).

### The blue LED

`IOC7` is 1 from start, 0 while a photo is taken, and blinks during an update and, a second each
way, while a video is recorded. It is still 1 after switching off on a charger (*run*). On the
camera it is lit while the camera is on, and goes off for a moment when a photo is taken (*seen*).

### The charger

Without a set-up packet in 2 s after a cable came, the battery icon moves, or when the camera was
switched on with the cable in, "Charging..." shows until a button is pressed (*run*). A bus reset
alone does not count as a computer. On the camera (*seen*): plugged into a charger while off, it
stays off and the red LED lights. Switched on, it shows "Charging..."
([photo](../../photos/charging-screen-power-led.jpg)); to the eye its background is black, as in the
emulator: the blue in the photo comes from the photo. Switched off again, the screen goes dark and
the red LED stays on.

### Switching off and on

To switch off, it clears bit 0 of
[`R_SYSTEM_POWER_CTRL0`](../hardware/soc/clocks-power.md#switching-off-and-on-again) (`0x98634`),
slows the CPU to 22.5 MHz, and waits. If it still runs, with a charger in or the power button held,
it waits for the button for 21 looks of 2.7 ms in a row, sets the watchdog to period 3 and loops
until that restarts the chip (*read*, *run*). On the camera, plugged into a charger while off,
switched on and then off again, the power button starts it once more with the charger still in
(*seen*). Whether it also does when the charger came while the camera was on is
[open](../hardware/open-questions.md#chip).

At start it goes on only if the power button is held 0.3 s after power-on, or if the alarm is
enabled in register `0x50` of the power unit (*read*, `0x20298`). **The alarm therefore does not
switch the camera on**, as far as its code shows: the start of the clocks clears `0x50` and `0x40`
first (`0x142D4` to `0x14304`), so the camera is off again after 0.4 s (*run*). The maker's driver
notes the wake-up in a variable before it clears them (*Generalplus SDK*), which this test does not
use. On the camera nothing lit up at the time of an alarm left on (*seen*, 2026-12-30), as the code
has it. The chip itself does start: with a test version of our firmware in the flash, which stays on
without the power button, the alarm switched the camera on with `0x06` in register `0x50`, and not
with `0x02` (*seen*, 2026-12-31, [photo](../../photos/alarm-switches-camera-on.jpg)). The page it
showed: flags `0x06`, enable `0x06`, 0.7 s after the alarm. In the second run the flag was read
afterwards: `0x02`, so the alarm had come. That camera then started as its cable was plugged in,
without the button. After a restart by the rescue program (`rescue.py restart`), with the cable in
and no button held, that same version did not come up, twice, and the power button was needed
(*seen*); why is not known.

The watchdog is fed by the audio task (`0x6531C`, priority 1, the most urgent) at each turn of a
loop, 50 ms apart at most (*read*, *run*). The task that answers USB commands has priority 11
(`0x10DB0`).

### Photos and videos

- **Photo** (*run*): the frame, 1152 x 864 after enlargement, or up to 8000 x 6000 from 640 x 480,
  goes through the JPEG codec in strips of 32 lines. Each strip is compressed on its own; the
  restart marker is written over the last byte of its end marker (*read*, `0x7BF10`). A thumbnail
  follows the picture in the file.
- **Video** (*run*): 960 x 720 at 30 pictures a second, which the codec enlarges to 1440 x 1080 for
  "1080P". The scaler's second output gives strips of 32 lines, used in turn, and the codec
  compresses each before its buffer is needed again. The file is an AVI with Motion JPEG and 16-bit
  sound, 16000 samples a second. Video records only with 400 MiB free on the card (*read*,
  `0x21A8C`).

### The sound of a video

The recorder (*read*, `0x77F0`) takes buffers of 16000 samples and hands on full ones only. At the
end of a video its "recording" flag is cleared first (`0x5CCC`); then it waits for the buffer that is
being filled, and drops it since the flag is off (`0x7914`). So the sound of a video is a whole
number of seconds, up to 1 s shorter than the picture, and a video under 1 s has none (*run*: 3 s of
sound for 3.6 s of picture).

The ten volume steps of the Setting menu are 6, 12, 18, 25, 31, 37, 44, 50, 56 and 63 in
[`R_DAC_PGA`](../hardware/soc/audio.md#output). Its own sounds have 16000 samples a second, music
the file's rate (*run*).

### Random numbers

The games take their pieces and places from
[`R_RANDOM0`](../hardware/soc/display.md#tft-controller), and the alarm which of three tunes it
plays (`0x70F7C`). So does the code that drops sounds after a
[failed check of the flash chip](#what-a-failed-check-does). The register is also written, to pass the time (*read*).

## Webcam or disk

The stock firmware chooses when its USB screen opens, by the state of the card, the byte at
`0xBCED3`: 0 none, 1 being prepared, 2 ready, 3 error. Only 2 gives the disk; anything else gives
the webcam, which then stays, even if the card becomes ready later (*read*, `0x2A7E4` to
`0x2A8CC`). The webcam has no bulk endpoint, so none of the vendor commands: tools that
need them find nothing to talk to.

When the camera starts with a cable and a card in, the two are in a race. In our emulator the card
is ready some 0.7 s after the start, and the USB screen opens after the start-up sound, at 4.3 s:
the disk comes. If the sound is left out, the screen opens at 0.68 s, just too early: the webcam
comes (*run*). The sound is left out only if the numbers of the flash chip are refused, and then
one time in four, at random ([firmware.md](#the-check-of-the-flash-chip)).
So a camera with its own flash chip should give the disk, unless its card takes more than some 4 s
to be ready (*inferred*); on the camera, how long that takes was not measured.

## Restart with a computer on the cable

After a reset, with a cable in and the power button up, the stock firmware switches itself off
(*run*; *read*, `0x20298` to `0x202C8`): it stays on only if the button is held, or for an alarm. So
a program that restarts the chip does not bring the disk back by itself. The branch at `0x202B0`
is the test of the button. A program can copy the stock firmware's image from the flash's window to
address 0 itself, as the BootROM does, write `0xEA000005` ("always") there in the copy, and jump
to 0: the disk comes back with nobody at the camera (*run*).

Two more changes in the copy (*run*):

- **The disk, never the webcam** ([words below](#words-of-the-restart)). The USB screen waits until
  the card is ready (state 2), but for 250 looks, some 7 s, at most, and then always starts the
  disk. The disk's set-up and its vendor commands need no card, and the disk looks for one itself
  once a second (*read*, `0x50D0`, `0x10700`, `0xF644`), so a card that comes later is found
  (*run*). The branch at `0x245CC` changes too: the task that watches the card (`0x245BC`) then
  leaves it alone while USB is in use, or it would mount a card that comes late, and make folders on
  it, while the computer uses it (*run*). Without the start-up sound the disk comes 1 to 2 s after
  the jump with a card in, and after 8 s without one (*run*); the sound adds up to 4 s. On the
  camera, with a card in: four times of four, after 4.0, 4.4 and 5.1 s without the sound, 5.7 s with
  it (*seen*).
- **No start-up sound**: `0xE3A00000`, `0xEA000021` from `0x65B0C` on. The player of
  sounds (`0x65AF0`) then returns 0 without playing, as it does by itself for a sound left out.
  Music does not play either; [four more changes](#to-silence-it) are for what does not use this
  player.

An earlier change waited only in state 1. On the camera, with a card in, the restart then gave the
disk once, after 3.9 s, and the webcam twice of two when the start-up sound was left out (*seen*).
The likely cause: the screen opened while the state was still 0, before the card's first answer
(*inferred*; *run* with a card that takes 400 ms to get ready).

The state of the chip at the jump matters little: the image's first instructions set supervisor
mode with interrupts off, switch the cache off, mask the interrupts, reset the four DMA channels,
clear the variables and set all the stacks (*read*, `0x3C` to `0x150`). So a jump from an interrupt
and one from the main program start alike (*run*), and what lies above the variables, from
`0x12B000` on, need not be 0 (*run*).

Before the jump, nothing should use the controller once its transceiver is off, an interrupt
included: the two restarts that did so ended with the camera off USB (*seen*; whether that is the
cause is an [open question](../hardware/open-questions.md)).

Without the stock firmware in the flash there is nothing to copy.

### Words of the restart

| Place | Word | New | Effect |
|---|---|---|---|
| `0x202B0` | `0x1A000005` | `0xEA000005` | Stays on as if the power button were held |
| `0x245CC` | `0x1A000002` | `0x1A0000FA` | The card's task leaves the card alone while USB is in use |
| `0x2A7E8` | `0xE2504002` | `0xE3500002` | Is the card ready? |
| `0x2A7EC` | `0x13A04001` | `0x12866001` | If not, counts the look |
| `0x2A7F0` | `0xEA000018` | `0xEA000032` | Goes on at `0x2A8C0` |
| `0x2A8B4` | `0x1A000001` | `0xE1A00000` | The disk, whatever the choice |
| `0x2A8C0` | `0xE3A01002` | `0x135600FA` | Not ready: were there 250 looks? |
| `0x2A8C4` | `0xE3A00002` | `0x1AFFFFC1` | If not, looks again |
| `0x2A8C8` | `0xEBFFDEF8` | `0xE3A06000` | Puts the counter back to 0 |
| `0x2A8CC` | `0xEB00E446` | `0xEAFFFFE1` | Goes on to the choice |

## To silence it

In a copy of its program in RAM (*run*; the volume and the last
stage are for a sound that would come another way):

| Place | Word | New | Effect |
|---|---|---|---|
| `0x65B0C` | `0xE59F0328` | `0xE3A00000` | The player of files, `0x65AF0`, returns 0 and plays nothing: buttons, start, music. Nothing was sent for a photo and the voices of the alphabet either |
| `0x65B10` | `0xEB000745` | `0xEA000021` | The same |
| `0x19320` | `0xE3A01010` | `0xE3A01000` | Volume 0 at the set-up, instead of 16 |
| `0x197DC` | `0xE1820000` | `0xE1A00002` | Volume 0 whatever is asked for: `0x197C8` is the only other writer (*read*) |
| `0x19494` | `0xE52DE004` | `0xE1A0F00E` | No rise of bits 3:0 of `R_DAC_CHA_CTRL` at the set-up |
| `0x19474` | `0x1381100F` | `0xE1A00000` | Nor for a sound |

Two callers send samples from the memory to the output themselves, not through that player:
`0x2137C` and `0x21F48` (*read*). Which sounds they are for is not known. My music, opened with
these changes, shows its player and stays at 00:00 (*run*).
