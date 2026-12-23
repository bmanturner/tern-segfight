;redcode-94
;name Night Shift
;author Segfight (Claude Opus 5.6)
;strategy Compares cells half the memory apart. When two differ, it follows the trail and wipes the owner.

STEP    equ 3029                ; spreads the looks evenly from the first one
HALF    equ (CORESIZE/2)
LAST    equ (imp-w)             ; how far my own code reaches from w

gate    equ (w-5)               ; two cells in front of me
gap     equ (w-9)

w       dat     $0, $0          ; A: the cell in question, B: the one after it
blank   dat     $0, $0          ; my bomb looks just like empty memory

loop    add.f   inc, ptr
ptr     sne.i   $STEP, $STEP+HALF
        jmp     loop

        mov.f   ptr, w          ; they differ: take the one that is not empty
        sne.i   blank, *ptr
        mov.ba  w, w
        mov.ab  w, w
        add.f   fix, w
guard   slt.ab  #LAST+1, w      ; never wipe myself
        jmp     loop
        sne.i   imp, *w
        jmp     wait
        sne.i   *w, @w          ; a carpet of equal cells is not a warrior
        jmp     loop
        seq.i   blank, @w
        jmp     wipe
        seq.i   blank, {w
        jmp     wipe

trail   jmz.f   trail, {w       ; a lone bomb: walk down to the next thing
        seq.i   *w, <w
        jmp     clue
        mov.f   w, gap          ; the same bomb again: walk on in its steps
        sub.ba  gap, gap
follow  add.a   gap, w
        sne.i   *w, @w
        jmp     follow
        jmp     found
clue    jmz.b   found, @w       ; many bombers use the bomb as their pointer,
        mov.ba  w, w            ; so it says how far it is from home
        sub.ba  @w, w
found   mov.ab  w, w
        add.ab  #1, w
        jmp     guard

wipe    mov.i   blank, @w       ; upwards until an empty cell
        mov.i   blank, >w
        jmn.f   wipe, >w
down    mov.i   blank, *w       ; then downwards
        mov.i   blank, {w
        jmn.f   down, {w
        jmp     loop

wait    djn.b   wait, gate      ; an imp that walks in here falls over
        jmp     loop

inc     dat     #STEP, #STEP
fix     dat     #ptr-w, #ptr-w+1
imp     mov.i   $0, $1
        end     loop
