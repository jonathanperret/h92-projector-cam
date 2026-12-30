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

Bits 13:9 are a divider for the flash (*read*). The stock firmware has 11 there. The BootROM writes
7, and 6 before it loads an image (*read*, `0x33F4`, `0x34F6`); a program that it starts finds
`0x8C1D`, with 144 MHz (*run*). To change the clock, the stock firmware waits until
`R_SYSTEM_POWER_STATE` (+0x3C) is not 0, before and after (*read*). It read 2 on the camera, with
the stock firmware running (*seen*).

**Example:** [clock](../examples.md#clock-how-fast-is-the-cpu),
[loop](../examples.md#loop-with-the-cache-and-without).

## Watchdog

| Register | Name | Meaning | Known |
|---|---|---|---|
| `0xD0000000+0x28` | `R_SYSTEM_WATCHDOG_CTRL` | Bits 2:0 period, bit 15 on. The flash header sets `0x8005` | *read*, *Generalplus SDK*; it reads `0x8005` with the stock firmware running: **the watchdog is on** (*seen*) |
| `0xD0000000+0x2C` | `R_SYSTEM_WATCHDOG_CLEAR` | Write `0xA005` to feed it | *read*, *Generalplus SDK* |

The stock firmware writes `0xA005` again and again (289 times in 400 million instructions, *run*).
It has a routine that sets the shortest period and the on bit, then loops for ever, as one does to
restart a chip (*read*). **A program that replaces the stock firmware must therefore feed the
watchdog or clear bit 15**. A comment in the *Generalplus SDK* gives 0.5 s for a period of 2; the
stock firmware uses 5, whose time is not known.

Beside the stock firmware, a program called over USB need not feed it while interrupts are on: a
more urgent task of that firmware does (`0x6531C`; *read*, *run*). 1 s without giving way does not
restart the camera (*seen*, [example](../examples.md#projector-lamp-and-fan)).

Both control registers are written after `+0x88` = `0xA12B` and `+0x8C` = `0x2495`, a key that
unlocks them: from the BootROM's USB mode the watchdog did not start without it, and did with it
(*seen*).

## SDRAM

`0xD0200000`. The BootROM sets the controller up (*read*, *run*). The registers
of the *Generalplus SDK*'s memory controller are not used, but the BootROM's own messages name some:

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
In the *Generalplus SDK* these set the priority of each user of the memory, `R_MEM_M2_BUS_PRIORITY`
at +0x80 to `R_MEM_M17_BUS_PRIORITY` at +0xBC.

## Real-time clock

`0xC0040000` (*read*, *Generalplus SDK*):

| Offset | Name | Meaning |
|---|---|---|
| 0x0, 0x4, 0x8 | `R_RTC_SEC`, `R_RTC_MIN`, `R_RTC_HOUR` | Seconds, minutes, hours (*seen*: 01:11:41, then 01:11:46 after 5.0 s) |
| 0x10, 0x14, 0x18 | `R_RTC_ALARM_SEC`, `_MIN`, `_HOUR` | Alarm (*Generalplus SDK*); no code of the stock firmware fills them (*read*) |
| 0x50 | `R_RTC_CTRL` | Bit 15 clock on (*seen*: at 0 the seconds stand still), 9 hours, minutes and seconds on, 10 alarm, 8 periodic interrupt (*Generalplus SDK*). With bit 9 at 0 the seconds go on all the same (*seen*). The stock firmware writes 0, then sets 15, then 9 |
| 0x54 | `R_RTC_INT_STATUS` | Interrupt flags, write 1 to clear: bits 1, 2, 3 = a new second, minute, hour. In the *Generalplus SDK* also 0 half a second, 4 day, 8 periodic, 10 alarm; the stock firmware has handlers for them, and never turns them on |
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
stop it. The BootROM keeps a signature there (*read*). The block is the *Generalplus SDK*'s external
real-time clock, with the same registers in the same order, but at `0xC0090000` there; its names are
in the driver, `drv_l1_rtc.h`. All *read*, but for what is marked:

| Offset | Name | Meaning |
|---|---|---|
| 0x0 | `R_EXT_RTC_CTRL` | The BootROM and the stock firmware set bit 0: clock of the block on (*Generalplus SDK*) |
| 0x4 | `R_EXT_RTC_ADDR` | Number of the register |
| 0x8 | `R_EXT_RTC_WR_DATA` | Value to write |
| 0xC | `R_EXT_RTC_REQ` | Command: set bit 0 to write, `0x2` to read |
| 0x10 | `R_EXT_RTC_READY` | Bit 0: done |
| 0x14 | `R_EXT_RTC_RD_DATA` | Value read |
| 0x2C | | The stock firmware writes `0x20`; depends on the CPU clock in the *Generalplus SDK* |

| Register | Name | Content |
|---|---|---|
| `0x00` | `R_EXTRTC_CTRL` | Bit 4: busy; the stock firmware waits for 0 after writing here and to `0x10`–`0x15`, `0x40`, `0x50`, `0x60`, `0x62`–`0x66` and `0x68`. It writes `0x15` at start: count up, clock on (*Generalplus SDK*) |
| `0x02` | `R_EXTRTC_RELIABLE` | The stock firmware writes `0x15` if it finds another value |
| `0x02`, `0x04`, `0x05`, `0x06` | | If all four are 0, the BootROM takes this for a first start and writes the signature `0xA5`, `0x12`, `0x34`, `0x56` |
| `0x03` | `R_EXTRTC_LVR` | Written by the stock firmware; the name suggests a low-voltage reset (*inferred*) |
| `0x08`, `0x09`, `0x63`–`0x66` | | On a first start the BootROM writes bits 6:0 of 8, bits 2:0 of 9, `0x63` and `0x64` from the [words at `0xC0150000`](memory-map.md#peripherals), and `0x2D` to `0x65`, `0xC7` to `0x66`. They read `0x26`, 6, 0, 1, `0x2D` and `0xFF` (*seen*): the first four are what this copy gives |
| `0x10`–`0x15` | `R_EXTRTC_LOAD_TIME0` to `5` | New value of the counter, lowest byte first. Read, they give the counter itself (*seen*) |
| `0x21`–`0x25` | `R_EXTRTC_ALARM0` to `4` | Alarm: bits 47:8 of the counter's value, lowest byte first. **It does not come at that very moment** (*seen*): set 0.25 s ahead, it came after 0.03, 0.09 and 0.11 s, and once not within 0.4 s. So fewer bits are probably compared (*inferred*). One set 2 s in the past did not come |
| `0x30`–`0x35` | `R_EXTRTC_TIME0` to `5` | The counter, 48 bits, 32768 a second, lowest byte first |
| `0x40` | `R_EXTRTC_INT_STATUS` | Bit 1 alarm; 0 second and 2 wake-up (*Generalplus SDK*). **Write 0 to clear bit 1; a 1 leaves it** (*seen*) |
| `0x50` | `R_EXTRTC_INT_ENABLE` | Same bits. With an alarm set, the stock firmware sets bit 2 too before it switches off; its start writes 0 |
| `0x60` | `R_EXTRTC_PWM_CTRL` | Written by the stock firmware; two PWM outputs in the *Generalplus SDK*, with periods and preloads at `0x62` to `0x69` |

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
(*Generalplus SDK*: `sys_ldo33_off`; the stock firmware's way off fits, *read*, `0x98634`). To
switch off, clear it. With a charger in, or the power key held, the chip goes on running
(*inferred*: the stock firmware provides for it): the program must then wait, or restart it with the
[watchdog](#watchdog).

An alarm of the power unit, enabled in its register `0x50`, may start the chip (a *guess*).
Tried with [wake](../examples.md#wake-an-alarm-left-on), nothing lit up at the alarm's time (*seen*),
which decides nothing: [open questions](../open-questions.md#chip). In passing: the stock firmware
switches itself off again after such a start ([how it switches off and
on](../../notes/firmware.md#switching-off-and-on)).

## Register 0x74: the screen

**Bits 6 and 7 of `0xD0000000+0x74` must be 1 for the screen** (*seen*): after a reset, a program that
sets up the panel and the display controller but not these bits has a lit, blank screen; with `0xC0`
there, the same program shows its pictures. The stock firmware sets both before its first picture
(*read*, `0x63F6C` and `0xDF68`), and leaves them on, so a program started after it never sees the
difference. What each does alone is not known. The register is not in the *Generalplus SDK*.

**In the emulator**: without both bits the pictures are blank (a *guess* for one bit alone).

## Power inputs

`R_SYSTEM_POWER_CTRL1`, `0xD0000000+0x68`, read only (*read*; roles of bits 0 and 1 from the
*Generalplus SDK*, two power keys; bit 2 *inferred*):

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
| `0x30000000`, the flash | Yes (*seen*) |
| `0xB0000000`, the flash | No; but the flash controller holds the [last 8 words](spi-flash.md#the-window) that it read, each 16 to 22 cycles when read again (*seen*) |
| Internal RAM | No: the 64th read of a word is as slow as the first (*seen*) |
| Registers | No: the counters below do not count them (*seen* for a timer's) |

Registers at `0xFF000000` (*read*, with the *Generalplus SDK*'s names and bits, which the stock
firmware's values fit):

| Offset | Name | Meaning |
|---|---|---|
| 0x0 | `R_CACHE_CTRL` | 0 cache on, 1 write buffer on, 2 [write back](#write-back-and-lockdown). It reads 3 with the stock firmware running (*seen*) |
| 0x4 | `R_CACHE_CFG` | 2 opens the tags at `0xF7000000`; 0 bursts, not with write back; 1 single accesses (*Generalplus SDK*) |
| 0x8 | `R_CACHE_INVALID_LINE` | Command on a line: 31 go, 11:4 line, 3:2 way, 1 write it back to memory (*drain* in the *Generalplus SDK*), 0 invalidate it |
| 0xC | `R_CACHE_LOCKDOWN` | 31 [keep the line](#write-back-and-lockdown) of the address in 29:4, 3:2 way. No code of the stock firmware calls the routine that does it, `0x17DB8` (*read*) |
| 0x10 | `R_CACHE_DRAIN_WRITE_BUFFER` | Write 1 to drain the write buffer |
| 0x14 | `R_CACHE_DRAIN_LINE` | *Generalplus SDK* only: as +0x8 with bit 1 |
| 0x18 | `R_CACHE_INVALID_BANK` | As +0x8, for a whole way |
| 0x1C, 0x20 | `R_CACHE_INVALID_RANGE_SEZE`, `_ADDR` | The same for a range of addresses (*Generalplus SDK*; spelt so): size, then bit 31, 29:4 address, 1 and 0 as in +0x8 |
| 0x40, 0x44 | `R_CACHE_ACCESS_COUNT`, `R_CACHE_HIT_COUNT` | Fetches, reads and writes through the cache, and those that hit (*seen*, below); names from the *Generalplus SDK* |

**Tags**, while bit 2 of +0x4 is 1: a word for each line at `0xF7000000` + way x `0x100000` + bits
11:4 of the address. Bits 17:0 are bits 29:12 of the address, 18 locked, 19 valid (*read*; the
*Generalplus SDK*'s chips, with half the cache, have one more bit of address and these two one place
higher). With one line in the set, way 0 read `0x807F8`, as expected (*seen*).

**The tag of an invalid way is neither 0 nor that of the line it held**: after an invalidation of
all four ways, the 1007 or 1008 lines still invalid all read `0x7FE`, the page of the program, with
bit 19 at 0. They did so for code in that page and for a copy of it that ran in page `0x7F8`
(*seen*, [tags](../examples.md#the-cache-more-of-it)). So it is not the page of the code that reads
the tag, and as a line can be in one way only, at most 256 of them could be what was there before.
The command that invalidated them was given from page `0x7FE` both times: it leaves in the tags the
page that the CPU runs in (*inferred*). So does the command on a range, +0x20 (*seen*, on one line);
that on a line, +0x8, was not tried. A program that reads the tags must look at bit 19 before the
address.

**Counters**: a loop of 16 turns, run from the cache, adds 88 to the accesses; with one more access
in each turn it adds (*seen*, [counters](../examples.md#the-cache-more-of-it)):

| Access | Accesses | Hits |
|---|---|---|
| Read that hits | 16 more | 16 more |
| Write that hits | 16 more | 16 more |
| Write that misses | 16 more | None |
| Read or write through `0xA0000000` | None | None |
| Read of a timer's register | None | None |

The 88 are 54 instructions, and the 2 more that an ARM7TDMI fetches after each of 17 branches taken
(*inferred*): each fetch counts, also of an instruction that is not carried out.

A loop of two instructions, 1000 turns, took 4014 cycles with the cache and 68948 through
`0xA0000000`, which bypasses it (*seen*). An ARM7TDMI makes 4 fetches a turn there, as it fetches
two instructions more after each branch taken. That is 1 cycle for a fetch from the cache, and 17
for one past it (*inferred*).

**What an access costs**, in CPU cycles at 144 MHz: 64 times the same one, less the empty loop
(*seen*, [cost](../examples.md#cost-of-an-access) and
[cost2, window, sram and flashcache](../examples.md#the-cache-more-of-it)).
The last column is what is beyond the time of the instruction on an ARM7TDMI with a memory that
answers in 1 cycle: 3 for a load, 2 for a store (*inferred*).

| Access | Cycles | Beyond |
|---|---|---|
| Read that hits | 3.0 | 0 |
| Read that misses, with its line fill | 20.6 | 17.6 |
| Read through `0xA0000000` | 19.3 to 19.5 | 16.4 |
| Write that hits, or that misses, 64 in a row | 2.0 | 0 |
| Write through `0xA0000000` | 8.0 | 6 |
| Read of the internal RAM | 8.0 | 5 |
| Write to the internal RAM | 7.0 | 5 |
| Fetch from the internal RAM | 6.0 | 5 |
| Read of a timer's register | 8.0 | 5 |
| Write to a timer's register | 6.0 | 4 |
| Read of `R_SYSTEM_PLLEN`, at `0xD000005C` | 7.0 | 4 |
| Read of `R_CACHE_CTRL` | 3.0 | 0 |
| Write to `R_CACHE_CFG` | 2.0 | 0 |
| Read of the flash through `0xB0000000`, 16 bytes further each time; other orders below | 607 to 619 | 610 |
| Read of a new line of the flash through `0x30000000`, 16 in a row; see below | 863 | 860 |
| Multiplication by `0x12345678` | 5.0 | 0 |

So a line fill, 16 bytes, costs hardly more than one word past the cache, and the internal RAM is
slower than the cache. The empty loop, three instructions, takes 5 cycles a turn, as on an ARM7TDMI.

For the fetch: 64 instructions and the return took 414 cycles in the internal RAM (430 to 434 the
first time) and 78 or 80 in the cache. That is 336 cycles more for 67 fetches, with the two after
the return.

**From the flash**, the cost depends on the order, as the [flash
controller](spi-flash.md#the-window) reads 8 words at a time, from the one that is asked for on
(*seen*, each twice the same, [readahead](../examples.md#readahead-the-flash-after-a-first-word) and
[readahead2](../examples.md#readahead2-how-far-and-how-far-apart), with the controller as the stock
firmware sets it):

| Reads through `0xB0000000`, 32 in a row | Cycles each |
|---|---|
| The same word | 22.1 |
| Consecutive words, upwards | 221.5 |
| Upwards, 8, 12, 16 bytes apart | 402.6, 537.6, 618.6 |
| Upwards, 20, 24, 28 bytes apart | 714.6, 810.6, 900.9 |
| Upwards, 32 bytes apart or more | 474.6 |
| Downwards, any distance from 4 bytes on | 474.6 |

These are without the loop's own 5 cycles; but the CPU can use the time that it waits, so a copy in
order takes 227 cycles a word, 1818 for 8 words, as long as the rest of its loop is short.

**Through the cache**, a line that it does not have:

- The first word comes after some 460 cycles, as past the cache, and the CPU goes on: **it gets its
  word before the line fill ends**, when that is the line's first word (*inferred*). A second read
  of the same line, whichever word, waits for the end, some 1046 cycles after the start of the
  first; so the same word read again at once costs 560 (*seen*).
- The controller goes on to the next line, whose first word is there 190 cycles later. After a wait
  of 750 cycles or more it costs 16 to 18 (*seen*).
- Lines in a row take some 1804 cycles for two, 902 each (*inferred*): 226 for a word, as past the
  cache. The 863 in the table above are those of 16 lines timed up to the first word of the last
  one: 8 x 1804 less three words of 192 is 13856, and 13870 were *seen*.

**For code that reads the flash** (*inferred* from these times): read in order, upwards, with the
cache or without. To take one word every 12 to 28 bytes, go downwards: 475 cycles each instead of up
to 901. Reading the words between as well is never faster than leaving them out.

**The write buffer**: n writes with nothing between them, each to another line, take, in cycles
beyond those of n = 0 (*seen*, two runs, [buffer](../examples.md#the-cache-more-of-it)):

| n | Through the cache | Through `0xA0000000` |
|---|---|---|
| 1 to 11 | 2 for each | 8 for each |
| 12 | 26, 24 | 96, 96 |
| 16 | 46, 44 | 128, 128 |
| 24 | 86, 82 | 192, 192 |
| 32 | 126, 130 | 256, 256 |
| 48 | 202, 212 | 392, 384 |
| 64 | 284, 294 | 522, 520 |

- The first 11 writes cost no more than the instruction. From the 12th on the buffer is full, and
  each costs what the memory takes to accept one: **about 5 cycles** (*inferred* from the slope).
- **It holds about 8 writes** (*inferred*): with one write drained in 5.1 cycles, 8 to 10 fit the
  times equally well, by how long the first takes to start, and 7 less well.
- A write through `0xA0000000` waits until it is done: it costs 8 cycles from the first one on.

So a program that writes less than once in 5 cycles never waits. Not known: whether writes to the
same line, or of bytes, are put together, and whether addresses far apart are drained more slowly.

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
- A read again, then E brought in by a fetch, then F read, on 8 sets
  ([single](../examples.md#the-cache-more-of-it)): when one word of E was fetched, F took its way;
  when two were, F took the next one. So **the line fill for one word fetched ahead is no use of the
  way either**, and the fetch of a second word, which hits, is one.

**One line fill does count**, or seems to (*inferred*): that for a branch to the last word of a
line, which also is the only word fetched there.
[invalidate](../examples.md#invalidate-see-what-dma-wrote) returns to such a word in two sets. Its
3728 stale words need these to be uses; without that they would be 3752. Whether it is the last word
that matters, or that the fetch is a branch's, is [open](../open-questions.md#chip).

The rules tried in the emulator with the same programs and with
[invalidate](../examples.md#invalidate-see-what-dma-wrote):

| Rule | replace, argument 2 | Stale words of 4096 | Of 1024 |
|---|---|---|---|
| **Camera** (*seen*) | 16 0 16 16 | 3728 | 996 |
| **The way after the last used one**; hits are uses, and the line fill of a branch to the last word of a line | The same | 3728 | 992 to 1024 |
| The same, but the line fill of every fetch is a use; against `single` | The same | 3728 | 992 to 1024 |
| The same, but no line fill is a use | The same | 3752 | 996 to 1024 |
| The same, but every line fill is a use | 16 0 0 16 | 3728 | 992 to 1024 |
| The way without a use for longest, or a tree that pairs ways 0 and 2; only if their order starts anew at an invalidation or a line fill of an invalid way | The same | 3728 | 1024 |
| The lowest way without a recent use | The same | 1384 to 2728 | 1024 |
| The way after the last used one of all sets | The same | 876 to 980 | 1012 to 1024 |

The range for 1024 words depends on what other code left in the cache before, which on the camera is
not known: 996 is within it, but not predicted.

So single reads of other addresses may not evict a line, as they all replace the same way
(*inferred*). Invalidate the line instead.

### Write back and lockdown

The stock firmware uses neither. Both were tried three times, with the same result, and nothing had
to be restarted (*seen*, [writeback and lock](../examples.md#the-cache-more-of-it)).

**Write back**, +0x0 = 7:

- A write that hits stays in the cache: the memory keeps the old value.
- Command bit 1 (*drain*) on its range writes it to the memory.
- Command bit 0 alone on its range invalidates it, and **what was written is lost**.
- **A write that misses goes to the memory**: there is no write-allocate in this mode either, so
  only lines that were read before gain by it. That no line comes in is *inferred*: the memory had
  the new value, and the tags were not read.
- To leave the mode: bit 1 on all four ways, drain the write buffer (+0x10 = 1), 3 in +0x0. It read
  back 3, and the data was right.

**Lockdown**: invalidate the line in the way, drain the write buffer, write `0x80000000` + address +
way x 4 to +0xC. The line is brought in, and its tag has bits 18 and 19 set (`0xC07F1`). It was
still there after ten other lines of its set had been read twice each. The command bit 0 on its
range, +0x20, unlocks and invalidates it: the four ways are filled again after that. The commands on
a line and on a way were not needed, so whether they unlock too is not known.

### Its use

**What the stock firmware does**: it starts with the cache off, invalidates all four ways and sets
+0x0 to 3 (`0x18158`). `0x17FEC` invalidates a range, `0x17F5C` writes one back to memory, which
does nothing without write back. It invalidates the destination before each DMA (`0x1A9AC`,
`0x1AC04`, `0x1AEAC`, `0x1B200`, `0x1B3D4`), the sectors read from the card (`0xF4FC`, `0xF530`,
`0xFB6C`) and the buffers of codec, scalers and sound (`0x9FE4`, `0xB688`, `0x32034`, `0x34510`,
`0x78270`, `0x7BFF4`, `0x7D2C8`, `0x7D2FC`, `0x7D550`) (*read*; which buffer is whose is
*inferred*). In the emulator it never reads stale data, and never reads through `0xA0000000`; with
its invalidate commands ignored, photos, videos and music fail (*run*).

**Code that a program writes**: what it writes at an address from 0 can be run from there at once,
as code and data share the cache (*data sheet*, *seen*). Code that DMA, USB or a write through
`0xA0000000` put there needs its lines invalidated first: the old code runs otherwise (*seen* for a
write through
`0xA0000000`).

**Example:** [loop](../examples.md#loop-with-the-cache-and-without),
[dma](../examples.md#dma-a-copy-and-the-cache),
[invalidate](../examples.md#invalidate-see-what-dma-wrote),
[cache](../examples.md#cache-how-it-works), [cost](../examples.md#cost-of-an-access),
[more of it](../examples.md#the-cache-more-of-it).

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
bits 1 and 2 of `0x50` are set (*guess*). The watchdog is modelled, its lock too, with a period that
doubles at each step from 0.5 s for 2 (a *guess* but for the 0.5 s).

The cache is modelled for its contents: DMA, codecs, scalers, microphone and USB write the memory
only, so what was *seen* around DMA happens there too, and `h92emu` lists at its end the
instructions that read stale data. Its line fills replace as described above, an invalidated way
keeps the page of the code that gave the command, and write back and lockdown do what was *seen*.
*Guesses*: the command on a line leaves the same in the tags as the others; that and the one on a
way take locked lines too; of several invalid ways the lowest is filled. The two counters and the
write buffer are not modelled.

The table's last column is added to the 2 cycles of the instruction: 17.6 for a line fill, 16.2 for
a read or a fetch through `0xA0000000`, 6 for a write there, 5 for each access to the internal RAM.
The window on the flash is not modelled as slow: a read costs nothing more, a line fill what one
from the SDRAM does. All peripherals below `0xD0000000` cost what the timer's register does, 5 for a
read and 4 for a write; those from there on 4 for both (*guesses*, but for the registers in the
table). So a load still takes 1 cycle too few, this multiplication 3 too few, and a branch 1 too
few. Without a write buffer, more than 11 writes in a row through the cache take less time than on
the camera.

**Sources.** Stock firmware: `0x987DC` (clock), `0x15DF4` (clock change), `0x15284` (flash divider),
`0x9853C`, `0x9855C`, `0x987C8` and `0x64AA0` (watchdog), `0x14320`, `0x13AD8` and `0x146EC`
(real-time clock), `0x13BF4`, `0x13E34`, `0x13C44`, `0x14278`, `0x14438`, `0x140B0` and `0x13F44`
(power unit), `0x64A44` to `0x64A78` (power inputs), `0x17D64` to `0x17F58` (cache). BootROM:
`0x24D4`, `0x3B4C`, `0x3C30`, `0x2672`, `0x26B8`.