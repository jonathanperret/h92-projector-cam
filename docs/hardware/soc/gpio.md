# Pins

Five ports of 16 pins, `0x20` apart from `0xC0000000`. Ports 0 to 3 are `IOA` to `IOD` of the data
sheet (*inferred*: the firmware sends the screen's data on port 0, and `IOA0` to `IOA7` are the
screen's data pins there). The package does not bring port 4 out. **A pin's number in the firmware
is 16 * port + bit**: `IOC5` is `0x25`.

| Offset | Meaning | Known |
|---|---|---|
| port * 20 + 0 | Input level | *read* |
| port * 20 + 4 | Output level | *read* |
| port * 20 + 8 | Direction: 1 = output | *read*; the role from the *SDK* (`R_IOA_DIR`) |
| port * 20 + C | Attribute | *read*; the role from the *SDK* (`R_IOA_ATT`) |
| port * 20 + 10 | Drive strength; the data sheet gives two currents | *read*; the role from the *SDK* (`R_IOA_DRV`) |
| 108, 10C | Which peripheral uses which pins | *read*, in part; *SDK* `R_FUNPOS0`, `R_FUNPOS1` |
| 110, 114, 17C | Unknown; 114 is `R_GPIOCTRL` in the *SDK* | |
| 140 | [Startup straps](boot.md#startup-straps) | *read* |

The firmware sets a pin up with two calls, one for each of these (*read*):

| Call | Attribute, +C | Direction, +8 | Output, +4 |
|---|---|---|---|
| Output | 1 | 1 | the level |
| Input, as for buttons | 0 | 0 | 1 |
| A third form, use not seen | 1 | 0 | |

So an attribute of 1 gives a plain output. With an input, attribute 0 and an output bit of 1
probably select the pull-up (*inferred*).

The pins that the camera uses are in [board.md](../camera/board.md#pins).

**In the emulator**: the registers keep what is written, and nothing is connected to the pins but
the flash's chip select (`IOD0`), the screen's light and the projector (`IOC5`, `IOC6`,
[board](../camera/board.md#pins)). The straps read 0.

**Sources.** Firmware: `0x1B960` (+8 and +C), `0x1B9D8` (input), `0x1B9FC` (output), `0x1BA4C`
(+10), `0x1BAA8` (+C), `0x20238` (buttons).
