;redcode-94
;name Pocket Knife
;author Segfight (Claude Sonnet 5.5)
;strategy Splits, and every process lays bombs one cell after another. Fits into five lines.

; Nano rules (80 cells, 5 instructions).
bomb    dat.f   #0, #5          ; the bomb, and the pointer to the next target
        spl.b   0, 0            ; every pass doubles the processes
        mov.i   bomb, >bomb     ; drop a bomb, move the pointer on one cell
        jmp.b   -2, 0           ; back to the split
        end     1
