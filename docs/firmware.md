# Stock firmware

Read in [dumps/flash.bin](../dumps/flash.bin) (not run on the camera unless said). The code is ARM,
loaded to `0x20000000` and mirrored at 0; an address in the code is its offset in `flash.bin` minus
`0x200`. Disassemble with [tools/disasm.py](../tools/disasm.py) (`fw`, `rom`, `refs`, `callers`,
`str`), which reads the size from the `SPII` header.

- Header at 0: `SPII`, source `0x30000200`, destination `0x20000000`, start address 0, code size
  `0xB5400`. Build date `Jul 30 2026` at code `0x23860`, matching the version string
  `U80-H92-H63P-3030A-260730` at code `0x722f4` (flash `0x2C8E0`).
- Same 32 KiB BootROM as the K27 (dumps identical), so the K27's BootROM notes apply here.

## The update from the SD card

The file is **`C:\xno_upgrade.bin`**, in the card's root (`C:` is the card). All of this is *read*
in the code; the updater was also run in an emulator (its own instructions, with the SPI transfers,
files and display replaced by models), which gave the same results.

**What starts it.** When the card has been mounted, the card task (code `0x24790`) checks the
firmware's main state; in state 0 (start-up) or 2 it calls `0x722bc`, which opens the file and
keeps the handle at `0xd1a2c`. If the file opens, an event sends the start-up code (`0x23e14`) to
state 10, the updater at `0x72518`. No key press or confirmation is asked for. What state 2 does
with that event is not read.

**What it checks.** Nothing about the file: no size, header, model, version, checksum or signature.
The only test is a comparison of each block read back from flash with the block read from the file.

**What it does**, in order:

1. Reads the flash's JEDEC ID (`0x498c`, command `9Fh`) and keeps the manufacturer byte.
2. If that byte is `0x5E` or `0xEF`, it erases 4 KiB sectors one at a time, as it goes. **For any
   other maker it erases the whole chip first** (`0x725d0` -> `0x64a18` -> `0x1582c`, command
   `60h`). This camera's flash is a Puya, whose manufacturer ID is `85h`
   ([data sheet](../datasheets/P25D64SH_ds.pdf), 10.26; the ID has not been read from the chip), so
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
- Any file of that name is accepted, even an empty one, and destroys the firmware.
- From the chip erase to the write of block 0, a loss of power leaves no boot header. The BootROM
  should then come up over USB (*inferred* from the entry with the SO pin grounded).

[tools/mkupdate.py](../tools/mkupdate.py) builds the file: our whole dump with one byte changed.

## Unlocking the USB memory commands (the K27 patch, here)

In disk mode (`1b3f:8301`) the firmware answers USB vendor commands through a dispatcher
(handshake at code `0x103e4`, command decode at `0x10778`). The structure is the K27's:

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
*seen* on the camera: `FD28`/`FF28` return NOT READY.

**One-byte patch**: code `0x10794`, `mov r0, #1` -> `mov r0, #2`. In the file that is **offset
`0x10994`, `0x01` -> `0x02`**. The handshake then opens the lock, exactly as the K27's
`0x2E730`/`0x2E930` patch does. The memory read/write commands (and so running our own code from
RAM) become reachable over USB after the handshake, as on the K27.

The [emulator](../emulator/README.md) confirms the patch: the command code then reads and writes
memory after the handshake. Not yet done here (done on the K27): writing flash from the BootROM for
recovery. See [next-steps.md](next-steps.md).
