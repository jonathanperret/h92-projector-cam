@ Reads the image sensor's registers 0x09, 0x0A and 0x0B over I2C, byte by byte as the stock firmware does (0x1BD9C). Nothing is
@ written to the sensor but the number of the register to read. Like the stock firmware, it goes on when an acknowledge is missing.
@ Argument, what to switch on meanwhile, each as the stock firmware does when Camera opens: bit 0 the sensor's clock, bit 1 the image
@ processor's input in R_SYSTEM_MIPI_CTRL, bit 2 the MIPI input. When they are on already, as in disk mode after Camera was open, 0 is
@ enough. The first register is tried up to 4 times, 10 ms apart.
@ The I2C may be off, or as the stock firmware leaves it between two transfers. Then each register is read with interrupts off, and the
@ I2C is left as the stock firmware leaves it after its own reads: queue and interrupt off (0x1BDE8 to 0x1BDFC). When it finds the
@ queue off, it sets it up again itself (0x1C574).
@ Result:
@ - 1 when all was acknowledged, 0 when the I2C, IOC4 or the argument is not as expected (nothing changed), 2 when an acknowledge is
@   missing, 3 when the I2C did not end a step or was taken meanwhile;
@ - the values, register 0x09 in bits 7:0, 0x0A in 15:8, 0x0B in 23:16;
@ - how it went, a byte for each register, in the same order: bits 0 to 2 the address to write, the number, the address to read were
@   acknowledged, bit 3 a step did not end, 7:4 number of tries, 0 when the stock firmware was using the I2C; and in 31:24 R_I2C_ICSR
@   at the end of the very first byte;
@ - pins: IOC4 in bits 0 to 3 (level, output, direction, attribute), levels of IOB4 and IOB5 in 5:4 before the first start and in 7:6
@   after the last stop, R_I2C_MISC as found in 15:8;
@ - read back while they are on: R_SYSTEM_CTRL, R_SYSTEM_MIPI_CTRL, R_CSI_TG_CTRL1.
        .include "example.inc"
        .equ    R_I2C_ICCR, 0xc00b0000
        .equ    ICSR, 0x04
        .equ    IDSR, 0x0c
        .equ    IDEBCLK, 0x10
        .equ    TXCLKLSB, 0x14
        .equ    MISC, 0x18
        .equ    INTRPEND, 1 << 4        @ ICCR: byte done; write 1 to go on
        .equ    ACKEN, 1 << 7           @ ICCR: acknowledge
        .equ    NONACK, 1 << 0          @ ICSR
        .equ    BUSY, 1 << 5            @ ICSR: read; written, 1 is a start and 0 a stop
        .equ    QUEUED, 1 << 7          @ MISC
        .equ    QUEUE_DONE, 1 << 6      @ ICCR: interrupt flag of the queue; write 1 to clear
        .equ    INTREN, 1 << 5          @ ICCR
        .equ    I2C_STATE, 0xbca19          @ the stock firmware's: bit 6 from the start of a queue's transfer to its interrupt
        .equ    MASTER_TX, 0xd0         @ ICSR, with the block on
        .equ    MASTER_RX, 0x90
        .equ    CLOCK, 0x2cf            @ 100 kHz with the CPU at 144 MHz: bits 11:8 in ICCR, 7:0 in TXCLKLSB
        .equ    SENSOR, 0x80
        .equ    FIRST, 0x09
        .equ    LAST, 0x0b
        .equ    TRIES, 4
        .equ    R_IOB_I_DATA, 0xc0000020
        .equ    R_IOC_I_DATA, 0xc0000040
        .equ    R_SYSTEM_MIPI_CTRL, 0xd0000008
        .equ    INPUT_MASK, 0x1f        @ bits 8 and 15 belong to the USB
        .equ    INPUT_ON, 0x19          @ as the stock firmware (0x50634): on, from MIPI
        .equ    R_SYSTEM_CTRL, 0xd000000c
        .equ    SEN_CLK, 0x2900         @ as the stock firmware (0x18F48); 11 is the Generalplus SDK's SEN_48M_SEL
        .equ    R_CSI_TG_CTRL1, 0xd0500244
        .equ    TG_CLK, 0x4800          @ as the stock firmware (0x18F74, 0x18FA8)
        .equ    MIPI, 0xd0f00000        @ bit 0 on
        .equ    MIPI_4, 0x04            @ the stock firmware sets bits 1:0 (0x1D004)
        .equ    MIPI_FLAGS, 0x80        @ write 1 to clear
        .equ    TURNS, 0x8000           @ longest wait, over 1 ms; a byte takes 0.09 ms
        .equ    TURNS_OFF, 0x1000       @ the same with interrupts off, over 0.2 ms
        .equ    MS10, 360000            @ turns of 4 cycles
