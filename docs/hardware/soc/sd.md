# Memory card

`0xC0260000` (*read*, *run*).

| Offset | Meaning |
|---|---|
| 0 | Data to the card |
| 4 | Data from the card |
| 8 | Command: 5:0 number, 6 stop the transfer, 7 go, 8 with data, 9 data goes out, 10 several blocks, 11 send clocks, 14:12 response (0 none, 2 the 136-bit one) |
| C | Argument |
| 10 | Response, 32 bits at a time, high word first |
| 14 | Status (write 1 to clear): 0 controller busy, 1 card busy, 2 command over, 6 response waiting, 7 data waiting, 8 transfer over, 10 transfer failed; 4, 5 and 9 errors |
| 18 | Control: 7:0 clock divisor, 8 four data wires, 11 clock on, 27:16 block length |
| 1C | Interrupt enable; the firmware does not use it |
| 24, 28 | Set to 3 and to a value from the clock at start; role unknown |

The three errors are treated alike by the firmware, so which one means "no answer" is not known. DMA
request `18` serves both directions.

A second controller is at `0xC0250000`; the firmware only writes its +18 at start (*run*).

The camera's card works with FAT32, 32 GB (*seen*): [usb-and-card.md](../../usb-and-card.md).

**In the emulator**: modelled, with an SDHC card; commands take no time.

**Sources.** Firmware: `0x10FA4` to `0x11870`, `0xC5C8`, `0xD27C`, `0xD354`.
