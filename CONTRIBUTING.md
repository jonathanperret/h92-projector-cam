# Contributing

## After cloning

```bash
git config core.hooksPath .githooks   # once per clone; its worktrees share the setting
```

This enables the [pre-commit hook](.githooks/pre-commit), which refuses a commit that touches Rust
code if rustfmt or clippy complains about it. Git does not enable hooks by itself, and gives no
warning when they are off.

## Rust

- Code must pass rustfmt and have no clippy warnings. The hook checks both; do not skip it.
- Give each new crate the `[lints.clippy]` table of [emulator/Cargo.toml](emulator/Cargo.toml).
- Suppress a lint only on a single item, with `#[allow(...)]` and a comment saying why.

## Tests

While you work on an app, run only that app's own tests. They have **15 seconds in all**, once
built:

- Most are unit tests of the app's logic, without the emulator. One or two run the app from start to
  finish in the emulator.
- No test waits for a real time limit: it sets a much shorter one.
- Run them with a timeout. If they take longer, stop them, then cut a test or make it faster. If
  something still seems to justify more time, ask the owner before you extend the budget.

**A bug that was hard to reproduce does not get a large end-to-end test.** Once its cause is known,
test the cause, in the smallest place that shows it:

- First put the bug back and run the tests that exist. If they fail, add nothing.
- If they pass because the emulator lets the mistake through, make the emulator report it: every test
  that is there then looks for it.
- Otherwise add one small test of the cause alone, without the circumstances in which the bug was
  found.

Commit, then run the short check before each push. It takes less than a minute once the builds are
warm:

```bash
python3 tools/check.py
```

It looks for private details and for positions in photos, and runs rustfmt and the essential tests of
what the commits change. [All tests](.github/workflows/tests.yml) run on GitHub after the push. They
do not hold up a push or the publication of the pages: correct a failure there in a later push.
A run with a failure shows as failed. This prints what failed in the latest finished run:

```bash
gh run view --log-failed "$(gh run list -w tests.yml -s completed -L 1 --json databaseId -q '.[].databaseId')"
```

## Documentation

| Kind | Where | What it holds |
|---|---|---|
| Guides, for users of the camera | [README.md](README.md), the files directly in [docs/](docs/) | What is true now and what to do, in plain instructions |
| Reference, for programmers | [docs/hardware/](docs/hardware/README.md), [emulator/README.md](emulator/README.md) | What is known now, each fact marked with how it is known |
| Research notes, the journal | [docs/notes/](docs/notes/), [dumps/README.md](dumps/README.md) | What was tried and when, by whom, with what result |

[mdBook](https://rust-lang.github.io/mdBook/) turns the hardware reference into
[web pages](https://code.jonathanperret.net/h92-projector-cam/reference/), published again at each
push that changes it. `mdbook serve docs/site` shows them on your computer. List each page in
[SUMMARY.md](docs/hardware/SUMMARY.md): a page that is not there, or a link to a missing file, is an
error and stops the publication.

- A guide does not mention the owner, a date of our work, past events or how a fact was found, and
  has no *seen*, *read* or *inferred* marks. If something is uncertain and matters to the reader,
  say so in plain words ("most likely").
- **The hardware reference reads like a manufacturer's.** It never mentions our code, drivers, tools
  or emulator, nor the story of a test: what they showed is stated as a fact of the hardware. The
  [assembly examples](docs/hardware/examples.md) belong to it, as they depend on none of our
  drivers. The stock firmware may be named, as the source of much of it. The rest has its own
  places:
  - what the emulator models, and its guesses: [emulator/hardware.md](emulator/hardware.md)
  - how to run the examples: [their README](tools/ram/examples/README.md)
  - our own software: beside it, or [our-software.md](docs/notes/our-software.md)
- **The reference uses the standard technical term**, never an everyday paraphrase: "frame" and
  "frames per second", not "picture" and "pictures a second"; "peripheral", not "block"; "rotate by
  90°", not "a quarter turn"; "polling", not "reading in a loop". The
  [glossary](docs/hardware/README.md#glossary) says which term these pages use where there are
  several. The reader is a programmer who knows other microcontrollers.
- **A register is written with its name and its offset** where a paragraph, a table row or a list of
  steps first names it, `R_TFT2_CTRL` (+0x2C0), then with the name alone. One without a name keeps
  its offset. What is done to it is said exactly:
  [the wording](docs/hardware/README.md#how-things-are-written).
- **A table cell reads on its own.** First the role of the register, as a sentence; then each field
  as "Bit 19: …" or "Bits 3:1: …", with what it does or what its values mean. Not "Interrupt enable;
  bit 19 frame sent", but "Interrupt enable: 1 in a bit enables its interrupt, 0 disables it. Bit
  19: end of frame, raised when the whole frame has been sent". For an enable, a flag or a status
  bit, always say which value means what, after checking it; if it is not known, say so.
- **Name the subject of each sentence**: no "they", "it" or "this" that refers to something in
  another sentence. State what the hardware does, or what to write to it, not what a routine of the
  stock firmware does or fails to do.
- **A page starts with what the hardware is and does**, then the registers, then the sequences, as
  numbered steps with every value. Addresses in the stock firmware's code go in the "Sources" line
  at the foot of the page, each with what it shows, not in the text.
- **The reference is not a tutorial.** A page describes its own peripheral. It does not advise on how
  to design a program, nor survey what other peripherals could do for the same purpose: such a list
  is never complete.
- **Each fact has one home** in the reference; other pages link to it. A page holds the latest state
  only: replace what was wrong or open, instead of adding to it.
- **The reference and the emulator are kept in sync**: a hardware fact learned or corrected goes
  into both in the same piece of work. When they disagree, settle it on the camera.
- Everything in the reference not marked *seen* is to be checked on the camera. Its test is in
  [open-questions.md](docs/hardware/open-questions.md); the answer moves to its page.
- A finding goes into the notes first. If it changes what a user should do, update the guide too, in
  the same piece of work.
