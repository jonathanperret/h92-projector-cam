# What is covered, and what is not

First by what an app needs, games above all, then by peripheral. The tests that would fill the gaps
are in [open-questions.md](open-questions.md).

## What an app needs

In the order of use to a game. *Ready*: our own code has done it on the camera. *Described*: the
registers are known from the stock firmware, but our own code has not used them on the camera.
*Gap*: something that an app needs is not known.

| Need | State | Where | What is missing |
|---|---|---|---|
| Draw on the screen | Ready | [display](soc/display.md), [screen](camera/screen.md) | |
| Steady frames, without tearing | Gap | [display](soc/display.md#timing) | Whether external line 0 is the panel's tearing-effect output, and its rate; what a start does while a picture is being sent. A picture takes 16.04 ms (*seen*) |
| Read the buttons | Ready, one at a time | [keys](camera/keys.md) | **Two buttons at once**: five of the six share one ADC input, so a pair may read as another button. A game needs to know which pairs can be told apart |
| Play a sound | Described | [audio](soc/audio.md) | Our own code has not played any; bits 6:0 of `R_DAC_CHA_CTRL` |
| Measure time, pace a game | Ready | [timers](soc/timers.md) | An interrupt handler of our own |
| Random numbers | Described | [display](soc/display.md#display-controller) | That `R_RANDOM0` changes by itself, and how many bits it has |
| Run fast | Ready | [cache](soc/clocks-power.md#cache) | Use of the 4 KiB of on-chip RAM for code or data |
| Copy pictures without the CPU | Ready for plain copies | [dma](soc/dma.md) | Copies of a sprite with a transparent colour, fills (*SDK* only) |
| Sprites and text layers in hardware | Gap | [display](soc/display.md#display-controller) | Whether this chip has the *SDK*'s picture processor. The stock firmware does not use it |
| Turn a picture by a quarter turn | Described | [display](soc/display.md#image-converter) | Which mode is which turn. The frame buffer is turned, so an app that draws upright needs this, or draws turned |
| Enlarge a picture | Described | [scaler](soc/scaler.md) | Use by our own code |
| Load and save files | Described | [sd](soc/sd.md) | Use of the card by our own code; a file system |
| Project, darken the screen | Ready | [screen](camera/screen.md#the-projector) | |
| Show a JPEG picture, play a video | Described | [jpeg](soc/jpeg.md) | Use by our own code |
| Battery level | Ready, as a number | [keys](camera/keys.md#battery) | The voltage of each step |
| Date and time | Ready | [clocks-power](soc/clocks-power.md#real-time-clock) | |
| Keep running, switch off | Described | [clocks-power](soc/clocks-power.md#watchdog) | The watchdog's exact period; switching off by our own code |
| Run without the stock firmware | Described | [boot](soc/boot.md) | Set-up of the panel, the sound and the clocks by our own code, from the start |
| Take pictures | Gap | [camera-input](soc/camera-input.md) | Most of the image processor. The sensor answers our code ([board](camera/board.md#image-sensor)) |
| Talk to a computer | Gap | [usb](soc/usb.md) | Enumeration, the pipes at high speed |

## By peripheral

How many of the registers that the stock firmware uses are described, by their offsets. The numbers
are approximate: they come from its code and from runs in the emulator, addresses computed while it
runs may be missing, and a register described may still have unknown bits.

| Peripheral | Registers | Weight for apps |
|---|---|---|
| Pins, timers, DMA, I2C, sound output, real-time clock, power unit, card, flash controller | All, or nearly | High |
| JPEG codecs | All, or nearly | Middle |
| Interrupts | All but one, +0x24 | High |
| Display controller | About 20 of 30. Missing: +0xE8, +0x180, +0x184, +0x1C0 to +0x1C8, +0x240, +0x36C, +0x3A0, +0x3AC, +0x3C8 | High |
| ADC | 8 of 14. Missing: those from +0x40 on, set with the microphone | Low |
| System | About 20 of 24. Missing: +0x48, +0x74, +0x78 | Middle |
| Scalers | About 20 of 30 | Middle |
| Image converter | 8 of 10. Missing: +0x1C, +0x24 | Middle |
| MIPI input | 4 of 9 | Low |
| USB | About 20 of 80 | Low |
| Image processor | About 15 of 190, and none of its tables from +0x800 on | Low |

Not used by the stock firmware, so not in these numbers: the second serial port, the second I2C, the
second card controller, the touch panel, PWM and USB host.
