;redcode-94
;name @NAME@
;strategy Drops a bomb every fourth cell until something breaks.

; A working warrior to start from: the Dwarf, by A. K. Dewdney, 1984.
; Change it, or throw it away and write your own.

bomb    dat     #0, #0
start   add.ab  #4, bomb        ; move the target on
        mov.i   bomb, @bomb     ; put a bomb there
        jmp     start
        end     start
