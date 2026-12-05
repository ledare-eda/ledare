<!--
SPDX-FileCopyrightText: Lumiary AB
SPDX-License-Identifier: Apache-2.0
-->

# Proposal: branch-wise residual refinement for KLU linear solves

Status: implemented on 2026-12-05, in the pull request that proposed it (#108),
which also switches it on in every compiled deck; on `main` after PR #91
(`6ad8c462ce37de03a34ff547e1f6125d512c6c9b`, merged, which removed ngspice's
transient operating-point fallback). The v6 solver patch lives in
[`third_party/ngspice/klu_refine.patch`](../../../third_party/ngspice/klu_refine.patch)
(`klu_refine=off` and `klu_refine_kcl=off` remain ngspice's own defaults); the
same PR switches every compiled Ledare deck
(`ledare/toolbox/ngspice/compile/deck.rs`) to
`.options klu klu_refine=apply klu_refine_kcl=on`, adds ngspice-report
verification in
[`ledare/spec/measurements/framework/decks_ngspice_test.py`](../../../ledare/spec/measurements/framework/decks_ngspice_test.py),
refreshes the affected deck-text and x86 exact-recording goldens, and records
the decision in
[netlists_and_simulation.md](../../internal/decisions/netlists_and_simulation.md#the-simulator).

v6 resolves the [v5 review's](#resolution-of-v5-review-answered-in-v6)
device-written-sum rounding limit and recheck findings directly in code:

- **Every matrix write in every in-scope DC device loader is compensated
  (`CKTkluRefineAddEntry`):** instead of treating the binary64 running sum that
  unhandled loaders write into `KLUmatrixAx` as exact, all 12 non-empty DC
  loaders across the 14 examined device types route every non-OMP matrix write
  through `KLU_REFINE_ADD` / `KLU_REFINE_SUB` (calling an out-of-line
  `CKTkluRefineAddEntry` compiled with FP contraction disabled when active, and
  falling back to the verbatim stock C statement when inactive or outside
  `CKTload`) or `KLU_REFINE_BRANCH` / `KLU_REFINE_QUAD`. Every matrix write made
  by an in-scope device enters the linear operator
  `(Ax + comp + F + CKTdiagGmin)` exact to double-double precision (~106 bits).
  All three v5 review decks (`6.7%`, `33%`, and `selfshort_xfirst`) and
  `mixed_res` now return exact `−1.0 V` with `0` fallbacks and `0` KCL rejects.
- **Unconditional handled-branch deferral; no detector and no `fb_inv`:**
  because every in-scope device write is compensated in double-double, handled
  linear conductance elements (`RES`, `VCCS`, `rshunt`, `CKTdiagGmin`, and
  `BSIM4v5`/`BSIM4v6`/`Diode` internal series/body resistances) are always
  deferred into `F` and `quads[]` (preserving branch-wise cancellation and
  `row_iohm` for `klu_refine_kcl=on`). The keep-apart-vs-in-place split, the
  `|Ax| <= |Ax + F|` detector, and `fb_inv` are deleted; the same-mode no-replay
  fallback remains for `fb_sing` and `fb_nonfin`.
- **Fail-closed `USE_OMP` scope check and static raw-write guard:**
  `CKTkluRefineCheckScope` fails closed under `#ifdef USE_OMP`
  (`scope=off reason=USE_OMP`), and
  [`//third_party/ngspice:klu_refine_sources_test`](../../../third_party/ngspice/klu_refine_sources_test.py)
  reads the patched `@ngspice` sources of all 14 in-scope device types and fails
  if the text that a DC load can reach names a matrix pointer outside the
  `KLU_REFINE_*` macros. It is a check of text, and does not prove that no write
  is left.
- **Debug line echoes `kcl=on|off`:** `NIkluRefineEndIter` now prints `kcl=on`
  or `kcl=off` on each per-`NIiter` debug line (answering the v5 recheck's
  question of how a deck test verifies that `klu_refine_kcl=on` actually took
  effect), and drops the deleted `inplace=` and `fb_inv=` fields.
- **Full v6 verification across both corpora (`8,675` requests):** v6 vs v5
  across all `2,154` downstream and `6,521` repository requests under both
  `klu_refine_kcl=off` and `klu_refine_kcl=on` produces **`0` failures**, **`0`
  `scope_off`**, **`0` `fb_sing`/`fb_nonfin`**, **`0` `kcl_nonfinite`/
  `eval_fail`**, and **`0 / 51,604` single-point plots over per-analysis
  tolerance** (at `kcl=on`, max single-point voltage diff is `2.38 mV`
  downstream and `23.9 µV` across the repository, with `0` non-transient
  multi-point exceedances). Quiet corpus cost vs `main` is `1.010×` / `1.019×`
  on downstream `both_ok` (`1.082×` / `1.097×` all `2,154` including `main`'s
  `119` early aborts) and `1.142×` / `1.150×` across the `6,521`-request
  repository corpus (`+0.72%` for `kcl=on` over `kcl=off`, `+1.3%` over v5).
  Options-off binary `.raw` parity with `main` is verified byte-for-byte on
  `device-parity.cir` and `12 / 12` `.raw` files from real extracted decks.

## The question and background

Does ngspice's double-precision cancellation error on nets with no DC path
matter in realistic extracted circuits, and if it does, does correcting it
inside the linear solve work cleanly without regressing existing simulations?

When a floating or weakly held net contains low-resistance wire branches,
controlled conductances, or MOSFET/diode internal series conductances `G`
alongside tiny off-device conductances `g` (typically `gmin = 1e-12` S), forming
`G + g` in one binary64 double inside the nodal matrix discards `g`'s low bits.
In a linear solve that shifts the net's common-mode voltage; inside Newton
iteration the rounding flips from step to step and prevents convergence. After
PR #91 merged on `main`, such operating points fail honestly instead of silently
returning the end of a 10 µs transient fallback.

The versions v1 to v6 named below are the successive revisions of PR #108. The
v1 prototype established that `119 / 2,154` extracted decks (`156` aborted
analyses) of a downstream 12-bit SAR ADC failed OP convergence on `main`, and
that branch-wise refinement eliminated all 119 failures while showing transient
time steps did not need refinement (`0 / 37.8 M` steps affected, because
`C / h >> gmin`). v2 scoped refinement to DC solves only and added double-double
residual evaluation, an acceptance guard, and an always-on KCL guard. An
independent review of v2 found two analytic blockers (`switch.cir` and
`switchdiode.cir`), a missing SPDX header, over-broad device loader hunks, an
un-gated KCL guard (`overflow.cir`), and harness/attribution errors, all fixed
in v3. A partial review of v3 found two further blockers — an `A_dev` stamp lost
when an unhandled negative conductance cancelled a kept-apart switch
(`mixed.cir`), and a non-transactional `CKTload` replay in `NIiter` — addressed
in v4. A full review of v4 found that the end-of-load `|Ax| <= |Ax + F|` check
does not prove the absence of intermediate running-value loss under arbitrary
unchecked writes, that iter-1 fallback advanced `CKTmode`/`iterno` past
`MODEINITJCT` and the `iterno == 1` convergence guard, that v4 lacked full
corpus-level cost numbers, and that arbitrary unexamined ngspice devices should
be excluded at setup time — all resolved in v5. A full review of v5 found an
in-scope deck on which `apply` is worse than `main` through rounding inside a
device-written sum, a premise that was wrong as written, and an overstated
recommendation; v6 eliminates that device-written-sum rounding limit in code by
compensating every matrix write across all 14 in-scope DC device loaders, drops
the now-unnecessary `|Ax| <= |Ax + F|` detector and `fb_inv` fallback, adds a
static raw-write source guard, fails closed under `USE_OMP`, and echoes
`kcl=on|off` on the debug line.

## What v6 builds

[`third_party/ngspice/klu_refine.patch`](../../../third_party/ngspice/klu_refine.patch)
(**24 files, 3,586 lines, `+2,626 −320`**, leading SPDX header
`BSD-3-Clause AND LicenseRef-BSIM4-Legacy`, zero SuiteSparse/KLU files touched),
documented in
[`third_party/ngspice/README.md`](../../../third_party/ngspice/README.md#patches)
and regressed by
[`third_party/ngspice/klu_refine_test.py`](../../../third_party/ngspice/klu_refine_test.py),
[`third_party/ngspice/klu_refine_sources_test.py`](../../../third_party/ngspice/klu_refine_sources_test.py),
[`third_party/ngspice/klu_refine_pdk_cards_test.py`](../../../third_party/ngspice/klu_refine_pdk_cards_test.py),
and
[`ledare/pdk/klu_refine_lowering_test.py`](../../../ledare/pdk/klu_refine_lowering_test.py),
implements five design pillars:

### Examined 14-device scope list, compensated writes, and PDK poly-resistor lowering

Activation is decided once per `CKTload` in `CKTkluRefineBeginLoad`: active only
under `.options klu` when `klu_refine=apply`, `CKTmode & MODEDC` (excluding
`MODEINITSMSIG` and `MODETRANOP && MODEUIC`), the setup-time scope check
`CKTkluRefineCheckScope` passed, and no fallback has fired in the current
`NIiter` call. When `klu_refine=off` (the default), or on any transient time
step, `tran ... uic`, `MODEINITSMSIG` load, complex `ac`/`noise` solve, SPARSE
solve, OpenMP build (`USE_OMP`), or out-of-scope circuit, ngspice executes the
unmodified stock path bit-for-bit with zero diagnostic output (out-of-scope
circuits and `USE_OMP` builds print `klu_refine: scope=off reason=<name>` once
per circuit lifetime only when `klu_refine_debug` is also enabled).

`CKTkluRefineCheckScope` runs at the end of `CKTsetup` (and lazily in
`CKTkluRefineBeginLoad` if `CKTsetup` did not run under the current option
state). Under `#ifdef USE_OMP`, it returns `scope=off reason=USE_OMP`
immediately because the `#ifdef USE_OMP` loader branches are intentionally
unmodified. Otherwise it walks `ckt->CKThead[0..DEVmaxnum-1]`, skips device
types with no instantiated models (`mod->GENinstances == NULL`, so unused
`.model` cards do not disable scope), and matches `DEVices[i]` by singleton
pointer equality against `get_*_info()` for the **14 examined device types**
below, plus an explicit check under `#ifdef RFSPICE` (enabled in
`ngspice.BUILD.bazel`) that rejects any `Vsource` instance with
`VSRCisPort || VSRCportNum > 0` (`reason=Vsource:port`).

Every non-OMP matrix write across all 12 non-empty in-scope DC loaders is routed
through macros in `src/include/ngspice/cktdefs.h`:

- `KLU_REFINE_ADD(ckt, ptr, val)` / `KLU_REFINE_SUB(ckt, ptr, val)`: when
  `ckt->CKTkluRefineActive` is set, evaluates `ptr` and `val` once and calls
  out-of-line `CKTkluRefineAddEntry(ckt, ptr, val)` (compiled inside
  `niklurefine.c` with FP contraction disabled). `CKTkluRefineAddEntry` checks
  `in_load` and pointer membership in `KLUmatrixAx[0..KLUmatrixNnz-1]` before
  adding into `Ax` via Knuth `TwoSum` with rounding error accumulated into
  double-double `comp`; if inactive or declined (e.g. outside `CKTload` during a
  `.dc` resistor sweep or `.sens`, or a ground pointer), the macro executes the
  verbatim stock `*(ptr) += val` / `*(ptr) -= val` statement.
- `KLU_REFINE_BRANCH(ckt, n1, n2, g, p11, p22, p12, p21)` /
  `KLU_REFINE_QUAD(ckt, pos, neg, cpos, cneg, g, pp, nn, pn, np)`:
  unconditionally defers a handled linear conductance quad into normalized
  double-double `F` and `quads[]` (preserving branch-wise cancellation in
  `eval_exact_dd` and `row_iohm` for `klu_refine_kcl=on`), falling back to the
  verbatim stock 4-pointer writes when inactive or declined.

| `dev.c` index | Device (`DEVpublic.name`) | Matrix entries stamped in `MODEDC` | v6 handling in DC load path |
| -: | -- | -- | -- |
| `1` | `ASRC` (`B` source, and lowered PDK poly `R`) | Arbitrary Jacobian entries `(pos/neg, ctrl)` | `KLU_REFINE_ADD` / `KLU_REFINE_SUB` (`7` sites in `asrcload.c`) |
| `11` | `BSIM4v5` (`gf180mcuD` & `sky130A` FETs) | Nonlinear `(d', g, s', b')`, plus `gdpr`/`gspr` (`rdsMod == 0`) & `rbodyMod` (`0` or `1`) | `KLU_REFINE_BRANCH` for `gdpr`/`gspr` & `rbodyMod`; `KLU_REFINE_ADD`/`SUB` for all `103` other non-OMP writes (`b4v5ld.c`) |
| `12` | `BSIM4v6` (`gf180mcuD` `pfet_06v0`) | Nonlinear `(d', g, s', b)`, plus `gdpr`/`gspr` (`rdsMod == 0`) | `KLU_REFINE_BRANCH` for `gdpr`/`gspr`; `KLU_REFINE_ADD`/`SUB` for all `103` other non-OMP writes (`b4v6ld.c`) |
| `17` | `Capacitor` (`C`) | None in `MODEDC` (transient branch only) | `KLU_REFINE_ADD` / `KLU_REFINE_SUB` (`4` sites in `capload.c`) |
| `18` | `CCCS` (`F`) | Branch-column entries `(pos, contBr)`, `(neg, contBr)` | `KLU_REFINE_ADD` / `KLU_REFINE_SUB` (`2` sites in `cccsload.c`) |
| `19` | `CCVS` (`H`) | Branch-row / branch-column entries | `KLU_REFINE_ADD` / `KLU_REFINE_SUB` (`5` sites in `ccvsload.c`) |
| `22` | `Diode` (`D`) | Nonlinear `gd`, `gspr` (`!selfheat`), sidewall `gsprsw`/`gdsw`, self-heating | `KLU_REFINE_BRANCH` for `gspr`; `KLU_REFINE_ADD`/`SUB` for all `32` other writes including `gsprsw`/`gdsw` (`dioload.c`) |
| `29` | `Inductor` (`L`) | Branch-row / branch-column `±1` entries in `MODEDC` | `KLU_REFINE_ADD` / `KLU_REFINE_SUB` (`7` sites across `IND` & `MUT` in `indload.c`) |
| `30` | `mutual` (`K`) | None (`DEVload == NULL`) | N/A |
| `31` | `Isource` (`I`) | None (writes `CKTrhs` only) | N/A |
| `42` | `Resistor` (`R`) | 4-terminal node-to-node quad `(pos, neg)` | `KLU_REFINE_BRANCH` (`resload.c`; `RESacload` untouched) |
| `48` | `VCCS` (`G`) | 4-terminal node-to-node quad `(pos, neg, cpos, cneg)` | `KLU_REFINE_QUAD` (`vccsload.c`) |
| `49` | `VCVS` (`E`) | Branch-row / branch-column entries | `KLU_REFINE_ADD` / `KLU_REFINE_SUB` (`6` sites in `vcvsload.c`) |
| `50` | `Vsource` (`V`, excluding `VSRCisPort`) | Branch-row / branch-column `±1` entries | `KLU_REFINE_ADD` / `KLU_REFINE_SUB` (`16` sites in `vsrcload.c`; RF ports rejected at setup) |
| — | `rshunt` & `CKTdiagGmin` (`cktload.c`) | Node diagonals after device loop | Deferred in double-double (`cktload.c`) |

`//third_party/ngspice:klu_refine_sources_test` reads the patched `@ngspice`
sources of every device on this list. In each device directory it takes every
`.c` file, less code compiled only under `USE_OMP` and less the bodies of the
functions that the device's `*init.c` registers in another slot than `.DEVload`
(AC, pole-zero, noise, sensitivity, setup, binding), and fails if what is left
names a matrix pointer field, a binding field, the circuit matrix or a
sparse-matrix call anywhere outside the four macros. It reads text, not the
program: it cannot see a pointer that reaches a loader some other way (a macro
that builds the field's name, say), and it trusts each `*init.c` for which
functions are not DC loaders.

**Why `ASRC` is on the allowlist (PDK poly resistors):** Ledare's SPICE
netlister (`ledare/toolbox/ngspice/compile/spice_writer.rs`) never emits `B`
cards directly, but ngspice's own netlist front end (`src/frontend/inpcom.c`)
lowers any resistor whose expression depends on node voltages `v(...)` into an
`ASRC` (`B` source). Both pinned PDKs define every drawable poly resistor with
`abs(v(...))` voltage coefficients:

- **`gf180mcuD`**: `ppolyf_u` (`min_width_nm = 800`, `min_length_nm = 1000`,
  `374 Ω/sq`, `160 Ω` `RES` heads; body `rb` uses `abs(v(11,21))`) and
  `ppolyf_u_1k` (`min_width_nm = 1000`, `min_length_nm = 1000`, `1,029 Ω/sq`,
  `170 Ω` `RES` heads).
- **`sky130A`**: `sky130_fd_pr__res_high_po_0p35` (`fixed_width_nm = 350`,
  `min_length_nm = 510`, `387 Ω/sq` / `1,112.41 Ω/µm` body + `590 Ω` `rcon`;
  both `rend` and `rhrpoly_0p35` use `abs(v(r0,r1))`).

These poly resistors appear in `1,762 / 6,521` (`27.0%`) of repository requests
(`miller_ota`, `resistor_preamp`, `rc_lowpass`, and `voltage_divider*`;
`0 / 2,154` downstream requests). In v6, `ASRC`'s matrix writes route through
`KLU_REFINE_ADD` / `KLU_REFINE_SUB`, so they enter `(Ax + comp)` exact to ~106
bits regardless of conductance magnitude (including cancelling `1 kS` `B` +
diode

- `G` decks); `ASRC` is still not decomposed into a branch-wise 4-terminal
  `quad` for `row_iohm` or branch-difference cancellation across two distinct
  nodes.

### Exactness and limits

For each CSC matrix entry `k` during an active `MODEDC` `CKTload`, let `Ax[k]`
be the running binary64 sum of non-deferred device writes, `comp[k]` the lazily
allocated normalized double-double sum of exact Knuth `TwoSum` rounding errors
from every `CKTkluRefineAddEntry` call on entry `k`, and `F[k]` the normalized
double-double sum (`acc_hi[k]`, `acc_lo[k]`) of unconditionally deferred handled
linear conductances (`RES`, `VCCS`, `rshunt`, and `BSIM4v5`/`BSIM4v6`/ `Diode`
internal ohmic branches). At end of `CKTload`, `CKTkluRefineSnapshotAndStamp`
snapshots `A_dev = Ax` and `comp`, adds `CKTdiagGmin` in double-double, and
writes `rounded(Ax + comp + F + CKTdiagGmin)` once into `KLUmatrixAx`.

**What is exact (up to double-double precision, ~106 bits):**

- Every matrix write made during an active `MODEDC` `CKTload` by any of the 14
  in-scope device types enters the linear operator
  `A_exact = (Ax + comp + F + CKTdiagGmin)` without binary64 summation loss up
  to double-double's ~106-bit significand span.
- Every handled linear conductance quad (`RES`, `VCCS`, `rshunt`, `BSIM4v5`
  `gdpr`/`gspr` + `rbodyMod`, `BSIM4v6` `gdpr`/`gspr`, `Diode` `gspr`) is
  additionally stored in `quads[]` so `eval_exact_dd` evaluates
  `g_q * (x_cpos - x_cneg)` branch-wise without common-mode cancellation and
  `NIkluRefineConvTest` tracks `row_iohm`. `CKTdiagGmin` is not a quad: it is
  added to `F` at the end of the load and evaluated as a diagonal term. The body
  resistances of `BSIM4v6` stay inside their loader expressions; the pinned PDK
  cards keep them off (`klu_refine_pdk_cards_test`).
- Because every matrix write is compensated directly — independent of load
  order, write signs, or running magnitude — v5's one-sign load-order premise,
  its `|Ax| <= |Ax + F|` detector, `fb_inv`, and its device-written-sum rounding
  limit are all eliminated. On the v5 review's `6.7%` deck (`B1 = 512 S`,
  self-shorted `DX` with `gd = 256 + 2^-44 S`, `R2 = 2^40 Ω`, `G1 = −512 S`),
  its `33%` deck (`B1 = 2048 S`, `G1 = −2048 S`, `gd = 1024 + 2^-42 S`),
  `selfshort_xfirst`, and `mixed_res`, v6 keeps the `−2^-44 S` / `−2^-42 S` /
  `gmin` rounding residuals in `comp` and recovers **`−1.0 V`** on all four
  decks under both `klu_refine_kcl=off` and `klu_refine_kcl=on`, with
  `fb_sing = fb_nonfin = 0` and `kcl_rejects = 0`. All four decks are regressed
  in `klu_refine_test.py`.

**What is not exact (and why v6 still does not claim "never worse than
`main`"):**

1. **Pre-write binary64 expressions inside device loaders:** arithmetic computed
   into a C `double` *before* calling `KLU_REFINE_ADD` / `KLU_REFINE_SUB` (for
   example, a compact model forming `gd`, `gm`, or `gdpr + ...` in binary64
   before passing the value to the macro) is rounded identically to stock.
   Because v6 preserves that pre-write value without further matrix-summation
   rounding, stock's later rounding of matrix entries could in principle still
   cancel a pre-write expression error by coincidence on a constructed circuit.
2. **Right-hand side vector `b` (`CKTrhs`):** device RHS currents still
   accumulate in binary64 (`CKTrhs[i] += ...`). Rounding inside `b` is not
   compensated and enters `r = b - A_exact * x` unchanged. The v6 review built a
   deck of a behavioural source, two controlled sources and three current
   sources (`512 S` and `−512 S` cancelling, `9·2^-44 S` holding the node,
   currents of `±1 A` and `9·2^-53 A`) on which `main` returns the exact
   `−2^-9 V` and `apply` returns `−1.736e-3 V`, 11% off, with no fallback and no
   KCL reject. The right-hand side rounds `1 + 9·2^-53 − 1` to `8·2^-53`;
   stock's matrix sum rounds by the same ratio, so the two cancel, where v6
   makes the matrix exact and keeps the right-hand side's error. In the review's
   sweep of 289 power-of-two cases `apply` was the worse in 40. It takes
   ampere-scale currents cancelling at a node held by about `1 pS`. The deck is
   pinned as a known limit by
   `test_known_limit_rounding_in_the_right_hand_side`.
3. **Dynamic range beyond double-double (~106 bits):** entry sums spanning more
   than ~106 bits still lose low bits beyond the second double (demonstrated by
   `dd-range.cir` across the 180-bit span `2^60, 1, 2^-120`, where
   `exact = 1.0 V`, `off = −1.505e-36 V`, `apply = 2.0 V`).
4. **Device limiting state after fallback redo outside `MODEINITJCT`:** when
   `fb_sing` or `fb_nonfin` repeats an iteration on stock, `CKTstate0` limiting
   state is not snapshotted or restored (see below), so outside `MODEINITJCT`
   the repeated iteration is a valid stock Newton step rather than a
   bit-identical replay of `main` (not tested on a multistable circuit).
5. **Preconditioner corruption and what GMRES's acceptance bounds:** GMRES
   publishes a candidate only when neither of two global, tolerance-scaled
   measures of the patch's own operator `A_exact` against `b` (`r_eff` and
   `z_tol`) gets worse and one improves. The row allowance inside `r_eff`
   depends on the candidate, so this bounds neither the raw residual's size nor
   any single row's, and it cannot recover if KLU's binary64 LU preconditioner
   `M` is too corrupted for 6 × 32 restarted GMRES iterations to converge.
6. **A rounded matrix that KLU cannot factor:** KLU factors the rounded sum, and
   rounding can make that singular where the exact operator is not. The fallback
   then repeats the iteration on stock, so the correction does nothing there. A
   review's two-node deck shows it: a `1/1024 Ω` wire from `a` to `b` with a
   `7.04 TΩ` resistor across it, `7.04 TΩ` from `a` to ground and `0.142 pA`
   into `a`. The exact answer is `1 V` on both nodes; each rounded entry is
   `1024 S` plus one ulp, the rounded matrix is singular, and `main` and `apply`
   (`fb_sing = 1`, `solves = 0`) both return `0.625 V`. It takes a holding
   conductance below about an ulp of the wire's conductance, here `1.4e-13 S`
   against `1024 S`; `gmin = 1e-12 S` at a junction is above that for a wire of
   `1 mΩ` or more. Pinned as a known limit by
   `test_known_limit_rounded_matrix_singular_where_the_exact_one_is_not`.

### Single same-mode no-replay fallback rule

When KLU factorization reports `E_SINGULAR` (`fb_sing`) or the solve yields a
non-finite entry in `CKTrhs` (`fb_nonfin`, including `KLU_refactor`'s silent 1x1
zero-pivot path):

1. `NIkluRefineFallback` clears refinement state, copies `CKTrhsOld` back into
   `CKTrhs` over all `KLUmatrixNrhs` entries, sets `CKTnoncon = 1` and
   `NISHOULDREORDER`, increments the matching fallback counter (`fb_sing` or
   `fb_nonfin`), and sets `stock_for_iter = 1` so the rest of this `NIiter` call
   runs on the unmodified stock path (stock `CKTload`, stock factorization with
   `KLUloadDiagGmin = 1`, no GMRES refinement, no `klu_refine_kcl` check).
2. In `niiter.c`, **before** the `iterno > maxIter` limit check, `MODEINITJCT` /
   `MODEINITFIX` / `MODEINITPRED` mode transitions, and
   `SWAP(CKTrhs, CKTrhsOld)`, the fallback branch decrements `iterno`, charges
   the abandoned load to `ckt->CKTstat->STATnumIter++`, and `continue`s to the
   top of the loop. Thus `CKTrhsOld`, `CKTmode`, `iterno`, and `ipass` are all
   unchanged when stock repeats the iteration:
   - A fallback on iteration 1 in `MODEINITJCT` repeats `MODEINITJCT` on stock
     (matching `main` to solver tolerance on `BSIM4v5 ic=1,3,0`).
   - A fallback on iteration 1 of a continuation call (e.g., a `dc` sweep point
     starting near the prior point) still runs with `iterno == 1`, so stock's
     `iterno > 1` convergence guard still requires at least two stock solves.
3. **What is not restored (no `CKTload` replay snapshot):** device limiting
   state (`CKTstate0` junction voltages, etc.) is intentionally not snapshotted
   or restored (`KLUretrySnapshot` remains deleted). In `MODEINITJCT`, devices
   re-initialize from their `ic=`/junction rules so the repeated iteration
   matches `main` to solver tolerance; outside `MODEINITJCT`, the abandoned load
   has already updated limiting state, so the repeated stock iteration is a
   valid Newton iteration from the same `CKTrhsOld` and `CKTmode`, not a
   bit-identical replay of `main`.
4. **Stock-compatibility policy:** after fallback, the solve is `main`'s from
   that iterate on. For a genuinely inconsistent equation such as
   `0 * x = 1e-15` where stock sequential rounding leaves a 1-ULP artifact, this
   policy intentionally reproduces what `main` returns rather than aborting
   where `main` returned a finite value.

### Compensated branch-wise residual, GMRES, KCL guard, and diagnostics

- **Compensated branch-wise residual and restarted GMRES (`niklurefine.c`):**
  floating-point contraction is disabled explicitly for both Clang
  (`#pragma STDC FP_CONTRACT OFF`) and GCC
  (`#pragma GCC optimize("fp-contract=off")`), with `#error` under
  `__FAST_MATH__` or any compiler that cannot guarantee contraction-off. The
  object file of `niklurefine.c` holds no fused multiply-add on Linux x86_64,
  which shows little, as that target has none without `-mfma` (the binary as a
  whole has them only in the statically linked FFTW code). Whether the pragmas
  hold where the compiler fuses by default, as on macOS arm64, is not verified.
  `dd_add` uses full Knuth `TwoSum` (with finite guards) for both summation and
  renormalization; `eval_exact_dd` evaluates
  `r = b - (A_dev + comp) * x - diag(CKTdiagGmin) * x - sum_q g_q * (x_cpos - x_cneg)`
  using Knuth `TwoSum` and Dekker/C99-`fma` `TwoProd` per row (when
  `n_comp == 0`, `ax_dev_lo` is never allocated or read). Plain KLU solutions
  with `cur_z_stop <= 1.0 && cur_r_eff <= 1.0` skip GMRES immediately; otherwise
  left-preconditioned restarted GMRES (`M = 32`, up to 6 outer cycles,
  twice-is-enough MGS with overflow-safe scaled `vec_norm2`/`vec_dot_scaled`,
  current unknowns scaled by `vntol / abstol`, KLU's existing LU as
  preconditioner) writes a candidate back into `CKTrhs` **only** on strict
  Pareto improvement of `(r_eff, z_tol)` computed against `x_best`-fixed
  tolerances, or exact `r_max == 0`. So a published update worsens neither of
  those two tolerance-scaled measures **of the patch's own operator**, and is
  never non-finite; the measures are global, so no single row's raw residual is
  bounded, and it does **not** guarantee convergence or a forward-error bound if
  KLU's preconditioner `M` is severely corrupted by cancellation, nor does it
  detect roundoff already inside pre-write expressions or `b`, or residuals
  below `64 * DBL_EPSILON * M_i`.
- **Separately gated nonlinear KCL/KVL convergence guard
  (`klu_refine_kcl=off|on`, default `off`; `niconv.c`, `niklurefine.c`):**
  active only when both `klu_refine=apply` and `klu_refine_kcl=on` are set, the
  circuit is in scope, and no fallback has occurred in the current `NIiter`
  call. For an unknown value of either option `CKTsetOpt` prints an error and
  returns `E_BADPARM` (a missing value or a number gets the front end's
  `bad type given` instead); ngspice keeps the option's previous value and
  carries on with exit status 0, so a deck asking for `klu_refine_kcl=yes` runs
  without the guard. After stock `NIconvTest` passes, `NIkluRefineConvTest`
  evaluates `F(x_old) = b(x_old) - A_exact(x_old) * x_old` and rejects any
  non-overridden row exceeding:
  - **Voltage rows (`SP_VOLTAGE`):**
    `abstol + reltol * row_iohm[i] + 64 * DBL_EPSILON * M_i`, where
    `row_iohm[i]` sums deferred handled linear branch currents (`RES`, `VCCS`,
    `rshunt`, deferred device series `R`) plus `SP_CURRENT` unknown columns in
    row `i`, and `M_i` bounds binary64 representation roundoff
    (`64 * eps * M_i`, overflow-safe `scaled_eps_prod`). On a transistor-only or
    diode-only node with no connected linear conductance or current-unknown
    column, `row_iohm[i] == 0`, so the guard intentionally enforces
    `abstol + 64 * DBL_EPSILON * M_i` (`1 pA` nominal) regardless of `reltol`
    (catching non-root breakdown traps at `reltol = 1e-3`, documented via
    `diode.cir`).
  - **Current rows (`SP_CURRENT`):**
    `vntol + reltol * |rhs_b[i]| + 64 * DBL_EPSILON * M_i`.
  - **Non-finite fallback:** non-finite residual or tolerance increments
    `kcl_nonfinite` and falls back to stock `NIconvTest` rather than rejecting.
  - **Limits:** it tests the last load's stamps at the previous iterate, which
    carry the devices' limiting and bypass as that load applied them, so it is a
    test of that linearisation's balance; it does not catch genuine alternate DC
    equilibria on bistable nets, imbalances below
    `abstol + reltol * row_iohm[i] + 64 * eps * M_i` (e.g. `~14.2 nA` on a
    `1 µΩ`, `1 V` rail), compact-model spurious zero crossings, or out-of-scope
    / non-KLU / non-DC solves.
- **Minimal per-`NIiter` diagnostics (`klu_refine_debug`, off by default):**
  `cktop.c` and `dctrcurv.c` remain **completely untouched**. Under
  `klu_refine_debug`, out-of-scope circuits (and `USE_OMP` builds) log one
  `klu_refine: scope=off reason=<name>` line per circuit lifetime, and in-scope
  active calls emit one per-`NIiter` summary line (`mode`, `status`, `err`,
  `iters`, `solves`, `skipped`, `gmres_steps`, `fb_sing`, `fb_nonfin`, `kcl`,
  `kcl_rejects`, `kcl_nonfinite`, `eval_fail`, `max_dv`, `node`, `max_di`,
  `reltol`, `vntol`), where `kcl=on|off` reports whether `klu_refine_kcl` is
  active.

### Patch size by file (v1 through v6)

| File | v1 | v2 | v3 | v4 | v5 | v6 (current) | v6 rationale |
| -- | -: | -: | -: | -: | -: | -: | -- |
| `src/include/ngspice/cktdefs.h` | `+33 −0` | `+30 −0` | `+34 −0` | `+38 −0` | `+43 −0` | `+107 −0` | `CKTkluRefineInLoad`, `CKTkluRefineAddEntry`, `KLU_REFINE_{ADD,SUB,BRANCH,QUAD}` macros; drop `FB_INV` |
| `src/include/ngspice/optdefs.h` | `+1 −0` | `+2 −0` | `+3 −0` | `+3 −0` | `+3 −0` | `+3 −0` | `OPT_KLU_REFINE`, `OPT_KLU_REFINE_KCL`, `OPT_KLU_REFINE_DEBUG` |
| `src/include/ngspice/tskdefs.h` | `+1 −0` | `+2 −0` | `+3 −0` | `+3 −0` | `+3 −0` | `+3 −0` | `TSKkluRefine*` fields |
| `src/maths/ni/niconv.c` | — | `+8 −4` | `+8 −4` | `+8 −4` | `+8 −4` | `+8 −4` | Gate `NIkluRefineConvTest` on `CKTkluRefineActive && CKTkluRefineKcl` |
| `src/maths/ni/niiter.c` | `+8 −0` | `+8 −0` | `+179 −4` | `+84 −6` | `+89 −6` | `+81 −6` | Same-mode redo on `fb_sing`/`fb_nonfin` (`fb_inv` branch removed) |
| `src/maths/ni/niklurefine.c` | `+1,201 −0` | `+1,267 −0` | `+1,382 −0` | `+1,790 −0` | `+1,988 −0` | `+1,899 −0` | `USE_OMP` fail-closed, `CKTkluRefineAddEntry`, always-defer quads, drop detector/`fb_inv`, add `kcl=on\|off` debug field |
| `src/spicelib/analysis/cktdest.c` | `+3 −0` | `+3 −0` | `+3 −0` | `+3 −0` | `+3 −0` | `+3 −0` | Free workspace on circuit destruction |
| `src/spicelib/analysis/cktdojob.c` | `+1 −0` | `+2 −0` | `+3 −0` | `+3 −0` | `+3 −0` | `+3 −0` | Copy `TSKkluRefine*` |
| `src/spicelib/analysis/cktload.c` | `+77 −0` | `+61 −1` | `+45 −1` | `+45 −1` | `+45 −1` | `+45 −1` | Stock load order; defer `rshunt`; end-of-load snapshot & stamp |
| `src/spicelib/analysis/cktntask.c` | `+2 −0` | `+4 −0` | `+6 −0` | `+6 −0` | `+6 −0` | `+6 −0` | Init/copy `TSKkluRefine*` |
| `src/spicelib/analysis/cktop.c` | `+37 −5` | `+38 −13` | — | — | — | — | Removed in v3 |
| `src/spicelib/analysis/cktsetup.c` | `+3 −0` | `+3 −0` | `+3 −0` | `+3 −0` | `+6 −0` | `+6 −0` | Free workspace & run `CKTkluRefineCheckScope` on setup/re-setup |
| `src/spicelib/analysis/cktsopt.c` | `+18 −0` | `+19 −0` | `+33 −0` | `+33 −0` | `+33 −0` | `+33 −0` | Parse/validate `klu_refine`, `klu_refine_kcl`, `klu_refine_debug` |
| `src/spicelib/analysis/dctran.c` | `+20 −0` | — | — | — | — | — | Removed in v2 (DC-only) |
| `src/spicelib/analysis/dctrcurv.c` | `+35 −2` | `+33 −2` | — | — | — | — | Removed in v3 |
| `src/spicelib/devices/asrc/asrcload.c` | — | — | — | — | — | `+7 −7` | Compensate all `7` DC matrix writes (`KLU_REFINE_ADD`/`SUB`) |
| `src/spicelib/devices/bsim3/b3ld.c` | `+39 −9` | `+28 −8` | — | — | — | — | Removed in v3 |
| `src/spicelib/devices/bsim3v32/b3v32ld.c` | `+39 −9` | `+28 −8` | — | — | — | — | Removed in v3 |
| `src/spicelib/devices/bsim4/b4ld.c` | `+132 −19` | `+89 −19` | — | — | — | — | Removed in v3 |
| `src/spicelib/devices/bsim4v5/b4v5ld.c` | `+134 −18` | `+88 −18` | `+74 −18` | `+103 −18` | `+103 −18` | `+184 −114` | Defer `gdpr`/`gspr` & `rbodyMod` (`KLU_REFINE_BRANCH`); compensate all `103` other non-OMP writes |
| `src/spicelib/devices/bsim4v6/b4v6ld.c` | `+134 −18` | `+88 −18` | `+16 −0` | `+36 −0` | `+36 −0` | `+134 −108` | Defer `gdpr`/`gspr` (`KLU_REFINE_BRANCH`); compensate all `103` other non-OMP writes |
| `src/spicelib/devices/bsim4v7/b4v7ld.c` | `+134 −18` | `+88 −18` | — | — | — | — | Removed in v3 |
| `src/spicelib/devices/cap/capload.c` | — | — | — | — | — | `+4 −4` | Compensate all `4` matrix writes |
| `src/spicelib/devices/cccs/cccsload.c` | — | — | — | — | — | `+4 −2` | Compensate all `2` matrix writes |
| `src/spicelib/devices/ccvs/ccvsload.c` | — | — | — | — | — | `+7 −5` | Compensate all `5` matrix writes |
| `src/spicelib/devices/dio/dioload.c` | `+21 −0` | `+17 −0` | `+9 −0` | `+20 −0` | `+20 −0` | `+47 −32` | Defer `gspr` (`KLU_REFINE_BRANCH`); compensate all `32` other writes (`gd`, `gsprsw`, `gdsw`, self-heat) |
| `src/spicelib/devices/ind/indload.c` | — | — | — | — | — | `+7 −7` | Compensate all `7` matrix writes (`IND` + `MUT`) |
| `src/spicelib/devices/res/resload.c` | — | — | `+8 −0` | `+8 −0` | `+8 −0` | `+4 −4` | Unconditional `KLU_REFINE_BRANCH` in `RESload` (`RESacload` untouched) |
| `src/spicelib/devices/sw/swload.c` | — | — | `+8 −0` | `+8 −0` | — | — | Removed in v5 (off-list device) |
| `src/spicelib/devices/csw/cswload.c` | — | — | `+8 −0` | `+8 −0` | — | — | Removed in v5 (off-list device) |
| `src/spicelib/devices/vccs/vccsload.c` | — | — | `+11 −0` | `+11 −0` | `+11 −0` | `+7 −4` | Unconditional `KLU_REFINE_QUAD` in `VCCSload` |
| `src/spicelib/devices/vcvs/vcvsload.c` | — | — | — | — | — | `+8 −6` | Compensate all `6` matrix writes |
| `src/spicelib/devices/vsrc/vsrcload.c` | — | — | — | — | — | `+16 −16` | Compensate all `16` matrix writes |
| **Total** | **2,649 lines (21 files, `+2,073 −98`)** | **2,470 lines (21 files, `+1,906 −109`)** | **2,278 lines (19 files, `+1,836 −27`)** | **2,687 lines (19 files, `+2,213 −29`)** | **2,868 lines (17 files, `+2,408 −29`)** | **3,586 lines (24 files, `+2,626 −320`)** | **Compensate every in-scope DC matrix write; drop detector & `fb_inv`; add `USE_OMP` guard & `kcl=on\|off`** |

All measurements below ran on Linux x86_64 against an exact pre-patch `main`
binary (ngspice sources and patches on `origin/main` are unchanged from v3's
baseline), the built v5 binary, and the built v6 binary. Repo-only reproduction
commands live in
[`third_party/ngspice/klu_refine_study.py`](../../../third_party/ngspice/klu_refine_study.py)
(`bazel run //third_party/ngspice:klu_refine_study -- known|repo|cost`). Scripts
touching the private downstream 12-bit SAR ADC decks ran outside the repository
in ignored `scratch/`, and downstream circuits and nodes are described
generically below without netlists, deck text, device sizes, or private net
names.

______________________________________________________________________

## Unit, static-guard, PDK-card, PDK-lowering, and known-answer verification

`bazel test //third_party/ngspice/... //ledare/pdk:klu_refine_lowering_test`
passes all 9 test targets (`klu_refine_sources_test` in `0.2 s`,
`klu_refine_test` in `2.4 s`, `klu_refine_pdk_cards_test` in `5.0 s`,
`klu_refine_lowering_test` in `1.2 s`, `op_soundness_test` in `1.0 s`),
verifying:

- **Static raw-write source guard (`klu_refine_sources_test.py`):** parses the
  patched `@ngspice` sources for all 14 in-scope device types, `cktdefs.h`, and
  `niklurefine.c`, asserting that `klu_refine_is_allowed_dev` matches the 14
  audited devices, `CKTkluRefineCheckScope` fails closed under `#ifdef USE_OMP`,
  `cktdefs.h` routes `KLU_REFINE_ADD`/`SUB` through `CKTkluRefineAddEntry`, and
  the DC-reachable text of every in-scope device directory names no matrix
  pointer field, binding field, circuit matrix or sparse-matrix call outside the
  four macros (functions registered in another slot than `.DEVload` are left out
  by name). Its own test injects nine shapes of raw write, a helper function and
  a second file, and requires each to be reported.
- **Setup-time device-type scope check (`klu_refine_test.py`):**
  - Off-list devices (`Switch`, `CSwitch`, `Mos1`, `VDMOS`, `BJT`, XSPICE
    `gain`, and `RFSPICE` RF port `Vsource:port`): `apply` produces
    byte-identical binary `.raw` files to `off`, emits zero stderr without
    `klu_refine_debug`, and prints `klu_refine: scope=off reason=<name>` once
    across repeated `op` commands under `klu_refine_debug`.
  - Unused off-list `.model` cards (`.model swmod sw`, `.model qmod NPN`) do not
    disable scope.
  - A circuit instantiating all 14 examined device types together (`V`, `I`,
    `R`, `C`, `L`, `K`, `G`, `E`, `F`, `H`, `B`, `D`, `BSIM4v5`, `BSIM4v6`)
    stays in scope (`mode=op status=ok`).
- **Known-answer linear chains, meshes, and two-PMOS grid** (reproducible via
  `bazel run //third_party/ngspice:klu_refine_study -- known --kcl off|on`):
  - **Chains** (`3.3 V` through `500 GΩ`, exact `3.3 V`, `R = 1 mΩ` to `100 Ω`,
    1 or 5 segments): SPARSE errs by up to `−244.5 mV`, KLU `off` by up to
    `+2.640 mV`; v6 `apply` gives **`0.000 V`** error on all 7 cases in `3`
    GMRES steps under both `klu_refine_kcl=off` and `klu_refine_kcl=on`.
  - **Meshes** (`1 TΩ` to `3.3 V`, `4 TΩ` to `0`, exact common-mode `2.64 V`):
    KLU `off` errs by `−2.176 V` (`10×10`, `1 mΩ`), `−2.803 V` (`30×30`,
    `1 mΩ`), `−5.342 V` (`30×30`, `10 mΩ`), `+23.90 mV` (`30×30`, `1 Ω`), and
    `−2.599 V` (`30×30`, `1 mΩ`, `100×` spread); v6 `apply` achieves `0.0 V`,
    `−4.0 fV`, `−21.3 fV`, `−2.33 pV` (exact physical IR drop of `0.66 pA`
    across ~4.4 Ω), and `−17.3 fV`, all in `3` GMRES steps.
  - **Two off series BSIM4v5 PMOS grid** (`nrd in {0, 0.2}` × 5 wire resistors
    `1 mΩ..1 kΩ`, 14 cases, checked against stock forced-source bisection
    reference `3.299997966275984 V`): plain KLU (`main` and `off`) **aborts on
    12 of 14 cases**; v6 `apply` solves **14 of 14** by `direct` Newton with
    maximum endpoint deviation **`5.60e-14 V`** (`kcl=off` and `kcl=on`
    identical).
- **v1–v5 review decks, options-off byte parity, outside-`CKTload` safety, and
  list-only same-mode fallback redo paths:**
  - **v5 cancelling device-sum decks & `mixed_res` (now exact `−1.0 V` in v6):**
    the v5 review's `6.7%` deck (`B1 = 512 S`, `DX`, `G1 = −512 S`), its `33%`
    deck (`B1 = 2048 S`, `G1 = −2048 S`, `is = 26.48567501532922`),
    `selfshort_xfirst`, and `mixed_res.cir` (`ASRC + DIO + 1/1024 Ω RES`, where
    stock returns `−1.5 V`) all recover exact **`−1.0 V`** under v6 `apply` with
    both `kcl=off` and `kcl=on`, `fb_sing = fb_nonfin = 0`, `kcl_rejects = 0`.
  - Earlier switch decks (`switch.cir`, `csw.cir`, `switchdiode.cir`,
    `overflow.cir`, `mixed.cir`, `mixed_with_1ohm`): `SW` and `CSW` are off-list
    so `apply` switches off at setup time (`scope=off reason=Switch` /
    `CSwitch`) and matches `off` (`main`) byte-for-byte in binary `.raw`.
  - In-scope resistor equivalents: `overflow_res.cir` (`1/1024 Ω` `RES` at
    `1e306 V`, finite exact `1e306 V`, `kcl_rejects = 0`, `kcl_nonfinite = 0`),
    and `inplace_twosum` (`B1 = −1024 S`, `G1 = 1 + 2^-52`, `G2 = 1023`, where
    stock aborts singular and `apply` recovers exact `1.0 V`).
  - `dd-range.cir` (v4 review deck, `2^60, 1, 2^-120` — 180-bit span across
    handled VCCSs): explicitly documents double-double's 106-bit significand
    limit (`exact = 1.0 V`, `off = −1.504632769052528e-36 V`, `apply = 2.0 V`).
  - **Options-off byte parity with `main`:** `device-parity.cir` (DC sweep
    across `BSIM4v5 rbodyMod=1`, `BSIM4v6`, and `Diode`) gives byte-identical
    binary `.raw` files (SHA-256 `de5a3c07...`) and zero stderr across `main`,
    v6 default, and v6 `klu_refine=off klu_refine_kcl=on klu_refine_debug`.
    Three real extracted repository decks (`ota_low_offset sky130A` postlayout
    OP: `8` `.raw` files; `ota_low_offset sky130A` postlayout DC: `2` `.raw`
    files; `double_tail sky130A` postlayout `tran`: `2` `.raw` files) likewise
    produce **`12 / 12` byte-identical `.raw` files** between `main` and v6
    default.
  - **Device loads outside `CKTload` (`.dc` resistor sweep and `.sens`):**
    verifies `CKTkluRefineAddEntry` and `CKTkluRefineDeferQuad` decline cleanly
    when `in_load == 0` so `.dc R1 ...` and `.sens v(out)` run without error and
    match `off`.
  - `dd.cir` (`2^39, 1, 2^-80, 2^-79`), `exact.cir` (cancelling VCCS scales),
    `alias.cir` (`m`/`tc1`/`ac` resistor at `37 °C` + aliased `R`/`G`, exact
    `52/37 V` and `−0.6/37 A` to `3e-16 V`), `hole.cir` (`op_soundness.patch`
    entry-less node rejection preserved), `parity.cir` (default-off DC sweep
    parity), `cancel.cir` (`−1 nA`), `order-active.cir` (`1.0 V` in both
    orders), and `newwrong.cir`/`wrong-answer.cir`/`newsingular.cir` (`1.0 V`).
  - **List-only same-mode iter-1 `MODEINITJCT` fallback redo (`fb_sing = 1`):**
    built purely from listed devices (`BSIM4v5 ic=1,3,0`, `V`, `I`, `R`, `G`).
    When fallback fires on iter 1, v6 repeats `MODEINITJCT` on stock with
    unchanged `CKTrhsOld`, `CKTmode`, `iterno`, and `ipass`, matching `off` to
    `< 1e-12 V` (17 digits) with `rusage totiter == off_totiter + 1` and debug
    `iters == off_totiter`, `solves == 0`.
  - **List-only continuation-call iter-1 fallback redo:** 2-point `dc` sweep
    with a `1e-12 V` step (`V`, `R`, `B`, `G`) so point 2 starts inside
    tolerance of its answer; repeating iter 1 with unchanged `iterno`/`ipass`
    forces point 2 to execute 2 stock iterations (`iters == 2`,
    `rusage totiter == off_totiter + 2`) rather than accepting after 1.
  - **List-only stock-compatibility singular fallback (`fb_sing = 1`):**
    inconsistent `0 * x = 1e-15 A` (`I`, `R`, `G`, alone and with `V`/`R`/`D`),
    matching `off` finitely within tolerance after one no-replay fallback.
  - **List-only iter-3 non-finite solve fallback (`fb_nonfin = 1`):**
    `ASRC min(sqrt(v(a)+1)-1, 0.5)` + cancelling `±2^53` `VCCS` (no switch);
    iterations 1–2 solve with positive slope, iteration 3 clamps `dI/dv = 0` so
    1x1 `KLU_refactor` writes `+Inf`, triggering `fb_nonfin = 1` (`solves = 2`)
    and finishing finitely matching `off` under both `kcl=off` and `kcl=on`.
  - `diode.cir`, `rail.cir`, hermetic BSIM4v5 non-root trap (`+31.14 V -> 0.0 V`
    under `kcl=on`), `kcl=off`/`kcl=on` echoed on the debug line, and
    `nonfinite_kcl.cir` (`kcl_nonfinite > 0`).
- **Pure device-only ohmic branch tests (zero external wire resistors):**
  - `dioload.c` (`dio` `rs = 1 mΩ` symmetric reverse-biased pair): `off` shifts
    by `+1.320 mV` (`1.651320 V`); `apply` recovers exact `1.650000000000000 V`.
  - `b4v6ld.c` (`bsim4v6` `gdpr`/`gspr` two off PMOS): `off` aborts; `apply`
    matches stock forced-source reference (`3.299997964 V`).
  - `b4v5ld.c` (`bsim4v5` `rbodyMod = 1` floating bulk): `off` aborts; `apply`
    matches stock forced-source reference (`0.206034 V`).
- **Pinned PDK model-card and live lowering coverage:**
  - `//third_party/ngspice:klu_refine_pdk_cards_test`: scans all `572` `.model`
    cards in `gf180mcuD` (`0` uncovered: `388` BSIM4v5, `12` BSIM4v6, `58`
    diodes) and all `6,222` `.model` cards in `sky130A` (`6,039` covered BSIM4v5
    with `rbodyMod = 1`, `22` covered diodes; fails if any card outside the
    exact 15 non-Ledare-drawable `sky130A` RF/HV/SONOS/special SRAM files uses
    an uncovered model version or resistance mode).
  - `//ledare/pdk:klu_refine_lowering_test`: reads the compiled `ledare.Pdk`
    descriptors for `gf180mcuD` and `sky130A`, asserts every declared drawable
    cell (`10` `gf180mcuD` cells including `cap_mim_2f0_m4m5_noshield`, `8`
    `sky130A` cells) is instantiated against Ledare's `models_root`, runs
    ngspice under `.options klu klu_refine=apply klu_refine_debug`, and fails if
    ngspice's lowering ever produces an off-list device (`scope=off`) or
    triggers a fallback.
- **DC-only isolation, state lifecycle, quiet default, and error handling:**
  verifies `op`/`ac`/`tran ... uic`/`tran`, `dc` sweeps, `.nodeset`, `.ic`,
  `rshunt`, `gshunt`, inductor branch equations, runtime toggling + `reset` +
  `source` of a second circuit, the error message for an unknown value of
  `klu_refine` or `klu_refine_kcl` (the run continues with the previous value),
  quiet stderr without `klu_refine_debug`, and SPARSE pass-through.

______________________________________________________________________

## Measurements (v6 vs v5 corpora, v6 corpus cost, and v6 M4 cost)

### Corpus verification: v6 vs v5 across all 2,154 downstream and 6,521 repository requests

Because v6 compensates every matrix write in every in-scope DC loader
(eliminating binary64 rounding inside nonlinear device sums rather than
reproducing v5's binary64 `Ax`), v6 is **not** expected to be byte-identical to
v5 on every raw file. We ran **every request** in both corpora (`2,154`
downstream `.binpb` requests with per-request `.spiceinit`, `7,078` `.raw`
files, `6,075` single-point plots; and all `6,521` unique merged-plan repository
post-layout and sign-off requests materialized from `gate_artifacts` on current
`main`, `53,870` `.raw` files, `45,529` single-point plots) under **both**
`klu_refine_kcl=off` and `klu_refine_kcl=on`, comparing v6 against v5 with
`klu_refine_debug` enabled and measuring failures, `scope_off`, fallbacks,
single-point voltage and current difference distributions, and per-analysis
tolerance exceedances:

| Corpus | `klu_refine_kcl` | Failures (`v5` / `v6`) | v6 `scope_off` / `fb_sing` / `fb_nonfin` / `kcl_nonfinite` / `eval_fail` | v6 `NIiter` calls / iters / GMRES / `kcl_rejects` | Byte-identical `.raw` (`v6 == v5`) | Single-point plots `> tol` | Multi-point plots `> tol` (analysis kinds) |
| -- | -- | -: | -: | -- | -: | -: | -- |
| **Downstream** (`2,154` reqs) | `off` | `0` / **`0`** | **`0 / 0 / 0 / 0 / 0`** | `7,270` / `93,504` / `215,696` / `0` | `2,296 / 7,078` | **`0 / 6,075`** | `53` (`53` reqs; 100% `tran`: 29 preamp, 24 sampler) |
| **Downstream** (`2,154` reqs) | `on` | `0` / **`0`** | **`0 / 0 / 0 / 0 / 0`** | `7,366` / `97,974` / `223,200` / `3,810` | `2,268 / 7,078` | **`0 / 6,075`** | `46` (`46` reqs; 100% `tran`: 25 preamp, 21 sampler) |
| **Repository** (`6,521` reqs) | `off` | `0` / **`0`** | **`0 / 0 / 0 / 0 / 0`** | `924,979` / `12,737,282` / `13,661,753` / `0` | `36,789 / 53,870` | **`0 / 45,529`** | `38` (`32` reqs; `ac` on `ota*`/`resistor_preamp` `sky130A` at `reltol=1e-3`, plus `tran`) |
| **Repository** (`6,521` reqs) | `on` | `0` / **`0`** | **`0 / 0 / 0 / 0 / 0`** | `925,933` / `13,023,592` / `13,899,640` / `273,135` | `36,752 / 53,870` | **`0 / 45,529`** | `37` (`31` reqs; **100% `tran`, `0` AC, `0` DC**) |

Single-point (OP / OP-capture) max absolute voltage and current difference
distributions between v6 and v5 across all `6,075` downstream and `45,529`
repository single-point plots:

| Corpus (`kcl`) | Quantity | `p50` | `p90` | `p99` | `p99.9` | `max` (`max / tol`) | Distribution buckets (`=0` / `<=1e-15` / `<=1e-12` / `<=1e-9` / `<=1e-6` / `>1e-6`) |
| -- | -- | -: | -: | -: | -: | -- | -- |
| **Downstream** (`off`) | `abs(ΔV)` | `0` | `0.44 fV` | `0.79 µV` | `132.3 µV` | `2.38 mV` (`0.944×`) | `4,498` / `1,152` / `176` / `133` / `59` / `57` |
| **Downstream** (`off`) | `abs(ΔI)` | `3.16e-30 A` | `2.97e-25 A` | `8.32 aA` | `5.48 fA` | `60.3 fA` (`1.52e-6×`) | `2,235` / `3,823` / `17` / `0` / `0` / `0` |
| **Downstream** (`on`) | `abs(ΔV)` | `0` | `0.22 fV` | `0.67 µV` | `22.54 µV` | `2.38 mV` (`0.944×`) | `4,484` / `1,171` / `176` / `135` / `55` / `54` |
| **Downstream** (`on`) | `abs(ΔI)` | `3.16e-30 A` | `2.07e-25 A` | `5.92 aA` | `2.87 fA` | `16.7 fA` (`1.62e-6×`) | `2,195` / `3,870` / `10` / `0` / `0` / `0` |
| **Repository** (`off`) | `abs(ΔV)` | `0` | `0.22 fV` | `28.7 pV` | `19.8 nV` | `510.5 µV` (`0.567×`) | `40,202` / `2,661` / `1,306` / `1,269` / `83` / `8` |
| **Repository** (`off`) | `abs(ΔI)` | `0` | `1.21e-21 A` | `31.6 fA` | `5.05 pA` | `1.94 nA` (`0.0033×`) | `33,536` / `10,829` / `977` / `186` / `1` / `0` |
| **Repository** (`on`) | `abs(ΔV)` | `0` | `0.22 fV` | `26.7 pV` | `3.01 nV` | `23.9 µV` (`0.087×`) | `40,225` / `2,645` / `1,323` / `1,272` / `60` / `4` |
| **Repository** (`on`) | `abs(ΔI)` | `0` | `1.26e-21 A` | `29.0 fA` | `4.93 pA` | `1.80 nA` (`0.0031×`) | `33,516` / `10,852` / `997` / `163` / `1` / `0` |

Key findings from the v6 vs v5 corpus comparison:

- **Zero failures, zero scope exclusions, zero fallbacks, zero single-point
  tolerance exceedances:** across all `8,675` unique requests (`60,948` `.raw`
  files per `kcl` mode, `51,604` single-point plots per `kcl` mode, `1,865,548`
  active `NIiter` calls, `25,952,352` Newton iterations), v6 had `0` failures,
  `0` `scope_off`, `0` `fb_sing`, `0` `fb_nonfin`, `0` `kcl_nonfinite`, `0`
  `eval_fail`, `0` raw-set or structural mismatches, and **`0 / 51,604`
  single-point plots exceeding per-analysis tolerance** under either `kcl`
  setting.
- **Last-bit nonlinear Jacobian differences are well below solver tolerance;
  `kcl=on` removes all non-transient multi-point diffs:** at `kcl=off`,
  `reltol = 1e-3` allowed a handful of `sky130A` `ota*` AC operating points to
  stop `~0.5 mV` apart (`0.567×` tol), shifting AC response on 4 requests.
  Enabling `klu_refine_kcl=on` brings the maximum repository single-point
  voltage difference down from `510.5 µV` to **`23.93 µV`** (`0.087×` tol) and
  eliminates **100%** of non-transient multi-point exceedances (`0` AC, `0` DC;
  all remaining `46` downstream and `31` repository multi-point exceedances are
  sub-ps/few-ps `tran` edge timing or `t=0+` current differences).
- **Previous carry-over note (v5 vs v4):** v5 previously proved `100%` raw-file
  byte identity with v4 (`121,896 / 121,896` `.raw` files, `0` scope exclusions,
  `0` fallbacks). Because v6 stays strictly inside per-analysis tolerance on all
  `51,604` single-point plots (and `<= 2.38 mV` on all downstream OP captures,
  keeping `0` `> 10 V` excursions at `kcl=on`), **M1, M2, M3, M5, and M6 below
  carry forward cleanly to v6**. Both single-threaded M4 benchmarks and full
  quiet corpus-level cost across both corpora were rerun directly on v6 below.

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

### M4: Cost (v6 single-threaded elapsed medians and v6 quiet corpus totals)

Because v6 routes every matrix write across all 12 non-empty in-scope DC loaders
through `KLU_REFINE_ADD` / `KLU_REFINE_SUB` (`CKTkluRefineAddEntry`) or
`KLU_REFINE_BRANCH` / `KLU_REFINE_QUAD`, we reran both the exact 8
single-threaded quiet benchmarks **and** full quiet corpus-level cost across all
`2,154` downstream and all `6,521` merged-plan repository requests on v6 vs
pre-patch `main` (`time.monotonic()` elapsed wall time including process
startup, model parsing, and I/O; separate temporary directory per contender and
repetition; exit status `0`, zero aborts, zero `klu_refine:` stderr, and
complete expected `.raw` output sets validated on every run).

#### Single-threaded quiet medians (3–5 interleaved repetitions)

Solver counters come from a separate `klu_refine_debug` pass outside the timed
loop (`scope_off = 0`, `fb_sing = 0`, `fb_nonfin = 0`, `kcl_nonfinite = 0`,
`eval_fail = 0` on all 8 benchmarks):

| Benchmark | Reps | `main` | `v6 off` (vs `main`) | `v6 kcl=off` (vs `main`) | `v6 kcl=on` (vs `main`) | Debug totals (`kcl=off` / `kcl=on`: solves, GMRES, KCL rejects) |
| -- | -: | -: | -: | -: | -: | -- |
| `ota_low_offset` (`sky130A`, OP) | 5 | 5.280 s | 5.140 s (0.974×) | 8.943 s (1.694×) | **5.081 s (0.962×)** | `4,262 / 15,630 / 0` vs `1,990 / 5,218 / 18` (`kcl=on` avoided slow `truegmin`) |
| `ota_low_offset` (`sky130A`, 401-pt DC) | 3 | 4.514 s | 4.384 s (0.971×) | 8.698 s (1.927×) | 8.779 s (1.945×) | `6,098 / 10,424 / 0` vs `6,099 / 10,426 / 1` |
| `ota_low_offset` (`gf180mcuD`, 401-pt DC) | 3 | 0.457 s | 0.489 s (1.070×) | 1.105 s (2.415×) | 1.140 s (2.493×) | `12,130 / 22,991 / 0` vs `12,206 / 23,110 / 76` |
| `resistor_preamp` (`sky130A`, mm DC) | 3 | 4.576 s | 4.617 s (1.009×) | 6.004 s (1.312×) | 6.154 s (1.345×) | `5,559 / 7,442 / 0` vs `5,824 / 7,689 / 265` |
| `double_tail` (`sky130A`, long `tran`) | 5 | 5.172 s | 5.301 s (1.025×) | 5.277 s (1.020×) | 5.251 s (1.015×) | `38 / 76 / 0` vs `38 / 76 / 0` |
| `buck_stage` (`sky130A`, long `tran`) | 5 | 29.276 s | 26.969 s (0.921×) | 25.715 s (0.878×) | 28.557 s (0.975×) | `12 / 12 / 0` vs `12 / 12 / 0` |
| Downstream preamp (long `tran`) | 5 | 3.515 s | 3.347 s (0.952×) | 3.485 s (0.991×) | 3.529 s (1.004×) | `90 / 402 / 0` (`+32 V` trap) vs `374 / 1,396 / 124` (trap caught) |
| Downstream sampling switch (`tran`) | 5 | 0.035 s | 0.033 s (0.952×) | 0.033 s (0.940×) | 0.031 s (0.902×) | `18 / 20 / 0` vs `18 / 20 / 0` |

Notes on v6 single-threaded cost:

- These 8 medians ran while the shared host carried concurrent background load
  (1-minute load average `20–31`), producing wider wall-time jitter (`v6 off` vs
  `main` spans `0.921×–1.070×`); the interleaved corpus totals over `8,675`
  requests below average out that noise cleanly.
- On long DC sweeps, `ota_low_offset sky130A` 401-pt DC (`1.927× / 1.945×`) and
  `resistor_preamp sky130A` mm DC (`1.312× / 1.345×`) stay right beside v5
  (`2.003× / 2.033×` and `1.324× / 1.365×`); the small-circuit
  `ota_low_offset gf180mcuD` 401-pt DC (`0.46 s` baseline, `12,130` solves)
  reflects the extra per-write `CKTkluRefineAddEntry` calls (`2.415× / 2.493×`
  vs v5's `2.117× / 2.178×`). Transient-dominated decks (`double_tail`,
  `buck_stage`, downstream preamp and sampling switch) stay at `~1.0×` because
  transient time steps bypass refinement completely.

#### Full v6 quiet corpus-level cost (summed per-process elapsed wall time)

Measured by running `main`, `v6 (kcl=off)`, and `v6 (kcl=on)` **interleaved per
request** in separate temporary directories across `16` parallel workers,
genuinely quiet (`0` `klu_refine:` stderr lines across all runs; `0` v6 failures
and `0` missing expected `.raw` files):

- **Downstream corpus (`2,154` requests; `119` failed on `main`, `0` failed on
  v6 `kcl=off` and `0` on v6 `kcl=on`):**

| Downstream block group | Requests (`both_ok` / all) | `both_ok` `main` | `both_ok` `v6 kcl=off` (vs `main`) | `both_ok` `v6 kcl=on` (vs `main`) | All-req `main` -> `v6 kcl=off` / `v6 kcl=on` |
| -- | -: | -: | -: | -: | -- |
| Capacitor DAC (standalone AC) | `53 / 53` | 34.48 s | 35.09 s (1.018×) | 35.03 s (1.016×) | 34.48 s -> 35.09 s (1.018×) / 35.03 s (1.016×) |
| Gain-control | `107 / 118` | 4.35 s | 4.26 s (0.980×) | 4.42 s (1.015×) | 10.53 s -> 4.80 s (0.456×) / 4.97 s (0.472×) |
| Input switch | `1,460 / 1,460` | 79.73 s | 81.23 s (1.019×) | 82.09 s (1.030×) | 79.73 s -> 81.23 s (1.019×) / 82.09 s (1.030×) |
| Comparator preamp | `258 / 366` | 1,316.54 s | 1,316.53 s (1.000×) | 1,289.72 s (0.980×) | 1,597.45 s -> 1,816.61 s (1.137×) / 1,808.87 s (1.132×) |
| Sampling switch | `156 / 156` | 1,176.45 s | 1,196.04 s (1.017×) | 1,237.86 s (1.052×) | 1,176.45 s -> 1,196.04 s (1.017×) / 1,237.86 s (1.052×) |
| Converter-level layout probe | `1 / 1` | 10.69 s | 15.00 s (1.403×) | 22.34 s (2.089×) | 10.69 s -> 15.00 s (1.403×) / 22.34 s (2.089×) |
| **Downstream total** | **`2,035 / 2,154`** | **2,622.24 s** | **2,648.16 s (`1.010×`)** | **2,671.46 s (`1.019×`)** | **2,909.33 s -> 3,148.77 s (`1.082×`) / 3,191.17 s (`1.097×`)** |

(All-request preamp elapsed time rises `1.137× / 1.132×` because `108` preamp
decks that aborted early at OP on `main` now complete their full transient
waveforms under v6; on the `2,035` requests that ran to completion on both
`main` and v6, v6 is `1.010×` at `kcl=off` and `1.019×` at `kcl=on`.)

- **Repository corpus (`6,521` unique merged-plan requests across `30` block
  groups; `0` failures on `main`, `v6 kcl=off`, and `v6 kcl=on`):**

| Repository block group | Requests | `main` | `v6 kcl=off` (vs `main`) | `v6 kcl=on` (vs `main`) |
| -- | -: | -: | -: | -: |
| `buck_stage` | 130 | 987.32 s | 1,016.65 s (1.030×) | 1,144.39 s (1.159×) |
| `buffer` | 110 | 100.34 s | 107.21 s (1.068×) | 113.10 s (1.127×) |
| `cdac` | 24 | 19.34 s | 19.64 s (1.015×) | 19.54 s (1.010×) |
| `current_dac` | 494 | 1,801.69 s | 1,919.86 s (1.066×) | 1,904.09 s (1.057×) |
| `current_mirror` (6 variants) | 432 | 348.10 s | 355.12 s (1.020×) | 353.39 s (1.015×) |
| `double_tail` | 532 | 1,417.45 s | 1,444.93 s (1.019×) | 1,437.99 s (1.014×) |
| `double_tail_procedural` | 424 | 512.88 s | 528.01 s (1.030×) | 534.09 s (1.041×) |
| `folded_cascode` | 137 | 213.78 s | 304.38 s (1.424×) | 313.14 s (1.465×) |
| `inverter` | 110 | 105.85 s | 107.37 s (1.014×) | 106.37 s (1.005×) |
| `inverter_x3` | 110 | 104.98 s | 105.91 s (1.009×) | 107.56 s (1.025×) |
| `miller_ota` | 1,034 | 1,858.22 s | 2,037.91 s (1.097×) | 2,052.06 s (1.104×) |
| `mirror_bank` | 302 | 457.94 s | 507.68 s (1.109×) | 519.24 s (1.134×) |
| `ota` | 174 | 221.54 s | 370.32 s (1.672×) | 378.43 s (1.708×) |
| `ota_fast` | 174 | 289.97 s | 529.20 s (1.825×) | 549.30 s (1.894×) |
| `ota_low_offset` | 188 | 387.59 s | 756.85 s (1.953×) | 648.46 s (1.673×) |
| `power_switch` | 100 | 113.47 s | 114.80 s (1.012×) | 115.39 s (1.017×) |
| `preamp` | 246 | 143.77 s | 259.70 s (1.806×) | 265.25 s (1.845×) |
| `rc_lowpass` | 30 | 26.44 s | 26.40 s (0.998×) | 27.25 s (1.030×) |
| `resistor_preamp` | 294 | 979.87 s | 1,299.91 s (1.327×) | 1,323.64 s (1.351×) |
| `strongarm` | 392 | 922.45 s | 930.49 s (1.009×) | 935.02 s (1.014×) |
| `strongarm_four_tracks` | 680 | 905.34 s | 911.50 s (1.007×) | 909.72 s (1.005×) |
| `voltage_divider` (4 variants) | 404 | 348.76 s | 349.15 s (1.001×) | 346.20 s (0.993×) |
| **Repository total** | **6,521** | **12,267.09 s** | **14,002.98 s (`1.142×`)** | **14,103.62 s (`1.150×`)** |

Compensating every matrix write in all 12 non-empty in-scope DC loaders adds
only `+1.3%` over v5 on the `6,521`-request repository corpus
(`1.137× -> 1.150×` at `kcl=on`, with `kcl=on` only `+0.72%` over `kcl=off`),
and `+2.5%` on downstream `both_ok` (`0.994× -> 1.019×`). Transient-heavy blocks
remain near `1.01×–1.05×`, while DC-sweep-heavy blocks (`ota`, `ota_fast`,
`ota_low_offset`, `preamp`, `folded_cascode`, `resistor_preamp`) account for the
overhead.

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

### M7: End-to-end suite (switched-on v6 adoption and golden movements)

1. **Switched-on v6 adoption (`ledare/toolbox/ngspice/compile/deck.rs` emitting
   `.options klu klu_refine=apply klu_refine_kcl=on`):**
   - Command:
     `timeout -k 60 -s INT 3600 bazel test //... --keep_going --jobs=16`
   - **Before refreshing goldens:** **`6,204 / 6,216` tests passed** with **`0`
     block spec, limit, layout, DRC/LVS, or sign-off check failures** (`12`
     expected failures: `3` compiler/deck-text tests after updating
     `deck_tests.rs`, `2` manifest/rawfile SHA-256 tests, and `7` recorded
     baseline/sign-off fixture exact-value tests).
   - **After refreshing all moved goldens:** **`6,216 / 6,216` tests pass**
     (`100%`, including `//framework_tests/...`, `//third_party/ngspice/...`,
     `//ledare/pdk:klu_refine_lowering_test`, `decks_ngspice_test`'s new
     ngspice-report verification test, and all block specs and sign-off checks).
   - **After rebasing onto later `main`** (which added tests): `6,269 / 6,269`
     pass, with no golden recorded again.
   - **Exact summary of moved goldens (all x86_64; zero block limits or specs
     changed):**

| Suite / golden artifact | What changed | Measured movement |
| -- | -- | -- |
| Compiler & deck-text goldens (`deck_tests.rs`, `compile_protocol.rs`, `decks_test.py`, `16` `.cir` files, `7` `*_golden.txtpb` files, `compile_rust_test.py`) | Line 2 `.options klu` -> `.options klu klu_refine=apply klu_refine_kcl=on` (`+35` bytes), shifted `shared`/`seams` offsets (`+35`), updated `SessionRequest` SHA-256 digests | Purely structural (`+35` bytes in deck header) |
| `bench_geometry_test.py` (`_EXPECTED_MANIFEST_SHA256`) | Compiled session manifest SHA-256 | Structural only (`_EXPECTED_OPERATING_POINT_REQUESTS_SHA256` and `_EXPECTED_HOOKS_SPEC_SHA256` unchanged) |
| `ledare/toolbox/signoff/{diode_bias,high_voltage_wells,resistor_currents,voltages}:record_readings` (`6` DC `.readings.txtpb` files) + `voltages_pool_reports_golden.txtpb` | DC-state sign-off recordings (`simulated_cycling` and `activity_simulated` had `0` diff) | Max relative shift: `1.18e-13` (`diode_bias`), `5.85e-14` (`high_voltage_wells`), `1.96e-11` (`resistor_currents`), `1.42e-12` (`voltages`); `voltages` golden report max `3.17e-12 V` |
| `ledare/signoff` (`fixture_pools_test.py` `_DIODE_BOTH`, `9` `local_pool_diode_both_*` `.binpb.gz`, `local_pool_mirror_gf180mcuD.readings.txtpb`) | DC-state fixture recordings (all sizes and activity periods unchanged; `mirror_unbiased` had `0` diff) | Max relative shift: `1.42e-12` (`diode_bias`/`high_voltage_wells`/`hot_carriers`/`voltages`), `5.19e-13` (`electromigration` and resistor/poly checks), `3.17e-13` (`mirror`) |
| `framework_tests/private/python_baselines.txtpb` (`//blocks/ota:ota` on `gf180mcuD` and `sky130A`; `18` files) | OTA DC-state baseline hashes (`double_tail`, `voltage_divider`, and `cdac` did not move; all file sizes unchanged) | `gf180mcuD`: voltages `<= 41.8 nV` (`1.95e-8` rel), currents `<= 0.68 fA` (`2.26e-11` rel); `sky130A`: voltages `<= 1.56 µV` (`1.79e-6` rel), currents `<= 8.61 pA` (`4.17e-5` rel) |
| `ledare/spec/measurements/framework/captured_test.py` (`_RECORDED`, `14` x86_64 cases) | KLU OP/DC/Tran rawfile SHA-256 pins (`stress_*.show`, SPARSE `noise` plots, and `sky130A` driven `0_0.raw` stayed byte-identical) | Max shift `4.92e-10` (`sky130A` `samples 2_op.raw`) and `3.97e-11` (`gf180mcuD` `samples 2_1.raw`); `tran` `0_0.raw` near-zero steady currents `<= 3.77e-13` |

2. **Historical off-vs-on block-spec margin comparison (from v3 trial, where
   `114 / 114` block targets and `1,560 / 1,560` spec checks passed with `0`
   status changes and `1,394 / 1,560` identical prints; `0` changes to any
   `buck_stage` or `power_switch` spec):**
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

## Review of v1, v2, partial v3, v4, and v5

### Resolution of v1 review

| Review item (v1) | Resolution (v2 -> v3) |
| -- | -- |
| Plain-double residual + no acceptance check regressed `cancel.cir`. | Knuth `TwoSum` + `TwoProd` double-double residual with strict Pareto acceptance guard (`cancel.cir` exact `−1 nA`). |
| `measure` mode changed load order (`order-active.cir`); `SetExact` duplicated formulas. | Removed `measure`, `measure_solve`, `CKTkluRefineSetExact`, and transient-step refinement (`dctran.c`). |
| Harness bugs and transient/rail/DC-only gaps. | Rewritten DC-only patch and `klu_refine_study.py`; M5 and M7 validate full waveforms and block specs. |

### Resolution of v2 review

| Review item (v2) | Resolution in v3 |
| -- | -- |
| **Blocker 1 (`switch.cir`):** `CKTload` reordered `RES` after `SW`, making `apply` fail singular where stock factored. | Removed `RES` reordering; unified `RES`, `SW`, `CSW`, `VCCS`, `rshunt`, `CKTdiagGmin`, and device series `R` under one deferral path with exact double-double CSC accumulation + singular-factorization/1x1-zero-pivot stock retry (`switch.cir`, `csw.cir`, `newwrong.cir`, `newsingular.cir`, `wrong-answer.cir`, `retry.cir`, `nl_retry.cir` all regressed). |
| **Blocker 2 (`switchdiode.cir`):** un-deferred `SW` erased diode `gmin` in `A_dev` before snapshot, causing `apply` to move from exact `−1 V` to `−1.2308 V`. | Deferring `SW`/`CSW`/`VCCS` before snapshotting `A_dev` keeps diode `gmin` intact (`switchdiode.cir` returns exact `−1.0 V`). |
| **Blocker 3 (License lint):** `klu_refine.patch` lacked leading SPDX header, failing `bazel build --config=lint //tools/lint:licenses`; two added trailing spaces in patch. | Added complete upstream + Lumiary SPDX header (`BSD-3-Clause AND LicenseRef-BSIM4-Legacy`); zero trailing spaces in added patch lines; full `bazel build --config=lint //...` passes. |
| **Ungated KCL guard & `overflow.cir`:** KCL guard always on, tightening `diode.cir` at `reltol = 1e-3`, and rejecting on overflow. | Gated behind `.options klu_refine_kcl=off\|on` (default `off`); non-finite residual/tolerance falls back to stock `NIconvTest` (`kcl_nonfinite`); `overflow.cir`, `diode.cir`, and `nonfinite_kcl.cir` regressed. |
| **Over-broad device loaders & diagnostic hooks in `cktop.c`/`dctrcurv.c`:** 7 loaders including unreachable BSIM3/BSIM4.7/4.8; `max_dv` was last-solve only; early failures uncounted. | Trimmed to 3 reachable PDK loaders (`b4v5ld.c`, `b4v6ld.c`, `dioload.c`) enforced by `klu_refine_pdk_cards_test.py` + pure device-only tests; removed `cktop.c` and `dctrcurv.c` edits; single per-`NIiter` debug line with running maxima and `retries`/`kcl_nonfinite`/`eval_fail` counters. |
| **Numerical hygiene:** GCC ignores `#pragma STDC FP_CONTRACT`; unscaled `vec_norm2` could overflow/underflow. | Added `#pragma GCC optimize("fp-contract=off")` and `#error` on `__FAST_MATH__` / unsupported compilers (disassembly verified under Clang and GCC); overflow-safe scaled `vec_norm2` and `vec_dot_scaled`. |
| **Study harness & document errors:** default `repo` dropped mismatch, allowed empty discovery, used global `min(reltol)` and Python `==`, skipped missing vectors/axes/`no_operating_point`, reused `cost` temp dir, mislabeled elapsed time as CPU, misstated `8/14` PMOS aborts, misattributed `1.271 mV` to KCL guard, ran M6 on `.deck.sp` without `.spiceinit`, and indented an M7 bullet into a code block. | Fixed every issue in `klu_refine_study.py` (merged-plan discovery, mismatch on by default, strict raw-byte parity, per-rawfile tolerances, separate `cost` dirs with exit/output validation, honest elapsed-time labels), re-ran M1–M7 cleanly, isolated `kcl=off` vs `kcl=on`, and corrected all numbers and attributions above. |

### Resolution of partial v3 review

Two independent review runs on v3 were each cut short by their provider, so the
v3 review was **partial** (further findings may appear in the next review
round). Every finding raised by both runs was addressed in v4:

| Review item (partial v3) | Resolution in v4 |
| -- | -- |
| **Blocking 1 (`mixed.cir` — `A_dev` loses a stamp that `main` keeps):** behavioral `−1024 S` + kept-apart closed CSW `+1024 S` left `−1024` in `A_dev` when diode `gmin = 2^-44` arrived, rounding `gmin` away (`−1.5 V` vs `main`'s `−1.0 V`, zero retries, zero KCL rejects). | Replaced unconditional deferral with the online running-value invariant `\|Ax\| <= \|Ax + F\|` at every handled stamp and at end-of-load, adding cancelling handled stamps in place with exact Knuth `TwoSum` compensation into `comp`. Regressed `mixed.cir` (`−1.0 V`, `inplace > 0`, `0` fallbacks), `mixed_with_1ohm` (`1 Ω` coupled second weakly held node `b`, `−1.0 V` on both, `0` fallbacks), and `inplace_twosum` (`TwoSum` compensation recovers `1.0 V` where `main` aborts singular). Documented why a single-pass dual stock+deferred matrix cannot be built from unhandled loaders writing straight into `KLUmatrixAx`. |
| **Blocking 2 (non-transactional `CKTload` replay in `niiter.c`):** `KLUretrySnapshot` restored only `CKTstate0`, scalars, and two global XSPICE flags, leaving per-instance XSPICE state, allocated analog state slots, and cached device values mutated on replay. | Deleted `KLUretrySnapshot`, `ni_klu_stock_retry`, and `#include "ngspice/mif.h"` completely (`niiter.c` shrinks from `+179 −4` to `+84 −6`). Replaced with the single no-replay fallback rule: on `fb_inv`, `fb_sing`, or `fb_nonfin`, leave `CKTrhs = CKTrhsOld`, set `CKTnoncon = 1` and `NISHOULDREORDER`, and run the rest of that `NIiter` call on the unmodified stock path (`0` replays). |
| **Should-fix (`retry_snap.state0` leak on `CKTload` error; missing non-finite check after fallback; inconsistent `0*x = 1e-15` test framing):** | Removing `retry_snap` eliminates the leak completely; on fallback the subsequent stock iterations pass through stock `NIconvTest` (which rejects non-finite iterates per `op_soundness.patch`); relabeled the `0*x = 1e-15` test explicitly as a stock-compatibility policy test and added tests for all three fallback paths (`fb_inv` via `VCCS`+`VDMOS` and `CSW`+`MOS1`, `fb_sing` linear and nonlinear-diode, and `fb_nonfin` via 1x1 `klu_refactor` zero pivot). |
| **Other reviewer decks (`dd.cir`, `exact.cir`, `alias.cir`, `hole.cir`, `parity.cir`):** | Ran every deck on `main` and v4 and added all five to `klu_refine_test.py` (`dd.cir` and `exact.cir` recover `1.0 V`, `alias.cir` recovers `52/37 V` to `3e-16 V` vs `main`'s `9e-10 V` error, `hole.cir` preserves `op_soundness.patch` entry-less node rejection, and `parity.cir` verifies default-off parity). |

### Resolution of v4 review

A full independent review of v4 raised two blocking findings, three should-fix
items, and one performance/scope observation — every one is resolved in v5:

| Review item (v4) | Resolution in v5 |
| -- | -- |
| **Blocking 1 (false running-value proof):** end-of-load `\|Ax\| <= \|Ax + F\|` does not prove intermediate unchecked writes never saw a larger running value (counterexample: kept `F = -1024`, then unchecked writes `+1024`, `+2^-43`, `-512` lose `+2^-43` yet end at `Ax = +512`, `Ax + F = -512`). | Narrowed activation via setup-time 14-device allowlist (`CKTkluRefineCheckScope`, excluding `RFSPICE` `VSRCisPort` and removing `swload.c`/`cswload.c`), published the `dev.c` load-order + touched-entries table and PDK poly-resistor `ASRC` analysis, and replaced the false proof with three separate statements in v5 (superseded in v6 by compensating every in-scope DC matrix write directly — see [Exactness and limits](#exactness-and-limits)). |
| **Blocking 2 (iter-1 fallback advanced `CKTmode` / `iterno`):** v4's fallback fell through to `iterno > maxIter`, `MODEINITJCT -> MODEINITFLOAT`, and `SWAP`, causing `BSIM4v5 ic=1,3,0` iter-1 fallbacks to skip stock `MODEINITJCT` (`5.76e-9 V` drift, +2 iters) and allowing continuation-call iter-1 fallbacks to pass `iterno > 1` after one stock solve. | Added same-mode redo in `niiter.c`: decrement `iterno`, charge `STATnumIter++`, and `continue` before `iterno > maxIter`, mode transitions, and `SWAP`, keeping `CKTrhsOld`, `CKTmode`, `iterno`, and `ipass` unchanged. Regressed with list-only `BSIM4v5 ic=1,3,0` iter-1 `fb_inv`/`fb_sing` tests (exact 17-digit match to `off`, `totiter = off_totiter + 1`) and continuation-call iter-1 redo (`iters == 2`). Documented explicitly that device limiting state is not restored outside `MODEINITJCT`. |
| **Should-fix 1 (scope & PDK lowering contract):** `klu_refine_pdk_cards_test` only scanned `.model` text, not what ngspice actually lowers drawable PDK subcircuits into. | Added live contract test `//ledare/pdk:klu_refine_lowering_test`, which reads both compiled `ledare.Pdk` descriptors, instantiates every declared drawable cell (`10` `gf180mcuD` + `8` `sky130A`) against `models_root`, and fails if ngspice's lowering ever triggers `scope=off` or any fallback. |
| **Should-fix 2 (v4 reviewer decks & list-only fallback tests):** `dd-range.cir` (180-bit span beyond 106-bit double-double), `device-parity.cir` (default-off BSIM4v5/v6/Diode binary `.raw` parity), and fallback tests using off-list `SW`/`CSW`/`MOS1`/`VDMOS`. | Added `dd-range.cir` and `device-parity.cir` to `klu_refine_test.py`, updated earlier switch decks to assert scope-off binary `.raw` parity (`reason=Switch`/`CSwitch`), added in-scope `overflow_res.cir` and `mixed_res.cir`, and rebuilt every `fb_inv`, `fb_sing`, and `fb_nonfin` test purely from the 14 allowed devices. |
| **Should-fix 3 (corpus-level v4/v5 cost missing; noisy `buck_stage` M4):** v4 quoted v3's `1.096×` / `1.160×` corpus totals despite `+12–19%` single-threaded DC overhead, and `buck_stage` had a host-load spike. | Added `!touched_mark[k]` + same-sign `invariant_holds_fast` fast paths recovering DC-sweep speed (`ota_low_offset sky130A` DC `2.076× -> 2.003×`, `resistor_preamp` `1.454× -> 1.324×`), re-measured all 8 M4 benchmarks cleanly (`buck_stage` `1.010× / 1.013× / 1.016×`), and measured full interleaved quiet v5 corpus-level cost across all `2,154` downstream (`0.990× / 0.994×` `both_ok`, `1.063× / 1.066×` all) and `6,521` repository requests (`1.121×` at `kcl=off`, `1.137×` at `kcl=on`). |
| **SPDX attribution hygiene:** removing `swload.c`/`cswload.c` also removed `Gordon Jacobs` and `Jon Engelbert` from `klu_refine.patch`'s SPDX header. | Regenerated `klu_refine.patch` cleanly (17 files, zero trailing whitespace) and verified `bazel build --config=lint //tools/lint:licenses`. |

### Resolution of v5 review (answered in v6)

A full independent review of v5 approved merging with both options off (byte
parity verified on a mixed `op` + `dc` + `ac` + `tran` deck across `main`, v5
off, and v5 `klu_refine=off klu_refine_kcl=on klu_refine_debug`), and requested
changes before switching `klu_refine=apply klu_refine_kcl=on` on globally. After
an interim doc-only revision and recheck, v6 eliminates the root cause in code:

| Review item (v5 & v5 recheck) | Resolution in v6 |
| -- | -- |
| **In-scope decks where `apply` is worse than `main` through device-written-sum rounding (`6.7%`, `33%`, `selfshort_xfirst`, and `mixed_res`):** `ASRC`, self-shorted `Diode`, `RES`, `VCCS`, `Isource`; binary64 rounding inside unhandled loader writes stayed in `Ax` while stock's later rounding cancelled it. | **Fixed in code:** every non-OMP matrix write in all 12 non-empty in-scope DC device loaders routes through `KLU_REFINE_ADD`/`SUB` (`CKTkluRefineAddEntry`, Knuth `TwoSum` into `comp`) or `KLU_REFINE_BRANCH`/`QUAD`. All four decks (`6.7%`, `33%`, `selfshort_xfirst`, `mixed_res`) now recover exact **`−1.0 V`** under both `kcl=off` and `kcl=on`, regressed in `klu_refine_test.py` and guarded statically by `//third_party/ngspice:klu_refine_sources_test`. |
| **One-sign premise, `abs(Ax) <= abs(Ax + F)`, and `fb_inv`:** the v5 text stated an invalid one-sign premise for why unhandled writes could not round in `Ax` and retained the keep-apart-vs-in-place split. | **Deleted:** with every in-scope DC matrix write compensated in double-double, handled linear and device ohmic conductances are always deferred (`F` and `quads[]`); the running-value detector, in-place `Ax` path, and `fb_inv` are removed completely. |
| **Overstated guarantee / "never worse than `main`":** | [Exactness and limits](#exactness-and-limits) states cleanly what is exact (every in-scope DC matrix write up to ~106 bits) and what is not (pre-write binary64 expressions, RHS `b`, >106-bit spans, fallback limiting state, preconditioner corruption), and makes no "never worse than `main`" claim. |
| **Fallback redo is not transactional:** limiting runs twice from the abandoned iteration's `CKTstate0`. | Remains documented explicitly under [Exactness and limits](#exactness-and-limits) and [Remaining gaps](#remaining-gaps) (`fb_sing` and `fb_nonfin` keep same-mode redo without replay). |
| **Unknown option values do not abort; debug line did not show `klu_refine_kcl` (v5 recheck `R3`):** ngspice ignores unknown option names and only prints `Error: unknown klu_refine...` and carries on for unknown values, so a deck test could not verify `klu_refine_kcl=on` took effect. | `NIkluRefineEndIter` now prints **`kcl=on` or `kcl=off`** on every per-`NIiter` debug line (regressed in `klu_refine_test.py`), enabling a deck test in `decks_ngspice_test.py` to assert directly on ngspice's own report that both `klu_refine=apply` and `klu_refine_kcl=on` took effect. |
| **Stale text & corpus measurements:** | Updated README upgrade step 8 for all 12 loaders + `klu_refine_sources_test`, verified options-off byte parity on `device-parity.cir` + 3 real extracted decks (`12 / 12` `.raw` files), and re-measured v6 vs v5 across all `8,675` requests, forced-reference checks, M4, and quiet corpus cost vs `main`. |

### Resolution of v6 review

A full independent review of v6 and of its adoption found no circuit of the 14
device types on which `apply` did worse than `main` other than through the
limits stated under [Exactness and limits](#exactness-and-limits), and judged
the solver code fit to merge switched on. It required changes to the static
guard and to the text, made in this revision without a change to the patch's
code:

| Review item (v6) | Resolution |
| -- | -- |
| **The static guard missed 6 of 8 injected raw writes.** Its exclusion of files by the suffix `sload.c` also excluded `resload.c`, `vccsload.c`, `cccsload.c`, `ccvsload.c` and `vcvsload.c` from the whole-file scan; indexed stores, `++` and aliases through another variable passed. A broader scan of the real tree found no raw DC write, so nothing was live. | Guard rewritten: non-DC functions are found by name from each `*init.c`, not by file name, and the remaining text may name no matrix pointer field, binding field, circuit matrix or sparse-matrix call outside the four macros. All eight injections are reported at the injected line. The statements of what it guarantees say that it reads text. |
| **Right-hand-side limit reproduced:** a deck of `ASRC`, `VCCS` and current sources on which `main` is exact and `apply` is 11% off, with no fallback and no KCL reject. | Stated with its mechanism under limit 2 and pinned by `test_known_limit_rounding_in_the_right_hand_side`. |
| **Wrong or stale text:** the decision record's description of the KCL guard; `CKTdiagGmin` said to be in `quads[]` and `BSIM4v6` body resistances said to be pulled out; the two macro signatures; "0 FMA instructions in the binary"; commit ids that a squash removes; the deck test's "without a PDK"; a DC sweep's time measured before adoption; "each step refines by GMRES"; corpus results inside the decision entry; three test targets without a measured time. | Corrected here, in the README, the patch's comment block, the BUILD files, the deck test and the decision record. |

A further independent review of the adopted PR was stopped by its provider
before it finished and left four findings, all answered in this revision without
a change to the patch's code:

| Review item | Resolution |
| -- | -- |
| **The study harness mislabels its runs on a deck compiled since adoption:** such a deck already sets both options, and ngspice keeps an option's first assignment, so the timed `off` and `kcl=off` runs ran with the KCL check on. The reported corpus figures predate adoption and are not affected. | `klu_refine_study.py` now rewrites the deck's own settings for every variant, and its debug pass stops if ngspice reports another `kcl=` than was asked for. |
| **The static guard still had gaps:** a raw write under `#if defined(USE_OMP) \|\| defined(KLU)` was skipped as OpenMP-only; a write inside a macro call's value expression, and a DC loader calling a registered AC loader, escaped; the macros' own text was checked only by name. | Conditions are now evaluated for this build (KLU defined, `USE_OMP` not); only a macro call's pointer arguments are blanked, and each must be a plain pointer field; a call of a function left out is reported; the macros' text is pinned. Each case is in the guard's own test. |
| **The fallback's trigger was misdescribed:** it is KLU failing to factor the rounded matrix, not the exact operator being singular, and a two-node deck shows the rounded matrix singular where the exact one is not, so that `apply` falls back and returns stock's `0.625 V` for an exact `1 V`. | Stated as limit 6 under [Exactness and limits](#exactness-and-limits), corrected in the decision record, and pinned by a test. |
| **The acceptance rule and the KCL check were described too strongly.** | Limit 5, the GMRES bullet, the KCL check's limits and the patch's comments now say what the two measures bound and what the check tests. |

The v6 review found sound: the write coverage of all 13 `DEVload` bodies, the
compensated add and its reset on every abort and fallback path, the
`.nodeset`/`.ic` overrides, byte parity with `main` on every inactive path, the
KCL guard on real gf180mcuD and sky130A transistors at each tolerance that
Ledare uses, gmin and source stepping, and the adoption commit's goldens. It did
not cover the fallback redo on a multistable circuit, the absolute run time of
the longest DC-sweep action at about twice its former time, the two corpora, the
full suite, or macOS.

______________________________________________________________________

## What is not covered and recommendation

### Remaining gaps

| Gap | Risk / impact | Recommended handling |
| -- | -- | -- |
| **Explicit 14-device scope limit & `USE_OMP` fail-closed** (excludes `SW`, `CSW`, `MOS1`, `VDMOS`, `BJT`, JFET, BSIM3, BSIM4.7/4.8, SOI, VBIC, HiSIM, OSDI, XSPICE code models, `RFSPICE` `VSRCisPort`, and `USE_OMP` builds) | Any circuit instantiating an off-list device (or built with `USE_OMP`) runs the unmodified stock path (`scope=off`). | Intentional scope boundary; guarded for Ledare's pinned PDKs by `//third_party/ngspice:klu_refine_sources_test`, `//third_party/ngspice:klu_refine_pdk_cards_test`, and `//ledare/pdk:klu_refine_lowering_test`. Extending to another device requires auditing and converting its DC matrix writes first. |
| **SPARSE solver** (used by `Noise`, non-KLU decks, and PR #111's metered activity transients) | Floating-net chains err even more on SPARSE (`−244.5 mV` vs `+2.64 mV`). | Out of scope unless a SPARSE analysis hits floating-net failures. |
| **Complex solves (`ac`, `noise`)** | At `w > 0`, `j*w*C >> gmin` except at very low frequency (`w*C <= 1e-11` S). | Leave unpatched unless a low-frequency AC deck triggers cancellation. |
| **Long `dc` sweeps (`MODEDCTRANCURVE`)** | `ota_low_offset` 401-pt DC sweeps slow down `~2×` on v6 (`resistor_preamp` `~1.35×`), giving `1.142×` (`kcl=off`) and `1.150×` (`kcl=on`) summed elapsed time over the 6,521-request repository corpus while transient-heavy blocks stay near `1.01×–1.05×`. | Acceptable for adoption, or a follow-up can gate `MODEDCTRANCURVE` to stall-only refinement if DC-sweep runtime becomes a bottleneck. |
| **Non-compensated sources of rounding and solver limits** ([Exactness and limits](#exactness-and-limits)) | Binary64 arithmetic inside a device loader *before* the matrix write, binary64 accumulation into RHS `b` (`CKTrhs`), matrix entry sums spanning >~106 bits (`dd-range.cir`), unrestored `CKTstate0` limiting state on `fb_sing`/`fb_nonfin` redo outside `MODEINITJCT` (not tried on a multistable circuit), severe preconditioner `M` corruption, and KCL guard limits (bistable equilibria, sub-tolerance residuals, compact-model zero crossings, `1 pA` floor not stressed on high-current nets). | Documented explicitly; adoption rests on both the per-write compensation of all in-scope DC matrix entries and the measured results across all `8,675` downstream and repository requests. |
| **macOS arm64 measurement** | M1–M7 and v6 corpus/cost measurements ran on Linux x86_64 (the last-bit constructions in `klu_refine_test.py` are IEEE-deterministic, the one maths-library-dependent input is guarded by a skip, and `niklurefine.c` asks for contraction off by pragma, which is not verified where the compiler fuses by default). | Verify `//third_party/ngspice/...` and `//ledare/pdk:klu_refine_lowering_test` on macOS CI. |
| **Ngspice upgrade maintenance** | Carries a 3,586-line patch touching 24 files (`+2,626 −320`, mechanical macro wraps in 12 device loaders checked textually by `klu_refine_sources_test`, `niiter.c` at `+81 −6` with zero `CKTload` replay). The patched simulator is no longer the ngspice that a foundry's qualification of ngspice would cover. | Keep isolated behind `klu_refine.patch`. `klu_refine_sources_test` fails on a new upstream matrix write in an in-scope DC loader when the write names a pointer field in the text; the patch still has to be carried across each release. Adopted knowing this, to be revisited before a tapeout (the decision record). |

### Recommendation

**What holds for Ledare's decks, what does not, and what v6 does not attempt:**

- **Holds for Ledare's decks** (verified across `gf180mcuD` and `sky130A` by
  `klu_refine_sources_test`, `klu_refine_pdk_cards_test`,
  `klu_refine_lowering_test`, and `0` `scope_off` / `0` fallbacks across all
  `8,675` downstream and repository requests): every matrix write by every
  in-scope DC device loader enters the linear operator
  `(Ax + comp + F + CKTdiagGmin)` exact to double-double precision (~106 bits),
  handled linear conductances (`RES`, `VCCS`, `rshunt`, `CKTdiagGmin`, and
  `BSIM4v5`/`BSIM4v6`/`Diode` internal series/body resistances) are always
  deferred for branch-wise residual evaluation and `row_iohm` tracking, and
  GMRES publishes a candidate only when neither of its two tolerance-scaled
  residual measures of that operator gets worse. This eliminates the
  floating-net cancellation, milliohm-rail errors, and v5's device-written-sum
  rounding limit (`6.7%`, `33%`, `selfshort_xfirst`, and `mixed_res` all return
  exact `−1.0 V`).
- **Does not hold:** `apply` is still not claimed to be "never worse than
  `main`" on every circuit, because pre-write binary64 device expressions, RHS
  vector `b` accumulation, dynamic ranges above ~106 bits (`dd-range.cir`),
  unrestored limiting state on `fb_sing`/`fb_nonfin` redo outside `MODEINITJCT`,
  and severely corrupted preconditioners are not eliminated. The case for
  adoption rests on the measured results across all `8,675` requests and the
  full repository suite.
- **Not attempted:** arbitrary-device ngspice support outside the 14 examined
  devices (or under `USE_OMP`), arbitrary-precision accumulation beyond ~106
  bits, non-DC (`tran` time steps, `ac`, `noise`) or SPARSE solves, or
  transactional device-state rollback on `NIiter` fallback outside
  `MODEINITJCT`.

1. **The patch (v6; both `klu_refine=off` and `klu_refine_kcl=off` remain
   ngspice's own defaults):** zero impact on default ngspice invocations
   (options-off byte parity verified on `device-parity.cir` and `12 / 12` real
   extracted `.raw` files), resolves every v1–v5 review item including v5's
   device-sum rounding limit and `kcl=on|off` diagnostic visibility, and adds a
   textual source guard, `klu_refine_sources_test`.
2. **Adoption, in the same PR:** enables **both** `klu_refine=apply` and
   `klu_refine_kcl=on` together in `ledare/toolbox/ngspice/compile/deck.rs`,
   adds `decks_ngspice_test.py` simulator-report verification across PDK, ideal,
   SPARSE-toggle, and `mc_source` decks, refreshes all moved deck-text and x86
   exact-recording goldens (`6,269 / 6,269` tests passing after the rebase onto
   later `main`, `0` block spec or sign-off check failures), and records the
   decision in
   [netlists_and_simulation.md](../../internal/decisions/netlists_and_simulation.md#the-simulator).
   Pairing `klu_refine=apply` with `klu_refine_kcl=on` eliminates all `119`
   downstream aborts **and** all `4` silent `+32.265 V` traps (`0` `> 10 V`
   excursions across all `2,154` downstream requests), eliminates `t=0+` startup
   current glitches on `power_switch`/`inverter_x3`/`current_dac`, adds only
   `+0.72%` corpus time over `kcl=off` (`1.150×` vs `main` on the repository
   corpus, `1.019×` on downstream `both_ok`), and keeps all repository
   single-point plots within `23.9 µV` (`0.087×` tol) of v5 with `0`
   non-transient multi-point exceedances.
