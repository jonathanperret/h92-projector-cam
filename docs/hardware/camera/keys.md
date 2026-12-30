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

## Two keys at once

Five keys share one input, so a pair gives one value (*seen*: each pair held twice, the same within
1; medians of 9 readings):

| Keys | Value | Taken by the stock firmware's table for |
|---|---|---|
| Projector and right | 2581 | Left |
| Projector and left | 2797 | Left |
| Left and right | 2912 | Check mark |
| Projector and check mark | 3111 | Check mark |
| Right and check mark | 3180 | Check mark |
| Left and check mark | 3264 | Check mark |
| Projector and shutter | 3724 | Shutter |
| Right and shutter | 3733 | Shutter |
| Left and shutter | 3747 | Shutter |
| Check mark and shutter | 3776 | Shutter |

- **The six pairs without the shutter can be told apart**: each is at least 26 from any other pair
  and from any single key. The closest are left with right, 2912, and the check mark alone, 2938.
- **A pair with the shutter can hardly be**: the four are 9 to 29 apart, and the shutter alone is 23
  below the first. A single reading varies by about 20, a median of 9 by 2 (standard deviation). So
  a program needs averages there, and a game had better not use the shutter with another key.
- **Use limits of your own**, as those of the stock firmware give another key for a pair.
- When one key goes down just before the other, its own value comes first. Wait for equal readings.
- **The power key is apart**, a bit of its own, so it can be told from any of these (*inferred*). It
  switches the camera off when held.

The values are those of resistors in parallel. With g(v) = v / (4096 - v), a pair has g = g(first) +
g(second) - g(no key), and v = 4096 g / (1 + g): each of the ten is within 1 of this, with 512 for
no key. Three keys should follow it too (*inferred*). Whether the values move with the battery is
not known. They should (*inferred*): with v0 the value without a key, and each key a resistor to the
converter's reference of conductance G = (v - 512) / (4096 - v), v = (v0 + 4096 G) / (1 + G). At v0
= 435 the check mark would give 2913, the value of left with right on USB. The SDK allows for it,
and reads each single key right in both cases.

## Battery

The stock firmware's steps, on the same scale: 435, 455, 465, 485 and 495. It shuts down when the
value is below 415 (*read*), with "No Power" on the screen (*run*). The voltage of each is not
known.

Twenty readings with no button held gave 508 to 518 (*seen*, plugged into USB, battery voltage not
measured).

**Example:** [adc](../examples.md#adc-buttons-and-battery).

**In the emulator**: modelled. A button reads the value above, at once, and two together the value
of the formula; the battery reads 512 unless told otherwise.

**Sources.** Stock firmware: `0x203E0`, `0x63CA0`, `0x202E4` (the 1400), tables `0xB1290`, `0xB12A8`
and `0xB12C0`, `0x206E0` (low battery), `0x71544` (long press).
