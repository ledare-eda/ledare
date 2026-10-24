# Qualification

The default is the routing picture in `mirror_bank_layout.py` on native rows
(`Layout.place_rows`). Schematic parameters, electrical limits and parasitic
tolerances are those of the spec.

## Reproduce

`bazel test //...` checks the parameter files' bank, not the sweep points
below, which the bank's 100-sample Monte Carlo makes costly to declare as
variants. Rerun the sweeps after a change that could affect them; from the
repository root, using the pinned Bazel version via bazelisk:

```sh
for pdk in gf180mcuD sky130A; do
  timeout 2400s bazelisk run //ic/blocks/mirror_bank:mirror_bank_sweep -- \
    ic/blocks/mirror_bank/qualification/$pdk.textproto \
    --out scratch/bank_qualification/$pdk
done
```

Each directory contains `report.textproto` (`ledare.SweepReport`), each
variant's complete parameters, GDS, extracted SPICE, and DRC and LVS outputs.
The sweeps run the complete spec before and after layout: all PVT ratio and
output-range conditions, 100-sample Monte Carlo at each of five matching
conditions, all signed gradient cases, area, coupling and both nominal output
step directions. They also check the matched groups' geometric and parasitic
requirements. A completed sweep is not a claim that every variant passed:
inspect its symmetry and matching reports as well as its expectations.

`bazel test //...` checks the nominal block through the standard block
tests on both PDKs: DRC, LVS, matching, parasitics, the schematic and
post-layout spec, and the geometry golden. `mirror_bank_layout_test` checks
that the picture draws every finger and a pin of each port, and the refusal of
other reference finger counts; `ic/framework_tests/mirror_bank_picture_test`
checks its shield in the picture and in the drawn cell, its crossing's
symmetry, and every edit that the edit tools accept.

## Construction and support boundary

Six native rows of the common-centroid array, each with a native dummy finger
at each end, stand between four `vss` tap rows. The stated gaps are 840 nm
between a row and its tap row and 2060 nm between the rows of a pair on
GF180, and 600 and 1520 nm on SKY130; width and length changes keep them.

The picture is drawn for four reference fingers (`unit.fingers *
unit.multiplier * reference_units == 4`), one a place, so that each unit
output has one source/drain contact in each middle row, which the crossing
joins. Other counts raise a named `LayoutError` before placement, which
Ledare's size variants of the bank record
(`//ic/framework_tests:mirror_bank_size_variants_golden`), where twice the
unit's length draws, on both PDKs. Other widths and lengths draw too, as
the sweep points below do.

`outa` and `outb` export their `m2` crossing tracks, across the middle of the
cell; `ibias`, `vss`, `outc` and `outd` export lengths of their `m3` columns,
right of the array. A parent joins them on those layers and within those
windows.

## Matching and capacitance

The unit outputs' crossing is balanced by its symmetries (`SYMMETRY`) and the
middle rows' mirrored collectors: the symmetry test finds no resistance or
capacitance of `outa` that differs from `outb`'s, at 0.01 fF plus 1 % and
1 ohm plus 2 %, at the base and, in the last sweep, at every sweep point on
both PDKs. The unit outputs meet every
precise geometric requirement. The whole ratioed bank falls short of three
geometric rules, unequal diffusion lengths, unequal second moments and
unequal gate-metal coverage, and of equal per-finger coupling, as
`known_mismatches` lists ([README](../README.md#matching)).

Nominal wiring capacitances, from the LVS-verified extractions, measured on
2026-10-24 with the repository's pinned tools:

| Wiring | GF180 | SKY130 |
|---|---:|---:|
| C(ibias, outa / outb), fF | 1.067 / 1.057 | 1.647 / 1.634 |
| C(vss, outa / outb), fF | 1.008 / 1.021 | 1.906 / 1.920 |
| C(outa, outb), fF | 1.623 | 1.549 |
| Sum C(outputs, ibias), fF | 5.467 | 8.760 |
| C(ibias, vss), fF | 91.566 | 109.180 |
| C(outc, vss), fF | 7.600 | 8.255 |
| C(outd, vss), fF | 8.211 | 9.262 |

These sum the extracted SPICE `C` elements between two nets, grouping
resistive subnodes such as `outb.n2` back into `outb`, and exclude intrinsic
MOS capacitance.

## Sweep points

The sweep files hold five discrete points on each PDK, which the sweep checks
through DRC, LVS, extraction and the whole spec, on demand. Base is the
parameter files' bank, a 4 × 8 µm unit in two fingers and two reference
units; each other point changes only the named field. Only the base is
checked by `bazel test //...`, so the others are sweep points, not qualified
variants, and their results below are those of the last run, on 2026-10-24.

All five GF180 points passed every expectation before and after layout. On
SKY130, base, both widths and the 8.8 µm length passed every expectation. The
7.2 µm length is a boundary: its schematic's `outa` spread exceeds 3 % at
three matching conditions, up to 3.16 %. Its post-layout expectations pass
(`outa` 2.97 %), but that doesn't make a point whose schematic fails pass,
and no limit or sample population changes to accept it.

| Point | GF180 area (µm²) | SKY130 area (µm²) | Last sweep |
|---|---:|---:|---|
| Base | 2094.75 | 1757.01 | Passes on both PDKs |
| Unit width 3.6 µm | 2032.16 | 1672.84 | Passes on both PDKs |
| Unit width 4.4 µm | 2181.07 | 1841.18 | Passes on both PDKs |
| Unit length 7.2 µm | 1908.38 | 1596.69 | Passes on GF180; SKY130's schematic Monte Carlo fails |
| Unit length 8.8 µm | 2281.12 | 1917.33 | Passes on both PDKs |

Every point passed DRC and LVS, and met the wiring-drop requirement, with the
three geometric and one coupling shortfall above. The Monte Carlo spreads use
the spec's populations and seeds; extraction gives every finger a device of
its own, and the standard deviation from 100 samples is known to about 7 %,
so differences between estimates don't by themselves show a change in
mismatch. Area limits remain 2709 µm² (GF180) and 2240 µm² (SKY130).

## Layout review

Render the default with the block's manual targets:

```sh
timeout 180s bazelisk build \
  //ic/blocks/mirror_bank:mirror_bank_gf180mcuD_render \
  //ic/blocks/mirror_bank:mirror_bank_sky130A_render
```

The PNGs are in `bazel-bin/ic/blocks/mirror_bank/`. To inspect a resized
layout, render its sweep GDS:

```sh
timeout 180s bazelisk run //ic/ledare/layout:render -- \
  --gds="$PWD/scratch/bank_qualification/sky130A/width3p6/layout.gds" \
  --pdk=sky130A --out="$PWD/scratch/bank_sky130A_width3p6.png"
```
