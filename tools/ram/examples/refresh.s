@ Is external interrupt line 0 periodic, and what does a start of the display do while a picture is on its way?
@ Argument: 1 times the line for 24 periods, 0.6 s at most; 2 starts a picture, starts again 5 ms later and watches for
@ 60 ms, then sends one more picture as usual.
@ The stock firmware's handlers clear both flags: that of the line at 0x1B520, which then starts a picture if there is
@ a new one (0x77890), that of "picture sent" at 0x63E18. So their two interrupts, 0x26 and 0x3B, are masked in the
@ interrupt controller meanwhile, for (1) the first only. All others stay on, and with them the ticks and the audio
@ task that feeds the watchdog. What is lost: the stock firmware shows no new picture for that time; its next one goes
@ out at the first edge after the end. It gives up waiting for the line only after 100 attempts to get a framebuffer
@ without any edge (0x76F30), and takes to it again at the next edge (0x778A0).
@ (2) begins only when the stock firmware has no picture on its way; it then starts none, as its starts come from line
@ 0. At the end the flag "picture sent" is left to its handler, as square.s leaves it.
@ The time is taken from timer D as in projector.s, only read; the ticks, then a number of turns, are the other limits.
@ Units are 256 cycles, 562500 a second at 144 MHz.
@ Result:
@ - 1 when done; 2 when time ran out: with fewer than 24 periods for (1), with no picture sent or the last one not sent
@   for (2). Nothing changed: 0x10 unknown argument, 0x11 the display, the line or its interrupts are not as expected,
@   0x12 timer D or the CPU clock is not, 0x13 interrupts or the change of task are off, or the camera has just
@   started, 0x14 the stock firmware's picture did not end;
@ (1):
@ - edges seen, in bits 15:0; in 31:16 the periods whose two edges were each seen within 28 us;
@ - time from the first edge to the last;
@ - the shortest of those periods in 15:0, the longest in 31:16;
@ - IOC12, at 1 just after an edge: 7:0, its rises: 15:8; the same for IOC13 in 23:16 and 31:24;
@ - time that IOC12 was 1; time that IOC13 was 1.
@ (2):
@ - times after the first start: of the second in 15:0; the longest time between two looks in 31:16;
@ - of the first and of the second rise of bit 19, 0 if there was none;
@ - of a third; in 31:16 the number of rises;
@ - R_PPU_IRQ_STATUS: the bits seen after the second start and not before it;
@ - R_TFT2_CTRL read just after the first start in 15:0, just after the second in 31:16;
@ - time that the last picture took.
        .include "example.inc"
        .equ    R_INT_KECON, 0xd0100020 @ 8:6 flags, write 1 to clear; 2:0 enable
        .equ    IRQMASK, 0x10
        .equ    LINE0, 1 << 6
        .equ    LINE_IRQ, 1 << 26       @ 0x26 is bit 64 - 0x26
        .equ    SENT_IRQ, 1 << 5        @ 0x3B
        .equ    R_IOC_I_DATA, 0xc0000040
        .equ    IOC12, 1 << 12
        .equ    IOC13, 1 << 13
        .equ    R_PPU_IRQ_STATUS, 0xd050018c
        .equ    SENT, 1 << 19
        .equ    TFT2_CTRL, 0xd05002c0 - R_PPU_IRQ_STATUS
        .equ    SENDING, 0xd1a5c        @ the stock firmware's: not 0 while its picture is on its way
        .equ    R_TIMERD_CTRL, 0xc0020060
        .equ    PRELOAD, 0x08
        .equ    UPCOUNT, 0x10
        .equ    R_SYSTEM_PLLEN, 0xd000005c
        .equ    MHZ144, 0x1d            @ bits 5:0
        .equ    OS, 0xb52bc             @ a byte each: interrupts under way, locks on task changes
        .equ    TICKS, 0x30             @ 10 ms each
        .equ    FIRST_TICKS, 500
        .equ    TURNS, 2000000
        .equ    EDGES, 25
        .equ    CLOSE, 16               @ units
        @ on the stack
        .equ    PREV, 0                 @ time of the last edge
        .equ    PREV_GAP, 4
        .equ    FIRST, 8
        .equ    SHORT, 12
        .equ    LONG, 16
        .equ    CLEAN, 20
        .equ    PINS, 24
        .equ    LOCALS, 28
