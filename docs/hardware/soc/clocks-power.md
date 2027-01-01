# Clocks, watchdog, SDRAM, real-time clock, power

## CPU clock

`R_SYSTEM_PLLEN` (`0xD000005C`) sets the CPU clock. Both the BootROM and the stock firmware compute
the clock from it (*read*):

    f = (18 MHz * n + 54 MHz) / 4        n = bits 5:0

| n | Clock |
|---|---|
| `0x1D` | 144 MHz, which the stock firmware uses (*seen*: the register reads `0x971D`, and the frequency agrees with three slower clocks) |
| 2 | 22.5 MHz, for a request of 48 MHz or less |

Bit 15 is set on the camera. It is writable: cleared for some microseconds, it read back as 0 and
nothing else changed (*seen*). All the code found that writes the register preserves the bit, and
none tests it (*read*): so it is probably 1 at reset (*inferred*); its role is not known. One of
these writes, of the flash's divider, is made at full speed with no precaution (*read*).

Bits 13:9 are the flash controller's clock divider (*read*). The stock firmware has 11 there. The
BootROM writes 7, and 6 before it loads an image (*read*); a program that it starts finds `0x8C1D`,
with 144 MHz (*run*). To change the clock, the stock firmware polls `R_SYSTEM_POWER_STATE`
(`0xD000003C`) until it is not 0, before and after (*read*). It read 2 on the camera, with the stock
firmware running (*seen*).

**Above 144 MHz**, the maximum of the datasheet, on one camera, set from a program in RAM with the
core voltage as it was (*seen*):

| n | Clock | Result |
|---|---|---|
| `0x1E`, `0x1F` | 148.5 and 153 MHz | No error in 0.1 s |
| `0x20` | 157.5 MHz | No error in 19 s, with interrupts, USB and the panel in use |
| `0x21` | 162 MHz | No error in 16 s of the same; but an undefined instruction exception in another run, within seconds, with the clock changed every 0.1 s. The cause is not known |
| `0x22` | 166.5 MHz | No error in 0.1 s |
| `0x23` | 171 MHz | The CPU stopped, and the watchdog restarted the chip |

Calculations in the cache and uncached reads of the SDRAM became faster in proportion, so the
SDRAM's clock follows the CPU's. The 32768 Hz source of the timers does not. 2000 changes between
144 MHz and 148.5 or 162 MHz caused no error. The effect on the flash and the memory card was not
tested.

