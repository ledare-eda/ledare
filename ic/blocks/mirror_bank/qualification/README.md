# Authored-routing qualification

The default is the complete `bank_authored_layout.py` construction ported from
`t3/routing-research-checkpoint`, using public `Layout.place_rows` bindings instead
of the archived private native-row reconstruction. The previous implementation
remains callable as `automatic_mirror_bank_layout` for explicit comparisons.
Schematic parameters, electrical limits and parasitic tolerances are unchanged.

## Reproduce

From the repository root, using pinned Bazel 9.3.0 via bazelisk:

```sh
for pdk in gf180mcuD sky130A; do
  timeout 2400s env USE_BAZEL_VERSION=9.3.0 bazelisk run \
    //ic/blocks/mirror_bank:mirror_bank_sweep -- \
    ic/blocks/mirror_bank/qualification/$pdk.textproto \
    --out scratch/bank_qualification/authored_$pdk
  timeout 2400s env USE_BAZEL_VERSION=9.3.0 bazelisk run \
    //ic/blocks/mirror_bank:mirror_bank_sweep -- \
    ic/blocks/mirror_bank/qualification/$pdk.textproto \
    --layout=ic.blocks.mirror_bank.mirror_bank_layout:automatic_mirror_bank_layout \
    --out scratch/bank_qualification/automatic_$pdk
done
```

Each directory retains a `ledare.SweepReport` in `report.textproto`, complete
parameters, GDS, verified extracted SPICE, DRC/LVS outputs and logs per variant.
The sweeps run every existing test before and after layout: all PVT ratio and
output-range conditions, 100-sample Monte Carlo at each of five matching
conditions, all signed gradient cases, area, coupling and both nominal output
step directions. They also report geometric matching and extracted parasitic
requirements. A sweep's successful exit alone does not mean matching passed;
inspect its symmetry and matching reports as well as electrical expectations.

The nominal block tests exercise the same construction and unchanged spec.
Both PDKs pass the complete pre/post-layout spec. The worst nominal-layout
3-sigma ratio spreads are 2.082% (GF180) and 2.543% (SKY130), below the unchanged
3% limit. The nominal step's worst bias kicks are 4.699 and 4.355 mV respectively.
Worst threshold-gradient sensitivities are 0.018/0.019 ppm per mV/mm
(GF180/SKY130), and current-factor sensitivities 0.059/0.040 ppm per %/mm;
the limits remain 300 and 3000 ppm respectively.
The bank's geometry golden uses the finite medium-test budget for its multi-row
transforms and size mutations; the routing solver still has its 30-second limit.
`bank_authored_layout_check_test_<pdk>` checks DRC/LVS at all five retained
parameter points. `bank_authored_layout_test` checks finger accounting, public
placement without automatic planning/routing, the retained relationships,
reversed crossing tracks, swapped weighted-output columns and the support
boundary. Historical dummy/turning and column-spacing studies explicitly use the
retained automatic generator.

## Construction and support boundary

Six rows retain the reference's common-centroid picture, with four substrate
rails and twelve native end dummy fingers. Explicit native-envelope gaps are
840/2060 nm (gate/pair channels) on GF180 and 600/1520 nm on SKY130. They reproduce
the nominal reference's device placement without running automatic routing;
width/length changes use the same minimum gaps and normal PDK clearances.

The supported topology has ROWS dummies, PAIRS_FACING orientation and four
reference fingers (`unit.fingers * unit.multiplier * reference_units == 4`),
one finger per reference placement. Each selected unit output then has one
source/drain contact in each middle row. Different dummy/orientation choices or
more contacts require another authored construction and raise a named error
before placement. There is no automatic fallback. Golden size mutations outside
this topology deliberately retain errors. Narrower rows can also leave too
little room for the chosen crossing: the SKY130 `unit width*2/3` golden records
that constraint failure, not a qualified layout.

`ibias_shield` remains an explicit choice of grounded M3 flanks. Unshielded
geometry is checked for connectivity, but the full electrical qualification
below is for the shielded parameter files. The historical automatic generator
still supports the original dummy and turning studies; their results do not
extend the authored topology's qualification.

The crossing retains `AccessFeed` records and a transform of a transformed
access group, with intent-selected `outa`/`outb` terminals. A further half-turn
relates the crossing tracks in their native physical frame. Mirroring the
middle pair's bias and ground collector/feed groups in y balances its nearby
metal. Both outer pairs also have a second ground collector: supplying that
parallel feed only in the middle lowers its ground potential enough to fail
the bank-wide wiring-drop requirement. Giving all three pairs the same treatment
restores that requirement without a new exception.

These are block construction choices. They add no framework primitive, inferred
route choice, capacitance exclusion or lowerer objective. Port extents change:
`outa`/`outb` export local M2 crossing wires; `ibias`, `vss`, `outc` and `outd`
export external M3 trunk segments. They are not full-height reference columns;
parents must use the actual exported pin layer and window.

## Matching and capacitance correction

The archived balanced crossing eliminated resistance mismatches but retained
bias/output and ground/output capacitance mismatches. Reproducing it at the
reference placement gives GF180 C(ibias,outa/outb) = 1.114/1.202 fF and
C(vss,outa/outb) = 0.932/0.893 fF. The archive reports SKY130 values of
1.806/1.903 and 1.739/1.662 fF. Centering the tracks alone does not solve these
differences. The reflected surrounding collectors do.

