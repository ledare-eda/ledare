<!--
SPDX-FileCopyrightText: Lumiary AB
SPDX-License-Identifier: Apache-2.0
-->

# Two-stage Miller OTA

A two-stage operational transconductance amplifier with Miller compensation, for
the amplifier of a switched-capacitor stage that drives a SAR ADC's capacitor
array. The first stage is a PMOS differential pair (M1, M2) with an NMOS
current-mirror load (M3, M4), whose diode M3 is on M1's side (`x`), so that its
output `y`, the drains of M2 and M4, is single-ended. The second stage is an
NMOS common-source transistor (M6), its gate on `y`, with a PMOS current source
(M7). The Miller capacitor CC, a MIM capacitor, feeds the output back to `y`
through the nulling resistor RZ, a poly resistor: `y`, RZ, `n`, CC, `out`. The
bias current flows out of `ibias` through the diode-connected PMOS M8, whose
copies are the tail M5 (`tail_ratio` of them) and M7 (`source_ratio`). The
second stage inverts, so `inp` is on M2, on the output's side: `out` rises when
`inp` rises above `inn`. The ports are `inp`, `inn`, `out`, `ibias`, `vdd` and
`vss`.

Its layout was the first written in the rows engine's Python items from the
start, and the production case for the groups proposal's independent
composition: its second stage, compensation and bias have no mirror image in the
circuit. Since proposals/done/composition.md's step 7 it is drawn from routing
pictures, a picture per PDK, the last block that the rows engine drew: on
gf180mcuD three frames of rows side by side, the matched core, the second stage
in a well of its own and the compensation; on sky130A the core's one stack, the
second stage split across its axis, and the compensation beside it (see
[Layout](#layout)); since 2026-12-01 its input pair and mirror are
common-centroid quads, two rows each, which meet every rule of the sign-off (see
[The common-centroid quads](#the-common-centroid-quads)). The rows engine's
layouts, measured below as they were, and its
[layout findings](#layout-findings) record why that composition was needed.

- `miller_ota.schi`: the schematic
  ([schematic_format.md](../../docs/schematic_format.md)). The mirror's diode is
  on one side, so the circuit isn't symmetric, but the input pair and the mirror
  are mirrored pairs, which the layout mirrors; and its matched groups say how
  well each must match (see [Matching](#matching)). The parent joins the inputs
  and the bias at the cell's top edge, and the output both above it, to the
  stage's feedback capacitor, and below it, to the array, so the output's port
  names no edge (see [Spec](#spec)).
- `miller_ota.bench` and `miller_ota.spec`: the bench and spec, as data
  ([bench_format.md](../../docs/bench_format.md)), which the runner checks the
  amplifier against. The bench's fixtures are those of
  [the folded-cascode OTA](../folded_cascode) but for the bias, a sink that
  draws the bias current out of `ibias`: a follower whose feedback has a level
  shift, closed at DC through a large inductor and open for AC through a large
  capacitor, which holds the output at a level that it is given, with the inputs
  at their own common mode; the switched-capacitor stage itself, in its
  amplifying phase, a sampling capacitor into `inn`, a feedback capacitor to
  `out` and the load; and the stage stepping without pause, its plate a pulse,
  which the slewing activity simulates. Its instances, on the follower: an
  AmplifierOffset, an OperatingPoint of the supply and an OpenLoopResponse where
  the amplifier idles, and an OpenLoopResponse at each end of the output's
  range; and a SwitchedCapacitorStep of the stage, which steps its plate across
  the output's range and back, for each step's slew rate, the output's fastest
  slope over a tenth of the step between 10 and 90 % of it, and the time it
  takes to settle. The spec holds the requirements below over MOSFET corners,
  temperatures (-40, 27 and 125 °C) and supplies (0.9, 1 and 1.1 of the nominal
  one), with all five passive corners (`tt`, `ll`, `lh`, `hl`, `hh`) on
  `frequency_response`, `output_swing` and `slewing`, and typical passives on
  `operating_point` (DC current and offset, where RZ in series with CC carries
  no current), the 3-sigma offset from mismatch over 50 Monte Carlo samples at
  the nominal condition, and the layout's area. Before the switch, the runner's
  check of the amplifier on each PDK, before layout and after it, 633 records
  each, was its Python check's, record by record, none moved, once the port had
  the Python bench read the follower's operating point and AC analysis where it
  idles of two simulations, as the bench of data does; and at the switch no
  solver action reran
  ([proposals/done/measurements.md](../../docs/proposals/done/measurements.md),
  step 6).
- `miller_ota.stk`: the layout, its stick diagram, a construction per PDK by
  frames per variant: frames of rows side by side (see [Layout](#layout) and
  [The stick diagram](#the-stick-diagram)).

Both PDKs have parameters. SKY130 is sized for the stage's 1 pF load; GF180
retains its 2 pF sizing. The parameter files explain the choices, and
[Results](#results) records their validation. The original 2 pF SKY130
exploration is retained below as historical evidence.

## Spec

The context is the folded-cascode OTA's ([its README](../folded_cascode)): the
amplifier of a sample-and-hold in front of the SAR ADC that the
[StrongARM](../strongarm), the [preamp](../preamp) and the capacitor array
([cdac](../cdac)) are for, made of the amplifier, a sampling capacitor and a
feedback capacitor of 0.5 pF each, so that the feedback factor β is about one
half; its output drives the array, which samples it. The converter resolves 8
bits at 10 MS/s: a conversion takes two phases of 50 ns, and in one of them the
stage amplifies and the array samples its output. A two-stage amplifier is the
folded cascode's alternative where the supply is low: it leaves the output one
transistor from each supply rather than two, so its output range can be wider.
On sky130A, where the folded cascode's four transistors left it 0.3 to 0.7 of
the supply, and no sizes tried met its spec after layout, this OTA's range is
0.2 to 0.8; on gf180mcuD it is the folded cascode's, 0.25 to 0.75, so that the
two amplifiers can be compared for one stage (see [Results](#results)).

The stage's switched-capacitor network, the sampling and feedback capacitors and
their switches, stands above the amplifier, with the sink that draws its bias
current, and the array below it. So a parent joins the inputs and `ibias` at the
amplifier's top edge, and `out` both above it, to the feedback capacitor, whose
other plate is on `inn`, and below it, to the array.

- **Load: 1 pF on sky130A and 2 pF on gf180mcuD**, the array with its wiring, as
  for the folded cascode: the requirements' `load`, the stage's load of
  `blocks/cdac/requirements/sar_adc.bzl`, which the folded cascode's
  requirements and the array's take too. The array's spec holds its capacitance,
  with its top plate's to `vss`, 100 fF below the load, for the wiring; the
  5-bit arrays are 0.64 pF (sky130A) and 1.74 pF (gf180mcuD).
- **DC gain, at least 54.2 dB, also at the ends of the output's range.** As for
  the folded cascode: the stage's static error is 1/(Aβ) of the output's
  distance from where the amplifier idles, at most half the full scale, so it is
  within half an LSB, 2^-9 of the full scale, if the gain is at least 2^8/β
  everywhere in the range.
- **Slew rate, at least the full scale over 20 ns, and unity-gain frequency, at
  least 66.2 MHz.** The stage settles within its 50 ns phase: 40 % of it, 20 ns,
  for slewing across the full scale (0.6 of the supply on sky130A, 0.5 on
  gf180mcuD: 58.5 V/µs at 1.083 of the supply and 90.8 V/µs at 1.1 of it), and
  the rest, 30 ns, for settling linearly to 2^-9, which takes ln(2^9) = 6.2 time
  constants of the closed loop, 1/(2π β f_u). The folded cascode's spec gives
  all 50 ns to settling linearly, so it asks for 39.7 MHz and no slew rate: this
  one asks for more speed of the same stage. The split is an allocation, not a
  requirement of the stage, so the spec also measures what the two stand for, as
  the folded cascode's does:
- **Settling within 50 ns**, each way across the full scale, to half an LSB, in
  the switched-capacitor stage itself.
- **Phase margin, at least 60°**, at unity feedback, where it is the least; the
  stage, at β = 0.5, has more.
- **Offset: at most 1 % of the full scale at 3 sigma** (10.8 mV on sky130A, 16.5
  mV on gf180mcuD), and a tenth of that without mismatch. An offset shifts every
  sample alike, an offset of the converter. The spec holds the 95 % confidence
  bound of each statistic of the 50 samples to its limit, the mean's to the
  limit without mismatch, as for the folded cascode. On gf180mcuD the samples
  vary RZ by Ledare's estimate of its mismatch, which GF's models don't draw,
  and CC by the mismatch that Ledare reads from GF's matching figure (its
  qualification table's notes); neither moves the offset, a DC operating point
  at which RZ, in series with CC, carries no current: RZ's estimate moved the
  3-sigma offset by less than one part in 10^10 (commit a333586f9).
- **Supply current: the bias current times 1 + `tail_ratio` + `source_ratio`,
  within 20 %**, which checks that the copies of M8 are current sources; **and
  at most 560 µA**, what the folded cascode draws for the same stage on
  gf180mcuD (557 µA at most), so that there this amplifier can't buy its speed
  with current that its alternative doesn't need. sky130A has no such figure:
  the folded cascode has no sizes that pass its spec there, and its closest
  sizes drive the same 1 pF but over a narrower output range, 0.3 to 0.7 of the
  supply, with the inputs at 0.15 of it, drawing 200 µA with 10 µA of bias (300
  µA with 15 µA). So on sky130A the budget is gf180mcuD's, for want of one of
  its own; the 1 pF sizing draws up to about 318 µA there (see
  [Results](#results)). Nothing gives the converter a power budget yet
  ([blocks/README.md](../README.md#area-and-power)).
- **Area: at most 3500 µm²**, the room that the folded cascode took for the same
  stage on gf180mcuD when the limit was set (3469 µm², its rows engine's
  layout), for the same reason: no floorplan gives the stage its room. On
  sky130A it is gf180mcuD's figure too, for want of one of its own; the folded
  cascode's closest sizes there, for the same load and its narrower range, take
  about as much (3527 µm²).

The inputs sit at the stage's virtual ground: 0.1 of the supply on sky130A and
0.3 of it on gf180mcuD, low, where the PMOS pair's tail has room. On sky130A at
fs, -40 °C and 0.9 of the supply, the pair's source-gate voltage is 1.31 V, so
with the inputs at 0.1 of 1.62 V the tail M5 is left 0.15 V, at the edge of its
saturation region: it carries 0.88 of what it would with 0.5 V across it, and
the supply current is 7.5 % below its nominal 440 µA in the original 2 pF
sizing. The 1 pF sizing keeps the input pair, bias and tail unchanged, and
reduces the second stage; its nominal total is 320 µA. The original experiment
with half the bias's density bought little headroom back, 0.92 of the tail's
current, for 25 % more area. With the inputs at 0.2 of the supply, in an earlier
sizing, M5 was left 0.06 V, in its linear region, and the falling step took 58
ns to settle (into 2 pF, the load then). On gf180mcuD at the same corner the
tail has 0.72 V.

These conditions and limits are the block's requirements
(`MillerOtaRequirements`), which the spec reads, with where each comes from:
what the SAR ADC states about the stage, the load, the 8 bits, the 50 ns, the
0.5 pF capacitors, the output's range, the offset as fractions of it and the
phase margin, is `SAR_ADC`'s ([sar_adc.bzl](../cdac/requirements/sar_adc.bzl)),
which the folded cascode takes too, and the inputs' common mode, the supply
current and the area are in `requirements/<pdk>.txtpb`: the common mode is the
stage's virtual ground, a fraction of the supply by PDK, which the bench reads
there as it reads no PDK. The least gain, unity-gain frequency and slew rate are
derived from them, with the 40 % for slewing, the amplifier's own split of the
settling time, which stays in the spec, and the amplifier idles in the middle of
the range. How the tests measure stays in the spec too: the conditions, the
supply current within 20 % of the copies', and the 50 samples.

## Design

SKY130's 1 pF sizing keeps the input pair, mirror load, 20 µA bias and 120 µA
first-stage tail. Their area provides the mismatch margin; reducing the first
stage also changes its internal slew and mirror pole. The second stage and
compensation were swept together over every ordinary spec condition, then the
promising points over the independent SKY130 passive model corners and through
extraction.

- M7 has nine copies of the bias device, 180 µA instead of 300 µA. M6 stays 1 µm
  long and becomes 36 µm wide, eight 4.5 µm fingers. Its W/L remains
  `2 * source_ratio / tail_ratio` times the mirror load's, preserving the DC
  balance. Finger counts are even and unit widths legal; finger width changes
  the device model as well as the drawing.
- CC is two units of 16.4 × 11.51 µm in parallel, about 0.773 pF, matched on the
  5 nm grid to the 19.5 µm square that the 1 pF sweep chose against the original
  20 µm square. It balances phase margin at low capacitance against bandwidth at
  high capacitance; drawing it taller and narrower uses the height freed by
  laying RZ across (90°), and since the quads the core's taller height, as two
  units one above the other, as a unit of SkyWater's MIM is at most 30 µm a side
  (12.655 × 30 µm in one unit before, and 14.615 × 26 µm before the quads,
  stopped there to keep an `m4` lane below the cell's top edge; see
  [Layout](#layout)). Halving the load did not justify halving CC or current:
  the first stage, its mirror pole and the feedback network still matter.
- RZ is three parallel 4.3 µm poly strips, about 1.8 kΩ in total, laid across
  (90°) under CC on sky130A (and turned over, 180°, on gf180mcuD). The model's
  head contribution gives short strips a larger relative global resistance
  spread. Longer strips reduce that contribution; parallel strips recover the
  desired total resistance. Their process variation is correlated, so this is
  not statistical averaging. The existing resistor multiplier and compensation
  layout draw and connect all three.
- `compensation_gap` is 0 on sky130A (auto; routing then set 1.66 µm between the
  core's rows and the compensation's box), where `inn`–`out` was 0.5131 fF
  against `inp`–`out` at 0.5216 fF, 0.56 of the symmetry limit, in the
  single-row layout with CC in one 14.615 × 26 µm unit (see [Layout](#layout)
  and the spacing sweep, `sweeps/sky130A_spacing.txtpb`, which went with the
  in-process sweep; git keeps it); in the quads' layout with CC in two units,
  0.5417 against 0.5420 fF, 0.02 of the limit (see
  [The common-centroid quads](#the-common-centroid-quads)). Earlier layouts had
  needed 5 µm — the pre-dummy picture failed at 0 and 3 µm, and the rows
  engine's layout added 5 µm to its lane's room (`compensation_extra_gap`) when
  narrower rows brought `inn`–`out` to 1.00538 fF against `inp`–`out` at 1.03953
  fF (1.00448 against 1.02172 fF at 3 µm, 1.00448 against 1.02007 fF at 5 µm,
  taking the cell from 1208 to 1366 µm²). The mirrored-net tolerance remains
  0.01 fF plus 1 % of the larger value; no waiver was added.

A shorter single RZ in the original sizing improves nominal-passive midpoint
phase margin from 66.5° to 81.3°, but its worst actual passive corner is 49.8°.
The original sizing reaches only 38.5°. Reducing current with a short strip
still spends too much passive-corner margin: the 338 µA, 19.5 µm CC, 0.8 µm RZ
control has only 60.4° before extraction. Two 2.2 µm strips at that current
improve it to 63.2°. The 3.9 µm three-strip control reached 62.6° midpoint phase
margin and 71.5 MHz minimum bandwidth before extraction, but failed the
conservative overlap check below. The final 4.3 µm choice keeps its current and
CC, and retunes the zero. These are measured candidates, not a proof of a global
optimum. The figures before extraction are the schematic's; the overlap check
that failed the 3.9 µm control ran on the rows engine's layout, which the 1 pF
sweep drew then. The pictures draw all six of the sweep's variants (see "What
they draw" in [Layout](#layout)), which haven't been run through the sweep
again; only the selected point's figures below are the pictures'.

The broader search included source ratios 6–15, CC squares 18–21 µm, and
different RZ lengths and finger counts. Ratio 6 spent the phase margin; ratio 8
with 21 µm CC lost bandwidth at high capacitance. Reducing the tail to four
copies improved DC gain and headroom, but the tested compromise still failed
passive-corner phase margin. Shortening M6 spends the already limited low-output
gain and systematic-offset margin. Keeping the first stage and the 1 µm
mirror/driver lengths avoids those trades. The original input exploration also
rejected 0.25 µm length for mismatch and low-output gain, and 1 µm for the extra
capacitance on `x` and `y`.

## Results

Since 2026-12-02, the block's own spec (`miller_ota.spec`) names all five
passive corners (`tt`, `ll`, `lh`, `hl`, `hh`) on `frequency_response`,
`output_swing` and `slewing`, across all 45 MOSFET-corner, temperature and
supply conditions (225 conditions each, 2,613 measurements per report, before
and after layout, on both `sky130A` and `gf180mcuD`), with `operating_point`,
`offset` (50 Monte Carlo samples at the nominal condition) and `area` kept at
typical passives because RZ and CC sit in series with zero DC current
([decisions/blocks.md](../../docs/internal/decisions/blocks.md), "The Miller
OTA's AC and slewing tests name all five passive corners, ..."). Naming the
passive corners on the shared spec exposed a post-layout phase-margin shortfall
on `gf180mcuD` with the previous 6.805 × 47 µm CC (59.94° at the high output
endpoint at `sf`, `ll`, 125 °C and 2.97 V, against 60°; schematic 60.20°);
`gf180mcuD`'s `cc_width` was widened to 7.2 µm (699.2 fF, 3219 µm²) so that
every requirement passes on both PDKs before and after layout. `sky130A`'s
sizing is unchanged (the common-centroid quads layout with two-unit CC, 1211
µm², adopted 2026-12-01).

The table below gives each expectation's worst value from the block's built spec
reports on 2026-12-02 (all five passive corners on `frequency_response`,
`output_swing` and `slewing`; typical passives on `operating_point` and
`offset`; `sky130A` supplies capped at 1.95 V; render the full qualification
table with `bazel run //blocks/miller_ota:miller_ota_qualification_table`):

|  | sky130A schematic | sky130A extracted (quads) | gf180mcuD schematic | gf180mcuD extracted (quads) | Limit |
| -- | -- | -- | -- | -- | -- |
| DC gain, midpoint | 63.47 dB | 63.37 dB | 80.26 dB | 80.38 dB | 54.19 dB |
| DC gain, low output | 55.15 dB | 54.66 dB | 78.52 dB | 78.70 dB | 54.19 dB |
| DC gain, high output | 58.70 dB | 58.22 dB | 78.81 dB | 78.99 dB | 54.19 dB |
| Unity-gain frequency, midpoint | 72.36 MHz (`lh`) | 70.86 MHz (`lh`) | 78.75 MHz (`lh`) | 75.19 MHz (`lh`) | 66.19 MHz |
| Phase margin, midpoint | 64.56° (`ll`) | 64.48° (`ll`) | 62.48° (`ll`) | 62.25° (`ll`) | 60° |
| Phase margin, low output | 64.95° (`ll`) | 64.80° (`ll`) | 62.60° (`ll`) | 62.38° (`ll`) | 60° |
| Phase margin, high output | 63.92° (`ll`) | 63.92° (`ll`) | 62.18° (`ll`) | 61.96° (`ll`) | 60° |
| Slew rate, rising | 88.82 V/µs (`hh`) | 87.49 V/µs (`hh`) | 97.28 V/µs (`lh`) | 94.86 V/µs (`lh`) | Full scale / 20 ns (up to 58.5 / 90.75 V/µs) |
| Slew rate, falling | 108.79 V/µs (`lh`) | 102.46 V/µs (`lh`) | 182.01 V/µs (`lh`) | 185.45 V/µs (`lh`) | As rising |
| Settling, rising step | 40.025 ns (`hh`) | 41.175 ns (`hh`) | 41.675 ns (`hh`) | 43.775 ns (`hh`) | 50 ns |
| Settling, falling step | 30.125 ns (`hh`) | 31.375 ns (`hh`) | 28.925 ns (`lh`) | 31.225 ns (`lh`) | 50 ns |
| Supply current, highest (`tt`) | 317.7 µA | 328.4 µA | 521.1 µA | 524.7 µA | 560 µA; within 20 % of 320 / 500 µA |
| Offset without mismatch (`tt`) | −0.280 mV | −0.267 mV | 0.212 mV | 0.318 mV | ±0.972–1.170 / ±1.485–1.815 mV |
| 3-sigma offset, `tt` (95 % bound) | 8.61 mV (10.35) | 8.58 mV (10.31) | 6.36 mV (7.64) | 6.50 mV (7.81) | 10.8 / 16.5 mV |
| Mean offset, `tt` (95 % bound) | 0.28 mV (0.96) | 0.39 mV (1.07) | 0.39 mV (0.89) | 0.49 mV (1.00) | 1.08 / 1.65 mV |
| Area | 1211 µm² | 1211 µm² | 3219 µm² | 3219 µm² | 3500 µm² |

On `sky130A` (quads, two-unit CC), the lowest phase margins are at `ll`, `sf`,
125 °C and 1.95 V (64.48° midpoint, 64.80° low, 63.92° high after layout), the
lowest midpoint unity-gain frequency at `lh`, `ss`, 125 °C and 1.62 V (70.86
MHz), and the longest extracted settling times at `hh`: 41.175 ns rising (`ss`,
27 °C, 1.95 V) and 31.375 ns falling (`fs`, 125 °C, 1.62 V); the tightest
margins are low-output gain (54.66 dB, 0.48 dB to spare) and the 50-sample
offset's 95 % bounds (10.31 mV 3-sigma against 10.8 mV; 1.073 mV mean against
1.08 mV). On `gf180mcuD` (quads, `cc_width = 7.2 µm`), the lowest phase margins
are at `ll`, `sf`, 125 °C and 2.97 V (62.25° midpoint, 62.38° low, 61.96° high
after layout; 67.11° at the opposite `hl`, `ff`, −40 °C, 3.63 V corner), the
lowest midpoint unity-gain frequency at `lh`, `ss`, 125 °C and 2.97 V (75.19
MHz), the tightest rising slew rate at `lh`, `ss`, −40 °C and 3.63 V (94.86 V/µs
against 90.75 V/µs, 4.5 % margin), and the longest extracted settling times
43.775 ns rising (`hh`, `ss`, 125 °C, 3.63 V) and 31.225 ns falling (`lh`, `ss`,
125 °C, 3.63 V).

The paragraphs and table below record the earlier passive-corner progression on
`sky130A` before the spec itself named the passive corners (measured with
`sky130_passive_sweep` and `sweeps/sky130A_passives.txtpb`, which went with the
in-process sweep, across `ll`, `lh`, `hl` and `hh`, 180 PVT conditions, 5,048
measurements): the rows engine's layout with the pair and the mirror kept clear
on 2026-10-19 (at up to 1.98 V, above the 1.95 V up to which SKY130's models are
valid); the pre-dummy picture's layout before diffusion stress on 2026-10-30 (at
up to 1.95 V, [proposals/done/signoff.md](../../docs/proposals/done/signoff.md),
step 6b-2, and [finding 8](#8-dummies) /
[The well tap between the tail and the pair](#the-well-tap-between-the-tail-and-the-pair));
and the single-row stick diagram's layout (CC 14.615 × 26 µm, RZ laid across,
`compensation_gap = 0`, with dummies, fill and stress) on 2026-11-26 (at up to
1.95 V). Before 2026-12-02, the ordinary nominal-passive specification (633
measurements per report, typical passives only) gave minimum midpoint phase
margins of 74.18° schematic and 73.50° in the pre-dummy picture (73.68° in the
quads layout on 2026-12-01; 73.20° in the rows engine on 2026-10-19) on
`sky130A`, and 68.79°/68.40° (low/high) before and 67.15°/66.78° after layout
(68.71°/67.07° midpoint) on `gf180mcuD` with its 0.56 µm input pair and 18 µm
square CC (68.25°/67.88° before and 66.67°/66.32° after, 68.17°/66.59° midpoint,
at 0.5 µm). These model corners and samples are evidence of margin, not a
production-yield guarantee.

|  | Schematic (2026-11-26) | Extracted, rows engine (2026-10-19) | Extracted, picture (2026-10-30) | Extracted, diagram (2026-11-26) | Limit |
| -- | -- | -- | -- | -- | -- |
| DC gain, midpoint | 63.47 dB | 63.41 dB | 63.39 dB | 63.43 dB | 54.19 dB |
| DC gain, low output | 55.15 dB | 54.88 dB | 54.81 dB | 54.75 dB | 54.19 dB |
| DC gain, high output | 58.70 dB | 58.50 dB | 58.49 dB | 58.25 dB | 54.19 dB |
| Unity-gain frequency, midpoint | 72.80 MHz | 69.42 MHz | 69.39 MHz | 70.48 MHz | 66.19 MHz |
| Phase margin, midpoint | 64.74° | 64.16° | 64.45° | 64.74° | 60° |
| Phase margin, low output | 65.12° | 64.52° | 64.80° | 65.07° | 60° |
| Phase margin, high output | 64.09° | 63.56° | 63.87° | 64.18° | 60° |
| Slew rate, rising | 88.86 V/µs | 83.99 V/µs | 84.77 V/µs | 87.80 V/µs | Full scale / 20 ns, up to 58.5 V/µs |
| Slew rate, falling | 109.7 V/µs | 103.3 V/µs | 103.7 V/µs | 96.70 V/µs | As rising |
| Settling, rising step | 39.975 ns | 42.025 ns | 41.725 ns | 41.025 ns | 50 ns |
| Settling, falling step | 30.025 ns | 31.375 ns | 31.375 ns | 31.275 ns | 50 ns |
| Supply current, highest | 317.7 µA | 317.5 µA | 317.7 µA | 328.3 µA | 560 µA; within 20 % of 320 µA |
| Offset without mismatch | −0.280 mV | −0.281 mV | −0.285 mV | −0.323 mV | ±0.972 to ±1.188 mV |
| 3-sigma offset, nominal passives (its 95 % bound) | 8.61 mV (10.35) | 8.63 mV (10.38) | 8.63 mV (10.38) | 8.65 mV (10.40) | 10.8 mV |
| Mean offset, nominal passives (its 95 % bound) | 0.28 mV (0.96) | 0.29 mV (0.98) | 0.29 mV (0.97) | 0.36 mV (1.04) | 1.08 mV |
| Area | 1051 µm² | 1443 µm² | 1263 µm² | 1051 µm² | 3500 µm² |

In that 2026-11-26 single-row diagram layout, the lowest phase margins were at
`ll`, sf, 125 °C and 1.95 V; minimum bandwidth at `lh`, ss, 125 °C and 1.62 V;
and longest extracted settling times at `hh`: 41.025 ns rising at ss, 27 °C and
1.95 V, and 31.275 ns falling at fs, 125 °C and 1.62 V (41.725 ns and 31.375 ns
in the picture's layout). The schematic current fell from the original sizing's
439.0 µA maximum (2026-10-18, at up to 1.98 V) to 317.7 µA, 27.6 % less (328.3
µA after layout with stress), and the area from the original 1544 µm² to 1051
µm², 31.9 % less (1309 µm² on the stick diagram before the 2026-11-26
compensation change, 1263 µm² on the pre-dummy picture, 1366 µm² on the rows
engine's layout and 1443 µm² kept clear; 1211 µm² since the 2026-12-01 quads).
The schematic's and the layouts' offsets are of the same 50 samples, each
device's values dealt by its identity (ledare/sim/mismatch.py), and differ by
what the layout does. These 50 samples are low: 400 of ngspice's, in scratch
code, gave 9.32 mV before layout, and 9.53 and 9.38 mV after it in the rows
engine's layouts, without and with the rows kept clear, 12 to 13 % below the
limit, where a bound of 50 samples, 1.20 times the estimate, would be over it.
The 3-sigma offset's bound is 3.7 % within its limit after layout (4.5 % in the
quads layout) because these samples are, so a change that deals other values (a
device renamed or resized) may fail it.

The known MIM extraction artifact in
[finding 5](#5-on-sky130a-extraction-counts-the-mim-capacitors-top-plate-metal-as-coupling-to-its-bottom-plate)
matters to this choice. The quads' extraction with CC in two units adds 37.5407
fF between `n` and `out` (the single-row diagram's, CC in one 14.615 × 26 µm
unit, 38.4017 fF, the pre-dummy picture's 33.5868 fF, the rows engine's 33.5817
fF), beside CC's explicit MIM models. Three 3.9 µm RZ strips passed the native
extraction of the rows engine's layout but, with that parasitic capacitance
removed, the high-output phase margin was only 59.70° at `ll`, sf, 125 °C and
1.98 V (2026-10-18). In those runs, before the spec named the passive corners,
the 4.3 µm strips passed this conservative AC check over the four non-typical
passive corners and all 45 PVT conditions at 0.2, 0.5 and 0.8 VDD: 540 operating
points and 1260 passing expectations, without errors. In the quads' layout with
CC in two units (2026-12-01) the minima are 62.26° at the midpoint, 62.65° at
the low endpoint and 61.76° at the high endpoint, all at `ll`, and the minimum
midpoint bandwidth 73.24 MHz (`lh`), the candidate sweep's
`adopted_two_unit_cc`; with CC in one 14.615 × 26 µm unit in the quads' layout,
its `selected_three_strip`, 38.4845 fF removed, 62.42°, 62.83° and 61.92°
(`ll`), and 73.82 MHz (`lh`); in the single-row diagram's layout (2026-11-26)
62.52° at the midpoint, 62.90° at the low endpoint and 62.00° at the high
endpoint (`ll`, sf, 125 °C, 1.95 V), and the minimum midpoint bandwidth 72.94
MHz (`lh`, ss, 125 °C, 1.62 V); in the pre-dummy picture's layout 62.53°,
62.91°, 61.96° and 71.51 MHz; in the rows engine's, on 2026-10-19 at up to 1.98
V, 62.24°, 62.62°, 61.65° and 71.55 MHz, kept clear, and 62.26°, 62.64°, 61.67°
and 71.41 MHz without the groups. These deliberately perturbed circuits are kept
separate from the verified source extraction, as the reproduction instructions
below describe.

### Reproducing the re-sizing

The candidate sweep, `sweeps/sky130A_1pf.txtpb`, retained the original sizing,
its RZ-only control, the short-strip and two-strip controls, the selected point
with CC in one unit, and the adopted point, `adopted_two_unit_cc`, with CC in
two units as the parameters draw it, and ran the block's gain, operating-point,
transient and area tests through layout. It, the sensitivity grid
(`sweeps/sky130A_sensitivity.txtpb`), the spacing sweep and the passive sweep,
with its `sky130_passive_sweep` tool, went with the in-process sweep
(proposals/done/bazel_sweeps.md, step 3); git keeps them, and the figures here
are of their runs, on the dates given. To sweep sizes again, write a
`ledare_sweep` of the same variants (see [Sweeps](../../docs/sweeps.md)), with
`tests = ["test_frequency_response", "test_operating_point", "test_output_swing", "test_slewing", "test_area"]`
for the candidate sweep's tests. Run the block's full tests — including all five
passive corners on `frequency_response`, `output_swing` and `slewing`, and
nominal-passive mismatch — with `bazel test //blocks/miller_ota:all`. The
block's own reports are correctly labelled; the passive sweep put a chosen
corner's models in place of the typical ones, so that its record held that
corner twice, once labelled `tt`, and no typical passives.

The conservative overlap check is a spec check of the block's own extraction on
sky130A, the adopted point's, of its gain and phase-margin tests, whose block
under test is the sensitivity circuit (sky130_overlap_sensitivity.py):

```sh
bazel build //blocks/miller_ota:sky130_overlap_sensitivity_sky130A_report
```

Its report is
`bazel-bin/blocks/miller_ota/sky130_overlap_sensitivity_sky130A_report_0.txtpb`.
The check reads the block's extraction and its LVS report, as the block's own
check after layout does, holds the extracted netlist to the LVS report's GDS,
and removes only parasitic capacitors between `n` and `out`, including their
resistor-network nodes. It retains CC's explicit MIM model and all other
parasitics. Removing all coupling between these nets also removes real fringe
capacitance, so this is a conservative circuit perturbation, not a correction of
the physical extraction. The derived circuit has a distinct name and no LVS
claim. Its report checks the same gain, phase-margin and midpoint-bandwidth
limits over all five passive corners, 45 PVT conditions and three output levels
(675 AC analyses in one run), which `:sky130_overlap_sensitivity_plan_test`
holds as planned. It keeps all of the wiring's resistance, which the block's own
check after layout leaves out
([Extracted wiring](../README.md#extracted-wiring)). Compare it with a
`ledare_sweep` of the block that states no `pex`, whose tests are the physical
acceptance. Until 2026-12-03 the check was a tool that read a completed
in-process sweep's report and its named variant's layout and extraction, which
it saved beside its report.

The sensitivity grid separately varied RZ's resistance and CC's area by
approximately −20, −10, 0, +10 and +20 % at nominal passive models, over all MOS
PVT. It is a schematic sensitivity study using geometry proxies, including the
resistor heads; it does not represent a process distribution. Some enlarged
proxies exceed the placement's height, so the fixed-layout model corners above
are the physical validation.

Each entry below is the minimum midpoint phase margin in degrees / minimum
unity-gain frequency in MHz over the 45 ordinary MOS PVT conditions. Those two
minima can occur at different conditions. Rows vary resistance; columns vary
capacitor area. All points meet the gain and bandwidth limits. The −20 %/−20 %
point fails phase margin at two conditions (59.71° worst); every other point and
the entire ±10 % grid passes these three AC checks. This diagnostic grid does
not replace the fixed-layout passive-corner and transient checks.

| RZ / CC | −20 % | −10 % | nominal | +10 % | +20 % |
| -- | -- | -- | -- | -- | -- |
| −20 % | **59.7 / 94.0** | 64.3 / 86.4 | 68.3 / 79.8 | 71.7 / 74.0 | 74.7 / 68.9 |
| −10 % | 62.4 / 96.3 | 67.2 / 88.6 | 71.4 / 81.9 | 75.0 / 76.1 | 78.2 / 70.9 |
| nominal | 64.7 / 99.2 | 69.8 / 91.5 | 74.2 / 84.7 | 78.0 / 78.8 | 81.3 / 73.5 |
| +10 % | 66.6 / 102.8 | 71.9 / 95.1 | 76.5 / 88.3 | 80.5 / 82.3 | 84.1 / 77.0 |
| +20 % | 65.4 / 107.1 | 69.8 / 99.6 | 73.6 / 92.9 | 76.8 / 86.9 | 79.7 / 81.4 |

## Original sizing and passive sensitivity

The following design measurements describe the original SKY130 sizing: M7 at 300
µA, M6 at 60 µm / 1 µm in twelve fingers, 20 µm square CC and a single 1 µm RZ.
They explain the choices before the 1 pF re-sizing. GF180's sizing is unchanged.
They are retained as historical measurements, not results for the selected
SKY130 parameters.

- **A PMOS input pair, an NMOS second stage.** The inputs sit near ground, at
  the stage's virtual ground, where NMOS switches conduct well and a PMOS pair's
  tail has room. Its bias is a PMOS diode, which a current sink feeds: an output
  of the [mirror bank](../mirror_bank), whose outputs sink current, can bias it
  directly, where an NMOS diode, as the other OTAs have, needs a PMOS mirror
  between them. The second stage's driver is then NMOS, whose gate is the first
  stage's output `y`: for the transconductance that sets the second pole, an
  NMOS is narrower than a PMOS, so it loads `y` less. The pair's bulk is the
  supply, so it shares the supply's well with the tail, the bias and M7: its
  sources sit a few tenths of a volt below the supply (0.15 V on sky130A at fs,
  -40 °C and 0.9 of it), so a well of its own, on `tail`, would take little off
  the pair's threshold, and would cost the well's capacitance on `tail` and a
  row outside wells to keep it apart (the folded cascode's 68.4 fF, finding 3 of
  its README).
- **The retained first-stage sizes.** In the original 2 pF exploration, at the
  corner, temperature and supply extremes, a 1 µm input length with the same W/L
  reduced 3-sigma offset to 6.23 mV, but phase margin fell to 56.9°. A 0.25 µm
  input length gave 20.3 mV and 46.8 dB gain at the low output endpoint. The
  mirror's W/L of 12 was also deliberate: W/L 6, with the balanced original M6
  at 30 µm width, left only 34.4 dB at the low endpoint; W/L 24, with M6 at 120
  µm, loaded `y` enough to leave 51.3° phase margin. Those experiments explain
  the first stage retained in the 1 pF search; they are not new measurements.
- **The driver at the mirror's length.** M6's gate-source voltage is the
  mirror's diode voltage, `x`, when it carries `source_ratio` / `tail_ratio` × 2
  times the mirror's current at the same density, which keeps the offset without
  mismatch small. On sky130A, M6 0.5 µm long (30 µm wide) against the mirror's 1
  µm put it -0.70 to -1.73 mV over the conditions, more than the 0.97 to 1.19 mV
  allowed; 1 µm long and 60 µm wide, as the balance asks, -0.30 to +0.17 mV.
  Both 0.5 µm long, in balance, keep the offset small (-0.27 to +0.24 mV) but
  leave the gain at the output's low end 51.4 dB at sf, 125 °C and 0.9 of the
  supply, against 54.2 dB, as M6, shorter, holds the output less well where it
  leaves its saturation region (M6 alone 0.5 µm long, 51.7 dB); the mirror alone
  0.5 µm long keeps that gain (55.5 dB) but puts the offset without mismatch at
  up to 2.0 mV. So both are 1 µm long. On gf180mcuD the gain has 23 dB to spare,
  and M6 0.5 µm long keeps the offset within 0.25 mV before layout (0.28 mV
  after).
- **A nulling resistor larger than 1/gm6.** With RZ = 1/gm6 the zero would be at
  infinity; larger, it is a zero in the left half-plane near the second pole,
  which adds phase. RZ is a poly resistor rather than a MOSFET in its linear
  region, which would track gm6 over corners but needs a bias of its own: over
  the spec's conditions the phase margin is at least 66.5° on sky130A and 68.2°
  on gf180mcuD (66.6° and 66.6° after layout), and at most about 92° and 80°.
  That margin didn't cover much of the resistor's and the capacitor's spread
  (below), which the spec did not vary then, as its tests named no passive
  corner and so measured with typical resistors and capacitors
  (`docs/internal/decisions/specs.md`, "A test names the passive corners at
  which it measures, ...").
- **The second stage's current sets the rising slew rate.** As the output rises,
  M7 charges the load and CC, and the stage's feedback network, so
  `source_ratio` sets how fast; as it falls, M6, whose gate the first stage
  pulls up, has more than it needs. On gf180mcuD, whose full scale is 1.82 V at
  1.1 of the supply, `source_ratio` 15, 16, 18 and 20 slew rising at 0.91, 0.94,
  1.08 and 1.23 of the limit at the worst condition, and draw at most 458, 479,
  521 and 563 µA: 18 is the ratio that meets both the slew rate and the 560 µA
  budget. On sky130A `source_ratio` 15 slews rising at 1.55 times the limit into
  2 pF, which it was chosen for, and at 2.28 times into the stage's 1 pF (before
  layout; see [Results](#results)).

In that original sizing, RZ's and CC's spread was a risk that the ordinary spec
did not check. The later re-sizing uses the actual model corners above. The
block's sweep, before layout, with RZ's length set for 10 or 20 % less or more
resistance (its sheet resistance over its squares, plus its heads: 0.69, 0.845,
1.155 and 1.31 µm on sky130A) and CC's area 10 or 20 % less or more (on sky130A
a square of 17.89, 18.97 or 21.91 µm), gives the least phase margin over the
spec's conditions. sky130A's column is at its 1 pF load; the one at 2 pF, which
its sizes were chosen for, is as it was measured then (the same variants at 2 pF
give it again within 0.1°):

| RZ, CC | sky130A | sky130A at 2 pF | gf180mcuD |
| -- | -- | -- | -- |
| as drawn | 66.5° | 67.8° | 68.2° |
| RZ 20 % less | 81.3° | 67.0° | 63.2° |
| RZ 20 % more | 48.2° | 58.1° | 65.0° |
| CC 20 % less | 62.3° | 59.4° | 59.5° |
| both 10 % less | 74.1° | 64.6° | 61.8° |
| RZ 10 % more, CC 10 % less | 55.7° | 60.2° | 66.2° |
| both 20 % less | 72.3° | 57.6° | 55.1° |
| RZ 20 % more, CC 20 % less | 47.2° | 53.2° | 60.6° |
| RZ 20 % less, CC 20 % more | 87.5° | 74.4° | 69.5° |
| both 20 % more | 48.3° | 61.0° | 67.8° |

On sky130A, at 1 pF, the risk is RZ large: 20 % more leaves 47.2° to 48.3°
whatever CC does, and 10 % more with CC 10 % less 55.7°, each least at ff, -40
°C and 1.1 of the supply, where the unity-gain frequency is highest (279 MHz as
drawn, against 175 MHz at 2 pF). CC 20 % small alone passes (62.3°), and RZ
small helps: 20 % less leaves 81.3°, and with CC 20 % larger 87.5°, where the
unity-gain frequency, 70.6 MHz, still meets 66.2 MHz (65.5 MHz at 2 pF). Layout
takes nothing off sky130A's least phase margin (66.51° before, 66.56° after). On
gf180mcuD CC 20 % small fails the 60° before layout, which takes 1.6° more
there. How far they spread is the PDKs' to say; RZ and CC were chosen at their
nominal values only, and on sky130A at 2 pF (see [Results](#results)).

### Original results at 1 pF and 2 pF

For the original sizing, before and after layout, the worst case over each
test's conditions:

|  | sky130A | post-layout | gf180mcuD | post-layout | Limit |
| -- | -- | -- | -- | -- | -- |
| DC gain, output at half the supply | 63.72 dB | 63.66 dB | 79.33 dB | 79.43 dB | 54.2 dB |
| DC gain, output at its low end | 55.81 dB | 55.51 dB | 77.59 dB | 77.65 dB | 54.2 dB |
| DC gain, output at its high end | 58.77 dB | 58.52 dB | 77.89 dB | 77.37 dB | 54.2 dB |
| Unity-gain frequency (1 pF, 2 pF) | 90.8 MHz | 85.5 MHz | 96.2 MHz | 94.6 MHz | 66.2 MHz |
| Phase margin | 66.5° | 66.6° | 68.2° | 66.6° | 60° |
| Slew rate, rising | 135.5 V/µs | 127.9 V/µs | 98.3 V/µs | 94.2 V/µs | 59.4, 90.8 V/µs at 1.1 of the supply |
| Slew rate, falling | 224.7 V/µs | 205.6 V/µs | 215.8 V/µs | 220.7 V/µs | as rising |
| Settling, rising step | 26.2 ns | 27.4 ns | 37.4 ns | 38.8 ns | 50 ns |
| Settling, falling step | 28.1 ns | 29.2 ns | 25.8 ns | 26.9 ns | 50 ns |
| Supply current, highest | 439.0 µA | 436.4 µA | 521.2 µA | 518.3 µA | 560 µA, and within 20 % of 440 and 500 µA |
| Offset without mismatch | -0.30 mV | -0.30 mV | 0.23 mV | 0.27 mV | ±0.97 to ±1.19 mV, ±1.49 to ±1.82 mV |
| 3-sigma offset (50 samples) | 8.78 mV | 9.40 mV | 6.45 mV | 6.38 mV | 10.8 mV, 16.5 mV |
| Mean offset | 0.72 mV | 0.03 mV | 0.39 mV | 0.36 mV | 1.08 mV, 1.65 mV |
| Area | 1544 µm² |  | 2930 µm² |  | 3500 µm² |

On gf180mcuD the parameter files now keep the pair and the mirror clear of other
nets' columns, in a cell of the same size: after layout, the figures above move
by 0.8 % or less (the rising slew rate is 95.0 rather than 94.2 V/µs, the phase
margin 66.55° rather than 66.60°, and the 3-sigma offset is the same; see
[Keeping columns off the pair and the mirror](#keeping-columns-off-the-pair-and-the-mirror)).

The phase margin is least at ff, -40 °C and 1.1 of the supply on sky130A, and at
sf, 125 °C and 0.9 of it on gf180mcuD; the unity-gain frequency at ss, 125 °C
and 0.9 of the supply on both; the rising slew rate, which M7's current sets, at
ss and 1.1 of the supply, where the full scale is largest (125 °C on sky130A,
-40 °C on gf180mcuD). The tightest margins are the gain at sky130A's output's
low end, 2.4 % after layout (at sf, 125 °C and 0.9 of the supply, where M6
leaves its saturation region first), and the rising slew rate on gf180mcuD, 3.8
% after layout, with the supply current's budget, 7.4 %: they pull against each
other (see Design). A third to a half of what layout takes off the rising slew
rate, though (36 % on sky130A, 48 % on gf180mcuD), is `out`'s coupling to
`ibias` in M7's row, which no current buys back (finding 10). On gf180mcuD the
3-sigma offsets before and after layout are of the same samples, each device's
values dealt by its identity, and differ by what the layout does, 1 %; their 95
% bounds, 7.75 and 7.67 mV, are 53 % within the limit. The original sizing's on
sky130A were of ngspice's draws, in the netlist's order, which extraction lists
the fingers in. Each estimate has a standard error of 10 % over 50 samples.

On sky130A the sizes were chosen at 2 pF, the load that the spec drove there
before it took the stage's 1 pF, and their margins show it. At 2 pF the
unity-gain frequency was 80.1 MHz before layout and 75.7 MHz after, the phase
margin 67.8° and 66.9°, the rising slew rate 92.1 and 86.7 V/µs and the falling
173.6 and 162.8 V/µs, and the steps settled in 33.9 and 35.6 ns rising and 25.3
and 26.2 ns falling. At 1 pF, before layout, the unity-gain frequency is 13 to
59 % higher at every condition, the rising slew rate 39 to 55 % higher, and the
rising step settles 13 to 36 % sooner; the phase margin is higher at every
condition but the worst, ff, -40 °C and 1.1 of the supply, where it is 1.3°
lower, and the falling step settles 6 to 13 % later at every condition. The
gains, the offsets, the supply current and the area don't depend on the load. So
after layout 1 pF leaves 29 % of margin on the unity-gain frequency (14 % at 2
pF), 115 % on the rising slew rate (46 %) and 42 % on the settling time (29 %),
but none more on the phase margin (10.9 % against 11.6 %), with the current and
CC chosen for 2 pF: up to 439 µA, where the folded cascode's closest sizes for
the same load, which don't pass its spec, draw 200 to 300 µA (see
[Spec](#spec)), and CC over 27 % of the cell.

Those margins motivated the 1 pF re-sizing above. The first-order
nulling-resistor estimate `(1 + C_L/CC)/gm6` suggested a smaller RZ when halving
the load, but nominal RZ tuning alone did not cover the model's passive spread.
Joint current, CC and resistor-geometry exploration was needed.

Against the folded cascode on gf180mcuD, for the same stage, before layout: this
amplifier draws 521 rather than 557 µA and takes 2930 rather than 3469 µm² (the
folded cascode's rows engine's layout; its routing picture's takes 3256 µm²),
and the stage settles in 37.4 and 25.8 ns (rising and falling) rather than 36.7
and 38.9 ns, while its spec asks for a unity-gain frequency of 66.2 rather than
39.7 MHz, and a slew rate, which the folded cascode's doesn't. Its gain is 77.6
rather than 64.6 dB at the output's ends, and its 3-sigma offset 7.85 rather
than 7.31 mV.

## Layout

The layouts are frames of rows side by side, drawn from the block's stick
diagram since its port (`miller_ota.stk`; see
[The stick diagram](#the-stick-diagram)), which holds the two constructions that
its routing pictures drew, one per PDK (proposals/done/composition.md, section 3
and step 7). As the pictures drew them, they were **70.01 × 34.90 µm (2443 µm²)
on gf180mcuD**, with a dummy at each end of every row but the driver's (see
[finding 8](#8-dummies)), its supplies' and output's wires and its rails 0.9 µm
wide for GF180MCU's electromigration limits (see
[Electromigration](#electromigration)), its frames aligned at their bottom rails
(see [The bottom rails on one line](#the-bottom-rails-on-one-line)), `out`'s
lane to CC on `m4` at its least (see [`out`'s lane on m4](#outs-lane-on-m4)), a
third well tap in its second stage for GF180MCU's LU.7 (see
[The third well tap of gf180mcuD's second stage](#the-third-well-tap-of-gf180mcuds-second-stage)),
its input pair 0.56 µm long for GF180MCU's MP.9 (see
[The input pair at twice the least on gf180mcuD](#the-input-pair-at-twice-the-least-on-gf180mcud)),
and **42.26 × 34.43 µm (1455 µm²) on sky130A**, with a dummy at each end of
every row and a well tap between the tail and the pair, which holds every
diffusion within sky130A's 6 µm of a tap (see
[The well tap between the tail and the pair](#the-well-tap-between-the-tail-and-the-pair)).
At the least widths, as the port drew them, they were 1934 and 1240 µm², 11.2 %
and 14.1 % smaller than the rows engine's layouts, 2177 and 1443 µm², which the
sections after [Before and after](#before-and-after) describe as they were.

### The common-centroid quads

Since the sign-off rework (2026-12-01) the input pair and the mirror are quads,
two rows each, in both cores, and every rule of the sign-off is met on both
PDKs; on 2026-12-01 the cells were **57.24 × 55.85 µm (3197 µm²) on gf180mcuD**
and **30.42 × 39.80 µm (1211 µm²) on sky130A**, against the 3500 µm² limit.
Since 2026-12-02, widening `gf180mcuD`'s `cc_width` from 6.805 to 7.2 µm for
passive-corner phase margin makes `gf180mcuD` **57.64 × 55.85 µm (3219 µm²)**,
keeping `sky130A` unchanged at 1211 µm².

- **The pair** is `M1 M2 | M1 M2` over `M2 M1 | M2 M1`, two fingers a place, a
  dummy at each row's end: four places a member, a common centroid with equal
  second moments, the precise level's, which one mirrored row of two places a
  member couldn't give (centroids 3.12 µm apart on sky130A, 4.32 µm on
  gf180mcuD). The upper row turns its sources and drains down and the lower row
  up, to one channel between them of five tracks, `x1`, `y1`, `tail`, `x2`,
  `y2`, each row's drains on its own side of `tail`, and a `mirror_y` over the
  two rows, `x` paired with `y`, holds them alike: each drain's track runs
  beside `tail` once near and once far, and each column crosses `tail` once. So
  M1's drain and M2's couple to `tail` alike, 0.4187 against 0.4186 fF per
  finger on sky130A and 0.4956 against 0.4951 on gf180mcuD, where the single
  row's channel, `x` between `y` and `tail`, had `x` 20 % above `y`. `x`'s and
  `y`'s columns land in the channel's middle and leave it down through the lower
  row, over its contacts, to a link track below the pair; columns beside the
  mirror's rows carry them on. The pair states
  `same_metal([part("M1"), part("M2")], coverage = "equal")`: with two cuts at
  every via the lowering otherwise stood `x`'s column over M1's gates in the
  lower row on sky130A, 6.4 % of their area against M2's 1.2 %.
- **The mirror** is `M3 | M4` over `M4 | M3`, two fingers a place sharing their
  drain, so that every finger has a gate on each side and the rows end on `vss`,
  where one finger a place ended a diffusion at every finger; a `vss` tap row
  stands between its rows (`mid`), for sky130A's 6 µm, and on gf180mcuD because
  its butted rows can't stand beside each other.
- **gf180mcuD's core** has a well tap between the tail and the pair
  (`well_tail`), as sky130A's has: it holds the pair's well's tap contacts to
  GF180MCU's LU.7 (2.6 % without it), lets the tail's row be butted (LU.8, with
  M7's rows, which the block declined for 1.5 % of its area before), and keeps
  `ibias`'s gate access apart from the inputs'. `ibias`'s run to the second
  stage over the right half has a mirror image over the left, a free end that
  the core's `mirror_x` places, without which `inn` coupled 0.37 fF to `ibias`
  against `inp`'s 0.32; `tail`'s columns stand outside the inputs', which
  screens them alike from the `vdd` and `vss` columns beyond.
- **No single cuts.** The diagram states none: every connection holds two cuts
  on both PDKs, which the gf180mcuD cell pays for with 2.6 µm of height.
- **CC is taller and narrower** (the user's suggestion), as the quads made the
  cores taller: 6.805 × 47 µm on gf180mcuD on 2026-12-01 (from 18 × 18), 662.1
  fF against 661.9 by GF's model — widened on 2026-12-02 to 7.2 × 47 µm, 699.2
  fF, to clear 60° phase margin across all five passive corners — and on sky130A
  two units of 16.4 × 11.51 µm in parallel (from 14.615 × 26 µm), 773.4 fF
  either way. A unit of SkyWater's MIM is at most 30 µm a side, so sky130A's CC
  is two (`cc_multiplier`), on one bottom plate, turned a quarter
  (`turned = {part("CC"): 270}`) so that they stand one above the other and its
  bottom plate's strip runs along its top. An `m4` strap from `out`'s column
  joins that strip, where an `m4` track of the core joined the plate's strip on
  its left before, and `y`'s lane down to RZ beside it is `m2`, as CC's plate on
  `m4` now faces it. One unit of 12.655 × 30 µm, as long as the MIM allows, was
  the first version, which left the core's height unused above it. CC's `m4`
  stands 1.11 µm below the cell's top edge on sky130A (1.09 µm before the quads)
  and 2.3 µm on gf180mcuD, which keeps an `m4` lane there for a parent's trunk.
- **sky130A's core PMOS hold V_GB to a figure of the block's own**, 2.45 V in
  place of Ledare's 1.95 V estimate, for `inn`'s excursion below `vss` while the
  stage slews (see [Sign-off](#sign-off)).

Of the 24 size variants that framework_tests draws, the diagram draws 13 (11
before): the mirror's twice the fingers or the length on both PDKs now draw, and
sky130A's pair at twice its fingers or length no longer does. Its rows then
stand wider than the tail's row, and three constraints refuse it in turn. The
diagram writes `tail`'s columns within the tail row's ends and outside the
pair's rows', and with the pair's rows the wider no place lies between, so the
expansion refuses them. Freed of the tail row's ends (`unordered`, as on
gf180mcuD), they expand, but the tail row's wire writes them in an `among` with
that row's `tail` contacts, which holds them within those contacts and so still
within the pair's rows, and the lowering refuses them. With that wire written
`tail_left`, its contacts, `tail_right` as well, as on gf180mcuD, they and the
inputs' columns then find no room between the pair's rows and the `vdd` columns
within the top rail. `vdd`'s columns beyond the rails too, as on gf180mcuD, were
tried: the pair at twice its length then drew, but at twice its fingers the
lowering's solve reached its work limit, the mirror at twice its fingers stopped
drawing, and the inputs' couplings to `vss` came 0.0205 fF apart, past the
symmetry test's 0.016 fF.

### The stick diagram

The block draws from `miller_ota.stk` (proposals/done/stick_blocks.md, step 5),
which holds both PDKs' constructions by frames per variant: gf180mcuD's `core`
and sky130A's are alternatives of one label, each under its `when`, the second
stage's frame is gf180mcuD's alone, and the compensation is shared
(docs/internal/decisions/routing.md, "A frame takes `when`, as an entry does,
..."). The sections below describe the pictures that it replaced, whose
constructions it keeps. At the port its cells were 70.01 × 35.05 µm (2454 µm²)
on gf180mcuD, 0.5 % larger than the pictures' 2443 µm², and 41.67 × 31.41 µm
(1309 µm²) on sky130A, 4.6 % smaller than 1373 µm². On 2026-11-26, laying RZ
across (`90°`), drawing CC taller and narrower (`14.615 × 26 µm`) and closing
`compensation_gap` to `0` on sky130A brought sky130A's cell to **33.445 × 31.435
µm (1051 µm²)**, 19.7 % smaller than 1309 µm² (`gf180mcuD` is unchanged, 2346
µm²). Every expectation of the spec passes after layout (sky130A's gain at a low
output 54.75 dB, its tightest), and the sign-off's ratings are unchanged;
gf180mcuD's route end pads (DMF.5) leave 28 landings without a pad since the
lowering keeps their room (38 at the port), where the pictures left 26.

**What it writes otherwise than the pictures:**

- On sky130A, the strap that levels the core's ground rail with RZ's tap's is
  `m2`, where the picture's run from `vss`'s column to RZ's tap was `m4`. A
  strap that lists a rail of each frame lands on the ground rail's end by a
  stack of its own, and an `m1` to `m4` stack there left `out`'s `m3` column no
  room within the rail.
- `vdd`'s columns stand beyond the tail's ends on sky130A, as the rows place the
  tail narrower than the input pair.
- On sky130A it states
  `same_metal([part("M3"), part("M4")], coverage = "equal")`, which the
  picture's drawing held without a statement. Without it the lowering stood
  `x`'s track over the ends of M3's gates, and the mirror's same metal was 85 %
  of its tolerance apart.
- sky130A's input pair's dummies' gates are strapped to the well tap above them
  by the `vdd` rail's `gate(input)`, the pictures' rail straps of gates.

**The inputs' crossing, its outer tracks mirrored.** The crossing above the core
is a half turn (`half_turn(..., within = [t3, t0])`), and on each of its outer
tracks, `t3` and `t0`, one input's wire runs from its column to a step column
and the other's from a free end to its own. Each of those two tracks is also its
own mirror image across the core's axis, as the picture drew it, which the
diagram states with a `mirror_x` over each alone (`within = [t3, t3]` and
`[t0, t0]`), pairing the inputs' columns and `ibias` with itself and leaving the
step columns out; a `mirror_x` over all four tracks contradicts the geometry on
both PDKs. Without them the lowering stood the step columns and the free ends
where it chose, unlike their images, and the inputs' couplings to what lies
below the crossing came apart:

|  | Picture | Diagram without them | Diagram | Limit |
| -- | -: | -: | -: | -: |
| sky130A: `inn`'s and `inp`'s couplings to `out` | 12.5 % (0.530 / 0.528 fF) | 94.2 % | 11.6 % (0.509 / 0.507 fF) | 0.015 fF apart |
| gf180mcuD: `inn`'s and `inp`'s couplings to `vss` | 59.0 % (0.713 / 0.724 fF) | 90.0 % | 13.7 % (0.756 / 0.758 fF; 38.9 %, 0.691 / 0.698 fF, at the port) | 0.017 fF apart |

Every mirrored capacitance of the inputs is then within 39 % of its tolerance on
both PDKs, gf180mcuD's as the diagram draws since the lowering keeps the room of
DMF.5's end pads. Ordering the step columns and the free ends against `ibias`'s
column instead, by `left_to_right`, moved both comparisons past their tolerance
(106 % to 314 %): the mirror images hold what the picture's drawing did, where
orders against one column don't.

**The columns that only pass a row are unordered against it.** `columns` would
order each column against the end of every band whose height it reaches, and a
side that holds at the parameters' sizes is false where a wider pair or tail row
places the ends the other way. So the columns that pass a row, joining nothing
of it, or that stand on its gates where their vias put them, are `unordered`
against it (proposals/done/stick_column_places.md, step 2): `vdd`'s against the
tail, the input row, the substrate's and the ground's rails, and on sky130A the
source row; the inputs' against the tail, and on sky130A the source row; and on
sky130A `out`'s against the source row and the five rails that it passes. Every
column stays outside the mirror and the driver, and `out`'s outside the input
row, which `keep_clear(input)` and `keep_clear(load)` keep to their own nets.
gf180mcuD's cell is the same, byte for byte; sky130A's is the same but `y_lane`,
`y`'s m4 lane, 45 nm to the right, where the lowering's objective is indifferent
between the two places.

**Sizes it can't draw.** Of the size variants that framework_tests draws, the
pictures drew 11 of 24, and the diagram draws 11: the input pair's and the bias
devices' at twice their fingers or their length on both PDKs, and gf180mcuD's
driver's three, where it drew those three alone before. Of the others, an odd
finger count can't be split between a mirrored row's halves, and the load or the
driver at twice its fingers or length is wider than the rails that `vdd`'s
columns join, `top` and `well`, so that the columns' side of those rails' ends,
which `unordered` doesn't free, as a column's side of a rail that it joins is
how the two join, is written the other way round. The user accepted the narrower
coverage (2026-11-20).

### The pictures

On gf180mcuD, three frames aligned at their bottom rails, the core's ground
rail, the second stage's and RZ's tap's (`align=("ground", "ground2", "rz")`),
each placed about an axis of its own:

- **The core**, the first stage in mirror image about its axis: a `vdd` tap; the
  tail M5 with its diode M8 at its centre; the input pair, its gates up; a well
  tap and a substrate tap; the mirror; a substrate tap. The pair and the mirror
  are interdigitated, `M1 M2 | M1 M2` and `M3 M4 | M3 M4`.
- **The second stage**, in a well of its own: M7 in two rows with a well tap
  above, between and below them, then M6 between substrate taps.
- **The compensation**: on gf180mcuD, CC over RZ turned over (`180°`); on
  sky130A, the stick diagram lays RZ across (`turned = {part("RZ"): 90}`) under
  a taller, narrower CC (`14.615 × 26 µm`), where the pictures drew a `19.5 µm`
  square CC over RZ turned over. Both are centred on the compensation frame's
  axis, with CC's bottom plate's contacts on the left.

The gaps between the frames hold the lanes that join them, columns that the
lowering places: `vdd`'s step (G), `ibias`'s (B) and `y`'s (L) between the core
and the second stage, `out`'s (K) between the second stage and the compensation,
on `m4` from a via on the end contact of M6's drains' track (see
[`out`'s lane on m4](#outs-lane-on-m4)). `vss` runs along the bottom rails'
line, from a landing beyond the core's bracket to the second stage's rail and on
to RZ's tap's, and `y` along the line above it, below the driver, into RZ, its
via down to RZ's `m1` right of the driver's gate metal, of `y`: the lowering's
proof holds the `m1` run apart from that metal, which the picture joins to it
through `m2`, and its order completion stands the via there, as the picture
draws it (decisions/routing.md, "The lowering fills the gap between two shapes
of one net ..."). Each frame stands as tall as its own routing needs, so the
second stage's top rail stands 2.4 µm above the core's: `vdd` steps up from a
landing on the core's beyond its bracket, on `m3` beside `vss`'s strap W, to the
second stage's, taken on to the step on `m1`. On sky130A the core is one stack,
the second stage split across its axis in rows of its own, M7 above the tail and
M6 below the mirror, as the rows engine drew it there, with a well tap between
the tail and the pair (`well_tail`), and the compensation a frame beside it, the
core's ground rail and RZ's tap's rail level (`align=("ground", "rz")`); its
wires are on `m4`, the metal above CC's bottom plate: `out` over the tap rows
between the pair and the mirror, `y` from the axis between them too, below
`out`, to a lane left of CC and down it to RZ, `vss` along the line of the two
rails. The gf180mcuD core's column order doesn't fit sky130A's rows
(composition.md, section 3), so the tail's columns stand outside the inner
inputs' there.

What they draw, and why:

- **The inputs cross the axis above the top tap row**, on four `m2` tracks, a
  half turn about the core's axis; everything else of the core mirrors about it
  (`SYMMETRY`, each declaration within the core's frame, `frame="core"`), but
  `x` and `y`, which have no mirror image.

- **Only the pair's and the mirror's own nets' metal crosses their rows**
  (`keep_clear("input")`, `keep_clear("load")`): the tail's columns, mirror
  images, and `vdd`'s straps, the pair's bulk's, the pair's (`m3` over 2.8 % of
  each member's gate area on gf180mcuD with the rows' dummies, and 15.2 % before
  them, the pair 0.56 µm long, where the straps are 0.9 µm wide, V 0.85 µm
  further in, left of `vdd`'s step, and D as its image; at 0.5 µm 16.5 %, 19.5 %
  with the frames aligned at their tops, 12.5 % at the least widths), and on
  sky130A `y`'s the mirror's.

- **M8's drain joins its gates in its row** (`ibias.sd+g`), and `ibias`'s column
  on the axis lands on the tail's gates' access: composition.md's access to the
  drain on the axis, above the row, and its gates', below it at the same x,
  failed the lowering's proof on gf180mcuD, which nothing could order.

- **The mirror's gates join M3's drains in its row** (`x.sd+g`), so that `x`'s
  column ends at the mirror's `x` track above the row: across the row to an
  access of its gates, the lowering stood it over one of M3's gates on sky130A,
  7.62 % of its gate area under `m3` against M4's 0.375 %, which the matching
  test's same metal refuses. On sky130A `y`'s column, which crosses the mirror's
  row to the driver's gates below, stands on the core's axis below the input
  pair, its own image, held there over the mirror's middle contact: the members'
  gates alike either side. On gf180mcuD no column crosses the mirror's row.

- **The second stage's well stands at least 5 µm from the pair's.** `stage_gap`,
  5.86 µm, is the least gap between the core's and the second stage's rows'
  envelopes, which the wells reach 0.38 µm past on each side, so that they stand
  5.1 µm apart (0.43 µm and 5 µm before step 8c's metal around the matched
  contacts widened the rows' ends); the rows engine's 5 µm stood between its
  frames' boxes, wells included. At 5 µm between the envelopes, the wells 4.14
  µm apart, the pair's well-edge sums were 0.23 and 0.244, 0.0143 apart against
  a tolerance of 0.0149; at 5.86 µm they are 0.202 and 0.214, 0.0114 apart
  against 0.0143, in today's layout (Matching; 0.210 and 0.222 before commit
  f64649eed, 0.223 and 0.235 before step 8c, 0.222 and 0.233 with the frames
  aligned at their tops, 0.228 and 0.240 at the least widths). The routing alone
  needs less. So the bias mirror's M7 stands in a well apart from M8's and M5's,
  which the same well, GF180MCU's MP.13 as one connected n-well, refuses; its
  group asks for no same well (Matching). Measured on today's layout, a band of
  n-well across the gap at the core's well's top joins the wells and passes the
  rule, but leaves M7's well edges and distance as they were and takes the pair
  apart by 0.0138 against 0.0144 at 1 µm tall, 0.0140 and 0.0141 against 0.0144
  at 2 and 3 µm, 96 to 98 % of its tolerance; a band 6 µm tall (0.0151 against
  0.0145), the wells joined along their whole height (0.115 against 0.014), or
  the gap closed, which also leaves no room for its lanes, fails the pair; and
  M7's rows in the core's well, as sky130A's picture draws them, would mean
  rewriting the picture.

- **sky130A's compensation closes `compensation_gap` to 0** (auto; routing set
  1.66 µm between the core's rows and the compensation's box in the single-row
  layout; the spacing sweep, `sweeps/sky130A_spacing.txtpb`, which went with the
  in-process sweep, measured on that layout, adopted on 2026-11-26, CC in one
  14.615 × 26 µm unit; the symmetry test's limit is 0.01 fF and 1 % of the
  larger):

  | `compensation_gap` | Cell | `inn` to `out` | `inp` to `out` | Apart, of the limit |
  | -- | -- | -- | -- | -- |
  | 0 (the 1.66 µm that the routing needs) | 33.445 × 31.435 µm (1051 µm²) | 0.5131 fF | 0.5216 fF | 0.56 |
  | 3 µm | 34.785 × 31.435 µm (1093 µm²) | 0.5089 fF | 0.5161 fF | 0.48 |
  | 5 µm | 36.785 × 31.435 µm (1156 µm²) | 0.5089 fF | 0.5071 fF | 0.12 |
  | 7 µm | 38.785 × 31.435 µm (1219 µm²) | 0.5089 fF | 0.5034 fF | 0.36 |
  | 9 µm | 40.785 × 31.435 µm (1282 µm²) | 0.5089 fF | 0.5058 fF | 0.20 |

  All five variants pass DRC (0 rule violations, 0 guideline findings), LVS and
  symmetry. On the earlier pre-dummy picture, gap 0 (1.87 µm) measured 0.3495 fF
  for `inn`–`out` against 0.3655 fF for `inp`–`out` (1.17 of the limit,
  failing), 3 µm measured 0.3422 against 0.3576 fF (1.14, failing) and 5 µm
  measured 0.3393 against 0.3468 fF (0.56). On the single-row stick diagram with
  the previous 19.5 × 19.5 µm CC and upright RZ, gap 0 (1.66 µm) already
  measured 0.5131 against 0.5210 fF (0.52 of the 0.0152 fF limit), and on its
  14.615 × 26 µm layout, adopted on 2026-11-26, gap 0 measured 0.5131 against
  0.5216 fF (0.56 of 0.0152 fF). On the quads' layout, CC in two units
  (2026-12-01), gap 0 measures 0.5417 against 0.5420 fF (0.02 of the limit; see
  [The common-centroid quads](#the-common-centroid-quads)). On gf180mcuD the
  compensation stands beside the second stage, and `out` couples nothing to the
  inputs.

- **sky130A's frames align at the ground rail and RZ's tap's rail**
  (`align=("ground", "rz")`), whose middles so stand level, and `vss`'s run
  along their line, from a landing beyond each rail's bracket, which stands at
  its middle, lands on both. Aligned at their rows' bottoms, RZ's rail stood 50
  nm higher, as RZ's row's envelope holds its tap's implant, which reaches
  further below its rail than the ground tap row's envelope, its rail, does; the
  first pictures drew the ground rail 100 nm taller to meet it. A step between
  two lines would need 0.63 µm between its runs, which the expansion orders a
  spacing apart, and a track below both a track's height across the cell.

- **sky130A's `y` leaves the axis between the well tap and the substrate tap**,
  below `out`, for its lane (L), which so passes CC's lines as well as RZ's and
  stands left of CC. The first picture ran `y` from the axis between the mirror
  and the driver, where its lane passed RZ's lines only: with a short single RZ
  strip under a taller driver row, as `sky130A_1pf`'s original sizing and its
  short-strip control draw them, the proof found nothing that kept `y`'s run
  from CC's terminals, and those layouts failed to draw. The run costs 630 nm
  between the two tap rows, 0.18 µm of the cell's height.

- **gf180mcuD's frames align at their bottom rails**, so that `vss`'s run along
  their line lands on all three and each frame stands as tall as its own routing
  needs; aligned at their tops the core stood as tall as the second stage: the
  cell was 3.30 µm taller as commit b542cbaf7 drew it, and 2.12 µm taller with
  its bottom rails level too
  ([The bottom rails on one line](#the-bottom-rails-on-one-line)).

- **On gf180mcuD `vdd`'s step to the second stage's top rail lands on the core's
  beyond its bracket**, the rail taken on to it. Its run landed at the rail's
  end within the bracket, beside `vdd`'s strap V's landing, while the top rails
  stood level; with both 0.9 µm wide ([Electromigration](#electromigration)),
  `inp`'s column, V's landing and the run's needed 0.22 µm more than the rail
  reaches right of `inp`'s gates, which the lowering can't widen, as the rows
  set it. Beyond the bracket, a bias twice as long, which widens the tail's row
  to where the landing stood, draws too. The step (G) stands on `m3` between V
  and `vss`'s strap W, which stand 0.85 µm further in and 0.33 µm further out
  for it, and D and S as their images: right of W, or on `m2` under W, nothing
  ordered the step's landing on the core's rail against the second stage's
  straps to its top rail, which the proof lacked apart (`top.landing.3` and
  `source_0.vdd.sd.strap`).

- **The pins**: the inputs' and `ibias`'s reach the top edge, where the
  schematic says that a parent joins them; `out`'s, `vdd`'s and `vss`'s are
  straps over the cell's height (`↕`): each supply's a pair either side of the
  core's axis, and on gf180mcuD one more each beside the second stage, where
  `out`'s strap and a second `ibias` pin stand; on sky130A `out`'s a pair either
  side of the axis. The inputs' pins are their whole columns (`pin = True`,
  stick_format.md, "Edges and pins"), from their gates through their crossing's
  vias to the top edge, 13.135 µm tall on gf180mcuD and 13.57 µm on sky130A, as
  the rows engine's ran from the pair's gates. Unmarked, a port's pin is the one
  wire that its label touches, here the column from the crossing's top via to
  the edge, 0.33 and 0.315 µm tall, shorter than the pad of the via that a
  parent lands on a pin. The mark changes the pins alone: the metal drawn is the
  same, and so are the spec's figures after layout (its qualification table).
  Python's `Layout.connect`, until stick_hierarchy.md's step 9 deleted it,
  joined the three top-edge pins with a trunk across the cell on both PDKs: a
  scratch parent that placed the block, the inputs and `ibias` its ports, joined
  each at y = 25.92 µm on gf180mcuD and 30.63 µm on sky130A, the trunk's middle
  (measured at commit 3b891e2f4; no test pinned it). On sky130A's layout adopted
  on 2026-11-26 (14.615 × 26 µm CC, `compensation_gap = 0`), the compensation's
  `m4` stands below the cell's top edge at y = 31.155 µm: CC's `n` plate reaches
  y = 29.865 µm (1.290 µm short) and `out`'s column reaches y = 30.065 µm (1.090
  µm short; `capm` reaches 30.100 µm, 1.055 µm short), against 29.805 µm (1.325
  µm short of 31.130 µm) with the 19.5 µm square CC before it. Matching CC's
  height to the core's (14.115 × 26.915 µm) put `out`'s `m4` at y = 31.120 µm,
  only 0.035 µm short of the edge, so CC stops at 26 µm. Earlier, before the
  well tap between the tail and the pair stood the edge 0.57 µm higher (to 31.04
  µm, with `out`'s column at 30.165 µm and CC's `n` plate at 29.965 µm, 0.875 µm
  short), it had been 0.305 µm short, less than an `m4` wire and its spacing,
  and the trunk found no room on sky130A (proposals/framework_feedback.md, "A
  parent's `connect` across a block needs a free `m4` lane below the edge that
  its pins reach, ...").

Neither picture's labels depend on a device's finger count, so neither refuses
one by name, as the folded cascode's and the resistor-load preamplifier's do
(`drawable` refuses only a PDK without a picture, and `stage_gap` on sky130A).
The framework tests' size variants (`framework_tests`,
`miller_ota_size_variants_golden`) say which sizes they draw: the input pair's
fingers or length doubled, and the bias's length doubled, on both PDKs; every
change of the driver's on gf180mcuD; and on sky130A every one of the 1 pF
sweep's variants (`sweeps/sky130A_1pf.txtpb`, which git keeps), their
compensations CC 19.5 or 20 µm square, or the selected variant's 14.615 × 26 µm,
over one RZ strip 0.69 to 1 µm long, two of 2.2 µm or three of 3.9 or 4.3 µm. A
mirror with twice the fingers or twice as long, and on sky130A a driver, reaches
as wide as the tap rows, leaving no room for the supplies' straps that the
picture stands beside it, which `draw` refuses as a claim that the contacts
contradict; M8's fingers doubled leave its gates' access too near its diode's
bus for the proof (proposals/framework_feedback.md, "`draw` can't order an
access's escape"), on gf180mcuD since its frames align at their bottom rails: at
their tops the core's gap between its tail and its pair stood 1.11 µm wide to
meet the second stage's bias's gates, which kept the access apart. With that gap
stated `at_least(825)` it draws, 2612 µm², and the cell at the parameter files'
sizes is 2047 µm², 26 more (800 fails), which the block doesn't state: a number
that holds one size's proof
([decisions/blocks.md](../../docs/internal/decisions/blocks.md), "On gf180mcuD
the Miller OTA's frames align at their bottom rails, ..."). An odd finger count
where a mirrored row splits a device is placement's to refuse.

### Before and after

The pictures' current spec results, before and after layout, are in its
qualification table, which this renders from the spec checks' reports, building
them first
([Rendering the tables](../../docs/writing_a_block.md#rendering-the-tables)):

```sh
bazel run //blocks/miller_ota:miller_ota_qualification_table
```

The table below records the port: the worst value of each of the spec's
measurements after layout over its conditions, at the parameter files' sizes,
from the block's own spec tests: the rows engine's layouts (on gf180mcuD the
composition of frames, on sky130A the single stack, both with the pair and the
mirror kept clear) against the pictures', on gf180mcuD at the least widths,
before [Electromigration](#electromigration)'s, which gives its own figures
before and after, and on sky130A before its well tap, with 1.1 of the supply at
1.98 V, above the 1.95 V up to which SKY130's models are valid
([Results](#results) gives later figures, and the qualification table the
current ones). Every one passes on both PDKs, before and after layout, as
before; the Monte Carlo offsets are of the same 50 samples, each device's values
dealt by its identity, and their 95 % bounds in brackets.

|  | gf180mcuD, rows engine | gf180mcuD, picture | sky130A, rows engine | sky130A, picture | Limit |
| -- | -- | -- | -- | -- | -- |
| Cell | 68.51 × 31.78 µm, 2177 µm² | 63.82 × 30.31 µm, 1934 µm² | 45.49 × 31.72 µm, 1443 µm² | 40.32 × 30.76 µm, 1240 µm² | 3500 µm² |
| DC gain, midpoint | 79.26 dB | 79.23 dB | 63.41 dB | 63.39 dB | 54.19 dB |
| DC gain, low output | 77.54 dB | 77.51 dB | 54.88 dB | 54.82 dB | 54.19 dB |
| DC gain, high output | 78.03 dB | 78.02 dB | 58.50 dB | 58.49 dB | 54.19 dB |
| Unity-gain frequency | 93.97 MHz | 94.04 MHz | 80.34 MHz | 80.35 MHz | 66.19 MHz |
| Phase margin | 66.20° | 66.52° | 73.20° | 73.43° | 60° |
| Slew rate, rising | 93.75 V/µs | 94.52 V/µs | 85.90 V/µs | 86.41 V/µs | 90.75, 59.4 V/µs |
| Slew rate, falling | 218.8 V/µs | 219.0 V/µs | 141.5 V/µs | 141.9 V/µs | as rising |
| Settling, rising step | 38.775 ns | 38.675 ns | 37.975 ns | 37.875 ns | 50 ns |
| Settling, falling step | 26.875 ns | 26.975 ns | 25.425 ns | 25.425 ns | 50 ns |
| Supply current, highest | 515.4 µA | 517.6 µA | 317.5 µA | 318.2 µA | 560 µA |
| Offset without mismatch | 0.207 mV | 0.204 mV | −0.281 mV | −0.285 mV | ±1.49 to ±1.82, ±0.97 to ±1.19 mV |
| 3-sigma offset | 6.38 (7.67) mV | 6.38 (7.67) mV | 8.63 (10.38) mV | 8.63 (10.38) mV | 16.5, 10.8 mV |
| Mean offset | 0.36 (0.86) mV | 0.35 (0.86) mV | 0.29 (0.98) mV | 0.29 (0.97) mV | 1.65, 1.08 mV |
| `inn`, `inp` to `out` | none | none | 0.375, 0.373 fF | 0.339, 0.347 fF | 0.01 fF and 1 % apart |
| The pair's drains to `tail`, per finger | 0.357, 0.295 fF | 0.316, 0.279 fF | 0.315, 0.252 fF | 0.242, 0.215 fF | 0.013 fF apart (known) |

The cells are 11.2 % and 14.1 % smaller, narrower and shorter: the pictures'
columns pack at the `m3` pitch, as elsewhere
(proposals/done/routing_pictures.md, "What the rows engine draws that a picture
can't"), and on gf180mcuD the gaps between the frames hold three lanes each, the
least that the lowering needs, but for `stage_gap`'s 5.86 µm (the rows engine's
corridors stood 5 and 2.26 µm wide); on sky130A the compensation stands 5 µm
from the core, where the rows engine's lane and extra gap put CC about 8 µm from
the rows' columns. After layout every figure is within 0.8 % of the rows
engine's, most a little better: the phase margins 0.3° and 0.2° higher, the
rising slew rates 0.8 % and 0.6 % faster. Where the pictures are worse: the gain
at sky130A's output's low end, the tightest margin, is 0.06 dB lower (0.63 dB to
spare rather than 0.69); the supply current is 0.4 % and 0.2 % higher;
gf180mcuD's falling step settles 0.1 ns later; sky130A's `inp` and `inn` couple
to `out` 0.0075 fF apart, 0.56 of the symmetry test's tolerance, where the rows
engine's were 0.0025 fF apart (0.18), though each couples less; and the pair's
well-edge sums on gf180mcuD are 0.81 of the matching test's tolerance apart,
against 0.75 (Matching).

On gf180mcuD the picture's `out` column, which it draws between the second stage
and the compensation, first stood over the second stage's rows, 4.4 µm in from
their right end, as nothing ordered it against them past the columns over them
([decisions/routing.md](../../docs/internal/decisions/routing.md), "A row is
ordered against the nearest item beyond each of its brackets, ..."). It stands
beside them since, the compensation 0.585 µm further right, and the table's
gf180mcuD picture figures are that layout's: its cell, and its measurements,
each within 0.05 % of the first layout's.

### Electromigration

`:miller_ota_<pdk>_electromigration` holds every wire and cut to the PDK's
limits at the use's junction temperature, 125 °C on gf180mcuD and 90 °C on
sky130A, at the DC state that the spec declares (`idle`) and over its activity
(`slewing`, below), at every MOSFET corner with every passive corner and each
supply of the use, with the current leaving at each pin alone, at its ends and
its middle, and at every pin joined
([proposals/done/electromigration.md](../../docs/proposals/done/electromigration.md)),
as a parent may join a supply at one strap. On gf180mcuD the wires carry the
second stage's 0.377 mA and the supplies' 0.501 to 0.521 mA, the most at ff and
1.1 of the supply, against 0.67 mA per µm of `m1` to `m4` and 0.18 mA a cut of
`via1` and `via2` (GF180MCU's design manual at 125 °C).

The pictures drew every wire at its layer's least width, with one cut where each
landed, and `known_overcurrents` listed 13 shortfalls on gf180mcuD, until step 7
of proposals/done/electromigration.md (commit b542cbaf7). The parameters state
the widths now (`parameters/gf180mcuD.txtpb`):

- **`wire_width`, 0.9 µm**: `vdd`'s and `vss`'s wires from `m2` up, and `out`'s
  on `m2` and `m3` (`width(("vdd", "vss"), 900)` and
  `width("out", 900, layers=("m2", "m3"))` in `techniques`, commit c6f0367c9).
  Two 0.26 µm cuts 0.26 µm apart, in pads 0.06 µm beyond them, need 0.9 µm, so
  where two such wires meet the lowering draws 2 x 2 cuts; at 0.88 µm each would
  be one. `out`'s run onto CC's bottom plate, terminal b, is `m5` within the
  plate's 0.44 µm window, which a 0.9 µm wire doesn't fit, and carries no DC
  current, so the width leaves `m4` and `m5` out, and the via up to it is one
  cut, its pads on them narrow. Its lane to CC, its feed and its column K, is
  `m4` at its least too (see [`out`'s lane on m4](#outs-lane-on-m4)).
- **`rail_width`, 0.9 µm**: every tap row's `m1` rail that carries current, from
  0.38 µm, so that a strap's landing on it is 2 x 2 cuts too; the second stage's
  middle well tap's, since 8b-1, which carries none, at its least (`UNLOADED`;
  see
  [The third well tap of gf180mcuD's second stage](#the-third-well-tap-of-gf180mcuds-second-stage)).
  The frames' top rails, which one `m2` run joined along their line while the
  frames aligned at their tops, stood as tall alike.
- **`vdd`'s run between the top rails landed beyond the core's bracket**, where
  its step does now ([The pictures](#the-pictures)).

The worst ratio of each to its limit, of every condition and pin, before and
after commit b542cbaf7 (the frames then aligned at their tops;
[The bottom rails on one line](#the-bottom-rails-on-one-line) gives what moved
since):

| Net | Layer | Before | After |
| -- | -- | -: | -: |
| `out` | `m2`, the drains' tracks | 1.01 | 0.31 |
| `out` | `m3`, its strap | 2.01 | 0.63 |
| `out` | `via2`, where the strap lands on a track | 2.10 (one cut) | 0.52 (2 x 2) |
| `vdd` | `m1`, the core's top rail | 1.63 | 0.68 |
| `vdd` | `m2`, the run between the top rails | 2.01 | 0.63 |
| `vdd` | `m3`, a strap joined alone at one end | 2.78 | 0.86 |
| `vdd` | `via1` and `via2`, where a strap lands on the top rail | 2.38 (one cut) | 0.61 (2 x 2) |
| `vss` | `m1`, the second stage's ground rail | 1.48 | 0.63 |
| `vss` | `m2`, the runs between the frames | 2.01 | 0.63 |
| `vss` | `m3`, a strap | 2.67 | 0.83 |
| `vss` | `via1`, `via2`, where a strap lands on a rail | 2.10, 2.10 (one cut) | 0.52, 0.53 (2 x 2) |

The worst is now a `vdd` strap that a parent joins alone at one end, 0.579 mA
per µm, 0.86 of the limit; `known_violations` lists nothing. The rest of the
nets' wires, at the least widths, carry at most 0.41 of the limit (`out`'s `m1`
escapes), and the bias's, tail's and first stage's cuts 0.34. On sky130A, whose
limits are higher, the least widths pass as before (finding 7): one `via1` where
a `vss` strap lands on the bottom rail, at sf and 1.083 of the supply and the
low resistances, 0.088 mA, at 0.30, the most, then `vdd`'s `m2`, 0.14 µm, 0.79
mA per µm, 0.28; the parameters state no width there, and its layout is
unchanged.

Its inputs are a differential pair (`M1`/`M2` mirrored), so the spec says which
of its hooks hold each input above the other (decisions/specs.md, "A block with
a differential pair at its inputs declares its steered states, ..."): `slewing`,
the stage stepping across the output's range every phase, the settling time, up
and down in turn, as the slewing test steps it, without pause, which holds each
input above the other in turn (`slewing`'s `steered` in `miller_ota.spec`), in
steps of a 200th of a phase, as the folded cascode's. It wasn't measured at a
1000th, as its tests ran past their 60 s then: on sky130A, which holds a current
by its RMS as well as its averages, the slewing's worst is 0.25 of its limit, an
average one way (`out`'s `m2`), which a finer step moves as little as it moved
the folded cascode's averages, and no figure that the RMS names is above 0.01 of
its limit, its metals' RMS limits being 2.2 times their averages': a fourfold
margin over what the step could misstate. While it slews the tail runs through
one side of the pair, each side in turn, which over the period, by whose average
the limits hold a current, keeps each side near its balanced current: on
gf180mcuD the mirror's diode side's `via2` (`x`) carries 0.36 of its limit
rather than 0.34 at `idle`, and `vdd`'s `m1` 0.67 rather than 0.66; on sky130A
`out`'s `m2` 0.25 rather than 0.23, averaged in one direction; the worst stays
0.86 and 0.60 (on the layout of commit 18d176680, whose frames align at their
bottom rails). The inputs held apart, open loop, a loop saturated for good,
which the stage's input range keeps it from, put twice its current through the
diode side for good (`x`'s `via2` at 0.69 on the layout before commit
18d176680), which is why the spec declares the slewing rather than a state held
apart. Its 75 transients a PDK take 37 s of action time on gf180mcuD and 180 s
on sky130A; the test solves every time of the period, 49 s on gf180mcuD and 34 s
on sky130A at a load of 7 to 14, 58 and 39 s at a suite's load near 40, so its
size is medium (BUILD.bazel).

The cell was 65.10 × 34.19 µm, 2226 µm², from 63.82 × 30.31 µm, 1934 µm², 15.1 %
more, against 3500 µm²; 2021 µm² since the frames align at their bottom rails,
1977 µm² since `out`'s lane is `m4`, 2046 µm² since the second stage's third
well tap, 2073 µm² since the input pair is 0.56 µm long, and 2080 µm² since step
8c's metal around the matched contacts. The supplies' widths and the rails make
it 2.33 µm taller and 0.45 µm wider (2097 µm²), four rails 0.52 µm taller in
each frame; `out`'s three tracks in the second stage's channels, 0.62 µm wider
each, 1.56 µm taller, and its lane between the second stage and the compensation
0.83 µm wider, until the lane moved to `m4`, which the width leaves at its least
([`out`'s lane on m4](#outs-lane-on-m4)).

The spec after layout on gf180mcuD, the worst of each measurement over its
conditions, before and after commit b542cbaf7:

|  | Before | After | Limit |
| -- | -: | -: | -: |
| Cell | 1934 µm² | 2226 µm² | 3500 µm² |
| DC gain, midpoint | 79.23 dB | 79.29 dB | 54.19 dB |
| DC gain, low and high output | 77.51, 78.02 dB | 77.55, 78.05 dB | 54.19 dB |
| Unity-gain frequency | 94.04 MHz | 94.49 MHz | 66.19 MHz |
| Phase margin, midpoint | 66.52° | 66.82° | 60° |
| Phase margin, low and high output | 66.58°, 66.26° | 66.90°, 66.55° | 60° |
| Slew rate, rising and falling | 94.52, 219.0 V/µs | 95.58, 219.2 V/µs | 90.75 V/µs |
| Settling, rising and falling step | 38.67, 26.98 ns | 38.62, 26.98 ns | 50 ns |
| Supply current, highest | 517.6 µA | 520.6 µA | 560 µA |
| Offset without mismatch | 0.204 mV | 0.224 mV | ±1.49 mV |
| 3-sigma offset | 6.38 (7.67) mV | 6.38 (7.67) mV | 16.5 mV |
| Mean offset | 0.354 (0.858) mV | 0.375 (0.880) mV | 1.65 mV |

Every requirement passes. The wider supplies drop less, so the supply current
after layout is 0.1 % below the schematic's 521.2 µA, from 0.7 %, and the offset
without mismatch nearer the schematic's 0.235 mV; the rising slew rate, the
tightest margin, rises with M7's current, 5.3 % above its limit from 4.2 %.
`out`'s wider metal adds little to the 2 pF that it drives: the phase margin and
the unity-gain frequency rise a little, as the drops that moved them are less.
The matching test finds `vdd`'s wider straps over the pair's end fingers, `m3`
over 19.5 % of each member's gate area alike (12.5 % before), and the pair's
well-edge sums 0.222 and 0.233, 0.78 of the tolerance apart (0.81); the symmetry
test the pair's drains 0.3145 and 0.2753 fF per finger to `tail` (0.316 and
0.279), its known shortfall.

### Resistor current

The resistor current tests (`:miller_ota_<pdk>_resistor_currents`, and
`:miller_ota_sky130A_preferred_resistor_currents` for SKY130's preferred 100 µA
per µm, a guideline) hold RZ's current per µm of its three strips' 1.05 µm (1 µm
on gf180mcuD) at the DC states, where it carries none, as CC blocks DC. While
the stage slews, RZ carries CC's charging current: its peak is 121.5 µA per µm
on sky130A (at ff, passives hh, 90 °C and 1.949 V), 1.2 of the preferred 100 µA
and 0.24 of the 500 µA where the models are valid, and 199.4 µA per µm on
gf180mcuD (sf, passives lh, 125 °C, 3.63 V), 0.20 of HRES.11's 1 mA. Neither
check holds a peak: the tests report it unchecked, as neither PDK's source says
whether its figure is an average, an RMS or a peak
(`docs/internal/decisions/signoff.md`, "A block's resistors are held to the
PDK's current figure per µm of their width ...").

### The bottom rails on one line

Commit b542cbaf7's widths left the core's ground rail setting the cell's bottom
on gf180mcuD. The frames stood aligned at their top rows, so that the top rails
stood level for `vdd`'s `m2` run between them, and `vss`'s lane E stepped from
the second stage's ground rail down to the core's, a line below it in the
picture: two 0.9 µm `m2` runs and their 0.28 µm space, 1.18 µm (0.56 µm at the
least widths), for which the lowering widened the core's gap above its ground
rail from 1070 to 2500 nm. Aligned at their tops, the core also stood as tall as
the second stage elsewhere: its gap between its tail and its pair stood 1.41 µm
wide, where its own routing needs 0.26 µm, so that `ibias`'s run below the tail
stood below the B lane's run to the second stage's bias gates, which stood level
with the core's tail.

Three ways, each drawn on gf180mcuD at the parameter files' sizes (scratch
probes over `draw_miller_ota`):

| Frames aligned at | The bottom rails | The top rails | Cell | Lowerings |
| -- | -- | -- | -- | -- |
| their tops (commit b542cbaf7) | a step, E, 1.18 µm | one `m2` run, level | 65.10 × 34.19 µm, 2226 µm² | 17 |
| their tops | one `m2` run, level | one `m2` run, level | 65.10 × 33.01 µm, 2149 µm² | 13 |
| their bottom rails, RZ's tap's too | one `m2` run, level, on to RZ's tap | a step, G, 2.4 µm | 65.43 × 30.89 µm, 2021 µm² | 5 |

- **Level, aligned at their tops**: the picture draws the two bottom rails on
  one line, one `m2` run between landings on both. That states them level as it
  states the top rails level: `place_frames` aligns one row of each frame, and
  the lowering's room widens the core's gap above its ground rail to the 1.32 µm
  that holds the run. 1.18 µm less tall, 77 µm² smaller, but the core still
  stands as tall as the second stage.
- **Aligned at their bottom rails** (`align=("ground", "ground2", "rz")`), the
  layout's since commit 18d176680: each frame stands as tall as its own routing
  needs, the core 28.48 µm, 3.47 µm less than as commit b542cbaf7 drew it and
  2.29 µm less than with the bottom rails level at the tops; the second stage,
  the tallest, sets the cell's height, its top rail 2.4 µm above the core's, and
  the inputs' crossing above the core's top rail stands below the cell's top.
  `vdd` steps between the top rails on a lane of its own, G (see
  [The pictures](#the-pictures) for its place), `vss` runs on one line from the
  core's ground rail by the second stage's to RZ's tap's, its lanes E and M
  gone, and `y` straight into RZ along the line above, its lane J gone. Against
  commit b542cbaf7's layout, 3.30 µm less tall and 0.33 µm wider, for G: 205
  µm², 9.2 %, smaller; against the bottom rails level at the tops, 2.12 µm less
  tall, 128 µm² smaller. `y`'s run stands within RZ's terminal, 0.14 µm above
  where `vss`'s run below it would let it, which lifts the second stage's driver
  0.115 µm.

The size variants that draw on gf180mcuD (`framework_tests`) are 4 to 10 %
smaller: the input pair's fingers doubled 2517 µm² (from 2784), its length
doubled 2260 (2499), the bias's length doubled 2444 (2703), the driver's fingers
one more 2021 (2226), doubled 2198 (2293), its length doubled 2021 (2244). The
bias's fingers doubled draws no longer ([The pictures](#the-pictures)).

What moved, on gf180mcuD:

- **Electromigration**: nothing over its limits, at the same widths. The core's
  top rail carries 0.40 mA, 0.66 of the limit (0.68), and the supplies' cuts
  where a strap lands on it 0.60 (0.61); `vdd`'s `m2` run between the top rails
  is gone, its current on G, `m3`, and the second stage's top rail taken on,
  `m1`, below the worst of either layer. The rest is as it was: `vdd`'s strap
  0.86, `vss`'s rails and runs 0.63, its strap 0.83, its cuts 0.52 and 0.53,
  `out`'s 0.31, 0.63 and 0.52.

- **Matching**: the pair's gates under `m3` alike, 16.5 % of each member's (19.5
  %), as V stands 0.85 µm further in and D as its image; the pair's well-edge
  sums 0.223 and 0.235, 0.81 of the tolerance apart (0.222 and 0.233, 0.78), the
  mirror's 0.0797 and 0.0843 (0.0805 and 0.0856), each well within its
  tolerance; the pair's drains 0.3138 and 0.2746 fF per finger to `tail` (0.3145
  and 0.2753), the known shortfall, 0.0392 fF apart either way; 0 of 223
  parasitics differ from their mirror images', the nearest `inn`'s and `inp`'s
  to `vss`, 0.0040 fF apart (0.0052), against 0.016 fF.

- **The spec after layout**, the worst of each measurement over its conditions
  (its qualification table):

  |  | Aligned at their tops | At their bottom rails | Limit |
  | -- | -: | -: | -: |
  | Cell | 2226 µm² | 2021 µm² | 3500 µm² |
  | DC gain, midpoint | 79.29 dB | 79.30 dB | 54.19 dB |
  | DC gain, low and high output | 77.55, 78.05 dB | 77.56, 78.11 dB | 54.19 dB |
  | Unity-gain frequency | 94.49 MHz | 94.29 MHz | 66.19 MHz |
  | Phase margin, midpoint | 66.82° | 66.60° | 60° |
  | Phase margin, low and high output | 66.90°, 66.55° | 66.67°, 66.32° | 60° |
  | Slew rate, rising and falling | 95.58, 219.2 V/µs | 95.59, 218.9 V/µs | 90.75 V/µs |
  | Settling, rising and falling step | 38.62, 26.98 ns | 38.57, 26.93 ns | 50 ns |
  | Supply current, highest | 520.6 µA | 520.2 µA | 560 µA |
  | Offset without mismatch | 0.224 mV | 0.227 mV | ±1.49 mV |
  | 3-sigma offset | 6.38 (7.67) mV | 6.38 (7.67) mV | 16.5 mV |
  | Mean offset | 0.375 (0.880) mV | 0.378 (0.883) mV | 1.65 mV |

  Every requirement passes. The phase margins are 0.22 to 0.23° lower and the
  unity-gain frequency 0.2 %: `x`, the mirror's gates, has 1.16 fF more, 1.05 of
  it to `vss`, now that the mirror stands 0.18 µm above the ground rail rather
  than 2.5, which lowers the mirror's pole; `y` has 1.17 fF less. The inputs
  couple 0.42 fF more to `ibias`, alike, whose run below the tail stands nearer
  their gates. The offset without mismatch and the mean offset are 3 µV higher,
  against 1.49 and 1.65 mV; the rest moves by 0.3 % or less.

### `out`'s lane on m4

On gf180mcuD `out`'s lane to CC, its feed from M6's drains' track and its column
K, is `m4` (commit b69545f62), which `out`'s width, `layers=("m2", "m3")`,
leaves at its least, and its via up to CC's terminal on `m5` stands on K's top,
from which the `m5` run goes on to the terminal. The feed rises to `m4` through
a via stacked on the track's end contact's via (its `m2` stub has no length), as
a collector's contact joins its track's layer alone. The lane carries only what
charges CC, which a DC state doesn't, so at 0.9 µm on `m2` and `m3`, as commit
b542cbaf7 drew it, it only made the cell wider. The lowering keeps the via's
`m4` pad the capacitor rules' space, 1.2 µm, from CC's bottom plate, `m4` too,
as it kept the hop's via before.

- **The cell**: 64.01 × 30.89 µm, 1977.3 µm², from 65.425 × 30.89 µm, 2021.0
  µm²: 1.415 µm narrower, 43.7 µm² (2.16 %) smaller. The gap between the second
  stage and the compensation is 1.63 µm, from 3.045: K beside the second stage's
  rows, the via on it, and that via's space from the plate. The size variants
  that draw on gf180mcuD (`framework_tests`) are each 1.415 µm narrower too: the
  input pair's fingers doubled 2473 µm² (from 2517), its length doubled 2216
  (2260), the bias's length doubled 2400 (2444), the driver's fingers one more
  1977 (2021), doubled 2154 (2198), its length doubled 1977 (2021).

- **Electromigration**, with the stage slewing (`slewing`): the lane's `m4`
  carries 0.061 mA per µm averaged over the direction with the higher peak, the
  figure nearest its limit, 0.06 of GF180MCU's 1 mA per µm for a current that
  reverses (0.67 for a steady one); the via up from the track, 2 x 2 cuts of
  `via2` on its 0.9 µm `m2` under one of `via3`, and the via up to `m5` on K,
  one cut, carry 0.0171 mA a cut of `via3` and `via4`, 0.06 of 0.28 mA, as the
  hop's vias up to `m5` carried before, and the `m5` run, 0.44 µm wide, 0.02 of
  2.2 mA per µm, as before; `out`'s `m4` was CC's bottom plate alone, 0.00.
  Nothing else moves: the worst is `vdd`'s strap, 0.86.

- **Matching and symmetry**: as before, to the reports' last digit: the pair's
  gates under `m3` alike, its drains 0.3138 and 0.2746 fF per finger to `tail`,
  the known shortfall, and 0 of 223 parasitics differing from their mirror
  images'.

- **The spec after layout**, the worst of each measurement over its conditions
  (its qualification table):

  |  | The lane on `m2` and `m3`, 0.9 µm | On `m4` | Limit |
  | -- | -: | -: | -: |
  | Cell | 2021 µm² | 1977 µm² | 3500 µm² |
  | DC gain, high output | 78.11 dB | 78.10 dB | 54.19 dB |
  | Unity-gain frequency | 94.29 MHz | 94.26 MHz | 66.19 MHz |
  | Phase margin, midpoint | 66.60° | 66.58° | 60° |
  | Phase margin, low and high output | 66.67°, 66.32° | 66.66°, 66.31° | 60° |
  | Slew rate, falling | 218.9 V/µs | 219.0 V/µs | 90.75 V/µs |

  Every requirement passes; the rest is as it was (the DC gains at the midpoint
  and the low output, the rising slew rate, the settling, the supply current and
  the offsets).

- **Drawing**: in 5 lowerings completing 5 orders, as before. One of them keeps
  two pieces of the lane apart, the via up from the track and K, which its `m4`
  feed and its bend at K join; it costs none of the gap, as the via stands 4.15
  µm left of K.

The whole lane on `m5`, its bend at K's top, draws the same cell, 1977.3 µm²,
with one more level of cuts, a `via4`, at the track; the via on K is the smaller
change. With the hop on `m4` from K to a via of its own, as the picture first
drew it, the cell was 1993.2 µm², in 7 lowerings: a completed order kept the
hop's via from K. A width per column or row, which isn't built
(decisions/routing.md, "A width is a statement on nets, ..."), would leave the
lane at its least on `m2` and `m3` (1995.3 µm²), and with the lane on `m4`, M7's
two drain tracks at their least too, a further 10.9 µm² less (1966.4 µm²), but
only with arrays over the overlap of `out`'s 0.9 µm strap and a narrower track
as well: the square of the narrower leaves each landing one cut of `via2`, 1.05
of its limit.

### The well tap between the tail and the pair

sky130A holds its blocks to 6 µm from a tap, SkyWater's distance where the chip
doesn't mark them low tap density
([proposals/done/signoff.md](../../docs/proposals/done/signoff.md), decision 4),
which its descriptor gives. The sky130A core's tail row, M5 with M8, the middle
of its three PMOS rows between its top tap row and the well tap below the pair,
was 8.18 µm from its taps (8.29 µm by step 1's probe, 10.19 µm by the rows'
measure before step 5a). A well tap between the tail and the pair (`well_tail`),
its rail landing on `vdd`'s straps D and V, holds it (5b-2, commit 3b891e2f4).
gf180mcuD's tap rows meet its 20 µm, the worst M7's 9.48 µm, 0.47 of it, and its
picture is its own, so it had none
([decisions/blocks.md](../../docs/internal/decisions/blocks.md), "Where one
construction draws a block on both PDKs, its tap rows go on both, ...") until
the quads, since which its core has one too, `well_tail`, for other guidelines
than the tap distance: the pair's well's tap contacts, 2.58 % of its channels'
area without it against GF180MCU's LU.7's 3 %, are 5.35 % with it, and the
tail's row, beside the tap rather than the pair's PMOS row, is butted (LU.8; see
[The common-centroid quads](#the-common-centroid-quads)). The sign-off test
(`:miller_ota_sky130A_signoff`) holds the sky130A cell to 6 µm.

- **The tap distance** of each sky130A row, its furthest point's, by the shared
  tap geometry (ledare/layout/rows/taps/taps.py):

  | Row | Before | After |
  | -- | -: | -: |
  | M7, the source | 4.56 µm | 4.56 µm |
  | M5, M8, the tail | **8.18 µm, 1.36 of 6** | 4.85 µm |
  | M1, M2, the pair | 4.97 µm | 2.91 µm |
  | M3, M4, the mirror | 4.35 µm | 4.35 µm |
  | M6, the driver | 5.21 µm | **5.21 µm, 0.87 of 6** |

  The worst is then the driver's, where it was, between the substrate tap and
  the ground tap; no row goes in for margin. The sign-off report:
  `M6: 5.210 um, 0.87 of 6 um`.

- **The cell**: 40.32 × 31.33 µm, 1263 µm², from 40.32 × 30.76 µm, 1240 µm²:
  0.57 µm taller, 23 µm² (1.9 %) more, the tail's 370 nm gap to the pair now 310
  nm either side of the tap row.

- **Extraction**: 3071 resistors (2792, +10 %), `vdd`'s network 965 (686, +41
  %), the tap row's rail and contacts being `vdd`'s, and 1621 capacitors (1464).
  The rail stands between the tail's gates' access, on `ibias`, and the pair's,
  on the inputs: each input couples 0.99 fF to `ibias` (1.38) and 3.04 fF to
  `vdd` (2.51), 8.34 fF in all (8.15).

- **The spec after layout** (its qualification table): every requirement passes.
  What moved, before in brackets: the phase margin 73.50° (73.44°), at the
  output's low and high ends 73.76° and 72.89° (73.69°, 72.84°), the unity-gain
  frequency 80.31 MHz (80.35), the gain at the output's low end 54.81 dB
  (54.82), still the tightest margin, 0.62 dB, the slew rates 86.63 and 142.3
  V/µs (86.52, 141.9), the falling step's settling 25.48 ns (25.43), the offset
  without mismatch −285.3 µV (−284.5), the mean offset 289.4 µV, its bound 971.8
  µV (290.4, 972.8), and the supply current 290.9 µA (290.8). The DC gains at
  the midpoint and the high end, the 3-sigma offset and the rising step's
  settling are as they were.

- **Matching and symmetry**: the pair's gates under `m3` alike, 5.62 % of each
  member's, as before; its well-edge sums 0.218 each (0.219); its drains to
  `tail` as before, the known shortfall. 0 of 215 parasitics differ from their
  mirror images'; the nearest the tolerance is still the inputs' coupling to
  `vss`, 0.61 of it (0.60).

- **Electromigration**: the rail shares `vdd`'s current between D and V: `vdd`'s
  `m1`, `m2`, `via1` and `via2` carry 0.15, 0.30, 0.53 and 0.32 of their limits
  (0.16, 0.34, 0.56, 0.34). The worst is as it was, `vss`'s `via1` at 0.60.

- **Drawing**: in 3 lowerings completing 1 order, as before. The framework
  tests' size variants draw, and refuse, as before
  (`miller_ota_size_variants_golden`).

- **Simulating it**: the spec after layout is 67 solver actions, 654 CPU-s, the
  longest 11.8 s (493 CPU-s and 13.0 s before, as the disk cache records them,
  at other loads).

*Rejected:* a tap row above the tail instead, between it and M7's row, which
would hold the tail too, but leave the pair at 4.97 µm and its gates' access
beside the tail's; the same tap row on gf180mcuD, which its 20 µm doesn't need:
64.01 × 32.36 µm, 2071 µm² rather than 1977, 1.47 µm taller, as its rail is 0.9
µm tall (`rail_width`) and the core's inputs' crossing then sets the cell's top
edge, and `ibias`'s coupling to the inputs, 0.68 of the symmetry test's
tolerance, its nearest.

### The third well tap of gf180mcuD's second stage

GF180MCU's LU.7 asks that a region's tap contacts be more than 3 % of the area
of the channels in it, a guideline that the sign-off check holds in each n-well
and in the substrate since proposals/done/signoff.md's step 8b (`tap_contacts`).
M7's well, its 144 µm² of channel, had the taps above and below its two rows, 80
contacts of 3.87 µm²: 2.69 %, 0.90 of the figure, the only region of any block
that fell short. A third well tap, between M7's rows (`well_mid`), its rail
landing on `vdd`'s strap Q, as the user decided on 2026-10-30:

|  | Before | After |
| -- | -: | -: |
| M7's well: contacts, % of its channels' area | 80, 2.69 %, **0.90 of 3 %** | 120, 4.03 %, 1.34 |
| The core's well (M1, M2, M5, M8) | 70, 3.26 %, 1.09 | the same, now the worst |
| The substrate (M3, M4, M6) | 154, 12.0 %, 4.0 | the same |
| Tap distance, worst | M7, 9.48 µm, 0.47 of 20 | M5, 9.19 µm, 0.46 |
| Cell | 64.01 × 30.89 µm, 1977 µm² | 64.01 × 31.96 µm, **2046 µm² (+3.5 %)** |

- **The rail** carries no current, as M7's sources strap to the taps above and
  below its rows, so `rail_width` leaves it at its least (`UNLOADED`): at the
  stated 0.9 µm the cell was 32.48 µm tall, 2079 µm².
- **The spec after layout**, every expectation passing, each figure within 0.2 %
  of what it was (its qualification table), the systematic offset's 227.3 µV to
  226.9 the most: the unity-gain frequency 94.28 MHz (94.26), the phase margin
  66.59° (66.58), the rising slew rate 95.68 V/µs (95.59), the supply current
  520.4 µA (520.2).
- **Drawing**: in 3 lowerings completing 4 orders, from 5 completing 5
  (`miller_ota_picture_test`'s `DRAWS`). The framework tests' size variants
  draw, and refuse, as before (`miller_ota_size_variants_golden`).

*Rejected:* listing the shortfall, a guideline's trade-off; the rail at
`rail_width` (0.52 µm taller for a rail that carries nothing).

### The input pair at twice the least on gf180mcuD

GF180MCU's MP.9 asks that a matched pair's L and W be 2 or 3 times the least,
which the matching test holds at twice the least for groups from moderate up
since proposals/done/signoff.md's step 8b-4 (`non_minimum_size`). The input
pair, precise, 0.5 µm long, was 1.79 times GF180MCU's 0.28 µm; the mirror, 1 µm,
meets it, and the bias mirror, minimal, isn't held to it. The pair is 0.56 µm
long, its width kept, as the user decided on 2026-10-30, every expectation
passing after layout (its qualification table):

| After layout, gf180mcuD, before step 8c's metal around the matched contacts | 0.5 µm | 0.56 µm |
| -- | -: | -: |
| Unity-gain frequency | 94.28 MHz | 89.52 MHz |
| Phase margin | 66.59° | 67.15° |
| DC gain | 79.30 dB | 80.23 dB |
| 3-sigma offset (its 95 % bound) | 6.381 mV (7.668) | 6.297 mV (7.568) |
| Systematic offset | 226.9 µV | 203.9 µV |
| Rising slew rate | 95.68 V/µs | 95.60 V/µs |
| Rising settling | 38.57 ns | 39.17 ns |
| Cell | 64.01 × 31.96 µm, 2046 µm² | 64.85 × 31.96 µm, **2073 µm² (+1.3 %)** |

sky130A's pair, 0.5 µm long, is 3.3 times its least, and sky130A doesn't hold
the rule (SkyWater publishes no matched-pair size guideline). *Rejected:*
listing the shortfall, a trade-off the spec doesn't need; the pair's W scaled
with its L (2233 µm² in the probe's sweep, with the bias mirror's).

### The rows engine's layouts

The rest of this section describes the rows engine's layouts, which the pictures
replaced, and what they measured, as they were: on gf180mcuD the composition of
independent frames (`second_stage: BESIDE_CORE`, its parameters `source_rows`,
`driver_rows`, `source_bottom_tap`, `frame_alignment` and `stage_gap`), on
sky130A the single stack (`OWN_ROWS`), each with its pair and mirror in groups
whose columns are clear (`pair_columns`, `load_columns`), and the extra room
before the compensation (`compensation_extra_gap`). Those fields went with them
(decisions/blocks.md, "A parameter that no layout of the block draws is deleted
from its proto"), and with them the composition sweeps, whose results are below;
the repaired plans were `framework_tests/miller_ota_routing_test.py`'s own,
until commit 6e86266a7 deleted the engine, its API (`Layout.rows`,
`Layout.stack`, plans) and that test.

### Complete composition at fixed device sizes

`second_stage: BESIDE_CORE` places three independent frames: the matched core,
the second stage, and RZ/CC. Every supply, bias and signal crossing is declared
through typed terminal/tap accesses and ordered corridors. RZ's `b` terminal
joins CC's `a` terminal in a `passive_stack`; its other terminals and substrate
return use the same corridor mechanism. Native passive geometry, via footprints
and clearance contribute before packing. Inputs and bias reach the final top
edge. Wells remain separate.

GF180 selects two M7 rows, one M6 row, top alignment, VDD taps above and below
M7, and a 5 µm minimum separation between the transistor stages. Nesting scopes
that gap to the stages. All W/L, finger counts, RZ and CC sizes, specification
limits and mismatch exceptions are unchanged. The full nominal-passive suite
passes for both baseline and candidate: 543 measurements before layout and 543
after it, including 45 PVT conditions and 50 nominal mismatch samples. Both have
clean DRC, matching LVS, no mirrored-net coupling failures, and only the
existing four geometric shortfalls and one same-coupling shortfall.

| GF180, worst post-layout value | Single-stack baseline | Composed, selected |
| -- | -: | -: |
| Area | 2929.65 µm² | 2177.25 µm² (−25.7%) |
| Midpoint DC gain | 79.43 dB | 79.26 dB |
| Phase margin | 66.55° | 66.20° |
| Unity-gain frequency | 94.82 MHz | 93.97 MHz |
| Rising slew | 94.98 V/µs | 93.75 V/µs |
| Rising settling | 38.675 ns | 38.775 ns |
| Falling settling | 26.825 ns | 26.875 ns |
| Supply current | 518.9 µA | 515.4 µA |
| Offset, 3 sigma | 7.91 mV | 7.24 mV |

The tightest selected electrical margin is rising slew, 3.3% above its 90.75
V/µs limit at ss, −40 °C, 3.63 V. The mismatch estimates are the specified
seeded 50-sample checks; different extracted device ordering means the smaller
estimate is not evidence of improved intrinsic device mismatch.

The first compact GF180 trial was 2112 µm², but added a well-edge mismatch and
missed rising slew by 0.75%. A lower VDD tap and deliberate stage separation
resolved these without resizing. A common-centroid input-row experiment resolved
the well-edge check but introduced three extracted coupling mismatches; it was
rejected. Extra unused corridor lanes demonstrated the spacing remedy in scratch
code; the selected plan expresses the physical minimum gap directly.

The fixed-size SKY130 screen found a best top-aligned two-source/two-driver-row
candidate of 51.08 × 30.415 µm (1553.60 µm²), versus 1442.94 µm² for the
existing layout: 7.7% larger. Its complete nominal-passive suite passes all 543
schematic and 543 extracted measurements, with clean DRC/LVS and no new
extracted coupling failures. It adds an M1/M2 well-edge mismatch, however: the
well-edge sums are 0.266 and 0.285. Both area and matching argue against
adoption.

| SKY130, worst post-layout value | Single-stack, retained | Composed trial |
| -- | -: | -: |
| Phase margin | 73.20° | 73.61° |
| Unity-gain frequency | 80.34 MHz | 80.45 MHz |
| Rising slew | 85.90 V/µs | 85.71 V/µs |
| Rising settling | 37.975 ns | 38.075 ns |
| Offset, 3 sigma | 10.16 mV | 10.25 mV |

The baseline figures come from the ordinary cached block-test reports; the
candidate is a complete sweep. All four baseline/candidate GDS files were
verified byte-for-byte against the final implementation after rebasing onto the
column-shield work. The SKY130 composition stayed an evaluation option until the
pictures replaced both rows-engine layouts and its field went (`second_stage`).
This does not establish that separate wells can never improve SKY130; the
available frame shapes and compensation footprint do not improve this particular
floorplan.

The composition sweeps that made both comparisons
(`sweeps/composition_gf180mcuD.txtpb` and `sweeps/composition_sky130A.txtpb`,
over `second_stage` and the frames' fields) went with the rows engine's layouts;
git keeps them.

The selected GF180 composition was qualified at its fixed device sizes. Several
size variants (`block_golden.variants`, which the layout golden pinned until it
pinned the parameters only) report corridor arm/via conflicts; the evaluator
does not search for a repair. All six newly failing variants had explicit
repairs using the plan API, retained in
`framework_tests/miller_ota_routing_test.py`, a test of the plan API rather than
of this block, until commit 6e86266a7 deleted both:

| Size variant | Authored repair |
| -- | -- |
| Input `fingers*2` | Put the ground corridor lane before the signal lane |
| Input `width*2/3` | Take the core's ground access from its substrate tap |
| Load `fingers*2` | Take the core's ground access from its substrate tap |
| Bias `fingers*2` | Take the core's signal access from M2's drain in the input row |
| Bias `width*2/3` | Leave RZ unflipped, moving its head access and adjacent join |
| Driver `width*3/2` | Take the core's ground access from its substrate tap |

The first changes avoid opposing arms crossing; the ground-tap changes also
avoid too-close same-net arms and via cuts. Selecting M2's drain moves the
signal to another existing track on the same net. Flipping RZ moves its terminal
geometry without changing its circuit. These edits use object references and
orientation/order choices, without coordinate wiring or size-dependent repair
logic in the production generator.

The regression reproduced each default conflict, serialized and restored the
edited plan, then checked `finish`, zero DRC violations, matching LVS device
properties and extracted net names. This established physical routing
expressiveness for these six cases; it does not qualify the resized circuits'
electrical specifications or matching. The production parameters, selected
layout and full fixed-size qualification above stay unchanged. Other
perturbations that formerly failed, including an odd M6 finger count and a wider
M7, now fit without edits.

### Earlier single-stack layouts

The resized SKY130 layout was 43.07 × 31.72 µm (1366 µm²), with the same rows,
three RZ strips under CC and the extra compensation clearance. It was rendered
and inspected after the size change. The detailed critique, matching numbers and
extraction experiments below were measured on the original 1544 µm² SKY130
layout described above; they have not been repeated on the smaller cell. Some
smaller MOS sizes then left too little height for the longer RZ and CC stack, or
put the output track below CC, and the layout golden recorded those fit errors
until it pinned the parameters only. The selected geometry fits without changing
the placement algorithm. GF180 still used the single stack at this point. The
ordinary layout, symmetry and matching tests check the selected cell against the
existing requirements and waivers.

The parameter files then put the input pair's row and the mirror's each in a
group whose columns were clear, on both PDKs, so that other nets' columns stood
beside them rather than over their gates (see
[Keeping columns off the pair and the mirror](#keeping-columns-off-the-pair-and-the-mirror)):
the SKY130 cell was 45.49 × 31.72 µm (1443 µm²), and the GF180 cell the same
size. The Critique's figures and the findings' are of the rows without the
groups, but where they say otherwise; the rows engine's column of the table in
[Results](#results) is of the rows kept clear, and [Matching](#matching) now
measures the pictures' layouts.

### The layout wanted

Before drawing, from layout principles (Hastings, *The Art of Analog Layout*),
as a floorplan:

```text
+--------------------------------------+-----------------+----------------+
| tap vdd                              |                 |                |
| D M5 M8 | M8 M5 D   the tail, M8 at  | M7, all of it   |                |
|                     its centroid     |   (one side)    |  CC: bottom    |
| D M1 M2 | M1 M2 D   the pair, gates  |                 |  plate on out, |
|                     up               |                 |  towards the   |
| tap vdd   (the well ends here)       |                 |  second stage  |
| tap vss                              |                 |                |
| D M3 M4 | M3 M4 D   the mirror       | M6, all of it   |  RZ beside M6's|
| tap vss                              |   (one side)    |  gate, on y    |
+--------------------------------------+-----------------+----------------+
  inputs' and ibias's pins: top, near     out's pin: the cell's height, at
  the axis                                the second stage's outer edge
```

`D` is a dummy. The reasons:

- **The first stage is the matched core.** The input pair and the mirror set the
  offset, so each is declared as a mirrored pair about the axis and
  interdigitated (their level is precise, see [Matching](#matching)), with
  dummies at its rows' ends, and the tail has its diode M8 at its centroid.
  Compact, so that `x` and `y` are short.
- **`y` is the high-impedance node.** The first stage's output, M6's gate and
  RZ's head: its capacitance, with M6's gate's, sets the second pole, so its
  wiring is short, and `out` keeps away from it but through CC.
- **The second stage is the aggressor, and has no mirror image.** It carries 300
  µA (sky130A) to 360 µA (gf180mcuD), and its output steps by the full scale,
  1.08 and 1.65 V. Nothing in it matches anything across the axis, so it stands
  beside the core, on one side, rather than split around it: M7 beside the tail,
  in the supply's well, M6 beside the mirror, and `out` between them, in a
  column at the cell's edge, away from the inputs at the top of the core.
- **The compensation beside the second stage.** RZ next to M6's gate, on `y`; CC
  between RZ and `out`, its bottom plate, whose capacitance to the substrate
  adds to the load, on `out`, and its top plate on `n`.
- **The bias with the tail.** M8 at the tail's centroid, and its gates' net
  `ibias` beside M7's gates.
- **Pins where the parent joins.** The switched-capacitor network, with the
  feedback capacitor, and the bias sink above the amplifier, the array below it
  (see [Spec](#spec)): the inputs and `ibias` at the top edge; `out` over the
  cell's height, at its right, where the parent joins it at the bottom to the
  array and at the top to the feedback capacitor. The wire from `out` to that
  capacitor, whose other plate is on `inn`, the virtual ground, carries the
  full-scale step: the aggressor's coupling to the inputs, which the layout
  keeps low in the cell (findings 1 to 4), becomes the parent's to keep low
  there. Where the capacitor stands is the parent's choice; `out`'s pin at the
  cell's outer edge, away from the inputs' near the axis, lets the wire on `out`
  reach it without passing them.

The original rows-beside-rows sketch was:

```python
layout.rows(
    tap("vdd"),
    beside(row("M5 M8 | M8 M5", dummies=1), "M7"),  # step 5; dummies, matching's step 6
    row("M1 M2 | M1 M2", sd="down", dummies=1),
    tap("vdd"),
    tap("vss"),
    beside(row("M3 M4 | M3 M4", dummies=1), "M6"),
    tap("vss"),
)
```

This sketch is historical, not current API. The groups proposal composed
independent stacks instead, as the GF180 layout above did, with separate wells
and declared RZ/CC attachments.

### The single-stack rows drawn

```python
pair = group(name="pair", columns="clear", rows=(row("M1 M2 | M1 M2", sd="down"),))
core = layout.stack(
    tap("vdd"),
    "M7 | M7",
    "M5 M8 | M8 M5",
    pair,
    tap("vdd"),
    tap("vss"),
    group(name="mirror", columns="clear", rows=("M3 M4 | M3 M4",)),
    "M6 | M6",
    tap("vss"),
)
for net in ("inp", "inn", "ibias"):
    core = core.port(net, reach="top")
_compensation(p, layout, layout.rows(core))
```

`_compensation` places CC and RZ to the right of the rows, low, CC over RZ, and
joins them to the rows' columns, by where `layout.rows` returns them
(`DrawnRows`): RZ's head on `y` to `y`'s column at the height of the nearest of
`y`'s tracks above `vss`'s wire, in a channel, where the wire covers no gate;
CC's bottom plate to `out`'s column over the tap rows between the pair and the
mirror; and RZ's substrate tap to `vss`'s column. Each wire is on the metal of
CC's terminals, the one above its bottom plate (`m4` on sky130A, `m5` on
gf180mcuD), which the rows leave free; RZ's other head joins CC's top plate on
`n` directly. RZ stands under the right edge of CC's top plate, which the layout
doesn't need: under its left edge, nearer the rows, `y`'s wire would be 18.4 µm
shorter on sky130A (16.0 µm on gf180mcuD), its wiring 23.63 rather than 24.71 fF
(15.38 rather than 17.31 fF), and the phase margin at the condition where it is
least after layout 66.77° rather than 66.56° (66.68° rather than 66.60°), as a
variant extracted in scratch code measures. A block parameter, `second_stage`,
put M7 and M6 at the ends of the tail's and the mirror's rows instead
(`"M7 M5 M8 | M8 M5 M7"`, `"M6 M3 M4 | M3 M4 M6"`), which
[finding 1](#layout-findings) compares. Two more, `pair_columns` and
`load_columns`, put the pair's row and the mirror's in groups whose columns are
clear, as above, or not (`ANY`, the rows without groups).

Where the rows drawn differ from those wanted, and why:

- **The second stage is split across the axis, in rows of its own.** Rows can't
  stand beside rows, and a device in a mirrored row is split either side of the
  axis, so M7 is a row of the cell, `M7 | M7`, above the tail, and M6 another,
  `M6 | M6`, below the mirror, each its own mirror image. `out`, their drains,
  is then its own image too, with a column each side of the axis over the cell's
  height, between the inputs' columns. (At the first stage's rows' ends instead,
  they are split the same way.) This is the cost that the groups proposal's step
  5 is to measure: see finding 1.
- **The compensation is beside the rows, but its nets' columns are in the
  core.** RZ and CC can stand beside the rows, as resistors and capacitors are
  drawn apart from them, but the columns they join are where the rows put them:
  `y`'s at -0.32 µm (sky130A) and -0.33 µm (gf180mcuD), beside the axis, as `x`
  and `y` are twins, and `out`'s at ±2.67 and ±1.02 µm without the groups (±7.08
  and ±8.86 µm with the pair and the mirror kept clear, beside them). So their
  wires cross half the core (finding 2).
- **The input pair is turned with its gates up**,
  `row("M1 M2 | M1 M2", sd="down")`. The rows engine turned it the other way,
  its gates towards the mirror, which takes the inputs' columns down beside
  `out`'s wire (finding 3).
- **The inputs' and `ibias`'s pins reach the top edge only**, as the schematic
  says that the parent joins them there: over the cell's height, as the engine
  planned every pin, the inputs' pins run beside `out`'s wire too (finding 4).
- **Tap rows for the latch-up distance.** Without the `tap("vdd")` row below the
  pair, the pair is 15.5 µm from its tap on sky130A (15 µm allowed) and 27.84 µm
  on gf180mcuD (20 µm allowed).
- **Dummies at the rows' ends.** Its rows state a dummy at each end
  (`row(..., dummies=1)`, proposals/done/matching.md's step 6), which SKY130's
  models reward, and on gf180mcuD, where every row but the driver's has them,
  Ledare's estimate of its stress (finding 8).

### Keeping columns off the pair and the mirror

The parameter files put the input pair's row and the mirror's each in a group
whose columns were clear (`pair_columns: CLEAR`, `load_columns: CLEAR`, fields
that went with the rows engine's layouts; a stick diagram states it with
`keep_clear`, see
[stick_format.md, Other statements](../../docs/stick_format.md#other-statements)):
only the group's own nets' columns cross its row, the pair's (the inputs',
`x`'s, `y`'s, `tail`'s and `vdd`'s, its bulk's) and the mirror's (`x`'s, `y`'s
and `vss`'s), and the library stands the others beside the row's diffusion:
`vss`'s and `out`'s beside the pair, `out`'s and `vdd`'s beside the mirror, all
three pins over the cell's height. `tail`'s columns take the place nearer the
axis that they leave (±2.52 rather than ±6.3 µm on sky130A). Unset, or `ANY`,
drew the rows without groups, as before.

A sweep compared the two on each PDK, through layout, DRC, LVS, the matching
test, the symmetry test and the spec after layout (worst over each test's
conditions, after layout; each net's capacitance summed from the extracted
netlist); on sky130A the passive-corner characterization and the conservative
overlap check of [Results](#results) ran on the kept-clear layout too. Both pass
DRC, LVS and the symmetry test on both PDKs:

| PDK, rows | Cell | Phase margin | Unity-gain frequency | Settling, rising and falling | Slew rate, rising | 3-sigma offset, 50 samples and 400 | Other nets' metal over the gates, pair and mirror | `out` to each input | `out` to `x`, to `y` |
| -- | -- | -- | -- | -- | -- | -- | -- | -- | -- |
| sky130A, without groups | 43.07 × 31.72 µm, 1366 µm² | 73.22° | 80.16 MHz | 37.98, 25.38 ns | 85.83 V/µs | 7.36 and 9.53 mV | 14.1 % and 5.5 % of each member's | 1.02, 1.00 fF | 0.72, 3.41 fF |
| sky130A, clear | 45.49 × 31.72 µm, 1443 µm² | 73.20° | 80.34 MHz | 37.98, 25.43 ns | 85.90 V/µs | 10.2 and 9.38 mV | none | 0.37 fF each | 0.016, 2.46 fF |
| gf180mcuD, without groups | 60.48 × 48.44 µm, 2930 µm² | 66.60° | 94.63 MHz | 38.78, 26.88 ns | 94.22 V/µs | 7.91 mV | 4.5 % and 10 % | 1.12 fF each | 0.77, 2.16 fF |
| gf180mcuD, clear | 60.48 × 48.44 µm, 2930 µm² | 66.55° | 94.82 MHz | 38.68, 26.83 ns | 94.98 V/µs | 7.91 mV | none | 0.33 fF each | 0.028, 1.40 fF |
| Limit | 3500 µm² | 60° | 66.19 MHz | 50 ns | 59.4, 90.8 V/µs | 10.8, 16.5 mV | 1 % (no unrelated conductors) |  |  |

Kept clear, the pair and the mirror meet no unrelated conductors on both PDKs,
which they fell short of, and the `m3` over their gates, now their own nets'
alone, is less (11 % of each of the pair's members' gate area rather than 17.8
%, 8.25 % of the mirror's rather than 13.8 % on sky130A; 7 % and 5.25 % rather
than 9 % and 20.2 % on gf180mcuD), alike over each member. `out`, which steps by
the full scale, no longer crosses the first stage: it couples a third as much to
the inputs, the gain error of the Critique's "Aggressors", and a fortieth as
much to `x`. On gf180mcuD it costs nothing: the columns stand beside the first
stage's rows within the width that M7's row sets, and the cell is the same. On
sky130A `vss`'s columns stand outside the rows' former extent (±7.33 µm), at
±8.19 rather than ±5.67 µm, so the rows and the cell are 2.42 µm wider (5.6 %),
1443 of the 3500 µm² allowed; `out`'s wiring is 2 % less and the supplies' 5 to
8 % more. The spec's other figures move by 0.8 % or less, and on sky130A their
worst over the four passive corners by 0.2 % or less, the phase margins by
0.02°, as do the conservative overlap check's (see [Results](#results)). The
3-sigma offsets of the spec's 50 samples differed by sampling when ngspice drew
them in the netlist's order: the extracted netlists' devices drew other random
values where the extraction listed them in another order. On gf180mcuD, where it
lists them in the same order, the two layouts' offsets agree to 0.01 %; on
sky130A, 400 samples (in scratch code, the spec's test with more samples) give
9.53 and 9.38 mV after layout, and 9.32 mV before, against the 50 samples' 7.36
and 10.2 mV, so that the offset after layout is 12 to 13 % below the limit with
either layout, rather than the 32 % and 6 % that the 50 samples give.

So the parameter files chose clear on both PDKs (decisions/blocks.md, "The
blocks offer their precise groups kept clear, and adopt it where it costs
little"), as the pictures state it (`keep_clear`).

### Critique

The layout is 47.93 × 32.22 µm (1544 µm²) on sky130A and 60.48 × 48.44 µm (2930
µm²) on gf180mcuD, and passes DRC, LVS, the symmetry test and the matching test
on both, but for the shortfalls that `known_violations` lists (see
[Matching](#matching)). Its rows on sky130A (the rows engine's
`layout.describe()`, the channels' tracks left out but those of the top channel,
above the top tap row, where the inputs cross the axis):

```text
    tracks: inn(X) inp(X) | inn(X) inp(X) | inn(X) inp(X) | inn(X) inp(X)
ntap vdd
pmos M7x15 | mirrored (sources and drains up)
pmos M5x6 M8x1 | mirrored (sources and drains up)
pmos M1x4 M2x4 | mirrored (sources and drains down)
ntap vdd
ptap vss
nmos M3x2 M4x2 | mirrored (sources and drains up)
nmos M6x6 | mirrored (sources and drains down)
ptap vss
column ibias at x = 0 um, reaching the top edge
column inn(L) at x = -4.68 um, reaching the top edge
column inn(R) at x = 1.56 um
column inp(L) at x = -1.56 um
column inp(R) at x = 4.68 um, reaching the top edge
column out at x = -2.67, 2.67 um
column tail at x = -6.3, 6.3 um
column vdd at x = -3.78, 3.78 um
column vss at x = -5.67, 5.67 um
column x at x = 0.315 um
column y at x = -0.315 um
not mirrored: x, y; twins: x and y
```

The same on gf180mcuD, at its sizes; its columns are within ±6.12 µm of the
axis. The input pair's row, `M1 M2 | M1 M2`, puts `inn` and `inp` on both sides
of the axis, so they cross it, and the rows put a crossing in the cell's top
channel: the inputs' columns that aren't pins, `inn(R)` and `inp(L)`, climb from
the pair's gates past the tail's and M7's rows to it, beside `out`'s columns
(finding 9).

**Symmetry.** None of the 223 parasitics that the symmetry test compares differs
from its mirror image's on either PDK. The nearest to the tolerance (0.01 fF
plus 1 % of the larger) are the inputs' couplings to `out`, on sky130A 1.020 fF
for `inp` and 1.004 fF for `inn`, 0.77 of it, which the compensation's wire to
`out`, on the right only, makes differ (findings 2 to 4), and to `vss`, 0.42 of
it (0.38 on gf180mcuD). The pairs don't compare `x` and `y`, which have no
mirror image; the input pair's level compares its drains', `x`'s and `y`'s,
coupling to `tail`, which differs (see [Matching](#matching)). Without mismatch,
the offset is within 9 µV of the schematic's at sky130A's worst condition and
within 32 µV on gf180mcuD.

**Matching.** The pair and the mirror are interdigitated, each in one mirrored
row, two places per member, their centroids 0.27 and 0.29 of the group's extent
apart, with the same current directions, diffusion lengths and metal (other
nets' `m3` over 17.8 % of each member's gate area in the pair on sky130A, 9 % on
gf180mcuD), and a dummy at each end of their rows (finding 8). Precise, they
fall short of a common centroid and of no unrelated conductors too. The bias
mirror's members are within 2.1 µm (sky130A) and 2.75 µm (gf180mcuD) of each
other. See [Matching](#matching).

**Critical nets.** `y` and `x` set the second pole and the mirror's doublet, `n`
and `out` carry CC, and the inputs are the stage's virtual ground and reference.
Each net's wiring (the extracted capacitors on any node of its network, to other
nets), and the phase margin and the unity-gain frequency with that net's wiring
taken out of the extracted netlist, at the condition where the phase margin is
least after layout (ff, -40 °C and 1.1 of the supply on sky130A; sf, 125 °C and
0.9 of it on gf180mcuD):

| Net | sky130A | Phase margin, frequency without it | gf180mcuD | Phase margin, frequency without it |
| -- | -- | -- | -- | -- |
| `y` | 24.71 fF, 12.12 fF of it to `vss`, 4.88 fF to `out` | +0.26°, +4.2 % | 17.31 fF | +1.34°, +0.9 % |
| `x` | 13.21 fF | +0.24°, +1.5 % | 11.80 fF | +0.81°, +0.4 % |
| `out` | 77.08 fF, 35.08 fF of it to `n` | -3.65°, +5.8 % | 37.31 fF | +0.07°, +1.6 % |
| `n` | 37.82 fF | -0.49°, -0.4 % | 6.64 fF | -0.15°, +0.2 % |
| `tail` | 18.27 fF | -0.09°, +0.6 % | 19.41 fF | +0.24°, +0.2 % |
| `inp`, `inn` | 8.77, 8.75 fF | +0.41°, +0.2 % | 8.73 fF each | +0.22°, +0.1 % |
| `ibias` | 27.61 fF | -1.30°, +1.9 % | 28.81 fF | -0.09°, +0.6 % |
| every net's |  | -2.40°, +9.4 % |  | +1.69°, +2.3 % |

On gf180mcuD `y`'s wiring costs the most phase, 1.3°. On sky130A it costs 0.26°:
its 12.12 fF to `vss` costs 0.59°, and its 4.88 fF to `out`, in parallel with
CC, gives back 0.91°, each taken out alone; the other 7.71 fF, to `x`, `tail`,
the inputs and `vdd`, wasn't taken out alone. There the inputs' wiring costs the
most, 0.41°. Capacitance on `out` adds to the load and, between `n` and `out`,
to CC: both help the phase margin, and `out`'s costs bandwidth. On sky130A,
35.08 fF between `n` and `out` beside CC itself is an artefact of the extraction
(finding 5). `out`'s row counts that and the rest of `out`'s wiring: without its
5.51 fF to `ibias` alone, the phase margin is 1.72° lower and the unity-gain
frequency 2.0 % higher (see Aggressors), and its capacitance to the supplies
adds to the load.

**Aggressors.** `out` steps by the full scale, 1.08 V (sky130A) and 1.65 V
(gf180mcuD), and its columns run over the cell's height between the inputs'
columns, so that it couples 1.02 and 1.00 fF to `inp` and `inn` on sky130A (1.12
fF each on gf180mcuD), about half of it or more through the inputs' columns that
climb to their crossing (finding 9). In the stage, the bench holds `inp` with an
ideal source; a reference sampled on 1 pF would move by 1.1 mV on sky130A, 0.10
% of the step, which the stage doubles (1/β), a gain error, as it scales with
the step. On `inn` the coupling is in parallel with the 0.5 pF feedback
capacitor, a fixed 0.2 % of the stage's gain. `out` also couples 4.88 fF to `y`
on sky130A (2.16 fF on gf180mcuD), in parallel with CC, and 5.51 fF to `ibias`
(6.72 fF), the net of M7's gates, whose row is `out`'s. That coupling costs slew
rate: on gf180mcuD, as `out` rises at about 90 V/µs, 6.72 fF carry 0.6 µA into
`ibias`, the gates' node of a 20 µA diode, and turn M8's current down by about 3
%, and M7's with it. Without it in the extracted netlist, the rising slew rate
at its worst condition is 130.7 rather than 127.9 V/µs on sky130A (+2.2 %) and
96.2 rather than 94.2 V/µs on gf180mcuD (+2.1 %): 36 % and 48 % of what layout
takes off it (finding 10).

**Current.** M7 sources 300 µA (sky130A) and 360 µA (gf180mcuD) into `out`, and
M6 sinks it, through straps, tracks and columns of the minimum width, as
everywhere in the rows; the supply current falls by 0.6 % after layout on both
PDKs. Neither DRC nor the spec checks a wire's current.

**Area.** M7's row is the widest, 23.65 µm of diffusion on sky130A (37.08 µm on
gf180mcuD) against 10.49 to 12.73 µm (12.52 to 16.68 µm) for the first stage's
rows, and sets the rows' width; the supply's well spans it, 428.5 µm² (1172.7
µm²) over the three PMOS rows. Diffusion covers 18.6 % of the cell (21.4 %), CC
27 % on sky130A (20.8 × 20.3 µm) and 13 % on gf180mcuD. On sky130A the cell is
as tall as the rows, 32.2 µm, and CC over RZ takes 27.6 µm of it, so rows
shorter than 27.6 µm would leave the cell that tall. Aspect ratio 1.5 and 1.2.

**Pins.** The inputs' and `ibias`'s pins reach the top edge from the pair's and
the tail's gates; `out`'s, `vdd`'s and `vss`'s span the cell, in pairs either
side of the axis. All are within 5.67 µm of the axis on sky130A (6.12 µm on
gf180mcuD), so a parent joins `out`, at the bottom edge to the array and at the
top to the feedback capacitor, under the cell's middle, among the first stage's
columns, and not at its right, beside CC, where the wanted layout puts it: at
the top, `out`'s pins end 2 µm from the inputs' (±2.67 against ±4.68 µm on
sky130A), where the parent's wire to the feedback capacitor starts.

### Butted taps

On gf180mcuD the load's row, M3 and M4, and the driver's, M6, butt a tap of p+
against each of their outer ends, their sources on vss
(`row(..., butted=True)`), as GF180MCU's LU.8 asks of a source tied to its body
wherever possible: each stands between tap rows of the substrate. At the block's
sizes the taps stand within the frames' width, the cell as large as it was,
65.13 × 33.81 µm before its rows had dummies. Where a butted row is its frame's
widest, its taps widen the frame: the size variants of twice the driver's
fingers and twice its length are 1.00 and 0.83 µm wider than unbutted
(framework_tests' golden of them). Those of twice the load's fingers and twice
its length draw neither way: the load is then the core's widest row, its rails
end at its ends, and the picture's landings on the well's rail, which stand
beyond the load's ends, find no room. Unbutted the picture refuses them; butted,
the load's taps set the rails' width, and the solver finds the right-hand
landing 0.565 µm past the rail's end. The tail's row, M5, stands beside the
input pair's, PMOS beside PMOS, which a butted row may not, and the second
stage's source rows, M7, butted, made the picture's cell 1.5 % larger (2234
against 2202 µm²), which the block declined (its exceptions file) until the
quads, since which a well tap stands between the tail and the pair on gf180mcuD
too and both rows are butted (see
[The common-centroid quads](#the-common-centroid-quads)). sky130A answers LU.8
unchecked.

### Single cuts

Since step 3 of
[proposals/done/lowering.md](../../docs/proposals/done/lowering.md) the lowering
makes room for a second cut at every via, deciding the gaps between rows in the
solve that chooses the vias' cuts, and since its step 5 the gaps of frames side
by side and of their rows in that solve too. Before step 5 it placed a frame's
rows outside the solve, and so widened them for no second cut: on sky130A, at
the gaps that the routing needed, 1760 nm from the input pair down to the well
tap and 1135 nm from the load up to the substrate tap, two of x's collectors
kept one cut, the one under the pair (`input.x.sd.collect.spine` and its mirror
images) and the one over the load (`load.x.sd.collect.spine`), and the core
stated the least gaps at which both took two, found by trial: the pair at least
2160 nm above the well tap and the load at least 1535 nm below the substrate
tap. Since step 5 the solve derives those gaps for the second cuts, and the cell
is the same without the statements, which the core no longer makes. The cell is
42.26 × 32.49 µm, 1.94 µm less tall than before step 3, as the lowering derives
the other gaps nearer. On gf180mcuD, where no via keeps one cut, the frames'
rows stand 1.56 µm taller since step 5, for the line ends, which the objective
takes before the rows' span: 2443 rather than 2334 µm², its 39 line ends none
and its route end pads left 26 rather than 67, every expectation met; the input
pair's sources stand 5.2 rather than 4.4 µm from their taps, a guideline that
the block accepts as its sign-off says, as the lowering widens the gap below the
pair for its tracks. *Rejected:* stating the two collectors' single cuts
(`single_cuts`), which the sign-off's redundant cuts would report.

## Matching

The measurements in this section are from the original SKY130 sizing. Current
mismatch acceptance is reported in Results above.

The schematic's matched groups (`intents` in `miller_ota.schi`; see "Matching
helpers and overrides" in
[intents.md](../../docs/intents.md#matching-helpers-and-overrides) and "Blocks
declare their groups at the levels their targets ask for" in
[decisions/blocks.md](../../docs/internal/decisions/blocks.md)):

- the input pair M1 and M2, and the mirror M3 and M4, precise: the offset from
  mismatch is theirs, and the spec holds it to 1 % of the full scale at 3 sigma.
  The Monte Carlo measures only its random part, which the devices' sizes set,
  whatever the level: on sky130A 8.78 mV against 10.8 mV before layout, and 9.40
  mV after, 13 % to spare, about one standard error of a 50-sample estimate.
  That leaves little for what a level is for, the offset from gradients, metal
  over the gates and wells' edges, which this block's spec doesn't measure
  (proposals/done/matching.md). The folded cascode, which serves the same stage
  with the same limit, declares its pair, sinks and mirror precise too.
  gf180mcuD has more room (7.91 against 16.5 mV after layout), but the level is
  the circuit's;
- the bias mirror, M8 with its copies M5 (`tail_ratio` of them) and M7
  (`source_ratio`): its ratios set the tail's and the second stage's currents,
  whose errors move both sides of the first stage alike. M8 and M5 are minimal;
  M7 is held with them to unit devices, gate direction and distance, but not to
  the same well (decided by the user, 2026-11-05), as M7's ratio against M5's
  moves the offset without mismatch only through the first stage's gain, and on
  gf180mcuD M7 stands in the second stage's own well, which `stage_gap` keeps
  from the input pair (Layout). The three are minimal without the same well
  (`minimal_match(..., without=(SameWell,))`), so GF180MCU's MP.13 isn't held
  between M7 and the others.

M6 isn't in a group with the mirror, though its density against the mirror's
sets the offset without mismatch (Design): on gf180mcuD it is 0.5 µm long where
the mirror is 1 µm, so they aren't of one unit.

What the layout meets (`:miller_ota_<pdk>_matching`), on both PDKs, since the
pair and the mirror are quads (see
[The common-centroid quads](#the-common-centroid-quads)):

| Group | Level | Meets |
| -- | -- | -- |
| M1, M2 | precise | precise |
| M3, M4 | precise | precise |
| M8, M5 | minimal | minimal |
| M8, M5, M7 | minimal without same well | minimal without same well |

The rest of this section, and the same coupling after layout below, describe the
single mirrored rows as they were before the quads, which fell short of a common
centroid, and the pair of its same coupling, both listed then. The pair and the
mirror met every rule of moderate on both PDKs, with a dummy at each end of
their rows (finding 8): two places per member in one mirrored row
(`M1 M2 | M1 M2`), whose centroids are 3.12 and 2.56 µm apart on sky130A (0.27
and 0.29 of the group's extent), half of each member's fingers with their source
on the left, and each member's gates under the same metal, their own nets': in
the pictures, `m3` over 2.8 % of each of the pair's members' gate area on
gf180mcuD with the rows' dummies (the tail's columns and `vdd`'s straps over
15.2 % before them, the pair 0.56 µm long; at 0.5 µm 16.5 %, 19.5 % with the
frames aligned at their tops, 12.5 % at the least widths) and the tail's over
5.62 % on sky130A, over 0.001 % of M3's and none of M4's on gf180mcuD (none
before the dummies), and on sky130A `y`'s, on the axis, over 0.25 % of each of
the mirror's (the rows engine's layouts: 11 % and 8.25 % on sky130A, none and
5.25 % on gf180mcuD). A wire of the compensation's that ran over the mirror's
row in the rows engine's layout broke `equal_metal_coverage`: `m4` over 4.59 %
of M4's gate area and none of M3's on sky130A (`m5` over 5.5 % and 1.98 % on
gf180mcuD), until it ran over the tap rows instead (finding 2); in the pictures
an `x` column across the mirror's row, which the lowering stood over one of M3's
gates on sky130A, broke it too, 7.62 % against 0.375 % (see
[The pictures](#the-pictures)). Of precise's rules they meet dispersion,
compactness and the same well edges, but not a common centroid, which two places
per member in one mirrored row can't give (ABBA BAAB, four places per member, as
the folded cascode's mirror, would; the block doesn't try it, as every
measurement after layout here is of these rows). The pair's well-edge sums are
0.202 and 0.214 on gf180mcuD, 0.0114 apart against a tolerance of 0.0143 (0.210
and 0.222 before commit f64649eed, 0.0119 apart against 0.0144; 0.223 and 0.235
before step 8c's metal around the matched contacts, against 0.0147; 0.222 and
0.233 with the frames aligned at their tops, 0.228 and 0.240 at the least
widths; 0.13 and 0.14 in the rows engine's layout, whose core's well reached
further past the pair), 0.218 each on sky130A (0.219 without its well tap
between the tail and the pair). They meet no unrelated conductors, as the
pictures keep their rows clear (`keep_clear`), and in the rows engine's layouts
each was in a group whose columns were clear: `vss`'s and `out`'s columns, which
crossed the pair's gates (14.1 % of each member's gate area on sky130A, 4.5 % on
gf180mcuD), and `out`'s and `vdd`'s, which crossed the mirror's (5.5 % and 10
%), stood beside their rows (see
[Keeping columns off the pair and the mirror](#keeping-columns-off-the-pair-and-the-mirror)).

After layout, the symmetry test compares the drops in the pair's and the
mirror's wiring at the typical DC state that the spec declares (`idle` in
`miller_ota.spec`: the output where it idles, as its operating point's and
offset's tests simulate the stage): in the pictures the pair's sources' mean
potentials on `tail` are 0.315 µV apart on sky130A (limit 239 µV), the mirror's,
nearest their limit on `x`, 2.97 µV (limit 157 µV). At precise it compares the
coupling of each member's drain to the nets that the members share, per finger:
the pair's drains, `x` and `y`, have no mirror image, and the pictures collect
them on a track each in the channel below the pair, `x`'s between `y`'s and
`tail`'s, so `x` couples 0.277 fF per finger to `tail` and `y` 0.241 fF on
sky130A, and 0.371 and 0.320 fF on gf180mcuD, with the rows' dummies (0.242 and
0.215 fF on sky130A before them; on gf180mcuD 0.344 and 0.307 fF before them,
its pair 0.56 µm long, and 0.300 and 0.261 fF before step 8c's metal around the
matched contacts, and at 0.5 µm 0.314 and 0.275 fF, 0.315 and 0.275 with the
frames aligned at their tops, 0.316 and 0.279 at the least widths; the rows
engine's twins, 0.315 and 0.252, and 0.357 and 0.295 fF), against a tolerance of
0.013 fF, a shortfall that `known_violations` lists too. The mirror has nothing
to compare: M3's drain is on the gates' net, `x`, which the rule leaves out, so
M4's has none to be compared with.

## Layout findings

These experiments used the original SKY130 sizing and the earlier single-stack
GF180 layout. Their numerical deltas are historical evidence, not
re-measurements of the selected cells. The rows engine's composition above
addressed findings 1, 2 and 6 on GF180, and the pictures (see [Layout](#layout))
do: on gf180mcuD the second stage stands beside the core, in a frame of its own,
and the compensation beside it, joined by lanes in the gaps (findings 1 and 2);
on both PDKs CC and RZ are rows of the compensation's frame, which a picture
routes by their terminals (finding 6), and the inputs' pins reach the top edge
only (finding 4). On sky130A the second stage is split across the core's axis
and `y`'s wire to RZ crosses the core's right half, as before; on gf180mcuD the
supplies' and the output's wires are 0.9 µm wide since step 7 of
proposals/done/electromigration.md (finding 7, and
[Electromigration](#electromigration)); findings 3, 5 and 8 to 10 stand as they
were measured, and 7 on sky130A.

Each finding says what the layout does, what it costs, which decision causes it,
and whether a different decision would be better for every block (engine-bug),
depends on the block's target (trade-off), depends on something the engine isn't
told (intent), or can't be said in the rows' vocabulary (picture-vocabulary).
Costs come from the drawn cell, from extracting variants of the layout in
scratch code (the block's rows and compensation, changed as each finding says),
from the extracted netlist with a net's capacitors taken out, at the condition
where the phase margin (for finding 10, the rising slew rate) is least after
layout, and from the block's sweep through the spec before and after layout
(`second_stage`). On sky130A the costs in the spec's terms, phase margins,
frequencies, slew rates and settling times, are at the stage's 1 pF load; the
geometry, the areas and the couplings don't depend on the load. The rows engine,
which commit 6e86266a7 deleted, is `main`'s at 1803ba2, the merge of the groups
proposal's train.

### 1. The second stage has no place beside the first stage's rows

*Picture-vocabulary: one stack of rows, each centred on the axis, a device in a
mirrored row split either side of it. What the groups proposal's step 5, rows
beside rows, is to state.*

M7 and M6 have no mirror image in the circuit. Rows can only put them across the
cell, each its own mirror image, split either side of the axis: in rows of their
own above and below the first stage (`OWN_ROWS`, drawn), or at the ends of the
first stage's rows (`ROW_ENDS`). Either way `out`, their drains, is its own
image, with a column each side of the axis over the cell's height.

In rows of their own, M7's row is the widest, 23.65 µm of diffusion on sky130A
and 37.08 µm on gf180mcuD, against 10.49 to 12.73 µm and 12.52 to 16.68 µm for
the first stage's rows, and sets the rows' width, which the supply's well spans
(428.5 and 1172.7 µm²). `out`'s columns, at ±2.67 µm (sky130A) and ±1.02 µm
(gf180mcuD), run between the inputs' and through the first stage, beside `x`'s,
`y`'s and `ibias`'s: `out` couples 1.02 and 1.00 fF to `inp` and `inn` on
sky130A (1.12 fF to each on gf180mcuD), about half of it or more through the
inputs' columns that climb past `out`'s to their crossing at the top (finding
9), 4.88 fF to `y` (2.16 fF) and 5.51 fF to `ibias` (6.72 fF).

At the row ends, `out`'s columns move out to ±6.24 µm (sky130A) and ±7.74 µm
(gf180mcuD), near the pair's row's ends and outside the inputs', and couple 0.40
fF to each input on sky130A and 0.43 fF on gf180mcuD, 61 % less. The cell is two
rows shorter: on gf180mcuD 74.8 × 34.0 µm, 2542 µm² rather than 2930 µm² (13 %
less), its tail's row now 51.36 µm of diffusion. But M6 at both ends of the
mirror's row draws `y`'s track across it to its gates, and the mirror's `x` with
it, as twins: `y` has 20.33 rather than 17.31 fF of wiring and `x` 14.54 rather
than 11.80 fF on gf180mcuD (27.43 and 17.13 fF on sky130A, against 25.16 and
13.21 fF with CC as below), and after layout the phase margin is 65.6° rather
than 66.6°, the unity-gain frequency 92.9 rather than 94.6 MHz, the rising slew
rate 92.5 rather than 94.2 V/µs, and the gain at the output's high end 74.1
rather than 77.4 dB (the block's sweep, `second_stage`, through the whole spec;
both pass it). On sky130A the row ends' rows are 23.3 µm tall, too short for CC
(20 × 20 µm) over RZ, so the comparison there takes CC 28 × 14 µm, 392 µm²
rather than 400 µm², for both: at the row ends the cell is 66.8 × 23.3 µm, 1558
rather than 1802 µm² (14 % less), and after layout the phase margin is 66.60°
rather than 66.06°, the unity-gain frequency 86.5 rather than 86.9 MHz and the
rising slew rate 129.0 rather than 128.5 V/µs, so on sky130A the longer `y` and
`x` cost nothing that the spec sees. There the mirror's row is the lowest, and
RZ's wire joins `y`'s column at `y`'s track in the channel above the mirror,
7.65 µm high, where it covers no gate; the mirror meets same metal (`m3` over
13.8 % of each member's gate area). (An earlier `_compensation` kept the
resistor's height, 2.36 µm, which was within the span of `y`'s tracks there, so
the wire ran over the mirror's row and covered 6.49 % of M4's gate area and 5 %
of M3's: the block's routing, not the rows.)

Beside the first stage, on `y`'s side, the second stage would have both of
these: `out`'s column at the second stage's outer edge, beside CC, as far from
the inputs as at the row ends or further, and `y`'s track only from the first
stage's drains to M6's gates on one side, not across a row to both ends. The
cell would be two rows shorter, as at the row ends, and as wide as the tail's
row and M7 side by side: about 36 µm on sky130A (11.17 µm and 23.65 µm of
diffusion and a gap) and 53 µm on gf180mcuD (14.64 and 37.08 µm), as wide as the
row ends' 34.6 and 51.4 µm. On sky130A the height is then CC's over RZ (27.6
µm), unless CC is made flatter, as the row ends needed; on gf180mcuD the area
would shrink about as the row ends' does, 13 %.

The block exposed three gaps in the original step 5 design's global-axis routing
rule (rule 7). The groups proposal addressed them through local stacks, explicit
accesses and attachment demands.
[Archived groups proposal](../../docs/proposals/done/groups.md)

- **The first stage's output is a twin with a terminal off the axis.** `y` is
  lost in the mirrored rows (the mirror's gates map `x` to itself and its drains
  to `y`), so `x` and `y` are twins, whose columns are mirror images beside the
  axis (±0.32 µm). Beside the core, M6's gate and RZ would put `y`'s terminals
  in a part off the axis too. Rule 7 places by its terminals off the axis a net
  that is its own image in the mirrored rows (a bias net), or that has no
  terminal in them, but not a twin: either `y`'s column stays beside the axis,
  its twin's image, and the wire to M6 and RZ crosses half the core as today
  (finding 2), or it goes beside M6 and `x`'s, its image, has nowhere to go.
  Every two-stage amplifier with a mirror load has this net.
- **`out` and `ibias` are rule 7's other two cases, and need them.** `out`, all
  of whose terminals would be off the axis, gets a column by them (the third
  case); `ibias`, its own image in the tail's row and on M7's gates beside it, a
  column beside M7 (the second). Today `ibias`'s column is on the axis, from the
  tail's gates up, and M7's gates reach it through a track across M7's row.
- **Resistors and capacitors stand beside parts too.** CC and RZ belong beside
  the second stage, joined to `y`, `n` and `out`; a part's extent and its nets'
  columns are what a block needs from `DrawnRows` to put them there, as today it
  needs the rows' (finding 6).

### 2. The compensation stands beside the rows, but its nets' columns are in the core

*Picture-vocabulary, as 1: the compensation's nets' columns are where the rows
put them.*

RZ and CC stand beside the rows, on the right, but the columns that they join
are where the rows' terminals put them: `y`'s beside the axis (it is `x`'s
twin), `out`'s at ±2.67 µm, `vss`'s at ±5.67 µm (sky130A). So the compensation's
wires cross the core's right half on the metal above CC's bottom plate: RZ to
`y`'s column, 40.8 µm of `m4` on sky130A (47.6 µm of `m5` on gf180mcuD); CC to
`out`'s column, 12.9 µm (21.8 µm). Of `y`'s wire, 26.9 µm (26.75 µm) run beside
the rows, from RZ under CC's far edge to the lane between CC and the rows and up
it, which is the block's placing of RZ (see
[The single-stack rows drawn](#the-single-stack-rows-drawn): under CC's near
edge it would be 18.4 µm (16.0 µm) shorter, for 1.1 fF (1.9 fF) and 0.21°
(0.08°)); the rest, 13.9 µm (20.9 µm) along `y`'s track to its column, 12.5 µm
(19.5 µm) of it over the rows, is the rows' placing of the column. `y`'s wiring,
24.71 fF (17.31 fF), is worth 0.26° (1.34°) of phase margin at the worst
condition (Critique): on gf180mcuD the most of any net; on sky130A, at its 1 pF,
its 4.88 fF to `out`, in parallel with CC, gives back more than its 12.12 fF to
`vss` costs (0.91° against 0.59°).

What runs over one half of a mirrored core couples to one half: drawn first over
the mirror's row, CC's wire to `out` covered 4.59 % of M4's gate area and none
of M3's on sky130A (5.5 and 1.98 % on gf180mcuD), and the mirror fell short of
moderate's same metal. Over the tap rows between the pair and the mirror, where
it covers no gate, it passes, but the block finds those rows' height from the
tracks of the channels beside them (`_over_taps`), as `DrawnRows` doesn't give
the rows' extents. The wire still couples to the inputs on one side: `inp`'s and
`inn`'s couplings to `out` differ by 0.77 of the symmetry test's tolerance on
sky130A, the nearest of its 223 comparisons to it, and more in findings 3 and 4.
*Decision:* where the rows put the columns that a block's own devices join. With
the compensation beside the second stage, beside the core, the wires would be
short and on one side of nothing mirrored.

### 3. The rows engine turns the input pair with its gates towards the second stage's wiring

*Intent: the engine isn't told that the block draws an aggressor's wire below
the pair, and turns rows by their channels' nets alone.*

The engine turns the pair's row with its sources and drains up, towards the
tail, and its gates down, towards the mirror, so that `tail` stays in one
channel. The inputs' tracks are then in the channel below the pair, 0.7 µm above
the tap rows over which CC's wire to `out` runs, and their columns come down to
it. On sky130A `inp` couples 1.187 fF to `out` and `inn` 1.150 fF, 1.67 times
the symmetry test's tolerance apart, and the test fails (on gf180mcuD, 1.681 and
1.665 fF, within it). Turned the other way, `row("M1 M2 | M1 M2", sd="down")`,
the gates face the tail's row and the inputs' columns stay above the pair: 1.020
and 1.004 fF (1.116 and 1.115 fF), 0.77 of the tolerance (0.06), and the inputs
have 8.77 and 8.75 fF of wiring rather than 9.58 and 9.54 fF (8.73 fF each
rather than 10.05 and 10.03 fF). The cost is `tail`'s: the pair's sources face
the channel below it and the tail's drains the one above, so `tail` has two
columns, 18.27 rather than 14.19 fF of wiring (19.41 rather than 15.10 fF); the
phase margin is within 0.2° either way (66.56° and 66.72° on sky130A, 66.60° and
66.40° on gf180mcuD). The block states the turning in its item: a partial plan
that the engine completes (step 1 of the groups proposal) made it one keyword.

### 4. Pins over the cell's height pass the compensation's wire too

*Engine-bug: the schematic says that the parent joins the inputs and `ibias` at
the top edge, and the engine is told so (`Layout.rows` gets the ports' edges and
refuses a plan whose pins don't reach them), but it plans every pin over the
cell's height whatever edge the port names. The rows engine's decisions kept
"full" as the generator's default so that the golden hashes stayed unchanged, a
reason of migration, not of design; pins that reach the edge the schematic names
would be better for every block that names one, as commit 09d0bf6fe, commit
519cf51f0, commit 7d00ab13a and commit e3aa89cb5 measured too. The plan's `Port`
states the reach.*

The engine plans every pin over the cell's height. The inputs' pins, `inn(L)` at
-4.68 µm and `inp(R)` at 4.68 µm on sky130A, then run past CC's wire to `out`
too, which crosses `inp`'s on the right and not `inn`'s on the left: `inp`
couples 1.527 fF to `out` and `inn` 1.444 fF, 3.3 times the symmetry test's
tolerance apart, and each input has 10.90 and 10.75 fF of wiring rather than
8.77 and 8.75 fF; `ibias` 34.84 rather than 27.61 fF (on gf180mcuD, 1.380 and
1.343 fF, 1.53 times the tolerance, 10.56 rather than 8.73 fF, and 32.67 rather
than 28.81 fF). Reaching the top edge, from the pair's and the tail's gates, as
`plan.port(net, reach="top")` states, they pass the test. Findings 3 and 4
together are what a part on one side costs the mirrored pairs beside it, which
step 5 means to measure ("how far from the mirrored pairs a part off the axis
must stand"): here a wire 0.7 µm from the inputs' tracks, or crossing one
input's pin, is too near on sky130A, and one over the tap rows, 5.8 µm below
their lowest track, is far enough. But the test's tolerance grows with the
coupling, 1 % of the larger, and much of the inputs' coupling to `out` is their
crossing's (finding 9), alike on both sides: so "far enough" here is partly the
crossing's share widening what the test allows. Without the crossing (the pair
as `M1 | M2`, its columns in another order), the inputs couple 0.46 and 0.42 fF
to `out` on sky130A, 2.7 times the tolerance apart.

### 5. On sky130A, extraction counts the MIM capacitor's top-plate metal as coupling to its bottom plate

*Engine-bug, in the extraction rather than the rows: every MIM capacitor on
sky130A.*

Besides CC itself (813 fF), the extracted netlist has 35.08 fF between `n` and
`out` on sky130A, and 2.28 fF on gf180mcuD. The rc_lowpass's capacitor, of CC's
size on sky130A (20 × 20 µm), has 39.07 fF between its plates' nets beside the
device there (8.55 fF on gf180mcuD, where it is 20 × 20 µm against CC's 18 × 18
µm, its wiring included). On sky130A the terminal of the top plate is `m4` over
the whole top plate, above the bottom plate's `m3`, and the top plate (`capm`)
lies between them, on the same net as the `m4`, so the field from the `m4` ends
on it. But Magic's sky130A rules (`sky130A.tech`) put the MIM layers on planes
of their own, `cap1` and `cap2`, after `metal5` in the plane order ("MiM cap
layers have been purposely put out of order"), so they don't stand between `m3`
and `m4`, and charge `m4` over `m3` at 84.03 aF/µm²
(`defaultoverlap allm4 metal4 allm3 metal3`): over the top plate's 381 µm² of
`m4`, 32.0 fF of the 35.08 fF, on top of the device's own capacitance. It is 4.3
% of CC. With the 35.08 fF between `n` and `out` taken out of the extracted
netlist, the phase margin at sky130A's worst condition is 65.76° rather than
66.56°, and the unity-gain frequency 0.25 % lower: the extraction flatters the
phase margin by 0.8°, and overstates the unity-gain frequency by 0.25 %. Not
checked here: what the PDK's own extraction gives.

### 6. The rows tell a block too little to draw beside them

*Engine-bug: what `DrawnRows` reports, for every block that draws beside its
rows.*

The block is the first to draw resistors and capacitors around its rows, from
`DrawnRows`' column positions, as layout.md described. It needed three things
that `DrawnRows` doesn't give, and worked them out:

- **A column's extent.** `column(net)` gives a column's x; a port's pin spans
  the rows (or reaches an edge, as `reach` says), but another net's column spans
  only its places, which the block takes from its tracks' heights (`_heights`):
  a wire that joins `y`'s column elsewhere would end on nothing, which only
  `finish` would say.
- **The rows' extents, and where the gates are.** To keep CC's wire off the
  mirror's gates (finding 2) the block takes the height of the tap rows between
  the pair and the mirror from the tracks of the channels around them
  (`_over_taps`), which fails for a channel without tracks. And it joins `y`'s
  column at one of `y`'s tracks, in a channel, rather than at any height between
  them: at first it kept the resistor's height wherever that was within their
  span, which at sky130A's row ends ran the wire over the mirror's gates
  (finding 1); nothing but the matching test said so.
- **Which metals are free, and where a parent's wires go.** The rows use `m1` to
  `m3`, a parent's wires `m4` (layout.md, "Blocks of blocks"), and CC's
  terminals are on `m4` (sky130A) or `m5` (gf180mcuD). The block joins its
  compensation on those, so on sky130A its `m4` wires at four heights across the
  cell's right half (0.72, 2.36, 6.73 and 12.54 µm) are where a parent's `m4`
  can't pass; nothing tells a parent so but its own search for a free height.

And `Layout.route`, which joins a terminal to a column, draws its wire on the
terminal's own layer, `m1` for a resistor, which would cross the rows' straps;
the block draws its vias and wires itself.

### 7. Every wire is of the minimum width

*Intent: the engine isn't told the currents.*

The second stage's 300 µA (sky130A) and 360 µA (gf180mcuD) reach `out` through
straps, tracks and columns of the minimum width, from `vdd`'s pins, like every
other current. The supply current is 0.6 % lower after layout on both PDKs; the
spec sees nothing else of it. The pictures that draw it since commit 1104ded4f
draw the same widths, and the electromigration test
(`:miller_ota_gf180mcuD_electromigration`) finds what they carry at 125 °C
against GF180MCU's limits, the most at ff and 1.1 of the supply, 1.5 % more than
at tt and the nominal supply: `vdd`'s `m3` strap, 0.28 µm, 1.86 mA per µm where
a parent joins it at one end, 2.78 of its limit, `vss`'s 2.67; one `via1` and
`via2` where a `vdd` strap lands on the top rail, 0.429 mA, 2.38; `vss`'s and
`out`'s vias, 0.377 mA, 2.10; the supplies' `m2` tracks and `out`'s strap, 2.01;
the supplies' `m1` rails, 0.38 µm, 1.63 and 1.48; and `out`'s `m2` track, which
carries half its current to the strap, 1.01. `known_overcurrents` listed them,
with those figures, until the pictures stated widths (`width`, and the rails'
`rail_widths`) on gf180mcuD, 0.9 µm, where the worst is now 0.86
([Electromigration](#electromigration)). On sky130A, held to SKY130's limits at
its use's 90 °C (its standard cells' tech LEF), the same least widths pass: its
supplies carry less, 0.296 and 0.316 mA in `vss` and `vdd` at most, and the
limits are higher, 0.29 mA a `via1` and 6.8 mA per µm of `m3`, against 0.18 and
0.67 on gf180mcuD. The most, at sf and 1.1 of the supply and the low
resistances, is one `via1` where a `vss` strap lands on the bottom rail, 0.175
mA, 0.60 of its limit, and `vdd`'s on the top rail, 0.56.

### 8. Dummies

*Since proposals/done/matching.md's step 6 a row states its dummies
(`row(..., dummies=1)`); since proposals/done/diffusion_stress.md each extracted
finger has its SA and SB, which SKY130's models read.*

On sky130A every row has a dummy at each end. Each finger of the extracted
netlist carries the length of its diffusion on each side, and SKY130's models
move its threshold and mobility by it: without dummies, the pair's and the
mirror's end fingers, 0.27 µm from their diffusion's end, moved the mean offset
after layout to a 95 % bound of 1.12 mV, 3.9 % over its 1.08 mV, and the gain at
a low output to 53.60 dB, 1.1 % under its 54.19 dB at sf, 125 °C and 0.9 of the
supply, and the supply current up by 18.6 %. With a dummy at each end of every
row, drawn, the bound is 1.03 mV (4.4 % inside) and the gain 54.72 dB (1.0 %
inside), the supply current 297 µA against 345 µA without; with two, 1.00 mV
(7.0 %) and 54.97 dB (1.5 %), in a cell 4.3 % larger again. One each end, the
least that passes, costs 79 µm², 5.7 %: 42.3 by 34.4 µm, 1455 µm², against 1376
µm², within the 3500 µm² limit. The mirror's, the tail's, M7's and the driver's
rows end on their bulk, so their dummies are tied where they are; the pair's row
ends on `tail`, so its dummies' gates, on `vdd`, are straps up to the well's tap
row above it, one label in the picture (`vdd.g↑`), and they load `tail` with
their junctions and gate overlap. Both groups then meet the dummies rule. The
layout takes as long to draw, 3.5 to 3.6 s.

On gf180mcuD every row but the driver's has a dummy at each end, which Ledare's
estimate of its stress rewards (proposals/done/diffusion_stress.md, "gf180mcuD's
stress, by Ledare's estimate"): GF180MCU's models leave the stress of the
diffusion's length out, and the estimate, SKY130's coefficients against GF's own
reference length, moves each extracted finger's threshold and mobility by its SA
and SB, as SKY130's models do. Without dummies it moved the supply current after
layout to 564 µA at ff, −40 °C and 1.1 of the supply, 0.8 % over its 560 µA
budget, from 520 µA without the estimate. With a dummy at each end of five rows,
drawn, the supply current is 531 µA, 5.2 % inside it, and every test passes
after layout, the least margins the supply current's and the rising slew rate's,
97.6 V/µs, 7.6 % above its 90.75 V/µs. They cost 164 µm², 7.4 %: 70.01 by 33.86
µm, 2371 µm², against 2207 µm², within the 3500 µm² limit; the layout takes 8.8
s to draw, against 8.3 s. The pair's row ends on `tail`, so its dummies' gates,
on `vdd`, land on `vdd`'s straps at the core's sides, D and V, which pass over
the row's ends: a line inserted in the channel above the pair, with a label
`vdd.g↑` beside a via on each, the picture's one edit. The driver's row has
none: its dummies, tied to `vss` on `m1` round its ends, the lowering can't
prove apart from `y`'s `m1` run into RZ, and every test passes without them. Two
at each end don't fit the picture: the pair's dummies' gate that a label reaches
stands right of where D, 0.9 µm wide, passes left of the load's row. Both groups
now meet the dummies rule on gf180mcuD too.

### 9. The inputs cross the axis at the top of the cell, beside `out`'s columns

*Picture-vocabulary when measured: the rows put every crossing in the channel
above the top row. From commit 1edb49733 a block's items could place it
(`crossing("inp")`, the groups proposal's step 2), which this block didn't try;
not rows beside rows.*

The pair's row, `M1 M2 | M1 M2`, puts each input on both sides of the axis, so
the inputs cross it, and the rows put the crossing in the top channel, above the
top tap row (30.55 to 31.93 µm on sky130A). The inputs' columns that aren't
pins, `inp(L)` at -1.56 µm and `inn(R)` at 1.56 µm, climb to it from the pair's
gates' track at 18.18 µm, past the tail's row, M7's row and `out`'s track above
M7 (29.63 µm, 0.92 µm below the crossing's lowest track): 13.46 µm beside
`out`'s columns at ∓2.67 µm, 0.78 µm from them with no column between (on
gf180mcuD, 23.0 µm beside them at ±1.02 µm, 0.74 µm apart).

A variant with no crossing, the pair as `M1 | M2` and otherwise the block's
code, bounds what the crossing costs rather than isolating it, as its columns
are in another order: on sky130A the inputs couple 0.46 and 0.42 fF to `out`
rather than 1.02 and 1.00 fF, and have 5.67 and 5.63 fF of wiring rather than
8.77 and 8.75 fF (on gf180mcuD 0.21 and 0.17 fF rather than 1.12 fF each, and
5.41 and 5.37 fF rather than 8.73 fF). So about half of the inputs' coupling to
`out` on sky130A, and four fifths of it on gf180mcuD, comes from where the
inputs cross, not from where the second stage stands, which findings 1 and 4
count it with. The crossing's share is alike on both sides, so it doesn't make
the inputs differ, but it widens the symmetry test's tolerance (1 % of the
larger coupling): without it, the inputs' couplings to `out` differ by 0.039 fF
on sky130A, 2.7 times the tolerance, as the other order puts all of `inp`'s
columns on the compensation's side. *Decision:* the crossing stays above the top
row, where the rows put a pair that no item places; the rows engine's decisions
rejected the channel nearest the rows as its rule on other blocks' measurements
(a quad's row pushed past the latch-up distance, outputs coupled more next to
their own tracks). Here a crossing in the channel at the pair's gates would
leave above the pair only the inputs' pins, which on sky130A have `vdd`'s
columns between them and `out`'s.

### 10. `out` couples to `ibias` in M7's row

*Trade-off: M7's gates are on `ibias` and its drains on `out`, in one row, so
its own wiring couples them; a capacitor from `ibias` to `vdd` would take the
coupling's current, for its area.*

`out` couples 5.51 fF to `ibias` on sky130A and 6.72 fF on gf180mcuD, and 5.51
and 5.72 fF at the row ends: the coupling is M7's row's, not the floorplan's. On
gf180mcuD, as `out` rises at about 90 V/µs, 6.72 fF carry 0.6 µA into `ibias`,
the gates' node of the 20 µA diode M8, which turns M8's current down by about 3
%, and M7's and the tail's with it. Taken out of the extracted netlist, the
rising slew rate at its worst condition is 130.7 rather than 127.9 V/µs on
sky130A (ss, 125 °C and 1.1 of the supply) and 96.2 rather than 94.2 V/µs on
gf180mcuD (ss, -40 °C and 1.1 of it): 36 % and 48 % of what layout takes off it
(135.5 and 98.3 V/µs before layout), on gf180mcuD's tightest margin, which
Design trades against the supply current. Its 17.8 fF to `vdd` already damps it
a little: without it, the rising slew rate on gf180mcuD is 0.26 % lower. With 1
pF from `ibias` to `vdd` added to the extracted netlist it is 100.9 V/µs, more
than before layout (likely as M7's gate-drain capacitance, which the schematic
has too, couples them as well), but the rising step settles in 39.5 rather than
38.8 ns, and the falling step slews at 246 rather than 259 V/µs. The coupling
also moves the phase margin at sky130A's worst condition: without it, 1.72°
lower.

## Writing the layout in the DSL

This block's rows were written as Python items from the start, for the rows
engine, whose layouts the pictures replaced; what writing the pictures taught
about Ledare is in
[proposals/framework_feedback.md](../../docs/proposals/framework_feedback.md)
(commit 1104ded4f). What was clear:

- **The rows read as the layout.** A row string per row, top to bottom,
  `tap(...)` between them: the nine lines of the plan are the floorplan's rows,
  and a reviewer reads which devices share a row and which pairs are mirrored
  without docs. Choosing between two arrangements by a parameter
  (`second_stage`) is a Python `if` around two calls; the shared row, the turned
  pair, is a variable (`pair = row(...)`), which keeps its own line in messages.
- **Stating one decision costs one keyword.** The pair's turning (finding 3) is
  `row(..., sd="down")`, and the engine decided the rest for it; the pins' reach
  (finding 4) is a loop of `plan.port(net, reach="top")` over the completed
  plan. Before step 1, the turning would have been an edit of the completed
  plan, `with_row`, and a restatement of its columns and tracks.
- **Messages point at the line.** The pair too far from its tap named the line
  of its `row(...)` (`miller_ota_layout.py:46` then), and the distance against
  the PDK's; a short between the compensation's wires named both nets and where
  they touch, in µm, with the rows' description after it. Each took one run to
  fix. The golden file pinned those lines: moving the code moved one error
  entry's line (`gf180mcuD bias width*3/2`), which `--update` rewrote.
- **`describe()` gave the columns' x**, which is what drawing beside the rows
  needs first.

What was not:

- **`sd` names the sources' and drains' side, not the gates'.** The intent was
  "the pair's gates up, towards the tail", which is `sd="down"`; it read as the
  opposite, and took a `describe()` to check. A designer turns a pair by where
  its gates go as often as by where its drains go.
- **Drawing beside the rows needs what `DrawnRows` doesn't give**: a column's
  extent, the rows' extents and where the gates are (finding 6). The two helpers
  that work them out from the tracks are the block's most fragile code, and a
  change to how the engine spaced channels could break them where no test of the
  engine looked.
- **Which metals are free over the rows is the block's to know.** The rows use
  `m1` to `m3` and a parent's wires `m4`, and nothing states either: the block
  takes its metal from the capacitor's terminal (`cc.terminal("CC", "a").layer`,
  the metal above the bottom plate, `m4` or `m5` by PDK), and only a parent's
  search for a free height finds where its wires can't pass (finding 6).
- **Via pads are found by `finish`.** RZ's heads and its tap are about 1 µm
  apart, and on gf180mcuD the default upright pads of a via stack from `m1` to
  `m5` (1.28 µm tall) touched; `horizontal=` turns them, but only `finish`'s
  short said so.
- **`Layout.route` routes on the terminal's layer** (finding 6), so a wire from
  a resistor beside rows is `m1` across their straps; the block draws vias and
  wires itself.
- **The rows have no word for what the block wanted most**: a device beside the
  core, on one side (finding 1). The DSL made writing what it can say easy; what
  it can't say had to be drawn across the cell, and the cost measured.

## Sign-off

What a foundry's sign-off asks of the block, a line per check on each PDK, with
what checked it and what came of it, is in its sign-off table, which
`bazel run //blocks/miller_ota:miller_ota_signoff_table` prints
([Rendering the tables](../../docs/writing_a_block.md#rendering-the-tables)).
Every rule's line is OK on both PDKs since the quads (see
[The common-centroid quads](#the-common-centroid-quads)); its exceptions file
lists no rule's shortfall, and declines one guideline, gf180mcuD's source's
distance to its taps for the input pair.

### The input's excursion and V_GB on sky130A

In the slewing activity the switched-capacitor stage's step holds `inn` below
`vss` for up to 13.6 ns of each 100 ns period while the stage slews, at worst
-0.462 V at fs with passives hl, which puts M1's gate 2.411 V from its n-well,
on `vdd`, 1.24 of Ledare's rough estimate of a gate-to-body figure for sky130A,
1.95 V, SKY130's V_GS figure held to the body as GF180MCU's and IHP's limits for
a device's life hold it (`pdks/sky130A/sky130A_estimates.txtpb`). The exceptions
file listed it.

Here the rule is too strict for the block, rather than the block wrong. The
excursion is the stage's, not the bench's: a step of the sampling capacitor's
plate divides onto `inn` through the feedback capacitor before the amplifier can
answer, whatever its edge. While it lasts M1 conducts most of the tail current
(at its least share, at 12.125 ns into the fs, passives hl period at 1.949 V, M2
still drew 17.4 µA of the 111.3 µA that M5 gave), its |V_GS| at most 1.508 V,
within the 1.95 V that the check holds apart; and SkyWater's ranges for
pfet_01v8, where its models are valid, give V_GB no figure of their own, and
take V_GS to -1.95 V and V_BS to +1.95 V together. The simulations give terminal
voltages and currents, not the oxide's field, and no lifetime was computed. So
the block gives the estimate a figure of its own for its core PMOS alone, 2.45
V, the measured worst rounded up, so that a larger excursion fails
(`estimate_override` in `miller_ota_exceptions.txtpb`), and every other figure
stays as it was, SkyWater's or, for the core NMOS's V_GB, Ledare's estimate; its
sign-off line says "against the block's own figure, in place of Ledare's
estimate". The check holds to the figure only the largest, over every sample, of
each of the five core PMOS's |V_GB| less that sample's tolerance, at DC and in
transients, and no duration. The 13.6 ns, the longest that M1's V_GB stands past
Ledare's 1.95 V estimate beyond that tolerance in a period (at ss with passives
lh, not the peak's corner), is evidence for the judgment, and nothing enforces
it: a longer excursion no higher than 2.45 V would pass, as would another core
PMOS's V_GB up to it. An override gives an estimate one figure per device class
and polarity, which is as narrow as Ledare can hold it.

Two other ways were tried and rejected in review. The estimate overridden to 3.9
V, the V_GB that SkyWater's V_GS and V_BS ranges allow together, could never
fail, as the descriptor holds both ranges already. A figure of the block's own
for its core devices' transients (`transient_figure` in its exceptions file),
1.25 of the DC figures for 15 % of a period, held M1's V_GB to its peak and its
time, but relaxed every quantity of every core device in transients with it,
V_DS among them.

Tying the pair's bodies to their sources, as the folded cascode does, keeps V_GB
within the estimate as it stands (V_GB is then V_SG), and was tried: the body
effect it removes is what holds M2's drain out of its linear region with the
output at its range's low end, where `y` stands high, and without it the gain
there fell to 51.3 dB at sf, 125 °C and 1.62 V before layout, against 54.2 dB;
it also puts an n-well on a signal net, which the well bias's LU.9 asks against.
Ledare's estimate itself would be the place to fix this for every block (holding
V_GB only where the channel isn't inverted), which this block leaves as a
follow-up.
