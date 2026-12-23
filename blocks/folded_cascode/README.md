<!--
SPDX-FileCopyrightText: Lumiary AB
SPDX-License-Identifier: Apache-2.0
-->

# Folded-cascode OTA

A single-stage operational transconductance amplifier with a single-ended
output, for the high-gain amplifier of a switched-capacitor stage: a PMOS input
pair (M1, M2) with a PMOS tail (M0) folds into NMOS current sinks (M3, M4) at
`f1` and `f2`, and NMOS cascodes (M5, M6) carry the rest of the sinks' current
up to a PMOS wide-swing cascode current mirror: PMOS cascodes (M7, M8) over the
mirror (M9, M10), whose gates are on `x`, the drain of M7, so that the mirror
turns the two sides' currents into one output. `out` rises when `inp` rises
above `inn`. The input pair's bulk is its source, `tail`, so it sits in an
n-well of its own.

The bias voltages come from one current fed into `ibias`, through the NMOS diode
MB1, whose gate is the sinks': MB2 copies it into the PMOS diode MB3 (`bp`, the
tail's gate), MB4 copies that into the NMOS cascodes' bias, and MB6 copies MB1's
into the PMOS cascodes' bias. Each cascode bias is a low-voltage (Sooch) stack:
a diode at the cascodes' current density (MB5, `bnc`; MB7, `bpc`) over a
transistor whose gate is on the same net (MB8, MB9), which works in its linear
region and sets how far the sinks' drains (or the mirror's) sit from their
supply (`nb`, `pb`). The ports are `vdd`, `vss`, `inp`, `inn`, `out` and
`ibias`.

