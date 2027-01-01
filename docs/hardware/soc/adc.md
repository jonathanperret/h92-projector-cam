# ADC

`0xC00D0000`: one 12-bit analogue-to-digital converter, six channels (datasheet). Channel 0 is the
pin `ADIN0`, channels 1 to 5 are `IOC0` to `IOC4`. The *Generalplus SDK* has this peripheral at
`0xC00C0000`, with the same offsets and bits (*read* here, meanings from the *Generalplus SDK*).

| Offset | Name | Meaning |
|---|---|---|
| 0x0 | `R_ADC_SETUP` | Control of the converter. Bit 15: 1 enables it, 0 disables it (`ADC_ADBEN`). Bits 6:4: channel of the automatic conversions (*Generalplus SDK*). Bits 10:8: role unknown. The stock firmware has routines for both fields |
| 0x4 | `R_ADC_MADC_CTRL` | Control of the software-triggered conversions. Bits 2:0: channel. Bits 4 and 5: error flags; 1 = error, write 1 to clear. Bit 6: write 1 to start a conversion. Bit 7: 1 when the result is ready. Bit 14: interrupt enable: 1 enables it, 0 disables it. Bit 15: interrupt flag; 1 = pending; write 1 to clear |
| 0x8 | `R_ADC_MADC_DATA` | Result of the software-triggered conversion, in bits 15:4 |
| 0xC | `R_ADC_ASADC_CTRL` | Control of the automatic conversions, triggered by a timer. Bits 3:0: number of results in the FIFO. Bits 7:4: FIFO threshold. Bit 14: interrupt enable (*Generalplus SDK*; which value enables is not checked here). Bit 15: interrupt flag; 1 = pending; write 1 to clear |
| 0x10 | `R_ADC_ASADC_DATA` | Reads the next result of the automatic conversions from their FIFO. Their interrupt line is `0x2F` |
| 0x14 | `R_ADC_TP_CTRL` | Control of a touch panel (*Generalplus SDK*); not used |
| 0x18 | `R_ADC_USELINEIN` | Selects the analogue inputs, one bit for each channel: 1 = in use, 0 = not in use |
| 0x1C | `R_ADC_SH_WAIT` | Sampling time (*inferred* from the name). The stock firmware initialises it to `0x807` |

**One software-triggered conversion** (*read*, *run*; *seen* to work, polling bit 15 of
`R_ADC_MADC_CTRL` (+0x4) instead of using the interrupt):

1. Write 1 to bits 15, 5 and 4 of `R_ADC_MADC_CTRL`, which clears the flags; then set bit 14, then
   bit 6.
2. On interrupt `0x3D`, if bits 5:4 are 0 (no error) and bit 7 is 1, write 1 to bit 15 to clear it.
3. Read `R_ADC_MADC_DATA` (+0x8) and shift it right by 4.

The camera's buttons and battery are on channel 0: [buttons](../camera/buttons.md).

Registers from +0x40 belong to the [microphone](audio.md#microphone).

**Example:** [adc](../examples.md#adc-buttons-and-battery).

**Sources.** Stock firmware: `0x1300C`, `0x12F50`, `0x12F84`, `0x13148`, `0x13170`, `0x63BAC`,
`0x63CA0`.
