# Pins

Five ports of 16 pins, `0x20` apart from `0xC0000000`. Ports 0 to 3 are `IOA` to `IOD` of the data
sheet (*inferred*: the stock firmware sends the screen's data on port 0, and `IOA0` to `IOA7` are
the screen's data pins there). The package does not bring port 4 out. **A pin's number in the stock
firmware is 16 * port + bit**: `IOC5` is `0x25`.

| Offset | Name, for port 0 | Meaning | Known |
|---|---|---|---|
| port * 0x20 + 0x0 | `R_IOA_I_DATA` | Input level | *read*, *Generalplus SDK* |
| port * 0x20 + 0x4 | `R_IOA_O_DATA` | Output level | *read*, *Generalplus SDK* |
| port * 0x20 + 0x8 | `R_IOA_DIR` | Direction: 1 = output | *read*; role from the *Generalplus SDK* |
| port * 0x20 + 0xC | `R_IOA_ATT` | Attribute | *read*; role from the *Generalplus SDK* |
| port * 0x20 + 0x10 | `R_IOA_DRV` | Drive strength; the data sheet gives two currents | *read*; role from the *Generalplus SDK* |
| 0x108, 0x10C | `R_FUNPOS0`, `R_FUNPOS1` | Which peripheral uses which pins | *read*, in part; *Generalplus SDK* |
| 0x110 | `R_KEYCH` | Goes with the eight inputs of [interrupt `0x27`](interrupts.md#lines). The stock firmware has a routine that reads it, never called; nothing found writes it | *Generalplus SDK* (name); *read* |
| 0x114 | `R_GPIOCTRL` | Written by the stock firmware, role unknown | *Generalplus SDK* (name) |
| 0x17C | | A bit for each of the same eight inputs, in a routine that is never called | *read* |
| 0x140 | `R_SYSMONI_CTRL` | [Startup straps](boot.md#startup-straps) | *read*. The BootROM's message calls the value `IOTRAP` |

The stock firmware sets a pin up with two calls, one for each of these (*read*):

| Call | Attribute, +0xC | Direction, +0x8 | Output, +0x4 |
|---|---|---|---|
| Output | 1 | 1 | the level |
| Input, as for buttons | 0 | 0 | 1 |
| A pin that a peripheral drives: the card's clock | 1 | 0 | |

So an attribute of 1 gives a plain output. With an input, attribute 0 and an output bit of 1
probably select the pull-up (*inferred*).

The stock firmware changes an output with `0x1B9FC`, which reads the port's register and writes it
back with interrupts on (*read*). So a program beside it that has changed a pin and lets other tasks
run may find its change undone, or done again.

The pins that the camera uses are in [board.md](../camera/board.md#pins).

**In the emulator**: the registers keep what is written, and nothing is connected to the pins but
the flash's chip select (`IOD0`), the [panel](../camera/screen.md)'s eight data and three control
pins, the screen's light and the projector (`IOC5`, `IOC6`, [board](../camera/board.md#pins)), the
two [refreshes](display.md#timing) (`IOC12`, `IOC13`) and the [serial port](uart.md)'s output
(`IOA7`). The input level of a plain output is the one it is set to, but 0 for `IOB0`, as on the
camera ([seen](../camera/screen.md#the-panel)); that of a pin that nothing drives is 0, a *guess*.
The straps read 0.

**Sources.** Stock firmware: `0x1B960` (+0x8 and +0xC), `0x1B9D8` (input), `0x1B9FC` (output),
`0x1BA4C` (+0x10), `0x1BAA8` (+0xC), `0x20238` (buttons).
