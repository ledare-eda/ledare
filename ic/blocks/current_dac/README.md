# Current-steering DAC

A three-bit binary-weighted NMOS current-output DAC for coarse current
trim. The parent supplies a 5 µA reference, the complementary digital
controls and a current receiver. This is a chosen example interface,
not a requirement of the repository's SAR ADC. Its sources form a
two-dimensional common-centroid array; steering switches above them
send each bit's current to `outp` or `outn`.

The block supplies a second measured transistor-array example, beside
the mirror bank, for the groups proposal's steps 6 to 8. It writes its
own rows using today's library. Claims, named pattern helpers and dummy
rows remain follow-up work, to be designed against its findings.

## Circuit and interface

M0 takes the reference current into its drain and common gate, `ibias`.
M1, M2 and M3 copy it with weights 1, 2 and 4; their drains `xa`, `xb`
and `xc` feed complementary pairs of NMOS steering switches. `a`, `b`
and `c` are the bits, LSB first; `an`, `bn` and `cn` their complements.
A high true input steers its current to `outp`, a high complement to
`outn`. The controls swing from `vss` to `vdd`; their drivers and decoder
are outside this block.

M4 is a conducting dummy LSB, permanently connected to `outn` through
MD, whose gate is on `vdd`. Each steering switch's size scales with its
branch current, so the conducting switches have comparable drops.
M4 makes the two outputs draw eight LSBs together, regardless of code;
it also makes the differential current zero at code four. This costs a
real 5 µA. It is distinct from the nonconducting layout dummies at the
source rows' ends.

The source units retain the mirror bank's 4×8 µm, two-finger sizes and
2.5 µA per unit, with two units per LSB. Steering starts at 4×0.5 µm
in two fingers and scales with bit weight. These are a measured starting
point for the array experiment; neither sizing nor area is optimized.

For code k and reference Iref, nominal currents into the DAC are:

* `outp`: k Iref;
* `outn`: (8 − k) Iref;
* differential: (2 k − 8) Iref, from −40 to +30 µA;
* reference plus outputs: 9 Iref, or 45 µA.

Digital inputs, `vdd` and `ibias` join at the bottom edge, current
outputs at the top. Thus the digital inputs must pass the source array
to reach the steering rows. The sources' group can keep their columns
beside its diffusion (`clear_columns`).

## Spec and measurement

The example updates at 1 MS/s and reads current 500 ns after the last
control-source edge. Each complementary source ramps in 1 ns through a
100 Ω driver; the permanently high dummy gate has the same impedance.
The DAC pins therefore see the drivers' resistance and the extracted
input capacitance, rather than prescribed ideal gate-voltage ramps.
Static measurements use ideal voltage clamps. They hold each
output between 0.35 and 0.65 of the supply; the static tests cover all
codes with both outputs at the low, middle and high levels, and with
one low and the other high, in both orders. A sixth case checks the
100 Ω receiver's complete DC transfer across PVT, so its code-dependent
voltage drops cannot be hidden by the dynamic test's loaded DC target.
Transient measurements use 100 Ω from each output to an ideal half-supply
source, at most 4 mV of nominal DC droop. Their independent final DC
point uses the same load.
This defines a resistive receiver input; it does not establish its
bandwidth, closed-loop response or a voltage-output DAC's load response.
Production transients use Gear integration with at most one thousandth
of the observation window per internal step, and at most 600 ps, which
the default 600 ns window gives. Fast bias peaks receive separate 20 ps measurements and
time-step refinement. Energy readouts at the default step are estimates;
nominal refinement changes them by about 2–3 %. The causal table below
uses Gear integration at 20 ps.

The same spec runs before and after layout, on each supported PDK:

* **Static linearity:** signed DNL and endpoint INL within 0.05 LSB,
  across process corners, −40/27/125 °C and 0.9/1/1.1 of the supply.
  A differential LSB is `(I[7] − I[0]) / 7`, nominally 10 µA. INL is
  relative to the line through codes zero and seven. Gain must also be
  within 3 % of nominal and code zero within 0.15 nominal LSB: endpoint
  fitting cannot hide a collapsed output range or a shifted baseline.
