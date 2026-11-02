# Qualification

The layout, `voltage_divider_layout`, places the unit resistors in one row of
resistors and routes them from a routing picture of their chain on each
PDK, every port's pin on M3, which a parent's `connect` joins
([README](../README.md#layout)). The authored construction, in
`voltage_divider_authored_layout.py`, was the layout until then and stays
beside it as Ledare's example of authored routing on passive terminals,
which the layout draws where the parameters choose it (`routing:
AUTHORED`); its results when it was the layout are below. Schematic parameters and spec limits are
the block's. The spec's current results at the parameter files' sizes,
on both PDKs before and after layout, are its generated [qualification
table](../qualification.md).

## Reproduce

`bazel test //...` runs the whole suite, the spec before and after layout,
DRC, LVS, the matching, symmetry and electromigration tests and the golden,
at two sizes on each PDK: the parameter files' (two top units and one bottom
unit, 6 um long on GF180 and 19 um on SKY130), which the pictures
`UNITS2_1_GF180MCUD` and `UNITS2_1_SKY130A` draw, and
`voltage_divider_units2_2`'s, an even chain of 2 + 2 units, which turns the
first unit over, 14 um long on SKY130, and which `UNITS2_2_*` draw (see
below). SKY130's units are long enough that each carries at most the
100 uA per um of its width that SKY130 prefers, a guideline
(proposals/done/signoff.md, decision 16; README.md, "Resistor current").
These two are the qualified variants.
`voltage_divider_layout_test` checks at both sizes that every unit is drawn
once, that every pin is on M3 where the pictures export it, that a parent's
`connect` joins each, and that another chain is refused by name. The
variants `voltage_divider_authored` and `voltage_divider_units2_2_authored`
run the whole suite on the authored construction at both sizes, and
`voltage_divider_authored_layout_test` checks where it puts its pins, which
of them a parent's `connect` joins, and that a leg without units is
refused by name.

The other points below are sweep points, which no target declares and
`bazel test //...` doesn't check. The pictures draw the targets' chains only,
so the sweep varies the units' length. Rerun it after a change that could
affect them; from the repository root, using the pinned Bazel version via
bazelisk:

```sh
for pdk in gf180mcuD sky130A; do
  timeout 1800s bazelisk run //ic/blocks/voltage_divider:voltage_divider_sweep -- \
    ic/blocks/voltage_divider/qualification/$pdk.txtpb \
    --out scratch/divider_qualification/$pdk
done
```

It takes about 10 s on GF180 and 45 s on SKY130 (on 2026-11-01, with the
spread's test). Each directory contains `report.txtpb`
(`ledare.SweepReport`), each variant's complete parameters, GDS, extracted
SPICE and verification logs. The sweeps run the complete spec (ratio and
current over corners and temperatures, the ratio's spread over Monte Carlo
samples, total resistance and area) before and after extraction, with DRC,
LVS and the electromigration check.

The authored construction's SKY130 figures beside the pictures', in
"Nominal measurements" below and the README's "Layout", come from the
same sweep of `sky130A_authored.txtpb`, the two qualified variants,
given its layout, which draws every variant of a run:

```sh
timeout 1800s bazelisk run //ic/blocks/voltage_divider:voltage_divider_sweep -- \
  ic/blocks/voltage_divider/qualification/sky130A_authored.txtpb \
  --layout=ic.blocks.voltage_divider.voltage_divider_authored_layout:voltage_divider_authored_layout \
  --out scratch/divider_qualification/sky130A_authored
```

(The authored construction was then a layout generator of its own; since
!316 its variants' parameters choose it, `routing: AUTHORED`, which a
sweep's variants set.)

## Construction and interface

The unit resistors, their order, their alternate turning and the substrate tap
are a row of resistors of `Layout.place_rows`. Each pair of neighbouring units
meets at the end they share, where, on SKY130, one `m1` run joins their
terminals, and on GF180, `m2` from two landings on each, whose current an
`m1` run, or one cut, would carry over GF180's electromigration limits at
125 °C (README.md, "Electromigration"). The last
unit is upright, so that its ground end is at the bottom, above the tap's
rail; for an even number of units this turns the first unit over, putting the
input at the bottom. Nothing crosses anything else: the picture's lines
order its runs, and `draw` completes no order.

The ports' pins are on M3, so that a parent's `connect` can land its via
stack on each, whose pad on the pin's layer must fit within the pin's height
(0.38 um on GF180, 0.32 um on SKY130). `vin`'s and `vss`'s are straps from
the bottom edge to the top, beside the row, outside its brackets, so that
they stand over no unit: `vin`'s left of it, joined to the
first unit's free terminal, and `vss`'s right of it, joined to the last
unit's end (on SKY130 by `m1` runs, on GF180 by `m3` from the heads'
landings), the rail fed on `m2` from a via at its end. `out`'s is a
column from a via on the run where the legs meet to the nearer edge: the top
when the bottom leg has an odd number of units, and the bottom, across the
rail, when it has an even number (2 + 1: the top; 2 + 2: the bottom). The
schematic declares no edge for them, as the authored construction draws the
same schematic with its pins in the row, on SKY130 on M1 and on GF180 on
M2 but for `vin`'s M1 head, of which `connect` joins all but SKY130's
`out`, an M1 wire of the least width. No block places the
divider yet. A parent's wiring to `vin` and `vss` is in series with the
chain, as the vias between the chain and the straps are inside the cell.
See `decisions/blocks.md`, "The divider's pins are m3, which a parent's
connect can join".

## Sweep points and boundary probes

These are discrete tested points, not a claim about every combination. Base is
two top units, one bottom unit, 6 um long on GF180 and 19 um on SKY130, and
2 + 2's units are 14 um long on SKY130, as its target's; each row changes
only the named fields. Every point passes DRC and LVS on both PDKs.
Measured on 2026-10-29 on GF180 and 2026-10-30 on SKY130 with the
repository's pinned PDKs, extractor and simulator: the worst post-layout
ratio error relative to the target, over corners and temperatures (the
limit is 0.1 %), the area, the worst current from `vin` after layout,
and the worst wire or cut of the layout against its electromigration
limit, at the use's temperature and supplies with every MOSFET and
passive corner (over 1 fails). The base's and 2 + 2's GF180 ratio errors
are their own targets' of 2026-10-31, after step 8c's metal around the
matched contacts (proposals/done/signoff.md), which moved them by
0.0001 %, and after !317's metal around the first vias on their heads,
which moved the base's by 0.0001 % more; the other points' GF180 figures
are the sweep's, before both, until the sweep runs again. 2 + 2's SKY130
ratio error is its target's of 2026-11-02, since `out`'s vias hold two
cuts, which moved it by 0.0001 %. The spread is of 2026-11-01, a sweep of
the test that measures it alone (`--tests=test_ratio_spread`), which came
after the sweep's figures and the GF180 targets': the 95 % upper
bound of the ratio's 3-sigma spread from the units' mismatch after
layout, of 64 Monte Carlo samples (the limit is 5.21 % on GF180 and
4.78 % on SKY130; on GF180 the samples vary the units by Ledare's
estimate of their mismatch, as GF's models draw none, README.md,
"Matching"):

| Variant | Ratio error GF180 / SKY130 | Spread GF180 / SKY130 | Area GF180 / SKY130 (um²) | Current GF180 / SKY130 (uA) | Electromigration GF180 / SKY130 |
|---|---:|---:|---:|---:|---:|
| Base (2 + 1) | +0.0124 / +0.0122 % | 4.17 / 3.39 % | 48.9 / 79.6 | 187 / 28.5 | 0.92 / 0.12 |
| 2 + 2 | +0.0007 / +0.0004 % | 2.92 / 2.37 % | 61.3 / 73.9 | 140 / 28.6 | 0.69 / 0.12 |
| 2 um units | +0.0379 / **+0.1001** % | **6.83** / **9.42** % | 26.8 / 23.5 | **540** / **210** | **2.62** / 0.94 |
| 20 um units | +0.0030 / +0.0115 % | 2.33 / 3.31 % | **126** / **82.9** | 57.0 / 27.1 | 0.28 / 0.11 |

Bold values fail the unchanged spec, or the electromigration limits. Base and
2 + 2 are the qualified variants, declared targets that `bazel test //...`
runs through the whole suite, and pass it. The other points are boundary
probes, and no limit is relaxed: 2 um units draw more than the current budget
of 280 uA on GF180 and 124.5 uA on SKY130, before layout as after, and on
GF180 their 540 uA puts the heads' contacts at 2.62 of their limit, which
no width reaches, the `m2` and `m3` at 2.38 and the landings' cuts at 2.06;
on SKY130
their ratio after layout is past its 0.1 % limit, at 5 conditions, as the
vias between the chain and the `vin` and `vss` straps are a larger part of
units of about 2.2 kOhm, which on GF180, two stacks in parallel at each end,
they no longer are (+0.153 % with one stack, before step 7 of
`proposals/done/electromigration.md`); and on both their ratio spreads
past its limit, as a unit's mismatch goes as one over the square root of
its area. 20 um units exceed the area limit on both PDKs, 67 um² on
GF180 and 80 um² on SKY130, which bounds SKY130's units at 19 um.

### The authored construction, when it was the layout

The sweep of 2026-10-24, of the authored construction, which draws a chain of
any length, at the points above and at four other chains, which no picture
draws:

| Variant | Ratio error GF180 / SKY130 | Area GF180 / SKY130 (um²) | Current GF180 / SKY130 (uA) |
|---|---:|---:|---:|
| Base (2 + 1, 5 um) | 0.0041 / 0.0011 % | 38.6 / 26.8 | 224 / 99.3 |
| 1 + 1 | 0.0050 / 0.0018 % | 27.6 / 21.1 | **336** / **150** |
| 1 + 2 | 0.0030 / 0.0012 % | 38.6 / 26.8 | 224 / 99.3 |
| 2 + 2 | 0.0025 / 0.0009 % | 49.5 / 32.4 | 168 / 74.3 |
| 3 + 1 | 0.0036 / 0.0007 % | 49.5 / 32.4 | 168 / 74.3 |
| 4 + 3 | 0.0015 / 0.0005 % | **82.5** / 49.5 | 96.0 / 42.3 |
| 2 um units | 0.0098 / 0.0023 % | 23.8 / 18.8 | **542** / **211** |
| 20 um units | 0.0010 / 0.0003 % | **112** / 66.4 | 57.0 / 27.1 |

Of those, 1 + 2 and 3 + 1 passed the whole spec on both PDKs, and 4 + 3 and
20 um units on SKY130; 1 + 1 drew more than the current budget, and 4 + 3
exceeded GF180's area limit.

## Nominal measurements

At the parameter files' sizes, from the same sweep, with the authored
construction's beside them, of 2026-10-29 on GF180 (6 um units) and
2026-10-30 on SKY130 (19 um units; the authored construction's by
`sky130A_authored.txtpb`, "Reproduce" above), but the picture's GF180
ratio error, its target's of 2026-10-31, after step 8c's metal around the
matched contacts and !317's around the first vias; the authored
construction's GF180 figures are before both:

| Metric | GF180 | SKY130 |
|---|---:|---:|
| Width × height (um), picture / authored | 5.53 / 4.92 × 8.84 | 3.30 / 2.64 × 24.135 |
| Area (um²), picture / authored | 48.9 / 43.5 | 79.6 / 63.7 |
| Worst post-layout ratio error, picture / authored | +0.0124 / +0.0034 % | +0.0122 / +0.0003 % |
| Post-layout total resistance vs schematic, picture / authored | +0.099 / +0.007 % | +0.091 / +0.065 % |
| Worst current from `vin`, before / after layout (uA) | 187.4 / 187.2 | 28.5 / 28.5 |

The cell's wiring is the short joints between the units, M1 on SKY130 and M2
from two landings on each head on GF180, and the vias and straps of the
`vin` and `vss` pins, which stand in series with the chain. A
parent's wiring to them is outside the cell, in series with the chain too,
and these figures don't include it; the output is unloaded in the bench, so
wiring on `out` doesn't move the ratio.

Render the layout through the normal block targets:

```sh
timeout 180s bazelisk build \
  //ic/blocks/voltage_divider:voltage_divider_gf180mcuD_render \
  //ic/blocks/voltage_divider:voltage_divider_sky130A_render
```

The PNGs are in `bazel-bin/ic/blocks/voltage_divider/`.