example:
        push    {lr}
        sub     sp, sp, #LOCALS
        ldr     r4, =R_INT_KECON
        ldr     r7, =R_TIMERD_CTRL
        ldr     r8, =OS
        ldr     r10, =R_PPU_IRQ_STATUS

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
        ldr     r12, [r7, #UPCOUNT]
        mov     r0, #1000               @ 28 us
1:      subs    r0, r0, #1
        bne     1b
        ldr     r0, [r7, #UPCOUNT]
        sub     r0, r0, r12
        lsl     r0, r0, #16
        cmp     r0, #7 << 16
        blo     out
        mov     r3, #0x11
        ldr     r0, [r10, #TFT2_CTRL]
        and     r0, r0, #0xf1
        cmp     r0, #0xd0               @ sends one picture for each start, and none starts now
        bne     out
        ldr     r0, [r4]
        and     r0, r0, #7
        cmp     r0, #1                  @ only line 0 is on
        bne     out
        ldr     r0, [r4, #IRQMASK]
        tst     r0, #LINE_IRQ
        tsteq   r0, #SENT_IRQ
        bne     out

        ldr     r11, [r8, #TICKS]
        mov     r9, #0
        cmp     r6, #2
        ldr     r6, =TURNS
        beq     restart

        @ (1) the line's period
        add     r11, r11, #60
        mov     r0, #0
        str     r0, [sp, #CLEAN]
        str     r0, [sp, #LONG]
        mvn     r0, #0
        str     r0, [sp, #SHORT]
        mov     r1, #LINE_IRQ
        bl      mask
        bl      ack
        ldr     r0, =R_IOC_I_DATA
        ldr     r0, [r0]
        str     r0, [sp, #PINS]
        ldr     r12, [r7, #UPCOUNT]
look:   bl      count
        ldr     r2, [r4]
        bl      pins
        tst     r2, #LINE0
        beq     more
        bl      ack
        bl      edge
        ldr     r0, [r5, #4]
        and     r0, r0, #0xff
        cmp     r0, #EDGES
        mov     r3, #1
        bhs     timed
more:   mov     r3, #2
        ldr     r0, [r8, #TICKS]
        subs    r0, r0, r11
        bpl     timed
        subs    r6, r6, #1
        bne     look
timed:  bl      ack                   @ the stock firmware goes on at the next edge, not at an old one
        mov     r1, #LINE_IRQ
        bl      unmask
        ldr     r0, [r5, #4]
        ldr     r1, [sp, #CLEAN]
        orr     r1, r0, r1, lsl #16
        str     r1, [r5, #4]
        cmp     r0, #0
        beq     out
        ldr     r0, [sp, #PREV]
        ldr     r1, [sp, #FIRST]
        sub     r0, r0, r1
        str     r0, [r5, #8]
        ldr     r0, [sp, #SHORT]
        ldr     r1, [sp, #LONG]
        lsl     r0, r0, #16
        lsr     r0, r0, #16
        orr     r0, r0, r1, lsl #16
        str     r0, [r5, #12]
        b       out

        @ (2) a start during a picture
restart:
        add     r11, r11, #11
idle:   mov     r1, #LINE_IRQ           @ with this masked the stock firmware starts nothing more
        bl      mask
        ldr     r0, =SENDING
        ldr     r0, [r0]
        cmp     r0, #0
        beq     ready
        mov     r1, #LINE_IRQ
        bl      unmask
        mov     r3, #0x14
        ldr     r0, [r8, #TICKS]
        subs    r0, r0, r11
        bpl     out
        subs    r6, r6, #1
        bne     idle
        b       out
ready:  mov     r1, #SENT_IRQ
        bl      mask
        ldr     r11, [r8, #TICKS]
        add     r11, r11, #8
        bl      send
        str     r1, [r5, #20]
        mov     r2, #2800               @ 5 ms
        bl      watch
        str     r3, [r5, #16]
        bl      send
        ldr     r0, [r5, #20]
        orr     r0, r0, r1, lsl #16
        str     r0, [r5, #20]
        bl      count
        ldr     r0, [r5, #4]
        orr     r0, r0, r9
        str     r0, [r5, #4]
        ldr     r2, =33750              @ 60 ms
        bl      watch
        ldr     r0, [r5, #16]
        bic     r0, r3, r0
        str     r0, [r5, #16]
        mov     r3, #2
        ldr     r0, [r5, #12]
        lsrs    r0, r0, #16
        beq     last
        mov     r3, #1
last:   mov     r9, #0                  @ one more, so that the panel gets a whole picture
        ldr     r11, [r8, #TICKS]
        add     r11, r11, #4
        bl      send
1:      bl      count
        ldr     r0, [r10]
        tst     r0, #SENT
        bne     2f
        ldr     r0, =16900              @ 30 ms
        cmp     r9, r0
        bhs     3f
        ldr     r0, [r8, #TICKS]
        subs    r0, r0, r11
        bpl     3f
        subs    r6, r6, #1
        bne     1b
3:      mov     r3, #2
        mov     r9, #0
2:      str     r9, [r5, #24]
        bl      ack
        ldr     r1, =LINE_IRQ | SENT_IRQ
        bl      unmask                  @ the flag "picture sent" is left for the handler
out:    str     r3, [r5]
        add     sp, sp, #LOCALS
        pop     {lr}
        bx      lr

mask:   irq_off r2                      @ the interrupts r1; the stock firmware changes this register in the same way
        ldr     r0, [r4, #IRQMASK]
        orr     r0, r0, r1
        str     r0, [r4, #IRQMASK]
        irq_back r2
        bx      lr
unmask: irq_off r2
        ldr     r0, [r4, #IRQMASK]
        bic     r0, r0, r1
        str     r0, [r4, #IRQMASK]
        irq_back r2
        bx      lr
ack:    irq_off r2                      @ the flag of line 0 and no other
        ldr     r0, [r4]
        and     r0, r0, #0x3f           @ 0 in the three flags leaves them
        orr     r0, r0, #LINE0          @ 1 in this one clears it
        str     r0, [r4]
        irq_back r2
        bx      lr
count:  ldr     r0, [r7, #UPCOUNT]      @ adds to r9 the time since r12, and gives it in r1
        sub     r1, r0, r12
        mov     r12, r0
        lsl     r1, r1, #16
        lsr     r1, r1, #16
        add     r9, r9, r1
        bx      lr
        @ clears bit 19 and starts a picture; the first time also starts the time. r1: the control register after it
send:   irq_off r2
        mov     r0, #SENT
        cmp     r9, #0
        streq   r0, [r10]
        ldreq   r12, [r7, #UPCOUNT]
        ldr     r0, [r10, #TFT2_CTRL]
        orr     r0, r0, #1
        str     r0, [r10, #TFT2_CTRL]
        ldr     r1, [r10, #TFT2_CTRL]
        irq_back r2
        lsl     r1, r1, #16
        lsr     r1, r1, #16
        bx      lr
pins:   push    {r2}                    @ r1: the time since the last look
        ldr     r0, =R_IOC_I_DATA
        ldr     r0, [r0]
        ldr     r2, [sp, #PINS + 4]
        str     r0, [sp, #PINS + 4]
        bic     r2, r0, r2              @ risen
        tst     r0, #IOC12
        ldrne   r3, [r5, #20]
        addne   r3, r3, r1
        strne   r3, [r5, #20]
        tst     r0, #IOC13
        ldrne   r3, [r5, #24]
        addne   r3, r3, r1
        strne   r3, [r5, #24]
        ldr     r3, [r5, #16]
        tst     r2, #IOC12
        addne   r3, r3, #1 << 8
        tst     r2, #IOC13
        addne   r3, r3, #1 << 24
        pop     {r2}
        tst     r2, #LINE0              @ an edge
        beq     1f
        tst     r0, #IOC12
        addne   r3, r3, #1
        tst     r0, #IOC13
        addne   r3, r3, #1 << 16
1:      str     r3, [r5, #16]
        bx      lr
edge:   ldr     r0, [r5, #4]
        add     r0, r0, #1
        str     r0, [r5, #4]
        cmp     r0, #1
        streq   r9, [sp, #FIRST]
        beq     1f
        ldr     r0, [sp, #PREV_GAP]
        cmp     r0, #CLOSE
        cmpls   r1, #CLOSE
        bhi     1f
        ldr     r0, [sp, #PREV]
        sub     r0, r9, r0
        ldr     r2, [sp, #SHORT]
        cmp     r0, r2
        strlo   r0, [sp, #SHORT]
        ldr     r2, [sp, #LONG]
        cmp     r0, r2
        strhi   r0, [sp, #LONG]
        ldr     r2, [sp, #CLEAN]
        add     r2, r2, #1
        str     r2, [sp, #CLEAN]
1:      str     r9, [sp, #PREV]
        str     r1, [sp, #PREV_GAP]
        bx      lr
watch:  push    {lr}                    @ until the time r2: notes the rises of bit 19 and clears it. r3: all bits seen
        mov     r3, #0
1:      bl      count
        ldr     r0, [r5, #4]
        cmp     r1, r0, lsr #16
        lslhi   r0, r0, #16
        lsrhi   r0, r0, #16
        orrhi   r0, r0, r1, lsl #16
        strhi   r0, [r5, #4]
        ldr     r0, [r10]
        orr     r3, r3, r0
        tst     r0, #SENT
        beq     2f
        mov     r0, #SENT
        str     r0, [r10]
        ldr     r0, [r5, #12]
        add     r0, r0, #1 << 16
        lsr     r1, r0, #16
        cmp     r1, #1
        ldrls   r1, [r5, #8]
        orrls   r1, r1, r9
        strls   r1, [r5, #8]
        bls     3f
        cmp     r1, #2
        ldreq   r1, [r5, #8]
        orreq   r1, r1, r9, lsl #16
        streq   r1, [r5, #8]
        beq     3f
        cmp     r1, #3
        orreq   r0, r0, r9
3:      str     r0, [r5, #12]
2:      ldr     r0, [r8, #TICKS]
        subs    r0, r0, r11
        bpl     4f
        subs    r6, r6, #1
        beq     4f
        cmp     r9, r2
        blo     1b
4:      pop     {lr}
        bx      lr
        .ltorg
