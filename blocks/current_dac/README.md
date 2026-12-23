<!--
SPDX-FileCopyrightText: Lumiary AB
SPDX-License-Identifier: Apache-2.0
-->

# Current-steering DAC

Bench results expose linearity and dynamic errors in LSB, gain error in `1`,
headroom in V, current in A, settling in s, charge in C and driver energy in J
as `Quantity` values. Raw waveform arrays retain their numerical units.

A three-bit binary-weighted NMOS current-output DAC for coarse current trim. The
parent supplies a 5 µA reference, the complementary digital controls and a
current receiver. This is a chosen example interface, not a requirement of the
repository's SAR ADC. Its sources form a two-dimensional common-centroid array;
steering switches above them send each bit's current to `outp` or `outn`.

The block supplies a second measured transistor-array example alongside the
mirror bank. Its rows and their routing are written by hand in its stick diagram
(`current_dac.stk`), which the framework's build actions draw. Its findings
inform future array-pattern claims, named helpers and full dummy rows.
[DAC requirements in the archived groups proposal](../../docs/proposals/done/groups.md#dac-requirements-for-steps-6-to-8)

Its schematic is a script, `current_dac.schi.star`
([schematic_scripts.md](../../docs/schematic_scripts.md)): the five sources, the
bits' steering pairs and MD, at sizes that follow from `unit`, `steering` and
`reference_units`. The build writes its generator,
`blocks.current_dac.current_dac`, which the layout and the tests import; a test
that needs the sources' names reads them from the circuit.

The block is three bits. Its schematic draws another count where its parameters'
`bits` says, 1 to 8, the default being three, which no parameters file states.
The bits that a count keeps keep their names; each further bit is a source of
twice the units and its pair of switches, the next source's name and letter (M4
and `e` for the fourth); and the dummy LSB is always the source after the bits',
`M<bits+1>`, on `xd` with MD, so that the bits' letters skip `d` (`a`, `b`, `c`,
`e`, ...). At three, the circuit, the layout and the tables are the same, byte
for byte, as before `bits` was. Its bench and spec measure three bits, and its
diagram refuses another count, naming `bits`. The count is for Ledare's specimen
of a script's array of subcells, `//framework_tests/private:current_dac_bits`,
which draws five
([decisions/blocks.md](../../docs/internal/decisions/blocks.md#current-steering-dac)).

## Circuit and interface

M0 takes the reference current into its drain and common gate, `ibias`. M1, M2
and M3 copy it with weights 1, 2 and 4; their drains `xa`, `xb` and `xc` feed
complementary pairs of NMOS steering switches. `a`, `b` and `c` are the bits,
LSB first; `an`, `bn` and `cn` their complements. A high true input steers its
current to `outp`, a high complement to `outn`. The controls swing from `vss` to
`vdd`; their drivers and decoder are outside this block.

M4 is a conducting dummy LSB, permanently connected to `outn` through MD, whose
gate is on `vdd`. Each steering switch's size scales with its branch current, so
the conducting switches have comparable drops. M4 makes the two outputs draw
eight LSBs together, regardless of code; it also makes the differential current
zero at code four. This costs a real 5 µA. It is distinct from the nonconducting
layout dummies at the source rows' ends.

The source units retain the mirror bank's 4×8 µm, two-finger sizes and 2.5 µA
per unit, with two units per LSB. Steering starts at 4×0.5 µm in two fingers and
scales with bit weight. These are a measured starting point for the array
experiment; neither sizing nor area is optimized.

For code k and reference Iref, nominal currents into the DAC are:

- `outp`: k Iref;
- `outn`: (8 − k) Iref;
- differential: (2 k − 8) Iref, from −40 to +30 µA;
- reference plus outputs: 9 Iref, or 45 µA.

Digital inputs, `vdd` and `ibias` join at the bottom edge, current outputs at
the top. Thus the digital inputs must pass the source array to reach the
steering rows; the layout keeps their columns beside it (see Layout).

## Spec and measurement

The example updates at 1 MS/s and reads current 500 ns after the last
control-source edge. Each complementary source ramps in 1 ns through a 100 Ω
driver; the permanently high dummy gate has the same impedance. The DAC pins
therefore see the drivers' resistance and the extracted input capacitance,
rather than prescribed ideal gate-voltage ramps. Static measurements use ideal
voltage clamps. They hold each output between 0.35 and 0.65 of the supply; the
static tests cover all codes with both outputs at the low, middle and high
levels, and with one low and the other high, in both orders. A sixth case, a
test of its own (`transfer_into_receiver`), as its testbench has the receiver's
resistors where the clamps' has none, checks the 100 Ω receiver's complete DC
transfer across PVT, so its code-dependent voltage drops cannot be hidden by the
dynamic test's loaded DC target. Transient measurements use 100 Ω from each
output to an ideal half-supply source, at most 4 mV of nominal DC droop. Their
independent final DC point uses the same load. This defines a resistive receiver
input; it does not establish its bandwidth, closed-loop response or a
voltage-output DAC's load response. Production transients use Gear integration
with at most one thousandth of the observation window per internal step, and at
most 600 ps, which the default 600 ns window gives. Fast bias peaks receive
separate 20 ps measurements and time-step refinement. Energy readouts at the
default step are estimates; nominal refinement changes them by about 2–3 %. The
causal table below uses Gear integration at 20 ps.

The same spec runs before and after layout, on each supported PDK:

- **Static linearity:** signed DNL and endpoint INL within 0.05 LSB, across
  process corners, −40/27/125 °C and 0.9/1/1.1 of the supply. A differential LSB
  is `(I[7] − I[0]) / 7`, nominally 10 µA. INL is relative to the line through
  codes zero and seven. Gain must also be within 3 % of nominal and code zero
  within 0.15 nominal LSB: endpoint fitting cannot hide a collapsed output range
  or a shifted baseline.
- **Random mismatch:** each signed DNL and INL entry's three-sigma spread is at
  most 0.25 LSB over 100 nominal-PVT realizations. The INL of codes zero and
  seven, which the line passes through, is 0 in every realization, so that its
  spread would measure nothing, and no test measures it
  (`TransferCurve.linearity`). The eight codes' operating points, each of its
  own testbench, see one sample realization, as each device's values in a sample
  depend on its seed and identity alone; eight independent DAC instances would
  measure different arrays at each code. Merging simulates the eight in one
  session, at each condition and each chunk of Monte Carlo seeds, which loads
  SKY130's models once instead of eight times. The largest per-code spread is
  not a simultaneous yield claim.
- **Gradients:** each gradient assumed by `blocks/process.txtpb` may add at most
  0.025 LSB, a tenth of the random-mismatch budget, in its worst direction.
  Central differences operate on every signed code error before taking a worst
  direction; differentiating the maximum absolute error could hide the response.
  These are assumed linear threshold and current-factor gradients, not PDK
  guarantees or a measure of quadratic gradients.
- **Updates:** full-scale 0↔7 and major-carry 3↔4 transitions, across PVT, use
  simultaneous 1 ns source ramps through the 100 Ω drivers. At 500 ns after the
  last source ramp finishes, the differential current is within 0.05 nominal LSB
  of the independent final-code DC value and stays in that band for the
  remainder of the 600 ns observation window, a fifth longer than the settling
  time. Its type, CodeTransition, can skew the complements' edges, refine its
  internal time step and integrate with the trapezoidal method too, which the
  bench's tests and the characterization tool ask of the spec's updates.
- **Current and headroom:** each code draws nine reference currents within 10 %,
  with a fixed ceiling of 49.5 µA, the 45 µA design current plus 10 %. `ibias`
  stays at least 0.4 V below the supply. The current budget includes the
  reference, both outputs and `vdd`; external decoder power is outside it. The
  nonrecovering control drivers' supply energy, including that of MD's `vdd`
  gate, the dummy LSB's switch, is measured separately over each complete
  transition, counting charging without credit for discharge returned to ground,
  time step by time step. (The energies below count the samples of the drivers'
  currents that charge, as CodeTransition did until 23 December 2026, which
  reads the worst of them 0.1 to 0.2 % higher.) Its fixed ceiling is one extra 5
  µA branch over the 1 µs period at nominal supply: 9 pJ on SKY130 and 16.5 pJ
  on GF180MCU. This is an explicit example budget; increasing a variant's bias
  cannot increase it.

The selected error allocation is 0.05 LSB systematic, 0.25 LSB random at three
sigma, 0.025 LSB from each of two gradients and 0.05 LSB at sampling: 0.40 LSB
in all, below half an LSB after gain and offset calibration. This is an
engineering allocation for this example, not a proof of joint yield or a
manufactured process distribution.

The area ceiling follows the repository's rule for blocks with no floorplan: the
selected cell's area, rounded up to whole square micrometres, plus a quarter.
That gives 5072.5 µm² on GF180MCU and 4265 µm² on SKY130, from the rows-engine
layout's baselines of 4058 and 3412 µm² when the limits were set; the cell that
the stick diagram draws takes 4407 and 2598 µm².

The receiver's range and resistance and these limits are the block's
requirements (`requirements/<pdk>.txtpb`, `CurrentDacRequirements`), which the
spec reads, with where each comes from. How the tests measure stays in the spec:
the codes' transitions, their 1 ns edges, the observation a fifth longer than
the settling time, the 100 samples, each code's current within 10 % of nine
reference currents, which checks the array against its reference beside the
fixed ceiling, and the gradients' tenth of the mismatch budget.

The bench and spec are data, `current_dac.bench` and `current_dac.spec`
([bench_format.md](../../docs/bench_format.md)), ported from the Python's, whose
checks they recorded the same, record by record, before layout and after it on
both PDKs, and on the same solver requests
([proposals/done/measurements.md](../../docs/proposals/done/measurements.md),
step 6). Its instances are of the DAC's own types: CodeTransfer
(`measurements/code_transfer.py`), a testbench a code, whose controls it drives
at each code's levels and whose `show` draws four panels over integer code
(differential current with endpoint fit, DNL and INL in fitted LSB, static
current, and reference input voltage), and CodeTransition
(`measurements/code_transition.py`), whose controls it drives from code to code,
against the final code's operating point
([decisions/specs.md](../../docs/internal/decisions/specs.md#measurement-types),
"CurrentSettling is no library type: ..."). Its tables choose the outputs'
levels by the output case,
`{0: lowest, 1: middle, ...}[condition()["output_case"]]`, its code transition
test pairs its codes with
`points("transition", columns = ["before", "after"], ...)` and its expectations
read the codes' figures across their collections, `worst(curve.current_budget)`,
`each(3 * sigma(curves.linearity))`. Its fixtures name their nets in letters and
digits, as a drawing does: its drivers' `drive<control>` and its receiver's
`<output>rx`. Its bench tests (`current_dac_bench_test.py`) and the
characterization tool run the bench's instances as the spec's tests call them,
at one condition, each alone through its type, as the spec measures it or with a
finer step, the trapezoidal method, skewed edges or other samples
(`bench_calls.py`;
[decisions/specs.md](../../docs/internal/decisions/specs.md#the-runner), "A
block's test or script that measures beyond its spec runs its bench's instances
as its spec's tests call them, ...").

## Acceptance results

The selected parameters pass the complete spec on both PDKs, before and after
extraction. Each netlist gets 270 complete DC transfers and 180 updates across
45 PVT conditions, plus 100 nominal mismatch samples and the linear-gradient
measurements. The table gives maximum magnitudes, schematic → extracted;
mismatch is the largest per-code three-sigma spread at nominal PVT, while the
other electrical rows are worst over PVT. The extracted figures are of the
routing picture's layout after step 8c of the sign-off
(proposals/done/signoff.md), before commit 5e67809eb's matched first via1s and
commit 725557e22's two cuts: cells of 3183 µm² on GF180MCU and 3054 µm² on
SKY130. Layout compares them with the rows engine's, which it replaced. On
today's layout, drawn from its stick diagram, 4407 µm² on GF180MCU and 2598 µm²
on SKY130, the post-layout reports give the worst DNL as 0.002693 and 0.003162
LSB and the driver energy per update as 1.235 and 0.442 pJ (Layout, "The diagram
against the picture"); on SKY130 the cell is 1 µm narrower and 400 nm taller,
and the energy 0.449 pJ before, since the lowering's lengths are one level
([lowering_objective.md](../../docs/proposals/done/lowering_objective.md), step
7).

| Measurement | GF180MCU | SKY130 | Limit |
| -- | -: | -: | -: |
| DNL (LSB) | 1.804×10⁻⁷ → 0.0002663 | 0.00001765 → 0.0006058 | 0.05 |
| INL (LSB) | 9.405×10⁻⁸ → 0.0001615 | 0.000008899 → 0.0003197 | 0.05 |
| Gain error | 1.205 % → 1.215 % | 0.943 % → 0.984 % | 3 % |
| Offset (nominal LSB) | 0.04821 → 0.04857 | 0.03772 → 0.03922 | 0.15 |
| Per-code mismatch, 3 sigma (LSB) | 0.03806 → 0.03761 | 0.04686 → 0.04682 | 0.25 |
| Reference, outputs and supply current (µA) | 45.482 → 45.486 | 45.377 → 45.392 | 49.5 |
| Error at 500 ns (nominal LSB) | 1.561×10⁻⁷ → 8.696×10⁻⁷ | 8.605×10⁻⁷ → 8.666×10⁻⁷ | 0.05 |
| Driver energy per update (pJ) | 0.4065 → 0.8843 | 0.1911 → 0.3428 | 16.5 GF; 9 SKY |

Every update also meets the last-excursion settling check by 500 ns, through the
end of the 600 ns observation. The broad runs establish that deadline; their 600
ps maximum step does not establish the fast bias peak or initial band entry.
Those receive separate refined measurements below. Drive energies are estimates
at the stated step, with the refinement checks described above, rather than
conservative numerical bounds.

## Layout

The desired layout has equal centroids in two dimensions, short and alike
source/bias routes, matched steering drops, dummies around the whole array, and
digital routes outside it. The layout is a stick diagram (`current_dac.stk`,
[stick_format.md](../../docs/stick_format.md)), which the BUILD names as its
`layout`: rows placed natively, no gap between them stated, which the lowering
widens to the room that the routing needs. It states what the routing picture
that drew the block until its port stated
([proposals/done/stick_blocks.md](../../docs/proposals/done/stick_blocks.md),
step 5; "The diagram against the picture", below). The rows are those that the
rows engine drew until the picture replaced it: a substrate tap row; the
switches of bits c, b and a, each row above a tap row, their sources and drains
up and their gates down; and the following six source rows, a name one finger at
the selected sizes, with a tap before, after and between each pair of rows:

```text
M3 M3 M0 | M0 M3 M3
M3 M3 M1 | M1 M3 M3
M2 M2 M4 | M4 M2 M2
M2 M2 M4 | M4 M2 M2
M3 M3 M1 | M1 M3 M3
M3 M3 M0 | M0 M3 M3
```

Every member is its own mirror image along x; the pairs of rows put its y
centroid in the same place too. Identical adjacent pairs share their drains and
their neighbours share sources, avoiding isolated active diffusion edges inside
the row. No symmetry between a bit's branch and the permanently connected dummy
branch is declared. Each source row has a nonconducting dummy finger at each
outer end (`row(..., dummies=1)`), reported by the cell for LVS. Top and bottom
dummy rows cannot yet be stated. Each pair's rows face each other, the upper
one's sources and drains down and the lower one's up, so that the pair's drains
share the channel between them and their gates face the tap rows. The three
steering rows stand above the array and share its substrate.

The diagram keeps every net's metal but the sources' own off their rows
(`keep_clear`), and every net's but `vss`'s off their gates, within the matching
test's 1 %:

- Each source row's sources are collected on one `m2` track over the row, fed at
  both ends to `vss`'s columns beside the array, so every finger of every member
  has the same metal over its gate. `vss`'s wires are 0.5 µm wide (`vss_width`),
  as their drops are most of the sources' static error (finding 4). `vss`'s pin
  is its right column beside the middle of the array, between whose halves the
  sources' current divides.
- `ibias`'s column stands on the axis, from its pin at the bottom edge, over the
  middle fingers' shared drains. Its edges cross M0's gates, over 0.736 % of
  their area on GF180MCU and 0.571 % on SKY130, and on SKY130 M1's and M4's,
  over 0.128 %, within the same-metal rule's 1 %. It lands on every row's gates
  there, which no current crosses, and on M0's drains, which the top and bottom
  rows' accesses bring to it over the rows, so that the reference current
  reaches M0 up the column alone.
- The bits' currents, `xa` to `xd`, leave each pair's channel, between the rows,
  for columns right of the array, which rise to the switches' sources: `xc` and
  `xb` collected from the upper row's outer drains, which the lower row's join
  by stubs, and `xa` and `xd`, one drain a row on the axis.
- The controls' and `vdd`'s columns rise left of the array from their pins at
  the bottom edge to their switches' gates, the highest row's outermost, so that
  no gate's feed crosses another control's column.
- The outputs' columns stand beside the switches, `outp`'s left and `outn`'s
  right. Each switch row's drains of each output are collected and fed to its
  column, which reaches the top edge as its pin. Every connection holds two cuts
  on both PDKs. The picture kept one on SKY130, `outn`'s `via2` from swa's
  drains to its column beside tapb's row (`outn@t_outn_swa`), whose two cuts'
  pads its drawing couldn't prove apart from the shapes beside them; the
  lowering lands two there in a cell of the same size, which passes DRC.

The array's rows and tap rows are their own images top to bottom, which the
diagram states (its `mirror_y` within `tap3` and `tap0`, about the middle
channel's track of `xd`), so that the gaps that the lowering derives keep every
member's centroid at the array's middle. From the top tap row of the array down
they come to 910, 1325, 925, 925, 1770, 925, 925, 1325 and 910 nm on GF180MCU,
in a cell 79.39 × 55.02 µm, and to 200, 240, 200, 200, 590, 200, 200, 240 and
200 nm on SKY130, in a cell 76.53 × 34.00 µm. GF180MCU's cell is 80.105 × 55.02
µm since the lowering keeps the room of DMF.5's end pads, 0.715 µm wider than
the 79.39 µm at the port.

The diagram is written for the parameter files' finger counts, a finger a name,
four reference fingers and two of each LSB switch, and its `require`s refuse
others before any row is placed. The source group remains **precise**, as DAC
current ratios set its linearity. Equal centroids alone do not establish equal
second moments, identical diffusion lengths or identical coupling per finger.
Measured shortfalls are recorded individually in `known_violations`, with their
causes, while the electrical spec measures their modeled effect: the dispersion,
the same diffusion lengths and the same wiring (finding 3), and the same
coupling (finding 4). The steering switches are **minimal**: they route currents
whose values the long source devices set.

### The diagram against the picture

The diagram states what the routing picture stated, which
`//framework_tests/private:stick_pictures_test` held it to before the port, with
no difference pinned for the block. What moved comes from the lowering's
freedom: a diagram binds less than a picture's drawing, and the lowering ranks
the rows' span above wire length, so it packs the channels and the columns
tighter. Both pass DRC, LVS, matching, symmetry, the electrical checks and the
whole spec after layout, with the same matching and symmetry shortfalls listed;
the figures are the checks' and the qualification table's, before the port (the
picture) and after it (the diagram), and GF180MCU's cell, its energy and its
settling as the diagram draws since the lowering keeps the room of DMF.5's end
pads:

|  | GF180MCU: picture → diagram | SKY130: picture → diagram |
| -- | -- | -- |
| Cell | 82.54 × 55.59 µm, 4588 µm² → 80.105 × 55.02 µm, **4407 µm² (−3.9 %)** (79.39 µm wide, 4368 µm², at the port) | 79.12 × 40.24 µm, 3184 µm² → 76.53 × 34.00 µm, **2601 µm² (−18.3 %)** |
| The switches' six gaps, from the top (nm) | 2715, 1885, 2715, 1885, 3675, 2375 → 2665, 1885, 2665, 1885, 3625, 2375 | 1760, 830, 1760, 830, 2390, 1025 → 925, 390, 925, 390, 1275, 395 |
| The array's nine gaps (nm) | 910, 1485, 925, 925, 1870, … → 910, 1325, 925, 925, 1770, … | 205, 710, 205, 205, 1340, … → 200, 240, 200, 200, 590, … |
| The controls' columns' pitch | 1.11 → 0.85 µm | 1.03 → 0.615 to 1.03 µm |
| Same drops, nearest its limit | 14.4 of 72.2 µV (20 %) → 14.3 (20 %) | 31.5 of 65.4 µV (48 %) → 31.5 (48 %) |
| Same metal, worst (limit 1 %) | 0.912 % (m2) → 0.736 % (m3 over M0) | 0.568 % → 0.571 % (m3 over M0) |
| Same coupling, worst (listed) | 1.43 → 1.36 fF a finger apart, 9 → 10 of 12 comparisons | 1.38 → 1.67 fF, 12 of 12 |
| Same wiring on `ibias` (listed) | 24.5 → 24.2 % apart | 22.9 → 23.0 % |
| DNL, worst over PVT (LSB) | 0.002695 → 0.002693 | 0.003166 → 0.003162 |
| Driver energy per update, budget's | 1.173 → 1.235 pJ | 0.405 → 0.449 pJ |
| Settling, worst over PVT | 2.034 → 2.030 ns | 2.152 → 2.605 ns |
| Gradients, post-layout | within 4 %, but the carry's threshold terms (`dnl_3_4`, `inl_3`, `inl_4`) about a quarter smaller | most about a quarter smaller, `inl_2`'s current-factor term a third larger and `inl_5`'s two thirds; every one under a hundred-thousandth of its allocation |

The ratios, gain, offset, currents and Monte Carlo spreads agree to the table's
precision. On SKY130 the cell is shorter by the switches' gaps, which the
picture's drawing held wider than their tracks need, and by the outer pairs'
channels. `vss`'s columns stand flush beside the array's diffusion, their pads
overhanging the end dummies' outer sources and drains, which are `vss`'s, by up
to 0.145 µm, where the picture's stood clear of them. On GF180MCU the tighter
columns left 44 of the lowering's landings without the end pad that DMF.5 asks
for at the port, which G13's pass couldn't draw: 16 where the controls' matched
pads couldn't be filled alike, 28 for want of room, so the sign-off's "Route end
pads" guideline was Not OK where the picture's pads were all drawn; since the
lowering keeps their room, every landing has its pad and the guideline is OK.
More of the controls' m3 lines keep their least width ("Relaxed metal line
width").

### The picture against the rows engine's layout

Both drew the same rows of the same circuit, and both passed the whole spec
after layout. Post-layout, worst over each test's conditions but the mismatch,
as the acceptance table measures them, though on SKY130 up to 1.1 of the supply,
1.98 V, above the 1.95 V up to which SKY130's models are valid, where the spec
now caps it; wiring capacitances are the extraction's, without the devices' own.
The picture's GF180MCU figures are of its layout before step 8c's metal around
the matched contacts, in a cell 3164 rather than 3183 µm²; the acceptance table
gives the 3183 µm² layout's, and its text today's:

|  | GF180MCU: rows engine → picture | SKY130: rows engine → picture |
| -- | -- | -- |
| Cell | 79.14 × 51.27 µm, 4057.5 µm² → 75.79 × 41.75 µm, **3163.9 µm² (−22.0 %)** | 78.70 × 43.35 µm, 3411.3 µm² → 74.47 × 41.02 µm, **3054.4 µm² (−10.5 %)** |
| Pins | 20 → 11: a column a control rather than two | 20 → 11 |
| The sources' matching shortfalls | dispersion, same diffusion lengths, same metal, no unrelated conductors → **dispersion, same diffusion lengths** | the same |
| Same drops, nearest its limit | 11.8 of 51 µV → 15.1 of 72.2 µV | 22.1 of 59.7 µV → 32.5 of 65.4 µV |
| Same coupling, worst (listed) | 0.221 → 0.809 fF a finger apart | 0.271 → 0.788 fF |
| DNL, INL (LSB) | 0.0003637, 0.0002238 → **0.0002666, 0.0001609** | 0.0004679, 0.0002428 → 0.0006066, 0.0003199 |
| Error at 500 ns (nominal LSB) | 5.867×10⁻⁷ → 7.836×10⁻⁷ | 1.289×10⁻⁶ → **5.243×10⁻⁷** |
| Driver energy per update | 1.3206 → **0.8728 pJ** | 0.5090 → **0.3535 pJ** |
| Each gradient's contribution, threshold; current factor (LSB) | 2.02×10⁻⁷; 6.27×10⁻⁸ → **6.93×10⁻⁸; 1.98×10⁻⁸** | 7.18×10⁻⁷; 5.34×10⁻⁸ → 9.26×10⁻⁷; 1.02×10⁻⁷ |
| Wiring: `ibias`; `outp`, `outn` (fF) | 83.6; 7.09, 6.24 → 86.0; 6.98, 6.78 | 107.7; 9.84, 8.09 → 104.3; 8.19, 8.14 |
| Wiring: `xa`, `xb`, `xc`, `xd` (fF) | 9.2, 13.0, 23.0, 6.0 → 13.2, 12.1, 18.9, 8.0 | 10.8, 15.7, 29.6, 8.7 → 14.2, 15.2, 24.8, 9.1 |
| Wiring: each control; `vdd` (fF) | 11.3 to 18.2; 13.6 → **5.8 to 9.4; 6.0** | 13.8 to 21.8; 17.7 → **6.3 to 10.8; 6.8** |
| The controls to `ibias`; `outp`, `outn` (fF) | 0.036; 1.52, 0.77 → 0.037; 1.14, 0.92 | 0.064; 2.54, 1.50 → 0.037; 1.80, 1.58 |
| Drawing the layout | milliseconds → 2.8 s, 27 lowerings | milliseconds → 1.4 s, 3 lowerings |

The picture's cell is shorter, as its channels are as tall as their tracks need,
and narrower, with one column a control and `ibias`'s on the axis. Its controls
carry half the wiring, so their drivers spend a third less energy an update. Its
sources meet two more matching rules, same metal and no unrelated conductors:
nothing but `vss`'s tracks crosses their gates, but for `ibias`'s column's edges
over a sixth of a percent of the middle members' on SKY130. What it costs: the
bits' drains run to columns beside the array, so `xa` and `xd`, the fewest
fingers, have more wiring, and the drain coupling per finger differs more
(finding 4); and on SKY130 its sources' return is a little more resistive than
the rows engine's, its static DNL and INL about 30 % larger, at about a
hundredth of their limit. Its gradients' contributions are a twenty-thousandth
of their allocation or less (finding 7).

### The rows engine's alternatives

The rows engine's layout offered, beside the common centroid, `GROUPED`, which
kept the same sources in six rows but put their fingers together along y; zero
or more end dummies; the engine's open row turning, pairs facing each other, or
sources towards the taps; and clear or unrestricted digital columns. The
schematic was identical for all these layout choices. The picture draws one
layout, the parameter files' choices, and their fields (`placement`, `dummies`,
`turning`, `clear_columns`) are removed from the parameters, so that a sweep or
a parameter file that names one fails to parse rather than drawing the same
layout for each of its variants (proposals/done/composition.md, decision 7). The
sweeps measured them on the rows engine's layout.

`PAIRS_FACING` kept the explicit reference picture: two facing active rows
between each pair of taps. It was not the smallest turning. On GF180MCU,
`SOURCES_TO_TAPS` and `OPEN` both reduced the cell from 4057.51 to 3960.96 µm²,
and all three satisfied the selected linear-gradient allocation. These sweep
comparisons covered area and gradients alongside their physical reports; the
complete electrical suite covered the chosen parameters.

Both PDK sweeps completed all six alternatives. All 12 layouts had zero DRC
violations, passing LVS and passing selected area and gradient expectations.
Their raw matching reports retained the geometric and parasitic shortfalls of
the rows engine's layout; this is not a claim that every alternative satisfied
precise matching or the full electrical spec.

| Sweep variant | GF180MCU area (µm²) | SKY130 area (µm²) |
| -- | -: | -: |
| `centroid` | 4057.51 | 3411.25 |
| `grouped` | 4798.65 | 4042.91 |
| `no_dummies` | 3196.17 | 2701.26 |
| `digital_columns_inside` | 3536.60 | 2892.85 |
| `sources_to_taps` | 3960.96 | 3338.85 |
| `open_turning` | 3960.96 | 3338.85 |

Removing the end dummies saved 21.2 % area on GF180MCU and 20.8 % on SKY130,
while exposing outer gates to a different diffusion environment. The matching
report measures that edge exposure. Passing linear-gradient simulations does not
model the associated stress benefit or establish a reason to remove the dummies.

## Layout findings

### 1. A centroid does not determine how the fingers share diffusion

An initial picture put `M1 M4 M0 | M0 M4 M1` in both middle rows. Every member
still had a common centroid, but neither a finger of M1 nor one of M4 had
neighbouring gates on both sides: their different drains broke the diffusion
inside the row, beyond the end dummies' reach. The matching test found all eight
fingers at an edge. The picture above pairs identical fingers before sharing a
source with the next pair; its drawn channels meet the dummies rule, not just
the requested number of end dummies. This is a picture choice. A two-dimensional
helper must decide how units share diffusion as well as where their centres go.

### 2. Clear columns admitted other branches of the same matched group

The digital controls and `vdd` enter below the sources and climb to the steering
rows. The rows engine's group whose columns were clear kept their columns beside
its diffusion, but its own nets, including every branch's drain, remained
inside. On GF180MCU those drain columns covered 7–10.5 % of the central members'
gate area, against zero on M2 and M3; on SKY130, 8.88–13 % against 0.156 %.
Metal of other branches covered up to 8.75 % and 10.3 % of a member's gate area,
so the source group fell short of both same metal and no unrelated conductors.
That was the group's intended keep-out rule, not a failed keep-out check: clear
columns distinguish the group's own nets from outsiders, not one member from
another. The diagram keeps every net's metal off the gates but one `vss` track
across each row, alike over every finger, and stands `ibias`'s column over the
middle drains, whose edges cross M0's gates over 0.736 % of their area on
GF180MCU, and on SKY130 0.571 % of M0's and 0.128 % of M1's and M4's, within the
same-metal rule's 1 %, so the group meets both rules (the picture's crossed
SKY130's alone, over 0.156 and 0.125 %).

### 3. Equal centroids leave unequal second moments and diffusion extents

M0, M1 and M4 are centre fingers, M2 and M3 outer fingers. Their centroids
coincide in x and y, but the second moments along x differ by 105 % (GF180MCU)
and 119 % (SKY130) of the group's mean squared radius, in the diagram's array,
shorter than the rows engine's, where they differed by 103 and 109 %. The
diffusion-length stress metric differs by 32.6 and 32.7 %, despite a gate beside
every finger. These precise-matching shortfalls remain listed; a linear-gradient
test cannot establish quadratic-gradient rejection or an unmodelled edge/stress
benefit.

The sources fall short of the same wiring too. `ibias` reaches their gates from
its column on the axis, so a gate's wiring to the pin grows with its distance
from the axis along its row's gate bar: M0's 7.39 ohms a finger to M2's 9.75 on
GF180MCU, 24.2 % apart, and 13.8 to 17.9 on SKY130, 23 %, against the rule's 10
%. `vss`'s track over each row of sources is fed from `vss`'s columns at both
ends of the rows, so on GF180MCU M2's outer pairs are 4.99 ohms a finger from
the pin and M0's and M1's centre fingers 5.66 and 5.67, 12 % apart; on SKY130,
36.4 to 36.9 ohms, 1.4 % apart. No current crosses the gates, and the sources'
same drops, which weigh their wiring by their currents, meet their limits
(finding 4).

### 4. Different drain wiring per finger, with acceptable DC drops

At midcode the source group's wiring drops meet their matching limits. The
closest comparison on the diagram's layout is M0 against M2 on `vss`, 14.3 µV
apart against a 72.2 µV limit on GF180MCU, and M1 against M2, 31.5 µV apart
against 65.4 µV on SKY130; in the rows engine's layout it was M2 against M3,
11.8 µV against 51 µV, and M3 against M4, 22.1 µV against 59.7 µV. Drain
coupling per finger is unlike: the worst is M1's 2.171 versus M3's 0.805 fF to
`vss` on GF180MCU, and 2.647 versus 0.973 fF on SKY130, where the rows engine's
layout had 0.533 versus 0.312 fF to `vss` and 0.633 versus 0.362 fF to `ibias`.
The routes have comparable lengths but the members have different finger counts
and destinations: bit steering pairs, one fixed switch, and a diode. Each bit's
drains now leave the array for a column beside it, which lengthens most the
wiring of M1's and M4's few fingers. This is a routing trade-off, listed as same
coupling, not waived DC drops.

With both outputs ideally held at half the supply, the nominal extracted
transfer has the following errors. These are nominal measurements, not the worst
over PVT; systematic schematic DNL and INL are below 2×10⁻⁹ LSB.

| PDK and layout | Maximum DNL (LSB) | Maximum INL (LSB) | Gain error | Static current |
| -- | -: | -: | -: | -: |
| GF180MCU, picture | 0.0001882 | 0.0001081 | +0.4736 % | 45.1894 µA |
| GF180MCU, rows engine | 0.0002767 | 0.0001610 | +0.4626 % | 45.1847 µA |
| SKY130, picture | 0.0004762 | 0.0002597 | +0.3182 % | 45.1262 µA |
| SKY130, rows engine | 0.0003671 | 0.0001837 | +0.2989 % | 45.1185 µA |

An unverified diagnostic copy sets all resistors within the `vss` return network
to 1 mΩ, leaving other elements unchanged. On GF180MCU, the picture's 237 such
resistors take maximum DNL from 0.0001882 to 0.00001032 LSB, and INL from
0.0001081 to 0.000005162 LSB (the rows engine's 204 took 0.0002767 to 0.00003235
and 0.0001610 to 0.00001632). On SKY130, its 10,861 take DNL from 0.0004762 to
0.0001927 LSB and INL from 0.0002597 to 0.00009636 LSB (the rows engine's 12,466
took 0.0003671 to 0.00001153 and 0.0001837 to 0.000005913). The return network
thus accounts for most of the nominal static error, but for about 60 % of the
picture's on SKY130, where this diagnostic doesn't name what accounts for the
rest. The intervention includes tap and substrate connections; it does not
separate source and body effects or validate the substrate extraction. This
circuit copy is not a physically checked alternative.

### 5. An ideal current probe can conceal numerical ringing

With ideal output voltage sources, GF180MCU's trapezoidal transient solution can
alternate at late raw samples even when interpolation at 500 ns gives almost
zero error. At tt and 1.1 of the supply, a 0→7 update had ±0.081 LSB at 100 ps
internal steps; smaller steps changed rather than reliably removed it. The
last-excursion settling check correctly failed it. A 100 Ω receiver input
defines a finite load and damps this output-current ringing; its independent DC
target uses the same resistance. The control and dummy-gate drivers also have
100 Ω impedance, with their charging energy measured separately. Tests check
every late raw sample at this condition, and separately refine sampled error,
earliest settling and the fast bias kick. This is a bench correction, not an
improvement attributed to the layout or a relaxation of the accuracy budget.

### 6. Keeping digital columns outside costs area and drive energy

In the rows engine's layout, keeping columns beside the sources added width at
the same cell height: 10.16 µm on GF180MCU and 11.96 µm on SKY130. This cost
14.7 % and 17.9 % area, respectively, while reducing the digital controls'
direct wiring capacitance to `ibias` by factors of 161 and 170. The picture kept
them beside the sources too, with one column a control where the rows engine
drew two, in a cell smaller than either of the rows engine's (3163.85 µm²,
before step 8c's metal around the matched contacts), and the diagram keeps them
there. The table sums cross-capacitance from all six controls; it excludes
intrinsic MOS C.

| PDK and digital routing | Cell area (µm²) | To `ibias` (fF) | To `outp` (fF) | To `outn` (fF) |
| -- | -: | -: | -: | -: |
| GF180MCU, picture | 3163.85 | 0.03665 | 1.13639 | 0.91589 |
| GF180MCU, rows engine, clear | 4057.51 | 0.03601 | 1.51815 | 0.76612 |
| GF180MCU, rows engine, inside | 3536.60 | 5.81448 | 1.81265 | 1.46819 |
| SKY130, picture | 3054.39 | 0.03671 | 1.80390 | 1.57856 |
| SKY130, rows engine, clear | 3411.25 | 0.06391 | 2.53583 | 1.50236 |
| SKY130, rows engine, inside | 2892.85 | 10.85536 | 2.90502 | 1.81851 |

At nominal PVT, a 4→3 transition with the specified 100 Ω drivers and receiver
gives the following values, captured with Gear integration at a 20 ps maximum
internal step. Residual charge is the signed integral of current error after the
last source edge, through 50 ns; it excludes charge during the ramps and is not
the complete glitch area.

| PDK and layout | Peak `ibias` kick | Error at 20 ns (LSB) | Residual charge, 0–50 ns | Drive energy |
| -- | -: | -: | -: | -: |
| GF180MCU, picture | 2.6022 mV | −0.00005423 | +1.2088 fC | 0.6698 pJ |
| GF180MCU, rows engine, clear | 2.8792 mV | −0.00009219 | +0.8303 fC | 1.0059 pJ |
| GF180MCU, rows engine, inside | 3.7530 mV | −0.015494 | −5.9497 fC | 0.6097 pJ |
| GF180MCU, rows engine, inside with control-to-bias wiring caps removed | 3.4116 mV | −0.0001510 | +1.2830 fC | 0.5683 pJ |
| SKY130, picture | 2.1316 mV | −0.0001091 | +0.7967 fC | 0.2634 pJ |
| SKY130, rows engine, clear | 2.5251 mV | −0.0001262 | +0.1102 fC | 0.3884 pJ |
| SKY130, rows engine, inside | 3.4587 mV | +0.0107335 | +6.2724 fC | 0.2975 pJ |
| SKY130, rows engine, inside with control-to-bias wiring caps removed | 2.3404 mV | −0.0001563 | +1.1064 fC | 0.2841 pJ |

The capacitor-removal rows are explicitly unverified diagnostics: only the six
extracted capacitors from the controls to `ibias` are removed in each PDK. Other
transistor and wiring elements stay unchanged. The 20 ns error falls by factors
of 103 on GF180MCU and 69 on SKY130, identifying that coupling as the main cause
of the inside layout's slow residual. Applying the same intervention to the
clear layouts removes only 0.03601 and 0.06391 fF, changing their peaks to
2.8727 and 2.5211 mV, respectively, and to the picture's, 0.03665 and 0.03671
fF, to 2.5899 and 2.1285 mV. In the rows engine's layout, clearing the columns
traded area and about 0.396 pJ (GF180MCU) or 0.091 pJ (SKY130) of driver energy
on this update for less bias disturbance; the picture's bias peak is lower
still, for less of both. The 20 ns readout diagnoses that trade-off; it is not
the 500 ns acceptance limit.

### 7. The two-dimensional centroid buys measured gradient headroom

The rows engine's placement control, `GROUPED`, kept each source's fingers
together along y. The table gives the largest nominal post-layout DNL or INL
change from each assumed linear gradient, after differentiating each signed code
entry and reducing over direction. The threshold assumption is 10 V/m, or 10
mV/mm; 1 mV/mm equals 1 V/m. Current factor is 1 %/mm. The common centroids'
figures are the spec's gradient test after layout, the rows engine's measured
just before the picture replaced it, as in Layout's table; the grouped ones are
its sweeps'.

| PDK and placement | Threshold contribution (LSB) | Current-factor contribution (LSB) |
| -- | -: | -: |
| GF180MCU, common centroid, picture | 6.94×10⁻⁸ | 1.97×10⁻⁸ |
| GF180MCU, common centroid, rows engine | 2.02×10⁻⁷ | 6.27×10⁻⁸ |
| GF180MCU, grouped, rows engine | 0.002226 | 0.0003453 |
| SKY130, common centroid, picture | 9.26×10⁻⁷ | 1.02×10⁻⁷ |
| SKY130, common centroid, rows engine | 7.18×10⁻⁷ | 5.34×10⁻⁸ |
| SKY130, grouped, rows engine | 0.002813 | 0.0003017 |

All meet the example's 0.025 LSB allocation per gradient. The common centroid
supplies substantially more linear-gradient margin; the grouped control's pass
did not establish equivalent matching or quadratic-gradient performance. This is
electrical evidence for the placement helper, beside the geometric checks and
their known shortfalls. The picture draws the common centroid alone (Layout).

### 8. Where the reference current and the sources' return run sets the drops

The symmetry test's same drops compare the members' mean potentials on the nets
that they share, with every device's current flowing out at the net's pin. Three
of the picture's drafts fell short of them or came near, through where M0's
current or the sources' return ran:

- `ibias`'s column beside the array, each row's gates fed to it on a track, and
  M0's drains strapped to its gates: the reference current crossed the top and
  bottom rows' tracks, and put M0's gates 95.4 µV below M2's on SKY130, past the
  65.4 µV limit.
- The column on the axis, M0's drains still strapped to its gates: the current
  crossed those rows' gates' accesses and straps, and put M0's gates 22.5 µV
  below M2's on GF180MCU, which moved the fingers of M0 and M3 in those rows
  enough for 0.000323 LSB of nominal DNL on GF180MCU and 0.000502 on SKY130.
  With M0's drains accessed apart from its gates, over their rows, as drawn,
  0.000188 and 0.000476 in the picture's layout.
- `vss`'s pin on the bottom tap row's rail: the sources' 45 µA along its `m1`
  put them 0.98 to 1.03 mV above it on SKY130, against 0.15 to 0.17 mV in the
  rows engine's layout and 0.14 to 0.18 mV with the pin on `vss`'s column beside
  the middle rows, as drawn.

At each layer's least width, `vss`'s wires left M1's and M2's sources 48.7 µV
apart on SKY130, and 32.5 µV at 0.5 µm (`vss_width`), for 0.4 % more area. On
GF180MCU they left them 24.5 µV apart, against a 72.2 µV limit, nearer it than
the rows engine's layout came (11.8 of 51 µV), and the worst DNL and INL over
PVT at 0.0004298 and 0.0002745 LSB, past that layout's 0.0003637 and 0.0002238;
at 0.5 µm, 15.1 µV, 0.0002666 and 0.0001609 LSB, for 0.5 % more area (3148.9
against 3163.9 µm², before step 8c's metal around the matched contacts). The
width cost the picture's lowering on GF180MCU: it drew the layout in 27
lowerings, completing 37 orders, rather than 3 and 7, in 2.9 s rather than 1.3
s.

## Validation and reproduction

The independent tests inspect actual channel shapes and dummy ties, check
analytic signed DNL/INL cases and gradient derivatives, verify the applied
voltages and current directions, check that the same Monte Carlo sample is
retained across codes, and refine the transient time step. The physical suite
adds DRC, LVS, geometric and parasitic matching, purity, type checking and the
layout's golden; the layout's own test reads the cells that the layout actions
drew, their centroids, dummies, pins and the m3 over the sources' gates, and
checks that the diagram refuses other finger counts. `framework_tests` tests
Ledare on the diagram (`current_dac_stick_test`), draws and checks it in the
stick harness (`stick_current_dac_check_test_<pdk>`), pins the points that its
symmetry statement leaves without an image
(`stick/current_dac_unpaired.commented.txt`), and pins its layout at twice the
units' and the switches' lengths, which it draws, and at other finger counts,
which it refuses (`current_dac_size_variants_golden`).

The layout ran through DRC, LVS, extraction, matching and the selected spec
tests in an in-process sweep of the parameter files' design, of the sweep files
`sweeps/gf180mcuD_layout.txtpb` and `sweeps/sky130A_layout.txtpb`, which
selected area and gradient measurements; the rows engine's alternatives that
they compared have no parameters now (Layout). The sweep files and the sweep
went at proposals/done/bazel_sweeps.md's step 3; git keeps them, and the figures
here are of their runs. A `ledare_sweep` of the same variants checks them again
([Sweeps](../../docs/sweeps.md)). Run the selected design's checks with
`bazel test //blocks/current_dac/...`. Its simulations after layout have reduced
wiring ([Extracted wiring](../README.md#extracted-wiring)). For its electrical
acceptance, check a `ledare_sweep` of it that states no `pex`, which has all of
the wiring. Build the manual `current_dac_<pdk>_render` targets to inspect the
layouts, and `current_dac_<pdk>_stick` to read the diagram's declarations and
expansion on each PDK. Experimental netlist perturbations are diagnostic circuit
copies; the full extraction is the physical acceptance.

The retained characterization tool reads a physical sweep's record and its
baseline variant's parameters, GDS and extraction, which the record doesn't
hold: a `ledare_sweep`'s variant's own outputs, here of a sweep of the design at
the block's parameters, whose variant, `centroid`, is the tool's default
baseline, in `scratch/sweeps/current_dac/BUILD.bazel` (see
[Sweeps](../../docs/sweeps.md)):

```python
load("//ledare/sweep:sweep.bzl", "ledare_sweep")

[ledare_sweep(
    name = "layout_" + pdk,
    block = "//blocks/current_dac",
    pdk = pdk,
    variants = {"centroid": json.encode({})},
) for pdk in ("gf180mcuD", "sky130A")]
```

It checks the actual GDS fingerprint against passing LVS and the extraction's
origin before running the nominal measurements, the bench's instances as the
spec's tests call them at the nominal condition. Diagnostic copies get new
module names and lose that origin; helper tests ensure that the selected
interventions preserve all other circuit elements and cannot be reused as
verified extraction.

```sh
s=//scratch/sweeps/current_dac:layout_gf180mcuD
v=${s}_centroid_gf180mcuD
bazel build ${s}_all ${v}_parameters.binpb ${v}.gds ${v}_extraction.binpb
o=bazel-bin/scratch/sweeps/current_dac/layout_gf180mcuD
timeout 1200s bazel run //blocks/current_dac:current_dac_characterize -- \
  ${o}_all.txtpb \
  --parameters=${o}_centroid_gf180mcuD_parameters.binpb \
  --gds=${o}_centroid_gf180mcuD.gds \
  --extraction=${o}_centroid_gf180mcuD_extraction.binpb \
  --phase diagnostics --updates 4:3
```

On sky130A, the same with `layout_sky130A` and `timeout 3600s`. Without
`--parameters`, `--gds` and `--extraction`, the tool reads a directory that an
in-process sweep saved, of the sweep files above, which a revision before
proposals/done/bazel_sweeps.md's step 3 ran: its report `report.txtpb`, with
each variant's parameters, and each variant's `layout.gds` and
`extraction.binpb` beside it. Such a revision saved each variant's
`extracted.spice`, which the tool no longer reads: in its place, the variant's
extraction's typed result.

Use a completed report for the full comparison. `--variant` selects its
baseline, defaulting to `centroid`; `--phase static` measures its complete
nominal transfer. `--phase transitions` checks every adjacent update in both
directions and 0↔7 on its schematic and extracted circuits, then refines the
largest observed bias peak and characterizes ±0.5 ns complement skew at the
major carry. `--updates 4:3` restricts that work for expensive extracted
networks. `--phase diagnostics` applies the two diagnostic interventions to the
baseline. `--phase all` runs every phase. Simulations are sequential in each
process; full SKY130 transient matrices can take substantially longer than the
restricted example above. Its dense extracted network can make even a single
refined update take minutes, especially alongside acceptance tests; the SKY130
example therefore allows an hour while remaining restricted to one update.

## Sign-off

What a foundry's sign-off asks of the block, a line per check on each PDK, with
what checked it and what came of it, is in its sign-off table, which
`bazel run //blocks/current_dac:current_dac_signoff_table` prints
([Rendering the tables](../../docs/writing_a_block.md#rendering-the-tables)).
