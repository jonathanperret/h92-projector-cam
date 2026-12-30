# DMA

`0xD0300000`: four channels, `0x40` apart (*read*, *run*).

| Offset in the channel | Name, for channel 0 | Meaning |
|---|---|---|
| 0x0 | `R_DMA0_CTRL` | Control. Bit 0: start. Bit 9: reset. Bit 10: the destination is a peripheral. Bit 11: the source is a peripheral. Bits 13:12: transfer unit: 0 byte, 1 halfword, 2 word. Bit 14: the transfer is paced by the peripheral's requests. Known from the *Generalplus SDK* only: bit 1: busy; bits 2, 3 and 8: request and interrupt settings; bits 4 and 5: decrement the addresses; bit 6: fixed destination address; bit 7: fixed source address; bit 15: a second transfer may be queued; bits 17:16: burst length |
| 0x4 | `R_DMA0_SRC_ADDR` | Source |
| 0x8 | `R_DMA0_TAR_ADDR` | Destination |
| 0xC | `R_DMA0_TX_COUNT` | Count, in units |
| 0x10, 0x14 | `R_DMA0_SPRITE_SIZE`, `R_DMA0_TRANSPARENT` | For [copies of a sprite](#copy-a-sprite). +0x10: stride of the source in pixels, 0 for a linear copy. +0x14: transparent colour (*seen*) |
| 0x18 | `R_DMA0_MISC` | Bits 11:4: timeout, 0 for none. Bit 12: 1 enables the transparent colour (*seen*). Bit 14: write error (*Generalplus SDK*) |

| Offset | Name | Meaning |
|---|---|---|
| 0x1F0 | `R_DMA_LINE_LEN` | Stride of the destination in pixels, for copies of a sprite; one register for all channels (*seen* on channel 3) |
| 0x1F4 | `R_DMA_DEVICE` | Request number of each channel, 4 bits a channel |
| 0x1F8 | `R_DMA_CEMODE` | Bits 11:8: the fifth bit of the request of channels 0 to 3 (*read*; the *Generalplus SDK* has no such bits) |
| 0x1FC | `R_DMA_INT` | Status of the channels, n from 0 to 3; a bit reads 1 when its condition is true; write 1 to it to clear it. Bit n: the transfer of channel n is done. Bit n + 4: channel n has timed out, which the stock firmware treats as a failure. Bit n + 8: channel n is busy (*Generalplus SDK*) |

**Control as written** (*read*): `0x22109` for a copy (BootROM, seen below); `0x498D` from SPI0 and
`0x454D` to it (BootROM); `0x2698D` from the card and `0x2654D` to it (stock firmware).
So bits 2 and 7 are set with a peripheral as the source, 2 and 6 as the destination, 3 and 8 are
always set, and a word count that is a multiple of 8 gets burst 2, one of 4 only burst 1. The
timeout is 255 in the BootROM; for the card, a quarter of the blocks, between 64 and 255.

| Request | Peripheral | Its data register |
|---|---|---|
| `0x06` | SPI0, out | `0xC0090008` |
| `0x07` | SPI0, in | `0xC0090010` |
| `0x0A` | Sound output | `0xC00E0004` |
| `0x0F` | Microphone | `0xC0200014` |
| `0x18` | Card, both ways | `0xC0260000` out, `0xC0260004` in |

**The *Generalplus SDK*'s request numbers do not hold here**: SPI0 is `0x9` and `0xA` there, sound
`0x1`.

Interrupt line `0x38` for all channels.

**Control words of the stock firmware** (*read*; *run*): bits 0, 3 and 8 and the unit always; for a
peripheral bits 14 and 2 too, with 10 and 6 if it is the destination, 11 and 7 if it is the source:
`0x554D` for sound. A single transfer also has a burst: 17:16 = 2 for a count that is a multiple of
8, 1 for one of 4. A stream has none: at the end of a buffer the channel is left enabled, and
writing the source, the destination and the count alone, in this order, starts the next.

A copy in memory of 64 words on channel 3, control `0x22109`, was right (*seen*). The addresses were
those of the SDRAM at `0x20000000`. **Mind the [cache](clocks-power.md#cache)**.

**Example:** [dma](../examples.md#dma-a-copy-and-the-cache).

## Copy a sprite

A channel can copy a small image into a larger one, and skip the pixels of one colour
(*seen*, each pixel compared, 32 x 16 into 48 x 18). As a linear copy, but:

1. `R_DMA0_SPRITE_SIZE` (+0x10) = width of the small image, `R_DMA_LINE_LEN` (+0x1F0) = width of the
   large one, both in pixels. The *Generalplus SDK* allows up to 1023 and 2047.
2. For a transparent colour: `R_DMA0_TRANSPARENT` (+0x14) = the colour, and set bit 12 of
   `R_DMA0_MISC` (+0x18).
3. `R_DMA0_TX_COUNT` (+0xC) = count in pixels, `R_DMA0_CTRL` (+0x0) = `0x1109`: single halfwords, as
   the *Generalplus SDK* says that bursts do not work here (not tried).

The source is the small image, without gaps between lines; the destination is the address of the
first pixel in the large one. **With bit 7 of `R_DMA0_CTRL` set too, the source address is fixed,
and the rectangle is filled** with one colour (*seen*).

It takes 21 to 27 CPU cycles a pixel, about 80 µs for 32 x 16; the CPU is free meanwhile. The [frame
buffer](../camera/screen.md) is rotated by 90°, with a stride of 240 pixels, and so must be the
sprites copied into it. The stock firmware's code refers to these registers too (*read*); whether it
copies this way is not known. Restore them after a copy.

**Example:** [sprite](../examples.md#sprite-a-small-image-into-a-larger-one).

## More

The stock firmware has code for four more channels from +0x200, and resets them at start (*read*);
the *Generalplus SDK*'s chips have these eight, the data sheet knows four in all. On the camera
channel 4 does not run: no completion flag, and nothing copied (*seen*); 5 to 7 were not tried.

**Sources.** Stock firmware: `0x19A40` to `0x1AA80`, with control words for the card `0x1AA80` and
for the rest `0x1A6AC`; next buffer of a stream `0x1AE14`. BootROM: `0x2610`, `0x29AA`.
