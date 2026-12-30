@ Which bits of R_RTC_CTRL run the real-time clock, and does writing the time start a new second?
@ One question is several short commands; the host waits between them, and puts back at the end whatever happened.
@ Argument:
@ - 0x10000 looks for a change of the time, 0.5 s at most. Writes nothing;
@ - 0x20000 + b starts: waits for the next second, 0.55 s at most, then clears bit b of R_RTC_CTRL, 0x8000 or 0x200,
@   or none if b is 0;
@ - 0x30000 + n, after a start: n ticks after that second began, n from 10 to 90, writes the seconds, 10 more than now.
@   With more than 55 ticks still to wait it gives 2 at once;
@ - 0x40000 puts R_RTC_CTRL back, then the time: that of the first start and the ticks since. It writes 0.1 to 0.6 s after
@   a whole second, and only what differs. The stock firmware counts the time in RAM as well, at 0xCCB50, from the
@   interrupt of each second; this copy is made to agree.
@ The other limits are the ticks, then a number of turns. The interrupts of the clock, IRQ 0x11, go on as usual, and the
@ power unit's counter, from which the stock firmware sets this clock at each start, is not touched.
@ Times of day are seconds + minutes << 8 + hours << 16. A moment is the ticks, 10 ms each, and the count of timer D, only
@ read: 16 bits, in units of 256 cycles, 5625 a tick at 144 MHz.
@ Result: 1 when done, 2 when time ran out: ask again. Nothing changed: 0x10 unknown argument, 0x11 the clock is not as
@ expected, its two times differ, midnight is near, or a start is missing or was not put back, 0x12 timer D or the CPU
@ clock is not as expected, 0x13 interrupts or the change of task are off, or the camera has just started. Then:
@ - look: the moment (2 words) and time of the change, the time before it and the last moment it was seen, which may be
@   in an earlier command. With 2, the last look, twice;
@ - start: the moment (2) and time of the new second, the time read after the bit was cleared, R_RTC_CTRL, R_RTC_BUSY;
@ - write: the moment (2), how long bit 15 of R_RTC_BUSY was 1, the time before, the time after, R_RTC_BUSY just after.
@   3 if it stayed at 1;
@ - put back: the time as soon as R_RTC_CTRL was back, before the time was written, as it should be, and at the end;
@   ticks since the first start; what was written: bit 0 the clock, bit 1 the copy. 3 if midnight went by: the time is
@   then left, 4 if the copy could not be made to agree.
        .include "example.inc"
        .equ    R_RTC_SEC, 0xc0040000
        .equ    MIN, 0x04
        .equ    HOUR, 0x08
        .equ    CTRL, 0x50
        .equ    INT_STATUS, 0x54
        .equ    BUSY, 0x5c              @ 14, 13, 15: minutes, hours, seconds
        .equ    RUNNING, 0x8200
        .equ    COPY, 0xccb50           @ days, 16 bits; then a byte each: hours, minutes, seconds
        .equ    LATE, 0x173200          @ 23:50
        .equ    R_TIMERD_CTRL, 0xc0020060
        .equ    PRELOAD, 0x08
        .equ    UPCOUNT, 0x10
        .equ    R_SYSTEM_PLLEN, 0xd000005c
        .equ    MHZ144, 0x1d            @ bits 5:0
        .equ    OS, 0xb52bc             @ a byte each: interrupts under way, locks on task changes
        .equ    TICKS, 0x30             @ 10 ms each
        .equ    FIRST_TICKS, 500
        .equ    TURNS, 2000000
        .equ    IDLE_TURNS, 12000000
        @ kept between commands
        .equ    ACTIVE, 0
        .equ    OLD_CTRL, 4
        .equ    REF_TIME, 8             @ of the first start
        .equ    REF_TICK, 12            @ 0 before it
        .equ    DAYS, 16
        .equ    START_TICK, 20
        .equ    LAST, 24                @ time, tick, count of the last look