* **Random mismatch:** each signed DNL and INL entry's three-sigma
  spread is at most 0.25 LSB over 100 nominal-PVT realizations. The INL
  of codes zero and seven, which the line passes through, is 0 in every
  realization, so that its spread would measure nothing, and no test
  measures it (`TransferCurve.linearity`). The
  eight code operating points share one simulator session and one
  sample realization; eight independent DAC instances would measure
  different arrays at each code. The bench programs all six controls
  before each operating point. This gives the same values as separate
  decks while loading SKY130's models once instead of eight times.
  The largest per-code spread is not a simultaneous yield claim.
* **Gradients:** each gradient assumed by `ic/blocks/process.py` may
  add at most 0.025 LSB, a tenth of the random-mismatch budget, in its
  worst direction. Central differences operate on every signed code
  error before taking a worst direction; differentiating the maximum
  absolute error could hide the response. These are assumed linear
  threshold and current-factor gradients, not PDK guarantees or a
  measure of quadratic gradients.
* **Updates:** full-scale 0↔7 and major-carry 3↔4 transitions, across
  PVT, use simultaneous 1 ns source ramps through the 100 Ω drivers.
  At 500 ns after the last source ramp finishes, the
  differential current is within 0.05 nominal LSB of the independent
  final-code DC value and stays in that band for the remainder of the
  600 ns observation window, a fifth longer than the settling time. The
  bench can characterize skew and refine its internal time step too.
* **Current and headroom:** each code draws nine reference currents
  within 10 %, with a fixed ceiling of 49.5 µA, the 45 µA design
  current plus 10 %. `ibias` stays at least 0.4 V below the supply.
  The current budget includes the reference, both outputs and `vdd`;
  external decoder power is outside it. The nonrecovering control
  drivers' supply energy, including the dummy switch's `vdd` gate,
  is measured separately over each complete transition, counting
  charging without credit for discharge returned to ground. Its fixed
  ceiling is one extra 5 µA branch over the 1 µs period at nominal
  supply: 9 pJ on SKY130 and 16.5 pJ on GF180MCU. This is an explicit
  example budget; increasing a variant's bias cannot increase it.

The selected error allocation is 0.05 LSB systematic, 0.25 LSB random
at three sigma, 0.025 LSB from each of two gradients and 0.05 LSB at
sampling: 0.40 LSB in all, below half an LSB after gain and offset
calibration. This is an engineering allocation for this example,
not a proof of joint yield or a manufactured process distribution.

The area ceiling follows the repository's rule for blocks with no
floorplan: the selected cell's area, rounded up to whole square
micrometres, plus a quarter. That gives 5072.5 µm² on GF180MCU and
4265 µm² on SKY130, from baselines of 4058 and 3412 µm².

The receiver's range and resistance and these limits are the block's
requirements (`requirements/<pdk>.textproto`, `CurrentDacRequirements`),
which the spec reads, with where each comes from. How the tests measure
stays in the spec: the codes' transitions, their 1 ns edges, the
observation a fifth longer than the settling time, the 100 samples, each
code's current within 10 % of nine
reference currents, which checks the array against its reference beside
the fixed ceiling, and the gradients' tenth of the mismatch budget.

## Acceptance results

The selected parameters pass the complete spec on both PDKs, before and
after extraction. Each netlist gets 270 complete DC transfers and 180
updates across 45 PVT conditions, plus 100 nominal mismatch samples and
the linear-gradient measurements. The table gives maximum magnitudes,
schematic → extracted; mismatch is the largest per-code three-sigma
spread at nominal PVT, while the other electrical rows are worst over PVT.

