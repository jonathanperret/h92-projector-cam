# Buttons and battery

Five buttons and the battery voltage share [ADC](../soc/adc.md) input 0; the power button is apart
(*read*, *run*).

## Which is which

With v the result, 0 to 4095:

- **v up to 1400**: no button; v is a measure of the battery.
- **v above 1400**: a button, by v − 1400:

| v − 1400 | Code |
|---|---|
| 0 to 500 | 2 |
| to 1000 | 8 |
| to 1500 | 7 |
| to 2000 | 1 |
| to 2500 | 12 |

The power button is bit 0 of `0xD0000000+0x68`, code 9. The firmware takes a button after three
equal readings.

**Which button gives which code was not checked on the camera**, nor the exact value of each. In the
home menu 7 goes back, 8 forward, 1 opens, 12 opens the camera (*run*). Code 2 held for 0.9 s
switches the [projector](screen.md#the-projector) (*read*, *run*). The games' own start screens draw
the buttons beside what they do: the projector's sign for up, the camera's for down, the triangles
for left and right; and in the box-pushing game code 2 moves up, 12 down, 7 left and 8 right
(*run*). So 2 is the projector button, 12 the shutter, 7 left and 8 right (*inferred*). The same
assignment, from a shop's labelled picture of the same case: [the emulator's
notes](../../../emulator/README.md#the-cameras-back).

A button held for 90 ticks of 10 ms sends its code with `0x4000` added, once (*read*).

## Battery

The firmware's steps, on the same scale: 435, 455, 465, 485 and 495. It shuts down when the value is
below 415 (*read*), with "No Power" on the screen (*run*). The voltage of each is not known.

Twenty readings with no button held gave 508 to 518 (*seen*, plugged into USB, battery voltage not
measured).

**Example:** [adc](../examples.md#adc-buttons-and-battery).

**In the emulator**: modelled. A button reads the middle of its range; the battery reads 512 unless
told otherwise.

**Sources.** Firmware: `0x203E0`, `0x63CA0`, `0x202E4` (the 1400), tables `0xB1290`, `0xB12A8` and
`0xB12C0`, `0x206E0` (low battery), `0x71544` (long press).
