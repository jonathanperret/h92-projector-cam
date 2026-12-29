# Picture scalers

Two copies of one block, numbered as in the firmware's driver: `SCALER0`, `0xD1300000`, interrupt
line `0x20`, and `SCALER1`, `0xD1400000`, line `0x1F` (*read*). The *SDK*'s chips have them at
`0xD0600000` and `0xD1000000`, with the same registers from +0x4 to +0x24 and other bits in +0x0;
from +0x28 on they differ, so those have no name here. All *read* in the firmware's driver;
`SCALER0` is also *run*, with pictures that come out right.

| Offset | Name | Meaning |
|---|---|---|
| 0x0 | `R_SCALER_CTRL` | Bit 0 start, 1 go on with the next input part, 2 reset, 3 start the output again; 6:4 input format, 10:8 output format |
| 0x4 | `R_SCALER_OUT_BOND_COLOR` | Colour outside the picture, Y, Cb and Cr from bit 23 down; used if bit 31 is set |
| 0x8 | `R_SCALER_OUT_WIDTH` | 12:0 output width − 1; 28:16 where the picture starts in the line |
| 0xC | `R_SCALER_OUT_HEIGHT` | Output height − 1 |
| 0x10, 0x14 | `R_SCALER_X_FACTOR`, `_Y_FACTOR` | Input pixels for each output pixel, times `0x10000` |
| 0x18, 0x1C | `R_SCALER_X_START`, `_Y_START` | Where the input starts, times `0x10000` |
| 0x20, 0x24 | `R_SCALER_IN_WIDTH`, `_IN_HEIGHT` | Input width − 1, height − 1 |
| 0x28, 0x2C | | Output addresses, used in turn if bit 15 of +0x30 is set |
| 0x30 | | 12:0 lines for each output address; 18:16 lines in an input part: 0 all, then 8, 16, 32 and so on to 256 |
| 0x48 | | Input address |
| 0x4C, 0x78, 0x7C | | A second output: +0x4C bit 14 on, 12:0 lines for each address; its two addresses |
| 0x80 | | Interrupt enable, bits as below |
| 0x84 | | Flags, write 1 to clear: 1 all the output is done, 5 and 6 the buffer at +0x28 or +0x2C is full, 8 an input part is used up, 17 end of a picture, 18 and 19 the buffer at +0x78 or +0x7C is full |
| 0xA0 | | Address in use, one bit for each: 28 +0x28, 29 +0x2C, 30 +0x78, 31 +0x7C |

The address `0xF8500000` stands for "none". An input there comes straight from the image processor
(*inferred*).

## Pixel formats

The numbers differ between input and output:

| Input | Output | Format | Known |
|---|---|---|---|
| 0 | 4 | RGB565 | output *run*; input *inferred* |
| 4 | 0 | YUYV: Y0, Cb, Y1, Cr | input *run*; output *inferred* |
| 6 | 6 | 1.5 bytes for each pixel | Its layout is a *guess*: the luminance of the whole buffer, then for each two lines one line of Cb and Cr in turn |

**In the emulator**: modelled. *Guesses*: linear interpolation; one output pixel per CPU clock
cycle; colours use the full range, as in JPEG files; the second output has the same pixels as the
first. The input from the image processor has not been run.

**Sources.** Firmware: `0x6247C` to `0x62E60`, handler `0x97DD4`, address by number `0x982C0`,
address in use `0x62DC0` and `0x7A348`, input from the image processor `0x79124` and `0x79D24`.
