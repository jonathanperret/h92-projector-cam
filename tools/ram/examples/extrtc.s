@ Three questions, for `examples.py extrtc`, `alarmflags` and `pllen`: what the power unit's registers hold, how the flag
@ of its alarm clears, and what bit 15 of R_SYSTEM_PLLEN is.
@ The registers are behind the window EXT_RTC, one number and one datum at a time, and the stock firmware uses it too. It
@ reads (0x13BF4) by writing the number, then 2 to R_EXT_RTC_REQ, waiting for bit 0 of R_EXT_RTC_READY, 100 ms at most,
@ and reading the datum; to write (0x13E34) it writes the number, the datum, then R_EXT_RTC_REQ with bit 0 set, waits in
@ the same way, and then until bit 4 of register 0 is 0. It leaves interrupts on. Its tasks share a semaphore, whose
@ address is at 0xBC86C, but the code of the alarm takes none, nor does the handler of IRQ 0x23.
@ So this program makes each access as that firmware does, but whole, with interrupts off, 3 ms at most each time it
@ waits, and only while the semaphore is free and no access is under way. Then it writes the old number and datum back,
@ and after a read has the old number read again: a task stopped halfway finds what it left. R_EXT_RTC_REQ is not put
@ back: writing it starts an access.
@ Argument, and the words of the result after the first:
@ - 0x10000: the six registers of the window, from R_EXT_RTC_CTRL to R_EXT_RTC_RD_DATA. Writes nothing;
@ - 0x2ccrr: reads c registers, 1 to 8, from r on, all below 0x83, then again. 8 bytes: the first reading; 8 bytes: the
@   second; the longest access, in units of 256 cycles; a byte each: R_EXT_RTC_ADDR at first, as read back just after a
@   number was written, at the end, and 1 if R_EXT_RTC_READY was 1 at first. Writes the number and the command only;
@ - 0x30000: the words at 0xC0150004, 0xC0150008 and 0xC015000C. Writes nothing;
@ - 0x40000: with IRQ 0x23 masked, sets the alarm 0.25 s ahead, waits 0.4 s at most for bit 1 of R_EXTRTC_INT_STATUS,
@   writes 1 to it, then 0 if it is still 1, and puts all back. 0x40001: the same with the alarm 2 s ago.
@   A byte each: the status before, once the alarm was written, at the end of the wait, after the 1, after the 0 (0xFF if
@   not tried), at the end, R_EXTRTC_CTRL, the old mask of the IRQ. Then the counter at first, bits 39:8, 128 a second;
@   ticks waited, 10 ms each, and in the upper half 1 if the bit came; the counter at the end; the longest access, and in
@   the upper half the ticks in all;
@ - 0x40002: puts back what one of these two could not. The bytes, as far as they apply;
@ - 0x6ssss: sets the alarm ssss seconds ahead, 1 to 3600, enables it, and leaves it on: when the stock firmware switches
@   the camera off, it finds the bit and prepares the wake-up (0x646A0). 0x60000: takes the alarm off, clears its flag and
@   writes 0 to its registers. The counter, bits 39:8; the alarm, the same; R_EXTRTC_INT_ENABLE and R_EXTRTC_INT_STATUS
@   read back, a byte each;
@ - 0x50000: with interrupts off, writes R_SYSTEM_PLLEN as it is, reads it, writes it again; then the same with bit 15 at
@   0 in the first write. By then the code is in the cache. The register before; just after bit 15 was written 0; once
@   R_SYSTEM_POWER_STATE was not 0; after the old value was written; R_SYSTEM_POWER_STATE before, meanwhile and after, a
@   byte each; the time in units of 256 cycles, and in the upper half the register after its own value was written.
@ First word: 1 when done; 2 the window was in use for 0.1 s: ask again; 3 an access did not end; 4 not all is put back;
@ 5 register 0 stayed busy; 6 the counter does not hold still or R_SYSTEM_POWER_STATE stayed at 0. Nothing changed: 0x10
@ unknown argument, 0x11 the alarm, the semaphore or R_SYSTEM_PLLEN is not as expected, 0x12 timer D or the CPU clock is
@ not, 0x13 interrupts or the change of task are off, or the camera has just started.
        .include "example.inc"
        .equ    R_EXT_RTC_CTRL, 0xc0050000
        .equ    ADDR, 0x04
        .equ    WR_DATA, 0x08
        .equ    REQ, 0x0c
        .equ    READY, 0x10
        .equ    RD_DATA, 0x14
        .equ    BUSY, 1 << 4            @ of register 0
        .equ    ALARM, 0x21
        .equ    TIME, 0x30
        .equ    INT_STATUS, 0x40
        .equ    INT_ENABLE, 0x50
        .equ    RINGS, 1 << 1           @ of both
        .equ    TRIMMING, 0xc0150000
        .equ    LOCK, 0xbc86c           @ address of the semaphore: kind at 0, 3; count at 8
        .equ    R_INT_IRQMASK, 0xd0100030
        .equ    ALARM_IRQ, 1 << 29      @ 0x23
        .equ    R_TIMERD_CTRL, 0xc0020060
        .equ    PRELOAD, 0x08
        .equ    UPCOUNT, 0x10
        .equ    SYSTEM, 0xd0000000
        .equ    POWER_STATE, 0x3c
        .equ    PLLEN, 0x5c
        .equ    PLLEN_USUAL, 0x971d
        .equ    MHZ144, 0x1d            @ bits 5:0
        .equ    OS, 0xb52bc             @ a byte each: interrupts under way, locks on task changes
        .equ    TICKS, 0x30             @ 10 ms each
        .equ    FIRST_TICKS, 500
        .equ    LIMIT, 1696             @ 3 ms
        .equ    LIMIT_TURNS, 20000
        .equ    TURNS, 300000
        .equ    RING_TICKS, 40
        .equ    RING_TURNS, 2000
        @ kept between commands
        .equ    ACTIVE, 0
        .equ    IDLE, 4                 @ R_EXT_RTC_READY when nothing is under way
        .equ    LONGEST, 8
        .equ    ERROR, 12
        .equ    BACK, 16                @ a number read back
        .equ    OLD_MASK, 20
        .equ    OLD_ALARM, 24           @ 5 bytes
        .equ    NEW_ALARM, 32           @ 5 bytes
        .equ    NOW, 43                 @ 6 bytes, the second on a word
        .equ    FIRST_TICK, 52