**Example:** [clock](../examples.md#clock-how-fast-is-the-cpu),
[loop](../examples.md#loop-with-the-cache-and-without).

## Watchdog

| Register | Name | Meaning | Known |
|---|---|---|---|
| `0xD0000000+0x28` | `R_SYSTEM_WATCHDOG_CTRL` | Control of the watchdog. Bits 2:0: period. Bit 15: 1 enables it, 0 disables it. The flash header sets `0x8005` | *read*, *Generalplus SDK*; it reads `0x8005` with the stock firmware running: **the watchdog is enabled** (*seen*) |
| `0xD0000000+0x2C` | `R_SYSTEM_WATCHDOG_CLEAR` | Write `0xA005` to feed the watchdog | *read*, *Generalplus SDK* |

The stock firmware feeds it repeatedly (289 times in 400 million instructions, *run*). It has a
routine that sets the shortest period and the enable bit, then loops forever, as for a software
reset (*read*). **A program that replaces the stock firmware must therefore feed the watchdog or
clear bit 15**. A comment in the *Generalplus SDK* gives 0.5 s for a period of 2; the stock firmware
uses 5, whose timeout is not known.

Beside the stock firmware, a program called over USB need not feed it while interrupts are enabled:
a higher-priority task of that firmware does (*read*, *run*). 1 s without yielding does not restart
the camera (*seen*, [example](../examples.md#projector-lamp-and-fan)).

Both registers are written after `0xD0000088` = `0xA12B` and `0xD000008C` = `0x2495`, an unlock key:
from the BootROM's USB mode the watchdog did not start without it, and did with it (*seen*).

## SDRAM

`0xD0200000`. The BootROM initialises the controller (*read*, *run*). The registers of the
*Generalplus SDK*'s memory controller are not used, but the BootROM's own messages name some:

| Offset | Name | Meaning |
|---|---|---|
| 0x300 | | Bits 7:6: type of the memory. 0: SDRAM. 2: DDR |
| 0x304 | | The BootROM writes `0x81`, then polls bit 0 until it is 0 |
| 0x308 | `R_DDR_SDREF` | Refresh setting; its value depends on the clock |
| 0x310 | | Bits 2:0: size of the memory. 1: 2 MiB. 3: 8 MiB |
| 0x328, 0x32C | `R_DDR_SDTIME`, `R_DDR_SDTIME1` | Timing settings; their values depend on the clock |
| 0x380 | | Bit 0: calibration; it reads 0 when the calibration is done (*inferred* from the messages) |

The memory's supply is set in `R_SYSTEM_DDR_LDO` (`0xD00000AC`), also a name from the BootROM. A
program loaded over USB or from the flash finds the memory initialised.

The stock firmware writes a table of 28 words from +0x80 to +0xEC, leaving out the zeros (*read*).
In the *Generalplus SDK* these set the priority of each bus master, `R_MEM_M2_BUS_PRIORITY` at +0x80
to `R_MEM_M17_BUS_PRIORITY` at +0xBC.

## Real-time clock

`0xC0040000` (*read*, *Generalplus SDK*):

| Offset | Name | Meaning |
|---|---|---|
| 0x0, 0x4, 0x8 | `R_RTC_SEC`, `R_RTC_MIN`, `R_RTC_HOUR` | Current time: seconds, minutes, hours (*seen*: 01:11:41, then 01:11:46 after 5.0 s) |
| 0x10, 0x14, 0x18 | `R_RTC_ALARM_SEC`, `_MIN`, `_HOUR` | Time of the alarm: seconds, minutes, hours (*Generalplus SDK*). No code of the stock firmware writes them (*read*) |
| 0x50 | `R_RTC_CTRL` | Control of the clock. Bit 15: 1 enables it, 0 stops it (*seen*: at 0 the seconds stop). Bit 9: 1 enables the hours, minutes and seconds; at 0 the seconds go on all the same (*seen*). Bit 10: 1 enables the alarm. Bit 8: 1 enables the periodic interrupt (bits 8 to 10 *Generalplus SDK*). The stock firmware writes 0, then sets bit 15, then bit 9 |
| 0x54 | `R_RTC_INT_STATUS` | Interrupt flags; 1 = pending, write 1 to clear. Bit 1: a new second. Bit 2: a new minute. Bit 3: a new hour. In the *Generalplus SDK* also bit 0: half a second; bit 4: a new day; bit 8: periodic; bit 10: alarm. The stock firmware has handlers for these, and never enables them |
| 0x58 | `R_RTC_INT_CTRL` | Interrupt enable, at the bits of the flags in `R_RTC_INT_STATUS`: 1 in a bit enables its interrupt, 0 disables it. The stock firmware sets `0xE` |
| 0x5C | `R_RTC_BUSY` | Busy flags: 1 while a write to the time is in progress, 0 when it is done. Bit 14: write to the minutes. Bit 13: to the hours. Bit 15: to the seconds; it stays at 1 for less than 0.1 ms (*seen*) |

Interrupt line `0x11`. It holds the time of day only: at initialisation the stock firmware copies it
from the counter of the [power unit](#power-unit), then counts the days in RAM (*read*).

**Writing the seconds does not restart the current second** (*seen*): the next increment comes when
it would have without the write.

**Example:** [rtc](../examples.md#rtc-the-time-of-day),
[rtcbits](../examples.md#rtcbits-what-runs-the-real-time-clock).

## Power unit

`0xC0050000`, `EXT_RTC`, gives indirect access to 8-bit registers, among them a real-time clock that
runs while the camera is off. *Seen*: after the battery had been unplugged and put back, the stock
firmware's time counted from 0, within a minute of when the battery was put back, and a power-off in
between did not stop it. The BootROM keeps a signature there (*read*). The peripheral is the
*Generalplus SDK*'s external real-time clock, with the same registers in the same order, but at
`0xC0090000` there; its names are in the driver, `drv_l1_rtc.h`. All *read*, but for what is marked:

| Offset | Name | Meaning |
|---|---|---|
| 0x0 | `R_EXT_RTC_CTRL` | Control of the access. Bit 0: 1 enables the clock of the peripheral (*Generalplus SDK*); the BootROM and the stock firmware set it |
| 0x4 | `R_EXT_RTC_ADDR` | Index of the register to read or write |
| 0x8 | `R_EXT_RTC_WR_DATA` | Value to write to the register |
| 0xC | `R_EXT_RTC_REQ` | Starts an access. Bit 0: write 1 to write the register. Value `0x2`: read the register |
| 0x10 | `R_EXT_RTC_READY` | Status of the access. Bit 0: 1 when the access is complete |
| 0x14 | `R_EXT_RTC_RD_DATA` | Value read from the register |
| 0x2C | | Role unknown. The stock firmware writes `0x20`; in the *Generalplus SDK* the value depends on the CPU clock |

| Register | Name | Content |
|---|---|---|
| `0x00` | `R_EXTRTC_CTRL` | Control of the clock. Bit 4: 1 = busy; the stock firmware polls it until it is 0 after writing here and to `0x10`–`0x15`, `0x40`, `0x50`, `0x60`, `0x62`–`0x66` and `0x68`. It writes `0x15` at initialisation: count up, clock enabled (*Generalplus SDK*) |
| `0x02` | `R_EXTRTC_RELIABLE` | The stock firmware writes `0x15` if it finds another value |
| `0x02`, `0x04`, `0x05`, `0x06` | | If all four are 0, the BootROM takes this for a first power-up and writes the signature `0xA5`, `0x12`, `0x34`, `0x56` |
| `0x03` | `R_EXTRTC_LVR` | Written by the stock firmware; the name suggests a low-voltage reset (*inferred*) |
| `0x08`, `0x09`, `0x63`–`0x66` | | On a first power-up the BootROM writes bits 6:0 of 8, bits 2:0 of 9, `0x63` and `0x64` from the [words at `0xC0150000`](memory-map.md#peripherals), and `0x2D` to `0x65`, `0xC7` to `0x66`. They read `0x26`, 6, 0, 1, `0x2D` and `0xFF` (*seen*): the first four are what this copy gives |
| `0x10`–`0x15` | `R_EXTRTC_LOAD_TIME0` to `5` | Load value of the counter, least significant byte first. Read, they give the counter itself (*seen*) |
| `0x21`–`0x25` | `R_EXTRTC_ALARM0` to `4` | Alarm: bits 47:8 of the counter's value, least significant byte first. **It does not fire at exactly that time** (*seen*): set 0.25 s ahead, it fired after 0.03, 0.09 and 0.11 s, and once not within 0.4 s. So fewer bits are probably compared (*inferred*). One set 2 s in the past did not fire |
| `0x30`–`0x35` | `R_EXTRTC_TIME0` to `5` | The counter, 48 bits, 32768 Hz, least significant byte first |
| `0x40` | `R_EXTRTC_INT_STATUS` | Interrupt flags; 1 = pending. Bit 1: alarm. Bit 0: a new second. Bit 2: wake-up (bits 0 and 2 from the *Generalplus SDK*); it is 1, with bit 1, after a power-on by the alarm (*seen*). Bit 1 is set while the chip is off too (*seen*). **Write 0 to clear bit 1; a 1 leaves it** (*seen*) |
| `0x50` | `R_EXTRTC_INT_ENABLE` | Interrupt enable, at the bits of the flags in `R_EXTRTC_INT_STATUS`: 1 in a bit enables its interrupt, 0 disables it. **Bits 1 and 2 together let the alarm [power the chip on](#switching-off-and-on-again); bit 1 alone does not** (*seen*). With an alarm set, the stock firmware sets bit 2 too before power-off; its initialisation writes 0 |
| `0x60` | `R_EXTRTC_PWM_CTRL` | Written by the stock firmware; two PWM outputs in the *Generalplus SDK*, with periods and preloads at `0x62` to `0x69` |

Interrupt line `0x23`.

**To read a register** (*read*):

1. `R_EXT_RTC_ADDR` (+0x4) = its index; `R_EXT_RTC_REQ` (+0xC) = `0x2`.
2. Poll `R_EXT_RTC_READY` (+0x10) until bit 0 is 1.
3. Read the value from `R_EXT_RTC_RD_DATA` (+0x14).

**To write a register** (*read*):

1. `R_EXT_RTC_ADDR` = its index; `R_EXT_RTC_WR_DATA` (+0x8) = the value; set bit 0 of
   `R_EXT_RTC_REQ`.
2. Poll `R_EXT_RTC_READY` until bit 0 is 1.
3. For the registers listed above, poll `R_EXTRTC_CTRL` (`0x00`) until bit 4 is 0.

**The stock firmware's tasks share these registers**, with interrupts enabled during an access. They
take a semaphore, whose address is at `0xBC86C`, to read or set the counter, and task switching is
disabled while an alarm is set; the rest of the alarm code, the interrupt handler and the
initialisation do neither (*read*). Its timeout for `R_EXT_RTC_READY` is 100 ms. In disk mode, with
no button pressed, it does not access them (*run*).

An access takes some 5 µs, and `R_EXT_RTC_ADDR` reads back what was written (*seen*). After a press
on `Reset` and a restart, all the registers that were read were the same, and the counter had kept
running (*seen*).

**Example:** [extrtc](../examples.md#extrtc-the-power-units-registers),
[alarmflags](../examples.md#alarmflags-the-alarms-flag).

**The date.** The counter holds the time since the start of a year (*read*), which the stock
firmware keeps in its settings in the flash. The word at `0x1EC` of the flash holds their address,
`0x5C9000` in the dump (*read*):

| Offset | Content |
|---|---|
| 0x0 | `OJE`, then 0 |
| 0x4 | Days from 1 January 1970 to the first of that year: 20454 in the dump, for 2026 |
| 0x44 | Checksum: sum of the bytes 0x0 to 0x40, 32 bits (*read*; right in the dump) |

The stock firmware packs the days since then in 12 bits (*read*), so a date more than 4095 days
after the start of that year does not fit.

## Switching off, and on again

Bit 0 of `R_SYSTEM_POWER_CTRL0` (`0xD0000064`) enables the 3.3 V regulator that supplies the camera
(*Generalplus SDK*: `sys_ldo33_off`; the stock firmware's power-off agrees, *read*). To switch off,
clear it. With a charger connected, or the power button held, the chip keeps running (*inferred*:
the stock firmware provides for it): the program must then wait, or restart it with the
[watchdog](#watchdog).

**An alarm of the power unit powers the chip on if bits 1 and 2 of `R_EXTRTC_INT_ENABLE` (`0x50`)
are both 1** (*seen*, on the battery, 20 s after the power-off). A program in the flash ran 0.7 s after
the alarm's time, and found bits 1 and 2 of `R_EXTRTC_INT_STATUS` (`0x40`) set, and the alarm and
the enable bits as they had been written. With bit 1 alone the chip stayed off, though the alarm set
its flag (*seen*). Whether bit 2 is enough without bit 1 is [not known](../open-questions.md#chip).

The program that starts must keep the supply on, as after any power-on, and can tell the cause of
the start by these flags. The stock firmware clears them at its start and switches itself off again
([how it switches off and on](../../notes/firmware.md#switching-off-and-on)).

Connecting USB power powered the chip on too, with the power button not held (*seen*, once, with an
alarm's flag still set). Whether it does without that flag is
[not known](../open-questions.md#chip).

## Register 0x74: the screen

**Bits 6 and 7 of `0xD0000074` must be 1 for the screen** (*seen*): after a reset, initialising the
panel and the TFT controller but not these bits gives a blank screen with the backlight on; with
`0xC0` there, the frames are shown. The stock firmware sets both before its first frame (*read*),
and leaves them set. What each does alone is not known. The register is not in the *Generalplus
SDK*.

## Power inputs

`R_SYSTEM_POWER_CTRL1` (`0xD0000068`), read only (*read*; roles of bits 0 and 1 from the
*Generalplus SDK*, two power keys; bit 2 *inferred*):

| Bit | Meaning |
|---|---|
| 0 | Power button: 1 while it is held (*seen*) |
| 1 | Second power button input, tested by the button code as 1 = held, but absent from its table on this camera |
| 2 | Charger or USB: 1 when present, 0 when absent |
| 5 | Unknown |

It read `0x24`, bits 5 and 2, with USB plugged in and the button not held, and `0x25` with it held
(*seen*). A short press with USB plugged in does not switch the camera off (*seen*, in disk mode).

## Cache

A unified cache of 16 KiB (*datasheet*), 4-way set-associative, with 256 sets and lines of 16 bytes
(*read*: the commands take a way of 0 to 3 and bits 11:4 of the address, and the ranges are
multiples of 16 bytes). A line is identified by bits 29:4 of its address (*read*), so an address
from 0 and its alias from `0x20000000` are two different lines: a write to one, or invalidating it,
does not affect the other (*seen*).

| Address | Cached? |
|---|---|
| From 0, where the stock firmware runs and has its data | Yes (*seen*) |
| `0x20000000`, the same memory | Yes, in separate lines (*seen*); the stock firmware does not read there (*run*) |
| `0xA0000000`, the same memory | No (*seen*) |
| `0x30000000`, the flash | Yes (*seen*) |
| `0xB0000000`, the flash | No; but the flash controller holds the [last 8 words](spi-flash.md#the-window) that it read, each 16 to 22 cycles when read again (*seen*) |
| On-chip RAM | No: the 64th read of a word is as slow as the first (*seen*) |
| Registers | No: the counters below do not count them (*seen* for a timer's) |

Registers at `0xFF000000` (*read*, with the *Generalplus SDK*'s names and bits, which the stock
firmware's values fit):

| Offset | Name | Meaning |
|---|---|---|
| 0x0 | `R_CACHE_CTRL` | Control of the cache. Bit 0: 1 enables the cache, 0 disables it. Bit 1: 1 enables the write buffer. Bit 2: 1 selects [write-back mode](#write-back-and-lockdown), 0 write-through. It reads 3 with the stock firmware running (*seen*) |
| 0x4 | `R_CACHE_CFG` | Configuration. Bit 0: 1 enables bursts, not with write-back. Bit 1: 1 enables single accesses (both *Generalplus SDK*). Bit 2: 1 maps the tags at `0xF7000000` |
| 0x8 | `R_CACHE_INVALID_LINE` | Command on one line. Bit 0: 1 invalidates it. Bit 1: 1 writes it back to memory (*drain* in the *Generalplus SDK*). Bits 3:2: way. Bits 11:4: set. Bit 31: write 1 to start the command |
| 0xC | `R_CACHE_LOCKDOWN` | Fills a line and [locks it](#write-back-and-lockdown) in the cache. Bits 3:2: way. Bits 29:4: address. Bit 31: write 1 to start the command. No code of the stock firmware calls the routine that does it (*read*) |
| 0x10 | `R_CACHE_DRAIN_WRITE_BUFFER` | Write 1 to drain the write buffer |
| 0x14 | `R_CACHE_DRAIN_LINE` | Writes one line back to memory, as `R_CACHE_INVALID_LINE` does with bit 1 (*Generalplus SDK* only) |
| 0x18 | `R_CACHE_INVALID_BANK` | Command on a whole way, with the bits of `R_CACHE_INVALID_LINE` |
| 0x1C, 0x20 | `R_CACHE_INVALID_RANGE_SEZE`, `_ADDR` | Command on a range of addresses (*Generalplus SDK*; spelt so). +0x1C: size of the range. +0x20, written after it: bits 0 and 1 as in `R_CACHE_INVALID_LINE`; bits 29:4: address; bit 31: write 1 to start the command |
| 0x40, 0x44 | `R_CACHE_ACCESS_COUNT`, `R_CACHE_HIT_COUNT` | Number of fetches, reads and writes through the cache, and of those that hit (*seen*, below); names from the *Generalplus SDK* |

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
that on a line, +0x8, was not tried. So the address in a tag means something only if bit 19 is 1.

**Counters**: a loop of 16 iterations, run from the cache, adds 88 to the accesses; with one more
access in each iteration it adds (*seen*, [counters](../examples.md#the-cache-more-of-it)):

| Access | Accesses | Hits |
|---|---|---|
| Read that hits | 16 more | 16 more |
| Write that hits | 16 more | 16 more |
| Write that misses | 16 more | None |
| Read or write through `0xA0000000` | None | None |
| Read of a timer's register | None | None |

The 88 are 54 instructions, and the 2 more that an ARM7TDMI prefetches after each of 17 branches
taken (*inferred*): each fetch counts, also of an instruction that is not executed.

A loop of two instructions, 1000 iterations, took 4014 cycles with the cache and 68948 through
`0xA0000000`, which bypasses it (*seen*). An ARM7TDMI makes 4 fetches per iteration there, as it
prefetches two more instructions after each branch taken. That is 1 cycle for a cached fetch, and 17
for an uncached one (*inferred*).

**What an access costs**, in CPU cycles at 144 MHz: 64 times the same one, less the empty loop
(*seen*, [cost](../examples.md#cost-of-an-access) and [cost2, window, sram and
flashcache](../examples.md#the-cache-more-of-it)). The last column is the wait states: the cycles
beyond the time of the instruction on an ARM7TDMI with a memory that answers in 1 cycle, 3 for a
load, 2 for a store (*inferred*).

| Access | Cycles | Wait states |
|---|---|---|
| Read that hits | 3.0 | 0 |
| Read that misses, with its line fill | 20.6 | 17.6 |
| Read through `0xA0000000` | 19.3 to 19.5 | 16.4 |
| Write that hits, or that misses, 64 back to back | 2.0 | 0 |
| Write through `0xA0000000` | 8.0 | 6 |
| Read of the on-chip RAM | 8.0 | 5 |
| Write to the on-chip RAM | 7.0 | 5 |
| Fetch from the on-chip RAM | 6.0 | 5 |
| Read of a timer's register | 8.0 | 5 |
| Write to a timer's register | 6.0 | 4 |
| Read of `R_SYSTEM_PLLEN`, at `0xD000005C` | 7.0 | 4 |
| Read of `R_CACHE_CTRL` | 3.0 | 0 |
| Write to `R_CACHE_CFG` | 2.0 | 0 |
| Read of the flash through `0xB0000000`, with a stride of 16 bytes; other strides below | 607 to 619 | 610 |
| Read miss of the flash through `0x30000000`, 16 consecutive lines; see below | 863 | 860 |
| Multiplication by `0x12345678` | 5.0 | 0 |

So a line fill, 16 bytes, costs hardly more than one uncached word, and the on-chip RAM is slower
than the cache. The empty loop, three instructions, takes 5 cycles per iteration, as on an ARM7TDMI.

For the fetch: 64 instructions and the return took 414 cycles in the on-chip RAM (430 to 434 the
first time) and 78 or 80 in the cache. That is 336 cycles more for 67 fetches, with the two after
the return.

**From the flash**, the cost depends on the access pattern, as the [flash
controller](spi-flash.md#the-window) reads bursts of 8 words, starting with the requested one
(*seen*, each twice the same, [readahead](../examples.md#readahead-the-flash-after-a-first-word) and
[readahead2](../examples.md#readahead2-how-far-and-how-far-apart), with the controller as the stock
firmware sets it):

| 32 successive reads through `0xB0000000` | Cycles each |
|---|---|
| The same word | 22.1 |
| Sequential, ascending | 221.5 |
| Ascending, stride of 8, 12, 16 bytes | 402.6, 537.6, 618.6 |
| Ascending, stride of 20, 24, 28 bytes | 714.6, 810.6, 900.9 |
| Ascending, stride of 32 bytes or more | 474.6 |
| Descending, any stride from 4 bytes on | 474.6 |

These exclude the loop's own 5 cycles. A sequential copy takes 227 cycles per word, 1818 for 8
words, as long as the rest of its loop is short: the CPU runs it during the wait.

**Through the cache**, on a read miss:

- The first word comes after some 460 cycles, as uncached, and the CPU resumes: **it gets its word
  before the line fill ends**, when that is the line's first word (*inferred*). A second read of the
  same line, whichever word, stalls until the end, some 1046 cycles after the start of the first; so
  the same word read again at once costs 560 (*seen*).
- The flash controller goes on to the next line, whose first word arrives 190 cycles later. After a
  delay of 750 cycles or more it costs 16 to 18 (*seen*).
- Consecutive lines take some 1804 cycles for two, 902 each (*inferred*): 226 per word, as uncached.
  The 863 in the table above are those of 16 lines timed up to the first word of the last one: 8 x
  1804 less three words of 192 is 13856, and 13870 were *seen*.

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
- **It holds about 8 writes** (*inferred*): with one write drained in 5.1 cycles, a depth of 8 to 10
  fits the times equally well, depending on the latency of the first, and 7 less well.
- A write through `0xA0000000` stalls the CPU until it completes: it costs 8 cycles from the first
  one on.

So writes at less than one per 5 cycles never stall. Not known: whether writes to the same line, or
of bytes, are merged, and whether addresses far apart are drained more slowly.

**Coherency with DMA**, with `R_CACHE_CTRL` (+0x0) = 3 as the stock firmware leaves it:

- What the CPU writes reaches the memory without a command: 64 words were copied right by a DMA
  started just after the last write (*seen*). This agrees with bit 2 = 0, write-through.
- **What DMA writes is not seen through the cache** if it holds those addresses: its lines are then
  stale (*seen*). Read through `0xA0000000`, or invalidate the lines first, after draining the write
  buffer: `R_CACHE_DRAIN_WRITE_BUFFER` (+0x10) = 1. All three ways work (*seen*, for 256, 4096 and
  16384 bytes):

| To invalidate | Write | CPU cycles, at most |
|---|---|---|
| **A range of addresses**: the simplest | Its size in +0x1C, then `0x80000001` + address in +0x20 | 1024, whatever the size |
| Lines | For each line and each way: `0x80000001` + bits 11:4 of the address + way x 4 in +0x8 | 1280 for 256 bytes, 54016 for 16384 |
| Everything | `0x80000001` + way x 4 in +0x18, four times | 2560 |

So one range is the fastest at every size tried; larger ones were not.

The address is the cached one, from 0. While bit 2 of `R_CACHE_CTRL` is 0, invalidating loses no
data.

**A write that misses** does not allocate a line (no write-allocate). One that hits updates the line
and the memory. A write through `0xA0000000` updates the memory only, and the line is then stale
(*seen*).

**Replacement policy**: a line fill takes an invalid way if there is one (*seen*); otherwise **the
way after the one last used in the set** (*inferred*). *Seen* on 16 sets, with
[cache](../examples.md#cache-how-it-works) and
[replace](../examples.md#replace-which-way-a-line-fill-replaces), after reads of lines A, B, C, D:

- A read or written again, then E read: B is evicted, C and D stay. So a read or a write that hits
  is a use of the way.
- A read again, then E and F read: B is evicted, C and D stay. F took the way of E: **the line fill
  of a data read is no use of the way**, only a later hit is.
- Executing the last instruction of a line causes a fill of the next line: the CPU prefetches two
  instructions.
- A read again, then E filled by a fetch, then F read, on 8 sets
  ([single](../examples.md#the-cache-more-of-it)): when one word of E was fetched, F took its way;
  when two were, F took the next one. So **the line fill for one prefetched word is no use of the
  way either**, and the fetch of a second word, which hits, is one.

**One line fill does count**, or seems to (*inferred*): that for a branch to the last word of a
line, which also is the only word fetched there.
[invalidate](../examples.md#invalidate-see-what-dma-wrote) returns to such a word in two sets. Its
3728 stale words need these to be uses; without that they would be 3752. Whether it is the last word
that matters, or that the fetch is a branch's, is [open](../open-questions.md#chip).

So single reads of other addresses may not evict a line, as they all replace the same way
(*inferred*).

### Write back and lockdown

The stock firmware uses neither. Both were tried three times, with the same result, without a
restart (*seen*, [writeback and lock](../examples.md#the-cache-more-of-it)).

**Write-back mode**, `R_CACHE_CTRL` (+0x0) = 7:

- A write that hits updates the line only: the memory keeps the old value.
- The command bit 1 (*drain*) on its range, +0x20, writes it back to the memory.
- The command bit 0 alone on its range invalidates it, and **the written data is lost**.
- **A write that misses goes to the memory**: there is no write-allocate in this mode either, so
  only lines that were read before benefit from it. That no line is allocated is *inferred*: the
  memory had the new value, and the tags were not read.
- To leave the mode: write back all four ways (command bit 1), drain the write buffer (+0x10 = 1),
  then `R_CACHE_CTRL` = 3. It read back 3, and the data was right.

**Lockdown**: invalidate the line in the way, drain the write buffer, then `R_CACHE_LOCKDOWN` (+0xC)
= `0x80000000` + address + way x 4. The line is filled, and its tag has bits 18 and 19 set
(`0xC07F1`). It was still cached after ten other lines of its set had been read twice each. The
command bit 0 on its range, +0x20, unlocks and invalidates it: the four ways are filled again after
that. The commands on a line and on a way were not needed, so whether they unlock too is not known.

### Its use

**What the stock firmware does**: it starts with the cache disabled, invalidates all four ways and
sets `R_CACHE_CTRL` (+0x0) = 3. It has a routine that invalidates a range, and one that writes a
range back to memory, which has no effect in write-through mode. It invalidates the destination
before each DMA, the sectors read from the card and the buffers of codec, scalers and sound (*read*;
which buffer is whose is *inferred*). It never reads through `0xA0000000`; with its invalidate
commands ignored, photos, videos and music fail (*run*).

**Self-modifying and loaded code**: code that the CPU writes at an address from 0 can be executed
from there at once, as the cache is unified (*datasheet*, *seen*). Code that DMA, USB or a write
through `0xA0000000` put there needs its lines invalidated first: the stale code is executed
otherwise (*seen* for a write through `0xA0000000`).

**Example:** [loop](../examples.md#loop-with-the-cache-and-without),
[dma](../examples.md#dma-a-copy-and-the-cache),
[invalidate](../examples.md#invalidate-see-what-dma-wrote),
[cache](../examples.md#cache-how-it-works), [cost](../examples.md#cost-of-an-access),
[more of it](../examples.md#the-cache-more-of-it).

**Sources.** Stock firmware: `0x987DC` (clock), `0x15DF4` (clock change), `0x15284` (flash divider),
`0x6531C` (task that feeds the watchdog), `0x9853C`, `0x9855C`, `0x987C8` and `0x64AA0` (watchdog),
`0x14320`, `0x13AD8` and `0x146EC` (real-time clock), `0x13BF4`, `0x13E34`, `0x13C44`, `0x14278`,
`0x14438`, `0x140B0` and `0x13F44` (power unit; `0x13BF4` reads a register, `0x13E34` writes one),
`0x64620`, `0x6464C`, `0x64684` (alarm), `0x7ECC8`, `0x67770`, `0x36084` and `0x70EF8` (date:
counter, address of the settings, checksum, 12 bits), `0x98634` (power-off), `0x63F6C` and `0xDF68`
(register `0x74`), `0x64A44` to `0x64A78` (power inputs), `0x17D64` to `0x17F58` (cache), of which
`0x17DB8` (lockdown); `0x18158` (cache initialisation), `0x17FEC` (invalidate a range), `0x17F5C`
(write back a range); calls that invalidate: `0x1A9AC`, `0x1AC04`, `0x1AEAC`, `0x1B200`, `0x1B3D4`
(DMA), `0xF4FC`, `0xF530`, `0xFB6C` (card), `0x9FE4`, `0xB688`, `0x32034`, `0x34510`, `0x78270`,
`0x7BFF4`, `0x7D2C8`, `0x7D2FC`, `0x7D550` (codec, scalers, sound). BootROM: `0x24D4`, `0x3B4C`,
`0x3C30`, `0x2672`, `0x26B8`, `0x33F4` and `0x34F6` (flash divider).
