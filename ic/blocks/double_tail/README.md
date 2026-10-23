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
* `double_tail_layout.py`: the authored plain-pair default, with the explicit
  quad choice and `automatic_double_tail_layout` retained for comparisons.
* `double_tail_authored_layout.py`: the complete public native-row/routing
  construction, with paired supplies and outer-output tracks, retained comparison
  constructions and an [inspection/qualification workflow](qualification/README.md).
* `double_tail_picture.py`: the authored construction's routing drawn as
  three [routing pictures](../../ledare/docs/proposals/routing_pictures.md), a
  prototype, in its balanced and direct feedback alternatives. Its orders
  separate their items only on the layers where they face, so on GF180MCU
  its cell is 0.4 µm narrower than the authored one (293.8 rather than
  301.7 µm²); on SKY130 some tracks land tens of nanometres from the
  authored ones. DRC and LVS pass on both PDKs.
* `double_tail_spec.py`: the requirements (see below).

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
gf180mcuD) at every condition of the decision test. After layout, the
margin is small. It is smallest at -40 °C and a common mode of 0.8 of the
supply, where `fn` and `fp` fall fastest against the latch, and there at
fs and 0.9 of the supply, where the latch's PMOS are slow. On gf180mcuD,
decisions are right with `clkb` up to 70 ps late; at 80 ps they are wrong
at fs, -40 °C, 0.9 of the supply and a common mode of 0.8, and with
`clkb` a whole edge (100 ps) late, at 11 of the 60 conditions, all at
-40 °C and a common mode of 0.8 (at 3 in the schematic). On sky130A,
they are right with `clkb` 20 ps late at every condition, and up to 34 ps
late at -40 °C and a common mode of 0.8; at 36 ps, at fs, -40 °C and 0.9
of the supply there, the test's two decisions of -5 mV aren't made within
the evaluation phase, and with `clkb` a whole edge (40 ps) late,
decisions fail there and nowhere else of the 60 conditions (in the
schematic, nowhere, though a decision there takes 724 ps, against at most
440 ps with `clkb` on time). A late `clkb` also delays the decisions,
where the margin is smallest by more than it is late: after layout, with
`clkb` half an edge late, by up to 72 ps on gf180mcuD and 47 ps on
sky130A (at fs, -40 °C, 0.9 of the supply and a common mode of 0.8, from
768 to 815 ps). An inverter inside the block would make `clkb` late by
its own delay at every corner, more than half an edge; outside it, the
clock generator can make both phases from one edge, and has to keep them
within half an edge of each other.

## Authored routing default

The plain input pair now uses public `Layout.place_rows` and authored M1–M4
routing on both PDKs. Supply trunks and outer-output tracks are paired; the two
feedback heights remain explicit. On SKY130, a 7 um PMOS latch and 28 um tail
replace 4/16 um to meet the original timing limit. Both PDKs pass the complete
pre/post-layout spec, including 30-sample Monte Carlo, gradients and delayed
`clkb`, DRC/LVS and extracted parasitic checks. The former SKY130 known failure
is removed. The explicit cross-coupled input quad keeps the automatic layout;
its historical electrical comparisons do not qualify it at the new SKY130 sizes.

| Current default | GF180 | SKY130 |
|---|---:|---:|
| Width x height (um) | 15.36 x 19.64 | 9.75 x 20.45 |
| Area (um²) | 301.67 | 199.39 |
| Worst post-layout decision (ps) | 587 | 496 |
| Worst supply/clock energy (pJ) | 2.778 | 1.216 |
| Post-layout offset, 3 sigma (mV) | 19.3 | 26.1 |
| Post-layout mean magnitude (mV) | 2.44 | 1.19 |
| Geometric matching shortfalls | 9 | 11 |
| Parasitic mismatches | 0 | 0 |

The [qualification](qualification/README.md) gives the unchanged-size routing
comparison, SKY130 sizing sweep, remaining matching shortfalls, port-layer
interface and reproducible inspection commands. The automatic-layout studies
below retain their original sizes and measurements; their historical timing
failure and M3 pin columns describe `automatic_double_tail_layout` at those
sizes, rather than the current default.

## Spec

The numerical motivation below retains the automatic baseline where the limits
were set; current measurements are in the qualification above.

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
* The 3-sigma offset from mismatch, over 30 Monte Carlo samples at the
  nominal condition and a common mode of 0.6 of the supply, is at most
  30 mV, and their mean at most 5 mV, the StrongARM's limits. The
  StrongARM's spec measured its offset at 0.6 of the supply too when these
  sizes were chosen, and now measures it at half the supply, where a DAC's
  top plates hold the inputs (see "Compared with the StrongARM" for both
  comparators there). The spec doesn't check it at other conditions,
  though the input stage's gain, which divides the switches' mismatch,
  changes with them. At 0.9 of the supply after layout (scratch code,
  30 samples each), it is 27.0 mV at tt and 26.9 mV at ss on sky130A, and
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
  sky130A; 2.95 pJ at ff, 125 °C and 1.1 of the supply on gf180mcuD): as
  for the StrongARM, the converter has a clock but no power budget. A
  larger latch, which decides sooner (see "Results"), pays for its charge.
  And a decision takes more than the C V² of the output's 5 fF load,
  which it pulls up from ground: a floor that checks the measurement.
