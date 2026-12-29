# Clocks, watchdog, SDRAM, real-time clock, power

## CPU clock

Register `0xD0000000+5C`. Both the BootROM and the firmware compute the clock from it (*read*):

    f = (18 MHz * n + 54 MHz) / 4        n = bits 5:0

| n | Clock |
|---|---|
| `0x1D` | 144 MHz, which the stock firmware uses (*run*: it writes `0x171D`) |
| 2 | 22.5 MHz, for a request of 48 MHz or less |

Bits 13:9 are a divider for the flash (*read*). To change the clock, the code waits until `+3C` is
not 0, before and after (*read*); the *SDK* calls that register `R_SYSTEM_POWER_STATE`.

## Watchdog

| Register | Meaning | Known |
|---|---|---|
| `0xD0000000+28` | Bits 2:0 period, bit 15 on. The flash header sets `8005` | *read*, *SDK* (`R_SYSTEM_WATCHDOG_CTRL`) |
| `0xD0000000+2C` | Write `A005` to feed it | *read*, *SDK* (`R_SYSTEM_WATCHDOG_CLEAR`) |

The firmware writes `A005` again and again (289 times in 400 million instructions, *run*). It has a
routine that sets the shortest period and the on bit, then loops for ever, as one does to restart a
chip (*read*). **A program that replaces the firmware must therefore feed the watchdog or clear bit
15**. A comment in the *SDK* gives 0.5 s for a period of 2; the stock firmware uses 5, whose time is
not known.

Both control registers are written after `+88` = `A12B` and `+8C` = `2495`, probably a key that
unlocks them (*inferred*).

## SDRAM

`0xD0200000`: the BootROM sets the timings from +80 to +EC, then starts it with +304 = `81` and
waits until bit 0 falls; +380 bit 0 likewise (*read*). A program loaded over USB or from the flash
finds it running.

## Real-time clock

`0xC0040000` (*read*; the roles agree with the *SDK*, which also has an alarm at +10 to +18):

| Offset | Meaning |
|---|---|
| 0, 4, 8 | Seconds, minutes, hours |
| 50 | Control; the firmware sets bits 15 and 9 |
| 58 | Which events interrupt; the firmware sets `E` |
| 5C | Busy. Bits 14, 13 and 15 are waited on after minutes, hours and seconds are written |

Interrupt line `0x11`. The date is not here: it comes from the power unit's 48-bit counter.

## Power unit

`0xC0050000` is a window on 8-bit registers which keep their value when the camera is off
(*inferred*: the BootROM keeps a signature there).

| Offset | Meaning |
|---|---|
| 4 | Number of the register |
| 8 | Value to write |
| C | Command: set bit 0 to write, `2` to read |
| 10 | Bit 0: done |
| 14 | Value read |

| Register | Content | Known |
|---|---|---|
| `0x02`, `0x04`, `0x05`, `0x06` | Signature `A5`, `12`, `34`, `56`; if absent, the BootROM takes this for a first start | *read* |
| `0x30`–`0x35` | Time, 48 bits, lowest byte first | *read* |
| `0x00`, `0x03`, `0x60` | Written by the firmware, role unknown | *read* |

## Power inputs

`0xD0000000+68`, read only (*read*; roles *inferred*):

| Bit | Meaning |
|---|---|
| 0 | Power button held |
| 1 | A second input, tested by the button code but absent from its table on this camera |
| 2 | Charger or USB present |

## Cache

`0xFF000000` controls it: +0 reads 3 with the firmware running (*seen*). Bits 0 and 1 of +0 are the
two enables, +4 bit 2 opens the tags at `0xF7000000`, +8 and +18 take commands on a line
(*read*). As DMA does not go through the cache, a program must write its lines back before a
transfer, or use the address `0xA0000000` (*inferred*).

**In the emulator**: the clock is modelled, with 2 cycles for each instruction (a *guess*); +3C
reads 1 (a *guess*); the power unit is a memory of zeros. The watchdog, the real-time clock and the
cache are not modelled: a program that forgets the first or the last works there and may fail on the
camera.

**Sources.** Firmware: `0x987DC` (clock), `0x15DF4` (clock change), `0x15284` (flash divider),
`0x9853C`, `0x9855C`, `0x987C8` and `0x64AA0` (watchdog), `0x14340` (real-time clock), `0x13BF4`,
`0x13E34` and `0x13C44` (power unit), `0x64A44` to `0x64A78` (power inputs), `0x17D64` to `0x17F58`
(cache). BootROM: `0x24D4`, `0x3B4C`, `0x3C30`, `0x2672`, `0x26B8`.
