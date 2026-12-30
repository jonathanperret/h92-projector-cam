@ Copy a small picture into a larger one with DMA, as for a sprite: 32 x 16 pixels into one of 48 x 18, at (8, 1). Channel 3.
@ Argument: 1 the whole rectangle, 2 all but the pixels of the transparent colour, 3 a rectangle filled with one pixel, the second of the source.
@ Pixel i of the source is 0x1000 + i, but the transparent colour where (x + y) % 3 = 0; the target is 0x5555 before.
@ Interrupts are off meanwhile, less than 1 ms.
@ Result: 1 when done, 0 when the channel is in use, 2 when the copy does not end, 0x10 unknown argument; address of the target; time of the
@ copy in units of 256 cycles (timer D, only read); R_DMA_INT at the end; R_DMA_LINE_LEN, R_DMA3_SPRITE_SIZE and R_DMA3_CTRL during the copy.
        .include "example.inc"
        .equ    R_DMA3_CTRL, 0xd03000c0
        .equ    SRC_ADDR, 0x04
        .equ    TAR_ADDR, 0x08
        .equ    TX_COUNT, 0x0c
        .equ    SPRITE_SIZE, 0x10
        .equ    TRANSPARENT, 0x14
        .equ    MISC, 0x18
        .equ    LINE_LEN, 0x1f0 - 0xc0
        .equ    INT, 0x1fc - 0xc0
        .equ    DONE, 0x88                      @ done and failed: bits 3 and 7
        .equ    USED, 0xbc9b4 + 3               @ the stock firmware's table: not 0 when taken
        .equ    TIMERD_UPCOUNT, 0xc0020070
        .equ    KEY, 0xf81f
        .equ    W, 32
        .equ    H, 16
        .equ    TW, 48
        .equ    TH, 18
example:
        sub     r0, r6, #1
        cmp     r0, #2
        movhi   r0, #0x10
        strhi   r0, [r5]
        bxhi    lr
        irq_off r11
        ldr     r4, =R_DMA3_CTRL
        ldr     r0, =USED
        ldrb    r0, [r0]
        cmp     r0, #0
        ldreq   r0, [r4]
        tsteq   r0, #1
        bne     out
        adr     r7, source
        orr     r0, r7, #UNCACHED
        ldr     r1, =KEY
        ldr     r2, =0x1000
        mov     r3, #0                          @ (x + y) % 3
        mov     r8, #H
1:      mov     r9, #W
        mov     r10, r3
2:      cmp     r10, #0
        strheq  r1, [r0], #2
        strhne  r2, [r0], #2
        add     r2, r2, #1
        add     r10, r10, #1
        cmp     r10, #3
        moveq   r10, #0
        subs    r9, r9, #1
        bne     2b
        add     r3, r3, #1
        cmp     r3, #3
        moveq   r3, #0
        subs    r8, r8, #1
        bne     1b
        add     r8, r7, #W * H * 2              @ target
        str     r8, [r5, #4]
        orr     r0, r8, #UNCACHED
        ldr     r1, =0x55555555
        mov     r2, #TW * TH / 2
1:      str     r1, [r0], #4
        subs    r2, r2, #1
        bne     1b
        ldr     r0, [r0, #-4]                   @ all is written before the copy

        ldr     r9, [r4, #MISC]
        ldr     r10, [r4, #LINE_LEN]
        ldr     r12, [r4, #SPRITE_SIZE]
        ldr     r3, [r4, #TRANSPARENT]
        mov     r0, #1 << 9                     @ reset the channel, clear its flags
        str     r0, [r4]
        mov     r0, #DONE
        str     r0, [r4, #INT]
        mov     r0, #W                          @ stride of the source, in pixels
        str     r0, [r4, #SPRITE_SIZE]
        mov     r0, #TW                         @ stride of the destination, in pixels
        str     r0, [r4, #LINE_LEN]
        ldr     r0, =KEY                        @ the transparent colour, 0xF81F
        str     r0, [r4, #TRANSPARENT]
        bic     r0, r9, #0xff0                  @ no time limit
        bic     r0, r0, #1 << 12
        cmp     r6, #2
        orreq   r0, r0, #1 << 12                @ transparent colour on
        str     r0, [r4, #MISC]
        orr     r0, r7, #0x20000000             @ DMA wants the SDRAM's own address
        cmp     r6, #3
        addeq   r0, r0, #2                      @ the second pixel: the first is the transparent colour
        str     r0, [r4, #SRC_ADDR]
        orr     r0, r8, #0x20000000
        add     r0, r0, #(TW + 8) * 2
        str     r0, [r4, #TAR_ADDR]
        mov     r0, #W * H
        str     r0, [r4, #TX_COUNT]
        ldr     r1, =0x1109                     @ halfwords one by one, interrupt, start: as the Generalplus SDK's dma_buffer_copy
        cmp     r6, #3
        orreq   r1, r1, #0x80                   @ the source stays
        ldr     r2, =TIMERD_UPCOUNT
        ldr     r7, [r2]
        str     r1, [r4]
        ldr     r0, [r4, #LINE_LEN]
        str     r0, [r5, #16]
        ldr     r0, [r4, #SPRITE_SIZE]
        str     r0, [r5, #20]
        ldr     r0, [r4]
        str     r0, [r5, #24]
        mov     r6, #0x10000
poll:   ldr     r1, [r4, #INT]
        tst     r1, #DONE
        bne     over
        subs    r6, r6, #1
        bne     poll
over:   ldr     r0, [r2]
        sub     r0, r0, r7
        lsl     r0, r0, #16
        lsr     r0, r0, #16
        str     r0, [r5, #8]
        str     r1, [r5, #12]
        and     r1, r1, #DONE
        cmp     r1, #8
        moveq   r0, #1
        movne   r0, #2
        str     r0, [r5]
        mov     r0, #1 << 9
        str     r0, [r4]
        mov     r0, #DONE
        str     r0, [r4, #INT]
        str     r9, [r4, #MISC]
        str     r10, [r4, #LINE_LEN]
        str     r12, [r4, #SPRITE_SIZE]
        str     r3, [r4, #TRANSPARENT]
out:    irq_back r11
        bx      lr
        .ltorg
        .balign 32
source: .space  W * H * 2 + TW * TH * 2
