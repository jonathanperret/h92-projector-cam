@ Puts an app of ours in free memory over USB, then starts it in the place of the stock firmware: command F1F1, called by
@ ../run_app.py. Loaded at 0x7FE000 and called like hello.s. After the two bytes F1 F1 comes the operation, then numbers of 3 bytes, most
@ significant first:
@ - 'R' LOW HIGH: the range that the next ones may touch, multiples of 16, all below this program;
@ - 'P' ADDRESS and 8 bytes: put them there, at a multiple of 8;
@ - 'C' ADDRESS LENGTH: CRC-32 of the memory itself, past the cache; length a multiple of 4, 1 MiB at most;
@ - 'G' LENGTH ENTRY and "GO!!": copy LENGTH bytes from LOW, the start of the range, to address 0, and jump to ENTRY. It does not return.
@ Answer: "H92L", 1 done or 0 refused (nothing touched), then the CRC, or what the operation was given first. That of 'G' comes before the copy.
@ None of the operations is a byte that the broker keeps for the flash (0x02, 0x12, 0x20).
@ The state in which the app starts: supervisor mode, ARM, IRQ and FIQ off, all lines masked in the interrupt controller, DMA channels 0 to 3
@ reset, the sound output silent (volume 0, stopped as the stock firmware does after a sound), no picture on its way, the watchdog just fed and still on; all else as the stock firmware left it. The emulator's `take_over`
@ (../../emulator/src/machine.rs) gives the same one: change both together.
@ Position-independent. No access to the flash. Build: python3 tools/ram/build.py
        .syntax unified
        .arm
        .equ    STATE, 0xbbb6c          @ the stock USB disk code's state; the command block starts at +0x3f
        .equ    STOCK, 0x10700          @ stock dispatcher
        .equ    SEND, 0x5cfd0           @ send(buffer, length)
        .equ    LEN, 12
        .equ    UNCACHED, 0xa0000000    @ added to an address of the SDRAM: the same memory, without the cache
        .equ    R_CACHE_CTRL, 0xff000000
        .equ    DRAIN, 0x10             @ R_CACHE_DRAIN_WRITE_BUFFER, from there
        .equ    LOWEST, 0x100000        @ the stock heap begins above
        .equ    MOST, 0x500000          @ the largest app
        .equ    SYSTEM, 0xd0000000
        .equ    R_INT, 0xd0100000
        .equ    R_DMA, 0xd0300000
        .equ    R_DAC, 0xc00e0000
        .equ    R_TIMERE_CTRL, 0xc0020080       @ timer 4, the pace of the sound
        .equ    TURNS, 0x100000         @ of 2 instructions, 4 cycles each: 29 ms at 144 MHz; a picture takes 16