* The cell is no wider than the capacitor array's column, 37.575 µm on
  sky130A and 57.58 µm on gf180mcuD (`ic/blocks/cdac/sar_adc.py`, which
  the array's spec holds the array to at least), as it stands where the
  StrongARM does, on the array's top edge; and its area is at most a
  quarter more than it was when the limit was set, 223 µm² and 271 µm².

## Coupling regression

`Sensitive` in the schematic's `intents=` names `inp`, `inn`, `fn`, `fp`,
`outp` and `outn`; the integrating nodes and outputs are also `Aggressor`.
The clock ports supply aggressor defaults. `test_coupling` queries the wiring
capacitance from each aggressor to an input less that to its mirror image.

For `inp`, `fn` and `fp` contribute +0.30245 and −0.30245 fF on GF180MCU
(+0.30171 and −0.30171 fF on SKY130); `outp` and `outn` contribute +0.01425
and −0.01397 fF (+0.00481 and −0.00478 fF). Both clocks contribute zero.
`inn` has the opposite signs. These are extracted wiring capacitances.

The spec weights each output by half of a 0.1 VDD differential swing before
the latch commits, each integrating node by half of 45 mV, and clocks by VDD.
The sum of absolute contributions is 0.0182666 fC on GF180MCU and 0.0144401 fC
on SKY130 at nominal supply. The fixed limits remain 0.077 and 0.118 fC, a
quarter above the original automatic baseline's 0.0612474 and 0.0940644 fC,
rounded outwards. These weights and ceilings retain the coupling spike's
regression comparison, not an application charge budget or a claim that coupling
alone predicts kickback. The behavioral kickback and offset checks remain.
Before layout the wiring query is zero; these declarations change no routing.
`double_tail_sky130A_coupling_test` runs this check on the verified extraction
under `bazel test //...`, alongside the now-passing full SKY130 post-layout spec.

## Compared with the StrongARM

The same bench (inputs on the DAC's capacitance, ±5 mV in turn, 5 fF on
each output) on both comparators' extracted netlists, at tt and 27 °C, as
the supply is lowered (scratch code, not a test; the spec's conditions
are in the results below). Decision times after layout at common modes of
0.5 / 0.8 of the supply; "none" where some decision isn't made, or made
wrongly, within the evaluation phase:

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
  more transistors (12 rather than 11), and as the rows draw it, its
  layout is larger: 12.3 × 21.9 µm against 13.5 × 19.1 µm on gf180mcuD
  (5 % more area), and 10.8 × 20.7 µm against 9.9 × 15.7 µm on sky130A
  (44 % more; the StrongARM's pins took 18 % off its cell there, !49).
  The rows' area is mostly routing; both comparators' pictures have four
  rows of transistors, the double tail's between three tap rows rather
  than two.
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

The plain pair explicitly retains its characterized column-placement order
and input-channel track order with `with_columns` and `with_tracks`. This
preserves the nominal layouts and the measurements below when the framework's
sensitive/unclassified/aggressor default priority changes. The quad continues
to use default completion. Both paths use the same validation, drawing rules
and circuit limits.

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

### What the rows drew of it

The rows couldn't say three things of it when it was drawn: dummies, where
nets cross the axis, and where pins are. A plan now says where a pair
crosses, which the parameters offer (see "The quad, crossing next to it"),
and how far a port's pins reach toward an edge that the schematic declares
(this block's declares none yet); and a row's dummies at its ends
(`row(..., dummies=1)`), which the layout doesn't choose (Matching,
below). Without the dummies, it lays out on both PDKs and passes DRC,
LVS and the symmetry test (scratch picture `p1`, below), but the rows
crossed every pair of nets above the top row, the latch's tail, and gave
every port a column over the whole height of the cell, its pin:

* The quad's inputs and drains (`inp`/`inn`, `fn`/`fp`) cross the axis
  above the latch, eight of the twelve tracks of crossings there, so the
  columns of their other sides run from the quad up through the latch
  stage, beside its outputs and `clkb`.
* Each pair crosses on four tracks, both nets on all four, side by side:
  `fn` and `fp` get 3.7 fF between them, and `inp` and `inn` 2.4 fF.
* The outputs' pins run down through the input stage, beside the inputs'
  columns, and the inputs' pins up through the latch; `clk`'s pin, on the
  axis, runs through the latch stage, and `clkb`'s, a pair of columns
  either side of the axis, through the input stage beside `fn` and `fp`.

On gf180mcuD, with the sizes of the parameter file, it is 16.2 × 42.0 µm
(680 µm²), against 12.3 × 21.9 µm (271 µm²) for the picture used, and
after layout it decides in 751 ps rather than 628 ps (the schematic:
501 ps). Until its latch commits, it moves its inputs by up to 291 µV
rather than 181 µV (the schematic: 190 µV), and by the time its outputs
differ by half the supply, by 792 µV rather than 111 µV (36 µV). The
layout findings say where each comes from; not all of it is the quad's
(finding 1).

### The picture used

```text
tap vdd
M11 M9 | M10 M11
M7 M5 | M6 M8
tap vss
M1 M0 | M0 M2
M3 | M4
tap vdd
```

The input pair is a plain mirrored pair, each device's four fingers on its
side of the axis. The common-centroid quad was bent away: the rows
couldn't cross its nets in the input stage then, and crossed above the
latch they cost more than the quad gains here. The quad cancels the offset
of a linear gradient across the pair, which with the pair's centroids
6.96 µm apart (gf180mcuD) is the gradient times 6.96 µm: a threshold
gradient of 1 mV/mm, which is large, gives 7 µV, against a random 3-sigma
offset of 20 mV. Against the same picture with a plain pair (`p3`, finding
1), its crossings, as the rows draw them, make the cell 1.9 times as
large, decisions after layout 16 % slower (751 rather than 646 ps), and
the kickback until the latch commits larger (291 rather than 181 µV). They
also put 3.7 fF between `fn` and `fp`, and removing that from `p1`'s
extracted netlist lowers the 3-sigma offset from 18.2 to 16.0 mV over the
same samples (finding 2); the offsets of `p1` and `p3` weren't compared.
What the quad gains, the spec's gradient test now measures (see
Matching, "Gradients"): the plain pair takes 6.9 µm (µV of offset per
mV/mm of threshold gradient) on gf180mcuD, the quad 1.3 to 1.5 µm after
layout, the rest being the latch's and the switches', which are each on
their own side; at the gradients that the specs assume, the plain pair's
offset is 2.3 % of its limit. A larger pair would have its centroids
further apart, and a larger figure against the same 300 µm limit, which the
spec's budget for the offset sets, not the pair: only a spec with a tighter
budget would make the limit smaller (see "Plain pair or quad"). Crossings
in the input stage don't turn it: since then a plan states the channel
where a pair crosses, and the parameters offer the quad crossing next to
it, which decides in 698 rather than 730 ps on gf180mcuD, against 628 ps
for the plain pair, kicks back 308 µV rather than 181 µV, and is 2.2 times
the area (see "The quad, crossing next to it").

The input pair is at the ends of its row, and its tail M0 in the middle.
With the pair in the middle and M0 at the ends (`p9`, with the same
sizes), each input's column ran up through the latch stage beside an
output's: on gf180mcuD, `inp` had 0.56 fF to `outp` and 0.34 fF to
`outn`. With the pair at the ends, the inputs' columns are outside `fn`'s
and `fp`'s, and `inp` has 0.13 and 0.03 fF: by the time the outputs
differ by half the supply, the inputs have moved 111 µV rather than
232 µV. On sky130A, whose pair's row is shorter, the inputs' columns are
the outputs' neighbours in both pictures (finding 10), but each the other
output's: `inp` has 0.24 fF to `outp` and 0.86 fF to `outn` in `p9`, and
0.58 and 0.30 fF in the picture used, so the difference between the two
is about halved, and by half the supply the inputs move 399 µV rather
than 1.36 mV (more than 1 mV at 24 of the 60 conditions in `p9`). Until
the latch commits, which is what the spec limits, the pictures differ
less: 181 rather than 184 µV on gf180mcuD, 436 rather than 620 µV on
sky130A, whose DAC is smaller. The cell is smaller too: 10.8 × 20.7
rather than 12.0 × 21.1 µm on sky130A, 12.3 × 21.9 rather than
12.3 × 22.5 µm on gf180mcuD; decisions after layout take 877 rather than
902 ps on sky130A (over the limit at 6 rather than 7 of the 60
conditions), and 628 rather than 626 ps on gf180mcuD. In exchange, on
gf180mcuD the inputs' columns now run beside `clkb`'s, which moves both
inputs together at the clock's edge (finding 6), and the pair's centroids
are further apart (6.96 rather than 4.08 µm on gf180mcuD).

The latch's tail M11 is at the ends of the PMOS latch's row, so that it
shares `tail2`'s diffusion with the latch's sources: `tail2`, the latch's
current, has 0.8 Ω between M11's drains and the latch's sources on
gf180mcuD, against 13.0 Ω in `p1`, where it went around through columns
at the edges of the cell. `tail1` is one track, in the channel that M0's
drains and the pair's sources face (5.3 Ω, against 12.4 Ω in `p1`): the
rows share diffusion only between fingers of one width, and M0's are
narrower than the pair's.

Only the outputs cross the axis, above the top row, which is the latch's,
so their crossing is next to the transistors that use them. The input
stage is upside down below the ground's tap row, the pair and its tail
first and the precharge switches below them, so that `fn` and `fp` reach
the switches across one tap row.

### The quad, crossing next to it

The parameters offer the input pair as the cross-coupled quad of the
picture wanted (`input_pair: CROSS_COUPLED_QUAD`): in two rows below its
tail M0, `M1 M2 | M1 M2` over `M2 M1 | M2 M1`, with a substrate tap row
below them. They also choose where the quad's two pairs of nets, its
inputs and its drains `fn` and `fp`, cross the axis (`quad_crossings`):
above the rows, above the latch, where the rows engine crosses every
pair (`ABOVE_ROWS`); between the quad's rows (`BETWEEN_QUAD_ROWS`); or
below them, above the tap row (`BELOW_QUAD`), where `crossing("inp")`
and `crossing("fn")` items put them (see "Where a pair crosses" in
[layout.md](../../ledare/docs/layout.md#where-a-pair-crosses)). The
parameter files state the plain pair (`input_pair: PLAIN`), so the layout
is the plain pair's above, and leave `quad_crossings` unset, which a plain
pair doesn't use (see "Plain pair or quad").

Only the crossings between the quad's rows on sky130A need the tap row
below the quad: without it, the quad's lower row is 18.6 µm from the
nearest substrate tap, the row above M0, where SKY130 allows 15 µm.
Crossing above the rows or below the quad, it is 14.9 µm away, and on
gf180mcuD, which allows 20 µm, 15.0 µm, or 19.9 µm crossing between the
quad's rows. Every variant draws the row, 0.5 µm of the cell's height on
sky130A and 0.6 µm on gf180mcuD, so that the three compare alike, and so
that the lower row isn't left at the edge of SKY130's distance.

A sweep compared them with the plain pair, through layout and the spec's
decision and systematic-offset tests: the worst decision and kickback
over the 60 conditions after layout; each net's wiring capacitance,
summed from the extracted netlist (every capacitor on any node of its
resistor network, the mean of the net's and its mirror image's); the
capacitance between `fn` and `fp`, and from `inp` to `outn`, one path of
the outputs' kickback; and the rules of its level that the input pair
falls short of, by the matching test. On gf180mcuD:

| Input pair | Cell | Decision | Kickback | `fn` | `fn` to `fp` | `inp` | `inp` to `outn` | The pair falls short of |
|---|---|---|---|---|---|---|---|---|
| Plain, as drawn | 12.3 × 21.9 µm | 628 ps | 181 µV | 3.30 fF | 0.04 fF | 3.35 fF | 0.03 fF | interdigitation, common centroid (6.96 µm apart), dummies, compactness, no unrelated metal |
| Quad, crossing above the rows | 16.2 × 39.1 µm | 730 ps | 347 µV | 11.23 fF | 3.27 fF | 8.74 fF | 1.38 fF | dummies, no unrelated metal |
| Quad, crossing between its rows | 15.1 × 39.1 µm | 697 ps | 304 µV | 9.55 fF | 2.32 fF | 8.08 fF | 1.08 fF | dummies, compactness (its rows 8.23 µm apart), no unrelated metal |
| Quad, crossing below it | 15.1 × 39.1 µm | 698 ps | 308 µV | 10.05 fF | 2.58 fF | 8.28 fF | 1.10 fF | dummies, no unrelated metal |

Next to the quad, its crossings take 32 ps (4.4 %) off the worst
decision on gf180mcuD, against the crossings above the latch: `fn`'s and
`fp`'s columns, and the inputs', no longer run up through the latch
stage to them, beside the outputs and `clkb`, so `fn` has 1.2 to 1.7 fF
less wiring and each output 1.2 fF less (7.9 rather than 9.2 fF), and
the cell is 1.1 µm narrower. Where next to it matters little to the
decision: scratch layouts with the inputs crossing above the quad and
its drains below it, both above it, or the inputs between its rows and
its drains below it, decided in 697 to 698 ps too; both above it, next
to the tail's straps, the offset without mismatch was 0.34 mV rather
than 0.14 mV. Between the quad's rows, the two crossings' eight tracks,
with the channel's own, put the rows 8.23 µm apart, past the 5 µm that
the matching test's compactness allows a precise pair; below it, as
fast, the rows stay 3.35 µm apart.

The two places that the parameters offer kick back 304 and 308 µV, 39 to
43 µV (11 to 12 %) less than above the rows, but not because they are
next to the quad: the scratch layouts above, also next to it, kicked
back 298 to 359 µV, against 347 µV above the rows. The kickback
follows which columns the inputs' columns and pins end up beside, and
so how each input couples to the two outputs: `inp`'s coupling to
`outn` less its coupling to `outp` is 1.03 fF above the rows, and 0.68
and 0.70 fF between the quad's rows and below them (from the extracted
netlists; the plain pair's is -0.10 fF). The inputs' pins, over the
cell's height, run through the latch stage wherever the inputs cross.

The quad still costs more than its crossings' place: against the plain
pair, it decides 70 ps (11 %) later on gf180mcuD and kicks back 127 µV
(70 %) more, in 2.2 times the area. Its cell has ten rows rather than
seven (the quad's two, its tail's own row, and the tap row below the quad,
0.6 µm of the height, which only the crossings between the quad's rows on
sky130A need) and twelve tracks of crossings rather than four, wherever
they are, 39.1 rather than 21.9 µm tall; `fn` and `fp` run side by side on
all four tracks of their crossing, 2.6 fF between them rather than
0.04 fF, which counts twice for the input stage (finding 2); and the
inputs' pins, over the cell's height as the schematic declares no edge for
them, are at ±0.89 µm, beside the outputs' columns (1.1 fF from `inp` to
`outn`), where the plain pair's are outside `fn`'s and `fp`'s. What the
quad buys, the matching test shows: the pair's centroids coincide, where
the plain pair's are 6.96 µm apart, which a threshold gradient of 1 mV/mm
turns into 7 µV of offset, against a random 3-sigma offset of 18 mV (see
"The picture used"). The spec's gradient test measures it (see Gradients):
at the gradients that the specs assume, the plain pair's offset from them
is a fortieth of its limit or less, and the parameter files state the
plain pair (see "Plain pair or quad").

On sky130A, where the plain pair's decisions after layout are already
too slow at 6 of the 60 conditions (see Results):

| Input pair | Cell | Decisions | Kickback | `fn` | `fn` to `fp` | `inp` | `inp` to `outn` | The pair falls short of |
|---|---|---|---|---|---|---|---|---|
| Plain, as drawn | 10.8 × 20.7 µm | 877 ps, over 500 ps at 6 conditions | 436 µV | 5.39 fF | 0.10 fF | 3.40 fF | 0.30 fF | interdigitation, common centroid (3.92 µm apart), dummies, compactness |
| Quad, crossing above the rows | 17.1 × 35.4 µm | over 500 ps at 17, none at 2; wrong at 2 | 686 µV | 15.18 fF | 4.04 fF | 10.77 fF | 1.44 fF | dummies, no unrelated metal |
| Quad, crossing between its rows | 15.8 × 35.4 µm | over 500 ps at 12, none at 1; wrong at 1 | 649 µV | 13.41 fF | 3.13 fF | 9.80 fF | 1.23 fF | dummies, compactness (its rows 6.71 µm apart), no unrelated metal |
| Quad, crossing below it | 15.8 × 35.4 µm | over 500 ps at 12, none at 2; wrong at 1 | 644 µV | 13.95 fF | 3.42 fF | 10.02 fF | 1.22 fF | dummies, no unrelated metal |

("None" is a decision not made within the evaluation phase.) There the
quad fails more of the spec than the plain pair, wherever its pairs
cross: besides decisions over 500 ps at twice as many conditions or
more, at ss and fs, -40 °C, 0.9 of the supply and a common mode of 0.8,
its `fn` and `fp`, with 13 to 15 fF of wiring rather than 5.4 fF, are
precharged to only 1.39 to 1.45 V in the reset phase (95 % of the
supply, 1.54 V, is the limit), and decisions there are wrong at both
corners crossing above the rows, and at one of them crossing next to
the quad. Next to the quad, its crossings still take 5 to 6 % off the
kickback and decide within 500 ps at 5 more conditions than above the
rows.

### The finished layout

The plan on gf180mcuD (`Layout.describe()`):

```text
    tracks: outn(X) outp(X) | outn(X) outp(X) | outn(X) outp(X) | outn(X) outp(X)
ntap vdd
    tracks: outn(R) outp(L) | tail2
pmos M11x2 M9x2 | mirrored (sources and drains up)
    tracks: clkb | outn(L) outp(R) | fn fp
nmos M7x1 M5x2 | mirrored (sources and drains down)
    tracks: outn(R) outp(L)
ptap vss
    tracks: fn fp | tail1
nmos M1x4 M0x1 | mirrored (sources and drains up)
    tracks: clk inn inp
pmos M3x1 | mirrored (sources and drains down)
    tracks: fn fp
ntap vdd
column clk at x = 0 um
column clkb at x = -4.08, 4.08 um
column fn at x = -2.48 um
column fp at x = 2.48 um
column inn at x = 3.48 um
column inp at x = -3.48 um
column outn(L) at x = -0.89 um
column outn(R) at x = 1.45 um
column outp(L) at x = -1.45 um
column outp(R) at x = 0.89 um
column vdd at x = -5.04, 5.04 um
column vss at x = -5.6, 5.6 um
```

On sky130A:

```text
    tracks: outn(X) outp(X) | outn(X) outp(X) | outn(X) outp(X) | outn(X) outp(X)
ntap vdd
    tracks: outn(R) outp(L) | tail2
pmos M11x4 M9x2 | mirrored (sources and drains up)
    tracks: outn(L) outp(R) | fn fp | clkb
nmos M7x1 M5x1 | mirrored (sources and drains down)
    tracks: outn(R) outp(L)
ptap vss
    tracks: tail1 | fn fp
nmos M1x4 M0x1 | mirrored (sources and drains up)
    tracks: clk inn inp
pmos M3x1 | mirrored (sources and drains down)
    tracks: fn fp
ntap vdd
column clk at x = 0 um
column clkb at x = -3.61, 3.61 um
column fn at x = -2.95 um
column fp at x = 2.95 um
column inn at x = 1.96 um
column inp at x = -1.96 um
column outn(L) at x = -0.675 um
column outn(R) at x = 1.305 um
column outp(L) at x = -1.305 um
column outp(R) at x = 0.675 um
column vdd at x = -4.41, 4.41 um
column vss at x = -5.04, 5.04 um
```

The rows are the same, but the sizes give M11 four fingers a side rather
than two and the switches M5 and M6 one rather than two, two channels'
tracks are in another order (in the latch's gate channel, `clkb`'s track
is next to `fn`'s and `fp`'s rather than to the outputs', and in the
input pair's channel `tail1`'s track is above `fn`'s and `fp`'s rather
than below), and so are the columns: the inputs' are inside `fn`'s and
`fp`'s, next to the outputs' (finding 10).

* **Symmetry.** The symmetry tests pass: on gf180mcuD, 130 capacitances
  and resistances are compared, all within 0.49 of the tolerance; the
  closest are the outputs' resistances from the latch's drains to their
  pins (29.05 against 29.83 Ω), which differ by the `m3` between the
  crossing's tracks, as decisions/rows.md describes. On sky130A, 123 are
  compared, within 0.40, the closest the outputs' capacitances to `vdd`
  (0.420 against 0.414 fF). Without mismatch the offset after layout is
  within one step of the measurement (0.2 mV) of zero. What the test
  doesn't check is a net's coupling to both nets of another pair (finding
  4): `inp` has 0.13 fF to `outp` and 0.03 fF to `outn` on gf180mcuD, and
  0.58 and 0.30 fF on sky130A. As the outputs swing apart, after the latch
  has committed, that moves the inputs apart: by the time the outputs
  differ by half the supply, by 111 µV on gf180mcuD (36 µV in the
  schematic) and 399 µV on sky130A (263 µV).
* **Matching.** The input pair is mirrored, not common-centroid: its
  centroids are 6.96 µm apart on gf180mcuD and 3.92 µm on sky130A. Each
  device's four fingers are side by side, its outer finger at the end of
  the row and its inner one next to M0's, so the two see the same
  surroundings, though a device's outer and inner fingers don't (finding
  8); all gates run the same way. Mirroring reverses a finger's source and
  drain, which an even number of fingers balances within each device; the
  latch's NMOS (M7, M8) and the precharge switches have one finger each,
  and on sky130A the switches M5 and M6 too, whose mismatch sets much of
  the offset, so their currents flow in opposite directions, which a
  process asymmetry between source and drain (an angled implant's shadow)
  would turn into offset (finding 12). The spec's gradient test
  simulates gradients (see Gradients), but nothing simulates that.
* **Critical nets.** `fn` and `fp` carry the input stage's difference to
  the switches; their capacitance sets how long the input stage
  integrates, and the capacitance between them lowers its gain (finding
  2). They have 3.3 fF of wiring each on gf180mcuD, 0.04 fF of it between
  them. The outputs have 6.0 fF each, 1.8 fF of it between them, against
  5 fF of load; the inputs 3.4 fF, against the DAC's 1.74 pF. On
  gf180mcuD the worst decision takes 25 % longer after layout, from the
  outputs' and `fn`'s and `fp`'s wiring. On sky130A it takes twice as
  long (877 against 440 ps), and the StrongARM's 1.56 times as long (398
  against 255 ps over its spec's conditions, with sizes chosen by
  post-layout sweeps): SKY130's transistors are small next to the wiring
  between them. There the outputs have 7.8 fF of wiring each, more than
  their load: 2.3 fF between them, 1.2 fF to `clk`'s pin, which runs
  between their columns, and 1.4 fF to `vss`; 2.0 fF of it is their pins'
  stubs through the input stage (finding 3). `fn` has 5.4 fF, 1.0 fF of
  it to `clkb`, whose track and column are its neighbours.
* **Aggressors.** `clk`'s pin runs on the axis through the latch stage,
  between the outputs' columns (0.77 fF to each on gf180mcuD, 1.17 fF on
  sky130A), and its track is the inputs', end to end (0.01 and 0.02 fF to
  each). On gf180mcuD `clkb`'s pins run through the input stage 0.6 µm
  outside the inputs' columns (1.03 fF to each input, which moves both by
  2 mV as `clkb` falls); on sky130A `fn`'s and `fp`'s columns are between
  them (0.24 fF to each input, 1.0 fF to each of `fn` and `fp`). All of it
  is mirror images, so it moves pairs together, and the clocks' edges come
  before the decision; the outputs' swing comes during it, and reaches the
  inputs mostly after the latch has committed (finding 3).
