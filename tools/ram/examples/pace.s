@ The refresh rate of the panels: times both, and changes it with the panel's command 0xB1.
@ Argument: 0 times the rises of IOC12 (screen) and IOC13 (projector) for 0.5 s; 0x10000 + h * 0x100 + v sends 0xB1 with
@ h (up to 0x3F: clocks added to each line), v (up to 0x1F: lines added to each refresh) and 4, the clock divider that
@ the stock firmware sends. Its own values are h = 0x0F and v = 0x02: 0x10F02 puts them back.
@ 0xB1 is one of the panel's private commands: 0xFD 0x06 0x08 opens them, 0xFD 0xFA 0xFC closes them, as in the stock
@ firmware's table at 0xB1FB2. Do not go below its values: docs/hardware/camera/screen.md. Then 0x2C, without which the panel would ignore the next pictures. All of it goes with
@ interrupts off and no picture on its way, through the pins, as in ../invert.s.
@ Result:
@ - 1 when done, 2 when time ran out or a picture stayed on its way. Nothing changed: 0x10 unknown argument, 0x11 the
@   pins or the display are not as expected, 0x12 timer D or the CPU clock is not, 0x13 interrupts are off;
@ - for the times: rises of IOC12, time from the first to the last; the same for IOC13; time in all. Units are 256
@   cycles, 562500 a second at 144 MHz;
@ - for the command: bytes sent; those that IOA0 to IOA7 did not show during the write strobe (0 expected); the last one
@   as shown (0x2C expected).
        .include "example.inc"
        .equ    SENDING, 0xd1a5c        @ the stock firmware's: not 0 while its picture is on its way
        .equ    R_TFT2_CTRL, 0xd05002c0
        .equ    IOA, 0xc0000000
        .equ    IOB, 0x20               @ from IOA
        .equ    IOC, 0x40
        .equ    I_DATA, 0x0
        .equ    O_DATA, 0x4
        .equ    DIR, 0x8
        .equ    ATT, 0xc
        .equ    READ, 1 << 0            @ IOB0 to IOB3, all active low but DATA
        .equ    DATA, 1 << 1
        .equ    SELECT, 1 << 2
        .equ    WRITE, 1 << 3
        .equ    R_TIMERD_CTRL, 0xc0020060
        .equ    PRELOAD, 0x08
        .equ    UPCOUNT, 0x10
        .equ    R_SYSTEM_PLLEN, 0xd000005c
        .equ    MHZ144, 0x1d            @ bits 5:0
        .equ    TICKS, 0xb52ec          @ 10 ms each
        .equ    TURNS, 2000000
        .equ    WAITS, 0x80000          @ over 36 ms; a picture takes 16
        .equ    LENGTH, 281250          @ 0.5 s
