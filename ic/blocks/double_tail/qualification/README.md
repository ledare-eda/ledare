# Qualification

The double tail has two layouts of the same rows: `double_tail_layout`,
in `double_tail_layout.py`, routed from the block's three routing
pictures, which is the block's layout, and `double_tail_authored_layout`,
in `double_tail_authored_layout.py`, the authored construction that the
pictures were drawn from, kept beside them as the authored routing API's
example of routes that depend on the parameters (see the block's
[README](../README.md#layout)). Both place the stages' rows with
`Layout.place_rows`, with explicit gaps between their envelopes, and use
no automatic routing. SKY130 uses a 7 µm PMOS latch with a 28 µm tail;
GF180 sizes and every spec limit are as they were set.

## Both layouts against the spec

The complete spec passes before and after layout on both PDKs with either
layout as the block's: all 60 conditions of the decisions, delayed
`clkb`, coupling, area, the offset without mismatch, 30-sample Monte
Carlo and gradients. Both pass DRC, LVS, the symmetry test and the
matching test, with the same nine (GF180) and eleven (SKY130) geometric
shortfalls and four unchecked drops, as a clocked comparator has no DC
operating point. After layout, the worst over each test's conditions:

| Post-layout | GF180, pictures | GF180, authored | SKY130, pictures | SKY130, authored |
|---|---:|---:|---:|---:|
| Width x height (µm) | 14.41 x 19.64 | 14.81 x 19.64 | 9.16 x 20.45 | 9.16 x 20.45 |
| Area (µm², limit 339 / 279) | 283.0 | 290.9 | 187.3 | 187.3 |
| Worst decision (ps, limit 1500 / 500) | 586.7 | 586.4 | 495.4 | 494.8 |
| Supply and clock energy (pJ, limit 3.69 / 1.2625) | 2.774 | 2.775 | 1.216 | 1.214 |
| Kickback (µV, limit 1000) | 169.9 | 169.6 | 411.6 | 411.1 |
| Residual (µV, limit 1000) | 2.6 | 1.1 | 75.2 | 74.0 |
| `fn`, `fp` after the reset (V, at least 2.82 / 1.539) | 2.967 | 2.967 | 1.588 | 1.588 |
| Offset without mismatch (mV, limit 1) | 0.579 | 0.782 | 0.074 | 0.074 |
| Offset, 3 sigma (mV, limit 30) | 19.0 | 19.3 | 26.6 | 26.6 |
| Mean offset magnitude (mV, limit 5) | 2.51 | 2.44 | 1.12 | 1.12 |
| Threshold-gradient sensitivity (µm, limit 300) | 6.93 | 6.93 | 4.06 | 4.06 |
| Current-factor sensitivity (µV per %/mm, limit 3000) | 9.62 | 9.60 | 1.18 | 1.17 |
| Weighted input coupling (fC, limit 0.077 / 0.118) | 0.0183 | 0.0183 | 0.0143 | 0.0143 |
| `clkb` to `outn` / `outp` (fF) | 0.1675 / 0.1657 | 0.1677 / 0.1654 | 0.2527 / 0.2521 | 0.2511 / 0.2497 |
| `outp` to `outn` (fF) | 0.538 | 0.533 | 0.725 | 0.727 |

SKY130's decision time is the tightest margin, 4.6 ps inside its 500 ps
limit with the pictures and 5.2 ps with the authored construction, at ss,
-40 °C, 0.9 of the supply and a common mode of half of it. The pictures'
crossing's ends at nothing cost 0.5 ps of it (494.9 ps without them),
and pass the symmetry test, which `clkb`'s coupling to the outputs
failed without them (0.249 against 0.236 fF): see the README's "The
picture's crossing". The authored construction's figures are those of
`main` before the pictures became the block's layout; this change leaves
what it draws as it was.

## SKY130 sizing

A sweep of the PMOS latch and its tail, changed together, and of the
switches in two fingers, through layout, with the decisions, the area, the
coupling and the offset without mismatch (`latch_sky130A.textproto`), with
the pictures' layout, and before them with the authored construction:

| PMOS latch / tail (µm), switch fingers | Worst decision, pictures (ps) | Energy, pictures (pJ) | Parasitic mismatches, pictures | Worst decision, authored (ps) | Parasitic mismatches, authored | Result |
|---|---:|---:|---:|---:|---:|---|
| 4 / 16, one | 597.2 | 0.954 | 0 | 600.5 | 0 | Timing fails at five conditions |
| 6 / 24, one | 514.8 | 1.151 | 0 | 515.7 | 0 | Timing fails at two conditions |
| 7 / 28, one | 495.4 | 1.216 | 0 | 496.2 | 0 | Full spec passes; adopted |
| 8 / 32, one | 479.4 | 1.267 | 0 | 480.1 | 1 | Energy exceeds 1.2625 pJ, by 4.1 fJ |
| 6 / 24, two | 491.8 | 1.118 | 0 | 492.6 | 1 | Passes these tests with the pictures |
| 7 / 28, two | 473.0 | 1.180 | 0 | 475.9 | 1 | Passes these tests with the pictures |

At the one-finger points the pictures decide within a picosecond of the
authored construction, and keep its outcomes. The two-finger
switches differ: with the authored construction they added a capacitance
mismatch between the outputs and ground, which the symmetry test failed,
and the parameter file kept one finger; drawn from the pictures they pass
it, decide sooner, in less energy and a smaller cell (169 and 174 rather
than 187 µm²), and meet the switches' current direction (ten geometric
shortfalls rather than eleven). They haven't been through the whole spec
(Monte Carlo, gradients, delayed `clkb`), which adopting them would need.
Doubling the input tail instead loses a decision at the slow cold
low-supply corner and high common mode (the authored construction's first
screen, `timing_sky130A.textproto`). The authored construction's sweep
was before the rows' bounds stood for their own layers
(proposals/routing_pictures.md, gap 5) and a run met its minimum area with
the pads at its ends (gap 9), which moved its routing within the same
cell.

## Parameter coverage

Four more GF180 points pass DRC, LVS, the extracted parasitic checks and
every electrical expectation, Monte Carlo and gradients included, with the
pictures' layout (`parameters_gf180mcuD.textproto`), as they did with the
authored construction. After layout, the worst over each test's
conditions:

| GF180 point | Cell (µm) | Worst decision (ps) | Energy (pJ) | Offset without mismatch (mV) | Offset, 3 sigma (mV) | Threshold-gradient sensitivity (µm) | Shortfalls |
|---|---|---:|---:|---:|---:|---:|---:|
| `input.w=2.7 µm` | 14.4 x 19.3 | 585 | 2.68 | 0.580 | 19.4 | 6.93 | 9 |
| `input.w=3.3 µm` | 14.4 x 19.9 | 589 | 2.87 | 0.572 | 17.9 | 6.92 | 9 |
| Four switch fingers | 14.4 x 19.6 | 593 | 2.79 | 0.375 | 20.6 | 6.29 | 10 |
| Two precharge fingers | 14.4 x 19.1 | 586 | 2.78 | 0.573 | 13.9 | 6.93 | 9 |

Four switch fingers add a missing-dummy shortfall for M5/M6; that point is
a boundary probe, not a qualified matching choice. These are discrete
points, not a continuous range.

The layout goldens pin what each layout draws from the parameters and
from variants of their sizes: `:double_tail_layout_golden`, the pictures',
and `:double_tail_authored_layout_golden`. Of their 86 layouts, the
pictures draw 72 and the authored construction 80; the eight between all
fail at the PMOS row's supply via, which the authored construction lands
beyond the rail (the README's "The authored construction"). The parameter
files say which sizes those are, and how to sweep them. DRC and LVS check
the pictures' layout at the parameter files' sizes, and the authored
construction's at those and at five variants that take the other sides of
its routes that depend on the sizes (`:double_tail_authored_check_test_<pdk>`).
A variant that draws isn't qualified by that: only the parameter files'
sizes run the spec.

## Reproduce

Use the pinned Bazel version through bazelisk, with a finite timeout. The
sweeps run every test of the spec, before and after extraction, and keep
each variant's parameters, GDS, SPICE, verification logs and the complete
`ledare.SweepReport` textproto:

```sh
for pdk in gf180mcuD sky130A; do
  timeout 1500s bazel run //ic/blocks/double_tail:double_tail_sweep -- \
    ic/blocks/double_tail/qualification/$pdk.textproto \
    --out=scratch/double_tail_$pdk
done
```

Append
`--layout=ic.blocks.double_tail.double_tail_authored_layout:double_tail_authored_layout`
to sweep the authored construction. `parameters_gf180mcuD.textproto` runs
the full spec at the four GF180 points above, and `timing_sky130A.textproto`
and `latch_sky130A.textproto` the SKY130 sizing screens (area, decisions,
coupling and the offset without mismatch; they don't qualify Monte Carlo
or gradients). A completed sweep can contain failed expectations or
errors; read its report.

Update the goldens after a change meant to draw something else:

```sh
timeout 900s bazel run --test_sharding_strategy=disabled \
  //ic/blocks/double_tail:double_tail_layout_golden -- --update
timeout 900s bazel run --test_sharding_strategy=disabled \
  //ic/blocks/double_tail:double_tail_authored_layout_golden -- --update
```

Write either layout's GDS and route inspection reports for `inp`, `fn` and
`outp`, each route against its mirror image about x = 0 within 1 µm, and
render it:

```sh
timeout 180s bazel run //ic/blocks/double_tail:double_tail_inspection -- \
  sky130A --layout=authored --out="$PWD/scratch/double_tail_inspection"
timeout 180s bazel run //ic/ledare/layout:render -- --pdk=sky130A \
  --gds="$PWD/scratch/double_tail_inspection/layout.gds" \
  --out="$PWD/scratch/double_tail_inspection.png"
```

The reports are geometric diagnostics, which name each difference's
candidate routing objects (the authored crossing's `cross_p` and `cross_n`,
the pictures' elements by their columns and lines); they don't replace the
extracted parasitic checks or the spec. `double_tail_<pdk>_render` renders
the pictures' layout.
