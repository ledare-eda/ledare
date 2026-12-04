<!--
SPDX-FileCopyrightText: Lumiary AB
SPDX-License-Identifier: Apache-2.0
-->

# Proposal: branch-wise residual refinement for KLU linear solves

Status: measurement study and opt-in prototype on 2026-12-04, stacked on `main`
after PR #91 (`6ad8c462ce37de03a34ff547e1f6125d512c6c9b`, which removed
ngspice's transient operating-point fallback). The prototype lives in
[`third_party/ngspice/klu_refine.patch`](../../third_party/ngspice/klu_refine.patch)
and is **off by default** (`klu_refine=off`). Neither compiled decks nor
`ledare/sim` nor any block, bench, limit, or golden is changed; the adoption
decision follows this study.

An independent review on 2026-12-04 confirmed the study's main measurements and
found defects in the prototype that must be fixed before it is adopted. They are
listed under [Review of this study](#review-of-this-study), which also corrects
some statements below.

## The question

Does ngspice's double-precision cancellation error on nets with no DC path
matter in realistic extracted circuits, and if it does, does correcting it
inside the linear solve work?

When a floating or weakly held net contains low-resistance wire branches or
MOSFET/diode internal series conductances `G` alongside tiny off-device
conductances `g` (typically `gmin = 1e-12` S), forming `G + g` in one double
inside the nodal matrix discards `g`'s low bits. In a linear solve that shifts
the net's common-mode voltage; inside Newton iteration the rounding flips from
step to step and prevents convergence. After PR #91 merged on `main`, such
operating points fail honestly instead of silently returning the end of a 10 µs
transient fallback.

## What was built

An opt-in patch,
[`third_party/ngspice/klu_refine.patch`](../../third_party/ngspice/klu_refine.patch)
(21 files, 2,649 lines, BSD-3-Clause for the new `src/maths/ni/niklurefine.c`,
no LGPL SuiteSparse files touched), documented in
[`third_party/ngspice/README.md`](../../third_party/ngspice/README.md#patches)
and regressed by
[`third_party/ngspice/klu_refine_test.py`](../../third_party/ngspice/klu_refine_test.py).
It adds `.options klu_refine=<mode>` with four modes (`off`, `measure`, `apply`,
`measure_solve`; default `off`):

1. **Off (`klu_refine=off`, default):** `CKTload`, the device loaders, `NIiter`,
   `CKTop`, `DCtrCurv`, and `DCtran` execute the unmodified code path with
   identical results and no diagnostic output.
2. **Device/ohmic split and load-order finding:**
   - **What stock loads after resistors.** In ngspice 47, `RES` is loaded at
     device-table index 42. Built-in devices after `RES` are `soi3`, `sw`,
     `tra`, `txl`, `vbic`, `vccs`, `vcvs`, `vsrc`, and `vdmos` (plus XSPICE and
     OSDI). Neither pinned PDK model tree (`gf180mcuD`, `sky130A`) uses any
     post-`RES` device type. Ledare's netlister emits only `vsrc` (`V`), `vcvs`
     (`E`), and `vccs` (`G`). `V` and `E` touch only private `SP_CURRENT`
     rows/columns, disjoint from `RES`, so deferring `RES` changes zero bits for
     them. `G` (`vccs`) stamps `(V, V)` entries and can in principle reorder a
     three-way floating-point sum on a shared node; zero `blocks/**/*.bench`
     decks use `VCCS`, and a direct three-way `VCCS` check showed `0.0` V
     difference between `measure` and `off`.
   - **Internal MOSFET/diode ohmic resistors (measured discovery).** Deferring
     `RESload` alone is **not sufficient** for realistic transistor circuits.
     BSIM4 (`bsim4`, `bsim4v5`, `bsim4v6`, `bsim4v7`), BSIM3 (`bsim3`,
     `bsim3v32`), and Diode (`dio`) stamp their own linear ohmic series
     conductances (`gdpr`/`gspr` from `rsh * nrd`/`nrs`, typically ~1 Ω in
     `gf180mcuD` and ~0.1–0.3 Ω in `sky130A`, plus `geltd` and `rbodyMod`
     resistors) directly onto internal `#drain`/`#source`/`#gate`/`#body`
     diagonals alongside `gmin = 1e-12` S. Even with all external wire resistors
     raised to `1 kΩ`, 2 of 5 floating-net codes on a downstream gain-control
     block still failed on plain KLU, and a two-PMOS test circuit with
     `R = 1 kΩ` and `nrd = 0.2` still erred by `−94.0 µV` (M2). The patch
     therefore defers both `RES` and these linear device-internal ohmic branches
     during the device load, snapshots the clean device CSC array `A_dev`, and
     then stamps the deferred branches and `RES` into `KLUmatrixAx`. On private
     internal diagonals it restores the exact stock IEEE-754 sum
     (`CKTkluRefineSetExact`), so `measure` mode is bit-for-bit identical
     (`0.000e+00`) to `main` even on fragile boundary operating points. `rshunt`
     and `.nodeset`/`.ic` row overrides are mirrored into `A_dev`.
3. **Branch-wise residual and restarted GMRES:** After `SMPsolve` under KLU,
   `NIkluRefineSolve` evaluates
   `r = b - A_dev * x - diag(CKTdiagGmin) * x - sum_e G_e * (x_a - x_b)` over
   all `RES` and deferred device-internal ohmic branches, computing each branch
   current once and adding it with opposite signs to its two rows so the sum
   over any net cancels identically. Left-preconditioned restarted GMRES
   (`M = 32`, up to 6 outer cycles, twice-is-enough MGS, KLU's existing LU as
   preconditioner, current equations scaled by `vntol/abstol`) iterates until
   the update is below `1e-4 * (reltol * |x| + tol)`. `measure` leaves `CKTrhs`
   per-analysis summaries (`klu_refine: ...`) to stderr; `apply` writes the
   corrected vector back into `CKTrhs` on every real KLU Newton iteration (`op`,
   `dc`, `tran`).

All measurements below were collected on Linux x86_64 against the built ngspice
binary and an exact pre-patch PR #91 baseline binary (`ng91`). Repo-only
reproduction scripts live in
[`third_party/ngspice/klu_refine_study.py`](../../third_party/ngspice/klu_refine_study.py)
(`bazel run //third_party/ngspice:klu_refine_study -- m1|m3|m6`). Scripts
touching the private downstream 12-bit SAR ADC decks ran outside the repository
in ignored `scratch/study/`, and downstream circuits and nodes are described
generically below without netlists, deck text, device sizes, or private net
names.

______________________________________________________________________

## Measurements

### M1: Instrument against known exact answers

Produced by `bazel run //third_party/ngspice:klu_refine_study -- m1` (and
`scratch/study/m1_known_answers.py`, verified against `ng91`). All cases use
`reltol = 1e-6`, `vntol = 1e-6`.

#### Linear floating chains (`3.3 V` through `500 GΩ`, exact answer `3.3 V`)

| Wire R | Segs | SPARSE err | KLU `off` err | `measure` `max_dv` | `measure` == `ng91` | `measure` over tol | `apply` err | `apply` GMRES steps (3 iters) |
| -- | -: | -: | -: | -: | -- | -: | -: | -: |
| 1 mΩ | 1 | −74.77 mV | +2.640 mV | 2.640 mV | bit-exact | 2 / 2 | 0.000 V | 6 |
| 1 mΩ | 5 | −244.5 mV | +2.640 mV | 2.640 mV | bit-exact | 6 / 6 | 0.000 V | 6 |
| 10 mΩ | 1 | −6.144 mV | +2.640 mV | 2.640 mV | bit-exact | 2 / 2 | 0.000 V | 3 |
| 0.1 Ω | 1 | −0.293 mV | −1.026 mV | 1.026 mV | bit-exact | 2 / 2 | 0.000 V | 6 |
| 1 Ω | 1 | +73.00 µV | +73.00 µV | 73.00 µV | bit-exact | 2 / 2 | 0.000 V | 3 |
| 16 Ω | 1 | +4.307 µV | +4.307 µV | 4.307 µV | bit-exact | 2 / 2 | 0.000 V | 6 |
| 100 Ω | 1 | −1.418 µV | −2.106 µV | 2.106 µV | bit-exact | 0 / 2 | 0.000 V | 3 |

#### Floating resistor meshes (`1 TΩ` to `3.3 V`, `4 TΩ` to `0`, exact common-mode `2.64 V`)

| Mesh | Wire R | Spread | KLU `off` err (far corner) | `measure` `max_dv` | `measure` == `ng91` | Over tol | `apply` err (near / mid / far) | `apply` GMRES steps (3 iters) |
| -- | -- | -: | -: | -: | -- | -: | -- | -: |
| 10×10 | 1 mΩ | 1× | −2.176 V | 2.176 V | bit-exact | 100 / 100 | −1.3 / −2.2 / −3.1 fV | 9 |
| 30×30 | 1 mΩ | 1× | −2.803 V | 2.803 V | bit-exact | 900 / 900 | −2.2 / −3.1 / −4.0 fV | 9 |
| 30×30 | 10 mΩ | 1× | −5.342 V | 5.342 V | bit-exact | 900 / 900 | +5.8 / −9.3 / −23.1 fV | 9 |
| 30×30 | 1 Ω | 1× | +23.90 mV | 23.90 mV | bit-exact | 900 / 900 | +0.58 / −0.89 / −2.33 pV\* | 9 |
| 30×30 | 1 mΩ | 100× | −2.599 V | 2.599 V | bit-exact | 900 / 900 | +1.8 / −6.2 / −13.3 fV | 12 |

\*For the `30×30` `1 Ω` mesh, the `0.66 pA` physical divider current across the
~4.4 Ω corner-to-corner sheet resistance produces an exact physical IR drop of
`~2.9 pV` between the near (`+0.58 pV`) and far (`−2.33 pV`) corners relative to
`2.64 V`.

### M2: Independent transistor cross-checks

Produced by `scratch/study/m2_crosscheck.py` (`reltol = 1e-6`).

1. **Two off series `gf180mcuD` PMOS with 5 wire segments between them** (14
   runs: wire `R` in `{1 mΩ, 10 mΩ, 0.1 Ω, 1 Ω, 16 Ω, 100 Ω, 1 kΩ}` × `nrd` in
   `{0, 0.2}`):
   - Plain KLU fails to converge for all `R <= 0.1 Ω` (both `nrd=0` and
     `nrd=0.2`). Where it converges at `nrd=0`, error relative to
     `R=1 kΩ, nrd=0` plain KLU is `−45.8 µV` at `1 Ω`, `−4.34 µV` at `16 Ω`,
     `+1.71 µV` at `100 Ω`. With `nrd=0.2`, plain KLU errs by `−333.7 µV` at
     `1 Ω`, `+33.0 µV` at `16 Ω`, `−54.1 µV` at `100 Ω`, and `−94.0 µV` even at
     `1 kΩ` (pure BSIM4 internal diffusion-resistance cancellation).
   - `apply` converges by `direct` Newton in 7 iterations on all 14 rows to the
     same voltage (`−181.7 nV` from `R=1 kΩ, nrd=0` plain KLU, which itself
     carries `+181.7 nV` plain rounding error).
2. **Downstream gain-control block (5 floating-net codes):**
   - Raising floating-net wire resistors to `1 kΩ` alone still leaves 2 of the 5
     codes failing on plain KLU (`ng91`), confirming BSIM4 internal
     `gdpr`/`gspr` cancellation is sufficient by itself to break convergence.
   - Raising floating-net wire resistors to `1 kΩ` *and* setting `nrd=nrs=0` on
     the floating-net transistors makes plain KLU converge on all 5 codes and
     agree with `apply` on the unmodified extracted netlist to `1.8 nV – 370 nV`
     on every floating peak node (where plain KLU either failed or was up to
     `73.6 mV` off).
3. **Downstream gain-control block (303-capacitor extraction, 120 °C,
   direct-converged on `ng91`):**
   - On an operating point that converged by `direct` Newton on `ng91`, plain
     KLU reported the off-bank supply current as `−48.868 pA` (wrong sign;
     `80.1 pA` error). `apply` on the unmodified netlist reports `+31.2132 pA`,
     matching the well-conditioned (`R=1 kΩ, nrd=nrs=0`) control (`+31.2132 pA`)
     to all 6 significant figures.

### M3: This repository's post-layout and sign-off simulations (`measure` mode)

Measured across every built post-layout and sign-off (`electromigration`,
`hot_carriers`, `symmetry`) `SessionRequest` in `bazel-bin/blocks/` on both PDKs
(`gf180mcuD` and `sky130A`), deduplicated by `(pdk, sha256)`:

- **Nominal corpus** (`scratch/study/m3_repo_blocks.py`, 1,090.3 s; reproducible
  via `bazel run //third_party/ngspice:klu_refine_study -- m3`): `5,746` unique
  requests (`6,674` total), `0` timeouts, `0` aborts.
- **Mismatch corpus** (`scratch/study/m3_repo_mismatch.py`, 400.8 s;
  reproducible via `klu_refine_study -- m3 --mismatch-only`): `807` unique
  requests (`827` total), `0` timeouts, `0` aborts.

#### Overall error distribution (`measure` mode)

| Corpus | Requests (unique / total) | OP / `tranop` solves | OP over tol | OP `max_dv` p50 / p90 / p95 / p99 / p99.9 / max | DC points (over tol, `max_dv`) | Tran steps (over tol, `max_dv`) |
| -- | -: | -: | -: | -- | -- | -- |
| Nominal | 5,746 / 6,674 | 27,787 | 34 | 54.0 pV / 39.6 nV / 3.83 µV / 56.8 µV / 89.9 µV / 210.3 µV | 309,620 (0, 590 nV) | 12,011,945 (0, 10.1 nV) |
| Mismatch | 807 / 827 | 23,872 | 0 | 0.22 fV / 0.16 nV / 0.32 nV / 25.7 µV / 75.2 µV / 111.9 µV | 35,280 (0, 0.27 nV) | 10,431,200 (0, 0.30 nV) |
| **Total** | **6,553 / 7,501** | **51,659** | **34** | max **210.3 µV** | **344,900 (0)** | **22,443,145 (0)** |

#### Top repo blocks by OP `max_dv` and every block exceeding tolerance (nominal)

| Block | PDK | Suite | Analysis `reltol` | OPs (over tol) | Max OP `max_dv` | Max `dv / tol` | Net kind |
| -- | -- | -- | -: | -: | -: | -: | -- |
| `double_tail` | `sky130A` | `postlayout` | `1e-3` | 308 (0) | 210.3 µV | 0.231× | floating tail (`tranop`) |
| `strongarm` | `sky130A` | `postlayout` | `1e-3` | 384 (0) | 144.6 µV | 0.216× | floating tail (`tranop`) |
| `strongarm_four_tracks` | `sky130A` | `postlayout` | `1e-3` | 320 (0) | 90.4 µV | 0.157× | floating tail (`tranop`) |
| `double_tail_procedural` | `sky130A` | `postlayout` | `1e-3` | 244 (0) | 89.9 µV | 0.152× | floating tail (`tranop`) |
| `double_tail` | `gf180mcuD` | `postlayout` | `1e-3` | 308 (0) | 10.0 µV | 0.006× | floating tail (`tranop`) |
| `strongarm` | `gf180mcuD` | `postlayout` | `1e-3` | 384 (0) | 7.62 µV | 0.007× | floating tail (`tranop`) |
| `ota_low_offset` | `sky130A` | `postlayout` | `1e-9`\* | 197 (**30**) | 2.12 nV | **3.18×** | driven internal `#drain`/`#source` |
| `mirror_bank` | `sky130A` | `postlayout` | `1e-9`\* | 46 (**4**) | 0.40 nV | **1.14×** | driven `xdut.ibias.t3` |

\*`ota_low_offset` and `mirror_bank` run selected OPs at `reltol = 1e-9`,
`vntol = 1e-12` (`tol ≈ 0.67 nV` and `0.35 nV`), so nanovolt driven-node
rounding exceeds `1× tol` even though the absolute shift is `<= 2.12 nV`.
Outside voltage tolerances, M5/M7 below shows that plain KLU also violates
Kirchhoff's current law on **driven low-resistance power rails** in
`buck_stage`, `power_switch`, and `inverter_x3` (`sky130A`) by `1.36–57.4 pA`
(`1.4–28.5× abstol`).

### M4: Downstream decks (`ng91` baseline vs `apply` mode)

Produced by `scratch/study/m4_all_downstream.py` and
`scratch/study/m4_highlights.py` across all `2,154` extracted decks of the
downstream 12-bit SAR ADC (`7,078` OPs, `15,320,237` transient steps).

| Downstream block group | Decks | `ng91` failing decks (aborts) | `ng91` fallbacks (`dyngmin`/`truegmin`/`src`) | `apply` failing decks (aborts) | `apply` OP methods (`direct`/`dyngmin`) | OPs over tol | Max OP `max_dv` | Tran steps (over tol, `max_dv`) |
| -- | -: | -: | -: | -: | -: | -: | -: | -- |
| Gain-control (405-cap extr.) | 59 | 5 (8) | 4 / 0 / 0 | **0 (0)** | 192 / 0 | 20 / 192 | 73.6 mV | 0 |
| Gain-control (303-cap extr.) | 59 | 6 (10) | 22 / 0 / 0 | **0 (0)** | 192 / 0 | 84 / 192 | 73.6 mV | 0 |
| Comparator preamp (baseline) | 122 | 38 (48) | 49 / 5 / 1 | **0 (0)** | 324 / 12 | 304 / 336 | 114.8 mV | 744,875 (0, 7.32 nV) |
| Comparator preamp (no kb-cancel) | 122 | 37 (47) | 42 / 4 / 0 | **0 (0)** | 336 / 0 | 296 / 336 | 114.3 mV | 744,864 (0, 1.32 nV) |
| Comparator preamp (mismatched) | 122 | 33 (43) | 44 / 11 / 0 | **0 (0)** | 330 / 6 | 336 / 336 | 3.48 V | 744,875 (0, 6.95 nV) |
| Capacitor DAC (standalone AC) | 53 | 0 (0) | 0 / 0 / 0 | **0 (0)** | 302 / 0 | 0 / 302 | 0.0 V\* | 0 |
| Sampling switch | 156 | 0 (0) | 27 / 0 / 0 | **0 (0)** | 288 / 54 | 2 / 342 | 3,030 V† | 11,693,360 (0, 72 pV) |
| Input switch | 1,460 | 0 (0) | 0 / 0 / 0 | **0 (0)** | 5,040 / 0 | 0 / 5,040 | 12.2 pV | 1,389,960 (0, 0.6 pV) |
| Converter-level layout probe | 1 | 0 (0) | 1 / 0 / 0 | **0 (0)** | 2 / 0 | 0 / 2 | 275 µV | 2,303 (0, 38.2 nV) |
| **Total** | **2,154** | **119 (156)** | **189 / 20 / 1** | **0 (0)** | **7,006 / 72** | **1,042 / 7,078** | **3,030 V** | **15,320,237 (0, 38.2 nV)** |

\*Standalone capacitor-DAC decks tie every plate to a 0 V DC source for a 1 MHz
AC capacitance extraction (`151/151` saved AC `.raw` files bit-identical between
`ng91` and `apply`). Its ~1,000-node top plate floats behind the off sampling
switch inside the converter-level probe (`275 µV` OP error).

†In the sampling switch, the `3,030 V` correction occurs on a floating
bootstrap-capacitor plate during a `dyngmin`-solved operating point whose
unrefined linear Jacobian has a near-singular pivot.

**Why 72 / 7,078 OPs still use `dyngmin` under `apply`:** On the preamp kickback
case (where `apply` used `dyngmin` on the baseline variant and `direct` on the
other two), a control run with floating-net wire resistors raised to `1 kΩ` and
`nrd=nrs=0` under stock `ng91` also fails `direct` Newton and converges by
`dyngmin`. Those remaining 72 `dyngmin` solves reflect intrinsic nonlinear
starting-point basins rather than linear-solve cancellation.

#### Downstream reference values under `apply`

| Case | Reference / spec | Pre-#91 transient fallback (report) | `#91` (`main`) | `apply` |
| -- | -- | -- | -- | -- |
| Gain-control code `010`, off-bank current | `11.995 pA` (floating nets clamped) | `70.83 nA` | **failed** | `11.999 pA` (`direct`, 24 iters) |
| Gain-control code `010`, main-bank current | `31.07367 µA` | `31.14658 µA` | **failed** | `31.07367 µA` (`direct`, 24 iters) |
| Preamp 120 °C body-bias current (24 conds) | `0.454 nA` | `40.51 nA` on 1 condition | **failed** | `0.4538–0.4541 nA` on all 24 (`direct`) |
| Preamp kickback code `100`, initial input OP | `2.0625 V` | `0.189 V` | **failed** (all 3 variants) | `2.062500000 V` (all 3 variants) |
| Preamp kickback code `100`, Cycle-3 residue | `±17 µV` (`−2 µV` schematic; `+10 µV` hand `uic`) | `+119 µV` (fail) | **failed** | `−2.81 µV` (baseline), `+1.02 µV` (no-cancel), `−3.12 µV` (mismatched) |
| Preamp kickback code `100`, `+2 ns` kick | `±0.806 mV` (`0.160 mV` hand `uic`) | `1.175 mV` (fail) | **failed** | `+0.286 mV` / `−0.108 mV` (compare / reset `+2 ns`, baseline); `+0.295 mV` / `−0.105 mV` (mismatched); `+4.949 mV` / `+0.019 mV` (no-cancel)\* |

\*Exact sampling instant in the kickback bench was inferred from the waveform
(`32.04 ns` pre-fall baseline, `34.05 ns` compare `+2 ns`, `40.36 ns` reset
`+2 ns`, `44.86 ns` next-cycle pre-fall); a control run of stock `ng91` with
`tran ... uic` and `.ic` at `2.0625 V` on the same deck gave `+6.22 µV` residue,
`+0.297 mV` compare `+2 ns`, and `−0.097 mV` reset `+2 ns`, matching `apply`
closely.

#### Two `direct`-vs-`dyngmin` side effects observed in M4/M5

Because `apply` eliminates the linear-solve noise that previously pushed
`direct` Newton into `dyngmin`, it removes `dyngmin`'s accidental homotopy
clamping of floating nodes. That produced two notable differences across the
2,154 downstream decks:

1. **Multiple genuine DC equilibria (converter-level probe):** `apply`
   (`direct`) and `ng91` (`dyngmin`) land on two distinct genuine DC solutions
   of a bistable floating switch-gate node (`3.299 V` vs `2.157 V`, `1.142 V`
   apart; both equilibria were independently reproduced on a well-conditioned
   control). The initial top-plate transient voltage differs by `3.43 mV`,
   settling to `1.05 µV` by the end of the transient.
2. **Spurious BSIM4v5 non-root convergence trap at `reltol = 1e-3` (1 of 2,154
   decks — one preamp baseline transient deck):** Under `apply` at
   `reltol = 1e-3`, `direct` Newton converged in 45 iterations with one floating
   node between two off NMOS sitting at **`+32.265 V`** (vs `+1.805 mV` under
   `apply` at `reltol = 1e-6` and `+1.808 mV` under `ng91`'s `dyngmin`).
   Independent diagnosis proved this is **not** a bug in `klu_refine`:
   - Making only the floating nets well-conditioned (`R = 1 kΩ, nrd = nrs = 0`)
     and running **unmodified `ng91`** at `reltol = 1e-3` sends *both* symmetric
     floating nodes to `+32.265 V` by `direct` Newton.
   - Even a **single standalone `gf180mcuD` 3.3 V NMOS** (`nrd = nrs = 0`, no
     wire resistors, unmodified `ng91`) initialized near `32.38 V` falsely
     converges at `+32.379 V` for `reltol = 1e-3`, `1e-4`, and `1e-5`, escaping
     to `0 V` only at `reltol = 1e-6`.
   - Mechanism: near `V_bs ≈ −32.3 V` (10× outside the 3.3 V model validity
     range), BSIM4v5's reverse-mode terminal current exhibits a narrow negative
     local extremum (`−65.6 nA` in the preamp, `−3.9 µA` standalone) where
     `dI/dV` passes through zero without `I(V)` crossing zero. When an early
     unconstrained `direct` Newton step overshoots into that basin, both
     `NIconvTest` (`tol = 32.3 mV` at `reltol = 1e-3`) and `BSIM4v5convTest`
     pass despite a `71.5 nA` KCL violation. In the transient, discharging
     `32.265 V` injected a `206 µA` spike at `t = 10 ps` and glitched one output
     during Cycle 1 (Cycle 2 settled to `0.01 ps`). No other deck among the
     2,154 downstream decks or 315 compared repo decks exhibited an out-of-rail
     node voltage.

### M5: Impact on what Ledare reads (`apply` vs `off` / `ng91`)

Produced by `scratch/study/m3_repo_blocks.py` (`315` representative + over-tol
repo decks) and `scratch/study/m5_m6.py` (`386` downstream decks with
capture-enabled `@LEDARE_OUTPUT@ = "."`).

| Category | Block / corpus | Quantity | Diff (`apply` vs plain) | Against tolerance / limit |
| -- | -- | -- | -: | -- |
| **Driven-rail DC KCL (repo)** | `buck_stage` (`sky130A`, postlayout) | `i(vvdd)` (OP / `tran`) | `57.4 pA` / `956 pA` | `28.5×` / `48.0×` `abstol` (`6.0%` of off-state leakage); `apply` restores KCL to `15.7 fA` |
| **Driven-rail DC KCL (repo)** | `power_switch` (`sky130A`, postlayout) | `i(vvdd)` (off-state OP) | `15.3–16.3 pA` | `15.3–16.1×` `abstol`; `apply` restores KCL to 13 digits |
| **Driven-rail DC KCL (repo)** | `buck_stage` (`gf180mcuD`, postlayout) | `i(vvdd)` (OP) | `1.47 pA` | `1.47×` `abstol` |
| **Driven-rail DC KCL (repo)** | `inverter_x3` (`sky130A`, EM & HC) | `i(vvmetered1_g)` (OP) | `1.36 pA` | `1.36×` `abstol` (ammeter on low-R metal net) |
| **Tight-`reltol` driven OP (repo)** | `ota_low_offset` (`sky130A`, `reltol=1e-9`) | `v(xdut.x)` / `v(inn)` / `i(vvin)` | `1.62 nV` / `0.62 nV` / `1.95 fA` | `2.43×` / `0.69×` / `0.002×` tol; far below mV/µV spec limits |
| **Tight-`reltol` driven OP (repo)** | `mirror_bank` (`sky130A`, `reltol=1e-9`) | `v(ibias)` / `i(vab)` | `0.40 nV` / `21 fA` | `1.14×` / `4e-6×` tol; far below spec limits |
| **Converged DC current (downstream)** | Gain-control (303-cap, 120 °C) | off-bank supply current | `80.1 pA` (`24.1 pA` at 2nd corner) | `80.1×` tol; **wrong sign** (`−48.9 pA` vs `+31.2 pA`) |
| **Converged DC current (downstream)** | Preamp baseline (120 °C, `ff`, 1 cond) | supply current (`1.71 µA` state) | `285.8 pA` | `105.6×` tol at `reltol = 1e-6` |
| **Saved OP captures (`*_op.raw`)** | Repo comparators (`double_tail`, `sky130A`) | floating tail node | `98.9 µV` | `0.15×` tol at `reltol = 1e-3` |
| **Saved OP captures (`*_op.raw`)** | Downstream gain-control / preamp | floating internal nodes | `97.1 µV` / `141.7 mV` | `25.8×` / `41.2×` tol (plus `1.14 V` probe bistable, `32.26 V` single-deck trap) |
| **Device `.show` tables** | Repo (315 decks) / downstream (386 decks) | device OP `.show` vs stress `.show` | `326/824` exact (repo); stress `.show` 100% exact | Off-device `vds`/`vgs` shift with floating-net voltage; stress parameters untouched |
| **Transient time stepping** | All corpora (`37.76 M` steps) | every node voltage | max `38.2 nV` (downstream), `10.1 nV` (repo) | **`0 / 37,763,382` steps over tolerance** |
| **Transient from wrong `tranop`** | Downstream preamp (no kb-cancel) | Cycle-1 decision edge | `+8.45 ps` / `−20.7 ps` (`82.8 mV` pointwise) | `13.5 mV` initial floating-net error shifts Cycle-1 edge (`947×` pointwise tol); vanishes to `0.03 ps` on Cycle 2 after reset |

Note on driven-rail KCL: `buck_stage` and `power_switch` (`sky130A`) have wide
low-resistance extracted supply rails where a voltage source drives milliohm
metal segments attached to off-state power MOSFETs (`~1 nA` leakage). Even when
every node voltage is accurate to sub-nanovolts, computing the branch current
through a milliohm resistor from rounded node voltages produces tens of
picoamperes of KCL residual (`10 mV / 1 mΩ` loses 10+ bits of a `1 nA` current).
Because `klu_refine` evaluates `G * (x_a - x_b)` directly and cancels opposite
signs per branch, `apply` eliminates these KCL residuals too — a mechanism also
relevant to Ledare's electromigration KCL balance check.

### M6: Cost (wall time, Newton iterations, GMRES steps)

Measured single-threaded on a quiet CPU: median of 3–7 trials per deck
(`scratch/study/m5_m6.py` -> `scratch/results/m6_cost.json`; repo decks via
`scratch/results/m6_repo_cost.json`, reproducible with
`klu_refine_study -- m6`).

| Benchmark | Wire R | `ng91` | `off` | `measure` (vs `off`) | `apply` (vs `off`) | Newton iters (`meas` / `apply`) | GMRES steps (`meas` / `apply`) |
| -- | -: | -: | -: | -: | -: | -: | -: |
| Repo small OP (`current_mirror`, `gf180mcuD`) | 30 | 0.012 s | 0.013 s | 0.013 s (0.98×) | 0.013 s (0.98×) | 34 / 34 | 44 / 42 |
| Repo large DC sweep (`ota_low_offset`, `sky130A`) | 5,681 | 4.170 s | 3.900 s | 6.519 s (1.67×) | 6.237 s (1.60×) | 5,174 / 5,174 | 20,295 / 20,281 |
| Repo long `tran` (`double_tail`, `sky130A`, 25k steps) | 477 | 4.926 s | 5.493 s | 6.593 s (1.20×) | 7.083 s (1.29×) | 59,204 / 59,204 | 105,672 / 105,872 |
| Downstream small OP (gain-control, 1 passing code) | 146 | 0.034 s | 0.038 s | 0.037 s (1.00×) | 0.031 s (0.82×) | 13 / 13 | 52 / 52 |
| Downstream failing OP (gain-control, all 8 codes) | 146 | 1.207 s | 1.407 s | 2.812 s (2.00×) | **0.054 s (0.04×)** | 42,910 / **268** | 274,546 / **1,200** |
| Downstream large OP (converter probe, OP only) | 7,983 | 0.456 s | 0.623 s | 0.743 s (1.19×) | **0.339 s (0.54×)** | 189 / **22** | 886 / **128** |
| Downstream large `tran` (converter probe, 2.3k steps) | 7,983 | 11.151 s | 9.334 s | 23.780 s (2.55×) | 23.167 s (2.48×) | 6,917 / 6,586 | 23,294 / 21,834 |
| Downstream long `tran` (preamp kickback, 10.3k steps) | ~600 | 4.923 s | 5.002 s | 6.777 s (1.35×) | 6.693 s (1.34×) | 21,089 / 20,988 | 60,899 / 60,558 |

**Key cost finding (inferred from M3 + M4 + M6):** Every single case where
`apply` slowed a deck by >1.0× was either a long `dc` sweep (`1.60×`) or a
transient (`1.29×–2.48×`, where `apply` ran ~2–3 GMRES steps on every time
step). Yet across **37,763,382** measured transient time steps, **zero** steps
exceeded tolerance (worst step `38.2 nV`), because parasitic capacitance stamps
a companion conductance `G_eq ~ C / h ~ 1e-3 S` that completely overwhelms
`gmin = 1e-12 S`. Restricting refinement to **DC solves alone (`op`, `tranop`,
and optionally `dc`)** would therefore keep 100% of the measured accuracy and
convergence benefits while reducing transient-stepping overhead to `1.00×` (zero
overhead during time stepping). On failing or `dyngmin`-bound operating points,
`apply` is already **1.8×–26× faster** than plain KLU.

### M7: Existing results (option `off`, and hypothetical global `apply`)

1. **Full regular suite with `klu_refine=off` (default):**
   - Command:
     `timeout -k 60 -s INT 3600 bazel test //... --keep_going --jobs=16`
   - Result on the rebased `main` head: **`8,250 / 8,250` tests pass** in
     `83.3 s` (50 executed on the rebased head, 8,200 cached from the earlier
     uncached full run with the patched ngspice binary, which executed all
     simulations across `8,131 / 8,131` pre-rebase targets in `1,256.9 s` with
     zero result changes).
2. **If `apply` were enabled on every deck (measurement only, not enabled):**
   - **Repo representative sample (`315` decks, `1,098` `.raw` files, `824`
     `.show` files):** `118 / 1,098` `.raw` files bit-identical (`10.7%`),
     `30 / 1,098` exceed strict pointwise tolerance (all 30 accounted for in M5:
     `buck_stage`/`power_switch`/`inverter_x3` driven-rail KCL fixes of
     `1.36–57.4 pA`, plus transient edge-aligned `i(vvdd)`/`i(vvclk)` spikes of
     `0.2–44 nA` on comparators whose floating tail initial OP shifted by up to
     `99 µV`), and `326 / 824` `.show` files bit-identical (device OP tables
     shift in last digits; stress readback `.show` files are unchanged). Because
     `klu_refine=apply` changes floating-point last bits on most non-trivial
     `.raw` files, turning it on globally would invalidate cached simulation
     outputs once (expected whenever the simulator or deck options change) but
     is inferred not to break any existing repo spec limit (not verified
     end-to-end through every block's Rust spec check because decks were not
     modified).
   - **Downstream corpus (`2,154` decks, plus `386` capture-enabled decks):**
     `119` previously failing decks now succeed; `151/151` standalone capacitor
     DAC AC `.raw` files stay bit-identical; non-trivial analog OP/tran `.raw`
     files shift in last bits, and the over-tolerance differences are the real
     errors fixed in M5 (plus the two `direct`-vs-`dyngmin` caveats noted in
     M4).

______________________________________________________________________

## Answers to the six questions

### 1. How large is the plain solve's error on nets with no DC path, and on driven nets?

- **Floating nets in realistic extracted circuits:** In this repository's own
  blocks (which are mostly driven analog amplifiers and simple comparators),
  plain KLU errors on floating nets reach **`210.3 µV`** (`double_tail`
  `sky130A` `tranop`) and **`144.6 µV`** (`strongarm` `sky130A` `tranop`), and
  `6.9–10.0 µV` on `gf180mcuD` comparators — all under `0.23×` `tran`'s
  `reltol = 1e-3`. In the downstream 12-bit SAR ADC (which contains switch
  stacks, disabled gain branches, NAND/NOR stacks, bootstrap plates, and a
  ~1,000-node capacitor DAC behind an off switch), plain KLU errors reach
  **`73.6 mV`** (gain-control), **`115 mV`** (preamp), **`3.48 V`** (mismatched
  preamp), **`3,030 V`** (bootstrap switch plate), and **`275 µV`** (converter
  probe), and cause **119 decks (156 analyses)** to abort. Crucially, the error
  comes from **both** extracted wire resistors and **MOSFET/diode internal ohmic
  series resistance** (`gdpr`/`gspr` from `rsh * nrd/nrs`).
- **Driven nets:** Voltage errors on driven nets are small — at most
  **`2.12 nV`** (`ota_low_offset` `sky130A`, exceeding its ultra-tight
  `reltol = 1e-9, vntol = 1e-12` tolerance by `3.18×`) and **`0.40 nV`**
  (`mirror_bank` `sky130A`, `1.14×` tol). **However, driven low-resistance power
  buses exhibit real KCL current errors**: `57.4 pA` on `buck_stage` `sky130A`
  (`6.0%` of off-state leakage, `28.5× abstol`), `15.3–16.3 pA` on
  `power_switch` `sky130A` (`16.1× abstol`), `1.47 pA` on `buck_stage`
  `gf180mcuD`, and `1.36 pA` on a metered gate pin in `inverter_x3` `sky130A`
  electromigration/hot-carriers.

### 2. Does it change anything Ledare reports beyond tolerance?

- **Yes, in four measured places:**
  1. **OP convergence (pass/fail):** 119 downstream decks (156 analyses) abort
     on `main` (`#91`) solely because floating-net rounding prevents Newton
     convergence.
  2. **Converged DC source currents:** up to `80.1 pA` (`80.1×` tol, **wrong
     sign**: `−48.9 pA` vs `+31.2 pA`) on a converged 120 °C gain-control OP;
     `285.8 pA` (`105.6×` tol) on a converged 120 °C preamp OP; and
     `15.3–57.4 pA` (`15×–28.5× abstol`, up to `6.0%` leakage error) on driven
     power rails in `buck_stage` and `power_switch` in this repository.
  3. **Saved OP captures (`*_op.raw`) and device `.show` tables:** floating-net
     voltages in captures are wrong by up to `97 µV` (`25.8×` tol) in
     gain-control and `142 mV` (`41.2×` tol) in preamp.
  4. **First-cycle transient edges from a wrong `tranop`:** a `13.5 mV`
     floating-net error in `tranop` shifted Cycle-1 comparator decision edges by
     `+8.45 ps / −20.7 ps` (`82.8 mV` instantaneous diff), though the shift
     vanished to `0.03 ps` on Cycle 2 after reset.
- **Where it does NOT matter:**
  - **Transient time stepping:** `0 / 37,763,382` accepted time steps across all
    repo and downstream decks exceeded tolerance (`max_dv <= 38.2 nV`).
  - **DC sweeps in this repo:** `0 / 344,900` sweep points exceeded tolerance.
  - **Tight-`reltol` driven voltages in this repo:** `ota_low_offset`
    (`<= 1.62 nV` saved) and `mirror_bank` (`<= 0.40 nV` saved) exceed
    `reltol = 1e-9` solver tolerance but are 3–6 orders of magnitude smaller
    than any block spec limit.
  - **Standalone capacitor DAC AC extractions:** `0.0 V` error, `151/151`
    bit-exact.

### 3. Does the correction make the failing downstream OPs converge by the direct solve, with the reference values?

- **Mostly yes, with two important nuances:**
  - **Failures eliminated:** `119 -> 0` failing decks and `156 -> 0` aborted
    analyses (`100%` convergence across all `2,154` downstream decks and `7,078`
    OPs).
  - **Direct solve:** `7,006 / 7,078` OPs (`99.0%`) converge by `direct` Newton
    (including 100% of gain-control codes, 100% of preamp no-cancellation, 100%
    of input switch, 100% of capacitor DAC, and the converter probe). The
    remaining `72` OPs (`12` preamp baseline, `6` preamp mismatched, `54`
    sampler) converge via `dyngmin`; spot-checking the preamp kickback case
    against a well-conditioned control confirmed its `direct` failure is an
    intrinsic nonlinear basin rather than floating-net cancellation.
  - **Reference values recovered:** Gain-control code `010` matches
    `31.07367 µA` and `11.999 pA`; preamp 120 °C body current is
    `0.4538–0.4541 nA` across all 24 conditions; all three preamp kickback
    code-`100` variants start at exact `2.062500000 V` with Cycle-3 residues of
    `−3.12` to `+1.02 µV` (within `±17 µV`) and baseline/mismatched `+2 ns`
    kicks within `±0.806 mV`.
  - **Caveat — `direct` vs `dyngmin` basins:** Removing linear-solve noise lets
    `direct` Newton succeed where `#91` fell back to `dyngmin`. On the converter
    probe that selected a different genuine DC equilibrium on a bistable
    floating node (`1.14 V` apart, settling to `1.05 µV` in `tran`). On **1 of
    2,154 decks** (one preamp baseline `reltol = 1e-3` transient), `direct`
    Newton overshot into a pre-existing `gf180mcuD` BSIM4v5 non-root
    false-convergence trap at `+32.265 V` (independently reproduced on stock
    `ng91` with a single `nrd=0` NMOS at `reltol = 1e-3..1e-5`, and absent at
    `reltol = 1e-6`).

### 4. What does it cost, and would it change existing results?

- **Option `off` (default):** Zero cost and zero result change (exact same code
  path as `main`; verified by M1, M6, and M7).
- **Option `apply` as prototyped (every real KLU solve):**
  - Small passing OPs: `~0.8–1.0×` (noise).
  - Failing or `dyngmin`-bound OPs: **`1.8×–26×` faster** (`0.054 s` vs
    `1.407 s` on gain-control; `0.339 s` vs `0.623 s` on converter probe OP).
  - Large `dc` sweep (`ota_low_offset`, 5,681 R): `1.60×`.
  - Long transients: `1.29×` (`double_tail`), `1.34×` (preamp kickback), `2.48×`
    (converter probe, 7,983 R).
  - **DC-only refinement (inferred, not yet wired as a separate mode):**
    Skipping refinement during transient time stepping (where `0 / 37.76 M`
    steps needed it) would make transient stepping **`1.00×`** while keeping the
    `1.8×–26×` OP speedup and all accuracy fixes.
- **Effect on existing results if turned on:** Floating-point last bits change
  in ~89% of non-trivial `.raw` files (invalidating simulation caches once), and
  genuine KCL/OP fixes change saved outputs above tolerance on `buck_stage` and
  `power_switch` off-state `i(vvdd)` (`15–57 pA`), `inverter_x3` metered gate
  current (`1.36 pA`), and comparator first-cycle switching edges.

### 5. What is not covered, and what to do about each?

| Gap | Impact / risk | Recommended handling |
| -- | -- | -- |
| **SPARSE solver** (used by Ledare's `Noise` analysis, and non-KLU decks) | `Noise` linearizes around an OP; if the OP runs on SPARSE with floating nets, SPARSE has even larger chain errors (M1: `−244.5 mV` vs `+2.64 mV`). | Keep out of scope unless a `Noise` block hits floating-net OP failures; the same `A_dev` + branch-residual operator works over SPARSE's `SMPsolve` (~150 lines) if ever needed. |
| **Complex solves (`ac`, `noise`)** | At nonzero frequency `w > 0`, parasitic capacitance stamps `j*w*C >> gmin` on floating nets (same mechanism that made `0 / 37.76 M` transient steps exceed tolerance), except at very low frequencies (`w*C <= 1e-11` S). | Leave complex solves unpatched unless a low-frequency AC deck shows cancellation error; can be measured first with a complex `measure` mode if needed. |
| **BSIM4 `rdsMod = 1`** (bias-dependent nonlinear S/D resistance) | Not deferred because `gdpr`/`gspr` are bias-dependent and stamp gate/bulk cross-terms. Neither `gf180mcuD` nor `sky130A` uses `rdsMod = 1` on their standard FETs (verified in model trees: both use `rdsMod = 0`). | Leave out unless a future PDK adopts `rdsMod = 1`; check new PDKs during onboarding. |
| **Other device models with internal ohmic resistors** (BJT `rb`/`rc`/`re`, JFET, MOS1–9, SOI, VBIC, HiSIM, OSDI/Verilog-A, diode self-heating `dtemp`) | Not deferred in the prototype. Neither `gf180mcuD` nor `sky130A` Ledare blocks currently rely on these on floating nets (standard diodes without self-heating *are* covered). | Add deferrals only when a PDK brings a model that triggers floating-net cancellation; the generic `CKTkluRefineDeferBranch` hook makes adding one model ~15 lines. |
| **`VCCS` (`G`) load-order sensitivity** | Loading `RES` after `VCCS` can reorder a three-way sum on shared `(V, V)` entries in `measure` mode. Zero repo benches emit `VCCS`. | Acceptable; document in `third_party/ngspice/README.md`. In `apply` mode, GMRES eliminates rounding-order sensitivity anyway. |
| **BSIM4v5 `+32.265 V` false-convergence trap at `reltol = 1e-3`** | Hit 1 of 2,154 downstream decks (`tranop` at `reltol = 1e-3`). Pre-existing stock ngspice/BSIM4v5 issue exposed when `apply` avoids `dyngmin`. | Do **not** hide it inside the linear solver. If `klu_refine=apply` is adopted, investigate (a) checking the exact KCL residual max norm inside `NIconvTest` (which rejects the `71.5 nA` KCL violation), (b) running `tranop` at `reltol = 1e-6` (which escaped the trap), or (c) falling back to `dyngmin` when a `direct` OP leaves a node far outside supply rails. |
| **Cross-platform macOS arm64 measurement** | Measurements ran on Linux x86_64; `klu_refine_test.py` avoids last-bit assertions so it is macOS arm64 safe, but macOS timings and exact rounding flips were not directly measured here. | Run `//third_party/ngspice:klu_refine_test` and a spot-check of M6 on macOS CI before enabling by default. |
| **End-to-end Rust spec-check impact of `apply`** | M7 compared raw files, not compiled-deck spec pass/fail across every block. | Before enabling `apply` in `ledare/sim`, run a branch trial with `klu_refine` enabled in compiled decks and inspect every spec margin diff. |

### 6. Recommendation among the three courses

We evaluate the three options against the measured evidence:

1. **Option A — Leave it as on `main` (floating-net circuits fail; designers add
   keepers):**
   - *For:* Zero additional ngspice patch maintenance (2,649 lines not carried);
     zero risk of exposing new `direct`-vs-`dyngmin` basins like the single
     `+32.265 V` BSIM4v5 trap; zero solver overhead on transients and DC sweeps.
   - *Against:* Fails **119 of 2,154 decks (156 analyses)** on realistic
     switched-capacitor and comparator circuits, including ordinary CMOS NAND
     stacks whose inner node floats whenever both inputs are low — a net that
     needs no keeper electrically and cannot be fixed without altering topology
     and redrawing layout. Even when a circuit *does* converge on `main`, it
     silently reports wrong DC currents (wrong sign by `80.1 pA` on a downstream
     gain-control block, `285.8 pA` on a preamp, `15–57 pA` / `6%` off-state
     leakage KCL error on `buck_stage` and `power_switch` in this repository)
     and up to `142 mV` wrong capture voltages.
2. **Option B — Accept an OP whose only non-converged nodes are within their
   rounding error, and mark those nodes undetermined:**
   - *For:* Avoids GMRES solve cost; honest about truly ill-defined floating
     nodes.
   - *Against:* Measured evidence shows this is **insufficient in three ways**:
     (i) On the gain-control block's 303-capacitor extraction (120 °C), the
     comparator preamp, `buck_stage`, and `power_switch`, the operating point
     *already converged* on `main` yet still produced wrong source currents
     (`80.1 pA`, `285.8 pA`, `57.4 pA`) — relaxing convergence never catches a
     converged wrong answer. (ii) Marking a floating node "undetermined" does
     not work for a transient initial operating point (`tranop`): the transient
     *needs* a valid numeric voltage at `t = 0`, and on the comparator preamp a
     `13.5 mV` initial floating-net error shifted Cycle-1 comparator edges by
     `21 ps`, while an aborted `tranop` blocks the transient altogether. (iii)
     You still need the branch-wise residual (`A_dev` split, including
     BSIM4/BSIM3/diode internal ohmic resistors) just to *know* which nodes'
     residuals are rounding error rather than genuine nonlinear non-convergence
     — at which point you have already written ~70% of the patch without fixing
     the answer!
3. **Option C — Correct the linear solve (recommended, in a DC-only variant):**
   - *For:* Fixes the root mathematical defect (`G + g` cancellation in both
     wire resistors and BSIM4/BSIM3/diode internal series resistors) without
     adding any unphysical shunt, conductance, or circuit modification. Raises
     downstream convergence from `94.5%` (119 failing decks) to **`100.0%`** (0
     failing decks, 0 aborts), recovers all reference currents and kickback
     metrics, fixes the `15–57 pA` driven-rail KCL errors in this repo's own
     `buck_stage`/`power_switch`/`inverter_x3` blocks, and makes failing or
     `dyngmin`-bound OPs **`1.8×–26×` faster**.
   - *Against:* Carries a ~2,650-line ngspice patch touching `cktload.c`,
     `niiter.c`, `cktop.c`, and 7 device-loader files (BSIM4/BSIM3/diode) that
     must be rebased across ngspice upgrades; full-solve `apply` slows long
     transients by `1.29×–2.48×`; and replacing `dyngmin` with `direct` exposed
     one genuine bistable-equilibrium shift and one pre-existing BSIM4v5
     `reltol = 1e-3` `+32.265 V` false-convergence trap.

**Recommendation:** **Adopt Option C, scoped to DC solves (`op`, `tranop`, and
`dc`) rather than transient time stepping, and pair it with a KCL-residual check
in `NIconvTest` before enabling by default in compiled decks.**

Specifically:

- Restricting `apply` to `CKTmode & MODEDC`, which is
  `MODEDCOP | MODETRANOP | MODEDCTRANCURVE` (skipping transient time steps,
  where `0 / 37.76 M` steps needed refinement), is expected to remove the
  `1.29×–2.48×` transient slowdown while keeping the convergence and KCL
  benefits. This variant is not built or measured yet. `MODETRANOP` is a
  transient's initial operating point; `MODEINITTRAN`, which an earlier version
  of this text named, is its first time step.
- Because `apply` already evaluates the exact branch-wise KCL residual
  `r = b - A_exact * x` (or can evaluate the nonlinear KCL residual on
  convergence), checking residual consistency — or running `tranop` at
  `reltol = 1e-6` — closes the single `reltol = 1e-3` BSIM4v5 `+32.265 V`
  false-convergence trap cleanly.
- **Where we remain unsure:**
  1. Whether `dc` sweeps should also refine every point (`1.60×` cost on
     `ota_low_offset`, `0 / 344,900` repo DC points over tol) or refine only on
     `op`/`tranop` (or lazily when `||r||` exceeds a threshold / when Newton
     stalls). A lazy trigger (compute one cheap residual check per Newton step
     or refine only on `op`/`tranop` and on `dc` steps that stall) could cut
     `ota_low_offset`'s `1.60×` DC cost close to `1.05×`, and is worth testing
     before adoption.
  2. Whether a KCL-residual convergence gate catches the `+32.265 V` BSIM4v5
     trap across all `reltol = 1e-3` circuits without triggering unwanted
     `dyngmin` fallbacks elsewhere; that needs a follow-up test pass on the
     2,154 downstream decks.
  3. Long-term upstreamability: upstream ngspice may accept the clean
     `A_dev`/branch-residual GMRES patch behind an option, or may prefer an
     extended-precision (`long double` / quad) matrix assembly; until upstream
     responds, Ledare would carry the patch across ngspice version bumps.

______________________________________________________________________

## Review of this study

An independent review and a separate rerun, both on 2026-12-04 at
`28e8e090d0453d020d6bad81fdf30d637dfcbb25`, checked the prototype and the
measurements above.

### What was confirmed

- **Option `off`:** the simulator built with the patch and the one built on
  `main` wrote identical raw data for `op`, `dc`, `tran` and `ac` under KLU and
  SPARSE, and for `noise` under SPARSE.
- **Downstream convergence:** a rerun of all `2,154` downstream decks with a
  harness written for the purpose gave `119` failing decks (`156` aborted
  analyses) on `main` and none under `apply`, with the same counts per block
  group as M4. The gain-control reference currents (`11.999 pA` and
  `31.07367 µA`) and the converged-current differences (`80.1 pA`, `285.8 pA`)
  reproduced.
- **`apply` against an independent reference:** for two off series PMOS with the
  net between them floating, the net's equilibrium was found on `main` by
  forcing the net with a source, without wires or series resistance, and
  locating the zero of the source's current. `apply` on the floating circuit
  agreed with it to all 12 printed digits for wire resistances from `1 mΩ` to
  `1 kΩ`, with `nrd = 0` and `nrd = 0.2`. `main` failed 8 of those 14 cases.
- **The `+32.265 V` case:** on the downstream deck itself, `main` accepts the
  same state at `reltol = 1e-3` and `1e-4` when the node starts there, and
  leaves it at `1e-5`. `main` also accepts a similar state on a standalone
  `gf180mcuD` NMOS. The false convergence therefore belongs to stock ngspice;
  `apply` makes it reachable from the default start, where `main` reaches the
  right state by `dyngmin`. The `71.5 nA` residual and the well-conditioned
  control quoted in M4 were not reproduced, and their scripts were not kept.
- **Repository rail currents:** `57.4 pA` on `buck_stage` and `15.3–16.3 pA` on
  `power_switch` reproduced.

### Defects in the prototype

1. **`apply` can make an exact answer worse and report success.** The residual
   adds each row's branch currents in plain double precision, so two large
   currents that cancel erase a small term before they cancel. The correction is
   then accepted without a check that the residual fell. A 1 V source across
   `1 GΩ`, `1 nΩ` and `−1 nΩ` in parallel gives the exact `−1 nA` under `off`
   and `−7 nA` under `apply`, with the solve reported as converged. The fix is a
   compensated sum, and accepting a correction only when the residual improves.
2. **`measure` can change the solve it measures.** Loading resistors after the
   other devices changes the order of the sums on a shared node. A deck with a
   current source, two resistors and a `VCCS` of gain `−2^30` on one node gives
   `0.75 V` under `off` and `1 V` under `measure`, which reports no correction.
   A BSIM4 deck with `rbodymod = 2` and no `VCCS` differs in the last bit.
   `measure` is therefore not a bit-exact baseline in general. M4 and M5 compare
   against the separate pre-patch binary and do not depend on it; M3's `max_dv`
   is relative to `measure`'s own assembly.

### Corrections to statements above

- **DC sweep counts.** The harness read `over_points` where the simulator prints
  `over_pts`, so it counted no sweep point over tolerance whatever the result.
  The key is fixed. A recount from the kept detailed records confirms
  `0 / 309,620` for the nominal corpus. The `35,280` mismatch points exist only
  as a summary and are not recounted.
- **What the transient counter measures.** "Steps over tolerance" counts
  accepted steps after time zero on which the last linear solve's voltage
  correction exceeded `reltol × |v| + vntol`. It leaves out currents, earlier
  Newton iterations and rejected steps. `0 / 37,763,382` is that count. It does
  not show that waveforms are unchanged.
- **Rail currents against tolerance.** The multiples quoted as "× `abstol`"
  include the relative term of the tolerance. No checked result is shown to
  change: `power_switch`'s off-current limit reads the load current, which moved
  by less than `0.001 fA`, and `buck_stage` reads rail current through an energy
  integral over the last period, which was not evaluated.
- **The DC-only variant and the convergence check** in the recommendation are
  proposals. Neither is built, and "keeps every benefit" is not measured. A
  check of Kirchhoff's current law needs a bound for voltage roundoff: with a
  milliohm wire, recomputing a wire's current from stored node voltages can
  leave tens of picoamperes although the solve is right.

### Not rerun

The full M3 corpus, the waveform comparisons of M5, the downstream timings of
M6, and M7's full suite were not rerun by the review.