* **Current.** The latch's current, up to 1.5 mA at the peak of a
  decision at 1.1 of the supply on gf180mcuD, flows through M11 into the
  PMOS latch by shared diffusion and a track (0.8 Ω; 12.5 Ω on sky130A,
  whose straps start on its local interconnect); `vdd` and `vss` reach
  the rows through their tap rows' rails and minimum-width columns. No
  route is wider than the minimum (finding 9).
* **Area.** 12.3 × 21.9 µm on gf180mcuD and 10.8 × 20.7 µm on sky130A,
  against 13.5 × 19.1 µm and 9.9 × 15.7 µm for the StrongARM. The
  transistors' diffusion is 21 % of it on gf180mcuD and 15 % on sky130A
  (25 % and 18 % with the taps'); the 15 `m3` columns take 8.4 µm of the
  12.3 µm width (gf180mcuD) and 9.5 µm of 10.8 µm (sky130A), and the
  outputs' crossing, above the top tap row, 2.4 µm and 1.9 µm of the
  height. The cell is 1.9 times as tall as it is wide on sky130A,
  1.8 times on gf180mcuD.
* **Pins.** Every port's pin is an `m3` column over the whole height:
  `clk` on the axis, `clkb`, `vdd` and `vss` a column either side, the
  inputs and outputs one each (`outn` left of the axis, `outp` right). A
  SAR joins the inputs at one end, to the DAC, and the outputs and clocks
  at the other; with full-height pins it can, but every pin passes both
  stages (finding 3).

## Results

The current authored default is summarized above and in the
[qualification](qualification/README.md). The following results and sizing
investigations are the original automatic baseline.

### Automatic baseline

The layout passes DRC, LVS and the symmetry test on both PDKs. Before and
after layout, the worst case over each test's conditions:

| | gf180mcuD | post-layout | sky130A | post-layout | Limit |
|---|---|---|---|---|---|
| Correct decisions (±5 mV) | all | all | all | all | all |
| Correct decisions, `clkb` half an edge late | all | all | all | all | all |
| Decision time | 501 ps | 628 ps | 440 ps | 877 ps | 1.5 ns, 500 ps |
| Kickback until the latch commits | 190 µV | 181 µV | 447 µV | 436 µV | 1 mV |
| Residual at the next decision | 2.9 µV | 1.0 µV | 5.0 µV | 64 µV | 1 mV |
| Outputs at the end of the reset | 0.16 mV | 0.19 mV | 0.36 mV | 0.79 mV | 5 % of the supply |
| `fn`, `fp` at the end of the reset | 2.967 V | 2.966 V | 1.612 V | 1.581 V | 95 % of the supply |
| Offset without mismatch | -0.03 mV | 0.16 mV | 0.08 mV | 0.06 mV | ±1 mV |
| 3-sigma offset (30 samples) | 18.0 mV | 20.3 mV | 24.6 mV | 26.3 mV | 30 mV |
| Mean offset (magnitude) | 0.29 mV | 2.84 mV | 2.14 mV | 0.89 mV | 5 mV |
| Offset per threshold gradient | 6.94 µm | 6.92 µm | 3.97 µm | 4.00 µm | 300 µm |
| Offset per current-factor gradient | 8.49 µV per %/mm | 9.64 µV per %/mm | 1.08 µV per %/mm | 1.02 µV per %/mm | 3 mV per %/mm |
| Energy per decision | 2.48 pJ | 2.95 pJ | 0.860 pJ | 1.01 pJ | 3.69 pJ, 1.26 pJ |
| Width | 12.34 µm | | 10.77 µm | | 57.58 µm, 37.575 µm |
| Area | 271 µm² | | 223 µm² | | 339 µm², 279 µm² |

(The reset levels are at 0.9 of the supply, the worst.) On sky130A, the
decisions after layout take longer than 500 ps at 6 of the 60 conditions:
at 0.9 of the supply at 5, at ss and both temperatures, at fs and -40 °C,
and at sf and 125 °C, up to 0.88 ns at ss, -40 °C and a common mode of
0.8 of the supply; and at the nominal supply at ss, -40 °C and a common
mode of 0.8 (0.54 ns). At 1.1 of the supply every condition decides
within 0.41 ns. This baseline originally made the SKY130 post-layout test manual and blocked
use by other blocks. Authored routing plus the qualified 7/28 um PMOS sizing
resolves that failure; the normal SKY130 post-layout test and exported GDS now
participate in the regular build.
The StrongARM, which is tested at the nominal supply only, meets the same
limit there after layout (398 ps at worst), with sizes chosen by
post-layout sweeps; in this block's bench at ss and -40 °C it takes up to
0.42 ns at the nominal supply and 0.91 ns at 0.9 of it (see "Compared
with the StrongARM").

Before giving up on it, these were tried. With the input pair at the ends
of its row rather than in the middle, decisions take 877 rather than
902 ps (see "The picture used"). An earlier sizing, with 1 µm switches and
a 2 × 0.3 µm pair, decided in 0.78 ns after layout, but had a 3-sigma
offset of 36.6 mV: the switches that bring the offset within the limit
hold the outputs longer. With the switches in two fingers rather than
one, decisions take 817 rather than 877 ps, and are over 500 ps at as
many conditions (finding 12). And larger latches, with the other sizes of
the parameter file (a sweep, after layout: the width of the tail's and the
PMOS latch's fingers, the cell, the worst decision over the 60 conditions
and at how many it is over 500 ps, the 3-sigma offset, and the energy per
decision from the supply at tt, 125 °C, the nominal supply and a common
mode of half of it, against the parameter file's):

| `tail2`, `latch_p` | Fingers | Cell | Decision | Over 500 ps | 3-sigma offset | Energy |
|---|---|---|---|---|---|---|
| 16 µm in 8 fingers, 4 µm in 2 (used) | 2 µm | 10.8 × 20.7 µm | 877 ps | 6 | 26.3 mV | 0.57 pJ |
| 24 µm in 12, 6 µm in 3 | 2 µm | 13.3 × 20.7 µm | 698 ps | 4 | 27.1 mV | +20 % |
| 32 µm in 16, 8 µm in 4 | 2 µm | 13.3 × 20.7 µm | 622 ps | 3 | 21.5 mV | +34 % |
| 48 µm in 24, 12 µm in 6 | 2 µm | 16.1 × 20.7 µm | 550 ps | 2 | 33.7 mV | +61 % |
| 64 µm in 32, 16 µm in 8 | 2 µm | 21.2 × 20.7 µm | 577 ps | 2 | 31.5 mV | +79 % |
| 24 µm in 8, 6 µm in 2 | 3 µm | 10.8 × 21.7 µm | 706 ps | 4 | 26.8 mV | +16 % |
| 32 µm in 8, 8 µm in 2 | 4 µm | 10.8 × 22.7 µm | 677 ps | 2 | 28.7 mV | +30 % |
| 48 µm in 12, 12 µm in 3 | 4 µm | 13.3 × 22.7 µm | 668 ps | 2 | 31.9 mV | +55 % |
| 64 µm in 16, 16 µm in 4 | 4 µm | 13.3 × 22.7 µm | 710 ps | 2 | 27.7 mV | +71 % |

They decide faster, but none within 500 ps at 0.9 of the supply. In 2 µm
fingers, as in the parameter file, the worst decision, at ss, -40 °C and
a common mode of 0.8, gets shorter up to 48 µm, to 550 ps, and only it
and the one at fs are over 500 ps; at 64 µm it is 577 ps. In wider
fingers, which make the latch stage taller rather than the cell wider,
the same sizes decide more slowly, and beyond 32 µm no faster (668 and
710 ps). But the offset grows with the latch: in the schematic, whatever
the fingers' width, it is 24.6 to 26.8 mV up to 32 µm, 31.8 and 32.2 mV
at 48 µm and 39.9 and 41.1 mV at 64 µm, over the 30 mV limit from 48 µm
on; after layout, where every finger draws values of its own (see
below), it is over the limit at 48 µm in either width and at 64 µm in
2 µm fingers. At 64 µm in 4 µm fingers one decision in the schematic is
wrong too (sf, 125 °C, 0.9 of the supply). They all meet the decision
test's other limits: the kickback until the latch commits is 400 to
550 µV, and what is left at the next decision at most 155 µV. The
parameter file keeps the smaller latch: as the time limit is missed
anyway, a larger one within the offset limit would trade 16 to 34 % more
energy per decision for a worst decision 19 to 29 % shorter, at best
622 ps (a 32 µm tail in 2 µm fingers, in a cell 23 % larger); the
latches of 48 µm and more, two of which decide sooner (550 and 577 ps),
miss the offset limit and take 55 to 79 % more energy. What remains is
the outputs' wiring, 7.8 fF each against their 5 fF load (see "The
finished layout"): their pins' stubs through the input stage are 2.0 fF
of it, and without them the worst decision takes 753 ps, still over the
limit (finding 3); the crossing above the latch and the columns through
the latch stage a picture can't make shorter.

The 3-sigma offsets differ after layout because extraction gives every
finger a device of its own, which draw other random values than the
schematic's devices; a standard deviation from 30 samples is known to
about 13 %. Without mismatch, the offset after layout is within a step of
the measurement (0.2 mV) of zero. By the time the outputs differ by half
the supply, after the decision, the inputs have moved by 36 µV in the
schematic and 111 µV after layout on gf180mcuD, and 263 and 399 µV on
sky130A: less than before the latch commits, but more after layout than
in the schematic, through the wiring between the inputs' and the
outputs' columns (finding 3). It comes back as the comparator resets, as
the residual shows.

## Matching

The schematic's matched groups (`intents=` in `double_tail.py`; see
"Symmetry and matching" in [concepts.md](../../ledare/docs/concepts.md)):

* the input pair M1 and M2, precise, as a comparator's input pair is:
  its mismatch reaches the offset undivided;
* the switches M5 and M6, the NMOS latch M7 and M8 and the PMOS latch M9
  and M10, moderate: their mismatch reaches it divided by the input
  stage's gain, and is still a fair part of it: the switches' sets much
  of it (finding 12), and it grows with the latch (see Results);
* the precharge switches M3 and M4, minimal: they are off while the
  comparator decides, and only bring `fn` and `fp` back to the supply in
  between.

What the layout meets (`:double_tail_<pdk>_matching`, gf180mcuD /
sky130A; the rules each group falls short of are those that
`known_mismatches` in `BUILD.bazel` lists):

| Group | Level | Meets | Falls short of |
|---|---|---|---|
| M1, M2 | precise | minimal | interdigitation and common centroid (centroids 6.96 / 3.92 µm apart, 0.69 / 0.75 of the group's extent), dummies, compactness |
| M5, M6 | moderate | minimal | interdigitation; current direction and dummies on sky130A |
| M7, M8 | moderate | minimal | current direction, interdigitation, dummies |
| M9, M10 | moderate | minimal | interdigitation |
| M3, M4 | minimal | minimal | |

The pair is the plain mirrored pair of the picture used, which the
parameter files state, for the reasons "The picture used" and "Plain
pair or quad" give: the quad's nets, crossed above the latch, made
the cell 1.9 times as large and decisions 16 % slower after layout on
gf180mcuD, against an offset of 7 µV from a threshold gradient of
1 mV/mm. The parameters offer the quad, crossing next to it, which meets
interdigitation and common centroid, and compactness crossing below it
(between its rows, the crossings put them 8.23 µm apart on gf180mcuD, past
the 5 µm allowed), but decides 11 % later than the plain pair on
gf180mcuD, and on sky130A doesn't precharge `fn` and `fp` at the slow
corners at 0.9 of the supply, and decides wrongly at one of them (see "The
quad, crossing next to it"). Its tail M0 is between its halves, so that
the inputs' columns are outside `fn`'s and `fp`'s, and compactness counts
M0's fingers in the pair's array (its gaps, 3.4 / 2.48 µm, are within the
5 µm allowed).
Each half's run of diffusion ends at the row's end and beside M0, whose
narrower fingers share none of it (finding 7), so dummies at the row's
ends (`row(..., dummies=1)`, step 6 of
[proposals/matching.md](../../ledare/docs/proposals/matching.md)) would
leave the inner ends. The layout doesn't choose them: with a dummy at
each end of every row, the NMOS latch would meet the dummies rule on
gf180mcuD, but its row ends on the outputs, which its dummies would load,
their gates routed to `vss`; rows turn the other way (three on
gf180mcuD, two on sky130A), and the cell is 32 % larger on gf180mcuD
(19 % on sky130A), in that automatic-layout study. On the automatic GF180 baseline, `clkb`'s and
`vdd`'s columns ran over
the pair's gates, 28 % of each one's gate area (`clkb`'s pins are the
inputs' neighbours there, finding 6); on sky130A only the inputs' own
columns cross them. The layout doesn't put the pair in a group whose
columns are clear (proposals/groups.md's step 10): in a scratch layout
with the pair so kept, the other nets' columns stand beside it and none
crosses its gates, but the cell is 36 % larger on gf180mcuD, 369 µm²,
past its area limit of 339 µm² (23 % on sky130A, where nothing would
move off its gates), for decisions that the spec times; a parameter and
a sweep after layout would have to show it worth it. The authored default
keeps those columns away and passes "no unrelated metal" without enlarging the
automatic clear-group picture.

The switches and the latches are each side's on its own side of the
axis. A single finger each side (the NMOS latch, and on sky130A the
switches) faces the other way from its mirror image (finding 12), and
can't be interdigitated; on sky130A the switches' 3 µm fingers share no
diffusion with the NMOS latch's 1 µm ones beside them, by the rule of
finding 7, so both end their runs there. (Finding 12 found the switches
in two 1.5 µm fingers on sky130A to cost nothing that the spec measures;
they would meet the current direction.) Two fingers each (the PMOS
latch, and on gf180mcuD the switches), interdigitated in their mirrored
row, would have one a place, whose mirrored halves face opposite ways,
and fall short of the current direction instead.

After layout, the symmetry test (`:double_tail_<pdk>_symmetry`) would
compare the members of the input pair, the switches and the latches by
the same drops, at the operating point that the spec names; but a
clocked comparator has none, so the drops go unchecked, which
`known_mismatches` lists. The symmetry test's pairs still compare the
members' resistances as mirror images, as they did before groups had
levels, and find every parasitic alike; the input pair's same coupling
is theirs too.

### Gradients

This quad investigation retains the automatic baseline. The current authored
default's sensitivities are in the qualification above.

What the quad is drawn for, a gradient across the die that changes the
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

Of the plain pair drawn and of the quad that the parameters offer, each
polarity's part along x, before / after layout; along y every part is
under 0.002 µm and 0.015 µV per %/mm:

| Input pair | PDK | Threshold: NMOS | PMOS | Worst (µm) | Current factor: NMOS | PMOS | Worst (µV per %/mm) |
|---|---|---|---|---|---|---|---|
| Plain (drawn) | gf180mcuD | -6.40 / -6.29 | -0.54 / -0.63 | 6.94 / 6.92 | -3.75 / -4.11 | -4.74 / -5.53 | 8.49 / 9.64 |
| Quad, crossing below it | gf180mcuD | +0.56 / +0.68 | -0.54 / -0.66 | 1.09 / 1.34 | +5.81 / +5.70 | -4.74 / -5.99 | 10.55 / 11.69 |
| Quad, crossing between its rows | gf180mcuD | +0.56 / +0.67 | -0.54 / -0.65 | 1.09 / 1.33 | +5.81 / +5.63 | -4.74 / -5.89 | 10.55 / 11.52 |
| Quad, crossing above the rows | gf180mcuD | +0.56 / +0.75 | -0.54 / -0.70 | 1.09 / 1.45 | +5.81 / +6.06 | -4.74 / -6.31 | 10.55 / 12.37 |
| Plain (drawn) | sky130A | -3.86 / -3.83 | -0.11 / -0.16 | 3.97 / 4.00 | -0.61 / -0.38 | -0.47 / -0.64 | 1.08 / 1.02 |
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
  layout of 20.3 and 26.3 mV.
* The test takes thirty-two transients of four cycles, two a
  condition: 1 to 5 s on gf180mcuD, and 80 to 95 s on sky130A before
  and after layout with three at once, 116 to 128 s with two.

### Plain pair or quad

The parameter files state the plain pair (`input_pair: PLAIN`), by a
sweep of the input pair's pictures through layout and the spec after it,
the gradient test included (worst over each test's conditions, after
layout). On gf180mcuD:

| Input pair | Cell | Area | Decision | Kickback | Energy | Offset per threshold gradient | Per current-factor gradient | 3-sigma offset |
|---|---|---|---|---|---|---|---|---|
| Plain (drawn) | 12.3 × 21.9 µm | 271 µm² | 628 ps | 181 µV | 2.95 pJ | 6.92 µm | 9.64 µV per %/mm | 20.3 mV |
| Quad, crossing below it | 15.1 × 39.1 µm | 589 µm², over the limit | 698 ps | 308 µV | 3.35 pJ | 1.34 µm | 11.7 µV per %/mm | 20.9 mV |
| Quad, crossing between its rows | 15.1 × 39.1 µm | 589 µm², over the limit | 697 ps | 304 µV | 3.35 pJ | 1.33 µm | 11.5 µV per %/mm | 22.1 mV |
| Quad, crossing above the rows | 16.2 × 39.1 µm | 633 µm², over the limit | 730 ps | 347 µV | 3.42 pJ | 1.45 µm | 12.4 µV per %/mm | 19.3 mV |
| Limit | 57.58 µm wide | 339 µm² | 1.5 ns | 1 mV | 3.69 pJ | 300 µm | 3 mV per %/mm | 30 mV |

On sky130A, where the plain pair's decisions after layout are too slow at
6 of the 60 conditions (see Results):

| Input pair | Cell | Area | Decisions | Kickback | Energy | Offset per threshold gradient | Per current-factor gradient | 3-sigma offset |
|---|---|---|---|---|---|---|---|---|
| Plain (drawn) | 10.8 × 20.7 µm | 223 µm² | 877 ps, over 500 ps at 6 of the 60 conditions | 436 µV | 1.01 pJ | 4.00 µm | 1.02 µV per %/mm | 26.3 mV |
| Quad, crossing below it | 15.8 × 35.4 µm | 560 µm², over the limit | over 500 ps or not made at 12; wrong at 1 | 644 µV | 1.28 pJ, over the limit | 0.238 µm | 0.94 µV per %/mm | 24.2 mV |
| Quad, crossing between its rows | 15.8 × 35.4 µm | 560 µm², over the limit | over 500 ps or not made at 12; wrong at 1 | 649 µV | 1.28 pJ, over the limit | 0.234 µm | 0.93 µV per %/mm | 15.9 mV |
| Quad, crossing above the rows | 17.1 × 35.4 µm | 605 µm², over the limit | over 500 ps or not made at 17; wrong at 2 | 686 µV | 1.30 pJ, over the limit | 0.259 µm | 1.00 µV per %/mm | 21.0 mV |
| Limit | 37.575 µm wide | 279 µm² | 500 ps | 1 mV | 1.26 pJ | 300 µm | 3 mV per %/mm | 30 mV |

* On gf180mcuD, next to the quad, its crossings decide 70 ps (11 %) later
  than the plain pair, kick back 1.7 times as much and take 14 % more
  energy a decision, in 2.2 times the area, over the area limit, a
  quarter more than the plain pair's cell when it was set. Its random
  offsets after layout differ from the plain pair's by what 30 samples
  can't tell apart.
* On sky130A the quad fails more of the spec than the plain pair
  wherever its pairs cross, as "The quad, crossing next to it" found: at
  ss and fs, -40 °C, 0.9 of the supply and a common mode of 0.8, its `fn`
  and `fp` aren't precharged (1.39 V against the 1.54 V limit) and a
  decision is wrong. It also takes more energy than the limit, 1.28 to
  1.30 pJ, kicks back 1.5 times as much, and is 2.5 to 2.7 times the
  plain pair's area. Its 3-sigma offsets after layout are lower, 15.9 to
  24.2 mV against 26.3 mV, where the plain pair's margin to the 30 mV
  limit is the thinnest. Monte Carlo mismatch doesn't depend on where a
  finger is, and the quad has the plain pair's fingers, so this is the
  samples' spread rather than the picture's: the three crossings, the
  same devices, differ among themselves by about as much (15.9 against
  24.2 mV), though 15.9 against 26.3 mV alone is past what two
  30-sample deviations differ by at 95 % (a ratio of about 1.45). Were
  it the quad's, it would still not turn the choice, which its
  decisions, its precharge, its energy and its area settle.
* What the quad buys is microvolts of the threshold's offset, and none of
  the current factor's: at the gradients that the specs assume, the plain
  pair's offset is 2.3 % of its limit on gf180mcuD and 1.3 % on sky130A.
  The choice would turn only if a spec assumed about 430 mV/mm
  (gf180mcuD) or 750 mV/mm (sky130A) of threshold gradient or more, where
  the plain pair fails the limit and the quad passes it, and then only
  with 2.2 to 2.5 times the area allowed, and on sky130A with the quad's
  decisions mended. No gradient of current factor turns it on gf180mcuD,
  where the quad's figure is the larger; on sky130A, where it is 2 to 9 %
  below the plain pair's, about 2900 %/mm would.

## Layout findings

Measured with scratch copies of the layout generator, each picture with
the same sizes, through DRC, LVS, extraction and the spec (sweeps with
the layout generator given on the command line). The pictures, besides
`p1` (the wanted one, without dummies) and the one used (`p9` with the
input pair at the ends of its row, `M1 M0 | M0 M2`):

| | Picture |
|---|---|
| `p3` | `p1` with a plain mirrored input pair, `M1 \| M2`, in one row |
| `p4` | `p1` with the input pair interdigitated in one row, `M1 M2 \| M1 M2` |
| `p7` | `p1` with M11 in the PMOS latch's row, `M11 M9 \| M10 M11` |
| `p8` | `p3` with M11 in the PMOS latch's row |
| `p9` | `p8` with M0 in the input pair's row, at its ends: `M0 M1 \| M2 M0` |

Numbers are on gf180mcuD with the sizes of its parameter file unless they
say otherwise; "v2" is an earlier sizing with 1 µm switches and 1 µm latch
NMOS. The kickback is the spec's, until the latch commits; "by half the
supply" is how far the inputs have moved by the time the outputs differ by
half the supply, after the decision, which shows the outputs' coupling
into the inputs best, and comes back as the comparator resets.

1. **Nets cross the axis only above the top row.** The quad of the wanted
   picture makes the input pair's nets, `inp`/`inn` and `fn`/`fp`, cross
   the axis, and the rows cross them in the channel above the top row,
   above the latch, as they do the latch's outputs. Their other sides'
   columns then run from the quad up through the latch stage, beside its
   outputs and `clkb`, and the twelve tracks of three crossings stack above
   the top tap row. Against `p3`, the same picture with a plain pair: the
   cell is 16.2 × 42.0 µm rather than 12.3 × 29.6 µm (1.9 times the area),
   `fn` has 11.6 fF of wiring rather than 3.2 fF and `inp` 9.3 fF rather
   than 3.9 fF, decisions after layout take 751 ps rather than 646 ps
   (16 % longer; the schematic's: 501 ps), and the kickback is 291 µV
   rather than 181 µV (792 µV rather than 277 µV by half the supply).
   Without mismatch, both are within a step of zero (0.14 and -0.05 mV).
   The rest of the difference from the picture used (628 ps, 181 µV,
   12.3 × 21.9 µm) comes from M11's and M0's places and the pair's
   (findings 3 and 5). With the input stage on top instead (v2 sizes),
   its crossings are next to it, but the latch's outputs cross above it,
   and decisions took 817 ps rather than 775 ps. Engine decision: where a
   pair crosses (always the channel above the top row).
   *Picture-vocabulary*: the picture can't say where a pair crosses; the
   right channel depends on the block (above the rows suits a one-stage
   preamplifier, per stage suits this one; decisions/rows.md weighed the
   preamplifier only). Since then a plan states the channel and a
   `crossing(...)` item places it, and the parameters offer the quad
   crossing next to it: 698 rather than 730 ps with the sizes of the
   parameter file, against 628 ps for the plain pair (see "The quad,
   crossing next to it").

2. **A crossing couples a pair's two nets to each other.** Both nets of a
   pair run side by side on all four tracks of its crossing, so in `p1`
   `fn` and `fp` have 3.7 fF between them (0.04 fF in the picture used),
   and `inp` and `inn` 2.4 fF (none). Each net has the same as its
   mirror image, so the symmetry test passes, but `fn` and `fp` carry the
   input stage's difference to the switches, and capacitance between them
   counts twice for it: it lowers the input stage's gain, so that the
   switches' and the latch's mismatch weigh more. With the same Monte Carlo
   samples (60, so that the comparison is paired) on `p1`'s extracted
   netlist, the 3-sigma offset is 18.2 mV as extracted and 16.0 mV with
   the capacitance between `fn` and `fp` removed; with v2's sizes, whose
   1 µm switches matter more, 50.2 mV and 39.2 mV (38.2 mV with all the
   wiring's capacitance removed; measured in the DAC's sources'
   differences, which read a spread about 1 % larger). Engine decision: a
   crossing's track order (four tracks, both nets on each). *Intent*: the
   engine isn't told that a pair's differential capacitance matters; for
   the StrongARM's outputs, decisions/rows.md accepted 1 fF between them for
   equal parasitics.

3. **Every port's pin runs the whole height of the cell.** In a cell of
   two stages, each stage's ports pass the other stage. In `p1`, the
   outputs' pins run down through the input stage beside the inputs'
   columns: `inp` has 0.50 fF to `outp` and 1.24 fF to `outn` (`outn`'s
   pin is beside `inp`'s left column). In the picture used, it is the
   inputs' pins passing the latch stage that couple most: each runs up
   past the other side's output's column (`outp`'s left one on `inp`'s
   side, 2.03 µm away on gf180mcuD, with nothing between them above `fn`'s
   column, and 0.33 µm away on sky130A), which gives C(inp, outp), 0.13 fF
   on gf180mcuD and 0.58 fF on sky130A. The outputs' pins, passing the
   input stage, give C(inp, outn), 0.03 and 0.30 fF, which cancels part of
   it. When the outputs swing apart, `inp` and `inn` move apart by
   C(inp, outp) - C(inp, outn) times the outputs' difference over the DAC's
   capacitance. By half the supply, that is 111 µV on gf180mcuD and 399 µV
   on sky130A (36 and 263 µV in the schematic), 792 µV in `p1` (0.7 mV from
   its capacitances), and in `p4`, with 2.00 and 0.85 fF, 1.23 mV, more
   than 1 mV at 43 of the 60 conditions. But the latch has committed by
   then, and the charge comes back as the comparator resets: the residual
   is at most 1.0 µV on gf180mcuD and 64 µV on sky130A. The kickback,
   before that, is mostly the input pair's own (190 µV in the schematic):
   181 µV in the picture used, 291 µV in `p1` and 218 µV in `p4` (on
   sky130A, 447 µV in the schematic and 436 µV in the picture used). With
   the outputs' pins cut down to the latch stage (scratch code), the
   cancelling coupling goes: C(inp, outn) falls to 0.01 fF on gf180mcuD
   and 0.02 fF on sky130A, and by half the supply the inputs move 160 µV
   and 820 µV, more than with full-height pins; with every port's pin cut
   to its own stage (the inputs and `clk` to the input stage, the outputs
   and `clkb` to the latch's), both go, and the inputs move 40 µV and
   329 µV. The kickback barely changes (176 and 177 µV on gf180mcuD,
   against 181 µV; 411 and 436 µV on sky130A, against 436 µV). The pins'
   other cost is the outputs' capacitance, which sets much of the
   decision time: each output's pin stub below its lowest via, through the
   input stage, is 2.0 fF of its 7.8 fF of wiring on sky130A, and the
   worst decision after layout takes 877 ps with it and 753 ps without
   (749 ps with every pin cut), still over the 500 ps limit; on gf180mcuD,
   1.2 of 6.0 fF, and 628 rather than 609 ps (607 ps).
   `clk`'s pin, on the axis, runs through the latch stage between the
   outputs' columns, 0.77 fF to each output (13 % of `outp`'s 6.0 fF of
   wiring; on sky130A 1.2 fF of 7.8 fF), and `clkb`'s, a column either
   side of the axis, through the input stage, 1.03 fF to each input on
   gf180mcuD. A SAR placing the comparator would join its inputs at one
   end, to the DAC, and its outputs and clocks at the other, to the logic.
   Engine decision: which columns are pins (every port's, over the whole
   height). *Intent*: the engine isn't told where a parent joins the pins,
   nor which ports are aggressors.

4. **The symmetry test doesn't see the inputs' coupling to the outputs.**
   It compares each capacitance with its mirror image's: C(inp, outp) with
   C(inn, outn), and C(inp, outn) with C(inn, outp), which are equal in
   every picture here. How far the outputs' swing moves the inputs apart
   depends on C(inp, outp) - C(inp, outn), which mirror symmetry doesn't
   make zero (finding 3). Here that comes after the decision; in a
   comparator whose outputs swing while it still integrates its input, it
   would be kickback that the test can't see. Not an engine decision but a
   check's: *intent*, as which pairs of nets must couple alike depends on
   which nets are sensitive and which swing.

5. **Rows are turned by counting places, and ties are broken by the order
   of enumeration.** In `p1`, 9 of the 128 ways of turning the rows join
   nets in the fewest places (14). The first, which the rows take, turns
   M11 with its sources and drains up, so that `tail2`, the latch's
   current, is in two channels and gets a pair of columns, at ±7.28 µm,
   the outermost but one (internal nets' columns are placed after the
   ports' and the crossing nets'); turned the other way, `vdd` would be in
   one more channel instead, which costs only a track to its pins, which
   run the whole height anyway. `tail2` has 13.0 Ω between M11's drains
   and the latch's sources in `p1`, 0.8 Ω in the picture used, where M11
   shares the latch's diffusion; `p7`, `p1` with that change, is 3.5 µm
   shorter and decided in 749 ps rather than 775 ps (v2 sizes). Engine
   decision: the turning of a row. *Engine-bug*: a port's extra place
   costs a track to a column that exists anyway, an internal net's a
   column, so counting them alike is worse for every block; the tie-break
   by enumeration order is arbitrary.

6. **Clocks run beside the inputs and the switches' gates.** A row's
   gates face one channel, so the turning decides which nets share it,
   and the column packing which columns are neighbours. In `p1`, M0's
   gates and the quad's face each other: `clk` is on one track with the
   inputs, and its column on the axis between theirs, 1.43 fF to each
   input, which moves both 2.7 mV at each clock edge on the 1.74 pF DAC.
   In `p8` (v2 sizes), M11's and the switches' gates face one channel,
   and `clkb`'s track is next to `fn`'s and `fp`'s: 0.55 fF from `fn` to
   `clkb`, against 0.37 fF in `p3`. In the picture used, `clk` shares the
   inputs' track, end to end (0.01 fF), but on gf180mcuD `clkb`'s pins are
   the inputs' neighbours (1.03 fF each, 2 mV as `clkb` falls); on sky130A
   `fn`'s and `fp`'s columns are between them (0.24 fF), and `clkb`'s
   pins are `fn`'s and `fp`'s neighbours instead (1.0 fF each). The
   couplings are mirror images, so they move the pairs together, and a
   clock's edge comes before the decision. Engine decision: the turning
   of a row, a channel's track order and the order in which columns are
   packed. *Intent*: the engine isn't told which nets are aggressors and
   which are sensitive.

7. **Diffusion is shared only between fingers of one width.** M0's 2 µm
   fingers, in the middle of the input pair's row, of 3 µm fingers, don't
   share `tail1`'s diffusion with the pair, which is a track instead
   (5.3 Ω, against 12.4 Ω in `p1`). A step in the diffusion between a tail
   and the pair it feeds is common in hand layouts. Its cost is too small
   for the spec to show: the track is in series with both halves of the
   pair alike, so it moves their sources together, and only slows how
   fast `fn` and `fp` fall a little. Engine decision: diffusion sharing.
   *Engine-bug*, though a minor one: a step costs nothing that a gap
   doesn't, where the two devices aren't matched to each other.

8. **No dummies.** The picture can't draw dummy fingers at the ends of
   the input pair's rows, and the rows draw only the schematic's
   transistors (the schematic could have dummies only as devices that the
   circuit doesn't need). In the picture used, each input device has the
   end of the row outside it and M0 inside it, so the pair see the same
   surroundings, though a device's outer and inner fingers don't; in
   `p9`, M0's fingers stood where the dummies would, outside the pair. The
   cost can't be measured here: the extracted transistors have no
   distances to the edges of their diffusion (`sa`, `sb`) or to their
   well, so the models see neither the stress nor the well proximity that
   an outer finger has and an inner one hasn't. Engine decision: a row
   holds only the transistors that the picture names, with nothing at its
   ends. *Picture-vocabulary*. Since step 6 of
   [proposals/matching.md](../../ledare/docs/proposals/matching.md), a row
   states its dummies (`row(..., dummies=1)`), which the layout reports
   for LVS rather than the schematic having them; here they would stand
   outside the pair, not between its halves and M0 (finding 7), and
   what they would cost is in [Matching](#matching), which is why the
   layout doesn't choose them yet.

9. **Every route is as narrow as the rules allow.** Straps, tracks and
   columns have the PDK's minimum widths and single vias, whatever they
   carry. `tail2`, `vdd` and `vss` carry the latch's current, up to 1.5 mA
   at the peak of a decision on gf180mcuD at 1.1 of the supply: through
   `p1`'s 13 Ω of `tail2`, a 20 mV drop (in the picture used, 0.8 Ω on
   gf180mcuD and 12.5 Ω on sky130A, whose 1.8 mA peak drops 23 mV). Engine
   decision: the width of every strap, track and column, and one via per
   connection. *Intent*: the engine isn't told which nets carry current,
   and the picture can't say it.

10. **Columns are packed by kind, reach and name.** The router places the
    columns of nets with mirror images first, those over the whole height
    (ports) before shorter ones, and among those by name, each as near its
    terminals as is free; then the nets that are their own images. So the
    inputs' and outputs' columns, all ports with images, are packed next
    to each other wherever their terminals are near each other (`inn`,
    `inp`, `outn`, `outp`, in name order), and the internal nets that
    carry the stages' currents, `tail1` and `tail2`, go outside every
    port's column (in `p1`, at ±7.52 and ±7.28 µm, the outermost). In `p9`,
    `inp`'s pin ran up through the latch stage 0.59 µm from `outp`'s left
    column, nothing between them, and `outn`'s pin down through the input
    stage 1.15 µm from `inp`'s (finding 3). Which columns are neighbours
    depends on the PDK and the sizes as well as on the picture. In the
    picture used on gf180mcuD, the inputs' columns (±3.48 µm) are outside
    `fn`'s and `fp`'s (±2.48 µm), away from the outputs' (±0.89 and
    ±1.45 µm). On sky130A, whose input pair's row is shorter (its gates
    are 0.15 µm long, against 0.5 µm), the inputs' gates, and so their
    columns (±1.96 µm), are nearer the axis, and packed before `fn`'s and
    `fp`'s (±2.95 µm), they are next to the outputs' (±0.675 and
    ±1.305 µm): `inp`'s pin runs up through the latch stage 0.33 µm from
    `outp`'s left column, nothing between them, as in `p9` on gf180mcuD,
    and has 0.58 fF to `outp`, against 0.13 fF on gf180mcuD. A picture can
    move a net's terminals, and so its column, as the picture used does,
    but not ask for space between two columns, or for a shield. Engine
    decision: the order in which columns are packed. *Intent*: the engine
    isn't told which nets to keep apart or which carry current; the order
    by name is arbitrary.

11. **The columns set the width.** Every port has a column (two, either
    side of the axis, for a net that is its own image and can't be on it:
    `clkb`, `vdd`, `vss`), and every net in more than one place another.
    On sky130A, `p1` has 23 `m3` columns at a 0.63 µm pitch, 14.5 µm of
    its 15.8 µm width, around transistor rows about 3 µm wide. In the
    picture used on gf180mcuD, the transistors' diffusion is 56 µm² of
    the cell's 271 µm² (21 %; 69 µm², 25 %, with the taps'). Engine
    decision: which columns are pins, and a pair of columns for a net that
    is its own image. *Trade-off*: the pairs keep the layout symmetric, and
    the full-height pins let a parent join them anywhere.

12. **Mirroring reverses a single finger's current.** The right half of
    each row is the left half mirrored, finger for finger, so in a pair
    whose devices have an odd number of fingers a side, one more finger of
    each conducts from left to right than from right to left, and in its
    mirror image the other way round. In the picture used, the latch's
    NMOS (M7, M8) and the precharge switches (M3, M4) have one finger each
    on both PDKs, and on sky130A the switches M5 and M6 too (3 µm in one
    finger), whose mismatch sets much of the offset (see the parameter
    files). A process asymmetry between a transistor's source and drain
    sides, such as an angled implant's shadow, would shift the two sides'
    currents in opposite directions, which is offset. The cost can't be
    measured here: the models are symmetric in source and drain, and the
    extracted transistors don't say which way they face. The sizes can
    avoid it, and on sky130A the switches in two 1.5 µm fingers rather
    than one 3 µm finger cost nothing (a sweep): the cell is 10.8 × 19.2
    rather than 20.7 µm, the worst decision after layout takes 817 rather
    than 877 ps (over 500 ps at as many conditions), and by the time the
    outputs differ by half the supply the inputs have moved 265 rather
    than 399 µV; the kickback until the latch commits (443 µV), the 3-sigma
    offset after layout (26.0 mV) and the energy are about the same. The
    parameter file still has one finger, not for any cost of two, but
    because every other sky130A number here was measured with one; adopting
    two means measuring them again. Engine decision: a pair is drawn as
    mirror images, never as translated copies. *Trade-off*: mirror images
    give the two sides the same wiring, which the symmetry test checks;
    translated copies would face the same way, but their nets would reach
    the axis differently. The picture can't say which, and the rows don't
    warn about odd finger counts in mirrored pairs.