@ On the stack: IDSR, ICSR, R_SYSTEM_MIPI_CTRL, R_SYSTEM_CTRL, R_CSI_TG_CTRL1, MIPI +0x0 and +0x4 as found;
@ longest wait; the interrupts' state
        .equ    WAIT, 28
        .equ    IRQ, 32
        .equ    FRAME, 36
example:
        push    {lr}
        mov     r11, r6
        ldr     r4, =R_I2C_ICCR
        ldr     r1, =R_IOC_I_DATA       @ then R_IOC_O_DATA, R_IOC_DIR, R_IOC_ATT
        mov     r2, #0
        mov     r3, #0
pins:   ldr     r0, [r1, r3, lsl #2]
        lsr     r0, r0, #4
        and     r0, r0, #1
        orr     r2, r2, r0, lsl r3
        add     r3, r3, #1
        cmp     r3, #4
        blo     pins
        ldr     r7, [r4, #MISC]
        and     r0, r7, #0xff
        orr     r0, r2, r0, lsl #8
        str     r0, [r5, #12]
        ldr     r3, [r4, #ICSR]
        ldr     r8, [r4]
        cmp     r11, #7
        bhi     out
        and     r2, r2, #0xe
        cmp     r2, #0xe                @ IOC4 a plain output at 1, as the stock firmware leaves it
        bne     out
        bl      usable
        bne     out
        ldr     r9, [r4, #IDEBCLK]
        ldr     r10, [r4, #TXCLKLSB]

        sub     sp, sp, #FRAME
        str     r3, [sp, #4]
        tst     r7, #1
        moveq   r0, #TURNS
        movne   r0, #TURNS_OFF
        str     r0, [sp, #WAIT]
        ldr     r0, [r4, #IDSR]
        str     r0, [sp]
        ldr     r1, =R_SYSTEM_MIPI_CTRL
        ldr     r2, =R_CSI_TG_CTRL1
        irq_off r3
        ldr     r0, [r1]
        str     r0, [sp, #8]
        tst     r11, #2
        bicne   r0, r0, #INPUT_MASK
        orrne   r0, r0, #INPUT_ON
        strne   r0, [r1]
        ldr     r0, [r1, #R_SYSTEM_CTRL - R_SYSTEM_MIPI_CTRL]
        str     r0, [sp, #12]
        tst     r11, #1
        orrne   r0, r0, #SEN_CLK
        strne   r0, [r1, #R_SYSTEM_CTRL - R_SYSTEM_MIPI_CTRL]
        ldr     r0, [r2]
        str     r0, [sp, #16]
        orrne   r0, r0, #TG_CLK
        strne   r0, [r2]
        irq_back r3
        ldr     r0, [r1, #R_SYSTEM_CTRL - R_SYSTEM_MIPI_CTRL]
        str     r0, [r5, #16]
        ldr     r0, [r1]
        str     r0, [r5, #20]
        ldr     r0, [r2]
        str     r0, [r5, #24]
        tst     r11, #4
        beq     setup
        ldr     r1, =MIPI
        ldr     r0, [r1]
        str     r0, [sp, #20]
        ldr     r0, [r1, #MIPI_4]
        str     r0, [sp, #24]
        orr     r0, r0, #3
        str     r0, [r1, #MIPI_4]
        ldr     r0, [r1]
        orr     r0, r0, #1
        str     r0, [r1]
setup:  tst     r7, #1                  @ set up already
        bne     ready
        mov     r0, #1                  @ pins to the I2C, no queue
        str     r0, [r4, #MISC]
        mov     r0, #0
        str     r0, [r4]
        mov     r0, #0x10
        str     r0, [r4, #IDEBCLK]
        mov     r0, #CLOCK & 0xff
        str     r0, [r4, #TXCLKLSB]
ready:  bl      ms10
        bl      ms10                    @ the stock firmware waits 20 ms too (0x2EBE8)
        mov     r1, #4
        bl      levels

        mov     r6, #FIRST
next:   mov     r12, #0
again:  tst     r7, #1
        beq     free
        irq_off r3
        str     r3, [sp, #IRQ]
        bl      usable                  @ again: interrupts were on
        bne     taken
        ldr     r0, [r4, #MISC]
        tst     r0, #QUEUED
        beq     free
        bic     r0, r0, #QUEUED
        str     r0, [r4, #MISC]
        ldr     r0, [r4]
        bic     r0, r0, #INTREN | QUEUE_DONE | INTRPEND
        str     r0, [r4]
free:   and     r12, r12, #0xf0
        add     r12, r12, #0x10
        mov     r0, #CLOCK >> 8         @ high part of the clock divider
        mov     r1, #MASTER_TX
        mov     r2, #SENSOR
        bl      start                   @ START, address 0x80: write
        orreq   r12, r12, #1            @ acknowledged
        str     r6, [r4, #IDSR]         @ number of the sensor's register
        bl      go_on                   @ send it
        bl      ack
        orreq   r12, r12, #2
        mov     r1, #MASTER_TX
        bl      stop                    @ STOP
        mov     r0, #ACKEN
        orr     r0, r0, #CLOCK >> 8
        mov     r1, #MASTER_RX
        mov     r2, #SENSOR | 1
        bl      start                   @ START, address 0x81: read
        orreq   r12, r12, #4
        bl      go_on                   @ without ACKEN: the only byte is the last one
        ldr     r3, [r4, #IDSR]         @ the value of the register
        mov     r1, #MASTER_RX
        bl      stop
        tst     r7, #1
        ldrne   r0, [sp, #IRQ]
        msrne   cpsr_c, r0
        and     r0, r12, #0xf
        cmp     r0, #7
        beq     keep
        cmp     r6, #FIRST              @ only the first register is tried again
        bne     keep
        cmp     r12, #TRIES << 4
        bhs     keep
        bl      ms10
        b       again
taken:  ldr     r0, [sp, #IRQ]
        msr     cpsr_c, r0
        mov     r12, #8
        mov     r3, #0
keep:   and     r3, r3, #0xff
        sub     r1, r6, #FIRST
        lsl     r1, r1, #3
        ldr     r0, [r5, #4]
        orr     r0, r0, r3, lsl r1
        str     r0, [r5, #4]
        ldr     r0, [r5, #8]
        orr     r0, r0, r12, lsl r1
        str     r0, [r5, #8]
        tst     r12, #8
        movne   r1, #3
        moveq   r1, #2
        and     r0, r12, #0xf
        cmp     r0, #7
        moveq   r1, #1
        ldr     r0, [r5]
        cmp     r0, r1
        strlo   r1, [r5]                @ the worst of the three
        add     r6, r6, #1
        cmp     r6, #LAST
        bls     next
        mov     r1, #6
        bl      levels

        tst     r7, #1                  @ in use by the stock firmware: left as after its own reads
        bne     mipi
        ldr     r0, [sp]
        str     r0, [r4, #IDSR]
        ldr     r0, [sp, #4]
        str     r0, [r4, #ICSR]         @ BUSY was 0: no start
        bic     r8, r8, #0x50           @ writing 1 to these flags would clear them
        str     r8, [r4]
        str     r9, [r4, #IDEBCLK]
        str     r10, [r4, #TXCLKLSB]
        str     r7, [r4, #MISC]
mipi:   tst     r11, #4
        beq     clocks
        ldr     r1, =MIPI
        ldr     r0, [sp, #20]
        str     r0, [r1]
        ldr     r0, [sp, #24]
        str     r0, [r1, #MIPI_4]
        mov     r0, #0x3f
        str     r0, [r1, #MIPI_FLAGS]
clocks: ldr     r1, =R_SYSTEM_MIPI_CTRL @ only our bits, as they were
        ldr     r2, =R_CSI_TG_CTRL1
        irq_off r3
        tst     r11, #1
        beq     input
        ldr     r0, [r2]
        ldr     r6, [sp, #16]
        bic     r0, r0, #TG_CLK
        and     r6, r6, #TG_CLK
        orr     r0, r0, r6
        str     r0, [r2]
        ldr     r0, [r1, #R_SYSTEM_CTRL - R_SYSTEM_MIPI_CTRL]
        ldr     r6, [sp, #12]
        bic     r0, r0, #SEN_CLK
        and     r6, r6, #SEN_CLK
        orr     r0, r0, r6
        str     r0, [r1, #R_SYSTEM_CTRL - R_SYSTEM_MIPI_CTRL]
input:  tst     r11, #2
        beq     done_on
        ldr     r0, [r1]
        ldr     r6, [sp, #8]
        bic     r0, r0, #INPUT_MASK
        and     r6, r6, #INPUT_MASK
        orr     r0, r0, r6
        str     r0, [r1]
done_on:
        irq_back r3
        add     sp, sp, #FRAME
out:    pop     {lr}
        bx      lr

@ Z set when no transfer is under way, and the I2C is off its pins, or on them with queue and interrupt both on or both off.
usable: ldr     r0, [r4, #ICSR]
        tst     r0, #BUSY
        bxne    lr
        ldr     r0, [r4]
        ldr     r1, [r4, #MISC]
        and     r2, r1, #1              @ on the pins, as when we looked first
        and     r1, r1, #QUEUED | 1
        cmp     r1, #QUEUED | 1
        and     r1, r0, #INTREN | QUEUE_DONE
        eoreq   r1, r1, #INTREN
        cmp     r1, #0
        bxne    lr
        and     r1, r7, #1
        cmp     r1, r2
        bxne    lr
        cmp     r2, #0
        bxeq    lr
        ldr     r1, =I2C_STATE
        ldrb    r1, [r1]
        tst     r1, #QUEUE_DONE         @ the same bit
        bx      lr
@ start and ack return with Z set when the byte was acknowledged. A step that does not end sets bit 3 of r12.
start:  str     r0, [r4]                @ r0 for ICCR, r1 for ICSR, r2 the address
        str     r1, [r4, #ICSR]
        str     r2, [r4, #IDSR]
        ldr     r0, [r4, #ICSR]
        orr     r0, r0, #BUSY
        str     r0, [r4, #ICSR]
        mov     r3, lr
        bl      wait
        mov     lr, r3
        ldrb    r0, [r5, #11]
        cmp     r0, #0
        ldreq   r0, [r4, #ICSR]
        strbeq  r0, [r5, #11]
ack:    ldr     r2, [sp, #WAIT]            @ the stock firmware also gives the bit time to fall (0x1BCE4)
no_ack: ldr     r0, [r4, #ICSR]
        tst     r0, #NONACK
        bxeq    lr
        subs    r2, r2, #1
        bne     no_ack
        tst     r0, #NONACK
        bx      lr
go_on:  mov     r0, #INTRPEND
        orr     r0, r0, #CLOCK >> 8
        str     r0, [r4]
wait:   ldr     r2, [sp, #WAIT]
undone: ldr     r0, [r4]
        tst     r0, #INTRPEND
        bxne    lr
        subs    r2, r2, #1
        bne     undone
        orr     r12, r12, #8
        bx      lr
stop:   str     r1, [r4, #ICSR]
        ldr     r2, [sp, #WAIT]
busy:   ldr     r0, [r4, #ICSR]
        tst     r0, #BUSY
        bxeq    lr
        subs    r2, r2, #1
        bne     busy
        orr     r12, r12, #8
        bx      lr
ms10:   ldr     r0, =MS10
delay:  subs    r0, r0, #1
        bne     delay
        bx      lr
levels: ldr     r0, =R_IOB_I_DATA       @ IOB4 and IOB5 to bits r1 and r1 + 1 of the pins' word
        ldr     r0, [r0]
        lsr     r0, r0, #4
        and     r0, r0, #3
        ldr     r2, [r5, #12]
        orr     r2, r2, r0, lsl r1
        str     r2, [r5, #12]
        bx      lr
        .ltorg
