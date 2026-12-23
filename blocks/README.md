<!--
SPDX-FileCopyrightText: Lumiary AB
SPDX-License-Identifier: Apache-2.0
-->

# Blocks

Circuit blocks built with [Ledare](../docs/concepts.md). Each has a README
describing it and its spec. Supported PDKs, accepted shortfalls and omitted
simulations are declared by each target; generated qualification and sign-off
tables give the reports' verdicts. A block with a recorded post-layout failure,
no spec or omitted Monte Carlo/gradient tests cannot be used by other blocks.
The folded cascode retains its listed GF180MCU gains, offsets without mismatch
and settling shortfalls.

The user authorized a SKY130 requirement relaxation on November 18, 2026:
StrongARM and double tail share a 3 ns clock and 750 ps decision allocation,
replacing 2 ns and 500 ps. Each 1.5 ns evaluation phase leaves 750 ps for SAR
logic, and ten cycles take 30 ns inside the 50 ns conversion phase. The nominal
10 MS/s target is not inherently changed; full ADC timing remains unqualified.
Double tail's energy ceiling is now 1.60 pJ, from 1.33 pJ; StrongARM keeps
0.50375 pJ. StrongARM's tail and double tail's regeneration tail use 160 nm
channels, with the latter's dummy inheriting that length. Other sizes, routing
constructions, loads, intent and physical limits are retained. The resistor
preamp's derived bandwidth minimum is 488.075 MHz and its recovery deadline 1.5
ns; inverter, buffer and `inverter_x3` cycle at 333333333.333 Hz on SKY130.

Normal schematic and extracted specifications and physical checks pass with
these sizes and budgets, under the existing accepted shortfalls: all 198 tests
across the two comparator packages and the DAC-comparator parent pass. The
refined opposite-history regression also passes on both StrongARM layouts. The
obsolete four-track threshold and double-tail timing listings are removed. The
longer tails leave the minimum-length hot-carrier screen's applicability; this
does not establish a quantified aging margin. Four-track StrongARM and authored
double tail still omit Monte Carlo and gradients and remain unfinished. Their
READMEs preserve the older measurements as history. Extracted SKY130 results
include native diffusion stress and estimated uncovered diffusion resistance;
these simulations do not independently physically calibrate the parasitics.

