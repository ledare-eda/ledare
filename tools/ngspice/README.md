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

| Feature                         | State | Note                                                                      |
| ------------------------------- | ----- | ------------------------------------------------------------------------- |
| KLU solver                      | in    | `.options klu`, which Ledare's decks give; SPARSE remains the default     |
| XSPICE and its code models      | in    | `analog`, `digital`, `spice2poly`, `table`, `tlines`, `xtradev`, `xtraevt` |
| OSDI (compiled Verilog-A)       | in    | no models are loaded by default                                           |
| FFTW                            | in    | from the `fftw` module; `fft` then takes any length, not only powers of 2 |
| X11 plotting                    | out   | plots are written with `hardcopy` as SVG                                  |
| readline                        | out   | see below; only line editing at the interactive prompt is lost            |
| OpenMP                          | out   |                                                                           |
| CIDER, PSS, HDL co-simulation   | out   | off upstream too, or needing Icarus Verilog or GHDL                       |
| libsndfile, libsamplerate       | out   |                                                                           |

readline is in the Bazel Central Registry, but it depends on the registry's
ncurses, which copies the host's terminfo database into the build and defines a
global `trace()` that collides with ngspice's function of that name.

The compiler is the Clang pinned in `MODULE.bazel`, as for the rest of the
repository.

ngspice looks for its init file and its code models under an install prefix,
and a Bazel build has none. The launcher therefore points `SPICE_SCRIPTS` at
[`scripts/spinit`](scripts/spinit), which loads the code models from the
directory the launcher exports as `NGSPICE_CODEMODEL_DIR`.

## Bumping the version

1. Update the `ngspice` archive in `MODULE.bazel` (both URLs and `sha256`) and
   `VERSION` in `ngspice.BUILD.bazel`.
2. Compare `configure.ac` and the `Makefile.am` files with the previous
   release: a new check belongs in the `autoconf` target, a newly optional
   source file in the `exclude` list of `libngspice`.
3. Compare `scripts/spinit` against `src/spinit.in` in case the list of code
   models changed.
4. Run ngspice's own decks under `tests/` through the new build and through an
   autotools build of the same release, and compare the output. For ngspice 47
   all 114 are identical.
