# Scalers

Two instances of one peripheral, which upscales or downscales an image, numbered as in the stock
firmware's driver: `SCALER0`, `0xD1300000`, interrupt line `0x20`, and `SCALER1`, `0xD1400000`, line
`0x1F` (*read*). The *Generalplus SDK*'s chips have them at `0xD0600000` and `0xD1000000`, with the
same registers from +0x4 to +0x24 and other bits in +0x0; from +0x28 on they differ, so those have
no name here. All *read* in the stock firmware's driver; both are also *run*, `SCALER1` with the
image sensor's frames and `SCALER0` from memory, with correct output. `SCALER0` from memory was also *seen*,
with an image of known pixels ([example](../examples.md#scaler-formats-interpolation-time)).

| Offset | Name | Meaning |
|---|---|---|
| 0x0 | `R_SCALER_CTRL` | Control. Bit 0: start. Bit 1: continue with the next input slice. Bit 2: reset. Bit 3: continue after a full output buffer. Bits 6:4 and 19:16: input [format](#pixel-formats). Bits 10:8: output format. Bit 12: 1 enables the second output. Bits 31:28: set to say that the settings have changed; cleared when a frame starts to use them; with input from memory they read 0 at once (*seen*). Bit 0 stays at 1 after the end (*seen*): the stock firmware resets the peripheral before each use |
| 0x4 | `R_SCALER_OUT_BOND_COLOR` | Background colour, outside the image. Bits 23:16: Y. Bits 15:8: Cb. Bits 7:0: Cr. Bit 31: 1 enables it |
| 0x8 | `R_SCALER_OUT_WIDTH` | Bits 12:0: output width − 1. Bits 28:16: horizontal position of the image in the line. With 14 there, the output did change (*seen*), but one of the two neighbouring pixels compared did not have the value expected at that position: [open](../open-questions.md) |
| 0xC | `R_SCALER_OUT_HEIGHT` | Output height − 1 |
| 0x10, 0x14 | `R_SCALER_X_FACTOR`, `_Y_FACTOR` | Horizontal and vertical ratio, input size / output size, in 16.16 fixed point; the inverse if bit 16 (horizontal) or 17 (vertical) of +0x3C is set |
| 0x18, 0x1C | `R_SCALER_X_START`, `_Y_START` | Start position in the input, in 16.16 fixed point |
| 0x20, 0x24 | `R_SCALER_IN_WIDTH`, `_IN_HEIGHT` | Input width − 1, height − 1 |
| 0x28, 0x2C | | Output buffer addresses, used alternately if bit 15 of +0x30 is set, and always with the [frames from the image processor](#frames-from-the-image-processor) |
| 0x30 | | Bits 12:0: number of lines in each output buffer. Bit 15: 1 to use the two output buffers alternately. Bits 18:16: number of lines in an input slice, 0 for the whole image, then 8, 16, 32 and so on to 256 |
| 0x38 | | The stock firmware always writes `0x8020`; role unknown |
| 0x3C | | Bits 16 and 17: when set, the ratio at +0x10 (bit 16) or +0x14 (bit 17) is output size / input size; used to downscale (*run*) |
| 0x48 | | Input address |
| 0x4C, 0x78, 0x7C | | Second output, the input before scaling, always packed 4:2:0 (*run*): +0x4C bit 14 = 1 enables it, +0x4C bits 12:0 are the number of lines in each buffer; +0x78 and +0x7C are the addresses of its two buffers |
| 0x80 | | Interrupt enable: 1 in a bit enables its interrupt, 0 disables it. Same bits as the flags in +0x84 |
| 0x84 | | Interrupt flags: a bit reads 1 when its event has occurred; write 1 to it to clear it. Bit 1: output complete; bits 0 and 4, roles unknown, are set by then too (*seen*). Bits 5 and 6: the buffer at +0x28 (bit 5) or +0x2C (bit 6) is full. Bit 8: an input slice has been consumed. Bit 15: the new settings are in use. Bit 17: end of a frame. Bits 18 and 19: the buffer at +0x78 (bit 18) or +0x7C (bit 19) is full |
| 0xA0 | | Buffer in use, one bit for each address register. Bit 28: +0x28. Bit 29: +0x2C. Bit 30: +0x78. Bit 31: +0x7C |
| 0xC8 | | Input source. Bit 16 set: memory. Bit 16 clear and bits 3:0 not 0: the [image processor](camera-input.md) (*run*) |

The address `0xF8500000` stands for "none".

## Frames from the image processor

With frames from the image processor, both outputs alternate between their two buffers, whether or
not bit 15 of +0x30 is set (*seen*). The address of a buffer is latched when the previous buffer is
full. So at the end-of-frame flag the address for the next frame has already been latched, and one
written then applies to the frame after it (*seen* for both outputs, with the whole frame in one
buffer: written at once, 5 ms and 25 ms after the end). The buffer of a frame must stay reserved for
that long after another address has been written.

Two ways to change the buffers: the stock firmware writes a new address to the register whose buffer
has just been filled (bits 5 and 6 of +0x84), and leaves the other alone (*run*); or a program
writes the same address to both. With only +0x28 written, every second frame goes to the old address
in +0x2C (*seen*).

Bits 1, 4 and 5 or 6 of +0x84 are set about 95 µs before bit 17 (*seen*).

## Interpolation and duration

Upscaling interpolates linearly between neighbouring pixels: horizontally *seen* at ratios of
`0xAAAA` and `0xC000`, vertically *inferred*. An image of 160 x 240 pixels scaled to 240 x 320 takes
0.61 ms, and 0.77 ms from packed 4:2:0 (*seen*).

## Pixel formats

The numbers differ between input and output. For the input, *bits 6:4* and *bits 19:16* of +0x0:

| Bits 6:4 | Bits 19:16 | Input format, bytes in memory | Known |
|---|---|---|---|
| 4 | 0 | 4:2:2: Cr, Y0, Cb, Y1. The stock firmware's setting for a decoded JPEG image | *seen* |
| 4 | 1 | 4:2:2: Cb, Y0, Cr, Y1 | *seen* |
| 4 | 2 | 4:2:2: Y0, Cr, Y1, Cb | *seen* |
| 4 | 3 | 4:2:2: Y0, Cb, Y1, Cr (YUYV) | *seen* |
| 4 | 4, 7 | Not known: known pixels gave a uniform, nearly black image | *seen* |
| 4 | 6 | Packed 4:2:0, the *Generalplus SDK*'s `GP420`. Three lines of bytes for two of pixels: the luma of the first, the chroma of both, Cb before Cr, the luma of the second | *seen* |

**No setting is known that reads RGB565.** The *Generalplus SDK*'s headers for the GPCV1247 and the
GPCV1248 list RGB565 as input format 1. Here all 128 values of these bits were tried with input from
memory and otherwise the settings of format 4: only values with 4 in bits 6:4 ended, and none gave
back the colours of an RGB565 image. With 0 in all of them, +0x84 stays 0, bit 0 of +0x0 stays 1,
and no pixel is written (*seen*). Whether format 1 needs other settings besides is not known. The
stock firmware always sets 4 for input from memory; it has 0 and 1 only among the choices for input
from the image processor (*read*, `0x793E8`). An RGB565 image can be converted first, to packed
4:2:0 for example.

| Output, bits 10:8 | Format | Known |
|---|---|---|
| 0 | 4:2:2, probably in the order of input 4 | *inferred* |
| 4 | RGB565 | *seen* |
| 6 | Packed 4:2:0 | *read*; *run* |

From YUV to RGB, Y has its full range, 0 to 255. The colours *seen* fit these factors, rounded down,
and not the 1.402 and 1.772 of JPEG files (*inferred*):

- R = Y + 1.371 (Cr − 128)
- G = Y − 0.336 (Cb − 128) − 0.698 (Cr − 128)
- B = Y + 1.732 (Cb − 128)

**Sources.** Stock firmware: `0x6247C` to `0x62E60`, handler `0x97DD4`, address by number `0x982C0`,
address in use `0x62DC0` and `0x7A348`, input from the image processor `0x62CEC`, `0x79124` (which
also downscales) and `0x79D24`; packed 4:2:0 in the date stamp `0x6BC8` and the crop `0x26878`.