example:
        push    {lr}
        mov     r7, #IOA
        mov     r3, #0x13
        mrs     r0, cpsr
        tst     r0, #0x80
        bne     out
        cmp     r6, #0
        beq     time

        mov     r3, #0x10
        lsr     r0, r6, #16
        cmp     r0, #1
        bne     out
        tst     r6, #0xc000             @ h
        tsteq   r6, #0xe0               @ v
        bne     out
        mov     r3, #0x11
        ldr     r0, [r7, #DIR]          @ already plain outputs?
        ldr     r1, [r7, #ATT]
        and     r0, r0, r1
        and     r0, r0, #0xff
        cmp     r0, #0xff
        bne     out
        ldr     r0, [r7, #IOB + DIR]
        ldr     r1, [r7, #IOB + ATT]
        and     r0, r0, r1
        and     r0, r0, #0xf
        cmp     r0, #0xf
        bne     out
        adr     r0, h
        lsr     r1, r6, #8
        strb    r1, [r0]
        strb    r6, [r0, #2]

        ldr     r4, =R_TFT2_CTRL
        ldr     r1, =SENDING
        ldr     r2, =WAITS
        mrs     r8, cpsr
wait:   orr     r0, r8, #0xc0           @ interrupts off: no picture can start between the look and the command
        msr     cpsr_c, r0
        ldr     r0, [r1]
        cmp     r0, #0
        ldreq   r9, [r4]
        tsteq   r9, #1
        beq     free
        msr     cpsr_c, r8
        subs    r2, r2, #1
        bne     wait
        mov     r3, #2
        b       out
free:   and     r0, r9, #0xf0
        cmp     r0, #0xd0               @ sends one picture for each start
        bne     back
        ldr     r10, [r7, #O_DATA]
        ldr     r11, [r7, #IOB + O_DATA]
        and     r0, r11, #SELECT | WRITE | READ
        cmp     r0, #SELECT | WRITE | READ
        bne     back
        mov     r0, #0
        str     r0, [r4]                @ the controller lets go of the pins, which go on at these levels
        adr     r6, bytes
send:   ldrb    r0, [r6], #1            @ the byte, then 0 for a command, DATA for its data, 0xFF after the last
        ldrb    r3, [r6], #1
        bl      byte
        ldrb    r0, [r6, #1]
        cmp     r0, #0xff
        bne     send
        str     r10, [r7, #O_DATA]
        str     r11, [r7, #IOB + O_DATA]
        str     r9, [r4]                @ bit 0 is 0: no start
        mov     r3, #1
back:   msr     cpsr_c, r8
        b       out

        @ r0: the byte, r3: 0 or DATA. The order is the stock firmware's; each read makes the step before it last longer.
byte:   bic     r2, r11, #SELECT | DATA
        orr     r2, r2, r3
        str     r2, [r7, #IOB + O_DATA]
        bic     r12, r10, #0xff
        orr     r12, r12, r0
        str     r12, [r7, #O_DATA]
        ldr     r1, [r7, #I_DATA]
        bic     r2, r2, #WRITE
        str     r2, [r7, #IOB + O_DATA]
        ldr     r1, [r7, #I_DATA]
        ldr     r1, [r7, #I_DATA]
        and     r1, r1, #0xff
        str     r1, [r5, #12]
        orr     r2, r2, #WRITE
        str     r2, [r7, #IOB + O_DATA]
        ldr     r12, [r7, #I_DATA]
        orr     r2, r2, #SELECT
        str     r2, [r7, #IOB + O_DATA]
        ldr     r12, [r5, #4]
        add     r12, r12, #1
        str     r12, [r5, #4]
        cmp     r0, r1
        ldrne   r12, [r5, #8]
        addne   r12, r12, #1
        strne   r12, [r5, #8]
        bx      lr
bytes:  .byte   0xfd, 0, 0x06, DATA, 0x08, DATA         @ open the private commands
        .byte   0xb1, 0                                 @ set the refresh rate:
h:      .byte   0x0f, DATA, 0x02, DATA, 0x04, DATA      @ h, v, clock divider
        .byte   0xfd, 0, 0xfa, DATA, 0xfc, DATA         @ close the private commands
        .byte   0x2c, 0                                 @ memory write: ready for the next frame
        .byte   0xff, 0xff
        .balign 4

time:   mov     r3, #0x12
        ldr     r4, =R_TIMERD_CTRL
        ldr     r0, =R_SYSTEM_PLLEN
        ldr     r0, [r0]
        and     r0, r0, #0x3f
        cmp     r0, #MHZ144
        bne     out
        ldr     r0, [r4]
        bic     r0, r0, #1 << 15        @ overflow flag
        ldr     r1, =0x2061             @ run, no interrupt, source B 6 (always on), source A 1 (clock / 256)
        cmp     r0, r1
        bne     out
        ldr     r0, [r4, #PRELOAD]
        cmp     r0, #0
        bne     out
        ldr     r8, =TICKS
        ldr     r11, [r8]
        add     r11, r11, #60
        ldr     r6, =TURNS
        mov     r9, #0
        ldr     r12, [r4, #UPCOUNT]
        ldr     r10, [r7, #IOC + I_DATA]
look:   ldr     r0, [r4, #UPCOUNT]
        sub     r1, r0, r12
        mov     r12, r0
        lsl     r1, r1, #16
        add     r9, r9, r1, lsr #16
        ldr     r0, [r7, #IOC + I_DATA]
        bic     r2, r0, r10             @ risen
        mov     r10, r0
        tst     r2, #1 << 12
        addne   r0, r5, #4
        adrne   r1, first
        beq     1f
        bl      edge
1:
        tst     r2, #1 << 13
        addne   r0, r5, #12
        adrne   r1, first + 4
        beq     1f
        bl      edge
1:
        mov     r3, #1
        ldr     r0, =LENGTH
        cmp     r9, r0
        bhs     timed
        mov     r3, #2
        ldr     r0, [r8]
        subs    r0, r0, r11
        bpl     timed
        subs    r6, r6, #1
        bne     look
timed:  str     r9, [r5, #20]
out:    str     r3, [r5]
        pop     {lr}
        bx      lr
edge:   ldr     r3, [r0]                @ r0: the number and the time in the result; r1: where the first time is kept
        add     r3, r3, #1
        str     r3, [r0]
        cmp     r3, #1
        streq   r9, [r1]
        ldr     r3, [r1]
        sub     r3, r9, r3
        str     r3, [r0, #4]
        bx      lr
        .balign 4
first:  .word   0, 0
        .ltorg
