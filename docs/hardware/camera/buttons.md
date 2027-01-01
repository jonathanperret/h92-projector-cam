# Buttons and battery

Five buttons, on a resistor ladder, and the battery voltage share [ADC](../soc/adc.md) input 0. The
power button is separate: bit 0 of `R_SYSTEM_POWER_CTRL1` (`0xD0000068`) (*read*, *seen*).

## Which is which

The buttons, as the camera is held. Values from 0 to 4095, *seen*: two presses of each, the values
the same within 1 ([adc](../examples.md#adc-buttons-and-battery)). Symbols *seen*
([photo](../../../photos/rear-part-clips.jpg)). The last column is the number that the stock
firmware gives the button (*read*).

| Button | Symbol | Board | Value | Code in the stock firmware |
|---|---|---|---|---|
| None | | | 505 to 524: [the battery](#battery) | |
| Left, top | A projection screen on its stand | `KEY1` | 1781 | 2 |
| Left, middle | Triangle to the left | `KEY1` | 2473 | 7 |
| Left, bottom | Power | `KEY1` | Not on the ADC: bit 0 of `R_SYSTEM_POWER_CTRL1` is 1 while it is held | 9 |
| Right, top | A frame, its content not readable; the shutter | `KEY2` | 3701 | 12 |
| Right, middle | Triangle to the right | `KEY2` | 2126 | 8 |
| Right, bottom | Check mark | `KEY2` | 2938 | 1 |

The value is the median of the press. The input rises to it over some milliseconds, through the
values of other buttons (*seen*, [settling time](#settling-time)).

The stock firmware's thresholds, long presses and repeats are in the
[notes](../../notes/firmware.md#the-buttons).

## Two buttons at once

Five buttons share one input, so a pair gives one value (*seen*: each pair held twice, the same
within 1; medians of 9 readings):

| Buttons | Value | Decoded by the stock firmware's table as |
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

- **The six pairs without the shutter are well separated**: each is at least 26 from any other pair
  and from any single button. The closest are left with right, 2912, and the check mark alone, 2938.
- **The pairs with the shutter are close**: the shutter alone, 3701, is 23 below the first, and the
  next ones are 9, 14 and 29 apart. One reading varies by about 20, a median of 9 by 2 (standard
  deviation, *seen*). Without right and shutter, the smallest gap is 23.
- **Three buttons** come close to pairs with the shutter, by the formula below (*inferred*): left,
  right and shutter 3773, where the check mark with the shutter gives 3776; projector, right and
  shutter 3753, where left with the shutter gives 3747.
- When one button is pressed just before the other, its own value comes first.
- **The power button** has a bit of its own, so it can be read together with any of these
  (*inferred*). With the stock firmware running, holding it switches the camera off.

### The resistors

The values are those of resistors in parallel. With g(v) = v / (4096 - v), a pair has g = g(first) +
g(second) - g(no button), and v = 4096 g / (1 + g): each of the ten is within 1 of this, with 512
for no button. Three buttons should follow it too (*inferred*).

Each button then connects a resistor to the converter's reference, of conductance G = (v - 512) /
(4096 - v) if that of the battery's voltage divider is 1 (*inferred*):

| Button | G | Resistance, the divider being 8.2 kΩ | Nearest standard value |
|---|---|---|---|
| Projector | 0.548 | 15.0 kΩ | 15 kΩ |
| Right | 0.819 | 10.0 kΩ | 10 kΩ |
| Left | 1.208 | 6.79 kΩ | 6.8 kΩ |
| Check mark | 2.095 | 3.91 kΩ | 3.9 kΩ |
| Shutter | 8.073 | 1.016 kΩ | 1 kΩ |

Only the ratios follow from the values: neither the resistors' markings nor their resistances are
known.

**On another camera** the resistors differ within their tolerance (*inferred*, for 1 %). The
shutter's value and those of its pairs then move together, by up to 7 (its resistor and the divider
off by 1 % each, in opposite ways), while the gap between two neighbours changes by about 1. So 3701
may be 3694 or 3708, and the shutter with the projector's button 3717 or 3731: these two ranges do
not overlap, but those of the other pairs can. The other values move by up to 18. Their gaps are
wider than that, except the one between left with right and the check mark, which can shrink from 26
to 10.

**Battery voltage.** Whether the values change with it is not known. They should (*inferred*): with
v0 the value without a button, v = (v0 + 4096 G) / (1 + G). At v0 = 435 the check mark would give
2913, the value of left with right on USB, and the shutter 3693. The gaps between the shutter's
pairs stay the same within 1 from v0 = 415 to 530.

### Settling time

The input approaches its value exponentially (*seen* in the readings of the pairs, one every 3 ms).
When all buttons are released the time constant is 9.7 ms; with buttons held it is less,
9.7 ms / (1 + G) (*inferred*): 1.1 ms with the shutter. Pressing a button slowly takes longer: up to
25 ms were seen from the first change to the final value.

**After a reset the input is still rising** (*seen*): with the check mark held at power-on, the
first 100 readings of a program that the BootROM had started went from 1505 to 2107, on the way to
2938, in some 1.7 ms (time *inferred* from the constant above). So the first readings are those of
other buttons. The input had settled once 16 consecutive readings, 1 ms apart, were within 24 of the
first of them (*seen*, four starts with the check mark).

## Battery

With no button held, the value is a measure of the battery voltage: 505 to 524 (*seen*, plugged into
USB, battery voltage not measured). Which voltage a value stands for is not known. The stock
firmware changes its battery icon at 435, 455, 465, 485 and 495, and shuts down below 415 (*read*).

**Example:** [adc](../examples.md#adc-buttons-and-battery).

**Sources.** Stock firmware: `0x203E0`, `0x63CA0`, `0x202E4`; battery `0x206E0`, `0xB12C0`.
