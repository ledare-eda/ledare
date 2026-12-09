<!--
SPDX-FileCopyrightText: Lumiary AB
SPDX-License-Identifier: Apache-2.0
-->

# Qualification

The double tail has two layouts of the same rows, each at the gaps that its own
routing needs: its stick diagram, `double_tail.stk`, written from the block's
routing pictures, which is the block's layout, and the construction that the
pictures were drawn from, kept beside them as the example of routes that depend
on the parameters: a procedural layout, `double_tail.stk.star`, the layout of a
block of its own, `double_tail_procedural` (see the block's
[README](../README.md#layout)). These records were made of it as the authored
construction in Python, `double_tail_authored_layout.py`, which the double
tail's layout drew where its parameters chose it (`routing: AUTHORED`, as the
variant `double_tail_authored` did) before its port, which draws the same cells,
byte for byte. Both place the stages' rows, their gaps `auto`, which each
layout's lowering widens to the room that its own routing needs, and use no
automatic routing. SKY130 uses a 7 µm PMOS latch with a 28 µm tail and switches
in two 1.5 µm fingers; GF180 sizes and every spec limit are as they were set,
but SKY130's energy, which the user raised from 1.2625 to 1.33 pJ for the dummy
switches.

## The kickback over the common mode

Since 2026-12-09 the spec holds how much the kickback depends on the common mode
(`kickback_variation`, the block's [README](../README.md#spec)), which the runs
below didn't check. At main `c6112d340`, from the two blocks' own reports,
`double_tail`'s (the pictures) and `double_tail_procedural`'s (the authored
construction), each run's greatest kickback, and its spread over the two common
modes at each of the decision test's 30 corners, temperatures and supplies, the
least and the greatest of each; before layout the two blocks have one schematic:

| Kickback (µV) | GF180, before layout | GF180, pictures | GF180, authored | SKY130, before layout | SKY130, pictures | SKY130, authored |
| -- | -: | -: | -: | -: | -: | -: |
| A run's greatest | 104.0 to 191.1 | 102.6 to 182.2 | 102.8 to 185.5 | 131.6 to 414.0 | 138.2 to 418.5 | 142.5 to 422.2 |
| Spread over the common mode (limit 75 / 175) | 26.0 to 56.4 | 25.3 to 48.9 | 24.8 to 51.3 | 2.2 to 110.8 | 0.6 to 136.6 | 3.1 to 133.2 |

Each greatest spread is at ss and -40 °C: on GF180 at 1.1 of the supply before
layout, and after layout at its nominal supply in the pictures and 0.9 of it in
the authored construction; on SKY130 at 0.9 of the supply. Every cycle's
kickback was positive, the least 99.9 µV.

## With the dummy switches

Both layouts draw the dummy switches that the parameter files choose (the
block's [README](../README.md#dummy-switches)), at the block's sizes on both
PDKs, and pass the spec after layout, the authored construction its nominal
tests, as its variant leaves the Monte Carlo and gradients unsimulated, and
every check of their layouts. After layout, the worst over each test's
conditions, from the block's and the variant's own tests on 2026-11-04, before
each extracted finger had its diffusion's stress, which moved SKY130's figures
after layout (the block's [README](../README.md#the-layout-drawn) gives them
since; the sections below were measured before the dummy switches):

| Post-layout | GF180, pictures | GF180, authored | SKY130, pictures | SKY130, authored |
| -- | -: | -: | -: | -: |
| Width x height (µm) | 14.41 x 16.02 | 14.81 x 17.30 | 10.40 x 16.51 | 10.57 x 16.86 |
| Area (µm², limit 339 / 279) | 230.9 | 256.2 | 171.7 | 178.2 |
| Worst decision (ps, limit 1500 / 500) | 610.8 | 610.3 | 493.7 | 496.7 |
| Supply and clock energy (pJ, limit 3.69 / 1.33) | 3.110 | 3.127 | 1.313 | 1.322 |
| Kickback (µV, limit 1000) | 172.0 | 173.8 | 419.9 | 424.0 |
| Residual (µV, limit 1000) | 0.85 | 0.98 | 97.6 | 97.2 |
| `fn`, `fp` after the reset (V, at least 2.82 / 1.539) | 2.967 | 2.967 | 1.578 | 1.576 |
| Offset without mismatch (mV, limit 1) | 0.578 | 0.779 | 0.085 | 0.079 |
| Offset, 3 sigma (mV, limit 30) | 19.7 |  | 23.6 |  |
| Mean offset magnitude (mV, limit 5) | 0.33 |  | 0.08 |  |
| Threshold-gradient sensitivity (µm, limit 300) | 6.93 |  | 4.02 |  |
| Current-factor sensitivity (µV per %/mm, limit 3000) | 10.0 |  | 1.03 |  |
| Weighted input coupling (fC, limit 0.077 / 0.118) | 0.0224 | 0.0207 | 0.0146 | 0.0136 |
| `clkb` to `outn` / `outp` (fF) | 0.5573 / 0.5625 | 0.4428 / 0.4415 | 0.6089 / 0.6166 | 0.5498 / 0.5493 |
| `outp` to `outn` (fF) | 0.600 | 0.606 | 0.656 | 0.648 |

`clkb` now couples about twice as much to each output as before, as its columns
run down past the latch to the dummy switches, and on sky130A the energy and the
decision time are both within 1.3 % of their limits in the pictures and 0.7 % in
the authored construction. The symmetry test's nearest pairs are the outputs'
capacitances to `tail2` on GF180, 0.59 and 0.74 of its tolerance, and to `vss`
on SKY130, 0.60 and 0.70.

## Both layouts against the spec

The complete spec passes before and after layout on both PDKs with either layout
as the block's, on SKY130 with the switches in one finger, as they were until
they had two: all 60 conditions of the decisions, delayed `clkb`, coupling,
area, the offset without mismatch, 30-sample Monte Carlo and gradients. Both
pass DRC, LVS, the symmetry test and the matching test, with the same nine
(GF180) and eleven (SKY130) geometric shortfalls and four unchecked drops, as a
clocked comparator has no DC operating point. With the switches in two fingers,
the parameter file's, the pictures pass all of it too, with ten shortfalls on
SKY130; the authored construction failed the symmetry test there at the gaps
that the rows stated before they were `auto` (below), and keeps the one-finger
switches as its own sizes. After layout, the worst over each test's conditions,
at the gaps that each layout derives: the pictures' at the parameter files'
sizes from the block's own tests, the rest from the block's sweep
(`double_tail_sweep`, its `--layout` the authored construction's for its
columns), on 2026-10-25, but GF180's pictures' column, of 2026-10-31, after step
8c's metal around the matched contacts and commit 5e67809eb's around their first
via1s (proposals/done/signoff.md), from the block's own tests, its offsets of
the spec's 176 samples rather than 30; GF180's authored construction's column is
the sweep's, before step 8c and commit 5e67809eb, until the sweep runs again.
SKY130's decisions, which the spec states at up to 1.1 of the supply, and the
delayed `clkb` are of 2026-10-30, at 1.95 V, 1.083 of it, where the spec now
caps that supply, the highest at which SKY130's models are valid
(proposals/done/signoff.md, decision 3): the pictures' from the block's own
tests at main, the rest from the sweep with `--tests` (below). Of their figures
only the energy moved, 0.029 pJ less in each column, at sf, 125 °C and the cap,
where it is most:

| Post-layout | GF180, pictures | GF180, authored | SKY130, pictures | SKY130, pictures, one switch finger | SKY130, authored, one switch finger |
| -- | -: | -: | -: | -: | -: |
| Width x height (µm) | 14.41 x 14.85 | 14.81 x 14.21 | 9.16 x 15.135 | 9.16 x 16.635 | 9.16 x 16.57 |
| Area (µm², limit 339 / 279) | 214.0 | 210.4 | 138.6 | 152.4 | 151.8 |
| Worst decision (ps, limit 1500 / 500) | 598.6 | 585.9 | 471.6 | 494.1 | 493.5 |
| Supply and clock energy (pJ, limit 3.69 / 1.2625) | 2.804 | 2.759 | 1.151 | 1.186 | 1.185 |
| Kickback (µV, limit 1000) | 168.8 | 166.5 | 408.9 | 409.7 | 409.6 |
| Residual (µV, limit 1000) | 2.0 | 1.2 | 76.8 | 73.4 | 74.1 |
| `fn`, `fp` after the reset (V, at least 2.82 / 1.539) | 2.967 | 2.966 | 1.589 | 1.588 | 1.589 |
| Offset without mismatch (mV, limit 1) | 0.577 | 0.582 | 0.087 | 0.074 | 0.074 |
| Offset, 3 sigma (mV, limit 30) | 19.9 | 15.5 | 22.3 | 24.8 | 23.6 |
| Mean offset magnitude (mV, limit 5) | 0.36 | 2.61 | 2.60 | 1.04 | 1.00 |
| Threshold-gradient sensitivity (µm, limit 300) | 6.93 | 6.93 | 4.02 | 4.06 | 4.06 |
| Current-factor sensitivity (µV per %/mm, limit 3000) | 9.80 | 9.49 | 0.92 | 1.17 | 1.17 |
| Weighted input coupling (fC, limit 0.077 / 0.118) | 0.0251 | 0.0227 | 0.0163 | 0.0151 | 0.0152 |
| `clkb` to `outn` / `outp` (fF) | 0.2540 / 0.2499 | 0.2335 / 0.2232 | 0.3461 / 0.3413 | 0.3280 / 0.3232 | 0.3353 / 0.3274 |
| `outp` to `outn` (fF) | 0.626 | 0.503 | 0.689 | 0.705 | 0.700 |

At the gaps that the rows stated before, 1450, 2060, 840, 1450, 840 and 840 nm
on GF180 and 1060, 1520, 600, 1060, 600 and 600 nm on SKY130, the cells were 3.8
to 5.4 µm taller (283.0, 290.9, 173.6, 187.3 and 187.3 µm²) and decided in
586.7, 586.4, 473.0, 495.4 and 494.8 ps; the other figures moved by little but
for the Monte Carlo estimates, whose samples the new extractions deal to other
fingers (3 sigma 19.0, 19.3, 26.3, 26.6 and 26.6 mV), and the clock's coupling
to the outputs, which the nearer rows raise by about a third, and not alike on
both sides: the two outputs' couplings to `clkb`, 1.8, 2.3, 0.6, 0.6 and 1.4 aF
apart before, are 5.0, 10.3, 4.8, 4.8 and 7.9 aF apart, the authored
construction's on GF180 0.84 of the symmetry test's tolerance (0.01 fF and 1 %
of the larger), its worst pair there, which passes.

SKY130's tightest margins are its precharge, 3.3 % inside, and its decision
time, 28.4 ps inside its 500 ps limit, both at ss, -40 °C, 0.9 of the supply and
a common mode of 0.8 of it. With the switches in one finger, the decision time
is 5.9 ps inside with the pictures and 6.5 ps with the authored construction.
The pictures' crossing's ends at nothing cost 0.5 ps of it (494.9 ps without
them), and pass the symmetry test, which `clkb`'s coupling to the outputs failed
without them (0.249 against 0.236 fF): see the README's "The picture's
crossing".

With the switches in two fingers, at the gaps stated before, the authored
construction's outputs coupled 1.526 (`outp`) and 1.499 fF (`outn`) to ground,
27.0 aF apart, 1.07 of the symmetry test's tolerance (0.01 fF and 1 % of the
larger). At the gaps that it derives, 1.437 and 1.414 fF, 23.2 aF apart, 0.95 of
the tolerance: it passes the symmetry test and the whole spec there (the same
sweep: 470.4 ps, 1.179 pJ (1.150 at the cap), 24.0 mV at 3 sigma, in 9.16 x
15.07 µm), by a margin too thin to make the parameter file's sizes its own. The
figures below are at the gaps stated before. The second finger adds about 4 aF
to that difference in both layouts, and takes a quarter of the pictures' margin;
the authored construction's difference stays about 8 aF more than the pictures'
(each of its outputs' `m4` runs on the crossing's other line only to its turn,
1.27 µm from the axis, where the pictures' ends reach 0.9 µm). Only the crossing
is asymmetric, in both layouts, and its shapes are the same at both sizes.
Extractions of other sizes (`crossing_sky130A.txtpb`, area test only) find that
the difference follows the NMOS latch row's height, which the switches' finger
width sets, not their number of fingers; `outp`'s and `outn`'s capacitances to
ground differ by, in aF and in parts of the tolerance:

| SKY130 switches | NMOS row's height | Pictures | Authored |
| -- | -- | -: | -: |
| One 3 µm finger, the authored construction's own | 3 µm | 14.9 (0.58) | 22.7 (0.89) |
| Two 3 µm fingers | 3 µm | 13.5 (0.48) | 20.8 (0.74) |
| Two 1.75 µm fingers | 1.75 µm | 18.8 (0.73) |  |
| Two 1.5 µm fingers, the parameter file's | 1.5 µm | 19.0 (0.76) | 27.0 (1.07) |
| One 1.5 µm finger | 1.5 µm | 19.9 (0.86) | 27.8 (1.20) |
| Two 1.25 µm fingers | 1.25 µm | 19.7 (0.81) |  |

The rows below the NMOS row don't set it: with two 1.5 µm fingers and the gap
below the NMOS row 1.5 µm wider, which puts them where a 3 µm row puts them, the
pictures' difference is 19.6 aF (scratch code, the same extraction). Widening
the channel above by 1.5 µm, which keeps the crossing's lines 0.77 µm above the
NMOS row, lowers both, to 11.9 aF with one 3 µm finger and 15.9 aF with two 1.5
µm ones, and leaves the step between them. Why the row's height moves the
crossing's coupling to ground isn't established. (In the authored construction
the bare substrate under the lines where the outputs' `m4` differ grows by 0.03
µm² with two fingers, about 0.3 aF: far too little.) The authored construction
keeps the crossing that it was qualified with, and its own sizes are the
one-finger switches, at which its check, matching and golden tests draw it
(`BUILD.bazel`); its check test runs DRC and LVS at the parameter file's two
fingers too, as a size variant.

## SKY130 sizing

A sweep of the PMOS latch and its tail, changed together, and of the switches in
two fingers, through layout, with the decisions, the area, the coupling and the
offset without mismatch (`latch_sky130A.txtpb`), with the pictures' layout, and
before them with the authored construction. It ran, as the switches' sweep below
did, at the gaps stated before and at up to 1.1 of the supply, 1.98 V, above the
1.95 V up to which SKY130's models are valid and at which the spec now simulates
it: their energies, the most at that supply, stay as measured, and at the cap
the parameter file's sizes take 0.029 pJ less
([above](#both-layouts-against-the-spec)):

| PMOS latch / tail (µm), switch fingers | Worst decision, pictures (ps) | Energy, pictures (pJ) | Parasitic mismatches, pictures | Worst decision, authored (ps) | Parasitic mismatches, authored | Result |
| -- | -: | -: | -: | -: | -: | -- |
| 4 / 16, one | 597.2 | 0.954 | 0 | 600.5 | 0 | Timing fails at five conditions |
| 6 / 24, one | 514.8 | 1.151 | 0 | 515.7 | 0 | Timing fails at two conditions |
| 7 / 28, one | 495.4 | 1.216 | 0 | 496.2 | 0 | Full spec passes; adopted until two fingers |
| 8 / 32, one | 479.4 | 1.267 | 0 | 480.1 | 1 | Energy exceeds 1.2625 pJ by 4.1 fJ, at 1.98 V |
| 6 / 24, two | 491.8 | 1.118 | 0 | 492.6 | 1 | Passes these tests with the pictures |
| 7 / 28, two | 473.0 | 1.180 | 0 | 475.9 | 1 | Full spec passes with the pictures (below); adopted |

At the one-finger points the pictures decide within a picosecond of the authored
construction, and keep its outcomes. The two-finger switches differ: with the
authored construction they add a capacitance mismatch between the outputs and
ground, which the symmetry test fails (above); drawn from the pictures they pass
it, decide sooner, in less energy and a smaller cell (169 and 174 rather than
187 µm²), and meet the switches' current direction (ten geometric shortfalls
rather than eleven). Doubling the input tail instead loses a decision at the
slow cold low-supply corner and high common mode (the authored construction's
first screen, `timing_sky130A.txtpb`). The authored construction's sweep was
before the rows' bounds stood for their own layers
(proposals/done/routing_pictures.md, gap 5) and a run met its minimum area with
the pads at its ends (gap 9), which moved its routing within the same cell.

The whole spec, through layout, with the 7/28 µm latch and the pictures' layout,
of the switches in one 3 µm finger and in two fingers of 1.5, 1.25 and 1.75 µm
(`switches_sky130A.txtpb`); after layout, the worst over each test's conditions:

| Switches | Cell (µm) | Worst decision (ps) | Energy (pJ) | Offset, 3 sigma (mV) | Offset without mismatch (mV) | Threshold-gradient sensitivity (µm) | Shortfalls | Result |
| -- | -- | -: | -: | -: | -: | -: | -: | -- |
| One 3 µm finger | 9.16 x 20.45 | 495.4 | 1.216 | 26.6 | 0.074 | 4.06 | 11 | Full spec passes |
| Two 1.5 µm fingers | 9.16 x 18.95 | 473.0 | 1.180 | 26.3 | 0.088 | 4.02 | 10 | Full spec passes; adopted |
| Two 1.25 µm fingers | 9.16 x 18.70 | 496.5 | 1.065 | 32.1 | 0.095 | 4.08 | 10 | 3-sigma offset over 30 mV, the spec's verdict, though 30 samples can't tell it sharply from 1.5 µm's |
| Two 1.75 µm fingers | 9.16 x 19.20 | 501.4 | 1.302 | 22.2 | 0.083 | 3.96 | 10 | Decision time over 500 ps at one condition, energy over 1.2625 pJ at 1.98 V |

Two fingers share their drain, so that a switch's junction on its output is 0.42
rather than 0.795 µm²; the extracted wiring on each output is 4.4 fF with
either. At a common mode of half the supply, where one finger's decisions were
slowest, two decide in 471.5 rather than 495.4 ps; at 0.8 of it, in 473.0 rather
than 478.6 ps, now the worst. Narrower fingers decide sooner at half the supply
and later at 0.8 of it, with more offset; wider ones the other way, and take
more energy.

## Parameter coverage

Five more GF180 points pass DRC, LVS, the extracted parasitic checks and every
electrical expectation, Monte Carlo and gradients included, with the pictures'
layout (`parameters_gf180mcuD.txtpb`), as the first four did with the authored
construction. After layout, the worst over each test's conditions:

| GF180 point | Cell (µm) | Worst decision (ps) | Energy (pJ) | Offset without mismatch (mV) | Offset, 3 sigma (mV) | Threshold-gradient sensitivity (µm) | Shortfalls |
| -- | -- | -: | -: | -: | -: | -: | -: |
| `input.w=2.7 µm` | 14.4 x 19.3 | 585 | 2.68 | 0.580 | 19.4 | 6.93 | 9 |
| `input.w=3.3 µm` | 14.4 x 19.9 | 589 | 2.87 | 0.572 | 17.9 | 6.92 | 9 |
| Four switch fingers | 14.4 x 19.6 | 593 | 2.79 | 0.375 | 20.6 | 6.29 | 10 |
| Two precharge fingers | 14.4 x 19.1 | 586 | 2.78 | 0.573 | 13.9 | 6.93 | 9 |
| One switch finger | 14.4 x 21.6 | 602 | 2.81 | 0.577 | 17.4 | 7.11 | 11 |

Four switch fingers add a missing-dummy shortfall for M5/M6; that point is a
boundary probe, not a qualified matching choice. GF180's switches have two 2 µm
fingers, which decide sooner than one 4 µm finger or four 1 µm ones, in a
smaller cell; one finger's 3-sigma offset, 17.4 rather than 19.0 mV, is within
what 30 samples tell apart, and it misses the current direction and the dummies.
These are discrete points, not a continuous range.

The layout goldens pin what each layout draws from its sizes:
`:double_tail_layout_golden`, the stick diagram's, from the parameter files, and
`:double_tail_procedural_layout_golden`, the procedural layout's block's, from
its own sizes, the parameter files' (on SKY130 one switch finger when these
records were made). Ledare's tests pin each layout's size variants
(`//framework_tests/private:double_tail_size_variants_golden` and
`:double_tail_procedural_size_variants_golden`): of their 42 layouts each, the
diagram and the procedural layout draw the same 22, where the pictures drew 21
(the README's "The stick diagram" and "The procedural layout"). The parameter
files say which sizes those are, and how to sweep them. Every check of a layout
checks the diagram's at the parameter files' sizes, and the procedural layout's
block's at its own, and Ledare's tests run DRC and LVS of the procedural layout
at five variants that take the other sides of its routes that depend on the
sizes, and on SKY130 at the parameter file's
(`//framework_tests/private:double_tail_procedural_variants_check_test_<pdk>`).
A variant that draws isn't qualified by that: only the parameter files' sizes
run the spec.

## Reproduce

The sweeps of the points ran every test of the spec, before and after
extraction, of the sweep files here, `<pdk>.txtpb`, with the block's sweep
(`double_tail_sweep`) and the procedural layout's block's
(`double_tail_procedural_sweep`; until its port, these records' variants set
`routing: AUTHORED`, and until commit 509770f16 their commands appended
`--layout=blocks.double_tail.double_tail_authored_layout:double_tail_authored_layout`,
a layout generator of its own then): `parameters_gf180mcuD.txtpb` the full spec
at the five GF180 points above, `switches_sky130A.txtpb` at the four SKY130
switch sizes, `crossing_sky130A.txtpb` DRC, LVS and the symmetry test at two
more (with either layout), and `timing_sky130A.txtpb` and `latch_sky130A.txtpb`
the SKY130 sizing screens (area, decisions, coupling and the offset without
mismatch; they don't qualify Monte Carlo or gradients), each its run's `--tests`
(the first table's SKY130 decisions at the cap ran only the tests that state the
supply, `test_decisions` and `test_late_clkb`, of `switches_sky130A.txtpb`'s
`one_finger` with either layout and its `base` with the authored construction).
The sweep files and the sweep went with the in-process sweep
(proposals/done/bazel_sweeps.md, step 3); git keeps them, and the figures here
are of their runs, on the dates given. To check the points again, write a
`ledare_sweep` of them, of `double_tail` or of `double_tail_procedural`, with
its `tests`, in a package of your own ([Sweeps](../../../docs/sweeps.md)). A
completed sweep can contain failed expectations or errors; read its record.

Update the goldens after a change meant to draw something else, every one
(`bazel run //ledare/layout:golden_update`) or the block's two and their size
variants:

```sh
timeout -k 60 -s INT 300 bazel run //blocks/double_tail:double_tail_layout_golden -- --update
timeout -k 60 -s INT 300 bazel run //blocks/double_tail:double_tail_procedural_layout_golden -- --update  # the procedural layout's
timeout -k 60 -s INT 900 bazel run --test_sharding_strategy=disabled \
  //framework_tests/private:double_tail_size_variants_golden -- --update
timeout -k 60 -s INT 900 bazel run --test_sharding_strategy=disabled \
  //framework_tests/private:double_tail_procedural_size_variants_golden -- --update
```

Write either layout's GDS and route inspection reports for `inp`, `fn` and
`outp`, each route against its mirror image about x = 0 within 1 µm, and render
it:

```sh
timeout -k 60 -s INT 180 bazel run //blocks/double_tail:double_tail_inspection -- \
  sky130A --layout=procedural --out="$PWD/scratch/double_tail_inspection"
timeout -k 60 -s INT 180 bazel run //pdks/sky130A:render -- \
  --gds="$PWD/scratch/double_tail_inspection/layout.gds" \
  --out="$PWD/scratch/double_tail_inspection.png"
```

The reports are geometric diagnostics, which name each difference's candidate
routing objects (the authored crossing's `cross_p` and `cross_n`, the diagram's
elements by their columns and tracks); they don't replace the extracted
parasitic checks or the spec. `double_tail_<pdk>_render` renders the diagram's
layout.
