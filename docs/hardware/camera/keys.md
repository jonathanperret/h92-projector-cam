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

- **Use limits of your own**, as those of the stock firmware give another key for a pair.
- **The six pairs without the shutter are easy to tell apart**: each is at least 26 from any other
  pair and from any single key. The closest are left with right, 2912, and the check mark alone,
  2938.
- **The pairs with the shutter are close**: the shutter alone, 3701, is 23 below the first, and the
  next ones are 9, 14 and 29 apart. One reading varies by about 20, a median of 9 by 2 (standard
  deviation, *seen*). So a program needs more readings there. Without right and shutter, the
  smallest gap is 23.
- **Three keys** come close to pairs with the shutter, by the formula below (*inferred*): left,
  right and shutter 3773, where the check mark with the shutter gives 3776; projector, right and
  shutter 3753, where left with the shutter gives 3747. What was held before tells them apart.
- When one key goes down just before the other, its own value comes first. Wait for equal readings.
- **The power key is apart**, a bit of its own, so it can be told from any of these (*inferred*). It
  switches the camera off when held, with the stock firmware running.

### The resistors

The values are those of resistors in parallel. With g(v) = v / (4096 - v), a pair has g = g(first) +
g(second) - g(no key), and v = 4096 g / (1 + g): each of the ten is within 1 of this, with 512 for
no key. Three keys should follow it too (*inferred*).

Each key is then a resistor to the converter's reference, of conductance G = (v - 512) / (4096 - v)
if that of the battery's divider is 1 (*inferred*):

| Key | G | Resistance, the divider being 8.2 kΩ | Nearest usual value |
|---|---|---|---|
| Projector | 0.548 | 15.0 kΩ | 15 kΩ |
| Right | 0.819 | 10.0 kΩ | 10 kΩ |
| Left | 1.208 | 6.79 kΩ | 6.8 kΩ |
| Check mark | 2.095 | 3.91 kΩ | 3.9 kΩ |
| Shutter | 8.073 | 1.016 kΩ | 1 kΩ |

Only the ratios follow from the values: the resistors themselves were not read or measured.

**On another camera** the resistors differ within their tolerance (*inferred*, for 1 %). The
shutter's value and those of its pairs then move together, by up to 7 (its resistor and the divider
off by 1 % each, in opposite ways), while the gap between two neighbours changes by about 1. So 3701
may be 3694 or 3708, and the shutter with the projector's key 3717 or 3731: the two ranges do not
meet, but a fixed limit between the others is not safe. A program can measure the shutter alone and
move its limits by that. The other values move by up to 18. Their gaps are wide enough for that, but
for the one between left with right and the check mark, which can shrink from 26 to 10.

**With the battery.** Whether the values move with it is not known. They should (*inferred*): with
v0 the value without a key, v = (v0 + 4096 G) / (1 + G). At v0 = 435 the check mark would give 2913,
the value of left with right on USB, and the shutter 3693. The gaps between the shutter's pairs stay
the same within 1 from v0 = 415 to 530.

**The speed.** The input goes to its value exponentially (*seen* in the readings of the pairs, one
every 3 ms). When all keys are let go the time constant is 9.7 ms; with keys held it is less,
9.7 ms / (1 + G) (*inferred*): 1.1 ms with the shutter. Pressing a key slowly takes longer: up to
25 ms were seen from the first change to the final value.

**After a reset the input is still rising** (*seen*): with the check mark held at power-on, the first
100 readings of a program that the BootROM had started went from 1505 to 2107, on the way to 2938,
in some 1.7 ms (time *inferred* from the constant above). So the first readings are those of other
keys. The first stage waits for 16 readings in a row, 1 ms apart, within 24 of the first of them;
with that the check mark is recognised (*seen*, four starts).

### How the SDK reads them

[keys.rs](../../../sdk/h92/src/keys.rs) looks at the input every 4 ms. A look is the median of 5
readings, and of 15 above 3550. Three looks must agree, within 8 near the shutter, else 20. Four
are asked for where the way to one value leads past another. The keys are then those whose
calculated value, with the battery's of the moment, is nearest; keys that were already held count
for more. The shutter with right counts as the shutter alone. Each time the shutter is held alone,
its own value is corrected.

*Seen* on one camera, on USB, battery value 511: each single key but the power key; the shutter with
the projector's key, left and the check mark, either key first; left with right, left with the check
mark, projector with right. Each was reported as itself, with no other key in between. While a thumb
went from the shutter to right with the projector's key held, 6 of 7 passes gave these two keys
only; one ended with the check mark for 57 ms, and whether the thumb touched that key is not known.
Right is reported only once the shutter is let go.

## Battery

With no key held, the value is a measure of the battery: 505 to 524 (*seen*, plugged into USB,
battery voltage not measured). Which voltage a value stands for is not known. In passing: the stock
firmware changes its battery icon at 435, 455, 465, 485 and 495, and shuts down below 415
(*read*).

**Example:** [adc](../examples.md#adc-buttons-and-battery).

**In the emulator**: modelled. A button reads the value above, at once, and two together the value
of the formula; the battery reads 512 unless told otherwise.

**Sources.** Stock firmware: `0x203E0`, `0x63CA0`, `0x202E4`; battery `0x206E0`, `0xB12C0`.
