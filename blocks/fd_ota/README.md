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

Its two stick diagrams (`fd_ota.stk`, left to right in five frames side by side,
and `fd_ota_top_to_bottom.stk`, top to bottom in eight frames side by side
aligned on one horizontal axis; see [Layout](#layout)) both pass DRC, LVS,
matching, symmetry, and sign-off on both PDKs with no fill-caused exception.

- `fd_ota.schi`: the schematic
  ([schematic_format.md](../../docs/schematic_format.md)), drawn: the bias at
  the left, the first stage on the axis, a second stage and its compensation
  either side, and the CMFB amplifier with its sense at the right, joined by
  labelled bias nets.
- `fd_ota.stk`: the left-to-right stick diagram
  ([stick_format.md](../../docs/stick_format.md)), five frames side by side, one
  subcell per frame (`bias_cell`, `input_stage`, `output_stage`,
  `compensation_stage`, `cmfb_stage`), with `fd_ota_layout_golden.txtpb` holding
  its layout hashes and bounding boxes on both PDKs.
- `fd_ota_top_to_bottom.stk`: the top-to-bottom stick diagram
  (`fd_ota_top_to_bottom`), eight frames side by side aligned at one shared
  horizontal axis (`align_axes`), holding `bias` directly beside seven
  `mirror_y`-only subcells (`input_stage`, `loads_stage`, `output_stage`,
  `resistors_stage`, `cmfb_stage`, `cmfb_loads_stage`, `compensation_stage`),
  with `fd_ota_top_to_bottom_layout_golden.txtpb` holding its layout hashes and
  bounding boxes on both PDKs.
- `fd_ota.proto`: the parameters and what a use requires.
- `fd_ota.bench` and `fd_ota.spec`: the bench and the spec as data
  ([bench_format.md](../../docs/bench_format.md)), with Ledare's measurement
  types alone.
- `parameters/<pdk>.txtpb`, `requirements/<pdk>.txtpb`, and
  `requirements/fd_ota_top_to_bottom/<pdk>.txtpb`: the sizes and the use's own
  figures; what the SAR ADC states about the stage comes from `SAR_ADC`
  ([sar_adc.bzl](../cdac/requirements/sar_adc.bzl)).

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
resistors, each three strips in series, RCa1 to RCa3 and RCb1 to RCb3, sense the
outputs' common mode at `cm`, each with a MIM capacitor across it, CSa or CSb,
which holds the divider at the CMFB loop's crossover, where M11's gate would
otherwise take `cm` from it. The CMFB amplifier is an NMOS pair, M11 on `cm` and
M12 on `vcm`, with the tail M15, `cmfb_ratio` units of M10, and PMOS diode loads
M13 and M14. Where the outputs' common mode rises above `vcm`, M11 takes more of
M15's current, M13's gate falls, M16 gives the tail more, both first-stage
outputs rise and both outputs fall: one loop, through both stages and their
Miller capacitors, holds the outputs' common mode at `vcm`.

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

**The reset, which the stage's integration must make.** The spec takes it that
each amplifying phase starts from idle. While the DAC converts, the stage
isolates the DAC from its outputs and precharges its feedback capacitors for the
two distinct common modes, the inputs' level, `input_level_per_supply`, on one
plate and `vcm` on the other, as its sampling capacitors take the next input.
Each amplifying phase then takes the outputs' difference at most half the full
scale, to either end. A stage that kept its prior output instead would start
each phase from the last one's end and could see a full-scale reversal, twice
the step that the spec judges, which its slew-rate and settling limits don't
cover. Nothing calibrates the offset, which is the converter's, and its own
test's: the stage's noise gain multiplies it at the outputs. The bench's stage
models the reset by the DC level from which it steps.

The spec derives its limits from those figures:

- **The sampling instant.** At the settling time after the step, 50 ns, the
  outputs' difference is within half an LSB of the full scale's end, which the
  spec splits in two halves: its settling, within a quarter of an LSB of where
  it ends, from the settling time on, and where it ends, within a quarter of an
  LSB of the full scale's end. Where it ends is the bench's reference time, two
  settling times after the step, 100 ns, where `SwitchedCapacitorStep` reads its
  `high`: the settling's band is about that value from 50 ns on, so the two
  limits together bound the error at the sampling instant. The second is the
  gain's static error, half the full scale over A beta, which the spec measures,
  the input pair's capacitance in beta, and which bounds the least DC gain, 1 /
  (accuracy beta), 60.2 dB.
- **The unity-gain frequency.** 66.2 MHz, from settling linearly to half an LSB
  in the 60 % of the settling time that slewing leaves.
- **The slew rate.** Of the outputs' difference, half the full scale in the 40 %
  of the settling time that slewing takes.
- **Each output's window.** The DAC that samples the outputs takes each within
  the stage's range, from `lowest_` to `highest_output_per_supply` of the
  supply, which `SAR_ADC` states. At the full scale's ends each output stands a
  quarter of the full scale from `vcm`, and moves from there by the common
  mode's error, by its half of the outputs' difference's error, and by
  mismatch's spread of both, of which the offset that the stage's noise gain
  multiplies is a part. The spec holds each output's Monte Carlo mean within the
  range less `max_output_3sigma`, and each output's spread, at 3 sigma, to
  `max_output_3sigma`: two allocations that together fit the range. Ledare holds
  a mean and a spread to two limits, never their sum (a tolerance interval would
  mix the two limits that requirements state apart), so the window is split in
  the two. The mean's allocation takes the common mode's error, the gain's and
  mismatch's shift of the mean; the spread's takes the common mode's spread,
  from the CMFB pair's offset and the sense's, and each output's half of the
  outputs' difference's.
- **The stage's feedback in the window.** The outputs stand through the stage's
  feedback factor, Cf / (Cs + Cf), a half, in the follower's DC feedback, so
  that each output moves by half of the offset that the stage's noise gain, 2,
  multiplies, as at the end of its amplifying phase: a follower of unit feedback
  would show half of that. The input pair's capacitance, which a DC operating
  point has none of, raises the stage's noise gain by a further Cin / (Cs + Cf):
  4 % on gf180mcuD and 12 % on sky130A, from M1's gate capacitance where the
  outputs idle at tt, 42 and 118 fF, against 1 pF. It enlarges only the offset's
  share of each output's spread, which the allocation's quarter more covers.

Its tests:

- `frequency_response`: the differential gain, unity-gain frequency and phase
  margin where the outputs idle, at every MOSFET and passive corner, temperature
  and supply. The follower drives the inputs' difference, half on each input and
  opposite, as `VAC`'s 1 V through two controlled sources, so that the response
  is the differential one, whatever the stages' operating points.
- `output_swing`: the gain and the phase margin with the outputs' difference at
  the full scale's ends.
- `operating_point`: the supply current against the bias that the parameters
  give, and against the budget, and the offset without mismatch.
- `output_range`: each output at each end of the full scale, through the stage's
  feedback factor, over 50 Monte Carlo samples at every condition: its mean
  within the range less the spread's allocation, and its spread at 3 sigma
  within the allocation.
- `slewing`: the amplifying phase from the reset to each end of the full scale:
  its slew rate, its settling, and where it ends, which `SwitchedCapacitorStep`
  reads at the bench's reference time (its `high`), held to the full scale's
  end.
- `common_mode_loop`: the common mode's return after a disturbance of the common
  mode alone. A quarter of each output's load goes to a kick, which steps by a
  plate's step, both outputs the same way, as the DAC's switching kicks its
  arrays, each way. From the settling time on, the common mode stays within half
  an LSB of the full scale of where it stood before the kick
  (`SwitchedCapacitorStep`'s `low`), the operating point that the loop holds
  without one: it settles within a quarter of an LSB of where it ends at the
  reference time, which is within a quarter of where it stood. A loop that rang,
  or was slow, would not. It is a requirement of its own, not a stand-in for the
  loop's phase margin: a phase margin bounds neither the large signal's settling
  nor M16's current while it slews.
- `common_mode_loop_gain`: the CMFB loop's phase margin, at every MOSFET and
  passive corner, temperature and supply, with the outputs where they idle, as
  `frequency_response` reads the differential loop's. A BrokenLoopGain breaks
  the loop at M11's gate, where the sense enters the CMFB amplifier, and reads
  the loop gain there by Tian's method, two AC analyses at the break
  ([measurement_types.md](../../docs/measurement_types.md#ledares-library)). The
  test holds the margin to the stage's phase margin, `min_phase_margin`, as
  `frequency_response` holds the differential loop's. `SAR_ADC` states that
  figure for the stage's amplifier at unity feedback; holding the CMFB loop, a
  loop inside the block, to it is fd_ota's own choice, and `common_mode_loop`
  checks the common mode's settling separately (see
  [The CMFB loop's phase margin](#the-cmfb-loops-phase-margin)).
- `offset`: over 50 Monte Carlo samples at the nominal condition, the offset at
  3 sigma and its mean.

Its own requirements (`requirements/<pdk>.txtpb`):

- `input_level_per_supply`: the inputs' common mode, the stage's virtual
  grounds, 0.3 of the supply on gf180mcuD, as for the Miller OTA, and 0.05 on
  sky130A (see [Design](#design)).
- `common_mode_per_supply`: where the outputs idle, `vcm`, the middle of the
  stage's range on gf180mcuD and 0.6 of the supply on sky130A (see
  [Design](#design)).
- `max_output_3sigma`: each output's spread from mismatch that the window leaves
  for it, which no use states: what the block took when the limit was set, with
  a quarter more. On gf180mcuD it was set again when the CMFB loop's
  transconductance was halved for its phase margin, at 75.5 mV, 60.4 mV with a
  quarter more: the window has the room, as each output's end of the swing
  stands 0.125 of the supply, 371 mV at 0.9 of it, from the range's end, of
  which the mean takes at most 48 mV (see
  [The CMFB loop's phase margin](#the-cmfb-loops-phase-margin)).
- `max_supply_current`: the current that the design is for, with 10 % more, as
  the converter has no power budget that gives a fully differential stage its
  share. It is more than the single-ended stage's budget in `SAR_ADC`: two
  outputs each drive an array at the stage's speed. sky130A's design is for 600
  uA since the CMFB amplifier's tail doubled, within the 616 uA set for its 560.
- `max_area`: what each framed subcell layout took when its limit was set, with
  a quarter more, as no floorplan gives the stage room: `12,534` and
  `12,607 µm²` for `fd_ota` (`10,027.1 µm²` on sky130A and `10,085.9 µm²` on
  gf180mcuD), and `17,037` and `22,125 µm²` for `fd_ota_top_to_bottom`
  (`13,629.9 µm²` on sky130A and `17,699.7 µm²` on gf180mcuD), set when the
  sense resistors were split into three strips a side (see
  [The sense resistors' strips](#the-sense-resistors-strips)).

The latch that the first sizes met on sky130A, the outputs at the supply at fs
(slow PMOS), -40 C and 0.9 of the supply (see [Sizing](#sizing)), stays a
regression of the spec: the supply current against the parameters' bias fails
it, as every test that reads the outputs there.

The spec does not yet include a die-gradient test; its input pair, loads, and
CMFB pair are drawn as cross-coupled quads.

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
low-impedance node whose pole stands above the loop's crossover. It sets a part
of the tail, M16, beside M5's fixed part: a quarter on gf180mcuD, two thirds on
sky130A. In hand simulations a CMFB-set tail whole, eight units of M13, put that
node's pole at about a ninth of the PMOS's transit frequency, which left the
loop 22 to 40 degrees of phase margin at ss and 125 C, against more than 60 with
M16 at half. Those hand simulations read the loop by a voltage injection at
M11's gate, which reads it high: the spec's test reads less (see
[The CMFB loop's phase margin](#the-cmfb-loops-phase-margin)). And M16 needs the
range to follow what M5 can't give: on sky130A, at fs (slow PMOS), -40 C and 0.9
of the supply, the tail has 0.2 V, M5 falls short, and M16 makes up the rest,
which with a third of the tail, or with the Miller OTA's PMOS unit, it couldn't:
the tail fell short of the loads' current, and the outputs stayed at the supply
(see [Sizing](#sizing)).

**The CMFB amplifier's own PMOS unit.** M13, M14 and M16 are units of
`cmfb_load`, apart from the bias's unit, `bias`. M13's node carries the gates of
M13 and of M16's units, and its pole is the CMFB loop's next after the
compensation's: where sky130A's bias unit grew to 32 um at 1 um, for the gain
and the tail's room, M13 and M16 at that size put the pole at about 44 MHz, the
loop's crossover, which left the loop 10 to 17 degrees of phase margin in hand
simulations, and the common mode, kicked, never settled. At 16 um at 0.5 um the
hand simulations read 60 degrees and more, by the voltage injection that reads
high, and the kick settles. The CMFB loop's redesign then gave sky130A's unit
twice the width, 32 um at 0.5 um, for twice M13's current: M16's 80 uA is two
units of it rather than four, so M13's node has twice M13's transconductance for
the same gates (see
[The CMFB loop's phase margin](#the-cmfb-loops-phase-margin)). On gf180mcuD the
two units are one size.

**An NMOS CMFB pair, `vcm` at 0.6 of the supply on sky130A.** sky130A's PMOS
V_GS at the bias's density is 1.1 V at tt and 1.3 V with slow PMOS at -40 C, so
a PMOS pair at half of 1.62 V has no room for its tail; an NMOS pair, whose V_GS
reaches 0.75 V with slow NMOS at -40 C, needs its inputs above about 0.9 V. So
the outputs idle at 0.6 of the supply on sky130A, where each output, 0.15 of the
supply either side at the full scale's ends, stands from 0.45 to 0.75 of it,
0.05 inside the stage's range at the top for the common mode's error and spread.
At 0.65, where the first sizes idled, the top was the range's end, which no
error fits. On gf180mcuD the outputs idle at the range's middle.

**Each output swings half the full scale.** The stage's full scale is the
converter's input range, which a fully differential stage spans with each output
swinging half of it. Swinging each output the stage's whole range instead would
have doubled the full scale; on sky130A it would have put `vcm` at half the
supply, where no CMFB pair has room.

**The inputs at 0.05 of the supply on sky130A.** The input pair's |V_GS| reaches
1.3 V with slow PMOS at -40 C, which leaves the tail 0.13 V at 0.1 of 1.62 V,
the Miller OTA's level, and 0.2 V at 0.05. The pair is twice the Miller OTA's
width for the same reason, and the PMOS unit of the bias, which the tail copies,
four times its area.

**The gain.** On sky130A the second stage's gain is its driver's
transconductance's, which slow NMOS at 125 C wants: the driver is twice the
Miller OTA's width, 72 um, and the bias unit 1 um long, so that the second
stages' sources hold their output resistance. A longer driver lost gain there.
The driver is 0.6 um long, 0.4 um on gf180mcuD, shorter than it was: its gate is
most of the first stage's outputs' capacitance, which sets the second pole of
both loops (see [The CMFB loop's phase margin](#the-cmfb-loops-phase-margin)).

**The sense.** The sense resistors, three strips a side in series (see
[The sense resistors' strips](#the-sense-resistors-strips)), load each output
for the differential signal, through `cm`, which stands still for it, so each is
well above the second stage's output resistance, about 50 kohm on sky130A and 36
kohm on gf180mcuD, which has gain to spare; for the common mode they carry
nothing. With the CMFB pair's gate and the wiring on `cm` they make a pole at
`cm`: 100 kohm with a CMFB pair twice as wide left the loop 17 degrees in hand
simulations, and at 50 kohm the pole stood near the crossover on sky130A, where
it set the loop's margin. A MIM capacitor across each, CSa and CSb, holds the
divider at the crossover: about 150 fF on sky130A and 55 fF on gf180mcuD,
against the gate's and the wiring's tens of fF. Each loads its output for the
differential signal, as `cm` stands still for it, which the shorter driver pays
for (see [The CMFB loop's phase margin](#the-cmfb-loops-phase-margin)).

## Sizing

The starting sizes are the Miller OTA's for the same stage, its input pair, its
mirror's length and its bias unit, with the second stage's current, the
compensation and the CMFB amplifier found by hand simulations of the schematic
in ngspice. Ledare's spec before layout then judged them on both PDKs, and
sweeps without layout (`ledare_sweep`, [sweeps.md](../../docs/sweeps.md)) chose
among their neighbours against the fixed requirements. Each figure below is a
sweep's, the worst over the spec's conditions before layout; `!n` fails at `n`
of them. The sweeps' sizes are the first sizing's: the CMFB loop's redesign
later changed the CMFB amplifier's, the sense's and the drivers' (see
[The CMFB loop's phase margin](#the-cmfb-loops-phase-margin)), and the table at
the end of this section gives the parameter files' figures.

**gf180mcuD.** A grid of CC's width and each second stage's current
(`source_ratio`, 20 uA a unit) trades the unity-gain frequency against the phase
margin:

| CC width | `source_ratio` | Phase margin | Unity-gain frequency | Settling | Common mode's settling | Each output, 3 sigma | Supply current |
| -- | -- | -- | -- | -- | -- | -- | -- |
| 6.4 um | 10 | 63.3 deg | 73.8 MHz | 24.1 ns | 22.2 ns | 38.6 mV | 677 uA |
| 6.4 um | 12 | 66.2 deg | 75.9 MHz | 22.5 ns | 20.4 ns | 38.6 mV | 761 uA |
| 6.4 um | 14 | 68.5 deg | 77.6 MHz | 23.8 ns | 18.4 ns | 38.7 mV | 845 uA!45 |
| 7.2 um | 10 | 66.9 deg | 68.0 MHz | 24.8 ns | 21.3 ns | 38.6 mV | 677 uA |
| 7.2 um | 12 | 69.9 deg | 69.9 MHz | 26.8 ns | 16.3 ns | 38.6 mV | 761 uA |
| 7.2 um | 14 | 72.2 deg | 71.3 MHz | 27.8 ns | 15.9 ns | 38.7 mV | 845 uA!45 |
| 8.0 um | 10 | 70.1 deg | 63.0 MHz!4 | 29.3 ns | 17.9 ns | 38.6 mV | 677 uA |
| 8.0 um | 12 | 73.1 deg | 64.6 MHz!3 | 30.9 ns | 17.4 ns | 38.6 mV | 761 uA |
| 8.0 um | 14 | 75.4 deg | 65.9 MHz!1 | 31.8 ns | 17.1 ns | 38.7 mV | 845 uA!45 |

The sweep chose 0.624 pF (`6.4 × 47 µm`) and `source_ratio = 12`, which leave
each of the two a tenth or more above its least; 14 costs a current beyond the
budget that 12 sets. The parameter file drew that capacitance as `10 × 30.4 µm`
(`0.6242` against `0.6240 pF` including perimeter fringing), so that each MIM
plate met GF180MCU's MP.9 (`10 µm`, twice the `5 µm` minimum), which shrank the
drawn layout by 13 %. It now draws it as two units of `10 × 15.1 µm` a side, the
same area with a little more perimeter, about `0.625 pF`, so that the
left-to-right layout stands them upright (see [Layout](#layout)). Every variant
passes the rest: the gain, where each step ends, the common mode's return after
a kick, each output's mean within the stage's range and the offset.

**sky130A.** The starting sizes, the Miller OTA's PMOS unit of 8 um and half of
the tail set by M16, latched at fs (slow PMOS), -40 C and 0.9 of the supply,
with the outputs at the supply and 194 uA from it: the tail had 0.13 to 0.2 V,
and M5 and M16 together couldn't give the loads' current. The first sweep, of
what gives the tail room, ran under the spec's first form, before its tests of
where a step ends, of each output's range and of a kick of the common mode, so
its figures hold for that form alone, its common mode's spread among them:

| Variant | DC gain | Unity-gain frequency | Phase margin | Gain at the ends | Settling | Common mode, 3 sigma |
| -- | -- | -- | -- | -- | -- | -- |
| Starting sizes | 5.2 dB!5 | 2.1 MHz!5 | 61.7 deg | 43.5 dB!5 | 60.9 ns!3 | 30.6 mV |
| PMOS unit 16 um | 57.6 dB | 71.1 MHz | 62.0 deg | 56.7 dB | 40.2 ns | 30.6 mV |
| Input pair 96 um | 24.7 dB!5 | 19.4 MHz!5 | 44.9 deg!30 | 43.7 dB!5 | 51.6 ns!1 | 30.4 mV |
| Two thirds of the tail M16's | 37.5 dB!5 | 49.0 MHz!4 | 61.7 deg | 39.3 dB!5 | 51.3 ns!1 | 22.8 mV |
| PMOS unit 16 um, input pair 96 um | 57.7 dB | 89.0 MHz | 45.2 deg!31 | 56.8 dB | 37.3 ns | 30.3 mV |
| PMOS unit 16 um, two thirds M16's | 57.6 dB | 71.2 MHz | 62.0 deg | 56.8 dB | 40.3 ns | 22.6 mV |

It took the 16 um unit with two thirds of the tail M16's, whose common mode
spread least. The spec's present tests then asked for more. The gain that bounds
where a step ends, 60.2 dB, at sf (slow NMOS) and 125 C, took the driver to 72
um at 1 um and the bias unit to 32 um at 1 um, with the compensation that hand
simulations found for them: three units of CC, 16.4 by 10.5 um, shorter than the
Miller OTA's for the unity-gain frequency at ss and 125 C, and initially three
strips of RZ, 2.5 um long, as the wider driver's transconductance takes a
smaller resistor for its zero (later updated to four parallel strips of 2.7 um,
`rz_multiplier = 4` and `rz_length = 2.7 um`, about 0.93 kohm at tt, keeping
pre-layout passing on both PDKs — worst sky130A pre-layout phase margin 61.51
deg idle / 61.45 deg swing against 60 deg — while balancing the two worst
post-layout phase-margin corners, `ff/hl/-40 C` over-damped by high RZ plus
wiring R and `sf/ll/125 C` under-damped by low RZ, across both this layout and
the top-to-bottom layout, whose tied-terminal Miller-path wiring resistance
(`M1` drain through `RZa` and `CCa` to `M6a` drain) was about `290 Ω` lower
(`340.6` vs `630.1 Ω`) in its original frame order; see
[Post-layout diagnosis and fix](#post-layout-diagnosis-and-fix-sky130a)). The
kick then found the CMFB loop short: with M13 and M16 at the bias unit's size, a
sense of 100 kohm and a CMFB pair 32 um wide, the common mode, kicked, took up
to 98.8 ns to settle, against 50, and ended up to 8.3 mV from where it stood,
against 2.3 mV. The CMFB amplifier's own unit, `cmfb_load`, at 16 um at 0.5 um,
a sense of 45 um and a CMFB pair 16 um wide gave the loop 64 to 79 degrees of
phase margin in hand simulations at the corners, by the voltage injection that
reads it high, and the figures below; the spec's test read 39.5 degrees at worst
until the CMFB loop's redesign (see
[The CMFB loop's phase margin](#the-cmfb-loops-phase-margin)).

**What ngspice's error line stopped.** Some sky130A variants gave no result,
and, at the parameter file's sizes, two Monte Carlo sessions of the spec's
earlier test of the common mode's spread stopped, which held sky130A's spec
report back. Each stopped on a line of the same form,
`Error: 1.07508e+104, 3 out of range for pow` or
`Error: 6.81802e+167, 2 out of range for ^`, which the ngspice kernel takes for
an error, as it takes any line that begins as ngspice's errors do, though
ngspice went on and exited 0. The variants: in the first sweep, a PMOS unit of
32 um, alone and with two thirds of the tail M16's; and about the sizes then, RZ
at 3.0 um with CC 12.5 um long, and RZ at 3.6 um and at 6.0 um with
`source_ratio` 11.

The two sessions at the parameter file's sizes, taken apart by hand with the
pinned ngspice, show what the line is. ngspice evaluates the body of SKY130's
`res_high_po` cell, a resistance that is a polynomial in the voltage across it,
`rbody * (1 + |V| vc1 + |V|^2 vc2 + |V|^3 vc3)`, which no clamp bounds, at a
Newton iterate whose voltages have run away:

- At sf (slow NMOS), -40 C, 1.95 V and the full scale's low end, the plain
  Newton solve of seed 6's operating point from the initial guess met a singular
  matrix, and its next iterate put RZb's nodes at about -1.5e112 V, whose
  rounding, 1.1e104 V across RZb, overflowed in the cube. At ss, seed 49, the
  high end, RCb's square overflowed at 6.8e167 V.
- ngspice discards that iterate, and its gmin stepping, which starts again from
  0 V, converges, and states that the analysis completed. The operating point is
  the one that three solves without the line give, within 7e-11 V on every node
  at sf and 7.4e-10 V at ss: gmin stepping alone, source stepping alone, and
  Newton from the neighbouring seed's solution.
- The samples are not marginal: every MOSFET there is saturated, 0.2 V or more
  beyond its V_DSAT, and each sample's common mode stands among its neighbours'.
  Plain Newton fails at 48 of the sf session's 48 points and 38 of the ss
  session's, and gmin stepping converges at each, with the line at these two
  alone.

So the line points to the solver's numerics and the model's unclamped
polynomial, not to the sizes, and the earlier variants' figures are unknown
rather than infeasible, as no sweep reran them. With `rz_multiplier = 3`, none
of the present spec's pre-layout sessions printed the line; raising
`rz_multiplier` to 4 at `rz_length = 2.5 um` triggered the same
discarded-iterate `res_high_po` line
(`Error: 4.90165e+173, 2 out of range for ^`, followed by
`Dynamic gmin stepping completed`) in one pre-layout `output_range` Monte Carlo
session, whereas `rz_length = 2.7 um` passes pre-layout cleanly without it.
Post-layout `sky130A` still meets the line, which ngspice's discarded-iterate
error deferral (`third_party/ngspice/ifeval_discarded_errors.patch`, #372)
discards; without it, `fd_ota_sky130A_postlayout` stops on that line.

At the parameter files' sizes, the spec before layout passes on both PDKs. The
worst over its conditions, against each limit:

| Test, figure | gf180mcuD | sky130A | Limit, gf180mcuD / sky130A |
| -- | -- | -- | -- |
| DC gain | 67.39 dB | 65.78 dB | at least 60.2 dB |
| Unity-gain frequency | 77.0 MHz | 71.8 MHz | at least 66.2 MHz |
| Phase margin | 69.56 deg | 69.84 deg | at least 60 deg |
| Gain at the full scale's ends | 67.26 dB | 65.15 dB | at least 60.2 dB |
| Phase margin there | 69.49 deg | 69.74 deg | at least 60 deg |
| Slew rate | 159 V/us | 78.7 V/us | at least 45.4 / 29.3 V/us |
| Settling | 23.7 ns | 28.9 ns | at most 50 ns |
| Where a step ends, from the full scale's end | 0.99 mV | 0.73 mV | at most 1.45 / 0.95 mV |
| Common mode's settling after a kick | 20.4 ns | 12.9 ns | at most 50 ns |
| Where it ends, from where it stood | under 1 uV | under 1 uV | at most 1.77 / 1.14 mV |
| CMFB loop's phase margin | 74.13 deg | 68.93 deg | at least 60 deg |
| Each output's mean, room within the range less the allocation | 248.5 mV | 15.5 mV | at least 0 |
| Each output, 3 sigma | 60.7 mV | 23.7 mV | at most 75.5 / 33.6 mV |
| Offset, 3 sigma | 10.9 mV | 8.26 mV | at most 16.5 / 10.8 mV |
| Offset, mean | 1.11 mV | 0.72 mV | at most 1.65 / 1.08 mV |
| Supply current | 760 uA | 598 uA | at most 792 / 616 uA |

Monte Carlo figures are the 95 % bounds of 50 samples' statistics. Each output's
room is the nearer limit's, at the condition nearest it: on sky130A the top, at
ss (slow NMOS and PMOS), -40 C and 0.9 of the supply, with the outputs'
difference at a full scale's end. Each output's allocation is what the block
took, with a quarter more (see [Spec](#spec)). The supply current's limits are
the currents that the designs were for when they were set, 720 and 560 uA, with
10 % more: the bias current times two, M8's and M9's, and the units of the
loads, the second stages' sources and the CMFB tail. sky130A's design is now for
600 uA, its CMFB tail doubled, within the 616 uA set from 560. sky130A's figures
are its spec report's, as no sweep about its last sizes was needed.

The sweeps were BUILD files in a package of the checkout's own, git-ignored
`scratch/sweeps/fd_ota`; gf180mcuD's last:

```python
load("//ledare/sweep:sweep.bzl", "grid", "ledare_sweep")

ledare_sweep(
    name = "gf180mcuD",
    block = "//blocks/fd_ota",
    layout = False,
    pdk = "gf180mcuD",
    variants = grid(
        source_ratio = [10, 12, 14],
        cc_width = [{"um": 6.4}, {"um": 7.2}, {"um": 8.0}],
    ),
)
```

```sh
bazel build --keep_going --build_event_json_file=/tmp/fd_ota.json \
  //scratch/sweeps/fd_ota:gf180mcuD
bazel run //scratch/sweeps/fd_ota:gf180mcuD_table -- --events=/tmp/fd_ota.json \
  --table=/tmp/fd_ota_gf180mcuD.txt
```

A grid's variants are relative to the parameter files at the time, so rerun
after a change of them they sweep about the new sizes.

## The CMFB loop's phase margin

The spec's `common_mode_loop_gain` reads the CMFB loop's phase margin, broken at
M11's gate, at all 225 conditions before layout and after it, and holds it to
the stage's 60 degrees, `min_phase_margin`, as `frequency_response` holds the
differential loop's. The worst of them when the loop was redesigned, beside the
first design's, which a guard of 38 and 30 degrees held until then; the
after-layout tables under [Layout](#layout) give the current figures, which the
frames' later compaction moved by under a degree, and
[Rendering the tables](../../docs/writing_a_block.md#rendering-the-tables)
renders them:

|  | gf180mcuD | sky130A | The first design, gf180mcuD / sky130A |
| -- | -- | -- | -- |
| Before layout, either layout | 74.1 deg (ss, ll, 125 °C, 3.63 V) | 68.9 deg (fs, ll, 125 °C, 1.95 V) | 57.0 / 39.5 deg |
| `fd_ota` after layout | 64.1 deg (sf, ll, 125 °C, 3.63 V) | 65.7 deg (fs, ll, 125 °C, 1.95 V) | 43.4 / 33.3 deg |
| `fd_ota_top_to_bottom` after layout | 64.8 deg (ss, ll, 125 °C, 3.63 V) | 63.2 deg (fs, ll, 125 °C, 1.95 V) | 39.8 / 31.4 deg |

**What set the margin.** The loop's dominant pole is the Miller capacitors', as
the differential loop's is, and it crosses over at 25 to 60 MHz, where poles of
its own take the phase: the second stages' pole, which the differential loop has
too, and three of the CMFB loop's own. Each was measured at the first design's
worst conditions by idealizing it in the spec's compiled decks, run by hand with
the pinned ngspice and the spec's reading of the break, which reproduces the
spec's figures exactly:

- **The sense's pole,** RCa and RCb, 25 kohm in parallel on sky130A, with M11's
  gate, 16 um at 1 um, and the wiring on `cm`. An ideal sense, `cm` the outputs'
  mean, lifted sky130A's worst from 39.5 to 59.2 deg before layout and
  gf180mcuD's from 57.0 to 62.1. After layout the wiring on `cm`, 25 to 31 fF,
  about as much as M11's gate, took gf180mcuD's lag from 6 to 22 deg at its
  worst condition, ff, -40 °C and 3.63 V, where the crossover stood at 58 MHz.
- **M13's diode node,** which carries M13's gate and M16's four units. M16 as an
  ideal copy of M13's current, without its gates, lifted gf180mcuD's worst
  before layout from 57.0 to 67.8 deg and sky130A's from 39.5 to 45.8, and, once
  the sense no longer set it, sky130A's by 13 deg. The wiring on `cmfb`, 37 to
  103 fF, adds to it after layout.
- **The tail's node and M11's gate,** whose admittance the break reads, take a
  few degrees more each.

**The redesign.** Each change takes on one of those poles, or pays for one that
does:

- **Sense capacitors.** A MIM capacitor across each sense resistor, CSa and CSb,
  about 150 fF on sky130A and 55 fF on gf180mcuD, holds the divider at the
  crossover against M11's gate and the wiring. Each loads its output for the
  differential signal, as `cm` stands still for it, which costs the differential
  loop a degree or two.
- **A shorter CMFB pair,** 0.5 um on sky130A and 0.56 um, MP.9's twice the
  least, on gf180mcuD: half the gate on `cm`, and more of the pair's
  transconductance per unit of its current, which narrows the spread that M16
  against M13 gives (below).
- **A faster pole at M13's node.** On sky130A the CMFB amplifier's tail doubles
  to four units, 80 uA, and its PMOS unit to 32 um at 0.5 um, so that M13
  carries 40 uA at the same density. M16's 80 uA is two of the wider units
  rather than four, its sixteen fingers kept, while M13 grows from four fingers
  to eight: the node carries 24 fingers' gate where it carried 20, but M13's
  diode conductance doubles with its current and width, so the node's pole rises
  by about two thirds. It costs 40 uA of supply, 598 of the 616 uA. On gf180mcuD
  M16 halves to two units, 40 uA, and M5 takes six, 120 uA: the loop's
  transconductance halves, so the loop crosses over at about 25 MHz rather than
  36, with two units' gates fewer on M13's node.
- **Shorter drivers,** 0.6 um on sky130A and 0.4 um on gf180mcuD. The driver's
  gate is most of the first stage's outputs' capacitance, which sets the second
  pole of both loops: the differential loop's worst before layout rises from
  61.5 to 69.8 deg on sky130A and from 66.2 to 69.5 deg on gf180mcuD, the sense
  capacitors' load included, and the gain doesn't fall.
- **gf180mcuD's sense at 35 um,** from 50, which costs 1.5 dB of the gain that
  it has to spare and holds the compensation's frame within its height with the
  sense capacitors (see [Layout](#layout)); now three strips of 11.56 um in
  series (see [The sense resistors' strips](#the-sense-resistors-strips)).

**The spread and the window.** Each output's spread at the full scale's ends is
mostly the mirrors' current mismatch, the loads against M10, M5 against M8 and
M16 against M13, which the loop takes up over its transconductance, and the CMFB
pair's offset. M16 against M13 gives twice its current error over the pair's
transconductance, whatever `control_ratio`. Each group's mismatch alone, in the
first design, at its worst condition before layout:

| Mismatch of | sky130A | gf180mcuD |
| -- | -- | -- |
| M13 and M16 | 19.0 mV | 22.8 mV |
| M3, M4 and M10 | 11.4 mV | 20.6 mV |
| M14 and M15 | 8.6 mV | 9.3 mV |
| M11 and M12 | 7.3 mV | 10.9 mV |
| M1 and M2 | 7.2 mV | 7.9 mV |
| RCa and RCb | 6.8 mV | 5.9 mV |
| M5, M8 and M9 | 5.5 mV | 18.5 mV |

On sky130A the window has little room. In the first design, at ss, -40 °C and
0.9 of the supply, M16, 0.26 V across it, gave 3.56 times M13's current rather
than four, so the loop held `cm` 29 mV above `vcm`, and the spread and that
error shared 81 mV; the redesign's ratio is two, nominally. So the loop's
transconductance stays, and the larger M13 and M16, the doubled CMFB current and
the shorter pair narrow the spread from 25.5 to 23.7 mV, with 15.5 mV of room
for the mean. On gf180mcuD the window has room to spare: halving the loop's
transconductance doubles the loads' and M5's share, 50.3 and 52.1 mV alone, to
60.4 mV in all, against the 48.3 mV that `max_output_3sigma` allowed; 60.7 mV at
the parameter files' final sizes. It was set again to 75.5 mV, 60.4 mV with a
quarter more, as its definition asks: each output's end of the swing stands
0.125 of the supply from the range's end, 371 mV at 0.9 of it, and the mean
takes at most 48 mV of it.

**After layout.** Both layouts keep their frames' order. In each, the sense
capacitors stand beside the sense resistors, by `cm`, and the redesign's rows
take the rows' old widths (see [Layout](#layout)). On gf180mcuD the bias rows
take two dummies a side: without them the diffusion-length stress that
gf180mcuD's estimate applies after layout took M5 18 % below its 120 uA against
M8, whose row of four fingers had none, and the loads 15 % above their 160 uA
against M10. The halved loop couldn't take that up: M16 left saturation, and the
output range's samples latched. Two dummies put M8's mean inverse diffusion
length, 0.45 per um, nearest M5's 0.47; three gave 0.36. M16 moves beside the
CMFB loads, where `cmfb` runs short and the tail travels instead, in a layout
whose worst after layout stands below 62 deg. gf180mcuD's top-to-bottom layout
read 60.5 deg with M16 in the input frame, and 64.6 deg with it in the
compensation frame, a unit above the Miller capacitors and one below, both with
three dummies a side of M8 and M9; 64.8 deg with the two that it has. sky130A's
top-to-bottom layout, at 63.2 deg, keeps M16 in the input frame. After layout
each output's spread is at most 24.4 and 24.2 mV on sky130A's left-to-right and
top-to-bottom layouts, and 54.6 and 62.7 mV on gf180mcuD's; sky130A's mean keeps
9.1 and 10.5 mV of room, gf180mcuD's 269 and 278 mV.

gf180mcuD's top-to-bottom layout keeps a shift of the bias that the dummies
don't remove. At typical, 27 °C and 3.3 V, with the outputs where they idle, M5
and M16 carry 130.8 and 34.3 uA there, against 119.0 and 47.1 uA left to right
and 119.6 and 49.1 uA before layout. Its M5 rows, six fingers each without
dummies, have a mean inverse diffusion length of about 0.73 per um, where M8's
has 0.45 and the left-to-right layout's twelve-finger M5 row 0.47. Without the
stress M5 reads 119.3 uA. M16's smaller share leaves the CMFB pair less current,
M13 17.3 uA against 20.9 uA left to right, and the spread grows with it: in a
Monte Carlo of Ledare's own samples on the extracted decks, the worst 3 sigma
reads 63.1 mV with the stress and 57.9 mV without it, where the left-to-right
layout reads 55.0 and 58.8 mV. The stress moves the two layouts' spreads apart,
to the spec's 62.7 and 54.6 mV, which the dummies on M8 M9, chosen for the
left-to-right layout's M5, don't close. One dummy a side on the top-to-bottom M5
rows would bring them to about 0.49 per um at no width, but the input pair's
couplings to `xa` and `xb` then fail the symmetry test (see [Layout](#layout)).

**The levers that weren't taken:**

- **The loop's transconductance alone.** Lowering it raises the margin and the
  spread together: on sky130A every sizing above 60 degrees that a sweep found
  took the spread past 33.6 mV, and the mean's systematic error grows with it.
- **Sense capacitors alone,** in the first design: 50 fF left the CMFB loop at
  43.0 to 49.5 deg after layout, and the differential loop, at 60.2 deg, had no
  more load to give them.
- **A smaller sense resistance on sky130A:** half of it costs about 3.5 dB of DC
  gain, nearly all that sky130A has above its 60.2 dB.
- **Sensing by a differential-difference pair,** each output on a pair of its
  own: no sense pole, but on sky130A the pairs' tail has no room below `vcm`,
  0.97 V at 1.62 V, for a pair linear over the outputs' swing.
- **M12's drain into the tail directly,** no mirror at all: M11's and M12's
  drains then stand about 1 V apart, and their channel-length modulation, at 1
  um, offsets the common mode by tens of mV.
- **A lag network in the CMFB amplifier,** gain at DC for the spread and less at
  the crossover: its doublet settles too slowly for the kick, which asks the
  common mode within under 1 % of its step in 50 ns.
- **M16 in a frame of its own** beside the CMFB loads, in gf180mcuD's
  top-to-bottom layout: about 15 um more width, where the compensation frame had
  the height. Nor in the CMFB loads' frame, whose mirror pairs `cmfb` with
  `cmr`, while M16's gates are all on `cmfb`.
- **Shorter M13, M14 and M16,** 0.35 um, with 50 fF more sense capacitance,
  instead of the move: 63.8 deg on gf180mcuD's top-to-bottom layout, but a
  resize of both layouts for one.
- **For gf180mcuD's spread within 48.3 mV,** a 16 um CMFB pair with 2 um NMOS
  units: 41.0 mV, but 65.5 deg before layout, too little for the top-to-bottom
  layout after it, and a wider input frame. sky130A's own way, the CMFB tail
  doubled, wasn't evaluated on gf180mcuD: it would cost about 40 uA, over the
  792 uA budget.

## Matching

The circuit is symmetric about its axis: the halves are symmetric pairs, the
input pair, the loads, the second stages' drivers and sources, the nulling
resistors, the Miller capacitors and the sense, its resistors and its
capacitors, each of which `symmetric` declares, and the tail, the bias and the
CMFB amplifier are their own mirror images. The CMFB amplifier's pair and its
loads are no symmetry of the circuit, as M11 is on `cm` and M12 on `vcm`, so
they are mirrored pairs, which a layout mirrors about the CMFB amplifier's own
axis. `parasitic_symmetry()` asks that the wiring's capacitances and resistances
match their mirror images.

The matched groups, each at the level that its part of an error asks:

- The input pair and the loads, precise: each sets the offset, the loads as two
  fixed currents whose difference over the pair's transconductance is an
  input-referred offset.
- The CMFB pair, moderate: its offset is the outputs' common mode's error.
- The Miller capacitors, moderate: their difference turns a differential step
  into a common-mode one and splits the halves' poles.
- The CMFB loads, the second stages' drivers, the nulling resistors and the
  sense's resistors and capacitors, minimal: their mismatch reaches what the
  spec measures divided by a gain or as a part of a difference. The drivers' 0.4
  um on gf180mcuD stands below the 0.56 um that MP.9 asks of a matched pair at
  the moderate level, which minimal doesn't ask.
- The bias mirrors, minimal: M8 and M9, which feed the NMOS bias; and the copies
  of the bias current, PMOS and NMOS, and M16 of M13, drawn of their units, one
  direction and their contacts alike, without `proximity`, and the PMOS without
  `same_well`, as each stands in the stage that it feeds: their errors are the
  CMFB loop's to take up, or set a current that no figure needs to a percent.

## The summing nodes' excursion

The spec's `slewing` activity, which the electromigration, hot-carrier and
voltage checks read, steps the stage as its use steps it at most: each phase
from the reset, the outputs' difference from idle to the full scale's end, and
back a phase later, each edge a hundredth of a phase, as the `slewing` test's
steps. The step back stands for the reset, which the stage's switches make: it
slews the outputs across the same half of the full scale and kicks the other
summing node as far as a phase from the reset to the other end does, as the
circuit is its own mirror image.

It stepped the whole full scale every phase before, up and down in turn, so that
its currents would bound the use's. That is a reversal that the reset rules out
(see [Spec](#spec)), and it kicked the summing nodes twice as far: a step of a
sampling capacitor's plate divides onto its summing node through the feedback
capacitor and the input pair's gate before the loop answers. On sky130A it took
`inp` and `inn` to 0.217 V below `vss`, which put the input pair's gate 2.166 V
from its n-well on `vdd`, 1.11 of Ledare's rough estimate of a gate-to-body
figure for sky130A, 1.95 V, SKY130's V_GS figure held to the body
(`pdks/sky130A/sky130A_estimates.txtpb`).

A phase from the reset still passes the estimate, at the lifetime's highest
supply alone. The worst of the activity's conditions at each supply, 90 °C,
every MOSFET and passive corner, from hand simulations of the decks that Ledare
compiles for the activity, with the plates' source rewritten, and the voltage
check's own figures for the activity as it stands:

| Step, plate edge | 1.62 V | 1.8 V | 1.949 V |
| -- | -- | -- | -- |
| The full scale, reversed, 0.5 ns (the activity before) | 1.798 V | 1.999 V | 2.166 V |
| From the reset, 0.5 ns (the activity now) | 1.665 V | 1.851 V | 2.005 V |
| From the reset, 2 ns | 1.650 V | 1.835 V | 1.988 V |
| From the reset, 5 ns | 1.622 V | 1.803 V | 1.954 V |
| From the reset, 6 ns | 1.614 V | 1.794 V | 1.944 V |

Each figure is M1's or M2's V_GB, its gate from `vdd`, at its worst. From the
reset with a 0.5 ns edge, every one of the 25 corners passes the estimate at
1.949 V. The summing node reaches 0.056 V below `vss` (sf, passives hh), and
stays past the estimate for up to 3.09 ns of each 100 ns period (sf, passives
lh). The input pair's |V_GS| stays at most 1.29 V, against SKY130's 1.95 V. A
single phase from the reset to either end gives the same figure as the activity,
2.005 V, so the step back overstates nothing.

The excursion is the stage's, not the bench's. Where the stage idles, the inputs
stand at 0.05 of the supply (see [Design](#design)), so at 1.949 V the pair's
gates are 1.852 V from `vdd`, and a kick of more than 97 mV below their level
passes 1.95 V. A plate step from the reset kicks them by about 150 mV. Only a
slower plate transition lets the loop take it up as it comes. A 6 ns edge keeps
every condition within, and costs the settling of a phase from the reset 2.7 ns
at 90 °C in the same simulations, 30.9 ns against 28.2, of the 50 ns that the
spec allows.

`fd_ota_exceptions.txtpb` lists it, 1.03 of the estimate, accepted to 1.04 with
the check's tolerances, for the block's design to settle. The ways weighed:

- **A figure of the block's own for the core PMOS's V_GB**, as the
  [Miller OTA](../miller_ota/README.md#the-inputs-excursion-and-v_gb-on-sky130a)
  gives its own 2.45 V, for an excursion of the same cause, 1.24 of the
  estimate: SkyWater's ranges give V_GB no figure of their own, and the channel
  conducts while the gate stands below `vss`. It changes no design.
- **A stated plate transition of at least 6 ns**, which the stage's switches
  would make. `SwitchedCapacitorStep`'s edge is a fixed hundredth of the
  settling time, so the spec's steps couldn't take it without a change to the
  type, and their settling would stand 3 ns optimistic.
- **A clamp** can't hold a summing node within 0.6 mV of `vss`: a rail diode at
  that bias carries negligible current, far too little to stop the kick.
- **The inputs' level raised**, to about 0.08 of the supply, would take the
  tail's room at fs, -40 °C and 0.9 of the supply, which set it at 0.05.
- **The pair's bodies on its tail**, as the folded cascode's, would make V_GB
  V_SG. The Miller OTA tried it and lost gain at its range's low end.

To regenerate the figures, take the activity's decks from
`bazel-bin/blocks/fd_ota/fd_ota_sky130A_electromigration_simulations/`
(`ordinary_requests_0`, the requests with a `PULSE` source), include each
corner's section of `sky130.lib.spice` in place of Ledare's copy, give `VVSTEP`
and `VVSHIFT` the step and the outputs' level to compare, run the transient with
the pinned ngspice, and read the least of `v(inp)` and `v(inn)` against `v(vdd)`
over the last period.

## Layout

The left-to-right layout (`fd_ota.stk`) draws five frames side by side aligned
at their top edges (`align = "top"`), with **one subcell per frame**:

- **`bias` (`bias_cell`)**: bias mirrors `M8`, `M9` and `M10`. Holds no pair and
  states no symmetry, so its strip keeps the generator's own fill. On sky130A,
  `M10` draws `dummies = 1` so its diffusion length (`SA`/`SB`) matches the
  row-dummy environment of the `M3`/`M4` load quad. On gf180mcuD `M8 M9` draws
  `dummies = 2` and `M10` `dummies = 2`, the PMOS dummies' gates on `vdd` and
  `M10`'s on `vss` (`substrate_b`): without them the diffusion-length stress
  that gf180mcuD's estimate applies after layout took `M5` 18 % below its 120 uA
  against `M8`, and the loads 15 % above their 160 uA against `M10`, more than
  the CMFB loop's halved transconductance takes up (see
  [The CMFB loop's phase margin](#the-cmfb-loops-phase-margin)).
- **`input` (`input_stage`)**: split tail `M5 | M5` and two stacked rows of
  `M16 | M16` (8 fingers per row on sky130A, matching each row of `M13 | M14`
  for LOD `SA`/`SB`, and 2 per row on gf180mcuD; `tail16_1` and `tail16_2`
  straddling `mid_tail16`, gates tied by `cmfb_p`), cross-coupled input quad
  `M1+M2` (`dummies = 1`), and cross-coupled load quad `M3+M4` (`dummies = 1`),
  all mirrored left to right about the frame's own axis (`|`). On sky130A,
  `load.fingers` is 4 (`2 µm` each) so each load's 12 fingers fall 6 to a place
  in `load1`/`load2`, leaving an even finger count per place with `vss` on both
  ends so row dummies reach every finger.
- **`output` (`output_stage`)**: four rows of PMOS sources `M7a | M7b` and two
  rows of NMOS drivers `M6a | M6b` about the frame's own axis.
- **`compensation` (`compensation_stage`)**: Miller capacitors as upright MIM
  units mirrored about the frame's axis (on gf180mcuD two `10 × 15.1 µm` units a
  side, two by two, in two rows of `capacitor_units("CCa | CCb", ...)` whose
  legs face one track of the outputs between them; on sky130A
  `CCa CCa CCa | CCb CCb CCb` turned a quarter, `10.5 µm` wide and `16.4 µm`
  tall; `exclude_fill` on gf180mcuD, merged with the sense capacitors', for
  DE.4), nulling resistors `RZa | RZb`, the sense capacitors as a mirrored row
  of MIM units (`capacitor_units("CSa | CSb", ...)`), and the sense resistors,
  three strips a side: on gf180mcuD one upright row,
  `RCa1 RCa2 RCa3 | RCb3 RCb2 RCb1`, joined at alternate ends; on sky130A three
  rows lying across, `RCa3 | RCb3` over `RCa2 | RCb2` over `RCa1 | RCb1`, joined
  at alternate ends between the rows (see
  [The sense resistors' strips](#the-sense-resistors-strips)). The sense
  capacitors' bottom plates, on `cm`, join on a track of their own on
  `above_plate` that the `cm` column takes to the sense resistors and to `cm`'s
  pin, and their top plates strap to the outputs as the Miller capacitors' do. A
  top `vss` track on `above_plate` (`m5` on gf180mcuD, `m4` on sky130A) shields
  the MIM top plates (`na`/`nb`) from the parent's output bus.
- **`cmfb` (`cmfb_stage`)**: diode loads `M13 | M14`, common-centroid pair
  `M11+M12` (`dummies = 1`), and tail `M15 | M15` about the frame's own axis. On
  sky130A, where the CMFB loop's redesign doubled both, `M13 | M14` stand in two
  rows of 4 + 4 fingers facing one gate track and `M15 | M15` in two rows of 8
  facing the `nbias` gate track, so that the frame keeps its width.

Each of the four symmetric frames mirrors its fill strip left to right about its
own vertical axis (`Cell.strips`). Each subcell exports its self-symmetric
supplies and biases on its axis (or as symmetric rail pins) and its differential
nets at matched offsets straddling its axis; the parent routes only the
inter-frame nets in shielded upper (`vdd`) and lower (`vss`) channels with
symmetric `vdd` side shields flanking `input_c`.

The gaps keep each mirrored frame's pairs from its neighbours, which aren't its
mirror images: a frame's left edge faces one neighbour and its right edge
another, so what couples across a gap reaches one member of a pair alone. Each
gap is as narrow as keeps every comparison of the symmetry test at or below 0.9
of its tolerance, tried one at a time and then together:

| Gap | gf180mcuD | sky130A | What a narrower gap does |
| -- | -- | -- | -- |
| `bias` to `input` | `3 µm` | `3 µm` | The narrowest tried. |
| `input` to `output` | `5.5 µm` | `4.5 µm` | gf180mcuD: the input frame's `tail` couples to `outp` alone, 0.92 of the tolerance at `5.25 µm` and 1.12 at `4.5 µm`. sky130A: the input frame's `xb` couples to `outp` more than `xa` to `outn`, 0.96 at `3.75 µm` and at `3 µm`. |
| `output` to `compensation` | `5 µm` | `4.5 µm` | The output frame's `vdd` couples to `na` more than to `nb`. gf180mcuD, with the Miller units two by two: 1.90 at `3 µm` and 1.46 at `4 µm`, `nb` none. sky130A: 1.32 at `3 µm` with the one sense strip, 1.03 at `3.5 µm` with the three rows. |
| `compensation` to `cmfb` | `3 µm` | `3 µm` | The narrowest tried. |

The worst comparison is 0.85 of its tolerance on gf180mcuD and 0.67 on sky130A.

For physical sign-off on both PDKs:

- **Electromigration and redundant cuts (gf180mcuD):** supply tracks on `m2` are
  `1600 nm` wide (`600 nm` on sky130A), `vdd_pin`/`vss_pin` are `1600 nm` left
  of `bias_c`, `output_stage` widens `top_o`/`ground_o`/`vdd_p`/`vss_p` to
  `1200 nm` and `outp_o`/`outn_o` to `600 nm`, `vdd_o_c`/`vss_o_c` strap into
  the parallel shield tracks (`t_sh_o1`, `t_sh_x1`, `t_sh_x2`), and
  `vdd_l`/`vdd_r` at `t_vdd_top` use `cuts = "two_y"` for DMF.5.
- **Tap contact area (LU.7) and butted taps (LU.8, gf180mcuD):** `top_b`,
  `top_o`, and `well_o` use `contact_rows = 2`. Every transistor row whose outer
  ends have source on body (`M8+M9`, `M10`, `M5`, `M16`, `M3+M4`, `M7a+M7b`,
  `M6a+M6b`, `M13+M14`, `M15`) uses `butted = gf180`, with separating bulk tap
  rails (`well_b`/`substrate_b`, `mid_tail`, `mid_src12`/`mid_src34`, `mid_drv`,
  `well_c`) between neighbouring butted rows.

Measured bounding boxes (`fd_ota_layout_golden.txtpb`):

- `sky130A`: `205.495 × 48.795 µm = 10,027.1 µm²` (`max_area` limit
  `12,534 µm²`), from `10,653.8 µm²` with one `45 µm` sense strip a side, which
  set the compensation frame's width: in three rows of `14.63 µm` strips the
  Miller units set it, and the block is `26.3 µm` narrower with the gap `1 µm`
  wider; the rows add `2.8 µm` of height. Before that, `11,806.9 µm²` before the
  frames were drawn closer.
- `gf180mcuD`: `114.165 × 88.345 µm = 10,085.9 µm²` (`max_area` limit
  `12,607 µm²`), from `12,133.7 µm²` with one `35 µm` sense strip a side, whose
  height kept the Miller units in one row of four: the six `11.56 µm` strips
  stand in one row, and the units two by two above them, within the height that
  the input frame sets, and the block is `22.8 µm` narrower with the gap `2 µm`
  wider. Before that, `14,971.4 µm²` before the frames were drawn closer.

DRC (0 rule violations on both PDKs), LVS, matching, symmetry (0 parasitic
mismatches on both PDKs, zero fill-caused exceptions), and sign-off pass on both
PDKs. After layout, all 32 spec expectations pass on both PDKs (`gf180mcuD` over
the full 225-condition grid; `sky130A` over all 225 AC / 45 DC-MC conditions and
a 25-condition `after_layout` subset on `slewing` and `common_mode_loop`, with
ngspice's discarded-iterate error deferral, #372, without which
`fd_ota_sky130A_postlayout` stops on the discarded-iterate `res_high_po` line):

| Post-layout figure (worst) | gf180mcuD (225/225) | sky130A (25/225 trans.) | Limit, gf180mcuD / sky130A |
| -- | -- | -- | -- |
| Area | 10,085.9 µm² | 10,027.1 µm² | at most 12,607 / 12,534 µm² |
| DC gain | 67.09 dB | 65.62 dB | at least 60.21 dB |
| Unity-gain frequency | 72.28 MHz | 68.85 MHz | at least 66.19 MHz |
| Phase margin | 67.65 deg | 69.00 deg | at least 60 deg |
| Gain at the full scale's ends | 66.96 dB | 65.01 dB | at least 60.21 dB |
| Phase margin there | 67.59 deg | 68.89 deg | at least 60 deg |
| Slew rate | 150.5 V/us | 74.1 V/us | at least 45.4 / 29.3 V/us |
| Settling | 26.17 ns | 32.22 ns | at most 50 ns |
| Where a step ends, from the full scale's end | 1.09 mV | 0.77 mV | at most 1.45 / 0.95 mV |
| Common mode's settling after a kick | 19.97 ns | 15.12 ns | at most 50 ns |
| Common mode's return from idle | under 1 uV | under 1 uV | at most 1.77 / 1.14 mV |
| CMFB loop's phase margin | 65.51 deg | 65.21 deg | at least 60 deg |
| Each output's mean, room within range less 3 sigma | 269.3 mV | 9.1 mV | at least 0 |
| Each output, 3 sigma (95 % bound) | 54.63 mV | 24.39 mV | at most 75.5 / 33.6 mV |
| Offset, 3 sigma (95 % bound) | 11.23 mV | 8.26 mV | at most 16.5 / 10.8 mV |
| Offset, mean (95 % bound) | 1.16 mV | 0.71 mV | at most 1.65 / 1.08 mV |
| Systematic offset | 0.157 uV | 0.059 uV | at most 1.49 / 0.97 mV |
| Supply current | 747.1 uA | 551.3 uA | at most 792 / 616 uA |

sky130A's supply current falls after layout, nearly all of it in the second
stages' sources M7a and M7b, which copy M8 nine times over. Each branch at one
corner for the three, ff, 125 °C and 1.95 V, where the supply current is worst
before layout and top to bottom (left to right it is worst at fs, 125 °C and
1.95 V), with the outputs where they idle, read from the spec's decks by hand
with the pinned ngspice:

| Branch | Before layout | `fd_ota` | `fd_ota_top_to_bottom` |
| -- | -- | -- | -- |
| M7a, M7b, each | 179.1 uA | 158.0 uA | 162.3 uA |
| M16 | 80.9 uA | 80.9 uA | 81.4 uA |
| M5 | 39.9 uA | 39.3 uA | 39.3 uA |
| M13, M14 | 40.8, 38.1 uA | 39.9, 34.6 uA | 40.2, 35.6 uA |
| M8, M9 | 20.0, 20.2 uA | 20.0, 20.2 uA | 20.0, 20.2 uA |
| Supply | 598.0 uA | 551.0 uA | 561.4 uA |

M7's copy of M8 is short alike on both halves, a systematic error of the ratio
from the diffusion-length stress and the extracted wiring's resistance. Without
the stress M7 reads 170.4 and 175.2 uA, with the wiring's resistance a
thousandth of itself 165.6 uA in both layouts, and with both 179.1 uA, as before
layout: the stress costs each M7 about 13.5 uA in either layout, and the wiring
8.7 uA left to right and 3.9 uA top to bottom. The CMFB loop's redesign left
M7's and M8's rows as they were, and the layouts before it lost the same: M7
read 179.1 uA before layout and 158.1 and 162.3 uA after it, the supply 559.0,
514.5 and 524.0 uA. Matching M8's diffusion length to M7's, a mean inverse of
0.22 per um where M8's row of sixteen fingers has 0.42, would take a row of
about 46 um, so the bias frame keeps its row. The slew rate and the second pole
that M7's current sets stay within their limits after layout (above).

Splitting `M16` into two rows matching `M13 | M14` (4 fingers per row on
`gf180mcuD`, 8 per row on `sky130A`) also lowered `gf180mcuD`'s post-layout
`outp_at_output_low_3sigma` from `45.72 mV` to `40.51 mV` (raising its margin
from `+5.3 %` to `+16.1 %`) because `gf180mcuD` applies SKY130's estimated LOD
stress coefficients after layout.

### The sense resistors' strips

Each sense resistor is three strips in series, each `sense_length` long:
`14.63 µm` on sky130A, 50.36 kohm a side against the one `45 µm` strip's 50.37,
and `11.56 µm` on gf180mcuD, 36.20 kohm against the `35 µm` strip's 36.19, the
heads of each joint counted. The schematic draws each strip as a resistor of its
own, `RCa1` to `RCa3` and `RCb1` to `RCb3`, with a node between each two (`m1a`,
`m2a`, `m1b`, `m2b`), as a resistor's multiplier draws strips in parallel and no
layout draws one in series. Each pair is symmetric and matched (`minimal`), and
the sense capacitors stand across the whole of each, from the output to `cm`.

Left to right the long strips sized the compensation frame: sky130A's `45 µm`
strips, side by side, set its width, and gf180mcuD's `35 µm` strips, upright,
its height, which kept the Miller units in one row of four. Short strips free
it. On sky130A they lie across in three rows, a strip a side each, joined at
alternate ends, and the Miller units set the width: 5.9 % less area. On
gf180mcuD the six stand upright in one row, joined at their tops and bottoms,
and the units stand two by two above them: 16.9 % less. The symmetry test
compared the resistance on `vss` to each strip's body with its image's until the
user's decision of 2026-12-12 left resistors' bodies out, as it leaves MOSFETs'
bulks, which carry no current but their capacitances'. Those count in the totals
of their nets' capacitances to the substrate, which the test compares where a
net's image is another net: the strips' share on `cm`, which is its own image,
isn't compared. Magic extracts the substrate under a body as a sheet of the
p-well's resistance, and the gf180mcuD row's outer strips read 174.6 against
165.2 ohms from the CMFB's tail, beside them on the right, 2.07 of the
tolerance, unchanged with a tap row above them or with the row at the frame's
top; three rows lying across read 3.08, and the strips stacked as upright pairs
by the axis, larger than the one strip, 4.04 between the bodies of the sense and
the nulling resistors. A `10 µm` gap to the CMFB frame brought it only to 0.96.

Top to bottom the strips save nothing: each layout keeps its frames, and each
side's three strips lie end to end in one row, which the joints' heads make
longer than the one strip: 1.6 % more area on gf180mcuD and 3.0 % on sky130A.
Two narrower arrangements failed:

- **Three rows a side in the resistors frame,** `15,258.2` and `12,393.0 µm²`:
  matching's proximity holds each pair within 20 µm, across the frame's tie, and
  every row between a pair and the tie adds to its distance. The nulling
  resistors stood `28.8 µm` apart and `RCa1`/`RCb1` `20.3 µm` on sky130A, the
  sense capacitors `31.5 µm` and the nulling resistors `21.8 µm` on gf180mcuD.
- **The strips in a frame of their own** beside `resistors`, mirrored about a
  tie of their own: `17,587.1 µm²` on gf180mcuD, 0.9 % more than the one strip,
  as the second frame's columns and gap take what the narrower strips give, and
  `13,200.8 µm²` on sky130A, 0.3 % less, where the symmetry test failed `inn`'s
  capacitance to `vss` against `inp`'s, 1.72 of its tolerance (0.38 with the one
  strip).

### Post-layout diagnosis and fix (sky130A)

The initial left-to-right layout (`M16` as one 16-finger row, `M10` without
dummies, `rz_multiplier = 3`) failed 9 of 31 expectations after layout on
sky130A: `phase_margin` and `phase_margin_at_output_{high,low}` dropped to
`49.65 deg` at `[ff, hl, -40 °C, 1.95 V]` (26 of 225 conditions, all at `-40 °C`
with `hl`/`hh` passives), `out{p,n}_at_output_{high,low}_mean` shifted to
`1.3016 V` against `<= 1.2624 V` (23 of 45 conditions), and `3sigma` rose to
`45.37 mV` against `<= 33.6 mV` (at `-40 °C`, `1.62 V`). Patching individual
extracted parasitic subsets onto the schematic attributed both failures; jointly
stripping all parasitic C, all wiring R, `NRD`/`NRS`, and `SA`/`SB` from the
extracted netlist recovers the schematic exactly (`72.5807 dB`, `211.010 MHz`,
`71.4971 deg` at `[ff, hl, -40 °C, 1.95 V]`, `0.0000 deg` residual; and
`outp = 1.24310 V`, `cm = 1.00025 V` at `[fs, -40 °C, 1.62 V, output_high]`,
`0.00 mV` residual):

**1. Phase margin (`71.50° → 49.89°`, `-21.60°` at
`[ff, hl, -40 °C, 1.95 V]`).** `res_high_po`'s TCR is nearly flat
(`1,360 → 1,390 Ω` across `-40..125 °C`), while `hl`/`hh` raises `RZ` from
`929 Ω` (`ll`) / `1,145 Ω` (`tt`) to `1,360 Ω`. Adding `633.1 Ω` of
compensation-path wiring resistance (measured as the sum of tied-terminal
equivalent two-port resistances across the three Miller-loop segments from
`M1`/`M2` drain through `RZa`/`RZb` and `CCa`/`CCb` to `M6a`/`M6b` drain,
symmetric across both halves: `xa`/`xb` `M1`/`M2` drain to `RZa`/`RZb`
`326.9 Ω`, `na`/`nb` `RZa`/`RZb` to `CCa`/`CCb` `72.5 Ω`, and `outp`/`outn`
`CCa`/`CCb` to `M6a`/`M6b` drain `233.7 Ω`; the branch on `xa`/`xb` from
`M6a`/`M6b` gate to `RZa`/`RZb` is `256.4 Ω`, giving `562.6 Ω` from `M6a`/`M6b`
gate to drain) gives `R_eff ≈ 1,993 Ω` (`~5.4× 1/gm6`), pulling the LHP zero
from `-172.4` to `-120.9 MHz` and collapsing the complex non-dominant pair
`f_p2,3` (`|f|`: `320.1 → 225.8 MHz`) onto `-40 °C`'s highest-mobility `UGF`
(`220.9 MHz`). The CMFB loop plays no part (diff-to-CM leakage `< 8e-5`).

| Extracted subset | Effect added to schematic | Effect stripped from extracted |
| -- | -- | -- |
| Compensation wiring R (`M1`/`M2` drain→`RZ`→`CC`→`M6` drain `633.1 Ω`; `M6` gate→drain `562.6 Ω`) | -21.69 deg | +14.23 deg (`xa`/`xb` +9.12, `out` +5.25, `na`/`nb` +2.54) |
| Supply/bias wiring R (`vdd`/`vss`/`bias`) | — | -2.74 deg (helps +2.74 deg) |
| Diffusion-length stress (`SA`/`SB`) | -4.66 deg | +2.90 deg |
| All parasitic C (net: `C(xa/xb)` -4.52 deg, `C(na/nb↔out)` +2.48 deg) | -3.57 deg | +0.61 deg |
| Joint strip (all C + all R + `NRD`/`NRS` + `SA`/`SB`) | — | +21.60 deg (`71.4971 deg`, `0.0000 deg` residual) |
| Coupling-centre placement / `nrd`/`nrs` / `RZ` body C (already in model) | -0.06 / 0 / 0 deg | — |

**2. Output range (`+52.4 mV` mean shift, `3sigma` `25.4 → 36.2 mV` est /
`45.4 mV` 95 % at `[fs, -40 °C, 1.62 V]`).** The shift is 100 % LOD `SA`/`SB`
current-mirror mismatch across unequal row lengths, partly offset by `vdd`/`vss`
IR drop; the `3sigma` growth is 100 % common-mode (`CM 3sigma` `23.6 → 35.0 mV`,
`Diff 3sigma` flat `7.68 → 7.65 mV`) and comes not from `M7a` headroom (an
artificial `+52.4 mV` `vcm` shift added `0 mV` to `3sigma`) but from the
`SA`/`SB` skew pushing the CMFB pair `M11`/`M12` to an `82 % / 18 %` current
split (`30.6 / 6.7 µA`), cutting `M12`'s `gm` by `43 %` (`gm_eff -27 %`).

| Source | Mean shift | 3 sigma shift (est / 95 %) |
| -- | -- | -- |
| `SA`/`SB` on `M16` (16f, +22 mV `V_th` mag.) vs `M13` (8f, +8 mV) | +43.5 mV (+55.0 - 11.5) | — |
| `SA`/`SB` on `M3`/`M4` (24f+4d, -5 mV `V_th`) vs `M10` (4f, +2 mV) | +22.7 mV (+19.6 + 3.1) | — |
| `SA`/`SB` on `M5` vs `M8`/`M9` (cancel) | -1.6 mV (+14.5 - 16.1) | — |
| Total `SA`/`SB` LOD stress | +62.96 mV | +11.9 / +14.3 mV |
| `vdd`/`vss` wiring IR drop | -10.58 mV | -4.3 mV est |
| `cm`/`outp`/`outn` sense R; `nrd`/`nrs` | 0.00 mV | 0.00 mV |
| Joint strip (all wiring R + `NRD`/`NRS` + `SA`/`SB`) | -52.38 mV (`1.24310 V`, `0.00 mV` residual) | — |

**Chosen fix (`p6_hybrid`):** split `M16` into two rows matching `M13|M14` (8
fingers per row on `sky130A`, 4 per row on `gf180mcuD`), add `dummies = 1` on
`M10` (`sky130A`) matching `M3`/`M4`, and set `rz_multiplier = 4`,
`rz_length = 2.7 µm` on `sky130A` (`+4.8 %` sky130A area, `0 %` gf180mcuD area,
`-2.2 %` nominal current; all 30 pre-layout expectations pass on both PDKs with
`sky130A` worst pre-layout phase margin `61.51°` idle / `61.45°` swing, and all
31 post-layout expectations pass on both PDKs, with #372's ngspice patch on
`sky130A`). Raising `rz_length` from `2.5` to `2.7 µm` was motivated by the
companion top-to-bottom layout (step 4a): measured by the same tied-terminal
equivalent resistance along `M1` drain → `RZa` → `CCa` → `M6a` drain, the
top-to-bottom layout in its original frame order (`rz_length = 2.5 µm`) had
`340.6 Ω` (`xa` `196.9 Ω`, `na` `45.3 Ω`, `outp` `98.5 Ω`) against `630.1 Ω`
(`xa` `325.3 Ω`, `na` `71.1 Ω`, `outp` `233.7 Ω`) in the left-to-right layout
with `rz_multiplier = 4` — `289.5 Ω` (`~290 Ω`) lower (and `330.5 Ω`, `299.6 Ω`
lower, after step 4a's frame reorder and flush input-stage straps) — leaving
`[sf, ll, 125 °C, 1.95 V]` at `59.49°` idle / `59.42°` swing (`59.97°` swing
after step 4a's frame reorder) at `2.5 µm`. At `2.7 µm`, left-to-right 4b holds
`61.88°` idle / `61.94°` swing at `[ff, hl, -40 °C, 1.95 V]` (and `63.93°` at
`[sf, ll, 125 °C, 1.95 V]`), and step 4a's reordered top-to-bottom layout (with
#372's ngspice patch) passes all 31/31 expectations with worst phase margin
`60.96°` idle / `60.90°` swing (`[sf, ll, 125 °C, 1.95 V]`, `66.84°` at
`[ff, hl, -40 °C, 1.95 V]`).

**Rejected alternatives:**

- `p1` (widen `xa`/`xb`/`outp`/`outn`/`na`/`nb` to `400–600 nm`): fixes phase
  margin (`60.59 deg`), leaves `output_range` failing, costs `+8.0 %` area, and
  adds a `0.04 fF` `vdd`–`xa`/`xb` symmetry mismatch from `t_xa` above `t_xb`.
- `p2` (`rz_multiplier = 4` alone): `0 %` area and fixes phase margin
  (`60.68 deg`), but leaves `output_range` failing.
- `p2_rz_cc` (`rz_length = 1.5 µm`, `cc_length = 11.0 µm`): fixes post-layout
  phase margin (`61.62 deg`), but fails pre-layout `[sf, ll, 125 °C]`
  (`59.12 deg < 60 deg`) and leaves `output_range` failing.
- `p4` (parameter retuning:
  `tail_ratio=3, cmfb_ratio=3, control_ratio=2, cmfb_input=24 µm/6f`, or
  lowering `common_mode_per_supply` to `0.57`): the sizing variant fails both
  pre- and post-layout (`3sigma` `37–120 mV`) due to `SA`/`SB` skew on a 24f
  `M5` and weaker CMFB; shifting `vcm` fixes only the mean (`1.252 V`) while
  `3sigma` stays `42–46 mV` because `M11`/`M12` stays skewed.
- `p5` (pure-layout `p1` + `M16`/`M10` fix): passes AC, MC and transients
  (`<= 39.6 ns`) without changing `RZ`, but costs `+17.3 %` area (`13,214.9 µm²`
  vs `+4.8 %`) and keeps `p1`'s `0.04 fF` `xa`/`xb` symmetry mismatch.

Beyond the existing sky130A `voltages` known violation (see
[The summing nodes' excursion](#the-summing-nodes-excursion)),
`fd_ota_exceptions.txtpb` records:

- `matching`: `CCa+CCb` `interdigitation` and `end_dummies` (both PDKs; single
  mirrored row without interdigitation, and a four-sided dummy capacitor ring
  would raise the compensation frame past the input frame's height on both PDKs
  while blocking the plates' bottom legs). `gf180mcuD`'s `10 × 15.1 µm` units
  meet MP.9 with no `non_minimum_size` decline.
- `source_tap_distance` (gf180mcuD guideline decline): `M1`, `M2`, `M11`, `M12`
  keep their differential gate tracks between each transistor row and its tap
  row so opposite-sign metal does not cross the matched pair's gates; LU.3/LU.4
  tap distance still holds.
- `butted_taps` (gf180mcuD guideline decline): `M10` is a single-finger NMOS
  (`load.fingers = 1`), so `butted = True` butts its source on `vss` at the left
  end while its right end is its drain on `nbias`, which cannot abut a `vss` tap
  (`substrate_b` and `ground_b` tie its substrate).

### Top-to-bottom layout (`fd_ota_top_to_bottom`)

The companion top-to-bottom layout (`fd_ota_top_to_bottom.stk`) shares
`fd_ota.schi`, `parameters/<pdk>.txtpb`, and `:fd_ota_verification`, drawing
eight frames side by side aligned at one shared horizontal axis with
`align_axes(ground_b, input, loads, output, resistors, cmfb, cmfb_loads, compensation)`:

- **`bias`**: bias mirrors `M8`, `M9`, and `M10` (`dummies = 1` on `M10` on
  sky130A to match `M3`/`M4`'s LOD `SA`/`SB`; on gf180mcuD `dummies = 2` on
  `M8 M9` and on `M10`, as in the left-to-right layout) placed directly in the
  parent frame with its `vss` rail `ground_b` on the shared axis; holds no pair
  and states no symmetry, keeping the generator's own fill. On gf180mcuD it
  stands `7.5 µm` from `input` rather than `6 µm`: the input pair's capacitances
  to `vss` and to `xa`/`xb`, which the unmirrored bias frame beside the input
  frame's upper half sways, then come out within the symmetry test's tolerance.
- **`input` (`input_stage`)**: tail `M5` and, on sky130A, `M16`
  (`tail16_u`/`tail16_l`, 8 live fingers per half with `dummies = 1`) flanking
  the 2D cross-coupled input quad `M1 M2` / `M2 M1` (`dummies = 1`) in a
  `mirror_y`-only subcell (no `|`). On gf180mcuD `M16` stands in `compensation`
  (below), and `tail` takes the leftmost pin column that `cmfb` takes on
  sky130A, joined by the quad's tail track. The quad bridge tracks sit directly
  between `well_u`/`well_l` and `quad1`/`quad2` with uniform column cut
  orientation (`two_x` on gf180mcuD, `two_y` on sky130A), while only the
  `mirror_y`-paired pin columns (`inp_p`/`inn_p`, `xa_p`/`xb_p`) traverse the
  tail rows.
- **`loads` (`loads_stage`)**: 2D cross-coupled NMOS load quad `M3 M4` / `M4 M3`
  (`dummies = 1`) across the axis `vss` tie `tie_l`, separated from `input` so
  both `M1+M2` and `M3+M4` keep `compact_placement` and `common_centroid`
  straddling the shared axis.
- **`output` (`output_stage`)**: NMOS drivers `M6a`/`M6b` across the axis `vss`
  tie `tie_o`, flanked by PMOS sources `M7a` above and `M7b` below.
- **`resistors` (`resistors_stage`)**: the sense resistors, each side's three
  strips turned a quarter and end to end in one row (`RCa1 RCa2 RCa3` above,
  `RCb1 RCb2 RCb3` below), inside flanking `tie_r` and nulling resistors
  `RZa`/`RZb` outside, with outward substrate taps (`tap = "up"` above,
  `tap = "down"` below) paired top to bottom, and the sense capacitors `CSa`
  above and `CSb` below (`capacitors` rows, their bottom plates' cuts on `cm`
  toward `cm_r`, their top plates strapped on `m5` to the outputs' columns):
  beside `tie_r` on sky130A, whose low `23.5 × 3.1 µm` plates keep the frame
  within the input frame's height, and outermost on gf180mcuD, whose `5 µm`
  plates beside the tie would take `RZa`/`RZb` past `proximity`'s 20 µm, with
  their fill exclusions merged across the frame (DE.4).
- **`cmfb` (`cmfb_stage`)**: split tail `M15` flanking the 2D cross-coupled NMOS
  CMFB pair `M11 M12` / `M12 M11` (`dummies = 1`), placed directly beside
  `resistors` to shorten `cm` and `cmfb`. On sky130A each half of `M15` stands
  in two rows of 4 fingers facing one `nbias` gate track, so that the frame
  keeps its width with the tail's doubled fingers.
- **`cmfb_loads` (`cmfb_loads_stage`)**: PMOS diode loads `M13`/`M14` across the
  axis `vdd` tie `tie_cl` in one n-well (`same_well` and `proximity`), each row
  with `dummies = 2` so its diffusion length matches `M16`'s `SA`/`SB`. On
  sky130A each stands in two rows of 4 fingers across a `vdd` rail, with `vdd`
  tap rails at the frame's outer edges for the n-well's tap contacts.
- **`compensation` (`compensation_stage`)**: Miller capacitors `CCa` above and
  `CCb` below `tie_cc` (`capacitors` rows, on gf180mcuD two `10 × 15.1 µm` MP.9
  units each, turned, one above the other, with `exclude_fill` across `tie_cc`
  on gf180mcuD for DE.4), placed at the far right past `cmfb_loads` so `cmfb`
  never crosses `compensation`. On gf180mcuD the frame also holds `M16`, one
  unit in a row above the subcell (`tail16_u`) and one below (`tail16_l`), each
  with `dummies = 2` as `M13`'s rows, beside the CMFB loads: `cmfb` reaches them
  from `cmfb_cl_c` on one gate track and a column of its own, and `tail` runs
  back to the input frame on `t_tail_u` and `t_tail_l`, the tracks that carry
  `cmfb` on sky130A, both joined. The `cmfb_loads` frame can't hold them: its
  mirror pairs `cmfb` with `cmr`, and `M16`'s gates are all on `cmfb`.

Each of the seven symmetric frames holds one `mirror_y`-only subcell (no `|`),
pairs its differential columns in the subcells and inter-frame gaps with
`mirror_y(columns = {...})` (including flush `m3` pin straps for `xa`/`xb` on
`input_c`), and mirrors its fill strip top to bottom about the single shared
horizontal axis (`twice_axis_y = 360` on gf180mcuD, `170` on sky130A; no
`axis_x` on any strip). The parent routes all inter-frame supply, bias, and
signal buses mirrored above and below the subcells (`t_xa`/`t_xb` on the
outermost tracks; `t_vss_sh`/`t_vdd_sh` shielding `t_cmfb` on sky130A, and
`t_tail` on gf180mcuD, locally from `bias` through `output` while `t_cm_u` runs
across the short `resistors`–`cmfb` gap separated by one empty track slot;
mirrored `t_cm_l`/`t_cmfb_l` stubs kept for parasitic symmetry; and `vdd`/`vss`
pinned full-height across four mirrored buses for gf180mcuD electromigration).

The mirrored frames stand `2 µm` apart, as each is its own image top to bottom
and so faces its neighbours alike above and below the axis, but for two gaps.
`bias`, which isn't mirrored, stands `7.5 µm` from `input` on gf180mcuD and
`6 µm` on sky130A (above). `cmfb_loads` stands `6 µm` from `compensation`: the
symmetry test pairs `na` with `nb` but neither `cmfb` nor `cmr`, and across a
narrower gap each couples to `na` and `nb` unequally. At `2 µm` on gf180mcuD
`cmr`, below the axis, couples `0.024 fF` to `nb` against `0.0006` to `na`, and
`cmfb`, above it, `0.237` to `na` against `0.214` to `nb`, each more than twice
its tolerance; at `4 µm` `cmfb` still reads `0.2251` against `0.2126 fF`.
`5.5 µm` would save 24 to 46 µm² only.

Measured bounding boxes (`fd_ota_top_to_bottom_layout_golden.txtpb`):

- `sky130A`: `284.430 × 47.920 µm = 13,629.9 µm²` (`max_area` limit
  `17,037 µm²`), 3.0 % more than the `13,238.4 µm²` that it took with one sense
  strip a side (see [The sense resistors' strips](#the-sense-resistors-strips)),
  and `14,125.7 µm²` before the frames were drawn closer.
- `gf180mcuD`: `191.100 × 92.620 µm = 17,699.7 µm²` (`max_area` limit
  `22,125 µm²`), 1.6 % more than the `17,429.2 µm²` that it took with one sense
  strip a side, and `20,617.8 µm²` before the frames were drawn closer: each
  Miller capacitor's two units stand one above the other, so the compensation
  frame is `19.8 × 66.3 µm` where it was `35.1 × 45.1 µm`, within the height
  that the output frame sets, and the gaps take `19.3 µm` less.

DRC (0 rule violations on both PDKs), LVS, matching, symmetry (0 parasitic
mismatches on both PDKs, zero fill-caused exceptions), sign-off, and pre-layout
specs (all 31 checked expectations on both PDKs; `area` runs only after layout)
pass on both PDKs. After layout, all 32 spec expectations pass on both PDKs
(`gf180mcuD` over the full 225-condition grid; `sky130A` over all 225 AC / 45
DC-MC conditions and the 25-condition `after_layout` subset on `slewing` and
`common_mode_loop`, with ngspice's discarded-iterate error deferral, #372,
without which `fd_ota_top_to_bottom_sky130A_postlayout` stops on the
discarded-iterate `res_high_po` line):

| Post-layout figure (worst) | gf180mcuD (225/225) | sky130A (25/225 trans.) | Limit, gf180mcuD / sky130A |
| -- | -- | -- | -- |
| Area | 17,699.7 µm² | 13,629.9 µm² | at most 22,125 / 17,037 µm² |
| DC gain | 67.12 dB | 65.58 dB | at least 60.21 dB |
| Unity-gain frequency | 71.74 MHz | 68.04 MHz | at least 66.19 MHz |
| Phase margin | 68.49 deg | 69.16 deg | at least 60 deg |
| Gain at the full scale's ends | 66.99 dB | 64.98 dB | at least 60.21 dB |
| Phase margin there | 68.43 deg | 69.06 deg | at least 60 deg |
| Slew rate | 155.0 V/us | 74.7 V/us | at least 45.4 / 29.3 V/us |
| Settling | 26.62 ns | 31.77 ns | at most 50 ns |
| Where a step ends, from the full scale's end | 1.04 mV | 0.74 mV | at most 1.45 / 0.95 mV |
| Common mode's settling after a kick | 21.12 ns | 15.07 ns | at most 50 ns |
| Common mode's return from idle | under 1 uV | under 1 uV | at most 1.77 / 1.14 mV |
| CMFB loop's phase margin | 64.45 deg | 63.24 deg | at least 60 deg |
| Each output's mean, room within range less 3 sigma | 277.5 mV | 10.5 mV | at least 0 |
| Each output, 3 sigma (95 % bound) | 62.69 mV | 24.23 mV | at most 75.5 / 33.6 mV |
| Offset, 3 sigma (95 % bound) | 11.23 mV | 8.26 mV | at most 16.5 / 10.8 mV |
| Offset, mean (95 % bound) | 1.16 mV | 0.70 mV | at most 1.65 / 1.08 mV |
| Systematic offset | 1.50 uV | 0.26 uV | at most 1.49 / 0.97 mV |
| Supply current | 749.8 uA | 561.3 uA | at most 792 / 616 uA |

#### Top-to-bottom post-layout diagnosis and fix (`sky130A`)

After applying the shared `SA`/`SB` dummy matching (`M10` `dummies = 1` on
`sky130A`, `M16` `dummies = 1` per half matching `M13`/`M14` `dummies = 2`), the
top-to-bottom layout in its original frame order
(`[bias, input, loads, output, resistors, compensation, cmfb, cmfb_loads]` with
`rz_length = 2.5 µm`, `rz_multiplier = 4`) passed `output_range` and `slewing`
on `sky130A` but failed two post-layout checks:

1. **CMFB settling (`58.03 / 57.28 ns` against `<= 50 ns`, `CMFB_PM = 42.87°` at
   `[fs, hl, 125 °C, 1.62 V]`).** Placing `compensation` between `resistors` and
   `cmfb` ran `t_cm_u` directly beside `t_cmfb_u` across `compensation`
   (`14.93 fF` direct `cm ↔ cmfb` coupling, `C(cm) = 44.69 fF`) and stretched
   the `cmfb` bus to `~240 µm` (`C(cmfb) = 134.53 fF`, including `46.40 fF`
   alongside `t_nbias_u`).
2. **Differential phase margin (`59.49°` idle / `59.42°` swing against `>= 60°`
   at `[sf, ll, 125 °C, 1.95 V]`).** Measured by the same tied-terminal
   equivalent two-port resistance (`R_tied`) along the three Miller-loop
   segments `M1` drain → `RZa` → `CCa` → `M6a` drain used for `fd_ota` above,
   the top-to-bottom layout in its original frame order had `340.6 Ω` (`xa`
   `196.9 Ω`, `na` `45.3 Ω`, `outp` `98.5 Ω`; `M6a` gate → `RZa` `170.4 Ω`)
   against `630.1 Ω` (`xa` `325.3 Ω`, `na` `71.1 Ω`, `outp` `233.7 Ω`; `M6a`
   gate → `RZa` `264.5 Ω`) in the left-to-right layout with `rz_multiplier = 4`
   — `289.5 Ω` (`~290 Ω`) lower (and `330.5 Ω` = `193.3 + 93.3 + 43.9 Ω`,
   `299.6 Ω` lower, after the frame reorder and flush `xa`/`xb` straps) —
   leaving the nulling zero under-damped at the low-`RZ`, hot corner when
   `rz_length = 2.5 µm`.

**Chosen fix (`exp3b` frame reorder + flush `xa`/`xb` straps + shared
`rz_length = 2.7 µm`):**

- *Frame reorder:* move `cmfb` and `cmfb_loads` directly beside `resistors` and
  place `compensation` at the far right
  (`[bias, input, loads, output, resistors, cmfb, cmfb_loads, compensation]`),
  keeping the mirrored `t_cm_l`/`t_cmfb_l` stubs. Shortening `t_cm_u` from
  spanning `resistors`–`compensation`–`cmfb` down to just the `resistors`–`cmfb`
  gap and taking `t_cmfb_u` off `compensation` drops `C(cm ↔ cmfb)` from `14.93`
  to `1.97 fF` and `C(cm)` from `44.69` to `25.71 fF`.
- *Local supply shields and outermost `t_xa`/`t_xb`:* `t_vss_sh_u`/`t_vdd_sh_u`
  run from `bias` through `output` (ending at `output`; they do not span the
  remaining `resistors`–`cmfb` overlap of `t_cm_u` and `t_cmfb_u`, which keeps
  one empty track slot between them). `t_vss_u` runs full-width above `t_cmfb_u`
  (with `t_vss_sh_u` beside it across `bias`–`output` as part of the four-bus
  supply distribution), while `t_vdd_sh_u` shields `t_cmfb_u` from
  `t_ibias_u`/`t_nbias_u` below across `input`–`output`, cutting
  `C(cmfb ↔ nbias)` from `46.40` to `3.55 fF` and `C(cmfb)` from `134.53` to
  `103.16 fF`. Placing `t_xa`/`t_xb` on the outermost tracks and connecting
  `input_c`'s `xa`/`xb` pins with flush `m3` straps cuts `C(xa)` from `87.69` to
  `77.45 fF`.
- *Shared `rz_length: 2.5 → 2.7 µm` on `sky130A`:* lifts
  `[sf, ll, 125 °C, 1.95 V]` to `60.96°` idle / `60.90°` swing while keeping
  `[ff, hl, -40 °C, 1.95 V]` at `66.84°`. All 31/31 expectations pass on both
  PDKs (`gf180mcuD` `common_mode_settling` also improved from `45.03` to
  `36.93 ns` and `phase_margin` from `61.06°` to `61.91°`).

**Rejected options:**

- *Track reorder alone (`exp2b`, keeping `t_cm_l`/`t_cmfb_l`)*: inserting supply
  shields beside `cm`/`cmfb` traded removed `cm ↔ cmfb`/`cmfb ↔ nbias` coupling
  for shunt capacitance while losing Miller damping, making worst CMFB settling
  worse (`64.27 / 63.25 ns` at `[ff, hl, 125 °C, 1.95 V]`).
- *Dropping the lower stubs (`t_cm_l`/`t_cmfb_l`)*: Stick's `mirror_y` permits
  omitting them and CMFB settling dropped to `41.72 ns`, but extracted parasitic
  symmetry failed on both PDKs (`3` mismatches on `sky130A`, `2` on `gf180mcuD`
  across `cm ↔ na/nb`, `cm ↔ outp/outn`, and `cmfb ↔ outp/outn`).
- *Option A alone (outermost `t_xa`/`t_xb`, keeping `rz_length = 2.5 µm`)*: cut
  `C(xa)` by `~10 fF` (`87.69 → 77.52–78.05 fF`), lifting worst phase margin
  only to `59.94° / 59.87°` (`exp2b`) or `60.03° / 59.97°` (`exp3b`) — still
  failing `phase_margin_at_output_{high,low}` at `[sf, ll, 125 °C, 1.95 V]`.

`fd_ota_top_to_bottom_exceptions.txtpb` mirrors `fd_ota_exceptions.txtpb`'s
sky130A `voltages` known violation, `CCa+CCb` matching entries (`10 × 15.1 µm`
MP.9 units on gf180mcuD with no `non_minimum_size` decline; `end_dummies` would
cost about `+35 µm` of width on gf180mcuD and `+36 %` area on sky130A), and
gf180mcuD `source_tap_distance` decline, adding `M15` beside `M10` under the
gf180mcuD `butted_taps` decline because splitting `M15` into separate upper and
lower rows (`tail_cu`, `tail_cl`) makes each half a single-finger NMOS
(`load.fingers = 1`) whose left (source) end already butts a `vss` tap while the
reported right end is its drain-side diffusion (`ct`), which cannot abut a `vss`
tap.
