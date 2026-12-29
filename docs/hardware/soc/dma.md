# DMA

`0xD0300000`: four channels, `0x40` apart (*read*, *run*).

| Offset in the channel | Meaning |
|---|---|
| 0 | Control: 0 start, 9 reset, 10 the peripheral is the destination, 11 it is the source, 13:12 unit (0 byte, 1 halfword, 2 word), 14 paced by a peripheral |
| 4 | Source |
| 8 | Destination |
| C | Count, in units |
| 10, 14 | Size and transparent colour, for copies of a sprite (*SDK*) |
| 18 | Unknown (`MISC` in the *SDK*) |

| Offset | Meaning |
|---|---|
| 1F0 | Line length (*SDK*) |
| 1F4 | Request number of each channel, 4 bits a channel |
| 1F8 | Bits 11:8: the fifth bit of the request of channels 0 to 3 |
| 1FC | Bit n: channel n done; bit n + 4: failed. Write 1 to clear |

| Request | Peripheral | Its data register |
|---|---|---|
| `06` | SPI0, out | `0xC0090008` |
| `07` | SPI0, in | `0xC0090010` |
| `0A` | Sound output | `0xC00E0004` |
| `18` | Card, both ways | `0xC0260000` out, `0xC0260004` in |

Interrupt line `0x38` for all channels.

The firmware has code for four more channels from +200, and resets them at start (*read*); the data
sheet knows four in all.

**In the emulator**: channels 0 to 3; a transfer is done at once, but for sound. That a channel left
on goes on when its source is written is a *guess*.

**Sources.** Firmware: `0x19A40` to `0x1AA80`. BootROM: `0x2610`, `0x29AA`.
