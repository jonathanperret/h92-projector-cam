# The board

One board, marked `XNO-P84-H92-MAIN 20241214 V05` (*seen*:
[top](../../../photos/board-top-closeup.jpg), [bottom](../../../photos/board-bottom.jpg)).

## Parts

*Seen*, by their markings; the roles are *inferred* unless the marking says it.

| Part | Marking | Role |
|---|---|---|
| Processor | `GPCV2247F -QVM31 MPGHE16.00 2623` | [The chip](../soc/overview.md) |
| Flash | Puya `P25D64SH` | [Flash memory](flash.md), 8 MiB |
| Crystal | `32.768` | Crystal of the real-time clock, 32.768 kHz |
| Charger | `4056E` | Battery charger |
| Regulator | `662K` | Supplies 3.3 V |
| Two converters, with inductors marked `2R2` | | Voltage converters, for supplies |
| Converter with an inductor marked `3R3` and diodes `SS54` | | Perhaps the supply of the projector's lamp |
| Two resistors beside the lamp's connector | `R750` | 0.75 Ω each if read right; perhaps they set or sense the lamp's current |
| White board on the projector's heat sink | `MT-DM201`, then a character not readable and more under a tape ([photo](../../../photos/engine-screwed-in-lower-shell.jpg), in the mirror) | Probably carries the projector's lamp |
| Battery | 3.7 V, 2500 mAh, 9.25 Wh | |
| Loudspeaker | 8 Ω, 1 W | |
| Pad `TX` beside the processor | | Probably the [serial port](../soc/uart.md)'s output |

## Connectors

*Seen* ([photo with the names](../../../photos/board-in-lower-shell.jpg), the cables of the screens,
fan and lamp unplugged). Most printed names are in Chinese; the translations are not the maker's.
"Left" and "right" are for the board oriented as in that photo, the image sensor's connector at the
top.