| Block | What it shows |
| -- | -- |
| [inverter](inverter) | The basic structure of a block; DC and transient benches; a use's requirements as data |
| [current_mirror](current_mirror) | Monte Carlo statistics in a spec; an interdigitated layout, drawn from its stick diagram |
| [rc_lowpass](rc_lowpass) | PDK resistors and capacitors, and their layout; AC analysis |
| [voltage_divider](voltage_divider) | A generator written as code instead of a drawing; matched resistors in a row; its ratio's spread over Monte Carlo, on gf180mcuD through Ledare's estimate of the resistor mismatch that GF's models don't draw, which its results name |
| [ota](ota) | A five-transistor OTA: AC gain, and the unity-gain frequency and phase margin of its loop as a follower; offset over Monte Carlo; a mirror-symmetric layout of a circuit that isn't symmetric, with mirrored pairs |
| [ota_fast](ota#ota_fast) | The OTA sized for bandwidth into 100 fF from the same current: a variant of it (`ledare_variant`) in its package, with its own parameters and requirements, and its schematic, bench, spec and layout |
| [ota_low_offset](ota#ota_low_offset) | The OTA sized for a low offset from mismatch, as a reference buffer: 100 Monte Carlo samples, a limit on the systematic offset's drift over the supply, corners and temperatures, and on the offset per unit of a gradient across the die; the input pair and the load as cross-coupled quads |
| [strongarm](strongarm) | A clocked comparator: transient sequences, offset over Monte Carlo, and per unit of a gradient across the die from where the latch's regeneration starts; a symmetric layout with symmetric pairs; sizes found by sweeps through layout, and what the layout's wiring costs; a plain input pair chosen over a quad by a sweep that weighs both; drawn to abut its neighbours, its rails to its edges and its inputs' pins where its parameters state, so that a SAR ADC's DAC stands under it |
| [buffer](buffer) | A block built from other blocks: two inverters, with the inverter block's parameters, schematic and layout; its children, the stages, each at a target's parameters, the inverter's own and `inverter_x3`, a variant of the inverter declared in the buffer's package with the buffer's load and limits of its own there |
| [cdac](cdac) | A SAR ADC's binary-weighted capacitor array: ports that follow from parameters; DNL and INL from AC weights, with Monte Carlo; a common-centroid layout of unit capacitors |
| [dac_comparator](dac_comparator) | Without a spec yet: the two arrays of a differential DAC under the StrongARM, composed by abutment in rows of cells of its stick diagram, the left array mirrored, the inputs meeting the top plates at the seam (`meet`), each block at its own target's parameters (`children`); a block's checks but the spec's |
| [preamp](preamp) | A fully differential preamplifier for the StrongARM: differential gain and bandwidth into the comparator's input capacitance, recovery from a large input in a SAR's sequence of inputs, the outputs' common mode, offset over Monte Carlo; a cross-coupled quad input pair in a mirror-symmetric layout drawn from its stick diagram, with two pairs of nets crossing its axis, the inputs' columns over the quad's drains |
| [mirror_bank](mirror_bank) | Binary-weighted NMOS current sinks from one reference: ratios, compliance and output impedance as an output range, matching over Monte Carlo; a two-dimensional common-centroid array with native rows and dummies, routed from a picture |
| [current_dac](current_dac) | A three-bit current-steering DAC with exhaustive signed DNL/INL transfer, mismatch and linear gradients, and code updates into a defined current receiver. Its stick diagram draws a second two-dimensional source array with row-end dummies, and its measured alternatives inform future array-pattern helpers. |
| [double_tail](double_tail) | A double-tail latched comparator, the StrongARM's alternative: two clock phases, kickback into a capacitor DAC's floating top plates, dummy switches on the opposite clocks; a symmetric layout of two stages routed from stacked pictures, its latch outputs crossing the axis in an overlay that a half turn balances; beside it, the construction that its pictures were drawn from, a block of its own, `double_tail_procedural`, whose layout is a procedural layout, a script whose routes depend on the parameters |
| [folded_cascode](folded_cascode) | A folded-cascode OTA for a switched-capacitor stage in front of the SAR ADC: a spec derived from settling accuracy (gain at the ends of the output's range, settling of the stage itself); bias voltages from one current, with low-voltage cascode biases; a mirrored layout with three common centroids (the mirror load's in one row, ABBA BAAB), the load's nets twins, and an input pair in a well of its own |
| [miller_ota](miller_ota) | A two-stage Miller-compensated OTA for the folded cascode's switched-capacitor stage, with a wider output range on sky130A. Drawn from its stick diagram, a frame per variant: on gf180mcuD its matched core, its second stage in a well of its own and its compensation, frames of rows side by side; on sky130A one stack and the compensation beside it. Its spec bounds area and power by the alternative amplifier's. |
| [fd_ota](fd_ota) | The Miller OTA's fully differential sibling, for the switched-capacitor stage's fully differential form: a resistive common-mode sense and a CMFB amplifier that sets part of the first stage's tail; the outputs' common mode at DC and over Monte Carlo, and its loop's settling in the stage's step; mirrored pairs beside symmetric ones; drawn left to right from its stick diagram in five frames side by side, one subcell per frame, with the bias unmirrored and each symmetric frame's fill mirrored about its own vertical axis, including a mirrored `capacitor_units` row for the Miller capacitors |
| [fd_ota_top_to_bottom](fd_ota#top-to-bottom-layout-fd_ota_top_to_bottom) | The fully differential Miller OTA drawn top to bottom in eight frames side by side aligned at one shared horizontal axis (`align_axes`), with `bias` unmirrored on the axis and seven `mirror_y`-only subcells (no vertical axis), differential columns paired by `mirror_y(columns = {...})`, and opposite resistor taps |
| [power_switch](power_switch) | A PMOS header that gates the SAR ADC's analog domain: its drop at the domain's current, leakage while off and the gate's energy; a layout, a stick diagram, that states its supplies' wire widths and the rail's, with arrays of cuts where the wide wires meet, which its drop fails without, and ties its substrate with a row of taps |
| [buck_stage](buck_stage) | A buck converter's power stage: its switches' drops, its switch node's undershoot in each dead time and the energy that a period loses, into an inductor; the junction that the undershoot forward-biases stated (`ForwardBiased`), marked and ringed, on gf180mcuD in the I/O rules' second ring |

[docs/writing_a_block.md](../docs/writing_a_block.md) walks through a block's
files.

## Extracted wiring

These blocks are examples, which nobody tapes out, so most of their checks after
layout simulate less than all of the extracted wiring
([`pex`](../docs/writing_a_block.md#how-much-of-the-wiring-a-simulation-has)).
Don't copy that into a block for a chip, which states no `pex` and so has all of
its wiring.

| Blocks | Their `pex` |
| -- | -- |
| `inverter`, `inverter_x3`, `buffer`, `ota`, `cdac` | `"full"`, all of the wiring |
| `power_switch`, `buck_stage`, `mirror_bank` | `"reduced"`, as they are about their wires' resistance or their outputs' matching |
| `current_dac`, `resistor_preamp` | `"aggressively_reduced"`, as their specs rest on the wiring's resistance |
| `strongarm`, `strongarm_four_tracks` | `"aggressively_reduced"`, as their energy rested on the wiring's resistance until it left out the undamped edges' numerical ringing |
| The others with a spec | `"capacitance_only"` |

The three reduced levels are named in [pdks.bzl](pdks.bzl). The figures after
layout in the blocks' READMEs are of the whole extraction, unless they say
otherwise, so these checks' reports can differ from them.

## Area and power

A sweep or a search ranks variants by the spec alone, so every block's spec
bounds its area and its power (see "What the block costs" in
[writing_a_block.md](../docs/writing_a_block.md#what-the-block-costs)). Each
limit comes from the first of these that the block has:

- **A budget that its use gives.** The SAR ADC that the comparators, the
  preamplifier, the capacitor array and the folded-cascode and Miller OTAs are
  for gives two. The comparator stands on the capacitor array's top edge: the
  array joins its inputs at its bottom edge, and the SAR logic its outputs at
  the top ([strongarm](strongarm#pins)); on gf180mcuD the preamplifier stands
  between them. So each is no wider than the array's column, 37.575 µm on
  sky130A and 57.58 µm on gf180mcuD. And the array is the load of the
  switched-capacitor stage in front of the converter, whose amplifiers' specs,
  the folded cascode's and the Miller OTA's, drive 1 pF on sky130A and 2 pF on
  gf180mcuD, the array and the wiring between them, so the array's capacitance,
  with its top plate's to `vss`, is at most that load less 100 fF for the
  wiring. Both are in
  [cdac/requirements/sar_adc.bzl](cdac/requirements/sar_adc.bzl), which the
  blocks on both sides put into their requirements, and the array's spec holds
  its side too: its cell is at least as wide as the column, so that a narrower
  array fails rather than leaving the blocks above it room that it no longer
  has. The inverter's and the buffer's loads give a third: a cycle of the input
  may take twice the load's C V² from the supply, the load's and as much again
  for the block's own capacitance, the current through both transistors at each
  edge and the wiring. That is a budget, not a rule of fanout: after layout it
  holds the inverter to a fanout of at least about 1.05 on sky130A and 1.2 on
  gf180mcuD ([inverter](inverter#what-it-costs)), and a chain such as the buffer
  has more capacitance of its own than a gate ([buffer](buffer#what-it-costs)).
  And an alternative for a use gives a fourth: the Miller OTA, the folded
  cascode's alternative for the same stage, may take no more area or current
  than the folded cascode took for it on gf180mcuD when its limits were set
  (3469 µm², its rows engine's layout, and 557 µA), and on sky130A, where the
  folded cascode has no sizes, the same, for want of its own.
- **The current that the design is for**, as its README or parameter file gives
  it, with 10 % more: the OTAs' 30 µA, at which their README compares them, is
  held to 33 µA, and the preamplifier's 168 µA, the folded-cascode OTA's 560 µA,
  the mirror bank's and current DAC's 45 µA and the fully differential Miller
  OTA's 560 and 720 µA likewise.
- **Otherwise, what the block took when the limit was set**, the worst over its
  spec's conditions before and after layout, with a quarter more. No README
  gives a block the room it has in a floorplan, or the converter a power budget:
  the converter's READMEs give its clock, its resolution and its rate, but not
  what it may cost. A quarter more bounds what a variant may add: within the
  quarter it passes as the block does (twice the inverter's NMOS passed on
  gf180mcuD in the layout that set the limit), beyond it it fails. It also lets
  a change of layout code that makes a cell a little larger pass without a new
  limit: from the golden files (6fd9f52) until commit 6e86266a7 deleted the rows
  engine, no change of it moved a block's cell, and the StrongARM's own changes
  moved its cell by 16 % (its new layout) and 18 % (its pins, commit 2a727628a),
  both smaller. The limit's comment says that the limit is what the block took,
  so that a change that needs more raises it, with its reason.

The limits are the blocks' requirements (`requirements/<pdk>.txtpb`, and
`requirements/ota_fast/` and `requirements/ota_low_offset/` in the OTA's
package), with these comments, and so are `inverter_x3`'s, in the buffer's
package (`requirements/inverter_x3/`). So are the budgets that the SAR ADC gives
several of the blocks around its capacitor array, such as the column width and
the stage load (`SAR_ADC` in
[cdac/requirements/sar_adc.bzl](cdac/requirements/sar_adc.bzl), which their
BUILD files put into their requirements; see "Requirements" in
[writing_a_block.md](../docs/writing_a_block.md#requirements)).

The areas that the limits bound are the cells' bounding boxes, as a spec's
`layout().area` measures them, and the power is the worst over the spec's
conditions, before or after layout, whichever is more (a dash where a block has
no parameters for the PDK). Energies are a cycle's, or a decision's, from the
supply, and for the comparators from the clocks' drivers too. The gates' and the
comparators' energies and the RC filter's capacitance are bounded from below
too, by what physics gives (the load's C V², the capacitor's plates), so that a
measurement with the wrong sign, or a window that misses the load's charge,
fails rather than passing its budget. The specs check the blocks against their
limits. The measured areas, the bounding boxes in the committed layout goldens,
aren't in this table: `bazel run //blocks:area_table` prints them, and
`bazel run //blocks:tables -- --output=<dir>` writes them, with every block's
sign-off and
[qualification tables](../docs/writing_a_block.md#qualification-tables), which
hold its current spec results (see "Rendering the tables" in
[writing_a_block.md](../docs/writing_a_block.md#rendering-the-tables)). Power
figures, budgets and their reasons remain authored. The SKY130 power figures
below predate the 3 ns relaxation and are historical, not newly qualified
values; the limits reflect the authorized requirements. A test
(`area_table_goldens_test`) holds this table's rows to the blocks whose areas
render, in their order.

| Block | Area limit | Power, sky130A / gf180mcuD | Power limit | Where the limits come from |
| -- | -- | -- | -- | -- |
| inverter | 30.5 / 38.3 µm² | 46.6 / 181 fJ a cycle, driving 10 fF | 64.8 / 218 fJ | Power: its load, twice its C V², a budget that holds it to a fanout of about 1.05 (sky130A) and 1.2 (gf180mcuD) after layout, 2.6 and 1.6 times its width. Area: what its rows-engine layout took; it is the reference block for checking Ledare, and the buffer's first stage. |
| current_mirror | 45.8 / 65.5 µm² | 40.6 / 40.9 µA out, at 20 µA in | 50.8 / 51.1 µA | Fixed area exploration ceilings; no use gives it a floorplan. It has no supply: what it costs is its output's current, `ratio` times its input's, which the output's load draws from its supply. |
| rc_lowpass | 870 / 749 µm² | 858 / 826 fF at its input | 1.07 / 1.03 pF | What it took. It is passive: what it costs its driver is the capacitance that the driver charges. |
| voltage_divider | 93 / 67.0 µm² | 28.5 / 187 µA from `vin` | 124.5 / 280 µA | What it took when the limits were set, with M3 port columns beside its row. On sky130A, 92.68 µm² with 19 µm units and 0.48 µm strip spacing (licon.2c, npc.5 and poly.9), rounded up, decided by the user on 2026-11-02. The previous 80 µm² came from 0.21 µm spacing, which broke those rules. No use is described. |
| ota | 415 / 538 µm² | 28.7 / 30.1 µA | 33 µA | Power: the 30 µA that the README gives the three OTAs. Area: what it took. |
| ota_fast | 230 / 356 µm² | 28.3 / 31.1 µA | 33 µA | As the base OTA. |
| ota_low_offset | 4420 / 1291 µm² | 29.4 / 30.2 µA | 33 µA | As the base OTA; the README weighs the cell's width, but gives it no room. |
| strongarm | 194 / 345 µm², 37.575 / 57.58 µm wide | 0.462 / 1.72 pJ a decision | 0.504 / 1.89 pJ | Width: the array's column. Area and energy: what the rows-engine layout took when the limits were set, before GF180 adopted two tracks, gf180mcuD's area raised from 321 µm² for the rooms of DMF.5's end pads that the lowering keeps; the layout is now its stick diagram's. |
| buffer | 135 / 168 µm² | 426 / 1576 fJ a cycle, driving 100 fF | 648 / 2178 fJ | As the inverter; no use is described. |
| inverter_x3 | 35.5 / 57.9 µm² | 364 / 1297 fJ a cycle, driving 100 fF | 648 / 2178 fJ | The buffer's second stage, a variant of the inverter in the buffer's package: as the inverter, at the buffer's load. |
| cdac | 2238 / 4994 µm², at least 37.575 / 57.58 µm wide | 682 / 1782 fF, the array's with its top plate's to `vss` | 0.9 / 1.9 pF | Capacitance: the switched-capacitor stage's load, less 100 fF for the wiring. Width: the column that it gives the comparator. Area: what it took. It has no supply: switching it takes its drivers' energy, in proportion to its capacitance. |
| preamp | - / 798 µm², 57.58 µm wide | - / 168.9 µA | - / 184.8 µA | Width: the array's column. Power: the preamplifier's budget in the SAR ADC's analog domain (`SAR_ADC`), the 168 µA of its parameter file. Area: what the rows-engine layout took when the limit was set (638 µm²); the layout is now its stick diagram's. |
| mirror_bank | 2240 / 2709 µm² | 45.3 / 45.3 µA, the reference's and the outputs' | 49.5 µA | Power: the 45 µA of its parameter file. It has no supply: what it costs is the current that its parent's supply feeds it. Area: what it took. |
| current_dac | 4265 / 5072.5 µm² | 45.392 / 45.486 µA static; 0.343 / 0.873 pJ per update from the control drivers, sky130A's measured before commit 725557e22's two cuts | 49.5 µA; 9 / 16.5 pJ | Static current: the 45 µA design current plus 10 %. Drive: one extra 5 µA reference leg over a 1 µs update period at nominal supply. Area: what the rows-engine layout took when the limit was set (3412 / 4058 µm²) plus a quarter; no floorplan is assigned; the default is now its stick diagram. |
| double_tail | 279 / 339 µm², 37.575 / 57.58 µm wide | 1.313 / 3.096 pJ a decision | 1.60 / 3.69 pJ | As the StrongARM, whose place in the converter it can take; on sky130A the user authorized 1.60 pJ with the 3 ns period on 2026-11-18, following the earlier 1.33 pJ allowance for dummy switches. |
| folded_cascode | - / 4336 µm² | - / 557.3 µA | - / 616 µA | Power: the stage's amplifier's budget in the SAR ADC's analog domain (`SAR_ADC`), the 560 µA of its parameter file, what settling and slewing need. Area: what the rows-engine layout took when the limit was set (3469 µm²); the layout is now its stick diagram's, 3818 µm². |
| miller_ota | 3500 µm² | 318 / 521 µA | 560 µA, and within 20 % of its bias | The folded cascode's stage: on gf180mcuD, no more area or current than the folded cascode took for it when the limits were set (3469 µm² in its rows engine's layout, 557 µA), as neither has a floorplan or a budget of its own. On sky130A, where the folded cascode has no sizes for this stage, gf180mcuD's figures, for want of its own, the current as the stage's budget (`SAR_ADC`). |
| fd_ota | 14759 / 21602 µm² | 559 / 761 µA | 616 / 792 µA | Power: the 560 and 720 µA that the designs are for, with 10 % more (pre-layout figures). Area: what its left-to-right framed subcell layout took when the limits were set (11807 / 17281 µm²), with a quarter more; now 11807 / 15011 µm² after per-layer spacing, MP.9 MIM plates, and sky130A's M16/M10 SA/SB fix. No floorplan gives the stage room. |
| fd_ota_top_to_bottom | 17581 / 27153 µm² | 559 / 761 µA | 616 / 792 µA | Power: as `fd_ota` (shared schematic, parameters, and pre-layout spec). Area: what its top-to-bottom framed subcell layout took when the limits were set (14065 / 21722 µm²), with a quarter more; no floorplan gives the stage room. |
| power_switch | 621.5 / 480.5 µm² | 5.62 µA / 28.0 nA while off; 3.03 / 4.45 pJ a cycle of its gate | 10.6 / 8.0 µA; 3.79 / 5.54 pJ | Off current: a hundredth of the domain's current, its blocks' budgets in `SAR_ADC` (provisional on sky130A). Gate energy and area: what it took when the limits were set (497 / 384 µm², before its tap rows beyond its rows' gates). |
| buck_stage | 3182 / 6262 µm² | 88.7 / 130 pJ lost a period, at 5 mA, sky130A's with MP at 2200 µm | 110.2 / 163 pJ | Energy and area: what it took when the limits were set, with a quarter more; no use gives the converter a budget or a floorplan. On sky130A MP grew from 1800 to 2200 µm within them (2026-11-20), after the stress models (commit a2f888119, commit b9e1813c8) left 2 % of its drop's limit. |

So most limits are what the blocks took, and two things would replace them with
budgets:

- **A floorplan of the converter**, the room that it gives each block: only the
  comparators' and the preamplifier's widths come from where a block stands, and
  only the array's capacitance from what its neighbour needs.
- **A power budget for the converter**, divided among its blocks: the
  comparators' energy per decision, the preamplifier's, the folded-cascode OTA's
  and the Miller OTA's currents, and the bank's, are what the blocks took or
  were sized for, not what the converter may spend on them.

The divider, the RC filter and the current mirror have no use at all; their
limits bound what a search may add, and nothing more.

## Gradients

Common centroids, interdigitation and cross-coupled quads are drawn to cancel
gradients across the die, of threshold voltage and of current factor, which
Monte Carlo mismatch doesn't model. So the blocks whose pairs or arrays are
drawn so, or plain by choice, that
[proposals/done/gradient.md](../docs/proposals/done/gradient.md)'s step 5 lists
have a gradient test, `test_gradient` (see "Gradients across the die" in
[writing_a_block.md](../docs/writing_a_block.md#gradients-across-the-die)): the
offset, or the mirror bank's ratios, per unit of a linear gradient of each, each
polarity's own, worst over the direction, at the nominal condition, after
layout: the check before layout reads none of the layout, whose fingers' places
the gradients shift, and leaves the test to the check after layout. The Miller
OTA, which came after the step, has none yet; nor has the current mirror, whose
`M2 M1 M2` puts both transistors' centroids in the middle of its row, but which
the step didn't list: it has no use, so its limits bound only what a search may
add (see "Area and power"), and a gradient test, as cheap as the mirror bank's,
waits for a use that gives its ratio a budget. Neither PDK publishes a gradient,
and the size is an assumption about the process, not about a block, so
[process.txtpb](process.txtpb) states it once, per PDK, and every spec reads it
there: 10 mV/mm of threshold and 1 %/mm of current factor on both. Each spec
lets the change that each gradient causes be a tenth of its budget for the
random change at 3 sigma. That change adds to the random one, which the spec's
Monte Carlo test still bounds by the whole budget, so that at worst, both
gradients in their worst directions add a fifth to it.

The limits, and the figures after layout of the picture that the parameter files
draw and of the other one (the plain picture where the block draws common
centroids, the quad where it draws a plain pair), sky130A / gf180mcuD; a µm is a
µV of offset per mV/mm, and the mirror bank's figures are in ppm of a ratio's
weight, and the current DAC's in µLSB of its signed DNL/INL entries. Each
block's README has the figures before layout, of the schematic at its drawn
fingers' places, which its spec checks measured until they left the test to the
check after layout, each polarity's part and what each picture costs. The double
tail's quad column is the rows engine's layout's, since removed, the
preamplifier's plain pair a scratch layout of the rows engine's, which drew the
block until a picture replaced it, and the current DAC's grouped sources its
rows engine's layout's alternative, removed with it.

| Block | Picture drawn | Budget, 3 sigma | Limits: threshold; current factor | Drawn | The other picture | The plain picture fails above |
| -- | -- | -- | -- | -- | -- | -- |
| ota_low_offset | Quads of the pair and the load | 1.76 / 3.22 mV | 17.6 / 32.2 µm; 176 / 322 µV per %/mm | 0.060 / 0.026 µm; 0.039 / 0.117 µV per %/mm | Plain, in the quads' places, before layout: 69.6 / 11.7 µm; 41.3 / 14.2 µV per %/mm | 2.5 / 27 mV/mm |
| preamp | A quad of the pair, plain loads | - / 15 mV | - / 150 µm; - / 1.5 mV per %/mm | - / 0.372 µm; - / 1.22 µV per %/mm | Plain pair, in the rows engine's layout: - / 4.08 µm; - / 3.89 µV per %/mm | - / 370 mV/mm |
| strongarm | A plain pair | 30 mV | 300 µm; 3 mV per %/mm | 4.72 / 6.55 µm; 2.68 / 14.3 µV per %/mm | Quad, crossing below it: 0.088 µm; 0.24 µV per %/mm / can't be drawn (six multipliers) | 636 / 458 mV/mm |
| double_tail | A plain pair | 30 mV | 300 µm; 3 mV per %/mm | 4.02 / 6.93 µm; 1.03 / 10.0 µV per %/mm | Quad, crossing below it, in the rows engine's layout: 0.238 / 1.34 µm; 0.94 / 11.7 µV per %/mm | 746 / 433 mV/mm |
| folded_cascode | Common centroids of the pair, the sinks and the mirror | - / 16.5 mV | - / 165 µm; - / 1.65 mV per %/mm | - / 0.196 µm; - / 0.193 µV per %/mm | Plain pairs, in the rows engine's layout: - / 50.7 µm; - / 54.1 µV per %/mm | - / 32.5 mV/mm |
| mirror_bank | A common-centroid array | 3.5 % of a ratio | 350 ppm per mV/mm; 3500 ppm per %/mm | 0.038 / 0.011 ppm per mV/mm; 0.093 / 0.039 ppm per %/mm | Each transistor's units together: 155 / 110 ppm per mV/mm; 166 / 171 ppm per %/mm | 22.6 / 31.8 mV/mm |
| current_dac | A common-centroid source array | 0.25 LSB | 2500 µLSB per mV/mm; 25 000 µLSB per %/mm | 0.093 / 0.0069 µLSB per mV/mm; 0.10 / 0.020 µLSB per %/mm | Grouped sources, in the rows engine's layout: 281 / 223 µLSB per mV/mm; 302 / 345 µLSB per %/mm | 88.9 / 112 mV/mm |

So at the gradients assumed, only the low-offset OTA's spec needs its common
centroids, on sky130A: its budget, half an LSB of the ADC's reference, 1.76 mV
there, is the smallest, and its plain pair's centroids are the furthest apart,
42.2 µm, against 3.7 to 7 µm of the preamplifier's and the comparators'. Every
other plain picture passes: the comparators' and the preamplifier's by 37 to 75
times, the current DAC's grouped sources by 8.9 to 11.2 times, and the folded
cascode's and the mirror bank's by 1.9 to 3.3 times, the only ones whose plain
picture's offset at 10 mV/mm (0.51 mV, and 0.15 % of a ratio) is near a tenth of
their random change. The blocks that draw common centroids keep them, as their
groups are precise, which the matching test holds them to; the comparators keep
their plain pairs, as their quads would cost decision time, energy and 1.4 to
2.5 times the area, and the double tail's kickback, for microvolts (see "Plain
pair or quad" in their READMEs, and decisions/blocks.md). A gradient test costs
sixteen simulations of its measurement, the comparators' two transients each:
with four at once, under 10 s on gf180mcuD before and after layout, and 22 to 31
s on sky130A for the mirror bank, where the models take seconds to load (the
low-offset OTA's extracted netlist, of 13,266 resistors, about 150 s); the
comparators', with three at once, 80 to 95 s.