| Measurement | GF180MCU | SKY130 | Limit |
| --- | ---: | ---: | ---: |
| DNL (LSB) | 2.630×10⁻⁷ → 0.0003637 | 0.00001765 → 0.0004679 | 0.05 |
| INL (LSB) | 2.630×10⁻⁷ → 0.0002238 | 0.000008895 → 0.0002428 | 0.05 |
| Gain error | 1.205 % → 1.200 % | 1.011 % → 1.028 % | 3 % |
| Offset (nominal LSB) | 0.04821 → 0.04795 | 0.04043 → 0.04098 | 0.15 |
| Per-code mismatch, 3 sigma (LSB) | 0.03448 → 0.03497 | 0.04059 → 0.04021 | 0.25 |
| Reference, outputs and supply current (µA) | 45.482 → 45.480 | 45.404 → 45.410 | 49.5 |
| Error at 500 ns (nominal LSB) | 1.561×10⁻⁷ → 5.867×10⁻⁷ | 8.671×10⁻⁷ → 1.289×10⁻⁶ | 0.05 |
| Driver energy per update (pJ) | 0.4065 → 1.3206 | 0.1989 → 0.5090 | 16.5 GF; 9 SKY |

Every update also meets the last-excursion settling check by 500 ns,
through the end of the 600 ns observation. The broad runs establish
that deadline; their 600 ps maximum step does not establish the fast
bias peak or initial band entry. Those receive separate refined
measurements below. Drive energies are estimates at the stated step,
with the refinement checks described above, rather than conservative
numerical bounds.

## Layout and alternatives

The desired layout has equal centroids in two dimensions, short and
alike source/bias routes, matched steering drops, dummies around the
whole array, and digital routes outside it. The current rows engine
draws the following six source rows, a name one finger at the selected
sizes, with a tap before, after and between each pair of rows:

```text
M3 M3 M0 | M0 M3 M3
M3 M3 M1 | M1 M3 M3
M2 M2 M4 | M4 M2 M2
M2 M2 M4 | M4 M2 M2
M3 M3 M1 | M1 M3 M3
M3 M3 M0 | M0 M3 M3
```

Every member is its own mirror image along x; the pairs of rows put
its y centroid in the same place too. Identical adjacent pairs share
their drains and their neighbours share sources, avoiding isolated
active diffusion edges inside the row. No symmetry between a bit's
branch and the permanently connected dummy branch is declared.
`row(..., dummies=1)` adds a nonconducting finger at each outer end,
reported by the cell for LVS. Top and bottom dummy rows cannot yet be
stated. The three steering rows stand above the array and share its
substrate.

The parameters offer `GROUPED`, which keeps the same sources in six
rows but puts their fingers together along y; zero or more end dummies;
the engine's open row turning, pairs facing each other, or sources
towards the taps; and clear or unrestricted digital columns. The
schematic is identical for all these layout choices. Sweeps compare
their full physical checks and selected spec measurements.

`PAIRS_FACING` keeps the explicit reference picture: two facing active
rows between each pair of taps. It is not the smallest turning. On
GF180MCU, `SOURCES_TO_TAPS` and `OPEN` both reduce the cell from 4057.51
to 3960.96 µm², and all three satisfy the selected linear-gradient
allocation. These sweep comparisons cover area and gradients alongside
their physical reports; the complete electrical suite covers the chosen
parameters. The default remains the reference picture for the groups
work, with the smaller turnings available for a complete comparison.

Both PDK sweeps completed all six alternatives. All 12 layouts have
zero DRC violations, passing LVS and passing selected area and gradient
expectations. Their raw matching reports retain the geometric and
parasitic shortfalls described below; this is not a claim that every
alternative satisfies precise matching or the full electrical spec.

| Sweep variant | GF180MCU area (µm²) | SKY130 area (µm²) |
| --- | ---: | ---: |
| `centroid` | 4057.51 | 3411.25 |
| `grouped` | 4798.65 | 4042.91 |
| `no_dummies` | 3196.17 | 2701.26 |
| `digital_columns_inside` | 3536.60 | 2892.85 |
| `sources_to_taps` | 3960.96 | 3338.85 |
| `open_turning` | 3960.96 | 3338.85 |

