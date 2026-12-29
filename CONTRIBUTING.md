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
