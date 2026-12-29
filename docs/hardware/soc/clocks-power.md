# Clocks, watchdog, SDRAM, real-time clock, power

## CPU clock

`R_SYSTEM_PLLEN`, `0xD0000000+0x5C`. Both the BootROM and the firmware compute the clock from it
(*read*):

    f = (18 MHz * n + 54 MHz) / 4        n = bits 5:0

| n | Clock |
|---|---|
| `0x1D` | 144 MHz, which the stock firmware uses (*seen*: the register reads `0x971D`, and the speed fits three slower clocks) |
| 2 | 22.5 MHz, for a request of 48 MHz or less |

Bit 15 is set on the camera, but not in what the firmware writes in the emulator, `0x171D`: its
meaning is not known.

Bits 13:9 are a divider for the flash (*read*). To change the clock, the code waits until
`R_SYSTEM_POWER_STATE` (+0x3C) is not 0, before and after (*read*). It read 2 on the camera, with
the firmware running (*seen*).

**Example:** [clock](../examples.md#clock-how-fast-is-the-cpu),
[loop](../examples.md#loop-with-the-cache-and-without).

## Watchdog

| Register | Name | Meaning | Known |
|---|---|---|---|
| `0xD0000000+0x28` | `R_SYSTEM_WATCHDOG_CTRL` | Bits 2:0 period, bit 15 on. The flash header sets `0x8005` | *read*, *SDK*; it reads `0x8005` with the firmware running: **the watchdog is on** (*seen*) |
| `0xD0000000+0x2C` | `R_SYSTEM_WATCHDOG_CLEAR` | Write `0xA005` to feed it | *read*, *SDK* |

The firmware writes `0xA005` again and again (289 times in 400 million instructions, *run*). It has
a routine that sets the shortest period and the on bit, then loops for ever, as one does to restart
a chip (*read*). **A program that replaces the firmware must therefore feed the watchdog or clear
bit 15**. A comment in the *SDK* gives 0.5 s for a period of 2; the stock firmware uses 5, whose
time is not known.

Both control registers are written after `+0x88` = `0xA12B` and `+0x8C` = `0x2495`, probably a key
that unlocks them (*inferred*).

## SDRAM

`0xD0200000`. The BootROM sets the controller up (*read*, *run*). The registers
of the *SDK*'s memory controller are not used, but the BootROM's own messages name some:

| Offset | Name | Meaning |
|---|---|---|
| 0x300 | | 7:6 kind of memory: 0 SDRAM, 2 DDR |
| 0x304 | | The BootROM sets `0x81`, then waits until bit 0 is 0 |
| 0x308 | `R_DDR_SDREF` | Refresh; depends on the clock |
| 0x310 | | 2:0 size: 1 for 2 MiB, 3 for 8 MiB |
| 0x328, 0x32C | `R_DDR_SDTIME`, `R_DDR_SDTIME1` | Timings; depend on the clock |
| 0x380 | | Bit 0: calibration, 0 when done (*inferred* from the messages) |

The memory's supply is set in `R_SYSTEM_DDR_LDO`, `0xD0000000+0xAC`, also a name from the BootROM. A
program loaded over USB or from the flash finds the memory running.

The firmware writes a table of 28 words from +0x80 to +0xEC, leaving out the zeros (*read*). In the
*SDK* these set the priority of each user of the memory, `R_MEM_M2_BUS_PRIORITY` at +0x80 to
`R_MEM_M17_BUS_PRIORITY` at +0xBC.

## Real-time clock

`0xC0040000` (*read*, *SDK*):

| Offset | Name | Meaning |
|---|---|---|
| 0x0, 0x4, 0x8 | `R_RTC_SEC`, `R_RTC_MIN`, `R_RTC_HOUR` | Seconds, minutes, hours (*seen*: 01:11:41, then 01:11:46 after 5.0 s) |
| 0x10, 0x14, 0x18 | `R_RTC_ALARM_SEC`, `_MIN`, `_HOUR` | Alarm (*SDK*) |
| 0x50 | `R_RTC_CTRL` | Control; the firmware sets bits 15 and 9 |
| 0x54 | `R_RTC_INT_STATUS` | Interrupt flags (*SDK*) |
| 0x58 | `R_RTC_INT_CTRL` | Which events interrupt; the firmware sets `0xE` |
| 0x5C | `R_RTC_BUSY` | Bits 14, 13 and 15 are waited on after minutes, hours and seconds are written |

Interrupt line `0x11`. The date is not here: it comes from the power unit's 48-bit counter.

**Example:** [rtc](../examples.md#rtc-the-time-of-day).

## Power unit

`0xC0050000` is a window on 8-bit registers which keep their value when the camera is off
(*inferred*: the BootROM keeps a signature there). The *SDK* has a like window, `R_RTC_IDPWR_CTRL`,
but at `0xC0090000` and with the registers in another order, so its names are not used here.

| Offset | Meaning |
|---|---|
| 0x4 | Number of the register |
| 0x8 | Value to write |
| 0xC | Command: set bit 0 to write, `0x2` to read |
| 0x10 | Bit 0: done |
| 0x14 | Value read |

| Register | Content | Known |
|---|---|---|
| `0x02`, `0x04`, `0x05`, `0x06` | Signature `0xA5`, `0x12`, `0x34`, `0x56`; if absent, the BootROM takes this for a first start | *read* |
| `0x30`–`0x35` | Time, 48 bits, lowest byte first | *read* |
| `0x00`, `0x03`, `0x60` | Written by the firmware, role unknown | *read* |

## Power inputs

`R_SYSTEM_POWER_CTRL1`, `0xD0000000+0x68`, read only (*read*; roles of bits 0 and 1 from the *SDK*,
two power keys; bit 2 *inferred*):

| Bit | Meaning |
|---|---|
| 0 | Power button held |
| 1 | A second input, tested by the button code but absent from its table on this camera |
| 2 | Charger or USB present |
| 5 | Unknown |

It read `0x24`, bits 5 and 2, with USB plugged in and the button not held (*seen*).

## Cache

`0xFF000000` (*read*, with the *SDK*'s names and bits, which the firmware's values fit):

| Offset | Name | Meaning |
|---|---|---|
| 0x0 | `R_CACHE_CTRL` | 0 cache on, 1 write buffer on, 2 write back. It reads 3 with the firmware running (*seen*) |
| 0x4 | `R_CACHE_CFG` | 2 opens the tags at `0xF7000000`; 0 bursts (*SDK*) |
| 0x8 | `R_CACHE_INVALID_LINE` | Command on a line: 31 go, 11:4 line, 3:2 way, 1 write it to memory, 0 forget it |
| 0xC | `R_CACHE_LOCKDOWN` | 31 keep the line of the address in 29:4, 3:2 way |
| 0x10 | `R_CACHE_DRAIN_WRITE_BUFFER` | Write 1 to empty the write buffer |
| 0x18 | `R_CACHE_INVALID_BANK` | As +0x8, for a whole way |
| 0x1C, 0x20 | `R_CACHE_INVALID_RANGE_SEZE`, `_ADDR` | The same for a range of addresses (*SDK*; spelt so) |

A loop of two instructions, 1000 turns, took 4014 cycles with the cache and 68948 through
`0xA0000000`, which bypasses it (*seen*).

**Around DMA**, with +0x0 = 3 as the firmware leaves it:

- What the CPU writes reaches the memory without a command (*seen*, with other memory accesses
  between the writes and the DMA). This fits bit 2 = 0, no write back. Whether the write buffer must
  be emptied when DMA starts at once is not known; doing it is the safe way (*inferred*).
- **What DMA writes is not seen through the cache** if the old contents were in it (*seen*). Read it
  through `0xA0000000`, which was *seen* to work, or forget the lines first (*inferred*).

**Example:** [loop](../examples.md#loop-with-the-cache-and-without),
[dma](../examples.md#dma-a-copy-and-the-cache).

**In the emulator**: the clock is modelled, with 2 cycles for each instruction (a *guess*); +0x3C
reads 2 and bit 15 of +0x5C stays as written; the power unit is a memory of zeros. The watchdog, the
real-time clock and the cache are not modelled: a program that forgets the first or the last works
there and may fail on the camera.

**Sources.** Firmware: `0x987DC` (clock), `0x15DF4` (clock change), `0x15284` (flash divider),
`0x9853C`, `0x9855C`, `0x987C8` and `0x64AA0` (watchdog), `0x14340` (real-time clock), `0x13BF4`,
`0x13E34` and `0x13C44` (power unit), `0x64A44` to `0x64A78` (power inputs), `0x17D64` to `0x17F58`
(cache). BootROM: `0x24D4`, `0x3B4C`, `0x3C30`, `0x2672`, `0x26B8`.
