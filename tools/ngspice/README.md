# ngspice under Bazel

Bazel builds [ngspice](https://ngspice.sourceforge.io/) from its pinned source
release, so a simulation does not depend on an ngspice installed on the host.

```bash
bazel run //tools/ngspice -- -b path/to/deck.cir
```

`//tools/ngspice` is a launcher around the build; relative paths on its command
line are taken from the directory `bazel run` was invoked in.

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

SKY130's cards, BSIM4 4.5 (`b4v5temp.c`), have the stress, so their fingers'
mobility now moves with their `sa` and `sb`: a core NMOS finger 1 µm long, near
threshold in the linear region, at 0.27 µm against 3 µm, moved by −9.8 % without
the patch, its threshold's term alone, and by −14.7 % with it, where BSIM4's
form, as Ledare's estimate of gf180mcuD's stress applies it, gives −14.8 %
(`//ic/ledare/pdk:stress_bsim4_test`, which fails without the patch). GF180MCU's
cards set the stress's coefficients to 0 and leave the well proximity off, so
their mobility is as before, and so is their mismatch, which multiplies it by
`mulu0`, as Ledare's estimate of their stress does in its copies of the models.
Upstream ngspice's master branch, whose BSIM4 is 4.8.3, has the old code
(2026-11-08), and no report of it was found on its bug tracker: not reported.

[`show_exact.patch`](show_exact.patch) lets `show` print each name whole and
each real value in 17 significant digits, which read back to the same double,
after `set show_exact`. `show` lists the instances of the circuit's state, each
with its model and the parameters that it is asked for, but cuts each device's
and model's name to 21 characters and prints each value in 6 significant digits,
so that no command of ngspice's lists every instance that it built, whole and
exact: `@<instance>[<parameter>]` and `print` are exact, but take names that
only such a listing would give. Ledare reads back what ngspice simulated of its
estimate of each finger's stress by it, every BSIM4 instance after each seed's
analyses (ic/ledare/sim/readback.py), so that the list comes from ngspice's
state rather than from Ledare's reading of the text. Without `show_exact`,
`show` and `showmod` print what they printed before, to the byte (nine forms of
them on four of Ledare's decks, 4.35 MB, were the same), and
[`show_exact_test`](show_exact_test.py), which fails without the patch, pins
`show`'s default output for its deck. It isn't upstream; it would make a good
upstream option of `show`'s.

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
5. Run `//tools/ngspice:show_exact_test`. A release that changes `show`'s
   default output fails it: check the difference against an unpatched build of
   the release, and that Ledare's read-back still parses `show_exact`'s output
   (ic/ledare/sim/readback.py, `shown`), before updating its `_DEFAULT`.
