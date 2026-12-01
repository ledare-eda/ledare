<!--
SPDX-FileCopyrightText: Lumiary AB
SPDX-License-Identifier: Apache-2.0
-->

# Qualification

The default is the stick diagram `mirror_bank.stk`, which the framework draws on
native rows in the block's build actions. Schematic parameters, electrical
limits and parasitic tolerances are those of the spec.

## Reproduce

`bazel test //...` checks the parameter files' bank, not the sweep points below,
which the bank's 100-sample Monte Carlo makes costly to declare as variants.
Rerun the sweeps after a change that could affect them; from the repository
root, using the pinned Bazel version via bazelisk:

```sh
for pdk in gf180mcuD sky130A; do
  timeout -k 60 -s INT 2400 bazelisk run //blocks/mirror_bank:mirror_bank_sweep -- \
    blocks/mirror_bank/qualification/$pdk.txtpb \
    --out scratch/bank_qualification/$pdk
done
```

Append `--tests=test_ratios,test_output_range` to run only the two tests that
state the supply, as the SKY130 points' last run did at the cap (below).

Each directory contains `report.txtpb` (`ledare.SweepReport`), each variant's
complete parameters, GDS, extracted SPICE, and DRC and LVS outputs. The sweeps
run the complete spec before and after layout: all PVT ratio and output-range
conditions, 100-sample Monte Carlo at each of five matching conditions, all
signed gradient cases, area, coupling and both nominal output step directions.
They also check the matched groups' geometric and parasitic requirements. A
completed sweep is not a claim that every variant passed: inspect its symmetry
and matching reports as well as its expectations.

`bazel test //...` checks the nominal block through the standard block tests on
both PDKs: DRC, LVS, matching, parasitics, the schematic and post-layout spec,
and the geometry golden. `mirror_bank_layout_test` checks that the layout's
cells have every finger, the rows' dummies and a pin of each port, and that the
diagram refuses other reference finger counts;
`framework_tests/mirror_bank_stick_test` checks its shield in the diagram and in
the drawn cell, the refusal of a symmetry over part of the array, the derived
gaps' symmetry, and that a swap of the output columns and renamed labels draw,
and `framework_tests/stick_diagrams_test` pins the points that its symmetry
statements leave without an image.

## Construction and support boundary

