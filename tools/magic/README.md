# Magic under Bazel

Bazel builds [Magic](http://opencircuitdesign.com/magic/) from its pinned
source release, 8.3.685, with Tcl from [`//tools/tcl`](../tcl/README.md). Ledare
uses it for DRC, extraction for LVS, and parasitic extraction
(`ic/ledare/layout/eda.py`).

```bash
bazel run //tools/magic -- -dnull -noconsole -rcfile path/to/pdk.magicrc script.tcl
```

`//tools/magic` is a launcher around the build; relative paths on its command
line are taken from the directory `bazel run` was invoked in.

`:magic_drc_test` runs SKY130's DRC on a clean and a dirty layout, and
`//third_party/eda/tests:magic_netgen_lvs_test` checks a layout against its
netlist with netgen.

## The build

[`magic.BUILD.bazel`](magic.BUILD.bazel) builds the release tarball with Bazel's
own C rules. Nothing runs Magic's `configure` or `make`, and no tool is taken
from the host's `PATH`.

It is the build of `configure --without-tk --without-x`: Tcl only, with no Tk,
X11, Cairo or OpenGL. Magic then has no graphics but its null device and runs
only in batch mode, with `-dnull`, which is all Ledare uses. (This is the
configuration of upstream's WebAssembly build.) What a GUI would need is a
large tree of X11 libraries.

- **Defines.** Magic's configure passes its results as -D flags. Here
  `rules_cc_autoconf` runs its checks as compile actions against Bazel's C
  toolchain and renders them into `magic_config.h`, from
  [`magic_config.h.in`](magic_config.h.in), which every source file includes
  first. The modules are configure's defaults: CIF, Calma (GDS), LEF/DEF,
  plotting and the routers are in.
- **Sources.** Every module is compiled into one library and linked into
  `tclmagic.so`, as upstream does. `net2ir`, a program of its own, is left
  out.
- **Generated files.** `database/database.h` is written by upstream's
  `scripts/makedbh` and `minimum.tech` by `scripts/preproc.py`, both Python,
  run as `py_binary`s; `magic.tcl` is a template with the version substituted.
- **Tcl.** `tclmagic.so` is built with Tcl's stubs, as upstream builds it, so
  it links only Tcl's stub library and finds Tcl in the interpreter that
  loads it. That interpreter is `magicdnull`, a tclsh with `magic.tcl` in
  place of `~/.tclshrc`, linked with the static Tcl.
- **No build date.** `magic --version` says "Compiled on built by Bazel", so
  that the binary is the same from one build to the next.

## Patches

[`extresist_capacitance.patch`](extresist_capacitance.patch) makes resistance
extraction (`extresist`, which `extract do resistance` runs) keep each net's
capacitance. Unpatched, it spreads a net's coupling capacitance over its
resistor network as capacitance to substrate and leaves out the net's own
capacitance to substrate; nets that their network replaces lose their
capacitance, and labelled nets get their coupling twice (see "Each net keeps
the capacitance Magic extracts for it" in
[decisions.md](../../ic/ledare/docs/decisions.md)). With the patch:

- the network's nodes share the net's capacitance to substrate, by area;
- a net that keeps its node has its lumped capacitance to substrate taken off
  with an `adjust` line in the `.res.ext` file, which ext2spice now reads;
- the coupling capacitances of a net that its network replaces are written
  again from the network's largest node;
- `rnode` capacitances are written in the units they were read in, rather than
  divided by the extraction style's `cscale` a second time (the open PDKs'
  `cscale` is 1).

The network's RC delay, which decides whether a net gets one, still counts
coupling as if it were to substrate. `//ic/ledare/layout:check_test_*` checks
that every net has the same capacitances with its resistor network as
without.

[`deterministic_extraction.patch`](deterministic_extraction.patch) makes
extraction write the same files from the same layout in every run (upstream
issue [#538](https://github.com/RTimothyEdwards/magic/issues/538)). Some of
Magic's hash tables are keyed by where things are in memory, which address
space layout randomization changes from one run to the next, and their order
decided the order of the coupling capacitances in `.ext` files and netlists,
and which triangles of resistors `extresist` turned into Ys, which changed
the networks. With the patch:

- `extract` and `ext2spice` write coupling capacitances sorted by the names
  of their nodes;
- `extresist` looks for triangles in the order of a node's resistors, as it
  already did for nodes with fewer than 10;
- `extresist` sorts a node's devices by the names of the nodes they connect,
  then by location, where it compared pointers (and not as an order).

`//ic/ledare/layout:check_test_*` extracts a layout three times, in three
time zones, and checks that the files are the same. The `timestamp` of a
`.ext` file is the GDS cell's date, which Magic reads in the local time zone;
Ledare runs it with `TZ=UTC`.

[`extresist_device_nets.patch`](extresist_device_nets.patch) gives a resistor
network to every net between devices' terminals. `extresist` starts a net's
network from its driver, a transistor's source or drain, or a port, so a net
with neither, such as one between two resistors, got none, while the same
kind of net on a port did (see "Every net between devices gets a resistor
network" in [decisions.md](../../ic/ledare/docs/decisions.md)). Nor did a
net whose transistors are all narrow: `extresist` adds up the W/L of
parallel transistors in an integer, reading W/L as the width over twice the
length, so a transistor less than twice as wide as long counts as 0 and
drives nothing. With the patch, a net that has no driver but the source or
drain terminals of devices (a resistor's ends are those) starts its network
from its own location, as a drivepoint's net does. Nets with ports or with
a transistor that counts are unchanged, and so are nets with only devices'
bodies or substrate terminals: a resistor's body is a node of its own.
`//ic/ledare/layout:passives_check_test_*` checks that the ends of resistors
between resistors are nodes of networks, and `check_test_*` that a net
between narrow transistors is.

## Runtime files

Magic finds its Tcl scripts in `$CAD_ROOT/magic/tcl` and its runtime files in
`$CAD_ROOT/magic/sys`, and Tcl its script library in `$TCL_LIBRARY`. The
`magic_binary` rule in [`defs.bzl`](defs.bzl) places both directories in the
launcher's runfiles, and the launcher sets the variables. The paths compiled
into the binaries name nothing that can exist (`/nonexistent/...`), so a Magic
on the host is never used by accident.

`sys` has what Magic reads when it starts: `minimum.tech`, the technology it
loads before the PDK's, with the display styles, colour maps, glyphs and fonts
that `minimum.tech` asks for. Magic's example technologies (scmos, nmos) and
its PostScript prologue are left out, and so is the `.magicrc` that a Magic
install puts there, which binds keys for the GUI. A PDK's `.magicrc` is given
with `-rcfile`.
