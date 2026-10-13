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
  3. Generates `sh_binary` wrappers, e.g. `@eda//:magic` and `@eda//:netgen`.

The spec and lockfile are JSON because repository rules can only parse JSON.
Their schema is `conda_lock.proto`; `conda_lock_test` checks that they follow
it.

## The environment is used by absolute path

Conda installs are not relocatable: the install prefix is baked into scripts.
The environment is therefore not a Bazel input (it has thousands of files);
each wrapper calls the tool by absolute path and depends on `env_digest.txt`,
which contains the lockfile and the micromamba version. Changing the lockfile
reruns everything that uses the tools.

This rules out remote execution and cross-machine caching for actions that use
these tools; [TODO_RELOCATABLE_ENV.md](../../TODO_RELOCATABLE_ENV.md) describes
how to fix that.

## Notes

* Magic comes from conda-forge, netgen (the LVS tool) from litex-hub, which
  stopped publishing builds in Feb 2024. conda-forge's `netgen` package is the
  NGSolve mesher, not the LVS tool.
* The only host dependencies are glibc and the dynamic loader.
* Linux x86-64 only: neither channel has macOS arm64 builds of Magic or netgen
  (checked 2026-10-13). There are macOS x86-64 builds on litex-hub.
* netgen exits 0 even when LVS fails; inspect its report.
* The lock tool runs the host's `python3`. It is only the developer-facing
  updater, not part of the build.

Tests for the tools and PDKs are in [third_party/eda/tests](../../third_party/eda/tests).
