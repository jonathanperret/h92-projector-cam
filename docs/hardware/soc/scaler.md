# Picture scalers

Two copies of one block, numbered as in the stock firmware's driver: `SCALER0`, `0xD1300000`,
interrupt line `0x20`, and `SCALER1`, `0xD1400000`, line `0x1F` (*read*). The *Generalplus SDK*'s
chips have them at `0xD0600000` and `0xD1000000`, with the same registers from +0x4 to +0x24 and
other bits in +0x0; from +0x28 on they differ, so those have no name here. All *read* in the stock
firmware's driver; both are also *run*, `SCALER1` with the camera's pictures and `SCALER0` from
memory, and the pictures come out right.

| Offset | Name | Meaning |
|---|---|---|
| 0x0 | `R_SCALER_CTRL` | Bit 0 start, 1 go on with the next input part, 2 reset, 3 go on after a full buffer; 6:4 and 19:16 input format, 10:8 output format; 12 second output on; 31:28 the settings have changed, cleared when a picture starts to use them |
| 0x4 | `R_SCALER_OUT_BOND_COLOR` | Colour outside the picture, Y, Cb and Cr from bit 23 down; used if bit 31 is set |
| 0x8 | `R_SCALER_OUT_WIDTH` | 12:0 output width − 1; 28:16 where the picture starts in the line |
| 0xC | `R_SCALER_OUT_HEIGHT` | Output height − 1 |
| 0x10, 0x14 | `R_SCALER_X_FACTOR`, `_Y_FACTOR` | Input pixels for each output pixel, times `0x10000`; the inverse if bit 16 (across) or 17 (down) of +0x3C is set |
| 0x18, 0x1C | `R_SCALER_X_START`, `_Y_START` | Where the input starts, times `0x10000` |
| 0x20, 0x24 | `R_SCALER_IN_WIDTH`, `_IN_HEIGHT` | Input width − 1, height − 1 |
| 0x28, 0x2C | | Output addresses, used in turn if bit 15 of +0x30 is set, and always with the [camera's pictures](#pictures-of-the-camera) |
| 0x30 | | 12:0 lines for each output address; 18:16 lines in an input part: 0 all, then 8, 16, 32 and so on to 256 |
| 0x38 | | The stock firmware always writes `0x8020`; role unknown |
| 0x3C | | 16, 17: the factors at +0x10 and +0x14 are output pixels for each input pixel, to make a picture smaller (`0x79124`, *run*) |
| 0x48 | | Input address |
| 0x4C, 0x78, 0x7C | | A second output, the input before scaling, always packed 4:2:0 (*run*): +0x4C bit 14 on, 12:0 lines for each address; its two addresses |
| 0x80 | | Interrupt enable, bits as below |
| 0x84 | | Flags, write 1 to clear: 1 all the output is done, 5 and 6 the buffer at +0x28 or +0x2C is full, 8 an input part is used up, 15 the new settings are in use, 17 end of a picture, 18 and 19 the buffer at +0x78 or +0x7C is full |
| 0xA0 | | Address in use, one bit for each: 28 +0x28, 29 +0x2C, 30 +0x78, 31 +0x7C |
| 0xC8 | | Where the input comes from: bit 16 memory; else 3:0 not 0 the [image processor](camera-input.md) (`0x62CEC`, *run*) |

The address `0xF8500000` stands for "none".

## Pictures of the camera

With pictures of the image processor, both outputs use their two addresses in turn, whether or not
bit 15 of +0x30 is set (*seen*). The address of a buffer is taken when the one before it is full.
So when a program is told of the end of a picture, the address for the next one has been taken, and
one written then is for the picture after it (*seen* for both outputs, with the whole picture in one
buffer: written at once, 5 ms and 25 ms after the end). The memory of a picture must
stay untouched for that long after another address has been written.

Two ways to do it: the stock firmware writes a new address to the register whose buffer has just
been filled (bits 5 and 6 of +0x84), and leaves the other alone (*run*); or a program writes the
same address to both. With only +0x28 written, every second picture goes to the old address in +0x2C
(*seen*).

Bits 1, 4 and 5 or 6 of +0x84 come about 95 µs before bit 17 (*seen*).

## Pixel formats

The numbers differ between input and output:

| Input | Output | Format | Known |
|---|---|---|---|
| 0 | 4 | RGB565 | output *run*; input *inferred* |
| 4 | 0 | YUYV: Y0, Cb, Y1, Cr | input *run*; output *inferred* |
| 4, with 6 in bits 19:16 | 6 | Packed 4:2:0, the *Generalplus SDK*'s `GP420`. Three lines of bytes for two of pixels: the luminance of the first, the chrominance of both, the luminance of the second | *read* in the date stamp `0x6BC8` and the crop `0x26878`; *run*. That Cb comes before Cr is a *guess* |

**In the emulator**: modelled. *Guesses*: linear interpolation; one output pixel per CPU clock
cycle; colours use the full range, as in JPEG files; a buffer filled in part at the end of a picture
counts as full; the first addresses are taken at the start. From memory the scaler waits at each
full buffer, and is charged only the time of the lines up to there; from the image processor it does
not.

**Sources.** Stock firmware: `0x6247C` to `0x62E60`, handler `0x97DD4`, address by number `0x982C0`,
address in use `0x62DC0` and `0x7A348`, input from the image processor `0x79124` and `0x79D24`.