entry:  ldr     r1, =0xf1f1
        cmp     r0, r1
        ldrne   pc, =STOCK
        push    {r4-r11, lr}
        ldr     r4, =STATE
        adr     r5, reply
        add     r0, r4, #0x42           @ the first two numbers
        bl      number
        mov     r7, r1
        bl      number
        mov     r8, r1
        mov     r6, #0                  @ refused
        mov     r9, r7
        ldr     r10, low
        ldr     r11, high
        ldrb    r0, [r4, #0x41]
        cmp     r0, #'R'
        beq     range
        cmp     r0, #'P'
        beq     put
        cmp     r0, #'C'
        beq     crc
        cmp     r0, #'G'
        beq     go
        b       answer

range:  orr     r0, r7, r8
        tst     r0, #15
        bne     answer
        cmp     r7, #LOWEST
        blo     answer
        cmp     r7, r8
        bhs     answer
        adr     r0, entry
        cmp     r8, r0
        bhi     answer
        str     r7, low
        str     r8, high
        b       done

put:    tst     r7, #7
        bne     answer
        mov     r1, #8
        bl      inside
        bne     answer
        add     r0, r4, #0x45           @ the 8 bytes. Through the cache, which writes through to the memory: both get them
        mov     r2, #0
1:      ldrb    r1, [r0, r2]
        strb    r1, [r5, r2]
        add     r2, r2, #1
        cmp     r2, #8
        blo     1b
        ldr     r1, [r5]
        ldr     r2, [r5, #4]
        str     r1, [r7]
        str     r2, [r7, #4]
        bl      drain
        b       done

crc:    orr     r0, r7, r8
        tst     r0, #3
        bne     answer
        cmp     r8, #0
        beq     answer
        cmp     r8, #0x100000
        bhi     answer
        mov     r1, r8
        bl      inside
        bne     answer
        orr     r0, r7, #UNCACHED
        ldr     r3, =0xedb88320
        mvn     r9, #0
1:      ldr     r1, [r0], #4
        eor     r9, r9, r1              @ little endian: 32 bits at once, lowest first
        mov     r2, #32
2:      lsrs    r9, r9, #1
        eorcs   r9, r9, r3
        subs    r2, r2, #1
        bne     2b
        subs    r8, r8, #4
        bne     1b
        mvn     r9, r9
        b       done

go:     ldr     r1, =0x2121             @ "!!"
        ldrb    r0, [r4, #0x4a]
        ldrb    r2, [r4, #0x4b]
        orr     r0, r0, r2, lsl #8
        cmp     r0, r1
        bne     answer
        ldrb    r0, [r4, #0x48]
        ldrb    r2, [r4, #0x49]
        cmp     r0, #'G'
        cmpeq   r2, #'O'
        bne     answer
        cmp     r10, #0                 @ a range was given
        beq     answer
        orr     r0, r7, r8
        tst     r0, #3
        bne     answer
        cmp     r7, #MOST
        bhi     answer
        cmp     r8, r7                  @ the entry point is in the app; so its length is not 0
        bhs     answer
        add     r0, r10, r7
        cmp     r0, r11
        bhi     answer
        ldr     r0, =R_CACHE_CTRL       @ the copy counts on a cache that writes through
        ldr     r0, [r0]
        tst     r0, #4
        bne     answer
        mov     r6, #1
        bl      send

        msr     cpsr_c, #0xd3
        ldr     r0, =R_INT
        mov     r1, #1
        str     r1, [r0, #0x38]         @ R_INT_GMASK
        mvn     r1, #0
        str     r1, [r0, #0x30]         @ R_INT_IRQMASK, and that of lines 1 to 32
        str     r1, [r0, #0x54]
        mov     r1, #0xf
        str     r1, [r0, #0x34]         @ R_INT_FIQMASK
        mov     r1, #0x1c0
        str     r1, [r0, #0x20]         @ R_INT_KECON: external lines off, flags cleared
        ldr     r0, =R_DAC              @ no sound may hang on: first the volume at 0 (as 0x197C8)
        ldr     r1, [r0, #0x2c]         @ R_DAC_PGA
        bic     r1, r1, #0x3f
        str     r1, [r0, #0x2c]
        ldr     r2, =R_TIMERE_CTRL      @ then the timer off (0x197B4)
        ldr     r1, [r2]
        bic     r1, r1, #0x6000
        str     r1, [r2]
        ldr     r1, [r0]                @ R_DAC_CHA_CTRL as after a sound (0x19464)
        orr     r1, r1, #0x40
        str     r1, [r0]
        ldr     r1, [r0]
        ldr     r2, =0xfff0
        and     r1, r1, r2
        str     r1, [r0]
        ldr     r0, =R_DMA
        mov     r1, #1 << 9
        str     r1, [r0]
        str     r1, [r0, #0x40]
        str     r1, [r0, #0x80]
        str     r1, [r0, #0xc0]
        mov     r1, #0xff
        str     r1, [r0, #0x1fc]        @ R_DMA_INT
        ldr     r2, =SYSTEM
        ldr     r3, =0xa005
        str     r3, [r2, #0x2c]         @ R_SYSTEM_WATCHDOG_CLEAR
        mov     r0, #TURNS              @ the answer leaves, and the picture on its way ends
1:      subs    r0, r0, #1
        bne     1b

        @ No stack from here on: it is overwritten. Upwards, since the range is above address 0. Written through the cache, so that a line
        @ in it that holds an old word of the stock firmware gets the new one.
        orr     r0, r10, #UNCACHED
        mov     r1, #0
2:      tst     r1, #0xff0
        streq   r3, [r2, #0x2c]
        ldr     r4, [r0], #4
        str     r4, [r1], #4
        cmp     r1, r7
        blo     2b
        ldr     r0, =R_CACHE_CTRL
        mov     r1, #1
        str     r1, [r0, #DRAIN]
        str     r3, [r2, #0x2c]
        bx      r8

done:   mov     r6, #1
answer: bl      send
        pop     {r4-r11, lr}
        bx      lr

send:   push    {lr}                    @ r6 done or refused, r9 the value
        ldr     r0, =0x4c323948         @ "H92L"
        stm     r5, {r0, r6, r9}
        mov     r0, #1                  @ as the stock FD28 does (0x10598)
        strb    r0, [r4, #0x2c]
        mov     r0, #0
        strb    r0, [r4, #0x54]
        str     r0, [r4, #0x1c]
        mov     r0, r5
        mov     r1, #LEN
        ldr     r2, =SEND
        mov     lr, pc
        bx      r2
        ldr     r0, [r4, #0x18]         @ bytes still due to the host
        sub     r0, r0, #LEN
        str     r0, [r4, #0x18]
        pop     {lr}
        bx      lr
number: ldrb    r1, [r0], #1            @ 3 bytes at r0, which goes on; into r1
        ldrb    r2, [r0], #1
        orr     r1, r2, r1, lsl #8
        ldrb    r2, [r0], #1
        orr     r1, r2, r1, lsl #8
        bx      lr
inside: cmp     r10, #0                 @ are the r1 bytes at r7 in the range? Then Z
        beq     1f
        cmp     r7, r10
        blo     1f
        add     r0, r7, r1              @ both below 2^24: no overflow
        cmp     r0, r11
        bhi     1f
        cmp     r0, r0
        bx      lr
1:      movs    r0, #1
        bx      lr
drain:  ldr     r0, =R_CACHE_CTRL
        mov     r1, #1
        str     r1, [r0, #DRAIN]
        bx      lr
        .ltorg
low:    .word   0
high:   .word   0
reply:  .word   0, 0, 0
