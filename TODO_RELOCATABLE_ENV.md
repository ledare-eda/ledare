# TODO: make the conda environment relocatable (for RBE and remote caching)

The conda environment now only provides Magic and netgen; ngspice is built
from source by Bazel and is already relocatable. The ngspice items below are
obsolete but kept for reference.

Temporary task description; delete when done.

## Problem

Remote execution and cross-machine caching don't work today:

1. The tool wrappers contain the absolute path of the env inside the output
   base. That path differs per machine and user, so action keys differ.
2. The env is deliberately not a Bazel input, so remote workers never get it.

## Findings

A search of the installed env for its own install path found:

* **0 binary files** containing it. Libraries are found through `$ORIGIN`-relative
  rpaths.
* **140 text files**, nearly all irrelevant at runtime (pkg-config files,
  `*Config.sh`, docs, man pages).
* About 8 files that matter:
  * `bin/magic`, `bin/netgen`, `bin/ext2spice`, `bin/ext2sim` (shell launchers)
  * `lib/netgen/tcl/netgen.tcl` (`load <prefix>/lib/netgen/tcl/tclnetgen.so`)
  * `lib/netgen/python/lvs_manager.py`
  * `share/ngspice/scripts/spinit` (`codemodel <prefix>/lib/ngspice/*.cm`)
  * `etc/fonts/fonts.conf` (irrelevant when running headless)

## Plan

1. After installing, rewrite the install path in text files:
   * shell scripts: `${EDA_PREFIX}`
   * Tcl: `$::env(EDA_PREFIX)`
   * Python: `os.environ["EDA_PREFIX"]`
   * all other text files: a fixed, nonexistent placeholder path, so that
     unexpected uses fail loudly.
2. ngspice: the wrapper generates `spinit` at runtime into `$TMPDIR` and sets
   `SPICE_SCRIPTS` to point at it.
3. Make the env a real Bazel input: a filegroup over `env/**`, trimmed of
   `include/`, static libraries, docs, man pages and `conda-meta/`. Wrappers
   locate the env through runfiles and contain no absolute paths.
4. The wrapper exports `EDA_PREFIX` based on its runfiles location.

## Verification

* Determinism: install into two different output bases and compare the
  sha256 of every file. Watch for post-link scripts that write
  machine-specific files.
* Relocation: run the tests against a copy of the env at a different path
  with the original deleted. This simulates a remote worker.
* Measure the per-action cost of ~7,000 input files (Bazel's
  `--experimental_remote_merkle_tree_cache`, and worker-side materialization).

## Notes

* glibc still comes from the host or worker image. The remote cache key
  doesn't include it, the same as with typical Bazel C++ toolchains.
* The rewrite list depends on the packages. A package update can add new
  hard-coded paths; the tests should catch that.
* Rejected alternative: baking the tools into the RBE worker image at a fixed
  path. That means maintaining an image again, and local and remote setups
  would differ.
