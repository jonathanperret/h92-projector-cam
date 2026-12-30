# Pins

Five GPIO ports of 16 pins, `0x20` apart from `0xC0000000`. Ports 0 to 3 are `IOA` to `IOD` of the
data sheet (*inferred*: the stock firmware sends the screen's data on port 0, and `IOA0` to `IOA7`
are the screen's data pins there). Port 4 is not bonded out in this package. **A pin's number in the
stock firmware is 16 * port + bit**: `IOC5` is `0x25`.

| Offset | Name, for port 0 | Meaning | Known |
|---|---|---|---|
| port * 0x20 + 0x0 | `R_IOA_I_DATA` | Reads the input level of each pin: 1 = high, 0 = low | *read*, *Generalplus SDK* |
| port * 0x20 + 0x4 | `R_IOA_O_DATA` | Sets the output level of each pin: 1 = high, 0 = low | *read*, *Generalplus SDK* |
| port * 0x20 + 0x8 | `R_IOA_DIR` | Sets the direction of each pin: 1 = output, 0 = input | *read*; role from the *Generalplus SDK* |
| port * 0x20 + 0xC | `R_IOA_ATT` | Attribute of each pin; its effect is described below | *read*; role from the *Generalplus SDK* |
| port * 0x20 + 0x10 | `R_IOA_DRV` | Drive strength of each pin; the data sheet gives two currents, and which value selects which is not known | *read*; role from the *Generalplus SDK* |
| 0x108, 0x10C | `R_FUNPOS0`, `R_FUNPOS1` | Pin multiplexing: fields that select the pins of each peripheral | *read*, in part; *Generalplus SDK* |
| 0x110 | `R_KEYCH` | Related to the eight inputs of [interrupt `0x27`](interrupts.md#lines). The stock firmware has a routine that reads it, never called; nothing found writes it | *Generalplus SDK* (name); *read* |
| 0x114 | `R_GPIOCTRL` | Role unknown; the stock firmware writes it | *Generalplus SDK* (name) |
| 0x17C | | One bit for each of the same eight inputs, in a routine that is never called; the meaning of its values is not known | *read* |
| 0x140 | `R_SYSMONI_CTRL` | State of the [startup straps](boot.md#startup-straps) | *read*. The BootROM's message calls the value `IOTRAP` |

The stock firmware configures a pin with two calls, one for each of these (*read*):

| Configuration | `R_IOx_ATT` (+0xC) | `R_IOx_DIR` (+0x8) | `R_IOx_O_DATA` (+0x4) |
|---|---|---|---|
| Output | 1 | 1 | the level |
| Input, as for buttons | 0 | 0 | 1 |
| Alternate function, driven by a peripheral: the card's clock | 1 | 0 | |

So an attribute of 1 gives a plain output. With an input, attribute 0 and an output bit of 1
probably select the pull-up (*inferred*).

The stock firmware changes an output level by a read-modify-write of the port's register with
interrupts enabled (*read*). So this is a race condition for a program that runs beside it: if other
tasks run after it has changed a pin, its change may be lost, or applied again.

The pins that the camera uses are in [board.md](../camera/board.md#pins).

**Sources.** Stock firmware: `0x1B960` (+0x8 and +0xC), `0x1B9D8` (input), `0x1B9FC` (output level),
`0x1BA4C` (+0x10), `0x1BAA8` (+0xC), `0x20238` (buttons).
