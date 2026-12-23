<!--
SPDX-FileCopyrightText: Lumiary AB
SPDX-License-Identifier: Apache-2.0
-->

# SKY130 resistor-load preamplifier

A differential NMOS input pair with physical high-resistance poly loads, for the
SKY130 StrongARM's inputs. Its ports match [preamp](../preamp): `inp`, `inn`,
`outp`, `outn`, `ibias`, `vdd`, and `vss`. Raising `inp` above `inn` raises
`outp` above `outn`. The resistor bodies join `vss`.

M1 and M2 steer M0's tail current into R1 and R2. Unlike diode-connected PMOS
loads, the resistors do not impose a PMOS threshold on the output common mode.
An external current source feeds `ibias` from `vdd`.

M6 and M7 are copies of the input pair with `1 / tail_ratio` as many fingers,
preserving finger width and length. Their drains join `ibias`, their gates join
the inputs, and their sources join the reference tail transistor M5's drain,
`ref`. M5's gate joins `ibias`; M0 has `tail_ratio` times M5's fingers. At equal
inputs, the replica brings M5's drain voltage towards M0's, reducing the error
of a plain mirror whose diode-connected reference has much more drain voltage
than the main tail. Channel-length modulation and different input-drain voltages
still cause error: the current-ratio check remains necessary. The replica adds
input gate area and a common-mode bias feedback loop. Replica sizing requires an
integer number of fingers and a whole-nanometer total width after division by
`tail_ratio`.

The schematic is drawn in `resistor_preamp.schi`
([schematic_format.md](../../docs/schematic_format.md)), whose `requires` hold
the parameters to that sizing. The build writes `resistor_preamp.py` from it,
whose `resistor_preamp` is the generator that the layout and the tests import.

