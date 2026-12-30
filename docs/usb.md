# Connecting the camera over USB

## Use a USB-A to USB-C cable

⚠️ **A USB-C to USB-C cable does not work.** The camera gets no power through it, and the computer
does not see it.

| Your computer or charger has | Use |
|---|---|
| A USB-A port | A USB-A to USB-C cable |
| USB-C ports only | The same cable, with an adapter from USB-A (socket) to USB-C (plug) at the computer's end |

**Alternative:** to use a USB-C to USB-C cable, put Adafruit's
[USB Type C CC Resistor Fixer](https://www.adafruit.com/product/6323) between the cable and the
camera. This small board adds the resistors that the camera lacks, and passes power and USB 2.0 data
through.

⚠️ **The short USB-A to USB-C cable that comes with the camera is for charging only.** It has no
data wires, so a computer does not see the camera through it. To connect to a computer, use another
USB-A to USB-C cable, one that carries data.

**Why USB-C to USB-C fails:** a USB-C port supplies its 5 V only after it detects a device. The
device shows that it is there with a 5.1 kΩ resistor to ground on each of the two CC pins of its
socket. The camera lacks these resistors, so a USB-C port behaves as if nothing were plugged in. A
USB-A port supplies 5 V all the time, and a USB-A to USB-C adapter has the resistor that the camera
lacks.

This is a design fault of the camera: the USB-C specification requires these resistors. The cable is
not to blame, and neither another USB-C to USB-C cable nor turning the plug over helps. Expect the
same with a USB-C charger.

The first Raspberry Pi 4 boards had a
[well-known fault of the same kind](https://www.scorpia.co.uk/2019/06/28/pi4-not-working-with-some-chargers-or-why-you-need-two-cc-resistors/).
They had one resistor shared by the two CC pins instead of two, so only some USB-C cables failed,
the "e-marked" ones. The camera has none, so they all fail.

## What the computer sees

It depends on the memory card. The camera takes a few seconds to appear.

| Memory card | The camera appears as |
|---|---|
| In | A USB disk: the content of the card |
| Out | A webcam, "GENERAL - UVC", 1280×720 at 30 frames per second, without sound |

Photos are in the card's `PHOTO` folder. Eject the disk on the computer before you unplug the
camera.

## If the camera does not appear

1. Check that the cable has a USB-A plug at one end, or that the resistor board is in place, and
   that the cable is not the one that came with the camera.
2. Try another cable: many others also carry power only.
3. Wait a few seconds, then unplug the camera and plug it in again.
