<!--
SPDX-FileCopyrightText: Lumiary AB
SPDX-License-Identifier: Apache-2.0
-->

# Proposal: branch-wise residual refinement for KLU linear solves

Status: v5 opt-in prototype and measurement study on 2026-12-05, on `main` after
PR #91 (`6ad8c462ce37de03a34ff547e1f6125d512c6c9b`, merged, which removed
ngspice's transient operating-point fallback). The prototype lives in
[`third_party/ngspice/klu_refine.patch`](../../third_party/ngspice/klu_refine.patch)
and is **off by default** (`klu_refine=off`, `klu_refine_kcl=off`). Neither
compiled decks nor `ledare/sim` nor any block, bench, limit, or golden is
changed in this PR; the adoption decision follows this study.

A full independent review of v5 approved merging with both options off and found
one more limit of `klu_refine=apply`, which no single-pass check can remove and
which this document now states: the patch treats the binary64 sum of the stamps
that device loaders write as exact, so a rounding error inside that sum stays in
the factored operator at full weight, where stock's later rounding of the
handled stamps usually adds to it and occasionally cancels it. `apply` is
therefore **not** "never worse than `main`" result by result. See
[the device-sum limit](#limit-rounding-inside-device-written-sums) and the
[v5 review](#resolution-of-v5-review). The review changed this document, the
README and comments, and added one test; the patch's code is as reviewed.

v5 addresses every blocking and should-fix finding from the
[v4 review](#resolution-of-v4-review) cleanly, narrowing scope to examined
Ledare device types, replacing the over-broad running-value proof with three
separate statements, fixing iter-1 fallback mode/iteration advancement, and
measuring full v5 corpus-level cost:

- **Setup-time 14-device scope check (`CKTkluRefineCheckScope`):** activates
  refinement only when every instantiated device type in the circuit is on the
  examined 14-device Ledare allowlist (`ASRC`, `BSIM4v5`, `BSIM4v6`,
  `Capacitor`, `CCCS`, `CCVS`, `Diode`, `Inductor`, `mutual`, `Isource`,
  `Resistor`, `VCCS`, `VCVS`, and non-RF-port `Vsource`). Any circuit containing
  an off-list device (including `SW`, `CSW`, `MOS1`, `VDMOS`, `BJT`, XSPICE code
  models, or `RFSPICE` RF port voltage sources) runs the unmodified stock path
  bit-for-bit and logs `klu_refine: scope=off reason=<name>` once per circuit
  lifetime under `klu_refine_debug`. Removes switch loaders (`swload.c`,
  `cswload.c`) from the patch (`19 -> 17` files).
- **Three separate statements in place of v4's general proof:** separates (1)
  what is exact up to double-double (~106 bits, demonstrated with
  `dd-range.cir`), (2) what is proven under a stated one-sign premise on the
  14-device load order, and (3) what is detected rather than proven by
  `|Ax| <= |Ax + F|` (citing the v4 reviewer's 3-write counterexample).
- **Same-mode no-replay fallback redo (`niiter.c`):** when a fallback fires
  (`fb_inv`, `fb_sing`, `fb_nonfin`), repeats that iteration on the unmodified
  stock path with unchanged `CKTrhsOld`, `CKTmode`, `iterno`, and `ipass`
  (charging the abandoned load to `STATnumIter`), fixing `MODEINITJCT` fallback
  drift (`BSIM4v5 ic=...`) and continuation-call iter-1 premature convergence
  while stating explicitly that device limiting state is not restored outside
  `MODEINITJCT`.
- **Live PDK lowering contract (`//ledare/pdk:klu_refine_lowering_test`) and
  rebuilt list-only tests:** instantiates every drawable cell declared in both
  pinned PDK descriptors (`10` `gf180mcuD` cells, `8` `sky130A` cells) under
  ngspice and fails if ngspice's lowering ever produces an off-list device type.
- **Full v5 carry-over (`scope_off = 0`), single-threaded M4, and quiet
  corpus-level cost:** proves **100% byte-for-byte raw-file carry-over** from v4
  across all `2,154` downstream and all `6,521` merged-plan repository requests
  under both `klu_refine_kcl=off` and `klu_refine_kcl=on` (`121,896 / 121,896`
  `.raw` files, `0` scope-off exclusions, `0` fallbacks), recovers v4's DC-sweep
  overhead via `!touched_mark[k]` + same-sign `invariant_holds_fast` fast paths,
  and reports full quiet v5 corpus-level cost per block group (`1.121×` /
  `1.137×` vs `main` on the repository corpus; `0.990×` / `0.994×` on downstream
  `both_ok`, `1.063×` / `1.066×` across all `2,154` downstream requests).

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

The versions v1 to v5 named below are the successive commits of PR #108. The v1
prototype established that `119 / 2,154` extracted decks (`156` aborted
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
recommendation; those are statements of this document, corrected below without a
code change.

## What v5 builds

[`third_party/ngspice/klu_refine.patch`](../../third_party/ngspice/klu_refine.patch)
(**17 files, 2,868 lines, `+2,408 −29`**, leading SPDX header
`BSD-3-Clause AND LicenseRef-BSIM4-Legacy`, zero SuiteSparse/KLU files touched),
documented in
[`third_party/ngspice/README.md`](../../third_party/ngspice/README.md#patches)
and regressed by
[`third_party/ngspice/klu_refine_test.py`](../../third_party/ngspice/klu_refine_test.py),
[`third_party/ngspice/klu_refine_pdk_cards_test.py`](../../third_party/ngspice/klu_refine_pdk_cards_test.py),
and
[`ledare/pdk/klu_refine_lowering_test.py`](../../ledare/pdk/klu_refine_lowering_test.py),
implements six design pillars:

### Examined 14-device scope list, load order, and PDK poly-resistor lowering

Activation is decided once per `CKTload` in `CKTkluRefineBeginLoad`: active only
under `.options klu` when `klu_refine=apply`, `CKTmode & MODEDC` (excluding
`MODEINITSMSIG` and `MODETRANOP && MODEUIC`), the setup-time scope check
`CKTkluRefineCheckScope` passed, and no fallback has fired in the current
`NIiter` call. When `klu_refine=off` (the default), or on any transient time
step, `tran ... uic`, `MODEINITSMSIG` load, complex `ac`/`noise` solve, SPARSE
solve, or out-of-scope circuit, ngspice executes the unmodified stock path
bit-for-bit with zero diagnostic output (out-of-scope circuits print
`klu_refine: scope=off reason=<name>` once per circuit lifetime only when
`klu_refine_debug` is also enabled).

`CKTkluRefineCheckScope` runs at the end of `CKTsetup` (and lazily in
`CKTkluRefineBeginLoad` if `CKTsetup` did not run under the current option
state). It walks `ckt->CKThead[0..DEVmaxnum-1]`, skips device types with no
instantiated models (`mod->GENinstances == NULL`, so unused `.model` cards do
not disable scope), and matches `DEVices[i]` by singleton pointer equality
against `get_*_info()` for the **14 examined device types** below, plus an
explicit check under `#ifdef RFSPICE` (enabled in `ngspice.BUILD.bazel`) that
rejects any `Vsource` instance with `VSRCisPort || VSRCportNum > 0`
(`reason=Vsource:port`):

| `dev.c` index | Device (`DEVpublic.name`) | Matrix entries stamped in `MODEDC` | Handled / deferred in v5 | Interaction with kept-apart `F` |
| -: | -- | -- | -- | -- |
| `1` | `ASRC` (`B` source, and lowered PDK poly `R`) | Arbitrary Jacobian entries `(pos/neg, ctrl)` | No (written to `Ax`) | Loads first: **`F == 0` everywhere** when `ASRC` runs |
| `11` | `BSIM4v5` (`gf180mcuD` & `sky130A` FETs) | Nonlinear `(d', g, s', b')` first; then `gdpr`/`gspr` (`rdsMod == 0`) & `rbodyMod` (`0` or `1`) | Yes (internal ohmic branches after instance nonlinear terms) | Shared external entries are node diagonals `(d, d)`, `(s, s)`, `(b, b)` with **`F > 0`**; `#drain`/`#source`/`#body` are instance-private |
| `12` | `BSIM4v6` (`gf180mcuD` `pfet_06v0`) | Nonlinear `(d', g, s', b)` first; then `gdpr`/`gspr` (`rdsMod == 0`) | Yes (internal ohmic branches after instance nonlinear terms) | Shared external entries are node diagonals `(d, d)`, `(s, s)` with **`F > 0`**; `#drain`/`#source` are instance-private |
| `17` | `Capacitor` (`C`) | **None** in `MODEDC` (updates `CAPqcap` only) | N/A | Touches zero matrix entries in DC |
| `18` | `CCCS` (`F`) | Branch-column entries `(pos, contBr)`, `(neg, contBr)` only | No | Disjoint from all node-to-node entries (`F == 0`) |
| `19` | `CCVS` (`H`) | Branch-row / branch-column entries only | No | Disjoint from all node-to-node entries (`F == 0`) |
| `22` | `Diode` (`D`) | Nonlinear `gd` first; then `gspr` (`!selfheat`); then, when `rsw != 0`, the sidewall series conductance `gsprsw` and the sidewall junction `gdsw` | Yes for `gspr` (after instance `gd`); **no** for `gsprsw` and `gdsw`, which the same instance writes after its kept-apart `gspr` (`gsprsw` into `(pos, pos)`, `gdsw` into `(neg, neg)` and the sidewall node) | Shared external entry is node diagonal `(pos, pos)` with **`F > 0`**; `#posPrime` is instance-private. `rsw != 0` is not reachable in the pinned PDKs (rejected by `klu_refine_pdk_cards_test`) |
| `29` | `Inductor` (`L`) | Branch-row / branch-column `±1` entries only in `MODEDC` | No | Disjoint from all node-to-node entries (`F == 0`) |
| `30` | `mutual` (`K`) | **None** (`DEVload == NULL`) | N/A | Touches zero matrix entries |
| `31` | `Isource` (`I`) | **None** (writes `CKTrhs` only) | N/A | Touches zero matrix entries |
| `42` | `Resistor` (`R`) | 4-terminal node-to-node quad `(pos, neg)` | **Yes** | Runs after all non-branch-only unchecked devices |
| `48` | `VCCS` (`G`) | 4-terminal node-to-node quad `(pos, neg, cpos, cneg)` | **Yes** | Runs after all non-branch-only unchecked devices |
| `49` | `VCVS` (`E`) | Branch-row / branch-column entries only | No | Disjoint from all node-to-node entries (`F == 0`) |
| `50` | `Vsource` (`V`, excluding `VSRCisPort`) | Branch-row / branch-column `±1` entries only | No (`VSRCisPort` excluded at setup) | Disjoint from all node-to-node entries (`F == 0`); RF ports (`±g0` node-to-node) are rejected at setup |
| — | `rshunt` & `CKTdiagGmin` (`cktload.c`) | Node diagonals after device loop | **Yes** | Runs last; added in double-double |

`F > 0` in the `BSIM4v5`, `BSIM4v6` and `Diode` rows assumes positive values
that nothing enforces. A BSIM4 series or body conductance turns negative only
through a negative instance multiplier `m`. A diode's is
`(1 / rs) * area * m / factor`, so a negative `rs`, `area` or `m`, or a
temperature factor made negative by `trs1`/`trs2`, turns it negative. The pinned
PDK cards have positive values; `m` and `area` come from the netlist. A negative
stamp is still handled exactly and still passes through the keep check and the
detector.

**Why `ASRC` is on the allowlist (PDK poly resistors):** Ledare's SPICE
netlister (`ledare/sim/compile/spice_writer.rs`) never emits `B` cards directly,
but ngspice's own netlist front end (`src/frontend/inpcom.c`) lowers any
resistor whose expression depends on node voltages `v(...)` into an `ASRC` (`B`
source). Both pinned PDKs define every drawable poly resistor with `abs(v(...))`
voltage coefficients:

- **`gf180mcuD`**: `ppolyf_u` (`min_width_nm = 800`, `min_length_nm = 1000`,
  `374 Ω/sq`, `160 Ω` `RES` heads; body `rb` uses `abs(v(11,21))`) and
  `ppolyf_u_1k` (`min_width_nm = 1000`, `min_length_nm = 1000`, `1,029 Ω/sq`,
  `170 Ω` `RES` heads).
- **`sky130A`**: `sky130_fd_pr__res_high_po_0p35` (`fixed_width_nm = 350`,
  `min_length_nm = 510`, `387 Ω/sq` / `1,112.41 Ω/µm` body + `590 Ω` `rcon`;
  both `rend` and `rhrpoly_0p35` use `abs(v(r0,r1))`).

These poly resistors appear in `1,762 / 6,521` (`27.0%`) of repository requests
(`miller_ota`, `resistor_preamp`, `rc_lowpass`, and `voltage_divider*`;
`0 / 2,154` downstream requests). Excluding `ASRC` would silently disable
`klu_refine` across all four blocks. Including `ASRC` is safe for two reasons:

1. **Load-order safety:** `ASRC` is index `1` in `dev.c` — before every handled
   device — so `F == 0` on every entry when `ASRC` stamps `Ax`, meaning `ASRC`
   can never see or interact with a prior kept-apart `F`.
2. **Conductance-scale accuracy vs `gmin`:** because `ASRC` stamps directly into
   `Ax` rather than `F`, an `ASRC` conductance `G` rounds a co-located
   `gmin = 1e-12` S in `Ax` only when `2^-53 * G` approaches `1e-12` S, i.e.
   `G >= 9,007` S (`R <= 111 µΩ`). On `sky130A`, the smallest drawable
   `res_high_po_0p35` (`0.35 µm × 0.51 µm`) has body resistance `~567 Ω`
   (`G <= 1.76 mS`, `2^-53 * G ≈ 2.0e-19` S, `~7` orders of magnitude below
   `gmin`). On `gf180mcuD`, a 1-square `ppolyf_u` body is `~350 Ω`
   (`G = 2.86 mS`, `2^-53 * G ≈ 3.2e-19` S, `~6.5` orders of magnitude below
   `gmin`; `gf180mcuD` sets no `max_width_nm` on poly resistors, so only a
   pathologically wide `> 3 × 10^6`-square parallel strip could ever reach
   `9,007` S, and its external terminals still sit behind `160–170 Ω` `RES`
   heads). Conversely, if a non-Ledare deck puts an artificial `1 mΩ` (`1,000`
   S) behavioral `B` resistor on a floating net, `ASRC` is not deferred so its
   branch is not refined.

### Three separate statements (replacing v4's general running-value claim)

For each CSC matrix entry `k` during an active `CKTload`, let `Ax[k]` be what
loaders (and any in-place handled stamps) have written into `KLUmatrixAx[k]` so
far, `F[k]` the normalized double-double sum (`acc_hi[k]`, `acc_lo[k]`) of
handled stamps kept apart so far, and `comp[k]` the lazily allocated normalized
double-double sum of Knuth `TwoSum` rounding errors from handled stamps added in
place to `Ax[k]`. Rather than claiming a general running-value proof across
arbitrary devices, v5 separates three statements cleanly:

1. **Exact (up to double-double precision, ~106 bits):** every handled stamp
   (`Resistor`, `VCCS`, `rshunt`, `CKTdiagGmin`, and `BSIM4v5`/`BSIM4v6`/`Diode`
   linear internal series/body conductances) enters the linear operator
   `(Ax + comp + F + CKTdiagGmin)` without binary64 loss — either kept apart in
   double-double `F` (and evaluated branch-wise in `quads[]`) or added in place
   to `Ax` with its exact Knuth `TwoSum` rounding error accumulated in `comp`.
   The linear operator is exact up to double-double's ~106-bit significand span
   (and fails cleanly beyond ~106 bits, as demonstrated by `dd-range.cir` across
   a 180-bit span `2^60, 1, 2^-120`). Independent RHS currents `b` and the
   stamps that unhandled loaders write into `Ax` (nonlinear device Jacobians and
   `ASRC`) still arrive rounded in binary64, and the patch treats that rounded
   `Ax` as exact: see
   [the device-sum limit](#limit-rounding-inside-device-written-sums).

2. **Proven under a stated premise on the 14-device list:** by the `dev.c`
   load-order table above, `ASRC` runs when `F == 0`, `Capacitor`/`mutual`/
   `Isource` write no matrix entries in `MODEDC`, `CCCS`/`CCVS`/`Inductor`/
   `VCVS`/non-port `Vsource` write only branch rows/columns disjoint from `F`,
   and `Resistor`/`VCCS`/`rshunt`/`CKTdiagGmin` run after every device that
   writes node-to-node entries. Therefore the **only** handled stamps that can
   be followed by later device stamps on the 14-device list are the internal
   series/body conductances of `BSIM4v5`, `BSIM4v6`, and `Diode`, whose shared
   external entries are node diagonals `(d, d)`, `(s, s)`, `(b, b)`,
   `(pos, pos)` (internal nodes `#drain`/`#source`/`#body`/`#posPrime` are
   instance-private, and each instance stamps its own nonlinear terms before its
   own series resistances, except a diode's unhandled `gsprsw`). **Premise:**
   the device stamps added to an entry after a kept-apart handled stamp all have
   one sign. The set `{Ax : |Ax| <= |Ax + F|}` is a half-line (`Ax >= -F/2` for
   `F > 0`, `Ax <= -F/2` for `F < 0`), a one-sign sequence moves `Ax`
   monotonically, and both ends of the sequence are checked against the same
   `F`: the start by the keep check or the check after an in-place add, the end
   by the check before the next handled stamp on the entry or by the end-of-load
   check. So `|Ax| <= |Ax + F|` holds at every intermediate write, and each
   later device stamp is added to a running value no larger in magnitude than on
   `main`.

   The premise is **not** guaranteed, even at a converged, physical operating
   point. A diode with both terminals on one node writes `+gd, +gd, −gd, −gd` to
   one diagonal. A BSIM4 instance with gate and source on one node and no source
   series resistance writes about `−Gm` into that diagonal before its positive
   source term. The diagonal stamp of a `rbodyMod = 0` body node,
   `gjbd + gjbs − gbbs − …`, turns negative when impact ionisation outweighs the
   junction leakage. For such mixed-sign sequences only the two endpoints are
   checked (statement 3). An excursion that goes undetected has to take the
   device-written running value across `−F/2` and back within one load; when
   that value is not negative at the time the stamp is kept, this takes device
   stamps of the opposite sign that total at least half of `F`, the total kept
   apart on that entry.

   A no-larger running magnitude bounds the rounding error of each write no
   worse than on `main`. It does not make the result no worse: see
   [the device-sum limit](#limit-rounding-inside-device-written-sums).

3. **Detected, not proven (for cases outside that premise):** at each handled
   stamp and at end-of-load (before `CKTdiagGmin`), `invariant_holds_fast`
   checks `|Ax| <= |Ax + F|` (using an exact `invariant_holds_dd` fallback when
   signs differ or near `1e300`, and short-circuiting in 1 comparison when
   `Ax == 0`, `F == 0`, or `Ax` and `F` share a sign well below overflow). A
   handled stamp is kept apart in `F` only while `|Ax| <= |Ax + F + val|` holds
   (preserving opposite-sign large-conductance wires such as a `1 mΩ` extracted
   wire between a diode-connected MOSFET's drain and gate intact in `quads[]`),
   and is otherwise added in place to `Ax` with `TwoSum` error into `comp`. Any
   check failure triggers the fallback below. Because a single load pass cannot
   observe individual unchecked writes, `|Ax| <= |Ax + F|` is a **detector**,
   not a proof that no intermediate unchecked write went through a larger
   running value: as the v4 review showed, a kept-apart `F = -1024` followed by
   unchecked writes `+1024`, `+2^-43`, `-512` loses `+2^-43` in `Ax` yet ends at
   `Ax = +512`, `Ax + F = -512` where `|Ax| <= |Ax + F|` still holds.

#### Limit: rounding inside device-written sums

The operator that the patch factors, and against which it measures residuals, is
`Ax + comp + F + CKTdiagGmin`, where `Ax` is the binary64 running sum that the
unhandled loaders wrote. The patch treats `Ax` as exact. A rounding error made
while the loaders add their own stamps therefore stays in the operator at full
weight, because nothing rounds after it. Stock carries the same error and then
adds the handled stamps with further rounding, which normally makes its entry
worse and occasionally cancels the device error exactly. So `apply` is **not**
"never worse than `main`" result by result. No single-pass check can see the
case, because stock's value is never formed, and the GMRES acceptance guard does
not help, because it compares residuals of the patch's own operator.

The v5 review's deck uses only listed devices, positive diode parameters and
default options:

```spice
B1 n 0 I=512*V(n)
DX n n dx off
R2 n 0 1099511627776
G1 n 0 n 0 -512
I1 n 0 9.094947017729282e-13
.model dx d(is=6.621418753832285)
```

`DX` has both terminals on `n`. Its stamps `+gd, +gd, −gd, −gd` with
`gd = 256 + 2^-44 S` cancel exactly, so `(n, n) = 2^-40 S` and `v(n) = −1 V`. In
binary64 the device-written sum goes `512 → 768 → 1024 → 768 → 512 − 2^-44`, an
error of `−2^-44 S`. Stock then adds `R2`: `512 − 2^-44 + 2^-40` is a tie that
rounds to `512 + 2^-40`, and `G1` leaves exactly `2^-40`, so `main` (KLU and
SPARSE) returns `−0.99999999999999989 V` (ngspice parses `I1` one ulp below
`2^-40`, so this is the exact answer of the deck as parsed). The patch adds `R2`
and `G1` exactly and factors `2^-40 − 2^-44`: `apply` returns
`−1.0666666666666667 V` with and without `klu_refine_kcl=on`, with `fb_* = 0`
and `kcl_rejects = 0`. In a variant with a kept-apart diode `rs` and a
negative-`m` diode, GMRES moves a correct plain KLU solution from `−1.0000 V` to
`−0.9412 V`.

**Size.** What is bounded is the matrix error of one write: at most `2^-53`
(`1.1e-16`) times the device-written running value on the entry at that write.
The entry's error is the sum of those over the loaders' writes. It is not
bounded by the entry's final value, because the running value can pass far above
it: a diode with both terminals on one node and `gd = 511 + 2^-44 S` leaves a
`2^-43 S` error on an entry whose device-written total is `1 S`. A single write
reaches `gmin = 1e-12 S` only when the running value approaches `1e4 S`; at
`1 S` it is `1e-16 S` and at `1 kS` `1e-13 S`.

The effect on a node voltage is the entry's error divided by the conductance
that holds the node, which on a floating net is about `gmin`, and that is not
bounded. The deck above is `6.7%` off. The same deck shape with `B1 = 2048 S`,
`G1 = −2048 S` and `gd = 1024 + 2^-42 S` leaves `main` at
`−0.99999999999999989 V` and puts `apply` at `−4/3 V`, `33%` off, again with no
fallback and no KCL reject. In this one-node shape the end-of-load check stops
the factored entry from falling below half the kept-apart conductance or
changing sign (a sign-flip variant is caught by `fb_inv`); it does not limit an
error of the other sign, and nothing comparable is shown for circuits with
several weakly held nodes.

`main`'s entry carries the same device-sum error and, on top of it, the rounding
of every handled stamp against the full running value. That second error is the
one this patch removes (`2^-53 × G` for a wire conductance `G`, about `1e-13 S`
for a `1 mΩ` wire); it is usually the larger of the two, and it can also cancel
the first, as in these decks.

For Ledare's decks this document has device-written conductances only for the
`ASRC` poly resistors (at most `2.86 mS`, a per-write error of `3e-19 S`). The
transistor and diode conductances on weakly held nodes, and the number of writes
per diagonal, were not measured in either corpus. By the scaling above, a
floating net whose diagonals carry on-state device conductances of `100 S` would
see per-write errors of `1e-14 S`, `1%` of `gmin`, on `main` and with `apply`
alike.

The first deck is pinned as a known limit by
`test_known_limit_rounding_inside_a_device_written_sum` in `klu_refine_test.py`.

### Single same-mode no-replay fallback rule

When the detector fails (`fb_inv`), KLU factorization reports `E_SINGULAR`
(`fb_sing`), or the solve yields a non-finite entry in `CKTrhs` (`fb_nonfin`,
including `KLU_refactor`'s silent 1x1 zero-pivot path):

1. `NIkluRefineFallback` clears refinement state, copies `CKTrhsOld` back into
   `CKTrhs` over all `KLUmatrixNrhs` entries, sets `CKTnoncon = 1` and
   `NISHOULDREORDER`, increments the matching fallback counter (`fb_inv`,
   `fb_sing`, or `fb_nonfin`), and sets `stock_for_iter = 1` so the rest of this
   `NIiter` call runs on the unmodified stock path (stock `CKTload`, stock
   factorization with `KLUloadDiagGmin = 1`, no GMRES refinement, no
   `klu_refine_kcl` check).
2. In `niiter.c`, **before** the `iterno > maxIter` limit check, `MODEINITJCT` /
   `MODEINITFIX` / `MODEINITPRED` mode transitions, and
   `SWAP(CKTrhs, CKTrhsOld)`, the fallback branch decrements `iterno`, charges
   the abandoned load to `ckt->CKTstat->STATnumIter++`, and `continue`s to the
   top of the loop. Thus `CKTrhsOld`, `CKTmode`, `iterno`, and `ipass` are all
   unchanged when stock repeats the iteration:
   - A fallback on iteration 1 in `MODEINITJCT` repeats `MODEINITJCT` on stock
     (rather than skipping `MODEINITJCT` and loading in `MODEINITFLOAT` as v4
     did, which shifted `BSIM4v5 ic=1,3,0` by `5.76e-9 V` and 2 extra iters).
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
  `__FAST_MATH__` or any compiler that cannot guarantee contraction-off.
  Disassembly (`objdump -d` on `niklurefine.pic.o`) verified **0 FMA
  instructions** in the built v5 `ngspice` binary. `dd_add` uses full Knuth
  `TwoSum` for both summation and renormalization; `eval_exact_dd` evaluates
  `r = b - (A_dev + comp) * x - diag(CKTdiagGmin) * x - sum_q g_q * (x_cpos - x_cneg)`
  using Knuth `TwoSum` and Dekker/C99-`fma` `TwoProd` per row (when
  `n_comp == 0`, `ax_dev_lo` is never allocated or read). Plain KLU solutions
  with `cur_z_stop <= 1.0 && cur_r_eff <= 1.0` skip GMRES immediately; otherwise
  left-preconditioned restarted GMRES (`M = 32`, up to 6 outer cycles,
  twice-is-enough MGS with overflow-safe scaled `vec_norm2`/`vec_dot_scaled`,
  current unknowns scaled by `vntol / abstol`, KLU's existing LU as
  preconditioner) writes a candidate back into `CKTrhs` **only** on strict
  Pareto improvement of `(r_eff, z_tol)` computed against `x_best`-fixed
  tolerances, or exact `r_max == 0`. This guarantees published updates never
  worsen the compensated residual or preconditioned norm **of the patch's own
  operator** and never publish non-finite values; it does **not** guarantee
  convergence or a forward-error bound if KLU's preconditioner `M` is severely
  corrupted by cancellation, nor does it detect roundoff already inside `A_dev`
  or `b` (so it can move a solution away from the circuit's when `A_dev` carries
  a rounding error, see
  [the device-sum limit](#limit-rounding-inside-device-written-sums)) or
  residuals below `64 * DBL_EPSILON * M_i`.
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
    `row_iohm[i]` sums kept-apart handled linear branch currents (`RES`, `VCCS`,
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
  - **Limits:** does not catch genuine alternate DC equilibria on bistable nets,
    imbalances below `abstol + reltol * row_iohm[i] + 64 * eps * M_i` (e.g.
    `~14.2 nA` on a `1 µΩ`, `1 V` rail), compact-model spurious zero crossings,
    or out-of-scope / non-KLU / non-DC solves.
- **Minimal per-`NIiter` diagnostics (`klu_refine_debug`, off by default):**
  `cktop.c` and `dctrcurv.c` remain **completely untouched**. Under
  `klu_refine_debug`, out-of-scope circuits log one
  `klu_refine: scope=off reason=<name>` line per circuit lifetime, and in-scope
  active calls emit one per-`NIiter` summary line (`mode`, `status`, `err`,
  `iters`, `solves`, `skipped`, `gmres_steps`, `inplace`, `fb_inv`, `fb_sing`,
  `fb_nonfin`, `kcl_rejects`, `kcl_nonfinite`, `eval_fail`, `max_dv`, `node`,
  `max_di`, `reltol`, `vntol`).

### Patch size by file (v1 vs v2 vs v3 vs v4 vs v5)

| File | v1 | v2 | v3 | v4 | v5 (current) | v5 rationale |
| -- | -: | -: | -: | -: | -: | -- |
| `src/include/ngspice/cktdefs.h` | `+33 −0` | `+30 −0` | `+34 −0` | `+38 −0` | `+43 −0` | Add `CKTkluRefineScope*` fields & `CKTkluRefineCheckScope` decl |
| `src/include/ngspice/optdefs.h` | `+1 −0` | `+2 −0` | `+3 −0` | `+3 −0` | `+3 −0` | `OPT_KLU_REFINE`, `OPT_KLU_REFINE_KCL`, `OPT_KLU_REFINE_DEBUG` |
| `src/include/ngspice/tskdefs.h` | `+1 −0` | `+2 −0` | `+3 −0` | `+3 −0` | `+3 −0` | `TSKkluRefine*` fields |
| `src/maths/ni/niconv.c` | — | `+8 −4` | `+8 −4` | `+8 −4` | `+8 −4` | Gate `NIkluRefineConvTest` on `CKTkluRefineActive && CKTkluRefineKcl` |
| `src/maths/ni/niiter.c` | `+8 −0` | `+8 −0` | `+179 −4` | `+84 −6` | `+89 −6` | Same-mode redo on fallback (`iterno--`, `STATnumIter++`, `continue` before `iterno > maxIter`/mode transitions/`SWAP`) |
| `src/maths/ni/niklurefine.c` | `+1,201 −0` | `+1,267 −0` | `+1,382 −0` | `+1,790 −0` | `+1,988 −0` | Setup-time 14-device + `VSRCisPort` scope check, `!touched_mark` + `invariant_holds_fast` fast paths, TwoSum `comp`, GMRES, KCL guard |
| `src/spicelib/analysis/cktdest.c` | `+3 −0` | `+3 −0` | `+3 −0` | `+3 −0` | `+3 −0` | Free workspace on circuit destruction |
| `src/spicelib/analysis/cktdojob.c` | `+1 −0` | `+2 −0` | `+3 −0` | `+3 −0` | `+3 −0` | Copy `TSKkluRefine*` |
| `src/spicelib/analysis/cktload.c` | `+77 −0` | `+61 −1` | `+45 −1` | `+45 −1` | `+45 −1` | Stock load order; defer `rshunt`; end-of-load check & stamp |
| `src/spicelib/analysis/cktntask.c` | `+2 −0` | `+4 −0` | `+6 −0` | `+6 −0` | `+6 −0` | Init/copy `TSKkluRefine*` |
| `src/spicelib/analysis/cktop.c` | `+37 −5` | `+38 −13` | — | — | — | Removed in v3 |
| `src/spicelib/analysis/cktsetup.c` | `+3 −0` | `+3 −0` | `+3 −0` | `+3 −0` | `+6 −0` | Free workspace & run `CKTkluRefineCheckScope` on setup/re-setup |
| `src/spicelib/analysis/cktsopt.c` | `+18 −0` | `+19 −0` | `+33 −0` | `+33 −0` | `+33 −0` | Parse/validate `klu_refine`, `klu_refine_kcl`, `klu_refine_debug` |
| `src/spicelib/analysis/dctran.c` | `+20 −0` | — | — | — | — | Removed in v2 (DC-only) |
| `src/spicelib/analysis/dctrcurv.c` | `+35 −2` | `+33 −2` | — | — | — | Removed in v3 |
| `src/spicelib/devices/bsim3/b3ld.c` | `+39 −9` | `+28 −8` | — | — | — | Removed in v3 |
| `src/spicelib/devices/bsim3v32/b3v32ld.c` | `+39 −9` | `+28 −8` | — | — | — | Removed in v3 |
| `src/spicelib/devices/bsim4/b4ld.c` | `+132 −19` | `+89 −19` | — | — | — | Removed in v3 |
| `src/spicelib/devices/bsim4v5/b4v5ld.c` | `+134 −18` | `+88 −18` | `+74 −18` | `+103 −18` | `+103 −18` | Defer `gdpr`/`gspr` & `rbodyMod` after this instance's nonlinear stamps |
| `src/spicelib/devices/bsim4v6/b4v6ld.c` | `+134 −18` | `+88 −18` | `+16 −0` | `+36 −0` | `+36 −0` | Defer `gdpr`/`gspr` after this instance's nonlinear stamps |
| `src/spicelib/devices/bsim4v7/b4v7ld.c` | `+134 −18` | `+88 −18` | — | — | — | Removed in v3 |
| `src/spicelib/devices/dio/dioload.c` | `+21 −0` | `+17 −0` | `+9 −0` | `+20 −0` | `+20 −0` | Defer `gspr` after this instance's `gd` stamps |
| `src/spicelib/devices/res/resload.c` | — | — | `+8 −0` | `+8 −0` | `+8 −0` | Unified linear deferral (stock order) |
| `src/spicelib/devices/sw/swload.c` | — | — | `+8 −0` | `+8 −0` | — | **Removed in v5** (off-list device) |
| `src/spicelib/devices/csw/cswload.c` | — | — | `+8 −0` | `+8 −0` | — | **Removed in v5** (off-list device) |
| `src/spicelib/devices/vccs/vccsload.c` | — | — | `+11 −0` | `+11 −0` | `+11 −0` | Unified quad deferral |
| **Total** | **2,649 lines (21 files, `+2,073 −98`)** | **2,470 lines (21 files, `+1,906 −109`)** | **2,278 lines (19 files, `+1,836 −27`)** | **2,687 lines (19 files, `+2,213 −29`)** | **2,868 lines (17 files, `+2,408 −29`)** | **14-device scope check, switch loaders removed, same-mode fallback redo** |

All measurements below ran on Linux x86_64 against an exact pre-patch `main`
binary (ngspice sources and patches on `origin/main` are unchanged from v3's
baseline), the built v4 binary, and the built v5 binary. Repo-only reproduction
commands live in
[`third_party/ngspice/klu_refine_study.py`](../../third_party/ngspice/klu_refine_study.py)
(`bazel run //third_party/ngspice:klu_refine_study -- known|repo|cost`). Scripts
touching the private downstream 12-bit SAR ADC decks ran outside the repository
in ignored `scratch/`, and downstream circuits and nodes are described
generically below without netlists, deck text, device sizes, or private net
names.

______________________________________________________________________

## Unit, PDK-card, PDK-lowering, and known-answer verification

`bazel test //third_party/ngspice/... //ledare/pdk:klu_refine_lowering_test`
passes all 8 test targets (`klu_refine_test` in `3.8 s`,
`klu_refine_pdk_cards_test` in `5.0 s`, `klu_refine_lowering_test` in `1.8 s`,
`op_soundness_test` in `0.6 s`), verifying:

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
    `+2.640 mV`; `apply` gives **`0.000 V`** error on all 7 cases in `3` GMRES
    steps under both `klu_refine_kcl=off` and `klu_refine_kcl=on`.
  - **Meshes** (`1 TΩ` to `3.3 V`, `4 TΩ` to `0`, exact common-mode `2.64 V`):
    KLU `off` errs by `−2.176 V` (`10×10`, `1 mΩ`), `−2.803 V` (`30×30`,
    `1 mΩ`), `−5.342 V` (`30×30`, `10 mΩ`), `+23.90 mV` (`30×30`, `1 Ω`), and
    `−2.599 V` (`30×30`, `1 mΩ`, `100×` spread); `apply` achieves `0.0 V`,
    `−4.0 fV`, `−21.3 fV`, `−2.33 pV` (exact physical IR drop of `0.66 pA`
    across ~4.4 Ω), and `−17.3 fV`, all in `3` GMRES steps.
  - **Two off series BSIM4v5 PMOS grid** (`nrd in {0, 0.2}` × 5 wire resistors
    `1 mΩ..1 kΩ`, 14 cases, checked against stock forced-source bisection
    reference `3.299997966275984 V`): plain KLU (`main` and `off`) **aborts on
    12 of 14 cases**; `apply` solves **14 of 14** by `direct` Newton with
    maximum endpoint deviation **`5.60e-14 V`** (`kcl=off` and `kcl=on`
    identical).
- **v1, v2, v3, and v4 review decks, scope-off switch parity, and list-only
  same-mode fallback redo paths:**
  - Earlier switch decks (`switch.cir`, `csw.cir`, `switchdiode.cir`,
    `overflow.cir`, `mixed.cir`, `mixed_with_1ohm`): `SW` and `CSW` are off-list
    in v5, so `apply` switches off at setup time (`scope=off reason=Switch` /
    `CSwitch`) and matches `off` (`main`) byte-for-byte in binary `.raw`.
  - In-scope resistor equivalents: `overflow_res.cir` (`1/1024 Ω` `RES` at
    `1e306 V`, finite exact `1e306 V`, `kcl_rejects = 0`, `kcl_nonfinite = 0`),
    `mixed_res.cir` (`ASRC + DIO + 1/1024 Ω RES`: `apply` equals `main` at
    `−1.5 V` with `inplace > 0`, `fb_* = 0`; the exact answer is `−1.0 V`, and
    both are wrong because the diode's `gmin` is rounded away inside the
    device-written sum before any handled stamp loads), and `inplace_twosum`
    (`B1 = −1024 S`, `G1 = 1 + 2^-52`, `G2 = 1023`, where stock aborts singular
    and `apply` retains `2^-52` via `TwoSum` into `comp` to recover exact
    `1.0 V` with `inplace > 0`, `fb_* = 0`).
  - `dd-range.cir` (v4 review deck, `2^60, 1, 2^-120` — 180-bit span across
    handled VCCSs): explicitly documents double-double's 106-bit significand
    limit (`exact = 1.0 V`, `off = −1.504632769052528e-36 V`, `apply = 2.0 V`,
    `fb_* = 0`).
  - `device-parity.cir` (v4 review deck, DC sweep across `BSIM4v5 rbodyMod=1`,
    `BSIM4v6`, and `Diode`): default and explicit
    `klu_refine=off klu_refine_kcl=on klu_refine_debug` produce byte-identical
    binary `.raw` files (SHA-256 `de5a3c07...`) and zero stderr.
  - `dd.cir` (`2^39, 1, 2^-80, 2^-79`), `exact.cir` (cancelling VCCS scales),
    `alias.cir` (`m`/`tc1`/`ac` resistor at `37 °C` + aliased `R`/`G`, exact
    `52/37 V` and `−0.6/37 A` to `3e-16 V`), `hole.cir` (`op_soundness.patch`
    entry-less node rejection preserved), `parity.cir` (default-off DC sweep
    parity), `cancel.cir` (`−1 nA`), `order-active.cir` (`1.0 V` in both
    orders), and `newwrong.cir`/`wrong-answer.cir`/`newsingular.cir` (`1.0 V`).
  - **List-only same-mode iter-1 `MODEINITJCT` fallback redo (`fb_inv = 1` and
    `fb_sing = 1`):** built purely from listed devices (`BSIM4v5 ic=1,3,0`, `V`,
    `I`, `R`, `G`). When fallback fires on iter 1, v5 repeats `MODEINITJCT` on
    stock with unchanged `CKTrhsOld`, `CKTmode`, `iterno`, and `ipass`, matching
    `off` to `< 1e-12 V` (17 digits) with `rusage totiter == off_totiter + 1`
    and debug `iters == off_totiter`, `solves == 0`.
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
    under `kcl=on`), and `nonfinite_kcl.cir` (`kcl_nonfinite > 0`).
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
- **Known limit, pinned
  (`test_known_limit_rounding_inside_a_device_written_sum`):** the v5 review's
  deck from [the device-sum limit](#limit-rounding-inside-device-written-sums):
  `off` returns `−1 V`, `apply` returns `−16/15 V` under both `klu_refine_kcl`
  settings with no fallback and no KCL reject. The test documents the limit; it
  fails if `apply` ever stops reproducing it, which would mean the statement
  above needs revisiting.

______________________________________________________________________

## Measurements (v5 carry-over, v5 corpus cost, and updated M4 cost)

### Carry-over proof: v5 vs v4 across all 2,154 downstream and 6,521 repository requests

To establish that v3/v4's full M1–M7 study carries over to v5 and that v5's
setup-time 14-device scope check switches off **zero** requests across both
corpora, we ran **every request** in both corpora (`2,154` downstream `.binpb`
requests with per-request `.spiceinit`, plus all `6,521` unique merged-plan
repository post-layout and sign-off requests materialized from `gate_artifacts`
on current `main` — `32` fewer than v3's `6,553` after PR #111 moved metered
activity transients onto SPARSE) under **both** `klu_refine_kcl=off` and
`klu_refine_kcl=on`, comparing v4 and v5 with `klu_refine_debug` enabled and
verifying SHA-256 byte equality of every produced `.raw` file (normalizing only
the ASCII header `Date:` timestamp line):

| Corpus | `klu_refine_kcl` | Requests identical to v4 | `.raw` files byte-identical to v4 | v5 `scope_off` | v5 `fb_inv` / `fb_sing` / `fb_nonfin` | v5 `inplace` stamps (requests) | `NIiter` calls / iters / `kcl_rejects` (v4 == v5) |
| -- | -- | -: | -: | -: | -: | -: | -- |
| **Downstream** | `off` | **2,154 / 2,154** | **7,078 / 7,078** | **0** | **0 / 0 / 0** | `4,362` (`36` reqs) | `7,294` / `93,192` / `0` |
| **Downstream** | `on` | **2,154 / 2,154** | **7,078 / 7,078** | **0** | **0 / 0 / 0** | `4,380` (`36` reqs) | `7,390` / `97,684` / `3,840` |
| **Repository** | `off` | **6,521 / 6,521** | **53,870 / 53,870** | **0** | **0 / 0 / 0** | `2,097,483` (`339` reqs) | `925,283` / `12,750,069` / `0` |
| **Repository** | `on` | **6,521 / 6,521** | **53,870 / 53,870** | **0** | **0 / 0 / 0** | `2,097,914` (`343` reqs) | `925,880` / `13,027,909` / `272,932` |

Key findings from the v5 carry-over check:

- **100% raw-file byte identity (`121,896 / 121,896` `.raw` files, `0`
  mismatches):** every single request in both corpora under both `kcl` settings
  produced the exact same `.raw` file set, exact same `NIiter` call counts,
  exact same Newton iteration counts, exact same GMRES step counts, exact same
  `inplace` counts, exact same KCL rejection counts, and byte-identical `.raw`
  payloads to v4 (and thus to v3).
- **Zero scope exclusions and zero fallbacks:** `scope_off = 0` across all
  `8,675` unique requests (`0` downstream and `0` repository decks switched off
  by the 14-device allowlist), and `fb_inv = fb_sing = fb_nonfin = 0` across all
  `1,865,847` active `NIiter` calls (`25,968,854` Newton iterations).
- **Why `invariant_holds_fast` preserves v4's `|Ax| <= |Ax + F|` semantics:**
  opposite-sign shared entries occur in real analog circuits for two physical
  reasons: (1) feedback and Miller compensation resistors (`RES`, loaded after
  `BSIM4`) connecting a MOSFET's drain and gate share `(d, g)` with the
  transistor's opposite-sign `+gm` (`99.6%` of the repository `inplace` count
  comes from `resistor_preamp/sky130A`), and where an extracted `1 mΩ` metal
  wire connects drain and gate of a diode-connected MOSFET (`1/R >> 2 * gm`),
  `|Ax| <= |Ax + F|` keeps the wire quad whole in `quads[]` for exact
  branch-wise cancellation; (2) at extreme intermediate Newton iterates,
  `BSIM4v5`'s private internal `#drain`/`#source` nodes can exhibit negative
  differential conductance (`-gIdtotd`, `-gdtotd`), which deferring after each
  instance's own nonlinear stamps handles in place with exact `TwoSum`
  compensation.

Because all `121,896` `.raw` files across both corpora and both `kcl` settings
are byte-identical to v4 (and v3) with `0` scope exclusions and `0` fallbacks,
**M1, M2, M3, M5, and M6 below stand unchanged for v5**. Both single-threaded M4
benchmarks and full quiet corpus-level cost across both corpora were rerun
directly on v5 below, and M7's default-off full test suite was re-verified on
the final rebased v5 head.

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

### M4: Cost (v5 single-threaded elapsed medians and v5 quiet corpus totals)

Because v5 adds the setup-time device-type scope check, same-mode fallback redo,
and `!touched_mark[k]` + same-sign `invariant_holds_fast` fast paths, we reran
both the exact 8 single-threaded quiet benchmarks **and** full quiet
corpus-level cost across all `2,154` downstream and all `6,521` merged-plan
repository requests on v5 vs pre-patch `main` (`time.monotonic()` elapsed wall
time including process startup, model parsing, and I/O; separate temporary
directory per contender and repetition; exit status `0`, zero aborts, zero
`klu_refine:` stderr, and complete expected `.raw` output sets validated on
every run).

#### Single-threaded quiet medians (3–5 interleaved repetitions)

Solver counters come from a separate `klu_refine_debug` pass outside the timed
loop (`scope_off = 0`, `fb_inv = 0`, `fb_sing = 0`, `fb_nonfin = 0`,
`kcl_nonfinite = 0`, `eval_fail = 0` on all 8 benchmarks):

| Benchmark | Reps | `main` | `v5 off` (vs `main`) | `v5 kcl=off` (vs `main`) | `v5 kcl=on` (vs `main`) | Debug totals (`kcl=off` / `kcl=on`: solves, GMRES, `inplace`, KCL rejects) |
| -- | -: | -: | -: | -: | -: | -- |
| `ota_low_offset` (`sky130A`, OP) | 5 | 4.554 s | 4.533 s (0.995×) | 7.628 s (1.675×) | **4.204 s (0.923×)** | `4,378 / 15,656 / 0 / 0` vs `1,906 / 5,014 / 0 / 32` (`kcl=on` avoided slow `truegmin`) |
| `ota_low_offset` (`sky130A`, 401-pt DC) | 3 | 3.883 s | 3.864 s (0.995×) | 7.778 s (2.003×) | 7.892 s (2.033×) | `6,098 / 10,424 / 0 / 0` vs `6,099 / 10,426 / 0 / 1` |
| `ota_low_offset` (`gf180mcuD`, 401-pt DC) | 3 | 0.413 s | 0.393 s (0.952×) | 0.873 s (2.117×) | 0.899 s (2.178×) | `12,130 / 22,993 / 0 / 0` vs `12,206 / 23,112 / 0 / 76` |
| `resistor_preamp` (`sky130A`, mm DC) | 3 | 3.948 s | 3.898 s (0.987×) | 5.225 s (1.324×) | 5.391 s (1.365×) | `5,559 / 7,446 / 3,338 / 0` vs `5,824 / 7,714 / 3,606 / 265` |
| `double_tail` (`sky130A`, long `tran`) | 5 | 4.438 s | 4.422 s (0.997×) | 4.492 s (1.012×) | 4.448 s (1.002×) | `38 / 76 / 0 / 0` vs `38 / 76 / 0 / 0` |
| `buck_stage` (`sky130A`, long `tran`) | 5 | 17.243 s | 17.420 s (1.010×) | 17.475 s (1.013×) | 17.519 s (1.016×) | `12 / 12 / 0 / 0` vs `12 / 12 / 0 / 0` |
| Downstream preamp (long `tran`) | 5 | 3.292 s | 3.256 s (0.989×) | 3.403 s (1.034×) | 3.426 s (1.041×) | `90 / 410 / 8 / 0` (`+32 V` trap) vs `374 / 1,404 / 16 / 124` (trap caught) |
| Downstream sampling switch (`tran`) | 5 | 0.023 s | 0.023 s (1.008×) | 0.024 s (1.051×) | 0.023 s (1.010×) | `18 / 20 / 0 / 0` vs `18 / 20 / 0 / 0` |

Notes on v5 vs v4 single-threaded cost:

- **`v5 off` vs `main`:** `0.952×–1.010×` across all 8 benchmarks (noise floor;
  including `buck_stage` cleanly at `1.010×` on an idle host, resolving v4's
  noisy host-load spike).
- **v5 fast-path recovery on long DC sweeps:** skipping `dd_add` and pre-checks
  on first-touched entries (`!touched_mark[k]`) and short-circuiting same-sign
  `invariant_holds_fast` cuts v4's overhead on every DC-sweep benchmark:
  `ota_low_offset sky130A` 401-pt DC drops `2.076× -> 2.003×` (`kcl=off`),
  `ota_low_offset gf180mcuD` 401-pt DC drops `2.199× -> 2.117×`, and
  `resistor_preamp sky130A` mm DC drops `1.454× -> 1.324×` (`1.388× -> 1.365×`
  at `kcl=on`). Transient-dominated decks remain at `1.002×–1.051×`.

#### Full v5 quiet corpus-level cost (summed per-process elapsed wall time)

Measured by running `main`, `v5 (kcl=off)`, and `v5 (kcl=on)` **interleaved per
request** in separate temporary directories across `16` parallel workers,
genuinely quiet (`0` `klu_refine:` stderr lines across all runs; `0` v5 failures
and `0` missing expected `.raw` files):

- **Downstream corpus (`2,154` requests; `119` failed on `main`, `0` failed on
  v5 `kcl=off` and `0` on v5 `kcl=on`):**

| Downstream block group | Requests (`both_ok` / all) | `both_ok` `main` | `both_ok` `v5 kcl=off` (vs `main`) | `both_ok` `v5 kcl=on` (vs `main`) | All-req `main` -> `v5 kcl=off` / `v5 kcl=on` |
| -- | -: | -: | -: | -: | -- |
| Capacitor DAC (standalone AC) | `53 / 53` | 33.51 s | 33.90 s (1.012×) | 33.77 s (1.008×) | 33.51 s -> 33.90 s (1.012×) / 33.77 s (1.008×) |
| Gain-control | `107 / 118` | 3.25 s | 3.16 s (0.971×) | 3.19 s (0.982×) | 8.29 s -> 3.54 s (0.427×) / 3.57 s (0.431×) |
| Input switch | `1,460 / 1,460` | 68.51 s | 68.33 s (0.997×) | 68.35 s (0.998×) | 68.51 s -> 68.33 s (0.997×) / 68.35 s (0.998×) |
| Comparator preamp | `258 / 366` | 1,153.00 s | 1,133.55 s (0.983×) | 1,147.93 s (0.996×) | 1,404.20 s -> 1,577.48 s (1.123×) / 1,589.36 s (1.132×) |
| Sampling switch | `156 / 156` | 1,073.50 s | 1,068.41 s (0.995×) | 1,061.92 s (0.989×) | 1,073.50 s -> 1,068.41 s (0.995×) / 1,061.92 s (0.989×) |
| Converter-level layout probe | `1 / 1` | 10.22 s | 10.94 s (1.071×) | 11.49 s (1.124×) | 10.22 s -> 10.94 s (1.071×) / 11.49 s (1.124×) |
| **Downstream total** | **`2,035 / 2,154`** | **2,341.98 s** | **2,318.29 s (`0.990×`)** | **2,326.65 s (`0.994×`)** | **2,598.22 s -> 2,762.60 s (`1.063×`) / 2,768.47 s (`1.066×`)** |

(All-request preamp elapsed time rises `1.123× / 1.132×` only because `108`
preamp decks that aborted early at OP on `main` now complete their full
transient waveforms under v5; on the `2,035` requests that ran to completion on
both `main` and v5, v5 is `0.990×` at `kcl=off` and `0.994×` at `kcl=on`.)

- **Repository corpus (`6,521` unique merged-plan requests across `30` block
  groups; `0` failures on `main`, `v5 kcl=off`, and `v5 kcl=on`):**

| Repository block group | Requests | `main` | `v5 kcl=off` (vs `main`) | `v5 kcl=on` (vs `main`) |
| -- | -: | -: | -: | -: |
| `buck_stage` | 130 | 943.71 s | 975.42 s (1.034×) | 1,097.58 s (1.163×) |
| `buffer` | 110 | 69.96 s | 70.17 s (1.003×) | 70.69 s (1.011×) |
| `cdac` | 24 | 19.46 s | 18.94 s (0.973×) | 19.22 s (0.988×) |
| `current_dac` | 494 | 1,796.74 s | 1,910.41 s (1.063×) | 1,885.83 s (1.050×) |
| `current_mirror` (6 variants) | 432 | 292.75 s | 284.62 s (0.972×) | 284.10 s (0.970×) |
| `double_tail` | 532 | 1,397.47 s | 1,403.29 s (1.004×) | 1,409.42 s (1.009×) |
| `double_tail_procedural` | 424 | 458.25 s | 450.04 s (0.982×) | 447.64 s (0.977×) |
| `folded_cascode` | 137 | 219.57 s | 296.88 s (1.352×) | 299.88 s (1.366×) |
| `inverter` | 110 | 68.53 s | 67.71 s (0.988×) | 67.34 s (0.983×) |
| `inverter_x3` | 110 | 67.98 s | 67.08 s (0.987×) | 67.27 s (0.990×) |
| `miller_ota` | 1,034 | 1,937.13 s | 2,077.84 s (1.073×) | 2,094.54 s (1.081×) |
| `mirror_bank` | 302 | 393.12 s | 434.90 s (1.106×) | 438.87 s (1.116×) |
| `ota` | 174 | 221.64 s | 372.39 s (1.680×) | 394.89 s (1.782×) |
| `ota_fast` | 174 | 292.87 s | 516.42 s (1.763×) | 534.50 s (1.825×) |
| `ota_low_offset` | 188 | 385.67 s | 671.56 s (1.741×) | 639.57 s (1.658×) |
| `power_switch` | 100 | 106.77 s | 106.57 s (0.998×) | 105.87 s (0.992×) |
| `preamp` | 246 | 149.65 s | 254.09 s (1.698×) | 259.11 s (1.731×) |
| `rc_lowpass` | 30 | 17.88 s | 17.34 s (0.970×) | 17.23 s (0.964×) |
| `resistor_preamp` | 294 | 969.18 s | 1,275.41 s (1.316×) | 1,307.57 s (1.349×) |
| `strongarm` | 392 | 983.40 s | 988.89 s (1.006×) | 987.92 s (1.005×) |
| `strongarm_four_tracks` | 680 | 937.91 s | 931.79 s (0.993×) | 946.02 s (1.009×) |
| `voltage_divider` (4 variants) | 404 | 257.61 s | 249.76 s (0.970×) | 249.89 s (0.970×) |
| **Repository total** | **6,521** | **11,987.25 s** | **13,441.54 s (`1.121×`)** | **13,624.95 s (`1.137×`)** |

Comparing against v3's repository corpus totals (`1.096×` at `kcl=off` and
`1.160×` at `kcl=on`, where v3 ran `kcl=off` and `kcl=on` in separate sweeps):
v5's interleaved quiet measurement shows **`1.121×` at `kcl=off`** and
**`1.137×` at `kcl=on`** (only **`+1.36%`** incremental cost for `kcl=on` over
`kcl=off`). Transient-heavy blocks stay near `1.00×` (`strongarm`,
`strongarm_four_tracks`, `double_tail*`, `power_switch`, `buffer`, `inverter*`,
`current_dac`, `miller_ota`; `buck_stage`'s `1.163×` in the 16-worker sweep is
contention noise on ~35–45 s transients with only 12 DC iterations, confirmed at
`1.013× / 1.016×` single-threaded above), while DC-sweep-heavy blocks (`ota`,
`ota_fast`, `ota_low_offset`, `preamp`, `folded_cascode`, `resistor_preamp`)
account for the overhead.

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
   v5 head:**
   - Command:
     `timeout -k 60 -s INT 3600 bazel test //... --keep_going --jobs=16`
   - Result: **`6,152 / 6,152` tests pass** (`100%`, including
     `//framework_tests/...`, `//third_party/ngspice/...`,
     `//ledare/pdk:klu_refine_lowering_test`, and all block targets).
2. **Temporary local trial on v3 (carried over to v5 by the 100% raw-byte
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
| **Blocking 1 (false running-value proof):** end-of-load `\|Ax\| <= \|Ax + F\|` does not prove intermediate unchecked writes never saw a larger running value (counterexample: kept `F = -1024`, then unchecked writes `+1024`, `+2^-43`, `-512` lose `+2^-43` yet end at `Ax = +512`, `Ax + F = -512`). | Narrowed activation via setup-time 14-device allowlist (`CKTkluRefineCheckScope`, excluding `RFSPICE` `VSRCisPort` and removing `swload.c`/`cswload.c`), published the exact `dev.c` load-order + touched-entries table and PDK poly-resistor `ASRC` accuracy analysis vs `gmin`, and replaced the false general proof with [three separate honest statements](#three-separate-statements-replacing-v4s-general-running-value-claim) (exact up to ~106 bits; proven under a stated premise, restated after the v5 review; `\|Ax\| <= \|Ax + F\|` as detector citing the counterexample). |
| **Blocking 2 (iter-1 fallback advanced `CKTmode` / `iterno`):** v4's fallback fell through to `iterno > maxIter`, `MODEINITJCT -> MODEINITFLOAT`, and `SWAP`, causing `BSIM4v5 ic=1,3,0` iter-1 fallbacks to skip stock `MODEINITJCT` (`5.76e-9 V` drift, +2 iters) and allowing continuation-call iter-1 fallbacks to pass `iterno > 1` after one stock solve. | Added same-mode redo in `niiter.c`: decrement `iterno`, charge `STATnumIter++`, and `continue` before `iterno > maxIter`, mode transitions, and `SWAP`, keeping `CKTrhsOld`, `CKTmode`, `iterno`, and `ipass` unchanged. Regressed with list-only `BSIM4v5 ic=1,3,0` iter-1 `fb_inv`/`fb_sing` tests (exact 17-digit match to `off`, `totiter = off_totiter + 1`) and continuation-call iter-1 redo (`iters == 2`). Documented explicitly that device limiting state is not restored outside `MODEINITJCT`. |
| **Should-fix 1 (scope & PDK lowering contract):** `klu_refine_pdk_cards_test` only scanned `.model` text, not what ngspice actually lowers drawable PDK subcircuits into. | Added live contract test `//ledare/pdk:klu_refine_lowering_test`, which reads both compiled `ledare.Pdk` descriptors, instantiates every declared drawable cell (`10` `gf180mcuD` + `8` `sky130A`) against `models_root`, and fails if ngspice's lowering ever triggers `scope=off` or any fallback. |
| **Should-fix 2 (v4 reviewer decks & list-only fallback tests):** `dd-range.cir` (180-bit span beyond 106-bit double-double), `device-parity.cir` (default-off BSIM4v5/v6/Diode binary `.raw` parity), and fallback tests using off-list `SW`/`CSW`/`MOS1`/`VDMOS`. | Added `dd-range.cir` and `device-parity.cir` to `klu_refine_test.py`, updated earlier switch decks to assert scope-off binary `.raw` parity (`reason=Switch`/`CSwitch`), added in-scope `overflow_res.cir` and `mixed_res.cir`, and rebuilt every `fb_inv`, `fb_sing`, and `fb_nonfin` test purely from the 14 allowed devices. |
| **Should-fix 3 (corpus-level v4/v5 cost missing; noisy `buck_stage` M4):** v4 quoted v3's `1.096×` / `1.160×` corpus totals despite `+12–19%` single-threaded DC overhead, and `buck_stage` had a host-load spike. | Added `!touched_mark[k]` + same-sign `invariant_holds_fast` fast paths recovering DC-sweep speed (`ota_low_offset sky130A` DC `2.076× -> 2.003×`, `resistor_preamp` `1.454× -> 1.324×`), re-measured all 8 M4 benchmarks cleanly (`buck_stage` `1.010× / 1.013× / 1.016×`), and measured full interleaved quiet v5 corpus-level cost across all `2,154` downstream (`0.990× / 0.994×` `both_ok`, `1.063× / 1.066×` all) and `6,521` repository requests (`1.121×` at `kcl=off`, `1.137×` at `kcl=on`). |
| **SPDX attribution hygiene:** removing `swload.c`/`cswload.c` also removed `Gordon Jacobs` and `Jon Engelbert` from `klu_refine.patch`'s SPDX header. | Regenerated `klu_refine.patch` cleanly (17 files, zero trailing whitespace) and verified `bazel build --config=lint //tools/lint:licenses`. |

### Resolution of v5 review

A full independent review of v5 gave two verdicts. Merging with both options off
is **approved**: the off path is unchanged by code reading, and a mixed `op` +
`dc` + `ac` + `tran` deck (BSIM4v5 with `rbodyMod`, BSIM4v6, diode `rs`,
controlled sources, `.nodeset`, `gshunt`) gives byte-identical raw files and
stdout on `main`, on v5 with the options off, and on v5 with
`klu_refine=off klu_refine_kcl=on klu_refine_debug`. Switching
`klu_refine=apply klu_refine_kcl=on` on for every compiled deck needs
**changes**: the statements below were wrong as written. They are corrected in
this revision; the patch's code is as reviewed.

| Review item (v5) | Resolution |
| -- | -- |
| **In-scope deck where `apply` is worse than `main` (reproduced):** `ASRC`, a diode with both terminals on one node, `RES`, `VCCS` and `Isource`; `main` returns `−1 V` (exact), `apply` returns `−16/15 V` with and without `klu_refine_kcl=on`, no fallback, no KCL reject. The device-written sum carries a `−2^-44 S` rounding error that stock's next addition rounds away and that the patch keeps at full weight. Not the premise failing: nothing is kept apart before the diode loads. | Not fixable by a single-pass check, since stock's value is never formed. Stated as [the device-sum limit](#limit-rounding-inside-device-written-sums) with its size, pinned by `test_known_limit_rounding_inside_a_device_written_sum`, and the recommendation no longer claims that `apply` is never worse than `main`. |
| **Statement 2's premise was wrong as written:** "same sign as `F` … holds for conductances on a node diagonal at a physical operating point" fails at converged operating points (diode with both terminals on one node; BSIM4 with gate and source on one node; `rbodyMod = 0` body node under impact ionisation). Positive `F` is not enforced (negative `m`, diode `trs1`/`trs2`). The diode row omitted the unhandled `gsprsw`. What bounds the running magnitude is that the later writes have one sign. | Statement 2 restated with the one-sign premise, the half-line argument and the three counterexamples; the positivity assumption and `gsprsw` added to the load-order table. |
| **Recommendation overstated the guarantee:** "without ever publishing a worse residual" and "no later device stamp is added to a larger running magnitude" are both relative to the patch's own operator. `mixed_res` presented `−1.5 V` as a match although the exact answer is `−1.0 V`. | Recommendation rewritten into what holds and what does not; the GMRES bullet names the operator; `mixed_res` is described as both simulators being wrong, in this document and in the test. |
| **Fallback redo is not transactional:** limiting runs twice from the abandoned iteration's `CKTstate0`. It cannot loop and keeps `maxIter`, `CKTmode`, `ipass` and `CKTrhsOld`. The reviewer's decks with a fallback at iteration 1 and at iteration 2 with a limited diode matched `main` to 12 digits with one extra iteration counted. | Already documented. A multistable circuit, where the different limiting path could select another root, was not tried and is listed under remaining gaps. |
| **Unknown option values do not abort:** `CKTsetOpt` returns `E_BADPARM`, but ngspice prints the error, keeps the previous value and exits 0, so `klu_refine_kcl=yes` runs without the guard. | Wording corrected here, in the README and in the patch header. A follow-up that sets the options in `deck.rs` should fail on any `Error: unknown klu_refine` line on stderr, because ngspice will not reject a wrong value. The debug line shows that `klu_refine=apply` took effect, but not the value of `klu_refine_kcl`. |
| **Stale or unverifiable text:** README upgrade step 8 named the removed `sw`/`csw` load sections; v1–v4 were cited by commit ids that the rebased branch no longer contains; the BUILD comment said the cards test takes `~0.3 s`; the test docstring said results hold across platforms. | README step 8, the commit ids, the BUILD comment (`3–5 s`) and the docstring (Linux x86_64 only) corrected. |

The review found sound: the scope check on every setup path, the `dev.c` load
order against the table, device loads outside `CKTload` (`.dc` resistor sweep,
`.sens`), the `KLUloadDiagGmin` flag, `.nodeset`/`.ic`/`rshunt`/`CKTdiagGmin`
mirroring, the double-double arithmetic and build flags, the KCL guard's units
and rows, memory lifetime, and the three test targets. It did not cover a
multistable circuit for the fallback redo, a high-current stress of the KCL
guard's `1 pA` floor, a re-run of the two corpora, or macOS arm64.

A re-check of the corrected text confirmed that the six items are answered and
that the patch's code is unchanged, and found three statements of the correction
itself wrong: the error bound was summarised as a bound on the entry's total
where only each write is bounded; the regression was called bounded on the
strength of the `6.7%` deck, where a `33%` deck of the same shape exists and a
node voltage's error has no bound; and the advice to check option spelling in
the debug line cannot catch a wrong `klu_refine_kcl`. All three, and its wording
notes, are corrected above. It also asked for evidence that the pinned PDK cells
write conductances far below the level at which this matters; there is none
beyond the `ASRC` numbers, and the text now says so.

______________________________________________________________________

## What is not covered and recommendation

### Remaining gaps

| Gap | Risk / impact | Recommended handling |
| -- | -- | -- |
| **Explicit 14-device scope limit** (excludes `SW`, `CSW`, `MOS1`, `VDMOS`, `BJT`, JFET, BSIM3, BSIM4.7/4.8, SOI, VBIC, HiSIM, OSDI, XSPICE code models, `RFSPICE` `VSRCisPort`) | Any circuit instantiating an off-list device runs the unmodified stock path (`scope=off`). | Intentional scope boundary for v5; guarded for Ledare's pinned PDKs by both `//third_party/ngspice:klu_refine_pdk_cards_test` and `//ledare/pdk:klu_refine_lowering_test`. Extending to another device requires auditing its `dev.c` load order and matrix writes first. |
| **SPARSE solver** (used by `Noise`, non-KLU decks, and PR #111's metered activity transients) | Floating-net chains err even more on SPARSE (`−244.5 mV` vs `+2.64 mV`). | Out of scope unless a SPARSE analysis hits floating-net failures. |
| **Complex solves (`ac`, `noise`)** | At `w > 0`, `j*w*C >> gmin` except at very low frequency (`w*C <= 1e-11` S). | Leave unpatched unless a low-frequency AC deck triggers cancellation. |
| **Long `dc` sweeps (`MODEDCTRANCURVE`)** | `ota_low_offset` 401-pt DC sweeps slow down `2.00×–2.18×` on v5 (`resistor_preamp` `1.32×–1.37×`), giving `1.121×` (`kcl=off`) and `1.137×` (`kcl=on`) summed elapsed time over the 6,521-request repository corpus while transient-heavy blocks stay near `1.00×`. | Acceptable for opt-in merge, or a follow-up can gate `MODEDCTRANCURVE` to stall-only refinement or restrict `klu_refine_kcl=on` to `MODEDCOP \| MODETRANOP`. |
| **Rounding inside device-written sums** ([limit](#limit-rounding-inside-device-written-sums)) | `apply` can be worse than `main` when the stamps that unhandled loaders write round among themselves and stock's later rounding happens to cancel that error (review decks: `main` `−1 V`, `apply` `−16/15 V` and `−4/3 V`). Size: per write, at most `2^-53` times the device-written running value on the entry. The entry's error is the sum over the writes, and a node voltage moves by that error divided by the conductance holding the node, which is not bounded. | Cannot be detected in one load pass. Adoption rests on the measured results (M1–M7), not on a proof that `apply` is never worse. Pinned as a known limit in `klu_refine_test.py`. |
| **Limits of double-double precision, detector, GMRES acceptance, fallback, and KCL guard** | Double-double rounds beyond ~106 bits (`dd-range.cir`); `\|Ax\| <= \|Ax + F\|` is a detector rather than a proof outside the one-sign premise, which mixed-sign device stamps break at ordinary operating points; non-Ledare `ASRC` branches are not deferred; outside `MODEINITJCT` a fallback redo does not restore device limiting state, and it has not been tried on a multistable circuit; acceptance cannot recover from a severely corrupted preconditioner `M` or loss already inside `A_dev`/`b`; KCL guard cannot distinguish bistable roots, sub-tolerance residuals, or model zero crossings, and its `1 pA` floor has not been stressed on high-current nets. | Documented explicitly; both options remain strictly opt-in. |
| **macOS arm64 measurement** | M1–M7 and v5 carry-over/corpus-cost/M4 ran on Linux x86_64 (the last-bit constructions in `klu_refine_test.py`, namely the known-limit deck, `mixed_res`, `inplace_twosum` and `dd`, are IEEE-deterministic, the one maths-library-dependent input is guarded by a skip, and `niklurefine.c` enforces contraction-off). | Run `//third_party/ngspice:klu_refine_test`, `//ledare/pdk:klu_refine_lowering_test`, and a spot-check of M4 on macOS CI before enabling globally. |
| **Ngspice upgrade maintenance** | Carries a 2,868-line patch touching 17 files (`+2,408 −29`, only 3 PDK device loaders, `niiter.c` at `+89 −6` with zero `CKTload` replay). | Keep isolated behind `klu_refine.patch` and consider upstreaming `niklurefine.c` + deferral hooks. |

### Recommendation

**What holds for Ledare's decks, what does not, and what v5 does not attempt:**

- **Holds for Ledare's decks** (verified across `gf180mcuD` and `sky130A` by
  `klu_refine_pdk_cards_test`, `klu_refine_lowering_test`, and `0` `scope_off` /
  `0` fallbacks across all `8,675` downstream and repository requests): every
  handled linear conductance (`RES`, `VCCS`, `rshunt`, `CKTdiagGmin`, and
  `BSIM4v5`/`BSIM4v6`/`Diode` internal series/body resistances) enters the DC
  linear operator exact to ~106 bits (double-double), and branch-wise residual
  evaluation with strict-Pareto GMRES never publishes a worse residual of that
  operator. This removes the floating-net and milliohm-rail cancellation
  measured in M1–M5.
- **Does not hold:** `apply` is not guaranteed to be at least as accurate as
  `main` on every circuit, in scope or not. Rounding inside the sums that
  unhandled loaders write stays in the operator
  ([limit](#limit-rounding-inside-device-written-sums)). Per write it is at most
  `2^-53` times the device-written running value on the entry; the entry's error
  is the sum over those writes, and a node voltage moves by that error divided
  by the conductance holding the node. `main`'s entry carries the same error and
  the rounding of the handled stamps, which is usually larger and can cancel it.
  Two constructed in-scope decks have `main` exact and `apply` `6.7%` and `33%`
  off. How large the device-written conductances on weakly held nodes are in
  Ledare's decks was not measured: this document has numbers only for the `ASRC`
  poly resistors (at most `2.86 mS`). The case for adoption is therefore the
  measured one, M1–M7, and not a proof.
- **Not attempted:** general-purpose arbitrary-device ngspice support outside
  the 14 examined devices (off-list circuits transparently fall back to
  unmodified stock at setup time), arbitrary-precision accumulation beyond ~106
  bits, non-DC (`tran` time steps, `ac`, `noise`) or SPARSE solves, or
  transactional device-state rollback on `NIiter` fallback outside
  `MODEINITJCT`.

1. **Merge v5 opt-in (both `klu_refine=off` and `klu_refine_kcl=off` by
   default):** zero impact on default builds (full test suite and
   `bazel build --config=lint //...` pass cleanly on the final rebased head; the
   v5 review approved this step), every v1–v4 review blocker is resolved and
   regressed, v3/v4's M1–M7 results carry over byte-for-byte across all `8,675`
   requests (`121,896` `.raw` files, `0` scope exclusions, `0` fallbacks), and
   both PDK model-card and live ngspice lowering coverage are automatically
   enforced.
2. **Adoption in a separate follow-up PR (after macOS CI verification):** enable
   **both** `klu_refine=apply` and `klu_refine_kcl=on` together in
   `ledare/sim/compile/deck.rs` (and refresh the 13 pinned deck-text, digest,
   and sign-off recording goldens). This is a decision on measured benefit
   against a constructed regression whose matrix error per write is bounded but
   whose effect on a weakly held node's voltage is not (see "Does not hold"
   above), not on a guarantee. Enabling `klu_refine=apply` alone with
   `klu_refine_kcl=off` fixes all `119` downstream aborts and all driven-rail /
   `ota_low_offset` OP errors at `1.121×` repo elapsed time, but leaves `4`
   silent `+32.265 V` BSIM4v5 non-root captures on the downstream preamp (1 more
   than `main`). Pairing it with `klu_refine_kcl=on` eliminates all `119` aborts
   **and** all `4` silent `+32.265 V` traps (`0` `> 10 V` excursions across all
   `2,154` downstream requests and all saved points), eliminates `t=0+` startup
   current glitches on `power_switch`/`inverter_x3`/`current_dac`, adds only
   `+1.36%` corpus time over `kcl=off` (`1.137×` vs `main` on the repository
   corpus, `0.994×` on downstream `both_ok`), and passes `1,560 / 1,560`
   repository block specs with at most `0.1%` margin movement.
