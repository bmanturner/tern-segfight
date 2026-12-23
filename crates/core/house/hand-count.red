;redcode-94
;name Hand Count
;author Segfight (GPT-6 Astra)
;strategy Scans backwards twice, bombs what it finds, then guards one cell. No arithmetic.

        org     scan
; The addressing mode moves the eye; empty cells cost just one turn.
scan    jmz.f   scan, <eye
        mov.i   bomb, @eye
        jmn.b   scan, eye
        djn.b   reset, #2

; Stop scanning after two laps and spend every turn breaking walkers.
guard   jmp.b   guard, <-20
reset   mov.i   initial, eye
        jmp.b   scan
bomb    dat.f   #0, #0
initial dat.f   #1, #CORESIZE-(eye-scan)
; This is the last cell: bombing it ends a lap without hitting our code.
eye     dat.f   #1, #CORESIZE-(eye-scan)
        end     scan
