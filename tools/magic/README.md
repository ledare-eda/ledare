# Magic under Bazel

Bazel builds [Magic](http://opencircuitdesign.com/magic/) from its pinned
source release, 8.3.685, with Tcl from
[`//tools/tcl`](../tcl/README.md). Ledare uses it for its antenna
check, LVS extraction and parasitic extraction
(`ic/ledare/layout/eda.py`). The DRC package can run Magic DRC decks.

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
[decisions/verification.md](../../ic/ledare/docs/decisions/verification.md)). With the patch:

- the network's nodes share the net's capacitance to substrate, by area;
- a net that keeps its node has its lumped capacitance to substrate taken off
  with an `adjust` line in the `.res.ext` file, which ext2spice now reads;
- the coupling capacitances of a net that its network replaces are written
  again from the network's largest node;
- `rnode` capacitances are written in the units they were read in, rather than
  divided by the extraction style's `cscale` a second time (the open PDKs'
  `cscale` is 1).

The network's RC delay, which decides whether a net gets one, still counts
coupling as if it were to substrate. A net whose pin covers more than one
tile, and the rounding of small values, still differed, which the last two
patches below correct; with them, `//ic/ledare/layout:check_test_*` checks
that every net has the same capacitances with its resistor network as
without, a strap's pins among them.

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
network" in [decisions/verification.md](../../ic/ledare/docs/decisions/verification.md)). With the
patch, a net that has no driver but the source or drain terminals of devices
(a resistor's ends are those) starts its network from its own location, as a
drivepoint's net does. Nets that have a driver are unchanged, and so are
nets with only devices' bodies or substrate terminals: a resistor's body is
a node of its own. `//ic/ledare/layout:passives_check_test_*` checks that
the ends of resistors between resistors are nodes of networks.

[`extresist_driver_wl.patch`](extresist_driver_wl.patch) makes `extresist`
add up the W/L of parallel transistors in a float, where it truncated it to
an integer, when it looks for a net's driver, the transistor its network
starts from. It reads L from the gate's perimeter, twice the length, so a
transistor less than twice as wide as long counted as 0 and drove nothing,
and transistors whose W/L truncated to the same integer counted the same.
Without this patch or the one above, a net between narrow transistors,
without a port, got no network (see "A net's driver is its strongest
transistor" in [decisions/verification.md](../../ic/ledare/docs/decisions/verification.md)). L stays
twice the length, which halves every ordinary transistor's W/L and so
doesn't change which is largest. With the patch above, the fix only moves
where such a net's network starts, which renumbers its inner nodes but gives
the same resistors between its terminals, so no test can tell the two
apart; `//ic/ledare/layout:check_test_*` checks that a net between narrow
transistors is a node of a network.

[`extresist_resistor_heads.patch`](extresist_resistor_heads.patch) leaves a
resistor's heads to its model, when the model has their resistance, contacts
and all. `extresist` started a resistor's end of its net at the edge of the
body, so the net's network had the head too: 50.7 ohms per end of contacts
on SKY130 (90.2 of contacts and poly for a turned resistor), and 7.1 of
contacts and poly on GF180MCU (see "Extraction leaves
resistors' heads to their models" in
[decisions/verification.md](../../ic/ledare/docs/decisions/verification.md)). With the patch,
`extresist modelheads <device> ...` names such resistors (Ledare names the
cells of the descriptor's classes with `heads_in_model`), and the tiles of a
terminal type beside the body of a device extracted as one of them are
marked as heads before a net's network is made: contacts on a head get no
resistance, as contacts without one in the tech file do, and a head's tile
is one node, which gets its area. Other resistors, such as metal resistors,
whose terminals are wiring, are unchanged, and so are nets without the named
ones. `//ic/ledare/layout:passives_check_test_*` checks that a resistor's
ends have only the wiring above the contacts between the pins and the
resistor, upright and turned, and the heads' resistance when the class's
model has no heads or another device is named.

[`mask_hints_of_the_top_cell.patch`](mask_hints_of_the_top_cell.patch)
keeps a cell's own mask hints where DRC checks it with its subcells. Magic
copies their paint into one flat cell but used to copy only subcell
mask hints. On SKY130, a resistor beside a block then failed rpm.1
as if `gds maskhints` had not been given. The patch stays in the
shared pinned Magic build used for Ledare's extraction, LVS and
antenna check. The DRC package's runner can still run a Magic DRC
deck. Ledare's DRC now uses the package's KLayout and own decks.
The same bug affected array cells, Magic's flat DRC check and
`flatten` into a new cell. With the patch, the cell's hints follow
its paint, clipped and moved with it. Ledare's extraction and LVS
do not set `gds maskhints`; its composed passive fixture checks
those paths and the package's DRC decks.

[`antenna_from_each_gate.patch`](antenna_from_each_gate.patch) makes
`antennacheck`, SKY130's antenna rules, check each piece of a gate's node:
at each plane, what that plane and those below join to the node's gates.
Unpatched, it checks a node once, from the first of its gates that it
visits, and at each plane counts what that plane and those below join to
that gate; and of the contacts it holds to that plane only the first type
whose home plane is the plane checked (its NOTE says so), so that stacked
contacts (pc+mcon, mcon+via1 and via1+via2 on SKY130) join it to the
planes above. So where only a higher plane joins a node, the lower planes'
pieces that don't hold that gate go unchecked, though until the higher
plane is made each collects charge for its own gates alone, and where
stacked vias join it, a piece's figure is taken over gates that it doesn't
reach yet (see "Magic is patched to check each piece of a gate's node" in
[decisions/verification.md](../../ic/ledare/docs/decisions/verification.md)).
A gate on a long `m1` wire passed at 8.6 times `m1`'s limit, joined on
`m2` to a gate that Magic visits first, and joined to a larger one on `m3`
through stacked vias. With the patch:

- at each plane, every contact type, stacked ones included, connects only
  to the types of the planes made no later, until the plane's search is
  done: those no later in the extraction style's `planeorder`, and a plane
  that a contact declared on it joins to an earlier one, as made just
  before that one. A contact is declared on the plane below those that it
  joins, and SKY130's MiM plates, last in its `planeorder`, are made
  before metal4 and metal5, which `mimcc` and `mim2cc` join them to;
- each gate checks each plane on which no check of its node from another
  gate has reached it, so that each piece of a node at a plane is checked
  once, its figure over all the gates in it: no conductor counts twice,
  and a piece that two gates reach is one violation;
- a check paints the gates that it reached into a plane of its own for the
  plane checked, shared by every node, as no two share a gate, so that a
  gate finds whether it was reached with a search of one point, however
  many gates its node has;
- each plane's search starts from its gate. Alone, that changes no result
  on Ledare's layouts.

No block's figure crosses its limit either way: every block's DRC report,
extracted netlist and LVS report is the same, byte for byte. Upstream Magic
has no such fix: `extflat/EFantenna.c` is the same in 8.3.689, its latest
release. `//ic/ledare/layout/signoff:conformance_sky130A` checks that a
least gate on a long `m1` wire, joined through stacked vias on `m3` to a
larger gate that Magic visits first, is a violation.

[`extresist_port_in_tile.patch`](extresist_port_in_tile.patch) keeps each
node of a pin's network within its tile. A pin that covers more than one
tile of its layer, as a strap does where a via's pad or a branch splits it,
gets a node of its net's network in each, and `ResAddPortFunc` put every one
at the pin's lower left corner, outside every tile that doesn't hold it. A
tile shares its area, and so the net's capacitance to the substrate, among
its nodes from their places, and a node outside its tile took a negative
share; where a pin's nodes, one node of the netlist, added up to less than
none, `ext2spice` left them out, and the net had more capacitance to the
substrate with its network than without (see "A pin's nodes in its net's
resistor network are within their tiles" in
[decisions/verification.md](../../ic/ledare/docs/decisions/verification.md)).
With the patch, each tile's node of a pin is at the point of the tile
nearest the pin's corner, in `ResAddPortFunc` and, for labels,
`ResAddLabelFunc`. `//ic/ledare/layout:check_test_*` checks that a strap's
nodes are within it, none with negative capacitance, and that every net of
the strap's layout keeps its capacitance with its network. Upstream Magic
8.3.690 has the old code.

[`ext2spice_small_values.patch`](ext2spice_small_values.patch) makes
`ext2spice` write every value to six significant digits at least.
`esSIvalue` writes a value in a unit with an SI prefix, with 5 decimals, so
a capacitance of 1 to 10 aF kept 3 significant digits and one under 1 aF
was written as 0; a network's nodes share out its net's capacitance to the
substrate, many of them alike, so the rounding added up (see "Extracted
capacitances are written to six significant digits at least" in
[decisions/verification.md](../../ic/ledare/docs/decisions/verification.md)).
With the patch, a value keeps 5 decimals but takes more where it needs them
for 6 significant digits, one from 1e-21 up to 1e-18 is written in femto
too, and one under 1e-21 is written as 0.
`test_extraction_writes_capacitances_to_six_digits`
(`//ic/ledare/layout:check_test_*`) checks it on a `.ext` file of its own.
Upstream Magic 8.3.690 has the old code.

[`extresist_tied_terminals.patch`](extresist_tied_terminals.patch) gives
each side of a MOSFET whose source and drain are on one net, as a dummy
switch's are, a node of its own in `extresist`'s network: the left or
bottom side the source's, the right or top side the drain's. Magic took
the source's node for the first side reached and for a side whose
diffusion a neighbour had marked as a source region, so such a
transistor's sides were one node or two, depending on the order of the
net's devices. A device with one terminal on a net keeps its place. See
"A transistor with its source and drain on one net keeps a node on each
side, ..." in
[decisions/verification.md](../../ic/ledare/docs/decisions/verification.md).

[`extract_tied_terminal_areas.patch`](extract_tied_terminal_areas.patch)
splits such a MOSFET's single terminal, beside its gate on two opposite
sides, into one for each side, with that side's diffusion, the left or
bottom side's first, where `extract` took the diffusion of one side alone
and gave the second terminal none (`as=0 ps=0`). A terminal on more sides
(a bent or annular gate's), one whose two sides one diffusion joins, and a
device with its terminals on different nodes are unchanged. See "A
transistor with its source and drain on one net has each side's
diffusion" in
[decisions/verification.md](../../ic/ledare/docs/decisions/verification.md).

`//ic/ledare/layout/routing/pictures:dummy_switches_check_test_*` checks
both on the dummy switch cases, as drawn, mirrored, turned and both, and
on a U of diffusion and a bent gate. Upstream Magic's master branch has
the old code in both places (2026-11-04).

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
