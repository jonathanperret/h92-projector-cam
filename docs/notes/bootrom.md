# BootROM

`GP15F$iROM_V0.0.1`, 32 KiB at `0xF0000000`, dumped to `dumps/bootrom.bin`. The dump is identical to
that of the K27, another print camera, so what was *read* in the code there holds here.

How each fact is known: *read* in the code of the dump (addresses are offsets in it, the code is
Thumb), *seen* on this camera, *seen on the K27* (and not on this camera), *run* in
[our emulator](../../emulator/README.md), or *inferred*.

## How it chooses its mode

At `0x39C2` (*read*):

1. It keeps bits 0, 2, 3 and 4 of register `0xC0000140`, the startup straps, at `0xF80001EC`, and
   prints `IOTRAP = 0x%x` on the serial port.

   | Bits | Mode |
   |---|---|
   | 0 and 2 set | ICE (debugger) |
   | 4-3 = `01` | USB, mode `0x11`, whatever is in the flash |
   | 4-3 = `11` | USB, mode `0x20` ("ISP") |
   | others | Flash boot |

2. Flash boot (`0x33D8`) looks for a header at `0xB0000000`, ten times, then by SPI on three sets of
   pins. The test: word 0 is `SPII`, and word 5 is word 1 XOR `SPII`. There is no checksum over the
   code.
3. With no valid header it goes to the USB loop (`0x3792`). Until a computer has reset the bus, it
   tries the flash again from time to time. The loop's argument decides: 0 here; 1 when the straps
   ask for USB, and then it never looks at the flash (*read*, `0x37B4`; *run*). A program that calls
   `0x37E6` itself gives 1 in `r1`: else a valid header starts the camera again after about 0.15 s
   of the emulator's time (*run*).

So **a flash whose header is wrong leads to USB by itself** (*run*; the needle below does the same,
*seen*). A flash with a valid header and broken code does not: only the needle or the straps help.
Where the straps are is a lead only: [next-steps.md](next-steps.md), step 5.

To force it, hold pin 2 (DO) of the flash to ground while the processor starts, and lift the needle
once `1b3f:8006` appears (*seen*, [dumps/README.md](../../dumps/README.md)). On the K27 the mode then
stayed for as long as USB was plugged in, 16 minutes at least (*seen on the K27*; not timed on this
camera).

## Memory in this mode

| Address | What |
|---|---|
| `0xF0000000` | BootROM, also at 0 |
| `0xF8000000` | Internal RAM: 4 KiB, from "4KB SRAM for local data buffer" in the [data sheet](../../datasheets/GPCV2247FV10_ds.pdf) (*inferred* to be this one) |
| `0xB0000000` | The flash, read as memory, with no preparation (*seen*: our dump) |
| `0x20000000`, `0xA0000000` | Main RAM, not set up in this mode |
| `0xC0000000`, `0xD0000000` and up | Registers |

The internal RAM (*read* in the reset code, `0x118` to `0x1AC`, unless said):

| Address | Use |
|---|---|
| `0xF8000000` to `0xF8000A03` | Variables. `0xF8000170`: state of the USB disk code; `0xF80001BC`: pointer to the command dispatcher |
| `0xF8000200`, `0xF8000400` | Two buffers of 512 bytes for `FF28` and `FF2A` |
| `0xF8000600` | Command and answer buffer; commands are 31 bytes long. The pointer to it is at `0xF8000178` |
| `0xF8000640` to `0xF80009FF` | Not used in USB mode (*run*: a pattern there survives the commands we use). Our code goes here |
| up to `0xF8000F84` | Stacks. In use down to `0xF8000E9C` at most with our code (*run*) |

**Each `INQUIRY` moves the command buffer 36 bytes on**: its handler (`0xBB2`) adds the length sent
to the pointer at `0xF8000178`, and nothing takes it back (*read*). macOS sends four when the camera
is plugged in, which puts the buffer at `0xF8000690`, inside the memory we use (*seen*): commands
then overwrite our code. The tool first sets the pointer back to `0xF8000600`.

## Commands

USB mass storage, bulk-only, with 16-byte command blocks: bytes 0-1 the command, bytes 14-15 `GP`,
numbers most significant byte first. The dispatcher is at `0x1730`.

