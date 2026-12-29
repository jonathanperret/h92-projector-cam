@ Writes the SPI flash from RAM, with its own driver for the flash controller. Included by flash_rom.s (BootROM) and
@ flash_disk.s (firmware in disk mode), which set the addresses. Answers one more USB command, F1F1; all others go to
@ the stock code. Position-independent; at most 960 bytes. Build: python3 tools/ram/build.py
@
@ Command block after F1 F1: operation, address (3 bytes), checksum (4 bytes), most significant byte first.
@   9F  nothing but the answer below
@   20  erase the 4 KiB sector at the address
@   12  program 512 bytes from BUFFER at the address, a multiple of 512; the checksum is that of BUFFER
@   02  the same, but the controller fetches the bytes: from the internal RAM it gets zeros (seen), so do not use it
@ Answer, 12 bytes: result, JEDEC ID, flash status. Result: 0 done; 1 refused, nothing sent to the flash;
@ 2 the controller did not answer; 3 the flash stayed busy.
@
@ The use of the controller (0xC0010000) is that of the firmware: 0x152F8 command, 0x15DAC wait, 0x155B0 put back.
        .syntax unified
        .arm
        .equ    SPIFC, 0xc0010000
        .equ    BUFFER, 0xf8000400
        .equ    LEN, 12
