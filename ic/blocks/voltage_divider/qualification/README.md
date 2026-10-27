# Qualification

The layout, `voltage_divider_layout`, places the unit resistors in one row of
resistors and routes them from a routing picture of their chain, every
port's pin on M3, which a parent's `connect` joins
([README](../README.md#layout)). The authored construction,
`voltage_divider_authored_layout`, was the layout until then and stays beside
it as Ledare's example of authored routing on passive terminals; its results
when it was the layout are below. Schematic parameters and spec limits are
the block's.

## Reproduce

`bazel test //...` runs the whole suite, the spec before and after layout,
DRC, LVS, the matching and symmetry tests and the golden, at two sizes on
each PDK: the parameter files' (two top units and one bottom unit, 5 um long),
which the picture `UNITS2_1` draws, and `voltage_divider_units2_2`'s, an even
chain of 2 + 2 units, which turns the first unit over, and which `UNITS2_2`
draws (see below). From a cold cache, the variant's suite took 241 actions,
about two minutes of action time in all and 21 s on the critical path, with
the authored construction. These two are the qualified variants.
`voltage_divider_layout_test` checks at both sizes that every unit is drawn
once, that every pin is on M3 where the pictures export it, that a parent's
`connect` joins each, and that another chain is refused by name. The
authored construction's own tests check it at both sizes:
`voltage_divider_authored_layout_test` where it puts its pins, which of them
a parent's `connect` joins, and that a leg without units is refused by name,
`voltage_divider_authored_check_test_<pdk>` DRC and LVS, and two goldens what
it draws.

The other points below are sweep points, which no target declares and
`bazel test //...` doesn't check. The pictures draw the targets' chains only,
so the sweep varies the units' length. Rerun it after a change that could
affect them; from the repository root, using the pinned Bazel version via
bazelisk:

```sh
for pdk in gf180mcuD sky130A; do
  timeout 1800s bazelisk run //ic/blocks/voltage_divider:voltage_divider_sweep -- \
    ic/blocks/voltage_divider/qualification/$pdk.textproto \
    --out scratch/divider_qualification/$pdk
done
```

It takes about 10 s on GF180 and a minute on SKY130. Each directory contains
`report.textproto` (`ledare.SweepReport`), each variant's complete
parameters, GDS, extracted SPICE and verification logs. The sweeps run the
complete spec (ratio and current over corners and temperatures, total
resistance and area) before and after extraction, with DRC and LVS.

## Construction and interface

The unit resistors, their order, their alternate turning and the substrate tap
are a row of resistors of `Layout.place_rows`. Each pair of neighbouring units
meets at the end they share, and one `m1` run joins their terminals. The last
unit is upright, so that its ground end is at the bottom, above the tap's
rail; for an even number of units this turns the first unit over, putting the
input at the bottom. Nothing crosses anything else: the picture's lines
order its runs, and `draw` completes no order.

The ports' pins are on M3, so that a parent's `connect` can land its via
stack on each, whose pad on the pin's layer must fit within the pin's height
(0.38 um on GF180, 0.32 um on SKY130). `vin`'s and `vss`'s are straps from
the bottom edge to the top, beside the row, outside its brackets, so that
they stand over no unit: `vin`'s left of it, joined by an `m1` run from the
first unit's free terminal, and `vss`'s right of it, joined by one from the
last unit's end, the rail fed on `m2` from a via at its end. `out`'s is a
column from a via on the run where the legs meet to the nearer edge: the top
when the bottom leg has an odd number of units, and the bottom, across the
rail, when it has an even number (2 + 1: the top; 2 + 2: the bottom). The
schematic declares no edge for them, as the authored construction draws the
same schematic with its pins on M1 at the units' heads, of which `connect`
joins `vss`'s on both PDKs and `vin`'s on SKY130 only. No block places the
divider yet. A parent's wiring to `vin` and `vss` is in series with the
chain, as the vias between the chain and the straps are inside the cell.
See `decisions/blocks.md`, "The divider's pins are m3, which a parent's
connect can join".

## Sweep points and boundary probes

These are discrete tested points, not a claim about every combination. Base is
two top units, one bottom unit, 5 um long; each row changes only the named
fields. Every point passes DRC and LVS on both PDKs. Measured on 2026-10-27
with the repository's pinned PDKs, extractor and simulator: the worst
post-layout ratio error relative to the target, over corners and temperatures
(the limit is 0.1 %), the area, and the worst current from `vin` after layout:

| Variant | Ratio error GF180 / SKY130 | Area GF180 / SKY130 (um²) | Current GF180 / SKY130 (uA) |
|---|---:|---:|---:|
| Base (2 + 1, 5 um) | +0.0570 / +0.0464 % | 45.8 / 33.4 | 224 / 99.2 |
| 2 + 2 | +0.0020 / +0.0009 % | 56.8 / 39.1 | 168 / 74.2 |
| 2 um units | **+0.1532** / **+0.1001** % | 28.3 / 23.5 | **540** / **210** |
| 20 um units | +0.0062 / +0.0115 % | **133** / **82.9** | 57.0 / 27.1 |

Bold values fail the unchanged spec. Base and 2 + 2 are the qualified
variants, declared targets that `bazel test //...` runs through the whole
suite, and pass it. The other points are boundary probes, and no limit is
relaxed: 2 um units draw more than the current budget of 280 uA on GF180
and 124.5 uA on SKY130, before layout as after, and their ratio after layout
is past its 0.1 % limit, at 15 conditions on GF180 and 5 on SKY130, as the
vias between the chain and the `vin` and `vss` straps, about 11 Ω each on
GF180, are a larger part of units of about 2.2 kΩ; 20 um units exceed the
area limit on both PDKs, 67 um² on GF180 and 68.375 um² on SKY130, which the
straps' width now takes them past on SKY130 too.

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
construction's of 2026-10-24 beside them:

| Metric | GF180 | SKY130 |
|---|---:|---:|
| Width × height (um), picture / authored | 5.84 / 4.92 × 7.84 | 3.30 / 2.64 × 10.135 |
| Area (um²), picture / authored | 45.8 / 38.6 | 33.4 / 26.8 |
| Worst post-layout ratio error, picture / authored | +0.0570 / +0.0041 % | +0.0464 / +0.0011 % |
| Post-layout total resistance vs schematic, picture / authored | +0.141 / +0.009 % | +0.318 / +0.228 % |
| Worst current from `vin`, before / after layout (uA) | 224.1 / 223.7 | 99.6 / 99.2 |

The cell's wiring is the short M1 joints between the units, and the vias and
straps of the `vin` and `vss` pins, which stand in series with the chain. A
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
