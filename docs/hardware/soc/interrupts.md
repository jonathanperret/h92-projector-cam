# Interrupts

`0xD0100000`: 64 IRQ lines, 1 to 64, and 4 FIQ lines. All *read*, and *run*; names from the *SDK*.

| Offset | Name | Meaning |
|---|---|---|
| 0x0, 0x4 | `R_INT_IRQFLAG`, `R_INT_FIQFLAG` | Not used by the stock firmware |
| 0x20 | `R_INT_KECON` | Three external lines: bits 2:0 enable, 5:3 which edge, 8:6 flags (write 1 to clear) |
| 0x28 | `R_INT_IRQNUM` | Number of the IRQ to serve, 0 if none |
| 0x2C | `R_INT_FIQNUM` | The same for FIQ |
| 0x30 | `R_INT_IRQMASK` | Mask of IRQs 33 to 64: IRQ n is bit 64 − n; 1 = masked |
| 0x34 | `R_INT_FIQMASK` | Mask of the FIQs |
| 0x38 | `R_INT_GMASK` | Bit 0: everything masked |
| 0x54 | | Mask of IRQs 1 to 32: IRQ n is bit 32 − n. Not in the *SDK* |

**To serve them**: read +0x28; call the handler of that line, which clears the peripheral's own
flag; read +0x28 again, until it is 0. Nothing is written to the controller.

## Lines

| IRQ | Source |
|---|---|
| `0x11` | Real-time clock |
| `0x15`, `0x16`, `0x26` | External lines 2, 1, 0. Line 0 is the panel's refresh, about 49 Hz ([display](display.md#timing)) |
| `0x17`, `0x18`, `0x1C`, `0x32`, `0x29`, `0x2A`, `0x31`, `0x39` | Timers 7, 6, 5, 4, 3, 2, 1, 0 |
| `0x1F`, `0x20` | Scalers 1, 0 ([scaler](scaler.md)) |
| `0x23` | External real-time clock ([clocks-power](clocks-power.md#power-unit)) |
| `0x27` | Set up by the pin code; source unknown |
| `0x28` | I2C ([i2c](i2c.md)) |
| `0x2C` | Image processor ([camera-input](camera-input.md)) |
| `0x2F` | ADC, automatic conversions |
| `0x30`, `0x1B` | MIPI input, and a second one ([camera-input](camera-input.md)) |
| `0x34`, `0x37` | JPEG codecs 1, 0 ([jpeg](jpeg.md)) |
| `0x38` | DMA, all channels |
| `0x3B` | Display: picture sent |
| `0x3D` | ADC, one conversion |
| `0x40` | Image converter |

**In the emulator**: modelled, but for FIQ, `0x1B`, `0x27`, `0x2F` and `0x30`. That the lowest
number wins, and that everything is masked at reset, are *guesses*.

**Sources.** Stock firmware: `0x1C880`, `0x1C8FC`, `0x1CA78`, `0x1CB10`, `0x1B520` to `0x1B740`,
`0x16D98` (timers), `0x1300C` (ADC), `0x560E0` (codecs), `0x628C8` (scalers), `0x1430C` (`0x23`),
`0x1B920`, `0x139C8`, `0x14420`, `0x63E6C`.