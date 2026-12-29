# Memory card

`0xC0260000` (*read*, *run*). The *SDK* has this block at `0xC00A0000`, with the same offsets and
bits. The meanings of bits 3, 4, 5, 8, 9 and 13 of the status, and 9, 10 and 12 of the control, are
the *SDK*'s. `CMMAND` is spelt so there.

| Offset | Name | Meaning |
|---|---|---|
| 0 | `R_SDC_DATA_TX` | Data to the card |
| 4 | `R_SDC_DATA_RX` | Data from the card |
| 8 | `R_SDC_CMMAND` | 5:0 number, 6 stop the transfer, 7 go, 8 with data, 9 data goes out, 10 several blocks, 11 send clocks, 14:12 response (0 none, 2 the 136-bit one) |
| C | `R_SDC_ARGUMENT` | Argument |
| 10 | `R_SDC_RESPONSE` | Response, 32 bits at a time, high word first |
| 14 | `R_SDC_STATUS` | Write 1 to clear. 0 controller busy; 1 card busy; 2 command over; 3 data over; 4 wrong number in the response; 5 wrong check code in it; 6 response waiting; 7 data waiting; 8 room for data; 9 no answer in time; 10 wrong check code of the data; 13 interrupt from an SDIO card |
| 18 | `R_SDC_CTRL` | 7:0 clock divisor, 8 four data wires, 9 DMA, 10 SDIO interrupt, 11 on, 12 clocks when idle, 27:16 block length |
| 1C | `R_SDC_INTEN` | Interrupt enable; the firmware does not use it |
| 24, 28 | | Set to 3 and to a value from the clock at start; role unknown, not in the *SDK* |

The firmware treats errors 4, 5 and 9 alike. It waits for bit 8 at the end of a transfer, and does
not look at bit 3. DMA request `18` serves both directions.

A second controller is at `0xC0250000`; the firmware only writes its +18 at start (*run*).

The camera's card works with FAT32, 32 GB (*seen*): [usb-and-card.md](../../usb-and-card.md).

**In the emulator**: modelled, with an SDHC card; commands take no time.

**Sources.** Firmware: `0x10FA4` to `0x11870`, `0xC5C8`, `0xD27C`, `0xD354`.