state:  .space  56

        @ waits until R_SYSTEM_POWER_STATE is not 0; \value, or 0 after some 2 ms
        .macro  powered value
        mov     r0, #0x4000
1:      ldr     \value, [r4, #POWER_STATE]
        cmp     \value, #0
        bne     2f
        subs    r0, r0, #1
        bne     1b
2:
        .endm

example:
        push    {lr}
        ldr     r4, =R_EXT_RTC_CTRL
        ldr     r7, =R_TIMERD_CTRL
        ldr     r8, =OS
        adr     r10, state
        mov     r3, #0x10
        lsr     r9, r6, #16
        bic     r6, r6, r9, lsl #16     @ the rest
        cmp     r9, #2
        beq     2f
        cmp     r9, #4
        beq     4f
        cmp     r9, #6
        beq     6f
        cmp     r9, #1
        cmpne   r9, #3
        cmpne   r9, #5
        cmpeq   r6, #0
        bne     out
        b       check
2:      lsr     r11, r6, #8             @ how many
        and     r6, r6, #0xff           @ from
        sub     r0, r11, #1
        cmp     r0, #7
        bhi     out
        add     r0, r6, r11
        cmp     r0, #0x83
        bhi     out
        b       check
4:      cmp     r6, #2
        bhi     out
        b       check
6:      cmp     r6, #3600
        bhi     out

check:  mov     r3, #0x13
        mrs     r0, cpsr
        tst     r0, #0x80
        bne     out
        ldrh    r0, [r8]
        cmp     r0, #0
        bne     out
        ldr     r0, [r8, #TICKS]
        str     r0, [r10, #FIRST_TICK]
        cmp     r0, #FIRST_TICKS
        bls     out
        mov     r3, #0x12
        ldr     r0, =SYSTEM
        ldr     r0, [r0, #PLLEN]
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
        cmp     r9, #1
        beq     window
        cmp     r9, #3
        beq     words
        cmp     r9, #5
        beq     pll

        mov     r3, #0x11
        ldr     r0, =LOCK
        ldr     r0, [r0]
        tst     r0, #3
        bne     out
        sub     r1, r0, #1
        cmp     r1, #0x800000
        bhs     out
        ldrb    r1, [r0]
        cmp     r1, #3
        bne     out
        mov     r0, #0
        str     r0, [r10, #LONGEST]
        str     r0, [r10, #ERROR]
        ldr     r1, =TURNS              @ an access under way ends, or is given up by the stock firmware too
        ldr     r2, [r8, #TICKS]
        add     r2, r2, #11
1:      ldr     r0, [r4, #READY]
        ands    r0, r0, #1
        bne     1f
        ldr     r3, [r8, #TICKS]
        subs    r3, r3, r2
        bpl     1f
        subs    r1, r1, #1
        bne     1b
1:      str     r0, [r10, #IDLE]
        cmp     r9, #4
        beq     alarm
        cmp     r9, #6
        beq     wake

        ldr     r0, [r4, #ADDR]
        strb    r0, [r5, #24]
        add     r9, r5, #4              @ the first reading, then the second
1:      mov     r3, #0
2:      str     r3, [r5]
        add     r0, r6, r3
        bl      rd
        bne     failed
        ldr     r3, [r5]
        strb    r0, [r9, r3]
        add     r3, r3, #1
        cmp     r3, r11
        blo     2b
        add     r9, r9, #8
        sub     r0, r9, r5
        cmp     r0, #20
        blo     1b
        ldr     r0, [r10, #LONGEST]
        str     r0, [r5, #20]
        ldr     r0, [r10, #BACK]
        strb    r0, [r5, #25]
        ldr     r0, [r4, #ADDR]
        strb    r0, [r5, #26]
        ldr     r0, [r10, #IDLE]
        strb    r0, [r5, #27]
        mov     r3, #1
        b       out

window: ldmia   r4, {r0-r3, r11, r12}
        add     r9, r5, #4
        stmia   r9, {r0-r3, r11, r12}
        mov     r3, #1
        b       out
words:  ldr     r4, =TRIMMING
        ldmib   r4, {r0-r2}
        add     r9, r5, #4
        stmia   r9, {r0-r2}
        mov     r3, #1
        b       out
failed: ldr     r3, [r10, #ERROR]
out:    str     r3, [r5]
        pop     {lr}
        bx      lr

pll:    ldr     r4, =SYSTEM
        mov     r3, #0x11
        ldr     r2, =PLLEN_USUAL
        irq_off r11
        ldr     r6, [r4, #PLLEN]
        cmp     r6, r2
        beq     1f
        irq_back r11
        b       out
1:      str     r6, [r5, #4]
        mov     r9, r6                  @ first its own value: as the stock firmware does (0x152B4)
pass:   mov     r12, #0
        powered r3
        cmp     r3, #0
        beq     off                     @ nothing written, or its own value
        ldr     r10, [r7, #UPCOUNT]
        str     r9, [r4, #PLLEN]        @ its own value, then with bit 15 = 0
        ldr     r1, [r4, #PLLEN]        @ read back at once
        powered r12                     @ until R_SYSTEM_POWER_STATE is not 0
        ldr     r2, [r4, #PLLEN]        @ and again
        str     r6, [r4, #PLLEN]        @ the old value
        str     r1, [r5, #8]
        str     r2, [r5, #12]
        orr     r12, r3, r12, lsl #8
        powered r3
        orr     r12, r12, r3, lsl #16
        ldr     r2, [r4, #PLLEN]
        str     r2, [r5, #16]
        str     r12, [r5, #20]
        ldr     r0, [r7, #UPCOUNT]
        sub     r0, r0, r10
        strh    r0, [r5, #24]
        cmp     r9, r6
        strheq  r1, [r5, #26]
        biceq   r9, r6, #1 << 15
        beq     pass
        mov     r3, #1
        b       1f
off:    mov     r3, #6
1:      ldr     r2, [r4, #PLLEN]
        cmp     r2, r6
        strne   r6, [r4, #PLLEN]
        movne   r3, #4
        irq_back r11
        b       out

alarm:  cmp     r6, #2
        ldr     r0, [r10, #ACTIVE]
        beq     again
        mov     r3, #0x11
        cmp     r0, #0
        bne     out
        mov     r0, #0
        bl      rd
        bne     failed
        strb    r0, [r5, #10]
        mov     r3, #0x11
        tst     r0, #BUSY
        bne     out
        mov     r0, #INT_ENABLE         @ an alarm is set
        bl      rd
        bne     failed
        mov     r3, #0x11
        cmp     r0, #0
        bne     out
        mov     r0, #INT_STATUS
        bl      rd
        bne     failed
        strb    r0, [r5, #4]
        mov     r3, #0x11
        bics    r0, r0, #1              @ a second may have been flagged
        bne     out
        mov     r9, #0
1:      add     r0, r9, #ALARM
        bl      rd
        bne     failed
        add     r1, r10, #OLD_ALARM
        strb    r0, [r1, r9]
        add     r9, r9, #1
        cmp     r9, #5
        blo     1b
        bl      now
        bne     failed
        str     r0, [r5, #12]
        mov     r3, #0x11
        cmp     r1, #0
        cmpeq   r0, #0x200              @ the first 4 s
        blo     out
        cmp     r1, #0xff
        bhs     out
        cmp     r6, #0
        bne     1f
        adds    r0, r0, #32
        adc     r1, r1, #0
        b       2f
1:      subs    r0, r0, #256
        sbc     r1, r1, #0
2:      str     r0, [r10, #NEW_ALARM]
        strb    r1, [r10, #NEW_ALARM + 4]

        ldr     r2, =R_INT_IRQMASK
        irq_off r11
        ldr     r0, [r2]
        and     r1, r0, #ALARM_IRQ
        str     r1, [r10, #OLD_MASK]
        orr     r0, r0, #ALARM_IRQ
        str     r0, [r2]
        mov     r0, #1
        str     r0, [r10, #ACTIVE]
        irq_back r11
        lsr     r1, r1, #29
        strb    r1, [r5, #11]
        mov     r9, #0
1:      add     r0, r10, #NEW_ALARM
        ldrb    r1, [r0, r9]
        add     r0, r9, #ALARM
        bl      put
        bne     undo
        add     r9, r9, #1
        cmp     r9, #5
        blo     1b
        mov     r0, #INT_STATUS
        bl      rd
        bne     undo
        strb    r0, [r5, #5]
        mov     r0, #INT_ENABLE
        mov     r1, #RINGS
        bl      put
        bne     undo
        ldr     r11, [r8, #TICKS]
        ldr     r9, =RING_TURNS
ring:   mov     r0, #INT_STATUS
        bl      rd
        bne     undo
        strb    r0, [r5, #6]
        ldr     r1, [r8, #TICKS]
        sub     r1, r1, r11
        strh    r1, [r5, #16]
        tst     r0, #RINGS
        bne     came
        cmp     r1, #RING_TICKS
        bhs     rung
        mov     r0, #0x5000             @ other tasks have the window meanwhile
1:      subs    r0, r0, #1
        bne     1b
        subs    r9, r9, #1
        bne     ring
        b       rung
came:   mov     r1, #1
        strh    r1, [r5, #18]
        mov     r1, #0xff
        strb    r1, [r5, #8]
        orr     r1, r0, #RINGS          @ a 1; the other bits as they are
        mov     r0, #INT_STATUS
        bl      put                     @ write r1 to the register r0
        bne     undo
        mov     r0, #INT_STATUS
        bl      rd                      @ read it back
        bne     undo
        strb    r0, [r5, #7]
        tst     r0, #RINGS
        beq     rung                    @ the 1 has cleared it
        bic     r1, r0, #RINGS          @ a 0; the other bits as they are
        mov     r0, #INT_STATUS
        bl      put
        bne     undo
        mov     r0, #INT_STATUS
        bl      rd
        bne     undo
        strb    r0, [r5, #8]
rung:   bl      now
        bne     undo
        str     r0, [r5, #20]
        mov     r9, #1
        b       1f
undo:   ldr     r9, [r10, #ERROR]
1:      bl      putback
        mov     r3, r9
        movne   r3, #4
        b       told
again:  mov     r3, #0x11
        cmp     r0, #0
        beq     out
        bl      putback
        mov     r3, #1
        movne   r3, #4
told:   ldr     r0, [r10, #LONGEST]
        strh    r0, [r5, #24]
        ldr     r0, [r8, #TICKS]
        ldr     r1, [r10, #FIRST_TICK]
        sub     r0, r0, r1
        strh    r0, [r5, #26]
        b       out

wake:   ldr     r0, [r10, #ACTIVE]
        mov     r3, #0x11
        cmp     r0, #0
        bne     out
        mov     r0, #INT_ENABLE
        bl      rd
        bne     failed
        mov     r3, #0x11
        cmp     r6, #0
        beq     1f
        cmp     r0, #0                  @ an alarm is set
        bne     out
        b       2f
1:      cmp     r0, #RINGS              @ only what this program sets is taken off
        cmpne   r0, #0
        bne     out
2:      mov     r0, #INT_ENABLE
        mov     r1, #0
        bl      put
        bne     failed
        mov     r0, #INT_STATUS
        mov     r1, #0
        bl      put
        bne     failed
        bl      now
        bne     failed
        str     r0, [r5, #4]
        adds    r0, r0, r6, lsl #7      @ 128 a second
        adc     r1, r1, #0
        cmp     r6, #0
        moveq   r0, #0
        moveq   r1, #0
        str     r0, [r5, #8]
        str     r0, [r10, #NEW_ALARM]
        strb    r1, [r10, #NEW_ALARM + 4]
        mov     r9, #0
1:      add     r0, r10, #NEW_ALARM
        ldrb    r1, [r0, r9]
        add     r0, r9, #ALARM
        bl      put
        bne     failed
        add     r9, r9, #1
        cmp     r9, #5
        blo     1b
        cmp     r6, #0
        beq     1f
        mov     r0, #INT_ENABLE
        mov     r1, #RINGS              @ bit 1: the alarm
        bl      put                     @ write r1 to the register r0
        bne     failed
1:      mov     r0, #INT_ENABLE
        bl      rd
        bne     failed
        strb    r0, [r5, #12]
        mov     r0, #INT_STATUS
        bl      rd
        bne     failed
        strb    r0, [r5, #13]
        mov     r3, #1
        b       out

putback: push   {r6, r9, lr}            @ eq if all is as before
        mov     r0, #INT_ENABLE
        mov     r1, #0
        bl      put
        bne     3f
        mov     r9, #0
1:      add     r0, r10, #OLD_ALARM
        ldrb    r1, [r0, r9]
        add     r0, r9, #ALARM
        bl      put
        bne     3f
        add     r9, r9, #1
        cmp     r9, #5
        blo     1b
        mov     r9, #0                  @ the flag: a 0, then a 1 if that does not clear it
1:      mov     r0, #INT_STATUS
        bl      rd
        bne     3f
        strb    r0, [r5, #9]
        tst     r0, #RINGS
        beq     1f
        cmp     r9, #1
        bhi     3f
        biclo   r1, r0, #RINGS
        orreq   r1, r0, #RINGS
        add     r9, r9, #1
        mov     r0, #INT_STATUS
        bl      put
        bne     3f
        b       1b
1:      mov     r0, #INT_ENABLE
        bl      rd
        bne     3f
        cmp     r0, #0
        bne     3f
        mov     r9, #0
1:      add     r0, r9, #ALARM
        bl      rd
        bne     3f
        add     r1, r10, #OLD_ALARM
        ldrb    r1, [r1, r9]
        cmp     r0, r1
        bne     3f
        add     r9, r9, #1
        cmp     r9, #5
        blo     1b
        ldr     r2, =R_INT_IRQMASK
        irq_off r6
        ldr     r0, [r2]
        ldr     r1, [r10, #OLD_MASK]
        bic     r0, r0, #ALARM_IRQ
        orr     r0, r0, r1
        str     r0, [r2]
        mov     r0, #0
        str     r0, [r10, #ACTIVE]
        irq_back r6
        cmp     r0, r0
3:      pop     {r6, r9, pc}
        .ltorg

now:    push    {r6, r9, lr}            @ the counter: r0 bits 39:8, r1 bits 47:40; eq if read
        mov     r9, #3
1:      mov     r6, #0                  @ lowest byte first, as the stock firmware does
2:      add     r0, r6, #TIME
        bl      rd
        bne     4f
        add     r1, r10, #NOW
        strb    r0, [r1, r6]
        add     r6, r6, #1
        cmp     r6, #6
        blo     2b
        mov     r0, #TIME
        bl      rd
        bne     4f
        mov     r0, #TIME + 1
        bl      rd
        bne     4f
        ldrb    r1, [r10, #NOW + 1]     @ no carry went by
        sub     r0, r0, r1
        cmp     r0, #64
        bhs     3f
        ldr     r0, [r10, #NOW + 1]
        ldrb    r1, [r10, #NOW + 5]
        cmp     r0, r0
        b       4f
3:      subs    r9, r9, #1
        bne     1b
        mov     r0, #6
        str     r0, [r10, #ERROR]
        movs    r0, #1
4:      pop     {r6, r9, pc}

put:    push    {r6, r9, lr}            @ writes r1 to register r0, and waits until register 0 is not busy; eq if done
        bl      wr
        bne     3f
        ldr     r6, [r8, #TICKS]
        add     r6, r6, #11
        ldr     r9, =5000
1:      mov     r0, #0
        bl      rd
        bne     3f
        tst     r0, #BUSY
        beq     3f
        ldr     r0, [r8, #TICKS]
        subs    r0, r0, r6
        bpl     2f
        subs    r9, r9, #1
        bne     1b
2:      mov     r0, #5
        str     r0, [r10, #ERROR]
        movs    r0, #1
3:      pop     {r6, r9, pc}

wr:     orr     r1, r1, #0x100          @ one access: writes r1 to register r0; eq if done
        b       1f
rd:     mov     r1, #0                  @ the same: r0 is the content of register r0
1:      push    {r5, r6, r9, r11, lr}
        mov     r5, r0
        mov     r6, r1
        ldr     r9, [r8, #TICKS]
        add     r9, r9, #11
        ldr     r3, =TURNS
try:    irq_off r11
        ldr     r0, =LOCK
        ldr     r0, [r0]
        ldrh    r0, [r0, #8]
        cmp     r0, #0
        beq     1f
        ldr     r0, [r10, #IDLE]
        ldr     r1, [r4, #READY]
        bic     r0, r0, r1
        tst     r0, #1
        beq     ours
1:      irq_back r11
        ldr     r0, [r8, #TICKS]
        subs    r0, r0, r9
        bpl     1f
        subs    r3, r3, #1
        bne     try
1:      mov     r0, #2
        b       error
ours:   ldr     r2, [r4, #ADDR]         @ the index and the value found, to restore
        ldr     r12, [r4, #WR_DATA]
        str     r5, [r4, #ADDR]         @ the index of the register
        tst     r6, #0x100              @ ne: a write; eq: a read
        andne   r0, r6, #0xff
        strne   r0, [r4, #WR_DATA]      @ write: the value
        ldrne   r0, [r4, #REQ]
        orrne   r0, r0, #1              @ write: set bit 0
        moveq   r0, #2                  @ read
        str     r0, [r4, #REQ]          @ start the access
        bl      done                    @ poll bit 0 of R_EXT_RTC_READY
        bne     late
        ldr     r0, [r4, #RD_DATA]      @ the value read
        and     r5, r0, #0xff
        ldr     r0, [r4, #ADDR]         @ does the index read back?
        str     r0, [r10, #BACK]
        str     r2, [r4, #ADDR]         @ the old index
        tst     r6, #0x100
        strne   r12, [r4, #WR_DATA]
        bne     1f
        mov     r0, #2                  @ the old number again, for a task that had not read it yet
        str     r0, [r4, #REQ]
        bl      done
        bne     late
1:      irq_back r11
        mov     r0, r5
        cmp     r0, r0
        pop     {r5, r6, r9, r11, pc}
late:   irq_back r11                    @ as long as the stock firmware waits
        ldr     r3, =TURNS
1:      ldr     r0, [r4, #READY]
        tst     r0, #1
        bne     1f
        ldr     r0, [r8, #TICKS]
        subs    r0, r0, r9
        bpl     1f
        subs    r3, r3, #1
        bne     1b
1:      irq_off r11
        str     r2, [r4, #ADDR]
        tst     r6, #0x100
        strne   r12, [r4, #WR_DATA]
        irq_back r11
        mov     r0, #3
error:  str     r0, [r10, #ERROR]
        movs    r0, #1
        pop     {r5, r6, r9, r11, pc}

done:   ldr     r3, =LIMIT_TURNS        @ waits for the end of the access; eq if it came. Keeps r2 and r12
        ldr     r1, [r7, #UPCOUNT]
1:      ldr     r0, [r4, #READY]
        tst     r0, #1
        ldr     r0, [r7, #UPCOUNT]
        sub     r0, r0, r1
        lsl     r0, r0, #16
        lsr     r0, r0, #16
        bne     2f
        cmp     r0, #LIMIT
        bhi     1f
        subs    r3, r3, #1
        bne     1b
1:      movs    r0, #1
        bx      lr
2:      ldr     r1, [r10, #LONGEST]
        cmp     r0, r1
        strhi   r0, [r10, #LONGEST]
        movs    r0, #0
        bx      lr
        .ltorg
