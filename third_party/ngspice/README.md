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

[`op_shunt_and_ncdump.patch`](op_shunt_and_ncdump.patch) fixes six
operating-point soundness and diagnostic issues in ngspice 47:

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
  `E_SINGULAR` and an `Error:` naming each missing node. Every non-ground
  equation in `ckt->CKTnodes` is checked — voltage or current, netlist-named or
  device-internal, with no name-based or origin-based exemption: a `#` name
  exemption can be bypassed by user node names such as `bad#foo`, no built-in
  device in this build produces a legitimately entry-less internal node (VBIC's
  `dt` is a netlist terminal, and the only built-in `CKTmkVolt` node that can
  lack entries is `BSIM3SOI-FD`'s `m1#Body` when `rbody > 0` with `e = 0` and
  `b = 0`, an upstream missing-`B3SOIFDBbPtr` bug that fails as singular
  whenever `e != 0` or `b != 0`), and exempting any entry-less internal node
  still triggers KLU's `NodeCollapsing` bug and corrupts healthy circuit nodes.
  Pure-digital XSPICE circuits store event nodes outside `ckt->CKTnodes`, so
  they have no non-ground analog equations and pass untouched.
- **Non-finite iterate rejection (`src/maths/ni/niconv.c`)**: `NIconvTest`
  previously checked only `isnan(new)`, letting `±inf` pass because
  `fabs(inf - old) > inf` is false. It now rejects
  `!isfinite(new) || !isfinite(old)`, sets `CKTtroubleNode`, and returns `1`.
- **Source-stepping diagonal shunt leak (`src/spicelib/analysis/cktop.c`)**:
  `gillespie_src` ended with `ckt->CKTdiagGmin = ckt->CKTgmin = gminstart;`,
  where `dynamic_gmin`, `spice3_gmin` and `gillespie_src`'s own initial gmin
  stepping all restore `CKTdiagGmin` to `CKTgshunt` (0 by default). Because the
  matrix loaders add `CKTdiagGmin` to the matrix diagonals that exist and
  nothing resets it, any source-stepped operating point left a `gmin` shunt
  (`1e-12` S by default) to ground on every node with a diagonal entry for the
  rest of that job (a `tran` after its own source-stepped operating point, or
  later points of a `dc` sweep) and for every later analysis in the session
  until some gmin-stepping run happened to reset it: a 1 V source across two 100
  GΩ resistors reads 0.5 V before source stepping and 0.47619 V in a following
  plain `op` and during a `tran` whose own operating point was source-stepped.
  The patch restores `CKTgmin` to `gminstart` and `CKTdiagGmin` to `CKTgshunt`
  in `gillespie_src`. `CKTdoJob` is intentionally not touched: `CKTdoJob`
  already copies `TSKgshunt` into `CKTgshunt` (leaving `CKTdiagGmin` at `0` for
  the initial direct solve), so copying `TSKgshunt` into `CKTdiagGmin` there
  would add a diagonal shunt to the first direct solve and change a 1 mA / 1 kΩ
  circuit with `.options gshunt=0.001` from 1 V to 0.5 V.
- **Direct-solve node table (`src/spicelib/analysis/cktop.c`,
  `src/spicelib/analysis/cktncdump.c`, `src/include/ngspice/cktdefs.h`)**: when
  the first direct `NIiter` call ends at the iteration limit
  (`converged == E_ITERLIM`, so both `CKTrhs` and `CKTrhsOld` hold valid
  `SMPsolve` iterates rather than a stamped right-hand side left by a load or
  factorisation failure), `CKTop` snapshots `CKTrhs` and `CKTrhsOld`, frees the
  snapshots on every exit, and if the whole operating point fails prints a
  `Direct Solve Node Voltages` table via `CKTncDumpDirect` (in the same column
  order and star rules as `CKTncDump`, and starring non-finite values in both
  tables) before returning or exiting on `ft_stricterror`. No direct-solve table
  is printed when the operating point succeeds, when `noopiter` skips direct
  Newton, or when direct `NIiter` fails before solving (such as `E_SINGULAR`).
- **Failing `dc` sweep node table (`src/spicelib/analysis/dctrcurv.c`)**:
  `DCtrCurv` returned directly when an operating point failed to converge,
  whereas `dcop.c`, `dctran.c`, `acan.c` and `noisean.c` print
  `Last Node Voltages` via `CKTncDump`; the patch prints `DC solution failed -`
  and calls `CKTncDump` before returning on any operating-point failure in
  `DCtrCurv`.

Unlike `keep_lines.patch`, this patch changes the simulator binary, so every
simulation reruns. Upstream ngspice's `master` is the ngspice-47 tag and its
development branch `pre-master-48` at `6af3a7d08` (2026-12-02) has a
byte-identical `cktop.c` with these behaviours unchanged (checked 2026-12-03); a
community fork (`Ngspice_OpenVAF_Enhancements`, Enhancement-734) carries the
same `gillespie_src` fix, which upstream has not picked up: not reported.

