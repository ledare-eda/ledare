<!--
SPDX-FileCopyrightText: Lumiary AB
SPDX-License-Identifier: Apache-2.0
-->

# Proposal: branch-wise residual refinement for KLU linear solves

Status: v4 opt-in prototype and measurement study on 2026-12-04, on `main` after
PR #91 (`6ad8c462ce37de03a34ff547e1f6125d512c6c9b`, merged, which removed
ngspice's transient operating-point fallback). The prototype lives in
[`third_party/ngspice/klu_refine.patch`](../../third_party/ngspice/klu_refine.patch)
and is **off by default** (`klu_refine=off`, `klu_refine_kcl=off`). Neither
compiled decks nor `ledare/sim` nor any block, bench, limit, or golden is
changed in this PR; the adoption decision follows this study.

v4 is a targeted fix to v3 (`1a90d424c`), resolving both blocking findings and
related items from the [partial v3 review](#review-of-v1-v2-and-partial-v3)
without rewriting v3's design:

- Replaces unconditional deferral with the online **running-value invariant**
  (`|Ax| <= |Ax + F|` on every CSC entry): each handled stamp is kept apart in
  double-double `F` only while `|Ax| <= |Ax + F + val|` still holds, and is
  otherwise added in place to `Ax` with Knuth `TwoSum` error compensation into
  `comp`, so every device stamp sees a running value no larger in magnitude than
  on `main` while every handled stamp stays exact (fixing `mixed.cir` and
  `mixed_with_1ohm` with zero fallbacks).
- Defers `bsim4v5`, `bsim4v6`, and `dio` internal series resistances right after
  each instance's own nonlinear stamps (matching stock, where `gdpr`/`gspr` are
  combined with the same instance's nonlinear terms), so negative differential
  conductance on a transistor's private internal `#drain`/`#source`/`#body` node
  at an extreme Newton iterate is already in `Ax` and handled in place rather
  than triggering spurious fallbacks.
- Removes `KLUretrySnapshot` and non-transactional `CKTload` replay completely
  from `niiter.c` (also eliminating the `retry_snap.state0` leak on `CKTload`
  error and the XSPICE `mif.h` include), replacing it with a **single no-replay
  stock-compatibility fallback rule** (`fb_inv`, `fb_sing`, `fb_nonfin`): leave
  `CKTrhs = CKTrhsOld`, set `CKTnoncon = 1` and `NISHOULDREORDER`, and run the
  rest of that `NIiter` call on the unmodified stock path.
- Proves exact carry-over of v3's M1–M7 results: across all `2,154` downstream
  requests and all `6,553` repository requests under both `klu_refine_kcl=off`
  and `klu_refine_kcl=on` (`122,024` `.raw` files total), v4 produces **100%
  byte-identical raw files to v3**, **0 fallbacks**, and **0 v3 stock retries**,
  and updates single-threaded M4 cost benchmarks for v4's per-stamp checks.

## The question and background

Does ngspice's double-precision cancellation error on nets with no DC path
matter in realistic extracted circuits, and if it does, does correcting it
inside the linear solve work cleanly without regressing existing simulations?

When a floating or weakly held net contains low-resistance wire branches, closed
switches, controlled conductances, or MOSFET/diode internal series conductances
`G` alongside tiny off-device conductances `g` (typically `gmin = 1e-12` S),
forming `G + g` in one binary64 double inside the nodal matrix discards `g`'s
low bits. In a linear solve that shifts the net's common-mode voltage; inside
Newton iteration the rounding flips from step to step and prevents convergence.
After PR #91 merged on `main`, such operating points fail honestly instead of
silently returning the end of a 10 µs transient fallback.

The v1 prototype (`28e8e090d`) established that `119 / 2,154` extracted decks
(`156` aborted analyses) of a downstream 12-bit SAR ADC failed OP convergence on
`main`, and that branch-wise refinement eliminated all 119 failures while
showing transient time steps did not need refinement (`0 / 37.8 M` steps
affected, because `C / h >> gmin`). v2 scoped refinement to DC solves only and
added double-double residual evaluation, an acceptance guard, and an always-on
KCL guard. An independent review of v2 (`6313f25f5`) found two analytic blockers
(`switch.cir` and `switchdiode.cir`), a missing SPDX header, over-broad device
loader hunks, an un-gated KCL guard (`overflow.cir`), and harness/attribution
errors, all fixed in v3 (`1a90d424c`). A partial review of v3 found two further
blockers — an `A_dev` stamp lost when an unhandled negative conductance
cancelled a kept-apart switch (`mixed.cir`), and a non-transactional `CKTload`
replay in `NIiter` — both resolved cleanly in v4.

## What v4 builds

[`third_party/ngspice/klu_refine.patch`](../../third_party/ngspice/klu_refine.patch)
(**19 files, 2,687 lines, `+2,213 −29`**, leading SPDX header
`BSD-3-Clause AND LicenseRef-BSIM4-Legacy`, zero SuiteSparse/KLU files touched),
documented in
[`third_party/ngspice/README.md`](../../third_party/ngspice/README.md#patches)
and regressed by
[`third_party/ngspice/klu_refine_test.py`](../../third_party/ngspice/klu_refine_test.py)
and
[`third_party/ngspice/klu_refine_pdk_cards_test.py`](../../third_party/ngspice/klu_refine_pdk_cards_test.py),
implements five design pillars:

### Running-value property and single fallback rule

> **Every device stamp is added to a running value no larger in magnitude than
> on `main`, and every handled stamp is exact.**

Activation is decided once per `CKTload` in `CKTkluRefineBeginLoad`: active only
under `.options klu` when `klu_refine=apply` and `CKTmode & MODEDC`, excluding
`MODEINITSMSIG` and `MODETRANOP && MODEUIC`, and inactive for the rest of any
`NIiter` call that has triggered the fallback rule below. When `klu_refine=off`
(the default), or on any transient time step, `tran ... uic`, `MODEINITSMSIG`
load, complex `ac`/`noise` solve, or SPARSE solve, ngspice executes the
unmodified stock path with zero diagnostic output.

When `ckt->CKTkluRefineActive == 1`:

1. **Online running-value invariant in stock load order (`cktload.c`,
   `resload.c`, `swload.c`, `cswload.c`, `vccsload.c`, `b4v5ld.c`, `b4v6ld.c`,
   `dioload.c`, `niklurefine.c`):**
   - `CKTload` runs in **unmodified stock device order** (no `RES` reordering).
     Every handled linear conductance element — `RES`, `SW`, `CSW`, `VCCS`,
     `rshunt`, `CKTdiagGmin`, plus the linear internal ohmic branches reachable
     in the pinned PDKs (`bsim4v5` `gdpr`/`gspr` when `rdsMod == 0` and
     `rbodyMod` body resistors; `bsim4v6` `gdpr`/`gspr` when `rdsMod == 0`;
     `dio` `gspr` when `!selfheat`) — is processed as a 4-terminal conductance
     quad `(pos, neg, cpos, cneg, g, pp, nn, pn, np)`. In `b4v5ld.c`,
     `b4v6ld.c`, and `dioload.c`, each instance stamps its own nonlinear terms
     first and then passes its internal series conductances to
     `CKTkluRefineDeferBranch` (matching stock, where `gdpr`/`gspr`/`rbody` are
     summed inside the same expression as that instance's nonlinear terms, so a
     negative differential conductance on a private internal `#drain`/`#source`/
     `#body` node at an extreme Newton iterate is already in `Ax` before the
     invariant check).
   - For each CSC matrix entry `k`, let `Ax[k]` be what device loaders (and any
     in-place handled stamps) have written into `KLUmatrixAx[k]` so far, `F[k]`
     the exact normalized double-double sum (`acc_hi[k]`, `acc_lo[k]`) of
     handled stamps kept apart so far, and `comp[k]` the lazily allocated exact
     double-double sum of Knuth `TwoSum` rounding errors from handled stamps
     added in place to `Ax[k]`. On stock `main`, the running value is `Ax + F`
     (up to stock's own rounding). The online invariant is
     **`|Ax| <= |Ax + F|`** (evaluated without overflow or underflow by
     `invariant_holds_dd`).
   - **At each handled stamp `g`, in stock load order:** first check
     `|Ax| <= |Ax + F|` on every matrix entry touched by the stamp. Keep an
     entry's stamp apart (`F += val`, exact) if `|Ax| <= |Ax + F + val|` still
     holds afterwards; when all touched entries are kept apart, record the full
     branch quad in `st->quads` for exact branch-wise residual evaluation.
     Otherwise add each failing entry's stamp **in place** to `Ax` (as `main`
     does), accumulate its exact Knuth `TwoSum` rounding error into `comp`,
     increment `inplace`, and verify that `|Ax| <= |Ax + F|` still holds (any
     kept-apart entries of a split quad are recorded as single-entry quads in
     `st->quads`).
   - **At the end of `CKTload` (after all devices and `rshunt`, before
     `CKTdiagGmin`):** `CKTkluRefineSnapshotAndStamp` checks `|Ax| <= |Ax + F|`
     on every entry with a non-zero `F`. If every check passes, it snapshots
     `Ax`, folds any non-zero `comp` into double-double `(ax_dev, ax_dev_lo)`,
     adds `CKTdiagGmin` to diagonal accumulators, and writes each touched CSC
     entry once as `rounded(Ax + comp + F + CKTdiagGmin)` into `KLUmatrixAx`.
     `.nodeset` and `.ic` row overrides are mirrored into `ax_dev` (clearing
     `ax_dev_lo` on overridden rows) with `CKTdiagGmin` re-applied on overridden
     diagonals to match stock `LoadGmin_CSC`; `NIiter` sets
     `KLUloadDiagGmin = 0` when active so `CKTdiagGmin` is stamped once.
   - **Why the end-of-load check suffices for unhandled device stamps arriving
     between two handled stamps:** suppose a large unhandled device stamp
     arrives and cancels `F` (breaking `|Ax| <= |Ax + F|`), and a small
     unhandled device stamp then arrives and is rounded away in `Ax` while
     `main` keeps it. No subsequent large unhandled device stamp can restore
     `|Ax| <= |Ax + F|` without `main` rounding away that same small stamp too
     (since restoring the magnitude ratio requires shifting the running sum back
     to the large scale). Therefore any unsafe loss of a device stamp leaves the
     invariant visibly broken at the next handled stamp or at the end-of-load
     check.
   - **What this property does not cover:** cases where `main`'s own rounding
     errors happen to cancel each other, so eliminating one of them leaves the
     other; nonlinear device Jacobians already summed inside `A_dev`;
     independent RHS currents (`b` arrives rounded in `CKTrhs`); and non-pinned
     device models (BSIM3, BSIM4.7/4.8, BJT, JFET, SOI, VBIC, HiSIM, OSDI, diode
     self-heating, BSIM4 `rdsMod = 1` / `rgateMod != 0`).
   - **Why a dual stock-order and corrected matrix cannot be built from a single
     `CKTload`:** unhandled device loaders write directly into `KLUmatrixAx`, so
     a single load pass accumulates their stamps either interleaved with the
     handled stamps (stock order) or kept apart from them, never both at once.
2. **Single fallback rule, with no replay (`niiter.c`, `niklurefine.c`):**
   - If the running-value invariant is found broken at any check (`fb_inv`), or
     the corrected matrix cannot be factored (`SMPreorder` returns `E_SINGULAR`,
     `fb_sing`), or the solve produces a non-finite entry in `CKTrhs`
     (`NIkluRefineHasNonFiniteRhs`, including `KLU_refactor`'s silent 1x1
     zero-pivot path, `fb_nonfin`):
     1. That iteration leaves the solution unchanged (`CKTrhs = CKTrhsOld`,
        copied over all `KLUmatrixNrhs` entries), skips factorization/solve/
        refinement/`NIconvTest` for the rest of the iteration, sets
        `CKTnoncon = 1` and `NISHOULDREORDER`, and increments the matching
        fallback counter (`fb_inv`, `fb_sing`, or `fb_nonfin`).
     2. `stock_for_iter` is set to `1`, so **the rest of this `NIiter` call runs
        on the unmodified stock path** (stock `CKTload`, stock factorization
        with `KLUloadDiagGmin = 1`, no GMRES refinement, no `klu_refine_kcl`
        check).
   - Because the next iteration's `CKTload` at the unchanged iterate is an
     ordinary Newton iteration with a zero step, no device state needs to be
     snapshotted or restored, `CKTload` is never replayed, XSPICE/device
     initialization runs once, and `KLUretrySnapshot` (along with its `mif.h`
     include and `retry_snap.state0` leak path) is gone.
   - **Stock-compatibility policy:** after a fallback, the solve is `main`'s
     from that iterate on. For a genuinely inconsistent equation such as
     `0 * x = 1e-15` where stock sequential rounding leaves a 1-ULP artifact,
     this policy intentionally reproduces what `main` returns rather than
     aborting where `main` returned a finite value.
3. **Compensated branch-wise residual and restarted GMRES (`niklurefine.c`):**
   - Floating-point contraction is disabled explicitly for both Clang
     (`#pragma STDC FP_CONTRACT OFF`) and GCC
     (`#pragma GCC optimize("fp-contract=off")`), with `#error` under
     `__FAST_MATH__` or any compiler that cannot guarantee contraction-off.
     Disassembly verified zero FMA instructions in all `niklurefine` functions
     in the built `ngspice` binary.
   - `dd_add` uses full Knuth `TwoSum` for both summation and renormalization so
     `(hi, lo)` remains strictly normalized (`|lo| <= 0.5 * ulp(hi)` and
     `hi == 0 ==> lo == 0`) even after near-total cancellation.
   - `eval_exact_dd` evaluates
     `r = b - (A_dev + comp) * x - diag(CKTdiagGmin) * x - sum_q g_q * (x_cpos - x_cneg)`
     using Knuth `TwoSum` double-double summation per row and exact `TwoProd`
     (Dekker split for `|a|, |b| < 1e150`, `|p| > 1e-290`, falling back to C99
     `fma(a, b, -p)` outside that range). When `n_comp == 0`, `ax_dev_lo` is
     never allocated or read. Note this is a **compensated double-double
     residual**, not an infinite-precision accumulator: `b` and `A_dev` arrive
     rounded in binary64, and multiple double-double additions round at ~106
     bits.
   - If the plain KLU solution satisfies
     `cur_z_stop <= 1.0 && cur_r_eff <= 1.0`, GMRES is skipped immediately
     (`skipped` counter). Otherwise left-preconditioned restarted GMRES
     (`M = 32`, up to 6 outer cycles, twice-is-enough MGS with
     overflow/underflow-safe scaled `vec_norm2` and `vec_dot_scaled`, current
     unknowns scaled by `vntol / abstol`, KLU's existing LU as preconditioner)
     computes a candidate `x_work`.
   - **What the acceptance rule guarantees and does not guarantee:** candidate
     `x_work` is accepted into `x_best` (and later published into `CKTrhs`)
     **only** on strict Pareto improvement of `(r_eff, z_tol)` computed against
     `x_best`-fixed tolerances (preventing candidate-scale gaming), or exact
     `r_max == 0`. This guarantees that published updates never worsen the
     evaluated compensated residual or preconditioned residual norm, and never
     publish non-finite values. It does **not** guarantee convergence or a
     forward-error bound if KLU's preconditioner `M` is severely corrupted by
     cancellation, nor does it detect roundoff already lost inside `A_dev` or
     `b` or residuals smaller than `64 * DBL_EPSILON * M_i` (where
     `r_eff == 0`).
4. **Separately gated nonlinear KCL/KVL convergence guard
   (`klu_refine_kcl=off|on`, default `off`; `niconv.c`, `niklurefine.c`):**
   - Active only when both `klu_refine=apply` and `klu_refine_kcl=on` are set
     and no fallback has occurred in the current `NIiter` call (unknown values
     error with `E_BADPARM`).
   - After stock `NIconvTest` iterate-difference and device checks pass,
     `NIkluRefineConvTest` evaluates
     `F(x_old) = b(x_old) - A_exact(x_old) * x_old` and rejects any
     non-overridden row exceeding:
     - **Voltage rows (`SP_VOLTAGE`):**
       `abstol + reltol * row_iohm[i] + 64 * DBL_EPSILON * M_i`, where
       `row_iohm[i]` sums kept-apart handled linear branch currents (`RES`,
       `SW`, `CSW`, `VCCS`, `rshunt`, deferred device series `R`) plus
       `SP_CURRENT` unknown columns in row `i` (voltage sources, inductors,
       etc.), and `M_i` bounds binary64 representation roundoff
       (`64 * eps * M_i`, computed with overflow-safe `scaled_eps_prod`).
       **Important consequence:** on a transistor-only or diode-only node with
       no connected linear conductance or current-unknown column,
       `row_iohm[i] == 0`, so the guard enforces
       `abstol + 64 * DBL_EPSILON * M_i` (`1 pA` nominal) **regardless of
       `reltol`**. This is intentional (and documented via `diode.cir`):
       including `reltol * |A_dev * x|` would degenerate into a tautology
       whenever `NIconvTest` passes, whereas `1 pA` catches non-root breakdown
       traps at `reltol = 1e-3` at the cost of extra Newton iterations on some
       transistor-only DC sweeps (quantified in
       [M3](#m3-kcl-guard-isolation-klu_refine_kcloff-vs-on) and
       [M4](#m4-cost-v4-single-threaded-elapsed-medians-and-v3-corpus-totals)).
     - **Current rows (`SP_CURRENT`):**
       `vntol + reltol * |rhs_b[i]| + 64 * DBL_EPSILON * M_i`.
   - **Non-finite fallback:** if `eval_exact_dd` or any row's residual or
     tolerance is non-finite (e.g., extreme `1e306 V` VCCSs),
     `NIkluRefineConvTest` increments `kcl_nonfinite` and returns `0` (falling
     back to stock `NIconvTest` rather than rejecting).
   - **What the KCL guard does not catch:** genuine alternate DC equilibria on
     bistable nets (where KCL holds to machine precision at both roots),
     imbalances below `abstol + reltol * row_iohm[i] + 64 * eps * M_i` (e.g.
     `~14.2 nA` on a `1 µΩ`, `1 V` rail), compact-model spurious zero crossings,
     and non-KLU or non-DC solves.
5. **Minimal per-`NIiter` diagnostics (`klu_refine_debug`, off by default):**
   - `cktop.c` and `dctrcurv.c` are **completely untouched**.
   - When `klu_refine_debug` is enabled alongside `klu_refine=apply`, `NIiter`
     prints one summary line per active call (`mode`, `status`, `err`, `iters`,
     `solves`, `skipped`, `gmres_steps`, `inplace`, `fb_inv`, `fb_sing`,
     `fb_nonfin`, `kcl_rejects`, `kcl_nonfinite`, `eval_fail`, running maxima
     `max_dv`/`node`/`max_di`, `reltol`, `vntol`). OP convergence methods in
     quiet study runs are parsed from ngspice's own native stderr messages
     (`Dynamic gmin stepping completed`, `True gmin stepping completed`,
     `Source stepping completed`, `could not be simulated`).

### Patch size by file (v1 vs v2 vs v3 vs v4)

| File | v1 (`28e8e090d`) | v2 (`6313f25f5`) | v3 (`1a90d424c`) | v4 (current) | v4 rationale |
| -- | -: | -: | -: | -: | -- |
| `src/include/ngspice/cktdefs.h` | `+33 −0` | `+30 −0` | `+34 −0` | `+38 −0` | Add `KLU_REFINE_FB_*` reason macros & fallback/invariant decls |
| `src/include/ngspice/optdefs.h` | `+1 −0` | `+2 −0` | `+3 −0` | `+3 −0` | `OPT_KLU_REFINE`, `OPT_KLU_REFINE_KCL`, `OPT_KLU_REFINE_DEBUG` |
| `src/include/ngspice/tskdefs.h` | `+1 −0` | `+2 −0` | `+3 −0` | `+3 −0` | `TSKkluRefine*` fields |
| `src/maths/ni/niconv.c` | — | `+8 −4` | `+8 −4` | `+8 −4` | Gate `NIkluRefineConvTest` on `CKTkluRefineActive && CKTkluRefineKcl` |
| `src/maths/ni/niiter.c` | `+8 −0` | `+8 −0` | `+179 −4` | **`+84 −6`** | **−95 added lines vs v3**: removes `KLUretrySnapshot`, `mif.h`, and `CKTload` replay; single fallback (`FB_INV`/`FB_SING`/`FB_NONFIN`) |
| `src/maths/ni/niklurefine.c` | `+1,201 −0` | `+1,267 −0` | `+1,382 −0` | `+1,790 −0` | Online `invariant_holds_dd`, in-place `TwoSum` `comp` + `ax_dev_lo`, end-of-load check, single fallback state |
| `src/spicelib/analysis/cktdest.c` | `+3 −0` | `+3 −0` | `+3 −0` | `+3 −0` | Free workspace on circuit destruction |
| `src/spicelib/analysis/cktdojob.c` | `+1 −0` | `+2 −0` | `+3 −0` | `+3 −0` | Copy `TSKkluRefine*` |
| `src/spicelib/analysis/cktload.c` | `+77 −0` | `+61 −1` | `+45 −1` | `+45 −1` | Stock load order; defer `rshunt`; end-of-load invariant check & stamp |
| `src/spicelib/analysis/cktntask.c` | `+2 −0` | `+4 −0` | `+6 −0` | `+6 −0` | Init/copy `TSKkluRefine*` |
| `src/spicelib/analysis/cktop.c` | `+37 −5` | `+38 −13` | — | — | Removed in v3 |
| `src/spicelib/analysis/cktsetup.c` | `+3 −0` | `+3 −0` | `+3 −0` | `+3 −0` | Free workspace on re-setup |
| `src/spicelib/analysis/cktsopt.c` | `+18 −0` | `+19 −0` | `+33 −0` | `+33 −0` | Parse/validate `klu_refine`, `klu_refine_kcl`, `klu_refine_debug` |
| `src/spicelib/analysis/dctran.c` | `+20 −0` | — | — | — | Removed in v2 (DC-only) |
| `src/spicelib/analysis/dctrcurv.c` | `+35 −2` | `+33 −2` | — | — | Removed in v3 |
| `src/spicelib/devices/bsim3/b3ld.c` | `+39 −9` | `+28 −8` | — | — | Removed in v3 (0 cards in pinned PDKs) |
| `src/spicelib/devices/bsim3v32/b3v32ld.c` | `+39 −9` | `+28 −8` | — | — | Removed in v3 |
| `src/spicelib/devices/bsim4/b4ld.c` | `+132 −19` | `+89 −19` | — | — | Removed in v3 (0 cards in pinned PDKs) |
| `src/spicelib/devices/bsim4v5/b4v5ld.c` | `+134 −18` | `+88 −18` | `+74 −18` | `+103 −18` | Defer `gdpr`/`gspr` & `rbodyMod` after this instance's nonlinear stamps |
| `src/spicelib/devices/bsim4v6/b4v6ld.c` | `+134 −18` | `+88 −18` | `+16 −0` | `+36 −0` | Defer `gdpr`/`gspr` after this instance's nonlinear stamps |
| `src/spicelib/devices/bsim4v7/b4v7ld.c` | `+134 −18` | `+88 −18` | — | — | Removed in v3 (0 cards in pinned PDKs) |
| `src/spicelib/devices/dio/dioload.c` | `+21 −0` | `+17 −0` | `+9 −0` | `+20 −0` | Defer `gspr` after this instance's `gd` stamps |
| `src/spicelib/devices/res/resload.c` | — | — | `+8 −0` | `+8 −0` | Unified linear deferral (stock order) |
| `src/spicelib/devices/sw/swload.c` | — | — | `+8 −0` | `+8 −0` | Unified linear deferral |
| `src/spicelib/devices/csw/cswload.c` | — | — | `+8 −0` | `+8 −0` | Unified linear deferral |
| `src/spicelib/devices/vccs/vccsload.c` | — | — | `+11 −0` | `+11 −0` | Unified quad deferral |
| **Total** | **2,649 lines (21 files, `+2,073 −98`)** | **2,470 lines (21 files, `+1,906 −109`)** | **2,278 lines (19 files, `+1,836 −27`)** | **2,687 lines (19 files, `+2,213 −29`)** | **Zero `CKTload` replay; online invariant + exact TwoSum comp** |

All measurements below ran on Linux x86_64 against an exact pre-patch `main`
binary (ngspice sources and patches on `origin/main` are unchanged from v3's
baseline), the built v3 binary, and the built v4 binary. Repo-only reproduction
commands live in
[`third_party/ngspice/klu_refine_study.py`](../../third_party/ngspice/klu_refine_study.py)
(`bazel run //third_party/ngspice:klu_refine_study -- known|repo|cost`). Scripts
touching the private downstream 12-bit SAR ADC decks ran outside the repository
in ignored `scratch/`, and downstream circuits and nodes are described
generically below without netlists, deck text, device sizes, or private net
names.

______________________________________________________________________

## Unit, PDK-card, and known-answer verification

`bazel test //third_party/ngspice/...` passes all 7 test targets
(`klu_refine_test` in `1.1 s`, `klu_refine_pdk_cards_test` in `3.0 s`,
`op_soundness_test` in `0.4 s`), verifying:

- **Known-answer linear chains, meshes, and two-PMOS grid** (reproducible via
  `bazel run //third_party/ngspice:klu_refine_study -- known --kcl off|on`):
  - **Chains** (`3.3 V` through `500 GΩ`, exact `3.3 V`, `R = 1 mΩ` to `100 Ω`,
    1 or 5 segments): SPARSE errs by up to `−244.5 mV`, KLU `off` by up to
    `+2.640 mV`; v3 `apply` gives **`0.000 V`** error on all 7 cases in `3`
    GMRES steps under both `klu_refine_kcl=off` and `klu_refine_kcl=on`.
  - **Meshes** (`1 TΩ` to `3.3 V`, `4 TΩ` to `0`, exact common-mode `2.64 V`):
    KLU `off` errs by `−2.176 V` (`10×10`, `1 mΩ`), `−2.803 V` (`30×30`,
    `1 mΩ`), `−5.342 V` (`30×30`, `10 mΩ`), `+23.90 mV` (`30×30`, `1 Ω`), and
    `−2.599 V` (`30×30`, `1 mΩ`, `100×` spread); v3 `apply` achieves `0.0 V`,
    `−4.0 fV`, `−21.3 fV`, `−2.33 pV` (exact physical IR drop of `0.66 pA`
    across ~4.4 Ω), and `−17.3 fV`, all in `3` GMRES steps.
  - **Two off series BSIM4v5 PMOS grid** (`nrd in {0, 0.2}` × 5 wire resistors
    `1 mΩ..1 kΩ`, 14 cases, checked against stock forced-source bisection
    reference `3.299997966275984 V`): plain KLU (`main` and `off`) **aborts on
    12 of 14 cases** (correcting v2's misstated `8 / 14`); v3 `apply` solves
    **14 of 14** by `direct` Newton with maximum endpoint deviation
    **`5.60e-14 V`** (`kcl=off` and `kcl=on` identical).
- **All v1, v2, and partial v3 review counterexamples and fallback paths:**
  - `mixed.cir` (v3 Blocking 1: behavioral `−1024 S` + closed CSW `+1024 S` +
    diode `gmin = 2^-44` + `2^-43 S` hold): `main` returns `−1.0 V`; v3 returned
    `−1.5 V`; v4 adds the cancelling CSW stamp in place (`inplace = 30`,
    `fb_* = 0`), keeps diode `gmin`, and recovers exact `−1.000000000000 V`
    under both `kcl=off` and `kcl=on`.
  - `mixed_with_1ohm`: same deck with a `1 Ω` resistor from `a` to a second
    weakly held node `b` (so the final diagonal on `a` is `~1 S`, where a
    final-entry-only check would miss the lost diode `gmin` and give `−1.25 V`,
    as v3 did): v4's online check recovers `−1.000000000000 V` on both `a` and
    `b` (`inplace = 29`, `gmres_steps = 6`, `fb_* = 0`) under both `kcl`
    settings.
  - `inplace_twosum`: behavioral `−1024 S` + `G1 = 1 + 2^-52` + `G2 = 1023`
    (stock `off` rounds `−1024 + (1 + 2^-52)` to `−1023` and aborts singular; v4
    retains `2^-52` via `TwoSum` into `comp` and solves to exact `1.0 V` with
    `inplace = 6`, `fb_* = 0`).
  - `dd.cir` (three-scale cancellation `2^39`, `1`, `2^-80`, `2^-79`): `main`
    aborts singular; v4 recovers exact `1.0000000000000002 V` (`inplace = 0`,
    `fb_* = 0`).
  - `exact.cir` (cancelling VCCS scales): `main` returns `1.5 V`; v4 recovers
    exact `1.0000000000000002 V` (`inplace = 0`, `fb_* = 0`).
  - `alias.cir` (aliased `Rself`, `Gself`, `Gcontrol` + `R1 m=3 tc1=0.01 ac=1`
    at `37 °C`, analytic `v(out) = 52/37 V`, `i(v1) = −0.6/37 A`): `main` errs
    by `~9e-10 V`; v4 recovers `52/37 V` and `−0.6/37 A` to `3e-16 V`
    (`inplace = 0`, `fb_* = 0`).
  - `hole.cir` (unused equation `Iunused ghost ghost 0` before a floating
    chain): both `main` and v4 reject `ghost` identically via
    `op_soundness.patch`.
  - `parity.cir` (DC sweep over `m`/`tc1`/`ac` resistor, self-loop, VCCS, VCVS,
    inductor): `main` and v4 default (`off`) produce byte-identical binary
    `.raw` output (SHA-256 `edc05e9c...`).
  - **Invariant-broken fallback (`fb_inv = 1`) in nonlinear circuits:** built
    from standard ngspice devices whose `dev.c` load order stamps an
    opposite-sign unhandled device after a kept-apart handled stamp — `VCCS`
    (index 192) before `VDMOS` (index 195) on `(s, g)`, and `CSW` (index 165)
    before `MOS1` (index 181) on `(d, g)`. Both trigger `fb_inv = 1` and
    converge finitely to `main`'s values (`0` error) under both `kcl=off` and
    `kcl=on`.
  - **Stock-compatibility singular fallback (`fb_sing = 1`):** explicitly
    labeled as a stock-compatibility policy test on the inconsistent equation
    `0 * x = 1e-15 A` (`1 + 2^-53 − 1 − 2^-53 = 0`, both linear and alongside a
    nonlinear diode); triggers `fb_sing = 1` with `solves = 0` and no replay,
    runs the rest of `NIiter` on stock, and matches `off` finitely within
    tolerance.
  - **Non-finite solve fallback (`fb_nonfin = 1`):** switch + cancelling `±2^53`
    VCCSs where iteration 1 factors a nonsingular 1x1 pivot (`+1 S`) and a later
    iteration switches to exact `0` so `KLU_refactor` returns `OK` and
    `SMPsolve` writes `+Inf`; triggers `fb_nonfin = 1` with no replay and
    finishes `NIiter` on stock, matching `off` verbatim.
  - `cancel.cir` (`1 V` across `1 GΩ`, `1 nΩ`, `−1 nΩ`): exact
    `−1.000000000 nA`.
  - `order-active.cir` (`2^-30 Ω` + `−2^30 S` VCCS): exact `1.0 V` in both
    netlist orders.
  - `switch.cir` (closed `SW` + two `2^43 Ω` hold resistors) and `csw.cir`
    (`CSW` variant): exact `1.0000000000000000 V` (`inplace = 0`, `fb_* = 0`,
    `0` GMRES steps; plain `main` fails singular on `csw.cir` and v2 failed
    singular on `switch.cir`).
  - `switchdiode.cir` (closed `SW` + reverse-biased diode): exact `−1.0 V`
    matching `main` (v2 returned `−1.2308 V` due to `A_dev` erasure).
  - `newwrong.cir`, `wrong-answer.cir`, `newsingular.cir` (active VCCS +
    resistor cancellation): exact `1.0 V` (`0` GMRES steps).
  - `overflow.cir` (closed `SW` at `1e306 V`): exact `1e306 V` with
    `kcl_rejects = 0` and `kcl_nonfinite = 0` under both `kcl=off` and `kcl=on`
    (v2 aborted at 101 iterations).
  - `diode.cir` (1 mA forward diode without ohmic terminal currents):
    `klu_refine_kcl=off` matches `off` verbatim (`0.65511803338 V`);
    `klu_refine_kcl=on` tightens KCL to `< 1 pA` (`0.65511789564 V`,
    `kcl_rejects = 2`).
  - `rail.cir` (`1 V`, `1 µΩ`, `50 pA`): passes under `kcl=on` with exact
    `−50 pA` and `kcl_rejects = 0`.
  - Hermetic BSIM4v5 non-root trap (`reltol = 1e-3`, initialized at `+32 V`):
    `off` falsely converges at `+31.14 V`; `klu_refine_kcl=on` rejects it and
    converges to `0.0 V`.
  - `nonfinite_kcl.cir` (cancelling `±1e10 S` VCCSs at `1e306 V`): `kcl=on`
    increments `kcl_nonfinite > 0`, `kcl_rejects = 0`, and falls back to stock
    `NIconvTest` cleanly (`v(a) = 1e306 V`, `i(v1) = −1 A`).
- **Pure device-only ohmic branch tests (zero external wire resistors):**
  - `dioload.c` (`dio` `rs = 1 mΩ` symmetric reverse-biased pair): `off` shifts
    by `+1.320 mV` (`1.651320 V`); `apply` recovers exact `1.650000000000000 V`.
  - `b4v6ld.c` (`bsim4v6` `gdpr`/`gspr` two off PMOS): `off` aborts; `apply`
    matches stock forced-source reference (`3.299997964 V`).
  - `b4v5ld.c` (`bsim4v5` `rbodyMod = 1` floating bulk): `off` aborts; `apply`
    matches stock forced-source reference (`0.206034 V`).
- **Pinned PDK model-card coverage (`klu_refine_pdk_cards_test`):** scans all
  `572` `.model` cards in `gf180mcuD` (`0` uncovered: `388` BSIM4v5, `12`
  BSIM4v6, `58` diodes) and all `6,222` `.model` cards in `sky130A` (`6,039`
  covered BSIM4v5 with `rbodyMod = 1`, `22` covered diodes; fails if any card
  outside the exact 15 non-Ledare-drawable `sky130A` RF/HV/SONOS/special SRAM
  files uses an uncovered model version or resistance mode).
- **DC-only isolation, state lifecycle, quiet default, and error handling:**
  verifies `op`/`ac`/`tran ... uic`/`tran`, `dc` sweeps, `.nodeset`, `.ic`,
  `rshunt`, `gshunt`, inductor branch equations, runtime toggling + `reset` +
  `source` of a second circuit, unknown-mode `E_BADPARM` rejection for both
  `klu_refine` and `klu_refine_kcl`, quiet stderr without `klu_refine_debug`,
  and SPARSE pass-through.

______________________________________________________________________

## Measurements (v4 carry-over and updated M4 cost)

### Carry-over proof: v4 vs v3 across all 2,154 downstream and 6,553 repository requests

To establish whether v3's full M1–M7 study carries over to v4, we ran **every
request** in both corpora (`2,154` downstream `.binpb` requests with per-request
`.spiceinit`, plus all `6,553` merged-plan repository post-layout and sign-off
requests) under **both** `klu_refine_kcl=off` and `klu_refine_kcl=on`, comparing
v3 and v4 with `klu_refine_debug` enabled (logging only to stderr without
changing any numerical output) and verifying SHA-256 byte equality of every
produced `.raw` file (normalizing only the ASCII header `Date:` timestamp line
while keeping every other header byte and every binary payload byte intact):

| Corpus | `klu_refine_kcl` | Requests identical to v3 | `.raw` files byte-identical to v3 | v3 `retries` | v4 `fb_inv` / `fb_sing` / `fb_nonfin` | v4 `inplace` stamps (requests) | `NIiter` calls / iters / `kcl_rejects` (v3 == v4) |
| -- | -- | -: | -: | -: | -: | -: | -- |
| **Downstream** | `off` | **2,154 / 2,154** | **7,078 / 7,078** | **0** | **0 / 0 / 0** | `4,362` (`36` reqs) | `7,294` / `93,192` / `0` |
| **Downstream** | `on` | **2,154 / 2,154** | **7,078 / 7,078** | **0** | **0 / 0 / 0** | `4,380` (`36` reqs) | `7,390` / `97,684` / `3,840` |
| **Repository** | `off` | **6,553 / 6,553** | **53,934 / 53,934** | **0** | **0 / 0 / 0** | `2,097,483` (`339` reqs) | `926,173` / `12,763,765` / `0` |
| **Repository** | `on` | **6,553 / 6,553** | **53,934 / 53,934** | **0** | **0 / 0 / 0** | `2,097,914` (`343` reqs) | `926,770` / `13,041,605` / `272,932` |

Key findings from the carry-over check:

- **100% raw-file byte identity (`122,024 / 122,024` `.raw` files, `0`
  mismatches):** every single request in both corpora under both `kcl` settings
  produced the exact same `.raw` file set, exact same `NIiter` call counts,
  exact same Newton iteration counts, exact same KCL rejection counts, and
  byte-identical `.raw` payloads to v3.
- **Zero v3 stock retries and zero v4 fallbacks:** across all `1,867,627` active
  `NIiter` calls (`25,996,246` Newton iterations), v3 recorded `0` retries and
  v4 recorded `0` fallbacks of any kind (`fb_inv = 0`, `fb_sing = 0`,
  `fb_nonfin = 0`).
- **In-place handled stamps on real circuits (`inplace > 0` with zero byte
  differences):** opposite-sign shared entries do occur in ordinary analog
  MOSFET circuits, for two physical reasons:
  1. Feedback and Miller compensation resistors (`RES`, loaded after `BSIM4`)
     connecting a MOSFET's drain and gate share the `(d, g)` matrix entry with
     the transistor's opposite-sign `+gm` (`99.6%` of the repository `inplace`
     count — `2,088,185` of `2,097,483` stamps at `kcl=off` — comes from
     `resistor_preamp/sky130A`, with the remainder in `folded_cascode`,
     `miller_ota`, `double_tail`, `ota`, and `preamp`).
  2. At extreme intermediate Newton iterates during DC operating points,
     BSIM4v5's own internal `#drain`/`#source` nodes (`DPdpPtr`/`SPspPtr`) can
     exhibit negative differential conductance (`-gIdtotd`, `-gdtotd`).
     Deferring `gdpr`/`gspr`/`rbody` right after each instance's own nonlinear
     stamps lets the online invariant check add those entries in place with
     exact `TwoSum` compensation instead of tripping `fb_inv` at end-of-load (an
     earlier v4 draft that deferred `gdpr` before the instance's nonlinear
     stamps tripped `fb_inv` on 16 downstream decks and disabled `kcl=on` on the
     3 `+32 V` non-root traps; moving the deferral after the instance's
     nonlinear stamps eliminated all 16 fallbacks and restored 100% byte
     identity to v3). Because `Ax + comp + F` in double-double is exact on every
     entry where no device stamp was rounded away, every one of these `inplace`
     events preserves the exact operator and yields byte-identical `.raw` files
     to v3.

Because all `122,024` `.raw` files across both corpora and both `kcl` settings
are byte-identical to v3 with `0` fallbacks and `0` v3 retries, **v3's M1, M2,
M3, M5, M6, and M7 measurements below stand unchanged for v4** (with M7's
default-off full test suite re-verified on the final v4 head). M4 cost was rerun
directly on v4 below because the per-stamp online invariant checks are new.

### M1: Downstream convergence, silent excursions, and reference values (carried over from v3)

Measured across all **2,154** extracted `.binpb` requests of the downstream
12-bit SAR ADC using each request's real `.spiceinit` (so OP captures `*_op.raw`
execute and are inspected), in **genuinely quiet** mode (zero
`klu_refine_debug`, `0` quiet violations), comparing `main`, `v3 (kcl=off)`, and
`v3 (kcl=on)`. OP methods are parsed from ngspice's native stderr messages.

| Downstream block group | Decks | `main` failing (aborts) | `main` `>10 V` | `main` non-direct (`dyn`/`true`/`src`) | v3 `kcl=off` failing / `>10 V` / `dyn` | v3 `kcl=on` failing / `>10 V` / `dyn` |
| -- | -: | -: | -: | -: | -: | -: |
| Gain-control (405-cap extr.) | 59 | 5 (8) | 0 | 4 / 0 / 0 | **0** / 0 / 0 | **0** / **0** / 0 |
| Gain-control (303-cap extr.) | 59 | 6 (10) | 0 | 22 / 0 / 0 | **0** / 0 / 0 | **0** / **0** / 0 |
| Comparator preamp (baseline) | 122 | 38 (48) | **1** | 49 / 5 / 1 | **0** / **2** / 5 | **0** / **0** / 7 |
| Comparator preamp (no-cancel) | 122 | 37 (47) | 0 | 42 / 4 / 0 | **0** / 0 / 0 | **0** / **0** / 0 |
| Comparator preamp (mismatched) | 122 | 33 (43) | **2** | 44 / 11 / 0 | **0** / **2** / 3 | **0** / **0** / 5 |
| Capacitor DAC (standalone AC) | 53 | 0 (0) | 0 | 0 / 0 / 0 | **0** / 0 / 0 | **0** / **0** / 0 |
| Sampling switch | 156 | 0 (0) | 0 | 27 / 0 / 0 | **0** / 0 / 1 | **0** / **0** / 1 |
| Input switch | 1,460 | 0 (0) | 0 | 0 / 0 / 0 | **0** / 0 / 0 | **0** / **0** / 0 |
| Converter-level layout probe | 1 | 0 (0) | 0 | 1 / 0 / 0 | **0** / 0 / 0 | **0** / **0** / 0 |
| **Total** | **2,154** | **119 (156)** | **3** | **189 / 20 / 1** | **0 (0)** / **4** / **9** (`0` `true`/`src`) | **0 (0)** / **0** / **13** (`0` `true`/`src`) |

**Key v3 finding on `kcl=off` vs `kcl=on`:**

- Both `v3 (kcl=off)` and `v3 (kcl=on)` eliminate **100%** of `main`'s `119`
  failures (`156 -> 0` aborts), cut `truegmin` (`20 -> 0`) and `srcstep`
  (`1 -> 0`) to zero, and slash `dyngmin` fallbacks from `189` to `9`
  (`kcl=off`) or `13` (`kcl=on`).
- However, under **`v3 (kcl=off)`**, **4** preamp OP captures land in the
  `+32.265 V` BSIM4v5 non-root breakdown trap: the 3 decks that already did so
  on `main`, **plus 1 additional baseline preamp deck** where `main` had failed
  direct Newton and fallen back to `dyngmin` (`<= 3.300 V`), while `kcl=off`
  stabilized direct Newton enough to reach and falsely accept the `+32.265 V`
  trap.
- Under **`v3 (kcl=on)`**, the KCL guard rejects all 4 non-root states so they
  fall back cleanly to `dyngmin` (`0.001805 V` on the trapped internal node,
  `<= 3.300 V` across all OP nodes), yielding **0** `> 10 V` excursions across
  every saved voltage vector and every sample point of all `2,154` requests.

#### Downstream reference values under v3

Both `v3 (kcl=off)` and `v3 (kcl=on)` solve all 10 highlight reference decks
with `0` aborts and match all reference values to 10+ digits:

| Case | Reference / spec | `main` (post-#91) | v3 `kcl=off` | v3 `kcl=on` |
| -- | -- | -- | -- | -- |
| Gain-control code `010`, off-bank current | `11.995 pA` | **failed** (4 aborts) | `11.9994 pA` | `11.9994 pA` |
| Gain-control code `010`, main-bank current | `31.07367 µA` | **failed** | `31.07367 µA` | `31.07367 µA` |
| Preamp 120 °C body current (24 conds, `tt` / `ff`) | `0.454 nA` (`tt`) | **failed** (7 / 5 aborts) | `0.4538–0.4541 nA` (`tt`); `0.4507–0.4519 nA` (`ff`) | identical |
| Preamp 120 °C body current (mismatched `tt` / `ff`) | — | **failed** (7 / 5 aborts) | `0.5096–0.5100 nA` (`tt`); `0.5063–0.5078 nA` (`ff`) | identical |
| Preamp kickback code `100`, initial input OP | `2.0625 V` | baseline **failed** | `2.062500000 V` (all 3 variants) | identical |
| Preamp kickback code `100`, Cycle-3 residue | `±17 µV` | baseline **failed** | `−2.823 µV` (base), `+1.023 µV` (no-cancel), `−3.130 µV` (mism.) | identical |
| Preamp kickback code `100`, `+2 ns` kick (cmp / rst) | `±0.806 mV` | baseline **failed** | `+0.304 / −0.084 mV` (base), `+0.314 / −0.081 mV` (mism.), `+4.960 / +0.018 mV` (no-cancel) | identical |

### M2: Downstream converged-OP parity and full-vector rail scan (`main` vs v3)

Scanning **every saved voltage vector** across all real `.raw` files of all
`2,154` requests — reporting sample 0 (`s0`: OP, OP-capture, and `t=0` points)
and all points (`all`: including transient waveforms) separately under
`v3 (kcl=on)`:

| Downstream group | Saved `s0` voltage range `[min, max]` | Saved `all`-point voltage range `[min, max]` | `> 10 V` count (`s0` / `all`) | Physical note |
| -- | -- | -- | -: | -- |
| Capacitor DAC | `[0.0000, 0.0000] V` | `[0.0000, 0.0000] V` | 0 / 0 | Standalone AC |
| Gain-control | `[0.0000, 3.6300] V` | `[0.0000, 3.6300] V` | 0 / 0 | Within `[0, 3.63 V]` |
| Input switch | `[−0.0080, 3.6300] V` | `[−0.0516, 3.6300] V` | 0 / 0 | Small negative test overdrive & switching undershoot |
| Comparator preamp | `[−0.0010, 3.3010] V` | `[−0.1406, 3.4570] V` | 0 / 0 | `±1 mV` differential input & capacitive kickback |
| Sampling switch | `[0.0000, 3.6300] V` | `[−0.1090, 6.8846] V` | 0 / 0 | Clocked bootstrap doubler reaches `6.88 V` in `tran` |
| Converter-level probe | `[0.0000, 3.3000] V` | `[−0.0090, 3.3000] V` | 0 / 0 | Normal switching undershoot |

Across the **2,035** downstream requests that converged on both `main` and v3
(`both_ok`, `6,536` common `.raw` files, using per-rawfile tolerances parsed
from `.control` order and strict raw-byte equality for `bit_same`):

- **Standalone complex AC parity:** **`151 / 151`** capacitor-DAC AC `.raw`
  files are **strict raw-byte identical** to `main` under both `kcl=off` and
  `kcl=on`.
- **Converged non-transient OP voltage differences (`main` vs `v3 kcl=on`):**
  `241 / 2,035` requests exceed per-analysis voltage tolerance (`p50 = 2.43 pV`,
  `p90 = 2.47 mV`, `p95 = 105.1 mV`, `p99 = 134.3 mV`, max **`32.264 V`**).
  Every large difference is one of the verified improvements from v2: the 3
  pre-existing `+32.265 V` traps on `main` fixed to `<= 3.300 V`, the
  converter-level probe's bistable floating gate (`1.142 V`, `1.05 µV` transient
  settling), preamp floating internal nodes above the `3.3 V` rail
  (`up to 141.7 mV` brought back into rail), and `80.1 pA` wrong-sign
  gain-control off-bank leakage currents fixed to match the independent control.
- **Total over-tolerance requests (including current vectors and transient edge
  shifts):** `352 / 2,035` (`kcl=off`) and `409 / 2,035` (`kcl=on`), with the
  `+57` extra requests under `kcl=on` being `1 pA` KCL tightening on
  input-switch and sampling-switch branch currents (voltages agreed to
  `<= 1.2 µV`, `< 0.001×` tolerance).

### M3: KCL guard isolation (`klu_refine_kcl=off` vs `on`)

With `klu_refine_kcl` now a first-class option on the same v3 binary, we
isolated `kcl=off` vs `kcl=on` directly across both corpora, reporting **both**
changed requests **and** individual OP-position transitions:

| Corpus | Scope | `kcl=off` -> `kcl=on` requests with changed OP methods | Changed OP positions (exact transition counts) | Largest non-transient voltage diff | Summed elapsed wall time (`kcl=off` -> `kcl=on`) |
| -- | -- | -: | -- | -: | -- |
| **Downstream** | `2,154` requests | **4** (all `preamp`: 2 baseline, 2 mismatched) | **4** (`direct -> dyngmin`: 4) — 1-for-1 the exact 4 `+32.265 V` traps | **`32.264 V`** (all 4 traps fixed; all other 2,150 requests `<= 1.2 µV`) | `3,365.0 s -> 3,408.1 s` (`+1.28%`) |
| **Repository** | `6,553` requests (`236` pools) | **90** (`resistor_preamp sky130A`: 54, `ota_fast gf180`: 12, `ota_fast sky130A`: 10, `miller_ota gf180`: 7, `ota_low_offset sky130A`: 6, `preamp gf180`: 1) | **117** across non-DC OPs (`direct -> dyngmin`: 37, `dyngmin -> direct`: 31, `dyngmin -> truegmin`: 16, `truegmin -> dyngmin`: 12, `truegmin -> direct`: 11, `direct -> truegmin`: 10; `25,774` KCL rejects on those 90 requests; `54` `resistor_preamp` requests shifted inside multi-point DC sweeps / OPs) | **`0.511 mV`** | `19,080.4 s` (`1.096×` main) vs `26,524.3 s` (`1.160×` main, run in a separate sweep) |

Notes on the `90` repository method-diff requests:

- Every one of the `90` requests converged with `0` failures and `0` structural
  diffs under both `kcl=off` and `kcl=on`; the maximum non-transient voltage
  shift across all `90` requests was `0.511 mV`.
- On the `6,553` repo requests overall, `main` had `38,269` `dyngmin` and `148`
  `truegmin` completions; `v3 (kcl=off)` moved that to `38,356` `dyngmin` and
  `46` `truegmin` (`−102` `truegmin`), and `v3 (kcl=on)` had `38,370` `dyngmin`
  and `53` `truegmin` (`−95` `truegmin` vs `main`).

### M4: Cost (v4 single-threaded elapsed medians and v3 corpus totals)

Because v4 adds per-stamp online `|Ax| <= |Ax + F|` checks in
`CKTkluRefineDeferQuad` and an end-of-load check in
`CKTkluRefineSnapshotAndStamp` (while removing v3's per-iteration `CKTstate0`
snapshot copy in `niiter.c`), we reran the exact same 8 single-threaded quiet
benchmarks from v3 on the built v4 binary vs pre-patch `main`
(`time.monotonic()` elapsed wall time including process startup, model parsing,
and I/O; 3–5 interleaved repetitions per benchmark; separate temporary directory
per contender and repetition; exit status `0`, zero aborts, zero `klu_refine:`
stderr, and complete expected `.raw` output sets validated on every repetition).
Solver counters come from a separate `klu_refine_debug` pass outside the timed
loop (`fb_inv = 0`, `fb_sing = 0`, `fb_nonfin = 0`, `kcl_nonfinite = 0`,
`eval_fail = 0` on all 8 benchmarks):

| Benchmark | Reps | `main` | `v4 off` (vs `main`) | `v4 kcl=off` (vs `main`) | `v4 kcl=on` (vs `main`) | Debug totals (`kcl=off` / `kcl=on`: solves, GMRES, `inplace`, KCL rejects) |
| -- | -: | -: | -: | -: | -: | -- |
| `ota_low_offset` (`sky130A`, OP) | 5 | 4.561 s | 4.592 s (1.007×) | 7.744 s (1.698×) | **4.283 s (0.939×)** | `4,378 / 15,656 / 0 / 0` vs `1,906 / 5,014 / 0 / 32` (`kcl=on` avoided slow `truegmin`) |
| `ota_low_offset` (`sky130A`, 401-pt DC) | 3 | 3.893 s | 3.868 s (0.994×) | 8.080 s (2.076×) | 7.958 s (2.044×) | `6,098 / 10,424 / 0 / 0` vs `6,099 / 10,426 / 0 / 1` |
| `ota_low_offset` (`gf180mcuD`, 401-pt DC) | 3 | 0.399 s | 0.393 s (0.985×) | 0.878 s (2.199×) | 0.889 s (2.226×) | `12,130 / 22,993 / 0 / 0` vs `12,206 / 23,112 / 0 / 76` |
| `resistor_preamp` (`sky130A`, mm DC) | 3 | 3.959 s | 4.025 s (1.017×) | 5.755 s (1.454×) | 5.495 s (1.388×) | `5,559 / 7,446 / 3,338 / 0` vs `5,824 / 7,714 / 3,606 / 265` |
| `double_tail` (`sky130A`, long `tran`) | 5 | 4.560 s | 4.489 s (0.984×) | 4.574 s (1.003×) | 4.564 s (1.001×) | `38 / 76 / 0 / 0` vs `38 / 76 / 0 / 0` |
| `buck_stage` (`sky130A`, long `tran`) | 5 | 24.962 s | 28.502 s (1.142×)\* | 33.371 s (1.337×)\* | 33.596 s (1.346×)\* | `12 / 12 / 0 / 0` vs `12 / 12 / 0 / 0` (\*see host-load note below) |
| Downstream preamp (long `tran`) | 5 | 3.778 s | 3.726 s (0.986×) | 4.180 s (1.106×) | 4.253 s (1.126×) | `90 / 410 / 8 / 0` (`+32 V` trap) vs `374 / 1,404 / 16 / 124` (trap caught); 3-rep re-check `1.006×` / `1.023×` |
| Downstream sampling switch (`tran`) | 5 | 0.027 s | 0.028 s (1.035×) | 0.028 s (1.045×) | 0.027 s (1.004×) | `18 / 20 / 0 / 0` vs `18 / 20 / 0 / 0` |

Notes on v4 vs v3 single-threaded cost:

- **`v4 off` vs `main`:** `0.984×–1.035×` across all clean benchmarks (noise
  floor).
- **Per-stamp online invariant cost on long DC sweeps:** comparing against v3's
  quiet single-threaded medians, v4's per-stamp `|Ax| <= |Ax + F|` checks add
  `~12–19%` on DC-sweep-dominated decks (`ota_low_offset sky130A` 401-pt DC
  `1.74× -> 2.04–2.08×`, `ota_low_offset gf180mcuD` 401-pt DC
  `1.94× -> 2.20–2.23×`, `resistor_preamp sky130A` mm DC
  `1.27–1.30× -> 1.39–1.45×`), while `ota_low_offset` OP under `kcl=on` stays
  faster than `main` (`0.939×`) and transient-dominated decks remain near
  `1.00×` (`double_tail` `1.001×`, sampling switch `1.004×`, downstream preamp
  3-rep re-check `main 3.476 s`, `v4_off 3.446 s (0.991×)`,
  `v4_kcl_off 3.497 s (1.006×)`, `v4_kcl_on 3.555 s (1.023×)`).
- **Host-load note (`*`) on `buck_stage`:** during the 5-rep `buck_stage` run (a
  ~25 s `tran` with only `12` DC iterations total, `< 0.1%` of runtime), the
  shared 32-core host experienced a background load spike (load average
  `51–65`), causing even `main` itself to swing `21.08–40.84 s` and `v4_off`
  `18.79–41.69 s` (in a 3-rep follow-up with `os.wait4`, `main` swung
  `21.0–35.5 s`, `v4_off` `21.0–36.5 s`, `v4_kcl_off` `26.5–39.7 s`, and
  `v4_kcl_on` `17.8–32.2 s`). Because `klu_refine` executes zero code on
  transient time steps (`12` DC solves only, identical to v3), `buck_stage`'s
  true active overhead remains indistinguishable from `1.00×`.

Reference full-corpus totals from v3 (**summed per-process elapsed wall time**
across 16 parallel workers — not CPU time — genuinely quiet with zero
`klu_refine_debug`):

- **Downstream `2,035` `both_ok` requests:** `main 2,940.9 s` ->
  `v3 kcl=off 2,813.0 s` (**`0.957×`**) -> `v3 kcl=on 2,845.5 s` (**`0.968×`**).
  Including the `119` requests that aborted early on `main` and now complete
  full transients under v3, all-`2,154` totals are `main 3,256.8 s` ->
  `v3 kcl=off 3,365.0 s` (`1.033×`) -> `v3 kcl=on 3,408.1 s` (`1.046×`; `+1.28%`
  over `kcl=off`).
- **Repository `6,553` merged-plan requests:**
  - `v3 kcl=off` vs `main`: `17,406.6 s -> 19,080.4 s` (**`1.096×`**).
    Transient-heavy blocks stay near `1.0×` (`strongarm 0.970×`,
    `double_tail 0.983×`, `double_tail_procedural 0.986×`, `buck_stage 0.990×`,
    `strongarm_four_tracks 1.030×`, `current_dac 1.042×`, `miller_ota 1.055×`),
    while DC-sweep-heavy blocks account for the overhead
    (`resistor_preamp 1.263×`, `preamp 1.467×`, `ota 1.481×`, `ota_fast 1.674×`,
    `ota_low_offset 1.720×`).
  - `v3 kcl=on` vs `main`: `22,865.2 s -> 26,524.3 s` (**`1.160×`**). The extra
    cost of `kcl=on` over `kcl=off` concentrates in transistor-only DC sweeps
    tightened to `1 pA` (`resistor_preamp 1.410×`, `ota_low_offset 1.751×`,
    `preamp 2.539×`), while transient-heavy blocks remain at `0.975×–1.063×`.

### M5: Repository post-layout and sign-off corpus (`main` vs v3, causal attribution)

Measured via the checked-in harness
(`klu_refine_study repo --workers 16 --kcl off|on`, discovering all **6,553**
unique post-layout and sign-off requests — `5,746` nominal + `807` mismatch —
strictly from merged `stage_<n>.binpb` plans across `236` pools, with
per-rawfile `.control` tolerances, strict raw-byte parity, expected output-set
verification, and sweep-axis/missing-vector/ non-finite checks):

| Metric (`6,553` requests, `236` pools, `53,934` common `.raw`) | `v3 (kcl=off)` vs `main` | `v3 (kcl=on)` vs `main` |
| -- | -: | -: |
| Baseline / v3 failures | `0` / `0` | `0` / `0` |
| Quiet violations (`klu_refine:` on stderr) | `0` | `0` |
| Missing expected / only-one-side / unreadable `.raw` | `0` / `0` / `0` | `0` / `0` / `0` |
| `no_operating_point` / structural / non-finite `.raw` diffs | `0` / `0` / `0` | `0` / `0` / `0` |
| Strict raw-byte identical `.raw` files | `19,681 / 53,934` | `13,801 / 53,934` |
| Complex AC `.raw` files | `2,185` | `2,185` |
| Over-tolerance `.raw` files (per-analysis `reltol`/`vntol`/`abstol`) | `1,326` | `1,640` |

**Verified causal attribution (correcting v2's attribution error):**

Running the same v3 binary with `klu_refine_kcl=off` vs `klu_refine_kcl=on`
against `main` and `main (reltol=1e-9)` separates what comes from **linear
refinement (`klu_refine=apply`)** from what comes from the **KCL guard
(`klu_refine_kcl=on`)**:

| Representative repo difference | `main` | `v3 (kcl=off)` | `v3 (kcl=on)` | Reference / causal mechanism |
| -- | -- | -- | -- | -- |
| **`ota_low_offset` (`gf180mcuD`) OP capture `v(xdut.x)`** | `1.566962317 V` | **`1.568233302 V`** | **`1.568233302 V`** | **`klu_refine=apply` alone** (linear refinement, **NOT** KCL guard: `kcl=off` and `kcl=on` agree to `2.2e-16 V`, both matching `main` at `reltol=1e-9` `1.568233302 V` to `0.12 nV`). AC gain shifts identically (`5.94e-4`). |
| **`buck_stage` (`sky130A`) `m4_0_op.raw` `i(vvdd)` & gate currents** | `i(vvdd) = −1.0373 nA`; `i(vvng) = −10.0 fA`, `i(vvpg) = −49.2 fA` (`main` SPARSE gives `−1.0526 nA`) | **`i(vvdd) = −0.9808 nA`**; **`i(vvng) = −4.7e-26 A`**, **`i(vvpg) = −3.4e-25 A`** | identical (`−0.9808 nA`) | **`klu_refine=apply` alone**: milliohm extracted power-mesh cancellation error (`56.5 pA` on KLU, `71.8 pA` on SPARSE; `v3` at default tolerance matches `v3` at `reltol=1e-9` to 13 digits; max `dc_or_op` diff `76.5 pA` on another corner). |
| **`power_switch` (`sky130A`) `dc_or_op` `i(vvdd)`** | `−1.2011 nA` | **`−1.1848 nA`** (`16.3 pA` shift) | identical | **`klu_refine=apply` alone**: driven milliohm-rail KCL error fixed; off-current spec reads load current and is unchanged in M7. |
| **`power_switch` (`gf180mcuD`/`sky130A`) `tran` `t=0+` `i(vvsleep)`** | `−21.96 nA` / `−9.68 nA` | `−21.96 nA` / `−9.68 nA` (unchanged) | **`−17.3 fA` / `−1.17 pA`** | **`klu_refine_kcl=on` only**: tightening transistor-only gate nodes in `tranop` to `1 pA` eliminates `t=0+` capacitive startup glitches. |
| **`inverter_x3` (`sky130A`) `tran` `t=0+` `i(vvdd)` / `i(vvin)`** | `+3.59 nA` / `−93.8 pA` | unchanged (`0` over-tol raws) | **`−4.14 pA` / `+0.43 fA`** | **`klu_refine_kcl=on` only**: same `tranop` transistor-only KCL tightening. |
| **`current_dac` (`gf180mcuD`) `tran` `t=0+` `i(vvc)` / `i(vvcn)`** | `+605 pA` / `+573 pA` | unchanged (`0` over-tol raws) | **`−0.97 fA` / `−1.30 fA`** | **`klu_refine_kcl=on` only**: same `tranop` KCL tightening (`229` `tran` rawfiles at `kcl=on` vs `0` at `kcl=off`). |
| **`double_tail` / `strongarm` `tran` vertical latch edge** | — | up to `157.6 mV` (`222×` tol) | identical | **`klu_refine=apply` alone**: sub-ps/few-ps timing shift on vertical regenerative latch edge from refined floating-tail `tranop`; all comparator specs pass in M7. |

Zero saved non-transient `dc`/`op` voltage vectors exceeded per-analysis
tolerance across all `6,553` requests under either `kcl=off` or `kcl=on`.

### M6: Per-deferral ablation on exact `.binpb` requests

To isolate each device-loader deferral cleanly (fixing v2's deck-export
`.spiceinit` mismatch), we built five single-ablation binaries from the exact v3
source (`wires-only`, `no-b4v5-sd`, `no-b4v5-body`, `no-b4v6`, `no-dio`) and ran
**all 2,154 downstream `.binpb` requests with per-request `.spiceinit`**
(identical to M1):

| Ablation variant (on all `2,154` downstream `.binpb` + `.spiceinit`) | Failing decks (aborts) | Failing groups | `> 10 V` traps | `dyngmin` / `truegmin` / `srcstep` |
| -- | -: | -- | -: | -: |
| `main` (pre-patch baseline) | `119` (`156`) | `11` gain-control, `108` preamp | `3` | `189` / `20` / `1` |
| `wires-only` (`kcl=off`) | **`9` (`18`)** | `6` gain-control, `3` preamp | `4` | `11` / `9` / `0` |
| `wires-only` (`kcl=on`) | **`9` (`19`)** | `6` gain-control, `3` preamp | `0` | `18` / `5` / `0` |
| `no-b4v5-sd` (`kcl=off`) | **`9` (`18`)** | `6` gain-control, `3` preamp | `4` | `11` / `9` / `0` |
| `no-b4v5-sd` (`kcl=on`) | **`9` (`19`)** | `6` gain-control, `3` preamp | `0` | `18` / `5` / `0` |
| `no-b4v5-body` (`kcl=off`) | `0` (`0`) | — | `4` | `9` / `0` / `0` |
| `no-b4v6` (`kcl=off`) | `0` (`0`) | — | `4` | `9` / `0` / `0` |
| `no-dio` (`kcl=off`) | `0` (`0`) | — | `4` | `9` / `0` / `0` |
| **Full v3 (`kcl=off`)** | **`0` (`0`)** | — | **`4`** | **`9` / `0` / `0`** |
| **Full v3 (`kcl=on`)** | **`0` (`0`)** | — | **`0`** | **`13` / `0` / `0`** |

What this proves — and what is bounded by corpus coverage:

1. **`bsim4v5` `gdpr`/`gspr` (`b4v5ld.c`, `+16` lines):** strictly necessary on
   the downstream corpus. Removing it alone (`no-b4v5-sd`) reproduces 100% of
   `wires-only`'s `9` failing decks (`18–19` aborts) and `5–9` `truegmin`
   fallbacks.
2. **`bsim4v5` `rbodyMod` (`b4v5ld.c`, `+58 −18` lines):** downstream uses only
   `gf180mcuD` `nfet_03v3`/`pfet_03v3` (`2,101 / 2,154` decks, all with
   `rbodyMod = 0`), so `no-b4v5-body` does not move downstream counts. In the
   repository corpus, **`2,999 / 6,553` requests** instantiate `sky130A` BSIM4v5
   FETs where every standard card sets `rbodyMod = 1` (`rb*=50 Ω`); on
   `buck_stage` `sky130A`, dropping `rbodyMod` leaves `4.4 fA` residual shift on
   `i(vvdd)`, and our pure device-only test (`b4v5_body_only` in
   `klu_refine_test.py`) proves `rbodyMod = 1` alone causes plain KLU to abort
   on a floating bulk net while `apply` solves it to the stock reference.
3. **`bsim4v6` `gdpr`/`gspr` (`b4v6ld.c`, `+16` lines) and `dio` `gspr`
   (`dioload.c`, `+9` lines):** neither `pfet_06v0` (`bsim4v6`) nor `diode_*`
   appears in the current downstream or repo block corpora (`0` instances), so
   `no-b4v6` and `no-dio` match full v3 on downstream. Both are Ledare-declared
   drawable cells in the pinned PDKs (`gf180mcuD` `pfet_06v0` + diodes,
   `sky130A` diodes), cost only 25 lines combined, are regressed by pure
   device-only tests with zero external wire resistors in `klu_refine_test.py`,
   and keep `klu_refine_pdk_cards_test.py` 100% green across all drawable PDK
   cards.

### M7: End-to-end suite (`klu_refine=off` and temporary `klu_refine=apply klu_refine_kcl=on` trial)

1. **Committed default (`klu_refine=off`, `klu_refine_kcl=off`) on the rebased
   v4 head:**
   - Command:
     `timeout -k 60 -s INT 3600 bazel test //... --keep_going --jobs=16`
   - Result: **`6,115 / 6,115` tests pass** (`100%`, including
     `//framework_tests/...`, `//third_party/ngspice/...`, and all block
     targets).
2. **Temporary local trial on v3 (carried over to v4 by the 100% raw-byte
   carry-over proof above) editing `ledare/sim/compile/deck.rs:1018` to emit
   `.options klu klu_refine=apply klu_refine_kcl=on` (reverted immediately
   after):**
   - Result: **`6,000 / 6,013` tests pass, `13` fail** (`432` executed;
     `1,472.7 s` elapsed, `167.24 s` critical path).
   - **Exact classification of all 13 failures (`0` block spec, layout, DRC/LVS,
     or sign-off check failures):**
     - **4 compiler / deck-text unit tests** asserting exact `.options klu`
       text: `//ledare/sim/compile:compile_test`,
       `//ledare/spec/measurements/framework:compile_protocol_test`,
       `//ledare/spec/measurements/framework:compile_rust_test`,
       `//ledare/spec/measurements/framework:decks_test`.
     - **2 manifest / rawfile SHA-256 pin tests:**
       `//ledare/spec/measurements/framework:captured_test`,
       `//ledare/tests/bench_geometry_test:bench_geometry_test`.
     - **7 recorded baseline / sign-off fixture exact-value tests:**
       `//framework_tests/private:python_baselines_ota_{gf180mcuD,sky130A}_actions_test`,
       `//ledare/signoff:fixture_pools_test`,
       `//ledare/signoff/{diode_bias,high_voltage_wells,resistor_currents,voltages}:*_recordings_test`.
   - **Block specs (`114 / 114` targets, `1,560 / 1,560` checks, exact
     same-commit comparison against `off`):**
     - **`1,560 / 1,560` PASS (`0` status changes)**; `1,394 / 1,560` checks
       printed identically; `0` changes to any `buck_stage` or `power_switch`
       spec.
     - **Every spec check whose printed margin moved (`7 / 1,560`):**

| Target | Spec check | `off` worst (margin) | `apply + kcl=on` worst (margin) | Margin delta |
| -- | -- | -- | -- | -: |
| `//blocks/ota:ota_low_offset_gf180mcuD` | `test_operating_point/systematic_offset` | `0.882447 mV` (`+82.4%`) | `0.882873 mV` (`+82.3%`) | `−0.1%` |
| `//blocks/double_tail:double_tail_gf180mcuD_postlayout` | `test_systematic_offset/systematic_offset` | `0.782567 mV` (`+21.7%`) | `0.783757 mV` (`+21.6%`) | `−0.1%` |
| `//blocks/ota:ota_low_offset_sky130A` | `test_frequency_response/dc_gain` | `47.2809 dB` (`+7.28094 dB`) | `47.2808 dB` (`+7.28084 dB`) | `−0.0001 dB` |
| `//blocks/miller_ota:miller_ota_sky130A` | `test_output_swing/dc_gain_at_output_high` | `58.7036 dB` (`+4.51822 dB`) | `58.7036 dB` (`+4.51824 dB`) | `+0.00002 dB` |
| `//blocks/ota:ota_sky130A` | `test_frequency_response/dc_gain` | `43.3529 dB` (`+3.35295 dB`) | `43.3529 dB` (`+3.35294 dB`) | `−0.00001 dB` |
| `//blocks/ota:ota_low_offset_sky130A_postlayout` | `test_frequency_response/dc_gain` | `47.2011 dB` (`+7.20106 dB`) | `47.2011 dB` (`+7.20105 dB`) | `−0.00001 dB` |
| `//blocks/resistor_preamp:resistor_preamp_sky130A_postlayout` | `test_frequency_response/gain` | `13.9897 dB` (`+3.98968 dB`) | `13.9897 dB` (`+3.98967 dB`) | `−0.00001 dB` |

The remaining `159` changed `PASS` checks are last-digit shifts or `1e-9..1e-7`
finite-difference gradient sensitivities (all at `+100.0%` margin). All `1,354`
non-spec block tests (including all sign-off checks) passed with zero
substantive report changes.

______________________________________________________________________

## Review of v1, v2, and partial v3

### Resolution of v1 review (`28e8e090d`)

| Review item (v1) | Resolution (v2 -> v3) |
| -- | -- |
| Plain-double residual + no acceptance check regressed `cancel.cir`. | Knuth `TwoSum` + `TwoProd` double-double residual with strict Pareto acceptance guard (`cancel.cir` exact `−1 nA`). |
| `measure` mode changed load order (`order-active.cir`); `SetExact` duplicated formulas. | Removed `measure`, `measure_solve`, `CKTkluRefineSetExact`, and transient-step refinement (`dctran.c`). |
| Harness bugs and transient/rail/DC-only gaps. | Rewritten DC-only patch and `klu_refine_study.py`; M5 and M7 validate full waveforms and block specs. |

### Resolution of v2 review (`6313f25f5`)

| Review item (v2) | Resolution in v3 |
| -- | -- |
| **Blocker 1 (`switch.cir`):** `CKTload` reordered `RES` after `SW`, making `apply` fail singular where stock factored. | Removed `RES` reordering; unified `RES`, `SW`, `CSW`, `VCCS`, `rshunt`, `CKTdiagGmin`, and device series `R` under one deferral path with exact double-double CSC accumulation + singular-factorization/1x1-zero-pivot stock retry (`switch.cir`, `csw.cir`, `newwrong.cir`, `newsingular.cir`, `wrong-answer.cir`, `retry.cir`, `nl_retry.cir` all regressed). |
| **Blocker 2 (`switchdiode.cir`):** un-deferred `SW` erased diode `gmin` in `A_dev` before snapshot, causing `apply` to move from exact `−1 V` to `−1.2308 V`. | Deferring `SW`/`CSW`/`VCCS` before snapshotting `A_dev` keeps diode `gmin` intact (`switchdiode.cir` returns exact `−1.0 V`). |
| **Blocker 3 (License lint):** `klu_refine.patch` lacked leading SPDX header, failing `bazel build --config=lint //tools/lint:licenses`; two added trailing spaces in patch. | Added complete upstream + Lumiary SPDX header (`BSD-3-Clause AND LicenseRef-BSIM4-Legacy`); zero trailing spaces in added patch lines; full `bazel build --config=lint //...` passes. |
| **Ungated KCL guard & `overflow.cir`:** KCL guard always on, tightening `diode.cir` at `reltol = 1e-3`, and rejecting on overflow. | Gated behind `.options klu_refine_kcl=off\|on` (default `off`); non-finite residual/tolerance falls back to stock `NIconvTest` (`kcl_nonfinite`); `overflow.cir`, `diode.cir`, and `nonfinite_kcl.cir` regressed. |
| **Over-broad device loaders & diagnostic hooks in `cktop.c`/`dctrcurv.c`:** 7 loaders including unreachable BSIM3/BSIM4.7/4.8; `max_dv` was last-solve only; early failures uncounted. | Trimmed to 3 reachable PDK loaders (`b4v5ld.c`, `b4v6ld.c`, `dioload.c`) enforced by `klu_refine_pdk_cards_test.py` + pure device-only tests; removed `cktop.c` and `dctrcurv.c` edits; single per-`NIiter` debug line with running maxima and `retries`/`kcl_nonfinite`/`eval_fail` counters. |
| **Numerical hygiene:** GCC ignores `#pragma STDC FP_CONTRACT`; unscaled `vec_norm2` could overflow/underflow. | Added `#pragma GCC optimize("fp-contract=off")` and `#error` on `__FAST_MATH__` / unsupported compilers (disassembly verified under Clang and GCC); overflow-safe scaled `vec_norm2` and `vec_dot_scaled`. |
| **Study harness & document errors:** default `repo` dropped mismatch, allowed empty discovery, used global `min(reltol)` and Python `==`, skipped missing vectors/axes/`no_operating_point`, reused `cost` temp dir, mislabeled elapsed time as CPU, misstated `8/14` PMOS aborts, misattributed `1.271 mV` to KCL guard, ran M6 on `.deck.sp` without `.spiceinit`, and indented an M7 bullet into a code block. | Fixed every issue in `klu_refine_study.py` (merged-plan discovery, mismatch on by default, strict raw-byte parity, per-rawfile tolerances, separate `cost` dirs with exit/output validation, honest elapsed-time labels), re-ran M1–M7 cleanly, isolated `kcl=off` vs `kcl=on`, and corrected all numbers and attributions above. |

### Resolution of partial v3 review (`1a90d424c`)

Two independent review runs on v3 at `1a90d424c` were each cut short by their
provider, so the v3 review was **partial** (further findings may appear in the
next review round). Every finding raised by both runs was addressed in v4:

| Review item (partial v3) | Resolution in v4 |
| -- | -- |
| **Blocking 1 (`mixed.cir` — `A_dev` loses a stamp that `main` keeps):** behavioral `−1024 S` + kept-apart closed CSW `+1024 S` left `−1024` in `A_dev` when diode `gmin = 2^-44` arrived, rounding `gmin` away (`−1.5 V` vs `main`'s `−1.0 V`, zero retries, zero KCL rejects). | Replaced unconditional deferral with the online running-value invariant `\|Ax\| <= \|Ax + F\|` at every handled stamp and at end-of-load, adding cancelling handled stamps in place with exact Knuth `TwoSum` compensation into `comp`. Regressed `mixed.cir` (`−1.0 V`, `inplace > 0`, `0` fallbacks), `mixed_with_1ohm` (`1 Ω` coupled second weakly held node `b`, `−1.0 V` on both, `0` fallbacks), and `inplace_twosum` (`TwoSum` compensation recovers `1.0 V` where `main` aborts singular). Documented why a single-pass dual stock+deferred matrix cannot be built from unhandled loaders writing straight into `KLUmatrixAx`. |
| **Blocking 2 (non-transactional `CKTload` replay in `niiter.c`):** `KLUretrySnapshot` restored only `CKTstate0`, scalars, and two global XSPICE flags, leaving per-instance XSPICE state, allocated analog state slots, and cached device values mutated on replay. | Deleted `KLUretrySnapshot`, `ni_klu_stock_retry`, and `#include "ngspice/mif.h"` completely (`niiter.c` shrinks from `+179 −4` to `+84 −6`). Replaced with the single no-replay fallback rule: on `fb_inv`, `fb_sing`, or `fb_nonfin`, leave `CKTrhs = CKTrhsOld`, set `CKTnoncon = 1` and `NISHOULDREORDER`, and run the rest of that `NIiter` call on the unmodified stock path (`0` replays). |
| **Should-fix (`retry_snap.state0` leak on `CKTload` error; missing non-finite check after fallback; inconsistent `0*x = 1e-15` test framing):** | Removing `retry_snap` eliminates the leak completely; on fallback the subsequent stock iterations pass through stock `NIconvTest` (which rejects non-finite iterates per `op_soundness.patch`); relabeled the `0*x = 1e-15` test explicitly as a stock-compatibility policy test and added tests for all three fallback paths (`fb_inv` via `VCCS`+`VDMOS` and `CSW`+`MOS1`, `fb_sing` linear and nonlinear-diode, and `fb_nonfin` via 1x1 `klu_refactor` zero pivot). |
| **Other reviewer decks (`dd.cir`, `exact.cir`, `alias.cir`, `hole.cir`, `parity.cir`):** | Ran every deck on `main` and v4 and added all five to `klu_refine_test.py` (`dd.cir` and `exact.cir` recover `1.0 V`, `alias.cir` recovers `52/37 V` to `3e-16 V` vs `main`'s `9e-10 V` error, `hole.cir` preserves `op_soundness.patch` entry-less node rejection, and `parity.cir` verifies default-off parity). |

______________________________________________________________________

## What is not covered and recommendation

### Remaining gaps

| Gap | Risk / impact | Recommended handling |
| -- | -- | -- |
| **SPARSE solver** (used by `Noise` and non-KLU decks) | Floating-net chains err even more on SPARSE (`−244.5 mV` vs `+2.64 mV`). | Out of scope unless a SPARSE analysis hits floating-net failures. |
| **Complex solves (`ac`, `noise`)** | At `w > 0`, `j*w*C >> gmin` except at very low frequency (`w*C <= 1e-11` S). | Leave unpatched unless a low-frequency AC deck triggers cancellation. |
| **Uncovered device models / modes** (non-drawable `sky130A` RF/HV/SONOS/special SRAM, BJT, JFET, SOI, VBIC, HiSIM, OSDI, diode self-heating) | Not deferred. | Guarded automatically by `klu_refine_pdk_cards_test.py` for pinned PDKs; adding a model takes ~10–15 lines via `CKTkluRefineDeferBranch`. |
| **Long `dc` sweeps (`MODEDCTRANCURVE`)** | `ota_low_offset` 401-pt DC sweeps slow down `2.04×–2.23×` on v4 (`1.74×–1.94×` on v3) due to per-stamp online invariant checks, and `preamp` repo DC sweeps reach `2.54×` under `kcl=on` due to `1 pA` tightening on transistor-only nodes. | Acceptable for opt-in merge (`1.096×`–`1.160×` v3 corpus totals; transient-heavy blocks near `1.00×`), or a follow-up can gate `MODEDCTRANCURVE` to stall-only refinement or restrict `klu_refine_kcl=on` to `MODEDCOP \| MODETRANOP`. |
| **Limits of running-value invariant, GMRES acceptance, and KCL guard** | The running-value invariant does not cover cancellation between `main`'s own rounding errors; acceptance cannot recover from a severely corrupted preconditioner `M` or loss already inside `A_dev`/`b`; KCL guard cannot distinguish bistable roots, sub-tolerance residuals, or model zero crossings. | Documented explicitly; both features remain strictly opt-in. |
| **macOS arm64 measurement** | M1–M7 and v4 carry-over/M4 ran on Linux x86_64 (`klu_refine_test.py` avoids last-bit assertions and `niklurefine.c` enforces contraction-off). | Run `//third_party/ngspice:klu_refine_test` and a spot-check of M4 on macOS CI before enabling globally. |
| **Ngspice upgrade maintenance** | Carries a 2,687-line patch touching 19 files (`+2,213 −29`, only 3 PDK device loaders, `niiter.c` reduced to `+84 −6` with zero `CKTload` replay). | Keep isolated behind `klu_refine.patch` and consider upstreaming `niklurefine.c` + deferral hooks. |

### Recommendation

1. **Merge v4 opt-in (both `klu_refine=off` and `klu_refine_kcl=off` by
   default):** zero impact on default builds (full test suite and
   `bazel build --config=lint //...` pass cleanly on the rebased head), all v1,
   v2, and partial v3 review blockers are resolved and regressed, v3's M1–M7
   results carry over byte-for-byte across all `8,707` requests (`122,024`
   `.raw` files), and PDK model-card coverage is automatically guarded.
2. **Adoption in a separate follow-up PR (after macOS CI verification):** enable
   **both** `klu_refine=apply` and `klu_refine_kcl=on` together in
   `ledare/sim/compile/deck.rs` (and refresh the 13 pinned deck-text, digest,
   and sign-off recording goldens). Enabling `klu_refine=apply` alone with
   `klu_refine_kcl=off` fixes all `119` downstream aborts and all driven-rail /
   `ota_low_offset` OP errors at `1.096×` repo elapsed time, but leaves `4`
   silent `+32.265 V` BSIM4v5 non-root captures on the downstream preamp (1 more
   than `main`). Pairing it with `klu_refine_kcl=on` eliminates all `119` aborts
   **and** all `4` silent `+32.265 V` traps (`0` `> 10 V` excursions across all
   `2,154` downstream requests and all saved points), eliminates `t=0+` startup
   current glitches on `power_switch`/`inverter_x3`/`current_dac`, and passes
   `1,560 / 1,560` repository block specs with at most `0.1%` margin movement.
   If the `1.160×` repo elapsed time (specifically `2.54×` on `preamp` DC
   sweeps) becomes material, restricting `klu_refine_kcl=on` to
   `MODEDCOP | MODETRANOP` (or stall-only refinement on `MODEDCTRANCURVE`) is a
   small, targeted follow-up.
