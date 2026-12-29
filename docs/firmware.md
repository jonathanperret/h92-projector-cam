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

Once per power-on the firmware looks for **`C:\xno_upgrade.bin`** on the card (`C:` is the card).
The presence check is at code `0x722bc`: it opens the file (`0x559b8`) and keeps the handle at
`0xd1a2c`. When the handle is valid the updater at code `0x72518` runs (debug strings
`upgrade start.`, `erease`, `write...`, `upgrade success.`/`upgrade fail.`):

- It writes the file to flash **from offset 0, in 4 KiB blocks**: erase, program, read back,
  compare byte by byte, up to 3 tries per block (`cmp r6, #3`). The erase routine is chosen by the
  flash's JEDEC ID (`cmp sb, #0x5e` / `#0xef` at `0x725b8`), read at `0x498c`.
- **It checks nothing**: no size, header, model, version or checksum. The only comparisons in the
  routine are the read-back verify and the loop counters (*read* at `0x72518`-`0x72800`).
- Block count is `ceil(filelen / 0x1000)`; blocks past the file's end are left untouched (no extra
  trailing erase, unlike the K27).

So an update file is just our own dump with bytes changed, truncated to a 4 KiB boundary: blocks
left out of the file keep their current, correct content. [tools/mkupdate.py](../tools/mkupdate.py)
builds it.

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

Not yet done here (done on the K27): confirming the patch in an emulator, and writing flash from
the BootROM for recovery. See [next-steps.md](next-steps.md).
