# Flash controller

`0xC0010000` (*read*, *run*). It gives the read-only window at `0xB0000000`, and sends commands.

| Offset | Meaning |
|---|---|
| 0 | Control: 0 ready, 10 data goes out, 13 write done, 14 nothing to read yet, 15 done (write 1 to clear) |
| 4 | 7:0 command, 9 command alone. **Writing it starts the transaction** |
| 8 | 14:12 what follows the command: 0 address and data on 4 wires, 2 address, 4 address and data, 5 data |
| C, 10 | Address, low and high 16 bits |
| 14 | Data to write, one byte |
| 18 | Data read, 4 bytes at a time |
| 1C, 20 | Number of bytes to write, to read |
| 24 | Set to `700` at start; role unknown |
| 2C | Bit 0: on; bits 15:8 set for an address above 16 MiB |
| 30 | Address in memory of the bytes to write |

**One command**: wait until it is ready; clear the done flag; write +C, +10, +30, +2C, +1C, +20, +8,
then +0, then +4. While bytes are due, wait until bit 14 of +0 is 0 and read +18. At the end, the
firmware puts the registers back as they were, for the window.

Reads of the unique number and of the security registers in this way were *seen* to work on the
camera, through the firmware's own routines.

## SPI0

`0xC0090000`: an ordinary SPI, on the same pins. Only the BootROM uses it, by [DMA](dma.md): +8 data
out, +10 data in. The chip select is then `IOD0`, and `0xC0000000+108` bits 15:14 choose the pins.

**In the emulator**: both are modelled; transactions take no time. That +30 works with the on-chip
RAM, and that +14 takes the bytes one by one, are *guesses*.

**Sources.** Firmware: `0x152F8`, `0x15DAC`, `0x8AA34`, `0x8AAB0`. BootROM: `0x20C4`, `0x28E4`,
`0x29AA`.
