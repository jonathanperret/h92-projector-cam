@ Sets IOC5 to 0 or 1: does it light the screen? Only IOC5's bit of R_IOC_O_DATA is written, once, with interrupts off.
@ Argument: 1 for 0, 2 for 1; nothing else is accepted. The caller waits between the two.
@ Result:
@ - 1 when done; nothing changed: 0x10 unknown argument, 0x11 IOC5 is not a plain output;
@ - R_IOC_O_DATA, R_IOC_DIR and R_IOC_ATT before;
@ - R_IOC_O_DATA after, and R_IOC_I_DATA about 28 us later.
        .include "example.inc"
        .equ    R_IOC_I_DATA, 0xc0000040
        .equ    O_DATA, 0x04
        .equ    DIR, 0x08
        .equ    ATT, 0x0c
        .equ    IOC5, 1 << 5
example:
        ldr     r4, =R_IOC_I_DATA
        ldr     r7, [r4, #O_DATA]
        str     r7, [r5, #4]
        ldr     r1, [r4, #DIR]
        str     r1, [r5, #8]
        ldr     r2, [r4, #ATT]
        str     r2, [r5, #12]
        mov     r3, #0x10
        sub     r0, r6, #1
        cmp     r0, #1
        bhi     out
        mov     r3, #0x11
        and     r1, r1, r2
        tst     r1, #IOC5
        beq     out
        irq_off r2
        ldr     r7, [r4, #O_DATA]       @ read again: interrupts are off now
        cmp     r6, #1                  @ the argument
        biceq   r7, r7, #IOC5           @ 1: off
        orrne   r7, r7, #IOC5           @ 2: on
        str     r7, [r4, #O_DATA]
        irq_back r2
        mov     r3, #1
        ldr     r0, =1000
wait:   subs    r0, r0, #1
        bne     wait
        ldr     r0, [r4, #O_DATA]
        str     r0, [r5, #16]
        ldr     r0, [r4]
        str     r0, [r5, #20]
out:    str     r3, [r5]
        bx      lr
        .ltorg
