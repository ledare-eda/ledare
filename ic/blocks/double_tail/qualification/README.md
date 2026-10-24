# Authored-routing qualification

`double_tail_authored_layout.py` owns the complete double-tail construction
ported from `b5873ab` (`t3/routing-research-checkpoint`). It uses public
`Layout.place_rows`, `MatchedNets`, collectors, explicit orders and reflected
routing groups. There is no private row reconstruction or automatic routing in
this implementation. `double_tail_layout` uses it by default for the plain input
pair on both PDKs.
The explicit input-quad choice retains automatic routing, also callable as
`automatic_double_tail_layout`. SKY130 uses a qualified 7 um PMOS latch and
28 um PMOS tail; GF180 sizes and all spec limits are unchanged.

## Construction and interface

Both stages keep their original device picture and orientations. The input pair
is plain, with M0 between its halves. Explicit minimum native-envelope gaps retain
the checkpoint's transistor row coordinates at nominal sizes; PDK device/body
clearances still apply. Native tap rails span transistor diffusion, rather than
inheriting automatic-routing column extents. This intentionally changes the
checkpoint geometry, particularly the SKY130 supply trunk positions.

M1 straps connect diffusion supplies to body rails, and M2 collectors join each
stage's local terminals. Reflected M3 integrating-node trunks flank the input
pair; output trunks stand outside them. M3 feedback-gate spines connect to two
M4 crossing tracks. The complementary clock leaves the PMOS gates downwards,
then runs above that row on M3. Explicit orders keep its via pads below the
PMOS tail collector, including for wider PMOS fingers.

The selected default has reflected supply trunks and paired outer-output
tracks. Each output reaches both crossing heights through an outer M3 trunk
and an inner M4 turn, forming a deliberate same-net loop. The central crossing
still differs under vertical reflection; equal per-layer output metal areas do
not establish equal extracted capacitance or behavior.

Four layout entry points retain the comparison sequence:

* `double_tail_direct_layout`: one supply trunk and direct feedback.
* `double_tail_paired_supply_layout`: reflected supply trunks and direct feedback.
* `double_tail_reversed_layout`: reflected supplies, exchanged feedback heights.
* `double_tail_authored_layout`: reflected supplies and paired output tracks.

They are in `ic.blocks.double_tail.double_tail_authored_layout`. The helper
`draw_double_tail` returns public native geometry, the retained routing and the
lowering result for inspection. It explicitly rejects the cross-coupled input
quad; that alternative remains available through the automatic generator.
Reflection axes use corresponding extreme contacts, so collected PMOS drains
can have several contacts. Supply vias use a separate lane on the native rail
when it fits, or an explicit M1 extension beyond the outer strap when it does
not. Feedback branches choose the channel between the gates when both minimum
areas fit, or approach both gates from the axis side. Coincident ground straps
share an explicit rail joint. These choices preserve the nominal drawings.

The authored interface exports `inp`/`inn` on M2, `clk`/`vss` on M1 and the
remaining ports on M3. The retained automatic layout exports M3 columns. No
schematic port declares
an edge requirement. Native-layer exports are the chosen default interface;
parents connect through their actual pin layers. The SKY130 known failure gate
is removed after full qualification, so other blocks can now use this block.

## Reproduce

Use the pinned Bazel version through bazelisk. These commands explicitly override
any shell-level Bazel version selection and give each sweep a finite timeout:

```sh
for pdk in gf180mcuD sky130A; do
  USE_BAZEL_VERSION=9.3.0 timeout 1500s bazelisk run \
    //ic/blocks/double_tail:double_tail_sweep -- \
    ic/blocks/double_tail/qualification/$pdk.textproto \
    --out=scratch/double_tail_authored_$pdk
  USE_BAZEL_VERSION=9.3.0 timeout 1500s bazelisk run \
    //ic/blocks/double_tail:double_tail_sweep -- \
    ic/blocks/double_tail/qualification/$pdk.textproto \
    --layout=ic.blocks.double_tail.double_tail_layout:automatic_double_tail_layout \
    --out=scratch/double_tail_automatic_$pdk
done
```

For the original SKY130 sizes in the comparison below, use
`original_sky130A.textproto` instead of `sky130A.textproto`, and run it once with
each layout override. The retained automatic generator at the new 7/28 um sizes
is a separate comparison, not the historical baseline. `candidate_sky130A.textproto`
pins the selected 7/28 um point explicitly and runs the full spec.

The nominal sweeps run every test: decisions at all 60 conditions, delayed
`clkb`, coupling, area, systematic offset, 30-sample Monte Carlo and gradients,
before and after extraction. Each output directory retains parameters, GDS,
SPICE, verification logs and the complete `ledare.SweepReport` textproto.
A completed sweep can contain failed expectations or errors; inspect the report.

