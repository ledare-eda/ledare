# Spike: hermetic EDA tools in Bazel via conda packages

Can Bazel fetch and run the open source analog IC toolchain (ngspice, Magic,
netgen) and the sky130 PDK hermetically, **without** Docker or any other
container runtime, and without building the tools from source?

**Result on Linux x86-64: yes.** `bazel test //...` fetches everything, runs
simulation, DRC, extraction and LVS, and passes inside Bazel's Linux sandbox.

## How it works

* `third_party/eda/eda.env.json` lists conda channels, package specs and
  platforms. `bazel run //tools/conda:update_lock -- third_party/eda/eda.env.json third_party/eda/eda.lock.json`
  solves it with micromamba and writes `eda.lock.json`: every package, per
  platform, with URL and sha256. Solving only happens here, never during a
  build.
* `tools/conda/conda.bzl` has a module extension and a repository rule,
  `conda_env`. It:
  1. Downloads every locked package with `rctx.download` (sha256-pinned, so
     the downloads go into Bazel's repository cache).
  2. Downloads a pinned static micromamba binary and uses it **offline** to
     install the packages from local files. micromamba only does the conda
     installation work: extraction, prefix rewriting, post-link scripts.
  3. Generates `sh_binary` wrappers (`@eda//:ngspice`, `@eda//:magic`,
     `@eda//:netgen`).
* `tools/pdk/ciel.bzl` fetches a pinned ciel build of sky130 (the `common` and
  `sky130_fd_pr` archives, merged into one tree) and exposes `sky130A` as a
  filegroup plus a `PDK_ROOT` marker file.

Tools come from conda-forge (ngspice 41, Magic 8.3.678) and litex-hub (netgen
LVS 1.5.272). conda-forge's `netgen` package is the NGSolve mesher, not the LVS
tool.

## Design decisions

* **The conda environment is used by absolute path.** Conda installs are not
  relocatable, since the install prefix is baked into binaries and scripts.
  The env is therefore not a Bazel input (it has about 7,000 files). Instead,
  each wrapper depends on `env_digest.txt`, which contains the lockfile and
  the micromamba version. Changing the lockfile reruns dependent tests, which
  was verified.
* **The PDK is a normal Bazel input** (runfiles), because it's plain,
  relocatable data. Tests derive `PDK_ROOT` from the marker file.
* The lockfile and micromamba pin are keyed by conda platform (`linux-64`,
  `osx-arm64`, ...) so that other platforms can be added.

## Measurements (Linux x86-64, Ubuntu 22.04)

| Scenario | Wall time |
|---|---|
| Fully cold: empty repository cache, no disk cache, `clean --expunge` | 40 s (222 MB download; includes the tests) |
| After `clean --expunge` with warm repository cache | ~10 s |
| `ngspice_sky130_inverter_test` alone | 11 s, almost all of it parsing the sky130 model library |

The installed environment is 236 MB. The only host dependencies are glibc
and the dynamic loader, which is inherent to conda packages.

## Tests

| Test | What it checks |
|---|---|
| `ngspice_rc_test` | ngspice runs, resistive divider operating point |
| `ngspice_sky130_inverter_test` | sky130 device models load; inverter DC transfer is correct |
| `magic_drc_test` | Magic loads the sky130 tech file; a clean layout has 0 DRC errors and a 0.1 µm metal1 wire is flagged |
| `magic_netgen_lvs_test` | Magic's sky130 device generator makes an nfet, it extracts to SPICE, and netgen LVS matches w=1 and reports property errors for w=2 |

netgen exits 0 even when LVS fails, so the test inspects its report.

## Known limitations

* **No remote execution, and no cross-machine sharing of test results.** The
  wrappers contain the absolute path of the env inside the output base, which
  differs per machine and user. Local sandboxed execution and the local disk
  cache work fine.
* **The lock tool uses the host's `python3`.** This is only the
  developer-facing lockfile updater, not the build.
* **litex-hub stopped publishing builds in Feb 2024**, so netgen is from then.
  Magic and ngspice come from conda-forge, which is maintained (Magic is from
  Aug 2026; ngspice 41 is from 2024).
* **Not covered:** KLayout (probably via the `klayout` pip wheel), Xyce and
  OpenVAF (not packaged in either channel).
* ngspice + sky130 model loading is slow (~11 s per run). The PDK's
  recommended `.spiceinit` settings may help; not investigated.

## Notes for porting to macOS (Apple Silicon)

**Decision (2026-10-13): Linux only for now**, since the tools have no native
osx-arm64 builds. The notes below are kept for if this is revisited.

* **None of ngspice, Magic or netgen-LVS has an `osx-arm64` build** on
  conda-forge or litex-hub (checked 2026-10-13):
  * conda-forge `ngspice`: linux-64, osx-64, win-64
  * conda-forge `magic`: linux-64, linux-aarch64, linux-ppc64le
  * litex-hub `magic` and `netgen`: linux-64, osx-64
* Options: use `osx-64` builds under Rosetta 2 (Magic and netgen would then
  come from litex-hub's 2024 builds); build the tools from source for
  osx-arm64; or use another package source.
* To add a platform: add the micromamba sha256 to `_MICROMAMBA` in
  `tools/conda/conda.bzl`, add the platform to `eda.env.json`, and rerun the
  lock tool. If conda-forge only has osx-64 builds, the lock entry for an
  Apple Silicon host must say `osx-64`. `_conda_platform` currently maps
  macOS arm64 to `osx-arm64`, so that mapping needs a way to be overridden.
  Solving for macOS on a Linux host may require `CONDA_OVERRIDE_OSX`.
* Magic under `-dnull` doesn't need a display, so XQuartz should not be
  required for the tests.
