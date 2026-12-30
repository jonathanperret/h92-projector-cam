@ An interrupt at each rise of IOC13, the projector's refresh: external line 1, IRQ 0x16, for 0.25 s.
@ Argument: 1.
@ The stock firmware's handler at 0x1B520 serves the three lines: it clears their flags and calls a routine for each,
@ kept at 0xBCA0C, +4, +8. It has none for line 1, and no handler for IRQ 0x16 in its table at 0xBCA1C. Both places
@ must be 0; they get ours, and 0 again before the end. Line 0 goes on as usual. After 100 calls the routine switches
@ the line off by itself; the handler looks at the flags only, so interrupts of line 0 may still call it.
@ The time is taken from timer D, only read; the ticks, then a number of turns, are the other limits.
@ Result:
@ - 1 when done, 2 when time ran out. Nothing changed: 0x10 unknown argument, 0x11 the lines, their interrupts or the
@   two places are not as expected, 0x12 timer D or the CPU clock is not, 0x13 interrupts or the change of task are off,
@   or the camera has just started;
@ - calls; calls with IOC13 at 1; rises of IOC13 seen by the program in a loop meanwhile;
@ - calls out of the interrupt mode, 0x12 in the CPU's status (0 expected);
@ - time, in units of 256 cycles, 562500 a second at 144 MHz; the last look at R_INT_KECON.
        .include "example.inc"
        .equ    R_INT_KECON, 0xd0100020 @ 8:6 flags, write 1 to clear; 5:3 edge; 2:0 enable
        .equ    IRQMASK_LOW, 0x34       @ IRQ n is bit 32 - n
        .equ    LINE1_IRQ, 1 << 10      @ 0x16
        .equ    LINE1, 1 << 1 | 1 << 4  @ enable, at a rise
        .equ    FLAG1, 1 << 7
        .equ    ROUTINE, 0xbca10        @ the stock firmware's, for line 1
        .equ    HANDLER, 0xbca70        @ and for IRQ 0x16: 0xBCA1C + 4 * (0x16 - 1)
        .equ    STOCK_HANDLER, 0x1b520
        .equ    R_IOC_I_DATA, 0xc0000040
        .equ    IOC13, 1 << 13
        .equ    R_TIMERD_CTRL, 0xc0020060
        .equ    PRELOAD, 0x08
        .equ    UPCOUNT, 0x10
        .equ    R_SYSTEM_PLLEN, 0xd000005c
        .equ    MHZ144, 0x1d            @ bits 5:0
        .equ    OS, 0xb52bc             @ a byte each: interrupts under way, locks on task changes
        .equ    TICKS, 0x30             @ 10 ms each
        .equ    FIRST_TICKS, 500
        .equ    TURNS, 1000000
        .equ    LENGTH, 140625          @ 0.25 s
example:
        ldr     r4, =R_INT_KECON
        ldr     r7, =R_TIMERD_CTRL
        ldr     r8, =OS
        ldr     r10, =R_IOC_I_DATA

        mov     r3, #0x10
        cmp     r6, #1
        bne     out
        mov     r3, #0x13
        mrs     r0, cpsr
        tst     r0, #0x80
        bne     out
        ldrh    r0, [r8]
        cmp     r0, #0
        bne     out
        ldr     r0, [r8, #TICKS]
        cmp     r0, #FIRST_TICKS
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
        mov     r3, #0x11
        ldr     r0, [r4]
        and     r0, r0, #7
        cmp     r0, #1                  @ only line 0 is on
        bne     out
        ldr     r0, [r4, #IRQMASK_LOW]
        tst     r0, #LINE1_IRQ
        beq     out
        ldr     r0, =ROUTINE
        ldr     r0, [r0]
        ldr     r1, =HANDLER
        ldr     r1, [r1]
        orrs    r0, r0, r1
        bne     out

        adr     r1, counts
        str     r5, [r1]
        irq_off r2
        ldr     r0, =ROUTINE            @ 0xBCA10: line 1's callback
        adr     r1, rise
        str     r1, [r0]
        ldr     r0, =HANDLER            @ 0xBCA70: IRQ 0x16's handler
        ldr     r1, =STOCK_HANDLER      @ 0x1B520
        str     r1, [r0]
        ldr     r0, [r4]
        and     r0, r0, #0x3f           @ 0 for a flag leaves it
        orr     r0, r0, #LINE1          @ enable line 1, rising edge
        str     r0, [r4]
        orr     r0, r0, #FLAG1          @ an old edge does not count
        str     r0, [r4]
        ldr     r0, [r4, #IRQMASK_LOW]
        bic     r0, r0, #LINE1_IRQ      @ unmask IRQ 0x16
        str     r0, [r4, #IRQMASK_LOW]
        irq_back r2
        ldr     r6, =TURNS
        ldr     r11, [r8, #TICKS]
        add     r11, r11, #30
        mov     r9, #0
        ldr     r12, [r7, #UPCOUNT]
        ldr     r2, [r10]
look:   ldr     r0, [r7, #UPCOUNT]
        sub     r1, r0, r12
        mov     r12, r0
        lsl     r1, r1, #16
        add     r9, r9, r1, lsr #16
        ldr     r0, [r10]
        bic     r1, r0, r2
        mov     r2, r0
        tst     r1, #IOC13
        ldrne   r0, [r5, #12]
        addne   r0, r0, #1
        strne   r0, [r5, #12]
        mov     r3, #1
        ldr     r0, =LENGTH
        cmp     r9, r0
        bhs     done
        mov     r3, #2
        ldr     r0, [r8, #TICKS]
        subs    r0, r0, r11
        bpl     done
        subs    r6, r6, #1
        bne     look

done:   str     r9, [r5, #20]
        irq_off r2                      @ the interrupt, then the line, then the two places
        ldr     r0, [r4, #IRQMASK_LOW]
        orr     r0, r0, #LINE1_IRQ
        str     r0, [r4, #IRQMASK_LOW]
        ldr     r0, [r4]
        str     r0, [r5, #24]
        and     r0, r0, #0x3f
        bic     r0, r0, #LINE1
        str     r0, [r4]
        orr     r0, r0, #FLAG1
        str     r0, [r4]
        mov     r0, #0
        ldr     r1, =HANDLER
        str     r0, [r1]
        ldr     r1, =ROUTINE
        str     r0, [r1]
        irq_back r2
out:    str     r3, [r5]
        bx      lr

rise:   ldr     r1, counts              @ called in the interrupt; may change r0 to r3 only
        ldr     r0, [r1, #4]
        add     r0, r0, #1
        str     r0, [r1, #4]
        cmp     r0, #100
        blo     1f
        ldr     r2, =R_INT_KECON
        ldr     r3, [r2]
        and     r3, r3, #0x3f
        bic     r3, r3, #1 << 1
        str     r3, [r2]
1:      ldr     r2, =R_IOC_I_DATA
        ldr     r2, [r2]
        tst     r2, #IOC13
        ldrne   r0, [r1, #8]
        addne   r0, r0, #1
        strne   r0, [r1, #8]
        mrs     r2, cpsr
        and     r2, r2, #0x1f
        cmp     r2, #0x12
        ldrne   r0, [r1, #16]
        addne   r0, r0, #1
        strne   r0, [r1, #16]
        bx      lr
counts: .word   0
        .ltorg
