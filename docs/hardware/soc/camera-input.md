# Camera input

From the image sensor to the pictures in memory: the sensor's settings go over [I2C](i2c.md), its
pictures come over MIPI CSI, through an image processor, to a [scaler](scaler.md), which writes them
to memory. The *SDK* has none of these blocks at these addresses, so the names are ours.

## MIPI input

`MIPI`, `0xD0F00000` (*read*, `0x1CBE4` to `0x1CEE0`). Interrupt line `0x30`. The same routines
know a second input, on line `0x1B`.

| Offset | Meaning |
|---|---|
| 0x0 | Bit 0 on |
| 0x14 | Size of the picture: height + 2, and width. The stock firmware gives 1280 x 720 |
| 0x40 | Interrupt enable. The stock firmware only ever writes 0 |
| 0x80 | Flags, write 1 to clear; `0x3F` clears them all |
| 0xC0 | Flags waiting, read by the handler |

**The stock firmware does not use the interrupt** (*read*). It lets line `0x30` through, but the
routine that sets a bit of +0x40 (`0x1CD04`) and the one that gives the handler something to call
(`0x1CCDC`) have no caller, and no word in the image points to them. The enable register stays 0 and
the handler's pointer, `0xBCB34`, too (*run*, in Camera and Video). The frames are counted with the
image processor's flags, below.

## Image processor

`CDSP`, `0xD0800000`: over 600 registers and tables. Interrupt line `0x2C`. Those that we know:

| Offset | Meaning | Known |
|---|---|---|
| 0x11C to 0x12C | Colour matrix, 3 x 3, by rows; two numbers in each word, bits 9:0 and 21:12, signed, 64 stands for 1 | *read* (`0x52014`); *run* |
| 0x158 | Interrupt enable, bits of +0x164 | *read* |
| 0x164 | Flags, write 1 to clear: 4 counts pictures; 1, 2 and 7 measurements of the picture are ready; 3 an error | *read* (`0x50898`, `0x31EA0`, `0x34840`) |
| 0x248 | 0 a flag of +0x164 is up, 1 one of +0x67C | *read* |
| 0x67C, 0x680 | Second group of flags, and its enable: 0 is counted too | *read* (`0x34890`) |

The normal matrix, at `0xA52D8`, has the rows 91, −25, −2; −11, 91, −16; 0, −62, 125 (*read*). The
Camera app's colour effects are other matrices, listed at `0x2EDD8`; its other effects are drawn by
the CPU (*run*).

## Pictures in the stock firmware

- **Preview** (*run*): `SCALER0` takes its input from the image processor (`+0xC8` = `0x2181`) and
  makes it smaller. In Camera the frame is packed 4:2:0, 480 pixels wide, and `SCALER0`'s second
  pass from memory gives the RGB565 picture on the screen. In Video it is RGB565, 320 x 240, at
  once.
- **Photo** (*run*): the frame, 1152 x 864 after enlargement, or up to 8000 x 6000 from 640 x 480,
  goes through the JPEG codec in strips of 32 lines. Each strip is compressed on its own; the
  stock firmware writes a restart marker over the last byte of its end marker (*read*, `0x7BF10`). A
  thumbnail follows the picture in the file.
- **Video** (*run*): 960 x 720 at 30 pictures a second, which the codec enlarges to 1440 x 1080 for
  "1080P". The scaler's second output gives strips of 32 lines, used in turn, and the codec
  compresses each before its buffer is needed again. The file is an AVI with Motion JPEG and 16-bit
  sound, 16000 samples a second. Video records only with 400 MiB free on the card (*read*,
  `0x21A8C`).

**In the emulator**: pictures of a test scene, a file or the computer's camera, 30 a second, a
*guess*. All flags of a picture come together at its end, a *guess*. Of the image processor's work
only the colour matrix is modelled, and MIPI raises no interrupt; the pictures are taken to be right
with the normal one.

**Sources.** Stock firmware: `0x1CBE4` to `0x1CEE0`, `0x50898`, `0x52014`, `0x31EA0` to `0x32384`,
`0x34840`, `0x34890`, `0x79124`, `0x7A348`, `0x7BC80`.
