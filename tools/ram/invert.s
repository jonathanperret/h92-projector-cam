@ Sends the panel one command, 0x21 (colours inverted) or 0x20 (not inverted), then 0x2C: command F1F1 + the command (4 bytes).
@ Any other command ends the panel's memory write, which the stock firmware starts only once, at the end of its set-up table: without
@ the 0x2C, the panel would ignore the pictures that follow.
@ Written through the pins, as the stock firmware does at start (0x77118), with R_TFT2_CTRL at 0 as it is then.
@ Loaded and called like hello.s. Answer: "H92!", then
@ - 1 done, 0 the argument, the pins or the controller are not as expected (nothing written), 2 a picture stays on its way (nothing written);
@ - the levels read on the pins during the write strobe, IOA7-0 in bits 7:0 and IOB3-0 in 11:8, for the command, then for 0x2C;
@ - R_TFT2_CTRL before and after.
@ Position-independent. No access to the flash. Build: python3 tools/ram/build.py
        .syntax unified
        .arm
        .equ    STATE, 0xbbb6c
        .equ    STOCK, 0x10700
        .equ    SEND, 0x5cfd0
        .equ    LEN, 24
        .equ    SENDING, 0xd1a5c        @ the stock firmware's: not 0 while its picture is on its way
        .equ    R_TFT2_CTRL, 0xd05002c0
        .equ    MODE, 0xf0
        .equ    PICTURES, 0xd0          @ TFT_MODE_MEM_ONCE
        .equ    IOA, 0xc0000000         @ IOA0-7 data
        .equ    IOB, 0x20               @ from IOA
        .equ    I_DATA, 0x0
        .equ    O_DATA, 0x4
        .equ    DIR, 0x8
        .equ    ATT, 0xc
        .equ    READ, 1 << 0            @ IOB0 to IOB3, all active low but DATA
        .equ    DATA, 1 << 1
        .equ    SELECT, 1 << 2
        .equ    WRITE, 1 << 3
        .equ    TURNS, 0x80000          @ of 10 instructions: over 36 ms at 144 MHz; a picture takes 16
entry:  ldr     r1, =0xf1f1
        cmp     r0, r1
        ldrne   pc, =STOCK
        push    {r4-r11, lr}
        ldr     r4, =STATE
        adr     r5, reply
        mov     r0, #0
        str     r0, [r5, #4]
        str     r0, [r5, #8]
        str     r0, [r5, #12]
        ldr     r6, =R_TFT2_CTRL
        ldr     r9, [r6]
        str     r9, [r5, #16]
        mov     r7, #IOA
        ldrb    r8, [r4, #0x41]         @ the argument, most significant byte first
        ldrb    r0, [r4, #0x42]
        orr     r8, r0, r8, lsl #8
        ldrb    r0, [r4, #0x43]
        orr     r8, r0, r8, lsl #8
        ldrb    r0, [r4, #0x44]
        orr     r8, r0, r8, lsl #8
        bic     r0, r8, #1
        cmp     r0, #0x20
        bne     answer
        ldr     r0, [r7, #DIR]          @ already plain outputs?
        ldr     r1, [r7, #ATT]
        and     r0, r0, r1
        and     r0, r0, #0xff
        cmp     r0, #0xff
        bne     answer
        ldr     r0, [r7, #IOB + DIR]
        ldr     r1, [r7, #IOB + ATT]
        and     r0, r0, r1
        and     r0, r0, #0xf
        cmp     r0, #0xf
        bne     answer

        ldr     r1, =SENDING
        mov     r2, #TURNS
        mrs     r3, cpsr
wait:   orr     r0, r3, #0xc0           @ interrupts off: no picture can start between the look and the command
        msr     cpsr_c, r0
        ldr     r0, [r1]
        cmp     r0, #0
        ldreq   r9, [r6]
        tsteq   r9, #1
        beq     free
        msr     cpsr_c, r3
        subs    r2, r2, #1
        bne     wait
        mov     r0, #2
        str     r0, [r5, #4]
        b       answer
free:   and     r0, r9, #MODE
        cmp     r0, #PICTURES
        bne     back
        ldr     r10, [r7, #O_DATA]
        ldr     r11, [r7, #IOB + O_DATA]
        and     r0, r11, #SELECT | WRITE | READ
        cmp     r0, #SELECT | WRITE | READ
        bne     back
        mov     r0, #0
        str     r0, [r6]                @ the controller lets go of the pins, which go on at these levels
        mov     r0, r8
        bl      command
        str     r1, [r5, #8]
        mov     r0, #0x2c
        bl      command
        str     r1, [r5, #12]
        str     r10, [r7, #O_DATA]
        str     r11, [r7, #IOB + O_DATA]
        str     r9, [r6]                @ bit 0 is 0: no start
        mov     r0, #1
        str     r0, [r5, #4]
back:   msr     cpsr_c, r3

answer: ldr     r0, [r6]
        str     r0, [r5, #20]
        mov     r0, #1
        strb    r0, [r4, #0x2c]
        mov     r0, #0
        strb    r0, [r4, #0x54]
        str     r0, [r4, #0x1c]
        mov     r0, r5
        mov     r1, #LEN
        ldr     r2, =SEND
        mov     lr, pc
        bx      r2
        ldr     r0, [r4, #0x18]
        sub     r0, r0, #LEN
        str     r0, [r4, #0x18]
        pop     {r4-r11, lr}
        bx      lr

@ r0: the command. Gives the levels in r1, uses r2 and r12. The order is the stock firmware's; each read makes the step before it last longer.
command:
        bic     r2, r11, #SELECT
        str     r2, [r7, #IOB + O_DATA]
        bic     r2, r2, #DATA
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
        ldr     r12, [r7, #IOB + I_DATA]
        and     r12, r12, #0xf
        orr     r1, r1, r12, lsl #8
        orr     r2, r2, #WRITE
        str     r2, [r7, #IOB + O_DATA]
        ldr     r12, [r7, #I_DATA]
        orr     r2, r2, #SELECT
        str     r2, [r7, #IOB + O_DATA]
        ldr     r12, [r7, #I_DATA]
        bx      lr
        .ltorg
reply:  .ascii  "H92!"
        .word   0, 0, 0, 0, 0