- `folded_cascode.schi`: the schematic
  ([schematic_format.md](../../docs/schematic_format.md)). The mirror's diode is
  on one side, so the circuit isn't symmetric, but the input pair, the sinks,
  the cascodes and the mirror are mirrored pairs, which the layout mirrors; and
  its matched groups say how well each must match (see [Matching](#matching)).
- `folded_cascode.bench` and `folded_cascode.spec`: the bench and spec, as data
  ([bench_format.md](../../docs/bench_format.md)), which the runner checks the
  amplifier against. The bench's fixtures are a follower whose feedback has a
  level shift, closed at DC through a large inductor and open for AC through a
  large capacitor, which holds the output at a level that it is given, with the
  inputs at their own common mode; the switched-capacitor stage itself, in its
  amplifying phase, a sampling capacitor into `inn`, a feedback capacitor to
  `out` and the load; and the stage stepping without pause, its plate a pulse,
  which the slewing activity simulates. Its instances, on the follower: an
  AmplifierOffset, an OperatingPoint of the supply and an OpenLoopResponse where
  the amplifier idles, and an OpenLoopResponse at each end of the output's
  range; and a SwitchedCapacitorStep of the stage, which steps its plate across
  the output's range and back, for the time each step takes to settle, its swing
  the range's span times the feedback capacitor over the sampling one. The spec
  holds the requirements below over corners, temperatures (-40, 27 and 125 °C)
  and supplies (0.9, 1 and 1.1 of the nominal one), the 3-sigma offset from
  mismatch over 50 Monte Carlo samples at the nominal condition, the offset per
  unit of a gradient across the die, and the cell's area; its least gain and
  unity-gain frequency are derived from the requirements, the feedback factor, a
  ratio of capacitances, a number, as like units cancel. Before the switch, the
  runner's check of the amplifier, before layout and after it, 455 records each,
  was its Python check's, record by record, none moved, its record of the
  extracted fingers' stress too, once the port had the Python bench read the
  follower's operating point and AC analysis where it idles of two simulations,
  as the bench of data does; and at the switch no solver action reran
  ([proposals/done/measurements.md](../../docs/proposals/done/measurements.md),
  step 6).
- `folded_cascode.stk`: the layout, its stick diagram (see below).

The block has parameters for gf180mcuD only: on sky130A, no sizes that were
tried pass both the offset limit, over the spec's 50 samples, and the phase
margin after layout (see below). The parameter file says why each size is what
it is, with the numbers measured.

## Spec

The context: a sample-and-hold in front of the SAR ADC that the
[StrongARM](../strongarm), the [preamp](../preamp) and the capacitor array
([cdac](../cdac)) are for, made from this amplifier, a sampling capacitor and a
feedback capacitor of 0.5 pF each, so that the feedback factor β is about one
half (less the input pair's capacitance). Its output is the array's input, so
the load is the array with its wiring: 1 pF on sky130A (the array is 0.64 pF)
and 2 pF on gf180mcuD (1.74 pF). The load is the requirements' `load`, the
stage's load of `blocks/cdac/requirements/sar_adc.bzl`, which the array's
requirements take too: its spec holds the array's capacitance, with its top
plate's to `vss`, 100 fF below the load, for the wiring. The requirements of
this amplifier's alternative for the stage, the [Miller OTA](../miller_ota),
take it as well. The converter is to resolve 8 bits, so the stage must be
accurate to half an LSB, 2^-9 of the full scale. The array has 5 bits so far,
and the load is the array as it is: the margins below are for that load only. An
8-bit array of the same units, binary-weighted as this one is, would be eight
times as large, 256 units: about 5.1 pF on sky130A and 14 pF on gf180mcuD (whose
54.5 fF unit is the smallest the PDK allows), against the 1 and 2 pF here. The
unity-gain frequency, the phase margin and the settling all depend on the load,
and gf180mcuD's margins (72.8 against 39.7 MHz, 38.9 against 50 ns) wouldn't
survive anything like that without a smaller array (a split one, say) or more
current.

- **DC gain, at least 54.2 dB, also at the ends of the output's range.** The
  stage's static error is 1/(Aβ) of the output's distance from where the
  amplifier idles, which is the middle of the output's range, so at most half
  the full scale over Aβ. A constant error is a gain error of the converter,
  which costs no linearity; what does is its change over the output's range, as
  the gain falls towards the ends. It stays within half an LSB if the gain is at
  least 2^8/β = 512 everywhere in the range: 54.2 dB, at the idle level and at
  both ends.
- **Settling within 50 ns.** A conversion takes two phases of 50 ns. In one, the
  stage amplifies and the array, its load, samples its output; in the other, the
  SAR converts on the array, in 10 periods of the StrongARM's clock on gf180mcuD
  (5 ns), while the stage samples the next input. That is 100 ns per conversion,
  10 MS/s, the same on sky130A, and the stage settles within the phase in which
  the array is its load. The settling test steps the stage's output from the low
  end of its range to the high end and back, and measures how long each step
  takes to stay within half an LSB of where it ends.
- **Unity-gain frequency, at least 39.7 MHz, and phase margin, at least 60°.**
  Settling linearly to 2^-9 takes ln(2^9) = 6.2 time constants of the closed
  loop, 1/(2π β f_u): with all 50 ns for it, f_u is at least 39.7 MHz. That is
  with β = 0.5 and the load alone, which flatters the stage: in it, β is a
  little less, and the output also carries the feedback capacitor in series with
  the sampling capacitor and the input pair, at least 0.25 pF more (12 % of the
  load on gf180mcuD, 25 % on sky130A), so it settles more slowly than the
  open-loop test suggests. Slewing takes part of the time too; only the settling
  test sees both. The phase margin is measured at unity feedback, where it is
  the least; the stage, at β = 0.5, has more.
- **Output range: half the supply on gf180mcuD, 0.25 to 0.75 of it; 0.4 of it on
  sky130A, 0.3 to 0.7.** The stage idles at half the supply. On sky130A, four
  transistors between the output and the supplies must stay in saturation in 0.9
  × 1.8 V at 125 °C; see below.
- **Offset: at most 1 % of the full scale at 3 sigma** (2.6 LSB: 16.5 mV on
  gf180mcuD, 7.2 mV on sky130A), and a tenth of that without mismatch. An offset
  shifts every sample alike, an offset of the converter. The 3 sigma is
  estimated from 50 Monte Carlo samples, whose standard deviation has a standard
  error of 1/√(2 × 49), 10 % of it: on gf180mcuD the schematic's 7.31 mV over
  the spec's 50 samples is 6.50 mV over 800 (±2.5 %). The spec holds each
  statistic's 95 % confidence bound to its limit: the 3 sigma's, 1.20 times the
  estimate, and the samples' mean's, the offset without mismatch plus t s/√50,
  to the limit without mismatch, 1.65 mV on gf180mcuD.
- **Offset per unit of a gradient across the die: at most 165 µm and 1.65 mV per
  %/mm.** The offset per unit of a linear gradient, of threshold and of current
  factor, worst over its direction, each polarity's own (`gradients`), with the
  output where it idles, at the nominal condition: what the input pair's, the
  sinks' and the mirror's common centroids cancel, which Monte Carlo mismatch
  doesn't model. At the gradients that every spec assumes
  ([process.txtpb](../process.txtpb), 10 mV/mm and 1 %/mm), the offset from each
  may be a tenth of the budget for the offset from mismatch, 16.5 mV on
  gf180mcuD, on top of the random offset, so both together add at most a fifth
  to it, as in every spec: 165 µm (µV of offset per mV/mm) and 1.65 mV per %/mm
  (see [Gradients](#gradients)).
- **Supply current: the bias current times 2 × `sink_ratio` + 4, within 20 %**,
  which checks that the copies of the bias diode are current sources: the sinks
  carry all the current, the tail's included, the three bias branches one bias
  current each, and the bias current itself, which the bench draws from the
  supply.
- **Supply current: at most 616 µA**, at any condition: the 560 µA that settling
  and slewing need at these sizes (with sinks of 160 µA rather than 240 µA the
  stage settled too slowly; see the parameter file), within 10 %, as the OTAs'
  30 µA is held to 33 µA. The check above says that the bias works, but a larger
  bias passes it; no README gives the converter a power budget to divide.
- **Area: at most a quarter more than the cell's when the limit was set**, 40.74
  × 85.16 µm (3469 µm²): the stage is in front of the converter, but no
  floorplan places it. With 10 µA of bias rather than 20 µA the supply current
  was 7.9 % less, but the sinks' rows made the cell 77.2 µm wide (see the
  parameter file): the limit makes such a variant pay for its area.

The inputs sit at a common mode of their own, the stage's virtual ground: 0.3 of
the supply on gf180mcuD and 0.15 on sky130A. A PMOS pair works with its inputs
low, and its tail needs the room above: on sky130A, with the sizes that came
closest (below), at fs, -40 °C and 0.9 of the supply, the pair's source-gate
voltage is 1.17 V, so with the inputs at 0.15 of 1.62 V, 0.24 V, the tail is
left 0.21 V. NMOS switches at a virtual ground near ground conduct well.

These conditions and limits are the block's requirements
(`FoldedCascodeRequirements`), which the spec reads, with where each comes from:
what the SAR ADC states about the stage, the load, the 8 bits, the 50 ns, the
0.5 pF capacitors, the output's range on gf180mcuD, the offset as fractions of
it and the phase margin, is `SAR_ADC`'s
([sar_adc.bzl](../cdac/requirements/sar_adc.bzl)), which the Miller OTA takes
too, and the inputs' common mode, the supply current and the area are in
`requirements/gf180mcuD.txtpb`: the common mode is the stage's virtual ground, a
fraction of the supply by PDK, which the bench reads there as it reads no PDK.
The block has no sizes for sky130A, so it has no requirements there; `SAR_ADC`'s
range there is the Miller OTA's, and the range above for sky130A is the README's
alone. The least gain and unity-gain frequency are derived from the
requirements, and the amplifier idles in the middle of the range. How the tests
measure stays in the spec: the conditions, the supply current within 20 % of the
copies', the 50 samples, and the gradients' tenth of the offset budget.

## Design

- **Bulk of the input pair on its source.** It removes the body effect from the
  pair's threshold, and the mismatch of its body-effect coefficient. On sky130A,
  at fs, -40 °C and 0.9 of the supply, the body effect would take 0.04 V of the
  tail's 0.21 V: with the bulk on `vdd`, the pair's source-gate voltage is 1.21
  V rather than 1.17 V, and the tail is left 0.17 V. The cost is a well on
  `tail`: its capacitance to the substrate, 68.4 fF of `tail`'s 112.7 fF of
  wiring on gf180mcuD, and two tap rows to keep it from the supply's well (see
  Layout). Without any of `tail`'s wiring, the post-layout phase margin at tt is
  0.28° higher, and the settling the same.
- **Cascode biases that follow the sinks.** A single diode for each cascode
  bias, at four times the cascodes' current density, set the sinks' drains 0.11
  V higher at ss and 125 °C than at tt on sky130A, as its overdrive grows with
  temperature, and left the output's low end 37 dB of gain there. The Sooch
  stack's linear-region transistor scales with the diode's overdrive, as the
  sinks' saturation voltage does: the sinks' drains then move from 0.29 V (tt)
  to 0.23 V (fs, -40 °C) and 0.35 V (ss, 125 °C) on gf180mcuD.
- **Tail and sinks of the same current.** While the pair slews, all the tail's
  current on one side, that side's folding node gets the tail's current and
  loses a sink's, so its cascode carries the difference, and the output slews at
  the smaller of the two currents, both ways, whatever their ratio. The supply
  carries the two sinks' current whatever the tail's, so equal currents slew
  fastest for the supply current: they are the smallest sinks for which the
  output slews at the whole tail current. At that point the steered side's
  cascode just turns off, and has to turn on again as the stage settles, which
  the settling test includes (each of its steps moves `inn` by 0.8 V at first on
  gf180mcuD, at tt, all the tail current into one side). Sinks larger than the
  tail, by 1.2 to 1.5 times as is usual, would keep the cascodes on, for more
  supply current.
- **Copies of the bias diodes.** The sinks and the tail are copies of MB1's and
  MB3's fingers (`sink_ratio`, `tail_ratio`), so that their currents don't
  depend on finger sizes.

## sky130A

The block has parameters for gf180mcuD only. On sky130A three limits pull the
sizes apart: the offset (7.2 mV at 3 sigma, 1 % of the 0.72 V full scale) asks
for larger devices, and for sinks and a mirror with less transconductance per
current; the phase margin at unity feedback (60°, and about 3° more for the
layout) asks for less capacitance on the folding nodes and on `x`; and the gain
at the output's ends (54.2 dB at 0.3 and 0.7 of 1.62 V, at 125 °C) asks for low
drain-source voltages on the sinks and the mirror. Against the 60.2 dB that the
spec first asked for (2^9/β, from the full scale rather than half of it), none
of about 70 sets of sizes tried before layout met the three together. Against
54.2 dB, four rows of the table below do; laid out, the one with the most phase
margin to spare loses it. The closest sizes with 15 µA of bias keep 60.16° after
layout and fail only the offset: after layout, 7.63 mV over the spec's 50
samples, 6 % over the limit, but 7.02 mV over 800, 2.5 % under it, one standard
error of that estimate. So no sizes tried pass the spec after layout, but the
nearest miss fails it through its 50 samples, and is too close to the limit for
800 to tell for certain (see below).

The sizes that the table below starts from, and that the findings' sky130A
layouts use, came closest against 60.2 dB; the README calls them the closest
sizes. They have 10 µA of bias, and the tail and each sink are 8 copies of their
diodes, 80 µA:

```text
input { w { um: 80 } l { um: 0.5 } fingers: 20 }
n_bias { w { um: 16 } l { um: 2 } fingers: 2 }       sink_ratio: 8
p_bias { w { um: 12 } l { um: 0.5 } fingers: 2 }      tail_ratio: 8
n_cascode { w { um: 48 } l { um: 0.5 } fingers: 12 }
n_cascode_bias { w { um: 12 } l { um: 0.5 } fingers: 2 }
n_cascode_shift { w { um: 2 } l { um: 2 } fingers: 2 }
p_cascode { w { um: 80 } l { um: 0.5 } fingers: 8 }
p_cascode_bias { w { um: 20 } l { um: 0.5 } fingers: 2 }
p_cascode_shift { w { um: 3 } l { um: 1 } fingers: 2 }
load { w { um: 48 } l { um: 0.5 } fingers: 8 }
bias_current { value: 10e-6 unit: "A" }
```

They meet every limit before layout but the offset: 7.84 mV at 3 sigma over the
spec's 50 samples (7.77 mV over 200), against 7.2 mV. Quadrupling each group's
area in turn apportions it: the input pair's mismatch gives 5.2 mV, the mirror's
4.6 mV, the sinks' 3.3 mV and the cascodes' less than 0.3 mV. Sweeping the sizes
before layout (each line changes the sizes above as it says; "sinks a × b µm" is
each copy's width and length, `n_bias`, in its two fingers; worst cases over the
conditions, or over those that limit them; offsets over 50 samples, each with a
standard error of 10 %):

| Change | 3-sigma offset | Phase margin | Gain at the output's ends |
| -- | -- | -- | -- |
| none | 7.84 mV | 62.5° | 60.9 dB |
| input 120 × 0.5 µm | 7.04 mV | 58.5° | – |
| input 120 × 0.75 µm | 6.86 mV | 57.6° | 61.7 dB |
| input 120 × 1 µm | 6.89 mV | 55.8° | – |
| input 160 × 0.75 µm | 6.42 mV | 53.5° | – |
| input 80 × 0.75 µm | 7.66 mV | 62.2° | 61.2 dB |
| input 80 × 1 µm | 7.73 mV | 61.6° | 60.9 dB |
| mirror 24 × 0.5 µm | 8.09 mV | 64.8° | 60.7 dB |
| mirror 32 × 0.75 µm | 7.24 mV | 59.0° | 60.7 dB |
| mirror 24 × 0.75 µm | 7.21 mV | 59.5° | – |
| mirror 24 × 0.5 µm, input 100 × 0.6 µm | 7.52 mV | 62.7° | 61.2 dB |
| mirror 24 × 0.5 µm, input 120 × 0.75 µm | 7.14 mV | 59.9° | 61.5 dB |
| the same, PMOS cascodes 48 µm wide, MB7 12 µm | 7.06 mV | 60.1° | 59.7 dB |
| NMOS cascodes 24 µm wide in 6 fingers, MB5 6 µm | 7.87 mV | 62.2° | 58.7 dB |
| PMOS cascodes 40 µm wide in 4 fingers, MB7 10 µm | 7.78 mV | 62.6° | 60.3 dB |
| sinks 24 × 3 µm | 7.31 mV | 57.0° | – |
| sinks 12 × 3 µm | 7.33 mV | 60.8° | 58.4 dB |
| sinks 8 × 4 µm | 7.17 mV | 59.9° | 52.4 dB |
| sinks 8 × 4 µm, MB8 1 µm wide | 7.04 mV | 64.8° | 40.9 dB |
| input 80 × 1 µm, sinks 8 × 4 µm, MB8 1.4 µm wide | 6.83 mV | 61.8° | 56.2 dB |
| the same, MB8 1.6 µm wide | 6.85 mV | 61.0° | 54.6 dB |
| the same as MB8 1.4 µm, mirror 40 × 0.75 µm | 5.76 mV | 57.9° | 56.1 dB |
| input 80 × 1 µm, sinks 12 × 3 µm | 7.13 mV | 60.1° | 58.0 dB |
| input 80 × 1 µm, sinks 16 × 4 µm | 7.23 mV | 55.3° | 58.2 dB |
| sinks 10 copies, input 120 × 0.75 µm | 8.02 mV | 60.7° | 57.3 dB |
| 15 µA of bias | 7.57 mV | 63.6° | 56.3 dB |
| 15 µA of bias, input 80 × 0.75 µm | 7.49 mV | 63.6° | 55.4 dB |
| 15 µA of bias, input 120 × 0.75 µm | 6.59 mV | 58.3° | 56.4 dB |
| the same, mirror 32 × 0.5 µm | 6.71 mV | 59.7° | 55.2 dB |
| input 80 × 1 µm, sinks 8 × 4 µm, MB8 1.4 µm wide, 12 µA of bias | 6.79 mV | 62.5° | 50.4 dB |
| the same, MB8 1.7 µm wide | 6.84 mV | 61.1° | 52.7 dB |
| input 80 × 1 µm, sinks 8 × 4 µm, MB8 1.4 µm wide, 15 µA of bias | 6.75 mV | 63.3° | 41.4 dB |
| the same, MB8 2 µm wide | 6.88 mV | 60.7° | 48.9 dB |
| the same, MB8 2.2 µm wide | 6.96 mV | 60.2° | 47.9 dB |

The phase margin is worst at fs or ff, -40 °C and 1.1 of the supply, and the
gain at the output's ends at 125 °C and 0.9 of it, at a corner that depends on
the sizes: ff in 13 of the 29 rows that give it, fs in 11 (among them the
closest sizes with 15 µA of bias), sf in 4 and ss in 1. Larger input pairs cost
the phase margin most (4° from 80 to 120 µm wide), and longer ones barely lower
the offset, as the pair's transconductance falls (the unity-gain frequency by 12
% at 1 µm long) and the mirror's and the sinks' parts of the offset, referred to
it, grow. Sinks in strong inversion (8 × 4 µm copies: the same area, about half
the transconductance) take the offset from 7.84 to 7.17 mV and half their
drains' capacitance off the folding nodes, but their drains sit at MB8's
drain-source voltage, which the Sooch stack moves with temperature, and no width
of MB8 suits both ends: 2 µm wide, 0.16 V at fs and -40 °C, which leaves the
sinks in their linear region, the phase margin 59.9° and the gain at the
output's ends 52.4 dB; 1 µm wide, 0.43 V at ss and 125 °C, which leaves the NMOS
cascodes too little at the output's low end, 0.49 V (40.9 dB); 1.4 µm wide, with
the input 80 × 1 µm, 0.20 to 0.33 V, which meets the offset (6.83 mV), the phase
margin (61.8°) and the gain (56.2 dB) before layout. With a longer mirror as
well, the offset is 5.76 mV, but the phase margin 57.9°. More bias current gives
these sinks more phase margin, but their saturation voltage grows with it: at 12
and 15 µA the gain at the low end falls below 54.2 dB, and a wider MB8, which
lowers their drains, gives back the phase margin without the gain.

Against 54.2 dB, four rows meet the offset, the phase margin and the gain before
layout together: the mirror 24 × 0.5 µm with the input 120 × 0.75 µm and the
PMOS cascodes 48 µm wide, with their bias diode MB7 12 µm wide, at their current
density (7.06 mV, 60.1°, 59.7 dB; with MB7 at its 20 µm, the phase margin is
59.97°), the input 80 × 1 µm with the sinks 8 × 4 µm and MB8 1.4 µm wide (6.83
mV, 61.8°, 56.2 dB) or 1.6 µm wide (6.85 mV, 61.0°, 54.6 dB, 0.4 dB to spare),
and the input 80 × 1 µm with the sinks 12 × 3 µm (7.13 mV, 60.1°, 58.0 dB). Over
200 samples, the three that were measured again have 6.91 mV (sinks 8 × 4 µm,
MB8 1.4 µm), 7.16 mV and 7.20 mV, each ±5 %; the closest sizes 7.77 mV, and with
15 µA of bias, 7.55 mV, with and without the input 80 × 0.75 µm. None has more
than 1.8° of phase margin to spare before layout, and the layout takes about 3°.

Laid out by the rows engine with the rows below (the picture that replaced it
draws gf180mcuD's finger counts only; see Layout), the closest sizes lose 3.26°
of phase margin at the worst corner (62.50° to 59.24° at fs, -40 °C and 1.1 of
the supply; at ff, 62.55° to 59.25°), 1.87° of it to the folding nodes' wiring
and 1.25° to `x`'s, so a layout needs about 63.5° before it. Plain mirrored
pairs rather than the quads gain 0.6° (finding 1). Two others, laid out the same
way in scratch code, the first measured at the conditions that limit it, the
second with the whole spec on its extracted netlist, as the block's sweep checks
a variant:

- The input 80 × 1 µm, the sinks 8 × 4 µm and MB8 1.4 µm wide (77.65 × 74.21 µm,
  as the sinks' 4 µm long fingers make their rows 77 µm wide): the phase margin
  falls by 2.69°, from 61.81° to 59.12° at ff, -40 °C and 1.1 of the supply, and
  the falling step, which took 50.03 ns before layout at ss, 125 °C and 0.9 of
  the supply, already over the 50 ns limit, takes 51.83 ns. The gain at the ends
  stays 55.9 dB or more.
- 15 µA of bias (41.65 × 84.67 µm, the closest sizes' cell): the phase margin
  falls by 3.46°, from 63.62° to 60.16° at ff, -40 °C and 1.1 of the supply
  (63.65° to 60.30° at fs); the gain at the output's high end from 56.30 to
  55.72 dB at fs, 125 °C and 0.9 of the supply, and at its low end from 56.43 to
  56.18 dB at sf; and the steps settle in 29.6 ns at most. They meet every limit
  after layout but the offset: 7.63 mV over the spec's 50 samples (7.57 mV
  before layout), 6 % over the limit, so the spec fails them. Over 800 samples,
  ±2.5 %, it is 7.02 mV after layout, 2.5 % under the limit, and 7.33 mV before,
  1.8 % over it: 1.2 combined standard errors apart, which other random values
  explained, when ngspice drew them in the netlist's order and extraction gave
  every finger a device of its own (as on gf180mcuD, under Matching).

What would make room: a supply above 1.8 V (SKY130's thick-oxide devices, which
rows don't draw), a stage that removes its own offset (a switched-capacitor
stage can sample it on its capacitors and subtract it), or a converter that
calibrates its offset, so that this limit could be looser; or a wider output
range, whose full scale sets the offset limit (below).

On sky130A the spec keeps its own limits, derived as above: the 1 pF load, an
output range of 0.4 of the supply (0.3 to 0.7), the inputs at 0.15 of it, and a
full scale of 0.72 V at 1.8 V. The range is what four transistors in saturation
between the output and the supplies leave at 0.9 × 1.8 V and 125 °C: with the
closest sizes, the gain at 0.25 and 0.75 of the supply was 55.1 and 53.6 dB at
ss and 125 °C, against 62.3 and 63.8 dB at 0.3 and 0.7. That was against 60.2
dB; against 54.2 dB, 0.25 to 0.75 of the supply would fail there only at its
high end, by 0.6 dB, and its full scale, 0.9 V, would allow 9 mV of offset. No
sizes were tried for that range.

## Layout

### The stick diagram

The block draws from `folded_cascode.stk` (proposals/done/stick_blocks.md, step
5), which writes the rows and the routing that its picture drew, the
constructions that the sections below describe. Its cell is **40.74 × 93.975 µm
(3829 µm²)**, 3.9 % smaller than the picture's 40.74 × 97.81 µm (3985 µm²): the
lowering, which derives the rows' gaps in its one solve, packs them nearer.
Before layout the spec's figures are unchanged but for the gradients' (within
0.3 %), which read the fingers' places, and after layout each is within 0.2 % of
the picture's, the seven that the block lists (`postlayout`) still short by as
much. The sign-off's ratings are unchanged, its route end pads (DMF.5) leaving
88 landings without a pad where the picture left 68, and the symmetry test's
nearest point is 44 % of its tolerance, where the picture's was 61 %.

**What it writes beyond the picture:**

- **Each crossing's outer tracks mirrored.** Each of the three crossings, `p1`
  and `p2` between the mirror and the PMOS cascodes, the folding nodes below the
  lower sink row's tracks and the inputs below the input pair, is a half turn
  (`half_turn(..., within = [pc3, pc0])` and so on), and on each of its outer
  tracks one net's wire runs from its column to a step column and the other's
  from a free end to its own. Each outer track is its own mirror image across
  the axis, as the picture drew it, which the diagram states with a `mirror_x`
  over each alone (`within = [fc3, fc3]` and so on), pairing the nets' columns
  and leaving the steps out. Without them the lowering stood the free ends where
  it chose, and the capacitances between `f1` and `ibias` and between `f2` and
  `ibias`, whose diode track stands above `fc3`, came 86.2 % of the symmetry
  test's tolerance apart; with them 24.5 % (the picture's 12.4 %), and `p1`'s
  and `p2`'s to `vdd` 14.8 % rather than 24.1 %.
- **`ibias`'s diode vias above `fc3`'s wires.** A crossing's outer tracks shield
  the two that cross, their runs ending apart by `m2`'s spacing at the axis
  (decisions/routing.md, "Nets that cross the axis cross on four `m2` tracks,
  ..."). Once the lowering's draw pass held the bounds that its decide pass read
  (proposals/done/lowering_objective.md, step 2), the folding nodes' crossing
  stood 0.19 µm higher, `fc3` 0.14 µm below `ibias`'s diode vias' pads, too near
  to pass under them: its ends stepped out from under the pads, to 0.78 µm
  either side of the axis, and the pads then faced `f2`'s crossing run on the
  track below, so that `f1`'s and `f2`'s capacitances to `ibias` came 107 % of
  the symmetry test's tolerance apart, and to `tail`, below the crossing, 51 %.
  So the diagram holds the pads above `fc3`'s wires, by two orders,
  `top_to_bottom(ibias_left_diode, fc3_f1, layers = ["m2"])` and its mirror
  image: 23.0 % and 17.0 %, for 11 µm² more area.
- **`fc0`'s wires above `tail1`'s vias.** The folding nodes' crossing stands
  above `tail1`, whose wire lands on `tail`'s columns by via2s whose `m2` pads
  rise past it. The frame keeps the tracks' wires in their written order, not
  their joins' pads, so nothing stated holds those pads below `fc0`'s wires, the
  order that Ledare's crossings cases state for their lowest tracks
  (proposals/done/lowering_objective.md, step 7). The diagram states it,
  `top_to_bottom(fc0, tail1_left, layers = ["m2"])` and its mirror image, as a
  guard: the lowering already stands them so. The cell draws the same shapes,
  which its layout golden holds, though 42 of its GDS file's 4,813 elements are
  written in another order, through the owners of its vias' labels; its
  extracted circuit is the same but for its first line, the source GDS's hash,
  and its symmetry report and its figures are the same.
- **The crossings' middle tracks' free ends, unplaced.** Each crossing's outer
  tracks' ends are placed by those tracks' own `mirror_x`. The middle tracks'
  can't be: on each the other net's wire runs across the axis from its column to
  its step, so the same form would stand the end at that step's mirror place,
  inside the other net's run, which the lowering refuses (0 ≥ 1.12 µm on the
  inputs' crossing). They stay listed
  (`framework_tests/private/stick/folded_cascode_unpaired.commented.txt`).
- **Its finger counts required.** Its `require`s refuse the finger counts that
  it isn't drawn for, as the picture's layout did (`drawable`): it accesses the
  quads' and the mirror's drains place by place and states its single cuts at
  those counts' contacts.

**What it no longer states:**

- **The 244 vias' two cuts.** The picture's layout stated two cuts at 244 vias,
  82 along x and 162 along y, the values that its solve chose with every via
  open before the rows' latch-up distance was a step of the solve's (Single
  cuts, below). The diagram leaves them to the lowering: without them every
  connection but those that it states single still holds two cuts, the
  electromigration test's worst is 0.93 of its limit as before, and the matching
  test's groups meet and fall short of the same rules. A diagram could state
  every one at its join: a contact or gate strap within a set by nested parts'
  `cuts` (`inner(outer(contacts(...), n), cuts = "two_y")`), a column's landing
  on a track or a rail by `via(column, cuts = "two_x")`; it leaves them to the
  lowering because nothing measured needs them.
- **Four nets' single cuts.** `pb`'s four via1s, `inn`'s and `inp`'s four via2s
  at their pins, and `bp`'s two via1s and two via2s by the tail row, which the
  picture needed one cut at, take two in the same cell (Single cuts).

The sections below, but Single cuts, describe the picture that it replaced; the
picture's letters (N, Q, L ...) name its columns, and git keeps it.

### The picture wanted

Before trying the rows engine, from layout principles (Hastings, *The Art of
Analog Layout*):

```text
tap vdd
D M9 M10 M10 M9 | M10 M9 M9 M10 D   # mirror: common centroid in one row
D M7 | M8 D                          # PMOS cascodes, mirrored
tap vdd
tap vss
D M5 | M6 D                          # NMOS cascodes, mirrored, beside the sinks
D M3 M4 | M3 M4 D                    # sinks: a cross-coupled quad, with their
MB1 M4 M3 | M4 M3 MB1                #   diode's fingers at its ends
tap vss
D M1 M2 | M1 M2 D                    # input pair: a cross-coupled quad, in a
D M2 M1 | M2 M1 D                    #   well of its own, ringed by its tap
tap tail
tap vss
D MB3 M0 | M0 MB3 D                  # tail, with its diode
tap vdd

and beside these rows, apart from them: the bias branches (MB2, MB4 to
MB9), which carry only DC
```

`D` is a dummy. The reasons:

- The input pair matters most to the offset, the mirror and the sinks next, and
  the cascodes hardly at all: on sky130A, at 3 sigma, the input pair's mismatch
  gives 5.2 mV of the offset, the mirror's 4.6 mV, the sinks' 3.3 mV and the
  cascodes' less than 0.3 mV (measured by quadrupling each group's area in
  turn). So each of the first three has a quarter of each half's fingers in each
  of four places around one centroid, so that a linear gradient in either
  direction changes both halves alike, with dummies at the ends of their rows so
  that no finger of either half is at an edge: the mirror in one row (its
  devices have the fewest fingers of the three, 8 each on gf180mcuD), in the
  order ABBA BAAB, whose mirror image swaps the two halves, and the sinks and
  the input pair as cross-coupled quads in two rows, as one row would be twice
  as wide as the others. The cascodes are only mirrored.
- Each diode is at the centroid of its copies, in the same orientation: the
  sinks' diode MB1 at the ends of the sinks' row, one finger each side, where
  its fingers, of the sinks' width and length, also stand where the sinks'
  dummies would.
- The folding nodes `f1` and `f2` set the second pole: the input pair's drains,
  the sinks and the NMOS cascodes are next to each other, so that the nodes are
  short, and where they cross the axis, they cross there.
- `out` is the aggressor: it steps by 0.72 V (sky130A) and 1.65 V (gf180mcuD).
  The inputs are the sensitive nets: `inn` is the stage's virtual ground and
  `inp` its reference. `out`'s wiring keeps away from them, and the inputs' pins
  are at one edge of the cell and the output's at the other.
- The input pair's well is no larger than the pair, as its capacitance to the
  substrate is on `tail`.
- The supplies' wiring is as wide as its currents need: the sinks carry twice
  the tail current to `vss`.
- The bias branches carry no signal and match nothing across the axis, so they
  stay out of the core's rows, beside them.

### The picture drawn

```text
tap vdd
M9 M10 M10 M9 | M10 M9 M9 M10
MB9 MB7 M7 | M8 MB7 MB9
tap vdd
tap vss
MB6 MB2 MB8 MB5 M5 | M6 MB5 MB8 MB2 MB6
M3 M4 | M3 M4
tap vss
MB1 M4 M3 | M4 M3 MB1
M1 M2 | M1 M2
M2 M1 | M2 M1
tap tail
tap vss
MB4 MB3 M0 | M0 MB3 MB4
tap vdd
```

Where it differs from the one wanted, and why:

- **No dummies.** A picture named the schematic's devices, and the schematic has
  none. MB1's fingers at the ends of the lower sink row are the only ones that
  stand where dummies would. A row can now state dummies at its ends
  (`row(..., dummies=1)`), which the layout doesn't choose yet (Matching).
- **No ring.** A picture has no taps beside rows: the input pair's well has its
  tap row below it and the lower sink row directly above it.
- **The bias branches are in the core's rows.** A picture's rows are centred one
  above the other, with no rows beside them, so every bias device is in a row of
  the core. And a mirrored row has its devices at mirrored places, so a device
  in one is split either side of the axis (`M0 | M0`): every bias device has two
  fingers (`fingers: 2` in the parameter file), one at each end of a row: MB7
  and MB9 with the PMOS cascodes, MB5 and MB8 with the NMOS cascodes, MB3 and
  MB4 with the tail, MB1 with the sinks. MB2 and MB6, the copies of MB1 that
  feed the PMOS bias diodes, are in the NMOS cascodes' row, the narrowest NMOS
  row: at the sinks' row's ends with MB1 they made that row 47.2 µm wide and the
  cell 48.1 µm (gf180mcuD), rather than 40.7 µm.
- **Tap rows for the latch-up distance.** Without the tap rows between the PMOS
  and NMOS cascodes (`tap vdd`, `tap vss`), the PMOS cascodes are 21.83 µm from
  their tap on gf180mcuD (20 µm allowed), and the NMOS cascodes 21.30 µm from
  theirs on sky130A (15 µm). The substrate tap row is between the sinks' rows
  rather than between the sinks and the input pair, which makes the cell 0.6 µm
  shorter on gf180mcuD; on sky130A, whose sinks have 8 µm wide fingers, the
  other place left the upper sink row 19.3 µm from it.

The mirror's row took two tries: native placement refuses the two-place common
centroid `M9 M10 | M10 M9`, as the rows engine did, and a first draft drew the
mirror as a cross-coupled quad in two rows instead, 10.1 µm taller; the four
places of ABBA BAAB draw (finding 2).

The picture's layout placed these rows natively and routed them from a routing
picture, until the stick diagram replaced it (The stick diagram, above), which
places and routes them alike. The rows engine drew the same rows before (git
keeps its layout); the picture kept its rows, and its pins but for a second
strap of `ibias` (9 pins, where the rows engine drew 8), and routes them so:

- **Pins.** Each port's pin is a strap over the cell's height, as the rows
  engine's were: a strap of `vdd` and of `vss` on each side, landing on their
  tap rows' rails and on the tracks that collect the mirror's sources and the
  lower sink row's; `inn`'s on the left and `inp`'s on the right, mirror images,
  each the column of its net that joins the input pair's gates on its side;
  `out`'s, the column that joins the cascodes' drains on the right, whose image,
  `x`'s column, runs as far as its twin, so that the inputs see alike on both
  sides; and two of `ibias`, either side of the axis, as `x`'s access to the
  mirror's gate, its one contact, stands on the axis in the channel above the
  mirror. From the axis out on each side: `ibias`, `vdd`, `x` or `out`, `vss`
  and the inputs, so that `vss`'s straps stand between `out` and the reference
  input, and between `x` and the virtual ground.
- **Crossings.** Each pair of nets that cross the axis crosses on four `m2`
  tracks, as the rows engine crossed them, in the channel where its contacts
  are: `p1` and `p2`, the mirror's drains and the PMOS cascodes' sources,
  between those two rows; the folding nodes between the lower sink row's tracks
  and the input pair's, where all four of their columns pass; the inputs below
  the input pair. The rows engine crossed all three above the top row (finding
  1).
- **The folding nodes and the mirror's drains.** They are on both sides of the
  axis in each of their rows, three drains a place of the quads, and a picture's
  collector takes a row's whole bundle, so each of those drains is labelled in
  its row's band and reaches its via on a stub, and runs join each place's to
  its side's column; the mirror's drains are accessed one by one alike (gap 20
  of [the proposal](../../docs/proposals/done/routing_pictures.md)). So the
  picture is drawn for the parameter file's finger counts of the input pair, the
  sinks, the mirror and the bias devices, which the layout checked before it
  placed the rows (`drawable`), and the diagram is too (its `require`s).
- **Widths.** `vdd`'s and `vss`'s wires from `m2` up, their straps and the two
  tracks that collect sources, are 0.90 µm wide (`supply_width`,
  `min_width(...)` in the picture, `width` in the diagram), for the current that
  one strap and its vias may carry (finding 6).
- **Gaps.** The gaps between the rows were `auto`: the lowering derived each,
  the least that the picture drew in, 410, 5985, 390, 540, 2680, 320, 1165, 250,
  5810, 1665, 2765, 650, 410 and 1105 nm from the top. It places the rows again
  twice to get there: `auto` costs 19 lowerings here, the longest a few seconds
  each, about 10 s in all on a quiet machine (178 s before gap 21 of the
  proposal cut the lowering's time, and 24 s in 40 lowerings before the
  expansion stated an order against every item that faces another from the line
  above), where these gaps stated as numbers would cost 10 (5.5 s), as `draw`
  still completes the orders that the proof wants between diagonal neighbours.
  So the layout takes about 10 s to draw, against about a second in the rows
  engine. Of the block's checks, only its layout action draws it, and the others
  read what it drew, in about a second each (decisions/specs.md, "Area, power
  and delay"); its picture tests, explain and sweeps draw it in process. The
  gaps stay `auto`, the normal form: the lowerings that `draw` repeats are the
  framework's to cut (gap 21), and this draw, 19 lowerings, is a measure for
  that work.

### Critique

The picture's layout was 40.74 × 97.81 µm on gf180mcuD (3985 µm²) when the stick
diagram replaced it, whose cell is 40.74 × 93.975 µm (3829 µm²; The stick
diagram, above), and the figures of this section are the picture's where they
don't say otherwise (3740 µm² at an earlier count, and 3376 µm² when the picture
replaced the rows engine's 40.74 × 85.16 µm, 3469 µm², before two cuts by
default and the vias that keep one cut stated by name, "Single cuts"); both pass
DRC, LVS and the symmetry test. Both draw the parameter file's finger counts
only, so the closest sizes on sky130A (see sky130A), whose input pair has 20
fingers, aren't drawn; their numbers below are of the rows engine's layout.

**Symmetry.** None of the 3958 parasitics that the symmetry test compares
differs from its mirror image's. It doesn't compare `x` with `out`, which have
no mirror images (the mirror's gates are `x` on both sides), nor what they
couple to: as twins, their columns are mirror images, and `x` couples 0.32 fF to
`inn` where `out` couples 0.19 fF to `inp` (3.05 and 2.98 fF in the rows
engine's layout, where their columns stood beside the inputs'). Without
mismatch, the worst-case offset after layout is within 0.6 µV of the
schematic's, -0.278 mV.

**Matching.** As the rows engine's, but for the metal over the gates (see
[Matching](#matching)). On gf180mcuD the 3-sigma offset over the spec's 50
samples is 6.31 mV before layout and 6.26 mV after (6.39 and 6.33 mV before step
8b-4's longer pair), of the same samples, each device's values dealt by its
identity (ledare/sim/mismatch.py). When ngspice drew them in the netlist's
order, which extraction lists the fingers in, each layout dealt the samples'
values to other fingers: 7.31 mV before layout and 6.74 mV after (5.54 mV in the
rows engine's layout). Each estimate has a standard error of 10 %; over 800 of
ngspice's samples the schematic's is 6.50 mV and the rows engine's layout's 6.39
mV (±2.5 %), so layout doesn't change the spread that the simulations can see
(Monte Carlo sees no gradients; the spec's gradient test does).

**Critical nets.** The folding nodes set the second pole, `x` and `p1` the
mirror's, the inputs the stage's feedback factor, and `out` carries the load.
Their wiring on gf180mcuD (the extracted netlist's capacitance from each net to
everything but its own devices), in the rows engine's layout and the picture's
when it replaced it, and what removing it did to the rows engine's post-layout
phase margin at tt and 27 °C:

| Net | Rows engine | Picture | Phase margin without it (rows engine) |
| -- | -- | -- | -- |
| `f1`, `f2` | 33.6 fF | 26.6 fF | +0.83° |
| `x` | 23.9 fF | 24.4 fF | +0.53° |
| `p1`, `p2` | 16.0 fF | 13.8 fF | +0.21° |
| `out` | 15.1 fF | 15.4 fF | -0.21° |
| `inp`, `inn` | 24.9 fF | 21.0 fF | +0.07° |
| `tail` | 112.7 fF, 68.4 fF of it to `vss` | 116.7 fF, 72.7 fF to `vss` | +0.28° |

The folding nodes lose a fifth of their wiring and the inputs a sixth, as their
columns no longer run past the cascodes and the mirror to cross above the top
row (finding 1); `tail` gains 4 fF, its well's capacitance to the substrate, as
the inputs' crossing below the input pair makes the well taller. Today, with the
pair 0.56 µm long and the metal around the matched contacts, the picture's
wiring is 29.3 fF on `f1` and `f2`, 27.3 fF on `x`, 15.9 fF on `p1` and `p2`,
16.5 fF on `out`, 22.9 fF on the inputs and 123.0 fF on `tail`, 74.2 fF of it to
`vss`, and after layout the worst-case phase margin is 73.39° and the unity-gain
frequency 67.69 MHz (73.62° and 72.22 MHz before step 8b-4's longer pair,
against the rows engine's 73.47° and 72.20 MHz).

**Aggressors.** There is no clock; the aggressor is `out`, which steps by 1.65
V, and `vss`'s strap stands between its column and the reference input's: they
couple 0.19 fF, against 2.98 fF in the rows engine's layout (finding 4).

**Current.** The supplies' straps and the tracks that collect sources are 0.90
µm wide, for 557 µA through one strap at 0.67 mA per µm and two cuts at each
level of its vias (finding 6).

**Area.** On gf180mcuD the rows are 16.7 (the mirror's) to 39.9 µm (the lower
sink row) wide, the cell is as wide as the widest, and diffusion covers 30 % of
it. Aspect ratio 2.3. See findings 3 and 7.

**Pins.** All within 4 µm of the axis on gf180mcuD (finding 5).

### Single cuts

The stick diagram states the connections that keep one cut (`cuts = "one"` at
its joins, and `single_cuts` of two nets whole,
[stick_format.md, Stating a choice](../../docs/stick_format.md#stating-a-choice)),
and every other connection holds two; the sign-off accepts each with its reason
(`guideline_decline` under `redundant_cuts` in its exceptions file), each
measured on the diagram's cell with its second cuts drawn, which the lowering
then finds room for:

- two via1s and two via2s each of `f1` and `f2` on the folding nodes' tracks in
  the upper sink row: with two cuts the cell is 260 nm taller;
- `ibias`'s two via2s on the bias track: 410 nm taller;
- `tail`'s two via1s on quad2's collector: 185 nm taller;
- a via1 of `p1` and of `p2` by the axis, at the PMOS cascodes' innermost
  contacts: with two cuts the solve finds no room at one of `p1`'s, which then
  keeps one cut where its mirror image takes two;
- `nb` whole, whose bias stack's fingers are too narrow for two contacts, and
  `vss` whole: with its connections left to the lowering the cell is 60 nm
  taller.

The picture needed one cut at four nets' more, which take two in the diagram's
cell, the same cell: `pb`'s four via1s, `inn`'s and `inp`'s four via2s at their
pins, and `bp`'s two via1s and two via2s by the tail row. So the sign-off
accepts 35 single cuts, where the picture's 47.

The picture's layout stated its single cuts in the parameters (`single_cuts`,
since reserved), by the vias' names in its picture. Measured on gf180mcuD
(commit d360b33d6), against the six nets stated whole, as main had them:

|  | Stated whole | Stated by vias |
| -- | -- | -- |
| Single cuts accepted | 185 | 47 |
| Cell | 40.74 × 85.825 µm, 3496.51 µm² | 40.74 × 93.245 µm, 3798.80 µm² |
| Solves of the draw | 135 | 221 |
| Draw, in one process | 158 to 173 s | 256 to 279 s |

The cell is 8.6 % larger, within `max_area` (4336.25 µm²), as the rows stand
further apart for the second cuts' pads; DRC, LVS, the symmetry and matching
tests, the electromigration and voltage checks and the spec after layout hold
within their limits. The worst tap distance moves from 0.72 to 0.76 of 20 µm,
and `vdd`'s via1 now ties `vss`'s m3 for the worst electromigration, at 0.93 of
its limit. Stating `f1` and `f2` alone by their vias made the cell 3586.14 µm²
and accepted 113, at 261 solves; the draw's cost is framework_feedback.md's
("Second cuts at a net's vias cost the folded cascode's draw 1.64 times the
solves").

Since the lowering chooses the vias' cuts and the rows' gaps in one solve (step
3 of proposals/done/lowering.md), the picture's layout stated two things more
(`cut_statements` in its module):

- `inn`'s and `inp`'s m2 may stand at the least space (`allow_min_space`): the
  input pair's gate accesses on quad1, two groups of two via1s, hold their
  second cuts only so, which the lowering's passes before that step drew without
  a statement (the 4 pairs of "Relaxed metal space"); without it the solve keeps
  them one cut each, and the diagram states it too;
- two cuts at each of the 244 vias whose cuts the solve chooses, as it stood
  them with every via open before the rows' latch-up distance was a step of the
  solve's, 82 along x and 162 along y (`ALONG_X`, `ALONG_Y`, `two_cuts`), so
  that it decides none of them.

Since then the solve holds the rows to DF.14's 20 µm from their taps, which
their space to the n-wells, 5.7 µm in the cell, allows, where it read LU.4's 15
µm before, at the rows' least (decisions/rows.md, "As a lowering spreads the
rows, ..."). Open, it then takes 21 of the 244 vias the other way, 71 along x
and 173 along y, and draws the cell 1.775 µm taller, 3871 rather than 3798 µm²,
with 120 of its landings left without an end pad rather than 108, its worst tap
distance 0.86 of 20 µm rather than 0.75, and its systematic offset and its mean
offset's 95 % bound, which it accepts, each 2 µV worse after layout. The
picture's layout kept the rooms that its solve chose before, which drew the cell
as it was. The diagram states none of them: its cell, 40.74 × 93.715 µm, is
smaller than either, and without them the sign-off accepts no single cut beyond
those that it states, the electromigration test's worst is 0.93 of its limit as
before, and the symmetry and matching tests meet and fall short of the same
rules; its landings without an end pad are 88, where the picture's were 68 (The
stick diagram, above).

Measured on gf180mcuD in one process, the CPU time of the layout's draw, the
lowering counting each connection by its vias' rooms, with the pads' line ends:

|  | Every via open | Every via stated |
| -- | -- | -- |
| Draw | 77.8 s | 46.7 s |
| Cell | 40.74 × 95.01 µm | 40.74 × 93.235 µm |
| End pads left out | 120 | 108 |
| Single cuts beyond those stated | 0 | 0 |

Open, the solve stays within the lowering's work limits; the statement keeps the
smaller cell and draws it in 0.6 of the time. Without the statement of least
spaces, the solve keeps the four via1s one cut each, past the parameters'
statements, which the redundant cuts' check would fail.

The lowering keeps the room of DMF.5's end pads at its vias' cuts on `m2` and up
([decisions](../../docs/internal/decisions/routing.md#routing-statements), "The
lowering keeps the room of the end pad ..."). The diagram states `no_end_pads`
at the ends of `f1`'s and `f2`'s `m2` collectors that face each other
(`at = [f1_end, f2_end]`), as the picture's layout did at its vias: their
collectors end facing each other between the NMOS cascodes' contacts, whose
native pin windows fix the collectors' end vias, with no room for either end's
pad; G13 found none there before either.

## Matching

The schematic's matched groups (`intents` in `folded_cascode.schi`; see
"Matching helpers and overrides" in
[intents.md](../../docs/intents.md#matching-helpers-and-overrides) and "Blocks
declare their groups at the levels their targets ask for" in
[decisions/blocks.md](../../docs/internal/decisions/blocks.md)):

- the input pair M1 and M2, the sinks M3 and M4 and the mirror M9 and M10,
  precise: the offset is theirs (on sky130A, at 3 sigma, the input pair's
  mismatch gives 5.2 mV, the mirror's 4.6 mV and the sinks' 3.3 mV; see "The
  picture wanted"), and the spec holds it to 1 % of the full scale;
- the sinks with their diode, MB1, M3 and M4, moderate: each sink is
  `sink_ratio` units of MB1, a ratio that sets the sinks' current against the
  tail's (see Design, "Tail and sinks of the same current"), and the layout puts
  MB1 at the sinks' centroid along x, in the same orientation, at the ends of
  the lower sink row, where the sinks' dummies would be;
- the tail's side of that balance, MB1 and MB2, and MB3 and M0, moderate too:
  MB2, a copy of MB1, feeds the tail's diode MB3, and M0 is `tail_ratio` units
  of MB3, so the tail's current is `ibias` times MB2's ratio to MB1 times M0's
  to MB3, and an error in either ratio moves it against the sinks' as an error
  between MB1 and the sinks does;
- the cascodes M5 and M6, and M7 and M8, minimal: their mismatch gives less than
  0.3 mV of the offset on sky130A;
- the cascodes' bias mirrors, MB1 and MB6 (MB6 feeds the PMOS cascodes' bias,
  `bpc`) and MB3 and MB4 (MB4 feeds the NMOS cascodes', `bnc`), minimal: each
  sets a bias that both sides' cascodes share, so its error moves both sides
  alike.

The sinks are in two groups, at two levels: they match each other precisely, and
their diode moderately. MB1 is in three groups and MB3 in two: moderately with
what sets the sinks' and the tail's currents (MB1 with the sinks and with MB2,
MB3 with M0), and minimally with the cascodes' bias (MB1 with MB6, MB3 with
MB4).

What the layout meets (`:folded_cascode_gf180mcuD_matching`; the rules each
group falls short of are those that `known_violation` in its exceptions file
lists):

| Group | Level | Meets | Falls short of |
| -- | -- | -- | -- |
| M1, M2 | precise | minimal | dummies, no unrelated conductors (13.7 % of each one's gate area, under `m3` of `ibias`, `vdd` and `vss`) |
| M3, M4 | precise | minimal | dummies, no unrelated conductors (9.05 %, under `m3` of `bp`, `inn`, `inp`, `out`, `vdd` and `x`, and `m2` of `f2` over M3's and of `f1` over M4's) |
| M9, M10 | precise | minimal | dummies, no unrelated conductors (12.1 % each, under `m3` of `ibias` and `vss`) |
| MB1, M3, M4 | moderate | minimal | interdigitation (centroids 3.93 µm apart along y, 0.50 of the group's extent there, 7.87 µm), dummies, same diffusion lengths (174 % apart), same metal (15.0 % of each sink's gate area, none of MB1's), same wiring (on `vss`, MB1's sources 8.33 ohms a finger against the sinks' 5.52, 33.7 % apart; on `ibias`, 29.4 % in the picture's layout) |
| MB1, MB2 | moderate | minimal | interdigitation (centroids 14.4 µm apart along y, all of the group's extent there), dummies, same diffusion lengths (29.8 % apart), same wiring (on `vss`, MB1's 8.33 ohms a finger against MB2's 6.52, 21.7 %; on `ibias`, 14.1 % in the picture's layout) |
| MB3, M0 | moderate | minimal | dummies, same diffusion lengths (139 % apart), same wiring (on `vdd`, MB3's sources 7.13 ohms a finger against M0's 5.79, 18.8 %) |
| M5, M6; M7, M8 | minimal | minimal |  |
| MB1, MB6; MB3, MB4 | minimal | minimal |  |

The three precise groups meet common centroid, dispersion, compactness and the
same well edges: the quads and the mirror's ABBA BAAB (finding 2) do what they
are drawn for. Their rows' end fingers have no dummies (finding 8): the layout
doesn't put the rows' dummies there (`row(..., dummies=1)`, step 6 of
[proposals/done/matching.md](../../docs/proposals/done/matching.md)). With a
dummy at each end of every row, the input pair, the sinks, their diode's group
and the mirror would meet the dummies rule, for a wider cell (8 % larger in the
rows engine's layout), and the rows that end on `bpc` and `ibias` would need
their dummies' gates routed to `vss`. And the ports' straps over the cell's
height run over their gates near the axis, and the columns that cross the sinks'
rows over theirs: in the diagram's layout, `m3` of `ibias`, `vdd` and `vss`
covers 13.7 % of each input's gate area, the supplies' straps 0.90 µm wide
(finding 6); of `bp`, `inn`, `inp`, `out`, `vdd` and `x`, with `m2` of `f1` and
`f2`, the folding nodes' collectors along the upper sink row, 9.05 % of each
sink's; and of `ibias` and `vss` 12.1 % of each of the mirror's members'. In the
picture's layout `x`'s and `out`'s columns crossed the input pair too, and
`bnc`'s the sinks: 18.5, 11.7 and 22.3 % of the input pair's, the sinks' and the
mirror's gate area at 0.56 µm long (Results), 17, 11.7 and 18.5 % at 0.5 µm, and
at 0.5 µm with the supplies at their least width 8.2, 7.3 and 11 %, against
14.7, 8.5 and 7.25 % in the rows engine's layout, whose folding nodes' columns
ran up over the quads to cross above the top row. The diagram could stand the
straps beside the rows and state the rows clear (`keep_clear(...)`, which it
checks), for a wider cell and pins that no parent asks for there; only another
diagram could try that, as this one draws the parameter file's sizes only, and
the spec after layout would have to show it worth it. So the layout allows other
nets' conductors over the three groups' gates (`allow_unrelated_conductors` in
`folded_cascode.stk`, with its exceptions file naming the shortfall), which the
lowering would otherwise keep off them within MP.10's 1 %: `vss`'s strap, 0.9 µm
wide, crosses the input pair's and the mirror's bands and fits between none of
their gates, so no layout of these rows keeps it off. The matching test measures
the groups as before, and the known violations record their shortfall. With
Ledare's estimate of gf180mcuD's stress, a dummy at each end of every row, or
two, measured by lengthening the end fingers' diffusion as they would, leave the
gains, the mean offset and the settling short after layout
([Results](#results)), so the layout draws none.

MB1's two fingers stand at the ends of the lower sink row, where the picture
wanted puts them, as the sinks' dummies and at their centroid along x. But both
are in one of the sinks' two rows, so MB1's centroid is 3.93 µm from the sinks'
along y, half the group's extent there, 7.87 µm; they end the row's diffusion,
so their stress term, 1/(SA + L/2) + 1/(SB + L/2), is 1.09 per µm against the
sinks' 0.212; the columns over the sinks' array cover 15.0 % of the sinks' gate
area and miss MB1, and the same share for MB1 can't hold
(`same_metal("MB1", "M3", "M4", coverage="equal")`, which the lowering refused
on the picture), as no column reaches MB1's gates, at the row's ends; and
nothing stands at the upper sink row's ends.

MB2 is in the NMOS cascodes' row with MB6, above the upper sink row and the tap
row over MB1's: at the lower sink row's ends beside MB1 they made the cell 48.1
µm wide rather than 40.7 µm (see "The picture drawn"). So the two are drawn
alike but placed apart: MB2's fingers share a run of diffusion with MB6's only,
3.4 µm long, which ends at MB2's drain beside MB8's narrower fingers (a stress
term of 1.47 per µm against MB1's 1.09). The tracks that join MB6's drain to
`bpc`'s column and MB2's to `bp`'s run inside the row's outline, over MB2's and
MB6's fingers, narrower than the row's widest, where the lowering put them over
14 % of MB2's gate area (`m2`) in the picture's layout before the statement,
with nothing over MB1's; the diagram states the same metal over the two kept off
their gates (`same_metal([part("MB1"), part("MB2")], coverage = "none")` in
`folded_cascode.stk`), so the lowering stands the tracks clear of MB2's
channels, at no cost of area, and the two meet the same metal. The tail's diode
MB3 is at M0's centroid, a finger at each end of the tail's row, in the same
orientation, so the two meet interdigitation and the current direction. But
MB3's fingers share runs of 2.52 µm with MB4's at the row's ends, which end at
MB3's drain beside M0's source (1.94 per µm against M0's 0.347). And MB3 has no
`m3` of its own: `bp`'s and `bnc`'s columns, which join MB3's and MB4's drains
at the row's ends, cross its gate, and the straps near the axis cross M0's.
Placed by wire length against MB3's drain contact, at 0.5 µm long they met the
same metal by that coincidence, 24.0 % of MB3's gate area against 23.3 % of M0's
(22.5 % with the supplies 0.84 µm wide, which fell short); at 0.56 µm, MP.9's
length (Results), MB3's gate grew away from its drain contact under `bnc`'s
column, which covered 0.24 µm of each finger's 0.56 µm, 42.9 % against 21.3 %
(M0's all `m3`: `vss`'s straps 8.04 %, `vdd`'s 5.65 %, `ibias`'s 2.38 %, `inn`'s
and `inp`'s 2.08 % each, `tail`'s columns 0.74 %, `x`'s and `out`'s 0.15 %
each). So the diagram states the same share of the two's gates under each metal
(`same_metal([part("MB3"), part("M0")], coverage = "equal")` in
`folded_cascode.stk`), and the lowering places the two columns for it: over 14.3
% of MB3's gate area against M0's 14.4 % in the diagram's layout (22.3 and 21.4
% in the picture's), at no area, where the user accepted more within the spec's
limit to follow GF180MCU's MP.5 (decisions/blocks.md, the folded cascode's
lengths). The same metal kept off both (`coverage="none"`) can't hold: the
supplies' straps, 0.9 µm wide, fit between none of M0's gates, and the layout
holds them over its row; in the picture's layout, wider straps (`supply_width`)
bring M0 to 29.6 % at most, at 1.43 µm, the widest that draws, for 3.8 % more
area, where matching MB3 would take about 2.3 µm, extrapolated linearly from 0.9
and 1.43 µm; and the tail's row reordered, MB3 at its ends, leaves it without
`m3`, 0 %.

After layout, the symmetry test (`:folded_cascode_gf180mcuD_symmetry`) compares
the groups' members by the parasitic rules of their levels, at the typical DC
state that the spec declares (`idle` in `folded_cascode.spec`: the output where
it idles, as its operating point's and offset's tests simulate the stage). The
same drops are within their limits, a tenth of two units' random offset scaled
to the members' fingers, the mirrors that set the currents nearest them: MB1's
and MB2's sources' mean potentials on `vss` are 151 µV apart (limit 257 µV; 199
µV in the rows engine's layout), MB3's and M0's on `vdd` 80.8 µV (limit 188 µV;
203 µV), and the sinks' and MB1's 67.4 µV (limit 189 µV; 193 µV); the input
pair's, the sinks' and the mirror's at most 0.05 µV. The wider supplies cut the
drops themselves to about a third (MB1's source 1.38 mV above `vss`'s pin, 3.61
mV in the rows engine's layout). MB1's and MB2's drops depend on how far the
lower sink row's ground track is from the substrate's tap: with the folding
nodes crossing between them, four tracks further apart, they were 267 µV apart,
past the limit. The mirror M9, M10 falls short of the same coupling, which
`known_violations` lists: `x`, the mirror's diode, is M7's drain, on M9's side,
and has no mirror image (M8's drain is `out`), so in the channel between the
mirror and the cascodes `x`'s track and column stand among `p1`'s, M9's drain's,
on the left, and `out`'s among `p2`'s on the right: M9's drain couples 0.808 fF
per finger to `x`, M10's 0.214 fF (limit 0.0181 fF; 0.520 and 0.252 fF in the
rows engine's layout). The input pair's and the sinks' coupling is left to the
symmetry test's pairs, which find them alike.

### Gradients

The spec's gradient test measures the offset, from the follower's operating
point with the output where it idles, at tt, 27 °C and the nominal supply, under
linear gradients across the die, each finger shifted by its place in the cell
(see "Gradients across the die" in
[writing_a_block.md](../../docs/writing_a_block.md#gradients-across-the-die)).
Of the rows drawn, and of rows with the mirror, the sinks and the input pair
plain mirrored pairs in the rows that their common centroids take
(`M9 M9 | M10 M10`; `M3 | M4` over `MB1 M3 | M4 MB1`; `M1 | M2` twice; scratch
code, 40.74 × 74.33 µm rather than 40.74 × 85.16 µm), each polarity's part along
x and along y, before / after layout, as the rows engine laid them out:

| Picture | Threshold: NMOS x, y | PMOS x, y | Worst (µm) | Current factor: NMOS x, y | PMOS x, y | Worst (µV per %/mm) |
| -- | -- | -- | -- | -- | -- | -- |
| Drawn | -0.095, -0.041 / -0.114, -0.042 | +0.085, +0.008 / +0.089, +0.008 | 0.188 / 0.211 | -0.096, -0.039 / -0.097, -0.040 | +0.097, +0.018 / +0.099, +0.018 | 0.202 / 0.206 |
| Plain | -32.51, -0.04 / -32.40, -0.04 | +18.36, +0.01 / +18.35, +0.01 | 50.9 / 50.7 | -34.48, -0.04 / -34.35, -0.04 | +19.75, +0.02 / +19.73, +0.02 | 54.2 / 54.1 |

- In the plain picture, the NMOS part is mostly the sinks': for the threshold,
  their centroids' distance times their transconductance over the pair's, and
  for the current factor, their distance times their current over the pair's
  transconductance, as for the low-offset OTA's load. The PMOS part is the
  pair's, its centroids' distance, and the mirror's, of the other sign. The
  common centroids cancel them to what the cascodes and the bias devices, each
  on its own side of the axis or on it, and the wiring leave: 0.2 µm, a 240th of
  the plain picture's.
- Against the limits, 165 µm and 1.65 mV per %/mm, the picture drawn takes 0.13
  % and 0.012 %, the plain one 31 % and 3.3 %. At 10 mV/mm the plain picture's
  offset is 0.51 mV, 9 % of the 5.54 mV of random offset at 3 sigma after the
  rows engine's layout; the drawn picture's 2 µV. For the plain picture to fail,
  a spec would have to assume more than 32 mV/mm.
- So the spec doesn't need the common centroids at the gradients that it
  assumes, though the plain picture comes nearest its limit of all the blocks'
  plain pictures but the low-offset OTA's. They stay: the input pair, the sinks
  and the mirror are precise (see Matching), which asks for common centroids,
  and they cost 11 µm of the cell's height.
- The picture, on the same rows, gives 0.201 / 0.207 µm and 0.215 / 0.206 µV per
  %/mm, before / after layout: the rows' fingers set what the common centroids
  cancel, and the wiring a few percent of it.
- The test takes 1 s before layout, sixteen operating points, and 2 s on the
  extracted netlist.

## Layout findings

Each finding says what is wrong, what it costs, what decision causes it, and
whether a different decision would be better for every block (engine-bug),
depends on the block's target (trade-off), depends on something the layout isn't
told (intent), or can't be said in a picture (picture-vocabulary). They were
first made on the rows engine's layout (main's rows engine as of 3f177eb), which
the picture replaced, and each says what the picture changed; the experiments
that they cite laid out the rows engine's picture with the block's sizes on
gf180mcuD, and with the closest sizes on sky130A, ran LVS, extracted it and
measured it: at tt, 27 °C and the nominal supply on gf180mcuD, and at ff, -40 °C
and 1.1 of the supply on sky130A, within 0.05° of the worst corner for the phase
margin, fs. "Without a net's wiring" means the extracted netlist with that net's
capacitances removed.

### 1. The common centroids' nets cross the axis, each pair on four tracks of its own

*Trade-off: where the nets cross the axis, and the cost of crossing.*

The three common centroids put `f1` and `f2`, `inp` and `inn`, and `p1` and `p2`
on both sides of the axis, so each pair crosses it on four tracks of its own.
The rows engine crossed all three in the channel above the top row: twelve
tracks, 7.3 µm of the cell's height on gf180mcuD, and the folding nodes'
terminals, in the input pair's, the sinks' and the NMOS cascodes' rows 26 to 60
µm below it, ran their four columns up past the PMOS cascodes and the mirror to
reach it, and so did the inputs'. No one channel is near all three pairs'
contacts, so the picture crosses each in the channel of its contacts (see "The
picture drawn"): the folding nodes have 26.6 fF of wiring rather than 33.6 fF,
the inputs 21.0 rather than 24.9 fF, `p1` and `p2` 13.8 rather than 16.0 fF, and
the cell is 6.1 % lower, with its supplies 0.90 µm wide (8.6 % with them at
their least width). The phase margin barely moves, 73.62° against 73.47° at its
worst condition: all of the folding nodes' wiring was worth 0.83° at tt.

The crossings cost wherever they are: four tracks per pair, and the two nets of
each pair beside each other on them, so that `f1` couples 3.83 fF to `f2` (4.18
fF in the rows engine's layout) against 0.51 fF in plain mirrored pairs, and
`inp` 1.97 fF to `inn` (1.94 fF) against 0.04 fF. With the same rows drawn as
plain mirrored pairs by the rows engine (`M9 | M10`, `M3 | M4` in both sink
rows, `M1 | M2` in both input rows), which cross nothing, the cell was 10.8 µm
shorter on gf180mcuD (74.33 against 85.16 µm) and each folding node had 22.8 fF
of wiring; on sky130A the plain pairs were worth 0.6° of phase margin (59.85°
against 59.25°), as the folding nodes' wiring cost 0.03° per fF there.

On gf180mcuD those plain pairs' phase margin was 0.9° lower (73.50° against
74.40° at tt) despite their shorter wiring: with every wiring capacitance
removed from both, the plain pairs were still 1.2° lower. It isn't the wiring's
resistance, but the substrate's under the NMOS sinks and cascodes: Magic's
extraction joins the NMOS transistors' bulk terminals to the rest of `vss`
through some 42 resistors of 9 to 190 ohms, in chains that put some bulk
terminals 2.3 kohms from the pin. Shorting those gave the plain pairs back 1.1°
and 0.7 dB of gain at the output's high end; in the quads, shorting them changed
nothing, as the quads put M3's and M4's fingers on the same bulk nodes, where
the plain pairs put each on nodes of its own, 1218 ohms from the pin on average
for M3 and 1032 ohms for M4: the extracted substrate isn't its own mirror image,
and the symmetry test doesn't compare it, as it is all `vss`, its own image. For
a block drawn as plain pairs this would be a finding of its own: its halves'
bodies see different resistances, which its symmetry test passes.

### 2. A mirrored pair is common-centroid in one mirrored row only as ABBA BAAB, and nothing says so

*Engine-bug: the error for a pair at its own mirrored places, and the docs.*

The obvious one-row common centroid for the mirror, `M9 M10 | M10 M9` (ABBA),
puts each transistor at its own mirrored places, so each would be its own mirror
image, a device on the axis like `M0 | M0`, which the mirrored pair (M9, M10)
forbids: "line 2: M10 is on the axis, but the schematic mirrors it with M9; line
2: M9 is on the axis, but the schematic mirrors it with M10". In one row, a pair
whose mirror image swaps the two halves has each half's centroid at the mirror
image of the other's, so it is common-centroid only with both centroids on the
axis, which takes four places per half: ABBA BAAB,
`M9 M10 M10 M9 | M10 M9 M9 M10`. Native placement draws that, as the rows engine
did, and the symmetry test passes (0 of 3958 parasitics differ on gf180mcuD, and
0 of 2951 in the rows engine's layout on sky130A). Refusing ABBA is right: it
would put all of M9 at the row's ends and all of M10 in the middle, and `p1` and
`p2` wouldn't be mirror images for the symmetry test to compare. And the error's
words are those of the rows' checks, which native placement shares: a device
that is its own mirror image is "on the axis" (decisions/rows.md, "A row's axis
mirrors the schematic's pairs"; `picture.images`, "the device itself if it is on
the axis"), as M9's centroid is, though its fingers are at the row's ends, which
is what a reader sees. What is missing is a way to the order that works: the
error doesn't point to ABBA BAAB; layout.md names common centroids only in
pointing to layout_coverage.md, whose entry for one row gives `M1 M2 | M2 M1`
for a row with an axis, the order refused here for a mirrored pair (the entry's
devices are each their own image); and decisions/rows.md shows one with an axis
only as a cross-coupled quad in two rows (the preamplifier's input pair). A
first draft of the rows engine's layout, written before layout_coverage.md, drew
the mirror as one: 10.1 µm taller on gf180mcuD (95.30 against 85.16 µm) and 7.2
µm on sky130A (91.86 against 84.67 µm), with the same phase margin (74.49°
against 74.40° at tt on gf180mcuD) and the same symmetry. An error that named
the four-place order where a mirrored pair is each its own image, and a line in
layout.md, would serve every block. Since this finding,
proposals/done/matching.md (commit 20cb9d1ee) names ABBA BAAB among the
arrangements of its precise level, and layout_coverage.md ("Techniques by name",
from concepts.md in Commit 91ebd1fa1) cites the finding as a reason to name
techniques rather than orders of places; both say where layout is to go, and the
error and layout.md still say nothing of it.

### 3. Wells span the cell, so the input pair's well is mostly not under the pair

*Trade-off: a well's width, for a well on a signal net, against its edges'
distance from the devices and its tap row's shielding.*

Each well, and the tap row in it, is as wide as the cell, which is as wide as
its widest row, in native placement as in the rows engine's: the input pair's
well is 40.7 × 14.5 µm under rows 26.3 µm wide on gf180mcuD (13.6 µm tall in the
rows engine's layout, as the picture's inputs cross below the pair, in the
well), and was 41.7 × 12.7 µm under rows 16.4 µm wide on sky130A. Its
capacitance to the substrate is on `tail`: 72.7 fF of `tail`'s 116.7 fF of
wiring on gf180mcuD (68.4 of 112.7 fF in the rows engine's layout), and 68.4 of
118.4 fF on sky130A. In the rows engine's layout with MB2 and MB6 at the sinks'
row's ends, the cell was 48.1 µm wide and `tail` had 81.7 fF to the substrate:
1.8 fF per µm of width, so a well as wide as its rows and their enclosure, about
26 µm, would have about 26 fF less, of the 68.4 fF. Here `tail` hardly matters:
without any of its wiring, the phase margin is 0.28° higher (0.59° on sky130A)
and the settling the same. But a well on a signal net is a parasitic of that
net, which grows with the cell's widest row however narrow the well's own rows
are; the width of a well on a supply makes no difference to the circuit.

A narrower well would give up two things. Its tap row would be as narrow (a
well's taps are in it), and decisions/rows.md ("Taps are rows") records that tap
rows span the cell so that they also shield rows from each other. Here that is
worth little: the input pair's tap row is on `tail`, which moves with the
inputs' common mode, and a `tap vss` row spanning the cell is directly below it.
And the well's edges would be nearer the devices, which the well-proximity
effect shifts: today the input rows end 7.95 µm inside the well's sides (±12.42
against ±20.37 µm); a well as wide as its rows and their enclosure would put
their end fingers 0.43 µm from its edge. The upper input row is already that
close to the well's top edge (25.67 against 26.10 µm), the lower 2.40 µm from
its bottom one; the quad cancels that, as each half has fingers in both rows,
but a block whose matched or ratioed devices aren't shared alike across a well's
edge would not. The gf180mcuD models set `wpemod=0` and `kvth0we=0`, so neither
the spec nor this finding can measure it. Which is worth more, the net's
capacitance or the edges' distance, depends on the block; a well on a signal net
that reached a chosen distance past its rows, rather than across the cell, would
let a block choose.

### 4. `x` and `out` run the whole height of the cell

*Intent: where a parent connects `out`, and which nets are aggressors and which
sensitive. The twins' columns are a trade-off that the rows engine's decisions
recorded, deleted with it in commit 6e86266a7.*

`out` is a port, so its pin is a strap over the cell's height, and `x`, its
twin, has a column that is its mirror image, as tall: both have terminals only
from the NMOS cascodes' channel up, so their columns run past the sinks' and the
input pair's rows only for the pin and its image. In the rows engine's layout
they were the inputs' pins' neighbours, 0.61 µm apart: `out` coupled 2.98 fF to
`inp`, the reference, and `x` 3.05 fF to `inn`, the virtual ground. The picture
stands `vss`'s straps between them (see "The picture drawn"): `out` couples 0.18
fF to `inp` and `x` 0.28 fF to `inn`. With the supplies' straps at their least
width and beside the axis, as the rows engine put them, the picture's `out`
stood at the least spacing from `inp` and coupled 3.80 fF to it.

In the stage, `out` steps by 1.65 V on gf180mcuD, 4.9 fC through the rows
engine's 2.98 fF. The bench holds `inp` at its reference with an ideal source,
so the spec doesn't see it; a reference sampled on 1 pF would move by 4.9 mV,
0.3 % of the step, and the output by twice that through the stage's noise gain,
0.6 % of its step: a gain error, as it scales with the step, which costs no
linearity while the coupling doesn't change with the voltage (wiring's doesn't),
but which depends on how a parent drives the reference. Through the picture's
0.18 fF it is 0.04 % of the step. On `inn` the same coupling is in parallel with
the 0.5 pF feedback capacitor, a fixed fraction of the stage's gain, whatever
drives the reference.

Cutting both columns back to their terminals' extent, with `out`'s pin over it,
took 4.94 fF off each of `x` and `out` in the rows engine's layout; the phase
margin at tt rose by 0.03°, as `x` gains what `out`, on the load, loses. So the
extension costs little now that it is shielded from the inputs. The rest of
`x`'s wiring is in its own rows, wherever the pin is; all of it, 24.4 fF, was
worth 0.53° of phase margin on gf180mcuD (23.9 fF in the rows engine's layout).
The twin rule keeps the inputs' surroundings symmetric, which the symmetry test
checks; what the layout isn't told is that a parent would be as well served by a
pin for `out` over its own rows, or at the cell's edge, away from the inputs,
and which input is the sensitive one.

### 5. Every pin is a strap near the axis

*Intent: where a parent wants the pins.*

All six ports' pins are straps over the cell's height within 4 µm of the axis on
gf180mcuD: `ibias` at ±0.28 µm, `vdd` at ±1.15 µm and `vss` at ±2.89 µm, each
0.90 µm wide, `inn` at -3.76 µm, `inp` at 3.76 µm and `out` at 2.02 µm. Every
port's pin is a strap over the cell's height, which a parent reaches with `m4`
anywhere along it (decisions/layout_library.md, "Pins are the ports of a block's
cell, on its edges' reach"), as the rows engine drew them; and the picture
stands them near the axis, where the rows engine's router put them, near the
middles of their nets' terminals, as it placed each column as near them as it
could (in rows centred on the axis, the middles of the ports' terminals are near
it), and where the picture's runs to them are short. A parent's supply straps
along the top and bottom cross the supplies' straps anyway, so for them this
costs nothing. But a parent that wants the inputs at one edge and the output at
the other brings its `m4` wires over the cell to the middle fifth of its width,
across the other nets' straps; a picture could stand the pins at the cell's
edges, which would lengthen the inputs' and the output's runs, for a parent that
no block is yet.

### 6. The supplies are as wide as one strap's current and its vias ask

*Intent: the layout isn't told the currents; the parameters state the width.*

The sinks carry 480 µA on gf180mcuD to `vss`, the tail and the mirror as much
from `vdd`, and each supply has two straps, its own image. The lower sink row's
sources, 240 µA, reach `vss` through a track in the channel below them, as the
row is turned to put its sources and the folding nodes on the side of the input
pair, away from the substrate tap row above it; the mirror's sources, 240 µA,
likewise reach `vdd` through a track in the channel below it. The most is in the
supplies' straps, which are their pins: everything the cell draws, up to 557 µA
(at ff, 125 °C and 1.1 of the supply; the bias current's included, which leaves
by `vss`), goes through the two `vss` straps to wherever a parent joins them,
and as much less the bias current, 537 µA, through the two `vdd` straps. Joined
at one height, each strap carries about half of it; joined on one only, all of
it, and that strap's vias carry what each rail and track collects from both
sides of the axis: up to about 280 µA where it lands on the tail's supply rail
(`vdd_bot`) and the upper sinks' (`vss_sink`), and 240 µA where the tracks that
collect the mirror's sources and the lower sink row's meet it.

GF180MCU's design manual (section 14.2) allows 0.67 mA per µm of metal width at
125 °C, the spec's hottest condition, and 0.18 mA per via. The rows engine drew
every wire at its least width, so its supplies' 0.28 µm columns carried 1.0 mA
per µm joined at both, and 2.0 joined at one: a design error that neither DRC
nor the spec checks, and that nothing else in Ledare checked then. The
parameters now state the width of `vdd`'s and `vss`'s wires from `m2` up
(`supply_width`, `min_width(...)` in the diagram), 0.90 µm: 557 µA through one
strap is 0.62 mA per µm, which 0.831 µm would hold, and its vias need two cuts
at each level, 0.36 mA. Where wide wires meet, a via is an array that fills the
narrowest of them, and two 0.26 µm cuts 0.26 µm apart, in pads 0.06 µm beyond
them, need 0.90 µm: so the straps land on the rails on 2 cuts from `m1` to `m2`
and 4 from `m2` to `m3`, and meet the tracks on 4. At 0.84 µm, which the straps'
current alone asks, each of those vias was one cut, up to 1.6 times the limit,
and rails stated taller (`rail_widths`, tried at 0.84 to 1.0 µm) left them one
cut, the strap being the narrower. The rails stay at their least height, 0.38
µm: along a rail runs at most a side's current, about 140 µA, 0.37 mA per µm.
The width sizes the two tracks that collect sources too, which carry about 120
µA each way and needed it only for their vias, as a width is stated on nets. The
electromigration test (`:folded_cascode_gf180mcuD_electromigration`) now
measures it, at 125 °C, every MOSFET corner with every passive corner and 0.9 to
1.1 of the supply, at the DC state that the spec declares (`idle`) and over its
slewing (below), with the current split over the drawn metal: at worst, at ff
and 1.1 of the supply, a `vss` strap joined at one end carries 0.621 mA per µm
on average over the slewing, 0.93 of the limit (0.619, 0.92, at `idle` before
step 8c), and a `vdd` strap's landing on the bottom rail 0.164 mA a cut on its
two `via1`s, 0.91; the tail's `m3` column, at its least width, 0.70, its 265 µA
3.9 % more than at tt and the nominal supply. Those are of the schematic. After
layout, which the test simulates since 2026-12, the `vss` strap carries the most
at `idle`, 0.662 mA per µm at ff and 1.1 of the supply, 0.99 of the limit.

Its inputs are a differential pair (`M1`/`M2` mirrored), so the spec says which
of its hooks hold each input above the other (decisions/specs.md, "A block with
a differential pair at its inputs declares its steered states, ..."): `slewing`,
the stage stepping across the output's range every phase, 50 ns, up and down in
turn, as the settling test steps it, without pause, which holds each input above
the other in turn (`@activity(steered=("inp", "inn"))`), in steps of a 200th of
a phase, whose figures were within 0.01 of a 1000th's. While it slews, the 240
µA tail runs through one side of the pair, each in turn, and the output's branch
charges the load; over the period, by whose average the limits hold a current,
each side carries its balanced current: the folding nodes', the mirror's and the
output's `via2`s stay at 0.62 and their `m3` at 0.59 to 0.63. Held apart, open
loop, a loop saturated for good, which the stage's input range keeps it from,
the mirror's diode side, f1, p1 and x, carries the whole 240 µA for good: their
one-cut `via2`s at 1.30 of the limit and their 0.28 µm `m2` and `m3` at 1.24,
which would need wider wires for a state that its use doesn't hold, so the spec
declares the slewing. Its 15 transients take 5.2 s of action time; the test
solves every time of the period, 54 s at a load of 7 to 14 and 67 to 77 s at a
suite's load near 40, so its size is medium (BUILD.bazel).

The widths cut the supplies' drops to a third: MB1's source stands 1.22 mV above
`vss`'s pin, 3.61 mV in the rows engine's layout, at the operating point. The
spec hardly sees them, as before: the supply current is the same within 0.1 µA.
They cost 2.11 µm of the cell's height (79.93 rather than 77.82 µm at the least
widths, before step 8c's metal around the matched contacts), 19 lowerings to
draw rather than 13, and the straps' metal over the quads' and the mirror's
gates (see Matching).

### 7. Rows can't be beside each other, and a device can't be on one side

*Picture-vocabulary: one centred picture per cell; mirrored places.*

The bias branches' seven transistors (MB2 and MB4 to MB9) carry DC only and
match nothing across the axis; the place for them is beside the core. A
picture's rows, as the rows engine's were, are all centred on the axis, one
above the other, so they go into the core's rows, at both ends, each split in
two places: a device in a mirrored row can't be in one place off the axis, and a
single finger can't be split, so every bias device has two fingers.

That costs no area here. The cell is as wide as its widest row, the lower sink
row, 39.9 µm on gf180mcuD, whose ends are MB1's, as in the wanted picture; the
other bias devices are in rows that are 24.2 to 30.2 µm wide with them (the PMOS
and NMOS cascodes' and the tail's), and none of them makes its row taller than
the core's devices do: the PMOS cascodes' row is 8 µm tall for M7's fingers, the
NMOS cascodes' 6 µm for M5's, the tail's 8 µm for M0's. Beside the rows, they
would leave the cell as it is. Diffusion covers 34 % of it because the rows,
16.7 to 39.9 µm wide, are centred in one column, and the wells and tap rows span
the cell (finding 3). Which rows the bias devices go to still matters: with MB2
and MB6 at the sinks' row's ends with MB1, the rows engine's cell was 48.1 µm
wide on gf180mcuD; in the NMOS cascodes' row, 40.7 µm.

What it does cost is the two fingers each, and bias nets routed through the
core: `bnc`'s and `bp`'s columns run from MB4 and MB3 in the bottom row up to
the NMOS cascodes' row. The rows engine stood them near the axis, beside the
inputs' pins, where `bnc` coupled 2.19 fF to each input, alike, so to their
common mode only; the picture stands them outside the input pair's row, at the
tail row's ends, where they couple 0.09 and 0.26 fF.

### 8. No dummies, and no ring

*Picture-vocabulary: a picture names only the schematic's devices, and taps only
as rows.*

The common centroids' end fingers are at the ends of their rows, where the
wanted picture had dummies; only the lower sink row has MB1 there, a copy of the
sinks' fingers. The ends are shared alike (each half of the input pair has one
place at an end of each of its rows, each half of the mirror one at an end of
its row, and each half of the sinks one at an end of the upper sink row), but
they are ends. The input pair's well has a tap row below it and none above,
where a ring would close it. Dummies had to be schematic devices, tied off,
which LVS and the simulations would then see. Since step 6 of
[proposals/done/matching.md](../../docs/proposals/done/matching.md) a row states
dummies at its ends (`row(..., dummies=1)`), which the layout reports for LVS
and the schematic doesn't have. Since
[proposals/done/diffusion_stress.md](../../docs/proposals/done/diffusion_stress.md)
each extracted finger carries its SA and SB, which Ledare's estimate of
gf180mcuD's stress reads, so the post-layout spec sees the ends: a dummy at each
row's end, or two, leave it short (see [Results](#results)), and the layout
draws none.

## Results

Before and after layout on gf180mcuD, the worst case over each test's
conditions, with the input pair, the mirror and the tail's group 0.56 µm long,
twice GF180MCU's least, for its MP.9 (proposals/done/signoff.md, step 8b-4;
decided by the user, 2026-10-30), their widths kept, in the same cell:

|  | gf180mcuD | post-layout | Limit |
| -- | -- | -- | -- |
| DC gain, output at half the supply | 72.53 dB | 72.36 dB | 54.2 dB |
| DC gain, output at 0.25 of the supply | 64.94 dB | 64.66 dB | 54.2 dB |
| DC gain, output at 0.75 of the supply | 63.91 dB | 63.88 dB | 54.2 dB |
| Unity-gain frequency (2 pF) | 68.2 MHz | 67.7 MHz | 39.7 MHz |
| Phase margin | 75.2° | 73.4° | 60° |
| Settling, rising step | 38.3 ns | 37.6 ns | 50 ns |
| Settling, falling step | 41.0 ns | 41.5 ns | 50 ns |
| Supply current (560 µA) | 543.3 to 556.7 µA | 542.6 to 556.2 µA | ±20 %, at most 616 µA |
| Area | 3799 µm² |  | 4336 µm² |
| Offset without mismatch, at worst | -0.28 mV | -0.28 mV | ±1.65 mV |
| 3-sigma offset (50 samples; its 95 % bound) | 6.31 mV (7.59) | 6.26 mV (7.52) | 16.5 mV |
| Mean offset (its 95 % bound) | 0.38 mV (0.88) | 0.38 mV (0.87) | 1.65 mV |
| Offset per threshold gradient | 0.201 µm | 0.207 µm | 165 µm |
| Offset per current-factor gradient | 0.215 µV per %/mm | 0.206 µV per %/mm | 1.65 mV per %/mm |

At 0.5 µm long the unity-gain frequency was 72.8 MHz (72.2 MHz after layout),
the phase margin 75.3° (73.6°) and the falling step settled in 38.9 ns (39.2
ns). At 0.5 µm, at tt, 27 °C and the nominal supply, the gain was 75.3 dB (75.2
dB after layout), the unity-gain frequency 93.4 MHz (92.7 MHz), the phase margin
76.1° (74.5°), and the steps settled in 30.6 and 32.7 ns (30.0 and 32.8 ns). The
rows engine's layout, which the picture replaced, gave the same within 0.2 %
after layout but for the area (3469 µm²) and the offsets from mismatch (below).

The 3-sigma offsets before and after layout are of the same samples, each
device's values dealt by its identity, so they differ by what the layout does, 1
%. When ngspice drew them in Magic's order, which follows the geometry, the rows
engine's layout gave 5.54 mV and a mean of 0.001 mV over the same 50 samples,
the picture's 6.74 and 0.43 mV. Over 50 samples each 3-sigma estimate has a
standard error of 10 %, and each mean one of a 3-sigma estimate's sixth over
√50, about 0.3 mV; the spec holds their 95 % bounds to the limits. Over 800 of
ngspice's samples (scratch code, the same conditions) the schematic's and the
rows engine's layout's are 6.50 and 6.39 mV, ±2.5 %, so layout doesn't change
the spread.

The post-layout column is of the layout before each extracted finger had its
diffusion's stress. Since it has, by Ledare's rough estimate on gf180mcuD
(SKY130's coefficients against GF's own reference length;
proposals/done/diffusion_stress.md, "gf180mcuD's stress, by Ledare's estimate"),
seven figures fall short after layout, which the block lists as shortfalls
(`postlayout` in its exceptions file), so it is unfinished; no other block uses
it. Each is the worst over the test's conditions, then with a dummy at each end
of every row and with two, measured by lengthening the end fingers' diffusion as
they would, the layout otherwise as it is:

|  | Without the stress | With the estimate | 1 dummy | 2 dummies | Limit |
| -- | -- | -- | -- | -- | -- |
| DC gain, output at half the supply | 72.41 dB | 49.60 dB | 50.31 dB | 50.69 dB | 54.2 dB |
| DC gain, output at 0.25 of the supply | 64.72 dB | 49.88 dB | 48.60 dB | 48.61 dB | 54.2 dB |
| DC gain, output at 0.75 of the supply | 63.90 dB | 43.47 dB | 46.10 dB | 47.01 dB | 54.2 dB |
| Settling, rising step | 37.6 ns | 61.5 ns | 63.8 ns | 63.4 ns | 50 ns |
| Settling, falling step | 41.5 ns | 63.4 ns | 66.0 ns | 65.7 ns | 50 ns |
| Offset without mismatch, at worst | -0.28 mV | -2.08 mV | -1.85 mV | -1.75 mV | ±1.815 mV |
| Mean offset's 95 % bound | 0.87 mV | 2.12 mV | 2.01 mV | 1.95 mV | 1.65 mV |

The rest pass with the estimate: the unity-gain frequency 47.2 MHz, the phase
margin 77.2°, the supply current 601.6 µA, 2.3 % inside its 616 µA, the 3-sigma
offset's bound 10.42 mV, and the offsets per gradient 3.59 µm and 6.20 µV per
%/mm. The estimate raises each PMOS finger's |Vth| by up to 84 mV, by how far
its diffusion runs on each side, and lowers the NMOS fingers'; dummies at the
rows' ends lengthen the end fingers' diffusion alone, and bring only the offset
without mismatch within its limit, with two. How far these figures hold is
uncertain: the estimate extrapolates SKY130's coefficients to GF's process and,
against GF's reference, to diffusions tens of µm long
(decisions/pdks_and_tools.md, "gf180mcuD's diffusion's stress is Ledare's rough
estimate, ...").

## Sign-off

What a foundry's sign-off asks of the block, a line per check on each PDK, with
what checked it and what came of it, is in its sign-off table, which
`bazel run //blocks/folded_cascode:folded_cascode_signoff_table` prints
([Rendering the tables](../../docs/writing_a_block.md#rendering-the-tables)).

The block states no device aging-critical (`AgingCritical`,
[intents.md](../../docs/intents.md#aging-critical-devices)). The devices that a
reader would ask about are the bias stack's linear-region transistors, MB8 and
MB9, whose drive in their linear region, at the bias current that they carry,
sets the sinks' and the mirror's drain voltages, and so the output's gain at its
ends (see Design and the parameter file). What the use needs of them is that
gain, at least 54.2 dB at both ends, so that the converter's error stays within
half an LSB over the output's range (Spec). After layout, without the
diffusion's stress, the gain at the ends is 64.66 and 63.88 dB, about 9.7 dB
over the limit; with Ledare's estimate of the stress, 49.88 and 43.47 dB, short
of it ([Results](#results)). Before layout, MB8 more than a third narrower, its
drive weaker in proportion, raised the sinks' drains to 0.47 V and cost 5.4 dB
at the worst corner (59.9 against 65.3 dB). So the use doesn't need their drive
held as it is over the block's life; it needs the margin, which their sizes
give.