`parameters_gf180mcuD.textproto` runs the full spec at four additional discrete
parameter points. `timing_sky130A.textproto` explores switch width/finger count,
a larger latch and a stronger input tail, selecting area, decisions, coupling
and systematic offset. `latch_sky130A.textproto` extends the latch screening
after adding explicit clock/tail-collector clearance. Run these files through
the same sweep binary with the authored layout override. Timing screening does not qualify Monte Carlo or gradients.

## Original-size routing comparison

Measured on 2026-10-21 against the automatic default at `1782b8e`, with the
original SKY130 4/16 um PMOS sizes and unchanged GF180 sizes, using the
repository's pinned PDKs, extraction and simulation. Both nominal full-spec
sweeps completed without errors. GF180 passes every electrical expectation;
SKY130 fails only decision time, at five of 60 conditions rather than six.
Monte Carlo, gradients, delayed-clock decisions, reset/precharge, kickback,
residual, coupling, energy, systematic offset and area pass on both PDKs.

| Post-layout metric | GF180 automatic | GF180 authored | SKY130 automatic | SKY130 authored |
|---|---:|---:|---:|---:|
| Width x height (um) | 12.34 x 21.93 | 15.36 x 19.64 | 10.77 x 20.69 | 9.75 x 18.95 |
| Area (um²) | 270.62 | 301.67 | 222.83 | 184.76 |
| Worst decision time (ps) | 628 | 587 | 877 | 601 |
| Conditions over timing limit | 0 | 0 | 6 | 5 |
| Worst supply/clock energy (pJ) | 2.95 | 2.78 | 1.009 | 0.954 |
| Weighted input coupling (fC) | 0.06125 | 0.01827 | 0.09406 | 0.01444 |
| Systematic offset magnitude (mV) | 0.162 | 0.782 | 0.0639 | 0.0828 |
| Monte Carlo offset, 3 sigma (mV) | 20.3 | 19.3 | 26.3 | 26.0 |
| Monte Carlo mean magnitude (mV) | 2.84 | 2.44 | 0.895 | 1.06 |
| Threshold-gradient sensitivity (um) | 6.92 | 6.93 | 4.00 | 3.99 |
| Extracted parasitic mismatches | 0 | 0 | 0 | 0 |
| Geometric matching shortfalls | 10 | 9 | 11 | 11 |

GF180 area grows 11.5% and SKY130 shrinks 17.1%; both remain within the original
area limits. Output mutual wiring capacitance falls from 1.806 to 0.533 fF on
GF180 and from 2.261 to 0.678 fF on SKY130. Output-to-ground wiring capacitance
rises from 1.353 to 1.559 fF and from 1.439 to 1.635 fF, respectively. These are
extracted SPICE capacitances with resistive subnodes grouped into their logical
nets, excluding intrinsic MOS model capacitance. The routing change is not a
uniform reduction of every capacitance. Likewise, GF180 systematic offset grows,
although it stays below the unchanged 1 mV limit. The Monte Carlo estimates use
30 samples and do not establish a statistically significant improvement.

The candidate retains the automatic layout's matching shortfalls except that
GF180's input pair now passes "no unrelated metal". Four groups' wiring-drop
requirements remain explicitly unchecked, as before, because the clocked block
has no DC operating point. No intent or spec limit is weakened; the now-passing GF180 metal exception is
removed from the default.

## Qualified default and SKY130 sizing

The complete spec passes before and after layout on both PDKs with the final
default. SKY130's selected 7/28 um PMOS sizes retain one-finger switches and the
original input stage. Its 494.8 ps worst decision leaves 5.2 ps within the fixed
500 ps limit over all 60 conditions. No parasitic mismatch is reported. The
normal Bazel pre/post-layout targets and the independent full-spec sweep agree;
both cover 30-sample Monte Carlo, gradients and delayed `clkb`. The table is
the normal targets' since the rows' bounds stand for their own layers
([routing pictures](../../../ledare/docs/proposals/routing_pictures.md), gap
5), which made the cell 0.55 and 0.59 µm narrower, and a run meets its minimum
area with the pads at its ends (gap 9), which moved its routing within the
same cell; the sweep was before.

| Final post-layout default | GF180 | SKY130 |
|---|---:|---:|
| Width x height (um) | 14.81 x 19.64 | 9.16 x 20.45 |
| Area (um²) | 290.87 | 187.32 |
| Worst decision (ps) | 586.4 | 494.8 |
| Supply/clock energy (pJ) | 2.775 | 1.214 |
| Kickback (uV) | 169.6 | 411.1 |
| Residual (uV) | 1.14 | 74.0 |
| Systematic offset magnitude (mV) | 0.782 | 0.0738 |
| Offset, 3 sigma (mV) | 19.3 | 26.6 |
| Mean offset magnitude (mV) | 2.44 | 1.12 |
| Threshold-gradient sensitivity (um) | 6.93 | 4.06 |
| Current-factor sensitivity (uV per %/mm) | 9.60 | 1.17 |
| Parasitic mismatches | 0 | 0 |
| Geometric matching shortfalls | 9 | 11 |

The SKY130 latch sweep measures why this point is selected:

