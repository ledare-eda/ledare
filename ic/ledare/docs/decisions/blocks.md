# Ledare design decisions: blocks

Rules that every block's design follows ("All blocks"), then decisions that
one block's design needed. A block's README has more of its measurements
and alternatives.

Entries that name `RowsPlan` (and `ledare.RowsPlan.Group.Columns`) or
`Layout.plan_rows` predate their replacement by `Plan` and `Stack`
(`ledare.Stack.Group.Columns`), `Layout.plan` and `Layout.stack`.
Entries that name `per_gradient` predate `Gradients(...)` populations (see
specs.md).

The decisions that every change must respect are in
[../decisions.md](../decisions.md); this file has the rest for its area,
and the full entries that some of those summarise. Entries refer to each
other by title; a title that isn't in this file is in another file of
this directory or in ../decisions.md. A new entry records a choice that
later changes must respect, with the reason and the rejected
alternatives; see "Recording decisions" in AGENTS.md.

## All blocks

**A block is its schematic, bench, spec and layout.** Its code is
`<block>.py`, `<block>_bench.py`, `<block>_spec.py` and `<block>_layout.py`,
with their tests, beside its parameters' proto and files. The layout's
routing pictures, and an alternative layout that the block keeps, are in
`<block>_layout.py`; a variant of its parameters that the block qualifies
is a `ledare_block` with `overrides` that runs the whole spec, as the
current mirror's are, and a sweep explores the rest. Another module needs a
reason that these files can't meet.
A layout that a better one replaces goes, with its comparisons: git keeps
them. The blocks are examples of the API as well as its tests, and a new
block copies their shape. *Rejected:* a picture module beside the layout,
which splits one layout over two files; layout cases and check tests of a
block's own, which a variant with the spec replaces; keeping a replaced
layout to compare against.

**Blocks declare their groups at the levels their targets ask for, and
list what their layouts fall short of, each with why.** Every block whose
transistors must match declares them (the current mirror, the three OTAs,
the preamplifier, the StrongARM, the double tail, the mirror bank and the
folded cascode; the capacitor array and the divider have declared
theirs since groups got levels), at the level that the group's role
and the block's target ask for, the spec's limits or a use the block is
drawn for: precise for comparators' input pairs, the low-offset OTA's
pair and load, the folded cascode's pairs that make its offset, and the
mirror bank's array, drawn for a DAC's sources as well as for the bias
that its spec covers; moderate for the input pairs and loads of
amplifiers whose spec limits the offset that their mismatch makes (the
base and the fast OTA's), latches, loads, ratioed mirrors (among them
the folded cascode's that set its sinks' current against its tail's)
and switches whose mismatch is a fair part of an offset; minimal for
tail and bias mirrors that set only a current, cascodes and reset
switches. Each README's "Matching" says why each group has its level and
what its layout meets. The layouts are as they were: what they fall
short of is in `known_mismatches`, rule by rule, with a reason of its own
(which nets' columns, which end of which run of diffusion, which picture
would meet the rule and what it cost), and every matching test passes.
The parasitic rules of step 5, which came before this step, hold the
groups too: the spec of each block with a DC operating point names the
one that its tests simulate (`operating_point`: the current mirror at
10 µA in, the OTAs as the followers that `test_operating_point`
measures, the preamplifier with its inputs equal, the mirror bank at its
reference current, the folded cascode with its output where it idles),
at which every group's drops are within their limits, the folded
cascode's MB1 and MB2 nearest (199 of 262 µV); the clocked comparators,
which have none, list their groups' drops as unchecked; and three groups
fall short of the same coupling, as step 5 measured them: the mirror
bank's bank, whose outputs' drain wiring is about as long whatever their
fingers, the low-offset OTA's pair, whose drains `x` and `out` the rows
put at different distances from the tail, and the folded cascode's
mirror M9, M10, with `x` beside one's drain and `out` beside the
other's. Every symmetry test passes.
Of the 57 groups and PDKs, the 17 minimal ones meet their level and none
of the 24 moderate or 16 precise ones does: dummies are missing in every
block but the mirror bank, whose dummies are the schematic's, and some
not only at a row's end; other nets' columns cross 15 of the 16 precise
cases' gates; the OTAs' moderate pairs and loads and the StrongARM's and
the double tail's input pairs are plain pairs; mirrored single fingers
face opposite ways; and a ratioed mirror's ends have shorter diffusion.
proposals/matching.md's steps 6 and 7, dummies and gates clear of
columns, are what most of the entries wait on.
*Rejected:* levels lowered to what the layouts meet (the tests would pass
and say nothing of what a layout lacks, and steps 6 and 7 would have
nothing to show), such as the fast OTA's pair and load minimal because
its plain pairs keep `x` and `out` short for its bandwidth (its spec
limits the offset that their mismatch makes, 23.8 of 30 mV on SKY130,
and the reason why its layout falls short belongs in `known_mismatches`);
changing the pictures in the same change (what is drawn, the post-layout
results and the READMEs' measurements would change with it, and a
picture is a trade-off that a sweep compares, as the StrongARM's and the
double tail's were); one reason per rule for every block (a rule falls
short for different reasons in different groups, a missing dummy at a
row's end, at the axis or beside fingers of another width, and the
reason is what tells a reader what would fix it); one change per block,
as proposals/matching.md planned (the same declarations and reasons nine
times over, reviewed more easily together); the drops listed as
unchecked in the blocks that have a DC operating point, rather than
named (a spec that could name one and doesn't is what the symmetry test
fails, so that a forgotten one shows, and the benches build the
testbenches already).

**The blocks offer their precise groups kept clear, and adopt it where it
costs little.** The StrongARM (`input_pair_columns`), the low-offset OTA
(`pair_columns`, and `load_columns` for its load's quad) and the Miller
OTA (`pair_columns` and `load_columns`, its pair's row and its mirror's)
offer their precise groups' rows in a group whose columns are clear, by
a parameter (`ledare.RowsPlan.Group.Columns`; unset, or `ANY`, draws the
rows without a group, as before). A sweep of each on each PDK through
layout, DRC, LVS, the matching test, the symmetry test and the spec
after layout weighed the two sides (the blocks' READMEs; after layout,
worst over each test's conditions; "metal" is other nets' `m3` over each
member's gate area, the matching test's "no unrelated metal", whose
limit is 1 %):

| Block, PDK: groups kept clear | Cell | Spec after layout | Metal over the precise gates | What else moves | Adopted |
|---|---|---|---|---|---|
| StrongARM, sky130A: the pair | 155 → 194 µm², over the limit of 193.75 µm² | passes but for the area; decides in 388 rather than 386 ps, with 0.412 rather than 0.403 pJ | 12.5 % → none | the clock's wiring 4.07 → 7.20 fF, its coupling to each input 0.169 → 0.227 fF | no |
| StrongARM, gf180mcuD: the pair | 257 → 309 µm², 20 % more (limit 321 µm²) | passes; 689 rather than 695 ps, 1.52 rather than 1.51 pJ | 2.67 % → none | the clock's wiring 3.55 → 6.65 fF, to each input 0.029 → 0.212 fF | no |
| Low-offset OTA, gf180mcuD: the pair | 1033 µm², the same | the same to 0.1 % | the pair's 8.31 → 1.31 % (its drains over each other's gates) | the inputs' coupling to each other 1.37 → 1.87 fF | yes |
| Low-offset OTA, gf180mcuD: both quads | 1033 → 1250 µm², 21 % more (limit 1291 µm²) | passes | and the load's 9.33 % → none | the inputs' coupling to each other 6.29 fF | no |
| Low-offset OTA, sky130A: the pair | 3536 → 3642 µm², 3.0 % more | the same to 0.1 % | the pair's 2.12 → 0.475 % | `ibias`'s wiring 15.4 → 30.5 fF | yes |
| Low-offset OTA, sky130A: both quads | 3896 µm², 10.2 % more than neither, 7.0 % more than the pair | passes; offset per gradient 4 % more | the pair's 0.413 %, the load's 2.31 → 0.413 % | the inputs' coupling to each other 9.49 → 19.7 fF | no |
| Miller OTA, gf180mcuD: the pair and the mirror | 2930 µm², the same | 0.8 % or less | 4.5 % and 10 % → none | `out`'s coupling to each input 1.12 → 0.33 fF | yes |
| Miller OTA, sky130A: the pair and the mirror | 1366 → 1443 µm², 5.6 % more (limit 3500 µm²) | 0.3 % or less, over the passive corners too | 14.1 % and 5.5 % → none | `out`'s coupling to each input 1.02 → 0.37 fF | yes |

A block adopts clear where the spec after layout passes, the metal over
its precise groups' gates falls, the cell grows by less than an eighth
(half of the quarter more than the cells' areas that most specs' area
limits allow, !57), and it adds little to a coupling that the block's
README counts as a cost. What clear buys, metal kept off a gate, no
model here simulates (the gate's coupling to that metal is in the
extraction, but stress and the interface's passivation are in no
model), so it shouldn't take most of the room that the limits leave for
a search and for the rows engine's changes, nor what the block measures
against. So the low-offset OTA keeps its pair's quad clear on both PDKs
and its load's on neither: the load's would take 21 % more area on
gf180mcuD, and on both PDKs it would stand the inputs' columns beside
the load, which more than doubles their coupling to each other, from the
reference buffer's output to its reference input (its finding 11). The
Miller OTA keeps its pair and its mirror clear on both PDKs: on
gf180mcuD the columns kept off fit within the width that its second
stage's row sets, and on both `out`, which steps by the full scale, no
longer crosses its first stage. The StrongARM keeps nothing clear. Its
default layout, the routing picture, can't: its clock, an aggressor,
rises from the tail's gate over the pair on two columns, mirror images
that couple it to both inputs alike (see the keep-out rejected below),
over 8 % of each member's gate area on gf180mcuD and 2.5 % on sky130A,
and the picture refuses the pair kept clear, whose cost was measured in
the rows-engine layout, the alternative until it was removed. There, on
sky130A, the cell was over its area limit, and on gf180mcuD it took 20 %
more area, four fifths of that room, when the outputs crossed on four
tracks, for `vdd`'s metal over 2.67 % of the pair's gates, a quiet net
(1.33 % on the two tracks that the parameter file chose). Its clock's column,
on the axis over the pair's tail, can't stand inside the pair's
diffusion, so it stands as two, one beside each end of the pair.
`vdd`'s metal over the pair, all of it on gf180mcuD and most of the
12.5 % on sky130A, is its pin's, which spans the cell as the schematic
lets a parent join the supplies anywhere: a scratch layout of the same
rows with `vdd`'s pin reaching the top edge only, where its tap row and
the PMOS are, has none of other nets' metal over the pair on gf180mcuD
and the clock's 1.04 % on sky130A, in the same cells; that needs the
schematic to say where a parent joins `vdd`, which the StrongARM's
README weighs. The 3-sigma
offsets of the specs' 30 to 100 Monte Carlo samples differ between layouts by sampling: the
extracted netlists' devices draw other random values where the
extraction lists them in another order (where it lists them in the same
order, as for the Miller OTA on gf180mcuD and the low-offset OTA's pair
on both PDKs, they agree to 0.01 %); with 400 samples, the Miller OTA's
on sky130A are 9.53 and 9.38 mV after layout, without and with clear,
where the spec's 50 give 7.36 and 10.2 mV. *Rejected:* adopting clear
wherever the spec passes within its area limit (the StrongARM on
gf180mcuD and the low-offset OTA's load there take four fifths of that
room or more, for a rule that nothing simulates); judging by the
specs' 3-sigma offsets (they differ by sampling, as above); a keep-out
on the comparators' inputs alone, of the clock (an aggressor is intent
of its own, for another proposal; clear keeps every other net off, and
the clock couples to both inputs alike, as mirror images, so it moves
their common mode and not their difference); the gates' extent rather
than the rows' diffusion as the span (it would still take the axis
between a mirrored pair's halves, where the StrongARM's clock stands
over its tail, so that only a refinement of rule 5, columns over a
row's sources and drains between its gates, would keep the clock
there).

