# The flash chip

Puya P25D64SH, 8 MiB, SPI NOR ([data sheet](../../../datasheets/P25D64SH_ds.pdf)), *seen* on the
board. Its controller: [spi-flash](../soc/spi-flash.md).

| | | Known |
|---|---|---|
| ID, command `9F` | `85 60 17` | *data sheet*; not read from the chip |
| Unique number, command `4B` | 16 bytes after 4 dummy bytes | *seen* |
| Security registers, command `48` | Three of 1024 bytes, at `0x1000`, `0x2000`, `0x3000`; hold data in their first 256 bytes, not locked | *seen* |
| Status registers, commands `05` and `35` | Both 0 | *seen* |
| Erase and write | Pages of 256 bytes, sectors of 4 KiB, whole chip by `60` | *data sheet*, *read* |

**What it must hold for the camera to start**: the [image header](../soc/boot.md#image-header) and
the image. The stock firmware also compares the security registers with the unique number, and
limits its menus if they do not match: [firmware.md](../../firmware.md#the-check-of-the-flash-chip).
**Never erase the security registers.**

**In the emulator**: modelled, with the numbers of the owner's chip; erase and write take no time.
