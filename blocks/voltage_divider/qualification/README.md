<!--
SPDX-FileCopyrightText: Lumiary AB
SPDX-License-Identifier: Apache-2.0
-->

# Qualification

The layout, the stick diagram `voltage_divider.stk`, places the unit resistors
in one row of resistors and routes them, every port's pin on M3 at the cell's
edges, where a parent reaches it from outside the cell
([README](../README.md#layout)); it drew from routing pictures of each chain
until its port, which the sweeps below measured. The authored construction, in
`voltage_divider_authored_layout.py`, was the layout until then, and its
construction became the layout of a block of its own,
`voltage_divider_procedural`, a procedural layout, `voltage_divider.stk.star`,
which drew its cells byte for byte until its pins moved to the diagram's M3
straps and column at the cell's edges (P9b-D of
proposals/done/stick_hierarchy.md). **The measurements below are historical:**
the pictures' and the authored construction's, with its pins in the row, when
each was the layout. Schematic parameters and spec limits are the block's. The
spec's current results at the parameter files' sizes, on both PDKs before and
after layout, are in the qualification tables, which
`bazel run //blocks/voltage_divider:voltage_divider_qualification_table` renders
for the diagram and
`bazel run //blocks/voltage_divider:voltage_divider_procedural_qualification_table`
for the procedural layout
(`bazel run //blocks:tables -- //blocks/voltage_divider/... --output=<dir>`
renders all of the block's tables).

## Reproduce

`bazel test //...` runs the whole suite, the spec before and after layout, DRC,
LVS, the matching, symmetry and electromigration tests and the golden, at two
sizes on each PDK: the parameter files' (two top units and one bottom unit, 6 um
long on GF180 and 19 um on SKY130), which the pictures `UNITS2_1_GF180MCUD` and
`UNITS2_1_SKY130A` draw, and `voltage_divider_units2_2`'s, an even chain of 2 +
2 units, which turns the first unit over, 14 um long on SKY130, and which
`UNITS2_2_*` draw (see below). SKY130's units are long enough that each carries
at most the 100 uA per um of its width that SKY130 prefers, a guideline
(proposals/done/signoff.md, decision 16; README.md, "Resistor current"). These
two are the qualified variants. `voltage_divider_layout_test` checks at both
sizes that every unit is drawn once, that every pin is on M3 where the diagram
exports it, that a diagram parent, `voltage_divider_parent.stk`, drawn over the
built cells reaches every pin and finishes, and that another chain is refused by
name. `voltage_divider_procedural` and its variant
`voltage_divider_units2_2_procedural` run the whole suite on the procedural
layout at both sizes, and `voltage_divider_procedural_layout_test` checks where
it puts its pins, that the same parent drawn over the script's cells reaches
every pin and finishes, and that a leg without units is refused by name.

The other points below are sweep points, which no target declares and
`bazel test //...` doesn't check. The pictures draw the targets' chains only, so
the sweep varies the units' length. Rerun it after a change that could affect
them; from the repository root, using the pinned Bazel version via bazelisk:

```sh
for pdk in gf180mcuD sky130A; do
  timeout -k 60 -s INT 1800 bazel run //blocks/voltage_divider:voltage_divider_sweep -- \
    blocks/voltage_divider/qualification/$pdk.txtpb \
    --out scratch/divider_qualification/$pdk
done
```

The pictures' sweeps were refreshed on 2026-11-05, after `vss`'s single cuts
were stated by their vias, and the authored construction's on 2026-11-20, on its
row of resistors, both with `--jobs=2 --workers=4`. Each directory contains
`report.txtpb` (`ledare.SweepReport`), each variant's complete parameters, GDS,
extracted SPICE and verification logs. The sweeps run the complete spec (ratio
and current over corners and temperatures, the ratio's spread over Monte Carlo
samples, total resistance and area) before and after extraction, with DRC, LVS
and the electromigration check.

The authored construction's figures beside the pictures', in "Nominal
measurements" below and the README's "Layout", which its procedural layout's
cells keep, come from the same sweeps of `<pdk>_procedural.txtpb`, the two
qualified variants on each PDK, using `voltage_divider_procedural`'s sweep
target:

```sh
for pdk in gf180mcuD sky130A; do
  timeout -k 60 -s INT 1800 bazel run //blocks/voltage_divider:voltage_divider_procedural_sweep -- \
    blocks/voltage_divider/qualification/${pdk}_procedural.txtpb \
    --out scratch/divider_qualification/${pdk}_procedural
done
```

The 2026-11-02 refresh ran all five spec tests, including the 64-sample spread,
and the physical checks on both constructions and both PDKs. It also regenerated
the spec and sign-off tables, then in the source tree, and read the shape counts
from the committed goldens. Render each sweep point's datasheet with the tool in
writing_a_block.md, "Qualification tables", for example:

```sh
timeout -k 60 -s INT 1800 bazel run //ledare/spec:datasheet -- \
  --sweep-variant base --output scratch/divider_qualification/base.md \
  scratch/divider_qualification/{gf180mcuD,sky130A}/report.txtpb
```

Use `units2_2` for the other chain, and the `_procedural` reports for the
authored construction. To refresh area alone after a change that can move no
other measurement, append `--tests=test_area` to the sweep command.

## Construction and interface

The unit resistors, their order, their alternate turning and the substrate tap
are a row of resistors of `Layout.place_rows`. Each pair of neighbouring units
meets at the end they share, where, on SKY130, one `m1` run joins their
terminals, and on GF180, `m2` from two landings on each, whose current an `m1`
run, or one cut, would carry over GF180's electromigration limits at 125 °C
(README.md, "Electromigration"). The last unit is upright, so that its ground
end is at the bottom, above the tap's rail; for an even number of units this
turns the first unit over, putting the input at the bottom. Nothing crosses
anything else: the picture's lines order its runs, and `draw` completes no
order.

The ports' pins are on M3 at the cell's edges, where a parent reaches them from
outside the cell, which fills its layers on SKY130. `vin`'s and `vss`'s are
straps from the bottom edge to the top, beside the row, outside its brackets, so
that they stand over no unit: `vin`'s left of it, joined to the first unit's
free terminal, and `vss`'s right of it, joined to the last unit's end (on SKY130
by `m1` runs, on GF180 by `m3` from the heads' landings), the rail fed on `m2`
from a via at its end. `out`'s is a column from a via on the run where the legs
meet to the nearer edge: the top when the bottom leg has an odd number of units,
and the bottom, across the rail, when it has an even number (2 + 1: the top; 2 +
2: the bottom). The schematic declares no edge for them. The authored
construction, and the procedural layout until P9b-D, drew the same schematic
with its pins in the row, on SKY130 on M1 and on GF180 on M2 but for `vin`'s M1
head, which no parent could reach; the procedural layout now draws the diagram's
pins. No block places the divider yet. A parent's wiring to `vin` and `vss` is
in series with the chain, as the vias between the chain and the straps are
inside the cell. See `decisions/blocks.md`, "The divider's pins are m3, at the
cell's edges, ...".

## Sweep points and boundary probes

These are discrete tested points, not a claim about every combination. Base is
two top units, one bottom unit, 6 um long on GF180 and 19 um on SKY130, and 2 +
2's units are 14 um long on SKY130, as its target's; each row changes only the
named fields. Every point passes DRC and LVS on both PDKs. Measured on
2026-11-05 on both PDKs with the repository's pinned PDKs, extractor and
simulator: the worst post-layout ratio error relative to the target, over
corners and temperatures (the limit is 0.1 %), the 95 % upper bound of the
ratio's 3-sigma spread from 64 Monte Carlo samples (the limit is 5.21 % on GF180
and 4.78 % on SKY130), area, worst current from `vin`, and worst wire or cut
against its electromigration limit at the use's conditions (over 1 fails).
GF180's spread rests on Ledare's estimate of its resistors' mismatch (README.md,
"Matching"). SKY130's strips stand 0.48 um apart (licon.2c, npc.5 and poly.9);
its shared area limit is the 93 um² that the user set on 2026-11-02:

