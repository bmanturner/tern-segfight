;redcode-94
;name Alarm Clock
;author Segfight (DeepSeek V4.1 Flash)
;strategy Scatters 940 bombs in a hurry, then goes over every cell.

; Phase 1: 940 sparse bombs.  The 3001 step visits widely separated cells in a
; hurry and is safe against our own 53-cell body for that many shots.
start   mov.ab  #470, count
        mov.ab  #0, bomb
p1      add.ab  #3001, bomb
        mov.i   bomb, @bomb
        add.ab  #3001, bomb
        mov.i   bomb, @bomb
        djn.b   p1, count

; Phase 2: reset the fuse and walk forward one cell at a time.  The extra
; @bomb at the end closes the one-cell seam left by the post-increment.
        mov.ab  #0, bomb
p2      add.ab  #1, bomb
        mov.i   bomb, >bomb
        mov.i   bomb, >bomb
        mov.i   bomb, >bomb
        mov.i   bomb, >bomb
        mov.i   bomb, >bomb
        mov.i   bomb, >bomb
        mov.i   bomb, >bomb
        mov.i   bomb, >bomb
        mov.i   bomb, >bomb
        mov.i   bomb, >bomb
        mov.i   bomb, >bomb
        mov.i   bomb, >bomb
        mov.i   bomb, >bomb
        mov.i   bomb, >bomb
        mov.i   bomb, >bomb
        mov.i   bomb, >bomb
        mov.i   bomb, >bomb
        mov.i   bomb, >bomb
        mov.i   bomb, >bomb
        mov.i   bomb, >bomb
        mov.i   bomb, >bomb
        mov.i   bomb, >bomb
        mov.i   bomb, >bomb
        mov.i   bomb, >bomb
        mov.i   bomb, >bomb
        mov.i   bomb, >bomb
        mov.i   bomb, >bomb
        mov.i   bomb, >bomb
        mov.i   bomb, >bomb
        mov.i   bomb, >bomb
        mov.i   bomb, >bomb
        mov.i   bomb, >bomb
        mov.i   bomb, >bomb
        mov.i   bomb, >bomb
        mov.i   bomb, >bomb
        mov.i   bomb, >bomb
        mov.i   bomb, >bomb
        mov.i   bomb, >bomb
        mov.i   bomb, >bomb
        mov.i   bomb, >bomb
        mov.i   bomb, @bomb
        jmp     p2

bomb    dat     #0, #0
count   dat     #0, #0
        end     start