## StrongARM and double tail

**The comparators keep their plain input pairs, which their parameter
files state.** The StrongARM and the double tail offer their input pairs
as cross-coupled quads, crossing above the rows, between the quad's rows
or below them (above), and their specs now measure what a quad buys, the
offset per unit of a gradient across the die ("A clocked comparator's
offset under a gradient is found from where its regeneration starts,
with cycles centred on it").
A sweep of each over `input_pair` and `quad_crossings`, through layout
and the spec after it, weighed the two sides (their READMEs' "Plain pair
or quad"; after layout, worst over each test's conditions):

| Block, PDK | Input pair | Area | Decision | Kickback | Energy | Offset per threshold gradient | Per current-factor gradient |
|---|---|---|---|---|---|---|---|
| StrongARM, sky130A | Plain | 155 µm² | 386 ps | 643 µV | 0.403 pJ | 4.71 µm | 2.10 µV per %/mm |
| | Quad, next to it | 321 µm² | 405 ps | 459 to 463 µV | 0.434 pJ | 0.088 to 0.089 µm | 0.24 µV per %/mm |
| StrongARM, gf180mcuD | Plain, six multipliers | 257 µm² | 695 ps | 160 µV | 1.51 pJ | 6.34 µm | 10.0 µV per %/mm |
| | Quad, next to it, eight multipliers | 363 µm² | 717 to 722 ps | 153 to 157 µV | 1.81 pJ | 0.25 µm | 2.8 µV per %/mm |
| Double tail, gf180mcuD | Plain | 271 µm² | 628 ps | 181 µV | 2.95 pJ | 6.92 µm | 9.64 µV per %/mm |
| | Quad, next to it | 589 µm² | 697 to 698 ps | 304 to 308 µV | 3.35 pJ | 1.33 to 1.34 µm | 11.5 to 11.7 µV per %/mm |
| Double tail, sky130A | Plain | 223 µm² | 877 ps, over the limit at 6 of 60 conditions | 436 µV | 1.01 pJ | 4.00 µm | 1.02 µV per %/mm |
| | Quad, next to it | 560 µm² | over the limit or not made at 12; wrong at 1 | 644 to 649 µV | 1.28 pJ | 0.23 to 0.24 µm | 0.93 to 0.94 µV per %/mm |

(The StrongARM's kickback, which its spec doesn't measure, is a scratch
probe's, with its inputs on the DAC's top plates as the double tail's
bench drives them; its quad can't be drawn on gf180mcuD at the block's
six multipliers, which four places can't split, so the sweep drew it at
eight.) Everywhere the plain pair passes the gradient limits by 40 to 75
times, and the quad fails the area limit, a quarter more than the plain
pair's cell, at 1.4 to 2.5 times the plain pair's area; it decides 3 to
11 % later and takes 7 to 27 % more energy, and the double tail's on
sky130A fails its decisions, its precharge and its energy limit too, as
the plain pair fails only its decisions' time there. On sky130A the
StrongARM's quad kicks back less, 460 rather than 643 µV, as each
input's wiring couples to the other side's internal node too, which
neutralises part of its coupling to its own side's; the double tail's
kicks back 1.5 to 1.7 times as much on both PDKs, its inputs' pins
beside the outputs' columns. So the parameter files state `input_pair:
PLAIN` on both PDKs, and no quad wins anywhere. The choice
would turn only where a spec assumed a threshold gradient at which the
plain pair fails its limit (300 µm at a tenth of the 30 mV budget): about
640 mV/mm for the StrongARM on sky130A and 470 mV/mm on gf180mcuD, 750
and 430 mV/mm for the double tail, or more; and then only with the
quad's area allowed. No gradient of current factor below 300 %/mm turns
it, and on gf180mcuD none turns the double tail's, whose quad's figure is
the larger: it leaves the switches' and the latch's parts whole, which
the plain pair's partly cancels. That is as the netlist models a
current factor's gradient, by the fingers' multipliers, which scale
their charges with their currents, as a gradient of width or of the
oxide's capacitance would; a clocked comparator's offset depends on its
nodes' charges too, which a gradient of mobility alone would leave as
they are, so for one the latches' and the switches' parts could weigh
otherwise. *Rejected:* the quad crossing next to it, on either block and
PDK (above); leaving `input_pair` unset (the default is the plain pair,
but a reader of the parameter files couldn't tell that the choice was
made, and on what); a pair of eight multipliers on gf180mcuD, so that
the StrongARM's quad can be drawn (the plain pair at eight is over the
area limit already, 335 µm², and decides no faster than at six); raising
the area limits to the quads' cells (the limits are what the blocks
took, and what a quad buys at the gradients that the specs assume
doesn't pay for up to 2.5 times the area).

**The StrongARM's pins reach the edges where a SAR ADC joins them, one
per output.** The first block to choose its pins: its schematic declares
that the DAC joins its inputs at its bottom edge and the SAR logic its
outputs and clock at its top, and three parameters choose how far the
outputs' and the inputs' pins reach and whether each output has a pin on
one of its columns or both. A sweep on both PDKs (its README, "Pins"):
the outputs' pins reaching the top take a fifth of each output's
capacitance (0.93 fF on SKY130, 0.75 fF on GF180MCU) and 3.0 % and 2.9 %
off the worst decision (398 to 386 ps, 715 to 694 ps); the inputs'
reaching the bottom take 22 % and 31 % off each input's (0.89 and
1.11 fF), which is on the DAC's top plates, and with the outputs', `inn`
and `outp` couple 0.010 rather than 0.303 fF on SKY130 (0.005 rather
than 0.049 fF on GF180MCU); on SKY130 the cell is 9.9 rather than
12.0 µm wide, 18 % less, as the internal nodes' columns take x above the
inputs' shorter pins and the tail's and the supplies' columns, placed
after them, follow them towards the axis. Both columns of each output as
pins, over the cell's height as before !27, add about as much to each
output as the second pin did to the preamplifier's then (1.54 fF on
SKY130 and 1.30 fF on GF180MCU, against 1.45 fF), but here most of it is
between the outputs, which regenerate against each other: each output's
second pin runs beside the other output's first over the whole cell, so
they couple 2.53 rather than 1.37 fF on SKY130, and the worst decision
takes 504 ps, too slow at one of the 20 conditions (788 ps on GF180MCU).
Reaching the top, they add 0.06 to 0.07 fF to each output and 2 to
4 ps, and make the outputs' resistances from the latch's gates to a pin
alike (to 0.01 of the symmetry test's tolerance, rather than 0.39 on
GF180MCU and 0.03 on SKY130), which the spec doesn't see. Each net's
capacitance here is every capacitor on any node of its resistor network,
its terminals' included, as the README's critique sums it. The block
adopts the outputs' pins reaching the top and the inputs' the bottom,
one per output, on both PDKs. Every entry of its golden file changes, as
the edges are part of the circuit and so of its cells' names; all but
the two that can't be drawn change their pins and columns too.
*Rejected:* pins on both of each output's columns (2 to 4 ps slower, for
alike resistances that the symmetry test passes without and the spec
doesn't measure); the outputs' pins alone reaching the top (as fast, but
the inputs keep their capacitance on the DAC and their coupling to the
outputs, and on SKY130 the wider cell); the clock's pin reaching the top
(not tried: its column runs from the tail's gates, above the bottom tap
row, to the PMOS row's, so only the stretch below the tail's gates would
go).

**StrongARM accepts unequal output-to-supply capacitances through its electrical
contract.** Its five structural pairs and geometric/group requirements stay.
`ParasiticSymmetry(exclude_capacitances=(("outp", "vdd"), ("outp", "vss")))`
removes exactly the two output-to-supply equalities and retains every other
capacitance and resistance comparison. The contract is fixed across PDKs
and crossing styles. A small StrongARM regression checks the exceptions
and retained couplings; framework tests cover composition, validation,
identity, resistance and independent group requirements. The earlier
inclusion-list implementation needed an exhaustive net inventory and a
guard against extraction-only nodes; named exceptions remove that dependency.

The extracted circuit's ordinary Spec bounds the effect of unequal output
loads with unchanged decision, delay, energy, Monte Carlo, gradient and
systematic-offset checks. The ±1.5 mV threshold endpoint and 125 µV half-width
limits remain provisional regression guards, not an ADC allocation. Numerical
refinement still explicitly tests both crossing styles. Raw imbalances and
the clock/load cancellation diagnostics stay in the README; accepting the
trade-off does not establish history independence or performance under
different source, clock, load or reset conditions.

Both retained sweeps pass DRC, LVS, the selected mirror checks and every
schematic/extracted Spec condition. GF180 adopts two tracks: area 240.66
rather than 257.09 µm², worst decision 653.2 rather than 695.3 ps, greatest
energy 1.468 rather than 1.508 pJ, and greatest systematic-offset bracket
magnitude 350 µV rather than 1.05 mV. SKY130 retains four: two tracks save
2.9 % area but worsen delay, energy and the offset bracket, with input-history
dependence in the retained near-threshold probe. The rows engine's default
remains four tracks. These crossings were the rows-engine layout's, the
alternative until it was removed: the default layout is the picture,
which crosses on three levels and refuses the parameters' choice
(below). This closes the
intentional-asymmetry part of proposals/rows_scaffolding.md's step 4 using
!83's intents with named capacitance exceptions.

*Rejected:* removing all capacitance requirements (would lose useful
regression checks on inputs, clock and internal nodes); selecting outputs
or supplies in the capacitance intent (the selector includes every comparison
touching those nets, restoring the two equalities being removed); a contract
conditional on `outputs_crossing` (a technique must meet the circuit's
requirements, not choose them); fitted capacitance budgets or a global
tolerance relaxation (the measured cancellation has a circuit-specific
effect); `known_asymmetries` (would disable the entire ordinary symmetry
test); enumerating every non-exempt net in an inclusion list (obscures the
contract and can omit new couplings); adopting two tracks on both PDKs for
uniformity (the measured trade-offs differ).

**The StrongARM's default layout is its picture, which crosses its
outputs on three levels between `vdd` tracks.** The picture passes the
unchanged spec after layout, DRC, LVS, the symmetry test and the matching
test on both PDKs, falling short of the same matching rules as the
rows-engine layout (with the clock's columns over the pair), so it is the
block's layout, as blocks adopt authored routing one at a time once their
specs qualify it (decisions.md). The rows-engine layout was the
alternative until it was removed, as the blocks are there to exercise
the API and to be examples of its use, with one layout each and an
alternative only where it shows a pattern (the four tracks' picture, a
picture's other crossing): what only it drew, the quad, the pair kept
clear, and pins and crossings other than the parameter files' own, has
no layout now, and the README keeps what it cost. The picture refuses
those choices, rather than ignoring them, so that a sweep over them
fails rather than drawing the same picture for each variant. The
picture's other limits are in the README's "The picture's layout".
*Rejected:* keeping the rows-engine layout as the alternative (a second
layout that the block's tests keep alive for choices that no parameter
file makes, while the rows engine's routing gives way to pictures);
keeping it the default: it decides 14 ps sooner on GF180MCU and has
other nets' metal over 1.33 % (`vdd`) rather than 9.33 % (the clock) of
the pair's gates there, but it decides 10 ps later
on SKY130, is 9.9 µm² larger on GF180MCU and 5.7 µm² larger on SKY130,
has 12.5 % (the clock and `vdd`) rather than 2.5 % over the pair on
SKY130, and its thresholds without mismatch spread wider (-25 to 350
rather than 25 to 175 µV on GF180MCU, -50 to 500 rather than -50 to
250 µV on SKY130); blocks adopt authored routing once their specs qualify
it, and the picture's offset rests on no cancellation.

The gates' columns end on the middle track; `outp` steps up and `outn`
down from it to cross the axis to their trunks, so that `outn`'s route is
`outp`'s turned half a turn. Two `vdd` tracks above and below, joined by
`vdd` columns that land on the rail just beyond the PMOS row's outermost
straps, give each crossing track the other output on one side and `vdd`
on the other.

The picture's first crossing, on two tracks, failed the parasitic-symmetry
intent, as the clock coupled 17 to 20 aF more to `outp`. Of the crossings
tried that passed the intent, three failed the spec's threshold on
GF180MCU: the clock rerouted outside the crossing with `outn`'s track
stepping to `outp`'s line, and two tracks between `vdd` tracks, with or
without a step that ends both gates' columns alike. Four tracks with each
net's outer tracks joined by a column outside the gates' columns passed
the spec on both PDKs in a smaller cell, but decided later, as its outputs
coupled more to each other, and its threshold rested on the clock's and the
supplies' differences cancelling. Three levels pass the intent and the
spec with no difference to cancel: equalizing the clock's or the supplies'
couplings moves the threshold by at most 0.23 mV. They cost a cell 2 µm
higher and decisions 2.4 to 2.5 % slower than two tracks. Measurements:
the block's README, "The picture's layout".

The rows-engine layout's crossing on GF180MCU cancelled too, its clock's
difference within the symmetry test's tolerance, and the electrical
contract above accepts that. This choice doesn't change it, and sets no
rule against a cancellation: the picture needed another crossing because
its own failed the intent.

*Rejected:* the two tracks between the tap and the PMOS row that the port
drew first (`outn` loaded more, failing the threshold on both PDKs); the
clock on two columns outside the crossing (failing the intent the other
way, as its column beside `outn`'s gates' column, which reached one track
higher, coupled more to `outn`); that with `outn`'s track stepping, and
the two tracks between `vdd` tracks (above); four tracks with the joining
columns outside the gates' columns (above), between the trunks and the axis
(they don't draw on SKY130), or between the gates' columns and the trunks
(not simulated: `outp` had 102 to 116 aF more to `vss`, a cancellation
larger than the outer columns'); excluding the clock's couplings from the
intent, or a larger tolerance (the intent is the circuit's requirement,
which a layout must meet rather than choose, as the contract entry above
argues against a contract conditional on `outputs_crossing`).

**A clocked comparator's offset under a gradient is found from where its
regeneration starts, with cycles centred on it.** The comparators' specs
find their offset by a step search over decisions, good to the step,
2 mV, where a gradient's offset is microvolts (the StrongARM's plain
pair: 4.7 µm, 47 µV at 10 mV/mm). So their benches find it from the
regeneration's start (`regeneration_offset`, from
`analysis.regeneration_offset`), as proposals/gradient.md's probe did:
three cycles, after one that starts from the initial operating point;
the outputs' difference in each at the time when the first of them to
do so reaches a twentieth of the supply, so that none is read beyond it;
and where a line through them crosses zero, against the inputs'
difference at the clock's edge in the double tail, whose inputs are on
the DAC's floating capacitors. The cycles are first 10 mV apart about
zero, which finds an offset within 10 mV of it, past the 5 mV that the
StrongARM's spec allows its mean offset, the 1 mV that the double tail's
allows without mismatch, and the 3 mV that a gradient at the limits
adds; then a millivolt apart about what they found, and again about
what they find until it is within 50 µV of their middle, three times at
most, so that the cycles either side of it are read alike. (The double
tail's first cycle is at their middle, as the DAC's top plates start at
the sources.) It costs two transients of four cycles a condition,
thirty-two a test: with three at once, 1 to 5 s on gf180mcuD and 80 to
95 s on sky130A, before and after layout. Under each polarity's
threshold and current-factor gradients of `per_gradient` along x, it
moves as the input at which the decisions change does, which a scratch
probe found by bisection to 0.03 µV: within 0.07 to 0.3 % of the NMOS's
threshold figure, 0.005 µm of the PMOS's, which is a tenth of it or
less, and 0.08 µV per %/mm of the current factor's; with a source of
±5 mV at an input's gate, it is that source's within 0.08 µV; and under
a threshold gradient a hundred times the specs', which moves it 6.3 to
6.4 mV on gf180mcuD, the decisions changed 4.5 and 13 µV from it, the
same 0.07 and 0.2 % of the figure as at the specs' gradient. Each
block's bench test checks, in one transient more a condition, that
under those gradients and with that source the decisions change within
a microvolt of it, which bounds a threshold figure's error by 0.1 µm,
2.5 % of the plain pairs' smallest, and a current factor's by 1 µV per
%/mm (the bisection's agreement, not the test's bound, resolves sky130A's
figures of 0.2 to 2.1 µV per %/mm); that with the source it is the
source's within 0.2 µV; that the NMOS's threshold gradient moves it
20 µV or more, either way, so that the test can't pass with nothing
shifted; and that the symmetric schematic's offset is within 0.1 µV of
zero. It isn't a Monte Carlo sample's offset: the latches' own mismatch
acts later than it reads, and the decisions of eight samples tried
changed 5 to 124 µV from it. *Rejected:* the step search (its 2 mV step
is forty times a gradient's offset); a finer step search (steps of
20 µV are still half the plain pair's offset at the reference gradient,
and covering the ±1 mV that an extracted netlist's offset without
mismatch can be takes a hundred cycles); bisection over decisions as the
measure (twelve transients of two cycles a condition, three times the
cycles, for what the line gives within 0.3 %), or as the bench tests'
check (on sky130A each transient loads the models, and the twelve took
the tests 110 s alone and past 300 s at a load average of 100, where
the cycles a microvolt either side take a transient more a condition);
three fixed cycles at -1, 0 and 1 mV, as first built (they find an
offset only within a millivolt of zero, less than the specs allow, so
that a StrongARM 1 to 5 mV from zero without mismatch, which its other
tests pass, would fail its gradient test with an error rather than a
figure; and read when the 1 mV cycle's difference reaches the level,
an offset a few tenths of a millivolt from zero reads the -1 mV cycle
at 1.5 to 4 times it); the cycles 10 mV apart alone, or a wider step
for the three (their figures were 0.02 to 0.13 µm, and 0.1 to 0.6 µV
per %/mm, off the decisions' on gf180mcuD); centring on the offset
without a gradient, measured once for the sixteen conditions (a gradient
at the limit moves it by 3 mV, past the cycles' millivolt); reading
later, at a fifth of the supply (the figures fell 0.9 to 3.5 % short of
the decisions', as the latch saturates); steps of 0.3 mV (the same
within 0.3 %).

**StrongARM's deterministic threshold is checked separately from capacitance intent.**
The existing `decision_threshold` scan returns resolved negative and positive
endpoints, widening the bracket for undecided cycles and rejecting absent or
nonmonotonic transitions. `test_systematic_offset` checks both endpoints
against a provisional 1.5 mV regression guard and the half-width against
125 uV over five corners, three temperatures and two common modes, before
and after layout. Monte Carlo and gradient checks remain separate. These
values cover the retained experiment with headroom; they are not an ADC
allocation. The README records source, clock, load, deadline and history
limitations. The behavior check and numerical evidence can be reviewed and
used without the proposed capacitance-balance declarations or bounds.
*Rejected:* returning a midpoint without its unresolved interval (would hide
lost precision); deriving an application offset allocation from the measured
layouts; making the circuit check depend on an intent API (the physical
comparison and the resulting circuit behavior guard different things).

**StrongARM numerical refinement uses the public transient API on extracted
circuits.** Its bench optionally accepts a maximum step and integration
method, forwarding them to the simulator API introduced by !79. The
production default stays trapezoidal with 400 steps per period. Selected
cases exercised both PDKs and crossing styles, the largest GF180 systematic
offset and its cancellation example, and SKY130's widest brackets, all
in the rows-engine layout, and the regression went with that layout when
it was removed: none refines the picture's extraction, and the README
keeps the results. They compared 400, 800 and 1600 steps per period and
Gear at 1600, preserving negative/positive threshold endpoints and native
output samples. Its checks drew and verified their own GDS/LVS/extraction,
allowed at most one 25 uV scan bin of endpoint movement relative to
refined trapezoidal integration, and compared refined native waveforms
within 2 % of supply, including equal decision classifications (undecided
included) at 800 and 1600 steps and Gear. Near-threshold traces may remain undecided after a short input history;
they must separate by a quarter-supply with the expected polarity and no
later sign reversal. This is a regression criterion for these cases, not a universal
simulator accuracy claim. SKY130's widest two-track case also exposes
input-history dependence: at ss, -40 C, CM 0.8 and 1600 steps, -950 uV
resolves after -10 mV but not after +10 mV; repeating it resolves on the
second cycle. A ramp bracket is conditional on its sequence. Native trace
decisions, including unresolved ones, are retained explicitly. The short-history
-550 uV probe resolves at 400 steps but is undecided with all three refined
settings. Retaining the production default does not certify that marginal
classification. Application
acceptance needs preceding-input/decision and reset coverage; scan resolution,
timestep/method sensitivity and application allocation remain separate.

*Rejected:* copying the DAC's private transient command (duplicates an API
already proposed in !79); switching the framework's default to Gear (would
change all benches); validating only schematic DUTs (misses extracted RC
networks); accepting matching scalar midpoints while ignoring metastability
or raw samples; copying the DAC's 100 ohm application boundary into a
comparator without an application requirement.

**Port the comparator construction through native rows, retaining comparisons.**
The double-tail block owns its complete authored routing, including paired supply
trunks, direct/reversed feedback and paired outer-output tracks. Explicit PDK
native-envelope gaps retain the nominal transistor row coordinates; tap rails
span native diffusion instead of inheriting automatic-routing column extents.
Clock-gate via pads have an explicit order below the PMOS tail collector so the
chosen topology also works for wider PMOS fingers. The block returns public
native/routing/lowering records for inspection; files belong to its analysis
tool. Physical comparisons and goldens cover all four constructions on both PDKs,
while unchanged-spec sweeps decide electrical qualification separately.
*Rejected:* reconstructing private rows from an automatically routed cell;
copying checkpoint geometry without accounting for public tap-rail extents;
removing the simpler comparison constructions; inferring topology or adding
framework machinery for this block; treating equal output metal areas or DRC/LVS
as sufficient evidence for default adoption.

**Adopt the qualified plain-pair comparator, retaining explicit alternatives.**
The double tail now uses authored routing by default on both PDKs. SKY130 keeps
its input stage and one-finger switches and uses a 7 um PMOS latch with a 28 um
tail: the full unchanged spec passes at 496 ps worst decision and 1.216 pJ
supply/clock energy. A larger 8/32 um latch passes timing but exceeds energy and
adds a capacitance mismatch; two-finger switches are faster but also add an
output/ground mismatch. The known SKY130 post-layout failure is removed, as is
GF180's obsolete unrelated-metal exception. The explicit input quad still chooses
the automatic construction; the former automatic generator remains named for
reproducible comparisons. Default pins use their authored M1/M2/M3 layers; no
port declares an edge contract. *Rejected:* relaxing timing, energy or parasitic
intent; choosing the faster mismatched variants; silently routing a plain pair
automatically when authored geometry fails; claiming that the old quad study
qualifies it at the new SKY130 sizes.

**Keep the comparator's parameter-dependent routes explicit.** Independent review
exposed assumptions about single PMOS drain contacts and space beyond the last
supply strap. Reflection uses corresponding extreme contacts; a narrow native
rail gets an authored M1 extension for its supply via. Feedback branches can
approach both gates from the axis side when their between-gate lane closes, and
coincident ground straps share one explicit joint. Nominal geometry stays the
same. The qualification notes disclose three remaining SKY130 golden boundaries
(doubled input-tail fingers/multiplier and doubled PMOS latch length), where the
automatic construction still draws. *Rejected:* silently selecting automatic
routing after a lowering error, accepting an unproved separation, or implying
that nominal electrical qualification covers arbitrary parameter choices.

## OTA

**Port the complete OTA construction as opt-in layout generators.** The OTA owns
the checkpoint's bundles, collectors, partial reflections, diode/tail/supply
connections and M3-trunk/M3-branch/M4-branch alternatives. Native placement uses
`Layout.place_rows` with named, explicitly oriented rows and stated channel gaps,
not the archived freeze/reconstruction adapter. The ordinary OTA sweep selects
each generator through `--layout`, retaining the same schematic, parameters and
specification. Physical tests and separate geometry goldens cover all six nominal
PDK/output cases; electrical and matching qualification remain distinct. The
automatic layout stays the default while that qualification is incomplete.
*Rejected:* importing the private experimental adapter; copying automatic routes
to recover native placement; changing the default or weakening the specification
to accept an unfinished candidate; adding a second parameter selector when the
existing sweep layout override already makes all three alternatives accessible.

**Adopt the OTA's compact authored M3 trunk at the existing sizes.** A gap sweep
compares stated native-envelope reserves through the unchanged spec and physical
checks. The common-PDK construction uses 600, 1000, 1200 and 600 nm top to bottom;
the next tighter screened point is geometrically infeasible on SKY130. Row gaps
are an optional four-element parameter override, validated by native placement,
so future sweeps can compare reserves without editing generators. Automatic rows
and the low-offset quads reject that override. The old automatic generator stays
explicitly selectable; the fast OTA retains it, being qualified with it. (The
construction, now drawn from the OTA's picture, draws the fast OTA's ratio-nine
tail on GF180MCU, unqualified; on SKY130 its port columns don't fit.) The low-offset gradient comparison also
keeps its historical automatic reference. *Rejected:* relaxing area or electrical
limits; choosing independent unqualified gaps per PDK; silently falling back to
automatic routing for unsupported contacts; switching the fast or low-offset
variants on the strength of the base OTA's qualification.

**Keep full-height port access when adopting the authored OTA.** The standalone
construction's local M1/M2/M3 segment exports do not preserve the unchanged
no-edge port contract: a parent follower cannot join `inn` to `out`, and some
local pins cannot accommodate a parent's via. The default lowers that same core
without local exports and joins its anchors to full-height M3 columns using the
public `column`, `wire` and `via` methods. Paired bias/supply columns and an
unexported full-height `x` counterpart preserve the input surroundings. A parent
follower regression connects every port on both PDKs. The three output specimens
retain their local exports; their standalone qualification does not promise
hierarchical pin compatibility. *Rejected:* silently changing the schematic's
edge intent, keeping unconnectable pins because electrical simulation passes,
or removing the local exports from an already drawn cell by mutating its pins.

## Current-steering DAC

**The current-steering DAC opens the two-dimensional array gate with a
working circuit and measured alternatives.** `ic/blocks/current_dac` is a
three-bit binary-weighted NMOS sink DAC, using complementary controls
supplied by its parent and a current receiver. Three
bits give an exhaustive transfer and a major carry, 3 to 4, while leaving
its post-layout Monte Carlo and gradient measurements affordable. A fixed
dummy LSB is permanently steered to the negative output, making eight
LSBs of output current and zero differential current at code four; it is
an electrical load, distinct from the nonconducting row-end dummies. The
5 µA reference gives a 45 µA design current with the reference included.
The example interface updates at 1 MS/s, with 1 ns complementary edges
and a 500 ns recovery allowance. Its numerical accuracy allocation is
explicitly a chosen coarse-trim target, not a requirement of the SAR ADC.
Static transfers cover ideal voltage clamps and the loaded receiver's
complete transfer; updates see 100 ohms to an ideal half-supply source at
each output, with the same resistance in the independent final DC point.
The loaded static case prevents that target from hiding code-dependent
DC drops. Ideal current clamps exposed trapezoidal
ringing in GF180MCU, which interpolation at one sample could hide; the
last-excursion and raw-sample checks caught it. A finite input impedance
defines the receiver boundary without claiming its bandwidth or a
closed-loop TIA response.

The six controls and the dummy switch's permanently high gate have
100-ohm drivers. Their supply cost is charged separately from the 45 µA
DC current: a nonrecovering driver takes charge from its supply and
discharges to ground, so signed net charge would understate that cost.
The fixed energy budget is one extra 5 µA reference branch over the
1 µs update period at nominal supply, independent of a variant's bias.
Transient analyses select Gear integration through the public `Tran.method`
option. Even finite drivers leave trapezoidal current ringing in the
extracted RC network; integrating only positive driver current counts
that numerical oscillation as supply charge. Gear removes it. The long
observation uses a 600 ps maximum step, checked against 50 ps for sampled
recovery and drive energy; fast bias peaks use 20 and 10 ps. Refined Gear
and trapezoidal edge measurements agree. The coarse energy is an estimate,
not a conservative bound; the budget has ample margin for the measured
few-percent discretization error.

Those automated 600/50 ps recovery/energy and 20/10 ps edge refinements,
including the refined Gear/trapezoidal comparison, use schematic DUTs on
both PDKs; the raw-tail regression uses the GF180MCU schematic at tt and
1.1 supply. They do not establish extracted-network convergence. The
selected extracted design passes the broad PVT spec at its production
step; the retained nominal routing characterization reports Gear at
20 ps. That is the scope of those measurements, not a refined PVT
acceptance claim for the alternatives.

The spec bounds every signed endpoint-fitted DNL and INL entry, before
and after layout, and separately bounds absolute gain, offset and current.
Each Monte Carlo sample keeps one physical array over eight operating
points in one simulator session. Each `Op(sources=...)` programs all six
bench control sources before its point; the simulator's `mc_source`
reloads the circuit once per seed before that sequence. Against eight
separate decks the currents agree within 2e-18 A on GF180MCU and bit for
bit on SKY130, including a mismatch sample. Sharing the model load cuts
SKY130's nominal transfer from 64.7 to 7.5 seconds. Gradient finite
differences operate on the signed entries before taking a worst
direction; differentiating a maximum
absolute error could hide its response. The layout uses existing rows,
end dummies and a group whose columns may be clear. It offers a grouped
source placement beside its hand-written common centroid, so sweeps can
measure both without changing the circuit. Precise matching intent stays
precise, with geometric and parasitic shortfalls named individually.
Groups steps 6 to 8, their claims, named helpers and dummy rows, follow
from this block's evidence; this block does not implement them.
*Rejected:* a complete DAC with decoder and receiver (their design would
obscure the source-array experiment); reusing the mirror bank's ratio
spec as a linearity spec (reference error can be gain error, whereas a
DAC's codes depend on its outputs relative to each other); checking only
the fitted transfer (would hide gain and offset); eight independently
sampled DAC instances for Monte Carlo codes (would measure eight arrays
instead of one); claiming receiver settling from voltage-clamped outputs;
loading the device models for every code despite an identical circuit
and one correlated mismatch sample (eight times the SKY130 startup cost);
declaring the switched LSB symmetric with the fixed dummy (their roles
in the circuit differ); building gated pattern APIs before this second
array can test their design.

## Mirror bank

**The mirror bank measures an output step before it has a DAC budget.**
`MirrorBankBench.output_step` ramps any output's voltage either way,
holding the other outputs at half the supply with an ideal reference
current. Its `OutputStep` keeps the waveforms and measures the peak
`ibias` kick, signed fractional current errors at chosen times and
recovery within a band of each output's current before the step. Time
starts at the ramp's end; recovery uses the first sample after the last
excursion, as `analysis.settling_time` does, and is infinite if the
current is still outside the band when observation ends. A zero initial
current has no fractional error and is refused.
The spec checks the documented 1 V ramp on `outd` in 1 ns, either way,
at tt, 27 C and the nominal supply on both PDKs, before and after
layout: the kick, each other output's current error after 20 ns, and
recovery within 1 % and 0.2 %, over 400 ns. Its fixed ceilings are what
the present layout takes with about a quarter more, rounded outwards;
the block's README gives the baselines and a time-step refinement.
They protect against regressions, as the area limit does, and give a
sweep a measured reward for shielding. A DAC will supply its actual
voltage steps, loads, source impedance and error budget at sampling;
the bench can be reused then. This brings the coupling proposal's step
6 forward in part, independently of its declaration and shields.
*Rejected:* waiting for a DAC before retaining the spike's experiment
(loses a checked measure of what shielding buys); using the extracted
coupling alone as its reward (its effect depends on the circuit and
time); measuring recovery to the final current (a permanent disturbance
would appear to recover); treating the regression ceilings as DAC
requirements (no sampling budget exists); applying nominal ceilings at
every PVT condition (their baselines characterise only nominal operation).

**The mirror bank's dummies are the rows', with each pair of rows turned
to face each other.** Its dummies were MD, a schematic transistor that
its picture named at the ends of its six rows, all its terminals on
`vss`. Its parameters now choose them (`dummies`: `SCHEMATIC`, MD, the
default, or `ROWS`, `row(..., dummies=1)`) and how the rows are turned
(`turning`: `OPEN`, the engine's; `PAIRS_FACING`, each pair of rows
between two tap rows facing each other, as the engine turned them for
MD, whose gates on `vss` reached the tap rows' rails; or
`SOURCES_TO_TAPS`, every row's sources and drains towards its tap row,
as its README's picture wanted); its schematic's drawing has MD only
when they choose it. A sweep through layout, DRC, LVS, the matching test
and the spec after layout compared MD and the rows' dummies with each of
the three turnings, on both PDKs. All pass, and all fall short of the
same matching rules; the diffusion lengths are as far apart in all four,
the dummies being of the units' length, and the dispersion grows as the
rows come closer together (104.9 % with MD and with the pairs facing on
gf180mcuD, 105.3 % turned by the engine and 108.5 % with the sources to
the taps; 110.4, 110.5 and 112.8 % on sky130A). With the pairs facing, the
rows' dummies draw MD's layout but for the dummies' ties, and give what
MD gives, within 1 ppm of each ratio's weight after layout, with the
same dispersion, spreads, drops and coupling, in the same cell: their
ties on `m1` replace MD's gate straps, which carry no current. Turned by
the engine, which the rows' dummies no longer steer, the outer pairs'
sources go to the tap rows' rails and the reference's pair faces
itself, for a cell 3.9 % smaller on gf180mcuD and 3.4 % on sky130A, but
with the reference's sources above the outputs', so that `outc` and
`outd` move 1.9 to 3.3 times as far after layout (up to +454 ppm on
gf180mcuD and +569 ppm on sky130A, against +165 and +305 ppm). With
every row's sources to its tap row, the cell is 7.8 % smaller on
gf180mcuD and 6.9 % on sky130A, and on gf180mcuD the ratios move least
(`outd` by up to +109 ppm), but only through the extraction's tie of the
tap rails' middles through the substrate, at 0.072 Ω each: with those
ties at 1 kΩ, the order of the substrate between two rails, the README's
finding 1 measured the same turning (with MD) moving `outd` by up to
+513 ppm, against +178 ppm with the pairs facing; on sky130A, whose
extraction has no such tie, `outd` moves by up to +364 ppm, 1.8 times as
far as with the pairs facing. The parameter files choose the
rows' dummies with the pairs facing: the bank's layout as it was but
for the dummies' ties, without a schematic device and a parameter that
only the layout needs, with the turning that its ratios want stated
rather than left to what dummies' gates steer, and with the ratios that
depend least on how the substrate ties the rails. Its golden hashes
changed with it (its module, and 12 fewer shapes); its README's
"Dummies" has the sweep's figures, and `mirror_bank_layout_test` draws
every choice.
*Rejected:* the rows turned by the engine (3.4 to 3.9 % of the area for
ratio errors two to three times as large, from the sources' drops, in a
bank whose ratios are its spec); every row's sources to its tap row
(6.9 to 7.8 % of the area, for ratios that hold on gf180mcuD only while
the substrate ties the tap rails as the extraction does, and move further
on sky130A); keeping MD (a part and a parameter for the layout alone,
which the same layout no longer needs); MD and `dummy_fingers` removed
from the block (the comparison could not be repeated, and `SCHEMATIC`
keeps its parameter in one place, unused by the parameter files).

**Port the complete mirror bank to public native placement and authored routing.**
The block owns `bank_authored_layout.py`, including its typed `AccessFeed` records,
intent-selected unit-output terminals and composed partial transforms. Six native
rows, four taps and explicit envelope gaps replace the archived private
freeze/reconstruction adapter. The nominal device placement and dummies remain
those of the reference; collectors and external M3 trunks replace automatic
routing. `automatic_mirror_bank_layout` retains the previous generator for paired
qualification and historical turning/column studies, never as a default fallback.
*Rejected:* importing the research package into production; recovering native
placement by first drawing automatic routes; duplicating counterpart net names;
switching only the crossing while leaving the rest on the old routing path.

**Balance the crossing's surroundings as well as its own construction.**
Equal access dimensions and via counts left two capacitance mismatches in the
archived bank. An explicit half-turn now relates the crossing tracks in the
native terminal frame. Reflecting the middle pair's bias and ground collector
constructions in y balances their surrounding conductors. The additional ground
feed must also be supplied to each outer row pair: adding it only in the middle
passes the unit-output parasitic comparisons but fails the bank-wide wiring-drop
requirement. The final construction keeps the original electrical limits and
parasitic tolerances, and removes the now-obsolete unrelated-metal exceptions.
The ratioed bank's unequal diffusion, second moments, gate-metal coverage and
per-finger coupling remain explicit shortfalls; unit-output balance does not
establish matching of differently weighted outputs.
*Rejected:* excluding bias/ground capacitances from schematic intent; increasing
comparison tolerances; treating selected electrical tests as full qualification;
adding a wiring-drop exception for the new middle-only ground-feed imbalance;
changing the generic lowerer's objective to silently balance this block.

**State the bank's supported contact topology rather than falling back silently.**
The authored construction requires ROWS dummies, PAIRS_FACING orientation and
four reference fingers, one per named placement; the unit-output query deliberately
requires one source/drain contact per selected net in each middle row. Unsupported
arrangements fail with a named error before placement. Width/length probes and
full-spec sweeps document discrete qualification points on both PDKs; golden
size mutations outside that topology retain their errors. The retained automatic
generator still supports the historical dummy and orientation experiments.
*Rejected:* choosing an arbitrary contact of a resized output; claiming every
parameter value is qualified because the nominal layout passes; preserving a
hidden automatic route through parameters while intending to retire that API.

**Size the bank's geometry golden for its complete authored construction.**
`ledare_block.layout_golden_size` defaults to small; the bank selects medium.
Its multi-row transforms and the golden's width/length variants exceed the
small test's minute under concurrent simulation load. The medium test retains a
finite five-minute bound. At bank adoption the metric solver retained its
30-second budget; the comparator's subsequent budget decision appears below.
Other blocks' golden sizes, circuit limits and comparison tolerances are unchanged.
*Rejected:* overriding timeouts only in local commands, so ordinary `bazel test
//...` still times out; raising every block's golden timeout; removing size
mutations or suppressing constraint failures to reduce the regression's work.

## Miller OTA

**The SKY130 Miller OTA is sized against independent passive model corners.**
Its ordinary PDK corners vary MOSFETs only. Re-sizing for the stage's 1 pF
load exposed phase margins below 40° in the original design at the model
library's independent resistor/capacitor extremes. A block-local sweep tool
selects those library sections, preserves the existing MOS corner mapping,
saves its exact PDK descriptor and also checks endpoint phase margins. The
selected geometry uses three longer parallel RZ strips: their smaller
relative head contribution reduces global resistance spread at the desired
total resistance; parallel strips do not average correlated process errors.
A per-block extra compensation gap keeps the one-sided plate away from the
matched input wiring after the second-stage rows shrink. Five micrometers
clears the extracted mirrored-net comparison; moving it seven gives no
further reduction in the measured coupling. The ordinary spec, PDK
descriptor and matching waivers stay unchanged. The known SKY130 MIM
overlap artifact also needs a conservative AC check: the explicit MIM
model is retained while all extracted capacitance between its plates'
nets is removed. Three 3.9 µm strips passed the ordinary extraction, but
then had only 59.70° at the high output endpoint; 4.3 µm strips retain
margin in this check. The block-local tool verifies and saves its source
GDS/LVS/netlist, gives the perturbed circuit a different name and removes
its extraction-origin marker; its reports deliberately make no LVS claim.
*Rejected:* accepting the new input/output coupling mismatch under an
existing group waiver (it is a different comparison); accepting only the
uncorrected extraction despite its known overlap artifact; tuning only
nominal RZ (still below 50° at a passive corner);
reducing second-stage current alone (loses stability or high-capacitance
bandwidth); treating arbitrary geometry percentages as process bounds;
adding general passive-corner infrastructure before a second block needs it.

## Resistor-load preamplifier

**The SKY130 resistor-load preamplifier uses an input-pair replica to bias
its tail.** `resistor_preamp` retains the existing preamp's SKY130 gain,
bandwidth, load, common-mode, current-ratio, offset and recovery requirements.
A plain diode-referenced tail mirror loses too much current at the low input
common mode, particularly at sf, -40 °C and 0.9 of the supply. M6/M7 copy
the input pair at `1 / tail_ratio` of its fingers, with the same finger
width and length, and place M5's drain near the main tail's voltage. The
selected ratio is eight, with 50 µA reference current; shorter bias devices
reduce the loop's capacitance. Two parallel 3.4 µm poly strips per load
reduce modeled body/contact mismatch at similar resistance to a single
1.4 µm strip, whose hot-corner offset exceeded 15 mV. The model's `mult`
scales mismatch; SPICE `m` scales conductance. Bias-node voltages are checked
at balanced DC and throughout recovery, since an ideal reference source hides
impossible compliance. Current and area exploration ceilings are 500 µA and
1000 µm², explicitly provisional rather than allocated ADC budgets. The
width is limited by the capacitor-array column. The block's README records
the verification and the passive-model and ADC-integration limits.
*Rejected:* widening the input pair and plain mirror until the tail behaves
(adds capacitance and loses recovery/bandwidth); accepting a schematic-only
pass (extracted capacitance invalidated the first candidates); reducing the
load, gain or recovery requirements; widening the input pair alone to fix
resistor-dominated offset at the cost of speed; calling a load-length
sensitivity sweep a foundry resistor-process-corner validation.

**Resistors around transistor rows use `DrawnRows`; this block needs no
reserved-column extension.** The resistor-load preamp places its loads from
the rows' bounding box and reported output columns, connects their bodies
to the reported ground columns, and puts full-height supply columns outside
both the rows and loads. The tail can occupy multiple rows, stated by the
block's `tail_rows` parameter, to trade width for height. Output columns
reach only upwards from the input rows, then extend as one continuous pin
to the complete cell's top edge; separate adjacent pin records would prevent
`Layout.connect` from finding a common via location. The input quad is
a clear-column group; its own crossed input/output columns still cover 10.625%
of its gates, recorded as a matching shortfall while electrical symmetry
and MOS-gradient checks remain active. No existing layout or rows-engine
rule changes for rows-scaffolding step 6.
*Rejected:* recovering output coordinates by reading finished pins; copying
rows placement/routing calculations into block code; adding a plan-level
reservation for `vdd` when placing it outside the reported bounds suffices;
hiding the quad's remaining metal overlap or treating unsupported resistor
matching and spatial gradients as passing checks.

## Capacitor array

**The capacitor array is a common-centroid grid, with shielded channels.**
`ic/blocks/cdac` puts its units on an odd-by-odd grid, as square as
possible: the LSB's unit in the centre and every other bit's in pairs of
cells mirrored through it, so that each bit's centroid is the centre and a
linear gradient changes every bit in proportion. The dummy LSB and the
empty cells take the corners. Pairs are dealt ring by ring from the centre
out, and round each ring, each to the bit furthest behind its share, so
that each bit has units at the edges in proportion to its size (half of
each bit's from two units up, with 5 bits). Every unit has a bottom plate
of its own, at one pitch. Below each row, a channel has a track for each
bottom plate net in the row, on the metal above the bottom plates, reached
by wires on the plates' metal that pass under the other tracks; the rows'
top plate wires, on the same metal, run left, and the tracks right, so
they never cross. Tracks on vss at the edges of every channel shield the
tracks from the top plates' wires beside them: without them, the nets on
the outer tracks had about 1 % more capacitance per unit to the top plate,
and the post-layout DNL was 0.06 LSB on SKY130 instead of 0.005.
*Rejected:* dummy units around the array (a top plate over a bottom plate
is a capacitor to LVS, and on GF180MCU one without CAP_MK fails MIMTM.7;
the schematic would need them); routing on the metal below the bottom
plates (GF180MCU's MIMTM.10 allows bottom plates to be reached only from
the metal above); tracks on the bottom plates' metal alone (a unit's wire
would cross the other nets' tracks).

## Voltage divider

**Adopt authored routing for the voltage divider.** The divider is the fourth
block to use the routing-construction API by default, and the first without
transistor rows: `Layout.resistors` still places the units and their tap, and
straight M1 wires join neighbouring units and the last unit to the tap's rail.
The research checkpoint's edited divider program is the starting point; its
baseline generator, which sent every other joint over the array, is not ported,
since the straight joint replaced it there. The last unit is upright for every
chain length, turning the first over when the chain is even, so that the ground
return stays a straight wire. The previous M3-column construction remains
callable for paired sweeps. Parameters and spec limits are unchanged; the
qualification record covers eight discrete points on both PDKs. *Rejected:* a
path around the row for even chains, which would need an order and a detour where
turning the units differently needs neither; keeping the research program's
odd-only restriction.

**Give the divider native M1 pins.** The ports' pins are on the units' M1
terminals and joints, not on M3 columns over the cell's height. No block places
the divider, the current mirror's authored pins are on M1 and M2 as well, and
columns are the convention of automatic rows and the imperative `column` helper,
which authored blocks should not need. The cost is a parent's: its `connect`
must find a height that every joined pin shares, and its wiring to `vin` and
`vss` is now outside the cell, in series with the chain. At the nominal sizes the
ratio's post-layout error falls from 0.05 % to below 0.005 %, partly because that wiring moved out.
*Rejected:* M3 columns drawn with `Layout.column` beside authored M1 joints,
which keeps the old helper alive in a default layout; M3 columns built from
routing wires and vias, whose extent to the cell's edges the routing API couldn't
state then (a boundary now can); deciding the interface for a parent that does
not exist yet.

## Deferred

* **Names for the StrongARM's internal nodes.** Its drawing doesn't label
  them, so they are `M1.d` and `M10.d`, which is what reports and probes
  call them.
