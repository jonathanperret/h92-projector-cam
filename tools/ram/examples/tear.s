@ A white bar that moves up and down, 300 pixels a second, sent to the panel in step with its refresh or not: is it broken anywhere?
@ Two pictures of our own, at 0x700000 and 0x740000, which must be free: one is sent while the other is drawn.
@ Argument: what to do in bits 3:0, a number in 23:8:
@ - 1 clears both pictures, puts the bar at the top and draws as many small squares as the number, 0 to 9;
@ - 2 moves the bar for 1.4 s; each picture starts at an edge of external line 0, or later by the number, in units of 256 cycles, to 2000;
@ - 3 the same, but each picture starts as soon as the one before is sent;
@ - 4 sends the stock firmware's picture again;
@ - 5 as 2, but at a rise of IOC13, the refresh of the projector's panel, which is polled.
@ The interrupts 0x26 (line 0) and 0x3B (picture sent) of the stock firmware are masked meanwhile, see refresh.s; the others stay on, and with
@ them the watchdog's feeding. The address of the stock firmware's picture is put back at the end of each call.
@ Time comes from timer D, only read; ticks, then a number of turns, are the other limits.
@ Result: 1 when done, 2 time ran out. Nothing changed: 0x10 unknown argument, 0x11 the display, the line or its interrupts are not as
@ expected, 0x12 timer D or the CPU clock is not, 0x13 interrupts or the change of task are off, or the camera has just started, 0x14 the
@ stock firmware's picture is on its way; pictures sent; how many of them found their edge already past; the longest time to draw one; time
@ from the first start to the last; units.
        .include "example.inc"
        .equ    R_INT_KECON, 0xd0100020
        .equ    IRQMASK, 0x10
        .equ    LINE0, 1 << 6
        .equ    LINE_IRQ, 1 << 26
        .equ    SENT_IRQ, 1 << 5
        .equ    R_IOC_I_DATA, 0xc0000040
        .equ    IOC13, 1 << 13
        .equ    R_PPU_IRQ_STATUS, 0xd050018c
        .equ    SENT, 1 << 19
        .equ    FBI_ADDR, 0xd05001e0 - R_PPU_IRQ_STATUS
        .equ    TFT2_CTRL, 0xd05002c0 - R_PPU_IRQ_STATUS
        .equ    SENDING, 0xd1a5c        @ the stock firmware's: not 0 while its picture is on its way
        .equ    R_TIMERD_CTRL, 0xc0020060
        .equ    PRELOAD, 0x08
        .equ    UPCOUNT, 0x10
        .equ    R_SYSTEM_PLLEN, 0xd000005c
        .equ    MHZ144, 0x1d
        .equ    OS, 0xb52bc
        .equ    TICKS, 0x30             @ 10 ms each
        .equ    FIRST_TICKS, 500
        .equ    LENGTH, 140             @ ticks
        .equ    TURNS, 20000000
        .equ    BUFFER, 0x700000
        .equ    BUFFERS_APART, 0x40000
        .equ    WIDTH, 320              @ of the screen as held: lines in memory
        .equ    LINE, 240               @ pixels in a line in memory
        .equ    BAR, 32
        .equ    LOWEST, 170             @ of the bar's upper edge
        .equ    PIXEL, 1875             @ units for the bar to move by one
        .equ    BACK, 0x0010            @ dark blue
        .equ    BAR_COLOUR, 0xffff
        @ state, kept from a call to the next
        .equ    Y, 0
        .equ    STEP, 4
        .equ    REST, 8
        .equ    WHICH, 12               @ picture sent last: 0 or 1
        .equ    OLD, 16                 @ where the bar is in each
        @ on the stack
        .equ    MODE, 0
        .equ    LATER, 4
        .equ    STOCK_PICTURE, 8
        .equ    FIRST, 12               @ 0 until a picture of ours has started
        .equ    LOCALS, 16
