# Clocks, watchdog, SDRAM, real-time clock, power

## CPU clock

`R_SYSTEM_PLLEN`, `0xD0000000+5C`. Both the BootROM and the firmware compute the clock from it
(*read*):

    f = (18 MHz * n + 54 MHz) / 4        n = bits 5:0

| n | Clock |
|---|---|
| `0x1D` | 144 MHz, which the stock firmware uses (*run*: it writes `0x171D`) |
| 2 | 22.5 MHz, for a request of 48 MHz or less |

Bits 13:9 are a divider for the flash (*read*). To change the clock, the code waits until
`R_SYSTEM_POWER_STATE` (+3C) is not 0, before and after (*read*).

## Watchdog

| Register | Name | Meaning | Known |
|---|---|---|---|
| `0xD0000000+28` | `R_SYSTEM_WATCHDOG_CTRL` | Bits 2:0 period, bit 15 on. The flash header sets `8005` | *read*, *SDK* |
| `0xD0000000+2C` | `R_SYSTEM_WATCHDOG_CLEAR` | Write `A005` to feed it | *read*, *SDK* |

The firmware writes `A005` again and again (289 times in 400 million instructions, *run*). It has a
routine that sets the shortest period and the on bit, then loops for ever, as one does to restart a
chip (*read*). **A program that replaces the firmware must therefore feed the watchdog or clear bit
15**. A comment in the *SDK* gives 0.5 s for a period of 2; the stock firmware uses 5, whose time is
not known.

Both control registers are written after `+88` = `A12B` and `+8C` = `2495`, probably a key that
unlocks them (*inferred*).

## SDRAM

`0xD0200000`. The BootROM sets the controller up (*read*, *run*). The registers
of the *SDK*'s memory controller are not used, but the BootROM's own messages name some:

| Offset | Name | Meaning |
|---|---|---|
| 300 | | 7:6 kind of memory: 0 SDRAM, 2 DDR |
| 304 | | The BootROM sets `81`, then waits until bit 0 is 0 |
| 308 | `R_DDR_SDREF` | Refresh; depends on the clock |
| 310 | | 2:0 size: 1 for 2 MiB, 3 for 8 MiB |
| 328, 32C | `R_DDR_SDTIME`, `R_DDR_SDTIME1` | Timings; depend on the clock |
| 380 | | Bit 0: calibration, 0 when done (*inferred* from the messages) |

The memory's supply is set in `R_SYSTEM_DDR_LDO`, `0xD0000000+AC`, also a name from the BootROM. A
program loaded over USB or from the flash finds the memory running.

The firmware writes a table of 28 words from +80 to +EC, leaving out the zeros (*read*). In the
*SDK* these set the priority of each user of the memory, `R_MEM_M2_BUS_PRIORITY` at +80 to
`R_MEM_M17_BUS_PRIORITY` at +BC.

## Real-time clock

`0xC0040000` (*read*, *SDK*):

| Offset | Name | Meaning |
|---|---|---|
| 0, 4, 8 | `R_RTC_SEC`, `R_RTC_MIN`, `R_RTC_HOUR` | Seconds, minutes, hours |
| 10, 14, 18 | `R_RTC_ALARM_SEC`, `_MIN`, `_HOUR` | Alarm (*SDK*) |
| 50 | `R_RTC_CTRL` | Control; the firmware sets bits 15 and 9 |
| 54 | `R_RTC_INT_STATUS` | Interrupt flags (*SDK*) |
| 58 | `R_RTC_INT_CTRL` | Which events interrupt; the firmware sets `E` |
| 5C | `R_RTC_BUSY` | Bits 14, 13 and 15 are waited on after minutes, hours and seconds are written |

Interrupt line `0x11`. The date is not here: it comes from the power unit's 48-bit counter.

## Power unit

`0xC0050000` is a window on 8-bit registers which keep their value when the camera is off
(*inferred*: the BootROM keeps a signature there). The *SDK* has a like window, `R_RTC_IDPWR_CTRL`,
but at `0xC0090000` and with the registers in another order, so its names are not used here.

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

`R_SYSTEM_POWER_CTRL1`, `0xD0000000+68`, read only (*read*; roles of bits 0 and 1 from the *SDK*,
two power keys; bit 2 *inferred*):

| Bit | Meaning |
|---|---|
| 0 | Power button held |
| 1 | A second input, tested by the button code but absent from its table on this camera |
| 2 | Charger or USB present |

## Cache

`0xFF000000` (*read*, with the *SDK*'s names and bits, which the firmware's values fit):

| Offset | Name | Meaning |
|---|---|---|
| 0 | `R_CACHE_CTRL` | 0 cache on, 1 write buffer on, 2 write back. It reads 3 with the firmware running (*seen*) |
| 4 | `R_CACHE_CFG` | 2 opens the tags at `0xF7000000`; 0 bursts (*SDK*) |
| 8 | `R_CACHE_INVALID_LINE` | Command on a line: 31 go, 11:4 line, 3:2 way, 1 write it to memory, 0 forget it |
| C | `R_CACHE_LOCKDOWN` | 31 keep the line of the address in 29:4, 3:2 way |
| 10 | `R_CACHE_DRAIN_WRITE_BUFFER` | Write 1 to empty the write buffer |
| 18 | `R_CACHE_INVALID_BANK` | As +8, for a whole way |
| 1C, 20 | `R_CACHE_INVALID_RANGE_SEZE`, `_ADDR` | The same for a range of addresses (*SDK*; spelt so) |

As bit 2 of +0 is 0, the cache should pass every write on to memory (*inferred*). DMA does not go
through it. So a program must empty the write buffer before DMA reads memory, and forget the lines
that DMA has written, or use the address `0xA0000000` (*inferred*).

**In the emulator**: the clock is modelled, with 2 cycles for each instruction (a *guess*); +3C
reads 1 (a *guess*); the power unit is a memory of zeros. The watchdog, the real-time clock and the
cache are not modelled: a program that forgets the first or the last works there and may fail on the
camera.

**Sources.** Firmware: `0x987DC` (clock), `0x15DF4` (clock change), `0x15284` (flash divider),
`0x9853C`, `0x9855C`, `0x987C8` and `0x64AA0` (watchdog), `0x14340` (real-time clock), `0x13BF4`,
`0x13E34` and `0x13C44` (power unit), `0x64A44` to `0x64A78` (power inputs), `0x17D64` to `0x17F58`
(cache). BootROM: `0x24D4`, `0x3B4C`, `0x3C30`, `0x2672`, `0x26B8`.
