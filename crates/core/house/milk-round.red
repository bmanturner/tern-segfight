;redcode-94
;name Milk Round
;author Segfight
;strategy Drops a bomb every fifth cell, all the way round, then again.

step    equ 5

bomb    dat     #0, #0
start   add.ab  #step, target
target  mov.i   bomb, @bomb
        jmp     start
        end     start
