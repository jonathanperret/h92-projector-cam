@ Do external interrupt lines 1 and 2 follow a refresh signal, IOC12 (screen) or IOC13 (projector)?
@ Argument: 1 sets their edge bits in R_INT_KECON to 1, as the stock firmware does for line 0; 2 sets them to 0.
@ Switches the two lines on for 0.25 s and looks at the three flags and the two pins. Their interrupts, 0x16 and 0x15,
@ must be masked, and stay so. That of line 0, 0x26, is masked meanwhile, as in refresh.s and with the same effect on
@ the stock firmware: its handler at 0x1B520 would clear the flags of the other lines as well.
@ The time is taken from timer D, only read; the ticks, then a number of turns, are the other limits.
@ Units are 256 cycles, 562500 a second at 144 MHz.
@ Result, one byte for each number, 255 for more:
@ - 1 when done, 2 when time ran out. Nothing changed: 0x10 unknown argument, 0x11 the lines or their interrupts are not
@   as expected, 0x12 timer D or the CPU clock is not, 0x13 interrupts or the change of task are off, or the camera has
@   just started;
@ - times the flags of lines 0, 1, 2 were seen, each cleared then; bits 5:0 of R_INT_KECON meanwhile;
@ - rises of IOC12, falls of IOC12, rises of IOC13, falls of IOC13;
@ - of the flags of line 1, those seen with each of these four: in the same look or the one before;
@ - the same for line 2;
@ - the time, a word;
@ - the same four for line 0.
        .include "example.inc"
        .equ    R_INT_KECON, 0xd0100020 @ 8:6 flags, write 1 to clear; 5:3 edge; 2:0 enable
        .equ    IRQMASK, 0x10
        .equ    IRQMASK_LOW, 0x34       @ IRQ n is bit 32 - n
        .equ    LINE_IRQ, 1 << 26       @ 0x26 is bit 64 - 0x26
        .equ    OTHER_IRQS, 3 << 10     @ 0x15, 0x16
        .equ    FLAGS, 7 << 6
        .equ    R_IOC_I_DATA, 0xc0000040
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
        @ on the stack
        .equ    OLD, 0                  @ bits 5:0 of R_INT_KECON
        .equ    PINS, 4
        .equ    EVENTS, 8               @ of the last look
        .equ    LOCALS, 12
example:
        push    {lr}
        sub     sp, sp, #LOCALS
        ldr     r4, =R_INT_KECON
        ldr     r7, =R_TIMERD_CTRL
        ldr     r8, =OS
        ldr     r10, =R_IOC_I_DATA

        mov     r3, #0x10
        sub     r0, r6, #1
        cmp     r0, #1
        bhi     out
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
        and     r0, r0, #0x3f
        str     r0, [sp, #OLD]
        and     r0, r0, #7
        cmp     r0, #1                  @ only line 0 is on
        bne     out
        ldr     r0, [r4, #IRQMASK]
        tst     r0, #LINE_IRQ
        bne     out
        ldr     r0, [r4, #IRQMASK_LOW]
        and     r0, r0, #OTHER_IRQS
        cmp     r0, #OTHER_IRQS
        bne     out

        irq_off r2
        ldr     r0, [r4, #IRQMASK]
        orr     r0, r0, #LINE_IRQ
        str     r0, [r4, #IRQMASK]
        ldr     r0, [sp, #OLD]          @ bits 5:0 of R_INT_KECON as found
        bic     r0, r0, #0x30           @ lines 1 and 2: falling edge
        cmp     r6, #1
        orreq   r0, r0, #0x30           @ argument 1: rising edge
        str     r0, [r4]                @ the edges first
        orr     r0, r0, #6
        str     r0, [r4]                @ then the lines
        orr     r0, r0, #FLAGS
        str     r0, [r4]                @ clear the flags that this may have set
        irq_back r2
        ldr     r0, [r4]
        and     r0, r0, #0x3f
        strb    r0, [r5, #7]
        ldr     r6, =TURNS
        ldr     r11, [r8, #TICKS]
        add     r11, r11, #30
        ldr     r0, [r10]
        str     r0, [sp, #PINS]
        mov     r0, #0
        str     r0, [sp, #EVENTS]
        mov     r9, #0
        ldr     r12, [r7, #UPCOUNT]

look:   ldr     r0, [r7, #UPCOUNT]
        sub     r1, r0, r12
        mov     r12, r0
        lsl     r1, r1, #16
        add     r9, r9, r1, lsr #16
        ldr     r2, [r4]                @ before the pins: a flag then comes with its change or in the look after it
        ands    r1, r2, #FLAGS
        andne   r0, r2, #0x3f
        orrne   r0, r0, r1
        strne   r0, [r4]
        ldr     r0, [r10]
        ldr     r1, [sp, #PINS]
        str     r0, [sp, #PINS]
        eor     lr, r0, r1              @ changed
        mov     r1, #0
        tst     lr, #1 << 12
        beq     1f
        tst     r0, #1 << 12
        orrne   r1, r1, #1
        orreq   r1, r1, #2
1:      tst     lr, #1 << 13
        beq     1f
        tst     r0, #1 << 13
        orrne   r1, r1, #4
        orreq   r1, r1, #8
1:      ldr     r3, [sp, #EVENTS]
        str     r1, [sp, #EVENTS]
        orr     r3, r3, r1              @ of this look and the last
        add     r0, r5, #8
        bl      tally
        mov     r1, r2, lsr #6
        and     r1, r1, #7
        add     r0, r5, #4
        bl      tally
        tst     r2, #1 << 6
        moveq   r1, #0
        movne   r1, r3
        add     r0, r5, #24
        bl      tally
        tst     r2, #1 << 7
        moveq   r1, #0
        movne   r1, r3
        add     r0, r5, #12
        bl      tally
        tst     r2, #1 << 8
        moveq   r1, #0
        movne   r1, r3
        add     r0, r5, #16
        bl      tally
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
        irq_off r2
        ldr     r0, [sp, #OLD]
        str     r0, [r4]
        orr     r0, r0, #FLAGS          @ the stock firmware goes on at the next edge, not at an old one
        str     r0, [r4]
        ldr     r0, [r4, #IRQMASK]
        bic     r0, r0, #LINE_IRQ
        str     r0, [r4, #IRQMASK]
        irq_back r2
out:    str     r3, [r5]
        add     sp, sp, #LOCALS
        pop     {lr}
        bx      lr

tally:  cmp     r1, #0                  @ adds 1 to byte n from r0 for each bit n of r1
        bxeq    lr
        push    {r2}
1:      tst     r1, #1
        ldrbne  r2, [r0]
        addne   r2, r2, #1
        cmpne   r2, #256
        strbne  r2, [r0]
        add     r0, r0, #1
        lsrs    r1, r1, #1
        bne     1b
        pop     {r2}
        bx      lr
        .ltorg
