# The flash chip

Puya P25D64SH, 8 MiB, SPI NOR ([data sheet](../../../datasheets/P25D64SH_ds.pdf)), *seen* on the
board. Its controller: [spi-flash](../soc/spi-flash.md).

| | | Known |
|---|---|---|
| ID, command `0x9F` | `0x85 0x60 0x17` | *seen* |
| Unique number, command `0x4B` | 16 bytes after 4 dummy bytes | *seen* |
| Security registers, command `0x48` | Three of 1024 bytes, at `0x1000`, `0x2000`, `0x3000`; hold data in their first 256 bytes, not locked | *seen* |
| Status registers, commands `0x05` and `0x35` | Both 0 | *seen* |
| Time to erase a sector, to program a page | 16 ms, at most 25; 1.6 ms, at most 2.5 | *data sheet* |
| Busy | Bit 0 of the first status register; the chip then obeys only what reads the status | *data sheet* |
| Protected blocks | Bits 6:2 of the first status register; bit 6 of the second turns them round | *data sheet* |
| Erase and write | Pages of 256 bytes, sectors of 4 KiB, whole chip by `0x60` | *data sheet*, *read* |

**What it must hold for the camera to start**: the [image header](../soc/boot.md#image-header) and
the image. The stock firmware also compares the security registers with the unique number, and
limits its menus if they do not match: [firmware.md](../../notes/firmware.md#the-check-of-the-flash-chip).
**Never erase the security registers.**

**In the emulator**: modelled, with the numbers of one real chip; erase and write take no time
unless a test sets `timed`; then they take the usual times above, the chip refuses commands
meanwhile, and the window reads `0xFF` (a *guess*).
