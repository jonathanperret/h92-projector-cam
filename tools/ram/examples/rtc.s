@ The time of day, read twice until both agree. No argument.
@ Result: 1 when done, 0 when no two readings agree; hours; minutes; seconds; R_RTC_CTRL; R_RTC_BUSY.
        .include "example.inc"
        .equ    R_RTC_SEC, 0xc0040000
        .equ    MIN, 0x04
        .equ    HOUR, 0x08
        .equ    CTRL, 0x50
        .equ    BUSY, 0x5c
example:
        ldr     r4, =R_RTC_SEC
        mov     r7, #100
again:  ldr     r3, [r4]                @ seconds
        ldr     r2, [r4, #MIN]          @ minutes
        ldr     r1, [r4, #HOUR]         @ hours
        ldr     r0, [r4]                @ seconds again
        cmp     r0, r3
        beq     same                    @ no new second between the two reads
        subs    r7, r7, #1              @ 100 attempts at most
        bne     again
        bx      lr
same:   mov     r0, #1
        stmia   r5, {r0-r3}
        ldr     r0, [r4, #CTRL]
        str     r0, [r5, #16]
        ldr     r0, [r4, #BUSY]
        str     r0, [r5, #20]
        bx      lr
        .ltorg
