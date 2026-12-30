# Memory card

`0xC0260000` (*read*, *run*). The *SDK* has this block at `0xC00A0000`, with the same offsets and
bits. The meanings of bits 3, 4, 5, 8, 9 and 13 of the status, and 9, 10 and 12 of the control, are
the *SDK*'s. `CMMAND` is spelt so there.

| Offset | Name | Meaning |
|---|---|---|
| 0x0 | `R_SDC_DATA_TX` | Data to the card |
| 0x4 | `R_SDC_DATA_RX` | Data from the card |
| 0x8 | `R_SDC_CMMAND` | 5:0 number, 6 stop the transfer, 7 go, 8 with data, 9 data goes out, 10 several blocks, 11 send clocks, 14:12 response (0 none, 2 the 136-bit one) |
| 0xC | `R_SDC_ARGUMENT` | Argument |
| 0x10 | `R_SDC_RESPONSE` | Response, 32 bits at a time, high word first |
| 0x14 | `R_SDC_STATUS` | Write 1 to clear. 0 controller busy; 1 card busy; 2 command over; 3 data over; 4 wrong number in the response; 5 wrong check code in it; 6 response waiting; 7 data waiting; 8 room for data; 9 no answer in time; 10 wrong check code of the data; 13 interrupt from an SDIO card |
| 0x18 | `R_SDC_CTRL` | 7:0 clock divisor, 8 four data wires, 9 DMA, 10 SDIO interrupt, 11 on, 12 clocks when idle, 27:16 block length |
| 0x1C | `R_SDC_INTEN` | Interrupt enable; the stock firmware does not use it |
| 0x24, 0x28 | | Set to 3 and to a value from the clock at start; role unknown, not in the *SDK* |

The stock firmware treats errors 4, 5 and 9 alike. It waits for bit 8 at the end of a transfer, and
does not look at bit 3. DMA request `0x18` serves both directions.

A second controller is at `0xC0250000`; the stock firmware only writes its +0x18 at start (*run*).

The camera's card works with FAT32, 32 GB (*seen*): [usb-and-card.md](../../notes/usb-and-card.md).

The card's clock is the CPU's divided by 2 x (divisor + 1) (*read*, `0x11268`).

**Without a card** the stock firmware looks for one every 1.5 s, and for 1.4 s of them repeats
command 1, until 0.4 s and then 1 s are over (*read*, `0xCF1C`, `0xC5C8`; *run*). It polls the
status meanwhile, so the camera's processor is busy too (*inferred*).

**In the emulator**: modelled, with an SDHC card; commands take no time, but for one that nothing
answers: 48 clocks of the card for the command, and the 64 that the SD specification gives a card to
begin its answer. The emulator lets that time pass without running the polling loop.

**Sources.** Stock firmware: `0x10FA4` to `0x11870`, `0xC5C8`, `0xD27C`, `0xD354`.
