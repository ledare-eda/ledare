<!--
SPDX-FileCopyrightText: Lumiary AB
SPDX-License-Identifier: Apache-2.0
-->

# ngspice under Bazel

Bazel builds [ngspice](https://ngspice.sourceforge.io/) from its pinned source
release, so a simulation does not depend on an ngspice installed on the host.

```bash
bazel run //third_party/ngspice -- -b path/to/deck.cir
```

`//third_party/ngspice` is a launcher around the build; relative paths on its
command line are taken from the directory `bazel run` was invoked in.

This build and its rules come from the finesse repository.

## Rules

- `ngspice_sim(name, netlist, outs, working_directory)` — runs `ngspice -b` on a
  deck as a build action and produces the files it writes plus `<name>.log`.
- `ngspice_binary(name, ngspice, code_models, spinit)` — the launcher.

ngspice exits successfully after most errors in a `.control` script. Declare
everything the deck is meant to write in `outs`, so that a missing file fails
the build, and check the numbers themselves in a test.

## The build

[`ngspice.BUILD.bazel`](ngspice.BUILD.bazel) builds the release tarball with
Bazel's own C rules. Nothing runs ngspice's `configure` or `make`, and no tool
is taken from the host's `PATH`:

- `config.h` comes from `rules_cc_autoconf`, which runs the checks of
  `configure.ac` as compile actions against Bazel's C toolchain.
- The source list is the one the autotools build compiles in its default
  configuration, file for file.
- The release tarball ships its generated parsers, so neither bison nor flex is
  needed.

What is in and out follows upstream's defaults:

| Feature | State | Note |
| -- | -- | -- |
| KLU solver | in | `.options klu`, which Ledare's decks give; SPARSE remains the default |
| XSPICE and its code models | in | `analog`, `digital`, `spice2poly`, `table`, `tlines`, `xtradev`, `xtraevt` |
| OSDI (compiled Verilog-A) | in | no models are loaded by default |
| FFTW | in | from the `fftw` module; `fft` then takes any length, not only powers of 2 |
| X11 plotting | out | plots are written with `hardcopy` as SVG |
| readline | out | see below; only line editing at the interactive prompt is lost |
| OpenMP | out |  |
| CIDER, PSS, HDL co-simulation | out | off upstream too, or needing Icarus Verilog or GHDL |
| libsndfile, libsamplerate | out |  |

readline is in the Bazel Central Registry, but it depends on the registry's
ncurses, which copies the host's terminfo database into the build and defines a
global `trace()` that collides with ngspice's function of that name.

The compiler is the Clang pinned in `MODULE.bazel`, as for the rest of the
repository.

ngspice looks for its init file and its code models under an install prefix, and
a Bazel build has none. The launcher therefore points `SPICE_SCRIPTS` at
[`scripts/spinit`](scripts/spinit), which loads the code models from the
directory the launcher exports as `NGSPICE_CODEMODEL_DIR`.

## Patches

[`bsim4_mulu0_stress.patch`](bsim4_mulu0_stress.patch) keeps BSIM4's stress and
well-proximity mobility through ngspice's `mulu0`. BSIM4 scales each instance's
low-field mobility by its stress from the length of its diffusion, (1 + ρ)/(1 +
ρ_ref) from its `sa` and `sb` with the card's `KU0` (the BSIM4.8.0 manual,
equation 14.5), and by its well proximity, 1 + `KU0WE`·SCeff. ngspice computes
both into the instance's `u0temp`, then applies `mulu0`, a mobility multiplier
of its own (Berkeley's BSIM4 has no such parameter; ngspice's manual lists it
for local mismatch and aging), by setting `u0temp` to the unstressed
`pParam->u0temp` times `mulu0`. So every card's stress and well-proximity
mobility were dropped, at `mulu0`'s default of 1 too, while `delvto`, two lines
above, is added to the stressed threshold. The patch makes `mulu0` multiply the
mobility that the stress and the well proximity left (`*=`), in each of
ngspice's BSIM4 versions, `b4temp.c`, `b4v5temp.c`, `b4v6temp.c` and
`b4v7temp.c`. An instance to which neither the stress nor the well proximity
contributes simulates as before. The well proximity doesn't need `sa` and `sb`:
with `wpemod` 1, a nonzero `KU0WE` and `sca` or `sc` given, an instance without
them now takes its mobility's factor too. As each version sets `u0temp` from the
unstressed mobility on every call before the two factors, the multiplier doesn't
compound across temperature updates.

The legacy BSIM4 models were developed by the UC Berkeley BSIM Research Group.
[BSIM4-Legacy-Terms.txt](../licenses/BSIM4-Legacy-Terms.txt) records the
`B4TERMS_OF_USE` terms from ngspice 47 for BSIM4 versions 4.5, 4.6 and 4.7
(`LicenseRef-BSIM4-Legacy`). The archive carries the same terms with different
signatories in the BSIM4 4.5 copy. The BSIM4 4.8.3 code carries ECL-2.0.

SKY130's cards, BSIM4 4.5 (`b4v5temp.c`), have the stress, so their fingers'
mobility now moves with their `sa` and `sb`: a core NMOS finger 1 µm long, near
threshold in the linear region, at 0.27 µm against 3 µm, moved by −9.8 % without
the patch, its threshold's term alone, and by −14.7 % with it, where BSIM4's
form, as Ledare's estimate of gf180mcuD's stress applies it, gives −14.8 %
(`//ledare/pdk:stress_bsim4_test`, which fails without the patch). GF180MCU's
cards set the stress's coefficients to 0 and leave the well proximity off, so
their mobility is as before, and so is their mismatch, which multiplies it by
`mulu0`, as Ledare's estimate of their stress does in its copies of the models.
Upstream ngspice's master branch, whose BSIM4 is 4.8.3, has the old code
(2026-11-08), and no report of it was found on its bug tracker: not reported.

[`op_soundness.patch`](op_soundness.patch) fixes four operating-point soundness
issues in ngspice 47. Because of this patch, the pinned build differs from stock
ngspice 47 in several ways beyond turning off transient operating points: it
rejects non-ground equations without matrix entries at setup, rejects non-finite
iterates (`±inf` or `NaN`), and does not leak a diagonal `gmin` shunt after
source stepping.

