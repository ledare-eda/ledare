<!--
SPDX-FileCopyrightText: Lumiary AB
SPDX-License-Identifier: Apache-2.0
-->

# Magic 8.3.703 and companion PDK qualification

The candidate pairs Magic 8.3.703 with the recalculated SKY130 and GF180MCU
capacitance coefficients. The initial qualification found seven electrical
failures and two blocked planners. The mirror-bank, GF180MCU StrongARM and
resistor-preamp remedies below resolved five failures. On November 18 the user
then authorized relaxing the remaining SKY130 comparator requirements and
addressing incomplete internal reset, accepting a performance cost. The new
clock remedy and its qualification are recorded first; earlier checks below
retain their original requirements and status as historical evidence.

## Authorized comparator relaxation and reset remedy

The SKY130 comparator clock is now **3 ns**, from 2 ns, and its decision
deadline **750 ps**, from 500 ps. Both StrongARM layouts and both double-tail
layouts inherit these values from `SAR_ADC`. Double-tail energy is bounded at
**1.60 pJ**, from 1.33 pJ. StrongARM retains its original **0.50375 pJ**
ceiling: the selected clock remedy does not need the exploratory 0.70 pJ
allowance. The reset sizes, loads, systematic-offset bounds, the 150 µV
threshold half-width guard, and physical intents and limits remain unchanged. A
subsequent 160 nm tail-length change, described below, addresses the hot-carrier
screen at this clock.

Each 1.5 ns evaluation phase leaves 750 ps after the decision deadline for SAR
logic. Ten clocks occupy 30 ns of the existing 50 ns conversion phase; the
nominal 10 MS/s target therefore need not change. This is a provisional timing
allocation, not qualification of a complete ADC or of the DAC-comparator
composition, which still lacks a spec. The inverter and buffer activity rates
follow the clock at 333.333 MHz. The resistor preamplifier's derived bandwidth
minimum becomes 488.075 MHz and its recovery observation moves from 1 to 1.5 ns.
GF180MCU requirements are unchanged.

The original 1 µm internal resets remain. Two bounded sizing trials at the old 2
ns clock retained the required 2:1 internal dummy ratio:

| Internal reset width | Extracted delay | Extracted energy | Threshold half-width |
| -- | -: | -: | -: |
| 1.5 µm | 529.413 ps | 0.507285 pJ | 440.625 µV |
| 2 µm | 529.716 ps | 0.527681 pJ | 509.375 µV |

Both complete their scans, but fail the unchanged 150 µV precision guard, even
with the exploratory energy allowance. Neither is adopted. A 2.5 ns clock with
original devices also completes both scans, but leaves half-widths of 168.75 µV
and 275 µV. At 3 ns, with the original 150 nm tails, both layouts pass the
complete decisions, late-clock and threshold screen:

| Layout | Worst decision | Energy including clocks | Threshold half-width |
| -- | -: | -: | -: |
| Default StrongARM | 536.941 ps | 0.492139 pJ | 65.625 µV |
| Four-track StrongARM | 603.012 ps | 0.493629 pJ | 106.250 µV |
| Limits | 750 ps | 0.50375 pJ | 150 µV |

The normal schematic and extracted specifications at those original tail lengths
pass for both layouts, including the default's mismatch and gradients. The
double-tail normal reports also pass: 585.198 ps / 1.429901 pJ for the picture
and 591.028 ps / 1.443707 pJ for the authored layout. The default's offset 3σ
confidence bound is 25.065 mV against 30 mV. The preamp passes at 739.045 MHz
and 23.891 mV recovery at 1.5 ns; its existing current and offset limits are
unchanged. Inverter, buffer and `inverter_x3` schematic and extracted
specifications pass at the new activity rate.

The first full repository run at these requirements completed with **2,278
passes and four failures**. All four are hot-carrier checks: the same schematic
activity in each family's two layouts exceeds the existing tail-device listing.
StrongARM M0 reaches 1.37873 of the guideline against the listed 1.36;
double-tail M11 about 1.535 against 1.52. Other checks pass. These are the
project's estimated minimum-length hot-carrier screens, not a measured aging
rate. Their bounds have not been relaxed. A single 160 nm tail-length candidate
per family passed the selected screens and then normal qualification on both
layouts. The final normal extracted results are:

| Layout | Worst decision | Energy including clocks | Threshold half-width | Area |
| -- | -: | -: | -: | -: |
| StrongARM | 530.650 ps | 0.494186 pJ | 65.625 µV | 170.100 µm² |
| Four-track StrongARM | 601.691 ps | 0.495615 pJ | 103.125 µV | 175.260 µm² |
| Double tail | 587.574 ps | 1.422831 pJ | — | 184.459 µm² |
| Authored double tail | 593.702 ps | 1.436990 pJ | — | 174.668 µm² |

Only StrongARM M0 and double-tail M11 change size; MD11 inherits M11's length
with its half-width ratio retained. Widths, fingers, reset sizes and dummy
ratios stay fixed. Their obsolete minimum-length hot-carrier listings are
removed. A channel 10 nm beyond minimum leaves this screen's applicability; it
does not establish a quantified aging margin. All remaining physical identities
and individual caps match their declarations in the four screens. Double tail's
matched-contact exception is retained, with its reason corrected to distinguish
historical rejection under the old limits from current, unverified
applicability. All **198 comparator and DAC-comparator tests pass**, including
normal schematic/extracted specifications, the defaults' mismatch and gradients,
physical checks and the refined history regression. Extracted offset 3σ
confidence bounds are 17.367 mV for StrongARM and 25.066 mV for double tail,
both against 30 mV. The four previously failing hot-carrier checks pass; no
remaining cap was raised.

The block-local `strongarm_history_test` reproduces the former failure at fs/27
°C, nominal supply, CM = 0.8 VDD: a continuous `[+10, x, x, -10, x, x]` mV
sequence, for x = ±0.25 mV. The original 2 ns negative control fails both signs.
At the built 3 ns period with the original 150 nm tails, both layouts decide
each small input correctly after either history at 800 and 1600 steps per period
with trapezoidal integration and at 1600 with Gear: all six shards pass. The
normal production solve and a separate internal-node capture must agree.
Requests, completed waveforms, input artifacts and reset diagnostics are
retained under test undeclared outputs, including on assertion failure.

At the bench's reset sample, 2% of a period before evaluation, the difference
between the two histories' internal-root differentials falls from about **575 to
9.66 µV** for the default layout and **663 to 7.16 µV** for four tracks (refined
trapezoidal results). The largest remaining absolute root differential in these
probes is about 22 µV. These are diagnostic residuals, not new pass/fail bounds;
the internal nodes are not asserted to be perfectly balanced. The clock edge
duration also scales with period, so this is the complete slower-clock remedy,
not an isolated reset-duration intervention. Agreement across these numerical
settings supports the measured recovery in the pinned model; it does not
establish physical accuracy or eliminate history dependence at every input.

The history regression also passes all six shards with the adopted 160 nm tails.
At refined trapezoidal 1600, history-dependent differential separation is 9.71
µV for the default and 7.20 µV for four tracks; the largest absolute root
differential remains below 22 µV. These final traces and requests are retained
separately in `history-tail-artifacts`.

