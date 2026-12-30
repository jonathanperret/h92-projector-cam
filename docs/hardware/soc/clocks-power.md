# Clocks, watchdog, SDRAM, real-time clock, power

## CPU clock

`R_SYSTEM_PLLEN`, `0xD0000000+0x5C`. Both the BootROM and the stock firmware compute the clock from
it (*read*):

    f = (18 MHz * n + 54 MHz) / 4        n = bits 5:0

| n | Clock |
|---|---|
| `0x1D` | 144 MHz, which the stock firmware uses (*seen*: the register reads `0x971D`, and the speed fits three slower clocks) |
| 2 | 22.5 MHz, for a request of 48 MHz or less |

Bit 15 is set on the camera. It can be written: at 0 for some microseconds, it read back as 0 and
nothing else changed (*seen*). All the code found that writes the register keeps the bit, and none
looks at it (*read*): so it is probably 1 at reset (*inferred*); its role is not known. One of these
writes, of the flash's divider, is made at full speed with no precaution (*read*, `0x15284`).

Bits 13:9 are a divider for the flash (*read*). To change the clock, the stock firmware waits until
`R_SYSTEM_POWER_STATE` (+0x3C) is not 0, before and after (*read*). It read 2 on the camera, with
the stock firmware running (*seen*).

**Example:** [clock](../examples.md#clock-how-fast-is-the-cpu),
[loop](../examples.md#loop-with-the-cache-and-without).

## Watchdog

| Register | Name | Meaning | Known |
|---|---|---|---|
| `0xD0000000+0x28` | `R_SYSTEM_WATCHDOG_CTRL` | Bits 2:0 period, bit 15 on. The flash header sets `0x8005` | *read*, *SDK*; it reads `0x8005` with the stock firmware running: **the watchdog is on** (*seen*) |
| `0xD0000000+0x2C` | `R_SYSTEM_WATCHDOG_CLEAR` | Write `0xA005` to feed it | *read*, *SDK* |

The stock firmware writes `0xA005` again and again (289 times in 400 million instructions, *run*).
It has a routine that sets the shortest period and the on bit, then loops for ever, as one does to
restart a chip (*read*). **A program that replaces the stock firmware must therefore feed the
watchdog or clear bit 15**. A comment in the *SDK* gives 0.5 s for a period of 2; the stock firmware
uses 5, whose time is not known.

Beside the stock firmware, a program called over USB need not feed it while interrupts are on: a
more urgent task of that firmware does (`0x6531C`; *read*, *run*). 1 s without giving way does not
restart the camera (*seen*, [example](../examples.md#projector-lamp-and-fan)).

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

The stock firmware writes a table of 28 words from +0x80 to +0xEC, leaving out the zeros (*read*).
In the *SDK* these set the priority of each user of the memory, `R_MEM_M2_BUS_PRIORITY` at +0x80 to
`R_MEM_M17_BUS_PRIORITY` at +0xBC.

## Real-time clock

`0xC0040000` (*read*, *SDK*):

| Offset | Name | Meaning |
|---|---|---|
| 0x0, 0x4, 0x8 | `R_RTC_SEC`, `R_RTC_MIN`, `R_RTC_HOUR` | Seconds, minutes, hours (*seen*: 01:11:41, then 01:11:46 after 5.0 s) |
| 0x10, 0x14, 0x18 | `R_RTC_ALARM_SEC`, `_MIN`, `_HOUR` | Alarm (*SDK*); no code of the stock firmware fills them (*read*) |
| 0x50 | `R_RTC_CTRL` | Bit 15 clock on (*seen*: at 0 the seconds stand still), 9 hours, minutes and seconds on, 10 alarm, 8 periodic interrupt (*SDK*). With bit 9 at 0 the seconds go on all the same (*seen*). The stock firmware writes 0, then sets 15, then 9 |
| 0x54 | `R_RTC_INT_STATUS` | Interrupt flags, write 1 to clear: bits 1, 2, 3 = a new second, minute, hour. In the *SDK* also 0 half a second, 4 day, 8 periodic, 10 alarm; the stock firmware has handlers for them, and never turns them on |
| 0x58 | `R_RTC_INT_CTRL` | Interrupt enable, same bits; the stock firmware sets `0xE` |
| 0x5C | `R_RTC_BUSY` | Bits 14, 13 and 15 are waited on, until 0, after minutes, hours and seconds are written. After the seconds, 15 is at 1 for less than 0.1 ms (*seen*) |

Interrupt line `0x11`. The time of day only: at start the stock firmware copies it from the counter
of the [power unit](#power-unit), then counts the days in RAM (*read*).

**Writing the seconds does not start a new one** (*seen*): the next change comes when it would have
come without the write.

**Example:** [rtc](../examples.md#rtc-the-time-of-day),
[rtcbits](../examples.md#rtcbits-what-runs-the-real-time-clock).

## Power unit

`0xC0050000`, `EXT_RTC`, is a window on 8-bit registers, among them a clock that goes on while the
camera is off. *Seen*: after the battery had been unplugged and put back, the stock firmware's time
counted from 0, within a minute of when the battery was put back, and a power-off in between did not
stop it. The BootROM keeps a signature there (*read*). The block is the *SDK*'s external real-time
clock, with the same registers in the same order, but at `0xC0090000` there; its names are in the
driver, `drv_l1_rtc.h`. All *read*, but for what is marked:

| Offset | Name | Meaning |
|---|---|---|
| 0x0 | `R_EXT_RTC_CTRL` | The BootROM and the stock firmware set bit 0: clock of the block on (*SDK*) |
| 0x4 | `R_EXT_RTC_ADDR` | Number of the register |
| 0x8 | `R_EXT_RTC_WR_DATA` | Value to write |
| 0xC | `R_EXT_RTC_REQ` | Command: set bit 0 to write, `0x2` to read |
| 0x10 | `R_EXT_RTC_READY` | Bit 0: done |
| 0x14 | `R_EXT_RTC_RD_DATA` | Value read |
| 0x2C | | The stock firmware writes `0x20`; depends on the CPU clock in the *SDK* |

| Register | Name | Content |
|---|---|---|
| `0x00` | `R_EXTRTC_CTRL` | Bit 4: busy; the stock firmware waits for 0 after writing here and to `0x10`–`0x15`, `0x40`, `0x50`, `0x60`, `0x62`–`0x66` and `0x68`. It writes `0x15` at start: count up, clock on (*SDK*) |
| `0x02` | `R_EXTRTC_RELIABLE` | The stock firmware writes `0x15` if it finds another value |
| `0x02`, `0x04`, `0x05`, `0x06` | | If all four are 0, the BootROM takes this for a first start and writes the signature `0xA5`, `0x12`, `0x34`, `0x56` |
| `0x03` | `R_EXTRTC_LVR` | Written by the stock firmware; the name suggests a low-voltage reset (*inferred*) |
| `0x08`, `0x09`, `0x63`–`0x66` | | On a first start the BootROM writes bits 6:0 of 8, bits 2:0 of 9, `0x63` and `0x64` from the [words at `0xC0150000`](memory-map.md#peripherals), and `0x2D` to `0x65`, `0xC7` to `0x66`. They read `0x26`, 6, 0, 1, `0x2D` and `0xFF` (*seen*): the first four are what this copy gives |
| `0x10`–`0x15` | `R_EXTRTC_LOAD_TIME0` to `5` | New value of the counter, lowest byte first. Read, they give the counter itself (*seen*) |
| `0x21`–`0x25` | `R_EXTRTC_ALARM0` to `4` | Alarm: bits 47:8 of the counter's value, lowest byte first. **It does not come at that very moment** (*seen*): set 0.25 s ahead, it came after 0.03, 0.09 and 0.11 s, and once not within 0.4 s. So fewer bits are probably compared (*inferred*). One set 2 s in the past did not come |
| `0x30`–`0x35` | `R_EXTRTC_TIME0` to `5` | The counter, 48 bits, 32768 a second, lowest byte first |
| `0x40` | `R_EXTRTC_INT_STATUS` | Bit 1 alarm; 0 second and 2 wake-up (*SDK*). **Write 0 to clear bit 1; a 1 leaves it** (*seen*) |
| `0x50` | `R_EXTRTC_INT_ENABLE` | Same bits. With an alarm set, the stock firmware sets bit 2 too before it switches off; its start writes 0 |
| `0x60` | `R_EXTRTC_PWM_CTRL` | Written by the stock firmware; two PWM outputs in the *SDK*, with periods and preloads at `0x62` to `0x69` |

Interrupt line `0x23`.

**To read a register** (*read*, `0x13BF4`): number in +0x4, `0x2` in +0xC, wait for bit 0 of +0x10,
take the value from +0x14. **To write one** (`0x13E34`): number in +0x4, value in +0x8, set bit 0 of
+0xC, wait for bit 0 of +0x10, then, for the registers named above, until bit 4 of `0x00` is 0.

**The stock firmware shares the window between its tasks**, with interrupts on during an access. Its
tasks take a semaphore, whose address is at `0xBC86C`, to read or set the counter, and task
changes are off while an alarm is set; the rest of the code of the alarm (`0x64620`, `0x6464C`,
`0x64684`), the handler of the interrupt and the start do neither (*read*). It
waits 100 ms at most for `R_EXT_RTC_READY`. In disk mode, with no key pressed, it does not use the
window (*run*).

An access takes some 5 µs, and `R_EXT_RTC_ADDR` reads back what was written (*seen*). After a press
on `Reset` and a restart, all the registers that were read were the same, and the counter had gone
on (*seen*).

**Example:** [extrtc](../examples.md#extrtc-the-power-units-registers),
[alarmflags](../examples.md#alarmflags-the-alarms-flag).

**The date.** The counter holds the time since the start of a year (*read*, `0x7ECC8`), which the
stock firmware keeps in its settings in the flash. The word at `0x1EC` of the flash says where they
are, `0x5C9000` in the dump (*read*, `0x67770`):

| Offset | Content |
|---|---|
| 0x0 | `OJE`, then 0 |
| 0x4 | Days from 1 January 1970 to the first of that year: 20454 in the dump, for 2026 |
| 0x44 | Sum of the bytes 0x0 to 0x40, 32 bits (*read*, `0x36084`; right in the dump) |

The stock firmware packs the days since then in 12 bits (*read*, `0x70EF8`), so a date more than
4095 days after the start of that year does not fit.

## Switching off, and on again

`R_SYSTEM_POWER_CTRL0`, `0xD0000000+0x64`: bit 0 is the 3.3 V regulator that supplies the camera
(*SDK*: `sys_ldo33_off`; the stock firmware's way off fits, *read*, `0x98634`). To switch off, clear
it. With a charger in, or the power key held, the chip goes on running (*inferred*: the stock
firmware provides for it): the program must then wait, or restart it with the [watchdog](#watchdog).

An alarm of the power unit, enabled in its register `0x50`, may start the chip (a *guess*).
Tried with [wake](../examples.md#wake-an-alarm-left-on), nothing lit up at the alarm's time (*seen*),
which decides nothing: [open questions](../open-questions.md#chip). In passing: the stock firmware
switches itself off again after such a start ([how it switches off and
on](../../notes/firmware.md#switching-off-and-on)).

## Power inputs

`R_SYSTEM_POWER_CTRL1`, `0xD0000000+0x68`, read only (*read*; roles of bits 0 and 1 from the *SDK*,
two power keys; bit 2 *inferred*):

| Bit | Meaning |
|---|---|
| 0 | Power button held (*seen*) |
| 1 | A second input, tested by the button code but absent from its table on this camera |
| 2 | Charger or USB present |
| 5 | Unknown |

It read `0x24`, bits 5 and 2, with USB plugged in and the button not held, and `0x25` with it held
(*seen*). A short press with USB plugged in does not switch the camera off (*seen*, in disk mode).

## Cache

16 KiB, for code and data together (*data sheet*): 4 ways of 256 lines of 16 bytes (*read*: the
commands take a way of 0 to 3 and bits 11:4 of the address, and the ranges are whole 16 bytes). A
line is known by bits 29:4 of its address (*read*), so an address from 0 and the same one from
`0x20000000` are two different lines: a write at one, or invalidating it, leaves the other as it was
(*seen*).

| Address | Cached? |
|---|---|
| From 0, where the stock firmware runs and has its data | Yes (*seen*) |
| `0x20000000`, the same memory | Yes, in lines of their own (*seen*); the stock firmware does not read there (*run*) |
| `0xA0000000`, the same memory | No (*seen*) |
| `0x30000000`, `0xB0000000`, the flash | *Guess*: yes, no, as bit 31 says for the SDRAM |
| Internal RAM | No: the 64th read of a word is as slow as the first (*seen*) |
| Registers | *Inferred*: no |

Registers at `0xFF000000` (*read*, with the *SDK*'s names and bits, which the stock firmware's
values fit):

| Offset | Name | Meaning |
|---|---|---|
| 0x0 | `R_CACHE_CTRL` | 0 cache on, 1 write buffer on, 2 write back. It reads 3 with the stock firmware running (*seen*) |
| 0x4 | `R_CACHE_CFG` | 2 opens the tags at `0xF7000000`; 0 bursts, not with write back; 1 single accesses (*SDK*) |
| 0x8 | `R_CACHE_INVALID_LINE` | Command on a line: 31 go, 11:4 line, 3:2 way, 1 write it back to memory (*drain* in the *SDK*), 0 invalidate it |
| 0xC | `R_CACHE_LOCKDOWN` | 31 keep the line of the address in 29:4, 3:2 way. No code of the stock firmware calls the routine that does it, `0x17DB8` (*read*) |
| 0x10 | `R_CACHE_DRAIN_WRITE_BUFFER` | Write 1 to drain the write buffer |
| 0x14 | `R_CACHE_DRAIN_LINE` | *SDK* only: as +0x8 with bit 1 |
| 0x18 | `R_CACHE_INVALID_BANK` | As +0x8, for a whole way |
| 0x1C, 0x20 | `R_CACHE_INVALID_RANGE_SEZE`, `_ADDR` | The same for a range of addresses (*SDK*; spelt so): size, then bit 31, 29:4 address, 1 and 0 as in +0x8 |
| 0x40, 0x44 | `R_CACHE_ACCESS_COUNT`, `R_CACHE_HIT_COUNT` | Fetches and reads through the cache, and those that hit (*inferred*, below); names from the *SDK* |

**Tags**, while bit 2 of +0x4 is 1: a word for each line at `0xF7000000` + way x `0x100000` + bits
11:4 of the address. Bits 17:0 are bits 29:12 of the address, 18 locked, 19 valid (*read*; the
*SDK*'s chips, with half the cache, have one more bit of address and these two one place higher).
With one line in the set, way 0 read `0x807F8`, as expected, and each of the three others `0x7FE`
(*seen*): the address bits of the program that asked, with bit 19 at 0. Why these is not known.

**Counters**: both went up by `0x61` = 97 in a loop of 16 reads that all hit (*seen*). This is 51
instructions, the 2 more that an ARM7TDMI fetches after each of 15 branches taken, and 16 reads
(*inferred*; whether a write counts is not known).

A loop of two instructions, 1000 turns, took 4014 cycles with the cache and 68948 through
`0xA0000000`, which bypasses it (*seen*). An ARM7TDMI makes 4 fetches a turn there, as it fetches
two instructions more after each branch taken. That is 1 cycle for a fetch from the cache, and 17
for one past it (*inferred*).

**What an access costs**, in CPU cycles at 144 MHz: 64 times the same one, less the empty loop
(*seen*, [cost](../examples.md#cost-of-an-access)). The last column is what is beyond the time of
the instruction on an ARM7TDMI with a memory that answers in 1 cycle: 3 for a load, 2 for a store
(*inferred*).

| Access | Cycles | Beyond |
|---|---|---|
| Read that hits | 3.0 | 0 |
| Read that misses, with its line fill | 20.6 | 17.6 |
| Read through `0xA0000000` | 19.3 to 19.5 | 16.4 |
| Write that hits, or that misses, 64 in a row | 2.0 | 0 |
| Write through `0xA0000000` | 8.0 | 6 |
| Read of the internal RAM | 8.0 | 5 |
| Read of a timer's register | 8.0 | 5 |
| Read of `R_CACHE_CTRL` | 3.0 | 0 |
| Multiplication by `0x12345678` | 5.0 | 0 |

So a line fill, 16 bytes, costs hardly more than one word past the cache, and the internal RAM is
slower than the cache. The empty loop, three instructions, takes 5 cycles a turn, as on an ARM7TDMI.

**Around DMA**, with +0x0 = 3 as the stock firmware leaves it:

- What the CPU writes reaches the memory without a command: 64 words were copied right by a DMA
  started just after the last write (*seen*). This fits bit 2 = 0, no write back.
- **What DMA writes is not seen through the cache** if it holds those addresses: its lines are then
  stale (*seen*). Read through `0xA0000000`, or invalidate the lines first, after draining the write
  buffer (+0x10 = 1).
  All three ways work (*seen*, for 256, 4096 and 16384 bytes):

| To invalidate | Write | CPU cycles, at most |
|---|---|---|
| **A range of addresses**: the simplest | Its size in +0x1C, then `0x80000001` + address in +0x20 | 1024, whatever the size |
| Lines | For each line and each way: `0x80000001` + bits 11:4 of the address + way x 4 in +0x8 | 1280 for 256 bytes, 54016 for 16384 |
| Everything | `0x80000001` + way x 4 in +0x18, four times | 2560 |

So one range is the best at every size tried; larger ones were not.

The address is the normal one, from 0. While bit 2 of +0x0 is 0, invalidating loses nothing.

**A write that misses** brings no line in (no write-allocate). One that hits changes the line and
the memory. A write through `0xA0000000` changes the memory only, and the line is then stale
(*seen*).

**Which line a line fill replaces**: an invalid way if there is one (*seen*); otherwise **the way
after the one last used in the set** (*inferred*). *Seen* on 16 sets, with
[cache](../examples.md#cache-how-it-works) and
[replace](../examples.md#replace-which-way-a-line-fill-replaces), after reads of lines A, B, C, D:

- A read or written again, then E read: B is gone, C and D stay. So a read or a write that hits is a
  use of the way.
- A read again, then E and F read: B is gone, C and D stay. F took the way of E: **the line
  fill of a data read is no use of the way**, only a later hit is.
- Running the last instruction of a line brings the next line in: the CPU fetches two instructions
  ahead.

**The line fill of a fetch is a use** (*inferred*): the rule above then gives what
[invalidate](../examples.md#invalidate-see-what-dma-wrote) found, and otherwise 24 words more, all in
two sets where the program fetches one instruction ahead of a line and no more. The rules tried in
the emulator with the same programs:

| Rule | replace, argument 2 | Stale words of 4096 | Of 1024 |
|---|---|---|---|
| **Camera** (*seen*) | 16 0 16 16 | 3728 | 996 |
| **The way after the last used one**; hits and the line fills of fetches are uses | The same | 3728 | 992 to 1024 |
| The same, but no line fill is a use | The same | 3752 | 996 to 1024 |
| The same, but every line fill is a use | 16 0 0 16 | 3728 | 992 to 1024 |
| The way without a use for longest, or a tree that pairs ways 0 and 2; only if their order starts anew at an invalidation or a line fill of an invalid way | The same | 3728 | 1024 |
| The lowest way without a recent use | The same | 1384 to 2728 | 1024 |
| The way after the last used one of all sets | The same | 876 to 980 | 1012 to 1024 |

The range for 1024 words depends on what other code left in the cache before, which on the camera is
not known: 996 is within it, but not predicted. A test of a single fetch is
[open](../open-questions.md#chip).

So single reads of other addresses may not evict a line, as they all replace the same way
(*inferred*). Invalidate the line instead.

**What the stock firmware does**: it starts with the cache off, invalidates all four ways and sets
+0x0 to 3 (`0x18158`). `0x17FEC` invalidates a range, `0x17F5C` writes one back to memory, which
does nothing without write back. It invalidates the destination before each DMA (`0x1A9AC`,
`0x1AC04`, `0x1AEAC`, `0x1B200`, `0x1B3D4`), the sectors read from the card (`0xF4FC`, `0xF530`,
`0xFB6C`) and the buffers of codec, scalers and sound (`0x9FE4`, `0xB688`, `0x32034`, `0x34510`,
`0x78270`, `0x7BFF4`, `0x7D2C8`, `0x7D2FC`, `0x7D550`) (*read*; which buffer is whose is
*inferred*). In the emulator it never reads stale data, and never reads through `0xA0000000`; with
its invalidate commands ignored, photos, videos and music fail (*run*).

**A program of ours**: what it writes at an address from 0 can be run from there at once, as code
and data share the cache (*data sheet*, *seen*). Code that DMA, USB or a write through `0xA0000000`
put there needs its lines invalidated first: the old code runs otherwise (*seen* for a write through
`0xA0000000`).

**Example:** [loop](../examples.md#loop-with-the-cache-and-without),
[dma](../examples.md#dma-a-copy-and-the-cache),
[invalidate](../examples.md#invalidate-see-what-dma-wrote),
[cache](../examples.md#cache-how-it-works), [cost](../examples.md#cost-of-an-access);
[for the open questions](../examples.md#the-cache-what-is-still-open), not yet run.

**In the emulator**: the clock is modelled, with 2 cycles for each instruction (a *guess*); +0x3C
reads 2 and bit 15 of +0x5C stays as written, 1 at reset (*inferred*). The real-time clock and the
power unit keep the time and raise their interrupts; the alarm of the first is not modelled, that of
the second is. *Guesses*: bit 15 of `R_RTC_CTRL` alone runs the real-time clock; both clocks change
second together; neither is ever busy; writing register `0x15` loads the counter, and reading `0x30`
holds the other five bytes; a 0 clears a bit of `0x40` and a 1 leaves it; an alarm already past does
not ring. **The alarm rings at the exact count, unlike the camera's**, whose rule is not known. The
other registers of the power unit are a memory, zeros without a battery, so four read otherwise than
on the camera (*seen*): `0x03` 0 for 2, `0x60` `0x0F` for `0x1F`, `0x66` `0xC7` for `0xFF`, `0x69` 0
for `0xC0`. They and the counter outlive a power-off. The camera goes off when bit 0 of +0x64 is
cleared and neither the power key nor a charger supplies it (*inferred*). An alarm switches it on if
bits 1 and 2 of `0x50` are set (*guess*). The watchdog is modelled, with a period that doubles at
each step from 0.5 s for 2 (a *guess* but for the 0.5 s).

The cache is modelled for its contents: DMA, codecs, scalers, microphone and USB write the memory
only, so what was *seen* around DMA happens there too, and `h92emu` lists at its end the
instructions that read stale data. Its line fills replace as described above. *Guesses*: of several
invalid ways the lowest is filled; with write back, a write that misses does a line fill; an
invalidate command takes locked lines too; the lockdown command does a line fill; the write buffer
is always empty. The two counters are not modelled, and the tag of an invalid line reads 0.

The table's last column is added to the 2 cycles of the instruction: 17.6 for a line fill, 16.2 for
a read or a fetch through `0xA0000000`, 6 for a write there, 5 for a read of the internal RAM or of
any peripheral (*inferred* from the timer's register). So a load still takes 1 cycle too few, this
multiplication 3 too few, and a branch 1 too few. Writes to registers and to the internal RAM, whose
cost is [open](../open-questions.md#chip), cost nothing more.

**Sources.** Stock firmware: `0x987DC` (clock), `0x15DF4` (clock change), `0x15284` (flash divider),
`0x9853C`, `0x9855C`, `0x987C8` and `0x64AA0` (watchdog), `0x14320`, `0x13AD8` and `0x146EC`
(real-time clock), `0x13BF4`, `0x13E34`, `0x13C44`, `0x14278`, `0x14438`, `0x140B0` and `0x13F44`
(power unit), `0x64A44` to `0x64A78` (power inputs), `0x17D64` to `0x17F58` (cache). BootROM:
`0x24D4`, `0x3B4C`, `0x3C30`, `0x2672`, `0x26B8`.