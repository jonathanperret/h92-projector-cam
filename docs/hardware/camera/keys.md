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

The power button is bit 0 of `0xD0000000+0x68`, code 9. The stock firmware takes a button after
three equal readings.

The keys, as the camera is held. Codes and values *seen*: two presses of each, one of the power key,
0.2 to 1 s long, the values the same within 1 ([adc](../examples.md#adc-buttons-and-battery)).
Symbols *seen* ([photo](../../../photos/rear-part-clips.jpg)).

| Key | Symbol | Board | Code | Value |
|---|---|---|---|---|
| Left, top | A projection screen on its stand | `KEY1` | 2 | 1781 |
| Left, middle | Triangle to the left | `KEY1` | 7 | 2473 |
| Left, bottom | Power | `KEY1` | 9 | Bit 0 of `0xD0000000+0x68` is 1 |
| Right, top | A frame, its content not readable; the shutter | `KEY2` | 12 | 3701 |
| Right, middle | Triangle to the right | `KEY2` | 8 | 2126 |
| Right, bottom | Check mark | `KEY2` | 1 | 2938 |

The value is the median of the press. It rises to it over some milliseconds, through the ranges of
other keys: so wait for equal readings, as the stock firmware does. Codes 1 and 7 are the closest to
a limit, 38 and 73 above it.

In the home menu 7 goes back, 8 forward, 1 opens, 12 opens the camera (*run*). Code 2 held for 0.9 s
switches the [projector](screen.md#the-projector) (*read*, *run*, *seen*).

The games' own start screens agree: they draw the buttons beside what they do, the projector's sign
for up, the camera's for down, the triangles for left and right; and in the box-pushing game code 2
moves up, 12 down, 7 left and 8 right (*run*).

A button held for 90 ticks of 10 ms sends its code with `0x4000` added, once (*read*).

## Battery

The stock firmware's steps, on the same scale: 435, 455, 465, 485 and 495. It shuts down when the
value is below 415 (*read*), with "No Power" on the screen (*run*). The voltage of each is not
known.

Twenty readings with no button held gave 508 to 518 (*seen*, plugged into USB, battery voltage not
measured).

**Example:** [adc](../examples.md#adc-buttons-and-battery).

**In the emulator**: modelled. A button reads the value above, at once; the battery reads 512 unless
told otherwise.

**Sources.** Stock firmware: `0x203E0`, `0x63CA0`, `0x202E4` (the 1400), tables `0xB1290`, `0xB12A8`
and `0xB12C0`, `0x206E0` (low battery), `0x71544` (long press).
