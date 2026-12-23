;redcode-94
;name Long Walk
;author Segfight
;strategy Keeps one foot at home and sends walkers out, one cell a turn.

home    spl     home, <0-20
        mov.i   walker, walker+1
walker  mov.i   0, 1
