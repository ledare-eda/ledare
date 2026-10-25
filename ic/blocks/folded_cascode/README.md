# Folded-cascode OTA

A single-stage operational transconductance amplifier with a single-ended
output, for the high-gain amplifier of a switched-capacitor stage: a PMOS
input pair (M1, M2) with a PMOS tail (M0) folds into NMOS current sinks
(M3, M4) at `f1` and `f2`, and NMOS cascodes (M5, M6) carry the rest of
the sinks' current up to a PMOS wide-swing cascode current mirror: PMOS
cascodes (M7, M8) over the mirror (M9, M10), whose gates are on `x`, the
drain of M7, so that the mirror turns the two sides' currents into one
output. `out` rises when `inp` rises above `inn`. The input pair's bulk is
its source, `tail`, so it sits in an n-well of its own.

The bias voltages come from one current fed into `ibias`, through the
NMOS diode MB1, whose gate is the sinks': MB2 copies it into the PMOS
diode MB3 (`bp`, the tail's gate), MB4 copies that into the NMOS cascodes'
bias, and MB6 copies MB1's into the PMOS cascodes' bias. Each cascode bias
is a low-voltage (Sooch) stack: a diode at the cascodes' current density
(MB5, `bnc`; MB7, `bpc`) over a transistor whose gate is on the same net
(MB8, MB9), which works in its linear region and sets how far the sinks'
drains (or the mirror's) sit from their supply (`nb`, `pb`). The ports are
`vdd`, `vss`, `inp`, `inn`, `out` and `ibias`.

* `folded_cascode.py`: the schematic. The mirror's diode is on one side,
  so the circuit isn't symmetric, but the input pair, the sinks, the
  cascodes and the mirror are mirrored pairs, which the layout mirrors;
  and its matched groups say how well each must match (see
  [Matching](#matching)).
* `folded_cascode_bench.py`: two testbenches. A follower whose feedback
  has a level shift, closed at DC through a large inductor and open for AC
  through a large capacitor, holds the output at a chosen level with the
  inputs at their own common mode: the offset and supply current
  (operating point) and the open-loop gain, unity-gain frequency and phase
  margin (AC) in one simulation. And the switched-capacitor stage itself,
  in its amplifying phase: a sampling capacitor into `inn`, a feedback
  capacitor to `out` and the load, stepped across the output's range and
  back, for the time each step takes to settle.
* `folded_cascode_layout.py`: the layout (see below).
* `folded_cascode_spec.py`: the requirements below, over corners,
  temperatures (-40, 27 and 125 °C) and supplies (0.9, 1 and 1.1 of the
  nominal one), the 3-sigma offset from mismatch over 50 Monte Carlo
  samples at the nominal condition, the offset per unit of a gradient
  across the die, and the cell's area.

The block has parameters for gf180mcuD only: on sky130A, no sizes that
were tried pass both the offset limit, over the spec's 50 samples, and
the phase margin after layout (see below). The parameter file says why
each size is what it is, with the numbers measured.

## Spec

The context: a sample-and-hold in front of the SAR ADC that the
[StrongARM](../strongarm), the [preamp](../preamp) and the capacitor
array ([cdac](../cdac)) are for, made from this amplifier, a sampling
capacitor and a feedback capacitor of 0.5 pF each, so that the feedback
factor β is about one half (less the input pair's capacitance). Its
output is the array's input, so the load is the array with its wiring:
1 pF on sky130A (the array is 0.64 pF) and 2 pF on gf180mcuD (1.74 pF).
The load is the requirements' `load`, the stage's load of
`ic/blocks/cdac/requirements/sar_adc.bzl`, which the array's requirements
take too: its spec holds the array's capacitance, with its top plate's to
`vss`, 100 fF below the load, for the wiring. The requirements of this
amplifier's alternative for the stage, the [Miller OTA](../miller_ota),
take it as well.
The converter is to resolve 8 bits, so the stage must be accurate to half
an LSB, 2^-9 of the full scale. The array has 5 bits so far, and the load
is the array as it is: the margins below are for that load only. An
8-bit array of the same units, binary-weighted as this one is, would be
eight times as large, 256 units: about 5.1 pF on sky130A and 14 pF on
gf180mcuD (whose 54.5 fF unit is the smallest the PDK allows), against
the 1 and 2 pF here. The unity-gain frequency, the phase margin and the
settling all depend on the load, and gf180mcuD's margins (72.8 against
39.7 MHz, 38.9 against 50 ns) wouldn't survive anything like that
without a smaller array (a split one, say) or more current.

* **DC gain, at least 54.2 dB, also at the ends of the output's range.**
  The stage's static error is 1/(Aβ) of the output's distance from where
  the amplifier idles, which is the middle of the output's range, so at
  most half the full scale over Aβ. A constant error is a gain error of
  the converter, which costs no linearity; what does is its change over
  the output's range, as the gain falls towards the ends. It stays within
  half an LSB if the gain is at least 2^8/β = 512 everywhere in the
  range: 54.2 dB, at the idle level and at both ends.
* **Settling within 50 ns.** A conversion takes two phases of 50 ns. In
  one, the stage amplifies and the array, its load, samples its output;
  in the other, the SAR converts on the array, in 10 periods of the
  StrongARM's clock on gf180mcuD (5 ns), while the stage samples the next
  input. That is 100 ns per conversion, 10 MS/s, the same on sky130A, and
  the stage settles within the phase in which the array is its load. The
  settling test steps the stage's output from the low end of its range to
  the high end and back, and measures how long each step takes to stay
  within half an LSB of where it ends.
* **Unity-gain frequency, at least 39.7 MHz, and phase margin, at least
  60°.** Settling linearly to 2^-9 takes ln(2^9) = 6.2 time constants of
  the closed loop, 1/(2π β f_u): with all 50 ns for it, f_u is at least
  39.7 MHz. That is with β = 0.5 and the load alone, which flatters the
  stage: in it, β is a little less, and the output also carries the
  feedback capacitor in series with the sampling capacitor and the input
  pair, at least 0.25 pF more (12 % of the load on gf180mcuD, 25 % on
  sky130A), so it settles more slowly than the open-loop test suggests.
  Slewing takes part of the time too; only the settling test sees both.
  The phase margin is measured at unity feedback, where it is the least;
  the stage, at β = 0.5, has more.
* **Output range: half the supply on gf180mcuD, 0.25 to 0.75 of it; 0.4
  of it on sky130A, 0.3 to 0.7.** The stage idles at half the supply.
  On sky130A, four transistors between the output and the supplies must
  stay in saturation in 0.9 × 1.8 V at 125 °C; see below.
* **Offset: at most 1 % of the full scale at 3 sigma** (2.6 LSB: 16.5 mV
  on gf180mcuD, 7.2 mV on sky130A), and a tenth of that without mismatch.
  An offset shifts every sample alike, an offset of the converter. The
  3 sigma is estimated from 50 Monte Carlo samples, whose standard
  deviation has a standard error of 1/√(2 × 49), 10 % of it: on
  gf180mcuD the schematic's 7.31 mV over the spec's 50 samples is
  6.50 mV over 800 (±2.5 %). The samples' mean is the offset without
  mismatch, known to their spread over √50, so it is at most the limit
  without mismatch plus three times the most spread that the 3-sigma
  limit allows, over √50: 4.0 mV on gf180mcuD.
* **Offset per unit of a gradient across the die: at most 165 µm and
  1.65 mV per %/mm.** The offset per unit of a linear gradient, of
  threshold and of current factor, worst over its direction, each
  polarity's own (`Gradients`), with the output where it idles, at the
  nominal condition: what the input pair's, the sinks' and the mirror's
  common centroids cancel, which Monte Carlo mismatch doesn't model. At
  the gradients that every spec assumes ([process.py](../process.py),
  10 mV/mm and 1 %/mm), the offset from each may be a tenth of the
  budget for the offset from mismatch, 16.5 mV on gf180mcuD, on top of
  the random offset, so both together add at most a fifth to it, as in
  every spec: 165 µm (µV of offset per mV/mm) and 1.65 mV per %/mm (see
  [Gradients](#gradients)).
* **Supply current: the bias current times 2 × `sink_ratio` + 4, within
  20 %**, which checks that the copies of the bias diode are current
  sources: the sinks carry all the current, the tail's included, the
  three bias branches one bias current each, and the bias current itself,
  which the bench draws from the supply.
* **Supply current: at most 616 µA**, at any condition: the 560 µA that
  settling and slewing need at these sizes (with sinks of 160 µA rather
  than 240 µA the stage settled too slowly; see the parameter file),
  within 10 %, as the OTAs' 30 µA is held to 33 µA. The check above says
  that the bias works, but a larger bias passes it; no README gives the
  converter a power budget to divide.
* **Area: at most a quarter more than the cell's when the limit was
  set**, 40.74 × 85.16 µm (3469 µm²): the stage is in front of the
  converter, but no floorplan places it. With 10 µA of bias rather than
  20 µA the supply current was 7.9 % less, but the sinks' rows made the
  cell 77.2 µm wide (see the parameter file): the limit makes such a
  variant pay for its area.

The inputs sit at a common mode of their own, the stage's virtual ground:
0.3 of the supply on gf180mcuD and 0.15 on sky130A. A PMOS pair works
with its inputs low, and its tail needs the room above: on sky130A, with
the sizes that came closest (below), at fs, -40 °C and 0.9 of the supply,
the pair's source-gate voltage is 1.17 V, so with the inputs at 0.15 of
1.62 V, 0.24 V, the tail is left 0.21 V. NMOS switches at a virtual
ground near ground conduct well.

These conditions and limits are the block's requirements
(`FoldedCascodeRequirements`), which the spec reads, with where each comes
from: what the SAR ADC states about the stage, the load, the 8 bits, the
50 ns, the 0.5 pF capacitors, the output's range on gf180mcuD, the offset
as fractions of it and the phase margin, is `SAR_ADC`'s
([sar_adc.bzl](../cdac/requirements/sar_adc.bzl)), which the Miller OTA
takes too, and the supply current and the area are in
`requirements/gf180mcuD.textproto`. The block has no sizes for sky130A,
so it has no requirements there; `SAR_ADC`'s range there is the Miller
OTA's, and the range above for sky130A is the README's alone. The least
gain and unity-gain frequency are derived from the requirements, and the
amplifier idles in the middle of the range. How the tests measure stays
in the spec: the conditions, the inputs' common mode, the supply current
within 20 % of the copies', the 50 samples, and the gradients' tenth of
the offset budget.

## Design

* **Bulk of the input pair on its source.** It removes the body effect
  from the pair's threshold, and the mismatch of its body-effect
  coefficient. On sky130A, at fs, -40 °C and 0.9 of the supply, the body
  effect would take 0.04 V of the tail's 0.21 V: with the bulk on `vdd`,
  the pair's source-gate voltage is 1.21 V rather than 1.17 V, and the
  tail is left 0.17 V. The cost is a well on `tail`: its capacitance to
  the substrate, 68.4 fF of `tail`'s 112.7 fF of wiring on gf180mcuD,
  and two tap rows to keep it from the supply's well (see Layout).
  Without any of `tail`'s wiring, the post-layout phase margin at tt is
  0.28° higher, and the settling the same.
* **Cascode biases that follow the sinks.** A single diode for each
  cascode bias, at four times the cascodes' current density, set the
  sinks' drains 0.11 V higher at ss and 125 °C than at tt on sky130A, as
  its overdrive grows with temperature, and left the output's low end
  37 dB of gain there. The Sooch stack's linear-region transistor scales
  with the diode's overdrive, as the sinks' saturation voltage does: the
  sinks' drains then move from 0.29 V (tt) to 0.23 V (fs, -40 °C) and
  0.35 V (ss, 125 °C) on gf180mcuD.
* **Tail and sinks of the same current.** While the pair slews, all the
  tail's current on one side, that side's folding node gets the tail's
  current and loses a sink's, so its cascode carries the difference, and
  the output slews at the smaller of the two currents, both ways, whatever
  their ratio. The supply carries the two sinks' current whatever the
  tail's, so equal currents slew fastest for the supply current: they are
  the smallest sinks for which the output slews at the whole tail
  current. At that point the steered side's cascode just turns off, and
  has to turn on again as the stage settles, which the settling test
  includes (each of its steps moves `inn` by 0.8 V at first on gf180mcuD,
  at tt, all the tail current into one side). Sinks larger than the
  tail, by 1.2 to 1.5 times as is usual, would keep the cascodes on, for
  more supply current.
* **Copies of the bias diodes.** The sinks and the tail are copies of
  MB1's and MB3's fingers (`sink_ratio`, `tail_ratio`), so that their
  currents don't depend on finger sizes.

## sky130A

The block has parameters for gf180mcuD only. On sky130A three limits pull
the sizes apart: the offset (7.2 mV at 3 sigma, 1 % of the 0.72 V full
scale) asks for larger devices, and for sinks and a mirror with less
transconductance per current; the phase margin at unity feedback (60°,
and about 3° more for the layout) asks for less capacitance on the
folding nodes and on `x`; and the gain at the output's ends (54.2 dB at
0.3 and 0.7 of 1.62 V, at 125 °C) asks for low drain-source voltages on
the sinks and the mirror. Against the 60.2 dB that the spec first asked
for (2^9/β, from the full scale rather than half of it), none of about
70 sets of sizes tried before layout met the three together. Against
54.2 dB, four rows of the table below do; laid out, the one with the
most phase margin to spare loses it. The closest sizes with 15 µA of
bias keep 60.16° after layout and fail only the offset: after layout,
7.63 mV over the spec's 50 samples, 6 % over the limit, but 7.02 mV over
800, 2.5 % under it, one standard error of that estimate. So no sizes
tried pass the spec after layout, but the nearest miss fails it through
its 50 samples, and is too close to the limit for 800 to tell for
certain (see below).

The sizes that the table below starts from, and that the findings' sky130A
layouts use, came closest against 60.2 dB; the README calls them the
closest sizes. They have 10 µA of bias, and the tail and each sink are 8
copies of their diodes, 80 µA:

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
bias_current { amperes: 10e-6 }
```

They meet every limit before layout but the offset: 7.84 mV at 3 sigma
over the spec's 50 samples (7.77 mV over 200), against 7.2 mV.
Quadrupling each group's area in turn apportions it: the input pair's
mismatch gives 5.2 mV, the mirror's 4.6 mV, the sinks' 3.3 mV and the
cascodes' less than 0.3 mV. Sweeping the sizes before layout (each line
changes the sizes above as it says; "sinks a × b µm" is each copy's
width and length, `n_bias`, in its two fingers; worst cases over the
conditions, or over those that limit them; offsets over 50 samples,
each with a standard error of 10 %):

| Change | 3-sigma offset | Phase margin | Gain at the output's ends |
|---|---|---|---|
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

The phase margin is worst at fs or ff, -40 °C and 1.1 of the supply, and
the gain at the output's ends at 125 °C and 0.9 of it, at a corner that
depends on the sizes: ff in 13 of the 29 rows that give it, fs in 11
(among them the closest sizes with 15 µA of bias), sf in 4 and ss in 1.
Larger input pairs cost the phase margin most (4° from 80 to 120 µm
wide), and longer ones barely lower the offset, as the pair's
transconductance falls (the unity-gain frequency by 12 % at 1 µm long)
and the mirror's and the sinks' parts of the offset, referred to it,
grow. Sinks in strong inversion (8 × 4 µm copies: the same area, about
half the transconductance) take the offset from 7.84 to 7.17 mV and half
their drains' capacitance off the folding nodes, but their drains sit at
MB8's drain-source voltage, which the Sooch stack moves with
temperature, and no width of MB8 suits both ends: 2 µm wide, 0.16 V at
fs and -40 °C, which leaves the sinks in their linear region, the phase
margin 59.9° and the gain at the output's ends 52.4 dB; 1 µm wide,
0.43 V at ss and 125 °C, which leaves the NMOS cascodes too little at
the output's low end, 0.49 V (40.9 dB); 1.4 µm wide, with the input
80 × 1 µm, 0.20 to 0.33 V, which meets the offset (6.83 mV), the phase
margin (61.8°) and the gain (56.2 dB) before layout. With a longer
mirror as well, the offset is 5.76 mV, but the phase margin 57.9°. More
bias current gives these sinks more phase margin, but their saturation
voltage grows with it: at 12 and 15 µA the gain at the low end falls
below 54.2 dB, and a wider MB8, which lowers their drains, gives back
the phase margin without the gain.

Against 54.2 dB, four rows meet the offset, the phase margin and the
gain before layout together: the mirror 24 × 0.5 µm with the input
120 × 0.75 µm and the PMOS cascodes 48 µm wide, with their bias diode
MB7 12 µm wide, at their current density (7.06 mV, 60.1°, 59.7 dB;
with MB7 at its 20 µm, the phase margin is 59.97°), the input 80 × 1 µm
with the sinks 8 × 4 µm and MB8 1.4 µm wide (6.83 mV, 61.8°, 56.2 dB)
or 1.6 µm wide (6.85 mV, 61.0°, 54.6 dB, 0.4 dB to spare), and the
input 80 × 1 µm with the sinks 12 × 3 µm (7.13 mV, 60.1°, 58.0 dB).
Over 200 samples, the three that were measured again have
6.91 mV (sinks 8 × 4 µm, MB8 1.4 µm), 7.16 mV and 7.20 mV, each ±5 %;
the closest sizes 7.77 mV, and with 15 µA of bias, 7.55 mV, with and
without the input 80 × 0.75 µm. None has more than 1.8° of phase margin
to spare before layout, and the layout takes about 3°.

Laid out with the picture below, the closest sizes lose 3.26° of phase
margin at the worst corner (62.50° to 59.24° at fs, -40 °C and 1.1 of
the supply; at ff, 62.55° to 59.25°), 1.87° of it to the folding nodes'
wiring and 1.25° to `x`'s, so a layout needs about 63.5° before it.
Plain mirrored pairs rather than the quads gain 0.6° (finding 1). Two
others, laid out the same way in scratch code, the first measured at the
conditions that limit it, the second with the whole spec on its
extracted netlist, as the block's sweep checks a variant:

* The input 80 × 1 µm, the sinks 8 × 4 µm and MB8 1.4 µm wide (77.65 ×
  74.21 µm, as the sinks' 4 µm long fingers make their rows 77 µm wide):
  the phase margin falls by 2.69°, from 61.81° to 59.12° at ff, -40 °C
  and 1.1 of the supply, and the falling step, which took 50.03 ns before
  layout at ss, 125 °C and 0.9 of the supply, already over the 50 ns
  limit, takes 51.83 ns. The gain at the ends stays 55.9 dB or more.
* 15 µA of bias (41.65 × 84.67 µm, the closest sizes' cell): the phase
  margin falls by 3.46°, from 63.62° to 60.16° at ff, -40 °C and 1.1 of
  the supply (63.65° to 60.30° at fs); the gain at the output's high end
  from 56.30 to 55.72 dB at fs, 125 °C and 0.9 of the supply, and at its
  low end from 56.43 to 56.18 dB at sf; and the steps settle in 29.6 ns
  at most. They meet every limit after layout but the offset: 7.63 mV
  over the spec's 50 samples (7.57 mV before layout), 6 % over the
  limit, so the spec fails them. Over 800 samples, ±2.5 %, it is
  7.02 mV after layout, 2.5 % under the limit, and 7.33 mV before, 1.8 %
  over it: 1.2 combined standard errors apart, which other random values
  explain, as extraction gives every finger a device of its own (as on
  gf180mcuD, under Matching).

What would make room: a supply above 1.8 V (SKY130's thick-oxide
devices, which rows don't draw), a stage that removes its own offset (a
switched-capacitor stage can sample it on its capacitors and subtract
it), or a converter that calibrates its offset, so that this limit could
be looser; or a wider output range, whose full scale sets the offset
limit (below).

On sky130A the spec keeps its own limits, derived as above: the 1 pF
load, an output range of 0.4 of the supply (0.3 to 0.7), the inputs at
0.15 of it, and a full scale of 0.72 V at 1.8 V. The range is what four
transistors in saturation between the output and the supplies leave at
0.9 × 1.8 V and 125 °C: with the closest sizes, the gain at 0.25 and
0.75 of the supply was 55.1 and 53.6 dB at ss and 125 °C, against 62.3
and 63.8 dB at 0.3 and 0.7. That was against 60.2 dB; against 54.2 dB,
0.25 to 0.75 of the supply would fail there only at its high end, by
0.6 dB, and its full scale, 0.9 V, would allow 9 mV of offset. No sizes
were tried for that range.

## Layout

### The picture wanted

Before trying the rows engine, from layout principles (Hastings, *The Art
of Analog Layout*):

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

* The input pair matters most to the offset, the mirror and the sinks
  next, and the cascodes hardly at all: on sky130A, at 3 sigma, the input
  pair's mismatch gives 5.2 mV of the offset, the mirror's 4.6 mV, the
  sinks' 3.3 mV and the cascodes' less than 0.3 mV (measured by
  quadrupling each group's area in turn). So each of the first three has
  a quarter of each half's fingers in each of four places around one
  centroid, so that a linear gradient in either direction changes both
  halves alike, with dummies at the ends of their rows so that no finger
  of either half is at an edge: the mirror in one row (its devices have
  the fewest fingers of the three, 8 each on gf180mcuD), in the order
  ABBA BAAB, whose mirror image swaps the two halves, and the sinks and
  the input pair as cross-coupled quads in two rows, as one row would be
  twice as wide as the others. The cascodes are only mirrored.
* Each diode is at the centroid of its copies, in the same orientation:
  the sinks' diode MB1 at the ends of the sinks' row, one finger each
  side, where its fingers, of the sinks' width and length, also stand
  where the sinks' dummies would.
* The folding nodes `f1` and `f2` set the second pole: the input pair's
  drains, the sinks and the NMOS cascodes are next to each other, so that
  the nodes are short, and where they cross the axis, they cross there.
* `out` is the aggressor: it steps by 0.72 V (sky130A) and 1.65 V
  (gf180mcuD). The inputs are the sensitive nets: `inn` is the stage's
  virtual ground and `inp` its reference. `out`'s wiring keeps away from
  them, and the inputs' pins are at one edge of the cell and the output's
  at the other.
* The input pair's well is no larger than the pair, as its capacitance to
  the substrate is on `tail`.
* The supplies' wiring is as wide as its currents need: the sinks carry
  twice the tail current to `vss`.
* The bias branches carry no signal and match nothing across the axis, so
  they stay out of the core's rows, beside them.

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

* **No dummies.** A picture named the schematic's devices, and the
  schematic has none. MB1's fingers at the ends of the lower sink row are
  the only ones that stand where dummies would. A row can now state
  dummies at its ends (`row(..., dummies=1)`), which the layout doesn't
  choose yet (Matching).
* **No ring.** A picture has no taps beside rows: the input pair's well
  has its tap row below it and the lower sink row directly above it.
* **The bias branches are in the core's rows.** A picture's rows are
  centred one above the other, with no rows beside them, so every bias
  device is in a row of the core. And a mirrored row has its devices at
  mirrored places, so a device in one is split either side of the axis
  (`M0 | M0`): every bias device has two fingers (`fingers: 2` in the
  parameter file), one at each end of a row: MB7 and MB9 with the PMOS
  cascodes, MB5 and MB8 with the NMOS cascodes, MB3 and MB4 with the
  tail, MB1 with the sinks. MB2 and MB6, the copies of MB1 that feed the
  PMOS bias diodes, are in the NMOS cascodes' row, the narrowest NMOS row:
  at the sinks' row's ends with MB1 they made that row 47.2 µm wide and
  the cell 48.1 µm (gf180mcuD), rather than 40.7 µm.
* **Tap rows for the latch-up distance.** Without the tap rows between the
  PMOS and NMOS cascodes (`tap vdd`, `tap vss`), the PMOS cascodes are
  21.83 µm from their tap on gf180mcuD (20 µm allowed), and the NMOS
  cascodes 21.30 µm from theirs on sky130A (15 µm). The substrate tap row
  is between the sinks' rows rather than between the sinks and the input
  pair, which makes the cell 0.6 µm shorter on gf180mcuD; on sky130A,
  whose sinks have 8 µm wide fingers, the other place left the upper sink
  row 19.3 µm from it.

The mirror's row took two tries: the engine refuses the two-place
common centroid `M9 M10 | M10 M9`, and a first draft drew the mirror as a
cross-coupled quad in two rows instead, 10.1 µm taller; the four places
of ABBA BAAB draw (finding 2). Everything else the engine drew as wanted,
with these consequences, which the findings below go through: `f1`, `f2`,
`inp`, `inn`, `p1` and `p2` cross the axis above the top row, the wells
and tap rows span the cell, the pins are columns beside the axis, and
every wire is of the minimum width.

### Critique

The layout is 40.74 × 85.16 µm on gf180mcuD, and passes DRC, LVS and the
symmetry test. Its plan (`layout.describe()`, most columns left out):

```text
    tracks: p1(X) p2(X) | p1(X) p2(X) | p1(X) p2(X) | p1(X) p2(X) | inn(X) inp(X) | ...
            ... | inn(X) inp(X) | f1(X) f2(X) | f1(X) f2(X) | f1(X) f2(X) | f1(X) f2(X)
ntap vdd
    tracks: out x
pmos M9x2 M10x2 M10x2 M9x2 | mirrored (sources and drains down)
    tracks: p1(R) p2(L) | vdd | p1(L) p2(R) | out x | bpc | pb
pmos MB9x1 MB7x1 M7x8 | mirrored (sources and drains up)
    tracks: bpc
ntap vdd
ptap vss
    tracks: out x | bnc | f1(L) f2(R) | nb | bp | bpc
nmos MB6x1 MB2x1 MB8x1 MB5x1 M5x4 | mirrored (sources and drains up)
    tracks: bnc | ibias
nmos M3x6 M4x6 | mirrored (sources and drains down)
    tracks: f1(R) f2(L) | f1(L) f2(R)
ptap vss
    tracks: ibias
nmos MB1x1 M4x6 M3x6 | mirrored (sources and drains down)
    tracks: vss | f1(L) f2(R) | f1(R) f2(L) | tail | ibias
pmos M1x6 M2x6 | mirrored (sources and drains up)
    tracks: inn(L) inn(R) inp(L) inp(R) | f1(L) f1(R) f2(L) f2(R) | tail
pmos M2x6 M1x6 | mirrored (sources and drains up)
    tracks: inn(R) inp(L) | inn(L) inp(R)
ntap tail
ptap vss
    tracks: bp
pmos MB4x1 MB3x1 M0x12 | mirrored (sources and drains down)
    tracks: tail | bp | bnc
ntap vdd
column ibias at x = 0 um
column vdd at x = -0.56, 0.56 um
column vss at x = -1.12, 1.12 um
column inn(L) at x = -3.06 um
column inp(R) at x = 3.06 um
column out at x = 3.95 um
column x at x = -3.95 um
not mirrored: out, x; twins: out and x
```

The same picture with the sizes that came closest on sky130A (see
sky130A above) is 41.65 × 84.67 µm, and passes LVS and the symmetry test
too; its numbers below are from that layout, extracted in scratch code.

**Symmetry.** None of the 3962 (gf180mcuD) and 2951 (sky130A) parasitics
that the symmetry test compares differs from its mirror image's. It
doesn't compare `x` with `out`, which have no mirror images (the
mirror's gates are `x` on both sides), nor what they couple to: as
twins, their columns are mirror images, and `x` couples 3.05 fF to `inn`
where `out` couples 2.98 fF to `inp` on gf180mcuD (1.06 and 0.86 fF on
sky130A). It sees no gradient, which the common centroids are for (the
spec's gradient test does: see [Gradients](#gradients)), and no edges,
which dummies would be for (finding 8). Without mismatch, the
offset after layout is within 2 µV of the schematic's at tt and 27 °C.

**Matching.** The input pair, the sinks and the mirror each have each
half's fingers in four places around one centroid, in both directions
(the mirror's are all in one row). The ends are shared alike: each half
of the input pair has one place at a row's end in each of its rows, each
half of the mirror one at an end of its row (M9 the left, M10 the
right), and each half of the sinks one at an end of the upper sink row,
as MB1 stands at the lower one's ends. Each half has two places on each
side of the axis, so the two sides' mirrored orientation is shared alike
too. There are no dummies (finding 8). (The matching test measures
each of these, by each group's level: see [Matching](#matching).) The
cascodes are only mirrored, which costs little: on sky130A their
mismatch gives less than 0.3 mV of the 7.84 mV 3-sigma offset. On
gf180mcuD the 3-sigma offset over the spec's 50 samples is 7.31 mV
before layout and 5.54 mV after:
extraction gives every finger a device of its own, which draws other
random values than the schematic's devices. Each estimate has a standard
error of 10 %, so the two are 1.9 combined standard errors apart; over
800 samples they are 6.50 and 6.39 mV (±2.5 %), so layout doesn't change
the spread that the simulations can see (Monte Carlo sees no gradients;
the spec's gradient test does).

**Critical nets.** The folding nodes set the second pole, `x` and `p1`
the mirror's, the inputs the stage's feedback factor, and `out` carries
the load. Their wiring (the extracted netlist's capacitance from each net
to everything but its own devices), and what removing it does to the
post-layout phase margin at tt and 27 °C on gf180mcuD and at ff, -40 °C
and 1.1 of the supply on sky130A (within 0.05° of the worst corner, fs,
before layout and 0.01° after):

| Net | gf180mcuD | Phase margin without it | sky130A | Phase margin without it |
|---|---|---|---|---|
| `f1`, `f2` | 33.6 fF | +0.83° | 61.2 fF | +1.87° |
| `x` | 23.9 fF | +0.53° | 40.8 fF | +1.25° |
| `p1`, `p2` | 16.0 fF | +0.21° | 22.6 fF | +0.61° |
| `out` | 15.1 fF | -0.21° | 28.6 fF | -0.59° |
| `inp`, `inn` | 24.9 fF | +0.07°, settling 0.35 to 0.45 ns shorter | 33.1 fF | +0.49° |
| `tail` | 112.7 fF, 68.4 fF of it to `vss`, mostly the well's | +0.28° | 118.4 fF, 68.4 fF to `vss` | +0.59° |
| every wire's resistance | | +0.46° | | +0.31° |

On gf180mcuD, at tt and 27 °C, the phase margin falls from 76.08° to
74.40° after layout, the unity-gain frequency by 0.8 %, the gain by
0.2 dB; the worst cases over the conditions are under Results. On
sky130A the phase margin falls by 3.30° at ff, -40 °C and 1.1 of the
supply, from 62.55° to 59.25°, and by 3.26° at fs, the worst corner,
from 62.50° to 59.24°, below the 60° limit: of that, the folding nodes'
wiring takes 1.87° and `x`'s 1.25° (at ff). The sinks are twice as wide
and long there, and `f1` has 11.9 fF of wiring to their gates, `ibias`
(3.8 fF on gf180mcuD). `out`'s wiring adds to the load, which helps the
phase margin.

**Aggressors.** There is no clock; the aggressor is `out`, and its pin
runs beside `inp`'s on gf180mcuD (finding 4).

**Current.** Every wire is of the minimum width; the spec doesn't see it
(finding 6).

**Area.** On gf180mcuD the rows are 16.7 (the mirror's) to 39.9 µm (the
lower sink row) wide, the cell is as wide as the widest, and diffusion
covers 32 % of it; the crossings above the top row take 7.3 µm of its
height. Aspect ratio 2.1. On sky130A the rows are 12.7 to 41.3 µm wide,
diffusion covers 36 %, and the crossings take 5.6 µm. See findings 1
and 3; finding 7 explains why the bias devices aren't the cause.

**Pins.** All within 4 µm of the axis on gf180mcuD (finding 5).

## Matching

The schematic's matched groups (`intents=` in `folded_cascode.py`; see
"Symmetry and matching" in [concepts.md](../../ledare/docs/concepts.md)):

* the input pair M1 and M2, the sinks M3 and M4 and the mirror M9 and
  M10, precise: the offset is theirs (on sky130A, at 3 sigma, the input
  pair's mismatch gives 5.2 mV, the mirror's 4.6 mV and the sinks'
  3.3 mV; see "The picture wanted"), and the spec holds it to 1 % of the
  full scale;
* the sinks with their diode, MB1, M3 and M4, moderate: each sink is
  `sink_ratio` units of MB1, a ratio that sets the sinks' current against
  the tail's (see Design, "Tail and sinks of the same current"), and the
  picture puts MB1 at the sinks' centroid along x, in the same
  orientation, at the ends of the lower sink row, where the sinks'
  dummies would be;
* the tail's side of that balance, MB1 and MB2, and MB3 and M0, moderate
  too: MB2, a copy of MB1, feeds the tail's diode MB3, and M0 is
  `tail_ratio` units of MB3, so the tail's current is `ibias` times MB2's
  ratio to MB1 times M0's to MB3, and an error in either ratio moves it
  against the sinks' as an error between MB1 and the sinks does;
* the cascodes M5 and M6, and M7 and M8, minimal: their mismatch gives
  less than 0.3 mV of the offset on sky130A;
* the cascodes' bias mirrors, MB1 and MB6 (MB6 feeds the PMOS cascodes'
  bias, `bpc`) and MB3 and MB4 (MB4 feeds the NMOS cascodes', `bnc`),
  minimal: each sets a bias that both sides' cascodes share, so its error
  moves both sides alike.

The sinks are in two groups, at two levels: they match each other
precisely, and their diode moderately. MB1 is in three groups and MB3
in two: moderately with what sets the sinks' and the tail's currents
(MB1 with the sinks and with MB2, MB3 with M0), and minimally with the
cascodes' bias (MB1 with MB6, MB3 with MB4).

What the layout meets (`:folded_cascode_gf180mcuD_matching`; the rules
each group falls short of are those that `known_mismatches` in
`BUILD.bazel` lists):

| Group | Level | Meets | Falls short of |
|---|---|---|---|
| M1, M2 | precise | minimal | dummies, no unrelated metal (14.7 % of each one's gate area) |
| M3, M4 | precise | minimal | dummies, no unrelated metal (8.5 %) |
| M9, M10 | precise | minimal | dummies, no unrelated metal (7.25 %) |
| MB1, M3, M4 | moderate | minimal | interdigitation (centroids 3.67 µm apart along y, 0.50 of the group's extent there), dummies, same diffusion lengths (174 % apart), same metal (12 % of each sink's gate area, none of MB1's) |
| MB1, MB2 | moderate | minimal | interdigitation (centroids 13.8 µm apart along y, all of the group's extent there), dummies, same diffusion lengths (29.8 % apart), same metal (19 % of MB2's gate area, none of MB1's) |
| MB3, M0 | moderate | minimal | dummies, same diffusion lengths (139 % apart), same metal (12.3 % of M0's gate area, none of MB3's) |
| M5, M6; M7, M8 | minimal | minimal | |
| MB1, MB6; MB3, MB4 | minimal | minimal | |

The three precise groups meet common centroid, dispersion, compactness
and the same well edges: the quads and the mirror's ABBA BAAB (finding
2) do what they are drawn for. Their rows' end fingers have no dummies
(finding 8): the layout doesn't put the rows' dummies there (`row(...,
dummies=1)`, step 6 of
[proposals/matching.md](../../ledare/docs/proposals/matching.md)). With a
dummy at each end of every row, the input pair, the sinks, their diode's
group and the mirror meet the dummies rule, but the cell is 8 % larger,
and the rows that end on `bpc` and `ibias` need their dummies' gates
routed to `vss`. And other nets' columns run over their gates: `bnc`'s,
`bp`'s, `vdd`'s, `out`'s, `x`'s and the other side's folding node's over
the input pair's and the sinks' (`out` is the aggressor, finding 4), and
mostly the other side's folding node's over the mirror's. Every port's
pin is a column over the whole cell. The layout doesn't put the quads in
groups whose columns are clear (proposals/groups.md's step 10): in a
scratch layout with the input pair, the sinks and the mirror each so
kept, the other nets' columns stand beside them and what crosses their
gates is their own nets' (the other side's folding node over the input
pair's and the sinks' other member, 2.0 and 1.17 % of the gate area,
the mirror's drains over its, 5.25 %), but the cell is 28 % larger,
4452 µm², past its area limit of 4336 µm²; a parameter and a sweep after
layout would have to show it worth it.

MB1's two fingers stand at the ends of the lower sink row, where the
picture wanted puts them, as the sinks' dummies and at their centroid
along x. But both are in one of the sinks' two rows, so MB1's centroid
is 3.67 µm from the sinks' along y, half the group's extent there; they
end the row's diffusion, so their stress term, 1/(SA + L/2) +
1/(SB + L/2), is 1.09 per µm against the sinks' 0.212; the columns over
the sinks' array cover 12 % of the sinks' gate area and miss MB1; and
nothing stands at the upper sink row's ends.

MB2 is in the NMOS cascodes' row with MB6, above the upper sink row and
the tap row over MB1's: at the lower sink row's ends beside MB1 they made
the cell 48.1 µm wide rather than 40.7 µm (see "The picture drawn"). So
the two are drawn alike but placed apart: MB2's fingers share a run of
diffusion with MB6's only, 3.4 µm long, which ends at MB2's drain beside
MB8's narrower fingers (a stress term of 1.47 per µm against MB1's
1.09); and the inputs' routing columns, `inn`'s at 9.18 µm and `inp`'s
at -9.18 µm, which run from the input pair up to the crossing above the
top row (finding 1), cover 19 % of MB2's gate area, a finger each, and
none of MB1's (the inputs' pins, at ±3.06 µm, run over neither). The
tail's diode MB3 is at M0's centroid, a finger at each end of the tail's
row, in the same orientation, so the two meet interdigitation and the
current direction. But MB3's fingers share runs of 2.4 µm with MB4's at
the row's ends, which end at MB3's drain beside M0's source (2.03 per
µm against M0's 0.366), and the columns near the axis, `vdd`'s, `bp`'s
and `bnc`'s among them, cover 12.3 % of M0's gate area and none of
MB3's.

After layout, the symmetry test (`:folded_cascode_gf180mcuD_symmetry`)
compares the groups' members by the parasitic rules of their levels, at
the operating point that the spec names (`operating_point` in
`folded_cascode_spec.py`: the output where it idles, as
`test_operating_point` and `test_offset` simulate the stage). The same
drops are within their limits, a tenth of two units' random offset
scaled to the members' fingers, the mirrors that set the currents
nearest them: MB1's and MB2's sources' mean potentials on `vss` are
199 µV apart (limit 262 µV), MB3's and M0's on `vdd` 102 µV (203 µV),
and the sinks' and MB1's 59.3 µV (193 µV); the input pair's, the sinks'
and the mirror's at most 0.074 µV. The mirror M9, M10 falls short of the
same coupling, which `known_mismatches` lists: `x`, the mirror's diode,
is M7's drain, on M9's side, and has no mirror image (M8's drain is
`out`), so in the channel between the cascodes and the mirror `x`'s
track runs beside `p1`'s, M9's drain, and `out`'s beside `p2`'s: M9's
drain couples 0.520 fF per finger to `x`, M10's 0.252 fF (limit
0.015 fF). The input pair's and the sinks' coupling is left to the
symmetry test's pairs, which find them alike.

### Gradients

The spec's gradient test measures the offset, from the follower's
operating point with the output where it idles, at tt, 27 °C and the
nominal supply, under linear gradients across the die, each finger
shifted by its place in the cell (see "Gradients across the die" in
[writing_a_block.md](../../ledare/docs/writing_a_block.md#gradients-across-the-die)).
Of the picture drawn, and of one with the mirror, the sinks and the
input pair plain mirrored pairs in the rows that their common centroids
take (`M9 M9 | M10 M10`; `M3 | M4` over `MB1 M3 | M4 MB1`; `M1 | M2`
twice; scratch code, 40.74 × 74.33 µm rather than 40.74 × 85.16 µm),
each polarity's part along x and along y, before / after layout:

| Picture | Threshold: NMOS x, y | PMOS x, y | Worst (µm) | Current factor: NMOS x, y | PMOS x, y | Worst (µV per %/mm) |
|---|---|---|---|---|---|---|
| Drawn | -0.095, -0.041 / -0.114, -0.042 | +0.085, +0.008 / +0.089, +0.008 | 0.188 / 0.211 | -0.096, -0.039 / -0.097, -0.040 | +0.097, +0.018 / +0.099, +0.018 | 0.202 / 0.206 |
| Plain | -32.51, -0.04 / -32.40, -0.04 | +18.36, +0.01 / +18.35, +0.01 | 50.9 / 50.7 | -34.48, -0.04 / -34.35, -0.04 | +19.75, +0.02 / +19.73, +0.02 | 54.2 / 54.1 |

* In the plain picture, the NMOS part is mostly the sinks': for the
  threshold, their centroids' distance times their transconductance over
  the pair's, and for the current factor, their distance times their
  current over the pair's transconductance, as for the low-offset OTA's
  load. The PMOS part is the pair's, its centroids' distance, and the
  mirror's, of the other sign. The common centroids cancel them to what
  the cascodes and the bias devices, each on its own side of the axis or
  on it, and the wiring leave: 0.2 µm, a 240th of the plain picture's.
* Against the limits, 165 µm and 1.65 mV per %/mm, the picture drawn
  takes 0.13 % and 0.012 %, the plain one 31 % and 3.3 %. At 10 mV/mm
  the plain picture's offset is 0.51 mV, 9 % of the 5.54 mV of random
  offset at 3 sigma after layout; the drawn picture's 2 µV. For the plain
  picture to fail, a spec would have to assume more than 32 mV/mm.
* So the spec doesn't need the common centroids at the gradients that it
  assumes, though the plain picture comes nearest its limit of all the
  blocks' plain pictures but the low-offset OTA's. They stay: the input
  pair, the sinks and the mirror are precise (see Matching), which asks
  for common centroids, and they cost 11 µm of the cell's height.
* The test takes 1 s before layout, sixteen operating points, and 2 s on
  the extracted netlist.

## Layout findings

Each finding says what is wrong, what it costs, which decision of the
rows engine causes it, and whether a different decision would be better
for every block (engine-bug), depends on the block's target (trade-off),
depends on something the engine isn't told (intent), or can't be said in
a picture (picture-vocabulary). The experiments lay out a picture with
the block's sizes on gf180mcuD, and with the closest sizes on sky130A,
run LVS, extract it and measure it: at tt, 27 °C and the nominal supply
on gf180mcuD, and at ff, -40 °C and 1.1 of the supply on sky130A, within
0.05° of the worst corner for the phase margin, fs. "Without a net's
wiring" means the
extracted netlist with that net's capacitances removed. The rows engine
is main's as of 3f177eb.

### 1. The common centroids' nets cross the axis above the top row, far from their rows

*Trade-off: the channel where nets cross the axis.*

The three common centroids put `f1` and `f2`, `inp` and `inn`, and `p1`
and `p2` on both sides of the axis, so each pair crosses on four tracks
of its own in the channel above the top row: twelve tracks, 7.3 µm
(gf180mcuD) and 5.6 µm (sky130A) of the cell's height. The folding
nodes' terminals are in the input pair's, the sinks' and the NMOS
cascodes' rows, 26 to 60 µm below that channel on gf180mcuD, so their
four columns run up past the PMOS cascodes and the mirror to reach it,
and so do the inputs'.

Two costs are in this, and only the second is the channel's place. With
the same rows drawn as plain mirrored pairs (`M9 | M10`, `M3 | M4` in
both sink rows, `M1 | M2` in both input rows), which cross nothing, the
cell is 10.8 µm shorter on gf180mcuD (74.33 against 85.16 µm) and 8.6 µm
on sky130A (76.03 against 84.67 µm), and each folding node has 10.7 fF
less wiring (22.8 against 33.6 fF; on sky130A 17.9 fF less, 43.3 against
61.2 fF), each input 11.0 fF less (13.9 against 24.9 fF; 13.8 fF less on
sky130A), `p1` and `p2` 5.4 fF (5.3 fF) less. That removes the common
centroids, and their crossings, as well as the channel's place. The
crossings cost wherever they are: four tracks per pair, and the two
nets of each pair beside each other on them, so that `f1` couples
4.18 fF to `f2` against 0.51 fF in the plain pairs (4.28 against 0.58 fF
on sky130A), and `inp` 1.94 fF to `inn` against 0.04 fF. The channel's
place above the top row adds the columns' run past their nets'
terminals to reach it: on gf180mcuD, the folding nodes' columns beside
the NMOS cascodes run 28.3 µm above their highest terminals, and those
on the other side, whose highest terminals are in the upper sink row,
43.2 µm, 71.5 µm of `m3` per net. At the 0.081 fF per µm that `x`'s
column measures (finding 4), that is about 5.8 fF of the 10.7 fF. On
sky130A the plain pairs are worth 0.6° of phase margin (59.85° against
59.25°), as the folding nodes' wiring costs 0.03° per fF there.

On gf180mcuD the plain pairs' phase margin is 0.9° lower (73.50° against
74.40°) despite their shorter wiring: with every wiring capacitance
removed from both, the plain pairs are still 1.2° lower (74.47° against
75.66°). It isn't the wiring's resistance, but the substrate's under the
NMOS sinks and cascodes: Magic's extraction joins the NMOS transistors'
bulk terminals to the rest of `vss` through 42 resistors of 9.8 to
186 ohms (9.4 to 178 ohms in the drawn layout), in chains that put some
bulk terminals 2.3 kohms from the pin. Shorting those gives the plain
pairs back 1.1° (74.61°) and 0.7 dB of gain at the output's high end;
shorting the rest of `vss`'s resistance, its wiring, changes nothing
(73.47°). In the drawn layout shorting the bulk resistors changes
nothing (74.44°), and the chains are alike, but the quads put M3's and
M4's fingers on the same bulk nodes: each of M3's 24 fingers shares one
with one of M4's, 24 nodes in all, at 1076 ohms from the pin on average
for both. The plain pairs put each on bulk nodes of its own, at
1218 ohms on average for M3 and 1032 ohms for M4: the
extracted substrate isn't its own mirror image, and the symmetry test
doesn't compare it, as it is all `vss`, its own image (the plain
picture passes it, 0 of 3957 parasitics differing). That the gain at DC
changes too says that something flows in the bodies; these experiments
don't separate what. No wire width changes it (finding 6). For a block
drawn as plain pairs this would be a finding of its own: its halves'
bodies see different resistances, which its symmetry test passes.

Turning the picture upside down, so that the input pair and the sinks
are next to the crossing, takes 0.9 fF off each folding node on
gf180mcuD (2.9 fF on sky130A) and 2.2 fF (5.1 fF) off each input, but
puts 10.7 fF (15.2 fF) on `p1` and `p2`, whose row is then the farthest
from it: the folding nodes' terminals span the input pair's to the NMOS
cascodes' rows either way, so their columns are about as long. The phase
margin moves by 0.24° (gf180mcuD) and 0.14° (sky130A), both down. The
crossing above the rows was chosen for the StrongARM and the
preamplifier, whose crossing nets have terminals in nearly every row,
and because crossings between rows pushed rows past the latch-up
distance (decisions/rows.md, "A net that crosses the axis has one pin"). Here
the critical crossing nets' rows are in the lower half,
and the mirror's in the upper; no one channel is near all of them, and
the best channel depends on where a block's crossing nets are and which
of them matter.

### 2. A mirrored pair is common-centroid in one mirrored row only as ABBA BAAB, and nothing says so

*Engine-bug: the error for a pair at its own mirrored places, and the
docs.*

The obvious one-row common centroid for the mirror, `M9 M10 | M10 M9`
(ABBA), puts each transistor at its own mirrored places, so each would be
its own mirror image, a device on the axis like `M0 | M0`, which the
mirrored pair (M9, M10) forbids: "line 2: M10 is on the axis, but the
schematic mirrors it with M9; line 2: M9 is on the axis, but the
schematic mirrors it with M10". In one row, a pair whose mirror image
swaps the two halves has each half's centroid at the mirror image of the
other's, so it is common-centroid only with both centroids on the axis,
which takes four places per half: ABBA BAAB, `M9 M10 M10 M9 | M10 M9 M9
M10`. The engine draws that, and the symmetry test passes (0 of 3962
parasitics differ on gf180mcuD, 0 of 2951 on sky130A). Refusing ABBA is
right: it would put all of M9 at the row's ends and all of M10 in the
middle, and `p1` and `p2` wouldn't be mirror images for the symmetry
test to compare. And the error's words are the engine's: a device that
is its own mirror image is "on the axis" (decisions/rows.md, "A picture's axis
mirrors the schematic's pairs"; `picture.images`, "the device itself if
it is on the axis"), as M9's centroid is, though its fingers are at the
row's ends, which is what a reader sees. What is missing is a way to
the order that works: the error doesn't point to ABBA BAAB; layout.md
names common centroids only in pointing to layout_coverage.md, whose
entry for one row gives `M1 M2 | M2 M1` for a row with an axis, the
order refused here for a mirrored pair (the entry's devices are each
their own image); and decisions/rows.md shows one with an axis only as a
cross-coupled quad in two rows (the preamplifier's input pair). A first
draft of this layout, written before layout_coverage.md, drew the mirror
as one: 10.1 µm taller on gf180mcuD (95.30 against 85.16 µm) and 7.2 µm
on sky130A (91.86 against 84.67 µm), with the same phase margin (74.49°
against 74.40° at tt on gf180mcuD) and the same symmetry. An error that
named the four-place order where a mirrored pair is each its own image,
and a line in layout.md, would serve every block. Since this finding,
proposals/matching.md (!43) names ABBA BAAB among the arrangements of its
precise level, and layout_coverage.md ("Techniques by name", from
concepts.md in !45) cites the finding as a reason to name techniques
rather than orders of places; both say where layout is
to go, and the error and layout.md still say nothing of it.

### 3. Wells span the cell, so the input pair's well is mostly not under the pair

*Trade-off: a well's width, for a well on a signal net, against its
edges' distance from the devices and its tap row's shielding.*

Each well, and the tap row in it, is as wide as the cell, which is as
wide as its widest row: the input pair's well is 40.7 × 13.6 µm under
rows 24.8 µm wide on gf180mcuD, and 41.7 × 12.7 µm under rows 16.4 µm
wide on sky130A. Its capacitance to the substrate is on `tail`: 68.4 fF
of `tail`'s 112.7 fF of wiring on gf180mcuD, and of 118.4 fF on sky130A.
With MB2 and MB6 at the sinks' row's ends, the cell was 48.1 µm wide and
`tail` had 81.7 fF to the substrate: 1.8 fF per µm of width, so a well
as wide as its rows and their enclosure, about 26 µm, would have about
26 fF less, of the 68.4 fF. Here `tail` hardly matters: without any of
its wiring, the phase margin is 0.28° higher (0.59° on sky130A) and the
settling the same. But a well on a signal net is a parasitic of that
net, which grows with the cell's widest row however narrow the well's
own rows are; the width of a well on a supply makes no difference to the
circuit.

A narrower well would give up two things. Its tap row would be as narrow
(a well's taps are in it), and decisions/rows.md ("Taps are rows of the
picture") records that tap rows span the cell so that they also shield
rows from each other. Here that is worth little: the input pair's tap
row is on `tail`, which moves with the inputs' common mode, and a `tap
vss` row spanning the cell is directly below it. And the well's edges
would be nearer the devices, which the well-proximity effect shifts:
today the input rows end 7.95 µm inside the well's sides (±12.42 against
±20.37 µm); a well as wide as its rows and their enclosure would put
their end fingers 0.43 µm from its edge. The upper input row is already
that close to the well's top edge (25.67 against 26.10 µm), the lower
2.40 µm from its bottom one; the quad cancels that, as each half has
fingers in both rows, but a block whose matched or ratioed devices
aren't shared alike across a well's edge would not. The gf180mcuD models
set `wpemod=0` and `kvth0we=0`, so neither the spec nor this finding can
measure it. Which is worth more, the net's capacitance or the edges'
distance, depends on the block; a well on a signal net that reached a
chosen distance past its rows, rather than across the cell, would let a
block choose.

### 4. `x` and `out` run the whole height of the cell, beside the inputs

*Intent: where a parent connects `out`, and which nets are aggressors
and which sensitive. The twins' columns are a trade-off that
decisions/rows.md records, and which input is beside `out` follows from the
ports' names.*

`out` is a port, so its pin is a column over the cell's height, and `x`,
its twin, has a column that is its mirror image, as tall. Both have
terminals only from the NMOS cascodes' channel up, 52.73 to 77.02 µm on
gf180mcuD, so of the 85.2 µm cell their columns run 52.9 µm below their
terminals, past the sinks' and the input pair's rows, and 8.0 µm above
them, through the crossings' channel, only for the pin and its image.
On gf180mcuD they are the inputs' pins' neighbours, 0.61 µm apart: `out`
couples 2.98 fF to `inp`, and `x` 3.05 fF to `inn` (on sky130A, where
another column is between them, 0.86 and 1.06 fF).

That the neighbour of `out` is `inp`, the reference, rather than `inn`,
the virtual ground, is the ports' names: a net that crosses the axis has
one pin, the left column of the net whose name comes first and the right
one of its image (decisions/rows.md, "A net that crosses the axis has one
pin"), so `inn` has its pin at -3.06 µm and `inp` at 3.06 µm, and `out`'s
column, on the side of the mirror's output, is at 3.95 µm. With the
reference input named `inm`, which comes before `inn`, and nothing else
changed, the cell is the same, the pins are `inm` at -3.06 µm and `inn`
at 3.06 µm, and `out` couples 2.98 fF to `inn` and 0.11 fF to the
reference (`x` 3.06 fF to the reference). Putting the mirror's diode on
the other side would do the same, by the same rule.

In the stage, `out` steps by 1.65 V on gf180mcuD, 4.9 fC through
2.98 fF. The bench holds `inp` at its reference with an ideal source, so
the spec doesn't see it; a reference sampled on 1 pF would move by
4.9 mV, 0.3 % of the step, and the output by twice that through the
stage's noise gain, 0.6 % of its step: a gain error, as it scales with
the step, which costs no linearity while the coupling doesn't change with
the voltage (wiring's doesn't), but which depends on how a parent drives
the reference. On `inn` the same coupling is in parallel with the 0.5 pF
feedback capacitor, a fixed 0.6 % of the stage's gain, whatever drives
the reference. `x`'s coupling would then be on the reference instead,
but `x` ends each step about where it started, as the mirror's current
does.

Cutting both columns back to their terminals' extent, with `out`'s pin
over it, takes 4.94 fF off each of `x` (23.94 to 19.00 fF) and `out`
(15.07 to 10.13 fF), `out`'s coupling to `inp` from 2.98 to 0.97 fF and
`x`'s to `inn` from 3.05 to 1.05 fF, as the inputs' pins still run beside
what is left; the phase margin at tt rises by 0.03° (74.43° against
74.40°), as `x` gains what `out`, on the load, loses. So the extension
costs little but the coupling to the inputs. The rest of `x`'s wiring,
19.0 fF (6.3 fF of it to `vdd`), is in its own rows, wherever the pin
is; all of it, 23.9 fF, is worth 0.53° of phase margin on gf180mcuD
(40.8 fF and 1.25° on sky130A). The twin rule keeps the inputs'
surroundings symmetric, which the symmetry test checks; what the engine
can't know is that a parent would be as well served by a pin for `out`
over its own rows, or at the cell's edge, away from the inputs, and
which input is the sensitive one.

### 5. Every pin is a column near the axis

*Intent: where a parent wants the pins.*

All six ports' pins are columns over the cell's height within 4 µm of
the axis on gf180mcuD (`ibias` at 0, `vdd` at ±0.56 µm, `vss` at
±1.12 µm, `inn` at -3.06 µm, `inp` at 3.06 µm, `out` at 3.95 µm) and
within 8.2 µm on sky130A. Two decisions put them there. Every port's pin
is an `m3` column over the cell's height, which a parent reaches with
`m4` anywhere along it (decisions/layout_library.md, "Pins are the ports of a block's
cell, on its edges' reach"). And the router places each column as near
the middle of its net's terminals as it can, mirror images and twins
first, then the columns that span the most, so ports' among the first
(`rows/routing.py`; decisions/rows.md, "Mirror images' columns are on the side
of both's terminals off the axis"): in rows centred on the axis, the
middles of the ports' terminals are near it. A parent's supply straps
along the top and bottom cross the supplies' columns anyway, so for them
this costs nothing. But a parent that wants the inputs at one edge and
the output at the other brings its `m4` wires over the cell to the
middle fifth of its width on gf180mcuD: 17.3 µm from the left edge to
`inn`, 23.4 µm to `inp`, which is right of the axis, and 16.4 µm from
the right edge to `out`, across the other nets' columns, and ends with
`out`'s pin 0.89 µm from `inp`'s (finding 4).

### 6. Every wire is of the minimum width, whatever it carries

*Intent: the engine isn't told the currents.*

The sinks carry 480 µA (gf180mcuD) and 160 µA (sky130A) to `vss`, the
tail and the mirror as much from `vdd`, on straps, tracks and columns of
the minimum width (on gf180mcuD 0.26 to 0.38 µm of `m1`, 0.28 µm of `m2`
and `m3`), and each supply has two columns, like any other net its own
image: at ±0.56 µm (`vdd`) and ±1.12 µm (`vss`) on gf180mcuD. The lower
sink row's sources, 240 µA on gf180mcuD, reach `vss` through a track in
the channel below them, as the row is turned to put its sources and the
folding nodes on the side of the input pair, away from the substrate
tap row above it, and on to the two `vss` columns near the axis: split
evenly, 120 µA in each 0.28 µm column, 0.43 mA per µm of width. The
mirror's sources, 240 µA, likewise reach `vdd` through a track in the
channel below it, as the mirror is turned to put its drains next to the
PMOS cascodes', away from the tap row above it. The most is in the
supplies' columns, which are their pins: everything the cell draws, up
to 557 µA on gf180mcuD (the bias current's included, which leaves by
`vss`), goes through the two `vss` columns to wherever a parent joins
them, and as much less the bias current, 537 µA, through the two `vdd`
columns. Joined at one height, each column carries half of it, about
0.28 mA in 0.28 µm, 1.0 mA per µm; joined on one only, twice that.
Neither DRC nor the spec checks it, and the PDK's files here give no
electromigration limit to compare it with. From the supply pins to the
transistors' sources is 11 to 22 ohms (`vss`) and 7 to 27 ohms (`vdd`)
on gf180mcuD, and 22 to 100 ohms and 46 to 259 ohms on sky130A (259 ohms
to MB9, which carries the 10 µA of bias). The spec hardly sees it: on
gf180mcuD the supply current is 0.12 % lower after layout (549.71
against 550.37 µA at tt, and 550.37 µA with every wiring resistance
shorted), as the bias copies' sources sit higher. (The 1.1° that
shorting `vss`'s resistance gives back to the plain pairs of finding 1
is the substrate's, to the NMOS sinks' and cascodes' bodies, which no
wire width changes.)

### 7. Rows can't be beside each other, and a device can't be on one side

*Picture-vocabulary: one centred picture per cell; mirrored places.*

The bias branches' seven transistors (MB2 and MB4 to MB9) carry DC only
and match nothing across the axis; the place for them is beside the
core. A picture's rows are all centred on the axis, one above the other,
so they go into the core's rows, at both ends, each split in two places:
a device in a mirrored row can't be in one place off the axis, and a
single finger can't be split, so every bias device has two fingers.

That costs no area here. The cell is as wide as its widest row, the
lower sink row, 39.9 µm on gf180mcuD, whose ends are MB1's, as in the
wanted picture; the other bias devices are in rows that are 24.2 to
30.2 µm wide with them (the PMOS and NMOS cascodes' and the tail's), and
none of them makes its row taller than the core's devices do: the PMOS
cascodes' row is 8 µm tall for M7's fingers, the NMOS cascodes' 6 µm for
M5's, the tail's 8 µm for M0's. Beside the rows, they would leave the
cell as it is.
Diffusion covers 32 % of it (36 % on sky130A) because the rows, 16.7 to
39.9 µm wide, are centred in one column, the wells and tap rows span the
cell (finding 3), and the crossings take 7.3 µm of its height (finding
1). Which rows the bias devices go to still matters: with MB2 and MB6 at
the sinks' row's ends with MB1, the cell was 48.1 µm wide on gf180mcuD;
in the NMOS cascodes' row, 40.7 µm.

What it does cost is the two fingers each, and bias nets routed through
the core: `bnc`'s columns at ±2.37 µm run 51.8 µm from MB4 in the bottom
row up to MB5 in the NMOS cascodes' row, beside the inputs' pins, and
couple 2.19 fF to each input, alike, so to their common mode only.

### 8. No dummies, and no ring

*Picture-vocabulary: a picture names only the schematic's devices, and
taps only as rows.*

The common centroids' end fingers are at the ends of their rows, where
the wanted picture had dummies; only the lower sink row has MB1 there, a
copy of the sinks' fingers. The ends are shared alike (each half of the
input pair has one place at an end of each of its rows, each half of the
mirror one at an end of its row, and each half of the sinks one at an
end of the upper sink row), but they are ends. The input pair's well
has a tap row below it and none above, where a ring would close it. The
cost isn't measurable here: the
extracted transistors carry no stress or well-proximity parameters (no
`sa` or `sb`), so the post-layout spec sees no edge effects either way.
Dummies had to be schematic devices, tied off, which LVS and the
simulations would then see. Since step 6 of
[proposals/matching.md](../../ledare/docs/proposals/matching.md) a row
states dummies at its ends (`row(..., dummies=1)`), which the layout
reports for LVS and the schematic doesn't have; what they would cost
this layout is in [Matching](#matching), and it doesn't choose them
yet.

## Results

Before and after layout on gf180mcuD, the worst case over each test's
conditions:

| | gf180mcuD | post-layout | Limit |
|---|---|---|---|
| DC gain, output at half the supply | 72.90 dB | 72.72 dB | 54.2 dB |
| DC gain, output at 0.25 of the supply | 65.29 dB | 64.91 dB | 54.2 dB |
| DC gain, output at 0.75 of the supply | 64.57 dB | 64.57 dB | 54.2 dB |
| Unity-gain frequency (2 pF) | 72.8 MHz | 72.2 MHz | 39.7 MHz |
| Phase margin | 75.3° | 73.5° | 60° |
| Settling, rising step | 36.7 ns | 36.1 ns | 50 ns |
| Settling, falling step | 38.9 ns | 39.3 ns | 50 ns |
| Supply current (560 µA) | 543.5 to 557.3 µA | 542.8 to 556.7 µA | ±20 %, at most 616 µA |
| Area | 3469 µm² | | 4336 µm² |
| Offset without mismatch | -0.27 to -0.06 mV | -0.27 to -0.07 mV | ±1.65 mV |
| 3-sigma offset (50 samples) | 7.31 mV | 5.54 mV | 16.5 mV |
| Mean offset | 0.25 mV | 0.00 mV | 4.0 mV |
| Offset per threshold gradient | 0.188 µm | 0.211 µm | 165 µm |
| Offset per current-factor gradient | 0.202 µV per %/mm | 0.206 µV per %/mm | 1.65 mV per %/mm |

At tt, 27 °C and the nominal supply, the gain is 75.3 dB, the unity-gain
frequency 93.4 MHz (92.6 MHz after layout), the phase margin 76.1°
(74.4°), and the steps settle in 30.6 and 32.7 ns (29.9 and 32.8 ns).
The 3-sigma offsets differ after layout because extraction gives every
finger a device of its own, which draws other random values than the
schematic's devices. Over 50 samples each has a standard error of 10 %,
so the two are 1.9 combined standard errors apart; over 800 samples
(scratch code, the same conditions) they are 6.50 and 6.39 mV, ±2.5 %,
so layout doesn't change the spread.
