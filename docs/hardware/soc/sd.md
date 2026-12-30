# Memory card

`0xC0260000`, an SD/MMC host controller (*read*, *run*). The *Generalplus SDK* has this peripheral
at `0xC00A0000`, with the same offsets and bits. The meanings of bits 3, 4, 5, 8, 9 and 13 of the
status, and 9, 10 and 12 of the control, are the *Generalplus SDK*'s. `CMMAND` is spelt so there.

| Offset | Name | Meaning |
|---|---|---|
| 0x0 | `R_SDC_DATA_TX` | Data word to send to the card |
| 0x4 | `R_SDC_DATA_RX` | Data word received from the card |
| 0x8 | `R_SDC_CMMAND` | Command to send. Bits 5:0: command index. Bit 6: write 1 to stop the transfer. Bit 7: write 1 to start the command. Bit 8: 1 = the command has a data stage. Bit 9: direction of the data: 1 = to the card, 0 = from the card. Bit 10: 1 = multiple blocks. Bit 11: write 1 to send clocks. Bits 14:12: type of the response; 0: none; 2: 136 bits |
| 0xC | `R_SDC_ARGUMENT` | Argument of the command |
| 0x10 | `R_SDC_RESPONSE` | Response of the card, read 32 bits at a time, high word first |
| 0x14 | `R_SDC_STATUS` | Status; each condition holds while its bit is 1, and writing 1 to a flag clears it. Bit 0: the controller is busy. Bit 1: the card is busy; up to date only after clocks were sent with bit 11 of `R_SDC_CMMAND`. Bit 2: the command is complete. Bit 3: the data transfer is complete. Bit 4: wrong command index in the response. Bit 5: CRC error in the response. Bit 6: a response has been received. Bit 7: the receive buffer is full. Bit 8: the transmit buffer is empty. Bit 9: response timeout. Bit 10: CRC error in the data. Bit 13: interrupt from an SDIO card |
| 0x18 | `R_SDC_CTRL` | Control. Bits 7:0: clock divisor. Bit 8: bus width: 1 = 4 bits, 0 = 1 bit. Bit 9: 1 enables DMA. Bit 10: 1 enables the SDIO interrupt, 0 disables it. Bit 11: 1 enables the controller, 0 disables it. Bit 12: 1 keeps the clock running when idle. Bits 27:16: block length in bytes |
| 0x1C | `R_SDC_INTEN` | Interrupt enable: 1 in a bit enables its interrupt, 0 disables it. The stock firmware has a routine for it, but does not use the interrupts |
| 0x24, 0x28 | | Roles unknown, not in the *Generalplus SDK*. The stock firmware initialises +0x24 to 3 and +0x28 to 100000 / (65536 / clock in MHz), 219 at 144 MHz |

The stock firmware treats errors 4, 5 and 9 alike. It waits for bit 8 at the end of a transfer, and
does not look at bit 3. DMA request `0x18` serves both directions.

**Pins** (*read*). Bits 24:21 of `R_FUNPOS0` (`0xC0000108`) select them. The stock firmware sets the
field to 8, bit 24, which the *Generalplus SDK* calls
`SDC1_IOD10_IOD11_IOC13_IOD13_IOC14_IOC15`, and configures three pins: `IOD10` and `IOD13` as inputs
with their output bit 1 (command and data, *inferred*; which is which is not known), `IOD11` with
direction 0 and attribute 1 (clock, *inferred*: the *Generalplus SDK* leaves this one alone without
a pull-up). It only notes the numbers of `IOC13` to `IOC15`, the other data lines.

