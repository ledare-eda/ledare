# Authored-routing qualification

The default uses `Layout.place_rows` and the public routing-construction API.
`automatic_current_mirror_layout` retains the former `Layout.rows` implementation
for comparisons. Both use identical schematics, PDK parameters and spec limits.

## Reproduce

From the repository root, using the pinned Bazel version via bazelisk:

```sh
for pdk in gf180mcuD sky130A; do
  timeout 1200s bazelisk run //ic/blocks/current_mirror:current_mirror_sweep -- \
    ic/blocks/current_mirror/qualification/$pdk.textproto \
    --out scratch/mirror_qualification/authored_$pdk
  timeout 1200s bazelisk run //ic/blocks/current_mirror:current_mirror_sweep -- \
    ic/blocks/current_mirror/qualification/$pdk.textproto \
    --layout=ic.blocks.current_mirror.current_mirror_layout:automatic_current_mirror_layout \
    --out scratch/mirror_qualification/automatic_$pdk
done
```

Each directory contains `report.textproto` (`ledare.SweepReport`), each variant's
complete parameters, GDS, extracted SPICE, and verification logs. Inspect the
report's failed expectations and matching rules; a completed sweep is not a
claim that every variant passed. The sweeps run the complete existing spec,
including corners, temperatures, input-current conditions and 40-sample mismatch
Monte Carlo, before and after extraction. They also check DRC, LVS and the
matched group's geometric and parasitic requirements.

Normal `bazel test //...` checks the nominal block through that same verification
and spec infrastructure. It additionally checks connectivity, finger registration,
DRC and LVS for the 11 physical cases in `layout_cases.py` on each PDK; those
include ratios 3 and 4, which are not electrically qualified. The routing
package's eight M2/M3/dummy fixtures call the same block-owned implementation;
their pre-adoption geometry goldens remain unchanged. The block's own two
goldens intentionally change from automatic to authored routing.

## Construction and support boundary

The row is still `M2 M1 M2`, with the same devices and centroids. Native geometry
supplies the transistor contacts and gate bars. Explicit M1 wires join all
reference drain/gate contacts and connect sources to the substrate rail. One M2
collector joins the output drains. Its spatial order is rail, collector, devices,
bottom to top, inside a fixed 2 um native-envelope gap. There is no automatic
routing call or automatic fallback in the default.

Finger count is topology-relevant: odd groups can expose multiple gate bars.
The block joins all of them, merging coincident contact positions. Output
fingers must split evenly between the two M2 positions, and PDK widths must be
divisible and large enough for contacts. Native row validation reports invalid
sizes; `(fingers=1, ratio=1)` is a tested example of an invalid split.

The default has no dummies. The helper's optional dummy argument serves the
nominal routing regression fixtures. When native geometry does not tie their
gates to VSS, the helper raises a named error; separately routing those dummy
gates is outside this construction. M3 and dummy fixtures have physical checks,
not the electrical qualification of the M2 default.

## Qualified points and boundary probes

These are discrete tested points, not a claim about all combinations in a
continuous range. Base is W=4 um, L=1 um, fingers=2, ratio=2; each row changes
only the named fields. Both authored layouts pass DRC, LVS and the measured
same-drops parasitic rule at every swept point. Every electrical expectation
passes before and after extraction. The remaining distinctions are area and
geometric matching:

| Variant | GF180 area (um²) | SKY130 area (um²) | Adoption status on both PDKs |
|---|---:|---:|---|
| Base | 51.79 | 40.94 | Qualified with existing dummy/diffusion exceptions |
| W=3.6 um | 50.35 | 39.30 | Qualified with those exceptions |
| W=4.4 um | 53.78 | 42.58 | Qualified with those exceptions |
| L=0.9 um | 48.66 | 37.94 | Qualified with those exceptions |
| L=1.1 um | 54.91 | 43.94 | Qualified with those exceptions |
| Ratio=1 | 35.95 | 28.13 | Qualified with those exceptions |
| Fingers=1 | 43.40 | 34.04 | Extra current-direction matching shortfall |
| Fingers=3, W=3.6 um | 66.77 | 52.73 | Area failure and current-direction shortfall |
| Fingers=4 | 80.24 | 63.52 | Area failure |

