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
sizes and without dummies, as nothing measured passed. On gf180mcuD,
whose models leave the stress out, each extracted finger takes Ledare's
rough estimate of it, SKY130's coefficients against GF's own reference
length ([gf180mcuD's stress, by Ledare's
estimate](#gf180mcuds-stress-by-ledares-estimate)): the Miller OTA draws a
dummy at each end of its rows there too, but the driver's, and passes, and
the folded cascode lists seven figures after layout as shortfalls, as
dummies left them short. The decisions are
in [decisions/](../../decisions/): "A transistor's nrs and nrd are
Ledare's estimate in BSIM4's geometry forms, ..." and "Each finger's sa
and sb are ..." in verification.md, "A schematic's netlist gives its
MOSFETs no sa or sb, ..." in netlists_and_simulation.md, and in blocks.md
"Every row of the Miller OTA has a dummy at each end, ...", "StrongARM's
deterministic threshold is checked separately from capacitance intent,
..." and "On sky130A the double tail lists its decision time after layout
as a shortfall, ..."; gf180mcuD's estimate's are in its section.

It is the proposal of its own that
[estimates.md](estimates.md)'s decision 10 (b) calls for, of a
reader that Ledare lacked: each finger's SA and SB in the netlists. On
sky130A it is no estimate: the PDK's models have the stress, and
Ledare's netlists gave it nothing to read. On gf180mcuD, whose models
leave the stress out, the same lengths move nothing but through Ledare's
estimate of GF180MCU's stress, SKY130's coefficients applied to each
finger through gradient.py's gate sources and instance multipliers, built
on top of them ([gf180mcuD's stress, by Ledare's
estimate](#gf180mcuds-stress-by-ledares-estimate)). They answer
[pdk_rules.md](../pdk_rules.md)'s outcomes that waited on these readers:
MP.4's and MP.5's stress on both PDKs, and DMF.4, licon.12 and the rest
of DFM.10.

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
block became. gf180mcuD's came with the estimate of its stress
([gf180mcuD's stress, by Ledare's
estimate](#gf180mcuds-stress-by-ledares-estimate)).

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
  1455 µm². On gf180mcuD, with the estimate, every row but the driver's
  has them too (below).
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

## gf180mcuD's stress, by Ledare's estimate

GF's cards set BSIM4's stress coefficients, `ku0`, `kvth0` and `kvsat`, to
0, 196 of its 198 by stating it and two by BSIM4's default, against a
`saref` and `sbref` of 0.44 µm in the 3.3 V devices' cards and 1 µm in the
6 V devices' (`pfet_06v0`'s by BSIM4's default); the sources don't say
why. Their subcircuits pass `sa` and `sb`, so the lengths that the
extraction writes reach the cards and move nothing. Ledare's rough
estimate fills the gap (`estimated_diffusion_stress` in
gf180mcuD_estimates.txtpb): BSIM4's stress form with SKY130's
coefficients, on each extracted finger. Of a finger W wide and L long,
with OD = 1/(SA + L/2) + 1/(SB + L/2) and OD_ref its value at SA = SB =
SAREF (b4v5temp.c):

    ΔVth0 = KVTH0 / (1 + WKVTH0 / W) · (OD − OD_ref)
    u0 · (1 + ρ) / (1 + ρ_ref),   ρ = KU0 / (1 + WKU0 / W) · OD

The first raises an NMOS finger's |Vth| and lowers a PMOS finger's where
OD is above its reference's. GF's cards ignore `delvto`
(conformance_test.py), so each finger takes it as gradient.py takes a
gradient: a source in series with its gate, which moves the gate by the
rise of its |Vth|, and its instance multiplier times its mobility's factor
(ic/ledare/sim/stress.py). It leaves out KVSAT's own factor on the
saturation velocity, which neither gives, and the multiplier scales the
finger's charges with its current, as a gradient's current factor does.
The spec checks and the sweeps apply it after layout, to each finger of
the extracted netlist of a class that it names, once they have read its
fingers' places; before layout none, as on sky130A, and the Spec line says
so: "before layout, without Ledare's rough estimate of the diffusion's
stress; after layout, with ... and with Ledare's rough estimate of the
diffusion's stress, from SKY130's coefficients". The decisions are in
[decisions/](../../decisions/): "gf180mcuD's diffusion's stress is
Ledare's rough estimate, ..." in pdks_and_tools.md, "Ledare's estimate of
a PDK's diffusion's stress shifts each extracted finger ..." in
netlists_and_simulation.md, the Spec line's words in verification.md's
"The spec's line names what its results rest on ...", and in blocks.md
"Every row of the Miller OTA has a dummy at each end, ..." and "On
gf180mcuD the folded cascode lists seven figures after layout as
shortfalls, ..."

The four questions, as the user decided them:

1. **The reference length: GF's own `saref` of each class, on an
   assumption.** BSIM4's terms are differences of 1/(SA + L/2) from the
   reference's, so the reference is where a finger moves by nothing. The
   estimate assumes that GF characterised its devices at the `saref` that
   its cards state, so that a finger drawn at it is the device that the
   card describes: against GF's reference the estimate moves that finger
   by nothing and any other by the stress beyond it, which is what it is
   to mean; against SKY130's, 1.04 to 3.0 µm by bin, it would move GF's
   own finger by the difference between the two references, counting again
   what the card holds. The cards don't establish the assumption: with
   their coefficients at 0, nothing that they predict depends on `saref`
   (ngspice's b4v5temp.c), and no source of GF's says at what geometry its
   devices were measured. Without it neither reference is the better; GF's
   at least moves a finger drawn as the cards state by nothing. Against
   GF's, a finger inside a long diffusion moves the most, as its diffusion
   runs furthest from the card's; against SKY130's 3 µm, the fingers at a
   diffusion's ends. A core finger 1 µm wide and 0.28 µm long, its |Vth|
   and its mobility:

| SA = SB | NMOS, GF's 0.44 µm | PMOS, GF's 0.44 µm | NMOS, SKY130's 3 µm | PMOS, SKY130's 3 µm |
|---|---|---|---|---|
| 0.30 µm | +9.0 mV, −3.3 % | −30.1 mV, +3.5 % | +31.9 mV, −10.7 % | −107.2 mV, +13.8 % |
| 0.44 µm | none | none | +23.0 mV, −7.7 % | −77.1 mV, +9.9 % |
| 3 µm | −23.0 mV, +8.4 % | +77.1 mV, −9.0 % | none | none |
| 30 µm | −27.6 mV, +10.1 % | +92.7 mV, −10.8 % | −4.7 mV, +1.6 % | +15.6 mV, −2.0 % |

The current mirror, whose output's fingers stand at its row's ends and
whose input's in the middle, moves alike against either: after layout its
mean ratio at tt by −6.11 % against both, its worst ratio over its
conditions by −7.32 % against GF's reference and −7.35 % against SKY130's
3 µm, and its current by −3.43 % and −3.46 %, as a ratio cancels what its
fingers share. Nor did SKY130's reference spare the two blocks that fell
short (below): the folded cascode's seven figures fell short against it
too, and the Miller OTA's supply current exceeded its budget by 1.7 %.
*Rejected:* SKY130's reference (on the assumption, it counts what GF's
card holds again).

2. **The classes: SKY130's of the same role.** As gf180mcuD's other
   estimates from SKY130's figures, by "An estimate from another PDK's
   figures for a device class takes those of that PDK's class of the same
   role, ..." (decisions/pdks_and_tools.md): each descriptor names its
   classes by the same roles, `core`, the thin-oxide devices, and
   `thick_oxide`, the thick-oxide devices at a 5 V supply. The reference
   is GF's card's:

| GF180MCU's class | Role | SKY130's class | KVTH0 | KU0 | WKVTH0 | WKU0 | Reference |
|---|---|---|---|---|---|---|---|
| nfet_03v3 | core | nfet_01v8 | 9.8e-9 V m | −2.7e-8 m | 0.20 µm | 0 | 0.44 µm |
| pfet_03v3 | core | pfet_01v8 | 3.29e-8 V m | 4.5e-8 m | 0.20 µm | 0.25 µm | 0.44 µm |
| nfet_06v0 | thick_oxide | nfet_g5v0d10v5 | 1.1e-8 V m | −4.5e-8 m | 0.65 µm | 0.20 µm | 1 µm |
| pfet_06v0 | thick_oxide | pfet_g5v0d10v5 | 3.5e-8 V m | 7.0e-8 m | 0.65 µm | 0 | 1 µm |

Ledare draws the 3.3 V devices alone. GF's 5 V devices, which no class
names and no block draws, get none; a class that named them would take
g5v0d10v5's by the same role. *Rejected:* the classes matched by their
supplies (GF's 3.3 V devices lie between SKY130's two classes, as the
forward bias's entry finds).

3. **The firmness: Ledare's rough estimate.** How far it holds is
   uncertain. The figures are another PDK's, of another node and its
   isolation, which SKY130 fitted to its own devices over its own
   diffusion lengths; they are extrapolated to GF's process and, against
   GF's reference, to diffusions tens of µm long, and SKY130's own classes
   span 7.9e-9 to 3.5e-8 V m of KVTH0 and −4.5e-8 to 7.0e-8 m of KU0;
   nothing of GF's process holds them to a measurement. The shifts inside
   long diffusions, +77 to +93 mV of a core PMOS's |Vth| at 3 to 30 µm,
   which set the folded cascode's shortfalls (below), rest on that
   extrapolation. And the estimate applies BSIM4's form whole, the
   mobility's term too, where ngspice applies to SKY130's own cards the
   threshold's and the saturation velocity's alone: its BSIM4 code sets
   the mobility that a device's evaluation reads back to the unstressed
   one times the instance's `mulu0` (b4v5temp.c, as its later versions
   do). A core NMOS finger 1 µm long, at 0.27 µm against 3 µm, near
   threshold in the linear region, moves by −9.8 % with SKY130's cards,
   and by −14.8 % by the estimate, −9.8 % by its threshold's term alone
   (ic/ledare/pdk/stress_bsim4_test.py, which holds the threshold's term
   to the cards and the mobility's to BSIM4's form). So the estimate moves
   gf180mcuD's fingers by more than SKY130's cards move sky130A's in
   Ledare's simulations. The results name it so: "with Ledare's rough
   estimate of the diffusion's stress, from SKY130's coefficients".

4. **A block declines or scales it as it does any estimate.** In
   `declined_estimates`, or in `estimate_overrides` as its own scale of
   the coefficients (the unit that `ESTIMATES` gives it, "times the
   coefficients"), each with its reason, which the spec checks and the
   sweeps take as they take a mismatch's (`--declined-estimate`,
   `--estimate-override`), and which its Spec line says: "without Ledare's
   roughly estimated diffusion's stress", or "with the block's own
   diffusion's stress, 0.5 times the coefficients, in place of Ledare's
   estimate". No block declines or scales it.

### What it moved

After layout on gf180mcuD, against main at a2f888119, the worst values
over each test's conditions, with the blocks' answers below; before layout
nothing moved. The blocks without a MOSFET didn't move, nor, by more than
0.01 %, the inverter, its three-stage chain and the buffer, whose fingers'
diffusions run 0.44 µm on each side, the reference.

| Block | What moved |
|---|---|
| current mirror, all six variants | mean ratio −5.6 to −8.1 %, the base variant 2.055 to 1.929 (−6.1 %), within 1.8 to 2.2; worst ratio −6.8 to −9.6 %; current −3.2 to −4.6 %; the unity-ratio variant's mean within 44.2 % of its limit, from 72.7 % |
| mirror bank | highest outputs +1.0 to +2.1 %; ratios per current-factor gradient −8 to −37 % |
| OTA, fast OTA, low-offset OTA | supply current −3.4 to −9.7 %; unity-gain frequency −1.2 to −2.3 %, the fast OTA's within 4.5 % of its limit, from 6.7 %; offset without mismatch −3.4 to −7.3 % |
| Miller OTA, with its dummies | area +7.4 %; supply current +2.1 %, within 5.2 % of its budget, from 7.1 %; mean offset +13.1 %; offset without mismatch 0.21 to 0.31 mV; phase margin +2.7 %; rising slew rate +2.4 % |
| folded cascode | seven figures short, which it lists (below): gains −22.9 to −32.0 %, settling +53 and +64 %, offset without mismatch −0.28 to −2.08 mV, mean offset +144 %; unity-gain frequency −30.2 %; 3-sigma offset +38.6 %; supply current +8.2 %, within 2.3 % of its limit, from 9.7 % |
| preamplifier | supply current +6.9 %, its budget within 2.3 %, from 8.6 %; output common mode −5.9 %, within 1.5 % of its limit, from 22.5 %; gain 10.58 to 11.20 dB |
| double tail, both variants | decision time +5.7 %; the base variant's offset without mismatch +34 %, within 22.5 % of its limit, from 42.2 % |
| StrongARM, both variants | energy +2.5 and +2.6 %, the four tracks' budget within 5.0 %, from 7.1 %; decision time −0.9 % |
| current DAC | INL and DNL change sign within 2.8 mLSB; gain error 1.22 to 1.04 %; sensitivities to a current-factor gradient up to 8.7 times, to at most 0.09 µLSB per %/mm |
| power switch, buck stage | drops +12.0 and +12.2 %, their budgets within 11.7 and 13.0 %, from 23.0 and 24.8 % |

### The blocks' answers

The Miller OTA's supply current after layout, 564 µA at ff, −40 °C and 1.1
of the supply, exceeded its 560 µA budget by 0.8 %, and seven of the
folded cascode's figures fell short. The user decided: dummies at the
rows' ends, one at each and then two, the fewest that pass with a margin,
drawn; where none pass, today's layout and a shortfall listed after layout
on gf180mcuD, with these measurements; no requirement moved, the estimate
neither declined nor scaled, and sky130A's layouts as they are.

Measured through each block's sweep, on gf180mcuD after layout. The folded
cascode was measured in matching.md's probe's form, each row's end
fingers' diffusion lengthened by what its dummies would place, 1.08 to
1.52 µm a dummy: its rows stand in one frame, each lengthened alike at
both ends. The Miller OTA's was drawn instead: in the probe's form its
core's rows and its second stage's, side by side in two frames, read as
one, so the pair's diffusion was lengthened at one end alone, which put
its mean offset at 7.8 mV, a figure of the probe, not of dummies.

| Block | Dummies | Area (limit) | Falling short after layout (margin) |
|---|---|---|---|
| Miller OTA | none | 2207 µm² (3500) | supply current 564 µA (−0.8 %) |
| | 1, drawn, every row but the driver's | 2371 µm², +7.4 % | none: supply current 531 µA (+5.2 %), rising slew rate (+7.6 %) |
| folded cascode | none | 3775 µm² (4336) | gain 49.60 dB (−8.5 %), at the output's ends 49.88 (−8.0 %) and 43.47 dB (−19.8 %); settling 61.5 (−23.1 %) and 63.4 ns (−26.9 %); offset without mismatch −2.08 mV (−14.6 %); mean offset 2.12 mV (−28.8 %) |
| | 1, probe's form | the cell as it is, which its dummies would widen | the same seven: 50.31 (−7.2 %), 48.60 (−10.3 %) and 46.10 dB (−14.9 %); 63.8 (−27.6 %) and 66.0 ns (−32.1 %); −1.85 mV (−1.7 %); 2.01 mV (−21.6 %) |
| | 2, probe's form | as above | six: 50.69 (−6.5 %), 48.61 (−10.3 %) and 47.01 dB (−13.2 %); 63.4 (−26.9 %) and 65.7 ns (−31.5 %); 1.95 mV (−18.0 %); the offset without mismatch within, −1.75 mV (+3.5 %) |

The Miller OTA's dummies took one edit of its gf180mcuD picture: its
pair's row ends on `tail`, so the dummies' gates, on `vdd`, need joining,
and gf180mcuD has no tap row above the pair, as sky130A has; a line
inserted in the channel above it puts a via on each of `vdd`'s straps at
the core's sides, D and V, which pass over the row's ends, each with a
label `vdd.g↑`, an access from a dummy's gate. The other rows end on their
bulk, and their dummies are tied where they are. The driver's row draws
none: its dummies, tied to `vss` on `m1` round its row's ends, the
lowering can't prove apart from `y`'s `m1` run into RZ below it, and every
test passes without them. Two at each end don't fit the picture: the
dummies' gate that a label reaches stands right of where D, 0.9 µm wide,
passes left of the load's row. The layout takes 8.8 s to draw, against 8.3
s (the median of five).

**What each block became.**

- The Miller OTA, on gf180mcuD, a dummy at each end of every row but the
  driver's, drawn as measured: every test passes after layout, its supply
  current 5.2 % inside its budget and its rising slew rate 7.6 % above its
  limit, the least margins, in 2371 µm², 70.01 by 33.86 µm. Its pair and
  its mirror now meet the dummies rule on gf180mcuD too, and moderate.
- The folded cascode: today's sizes and layout, and seven figures listed
  after layout on gf180mcuD, with these measurements as the reason, which
  makes it unfinished; no other block uses it.

## Later

- The symmetry check's operating point from the extracted netlist. It
  simulates the schematic's on both PDKs
  (ic/ledare/layout/operating_point.py), holding the drops in the
  extracted wiring at the schematic's currents, so neither PDK's stress
  reaches it, and the estimate moved none of its results.