state:  .space  36
example:
        push    {lr}
        ldr     r4, =R_RTC_SEC
        ldr     r7, =R_TIMERD_CTRL
        ldr     r8, =OS
        adr     r10, state
        mov     r3, #0x10
        lsl     r9, r6, #16
        lsr     r9, r9, #16             @ b or n
        lsr     r6, r6, #16
        cmp     r6, #2
        beq     2f
        cmp     r6, #3
        beq     3f
        cmp     r9, #0
        bne     out
        cmp     r6, #4
        beq     back                    @ whatever the state of the rest
        cmp     r6, #1
        bne     out
        b       check
2:      cmp     r9, #0
        cmpne   r9, #0x200
        cmpne   r9, #0x8000
        bne     out
        b       check
3:      sub     r0, r9, #10
        cmp     r0, #80
        bhi     out

check:  mov     r3, #0x13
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
        cmp     r6, #2
        beq     start
        cmp     r6, #3
        beq     write

        @ look
        ldr     r0, [r10, #LAST + 4]
        cmp     r0, #0
        bne     1f
        bl      time
        str     r0, [r10, #LAST]
        bl      stamp
1:      ldr     r6, =TURNS
        ldr     r11, [r8, #TICKS]
        add     r11, r11, #50
look:   bl      time
        ldr     r1, [r10, #LAST]
        cmp     r0, r1
        bne     changed
        bl      stamp
        subs    r0, r2, r11
        bpl     1f
        subs    r6, r6, #1
        bne     look
1:      mov     r6, #2
        ldr     r0, [r10, #LAST]
        b       told
changed: mov    r6, #1
told:   str     r0, [r5, #12]
        add     r9, r10, #LAST
        ldmia   r9, {r1-r3}             @ the old ones
        add     r9, r5, #16
        stmia   r9, {r1-r3}
        str     r0, [r10, #LAST]
        bl      stamp
        str     r2, [r5, #4]
        str     r1, [r5, #8]
        mov     r3, r6
        b       out

start:  mov     r3, #0x11
        ldr     r0, [r10, #ACTIVE]
        cmp     r0, #0
        bne     out
        ldr     r0, [r4, #CTRL]
        mvn     r0, r0
        tst     r0, #RUNNING
        bne     out
        ldr     r11, =20000             @ turns
1:      bl      copy                    @ they may differ for as long as an interrupt waits
        mov     r6, r0
        bl      time
        cmp     r0, r6
        beq     1f
        mov     r3, #0x11
        subs    r11, r11, #1
        bne     1b
        b       out
1:      mov     r3, #0x11
        ldr     r0, =LATE
        cmp     r6, r0
        bhs     out
        ldr     r11, [r8, #TICKS]
        add     r11, r11, #55
        ldr     r12, =TURNS
        str     r12, [r5, #4]           @ the turns left, until the results are there
1:      bl      time
        cmp     r0, r6
        bne     1f
        mov     r3, #2
        ldr     r0, [r8, #TICKS]
        subs    r0, r0, r11
        bpl     none
        ldr     r0, [r5, #4]
        subs    r0, r0, #1
        str     r0, [r5, #4]
        bne     1b
none:   mov     r0, #0
        str     r0, [r5, #4]
        b       out
1:      mov     r6, r0
        bl      stamp
        str     r2, [r5, #4]
        str     r1, [r5, #8]
        str     r6, [r5, #12]
        str     r2, [r10, #START_TICK]
        ldr     r0, [r10, #REF_TICK]
        cmp     r0, #0
        bne     1f
        ldr     r0, =COPY
        ldrh    r0, [r0]
        str     r0, [r10, #DAYS]
        str     r6, [r10, #REF_TIME]
        str     r2, [r10, #REF_TICK]
1:      ldr     r0, [r4, #CTRL]
        str     r0, [r10, #OLD_CTRL]    @ for argument 0x40000
        mov     r1, #1
        str     r1, [r10, #ACTIVE]      @ a test is in progress
        cmp     r9, #0
        bicne   r0, r0, r9              @ the bit given in the argument
        strne   r0, [r4, #CTRL]
        ldr     r0, [r4, #BUSY]
        str     r0, [r5, #24]
        ldr     r0, [r4, #CTRL]
        str     r0, [r5, #20]
        bl      time
        str     r0, [r5, #16]
        str     r0, [r10, #LAST]
        bl      stamp
        mov     r3, #1
        b       out

write:  mov     r3, #0x11
        ldr     r0, [r10, #ACTIVE]
        cmp     r0, #0
        beq     out
        ldr     r0, [r4, #BUSY]
        tst     r0, #0xe000
        bne     out
        mov     r3, #2
        ldr     r11, [r10, #START_TICK]
        add     r11, r11, r9
        ldr     r0, [r8, #TICKS]
        sub     r0, r11, r0
        cmp     r0, #55
        bgt     out
        bl      until
        mov     r3, #2
        bne     out
        bl      time
        mov     r3, #0x11
        and     r1, r0, #0xff
        cmp     r1, #45
        bhi     out
        str     r0, [r5, #16]
        add     r6, r1, #10
        ldr     r11, [r8, #TICKS]
        ldr     r9, [r7, #UPCOUNT]
        str     r6, [r4]
        ldr     r0, [r4, #BUSY]
        str     r0, [r5, #24]
        str     r11, [r5, #4]
        str     r9, [r5, #8]
        mov     r0, #1 << 15
        bl      ready
        moveq   r6, #1
        movne   r6, #3
        ldr     r0, [r7, #UPCOUNT]
        sub     r0, r0, r9
        lsl     r0, r0, #16
        lsr     r0, r0, #16
        str     r0, [r5, #12]
        bl      time
        str     r0, [r5, #20]
        str     r0, [r10, #LAST]
        bl      stamp
        mov     r3, r6
        b       out

back:   mov     r3, #0x11
        ldr     r0, [r10, #ACTIVE]
        cmp     r0, #0
        beq     out
        ldr     r0, [r10, #OLD_CTRL]
        ldr     r1, [r4, #CTRL]
        cmp     r0, r1
        strne   r0, [r4, #CTRL]
        bl      time
        str     r0, [r5, #4]
        ldr     r11, [r8, #TICKS]       @ when 0.1 to 0.6 s of a second are gone?
        bl      since
        mov     r2, #0
        cmp     r0, #10
        rsblo   r2, r0, #10
        cmp     r0, #60
        rsbhs   r2, r0, #110
        add     r11, r11, r2
        bl      until
        mov     r3, #2
        bne     out
        ldr     r11, [r8, #TICKS]
        ldr     r0, [r10, #REF_TICK]
        sub     r0, r11, r0
        str     r0, [r5, #20]
        bl      since                   @ r1 whole seconds
        ldr     r0, [r10, #REF_TIME]
        and     r2, r0, #0xff
        add     r1, r1, r2
        lsr     r2, r0, #8
        and     r2, r2, #0xff
        lsr     r0, r0, #16
1:      cmp     r1, #60
        subhs   r1, r1, #60
        addhs   r2, r2, #1
        bhs     1b
1:      cmp     r2, #60
        subhs   r2, r2, #60
        addhs   r0, r0, #1
        bhs     1b
        mov     r3, #3
        cmp     r0, #24
        bhs     out
        orr     r6, r1, r2, lsl #8
        orr     r6, r6, r0, lsl #16
        str     r6, [r5, #12]
        mov     r9, #0                  @ what was written
        bl      time
        str     r0, [r5, #8]
        cmp     r0, r6
        beq     1f
        mov     r9, #1
        lsr     r0, r6, #8              @ in the stock firmware's order
        and     r0, r0, #0xff
        str     r0, [r4, #MIN]
        mov     r0, #1 << 14
        bl      ready
        lsr     r0, r6, #16
        str     r0, [r4, #HOUR]
        mov     r0, #1 << 13
        bl      ready
        and     r0, r6, #0xff
        str     r0, [r4]
        mov     r0, #1 << 15
        bl      ready
1:      str     r9, [r5, #24]

        ldr     r11, =2000              @ turns; the copy, while no interrupt of the clock waits
agree:  irq_off r9
        ldr     r0, [r4, #INT_STATUS]
        tst     r0, #0xe
        bne     1f
        bl      time
        mov     r6, r0
        bl      copy
        ldr     r2, =COPY
        ldrh    r1, [r2]
        ldr     r3, [r10, #DAYS]
        cmp     r0, r6
        cmpeq   r1, r3
        beq     2f
        strh    r3, [r2]
        strb    r6, [r2, #4]
        lsr     r0, r6, #8
        strb    r0, [r2, #3]
        lsr     r0, r6, #16
        strb    r0, [r2, #2]
        ldr     r0, [r5, #24]
        orr     r0, r0, #2
        str     r0, [r5, #24]
2:      ldr     r0, [r4, #INT_STATUS]   @ a second that ended meanwhile: again
        tst     r0, #0xe
1:      irq_back r9                     @ leaves the condition flags
        beq     1f
        subs    r11, r11, #1
        bne     agree
        mov     r3, #4
        b       out
1:      bl      time
        str     r0, [r5, #16]
        mov     r0, #0
        str     r0, [r10, #ACTIVE]
        str     r0, [r10, #LAST + 4]
        mov     r3, #1
out:    str     r3, [r5]
        pop     {lr}
        bx      lr

time:   mov     r12, #100               @ r0: the time of day, read until the seconds agree
1:      ldr     r0, [r4]
        ldr     r1, [r4, #MIN]
        ldr     r2, [r4, #HOUR]
        ldr     r3, [r4]
        cmp     r0, r3
        subsne  r12, r12, #1
        bne     1b
        orr     r0, r0, r1, lsl #8
        orr     r0, r0, r2, lsl #16
        bx      lr

copy:   ldr     r2, =COPY               @ r0: the stock firmware's
        ldrb    r0, [r2, #4]
        ldrb    r1, [r2, #3]
        orr     r0, r0, r1, lsl #8
        ldrb    r1, [r2, #2]
        orr     r0, r0, r1, lsl #16
        bx      lr

stamp:  ldr     r1, [r7, #UPCOUNT]      @ this moment: r2 ticks, r1 count; kept as that of the last look
        ldr     r2, [r8, #TICKS]
        str     r2, [r10, #LAST + 4]
        str     r1, [r10, #LAST + 8]
        bx      lr

since:  ldr     r0, [r10, #REF_TICK]    @ from the first start to tick r11: r1 seconds, r0 ticks more
        sub     r0, r11, r0
        mov     r1, #0
1:      cmp     r0, #100
        subhs   r0, r0, #100
        addhs   r1, r1, #1
        bhs     1b
        bx      lr

until:  ldr     r1, =IDLE_TURNS         @ waits for tick r11; eq if it came
1:      ldr     r0, [r8, #TICKS]
        subs    r0, r0, r11
        bpl     1f
        subs    r1, r1, #1
        bne     1b
        movs    r0, #1
        bx      lr
1:      movs    r0, #0
        bx      lr

ready:  ldr     r1, =100000             @ waits for bit r0 of R_RTC_BUSY to be 0; eq if it is
        ldr     r2, [r8, #TICKS]
        add     r2, r2, #5
1:      ldr     r3, [r4, #BUSY]
        tst     r3, r0
        bxeq    lr
        ldr     r3, [r8, #TICKS]
        subs    r3, r3, r2
        bpl     1f
        subs    r1, r1, #1
        bne     1b
1:      movs    r3, #1
        bx      lr
        .ltorg