example:
        push    {lr}
        sub     sp, sp, #LOCALS
        and     r0, r6, #0xff
        str     r0, [sp, #MODE]
        lsr     r1, r6, #8
        str     r1, [sp, #LATER]
        mov     r3, #0x10
        sub     r2, r0, #1
        cmp     r2, #4
        bhi     out
        cmp     r1, #2000
        bhi     out
        cmp     r0, #1
        bne     sending
        cmp     r1, #9
        bhi     out
        bl      clear_both
        mov     r3, #1
        b       out

sending:
        ldr     r4, =R_INT_KECON
        ldr     r7, =R_TIMERD_CTRL
        ldr     r8, =OS
        ldr     r10, =R_PPU_IRQ_STATUS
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
        bic     r0, r0, #1 << 15
        ldr     r1, =0x2061             @ run, no interrupt, always on, clock / 256
        cmp     r0, r1
        bne     out
        ldr     r0, [r7, #PRELOAD]
        cmp     r0, #0
        bne     out
        mov     r3, #0x11
        ldr     r0, [r10, #TFT2_CTRL]
        and     r0, r0, #0xf1
        cmp     r0, #0xd0
        bne     out
        ldr     r0, [r4]
        and     r0, r0, #7
        cmp     r0, #1
        bne     out
        ldr     r0, [r4, #IRQMASK]
        tst     r0, #LINE_IRQ
        tsteq   r0, #SENT_IRQ
        bne     out
        ldr     r1, =LINE_IRQ | SENT_IRQ
        bl      mask
        ldr     r0, =SENDING
        ldr     r0, [r0]
        cmp     r0, #0
        movne   r3, #0x14
        bne     leave
        ldr     r0, [r10, #FBI_ADDR]
        str     r0, [sp, #STOCK_PICTURE]
        mov     r0, #0
        str     r0, [sp, #FIRST]
        ldr     r6, =TURNS
        ldr     r11, [r8, #TICKS]
        add     r11, r11, #LENGTH
        ldr     r12, [r7, #UPCOUNT]
        adr     r9, state
        ldr     r0, [sp, #MODE]
        cmp     r0, #4
        bne     run
        ldr     r0, [sp, #STOCK_PICTURE]
        bl      start
        b       last

run:    bl      ack                     @ an old edge does not count
frame:  bl      move
        ldr     r0, [r9, #WHICH]
        eor     r0, r0, #1
        str     r0, [r9, #WHICH]
        ldr     lr, [r7, #UPCOUNT]
        push    {lr}
        bl      draw
        pop     {r1}
        ldr     r0, [r7, #UPCOUNT]
        sub     r0, r0, r1
        lsl     r0, r0, #16
        lsr     r0, r0, #16
        ldr     r1, [r5, #12]
        cmp     r0, r1
        strhi   r0, [r5, #12]
        bl      wait_sent
        bne     late
        ldr     r0, [sp, #MODE]
        cmp     r0, #5
        beq     pin
        cmp     r0, #2
        bne     now
        ldr     r0, [r4]                @ the edge
        tst     r0, #LINE0
        beq     1f
        ldr     r0, [r5, #8]
        add     r0, r0, #1
        str     r0, [r5, #8]
1:      bl      limit                   @ ne when the time is over
        bne     late
        ldr     r0, [r4]
        tst     r0, #LINE0              @ the flag of line 0: an edge of IOC12
        beq     1b
        ldr     r1, [r7, #UPCOUNT]      @ the time of the edge
        push    {r1}
        bl      ack                     @ clear the flag
        pop     {r1}
later:  ldr     r2, [sp, #LATER]        @ the delay, 0 for none
2:      ldr     r0, [r7, #UPCOUNT]
        sub     r0, r0, r1
        lsl     r0, r0, #16
        cmp     r2, r0, lsr #16
        bhi     2b
now:    ldr     r0, [r9, #WHICH]        @ the framebuffer just drawn, 0 or 1
        ldr     r1, =BUFFER
        add     r0, r1, r0, lsl #18     @ they are 0x40000 apart
        bl      start                   @ send it
        ldr     r0, [r5, #4]
        add     r0, r0, #1
        str     r0, [r5, #4]
        ldr     r0, [r8, #TICKS]
        subs    r0, r0, r11
        bmi     frame
        b       last
pin:    ldr     r2, =R_IOC_I_DATA
        ldr     r0, [r2]
        tst     r0, #IOC13              @ 1 already: this edge is past
        ldrne   r0, [r5, #8]
        addne   r0, r0, #1
        strne   r0, [r5, #8]
1:      bl      limit
        bne     late
        ldr     r0, [r2]
        tst     r0, #IOC13
        bne     1b
1:      bl      limit
        bne     late
        ldr     r0, [r2]
        tst     r0, #IOC13
        beq     1b
        ldr     r1, [r7, #UPCOUNT]
        b       later
last:   bl      wait_sent
        mov     r3, #1
        beq     back
late:   mov     r3, #2
back:   ldr     r0, [sp, #STOCK_PICTURE]
        str     r0, [r10, #FBI_ADDR]
        bl      ack
leave:  ldr     r1, =LINE_IRQ | SENT_IRQ
        bl      unmask                  @ the flag "picture sent" is left for the handler
out:    str     r3, [r5]
        add     sp, sp, #LOCALS
        pop     {lr}
        bx      lr

state:  .word   0, 1, 0, 0, 0, 0

        @ "equal" while there is time: 200 ms more than the length
limit:  subs    r6, r6, #1
        moveq   r0, #1
        beq     1f
        ldr     r0, [r8, #TICKS]
        sub     r0, r0, r11
        cmp     r0, #20
        movlt   r0, #0
        movge   r0, #1
1:      cmp     r0, #0
        bx      lr
wait_sent:                              @ "equal" when no picture of ours is on its way any more
        push    {lr}
        ldr     r0, [sp, #FIRST + 4]
        cmp     r0, #0
        beq     2f
1:      ldr     r0, [r10]
        tst     r0, #SENT
        bne     2f
        bl      limit
        beq     1b
        pop     {lr}
        bx      lr
2:      cmp     r0, r0
        pop     {lr}
        bx      lr
start:  ldr     r2, [sp, #FIRST]        @ sends the picture at r0
        cmp     r2, #0
        mov     r2, #1
        str     r2, [sp, #FIRST]
        str     r0, [r10, #FBI_ADDR]
        mov     r0, #SENT
        str     r0, [r10]
        ldr     r0, [r10, #TFT2_CTRL]
        orr     r0, r0, #1
        str     r0, [r10, #TFT2_CTRL]
        ldr     r1, [r7, #UPCOUNT]
        ldr     r0, begun
        str     r1, begun
        bxeq    lr
        sub     r0, r1, r0
        lsl     r0, r0, #16
        ldr     r1, [r5, #16]
        add     r1, r1, r0, lsr #16
        str     r1, [r5, #16]
        bx      lr
mask:   irq_off r2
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
        and     r0, r0, #0x3f
        orr     r0, r0, #LINE0
        str     r0, [r4]
        irq_back r2
        bx      lr
move:   ldr     r0, [r7, #UPCOUNT]      @ the bar, by the time since r12
        sub     r1, r0, r12
        mov     r12, r0
        lsl     r1, r1, #16
        ldr     r0, [r9, #REST]
        add     r0, r0, r1, lsr #16
        ldr     r1, [r9, #Y]
        ldr     r2, [r9, #STEP]
        ldr     r3, =PIXEL
1:      cmp     r0, r3
        blo     2f
        sub     r0, r0, r3
        cmp     r1, #LOWEST
        movhs   r2, #-1
        cmp     r1, #0
        moveq   r2, #1
        add     r1, r1, r2
        b       1b
2:      str     r0, [r9, #REST]
        str     r1, [r9, #Y]
        str     r2, [r9, #STEP]
        bx      lr
        @ the bar in picture WHICH, from its old place to Y: the pixel (x, y) is at x * 240 + 239 - y
draw:   push    {r4-r8, lr}
        ldr     r0, [r9, #WHICH]
        ldr     r4, =BUFFER
        add     r4, r4, r0, lsl #18
        add     r1, r9, #OLD
        ldr     r5, [r1, r0, lsl #2]
        ldr     r6, [r9, #Y]
        str     r6, [r1, r0, lsl #2]
        rsb     r5, r5, #LINE - BAR
        rsb     r6, r6, #LINE - BAR
        ldr     r7, =BACK
        ldr     r8, =BAR_COLOUR
        mov     r3, #WIDTH
line:   add     r0, r4, r5, lsl #1
        mov     r2, #BAR
1:      strh    r7, [r0], #2
        subs    r2, r2, #1
        bne     1b
        add     r0, r4, r6, lsl #1
        mov     r2, #BAR
1:      strh    r8, [r0], #2
        subs    r2, r2, #1
        bne     1b
        add     r4, r4, #LINE * 2
        subs    r3, r3, #1
        bne     line
        pop     {r4-r8, lr}
        bx      lr
clear_both:                             @ r1: how many squares
        ldr     r4, =BUFFER
        mov     r7, #2
1:      ldr     r0, =BACK | BACK << 16
        mov     r2, r0
        mov     r3, r0
        mov     r8, r0
        mov     r9, #WIDTH * LINE / 8
        mov     r10, r4
2:      stmia   r10!, {r0, r2, r3, r8}
        subs    r9, r9, #1
        bne     2b
        ldr     r0, =BAR_COLOUR
        mov     r8, r1
        add     r10, r4, #10 * LINE * 2         @ from x = 10
        add     r10, r10, #(239 - 229) * 2      @ y = 220 to 229
3:      subs    r8, r8, #1
        bmi     5f
        mov     r3, #10
4:      mov     r2, #0
6:      strh    r0, [r10, r2]
        add     r2, r2, #2
        cmp     r2, #20
        blo     6b
        add     r10, r10, #LINE * 2
        subs    r3, r3, #1
        bne     4b
        add     r10, r10, #6 * LINE * 2
        b       3b
5:      add     r4, r4, #BUFFERS_APART
        subs    r7, r7, #1
        bne     1b
        adr     r9, state
        mov     r0, #0
        str     r0, [r9, #Y]
        str     r0, [r9, #REST]
        str     r0, [r9, #WHICH]
        str     r0, [r9, #OLD]
        str     r0, [r9, #OLD + 4]
        mov     r0, #1
        str     r0, [r9, #STEP]
        bx      lr
begun:  .word   0
        .ltorg