Six native rows of the common-centroid array, each with a native dummy finger at
each end, stand between four `vss` tap rows. No gap is stated: the lowering
widens each to the room that the routing needs. The block README's
[layout description](../README.md#the-layout-drawn) gives the current nominal
gaps; each size derives its own, with the array's full `mirror_y` keeping the
rows' centroids together.

The diagram is written for four reference fingers
(`require(p().unit.fingers * p().unit.multiplier * p().reference_units == 4)`),
one a place, so that each unit output has one source/drain contact in each
middle row, which the crossing joins. Other counts fail its front end before any
row is declared, at the `require`'s place, which Ledare's size variants of the
bank record (`//framework_tests/private:mirror_bank_size_variants_golden`),
where twice the unit's length draws, on both PDKs. Other widths and lengths draw
too, as the sweep points below do.

`outa` and `outb` export their `m4` crossing tracks, across the middle of the
cell; `ibias`, `vss`, `outc` and `outd` export lengths of their `m3` columns,
right of the array. A parent joins them on those layers and within those
windows.

The nominal layout now separates the output crossing from the bias feeds on
`m4`, as [the block README](../README.md#the-shield) describes, and is drawn
from the stick diagram, whose cell is smaller than the routing picture's was.
Historical sweep results below used the picture's earlier `m2` crossing and tool
pins; they do not qualify these sweep points with the updated layout, Magic and
PDKs. The standard block suite qualifies the parameter-file sizes. The framework
checks drawing at 3.6 µm width and twice the length, without qualifying their
electrical performance.

## Matching and capacitance

The unit outputs' crossing is balanced by its symmetry statements (`mirror_x`
and `half_turn`) and the middle rows' mirrored collectors: the symmetry test
finds no resistance or capacitance of `outa` that differs from `outb`'s, at 0.01
fF plus 1 % and 1 ohm plus 2 %, at the base and, in the last sweep, at every
sweep point on both PDKs. The unit outputs meet every precise geometric
requirement. The whole ratioed bank falls short of three geometric rules,
unequal diffusion lengths, unequal second moments and unequal gate-metal
coverage, and of equal per-finger coupling, as `known_violations` lists
([README](../README.md#matching)).

Nominal wiring capacitances, from the LVS-verified extractions of the layout
drawn from the stick diagram, on 2026-11-19 with the repository's pinned tools:

| Wiring | GF180 | SKY130 |
| -- | -: | -: |
| C(ibias, outa / outb), fF | 1.253 / 1.239 | 1.793 / 1.786 |
| C(vss, outa / outb), fF | 1.585 / 1.577 | 1.038 / 1.038 |
| C(outa, outb), fF | 2.335 | 3.942 |
| Sum C(outputs, ibias), fF | 7.921 | 8.826 |
| C(ibias, vss), fF | 120.112 | 133.567 |
| C(outc, vss), fF | 10.939 | 11.003 |
| C(outd, vss), fF | 10.946 | 10.879 |

These sum the extracted SPICE `C` elements between two nets, grouping resistive
subnodes such as `outb.n2` back into `outb`, and exclude intrinsic MOS
capacitance.

## Sweep points

The sweep files hold five discrete points on each PDK, which the sweep checks
through DRC, LVS, extraction and the whole spec, on demand. Base is the
parameter files' bank, a 4 × 8 µm unit in two fingers and two reference units;
each other point changes only the named field. Only the base is checked by
`bazel test //...`, so the others are sweep points, not qualified variants, and
their results below are those of the last run, on 2026-10-26, with the gaps
`auto` and the array's symmetry top to bottom stated (the base's from its own
tests; on GF180, the other points' are before step 8c's metal around the matched
contacts and commit 5e67809eb's around their first via1s, until the sweep runs
again). On SKY130 the two tests that state the supply, the ratios and the output
range, which `pvt` takes to 1.1 of it, ran again at every point on 2026-10-30,
at 1.95 V, 1.083 of it, where the spec now caps that supply, the highest at
which SKY130's models are valid (proposals/done/signoff.md, decision 3); the
bank's other tests are at the nominal supply or none, so their results are those
of 2026-10-26. Each derives gaps that read the same from the top as from the
bottom: without that statement, the 3.6 µm units on GF180 derived the middle
pair 35 nm off the array's middle, and common centroid failed.

All five GF180 points pass every expectation before and after layout. On SKY130,
base, both widths and the 8.8 µm length pass every expectation, at the cap too.
The 7.2 µm length is a boundary twice over. On 2026-10-26, when the spec held
the estimate to 3 %, its schematic's `outa` spread exceeded that at three
matching conditions, up to 3.16 %, though its post-layout spreads passed (`outb`
2.90 %, the nearest its limit of any point after layout). And at the cap, after
layout, `outc`'s output resistance falls short at fs and -40 °C, where it sinks
2.5 % more than its nominal current from 1.552 V, below 0.8 of the supply, 1.56
V. The cap doesn't cause it: at 1.98 V all four outputs fell short after layout
at ff and fs, -40 °C, from 1.552 to 1.5838 V against at least 1.584 V, on main
just before the cap (c7b1782e) and on main of 2026-10-28 (96b48d29, before
commit 4420cf9f5 changed the solver's tolerances), though the run of 2026-10-26
passed them. No limit or sample population changes to accept the point.

| Point | GF180 area (µm²) | SKY130 area (µm²) | Last sweep |
| -- | -: | -: | -- |
| Base | 1691.91 | 1500.29 | Passes on both PDKs |
| Unit width 3.6 µm | 1522.14 | 1348.79 | Passes on both PDKs |
| Unit width 4.4 µm | 1619.26 | 1517.13 | Passes on both PDKs |
| Unit length 7.2 µm | 1416.21 | 1363.40 | Passes on GF180; on SKY130 its schematic Monte Carlo and, after layout, `outc`'s highest output fail |
| Unit length 8.8 µm | 1692.82 | 1637.19 | Passes on both PDKs |

With the gaps stated before, the areas were 2094.75, 2032.16, 2181.07, 1908.38
and 2281.12 µm² on GF180 and 1757.01, 1672.84, 1841.18, 1596.69 and 1917.33 µm²
on SKY130.

Every point passed DRC and LVS, and met the wiring-drop requirement, with the
three geometric and one coupling shortfall above. The Monte Carlo spreads use
the spec's populations and seeds; extraction gives every finger a device of its
own, and the standard deviation from 100 samples is known to about 7 %, so
differences between estimates don't by themselves show a change in mismatch.
Area limits remain 2709 µm² (GF180) and 2240 µm² (SKY130).

## Layout review

Render the default with the block's manual targets:

```sh
timeout -k 60 -s INT 180 bazelisk build \
  //blocks/mirror_bank:mirror_bank_gf180mcuD_render \
  //blocks/mirror_bank:mirror_bank_sky130A_render
```

The PNGs are in `bazel-bin/blocks/mirror_bank/`. To inspect a resized layout,
render its sweep GDS:

```sh
timeout -k 60 -s INT 180 bazelisk run //ledare/view/layout:render -- \
  --gds="$PWD/scratch/bank_qualification/sky130A/width3p6/layout.gds" \
  --pdk=sky130A --out="$PWD/scratch/bank_sky130A_width3p6.png"
```
