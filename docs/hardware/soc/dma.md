# DMA

`0xD0300000`: four channels, `0x40` apart (*read*, *run*).

| Offset in the channel | Name, for channel 0 | Meaning |
|---|---|---|
| 0 | `R_DMA0_CTRL` | 0 start; 9 reset; 10 the peripheral is the destination, 11 it is the source; 13:12 unit (0 byte, 1 halfword, 2 word); 14 paced by a peripheral. *SDK* only: 1 busy; 2 and 3, 8 request and interrupt; 4 and 5 addresses go down; 6 and 7 destination and source stay; 15 a second transfer may be queued; 17:16 burst |
| 4 | `R_DMA0_SRC_ADDR` | Source |
| 8 | `R_DMA0_TAR_ADDR` | Destination |
| C | `R_DMA0_TX_COUNT` | Count, in units |
| 10, 14 | `R_DMA0_SPRITE_SIZE`, `R_DMA0_TRANSPARENT` | Size and transparent colour, for copies of a sprite (*SDK*) |
| 18 | `R_DMA0_MISC` | 11:4 time allowed, 12 transparent colour on, 14 write error (*SDK*) |

| Offset | Name | Meaning |
|---|---|---|
| 1F0 | `R_DMA_LINE_LEN` | Line length (*SDK*) |
| 1F4 | `R_DMA_DEVICE` | Request number of each channel, 4 bits a channel |
| 1F8 | `R_DMA_CEMODE` | Bits 11:8: the fifth bit of the request of channels 0 to 3 (*read*; the *SDK* has no such bits) |
| 1FC | `R_DMA_INT` | Bit n: channel n done; bit n + 4: out of time, which our code takes as a failure; bit n + 8: busy (*SDK*). Write 1 to clear |

| Request | Peripheral | Its data register |
|---|---|---|
| `06` | SPI0, out | `0xC0090008` |
| `07` | SPI0, in | `0xC0090010` |
| `0A` | Sound output | `0xC00E0004` |
| `18` | Card, both ways | `0xC0260000` out, `0xC0260004` in |

**The *SDK*'s request numbers do not hold here**: SPI0 is 9 and 10 there, sound 1.

Interrupt line `0x38` for all channels.

The firmware has code for four more channels from +200, and resets them at start (*read*); the
*SDK*'s chips have these eight, the data sheet knows four in all.

**In the emulator**: channels 0 to 3; a transfer is done at once, but for sound. That a channel left
on goes on when its source is written is a *guess*.

**Sources.** Firmware: `0x19A40` to `0x1AA80`. BootROM: `0x2610`, `0x29AA`.
