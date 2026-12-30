# Display

## Display controller

`0xD0500000`. It reads a picture in RAM and sends it to the panel on an 8-bit bus. It has
no sprites and no text layers: a program draws with the CPU and the [DMA](dma.md).

The register names come from the *Generalplus SDK*, which describes a larger block, `PPU`, at this
address. This chip has the second of its two screen controllers and some of the registers around
it, in the table further down, but not the rest:

| Part of `PPU` in the *Generalplus SDK* | Registers | On this chip |
|---|---|---|
| Sprites and text layers | +0x0 to +0xDC, +0x108 to +0x13C, +0x1C0 to +0x1C8, +0x310 to +0x35C | None |
| First screen controller, `TFT` | +0x140 to +0x174 | None |
| Second screen controller, `TFT2` | From +0x2C0 | **Present**: the one that drives the panel |

"None" means that no register was found there (*seen*, by [reading](#registers-that-exist)); that a
switch hides them is unlikely (*inferred*).

| Offset | Name | Meaning | Known |
|---|---|---|---|
| 0x188 | `R_PPU_IRQ_EN` | Interrupt enable; bit 19 picture sent | *read* |
| 0x18C | `R_PPU_IRQ_STATUS` | Interrupt status; write 1 to clear. **Bit 19: the picture has been sent** | *read*, bit 19 *seen* |
| 0x1E0 | `R_TV_FBI_ADDR` | Address of the picture. The *Generalplus SDK* gives this one to the TV output, and `R_TFT_FBI_ADDR`, +0x33C, to the screen; here it serves the screen | *seen*: a program drew there |
| 0x1FC | `R_PPU_ENABLE` | Picture processor on and off. The stock firmware has `0x1000080` here; with 0 the controller sends zeros in place of the picture (*seen*). Which bit matters is not known | *Generalplus SDK*; 0 and that value *seen* |
| 0x2C0 | `R_TFT2_CTRL` | 0 start; **0 again at once, not when the picture is sent** (*seen*); 3:1 speed; 7:4 mode, below; 8 and 9 polarity of the sync signals (*Generalplus SDK*) | bit 0 *seen*; the rest *read* |
| 0x2C4, 0x2C8 | `R_TFT2_V_PERIOD`, `R_TFT2_VS_WIDTH` | Vertical period and sync width: `0xEF`, 2 | *read*, *Generalplus SDK* |
| 0x2CC, 0x2D0 | `R_TFT2_V_START`, `R_TFT2_V_END` | Vertical start, 1, and end | *read*, *Generalplus SDK* |
| 0x2D4, 0x2D8 | `R_TFT2_H_PERIOD`, `R_TFT2_HS_WIDTH` | Horizontal period and sync width: `0x13F`, 2 | *read*, *Generalplus SDK* |
| 0x2DC, 0x2E0 | `R_TFT2_H_START`, `R_TFT2_H_END` | Horizontal start, 1, and end | *read*, *Generalplus SDK* |
| 0x2E4 | `R_TFT2_LINE_RGB_ORDER` | Order of the colours; the stock firmware has a routine for bit 7 | *read*, *Generalplus SDK* |
| 0x2EC | | The command or its data. `R_TFT_MEM_BUFF_WR` in the first controller, at the same distance | *read* |
| 0x2F0 | | The value read, 16 bits. There, `R_TFT_MEM_BUFF_RD` | *read* |
| 0x2F4, 0x2F8, 0x2FC | | Scaling: ratios, start, source size. The *Generalplus SDK* has `R_TFT2_VS_START`, `R_TFT2_VS_END`, `R_TFT2_HS_START` there: **not the same use** | *read*; roles *inferred* |
| 0x180, 0x184 | `R_TFT_TE_CTRL`, `R_TFT_TE_HS_WIDTH` | Tearing effect (*Generalplus SDK*). They read `0x2000000` and `0x14596` with the stock firmware running (*seen*) | *read*, *Generalplus SDK* |
| 0x380, 0x384 | `R_RANDOM0`, `R_RANDOM1` | Random numbers of 15 bits, a new one at each read (*seen*: 26 readings of each, all different, none above `0x7FFF`). The stock firmware reads the first (`0x70F7C`) | *seen* |

| Mode, 7:4 of +0x2C0 | Name | What is sent |
|---|---|---|
| 0x8 | `TFT_MODE_MEM_CMD_WR` | A command |
| 0xA | `TFT_MODE_MEM_DATA_WR` | Its data |
| 0xB | `TFT_MODE_MEM_DATA_RD` | A read |
| 0xC | `TFT_MODE_MEM_CONTI` | Pictures without end (*Generalplus SDK*) |
| 0xD | `TFT_MODE_MEM_ONCE` | One picture |

The stock firmware has routines for the first two modes, `0x63FA8` (command) and `0x63FE8` (data):
each puts the byte in +0x2EC, then the mode and bit 0 in +0x2C0. They do not wait, do not put mode
`0xD` back, and do not touch the pins (*read*). It uses them only for a panel whose settings have 0
at +0x14; here there is 1, and the set-up goes [through the pins](../camera/screen.md#the-panel)
(*read*, *run*). So **these two modes are untried on this camera**.

Who has the pins: during that set-up +0x2C0 is 0 and the pins are plain outputs. Then it is set to
`0x20D4` and pictures go out, though the pins' registers stay the same (*read*, *run*). So the
controller takes the pins while it has a mode (*inferred*), and lets go of them at 0: written to
then, they send the panel a command that it obeys (*seen*).

**To send a picture**: write the address to +0x1E0; write 1 to bit 19 of +0x18C to clear it; set
bit 0 of +0x2C0; wait until bit 19 of +0x18C is 1. *Seen* to work with the panel set up by the stock
firmware. With that firmware running, turn interrupts off meanwhile, or its handler clears the bit
first (*read*).

Sending takes **16.04 ms** (*seen*, twice), so 62 pictures a second at most. A program
started 91 a second by waiting for bit 0 of +0x2C0: it did not wait for the end of any. A start
during a picture is [ignored](#timing).

**Example:** [square](../examples.md#square-draw-on-the-screen).

The stock firmware clears bit 31 of the address first (*read*), which turns an address at
`0xA0000000` into the same one at `0x20000000` ([memory map](memory-map.md)).

## Registers that exist

**An address of this block that has no register gives the value read just before in the block**
(*seen*). So a register exists if it reads the same after two others with different values. Below
+0x400, all read this way but +0x2EC and +0x2F0, these have none: 0x0 to 0xDC, 0xE4, 0xEC, 0x100,
0x108 to 0x174, 0x190 to 0x1C8, 0x1D0, 0x1D8, 0x1DC, 0x1E8, 0x1EC, 0x200 to 0x234, 0x2B8, 0x2BC,
0x310 to 0x35C, 0x374, 0x378, 0x39C and 0x3F0 to 0x3FC. A register that can only be written would
look the same.

## Timing

**The panel refreshes about 49 times a second**, every 20 ms or so, and tells it on `IOC12`, its
tearing-effect output: the pin rises once per refresh and stays at 1 for 1.9 ms. External interrupt
line 0 gets an edge at each rise of the pin (*seen*). The flag is bit 6 of `R_INT_KECON` ([interrupts](interrupts.md)), and is set
with the line's interrupt masked too (*seen*).

**The rate is not fixed**: 48.84, 49.57 and 49.76 Hz were measured at different times (*seen*),
steady within 0.1 % over half a second. The lowest was soon after a cold start, so it may rise with
the temperature (*inferred*). Follow the signal, and pace a program with a [timer](timers.md).

A picture takes 16.03 ms to send, less than a refresh.

**To send without tearing**: draw in one buffer while the other is sent, wait for the end of the
sending, then for the edge, and start at once. What a white bar moving up and down looks like, at
300 pixels a second (*seen*):

| Pictures started | On the screen | [Projected](../camera/screen.md#the-projector) |
|---|---|---|
| **At each edge of external line 0** (`IOC12`) | **Whole** | Broken, in places that change |
| **At each rise of `IOC13`**, the projector's | Broken, in places that change | **Whole** |
| As soon as the one before is sent, 62 a second | Broken, in places that change | The same |
| 3 ms after the edge of line 0 | Broken in one place, 2/3 from the left | Broken, in places that change |
| 3 ms after the rise of `IOC13` | | Broken in one place, 2/3 from the left |

**So follow the projector's signal while it is on, and the screen's otherwise.** The two panels have
clocks of their own, and one picture cannot be in step with both. `IOC13` feeds external interrupt
line 1, as `IOC12` feeds line 0 (*seen*, [how to use it](interrupts.md#external-lines)). The program
that drew this read the pin in a loop instead (`0xC0000040`, bit 13); it is at 1 for 1.9 ms.

The fixed break fits a panel that is read out from left to right, as held, during nearly the whole
refresh: the writing, which is faster, then catches up with it at 0.7 of the width (*inferred*).

**What moves fast up or down looks slightly slanted**, one way going up and the other going down,
even without tearing (*seen*). The right side of the screen is shown up to 20 ms after the left, so
for the eye that follows the object it is late: 6 pixels at 300 a second (*inferred*).

**A start while a picture is on its way is ignored** (*seen*): a second one 4.98 ms after the first
changed nothing, bit 19 of `R_PPU_IRQ_STATUS` came once, at 16.03 ms, and the next picture was sent
as usual. To send another, wait for that bit.

**Examples:** [refresh](../examples.md#refresh-the-panels-pace),
[tear](../examples.md#tear-a-moving-bar).

## Image converter

`0xC0240000`: the data sheet's rotation engine. It turns or mirrors a picture from one place in RAM
to another. The *Generalplus SDK* has nothing there, so the names are made up here. In the stock
firmware it is the last stage before the display. *Seen*: all seven modes, each pixel compared
([example](../examples.md#turn-a-picture-turned)).

| Offset | Meaning | Known |
|---|---|---|
| 0x0, 0x20 | Source; the stock firmware writes it in both. Whether both are needed is not known | *read* |
| 0x4 | Destination | *seen* |
| 0x8, 0xC | Width, height of the source, 12 bits | *seen* |
| 0x10 | 2:0 mode, below; 13:12 = 2 with 5:4 = 0 for RGB565; 9 interrupt enable; **11 must be 1**: without it bit 0 of +0x18 did not come. Bit 16, which the stock firmware sets too, made no difference | *seen*; other formats *read* |
| 0x14 | Bit 0 start, 1 while busy | *seen*, *read* |
| 0x18 | Bit 0 done; write 1 to clear. The register reads `0x600E` besides | *seen* |
| 0x1C | The stock firmware writes 1; role unknown | *read* |

| Mode | Result | Whole screen, 320 x 240 |
|---|---|---|
| 0 | **A quarter turn to the right: the order of the frame buffer** | 2.66 ms |
| 1 | Half a turn | 1.94 ms |
| 2 | A quarter turn to the left | |
| 3 | Mirrored, left and right exchanged | 1.96 ms |
| 4 | Flipped, top and bottom exchanged | |
| 5 | Lines and columns exchanged | |
| 6 | The same, then half a turn | |

So a program can draw upright, 320 x 240, then turn the picture with mode 0 into the frame buffer:
the pixel (x, y) goes to x * 240 + 239 - y, as [the screen](../camera/screen.md) wants. No mode
copies without a turn. The times are for a CPU at 144 MHz that waits meanwhile.

**To turn a picture**: write source, destination, width and height; `0x12800` + mode in +0x10; 1 in
+0x14; wait for bit 0 of +0x18; write 1 there. Addresses are those of the SDRAM, from `0x20000000`.
Mind the [cache](clocks-power.md#cache) when the CPU reads the result.

The one routine of the stock firmware that uses the converter prints `display:picture rotate` first
(*read*, `0x78168`), and always has mode 0 (*run*).

Interrupt `0x40`.

**In the emulator**: the converter does the seven modes for RGB565 and any size; with another format
it writes nothing. It takes the times above, in proportion to the pixels; those of modes 2, 4, 5 and
6 are *guesses*, 2.66 ms where width and height are exchanged and 1.94 ms elsewhere. The camera was
faster for a small picture: 1792 to 2048 cycles for 32 x 16 pixels, up to 2554 there. The picture is
written whole at the end, and nothing at all without bit 11 (*guesses*). The picture shown is read
from the frame buffer at +0x1E0, whole, when it is started in mode `0xD`, or in `0xC`, which sends
one after the other until the register is written again. A picture takes 16.04 ms, as on the camera.
It gets to the panel only if [the panel is set up](../camera/screen.md#the-panel) and these are as
the stock firmware leaves them: `R_TFT2_V_PERIOD` `0xEF`, `R_TFT2_H_PERIOD` `0x13F`,
`R_TFT2_LINE_RGB_ORDER` 0 and bit 13 of `R_TFT2_CTRL` 1. The registers of the sync widths and
starts, which the stock firmware also writes, are not looked at, nor the speed: a program that
leaves them out works there and may fail on the camera. Modes `0x8` and `0xA` do nothing.

With `R_PPU_ENABLE` at 0, as at power-on (a *guess*), zeros are sent, and bit 19 of
`R_PPU_IRQ_STATUS` comes as usual. Any other value sends the picture: one that is not the stock
firmware's `0x1000080` may not do so on the camera.

The screen refreshes 47.9 times a second and the projector's panel 45.1 times, two of the rates seen
on the camera, where they move; [command `0xB1`](../camera/screen.md#the-panel) does not change them.
`IOC12` and `IOC13` are at 1 for 1.9 ms after each refresh, also with panels that are not set up, a
*guess*. Tearing is not modelled. A start
during a picture is ignored, the random numbers have 15 bits, and an address without a register
gives the value read just before, all as on the camera.

*Guesses*: the picture is read whole at the start; mode `0xC` sets bit 19 after each picture; a
write does not change the value that an address without a register gives.

**Sources.** Stock firmware: `0x15F4C`, `0x16114` to `0x1626C`, `0x778D0`, `0x63E18` to `0x64004`,
`0x77890`, `0x77924`, `0x77960`; converter `0x137A0` to `0x13AB8`, used by `0x64080`.
