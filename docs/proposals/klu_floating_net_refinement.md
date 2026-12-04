<!--
SPDX-FileCopyrightText: Lumiary AB
SPDX-License-Identifier: Apache-2.0
-->

# Proposal: branch-wise residual refinement for KLU linear solves

Status: v2 opt-in prototype and full measurement study on 2026-12-04, on `main`
after PR #91 (`6ad8c462ce37de03a34ff547e1f6125d512c6c9b`, which removed
ngspice's transient operating-point fallback). The prototype lives in
[`third_party/ngspice/klu_refine.patch`](../../third_party/ngspice/klu_refine.patch)
and is **off by default** (`klu_refine=off`). Neither compiled decks nor
`ledare/sim` nor any block, bench, limit, or golden is changed in this PR; the
adoption decision follows this study.

v2 replaces the initial v1 prototype
(`28e8e090d0453d020d6bad81fdf30d637dfcbb25`), resolving both defects and every
correction identified in the [2026-12-04 review](#review-of-this-study), scoping
refinement to DC solves only, and baking in a nonlinear KCL/KVL
false-convergence guard.

## The question and v1 motivation

Does ngspice's double-precision cancellation error on nets with no DC path
matter in realistic extracted circuits, and if it does, does correcting it
inside the linear solve work cleanly without regressing existing simulations?

When a floating or weakly held net contains low-resistance wire branches or
MOSFET/diode internal series conductances `G` alongside tiny off-device
conductances `g` (typically `gmin = 1e-12` S), forming `G + g` in one double
inside the nodal matrix discards `g`'s low bits. In a linear solve that shifts
the net's common-mode voltage; inside Newton iteration the rounding flips from
step to step and prevents convergence. After PR #91 merged on `main`, such
operating points fail honestly instead of silently returning the end of a 10 µs
transient fallback.

The v1 prototype (`28e8e090d0453d020d6bad81fdf30d637dfcbb25`) established the
phenomenon and motivated v2:

- On `main`, **119 of 2,154** extracted decks (**156** aborted analyses) of a
  downstream 12-bit SAR ADC failed operating-point convergence; v1's branch-wise
  refinement eliminated all 119 failures (`119 -> 0`) and recovered the
  reference currents and kickback waveforms.
- Refining every real KLU solve slowed long transients by **`1.29×–2.48×`**,
  even though **`0 / 37,763,382`** accepted transient steps after time zero had
  last-solve voltage corrections over tolerance (because companion capacitance
  `C / h` swamps `gmin`).
- Moving fragile OPs from `dyngmin` back to `direct` Newton exposed a
  pre-existing stock `gf180mcuD` BSIM4v5 non-root false-convergence trap at
  `+32.265 V` under `reltol = 1e-3`.
- An independent review at `28e8e090d` confirmed the main measurements and found
  two defects in v1: plain double-precision residual summation without an
  acceptance guard could make an exact answer worse (`cancel.cir`: `−1 nA`
  became `−7 nA`), and `measure` mode could change the solve it measured by
  reordering sums on shared nodes (`order-active.cir` and BSIM4 `rbodyMod = 2`).

## What v2 builds

[`third_party/ngspice/klu_refine.patch`](../../third_party/ngspice/klu_refine.patch)
(21 files, 2,470 lines, BSD-3-Clause for `src/maths/ni/niklurefine.c`, zero
SuiteSparse/KLU files touched), documented in
[`third_party/ngspice/README.md`](../../third_party/ngspice/README.md#patches)
and regressed by
[`third_party/ngspice/klu_refine_test.py`](../../third_party/ngspice/klu_refine_test.py),
implements four design changes over v1:

1. **DC-only activation from one decision point (`klu_refine=off|apply`, quiet
   by default):**
   - `.options klu_refine` accepts only `off` (default) or `apply`; unknown
     values fail with `E_BADPARM`. The v1 `measure` and `measure_solve` modes,
     `CKTkluRefineSetExact` (with all duplicated device diagonal formulas), and
     all `dctran.c` hooks are removed.
   - `apply` emits nothing to stderr unless the boolean option
     `.options klu_refine_debug` is also set.
   - `CKTkluRefineBeginLoad` decides activation once per `CKTload`: active only
     under `.options klu` when `klu_refine=apply` and `CKTmode & MODEDC`,
     explicitly excluding `MODEINITSMSIG` and `MODETRANOP && MODEUIC`. It sets
     `ckt->CKTkluRefineActive`, and every device loader reads only that flag so
     the deferred branch list and device stamps cannot disagree. Every transient
     time step, `tran ... uic`, `MODEINITSMSIG` small-signal load, complex
     `ac`/`noise` solve, and SPARSE solve runs the unmodified stock code path.
2. **Device/ohmic split (`CKTload` and 7 device loaders):**
   - When active, `CKTload` loads all non-resistor devices first while BSIM4
     (`bsim4`, `bsim4v5`, `bsim4v6`, `bsim4v7`), BSIM3 (`bsim3`, `bsim3v32`),
     and diode (`dio`, without self-heating) defer their linear two-terminal
     ohmic series branches (`gdpr`/`gspr` when `rdsMod == 0`, gate electrode
     `geltd` for `rgateMod == 1, 3`, `rbodyMod` body resistors, and diode
     `gspr`/`gsprsw`), snapshots the clean device CSC array `A_dev`, stamps the
     deferred branches, and then loads `RES`. `rshunt` and `.nodeset`/`.ic` row
     overrides are mirrored into `A_dev`.
   - As [M6](#m6-wires-only-ablation) proves, deferring `RES` alone leaves 9
     downstream decks (14 aborts) failing; the BSIM4/BSIM3/diode deferrals are
     necessary.
3. **Compensated double-double residual, early skip, and strict acceptance guard
   (`NIkluRefineSolve`):**
   - After `SMPsolve`, `NIkluRefineSolve` evaluates
     `r = b - A_dev * x - diag(CKTdiagGmin) * x - sum_e G_e * (x_a - x_b)` using
     Knuth `TwoSum` and Dekker `TwoProd` 106-bit double-double summation per row
     (with `#pragma STDC FP_CONTRACT OFF` in the residual kernel), computing
     each ohmic branch current once and adding opposite signs to its two rows so
     net totals cancel identically.
   - If the plain KLU solution's first preconditioned step `z_0 = M^-1 r_0` is
     already below stopping tolerance (`1e-4 * (reltol * |x| + tol)`), GMRES is
     skipped immediately (`skipped` counter).
   - Otherwise left-preconditioned restarted GMRES (`M = 32`, up to 6 outer
     cycles, twice-is-enough MGS, KLU's existing LU as preconditioner, current
     equations scaled by `vntol / abstol`) refines the solve and writes the
     candidate back into `CKTrhs` **only** when the candidate strictly improves
     the scaled residual norm over the plain solution (closing Defect #1,
     `cancel.cir`).
4. **Nonlinear KCL/KVL false-convergence guard (`NIkluRefineConvTest` in
   `NIconvTest`):**
   - After `NIconvTest`'s iterate-difference and device checks pass on an active
     DC solve, `NIkluRefineConvTest` evaluates the nonlinear residual
     `F(x_old) = b(x_old) - A_exact(x_old) * x_old` in double-double arithmetic
     and rejects any non-overridden row exceeding:
     - voltage rows: `abstol + reltol * I_ohm + 64 * DBL_EPSILON * M_i`, where
       `I_ohm` sums the ohmic branch currents and voltage-source branch currents
       on row `i` and `M_i` sums the absolute magnitudes of every term entering
       row `i` (`64 * DBL_EPSILON * M_i` bounds binary64 representation roundoff
       on driven milliohm rails);
     - current rows: `vntol + reltol * |b_i| + 64 * DBL_EPSILON * M_i`.
   - Note why `I_ohm` does **not** include `|A_dev * x|`: at convergence
     `F(x_old) = A(x_old) * (x_new - x_old)`, so including
     `reltol * |A_dev * x|` would turn the guard into a tautology whenever
     `NIconvTest` passes.
   - This rejects out-of-range non-root states (including the BSIM4v5
     `+32.265 V` trap) while passing milliohm driven rails (`rail.cir`) with
     zero rejects; see [M3](#m3-false-convergence-guard-comparison) for the full
     four-way comparison and
     [what the guard does not catch](#what-the-kcl-guard-does-not-catch).

### Patch size by file (v1 vs v2)

| File | v1 (`28e8e090d`) | v2 (current) | Change |
| -- | -: | -: | -- |
| `src/include/ngspice/cktdefs.h` | `+33 −0` | `+30 −0` | Single `CKTkluRefineActive` flag + `debug` |
| `src/include/ngspice/optdefs.h` | `+1 −0` | `+2 −0` | Add `OPT_KLU_REFINE_DEBUG` |
| `src/include/ngspice/tskdefs.h` | `+1 −0` | `+2 −0` | Add `TSKkluRefineDebug` |
| `src/maths/ni/niconv.c` | — | `+8 −4` | Call `NIkluRefineConvTest` |
| `src/maths/ni/niiter.c` | `+8 −0` | `+8 −0` | Call `NIkluRefineSolve` |
| `src/maths/ni/niklurefine.c` | `+1,201 −0` | `+1,267 −0` | Double-double residual, accept guard, KCL guard; drop `measure`/`SetExact` |
| `src/spicelib/analysis/cktdest.c` | `+3 −0` | `+3 −0` | Unchanged |
| `src/spicelib/analysis/cktdojob.c` | `+1 −0` | `+2 −0` | Copy `TSKkluRefineDebug` |
| `src/spicelib/analysis/cktload.c` | `+77 −0` | `+61 −1` | Single-point `BeginLoad`, drop `SetExact`/transients |
| `src/spicelib/analysis/cktntask.c` | `+2 −0` | `+4 −0` | Init/copy `TSKkluRefineDebug` |
| `src/spicelib/analysis/cktop.c` | `+37 −5` | `+38 −13` | Drop `measure_solve` |
| `src/spicelib/analysis/cktsetup.c` | `+3 −0` | `+3 −0` | Unchanged |
| `src/spicelib/analysis/cktsopt.c` | `+18 −0` | `+19 −0` | `off\|apply` only + `klu_refine_debug` |
| `src/spicelib/analysis/dctran.c` | `+20 −0` | — | **Removed** (DC-only) |
| `src/spicelib/analysis/dctrcurv.c` | `+35 −2` | `+33 −2` | Drop `measure_solve` |
| `src/spicelib/devices/bsim3/b3ld.c` | `+39 −9` | `+28 −8` | Drop duplicated `SetExact` formulas |
| `src/spicelib/devices/bsim3v32/b3v32ld.c` | `+39 −9` | `+28 −8` | Drop duplicated `SetExact` formulas |
| `src/spicelib/devices/bsim4/b4ld.c` | `+132 −19` | `+89 −19` | Drop duplicated `SetExact` formulas |
| `src/spicelib/devices/bsim4v5/b4v5ld.c` | `+134 −18` | `+88 −18` | Drop duplicated `SetExact` formulas |
| `src/spicelib/devices/bsim4v6/b4v6ld.c` | `+134 −18` | `+88 −18` | Drop duplicated `SetExact` formulas |
| `src/spicelib/devices/bsim4v7/b4v7ld.c` | `+134 −18` | `+88 −18` | Drop duplicated `SetExact` formulas |
| `src/spicelib/devices/dio/dioload.c` | `+21 −0` | `+17 −0` | Drop duplicated `SetExact` formulas |
| **Total** | **2,649 lines (21 files, `+2,073 −98`)** | **2,470 lines (21 files, `+1,906 −109`)** | **−179 patch lines (`−167` added)** |

All v2 measurements below ran on Linux x86_64 against the built v2 binary and an
exact pre-patch `main` binary (identical ngspice sources and patches to
`origin/main`). Repo-only reproduction commands live in
[`third_party/ngspice/klu_refine_study.py`](../../third_party/ngspice/klu_refine_study.py)
(`bazel run //third_party/ngspice:klu_refine_study -- known|repo|cost`). Scripts
touching the private downstream 12-bit SAR ADC decks ran outside the repository
in ignored `scratch/`, and downstream circuits and nodes are described
generically below without netlists, deck text, device sizes, or private net
names.

______________________________________________________________________

## Unit and known-answer verification

`bazel test //third_party/ngspice:klu_refine_test //third_party/ngspice:op_soundness_test`
passes in `0.5 s` and verifies:

- **Known-answer linear chains and resistor meshes** (also runnable via
  `bazel run //third_party/ngspice:klu_refine_study -- known`, `reltol = 1e-6`,
  `vntol = 1e-6`):
  - Chains (`3.3 V` through `500 GΩ`, exact `3.3 V`, `R = 1 mΩ` to `100 Ω`, 1 or
    5 segments): SPARSE errs by up to `−244.5 mV`, KLU `off` by up to
    `+2.640 mV`; v2 `apply` gives **`0.000 V`** error on all 7 cases in **`3`
    GMRES steps** (1 step per Newton iteration, down from 3–6 in v1).
  - Meshes (`1 TΩ` to `3.3 V`, `4 TΩ` to `0`, exact common-mode `2.64 V`): KLU
    `off` errs by `−2.176 V` (`10×10`, `1 mΩ`), `−2.803 V` (`30×30`, `1 mΩ`),
    `−5.342 V` (`30×30`, `10 mΩ`), `+23.90 mV` (`30×30`, `1 Ω`), and `−2.599 V`
    (`30×30`, `1 mΩ`, `100×` spread); v2 `apply` achieves `0.0 V`, `−3.1 fV`,
    `−19.1 fV`, `−2.33 pV` (exact physical IR drop of `0.66 pA` across ~4.4 Ω),
    and `−17.3 fV` respectively, all in **`3` GMRES steps** (down from 9–12 in
    v1).
- **Review defect reproducers:**
  - `cancel.cir` (`1 V` across `1 GΩ`, `1 nΩ`, `−1 nΩ`): `off` and v2 `apply`
    both return exact **`−1.000000000 nA`** (v1 returned `−7 nA`).
  - `order-active.cir` (current source, two resistors, `VCCS` of gain `−2^30`):
    both resistor/VCCS orderings match exact `1.0 V` under v2 `apply`.
  - Independent forced-source two-PMOS cross-check across `R = 1 mΩ..1 kΩ` ×
    `nrd = {0, 0.2}` (14 runs): plain KLU fails 8 of 14 runs; v2 `apply`
    converges by `direct` Newton on all 14 and matches the independent
    forced-source equilibrium (`main` with zero wire/diffusion resistance) to
    `< 1 µV` (`< 1e-12` on the zero-crossing voltage).
  - `rail.cir` (driven milliohm rail with `50 pA` leakage): v2 `apply` passes
    with exact `−50 pA` and **`0` KCL rejects**.
  - Hermetic BSIM4v5 non-root trap (`reltol = 1e-3`, single NMOS initialized at
    `+32.38 V`): `off` falsely converges at `+31.14 V`; v2 `apply` rejects the
    non-root state and converges to `0.0 V`.
- **DC-only isolation, quiet default, and error handling:**
  - On a deck running `op`, `ac`, `tran ... uic`, and `tran`, `klu_refine_debug`
    records refinement only on `op`, `ac`'s initial `op`, and `tran`'s `tranop`
    — never on `ac` frequency steps, `tran ... uic`, or transient time steps;
    `tran ... uic` raw output is byte-identical to `off`.
  - `klu_refine=apply` without `klu_refine_debug` emits zero `klu_refine:` lines
    on stderr; unknown modes (including removed `measure` and `measure_solve`)
    fail with `E_BADPARM`.

______________________________________________________________________

## Measurements (v2)

### M1: Downstream convergence, OP methods, and reference values

Measured across all **2,154** extracted `.binpb` requests of the downstream
12-bit SAR ADC (**7,078** OPs, using each request's real `.spiceinit` so OP
captures `*_op.raw` are also executed and inspected), comparing `main` against
final v2 (`klu_refine=apply`, with the KCL guard baked in).

| Downstream block group | Decks | `main` failing decks (aborts) | `main` out-of-rail (`>10 V`) | `main` fallbacks (`dyngmin`/`truegmin`/`src`) | v2 failing decks (aborts) | v2 out-of-rail (`>10 V`) | v2 OP methods (`direct`/`dyngmin`) |
| -- | -: | -: | -: | -: | -: | -: | -: |
| Gain-control (405-cap extr.) | 59 | 5 (8) | 0 | 4 / 0 / 0 | **0 (0)** | **0** | 192 / 0 |
| Gain-control (303-cap extr.) | 59 | 6 (10) | 0 | 22 / 0 / 0 | **0 (0)** | **0** | 192 / 0 |
| Comparator preamp (baseline) | 122 | 38 (48) | **1** (`+32.265 V`) | 49 / 5 / 1 | **0 (0)** | **0** | 326 / 10 |
| Comparator preamp (no-cancel) | 122 | 37 (47) | 0 | 42 / 4 / 0 | **0 (0)** | **0** | 336 / 0 |
| Comparator preamp (mismatched) | 122 | 33 (43) | **2** (`+32.265 V`) | 44 / 11 / 0 | **0 (0)** | **0** | 326 / 10 |
| Capacitor DAC (standalone AC) | 53 | 0 (0) | 0 | 0 / 0 / 0 | **0 (0)** | **0** | 302 / 0 |
| Sampling switch | 156 | 0 (0) | 0 | 27 / 0 / 0 | **0 (0)** | **0** | 324 / 18 |
| Input switch | 1,460 | 0 (0) | 0 | 0 / 0 / 0 | **0 (0)** | **0** | 5,040 / 0 |
| Converter-level layout probe | 1 | 0 (0) | 0 | 1 / 0 / 0 | **0 (0)** | **0** | 2 / 0 |
| **Total** | **2,154** | **119 (156)** | **3** | **189 / 20 / 1** | **0 (0)** | **0** | **7,040 / 38** |

Two notable improvements over v1 appear immediately:

1. Running from the `.binpb` requests (with OP captures enabled) revealed that
   **`main` itself already silently converged into the `+32.265 V` BSIM4v5 trap
   on 3 downstream preamp decks** (1 baseline, 2 mismatched), all of which v2
   fixes to `<= 3.300 V`.
2. v2 solves **7,040 / 7,078 OPs (`99.5%`)** by `direct` Newton (up from 7,006
   in v1, cutting `dyngmin` fallbacks from 72 to 38, with **0** `truegmin`,
   **0** `srcstep`, and **0** failures).

#### Downstream reference values under v2

| Case | Reference / spec | `main` (post-#91) | v2 `apply` |
| -- | -- | -- | -- |
| Gain-control code `010`, off-bank current | `11.995 pA` (floating nets clamped) | **failed** (`4` aborts in deck) | `11.9994 pA` (`direct`, 24 iters) |
| Gain-control code `010`, main-bank current | `31.07367 µA` | **failed** | `31.07367 µA` (`direct`, 24 iters) |
| Preamp 120 °C body-bias current (24 conds, `tt` / `ff`) | `0.454 nA` (`tt`) | **failed** (`7` / `5` aborts) | `0.4538–0.4541 nA` (`tt`, 23/24 `direct`, 1/24 `dyngmin`); `0.4507–0.4519 nA` (`ff`, 24/24 `direct`) |
| Preamp 120 °C body-bias current (mismatched `tt` / `ff`) | — | **failed** (`7` / `5` aborts) | `0.5096–0.5100 nA` (`tt`); `0.5063–0.5078 nA` (`ff`), all 48/48 `direct` |
| Preamp kickback code `100`, initial input OP | `2.0625 V` | baseline **failed**; no-cancel `3.435 V` floating node; mismatched `truegmin` (`3.395 V` floating node) | `2.062500000 V`, `vmax = 3.300 V` on all 3 variants (`direct`, 74 / 49 / 71 iters) |
| Preamp kickback code `100`, Cycle-3 residue | `±17 µV` | baseline **failed** | `−2.823 µV` (baseline), `+1.023 µV` (no-cancel), `−3.130 µV` (mismatched) |
| Preamp kickback code `100`, `+2 ns` kick (compare / reset) | `±0.806 mV` | baseline **failed** | `+0.304 / −0.084 mV` (baseline), `+0.314 / −0.081 mV` (mismatched), `+4.960 / +0.018 mV` (no-cancel) |

### M2: Downstream converged-OP differences (`main` vs v2)

Across the **2,035** downstream decks that converged on both `main` and v2
(`both_ok`):

- **Over-tolerance counts:** `255 / 2,035` decks exceed voltage tolerance
  (`reltol * |v| + vntol`, using each deck's `reltol`) and `35 / 2,035` exceed
  current tolerance (`reltol * |i| + abstol`). All `151 / 151` standalone
  capacitor-DAC AC `.raw` files are bit-identical.
- **Distribution across the `2,035` `both_ok` decks:**
  - `max_v_diff`: p50 `2.43 pV`, p90 `2.47 mV`, p95 `105.1 mV`, p99 `134.3 mV`,
    max **`32.264 V`**.
  - `max_i_diff`: p50 `3.41 fA`, p90 `248.8 fA`, p95 `378.3 fA`, p99 `11.84 pA`,
    max **`990.6 pA`**.
- **Breakdown of the largest differences:**
  1. **3 pre-existing `+32.265 V` traps on `main`** (1 baseline preamp, 2
     mismatched preamp): `main` converged silently with a floating internal node
     at `+32.265–32.266 V` and `0.987–0.991 nA` current error; v2 puts every
     node within `[0, 3.300 V]`.
  2. **Converter-level layout probe (`1.142 V`, `18.86 pA`):** genuine alternate
     DC equilibrium on a bistable floating switch gate (`3.299 V` under `direct`
     vs `2.157 V` under `main`'s `dyngmin`, both verified on a well-conditioned
     control; transient top-plate voltage settles to `1.05 µV`).
  3. **Preamp floating internal nodes (`up to 141.7 mV` above the `3.3 V`
     rail):** across baseline, no-cancellation, and mismatched preamps, `main`
     left floating internal nodes at `3.38–3.442 V` (`up to 41.2×` tol), which
     v2 brings back inside `[0, 3.300 V]`.
  4. **Gain-control off-bank DC current errors (`80.08 pA`, `24.06 pA`,
     `20.28 pA`):** on the 303-cap 120 °C extraction, `main` converged by
     `direct` Newton with the **wrong sign** (`−48.87 pA` vs `+31.21 pA`,
     `80.08×` tol); v2 matches the independent well-conditioned control
     (`+31.2132 pA`) to 6 digits.

### M3: False-convergence guard comparison

Four guard configurations were measured on the identical v2 build across **all
2,154 downstream decks (`7,078` OPs)** and **all 6,553 unique repo post-layout
and sign-off requests (`5,746` nominal + `807` mismatch = `51,659` OPs + `2,095`
DC sweeps)**:

- **`none`:** no guard beyond `NIconvTest` + device checks.
- **`kcl` (Candidate A):** nonlinear double-double KCL/KVL check in `NIconvTest`
  (`abstol + reltol * I_ohm + 64 * DBL_EPSILON * M_i`).
- **`rtol` (Candidate B):** temporarily tighten `CKTreltol` to `<= 1e-6` during
  `MODETRANOP` (restoring the deck's `reltol` after `CKTop`).
- **`both`:** both `kcl` and `rtol`.

#### Downstream corpus (`2,154` decks, `7,078` OPs)

| Guard | Failures | `+32.265 V` traps | OP methods (`direct`/`dyngmin`) | Method changes vs `none` | Newton iters (vs `none`) | Skipped solves | GMRES steps | KCL rejects | Sum wall time (vs `none`) |
| -- | -: | -: | -: | -: | -: | -: | -: | -: | -: |
| `none` | 0 | **3** | 7,050 / 28 | — | 96,934 (1.000×) | 7,386 | 226,938 | 0 | 2,761.3 s (1.000×) |
| **`kcl`** | **0** | **0** | **7,040 / 38** | **5** | **101,596 (+4.8%)** | **7,934** | **234,206 (+3.2%)** | **3,768** | **2,768.9 s (+0.3%)** |
| `rtol` | 0 | 0 | 7,054 / 24 | 12 | 97,572 (+0.7%) | 5,930 | 237,644 (+4.7%) | 0 | 2,749.8 s (−0.4%) |
| `both` | 0 | 0 | 7,050 / 28 | 14 | 101,128 (+4.3%) | 6,204 | 242,540 (+6.9%) | 3,002 | 2,747.5 s (−0.5%) |

With `none`, `v2` fixed 1 of `main`'s 3 `+32.265 V` traps (baseline preamp) but
still landed in `+32.265 V` on 1 other baseline preamp deck and the 2 mismatched
preamp decks (`3` traps total). Every guard (`kcl`, `rtol`, `both`) caught all 3
traps (moving them to `dyngmin` with all nodes `<= 3.300 V`; `kcl` triggered
124, 74, and 74 KCL rejects on those 3 decks). The only other 2 downstream decks
whose method changed under `kcl` were 2 sampling-switch decks whose outputs
agreed with `none` to `<= 0.29 µV`.

#### Repository corpus (`6,553` unique requests, `51,659` OPs, `2,095` DC sweeps)

| Guard | Failures | OP methods (`direct`/`dyngmin`/`truegmin`) | Method changes vs `none` | Newton iters (vs `none`) | Skipped solves | GMRES steps (vs `none`) | KCL rejects | Sum wall time: total (nominal / mismatch) |
| -- | -: | -: | -: | -: | -: | -: | -: | -- |
| `none` | 0 | 44,890 / 6,719 / 50 | — | 12,873,474 (1.000×) | 3,475,072 | 14,462,122 (1.000×) | 0 | 12,105.8 s (9,073.3 / 3,032.5) |
| **`kcl`** | **0** | **44,880 / 6,727 / 52** | **27** | **13,173,096 (+2.3%)** | **3,580,132** | **14,757,915 (+2.0%)** | **280,244** | **12,212.3 s (+0.9%; +0.5% / +2.0%)** |
| `rtol` | 0 | 44,874 / 6,741 / 44 | 30 | 12,916,852 (+0.3%) | 2,788,656 | 15,560,772 (+7.6%) | 0 | 12,195.1 s (+0.7%; +0.6% / +1.2%) |
| `both` | 0 | 44,874 / 6,725 / 60 | 48 | 13,212,404 (+2.6%) | 2,876,560 | 15,883,991 (+9.8%) | 272,108 | 12,366.0 s (+2.1%; +2.5% / +1.2%) |

#### Why Candidate A (`kcl`) was chosen

Candidate A (`kcl`) is baked into final v2 without `rtol`:

1. **Direct mathematical test:** checks the true root condition
   `||F(x)|| <= tol` on every DC analysis (`op`, `tranop`, `dc`) at any user
   `reltol`, without silently overriding `.option reltol` (note that standalone
   BSIM4v5 traps survive even `reltol = 1e-5`, so a fixed `reltol` floor is
   fragile).
2. **Zero failures and least disruption:** `0` failures across all `58,737` OPs
   and `2,095` DC sweeps, fewest method changes (`5` downstream / `27` repo vs
   `12 / 30` for `rtol` and `14 / 48` for `both`), fewer GMRES steps (`+2.0%` vs
   `+7.6%` / `+9.8%` on repo), and slightly faster than `rtol` on the nominal
   repo corpus (`+0.5%` vs `+0.6%`).
3. **Improved accuracy on existing repo circuits:** as
   [M5](#m5-repository-post-layout-and-sign-off-corpus-main-vs-v2) shows, the
   KCL guard also caught `main`'s premature `reltol = 1e-3` convergence on
   `ota_low_offset` (`1.27 mV` OP error eliminated) and on `tranop` startup
   transients (`605 pA – 22 nA` `t=0+` glitches eliminated).
4. **Simpler code:** `+8 −4` lines in `niconv.c` and one check in
   `niklurefine.c`, with no `NIiter` / `CKTop` option-mutating wrapper.

#### What the KCL guard does not catch

- **Genuine alternate DC equilibria:** on a bistable floating net where KCL
  holds to machine precision at two distinct voltages (such as the converter
  probe's `3.299 V` vs `2.157 V` gate equilibrium), both states are valid roots
  and pass the guard.
- **Imbalances below the tolerance floor:** any non-root residual smaller than
  `abstol + reltol * I_ohm + 64 * DBL_EPSILON * M_i` passes. On a node tied to a
  `1 µΩ` power rail at `1 V`, the representation-roundoff term is
  `64 * 2.22e-16 * 1e6 A ≈ 14.2 nA`, which would mask a nanoampere leak on that
  rail (though a rail tied to a voltage source cannot float to `32 V`).
- **Zero-crossing model artifacts:** if a compact model extrapolates outside its
  valid region with an actual spurious zero crossing (`I(V) = 0`), KCL is
  satisfied there and the guard accepts it.
- **Non-KLU or non-DC solves:** SPARSE solves, transient time steps,
  `tran ... uic`, `ac`, and `noise` do not invoke the guard.

### M4: Cost (quiet single-threaded medians and corpus totals)

Single-threaded quiet CPU medians (3–5 repetitions per benchmark, quiet
`v2_apply` without `klu_refine_debug`):

| Benchmark | Reps | `main` | `v2_off` (vs `main`) | `v2_apply` (vs `main`) | Notes |
| -- | -: | -: | -: | -: | -- |
| `ota_low_offset` (`sky130A`, OP) | 5 | 4.711 s | 4.725 s (1.003×) | **3.066 s (0.651×)** | Faster OP convergence |
| `ota_low_offset` (`sky130A`, 401-pt DC sweep) | 3 | 3.990 s | 3.964 s (0.994×) | **6.842 s (1.715×)** | 6,087 solves, 10,314 GMRES, 0 skipped |
| `ota_low_offset` (`gf180mcuD`, 401-pt DC sweep) | 3 | 0.518 s | 0.518 s (1.001×) | **0.948 s (1.832×)** | 12,183 solves, 22,539 GMRES, 260 skipped |
| `resistor_preamp` (`sky130A`, mismatch DC sweeps) | 3 | 5.564 s | 5.166 s (0.929×) | **7.188 s (1.292×)** | DC-sweep heavy |
| `double_tail` (`sky130A`, long `tran`) | 5 | 4.863 s | 5.441 s (1.119×) | **5.045 s (1.038×)** | Down from `1.29×` in v1 |
| `buck_stage` (`sky130A`, long `tran`) | 5 | 19.617 s | 20.901 s (1.065×) | **19.606 s (0.999×)** | Zero transient-step overhead |
| Downstream preamp (long `tran`) | 5 | 3.615 s | 3.414 s (0.944×) | **3.440 s (0.952×)** | Down from `1.34×` in v1 |
| Downstream sampling switch (`tran`) | 5 | 0.023 s | 0.023 s (1.001×) | **0.023 s (1.017×)** | Noise floor |

Across full corpora (parallel wall-time sums, quiet `v2_apply` vs `main`):

- **Downstream `2,035` `both_ok` decks:** `2,433.6 s -> 2,420.1 s` (**`0.994×`**
  overall: gain-control `0.860–0.865×`, converter probe `0.653×`, preamps
  `0.980–1.011×`, sampling switch `0.995×`, input switch `1.019×`, capacitor DAC
  `0.979–1.058×`). Including the 119 decks that aborted early on `main` and now
  run full transients under v2, the all-2,154 total is `2,704.9 s -> 2,886.1 s`
  (`1.067×`).
- **Repository `6,553` unique requests:** `12,679.3 s -> 13,534.3 s`
  (**`1.067×`** overall). Transient-heavy blocks stay at `~0.88×–1.02×`
  (`buck_stage 0.883×`, `double_tail 0.953×`, `strongarm 0.994×`,
  `double_tail_procedural 1.000×`, `strongarm_four_tracks 1.014×`,
  `power_switch 1.016×`), while DC-sweep-heavy OTAs and preamps account for the
  overhead (`resistor_preamp 1.264×`, `ota_low_offset 1.350×`, `ota 1.361×`,
  `preamp 1.461×`, `ota_fast 1.656×`).

**DC-only result:** Scoping refinement to `MODEDC` completely eliminated the
`1.29×–2.48×` v1 transient slowdown (`0.95×–1.04×` now). The remaining cost
concentration is exclusively long `dc` sweeps (`MODEDCTRANCURVE`), which are
also the critical path of `bazel test //...` (`ota_low_offset` `sky130A`:
`1.72×`).

### M5: Repository post-layout and sign-off corpus (`main` vs v2)

Measured across **all 6,553 unique** post-layout and sign-off `SessionRequest`s
in `bazel-bin/blocks/` (`5,746` nominal + `807` mismatch, both PDKs, quiet
`v2_apply` vs `main`, reproducible via
`bazel run //third_party/ngspice:klu_refine_study -- repo`):

- **Reliability and quietness:** `0 / 6,553` failures on `main`, **`0 / 6,553`**
  failures on v2, **`0 / 6,553`** quiet-mode violations (`klu_refine:` never
  appeared on stderr).
- **Rawfile accounting:** **`53,934`** common `.raw` files (`12,414`
  bit-identical, `2,185` complex AC, `0` missing, `0` only-one-side, `0`
  unreadable); `1,922` `.raw` files across `1,407` requests exceed strict
  pointwise tolerance (`reltol * max(|a|, |b|) + vntol/abstol`).

Separating `max_abs` from `max_ratio` by output kind (with representative diffs
verified against an independent `reltol = 1e-9` reference on `main`):

| Output kind | Representative block & signal | `max_abs` (`main` -> v2) | `max_ratio` (× tol) | Diagnosis (verified against `reltol = 1e-9`) |
| -- | -- | -- | -: | -- |
| **`dc` / `op` voltages** | All 6,553 requests | **0 files over tol** | — | Zero saved DC/OP voltage diffs exceed tolerance. |
| **`dc` / `op` currents** | `buck_stage` (`sky130A`) `i(vvdd)` | `76.54 pA` (`−2.663 -> −2.587 nA`) | `76.34×` | Driven milliohm-rail KCL error fixed; switching-energy spec unchanged (M7). |
| **`dc` / `op` currents** | `power_switch` (`sky130A`) `i(vvdd)` | `16.30 pA` (`−1.201 -> −1.185 nA`) | `16.28×` | Driven milliohm-rail KCL error fixed; off-current spec reads load current, unchanged (M7). |
| **`dc` / `op` currents** | `buck_stage` (`gf180mcuD`) `i(vvdd)` | `1.58 pA` (`−953.1 -> −954.7 pA`) | `1.58×` | Driven-rail KCL fix. |
| **`dc` / `op` currents** | `ota_low_offset` (`sky130A`, `reltol=1e-9`) `i(vvdd)` | `1.75 pA` (on `27.36 µA`) | `1.70×` | Tight `reltol=1e-9` solver tolerance (`1.03 pA`). |
| **Captured OP (`*_op.raw`) V** | `ota_low_offset` (`gf180mcuD`) `v(xdut.x)` | **`1.271 mV`** (`1.56696 -> 1.56823 V`) | `494.9×` | `main` stopped early at `reltol = 1e-3`; v2 (`1.568233302 V`) matches `reltol = 1e-9` (`1.568233302 V`) to 10 digits (4 extra iters from KCL guard). |
| **Captured OP (`*_op.raw`) V** | `ota_fast` (`gf180mcuD`) `v(inn)` | `301.3 µV` (`1.65687 -> 1.65717 V`) | `143.8×` | Same KCL-guard tightening of `reltol = 1e-3` OP capture (also `ota`, `ota_low_offset` `sky130A` `19–42 µV`). |
| **Captured OP (`*_op.raw`) I** | `inverter_x3` / `inverter` (`sky130A`, `hot_carriers`) `i(vvmetered1_g)` | `6.92 pA` / `2.75 pA` -> **`0.0 A`** | `6.87×` / `2.74×` | Driven-rail gate-ammeter KCL error eliminated to exact zero. |
| **Captured OP (`*_op.raw`) I** | `strongarm_four_tracks` (`sky130A`, `hot_carriers`) `i(vvmetered5_d)` | `8.10 pA` (`−5.47 -> +2.63 pA`) | `8.05×` | Wrong sign on metered drain current fixed. |
| **Transient startup (`t=0+`)** | `power_switch` (`gf180mcuD` / `sky130A`) `i(vvsleep)` | `21.96 nA -> −14.9 fA` / `9.68 nA -> −65.2 fA` | `956×` / `906×` | KCL guard eliminated `t=0+` capacitive ringing from `main`'s loose `reltol = 1e-3` `tranop` (matches `reltol = 1e-9` fA-level reference; same on `inverter_x3` `3.59 nA -> −4.14 pA`, `current_dac` `+605 pA -> −1.18 fA`, `folded_cascode` `−2.27 nA -> +0.29 pA`). |
| **Transient vertical edge** | `double_tail` (`gf180mcuD`) `v(outn)` / `i(vvdd)` | `157.6 mV` / `39.4 µA` | `290×` / `1,943×` | Sub-ps / few-ps timing shift on vertical regenerative latch edge from refined floating-tail `tranop` (also `strongarm`, `strongarm_four_tracks`, `double_tail_procedural`); all comparator timing/offset/energy specs pass in M7. |

### M6: Wires-only ablation

To test whether the 7 BSIM4/BSIM3/diode loader hunks can be omitted, we built a
wires-only binary with identical v2 double-double GMRES and KCL guard (`RES`
deferred, zero device-loader edits) and ran all **2,154** downstream decks:

| Downstream block group | Wires-only failing decks (aborts, failed OPs) | Wires-only `truegmin` OPs | Full v2 failing decks (aborts) |
| -- | -: | -: | -: |
| Gain-control (405-cap extr., incl. code `010`) | **3** (4 aborts, 8 failed OPs) | 0 | **0 (0)** |
| Gain-control (303-cap extr.) | **3** (4 aborts, 8 failed OPs) | 0 | **0 (0)** |
| Comparator preamp (baseline, 120 °C body) | **1** (2 aborts, 4 failed OPs) | 6 | **0 (0)** |
| Comparator preamp (no-cancel) | **1** (1 abort, 2 failed OPs) | 6 | **0 (0)** |
| Comparator preamp (mismatched) | **1** (3 aborts, 6 failed OPs) | 4 | **0 (0)** |
| **Total (all 2,154 decks)** | **9 failing decks (14 aborts, 28 failed OPs)** | **16** | **0 (0)** |

Without the KCL guard (`none`/`rtol`), the same 9 decks fail with 17 aborts and
34 failed OPs. **Conclusion:** MOSFET internal diffusion/gate/body ohmic series
conductances (`gdpr`/`gspr`/`geltd`/`rbodyMod`) cause floating-net cancellation
even when every external wire resistor is deferred. The BSIM4/BSIM3/diode
deferrals cannot be dropped.

### M7: End-to-end suite (`klu_refine=off` and temporary `klu_refine=apply` trial)

1. **Committed default (`klu_refine=off`):**
   - Command:
     `timeout -k 60 -s INT 3600 bazel test //... --keep_going --jobs=16`
   - Result: **`8,281 / 8,281` tests pass** (`1,137.0 s` wall, `105.2 s`
     critical path; `//framework_tests/...` and `//third_party/ngspice/...` 100%
     pass).
2. **Temporary local trial with `klu_refine=apply` in
   `ledare/sim/compile/deck.rs` (reverted immediately after):**
   - Result: **`8,264 / 8,281` tests pass, `17` fail** (`1,554.4 s` wall,
     `180.8 s` critical path — the critical-path increase is `ota_low_offset`
     `sky130A`'s extracted DC sweeps from M4).
   - **Exact classification of all 17 failures (`0` real simulation, spec, or
     sign-off failures):**
     - **6 deck-text / manifest / SHA-256 golden tests** (purely because
       `.options klu` changed to `.options klu klu_refine=apply`):
       `//ledare/spec/measurements/framework:decks_test`, `compile_rust_test`,
       `compile_protocol_test`,
       `//ledare/tests/bench_geometry_test:bench_geometry_test` (manifest
       SHA-256), `//ledare/spec:combined_test` (simulation comparison passed;
       only the digest-sort position assertion on line 422 shifted because the
       deck SHA-256 changed), and
       `//ledare/spec/measurements/framework:captured_test` (live
       capture-vs-uncaptured byte-identity passed; only historical x86_64 `.raw`
       SHA-256 hashes differed).
     - **10 Rust-vs-Python / recorded x86_64 float golden tests:** 4
       `//framework_tests/private:python_baselines_{double_tail,ota}_{gf180mcuD,sky130A}_actions_test`
       and `//ledare/signoff:fixture_pools_test` (comparing Rust-compiled
       `apply` against unedited Python-compiled `off`, e.g. `9e-14` relative
       diff), plus the 5 sign-off `*_recordings_test` targets (`diode_bias`,
       `high_voltage_wells`, `hot_carriers`, `resistor_currents`, `voltages`),
       whose recorded x86_64 floats shifted by `1.99e-15` to `1.96e-11`
       relative.
     - **1 pre-existing flaky upstream parser test:**
       `//ledare/sim:external_spice_ngspice_test` (`test_temper`, which does not
       pass `.options klu` and tests that upstream ngspice segfaults on a node
       named `TEMPER`). Direct 30-run checks confirmed stock `main` itself exits
       `rc = 1` instead of `SIGSEGV` in `1 / 30` runs, and re-running the Bazel
       target 5 times on v2 passed `5 / 5`.
   - **Block specs (`114 / 114` targets, `1,560 / 1,560` checks, exact
     same-commit comparison against `off`):**
     - **`1,560 / 1,560` PASS (`0` status changes)**; `1,395 / 1,560` checks
       printed identically; `0` changes to any `buck_stage` or `power_switch`
       spec.
     - **Every spec check whose printed margin moved (`7 / 1,560`):**

| Target | Spec check | `off` worst (margin) | `apply` worst (margin) | Margin delta |
| -- | -- | -- | -- | -: |
| `//blocks/ota:ota_low_offset_gf180mcuD` | `test_operating_point/systematic_offset` | `0.882447 mV` (`+82.4%`) | `0.882873 mV` (`+82.3%`) | `−0.1%` |
| `//blocks/double_tail:double_tail_gf180mcuD_postlayout` | `test_systematic_offset/systematic_offset` | `0.782567 mV` (`+21.7%`) | `0.783757 mV` (`+21.6%`) | `−0.1%` |
| `//blocks/ota:ota_low_offset_sky130A` | `test_frequency_response/dc_gain` | `47.2809 dB` (`+7.28094 dB`) | `47.2808 dB` (`+7.28084 dB`) | `−0.0001 dB` |
| `//blocks/miller_ota:miller_ota_sky130A` | `test_output_swing/dc_gain_at_output_high` | `58.7036 dB` (`+4.51822 dB`) | `58.7036 dB` (`+4.51824 dB`) | `+0.00002 dB` |
| `//blocks/ota:ota_sky130A` | `test_frequency_response/dc_gain` | `43.3529 dB` (`+3.35295 dB`) | `43.3529 dB` (`+3.35294 dB`) | `−0.00001 dB` |
| `//blocks/ota:ota_low_offset_sky130A_postlayout` | `test_frequency_response/dc_gain` | `47.2011 dB` (`+7.20106 dB`) | `47.2011 dB` (`+7.20105 dB`) | `−0.00001 dB` |
| `//blocks/resistor_preamp:resistor_preamp_sky130A_postlayout` | `test_frequency_response/gain` | `13.9897 dB` (`+3.98968 dB`) | `13.9897 dB` (`+3.98967 dB`) | `−0.00001 dB` |

```
 - The remaining `158` checks with printed-text changes are last-digit
   shifts or `1e-9..1e-7` finite-difference gradient sensitivities (all at
   `+100.0%` margin).
```

- **Non-spec block tests (`1,354` targets, including all sign-off checks):** `0`
  failures and `0` substantive report changes (only `1e-16..1e-14 mA/µm`
  zero-current noise at `0.00` of limit, symmetric tie-breaks between identical
  peak values, and sub-ps prints in `strongarm_history_test`).

______________________________________________________________________

## Review of this study

An independent review and rerun on 2026-12-04 at v1
(`28e8e090d0453d020d6bad81fdf30d637dfcbb25`) confirmed option `off` parity, the
`119 -> 0` downstream convergence result, the independent forced-source two-PMOS
accuracy across `1 mΩ..1 kΩ` × `nrd = {0, 0.2}`, stock ngspice ownership of the
`+32.265 V` trap, and the `buck_stage`/`power_switch` rail current diffs, while
identifying two prototype defects and four study corrections. Every item is
resolved in v2:

| Review item (at `28e8e090d`) | Resolution in v2 |
| -- | -- |
| **Defect 1:** plain-double residual + no acceptance check made exact `cancel.cir` worse (`−1 nA` -> `−7 nA`). | Fixed with Knuth `TwoSum` + Dekker `TwoProd` 106-bit double-double residual (`#pragma STDC FP_CONTRACT OFF`) and strict residual-improvement acceptance guard. Regressed by `cancel.cir` in `klu_refine_test.py` (`−1.000000000 nA`). |
| **Defect 2:** `measure` mode changed load order on shared nodes (`order-active.cir` and BSIM4 `rbodyMod = 2`); `SetExact` duplicated model diagonal formulas. | Removed `measure`, `measure_solve`, and `CKTkluRefineSetExact` completely. Single per-load `CKTkluRefineActive` flag; `apply` solves both orderings of `order-active.cir` to exact `1.0 V`; BSIM4/BSIM3/diode hunks cut by ~35%. |
| **Correction 1:** `over_points` vs `over_pts` key mismatch in harness. | `klu_refine_study.py` rewritten for v2 (`known`/`repo`/`cost`), comparing `apply` directly against a baseline binary with full rc/abort/rawfile checks and default `--workers 1`. |
| **Correction 2:** transient `0 / 37.76 M` counter only checked last-solve voltage steps, not waveforms. | v2 drops transient-step refinement completely (`dctran.c` removed) and compares full transient waveforms end-to-end in M5 (`6,553` repo requests) and M7 (`8,281` tests). |
| **Correction 3:** rail-current multiples included relative tolerance, and `power_switch` / `buck_stage` specs were not checked end-to-end. | M5 reports `max_abs` and `max_ratio` separately, notes `power_switch` reads load current, and M7 verifies all `1,560` block specs end-to-end (`0` `buck_stage` or `power_switch` spec changes). |
| **Correction 4:** DC-only variant and KCL convergence check were unbuilt proposals needing a milliohm-rail roundoff bound. | Both are built, tested (`rail.cir` + hermetic BSIM4v5 trap + `tran ... uic`), and measured across M1–M7. |

______________________________________________________________________

## What is not covered and recommendation

### Remaining gaps

| Gap | Risk / impact | Recommended handling |
| -- | -- | -- |
| **SPARSE solver** (used by `Noise` and non-KLU decks) | Floating-net chains err even more on SPARSE (`−244.5 mV` vs `+2.64 mV`). | Out of scope unless a SPARSE analysis hits floating-net failures; the same operator works over SPARSE if ever needed. |
| **Complex solves (`ac`, `noise`)** | At `w > 0`, `j*w*C >> gmin` except at very low frequency (`w*C <= 1e-11` S). | Leave unpatched unless a low-frequency AC deck triggers cancellation. |
| **BSIM4 `rdsMod = 1` and other device models** (BJT `rb`/`rc`/`re`, JFET, MOS1–9, SOI, VBIC, HiSIM, OSDI, diode self-heating) | Not deferred. Neither `gf180mcuD` nor `sky130A` uses `rdsMod = 1` on standard FETs. | Check new PDKs at onboarding; `CKTkluRefineDeferBranch` makes adding a model ~15 lines if needed. |
| **Long `dc` sweeps (`MODEDCTRANCURVE`)** | `ota_low_offset` 401-pt DC sweeps slow down `1.72×–1.83×` (extending `bazel test //...` critical path from `105 s` to `181 s`), while `0 / 6,553` repo requests had a `dc` voltage diff over tol. | Acceptable at `+6.7%` total CPU across the repo, or a small follow-up can gate `MODEDCTRANCURVE` to refine only when Newton stalls (or drop `MODEDCTRANCURVE` if floating-net DC sweeps are not needed). |
| **Limits of the KCL guard** | Does not catch genuine bistable equilibria, imbalances below `abstol + reltol * I_ohm + 64 * eps * M_i`, or zero-crossing model artifacts. | Inherent to a local root test; document clearly. |
| **macOS arm64 measurement** | M1–M7 ran on Linux x86_64 (`klu_refine_test.py` avoids last-bit assertions). | Run `//third_party/ngspice:klu_refine_test` and a spot-check of M4 on macOS CI before enabling globally. |
| **Ngspice upgrade maintenance** | Carries a 2,470-line patch touching 21 files (including 7 device loaders). | Keep isolated behind `klu_refine.patch` and consider upstreaming `niklurefine.c` + the deferral hooks. |

### Recommendation

**Adopt v2 (Option C: DC-only compensated branch-wise refinement with the
nonlinear KCL/KVL guard).**

Compared to leaving `main` unchanged (Option A: `119` failing downstream decks,
`3` silent `+32.265 V` traps on `main`, `80 pA` wrong-sign DC currents,
`16–77 pA` driven-rail KCL residuals) or relaxing convergence on floating nodes
(Option B: misses converged wrong currents and leaves `tranop` broken while
still requiring the same device-loader split):

- v2 achieves **`100.0%`** convergence (`0` failures, `0` aborts, `0`
  out-of-rail nodes) across all `2,154` downstream decks and all `6,553`
  repository requests (`58,737` OPs + `2,095` DC sweeps), with `99.5%` of
  downstream OPs solved by `direct` Newton.
- Transient overhead is eliminated (`0.95×–1.04×`), total repo simulation CPU is
  **`1.067×`**, and downstream `both_ok` time is **`0.994×`**.
- End-to-end across all `8,281` repository tests, **`114 / 114` block spec
  targets (`1,560 / 1,560` checks)** and all sign-off checks pass with at most
  `0.1%` margin movement on 2 offset checks and `<= 0.0001 dB` on 5 gain checks.

**Next step for adoption (in a separate PR, after this opt-in prototype merges
and macOS CI passes):** enable `klu_refine=apply` in both the Rust and Python
deck emitters, refresh the 16 pinned deck/recording goldens, and optionally
evaluate stall-only refinement on `MODEDCTRANCURVE` if `ota_low_offset`'s
`1.72×` DC-sweep critical path matters.
