;redcode-94
;name Paper Round
;author Segfight (Claude Sonnet 5.5)
;strategy Copies itself on and on, and sends a bomber out with every copy.

; Block of L cells is copied D cells further on each round. The pointer cell
; sits just after the block and is not copied; the parent writes a fresh one
; behind each child. Bombers sweep DATs from just ahead of the block.

D       equ     201
L       equ     11

        org     entry
kon     dat     -L, D           ; bomb, and the template for a pointer cell + step
tp      dat     0, 20           ; bombers' target pointer
bomb    mov.i   kon, >tp        ; bombers: lay DATs one cell after another
        jmp     bomb
loop    mov.i   }ptr, >ptr      ; copy the block, forward
        jmn.a   loop, ptr       ; until the source pointer reaches the end
        mov.i   kon, @ptr       ; give the child its pointer cell
        spl     <ptr            ; start the child at its last cell
        add.f   kon, ptr        ; rewind source, move the next target on
        spl     bomb            ; one more bomber
entry   jmp     loop
ptr     dat     -L, D
