# Start: BootROM and image header

The BootROM is 32 KiB, names itself `GP15F$iROM_V0.0.1`, and prints messages on the
[serial port](uart.md) (*read*).

## Order

1. Keep the supply on, by bit 0 of [`R_SYSTEM_POWER_CTRL0`](clocks-power.md#switching-off-and-on-again)
   (`0x39C4`): the power key may be let go. Then read the startup straps (below).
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
| 0x18 | `0x10` | One byte; not read by this path of the BootROM |
| 0x19 | 5 | One byte: number of pairs at 0x20 |
| 0x1A | 0 | One byte. 0: go to the start address, where the SDRAM is by then ([how is not known](memory-map.md)). Else: go to the destination |
| 0x1B | 1 | One byte. 1: set up the RAM |
| 0x1C | 1 | One byte, type of RAM: 0 SDRAM, 1 DDR |
| 0x1D | 0 | One byte: 1 writes 1 to `0xD0200310` during the RAM's set-up, any other value writes 3 |
| 0x1E | 1 | One byte: 1 sets bits 3:0 of `0xD00000AC` |
| 0x20 | pairs | Two words each: an address and the value to write there, or a command and its argument |

All *read*. The pairs are done in order, after the RAM's set-up and before the copy. The stock
header's five:

| Address or command | Value | Effect |
|---|---|---|
| `0xD0667802` | 5 | Command: wait 5 ms |
| `0xD0000088` | `0xA12B` | [Key](clocks-power.md#watchdog) |
| `0xD000008C` | `0x2495` | The same |
| `0xD0000028` | `0x8005` | [Watchdog](clocks-power.md#watchdog) on |
| `0xD00000AC` | `0x104` | Unknown |

Commands (*read*; the names are the BootROM's own messages). Any other address is written, but for 0
and `0xFFFFFFFF`, which do nothing:

| Command | Effect |
|---|---|
| `0xD0667801` | `delay:%d Loop`: wait, in turns of a loop |
| `0xD0667802` | `delay:%d ms`: wait, in milliseconds, by a timer |
| `0xD0667803` | `PC JUMP`: go to the address given |
| `0xD0667806` | `BL FUNCTION`: call a function |
| `0xD0667807` | End of the list |
| `0xD0667808` | `IO TRIGGLE SERVICE`: prints this and does nothing else |
| `0xD066780A` | `Arm:%d(MHz)`: set the CPU clock, then set up the DDR |
| `0xD066780B`, `0xD066780C` | Number of words, then print memory from the address given |
| `0xD0667811` | `XCK GEN RST %d ms` |
| `0xD0667812` | `MCLK = %d`: the clock that the BootROM takes for its serial port |
| `0xD0667813` | `SYS_PLL SET`: set the CPU clock |
| `0xD0667814`, `0xD0667815` | `DDR_INIT`, `DDRSDRAM_INIT` |
| `0xD0667816` | `DDR_Calibration` |
| `0xD0667817` | `32K Auto Switch` |
| `0xD0667818` | `sdram timming set` |

The image is copied by DMA, words, then started in ARM state at the start address, with the SDRAM at
0. A destination of `0x20300000` with the start address `0x300000` works too (*run*).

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

## A program of ours in the flash

**The BootROM starts a program at another place than the stock firmware's** (*seen*): with `0x20300000`
as the address to copy to and `0x300000` as the one to start at in the
[header](#image-header), it loaded our first stage of 4 KiB from the end of the flash and started it.
That one started the stock firmware from its old place, or our rescue program.

What the stock firmware sets up, and a program started by the BootROM has to do itself (*seen*, each
by a start that failed without it):

- [bits 6 and 7 of `0xD0000074`](clocks-power.md#register-0x74-the-screen), or the screen is blank;
- waiting for [the keys' input](../camera/keys.md) to come to rest.

## Download mode from a program

The mode is a function of the BootROM, `0xF00037E7` (Thumb), called with `0x11` and a second
number. With 1, as for the strap, it stays in USB whatever the flash holds. With 0, as when no
header was found, it goes on looking for a header until a computer has reset the bus, and starts
what it finds (*read*, `0x3792` to `0x37E4`, `0x3A54`, `0x3A76`; *run*).

**It works on the camera** (*seen*, from an app that had used USB before; the mode stayed, and the
whole flash was read through it), with these steps before the call:

1. Interrupts and watchdog off, then what the BootROM's start writes (`0x64` to `0xE8`): peripherals
   off.
2. The timer started by `0xF00024C1`; the serial port on, or off if it does not take bytes.
3. If the USB transceiver is on: off the bus. **If it is off, the controller must be left alone.** A
   program that wrote to it then stopped for good, and in a second run, with the watchdog on and an
   interrupt that would have ended a loop, the camera restarted (*seen*). So the processor probably
   waits for an answer that never comes (*inferred*).
4. The transceiver on, 20 ms of waiting, only then bit 2 of `rUDLC_SET1` cleared, and the
   controller reset.
5. Cache off, the BootROM's variables and stacks set up anew.

The code is the SDK's [bootrom.rs](../../../sdk/gpcv2247f/src/bootrom.rs). A program that did
nothing but switch interrupts, watchdog and cache off, the transceiver and the timer on, and call,
got nothing on USB (*seen*, twice); why is not known. The BootROM has three waits without a limit
on the way (*read*): for the end of the controller's reset (`0x3166`), for the queue of its DMA to
be empty (`0x3142`), and for room in the serial port, at each character that it prints (`0x350`).
The variables were not the cause: after a cold start the internal RAM still held the BootROM's
first values (*seen*).

The BootROM's delay (`0x2502`) takes the timer for four times slower than it is at 144 MHz: 20 s
measured with its rate were 5 s (*seen*).

The SDRAM may stay at address 0 (*seen*).

**In the emulator**: the BootROM runs from its reset vector, its USB download mode too, with the
enumeration skipped. The straps read 0.

The BootROM's modes, commands and use of memory: [bootrom.md](../../notes/bootrom.md).

**Sources.** BootROM: `0x39FC` (straps), `0x20C4` (pins of the flash), `0x33D8` (header), `0x3390`
(pairs), `0x19E2` (commands), `0x2502` (delay), `0x2610` (copy).
