# ADC

`0xC00D0000`: one converter, 12 bits, six inputs (data sheet). Input 0 is the pin `ADIN0`, inputs 1
to 5 are `IOC0` to `IOC4`. The *Generalplus SDK* has this block at `0xC00C0000`, with the same
offsets and bits (*read* here, meanings from the *Generalplus SDK*).

| Offset | Name | Meaning |
|---|---|---|
| 0x0 | `R_ADC_SETUP` | 15 on (`ADC_ADBEN`); 10:8 and 6:4 two fields that the stock firmware has routines for: 6:4 is an input number for automatic conversions (*Generalplus SDK*) |
| 0x4 | `R_ADC_MADC_CTRL` | One conversion asked for by the program: 2:0 input; 4 and 5 error flags, write 1 to clear; 6 start; 7 ready; 14 interrupt enable; 15 interrupt flag (write 1 to clear) |
| 0x8 | `R_ADC_MADC_DATA` | Its result, in bits 15:4 |
| 0xC | `R_ADC_ASADC_CTRL` | Automatic conversions, at a timer's pace: 3:0 number of results waiting, 7:4 queue level, 14 interrupt enable, 15 interrupt flag |
| 0x10 | `R_ADC_ASADC_DATA` | Their results, a queue; interrupt `0x2F` |
| 0x14 | `R_ADC_TP_CTRL` | Touch panel (*Generalplus SDK*); not used |
| 0x18 | `R_ADC_USELINEIN` | One bit for each input, set for those in use |
| 0x1C | `R_ADC_SH_WAIT` | Set to `0x807` at start; sampling time (*inferred* from the name) |

**One reading** (*read*, *run*; *seen* to work, waiting for bit 15 of +0x4 instead of the
interrupt): write bits 15, 5 and 4 of +0x4, which clears the flags, then bit 14, then bit 6. On
interrupt `0x3D`, if bits 5:4 are 0 (no error) and bit 7 is 1, write bit 15 back, then read +0x8 and
shift it right by 4.

The camera's buttons and battery are on input 0: [keys](../camera/keys.md).

Registers from +0x40 belong to the [microphone](audio.md#microphone).

**Example:** [adc](../examples.md#adc-buttons-and-battery).

**In the emulator**: modelled, for input 0; conversions take no time.

**Sources.** Stock firmware: `0x1300C`, `0x12F50`, `0x12F84`, `0x13148`, `0x13170`, `0x63BAC`,
`0x63CA0`.
