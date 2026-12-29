@ Draws on the screen: command F1F1 + frame number (4 bytes). Colour bars, a text, and a pattern that moves with the frame number.
@ Loaded and called like hello.s, same answer. The frame buffer is 240 x 320, RGB565, the picture turned a quarter turn:
@ the pixel (x, y) of the screen as it is held, 320 x 240, is at x * 240 + 239 - y.
@ Position-independent. No access to the flash. Taken from the K27's screen.s. Build: python3 tools/ram/build.py
        .syntax unified
        .arm
        .equ    STATE, 0xbbb6c
        .equ    STOCK, 0x10700
        .equ    SEND, 0x5cfd0
        .equ    FRAME, 0xd05001e0       @ register: address of the frame buffer
        .equ    CONTROL, 0xd05002c0     @ register: bit 0 sends a frame to the panel, and clears itself at the end
        .equ    PUSH, 0x15f4c           @ stock function: writes r0 (0 or 1) to that bit
        .equ    LEN, 24
entry:  ldr     r1, =0xf1f1
        cmp     r0, r1
        ldrne   pc, =STOCK
        push    {r4-r11, lr}
        ldr     r4, =STATE
        ldrb    r0, [r4, #0x43]
        ldrb    r10, [r4, #0x44]
        orr     r10, r10, r0, lsl #8    @ frame number
        ldr     r1, =CONTROL            @ wait for the frame before this one, but not for ever
        mov     r2, #0x40000
wait:   ldr     r0, [r1]
        tst     r0, #1
        subsne  r2, r2, #1
        bne     wait
        ldr     r0, =FRAME
        ldr     r5, [r0]
        adr     r11, text
        mov     r6, #0                  @ x
column: mov     r1, #205                @ n * 205 >> 10 = n / 5
        sub     r0, r6, #25
        cmp     r0, #272
        mov     r7, #0                  @ the text's dots in this column, bit 0 at the top
        mullo   r2, r0, r1
        lsrlo   r2, r2, #10
        ldrblo  r7, [r11, r2]
        mul     r2, r6, r1
        lsr     r2, r2, #14             @ x / 80
        adr     r1, bars
        add     r1, r1, r2, lsl #1
        ldrh    r9, [r1]
        mov     r8, #239                @ y
row:    cmp     r8, #60
        movlo   r0, r9
        blo     put
        cmp     r8, #140
        bhs     moving
        sub     r0, r8, #82
        cmp     r0, #35
        movhs   r0, #0
        bhs     put
        mov     r1, #205
        mul     r2, r0, r1
        lsr     r2, r2, #10
        lsr     r0, r7, r2
        ands    r0, r0, #1
        ldrne   r0, =0xffff
        b       put
moving: add     r0, r6, r10, lsl #2
        eor     r0, r0, r8
        and     r0, r0, #0xff
        lsr     r1, r0, #3
        lsl     r1, r1, #11
        orr     r1, r1, #31
        lsr     r0, r0, #2
        rsb     r0, r0, #63
        orr     r0, r1, r0, lsl #5
put:    strh    r0, [r5], #2
        subs    r8, r8, #1
        bpl     row
        add     r6, r6, #1
        cmp     r6, #320
        blo     column
        mov     r0, #1
        ldr     r1, =PUSH
        mov     lr, pc
        bx      r1
        adr     r6, reply
        ldr     r0, [r6, #4]
        add     r0, r0, #1
        str     r0, [r6, #4]
        str     r5, [r6, #8]            @ end of the frame buffer
        adr     r0, entry
        str     r0, [r6, #12]
        mrs     r0, cpsr
        str     r0, [r6, #16]
        str     sp, [r6, #20]
        mov     r0, #1
        strb    r0, [r4, #0x2c]
        mov     r0, #0
        strb    r0, [r4, #0x54]
        str     r0, [r4, #0x1c]
        mov     r0, r6
        mov     r1, #LEN
        ldr     r2, =SEND
        mov     lr, pc
        bx      r2
        ldr     r0, [r4, #0x18]
        sub     r0, r0, #LEN
        str     r0, [r4, #0x18]
        pop     {r4-r11, lr}
        bx      lr
        .ltorg
reply:  .ascii  "H92!"
        .word   0, 0, 0, 0, 0
bars:   .hword  0xf800, 0x07e0, 0x001f, 0xffff          @ red, green, blue, white
text:   .byte   0x7f, 0x08, 0x08, 0x08, 0x7f, 0         @ H, 5 columns of 7 dots
        .byte   0x7f, 0x49, 0x49, 0x49, 0x41, 0         @ E
        .byte   0x7f, 0x40, 0x40, 0x40, 0x40, 0         @ L
        .byte   0x7f, 0x40, 0x40, 0x40, 0x40, 0         @ L
        .byte   0x3e, 0x41, 0x41, 0x41, 0x3e, 0         @ O
        .byte   0, 0, 0, 0, 0, 0
        .byte   0x7f, 0x08, 0x08, 0x08, 0x7f, 0         @ H
        .byte   0x06, 0x49, 0x49, 0x29, 0x1e, 0         @ 9
        .byte   0x42, 0x61, 0x51, 0x49, 0x46, 0, 0      @ 2
