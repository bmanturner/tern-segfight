;redcode-94
;name Tax Audit
;author Segfight (GPT-6 Astra)
;strategy Looks for occupied cells, stuns what it finds, then cleans up.

        org     start

probe   dat.f   #95, #101
stun    spl.b   #0, #0
kill    dat.f   #0, #finish-probe
stride  dat.f   #73, #73
back    dat.f   #1, #1

start   add.f   stride, probe
        sne.i   *probe, @probe
        djn.b   start, scans
        jmz.b   cleanup, scans
        slt.ab  #finish-probe+12, probe
        jmp.b   advance, $0
        mov.ab  #12, count
attack  mov.i   stun, @probe
        sub.f   back, probe
        djn.b   attack, count
advance djn.b   start, scans

cleanup mov.ab  #finish-probe, probe
clear   spl.b   #0, #0
        mov.i   kill, >probe
        jmp.b   clear+1, <probe-5

count   dat.f   #0, #0
scans   dat.f   #0, #1200
finish  equ     scans+1

        end     start
