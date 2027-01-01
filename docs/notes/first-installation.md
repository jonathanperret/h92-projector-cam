# The first installation of our firmware in the flash

The steps for the owner's camera, from what runs there now to [our firmware in the
flash](../../sdk/firmware/README.md#in-the-flash), and back. State on 2026-12-30: prepared, and
[gone through in the emulator](#what-the-emulator-showed) (*run*). **Step 2, the trial, is in the
camera's flash since 19:19 that day** ([what it showed](#what-the-trial-showed)). *Seen*, *read*, *run* and *inferred* are those of the [hardware
reference](../hardware/README.md).

**Each write needs the owner's go-ahead** ([AGENTS.md](../../AGENTS.md)): there are two, [the
trial](#2-the-trial-beside-the-stock-firmware) and [the installation](#3-the-installation), and one
for the way back. No step touches the security registers of the flash chip, and none puts a file on
the card.

## What the worst case is

A program with a valid header in front of it that does nothing: nothing on the screen, nothing on
USB. Then only [the needle](bootrom.md#how-it-chooses-its-mode) helps, **with the case open**
(*seen* to work, once, with the battery unplugged). It leads to the same USB mode and to [the way
back](#4-the-way-back-to-the-stock-firmware), step 3. The steps are in an order in which each of
these has as little left to go wrong as possible:

| What must work after a reset, with no stock firmware before it | Known | Tried first in |
|---|---|---|
| The BootROM loads our first stage to `0x20300000` and starts it at `0x300000` | *run* | The trial |
| The first stage reads the flash, the buttons and the cable | *run* | The trial |
| The rescue program sets up screen and USB | *run*; after the stock firmware *seen* | The trial |
| A program calls the BootROM's USB mode | *run*; an earlier way failed twice (*seen*) | RAM, then the trial |
| Our firmware sets up the whole camera | *run* | The installation; in part RAM |

After the trial, whatever fails but the first two leaves a camera that starts the stock firmware. If
the first stage does not start, the needle is needed. There is no way to try that without a write.

## 0. Files and the computer

In the main folder of the repository. The files go to `build/`, which Git ignores.

```sh
F=build/camera-flash-20261230.bin          # the camera's flash as it is: 8 MiB, read on that day
O=build/first-install; mkdir -p $O; R=sdk/target/armv4t-none-eabi/release
(cd sdk && cargo build --release -p firmware -p rescue
 cargo build --release -p h92 --example download_mode)
python3 sdk/image.py trial $O/trial.bin --flash $F
python3 sdk/image.py image $R/firmware $O/image.bin --flash $F
python3 sdk/image.py update $R/firmware $O/H92.UPD
python3 sdk/image.py rehearse $R/firmware $O/rehearse.elf
python3 sdk/image.py rehearse $R/firmware $O/rehearse-damaged-rescue.elf --damaged-rescue
python3 sdk/image.py rehearse-flash $O/rehearse-flash.elf --flash $F
cp $R/rescue $O/rescue.elf; cp $R/examples/download_mode $O/
```

- Take the camera in [the queue](../../tools/camqueue/README.md), for two hours.
- The USB-A to USB-C cable that carries data, straight to the Mac; the battery charged. Keep the Mac
  awake: `caffeinate -dims` in a terminal of its own.
- The broker **without** its option, until a step says otherwise:
  `sudo .venv/bin/python tools/gpbroker.py`
- If macOS says that a disk cannot be read: Ignore. Never Initialize.
- *Switch off* below: the button behind the hole `Reset`, which works with the cable in (*seen*).
  *Switch on*: the power button, held for 1.5 s; plugging in alone does not do it. Shorter than some
  0.8 s, and our firmware switches off again (*run*): that is no fault, hold it longer.
- Compare the flash with the copy, before anything else: step 1b does. If it differs, the camera has
  written settings or a photo since: `rescue.py save` a new copy, and make the images again from it.

## 1. From RAM, nothing written

Each starts from the stock firmware's disk: a card in, the cable in, switched on, `1b3f:8301` on
USB. After each, switch off and on. `run` is `python3 tools/run_app.py`, `rescue` is
`.venv/bin/python tools/rescue.py`, and `wf` is `python3 tools/write_flash.py`.

| | Command, and hands | Passes if | If not |
|---|---|---|---|
| **a** | `run $O/download_mode` | The screen says "2. Trial", and within 8 s the computer has `1b3f:8006`; after 20 s "3. Trial: the computer came"; 10 s later the same device again, for good. Then `wf $F` says `flash ID 85 60 17, status 0x00` and `0 sectors of 4 KiB differ` | Photograph the report, which stays for 60 s. **Stop**: without this way each repair costs opening the case |
| **b** | `run $O/rescue.elf`, `rescue status`, `rescue save build/now.bin`, `cmp build/now.bin $F`, `rescue bootrom`, then `wf $F` | The two are equal; `1b3f:8006` within some 5 s; 0 sectors differ. This is the way that the writes below take | As a |
| **c** | `run $O/rehearse.elf`, no button held | Our firmware's home menu. Go through the buttons, a photo, a video, the album, music, the clock, the projector, switching off; `.venv/bin/python tools/remote.py shot a.png` | **Stop** if the menu, the buttons or the link fail; the rest can wait for an update |
| **d** | The same, with the check mark held from "sent 90 %" until something is on the screen | "Rescue" on the screen; `rescue status` answers | **Stop**: the first stage does not see the button or the cable |
| **e** | `run $O/rehearse-damaged-rescue.elf`, check mark held the same way | `1b3f:8006`; the screen may be dark. `wf $F`: 0 sectors differ | Go on only if a passed and the reason is known |
| **f** | `run $O/rehearse-flash.elf`, power button held from "sent 90 %" for 3 s | The stock firmware starts, with its sound: the first stage reads the flash rightly | **Stop** |

**a, b, c, d and f must pass first.** c and d do not show how the screen, the buttons and USB start
on a chip that has just been reset: the stock firmware has set them up before.

## 2. The trial, beside the stock firmware

*Go-ahead 1.* `trial.bin` leaves the stock firmware whole and working. It changes the header, and
puts the first stage and the rescue program in the blank end of the flash. A start then goes through
the first stage, which starts the stock firmware, or the rescue program with the check mark held. 17
sectors, a few seconds of writing, and three reads of the whole flash of some 20 s each.

1. As in 1b, up to `1b3f:8006`. `wf $O/trial.bin` must say `17 sectors of 4 KiB differ`.
2. Stop the broker, start it with `--allow-flash-write`.
3. `wf $O/trial.bin --write`. It ends with `PASS: the flash equals the image`. **Do not touch the
   cable or the camera before that.** On any other end: [if a write stops](#if-a-write-stops).
4. Stop the broker, start it without the option.
5. Switch off, and on: the stock firmware starts as before, some tenths of a second later. **Nothing
   on the screen and no USB after 10 s: the needle**, then [the way
   back](#4-the-way-back-to-the-stock-firmware).
6. Switch off, the cable in. Hold the check mark (right, bottom), then the power button too, for 2 s
   or until the screen says "Rescue"; then let both go. `rescue status`: `whole in the flash`, and
   `not laid out for our firmware, so nothing can be written`. If the stock firmware comes instead,
   look first whether the button was held; else the button does not read after a reset: **stop**,
   and go back by 1b.
7. `rescue bootrom`: `1b3f:8006`, and `wf $O/trial.bin` finds 0 sectors that differ. If this fails
   after 1b has worked, **stop**: after the installation it is the way back.
8. Steps 5 to 7 five times, once on the battery alone for 5.

The camera can stay so. Only photos taken without a card would reach the rescue program, after 32 of
them (*read*).

## 3. The installation

*Go-ahead 2.* **What is lost**: the whole stock firmware, its settings, and the photos that it keeps
in the flash, one and a deleted one; all are in the copy. **What is kept**: the first day of the
clock.

1. From step 2.7, in `1b3f:8006`: `wf $O/image.bin` tells how many sectors differ, 1508 for these
   files.
2. The broker with `--allow-flash-write`; `wf $O/image.bin --write`. It tells its progress every 64
   sectors. By the times of the datasheet and of USB some 2 to 5 minutes (*inferred*, not
   measured). It ends with `PASS`.
3. The broker without the option.
4. Switch off. Check mark held and the cable in, switch on: "Rescue". `rescue status` says that slot
   1 and slot 2 are whole, and that slot 1 starts.
5. Switch off, take the cable out, switch on: our home menu. Then the cable: `1209:0001`.
6. With the projector's button (top left) held, switched on: the other version, which is the same.
7. The rest of 1c once more, now from the flash; the settings are still there after switching off.

## 4. The way back to the stock firmware

*Its own go-ahead.* The case stays closed if 1, 2 or 3 of these works:

1. Check mark held, the cable in, switched on: "Rescue"; `rescue bootrom`.
2. Our firmware runs: check mark held, plug in the cable; then as 1. Or
   `.venv/bin/python tools/usb_link.py leave download`.
3. In `1b3f:8006`, however it was reached: the broker with `--allow-flash-write`, then
   `wf $F --write`, some 4 to 8 minutes (*inferred*). `PASS` means equal to the copy byte for byte.
   The broker without the option; switch off and on: the stock firmware, with its settings and USB
   commands of before.
4. Nothing on USB: open the case, unplug the battery, and [the
   needle](../../dumps/README.md#getting-into-the-bootrom-seen); then 3.

## If a write stops

The header goes first and comes back last, its first word at the very end. So a write that stops
leaves a flash without a header, and the BootROM goes to `1b3f:8006` by itself. A blank header was
not tried on the camera; the needle gives the BootROM no valid header either (*seen*).

| What happened | What to do |
|---|---|
| The tool stopped with an error, `1b3f:8006` is still there | The same command again. "The command pointer is not the stock one", or a timeout at the start: switch off and on first |
| The cable came out, the computer slept, the power went | Cable in, switch off, switch on: `1b3f:8006`, with a dark screen. The same command again |
| `sector ... could not be written`, twice at the same place | A bad sector. In the header's: nothing else has changed, and the camera still comes to `1b3f:8006`, never to the stock firmware. Stop and think |
| `the flash does not equal the image` | Do not switch off; the same command again |
| No `1b3f:8006` after switching off and on, 3 times | The needle |

The camera without a header stays on with a dark screen, on its battery too, until it is switched
off (*read*, `0x39C4` and `0x37A8` of the BootROM).

## What the trial showed

On 2026-12-30, each write with the owner's go-ahead (*seen*):

1. Step 1a failed twice: the program touched the USB controller while its transceiver was off, and
   stopped. Corrected; then `1b3f:8006` came and stayed, and 0 sectors differed.
2. The first trial image: the stock firmware started through our first stage at once. The check mark
   was not recognised, three times: the compiler had left out the empty loop between two readings of
   the buttons, whose input was still rising. An image with notes in the internal RAM showed it.
3. With real waits the rescue program came, with a blank screen: two bits that the stock firmware sets
   were missing. Corrected; the final image shows "Rescue", and `rescue.py bootrom` led from there to
   `1b3f:8006`.
4. Our whole firmware, sent to RAM by that rescue program, shows its home menu: so it starts without
   the stock firmware having run since the reset.

Steps 1c to 1f were left out, by the owner's decision. The check mark needs to be held only when the
power button is pressed, not during the reset.

## The installation

On 2026-12-30, with the owner's go-ahead (*seen*): 1493 sectors differed and were written in 55 s;
the whole flash, read back, was equal to the image. The camera was then restarted from the BootROM
without its buttons ([how](bootrom.md#out-of-the-usb-mode-without-the-buttons)), and our firmware
started from the flash. With the cable in it begins with the page "Charging"; any button leads to
the home menu. Reset and power button on the battery, then with the check mark held and the cable
in, led to the home menu and to the rescue program, which found both versions whole.

## What the emulator showed

On 2026-12-30, with the tools themselves, the broker's rules, and the camera's own flash as the
start (*run*):

- Steps 1a and 1b, the trial with all its checks, the installation, a version written through the
  rescue program, and the way back: the flash was equal to the copy byte for byte, and the stock
  firmware started. No command but those of erase, program and status reached the chip.
- The supply cut, on the way there and on the way back: after the header's first word was made 0,
  after its sector was erased, in the first sector behind it, half-way, and once all but the header
  was written. Each time `1b3f:8006` came by itself; the same command then finished the work.
- With the time that the camera takes to read its flash (*seen*, at the stock firmware's divider):
  our firmware begins 0.35 s after the reset, and stays on if the power button is held for 0.8 s;
  0.74 s and 1.1 s if the newer version is damaged. The rescue program begins after 0.07 s; it came
  with the check mark held for 0.03 s, and with the power button let go after 5 ms, the cable in.
  The BootROM's own time for its copy and for the memory's set-up is not in these.
- The cable out for 3 s in the middle, the camera on by its battery: the tool stops, and after
  switching off and on the same command finishes.

**The emulator does not show**: how the chip is after a real reset (buttons, screen, USB, clocks),
other times that things take, a sector or a page that is half erased or half programmed, a supply
that sinks slowly.
