# Buttons and battery

Five keys and the battery voltage share [ADC](../soc/adc.md) input 0; the power key is apart, bit 0
of `0xD0000000+0x68` (*read*, *seen*).

## Which is which

The keys, as the camera is held. Values from 0 to 4095, *seen*: two presses of each, the values the
same within 1 ([adc](../examples.md#adc-buttons-and-battery)). Symbols *seen*
([photo](../../../photos/rear-part-clips.jpg)). The last column is the number that the stock
firmware gives the key, which the emulator uses too (*read*, *seen*).

| Key | Symbol | Board | Value | Code in the stock firmware |
|---|---|---|---|---|
| None | | | 505 to 524: [the battery](#battery) | |
| Left, top | A projection screen on its stand | `KEY1` | 1781 | 2 |
| Left, middle | Triangle to the left | `KEY1` | 2473 | 7 |
| Left, bottom | Power | `KEY1` | Not on the ADC: bit 0 of `0xD0000000+0x68` is 1 | 9 |
| Right, top | A frame, its content not readable; the shutter | `KEY2` | 3701 | 12 |
| Right, middle | Triangle to the right | `KEY2` | 2126 | 8 |
| Right, bottom | Check mark | `KEY2` | 2938 | 1 |

The value is the median of the press. It rises to it over some milliseconds, through the values of
other keys (*seen*): so wait for equal readings.

The hardware only gives a value: limits, long presses and repeats are for the program to make. Those
of the stock firmware are in the [notes](../../notes/firmware.md#the-keys).

## Two keys at once

Five keys share one input, so a pair gives one value (*seen*: each pair held twice, the same within
1; medians of 9 readings):

| Keys | Value | The stock firmware takes it for |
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
- When one key goes down just before the other, its own value comes first. Wait for equal readings.
- **The power key is apart**, a bit of its own, so it can be told from any of these (*inferred*). It
  switches the camera off when held, with the stock firmware running.

The values are those of resistors in parallel. With g(v) = v / (4096 - v), a pair has g = g(first) +
g(second) - g(no key), and v = 4096 g / (1 + g): each of the ten is within 1 of this, with 512 for
no key. Three keys should follow it too (*inferred*). Whether the values move with the battery is
not known.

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

With no key held, the value is a measure of the battery: 505 to 524 (*seen*, plugged into USB,
battery voltage not measured). Which voltage a value stands for is not known. In passing: the stock
firmware changes its battery icon at 435, 455, 465, 485 and 495, and shuts down below 415
(*read*).

**Example:** [adc](../examples.md#adc-buttons-and-battery).

**In the emulator**: modelled. A button reads the value above, at once, and two together the value
of the formula; the battery reads 512 unless told otherwise.

**Sources.** Stock firmware: `0x203E0`, `0x63CA0`, `0x202E4`; battery `0x206E0`, `0xB12C0`.
