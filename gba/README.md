# Game Boy Advance

Plays Game Boy Advance games from the card on the camera and its projector, with sound and saved
games. It is [gpSP](https://github.com/libretro/gpsp) on the [H92 SDK for C](../sdk/h92-c).

**It runs on the camera and in the [emulator](../emulator).**

⚠️ **A build older than commit `05d5df1` damages the card when it saves a game**, and files can be
lost. Build again, and replace the app on your card.

## To play

Games are files `NAME.gba`. None comes with the program, and none is in this repository. There are
free ones, such as [Blind Jump](https://github.com/evanbowman/blind-jump-portable),
[Skyland](https://github.com/evanbowman/skyland-gba),
[sym_merged](https://github.com/copyrat90/sym_merged) and
[HEXES](https://github.com/EigenlightArts/HEXES): the file is among their releases.

Build the program and copy it with the games to the card, in this computer's card reader, from the
repository's main folder. It takes what the H92 SDK for C takes; `/Volumes/CARD` is the card's
folder:

```sh
python3 gba/build.py
python3 sdk/install.py /Volumes/CARD gba/build/gba.elf
python3 sdk/install.py /Volumes/CARD --folder ROMS/GBA game.gba another.gba
```

The program goes to the folder `APPS`, the games to `ROMS/GBA`, and "GBA games" is then in the
camera's [launcher](../sdk/README.md#the-launcher). With the games on the card, the program can also be sent
to the camera without the launcher, or run in the emulator:

```sh
python3 gba/build.py --run --camera                 # on the camera
python3 gba/build.py --run --card-file game.gba     # in the emulator's window
# in the emulator, only the picture at the end; button 1 is OK
python3 gba/build.py --run --card-file game.gba --press 72M:1:7M --limit 700M --screen a.ppm
```

The emulator's window keeps [its card](../emulator/README.md#the-windows-card), with the games and
what they saved, from run to run: `--card-file` is needed only the first time.

It starts with a list of the games. Projector and Left choose one, OK starts it.

| Key | In the game |
|---|---|
| Projector, Left | Up, down |
| Shutter, Right | Left, right |
| OK | A |
| Power | B |
| Projector and Left together | Stops the game and shows a menu |
| Power, 3 s | Ends the program: back to the launcher, or the camera restarts |

The next key after Projector and Left does this:

| Key | In the menu |
|---|---|
| OK | Start |
| Projector | Select |
| Left | L |
| Right | R |
| Shutter | Back to the game |
| Power | Ends the program |
| Projector and Left together again | A second menu: OK saves the state, Right loads it |
| Power and Projector together | Projector on or off; the menu stays |

In other programs Power and Projector switch the projector at any time. Here they are B and up while
a game plays, which games need together, so they do it only in the menu and in the list of games.

Start, Select, L and R stay down in the game for as long as the key is held.

The camera sees two keys at a time, and Power with them: two directions, or one with A, and B with
any of these. A game that needs B held for 3 seconds ends: where B is for running, let it go now and
then. Games that need L or R in the middle of the action are awkward, since the menu stops them each
time. Those that wait for the player, and those that need only the directions, A and B, suit the
camera best.

What a game saves is written to `ROMS/GBA/NAME.sav`, half a second after the game has written it, and
when the menu opens. So wait for a second after saving before you hold Power or switch the camera
off.
The file has the format of other emulators: 32, 64 or 128 KiB, or 512 bytes or 8 KiB for EEPROM.

A state is the whole console at one moment, to go on from there later, wherever the game is. Each
game has one, `ROMS/GBA/NAME.state`, about 400 KiB; saving again replaces it. The program refuses a
damaged file and a state of another cartridge, and the game then goes on as it was. What the game
itself saved, in `NAME.sav`, is not in the state and stays as it is when one is loaded. A
cartridge's clock goes on from the time of the state. States of other emulators do not work here,
nor these there, and a later version of this program may refuse them: use the game's own way to
save for what must last.

## What is missing

- Some games that save to RAM never get past a white, silent screen. The cause is not known; other
  games with such saves work. Most games start: of 21 of 4 to 32 MiB, 19 do, with correct pictures.
- Cheats, and all that joins two consoles. Tilt sensors and the like.
- Speed in heavy games: below.
- The emulated console is not exact to the clock cycle, and a few games depend on that. A write of
  16 or 32 bits to a cartridge's RAM, which has 8, does nothing. Reading the BIOS gives other values
  than on the console.
- A cartridge of up to 4 MiB is held in memory, if the program was started from our firmware in the
  flash or without a menu; the launcher as an app leaves a little less. A larger one, up to 32 MiB,
  is read from the card piece by piece while it plays, with short stops when a new scene begins.
- Of the saves, those in RAM and in flash are tested, those in EEPROM are not; nor is a cartridge's
  clock.

## Speed

While a game plays, the processor runs at 157.5 MHz, **more than the 144 MHz that the chip's
datasheet allows**: not every camera need work so. It is back at 144 MHz in the menu, while the card
is used, and after the game. A game that is read from the card piece by piece plays at 144 MHz.

The console shows 59.7 pictures a second, the camera's screen takes 49.8. When time is short,
pictures are left out, but four in a row at most; if that is not enough, the game slows down.

Time for one of the game's pictures, in ms, in the emulator, with the number of pictures shown a
second. 16.7 ms are available. "Engine" is everything that belongs to the console: processor,
picture, sound. These were measured when the program still enlarged the picture, which took 2.9 ms
more for each one shown; now it does not, so expect a little more than this.

| Game and scene | Engine | Shown a second | Pace |
|---|---|---|---|
| HEXES, playing | 9.6 | 48 | full |
| sym_merged, playing | 14.1 | 47 | full |
| Blind Jump, the flight at the start | 15.1 | 29 | full |
| Skyland 2022.1.7.0, the map | 18.1 | 12 | 88 % |
| Skyland beta 2026.12.29.0, 27 MB, the title | 17.1 | 33 | 88 %, with stops of up to 0.16 s to read from the card |

These are from a version of the emulator that counts the ARM7TDMI's cycles by its datasheet, with
the cache and the memory's delays as in the emulator of this repository. That one counts two cycles
for every instruction, and gives 11.0, 13.7, 14.4, 19.3 and 17.2 ms. Neither has the
screen's own use of the memory, so expect a camera to be slower.

The older Skyland is a hard case: it changes the picture at each line and has all four timers
running.

Many larger games are too slow in their heavy scenes: races on a tilted plane, video over the whole
screen and scenes with many layers run at 64 to 86 % of the console's pace in the emulator, with 10
to 12 pictures shown a second. The time goes to many things, none of them much larger than the
others: the game's translated code takes 10 to 33 %. In one game the translation itself takes a
quarter; the cause is not known.

## Licence and origin

**All of this folder is under the GNU General Public License, version 2 or later**, but for what
[LICENSE](LICENSE) names. The MIT licence of the rest of the repository does not apply here.

**A built program**, `gba.elf`, holds this folder's code and the H92 SDK's. The H92 SDK's code is
under the MIT licence, which allows this, but the file as a whole is under the GPL. Who gives it to
others must also give, or offer, the complete source code it was built from, this folder and the H92
SDK, under the GPL's terms, and keep the licence notices of both.

**Nintendo's BIOS is not here and is not needed.** The program holds the free replacement that
comes with gpSP, by Normmatt and the VBA-M team, with its [source](engine/bios).

| Folder | What it is |
|---|---|
| [engine](engine) | gpSP at commit `e887ade1761fbd7622ad0f41e7966741b8e7e8ba` of <https://github.com/libretro/gpsp>, without the parts for other processors and systems. What was changed is marked "Changed for the H92 port" or is under `#ifdef H92` |
| [port](port) | The camera's side, new |
| [test](test) | A cartridge that tests the program, new |
| [play](play) | Plays a game in the emulator from a script and measures it, new |

## Why gpSP

The camera's processor is an ARM7TDMI like the console's, at 144 MHz instead of 16.8. That is not
enough for an interpreter: it would have eight and a half cycles for each of the console's, for
the picture and the sound too. The game's code cannot simply run as it is either: its addresses are
those of the console's memories, and no way is known to make the camera's memory appear there. So
the code has to be translated while it runs.

gpSP does that, from ARM to ARM, and has the rest too: pages of large cartridges from a file,
detection of loops that only wait, a fast picture, sound, the kinds of saves, and a free BIOS. A
program written anew would need all of it, translator included, before its first game ran, and would
not have been tried with many games. The price is the GPL, hence this folder.

gpSP's translator for ARM was already meant for old processors as well. Two instructions had to go
which came after ARMv4T, `BLX` and `CLZ`.

## For those who change it

- Changed in the engine: no `BLX` and `CLZ`; smaller tables and buffers, to fit into 8 MiB; one
  block of memory for the cartridge, as large as what is left; `plat_poll` called four times a
  picture, because the camera's keys must be looked at every few milliseconds; a timer that only
  paces the sound does not stop the processor for each sample. Block transfers with the base
  register in the list or with an empty list, and stores of the base register with write-back, do
  as on an ARM7TDMI.
- Loops that wait: the engine finds the short ones by itself, and `gba_over.h` lists addresses of
  others. The translator only looks at such an address where the game branches, so the start of a
  loop did nothing there. `FLAGS_WAIT_LOOP` marks an entry whose address is the start of a loop, in
  Thumb code, that waits for an interrupt and looks at nothing else that changes by itself
  (`update_gba_wait` in `cpu.c`). The loop then runs once after each interrupt and once per
  picture, and time goes on to the next interrupt without it. Check such a loop in the game's code
  before marking it: one that waits for a timer or a line of the picture would miss it.
- HBlank interrupts: a game that changes the picture at one line, for a dialogue box for example, may
  ask for an interrupt at all 228 and do nothing in most. `hblank_games` in `cpu.c` lists handlers
  whose code shows in which lines they do something; the interrupts of the other lines are left
  out. An entry holds for one version of a game, and for these handlers only.
- [port/files.c](port/files.c): the games, their saves, and the memory for the cartridge.
- [port/screen.c](port/screen.c) puts the picture in the middle of the screen in its own size,
  240 x 160. The chip's image converter turns it by 90 degrees while the engine goes on.
- [port/state.c](port/state.c): save states. There is no memory left for one, so it lies where the
  translated code is, which is translated again afterwards. If what the engine writes into a state
  changes its meaning, raise `GBA_STATE_VERSION`.
- [port/keys.c](port/keys.c): keys and menus. [port/sound_h92.c](port/sound_h92.c): sound, one
  channel, 16384 samples a second. A slow game's sound is played slower, with a lower
  pitch, rather than with gaps.
- `cargo test --release --test gba`, in [sdk/tests](../sdk/tests), builds the program and the
  cartridge in [test](test), and tries it all in the emulator from the launcher and back.
- With `GBA_TESTS=/path/to/gba-tests`, a copy of
  [jsmolka's tests](https://github.com/jsmolka/gba-tests), it also runs those for the processor and
  the memories. They are not in this repository because their header holds Nintendo's logo.

- [play](play) tries a game in the emulator without a hand on the keys:

  ```sh
  python3 gba/build.py
  cd gba/play
  cargo run --release -- ../build/gba.elf game.gba /tmp/game w8 p S w3 A*3/2 p RA:1 p
  ```

  This waits for 8 s, takes a picture, presses Start, waits, presses A three times and so on;
  without arguments it lists the steps. It writes the pictures and the saved game, and prints the
  pace, the sound's peak and the functions that take the most time. `--sav` gives the game a saved
  one to begin with, `--date` sets the clock. The step `save` writes the state to `/tmp/game.state`,
  and `--state /tmp/game.state` lets a later run begin there: the way to measure one scene without
  playing up to it each time. The keys are pressed whatever the screen shows, so
  look at the pictures: a run without an error does not mean that the game works. With `--live
  FOLDER`, `python3 gba/play/watch.py FOLDER` shows the screens of running games in the browser.

The icon was drawn for this port.
