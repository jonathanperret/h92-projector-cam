# Screen and projector

## The panel

The stock firmware's settings name its controller, NV3030A (*read*). It is 240 x 320, mounted turned
a quarter, so the image as held is 320 x 240. At start the stock firmware initialises it by driving
the pins as GPIOs ([board](board.md#pins)), then hands the pins to the [TFT
controller](../soc/display.md) (*read*, *run*).

The initialisation is a table of 31 commands, from `0xFD` to `0x2C` (*read*):

- **The memory write is started once**, by the last command, `0x2C`; nothing found in the code sends
  it again for each frame (*read*). By the [data sheet of the
  NV3030B](https://download.kamami.pl/p1190049-NV3030B_datasheet_V0.6_20220118.pdf), a near
  relative, the write address then wraps to the start after each full frame, and any other command
  ends the write. So after another command, send `0x2C` again, between two frames (*inferred*).
- **Colour inversion**: neither `0x20` (off) nor `0x21` (on) is in the table, nor the reset `0x01`
  (*read*). That data sheet gives off as the state after power-on, so the normal state is `0x20`
  (*inferred*). The table gives `0xB6` the first parameter `0x44`, where that data sheet has the
  start value `0x04` and a bit `rev` that inverts too; that it is this bit is *inferred*. On the
  camera `0x21` inverts the colours and `0x20` brings the normal ones back (*seen*).
- **A panel that has had the table may show inverted colours after another initialisation**; the
  cause is not known. `0x20`, then `0x2C`, brings the normal ones back. *Seen*, each time without a
  reset:
  - The table, then `0x20` and `0x2C`; later the stock firmware started again, and sent its table:
    normal colours. Twice, after two programs.
  - The same without `0x20` after it: inverted. The colours stayed inverted after the stock firmware had started
    again, until `0x20` and `0x2C`. Before that, the stock firmware had started again at least once
    with the [serial port](../soc/uart.md) on, so the panel had got a table with bit 7 of every byte
    at 1; whether that matters is not known.
- `0x35` with 0 enables the TE signal, `0x3A` with `0x55` chooses 16 bits a pixel, `0x36` is 0
  (*read*; meanings from the same data sheet).

**To send a command** between two frames, as the stock firmware does at start (*read*), with
`R_TFT2_CTRL` (`0xD0500000+0x2C0`) = 0: chip select `IOB2` low, `IOB1` low, `IOB0` high, the command
on `IOA0` to `IOA7`, `IOB3` low then high, `IOB2` high. For the command's parameters, `IOB1` is
high. This works beside the running stock firmware (*seen*). `IOB0` then reads 0 though it is set to
1; the other pins read as they are set (*seen*).

**The refresh rate can be changed** with command `0xB1` (*seen*), and both panels obey. The data
sheet above gives rate = oscillator / (divider x (240 + a + h) x (320 + b + v)), with h and v the
first two parameters and a and b not given. The third, the divider, was left at the stock 4.

| h, v | Screen | Projector |
|---|---|---|
| `0x0F`, `0x02`: the stock firmware's | 48.84 Hz | 49.10 Hz |
| `0x1F`, `0x02` | 46.02 Hz | 46.29 Hz |
| `0x3F`, `0x02` | 41.29 Hz | 41.54 Hz |
| `0x0F`, `0x1F` | 44.90 Hz | 45.10 Hz |
| `0x3F`, `0x1F`: the most | 37.92 Hz | 38.14 Hz |

- It is a private command: send `0xFD` `0x06` `0x08` before it, `0xFD` `0xFA` `0xFC` after it, then
  `0x2C`.
- **The panels cannot be configured separately**, as both receive every command, and no way was
  found for the chip to trigger a refresh: with the same setting they still differed by 0.2 to 0.3
  Hz.
- **Do not go below the stock values.** During such a test (h down to 0, about 50 Hz) the screen
  went dim, and stayed so for some 3 minutes after the stock values were sent again; then it was
  bright again (*seen*). The cause is not known, nor whether the setting is to blame.
- **Both rates fell at the same time**, from about 49 Hz to 45.3 and 45.2 within 3 minutes, though
  the stock values were set (*seen*). Within 4 more minutes they were back near 48.8, without a
  restart. The cause is not known either. So synchronise with the TE signal, never with a fixed
  rate. Slower settings alone, ten in 20 s, did not do this: both rates were back at 49.4 to 49.5 Hz
  at the next look, 6 s after the stock values, and still 50 s later (*seen*; the screen was not
  looked at).

**Each panel has its own clock**, by that data sheet an RC oscillator, so the two do not stay
synchronous. **The backlight slightly lowers the screen's refresh rate** (*seen*): with it off for
90 s its rate rose from 48.9 to 49.4 Hz, and with it on again fell back to 48.9 in 2 minutes. The
projector's stayed within 0.1 Hz of 48.9. As the change is gradual, it is probably the heat of the
backlight (*inferred*).

**Example:** [pace](../examples.md#pace-the-panels-refresh-rate).

## Frame buffer

| | | Known |
|---|---|---|
| Size | 240 x 320 pixels of 16 bits, 153600 bytes | *seen* |
| Pixel | RGB565, little endian: `0xF800` red, `0x07E0` green, `0x001F` blue | *seen* |
| Index of the pixel (x, y) of the screen as held | x * 240 + 239 − y | *seen* |
| Address | In `R_TV_FBI_ADDR`, `0xD0500000+0x1E0` | *seen* |

To show it, [send a frame](../soc/display.md#send-a-frame). The panel keeps the last frame received.

## The projector

The board has a connector for a second panel, for a lamp and for a fan (*seen*). Light goes from the
lamp, on a heat sink, through a panel and a lens
([photo](../../../photos/teardown-05-tray-off-optics.jpg)): so the projector shows a panel of its
own (*inferred*).

**On and off.** Pin `IOC6`, 1 = on (*seen*). With the stock firmware, holding the top left key
switches it, by [rules of its own](../../notes/firmware.md#the-projector).

- **The projection without the screen**: `IOC5` at 0 darkens the screen at once and leaves the
  projection as it is; at 1 the screen is back, with its last frame (*seen*,
  [example](../examples.md#backlight-the-screens-light)).
- **Alternately**: with `IOC5` and `IOC6` changed in one write, the screen and the projection
  alternate. The fan starts and stops with the lamp each time (*seen*,
  [example](../examples.md#alternate-screen-and-projection-in-turn)). With another frame sent at
  each change, the two should show different frames alternately (*inferred*).

**The image.** The projector's panel is on the same bus as the screen and takes the same commands:
one `0x21` inverts the colours of both (*seen*). It shows the same image (*seen*). Its own
controller is not known; it must accept the NV3030A's commands: the stock firmware sends one
initialisation, with one chip select, for both (*read*, *run*). The screen stays lit beside the
projection (*seen*).

**One bus, one chip select.** On the board, each data line (package pins 31 to 38) forks near the
chip: one branch runs on under the projector's connector, the other goes through a via
([top](../../../photos/board-top-closeup.jpg)). From there eight traces on the back lead to eight
vias, where the traces of the main connector start ([back](../../../photos/board-bottom.jpg)). All
this is *seen*; the traces pass under a diode, so which is which is *inferred*. Pins 13, 14 and 15
(command or data, chip select, write strobe) fork too (*seen*). One branch reaches the projector's
connector, near contacts 16 to 18; that the other reaches the main one is *inferred* from its place
and the number of traces. Both panels took a command sent with `IOB2` low (*seen*). So the two
cannot be sent different frames (*inferred*). Package pin 19 (`IOC13`) goes to the projector's
connector only (*seen*), and pin 18 (`IOC12`), it seems, to the main one only. The stock firmware
leaves both as inputs (*run*). `IOC12` and `IOC13` are the panels' TE signals, not chip selects:
each rises once per refresh, for 1.9 ms, and not at the same moment, so the two panels refresh
independently (*seen*, with the projector off). Tearing on one or the other follows from it
([timing](../soc/display.md#timing)). Do not drive them.

**The lamp and the fan.** `IOC6` switches both (*seen*): with nothing else changed, the lamp lights,
the fan turns, and the projection shows the same image as the screen, here the USB logo
([example](../examples.md#projector-lamp-and-fan)). So the projector's panel needs no initialisation
of its own, once the stock firmware has initialised the screen. The fan stops at once when the
projector is switched off (*seen*).

**Any image** can be projected the same way (*seen*): send it as a frame, then set `IOC6`. The
projection is upright, like the screen ([how](../examples.md#projector-lamp-and-fan)).

**Sources.** Stock firmware: `0xB219C` (name of the panel), `0x63EF8`, `0x15F4C`, `0x76FFC`;
initialisation of the panel `0x35608`, its table `0xB1FB2`; command by GPIO `0x77118`, its
parameters `0x770BC`; pin of the projector `0x20670`, `0x206A0`.