Removing the end dummies saves 21.2 % area on GF180MCU and 20.8 % on
SKY130, while exposing outer gates to a different diffusion environment.
The matching report measures that edge exposure. Passing linear-gradient
simulations does not model the associated stress benefit or establish a
reason to remove the dummies.

The source group remains **precise**, as DAC current ratios set its
linearity. Equal centroids alone do not establish equal second
moments, identical diffusion lengths or identical coupling per finger.
Measured shortfalls are recorded individually in `known_mismatches`,
with their causes, while the electrical spec measures their modeled
effect. The steering switches are **minimal**: they route currents
whose values the long source devices set.

## Layout findings

### 1. A centroid does not determine how the fingers share diffusion

An initial picture put `M1 M4 M0 | M0 M4 M1` in both middle rows.
Every member still had a common centroid, but neither a finger of M1
nor one of M4 had neighbouring gates on both sides: their different
drains broke the diffusion inside the row, beyond the end dummies'
reach. The matching test found all eight fingers at an edge. The
picture above pairs identical fingers before sharing a source with
the next pair; its drawn channels meet the dummies rule, not just
the requested number of end dummies. This is a picture choice. A
two-dimensional helper must decide how units share diffusion as well
as where their centres go.

### 2. Clear columns admit other branches of the same matched group

The digital controls and `vdd` enter below the sources and climb to
the steering rows. The source group keeps their columns beside its
diffusion, but its own nets, including every branch's drain, remain
inside. On GF180MCU those drain columns cover 7–10.5 % of the central
members' gate area, against zero on M2 and M3; on SKY130, 8.88–13 %
against 0.156 %. Metal of other branches covers up to 8.75 % and
10.3 % of a member's gate area, so the source group falls short of
both same metal and no unrelated metal. This is the group's intended
keep-out rule, not a failed keep-out check: clear columns distinguish
the group's own nets from outsiders, not one member from another.

### 3. Equal centroids leave unequal second moments and diffusion extents

M0, M1 and M4 are centre fingers, M2 and M3 outer fingers. Their
centroids coincide in x and y, but the second moments along x differ
by 103 % (GF180MCU) and 109 % (SKY130) of the group's mean squared
radius. The diffusion-length stress metric differs by 32.6 and
32.7 %, despite a gate beside every finger. These precise-matching
shortfalls remain listed; a linear-gradient test cannot establish
quadratic-gradient rejection or an unmodelled edge/stress benefit.

### 4. Different drain wiring per finger, with acceptable DC drops

At midcode the source group's wiring drops meet their matching
limits. The closest comparison is M2 against M3 on `vss`, 11.8 µV
apart against a 52.7 µV limit on GF180MCU, and M3 against M4, 22.1 µV
apart against 69.7 µV on SKY130. Drain coupling per finger is unlike:
the GF180MCU worst is 0.533 versus 0.312 fF to `vss`, and SKY130's
0.633 versus 0.362 fF to `ibias`. The routes have comparable lengths
but the members have different finger counts and destinations: bit
steering pairs, one fixed switch, and a diode. This is a routing
trade-off, listed as same coupling, not waived DC drops.

With both outputs ideally held at half the supply, the nominal extracted
transfer has the following errors. These are nominal measurements, not
the worst over PVT; systematic schematic DNL and INL are below 2×10⁻⁹ LSB.

| PDK | Maximum DNL (LSB) | Maximum INL (LSB) | Gain error | Static current |
| --- | ---: | ---: | ---: | ---: |
| GF180MCU | 0.0002767 | 0.0001610 | +0.4626 % | 45.1847 µA |
| SKY130 | 0.0003671 | 0.0001837 | +0.2989 % | 45.1185 µA |