| Variant | Ratio error GF180 / SKY130 | Spread GF180 / SKY130 | Area GF180 / SKY130 (um²) | Current GF180 / SKY130 (uA) | Electromigration GF180 / SKY130 |
| -- | -: | -: | -: | -: | -: |
| Base (2 + 1) | +0.0140 / +0.0077 % | 4.17 / 3.39 % | 49.5 / 92.7 | 187 / 28.5 | 0.92 / 0.12 |
| 2 + 2 | +0.0005 / +0.0005 % | 2.92 / 2.37 % | 62.0 / 90.1 | 140 / 28.6 | 0.69 / 0.12 |
| 2 um units | +0.0405 / +0.0567 % | **6.83** / **9.43** % | 27.4 / 27.4 | **540** / **210** | **2.62** / 0.97 |
| 20 um units | +0.0043 / +0.0073 % | 2.33 / 3.31 % | **127** / **96.5** | 57.0 / 27.1 | 0.28 / 0.12 |

Bold values fail the spec, or the electromigration limits. Base and 2 + 2 are
the qualified variants, declared targets that `bazel test //...` runs through
the whole suite, and pass it. The other points are boundary probes, whose other
limits are unchanged: 2 um units draw more than the current budget of 280 uA on
GF180 and 124.5 uA on SKY130, before layout as after, and on GF180 their 540 uA
puts the heads' contacts at 2.62 of their limit, which no width reaches, the
`m2` and `m3` at 2.38 and the landings' cuts at 2.06; on SKY130 the vias between
the chain and the `vin` and `vss` straps are a larger part of units of about 2.2
kOhm, which on GF180, two stacks in parallel at each end, they no longer are
(+0.153 % with one stack, before step 7 of
`proposals/done/electromigration.md`): their ratio after layout, +0.0567 % with
`vss`'s vias two cuts but `via.S.chain+4`, was +0.1489 % with each of `vss`'s
vias one cut (`vss` stated whole), past its 0.1 % limit at all 15 conditions, as
a sweep of the point so stated gave again on 2026-11-05; and on both their ratio
spreads past its limit, as a unit's mismatch goes as one over the square root of
its area. 20 um units exceed the area limit on both PDKs, 67 um² on GF180 and 93
um² on SKY130, which bounds SKY130's units at 19 um.

