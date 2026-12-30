@ Sets IOC5, the screen's light, and IOC6, the projector's lamp and fan, both at once: the two can take turns. Only these
@ two bits of R_IOC_O_DATA are written, once, with interrupts off.
@ Argument: 1 the screen alone, 2 the projector alone, 3 both. The caller waits, and puts back what it found.
@ Result:
@ - 1 when done; nothing changed: 0x10 unknown argument, 0x11 IOC5 or IOC6 is not a plain output;
@ - R_IOC_O_DATA, R_IOC_DIR and R_IOC_ATT before;
@ - R_IOC_O_DATA after, and R_IOC_I_DATA about 28 us later.
        .include "example.inc"
        .equ    R_IOC_I_DATA, 0xc0000040
        .equ    O_DATA, 0x04
        .equ    DIR, 0x08
        .equ    ATT, 0x0c
        .equ    BOTH, 3 << 5             @ IOC5 and IOC6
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
        cmp     r0, #2
        bhi     out
        mov     r3, #0x11
        and     r1, r1, r2
        and     r1, r1, #BOTH
        cmp     r1, #BOTH
        bne     out
        irq_off r2
        ldr     r7, [r4, #O_DATA]       @ read again: interrupts are off now
        bic     r7, r7, #BOTH
        orr     r7, r7, r6, lsl #5      @ the argument's bits 1:0 to IOC6 and IOC5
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
