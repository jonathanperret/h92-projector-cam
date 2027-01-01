# Hardware reference: the H92 projector camera and its chip, the GPCV2247F

For programmers who want to write code for this camera. It answers "which address, which bit, which
pin, in which order", and says for each answer how it is known.

The camera is a small handheld: one chip with an ARM7TDMI at up to 144 MHz, 8 MiB of RAM and 8 MiB
of flash, a 320 x 240 screen, a second connector for the projector's panel, a lamp and a fan, six
buttons, an image sensor, a memory card, USB, a loudspeaker and a microphone. The chip's maker
publishes a [datasheet](../../datasheets/GPCV2247FV10_ds.pdf) with the pins and the electrical
values, but no description of the registers; none is known to be public.
For related chips, the maker's software development kit, called the Generalplus SDK here, is public,
and one of its header files names the registers. Many are the same here, but not all: see
[the Generalplus SDK](#the-generalplus-sdk).

**How far it goes.** Most of what a game needs is checked on the camera: drawing, buttons, sound,
time, copying images, the projector, the memory card. The JPEG codecs and the scalers are described
mostly from the code of the stock firmware. The largest gap is the image processor.
[coverage](coverage.md) lists it by need and by peripheral, and [open-questions](open-questions.md)
lists what is left to test.

## What is where

**The chip**: what should be true of any GPCV2247F.

| Page | Subject |
|---|---|
| [overview](soc/overview.md) | Specifications, state of our knowledge of each part |
| [memory-map](soc/memory-map.md) | Memories, and the address of each peripheral |
| [boot](soc/boot.md) | BootROM, image header, startup straps |
| [clocks-power](soc/clocks-power.md) | CPU clock, watchdog, SDRAM, real-time clock, power inputs, cache |
| [interrupts](soc/interrupts.md) | Controller, list of the lines |
| [gpio](soc/gpio.md) | GPIO, pin multiplexing |
| [timers](soc/timers.md), [dma](soc/dma.md), [adc](soc/adc.md), [uart](soc/uart.md), [i2c](soc/i2c.md) | The small peripherals |
| [spi-flash](soc/spi-flash.md), [sd](soc/sd.md), [usb](soc/usb.md) | Flash, memory card, USB |
| [display](soc/display.md), [audio](soc/audio.md) | TFT controller and rotation engine; sound output and input |
| [camera-input](soc/camera-input.md) | MIPI input, image processor, exposure and white balance |
| [jpeg](soc/jpeg.md), [scaler](soc/scaler.md) | JPEG codecs, scalers and their pixel formats |

**The camera**: what is true of the H92. Another device with this chip has other parts and pins.

| Page | Subject |
|---|---|
| [board](camera/board.md) | Parts, connectors, **pin table** |
| [screen](camera/screen.md) | Panel, framebuffer, how to draw; the projector |
| [buttons](camera/buttons.md) | Buttons and battery voltage |
| [flash](camera/flash.md) | The flash chip |

[examples](examples.md): small programs in assembly, with their results.

[coverage](coverage.md): what is covered and what is not, by what a program needs and by peripheral.

[open-questions](open-questions.md): what is not known, and the test that would settle it.

## How things are written

- **Every hexadecimal number has the prefix `0x`**, offsets in tables too; a number without it is
  decimal. The only exceptions are USB IDs, in their usual form (`1b3f:8006`), and names or
  markings of parts (GPCV2247F, `4056E`).
- `0xD0500000+0x2C0` is the register at `0xD05002C0`: the peripheral's base, then the offset. Tables
  of one peripheral give the offset alone. Registers are 32 bits wide, in memory, and little endian.
- Bits are numbered from 0, the lowest; `14:10` is the field from bit 14 down to bit 10.
- **Names come from existing documentation whenever there is one**, spelt as there: the datasheet,
  the messages of the BootROM, then the [Generalplus SDK](#the-generalplus-sdk). A name is taken
  only if the use in the stock firmware fits it. Otherwise the peripheral has a name made up here,
  and the register none.
- The *Generalplus SDK*'s prefixes: `R_` a register, `P_` its address. Names without a prefix are
  members of its structures. For a repeated part, the name given is that of the first: `R_IOA_DIR`,
  `R_IOB_DIR`…
- **"R = X" writes the whole register.** "Set bit n of R" and "clear bit n of R" read the register,
  change that bit and write it back; "bits a:b of R = X" changes that field alone. "Write 1 to clear"
  is said of flags that a write of 1 resets.
- A *word* is 32 bits, a *halfword* 16. "High" and 1 are the same for a pin.
- *BootROM*: the 32 KiB program in the chip. *Stock firmware*: what the camera was sold with.
  Code addresses in "Sources" are in the stock firmware in RAM, or `ROM` and an offset.

## Glossary

The term used in these pages, and others for the same thing.

| In these pages | Also called |
|---|---|
| Backlight | Light of the screen |
| Buttons | Keys, resistor ladder |
| Encode, decode (JPEG) | Compress, decompress |
| FIFO | Queue |
| Frame | One image as sent to the panel, or as output by the image sensor |
| Framebuffer | The memory that holds the frame sent to the panel |
| Image | Pixels in memory, of any size |
| Image processor | Image signal processor, ISP; `CDSP` |
| Interrupt line | Interrupt request, IRQ |
| Rotation engine | 2D engine, rotator |
| Scaler | Resizer; it upscales and downscales |
| Slice | Part of an image, some lines high, processed at once; strip, band |
| Stride | Pitch: from the start of one line to the start of the next |
| TE signal | Tearing effect output of a panel |
| TFT controller | Display controller, LCD controller |
| Tearing | Parts of two frames visible in one refresh |

## The hardware, not the stock firmware

Much of what is known was read in the stock firmware. These pages describe the hardware, for a
program that may run without that firmware. What that firmware does with it is mentioned only in
passing, where it helps to use the hardware, and always by name: "the stock firmware does…". The
rest is in the
[research notes](../notes/firmware.md#what-the-stock-firmware-does-with-the-hardware).

## How far to trust it

| Word | Means |
|---|---|
| *seen* | Observed on the camera: its memory, its behaviour, its board |
| *read* | Read in the code of the BootROM or the stock firmware. The values and the order are what that code uses; the meaning given to them is inferred |
| *datasheet* | Stated by the maker of the part; not checked here |
| *Generalplus SDK* | The maker's name or value in the [Generalplus SDK](#the-generalplus-sdk). Not proof for this chip |
| *run* | Observed by running the stock firmware or the BootROM away from the camera. **Not a check of the hardware** |
| *inferred* | It fits what is known; nobody has tried it |

This reference holds only what is known now. How it was found is in the [research notes](../../README.md#research-notes):
[firmware.md](../notes/firmware.md), [usb-and-card.md](../notes/usb-and-card.md),
[bootrom.md](../notes/bootrom.md), [dumps](../../dumps/README.md).

## The Generalplus SDK

Trees of the maker's software kit are public on GitHub, put there by users. Each has a header,
`driver_l1/inc/drv_l1_sfr.h`, that names the registers, and the drivers:

| Tree | Chip |
|---|---|
| [yilanjueding123/7801](https://github.com/yilanjueding123/7801) | GPCV4248 (2018) |
| [yilanjueding123/3312-v002](https://github.com/yilanjueding123/3312-v002) | GPCV1248 (2017) |
| [lionyhw/JHDH-8412_1247](https://github.com/lionyhw/JHDH-8412_1247) | GPCV1247 (2018) |
| [freexyz/gpl32](https://github.com/freexyz/gpl32) | GPL326xx, GPL327xx (2016) |

**This chip is in none of them, and differs.** Compared with what the stock firmware and BootROM do:

| | |
|---|---|
| Same address, same use | GPIO, flash controller, timers, time bases, real-time clock, serial port 1, I2C, system (clock, watchdog, power buttons), interrupts, DMA, display, cache, JPEG codec (the Generalplus SDK has only one, at `0xD0700000`) |
| Same registers at another address, given here as in the Generalplus SDK | ADC (`0xC00C0000`), sound output (`0xC00D0000`), SPI (`0xC0080000`, `0xC0090000`), memory card (`0xC00A0000`), external real-time clock (`0xC0090000`) |
| Different registers or values | Initialisation of the SDRAM, DMA request numbers, some registers of the display, the scalers from +0x28 on |
| Absent from the Generalplus SDK | Rotation engine at `0xC0240000`, USB at `0xD1100000`, MIPI input at `0xD0F00000` |

So take a name or a bit from there only when the use in the stock firmware fits, and check it on the
camera. The trees state no licence: link to them, and do not copy their files here.
