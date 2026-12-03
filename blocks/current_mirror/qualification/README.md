<!--
SPDX-FileCopyrightText: Lumiary AB
SPDX-License-Identifier: Apache-2.0
-->

# Authored-routing qualification

The default uses `Layout.place_rows` and the public routing-construction API.

## Reproduce

The sweep files of the points, `qualification/<pdk>.txtpb`, and their sweep went
with the in-process sweep (proposals/done/bazel_sweeps.md, step 3); git keeps
them, and the figures below are of their runs, on the dates given. To check the
points again, write a `ledare_sweep` of them, each a variant of its own, in a
package of your own ([Sweeps](../../../docs/sweeps.md)). Inspect a sweep's
record's failed expectations and matching rules; a completed sweep is not a
claim that every variant passed. The sweeps ran the complete existing spec,
including corners, temperatures, input-current conditions and 40-sample mismatch
Monte Carlo, before and after extraction. They also check DRC, LVS and the
matched group's geometric and parasitic requirements.

Normal `bazel test //...` checks the nominal block and the five
[declared variants](../README.md#variants) through the standard block tests on
both PDKs: DRC, LVS, matching, parasitics, the schematic/post-layout spec and
geometry goldens. The variants state theirs in `parameters` in `BUILD.bazel`.
Odd-finger gate bars, invalid output splits, a pin on another net, renamed
labels drawing the same cell, and an M3 variant of the stick diagram over this
block's schematic and placement with its DRC/LVS and golden, are framework tests
in `framework_tests`.

## Construction and support boundary

The row is `M2 M1 M2`, with both device centroids in the middle. Native geometry
supplies the transistor contacts and gate bars. Explicit M1 wires join all
reference drain/gate contacts and connect sources to the substrate rail. One M2
collector joins the output drains. Its spatial order is rail, collector,
devices, bottom to top, in a native-envelope gap that the lowering derives
(`auto`): 670 nm on GF180 and 470 nm on SKY130, where the layout reserved 2 um
before.

Finger count is topology-relevant: odd groups can expose multiple gate bars. The
block joins all of them, merging coincident contact positions. Output fingers
must split evenly between the two M2 positions, and PDK widths must be divisible
and large enough for contacts. Native row validation reports invalid sizes;
`(fingers=1, ratio=1)` is a tested example of an invalid split.

The default has no dummies. `framework_tests/private/current_mirror_case.py`
draws the block's layout, and its stick diagram with the output on M3, changed
in memory, over the block's placement, as specimens of the routing; the M3
variant has physical checks, not the electrical qualification of the M2 default.

## Qualified points and boundary probes

These are discrete tested points, not a claim about all combinations in a
continuous range. Base is W=4 um, L=1 um, fingers=2, ratio=2; each row changes
only the named fields. The layouts on both PDKs pass DRC, LVS and the measured
same-drops parasitic rule at every swept point. Every electrical expectation
passes before and after extraction. The remaining distinctions are area and
geometric matching:

| Variant | GF180 area (um²) | SKY130 area (um²) | Qualification on both PDKs |
| -- | -: | -: | -- |
| Base | 40.21 | 28.43 | Qualified with existing dummy/diffusion exceptions |
| W=3.6 um | 39.21 | 26.79 | Qualified with those exceptions |
| W=4.4 um | 41.20 | 30.06 | Qualified with those exceptions |
| L=0.9 um | 37.78 | 26.34 | Qualified with those exceptions |
| L=1.1 um | 42.63 | 30.51 | Qualified with those exceptions |
| Ratio=1 | 27.91 | 19.53 | Qualified with those exceptions |
| Fingers=1 | 35.40 | 26.61 | Extra current-direction matching shortfall |
| Fingers=3, W=3.6 um | 46.63 | 33.54 | Extra current-direction matching shortfall |
| Fingers=4 | 54.89 | 39.25 | Passes, with those exceptions |

The GF180 areas of the base and of the five declared variants are their own
targets', after step 8c's metal around the matched contacts
(proposals/done/signoff.md), which made those cells 1.6 to 5.6 % larger; the
three finger counts' GF180 areas are the sweep's, before it, until the sweep
runs again. Area limits are 65.5 um² (GF180) and 45.75 um² (SKY130). The two
matching exceptions concern missing end dummies and unequal diffusion lengths.
The sweeps, last run on 2026-10-25 with the gap `auto`, complete all nine points
on both PDKs, and every point passes every expectation; the geometric matching
shortfalls above remain visible in the reports. With the 2 um channel reserved
before, the cells were 1.33 (GF180) and 1.53 um (SKY130) taller, and three and
four fingers failed the area limits (66.77 and 80.24 um², 52.73 and 63.52 um²).
No exception is added for the odd-finger probes. Ratios 3 and 4 are beyond the
block's qualified current budget.

## Nominal layout

Measured on 2026-10-25 using the repository's pinned PDKs, extractor and
simulator, with the gap `auto` (with the 2 um channel reserved before, on
2026-10-21, in parentheses), but GF180's figures outside the parentheses, which
are the block's own targets' of 2026-10-31, after step 8c's metal around the
matched contacts: its spread is the spec's estimate, of the samples that each
finger's identity deals (ledare/sim/mismatch.py). All of them are of extractions
before each finger had its diffusion's stress, which moved SKY130's ratio,
current and spread after layout; the block's [README](../README.md#post-layout)
gives them since.

| Metric | GF180 | SKY130 |
| -- | -: | -: |
| Width × height (um) | 9.94 × 4.045 (9.94 × 5.21) | 8.18 × 3.475 (8.18 × 5.005) |
| Area (um²) | 40.207 (51.787) | 28.426 (40.941) |
| Geometric matching shortfalls | 2 | 2 |
| Wiring C(iin, vss), fF | 3.875 (3.513) | 3.381 (3.204) |
| Wiring C(iout, vss), fF | 0.820 (1.003) | 1.099 (1.338) |
| Wiring C(iin, iout), fF | 0.416 (0.306) | 0.630 (0.570) |
| Source mean-potential difference, uV | 9.25 (11.20) | 50.49 (45.94) |
| Allowed difference, uV | 309.65 | 292.57 |
| Worst post-layout current ratio (target 2) | 2.08069 (2.08073) | 2.05945 (2.05953) |
| Worst post-layout output current, uA | 40.89 (40.89) | 40.55 (40.55) |
| Post-layout ratio spread, 3 sigma (%) | 9.09 (8.51) | 11.32 (10.05) |

The capacitances sum extracted SPICE `C` elements between the indicated logical
nets, grouping resistive subnodes such as `iin.t2` back into `iin`. They exclude
intrinsic MOS model capacitance. The matched group's same-drops check, measured
at 10 uA input and half-supply output, evaluates resistance effects; raw
resistor sums would not represent the resistance seen by a terminal. Both
nominal layouts pass all electrical expectations. The standard deviation from 40
Monte Carlo samples has about 11% uncertainty.

Render the default through the normal block targets:

```sh
timeout 180s bazelisk build \
  //blocks/current_mirror:current_mirror_gf180mcuD_render \
  //blocks/current_mirror:current_mirror_sky130A_render
```

The PNGs are in `bazel-bin/blocks/current_mirror/`. Render a sweep variant's GDS
with `//ledare/view/layout:render`, for example:

```sh
timeout 180s bazelisk build //pdks/sky130A
timeout 180s bazelisk run //ledare/view/layout:render -- \
  --gds="$PWD/scratch/mirror_qualification/sky130A/base/layout.gds" \
  --pdk-manifest=bazel-bin/pdks/sky130A/sky130A_manifest.binpb \
  --out="$PWD/scratch/mirror_sky130A.png"
```
