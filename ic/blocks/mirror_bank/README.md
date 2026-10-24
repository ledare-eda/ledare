# Mirror bank

A bank of binary-weighted NMOS current sinks fed by one reference current:
the reference current flows into `ibias` through the diode-connected M0,
and M1 to M4 mirror it, `outa` and `outb` once, `outc` twice and `outd`
four times. Every transistor is a whole number of copies of one unit
transistor, so that the ratios don't depend on the unit's size or edges:
the reference is two units, and the outputs two, two, four and eight.
The layout puts a dummy finger at each end of its rows, the rows' own,
all its terminals on `vss`, which the schematic doesn't have (see
[Dummies](#dummies)); the retained automatic generator can still draw MD
instead, a schematic dummy, for the historical comparison. The authored default requires ROWS.

* `mirror_bank.py`: the schematic, with (M1, M2) as symmetric pairs:
  swapping the two unit outputs, with their ports, maps the circuit to
  itself; its matched groups (see [Matching](#matching)); and MD, only if
  the parameters choose the schematic's dummies over the rows'
  (`dummies`).
* `mirror_bank_bench.py`: an ideal current source into `ibias`, and every
  output held at one voltage through a 0 V source of its own that measures
  its current: the operating point, and a DC sweep of the outputs from 0
  to the supply. `output_step` ramps any output either way with the
  others held at half the supply, retaining the waveforms and measuring
  the bias kick, current errors and recovery (see [Output steps](#output-steps)).
* `mirror_bank_layout.py`: public native placement and the default layout.
* `bank_authored_layout.py`: the complete authored routing, balanced crossing
  and typed helper records, ported from `t3/routing-research-checkpoint`.
* `mirror_bank_picture.py`: the shielded authored routing drawn as a
  [routing picture](../../ledare/docs/proposals/routing_pictures.md), a
  prototype. It draws `draw_bank`'s pins and nets in no more room: its
  orders separate their items only on the layers where they face, so on
  GF180MCU its cell is 0.5 µm narrower (2094.7 rather than 2109.3 µm²), and
  on SKY130, in the same box, the middle channel's tracks sit nearer the
  crossing and two output tracks 135 nm higher. DRC and LVS pass on both
  PDKs. It states its shield, `shield("ibias", by="vss")` (pictures.md,
  "Techniques"), which `expand` checks against the picture and `finish`
  against the drawn cell.
* `mirror_bank_spec.py`: with the reference current of the parameters
  (5 µA): each output's ratio to the reference with the outputs at half
  the supply, and the input's voltage, over corners, temperatures (-40,
  27 and 125 °C) and supplies (0.9, 1 and 1.1 of the nominal one); over
  the same conditions, the range of output voltages over which each output
  stays within 3 % of its nominal current; the 3-sigma spread of each
  ratio from mismatch over 100 Monte Carlo samples at tt and each
  temperature, and at ff and fs at -40 °C; each ratio's error per unit
  of a gradient across the die; the current that the bank takes, the
  reference's and the outputs'; and the cell's area. At the nominal
  condition, a rising and a falling step on `outd` check regressions in
  the bias kick and the other outputs' errors and recovery.

The output ports are named by letters, not by their weights (`out1a`):
a parent's drawing connects a block's pins by pin lists, whose labels are
lower-case letters only.

## Authored routing

The default uses `Layout.place_rows` and the public routing API for the complete
six-row bank. The unit-output crossing uses schematic assistance and composed
reflections/half-turns. Mirrored bias and ground collectors balance its surrounding
metal; every row pair has two ground feeds to preserve the bank's wiring-drop
matching. The old generator is retained as `automatic_mirror_bank_layout` for
explicit comparisons and the historical studies below.

See [qualification](qualification/README.md) for the supported parameter topology,
full-spec sweeps, parasitic comparison and reproduction commands. The default
uses ROWS dummies, PAIRS_FACING turning and four reference fingers. Other dummy,
turning and contact-count arrangements need a different authored construction;
they raise a named error and do not silently use automatic routing.

The authored cell is 72.435 × 29.12 µm (2109 µm²) on GF180 and
70.14 × 25.05 µm (1757 µm²) on SKY130. The unchanged device array has its original
placement and dummies; external columns make the cell wider and removing the
above-array crossing makes it shorter. Unit-output pins are local M2 crossing
wires; other ports are segments of external M3 trunks. They are not the old
full-height pin columns. Parent wiring must use their actual layers and extents.

## Context and spec

The bank biases several blocks from one reference current (the
comparator's preamplifier, an OTA), or gives a small current-steering DAC
its unit sources: `outa`, `outc` and `outd` as three binary bits, and
`outb` a unit for a bias, or for the DAC's dummy LSB, so that the bank's
outputs add up to eight units. The spec's DC limits follow from the first
use; its nominal transient ceilings protect against regressions. The
layout considers both (see "The picture wanted"), but a DAC would
need limits that the spec doesn't have: its matching measures each output
against the reference, whose own error a DAC sees as a gain error, and not
the outputs against each other (a DAC's DNL and INL); its sampling time
would set how far a step on one output may disturb the others (finding
3), which the nominal regression ceilings don't establish; and a DAC's switches,
not a PMOS diode, would set the output range it needs.

The [current-steering DAC](../current_dac/README.md) now measures those
requirements with complementary switches and the same long source units.
It draws its own source array, and checks signed DNL and INL, mismatch,
gradients and recovery at its specified sampling time before and after
layout; the bank's ratio spec does not stand in for those checks.

* **Ratio.** With the outputs at half the supply, each output's current is
  its weight times the reference current within 2 %. The outputs' drains
  are then at another voltage than the reference's (its gate-source
  voltage, 0.68 to 1.07 V), which the units' finite output resistance
  turns into current.
* **Output range.** Each output sinks within 3 % of its nominal current
  (its weight times the reference current) from 0.2 to 0.8 of the
  supply. The blocks it biases take their bias current into an NMOS diode
  to `vss` (the preamplifier's M5, the OTA's M6), which a sink can't feed:
  a parent turns each sink into a source with a PMOS mirror, whose
  diode-connected input is the output's load and puts it a source-gate
  voltage below the supply. That voltage depends on the diode's length and
  current density, and is highest at a slow PMOS corner. On sky130A, at
  fs and -40 °C, an 8 µm long diode (as long as the units, for matching
  like theirs) at 2.5 µA, a unit's current, drawn as two fingers, needs
  1.50 V if it is 4 µm wide, as the units are, 1.41 V if 8 µm, 1.34 V if
  16 µm, 1.29 V if 32 µm and 1.25 V if 64 µm. sky130A's models depend on
  the width of a finger, and narrower fingers need less: in fingers of
  2 µm, as the units' are, 16 µm needs 1.31 V and 20 µm 1.29 V. The low
  limit, 0.2 of the supply, leaves the diode 1.30 V at 0.9 of sky130A's
  1.8 V supply, so a parent's diode there needs a W/L of about 4 per
  2.5 µA in two fingers (32 × 8 µm puts the output at 0.33 V), or 2.5 in
  fingers of 2 µm (20 × 8 µm, 0.33 V); one of the units' own size would
  leave the output 0.12 V, below the bank's compliance at any condition
  (at least 0.20 V). On gf180mcuD, even 4 × 8 µm at 2.5 µA needs at most
  1.56 V (at ss and 125 °C), which leaves the output at 0.47 of 0.9 of
  its 3.3 V supply. The high limit is above where these long diodes put
  the output (at most 0.56 of the supply: 64 × 8 µm in fingers of 2 µm
  on sky130A, 0.88 V at sf and 125 °C, at 1.1 of the supply) and near
  where a short one does at its lowest threshold (2 × 0.15 µm at 100 nA
  times W/L: 0.32 V at sf and 125 °C, 0.84 of 1.98 V). The lowest
  voltage of the range is each output's compliance, and the highest is
  the output-impedance requirement: from half the supply to 0.8 of it, an
  output may sink at most 3 % more than its nominal current, less the up
  to 0.7 % more that it sinks at half the supply (0.8 % on gf180mcuD), so
  its output resistance must be at least about 13 times the supply over
  its current (4.7 Mohm for `outa` on sky130A). gf180mcuD is held to the
  same fractions of its supply.
* **Input.** The reference's gate voltage, `ibias`, is at least 0.4 V
  below the supply, the room a PMOS current source feeding it needs.
* **Matching.** Each ratio's 3-sigma spread from mismatch is at most 3 %
  of its weight, as much as the band leaves the ratio systematically (the
  ratio's 2 % at half the supply and a percent more for the rest of the
  outputs' range), so that the bank's error is at most 6 %. Neither block
  that the bank biases says how far its bias current may be off: the
  preamplifier's spec holds its supply current to 10 % of the bias
  current times 1 + `tail_ratio`, and the OTA's to 20 %, both with an
  ideal bias, and they use some of that themselves: the preamplifier up
  to 2.1 % (164.5 µA against 168 µA), the OTA on sky130A 9.8 % (27.05 µA
  against 30 µA). Taken as what the bias current's error may add, the
  preamplifier's limit leaves it 7.9 %. The bank's ratio may take 3 % of
  that, and the bank's spread adds to that of the parent's PMOS mirror:
  1.2 % at 3 sigma for a 1:1 mirror of 4 × 8 µm at 2.5 µA on gf180mcuD,
  2.3 % for one of 32 × 8 µm on sky130A (at -40 °C, over 100 samples),
  3.3 % with the bank's 3 % in RSS. That leaves the preamplifier 1.6 % for
  the reference current, the PMOS mirror's own ratio error and the
  preamplifier's own mismatch, which its spec doesn't measure in the
  supply current, and 0.7 % if the spreads add as worst cases. So the
  budget is tight there: a system that biases the preamplifier from the
  bank would have to hold the reference current to about a percent, or
  revisit the preamplifier's limit. The OTA on sky130A is left 3.4 %. The
  spread grows as the units' overdrive falls, at low temperature and at
  the fast NMOS corners: at -40 °C it is 3 % larger at ff than at tt on
  gf180mcuD, and 5 % larger at fs on sky130A (in the schematics, over the
  same 100 samples at each corner), so the samples are at tt at the three
  temperatures, and at ff and fs at -40 °C. A standard deviation from 100
  samples is known to about 7 %.
* **Gradients.** Each ratio's error, as a fraction of its weight, per
  unit of a linear gradient across the die, of threshold and of current
  factor, worst over its direction (`gradient_sensitivities`; the bank
  has no PMOS), with the outputs at half the supply, at the nominal
  condition: what the common-centroid array cancels, which Monte Carlo
  mismatch doesn't model. At the gradients that every spec assumes
  ([process.py](../process.py), 10 mV/mm and 1 %/mm), the error from
  each may be a tenth of the 3 % that the spread may be, on top of the
  spread, so both together add at most a fifth to it, as in every spec:
  300 ppm of the weight per mV/mm (the spec's 300 µm/V) and 3000 ppm
  per %/mm (see [Gradients](#gradients)).
* **Current.** The bank has no supply: what it costs is the current that
  its parent's supply feeds it, the reference's and every output's,
  which the blocks that it biases draw. With the outputs at half the
  supply that is at most 49.5 µA at any condition: the 45 µA that the
  parameter file chose (5 µA of reference, 2.5 µA a unit, and eight times
  that in the outputs), within 10 %, as the OTAs' 30 µA is held to
  33 µA. More reference current would match better (see "Sizes"); the
  limit makes a variant pay for it. It takes 45.3 µA at most, before and
  after layout, on both PDKs.
* **Area.** No use gives the bank room, so its area is at most a quarter
  more than it was when the limit was set, 1792 µm² on sky130A and
  2167 µm² on gf180mcuD.

The outputs aren't cascoded. A long simple mirror meets the output
range on both PDKs, and a cascode would need a gate-source voltage and a
saturation voltage below each output, about 0.9 to 1.1 V on sky130A, more
than the 0.32 V that the range's low end leaves there (0.2 of 0.9 of
1.8 V); a wide-swing cascode, with a bias of its own, would need two
saturation voltages, about 0.45 V, still more.

## Output steps

`MirrorBankBench.output_step(output, before_v, after_v, rise_s, observe_s)`
holds the reference current constant and every other output at half the
supply, ramps the chosen output from `before_v` to `after_v`, and observes
the response for `observe_s` after the ramp. Either direction and every
output can be chosen. The sources are ideal; a DAC's reference driver,
switches and loads will give its own conditions.

The returned `OutputStep` keeps `time`, the stepped output's `voltage`,
`bias_voltage` and all outputs' `currents`. Time is in seconds from the
end of the ramp; negative samples include the initial hold and ramp.
`bias_kick_v` is the largest departure of `ibias` from its initial
voltage, including the ramp. `current_error(output, after_s)` is the
signed fractional departure of an output's current from its initial
current, interpolated at a time in the observation window.
`settling_s(output, fraction)` gives the first sample after the last
excursion outside that fraction of the initial current, or zero if
always inside and infinity if outside at the end of observation. Using
the initial current matters: a permanent change must not appear to
recover to its new value. A fractional error of a zero initial current
is undefined and refused.

```python
response = bench.output_step(
    output="outd",
    before_v=condition.vdd / 2 - 0.5,
    after_v=condition.vdd / 2 + 0.5,
    rise_s=1e-9,
    observe_s=400e-9,
)
kick = response.bias_kick_v
error = response.current_error("outa", after_s=20e-9)
recovery = response.settling_s("outa", fraction=0.01)
```

The spec's `test_output_step` runs that 1 V ramp in 1 ns, rising and
falling as declared conditions (`step_direction`), at tt, 27 C and the
nominal supply, before and after layout on both PDKs. It records the bias
kick and, for each of `outa`, `outb` and `outc`, the magnitude of the
current error 20 ns after the ramp and recovery within 1 % and 0.2 %.
They appear in the normal spec reports and sweeps. The limits are fixed
regression ceilings from the unshielded layout when they were set, with about a quarter more,
rounded outwards; changing parameters doesn't move them. A DAC's error
budget and sampling time still have to set its acceptance limits.

The unshielded baselines and fixed limits below are the worst of both directions and all
three unaffected outputs, at the parameter files' 5 µA reference current.

| PDK, netlist | Bias kick (mV) | Current error at 20 ns (%) | Recovery within 1 % (ns) | Within 0.2 % (ns) |
|---|---|---|---|---|
| gf180mcuD, schematic | 2.77 | 1.264 | 32 | 116 |
| gf180mcuD, extracted | 7.12 | 2.832 | 78 | 167 |
| gf180mcuD, ceiling | 9.00 | 3.600 | 100 | 210 |
| sky130A, schematic | 3.23 | 2.320 | 76 | 183 |
| sky130A, extracted | 6.19 | 4.424 | 123 | 234 |
| sky130A, ceiling | 8.00 | 5.600 | 155 | 295 |

The initial hold is 20 ns, the ramp 1 ns and observation 400 ns. The
internal time step is at most 100 ps for this experiment, with a 20 ps
transient output step. A scratch comparison on both netlists and both
PDKs halves the maximum internal step to 50 ps: the kick and current
error move by less than 0.02 %, and recovery by less than 2 %, well
below the ceilings' headroom. `mirror_bank_bench_test` checks the
schematic's time-step convergence, the stimulus on both PDKs and
measurements on made-up traces, including a late excursion and a
persistent error that must never count as recovered.

## Coupling regression

The schematic classifies all four outputs as `Aggressor` in `intents=`;
`ibias` is sensitive by its bias-port role. `test_coupling` sums their
extracted wiring capacitances to `ibias`. At the unshielded baseline when its
limits were set, these totaled 11.05026 fF on GF180MCU and
19.28045 fF on SKY130. Fixed limits of 13.8 and 24.1 fF give about a quarter
more. Before layout the query records zero, excluding intrinsic MOS capacitance.
This assumes outputs may step together; it is a regression ceiling, not a DAC's
charge or sampling-error budget. The output-step checks above continue to
measure the circuit's response. The explicit [column shield](#column-shielding)
changes the routing; the classifications select the measurement.

## Column shielding

This and the following column-spacing study describe the retained **automatic
reference**. Their generators explicitly call `automatic_mirror_bank_layout`;
their numerical comparisons do not describe the authored default.

Both parameter files choose `ibias_shield: true`. The layout states
`core.shield("ibias", by="vss")` before completing its stack: grounded
`m3` columns flank `ibias` one pitch away, tied to all four tap rails.
`outd` moves from one pitch to two pitches away. No channel tracks are added,
and the cell's dimensions are unchanged. `finish` checks continuous shield
metal and each rail's via stack from the drawn cell.

The retained sweeps compare `ibias_shield: false` and `true` through coupling,
nominal output-step and area specs, matching, DRC, LVS and extraction on each
PDK. The normal block tests check all electrical specs on the adopted layouts:

```sh
bazel run //ic/blocks/mirror_bank:mirror_bank_sweep -- \
  ic/blocks/mirror_bank/sweeps/gf180mcuD_shield.textproto
bazel run //ic/blocks/mirror_bank:mirror_bank_sweep -- \
  ic/blocks/mirror_bank/sweeps/sky130A_shield.textproto
```

On GF180MCU, output-to-bias wiring totals 8.14833 fF against the unshielded
11.05026 fF; `outd` contributes 3.37388 against 6.26036 fF. The worst of both
nominal step directions gives 5.422 mV bias kick against 7.115 mV, 2.078 %
current error at 20 ns against 2.832 %, and `outa` settling to 1 % in
60.55 ns against 77.75 ns, to 0.2 % in 150.15 ns against 166.95 ns.
The cell remains 68.98 × 31.41 µm. All electrical Spec limits stay fixed.

On SKY130, output-to-bias wiring totals 16.32657 fF against the unshielded
19.28045 fF; `outd` contributes 6.62093 against 9.56077 fF. The worst of both
nominal step directions gives 5.258 mV bias kick against 6.185 mV, 3.758 %
current error at 20 ns against 4.424 %, and `outa` settling to 1 % in
111.95 ns against 123.15 ns, to 0.2 % in 223.15 ns against 234.35 ns.
The cell remains 66.74 × 26.845 µm. The paired sweeps' shielded results on
both PDKs reproduce the verified extraction and normal post-layout SpecReport.

The tradeoff is metal coverage of the matched array's gates. GF180MCU now
covers 7 % of M0's, 4.81 % of M4's and 2.62 % of M1/M2/M3's with `m3`,
adding a `same metal` shortfall. Shielding is chosen for the measured
coupling and settling benefit. SKY130's already unequal coverage grows to
8.88 % over M0, 6.22 % over M4 and 3.56 % over M1/M2/M3.
`known_mismatches` explicitly records this geometric shortfall on both PDKs.
The electrical tests do not model metal-induced stress,
and this choice does not claim equal coverage or an application noise budget.
The other matching shortfalls remain checked and recorded.

The output-step and coupling figures above this section, and the layout
listing and result tables below, retain the unshielded baseline measured
when those limits were set. This section records the shielding change.

## Column spacing and shielding

The bank supplies a qualifying trade-off for step 3 of
[the coupling proposal](../../ledare/docs/proposals/coupling.md#column-spacing-evidence):
spacing improves the measured transient while preserving a geometric matching
requirement that the tested shields lose on GF180MCU. Lower coupling alone
does not rank the alternatives.

The retained [experiment](column_spacing.py) draws the same schematic, sizes,
six rows, dummies and turning as the parameter files. `d2` through `d20`
keep each `outd` column at least that many column pitches from `ibias` on the
axis, using `core.spacing("outd", "ibias", pitches=k)` before completion.
The study explicitly disables the parameter files' adopted
`ibias_shield` for these unshielded variants. `shield` uses the production
`Stack.shield` implementation, adding a grounded column a pitch to either side of `ibias`,
keeping the existing ground columns, and reserves their space before packing
tracks. Each guard joins all four existing tap rails; it does not lengthen
the channel tracks to tie them. `moved_shield` instead moves the existing
ground columns there, as the original spike did. These are bounded experiment
layouts using the production spacing and shield statements. The moved-ground
control alone instruments terminal positions in the placer. The ordinary
parameter files continue to choose shielding without added spacing.

The numbers below are the worst of both 1 V output-step directions and all
three unaffected outputs, using the ordinary nominal bench above. All these
GF180MCU layouts pass DRC and LVS, with no mirror-parasitic mismatches.
They occupy the same 2166.66 µm². Metal imbalance is the largest difference
between members' fractional gate coverage on one layer, in percentage points;
the existing `same metal` requirement allows at most 1.

| GF180MCU routing | `outd`–`ibias` (fF) | Bias kick (mV) | Recovery within 1 % (ns) | Metal imbalance (%) |
|---|---:|---:|---:|---:|
| Baseline, or existing clear bank group | 6.26036 | 7.115 | 77.75 | 0.875 |
| Fastest ordinary column order | 5.56286 | 6.692 | 74.15 | 0.000 |
| Two pitches | 5.13712 | 6.460 | 71.55 | 0.875 |
| Five pitches | 4.35822 | 6.006 | 66.95 | 0.875 |
| Ten pitches | 4.00466 | 5.800 | 64.75 | 0.875 |
| Added shield | 3.37388 | 5.422 | 60.55 | 4.375 |
| Moved ground columns as shield | 3.39230 | 5.439 | 60.75 | 4.375 |

The existing clear group draws the baseline cell: all the bank's column nets
are its own. Enumerating all 720 orders of the six column entries gives
28 distinct physical cells. Each GF180MCU cell was checked through DRC, LVS,
matching and the selected nominal spec tests. The fastest order is
`outd vss ibias outa(R) outc outa(L)`, retained as `best_order`. It also
equalizes the metal coverage and reduces the worst unrelated-metal coverage
from 3.5 to 2.625 %, still a shortfall. Ten pitches give a further 0.892 mV
kick reduction and 9.4 ns earlier recovery. Their 0.875 % metal imbalance
still passes the unchanged 1 % limit; unrelated-metal coverage remains the
baseline's 3.5 %. This is a trade-off across several matching measures and
loading, not dominance of every score.

The simpler `outd_axis` control gives the same rounded kick and recovery,
with 0.875 % metal imbalance. `outc_axis` loses `same metal` and exceeds
the coupling regression ceiling; `vss_axis` loses `same metal` with no
useful transient gain. Thus the existing keep-out and the complete column-order
search do not provide the spacing variant's transient result.

Ten pitches reduce the baseline kick by 18.5 % and recovery time by 16.7 %.
They give up 0.378 mV and 4.2 ns against the added shield while keeping
`same metal` passing. Wiring loads, summed over all extracted capacitor
elements touching each net, also differ:

| GF180MCU routing | Total `ibias` wiring C (fF) | Total `outd` wiring C (fF) | `ibias`–`vss` (fF) |
|---|---:|---:|---:|
| Baseline | 85.16733 | 14.57397 | 74.11707 |
| Fastest ordinary order | 85.95240 | 12.61558 | 75.23390 |
| Ten pitches | 83.08735 | 13.04085 | 74.18277 |
| Added shield | 85.53947 | 14.65597 | 77.39114 |
| Moved shield | 84.08921 | 14.93459 | 75.91814 |

These loads exclude intrinsic MOS capacitance. The grounded shield is not
electrically free, even where its columns fit inside the existing width.
The original spike's comparison remains valid for its stated stimulus; this
comparison uses the current bench, both step directions, and matching checks
that were missing from its spacing-versus-shield conclusion.

This does not make the bank fully matched: its existing diffusion-length,
dispersion, unrelated-metal and per-finger coupling shortfalls remain.
Two through ten pitches add no geometric shortfall; larger distances can:
15 pitches give 4.375 % metal imbalance on GF180MCU, and 20 also raise the
unrelated-metal coverage. On SKY130 the baseline already fails `same metal`
at 1.1875 %; two through ten pitches preserve that value, while the added
shield raises it to 5.3125 % and the moved shield to 5.15625 %.
These are checks of geometry, not a simulated numerical mismatch penalty.

The selected SKY130 nominal replays also pass DRC, LVS, mirror equality and
their selected area, coupling and output-step tests. They confirm the smaller
transient gain without claiming that the already-failed coverage requirement
passes:

| SKY130 routing | Area (µm²) | `outd`–`ibias` (fF) | Bias kick (mV) | Recovery within 1 % (ns) | Metal imbalance (%) |
|---|---:|---:|---:|---:|---:|
| Baseline / clear group | 1791.64 | 9.56077 | 6.185 | 123.15 | 1.1875 |
| Existing order with `outd` on the axis | 1791.64 | 7.83526 | 5.633 | 116.95 | 1.1875 |
| Two pitches | 1791.64 | 8.43090 | 5.831 | 119.15 | 1.1875 |
| Ten pitches | 1791.64 | 7.42778 | 5.518 | 115.35 | 1.1875 |
| Added shield | 1791.64 | 6.62093 | 5.258 | 111.95 | 5.3125 |

Ten pitches load `ibias`/`outd` with 108.531/19.272 fF of wiring C.
The production shield preserves area on both PDKs. The
GF180MCU result, where spacing preserves a passing matching requirement,
is the qualifying case for the proposal's gate.

The replay of ten pitches, the fastest ordinary order and both shields on
GF180MCU also passes the unchanged spec's PVT ratios, output range,
linear gradients, area, coupling
and nominal output-step tests. The study does not use Monte Carlo sampling
differences to rank metal coverage, which the mismatch model does not
represent. The ordinary block's full tests remain checked, with no new
matching exceptions, changed limits or adopted parameter values.

Reproduce a selected technique through the ordinary sweep protocol:

```sh
timeout 1800 bazelisk run //ic/blocks/mirror_bank:column_spacing_sweep -- \
  --technique=d10 \
  ic/blocks/mirror_bank/sweeps/gf180mcuD_column_spacing.textproto \
  --out=scratch/column_spacing/gf180mcuD_d10
```

Repeat with `baseline`, `clear`, `best_order`, `outd_axis`, `shield` and
`moved_shield`; `d2`, `d3`, `d5`, `d15`, `d20`, `outc_axis` and `vss_axis` retain the
other controls. Use the SKY130 sweep file for that PDK; it selects the three
nominal tests used for the ten-pitch and added-shield rows. The baseline,
clear, two-pitch and order controls were additionally checked with PVT ratios.
Each output directory contains the complete ordinary `SweepReport`,
physical reports, GDS and
untouched extraction. The unit tests compare the baseline and clear cells
with the unshielded production layout and the shield with the adopted layout,
measure spacing from the actual pins, check the metal
coverage result and ensure the moved-ground instrumentation is removed.

## The picture's shield against a spacing

The picture states `shield("ibias", by="vss")`: its columns S and T flank
`ibias`'s column I. A spacing, `spacing("ibias", "outd", times=k)`
(pictures.md, "Techniques"), was measured against it, on the same picture
without S and T, through the ordinary sweep after layout on both PDKs.
There `outd`'s column D already stands three columns from I, with `vss`'s
V and `outc`'s C between, beyond the nearest neighbours between which
Magic extracts sidewall coupling: they are 1.4 µm apart on gf180mcuD's
`m3`, five spacings, so up to four times draws the same, and the lowering
fits up to 12 times on gf180mcuD and 16 on sky130A. The worst over the
nominal step bench's directions and outputs, with the spec's output-to-bias
coupling and the matched group's `same metal`:

| | Cell | Output-to-bias coupling | Bias kick | `outa` within 1 % | Same metal |
|---|---|---|---|---|---|
| gf180mcuD, shield | 2095 µm² | 5.47 fF | 4.71 mV | 50.9 ns | 7.0 % |
| neither | 2062 µm² | 5.51 fF | 4.73 mV | 51.1 ns | 7.0 % |
| spacing, 8 times | 2087 µm² | 5.51 fF | 4.73 mV | 51.1 ns | 7.0 % |
| spacing, 12 times | 2119 µm² | 5.44 fF | 4.70 mV | 50.5 ns | 7.0 % |
| sky130A, shield | 1757 µm² | 8.76 fF | 4.34 mV | 97.7 ns | 5.53 % |
| neither | 1725 µm² | 8.79 fF | 4.34 mV | 97.9 ns | 5.53 % |
| spacing, 8, 12 or 16 times | 1746 to 1807 µm² | 8.79 fF | 4.34 mV | 97.9 ns | 5.53 % |

The shield takes a little of each, in 1.6 and 1.9 % more area. A spacing
takes nothing on sky130A, however large, and on gf180mcuD only at 12
times, 0.03 fF and 0.4 ns beyond the shield, in 1.1 % more area than the
shield's, where the wider cell moves the units off its centre: after
layout, `outd`'s ratio moves 66.4 n per %/mm of current-factor gradient
against the shield's 51.1, and 20.2 against 15.9 nm/V per threshold
gradient. Neither changes `same metal`, as the picture's columns stand
beside the rows, and the full spec passes with the shield and with 12
(gf180mcuD) and 16 (sky130A) times. So the picture keeps the shield. The
variants without S and T were scratch layouts that blanked the two
columns' glyphs, each given to the sweep as its `--layout`.

## Sizes

Both PDKs use the same sizes; the parameter files say why. At a given
current, the spread of a unit's current from threshold mismatch depends on
its length alone: the threshold's spread falls with the square root of
the area, and the overdrive grows with the square root of L / W. So the
units are long: 4 × 8 µm. With 2 × 4 µm units, `outa`'s 3-sigma spread
at the worst corner and temperature was 4.2 % on gf180mcuD (and 4 × 4
and 1 × 4 µm units gave the same), with 4 × 8 µm units 2.2 % (over 50
samples at each corner and temperature; over the spec's 100, 2.15 % at
ff and -40 °C, and 2.83 % on sky130A, at fs). The width keeps the
overdrive, and so the compliance: on sky130A, 2 × 8 µm units left the
band at 0.37 V at sf, 125 °C and 0.9 of the supply, above the limit of
0.32 V there, and 4 × 8 µm units at 0.27 V. The reference is two units,
so that each output has an even number of units, which a common-centroid
array places in pairs about its middle.

## Layout

The following picture and routing findings document the automatic reference.
The native transistor picture is also used by the authored default; its routing,
pin extents and qualification are described [above](#authored-routing).

### The picture wanted

From the principles of matching (Hastings, *The Art of Analog Layout*,
on matched MOSFETs and current mirrors):

1. Units: every transistor whole units of one size, each unit two
   fingers sharing their drain, so that neighbouring units share their
   sources, every finger has a gate beside it on either side at the same
   spacing (with item 3), and half of each unit's current flows each way
   along the row.
2. A two-dimensional common-centroid array, as square as the units allow:
   each transistor's units in pairs placed symmetrically about the
   array's centre point, so that a gradient in either direction changes
   every transistor alike. The reference in the middle, as its error is
   in every ratio; the unit outputs beside it, crossed, so that their
   centroids are the middle too; `outc` and `outd` dispersed around them.
   Long units make a row long (a unit's diffusion is 17 µm wide and 2 µm
   tall), so six rows of three units, not two rows of nine.
3. A dummy finger at each end of every row, so that the units at the ends
   have a gate beside them at the same spacing as the others. Dummies are
   off: gate, source and drain on `vss`.
4. Sources straight to the `vss` taps, short and alike for every unit,
   since the source's resistance is what moves a mirror's ratio; the
   drains on tracks of their own on the other side of the row from the
   gates, so that the outputs (which in a DAC switch) stay away from the
   gate net `ibias` that every output shares.
5. A tap row between every two rows, so that every row has a tap on one
   side and a row on the other.

```text
tap vss
MD M4 M4 M4 | M4 M4 M4 MD
MD M3 M3 M4 | M4 M3 M3 MD
tap vss
MD M1 M1 M0 | M0 M2 M2 MD
MD M2 M2 M0 | M0 M1 M1 MD
tap vss
MD M3 M3 M4 | M4 M3 M3 MD
MD M4 M4 M4 | M4 M4 M4 MD
tap vss
```

Each name is one finger. A unit in the middle of a row is split by the
axis, a finger on each side, and the rows split a device's fingers
evenly between its places, so every place of a device with a unit on the
axis is one finger, and a unit elsewhere is two names (`M4 M4`). The
lower three rows are the upper three turned half a turn: M1's two units
are left in the upper middle row and right in the lower, M2's the other
way round, so the picture mirrors M1 to M2 and every other device to
itself. The rows drew this picture without a change to it, but not as
the list above has it: they turned every row's sources away from its tap
row, against item 4 (finding 1, which also shows that item 4 alone
wouldn't make the sources alike here), and a dummy's gate, as MD's, a
schematic device, couldn't be tied to its own source as item 3 would by
hand (finding 2), which the rows' own dummies now are. The layout now
states its rows' turning, and item 4's is one of the parameters'
choices, which [Dummies](#dummies) measures and doesn't take. The other
findings are about what the rows decided around it.

### The layout drawn

The layout writes the rows of the picture above without MD, each with
a dummy at each end and turned so that the rows of each pair face each
other (`mirror_bank_layout.py`):

```python
row("M4 M4 M4 | M4 M4 M4", sd="down", dummies=1)
```

and so on. The plan on gf180mcuD (`Layout.describe()`), rows from the
top:

```text
    tracks: outa(X) outb(X) | outa(X) outb(X) | outa(X) outb(X) | outa(X) outb(X)
ptap vss
    tracks: ibias
nmos M4x1 M4x1 M4x1 | mirrored, a dummy at each end (sources and drains down)
    tracks: outd | outc | vss
nmos M3x1 M3x1 M4x1 | mirrored, a dummy at each end (sources and drains up)
    tracks: ibias
ptap vss
    tracks: ibias
nmos M1x1 M1x1 M0x1 | mirrored, a dummy at each end (sources and drains down)
    tracks: outa(L) outb(R) | ibias outa(R) outb(L) | vss
nmos M2x1 M2x1 M0x1 | mirrored, a dummy at each end (sources and drains up)
    tracks: ibias
ptap vss
    tracks: ibias
nmos M3x1 M3x1 M4x1 | mirrored, a dummy at each end (sources and drains down)
    tracks: outc | outd | vss
nmos M4x1 M4x1 M4x1 | mirrored, a dummy at each end (sources and drains up)
    tracks: ibias
ptap vss
column ibias at x = 0 um
column outa(L) at x = -17.04 um
column outa(R) at x = 17.6 um
column outb(L) at x = -17.6 um
column outb(R) at x = 17.04 um
column outc at x = -16.48, 16.48 um
column outd at x = -0.56, 0.56 um
column vss at x = -8.52, 8.52 um
```

Each pair of rows faces each other: their drains, and a `vss` track for
their sources, share the channel between them, and the gates' `ibias`
tracks run beside the tap rows. That is how the rows turned them when the
dummies were MD, whose gates on `vss` then reached the tap rows' rails
(finding 1); the rows' own dummies are tied where they are and steer
nothing, so the layout states the turning (see [Dummies](#dummies)).
`outa` and `outb` have terminals on both sides of the axis and are each
other's mirror image, so they are routed on each side apart and cross
above the top tap row, on four tracks. The layout is 69.0 × 31.4 µm on
gf180mcuD and 66.7 × 26.8 µm on sky130A, and passes DRC and LVS on
both, LVS comparing it with the schematic and the dummies that its cell
reports. Every device's drains have their centroid at the middle of the
transistors' diffusion, to the nanometre, in both directions (measured on
the drawn diffusion of each drain net). The symmetry test compares 266
parasitics with their mirror images' (by the symmetric pair, `outa`'s
with `outb`'s; 410 with MD, whose gates' straps and tracks it compared
too), and none differ, on gf180mcuD or sky130A.

Before and after layout, the range over each test's conditions:

| | gf180mcuD | post-layout | sky130A | post-layout | Limit |
|---|---|---|---|---|---|
| `outa`, `outb` ratio | 1.0025 to 1.0079 | 1.0025 to 1.0079 | 1.0003 to 1.0069 | 1.0005 to 1.0071 | 1 ± 2 % |
| `outc` ratio | 2.0050 to 2.0157 | 2.0052 to 2.0160 | 2.0006 to 2.0137 | 2.0012 to 2.0144 | 2 ± 2 % |
| `outd` ratio | 4.0101 to 4.0314 | 4.0105 to 4.0321 | 4.0013 to 4.0275 | 4.0020 to 4.0283 | 4 ± 2 % |
| Compliance (within 3 %) | 0.171 to 0.274 V | 0.171 to 0.274 V | 0.197 to 0.272 V | 0.196 to 0.272 V | 0.2 of the supply |
| Highest output (within 3 %) | 2.97 to 3.50 V | 2.97 to 3.49 V | 1.62 to 1.98 V | 1.62 to 1.98 V | 0.8 of the supply |
| Input voltage | 0.772 to 1.070 V | 0.772 to 1.070 V | 0.680 to 0.797 V | 0.680 to 0.797 V | at most the supply - 0.4 V |
| Current, the reference's and the outputs' | 45.10 to 45.31 µA | 45.10 to 45.32 µA | 45.01 to 45.28 µA | 45.02 to 45.28 µA | at most 49.5 µA |
| 3-sigma ratio spread, `outa` | 2.15 % | 2.08 % | 2.83 % | 2.22 % | 3 % |
| `outb` | 2.24 % | 2.01 % | 2.37 % | 2.54 % | 3 % |
| `outc` | 1.87 % | 1.97 % | 2.33 % | 2.12 % | 3 % |
| `outd` | 1.83 % | 1.73 % | 2.03 % | 1.85 % | 3 % |
| Area | 2167 µm² | | 1792 µm² | | at most 2709 µm², 2240 µm² |

The bank has no supply pin, so its currents don't depend on the supply,
and at a given corner and temperature the band ends above half the supply
at one voltage, whatever the supply. On gf180mcuD that is 3.21 to
3.50 V, lowest at -40 °C: the highest output is the supply at all fifteen
corners and temperatures at 0.9 of the supply, and at ten of them at the
nominal supply (not at -40 °C), and below the supply at all fifteen at
1.1 of it. On sky130A it is 1.88 to 1.94 V at -40 °C at tt, ff and fs (up
to 11 mV lower after layout), below the 1.98 V of 1.1 of the supply, and
above the supply everywhere else. The smallest margins are at 1.1 of the
supply and -40 °C: 3.20 V post-layout against 2.90 V on gf180mcuD (ff),
and 1.87 V against 1.58 V on sky130A (fs). The spreads differ after
layout because extraction gives every finger a device of its own, which
draw other random values than the schematic's devices with multipliers;
layout doesn't change the spread. Every worst spread is at fs or ff and
-40 °C. sky130A's post-layout `outa` is the one exception to the spread
growing towards -40 °C at tt: 2.11 % at 125 °C against 2.10 % at -40 °C,
which 100 samples can't tell apart.

Condition by condition, layout moves the ratios by +1 to +165 ppm of their
weights on gf180mcuD (`outa` and `outb` by at most 2 ppm) and by +132 to
+305 ppm on sky130A, the compliance by less than 0.7 mV (0.25 mV on
gf180mcuD), the highest output by up to 18 mV down (11 mV on sky130A) and
the input by 0.2 mV. (A ratio's move in ppm of its weight is the change
of the ratio over its weight, the measure of the 2 % tolerance; as a
fraction of the ratio itself, the moves are up to 0.8 % smaller, +1 to
+164 ppm on gf180mcuD.) At DC two nets move the ratios, as measured by
shorting each one's wiring in the extracted netlist in turn. `vss`
carries the units' source current, and its drops alone move the ratios by
+0.5 to +117 ppm on gf180mcuD and +113 to +297 ppm on sky130A (finding
1, which also says how the moves depend on where `vss` is grounded).
`ibias` carries the 5 µA reference current, since M0 is diode-connected,
from its pin to M0's drains along the column that every unit's gate is
tapped from, and its drops alone move `outd` by up to +50 ppm on
gf180mcuD and +26 ppm on sky130A (finding 12). With both nets' wiring
shorted, the ratios are within 5 ppm of the schematic's. The outputs'
wiring carries their currents too, but in series with a high output
resistance. In a DAC, `ibias` is the sensitive net, the gate of every
unit, and the outputs are aggressors (finding 3); their wiring has 10.6,
10.6, 13.2 and 14.6 fF (`outa` to `outd`) on gf180mcuD and 13.8, 13.8,
17.7 and 20.3 fF on sky130A, which a DAC's settling would see. The
currents are small, 45 µA in all through `vss`, on tracks and columns as
narrow as the rules and vias allow: the rows don't widen a net for its
current.

### Dummies

A dummy finger at each end of every row gives the end units the gate
beside them that the others have (item 3). The rows draw their own
(`row(..., dummies=1)`, step 6 of
[proposals/matching.md](../../ledare/docs/proposals/matching.md)): a
finger of the units' width and length beside each row's end unit,
sharing its source region on `vss`, its outer region joined to that one
and its gate tied to its outer region, all on `m1` where it is, so that
it is off, conducts nothing and needs nothing routed. The cell reports
them, and LVS compares them with the schematic's devices and these. The
parameters choose them (`dummies: ROWS`, the parameter files) or MD, a
schematic transistor of `dummy_fingers` fingers, all its terminals on
`vss`, which the rows' items name at their ends (`dummies: SCHEMATIC`,
the default), and how the rows are turned (`turning`: `OPEN`, as the
rows engine turns them; `PAIRS_FACING`, each pair of rows between two
tap rows facing each other; or `SOURCES_TO_TAPS`, each row's sources
and drains towards its tap row, as item 4 of the picture wanted). A
sweep through layout, DRC, LVS, the matching test and the spec after
layout compared four on both PDKs: MD, as the layout was drawn; and the
rows' dummies with the rows turned by the engine, with each pair of
rows facing, as the engine turned them for MD, whose gates on `vss`
then reached the tap rows' rails (finding 2), and with every row's
sources towards its tap row. Each output's move after layout, in ppm of
its weight, over the spec's conditions, and the bank's dispersion (the
matching test's, of M0 to M4: the spread of their second moments over
the group's mean squared distance from its centroid):

| | MD | rows' dummies, turned by the engine | rows' dummies, pairs facing | rows' dummies, sources to the taps |
|---|---|---|---|---|
| Cell, gf180mcuD | 68.98 × 31.41 µm, 2167 µm² | 68.98 × 30.19 µm, 2083 µm² | 68.98 × 31.41 µm, 2167 µm² | 68.98 × 28.97 µm, 1998 µm² |
| `outa`, `outb` | +1 to +2 | +1 to +2 | +1 to +2 | −42 to −25 |
| `outc` | +77 to +126 | +251 to +414 | +77 to +126 | −11 to −6 |
| `outd` | +100 to +165 | +276 to +454 | +100 to +165 | +65 to +109 |
| Dispersion | 104.9 % | 105.3 % | 104.9 % | 108.5 % |
| Cell, sky130A | 66.74 × 26.84 µm, 1792 µm² | 66.74 × 25.93 µm, 1730 µm² | 66.74 × 26.84 µm, 1792 µm² | 66.74 × 25.00 µm, 1669 µm² |
| `outa`, `outb` | +155 to +241 | +164 to +252 | +156 to +242 | +140 to +215 |
| `outc` | +198 to +304 | +369 to +569 | +198 to +305 | +148 to +228 |
| `outd` | +132 to +203 | +321 to +495 | +132 to +203 | +236 to +364 |
| Dispersion | 110.4 % | 110.5 % | 110.4 % | 112.8 % |

All four pass DRC, LVS and the spec on both PDKs, and fall short of the
same matching rules (Matching, below). The dummies are of the units'
length in all four, so the diffusion lengths are the same, 29.7 % apart
on gf180mcuD and 29.8 % on sky130A; the dispersion grows as the rows
come closer together, as the group's mean squared distance from its
centroid, along y too, shrinks. With each pair of rows facing, the
rows' dummies draw MD's layout but for the dummies' ties: every net's
shapes but `vss`'s are MD's (`mirror_bank_layout_test` checks it), and
the ratios move as MD's do, within 1 ppm, with the same dispersion, the
same 3-sigma spreads after layout (the extraction's devices are the
same) and the same drops and coupling in the symmetry test: their ties
on `m1` replace MD's gate straps to the rails, which carry no current.
Turned by the engine, the rows' dummies leave the turning to the units,
which put the outer pairs' sources on the tap rows' rails and the middle
pair, the reference's, facing each other, as MD's gates on `ibias` did
in finding 2's scratch copy: the cell is 1.22 µm lower on gf180mcuD
(3.9 % of its area) and 0.91 µm on sky130A (3.4 %), but the reference's
sources are above the outputs' (M0's and `outd`'s 36.7 µV apart on
gf180mcuD, rather than 10.3 µV), and `outc` and `outd` move 1.9 to 3.3
times as far, up to +454 ppm on gf180mcuD and +569 ppm on sky130A, still
far within the 2 % tolerance. Turned with every row's sources towards
its tap row, as the picture wanted, the cell is the lowest, 2.44 µm
lower than with the pairs facing on gf180mcuD (7.8 % of its area) and
1.84 µm on sky130A (6.9 %), and on gf180mcuD the ratios move least,
`outd` by up to +109 ppm. That rests on the extraction's tie of the four
tap rails' middles to one substrate node, through 0.072 Ω each, which
carries the sources' current from the upper rails to the bottom one:
finding 1's scratch copy of this turning, with MD, whose ratios at tt
are within 3 ppm of these, moved `outd` by up to +513 ppm with those
resistors at 1 kΩ, the order of the substrate between two rails, where
the pairs facing move it by up to +178 ppm. sky130A's extraction has no
such tie, and there `outd` moves by up to +364 ppm, 1.8 times as far as
with the pairs facing and further than any output does with them
(+305 ppm). The layout uses the rows' dummies with each pair of rows
facing: the same layout as MD's but for the dummies' ties, without a
schematic device that only the layout needs, its parameter, or its
gates steering the turning, which the layout now states, and with the
ratios that depend least on how the substrate ties the rails. What 3.4
to 7.8 % of the area would buy a bank whose ratios matter more, the
parameters keep open.

## Matching

The schematic's matched groups (`intents=` in `mirror_bank.py`; see
"Symmetry and matching" in [concepts.md](../../ledare/docs/concepts.md)):

* the bank, M0 to M4, 2 : 2 : 2 : 4 : 8 units, precise, as a DAC's
  current sources are: the picture was drawn for the bank as a
  current-steering DAC's unit sources too (see "The picture wanted"),
  though the spec, which holds each ratio's spread to 3 % at 3 sigma for
  the bias use, would ask for less;
* the unit outputs M1 and M2, `outa` and `outb`, precise too, between
  themselves: a DAC's LSB and its dummy LSB, which a group of their own
  keeps checked by the rules that the bank falls short of.

What the authored default meets (`:mirror_bank_<pdk>_matching`, GF180 /
SKY130; the remaining shortfalls are listed in `known_mismatches`):

| Group | Level | Meets | Falls short of |
|---|---|---|---|
| M0 to M4 | precise | minimal | same diffusion lengths (29.7 / 29.8 % apart), dispersion (105 / 110 % of the group's mean squared distance from its centroid), same metal from the extra middle-pair collectors |
| M1, M2 | precise | precise | None |

The array meets common centroid (every member's centroid within 10 nm of
the others'), interdigitation, the current direction, compactness and
the same well edges, and the rows' dummies, which the cell reports and
compactness lets into the array, put a gate beside every unit's fingers
on both sides, as MD did. What it falls short of is what finding 7
describes, which the matching test now measures. The reference is the
centre units of the two middle rows and `outa`, `outb` and `outc` end
units only, which have 9.0 µm of diffusion beyond their outer gates
against the centre units' 26.0 µm on gf180mcuD, so their stress terms
are 29.7 % apart; on sky130A, 8.54 against 25.11 µm, 29.8 % apart, which
SKY130's models, given those SA and SB, turn into a move of `outa`'s,
`outb`'s and `outc`'s ratios by −1880 ppm at tt against the reference,
about six times the +305 ppm that the wiring moves them post-layout
([proposals/matching.md](../../ledare/docs/proposals/matching.md), "STI
stress (LOD) on SKY130"). GF180MCU's models leave the effect out. And
the reference's fingers are all near the array's middle and the
outputs' around them, so the reference's second moments along x are
18.1 µm² on gf180mcuD, against 163 to 309 µm² of the outputs': a
gradient's quadratic term moves the reference against the outputs. That
isn't the reference's place but the rows': with three units a row, a
row's centre unit straddles the axis and is its own image, so M1 and M2,
each other's images, can only be end units (309 µm²), and whichever
members have the six centre units have smaller moments, wherever the
reference is; another arrangement of the units in the rows, not of the
reference, would be needed (finding 7). The authored routing puts the columns
outside the array, so neither group has unrelated metal over its gates. The
middle pair's extra bias collectors still give M0, M1 and M2 more M2 coverage than
M3 and M4, leaving the bank's same-metal shortfall. The unit outputs have equal
coverage and now meet every precise geometric requirement.

After layout, the symmetry test (`:mirror_bank_<pdk>_symmetry`)
compares the members by precise's parasitic rules, at the operating
point that the spec names (`operating_point` in `mirror_bank_spec.py`:
the reference current in and the outputs at half the supply, as
`test_ratios` and `test_matching` simulate the bank). The following numerical
comparisons retain the unshielded baseline; [Column shielding](#column-shielding)
records the automatic shield's coupling changes; current authored measurements
are in [qualification](qualification/README.md). The same drops are
within their limits, a tenth of two units' random offset scaled to the
members' fingers: the reference's sources' mean potential on `vss` and
`outd`'s are 10.3 µV apart on gf180mcuD (limit 68.1 µV), and the
reference's and `outc`'s 21.4 µV on sky130A (76.3 µV); the unit outputs'
are alike. The bank falls short of the same coupling, which
`known_mismatches` lists: each output's drain wiring is about as long
whatever its number of fingers, so per finger `outa`'s and `outb`'s 4
couple 0.76 fF to `vss`, `outc`'s 8 0.52 fF and `outd`'s 16 0.28 fF on
gf180mcuD (1.00, 0.65 and 0.37 fF on sky130A), and to `ibias` 0.28, 0.28,
0.32 and 0.39 fF (0.60 to 0.62 fF), where the limit is 0.01 fF and 1 %.
A ratioed group's drains can't be wired alike per finger short of
lengthening the smaller outputs' wiring. The reference, whose drain is
on `ibias`, is left out, as a diode is, and the unit outputs' coupling
is left to the symmetry test's pairs, which find them alike.

### Gradients

The numerical comparison below is the retained automatic-reference study.
The authored default runs the same gradient checks in its full qualification.

The spec's gradient test measures each output's ratio, with the outputs
at half the supply, at tt, 27 °C and the nominal supply, under linear
gradients across the die, each finger shifted by its place in the cell
(see "Gradients across the die" in
[writing_a_block.md](../../ledare/docs/writing_a_block.md#gradients-across-the-die)),
from one set of sixteen operating points for the four outputs
(`gradient_sensitivities`). A ratio's error per unit of gradient is in
ppm of its weight: per mV/mm of threshold gradient (the spec's µm/V) and
per %/mm of current factor. Of the array drawn, and of one with each
transistor's units together (scratch code: `M4` in the top two rows and
one more, `M3` below them, and the reference and the unit outputs in the
bottom two rows, `M1 M1 M0 | M0 M2 M2`; 68.98 × 27.90 µm on gf180mcuD
and 66.74 × 24.13 µm on sky130A, against 31.41 and 26.84 µm tall),
worst over the direction, before / after layout, gf180mcuD; sky130A:

| Array | `outa`, `outb` | `outc` | `outd` | Of current factor: `outa`, `outb` | `outc` | `outd` |
|---|---|---|---|---|---|---|
| Common centroid (drawn) | 0.008 / 0.008; 0.019 / 0.019 | 0.008 / 0.014; 0.019 / 0.023 | 0.008 / 0.018; 0.019 / 0.027 | 0.031 / 0.032; 0.032 / 0.033 | 0.031 / 0.048; 0.032 / 0.042 | 0.031 / 0.061; 0.032 / 0.049 |
| Each transistor's units together | 110 / 110; 155 / 155 | 52 / 52; 66 / 65 | 108 / 107; 135 / 135 | 171 / 171; 166 / 166 | 81 / 81; 70 / 70 | 167 / 167; 145 / 144 |

* With each transistor's units together, a unit output's error is its
  centroid's distance from the reference's along x, `outd`'s and
  `outc`'s along y, times the units' g_m/I_D for the threshold (about
  6/V on gf180mcuD and 9/V on sky130A, nearer weak inversion) and once
  for the current factor; `outa` and `outb` err by as much in opposite
  directions. The common centroid cancels them to a common shift along
  y, the same for every output before layout, as the array's centre is
  off the cell's, which moves the ratios by the outputs' drain voltage
  against the diode's; after layout the wiring adds up to 0.01 ppm per
  mV/mm.
* Against the limits, 300 ppm per mV/mm and 3000 ppm per %/mm, the array
  drawn takes at most 0.009 % and 0.002 %; the units together take
  37 % (gf180mcuD) and 52 % (sky130A) of the threshold's, and 5.7 % and
  5.5 % of the current factor's. At 10 mV/mm, `outa`'s ratio would be
  off by 0.11 % and 0.15 %, against 2.1 and 2.2 % of random error at
  3 sigma after layout. For the units together to fail, a spec would
  have to assume more than 27 mV/mm (gf180mcuD) or 19 mV/mm (sky130A).
* So the spec doesn't need the common centroid at the gradients that it
  assumes, though it needs it within a factor of two on sky130A. It
  stays: the bank is precise (see Matching), as a current-steering DAC's
  sources would be, which asks for a common centroid, and the matching
  test checks it.
* The test takes under a second on gf180mcuD, and 22 s before layout
  and 31 s after it on sky130A, with MD's extracted netlist of 10,172
  resistors (11,072 since the rows' dummies replaced it; finding 9).

## Layout findings

These findings retain the measurements and tradeoffs of the automatic reference.

Measured on gf180mcuD unless an entry says otherwise. A "scratch copy" is
the same picture laid out by the same engine with one decision changed
from outside it (for the turning of rows, by putting the way wanted first
in the list of ways to turn the rows that `generating.orientations` gives
and the generator tries in order; for the others, by replacing the rule
in the function that applies it, in the scratch code only), which is how
the costs of the engine's decisions were measured. Source drops and ratio
moves are with `vss` grounded where the spec's post-layout benches ground
it, at the extraction's port node, which the extraction joins to the
bottom ends of `vss`'s two pins (through 0.11 Ω each), although the pins'
labels are at their middle, and with the reference current fed into
`ibias` at its port node, which the extraction joins to the bottom end of
`ibias`'s pin (through 0.31 Ω); finding 1 says how they change with the
ground elsewhere, and without the extraction's tie of the tap rails
through the substrate, and finding 12 with `ibias` fed elsewhere. A net's
part in a move is measured by shorting the other net's wiring in the
extracted netlist (all of its nodes made one; scaling its resistors down
to 1 % or 0.1 % instead leaves ngspice errors of 9 and 130 ppm in
sky130A's netlist at tt). Each entry says what is wrong, what it costs,
which decision of the rows engine causes it, and whether a different
decision would be better for every block as far as this one shows
(engine-bug), depends on the block's target (trade-off), depends on
something the engine isn't told (intent), or can't be said in a picture
(picture-vocabulary).

1. **Every unit's source current goes through a `vss` track and two narrow
   columns, not straight to the tap rail beside its row, and turning the
   rows the other way doesn't make the sources alike.** Wanted: each
   row's sources facing its tap row and strapped to the rail, short and
   alike for every unit. Drawn: every pair of rows turned to face each
   other, their sources on a `vss` track in the channel between them,
   joined to the rails by `vss`'s two columns at ±8.52 µm, so that the
   45 µA flow through those tracks and columns, but for what the substrate
   tie below carries. The columns are `m3` of the minimum width, 0.28 µm
   (1.3 to 1.7 Ω from one track or rail to the next), and join each
   channel's track through one via (4.5 Ω) and each tap rail through one
   via of each level (9 Ω). Cost, computed from the extracted `vss`
   network with each finger's current: the sources of `outc`'s and
   `outd`'s units are 46.6 and 48.2 µV apart, in two groups, the upper two
   rows' about 47 µV above the lower two's, the drop along the columns
   between the upper and the lower channel; and the reference's sources,
   in the middle pair, are 10.4 µV above the mean of `outc`'s and
   `outd`'s. Post-layout, the ratios move by +1, +1, +99 and +130 ppm of
   their weights (`outa` to `outd`) at tt and 27 °C, and by up to +165 ppm
   (`outd` at ff, -40 °C and 1.1 of the supply). Not all of that is the
   sources': with `ibias`'s wiring shorted in the extracted netlist, which
   leaves `vss`'s drops alone, they move by +1, +1, +93 and +91 ppm at tt,
   up to +117 ppm (`outc`); the rest, +7 ppm on `outc` and +39 ppm on
   `outd` at tt, is the reference current's drop along `ibias`
   (finding 12), which depends on where a parent feeds `ibias` as these
   depend on where it grounds `vss`. Where a parent grounds `vss` matters
   as much: grounded at the columns' middle, where they meet the middle
   channel's track, `outd`'s sources are within 1.3 µV of each other, but
   the reference's are 22.0 µV below the outputs', and `outc` and `outd`
   move by -193 and -162 ppm at tt, up to -245 ppm; with `vss`'s drops
   alone, by -200 and -201 ppm, alike as their sources' mean drops are
   (85.1 and 85.2 µV), up to -256 ppm. The extraction also ties the
   middles of the four tap rails to one substrate node, through 0.072 Ω
   each, which carries 7.9 of the 45 µA from the upper rails to the bottom
   one. The substrate between two rails is hundreds of ohms (the same
   netlist has 881 Ω between neighbouring transistors' bodies), and
   sky130A's extraction has no such tie. With those four resistors at
   1 kΩ, a value of that order, `outd`'s sources are 69.7 µV apart and the
   ratios move by +110 and +141 ppm at tt, up to +178 ppm (+103 and
   +102 ppm, up to +130 ppm, with `vss`'s drops alone). A scratch copy
   turned with every row's sources on the rails, as wanted, looks better
   as extracted: its sources are 10.9 and 18.9 µV apart, and the ratios
   move by -34, -34, -8 and +88 ppm at tt, up to +112 ppm (with `vss`'s
   drops alone -34, -34, -37 and +58 ppm, `outd` up to +74 ppm: its
   `ibias` moves `outc` and `outd` by +30 ppm alike). But its sources'
   current reaches the pins from the rails through their 9 Ω vias, or
   through the substrate tie: with the tie's resistors at 1 kΩ, `outd`'s
   sources are 123 µV apart, and `outd` moves by +404 ppm at tt, up to
   +513 ppm (+374 and +475 ppm with `vss`'s drops alone). Grounded at the
   columns' middle, it moves by +48 ppm, up to +62 ppm (+173 and +220 ppm
   with the tie at 1 kΩ; with `vss`'s drops alone +19 and +24 ppm, and
   +143 and +182 ppm). So neither way of turning the rows makes the
   sources alike: that takes `vss` columns and vias sized for the current
   they carry. On sky130A, whose contacts and `li` are more resistive and
   whose extraction has no substrate tie, the reference's sources are 13
   to 22 µV above every output's, and the ratios move by +132 to +305 ppm
   over the spec's conditions, `outa` and `outb` too (+113 to +297 ppm
   with `vss`'s drops alone). The drawn layout's moves are at least 65
   times inside the 2 % tolerance at 2.5 µA per unit (sky130A's +305 ppm;
   120 times on gf180mcuD), but a drop is the current times the
   resistance: the same layout at 100 µA per unit would drop 40 times as
   much. Decision: the turning of rows, to join nets in as few places as
   possible: facing each other, each pair's drains share one channel and
   the dummies' gates, on `vss`, reach the rails, 14 places; with the
   sources on the rails, 16. (So the engine turned them, with MD. The
   rows' own dummies are tied where they are and steer nothing, and the
   engine would turn the outer pairs' sources to the rails instead, so
   the layout now states this turning, `turning: PAIRS_FACING`; every
   row's sources on the rails is `SOURCES_TO_TAPS`. See
   [Dummies](#dummies).) And every net's columns are of the minimum
   width, with a single via of each level to each track and rail; `vss`,
   its own image, has a pair, one either side of the axis (`ibias` has
   one, on it). Classification: intent: the engine isn't told that the
   sources carry the current that sets the ratios, and a track of the
   tap's own net costs it as much as any other net's.

2. **Dummies were schematic devices, and their gates couldn't be tied
   where they are.** (So it was, with MD; since proposals/matching.md's
   step 6, the rows' own dummies are tied where they are, and the
   layout uses them: see [Dummies](#dummies).) A picture had no dummy,
   so MD was in the schematic, with a parameter that only the layout
   needs (`dummy_fingers`, a multiple of the picture's 12 places), and
   its gate on `vss` is a net that the rows
   route as any other: to a rail where the gate faces a tap row, or else
   to a `vss` track and the columns. That is what steers the turning of
   finding 1. With the dummies' gates on `ibias` instead (their source and
   drain on `vss`, so they carry no current), the cheapest way turned the
   outer pairs' sources to the rails but the middle pair, the reference's,
   towards each other, for a cell 1.2 µm (4 %) lower. The reference's
   sources were then 33 to 37 µV above `outc`'s and `outd`'s, which moved
   by +326 and +358 ppm at tt and by up to +454 ppm; with the substrate
   tie at 1 kΩ, by up to +509 ppm, and grounded at the columns' middle,
   by +81 and +75 ppm, up to +102 ppm (+145 ppm with the tie at 1 kΩ).
   Of each of these, `ibias`'s drops (finding 12) are +28 ppm on `outc`
   and `outd` alike: with `vss`'s alone, +298 and +330 ppm at tt, up to
   +417 ppm. The dummies' gates would also load `ibias`: their twelve
   fingers of 2 × 8 µm are on with no voltage across them, so all of
   their gate capacitance counts, about half as much again as the units'
   in saturation. In that copy the step of finding 3 kicks `ibias` by
   5.40 mV (7.05 mV as drawn), but `ibias` recovers with a time constant
   of 78 ns (54 ns), and `outa` comes within a tenth of its error at 3 ns
   only 175 ns after the step (125 ns). By hand, a dummy's gate is tied to
   its own source at the row's end, which needs no track and leaves the
   turning to the transistors. Cost: the dummies' gates take part in
   choosing the turning of finding 1, whose costs these are against, and
   the schematic has a parameter for the layout. Decision: a picture names
   only the schematic's devices, so a dummy is one, and its gate is a net
   that the rows route, and count in choosing the turning, as any other.
   Classification: picture-vocabulary.

3. **`outd`'s two columns run beside `ibias`'s over the whole height of
   the cell.** `ibias` is the gate of every unit, and in a DAC `outd`
   switches the most current. Their columns are 0.56 µm apart for 31 µm,
   so `ibias` has 6.26 fF to `outd`, against 2.54 fF to `outc` and
   1.13 fF to `outa`, whose columns are 16 and 17 µm away (on sky130A,
   9.56 fF against 4.96 and 2.39 fF). A 1 V step on `outd` in 1 ns (from
   0.5 V below half the supply to 0.5 V above it, the other outputs at
   half the supply, at tt and 27 °C) kicks `ibias` by 7.05 mV
   post-layout, against 2.77 mV in the schematic (the transistors' own
   overlap); a step on `outc` kicks it by 3.30 mV, against 1.38 mV. After
   the step on `outd` (times from the end of its 1 ns ramp), `outa`'s
   current is 8.5 % high 0.5 ns after it and 4.1 % high 3 ns after it,
   against 1.8 % at both times in the schematic: post-layout, a faster
   part is mostly gone by 3 ns. Then `ibias` recovers through M0, with a
   time constant of 54 ns (52 ns in the schematic): that of `ibias`'s gate
   capacitance, about 1.7 pF, over M0's transconductance, which the wiring
   hardly changes. So `outa` is still 2.8 % high 20 ns after the step
   (1.3 % in the schematic), and comes within a tenth of its error at 3 ns
   only about 120 ns after the step, before and after layout. What layout
   costs is the larger kick: 2.2 to 2.5 times the schematic's error from
   20 to 120 ns after the step, which takes 43 to 50 ns longer (54 ns
   times ln 2.2 to 2.5) to settle to a given error. The spec's nominal
   step test now bounds regressions in these measurements; a DAC's
   sampling limit is still missing (see [Output steps](#output-steps)).
   Decision: the place of columns. The nets that are their own images and
   span the cell are placed in the order of their names: `ibias` first,
   on the axis; then `outc` and `outd`, as pairs either side of it as near
   their terminals' middle as is free, which for `outd`, all over the
   array, is a column pitch from `ibias`; `vss` last, at ±8.52 µm.
   Classification: engine-bug. The schematic says which net is sensitive
   and which is quiet: it declares `ibias` a bias port (`bias` in
   `mirror_bank.py`), the outputs output ports and `vss` a ground, and
   these roles reach the `Layout` with the schematic's ports, but nothing
   in the layout reads them. A rule on the roles alone, a ground's column
   rather than a signal's beside a bias's where both are as short, costs
   nothing here: a scratch copy with `vss`'s and `outd`'s columns swapped
   (`vss` at ±0.56 µm, `outd` at ±8.52 µm), which lengthens no track and
   leaves the cell's size as it is, has 3.87 fF between `ibias` and
   `outd`; the step kicks `ibias` by 5.65 mV, `outa` is 2.2 % high 20 ns
   after it, and at DC the ratios move by +1, +1, +97 and +128 ppm at tt
   (+1, +1, +99 and +130 ppm as drawn).

4. **`outa` and `outb` cross the axis above the top tap row, far from
   the middle rows that they are in.** Their columns run from the channel
   between the middle rows up to four tracks above the top tap row,
   16.3 µm (14.0 µm on sky130A). Each has 10.6 fF, 4.53 fF of it to the
   other. A scratch copy that crosses them in the channel between the
   middle rows instead, on four tracks above that channel's others, with
   every column where it is here, gives each 9.28 fF, 3.39 fF of it to the
   other: the crossing's channel costs 1.3 fF (14 %) on each. That copy is
   0.15 µm taller, and its ratios move as this layout's do (+3.5, +3.5,
   +97 and +128 ppm at tt). The crossing itself costs little more: an
   uncrossed copy, which puts both of M1's units in one middle row and
   both of M2's in the other, gives them 9.3 and 9.2 fF, 2.99 fF between
   them (their centroids are then a row apart, and post-layout their
   ratios move by -17 and +14 ppm, no longer alike). The two still match
   each other, as the symmetry test checks. Decision: the channel of the
   crossing, always the one above the rows. Classification: trade-off:
   decisions/rows.md rejected the channel nearest the rows that use the nets
   for the preamplifier, whose upper row it moved past the latch-up
   distance from its tap; here that channel already holds both nets'
   tracks, and each middle row has its tap row on its other side.

5. **Every port that is its own image gets two full-height columns, both
   pins.** `outc`, `outd` and `vss` have a column either side of the
   axis over the whole cell, where a parent needs one. The second costs
   about 2.7 fF: in the scratch copy without an axis of finding 6, where
   every net has one column, `outc` has 10.2 fF and `outd` 11.8 fF,
   against 12.9 and 14.5 fF with two (the uncrossed copy of finding 4,
   whose `outc` and `outd` have the same terminals). Decision: a net that
   is its own image has a column on the axis or a pair either side, and
   every port's columns are pins over the cell's height (a net that
   crosses its image has had one pin since "A net that crosses the axis
   has one pin" in decisions/rows.md). Classification: trade-off: one of
   the pair could span only the channels it joins, as the other side of a
   crossing net does, for less capacitance, at the cost of different
   surroundings for the columns beside the two.

6. **Without an axis, every column goes right of the middle.** The
   picture without `|` (the same rows, `MD M1 M1 M0 M0 M2 M2 MD` and so
   on, with the symmetric pair dropped from the schematic, as the picture
   would otherwise have to mirror it) puts every column between x = 0 and
   17.6 µm: each net's terminals are symmetric about the middle, and a
   column goes to their median, the upper of the two middle ones. The
   left half of the array has no column. The ratios move far more than
   with the axis, `outc` and `outd` by -540 and -509 ppm at tt and by up
   to -684 ppm (+165 ppm with the axis), but not because of where the
   columns are: a scratch copy whose median is the middle of the two
   middle values puts the columns in the middle (`ibias` at 0, `outa` at
   0.56, `outb` at -0.56, `outc` at 1.12, `outd` at -1.12 and `vss` at
   1.68 µm), turns the rows as the first copy does, and moves `outc` and
   `outd` by -556 and -525 ppm, up to -704 ppm. What moves them is that
   without the axis the rows are turned otherwise, the third row from the
   top with its sources and drains up, so that its sources, among them
   half of M0's, are strapped to the tap rail above it, and that `vss` has
   one column: M0's sources are 150 µV above ground in the mean, `outc`'s
   and `outd`'s 217 µV (113 µV with the axis's two columns), and 139 µV
   apart within `outd` (48 µV). (Of the moves, `ibias`'s drops, finding
   12, are +68 and +100 ppm.) The columns' place costs something else:
   `outa` and `outb`, no longer a symmetric pair, move by +50 and -54 ppm
   at tt with every column right of the middle, and by +10 and -13 ppm
   with the columns in the middle. Each has a unit in the third row,
   strapped to the rail, and one in the fourth, on the middle channel's
   `vss` track, M1's right of the middle, near `vss`'s column at 8.52 µm,
   and M2's left of it. The middle costs a track, though: `outb`'s tracks
   there reach across the axis, past `ibias`'s, and the channel above the
   third row needs three indices instead of two, which makes the cell
   0.6 µm (2 %) taller, 30.3 µm. Decision: the place of columns (`median`
   in `routing.place_columns`). Classification: trade-off: with an even
   number of terminals, any x between the two middle ones makes the
   tracks as long; always the upper one sends every net of a
   common-centroid row the same way, and the middle keeps a net's two
   sides alike but crowds the tracks at the axis.

7. **Until matched groups had levels, nothing checked the matching.** The
   engine has no notion of a common centroid. The drains' centroids are
   at the middle here because the picture is point-symmetric and the
   channels above and below the middle happen to have the same tracks, so
   that the rows' heights are symmetric too; a picture whose channels
   differ would move them, and until the matching test (below) no test
   would say. The tracks' order isn't symmetric: from the bottom, the
   upper channel has `vss`, `outc` and `outd`, the lower one `vss`, `outd`
   and `outc`, so `vss`'s track is beside the sources of rows 2 and 6
   (from the top), not of row 5, row 2's image, and row 1's sources cross
   two tracks to reach it while row 6's, their image, cross none. At DC
   that costs nothing measurable here: with `vss` grounded at the
   columns' middle, each device's sources are within 1.4 µV of each other.
   Nor are the units' places alike. An end unit's outer finger has 9.0 µm
   of diffusion beyond its gate, to the row's end past the dummy, its
   inner finger 17.5 µm, and a centre unit's fingers 26.0 µm (8.5, 16.8
   and 25.1 µm on sky130A). The reference M0 is centre units only, `outa`,
   `outb` and `outc` are end units only, and `outd` is half of each. With
   three units a row, no arrangement of the units makes the members'
   places alike: a row's centre unit straddles the axis and is its own
   image, so M1 and M2, each other's images, can only be end units, and
   the centre units go to the others. Where the reference is doesn't
   change that: M0, its own image with two units, could be the centre
   units of rows 1 and 6, or 2 and 5, as well as of the two middle rows,
   its centroid at the middle in each, or the end units of one row, which
   would move its centroid off the middle. The stress that the diffusion's
   edge puts on a channel then moves `outa`'s, `outb`'s and `outc`'s
   ratios by the whole difference between the two kinds of place, and
   `outd`'s by half of it. Neither PDK's extracted transistors carry the
   distances from their gates to the diffusion's edges (`sa`, `sb`) that
   the models' stress terms would need, so no simulation here shows it.
   The symmetry test compares `outa` with `outb` (266 parasitics; 410
   with MD, whose gates' straps and tracks it compared too), both end
   units, but `outc` and `outd` are their own images, so nothing
   compares their units with each other (the 48 µV of finding 1), or the
   reference's surroundings with an output's. Simulation had no
   gradients, so the spec couldn't show what the common centroid gains
   either; its gradient test does now (see Gradients). Cost: none that a
   simulation here can measure.
   Decision: the rows know which devices are mirror images (the picture's
   axis, the schematic's symmetric pairs) and nothing else about which
   must match. Classification: intent (which devices must match, and how
   well) and picture-vocabulary (a picture can say pairs, not groups).
   Since the schematic's matched groups have levels, the matching test
   checks the array: the centroids, the diffusion lengths (29.7 % apart
   on gf180mcuD) and the members' second moments (see
   [Matching](#matching)). The rows are still told nothing.

8. **Pins are where the routing puts them.** Every port's pin is an
   `m3` column over the whole height, at the x the routing chose (on
   gf180mcuD): `outa` at -17.04 µm, `outb` at +17.04 µm, `outc` at
   ±16.48 µm, `outd` at ±0.56 µm, `ibias` at 0 and `vss` at ±8.52 µm,
   interleaved in the middle half of the cell. A DAC would want the
   outputs together at one edge, towards its switches, and the bias
   apart; a parent's `m4` wires to these pins cross the array. The cost
   is in the parent's wiring, which the block alone can't measure: a wire
   on `m4` from the cell's right edge to `outd`'s pin at +0.56 µm runs
   34 µm over the array, across four other nets' columns. Decision: a
   port's pin is its column, wherever the place of columns (finding 3)
   puts it. Classification: picture-vocabulary: a picture can't say where
   a pin goes.

9. **Long rows are contacted along their whole length, and Magic makes a
   resistor of every contact.** The poly head that joins a row's units'
   gates, 49.4 µm long on sky130A (50.6 µm on gf180mcuD), has contacts
   all along it, and so have the four tap rows (66.5 µm). On sky130A the
   extracted netlist has 11,072 resistors (4,279 on `ibias` and 6,723 on
   `vss`, mostly contacts of 152 and 585 ohms in parallel), against 322
   on gf180mcuD; with MD it had 10,172, 5,823 on `vss`, and the contacts
   of the rows' dummies' heads and ties, all on `vss`, add the other 900.
   The symmetry test's dense pseudo-inverse of each net's network took
   689 s, eleven times its limit; it now solves the network sparsely, in
   1.0 s ("Resistances between terminals come from a sparse factorization
   of the net's network" in decisions/verification.md). Simulating it is slow: with
   MD's netlist, one at a time, a sweep of the outputs took 16 s against
   7 s before layout, an operating point 10 s against 7 s, and 100 Monte
   Carlo samples 156 s against 99 s, so that the sky130A post-layout spec
   simulated 1.6 times as long as the schematic's (its test took 420 s
   with 4 workers, on a machine with a load average of 20 to 40).
   Decision: the contacts of poly heads and taps, along all their length.
   Classification: trade-off: fewer contacts would make gates slower to
   charge, which costs a fast block and not this one.

10. **A device's fingers are split evenly between its places**, so every
    place of a device with a unit on the axis is one finger, and the
    picture writes each other unit as two names (`M4 M4`). It draws what
    two-finger places would, so it costs only reading. Decision: the rows
    split a device's fingers evenly between its places in the picture
    (`planning.plan`). Classification: picture-vocabulary.

11. **Area.** The cell is 69.0 × 31.4 µm (2.2 : 1) on gf180mcuD,
    2170 µm², of which the units' gates are 576 µm² (27 %), and
    66.7 × 26.8 µm (2.5 : 1) on sky130A, 1790 µm². The crossing's four
    tracks rise about 2.5 µm above the top tap row over the middle 35 µm
    only, so the cell's top corners, 2 × 17 µm wide, are empty. The
    two-row picture of the same array would be 171 × 13.7 µm (12.5 : 1):
    long units need a picture of several rows, and so a tap row every two
    rows (four in all). The dummies, as long as the units, a finger at
    each end of each row, take 2 × 8.6 µm of each row's 68.5 µm of
    diffusion (25 %). They needn't be as long: dummies 1 µm long beside
    the units, sharing their diffusion, would make the array 14 µm (20 %)
    narrower, 54.5 µm. The rows would draw those as MD, a schematic
    device of whatever length the schematic gave it (the units', so far);
    the rows' own dummies are always of the end finger's length, and a
    shorter one would need an option that the rows library hasn't
    (decisions/rows.md, "A row's dummies are a statement of its plan", leaves
    it for later), or MD (`dummies: SCHEMATIC`) of a length of its own,
    which the schematic doesn't offer. The units' length is kept for the
    stress that the diffusion's edge puts on a channel: with it, an end
    unit's outer finger has 9.0 µm of diffusion beyond its gate, against
    2.0 µm with 1 µm dummies, though still less than its inner finger's
    17.5 µm and a centre unit's 26.0 µm (finding 7). Decision: the
    crossing's channel (finding 4), and the dummies' length, which the
    rows library makes the end finger's, the units'; the rest of the
    cell's size follows from the picture (six rows, a tap row every two).
    Classification: trade-off: the dummies' area against the stress at
    the end units.

12. **The reference current flows to M0's drains along the column that
    every unit's gate is tapped from.** M0 is diode-connected, so `ibias`
    carries the 5 µA reference current, from its pin to M0's drains on the
    middle channel's `ibias` track. Its pin is its column on the axis,
    which also joins every row's gate track, and the extraction joins its
    port to the column's bottom end (through 0.31 Ω), so the current runs
    up the column past the gate tracks of the three lower rows: their
    gates are 21.9, 8.6 and 6.6 µV above the upper rows', from the bottom
    up (the lowest holds three of `outd`'s eight units, the next two of
    `outc`'s four and one of `outd`'s, the third half of M0's, `outa`'s
    and `outb`'s). `outd`'s gates are then 6.0 µV above M0's in the mean,
    and 21.9 µV apart; `outc`'s 1.0 µV above M0's (on sky130A, 2.3 and
    0.3 µV, `outd`'s 8.5 µV apart). Cost: with `vss`'s wiring shorted in
    the extracted netlist, which leaves `ibias`'s drops alone, `outc` and
    `outd` move by +7 and +39 ppm at tt and 27 °C (`outa` and `outb` by
    0.1 ppm), and `outd` by up to +50 ppm (at ff and -40 °C): 30 % of
    `outd`'s whole move (finding 1). On sky130A, +4 and +21 ppm at tt, up
    to +26 ppm, 13 % of `outd`'s. It depends on where a parent feeds
    `ibias`, as finding 1's cost does on where it grounds `vss`: fed where
    the column meets the middle channel's track, no current passes a
    gate's tap, and `outc` and `outd` move by +93 and +92 ppm at tt, as
    with `vss`'s drops alone. The scratch copies of findings 1 and 2, whose
    gate tracks are elsewhere, have `outc`'s and `outd`'s gates 4.6 and
    4.3 µV above M0's, and there `ibias` moves both by +30 and +28 ppm
    alike; in the copy without an axis of finding 6 it moves them by +68
    and +100 ppm. Decision: a net is routed as one, whether its terminals
    carry its current (a diode's drain) or only sense its voltage
    (gates), and its pin is a column that joins them all: nothing brings
    the current to the diode's drain apart from the branch that the gates
    take their voltage off, as a Kelvin connection drawn by hand would.
    Classification: intent: which of a net's terminals carry its current
    depends on the circuit's operating point, which the engine isn't told;
    here the schematic shows that M0 is diode-connected, but not where a
    parent feeds the net, which the pin over the cell's height leaves to
    the parent.
