# Authored-routing qualification

The default uses `Layout.place_rows` and the public routing-construction API.

## Reproduce

From the repository root, using the pinned Bazel version via bazelisk:

```sh
for pdk in gf180mcuD sky130A; do
  timeout 1200s bazelisk run //ic/blocks/current_mirror:current_mirror_sweep -- \
    ic/blocks/current_mirror/qualification/$pdk.textproto \
    --out scratch/mirror_qualification/$pdk
done
```

Each directory contains `report.textproto` (`ledare.SweepReport`), each variant's
complete parameters, GDS, extracted SPICE, and verification logs. Inspect the
report's failed expectations and matching rules; a completed sweep is not a
claim that every variant passed. The sweeps run the complete existing spec,
including corners, temperatures, input-current conditions and 40-sample mismatch
Monte Carlo, before and after extraction. They also check DRC, LVS and the
matched group's geometric and parasitic requirements.

Normal `bazel test //...` checks the nominal block and the five
[declared variants](../README.md#variants) through the standard block tests on
both PDKs: DRC, LVS, matching, parasitics, the schematic/post-layout spec and
geometry goldens. The variants use `overrides` in `BUILD.bazel`. Focused tests
also cover odd-finger gate bars and invalid output splits. Picture expansion,
editing and renaming regressions live under `ic/ledare/layout/routing`.
The routing package's eight M2/M3/dummy fixtures own their schematic, sizing,
picture and placement, with DRC/LVS and goldens independent of this block.

## Construction and support boundary

The row is `M2 M1 M2`, with both device centroids in the middle. Native geometry
supplies the transistor contacts and gate bars. Explicit M1 wires join all
reference drain/gate contacts and connect sources to the substrate rail. One M2
collector joins the output drains. Its spatial order is rail, collector, devices,
bottom to top, inside a fixed 2 um native-envelope gap.

Finger count is topology-relevant: odd groups can expose multiple gate bars.
The block joins all of them, merging coincident contact positions. Output
fingers must split evenly between the two M2 positions, and PDK widths must be
divisible and large enough for contacts. Native row validation reports invalid
sizes; `(fingers=1, ratio=1)` is a tested example of an invalid split.

The default has no dummies. The test-only placement in
`ic/ledare/layout/routing/mirror_case.py` serves the nominal routing regression
fixtures. When native geometry does not tie their dummy gates to VSS, it raises
a named error; separately routing those gates is outside these fixtures. M3 and
dummy fixtures have physical checks, not the electrical qualification of the M2
default.

## Qualified points and boundary probes

These are discrete tested points, not a claim about all combinations in a
continuous range. Base is W=4 um, L=1 um, fingers=2, ratio=2; each row changes
only the named fields. The layouts on both PDKs pass DRC, LVS and the measured
same-drops parasitic rule at every swept point. Every electrical expectation
passes before and after extraction. The remaining distinctions are area and
geometric matching:

| Variant | GF180 area (um²) | SKY130 area (um²) | Qualification on both PDKs |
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

Area limits are 65.5 um² (GF180) and 45.75 um² (SKY130). The two matching
exceptions concern missing end dummies and unequal diffusion lengths.
The sweeps complete all nine points on both PDKs. Their only spec failures are
the three-/four-finger area cases; the geometric matching shortfalls above also
remain visible in the reports. No exception is added for the odd-finger probes.
Ratios 3 and 4 are beyond the block's qualified current budget.

## Nominal layout

Measured on 2026-10-21 using the repository's pinned PDKs, extractor and simulator.

| Metric | GF180 | SKY130 |
|---|---:|---:|
| Width × height (um) | 9.94 × 5.21 | 8.18 × 5.005 |
| Area (um²) | 51.787 | 40.941 |
| Geometric matching shortfalls | 2 | 2 |
| Wiring C(iin, vss), fF | 3.513 | 3.204 |
| Wiring C(iout, vss), fF | 1.003 | 1.338 |
| Wiring C(iin, iout), fF | 0.306 | 0.570 |
| Source mean-potential difference, uV | 11.20 | 45.94 |
| Allowed difference, uV | 317.02 | 292.57 |
| Worst post-layout current ratio (target 2) | 2.08073 | 2.05953 |
| Worst post-layout output current, uA | 40.89 | 40.55 |
| Post-layout ratio spread, 3 sigma (%) | 8.51 | 10.05 |

The capacitances sum extracted SPICE `C` elements between the indicated logical
nets, grouping resistive subnodes such as `iin.t2` back into `iin`. They exclude
intrinsic MOS model capacitance. The matched group's same-drops check, measured
at 10 uA input and half-supply output, evaluates resistance effects; raw resistor
sums would not represent the resistance seen by a terminal. Both nominal layouts pass
all electrical expectations. The standard deviation from 40 Monte Carlo samples
has about 11% uncertainty.

Render the default through the normal block targets:

```sh
timeout 180s bazelisk build \
  //ic/blocks/current_mirror:current_mirror_gf180mcuD_render \
  //ic/blocks/current_mirror:current_mirror_sky130A_render
```

The PNGs are in `bazel-bin/ic/blocks/current_mirror/`. Render a sweep variant's GDS
with `//ic/ledare/layout:render`, for example:

```sh
timeout 180s bazelisk run //ic/ledare/layout:render -- \
  --gds="$PWD/scratch/mirror_qualification/sky130A/base/layout.gds" \
  --pdk=sky130A --out="$PWD/scratch/mirror_sky130A.png"
```
