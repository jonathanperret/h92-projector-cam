# Interrupts

`0xD0100000`: 64 IRQ lines, 1 to 64, and 4 FIQ lines. All *read*, and *run*; names from the
*Generalplus SDK*.

| Offset | Name | Meaning |
|---|---|---|
| 0x0, 0x4 | `R_INT_IRQFLAG`, `R_INT_FIQFLAG` | Not used by the stock firmware |
| 0x20 | `R_INT_KECON` | Control of the three [external lines](#external-lines). Bits 2:0: 1 enables the line, 0 disables it. Bits 5:3: active edge: 1 = rising, 0 = falling. Bits 8:6: flags; 1 = pending; write 1 to clear |
| 0x24 | | Interrupt enable of eight inputs, one bit for each, the even bits from 14 to 0: 1 enables the input, 0 disables it. The stock firmware has routines for it, and never calls them |
| 0x28 | `R_INT_IRQNUM` | Number of the pending IRQ to serve, or 0 if there is none. **If several are pending, the highest** (below) |
| 0x2C | `R_INT_FIQNUM` | Number of the pending FIQ to serve, or 0 if there is none |
| 0x30 | `R_INT_IRQMASK` | Mask of IRQs 33 to 64. Bit 64 − n: IRQ n; 1 masks it, 0 enables it |
| 0x34 | `R_INT_FIQMASK` | Mask of the FIQs, bits 3:0. The stock firmware sets all four at initialisation, as it does the IRQ masks, so 1 probably masks (*inferred*) |
| 0x38 | `R_INT_GMASK` | Global mask. Bit 0: 1 masks all interrupts, 0 lets them through. The stock firmware serves none while it is 1 |
| 0x54 | | Mask of IRQs 1 to 32. Bit 32 − n: IRQ n; 1 masks it, 0 enables it. Not in the *Generalplus SDK* |

**To serve interrupts:**

1. Read `R_INT_IRQNUM` (+0x28). If it is 0, return.
2. Call the handler of that line, which clears the peripheral's own flag. Nothing is written to the
   controller.
3. Repeat from step 1.

**The highest number has priority** (*seen*): with `0x17`, `0x18` and `0x1C` pending, `R_INT_IRQNUM`
gave `0x1C`, whatever the order in which they were raised, then the highest of those left. Reading
it does not acknowledge: a second read gives the same number. Only these three were compared; that
it holds for all lines is *inferred*.

**Example:** [irqs](../examples.md#timers-source-b-width-time-bases-which-irq).

## Lines

| IRQ | Source |
|---|---|
| `0x11` | Real-time clock |
| `0x15`, `0x16`, `0x26` | External lines 2, 1, 0. Lines 0 and 1 are the two panels' TE signals ([below](#external-lines)) |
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
| `0x3B` | Display: end of the frame transfer |
| `0x3D` | ADC, software-triggered conversion |
| `0x3E`, `0x3F` | Sound output, channels B and A: the channel's FIFO has reached its interrupt threshold ([audio](audio.md)) (*read*) |
| `0x40` | Rotation engine ([display](display.md#rotation-engine)) |

## External lines

| Line | IRQ | Enable, edge, flag in `R_INT_KECON` (+0x20) | Source |
|---|---|---|---|
| 0 | `0x26` | Bits 0, 3, 6 | `IOC12`, the screen's TE signal |
| **1** | `0x16` | Bits 1, 4, 7 | **`IOC13`, the projector's TE signal** |
| 2 | `0x15` | Bits 2, 5, 8 | Neither; its pin is not known |

*Seen*: with the edge bit of line 1 at 1, its flag came with each of 13 rising edges of `IOC13` and
at no other time; with the bit at 0, with each of 12 falling edges. So **1 = rising edge, 0 =
falling edge**. The flags of line 0 came with the rising edges of `IOC12`, its edge bit being 1.
Line 2 gave no flag in either case. No pin multiplexing was needed, and the projector may be off.

The flag is set with the interrupt masked in the controller too (*seen*), so it can be polled.
**Line 1 raises IRQ `0x16`** (*seen*): its handler was called once for each of 13 rising edges of
`IOC13`, with the pin still at 1, and line 0 kept working beside it.

**Beside the stock firmware**, its handler for line 0 writes back the whole of `R_INT_KECON`, and so
clears the flags of the other lines too (*read*). To poll the flag of line 1, mask IRQ `0x26`
meanwhile. When clearing a flag, write 0 to the two others.

For an interrupt, use that same handler, `0x1B520`, which serves all three lines: put its address in
the handler table for IRQ `0x16` (`0xBCA70`), and that of your callback for line 1 at `0xBCA10`.
Both are 0 beside the stock firmware (*seen*). It tests the flags alone, not the enable bits, so it
may call yours for a line that is disabled (*read*, *run*).

**Examples:** [lines](../examples.md#lines-the-external-interrupt-lines),
[handler](../examples.md#handler-an-interrupt-at-each-projector-refresh).

**Sources.** Stock firmware: `0x1C880`, `0x1C8FC`, `0x1CA78`, `0x1CB10`, `0x1B520` (external lines)
to `0x1B740`, `0x16D98` (timers), `0x1300C` (ADC), `0x560E0` (codecs), `0x628C8` (scalers),
`0x1430C` (`0x23`), `0x19340` (sound output), `0x1B920`, `0x139C8`, `0x14420`, `0x63E6C`.
