# The chip at a glance

The Generalplus GPCV2247F is a system on a chip for video cameras, in a QFN64 package. *Seen* on the
board, marked `GPCV2247F -QVM31 MPGHE16.00 2623`.

| | Data sheet | What is known | Page |
|---|---|---|---|
| CPU | ARM7TDMI, up to 144 MHz; a floating-point co-processor according to the *data sheet* alone ([open question](../open-questions.md#chip)) | Runs ARM and Thumb code (*seen*: both, in the stock firmware and in test programs). The stock firmware sets 144 MHz (*seen*) | [clocks-power](clocks-power.md) |
| Cache | 16 KiB, code and data together | 4 ways of 4 KiB, lines of 16 bytes (*read*) | [clocks-power](clocks-power.md#cache) |
| RAM | 64 Mbit DDR SDRAM in the package | 8 MiB at 0 | [memory-map](memory-map.md) |
| On-chip RAM | 4 KiB | At `0xF8000000` | [memory-map](memory-map.md) |
| Boot | | BootROM, from the flash or USB | [boot](boot.md) |
| Pins | 38 | Registers known | [gpio](gpio.md) |
| Timers | Eight, 32 bits, with PWM | Eight; the count has 16 bits (*seen*); PWM not found | [timers](timers.md) |
| DMA | 4 channels | 4 used; the stock firmware has code for 8, but channel 4 does not run (*seen*) | [dma](dma.md) |
| ADC | 12 bits, 6 inputs, 100 thousand samples a second | One input used | [adc](adc.md) |
| Serial | 2 UART, 2 I2C, SPI | One UART, one I2C, two SPI | [uart](uart.md), [i2c](i2c.md) |
| Flash controller | SPI, 1, 2 or 4 bits | Known | [spi-flash](spi-flash.md) |
| Card | 2 SD/MMC controllers | One used | [sd](sd.md) |
| USB | 2.0 high-speed device, and host | Device *seen* at high speed | [usb](usb.md) |
| Display | TFT and STN controllers, two scalers | TFT controller, in part; scalers at `0xD1300000` and `0xD1400000` (*read*) | [display](display.md), [scaler](scaler.md) |
| Sound | 16-bit mono DAC; 16-bit ADC with microphone input | Both by DMA | [audio](audio.md) |
| Sensor input | CSI parallel, MIPI CSI one lane, image signal processor to 720p | MIPI input and image processor, in part | [camera-input](camera-input.md) |
| JPEG | Two codecs, 720p at 30 frames per second | Two copies of one block: `CODEC0` at `0xD0700000`, `CODEC1` at `0xD0400000` (*read*) | [jpeg](jpeg.md) |
| Rotation engine | 90, 180, 270 degrees, mirror, flip | The image converter: all of these work (*seen*) | [display](display.md#image-converter) |
| Real-time clock | With its own supply | Runs (*seen*); registers known in part | [clocks-power](clocks-power.md#real-time-clock) |
| Battery charger | Up to 200 mA | The board has another one | [board](../camera/board.md) |