entry:  ldr     r1, =0xf1f1
        cmp     r0, r1
        ldrne   r1, =STOCK
        bxne    r1
        push    {r4-r11, lr}
        mrs     r5, cpsr
        orr     r0, r5, #0xc0           @ nothing else may use the flash meanwhile
        msr     cpsr_c, r0
        ldr     r4, =SPIFC
        ldr     r0, [r4]
        ldr     r1, [r4, #4]
        ldr     r2, [r4, #8]
        ldr     r3, [r4, #0x2c]
        push    {r0-r3, r5}
        sub     sp, sp, #LEN
        mov     r6, #1                  @ refused, until the command proves right
        mov     r7, #0                  @ error 2 or 3; after one, nothing more is sent
        ldr     r2, =CDB
        ldrb    r9, [r2, #2]            @ operation
        ldrb    r10, [r2, #3]           @ address
        ldrb    r0, [r2, #4]
        orr     r10, r0, r10, lsl #8
        ldrb    r0, [r2, #5]
        orr     r10, r0, r10, lsl #8
        cmp     r9, #0x9f
        beq     ok
        cmp     r10, #0x800000
        bhs     done
        cmp     r9, #0x20
        beq     erase
        bic     r0, r9, #0x10
        cmp     r0, #0x02
        bne     done
        movs    r1, r10, lsl #23
        bne     done
        mov     r3, #4                  @ the checksum in the command
1:      ldrb    r12, [r2, #6]
        add     r2, r2, #1
        orr     r1, r12, r1, lsl #8
        subs    r3, r3, #1
        bne     1b
        ldr     r2, =BUFFER
        mov     r3, #128
        mov     r0, #0
2:      ldr     r12, [r2], #4           @ sum = (sum rotated right by 1) + word
        add     r0, r12, r0, ror #1
        subs    r3, r3, #1
        bne     2b
        cmp     r0, r1
        bne     done
page:   bl      enable                  @ twice: a page is 256 bytes
        mov     r0, #0x02
        mov     r1, #0x4000
        mov     r2, #256
        mov     r3, #0
        bl      command
        bl      ready
        add     r10, r10, #256
        tst     r10, #256
        bne     page
        b       ok
erase:  movs    r0, r10, lsl #20
        bne     done
        bl      enable
        mov     r0, #0x20
        mov     r1, #0x2000
        bl      command                 @ r2 and r3 are still 0
        bl      ready
ok:     mov     r6, #0
done:   mov     r0, #0x9f
        bl      get
        str     r0, [sp, #4]
        mov     r0, #0x05
        bl      get
        str     r0, [sp, #8]
        cmp     r7, #0
        moveq   r7, r6
        str     r7, [sp]
        mov     r0, sp
        ldr     r4, =STATE              @ answer, as the stock FD28 does
        mov     r1, #1
        strb    r1, [r4, #PHASE]
        mov     r1, #0
        strb    r1, [r4, #STATUS]
        str     r1, [r4, #RESIDUE]
        ldr     r1, [r4, #DUE]
        sub     r1, r1, #LEN
        str     r1, [r4, #DUE]
        ldr     r3, =SPIFC              @ the controller as it was: the flash shows at 0xB0000000 again
        add     r12, sp, #LEN
        ldmia   r12, {r5-r9}
        str     r5, [r3]
        str     r7, [r3, #8]
        mov     r1, #0
        str     r1, [r3, #0x1c]
        mov     r1, #0x20
        str     r1, [r3, #0x20]
        str     r8, [r3, #0x2c]
        str     r6, [r3, #4]
        msr     cpsr_c, r9
        mov     r1, #LEN
        ldr     r2, =SEND
        mov     lr, pc
        bx      r2
        add     sp, sp, #LEN+20
        pop     {r4-r11, lr}
        bx      lr

enable: mov     r0, #0x06
        mov     r1, #0
        mov     r2, #0
        mov     r3, #0
@ r0 command; r1 what follows it (bits 14-12 of +8; 0 nothing); r2 bytes to write from BUFFER, + 256 for an odd page;
@ r3 bytes to read; r10 address. Keeps r2 and r3 if there is nothing to write.
command:push    {lr}
        mov     r12, #1
        bl      wait
        cmp     r7, #0
        popne   {pc}
        ldr     r5, [r4]
        orr     r12, r5, #0x8000
        str     r12, [r4]
        bic     r5, r5, #0x400
        bic     r5, r5, #0xfc
        orr     r5, r5, #0x100
        cmp     r2, #0
        beq     1f
        tst     r9, #0x10
        biceq   r5, r5, #0x100          @ the controller fetches the data
        orreq   r5, r5, #0x400
1:      mov     r12, r10, lsl #16
        mov     r12, r12, lsr #16
        str     r12, [r4, #0xc]
        mov     r12, r10, lsr #16
        str     r12, [r4, #0x10]
        str     r2, [r4, #0x1c]
        str     r3, [r4, #0x20]
        ldr     r8, =BUFFER
        and     r12, r10, #256
        add     r8, r8, r12
        str     r8, [r4, #0x30]
        ldr     r12, [r4, #0x2c]
        bic     r12, r12, #0xff00
        orr     r12, r12, #1
        str     r12, [r4, #0x2c]
        ldr     r12, [r4, #8]
        mov     r12, r12, lsr #12
        mov     r12, r12, lsl #12
        cmp     r1, #0
        bicne   r12, r12, #0x7000
        orr     r12, r12, r1
        str     r12, [r4, #8]
        str     r5, [r4]
        ldr     r12, [r4, #4]
        bic     r12, r12, #0xff
        bic     r12, r12, #0x2300
        orreq   r12, r12, #0x200
        orr     r12, r12, r0
        str     r12, [r4, #4]           @ starts it
        cmp     r2, #0
        popeq   {pc}
        tst     r9, #0x10
        bne     2f
        mov     r12, #0x2000
        bl      wait
        mov     r5, #0x2000             @ the firmware waits here too
1:      subs    r5, r5, #1
        bne     1b
        pop     {pc}
2:      mov     r3, r8
3:      ldrb    r5, [r3], #1
        str     r5, [r4, #0x14]
        mov     r12, #0x8000
        orr     r12, r12, #1
        bl      wait
        ldr     r5, [r4]
        orr     r5, r5, #0x8000
        str     r5, [r4]
        subs    r2, r2, #1
        bne     3b
        pop     {pc}

wait:   mov     r5, #0x400000           @ until all bits of r12 are set in +0
1:      cmp     r7, #0
        bxne    lr
        ldr     r8, [r4]
        bics    r8, r12, r8
        bxeq    lr
        subs    r5, r5, #1
        moveq   r7, #2
        b       1b

get:    push    {lr}                    @ up to 4 bytes that follow command r0, in r0
        mov     r1, #0x5000
        mov     r2, #0
        mov     r3, #4
        bl      command
        mov     r12, #1
        bl      wait
        mov     r5, #0x400000
1:      cmp     r7, #0
        movne   r0, #0
        popne   {pc}
        subs    r5, r5, #1
        moveq   r7, #2
        ldr     r12, [r4]
        tst     r12, #0x4000
        bne     1b
        str     r2, [r4, #0x18]
        ldr     r0, [r4, #0x18]
        pop     {pc}

ready:  push    {lr}
        mov     r11, #0x100000
1:      mov     r0, #0x05
        bl      get
        tst     r0, #1
        popeq   {pc}
        subs    r11, r11, #1
        bne     1b
        mov     r7, #3
        pop     {pc}
        .ltorg
