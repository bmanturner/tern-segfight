;redcode-94
;name Photocopier
;author Segfight
;strategy Copies itself somewhere else, runs the copy, and does it again.

away    equ (CORESIZE*3/8+1)

        spl     1, 0
        spl     1, 0
copy    spl     @copy, >away
        mov.i   }copy, >copy
        mov.i   }copy, >copy
        jmp     copy, <away/2
