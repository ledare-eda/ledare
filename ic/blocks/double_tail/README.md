# Double-tail comparator

A double-tail latched comparator (Schinkel et al., ISSCC 2007), the
alternative to the StrongARM ([strongarm](../strongarm)) in the same SAR
ADC. It has two stages, each with a tail of its own. While `clk` is low
(reset), the PMOS switches M3 and M4 precharge the input stage's outputs
`fn` and `fp` to the supply, which turns on the NMOS switches M5 and M6
and holds the outputs at ground; the latch stage's tail M11 is off, as
`clkb` is high. When `clk` rises and `clkb` falls, the input stage's tail
M0 turns on and the input pair M1/M2 discharges `fn` and `fp` at rates set
by the inputs, while M11 feeds the cross-coupled latch M7 to M10. The
switch whose gate falls first lets its output rise, and the latch
regenerates the difference. `outp` ends high when `inp` is above `inn`.
The switches are the latch stage's reset: no other device holds the
outputs.

* `double_tail.py`: the schematic, with the two sides of both stages as
  symmetric pairs, and its matched groups (see [Matching](#matching)).
* `double_tail_bench.py`: sequences of clock cycles in one transient
  simulation, with each input on a capacitor DAC's top plate (a capacitor
  driven from its bottom plate, otherwise floating), so that the charge the
  comparator kicks back into its inputs moves them as it would move the
  DAC's; the decision, the decision time, the kickback and what of it is
  left at the next decision, the input difference that the comparator
  sees, and the outputs' and `fn`'s and `fp`'s levels at the end of the
  reset; and the offset, by stepping the input difference, or, for what a
  gradient across the die changes it by, from where the latch's
  regeneration starts. `clkb` can be made late.
* `double_tail_layout.py`: the layout. The two stages' rows, their gaps
  `auto` (`place_double_tail`), are routed from three
  [routing pictures](../../ledare/docs/pictures.md) (see [Layout](#layout)).
* `double_tail_authored_layout.py`: the authored construction of the same
  routing on the same rows, at the gaps that it needs, `route_authored`,
  kept beside the pictures as the authored routing API's example of
  routes that depend on the parameters, which the layout draws where the
  parameters choose it (`routing: AUTHORED`), as the variant
  `double_tail_authored` does (see [The authored
  construction](#the-authored-construction)).
* `double_tail_spec.py`: the requirements (see below).
* `double_tail_inspection.py`: reports of either layout's route pairs,
  each against its mirror image (see the
  [qualification](qualification/README.md)).

Each PDK has its own sizes, and the parameter files say why each is what
it is, with what the sweeps measured: on both, the switches' width sets
the offset and costs speed, and on sky130A, at 0.9 of its supply, the
slow corners leave little room for either stage.

`clkb` is a port, and the bench drives both phases with the same edges
unless it is told to make `clkb` late. A port keeps the block simple, and
leaves the phases' timing to the clock generator, which has to meet it. If
`clkb` falls late, `fn` and `fp` can both be below the switches' threshold
before the latch's tail turns on; the latch then starts from nearly equal
outputs, which the faster of `fn` and `fp` has pulled down more through
its switch's gate-drain capacitance, the wrong way, and decides slowly or
wrongly. The spec requires right decisions with `clkb` half a clock edge
late (a hundredth of the clock period: 20 ps on sky130A, 50 ps on
gf180mcuD) at every condition of the decision test. The margin is
smallest at -40 °C and a common mode of 0.8 of the supply, where `fn` and
`fp` fall fastest against the latch, and there at fs and 0.9 of the
supply, where the latch's PMOS are slow; a late `clkb` also delays the
decisions there. An inverter inside the block would make `clkb` late by
its own delay at every corner, more than half an edge; outside it, the
clock generator can make both phases from one edge, and has to keep them
within half an edge of each other.

## Spec

The limits that come from what the block took were set on its first
layout, the rows engine's, since replaced (see [Layout](#layout)).

The comparator is the StrongARM's alternative in the same SAR ADC, so the
spec takes the StrongARM's clock period, input and limits, and adds what
the double tail is for:

* With a 2 ns clock period on sky130A and 5 ns on gf180mcuD, inputs of
  +5 mV and -5 mV are decided correctly, each sign after each sign, within
  500 ps on sky130A and 1.5 ns on gf180mcuD of the clock's rising edge (the
  outputs differ by half the supply), with 5 fF on each output, as for the
  StrongARM.
* The conditions are the StrongARM's, every corner at -40 and 125 °C and
  common modes of 0.5 and 0.8 of the supply, at 0.9, 1.0 and 1.1 of the
  nominal supply rather than at the nominal supply only: the double tail is
  meant to work at a lower supply than the StrongARM. That makes 60
  conditions, against the StrongARM's 20.
* With `clkb` half a clock edge late, inputs of either sign in turn are
  still decided correctly, at the same conditions (see above).
* The inputs are the top plates of the capacitor array of
  [cdac](../cdac), 640 fF on sky130A and 1.74 pF on gf180mcuD. The
  kickback, the most that the comparator moves the difference between its
  inputs from where it was at the clock's rising edge until its latch has
  committed (the outputs differ by a tenth of the supply), is at most 1 mV,
  a fifth of the smallest input, so that a 5 mV input still has 4 mV when
  it is decided. After that, as the outputs swing apart, the comparator
  still moves its inputs, but that can't change the decision, and the
  charge comes back as the comparator resets: the residual, how far the
  inputs have moved by the next rising edge where the DAC holds them, would
  be an error in the next decision's input, and has the same limit. (The
  kickback is charge, which the DAC's capacitance turns into a voltage; a
  smaller DAC sees more of it.)
* The outputs reset to within 5 % of the supply of ground, and `fn` and
  `fp` to within 5 % of the supply, by the end of the reset phase, so that
  a decision doesn't depend on the one before.
* An offset is the difference between the inputs at the clock's rising
  edge, as the bench measures it there, at which the decisions change
  sign. A source's step reaches its input only in part, as the input's own
  capacitance (the pair's gates and the wiring) shares it with the DAC's:
  after layout, the steps reach the inputs 0.75 % smaller on gf180mcuD and
  2.6 % smaller on sky130A (0.56 % and 2.1 % in the schematic). In the
  sources' differences, which start at -6 mV for the offset without
  mismatch and step towards +6 mV, a threshold of zero would read as up to
  a step (0.2 mV) high, and in the Monte Carlo's, which start at -60 mV,
  as up to 1.6 mV high.
* The 3-sigma offset from mismatch, over 176 Monte Carlo samples at the
  nominal condition and a common mode of 0.6 of the supply, is at most
  30 mV, and their mean at most 5 mV, the StrongARM's limits, each held
  by its 95 % confidence bound. On sky130A the offset is 85 % of the limit
  (25.6 mV, three runs of 30 samples pooled), where the bound of 30
  samples, 1.28 times the estimate, failed the limit; of 176, 1.10 times,
  it passes with a 90 % chance at that spread. The spec's 176 give
  22.2 mV before layout and 23.6 mV after, whose bound, 25.9 mV, is 14 %
  within the limit. The
  StrongARM's spec measured its offset at 0.6 of the supply too when these
  sizes were chosen, and now measures it at half the supply, where a DAC's
  top plates hold the inputs (see "Compared with the StrongARM" for both
  comparators there). The spec doesn't check it at other conditions,
  though the input stage's gain, which divides the switches' mismatch,
  changes with them. At 0.9 of the supply after layout (scratch code,
  30 samples each), it is 26.9 mV at tt and 26.2 mV at ss on sky130A, and
  19.5 and 17.8 mV on gf180mcuD: about what it is at the nominal
  condition.
* The offset per unit of a linear gradient across the die, of threshold
  and of current factor, worst over its direction, each polarity's own
  (`Gradients`), at the nominal condition and a common mode of 0.6 of
  the supply, which a cross-coupled quad of the input pair would cancel
  and Monte Carlo mismatch doesn't model: at the gradients that every
  spec assumes ([process.py](../process.py), 10 mV/mm and 1 %/mm), the
  offset from each may be a tenth of the 30 mV budget for the offset
  from mismatch, on top of the random offset, so both together add at
  most a fifth to it, as in every spec. The limits are 300 µm (µV of
  offset per mV/mm) and 3 mV per %/mm on both PDKs (see
  [Gradients](#gradients)).
* Without mismatch, the offset is within 1 mV of zero at common modes of
  0.5 and 0.8 of the supply, measured to about 0.2 mV (the step of the
  sources' difference). The schematic is symmetric, and reads zero to
  within a step; an offset of more than a step after layout would be the
  layout's asymmetry.
* A decision takes at most 1.26 pJ on sky130A and 3.69 pJ on gf180mcuD
  from the supply and the clocks' drivers (the charge that the clocks'
  sources drive into `clk` and `clkb`), a quarter more than the most that
  a decision took when the limit was set, after layout at the decision
  test's worst condition (1.01 pJ at sf, 125 °C and 1.1 of the supply on
  sky130A, 1.98 V, above the 1.95 V up to which SKY130's models are valid;
  2.95 pJ at ff, 125 °C and 1.1 of the supply on gf180mcuD): as
  for the StrongARM, the converter has a clock but no power budget. A
  larger latch, which decides sooner (see the parameter files), pays for
  its charge.
  And a decision takes more than the C V² of the output's 5 fF load,
  which it pulls up from ground: a floor that checks the measurement.
* The cell is no wider than the capacitor array's column, 37.575 µm on
  sky130A and 57.58 µm on gf180mcuD (its requirements' `max_width`, from
  `ic/blocks/cdac/requirements/sar_adc.bzl`, which the array's spec holds
  the array to at least), as it stands where the StrongARM does, on the
  array's top edge; and its area is at most a quarter more than it was when
  the limit was set, 223 µm² and 271 µm².

These conditions and limits are the block's requirements
(`DoubleTailRequirements`), which the spec reads, with where each comes
from: what the SAR ADC states about its comparator, the column, the
clock, the load, the DAC that the inputs are, the 5 mV input, the time to
decide it and the offset from mismatch, is `SAR_ADC`'s
([sar_adc.bzl](../cdac/requirements/sar_adc.bzl)), which the StrongARM
takes too, and how late `clkb` may be, the kickback's fifth of the input,
the offset without mismatch, the energy, the area and the inputs'
coupling (see [Coupling regression](#coupling-regression)) are in
`requirements/<pdk>.txtpb`. How the tests measure stays in the spec:
the conditions, the outputs' and `fn` and `fp`'s reset within 5 % of the
supply, the common mode of 0.6 of the supply at which the offset is
measured, the 176 samples, the coupling's weights, and the gradients'
tenth of the offset budget.

## Coupling regression

`Sensitive` in the schematic's `intents=` names `inp`, `inn`, `fn`, `fp`,
`outp` and `outn`; the integrating nodes and outputs are also `Aggressor`.
The clock ports supply aggressor defaults. `test_coupling` queries the wiring
capacitance from each aggressor to an input less that to its mirror image.

For `inp`, as the pictures draw it, `fn` and `fp` contribute +0.37142 and
−0.37142 fF on GF180MCU (+0.30263 and −0.30263 fF on SKY130), and `outp`
and `outn` +0.02563 and −0.02563 fF (+0.01492 and −0.01492 fF). Both
clocks contribute zero. `inn` has the opposite signs. These are extracted
wiring capacitances.

The spec weights each output by half of a 0.1 VDD differential swing before
the latch commits, each integrating node by half of 45 mV, and clocks by VDD.
The sum of absolute contributions is 0.02517 fC on GF180MCU and 0.01630 fC on
SKY130 at nominal supply. The fixed limits are 0.077 and 0.118 fC, a quarter
above the first layout's 0.0612474 and 0.0940644 fC, rounded outwards.
These weights and ceilings keep the coupling's regression comparison, not an
application charge budget or a claim that coupling alone predicts kickback.
The behavioral kickback and offset checks remain. Before layout the wiring
query is zero; these declarations change no routing.
`double_tail_sky130A_coupling_test` runs this check on the verified extraction
under `bazel test //...`, beside the full SKY130 post-layout spec.

## Compared with the StrongARM

The same bench (inputs on the DAC's capacitance, ±5 mV in turn, 5 fF on
each output) on both comparators' extracted netlists, at tt and 27 °C, as
the supply is lowered (scratch code, not a test; the spec's conditions
are in [Layout](#layout)). These were measured on each comparator's first
layout, the rows engine's, and on sky130A with the double tail's PMOS
latch and its tail at 4 and 16 µm, before its parameter file's sizes. Decision times after layout at common modes of
0.5 / 0.8 of the supply; "none" where some decision isn't made, or made
wrongly, within the evaluation phase. On sky130A, 1.1 of the supply is
1.98 V, above the 1.95 V up to which SKY130's models are valid
(proposals/done/signoff.md, decision 3):

| Supply | gf180mcuD StrongARM | gf180mcuD double tail | sky130A StrongARM | sky130A double tail |
|---|---|---|---|---|
| 0.6 | 975 / 756 ps | 746 / 674 ps | none / none | none / none |
| 0.7 | 694 / 632 ps | 569 / 536 ps | none / 605 ps | none / none |
| 0.8 | 571 / 563 ps | 478 / 465 ps | none / 426 ps | 558 / 569 ps |
| 0.9 | 503 / 519 ps | 423 / 424 ps | 474 / 336 ps | 411 / 393 ps |
| 1.0 | 461 / 490 ps | 387 / 398 ps | 310 / 278 ps | 332 / 303 ps |
| 1.1 | 433 / 466 ps | 362 / 380 ps | 244 / 241 ps | 282 / 253 ps |

* On gf180mcuD the double tail decides faster at every supply, by 11 to
  23 %: its latch has a tail of its own, sized for speed, and neither
  stage stacks more than three transistors between the supplies, where the
  StrongARM stacks four. On sky130A, where the StrongARM's sizes were
  chosen by post-layout sweeps (an input pair of eight 2 µm multipliers;
  see its parameter file), the StrongARM is faster wherever both decide,
  by 5 to 25 %, except at 0.9 of the supply and a common mode of half of
  it, where the double tail is 13 % faster. Only the double tail decides
  at 0.8 of the supply and a common mode of half of it, and only the
  StrongARM at 0.7 of the supply and a common mode of 0.8 of it. At ss,
  -40 °C and 0.9 of the supply on sky130A, after layout, both make every
  decision, the StrongARM in up to 0.91 / 0.52 ns and the double tail in
  up to 0.62 / 0.88 ns; at the nominal supply there, the StrongARM takes
  0.42 / 0.37 ns and the double tail 0.46 / 0.54 ns, which at the common
  mode of 0.8 is over the 500 ps limit.
* Until their latches commit, both comparators move their inputs by
  similar amounts on gf180mcuD (113 to 156 µV for the double tail, 80 to
  142 µV for the StrongARM), and the StrongARM more on sky130A (305 to
  593 µV against 242 to 343 µV), where its input pair is as wide as the
  double tail's (16 µm) and twice as long. As each pair's drains fall at
  rates that differ with the input, their difference couples into the
  inputs through the pair's gate-drain capacitance. After that, by the
  time the outputs differ by half the supply, the StrongARM moves them
  much more on gf180mcuD (194 to 737 µV against 7 to 99 µV for the double
  tail), and on sky130A at a common mode of half the supply (1.29 to
  2.18 mV against 63 to 117 µV), but less at 0.8 of it (47 to 288 µV
  against 246 to 364 µV). The StrongARM's input pair's drains swing with
  its latch as it regenerates; the double tail's input pair sees the latch
  only through the switches' gates, and its drains, `fn` and `fp`, both
  fall to ground whatever the decision. That later part comes back as the
  comparators reset. Both move the inputs' common mode as their pairs'
  channels form and their drains fall: on gf180mcuD by about as much, as
  the pairs are as large (7 to 32 mV for the StrongARM, 8 to 34 mV for the
  double tail), on sky130A the StrongARM more (27 to 63 mV against 13 to
  40 mV), as its pair there has twice the double tail's area.
* It takes more energy per decision: at the nominal supply and a common
  mode of half of it, 1.67 pJ against 0.92 pJ from the supply on
  gf180mcuD (1.8 times), and 0.50 pJ against 0.21 pJ on sky130A
  (2.4 times). While `fn` and `fp` fall, the latch's tail already drives
  current through the PMOS latch into the switches, which still hold the
  outputs low; the latch's tail is twice as wide as the StrongARM's on
  both PDKs. Its clocks' loads take more too: charging them from a
  driver's supply takes 0.33 pJ per decision for `clk` and `clkb` together
  against 0.18 pJ for the StrongARM's `clk` on gf180mcuD, and 0.12 against
  0.07 pJ on sky130A, which the figures above leave out.
* It needs two clock phases, whose timing it depends on (see above), and
  more transistors (12 rather than 11). As their pictures draw them, its
  layout is smaller, 14.41 × 14.85 µm against 14.86 × 18.93 µm on
  gf180mcuD (24 % less area) and 9.16 × 15.135 µm against 11.16 ×
  15.805 µm on sky130A (21 % less); with the gaps that it stated before
  they were `auto`, before step 8c's metal around the matched contacts,
  5 % more and 2 % less. Both comparators have
  four rows of transistors, the double tail's between three tap rows
  rather than two.
* Its offset is smaller than the StrongARM's on gf180mcuD, with an input
  pair of the same area (18.0 mV against 25.2 mV at 3 sigma, in the
  schematic), and about twice the StrongARM's on sky130A, whose pair there
  has twice the double tail's area (24.6 mV against 12.8 mV). Much of the
  double tail's is the switches', which the input stage's gain divides
  (see the parameter files). These are at 0.6 of the supply, where the
  double tail's spec measures the offset (see "Spec"). At half the supply,
  where the StrongARM's spec measures it, the double tail has 14.3 mV on
  gf180mcuD and 25.0 mV on sky130A in the schematic (14.3 and 25.1 mV
  after layout; scratch code, the spec's 30 samples), and the StrongARM
  18.5 and 10.6 mV.

## Layout

### The picture wanted

Written down from layout principles before trying the rows:

```text
tap vdd
M11 | M11              # the latch's tail, clkb's only device
M9 | M10               # PMOS latch
M7 M5 | M6 M8          # NMOS latch and switches, sharing the outputs' drains
tap vss                # shields the input stage from the latch's swing
M0 | M0                # the input stage's tail, clk
D M1 M2 | M1 M2 D      # input pair: a cross-coupled quad, common centroid,
D M2 M1 | M2 M1 D      # with dummies (D) at the ends of its rows
M3 | M4                # precharge, clk
tap vdd
```

* The input pair sets the offset, so it gets the most care: a
  cross-coupled quad, each device in four places whose centroid is the
  middle of the quad, so that a gradient in either direction changes both
  alike, with dummy fingers at the ends of its rows so that its outer
  fingers see the same edges as its inner ones.
* The two halves are mirror images about a vertical axis, so that `fn` and
  `fp`, and `outp` and `outn`, get the same parasitics; the tails are on
  the axis.
* Each clock stays in its own stage: `clkb` drives only M11, at the top,
  and `clk` only M0 and the precharge switches, in the input stage. A tap
  row between the stages shields the input stage, whose `fn` and `fp`
  integrate the input for the switches, from the latch's full swing.
* The nets that cross the axis cross where they are: the outputs in the
  latch stage, and the quad's inputs and drains in the input stage, so that
  neither stage's crossing nets pass the other stage. `fn` and `fp` are
  short: the input pair's drains, the precharge switches' drains, and the
  switches' gates just across the tap row.
* The inputs come in at the bottom, from the DAC, and the outputs and
  clocks leave at the top, to the SAR's logic: inputs and outputs, whose
  coupling is kickback, are at opposite ends.

### The layout drawn

`place_double_tail` places the picture wanted's rows, but for the quad,
their gaps `auto`: as near as the rules let them, the lowering widens them
to the room that the pictures need, from the top 100, 1130, 100, 100, 230
and 100 nm on gf180mcuD (160, 880, 160, 160, 230 and 160 nm before the
first via1s of the matched devices were enclosed by 0.12 µm, !317, and the
taps' rails on their nets 0.50 µm tall) and 105, 955, 65, 65, 370 and
65 nm on sky130A (it stated 1450, 2060, 840, 1450, 840 and 840 nm, and
1060, 1520, 600, 1060, 600 and 600 nm, before), and the authored
construction derives its own, its cell 14.81 × 14.96 µm on gf180mcuD, and
65, 930, 65, 65, 370 and 65 nm on sky130A:

```text
tap vdd
M11 M9 | M10 M11      # the latch's tail at the row's ends, sharing tail2's diffusion with the PMOS latch
M7 M5 | M6 M8         # NMOS latch and switches, sharing the outputs' drains
tap vss
M1 M0 | M0 M2         # the input pair, a plain mirrored pair, its tail between its halves
M3 | M4               # precharge
tap vdd
```

The input pair is a plain mirrored pair, each device's fingers on its side
of the axis (see [Plain pair or quad](#plain-pair-or-quad)), its tail M0
between its halves. The rows engine's layout chose that order: with the
pair in the middle, each input's column ran up through the latch stage
beside an output's, and by the time the outputs differed by half the
supply the inputs had moved 232 rather than 111 µV on gf180mcuD. Here the
inputs leave the pair's gates on `m2` tracks below the input row, which
never reach the latch stage, and `clk`'s strap stands on the axis between
M0's halves, away from the inputs' gates. The latch's tail M11 is at the
ends of the PMOS latch's row, so that it shares `tail2`'s diffusion with
the latch's sources. The input stage is upside down below the ground's tap
row, so that `fn` and `fp` reach the switches across one tap row.

Three pictures in `double_tail_layout.py` route the rows: `LATCH` and
`INPUT`, the two stages, stacked so that their columns line up, and
`FEEDBACK`, the outputs' `m4` crossing, drawn over the latch's lines `high`
and `low`. `bazel run :double_tail_picture_explain` shows what each of
their elements expands to:

* `vdd` reaches the rows through its tap rows' rails and two `m3` trunks, V
  and W, at the cell's sides, mirror images; `vss` through the rail of the
  tap row between the stages, the two stages' straps that meet it at one x
  joined at one point.
* `fn` and `fp` each rise on an `m3` trunk, F and G, from the precharge
  switches' drains through the input pair's to the switches' gates, each
  row's contacts collected on `m2`.
* Each output's drains, in the NMOS and the PMOS latch's rows, are
  collected on `m2` and fed out to an `m3` trunk, O and Q, outside F and G.
  The latch's gates of each output rise on an `m3` spine, N and P, from the
  NMOS latch's gate to the PMOS latch's, and the outputs cross on `m4`
  (see [The picture's crossing](#the-pictures-crossing)).
* `clkb` rises from M11's gates on `m3` columns, K and L, to a bar over
  the PMOS row; `clk` joins M0's gate to the precharge switches' on `m1`,
  on the axis.
* Each input leaves its gate on an `m2` track below the input row,
  outwards.

The pins are `inp`'s and `inn`'s tracks, on `m2`; `clk`'s wire and a `vss`
strap, on `m1`; and on `m3` the `clkb` bar, W for `vdd`, and O and Q for
the outputs. No port declares an edge. The cell is 15.45 × 16.13 µm
(249.2 µm²) on gf180mcuD and 10.76 × 15.59 µm (167.8 µm²) on sky130A.
It passes DRC and LVS on both, the symmetry test, which compares 131
(gf180mcuD) and 143 (sky130A) parasitics with their mirror images', and
the matching test with the shortfalls that [Matching](#matching) lists.

Before and after layout, the worst over each test's conditions:

| | gf180mcuD | post-layout | sky130A | post-layout | Limit |
|---|---|---|---|---|---|
| Correct decisions (±5 mV) | all | all | all | all | all |
| Correct decisions, `clkb` half an edge late | all | all | all | all | all |
| Decision time | 501 ps | 599 ps | 366 ps | 471.6 ps | 1.5 ns, 500 ps |
| Kickback until the latch commits | 190 µV | 169 µV | 421 µV | 409 µV | 1 mV |
| Residual at the next decision | 2.9 µV | 2.0 µV | 5.4 µV | 77 µV | 1 mV |
| Outputs at the end of the reset | 0.16 mV | 0.18 mV | 0.72 mV | 1.11 mV | 5 % of the supply |
| `fn`, `fp` at the end of the reset | 2.967 V | 2.967 V | 1.612 V | 1.589 V | 95 % of the supply |
| Offset without mismatch | -0.03 mV | 0.73 mV | 0.08 mV | 0.09 mV | ±1 mV |
| 3-sigma offset (176 samples; its 95 % bound) | 18.7 mV (20.5) | 19.9 mV (21.8) | 22.2 mV (24.3) | 23.6 mV (25.9) | 30 mV |
| Mean offset (magnitude; its 95 % bound) | 0.05 mV (0.83) | 0.36 mV (1.18) | 0.04 mV (0.96) | 0.04 mV (1.02) | 5 mV |
| Offset per threshold gradient | 6.94 µm | 6.93 µm | 3.98 µm | 4.02 µm | 300 µm |
| Offset per current-factor gradient | 8.49 µV per %/mm | 9.80 µV per %/mm | 0.96 µV per %/mm | 0.92 µV per %/mm | 3 mV per %/mm |
| Energy per decision | 2.48 pJ | 2.80 pJ | 1.042 pJ | 1.151 pJ | 3.69 pJ, 1.2625 pJ |
| Weighted input coupling | 0 | 0.0251 fC | 0 | 0.0162 fC | 0.077 fC, 0.118 fC |
| Width | 14.41 µm | | 9.16 µm | | 57.58 µm, 37.575 µm |
| Area | 214.0 µm² | | 138.6 µm² | | 339 µm², 279 µm² |

(The reset levels are at 0.9 of the supply, the worst.) The tightest
margins are sky130A's after layout: its precharge, 3.3 % inside, then its
decision time, 28.4 ps (5.7 %) inside its 500 ps limit, both at ss,
-40 °C, 0.9 of the supply and a common mode of 0.8 of it (at half of it,
470.5 ps), and its energy, 8.8 %. Layout adds 29 % to sky130A's worst
decision and 19 % to gf180mcuD's, from the wiring: the extraction puts
4.3 fF on each output's nodes on gf180mcuD and 4.4 fF on sky130A, against
its 5 fF load, and 3.3 and 3.8 fF on `fn`'s and `fp`'s. With the gaps
that the layout stated before they were `auto`, before step 8c's metal
around the matched contacts, in a cell 5.40 and 3.82 µm taller, it
decided in 586.7 and 473.0 ps, and the 3-sigma
offsets of 30 of ngspice's samples, drawn in the netlist's order, were
19.0 and 26.3 mV. The offsets before and after layout are of the same
samples, each device's values dealt by its identity
(ic/ledare/sim/mismatch.py), so layout adds what its wiring does: 6 %
on each PDK. The
[qualification](qualification/README.md) gives the authored
construction's results beside these.

### The picture's crossing

`FEEDBACK` crosses the outputs on two `m4` lines over the latch's `high`
and `low`, where the latch's gates' spines N and P lift to `m3`: `outp`
runs from its trunk O to P on `low`, and `outn` from Q to N on `high`.
Each output also runs on the other line, from its trunk to a turn, T or
U, that joins its two lines, and on past the turn to an end at nothing
(`◦`). The crossing's half turn about the middle of the two lines,
`half_turn(outp="outn", O="Q", N="P", within=("high", "low"))`, makes the
two ends each other's images, so that the lowering draws them towards
the axis until the other output's via on N or P stops them. So each
output has `m4` on both lines, out to a spacing from the other's via,
and the turns are mirror images, both tees:

```text
               O                       T     N                     P     U                       Q
high           •┅┅┅┅┅┅┅┅┅┅┅┅┅┅┅┅┅┅┅┅┅┅┅┳┅◦   •┅┅┅┅┅┅┅┅┅┅┅┅┅┅┅┅┅┅┅┅┅┅┅┅┅┅┅┳┅┅┅┅┅┅┅┅┅┅┅┅┅┅┅┅┅┅┅┅┅┅┅•
               ║                       ┇                                 ┇                       ║
low            •┅┅┅┅┅┅┅┅┅┅┅┅┅┅┅┅┅┅┅┅┅┅┅┻┅┅┅┅┅┅┅┅┅┅┅┅┅┅┅┅┅┅┅┅┅┅┅┅┅┅┅•   ◦┅┻┅┅┅┅┅┅┅┅┅┅┅┅┅┅┅┅┅┅┅┅┅┅┅•
```

The ends balance the outputs' coupling to the clock. `clkb`'s risers K
and L stand between the trunks and the spines; on sky130A their vias are
0.2 µm above `high`'s `m4` and 0.9 µm above `low`'s. The authored
construction keeps its turns between the risers and the spines (its
`turn_clock_lane` orders), so that each output's `m4` passes under its
own side's riser on both lines. The picture can't state that order,
between a turn and a riser that share no line, and without the ends the
lowering drew the turns beside the trunks, where the runs to them are
shortest: `outn`'s `m4` still passed under L on `high`, from N to Q, but
`outp`'s passed under K only on `low`, and on sky130A `clkb` coupled
0.249 fF to `outn` and 0.236 fF to `outp`, 0.0007 fF past the symmetry
test's tolerance (0.01 fF and 1 %). With the ends, each output's `m4`
passes under its own riser on both lines again, and the two couple
0.2527 and 0.2521 fF (the authored construction: 0.2511 and 0.2497 fF).
These figures, and those of the next paragraph but its last two
sentences, are from sky130A's switches in one finger, at the gaps that
the layout stated before they were `auto`; with two, `clkb` coupled
0.2621 and 0.2615 fF there, and the outputs 0.710 fF, and at the gaps
that the layout derives, 0.3461 and 0.3413 fF, and 0.689 fF, as the
rows stand nearer the crossing.

On sky130A the ends cost 0.5 ps of the worst decision (495.4 rather than
494.9 ps), as each output's `m4` runs nearer the other's: the outputs
couple 0.725 rather than 0.677 fF, as in the authored construction
(0.727 fF, 494.8 ps). On gf180mcuD they take the offset without mismatch
from 0.78 to 0.58 mV. The crossing's other asymmetry is its vias on N and
P, which stack `m4` on N's on `high` and on P's on `low`; no capacitance
that the symmetry test compares differs from its image's by more than
0.65 of its tolerance on gf180mcuD (the outputs' to `tail2`) and 0.67 on
sky130A (to `vss`), where the gaps stated before had them 0.71 (to
`vdd`) and 0.76. The direct crossing, each output on one line only,
failed the symmetry test on sky130A and the offset without mismatch on
gf180mcuD (1.186 mV against 1 mV). On sky130A the switches' second finger
took a quarter of that margin: the outputs' capacitances to ground
differed by 19.0 aF, against 14.9 aF (0.58 of the tolerance) with one,
for a reason not established (see below), at the gaps stated before;
at the gaps that the layout derives, by 16.3 aF (0.67).

### The authored construction

`route_authored`, in `double_tail_authored_layout.py`, which the layout
draws where the parameters choose it (`routing: AUTHORED`), routes the
same rows, at the gaps that its own routing needs (above), with the
authored routing API (`ic.ledare.layout.routing`:
`Design`, collectors, accesses, reflected groups and orders). The pictures
were drawn from it, and draw the same construction, but for the crossing's
turns and ends (above) and where the lowering puts some tracks, tens of
nanometres apart; its cell is 0.4 µm wider on gf180mcuD and the same on
sky130A. It is kept as the API's example of routes that depend on the
parameters, which it chooses in Python from the sizes:

* a supply's landing beside the rail's outer strap where the rail leaves
  room for it, else beyond the rail, on an `m1` extension of the rail;
* the feedback's `m2` branches between the latch's gates where both of
  their minimum areas fit, else from the axis side of both gates;
* a ground joint wherever the two stages' straps meet the rail at one x:
  on the axis at its own sizes, and off it too where the
  input tail's fingers or multiplier double on gf180mcuD;
* reflections about corresponding extreme contacts, so that a collected
  drain may have several contacts.

Only the first is beyond the pictures: a picture can draw either landing,
or another along the rail, but it states one landing for every size, and
the block's lands beside the outer strap, its via drawn at the rail's end
(proposals/routing_pictures.md, gap 17). Of the 42 size variants of each
that Ledare's tests pin (`//ic/framework_tests`, each size field with one
more finger, twice the fingers, each half as wide, or twice the length,
on both PDKs; on sky130A each layout's from its own sizes, below), the
pictures draw 34 and the authored construction 37. The pictures draw the feedback at every
size where the authored construction takes its branches to the axis side,
as their spine may stand over a gate's access, the pads of the vias that
one run joins overlapping, and they draw the ground joints wherever the
authored construction does, as straps at one x join. The four that only
the authored construction draws all fail at `vdd_top`'s landing, for
which the rail leaves no room beyond the PMOS row's outer strap: on both
PDKs where the PMOS latch's or its tail's fingers double (on sky130A,
where either's width changes alone, which the set doesn't vary, they
fail there too). Neither draws four others: an odd number of a tail's
fingers can't be split between its two places. On sky130A the authored
construction doesn't draw the input tail's doubled fingers at its own
sizes, which leave two stages' ground straps without a proven
separation; the pictures draw them at theirs.

The construction's own sizes are the parameter files', but on sky130A
with the switches in one 3 µm finger, as it was qualified as the block's
layout; the variant `double_tail_authored` states them, with `routing:
AUTHORED`, and its whole suite checks the construction there on both
PDKs, but for its spec's Monte Carlo and gradients, which it leaves
unsimulated, which marks it unfinished. On gf180mcuD it routes the
block's rows at the block's sizes, whose offsets the block's own tests
measure; on sky130A its switches are one 3 µm finger, as wide as the
block's two 1.5 µm fingers, at which no test measures its offsets: the
qualification sweep measured its 3-sigma offset after layout at 23.6 mV,
against the block's 22.3 mV, and its threshold-gradient sensitivity at
4.06 µm, against 4.02 µm (qualification/README.md, the table after
layout). It passes its spec's nominal tests after layout, DRC, LVS, the
sign-off checks, the symmetry, matching and electromigration tests, with
the shortfalls of the pictures' rows at those sizes, and its golden pins
what it draws there. At the parameter file's two fingers, which Ledare's
variants check test draws as a size variant, it passes DRC and LVS, and
its outputs' capacitances to ground differ by 23.2 aF, 0.95 of
the symmetry test's tolerance (0.01 fF and 1 % of the larger), which
passes, though too narrowly to make those sizes its own; at the gaps
that the rows stated before they were `auto`, 27.0 aF, 1.07, which
failed. The second finger adds about 4 aF to that difference in both
layouts: from 19.7 aF (0.80 of the tolerance) in the authored
construction, and in the pictures from 13.0 to 16.3 aF (0.53 to 0.67;
22.7, 14.9 and 19.0 aF at the gaps before), so that the authored
construction's stays about 7 aF more. Only the crossing is asymmetric, alike at both
sizes, and the difference follows the NMOS latch row's height, which the
switches' finger width sets, rather than their number of fingers; why
isn't established (the [qualification](qualification/README.md)). As the
construction's value is in the routes above, Ledare's tests run DRC and
LVS on the size variants that take their other sides
(`//ic/framework_tests:double_tail_authored_variants_check_test_<pdk>`):
on gf180mcuD the PMOS latch's and the tail's doubled fingers (the `m1`
extension, with the axis-side branches and without) and the input tail's
doubled multiplier (ground joints off the axis), and on sky130A the PMOS
latch's doubled length (the axis-side branches) and the tail's widths
times 3/2 (the extension), and the switches' two fingers (the block's
sizes). As the block's layout, it passed the unchanged spec after layout
on both PDKs, at its own sizes (the qualification); its variant's suite
reruns the nominal part of it.

### Plain pair or quad

The first layout, the rows engine's, offered the input pair as a
cross-coupled quad, its pairs crossing above the rows, between the quad's
rows or below them. A sweep through layout and the spec compared it with
the plain pair (decisions/blocks.md, "The comparators keep their plain
input pairs"): next to it, the quad decided 11 % later on gf180mcuD, kicked
back 1.7 times as much, took 14 % more energy and was 2.2 times the area,
over the area limit; on sky130A it failed its decisions at more
conditions, didn't precharge `fn` and `fp` at the slow corners at 0.9 of
the supply, decided wrongly at one of them and took more energy than the
limit, in 2.5 times the area. What it buys is microvolts of the
threshold's offset under a gradient, and none of the current factor's: at
the gradients that the specs assume, the plain pair's offset is 2.3 % of
its limit on gf180mcuD and 1.3 % on sky130A (see [Gradients](#gradients)).
The choice would turn only if a spec assumed about 430 mV/mm (gf180mcuD)
or 750 mV/mm (sky130A) of threshold gradient or more, and then only with
the quad's area allowed. The quad went with the rows engine's layout, as
neither of the layouts draws one, and the parameters that chose it,
`input_pair` and `quad_crossings`, went with it.

## Electromigration

The electromigration test (`:double_tail_<pdk>_electromigration`) holds
the layout's wires and cuts to the PDK's limits over the activities that
the spec declares (`@activity`), at every corner and 0.9, 1.0 and 1.1 of
the supply (1.083 on sky130A), at the SAR ADC's chip's temperature (`SAR_ADC`'s
`lifetime`: 125 °C on gf180mcuD, 90 °C on sky130A), as the
StrongARM's: clocked without pause at its use's clock, its inputs on the
DAC's top plates, deciding the smallest input every cycle, of either
sign, at half the supply or at 0.8 of it. Both ends of the input range
are needed: at tt and the nominal supply the supply current is the
larger at 0.8 of the supply on gf180mcuD, 96 against 86 µA, and at half
of it on sky130A, 145 against 119 µA. Each transient runs two periods,
the second measured, periodic within 0.004 % but at ss and 0.9 of the
supply on sky130A, at half of it, within 0.14 % (a scratch probe).

The smallest input's runs steer the latch, but hardly the input stage,
whose sides discharge nearly alike until the latch regenerates. The
inputs are a differential pair (`M1`/`M2`), so the spec says which of its
hooks hold each input above the other (decisions/specs.md, "A block with
a differential pair at its inputs declares its steered states, ..."):
two more activities, a run of a large input of each sign
(`large_positive_at_0_8_of_supply`, `@activity(steered="inp")`, and
`large_negative_at_0_8_of_supply`, `steered="inn"`), the DAC's bottom
plates 0.4 of the supply apart at the top of the input range, 0.6 and
1.0 of it, the most that the supply allows there, where a SAR's residue
is up to half the supply. On gf180mcuD it raises the integrating nodes'
wires, `fp`'s and `fn`'s vias from 0.17 to 0.22 and their `m2` and `m3`
from 0.16 to 0.21, the first tail's `m2` from 0.16 to 0.21 and `vdd`'s
`m1` stub from 0.39 to 0.41; on sky130A no wire at 0.2 of its limit or
more moves. That end bounds the other: at half the supply, half of it
apart, no wire carried more than at 0.8 or in the smallest input's runs
(a measurement with both ends declared).

| Worst, of its limit | gf180mcuD, 125 °C | sky130A, 90 °C |
|---|---|---|
| The block | 0.42: `vss`'s `m1` strap, 0.23 µm, 0.282 mA/µm on average, at sf and 1.1 of the supply, deciding negative at half of it | 0.57: `vdd`'s `m2` track, 0.14 µm, 3.45 mA/µm RMS, at sf and 1.083, negative at half the supply, low resistances; 0.56 `vss`'s `m1` strap, 3.42 mA/µm RMS |
| Next | 0.41: an `m1` stub, 0.23 µm, where it meets `vdd`'s rail, 0.274 mA/µm, at ff, a large input negative at 0.8 of the supply (0.39 with the smallest input alone); 0.37 `vdd`'s `via1` and `via2`, 0.066 mA | 0.39: the outputs' single `via1`s, 0.112 mA in one direction; 0.34 their `m2`, 2.05 mA/µm RMS |

So the layout passes, and lists no electromigration shortfall in
`known_violations`; its supplies' least-width wires on sky130A are the
nearest their limits, which a `width` on `vdd` and `vss` would widen. On
sky130A its contacts carry at most 0.10 of `licon`'s figure at 90 °C,
0.28 mA, Ledare's rough estimate of it, GF180MCU's COMP contact's at
110 °C. The test's pool simulates 90 transients a PDK, 12.8 s of CPU each
on sky130A before !253 and 0.44 s on gf180mcuD. The test solves every time
of the six activities' periods: 32 s on gf180mcuD and 45 s on sky130A at a
load of 7 to 14, 37 and 50 s at a suite's load near 40, so its size is
medium (BUILD.bazel).

Over the same activities, the voltage test finds 33 items beyond their
figures on gf180mcuD. 26 are beyond them at 1.1 of the supply alone, the
worst M9's gate to source and M10's drain to source, 3.90 V, 1.074 of
3.63 V. The other 7 are PMOS junctions forward-biased past 0.1 V, Ledare's
rough estimate of a core PMOS's forward bias, which GF180MCU gives no
figure of (SKY130's range), at 3.3 V too: the worst, M9's and M10's
sources and M11's drain, by 0.29 V, 2.92 of it, and at 3.3 V by 0.274 V,
2.74, M9's and M10's drains by 0.242 V and M3's and M4's by 0.204 V there
(a probe of the check's code at the pool's conditions below 3.5 V, in
!341's review). On sky130A it finds 37, the worst M9's, M10's and M11's
junctions forward-biased 0.33 V, 3.28 of SKY130's 0.1 V, and M7's and
M8's gate to source 2.25 V, 1.153 of 1.95 V. `known_violations` lists
the five nodes that put them there on each PDK, each with a bound for each
cause of its items, a forward bias or an overshoot (`_EXCURSIONS` in
BUILD.bazel), two pairs of mirror images and the latch's tail: the latch's
outputs `outp` and `outn`, kicked to 3.89 V and to −0.08 V, 2.25 V and
−0.06 V, which put 7 items each over their figures on gf180mcuD and 8 each
on sky130A, and on each 4 more, the latch's gates to their drains,
between the two, as far in the mirror-image activities that kick one or
the other, which either covers (decisions/verification.md, "A finding
keeps every node that may put it where it is worst, ..."); its tail
`tail2`, 7 on each, to 3.92 V and 2.28 V; and the input stage's outputs
`fn` and `fp`, 4 each and 5 each, to 3.86 V and −0.03 V, 2.09 V and
−0.04 V. They depend on the activities' ideal
clock edges, 2 % of a period, as no use states what drives `clk` and
`clkb`, and a gate's edge adds items: driven by the buffer, the clocks
give 38 and 45 (a probe; proposals/done/signoff.md, step 7), so the listing is
no bound.

## Matching

The schematic's matched groups (`intents=` in `double_tail.py`; see
"Matching helpers and overrides" in
[intents.md](../../ledare/docs/intents.md#matching-helpers-and-overrides)
and "Blocks declare their groups at the levels their targets ask for" in
[decisions/blocks.md](../../ledare/docs/decisions/blocks.md)):

* the input pair M1 and M2, precise, as a comparator's input pair is:
  its mismatch reaches the offset undivided;
* the switches M5 and M6, the NMOS latch M7 and M8 and the PMOS latch M9
  and M10, moderate: their mismatch reaches it divided by the input
  stage's gain, and is still a fair part of it: the switches' sets much
  of it, and it grows with the latch (see the parameter files);
* the precharge switches M3 and M4, minimal: they are off while the
  comparator decides, and only bring `fn` and `fp` back to the supply in
  between.

What the layout meets (`:double_tail_<pdk>_matching`, gf180mcuD /
sky130A; the rules each group falls short of are those that
`known_violations` in `BUILD.bazel` lists, alike for the pictures and the
authored construction, which place the same rows, each at its own gaps):

| Group | Level | Meets | Falls short of |
|---|---|---|---|
| M1, M2 | precise | minimal | interdigitation and common centroid (centroids 6.96 / 3.92 µm apart, 0.69 / 0.75 of the group's extent), dummies, compactness; non-minimum size, on gf180mcuD by MP.9 (L 0.5 µm, 1.79 times its least) and on sky130A by Ledare's rough estimate of it (L 0.15 µm, its least) |
| M5, M6 | moderate | minimal | interdigitation; dummies on sky130A; non-minimum size on gf180mcuD (L 0.28 µm, its least) and on sky130A by Ledare's rough estimate (L 0.15 µm, its least) |
| M7, M8 | moderate | minimal | current direction, interdigitation, dummies; non-minimum size on gf180mcuD (L 0.28 µm) and on sky130A by Ledare's rough estimate (L 0.15 µm) |
| M9, M10 | moderate | minimal | interdigitation; non-minimum size on gf180mcuD (L 0.28 µm) and on sky130A by Ledare's rough estimate (L 0.15 µm) |
| M3, M4 | minimal | minimal | |

The pair is a plain mirrored pair (see [Plain pair or quad](#plain-pair-or-quad)).
Its tail M0 is between its halves (see [The layout drawn](#the-layout-drawn)),
and compactness counts M0's fingers in the pair's array (its gaps, 3.4 /
2.48 µm, are within the 5 µm allowed). Each half's run of diffusion ends at the row's end and beside
M0, whose narrower fingers share none of it (the rows share diffusion only
between fingers of one width), so dummies at the row's ends
(`row(..., dummies=1)`, step 6 of
[proposals/done/matching.md](../../ledare/docs/proposals/done/matching.md)) would
leave the inner ends. The layout doesn't choose them: on the rows engine's
layout, with a dummy at each end of every row, the NMOS latch met the
dummies rule on gf180mcuD, but its row ends on the outputs, which its
dummies would load, their gates routed to `vss`, and the cell was 32 %
larger on gf180mcuD (19 % on sky130A). No other net's metal runs over the
pair's gates.

The switches and the latches are each side's on its own side of the
axis. A single finger each side (the NMOS latch) faces the other way from
its mirror image, and can't be interdigitated: a process asymmetry
between a transistor's source and drain sides, such as an angled
implant's shadow, would shift the two sides' currents in opposite
directions, which is offset, and nothing simulates it. On sky130A the
switches' 1.5 µm fingers share no diffusion with the NMOS latch's 1 µm
ones beside them, so both end their runs there. Two fingers each (the
PMOS latch and the switches), interdigitated in their mirrored row,
would have one a place, whose mirrored halves face opposite ways, and
fall short of the current direction instead.

After layout, the symmetry test (`:double_tail_<pdk>_symmetry`) would
compare the members of the input pair, the switches and the latches by
the same drops, at the typical DC state that the spec declares; but a
clocked comparator has none, so its spec refuses DC states and the drops
go unchecked, which the target's `unchecked` names (`drops`). The
symmetry test's pairs
still compare the members' resistances as mirror images, and find every
parasitic alike;
the input pair's same coupling is theirs too.

### Gradients

What a quad is drawn for, a gradient across the die that changes the
pair's halves alike, the spec's gradient test measures (see Spec): the
offset per unit of a linear gradient of threshold and of current factor,
each polarity's own, worst over the direction, at tt, 27 °C, the nominal
supply and a common mode of 0.6 of it, as the offset test's, each finger
shifted by its place in the cell (see "Gradients across the die" in
[writing_a_block.md](../../ledare/docs/writing_a_block.md#gradients-across-the-die)).
Monte Carlo mismatch doesn't depend on where a finger is, and the step
search of the offset tests is good to its step, where a gradient moves
the offset by microvolts. So the bench finds the offset from where the
regeneration starts (`regeneration_offset`), as the StrongARM's does:
three cycles, after one at their middle that starts from the initial
operating point, where the DAC's top plates are at the sources; the
outputs' difference in each at the time when the first of them to do so
reaches a twentieth of the supply; and where a line through them,
against the inputs' difference at clk's rising edge, crosses zero. The
cycles' sources are first 10 mV apart about zero, which finds an offset
within about 10 mV of it, past the 1 mV that the systematic-offset test
allows and the 3 mV that a gradient at the limit adds; then a millivolt
apart about what they found, and again until the offset is within 50 µV
of their middle. Further than that from zero, the gradient test is an
error rather than a figure. Under ±10 mV/mm of threshold gradient and
±1 %/mm of current factor, each polarity's along x, it moves as the
inputs' difference at which the decisions change does, which a scratch
probe found by bisection to 0.03 µV: the threshold's NMOS figure within
0.2 % on gf180mcuD and 0.3 % on sky130A, the PMOS's within 0.005 µm,
and the current factor's within 0.08 µV per %/mm; with a source of
±5 mV at an input's gate, it is that source's within 0.01 µV. The
cycles 10 mV apart alone were 0.13 µm and 0.61 µV per %/mm off on
gf180mcuD. `double_tail_bench_test` checks on the schematic that without
mismatch it is within 0.1 µV of zero; that with that source it is the
source's within 0.2 µV; and that under those gradients, and with that
source, the decisions change within a microvolt of it, in one transient
more a condition, which bounds a threshold figure's error by 0.1 µm and
a current factor's by 1 µV per %/mm, so that the bisection's agreement,
not the test, resolves the current factor's figures on sky130A, of 0.8
to 1.1 µV per %/mm; and that the NMOS's threshold gradient moves it by
20 µV or more either way, so that the test can't pass with nothing
shifted. It is no Monte Carlo sample's offset: the latches' own mismatch
acts later than it reads, and the decisions of four samples changed 5
to 124 µV from it.

The plain pair as the pictures draw it takes 6.94 / 6.93 µm (gf180mcuD)
and 3.98 / 4.02 µm (sky130A) of threshold, before / after layout, and
8.49 / 9.74 and 0.96 / 0.92 µV per %/mm of current factor. Of the plain
pair and the quad as the rows engine's layout drew them (since removed),
and on sky130A at the sizes then, each polarity's part along x, before /
after layout; along y every part was under 0.002 µm and 0.015 µV per
%/mm:

| Input pair | PDK | Threshold: NMOS | PMOS | Worst (µm) | Current factor: NMOS | PMOS | Worst (µV per %/mm) |
|---|---|---|---|---|---|---|---|
| Plain | gf180mcuD | -6.40 / -6.29 | -0.54 / -0.63 | 6.94 / 6.92 | -3.75 / -4.11 | -4.74 / -5.53 | 8.49 / 9.64 |
| Quad, crossing below it | gf180mcuD | +0.56 / +0.68 | -0.54 / -0.66 | 1.09 / 1.34 | +5.81 / +5.70 | -4.74 / -5.99 | 10.55 / 11.69 |
| Quad, crossing between its rows | gf180mcuD | +0.56 / +0.67 | -0.54 / -0.65 | 1.09 / 1.33 | +5.81 / +5.63 | -4.74 / -5.89 | 10.55 / 11.52 |
| Quad, crossing above the rows | gf180mcuD | +0.56 / +0.75 | -0.54 / -0.70 | 1.09 / 1.45 | +5.81 / +6.06 | -4.74 / -6.31 | 10.55 / 12.37 |
| Plain | sky130A | -3.86 / -3.83 | -0.11 / -0.16 | 3.97 / 4.00 | -0.61 / -0.38 | -0.47 / -0.64 | 1.08 / 1.02 |
| Quad, crossing below it | sky130A | +0.063 / +0.084 | -0.110 / -0.154 | 0.173 / 0.238 | +0.35 / +0.34 | -0.47 / -0.61 | 0.82 / 0.94 |
| Quad, crossing between its rows | sky130A | +0.063 / +0.083 | -0.110 / -0.151 | 0.173 / 0.234 | +0.35 / +0.33 | -0.47 / -0.60 | 0.82 / 0.93 |
| Quad, crossing above the rows | sky130A | +0.063 / +0.093 | -0.110 / -0.166 | 0.173 / 0.259 | +0.35 / +0.36 | -0.47 / -0.65 | 0.82 / 1.00 |

* The pair's part of the threshold's figure is its centroids' distance,
  6.96 µm (gf180mcuD) and 3.92 µm (sky130A); the quad cancels it, and
  leaves the NMOS latch's and the switches', each device on its own side
  of the axis, and the PMOS latch's and the precharge switches'. After
  layout the wiring adds a fifth to a half to what the quad leaves.
* For the current factor, the quad buys little or nothing: the
  switches' and the NMOS latch's parts, of the other sign from the
  pair's, are 0.6 (gf180mcuD) and 0.4 (sky130A) of it, and under one
  NMOS gradient the plain pair's part cancels some of theirs, which the
  quad leaves whole. On gf180mcuD the quad's worst is 11.5 to 12.4
  against 9.64 µV per %/mm after layout; on sky130A 0.93 to 1.00 against
  1.02. That is as the netlist models a gradient of current factor, by
  each finger's multiplier, which scales the finger's charges with its
  current, as a gradient of width or of the oxide's capacitance would;
  a clocked comparator's offset depends on its nodes' charges too, which
  a gradient of mobility alone would leave as they are, so for one the
  latches' and the switches' parts could weigh otherwise, which these
  figures don't show.
* Against the limits, 300 µm and 3 mV per %/mm, the plain pair takes
  2.3 % (gf180mcuD) and 1.3 % (sky130A) of the threshold's and 0.32 %
  and 0.03 % of the current factor's. At 10 mV/mm its offset is 69 µV on
  gf180mcuD and 40 µV on sky130A, against 3-sigma random offsets after
  layout of 19.8 and 23.6 mV.
* The test takes thirty-two transients of four cycles, two a
  condition: 1 to 5 s on gf180mcuD, and 80 to 95 s on sky130A before
  and after layout with three at once, 116 to 128 s with two.

## Sign-off

What a foundry's sign-off asks of the block, a line per check on each PDK,
with what checked it and what came of it, is in its generated [sign-off
table](signoff/double_tail.md), and the authored construction's in
[double_tail_authored](signoff/double_tail_authored.md) ([Sign-off
tables](../../ledare/docs/writing_a_block.md#sign-off-tables)).
