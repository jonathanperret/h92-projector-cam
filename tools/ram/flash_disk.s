@ flash.inc for the patched firmware in disk mode, to try it while the firmware works. Loaded as hello.s is.
        .equ    STATE, 0xbbb6c
        .equ    CDB, STATE+0x3f
        .equ    STOCK, 0x10700
        .equ    SEND, 0x5cfd0
        .equ    DUE, 0x18
        .equ    RESIDUE, 0x1c
        .equ    PHASE, 0x2c
        .equ    STATUS, 0x54
        .include "flash.inc"
