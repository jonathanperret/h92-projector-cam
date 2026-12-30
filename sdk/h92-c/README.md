# The SDK for programs in C

```c
#include <h92.h>

int main(void) {
    h92_clear(H92_RGB(0, 0, 255));
    h92_text(20, 20, "Hello!", 0xFFFF, true);
    h92_show();
    while (h92_key_wait() != H92_KEY_OK) {}
}
```

When `main` returns, whoever started the program comes back: the [launcher](../README.md#the-launcher),
or the camera restarts. Holding the power key for 3 seconds does the same.

[include/h92.h](include/h92.h) has it all, with what each function does. To build and run:
[build.py](build.py), whose first lines list its options. The first program to try is
[examples/hello.c](examples/hello.c).

**Without sound**: with `--mute` the app runs as usual, but the loudspeaker stays silent, whatever the
app asks for ([more](../README.md#without-sound)).

**For the launcher**, `H92_ABOUT("Snake");` in one source file gives the app a title, and
`H92_ABOUT_ICON` an icon too.

## The C library

There is no full C library, only what the headers in [include](include) list: `string.h`,
`strings.h`, `stdlib.h`, `ctype.h`, `assert.h`, and printing from `stdio.h`; no `fopen`, no `errno`,
no `math.h`. Files of the memory card have functions of their own in `h92.h`. `stdint.h`, `stddef.h`, `stdarg.h`, `limits.h` and the like come with clang.

## With another build system

1. `cargo build --release -p h92-c`, in the folder `sdk`, makes
   `target/armv4t-none-eabi/release/libh92_c.a`.
2. Compile with `clang --target=armv4t-none-eabi -mcpu=arm7tdmi -nostdlibinc -I h92-c/include`.
3. Link with an LLVM linker, `rust-lld -flavor gnu` or `ld.lld`:
   `--gc-sections -T h92/link.x -o app.elf *.o libh92_c.a`. The linker script puts the start-up code
   first; nothing else is needed.

C++ is not supported: nothing calls the constructors of global objects.

## For those who change it

The functions are in [src](src), in Rust: they check their arguments where it is cheap and hand over
to the crate [h92](../h92). What the crate gains gets its functions here, a source file for each
subject, and its part of `h92.h`. Nothing unwinds into C: a panic shows its message and stops.
[tests/selftest.c](tests/selftest.c) checks the calls between the two languages, in the emulator:
`cd sdk/tests && cargo test --test c`.
