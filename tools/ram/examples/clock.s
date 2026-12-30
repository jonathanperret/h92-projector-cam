@ CPU clock: timer F, at clock / 256, against timer G on one of the slow clocks. Argument: source A of timer G, 2, 3 or 4.
@ Result: 1 when done, 0 when a timer is in use, 2 when timer G does not count; ticks of G; ticks of F; R_SYSTEM_PLLEN.
        .include "example.inc"
        .equ    R_SYSTEM_PLLEN, 0xd000005c
        .equ    R_TIMERF_CTRL, 0xc00200a0       @ timer 5; timer G, 6, is at +0x20
        .equ    CTRL, 0x00
        .equ    PRELOAD, 0x08
        .equ    UPCOUNT, 0x10
        .equ    G, 0x20
example:
        ldr     r0, =R_SYSTEM_PLLEN
        ldr     r0, [r0]
        str     r0, [r5, #12]
        ldr     r4, =R_TIMERF_CTRL
        ldr     r0, [r4, #CTRL]
        ldr     r1, [r4, #G + CTRL]
        orr     r2, r0, r1
        tst     r2, #1 << 13            @ running?
        bxne    lr
        ldr     r2, [r4, #PRELOAD]
        ldr     r3, [r4, #G + PRELOAD]
        push    {r0-r3}
        mov     r0, #0
        str     r0, [r4, #PRELOAD]
        str     r0, [r4, #G + PRELOAD]
        irq_off r11
        ldr     r0, =0x2061             @ run, source B 6 (always on), source A 1 (clock / 256)
        str     r0, [r4, #CTRL]         @ start timer F
        bic     r0, r0, #15
        orr     r0, r0, r6              @ the same, but source A from the argument
        str     r0, [r4, #G + CTRL]     @ start timer G
        adr     r1, ticks
        ldrb    r7, [r1, r6]
        add     r7, r7, #1              @ ticks of G to wait for: 1/128 s
        mov     r2, #0x40000            @ reads of G, at most
        ldr     r8, [r4, #G + UPCOUNT]
edge:   ldr     r9, [r4, #G + UPCOUNT]
        cmp     r9, r8
        bne     first
        subs    r2, r2, #1
        bne     edge
        b       stuck
first:  ldr     r8, [r4, #UPCOUNT]      @ F at a tick of G
wait:   ldr     r0, [r4, #G + UPCOUNT]
        sub     r1, r0, r9
        cmp     r1, r7
        bhs     last
        subs    r2, r2, #1
        bne     wait
stuck:  mov     r3, #2
        b       end
last:   ldr     r0, [r4, #UPCOUNT]
        sub     r0, r0, r8
        str     r1, [r5, #4]
        str     r0, [r5, #8]
        mov     r3, #1
end:    str     r3, [r5]
        mov     r0, #1 << 15            @ stop, and clear the overflow flag
        str     r0, [r4, #CTRL]
        str     r0, [r4, #G + CTRL]
        irq_back r11
        pop     {r0-r3}
        str     r2, [r4, #PRELOAD]
        str     r3, [r4, #G + PRELOAD]
        str     r0, [r4, #CTRL]
        str     r1, [r4, #G + CTRL]
        bx      lr
ticks:  .byte   0, 0, 255, 63, 31, 0, 0, 0
        .ltorg
