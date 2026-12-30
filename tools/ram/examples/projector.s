@ Switches the projector on, waits, and switches it off again: does IOC6 light the lamp and turn the fan? Only IOC6's
@ bit of R_IOC_O_DATA is written, twice, each time with interrupts off. The lamp needs its fan: the program itself ends
@ the time, in the same call, whatever becomes of the computer or of USB.
@ Argument: 1 for 0.2 s, 2 for 1 s; nothing else is accepted.
@ The time is taken from timer D, which the stock firmware leaves running for its own short waits (0x16C0C, 0x16C48):
@ it is only read. Two more limits, in case it stops, or one of its periods of 0.116 s is missed: the stock firmware's
@ ticks, 10 ms each, at most 0.02 s later, and a number of turns of the loop, about 0.1 s later. A turn waits 4000
@ cycles, as seen on the camera.
@ Interrupts stay on, and the stock firmware's audio task (0x6531C), above the USB task, goes on feeding the watchdog.
@ The program must not give way to tasks below its own: one that has read R_IOC_O_DATA while IOC6 is 1 could write that
@ 1 back after the end.
@ Result:
@ - 1 when done; 2 when the ticks ended it, 3 when the number of turns did, also with the projector off again.
@   Nothing changed: 0x10 unknown argument, 0x11 IOC6 is not a plain output at 0, 0x12 timer D or the CPU clock is not
@   as expected, 0x13 called with interrupts or the change of task off, or in the first 500 ticks, when the stock
@   firmware refuses too (0x20FE8);
@ - R_IOC_O_DATA, R_IOC_DIR and R_IOC_ATT before;
@ - while on, just before the end, then 28 us after it: R_IOC_I_DATA in bits 15:0, R_IOC_O_DATA in 31:16;
@ - time on: bits 23:0 in units of 256 cycles, 562500 a second at 144 MHz; 31:24 in ticks.
        .include "example.inc"
        .equ    R_IOC_I_DATA, 0xc0000040
        .equ    O_DATA, 0x04
        .equ    DIR, 0x08
        .equ    ATT, 0x0c
        .equ    IOC6, 1 << 6
        .equ    R_TIMERD_CTRL, 0xc0020060
        .equ    PRELOAD, 0x08
        .equ    UPCOUNT, 0x10
        .equ    R_SYSTEM_PLLEN, 0xd000005c
        .equ    MHZ144, 0x1d            @ bits 5:0
        .equ    OS, 0xb52bc             @ the stock firmware's: a byte each, interrupts under way, locks on task changes
        .equ    TICKS, 0x30
        .equ    FIRST, 500
        .equ    TURN, 1000              @ 4 cycles each
example:
        push    {lr}
        ldr     r4, =R_IOC_I_DATA
        ldr     r7, =R_TIMERD_CTRL
        ldr     r8, =OS
        ldr     r0, [r4, #O_DATA]
        str     r0, [r5, #4]
        ldr     r1, [r4, #DIR]
        str     r1, [r5, #8]
        ldr     r2, [r4, #ATT]
        str     r2, [r5, #12]

        mov     r3, #0x10
        cmp     r6, #1
        ldreq   r10, =112500            @ time in units of 256 cycles
        moveq   r11, #20 + 2            @ in ticks
        ldreq   r6, =8000               @ in turns
        beq     known
        cmp     r6, #2
        bne     out
        ldr     r10, =562500
        mov     r11, #100 + 2
        ldr     r6, =40000
known:  mov     r3, #0x11
        and     r1, r1, r2
        bic     r1, r1, r0
        tst     r1, #IOC6
        beq     out
        mov     r3, #0x13
        mrs     r0, cpsr
        tst     r0, #0x80
        bne     out
        ldrh    r0, [r8]
        cmp     r0, #0
        bne     out
        ldr     r0, [r8, #TICKS]
        cmp     r0, #FIRST
        bls     out
        mov     r3, #0x12
        ldr     r0, =R_SYSTEM_PLLEN
        ldr     r0, [r0]
        and     r0, r0, #0x3f
        cmp     r0, #MHZ144
        bne     out
        ldr     r0, [r7]
        bic     r0, r0, #1 << 15        @ overflow flag
        ldr     r1, =0x2061             @ run, no interrupt, source B 6 (always on), source A 1 (clock / 256)
        cmp     r0, r1
        bne     out
        ldr     r0, [r7, #PRELOAD]
        cmp     r0, #0
        bne     out
        ldr     r12, [r7, #UPCOUNT]
        bl      turn
        ldr     r0, [r7, #UPCOUNT]
        sub     r0, r0, r12
        lsl     r0, r0, #16
        cmp     r0, #8 << 16            @ 15 or more if it runs
        blo     out

        mov     r9, #0                  @ time on
        irq_off r2
        ldr     r1, [r8, #TICKS]
        add     r11, r11, r1            @ the tick that ends it
        ldr     r12, [r7, #UPCOUNT]
        ldr     r0, [r4, #O_DATA]
        tst     r0, #IOC6               @ again: interrupts were on
        orreq   r0, r0, #IOC6
        streq   r0, [r4, #O_DATA]       @ on
        irq_back r2                     @ keeps the flags
        movne   r3, #0x11
        bne     out
        push    {r1}
wait:   bl      turn                    @ wait 4000 cycles
        bl      count                   @ r9 = time since the lamp was lit
        mov     r3, #1
        cmp     r9, r10                 @ 1: the time is over
        bhs     off
        mov     r3, #2
        ldr     r0, [r8, #TICKS]
        subs    r0, r0, r11             @ 2: the tick that ends it is reached
        bpl     off
        mov     r3, #3
        subs    r6, r6, #1              @ 3: no iterations left
        bne     wait
off:    bl      levels                  @ r1 = levels of the pins
        str     r1, [r5, #16]
        irq_off r2
        ldr     r0, [r4, #O_DATA]
        bic     r0, r0, #IOC6
        str     r0, [r4, #O_DATA]       @ off
        irq_back r2
        bl      count
        pop     {r1}
        ldr     r0, [r8, #TICKS]
        sub     r0, r0, r1
        orr     r0, r9, r0, lsl #24
        str     r0, [r5, #24]
        bl      turn
        bl      levels
        str     r1, [r5, #20]
out:    str     r3, [r5]
        pop     {lr}
        bx      lr

turn:   ldr     r0, =TURN
again:  subs    r0, r0, #1
        bne     again
        bx      lr
count:  ldr     r0, [r7, #UPCOUNT]      @ adds to r9 the time since r12
        sub     r1, r0, r12
        mov     r12, r0
        lsl     r1, r1, #16
        add     r9, r9, r1, lsr #16
        bx      lr
levels: ldr     r1, [r4]
        lsl     r1, r1, #16
        ldr     r0, [r4, #O_DATA]
        lsl     r0, r0, #16
        orr     r1, r0, r1, lsr #16
        bx      lr
        .ltorg
