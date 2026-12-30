@ What a timer does with its preload and its count: timer F, stopped before and after. No argument.
@ Result: 1 when done, 0 when the timer is in use; the count just after a start with preload 0x8000 and count 0x1234; the count and the
@ preload read back after 0x12345678 and 0x87654321 were written.
        .include "example.inc"
        .equ    R_TIMERF_CTRL, 0xc00200a0       @ timer 5
        .equ    CTRL, 0x00
        .equ    PRELOAD, 0x08
        .equ    UPCOUNT, 0x10
example:
        ldr     r4, =R_TIMERF_CTRL
        ldr     r7, [r4, #CTRL]
        tst     r7, #1 << 13            @ running?
        bxne    lr
        ldr     r8, [r4, #PRELOAD]
        ldr     r9, [r4, #UPCOUNT]
        mov     r0, #0x8000
        str     r0, [r4, #PRELOAD]
        ldr     r0, =0x1234
        str     r0, [r4, #UPCOUNT]      @ another value in the count
        ldr     r0, =0x2064             @ run, source B 6 (always on), source A 4 (4096 Hz)
        str     r0, [r4, #CTRL]         @ start
        ldr     r0, [r4, #UPCOUNT]      @ 0x8000 or 0x1234?
        str     r0, [r5, #4]
        mov     r0, #0
        str     r0, [r4, #CTRL]
        ldr     r0, =0x12345678
        str     r0, [r4, #UPCOUNT]
        ldr     r0, [r4, #UPCOUNT]
        str     r0, [r5, #8]
        ldr     r0, =0x87654321
        str     r0, [r4, #PRELOAD]
        ldr     r0, [r4, #PRELOAD]
        str     r0, [r5, #12]
        str     r8, [r4, #PRELOAD]
        str     r9, [r4, #UPCOUNT]
        str     r7, [r4, #CTRL]
        mov     r0, #1
        str     r0, [r5]
        bx      lr
        .ltorg