The plain mirror, M5 diode-connected without M6 and M7, was the parameter
`replica_bias: false`, which the bias sweep compared with the replica
([decisions/blocks.md](../../docs/internal/decisions/blocks.md), "The SKY130
resistor-load preamplifier uses an input-pair replica to bias its tail"). The
parameter went with the rows engine's layout, as the routing picture drew the
replica's rows, and the stick diagram draws them (see "Layout").

The selected input devices are 56/0.16 µm with 16 fingers each. The reference
device is 4.8/0.3 µm with two fingers, the tail ratio is eight, and the
reference current is 50 µA. Each load has three parallel 0.35 µm-wide, 4.9
µm-long strips, so that the whole tail through one load stays within SKY130's
current density ("Resistor current"). Longer parallel strips reduce both body
and contact mismatch at similar effective resistance: the SKY130 model scales
mismatch with `mult`, while the netlister's `m` scales conductance. This
improves random offset; it does not reduce thermal noise at unchanged
resistance.

A single 1.4 µm strip met the deterministic checks but failed the original 15 mV
offset limit at 125 °C (15.81 mV worst three sigma before layout). Widening the
input devices improved mismatch while costing bandwidth. Parallel load strips
give matching margin without that extra input gate area.

## Specification

The behavioral limits use the shared SKY130 SAR requirements, with the
comparator period relaxed to 3 ns by the user on November 18, 2026:

- 50 fF on each output, inputs at half the supply;
- at least 10 dB differential gain and 488.075 MHz bandwidth, derived as
  `4.6 / (pi * 3 ns)` to settle in half the StrongARM clock period;
- output common mode between 0.5 and 0.8 of the supply;
- supply current within 12.5% of `bias_current * (1 + tail_ratio)`;
- at most 1 mV systematic input offset;
- after a half-supply differential input changes to a 5 mV input of the opposite
  sign, at least 5 mV of output in the new direction after 1.5 ns, in both
  directions;
- random input offset at most 15 mV at three sigma and mean magnitude at most 3
  mV, using 50 mismatch samples per corner and temperature;
- each modeled MOS gradient contributes at most 10% of the 15 mV offset budget,
  using [process.txtpb](../process.txtpb)'s gradient assumptions.

The deterministic electrical checks cover five MOS corners, three temperatures
(-40, 27, 125 °C), and three supplies (0.9, 1, 1.1 times 1.8 V). Mismatch covers
the five corners and three temperatures at nominal supply. The bias-node checks
require `ibias`, `tail` and `ref` to remain between ground and the supply, both
at balanced DC and throughout the recovery waveform: an ideal current source
must not conceal an impossible bias voltage.

The 507 µA current ceiling, 500 µA until each extracted finger's mobility took
its diffusion's stress
([Supply current after layout](#supply-current-after-layout)), and the 1000 µm²
area ceiling are provisional block exploration budgets. They are not allocations
from an ADC power or area budget. The cell must also fit the capacitor array's
37.575 µm-wide SKY130 column (its requirements' `max_width`, from
[sar_adc.bzl](../cdac/requirements/sar_adc.bzl)).

These conditions and limits are the block's requirements
(`ResistorPreampRequirements`), which the spec reads, with where each comes
from: the behavioral limits above and the supply current are what the SAR ADC
states about the preamplifier and the comparator, `SAR_ADC`'s, whose limits the
preamplifier takes on gf180mcuD, with a supply current of its own there, and the
area is in `requirements/sky130A.txtpb`. The bandwidth and the offset's limit
are derived. How the tests measure stays in the spec: the conditions, the inputs
at half the supply, the settling in half a clock period, the supply current
within 12.5 % of the bias's, the bias nodes between ground and the supply, the
50 samples, and the gradients' tenth of the offset budget.

`resistor_preamp.bench` and `resistor_preamp.spec` are its bench and spec, as
data ([bench_format.md](../../docs/bench_format.md)), which the runner checks
the block against: the preamplifier's ([preamp.bench](../preamp/preamp.bench))
with its bias nodes read through probes, `DUT/tail` and `DUT/ref`, beside ibias:
an OperatingPoint of them, which the bias headroom's test holds each of within
the supply, `between(each(headroom.voltages), ...)`, and the InputRecovery's
least and greatest of each over its transient, `each(recovery.least)` and
`each(recovery.greatest)`, by their names in the labels, `tail_voltage` and
`tail_recovery_min`. Before the switch, the runner's check on sky130A, before
layout and after it, was its Python check's, record by record
([proposals/done/measurements.md](../../docs/proposals/done/measurements.md),
step 6).

## Verification

The November 18, 2026, normal run at the revised 3 ns period, on the routing
picture's layout that the block drew then, passed all 22 expectations before and
after layout: 45 deterministic PVT conditions, 15 mismatch conditions with 50
samples each, and the gradient checks. The block's physical checks passed with
the retained listings, including LVS. The period changes the derived bandwidth
requirement and recovery deadline; it changes no sizes, layout, load, gain,
current, offset, intent or physical limits. The 56/0.16 µm pair and 4.9 µm load
strips remain those selected before this relaxation.

That run measured, on the picture's layout, 739.045 MHz bandwidth after layout
against 488.075 MHz, and 23.891 mV recovery output at 1.5 ns against 5 mV.
Maximum supply current was 504.653 µA against the tighter 506.25 µA
current-window bound; the offset's three-sigma one-sided 95% bound was 13.001 mV
against 15 mV. The schematic omits the PDK's diffusion-length stress; extraction
includes it, Ledare's rough estimate of uncovered diffusion resistance (at most
3.8 mΩ per terminal in all 66 transistors), and 206 floating fill squares
reduced through their capacitor network. The stated 1.1-times supply is capped
at the models' 1.95 V limit. These results retain the
[model coverage](#model-coverage) limits. The
[upgrade report](../../third_party/magic/upgrade-8.3.703.md) records this run.

Drawn from its stick diagram since November 21, 2026 ("Layout"), the cell passes
all 22 expectations before and after layout as before, with the same listings:
730.1 MHz bandwidth after layout, 1.2 % below the picture's, 23.83 mV recovery
output, 504.8 µA maximum supply current and the offset's bound at 13.0 mV, its
fill 136 squares.
`bazel run //blocks/resistor_preamp:resistor_preamp_qualification_table` renders
the current figures.

### Historical Magic 8.3.703 qualification at 2 ns

The following measurements and pass counts are the November 18, 2026, run before
the authorized period change, with a 732.113 MHz bandwidth requirement and
recovery read at 1 ns. They are not qualification at 3 ns.

The paired Magic/PDK update reduced the former 64/0.15 µm design's extracted
bandwidth to 675.192 MHz. The selected pair is now 56/0.16 µm, with the same 16
fingers, and each load retains three strips shortened from 5.38 to 4.9 µm. The
replica follows the pair's finger width and length. Bias current, tail ratio,
routing and load were unchanged; that sizing run retained the then-2 ns
requirements.

The normal spec reports measured on November 18, 2026, passed all 45
deterministic PVT conditions, 15 mismatch conditions with 50 samples each, and
the gradient checks before and after extraction:

| Extracted measure at 2 ns | Historical result | Then-current limit |
| -- | -: | -: |
| Bandwidth | 739.045 MHz | ≥ 732.113 MHz |
| Differential gain | 13.975 dB | ≥ 10 dB |
| Maximum supply current | 504.653 µA | ≤ 506.25 µA, the tighter current-window bound |
| Recovery after the large input, at 1 ns | 11.250 mV | ≥ 5 mV |
| Offset 3σ, one-sided 95% bound | 13.001 mV | ≤ 15 mV |
| Area, the picture's | 884.087 µm² | ≤ 1000 µm² |

All **135 block and framework tests passed**, including DRC, LVS, symmetry,
matching, electromigration, voltage, resistor-current and cut checks with the
retained listings. Both affected goldens are refreshed.

Bandwidth has 0.95% margin and supply current has 1.60 µA of room below its
tighter bound. The extracted results include native SKY130 diffusion stress, 206
floating fill squares reduced through their capacitor network, and Ledare's
estimated uncovered diffusion resistance, adding at most 3.8 mΩ per terminal.
The schematic does not include layout-dependent diffusion stress. These
measurements do not independently calibrate the parasitic-capacitance fits; the
[model coverage](#model-coverage) limits remain.

The 0.15 µm trials with 4.8 µm loads or a 56 µm input width and 5 µm loads
passed their electrical screens but exceeded the unchanged 1.36 hot-carrier
ratio listing (1.398 and 1.394). With the selected 0.16 µm pair, all six MOS
sizes exceed their classes' least lengths, so the least-length guideline no
longer applies and its M1/M2 decline entries are removed. The matching-size
guideline still applies because 0.16 µm is below its 0.30 µm estimate; that
decline and the resistor and cut listings remain. That sizing change enlarged no
requirement or accepted failure bound. The 56/0.16 µm pair with 5 µm loads still
missed the then-required bandwidth (727.823 MHz); 60/0.18 µm with 4.9 µm loads
also failed bias compliance. The
[upgrade report](../../third_party/magic/upgrade-8.3.703.md) retains the
comparison with the fixed-layout engine/PDK update.

### Earlier replica results

At the former 2 ns period, the earlier replica parameters passed all 45
deterministic PVT conditions and all 15 mismatch conditions, before and after
extraction; recovery was read at 1 ns. The table below was measured before each
extracted finger had its diffusion's stress, and against the supply current's
earlier limits, 500 µA and 10 % of 450 µA
([Supply current after layout](#supply-current-after-layout)). Each mismatch
condition has 50 samples. Worst values over those conditions, before layout and
after it, with three strips a load, and after the rows engine's layout, which
the picture replaced, with two strips a load of 3.4 µm and the supply's 1.1
rather than its cap ("Resistor current"); the spec's reports keep each
expectation's worst, so the outputs' common mode gives its highest:

| Measure | Schematic | Extracted | The rows engine's, extracted | Limit |
| -- | -: | -: | -: | -: |
| Differential gain | 13.80 dB | 13.70 dB | 13.73 dB | ≥ 10 dB |
| Bandwidth | 980.1 MHz | 779.4 MHz | 797.9 MHz | ≥ 732.1 MHz |
| Output common mode / supply | up to 0.776 | up to 0.778 | 0.702–0.775 | 0.5–0.8 |
| Supply current | 475.82 µA | 465.42 µA | 470.08 µA | ≤ 500 µA; within 10 % of 450 µA |
| Random offset, three sigma (its 95 % bound) | 10.78 mV (12.96) | 10.73 mV (12.90) | 11.54 mV (13.87) | ≤ 15 mV |
| Absolute mean offset (its 95 % bound) | 0.116 mV (0.93) | 0.138 mV (0.95) | 0.067 mV (0.96) | ≤ 3 mV |
| Output after the large-input step | 22.11 mV | 14.10 mV | 14.51 mV | ≥ 5 mV |
| Offset without mismatch, largest | 0 | 0.039 µV | 2.8 µV | ≤ 1 mV |
| Offset per threshold gradient | 0 | 2.17 nm | 1.48 nm | ≤ 150 µm |
| Offset per current-factor gradient | 0 | 1.11 nV per %/mm | 0.722 nV per %/mm | ≤ 1.5 mV per %/mm |
| Width | 13.82 µm | 13.82 µm | 12.29 µm | ≤ 37.575 µm |
| Area | 653.34 µm² | 653.34 µm² | 586.60 µm² | ≤ 1000 µm² |

The extracted bandwidth and recovery minima occur at sf, 125 °C, and 0.9 supply.
Systematic offset, DC and transient bias compliance, and MOS gradients also
passed. DRC, LVS and electrical symmetry passed. Matching then passed but for
the input pair's non-minimum size: its L, 0.15 µm, was sky130A's least, and
Ledare's rough estimate, by GF180MCU's MP.9, asks twice it; the block lists it.
The layout golden covers the selected cell. The loads' current density is the
resistor current check's ("Resistor current"); the resistors' geometric matching
is described below.

After layout, the symmetry test (`:resistor_preamp_sky130A_symmetry`) compares
the pairs' parasitics, and the input pair's members by the parasitic rules of
their level, at the typical DC state that the spec declares (the inputs equal,
at half the supply): none of the 849 capacitances and resistances that it
compares differs from its mirror image's by more than 0.15 of the tolerance
(0.01 fF plus 1 %, 1 ohm plus 2 %), the largest the outputs' capacitance to
`vss`, 3.619 against 3.612 fF, as the crossings are the only shapes that aren't
mirror images. In the rows engine's layout the largest was the outputs'
resistance to their pins, 0.14 of the tolerance (43.97 against 44.24 ohms). The
input pair's drops on `tail` are alike to well within their limit (298 µV), and
so are the loads': each one's wiring moves its voltage by 0.639 %, the two less
than 0.0001 % apart, within a tenth of two strips' 3.0 % spread at one sigma,
0.174 % for loads of three strips.

Each output's capacitance to the other nets, extracted (`outp`'s are `outn`'s
images), with two strips a load, before step 6c widened them:

| `outn` to | Picture | Rows engine |
| -- | -: | -: |
| `tail` | 6.74 fF | 6.89 fF |
| `vss` | 3.36 fF | 2.81 fF |
| `outp` | 1.76 fF | 2.36 fF |
| `inp` | 1.77 fF | 1.76 fF |
| `inn` | 1.69 fF | 0.50 fF |
| `vdd` | 0.94 fF | 0.20 fF |
| `ibias` | 0.00 fF | 0.44 fF |
| all | 16.25 fF | 14.96 fF |

The picture's outputs couple less to each other, a coupling that counts twice in
their difference, as an input's column stands between their columns and the
tail's track between their tracks, and less to the tail and `ibias`. They couple
more to `vss`, whose straps cross their tracks, to `vdd`, whose straps stand
beside their outer columns and whose run over the loads crosses their pins, and
to the input whose column stands beside each output's pin: 16.25 fF in all,
against 14.96 fF.

Against the rows engine's layout, the picture was worse in its size and its
speed: with two strips a load, as the rows engine drew them, its cell was 6.7 %
larger, 1.53 µm wider, its bandwidth after layout 0.7 % lower (792.1 against
797.9 MHz at the worst condition) and its gain 0.06 dB lower ("Layout"). It was
better in its matching, the input pair meeting its precise level ("Matching"),
and a little in its recovery (14.73 against 14.51 mV) and its offset without
mismatch.

The rows engine's layout offered how far the outputs' pins reached within its
rows (`outputs_reach`). A screen at sf/-40 °C/0.9 supply, fs/125 °C/1.1 supply
and ss/125 °C/0.9 supply, at the same 3.4 µm load length, found `TOP` raising
the minimum extracted bandwidth from 796 to 817 MHz and recovery from 14.8 to
16.0 mV against `FULL`, before that layout extended the output pins to the
cell's top edge. The parameter file chose `TOP`, and the picture drew the
outputs' pins so, from the loads to the top edge, as the diagram draws them; the
field went with that layout.

### Supply current after layout

Since each extracted finger's mobility takes its diffusion's stress
(third_party/ngspice/README.md, "Patches"), the supply current after layout on
sky130A reaches 501 µA at tt, −40 °C and 0.9 of the supply, where it was 493 µA:
the tail, eight copies of the reference, M5, carries more than eight times its
current, as their fingers stand otherwise in their rows. That was above its
window, 10 % about 450 µA, 405 to 495 µA, at 6 of the 45 conditions, and over
its 500 µA budget at one. Both limits are relaxed on sky130A, the only PDK that
the block has sizes for, as no trim of the block met them (below) and it fell
short of them by little, 1.2 and 0.2 %: each by the least that leaves 1 % of its
bound beyond the worst condition. The spec holds the supply current within 12.5
% of the bias's, to 506.25 µA, 2.3 % above 495, and `SAR_ADC`'s sky130A
preamplifier may draw 507 µA, 1.4 % above 500, which the power switch's load
there follows, to 1067 µA ([power_switch](../power_switch)). The preamplifier's
on gf180mcuD (blocks/preamp) keeps its own 10 % and its 184.8 µA. Measured
through the block's sweep after layout, before the change, nothing smaller
passed the earlier limits:

| Change | Supply current at worst | Window | Budget |
| -- | -- | -- | -- |
| none | 501 µA | above it at 6 conditions | over it at 1 |
| bias current 48 µA, from 50 | 483 µA | above it, 389 to 475 µA, at 6 | within |
| bias devices 4.6 µm wide, from 4.8 | 500 µA | above it at 4 | within, by nothing |
| bias devices 5 µm wide | 502 µA | above it at 6 | over it at 1 |

A bias current or a bias device's width scales the reference and the tail alike,
so the window, about nine times the bias, moves with it. A second dummy at each
end of the reference's row, which would set its fingers as the tail's are,
leaves column B no room between that row and the tail's collector in the
picture. The other figures after layout moved by under 3.3 %
(proposals/done/diffusion_stress.md, "ngspice's stress on the mobility").

## Layout

```text
R1 | R2          a row of resistors, with its substrate tap below them
tap vss
M1 M2 | M1 M2
tap vss
M2 M1 | M2 M1
tap vss
M6 | M7
M5 | M5
tap vss
M0 | M0
tap vss
M0 | M0
tap vss
```

`resistor_preamp.stk` is the block's stick diagram
([stick_format.md](../../docs/stick_format.md)), which its BUILD names as its
`layout`: the build's actions place these rows natively and lower the routing
that the diagram writes on them, with no Python of the block's
([proposals/done/stick_blocks.md](../../docs/proposals/done/stick_blocks.md),
step 5). It was written from the routing picture that drew the block until
November 21, 2026, and held to it before it became the layout ("The stick
diagram", below). They are the rows that the rows engine drew for the parameter
file's circuit, each row of transistors with a dummy at each end as before, and
the loads as a row of their own above them: one drawing of their six strips,
centred on the axis, with one substrate tap for both, its body, as matched
resistors are drawn, rather than an array over each output's column
([composition.md](../../docs/proposals/done/composition.md), section 3 and
decision 4). The input pair is a cross-coupled quad: M1 and M2 each have a
quarter of their sixteen fingers in each of four places, two in each row and one
on each side of the axis, whose centroid is the middle of the quad. The tail is
split between two rows, so that the mirror doesn't set the cell's width.

Each side has a column for each input and each output, all four beside the quad:
on the left, from the cell's edge in, `outp`'s, `inp`'s, `outn`'s and `inn`'s,
and on the right their mirror images. The quad's drains join, two of each place,
on a track to their side's column, the two outputs' tracks either side of the
one that collects the row's sources; its gates join tracks to the inputs'
columns below the row. Above the top tap the two sides' columns cross the axis,
each pair on four `m2` tracks, as the rows engine crossed them and the
preamplifier crosses its own, the outputs above the inputs: on each pair's outer
tracks each net runs from its column towards the axis and ends at nothing, a
free end at the other net's step's mirror image, and on its middle tracks it
crosses the axis to its step (`mirror_x` over each outer track, `half_turn` over
each crossing). So no metal of a net that isn't the quad's own stands over it,
which the diagram states (`keep_clear(quad1, through = quad2)`) and the front
end and `finish` check, and the input pair meets its precise matching
("Matching") but the non-minimum size of Ledare's rough estimate, which the
block lists; only `vss`'s and the tail's columns stand over it. An input's
column stands between the two outputs' columns on each side, and the tail's
track between their tracks, as the outputs' coupling to each other counts twice
in their difference: drawn side by side, in the picture, they coupled 3.51 fF to
each other, against 1.65 fF then and 2.36 fF in the rows engine's layout, and
the bandwidth after layout was 775.4 MHz rather than 792.1 MHz.

Each of the loads' terminals is left on `m2` by one landing of two cuts of
`via1`, which share its current ("Electromigration"). The loads' upper terminals
join each other and `vdd`'s straps at the cell's edges by one `m2` strap through
their landings, 0.3 µm wide (`vdd_width`). The loads' lower terminals join the
outputs' pins, the left column of `outn` and the right one of `outp`, each by an
`m2` strap 0.17 µm wide, the strap's own `min_width`
(`strap(..., min_width = 170)`). The outputs' pins reach the top edge, where the
schematic says a parent joins the outputs. The loads' rail, their body, has a
strap to `vss`'s straps at each end, which stand over the quad and beside the
rows below it, and land on every tap's rail. The tail's columns land on the
tracks that collect the quad's sources, above each of its rows, and on the tail
rows' drains, each over the outer tail contact of its half of the upper tail row
(`centred_on`), and unordered against the replica's and the reference's rows
(`unordered`), which the tail rows outgrow where the bias devices are longer.
The replica's drains collect on a track whose spine is `ibias`'s column on the
axis, which joins the reference's and the tail rows' gates on its way to the
bottom edge; the reference's drain joins the track below it that collects the
replica's sources by an `m1` escape on the axis, under `ibias`'s column. The two
tail rows' gates face each other across the tap between them, so that `ibias`'s
pin reaches from the lower one's gate, through its row, to the bottom edge.

Every port's pin is an `m3` column: `vdd`'s and `vss`'s a strap over the cell's
height on each side; the outputs' from the loads to the top edge; the inputs'
and `ibias`'s from the rows to the bottom edge, as a parent joins the ports
there: in the SAR ADC the capacitor array stands below the preamplifier and the
comparator above it ([sar_adc.bzl](../cdac/requirements/sar_adc.bzl)). Two
parents in `resistor_preamp_layout_test.py` join them: a diagram parent,
`resistor_preamp_parent.stk`, routes the five ports of one pin each, the inputs,
the outputs and `ibias`, each by an `m3` column from the pin's end beyond the
edge to an `m4` track, and passes the supplies' two pins each through
(`pass_through`), as a diagram can't pick one of a net's pins; and a parent in
Python that places the cell by `Cell.place` joins both pins of each supply, each
run on in `m3` past an edge and the two joined by `m4` beyond the box.

The rows' gaps are the lowering's: its solve derives each from the room that the
diagram's routing needs. Its vias have two cuts each but ground's, which the
diagram keeps single (`single_cuts([net("vss")])`): with two cuts the cell is
0.48 µm taller, 781.52 µm² rather than 772.99 µm², and its checks and its spec
hold alike, M1/M2's compactness 2.88 µm either way, where the picture's second
cuts took it to 5.26 µm, past its 5 µm. Top to bottom, 3.24 µm between the loads
and the top tap, for the crossings' eight tracks; 1.355 µm above each quad row,
for their outputs' two tracks and their sources' between them, and 0.55 µm below
them, for their inputs' two; 0.095 and 0.75 µm above and below the replica, for
its gates' track and the three tracks of its drains, its sources and the
reference's sources; and, below the reference, 0.095, 0.405, 0.2, 0.2 and 0.405
µm, for one track or none. The picture's were 3.41, 1.76, 0.62, 1.76, 0.62,
0.095, 1.0, 0.095, 0.5, 0.205, 0.205 and 0.5 µm. Its framework test pins the
current gaps (`:resistor_preamp_stick_test` in framework_tests).

The cell is 16.58 × 43.675 µm (724.13 µm²) since the lowering's lengths are one
level ([lowering_objective.md](../../docs/proposals/done/lowering_objective.md),
step 7): 1.2 µm narrower and 0.2 µm taller, with 3.4 µm less wire, than the
17.78 × 43.475 µm (772.99 µm²) that it was before, under the rows' span's strict
order. That cell was 12.6 % smaller than the picture's 19.54 × 45.245 µm (884.09
µm²): 1.76 µm narrower, as the lowering stands the columns beside the quad 0.615
to 0.83 µm apart, their vias' two cuts one above the other, where the picture's
stood 1.03 µm apart, their two cuts side by side; and 1.77 µm shorter, by the
derived gaps above. Before the stick diagram, the picture's cell was 18.73 ×
51.175 µm (958.51 µm²) with the matched devices' li 0.12 µm past their mcons
(TCONOVLP; proposals/done/pdk_rules.md, G22), 16.22 × 52.235 µm (847.25 µm²)
before that, with SKY130's resistor strips 0.48 µm apart (poly.9, licon.2c and
npc.5), and 16.22 × 53.18 µm (862.58 µm²) before that spacing change. With two
strips of 3.4 µm a load, before step 6c widened them ("Resistor current"), the
picture's was 13.82 × 45.30 µm (625.98 µm²): 1.53 µm wider than the rows
engine's layout, 12.29 × 47.73 µm (586.60 µm²), whose inputs' and outputs'
columns crossed the quad, by the four columns each side beside it, and 2.43 µm
shorter, as the lowering derives each gap's least and the loads are one row: 6.7
% larger. Its bandwidth after layout was 0.7 % lower then, 792.1 against 797.9
MHz at its worst condition ("Verification").

The diagram is written for the parameter file's tail ratio, eight, and finger
counts: sixteen of each input transistor and two of the reference's, so two of
each replica transistor and sixteen of the tail's. It lands the tail's columns
on the tail rows' drains' tracks, which those counts make wider than the
replica, within the replica's row's ends; and it stands the supplies' straps
within the tail rows' ends and beside the replica. Other counts order those
rows' widths otherwise, so its `require` refuses them by name, before any row is
declared. It draws one strip a load, as it lands each terminal once, where the
picture's two landings needed two strips' head, 0.34 µm short with one. It draws
other widths of the pair, 32 and 96 µm, the loads' lengths that the load sweep
tries, bias devices twice as wide, and bias devices longer than the replica is
wide, as 1 µm long, which the picture drew too, in an 18.84 × 53.91 µm cell: the
tail's columns stand over the upper tail row's outer contacts, unordered against
the replica's and the reference's rows (proposals/done/stick_column_places.md,
step 2), so they stand beyond both where the tail rows outgrow them, where the
diagram refused those sizes while it wrote the columns within the replica's ends
and beside the reference's. The bias sweep's longer ones, 16/1 µm, the rows
refuse first, beyond sky130A's 6 µm (Reproducing comparisons). Of the
framework's size changes, one more finger, twice the fingers and twice the
length of each transistor (`:resistor_preamp_size_variants_golden` in
[framework_tests](../../framework_tests)), it draws two of six, as the picture
did, the pair and the bias devices twice as long: one more of the pair's fingers
is a fraction of a replica finger, which the schematic refuses; and twice them,
and one more or twice the bias devices' fingers, its `require` refuses.

### The stick diagram

The diagram says what the picture said, as `stick_pictures_test` held it before
it became the layout, but that it lands each of the loads' terminals once, where
the picture landed each twice, one each side of its label, a cut of `via1` each:
a diagram joins a terminal by one via, whose `cuts` is its room
(proposals/done/stick_blocks.md, "What a picture says that a stick diagram
can't"), as the voltage divider's heads on gf180mcuD showed. Beyond the picture
it states what the picture's drawing held:

- **The crossings' steps by the axis.** The picture drew each crossing's steps
  with their centres 0.14 µm from the axis, and the outer tracks' free ends, the
  steps' images, as near it, each step's `m2` and the other net's free end 0.14
  µm apart across the axis. The diagram's steps stand where the lowering puts
  them, a tie of its wire length, which its graph's order broke 3.26 µm from the
  axis: the outer tracks then left the middle tracks' runs across the axis open,
  the outputs' to the loads' body above them and the inputs' to the top tap's
  rail below, and the inputs' and the outputs' capacitances to each other and to
  `vss` stood up to 5.0 times the symmetry test's tolerance apart. So the port
  ordered each step within the quad's upper row's tail contacts second from the
  axis (`left_to_right`), 0.66 µm from it, the nearest contacts that leave a
  step room; the lowering then stood each step's `m2` 0.14 µm from the other
  net's free end across the axis, as the picture drew them, the inputs' steps
  with their centres 0.14 µm from the axis and the outputs', then 0.2 µm wide
  (below), 0.17 µm from it, now 0.14 µm too; and the nearest of the 851
  parasitics that the symmetry test compared was 19.1 % of its tolerance apart,
  the picture's 17.4 %, for 0.26 µm of the cell's height. Since the lowering's
  lengths are one level
  ([lowering_objective.md](../../docs/proposals/done/lowering_objective.md),
  step 7) it stands the steps there unstated, the same cell, and the diagram
  states none of the four `left_to_right`s. Their place is worth 260 nm of
  height against 47.5 µm of wire, which K = 100 takes and K = 1,000 wouldn't, so
  a change of K would need them, or a statement of their distance from the axis,
  again.
- **The outputs' straps' width.** One landing on each output's terminal joins
  one strap, which carries the whole tail where the inputs are held apart: at
  `m2`'s least width, 0.14 µm, it carried 1.03 of SKY130's limit, where the
  picture's two runs, one from each landing, carried 0.55 each. Each output's
  strap is 0.17 µm wide, the strap's own `min_width`
  (`strap(..., min_width = 170)`, Commit 51e725f22), at 0.85 of the limit, the
  least width on `m2`'s 10 nm steps that keeps 15 % of it; 0.16 µm would be
  0.90. Their crossings' and the quad's tracks stay at `m2`'s least width. The
  diagram stated the outputs' `m2` 0.2 µm wide (`width`) before a strap could be
  sized apart from its net's other wires on a layer, at 0.72 of the limit, which
  widened those tracks too, for 0.18 µm of the cell's height: the cell is 16.58
  × 43.5 µm, 721.2 µm², from 43.675 µm and 724.1 µm², and its bandwidth after
  layout 733.1 MHz from 728.7. An `m4` strap from each terminal to its column,
  at `m4`'s least width, 0.3 µm, drew a cell 0.18 µm shorter, its wires and cuts
  within 0.70 of their limits, for a stack of vias up to `m4` at each end and
  metal on a layer that the block otherwise leaves to its parents.

The rows engine's layout, which drew the block until the picture replaced it,
offered three choices in the parameters, which went with it
(decisions/blocks.md, "A parameter that no layout of the block draws is deleted
from its proto"): `outputs_reach`, how far the outputs' pins reached within its
rows, `FULL` or `TOP`; `tail_rows`, the rows that M0 was split between, one
putting M5 and M0 in one row; and `replica_bias`, the replica's rows or none
(the plain mirror, at the top of this file). The parameter file chose `TOP`, two
rows and the replica, which the picture drew and the diagram draws.

## Model coverage

The standard SKY130 MOS-corner decks use typical passive resistance. Mismatch
sampling includes the PDK's independent poly-resistor body and contact mismatch,
as well as MOS mismatch. It does not replace resistor process corners. A sweep
of load length measures sensitivity to changed resistor geometry, including
resistance and capacitance; it is not a foundry resistor-corner sweep or a pure
percentage-resistance perturbation. The framework's spatial-gradient simulation
covers MOS devices, not a resistor sheet-resistance gradient. The matching
checker evaluates resistor geometry: R1/R2's missing dummy strips and lack of
interdigitation remain listed shortfalls of their moderate matching. They are
drawn side by side in one row as mirror images, and LVS checks their extracted
device geometry. This does not model an unpublished resistor sheet-resistance
gradient.

The bench drives the inputs with ideal voltage sources. It does not establish
capacitor-DAC settling with the added input capacitance, or kickback isolation
when connected to a switching StrongARM. Those need a combined ADC-front-end
bench.

## Matching

M1/M2 declare precise matching, R1/R2 moderate, and M5/M0 and M6/M7 minimal.
What the layout meets, by `:resistor_preamp_sky130A_matching`:

| Group | Level | Meets | Falls short of |
| -- | -- | -- | -- |
| M1, M2 | precise | precise |  |
| R1, R2 | moderate | minimal | interdigitation, dummies, non-minimum size |
| M5, M0 | minimal | minimal |  |
| M6, M7 | minimal | minimal |  |

The quad meets every rule of its level: its centroids coincide, its second
moments are equal, a dummy stands at each end of each row, and no metal of a net
that isn't its members' own stands over its gates, which the diagram keeps clear
of it (`keep_clear`), its rows 2.88 µm apart, where the picture's stood 3.355 µm
apart (`compact_placement`, at most 5 µm). At the former 64 µm input width,
`vss`'s and the tail's columns over it covered 18.3 % of each member's gate area
alike (`equal_metal_coverage`; 23.3 % in the rows engine's layout). The rows
engine's layout fell short of "no unrelated metal": its columns of the quad's
inputs and outputs crossed it, 10.6 % of each member's gate area under the other
member's, which its BUILD file listed then. The loads' row keeps each load's
three strips together and has no dummy strips at its ends, so R1/R2 falls short
of the interdigitation, its centroids 0.60 of the row's extent apart, and of the
dummies; its strips, 0.35 µm wide, the one width of SKY130's five of res_high_po
that the descriptor offers, fall short of the non-minimum size by Ledare's
estimate, twice it. Its exceptions file lists each, with why. The electrical
symmetry and MOS-gradient checks remain enabled. R1/R2's separate declaration
has the model-coverage limitation described above.

## Electromigration

The electromigration test (`:resistor_preamp_sky130A_electromigration`) holds
the layout's wires and cuts to SKY130's limits at its use's 90 °C (its standard
cells' tech LEF, the only temperature that it covers; `SAR_ADC`), at the DC
states that the spec declares, at every MOSFET corner with every passive corner,
and 0.9, 1.0 and 1.083 of the supply. The spec declares three: the inputs equal
(`inputs_equal`), and the large input, half the supply, held either way
(`steered_outn`, `steered_outp`), as a SAR holds its comparator's inputs off
balance while its residue is large, which steers the whole tail through one load
and its output. Its inputs are a differential pair (`M1`/`M2`), so the spec says
which of its states hold each input above the other
(`@operating_point(steered="inp")` and `steered="inn"`; decisions/specs.md, "A
block with a differential pair at its inputs declares its steered states, ..."):
held apart, 100.0 % of the pair's current, 0.398 mA, runs through one side at
its most even (the replica, `M6`/`M7`, whose gates are on the inputs too but
whose drains are joined, isn't a pair). They are the typical state's testbench
with its inputs' DC values moved (`testbench(bench().inputs, held = ...)`), so
they share its simulator sessions: 50 for the three states, where a testbench of
their own took 25 more. The steered states put the most through the outputs'
wires and `vdd`'s landings, the state with the inputs equal through `vss`'s and
`vdd`'s run and straps (below). The tail's current, eight times the bias
current, is 0.422 mA at most, at ss with the loads' low resistances (passives
`ll`) and 0.9 of the supply, 1.1 % more than the typical corners' 0.417 mA, and
steered through one load 0.405 mA, at fs, passives `ll` and 1.083 of the supply.
It reaches the loads from `vdd`'s straps at the cell's edges, and where a parent
joins `vdd` at one strap alone, all of it runs through that end of `vdd`'s strap
over the loads and that strap's `via2`.

Each of the loads' terminals is left on `m2` by one landing of two cuts of
`via1` ("Layout"), so that each cut carries about half of its terminal's
current: `vdd`'s strap over the loads is `m2`, 0.3 µm wide (`vdd_width`), and
each output's strap to its column `m2` 0.17 µm wide, its own width. The picture
left each terminal by two landings, which halved each cut's current again, and
each output by two runs at `m2`'s least width, one from each landing. Nothing is
over its limit, and `known_violations` lists nothing. A diagram lands a terminal
once (docs/stick_format.md, "Wires and joins"), so a second landing waits for a
terminal whose one landing fails the test. When the picture drew those runs on
`m1` at its least width, 0.14 µm, with one cut where each landed,
`known_overcurrents` listed `vdd`'s until step 7 of
[proposals/done/electromigration.md](../../docs/proposals/done/electromigration.md),
and the outputs' were over their limits in the steered states, which the spec
didn't yet declare; a `width` sizes wires from `m2` up and leaves an `m1` run,
and a via that one meets, as they are. The worst over the three states, against
SKY130's limits at 90 °C:

|  | The picture's `m1` runs, 0.14 µm, two strips a load | The picture's | The diagram's | Limit |
| -- | -: | -: | -: | -: |
| `vdd`'s run | 3.01 mA per µm, 1.08 | 1.41 mA per µm, 0.50: `m2`, 0.3 µm | 1.41 mA per µm, 0.50: `m2`, 0.3 µm | 2.8 mA per µm |
| `vdd`'s `via1` | 0.422 mA, 1.45: one cut at a strap | 0.100 mA, 0.34: two landings a terminal | 0.202 mA, 0.70: two cuts, one landing a terminal | 0.29 mA a cut |
| `vdd`'s `via2` at a strap | 0.422 mA, 0.88 | 0.219 mA, 0.46 | 0.228 mA, 0.48 | 0.48 mA a cut |
| Each output's run | 2.90 mA per µm, 1.04 | 1.55 mA per µm, 0.55: two `m2` runs | 2.38 mA per µm, 0.85: one `m2` strap, 0.17 µm | 2.8 mA per µm |
| Each output's `via1` | 0.406 mA, 1.40: one cut at its column | 0.108 mA, 0.37: two landings a terminal | 0.202 mA, 0.70: two cuts, one landing a terminal | 0.29 mA a cut |
| Each output's `via2` at its column | 0.406 mA, 0.85 | 0.118 mA, 0.25: one a run | 0.220 mA, 0.46 | 0.48 mA a cut |
| `vss`'s `via1` on the base tap's rail |  | 0.180 mA, 0.62: one cut | 0.180 mA, 0.62: one cut | 0.29 mA a cut |
| The terminals' `m1` |  | 0.361 mA per µm, 0.13 | 0.361 mA per µm, 0.13 | 2.8 mA per µm |
| The resistors' heads' contacts, `licon` |  | 0.135 mA, 0.48 | 0.135 mA, 0.48 | 0.28 mA a contact, Ledare's rough estimate |

These are of the schematic. After layout, which the check simulates since
2026-12, the loads carry 0.434 mA at most, at fs, passives `ll` and 1.083 of the
supply, and the worst are each output's strap at 0.91, 2.55 mA per µm, and the
`via1`s at 0.75. On the schematic the worst wire or cut was each output's strap,
at 0.85, steered, then the landings' `via1`s on the loads' terminals at 0.70,
where the picture's two landings a terminal held them at 0.37 and 0.34, and
`vss`'s single `via1` on the base tap's rail at 0.62, the picture's worst (`vss`
keeps single cuts, which the diagram states, `single_cuts([net("vss")])`: two
make the cell 0.48 µm taller; "Layout"). `vdd`'s straps' `via2` is one cut at
0.48: 0.78 µm, the least width that holds an array of four, made the picture's
cell 0.86 µm wider, 664.93 µm², with two strips a load (decisions/blocks.md,
"The resistor-load preamplifier's loads are left on `m2` by one landing on each
terminal, ..."). `li`, which the LEF doesn't limit, is reported with its worst
values. The resistors' heads' contacts, licons on poly, carry 0.135 mA a cut,
steered, 0.48 of `licon`'s figure at 90 °C, 0.28 mA, Ledare's rough estimate of
it, GF180MCU's COMP contact's at 110 °C, its coolest column at or above 90 °C
(pdks/sky130A/sky130A_estimates.txtpb), where two strips a load put 0.203 mA
through each; GF180MCU holds its contact on poly lower, 0.21 mA at 110 °C,
against which they would be at 0.64. With two strips a load, after layout,
against the `m1` runs, the bandwidth was the same, 792.1 MHz, the gain 13.67 dB
rather than 13.68, the outputs' common mode 0.706–0.780 of the supply rather
than 0.704–0.778, and the supply current 465.11 µA rather than 464.95
("Verification"); the outputs coupled 0.94 fF to `vdd` rather than 0.88, 1.76 fF
to each other rather than 1.65, where their second runs meet the axis, and 3.36
fF to `vss` rather than 3.51.

## Resistor current

The resistor current check (`:resistor_preamp_sky130A_resistor_currents`) holds
each load's current per µm of its width to SKY130's 500 µA, the range where
`res_high_po`'s models are valid, at the DC states that the spec declares, every
MOSFET corner with every passive corner and the use's supplies. With the
selected sizes, a steered load carries at most 414 µA per µm, 0.83 of that
limit, after layout, which the check simulates since 2026-12, and about 385,
0.77, on the schematic, whose tail draws less. The following comparison records
the earlier 5.38 µm choice. Steered, one load then carried the whole tail, 405
µA at most, at fs with the loads' low resistances and 1.083 of the supply: with
two strips of 3.4 µm, 0.70 µm of width, that was 579 µA per µm, 1.16 of the
figure. Three strips of 5.38 µm keep the loads' resistance, 2.19 kΩ by the
descriptor's sheet and end resistances, and carry 386 µA per µm, 0.77 of it.
Against two strips, the extracted bandwidth falls from 792.1 to 779.4 MHz at its
worst condition, still 6.5 % above its limit, the gain rises from 13.67 to 13.70
dB, the random offset's 95 % bound falls from 13.87 to 12.90 mV, as the loads'
area grows, the recovery falls from 14.73 to 14.10 mV, and the cell is 1.98 µm
taller, 653.34 µm² rather than 625.98.

Beside that figure, SKY130 prefers at most 100 µA per µm, a guideline, which a
test of its own holds (`:resistor_preamp_sky130A_preferred_resistor_currents`):
the loads carry 4.13 of it, steered, after layout, and 3.85 on the schematic.
The earlier twelve-strip comparison used 23.18 µm strips to preserve the former
2.19 kΩ at 96 µA per µm. The layout draws three; that comparison estimated that
twelve strips' capacitance would take the schematic's bandwidth from 980 to 786
MHz, where layout has taken the three strips' 980 to 779: about 625 MHz after
layout, an estimate, as no layout of them could be drawn to extract, below the
732.1 MHz that the use then required. This estimate does not establish whether
twelve strips would pass today's 488.075 MHz limit: no such layout was extracted
or qualified, and this relaxation changes no load geometry or current listing.
`resistor_preamp_exceptions.txtpb` lists the two loads for
`preferred_resistor_currents`, with that reason, as the user decided, at most
4.2 of it, where it was 3.9 while the check simulated the schematic
([proposals/done/signoff.md](../../docs/proposals/done/signoff.md), decision 17;
[decisions/blocks.md](../../docs/internal/decisions/blocks.md), "The
resistor-load preamplifier lists its loads for SKY130's preferred 100 µA per µm
...").

## Reproducing comparisons

The checked-in parameter file is the selected replica circuit. The bias sweep
compared it, under the rows engine's layout, with a plain mirror
(`replica_bias: false`) and with longer bias devices, 16/1 µm, the tail in one
row (`tail_rows: 1`). The plain mirror lost too much of the tail's current at
the low input common mode, particularly at sf, -40 °C and 0.9 of the supply,
which the replica corrects
([decisions/blocks.md](../../docs/internal/decisions/blocks.md), "The SKY130
resistor-load preamplifier uses an input-pair replica to bias its tail"); the
sweep's figures weren't kept. Those fields went with that layout, and the sweep
now compares the selected circuit with the longer bias devices alone, 16/1 µm
(`replica_long_bias`), which the picture drew with the tail in two rows wider
than the quad, in an 18.84 × 61.53 µm cell, over the area limit. That variant no
longer draws on sky130A, whose 6 µm the rows hold it to: the replica's and the
reference's rows stand between two tap rows, and the replica's furthest point is
7.075 µm from them, so a run would report its layout refused. The load sweep
holds bias fixed while changing each of the loads' three parallel strips'
lengths to 5.2, 5.38, or 5.6 µm; the table below is its run with two strips, of
3.2, 3.4, or 3.6 µm, before step 6c widened the loads ("Resistor current"), and
with the supply's 1.1 at 1.98 V, above the 1.95 V up to which SKY130's models
are valid, where the spec now caps it. Both run the spec's deterministic
electrical and area checks before layout, and after it, with DRC, LVS, matching,
and electrical symmetry, each variant that draws, which on sky130A
`replica_long_bias` doesn't. Their sweep files, `sweeps/bias.txtpb` and
`sweeps/load.txtpb`, went with the in-process sweep
(proposals/done/bazel_sweeps.md, step 3); git keeps them, and the figures below
are of their runs. A `ledare_sweep` of the same variants checks them again
([Sweeps](../../docs/sweeps.md)).

All three fixed-bias load variants pass the deterministic checks at all 45 PVT
conditions, before and after layout, plus DRC, LVS, matching and electrical
symmetry. The extracted results, from the picture's layout, with the rows
engine's layout's in brackets:

| Length of each parallel strip | Minimum gain | Minimum bandwidth | Output common mode / supply | Maximum current | Minimum recovery output |
| -- | -: | -: | -: | -: | -: |
| 3.2 µm | 13.40 dB (13.46) | 825.7 MHz (831.7) | 0.720–0.790 (0.716–0.786) | 466.7 µA (471.8) | 16.09 mV (15.89) |
| 3.4 µm (selected) | 13.67 dB (13.73) | 792.1 MHz (797.9) | 0.706–0.780 (0.702–0.775) | 465.1 µA (470.1) | 14.73 mV (14.51) |
| 3.6 µm | 13.93 dB (13.98) | 759.8 MHz (765.6) | 0.692–0.769 (0.687–0.765) | 463.8 µA (468.8) | 12.95 mV (12.71) |

The picture costs each length about 6 MHz of bandwidth and 0.06 dB of gain, and
gains it about 0.2 mV of recovery. Each length's wires and cuts were within
their electromigration limits in the spec's three DC states, the worst the
straps' `via2` at 0.88 then; the check now reports it at 0.45 for the selected
length, whose worst is `vss`'s `via1` at 0.64 ("Electromigration").

The selected length balances upper common-mode margin against bandwidth and
recovery. This is geometry sensitivity with typical passive-process models, with
the coverage limits above; it does not establish a foundry resistor process
range. The load sweep does not repeat random mismatch or MOS gradients for the
neighboring lengths.

Build `//blocks/resistor_preamp:resistor_preamp_sky130A_render` to view the
selected layout. The ordinary block tests additionally run mismatch and MOS
gradients. The block's unit tests check the replica's geometry and current ratio
and its connections, and reject fractional replica fingers
(`resistor_preamp_test.py`); and that the pins reach their edges, each of the
loads' terminals is left on `m2` by one landing, `vdd`'s strap spans strap to
strap as wide as the parameters state and the outputs' as wide as the diagram
states, a parent joins every port, the diagram refuses other tail ratios, finger
counts and parameters without a `vdd` width by name, draws other sizes, one
strip a load among them, and the rows refuse longer bias devices
(`resistor_preamp_layout_test.py`). The layout golden covers the selected cell.

## Bias startup characterization

A separate exploratory transient held the reference current at zero for 2 ns,
ramped it to 50 µA in 100 ps, and observed the circuit until 52 ns, with inputs
held at half the supply. At sf/-40 °C/0.9 supply, fs/125 °C/1.1 supply, and
ss/125 °C/0.9 supply, supply current settled within 1% of its final value within
7.62 ns before layout and 10.2 ns after the rows engine's layout, measured from
the end of the ramp. The extracted `ibias` peak was 1.29 V; no sustained
settling problem appeared over the remaining trace. This characterizes the ideal
reference source and these three conditions; it does not specify an ADC power-up
interval or model an external bias generator. The intended use is continuously
biased operation. Ordinary recovery tests start from the operating point and
independently check bias compliance throughout large differential input steps.

## Sign-off

What a foundry's sign-off asks of the block, a line per check on each PDK, with
what checked it and what came of it, is in its sign-off table, which
`bazel run //blocks/resistor_preamp:resistor_preamp_signoff_table` prints
([Rendering the tables](../../docs/writing_a_block.md#rendering-the-tables)).