An unverified GF180MCU diagnostic copy sets all 204 resistors within the
`vss` return network to 1 mΩ, leaving other elements unchanged. Maximum
DNL falls from 0.0002767 to 0.00003235 LSB, and INL from 0.0001610 to
0.00001632 LSB. The same intervention on SKY130's 12,466-resistor return
network reduces DNL from 0.0003671 to 0.00001153 LSB and INL from
0.0001837 to 0.000005913 LSB. The return network thus accounts for most
of the nominal static error. The intervention includes tap and substrate
connections;
it does not separate source and body effects or validate the substrate
extraction. This circuit copy is not a physically checked alternative.

### 5. An ideal current probe can conceal numerical ringing

With ideal output voltage sources, GF180MCU's trapezoidal transient
solution can alternate at late raw samples even when interpolation
at 500 ns gives almost zero error. At tt and 1.1 of the supply, a
0→7 update had ±0.081 LSB at 100 ps internal steps; smaller steps
changed rather than reliably removed it. The last-excursion settling
check correctly failed it. A 100 Ω receiver input defines a finite load
and damps this output-current ringing; its independent DC target uses
the same resistance. The control and dummy-gate drivers also have
100 Ω impedance, with their charging energy measured separately.
Tests check every late raw sample at this
condition, and separately refine sampled error, earliest settling and
the fast bias kick. This is a bench correction, not an improvement
attributed to the layout or a relaxation of the accuracy budget.

### 6. Keeping digital columns outside costs area and drive energy

Keeping columns beside the sources adds width at the same cell height:
10.16 µm on GF180MCU and 11.96 µm on SKY130. This costs 14.7 % and
17.9 % area, respectively, while reducing the digital controls' direct
wiring capacitance to `ibias` by factors of 161 and 170. The table sums
cross-capacitance from all six controls; it excludes intrinsic MOS C.

| PDK and digital routing | Cell area (µm²) | To `ibias` (fF) | To `outp` (fF) | To `outn` (fF) |
| --- | ---: | ---: | ---: | ---: |
| GF180MCU, clear | 4057.51 | 0.03601 | 1.51815 | 0.76612 |
| GF180MCU, inside | 3536.60 | 5.81448 | 1.81265 | 1.46819 |
| SKY130, clear | 3411.25 | 0.06391 | 2.53583 | 1.50236 |
| SKY130, inside | 2892.85 | 10.85536 | 2.90502 | 1.81851 |

At nominal PVT, a 4→3 transition with the specified 100 Ω drivers and
receiver gives the following values, captured with Gear integration
at a 20 ps maximum internal step.
Residual charge is the signed integral of current error after the last
source edge, through 50 ns; it excludes charge during the ramps and is
not the complete glitch area.

| PDK and layout | Peak `ibias` kick | Error at 20 ns (LSB) | Residual charge, 0–50 ns | Drive energy |
| --- | ---: | ---: | ---: | ---: |
| GF180MCU, clear | 2.8792 mV | −0.00009219 | +0.8303 fC | 1.0059 pJ |
| GF180MCU, inside | 3.7530 mV | −0.015494 | −5.9497 fC | 0.6097 pJ |
| GF180MCU, inside with control-to-bias wiring caps removed | 3.4116 mV | −0.0001510 | +1.2830 fC | 0.5683 pJ |
| SKY130, clear | 2.5251 mV | −0.0001262 | +0.1102 fC | 0.3884 pJ |
| SKY130, inside | 3.4587 mV | +0.0107335 | +6.2724 fC | 0.2975 pJ |
| SKY130, inside with control-to-bias wiring caps removed | 2.3404 mV | −0.0001563 | +1.1064 fC | 0.2841 pJ |

The capacitor-removal rows are explicitly unverified diagnostics: only
the six extracted capacitors from the controls to `ibias` are removed
in each PDK. Other transistor and wiring elements stay unchanged.
The 20 ns error falls by factors of 103 on GF180MCU and 69 on SKY130,
identifying that coupling as the main cause of the inside layout's
slow residual. Applying the same intervention to the clear layouts
removes only 0.03601 and 0.06391 fF, changing their peaks to 2.8727
and 2.5211 mV, respectively. Clearing the columns trades area and
about 0.396 pJ (GF180MCU) or 0.091 pJ (SKY130) of driver energy on
this update for less bias disturbance. The 20 ns readout diagnoses
that trade-off; it is not the 500 ns acceptance limit.

