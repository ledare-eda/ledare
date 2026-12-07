<!--
SPDX-FileCopyrightText: Lumiary AB
SPDX-License-Identifier: Apache-2.0
-->

# Fully differential Miller OTA

A fully differential two-stage operational transconductance amplifier with
Miller compensation, a resistive common-mode sense and a common-mode feedback
(CMFB) amplifier, for the amplifier of a fully differential switched-capacitor
stage in front of a SAR ADC's fully differential DAC, each output driving one of
the DAC's two arrays. It is the [Miller OTA](../miller_ota)'s fully differential
sibling, on both PDKs. Its ports are `inp`, `inn`, `outp`, `outn`, `vcm`, the
level that its outputs' common mode is held at, `ibias`, a sink that draws the
bias current out of it, `vdd` and `vss`.

It has no layout yet: its two stick diagrams, one drawn top to bottom and one
left to right, are planned once Ledare mirrors a layout's fill about each
frame's own axes and Stick draws a row of capacitor units (see
[Layout](#layout)). So it has the checks before layout alone.

- `fd_ota.schi`: the schematic
  ([schematic_format.md](../../docs/schematic_format.md)), drawn: the bias at
  the left, the first stage on the axis, a second stage and its compensation
  either side, and the CMFB amplifier with its sense at the right, joined by
  labelled bias nets.
- `fd_ota.proto`: the parameters and what a use requires.
- `fd_ota.bench` and `fd_ota.spec`: the bench and the spec as data
  ([bench_format.md](../../docs/bench_format.md)), with Ledare's measurement
  types alone.
- `parameters/<pdk>.txtpb` and `requirements/<pdk>.txtpb`: the sizes and the
  use's own figures; what the SAR ADC states about the stage comes from
  `SAR_ADC` ([sar_adc.bzl](../cdac/requirements/sar_adc.bzl)).

## The circuit

The first stage is a PMOS differential pair M1/M2 whose NMOS loads M3/M4 sink
fixed currents, `load_ratio` units of M10 each, the NMOS bias's diode, which M9
feeds with a copy of the bias current. Each of its outputs, `xa` and `xb`,
drives a second stage: the NMOS common-source M6a, whose PMOS source M7a is
`source_ratio` units of the bias diode M8, gives `outp`, and M6b and M7b give
`outn`. Each half has a Miller capacitor, CCa or CCb, a MIM capacitor, in series
with a nulling resistor, RZa or RZb, a poly resistor, from its output back to
its first-stage output. `outp` rises above `outn` when `inp` rises above `inn`.

The first stage's tail is two PMOS in parallel: M5, `tail_ratio` units of M8,
and M16, `control_ratio` units of M13, which the CMFB amplifier sets. Two poly
resistors, RCa and RCb, sense the outputs' common mode at `cm`. The CMFB
amplifier is an NMOS pair, M11 on `cm` and M12 on `vcm`, with the tail M15,
`cmfb_ratio` units of M10, and PMOS diode loads M13 and M14. Where the outputs'
common mode rises above `vcm`, M11 takes more of M15's current, M13's gate
falls, M16 gives the tail more, both first-stage outputs rise and both outputs
fall: one loop, through both stages and their Miller capacitors, holds the
outputs' common mode at `vcm`.

The loads sink what the tail gives where the CMFB pair is balanced, M13 at half
of M15's current: four `load_ratio` units equal two `tail_ratio` and
`control_ratio` times `cmfb_ratio`, which the schematic's `require` holds.

## Spec

The use is the switched-capacitor stage in front of the SAR ADC that the
folded-cascode OTA and the Miller OTA serve, in its fully differential form: two
sampling capacitors into the two inputs, two feedback capacitors from each input
to the output of the other sign, and each output driving one of the two arrays
of a fully differential DAC. So it takes what `SAR_ADC` states about the stage,
on each process: the load, now on each output; the converter's resolution and
the settling time; the capacitors, now each side's; the stage's output range,
whose span is the full scale; the offsets as fractions of the full scale; the
phase margin; and the lifetime. The stage's full scale is the converter's, so
the outputs' difference spans it, from minus half of it to plus half, and each
output swings a quarter of it either side of `vcm`.

The spec derives its limits from those figures as the Miller OTA's does: the
least DC gain, 0.5 / (accuracy beta), 54.2 dB; the least unity-gain frequency,
66.2 MHz, from settling linearly to half an LSB in the 60 % of the settling time
that slewing leaves; and the least slew rate of the outputs' difference, the
full scale in 40 % of it. Its tests:

- `frequency_response`: the differential gain, unity-gain frequency and phase
  margin where the outputs idle, at every MOSFET and passive corner, temperature
  and supply.
- `output_swing`: the gain and the phase margin with the outputs' difference at
  the full scale's ends.
- `operating_point`: the supply current against the bias that the parameters
  give, and against the budget; the offset without mismatch; and the outputs'
  common mode against `vcm`.
- `slewing`: the stage's step across the full scale and back, its slew rate and
  its settling to half an LSB in the settling time.
- `common_mode_loop`: the outputs' common mode through the same steps, which the
  second stages pull away from `vcm` as they slew, the rising output on its
  source's fixed current and the falling one on its driver's, settles to half an
  LSB in the settling time too. This is how the spec judges the CMFB loop's
  stability: a loop that rang, or was slow, would not settle.
- `offset`: over 50 Monte Carlo samples at the nominal condition, the offset at
  3 sigma and its mean, and the outputs' common mode at 3 sigma.

The spec doesn't measure the CMFB loop's phase margin, because Ledare's LoopGain
can't read a loop that is closed inside the block. It reads the response at a
net of its fixture, and this loop runs from `cm` through the CMFB amplifier and
both stages back to the sense: no fixture reaches `cm`. Driving `vcm` and
reading the outputs' mean, the nearest that a fixture gets, also moves the CMFB
pair's inputs together, whose response to that comes out as loop gain, and it
leaves out the sense's own pole, its resistors with the CMFB pair's gate. Hand
simulations of the schematic in ngspice, outside Ledare's runs, at tt and 27 °C,
show how far that is from the loop: through `vcm`, 43.6 dB at DC and a phase
margin of 68.0 degrees on gf180mcuD, and 36.7 dB and 61.5 degrees on sky130A,
where the loop broken at M11's gate by a voltage in series with it has 78.6 dB
and 72.4 degrees, and 69.6 dB and 77.7 degrees. So the spec judges the loop by
the common mode's settling, which reads the loop as it is.

Its own requirements (`requirements/<pdk>.txtpb`):

- `input_level_per_supply`: the inputs' common mode, the stage's virtual
  grounds, 0.3 of the supply on gf180mcuD, as for the Miller OTA, and 0.05 on
  sky130A (see [Design](#design)).
- `common_mode_per_supply`: where the outputs idle, `vcm`, the middle of the
  stage's range on gf180mcuD and 0.65 of the supply on sky130A (see
  [Design](#design)).
- `max_common_mode_error`: how far the outputs' common mode may stand from
  `vcm`, without mismatch and at 3 sigma with it. No use states it: a fully
  differential DAC samples both outputs alike, and the output range is held by
  the gain at its ends, where the outputs stand. So it is what the block took
  when the limit was set, with a quarter more.
- `max_supply_current`: the current that the design is for, with 10 % more, as
  the converter has no power budget that gives a fully differential stage its
  share. It is more than the single-ended stage's budget in `SAR_ADC`: two
  outputs each drive an array at the stage's speed.

A block without a layout has no area to measure, so its spec bounds no area
until it has one, and no gradient across the die, which only a layout's fingers
give.

## Design

**PMOS input pair, NMOS second stages.** As the Miller OTA: the inputs' common
mode stays low, where NMOS switches conduct well, and the second stage's driver
is an NMOS common-source stage, the faster device, whose gate the first stage's
NMOS loads hold near its V_GS.

**One CMFB loop, on the first stage.** The first stage's outputs need their
common mode set as much as the outputs do: with current-source loads it is
defined by nothing else. One loop that acts on the first stage sets both,
through the second stages, and its gain is both stages', so its error is small;
the Miller capacitors compensate it as they compensate the differential loop, as
a current into `xa` and `xb` is what both loops inject. A loop on the second
stages alone would leave the first stage's common mode free, and two loops would
need two amplifiers.

**On the tail, in part.** The CMFB amplifier sets the tail rather than the
loads, through a diode that carries the CMFB pair's current, so its output is a
low-impedance node whose pole stands far above the loop's crossover. It sets a
part of the tail, M16, beside M5's fixed part: half on gf180mcuD, two thirds on
sky130A. In hand simulations a CMFB-set tail whole, eight units of M13, put that
node's pole at about a ninth of the PMOS's transit frequency, which left the
loop 22 to 40 degrees of phase margin at ss and 125 C, against more than 60 with
M16 at half. And M16 needs the range to follow what M5 can't give: on sky130A,
at fs (slow PMOS), -40 C and 0.9 of the supply, the tail has 0.2 V, M5 falls
short, and M16 makes up the rest, which with a third of the tail, or with the
Miller OTA's PMOS unit, it couldn't: the tail fell short of the loads' current,
and the outputs stayed at the supply (see [Sizing](#sizing)).

**An NMOS CMFB pair, `vcm` at 0.65 of the supply on sky130A.** sky130A's PMOS
V_GS at the bias's density is 1.1 V at tt and 1.3 V with slow PMOS at -40 C, so
a PMOS pair at half of 1.62 V has no room for its tail; an NMOS pair, whose V_GS
reaches 0.75 V with slow NMOS at -40 C, needs its inputs above about 0.95 V. So
the outputs idle at 0.65 of the supply on sky130A, where each output's swing,
0.15 of the supply either side, stays within the stage's range, from 0.5 to 0.8.
On gf180mcuD the outputs idle at its middle.

**Each output swings half the full scale.** The stage's full scale is the
converter's input range, which a fully differential stage spans with each output
swinging half of it. Swinging each output the stage's whole range instead would
have doubled the full scale; on sky130A it would have put `vcm` at half the
supply, where no CMFB pair has room.

**The inputs at 0.05 of the supply on sky130A.** The input pair's |V_GS| reaches
1.3 V with slow PMOS at -40 C, which leaves the tail 0.13 V at 0.1 of 1.62 V,
the Miller OTA's level, and 0.2 V at 0.05. The pair is twice the Miller OTA's
width for the same reason, and the PMOS unit of the bias, which the tail and M16
copy, twice its width too.

**The sense.** RCa and RCb load each output for the differential signal, through
`cm`, which stands still for it, so each is about 50 kohm, well above the second
stage's output resistance; for the common mode they carry nothing. With the CMFB
pair's gate they make a pole at `cm`, which the CMFB pair's size keeps above the
loop's crossover.

## Sizing

The starting sizes are the Miller OTA's for the same stage, its input pair, its
mirror's length and its bias unit, with the second stage's current, the
compensation and the CMFB amplifier found by hand simulations of the schematic
in ngspice. Ledare's spec before layout then judged them on both PDKs, and
sweeps without layout (`ledare_sweep`, [sweeps.md](../../docs/sweeps.md)) chose
among their neighbours against the fixed requirements. Each figure below is a
sweep's, the worst over the spec's conditions before layout; `!n` fails at `n`
of them.

**gf180mcuD.** The starting sizes passed every test, the unity-gain frequency
5.6 % above its least. A grid of CC's width and each second stage's current
(`source_ratio`, 20 uA a unit) traded it against the phase margin:

| CC width | `source_ratio` | Phase margin | Unity-gain frequency | Settling | Supply current |
| -- | -- | -- | -- | -- | -- |
| 6.4 um | 10 | 63.3 deg | 73.8 MHz | 38.5 ns | 677 uA |
| 6.4 um | 12 | 66.2 deg | 75.9 MHz | 32.1 ns | 761 uA |
| 6.4 um | 14 | 68.5 deg | 77.6 MHz | 26.3 ns | 845 uA!45 |
| 7.2 um | 10 | 66.9 deg | 68.0 MHz | 40.3 ns | 677 uA |
| 7.2 um | 12 | 69.9 deg | 69.9 MHz | 31.7 ns | 761 uA |
| 7.2 um | 14 | 72.2 deg | 71.3 MHz | 27.7 ns | 845 uA!45 |
| 8.0 um | 10 | 70.1 deg | 63.0 MHz!4 | 41.2 ns | 677 uA |
| 8.0 um | 12 | 73.1 deg | 64.6 MHz!3 | 32.1 ns | 761 uA |
| 8.0 um | 14 | 75.4 deg | 65.9 MHz!1 | 32.3 ns | 845 uA!45 |

The parameter file takes 6.4 um and 12, which leave each of the two a tenth or
more above its least; 14 costs a current beyond the budget that 12 sets.

**sky130A.** The starting sizes, the Miller OTA's PMOS unit of 8 um and half of
the tail set by M16, latched at fs (slow PMOS), -40 C and 0.9 of the supply,
with the outputs at the supply and 194 uA from it: the tail had 0.13 to 0.2 V,
and M5 and M16 together couldn't give the loads' current. A sweep of what gives
the tail room:

| Variant | DC gain | Unity-gain frequency | Phase margin | Gain at the ends | Settling | Common mode, 3 sigma |
| -- | -- | -- | -- | -- | -- | -- |
| Starting sizes | 5.2 dB!5 | 2.1 MHz!5 | 61.7 deg | 43.5 dB!5 | 60.9 ns!3 | 30.6 mV |
| PMOS unit 16 um | 57.6 dB | 71.1 MHz | 62.0 deg | 56.7 dB | 40.2 ns | 30.6 mV |
| Input pair 96 um | 24.7 dB!5 | 19.4 MHz!5 | 44.9 deg!30 | 43.7 dB!5 | 51.6 ns!1 | 30.4 mV |
| Two thirds of the tail M16's | 37.5 dB!5 | 49.0 MHz!4 | 61.7 deg | 39.3 dB!5 | 51.3 ns!1 | 22.8 mV |
| PMOS unit 16 um, input pair 96 um | 57.7 dB | 89.0 MHz | 45.2 deg!31 | 56.8 dB | 37.3 ns | 30.3 mV |
| PMOS unit 16 um, two thirds M16's | 57.6 dB | 71.2 MHz | 62.0 deg | 56.8 dB | 40.3 ns | 22.6 mV |

A PMOS unit of 32 um, alone and with two thirds of the tail M16's, gave no
result: ngspice failed to write the operating point of the spec's first
simulation (`write ./m8_0_op.raw`), which these sweeps didn't pursue. The
parameter file takes the 16 um unit with two thirds of the tail M16's, whose
common mode spreads least. Its phase margin and unity-gain frequency stood 3.3
and 7.6 % above their least, so three more sweeps about it traded them, by RZ's
length, CC's length and each second stage's current:

| RZ | CC length | `source_ratio` | Phase margin | Unity-gain frequency |
| -- | -- | -- | -- | -- |
| 3.0 um | 11.51 um | 9 | 69.3 deg | 64.7 MHz!2 |
| 3.6 um | 11.51 um | 9 | 74.2 deg | 67.0 MHz |
| 3.6 um | 11.51 um | 10 | 74.0 deg | 67.8 MHz |
| 3.9 um | 11.51 um | 9 | 69.5 deg | 68.6 MHz |
| 3.9 um | 11.51 um | 10 | 67.8 deg | 69.5 MHz |
| 3.9 um | 11.51 um | 11 | 66.1 deg | 70.3 MHz |
| 4.3 um | 11.51 um | 9 | 62.0 deg | 71.2 MHz |
| 4.3 um | 11.51 um | 11 | 58.4 deg!3 | 73.4 MHz |
| 6.0 um | 11.51 um | 9 | 39.6 deg!72 | 95.0 MHz |
| 3.6 um | 12.5 um | 9 | 77.0 deg | 62.4 MHz!5 |
| 4.3 um | 12.5 um | 9 | 62.9 deg | 66.4 MHz |

More current in the second stages moves the unity-gain frequency little and
costs current beyond the budget (`source_ratio` 11, 638 uA), and RZ and CC trade
the two against each other. The parameter file takes RZ at 3.9 um, which leaves
the phase margin 15.8 % above its least and the unity-gain frequency 3.6 %:
layout adds capacitance on the first stage's outputs and on the outputs, which
the phase margin pays for, where the unity-gain frequency, the input pair's
transconductance over CC, moves less. Two variants gave no result, RZ at 3.0 um
with CC 12.5 um long and RZ at 3.6 um with `source_ratio` 11, as above.

At the parameter files' sizes, the spec before layout passes on both PDKs. The
worst over its conditions, against each limit:

| Test, figure | gf180mcuD | sky130A | Limit, gf180mcuD / sky130A |
| -- | -- | -- | -- |
| DC gain | 70.2 dB | 57.6 dB | at least 54.2 dB |
| Unity-gain frequency | 75.9 MHz | 68.6 MHz | at least 66.2 MHz |
| Phase margin | 66.2 deg | 69.5 deg | at least 60 deg |
| Gain at the full scale's ends | 70.0 dB | 56.8 dB | at least 54.2 dB |
| Phase margin there | 66.1 deg | 69.7 deg | at least 60 deg |
| Slew rate | 192 V/us | 93.7 V/us | at least 90.8 / 58.5 V/us |
| Settling | 32.1 ns | 39.1 ns | at most 50 ns |
| Common mode's settling | 35.1 ns | 32.0 ns | at most 50 ns |
| Common mode from `vcm` | 26.0 mV | 44.1 mV | at most 42.4 / 55.1 mV |
| Common mode, 3 sigma | 33.9 mV | 22.6 mV | at most 42.4 / 55.1 mV |
| Offset, 3 sigma | 10.9 mV | 8.62 mV | at most 16.5 / 10.8 mV |
| Offset, mean | 1.11 mV | 0.65 mV | at most 1.65 / 1.08 mV |
| Supply current | 761 uA | 560 uA | at most 792 / 616 uA |

Monte Carlo figures are the 95 % bounds of 50 samples' statistics. The common
mode's limits are what these sizes took, with a quarter more (see
[Spec](#spec)). The supply current's limits are the currents that the designs
are for, 720 and 560 uA, with 10 % more: the bias current times two, M8's and
M9's, and the units of the loads, the second stages' sources and the CMFB tail.

The sweeps were BUILD files in a package of the checkout's own, git-ignored
`scratch/sweeps/fd_ota`; the last of each:

```python
load("//ledare/sweep:sweep.bzl", "grid", "ledare_sweep")

ledare_sweep(
    name = "gf180mcuD",
    block = "//blocks/fd_ota",
    has_layout = False,
    pdk = "gf180mcuD",
    variants = grid(
        source_ratio = [10, 12, 14],
        cc_width = [{"um": 6.4}, {"um": 7.2}, {"um": 8.0}],
    ),
)

ledare_sweep(
    name = "sky130A",
    block = "//blocks/fd_ota",
    has_layout = False,
    pdk = "sky130A",
    variants = grid(
        source_ratio = [9, 10, 11],
        rz_length = [{"um": 3.6}, {"um": 3.9}],
    ),
)
```

```sh
bazel build --keep_going --build_event_json_file=/tmp/fd_ota.json \
  //scratch/sweeps/fd_ota:gf180mcuD //scratch/sweeps/fd_ota:sky130A
bazel run //scratch/sweeps/fd_ota:gf180mcuD_table -- --events=/tmp/fd_ota.json \
  --table=/tmp/fd_ota_gf180mcuD.txt
```

A grid's variants are relative to the parameter files at the time, so rerun
after a change of them they sweep about the new sizes.

## Matching

The circuit is symmetric about its axis: the halves are symmetric pairs, the
input pair, the loads, the second stages' drivers and sources, the nulling
resistors, the Miller capacitors and the sense, each of which `symmetric`
declares, and the tail, the bias and the CMFB amplifier are their own mirror
images. The CMFB amplifier's pair and its loads are no symmetry of the circuit,
as M11 is on `cm` and M12 on `vcm`, so they are mirrored pairs, which a layout
mirrors about the CMFB amplifier's own axis. `parasitic_symmetry()` asks that
the wiring's capacitances and resistances match their mirror images.

The matched groups, each at the level that its part of an error asks:

- The input pair and the loads, precise: each sets the offset, the loads as two
  fixed currents whose difference over the pair's transconductance is an
  input-referred offset.
- The CMFB pair, moderate: its offset is the outputs' common mode's error.
- The Miller capacitors, moderate: their difference turns a differential step
  into a common-mode one and splits the halves' poles.
- The CMFB loads, the second stages' drivers, the nulling resistors and the
  sense, minimal: their mismatch reaches what the spec measures divided by a
  gain or as a part of a difference.
- The bias mirrors, minimal: M8 and M9, which feed the NMOS bias; and the copies
  of the bias current, PMOS and NMOS, and M16 of M13, drawn of their units, one
  direction and their contacts alike, without `proximity`, and the PMOS without
  `same_well`, as each stands in the stage that it feeds: their errors are the
  CMFB loop's to take up, or set a current that no figure needs to a percent.

## Layout

None yet. A block's layout may wait (see
[writing_a_block.md](../../docs/writing_a_block.md#variants), "Its block's
layout"): without one, it has its checks before layout, its schematic, its spec
before layout, its purity and its parameters' and requirements' targets, and
none of a layout's, no DRC, LVS, extraction, spec after layout, symmetry,
matching or sign-off, which its exceptions file could list none of, so it has
none. Its sign-off table says that its layout's checks don't apply.

Two stick diagrams are planned, each a frame per part: the input stage, the
output stages, the CMFB amplifier and its sense, the compensation capacitors,
and the bias, which holds no pair.

- **Drawn top to bottom.** Each stage's two halves above and below one
  horizontal axis, every frame but the bias's mirrored top to bottom, the
  capacitors above and below a tie, and a `vss` rail on the shared axis in every
  frame, the bias's too, at which the frames align and strap.
- **Drawn left to right.** Each stage's pair about its own frame's vertical
  axis, and the Miller capacitors as one row of capacitor units with an axis,
  `capacitor_units("CCa | CCb", legs = "down")`.

They wait for Ledare to mirror each frame's fill about that frame's own axes, in
a layout of several frames, and for Stick to draw a row of capacitor units.