The original threshold algorithm, 150 µV precision guard and ±1.5 mV endpoints
remain. Normal PVT, mismatch and gradient checks pass where declared with the
adopted tails, under the existing accepted shortfalls. The final repository-wide
run passes all **2,282 tests**, and the full lint build passes. The four-track
StrongARM and authored double tail retain their explicitly unsimulated mismatch
and gradient coverage. SKY130 uses native diffusion stress; extraction retains
Ledare's estimated uncovered-diffusion resistance. Independent physical
calibration of the parasitic-capacitance fits remains absent.

After rebasing onto `main` at `be2348a5a` on November 18, all **198 focused
integration tests pass**, and the full lint build passes. These include the
framework suite, DRC and tool tests, the affected blocks' LVS and layout checks,
all six reset-history cases, and the new routing-side regression. The 16
retained comparator GDS, extracted netlist, parameter and requirement files
remain byte-identical. The 2,282-test result above predates this rebase. Full
post-rebase electrical qualification was not completed: `main` adds a
thread-limit environment variable to every simulation action, invalidating their
cache entries. The broad run was stopped without an observed test failure; the
focused checks are recorded separately in
`scratch/magic-upgrade/rebase-20261118/`.

Evidence is retained under `scratch/magic-upgrade/relaxed/`: `reset-screen`,
`period2p5-spec`, `period3-spec`, `history-baseline.log`,
`history-adopted-artifacts`, `history-tail-artifacts`, the four `*-tail-screen`
directories, `tail-artifacts`, the eight generated comparator tables in
`tail-tables`, `final-full-tests.log`, `final-lint.log`, and normal build logs.
All four final renders were inspected. The ten affected golden files preserve
their entry sets and drawn/error classifications; changed existing errors
reflect the new geometry or circuit names. No failed sizing or routing trial, or
widened threshold scan, is adopted.

## Paired versions and source reconciliation

