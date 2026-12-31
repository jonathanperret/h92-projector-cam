# Display

## TFT controller

`0xD0500000`. It reads a framebuffer in RAM and sends it to the panel over an 8-bit parallel bus.
It has no sprites and no text layers.

The register names come from the *Generalplus SDK*, which describes a larger peripheral, `PPU`, at
this address. This chip has the second of its two TFT controllers and some of the registers around
it, in the table further down, but not the rest:

| Part of `PPU` in the *Generalplus SDK* | Registers | On this chip |
|---|---|---|
| Sprites and text layers | +0x0 to +0xDC, +0x108 to +0x13C, +0x1C0 to +0x1C8, +0x310 to +0x35C | None |
| First TFT controller, `TFT` | +0x140 to +0x174 | None |
| Second TFT controller, `TFT2` | From +0x2C0 | **Present**: the one that drives the panel |

"None" means that no register was found there (*seen*, by [reading](#registers-that-exist)); that a
switch hides them is unlikely (*inferred*).

| Offset | Name | Meaning | Known |
|---|---|---|---|
| 0x188 | `R_PPU_IRQ_EN` | Interrupt enable: 1 in a bit enables its interrupt, 0 disables it. Bit 19: end of frame, raised when the whole frame has been sent to the panel | *read* |
| 0x18C | `R_PPU_IRQ_STATUS` | Interrupt flags, at the same bits as in `R_PPU_IRQ_EN`: a bit reads 1 when its event has occurred; write 1 to it to clear it. Bit 19: end of frame | *read*, bit 19 *seen* |
| 0x1E0 | `R_TV_FBI_ADDR` | Address of the framebuffer. The *Generalplus SDK* gives this register to the TV output, and `R_TFT_FBI_ADDR`, +0x33C, to the TFT controller; here it serves the TFT controller | *seen* |
| 0x1FC | `R_PPU_ENABLE` | Bit 7: 1 enables the output of pixels (*inferred*: the stock firmware's enable routine sets it, and its disable routine writes 0 to the whole register). Bit 24: set by the stock firmware, role unknown. With `0x1000080`, the stock firmware's value, the framebuffer is sent; with 0, zeros are sent in place of the pixels (*seen*) | *Generalplus SDK*; 0 and that value *seen* |
| 0x2C0 | `R_TFT2_CTRL` | Control. Bit 0: write 1 to start a transfer; **it reads 0 again at once, not at the end of the frame** (*seen*). Bits 3:1: clock divider; the stock firmware writes 2, and the division factor of each value is not known. Bits 7:4: mode, in the next table. Bits 8 and 9: 1 inverts the vertical (bit 8) or horizontal (bit 9) sync signal (*Generalplus SDK*). Bit 13: width of the bus, 1 for 8 bits, 0 for 16. The stock firmware writes `0x20D4` | bit 0 *seen*; the rest *read* |
| 0x2C4, 0x2C8 | `R_TFT2_V_PERIOD`, `R_TFT2_VS_WIDTH` | Vertical period and width of the vertical sync. The stock firmware writes `0xEF` and 2 | *read*, *Generalplus SDK* |
| 0x2CC, 0x2D0 | `R_TFT2_V_START`, `R_TFT2_V_END` | First and last line of the image in the vertical period. The stock firmware writes 1 to the first | *read*, *Generalplus SDK* |
| 0x2D4, 0x2D8 | `R_TFT2_H_PERIOD`, `R_TFT2_HS_WIDTH` | Horizontal period and width of the horizontal sync. The stock firmware writes `0x13F` and 2 | *read*, *Generalplus SDK* |
| 0x2DC, 0x2E0 | `R_TFT2_H_START`, `R_TFT2_H_END` | First and last pixel of the image in the horizontal period. The stock firmware writes 1 to the first | *read*, *Generalplus SDK* |
| 0x2E4 | `R_TFT2_LINE_RGB_ORDER` | By its name, the order of the red, green and blue components in the data sent. The stock firmware writes 0, and the colours of an RGB565 framebuffer are then right (*seen*). The roles of the bits are not known | *read*; name from the *Generalplus SDK* |
| 0x2EC | | Command or parameter byte to write. The first controller of the *Generalplus SDK* has `R_TFT_MEM_BUFF_WR` at the same relative offset | *read* |
| 0x2F0 | | Value read from the panel, 16 bits; in the first controller, `R_TFT_MEM_BUFF_RD` | *read* |
| 0x2F4, 0x2F8, 0x2FC | | Scaling: ratios, start, source size. The *Generalplus SDK* has `R_TFT2_VS_START`, `R_TFT2_VS_END`, `R_TFT2_HS_START` there: **not the same use** | *read*; roles *inferred* |
| 0x180, 0x184 | `R_TFT_TE_CTRL`, `R_TFT_TE_HS_WIDTH` | Tearing effect (*Generalplus SDK*); roles of the fields not known. +0x180 reads `0x2000000` and +0x184 `0x14596` with the stock firmware running (*seen*) | *read*, *Generalplus SDK* |
| 0x380, 0x384 | `R_RANDOM0`, `R_RANDOM1` | 15-bit random number generators, a new value at each read (*seen*: 26 reads of each, all different, none above `0x7FFF`). The stock firmware reads the first | *seen* |

| Mode, bits 7:4 of `R_TFT2_CTRL` | Name | Bus transfer |
|---|---|---|
| 0x8 | `TFT_MODE_MEM_CMD_WR` | Command write |
| 0xA | `TFT_MODE_MEM_DATA_WR` | Parameter write |
| 0xB | `TFT_MODE_MEM_DATA_RD` | Read |
| 0xC | `TFT_MODE_MEM_CONTI` | Continuous frames (*Generalplus SDK*) |
| 0xD | `TFT_MODE_MEM_ONCE` | One frame |

**Command and parameter writes, modes `0x8` and `0xA`.** To send one byte to the panel, write the
byte to +0x2EC, then write `R_TFT2_CTRL` (+0x2C0) with bits 7:4 = `0x8` for a command, or `0xA` for
a parameter, and bit 0 = 1 (*read*). The mode then stays at `0x8` or `0xA`, so bits 7:4 must be set
to `0xD` again before the next frame (*inferred*). How to detect the end of such a write is not
known. **This sequence has never been seen to work on this camera**: the stock firmware contains it
for other panels, but does not run it with this camera's panel, which is initialised [by driving its
pins as GPIOs](../camera/screen.md#the-panel) (*read*, *run*).

**Control of the pins.** The TFT controller drives the panel's pins while bits 7:4 of `R_TFT2_CTRL`
select a mode (*inferred*). While the whole register is 0, the pins are ordinary GPIOs: a command
sent by writing the GPIO registers reaches the panel (*seen*). The GPIO registers need no change
when the controller takes the pins over: the stock firmware only writes `0x20D4` to `R_TFT2_CTRL`
(*read*, *run*).

### Send a frame

1. `R_TV_FBI_ADDR` (+0x1E0) = address of the framebuffer.
2. `R_PPU_IRQ_STATUS` (+0x18C) = `0x80000`, to clear bit 19.
3. Set bit 0 of `R_TFT2_CTRL` (+0x2C0).
4. Poll `R_PPU_IRQ_STATUS` until bit 19 is 1. Bit 0 of `R_TFT2_CTRL` does not tell the end.

*Seen* to work with the panel initialised by the stock firmware. While that firmware runs, disable
interrupts during the sequence, or its handler clears bit 19 first (*read*).

A frame takes **16.04 ms** to send (*seen*, twice), so at most 62 frames per second. A start during
a transfer is [ignored](#timing).

The stock firmware clears bit 31 of the address first (*read*), which turns an address at
`0xA0000000` into the same one at `0x20000000` ([memory map](memory-map.md)).

**Example:** [square](../examples.md#square-draw-on-the-screen).

## Registers that exist

**A read at an offset of this peripheral that has no register returns the value of the previous read
in it** (*seen*). So a register exists if it reads the same after two others with different values.
Below +0x400, of all offsets but +0x2EC and +0x2F0, these have none: 0x0 to 0xDC, 0xE4, 0xEC, 0x100,
0x108 to 0x174, 0x190 to 0x1C8, 0x1D0, 0x1D8, 0x1DC, 0x1E8, 0x1EC, 0x200 to 0x234, 0x2B8, 0x2BC,
0x310 to 0x35C, 0x374, 0x378, 0x39C and 0x3F0 to 0x3FC. A write-only register would look the same.

## Timing

**The panel's refresh rate is about 49 Hz**, a period of about 20 ms. Its TE signal, on `IOC12`,
rises once per refresh and stays high for 1.9 ms. External interrupt line 0 gets an edge at each
rise (*seen*). The flag is bit 6 of `R_INT_KECON` ([interrupts](interrupts.md)), and is set with the
line's interrupt masked too (*seen*).

**The refresh rate is not fixed**: values of 48.84, 49.57 and 49.76 Hz were measured (*seen*),
stable within 0.1 % over half a second. The lowest was soon after a cold start, so it may rise with
the temperature (*inferred*). Synchronise with the TE signal, and time a program with a
[timer](timers.md).

A frame takes 16.03 ms to send, less than a refresh period.

**To avoid tearing**, use double buffering: draw in one framebuffer while the other is sent, wait
for the end of the transfer, then for the edge of the TE signal, and start the next transfer at
once. The result with a white bar moving vertically at 300 pixels per second (*seen*):

| Start of each transfer | On the screen | [Projected](../camera/screen.md#the-projector) |
|---|---|---|
| **At each edge of external line 0** (`IOC12`) | **No tearing** | Tearing, at changing positions |
| **At each rise of `IOC13`**, the projector's TE signal | Tearing, at changing positions | **No tearing** |
| At the end of the previous one, 62 frames per second | Tearing, at changing positions | The same |
| 3 ms after the edge of line 0 | Tearing at a fixed position, 2/3 from the left | Tearing, at changing positions |
| 3 ms after the rise of `IOC13` | | Tearing at a fixed position, 2/3 from the left |

**So synchronise with the projector's TE signal while it is on, and with the screen's otherwise.**
The two panels have independent clocks, and one transfer cannot be synchronous with both. `IOC13`
feeds external interrupt line 1, as `IOC12` feeds line 0 (*seen*, [how to use
it](interrupts.md#external-lines)). Polling the pin (`0xC0000040`, bit 13) works too (*seen*); it is
high for 1.9 ms.

The fixed position fits a panel that is scanned from left to right, as held, during nearly the whole
refresh: the transfer, which is faster, then overtakes the scan at 0.7 of the width (*inferred*).

**Fast vertical motion looks slightly slanted**, in opposite directions going up and going down,
even without tearing (*seen*). The right side of the screen is scanned up to 20 ms after the left,
so an object that the eye follows is displaced there: by 6 pixels at 300 pixels per second
(*inferred*).

**A start during a transfer is ignored** (*seen*): with a second one 4.98 ms after the first, bit 19
of `R_PPU_IRQ_STATUS` was set once, at 16.03 ms, and the next frame was sent as usual. Wait for that
bit before the next start.

**Examples:** [refresh](../examples.md#refresh-the-panels-refresh-rate),
[tear](../examples.md#tear-a-moving-bar).

## Rotation engine

`0xC0240000`. It rotates or mirrors an image from one buffer in RAM to another. The name is the
datasheet's; the *Generalplus SDK* has nothing at this address, so the registers have no names. In
the stock firmware it is the last stage before the display. *Seen*: all seven modes, each pixel
compared ([example](../examples.md#turn-rotate-an-image)).

| Offset | Meaning | Known |
|---|---|---|
| 0x0, 0x20 | Source address; the stock firmware writes it to both. Whether both are needed is not known | *read* |
| 0x4 | Destination address | *seen* |
| 0x8, 0xC | Width, height of the source, 12 bits | *seen* |
| 0x10 | Control. Bits 2:0: mode, in the next table. Bits 13:12 = 2 with bits 5:4 = 0: RGB565. Bit 9: 1 enables the interrupt. **Bit 11: must be 1**, otherwise bit 0 of +0x18 was not set. Bit 16, which the stock firmware sets too, made no difference | *seen*; other formats *read* |
| 0x14 | Bit 0: write 1 to start; it reads 1 while the engine is busy | *seen*, *read* |
| 0x18 | Status. Bit 0: reads 1 when the operation is done; write 1 to it to clear it. The other bits read `0x600E` | *seen* |
| 0x1C | The stock firmware writes 1; role unknown | *read* |

| Mode | Result | Duration for 320 x 240 pixels |
|---|---|---|
| 0 | **Rotated by 90° clockwise: the orientation of the framebuffer** | 2.66 ms |
| 1 | Rotated by 180° | 1.94 ms |
| 2 | Rotated by 90° counterclockwise | |
| 3 | Mirrored horizontally | 1.96 ms |
| 4 | Mirrored vertically | |
| 5 | Transposed: rows and columns exchanged | |
| 6 | Transposed, then rotated by 180° | |

With mode 0, the pixel (x, y) of a 320 x 240 image goes to index x * 240 + 239 - y, its place in the
[framebuffer](../camera/screen.md#framebuffer). No mode is a plain copy. The durations are for a
CPU at 144 MHz that polls meanwhile.

An image of 240 x 160 pixels takes 1.27 ms in mode 0 (*seen*). The CPU loses next to nothing
meanwhile: a loop in the cache ran as fast as without the rotation, and one with a cache miss at each
read lost 5 % (*seen*).

In mode 0 the engine reads the source **by columns, from the left**: 0.5 ms after the start of such an
image, the first 96 of the 240 columns had been read, in all lines (*seen*). So the source must stay
unchanged until the end.

The lines of the result follow each other without a gap; no register for another line length is
known. To put a smaller image in the middle of the framebuffer, rotate it with its black bands above
and below, so that the source has 240 lines.

Source and destination can start at any multiple of 4 bytes: with each of them moved by 4, 8, 16 and
32 bytes, all pixels were right, and the rotation took at most 1.3 % longer (*seen*).

**To rotate an image**:

1. Write the source address to +0x0 and +0x20, the destination to +0x4, the width to +0x8, the
   height to +0xC.
2. +0x10 = `0x12800` + mode.
3. +0x14 = 1.
4. Poll +0x18 until bit 0 is 1, then write 1 to it.

Addresses are those of the SDRAM, from `0x20000000`. Mind the [cache](clocks-power.md#cache) when
the CPU reads the result.

The stock firmware always uses mode 0 (*run*).

Interrupt line `0x40`.

**Sources.** Stock firmware: TFT controller `0x15F4C`, `0x16114` to `0x1626C`, `0x778D0`, `0x63E18`
to `0x64004`, `0x77890`, `0x77924`, `0x77960`; of these, clock divider `0x15F84`, bus width
`0x16040`, enable and disable `0xDCF8`, command write `0x63FA8`, parameter write `0x63FE8` (both
called only from `0x77584`, for a panel whose settings have 0 at +0x14; choice at `0x356D0`); read
of `R_RANDOM0` `0x70F7C`; rotation engine `0x137A0` to `0x13AB8`, used only by `0x64080`; the
message `display:picture rotate`, printed first, `0x78168`.
