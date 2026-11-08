# Proposal: each finger's SA and SB, and nrs and nrd by the contacts' span

Status: built. Each extracted finger gets its SA and SB, which SKY130's
own stress model reads, and its nrs and nrd count how much of its width
its contacts span. After layout four sky130A tests fell short, which three
blocks answer, as the user decided once [The blocks'
answers](#the-blocks-answers) had measured them: the Miller OTA draws a
dummy at each row's end on sky130A, and passes; the StrongARM's threshold
scan finds its bracket's ends to 6.25 µV, and the four tracks' half-width
reads 134 µV, inside its guard; and the double tail, in both variants,
lists its decision time after layout on sky130A as a shortfall, at today's
sizes and without dummies, as nothing measured passed. gf180mcuD's stress,
by Ledare's estimate, is later work ([Later](#later)). The decisions are
in [decisions/](../../decisions/): "A transistor's nrs and nrd are
Ledare's estimate in BSIM4's geometry forms, ..." and "Each finger's sa
and sb are ..." in verification.md, "A schematic's netlist gives its
MOSFETs no sa or sb, ..." in netlists_and_simulation.md, and in blocks.md
"On sky130A every row of the Miller OTA has a dummy at each end, ...",
"StrongARM's deterministic threshold is checked separately from
capacitance intent, ..." and "On sky130A the double tail lists its
decision time after layout as a shortfall, ..."

It is the proposal of its own that
[estimates.md](estimates.md)'s decision 10 (b) calls for, of a
reader that Ledare lacked: each finger's SA and SB in the netlists. On
sky130A it is no estimate: the PDK's models have the stress, and
Ledare's netlists gave it nothing to read. On gf180mcuD, whose models
leave the stress out, the same lengths move nothing; an estimate of
GF180MCU's stress, SKY130's coefficients applied to each finger through
gradient.py's gate sources and instance multipliers, is a proposal of
its own, on top of this one ([Later](#later)). It answers
[pdk_rules.md](../pdk_rules.md)'s outcomes that waited on these readers:
MP.4's and MP.5's stress on sky130A, and DMF.4, licon.12 and the rest of
DFM.10.

## As built

**SA and SB.** SKY130's cards have BSIM4's stress from the diffusion's
length (nfet_01v8's `kvth0` 9.8e-9, `ku0` −2.7e-8, `kvsat` 0.2, against
`saref` and `sbref` of 1.04 to 3.0 µm by bin; pfet_01v8's in
`lod.spice`), and their subcircuits pass `sa`, `sb` and `sd`, 0 by
default, which turns the model off. matching.md's probe gave each finger
its lengths in scratch and moved the current mirror's ratio by −5.8 %
at tt. Magic extracts each finger as a device of its own, so the
extraction writes each its `sa` and `sb`, measured from the flat GDS as
the nrs and nrd are, and no `sd`. They are fingers.py's SA and SB, which
a test holds on the rows' cases of both PDKs, but that the run goes on
through a tap butted to it. Both PDKs' cards are BSIM4 4.5, nearly all,
which ngspice scales `sa` and `sb` for by the models' `.option scale`, as
it scales `w` and `l`: written in metres on sky130A, they read as a
millionth of their length, and every finger then simulates as if its
diffusion ended at its gate. So they are in the netlists' unit, which a
conformance case on each PDK holds.

**Before layout, none.** What moves a ratio is where a device's fingers
stand in diffusion that it shares with others, which no schematic
states; a schematic's netlist leaves the models at their reference
lengths, as the PDKs' subcircuits do.

**nrs and nrd.** They counted the squares from the gate to the nearest
contact, so a contact at a region's corner counted as a column as far from
the gate (DMF.4's worst as its best). They are now Ledare's estimate in
BSIM4's two geometry forms (ngspice's b4geo.c): each strip of the width
that a cut covers conducts over its distance d from the gate to the
nearest cut that covers it, d/W of a column across the width W, the wide
contact's, and each stretch u that none covers spreads its current along
the width to the covered width beside it, within the width or past its end
on the same piece, u³/(3·D·W²) at an end, the point contact's, where D is
the region's depth, fed by the covered width's distance, each strip
weighted by its nearness. It moves continuously as any cut moves, across
the width's ends too, where grouping cuts into columns and taking the
least, as first built, jumped, and so did leaving out the cuts past the
width's ends, as a cut slid off one (decisions/verification.md). The
models' rsh, 1.0 Ω a square on sky130A and 7 Ω on gf180mcuD, turns them
into each terminal's resistance. A 1 µm channel's column of three cuts
gives 0.0595 squares and one cut at its corner, as far from the gate, 0.69
(`extraction_test`); on gf180mcuD a 2 µm region's corner cut is about 7.2
Ω against 0.58 Ω for a column. On today's layouts `contact_coverage` keeps
every stretch under 0.305 µm, so the figures move little, but on every
contacted side: each side's squares rise 2.5 to 45 % on sky130A and 3.4 to
34 % on gf180mcuD, above the wide-contact reading that the squares to the
nearest contact were, the sky130A current mirror's fingers from 0.0275 to
0.0315. At the models' rsh the most that the estimate adds to a terminal
of a block is 2.9 to 45 mΩ on sky130A, the current mirror's 4.0 mΩ, and 23
mΩ to 0.51 Ω on gf180mcuD, the StrongARM's; each block's Spec line names
it after layout.

## What it moved

The figures here are the worst values over each test's conditions, against
main at b6a299921, before this change. Before layout only two moved: the
StrongARM's threshold, which the finer scan resolves (its half-width 25 to
18.75 µV on sky130A, 12.5 to 3.1 µV on gf180mcuD), and the Miller OTA's
area on sky130A, which its dummies widen by 5.7 %. After layout every
sky130A result of a block with a MOSFET moved, as each finger now has its
stress and its nrs and nrd Ledare's estimate, and with the blocks' answers
below. On gf180mcuD, where the nrs and nrd and the n-channel gates' sheet
resistance changed, the results moved by under 0.1 %, but for the double
tail's residual, +0.55 % of about 1 µV, the preamplifier's systematic
offset, −0.11 %, the sensitivities to a gradient, the current DAC's by up
to 27 % of nLSB-sized figures and the mirror bank's by 1.3 %, and the
StrongARM's threshold, as before layout. No result changed but the double
tail's decision time on sky130A, over its limit, which its BUILD.bazel
lists. On sky130A after layout:

| Block | What moved |
|---|---|
| current mirror, all six variants | mean ratio −7.0 to −10.1 %, the base variant 2.045 to 1.889 (−7.6 %), within 1.8 to 2.2; its current −3.5 to −5.4 %; the unity-ratio variant's ratio within 5.2 % of its limit, from 69.8 % |
| mirror bank | ratios −0.11 to −0.23 %, about −1100 to −2300 ppm, against matching.md's probe's −1880; highest outputs +2.6 to +5.4 % |
| OTA, fast OTA, low-offset OTA | supply current −3.6 to −3.9 %, unity-gain frequency −2.5 to −3.7 %; the fast OTA's 3-sigma offset +4.1 %, within 3.6 % of its limit, from 7.4 % |
| Miller OTA, with its dummies | area +5.7 %; mean offset +7.0 %, within 4.4 % of its limit, from 10.7 %; supply current +1.9 %; slew rates −4.7 % falling, +3.2 % rising; unity-gain frequency +2.5 % |
| resistor-load preamplifier | supply current +14.7 %, its budget within 1.3 %, from 6.7 %; tail voltage +18.6 %; gain 13.70 to 13.97 dB |
| inverter, its three-stage chain, the buffer | delay −6.2 % and −6.8 %; the buffer's rising delay −9.1 %, falling −4.1 %; switching threshold within 6.2 % and 5.4 % of its window (inverter, buffer), from 27.9 % and 26.5 %, the chain's within 23.0 %, from 34.5 %, at the window's other end |
| double tail, both variants | decision time +8.1 % and +8.2 %, over its limit |
| StrongARM | decision time +1.1 %; threshold's half-width 100 to 87.5 µV, the four tracks' 125 to 134 µV, within 10.4 % of its guard, from 16.7 % |
| current DAC | currents −0.15 %, gain error 0.97 to 0.78 %; INL and DNL change sign within 2.5 mLSB |
| power switch, buck stage | drops +2.6 % and +2.0 %, the buck stage's high side's within 4.9 % of its budget, from 9.3 % |

The capacitor array, the RC low-pass and the voltage dividers have no
MOSFET and didn't move.

## The blocks' answers

What follows was measured in scratch, through each block's own sweep
(the layout, DRC, LVS, the extraction and the spec's every test after
layout), on sky130A alone, before the blocks changed; then what each
block became. gf180mcuD's dummies wait for the estimate of its stress
([Later](#later)).

**Dummies at the rows' ends**, one at each outer end and then two, the
rows' own statement (`row(..., dummies=n)`). A dummy whose row doesn't end
on its bulk has its gate as a terminal on the bulk, which the routing must
join to it. On the Miller OTA's sky130A picture one label, `vdd.g↑`,
straps its input row's dummies' gates to the tap row above, and the layout
draws. The double tail's three rows that don't end on their bulk have
their dummies' gates on the side away from their bulk's tap row, and the
StrongARM's rows leave theirs unjoined too: their pictures would need a
column or a run for them. Those were measured first in matching.md's
probe's form, and the double tail's then drawn (below): the layout as it
is, each outer finger's SA or SB lengthened by what the rows with dummies
place, which leaves out the dummies' junctions and gates on the nets that
their rows end on. On the Miller OTA the two forms' margins agree within
0.6 points.

| Block | Dummies | Area (limit) | Falling short after layout (margin) |
|---|---|---|---|
| Miller OTA | none | 1376 µm² (3500) | mean offset 1.12 mV (−3.9 %); gain at a low output 53.60 dB (−1.1 %) |
| | 1, drawn | 1455 µm², +5.7 % | none: mean offset +4.4 %, that gain +1.0 % |
| | 2, drawn | 1518 µm², +10.3 % | none: +7.0 % and +1.5 % |
| double tail | none | 171.7 µm² (278.75) | decision time 523 ps (−4.5 %) |
| | 1, probe's form | about 186.6 µm² | 507 ps (−1.4 %) |
| | 2, probe's form | about 200.1 µm² | 503 ps (−0.6 %) |
| double tail, authored | none | 178.2 µm² (278.75) | 526 ps (−5.2 %) |
| | 1, probe's form | about 193.3 µm² | 510 ps (−2.0 %) |
| | 2, probe's form | about 207.2 µm² | 506 ps (−1.2 %) |

An area of the probe's form is the cell as it is, wider by what the rows
with dummies widen (0.90 µm and 1.72 µm on the double tail). The Miller
OTA's layout took 3.5 to 3.6 s with or without dummies. The double
tail's dummies end on `fn` and `fp`, its first stage's outputs, whose
junctions and gates would slow it further: dummies alone don't bring it
within 500 ps.

**The double tail's sizes.** Its sweep, after layout, of one size at a
time, with each finger's stress and without dummies: a wider PMOS latch
or latch tail decides within 500 ps but spends more than the energy
budget, 1.33 pJ, at one condition, and a wider NMOS latch, input pair,
input tail or switches decides later. With a dummy at each row's end in
the probe's form, a latch of 7.5 µm, from 7, meets both, by the least
margin of the block's.

| Size | Dummies | Area | Decision time | Energy budget |
|---|---|---|---|---|
| PMOS latch 8 µm, from 7 | none | 202 µm² | 485 ps (+3.0 %) | 1.34 pJ (−0.9 %) |
| PMOS latch 7.5 µm | none | 199 µm² | 491 ps (+1.8 %) | 1.34 pJ (−0.5 %) |
| | 1, probe's form | 199 µm², more with its dummies | 476 ps (+4.8 %) | 1.33 pJ (+0.19 %) |
| latch tail 32 µm, from 28 | none | 202 µm² | 492 ps (+1.6 %) | 1.37 pJ (−3.0 %) |
| latch tail 30 µm | none | 199 µm² | 494 ps (+1.1 %) | 1.35 pJ (−1.5 %) |
| | 1, probe's form | 199 µm², more with its dummies | 479 ps (+4.1 %) | 1.34 pJ (−0.8 %) |
| NMOS latch 1.5 µm, from 1 | none | 172 µm² | 534 ps (−6.8 %) | 1.32 pJ (+1.1 %) |
| switches 4 µm, from 3 | none | 179 µm² | 590 ps (−18.1 %) | 1.54 pJ (−16.1 %) |
| input tail 2.5 µm, from 2 | none | 172 µm² | 577 ps (−15.4 %) | 1.22 pJ (+8.3 %) |
| input pair 4.5 µm, from 4 | none | 177 µm² | 526 ps (−5.2 %) | 1.34 pJ (−0.9 %) |

Each wider latch stage widens the cell to 12.2 µm, within its 37.6 µm.
The probe's form leaves out what the dummies' junctions and gates add to
`fn` and `fp`, in the energy as in the time, so the 0.19 % is no margin
to rely on. Without changing a requirement, the block needs a larger
change than one size, which the sweep didn't find; with one, the decision
time's limit, 500 ps, by about 5 % (523 and 526 ps today), or the energy
budget, 1.33 pJ, by about 1 % with a latch of 7.5 µm. The authored
variant has the same sizes and wasn't swept.

**The StrongARM's threshold.** Its fine scan steps 25 µV, so its
half-width is a multiple of 12.5 µV; after layout it reached its guard,
150 µV, which it fell short of by rounding: the guard holds the
measurement's precision, not a figure of the comparator. Scanned at 6.25
µV, the four tracks' half-width is 128 µV at worst after layout, over the
test's 30 conditions, and 75 µV with a dummy at each row's end in the
probe's form (its rows 1.01 µm wider, about 191 µm² from 175.4, against
its limit of 193.8 µm², before whatever joining its dummies' gates adds).

**The double tail's dummies, drawn.** Its pictures with dummy switches,
columns inserted beside its rows, join the dummies' gates of its three
rows that don't end on their bulk: the PMOS latch's and the precharge
switches' to its vdd columns on m2, the input pair's down a column of
their own from the ground tap's rail beyond its brackets. With a dummy
at each row's end the cell is 12.27 × 16.34 µm, 200.4 µm², against
171.7 µm², and after layout it decides in 533 ps (−6.6 %) and spends
0.8 % more than the energy budget: the dummies' junctions and gates on
`fn` and `fp` cost more than their stress gives. With them, the PMOS
latch at 7, 7.5 and 8 µm and the latch tail at 28 and 30 µm, jointly:

| PMOS latch, latch tail | Area | Decision time | Energy budget |
|---|---|---|---|
| 7, 28 µm (today's) | 200 µm² | 533 ps (−6.6 %) | −0.8 % |
| 7.5, 28 µm | 221 µm² | 501 ps (−0.2 %) | −3.8 % |
| 8, 28 µm | 224 µm² | 495 ps (+1.0 %) | −4.3 % |
| 7, 30 µm | 221 µm² | 504 ps (−0.8 %) | −4.9 % |
| 7.5, 30 µm | 203 µm² | 524 ps (−4.7 %) | −3.3 % |
| 8, 30 µm | 224 µm² | 492 ps (+1.6 %) | −6.1 % |

None passes both, so the search stopped there.

**What each block became.**

- The Miller OTA, on sky130A, a dummy at each end of every row, drawn
  as measured, its picture's one label strapping the input pair's
  dummies' gates to the tap row above: every test passes after layout,
  its mean offset 4.4 % and its gain at a low output 1.0 % inside, in
  1455 µm². gf180mcuD's rows are as they were.
- The StrongARM's threshold, both variants and PDKs: after its fine
  scan, a scan at 6.25 µV about each end of the bracket, 9 cycles each,
  refines that end, or keeps the fine scan's where it decides nothing
  more there, 18 cycles more than the 104 of a measurement (17.3 %), and
  a stage. The four tracks' half-width after layout on sky130A is 134 µV
  at worst, inside its 150 µV guard; the three-level StrongARM's 87.5 µV.
  One scan across the whole bracket instead found no resolved transition
  on sky130A after layout, where the bracket is wide and mostly
  undecided; a fine scan at 6.25 µV over its whole span found 128 µV for
  180 cycles more. The DAC comparator has no spec and places the
  StrongARM's own target, so it runs no scan of its own. No layout
  changed.
- The double tail, both variants: today's sizes and layout, and a
  shortfall listed after layout on sky130A, its decision time at its two
  slow conditions, with these measurements as the reason, which makes it
  unfinished; no other block uses it.

## Later

- gf180mcuD's stress, as Ledare's estimate: SKY130's coefficients
  applied to each finger, through gradient.py's gate sources and
  instance multipliers, as `delvto` is ignored on both PDKs. It reads
  the same lengths: `Finger.sa` and `sb` before layout, where a
  gradient's places are found, and each extracted device's `sa` and `sb`
  after it. MP.4's and MP.5's stress on gf180mcuD wait for it.