[`klu_refactor_singleton.patch`](klu_refactor_singleton.patch) fixes a
singularity check omitted from both singleton (`nk == 1`, unscaled and scaled)
branches of `KLU_refactor` in `src/maths/KLU/klu_refactor.c` (SuiteSparse 3.7.0,
`Copyright 2004-2009 University of Florida` and `Tim Davis`,
`LGPL-2.1-or-later`; see SuiteSparse 3.7.0 `KLU/README.txt` and
[ngspice-COPYING.txt](../licenses/ngspice-COPYING.txt); kept in its own patch
file separate from the `BSD-3-Clause` ngspice core patch). Both `nk > 1` blocks
in `klu_refactor.c` and `KLU_factor`'s singleton branch check `IS_ZERO (s)` and
flag `KLU_SINGULAR` (`numerical_rank`, `singular_col`, and early `FALSE` return
under `halt_if_singular`), whereas `KLU_refactor`'s singleton branches wrote
`Udiag [k1] = s` unchecked, allowing a singular 1×1 BTF block (such as a single
floating node driven by a current source with a capacitor to ground) to divide
by zero in `KLU_solve` and return `inf`. Upstream ngspice's `pre-master-48` at
`6af3a7d08` (which bundles SuiteSparse 7.14.1) also returns `inf` with status 0
on the same one-node KLU circuit: not fixed upstream, not reported.

[`op_shunt_and_ncdump_test`](op_shunt_and_ncdump_test.py) regresses both
`op_shunt_and_ncdump.patch` and `klu_refactor_singleton.patch` (no-`OPtran`
behaviour, non-zero `optran` error, two-circuit and `mc_source` storage
semantics, SPARSE/KLU parity across the entry-less and no-DC battery,
`NIconvTest` rejecting `+inf` on SPARSE and KLU, KLU 1-node singularity
detection, cross-job and within-job source-stepping shunt checks,
`.options gshunt` first-direct-solve preservation, `Direct Solve Node Voltages`
on `E_ITERLIM` only vs `Last Node Voltages`, and failing `dc` sweep node
tables).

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
model bins read the PDKs' model text with (ledare/pdk/model_cards.py), so that
what they edit and read is what ngspice reads, rather than an imitation of its
reading:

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

1. Update the `ngspice` archive in `MODULE.bazel` (both URLs and `sha256`) and
   `VERSION` in `ngspice.BUILD.bazel`, and check whether each patch under
   [Patches](#patches) still applies, or the release has the fix.
2. Compare `configure.ac` and the `Makefile.am` files with the previous release:
   a new check belongs in the `autoconf` target, a newly optional source file in
   the `exclude` list of `libngspice`.
3. Compare `scripts/spinit` against `src/spinit.in` in case the list of code
   models changed.
4. Run ngspice's own decks under `tests/` through the new build and through an
   autotools build of the same release, and compare the output. For ngspice 47
   all 114 are identical.
5. Check that `keep_lines.patch` still applies, then rebuild the card reader and
   run its tests, `bazel test //third_party/ngspice/...`: `inpcom.c`'s reading
   steps, `struct card` and the globals that `cards.c` sets may have changed
   with no compiler's error. Check too that the simulator's binaries are the
   same with the patch and without it (build `@ngspice//:ngspice` and an
   exec-configuration user of it, as an `ngspice_sim`, each way, and compare
   them), so that the patch reruns no simulation; and that ngspice still gets
   the four line numbers wrong without it, or drop the fixes it no longer needs.
6. Run `//third_party/ngspice:show_exact_test`. A release that changes `show`'s
   default output fails it: check the difference against an unpatched build of
   the release, and that Ledare's read-back still parses `show_exact`'s output
   (ledare/spec/runner/readback.rs, `shown`), before updating its `_DEFAULT`.
7. Check whether the release still enables `OPtran` in `init.c`/`cktop.c`
   (keeping `OPtran` disabled in this build and `com_optran` rejecting non-zero
   step size with stock storage semantics), checks for entry-less nodes after
   setup in `cktsetup.c` (and whether KLU `NodeCollapsing` still mis-maps empty
   columns), checks `!isfinite` in `NIconvTest` (`niconv.c`), fixes
   `gillespie_src`'s `CKTdiagGmin` restore in `cktop.c`, snapshots direct-solve
   iterates on `E_ITERLIM` in `CKTop`, calls `CKTncDump` on operating-point
   failure in `dctrcurv.c`, or checks `IS_ZERO (s)` in `KLU_refactor`'s
   singleton branches (`klu_refactor.c`); drop any hunks it no longer needs from
   `op_shunt_and_ncdump.patch` and `klu_refactor_singleton.patch`, and run
   `//third_party/ngspice:op_shunt_and_ncdump_test`.
