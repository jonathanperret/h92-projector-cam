# Display

## Display controller

`0xD0500000`. It reads a picture in RAM and sends it to the panel on an 8-bit bus. The
*SDK* has the block, `PPU`: a picture processor (sprites and text layers) and **two** screen
controllers, `TFT` from +0x140 and `TFT2` from +0x2C0. The stock firmware uses the second.

**This chip has no sprites and no text layers**: at the addresses of their registers in the *SDK*,
+0x0 to +0xDC, +0x108 to +0x13C, +0x1C0 to +0x1C8 and +0x310 to +0x35C, there is nothing (*seen*, by
[reading](#registers-that-exist); that a switch hides them is unlikely, *inferred*). Nor is there the
first screen controller, +0x140 to +0x174. A program draws with the CPU and the [DMA](dma.md).

| Offset | Name | Meaning | Known |
|---|---|---|---|
| 0x188 | `R_PPU_IRQ_EN` | Interrupt enable; bit 19 picture sent | *read* |
| 0x18C | `R_PPU_IRQ_STATUS` | Interrupt status; write 1 to clear. **Bit 19: the picture has been sent** | *read*, bit 19 *seen* |
| 0x1E0 | `R_TV_FBI_ADDR` | Address of the picture. The *SDK* gives this one to the TV output, and `R_TFT_FBI_ADDR`, +0x33C, to the screen; here it serves the screen | *seen*: our program drew there |
| 0x1FC | `R_PPU_ENABLE` | Picture processor on and off | *SDK* |
| 0x2C0 | `R_TFT2_CTRL` | 0 start; **0 again at once, not when the picture is sent** (*seen*); 3:1 speed; 7:4 mode, below; 8 and 9 polarity of the sync signals (*SDK*) | bit 0 *seen*; the rest *read* |
| 0x2C4, 0x2C8 | `R_TFT2_V_PERIOD`, `R_TFT2_VS_WIDTH` | Vertical period and sync width: `0xEF`, 2 | *read*, *SDK* |
| 0x2CC, 0x2D0 | `R_TFT2_V_START`, `R_TFT2_V_END` | Vertical start, 1, and end | *read*, *SDK* |
| 0x2D4, 0x2D8 | `R_TFT2_H_PERIOD`, `R_TFT2_HS_WIDTH` | Horizontal period and sync width: `0x13F`, 2 | *read*, *SDK* |
| 0x2DC, 0x2E0 | `R_TFT2_H_START`, `R_TFT2_H_END` | Horizontal start, 1, and end | *read*, *SDK* |
| 0x2E4 | `R_TFT2_LINE_RGB_ORDER` | Order of the colours; the stock firmware has a routine for bit 7 | *read*, *SDK* |
| 0x2EC | | The command or its data. `R_TFT_MEM_BUFF_WR` in the first controller, at the same distance | *read* |
| 0x2F0 | | The value read, 16 bits. There, `R_TFT_MEM_BUFF_RD` | *read* |
| 0x2F4, 0x2F8, 0x2FC | | Scaling: ratios, start, source size. The *SDK* has `R_TFT2_VS_START`, `R_TFT2_VS_END`, `R_TFT2_HS_START` there: **not the same use** | *read*; roles *inferred* |
| 0x180, 0x184 | `R_TFT_TE_CTRL`, `R_TFT_TE_HS_WIDTH` | Tearing effect (*SDK*). They read `0x2000000` and `0x14596` with the stock firmware running (*seen*) | *read*, *SDK* |
| 0x380, 0x384 | `R_RANDOM0`, `R_RANDOM1` | Random numbers of 15 bits, a new one at each read (*seen*: 26 readings of each, all different, none above `0x7FFF`). The stock firmware reads the first (`0x70F7C`): the games' pieces and places, which of three tunes the alarm plays. It also writes it to pass the time (*read*) | *seen* |

| Mode, 7:4 of +0x2C0 | Name | What is sent |
|---|---|---|
| 0x8 | `TFT_MODE_MEM_CMD_WR` | A command |
| 0xA | `TFT_MODE_MEM_DATA_WR` | Its data |
| 0xB | `TFT_MODE_MEM_DATA_RD` | A read |
| 0xC | `TFT_MODE_MEM_CONTI` | Pictures without end (*SDK*) |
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

Sending takes **16.04 ms** (*seen*, twice), so 62 pictures a second at most. A program of ours
started 91 a second by waiting for bit 0 of +0x2C0: it did not wait for the end of any. What a start
does while a picture is on its way is not known.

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

The stock firmware starts a picture on each edge of external interrupt line 0, probably the panel's
tearing-effect output (*inferred*). It has three frame buffers.

## Image converter

`0xC0240000` (*read*, *run*); the *SDK* has nothing there, so the names are ours. In the stock
firmware, the last stage before the display.

| Offset | Meaning |
|---|---|
| 0x0, 0x4 | Source, destination |
| 0x8, 0xC | Width, height, 12 bits |
| 0x10 | Mode: 2:0 a number from 0 to 6; 5:4 and 13:12 pixel format; 9 interrupt enable |
| 0x14 | Bit 0 start, 1 while busy |
| 0x18 | Bit 0 done; write 1 to clear |
| 0x20 | Written with the source; role unknown |

The source, RGB565 (*run*), is the screen upright, 320 x 240, and the frame buffer holds it turned,
so this is probably the data sheet's rotation engine, and the mode the angle (*inferred*). Interrupt
`0x40`.

**In the emulator**: the picture shown is the *source* of the image converter; nothing is written to
its destination, so a program that draws straight into the frame buffer shows nothing there. A
picture takes 16.04 ms, as on the camera. That the panel refreshes 60 times a second, and that a
start during a picture is ignored, are *guesses*. So is the random number: 15 bits, since the stock
firmware divides it as a signed number and uses the remainder as a place in a table. With a register
that kept its value, the falling-block game gave square pieces only (*run*).

**Sources.** Stock firmware: `0x15F4C`, `0x16114` to `0x1626C`, `0x778D0`, `0x63E18` to `0x64004`,
`0x77890`, `0x77924`, `0x77960`; converter `0x137A0` to `0x13AB8`.
