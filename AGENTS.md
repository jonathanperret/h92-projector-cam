# H92 projector camera: rules for every session

Start with [README.md](README.md), then [docs/notes/next-steps.md](docs/notes/next-steps.md).

- **Nothing is written to the camera's flash without the owner's explicit go-ahead, each time.**
  Until the stock firmware's updater is understood, that includes giving the camera a card with a
  file in its root folder that the stock firmware could take for an update.
- [vision-print-cam](https://github.com/jonathanperret/vision-print-cam) and
  [k27-print-cam](https://github.com/jonathanperret/k27-print-cam) are similar projects on two
  print cameras, with their own processors: a source of ideas for methods, tools and Rust code.
  Nothing known about those cameras is assumed to hold for this one.
  Add no other links to those projects: when something there is useful here, copy the information
  into these notes, and say where it comes from.
- **Guides and journal are kept apart** ([which file is which](CONTRIBUTING.md#documentation)). The
  guides and the main README never mention the owner, a date of our work, or how a fact was found.
- Each fact in the research notes and the hardware reference says how it is known: *seen* on the
  camera, *read* in the code of a dump, read on a named web page, or *inferred*. Keep it so, and
  correct a note when it proves wrong. Check in the dumps or on the camera rather than from memory.
- The [hardware reference](docs/hardware/README.md) holds what is known of the chip and the board.
  What the stock firmware does with them is mentioned there only in passing, and always clearly as
  the stock firmware's; the rest goes into [docs/notes/firmware.md](docs/notes/firmware.md). **It
  reads like a manufacturer's reference, and never mentions our code, drivers, tools or emulator**;
  only the assembly examples are part of it ([rule, and where the rest
  goes](CONTRIBUTING.md#documentation)). **Keep it in sync with the emulator, always**: a hardware
  fact learned or corrected goes into both in the same piece of work.
  **Check every unknown on the camera itself**: a run in the emulator proves nothing about the
  hardware. List it in [open-questions.md](docs/hardware/open-questions.md) with its test until that
  is done.
- Name registers as existing documentation does (datasheet, the Generalplus SDK) whenever it has a
  name; [how](docs/hardware/README.md#how-things-are-written). Ours only otherwise. Write
  hexadecimal numbers with `0x`, always.
- **One session at a time has the camera.** Before any USB contact with it, its card's disk
  included, take your turn with `tools/camqueue/camqueue.py`, and give it back after; no other tool
  checks. How: [tools/camqueue/README.md](tools/camqueue/README.md).
- The camera is on the owner's bench: ask them to press, plug or open things, on the queue's page
  too (`camqueue.py ask`). **Never leave a request lingering there**: take it down as soon as it
  is done or no longer holds, before anything else, and check the page before you end your turn.
- Follow [CONTRIBUTING.md](CONTRIBUTING.md) when changing anything, and check that its pre-commit
  hook is enabled before you commit.
- **Commit your work as you go**, without waiting to be asked: one commit for each finished step,
  with its notes. Stage your own files by name, never with `git add -A`: other sessions may have
  uncommitted work in the same tree. Push only when the owner asks.
- While you work on an app, run only its own tests, **15 seconds in all**. Over that, stop them and
  cut or speed up; only then ask the owner for more ([rule](CONTRIBUTING.md#tests)). Tell your
  subagents.
- No large end-to-end test for a bug that was hard to reproduce: put the bug back, see whether the
  tests that exist find it, and only then add a small one of its cause ([rule](CONTRIBUTING.md#tests)).
- Before a push run `tools/check.py`, not the whole suites:
  [they run on GitHub afterwards](CONTRIBUTING.md#tests), and hold nothing up.
- Write "the stock firmware", never only "the firmware", for the one the camera is sold with.
- Never write only "the SDK", in documents, comments, messages or answers: say whose. **The H92
  SDK** is ours, in [sdk/](sdk/README.md); **the Generalplus SDK** is the chip maker's
  ([about it](docs/hardware/README.md#the-generalplus-sdk)).
- Write in neutral, standard technical terms, never an everyday paraphrase: "frame", not "picture";
  "peripheral", not "block". For the hardware reference, follow
  [its writing rules](CONTRIBUTING.md#documentation) and
  [glossary](docs/hardware/README.md#glossary). Lines are at most 100 columns, but for tables and
  links.
