# Start: BootROM and image header

The BootROM is 32 KiB, names itself `GP15F$iROM_V0.0.1`, and prints messages on the
[serial port](uart.md) (*read*).

## Order

1. Read the startup straps (below).
2. Start the clock and the SDRAM.
3. Look for an image header in the flash: ten times through its read-only window at `0xB0000000`,
   then over [SPI0](spi-flash.md#spi0), on three sets of pins. If there is one, load the image and
   jump to it.
4. Otherwise start the USB download mode, `1b3f:8006` (*seen*, with the flash's data output held to
   ground at power-up). It reads memory and flash over USB at full speed:
   [dumps](../../../dumps/README.md). Until a computer resets the bus, it tries the flash again from
   time to time.

*Read*, but for what is marked; steps 1 to 3 also *run*.

## Image header

At offset 0 of the flash. The values are the stock firmware's.

| Offset | Value | Meaning |
|---|---|---|
| 0x0 | `SPII` | Signature |
| 0x4 | `0x30000200` | Source: flash offset `0x200` |
| 0x8 | `0x20000000` | Destination |
| 0xC | 0 | Start address |
| 0x10 | `0xB5400` | Size in bytes |
| 0x14 | `SRIy` | Word 1 XOR `SPII`: the BootROM checks it |
| 0x18 | `0x01000510 0x00010001 0xD0667802 0x00000005` | Unknown |
| 0x28 | pairs | Address and value of registers that the BootROM writes before the copy, up to an address of 0 (the end condition is *inferred*) |

The four pairs of the stock header: `0xD0000088` = `0xA12B`, `0xD000008C` = `0x2495`, `0xD0000028` =
`0x8005` ([watchdog](clocks-power.md#watchdog)), `0xD00000AC` = `0x104`. They are written (*run*).

The image is copied by DMA, words, then started in ARM state at address 0 with the SDRAM there.

## Startup straps

The chip latches some pins when reset ends (data sheet, 6). `0xC0000000+0x140` holds them, and the
BootROM looks at bits `0x1D` (*read*):

| Bits set | What the BootROM does |
|---|---|
| 0 and 2 | Debug mode, `ICE Mode` |
| 3, not 4 | USB download |
| 3 and 4 | Another download mode, called ISP in our notes |

All were 0 at the camera's own start (*seen*, in the copy that the BootROM leaves at `0xF80001EC`).
Which pins they are is not known; probably among `IOA0` to `IOA7` (*inferred*).

**In the emulator**: the BootROM runs from its reset vector, its USB download mode too, with the
enumeration skipped. The straps read 0.

The BootROM's modes, commands and use of memory: [bootrom.md](../../bootrom.md).

**Sources.** BootROM: `0x39FC` (straps), `0x20C4` (pins of the flash), `0x1CEE` (register pairs),
`0x2610` (copy).