The verifier still uses 0.01 fF plus 1% for capacitance, and 1 ohm plus 2% for
resistance. Neither schematic intent nor these tolerances is relaxed. The
unit-output group now meets every geometric requirement, including same metal
and no unrelated metal. The obsolete unrelated-metal exceptions for both groups
are removed. The whole ratioed bank still falls short of three geometric rules:
unequal diffusion lengths, unequal second moments and unequal gate-metal coverage.
Its pre-existing per-finger coupling shortfall also remains. Equal unit outputs
do not establish equal per-finger loading of differently weighted outputs.

The final extracted unit-output comparisons have zero R/C mismatches at all five
retained points on both PDKs. Nominal capacitances, measured from untouched,
LVS-verified extractions on 2026-10-21 with the repository's pinned tools:

| Wiring metric | GF180 automatic | GF180 authored | SKY130 automatic | SKY130 authored |
|---|---:|---:|---:|---:|
| C(ibias, outa/outb), fF | 1.124 / 1.117 | 1.109 / 1.098 | 2.379 / 2.375 | 1.796 / 1.779 |
| C(vss, outa/outb), fF | 3.131 / 3.134 | 0.979 / 0.994 | 4.126 / 4.125 | 1.814 / 1.833 |
| Sum C(outputs, ibias), fF | 8.148 | 5.515 | 16.327 | 9.062 |
| C(ibias, vss), fF | 77.391 | 92.466 | 95.551 | 109.560 |
| C(outc, vss), fF | 4.248 | 6.908 | 5.324 | 8.342 |

The small remaining unit-output differences are within the unchanged tolerance.
These totals group resistive subnodes back into their logical nets and exclude
intrinsic MOS capacitance. The new routing reduces output-to-bias coupling and
unit-output wiring load, but increases the bias net's loading to ground and
`outc`'s loading to ground. The full spec, rather than a claim of uniformly
improved parasitics, determines electrical acceptance. Changed port extents are
also part of this comparison.

## Parameter probes

The files retain five discrete points on each PDK. Base is a 4 × 8 um unit in
two fingers, two reference units, ROWS dummies and PAIRS_FACING orientation.
Each other point changes only the named field; these are not a continuous
qualified range or a qualification of different contact topologies.

All five GF180 points pass every electrical expectation, before and after
extraction, with zero R/C symmetry mismatches. On SKY130, base, both width
variants and the 8.8 um length point pass every electrical expectation. The 7.2 um length point is a boundary:
its schematic `outa` spread exceeds 3% in three matching conditions, up to
3.158%, in both automatic and authored runs. Its post-layout expectations pass,
but that does not qualify a point whose schematic fails. No limit or sample
population is changed to accept it.

| Point | GF180 authored area (um²) | SKY130 authored area (um²) | Qualification |
|---|---:|---:|---|
| Base | 2117.32 | 1764.40 | Both PDKs |
| Unit width 3.6 um | 2054.06 | 1679.87 | Both PDKs |
| Unit width 4.4 um | 2204.57 | 1848.92 | Both PDKs |
| Unit length 7.2 um | 1930.95 | 1604.08 | GF180; SKY130 schematic Monte Carlo boundary |
| Unit length 8.8 um | 2303.68 | 1924.72 | Both PDKs |

All four paired sweeps complete all five points. Every point passes DRC/LVS,
has zero R/C symmetry mismatches, and meets the wiring-drop requirement. The
only electrical failures are the shorter SKY130 unit's schematic spread noted
above, shared by both generators. Authored layouts have three geometric
shortfalls and one per-finger coupling shortfall in the whole bank; automatic
controls have five geometric shortfalls and the same coupling rule outstanding.
There are no unit-output shortfalls in the authored layouts. The reported Monte
Carlo spreads use the original populations and seeds; extraction can change
device enumeration, and the standard deviation from 100 samples has about 7%
uncertainty, so differences between estimates do not by themselves establish an
improvement in mismatch.

Area limits remain 2709 um² (GF180) and 2240 um² (SKY130). The bank's current
budget, ratio, compliance, spread and gradient limits also remain fixed.

## Layout review

Render the default with the normal manual targets:

```sh
timeout 180s env USE_BAZEL_VERSION=9.3.0 bazelisk build \
  //ic/blocks/mirror_bank:mirror_bank_gf180mcuD_render \
  //ic/blocks/mirror_bank:mirror_bank_sky130A_render
```

The PNGs are in `bazel-bin/ic/blocks/mirror_bank/`. The nominal reference and
authored arrays have identical device placement and dummies. The authored layout
is wider because its M3 columns stand outside the array, and shorter because the
unit-output crossing lies between its middle rows instead of above the top rail.
Its nominal area falls 2.3% on GF180 and 1.5% on SKY130.

To inspect a reference or resized layout, render the corresponding sweep GDS:

```sh
timeout 180s env USE_BAZEL_VERSION=9.3.0 bazelisk run //ic/ledare/layout:render -- \
  --gds="$PWD/scratch/bank_qualification/automatic_sky130A/base/layout.gds" \
  --pdk=sky130A --out="$PWD/scratch/bank_automatic_sky130A.png"
```

Validation: `bazel test //...` passes all 395 tests, including ty; full lint
and repository formatting checks pass. Both nominal renders were inspected.
All runs used pinned Bazel 9.3.0 with finite command timeouts. The SKY130 paired
sweeps complete in about 36 minutes each with the sweep defaults (five variant
jobs, four simulation workers per variant). The golden's medium-test budget
covers its full geometry corpus without increasing the metric solver deadline.