- **No transient operating point by construction (`src/frontend/init.c`,
  `src/spicelib/analysis/cktop.c`, `src/spicelib/analysis/optran.c`)**: unlike
  stock ngspice 47, which enables `optran 1 1 1 100n 10u 0` on startup in
  `cp_init` and runs a 10 µs transient when DC stepping fails, this build has no
  transient operating point at all. `cp_init` no longer calls `com_optran`
  (leaving stock stepping defaults — direct solve on, 1 gmin step, 1 source step
  — with zero startup output), `CKTop` never invokes `OPtran`, and `OPtran()`
  returns `oldconverged` immediately. `com_optran` keeps stock storage semantics
  (pre-circuit `.spiceinit` settings with step size `0` persist across load and
  `mc_source` reloads; `.control` settings apply only to the current circuit and
  do not leak into unrelated circuits or reloads), rejects any non-zero step
  size with a clear `Error:` on stderr without mutating stepping settings, and
  keeps step size `0` (such as compiled decks' `optran 1 1 1 0 0 0`) valid with
  stock output (`Note: Optran is deselected.`).
- **Entry-less circuit node check (`src/spicelib/analysis/cktsetup.c`)**: in
  stock ngspice, any non-ground equation with no matrix entry (such as a node
  driven only by an independent current source, `I1 0 n 1m`, or two current
  sources in series) is silently omitted by SPARSE (`TRANSLATE=YES`) and
  triggers KLU's `NodeCollapsing` compaction in `src/maths/KLU/klusmp.c` (added
  upstream in `b08eb2266` for VBIC's 5th netlist terminal `dt` in
  `examples/vbic/self-heat.sp` when `RTH = 0`), whose 0-based/1-based indexing
  bug on `KLUmatrixNodeCollapsingNewToOld` shifts the solution mapping and
  corrupts healthy nodes when an empty node precedes another node. After
  `DEVsetup` and `rshunt` allocation and before `SMPconvertCOOtoCSC`, `CKTsetup`
  now walks all allocated matrix entries (KLU's `KLUmatrixLinkedListCOO` and
  SPARSE's `FirstInCol` via `IntToExtRowMap`/`IntToExtColMap`) and fails with
  `E_SINGULAR` and `Error:` lines naming the first ten missing nodes and
  counting any remaining ones. Every non-ground equation in `ckt->CKTnodes` is
  checked — voltage or current, netlist-named or device-internal, with no
  name-based or origin-based exemption: a `#` name exemption can be bypassed by
  user node names such as `bad#foo`, no built-in device in this build produces a
  legitimately entry-less internal node (VBIC's `dt` is a netlist terminal, and
  the only built-in `CKTmkVolt` node that can lack entries is `BSIM3SOI-FD`'s
  `m1#Body` when `rbody > 0` with `e = 0` and `b = 0`, an upstream
  missing-`B3SOIFDBbPtr` bug that fails as singular whenever `e != 0` or
  `b != 0`), and exempting any entry-less internal node still triggers KLU's
  `NodeCollapsing` bug and corrupts healthy circuit nodes. A deck using a VBIC
  transistor with self-heating disabled (`RTH = 0`) must omit or ground the
  thermal terminal `dt` so it is not left as an entry-less netlist node.
  Pure-digital XSPICE circuits store event nodes outside `ckt->CKTnodes`, so
  they have no non-ground analog equations and pass untouched.
- **Non-finite iterate rejection (`src/maths/ni/niconv.c`)**: `NIconvTest`
  previously checked only `isnan(new)`, letting `±inf` pass because
  `fabs(inf - old) > inf` is false. It now rejects
  `!isfinite(new) || !isfinite(old)`, sets `CKTtroubleNode`, and returns `1`.
  KLU's refactorisation (`KLU_refactor`) accepts a zero pivot in a one-by-one
  block without flagging singularity, so `KLU_solve` divides by zero and writes
  `±inf` or `NaN`; this non-finite check is what rejects the result, and KLU
  itself is left unpatched.
- **Source-stepping diagonal shunt leak (`src/spicelib/analysis/cktop.c`)**:
  `gillespie_src` ended its source-stepping block with
  `ckt->CKTdiagGmin = ckt->CKTgmin = gminstart;`, leaving `CKTdiagGmin` at
  `gminstart` (`1e-12` S by default) after the source-stepping loop finished.
  Because the matrix loaders add `CKTdiagGmin` to the matrix diagonals that
  exist and nothing resets it, any source-stepped operating point left a `gmin`
  shunt (`1e-12` S by default) to ground on every node with a diagonal entry for
  the rest of that job (a `tran` after its own source-stepped operating point,
  or later points of a `dc` sweep) and for every later analysis in the session
  until some gmin-stepping run happened to reset it: a 1 V source across two 100
  GΩ resistors reads 0.5 V before source stepping and 0.47619 V in a following
  plain `op` and during a `tran` whose own operating point was source-stepped.
  The patch keeps stock's statement
  (`ckt->CKTdiagGmin = ckt->CKTgmin = gminstart;`) unchanged whenever
  `ckt->CKTgshunt > 0`, and otherwise (including the default `gshunt = 0`)
  restores `CKTgmin` to `gminstart` and sets `CKTdiagGmin` to `0`. With a
  positive `gshunt` the routine therefore does what stock does from the same
  incoming state. A session that source-steps at `gshunt = 0` and then sets a
  positive `gshunt` still differs from stock, which carries the earlier `1e-12`
  S into the later analysis: after source stepping on the 100 GΩ divider at
  `gshunt = 0`, a direct `op` at `gshunt = 0.001` reads 0.5 V in this build and
  0.47619 V in stock. Stock ngspice applies an explicit `gshunt` inconsistently
  (the first direct solve ignores it, after any gmin stepping it applies, and on
  the zero-source-ladder path a transient following a shunted operating point
  runs without it), and Ledare's decks never set `gshunt`.

Unlike `keep_lines.patch`, this patch changes the simulator binary, so every
simulation reruns. Upstream ngspice's `master` is the ngspice-47 tag and its
development branch `pre-master-48` at `6af3a7d08` (2026-12-02) has a
byte-identical `cktop.c` with these behaviours unchanged (checked 2026-12-03):
not reported.

[`op_soundness_test`](op_soundness_test.py) regresses `op_soundness.patch`
(no-`OPtran` behaviour, non-zero `optran` error, two-circuit and `mc_source`
storage semantics, SPARSE/KLU parity across the entry-less and no-DC battery
including `#` / `#branch` user names and re-setup, healthy internal-node and
pure-digital XSPICE decks, `NIconvTest` rejecting `+inf` on SPARSE and KLU as
well as KLU's 1-node zero-pivot circuit, cross-job and within-job
source-stepping shunt checks at default `gshunt = 0`, stock-equivalence checks
across four explicit `.options gshunt=0.001` paths, and `.options gshunt`
first-direct-solve preservation).

[`klu_refine.patch`](klu_refine.patch) adds opt-in branch-wise compensated
residual refinement for real DC solves under `.options klu`, scoped by a
setup-time device-type check to the examined 14-device Ledare allowlist (and
failing closed under `USE_OMP`), with compensated double-double (`TwoSum`)
accumulation on every matrix write in every in-scope DC device loader,
unconditional branch-wise deferral of handled linear conductance elements, a
single same-mode no-replay stock-compatibility fallback, and a separately gated
nonlinear KCL/KVL convergence check. It is controlled by `klu_refine` (`off` or
`apply`; default `off`), `klu_refine_kcl` (`off` or `on`; default `off`, active
only when `klu_refine=apply`), and an optional diagnostic flag
`klu_refine_debug` (off by default; `apply` emits nothing to stderr unless
`klu_refine_debug` is set). An unknown value of `klu_refine` or `klu_refine_kcl`
prints an error and leaves the option at its previous value; ngspice carries on
and exits 0, so a misspelt value is not rejected. When a floating or weakly held
net carries low-resistance wire branches, controlled conductances, or
MOSFET/diode internal ohmic series conductances `G` alongside tiny device
conductances `g` (typically `gmin = 1e-12` S), forming `G + g` in double
precision inside `KLUmatrixAx` discards `g`'s low bits and shifts the net's
common-mode voltage. With `klu_refine=off` (the default), `CKTload`, the device
loaders, `NIiter`, and `NIconvTest` execute the unmodified stock code path with
identical results and no diagnostic output. Every transient time step,
`tran ... uic`, `MODEINITSMSIG` small-signal load, SPARSE solve, complex
`ac`/`noise` solve, and circuit containing any device outside the examined
14-device allowlist always takes the unmodified stock load and solve path. When
`klu_refine=apply` is enabled under `.options klu`:

- **Setup-time device-type scope check (`src/spicelib/analysis/cktsetup.c`,
  `src/maths/ni/niklurefine.c`)**: `CKTkluRefineCheckScope` runs after circuit
  setup and allows refinement only when OpenMP (`USE_OMP`) is not enabled and
  every instantiated device type (ignoring unused `.model` cards) is on the
  examined 14-device allowlist — `ASRC` (used by ngspice's lowering of PDK
  voltage-dependent poly resistors), `BSIM4v5`, `BSIM4v6`, `Capacitor`, `CCCS`,
  `CCVS`, `Diode`, `Inductor`, `mutual`, `Isource`, `Resistor`, `VCCS`, `VCVS`,
  and non-RF-port `Vsource` (excluding `RFSPICE` instances with
  `VSRCisPort || VSRCportNum > 0`). Off-list circuits (such as `SW`, `CSW`,
  `MOS1`, `VDMOS`, `BJT`, XSPICE code models, or RF ports) — and builds with
  `USE_OMP` — run the unmodified stock path bit-for-bit and emit
  `klu_refine: scope=off reason=<name>` once per circuit lifetime under
  `klu_refine_debug`.
- **Compensated double-double matrix accumulation across all in-scope DC loaders
  (`src/include/ngspice/cktdefs.h`, `src/spicelib/analysis/cktload.c`,
  `src/maths/ni/niklurefine.c`, and the 12 non-empty in-scope DC loaders:
  `asrc/asrcload.c`, `bsim4v5/b4v5ld.c`, `bsim4v6/b4v6ld.c`, `cap/capload.c`,
  `cccs/cccsload.c`, `ccvs/ccvsload.c`, `dio/dioload.c`, `ind/indload.c`,
  `res/resload.c`, `vccs/vccsload.c`, `vcvs/vcvsload.c`, `vsrc/vsrcload.c`)**:
  `CKTkluRefineBeginLoad` decides activation once per `CKTload` (active only
  when `CKTmode & MODEDC`, excluding `MODEINITSMSIG` and
  `MODETRANOP && MODEUIC`, in scope, and inactive after a fallback in the
  current `NIiter` call) and sets `ckt->CKTkluRefineActive` and `in_load`. Every
  non-OMP matrix write in the DC load path of all 14 in-scope device types
  routes through `KLU_REFINE_ADD` / `KLU_REFINE_SUB` (calling out-of-line
  `CKTkluRefineAddEntry` with FP contraction disabled when active, and executing
  the verbatim stock `*(ptr) += val` / `*(ptr) -= val` statement when inactive
  or declined) or `KLU_REFINE_BRANCH` / `KLU_REFINE_QUAD`. Handled linear
  conductance elements — `RES`, `VCCS`, `rshunt`, `CKTdiagGmin`, and the linear
  internal ohmic branches reachable in the pinned PDKs (`bsim4v5` `gdpr`/`gspr`
  when `rdsMod == 0` plus `rbodyMod` body resistors, `bsim4v6` `gdpr`/`gspr`
  when `rdsMod == 0`, and `dio` `gspr` without self-heating) — are always
  deferred in stock load order into normalized double-double `F` and `quads[]`
  (preserving branch-wise cancellation and `row_iohm` for `klu_refine_kcl=on`).
  Every other matrix write by an in-scope device loader adds into `Ax` with its
  exact Knuth `TwoSum` rounding error accumulated in double-double `comp` (after
  checking `in_load` and pointer membership in `KLUmatrixAx[0..KLUmatrixNnz-1]`,
  so device loads outside `CKTload` such as `.dc` resistor sweeps or `.sens`,
  and ground pointers, decline cleanly to the stock write). Because every matrix
  write by every in-scope device is compensated directly, there is no
  keep-apart-vs-in-place split, no `|Ax| <= |Ax + F|` detector, and no `fb_inv`
  fallback. At the end of `CKTload`, `CKTkluRefineSnapshotAndStamp` snapshots
  `Ax + comp`, adds `CKTdiagGmin` in double-double, and writes
  `rounded(Ax + comp + F + CKTdiagGmin)` once into `KLUmatrixAx`. `.nodeset`/
  `.ic` row overrides are mirrored into `A_dev` (clearing row compensation) with
  `CKTdiagGmin` re-applied to match stock `LoadGmin_CSC`.
- **Single same-mode no-replay stock-compatibility fallback
  (`src/maths/ni/niiter.c`, `src/maths/ni/niklurefine.c`)**: if KLU
  factorization reports `E_SINGULAR` (`fb_sing`), or the solve yields a
  non-finite entry in `CKTrhs` (`fb_nonfin`, including `KLU_refactor`'s silent
  1x1 zero-pivot path), `NIkluRefineFallback` leaves `CKTrhs = CKTrhsOld`, sets
  `CKTnoncon = 1` and `NISHOULDREORDER`, and switches the rest of the current
  `NIiter` call to the unmodified stock path. `niiter.c` decrements `iterno`,
  charges the abandoned load to `STATnumIter`, and continues directly to the top
  of the loop without advancing `CKTmode`, `iterno`, `ipass`, or `CKTrhsOld`, so
  a `MODEINITJCT` fallback repeats `MODEINITJCT` on stock and an iter-1
  continuation-call fallback still requires at least two stock iterations.
  Device limiting state is not snapshotted or restored, so outside `MODEINITJCT`
  the repeated iteration is a valid Newton iteration on stock rather than
  bit-identical to `main`.
- **Compensated branch-wise residual and restarted GMRES
  (`src/maths/ni/niklurefine.c`, `src/maths/ni/niiter.c`)**: after `SMPsolve`,
  `NIkluRefineSolve` evaluates
  `r = b - (A_dev + comp) * x - diag(CKTdiagGmin) * x - sum_q g_q * (x_cpos - x_cneg)`
  using Knuth `TwoSum` and Dekker/C99-`fma` `TwoProd` double-double summation
  per row (with FP contraction disabled under both Clang and GCC and `#error`
  under `-ffast-math`), computing each branch current once and adding opposite
  signs to its two rows. If the plain KLU solution's first preconditioned
  correction `z_0 = M^-1 r_0` and excess residual are already within stopping
  tolerance, GMRES is skipped immediately. Otherwise left-preconditioned
  restarted GMRES (`M = 32`, up to 6 outer cycles, twice-is-enough MGS with
  overflow-safe scaled norms and dot products, KLU's existing LU as
  preconditioner, `vntol`/`abstol` scaling for current equations) refines the
  solve and writes a candidate back into `CKTrhs` only when it strictly improves
  `(r_eff, z_tol)` over the plain solution. Under `klu_refine_debug`, `NIiter`
  emits one summary line per active call (`mode`, `status`, `err`, `iters`,
  `solves`, `skipped`, `gmres_steps`, `fb_sing`, `fb_nonfin`, `kcl`,
  `kcl_rejects`, `kcl_nonfinite`, `eval_fail`, running maxima `max_dv`/`max_di`,
  `reltol`, `vntol`), where `kcl=on|off` reports whether the KCL guard is
  active.
- **Opt-in nonlinear KCL/KVL convergence guard (`src/maths/ni/niconv.c`,
  `src/maths/ni/niklurefine.c`)**: active only when both `klu_refine=apply` and
  `klu_refine_kcl=on` are set. After iterate-difference and device convergence
  tests pass in `NIconvTest`, `NIkluRefineConvTest` evaluates
  `F(x_old) = b(x_old) - A_exact(x_old) * x_old` in double-double arithmetic and
  rejects any non-overridden row whose residual exceeds
  `abstol + reltol * I_ohm + 64 * DBL_EPSILON * M_i` (voltage rows, where
  `I_ohm` sums deferred handled linear branch currents and current-unknown
  columns, so transistor-only rows tighten to `abstol + 64 * DBL_EPSILON * M_i`
  regardless of `reltol`) or `vntol + reltol * |b_i| + 64 * DBL_EPSILON * M_i`
  (current rows). If the residual or tolerance is non-finite, it increments
  `kcl_nonfinite` and falls back to the stock `NIconvTest` verdict rather than
  rejecting.

Every matrix write made by an in-scope device loader during an active `MODEDC`
load enters the linear operator `(Ax + comp + F + CKTdiagGmin)` exact to
double-double precision (~106 bits), removing v5's device-written-sum rounding
limit (all three v5 review decks — `6.7%`, `33%`, and `selfshort_xfirst` — and
`mixed_res` now return `-1.0 V`). `klu_refine=apply` is still not claimed to be
"never worse than stock" result by result: arithmetic inside a device loader
before the matrix write, accumulation into the RHS vector `b` (`CKTrhs`), entry
sums spanning more than ~106 bits (`dd-range.cir`), unrestored device limiting
state after a fallback redo outside `MODEINITJCT`, and severe preconditioner
corruption are not eliminated. A deck from the v6 review, with ampere-scale
currents cancelling at a node held by about `1 pS`, has stock exact and `apply`
11% off through the right-hand side's rounding; it is pinned in
`klu_refine_test` as a known limit. So is a deck on which rounding makes the
matrix that KLU factors singular where the exact one is not: `apply` falls back
to stock there and returns stock's wrong answer. See the
[proposal](../../docs/proposals/done/klu_floating_net_refinement.md#exactness-and-limits).

[`klu_refine_test`](klu_refine_test.py) regresses `klu_refine.patch` across the
setup-time scope check (off-list `Switch`, `CSwitch`, `Mos1`, `VDMOS`, `BJT`,
XSPICE `gain`, and RF port `Vsource:port` binary `.raw` parity and single
`scope=off` diagnostic; unused `.model` cards; full 14-device in-scope deck),
linear chains, meshes, cancelling/VCCS/resistor-overflow counterexamples,
compensated accumulation (`inplace_twosum`, `mixed_res`, and the v5 review's
three cancelling device-sum decks at `6.7%`, `33%`, and `selfshort_xfirst`, all
recovering `-1.0 V`), v3 and v4 review decks (`dd.cir`, `exact.cir`,
`alias.cir`, `hole.cir`, `parity.cir`, `dd-range.cir`, `device-parity.cir`,
scope-off switch decks), `.dc` resistor sweeps and `.sens` outside `CKTload`,
both list-only same-mode fallback redo paths (`BSIM4v5 ic=1,3,0` iter-1
`fb_sing`, continuation-call iter-1 redo, linear and nonlinear-diode `fb_sing`,
and list-only iter-3 `fb_nonfin` via `ASRC` + `VCCS`), pure device-only
`bsim4v5` `rbodyMod=1`, `bsim4v6` `gdpr`/`gspr`, and `dio` `rs` checks, the
14-point two-PMOS grid against a stock forced-source bisection reference,
DC-only isolation, `klu_refine_kcl=off|on` (including `kcl=off|on` on the debug
line, `diode.cir`, `rail.cir`, the BSIM4v5 non-root trap, and non-finite stock
fallback), `dc`/`.nodeset`/`.ic`/`rshunt`/`gshunt`/inductor, runtime toggling &
re-source state isolation, the error message for unknown option values, and
SPARSE pass-through. [`klu_refine_sources_test`](klu_refine_sources_test.py)
reads the patched `@ngspice` sources of all 14 in-scope devices and fails if the
text that a DC load can reach names a matrix pointer field, a binding field, the
circuit matrix or a sparse-matrix call outside the `KLU_REFINE_*` macros, or if
`CKTkluRefineCheckScope` drops the `USE_OMP` rejection or diverges from the
audited allowlist. It reads text and does not prove that no write is left.
[`klu_refine_pdk_cards_test`](klu_refine_pdk_cards_test.py) scans every `.model`
card in both pinned PDKs (`gf180mcuD` and `sky130A`) and fails if any card
outside the explicit allowlist of non-Ledare-drawable `sky130A` RF/HV/SONOS/
special devices uses an uncovered model version or series-resistance mode, and
`//ledare/pdk:klu_refine_lowering_test` instantiates every drawable cell
declared in both PDK descriptors under ngspice to verify live lowering stays
inside the examined 14-device allowlist. Like `op_soundness.patch`, this patch
changes the simulator binary; not upstreamed.

[`klu_refactor_rgrowth.patch`](klu_refactor_rgrowth.patch) checks KLU's
reciprocal pivot growth (`klu_rgrowth`) after `klu_refactor` in `SMPluFac` and
after `klu_factor` in `SMPreorder` (`src/include/ngspice/klu.h`,
`src/include/ngspice/smpdefs.h`, `src/maths/KLU/klusmp.c`,
`src/maths/sparse/spsmp.c`, `src/maths/ni/niiter.c`,
`src/spicelib/analysis/tfanal.c`, carrying dated Lumiary AB modification notices
in the patched LGPL files) and factors anew with fresh pivoting (`klu_factor`)
when pivots grow beyond a per-matrix floor. On unpatched ngspice 47 with
`.options klu`, `SMPreorder` factors the matrix once at `Common->tol = pivrel`
(`1e-3` by default), and every subsequent Newton iteration calls `SMPluFac` ->
`klu_refactor` keeping those old pivots with no growth check; when an RC
network's Jacobian shifts as the timestep or bias changes, reciprocal pivot
growth (`klu_rgrowth`) can collapse by orders of magnitude, corrupting linear
solves and causing transients to stall or abort with `Timestep too small` where
SPARSE 1.3 solves cleanly.
[`klu_refactor_rgrowth_repro.cir`](klu_refactor_rgrowth_repro.cir) is a small
self-contained 8-node RC + VCCS reproducer (no PDK or external models) that
aborts at `t = 4.0379e-10 s` on unpatched ngspice 47 with `.options klu` and
solves matching SPARSE 1.3 with the patch.

Outside an active `klu_refine=apply` real DC solve (where `KLUskipRgrowth` is
set so dynamic gmin stepping's small `rgrowth` values do not trip
re-factorization, relying on `klu_refine`'s best-effort double-double GMRES and
`klu_refine_kcl=on` in Ledare's decks to catch unconverged nonlinear residuals
rather than guaranteeing accuracy for every bare `klu_refine=apply` solve),
`SMPreorder` initializes `KLUrgrowthFloor` to `max(1e-4, 1e-2 * rg_initial)`
(escalating immediately if `rg_initial < 1e-4` or the diagnostic fails) and
`SMPluFac` compares `klu_rgrowth` against `KLUrgrowthFloor` after each
successful `klu_refactor`. Diagnostic failures and non-finite or non-positive
`rgrowth` values are kept distinct from positive measured growth and never lower
`KLUrgrowthFloor` to `0.0`. When `rgrowth` drops below `KLUrgrowthFloor` (or the
diagnostic fails), the patch allocates each candidate `klu_factor` before
freeing the previous `KLUmatrixNumeric` so an allocation failure
(`KLU_OUT_OF_MEMORY` -> `E_NOMEM`) or singular replacement (`KLU_SINGULAR` ->
`E_SINGULAR`) never leaves `KLUmatrixNumeric` null (and `NIiter` sets
`NISHOULDREORDER` on KLU `SMPluFac` errors), retains the highest measured
`rgrowth` across `saved_tol` and `{0.5, 1.0}` (skipping values `<= saved_tol`;
`0.1` is omitted because its looser `1/tol = 10` multiplier bound can clear
`rgrowth >= 1e-2` marginally while leaving linear solves inaccurate enough to
stall Newton on dense extracted RC meshes — trading 22–27% higher LU fill-in on
some extracted decks, such as `gf180mcuD` `fd_ota` where fewer Newton iterations
keep analysis time about the same, for avoiding those stalls) until
`rgrowth >= 1e-2` or the ladder is exhausted, and always restores `Common->tol`.
If no valid positive `rgrowth` is obtained, `SMPluFac` or `SMPreorder` returns
`E_BADMATRIX`. If the ladder is exhausted with severe growth remaining
(`0 < rgrowth < 1e-4`), the patch updates `KLUrgrowthFloor` to
`max(DBL_MIN, 1e-2 * rg_post)` and arms a row-normalized componentwise residual
check in `SMPsolve` (`|Ax - b|_i <= 1e-6 * (|A||x| + |b|)_i`, scaling each row
by a common power of two so sums never overflow or underflow even where
`long double` is binary64 as on Apple arm64, and kept armed on subsequent
refactors whose `rgrowth` stays `< 1e-4`). `SMPsolve` returns its status (`0`,
`E_SINGULAR`, `E_NOMEM`, or `E_BADMATRIX`) before modifying `RHS` for any
rejected non-empty KLU solve or failed residual check (preserving empty-matrix
and pure-digital XSPICE empty-circuit success, and leaving global `errMsg`
untouched) to every real-solve caller compiled under KLU (`NIiter` and both
`SMPsolve` sites in `TFanal`, plus `TFanal`'s initial `CKTop`). ngspice's
`CKTop` and `DCtran` retry/fallback drivers and SPARSE's failure handling are
left unchanged; preserving the underlying KLU error cause through `CKTop` and
`DCtran` retry exhaustion is left for a separate future patch.
[`klu_refactor_rgrowth_test`](klu_refactor_rgrowth_test.py) (together with its
direct SMP/KLU unit test
[`klu_refactor_rgrowth_unit_test.c`](klu_refactor_rgrowth_unit_test.c) in both
native and `-mlong-double-64` binary64 variants, and
[`klu_refactor_rgrowth_repro.cir`](klu_refactor_rgrowth_repro.cir)), which fails
without the patch, exercises exact ladder rung traces and immediate
`Common->tol` restoration, `KLU_OUT_OF_MEMORY` fault injection preserving
`KLUmatrixNumeric` and reporting `E_NOMEM`, singular replacement factorization,
false/`NaN` `klu_rgrowth` diagnostic fault injection vs zero-growth floor
invariants, overflow- and underflow-safe `6e307`/`1e-305` residual scaling,
global `errMsg` non-mutation across calls, rejected non-empty `klu_solve` error
returns before touching `RHS` vs empty-matrix and pure-digital XSPICE success,
equal-pivot exhausted-ladder OP and transient rejection (`N = 56, eps = 1.0` vs
`N = 26, eps = 1.0`), `.tf` rejection across `CKTop` and both `SMPsolve` sites,
the standalone reproducer against SPARSE, decaying-diagonal recovery, static and
step-jump Wilkinson escalations across `{0.5, 1.0}` (including skipping `0.1`
and explicit `pivrel`), `klu_refine` DC isolation and unrefined DC protection,
and healthy RC transient parity. Like `op_soundness.patch` and
`klu_refine.patch`, this patch changes the simulator binary, so every simulation
reruns; not upstreamed.

[`klu_btf_mna_matching.patch`](klu_btf_mna_matching.patch) matches the columns
of KLU's circuit matrix as a modified nodal analysis (MNA) preorder would, by a
structural heuristic, before KLU's block triangular form (BTF) searches any
augmenting path (`src/maths/KLU/btf_maxtrans.c`). The circuit matrix is
unchanged. On the decks where it was measured, `fd_ota`'s extracted netlists and
a sample of every other block's, the order of a netlist's cards then moves KLU's
ordering no more than AMD's own tie-breaking does (about 0.4 % of the non-zeros
on the reproducer below).

KLU runs BTF before AMD. BTF's maximum transversal (`btf_maxtrans`) matches the
columns in equation order, each to the first free row of its column, and
searches an augmenting path depth first for a column that finds none. A voltage
source's branch equation, a controlled voltage source's, and a node that only
sources and inductors touch have no diagonal entry, so such a column takes the
first free row of its column, often another source's branch row or terminal, and
that source's branch column then searches a path through the circuit, every
column along which is matched to a neighbour's row instead of its own diagonal.
On `fd_ota`'s extracted sky130A netlist under its switched-capacitor bench,
paths of 55 to 576 equations shifted 663 diagonals through the supply and signal
meshes. KLU then pivots on off-diagonal conductances, its pivot growth collapses
(`klu_rgrowth` about `1e-6`), and `klu_refactor_rgrowth.patch` factors anew at
`Common->tol = 0.5`, which multiplied the factors' non-zeros by three to four.
Which paths the search takes follows the equations' numbering, so the cards'
order: shuffling the cards of one extracted netlist swung KLU's non-zeros 1.4 to
1.7 times on `fd_ota`.

The patch adds a `prematch` before `maxtrans`'s augmenting paths, as SPARSE's
`spMNA_Preorder` does for its own pivoting, reading the pattern alone. Each
column whose diagonal is zero is matched with a free twin, a row `t` with
entries at both `(t, c)` and `(c, t)`, as the 2-cycle of row `t` to column `c`
and row `c` to column `t`: a source's branch and its terminal are twins through
their ±1 incidences. A column with exactly one free twin goes first, and the
matches cascade: a grounded source takes its node, which leaves a floating
source stacked on it its other terminal. Each other free column with a diagonal
entry is then matched with it, and augmenting paths are searched for the columns
still free; a path may move a column that the pre-match matched to another row
(a current-feedback circuit needs it to), so the matching stays maximum when the
search runs to completion. It takes time linear in the matrix's entries (each
column's twins are found once, through the transpose of the zero-diagonal rows,
and its count of free twins is updated as twins are taken). The entries that it
examines for twins count toward BTF's work, and so toward a caller's `maxwork`;
the diagonal matches, like BTF's own cheap matches, don't. A pre-match that
spends the limit stops pairing twins and reports it as BTF's search does (work
`-1`). KLU's default sets no limit. No matrix entry is added or changed: every
equation is the one ngspice solved, and `gshunt`, gmin stepping, `.nodeset` and
`.ic` act as before; only the matching can move, and with it the order of
independent blocks, the matching within each block (AMD orders the block's
permuted pattern plus its transpose), the pivots and their rounding. Which
equations form a block can move only where the matrix is structurally singular:
every maximum matching of a structurally nonsingular matrix gives the same
blocks (Dulmage–Mendelsohn).

