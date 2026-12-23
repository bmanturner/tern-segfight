# pmars-check

Compares Segfight's assembler and simulator (`crates/core`) with [pMARS](https://github.com/pmars-org/pmars), the reference Core War simulator.

pMARS is GPL-2.0 and is only run as a program: nothing of it is copied here. The published warriors belong to their authors, so this repository keeps only their names, links, checksums and results.

## Running the checks

Once, from the root of the repository (needs git, make, a C compiler and curl):

```sh
scripts/get-pmars.sh        # builds pMARS twice under target/ext: without and with its debugger
scripts/fetch-warriors.sh   # downloads published warriors to target/ext/warriors
```

Then `cargo run --release -p pmars-check -- <command>`:

| Command | Compares |
|---|---|
| `asm` | Assembled code and start: the warriors in `warriors.tsv`, then random sources. `--all` takes every downloaded warrior, `--files a.red b.red` your own. |
| `state` | All of memory and the processes of every warrior, after battles between random warriors under random rules. |
| `battle` | Published warriors against each other under the usual settings. |
| `rulesets` | Both kinds of battle under the exact rules of every built-in ruleset. `--only ID` takes one. |
| `expected` | The battles recorded in `expected.tsv`. Needs the warriors but not pMARS, and takes under a second. |
| `manifest` | Nothing: it chooses warriors again and writes `warriors.tsv`. |

`--count N` sets how many cases to run. Every run prints its seed, and every mismatch the options that repeat it, with the smallest source or warriors found that still show it. The exit code is 0 if all agree, 1 on a mismatch, and 2 if the check could not run.

After changing the numbers of a built-in ruleset, or the engine on purpose, record the results again: `battle --seed 1 --count 350 --positions 1 --record`, then `rulesets --record`.

## Deliberate differences

`/` stands for a new line. `asm` counts the marked ones under the name in brackets instead of as a mismatch. The others do not occur in the published or random sources; if one turns up, it is reported.

Refused here, accepted by pMARS:

| Difference | Example | pMARS |
|---|---|---|
| P-space (`LDP`, `STP`, `PIN`) does not exist (`Pspace`) | `ldp #1, 2` | runs it |
| A label or `EQU` declared twice is an error (`LabelTwice`) | `x mov 0,1 / x mov 0,2` | warns and drops the second line |
| A warrior needs an instruction (`Empty`) | `x equ 1` | warns |
| The start must lie in the warrior's code | `org 5 / mov 0,1` | warns and starts at 5 |
| Every `FOR` needs its `ROF` | `for 2 / dat 0,1` | assembles the block once |
| `ROF` must be written out, not come from an `EQU` | `e equ rof / for 2 / dat 0,1 / e` | accepts it |
| A source over 64 KB is an error, as is one that `FOR` and `EQU` expand too far | `mov 0,1` and 70 KB of comments | accepts it |
| A missing comma is always an error | `dat 5 7` | joins the digits: `dat 57` |

Accepted here, refused by pMARS:

| Difference | Example |
|---|---|
| `NOP` needs no operand | `nop` |
| A label's colon may stand apart | `x : mov 0,x` |
| A label may be called like a later `FOR` counter | `i dat 1,i / i for 2 / dat i,0 / rof` |
| An `EQU` may hold an opcode with its modifier | `op equ mov.i / op 0,1` |
| `READLIMIT` and `WRITELIMIT` are always known, and equal the memory size | `dat READLIMIT,1` |

Different result:

| Difference | Example | Here | pMARS |
|---|---|---|---|
| Counters are filled in even where a name is used before its `EQU` (`UsedBeforeEqu`) | `i for 1 / dat c,0 / rof / c equ i+5` | `dat 6,0` | `dat 5,0` |
| `PSPACESIZE` is a sixteenth of memory, rounded down, for every size | `dat PSPACESIZE,0` in 997 cells | 62 | 0 |
| A battle of three or more lasts its full number of turns | see the next section | | |

`SWP`, `JME` and `GRD` exist only here, so pMARS cannot check them. What is checked is that all other instructions play the same with them allowed and not.

## pMARS bugs

Segfight does not copy these. The checks avoid them, count them, or allow for them.

| Bug | Example |
|---|---|
| `==` is refused after a tighter operator that follows a looser one | `dat 1+1*1==2,0` gives "Bad expression" |
| Comparisons group wrongly around such a chain | `dat 9>3-10*4>8,0` gives 1 instead of 0 |
| Without a space after the opcode, a number may pick up leftovers of the line before (`PmarsBug`) | `spl 1 / dat#9` can give `dat #0,#99` |
| After an `EQU` that supplies the start of a statement, labels are counted one cell too far (`PmarsBug`) | `s equ spl 1 / x dat 0,0 / s -x` gives `spl 3` instead of `spl 2` |
| Huge operands take forever (`PmarsHangs`) | `dat 68030*179227*98059,1` |
| Declaring a predefined name stops it with an internal error | `CORESIZE equ 5` (an ordinary error here) |
| With three or more warriors, each death brings the tie forward a little, even into the middle of a turn | six warriors, four of which die in turn 1: a limit of 10 turns ends after 9 |
| With three or more warriors, the battle never ends if the last to move dies on the very last instruction | two imps, then `dat 0,0`, with a limit of 1 turn |
| The debugger crashes on long warrior names and on some lists of processes | the check shortens names and reads the queues another way |

For battles pMARS cuts short, the checks compare the last whole turn it plays. `expected.tsv` marks them with a `+` after the number of turns.
