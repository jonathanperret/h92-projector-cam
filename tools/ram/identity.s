@ Reads the flash chip's unique number, status registers and three security registers into this code's own buffers, for the F1F1 command.
@ All other commands go on to the stock firmware. The pointer at 0xBBBC4 leads here, as for hello.s.
@ It calls the firmware's own routines, with the commands that its check at 0x71250 sends at each start, 0x4B and 0x48,
@ and with 0x05 and 0x35, which read the status registers (data sheet, 10.5). All four only read. Interrupts are masked meanwhile, so that nothing else uses the flash controller.
@ Position-independent. Build: python3 tools/ram/build.py
        .syntax unified
        .arm
        .equ    STATE, 0xbbb6c          @ the disk code's state
        .equ    STOCK, 0x10700          @ stock dispatcher
        .equ    SEND, 0x5cfd0           @ send(buffer, length)
        .equ    READ, 0x8aa34           @ read(command, address or -1 for none, buffer, length)
        .equ    READ_AT, 0x8aab0        @ the same, always with an address
entry:  ldr     r1, =0xf1f1
        cmp     r0, r1
        ldrne   pc, =STOCK
        push    {r4, r5, r6, r7, r8, lr}
        ldr     r4, =STATE
        mrs     r8, cpsr
        orr     r0, r8, #0x80
        msr     cpsr_c, r0
        mov     r0, #0x05
        mvn     r1, #0
        adr     r2, status
        mov     r3, #4                  @ the same byte, 4 times
        ldr     r7, =READ
        mov     lr, pc
        bx      r7
        mov     r0, #0x35
        mvn     r1, #0
        adr     r2, status + 4
        mov     r3, #4
        mov     lr, pc
        bx      r7
        mov     r0, #0x4b
        mvn     r1, #0
        adr     r2, unique
        mov     r3, #20                 @ 4 dummy bytes, then 16
        mov     lr, pc
        bx      r7
        adr     r5, registers
        mov     r6, #0x1000             @ address of the first register
1:      mov     r0, #0x48
        mov     r1, r6
        mov     r2, r5
        mov     r3, #260                @ 1 dummy byte, 256 bytes, 3 more to end on a word
        ldr     r7, =READ_AT
        mov     lr, pc
        bx      r7
        add     r5, r5, #260
        add     r6, r6, #0x100          @ 4 reads of 256 bytes for each register of 1024
        tst     r6, #0x400
        addne   r6, r6, #0xc00
        cmp     r6, #0x4000
        blo     1b
        msr     cpsr_c, r8
        mov     r0, #1                  @ the answer, as in hello.s
        strb    r0, [r4, #0x2c]
        mov     r0, #0
        strb    r0, [r4, #0x54]
        str     r0, [r4, #0x1c]
        adr     r5, reply
        adr     r0, status
        str     r0, [r5, #4]
        str     r8, [r5, #8]
        mov     r0, r5
        mov     r1, #12
        ldr     r2, =SEND
        mov     lr, pc
        bx      r2
        ldr     r0, [r4, #0x18]         @ bytes still due to the host
        sub     r0, r0, #12
        str     r0, [r4, #0x18]
        pop     {r4, r5, r6, r7, r8, lr}
        bx      lr
        .ltorg
reply:  .ascii  "H92I"
        .word   0, 0                    @ address of the buffers, cpsr
status: .space  8, 0xa5          @ not 0, to tell a read of 0 from no read
unique: .space  20
registers:
        .space  12 * 260