The rule doesn't know which equations are branches, so a reverse entry can make
other pairs look like twins: a CCCS that feeds a VCVS's current into the VCVS's
control pin gives the pin a twin's entries, and a lossless transmission line
pairs its two branch equations with each other. Where a column has more than one
free twin, which it takes can still follow the card order. Under `set ngdebug`,
`SMPpreOrder` (`klusmp.c`) states the transversal's columns off their diagonal,
how many of those are outside a swap, and BTF's work
(`KLU BTF transversal: 20 of 122 columns off their diagonal, 0 of them outside swaps; BTF work 645`),
or, where the matching is incomplete, only the structural rank and the work.

[`klu_btf_mna_matching_repro.cir`](klu_btf_mna_matching_repro.cir) is an
irregular RC mesh whose testbench has `fd_ota`'s five source-only nodes.
[`klu_btf_mna_matching_test`](klu_btf_mna_matching_test.rs), which fails without
the patch, holds that statement at 0 columns outside swaps and requires every
transient to complete (`ledare-status: tran completed`): for the reproducer in
its own and eight shuffled card orders, 20 columns off their diagonal (its ten
sources' swaps) and KLU's non-zeros within 2 % (1,041 to 1,045; without the
patch 1,220 to 1,679, six orderings escalating to `Common->tol = 0.5`); for a
floating VCVS stacked on a grounded source, whose control pin a mesh reaches
from its other terminal, the same non-zeros with either terminal numbered first
(without the patch, and with every node given a diagonal entry, numbering `a`
first took 8,183 to 21,044 non-zeros against 7,244 to 7,926). It also checks
that a `.nodeset` and `gshunt` on a node that only a source touches act as in
stock KLU; that a current-feedback deck, which needs an augmenting path to move
columns the pre-match matched, solves; that a rank-deficient deck states its
structural rank; that eight times an array of floating current probes, each a
branch with two twins, takes at most 10 times BTF's work, a count that other
processes' load doesn't move (8.0 times with the patch; the patch's first,
quadratic pre-match, counted alike, took 63.9 times, and 1.12 s of user CPU
against 0.19 s without the patch on a 20,000-cell array, which now takes 0.20
s); and, through
[`klu_btf_mna_matching_unit_test.c`](klu_btf_mna_matching_unit_test.c), that
`btf_maxtrans` at a work limit, which no deck can set, reports a limit that the
pre-match spent. It changes the simulator binary, so every simulation reruns;
results move only where the matching moved
([decisions](../../ledare/toolbox/ngspice/docs/decisions.md), "KLU's block
triangular form matches a circuit matrix's columns as an MNA preorder does,
..."). Not reported upstream.

[`show_exact.patch`](show_exact.patch) lets `show` print each name whole and
each real value in 17 significant digits, which read back to the same double,
after `set show_exact`. `show` lists the instances of the circuit's state, each
with its model and the parameters that it is asked for, but cuts each device's
and model's name to 21 characters and prints each value in 6 significant digits,
so that no command of ngspice's lists every instance that it built, whole and
exact: `@<instance>[<parameter>]` and `print` are exact, but take names that
only such a listing would give. Ledare reads back what ngspice simulated of its
estimate of each finger's stress by it, every BSIM4 instance after each seed's
analyses (ledare/sim/readback.py), so that the list comes from ngspice's state
rather than from Ledare's reading of the text. Without `show_exact`, `show` and
`showmod` print what they printed before, to the byte (nine forms of them on
four of Ledare's decks, 4.35 MB, were the same), and
[`show_exact_test`](show_exact_test.py), which fails without the patch, pins
`show`'s default output for its deck. It isn't upstream; it would make a good
upstream option of `show`'s.

[`analysis_status.patch`](analysis_status.patch) has ngspice state, where
LEDARE_STATUS is set in its environment, that each command that runs an
analysis, and each `resume`, started, `ledare-status: tran started`, as its
first statement, before any check that may return; how each analysis that a
command ran ended, each on a line of its own on its error stream,
`ledare-status: tran aborted 106`, of `completed`, `interrupted`, `aborted` and
`not-started`, as `dosim` tells them apart (`runcoms.c`), an abort with the
error by which `doAnalyses` failed (`ledare_error`, which `if_run` sets,
`spiceif.c`; 0 where the command failed before it ran the analysis); how each
`resume` ended where it ends as `com_resume` expects,
`ledare-status: resume completed`, `not-started` where it has no interrupted
analysis to go on with and runs the circuit instead (`runcoms2.c`); each file
that `write` writes a plot to, `ledare-status: write ./1_0.raw` (`rawfile.c`);
and, of a command of its own, `ledare_end` (`commands.c`, `runcoms.c`), which a
deck runs after each analysis's output commands, their end,
`ledare-status: end`, so that the kernel bounds what ngspice said of an analysis
to the analysis and its output commands. It prints them through `cp_err`, with
the command's other messages, so that a command whose messages go to a file
(`op >& <file>`) sends its own there. ngspice says that an analysis didn't
complete in words of its own, `tran simulation(s) aborted`, which a deck's
title, its `echo` and its warnings can print too, and exits by its last
analysis's `sim_status` alone. A deck's title, `echo` and `print` go to
ngspice's output stream, so that only a deck or a model that writes to the error
stream itself can print a line like these, which Ledare's compiled decks and its
pinned models don't, and the kernel refuses a deck of any command that the
compiler doesn't write, before ngspice runs. The solver's kernel sets
LEDARE_STATUS and binds the statements to its request's sequence of the deck's
analyses, command by command: it records an analysis that ngspice aborted of a
failure of the solve at its condition, a singular matrix, an iteration limit or
a time step too small, by the error that its statement gives, and those that
followed it in the same reading of the circuit, in the session's result, and
fails a session in which ngspice aborted one of any other error, whose
statements don't agree with the sequence, in which an analysis that started
stated no outcome, or one but `completed` and `aborted`, or in which any
`resume` started, as Ledare's decks never pause or resume an analysis
([decisions](../../ledare/toolbox/ngspice/docs/decisions.md), "A session records
an analysis that ngspice aborted of a failure of the solve ..."). Without
LEDARE_STATUS, nothing that ngspice prints or writes changes, and `ledare_end`
does nothing. [`analysis_status_test`](analysis_status_test.py), which fails
without the patch, holds the lines and their order for a transient that
completes, one that aborts, each with its output commands' end, and one that a
breakpoint interrupts, which one `resume` interrupts again and another
completes, and a `resume` of nothing; an abort's error, of an operating point's
iteration limit (103) and of a save that the circuit hasn't (14); that an
operating point's line goes to the file of its messages; and that without
LEDARE_STATUS ngspice states none. Like `op_soundness.patch`, it changes the
simulator binary, so every simulation reruns, as the kernel's change that reads
it does too, and `ledare_end`, which every deck runs, reran every simulation
once; not upstreamed, as it serves Ledare's kernel.

[`numparse_int_range.patch`](numparse_int_range.patch) keeps a real written as a
whole number outside int's range a real. The front end (`option`, `set` and a
netlist's `.options`) tells an integer by `(double) (int) val == val`
(`ft_numparse`, `src/frontend/parser/numparse.c`) and stores one that passes as
an int, but C leaves `(int)` of a value outside int's range undefined. Clang on
arm64 folds the test to "integral" and saturates the conversion, so
`.options rshunt=1e12` shunted every node by 2147483647 Ω there, and
`set foo=1e12` read back 2147483647; on x86-64 the conversion gives INT_MIN and
the value stayed a real. The patch tests the range first, which gives every
input the answer that baseline x86-64 gave it, so baseline x86-64's results are
unchanged and arm64 tells an integer as it does. A whole number outside int's
range therefore reaches every reader on arm64 as the real that it reaches it as
on x86-64, where a reader that wants a flag, a string or an int does not always
do well with it; and a real that is read where an int is wanted is converted as
before, to INT_MIN on baseline x86-64 and to the nearest end of the range on
arm64. The decision's limits list both.
[`numparse_int_range_test`](numparse_int_range_test.py) fails without it on
arm64. It changes the simulator binary, so every simulation reruns. Reported
upstream as [bug 897](https://sourceforge.net/p/ngspice/bugs/897/); upstream's
development branch was not checked for a fix.

[`ifeval_discarded_errors.patch`](ifeval_discarded_errors.patch) defers B-source
parse-tree arithmetic range errors (`E_PARMVAL` in `PTeval`,
`src/spicelib/parser/ifeval.c`, and its `    in line <name>` continuation in
`ASRCload`, `src/spicelib/devices/asrc/asrcload.c`) while inside a retryable
Newton solve, discarding them when the solve converges cleanly and flushing them
to `stderr` (and honoring `ft_stricterror`) when the solve fails without
recovering. On unpatched ngspice 47, `PTeval` prints
`Error: <args> out of range for <op>` to `stderr` immediately when a B-source
expression such as SKY130's unclamped `res_high_po` polynomial overflows at a
runaway first plain-Newton iterate; `ASRCload` and `ASRCconvTest` return
`E_BADPARM` so that iterate is never accepted (`CKTload` aborts `NIiter`, and
`NIconvTest` forces `CKTnoncon != 0`), and ngspice discards it and converges
cleanly via gmin stepping (`CKTop`), timestep cutback (`DCtran`), or
`CKTop`/`EVTop` fallback (`DCtrCurv` / `EVTop`), yet the `Error:` lines from the
discarded iterate remain on `stderr`. The patch keeps a small scoped deferral
stack and a fixed 2048-byte file-local static buffer in `ifeval.c` (declared in
`src/include/ngspice/inpptree.h`, following `PTfudge_factor` and `asrc_vals`;
any deferred diagnostic exceeding 2047 bytes, such as a very long hierarchical
instance name, ends cleanly with `... [truncated]\n`), bracketing retryable
Newton solves in `NIiter` (`src/maths/ni/niiter.c`), `CKTop`
(`src/spicelib/analysis/cktop.c`), `DCtran` around its per-timepoint retry loop
(`src/spicelib/analysis/dctran.c`), `DCtrCurv` around continuation `NIiter` +
fallback `CKTop`/`EVTop` (`src/spicelib/analysis/dctrcurv.c`), and `EVTop`
around continuation `NIiter` + fallback `CKTop` (`src/xspice/evt/evtop.c`), with
`IFeval_defer_reset()` at entry to `CKTdoJob`
(`src/spicelib/analysis/cktdojob.c`) and in `ft_sigintr_cleanup`
(`src/frontend/signal_handler.c`) so no signal `longjmp` can leave deferral
active across jobs. Whenever any deferred scope ends successfully (`!failed`),
at any nesting depth, `IFeval_defer_end` discards the buffered diagnostic
immediately so an overflow from an attempt that recovered (for instance a
`DCtran` retry whose `NIiter` converges before `CKTtrunc` hits `E_TIMESTEP`, or
a `DCtrCurv` + XSPICE `EVTop` fallback whose `CKTop` converges before
`max_op_alternations` fails) is not flushed if the enclosing scope later fails
for an unrelated reason; flushing happens only when `failed` reaches depth `0`
(or via `CKTop`'s explicit `IFeval_defer_end(1); IFeval_defer_flush();`). As an
explicit trade-off, if plain Newton in `CKTop` overflows a B-source and one gmin
step then converges, that plain-Newton error is dropped even if a later step
fails with `E_ITERLIM`. Non-iterative `MODETRANOP && MODEUIC` loads (explicit
user `.ic` in `tran ... uic`), post-convergence `MODEINITSMSIG` `CKTload` calls,
`ASRCpzLoad`, `inp_evaluate_temper`, and internal parse-tree errors (`E_PANIC`)
are never deferred and print immediately as in stock. When `CKTop` fails after
exhausting all stepping methods, it flushes any remaining deferred arithmetic
error before printing
`Error: The operating point could not be simulated successfully.` so nested
callers (`DCtrCurv`, `EVTop`) preserve stock message order without
double-printing. No numerical calculation or convergence decision changes
(except that `set strict_errorhandling` no longer aborts on a discarded iterate
before retries run).
[`ifeval_discarded_errors_repro.cir`](ifeval_discarded_errors_repro.cir) is a
self-contained 5-element reproducer (no PDK or external models) that prints
`Error: 1e+107, 3 out of range for pow` / `    in line brpoly` on unpatched
ngspice 47 under both KLU and SPARSE 1.3 before dynamic gmin stepping converges
to `1.961179751371539 V`, and emits no `Error:` line with the patch.
[`ifeval_discarded_errors_test`](ifeval_discarded_errors_test.py), which fails
without the patch, regresses the standalone reproducer against a `noopiter`
reference under KLU and SPARSE 1.3, `^` and unary `log` discarded iterates,
transient `CKTdelta` cutback recovery, transient recovered overflow discarded
before an unrelated `CKTtrunc` LTE `Timestep too small` failure, DC sweep
`CKTop` fallback recovery, XSPICE `EVTop` pass-2 continuation recovery,
redirected `op >& cap.log` non-leakage, `set strict_errorhandling` recovery and
failure, unrecoverable OP, stepping-disabled OP, transient, DC sweep (single
flush), non-iterative `tran ... uic` `.ic`, and job-time `inp_evaluate_temper`
error reporting, long instance-name truncation marking (`... [truncated]`), and
multi-analysis deferral balance. Like `op_soundness.patch`, this patch changes
the simulator binary, so every simulation reruns; not upstreamed.

[`huge_val.patch`](huge_val.patch) defines `HUGE` as `HUGE_VAL` (`+inf`)
unconditionally in `src/include/ngspice/ngspice.h` so macOS matches Linux glibc.
`ngspice.h` includes `<math.h>` before its
`#ifndef HUGE / #define HUGE HUGE_VAL` fallback. On Linux (glibc with
`-std=gnu11`), `<math.h>` leaves `HUGE` undefined and `HUGE` becomes `HUGE_VAL`;
on macOS, `<math.h>` defines `#define HUGE MAXFLOAT` (`3.40282347e+38F`),
skipping the fallback. Because `PTeval` (`src/spicelib/parser/ifeval.c`) detects
math overflows with `if (*res == HUGE)` while `<math.h>` functions (`pow`,
`sinh`, `cosh`) return `HUGE_VAL` (`+inf`), macOS builds silently let
`pow`/`^`/`sinh` overflows pass as `+inf` instead of `E_PARMVAL` (breaking
`ifeval_discarded_errors_test` on macOS) and falsely rejected any finite
B-source intermediate equal to `MAXFLOAT`. Every `HUGE` caller in ngspice
includes `ngspice/ngspice.h` before any use of `HUGE`.
[`huge_val_test`](huge_val_test.py) fails without the patch on macOS; Linux
behavior is unchanged, while macOS simulator binaries change and rerun cached
simulations; not upstreamed.

[`keep_lines.patch`](keep_lines.patch) lets the card reader (below) keep, of
each card, the lines that it was made of, each with its file and its number, and
changes only the reader's bookkeeping, inside `#ifdef INP_KEEP_LINES`, which the
reader alone defines: built without it, as the simulator is, `inpcom.c` compiles
to the same object, and the target's and the exec configuration's ngspice
binaries were the same, to the byte, with the patch and without it (2026-11-10),
so that no simulation reruns for it. ngspice joins each card's continuation
lines to it and frees them (`inp_stitch_continuation_lines`); with
`INP_KEEP_LINES` it hands each to the reader as it joins it, and tells it when
an included file's cards are in the deck, after which it may drop the lines of
all but their last. It marks the two comments that it puts around an include's
cards, with a `compmod` of -1, which no step of the reader's reading reads. It
also fixes four line numbers that ngspice gets wrong, which only its messages
read: the last card of each included file takes 1; each card of a library that
`.lib` loads takes its index among the library's cards (GF180MCU's
`.lib nfet_03v3_t`, on line 693 of sm141064.spice, comes out as 669); every line
after a `.hdl` or `.biaschk` line takes one less for each; and the comment that
marks an include takes the file and line of the card before it. The reader reads
its deck as a file that a deck includes, which loads no library, so the second
serves a reading of a deck at its own depth alone, which no reader of Ledare's
does. They would make good upstream reports; not reported.

## The card reader

`@ngspice//:cards` ([`cards.c`](cards.c)) is ngspice's own reader of a deck's
cards, which Ledare's copies of the PDKs' models and its extraction of their
model bins read the PDKs' model text with
(ledare/toolbox/ngspice/models/model_cards.py), so that what they edit and read
is what ngspice reads, rather than an imitation of its reading:

```bash
cards [--ngbehavior=<mode>] [--file=<path>]... [--kind=<prefix>]... <deck> <output>
```

It reads `<deck>` as ngspice reads a file that a deck includes: `inp_read`, at a
call depth of 1, then `utf8_syntax_check` and `inp_check_syntax`, as
`inp_readall` does before it rewrites a deck. So it reads each include where its
line stands, strips end-of-line comments, joins continuation lines, and leaves a
`.lib` reference a card, which ngspice expands only in a deck's own reading; it
runs none of the rewrites that follow (`params:`, braces, `.func`, the unused
subcircuits and models commented out), and keeps every card. It writes them to
`<output>` as `Cards` ([`cards.proto`](cards.proto)), by an encoder of its own,
protobuf's wire format of three messages, whose output `cards_test` holds to
protobuf's: each card's text, each of its lines with its file, its number and
what ngspice kept of it, and whether it is one of the two comments around an
include's cards. `--file` chooses the cards that hold a line of the files that
it names, which keeps, of a library read with every file that its sections
include, the library's own cards' lines alone (SKY130's sky130.lib.spice takes
370 MB, where ngspice's own reading takes 340); `--kind` the cards whose text
begins with one of the prefixes, case aside.

`inp_readall` itself can't be the entry: without `comfile` it runs every
rewrite, and with it, it reads the deck as a command file, in which an
end-of-line "$" is a comment only before a blank, and expands no `.lib`
reference. Nor can `listing`, which gives no card its file, numbers lines across
the deck, shows the rewrites, and drops what no circuit uses.

It uses ngspice's internals: it includes `src/frontend/inpcom.c` as text, to
call its static reading steps, and reads `struct card`. It links the rest of
libngspice, whose own `inpcom` object the linker leaves out, as the reader's
object defines every symbol of it; linking libngspice whole (`alwayslink`, or as
a whole archive) would define them twice, and fail the link, and `cards_test`
holds the binary to one `inp_read`. Of ngspice's executable it links `main.c`,
`conf.c` and `ngspice.c`, with `main` renamed, for the globals that libngspice
reads, and it starts the front end as ngspice's `main` does (`SIMinit`), which
setting `ngbehavior` needs. So a new release can break it in ways that no
compiler sees: see "Bumping the version".

Its tests: `cards_test` (its lines and their numbers, include forms, comments,
control characters, options, encoding, the link), `cards_ngspice_test` (its
cards of nine forms of an include against what ngspice simulates) and
`cards_pdks_test` (every model file of the pinned PDKs, each line of each card
its file's own).

## Bumping the version

01. Update the `ngspice` archive in `MODULE.bazel` (both URLs and `sha256`) and
    `VERSION` in `ngspice.BUILD.bazel`, and check whether each patch under
    [Patches](#patches) still applies, or the release has the fix.
02. Compare `configure.ac` and the `Makefile.am` files with the previous
    release: a new check belongs in the `autoconf` target, a newly optional
    source file in the `exclude` list of `libngspice`.
03. Compare `scripts/spinit` against `src/spinit.in` in case the list of code
    models changed.
04. Run ngspice's own decks under `tests/` through the new build and through an
    autotools build of the same release, and compare the output. For ngspice 47
    all 114 are identical.
05. Check that `keep_lines.patch` still applies, then rebuild the card reader
    and run its tests, `bazel test //third_party/ngspice/...`: `inpcom.c`'s
    reading steps, `struct card` and the globals that `cards.c` sets may have
    changed with no compiler's error. Check too that the simulator's binaries
    are the same with the patch and without it (build `@ngspice//:ngspice` and
    an exec-configuration user of it, as an `ngspice_sim`, each way, and compare
    them), so that the patch reruns no simulation; and that ngspice still gets
    the four line numbers wrong without it, or drop the fixes it no longer
    needs.
06. Run `//third_party/ngspice:show_exact_test`. A release that changes `show`'s
    default output fails it: check the difference against an unpatched build of
    the release, and that Ledare's read-back still parses `show_exact`'s output
    (ledare/spec/runner/readback.rs, `shown`), before updating its `_DEFAULT`.
07. Check whether the release still enables `OPtran` in `init.c`/`cktop.c`
    (keeping `OPtran` disabled in this build and `com_optran` rejecting non-zero
    step size with stock storage semantics), checks for entry-less equations
    after setup in `cktsetup.c` (and whether KLU `NodeCollapsing` still mis-maps
    empty columns), checks `!isfinite` in `NIconvTest` (`niconv.c`), or still
    assigns `gminstart` to `CKTdiagGmin` on exit from `gillespie_src` in
    `cktop.c`; drop any hunks it no longer needs from `op_soundness.patch`, and
    run `//third_party/ngspice:op_soundness_test`.
08. Check that `klu_refine.patch` still applies cleanly on top of
    `op_soundness.patch` (especially `cktdefs.h`, `cktload.c`, `niiter.c`,
    `niconv.c`, and all 12 patched in-scope DC device loaders: `asrc`,
    `bsim4v5`, `bsim4v6`, `cap`, `cccs`, `ccvs`, `dio`, `ind`, `res`, `vccs`,
    `vcvs`, `vsrc`), verify `niklurefine.c` is included in `ngspice.BUILD.bazel`
    or its glob, and run `//third_party/ngspice:klu_refine_sources_test` (which
    fails if an upstream edit adds a matrix write that names a pointer field in
    an in-scope DC loader), `//third_party/ngspice:klu_refine_test`,
    `//third_party/ngspice:klu_refine_pdk_cards_test`, and
    `//ledare/pdk:klu_refine_lowering_test`.
09. Check whether `ft_numparse` (`src/frontend/parser/numparse.c`) still
    converts to `int` before checking the range; drop `numparse_int_range.patch`
    if the release fixes it, and run
    `//third_party/ngspice:numparse_int_range_test`.
10. Check that `klu_refactor_rgrowth.patch` still applies cleanly on top of
    `klu_refine.patch` (`src/include/ngspice/klu.h`,
    `src/include/ngspice/smpdefs.h`, `src/maths/KLU/klusmp.c`,
    `src/maths/sparse/spsmp.c`, `src/maths/ni/niiter.c`,
    `src/spicelib/analysis/tfanal.c`), check whether upstream added pivot-growth
    checking after `klu_refactor` (or new `SMPsolve` callers), and run
    `//third_party/ngspice:klu_refactor_rgrowth_test`.
11. Check that `ifeval_discarded_errors.patch` still applies cleanly
    (`src/include/ngspice/inpptree.h`, `src/spicelib/parser/ifeval.c`,
    `src/spicelib/devices/asrc/asrcload.c`, `src/maths/ni/niiter.c`,
    `src/spicelib/analysis/{cktop.c,dctran.c,dctrcurv.c,cktdojob.c}`,
    `src/xspice/evt/evtop.c`, `src/frontend/signal_handler.c`), check whether
    upstream added new `IFeval` or `NIiter` call sites or changed `PTeval`'s
    `stderr` error reporting, and run
    `//third_party/ngspice:ifeval_discarded_errors_test`.
12. Check that `klu_btf_mna_matching.patch` still applies cleanly on top of
    `klu_refactor_rgrowth.patch` (`src/maths/KLU/btf_maxtrans.c`,
    `src/maths/KLU/klusmp.c`), check whether the release's KLU or BTF now
    matches zero-diagonal columns as an MNA preorder does, and run
    `//third_party/ngspice:klu_btf_mna_matching_test`.
13. Check whether `src/include/ngspice/ngspice.h` still guards
    `#define HUGE HUGE_VAL` with `#ifndef HUGE` after `#include <math.h>`; drop
    `huge_val.patch` only if upstream defines `HUGE` as `HUGE_VAL`
    unconditionally (or removes `HUGE` from both producers such as `ptfuncs.c`
    and consumers such as `ifeval.c`), and run
    `//third_party/ngspice:huge_val_test` and
    `//third_party/ngspice:ifeval_discarded_errors_test`.
