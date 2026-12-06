# Original freestanding PowerPC64 program for the HOLO differential tests.
# r3: turns, r4: binary64 input bits. Return (bits((2 * x) * x) XOR score).
.text
.globl _start
_start:
    stdu 1, -64(1)
    mflr 0
    std 0, 48(1)
    std 3, 24(1)
    std 4, 32(1)
    li 5, 0
    std 5, 16(1)
loop:
    ld 3, 24(1)
    cmpdi 3, 0
    beq finish
    bl tick
    ld 5, 16(1)
    add 5, 5, 3
    std 5, 16(1)
    ld 3, 24(1)
    addi 3, 3, -1
    std 3, 24(1)
    b loop
finish:
    lfd 1, 32(1)
    fadd 2, 1, 1
    fmul 1, 2, 1
    stfd 1, 32(1)
    ld 3, 32(1)
    ld 4, 16(1)
    lis 12, adjust@ha
    addi 12, 12, adjust@l
    mtctr 12
    bctrl
    ld 0, 48(1)
    mtlr 0
    addi 1, 1, 64
    blr
tick:
    addi 3, 3, 7
    blr
.org 0x100
adjust:
    xor 3, 3, 4
    blr
