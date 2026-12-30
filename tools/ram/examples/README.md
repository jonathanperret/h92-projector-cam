# Running the examples

The programs of [the hardware reference](../../../docs/hardware/examples.md), which describes them
and holds the camera's results. An example counts as checked only once it ran in the emulator and on
the camera, from the same file, with both results recorded.

## To run them

In the emulator: `cargo test --release --test examples -- --nocapture`, in
[emulator](../../../emulator) ([the test](../../../emulator/tests/examples.rs)).

On the camera, in disk mode with the USB patch and the broker running
([firmware.md](../../../docs/notes/firmware.md#running-our-own-code-from-ram)), once it is
[your turn](../../camqueue/README.md):

```sh
python3 tools/examples.py --look       # only reads
python3 tools/examples.py              # all of them; or name some: clock adc
python3 tools/examples.py sensor       # runs only when named
python3 tools/examples.py projector    # the same; lights the lamp: keep eyes away from the lens
python3 tools/examples.py backlight    # the same; the screen goes dark for 2 s, three times
python3 tools/examples.py alternate    # the same; lights the lamp: keep eyes away from the lens
python3 tools/examples.py tone         # the same; a soft sound for half a second
python3 tools/examples.py handler      # the same; an interrupt routine for a quarter of a second
python3 tools/examples.py pace         # the same; slows both panels for some seconds
python3 tools/examples.py rtcbits      # the same; stops the clock for some seconds, corrects it
python3 tools/examples.py timers       # the same; free timers and time bases, some seconds
python3 tools/examples.py --owner-there irqs        # stay beside the camera: could hang
python3 tools/examples.py extrtc       # the same; only reads; --save=FILE keeps what it read
python3 tools/examples.py --owner-there alarmflags  # the same: could go off
python3 tools/examples.py --owner-there pllen       # the same: could hang
python3 tools/examples.py cache cost   # the same; the first opens the cache's tags
python3 tools/examples.py replace      # the same
python3 tools/examples.py single tags counters cost2 buffer window  # more on the cache
python3 tools/examples.py sram writeback flashcache lock            # the same
python3 tools/examples.py readahead    # the same; only reads the flash, two words at a time
python3 tools/examples.py readahead2   # the same; how far the controller reads on
python3 tools/tear.py                  # tear: 3 rounds of 8 s to watch; --projector for its panel
python3 tools/ram/build.py             # after a change in a .s file
```

[examples.py](../../examples.py) loads an example, calls it over USB, prints the results, and puts
the memory back. [tear.py](../../tear.py) shows its three rounds in an order that it does not tell.
For `sensor` it first switches on the clock, then the image processor's input, then MIPI, until the
sensor answers, and puts them back. To project a picture of our own:

```sh
python3 tools/screen.py 1 && python3 tools/examples.py projector
```

What a power-off leaves in the power unit; the comparison says which registers the stock firmware
writes at each start, and which the BootROM fills after a loss:

```sh
python3 tools/examples.py extrtc --save=before.json
python3 tools/examples.py extrtc --compare=before.json    # after it
```

## Results in the emulator

"The same" means the same as on the camera.

| Example | In the emulator |
|---|---|
| [clock](../../../docs/hardware/examples.md#clock-how-fast-is-the-cpu) | 144 MHz |
| [timer](../../../docs/hardware/examples.md#timer-preload-and-count) | The same, corrected after the camera |
| [loop](../../../docs/hardware/examples.md#loop-with-the-cache-and-without) | 4010 cycles with the cache, 68906 without: the second set by the camera |
| [adc](../../../docs/hardware/examples.md#adc-buttons-and-battery) | 512, a guess |
| [dma](../../../docs/hardware/examples.md#dma-a-copy-and-the-cache) | The same |
| [rtc](../../../docs/hardware/examples.md#rtc-the-time-of-day) | Beside the stock firmware, switched on at 01:11:41: 01:11:43, then 01:11:48 after 5.0 s |
| [rtcbits](../../../docs/hardware/examples.md#rtcbits-what-runs-the-real-time-clock) | The same |
| [extrtc](../../../docs/hardware/examples.md#extrtc-the-power-units-registers) | The registers as the emulator has them, mostly plain memory; the words at `0xC0150000` are not modelled |
| [alarmflags](../../../docs/hardware/examples.md#alarmflags-the-alarms-flag) | A 0 clears the flag, a 1 leaves it, an alarm already past does not ring; the alarm comes on time |
| [wake](../../../docs/hardware/examples.md#wake-an-alarm-left-on) | The alarm starts the camera; the stock firmware switches it off again, with nothing lit |
| [pllen](../../../docs/hardware/examples.md#pllen-bit-15-of-r_system_pllen) | The same |
| [square](../../../docs/hardware/examples.md#square-draw-on-the-screen) | The same, corrected after the camera |
| [turn](../../../docs/hardware/examples.md#turn-rotate-an-image) | The same, corrected after the camera; 1792 to 2560 cycles |
| [refresh](../../../docs/hardware/examples.md#refresh-the-panels-refresh-rate) | 47.9 Hz, one of the rates of the camera; a second start is ignored |
| [lines](../../../docs/hardware/examples.md#lines-the-external-interrupt-lines) | The same, corrected after the camera |
| [handler](../../../docs/hardware/examples.md#handler-an-interrupt-at-each-projector-refresh) | One interrupt for each rise, 11 or 12, the pin at 1 |
| [pace](../../../docs/hardware/examples.md#pace-the-panels-refresh-rate) | The bytes sent, all shown on the pins, and 47.9 and 45.1 Hz; the rates do not change |
| [timers](../../../docs/hardware/examples.md#timers-source-b-width-time-bases-which-irq) | The same, corrected after the camera |
| [panel](../../../docs/hardware/examples.md#panel-counting-the-projectors-refreshes) | The same, corrected after the camera |
| [tear](../../../docs/hardware/examples.md#tear-a-moving-bar) | The sequence only: tearing is not modelled |
| [tone](../../../docs/hardware/examples.md#tone-a-sound) | 8000 samples, each as computed, at 16000 a second |
| [sprite](../../../docs/hardware/examples.md#sprite-a-small-image-into-a-larger-one) | Its sequence only: rectangles are not modelled yet |
| [invalidate](../../../docs/hardware/examples.md#invalidate-see-what-dma-wrote) | The same, but 1024 of 1024 |
| [cache](../../../docs/hardware/examples.md#cache-how-it-works) | The same, corrected after the camera, but for the counters |
| [replace](../../../docs/hardware/examples.md#replace-which-way-a-line-fill-replaces) | The same, corrected after the camera |
| [cost](../../../docs/hardware/examples.md#cost-of-an-access) | The same less 1 cycle for each load and 3 for the multiplication; 6 a turn for the empty loop |
| [single, tags, writeback, lock](../../../docs/hardware/examples.md#the-cache-more-of-it) | The same, corrected after the camera |
| [cost2, window, sram, flashcache](../../../docs/hardware/examples.md#the-cache-more-of-it) | The same costs, less 1 cycle for each load, but for the flash, which is not modelled as slow |
| [readahead](../../../docs/hardware/examples.md#readahead-the-flash-after-a-first-word) | The addresses and the waits, each checked; the flash is not modelled as slow |
| [readahead2](../../../docs/hardware/examples.md#readahead2-how-far-and-how-far-apart) | The addresses and the waits, each checked; the flash is not modelled as slow |
| [counters, buffer](../../../docs/hardware/examples.md#the-cache-more-of-it) | Neither has a model |
| [sensor](../../../docs/hardware/examples.md#sensor-which-image-sensor-is-it) | The same, corrected after the camera |
| [projector](../../../docs/hardware/examples.md#projector-lamp-and-fan) | `IOC6` at 1 for 0.2000 s, then 1.0000 s |
| [backlight](../../../docs/hardware/examples.md#backlight-the-screens-light) | `IOC5` at 0, then at 1 again |
| [alternate](../../../docs/hardware/examples.md#alternate-screen-and-projection-in-turn) | `IOC5` and `IOC6` change together |
