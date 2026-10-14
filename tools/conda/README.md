# Conda environments under Bazel

Magic and netgen are fetched as pinned conda packages and installed without a
container runtime. (ngspice is built from source instead; see
[tools/ngspice](../ngspice/README.md).)

## How it works

* `third_party/eda/eda.env.json` lists conda channels, package specs and
  platforms. To re-solve it and write the lockfile:

  ```sh
  bazel run //tools/conda:update_lock -- third_party/eda/eda.env.json third_party/eda/eda.lock.json
  ```

  Solving only happens here, never during a build.
* `conda.bzl` has a module extension and a repository rule, `conda_env`. It:
  1. Downloads every locked package with `rctx.download`, pinned by sha256, so
     the downloads go into Bazel's repository cache.
  2. Downloads a pinned micromamba binary and uses it **offline** to install
     the packages from those files. micromamba only does the conda-specific
     work: extraction, prefix rewriting, post-link scripts.
  3. Relocates the environment (see below).
  4. Generates `sh_binary` wrappers, e.g. `@eda//:magic` and `@eda//:netgen`.

The spec and lockfile are JSON because repository rules can only parse JSON.
Their schema is `conda_lock.proto`; `conda_lock_test` checks that they follow
it.

## The environment is relocated

Conda writes the absolute path of the install location (inside Bazel's output
base, so different per machine and user) into scripts and binaries. After
installing, `conda.bzl` replaces it everywhere in the environment:

* shell scripts get `${EDA_PREFIX:?}`, Tcl `$::env(EDA_PREFIX)`, Python
  `os.environ["EDA_PREFIX"]`;
* binaries and other text files get `/nonexistent-conda-prefix`, so that a use
  of it fails. In a binary the string keeps its length and is padded with
  NULs, the way conda itself writes the prefix.

It also removes what only builds against the packages or documents them
(`include/`, static libraries, pkg-config files, docs, man pages,
`conda-meta/`), and terminfo, which libtinfo can't find anymore.

The environment is then the same on every machine, and is an ordinary Bazel
input: `@eda//:env` is a filegroup over it, and each wrapper finds it in its
runfiles and exports `EDA_PREFIX` (`<NAME>_PREFIX` for an environment
`<name>`). Actions that use the tools can run remotely and share a cache.

A path compiled into a binary can't refer to anything at runtime. Where it
matters, the tool takes it from an environment variable the wrapper sets,
configured in `MODULE.bazel`:

* `CAD_ROOT`: where Magic and netgen find their Tcl scripts, and Magic its
  `sys` files.
* `TCL_LIBRARY`: Tcl's script library.
* netgenexec reads its startup script, `netgen.tcl`, from a compiled-in path
  and has no variable to override it, so the netgen wrapper passes it on the
  command line instead of using netgen's own launcher. Tcl then exits after
  `netgen.tcl` instead of reading commands from stdin, so only `netgen -batch`
  works.

Everything else compiled in (fontconfig, glib, X11 and terminfo paths) is only
used by the GUI. Packages can add new compiled-in paths when they are updated;
the tests of the tools catch those that matter.

## Notes

* Magic comes from conda-forge, netgen (the LVS tool) from litex-hub, which
  stopped publishing builds in Feb 2024. conda-forge's `netgen` package is the
  NGSolve mesher, not the LVS tool.
* The host (or remote worker) must provide glibc and the dynamic loader, and
  `/bin/sh`, `bash`, `uname` and `cut` for the launchers. The cache key doesn't
  include them, the same as with typical Bazel C++ toolchains.
* Linux x86-64 only: neither channel has macOS arm64 builds of Magic or netgen
  (checked 2026-10-13). There are macOS x86-64 builds on litex-hub.
* netgen exits 0 even when LVS fails; inspect its report.
* The lock tool runs the host's `python3`. It is only the developer-facing
  updater, not part of the build.

Tests for the tools and PDKs are in [third_party/eda/tests](../../third_party/eda/tests).
