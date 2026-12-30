# The flash chip

Puya P25D64SH, 8 MiB, SPI NOR ([data sheet](../../../datasheets/P25D64SH_ds.pdf)), *seen* on the
board. Its controller: [spi-flash](../soc/spi-flash.md).

| Property | Value | Known |
|---|---|---|
| ID, command `0x9F` | The command returns `0x85 0x60 0x17` | *seen* |
| Unique ID, command `0x4B` | The command returns 16 bytes, after 4 dummy bytes | *seen* |
| Security registers, command `0x48` | There are three, of 1024 bytes each, at `0x1000`, `0x2000` and `0x3000`. Their first 256 bytes hold data. They are not locked | *seen* |
| Status registers, commands `0x05` and `0x35` | Both read 0 | *seen* |
| Erase and program time | A sector erase takes 16 ms, at most 25. A page program takes 1.6 ms, at most 2.5 | *data sheet* |
| Busy flag | Bit 0 of the first status register: 1 while the chip erases or programs. It then accepts only the commands that read the status | *data sheet* |
| Block protection | Bits 6:2 of the first status register select the protected blocks; bit 6 of the second inverts the selection | *data sheet* |
| Erase and program units | A page of 256 bytes is programmed at once. The chip erases sectors of 4 KiB, or everything with command `0x60` | *data sheet*, *read* |

**What it must hold for the camera to start**: the [image header](../soc/boot.md#image-header) and
the image. The stock firmware also compares the security registers with the unique ID, and limits
its menus if they do not match: [firmware.md](../../notes/firmware.md#the-check-of-the-flash-chip).
**Never erase the security registers.**
