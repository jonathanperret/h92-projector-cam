# Scalers

Two instances of one peripheral, which upscales or downscales an image, numbered as in the stock
firmware's driver: `SCALER0`, `0xD1300000`, interrupt line `0x20`, and `SCALER1`, `0xD1400000`, line
`0x1F` (*read*). The *Generalplus SDK*'s chips have them at `0xD0600000` and `0xD1000000`, with the
same registers from +0x4 to +0x24 and other bits in +0x0; from +0x28 on they differ, so those have
no name here. All *read* in the stock firmware's driver; both are also *run*, `SCALER1` with the
image sensor's frames and `SCALER0` from memory, with correct output.

| Offset | Name | Meaning |
|---|---|---|
| 0x0 | `R_SCALER_CTRL` | Bit 0 start, 1 continue with the next input slice, 2 reset, 3 continue after a full buffer; 6:4 and 19:16 input format, 10:8 output format; 12 second output enable; 31:28 settings changed: cleared when a frame starts to use them |
| 0x4 | `R_SCALER_OUT_BOND_COLOR` | Background colour, outside the image: 23:16 Y, 15:8 Cb, 7:0 Cr; used if bit 31 is set |
| 0x8 | `R_SCALER_OUT_WIDTH` | 12:0 output width − 1; 28:16 horizontal position of the image in the line |
| 0xC | `R_SCALER_OUT_HEIGHT` | Output height − 1 |
| 0x10, 0x14 | `R_SCALER_X_FACTOR`, `_Y_FACTOR` | Horizontal and vertical ratio, input size / output size, in 16.16 fixed point; the inverse if bit 16 (horizontal) or 17 (vertical) of +0x3C is set |
| 0x18, 0x1C | `R_SCALER_X_START`, `_Y_START` | Start position in the input, in 16.16 fixed point |
| 0x20, 0x24 | `R_SCALER_IN_WIDTH`, `_IN_HEIGHT` | Input width − 1, height − 1 |
| 0x28, 0x2C | | Output buffer addresses, used alternately if bit 15 of +0x30 is set, and always with the [frames from the image processor](#frames-from-the-image-processor) |
| 0x30 | | 12:0 lines in each output buffer; 15 alternate the output buffers; 18:16 lines in an input slice: 0 all, then 8, 16, 32 and so on to 256 |
| 0x38 | | The stock firmware always writes `0x8020`; role unknown |
| 0x3C | | 16, 17: the ratios at +0x10 and +0x14 are output size / input size, to downscale (*run*) |
| 0x48 | | Input address |
| 0x4C, 0x78, 0x7C | | Second output, the input before scaling, always packed 4:2:0 (*run*): +0x4C bit 14 enable, 12:0 lines in each buffer; +0x78 and +0x7C its two buffer addresses |
| 0x80 | | Interrupt enable, bits as below |
| 0x84 | | Flags, write 1 to clear: 1 output complete, 5 and 6 the buffer at +0x28 or +0x2C is full, 8 an input slice is consumed, 15 the new settings are in use, 17 end of a frame, 18 and 19 the buffer at +0x78 or +0x7C is full |
| 0xA0 | | Buffer in use, one bit for each: 28 +0x28, 29 +0x2C, 30 +0x78, 31 +0x7C |
| 0xC8 | | Input source: bit 16 memory; else 3:0 not 0 the [image processor](camera-input.md) (*run*) |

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

## Pixel formats

The numbers differ between input and output:

| Input | Output | Format | Known |
|---|---|---|---|
| 0 | 4 | RGB565 | output *run*; input *inferred* |
| 4 | 0 | YUYV: Y0, Cb, Y1, Cr | input *run*; output *inferred* |
| 4, with 6 in bits 19:16 | 6 | Packed 4:2:0, the *Generalplus SDK*'s `GP420`. Three lines of bytes for two of pixels: the luma of the first, the chroma of both, the luma of the second | *read*; *run*. Whether Cb or Cr comes first is not verified |

**Sources.** Stock firmware: `0x6247C` to `0x62E60`, handler `0x97DD4`, address by number `0x982C0`,
address in use `0x62DC0` and `0x7A348`, input from the image processor `0x62CEC`, `0x79124` (which
also downscales) and `0x79D24`; packed 4:2:0 in the date stamp `0x6BC8` and the crop `0x26878`.