| Printed name | Connected part |
|---|---|
| 主屏 | Main screen, flat flexible cable (FFC), 22 contacts, number 1 at the right |
| 投影屏 | **Projector's screen**, FFC, 22 contacts, number 22 at the right |
| 投影灯 | Projector's lamp, 2 contacts, + at the left |
| 风扇 | Fan, 2 contacts, + at the left |
| 摄像头 | Image sensor, FFC, 20 contacts |
| 电池 | Battery |
| 喇叭 | Loudspeaker |
| `KEY1` | Board with three buttons, left of the screen as the camera is held ([photo](../../../photos/button-boards-screwed-in.jpg)), 7 contacts. The two small parts at its lower end are LEDs, one blue and one red, which shine through the same pinhole below the power button (*seen*, [photo](../../../photos/charging-screen-power-led.jpg)). [`IOC7`](#pins) drives the blue one. The charger drives the red one, without the processor: it is lit with the camera off and a charger connected, and goes out when the battery is full (*seen*; its driver *inferred*) |
| `KEY2` | Board with three buttons, right of the screen, 3 contacts |
| `MIC` | Microphone, on two pads, + at the right |

There are also a USB-C socket, a card socket and a push button beside the USB socket. The case has a
small hole marked `Reset` beside a narrow slot, at the end of one grip (*seen*,
[photo](../../../photos/shells-together-side.jpg)): probably that button and the USB socket
(*inferred*). It switches the camera off, even with USB plugged in, and does not lead to the
BootROM's USB mode; the power button then starts the camera again, and its real-time clock has kept
running (*seen*). The cable can stay connected: with a card, the stock firmware then starts as a USB
disk (*seen*). This also recovers a camera whose program hangs, with no USB device left (*seen*).
What the button is wired to is not known.

The USB-C socket has no 5.1 kΩ pull-down resistors on its CC pins, so a USB-C to USB-C cable gives
the camera no power ([notes](../../notes/usb-and-card.md#the-cable)).

## Pins

The package's pin numbers are the data sheet's. Their registers: [gpio](../soc/gpio.md).

| Pin | Package | Use | Known |
|---|---|---|---|
| `IOA0`–`IOA7` | 31–38 | Data bus of the panel | *read*, *data sheet* |
| `IOB0` | none | Read strobe of the panel | *read* as a pin that the stock firmware drives; the role is *inferred* |
| `IOB1` | 13 | Data/command select of the panel: 0 for a command, 1 for its data | *read*; role *inferred* |
| `IOB2` | 14 | Chip select of the panel, active low | *read*; role *inferred* |
| `IOB3` | 15 | Write strobe of the panel, active low | *read*; role *inferred* |
| `IOC4` | 51 | Belongs to the image sensor: the stock firmware calls it `cmos-sensor` and sets it to 1 at start | *read* |
| `IOC5` | 52 | Enables the [screen](screen.md)'s backlight, active high | *read*, *run*, *seen* |
| `IOC6` | 53 | Enables the [projector](screen.md#the-projector)'s lamp and fan, active high | *seen* |
| `IOC7` | 54 | Lights the blue LED below the power button, active high. [When the stock firmware lights it](../../notes/firmware.md#the-blue-led) | *read*; the LED *seen* |
| `IOC12`, `IOC13` | 18, 19 | Inputs for the TE signals: `IOC12` from the screen, about 49 Hz ([display](../soc/display.md#timing)), and `IOC13` from the projector's panel, at about the same rate | *seen*, each by which panel shows tearing when frames are synchronised with it |
| `IOD10`, `IOD11`, `IOD13` | 29, 28, 26 | Memory card: `IOD10` is the command line, `IOD11` the clock, `IOD13` the data line ([sd](../soc/sd.md)) | *read*; roles *inferred* |
| `IOD0` | 55 | Chip select of the flash, when SPI0 drives it | *read* |
| `ADIN0` | 46 | Analog input for the [buttons and the battery voltage](keys.md) | *read* |
| `PWR_ON0`–`2` | 63, 64, 1 | Power button | *data sheet*; which one is not known |

**`IOC6` controls the lamp and its fan together** (*seen*): set to 1 for a second, with nothing else
changed, it lights the lamp and the fan runs ([example](../examples.md#projector-lamp-and-fan)). The
lamp has a heat sink and a fan, so it is meant to be cooled.

## Image sensor

A JX-H63P of SOI (Silicon Optronics), 1280 x 720. Its registers `0x0A` and `0x0B` read `0x08` and
`0x48` (*seen*, [sensor](../examples.md#sensor-which-image-sensor-is-it)), the identification number
in [OpenIPC's driver](https://github.com/OpenIPC/openingenic/blob/master/kernel/sensors/t23/jxh63p/jxh63p.c)
for it, which also gives the size. Register `0x09` reads `0x01`. The flat cable of its module is
marked `HLW-H92-63P` (*seen*, [photo](../../../photos/engine-screwed-in-lower-shell.jpg)), and the
version string is `U80-H92-H63P-3030A-260730`, where `3030A` is the panel's NV3030A.

It has the [I2C](../soc/i2c.md) address `0x80` (*seen*). **It must be woken up before it answers.**
After power-on it does not acknowledge its address until two things have been enabled together:

- its clock: set `0x2900` in `R_SYSTEM_CTRL` (`0xD000000C`) and `0x4800` in `R_CSI_TG_CTRL1`
  (`0xD0500244`);
- the image processor's input: bits 4:0 of `R_SYSTEM_MIPI_CTRL` (`0xD0000008`) = `0x19`.

Neither alone is enough, and MIPI is not needed. From then on it answers with both disabled again.
All this is *seen*, in disk mode, Camera not opened since power-on. The stock firmware sets them
before the home menu (*run*).

No data sheet for it was found. The stock firmware supports only this one: an event "csi flip"
(`0xA00000`) only prints a message, and the routine that would mirror the image has no caller
(*read*).

**Sources.** Stock firmware: device table `0xB12D4` to `0xB1400`, its routines `0x20130` to
`0x20778`, shutdown `0x239A4`, panel pins `0x76FFC` to `0x77270`; the sensor's wake-up `0x18F48`,
`0x18F74`, `0x50634`; mirroring its image, without a caller, `0x2EE40`.
