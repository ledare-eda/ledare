# Proposal: gradients across a block, to measure what common centroids buy

Status: implemented, steps 1 to 5. Every block that step 5 lists has a
gradient test: the low-offset OTA, the preamplifier, the StrongARM, the
double tail, the folded cascode and the mirror bank, whose specs read
the gradients that they assume from one statement, `ic/blocks/process.py`;
the comparators find their offset from where their regeneration starts.
The later [current-steering DAC](../../../../blocks/current_dac/README.md#7-the-two-dimensional-centroid-buys-measured-gradient-headroom)
also bounds signed DNL/INL sensitivities; its rows-engine layout compared
its common centroid with grouped sources, which its picture no longer
draws. Its results supplement the historical tables below.
The current API declares measurements with `Gradients(...)` and reduces
their prepared results with `gradient_sensitivity` or
`gradient_sensitivities`; the original callback API, `per_gradient`, has
been removed. [Remaining work](#remaining-work) separates extensions and
open choices from the completed implementation.
[As built](#as-built) says where the code departs from this proposal and
what it measured, and the comparators' choice of their plain pairs over
their quads among it. Step 1, the fingers recognised in the drawn cell,
is matching.md's step 2 (`ic/ledare/layout/fingers.py`).
It takes up the gradient model that
[matching.md](matching.md#not-yet-at-all) leaves for
later. The decisions are in [decisions/](../../decisions/): "Gradients
across a block are conditions of its spec, which measures what changes
per unit of gradient" and the entries after it in specs.md; "An
extracted netlist says where each transistor is" in verification.md; and
"A clocked comparator's offset under a gradient is found from where its
regeneration starts" and "The comparators keep their plain input pairs,
which their parameter files state" in blocks.md. The measurements below, but for As
built's, are of `main` at e3aa89c, made by a scratch spike that the
[appendix](#appendix-the-spike) describes.

## As built

- **Places** (step 2) are `Block.places`, which the runner gives the
  block under test, a sweep's included, when a simulation first asks:
  before layout from the drawn cell (`places.drawn`), after it from the
  extracted netlist (`places.extracted`). The extraction writes each
  transistor's point from Magic's `.res.ext` file into the netlist, as a
  comment line (`* ledare: device X4 at -9820 17420`), not in a file
  beside it, and the spec's process, which draws the cell anyway, finds
  each point's channel. A device in no channel, two in one, one of other
  nets than its channel's, one without a point and a channel without a
  device are errors; every block's post-layout spec test checks them
  (its `Places` case), and `check_test` on extractions of fingers,
  multipliers and placed blocks.
- **The gradient in the netlist** (step 3) is as proposed for the
  threshold, a source in series with each finger's gate. For the current
  factor it departs: the finger's instance multiplier `m` is scaled by
  1 - b, rather than a source of 0 V at its drain and a current-controlled
  source across its channel. At DC the two agree, the OTA's figures
  within 0.0001 µV per %/mm. But in a transient the drain's current that
  the source senses includes its charging current, of which the
  current-controlled source takes b too, from the drain to the source:
  before layout on gf180mcuD, the StrongARM's and the double tail's NMOS
  figures per %/mm were 7.4 and 5.3 µV sensed at the drain, 23.9 and
  27.8 µV at the source, and are 6.9 and 3.7 µV with the multiplier. The
  multiplier scales the finger's charges with its current, as its width
  or its oxide's capacitance would, a mobility's gradient would not; but
  it adds no path between the finger's terminals. Neither PDK's mismatch
  counts `m` (GF180MCU counts `par`, SKY130 `mult`), so a finger keeps
  the mismatch that it draws in a Monte Carlo sample, and an extracted
  netlist's samples keep theirs. But a schematic's device of several
  fingers, written a finger at a time under a gradient, draws a mismatch
  per finger, of the same statistics but other values, and so do the
  devices named after it, as ngspice draws them in the order of the
  instances' names: under a gradient, such a schematic's sample is
  another sample. Each PDK's conformance test checks the gate sources,
  the multiplier at the same terminal voltages, Monte Carlo samples of
  one-finger devices with both, and a device written a finger at a time
  against it written whole (within 1e-6).
- **Internal names** for fingers, gate nodes and gate sources are
  allocated against the module's existing names, ignoring case as SPICE
  does, with numbered suffixes only where needed. Thus a legal net such
  as `XMN_f0_gradient_gate` cannot become the generated gate node too.
- **Declared gradient measurements** (step 4) use `Gradients(...)` in
  `@spec(benches=...)`, in `ic/ledare/spec/spec.py`. The check receives
  `BenchSamples` in the sixteen cases' stable order, and
  `gradient_sensitivity` reduces their measurements to `Sensitivity`
  per parameter: each polarity's (x, y) and `worst`, the sum of the
  polarities' lengths. This preserves the original `per_gradient`
  calculation; solver work is now declared before checks run and cached
  in separate Bazel actions. See [Declared bench measurements](../../simulations.md).
- **The low-offset OTA** (step 5) assumes 10 mV/mm of threshold and
  1 %/mm of current factor, and lets the offset from each be a tenth of
  its budget for mismatch, on top of the random offset, so both together
  add at most a fifth to it: the example limits of the sensitivity check
  below, 32.2 µm and 322 µV per %/mm on GF180MCU, 17.6 µm and 176 µV
  per %/mm on SKY130. Its README compares the quads with the plain pair,
  as measured by the spec's test, which match the spike's figures: the
  plain pair 23.37 µm (GF180MCU) and 139.20 µm (SKY130) before layout,
  23.36 and 139.11 µm after; the quads 0.023 and 0.050 µm before layout,
  0.025 and 0.056 µm after. `ota_gradient_test` checks that the plain
  picture's figures before layout are at least 100 times the quads':
  they are 1000 and 2800 times for the threshold, 260 and 2350 for the
  current factor. The other pictures of the spike have no test.
- **The assumed gradients** (step 5) are one statement,
  `ic/blocks/process.py`, per PDK, which every spec reads, the
  low-offset OTA's too, rather than each spec's own beside its limit, as
  this proposal had it: they are an assumption about the process, which
  the blocks of one die share. Each spec lets each gradient's change be
  a tenth of its budget for the random change at 3 sigma, as the
  low-offset OTA's does, on top of the random change, which its Monte
  Carlo test still bounds by the whole budget. `gradient_sensitivities`
  reduces several quantities from the same sixteen cases: the mirror
  bank's four outputs' ratios.
- **The other blocks** (step 5): the preamplifier's offset from its sweep,
  the folded cascode's from its follower's operating point, the
  comparators' from where their regeneration starts (below), and each of
  the mirror bank's ratios. With the picture drawn and the other one
  (the plain picture where a block draws common centroids, scratch
  layouts with each pair's halves on their own sides; the quad where it
  draws a plain pair, which the comparators' parameters offer), after
  layout, sky130A / gf180mcuD, a µm being a µV of offset per mV/mm:

  | Block | Limits: threshold; current factor | Drawn | The other picture |
  |---|---|---|---|
  | Preamplifier (the quad) | - / 150 µm; 1.5 mV per %/mm | - / 0.398 µm; 1.18 µV per %/mm | Plain: - / 4.08 µm; 3.89 µV per %/mm |
  | StrongARM (plain) | 300 µm; 3 mV per %/mm | 4.71 / 6.34 µm; 2.10 / 10.0 µV per %/mm | The quad: 0.088 µm; 0.24 µV per %/mm / can't be drawn |
  | Double tail (plain) | 300 µm; 3 mV per %/mm | 4.00 / 6.92 µm; 1.02 / 9.64 µV per %/mm | The quad: 0.238 / 1.34 µm; 0.94 / 11.7 µV per %/mm |
  | Folded cascode (common centroids) | - / 165 µm; 1.65 mV per %/mm | - / 0.211 µm; 0.206 µV per %/mm | Plain: - / 50.7 µm; 54.1 µV per %/mm |
  | Mirror bank (common centroid), ppm of a ratio's weight | 300 ppm per mV/mm; 3000 ppm per %/mm | 0.027 / 0.018; 0.049 / 0.061 | Units together: 155 / 110; 166 / 171 |

  Every limit passes for the parameter files' pictures, by a factor of
  40 or more. Of the other pictures, only the low-offset OTA's plain pair
  fails, on sky130A; the folded cascode's and the mirror bank's plain
  pictures pass by 1.9 to 3.3 times, the preamplifier's and the
  comparators' plain pairs by 37 to 75. So at the gradients assumed, only
  the low-offset OTA's spec needs its common centroids; the others keep
  theirs because their groups are precise, which the matching test holds
  them to. Each block's README has the parts, before layout too.
- **The comparators' offset** is found from where their regeneration
  starts (`regeneration_offset` in their benches, from
  `analysis.regeneration_offset`), as the probe below found it, rather
  than by their specs' step search, good to 2 mV: from three cycles,
  first 10 mV apart about zero, which find an offset within 10 mV of it,
  then a millivolt apart about what they found, until it is within
  50 µV of their middle, each read when the first of them reaches a
  twentieth of the supply. Under each polarity's threshold and
  current-factor reference gradients along x, it moves as the
  input at which the decisions change does, which a scratch probe found by
  bisection to 0.03 µV: within 0.3 % of the NMOS's threshold figure,
  0.005 µm of the PMOS's and 0.08 µV per %/mm of the current factor's.
  Each block's bench test checks that under those gradients, and with a
  source of 5 mV at an input's gate, the decisions change within a
  microvolt of it, which bounds a threshold figure's error by 0.1 µm, and
  that the NMOS's threshold gradient moves it 20 µV or more. Read later,
  at a fifth of the supply, the figures fell 0.9 to 3.5 % short, as the
  latch saturates. It isn't a Monte Carlo sample's offset: the latches'
  own mismatch acts later than it reads, and the decisions of eight
  samples tried changed 5 to 124 µV from it.

### The comparators' quads, and their choice

The StrongARM's and the double tail's specs measure their offset per unit
of gradient (`test_gradient`) from where the regeneration starts (above),
at tt, 27 °C and the nominal supply, at the common mode at which each
spec measures its offset (0.5 and 0.6 of the supply), as the probe of
!59 did before it was built into their benches. Their parameters offered
the quads (`input_pair`, `quad_crossings`), which their rows-engine
layouts drew until they were removed; the StrongARM's can't be
drawn on GF180MCU at its six multipliers, which four places can't split
evenly. Worst over the direction, the sum of the polarities' worsts,
before / after layout, of the plain pairs drawn and the quads crossing
below them (between the quad's rows, the same within 2 %; above the
rows, up to a fifth more after layout):

| Block and picture | PDK | Cell | Threshold (µm) | Current factor (µV per %/mm) |
|---|---|---|---|---|
| StrongARM, the plain pair | GF180MCU | 13.5 × 19.1 µm | 6.38 / 6.34 | 9.76 / 10.00 |
| StrongARM, the plain pair | SKY130 | 9.9 × 15.7 µm | 4.73 / 4.71 | 1.74 / 2.10 |
| StrongARM, the quad | SKY130 | 12.0 × 26.7 µm | 0.087 / 0.088 | 0.32 / 0.24 |
| Double tail, the plain pair | GF180MCU | 12.3 × 21.9 µm | 6.94 / 6.92 | 8.49 / 9.64 |
| Double tail, the quad | GF180MCU | 15.1 × 39.1 µm | 1.09 / 1.34 | 10.55 / 11.69 |
| Double tail, the plain pair | SKY130 | 10.8 × 20.7 µm | 3.97 / 4.00 | 1.08 / 1.02 |
| Double tail, the quad | SKY130 | 15.8 × 35.4 µm | 0.17 / 0.24 | 0.82 / 0.94 |

- The plain pairs' parts are their centroids' distances, as in the OTA.
  What the quads leave is the latches' and the switches', single devices
  each on its own side of the axis, which their levels (moderate) and
  their pictures leave plain. So the quads' threshold figures are 2 %
  (the StrongARM) and 4 to 16 % before layout, 6 to 19 % after it (the
  double tail) of the plain pictures', not the OTA's thousandth.
- For the current factor, a clocked comparator's latch and switches
  count about as much as its pair: the double tail's NMOS switches and
  latch are 0.4 to 0.6 of its pair's part, of the other sign, so its
  quad, which leaves them whole, buys little or nothing: on GF180MCU it
  gives more than the plain pair (10.55 against 8.49 µV per %/mm before
  layout, 11.69 against 9.64 after), on SKY130 a little less (0.82
  against 1.08 before layout, 0.94 against 1.02 after). That is as the
  netlist models a current factor's gradient, by the fingers'
  multipliers, which scale their charges with their currents, as a
  gradient of width or of the oxide's capacitance would; a clocked
  comparator's offset depends on its nodes' charges too, which a
  gradient of mobility alone would leave as they are, so for one the
  latches' and the switches' parts could weigh otherwise, which nothing
  here measures.
- At the gradients that every spec assumes (`ic/blocks/process.py`,
  10 mV/mm and 1 %/mm), the plain pairs take at most 2.3 % of their
  limits, 300 µm and 3 mV per %/mm, a tenth of their 30 mV budget each;
  for them to fail, a spec would have to assume about 430 to 750 mV/mm.
- A sweep of each over `input_pair` and `quad_crossings`, through layout
  and the spec after it, weighed what the quads cost: next to them, they
  decide 3 to 11 % later, take 7 to 27 % more energy, and are 1.4 to 2.5
  times the plain pairs' cells, over the area limits (on GF180MCU the
  StrongARM's at eight multipliers); on SKY130 the double tail's fails its
  decisions at twice as many conditions as the plain pair, its precharge
  and its energy limit. The StrongARM's kicks back less on SKY130 (460
  rather than 643 µV), the double tail's 1.5 to 1.7 times as much. So
  the parameter files state the plain pairs, and no quad wins on either
  PDK: decisions/blocks.md, "The comparators keep their plain input pairs", and
  the READMEs' "Plain pair or quad".
- The offset from the regeneration's start resolves what a step search
  can't: the schematics' offsets without mismatch are within 0.1 µV of
  zero, and the extracted netlists' 23 to 253 µV, which the specs' step
  searches see to 2 mV. Under a gradient it moves as the decisions'
  threshold does, within 0.3 % (As built, above). Linear in the gradient
  as the OTA's offset is, it gives each figure along y within 0.015 µV
  per %/mm of zero, where only common shifts act.
- The current factor's multiplier gives the same figures before and
  after layout, within the wiring's part (the StrongARM's drawn pair's
  NMOS figure on GF180MCU, -6.87 and -7.60 µV per %/mm); the
  current-controlled source of the spike gave the double tail's quad
  8.06 µV per %/mm along y after layout, where the multiplier gives
  0.006, from charging currents that the source carries between the
  fingers' terminals.

## Summary

Common centroids, interdigitation and cross-coupled quads are drawn to
cancel gradients across the die: a threshold voltage and a current factor
that change steadily with position, from the oxide's thickness, the
doping, mechanical stress or the temperature, so that devices far apart
differ systematically. Before this work Ledare had no gradient model.
On GF180MCU the low-offset OTA's spec, its Monte Carlo samples and the
symmetry test passed the base OTA's plain pair at its sizes as well as
its quads
(`ic/blocks/ota/README.md`, finding 10), and a search that varies the
picture would drop the quads, which cost wiring
([concepts.md](../../concepts.md#where-layout-is-going-techniques-stated-not-drawn)).
The PDKs publish no gradients. But for small gradients the offset is
approximately linear, so a reference gradient measures a layout's
offset per unit of gradient and compares layouts without knowing the
real size. [Published measurements](#published-measurements) provide
process- and package-specific evidence for the scale, without calibrating
either supported PDK.

Ledare now provides:

- **The places of the fingers.** Where each MOSFET finger of a block is:
  before layout from its drawn cell, after it from Magic's extraction,
  which keeps every finger as a device of its own and says where each
  is.
- **A gradient in simulation.** Each finger's gate voltage shifted in
  proportion to its place along a direction, by a source in series with
  its gate, which acts as a shift of its threshold voltage; or its
  current scaled by its instance multiplier, which acts as a change of
  its current factor and charges. Both work on both PDKs and preserve a
  finger's mismatch draw; splitting a schematic's multi-finger device
  changes its sample's draws, as [As built](#as-built) explains. NMOS
  and PMOS get gradients of their own.
- **Declared gradient measurements in specs.** A measurement's change
  per unit of gradient, of threshold and of current factor, worst over
  the direction, from sixteen simulations (each parameter and polarity
  along x and along y, each way), declared with `Gradients(...)`. The spec
  states its limits; sweeps and datasheets show them as they show every
  expectation.
- **Independent geometric matching requirements.** For a matched group
  of unit fingers, the members' difference of threshold, or of current
  factor, per unit of gradient is the distance between their centroids,
  which the matching checks already bound. What that difference does to
  the block's offset depends on the circuit, so a bound on it is the
  spec's.

The spike measured the low-offset OTA's sizes on both PDKs in five
pictures: the base OTA's plain pair; the pair and the load interdigitated
about the axis in two places a member (`M1 M2 | M1 M2`, the pair's 4 or
8 fingers a place), and at two fingers a place, the finest that keeps
the pair's diffusion shared (`M1 M2 M1 M2 | M1 M2 M1 M2` on GF180MCU);
each as a common centroid in one row (ABBA BAAB); and the quads:

- The extracted netlists have a device per finger (30 on GF180MCU, 70 on
  SKY130), and Magic's `.res.ext` file gives each a point of its channel
  and the nodes that name it in the netlist. In all ten layouts, every
  extracted device fell in one drawn channel, of the device with its
  nets.
- `delvto` on a MOSFET's subcircuit instance is ignored, without a
  warning, on both PDKs. `alter` reaches the BSIM4 instance inside each
  PDK's subcircuit, but on GF180MCU it replaces the threshold mismatch
  that the subcircuit draws, so Monte Carlo samples lose it. A source in
  series with the gate works on both PDKs, leaves the samples as they
  were, and differs from `delvto` by 0.8 to 3.6 % on the pairs' figures.
  A source of 0 V in series with the channel, which senses its current,
  and a current-controlled source across it scale the current, and leave
  the samples as they were too.
- The offset per unit of threshold gradient, worst over the direction, is
  16.9 (GF180MCU) and 28.9 µm (SKY130) for the plain pair, 8.4 and
  14.4 µm interdigitated in two places a member, 3.4 and 3.6 µm at two
  fingers a place, and at most 0.06 µm for the one-row common centroid
  and the quads. What the quads leave, and GF180MCU's one-row centroid,
  is mostly what a common shift of the load's thresholds does to the
  systematic offset, not a mismatch; on SKY130 the one-row centroid's
  wiring along its 170 µm rows, a mismatch, adds about as much. (A µm is
  a µV of offset per mV/mm of gradient.)
- A gradient of current factor counts the load as much as the pair: per
  %/mm along x, the plain picture's pair gives 12.0 µV (GF180MCU) and
  41.2 µV (SKY130) of offset and its load 15.6 and 41.3 µV, in proportion
  to their centroids' distances, where for the threshold the load counts
  its transconductance over the pair's, 0.12 and 0.65, of its distance.
  So a figure of threshold alone would value a common centroid of
  GF180MCU's load at an eighth of what it buys against a gradient of
  current factor.
- It is linear: at 10 mV/mm, two directions predict the 22 others within
  0.0001 µm, from 1 to 100 mV/mm the pairs' threshold figures change by
  0.09 % at most, and from 0.1 to 10 %/mm the current factor's by
  0.0001 µV per %/mm. Places from the drawn cell, on the schematic split
  into fingers, give the plain and interdigitated pairs' figures within
  0.8 % of the extracted netlist's (see "Places from the drawn cell"
  below; as built, the OTA's quads' are 2 to 10 % below them).
- With one gradient for both polarities, the load's part cancels part of
  the pair's: on SKY130 the plain pair's 84.0 µm and the load's 55.1 µm
  leave 28.9 µm, and of the current factor's 41.2 and 41.3 µV per %/mm,
  0.08 µV. The polarities' dopings, wells and responses to stress differ,
  so each gets a gradient of its own, and the worst is the sum of the two
  polarities' worsts: 23.4 and 139.1 µm for the plain pair, 0.025 and
  0.056 µm for the quads; 27.6 and 82.5 µV per %/mm for the plain pair,
  0.11 and 0.04 for the quads. A temperature gradient is neither: it
  moves each device's gate voltage by a coefficient of its own, whose
  size and sign depend on its current density and length.
- At 1 mV/mm, which the double tail's README calls large, the plain
  pair's offset is at most 23 µV on GF180MCU and 139 µV on SKY130,
  against 3-sigma random offsets after layout of 2.03 and 1.51 mV (the
  quads'; the plain pair's own on GF180MCU is 2.35 mV). If the two add,
  it takes SKY130's whole margin to the limit, 1.76 mV, at 1.8 mV/mm, a
  margin of 0.25 mV that another layout's random draws could move by
  tens of percent. So whether a search keeps the quads depends on the
  gradient that the spec assumes, which is the designer's to state;
  without a model, nothing can.

## Background

### What the techniques cancel

A linear gradient g along a direction u shifts the threshold of a finger
at r by g (r · u), or changes its current factor by that fraction. A
device of unit fingers shifts by g times its centroid's projection on u,
and a pair's two devices differ by g times the distance between their
centroids along u. So a plain pair, each half on its side of the axis,
differs by the full distance. Interdigitated (ABAB) with k fingers a
place, the pair's centroids are k pitches apart (matching.md):
about the axis with two places a member (`M1 M2 | M1 M2`), half the full
distance; at two fingers a place, the finest step at which a
source-coupled pair's places share their diffusion, two pitches. A
common centroid (a quad, or ABBA BAAB in one row) differs not at all, in
any direction. matching.md's checks measure these distances in
the drawn cell. Its dispersion rule compares the members' second moments
along x and along y, which decide what is left of a quadratic gradient's
x² and y² terms; it leaves out the xy term, which no quad of two rows
cancels.

The [DAC's first- and second-moment example](../../../../blocks/current_dac/README.md#3-equal-centroids-leave-unequal-second-moments-and-diffusion-extents)
shows this distinction in a ratioed two-dimensional array: both its
common centroid and grouped control meet the chosen linear-gradient
allocation, with much more margin for the centroid, yet the centroid's
second moments remain unequal. Its
[internal-diffusion-edge example](../../../../blocks/current_dac/README.md#1-a-centroid-does-not-determine-how-the-fingers-share-diffusion)
also shows why a first-moment check cannot replace the dummies and
diffusion-length rules. The gradient tests differentiate each signed
code error before reducing over codes and direction; differentiating a
maximum absolute error can hide its response. These findings open
[groups steps 6 to 8](../groups.md#dac-requirements-for-steps-6-to-8),
without adding a second-order gradient or edge/stress model.

### What Ledare simulates

Corners, temperatures and supplies, and Monte Carlo mismatch, drawn per
device (per finger after extraction) from its area, as the PDKs' models
give it. Those models have no dependence on a device's place. Ledare adds
that dependence when a declared condition carries a `Gradient`: places
come from the drawn cell before layout and the extraction's device-point
comments after it, and the netlister shifts each finger. Both paths are
implemented; the spike below describes how they were established.

### Why per unit of gradient

Neither PDK publishes a gradient, and a block can't know where on the die
it will be, or what will heat or stress it. But a gradient small enough
to leave the circuit at its operating point moves an offset in
proportion to it: offset = g L(u), where L is the offset per unit of
gradient. For a gradient of threshold L is a length (µV of offset per
µV/µm of gradient, or per mV/mm); for one of current factor, reports
give it in µV of offset per %/mm. L depends only on the layout and the
circuit, so it compares layouts whatever g is, and a spec can bound L
without knowing g, or bound g L for a g that it assumes. L is also
linear in u: L(θ) = L_x cos θ + L_y sin θ, so two directions give every
other, and the worst is the length of (L_x, L_y).

## The spike

### Fingers and their places

From the drawn cell (`Cell.flat`), as matching.md's implemented step 2 does:
a finger is a `diff` shape without a net; its gate is the net of the
`poly` over it; its source and drain are the nets of the `diff` beside
it; and its device is the schematic MOSFET with those nets. The spike
found every finger of the five pictures on both PDKs, as many per device
as `Layout.drawn` says, and placed each at its channel's centre.

From the extraction: the extracted netlist keeps every finger as a device
of its own on both PDKs, one per drawn channel, but says nothing of where
they are. Magic does: after `extresist`, the `.res.ext` file has a
`device` line per transistor, with a point of its channel (in Magic's
units, 5 nm here) and its terminals as the nodes of the nets' resistor
networks (`"a_n2710_6156.t0"`), which are the nodes that the netlist's
devices connect to once the nets are named (`x.t0`; `eda._named_nets`).
So each extracted device is the `.res.ext` device on its gate's node,
and its place the drawn channel around that point. In six of the ten
layouts, one device has its gate on the node that naming gives the net's
own name (`x`), and is found by its source and drain instead. In all
ten, every extracted device fell in one drawn channel, each channel had
one device, and each device had the nets of its channel's schematic
device.

LVS can't place fingers: netgen merges parallel fingers into one device,
adding their widths, and the netlist that Magic extracts for it has a
device per finger but no places either. The GDS has the drawn cell's
shapes, which Magic reads.

### Shifting the threshold of a finger

- **`delvto` on the instance** (`X4 ... nfet_03v3 ... delvto=0.01`):
  ignored on both PDKs, without a warning. Both wrap their models in
  subcircuits, and a subcircuit takes only the parameters it declares:
  SKY130's `l`, `w`, `nf`, `ad`, `as`, `pd`, `ps`, `nrd`, `nrs`, `sa`,
  `sb`, `sd` and `mult`; GF180MCU's those but `mult`, and `m`, `par` and
  `dtemp`.
- **`alter @m.xdut.x4.<instance>[delvto]`** in the control section, on
  the BSIM4 instance inside the subcircuit (`msky130_fd_pr__nfet_01v8` on
  SKY130, `m0` on GF180MCU): works on both, and is BSIM4's own threshold
  shift. But GF180MCU's subcircuits draw their threshold mismatch as that
  same `delvto` (`delvto='mis_vth*sw_stat_mismatch'`), which `alter`
  replaces: over six Monte Carlo samples of the quads, the offset was
  -1301 to +1153 µV as extracted, and 13 to 123 µV with every `delvto`
  set to 0 by `alter`, which leaves only the current factor's mismatch.
  SKY130's mismatch is in its model cards' parameters, and its samples
  were the same with `alter`.
- **A copy of GF180MCU's subcircuit with a parameter added to its
  `delvto`**: works, and equals `alter` exactly, but copies the PDK's
  code. SKY130's subcircuit holds its model cards (180 bins in 48 783
  lines for the core NMOS at tt), so it has no such copy.
- **A voltage source in series with the gate**, inside the extracted
  subcircuit (`X4 tail.t13 gr_X4 x.t11 vss.t17 ...` and `Vgr_X4 gr_X4
  inp.t3 DC -0.001`): lowers an NMOS finger's gate voltage, or raises a
  PMOS finger's, by the shift, which acts on its current as a rise of
  |Vth| does. It works on both PDKs, names nothing inside a PDK's
  subcircuit, and keeps the mismatch: the samples above, on both PDKs,
  were the same within 1 nV with sources of 0 V. It isn't BSIM4's
  threshold shift: in one finger 6 × 2 µm at 0.9 V (SKY130) and 1.2 V
  (GF180MCU) of gate voltage, 10 mV of `delvto` lowered the current by
  5.5 and 3.6 %, and 10 mV at the gate by 5.4 and 3.4 %. On the OTA's
  offset per unit of gradient, the source gives 0.8 % (GF180MCU) and
  1.3 % (SKY130) more than `delvto` for the plain pair and the pair in
  two places a member, 3.6 and 1.2 % more at two fingers a place, and up
  to 10 % less where the load's common shift decides it.

The spike uses the source. The sign convention is |Vth|: a positive shift
weakens NMOS and PMOS alike.

### Scaling the current factor of a finger

- **`mulu0` by `alter`**, BSIM4's mobility multiplier on the instance
  inside the subcircuit: GF180MCU's subcircuits draw their current
  factor's mismatch as it (`mulu0='1-mis_k*sw_stat_mismatch'`), which
  `alter` would replace as it does the threshold's, and it names the
  instance inside each PDK's subcircuit.
- **`w` on the instance**, which both PDKs' subcircuits declare: a
  finger's current is nearly proportional to it, but it also moves the
  narrow-width effects, and SKY130's models are binned by width, so a
  finger at a bin's edge could change bin.
- **A current-controlled current source across the channel**, inside the
  extracted subcircuit: a source of 0 V in series with one end of the
  finger's channel senses its current, and an F source of gain -b from
  that end to the other (`Vdr_X4 tail.t13 dr_X4 DC 0`, `Fdr_X4 tail.t13
  x.t11 Vdr_X4 -0.0001`, the device's terminal on `dr_X4`) takes b of
  it from the current between the finger's terminals, which is then
  (1 - b) times the channel's: a fall of the current factor by b at the
  same terminal voltages, its transconductance and output conductance
  included. In one finger 6 × 2 µm on GF180MCU, b = 1 % gave 0.990000 of
  the current. It works on both PDKs, names nothing inside a PDK's
  subcircuit, and keeps the mismatch: the samples above, on both PDKs,
  were the same within 1 nV with gate and channel sources of 0 V and
  gains of 0.

The spike uses the current-controlled source; as built, Ledare scales
the finger's instance multiplier instead (see [As built](#as-built)),
which gives the same figures at DC and none of the source's error in a
transient. A positive b weakens, as a
positive threshold shift does.

### Measuring

Each layout's extracted netlist, with every finger shifted by g ((r - c)
· u), c the cell's centre, at directions θ every 15° from 0 to 345°, in
the OTA's bench as a follower (`ota_bench.py`'s `_FOLLOWER`): the offset
v(inp) - v(out) at tt, 27 °C and the nominal supply. The offset per unit
of gradient is the part odd in g, (offset(θ) - offset(θ + 180°)) / 2g,
which leaves out what is second order in it. g is 10 µV/µm (10 mV/mm),
and the linearity checks repeat it at 1 and 100 µV/µm. Then, at 0° and
90°: each polarity alone; each group alone (the pair M1, M2; the load
M3, M4; the tail and bias M5, M6); `delvto` by `alter` in place of the
sources; the schematic split into one device per finger at the drawn
cell's places in place of the extracted netlist, whole and each group
alone; 1 mV on every finger of M1, and of M2, which measures the
follower's gain; and the same for the current factor, at 1 %/mm
(0.1 and 10 %/mm for linearity).

The five pictures, at the low-offset OTA's sizes (on GF180MCU the pair
48 × 2 µm in 8 fingers and the load 6 × 6 µm in 4; on SKY130 96 × 5 µm
and 100 × 5 µm, 16 fingers each). The pictures other than the quads are
scratch layout generators; all ten layouts pass LVS.

| Picture | The load's and the pair's rows | Cell, GF180MCU | Cell, SKY130 | Pair's centroids apart, GF180MCU / SKY130 |
|---|---|---|---|---|
| plain (the base OTA's) | `M3 \| M4`, `M1 \| M2` | 53.38 × 17.25 µm | 169.57 × 20.12 µm | 20.16 / 84.48 µm |
| interdigitated, two places a member | `M3 M4 \| M3 M4`, `M1 M2 \| M1 M2` | 53.38 × 20.76 µm | 169.57 × 22.78 µm | 10.08 / 42.24 µm |
| interdigitated, two fingers a place | GF180MCU: `M3 M4 \| M3 M4`, `M1 M2 M1 M2 \| M1 M2 M1 M2`; SKY130: eight places a member in each | 53.38 × 21.37 µm | 169.57 × 23.24 µm | 5.04 / 10.56 µm |
| one-row common centroid | `M3 M4 M4 M3 \| M4 M3 M3 M4`, `M1 M2 M2 M1 \| M2 M1 M1 M2` | 54.04 × 21.37 µm | 169.57 × 23.24 µm | 0 / 0 |
| quads (`ota_low_offset`) | `M3 M4 \| M3 M4` over `M4 M3 \| M4 M3`, and the pair alike | 27.96 × 36.93 µm | 85.09 × 41.56 µm | 0 / 0 |

The load's centroids are as far apart as the pair's, but on GF180MCU,
whose load has 4 fingers: 26.08 µm (plain) and 13.04 µm (both
interdigitated pictures, two fingers a place being two places a member
there).

### Results

The offset per unit of gradient, on GF180MCU / SKY130. "One gradient"
shifts every finger alike, and its worst is over the direction; the
pair's and the load's parts are each group shifted alone along x (across
the axis); "per polarity" is the worst with NMOS and PMOS shifted by
gradients of their own, the sum of the NMOS fingers' worst and the PMOS
fingers'.

Of threshold, in µm (µV per mV/mm):

| Picture | One gradient, worst | Pair along x | Load along x | Per polarity, worst |
|---|---|---|---|---|
| plain | 16.87 / 28.89 | -20.12 / -84.00 | +3.25 / +55.11 | 23.36 / 139.11 |
| interdigitated, two places a member | 8.43 / 14.40 | -10.05 / -41.89 | +1.62 / +27.48 | 11.68 / 69.37 |
| interdigitated, two fingers a place | 3.40 / 3.62 | -5.03 / -10.47 | +1.62 / +6.85 | 6.65 / 17.33 |
| one-row common centroid | 0.011 / 0.033 | -0.002 / -0.009 | 0.000 / -0.013 | 0.012 / 0.035 |
| quads | 0.023 / 0.051 | +0.003 / +0.008 | 0.000 / 0.000 | 0.025 / 0.056 |

Of current factor, in µV per %/mm:

| Picture | One gradient, worst | Pair along x | Load along x | Per polarity, worst |
|---|---|---|---|---|
| plain | 3.55 / 0.077 | -12.05 / -41.20 | +15.60 / +41.28 | 27.65 / 82.48 |
| interdigitated, two places a member | 1.78 / 0.041 | -6.02 / -20.54 | +7.80 / +20.58 | 13.82 / 41.12 |
| interdigitated, two fingers a place | 4.78 / 0.017 | -3.01 / -5.14 | +7.79 / +5.13 | 10.81 / 10.27 |
| one-row common centroid | 0.050 / 0.022 | -0.001 / -0.002 | 0.000 / -0.013 | 0.051 / 0.023 |
| quads | 0.107 / 0.035 | +0.002 / +0.005 | 0.000 / 0.000 | 0.108 / 0.036 |

- The pair's part is its centroids' distance times the follower's gain,
  A/(1 + A), as for a shift of its input: 1 mV on every finger of M1
  moves the offset 0.998074 mV on GF180MCU and 0.995467 mV on SKY130
  (on M2's, 0.998102 and 0.995840), so the distance gives 20.121 and
  84.113 µm, which the schematic split into fingers gives too. The
  extracted netlist gives 0.02 and 0.13 % less, 20.117 and 84.000 µm,
  from its wiring (SKY130's rows are 170 µm long). A figure measured
  through a bench is short of the gate voltages' difference by the
  bench's gain.
- For the threshold, the load's part is its centroids' distance times
  its transconductance over the pair's, 0.12 (GF180MCU, a long load) and
  0.65 (SKY130, a wide one), and its sign is the pair's opposite: a
  weaker M2 raises `out`, and a weaker M4 lowers it. So with one gradient
  the two cancel in part.
- For the current factor, the pair's and the load's parts are each their
  distance times the pair's I_D/g_m (about 60 mV on GF180MCU and 49 mV
  on SKY130, from either part): a fall of either's current factor
  changes its current by that fraction, which the pair's g_m refers to
  the input. So the load counts as much as the pair, and on GF180MCU
  more, its centroids being further apart; with one gradient the two
  cancel to 0.077 µV of 41 µV per %/mm on SKY130, where their distances
  are equal.
- The tail and bias transistors, on the axis, add at most 0.0005 µm and
  0.0005 µV per %/mm.
- What the quads leave is mostly the load's, along y: its centroid is
  11.6 µm (GF180MCU) and 10.4 µm (SKY130) above the cell's centre, so a
  gradient along y shifts both its halves alike, and a common shift of
  the load's thresholds moves the systematic offset by 1.9 and 4.5 µV
  per mV. That is no mismatch, and it depends on where the gradient's
  origin is (1 mV on every finger moves the offset 1.8 and 4.1 µV, and
  1 % off every finger's current 9.2 and 2.2 µV). Along x, the extracted
  quads leave 0.003 and 0.008 µm, where the schematic split into fingers
  leaves less than 0.0001 µm: the wiring. The one-row centroid leaves
  0.002 µm along x against 0.011 µm along y on GF180MCU, but on SKY130
  0.021 µm along x (the pair's 0.009 and the load's 0.013, where the
  schematic split leaves 0.0003 µm) against 0.025 µm along y: the wiring
  along its 170 µm rows, a mismatch, about as large as the common shift.
- Per polarity, the quads leave 1/930 (GF180MCU) and 1/2500 (SKY130) of
  the plain pair's figure for the threshold, and 1/260 and 1/2300 for
  the current factor.

### How far to trust it

- **Linearity.** From 1 to 100 µV/µm the plain and interdigitated pairs'
  threshold figures change by 0.09 % at most (SKY130's at two fingers a
  place: 3.6167, 3.6167 and 3.6137 µm). The common centroids' figures
  agree between 1 and 10 µV/µm within 0.0003 µm, but at 100 µV/µm
  SKY130's one-row centroid's figure along x is 0.052 µm rather than
  0.021 µm: shifts of ±8.5 mV along a 170 µm row reach the third order,
  which its members' third moments don't cancel (matching.md,
  compactness). The part even in g, which the odd part leaves out, is at
  most 0.006 µV at 10 µV/µm for the plain and interdigitated pairs, but
  for the quads 0.055 µV against their 0.30 µV (SKY130, at 135°); at
  100 µV/µm it was 5.5 µV against 3.0 µV. So the reference gradient is
  small, and the figure is the odd part, from both signs. The current
  factor's figures along x are the same within 0.0001 µV per %/mm at
  0.1, 1 and 10 %/mm, and their even part at 1 %/mm is at most
  0.0001 µV.
- **Two directions.** A cos θ + B sin θ, from 0° and 90°, gives every
  other direction measured within 0.0001 µm, for all ten layouts.
- **Places from the drawn cell.** The schematic split into one device per
  finger, at the drawn places, gives the plain and interdigitated pairs'
  figures within 0.04 to 0.8 % of the extracted netlists' (SKY130's
  plain pair: 29.02 against 28.89 µm), the current factor's per
  polarity within 0.5 %, and the same common shift along y for the
  common centroids. Split so, the GF180MCU schematic's offset moved by
  3 nV (57.840 against 57.837 µV).
- **Cost.** An operating point took 0.1 s on GF180MCU, 10.1 to 10.8 s on
  SKY130's extracted netlists and 6.7 to 6.8 s on its schematic split
  into fingers, of which about 6 s is loading SKY130's models. Magic's
  extraction of the quads took about a second.

### What a size of gradient would mean

The double tail's README takes 1 mV/mm as large. In the follower at tt,
from 26 to 28 °C, the pair's gate voltages move by -0.70 mV/K (GF180MCU)
and -0.53 mV/K (SKY130), the load's |Vgs| by +0.63 and -1.48 mV/K, and
the tail's and the bias's by -0.70 and -0.39 mV/K; the bias current is
ideal, so each device's current stays as it was. So a temperature
gradient of 1 K/mm, from a hot neighbour, is a gate-voltage gradient of
about that size, different for each group. Along x it gives the plain
picture 16.1 µV (GF180MCU) and -36.7 µV (SKY130) of offset, from the
groups' parts above.

| | GF180MCU | SKY130 |
|---|---|---|
| The spec's 3-sigma limit | 3.22 mV | 1.76 mV |
| 3-sigma offset after layout, of the quads (README, Results) | 2.03 mV | 1.51 mV |
| 3-sigma offset after layout, of the plain pair (finding 10) | 2.35 mV | not measured |
| Plain pair, per polarity, at 1 mV/mm | 23 µV | 139 µV |
| Quads, per polarity, at 1 mV/mm | 0.025 µV | 0.056 µV |
| Gradient at which the plain pair's offset takes the margin left by the quads' random offset, if they add | 51 mV/mm | 1.8 mV/mm |
| The same, from the plain pair's own random offset | 37 mV/mm | – |

The random offsets after layout are each layout's draws as much as its
matching: on GF180MCU the pictures tried gave 1.98 to 2.73 mV from the
same 2.26 mV before layout (finding 10). So SKY130's margin of 0.25 mV,
and the 1.8 mV/mm from it, could move by tens of percent with another
layout's draws. At 1 mV/mm the quads buy the low-offset OTA about 9 % of
its 3-sigma random offset on SKY130 and about 1 % on GF180MCU, and the
plain pair's area (921 against 1033 µm² on GF180MCU) and wiring
(finding 10) would win a search that weighs them. That is a fair verdict
for a gradient that small; the quads earn their wiring where gradients
are larger or unknown, and only the spec can say which it assumes. Nor
does any PDK give a gradient of current factor; per %/mm, the plain
pair's per-polarity figure is 27.6 µV (GF180MCU) and 82.5 µV (SKY130),
the quads' 0.11 and 0.04 µV.

## How it becomes part of Ledare

The following describes the current implementation. The spike above is
historical, including its current-controlled source; Ledare uses instance
multipliers instead.

### A spec condition and a check, for different things

concepts.md asks of each technique a check that the layout does it and
something that rewards it. For common centroids, interdigitation and
quads:

- **The check** is matching.md's: its geometric checks read the
  drawn cell in seconds and say whether a group is a common centroid,
  interdigitated or side by side. For a gradient of threshold or of
  current factor they measure the members' difference exactly (the
  distance between their centroids), so a gradient adds nothing to them.
  What they can't say is what that difference does to the block: the
  load's centroids, as far apart as the pair's, count 0.12 (GF180MCU)
  and 0.65 (SKY130) of their distance in the offset for the threshold,
  and as much as the pair's for the current factor, which only the
  circuit knows.
- **The reward** is the gradient as a condition of the spec: a test
  measures its own quantity under gradients, before and after layout,
  and bounds what it gets per unit of gradient. The spec's report, its
  datasheet, sweeps and a search then see what a quad buys in the spec's
  terms, beside what it costs.

### Places

A block under test carries the places of its MOSFETs' fingers: for each,
its device (and in an extracted netlist its SPICE instance), its
polarity, and the centre of its channel in the cell, in nm. They aren't
part of the circuit, as `Block.origin` isn't, so a module's name and the
golden hashes don't change, and the circuit doesn't depend on its
layout.

- **Before layout**, the framework draws the block's layout in process
  (`LayoutGenerator.draw`, as the golden test does, without PDK files)
  and recognises its fingers (matching.md's step 2). A block
  without a layout generator has no places, and a gradient test fails on
  it, saying so.
- **After layout**, extraction writes each device's point from Magic's
  `.res.ext` into the netlist as a `* ledare: device ... at ...` comment.
  `places.extracted` matches it to the drawn channel and uses the
  channel's centre. Missing points or devices, duplicate devices in a
  channel and mismatched nets are errors naming them. Every post-layout
  spec checks this correspondence, even without a gradient test.
- **Dummies** are checked against their drawn channels and nets after
  extraction, but excluded from the gradient's places: the schematic
  has no dummy devices, and the extracted ones stay off.
- **Blocks of blocks**: the places are the flat cell's (`Cell.flat` gives
  each finger's path). The extracted netlist is flat already. Before
  layout, instances of one module are at different places, so under a
  gradient the netlister writes a subcircuit per instance.

### The gradient in the netlist

A condition may carry a gradient: a parameter (threshold or current
factor), a polarity (NMOS or PMOS), a direction and a size (in V/m, or a
fraction per metre), about the cell's centre. Its simulator gives each
finger of that polarity, for the threshold, a source in series with its
gate, of the size times its place's distance from the centre along the
direction (lowering an NMOS gate, raising a PMOS one); for the current
factor, its instance multiplier times one minus the size times that
distance. The multiplier scales charges too; it is not a mobility-only
model. In an extracted
module it edits the device lines, as the spike does; in a schematic
module it writes each MOSFET as one device per finger (the finger's
width, `nf=1`, the junctions shared evenly), each with its sources.
Without a gradient, this transformation leaves the netlist unchanged.

### `per_gradient`

This was the original API name. Its current replacement declares the
measurement and reduces prepared results:

```python
from ic.blocks import process
from ic.blocks.ota.ota_bench import OtaBench
from ic.ledare.spec.conditions import Condition
from ic.ledare.spec.spec import (
    BenchSamples,
    Gradients,
    expect,
    gradient_sensitivity,
    spec,
)


# In a Spec whose _bench factory returns an OtaBench:
@spec(benches=(Gradients((_bench, OtaBench.offset.call())),))
def test_gradient(self, condition: Condition, benches: BenchSamples[OtaBench]) -> None:
    gradient = gradient_sensitivity([bench.offset() for bench in benches])
    budget = _GRADIENT_SHARE * _MAX_OFFSET_3SIGMA
    expect(
        gradient.threshold.worst, "offset_per_threshold_gradient", "m"
    ).at_most(budget / process.THRESHOLD_GRADIENT_V_PER_M[self.pdk.name])
    expect(
        gradient.current_factor.worst,
        "offset_per_current_factor_gradient",
        "V/(%/mm)",
    ).at_most(budget / process.CURRENT_FACTOR_GRADIENT_PERCENT_PER_MM[self.pdk.name])
```

Here the offset budget is in volts; the low-offset OTA's actual spec
converts its relative reference-voltage budget to volts first.
`Gradients(declaration)` prepares sixteen conditions, each
parameter and polarity along x and along y, at ±10 µV/µm of threshold or
±1 %/mm of current factor. `gradient_sensitivity` returns
for each parameter each polarity's (L_x, L_y), the odd parts, and
`worst`, the sum of the two polarities' lengths. A measurement in volts
gives, for the threshold, V per V/m, a length, which reports print in
µm, and for the current factor V per %/mm, which they print in µV per
%/mm. `gradient_sensitivities` reduces keyed measurements from those same
cases. `BenchSamples.gradient` and `.gradients` offer the same reductions.
The declaration requires sixteen measurement cases, against the 100
that the low-offset OTA's Monte Carlo test takes. Bazel shares identical
complete solver sessions across declarations, independently of check
sharding; the checks themselves run no solver. See
[Declared bench measurements](../../simulations.md) for the execution model.

The reference sizes above control finite-difference precision; the
physical assumptions in `ic/blocks/process.py` control the limits.
They have the same numerical values today but different roles. Changing
an assumed physical gradient does not require changing the reference
used to measure sensitivity.

- **Why 10 µV/µm, 1 %/mm and both signs**: small enough that SKY130's
  one-row centroid's third order stays out (above), and large enough that
  ngspice's convergence doesn't show: the quads' 0.0028 µm on GF180MCU
  was the same to 0.0001 µm at 1, 10 and 100 µV/µm, 0.1 nV at 1 µV/µm,
  and the current factor's figures (GF180MCU's quads: 0.0022 µV per
  %/mm along x) the same to 0.0001 µV per %/mm from 0.1 to 10 %/mm.
  Both signs remove the second order, which for the quads' threshold at
  10 µV/µm is a fifth of what they leave.
- **Why per polarity**: one gradient for both lets the pair's part and
  the load's cancel by the convention's accident (SKY130's plain pair:
  84.0 and 55.1 µm leave 28.9; of the current factor's 41.2 and 41.3 µV
  per %/mm, 0.08), and the polarities' gradients needn't be alike: their
  dopings and wells differ, and stress changes electrons' and holes'
  mobilities by different amounts, in some directions of opposite sign.
  Taking the sum of their worsts is the worst case for any two gradients
  up to the size. It isn't one for a temperature gradient, which moves
  each device by a coefficient of its own ("What it can't capture").
- **The limit** is the spec's, from its budget and the gradient it
  assumes. For example, a tenth of the low-offset OTA's offset budget for
  threshold gradients up to 10 mV/mm is 32.2 µm on GF180MCU and 17.6 µm
  on SKY130: the plain pair (23.4, 139.1 µm) would pass on GF180MCU and
  fail on SKY130, and so would the pair and load interdigitated in two
  places a member (11.7, 69.4 µm). At two fingers a place (6.6, 17.3 µm)
  they pass on both PDKs, on SKY130 by 1.5 %, and the common centroids
  pass both by far. For the plain pair to fail on GF180MCU at a tenth of
  the budget, the spec must assume more than about 14 mV/mm.

The expectations appear in the spec's report, the datasheet and a
sweep's table as any other does, so a sweep over pictures ranks them by
them, before and after layout, down to a floor. The common centroids'
figures, 0.01 to 0.06 µm and 0.02 to 0.11 µV per %/mm here, are mostly
common shifts, which depend on the gradient's origin, and on SKY130's
one-row centroid wiring. Below that floor the figures don't say which
picture matches better: the one-row centroid's 0.011 and 0.033 µm
against the quads' 0.023 and 0.051 µm come mostly from where the load's
rows are from the cell's centre. Choosing among common centroids needs
the second order, which the odd part leaves out by design (the quads
leave xy, the one-row centroid a cubic term along its row; "What it
can't capture"), and the wiring's mismatch taken apart from the common
shifts.

### The matching levels

The matching presets (`moderate_match`, `precise_match`) expand into
explicit intent requirements, checked from the drawn cell; checkers do
not infer rules from a stored level. A bound on difference per unit
of gradient for moderate and precise groups is already in them, in the
form a group allows:

- For a group of unit fingers, the members' difference of threshold, or
  of current factor, per unit of gradient, in the worst direction, is the
  distance between their centroids. Precise's common centroid (within
  10 nm along x and along y) bounds it at 0.014 µm; moderate's
  interdigitation (centroids within 0.4 of the group's extent along each
  axis) at 0.4 of the extent along each, where a pair side by side is
  half of it or more apart.
- In the block's terms, the offset per unit of gradient, the bound needs
  the bench: how much each group's difference counts (0.12 or 0.65 for
  the load's threshold here, as much as the pair's for its current
  factor) and what common shifts do (the quads' 0.02 to 0.05 µm). A
  requirement is declared in the schematic, which has no bench, so that
  bound is the spec's.

So the presets keep their geometric requirements, and a block whose
group is precise because of an offset target states that target per
unit of gradient in its spec. Whether a preset should ask for such a
test, or a bound relative to the random mismatch as the drops' rule is,
is an open question.

## What it can't capture

- **Stress at the diffusion's ends.** The STI stress of the
  length-of-diffusion effect depends on each finger's distances to its
  diffusion's ends, not on its place: matching.md's
  diffusion-length rule, and SA and SB per finger in SKY130's netlists,
  are for it. Stress from the package or the die's edge is a gradient
  across a block, and acts on MOSFETs mostly through their mobility (the
  piezoresistive effect), differently for electrons and holes: the
  current factor's gradients, one per polarity, cover it to first order,
  where the threshold's alone would cover little of it.
- **Well proximity.** It depends on a finger's distance to the well's
  edges, and neither PDK models it: matching.md's well-edge rule
  stands in.
- **Nonlinear gradients.** The figure is for linear ones. The same
  sources apply any profile, and the spike measured the second order of
  the threshold about the cell's centre, in µV of offset per µV/µm² of
  x², y² and xy. Every picture cancels x² (it is mirrored about the
  axis) and y² (each pair is in rows of its own), but for 0.4 µm² on
  GF180MCU and 9.8 µm² on SKY130, mostly the common shift that x² gives
  fingers far from the centre. The quads leave xy, 24 µm² (GF180MCU) and
  42 µm² (SKY130), as matching.md says no quad of two rows
  cancels it, where the one-row centroid leaves 0.04 µm² or less. The
  xy of the plain pair and of the two interdigitated pictures (12, 22 and
  14 µm² on GF180MCU, 486, 274 and 68 µm² on SKY130) is each group's
  linear figure times its rows' distance from the cell's centre, and
  moves with the origin. A quadratic profile has an origin and a shape
  that no PDK gives either.
- **Temperature.** Simulations are at one temperature. A temperature
  gradient moves each device's gate voltage at its current by a
  coefficient of its own: the threshold's fall with temperature and the
  overdrive's rise as the mobility falls, whose sum depends on the
  device's current density and length and changes sign at its
  zero-temperature-coefficient point (GF180MCU's long load, at a high
  overdrive, +0.63 mV/K; SKY130's wide one -1.48 mV/K; the pairs -0.70
  and -0.53 mV/K, and SKY130's tail -0.39 mV/K). So it gives each group
  a gate-voltage gradient of its own, which within one polarity can
  differ in size (SKY130's pair and tail) and in sign (a device below
  its zero-temperature-coefficient point and one above it), and groups
  of one polarity whose parts cancel under one gradient can add under
  it: the sum of the polarities' worsts is no bound for it. The gate
  sources can apply it: each finger's source is the temperature's rise
  at its place times its device's coefficient at its operating point,
  from the device's gate voltage at its current at two temperatures, as
  the spike measured the OTA's. Or a spec can bound it by the sum, over
  the matched groups and the devices outside them, of each one's worst
  shifted alone (four simulations each) times its coefficient. For the
  5T OTA the sum of the groups' worsts is the polarities' (23.36 µm for
  the plain pair on GF180MCU, 139.11 µm on SKY130), as the tail and the
  bias, its only NMOS outside the pair, sit on the axis; in the folded
  cascode or the mirror bank, groups of one polarity at different
  current densities sit apart. The heat itself, from a block's own
  devices or its neighbours, needs a thermal model.
- **Resistors and capacitors.** No gate to shift: a capacitor array or a
  divider would need a gradient of each unit's value.
- **Random mismatch** stays Monte Carlo's. A gradient's offset adds to
  each sample's; how a spec combines the two is its own.

## Steps

All five steps are complete. This is their implementation record; the
historical plan's differences are recorded below and in decisions/specs.md.

| Step | Implemented | Tests |
|---|---|---|
| 1 | Fingers from a cell: matching.md's step 2, shared | Its own |
| 2 | Places: from the drawn cell before layout; device points embedded in the extracted netlist after it | Every block's post-layout spec checks extracted devices against drawn fingers and nets; error cases, fingers, multipliers and placed blocks have framework tests |
| 3 | Gradients in conditions and netlisting: gate sources and instance multipliers; schematics split into fingers | Per-PDK conformance tests check gate shifts at fixed drain voltage/current, current scaling at equal terminal voltages, one-finger Monte Carlo draws and split-versus-whole current within 1e-6 |
| 4 | Sixteen-case sensitivity reduction, now using `Gradients` and prepared measurements; writing_a_block.md's guide | Synthetic measures: linear, with a common shift and a second order; the worst over polarities; keyed measurements |
| 5 | Gradient checks for the low-offset OTA, preamplifier, StrongARM, double tail, folded cascode and mirror bank; shared process assumptions; READMEs compare their drawn picture with its control | Both PDKs' OTA quads pass; `ota_gradient_test` requires the plain pair's sensitivities to be nonzero and at least 100 times the quads', and checks which limits the plain pair fails |

The dependency order was 1, 2, 3, 4, 5. Second-order profiles,
gradients of resistors and capacitors, and temperature gradients with
each device's coefficient remain extensions for a block that needs them.

Steps 1 to 4 are built, 2 to 4 in one MR with step 5's first part, the
low-offset OTA's gradient test, its README's comparison of the quads
with the plain pair (not of the spike's three other pictures), and
`ota_gradient_test`. Step 3's conformance test departs as the current
factor's netlist does (see [As built](#as-built)): the fingers' drains are
held at one voltage while their gates find one current, so the gain of
a diode doesn't enter, and the current factor is checked at the same
terminal voltages, and in Monte Carlo samples at 1 %/mm as well as at 0.
Step 5's other blocks came in !62: the preamplifier's, the StrongARM's,
the double tail's, the folded cascode's and the mirror bank's gradient
tests, with the gradients that every spec assumes stated once
(`ic/blocks/process.py`) and the comparators' offset from the
regeneration's start in their benches, which their bench tests check
against the decisions on either side of it. Each README compares the
picture drawn with the other one, the plain picture or the quad, and the
comparators choose their plain pairs (above).

## Rejected

**`delvto` on the instance line.** Ignored without a warning on both
PDKs, whose subcircuits declare their parameters.

**A current-controlled source across the channel, for the current
factor** (as built; this proposal had it). In a transient, the current
that the source of 0 V at the drain senses includes the drain's charging
current, b of which the current-controlled source then carries from the
drain to the source: a clocked comparator's figures moved by a factor of
three to five with the terminal sensed. The instance multiplier, scaled
by 1 - b, gives the same figures at DC.

**`alter` of each BSIM4 instance's `delvto`.** It works, and is the
models' own threshold shift, but on GF180MCU replaces the mismatch that
the subcircuit draws as the same parameter, so a gradient and Monte
Carlo can't be combined there, and it must name the instance inside each
PDK's subcircuit. It differs from the gate source by 0.8 to 3.6 % on the
pairs' figures, which ranks no layout differently.

**Copies of the PDKs' subcircuits with a threshold parameter.** It copies
PDK code that changes with the PDK, and SKY130's subcircuit holds its
model cards.

**`mulu0` by `alter`, or `w`, for the current factor.** `alter` replaces
GF180MCU's mismatch of the current factor, which its subcircuits draw as
`mulu0`, and names the instance inside each PDK's subcircuit. `w` also
moves the narrow-width effects, and SKY130's models are binned by width.

**A gradient of threshold alone.** It counts the load's difference by
its transconductance over the pair's (0.12 on GF180MCU), where a
gradient of current factor counts it as the pair's, so it would value a
common centroid of that load at an eighth of what it buys; and stress
from the package acts mostly on the current factor.

**Gradients after layout only.** The extracted netlist alone would do,
but the spec's test before layout would have nothing to measure, and
the drawn cell gives the same figures within 0.8 %.

**One gradient for NMOS and PMOS.** The pair's and the load's parts then
cancel by the convention's accident (SKY130's plain pair: 139.1 µm per
polarity, 28.9 µm with one gradient; 82.5 and 0.08 µV per %/mm for the
current factor), and the polarities' dopings, wells and responses to
stress differ.

**Gradients as random variables in Monte Carlo** (a direction and a size
per sample). It mixes an assumed distribution of gradients into the
random offset, and needs many samples to show what sixteen simulations
show, so that a layout's figure is a statistic rather than a number.

**A gradient size per PDK in its descriptor.** The PDKs publish none, and
the figure per unit of gradient needs none. A spec that assumes a size
reads the shared assumption in `ic/blocks/process.py` and states how much
of its budget that gradient may consume.

**The centroids' distance as the only measure.** It is exact for a
group's difference of threshold or of current factor and stays the
matching check, but doesn't say what a group's difference does to the
block's measurement (the load's 0.12 or 0.65 of its distance for the
threshold), or what devices outside groups do.

**A level's bound on the block's offset per unit of gradient.** A level
is declared in the schematic, which has no bench; the levels' geometric
checks are the bound that a group allows.

**A gradient over matched groups only.** A real gradient shifts every
device; here the tail and bias added at most 0.0005 µm, but a block's
devices outside groups needn't be so small a part.

## Published measurements

A literature search on 2026-10-20 found measured spatial mismatch in
other CMOS processes, but no public spatial-gradient characterization of
the SKY130 or GF180MCU core devices in the sources reviewed. The numbers
below are evidence about scale and mechanisms; they do not calibrate
`ic/blocks/process.py`.

### Distance coefficients and a deterministic gradient

The measured distance coefficients commonly appear in a pair-mismatch
model, with separation D and each transistor's channel area WL:

```text
variance(ΔVT)     = AVT² / WL + SVT² D²
variance(Δβ / β) = Aβ²  / WL + Sβ²  D²
```

Here β is the current factor, and S is a coefficient of the standard
deviation of a pair's difference, per unit of separation. A linear
deterministic gradient g instead gives ΔP = g · Δr. Moving from measured
S to a bound on |g| requires a distribution, directional convention and
coverage target; it is not a change of units alone. The A coefficients
describe local random mismatch and have different units; they cannot
substitute for S. See equations (5), (7) and (10) of the
[original Pelgrom paper](https://ewh.ieee.org/r5/denver/sscs/References/1989_10_Pelgrom.pdf).

### Measured values

- **Pelgrom, Duinmaijer and Welbers, “Matching properties of MOS
  transistors,” IEEE JSSC 24(5), 1989, pp. 1433–1439.** Table I on
  p. 1437 reports a 2.5 µm n-well process with 50 nm gate oxide. Both
  NMOS and PMOS have SVT = 4 µV/µm = **4 mV/mm = 4 V/m**, and
  Sβ = 2 × 10⁻⁶/µm = **0.2 %/mm**. These are measured distance
  coefficients, rather than worst-case gradient amplitudes.
  [Paper, Table I](https://ewh.ieee.org/r5/denver/sscs/References/1989_10_Pelgrom.pdf#page=5).
- **Bastos, Steyaert, Pergoot and Sansen, “Influence of die attachment
  on MOS transistor matching,” IEEE Transactions on Semiconductor
  Manufacturing 10(2), 1997, pp. 209–218.** The experiment uses a
  0.7 µm process, 2.2 mm square dies and 50 dies per wafer, with
  separations up to 750 µm. Section VI finds no statistically significant
  threshold degradation with distance on wafer and a weak current-factor
  distance coefficient of **0.05 %/mm**. Polyimide attachment gives
  similar results. Au–Si eutectic attachment gives **0.2 %/mm** for the
  spread in current-factor mismatch, plus a curved systematic profile
  reaching **+0.5 % for NMOS and −0.8 % for PMOS** relative mismatch.
  Those last two numbers are excursions, not gradients per millimetre;
  Section VI explicitly distinguishes their spread from a wafer-gradient
  measurement. [Paper, Section VI and Figs. 6–12](https://www.researchgate.net/publication/3283619_Influence_of_die_attachment_on_MOS_transistor_matching),
  [DOI](https://doi.org/10.1109/66.572070).

### What this supports

The current 10 V/m (10 mV/mm) and 1 %/mm assumptions are numerically
2.5 and 5 times the respective Pelgrom distance coefficients. Those
ratios are not confidence levels or evidence of a safe bound for another
process. The packaging measurements also show why a bare-wafer number
cannot cover a package-induced spatial profile by itself. Stress acts
through mobility, for which the current-factor multiplier's charge
scaling is another limitation, especially in a clocked comparator.

Keep the physical assumptions explicit until measurements for the
intended process and package support a replacement. Characterization
would need repeated devices at known two-dimensional positions, enough
device areas to separate the local random term, both polarities and the
device classes used, and multiple dies and wafers. Fitting spatial
slopes and curvature before and after packaging would then let the
design choose coverage and a gradient-error allocation. A sensitivity
per unit of gradient remains useful while that information is missing;
changing that physical allocation need not change the numerical
reference gradient used for finite differences.

## Remaining work

The original implementation has no unfinished step. The following are
extensions or policy choices, rather than prerequisites for its existing
linear-gradient checks:

- **Physical calibration:** obtain spatial measurements for the actual
  process, device class and intended package, and choose how they map to
  the spec's gradient bounds and error budget. The
  [published measurements](#published-measurements) above provide scales
  and counterexamples to transferring one process's numbers unchanged.
- **Model extensions:** second-order profiles including xy, device-specific
  temperature coefficients, resistor/capacitor value gradients, and a
  mobility-only model that does not scale charges. The current
  current-factor multiplier is not that model.
- **Interpretation and intent:** decide whether matching presets require
  a behavioral gradient test; whether separate device classes, wells or
  biases need separate gradients; and how to distinguish common shifts
  from mismatch when comparing layouts near the cancellation floor.
- **Optional retained experiments:** the spike's two interdigitated OTA
  pictures and its one-row centroid have no automated circuit comparison.
  The retained OTA regression compares the plain pair with quads. Keeping
  the other three would extend coverage, rather than finish step 5.

## Open questions

- **What gradients the specs assume, and how their offset combines with
  the random one.** Every spec now assumes one size per PDK,
  `ic/blocks/process.py`'s 10 mV/mm and 1 %/mm, and gives each gradient
  a tenth of its budget for the random offset, a share that adds the two
  in the worst case. Whether that size is right, for the threshold ten
  times what the double tail's README calls large, more near hot blocks,
  and for the current factor, which no PDK gives either; whether the two
  should add or combine as random variables do; and whether a block on a
  die's hot side or near its edge should assume more, stay open. At these
  sizes only the low-offset OTA's spec needs its quads (ic/blocks/README.md,
  "Gradients").
- **Should the precise preset ask for a gradient test?** Validation could
  require that a block with a precise group have a spec with
  `Gradients`. Or a requirement could bound the group's difference at a
  reference gradient relative to the members' random σ, as the drops'
  rule is (a tenth of σ): at 1 mV/mm the GF180MCU plain pair's 20 µV
  would pass that against its σ of about 0.76 mV, at 10 mV/mm not.
- **Gradients per polarity, or per device class, well and bias.**
  Thick-oxide devices, and PMOS in separate wells, may see other process
  gradients; and a temperature gradient is per device, its coefficient
  depending on each device's current density and length (above).
- **The second order.** An extension of `Gradients` with a curvature
  about the group's or the cell's centre; and whether precise should ask
  for a cancelled xy term, with matching.md's open question on
  the cross term of dispersion.
- **The origin.** The cell's centre makes the common centroids' figures
  0.01 to 0.06 µm and 0.02 to 0.11 µV per %/mm, mostly from common
  shifts, below which the figures don't rank pictures. Each matched
  group's shifts taken about its own centroid would remove them, but
  leave devices outside groups unshifted; a uniform shift's figure,
  reported beside the gradient's, would show them. In a parent, its
  blocks' fingers are at the parent's places, and their common shifts
  change with where they are; limits must stay well above that.

## Appendix: the spike

Scratch code, not part of this MR (`scratch/` is git-ignored), run on
`main` at e3aa89c; the MR's description has it.

- `extract_keep.py` draws a picture at the low-offset OTA's parameters,
  writes the GDS and runs `check.extract_verified` (LVS and extraction)
  in a directory it keeps, with Magic's `.ext` and `.res.ext` files.
  `pictures.py` has the two interdigitated pictures and the one-row
  common-centroid picture.
- `gradient.py` recognises the fingers in the drawn cell, matches each
  extracted device to one through `.res.ext`, and simulates the
  follower's operating point with the gate sources (or `alter`), at 24
  directions and both signs, per polarity and per group, at three sizes,
  with a common shift, with second-order profiles, with 1 mV on M1's or
  M2's fingers, and on the schematic split into fingers; then the
  current factor's sources likewise. With `--mc`, Monte Carlo samples as
  extracted, with sources of 0 V, with `alter`, and with the current
  factor's sources of gain 0; with `--tempco`, each group's gate voltage
  in the follower at 26 and 28 °C.
- `decks/` has the single-finger decks: `delvto` on the instance, by
  `alter`, at the gate, and in a copy of GF180MCU's subcircuit; and the
  current factor's F source.
