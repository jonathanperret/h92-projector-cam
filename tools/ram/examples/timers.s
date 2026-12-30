@ Timer source B, the width of a timer's count, the time bases, and which IRQ wins when several wait.
@ Uses timers F, G and H (5 to 7) and time bases A and B, which the stock firmware does not start. Their interrupts
@ 0x1C, 0x18, 0x17, 0x22 and 0x14 must be masked in the controller. No interrupt of theirs ever reaches the CPU.
@ The time is taken from timer D, only read; the ticks, then a number of turns, are the other limits.
@ Units are 256 cycles, 562500 a second at 144 MHz.
@ Argument, and the words of the result after the first:
@ - 0x1ab: timer F with source A a, 1 (clock / 256, the pace of timer D) or 5 (constantly 1 in the Generalplus SDK), and source B b,
@   for 62.5 ms, 16 periods of 256 Hz. Counts of timer F; time; times it went on after standing still for 8 units or
@   more; the longest of these; its control register as read back while it ran;
@ - 0x200, 0x201, 0x202: timer F at 4096 Hz with preload 0xFFF0, 0x1FFF0, 0xFFFFFFF0, for 17.8 ms. First count; highest
@   count; count just after it first went down, 0 if it did not; time of that; time when the overflow flag was first seen;
@   times it went down, and the control register at the end in the upper half;
@ - 0x3bs: time base b, 0 or 1 for A or B, with s, 0 to 3, in its lowest bits, its interrupt off, for 0.26 s. Times bit 15
@   was seen, cleared each time by writing 1; time of the first; time from the first to the last; times it was still at 1
@   just after that write; time in all; the control register as read back at the start;
@ - 0x400 + r + d: with the CPU's interrupts off, raises the flags of timers F, G, H in this order (r = 0) or H, G, F
@   (r = 1), their interrupts on and unmasked, and reads R_INT_IRQNUM; then drops H, G, F in this order (d = 0) or F, G, H
@   (d = 2), and reads it after each. It waits for a moment well before the stock firmware's next tick, with no edge of
@   external line 0 waiting. R_INT_IRQNUM just before, and in bits 15:8 after all is masked again; its four values, the
@   first in the lowest byte; the same, read a second time; time with interrupts off; flags that were up: bits 0 to 2 for
@   F to H.
@ - 0x500: timer F counts the rises of source B 7 (source A 5) for 0.25 s, with IOC12 (screen) and IOC13 (projector)
@   looked at in the same turns. Counts; a byte each, rises of IOC12, falls of IOC12, rises of IOC13, falls of IOC13; of
@   the counts, those that came less than 4 units after each of these four; time; the control register as read back.
@ First word: 1 when done, 2 when time ran out. Nothing changed: 0x10 unknown argument, 0x11 the timers, the time bases or
@ their interrupts are not as expected, 0x12 timer D or the CPU clock is not, 0x13 interrupts or the change of task are off,
@ or the camera has just started.
@ A start changes the count of a stopped timer, and its overflow flag is cleared: these two are not put back.
        .include "example.inc"
        .equ    R_TIMERA_CTRL, 0xc0020000
        .equ    R_TIMERD_CTRL, 0xc0020060
        .equ    R_TIMERF_CTRL, 0xc00200a0
        .equ    NEXT, 0x20              @ from one timer to the next
        .equ    PRELOAD, 0x08
        .equ    UPCOUNT, 0x10
        .equ    RUN, 1 << 13
        .equ    FLAG, 1 << 15           @ overflow; write 1 to clear
        .equ    RUN_OR_INT, 3 << 13
        .equ    R_TIMEBASEA_CTRL, 0xc0030000
        .equ    INT, 0xd0100000
        .equ    KECON, 0x20
        .equ    IRQNUM, 0x28
        .equ    IRQMASK, 0x30           @ IRQ n is bit 64 - n
        .equ    GMASK, 0x38
        .equ    IRQMASK_LOW, 0x54       @ IRQ n is bit 32 - n
        .equ    TIMER_IRQS, 1 << 4 | 1 << 8 | 1 << 9    @ 0x1C, 0x18, 0x17
        .equ    BASEA_IRQ, 1 << 30      @ 0x22
        .equ    BASEB_IRQ, 1 << 12      @ 0x14
        .equ    R_SYSTEM_PLLEN, 0xd000005c
        .equ    MHZ144, 0x1d            @ bits 5:0
        .equ    OS, 0xb52bc             @ a byte each: interrupts under way, locks on task changes
        .equ    TICKS, 0x30             @ 10 ms each
        .equ    FIRST_TICKS, 500
        .equ    TICK_NEAR, 0xf800       @ count of timer A, 3.6 ms before it overflows
        .equ    STILL, 8
        .equ    GATE_LENGTH, 35156      @ 62.5 ms
        .equ    WIDTH_LENGTH, 10000     @ 17.8 ms
        .equ    BASE_LENGTH, 146250     @ 0.26 s
        .equ    TURNS, 500000
        .equ    BASE_TURNS, 1050000
        @ on the stack
        .equ    OLD, 0                  @ control register and preload of F, G, H
        .equ    LAST, 24                @ when timer F last moved, or the count seen last
        .equ    PINS, 28
        .equ    EDGES, 32               @ time of the last of each of the four edges
        .equ    LOCALS, 48
        .equ    R_IOC_I_DATA, 0xc0000040
        .equ    NEAR, 4
        .equ    REFRESH_LENGTH, 140625  @ 0.25 s

        @ adds what timer D counted to r9; r0 is its count
        .macro  elapsed
        sub     r1, r0, r12
        mov     r12, r0
        lsl     r1, r1, #16
        add     r9, r9, r1, lsr #16
        .endm
        @ goes on at \again until r9 reaches \length; then r3 = 1, or 2 if another limit came first
        .macro  until length, again
        mov     r3, #1
        ldr     r0, =\length
        cmp     r9, r0
        bhs     1f
        mov     r3, #2
        ldr     r0, [r8, #TICKS]
        subs    r0, r0, r11
        bpl     1f
        subs    r6, r6, #1
        bne     \again
1:
        .endm

example:
        push    {lr}
        sub     sp, sp, #LOCALS
        ldr     r4, =R_TIMERF_CTRL
        ldr     r7, =R_TIMERD_CTRL
        ldr     r8, =OS
        ldr     r10, =INT

        mov     r3, #0x10
        and     r1, r6, #0xff
        lsr     r2, r6, #8
        cmp     r2, #1
        beq     is_gate
        cmp     r2, #2
        beq     is_width
        cmp     r2, #3
        beq     is_base
        cmp     r2, #5
        beq     is_refresh
        cmp     r2, #4
        bne     out
        cmp     r1, #3
        bhi     out
        b       known
is_gate:
        lsr     r0, r1, #4
        cmp     r0, #1
        cmpne   r0, #5
        bne     out
        b       known
is_width:
        cmp     r1, #2
        bhi     out
        b       known
is_refresh:
        cmp     r1, #0
        bne     out
        b       known
is_base:
        tst     r1, #0xec
        bne     out

known:  mov     r3, #0x13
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
        bic     r0, r0, #FLAG
        ldr     r1, =0x2061             @ run, no interrupt, source B 6 (always on), source A 1 (clock / 256)
        cmp     r0, r1
        bne     out
        ldr     r0, [r7, #PRELOAD]
        cmp     r0, #0
        bne     out
        mov     r3, #0x11
        ldr     r0, [r4]
        ldr     r1, [r4, #NEXT]
        orr     r0, r0, r1
        ldr     r1, [r4, #2 * NEXT]
        orr     r0, r0, r1
        ldr     r2, =R_TIMEBASEA_CTRL
        ldr     r1, [r2, #4]
        orr     r0, r0, r1
        bic     r1, r6, #3
        cmp     r1, #0x300              @ time base A runs on the camera: only its own test needs it free
        ldreq   r1, [r2]
        orreq   r0, r0, r1
        tst     r0, #RUN_OR_INT
        bne     out
        ldr     r0, [r10, #IRQMASK_LOW]
        ldr     r1, =TIMER_IRQS | BASEB_IRQ
        bics    r1, r1, r0
        bne     out
        ldr     r0, [r10, #IRQMASK]
        tst     r0, #BASEA_IRQ
        beq     out
        ldr     r0, [r10, #GMASK]
        tst     r0, #1
        bne     out

        ldr     r0, [r4]
        bic     r0, r0, #FLAG
        str     r0, [sp, #OLD]
        ldr     r0, [r4, #PRELOAD]
        str     r0, [sp, #OLD + 4]
        ldr     r11, [r8, #TICKS]
        mov     r9, #0
        lsr     r2, r6, #8
        cmp     r2, #2
        blo     gate
        beq     width
        cmp     r2, #3
        beq     base
        cmp     r2, #5
        beq     refresh
        b       several
        .ltorg

@ Source B
gate:   add     r11, r11, #10
        and     r3, r6, #0xf
        lsl     r3, r3, #4
        lsr     r0, r6, #4
        and     r0, r0, #0xf
        orr     r3, r3, r0
        orr     r3, r3, #RUN
        orr     r3, r3, #FLAG
        ldr     r6, =TURNS
        str     r9, [r4, #PRELOAD]
        str     r9, [sp, #LAST]
        irq_off r2
        ldr     r12, [r7, #UPCOUNT]
        str     r3, [r4]
        ldr     r10, [r4, #UPCOUNT]
        irq_back r2
        ldr     r0, [r4]
        str     r0, [r5, #20]
gate_look:
        irq_off r2                      @ the two counts at the same moment
        ldr     r0, [r7, #UPCOUNT]
        ldr     r3, [r4, #UPCOUNT]
        irq_back r2
        elapsed
        sub     r1, r3, r10
        mov     r10, r3
        lsls    r1, r1, #16
        beq     2f
        lsr     r1, r1, #16
        ldr     r0, [r5, #4]
        add     r0, r0, r1
        str     r0, [r5, #4]
        ldr     r0, [sp, #LAST]
        str     r9, [sp, #LAST]
        sub     r0, r9, r0
        sub     r0, r0, r1              @ since it last moved, less what it counted: after an interrupt both are large
        cmp     r0, #STILL
        blt     2f
        ldr     r1, [r5, #12]
        add     r1, r1, #1
        str     r1, [r5, #12]
        ldr     r1, [r5, #16]
        cmp     r0, r1
        strhi   r0, [r5, #16]
2:      until   GATE_LENGTH, gate_look
        str     r9, [r5, #8]
        b       restore

@ Which panel's refresh source B 7 is
refresh: add    r11, r11, #30
        ldr     r3, =0xa075             @ clear the flag, run, source B 7, source A 5 (counts the rises of source B)
        ldr     r6, =TURNS
        ldr     r10, =R_IOC_I_DATA
        mvn     r0, #0xff00             @ no edge yet: long ago
        str     r0, [sp, #EDGES]
        str     r0, [sp, #EDGES + 4]
        str     r0, [sp, #EDGES + 8]
        str     r0, [sp, #EDGES + 12]
        ldr     r0, [r10]
        str     r0, [sp, #PINS]
        irq_off r2
        ldr     r12, [r7, #UPCOUNT]
        str     r3, [r4]
        ldr     r3, [r4, #UPCOUNT]
        irq_back r2
        str     r3, [sp, #LAST]
        ldr     r0, [r4]
        str     r0, [r5, #20]
refresh_look:
        irq_off r2                      @ the count before the pins: they then show its edge
        ldr     r0, [r7, #UPCOUNT]      @ the time, from timer D
        ldr     r3, [r4, #UPCOUNT]      @ the count of timer F
        ldr     lr, [r10]               @ the pins
        irq_back r2
        elapsed
        ldr     r0, [sp, #PINS]
        str     lr, [sp, #PINS]
        eor     r0, r0, lr              @ changed
        mov     r1, #0
        tst     r0, #1 << 12
        beq     1f
        tst     lr, #1 << 12
        moveq   r1, #1
        bl      edge
1:      ldr     lr, [sp, #PINS]
        tst     r0, #1 << 13
        beq     1f
        tst     lr, #1 << 13
        mov     r1, #2
        moveq   r1, #3
        bl      edge
1:      ldr     r0, [sp, #LAST]
        str     r3, [sp, #LAST]
        sub     r0, r3, r0
        lsls    r0, r0, #16
        beq     3f
        ldr     r1, [r5, #4]
        add     r1, r1, r0, lsr #16
        str     r1, [r5, #4]
        mov     r1, #0
2:      add     r0, sp, #EDGES
        ldr     r0, [r0, r1, lsl #2]
        sub     r0, r9, r0
        cmp     r0, #NEAR
        bhs     1f
        add     r0, r5, #12
        ldrb    r2, [r0, r1]
        add     r2, r2, #1
        strb    r2, [r0, r1]
1:      add     r1, r1, #1
        cmp     r1, #4
        blo     2b
3:      until   REFRESH_LENGTH, refresh_look
        str     r9, [r5, #16]
        b       restore
edge:   push    {r0, r2}                @ notes edge r1, 0 to 3, now
        add     r2, sp, #EDGES + 8
        str     r9, [r2, r1, lsl #2]
        add     r0, r5, #8
        ldrb    r2, [r0, r1]
        add     r2, r2, #1
        strb    r2, [r0, r1]
        pop     {r0, r2}
        bx      lr
        .ltorg

@ How far it counts
width:  add     r11, r11, #5
        and     r0, r6, #3
        adr     r1, preloads
        ldr     r0, [r1, r0, lsl #2]
        str     r0, [r4, #PRELOAD]
        ldr     r6, =TURNS
        ldr     r3, =0xa064             @ clear the flag, run, source B 6 (always on), source A 4 (4096 Hz)
        irq_off r2
        ldr     r12, [r7, #UPCOUNT]
        str     r3, [r4]
        ldr     r3, [r4, #UPCOUNT]
        irq_back r2
        str     r3, [r5, #4]
        str     r3, [r5, #8]
        str     r3, [sp, #LAST]
width_look:
        irq_off r2
        ldr     r0, [r7, #UPCOUNT]
        ldr     r3, [r4, #UPCOUNT]
        ldr     r10, [r4]
        irq_back r2
        elapsed
        ldr     r0, [r5, #8]
        cmp     r3, r0
        strhi   r3, [r5, #8]
        ldr     r0, [sp, #LAST]
        str     r3, [sp, #LAST]
        cmp     r3, r0
        bhs     2f
        ldr     r0, [r5, #24]
        cmp     r0, #0
        streq   r3, [r5, #12]
        streq   r9, [r5, #16]
        add     r0, r0, #1
        str     r0, [r5, #24]
2:      ldr     r0, [r5, #20]
        cmp     r0, #0
        bne     3f
        tst     r10, #FLAG
        strne   r9, [r5, #20]
3:      until   WIDTH_LENGTH, width_look
        ldr     r0, [r5, #24]
        orr     r0, r0, r10, lsl #16
        str     r0, [r5, #24]
restore:
        mov     r0, #FLAG               @ stopped, its flag cleared
        str     r0, [r4]
        ldr     r0, [sp, #OLD + 4]
        str     r0, [r4, #PRELOAD]
        ldr     r0, [sp, #OLD]
        str     r0, [r4]
out:    str     r3, [r5]
        add     sp, sp, #LOCALS
        pop     {lr}
        bx      lr
preloads:
        .word   0xfff0, 0x1fff0, 0xfffffff0
        .ltorg

@ A time base. r4: its register, r10: what it is given, with the flag
base:   add     r11, r11, #30
        ldr     r4, =R_TIMEBASEA_CTRL
        tst     r6, #0x10
        addne   r4, r4, #4
        ldr     r2, [r4]
        bic     r2, r2, #FLAG
        and     r10, r6, #3
        orr     r10, r10, #RUN
        orr     r10, r10, #FLAG
        ldr     r6, =BASE_TURNS
        ldr     r12, [r7, #UPCOUNT]
        str     r10, [r4]
        ldr     r0, [r4]
        str     r0, [r5, #24]
base_look:
        ldr     r0, [r7, #UPCOUNT]
        ldr     r3, [r4]
        elapsed
        tst     r3, #FLAG
        beq     2f
        str     r10, [r4]
        ldr     r3, [r4]
        tst     r3, #FLAG
        ldrne   r0, [r5, #16]
        addne   r0, r0, #1
        strne   r0, [r5, #16]
        ldr     r0, [r5, #4]
        cmp     r0, #0
        streq   r9, [r5, #8]
        add     r0, r0, #1
        str     r0, [r5, #4]
        ldr     r0, [r5, #8]
        sub     r0, r9, r0
        str     r0, [r5, #12]
2:      until   BASE_LENGTH, base_look
        str     r9, [r5, #20]
        mov     r0, #FLAG
        str     r0, [r4]
        str     r2, [r4]
        b       out

@ Which IRQ wins. r4: timer F, r10: the interrupt controller
several:
        add     r11, r11, #5
        ldr     r3, [r4, #NEXT]
        bic     r3, r3, #FLAG
        str     r3, [sp, #OLD + 8]
        ldr     r3, [r4, #NEXT + PRELOAD]
        str     r3, [sp, #OLD + 12]
        ldr     r3, [r4, #2 * NEXT]
        bic     r3, r3, #FLAG
        str     r3, [sp, #OLD + 16]
        ldr     r3, [r4, #2 * NEXT + PRELOAD]
        str     r3, [sp, #OLD + 20]
        ldr     r9, =TURNS
        ldr     r1, =R_TIMERA_CTRL
quiet:  irq_off r2
        ldr     r0, [r1, #UPCOUNT]      @ the count first: it may overflow between the two reads
        cmp     r0, #TICK_NEAR
        bhs     2f
        ldr     r0, [r1]
        tst     r0, #FLAG
        bne     2f
        ldr     r0, [r10, #KECON]
        tst     r0, #1 << 6
        beq     3f
2:      irq_back r2
        mov     r3, #2
        ldr     r0, [r8, #TICKS]
        subs    r0, r0, r11
        bpl     out
        subs    r9, r9, #1
        bne     quiet
        b       out

3:      ldr     r12, [r7, #UPCOUNT]     @ from here to irq_back no interrupt reaches the CPU
        ldr     r0, [r10, #IRQNUM]      @ the number before the test
        str     r0, [r5, #4]
        ldr     r11, =TIMER_IRQS        @ the bits of IRQs 0x1C, 0x18 and 0x17
        ldr     r0, [r10, #IRQMASK_LOW]
        bic     r0, r0, r11             @ unmask the three
        str     r0, [r10, #IRQMASK_LOW]
        tst     r6, #1
        moveq   r1, r4
        moveq   r9, #NEXT
        addne   r1, r4, #2 * NEXT
        mvnne   r9, #NEXT - 1           @ -NEXT
        bl      raise
        add     r1, r1, r9
        bl      raise
        add     r1, r1, r9
        bl      raise
        ldr     r0, [r4]
        and     r3, r0, #FLAG
        lsr     r3, r3, #15
        ldr     r0, [r4, #NEXT]
        tst     r0, #FLAG
        orrne   r3, r3, #2
        ldr     r0, [r4, #2 * NEXT]
        tst     r0, #FLAG
        orrne   r3, r3, #4
        str     r3, [r5, #20]
        mov     r3, #0
        bl      number
        tst     r6, #2
        addeq   r1, r4, #2 * NEXT
        mvneq   r9, #NEXT - 1
        movne   r1, r4
        movne   r9, #NEXT
drop:   mov     r0, #FLAG               @ stopped, interrupt off, flag cleared
        str     r0, [r1]
        str     r0, [r1]
        ldr     r0, [r1]                @ gives the controller some cycles
        add     r1, r1, r9
        bl      number
        cmp     r3, #32
        blo     drop

        ldr     r0, [r10, #IRQMASK_LOW]
        orr     r0, r0, r11
        str     r0, [r10, #IRQMASK_LOW]
        add     r3, sp, #OLD
        mov     r1, r4
back:   ldr     r0, [r3, #4]
        str     r0, [r1, #PRELOAD]
        ldr     r0, [r3], #8
        str     r0, [r1], #NEXT
        add     r0, r4, #3 * NEXT
        cmp     r1, r0
        blo     back
        ldr     r0, [r10, #IRQMASK_LOW]
        ldr     r0, [r10, #IRQNUM]
        ldr     r1, [r5, #4]
        orr     r1, r1, r0, lsl #8
        str     r1, [r5, #4]
        ldr     r0, [r7, #UPCOUNT]
        irq_back r2
        sub     r0, r0, r12
        lsl     r0, r0, #16
        lsr     r0, r0, #16
        str     r0, [r5, #16]
        mov     r3, #1
        b       out

raise:  ldr     r0, =0xfff0             @ r1: the timer. Overflows after 32 cycles, then again and again
        str     r0, [r1, #PRELOAD]
        ldr     r0, =0xa060             @ clear the flag, run, source B 6, source A 0 (clock / 2)
        str     r0, [r1]
        mov     r3, #100
1:      ldr     r0, [r1]
        tst     r0, #FLAG
        bne     2f
        subs    r3, r3, #1
        bne     1b
2:      ldr     r0, =0x6060             @ its interrupt too; 0 leaves the flag
        str     r0, [r1]
        bx      lr

number: ldr     r0, [r10, #IRQNUM]      @ r3: the shift, 8 more after it
        and     r0, r0, #0xff
        str     r1, [sp, #LAST]
        ldr     r1, [r5, #8]
        orr     r1, r1, r0, lsl r3
        str     r1, [r5, #8]
        ldr     r0, [r10, #IRQNUM]
        and     r0, r0, #0xff
        ldr     r1, [r5, #12]
        orr     r1, r1, r0, lsl r3
        str     r1, [r5, #12]
        ldr     r1, [sp, #LAST]
        add     r3, r3, #8
        bx      lr
        .ltorg