Both Ciel PDK releases are pinned to open_pdks
[`e7a6777d157a9d94c7ac757457b9e4309e9e9000`](https://github.com/RTimothyEdwards/open_pdks/commit/e7a6777d157a9d94c7ac757457b9e4309e9e9000),
built November 12, 2026. They include
[`bb8c82ec`](https://github.com/RTimothyEdwards/open_pdks/commit/bb8c82ecc7a9750faabeea98d5ca13e76e4ae744),
the November 4 companion coefficient update. The seven subsequent commits do not
change the Magic technology sections. The four release archives and their SHA256
hashes are pinned in `MODULE.bazel`. GF180MCU's independently pinned primitive
and verification source overlays retain their previous commits.

The initial Magic-only qualification below missed this companion update. The
intended transition corrects the engine's extra sidewall halving and updates the
coefficients together. Upstream attributes the recalculation to improved
FasterCap mesh resolution; the substantive explanation is in
[Capiche bf6bee7d](https://github.com/RTimothyEdwards/capiche/commit/bf6bee7d77650f0423cef7178d491f666e1bd19d).
These revised fits have upstream numerical evidence, but this repository has no
independent physical calibration of their accuracy.

The new technology entry points include separate CIF input, CIF output, DRC and
extraction sections. The extraction-only overlay copies all sibling `.tech`
files before applying its patches. DRC and LVS continue to use the ordinary
technology tree. All four local Magic PDK patches remain necessary:

- Fill and blockage imports move to the included `*-cifin.tech` files.
- SKY130's extraction patch spans the root, CIF input and extraction sections.
  Its gate-fringe exclusion retains the new **45.141** coefficient and the
  **0.055 µm** cutoff; the neighbouring upstream overlap remains **92.869**.
- GF180MCU's extraction corrections move to `gf180mcuD-extract.tech`.

The shared Magic inventory reader follows nested relative includes and retains
physical file/line provenance. Missing or cyclic includes and incomplete
sections fail. All **275** inventoried SKY130 DRC declarations and **nine**
antenna declarations retain their text and holders. Retirement records hash the
root file and the physical declaration sources separately. Finding hashes, code
locations, layer/device-name inventories and ten ledger source citations are
reconciled with the new files; existing physical expectations remain. GF180MCU's
disagreement with its published parasitic-capacitance table remains unresolved
and recorded.

The shipped SKY130 primitive GDS changes only its timestamps: all 3,145
differing bytes lie in the 24-byte payloads of one `BGNLIB` and 290 `BGNSTR`
records. Zeroing only those payloads makes the complete 10,521,928-byte files
identical, preserving record order and every other byte. The library check's raw
fingerprint is refreshed; every existing finding and marker stays fixed.

Of 856 SKY130 simulation source files, only `parameters/critical.spice` changes.
Its process Monte Carlo parameters now use `*_mcz` and `*_mcd` indirection to
share each process draw within a simulation; numeric means and standard
deviations are unchanged. Ordinary block conditions leave process variation
disabled. Both PDK conformance suites pass, including source/copy comparisons
with process variation enabled; this does not establish arbitrary process-Monte
Carlo equivalence across the releases.

## Paired extraction results

Before the mirror-bank layout remedy below, all **59 GDS outputs are
byte-identical** to the original baseline, including fill. The paired netlists
have no device-count, parameter or terminal-net mismatches under the comparison
assumptions described below. Their resistor networks and all compared terminal
resistances are unchanged from the Magic-only candidate. The largest
terminal-resistance change from the original baseline remains **0.0973025 Ω**,
on SKY130's buck stage.

These totals count extracted parasitic capacitors, excluding intrinsic device
capacitance and external bench loads:

| Fixed layout | Original baseline (fF) | Magic only, old PDK (fF) | Paired candidate (fF) |
| -- | -- | -- | -- |
| SKY130 inverter | 3.98946 | 5.04802 | 4.82185 |
| SKY130 StrongARM | 30.2645 | 39.9105 | 38.4334 |
| SKY130 four-track StrongARM | 30.4707 | 40.0551 | 37.9915 |
| SKY130 resistor preamp | 81.1283 | 114.326 | 111.732 |
| GF180MCU StrongARM | 32.8239 | 41.1394 | 40.4874 |
| GF180MCU CDAC | 167.933 | 262.337 | 220.805 |
| SKY130 CDAC | 120.091 | 167.890 | 169.338 |

The largest relative total increase over the original baseline is 41.0%, on
SKY130's CDAC.

Parallel-wire fixtures now measure M1 slopes of **35.9306 / 20.0882 aF/µm** on
SKY130 and **32.7814 / 16.6647 aF/µm** on GF180MCU at 1 / 2 µm gaps. Both
orientations agree. Since GF180MCU's new M1 offset is positive, a separate
contacted-poly fixture retains negative fractional-offset coverage: its
`11.156 / -0.082` fit measures **12.1525 / 5.81649 aF/µm**. Recorded values are
actual extraction slopes. Agreement with the tech-file formula characterizes the
engine and coefficients together; it is not independent physical calibration.
The independent foundry expectations and existing **2%** tolerance remain.

The non-unit-capacitance-scale regression copies the full include tree and
checks that both `.ext` and `.res.ext` actually carry `cscale 7` before
comparing physical net-pair capacitances. Fringe cutoff, convex/concave corners,
grid rescaling, determinism and retained-patch regressions continue to run on
the paired inputs.

Paired artifacts and logs are retained locally in
`scratch/magic-upgrade/paired-pdk`, outside Bazel's output tree. The original
baseline and the Magic-only diagnostic artifacts remain in their separately
named directories. No scratch sizing trial or half-sidewall diagnostic below
qualifies the paired candidate.

### Mirror-bank upstream and processing controls

A follow-up checks whether the mirror-bank symmetry failures come from correct
use of the pinned engine and coefficients. Three engines use the same checked-in
Bazel build overlay and Magic 8.3.703 source archive: pristine upstream,
upstream with only `ext2spice_small_values.patch`, and the production
twelve-patch build. The precision-only source differs from pristine in
`ext2spice/ext2spice.c` alone among 496 C/header files. Ordinary-technology
controls load all five unmodified technology files directly from each
checksum-verified Ciel common archive, including the original CIF input section.
Production controls load the usual extraction-only technology overlay.

Each control reads the same flattened, fill-remapped GDS for its PDK. Logs
confirm the loaded technology paths, nominal `ngspice()` style, capacitance
scale 1, enabled coupling and fringe halo, disabled corner-fringe corrections
and matching halo settings. No rejected commands or missing includes were found.
The pristine and precision-only scripts omit the unsupported `modelheads`
command; these banks contain MOSFETs only.

The reported pairs below are `ibias`–`outa` / `ibias`–`outb`, after
floating-fill reduction, in fF. The fully patched engine with ordinary
technology gives the precision-only row exactly.

| PDK | Engine / technology | Coupling pair (fF) | Difference (fF) |
| -- | -- | -- | -- |
| SKY130 | Pristine / unmodified | 2.52641099 / 2.47663466 | 0.04977633 |
| SKY130 | Precision-only / unmodified | 2.53886823 / 2.48908928 | 0.04977895 |
| SKY130 | Production / extraction overlay | 2.19344823 / 2.14366928 | 0.04977895 |
| GF180MCU | Pristine / unmodified | 1.42452363 / 1.38841399 | 0.03610964 |
| GF180MCU | Precision-only / unmodified | 1.42724943 / 1.39107507 | 0.03617436 |
| GF180MCU | Production / extraction overlay | 1.42724943 / 1.39107507 | 0.03617436 |

The imbalance is already present in pristine upstream's raw `.ext` coupling
records: **2.52091 / 2.47123 fF** on SKY130 and **1.34755 / 1.31198 fF** on
GF180MCU. On ordinary technology, all three engines have identical original
capacitance graphs, including substrate capacitances. The different final totals
are accounted for by the precision patch: stock ext2spice rounds tiny capacitors
or writes them as zero, changing the coupling mediated by floating fill. The raw
extraction itself has retained those contributions.

For SKY130, the existing local 55 nm gate-fringe cutoff reduces both output–bias
couplings by **0.34542 fF**. Disabling only that cutoff in a copied technology
tree restores the ordinary-technology pair exactly. Its removal leaves the
imbalance unchanged at printed precision. GF180MCU's extraction-only PDK patch
changes resistance, and its original capacitance graph and these coupling totals
remain identical to ordinary technology.

The processing checks distinguish three paths: capacitance-only extraction
(`extract no resistance`), lumped export after resistance preparation
(`extract do resistance`, `ext2spice extresist off`), and the complete
production resistor-network path. All give the same two net-pair totals within
each engine/technology control after fill reduction. Original-net grouping
retains the electrical subnodes while summing each capacitor once. These banks'
`.res.ext` files have no `killnode`, replacement `cap` or `equiv` records: the
original couplings survive unchanged; negative `rnode` records compensate
substrate capacitance. Fill reduction and subsequent net renaming were checked
separately; renaming changes neither total. Fresh production extractions
reproduce the retained paired results within **1e-9 fF**.

An independent dense capacitance-matrix calculation reads the raw `.ext` records
directly, applies their capacitance scale once, and eliminates floating
conductors by a Schur complement without the production SPICE parser or fill
reducer. It gives **2.19344823213 / 2.14366927697 fF** on SKY130 and
**1.42724942951 / 1.39107507429 fF** on GF180MCU, agreeing with all four
reported values within **5e-9 fF**, at their written precision. It also recovers
the precision-only totals directly from pristine upstream's original capacitance
graph.

This gives high confidence that the reported imbalance follows from the pinned
engine/data and intentional local corrections. It establishes neither physical
calibration nor correctness for other layouts; the controls share production GDS
flattening and fill remapping. These controls changed no layout, production
coefficient, circuit requirement, tolerance or known-failure listing. They
established the fixed-layout baseline for the separate layout remedy below.

Scripts, source/archive hashes, temporary build declarations, logs, intermediate
files and an exact rerun recipe are retained in ignored
`scratch/magic-upgrade/mirror-control/` and
`scratch/magic-upgrade/mirror_control.py`. The temporary control repositories
were removed from `MODULE.bazel` after the checks; no additional worktree or
Bazel output base was used.

## Mirror-bank layout remedy

The output crossing now uses `m4` above the existing `m2` bias feeds and their
landing pads; its four native accesses stay on `m2` and the lifts on `m3`. Both
tracks change together, with the same symmetry declarations, shield and
double-spacing statements. Their exported pins consequently move from `m2` to
`m4`; joining them currently requires authored routing because `Layout.connect`
accepts child pins below `m4` only. No production parent uses this block. The
separate reference-drain feeds keep their current off the gates' distribution.
Devices, requirements, tolerances and known-failure listings stay fixed. This is
layer separation from asymmetric feeds, rather than a claim that the feeds
themselves have become half-turn images.

The filled production extractions give the following `ibias`–`outa` /
`ibias`–`outb` comparisons. Limits remain 0.01 fF plus 1% of the larger value.

| PDK | Coupling pair (fF) | Difference (fF) | Limit (fF) | Limit used |
| -- | -- | -- | -- | -- |
| SKY130 | 1.71999294 / 1.71421412 | 0.00577882 | 0.02719993 | 21.2% |
| GF180MCU | 1.26475238 / 1.25767921 | 0.00707317 | 0.02264752 | 31.2% |

Unfilled extractions also pass: their bias-coupling differences are 0.00494 fF
on SKY130 and 0.00625 fF on GF180MCU. The improvement therefore does not depend
on fill cancelling the imbalance. Output-to-ground differences after fill are
0.00086031 fF on SKY130 and 0.00119410 fF on GF180MCU. All 266 mirror
comparisons pass per PDK, together with DRC, LVS, matching and DC-drop checks.
The nominal cell area changes from 1536.67 to 1555.32 µm² on SKY130 and from
2261.26 to 2177.07 µm² on GF180MCU as the lowering solves the revised track and
via rooms. The layout and size-variant goldens record the intentional geometry
and pin changes.

The complete `//blocks/mirror_bank/...` and `//framework_tests/...` run passes
**152 tests: 41 bank tests and 111 framework tests**. This includes both
post-layout specifications, output-step and mismatch checks, electromigration,
matched and redundant cuts, shield checks, edit invariance and drawing goldens.
Both final layouts were rendered and inspected. Qualification is for the
parameter-file sizes; the historical width/length sweeps were not rerun.

Changed-file formatting, scoped lint and the picture editor's `check` pass. Both
bank tables render from the new outputs. Total output-to-bias coupling falls
from 9.532 to 8.579 fF on SKY130 and from 8.143 to 7.839 fF on GF180MCU. The
worst output-step bias kick is 4.161 / 5.205 mV on SKY130 / GF180MCU, against 8
/ 9 mV; the 0.2% recovery is 207.0 / 149.4 ns, against 295 / 210 ns. All 38
specification expectations remain met on each PDK before and after layout.

The first broad run was interrupted when the shared host ran out of memory and
killed Bazel. It was resumed from cache with a 4 GiB Java heap, two actions and
one test at a time. The final complete run uses the same limits:

```sh
timeout -k 60 -s INT 2400 bazel --host_jvm_args=-Xmx4g test --jobs=2 \
  --local_resources=cpu=2 --local_resources=memory=4096 \
  --local_test_jobs=1 --keep_going \
  //blocks/mirror_bank/... //framework_tests/...
```

Scratch trials were rejected rather than accommodated by new exceptions. Local
reference drain-to-gate ties failed SKY130 gate-wiring and voltage-drop checks;
swapping the bias and ground collector tracks retained a SKY130 output-to-ground
coupling mismatch. Moving the bias feeds to `m4` failed the drawn shield check
on intermediate pads. The adopted output crossing leaves the original reference
feed topology and shields intact. Trials, raw extractions and qualification logs
are retained separately in `scratch/mirror-bank-symmetry/`.

### Checks for omitted M4 capacitance

Focused controls exercise the actual GDS import and nominal extraction decks on
both PDKs. Isolated, unshielded M4/M2 rectangles give positive raw coupling;
mixed area differences recover exactly **22.068 / 20.238 aF/µm²** on SKY130 /
GF180MCU. Parallel M4 wires at 1 / 2 µm gaps give added-length slopes of
**59.7214 / 36.5647** and **49.3474 / 27.4151 aF/µm**, respectively, agreeing
with the installed fits. The import maps and overlap/fringe rules cover these
paths, including coupling to transistor gates.

In the actual unfilled bank, setting M4-related capacitance coefficients to zero
in temporary deck copies lowers the two bias couplings from 1.62390 / 1.61896 to
0.847745 / 0.847790 fF on SKY130, and from 1.19801 / 1.19176 to 0.696675 /
0.696855 fF on GF180MCU. Doubling them raises both couplings. This demonstrates
that M4 contributes materially. This diagnostic need not scale linearly: overlap
coefficients also set the fringe distribution's multiplier. Production decks are
unchanged.

A separate parser and dense capacitance-matrix reduction reproduce fresh filled
production bias couplings within **4e-9 fF**. The raw resistance overlays in
these runs contain no killed-node or replacement-capacitance records; the
comparison therefore ignores no such modifications. This checks written outputs
and floating-conductor reduction, not independent physical accuracy.

Matched old-M2/new-M4 comparisons also retain the improvement when the search
halo increases from 8 to 32 µm, corner fringe is enabled, or both are changed.
Across these four settings, the new bias imbalance is **0.00514–0.00707 fF**,
where the old crossing gives **0.03614–0.05210 fF**; every new comparison meets
the existing tolerance. Absolute capacitances are more model-sensitive: with
both controls, SKY130's new pair becomes 3.44525 / 3.43854 fF and GF180MCU's
2.39035 / 2.38473 fF. These settings are diagnostics, not adopted extraction
settings or circuit qualifications.

The evidence supports lower, better-balanced coupling in the pinned model and
rules out an identified missing-M4 path or processing zero as its explanation.
It does not establish absolute physical accuracy. Magic's finite search halo,
nearest-conductor blocking, geometric shielding and approximate fringe model
remain limitations; independent electrostatic calibration would be needed for
that claim. Controls, raw files and the matched sensitivity table are retained
in `scratch/mirror-bank-symmetry/m4-zero-controls/`.

## GF180MCU StrongARM energy remedy

The tail changes from 4 to **2 µm**, in the same two fingers, on GF180MCU.
Inputs, reset devices, dummy ratios, crossing styles and electrical requirements
are unchanged. The weaker tail trades decision time for lower clock loading and
energy; the timing budget has room for that trade.

| Extracted check | Three levels | Four tracks | Unchanged limit |
| -- | -- | -- | -- |
| Energy before sizing (pJ) | 1.90832 | 1.96977 | 1.8875 |
| Energy after sizing (pJ) | 1.76642 | 1.82352 | 1.8875 |
| Decision before sizing (ps) | 908.5 | 980.6 | 1500 |
| Decision after sizing (ps) | 970.2 | 1045.0 | 1500 |
| Area after sizing (µm²) | 292.23 | 301.36 | 321.25 |
| Threshold half-width after sizing (µV) | 3.125 | 12.5 | 150 |

These results include Ledare's rough diffusion-stress estimate using SKY130
coefficients and its estimate of uncovered diffusion resistance (up to 510 mΩ
per terminal here). GF180MCU's model cards disable their native layout-stress
coefficients; these estimates are not independently calibrated GF180MCU data.

All **34 normal GF180MCU tests pass**, including both specification checks, DRC,
LVS, symmetry, matching, electromigration, voltage and guideline checks. The
default's offset 3σ confidence bound is **19.75 mV** against 30 mV, with its
gradient checks passing. The four-track variant retains its existing unsimulated
mismatch and gradients; this change does not qualify that omitted coverage. No
exception is added or enlarged.

The integration run also passes all **193 tests** covering the GF180MCU checks,
shared StrongARM tests, DAC-comparator parent and framework tests. All six
affected drawing goldens are refreshed; their existing failure lists are
unchanged.

The four-track screen at 2.5 µm took 1.86869 pJ and 1017.1 ps. The selected 2 µm
tail gives more energy margin while retaining over 450 ps of timing room in both
layouts. Initial three-level screens at 3.5 and 3 µm took 1.87686 and 1.85191
pJ; a 3 µm tail with 1.8 µm input fingers took 1.78953 pJ, but the selected
change preserves the original input-pair dimensions. Sweep inputs, reports and
qualification logs are retained in `scratch/magic-upgrade/remedies`.

## SKY130 resistor-preamp bandwidth remedy

The input pair changes from 64/0.15 to **56/0.16 µm**, retaining 16 fingers; the
replica follows its finger geometry. The three load strips shorten from 5.38 to
**4.9 µm**. Bias current, tail ratio, output load, routing and all requirements
stay fixed. The normal schematic and extracted specs pass all 45 deterministic
PVT conditions, 15 mismatch conditions with 50 samples each, and gradients.

| Extracted measure after sizing | Result | Unchanged limit |
| -- | -: | -: |
| Bandwidth | 739.045 MHz, from 675.192 MHz | ≥ 732.113 MHz |
| Gain | 13.975 dB | ≥ 10 dB |
| Maximum supply current | 504.653 µA | ≤ 506.25 µA, tighter than the 507 µA budget |
| Recovery | 11.250 mV, from 5.536 mV | ≥ 5 mV |
| Offset 3σ, one-sided 95% bound | 13.001 mV | ≤ 15 mV |
| Area | 884.087 µm² | ≤ 1000 µm² |

All **135 block and framework tests pass**, including DRC, LVS, symmetry,
matching, electromigration, voltage, resistor-current and cut checks with the
retained listings. Both affected goldens are refreshed.

The bandwidth margin is 0.95%; current has 1.60 µA of room under its tighter
bound. Results include native SKY130 diffusion stress, the block's 206 floating
fill squares and Ledare's estimate of uncovered diffusion resistance (at most
3.8 mΩ per terminal). They do not establish independent physical calibration.

The minimum-length trims passed electrical screens but exceeded the existing
hot-carrier ratio listing. The selected pair exceeds minimum length; its
obsolete M1/M2 hot-carrier declines are removed under the unchanged check's
applicability rule. Its matching-size decline remains because 0.16 µm is below
the 0.30 µm guideline. No other listing or bound is enlarged. Normal reports,
GDS, extraction and check artifacts are retained separately in
`scratch/magic-upgrade/remedies/preamp-qualified`.

## SKY130 StrongARM history diagnostic

A separate probe binds the paired extracted circuit to its GDS and passing LVS
report and uses the public transient API, production loads, clock period and
stress policy. At fs/27 °C and CM = 0.8 VDD, both layouts give decisions
`+,+,+,-,-,-` for the continuous input sequence `+10,0,0,-10,0,0` mV. Zero-input
decisions retain the preceding sign through two cycles. At ss/−40 °C and the
same common mode, repeated alternating ±5 mV decisions keep their correct signs
but take up to **543.7 ps** (three levels) and **611.4 ps** (four tracks),
against the unchanged **500 ps** budget.

The decision signs agree at 400 and 800 steps per period, and the maximum
decision-time change between those settings is 3.07 ps. Output resets stay above
their required floor but retain about 0.8 mV below VDD. These two step sizes do
not establish numerical convergence or physical memory; only output nodes were
observed. They do reproduce history sensitivity and a separate ordinary-input
timing failure. A wider threshold bracket alone would not clear either timing
result. Native samples, requests and artifact snapshots are in
`scratch/magic-upgrade/remedies/strongarm-history/`.

### Bounded StrongARM sizing trials

Two screens retain the existing clock, load, reset floor and device fingers:

| Overrides from production SKY130 sizes (µm) | Extracted delay (ps) | Extracted energy (pJ) |
| -- | -: | -: |
| Output reset 1.2, tail 10, latch N 1.6 | 507.437 | 0.511423 |
| Both resets 1.2, tail 12, latch N 1.6 | 524.779 | 0.532568 |
| Unchanged limits | 500 | 0.50375 |

Both also exceed the energy budget before extraction. These screens include
ordinary and late-clock decisions, not the failing systematic-threshold scan, so
neither establishes a history remedy. No SKY130 StrongARM sizing change is
adopted. The unchanged timing, energy and threshold requirements need a more
substantial circuit/layout investigation. Reports and full physical-check
results are in `scratch/magic-upgrade/remedies/strongarm-sky-screen-absolute`.

## Bounded SKY130 double-tail sizing trials

The screens use the production sweep and unchanged spec conditions, limits,
dummy ratios and physical listings. Widths below are total µm per multiplier;
finger counts stay fixed. Other parameters retain their production values.

| Overrides from production | Extracted delay (ps) | Extracted energy (pJ) |
| -- | -: | -: |
| Switches 2.75 | 579.507 | 1.346920 |
| Tail 2 = 24 | 548.066 | 1.399063 |
| Switches 2.75, tail 2 = 24, input 3.5 | 528.362 | 1.297906 |
| Switches 2.75, tail 2 = 24, input 3, latch P = 6 | 655.620 | 1.201056 |
| Unchanged limits | 500 | 1.33 |

The third point clears energy but introduces a missing-dummy finding and a
clock-to-output capacitance mismatch. Its 3 µm tail fingers no longer share
diffusion with the 3.5 µm latch fingers. The final point restores equal finger
widths, but its smaller latch and changed layout are substantially slower; it
still has an electrical symmetry failure. Every point misses timing. No
production double-tail parameters or failure listings are changed. These screens
do not include the offset Monte Carlo or full threshold scan and do not qualify
any candidate. Inputs, layouts, extracted circuits and reports are retained
under `scratch/magic-upgrade/remedies/double-tail-*`.

The final equal-finger-width candidate was also screened through the authored
variant's own sweep and single-cut declarations. It takes **648.852 ps** and
**1.215188 pJ** after extraction, again passing energy but missing the 500 ps
timing requirement. This does not rescue the sibling layout. No further sizing
trial is adopted; the reports remain under
`scratch/magic-upgrade/remedies/double-tail-authored-final/`.

## Further comparator repair pass

The internal-node probe uses the paired production GDS/LVS/extraction and the
public `Simulation.probes` API. Saving internal nodes creates a separate request
from the production `cycles` measurement; their decision classifications agree.
Clock edges, 2 ns period, 5 fF output loads, stress policy and evaluation
windows remain unchanged. These are diagnostic measurements, not a replacement
for the failing production threshold planner.

At fs/27 °C, CM = 0.8 VDD and 800 steps per period, each layout retains the
preceding decision for two cycles at **both −0.25 and +0.25 mV**. In the
three-level layout's zero-input trace, the internal-node differential after a
positive decision decays from −547 µV at 120 ps before evaluation to −287 µV at
40 ps before it and −201 µV immediately before it. Opposite history reverses the
differential. At the bench's reset sample, the reset PMOS terminals are 158–167
µV above their net roots, while both remain about 3.5 mV below VDD. The residual
thus extends to the reset-device terminals; it is not confined to the
intervening extracted wire. This supports incomplete reset in the simulated
model, without establishing its physical cause. The original requests and native
samples are retained in `scratch/magic-upgrade/retry/internal-{0,quarter}`.

The ±0.25 mV sequences also retain the preceding sign at 1,600 steps per period
with both trapezoidal and Gear integration. Their internal reset differentials
differ by less than 0.12 µV between those methods at the first same-input cycle
after each opposite large input. This strengthens the simulated incomplete-reset
interpretation; it is not a convergence assessment of the full threshold scan or
independent physical validation. These tests keep the production transient
`reltol=1e-3`; nonlinear solver tolerances have not been refined. Refined
requests and traces are in `scratch/magic-upgrade/retry/internal-refined`.

A geometry trial applies three times minimum spacing between the tail and both
internal nets, targeting their 3.086 fF wiring couplings. Its GDS and extracted
SPICE are **byte-identical to production**: that routing spacing already holds,
and does not remove the capacitance. The full ordinary/late-clock screen still
finds 542.236 ps and 0.488907 pJ against 500 ps and 0.50375 pJ. A broader trial
also spacing the outputs cannot lower at their fixed native gate accesses; it
provides no electrical evidence. Both source changes are discarded. Stronger
reset devices would also enlarge their mandatory dummy switches and both clock
loads; the earlier sizing screens already exceed the energy budget. This pass
therefore stops StrongARM repair rather than adopting an ineffective spacing
statement or changing its scan protocol. Artifacts are retained in
`scratch/magic-upgrade/retry/strongarm-{spacing,tail-spacing}`.

Two further double-tail screens use the corresponding production sweep, its own
single-cut declarations, and unchanged `test_area`, `test_coupling`,
`test_decisions` and `test_late_clkb` conditions. Each uses one simulation
worker; together they share two CPUs and the existing Bazel server. Both drawn
layouts were inspected.

| Geometry experiment | Extracted delay (ps) | Extracted energy (pJ) | Area (µm²) |
| -- | -: | -: | -: |
| Authored layout: output trunks inward between the clock risers | 595.633 | 1.439061 | 151.069 |
| Picture layout: latch P 4 fingers, tail 2 16 fingers; original 7/28 µm widths | 643.646 | 1.427392 | 259.086 |
| Unchanged limits | 500 | 1.33 | 278.75 |

Compacting the authored output trunks shortens their feeds and both feedback
runs without removing the balancing crossing. Explicit output wiring capacitance
drops from approximately 6.46 to 5.88 fF per output, but each integrating node
rises from 6.43 to 6.86 fF, and clock coupling increases. The screen is slower
and spends more energy than production.

Refingering preserves the nominal total W/L and equal 1.75 µm latch/tail finger
widths, retaining shared diffusion and the dummy-switch construction. The
shorter fingers make a wider row: explicit output wiring capacitance rises from
approximately 6.45 to 8.2 fF, and the screen also fails the `clk` and `clkb`
coupling mirror comparisons. These capacitances exclude intrinsic MOS
capacitances; they are grouped from strictly parsed final extracted netlists.

Both screens pass DRC, LVS, electromigration and ordinary/late-clock decision
signs, but miss both timing and energy. Neither is advanced to mismatch,
gradient or full offset qualification. The layout edits are discarded, and no
parameter, requirement, intent or failure listing changes. This concludes the
bounded comparator repair pass; the successful bank, GF180 StrongARM and preamp
remedies above remain. Inputs, GDS, extracted circuits, physical reports and the
electrical results are retained in
`scratch/magic-upgrade/retry/double-tail-{compact,refinger}`.

After restoring the source tree, `bazel test //...` again reports **2,277
passing tests, two failing tests and two tests that cannot build**, the same
four SKY130 comparator checks. The new log is
`scratch/magic-upgrade/retry/final-all-tests.log`.

## Historical paired qualification before requirement relaxation

The broad check before the layout remedy had **2,272 passing tests, seven
failing electrical tests and two tests that cannot build**. It reproduced the
same failing tests and unavailable SKY130 StrongARM qualifications as the
Magic-only candidate. The initial run also caught a stale generated coverage
document and the primitive GDS's timestamp-only fingerprint change; both are
corrected and their checks pass, preserving every library finding and marker
expectation. Requirements and known-failure listings stay unchanged.

| Fixed layout / check | Paired result | Unchanged limit |
| -- | -- | -- |
| SKY130 resistor preamp, bandwidth | 675.192 MHz; nine of 45 conditions fail | 732.113 MHz |
| GF180MCU StrongARM, energy | 1.90832 pJ | 1.8875 pJ |
| GF180MCU four-track StrongARM, energy | 1.96977 pJ | 1.8875 pJ |
| SKY130 double tail, energy | 1.40787 pJ | 1.33 pJ |
| SKY130 authored double tail, energy | 1.42166 pJ | 1.33 pJ |
| SKY130 mirror bank, coupling before remedy | 2.193 / 2.144 fF; cleared by the `m4` crossing above | Existing mirror-symmetry tolerance |
| GF180MCU mirror bank, coupling before remedy | 1.427 / 1.391 fF; cleared by the `m4` crossing above | Existing mirror-symmetry tolerance |

The preamp's minimum recovery remains passing at **5.536 mV**, against 5 mV.
Both SKY130 StrongARM planners abort because a threshold scan has no resolved
negative-to-positive transition. Their old report files are explicitly excluded
from the paired artifact copy; complete post-layout qualification is
unavailable. The failed plans and their input/output traces are retained
separately.

The paired GF180MCU energy values are higher than the Magic-only values despite
lower total parasitic capacitance. A total-capacitance comparison cannot predict
the effect of changes to individual couplings on a switching circuit. The
previous numerical-refinement probes below used the old coefficients; they do
not qualify the paired energy values or clear their failures. No additional
numerical-refinement result for the paired inputs is claimed.

The renderer writes **58 of the baseline's 62 tables**, with both StrongARM
variants' qualification and sign-off launchers excluded. Of those available
tables, **22 differ from baseline** and **22 differ from the Magic-only
candidate**. Their schematic-result cells are unchanged at rendered precision.
The subset is explicitly incomplete and does not qualify the excluded blocks.
Full lint (`bazel build --config=lint //...`), changed-file formatting and
`git diff --check` pass.

At this stage the remaining failures were held to the original requirements; no
new failure was listed, no requirement relaxed, and no coefficient halved
locally to restore old outputs. The user subsequently authorized the comparator
relaxation described at the start of this report.

Use the pinned Bazel through bazelisk, with one bounded invocation at a time:

```sh
timeout -k 60 -s INT 3600 bazel test --jobs=2 \
  --local_resources=cpu=2 --local_resources=memory=4096 \
  --local_test_jobs=1 --keep_going //...
```

### Historical repository check after the sizing and layout remedies

The November 18 rerun of `bazel test //...`, with a 4 GiB Java heap, two
actions, two CPUs, a 4 GiB local action-memory budget and one test at a time,
reports **2,277 passing tests, two failing tests and two tests that cannot
build**. The failing tests are the two unchanged SKY130 double-tail post-layout
energy checks. The unavailable tests are the two SKY130 StrongARM post-layout
checks, whose threshold planners still cannot bracket a transition. There are no
other test failures in this run. The two comparator families' timing regressions
remain as documented above.

The preamp remedy separately passes all 135 block/framework checks and scoped
lint and formatting. The GF180MCU remedy passes its 193-test integration run and
scoped lint. The initial stale preamp diagnostic expected 7.112 µm from an
intentionally invalid long-bias variant; its new geometry gives 6.862 µm. The
test still requires rejection against the unchanged 6 µm tap-distance limit. No
extra worktree or cache purge was used. Raw logs are retained in
`scratch/magic-upgrade/remedies/`.

That run did not qualify the remaining comparator failures. The successful bank,
GF180MCU StrongARM and preamp remedies did not qualify those omitted results;
the later authorized clock remedy is evaluated separately above.

## Initial Magic-only investigation (old PDKs)

Everything in this section used the previous PDK pins, held fixed while Magic
changed. Its simulation results and sizing trials are diagnostic history, not
results for the paired candidate above.

### Versions and controls

The baseline is Ledare at commit `ebb376961`, with Magic 8.3.685 and its
thirteen local patches. The Magic-only candidate is
[8.3.703](https://github.com/RTimothyEdwards/magic/releases/tag/8.3.703), peeled
commit `2c6d97b2f21003fa1778d5658eb02b32724399ab`, source archive SHA256
`ea97ea4bd1e9cde85098a37edca469e5c60cb2eb2121b60498767202b4f33123`. Both PDK
pins, device parameters, requirements, loads and simulation conditions stay
fixed. All 59 block/variant/PDK GDS outputs are byte-identical between the
baseline and candidate, including fill.

Baseline validation passed all 2,276 tests and rendered all 62 sign-off,
qualification and area tables before changing the Magic pin. Baseline GDS,
schematic and extracted SPICE, reports and rendered tables were retained outside
Bazel's output tree in `scratch/magic-upgrade/baseline`. Candidate logs and
comparisons are under `scratch/magic-upgrade/candidate`; these local
investigation artifacts are ignored by Git.

Builds use the pinned Bazel, one invocation at a time, with six actions, a 16
GiB local memory budget and at most four concurrent tests. A separate diagnostic
sizing sweep uses one variant and two simulation workers. No additional Bazel
worktrees were created, and no cache was expunged to force a rerun.

### Patch reconciliation

| Patch | Candidate treatment |
| -- | -- |
| `deterministic_extraction.patch` | Remove: upstream covers ordinary, hierarchical and array coupling order, ext2spice traversal, high-degree triangle selection and device ordering. |
| `extresist_capacitance.patch` | Reduce to the remaining double division by `cscale` in `ResPrintExtNode`. Upstream supplies substrate/coupling conservation, retained-node compensation and killed-node remapping. |
| `extresist_resistor_heads.patch` | Retain; rebase the command enum while preserving upstream `RES_PRUNE`. |
| `extract_sideoverlap_distance.patch` | Retain; scale `ec_offset` as a float, matching upstream's changed field type. Passing its storage to `DBScaleValue` would interpret float bits as an integer during grid rescaling. |
| Other nine patches | Retain: mask hints, small values, passive device nets, fractional driver W/L, port geometry, tied terminals and terminal areas, diode perimeter and width bias still lack upstream counterparts. |

The upstream determinism counterparts are
[48d0ea2a](https://github.com/RTimothyEdwards/magic/commit/48d0ea2aa2f943cc2736650b8c6205cee2e2e076),
[f15b6cf0](https://github.com/RTimothyEdwards/magic/commit/f15b6cf08f02f7eb19137f6d48080623a10f74a4)
and
[187205b3](https://github.com/RTimothyEdwards/magic/commit/187205b325a859f81915d24cd575514d55d9984f).
They use geometry and stable node creation sequence where the local patch used
names, so identical ordering across versions is not an acceptance criterion.

The old capacitance patch's `KILLED` bit conflicts with upstream's `NODERECORD`,
and its forwarding fields no longer exist. Its obsolete implementation is
removed rather than transplanted. Resistor heads still provide `rd_devptr` to
the tied-terminal patch, and precede the width-bias patch.

The overlay follows upstream's direct-allocation defaults and removes the
deleted `CalmaWriteZ.c` source. GDS writing now shares `CalmaWrite.c`.

### Reduction and capacitance changes

Ledare explicitly sets `extresist prune 0`, retaining `mindelay 0` and
`minres 1` milliohm. This disables the new default 1% approximate pruning.
[0d182b60](https://github.com/RTimothyEdwards/magic/commit/0d182b60425199266ebd13527de114d7be207e3d)
also introduces star-mesh reduction, which still operates: it preserves DC
resistance at retained terminals within arithmetic precision, but redistributes
eliminated nodes' capacitance. DC equivalence and capacitance conservation do
not establish equivalent transient behavior.

[9fd4ee57](https://github.com/RTimothyEdwards/magic/commit/9fd4ee57) removes an
extra halving during micron-unit sidewall finalization. Both pinned tech files
use micron units, so ordinary same-plane sidewall coupling doubles.
[fc5daa9e](https://github.com/RTimothyEdwards/magic/commit/fc5daa9e) also
preserves fractional offsets; the complete upgrade's coupling ratio is
spacing-dependent where offsets were previously rounded.

Parallel-wire characterizations on both PDKs check two lengths, two spacings and
both orientations against the current engine/tech-file formula. At a 1 µm gap,
the added M1 coupling is 35.2 aF/µm on SKY130 and 42.7793 aF/µm on GF180MCU.
These check implementation against the pinned coefficients; **they are not
independent physical calibration**. GF180's negative offset is included.
Existing MOS fringe exclusions cannot calibrate ordinary wire coupling, and
capacitance conservation can pass when both extraction paths share a wrong
magnitude.

No PDK coefficient is halved to preserve old simulation results. Upstream
retracted its earlier normalization analysis; coefficient adjustments need
independent evidence under Ledare's extraction-calibration decision.

The intended upstream transition also includes recalculated tech-file
coefficients. The
[IHP follow-up](https://github.com/IHP-GmbH/IHP-Open-PDK/pull/1328) explicitly
requires updating Magic and the PDK together: the old engine's extra halving
partly masked overestimated coefficients from insufficient FasterCap mesh
resolution. On November 4, upstream also published
[open_pdks bb8c82ec](https://github.com/RTimothyEdwards/open_pdks/commit/bb8c82ecc7a9750faabeea98d5ca13e76e4ae744),
recomputing all capacitance corners for both SKY130 and GF180MCU and splitting
the tech files into included sections. This companion update was missed in the
initial audit; neither pinned PDK in this candidate includes it.

The new nominal M1 coefficient/offset pairs are `45.560 / 0.268` for SKY130 and
`33.896 / 0.034` for GF180MCU, versus this candidate's `44 / 0.25` and
`40.512 / -0.053`. SKY130's local-interconnect pair also changes from
`25.5 / 0.14` to `18.194 / 0.038`. These are revised fits, not a uniform halving
that would cancel the engine change. The fixed-PDK tests below establish the
Magic-only upgrade's effect; they do not qualify the intended engine/PDK pair or
establish that the increased capacitances are physically correct. Qualify the
companion PDK changes before using the scratch sizing trials as a remedy. No
extraction or circuit qualification with those new coefficients is claimed here.

### Fixed-layout electrical comparison

The comparison finds unchanged device counts, model parameters, terminal-net
identity and connectivity in all 59 extractions. MOSFETs are matched by model
and recorded geometry. Passives without geometry marks, including CDAC
capacitors, are matched by instance name: their physical correspondence and
terminal-resistance comparison assume stable instance ordering. This comparison
does not independently establish that correspondence. Internal resistor-node
numbers are not treated as identities. DC comparison solves the resistor
conductance matrix between every pair of observable terminals and ports, rather
than summing mesh resistor values. The largest absolute terminal-resistance
change is **0.0973025 Ω**, on SKY130's buck stage. Some changes exceed 1
milliohm plus 0.1%; the networks are not bit-for-bit electrically identical.

The following totals count extracted parasitic capacitors only, excluding
intrinsic device capacitance and external bench loads:

| Fixed layout | Baseline parasitic C (fF) | Candidate parasitic C (fF) |
| -- | -- | -- |
| SKY130 inverter | 3.98946 | 5.04802 |
| SKY130 StrongARM | 30.2645 | 39.9105 |
| SKY130 resistor preamp | 81.1283 | 114.326 |
| GF180MCU CDAC | 167.933 | 262.337 |

The largest relative total increase is 56.2%, on GF180MCU's CDAC. This magnitude
change is material even where the present block tests still pass.

### Qualification failures and diagnostics

The full candidate check finishes with **2,272 passing tests, seven failing
tests and two tests that cannot build**. The two build failures are the SKY130
StrongARM post-layout planners. All 113 framework/Magic tests pass after the
native harness's final style changes, and `bazel build --config=lint //...`
passes. The existing requirements, tolerances and known-failure listings stay
unchanged.

The table renderer builds and writes 58 of the baseline's 62 tables when both
StrongARM variants' qualification and sign-off launchers are excluded. Those
four depend on the aborting planners. Of the 58 available tables, 22 change; the
complete candidate render cannot succeed. The subset is explicitly incomplete,
and does not qualify the excluded blocks.

The SKY130 resistor preamp's worst bandwidth falls from **745.726 MHz to 674.299
MHz**, against **732.113 MHz**; nine of 45 conditions fail. The worst is sf, 125
°C, 1.62 V. Recovery still passes, but its minimum falls from 12.773 mV to 5.420
mV against 5 mV.

A diagnostic extraction with the candidate engine and half the sidewall
coefficients restores bandwidth to **745.725 MHz** at the worst corner. The
requirement, circuit, geometry, load, resistance settings and simulator stay
fixed. The diagnostic is explicitly unverified and changes no production PDK
file. It isolates sidewall normalization as the bandwidth cause; it does not
justify adopting those diagnostic coefficients.

Both SKY130 StrongARM layouts also fail the 500 ps decision-time limit. With the
ordinary alternating ±5 mV inputs at ss, −40 °C, CM = 0.8 VDD:

| Fixed layout | Baseline (ps) | Candidate (ps) | Candidate with half-sidewall diagnostic (ps) |
| -- | -- | -- | -- |
| Default StrongARM | 420.05 | 546.45 | 422.08 |
| Four-track StrongARM | 457.08 | 619.77 | 455.88 |

Refining the candidate to 800 and 1,600 steps per period and Gear at 1,600
confirms the timing failures: the default takes 547.73 ps with refined
trapezoidal integration and 547.93 ps with Gear; the four-track layout takes
620.57 and 620.77 ps. All four ordinary decisions retain their correct signs.
The selected-case timing result is not a near-threshold classification artifact
or a qualification of every waveform.

The four-track threshold planner separately aborts during its fine scan. All 30
coarse scans resolve both signs; five fine scans at CM = 0.8 VDD lose every
negative decision. At fs, 27 °C, the same zero differential input gives −1.7916
V output difference in the coarse sequence and +1.7914 V in the fine sequence.
Their warm-up and preceding-input histories differ. A bracket from one sequence
cannot be assumed to bracket the other. The existing listing for threshold
half-width does not waive an absent bracket or a timing failure. Widening a
search alone would not clear these qualification failures.

The default SKY130 layout's threshold planner also aborts with the same
missing-transition error in the full run. The detailed coarse/fine history case
above is the four-track layout's.

The remaining failing tests expose these additional deltas:

| Fixed layout | Baseline | Candidate | Unchanged limit |
| -- | -- | -- | -- |
| GF180MCU StrongARM, energy | 1.74359 pJ | 1.89138 pJ | 1.8875 pJ |
| GF180MCU four-track StrongARM, energy | 1.76708 pJ | 1.93543 pJ | 1.8875 pJ |
| SKY130 double tail, energy | 1.30693 pJ | 1.41646 pJ | 1.33 pJ |
| SKY130 authored double tail, energy | 1.31325 pJ | 1.42942 pJ | 1.33 pJ |
| SKY130 mirror bank, `ibias`–`outa` / `ibias`–`outb` coupling | 1.81553 / 1.78756 fF | 2.29359 / 2.24317 fF | Existing mirror-symmetry tolerance |
| GF180MCU mirror bank, same couplings | 1.15376 / 1.13371 fF | 1.46587 / 1.43138 fF | Existing mirror-symmetry tolerance |

The energy probes reproduce each reported worst corner: ff, 125 °C, CM = 0.8 VDD
for the GF180 StrongARMs; sf, 125 °C, 1.95 V, CM = 0.5 VDD for the SKY130 double
tails. They retain the block's recorded diffusion-stress policy. With
half-sidewall diagnostic coefficients, the energies return to 1.74002 / 1.76200
pJ on GF180 and 1.30706 / 1.31339 pJ on SKY130. The mirror bank's diagnostic
couplings return exactly to baseline on SKY130 and within 0.004 fF on GF180,
where fractional offsets also changed. This identifies the normalization change
as the main cause in these cases; it does not establish independent physical
calibration.

The default GF180 StrongARM's 0.2% energy failure is numerically marginal. At
800 and 1,600 steps per period it measures 1.88673 and 1.88539 pJ, and Gear at
1,600 gives 1.88517 pJ, within the budget. The four-track version still fails
after refinement: 1.92964 pJ with trapezoidal integration and 1.92940 pJ with
Gear. These selected-case probes do not replace full qualification at any
proposed new simulation setting; production bench settings stay fixed. The
SKY130 double tails already list a decision-time shortfall; their new energy
failures are separate and remain unlisted.

### Scratch preamplifier sizing trials

Two exploratory SKY130 variants run through the block's sweep with all spec
tests and unchanged requirements, using one variant and two simulation workers
at a time. Both retain three load strips; all unspecified parameters retain
their production values. These trials change geometry and are separate from the
59 fixed-layout comparisons above. Their inputs, reports, layouts and netlists
remain in `scratch/magic-upgrade/preamp-trims-absolute`.

| Scratch parameters | Worst extracted bandwidth (MHz) | Maximum supply current (µA) | Minimum gain (dB) | Offset 3σ confidence bound (mV) | Area (µm²) |
| -- | -- | -- | -- | -- | -- |
| `load_length { um: 4.8 }` | 733.826 | 504.654 | 13.544 | 12.839 | 910.977 |
| `input { w { um: 56 } } load_length { um: 5.0 }` | 747.753 | 505.138 | 13.692 | 13.568 | 885.588 |

Both pass every schematic and extracted spec expectation, DRC and LVS, with no
mirror mismatches or sign-off execution errors. Minimum recovery is 11.252 and
11.536 mV against 5 mV. The bandwidth limit remains 732.113 MHz, and the tighter
current-ratio bound remains 506.25 µA. The first trial has only 0.23% bandwidth
margin; current margins are 0.32% and 0.22%, respectively.

The sweep reports raw checks without the block's known-violation listings. Each
trial still has four matching findings and four voltage findings; passing its
specs does not establish full physical qualification. A proposed sizing change
needs separate review of those findings and normal block qualification. Neither
trial changes production parameters or clears the other blocks' upgrade
failures.

### Regression coverage

The retained regression suite checks capacitance conservation per net pair, wire
resistance, passive terminal networks, modeled resistor heads, tied terminals,
diffusion ownership, device dimensions, small capacitors and both PDKs'
extraction rules. New focused coverage adds:

- `check_test_*`: physical capacitance invariance at `cscale 7`, including
  retained ports and a killed internal net; port-node geometry before
  simplification, combining negative compensation with original capacitance.
- `extraction_rules_test_sky130A`: fringe cutoff and convex/concave corners
  after changing the extraction grid with the technology already loaded.
- `extraction_rules_test_*`: ordinary parallel-wire coupling with length,
  spacing and orientation variation, explicitly an engine characterization.
- `magic_coupling_test_*`: raw `.ext` and flat/hierarchical SPICE bytes across
  three fresh processes; assertions require unequal capacitors with duplicate
  hierarchical endpoint names and a retained 3×2 AREF with array interactions.
- `framework_tests:extraction_determinism_test_*`: eight fresh-process StrongARM
  extractions per PDK, comparing retained files without sorting or renaming
  them. Production extraction fixes `TZ=UTC` in varying caller zones.
- `third_party/magic:resis_determinism_test`: actual production objects for
  degree-ten competing triangles, loops, pending parallel resistors,
  first-resistor retention, graph consistency and device comparator ties. Stable
  node addresses with different adjacency orders distinguish the intended
  algorithm from pointer-hash selection.
- `third_party/magic:magic_drc_test`: direct top-cell and child mask-hint
  retention, including clipped flattening, alongside clean/dirty DRC.

These cases support removal of the local determinism implementation. They are
finite regression coverage, not proof for arbitrary hierarchical layouts or all
possible upstream extraction defects. The existing narrow-driver fixture does
not independently test fractional W/L driver selection while the passive
fallback is present. Independent physical sidewall calibration remains absent.
