<!--
SPDX-FileCopyrightText: Lumiary AB
SPDX-License-Identifier: Apache-2.0
-->

# Tcl under Bazel

Bazel builds [Tcl](https://www.tcl-lang.org/) 8.6 from its pinned source
release, for [Magic](../magic/README.md) and
[netgen](../../tools/netgen/README.md), which run in it. The Bazel Central
Registry has no Tcl.

The [overlay](tcl.BUILD.bazel) adapts compile probes from Tcl 8.6.18's
[`unix/tcl.m4`](https://github.com/tcltk/tcl/blob/core-8-6-18/unix/tcl.m4) and
[`unix/configure.in`](https://github.com/tcltk/tcl/blob/core-8-6-18/unix/configure.in).
The Tcl-derived portions use the
[upstream Tcl license](../licenses/Tcl-LICENSE.txt). Lumiary's integration code
uses Apache-2.0.

[`tcl.BUILD.bazel`](tcl.BUILD.bazel) builds the release tarball with Bazel's own
C rules, as `unix/configure --disable-shared` builds it on Linux:

- `@tcl` is the interpreter as a static library, threaded, with libtommath as
  bundled and zlib from its Bazel module. `@tcl//:tclstub` is the stub library
  that extensions built with `USE_TCL_STUBS` link, and `@tcl//:library` the
  script library.
- Tcl's configure passes its results as -D flags. Here `rules_cc_autoconf` runs
  its checks as compile actions against Bazel's C toolchain and renders them
  into `tcl_config.h`, from [`tcl_config.h.in`](tcl_config.h.in), which every
  source file includes first.
- The packages that the release bundles (itcl, sqlite, tdbc, thread) are left
  out.
- The paths compiled in for the script library name nothing that can exist, so a
  program must set `TCL_LIBRARY` to the directory of `@tcl//:library`'s
  `init.tcl`, as Magic's launcher does.

`:tclsh_test` runs the build's `tclsh` with the script library from its
runfiles.