**1-bit bus.** The stock firmware never uses the 4-bit bus with an SD card, only with an MMC card:
it selects 1 bit, and its path for SD cards keeps that (*read*). Whether the board connects the
three other data lines to the socket is [open](../open-questions.md#chip).

A second controller is at `0xC0250000`; the stock firmware only writes its `R_SDC_CTRL` (+0x18) at
initialisation (*run*).

The camera's card works with FAT32, 32 GB (*seen*): [usb-and-card.md](../../notes/usb-and-card.md).

The card's clock is the CPU's divided by 2 x (divisor + 1) (*read*).

## Sequences

All *read* in the stock firmware, and *run*. Command values are those written to `R_SDC_CMMAND`
(+0x8), without bit 7.

**To send a command:**

1. Poll `R_SDC_STATUS` (+0x14) until bit 0 is 0; write `0xFFFF` to it.
2. Write the argument to `R_SDC_ARGUMENT` (+0xC), then the command with bit 7 set to `R_SDC_CMMAND`.
3. Wait for bit 6 of `R_SDC_STATUS` and read `R_SDC_RESPONSE` (+0x10), once or four times. Bits 4, 5
   or 9 are a failure.

**Card initialisation:**

1. Stop a transfer in progress (`0x40`).
2. `R_SDC_CTRL` (+0x18) = `0x020002B3` (400 kHz, blocks of 512 bytes, DMA, 1-bit bus); write +0x24
   and +0x28; set bit 11 of `R_SDC_CTRL`.
3. Send clocks (`0x800`), then command 0, twice.
4. `0x1008` with argument `0x1AA`.
5. `0x1037` and `0x3029` with `0x40200000`, or `0x200000` for a card that did not answer command 8,
   until bit 31 of the response is set, for 1 s at most.
6. `0x2002`; `0x6003`; `0x7007` to select the card.

**Bus speed:** read the card's SCR register (`0x1133`, 8 bytes); from version 1.10 on, command 6
(`0x1106`) with `0x00FFFF01`, then `0x80FFFF01` if the card supports high-speed mode. These 64 bytes
and the 8 are read from `R_SDC_DATA_RX` (+0x4), with the block length set to match. The clock
requested is at most 50 MHz, which gives divisor 1, 36 MHz; if that fails 25 MHz, divisor 2, 24 MHz.

**To read blocks:**

1. Send clocks until bit 1 of `R_SDC_STATUS` is 0.
2. Read `R_SDC_DATA_RX` once or twice to empty it.
3. Send `0x1512` (or `0x1111` for one block); wait for bit 2.
4. Start the DMA, control `0x2698D`.
5. When it is done, wait for bit 8 and check bit 10.
6. For multiple blocks, write `0x40` and wait until the bit falls, then send `0x100C`, then send
   clocks until bit 1 is 0.

**To write blocks:** the same with `0x1719` (`0x1318`) and DMA control `0x2654D`. The stock firmware
waits for the card to finish before its next command, not after the transfer.

**Reset the DMA channel before a write that follows a read**, by writing `0x200` to its control
register before its other registers ([why](dma.md#channel-left-enabled-after-a-transfer)). Without
the reset, the write goes wrong and no error is reported: the controller computes the CRC of
whatever words it receives. *Seen*, 1-bit bus, 36 MHz:

- the card receives 8 zero words, then the data one word late over all the blocks, and the last word
  is missing; other shifts occur too;
- in a write of multiple blocks, the last block keeps its old contents and the others are right: the
  controller received too few words;
- the DMA never completes.

With the reset, 6640 of 6640 writes were right, where 6900 of 6900 were wrong without it (*seen*).

**Timing of a write:**

- After the command, bit 0 of `R_SDC_STATUS` is 1 within 200 CPU cycles, bit 6 is set after some 380
  and bit 2 after some 450, at 144 MHz with the card at 36 MHz (*seen*).
- When bit 8 is set at the end, the last two words, the CRC and the card's CRC status response are
  not over yet (*inferred*): keep the card's clock running for 128 cycles more. The CRC and the
  response take 89 of them.
- The card is ready for the next command when command 13 reports its state 4 and ready for data.

**Without a card** the stock firmware looks for one every 1.5 s, and for 1.4 s of them repeats
command 1, with timeouts of 0.4 s and then 1 s (*read*, *run*). It polls the status meanwhile, so
the CPU is busy too (*inferred*).

**Sources.** Stock firmware: `0x10FA4` to `0x11870`, of which `0x110B8` and `0x11140`
(initialisation), `0x11268` (clock), `0x11420` and `0x1145C` (command), `0x114D4` (read), `0x11584`
(write); `0xBB38` to `0xD54C`, of which `0xBF9C` (MMC cards), `0xC0A8` (SD cards, bus speed),
`0xC5C8` (initialisation, repeated without a card), `0xC690` (1-bit bus), `0xCF1C` (search for a
card), `0xD16C` and `0xD27C` (read), `0xD1F8` and `0xD354` (write); pins `0x11D14`, `0x120C4`.
