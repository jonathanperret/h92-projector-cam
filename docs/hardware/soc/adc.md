# ADC

`0xC00D0000`: one converter, 12 bits, six inputs (data sheet). Input 0 is the pin `ADIN0`, inputs 1
to 5 are `IOC0` to `IOC4`.

| Offset | Meaning |
|---|---|
| 0 | Bit 15 on; bit 10 set by the firmware (role unknown) |
| 4 | 2:0 input; 5:4 set at the start, 0 when it is over; 6 start; 7 over; 14 interrupt enable; 15 interrupt flag (write 1 to clear) |
| 8 | Result, in bits 15:4 |
| C, 1C | Set to 0 and `807` at start; role unknown |
| 18 | One bit for each input, set for those in use |

**One reading** (*read*, *run*): write bits 15, 5 and 4 of +4, then bit 14, then bit 6. On interrupt
`0x3D`, if bits 5:4 are 0 and bit 7 is 1, write bit 15 back, then read +8 and shift it right by 4.

The camera's buttons and battery are on input 0: [keys](../camera/keys.md).

Registers from +40 are set with the sound input; not looked at.

**In the emulator**: modelled, for input 0; conversions take no time.

**Sources.** Firmware: `0x1300C`, `0x12F50`, `0x12F84`, `0x13148`, `0x13170`, `0x63BAC`, `0x63CA0`.
