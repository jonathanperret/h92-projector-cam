# DMA

`0xD0300000`: four channels, `0x40` apart (*read*, *run*).

| Offset in the channel | Name, for channel 0 | Meaning |
|---|---|---|
| 0x0 | `R_DMA0_CTRL` | 0 start; 9 reset; 10 the peripheral is the destination, 11 it is the source; 13:12 unit (0 byte, 1 halfword, 2 word); 14 paced by a peripheral. *SDK* only: 1 busy; 2 and 3, 8 request and interrupt; 4 and 5 addresses go down; 6 and 7 destination and source stay; 15 a second transfer may be queued; 17:16 burst |
| 0x4 | `R_DMA0_SRC_ADDR` | Source |
| 0x8 | `R_DMA0_TAR_ADDR` | Destination |
| 0xC | `R_DMA0_TX_COUNT` | Count, in units |
| 0x10, 0x14 | `R_DMA0_SPRITE_SIZE`, `R_DMA0_TRANSPARENT` | Size and transparent colour, for copies of a sprite (*SDK*) |
| 0x18 | `R_DMA0_MISC` | 11:4 time allowed, 12 transparent colour on, 14 write error (*SDK*) |

| Offset | Name | Meaning |
|---|---|---|
| 0x1F0 | `R_DMA_LINE_LEN` | Line length (*SDK*) |
| 0x1F4 | `R_DMA_DEVICE` | Request number of each channel, 4 bits a channel |
| 0x1F8 | `R_DMA_CEMODE` | Bits 11:8: the fifth bit of the request of channels 0 to 3 (*read*; the *SDK* has no such bits) |
| 0x1FC | `R_DMA_INT` | Bit n: channel n done; bit n + 4: out of time, which our code takes as a failure; bit n + 8: busy (*SDK*). Write 1 to clear |

**Control as written** (*read*): `0x22109` for a copy (BootROM, seen below); `0x498D` from SPI0 and
`0x454D` to it (BootROM); `0x2698D` from the card and `0x2654D` to it (stock firmware, `0x1AA80`).
So bits 2 and 7 go with a peripheral as the source, 2 and 6 as the destination, 3 and 8 are always set, and
a count of words that 8 divides gets burst 2, one that only 4 divides burst 1. The time allowed is
255 in the BootROM; for the card, a quarter of the blocks, between 64 and 255.

| Request | Peripheral | Its data register |
|---|---|---|
| `0x06` | SPI0, out | `0xC0090008` |
| `0x07` | SPI0, in | `0xC0090010` |
| `0x0A` | Sound output | `0xC00E0004` |
| `0x0F` | Microphone | `0xC0200014` |
| `0x18` | Card, both ways | `0xC0260000` out, `0xC0260004` in |

**The *SDK*'s request numbers do not hold here**: SPI0 is `0x9` and `0xA` there, sound `0x1`.

Interrupt line `0x38` for all channels.

**Control words of the stock firmware** (*read*, `0x1A6AC`; *run*): bits 0, 3 and 8 and the unit
always; for a peripheral bits 14 and 2 too, with 10 and 6 if it is the destination, 11 and 7 if it
is the source: `0x554D` for sound. A single transfer also has a burst: 17:16 = 2 for a count that is
a multiple of 8, 1 for one of 4. A stream has none: at the end of a buffer the channel is left on,
and source, target and count alone, in this order, start the next (`0x1AE14`).

A copy in memory of 64 words on channel 3, control `0x22109`, was right (*seen*). The addresses were
those of the SDRAM at `0x20000000`. **Mind the [cache](clocks-power.md#cache)**.

**Example:** [dma](../examples.md#dma-a-copy-and-the-cache).

The stock firmware has code for four more channels from +0x200, and resets them at start (*read*);
the *SDK*'s chips have these eight, the data sheet knows four in all. On the camera channel 4 does
not run: no end, and nothing copied (*seen*); 5 to 7 were not tried.

**In the emulator**: channels 0 to 3; a transfer is done at once, but for sound. For the next buffer
of a channel that is on, the stock firmware writes source, target and count, in this order (*read*,
`0x1AECC`); that the count starts it is a *guess*.

**Sources.** Stock firmware: `0x19A40` to `0x1AA80`. BootROM: `0x2610`, `0x29AA`.
