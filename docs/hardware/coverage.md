# What is covered, and what is not

First by what a program needs, games in particular, then by peripheral. The tests that would fill
the gaps are in [open-questions.md](open-questions.md).

## What a program needs

In order of usefulness to a game. *Ready*: a program has done it on the camera, as described here.
*Described*: the registers are known from the stock firmware, but no such check was made. *Gap*:
something that a program needs is not known.

| Need | State | Where | What is missing |
|---|---|---|---|
| Draw on the screen | Ready | [display](soc/display.md), [screen](camera/screen.md) | |
| Constant frame rate, without tearing | Ready, on the screen or in the projection, at about 49 frames per second | [display](soc/display.md#timing) | |
| Read the buttons | Ready, also for two buttons at once, except the shutter with right | [buttons](camera/buttons.md#two-buttons-at-once) | Whether the values change with the battery voltage is not known |
| Play a sound | Ready | [audio](soc/audio.md) | The meaning of bits 6:0 of `R_DAC_CHA_CTRL` (+0x0) is not known |
| Measure time, pace a game | Ready | [timers](soc/timers.md), [an interrupt handler](examples.md#handler-an-interrupt-at-each-projector-refresh) | |
| Random numbers | Ready: each read of a register gives one | [display](soc/display.md#tft-controller) | |
| Run fast | Ready | [cache](soc/clocks-power.md#cache) | Nothing is missing. The on-chip RAM is slower than the cache, and more than 11 consecutive writes fill the write buffer |
| Copy images without the CPU, sprites with a transparent colour and fills included | Ready | [dma](soc/dma.md#copy-a-sprite) | |
| Sprites and text layers composited in hardware as the frame is sent | **Not in this chip**: they must be copied into the framebuffer | [display](soc/display.md#tft-controller) | |
| Rotate an image by 90° | Ready: a full screen takes 2.66 ms | [display](soc/display.md#rotation-engine) | |
| Upscale an image | Ready from YUV: 160 x 240 to 240 x 320 pixels takes 0.61 ms | [scaler](soc/scaler.md) | **RGB565 cannot be the input**; the position in the line is not verified |
| Read and write the memory card | Ready, tested with one card | [sd](soc/sd.md) | Other cards have not been tested |
| Project, switch the backlight off | Ready | [screen](camera/screen.md#the-projector) | |
| Show a JPEG image, play a video | Described | [jpeg](soc/jpeg.md) | Decoding has not been tested on the camera |
| Battery level | Ready, as an ADC value | [buttons](camera/buttons.md#battery) | The voltage that each threshold stands for is not known |
| Date and time | Ready | [clocks-power](soc/clocks-power.md#real-time-clock) | |
| Feed the watchdog, switch off | Described | [clocks-power](soc/clocks-power.md#watchdog) | The watchdog's exact timeout is not known, and switching off has not been tested |
| Run without the stock firmware | Described | [boot](soc/boot.md) | The initialisation of the panel, the sound and the clocks from reset has not been tested |
| Take photos | Gap | [camera-input](soc/camera-input.md) | Most of the image processor is not known. The sensor answers ([board](camera/board.md#image-sensor)) |
| Talk to a computer | Ready for control, bulk and interrupt transfers, with bulk at both speeds | [usb](soc/usb.md) | Isochronous video is described; endpoint 7, for sound, sends no data yet; some [questions](open-questions.md#chip) about the endpoints are open |

## By peripheral

How many of the registers that the stock firmware uses are described, by their offsets. The numbers
are approximate: they come from its code and from its execution, addresses computed at run time may
be missing, and a register described may still have unknown bits.

| Peripheral | Registers | Importance for programs |
|---|---|---|
| GPIO, timers, DMA, I2C, sound output, real-time clock, power unit, card, flash controller | All, or nearly all | High |
| JPEG codecs | All, or nearly all | Medium |
| Interrupts | All | High |
| TFT controller | About 20 of 30. Missing: +0xE8, +0x240, +0x36C, +0x3A0, +0x3AC, +0x3C8 | High |
| ADC | 8 of 14. Missing: those from +0x40 on, set with the microphone | Low |
| System | About 21 of 24. Missing: +0x48, +0x78 | Medium |
| Scalers | About 20 of 30 | Medium |
| Rotation engine | 9 of 10. Missing: +0x24 | High |
| MIPI input | 4 of 9 | Low |
| USB | About 70 of 80 | Low |
| Image processor | About 15 of 190, and none of its tables from +0x800 on | Low |

Not used by the stock firmware, so not in these numbers: the second serial port, the second I2C, the
second card controller, the touch panel, PWM and USB host.
