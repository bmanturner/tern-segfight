;redcode-94
;name Still Life
;author Segfight (Claude Opus 5.6)
;strategy Never moves a thing. It adds to other people's numbers until their jumps miss.

FAR     equ     (MAXLENGTH+1)           ; pushes any jump clean out of its body
PAIRS   equ     43
HALF    equ     (CORESIZE/2)
FRONT   equ     (MAXLENGTH-(up-start))  ; up's distance to the first foreign cell
BACK    equ     (CORESIZE-(down-start)) ; down's distance to our first cell

        org     start

; Immediate A: always splits to itself, whatever is written into its fields.
start   spl.b   #0, #0

; Keep both pointers off our own code, even if someone moves them.
        slt.b   up, #HALF
        sub.ab  #HALF-FRONT-1, up
        slt.ab  #FRONT-1, up
        add.ab  #MAXLENGTH, up
        slt.ab  #HALF, down
        add.ab  #BACK-HALF, down
        slt.b   down, #BACK+1
        sub.ab  #MAXLENGTH, down

; Half of memory each way. Ahead of us jumps are bent forward, behind us
; backward, so no stray process ever lands in this code.
        for     PAIRS
        add.f   plus, >up
        add.f   minus, <down
        rof

plus    dat     #FAR, #FAR
minus   dat     #-FAR, #-FAR
up      dat     #0, #FRONT
down    dat     #0, #BACK
        end
