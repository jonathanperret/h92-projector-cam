@ Inverts a square of 64 x 64 pixels in the middle of the screen and sends the picture; a second call puts it back. No argument.
@ Result: 1 when done, 0 when a picture stays on its way or timer F is in use, 2 when ours is not sent within 20 ms; address of the frame
@ buffer; time until the picture is sent, and until bit 0 of R_TFT2_CTRL falls, in units of 256 cycles.
        .include "example.inc"
        .equ    R_TV_FBI_ADDR, 0xd05001e0       @ address of the framebuffer
        .equ    R_TFT2_CTRL, 0xd05002c0         @ bit 0 sends it
        .equ    R_PPU_IRQ_STATUS, 0xd050018c
        .equ    SENT, 1 << 19                   @ write 1 to clear
        .equ    R_TIMERF_CTRL, 0xc00200a0       @ timer 5
        .equ    CTRL, 0x00
        .equ    PRELOAD, 0x08
        .equ    UPCOUNT, 0x10
example:
        ldr     r7, =R_TIMERF_CTRL
        ldr     r8, [r7, #CTRL]
        tst     r8, #1 << 13            @ running?
        bxne    lr
        ldr     r4, =R_TFT2_CTRL
        mov     r2, #0x100000
idle:   ldr     r0, [r4]
        tst     r0, #1
        beq     draw
        subs    r2, r2, #1
        bne     idle
        bx      lr
draw:   ldr     r1, =R_TV_FBI_ADDR
        ldr     r1, [r1]
        str     r1, [r5, #4]
        @ the pixel (x, y) is at x * 240 + 239 - y; the square is x 128 to 191, y 88 to 151
        ldr     r0, =(128 * 240 + 239 - 151) * 2        @ offset of the pixel (128, 151)
        add     r1, r1, r0
        mov     r2, #64                                 @ 64 columns of the screen, each
column: mov     r3, #64                                 @ 64 pixels in a row in memory
pixel:  ldrh    r0, [r1]
        mvn     r0, r0                                  @ invert the colour
        strh    r0, [r1], #2
        subs    r3, r3, #1
        bne     pixel
        add     r1, r1, #(240 - 64) * 2                 @ the same place in the next column
        subs    r2, r2, #1
        bne     column

        ldr     r10, =R_PPU_IRQ_STATUS
        ldr     r9, [r7, #PRELOAD]
        irq_off r11
        mov     r0, #SENT
        str     r0, [r10]               @ clear the end-of-frame flag
        mov     r0, #0
        str     r0, [r7, #PRELOAD]
        ldr     r0, =0x2061             @ run, source B 6 (always on), source A 1 (clock / 256)
        str     r0, [r7, #CTRL]         @ timer F starts at 0
        ldr     r0, [r4]
        orr     r0, r0, #1
        str     r0, [r4]                @ send
wait:   ldr     r3, [r7, #UPCOUNT]
        ldr     r0, [r4]
        tst     r0, #1
        strne   r3, [r5, #12]           @ the last time that bit 0 was 1
        ldr     r0, [r10]
        tst     r0, #SENT
        bne     sent
        cmp     r3, #0x2c00             @ 20 ms at 144 MHz
        blo     wait
        mov     r0, #2
        b       end
sent:   mov     r0, #1
end:    str     r0, [r5]
        str     r3, [r5, #8]
        irq_back r11                    @ the flag is left for the stock firmware's handler
        mov     r0, #1 << 15            @ stop, and clear the overflow flag
        str     r0, [r7, #CTRL]
        str     r9, [r7, #PRELOAD]
        str     r8, [r7, #CTRL]
        bx      lr
        .ltorg
