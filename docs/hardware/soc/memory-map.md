# Memory map

## Memories

| Address | Size | What | Known |
|---|---|---|---|
| `0x00000000` | | At reset the BootROM; later the SDRAM, for the exception vectors | *read*; SDRAM at 0 *seen* |
| `0x20000000` | 8 MiB | SDRAM | *seen*; the size from the data sheet. In the cache, its lines are not those of address 0 (*seen*) |
| `0x30000000` | 8 MiB | Flash, read-only window, through the [cache](clocks-power.md#cache); used as the source address of the image | *seen*: four words equal to those at `0xB0000000` |
| `0xA0000000` | 8 MiB | Uncached alias of the SDRAM: same contents, without the [cache](clocks-power.md#cache) | *seen* |
| `0xB0000000` | 8 MiB | Flash, read-only window, without the cache, [227 cycles](clocks-power.md#cache) for a word in sequential reads | *seen*: the dump was read there |
| `0xC0000000`–`0xDFFFFFFF` | | Peripherals, below | *read* |
| `0xF0000000` | 32 KiB | BootROM | *seen* |
| `0xF7000000` | | [Cache tags](clocks-power.md#cache), one MiB apart for each of 4 ways | *seen* |
| `0xF8000000` | 4 KiB | On-chip RAM (data sheet: 4 KiB), uncached, 8 cycles for a read, 6 for an instruction fetch | *seen*, 4 KiB |
| `0xF8400000` | | Addresses of the exception handlers, from +0x0 to +0x14 | *read* |
| `0xF8500000` | 4 | Written as a delay during clock changes | *read* |
| `0xFF000000` | | Cache control | *read* |

What replaces the BootROM by the SDRAM at address 0 is not known.

## Peripherals

The names are the *Generalplus SDK*'s, but for `FUSES`, `IMAGECONV`, `CODEC0`, `CODEC1`, `USB`,
`MIC`, `CDSP` and `MIPI`, which are made up here.

| Base | Name | What | Page |
|---|---|---|---|
| `0xC0000000` | `GPIO` | GPIO, pin multiplexing, startup straps | [gpio](gpio.md) |
| `0xC0010000` | `SPIFC` | Flash controller | [spi-flash](spi-flash.md) |
| `0xC0020000` | `TIMER` | Eight timers | [timers](timers.md) |
| `0xC0030000` | `TIMEBASE` | Three periodic interrupts, *Generalplus SDK* | [timers](timers.md#time-bases) |
| `0xC0040000` | `RTC` | Real-time clock in hours, minutes, seconds | [clocks-power](clocks-power.md#real-time-clock) |
| `0xC0050000` | `EXT_RTC` | Indirect access to 8-bit registers that keep their value, and to the real-time clock that runs while the camera is off | [clocks-power](clocks-power.md#power-unit) |
| `0xC0070000` | `UART1` | Serial port | [uart](uart.md) |
| `0xC0090000` | `SPI0` | SPI, used by the BootROM for the flash | [spi-flash](spi-flash.md#spi0) |
| `0xC00A0000` | `SPI1` | Second SPI: the BootROM's number 1 (*read*) | |
| `0xC00B0000` | `I2C` | I2C master | [i2c](i2c.md) |
| `0xC00D0000` | `ADC` | Analogue-to-digital converter | [adc](adc.md) |
| `0xC00E0000` | `DAC` | Sound output | [audio](audio.md) |
| `0xC0150000` | `FUSES` | Words that the BootROM reads at +0x4, +0x8, +0xC; probably fuses (*inferred*). They read `0xD0804C`, `0x4C000002` and 0 (*seen*). The BootROM copies bits of the first two to registers 8, 9, `0x63` and `0x64` of the power unit when its registers 2, 4, 5 and 6 read 0, and bits of the second to `0xD000004C`: so they look like trimming values (*read*; role *inferred*). Which bits: 23:21 of +0x4 to bits 2:0 of register 9; then, if bit 20 of +0x4 is 1, bits 31:25 of +0x8 to bits 6:0 of register 8, bit 14 to bit 7 of `0x63`, bits 4:1, 9:8 and 13 to bits 3:0, 5:4 and 6 of `0x64`; if it is 0, bits 7:1, 15 and 14:8 of +0x4 in their place (*read*) | |
| `0xC0200000` | `MIC` | ADC of the microphone | [audio](audio.md#microphone) |
| `0xC0240000` | `IMAGECONV` | Rotation engine | [display](display.md#rotation-engine) |
| `0xC0250000` | `SDC1` | Second card controller | [sd](sd.md) |
| `0xC0260000` | `SDC0` | Card controller | [sd](sd.md) |
| `0xD0000000` | `SYSTEM` | Clocks, watchdog, power inputs | [clocks-power](clocks-power.md) |
| `0xD0100000` | `INT` | Interrupt controller | [interrupts](interrupts.md) |
| `0xD0200000` | `MEM` | SDRAM controller | [clocks-power](clocks-power.md#sdram) |
| `0xD0300000` | `DMA` | DMA controller | [dma](dma.md) |
| `0xD0700000`, `0xD0400000` | `CODEC0`, `CODEC1` | JPEG codec, two copies, numbered as in the stock firmware's driver (*read*). The *Generalplus SDK* has one, `JPG`, at `0xD0700000` | [jpeg](jpeg.md) |
| `0xD0500000` | `PPU` | TFT controller | [display](display.md) |
| `0xD0800000` | `CDSP` | Image processor; the *Generalplus SDK* has only a de-flicker filter there | [camera-input](camera-input.md) |
| `0xD0F00000` | `MIPI` | Input from the image sensor | [camera-input](camera-input.md) |
| `0xD1100000` | `USB` | USB device | [usb](usb.md) |
| `0xD1300000`, `0xD1400000` | `SCALER0`, `SCALER1` | Scaler, two copies (*read*). The *Generalplus SDK* has them at `0xD0600000` and `0xD1000000` | [scaler](scaler.md) |

Written or read by the stock firmware or the BootROM, role unknown: `0xC01B0000` (`P_CONV420` in the
*Generalplus SDK*) (*run*).

**Sources.** Stock firmware: `0x17C58` (exception handlers), `0x17DB8` (cache). BootROM: `0x3B4C`
(clock change), `0x359E` and `0x3880` to `0x39BE` (fuses).