Area limits remain 65.5 um² (GF180) and 45.75 um² (SKY130). The two retained
matching exceptions concern missing end dummies and unequal diffusion lengths.
Both automatic and authored sweeps complete all nine points on both PDKs.
Their only spec failures are the three-/four-finger area cases; the geometric
matching shortfalls above also remain visible in the reports. No new exception
is added for the odd-finger probes. The now-passing SKY130
same-metal rule has its obsolete exception removed. Ratios 3 and 4 have physical
regression coverage only, beyond the block's qualified current budget.

## Nominal comparison

Measured on 2026-10-21 against the retained automatic generator from main
`53f7c15`, using the repository's pinned PDKs, extractor and simulator.

| Metric | GF180 automatic | GF180 authored | SKY130 automatic | SKY130 authored |
|---|---:|---:|---:|---:|
| Width × height (um) | 9.94 × 5.27 | 9.94 × 5.21 | 8.18 × 4.48 | 8.18 × 5.005 |
| Area (um²) | 52.384 | 51.787 | 36.646 | 40.941 |
| Geometric matching shortfalls | 2 | 2 | 3 | 2 |
| Wiring C(iin, vss), fF | 2.974 | 3.513 | 3.777 | 3.204 |
| Wiring C(iout, vss), fF | 1.268 | 1.003 | 1.534 | 1.338 |
| Wiring C(iin, iout), fF | 0.405 | 0.306 | 0.763 | 0.570 |
| Source mean-potential difference, uV | 4.31 | 11.20 | 58.36 | 45.94 |
| Allowed difference, uV | 317.02 | 317.02 | 292.57 | 292.57 |
| Worst post-layout current ratio (target 2) | 2.08057 | 2.08073 | 2.05932 | 2.05953 |
| Worst post-layout output current, uA | 40.88 | 40.89 | 40.54 | 40.55 |
| Post-layout ratio spread, 3 sigma (%) | 9.72 | 8.51 | 10.04 | 10.05 |

GF180 area decreases 1.1%; SKY130 increases 11.7%. The fixed channel is an
explicit authoring choice, not a minimum-spacing optimization. Both nominal
layouts remain within the original area budgets. The removed vertical access
columns and their upper landings are visible in the renders; SKY130 no longer
has their unequal coverage over M1 and M2's gates. Device dimensions, diffusion arrangement and
centroid alignment are unchanged; absolute row coordinates move.

The capacitances sum extracted SPICE `C` elements between the indicated logical
nets, grouping resistive subnodes such as `iin.t2` back into `iin`. They exclude
intrinsic MOS model capacitance. The output's total wiring load falls on both
PDKs. The input's rises on GF180 and falls on SKY130, so this is not a uniform
parasitic improvement. The matched group's same-drops check, measured at 10 uA
input and half-supply output, evaluates resistance effects; raw resistor sums
would not represent the resistance seen by a terminal. GF180's source-potential
difference grows but remains far below its limit; SKY130's decreases. Both
reference and authored nominal layouts pass all electrical expectations. The
40-sample Monte Carlo spreads are comparisons, not evidence of a statistically
significant improvement: extraction changes device enumeration, and the sample
standard deviation itself has about 11% uncertainty.

Render the default through the normal block targets:

```sh
timeout 180s bazelisk build \
  //ic/blocks/current_mirror:current_mirror_gf180mcuD_render \
  //ic/blocks/current_mirror:current_mirror_sky130A_render
```

The PNGs are in `bazel-bin/ic/blocks/current_mirror/`. Render either sweep's GDS
with `//ic/ledare/layout:render`, for example:

```sh
timeout 180s bazelisk run //ic/ledare/layout:render -- \
  --gds="$PWD/scratch/mirror_qualification/automatic_sky130A/base/layout.gds" \
  --pdk=sky130A --out="$PWD/scratch/mirror_automatic_sky130A.png"
```
