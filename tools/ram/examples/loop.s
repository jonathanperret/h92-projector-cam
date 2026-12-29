@ Speed of the CPU with the cache and without: the same loop of two instructions, at its address and through 0xA0000000.
@ Argument: turns of the loop, 1 to 2000. Result: 1 when done, 0 when timer F is in use; cycles with the cache; cycles without; R_CACHE_CTRL.
        .include "example.inc"
        .equ    R_CACHE_CTRL, 0xff000000
        .equ    R_TIMERF_CTRL, 0xc00200a0       @ timer 5
        .equ    CTRL, 0x00
        .equ    PRELOAD, 0x08
        .equ    UPCOUNT, 0x10
example:
        ldr     r4, =R_TIMERF_CTRL
        ldr     r7, [r4, #CTRL]
        tst     r7, #1 << 13            @ running?
        bxne    lr
        push    {lr}
        ldr     r8, [r4, #PRELOAD]
        mov     r0, #0
        str     r0, [r4, #PRELOAD]
        irq_off r11
        adr     r9, count
        mov     r0, r6                  @ once for nothing, to have the loop in the cache
        mov     lr, pc
        bx      r9
        bl      time
        str     r0, [r5, #4]
        orr     r9, r9, #UNCACHED
        bl      time
        str     r0, [r5, #8]
        irq_back r11
        str     r8, [r4, #PRELOAD]
        str     r7, [r4, #CTRL]
        ldr     r0, =R_CACHE_CTRL
        ldr     r0, [r0]
        str     r0, [r5, #12]
        mov     r0, #1
        str     r0, [r5]
        pop     {lr}
        bx      lr
time:   mov     r10, lr                 @ cycles that the loop at r9 takes
        mov     r0, #0
        str     r0, [r4, #CTRL]
        str     r0, [r4, #UPCOUNT]
        ldr     r0, =0x2060             @ run, source B 6 (always on), source A 0 (clock / 2)
        str     r0, [r4, #CTRL]
        ldr     r2, [r4, #UPCOUNT]
        mov     r0, r6
        mov     lr, pc
        bx      r9
        ldr     r0, [r4, #UPCOUNT]
        sub     r0, r0, r2
        lsl     r0, r0, #1
        mov     r1, #0
        str     r1, [r4, #CTRL]
        bx      r10
        .ltorg
        .balign 16
count:  subs    r0, r0, #1
        bne     count
        bx      lr
