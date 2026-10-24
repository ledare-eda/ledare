# Qualification

The layout, `voltage_divider_layout`, joins the placed unit resistors with the
public routing-construction API and puts every port's pin on M1. It is the
divider's only layout ([README](../README.md)). Schematic parameters and spec
limits are the block's.

## Reproduce

`bazel test //...` runs the whole suite, the spec before and after layout,
DRC, LVS, the matching and symmetry tests and the golden, at two sizes on
each PDK: the parameter files' (two top units and one bottom unit, 5 um long)
and `voltage_divider_units2_2`'s, an even chain of 2 + 2 units, which turns
the first unit over (see below). From a cold cache, the variant's suite took
241 actions, about two minutes of action time in all and 21 s on the critical
path. These two are the qualified variants. `voltage_divider_layout_test`
checks at both sizes that every unit is drawn once, that every pin is on M1
where the construction puts it, and that a leg without units is refused by
name.

The other points below are sweep points, which no target declares and
`bazel test //...` doesn't check. Rerun the sweep after a change that could
affect them; from the repository root, using the pinned Bazel version via
bazelisk:

```sh
for pdk in gf180mcuD sky130A; do
  timeout 1800s bazelisk run //ic/blocks/voltage_divider:voltage_divider_sweep -- \
    ic/blocks/voltage_divider/qualification/$pdk.textproto \
    --out scratch/divider_qualification/$pdk
done
```

It takes about 10 s on GF180 and 2 minutes on SKY130. Each directory contains
`report.textproto` (`ledare.SweepReport`), each variant's complete
parameters, GDS, extracted SPICE and verification logs. The sweeps run the
complete spec (ratio and current over corners and temperatures, total
resistance and area) before and after extraction, with DRC and LVS.

## Construction and interface

The unit resistors, their order, their alternate turning and the substrate tap
are drawn by `Layout.resistors`. Each pair of neighbouring units meets at the
end they share, and one straight M1 wire joins their terminals. The last unit
is upright, so that its ground end is at the bottom, beside the tap's rail,
which one straight M1 wire joins; for an even number of units this turns the
first unit over, putting the input at the bottom. There are no orders: nothing
crosses anything else.

The ports' pins are on M1: `vin` on the first unit's free terminal (a native
terminal exported without a wire of its own), `out` on the wire where the two
legs meet, and `vss` on the wire down to the tap's rail. They are at the
units' heads, not over the cell's height: `vss` at the bottom, `vin` at the
top when the chain has an odd number of units and at the bottom when it has
an even number, and `out` at the top when the bottom leg has an odd number of
units and at the bottom when it has an even number (2 + 1: `vin` and `out` at
the top; 2 + 2: both at the bottom). No block places the divider yet. A
parent's `connect` accepts pins below M4, but its wire must find a height
that all the joined pins share, and the parent's wiring to `vin` and `vss` is
in series with the chain. See `decisions/blocks.md`, "Give the divider native
M1 pins".

## Sweep points and boundary probes

These are discrete tested points, not a claim about every combination. Base is
two top units, one bottom unit, 5 um long; each row changes only the named
fields. Every point passes DRC and LVS on both PDKs. Measured on 2026-10-24
with the repository's pinned PDKs, extractor and simulator: the worst
post-layout ratio error relative to the target, over corners and temperatures
(the limit is 0.1 %), the area, and the worst current from `vin` after layout:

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

Bold values fail the unchanged spec. Every point passes every ratio and
resistance expectation on both PDKs. Base and 2 + 2 are the qualified
variants, declared targets that `bazel test //...` runs through the whole
suite. Of the other points, 1 + 2 and 3 + 1 passed the whole spec on both PDKs
in the sweep of 2026-10-24, and 4 + 3 and 20 um units on SKY130; no target
declares them, so they are not qualified. The failures are the fixed budgets,
before layout as after: 1 + 1 and 2 um units draw more than the current budget
of 280 uA on GF180 and 124.5 uA on SKY130, and 4 + 3 and 20 um units exceed
GF180's area limit of 67 um². They are boundary probes, and no limit is
relaxed.

## Nominal measurements

At the parameter files' sizes, from the same sweep:

| Metric | GF180 | SKY130 |
|---|---:|---:|
| Width × height (um) | 4.92 × 7.84 | 2.64 × 10.135 |
| Area (um²) | 38.6 | 26.8 |
| Worst post-layout ratio error | +0.004 % | +0.001 % |
| Post-layout total resistance vs schematic | +0.009 % | +0.23 % |
| Worst current from `vin`, before / after layout (uA) | 224.1 / 224.0 | 99.6 / 99.3 |

The cell's wiring is the short M1 joints between the units and the return to
the rail. A parent's wiring to `vin` and `vss` is outside the cell, in series
with the chain, and these figures don't include it; the output is unloaded in
the bench, so wiring on `out` doesn't move the ratio.

Render the layout through the normal block targets:

```sh
timeout 180s bazelisk build \
  //ic/blocks/voltage_divider:voltage_divider_gf180mcuD_render \
  //ic/blocks/voltage_divider:voltage_divider_sky130A_render
```

The PNGs are in `bazel-bin/ic/blocks/voltage_divider/`.
