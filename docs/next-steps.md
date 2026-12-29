# Next steps

On the camera itself, only the "about" screen has been read so far
([origin.md](origin.md#what-the-camera-says)). In the order that costs least:

1. **Photograph the camera and its labels**: front, back, the label underneath, the box's label
   and small print. They may give a model number, a battery capacity and an importer.
2. **Plug it into a computer**, off and on, with a data cable: note the USB vendor and product
   IDs, the device classes, and whether a card in the camera shows up as a disk. On the K27 print
   camera the vendor ID named the chip maker; on the Vision print camera the product ID told the
   stock firmware's modes and the BootROM's loader apart.
3. **Look at the files it writes to a card**: folder names, file names, and the Exif fields of a
   photo often name the firmware's software kit.
4. **Try the key combinations at power-on** (shutter or another key held while plugging in USB)
   and see whether another USB device appears: a BootROM's download mode.
5. **Open the case**: read the markings of the processor and the flash chip and the text printed
   on the board, photograph both sides.
6. **Back up the flash** before anything else is tried, by whatever way the steps above open.

## Open questions

- Which processor, and is it one of the two we know (AppoTech/Buildwin JT5295, Generalplus
  GPCV2247F)?
- How does the projector work: a second LCD lit from behind, or the same picture as the screen?
- Does the stock firmware update itself from a file on the card, and under which name?