| Command | What | State |
|---|---|---|
| `F0F0` + 7 bytes | Handshake: answers their sum XOR `0x4750`. Opens the commands below | *seen* |
| `FF28` + address (4), type (1), count of 512 bytes (2) | Read memory. The type is ignored (*read*) | *seen* |
| `FF2A` + the same | Write memory | *seen* |
| `FD28` + address | Read a 32-bit word | *seen* |
| `FD2A` + address | Write a 32-bit word | *seen* |
| `FFFF` + address | Call an address. The code called must repair the USB state itself, or the next command calls it again | *read*; not used |
| `F001`, `F010`, `F0FF` | Answers 1 byte; answers 2 bytes; opens the commands as the handshake does | *read* |
| `FF61` | Wait, in ms | *read* |
| `FF62`, `FF63` | Processor clock in MHz, with and without the RAM calibration | *read* |
| `FF64` to `FF6D` | Main RAM: set-up, calibration, type, size, timing | *read* |

None of them writes the flash (*read*). The stock firmware has its own copy of `F0F0` to `FF2A`,
where the function that moves the blocks of `FF28` and `FF2A` is never called
([firmware.md](firmware.md)); in the BootROM the USB loop calls it (`0xE10`). On a related chip,
that of the Godox C100 camera, `FD2A` with a function's address to `0xD0667806` calls it, and `F010`
stops USB (from the K27's notes, after other people's work on the C100; not tried on this camera).

## Writing the flash

**It works** (owner's conclusion, 2026-12-30). Tried from the camera's BootROM: one blank sector
(`0x7F0000`) was erased, programmed, read back and erased again; the rest of the flash was unchanged
(*seen*). Rewriting many sectors, the header's included, was done in the emulator (*run*).

[write_flash.py](../../tools/write_flash.py) makes the flash equal to an image, so a camera that no
longer starts can be repaired without opening it if its header is blank, or with the needle.

1. The tool puts [our code](../../tools/ram/flash.inc) (892 bytes) at `0xF8000640` with `FD2A`, and its
   address in the pointer at `0xF80001BC`. The code answers one more command, `F1F1`, and passes the
   others to the stock dispatcher. The method is the one used in
   [the stock firmware](firmware.md#running-our-own-code-from-ram).
2. `F1F1` reads the chip's ID, erases a 4 KiB sector, or programs 512 bytes from `0xF8000400`, where
   `FF2A` has put them. It has its own driver for the flash controller, a copy of what the stock
   firmware does (`0x152F8`), since the stock firmware is not in RAM in this mode. A checksum in the
   command must match the buffer.
3. The tool saves the flash as it was, writes only the sectors that differ, and reads each back
   through `0xB0000000`.

The first sector, with the header, goes first and is written last (*run*):

1. The header's first word is made 0, then its sector is erased. Nothing else is touched before the
   sector reads back as blank.
2. All other sectors that differ, each erased, written and read back; then the whole flash is read
   and compared once more.
3. The first sector but for its first word, and that word at the very end, alone.

So at each moment before the last there is no header, or no whole one: the BootROM comes back to
USB, and the tool can be run again. Until 2026-12-30 the tool did not check that first erase. Had it
failed, the old header would have stayed in front of a program half replaced, which only the needle
repairs.

The broker refuses the operations that change the flash unless it is started with
`--allow-flash-write`: start it so only with the owner's go-ahead.

What the trials showed, in disk mode first (*seen*):

- The chip's ID is `85 60 17`, as in its data sheet, and its status is 0: nothing is protected.
- **The flash controller cannot fetch its data from the internal RAM**: it programmed 512 zeros,
  while the buffer held the right bytes. The stock firmware only ever gives it main RAM, which is
  not set up in the BootROM.
- Given one by one through the controller's `+0x14`, the bytes are programmed correctly. The stock
  firmware contains code for this (`0x154F0`), but no use of it was found (*read*). The tool always
  works this way.
- In the BootROM's USB mode, commands reach the flash with no other preparation, and `FF2A` works.
  USB ran at full speed there (64-byte packets); the 8 MiB were read in less than 20 s.

`python3 tools/test_write_flash.py` runs the tool and the broker's rules against the emulated
BootROM: lost header, blank flash, an interruption, refusals. The stock firmware then starts.

## Out of the USB mode without the buttons

A few instructions in the internal RAM restart the chip with the watchdog, and the program in the
flash starts (*seen*, 2026-12-30). They go where `flash_rom.bin` goes, `0xF8000640`, and are
called through the same pointer, `0xF80001BC`:

1. Interrupts off.
2. `0xA12B` to `0xD0000088`, `0x2495` to `0xD000008C`.
3. `0x8000` to `0xD0000028`, then a loop without end.

Without step 2 the watchdog did not start, and the camera hung until its Reset button was pressed
(*seen*). So the two values do unlock the control register.
