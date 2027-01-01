# A display of macOS in the projection

A program for macOS, in the folder `display`, makes a display that does not exist, captures its
picture, and sends it to an app on the camera, [display.rs](../../sdk/h92/examples/display.rs), at
high speed. A prototype. *Seen*, *read*, *run* and *inferred* are those of the
[hardware reference](../hardware/README.md).

## The display

- `CGVirtualDisplay` is private in CoreGraphics. Its methods are *read* from the Objective-C runtime
  of Darwin 25.6.
- macOS takes any size, but says of those below 800 x 600 that they are not usable for the desktop
  (*seen*). A display whose only mode is 640 x 480 comes up all the same, in 0.1 s, and can be
  captured (*seen*).
- **System Settings does not list a display that is too small**, so it cannot be placed there: 640 x
  480, 720 x 540 and 768 x 576 are left out, 800 x 600 and 960 x 720 are listed (*seen*, on Darwin
  25.6, by asking the private framework MonitorPanel; name and IDs make no difference). So the
  display has 800 x 600. ScreenCaptureKit reduces its picture to 640 x 480 (*seen*), and each pixel
  of the panel is the mean of four of those.

## Second run on the camera, 2026-12-31: it works

From our firmware in the flash, at `b80b543`. All *seen*:

- The probe: 209 of 209 pictures came whole, about 243 a second, in DMAs of 51200 bytes. The app
  showed 46 of them in 1170 ms.
- The Mac's desktop in the projection, upright and in the right colours by a picture read back from
  the camera. The app then ran for more than 11 minutes.
- The lamp goes off when the pictures end, and `remote.py leave` leads to the firmware's page Apps.
- **Open**: the Mac program lost the camera 15 times in its first 9 minutes, `0xe00002d8` most
  often, and found it again each time; the app went on. No loss in the 2 minutes after a restart of
  the program. The plug at the Mac's end had been loose that evening.
- **It was the USB link itself that dropped**, not the program: at each loss macOS's kernel log says
  "hardware connection lost", once "hardware port disabled", with transaction errors on endpoint 2
  around it. The camera was enumerated again 5 to 230 ms later, at 480 Mbit/s (*seen*, `log show`,
  00:06 to 00:13). A loose plug fits (*inferred*). To check: another cable, or another port.
- The same log tells a loss from a way out: after a loss the camera is back at 480 Mbit/s within
  0.25 s; once the app has ended, the firmware comes at 12 Mbit/s, after 0.5 s (*seen*). The
  firmware has no interface for pictures, so the program finds none then. It now says
  so, and says when there is no camera at all.

## Sound

The camera is to be a sound device that one can choose on the Mac, beside the display; the Mac's own
output is not captured.

### A USB speaker: closed

