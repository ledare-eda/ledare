<!--
SPDX-FileCopyrightText: Lumiary AB
SPDX-License-Identifier: Apache-2.0
-->

# netgen LVS under Bazel

`//tools/netgen` builds [R. Timothy Edwards' LVS netgen][upstream] 1.5.330 from
tag `1.5.330`, commit `9d93e4169a43132985be04dcc6ec0d2b4097d937`, pinned with
its archive's SHA-256 in `MODULE.bazel`. The native-build migration retained the
previous binary package's 1.5.272 source revision; this source upgrade is a
separate commit so that its LVS behavior changes can be reviewed independently.

[Changes since 1.5.272][changes] include property-combination and
pin-permutation corrections, SPICE and Verilog parser fixes, crash fixes, and
hierarchical parameter elaboration. The last resolves parameters passed through
subcircuits, creating distinct cell variants where instances have different
parameter sets. The release also adds Tcl-only configuration, runtime relocation
and `--version` support. These are upstream changes; no local source patch is
used.

[`netgen.BUILD.bazel`](netgen.BUILD.bazel) follows the source lists of
`base/Makefile` and `tcltk/Makefile`, using native Bazel C actions and the
pinned C toolchain. No configure, make, host EDA installation or GUI libraries
are needed. As in upstream's Tcl-only configuration, `netgenexec.c` uses
`Tcl_Init` and `Tcl_Main`; `tclnetgen.c` includes only `tcl.h`. The source list
includes `base/elaborate.c`, introduced in 1.5.330.

- `netgenexec` links the existing pinned `@tcl` static library.
- `tclnetgen.so` links `@tcl//:tclstub`, with `USE_TCL_STUBS`, as upstream's Tcl
  extension does.
- [`netgen_config.h.in`](netgen_config.h.in) supplies the build choices that
  upstream passes as compiler definitions. None of its platform-probe results
  are read by these sources, so no configure checks need duplicating. The
  startup banner uses the source commit instead of the wall clock date.
- The K&R C sources compile as GNU C89, without changing the upstream code.

The launcher and its runtime use the same runfiles pattern as Magic. Its
`CAD_ROOT` contains the compiled interpreter, extension and generated
`netgen.tcl`; `TCL_LIBRARY` names `@tcl//:library`. Upstream's interpreter sets
the Tcl `CAD_ROOT` variable, and its startup script loads the extension there,
including when the path contains spaces. Only the template's `TCL_DIR` and
`SHDLIB_EXT` install tokens are substituted; its commands and path selection are
unchanged. Compiled install paths name `/nonexistent/...`. The launcher passes
the script explicitly, so it supports batch commands, and Tcl exits after the
command:

```sh
bazel run //tools/netgen -- -batch lvs 'layout.spice top' 'reference.spice top' setup.tcl lvs.out
```

netgen exits zero even when LVS fails; callers must inspect the report.
`//tools/netgen:netgen_lvs_test` checks clean, property-mismatch and
connectivity-mismatch reports without a PDK, as well as hierarchical parameter
overrides against explicit device sizes, a wrong override, and `--version`. It
copies the runtime to a path containing spaces, removes host tools from `PATH`,
tests both runfiles lookup methods and checks relative arguments as used by
`bazel run`. `//tools/eda/tests:magic_netgen_lvs_test` additionally checks an
extracted SKY130 transistor against matching and mismatching references;
Ledare's tests cover both PDKs.

This removes a binary-package platform restriction; the repository's other
toolchains still determine which host platforms can build the whole project.

[changes]: https://github.com/RTimothyEdwards/netgen/compare/178af5f493e628427db53a1233c0719b1e322a7a...9d93e4169a43132985be04dcc6ec0d2b4097d937
[upstream]: https://github.com/RTimothyEdwards/netgen/tree/9d93e4169a43132985be04dcc6ec0d2b4097d937
