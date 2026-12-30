@ Has the image converter copy a small picture, 32 x 16 pixels of 16 bits, each one different. tools/examples.py reads the result, and
@ says where each pixel has gone. The picture and the result are in the free part of the stock firmware's heap, which examples.py checks;
@ nothing is sent to the screen. Interrupts are off meanwhile.
@ Argument: +0x10, but bit 9, its interrupt: 2:0 mode, 5:4, 11, 13:12 and 16. The stock firmware uses 0x12800 (0x64080).
@ Result: 1 when done; 0x10 unknown argument, 0x11 the converter is busy or its interrupt is waiting, 0x12 the stock firmware is drawing:
@ nothing done; 2 when it does not end within some 20 ms; address of the source; of the result, 4096 pixels, all 0xffff before; time in
@ CPU cycles / 256; +0x10 as found; as used; +0x18 at the end.
        .include "example.inc"
        .equ    CONVERTER, 0xc0240000   @ no name in the Generalplus SDK
        .equ    TARGET, 0x04
        .equ    WIDTH, 0x08
        .equ    HEIGHT, 0x0c
        .equ    MODE, 0x10
        .equ    START, 0x14
        .equ    DONE, 0x18
        .equ    SOURCE2, 0x20           @ the stock firmware writes the source here too
        .equ    R_TIMERD_UPCOUNT, 0xc0020070    @ runs at the CPU clock / 256; only read
        .equ    SENDING, 0xd1a5c        @ the stock firmware's: not 0 while it has a picture on its way
        .equ    PICTURE, 0x700000
        .equ    RESULT, 0x704000
        .equ    W, 32
        .equ    H, 16
        .equ    ROOM, 4096
        .equ    TURNS, 100000
example:
        push    {lr}
        mov     r3, #0x10
        ldr     r0, =0x13837
        bics    r0, r6, r0
        bne     out
        ldr     r4, =CONVERTER
        irq_off r11                     @ until the end: less than 1 ms expected, 20 ms at most
        mov     r3, #0x12
        ldr     r0, =SENDING
        ldr     r0, [r0]
        cmp     r0, #0
        bne     back
        mov     r3, #0x11
        ldr     r0, [r4, #START]
        tst     r0, #1
        ldreq   r0, [r4, #DONE]
        tsteq   r0, #1
        bne     back

        mov     r7, #PICTURE
        ldr     r8, =RESULT
        str     r7, [r5, #4]
        str     r8, [r5, #8]
        orr     r1, r7, #UNCACHED
        mov     r0, #0x100              @ pixel n is 0x100 + n
        mov     r2, #W * H
fill:   strh    r0, [r1], #2
        add     r0, r0, #1
        subs    r2, r2, #1
        bne     fill
        orr     r1, r8, #UNCACHED
        ldr     r0, =0xffff
        mov     r2, #ROOM
blank:  strh    r0, [r1], #2
        subs    r2, r2, #1
        bne     blank

        ldmia   r4, {r9, r10}           @ all as found: source, target
        push    {r9, r10}
        ldr     r9, [r4, #WIDTH]
        ldr     r10, [r4, #HEIGHT]
        push    {r9, r10}
        ldr     r9, [r4, #MODE]
        ldr     r10, [r4, #SOURCE2]
        push    {r9, r10}
        str     r9, [r5, #16]
        orr     r0, r7, #0x20000000     @ the SDRAM's own address
        str     r0, [r4]                @ source
        str     r0, [r4, #SOURCE2]      @ the same, as the stock firmware does
        orr     r0, r8, #0x20000000
        str     r0, [r4, #TARGET]       @ destination
        mov     r0, #W
        str     r0, [r4, #WIDTH]
        mov     r0, #H
        str     r0, [r4, #HEIGHT]
        mov     r0, r6
        str     r0, [r4, #MODE]         @ 0x12800 + mode
        ldr     r0, [r4, #MODE]         @ as it reads back, for the results
        str     r0, [r5, #20]
        ldr     r10, =R_TIMERD_UPCOUNT
        ldr     r9, [r10]               @ the time at the start
        mov     r0, #1
        str     r0, [r4, #START]        @ start
        ldr     r2, =TURNS
        mov     r3, #2
wait:   ldr     r0, [r4, #DONE]
        tst     r0, #1
        movne   r3, #1
        bne     ended
        subs    r2, r2, #1
        bne     wait
ended:  ldr     r1, [r10]
        sub     r1, r1, r9
        lsl     r1, r1, #16
        lsr     r1, r1, #16
        str     r1, [r5, #12]
        str     r0, [r5, #24]
        mov     r0, #1
        str     r0, [r4, #DONE]         @ clears it
        pop     {r9, r10}
        str     r10, [r4, #SOURCE2]
        str     r9, [r4, #MODE]
        pop     {r9, r10}
        str     r9, [r4, #WIDTH]
        str     r10, [r4, #HEIGHT]
        pop     {r9, r10}
        str     r9, [r4]
        str     r10, [r4, #TARGET]
back:   irq_back r11
out:    str     r3, [r5]
        pop     {lr}
        bx      lr
        .ltorg
