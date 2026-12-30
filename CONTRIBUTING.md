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
- A finding goes into the notes first. If it changes what a user should do, update the guide too, in
  the same piece of work.