| PMOS latch / tail (um), switch fingers | Worst decision (ps) | Energy (pJ) | Parasitic mismatches | Result |
|---|---:|---:|---:|---|
| 4 / 16, one | 600.5 | 0.954 | 0 | Timing fails at five conditions |
| 6 / 24, one | 515.7 | 1.152 | 0 | Timing fails at two conditions |
| 7 / 28, one | 496.2 | 1.216 | 0 | Full spec passes; adopted |
| 8 / 32, one | 480.1 | 1.267 | 1 | Energy exceeds 1.2625 pJ |
| 6 / 24, two | 492.6 | 1.118 | 1 | Output/ground capacitance mismatch |
| 7 / 28, two | 475.9 | 1.178 | 1 | Output/ground capacitance mismatch |

The two-finger switch choices reduce a geometric matching shortfall but do not
meet parasitic intent. Doubling the input tail instead loses a decision at the
slow cold low-supply corner and high common mode. In the initial screen, two
1 um switch fingers could not fit the selected feedback-spine lane and were not
electrically qualified. These are rejected alternatives, not waived failures.
The initial broad sweep exposed a missing clock/tail-via
order for wider PMOS fingers. After adding that explicit order, the latch sweep
rechecked the physical and electrical candidates reported here.

No new matching exception is added. GF180's now-passing input-pair "no unrelated
metal" exception is removed. The remaining nine/eleven geometric shortfalls and
four unchecked DC wiring-drop requirements are the pre-existing ones. The
explicit quad remains callable through the retained automatic construction;
its old electrical studies do not qualify it at the new SKY130 latch sizes.

## Parameter coverage

The four additional GF180 full-spec points pass DRC, LVS, extracted parasitic
checks and every electrical expectation, including Monte Carlo and gradients.
`input.w=2.7 um`, `input.w=3.3 um` and two precharge fingers retain the candidate's
nine geometric shortfalls. Four switch fingers add a missing-dummy shortfall
for M5/M6; that point is an electrical/physical boundary probe, not a qualified
matching choice. These are discrete points, not a continuous support range.

Independent review identified parameter regressions hidden by updated error
goldens. Multi-contact PMOS drains, narrow supply-rail landings and coincident
GF180 ground straps were repaired without changing either qualified nominal
drawing. Three SKY130 golden variants still fail where the automatic construction
drew a layout: doubling `tail1.fingers` or `tail1.multiplier` leaves nearby ground
straps without a separation proof, and doubling `latch_p.l` cannot fit the
feedback-spine branches alongside the selected clock and crossing lanes. These
are known reductions in parameter coverage, not qualified operating points.
Use the explicitly named automatic layout to explore them; there is no automatic
fallback. The default adoption applies to the fully qualified nominal points.

## Regression and inspection

`bazel test //...` includes the authored construction's tests: all four nominal
variants pass connectivity, DRC and LVS on both PDKs. They compare native geometry,
non-supply geometry after supply pairing, non-output geometry after feedback
changes, reversed crossing correspondence, balanced output metal area and
inspection purity/provenance. A wider PMOS latch, additional PMOS/tail fingers,
standalone PMOS width changes and GF180's doubled input-tail multiplier also have
DRC/LVS coverage.
Eight golden entries pin the complete nominal drawings, alongside the block's 86-entry parameter-variant golden. Its entries recognize
all successfully drawn transistor fingers; named invalid constructions remain
explicit errors. The retained automatic quad has plan and geometry comparisons. Update them with:

```sh
USE_BAZEL_VERSION=9.3.0 timeout 180s bazelisk run \
  //ic/blocks/double_tail:double_tail_authored_golden -- --update
```

Generate GDS and exact route/environment inspection reports for `inp`, `fn` and
`outp`, choosing `direct`, `paired_supply`, `reversed` or `balanced`:

```sh
USE_BAZEL_VERSION=9.3.0 timeout 180s bazelisk run \
  //ic/blocks/double_tail:double_tail_inspection -- \
  sky130A balanced --out="$PWD/scratch/double_tail_inspection"
USE_BAZEL_VERSION=9.3.0 timeout 180s bazelisk run \
  //ic/ledare/layout:render -- --pdk=sky130A \
  --gds="$PWD/scratch/double_tail_inspection/layout.gds" \
  --out="$PWD/scratch/double_tail_inspection.png"
```

Inspection uses the chosen native-row reflection frame x=0 and a 1 um viewing
radius. Route differences retain candidate construction names, including the
central crossing's `cross_p`/`cross_n` and via pads. The reports are geometric
diagnostics; they do not replace extracted parasitic or spec checks. Normal
`double_tail_<pdk>_render` targets render the authored default. The inspection
tool accepts the current parameter files, so its default balanced construction
matches those renders. The full variant golden is sized `large`: metric lowering
of 86 parameter/PDK cases exceeds the usual small-test budget. Each lowering
retains finite 60 CPU-second and 300 wall-second limits; this separates solver
work from scheduling delays during parallel Bazel checks.