It would need no program on the Mac, but an isochronous endpoint that receives. The one candidate
was [the pipe at +0x580](../hardware/soc/usb.md#pipe-that-receives-sound). Two runs of a probe on the
camera, 2026-12-31, 00:33:52 and 00:37:43 (*seen*): all endpoint numbers but 0 and 2, on the
interfaces 3 and 4, by the processor and by DMA, and nothing was received. The probe is in the
history, at `c25aca4`: `usb_speaker_probe`.

### A sound device of macOS

A plug-in of macOS's sound server, [device.c](../../display/Sources/SoundDevice/device.c), written
after Apple's header `AudioServerPlugIn.h` alone. It makes the device "H92 projector", 48 kHz.

| From | To | How |
|---|---|---|
| macOS | the plug-in | 2 channels, floating point; made one channel of 16 bits |
| the plug-in | the program `display` | TCP on this computer, port 18578; the plug-in listens |
| the program | the camera | Endpoint 2, between the pictures: four packets of 512 bytes each 20 ms |
| the packets | the loudspeaker | A queue of 200 ms, 40 ms ahead ([sound.rs](../../sdk/h92/src/usb/sound.rs)) |

- **The device exists while the program is connected**, which it is while it has the camera. If it
  dies, the connection ends, and the device goes.
- The device's clock is the Mac's. The camera follows it: the level of its queue sets the rate at
  which it plays, by 0.5 % at most.
- The host process of a plug-in is sandboxed. Its rules (*read*,
  `/System/Library/Sandbox/Profiles/com.apple.audio.coreaudiod.sb`) allow the network. That the
  third-party host uses this file is *inferred*. Under these rules, by `sandbox-exec`, the plug-in
  works (*run*).
- **An ad hoc signature should be enough** (*inferred*): the host has the entitlement
  `com.apple.security.cs.disable-library-validation`, and it checks that the signature is valid,
  apparently without asking whose it is (*read*, Darwin 25.6). That check passes for ours (*run*).
- Any program on the Mac can connect to the port, and then gets what is played on the device.
- The device has a volume, from -40 dB to 0, at -20 when macOS's sound server starts. The camera
  plays at its step 2 of 10.

[build.sh](../../display/sound/build.sh) builds it, [test.sh](../../display/sound/test.sh) tests the
bundle without installing it, [install.sh](../../display/sound/install.sh) copies it to
`/Library/Audio/Plug-Ins/HAL` and restarts `coreaudiod`, and
[uninstall.sh](../../display/sound/uninstall.sh) takes it away. The last two ask for the password.

**Sound and pictures share endpoint 2** ([pictures.rs](../../sdk/h92/src/usb/pictures.rs)). Each unit
begins with a packet of 512 bytes that says what it is. Sound is in that packet, 240 samples or 5
ms; a picture follows it, in three DMAs as before.

- Sound waits for one picture at most, about 4 ms, and the camera has 40 ms ahead. It takes 0.1 MB/s
  beside the pictures, which come at up to 37 MB/s.
- A DMA of 512 bytes from the computer was right at high speed in
  [the probe](usb-high-speed.md#on-the-camera-2026-12-30) (*seen*).
- [usb_check.py](../../tools/usb_check.py) sends numbered samples and pictures the same way. The app
  compares them, and plays and shows nothing. In the emulator (*run*): 500 packets of sound and 457
  pictures in 2.5 s, all right, 20.4 ms between two parts of 20 ms at most.
- **The same check on the camera**, 2026-12-31, 01:42, high speed, three runs (*seen*): all right.
  1500 of 1500 packets of sound, 1162 of 1162 pictures, 188 to 199 pictures a second beside the
  sound. 24 to 33 ms between two parts at most, of the 40 that the camera has ahead. Nothing was
  played.
- **With real sound**, the same day, 01:43 to 01:45, pictures beside it (*seen*): the sound is
  clear, says the owner. The Mac program ended by its signal, the lamp went off, and
  `remote.py leave` led to the firmware's page Apps.
- The interface has the protocol number 2 since then, so an older app or program is not taken for
  this one.

### Runs on the camera

**First run on the camera, 2026-12-31, 00:54** (*seen*): macOS loads the plug-in with its ad hoc
signature, the device is there with the program, the pictures go on. **The sound was badly
garbled.**

- Requests of more than 128 bytes, which the driver receives by itself, were damaged at high speed:
  a tone in pieces of 130 to 1920 bytes was, one in pieces of 96 and 128 nearly not; an app sent
  over the link was refused twice for its CRC.
- A first correction, `aeb7bea`, waited for bit 6 of `rEP0_CTRL`, on the idea that the flag comes
  before the packet. **Refuted on the camera**, 01:23 (*seen*): no flag came early.
- A trial of ten ways to receive, `397a556`, 01:35 (*seen*): the order of the reading, bit 5 and
  bit 8, and what becomes of data that come with their set-up packet. **All ten were wrong, and
  alike**: 64 bytes always right; of 96 to 256 bytes every packet but the last zeros; of 1920 and
  4096 the same, with a packet of other wrong data here and there. An answer of the same length
  was never wrong.
- So **long requests are not reliable at high speed, whatever the driver does so far, and the
  cause is not known** ([open question](../hardware/open-questions.md)). That goes for an app that
  is sent over the link to an app at high speed too. The uploads that work go through our
  firmware, at full speed.
- **At full speed too, once** (*seen*, 2026-12-31, 16:34): the app `letters`, which records with
  the microphone all the time, refused an upload for its CRC. The same file went through our
  firmware right after that. Its driver was that of `main`. One case only: whether the load of an
  app plays a part is not known.
- Not explained: a tone in pieces of 96 and 128 bytes was nearly clean with the program of
  `b9404a2`, and the trial's way that was meant to be the same lost the first packet of such
  pieces each time.
- The trial found one more fault, in the emulator (*run*): a set-up packet that came between the
  driver's two looks at the flags lost its first packet of data. Now one reading of both flags
  decides. The rest of the driver is that of `b9404a2` again.
- With small pieces the sound dropped about every 100 ms, and a request took up to 10 ms. The
  queue running dry fits (*inferred*): at two thirds of the pace it does so about every 120 ms,
  and gets 40 ms of silence each time; at the right pace never (*run*, a unit test). The changes
  of the rate make no gap.

**Only a real run can tell**: whether macOS chooses the device by itself when it comes; how far the
sound is from the picture: the delay that the device reports, 40 ms, is an estimate.

## First run on the camera, 2026-12-30: no picture

- The app connected at high speed, its descriptors were right, and its request to begin was accepted
  13 times. No picture got through: "Unable to send IO" each time (*seen*).
- Some 43 s after the start, endpoint 0 answered nothing more. The device stayed on USB (*seen*).
- The owner did not see the app's text on the screen, and may have missed it.
- **The camera came back to the disk by itself**, nobody touched it (*seen*, once). Started about
  20:03:24, there at 20:04:21, gone by 20:04:49, the disk by 20:04:55.
- **Not seen**: the way out when the computer asks for it, and the lamp going off.

**What brought it back**: the limit of 60 s without a picture (*inferred* from the times and the
code). It was due at about 20:04:24, and the disk takes 4 to 7 s more. The others do not fit:

- The watchdog restarts the chip. With a cable in and the power button up, the stock firmware then
  switches the camera off ([usb](../hardware/soc/usb.md#restart-with-a-computer-on-the-cable)).
- After a panic in the middle of the USB device's work, nothing would have ended the app. That was a
  gap: now it ends after 20 s (*run*). After any other panic, endpoint 0 goes on being served.

**So while endpoint 0 was silent**, the interrupt of the tick ran, and the driver looked for events
of the controller every 10 ms in it. **The main program need not have been alive**: the limit is in
the interrupt. So it may have been stuck from its first picture on.

**A cause for that** (*inferred*, not proved): the app listened to both external lines, and its
handler cleared the flag of the projector's only. If the flag of a line that is off gives an
interrupt too, this one never ended. The tick and USB have higher numbers, so they went on. In the
emulator such a line gives none, a *guess*. Now the other line is masked, and both flags are
cleared. The refresh of the projector itself is there with the lamp off (*seen*), and a picture
waits 25 ms for it at most (*read*). This does not explain that no picture came: the controller
takes them without the main program.

Differences from [the probe](usb-high-speed.md#on-the-camera-2026-12-30), with which receiving
worked; each is now removed, and none is proved to be the cause:

| Then | Now |
|---|---|
| One DMA of 153600 bytes; the most seen to work is 65536 | Three of 51200 |
| Each new beginning gave up a DMA that ran | Not if nothing has come |
| Endpoint 2 in interface 1 | In interface 0 |

Two more changes in the driver:

- The data of a request were lost if they came before the driver had seen its set-up packet, with
  endpoint 0 still open from the request before (*run*: one in 20 in a test).
- A refusal on endpoint 0 is ended at the next set-up packet; before, the controller was trusted to.

While it waits, the app shows the state of the reception on the screen, which does not need endpoint
0. [pictures_probe.py](../../tools/pictures_probe.py) reads the same over USB, and how far the main
program got.

## With our firmware in the flash

The app is started from the firmware's home menu, over the link. **All ways out lead back to the
firmware**, by `exec::leave()`, which starts the copy of the firmware at the end of the SDRAM.
Without a home, or if the sum of the copy is wrong, that would restart the chip, and the camera
would stay off until its power button is pressed. The app then goes to a loader instead, so that the
computer finds it.

| Way out | Taken in | In the emulator (*run*) |
|---|---|---|
| Power | The main program, which has the tick do it | The firmware |
| `remote.py leave` | The interrupt of the tick | The firmware |
| 60 s without a picture and without a request | The same | The firmware, also with a main program that hangs |
| 20 s after a panic in the middle of the USB device's work | The loop after a panic | The firmware |
| Any of them, with one byte of the copy changed | | The SDK's loader, `H92 loader` |

- The firmware comes back with its page Apps, as after any app (*run*). The link answers there. The
  power button leads to the home menu, at the second tap: the firmware takes the first after each
  start for the one that switched the camera on (*read*, `input.rs`; *run*).
- The tests that stay run the limit with 0.5 s in the place of 60: they write it into the app's
  memory, and the code is the same. The other rows were run once, and have no test now.
- The limit needs neither the main program nor the heap, but the interrupts. With those dead, the
  watchdog restarts the chip, and the camera is off.
- Before the jump, `exec::before_leaving` switches the lamp off, stops the DMA and disconnects.
- The heap ends where the copy begins (`exec::begin`), and the frames are on the heap. After the
  probe and 100 pictures the copy and its record were unchanged (*run*).

**Not seen on the camera**: any of these ways out, any picture, and high speed after a start from
our own flash, without the stock firmware's clocks
([open question](../hardware/open-questions.md)).
