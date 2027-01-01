# Start: BootROM and image header

The BootROM is 32 KiB, names itself `GP15F$iROM_V0.0.1`, and prints messages on the
[serial port](uart.md) (*read*).

## Order

1. Latch the supply on: set bit 0 of
   [`R_SYSTEM_POWER_CTRL0`](clocks-power.md#switching-off-and-on-again) (`0xD0000064`); the power
   button may then be released. Read the startup straps (below).
2. Initialise the clock and the SDRAM.
3. Look for an image header in the flash: ten times through its read-only window at `0xB0000000`,
   then over [SPI0](spi-flash.md#spi0), on three pin assignments. If there is one, load the image
   and jump to it.
4. Otherwise enter the USB download mode, `1b3f:8006` (*seen*, with the flash's data output shorted
   to ground at power-up). It reads memory and flash over USB at full speed:
   [dumps](../../../dumps/README.md). Until the host resets the bus, it retries the flash
   periodically.

*Read*, but for what is marked; steps 1 to 3 also *run*.

## Image header

At offset 0 of the flash. The values are the stock firmware's.

| Offset | Value | Meaning |
|---|---|---|
| 0x0 | `SPII` | Signature |
| 0x4 | `0x30000200` | Source of the image: flash offset `0x200` |
| 0x8 | `0x20000000` | Destination of the image in memory |
| 0xC | 0 | Entry point of the image |
| 0x10 | `0xB5400` | Size of the image in bytes |
| 0x14 | `SRIy` | Check word: word 1 (offset 0x4) XOR `SPII`. The BootROM verifies it |
| 0x18 | `0x10` | One byte; this path of the BootROM does not read it |
| 0x19 | 5 | One byte: number of pairs at offset 0x20 |
| 0x1A | 0 | One byte that selects where to jump. 0: to the entry point, with the SDRAM mapped at 0 by then ([how is not known](memory-map.md)). Any other value: to the destination |
| 0x1B | 1 | One byte. 1: the BootROM initialises the RAM |
| 0x1C | 1 | One byte: type of the RAM. 0: SDRAM. 1: DDR |
| 0x1D | 0 | One byte: selects the value of `0xD0200310` during the RAM's initialisation. 1: the BootROM writes 1. Any other value: it writes 3 |
| 0x1E | 1 | One byte. 1: the BootROM sets bits 3:0 of `0xD00000AC` |
| 0x20 | pairs | Pairs of two words: an address and the value to write there, or a command and its argument |

All *read*. The pairs are processed in order, after the RAM's initialisation and before the copy.
The stock header's five:

| Address or command | Value | Effect |
|---|---|---|
| `0xD0667802` | 5 | Command: wait 5 ms |
| `0xD0000088` | `0xA12B` | [Unlock key](clocks-power.md#watchdog) |
| `0xD000008C` | `0x2495` | The same |
| `0xD0000028` | `0x8005` | [Watchdog](clocks-power.md#watchdog) enabled |
| `0xD00000AC` | `0x104` | Unknown |

Commands (*read*; the names are the BootROM's own messages). Any other address is written, but for 0
and `0xFFFFFFFF`, which do nothing:

| Command | Effect |
|---|---|
| `0xD0667801` | `delay:%d Loop`: delay, in loop iterations |
| `0xD0667802` | `delay:%d ms`: delay, in milliseconds, by a timer |
| `0xD0667803` | `PC JUMP`: jump to the address given |
| `0xD0667806` | `BL FUNCTION`: call a function |
| `0xD0667807` | End of the list |
| `0xD0667808` | `IO TRIGGLE SERVICE`: prints this and does nothing else |
| `0xD066780A` | `Arm:%d(MHz)`: set the CPU clock, then initialise the DDR |
| `0xD066780B`, `0xD066780C` | Prints memory. The argument is the number of words; the address follows |
| `0xD0667811` | `XCK GEN RST %d ms` |
| `0xD0667812` | `MCLK = %d`: the clock that the BootROM assumes for its serial port |
| `0xD0667813` | `SYS_PLL SET`: set the CPU clock |
| `0xD0667814`, `0xD0667815` | `DDR_INIT`, `DDRSDRAM_INIT` |
| `0xD0667816` | `DDR_Calibration` |
| `0xD0667817` | `32K Auto Switch` |
| `0xD0667818` | `sdram timming set` |

The image is copied by DMA, words, then started in ARM state at the entry point, with the SDRAM at
0. A destination of `0x20300000` with the entry point `0x300000` works too (*run*).

## Startup straps

The chip latches some pins when reset is released (datasheet, 6). `R_SYSMONI_CTRL` (`0xC0000140`)
holds them, and the BootROM tests its bits `0x1D` (*read*):

| Bits set | What the BootROM does |
|---|---|
| 0 and 2 | Enters debug mode, `ICE Mode` |
| 3, not 4 | Enters the USB download mode |
| 3 and 4 | Enters another download mode, called ISP in the research notes |

All were 0 at the camera's normal boot (*seen*, in the copy that the BootROM leaves at
`0xF80001EC`). Which pins they are is not known; probably among `IOA0` to `IOA7` (*inferred*).

## Another program in the flash

**The BootROM can load a program at an address other than the stock firmware's** (*seen*): with
`0x20300000` as the destination and `0x300000` as the entry point in the [header](#image-header), it
loaded a program of 4 KiB from the end of the flash and started it. That program started the stock
firmware from its original place in the flash.

What the BootROM leaves uninitialised, and the stock firmware initialises (*seen*, each by a boot
that failed without it):

- [bits 6 and 7 of `0xD0000074`](clocks-power.md#register-0x74-the-screen), or the screen is blank;
- [the buttons' input](../camera/buttons.md), which needs time to settle.

## Download mode from a program

The mode is a function of the BootROM, `0xF00037E7` (Thumb), called with two arguments, `0x11` and a
second one. With 1, as for the strap, it stays in USB whatever the flash holds. With 0, as when no
header was found, it goes on looking for a header until the host has reset the bus, and starts what
it finds (*read*, *run*).

**It works on the camera** (*seen*, from a program that had used USB before; the mode stayed, and
the whole flash was read through it), with these steps before the call:

1. Disable interrupts and the watchdog, then make the register writes of the BootROM's start-up
   code: peripherals disabled.
2. Start the timer with the BootROM's function `0xF00024C1`; enable the serial port, or disable it
   if it does not accept bytes.
3. If the USB transceiver is on, disconnect from the bus. **If it is off, the controller must not be
   accessed.** A program that wrote to it then hung, and in a second run, with the watchdog enabled
   and an interrupt that would have ended a loop, the camera restarted (*seen*). So the CPU probably
   stalls on a bus access that never completes (*inferred*).
4. Switch the transceiver on, wait 20 ms, only then clear bit 2 of `rUDLC_SET1` (`0xD11003B4`), and
   reset the controller.
5. Disable the cache, and initialise the BootROM's variables and stacks again.

A program that only disabled interrupts, watchdog and cache, switched the transceiver and the timer
on, and made the call got nothing on USB (*seen*, twice); why is not known. The BootROM has three
polling loops without a timeout on the way (*read*): for the end of the controller's reset, for its
DMA FIFO to be empty, and for the serial port's transmitter to accept a byte, at each character that
it prints. The variables were not the cause: after a cold boot the on-chip RAM still held the
BootROM's initial values (*seen*).

The BootROM's delay function assumes a timer clock four times slower than it is at 144 MHz: 20 s
measured with its rate were 5 s (*seen*).

The SDRAM may stay mapped at address 0 (*seen*).

The BootROM's modes, commands and use of memory: [bootrom.md](../../notes/bootrom.md).

**Sources.** BootROM: `0x64` to `0xE8` (start-up code), `0x39C4` (supply), `0x39FC` (straps),
`0x20C4` (pins of the flash), `0x33D8` (header), `0x3390` (pairs), `0x19E2` (commands), `0x2502`
(delay), `0x2610` (copy), `0x3792` to `0x37E4`, `0x3A54`, `0x3A76` (download mode), `0x3166` (USB
reset), `0x3142` (USB DMA FIFO), `0x350` (serial port).
