# Authored-routing qualification

The default, `voltage_divider_layout`, joins the placed unit resistors with the
public routing-construction API and puts every port's pin on M1.
`column_voltage_divider_layout` retains the former construction, with M3 port
columns, for comparisons. Both use identical schematics, PDK parameters and spec
limits.

## Reproduce

From the repository root, using the pinned Bazel version via bazelisk:

```sh
for pdk in gf180mcuD sky130A; do
  timeout 1800s bazelisk run //ic/blocks/voltage_divider:voltage_divider_sweep -- \
    ic/blocks/voltage_divider/qualification/$pdk.textproto \
    --out scratch/divider_qualification/authored_$pdk
  timeout 1800s bazelisk run //ic/blocks/voltage_divider:voltage_divider_sweep -- \
    ic/blocks/voltage_divider/qualification/$pdk.textproto \
    --layout=ic.blocks.voltage_divider.voltage_divider_layout:column_voltage_divider_layout \
    --out scratch/divider_qualification/column_$pdk
done
```

Each directory contains `report.textproto` (`ledare.SweepReport`), each variant's
complete parameters, GDS, extracted SPICE and verification logs. The sweeps run
the complete existing spec (ratio and current over corners and temperatures,
total resistance and area) before and after extraction, with DRC and LVS.

Normal `bazel test //...` checks the nominal block through that same
verification and spec infrastructure. It additionally checks DRC and LVS for the
eight physical cases in `layout_cases.py` on each PDK, and that none of them
draws with the imperative `column`, `route`, `via`, `wire` or `pin` helpers.

## Construction and interface

The unit resistors, their order, their alternate turning and the substrate tap
are drawn by `Layout.resistors`, as before. Each pair of neighbouring units meets
at the end they share, and one straight M1 wire joins their terminals. The last
unit is upright, so that its ground end is at the bottom, beside the tap's rail,
which one straight M1 wire joins; for an even number of units this turns the
first unit over, putting the input at the bottom. There are no orders: nothing
crosses anything else.

The ports' pins are on M1: `vin` on the first unit's free terminal (a native
terminal exported without a wire of its own), `out` on the wire where the two
legs meet, and `vss` on the wire down to the tap's rail. The previous layout's
M3 columns spanned the cell's height, so that a parent could reach them anywhere
along it; these pins are at the units' heads: `vss` at the bottom, `vin` at the top
when the chain has an odd number of units and at the bottom when it has an
even number, and `out` at the top when the bottom leg has an odd number of
units and at the bottom when it has an even number (3 + 1: `vin` at the
bottom, `out` at the top). No block places the
divider, so nothing depends on the old interface. A parent's `connect` still
accepts pins below M4, but its wire must find a height that all the joined pins
share. See `decisions/blocks.md`, "Give the divider native M1 pins".

## Qualified points and boundary probes

These are discrete tested points, not a claim about every combination. Base is
two top units, one bottom unit, 5 um long; each row changes only the named
fields. Both constructions pass DRC and LVS at every point on both PDKs. Worst
post-layout ratio error relative to the target, over corners and temperatures
(the limit is 0.1 %), and area:

| Variant | GF180 column | GF180 authored | SKY130 column | SKY130 authored | Authored area GF180 / SKY130 (um²) |
|---|---:|---:|---:|---:|---:|
| Base (2 + 1, 5 um) | 0.054 % | 0.004 % | 0.049 % | 0.001 % | 38.6 / 26.8 |
| 1 + 1 | | | | | 27.6 / 21.1 |
| 1 + 2 | | | | | 38.6 / 26.8 |
| 2 + 2 | | | | | 49.5 / 32.4 |
| 3 + 1 | **0.119 %** | 0.004 % | 0.089 % | 0.001 % | 49.5 / 32.4 |
| 4 + 3 | | | | | **82.5** / 49.5 |
| 2 um units | **0.145 %** | 0.010 % | **0.108 %** | 0.002 % | 23.8 / 18.8 |
| 20 um units | | | | | **112** / 66.4 |

Empty ratio cells pass for both constructions. Bold values fail the unchanged
spec. The authored layout passes every ratio and resistance expectation at every
point on both PDKs; the column layout fails the ratio for 3 + 1 on GF180 and for
2 um units on both PDKs.

The remaining failures are the fixed budgets, and they are the same for both
constructions and before layout: 1 + 1 and 2 um units draw more than the current
budget (336 and 542 uA on GF180, 150 and 212 uA on SKY130, against 280 and
124.5 uA); 4 + 3 and 20 um units exceed GF180's area limit of 67 um² (the column
layout's are 97.5 and 156 um²). They are boundary probes, not qualified
variants, and no limit is relaxed.

## Nominal comparison

Measured on 2026-10-21 against the retained column construction, using the
repository's pinned PDKs, extractor and simulator.

| Metric | GF180 column | GF180 authored | SKY130 column | SKY130 authored |
|---|---:|---:|---:|---:|
| Width × height (um) | 6.84 × 7.84 | 4.92 × 7.84 | 5.32 × 10.29 | 2.64 × 10.135 |
| Area (um²) | 53.6 | 38.6 | 54.7 | 26.8 |
| Worst post-layout ratio error | +0.054 % | +0.004 % | +0.049 % | +0.001 % |
| Post-layout total resistance vs schematic | +0.145 % | +0.009 % | +0.32 % | +0.23 % |
| Worst post-layout current from `vin` (uA) | 224 | 224 | 99.2 | 99.3 |

Area falls 28 % on GF180 and 51 % on SKY130: the side columns and their
clearances are gone. Part of the ratio improvement is where the pins are, not
better wiring: the column layout's ratio included the M1 and M3 wiring from the
units' heads to its columns, which these pins leave to the parent. A parent that
routes to the M1 pins adds its own wiring in series with `vin` and `vss`; the
output is unloaded in the bench, so its wiring does not move the ratio.

Render the default through the normal block targets:

```sh
timeout 180s bazelisk build \
  //ic/blocks/voltage_divider:voltage_divider_gf180mcuD_render \
  //ic/blocks/voltage_divider:voltage_divider_sky130A_render
```

The PNGs are in `bazel-bin/ic/blocks/voltage_divider/`.