### 7. The two-dimensional centroid buys measured gradient headroom

The placement control keeps each source's fingers together along y.
The table gives the largest nominal post-layout DNL or INL change from
each assumed linear gradient, after differentiating each signed code
entry and reducing over direction. The threshold assumption is 10 V/m,
or 10 mV/mm; 1 mV/mm equals 1 V/m. Current factor is 1 %/mm.

| PDK and placement | Threshold contribution (LSB) | Current-factor contribution (LSB) |
| --- | ---: | ---: |
| GF180MCU, common centroid | 2.01×10⁻⁷ | 6.27×10⁻⁸ |
| GF180MCU, grouped | 0.002226 | 0.0003453 |
| SKY130, common centroid | 7.18×10⁻⁷ | 5.23×10⁻⁸ |
| SKY130, grouped | 0.002813 | 0.0003017 |

Both placements meet the example's 0.025 LSB allocation per gradient.
The common centroid supplies substantially more linear-gradient margin;
the grouped control's pass does not establish equivalent matching or
quadratic-gradient performance. This is electrical evidence for the
placement helper, beside the geometric checks and their known shortfalls.

## Validation and reproduction

The independent tests inspect actual channel shapes and dummy ties,
check analytic signed DNL/INL cases and gradient derivatives, verify
the applied voltages and current directions, check that the same
Monte Carlo sample is retained across codes, and refine the transient
time step. The physical suite adds DRC, LVS, geometric and parasitic
matching, purity, type checking and 26 golden cases, including four
expected rejections for nondivisible finger counts.

The layout alternatives run through DRC, LVS, extraction, matching
and the selected spec tests, on the same circuit:

```sh
bazel run //ic/blocks/current_dac:current_dac_sweep -- ic/blocks/current_dac/sweeps/gf180mcuD_layout.textproto --jobs=2 --workers=4
bazel run //ic/blocks/current_dac:current_dac_sweep -- ic/blocks/current_dac/sweeps/sky130A_layout.textproto --jobs=2 --workers=4
```

These sweeps select area and gradient measurements. Run the entire
selected design's electrical and physical acceptance with
`bazel test //ic/blocks/current_dac/...`. Build the manual
`current_dac_<pdk>_render` targets to inspect the layouts. Experimental
netlist perturbations are diagnostic circuit copies; the untouched
extracted netlists are the physical acceptance.

The retained characterization tool reads a physical sweep's report and
its sibling variant directories. It checks the actual GDS fingerprint
against passing LVS and the extraction's origin before running the
nominal measurements. Diagnostic copies get new module names and lose
that origin; helper tests ensure that the selected interventions preserve
all other circuit elements and cannot be reused as verified extraction.

```sh
timeout 1200s bazel run //ic/blocks/current_dac:current_dac_characterize -- scratch/sweeps/current_dac_gf180mcuD_layout/report.textproto --phase variants --updates 4:3
timeout 3600s bazel run //ic/blocks/current_dac:current_dac_characterize -- scratch/sweeps/current_dac_sky130A_layout/report.textproto --phase variants --updates 4:3
```

Use a completed report for the full comparison. `--variant` selects its
baseline, defaulting to `centroid`; `--phase static` measures its complete
nominal transfer. `--phase transitions` checks every adjacent update in
both directions and 0↔7 on its schematic and extracted circuits, then
refines the largest observed bias peak and characterizes ±0.5 ns
complement skew at the major carry. `--updates 4:3` restricts that work
for expensive extracted networks. `--phase variants` compares the baseline
with `digital_columns_inside` and applies the two diagnostic interventions.
`--phase all` runs every phase. Simulations are sequential in each process;
full SKY130 transient matrices can take substantially longer than the
restricted example above. Its dense extracted network can make even a
single refined update take minutes, especially alongside acceptance tests;
the SKY130 example therefore allows an hour while remaining restricted
to one update.
