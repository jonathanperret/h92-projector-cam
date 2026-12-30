# Interrupts

`0xD0100000`: 64 IRQ lines, 1 to 64, and 4 FIQ lines. All *read*, and *run*; names from the
*Generalplus SDK*.

| Offset | Name | Meaning |
|---|---|---|
| 0x0, 0x4 | `R_INT_IRQFLAG`, `R_INT_FIQFLAG` | Not used by the stock firmware |
| 0x20 | `R_INT_KECON` | Three [external lines](#external-lines): bits 2:0 enable, 5:3 which edge, 8:6 flags (write 1 to clear) |
| 0x24 | | Eight inputs, an enable bit for each, 14 to 0, every other bit. Routines for it are in the stock firmware, which never calls them |
| 0x28 | `R_INT_IRQNUM` | Number of the IRQ to serve, 0 if none. **If several wait, the highest** (below) |
| 0x2C | `R_INT_FIQNUM` | The same for FIQ |
| 0x30 | `R_INT_IRQMASK` | Mask of IRQs 33 to 64: IRQ n is bit 64 − n; 1 = masked |
| 0x34 | `R_INT_FIQMASK` | Mask of the FIQs |
| 0x38 | `R_INT_GMASK` | Bit 0: everything masked |
| 0x54 | | Mask of IRQs 1 to 32: IRQ n is bit 32 − n. Not in the *Generalplus SDK* |

**To serve them**: read +0x28; call the handler of that line, which clears the peripheral's own
flag; read +0x28 again, until it is 0. Nothing is written to the controller.

**The highest number comes first** (*seen*): with `0x17`, `0x18` and `0x1C` waiting, +0x28 gave
`0x1C`, whatever the order in which they were raised, then the highest of those left. Reading it
twice gives the same number. Only these three were compared; that it holds for all lines is
*inferred*.

**Example:** [irqs](../examples.md#timers-source-b-width-time-bases-which-irq).

## Lines

| IRQ | Source |
|---|---|
| `0x11` | Real-time clock |
| `0x15`, `0x16`, `0x26` | External lines 2, 1, 0. Lines 0 and 1 are the two panels' refreshes ([below](#external-lines)) |
| `0x17`, `0x18`, `0x1C`, `0x32`, `0x29`, `0x2A`, `0x31`, `0x39` | Timers 7, 6, 5, 4, 3, 2, 1, 0 |
| `0x22`, `0x14`, `0x13` | [Time bases](timers.md#time-bases) A, B, C |
| `0x1F`, `0x20` | Scalers 1, 0 ([scaler](scaler.md)) |
| `0x23` | External real-time clock ([clocks-power](clocks-power.md#power-unit)) |
| `0x27` | Very probably a change on one of eight inputs, enabled in +0x24 (*inferred*): their routines are together, and the *Generalplus SDK*'s number for `VIC_KEY_CHANGE`, 7, plus `0x20`, as holds for ten other lines, gives this one. Which pins they are is not known |
| `0x28` | I2C ([i2c](i2c.md)) |
| `0x2C` | Image processor ([camera-input](camera-input.md)) |
| `0x2F` | ADC, automatic conversions |
| `0x30`, `0x1B` | MIPI input, and a second one ([camera-input](camera-input.md)) |
| `0x34`, `0x37` | JPEG codecs 1, 0 ([jpeg](jpeg.md)) |
| `0x38` | DMA, all channels |
| `0x3B` | Display: picture sent |
| `0x3D` | ADC, one conversion |
| `0x40` | Image converter |

## External lines

| Line | IRQ | Enable, edge, flag in `R_INT_KECON` | Follows |
|---|---|---|---|
| 0 | `0x26` | Bits 0, 3, 6 | `IOC12`, the screen's refresh |
| **1** | `0x16` | Bits 1, 4, 7 | **`IOC13`, the projector's refresh** |
| 2 | `0x15` | Bits 2, 5, 8 | Neither; its pin is not known |

*Seen*: with the edge bit of line 1 at 1, its flag came with each of 13 rises of `IOC13` and at no
other time; with the bit at 0, with each of 12 falls. So **1 = rise, 0 = fall**. The flags of line 0
came with the rises of `IOC12`, its edge bit being 1. Line 2 gave no flag in either case. Nothing
had to be chosen in the pin registers, and the projector may be off.

The flag is set with the interrupt masked in the controller too (*seen*), so a program can wait for
it in a loop. **Line 1 raises IRQ `0x16`** (*seen*): a routine for it was called once for each
of 13 rises of `IOC13`, with the pin still at 1, and line 0 went on beside it.

**Beside the stock firmware**, its routine for line 0 writes back the whole register, and so clears
the flags of the other lines too (*read*, `0x1B520`). To wait for the flag of line 1, mask IRQ
`0x26` meanwhile. When clearing a flag, write 0 to the two others.

For an interrupt, use that same routine, which serves all three lines: put its address in the
handler table for IRQ `0x16` (`0xBCA70`), and that of your routine, called for line 1, at `0xBCA10`.
Both are 0 beside the stock firmware (*seen*). It goes by the flags alone, so it may call yours for
a line that is switched off (*read*, *run*).

**Examples:** [lines](../examples.md#lines-the-external-interrupt-lines),
[handler](../examples.md#handler-an-interrupt-at-each-projector-refresh).

**In the emulator**: lines 0 and 1 follow `IOC12` and `IOC13`, each with the edge asked for, with
the interrupt masked too; line 2 never gets an edge. *Guesses*: the edge bit of line 0 works like
that of line 1, and a flag comes also while its line's enable bit is 0.

## Emulator and sources

**In the emulator**: modelled, but for FIQ, `0x1B`, `0x27`, `0x2F` and `0x30`. The highest number
wins, on all lines. That everything is masked at reset is a *guess*.

**Sources.** Stock firmware: `0x1C880`, `0x1C8FC`, `0x1CA78`, `0x1CB10`, `0x1B520` to `0x1B740`,
`0x16D98` (timers), `0x1300C` (ADC), `0x560E0` (codecs), `0x628C8` (scalers), `0x1430C` (`0x23`),
`0x1B920`, `0x139C8`, `0x14420`, `0x63E6C`.