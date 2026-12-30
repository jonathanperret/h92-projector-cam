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
| Steady frames, without tearing | Ready, on the screen or in the projection: about 49 a second | [display](soc/display.md#timing) | |
| Read the buttons | Ready, two at once included but for the shutter with right | [keys](camera/keys.md#two-keys-at-once) | Whether the values move with the battery |
| Play a sound | Ready | [audio](soc/audio.md) | Meaning of bits 6:0 of `R_DAC_CHA_CTRL` |
| Measure time, pace a game | Ready | [timers](soc/timers.md), [an interrupt routine](examples.md#handler-an-interrupt-at-each-projector-refresh) | |
| Random numbers | Ready: one read | [display](soc/display.md#display-controller) | |
| Run fast | Ready | [cache](soc/clocks-power.md#cache) | Nothing for speed: the on-chip RAM is slower than the cache, and more than 11 writes in a row fill the write buffer |
| Copy pictures without the CPU, sprites with a transparent colour and fills included | Ready | [dma](soc/dma.md#copy-a-sprite) | |
| Sprites and text layers put on the picture as it is sent | **Not in this chip**: copy them into the picture | [display](soc/display.md#display-controller) | |
| Turn a picture by a quarter turn | Ready: 2.66 ms for a whole screen | [display](soc/display.md#image-converter) | |
| Enlarge a picture | Described | [scaler](soc/scaler.md) | Use by our own code |
| Load and save files | Described | [sd](soc/sd.md) | Use of the card by our own code; a file system |
| Project, darken the screen | Ready | [screen](camera/screen.md#the-projector) | |
| Show a JPEG picture, play a video | Described | [jpeg](soc/jpeg.md) | Use by our own code |
| Battery level | Ready, as a number | [keys](camera/keys.md#battery) | The voltage of each step |
| Date and time | Ready | [clocks-power](soc/clocks-power.md#real-time-clock) | |
| Keep running, switch off | Described | [clocks-power](soc/clocks-power.md#watchdog) | The watchdog's exact period; switching off by our own code |
| Run without the stock firmware | Described | [boot](soc/boot.md) | Set-up of the panel, the sound and the clocks by our own code, from the start |
| Take pictures | Gap | [camera-input](soc/camera-input.md) | Most of the image processor. The sensor answers our code ([board](camera/board.md#image-sensor)) |
| Talk to a computer | Described | [usb](soc/usb.md) | Our own code sends and receives on the camera, at both speeds. Our own disk was too slow there at full speed ([why](../notes/usb-high-speed.md)); at high speed it works. Our serial port has run in the emulator only |

## By peripheral

How many of the registers that the stock firmware uses are described, by their offsets. The numbers
are approximate: they come from its code and from runs in the emulator, addresses computed while it
runs may be missing, and a register described may still have unknown bits.

| Peripheral | Registers | Weight for apps |
|---|---|---|
| Pins, timers, DMA, I2C, sound output, real-time clock, power unit, card, flash controller | All, or nearly | High |
| JPEG codecs | All, or nearly | Middle |
| Interrupts | All | High |
| Display controller | About 20 of 30. Missing: +0xE8, +0x240, +0x36C, +0x3A0, +0x3AC, +0x3C8 | High |
| ADC | 8 of 14. Missing: those from +0x40 on, set with the microphone | Low |
| System | About 21 of 24. Missing: +0x48, +0x78 | Middle |
| Scalers | About 20 of 30 | Middle |
| Image converter | 9 of 10. Missing: +0x24 | High |
| MIPI input | 4 of 9 | Low |
| USB | About 70 of 80 | Low |
| Image processor | About 15 of 190, and none of its tables from +0x800 on | Low |

Not used by the stock firmware, so not in these numbers: the second serial port, the second I2C, the
second card controller, the touch panel, PWM and USB host.
