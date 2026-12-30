@ A small app of ours for the tests of the emulator and of the loader (../app.rs), linked at 0: vectors first, ARM state.
@ It says "app" on the serial port, sets the panel up if bit 0 of `flags` is 1, draws, sends the picture (without end if bit 1 is 1),
@ says "sent" when it is over, then feeds the watchdog for ever. With bit 2 it leaves the picture processor off, with bit 3 it switches
@ the serial port on, which holds the screen's data line IOA7, with bit 4 the set-up
@ leaves out bits 6 and 7 of 0xD0000074, which the screen needs after a reset. The tests change `flags`. Build: python3 tools/ram/build.py
        .syntax unified
        .arm
        .equ    IOA, 0xc0000000
        .equ    PPU, 0xd0500000
        .equ    FRAME, 0x300000
        .equ    UART, 0xc0070000
start:  b       entry
        .space  28
flags:  .word   1                       @ at 0x20
entry:  mov     sp, #0x400000
        adr     r0, hello
        bl      say
        ldr     r4, =IOA
        ldr     r5, =PPU
        mov     r0, #0
        str     r0, [r5, #0x2c0]
        ldr     r1, flags
        ldr     r2, =UART
        tst     r1, #8
        ldrne   r0, =0x1060
        strne   r0, [r2, #8]
        tst     r1, #4
        ldreq   r0, =0x1000080          @ R_PPU_ENABLE, as the stock firmware has it
        movne   r0, #0
        str     r0, [r5, #0x1fc]
        ldr     r0, flags
        tst     r0, #1
        beq     draw
        tst     r0, #16
        ldreq   r1, =0xd0000074         @ the screen on: the stock firmware does it before its first picture
        ldreq   r0, [r1]
        orreq   r0, r0, #0xc0
        streq   r0, [r1]
        mov     r0, #0xff
        str     r0, [r4, #0x0c]
        str     r0, [r4, #0x08]
        mov     r0, #0xf
        str     r0, [r4, #0x24]
        str     r0, [r4, #0x2c]
        str     r0, [r4, #0x28]
        adr     r6, table
1:      ldrh    r0, [r6], #2            @ the byte; bit 8 for data, bit 9 at the end
        tst     r0, #0x200
        bne     2f
        tst     r0, #0x100
        moveq   r1, #0x1                @ select and strobe low
        movne   r1, #0x3
        str     r1, [r4, #0x24]
        and     r0, r0, #0xff
        str     r0, [r4, #0x04]
        orr     r1, r1, #0x8
        str     r1, [r4, #0x24]
        mov     r1, #0xf
        str     r1, [r4, #0x24]
        b       1b
2:      mov     r0, #0xef
        str     r0, [r5, #0x2c4]
        ldr     r0, =0x13f
        str     r0, [r5, #0x2d4]
draw:   ldr     r0, =FRAME              @ the pixel (x, y) at x * 240 + 239 - y: the first 16 columns red, the others green,
        ldr     r1, =0xf800             @ and (319, 0), the last but 239, blue
        mov     r2, #16 * 240
        bl      fill
        ldr     r1, =0x07e0
        ldr     r2, =304 * 240
        bl      fill
        mov     r1, #0x1f
        strh    r1, [r0, #-2]
        ldr     r0, =FRAME + 0xa0000000
        str     r0, [r5, #0x1e0]
        mov     r0, #1 << 19
        str     r0, [r5, #0x18c]
        ldr     r0, flags
        tst     r0, #2
        ldreq   r0, =0x20d5
        ldrne   r0, =0x20c5
        str     r0, [r5, #0x2c0]
3:      ldr     r0, [r5, #0x18c]
        tst     r0, #1 << 19
        beq     3b
        adr     r0, sent
        bl      say
4:      ldr     r0, =0xd000002c
        ldr     r1, =0xa005
        str     r1, [r0]
        b       4b
fill:   strh    r1, [r0], #2
        subs    r2, r2, #1
        bne     fill
        bx      lr
say:    ldr     r1, =UART
1:      ldrb    r2, [r0], #1
        cmp     r2, #0
        bxeq    lr
        str     r2, [r1]
        b       1b
        .ltorg
table:  .hword  0x11, 0x3a, 0x155, 0x29, 0x2c, 0x200
hello:  .asciz  "app\n"
sent:   .asciz  "sent\n"
        .balign 4