### The authored construction, when it was the layout

The sweep of 2026-10-24, of the authored construction, which draws a chain of
any length, at the points above and at four other chains, which no picture
draws:

| Variant | Ratio error GF180 / SKY130 | Area GF180 / SKY130 (um²) | Current GF180 / SKY130 (uA) |
| -- | -: | -: | -: |
| Base (2 + 1, 5 um) | 0.0041 / 0.0011 % | 38.6 / 26.8 | 224 / 99.3 |
| 1 + 1 | 0.0050 / 0.0018 % | 27.6 / 21.1 | **336** / **150** |
| 1 + 2 | 0.0030 / 0.0012 % | 38.6 / 26.8 | 224 / 99.3 |
| 2 + 2 | 0.0025 / 0.0009 % | 49.5 / 32.4 | 168 / 74.3 |
| 3 + 1 | 0.0036 / 0.0007 % | 49.5 / 32.4 | 168 / 74.3 |
| 4 + 3 | 0.0015 / 0.0005 % | **82.5** / 49.5 | 96.0 / 42.3 |
| 2 um units | 0.0098 / 0.0023 % | 23.8 / 18.8 | **542** / **211** |
| 20 um units | 0.0010 / 0.0003 % | **112** / 66.4 | 57.0 / 27.1 |

Of those, 1 + 2 and 3 + 1 passed the whole spec on both PDKs, and 4 + 3 and 20
um units on SKY130; 1 + 1 drew more than the current budget, and 4 + 3 exceeded
GF180's area limit.

## Nominal measurements

At the parameter files' sizes, the pictures' from the 2026-11-05 sweeps, with
the authored construction's, on its row of resistors, from the 2026-11-20 sweeps
beside them, GF180's units 6 um and SKY130's 19 um:

| Metric | GF180 | SKY130 |
| -- | -: | -: |
| Width × height (um), picture / authored | 5.53 × 8.95 / 4.92 × 8.84 | 3.84 / 3.18 × 24.135 |
| Area (um²), picture / authored | 49.5 / 43.5 | 92.7 / 76.7 |
| Worst post-layout ratio error, picture / authored | +0.0140 / +0.0128 % | +0.0077 / −0.0009 % |
| Post-layout total resistance vs schematic, picture / authored | +0.100 / +0.062 % | +0.078 / +0.045 % |
| Worst current from `vin`, before / after layout (uA) | 187.4 / 187.2 | 28.5 / 28.5 |

The cell's wiring is the short joints between the units, M1 on SKY130 and M2
from two landings on each head on GF180, and the vias and straps of the `vin`
and `vss` pins, which stand in series with the chain. A parent's wiring to them
is outside the cell, in series with the chain too, and these figures don't
include it; the output is unloaded in the bench, so the exported output column
carries no DC current.

Render the layout through the normal block targets:

```sh
timeout -k 60 -s INT 180 bazel build \
  //blocks/voltage_divider:voltage_divider_gf180mcuD_render \
  //blocks/voltage_divider:voltage_divider_sky130A_render
```

The PNGs are in `bazel-bin/blocks/voltage_divider/`.

## What the strip spacing changed

For comparison, the ratio, current and resistance tests were rerun with main's
(`29c9802b`) 0.21 um descriptor and lowering on 2026-11-02. The base's GDS was
byte for byte the pre-change GDS. Its ratio error was already +0.0202268 %,
against +0.0201582 % at 0.48 um, so the earlier +0.0122 % in this record was
stale on main. The authored base moved from −0.0002984 % to −0.0006739 %, and
the even picture from +0.0003727 % to +0.0005128 %. The picture's nominal total
resistance over the schematic's moved from +0.083496 % to +0.084071 % at 2 + 1
and from +0.099075 % to +0.100028 % at 2 + 2. Electromigration's worst ratios
did not change at the precision shown above.

The 2 um boundary point already failed the ratio at all 15 conditions on main,
at +0.149445 %, against +0.148932 % at 0.48 um; the older +0.1001 % at five
conditions was of an earlier layout. Its current and spread still fail, and 20
um units still exceed the area limit. Neither is a qualified variant. A separate
area probe of four 19 um units gives 4.67 × 24.29 um, 113.4343 um², over 93 um²;
four 14 um units' 56 um of resistor body keeps nearly the same current as three
19 um units' 57 um, within both budgets.
