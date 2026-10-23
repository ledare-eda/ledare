# Five-transistor OTA

A single-stage operational transconductance amplifier: an NMOS
differential pair (M1, M2) with a PMOS current-mirror load (M3, M4), which
turns the pair's differential current into a single-ended output, and an
NMOS tail (M5) that mirrors the bias current fed into `ibias` through the
diode-connected M6, `tail_ratio` times. `out` rises when `inp` rises above
`inn`.

* `ota.py`: the schematic. The load's diode is on one side, so the OTA
  isn't symmetric, but the input pair and the load are mirrored pairs,
  which the layout mirrors to match them. They are matched groups too,
  at levels that each block's parameters set (see
  [Matching](#matching)); `ota_test.py` checks that each of the two
  fields sets its own group's level.
* `ota_bench.py`: the OTA as a unity-gain follower, closed at DC through a
  large inductor and open for AC through a large capacitor: its offset and
  supply current (operating point) and its open-loop gain, unity-gain
  frequency and phase margin (AC) in one simulation; the follower's loop
  gain with `inn` joined to `out`, as in use (`loop`); and the open-loop
  DC transfer curve, for the output range over which it still amplifies.
* `ota_layout.py`: the default M3-trunk layout and the retained
  `automatic_ota_layout` reference (see below).
* `ota_routing_layout.py`: the native rows and three output alternatives,
  drawn from the pictures (see [Routing alternatives](#routing-alternatives)).
* `ota_picture.py`: the routing as a [routing
  picture](../../ledare/docs/pictures.md), with each output as an overlay. It
  replaced an authored construction that drew the same geometry for all three
  outputs (`ota_routing_golden_test`), and it also routes sizes that
  construction rejected: a ratio-four tail, doubled bias fingers or multiplier
  (`ota_picture_check_test_<pdk>`).
* `ota_spec.py`: with the bias current of the parameters (10 µA), a
  1 pF load and the inputs at half the supply, over corners and
  temperatures (-40, 27 and 125 °C): DC gain, unity-gain frequency, phase
  margin, supply current (within 20 % of the 30 µA that the bias current
  sets, and at most 33 µA, what the OTA may cost), the offset without
  mismatch, and the output range where the gain is at least half its
  peak; the 3-sigma offset from mismatch over 50 Monte Carlo samples
  at the nominal condition; and the cell's area, at most a quarter more
  than it was when the limit was set, as no use gives the OTA room (see
  "Area and power" in [the blocks' README](../README.md#area-and-power)).
* `ota_fast_spec.py`, `params/ota_fast/`: the [`ota_fast`](#ota_fast)
  block's spec and parameters.
* `ota_low_offset_spec.py`, `ota_low_offset_layout.py`,
  `params/ota_low_offset/`: the [`ota_low_offset`](#ota_low_offset)
  block's spec, layout generator and parameters.

Both PDKs use the same sizes; the parameter files say why. The offset
without mismatch is the follower's error from the OTA's finite gain and
the difference between the mirror's diode voltage and the output: up to
3.3 mV on sky130A and 1.7 mV on gf180mcuD.

The package has two more blocks: the same OTA sized for other targets,
which pull its sizes and its layout in different directions,
[`ota_fast`](#ota_fast) for bandwidth and
[`ota_low_offset`](#ota_low_offset) for a low offset from mismatch. They
are compared after layout in [The three OTAs after
layout](#the-three-otas-after-layout), and what their layouts say about
the rows engine is in [Layout findings](#layout-findings).

## Layout

```text
tap vdd
M3 | M4
M1 | M2
M5 M6 | M6 M5
tap vss
```

The default uses native rows with routing drawn from the picture, and the
reflected M3 drain trunk as its output. At the checked-in sizes it is 31.46 × 12.50 µm
(393.25 µm²) on gf180mcuD and 27.97 × 11.95 µm (334.2415 µm²) on sky130A.
Both PDKs pass the complete unchanged pre- and post-layout spec, DRC and LVS;
the four existing dummy/interdigitation matching shortfalls remain. The
[routing alternatives](#routing-alternatives) below give its full
qualification and comparison with the automatic reference.

### Automatic reference layout

The following measurements describe the retained `automatic_ota_layout`, before
the switch to authored routing. The input pair and the load are drawn in mirror
image about the axis, so that their two sides have the same wiring, and the tail and the bias
transistor are centred on the axis below them, the bias transistor's
halves sharing their drain on it. The load's gates are `x` on both sides,
but its drains are `x` and `out`, so `x` and `out` have no single mirror
image: the load's transistors are still mirror images, but the rows route
`x` and `out` as they come, and list them as "not mirrored" in their plan
(`Layout.describe()`). The picture maps them only to each other (and `x`
to itself), so they are twins, whose columns and tracks the rows place as
mirror images: `x`'s column runs over the whole height of the cell, as
`out`'s pin does, so that the inputs' columns have the same beside them on
both sides. On gf180mcuD, they are at -8.12 and 8.12 µm, beside the
inputs' at -7.56 and 7.56 µm. The layout is 28.0 × 11.9 µm on sky130A and
31.5 × 13.7 µm on gf180mcuD, and passes DRC and LVS on both.

The schematic's mirrored pairs give the nets mirror images where they can:
`inp` and `inn` are each other's, and the tail, the bias and the supplies
their own; but `x`, which they map to both `x` and `out`, has none, and
neither has `out`. The symmetry test (`:ota_<pdk>_symmetry`) compares 70
of their parasitics: the inputs' capacitances to the tail, the bias and the
supplies, and the resistances from the gates to the pins, from the pair's
sources to the tail transistor's drain, and between the sources of the
pair's and the load's fingers. They all match, within 0.004 of the
tolerance (`inn`'s and `inp`'s capacitances to vdd on gf180mcuD, 0.1308 fF
each, are the closest to it). When the rows placed `out`'s column where its
terminals are, beside `inn`'s, and `x`'s at -3.08 µm (on gf180mcuD), `inn`
had less capacitance than `inp` to vss (3.23 against 3.47 fF on gf180mcuD,
3.54 against 3.81 fF on sky130A) and to vdd (0.13 against 0.19 fF, 0.21
against 0.27 fF), five times the tolerance.

The layout adds little offset: without mismatch, the follower's offset of
the extracted netlist differs from the schematic's by 3.0 to 6.1 µV over
the corners on sky130A and by -9.9 to 0.1 µV on gf180mcuD, at 27 °C.
Post-layout, at tt and 27 °C, the unity-gain frequency falls by 1.59 %
(sky130A) and 0.98 % (gf180mcuD), and the phase margin by 0.75° and
0.64°.

Before and after layout, the worst case over each test's conditions:

| | sky130A | post-layout | gf180mcuD | post-layout | Limit |
|---|---|---|---|---|---|
| DC gain | 43.35 dB | 43.35 dB | 51.16 dB | 51.16 dB | 40 dB, 45 dB |
| Unity-gain frequency (1 pF) | 16.70 MHz | 16.46 MHz | 12.83 MHz | 12.71 MHz | 10 MHz |
| Phase margin | 76.9° | 76.2° | 80.3° | 79.7° | 60° |
| Supply current (target 30 µA) | 27.05 µA | 27.02 µA | 29.59 µA | 29.59 µA | ±20 % |
| Supply current, highest | 28.68 µA | 28.66 µA | 30.08 µA | 30.08 µA | 33 µA |
| Offset without mismatch | 3.31 mV | 3.32 mV | -1.70 mV | -1.70 mV | ±5 mV |
| Output range | 0.553 to 1.390 V | 0.553 to 1.389 V | 1.140 to 2.687 V | 1.140 to 2.686 V | 0.4 to 0.7 of the supply |
| 3-sigma offset (50 samples) | 6.84 mV | 4.66 mV | 5.40 mV | 4.21 mV | 10 mV |
| Area | 332 µm² | | 430 µm² | | 415 µm², 538 µm² |

The 3-sigma offsets differ after layout because extraction gives every
finger a device of its own, which draw other random values than the
schematic's devices; layout doesn't change the spread. With more
samples, they agree better: 6.33 and 5.65 mV over 200 samples on sky130A,
4.84 and 4.95 mV over 400 on gf180mcuD.

Extraction gives `x` its wiring resistance too, though Magic's resistance
extraction (`extresist`) doesn't count the fingers on it as driving it: it
reads a transistor's W/L as its width over twice its length and adds them
up in an integer, so fingers 2 µm wide and long count as 0. Ledare's Magic
starts the network of a net without a driver from the net itself (see
"Every net between devices gets a resistor network" in
[decisions/verification.md](../../ledare/docs/decisions/verification.md)).

## Routing alternatives

`ota_routing_layout.py` draws the routing from `ota_picture.py`. The
construction was first ported as authored routing from
`t3/routing-research-checkpoint` (`b5873ab`), originally
`ic/ledare/experiments/layout_structure/ota_stage_layout.py`, and the picture
replaced it with identical geometry. Three layout generators are selectable
through the normal OTA sweep's `--layout` argument:

* `ota_trunk_layout` exports the reflected M3 drain trunk.
* `ota_branch_layout` exports an asymmetric M3 output branch.
* `ota_m4_layout` lifts that branch to M4 with an explicit M3/M4 via.

The picture draws native-contact bundles, M2 collectors with M3 spines, and a
drain network and input route that its symmetry declaration reflects. The
left-only load diode connection and the output stay outside that symmetry,
which the picture's test pins. M1 straps join the supply contacts to their
native tap rails; the bias diode and central tail network are also routed here.
`draw_ota` returns the native placement, the expansion's routing and the
lowering result for inspection. No automatic routing or private layout fields
are used. The three generators state the load's and the pair's rows kept clear
of other nets' metal (`clear("load")`, `clear("pair")`, pictures.md,
"Techniques"), which `finish` checks in the drawn cell; `ota_layout` states
neither, as its pins over the cell's height cross both rows.

`ota_layout` uses the M3 trunk by default; `automatic_ota_layout` retains the old
implementation for comparison and for `ota_fast`. The default joins the core's
anchors to full-height M3 port columns, as its unchanged no-edge schematic ports
require for `Layout.instance` and `Layout.connect`. Bias and supply columns are
paired and the internal `x` trunk extends alongside the output, preserving the
input surroundings. A parent follower regression ties `inn` to `out` and joins
every parent port on both PDKs. The three standalone output specimens retain
their local segment exports; use the normal `ota_layout` for hierarchical
composition rather than treating a specimen as a drop-in pin interface.

`Layout.place_rows` places the named row picture directly, with source/drain contacts up for the pair and load,
and down for the tail/bias row. Minimum native-envelope gaps, top to bottom, are
600, 1000, 1200 and 600 nm (vdd/load, load/pair, pair/bias, bias/vss). These explicit
channel reserves replace the experiment's frozen automatic placement.

The initial port used 1500, 2000, 2000 and 1000 nm, making SKY130 too tall for its
415 µm² area budget. The checked-in `sweeps/routing_gaps_gf180mcuD.textproto`
compares eight gap tuples through the full spec, DRC, LVS and matching; all eight
pass on GF180. The selected tuple also passes the complete checks on SKY130,
where the next tighter screened tuple (500, 800, 1000, 500 nm) has contradictory
geometry constraints. This is a qualified common-PDK point, not a proof of
minimum area. An empty `routing_gaps_nm` uses this default. A nonempty override
must contain four nonnegative integer-nm values; the automatic and low-offset
layouts reject it rather than ignore it.

| Area | gf180mcuD | sky130A |
|---|---|---|
| Automatic reference | 430.3728 µm² | 332.0039 µm² |
| Initial authored port | 490.776 µm² | 420.9485 µm² |
| Compact authored default (all three outputs) | 393.25 µm² (31.46 × 12.50 µm) | 334.2415 µm² (27.97 × 11.95 µm) |
| Unchanged limit | 537.5 µm² | 415 µm² |

Compaction saves 19.9 % of the initial authored area on GF180 and 20.6 % on
SKY130. Against the automatic reference the new default is 8.6 % smaller on GF180
and 0.67 % larger on SKY130, with 26.8 % and 19.5 % of the area budgets remaining.

Physical regression tests check all three alternatives on both PDKs through
connectivity, DRC and LVS. Separate goldens pin their complete geometry. Tests
also check retained bundle/collector/reflection structure, exported layers,
constructor replay, unchanged native and non-output geometry, rejection of
missing spatial orders before route emission, and retention of the trunk's core
geometry in the default with its full-height pins. The six nominal specimens and
the normal default at those same sizes are the physical and electrical
qualification boundary. Other sizes can change contact topology or exhaust a
channel; selectors reject unsupported singleton/spine arrangements. For example,
`tail_ratio: 4` needs a new spine selection, doubled input/load lengths can
contradict the chosen drain alignment, and doubled bias fingers need a new tail
spine. The parameter golden records these named failures; there is no silent
fallback. Like the automatic reference, these plain rows refuse
`pair_columns: CLEAR` and `load_columns: CLEAR`. The fast OTA keeps automatic
routing for its ratio-nine tail, and the low-offset OTA keeps its grouped quads.

Fresh full-spec sweeps qualify all three compact alternatives at the nominal
sizes on both PDKs: 15 corner/temperature evaluations per AC/DC/swing measure and
50 mismatch samples, before and after extraction. All 123 evaluations, including
area, pass in every report. Every alternative passes all 70 mirror-parasitic
comparisons and both groups' wiring-drop checks, with exactly the four existing
geometric shortfalls: missing end dummies and interdigitation of the pair and
load. No specification limit or matching exception is changed.

For the default trunk, worst extracted results compare as follows:

| Measure | GF180 automatic → default | SKY130 automatic → default | Unchanged limit |
|---|---|---|---|
| DC gain | 51.160 → 51.160 dB | 43.351 → 43.350 dB | ≥45 / ≥40 dB |
| Unity-gain frequency | 12.712 → 12.728 MHz | 16.455 → 16.474 MHz | ≥10 MHz |
| Phase margin | 79.66 → 79.74° | 76.16 → 76.25° | ≥60° |
| Supply current, range over conditions | 29.592–30.085 → 29.593–30.086 µA | 27.019–28.657 → 27.017–28.657 µA | 24–33 µA |
| Absolute offset without mismatch | 1.704 → 1.705 mV | 3.317 → 3.317 mV | ≤5 mV |
| Output low / high | 1.140 / 2.686 → 1.140 / 2.686 V | 0.553 / 1.389 → 0.553 / 1.389 V | low ≤0.4, high ≥0.7 of supply |
| 3-sigma offset (50 samples) | 4.208 → 4.555 mV | 4.665 → 5.948 mV | ≤10 mV |

The default with full-height M3 pins separately passes all 123 evaluations,
DRC, LVS and symmetry on both PDKs through the normal block tests. These numbers
come from those default post-layout SpecReports, rather than the standalone
trunk sweeps. The standalone specimens retain their separate qualification in the six
sweep reports.

Extraction changes device enumeration; this single 50-sample comparison does not
establish a systematic change in mismatch performance. The qualification does
not extend to other sizes or remove the geometric matching requirements.

Run the full unchanged specification for each construction with the checked-in
sweep recipes (a completed sweep reports failures as well as passes):

```sh
for pdk in gf180mcuD sky130A; do
  for output in trunk branch m4; do
    timeout 1200s env USE_BAZEL_VERSION=9.3.0 bazelisk run //ic/blocks/ota:ota_sweep -- \
      ic/blocks/ota/sweeps/routing_$pdk.textproto \
      --layout=ic.blocks.ota.ota_routing_layout:ota_${output}_layout \
      --out=scratch/ota_routing_${pdk}_${output}
  done
done
```

Reports, GDS and verified extracted netlists stay in each output directory.
Use `--layout=ic.blocks.ota.ota_layout:automatic_ota_layout` for the automatic
comparison. To repeat the eight-point GF180 gap screen, use
`sweeps/routing_gaps_gf180mcuD.textproto` with the trunk generator.
For a shorter probe, copy a recipe into `scratch/` and select the spec's test
methods there; selecting `test_area` still runs DRC, LVS and matching, but makes
no electrical-spec claim. Render a sweep's GDS with
`//ic/ledare/layout:render -- --gds=... --pdk=... --out=scratch/ota.png`.

```sh
timeout 240s env USE_BAZEL_VERSION=9.3.0 bazelisk test \
  //ic/blocks/ota:ota_routing_layout_test \
  //ic/blocks/ota:ota_routing_golden_test \
  //ic/blocks/ota:ota_routing_check_test_gf180mcuD \
  //ic/blocks/ota:ota_routing_check_test_sky130A
timeout 180s env USE_BAZEL_VERSION=9.3.0 bazelisk run \
  //ic/blocks/ota:ota_routing_golden_test -- --update
```

## Variants

`BUILD.bazel` declares two more blocks: the same schematic and bench (from
`:ota`'s library), sized and checked for other targets. Each has its own
spec, its own parameter files (`params/ota_fast/`,
`params/ota_low_offset/`), its own golden file of what its layout draws
(`ota_fast_layout_golden.textproto`,
`ota_low_offset_layout_golden.textproto`) and, where its picture differs,
its own layout generator; no file is in two blocks' `srcs` (see "A block
sized for another target is another block" in
[decisions/schematics.md](../../ledare/docs/decisions/schematics.md)). The schematic's mirrored
pairs come with it, so both variants' pictures mirror the input pair and
the load, whatever their targets need; its matched groups come with it
too, but the pair's and the load's levels are in each block's parameters
(see [Matching](#matching)). Their targets are named after the
blocks, in this package: `//ic/blocks/ota:ota_fast_sweep`,
`//ic/blocks/ota:ota_low_offset_sky130A_render`, and so on.

| | `ota` | `ota_fast` | `ota_low_offset` |
|---|---|---|---|
| Use | a follower of half the supply | a follower into a sampling capacitor | the buffer of a ratiometric ADC's reference, half the supply |
| Load | 1 pF | 100 fF | 10 pF |
| Supply current | 30 µA | 30 µA, 27 µA of it in the tail | 30 µA |
| What counts | gain, bandwidth, offset | the follower's unity-gain frequency | offset from mismatch: 1.76 mV (sky130A), 3.22 mV (gf180mcuD) at 3 sigma, and how far the offset without mismatch moves over the supply, corners and temperatures |
| Pair, sky130A / gf180mcuD | 12 × 2 µm | 12 × 0.3 / 12 × 0.4 µm | 96 × 5 / 48 × 2 µm |
| Load, sky130A / gf180mcuD | 8 × 2 µm | 3 × 0.3 / 3 × 0.4 µm | 100 × 5 / 6 × 6 µm |
| Picture | `M3 \| M4` over `M1 \| M2` | the same | the pair and the load as cross-coupled quads |
| Pair's and load's matching level | moderate | minimal | precise |
| Area limit, sky130A / gf180mcuD | 415 / 538 µm² | 230 / 356 µm² | 4420 / 1291 µm² |

## ota_fast

### Spec

The OTA as a unity-gain follower driving an on-chip sampling capacitor,
whose settling is what counts: the unity-gain frequency of its loop, with
at least 60° of phase margin (9 % overshoot at most). `ota_fast_spec.py`
says why each limit is what it is:

* The load is 100 fF, a sampling capacitor with 0.2 mV rms of kT/C noise,
  rather than the base OTA's 1 pF. At 1 pF the output's wiring, 3 to 7 fF,
  is under 1 % of the load, so the layout couldn't show what it costs,
  and the unity-gain frequency would be the supply current's alone.
* The supply current is the base OTA's 30 µA (at most 33 µA at any
  condition), so that the bandwidth comes from sizing, not from current.
* The unity-gain frequency and the phase margin are the follower's own
  loop's, with `inn` joined to `out` as in use (`OtaBench.loop`). The
  bench's open-loop measurement holds `inn` at AC ground, so it leaves out
  what `inn` adds to the output's load: its wiring, and M2's gate, with
  its capacitance to the tail and the bulk (M2's overlap with its drain,
  `out`, which the open-loop bench counts as load, is shorted in the
  follower). Over the corners and temperatures, the loop's unity-gain
  frequency is 7.8 to 11.3 % below the bench's before layout and 10.2 to
  13.3 % below after, and its phase margin 0.4 to 4.6° higher. In the
  base OTA at 1 pF it is 2.4 to 6.4 % below before layout and 2.8 to
  7.1 % after, and in `ota_low_offset` at 10 pF 0.9 to 1.1 % (gf180mcuD)
  and 7.6 to 8.4 % (sky130A, whose pair is twenty times the base's area)
  below, with 0.4 to 6.3° more phase margin. Their specs keep the
  bench's, which errs the safe way on the phase margin, with room to
  spare on the unity-gain frequency.
* The unity-gain frequency is at least 219 MHz (sky130A) and 194 MHz
  (gf180mcuD): what the sizes below reach after layout at the worst
  condition, 231.5 and 204.7 MHz, less 5 %. How fast the follower must
  settle depends on a sampling period and an accuracy the spec doesn't
  model, so the limit only makes a change of the layout or the sizes that
  costs more bandwidth than that fail.
* Gain at least 30 dB, a 3 % gain error, and the offset limits of the base
  OTA three times as loose (30 mV at 3 sigma, 15 mV without mismatch):
  short, small devices gain less and match worse, and a sampled system
  calibrates static errors. The output range is the base OTA's, measured
  over ±200 mV of input rather than ±50 mV, as the gain is lower.
* The cell's area is at most a quarter more than it was when the limit
  was set, 184 µm² (sky130A) and 285 µm² (gf180mcuD), as no use gives the
  OTA room: a variant that buys bandwidth with wider devices pays for
  their area.

### Sizes

The unity-gain frequency of the loop is the pair's transconductance over
the load, the output's own capacitance and what `inn` adds to it. The pair
runs towards weak inversion, where a wider pair gains little
transconductance but adds capacitance on `out`: at the post-layout worst
condition, in four fingers, 12 µm wide gave 205 MHz on gf180mcuD and
231 MHz on sky130A, 32 µm 182 MHz on gf180mcuD and 24 µm 214 MHz on
sky130A. On gf180mcuD, 16 µm gave 204 MHz, with 0.2 dB more gain and 10 %
less offset from mismatch, but 1.4° less phase margin in a cell 1 µm
taller. On sky130A, 8 µm in two fingers gave 235 MHz, 1.4 % more than the
12 µm in four, for 0.6 dB less gain and 10 % more offset; the number of
fingers wasn't swept further. The bias branch gains no bandwidth, so the
tail takes 27 µA of the 30 (3 µA of bias and a ratio of 9: 205 MHz on
gf180mcuD, against 198 MHz with 25 µA). Minimum lengths cost gain and
offset: 26 dB at 0.28 µm on gf180mcuD, 19 dB at 0.15 µm on sky130A; the
devices are 0.4 and 0.3 µm long. The parameter files give the sweeps'
numbers.

### Layout

```text
tap vdd
M3 | M4
M1 | M2
M5 M6 | M6 M5
tap vss
```

The picture wanted, from layout principles, keeps the nets whose
capacitance the spec sees short: `out`, which adds to the 100 fF; `inn`,
which the follower joins to `out`; and `x`, the mirror's node, whose pole
sets the phase margin. That is the base OTA's picture, with three things
a picture can't say: the load turned with its drains down, beside the
pair's drains, so that `out` has one track rather than two; `x`'s column
only across the load row, between the two channels it joins; and the
pins only at the end of their columns where a parent joins them. So
`ota_fast` uses the base OTA's layout generator, and the rows decide the
rest. Each of the three was measured by changing that one decision in
scratch code that patches the engine while it draws (findings 1, 2 and 9
below): the load turned the other way is worse, and the other two cost
little. The layout is 21.6 × 13.2 µm on gf180mcuD and 16.2 × 11.4 µm on
sky130A, and passes DRC, LVS and the symmetry test.

The plan on gf180mcuD (sky130A's differs in its columns' x):

```text
ntap vdd
    tracks: out x
pmos M3x2 | mirrored (sources and drains up)
    tracks: out x | tail
nmos M1x4 | mirrored (sources and drains up)
    tracks: ibias inn inp
nmos M5x9 M6x1 | mirrored (sources and drains down)
    tracks: ibias | tail
ptap vss
column ibias at x = 0 um
column inn at x = 1.84 um
column inp at x = -1.84 um
column out at x = 0.92 um
column tail at x = -4.48, 4.48 um
column vdd at x = -2.8, 2.8 um
column vss at x = -3.82, 3.82 um
column x at x = -0.92 um
not mirrored: out, x; twins: out and x
```

The critique, on both PDKs:

* Symmetry: the test passes (93 parasitics compared on gf180mcuD). It
  can't compare `x` and `out`, which have no mirror image, and it says
  nothing of the devices: `M1 | M2` puts each transistor on one side, so a
  gradient across the axis is an offset. The offset is relaxed, so that
  is right for this target.
* Critical nets: `out` has 2.61 fF of wiring on gf180mcuD and 3.80 fF on
  sky130A, and `inn`, which the follower joins to it, 2.37 and 2.88 fF,
  against 100 fF of load and the devices' own capacitance, about 20 and
  12 fF on `out` and M2's gate on `inn`; `x` has 3.63 and 4.84 fF. At tt
  and 27 °C, the unity-gain frequency of the follower's loop falls by
  6.46 % (gf180mcuD) and 7.55 % (sky130A) after layout, and its phase
  margin by 1.40° and 2.44°: four and a half and three and a half times
  what layout costs the base OTA's loop at 1 pF (1.39 % and 2.18 %). The
  devices' junctions are the schematic's (the extracted fingers' areas and
  perimeters add up to the netlist's), so it is the wiring.
* Aggressors: there is no clock; `out` couples to `inn` (0.67 fF on
  gf180mcuD), which a follower joins to it anyway, and `x` to `inp` alike.
* Current: the tail carries nine times the bias current, up to 28 µA on
  gf180mcuD and 23 to 25 µA on sky130A (see Results). Its terminals are
  within 26 Ω of each other on gf180mcuD and 202 Ω on sky130A; the load's
  sources are within 8 Ω and 478 Ω of each other along `vdd`. Both sides
  alike, so the drops (a few mV at most on sky130A) add no offset; minimum
  widths are enough at these currents.
* Area: the tail's 18 fingers set the width, 2.7 times the pair's on
  gf180mcuD; the load is 4 µm wide in a well across the whole cell. About
  half the cell is empty; the tail folded into two rows saves a quarter
  of the area, but lengthens every pin (finding 8). A 4 × 1 µm bias device
  made it 31.6 µm wide rather than 21.6 µm, for no more bandwidth.
* Pins: every port has a column over the whole height, all within 4 µm
  of the axis: `inp` left and `inn` right of it, `out` next to `inn`
  (0.92 µm from the axis on gf180mcuD, inside `inn`; 1.84 µm on sky130A,
  outside it).

### Results

Before and after layout, the worst case over each test's conditions:

| | sky130A | post-layout | gf180mcuD | post-layout | Limit |
|---|---|---|---|---|---|
| DC gain | 31.51 dB | 31.52 dB | 35.35 dB | 35.35 dB | 30 dB |
| Unity-gain frequency of the loop (100 fF) | 250.2 MHz | 231.5 MHz | 218.4 MHz | 204.7 MHz | 219 MHz, 194 MHz |
| Phase margin of the loop | 79.6° | 77.3° | 75.4° | 74.0° | 60° |
| Supply current, highest | 28.27 µA | 28.27 µA | 31.09 µA | 31.09 µA | 33 µA |
| Offset without mismatch | 7.16 mV | 7.20 mV | -12.99 mV | -12.99 mV | ±15 mV |
| Output range | 0.461 to 1.501 V | 0.460 to 1.498 V | 1.150 to 2.881 V | 1.150 to 2.881 V | 0.4 to 0.7 of the supply |
| 3-sigma offset (50 samples) | 23.8 mV | 21.9 mV | 16.3 mV | 16.6 mV | 30 mV |
| Area | 184 µm² | | 285 µm² | | 230 µm², 356 µm² |

At tt and 27 °C, the unity-gain frequency of the loop is 314.9 MHz
(291.1 MHz after layout) on sky130A and 274.8 MHz (257.0 MHz) on
gf180mcuD: 15.8 and 17.2 times the base OTA's loop's, into a tenth of its
load, from the same current. On sky130A the tail carries 6 to 15 % less
than nine times the bias current, as its drain is low: the supply current,
which includes the 3 µA of bias, is 25.8 to 28.3 µA.

## ota_low_offset

### Spec

The OTA as the unity-gain buffer of a ratiometric 8-bit ADC's reference:
half the supply, divided from it, which sets the ADC's full scale, so that
the buffer's offset is a gain error of the ADC. `ota_low_offset_spec.py`
says why each limit is what it is:

* The offset from mismatch, at 3 sigma over 100 Monte Carlo samples, is at
  most half an LSB at full scale, 1/512 of the reference: 1.76 mV on
  sky130A and 3.22 mV on gf180mcuD, against the base OTA's 6.1 and 5.1 mV
  (over 100 samples). 100 samples know it to about 7 %.
* Without mismatch, the follower's offset at the nominal condition is the
  same in every part, so the divider can be drawn to absorb it, as a
  fraction of the supply, which the reference follows. How far the offset
  moves from that over the supply (±10 %), the corners and the
  temperatures can't be absorbed, and gets the other half LSB, so that the
  two are within an LSB. The offset itself is bounded at the base OTA's
  5 mV.
* The load is 10 pF, standing in for the reference node, and chosen for
  the phase margin: at 1 pF, every size that met the offset on sky130A had
  41 to 58° of phase margin at the worst condition. It isn't a decoupling
  capacitor that the ADC could draw its conversions' charge from while the
  buffer only restores it between them: to hold the reference within half
  an LSB through a conversion by itself, it would have to be hundreds of
  times the ADC's capacitor array, and an 8-bit array of
  [cdac](../cdac)'s unit capacitors is 5.1 pF on sky130A and 14 pF on
  gf180mcuD. The spec doesn't model the conversions.
* The unity-gain frequency is at least 1 MHz, the base OTA's limit of
  10 MHz into 1 pF at ten times the load, so that the sizes for a low
  offset keep the base OTA's transconductance. Gain at least the base
  OTA's 40 and 45 dB: the systematic offset, above, bounds the follower's
  error from it. The output range must include the reference ±10 %.
* The supply current is the base OTA's 30 µA (at most 33 µA at any
  condition), as `ota_fast`'s is, so that the offset comes from sizing,
  not from current.
* The cell's area is at most a quarter more than it was when the limit
  was set, 3536 µm² (sky130A) and 1033 µm² (gf180mcuD): the ADC's
  reference is described, but not where the buffer goes, so no use gives
  it room. The offset falls with the pair's area, so a search for a lower
  offset pays for it.
* Gradients across the die: the offset per unit of a linear gradient, of
  threshold and of current factor, worst over its direction, NMOS and
  PMOS each with a gradient of its own (`Gradients`; see
  [concepts.md](../../ledare/docs/concepts.md#specs)), which Monte Carlo
  mismatch doesn't model and the quads are drawn to cancel. Neither PDK
  publishes a gradient, so the spec assumes the gradients that every
  block's spec does ([process.py](../process.py)), 10 mV/mm of
  threshold and 1 %/mm of current factor, ten times the threshold
  gradient that the double tail's README calls large, so that a picture
  doesn't pass by a small gradient's grace; the offset that each causes
  may be a tenth of the budget for mismatch, on top of the random
  offset, so both together add at most a fifth to it, as in every spec
  (see "Gradients" in [the blocks' README](../README.md#gradients)).
  The limits are 32.2 µm (a µV of offset per mV/mm) and 322 µV per %/mm
  on gf180mcuD, and 17.6 µm and 176 µV per %/mm on sky130A. The plain
  pair at these sizes fails the threshold's on sky130A, and passes on
  gf180mcuD, where it would fail only with more than 14 mV/mm assumed
  (see Gradients below).

### Sizes

The offset is mostly the pair's, so its area sets it. On gf180mcuD,
48 × 2 µm (four times the base OTA's area) gives 2.26 mV, a margin of 30 %
for the post-layout samples, which draw other random values; eight fingers
6 µm wide give the same offset as sixteen 3 µm wide, in a layout 28.0 µm
wide rather than 41.5 µm (see the layout below). On sky130A,
96 × 5 µm (twenty times) gives 1.46 mV, with sixteen fingers 6 µm wide:
7 µm fingers gave more offset for more area, as the models' mismatch
changes with the finger's width. The load is about a third of the
offset's variance there: scaling its area at the same W/L and finger
width, with the same random draws, splits each sample's offset into the
pair's part and the load's, and the load's is 0.08 of 0.24 mV² (a quarter
of its area would make it 72 %, four times its area 11 %). On sky130A the
load is wide, W/L 20, for a low source-gate voltage: SKY130's PMOS
threshold is high at the slow PMOS corners, and with a 28 × 7 µm load
(W/L 4), `x` fell so low at fs, -40 °C and 0.9 of the supply that the
offset without mismatch moved 11.2 mV from its share at the nominal
condition, seven times what the spec allows there; 100 × 5 µm moves it
1.33 mV. Shorter loads move it less but match worse. The parameter files
give the sweeps' numbers.

### Layout

The picture wanted, from layout principles (Hastings, "The Art of Analog
Layout"):

```text
tap vdd
M3 M4 | M3 M4          # the load as a cross-coupled quad too
M4 M3 | M4 M3
tap vdd
tap vss                # a guard ring around each quad, really
D M1 M2 | M1 M2 D      # dummies at the ends of the rows
D M2 M1 | M2 M1 D      # the two rows facing, drains in the channel between
M5 M6 | M6 M5
tap vss
```

The input pair and the load each as a cross-coupled quad, common centroid
in both directions and mirror symmetric, so that a gradient changes both
of a pair alike and the routing gives both sides the same parasitics.
Dummy fingers at the ends of the quads' rows, so that every finger has the
same neighbours; the pair's rows facing each other, so that the drains,
`x` and `out`, share the channel between them and the inputs' gates are
outside it; and the quads away from the well's edge, inside guard rings.
The rows draw:

```text
tap vdd
M3 M4 | M3 M4
M4 M3 | M4 M3
tap vdd
tap vss
M1 M2 | M1 M2
M2 M1 | M2 M1
M5 M6 | M6 M5
tap vss
```

It differs from the wanted picture in three ways, each a finding below:
no dummies (finding 7); tap rows rather than rings (finding 6), all four
of which sky130A needs (without the substrate tap row, the pair's upper
row is 20.9 µm from a tap, and without the second well tap row, the
load's lower row 16.0 µm, where the PDK allows 15 µm); and the pair's
rows both turned with their drains down, as the rows can't route facing
ones (finding 4). The load is about a third of the offset's variance
(see Sizes), so its quad matters too, if less than the pair's; at 10 pF
it costs nothing the spec sees. On gf180mcuD, against the load in one row
(`tap vdd`, `M3 | M4`, then the substrate tap row and the pair's quad),
it costs `x` 3.1 fF and `out` 5.0 fF more wiring, 4.4 fF more between
them (6.6 against 2.2 fF), and saves area: the load's eight fingers 6 µm
long in one row are 53.4 µm wide, and its quad 28 µm, so the cell is
28.0 × 36.9 µm rather than 53.4 × 32.0 µm. The parameter files put the
pair's quad in a group whose columns are clear, so that only its own
nets' columns cross its rows (see
[Keeping columns off the quads](#keeping-columns-off-the-quads)). The
layout is 28.0 × 36.9 µm on gf180mcuD and 87.6 × 41.6 µm on sky130A, and
passes DRC, LVS and the symmetry test. Turned upside down, the tail on top, so
that the inputs cross the axis next to the pair rather than above the
load, it is as large, and the inputs' wiring is the same within 0.1 fF on
gf180mcuD: their pins span the cell anyway, so the crossing's place
changes only how far their other columns reach.

The plan on sky130A:

```text
    tracks: inn(X) inp(X) | inn(X) inp(X) | inn(X) inp(X) | inn(X) inp(X)
ntap vdd
    tracks: x | out
pmos M3x4 M4x4 | mirrored (sources and drains up)
    tracks: x
pmos M4x4 M3x4 | mirrored (sources and drains down)
    tracks: x | out
ntap vdd
ptap vss
    tracks: inn(L) inn(R) inp(L) inp(R)
nmos M1x4 M2x4 | mirrored (sources and drains down)
    tracks: x | out | tail | inn(R) inp(L) | inn(L) inp(R)
nmos M2x4 M1x4 | mirrored (sources and drains down)
    tracks: x | out | vss | tail | ibias
nmos M5x2 M6x1 | mirrored (sources and drains up)
    tracks: ibias
ptap vss
column ibias at x = -42.84, 42.84 um
column inn(L) at x = -10.56 um
column inn(R) at x = 31.68 um
column inp(L) at x = -31.68 um
column inp(R) at x = 10.56 um
column out at x = 0.315 um
column tail at x = -2.52, 2.52 um
column vdd at x = -43.47, 43.47 um
column vss at x = -1.28, 1.28 um
column x at x = -0.315 um
not mirrored: out, x; twins: out and x
group pair at rows[5]: shared, columns clear, the cell's rows 5 to 6 from the top, y = 5.87 to 21.48 um
```

The critique, on both PDKs:

* Symmetry: the test passes; the inputs cross the axis above the rows, on
  four tracks, as the preamplifier's do. It can't see what the quads are
  for (finding 10): the plain `M1 | M2` passes it too, and neither the test
  nor the Monte Carlo samples model gradients; the spec's gradient test
  does (see Gradients). Without mismatch, layout moves the offset by
  0.6 µV on both PDKs at tt and 27 °C.
* Matching: each quad's centroids are its middle in both directions, and
  both rows of the pair's quad are turned alike, so M1 and M2 have the
  same mix of neighbours and of the channels' tracks. The pair's places
  have two fingers each on gf180mcuD and four on sky130A, so current flows
  each way in half of them; the load's have one on gf180mcuD and four on
  sky130A. The fingers at the rows' ends have no dummies.
* Critical nets: at 10 pF, none; at tt and 27 °C, layout costs 0.57 %
  (gf180mcuD) and 1.35 % (sky130A) of the unity-gain frequency and 0.72°
  and 0.22° of phase margin. The wiring is large all the same: `x` has
  27.5 fF (gf180mcuD) and 129.9 fF (sky130A), `out` 16.1 and 66.4 fF, of
  which 6.7 and 30.2 fF between them (finding 3), and each input 16.0 and
  68.3 fF, against 5.9 and 8.0 fF in the base OTA. On sky130A, the load's
  sixteen gates and its quad as wide as the cell give `x` more than the
  75.0 fF it had with a 28 × 7 µm load in four fingers. The inputs'
  capacitance is on the reference's divider, beside the pair's gates.
* Aggressors: no clock. `x` couples to `inp` 2.9 fF (gf180mcuD) and
  15.4 fF (sky130A), and `out` to `inn` 2.4 and 9.6 fF, mostly beside
  each wide transistor's own gate wiring: the channel between the pair's
  rows, which carries the lower row's gates beside `x`, `out` and `tail`
  (finding 4), adds at most 0.16 and 1.2 fF of it. In the follower `out`
  and `inn` are one net, but `inn` and `inp` couple 1.87 and 9.54 fF, 90
  and 300 times as much as in the base OTA: from the output to the
  reference input (finding 11).
* Current: the tail's 20 µA; minimum widths are enough.
* Area: 1033 µm² on gf180mcuD (2.4 times the base OTA's) and 3642 µm² on
  sky130A (eleven times). On gf180mcuD the load's quad, 28 µm wide, sets
  the width; the pair's rows are 22 µm wide and the bias row 9 µm, which
  leaves the corners beside them empty, about a fifth of the cell. On
  sky130A long gates lie along x, so the pair's rows and the load's are
  all as wide as sixteen fingers 5 µm long, 85 µm, twice the cell's
  height, with `ibias`'s and `vdd`'s columns beside them, kept off the
  pair, and only the bias row's corners are empty, under a tenth of the
  cell (finding 8). The tap rows are about 2 µm of height each. The plain
  `M1 | M2` with the load in one row is 53.38 × 17.25 µm on gf180mcuD
  (921 µm²), as wide as the load's eight fingers 6 µm long. The extracted
  netlist on sky130A has 12950 resistors, against 2279 for the base OTA,
  and its post-layout spec took up to 12 minutes per test method on a
  loaded machine, so its tests have a shard per test method.
* Pins: `inn`'s pin is left of the axis and `inp`'s right of it, the other
  way round from the base and the fast OTA (finding 5); `out`'s is next to
  the axis, 2.9 µm (gf180mcuD) from `inn`'s.

### Results

Before and after layout, the worst case over each test's conditions (the
operating point's include 0.9 and 1.1 of the supply):

| | sky130A | post-layout | gf180mcuD | post-layout | Limit |
|---|---|---|---|---|---|
| DC gain | 47.28 dB | 47.28 dB | 54.20 dB | 54.20 dB | 40 dB, 45 dB |
| Unity-gain frequency (10 pF) | 2.16 MHz | 2.13 MHz | 2.08 MHz | 2.07 MHz | 1 MHz |
| Phase margin | 69.1° | 68.9° | 83.4° | 82.7° | 60° |
| Supply current (target 30 µA) | 27.00 µA | 26.97 µA | 29.53 µA | 29.54 µA | ±20 % |
| Supply current, highest | 29.42 µA | 29.40 µA | 30.22 µA | 30.22 µA | 33 µA |
| Offset without mismatch | 2.21 mV | 2.22 mV | 0.88 mV | 0.88 mV | ±5 mV |
| Its drift from the nominal offset, scaled with the supply | 1.33 mV | 1.33 mV | 0.83 mV | 0.83 mV | 1/512 of the reference: 1.58 mV, 2.90 mV at 0.9 of the supply |
| Output range | 0.576 to 1.538 V | 0.576 to 1.538 V | 1.137 to 2.367 V | 1.137 to 2.367 V | the reference ±10 % |
| 3-sigma offset (100 samples) | 1.46 mV | 1.51 mV | 2.26 mV | 2.03 mV | 1.76 mV, 3.22 mV |
| Area | 3642 µm² | | 1033 µm² | | 4420 µm², 1291 µm² |
| Offset per threshold gradient, worst (µV per mV/mm) | 0.050 µm | 0.056 µm | 0.023 µm | 0.025 µm | 17.6 µm, 32.2 µm |
| Offset per current-factor gradient, worst | 0.035 µV per %/mm | 0.036 µV per %/mm | 0.107 µV per %/mm | 0.108 µV per %/mm | 176, 322 µV per %/mm |

The offset without mismatch moves most at 0.9 of the supply, at fs and
-40 °C on sky130A and at ss and 125 °C on gf180mcuD; at tt and 27 °C,
0.9 of the supply moves it 0.54 mV (sky130A) and 0.34 mV (gf180mcuD) from
the nominal offset scaled with the supply. On gf180mcuD the post-layout
samples give 2.03 mV, 10 % less than the schematic's; the pictures of
these sizes tried (the pair in sixteen or eight fingers, as a quad or
plain, the load as a quad or in one row, the whole upside down) gave
1.98 to 2.73 mV after layout, from the same 2.26 mV, as each extracted
layout's fingers draw other random values. On sky130A they give 1.51 mV,
3 % more than the schematic's, 14 % below the limit.

### Gradients

The spec's gradient test measures the follower's offset at tt, 27 °C and
the nominal supply under linear gradients across the die, each finger
shifted by its place in the cell, from the cell's centre (see
"Gradients across the die" in
[writing_a_block.md](../../ledare/docs/writing_a_block.md#gradients-across-the-die)).
Of the quads, and of the base OTA's plain picture (`M3 | M4` over
`M1 | M2`) at these sizes, before and after layout (gf180mcuD /
sky130A), each polarity's part along x and along y and the worst, the
sum of the two polarities' longest. Of threshold, in µm (µV of offset
per mV/mm):

| Picture | NMOS along x | NMOS along y | PMOS along x | PMOS along y | Worst |
|---|---|---|---|---|---|
| plain, schematic | -20.12 / -84.11 | 0.000 / 0.001 | +3.24 / +55.08 | 0.012 / 0.026 | 23.37 / 139.20 |
| plain, extracted | -20.12 / -84.00 | 0.000 / 0.001 | +3.25 / +55.11 | 0.012 / 0.026 | 23.36 / 139.11 |
| quads, schematic | 0.000 / 0.000 | 0.001 / 0.003 | 0.000 / 0.000 | 0.022 / 0.047 | 0.023 / 0.050 |
| quads, extracted | 0.003 / 0.008 | 0.001 / 0.003 | 0.000 / 0.000 | 0.022 / 0.047 | 0.025 / 0.056 |

Of current factor, in µV per %/mm:

| Picture | NMOS along x | NMOS along y | PMOS along x | PMOS along y | Worst |
|---|---|---|---|---|---|
| plain, schematic | -12.05 / -41.27 | 0.000 / 0.002 | +15.59 / +41.27 | 0.058 / 0.016 | 27.64 / 82.54 |
| plain, extracted | -12.05 / -41.20 | 0.000 / 0.001 | +15.60 / +41.28 | 0.058 / 0.016 | 27.65 / 82.48 |
| quads, schematic | 0.000 / 0.000 | 0.001 / 0.006 | 0.000 / 0.000 | 0.106 / 0.030 | 0.107 / 0.035 |
| quads, extracted | 0.002 / 0.005 | 0.001 / 0.005 | 0.000 / 0.000 | 0.106 / 0.030 | 0.108 / 0.036 |

* The plain pair's NMOS part along x is its centroids' distance, 20.16 µm
  (gf180mcuD) and 84.48 µm (sky130A), times the follower's gain. For the
  threshold, the load's part is its distance (26.1 and 84.5 µm) times
  its transconductance over the pair's, 0.12 for the long load on
  gf180mcuD and 0.65 for the wide one on sky130A, and of the pair's
  opposite sign; for the current factor, it counts as much as the
  pair's, so a figure of threshold alone would value the load's quad on
  gf180mcuD at an eighth of what it buys.
* What the quads leave is mostly the load's along y: its centroid is
  11.6 µm (gf180mcuD) and 10.4 µm (sky130A) above the cell's centre, so a
  gradient along y shifts both its halves alike, which moves the
  systematic offset. That is no mismatch, and it depends on where the
  gradient's origin is. After layout, along x, the wiring adds 0.003 and
  0.008 µm.
* Against the limits, the quads pass by 99.7 % and more. The plain pair
  fails the threshold's on sky130A, 139.1 against 17.6 µm, and passes it
  on gf180mcuD, 23.4 against 32.2 µm; it would fail there with more than
  about 14 mV/mm assumed. Both pass the current factor's.
* Before layout, the plain pair's figures are 1000 (gf180mcuD) and 2800
  (sky130A) times the quads' for the threshold, and 260 and 2350 times for
  the current factor. `ota_gradient_test` draws both pictures at these
  sizes and checks that they are at least 100 times, whatever gradient
  the spec assumes, and at least 10 µm and 10 µV per %/mm, so that the
  ratio can't pass with nothing shifted; and that the plain pair fails
  the threshold's limit on sky130A and passes the others, as above. It
  is the regression of finding 10.
* At 1 mV/mm, which the double tail's README calls large, the plain
  pair's offset is at most 23 µV on gf180mcuD and 139 µV on sky130A, a
  hundredth and a tenth of their 3-sigma random offsets after layout (the
  quads' are 2.03 and 1.51 mV). The quads buy little against so small a
  gradient; they earn their wiring where gradients are larger or not
  known, which is why the spec assumes ten times as much.

### Keeping columns off the quads

The parameters put each quad's two rows in a group whose columns are
clear, or not (`pair_columns` and `load_columns`, `CLEAR` or `ANY`; see
"Groups and columns kept clear" in
[layout.md](../../ledare/docs/layout.md#groups-and-columns-kept-clear)):
kept clear, only the quad's own nets' columns cross its rows, its gates',
drains', sources' and bulk's, and the library stands the others beside
its diffusion, pins among them. Only the low-offset OTA's layout reads
these parameters: the base OTA's, which `ota` and `ota_fast` draw, has
no quads and refuses `CLEAR`. In a quad that still leaves each side's
drain and gate over the other member's gates: `out`'s column, which joins
`out`'s tracks either side of the pair's rows, crosses M1's fingers, as
`x`'s crosses M2's, and an input's column may cross the other input's
device. Clear lets those cross, as they are the group's own nets, and
the matching test's "no unrelated metal" still counts them, as they
aren't the member's own terminals. What clear keeps off a quad is the
bias's, the supplies' and the other quad's nets: `ibias`'s and `vdd`'s
columns from the pair, and the inputs', `ibias`'s and `vss`'s from the
load.

A sweep compared the quads kept clear on each PDK through layout, DRC,
LVS, the matching test, the symmetry test and the spec after layout
(worst over each test's conditions, after layout; each net's capacitance
summed from the extracted netlist; "metal" is other nets' `m3` over each
member's gate area). All pass DRC, LVS, the symmetry test and the spec:

| PDK, quads kept clear | Cell | Metal over the pair's gates | Metal over the load's gates | Unity-gain frequency | Phase margin | Offset per threshold gradient | 3-sigma offset | Each input's wiring | Between the inputs | `ibias`'s wiring |
|---|---|---|---|---|---|---|---|---|---|---|
| gf180mcuD, neither | 27.96 × 36.93 µm, 1033 µm² | 8.31 %, of `ibias`, `vdd` and the other side's drain | 9.33 %, of `ibias`, the inputs and `vss` | 2.068 MHz | 82.69° | 24.9 nm | 2.03 mV | 17.3 fF | 1.37 fF | 10.0 fF |
| gf180mcuD, the pair | 27.96 × 36.93 µm, 1033 µm² | 1.31 %, of the other side's drain | 9.33 % | 2.069 MHz | 82.69° | 24.7 nm | 2.03 mV | 16.0 fF | 1.87 fF | 11.4 fF |
| gf180mcuD, both | 33.30 × 37.54 µm, 1250 µm² | 1.31 % | none | 2.069 MHz | 82.72° | 25.6 nm | 2.44 mV | 21.1 fF | 6.29 fF | 13.8 fF |
| sky130A, neither | 85.09 × 41.56 µm, 3536 µm² | 2.12 %, of `ibias`, `vdd`, the other input and the other side's drain | 2.31 % of M3's, 1.90 % of M4's, of `ibias`, the inputs, `vss` and (over M3) `out` | 2.127 MHz | 68.93° | 55.8 nm | 1.51 mV | 67.8 fF | 9.49 fF | 15.4 fF |
| sky130A, the pair | 87.63 × 41.56 µm, 3642 µm² | 0.475 %, of the other input and the other side's drain | 1.49 % and 1.07 %, `ibias`'s no longer | 2.128 MHz | 68.92° | 55.8 nm | 1.51 mV | 68.3 fF | 9.54 fF | 30.5 fF |
| sky130A, both | 92.71 × 42.02 µm, 3896 µm² | 0.413 %, of the other side's drain | 0.413 % of M3's, of `out` | 2.128 MHz | 68.93° | 58.0 nm | 1.43 mV | 78.9 fF | 19.7 fF | 32.5 fF |
| Limit | 1291 µm², 4420 µm² | 1 % (no unrelated metal) | 1 % | 1 MHz | 60° | 32.2 µm, 17.6 µm | 3.22 mV, 1.76 mV | | | |

The pair kept clear costs little on either PDK. On gf180mcuD, `ibias`'s
and `vdd`'s columns stand beside the pair's rows within the width that
the load's 6 µm fingers set, and the cell is the same; on sky130A,
whose pair's rows are as wide as the load's, they stand beside both, at
±42.8 and ±43.5 µm, and the cell is 2.54 µm wider (3.0 %). The metal
over the pair's gates falls to what a quad kept clear still has, 1.31 %
on gf180mcuD and 0.475 % on sky130A, within precise's 1 % there.
`ibias`'s wiring is 14 % more on gf180mcuD and twice as much on sky130A:
its columns stand just inside `vdd`'s over the cell's height
(±10.64 against ±11.33 µm on gf180mcuD, ±42.84 against ±43.47 µm on
sky130A), and on sky130A its track below the pair runs across the cell,
beside the tail's (`x | out | vss | tail | ibias` in the description).
So `ibias` couples 3.03 rather than 0.11 fF to `vdd` on gf180mcuD, and
on sky130A 5.51 rather than 0.95 fF to the tail and 16.2 rather than
4.26 fF to `vss`, while it couples less to `x` and `out` on both.
`ibias` is the tail mirror's gate, the bias transistor's diode-connected
drain, a low-impedance node at 10 µA, and the tail is the pair's common
source: the coupling is a path from the supply into the tail current,
and from the common source into the bias, which moves both sides alike.
The inputs couple 0.49 fF more to each other on gf180mcuD and 0.05 fF
more on sky130A. The spec's figures are the same to 0.1 %, the 3-sigma
offsets to the digit, as the extraction lists the devices in the same
order.

The load kept clear too costs more. Its own nets are `x`, `out` and
`vdd`, so the inputs' columns, which cross it to the axis above it,
stand beside its rows, and with them `ibias`'s and `vss`'s. Against the
pair kept clear alone, as the parameter files draw it, the cell is 21 %
larger on gf180mcuD, 1250 rather than 1033 µm², 84 % of the room that
the area limit leaves above the cell, and 7.0 % on sky130A, 3896 rather
than 3642 µm² (10.2 % more than without any group). The inputs run
beside each other further, so that they couple 6.29 rather than 1.87 fF
(gf180mcuD) and 19.7 rather than 9.54 fF (sky130A) to each other, from
the reference buffer's output to its reference input (finding 11), and
each input's wiring is 32 % and 16 % more; the offsets per gradient are
4 % more on both. It buys the load's gates no metal (gf180mcuD) or
0.413 % of M3's (sky130A), rather than 9.33 % and 1.49 %. Its 3-sigma
offsets differ from the others by sampling: the extraction lists the
devices in
another order, so that they draw other random values (see
[Results](#results-1)).

So the parameter files keep the pair's quad clear on both PDKs
(`pair_columns: CLEAR`) and the load's on neither: the pair is most of
the offset from mismatch, and kept clear it costs no area on gf180mcuD
and 3 % on sky130A; the load kept clear would take most of gf180mcuD's
room, and on both PDKs double what finding 11 counts, for a rule that
nothing here simulates (what metal over a gate does to its stress and
its interface is in no model). `known_mismatches` lists what remains:
the pair's drains over each other's gates on gf180mcuD, and the load's
other nets' metal on both PDKs.

Of what clear keeps off the quads, `ibias`'s, `vdd`'s and `vss`'s
columns cross them only because their pins span the cell, as the OTA's
ports declare no edge (finding 2): `vdd` joins only the load's sources
and the tap rows, all above the pair, and `ibias` and `vss` the rows
below the load. Scratch layouts of the parameter files' rows with those
pins reaching one edge each (the schematic's ports given that edge),
which `finish` passes (DRC, LVS and the spec after layout weren't run),
give:

* without the pair's group, `vdd`'s pin reaching the top edge and
  `ibias`'s the bottom: the pair has what it has kept clear, 1.31 % on
  gf180mcuD and 0.475 % on sky130A, in the cells without groups, 1033
  and 3536 µm²; and the load 7 % (gf180mcuD) and 1.49 % and 1.07 %
  (sky130A), the inputs', `vss`'s and, over M3 on sky130A, `out`'s;
* with `vss`'s pin reaching the bottom edge too: the load 4.67 % on
  gf180mcuD, the inputs' alone, and on sky130A 0.662 % of M3's and
  0.25 % of M4's, within precise's 1 %. With the pair kept clear, as
  drawn, `vss`'s pin alone gives the load as much on sky130A, and
  `ibias`'s and `vss`'s on gf180mcuD, in the same cells.

So pins at the edges take the bias's and the supplies' metal off both
quads at no area, where the load kept clear would take 7 to 21 % more
and double the inputs' coupling to each other. What they cost is a
promise to every parent: that it joins `vdd` at the top edge and the
bias and `vss` at the bottom, which the reference buffer's parent, or
any other, may not want, and which the OTA's ports leave to it, as
every block here leaves its supplies. The parameter files keep the pins
over the cell's height and the pair clear; once a parent says where it
joins the bias and the supplies, edges are the cheaper way to the rule,
for a sweep through DRC, LVS and the spec to weigh.

## The three OTAs after layout

This historical comparison uses the automatic reference for `ota` and the
unchanged layouts of `ota_fast` and `ota_low_offset`. The compact authored
`ota` default is qualified [above](#routing-alternatives). The same
schematic and the same automatic rows engine, three targets. The wiring's
capacitance is from the extracted netlists; the changes are at tt and
27 °C, after layout against before (gf180mcuD / sky130A), of the
open-loop bench's unity-gain frequency and phase margin for `ota` and
`ota_low_offset`, and of the follower's loop for `ota_fast`, as their
specs measure them (measured on its loop, layout costs the base OTA
1.39 / 2.18 % of its unity-gain frequency):

| | `ota` | `ota_fast` | `ota_low_offset` |
|---|---|---|---|
| Size, gf180mcuD | 31.5 × 13.7 µm, 430 µm² | 21.6 × 13.2 µm, 285 µm² | 28.0 × 36.9 µm, 1033 µm² |
| Size, sky130A | 28.0 × 11.9 µm, 332 µm² | 16.2 × 11.4 µm, 184 µm² | 87.6 × 41.6 µm, 3642 µm² |
| `x`'s wiring | 10.2 / 14.3 fF | 3.6 / 4.8 fF | 27.5 / 129.9 fF |
| `out`'s wiring | 4.5 / 6.5 fF | 2.6 / 3.8 fF | 16.1 / 66.4 fF |
| between `x` and `out` | 0.76 / 1.40 fF | 0.17 / 0.20 fF | 6.7 / 30.2 fF |
| each input's wiring | 5.9 / 8.0 fF | 2.4 / 2.9 fF | 16.0 / 68.3 fF |
| between the inputs | 0.02 / 0.03 fF | 0.02 / 0.04 fF | 1.87 / 9.54 fF |
| Unity-gain frequency | -0.98 / -1.59 % | -6.46 / -7.55 % | -0.57 / -1.35 % |
| Phase margin | -0.64 / -0.75° | -1.40 / -2.44° | -0.72 / -0.22° |
| Offset without mismatch | -6 / +4 µV | +1 / +42 µV | +0.6 / -0.6 µV |

The engine draws all three well enough to pass their specs, and its
decisions cost each what its target makes them cost. The twins rule,
which runs `x`'s column over the whole cell beside `out`'s pin, keeps the
inputs symmetric in the base OTA's picture, which the base OTA needs; it
costs the fast OTA a fifth of `x`'s wiring, for 0.4 to 0.9 % of its
bandwidth, and buys the quads nothing the symmetry test sees (finding 1).
Every port's pin over the whole cell is free at 1 and 10 pF and costs the
fast OTA 1.4 to 2.1 % of its bandwidth, counting `inn`'s, which loads the
follower's output (finding 2). The quads' routing gives `x` three and nine
times the base OTA's wiring and couples it to `out` 9 and 22 times as
much, which the low-offset OTA's 10 pF hides and a faster OTA with a quad
couldn't (finding 3), and couples the inputs to each other 90 and 300
times as much (finding 11). The engine's own choice, where it had one
(the load's turning, finding 9), was the better one, though by the order
in which it tries them. Whether a picture matches the way the target
needs (finding 10), the Monte Carlo samples and the symmetry test don't
see: they pass the plain pair as well as the quad. The matching test
sees it, since the matched groups have levels: it fails the plain pair
for the low-offset OTA (see Matching). The low-offset spec measures it,
as the offset under gradients across the die: the plain pair fails its
threshold's limit on sky130A, and on gf180mcuD passes its limits with
figures 260 to 1000 times the quads'; `ota_gradient_test` checks on both
PDKs that they are at least a hundred times (see Gradients).

## Matching

The three blocks share the schematic's matched groups (`intents=` in
`ota.py`; see "Symmetry and matching" in
[concepts.md](../../ledare/docs/concepts.md)): the input pair M1 and M2,
the load M3 and M4, and the tail mirror, M6 and the `tail_ratio` units of
it that M5 is. The tail mirror is minimal in all three: it sets only the
tail current, and moves both sides' currents alike. The pair's and the
load's levels are each block's own, in its parameters (`input_matching`
and `load_matching`), as their targets differ:

* `ota`: moderate, as an amplifier's whose offset from mismatch is one of
  its targets: the spec limits it to 10 mV at 3 sigma, beside the gain
  and the bandwidth, and the pair's and the load's mismatch make it.
* `ota_fast`: moderate, as the base OTA's. The bandwidth is the target,
  but the spec limits the offset from mismatch too, three times as
  loosely as the base OTA's (a sampled system calibrates static errors),
  and the pair's and the load's mismatch make it: 23.8 mV of the 30 mV
  on sky130A, 16.3 mV on gf180mcuD (see its Results).
* `ota_low_offset`: precise. A low offset from mismatch is the target.
  On sky130A the load is about a third of its variance (see its Sizes);
  on gf180mcuD it is long so that its part is small, about 6 % if that
  part scales with its area (its parameter file: 8 × 8 µm rather than
  6 × 6 µm took the offset from 2.26 to 2.23 mV), but a gradient across
  it moves it more the larger it is. The layout draws both as
  cross-coupled quads.

What each layout meets (`:<block>_<pdk>_matching`), alike on both PDKs
but for the numbers (gf180mcuD / sky130A); the rules each group falls
short of are those that `known_mismatches` in `BUILD.bazel` lists:

| Block | Group | Level | Meets | Falls short of |
|---|---|---|---|---|
| `ota` | M1, M2 | moderate | minimal | interdigitation (centroids 15.1 / 13.7 µm apart, 0.55 of the group's extent), dummies |
| `ota` | M3, M4 | moderate | minimal | interdigitation (10.1 / 9.12 µm, 0.57), dummies |
| `ota_fast` | M1, M2 | moderate | minimal | interdigitation (3.68 / 2.32 µm, 0.57), dummies |
| `ota_fast` | M3, M4 | moderate | minimal | interdigitation (1.84 / 1.16 µm, 0.67), dummies |
| `ota_low_offset` | M1, M2 | precise | minimal | dummies, no unrelated metal on gf180mcuD (1.31 % of M1's gate area, under `out`'s `m3`, M2's drain) |
| `ota_low_offset` | M3, M4 | precise | minimal | dummies, no unrelated metal (9.33 / 1.49 %) |
| all three | M6, M5 | minimal | minimal | |

The base OTA's pair and load are plain mirrored pairs (`M1 | M2`,
`M3 | M4`), each transistor on its own side of the axis, so a gradient
across the axis is an offset. Interdigitated in one mirrored row of two
places a side (`M1 M2 | M1 M2`), the pair's six fingers would be three a
place, whose mirrored halves face opposite ways: a third of M1's sources
on the left and two thirds of M2's, so it would meet interdigitation,
its centroids 7.6 / 6.8 µm apart, and fall short of the current
direction instead (proposals/matching.md, "Pictures compared"). In three
places a side, `M1 M2 M1 | M2 M1 M2`, they are two a place, which meets
both: drawn by the rows in scratch code and measured by the matching
rules, its centroids are 5.04 / 4.56 µm apart, 0.18 of the group's
extent, with half of each member's sources on the left, in a cell
3.5 / 2.7 µm taller. The load's four fingers in `M3 M4 | M3 M4` are two
a place, which meets both too (0.29 of its extent). Neither picture has
been through DRC, LVS and the spec. No row's ends have dummies. The rows
can draw them (`row(..., dummies=1)`; step 6 of
[proposals/matching.md](../../ledare/docs/proposals/matching.md)): with a
dummy at each end of every row, the pair and the load meet the dummies
rule, but the pair's rows end on `tail`, so their dummies' gates, on
`vss`, are routed, the tail's row turns the other way, and the cell is
21 % larger (14 % with the fast OTA's sizes; 14 % for the low-offset
OTA's on sky130A and 51 % on gf180mcuD, whose load's fingers are 6 µm
long). The layouts don't choose them: what they buy against that, a
parameter and a sweep after layout would have to show.

The fast OTA's picture is the base OTA's, and falls short of moderate in
the same ways, but its plain pairs are what its target asks for: they
keep `x`'s drains left of the axis and `out`'s right of it, and their
wiring is what layout costs its bandwidth (see its Layout). Its pair's
four fingers in `M1 M2 | M1 M2` would be two a place, which meets
interdigitation (0.29 of the extent) and the current direction, in a
cell 2.9 / 2.2 µm taller, but puts both nets' drains on both sides of the
axis; its load's two fingers in `M3 M4 | M3 M4` would be one a place,
which falls short of the current direction instead. Neither has been
through DRC, LVS and the spec, so what it would cost the bandwidth isn't
known.

The low-offset OTA's quads meet every rule of their level but dummies
and no unrelated metal: common centroid (0 nm apart), dispersion,
compactness and the same well edges pass. The rows' end fingers have no
dummies, and on gf180mcuD, where the
load has one finger a place, each half of the load's rows is a run of
diffusion of its own, which also ends at the axis, where `x`'s drains
face `out`'s: there every one of the load's fingers is at a diffusion's
end, and dummies at the rows' ends would leave half of them so. The
parameter files put the pair's quad in a group whose columns are clear
([Keeping columns off the quads](#keeping-columns-off-the-quads)): only
its own nets' columns cross it, and of those, each side's drain's
crosses the other member's gates, `out`'s over M1 and `x`'s over M2,
1.31 % of each half's gate area on gf180mcuD, and with the other input's
0.475 % on sky130A, whose quads are 85 µm wide, within precise's 1 %.
Other nets' columns run over the load's gates, which isn't kept clear:
`ibias`'s, the inputs' and `vss`'s over 9.33 % of each half's gate area
on gf180mcuD, and the inputs', `vss`'s and `out`'s over 1.49 % of M3's
and 1.07 % of M4's on sky130A.
Drawn as the base OTA's plain pair at its sizes, the pair would fall
short of interdigitation and common centroid too, its centroids 20.2 /
84.5 µm apart (finding 10).

After layout, the symmetry test (`:<block>_<pdk>_symmetry`) compares
each group's members by the parasitic rules of its level, at the
operating point that each spec names (`operating_point`: the follower
that `test_operating_point` measures): the same drops from moderate up,
and at precise the same coupling of each member's drain to the nets that
the members share. The pairs' and the loads' drops are far within their
limits, a tenth of two units' random offset scaled to their fingers: at
most 1.55 µV apart in the base OTA (the load's sources on `vdd` on
sky130A, limit 215 µV), 19.9 µV in the fast one (the same, limit 1.1 mV)
and 0.14 µV in the low-offset one (limits 37.8 to 117 µV). The
low-offset OTA's pair falls short of the same coupling, which
`known_mismatches` lists. Its drains are `x` and `out`, which have no
mirror image, so the symmetry test's pairs don't compare them, and the
rows put `out`'s track beside the tail's across the quad, `x`'s further
from it: on gf180mcuD in the channel between the tail mirror and
the pair, where M2's drain couples 0.215 fF per finger to the tail and
M1's 0.137, and on sky130A in both channels that the tail runs in, below
the pair and between its rows, 0.462 and 0.122 fF (limits 0.012 and
0.015 fF). The load's drains are `x` and `out` too, but M3's is its
gates' net, which leaves M4 alone to compare, so the coupling compares
nothing there.

## Layout findings

Each finding says what is wrong, what it costs, which decision of the
rows engine causes it, and whether a different decision would be better
for every block (an engine bug), depends on the block's target (a
trade-off), depends on something the engine isn't told (intent), or is
something a picture can't say (picture vocabulary). Costs of single
decisions were measured by patching that decision in scratch code while
the engine drew, and running the sweep on the result; the engine itself
is unchanged.

The low-offset OTA's figures in the findings are of its rows without
the pair's group (`pair_columns: ANY`), as they were drawn when the
findings were measured, but where a finding says otherwise. As the
parameter files draw it now, the pair kept clear, its cell on sky130A
is 87.6 rather than 85.1 µm wide, `x` has 27.5 and 129.9 fF of wiring
(gf180mcuD and sky130A) rather than 27.9 and 129.7 fF, `x` and `out`
couple 6.7 and 30.2 fF rather than 6.6 and 30.2 fF, and the inputs
1.87 and 9.54 fF rather than 1.37 and 9.49 fF (see "Keeping columns off
the quads" and "The three OTAs after layout").

1. **The twin `x`'s column runs over the whole cell.** `x` and `out`
   have no mirror image (the load's gates map `x` to itself and its
   drains to `out`), so the rows make them twins, whose columns are
   mirror images, and `x`'s runs over the whole height as `out`'s pin
   does. In `ota_fast`, cut to the places it joins, `x` has 0.74 fF
   (gf180mcuD) and 1.05 fF (sky130A) less wiring, 20 and 22 % of it, and
   the worst unity-gain frequency of the follower's loop is 0.4 % and
   0.9 % higher (its phase margin within 0.05° on gf180mcuD, 0.4° higher
   on sky130A); but `inp`'s column then has `ibias`'s beside it with
   nothing alike beside `inn`'s (0.34 against 0.16 fF on gf180mcuD,
   14 times the symmetry test's tolerance; 0.32 against 0.08 fF to `vdd`
   on sky130A), so the test fails. In the low-offset OTA's quads, cut
   short, `x` has 0.92 fF (gf180mcuD) and 1.05 fF (sky130A) less, of
   27.9 and 129.7 fF, nothing the spec measures changes, and the symmetry
   test still passes, as `x`'s column there is beside the axis, not
   beside an input's. Decision: a column's extent (twins span what either
   joins, or the cell if either is a pin). Intent: the engine isn't told
   whether `x`'s capacitance or the inputs' symmetry matters more; for
   these three targets its choice costs little, and an OTA whose mirror
   pole is near its unity-gain frequency would want it the other way.
2. **Every port's pin is a column over the whole cell.** In `ota_fast`
   two pins load the follower's output: `out`'s, and `inn`'s, which the
   follower joins to it. Cut to the places their columns join, `out` has
   0.75 fF (gf180mcuD) and 1.05 fF (sky130A) less wiring, 29 and 28 % of
   it, and `inn` 0.99 and 1.29 fF less, 42 and 45 % of it. With `out`'s
   pin cut (and `x`'s column, as it must be to stay its twin's image), the
   worst unity-gain frequency of the follower's loop is 0.7 % and 1.0 %
   higher (206.0 against 204.7 MHz, 233.9 against 231.5 MHz); with the
   inputs' pins cut too, 1.4 % and 2.1 % higher (207.6 and 236.4 MHz).
   Cut, the inputs' columns leave stubs of m3 smaller than the PDKs'
   minimum area, which a patch would fix at little cost. A parent joins a
   pin at one height; the rest of the column is load. In the other two
   OTAs it is under 0.5 % of the load. Decision: which columns are pins
   (all ports, over the cell's height, so that `connect` can join them at
   any height). Trade-off: a block whose output's capacitance counts
   would rather have a pin where its parent joins it, which the parent
   knows and the picture can't say.
3. **The quads' `x` and `out` run beside each other across the cell.**
   In the quads, `x` and `out` have terminals on both sides of the axis,
   so their tracks overlap and can't share an index: each runs across both
   sides on its own index, next to the other's, in the four channels that
   hold both nets, two across the pair's rows and two across the load's
   quad (15.5 and 27.1 µm long on gf180mcuD; 74.3 µm in all four on
   sky130A, where the load's quad is as wide as the pair's rows). Their
   columns, both over the whole cell, are at ±0.33 µm (gf180mcuD) and
   ±0.315 µm (sky130A). `x` and `out` couple 6.6 fF (gf180mcuD) and
   30.2 fF (sky130A), against 0.76 and 1.40 fF in the base OTA, and `x`
   has 27.9 and 129.7 fF of wiring; with the load in one row, the pair's
   quad alone gives 2.2 fF between them and 24.8 fF on `x` (gf180mcuD, in
   a cell 53.4 µm wide). It is a capacitance from the mirror's node to the
   output, across the mirror; at 10 pF it costs nothing, but a fast OTA
   with a matched load couldn't afford it. Decision: where twins' columns
   go, and their tracks. Mirror images and twins are placed first, then by
   how far they reach, each pair at x and -x, at the free place nearest
   the middle of both nets' terminals: in a quad, whose terminals are on
   both sides, that is beside the axis (the base OTA's twins are at
   ±8.12 µm on gf180mcuD, outside the inputs). Overlapping twins' tracks
   each run across both sides, as their own mirror images. Trade-off: it
   keeps the inputs' surroundings alike on both sides, which the
   low-offset target needs.
4. **The pair's quad can't have its rows facing each other.** Turned so
   that both rows' drains face the channel between them, the rows fail:
   "channel 3: the straps of out, x cross each other's tracks whichever
   way they are ordered, however the rows are turned". The quad's drains
   alternate `x`, `out`, `x`, `out` above and `out`, `x`, `out`, `x`
   below, so with one track per net in a channel, one net's straps from
   below must cross the other's track. So the engine turns both rows the
   same way: `x` and `out` have tracks in two channels, and the channel
   between the rows carries the lower row's gates (`inp`, `inn`) beside
   `x`, `out` and `tail`. That shared channel costs little. With a
   substrate tap row between the pair's rows, so that no channel holds
   both the inputs and `x` or `out`, `x` couples to `inp` 14.1 rather
   than 15.4 fF on sky130A and 2.55 rather than 2.71 fF on gf180mcuD, and
   `out` to `inn` 10.0 rather than 9.6 fF and 2.21 rather than 2.36 fF.
   The rest is each wide transistor's own gate wiring beside its drain
   straps, as in the plain pair with the load's quad kept (`x` to `inp`
   10.1 and 2.11 fF, `out` to `inn` 9.7 and 2.10 fF). The facing rows
   can't be drawn, so what they would cost can't be measured; what they
   would buy here is at most what the shared channel adds, 1.2 fF of `x`
   to `inp` on sky130A and 0.16 fF on gf180mcuD, and they would put both
   rows' straps of `x` and `out` in one channel, beside each other, where
   finding 3's coupling would grow. Decision: a channel's track order (one
   track per net per channel), which leaves the engine only the rows
   turned alike. Trade-off: whether a quad would rather keep its gates
   away from its drains or its two drains away from each other depends on
   its target, and the engine can't offer the choice.
5. **The inputs' pins change sides with the picture.** In the base and
   the fast OTA, `inp`'s pin is left of the axis and `inn`'s right; in
   the low-offset OTA's quad, where each input crosses the axis, the pin
   is the left column of the net whose name comes first, `inn`, and the
   right one of `inp`. A parent wired for one would have its inputs
   crossed with the other, though the three are the same circuit. Cost:
   none inside the block. Decision: which columns are pins (by the nets'
   names). Intent: where the parent wants each pin is the parent's to
   say.
6. **Taps are rows across the cell.** Hastings would put each quad in a
   guard ring; the picture can only have tap rows across the whole cell,
   and on sky130A the low-offset OTA needs four (without the substrate
   tap row between the load and the pair, the pair's upper row is
   20.9 µm from a tap; without a second well tap row, the load's lower row
   16.0 µm; 15 µm is allowed). Each tap row is about 2 µm of height and
   spans the cell. On gf180mcuD, with eight 6 µm fingers per transistor,
   the pair's upper row would be 23.2 µm from a tap without that
   substrate tap row (20 µm allowed); without it, the pair needs sixteen
   3 µm fingers, whose rows are 41.5 µm wide rather than 22 µm, and the
   cell is 41.5 × 30.1 µm, 1251 µm², rather than 1033 µm². Decision:
   stacking (taps as rows). Picture vocabulary: a ring, or tap columns at
   the rows' ends, can't be said.
7. **No dummies.** The fingers at the ends of the quads' rows have other
   neighbours than the others; Hastings puts a dummy finger beyond each.
   A picture names schematic devices only, so a dummy would have to be a
   transistor in the schematic, shared here with the other two OTAs.
   Cost: not measurable here; extraction gives the models no
   length-of-diffusion or well-proximity parameters, so simulation treats
   every finger alike. Decision: a picture's names are the schematic's
   devices (and taps), each finger one of a device's. Picture vocabulary.
   Since step 6 of
   [proposals/matching.md](../../ledare/docs/proposals/matching.md), a row
   states its dummies (`row(..., dummies=1)`), which the layout reports
   for LVS rather than the schematic having them; with them, the quads
   meet the dummies rule but for the load's fingers at the axis on
   gf180mcuD, in a cell 14 % larger on sky130A and 51 % on gf180mcuD
   (Matching, above), which the layout doesn't choose yet.
8. **Every row is centred and the widest sets the cell's width.** In
   `ota_fast` the tail's 18 fingers make the bottom row 21.6 µm wide
   (gf180mcuD), 2.7 times the pair's, and the load, 4 µm wide, sits in a
   well across the whole cell: about half the cell is empty. A picture
   can't put two short rows side by side, such as the bias row beside the
   pair, or the load beside the tail, but it can fold the tail into two
   rows (`M5 M6 | M6 M5` over `M5 M5 | M5 M5`). That makes the cell
   13.5 × 16.3 µm (220 µm²) rather than 21.6 × 13.2 µm (285 µm²) on
   gf180mcuD, and 10.0 × 14.0 µm (140 µm²) rather than 16.2 × 11.4 µm
   (184 µm²) on sky130A, a quarter less on both; but the taller cell
   lengthens every pin and `x`'s twin column (findings 1 and 2): `out`
   has 2.90 rather than 2.61 fF (gf180mcuD) and 4.20 rather than 3.80 fF
   (sky130A), `x` 3.93 rather than 3.63 fF and 5.24 rather than 4.84 fF,
   and the worst unity-gain frequency of the follower's loop is 0.4 % and
   0.7 % lower. In `ota_low_offset` on gf180mcuD the pair's rows, 22 µm
   wide, and the bias row, 9 µm wide, under the load's quad, 28 µm wide,
   leave about a fifth of the cell empty; on sky130A the pair's rows and
   the load's quad are all 85 µm wide, and only the bias row's corners
   are empty. How many rows a device takes is the picture's, whatever its
   sizes on each PDK. With the 28 × 7 µm load of an earlier version,
   whose quad was 30 µm wide, a third of the sky130A cell was empty, and
   the pair's quad folded into four rows (`M1 M2 | M1 M2` and
   `M2 M1 | M2 M1`, a substrate tap row, and the two again) made it
   42.9 × 61.1 µm, 2619 rather than 3664 µm², with 7402 resistors in its
   extracted netlist rather than 10852; the same picture makes the cell
   28.0 × 57.0 µm on gf180mcuD, 1593 rather than 1033 µm², and with the
   sizes above on sky130A, 85.1 × 59.6 µm rather than 85.1 × 41.6 µm.
   Cost: area, and in `ota_fast` the critical nets' capacitance.
   Decision: stacking (one row across the axis at each height).
   Trade-off: in `ota_fast` the empty half is the price of short pins
   (finding 2), and folding is what a picture can say in place of rows
   side by side, which it can't. The number of rows isn't the engine's
   but the generator's, which has the parameters to choose a picture by
   and draws the same one on both PDKs.
9. **Rows are turned, among ties, in enumeration order.** The load of
   `ota_fast` joins its nets in as few places turned either way, and the
   engine takes the first, drains up, which puts `out` and `x` in the
   channel above the load as well as below it. Turned the other way, its
   drains beside the pair's, `out` has one track, but the load's sources
   then need a `vdd` track beside `x` and `out`: drawn so, `out` had 2.75
   against 2.61 fF (gf180mcuD) and 3.98 against 3.80 fF (sky130A), `x`
   3.82 against 3.63 fF and 5.03 against 4.84 fF, the cell was 0.6 and
   0.5 µm taller, and the worst unity-gain frequency of the follower's
   loop 0.2 % lower. The engine's way is the better one, but by its
   order: `orientations` ranks the ways only by the places they join nets
   in, and keeps ties in the order it enumerates them. Decision: the
   turning of a row. Engine bug: the tracks each way needs and the height
   of the cell it makes, which the engine can count without being told
   which nets are critical, would have broken the tie the same way for a
   reason, and among ways that join nets in as few places, fewer tracks
   and a lower cell are what any block would rather have.
10. **Until matched groups had levels and specs had gradients, no check
    saw whether a picture matches as the target needs.** The
    low-offset spec, its Monte Carlo samples and the symmetry test pass
    the plain `M1 | M2` with these sizes (53.38 × 17.25 µm on gf180mcuD,
    921 µm² against the quads' 1033 µm², with 44 % less wiring on the
    inputs, 27 % less on `x` and 58 % less on `out`) as well as the
    quads; the post-layout offsets of the pictures tried differ by the
    random draws of their extracted fingers (1.98 to 2.73 mV, the plain
    pair's 2.35 mV and the quads' 2.03 mV), not by their matching; and
    the symmetry test can't compare `x` and `out`, which have no mirror
    image. What the quads buy, immunity to gradients across the die, is
    in no model the tests run. Decision: none of the engine's; the
    engine and the checks aren't told how well the pairs must match, or
    against what. Intent. Since the schematic's matched groups have
    levels, the checks are told: the low-offset OTA's pair and load are
    precise (see Matching), and drawn as the plain pair its matching test
    fails on interdigitation and common centroid, the centroids 20.2 µm
    (gf180mcuD) and 84.5 µm (sky130A) apart, where the quads' are 0 nm
    apart. And since gradients across the die are conditions of the spec,
    the spec sees what the quads buy: its gradient test gives the plain
    pair 23.4 and 139.1 µm (µV of offset per mV/mm of threshold
    gradient), and the quads 0.025 and 0.056 µm: on sky130A the plain
    pair fails the limit that the spec's assumed gradients set, and
    `ota_gradient_test` checks on both PDKs that its figures are at least
    a hundred times the quads', and that it fails that limit on sky130A
    only (see Gradients). The engine still isn't told.
11. **The quad's inputs couple to each other.** `inn` and `inp` couple
    1.87 fF (gf180mcuD) and 9.54 fF (sky130A) in the low-offset OTA as
    the parameter files draw it, its pair kept clear (1.37 and 9.49 fF
    without the pair's group, where the figures below were measured),
    against 0.02 and 0.03 fF in the base OTA, and in the plain pair at
    the same sizes. Each input crosses the axis above the load on four m2
    tracks it shares with the other (`inn(X) inp(X)` in the plan), and in
    the channel between the pair's rows their tracks lie side by side,
    `inn(L)` beside `inp(L)` and `inn(R)` beside `inp(R)`, over 21.5 µm a
    side on sky130A (`inn(R) inp(L)` in the plan is one track, whose halves
    are on either side of the axis); with a substrate tap row between the
    pair's rows it is still 1.54 and 8.96 fF. In the reference buffer, a
    follower, `inn` is the output, from which the ADC draws its charge, and
    `inp` the divider's tap, so this is a capacitance from the output to the
    reference input, to which `inp`'s 0.69 and 1.43 fF to `out` add. No test
    sees it: the bench drives `inp` from an ideal source. Cost: none the
    spec measures; on a divider of high impedance, a path for the output's
    disturbances into the reference. Decision: how a net crosses its image
    (on tracks shared with the other net that crosses), and the order of a
    channel's tracks (the inputs' side by side). Trade-off: the crossing
    keeps the inputs' wiring alike on both sides, which the symmetry test
    checks and the low-offset target needs.
