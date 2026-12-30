# DMA

`0xD0300000`: four channels, `0x40` apart (*read*, *run*).

| Offset in the channel | Name, for channel 0 | Meaning |
|---|---|---|
| 0x0 | `R_DMA0_CTRL` | 0 start; 9 reset; 10 the peripheral is the destination, 11 it is the source; 13:12 unit (0 byte, 1 halfword, 2 word); 14 paced by a peripheral. *SDK* only: 1 busy; 2 and 3, 8 request and interrupt; 4 and 5 addresses go down; 6 and 7 destination and source stay; 15 a second transfer may be queued; 17:16 burst |
| 0x4 | `R_DMA0_SRC_ADDR` | Source |
| 0x8 | `R_DMA0_TAR_ADDR` | Destination |
| 0xC | `R_DMA0_TX_COUNT` | Count, in units |
| 0x10, 0x14 | `R_DMA0_SPRITE_SIZE`, `R_DMA0_TRANSPARENT` | Pixels in a line of the source, 0 for a plain copy; transparent colour: [below](#copy-a-sprite) (*seen*) |
| 0x18 | `R_DMA0_MISC` | 11:4 time allowed, 0 for no limit; 12 transparent colour on (*seen*); 14 write error (*SDK*) |

| Offset | Name | Meaning |
|---|---|---|
| 0x1F0 | `R_DMA_LINE_LEN` | Pixels in a line of the destination, for copies of a sprite; one register for all channels (*seen* on channel 3) |
| 0x1F4 | `R_DMA_DEVICE` | Request number of each channel, 4 bits a channel |
| 0x1F8 | `R_DMA_CEMODE` | Bits 11:8: the fifth bit of the request of channels 0 to 3 (*read*; the *SDK* has no such bits) |
| 0x1FC | `R_DMA_INT` | Bit n: channel n done; bit n + 4: out of time, which the stock firmware takes as a failure; bit n + 8: busy (*SDK*). Write 1 to clear |

**Control as written** (*read*): `0x22109` for a copy (BootROM, seen below); `0x498D` from SPI0 and
`0x454D` to it (BootROM); `0x2698D` from the card and `0x2654D` to it (stock firmware, `0x1AA80`).
So bits 2 and 7 go with a peripheral as the source, 2 and 6 as the destination, 3 and 8 are always
set, and a count of words that 8 divides gets burst 2, one that only 4 divides burst 1. The time
allowed is 255 in the BootROM; for the card, a quarter of the blocks, between 64 and 255.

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

## A channel stays on

After a transfer with the card the control still has its start bit: `0x2698D` after a read, with the
count at 0 (*seen*). **Writing the count then starts the channel at once**, as the old control says
(*seen*): that is how a stream goes on, but it is wrong for a transfer in the other direction. For a
write to the card after a read, control `0x2654D` written last:

| CPU cycles from the count to the control | Result (*seen*) |
|---|---|
| 200 to 6400 | The whole count is done in the read's direction, with the target going up from `0xC0260000` to `0xC0260200`: the card gets no block |
| About 100 | Part of it is done, then the channel stays busy for ever |
| 0 to 3 instructions | Mostly one burst of 8 is spoilt: the card gets 8 zero words, but the source has moved on by fewer than 8 words, so that the data after them come late. One instruction more or less changes the result, and so does the place of the code in the memory |

**Write `0x200` to the control first.** It puts the control to 0 and leaves the source, the target
and the time allowed as they are (*seen*). Then 900 of 900 writes were right, whatever the time to
the control (*seen*). The stock firmware does it when it takes a channel (`0x19AB4`) and when it
frees one (`0x19C04`) (*read*).

## Copy a sprite

A channel can copy a small picture into a larger one, and leave out the pixels of one colour
(*seen*, each pixel compared, 32 x 16 into 48 x 18). As a plain copy, but:

1. The width of the small picture in +0x10, that of the large one in `R_DMA_LINE_LEN`, both in
   pixels. The *SDK* allows up to 1023 and 2047.
2. For a transparent colour: the colour in +0x14, bit 12 of +0x18 at 1.
3. The count in pixels, and `0x1109` in +0x0: halfwords one by one, as the *SDK* says that bursts do
   not work here (not tried).

The source is the small picture, line after line; the destination is the address of the first pixel
in the large one. **With bit 7 of +0x0 too, the source stays, and the rectangle is filled** with one
colour (*seen*).

It takes 21 to 27 CPU cycles a pixel, about 80 µs for 32 x 16; the CPU is free meanwhile. The [frame
buffer](../camera/screen.md) is turned by a quarter, 240 pixels to a line, so sprites for it must be
turned too, or copied into an upright picture that is [turned at the
end](display.md#image-converter). The stock firmware's code refers to these registers too (*read*);
whether it copies this way is not known. Put them back after a copy.

**Example:** [sprite](../examples.md#sprite-a-small-picture-into-a-larger-one).

## More

The stock firmware has code for four more channels from +0x200, and resets them at start (*read*);
the *SDK*'s chips have these eight, the data sheet knows four in all. On the camera channel 4 does
not run: no end, and nothing copied (*seen*); 5 to 7 were not tried.

**In the emulator**: channels 0 to 3; a transfer is done at once, but for sound; one to the card on
a channel left on by a read is spoilt in one of the ways above ([sd](sd.md#sequences)); copies of a
sprite are not modelled yet, and come out as plain ones. For the next buffer of a channel that is
on, the stock firmware writes source, target and count, in this order (*read*, `0x1AECC`): the count
starts it ([seen with the card](#a-channel-stays-on)).

**Sources.** Stock firmware: `0x19A40` to `0x1AA80`. BootROM: `0x2610`, `0x29AA`.
