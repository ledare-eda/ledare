<!--
SPDX-FileCopyrightText: Lumiary AB
SPDX-License-Identifier: Apache-2.0
-->

# Magic under Bazel

Bazel builds [Magic](http://opencircuitdesign.com/magic/) from its pinned source
release, 8.3.703, with Tcl from [`//third_party/tcl`](../tcl/README.md). Ledare
uses it for LVS extraction and parasitic extraction (`ledare/layout/eda.py`).
The DRC package can run Magic DRC decks.

The 8.3.703 pin is an unqualified upgrade candidate, paired with Ciel's
`e7a6777d` SKY130 and GF180MCU releases. Their recalculated capacitance
coefficients accompany the engine's sidewall correction. The
[qualification report](upgrade-8.3.703.md) records the adoption blockers and
separates paired results from the earlier Magic-only diagnostics.

```bash
bazel run //third_party/magic -- -dnull -noconsole -rcfile path/to/pdk.magicrc script.tcl
```

`//third_party/magic` is a launcher around the build; relative paths on its
command line are taken from the directory `bazel run` was invoked in.

`:magic_drc_test` runs SKY130's DRC on a clean and a dirty layout, and
`//tools/eda/tests:magic_netgen_lvs_test` checks a layout against its netlist
with netgen.

## The build

[`magic.BUILD.bazel`](magic.BUILD.bazel) builds the release tarball with Bazel's
own C rules. Nothing runs Magic's `configure` or `make`, and no tool is taken
from the host's `PATH`.

It is the build of `configure --without-tk --without-x`: Tcl only, with no Tk,
X11, Cairo or OpenGL. Magic then has no graphics but its null device and runs
only in batch mode, with `-dnull`, which is all Ledare uses. (This is the
configuration of upstream's WebAssembly build.) What a GUI would need is a large
tree of X11 libraries.

- **Defines.** Magic's configure passes its results as -D flags. Here
  `rules_cc_autoconf` runs its checks as compile actions against Bazel's C
  toolchain and renders them into `magic_config.h`, from
  [`magic_config.h.in`](magic_config.h.in), which every source file includes
  first. The modules are configure's defaults: CIF, Calma (GDS), LEF/DEF,
  plotting and the routers are in. Direct malloc and removal of the legacy
  allocator follow upstream's new defaults (`scripts/defs.mak.in`).
- **Sources.** Every module is compiled into one library and linked into
  `tclmagic.so`, as upstream does. GDS compression now shares `CalmaWrite.c`
  with the ordinary writer; the removed `CalmaWriteZ.c` is no longer built.
  `net2ir`, a program of its own, is left out.
- **Generated files.** `database/database.h` is written by upstream's
  `scripts/makedbh` and `minimum.tech` by `scripts/preproc.py`, both Python, run
  as `py_binary`s; `magic.tcl` is a template with the version substituted.
- **Tcl.** `tclmagic.so` is built with Tcl's stubs, as upstream builds it, so it
  links only Tcl's stub library and finds Tcl in the interpreter that loads it.
  That interpreter is `magicdnull`, a tclsh with `magic.tcl` in place of
  `~/.tclshrc`, linked with the static Tcl.
- **No build date.** `magic --version` says "Compiled on built by Bazel", so
  that the binary is the same from one build to the next.

## Patches

[`extresist_capacitance.patch`](extresist_capacitance.patch) keeps a network's
capacitance in the `.ext` file's units instead of dividing by `cscale` a second
time. Both pinned PDKs use `cscale 1`; the regression in
`//ledare/layout:check_test_*` also extracts with `cscale 7` and compares
physical capacitances. The rest of the former patch is upstream in 8.3.703:
substrate capacitance is distributed over the network, retained nodes are
compensated by negative `rnode` records, and killed nodes' coupling capacitors
move to their largest surviving subnode. No local `adjust` reader remains. The
same tests compare every net pair's capacitance with and without resistor
networks, including an internal net and split port straps.

The former `deterministic_extraction.patch` is replaced by upstream fixes:

- [48d0ea2a](https://github.com/RTimothyEdwards/magic/commit/48d0ea2aa2f943cc2736650b8c6205cee2e2e076)
  sorts extraction's coupling records by node geometry (including hierarchy and
  arrays), and ext2spice's by stable node creation sequence;
- [f15b6cf0](https://github.com/RTimothyEdwards/magic/commit/f15b6cf08f02f7eb19137f6d48080623a10f74a4)
  searches high-degree resistor triangles in adjacency-list order;
- [187205b3](https://github.com/RTimothyEdwards/magic/commit/187205b325a859f81915d24cd575514d55d9984f)
  fixes the invalid device comparator and replaces pointer ordering with names.

`//ledare/layout:check_test_*` compares raw extraction results across fresh
processes and time zones. `//ledare/layout:magic_coupling_test_*` also covers
hierarchical duplicate endpoint names and true arrays, and
`//framework_tests/private:extraction_determinism_test_*` checks the StrongARM's
raw resistor networks across eight processes per PDK. The native
`:resis_determinism_test` exercises competing triangles at degree ten and device
comparator ties through Magic's production objects. Ledare runs Magic with
`TZ=UTC`, because it reads GDS cell timestamps in the local time zone.
Upstream's ordering differs from the old patch's name ordering; repeatability
and physical comparisons are separate checks. See
[the upgrade qualification](upgrade-8.3.703.md) for its coverage and electrical
changes.

[`extresist_device_nets.patch`](extresist_device_nets.patch) gives a resistor
network to every net between devices' terminals. `extresist` starts a net's
network from its driver, a transistor's source or drain, or a port, so a net
with neither, such as one between two resistors, got none, while the same kind
of net on a port did (see "Every net between devices gets a resistor network" in
[decisions/signoff.md](../../docs/internal/decisions/signoff.md)). With the
patch, a net that has no driver but the source or drain terminals of devices (a
resistor's ends are those) starts its network from its own location, as a
drivepoint's net does. Nets that have a driver are unchanged, and so are nets
with only devices' bodies or substrate terminals: a resistor's body is a node of
its own. `//ledare/tests/passives_fixture:passives_check_test_*` checks that the
ends of resistors between resistors are nodes of networks.

[`extresist_driver_wl.patch`](extresist_driver_wl.patch) makes `extresist` add
up the W/L of parallel transistors in a float, where it truncated it to an
integer, when it looks for a net's driver, the transistor its network starts
from. It reads L from the gate's perimeter, twice the length, so a transistor
less than twice as wide as long counted as 0 and drove nothing, and transistors
whose W/L truncated to the same integer counted the same. Without this patch or
the one above, a net between narrow transistors, without a port, got no network
(see "A net's driver is its strongest transistor" in
[decisions/signoff.md](../../docs/internal/decisions/signoff.md)). L stays twice
the length, which halves every ordinary transistor's W/L and so doesn't change
which is largest. With the patch above, the fix only moves where such a net's
network starts, which renumbers its inner nodes but gives the same resistors
between its terminals. The current end-to-end test does not distinguish driver
selection from that fallback; `//ledare/layout:check_test_*` checks that a net
between narrow transistors is a node of a network.

[`extresist_resistor_heads.patch`](extresist_resistor_heads.patch) leaves a
resistor's heads to its model, when the model has their resistance, contacts and
all. `extresist` started a resistor's end of its net at the edge of the body, so
the net's network had the head too: 50.7 ohms per end of contacts on SKY130
(90.2 of contacts and poly for a turned resistor), and 7.1 of contacts and poly
on GF180MCU (see "Extraction leaves resistors' heads to their models" in
[decisions/signoff.md](../../docs/internal/decisions/signoff.md)). With the
patch, `extresist modelheads <device> ...` names such resistors (Ledare names
the cells of the descriptor's classes with `heads_in_model`), and the tiles of a
terminal type beside the body of a device extracted as one of them are marked as
heads before a net's network is made: contacts on a head get no resistance, as
contacts without one in the tech file do, and a head's tile is one node, which
gets its area. Where a head's cut is a type of its own, as in the parasitic
extraction's copy of SKY130's tech file (`xpc` over the cut alone, the head's
poly `xpolyhead`, which has no capacitance), a contact's tile beside a head's
tile is marked too, so that the contact is part of the head. Other resistors,
such as metal resistors, whose terminals are wiring, are unchanged, and so are
nets without the named ones.
`//ledare/tests/passives_fixture:passives_check_test_*` checks that a resistor's
ends have only the wiring above the contacts between the pins and the resistor,
upright and turned, and the heads' resistance when the class's model has no
heads or another device is named.

[`mask_hints_of_the_top_cell.patch`](mask_hints_of_the_top_cell.patch) keeps a
cell's own mask hints where DRC checks it with its subcells. Magic copies their
paint into one flat cell but used to copy only subcell mask hints. On SKY130, a
resistor beside a block then failed rpm.1 as if `gds maskhints` had not been
given. The patch stays in the shared pinned Magic build used for Ledare's
extraction and LVS. The DRC package's runner can still run a Magic DRC deck.
Ledare's DRC now uses the package's KLayout and own decks. The same bug affected
array cells, Magic's flat DRC check and `flatten` into a new cell. With the
patch, the cell's hints follow its paint, clipped and moved with it. Ledare's
extraction and LVS do not set `gds maskhints`; its composed passive fixture
checks those paths and the package's DRC decks.

[`extresist_port_center.patch`](extresist_port_center.patch) attaches each port
rectangle to its net's resistor network at one point: its centre, within the
tile that holds or lies nearest that centre. Upstream Magic's `ResAddPortFunc`
and `ResAddLabelFunc` searched every tile overlapping a port rectangle and
attached a port node in each at the pin's lower left corner (`r_ll`), while
`ResProcessNode` seeded `DRIVEONLY` extraction at `rc_rect.r_ll`. That had three
defects: a node at `r_ll` fell outside every other tile overlapping the pin and
took a negative share of that tile's substrate capacitance (what the earlier
`extresist_port_in_tile.patch` clipped per tile); a single-tile pin such as a
wide supply rail or full-height column fed at its lower-left corner, breaking
mirror-x and mirror-y symmetry on axis-crossing pins and mirror-image edge-pin
pairs; and a multi-tile pin such as a strap split by via pads or branches got a
port node in every tile, which `ResMergeSameNameNodes` then shorted at 0 Ω so
standalone resistance depended on incidental tile fracturing. With the patch,
`ResMakeDriverSinkPorts`, `ResMakeLabelPorts`, `ResProcessNode` (`rg_devloc` and
`rg_devrect`), `FindStartTile` and `extresist_idealsub.patch`'s
`ResIdealSubCheck` all resolve each port rectangle through `ResRectCenter`,
`ResPortPlaneAndMask` and `ResFindPortTile`, attaching one centred node per pin
rectangle without leaving a separate unnamed `r_ll` origin node (following
Magic's simplified split-tile model, `ResFindPortTile` clips against a tile's
rectangular bounds, which is exact for Ledare's Manhattan pins; `ResRectCenter`
truncates toward zero on Magic's internal grid, exact for even-width pins and
reflections about 0 and within one unit on odd-grid rectangles about a
translated axis); separate pin rectangles of the same port each get their own
centred attachment and remain merged by `ResMergeSameNameNodes` (see "Each pin
rectangle attaches to its net's resistor network at one point: its centre,
within the tile holding or nearest that centre" in
[decisions/signoff.md](../../docs/internal/decisions/signoff.md)).
`//ledare/layout:check_test_*` checks centred raw placement, absence of leftover
`r_ll` origin nodes, nonnegative compensated substrate capacitance, capacitance
conservation, mirror-x and mirror-y strap symmetry, mirror-image edge-pin
symmetry, invariance to tile splitting, and multiple pin rectangles per port.
Upstream Magic 8.3.703 has the old code.

[`ext2spice_small_values.patch`](ext2spice_small_values.patch) makes `ext2spice`
write every value to six significant digits at least. `esSIvalue` writes a value
in a unit with an SI prefix, with 5 decimals, so a capacitance of 1 to 10 aF
kept 3 significant digits and one under 1 aF was written as 0; a network's nodes
share out its net's capacitance to the substrate, many of them alike, so the
rounding added up (see "Extracted capacitances are written to six significant
digits at least" in
[decisions/signoff.md](../../docs/internal/decisions/signoff.md)). With the
patch, a value keeps 5 decimals but takes more where it needs them for 6
significant digits, one from 1e-21 up to 1e-18 is written in femto too, and one
under 1e-21 is written as 0. `test_extraction_writes_capacitances_to_six_digits`
(`//ledare/layout:check_test_*`) checks it on a `.ext` file of its own. Upstream
Magic 8.3.703 has the old code.

[`extresist_tied_terminals.patch`](extresist_tied_terminals.patch) gives each
side of a MOSFET whose source and drain are on one net, as a dummy switch's are,
a node of its own in `extresist`'s network: the left or bottom side the
source's, the right or top side the drain's. Magic took the source's node for
the first side reached and for a side whose diffusion a neighbour had marked as
a source region, so such a transistor's sides were one node or two, depending on
the order of the net's devices. A device with one terminal on a net keeps its
place. See "A transistor with its source and drain on one net keeps a node on
each side, ..." in
[decisions/signoff.md](../../docs/internal/decisions/signoff.md).

[`extract_tied_terminal_areas.patch`](extract_tied_terminal_areas.patch) splits
such a MOSFET's single terminal, beside its gate on two opposite sides, into one
for each side, with that side's diffusion, the left or bottom side's first,
where `extract` took the diffusion of one side alone and gave the second
terminal none (`as=0 ps=0`). A terminal on more sides (a bent or annular
gate's), one whose two sides one diffusion joins, and a device with its
terminals on different nodes are unchanged. See "A transistor with its source
and drain on one net has each side's diffusion" in
[decisions/signoff.md](../../docs/internal/decisions/signoff.md).

`//ledare/layout/stick/cases:dummy_switches_check_test_*` checks both on the
dummy switch cases, as drawn, mirrored, turned and both, and on a U of diffusion
and a bent gate. Upstream Magic 8.3.703 has the old code in both places.

[`ext2spice_diode_perimeter.patch`](ext2spice_diode_perimeter.patch) makes
`ext2spice`'s flat writer, with `ext2spice scale off`, write a device's
perimeter that the tech file gives no factor in metres. `spcWriteParams` wrote
it at 1e-12 of its length in microns, the area's factor, where a length takes
1e-6, so a GF180MCU diode of 1 by 1 µm, whose device line gives `p=pj`, had
`pj=4p`: its sidewall junction 1e6 times too short. The hierarchical writer,
`spcHierWriteParams` in `ext2hier.c`, which `ext2spice lvs` selects, takes 1e-6
and was right; with the scale on, both write the perimeter in Magic's units
under `.option scale`; and SKY130's diodes, whose perimeters have a factor, take
another branch. With the patch, the flat writer takes 1e-6 too, as it does for
lengths and widths. See "A diode that Magic extracts is taken at the area and
perimeter ..." in [decisions/signoff.md][signoff]; the DRC package records it as
the upstream finding gf180-magic-ext2spice-diode-perimeter.
`//ledare/tests/passives_fixture:passives_check_test_*` checks each diode
class's area and perimeter, flat and hierarchical, with the scale and without
it. Upstream Magic 8.3.703 has the old code; the fix is proposed in
[upstream PR #582](https://github.com/RTimothyEdwards/magic/pull/582).

[`extract_width_bias.patch`](extract_width_bias.patch) gives a wire the
resistance of its width as made, where the tech file gives its bias:
`widthbias <types> <bias>` in the extract section, in its units. A process makes
a wire wider or narrower than drawn, by a bias that the PDK's models give
(SKY130's li1 +17 nm, metal1 and metal2 −39 nm), and SkyWater's rcx rule SR.X
has its resistance a square of that width; `extresist` divided by the drawn
width, so a least-width metal1 wire had 28 % too little resistance. With the
patch, `ResCalcEastWest` and `ResCalcNorthSouth` divide by a tile's width across
its current plus its type's bias. That is exact for a straight wire; where a
wire's tiles are cut along it, at pads and branches, each tile gets the bias.
Tech files without the keyword extract as before; the parasitic extraction's
copy of SKY130's tech file has it (see "A wire's resistance a square is of its
width as made, ..." in [decisions/signoff.md][signoff]).
`//ledare/layout:extraction_rules_test_*` holds SR.X at each layer's least
width. The patch is a proposal for upstream Magic.

[`extract_sideoverlap_distance.patch`](extract_sideoverlap_distance.patch) lets
a fringe rule leave out a tile within a least distance:
`defaultsideoverlap <types> <plane> <othertypes> <otherplane> <capacitance> [<distance>]`.
SkyWater's rcx rule mos.2 has li within 0.055 µm of a gate get no fringe to it,
which the transistor's model has, while li further away keeps its coupling; a
sideoverlap rule had no distance of its own, only the style's `sidehalo`. With
the patch, a rule's distance, scaled as a sidewall's offset is, makes
`extSideOverlapHalo` leave out a tile whose nearest side is within it of the
edge, `extSideOverlap`, without a halo, every tile, and `extCornerOverlap` a
tile within it of the conductor: of a convex corner, from the corner; of a
concave one, from the nearer of its two edges, so that the correction for what
they count twice applies only where both count it. Rules without a distance are
unchanged; the parasitic extraction's copy of SKY130's tech file gives gates
0.055 µm. `//ledare/layout:extraction_rules_test_*` holds mos.2, with li 200 nm
from a gate keeping its fringe, and li around a gate's corner, an L whose
concave corner faces it, at the least space and beyond it, also with Magic's
corner fringe (`extract do corners`), which the parasitic extraction leaves off:
with the corner's distance measured from the corner, the L at 55 nm got -4.1 aF
to the gate. The cutoff uses float arithmetic when Magic rescales the grid,
matching upstream's float `ec_offset`; the corner cases are checked again after
`scalegrid 1 2`. The patch is a proposal for upstream Magic.

[`efread_resistance_offset.patch`](efread_resistance_offset.patch) makes the
reader of `.ext` files take a resistor at the value that its `resist` record
gives. `EFread.c` built it of `0.5 + rscale * value`, in milliohms: the 0.5
rounded the value while it was an integer, and since it became a float it only
adds half a milliohm to each resistor of an `extresist` network, which shows
where the six significant digits that `ext2spice` writes reach a milliohm (see
"Extracted resistors are written at Magic's figures, without its reader's half
milliohm" in [decisions/signoff.md][signoff]). With the patch, the resistor is
the value read, scaled. `test_extraction_writes_a_resistor_at_its_value`
(`//ledare/layout:check_test_*`) checks it on a `.ext` file of its own. Upstream
Magic 8.3.703 and its master branch have the old code (2026-12-06); the patch is
a proposal for upstream Magic.

[`extresist_points.patch`](extresist_points.patch) carries points through each
net's resistor network without changing it, and says what each one reads: a
weighted mean of the voltages of the network's nodes.
`extresist point <name> <layer> <datatype> <llx> <lly> <urx> <ury>` gives a
shape, its corners in whole nanometres (`120nm`), on the conductor that Magic
reads a label on that GDS layer as, and `extresist point none` forgets them.
Ledare gives each shape of each placed block's pin (see "A placed block's pin is
read at points of its net's network, ..." in [decisions/signoff.md][signoff]).
In each tile of the conductor that the shape covers, at the point of the tile
nearest the shape's lower left corner (kept per-tile as Magic's original
`ResAddPortFunc` did, rather than following `extresist_port_center.patch`'s
single centred port point), Magic makes a point that is no breakpoint, so each
tile is cut as without it: at a breakpoint, or beyond a tile's first or last, it
reads that breakpoint's node; between two, their nodes at one minus its share of
the way and its share. From the first tile cut, a node taken out (a dead end, a
node whose resistors go to one neighbour, two resistors made one in series, a
star-mesh transform) passes its weight to its distinct neighbours by their
conductances to it, a node merged into another (`ResMergeNodes`) passes it to
the one kept, and parallel resistors, a delta-to-wye transform and pruning move
none. The reading is what a node put back with no current of its own would read:
at DC the point's voltage in the network as cut, where the changes are exact and
move no device's terminal; pruning, delta-to-wye, whose arms each gain half a
milliohm, and merges, `ResSimplifyNet`'s small series fold among them, are
approximate to their own extent. Magic writes the points, net by net, with the
net's count of delta-to-wye transforms, to the cell's `.res.points` file, made
only where points are given, so its `.ext` and `.res.ext` files and its netlist
are the same with the points and without them. The file ends in a record of the
shapes given and the points written, `end <shapes> <points>`, by which a reader
knows that it is whole. Magic reports a points' file that it can't open and
leaves that path as it is, and reports and removes one whose writing or closing
fails; either way the extraction goes on as without the points.
`extresist reference on` writes the networks as cut instead, the reference that
the readings are held to: `ResDoneWithNode` and `ResDoSimplify` reduce nothing,
and each point between two breakpoints is a node of its own, while the cut
itself still makes the breakpoints of one coordinate in a tile one node and a
modelled resistor's head one node.
`//blocks/resistor_preamp:resistor_preamp_layout_test` holds both on the
preamplifier's two parents (ledare/layout/pin_points_check.py), and every
extraction with a placed block reads them (ledare/toolbox/extraction/pins.rs).
Upstream Magic 8.3.703 has no such points.

[`extresist_idealsub.patch`](extresist_idealsub.patch) adds an opt-in
`extresist idealsub [on|off]` mode (default off) for resistance extraction on
the global p-substrate net (`exts_globSubstrateDefaultType`, `pwell`). In
default extraction, Magic fills the cell's bounding box with the global
substrate layer and extracts it as 1D corner-stitched tiles, so a device's body
resistance shifts with unrelated geometry that expands the bounding box or with
parent integration. When `extresist idealsub on` is enabled, for nets on the
global p-substrate that contain reachable substrate taps and whose substrate
tiles do not overlap isolated-well shield types (`dnwell`/`isosub`) in the
per-net copy or the source layout, Magic erases the global substrate plane
before resistance meshing (leaving n-wells, isolated p-wells, metal/contact
networks, and `.ext` capacitance extraction untouched), attaches each device's
global-substrate terminal directly to the nearest reachable substrate tap
(contacted tap centers preserving tap contact resistance, or uncontacted tap
components at the nearest clipped point independently of contacted taps
elsewhere, with deterministic coordinate tie-breaking), and processes
disconnected exported substrate islands without shorting separate ground rails
through the substrate. Nets without reachable taps or with unreachable
non-substrate device terminals or conductor/tap tiles fall back cleanly to
standard extraction (strictly from layout geometry, leaving extraction
byte-identical with and without `extresist point` shapes).
`//ledare/layout:magic_idealsub_test_*` verifies default-off parity,
bounding-box and mirror invariance, child-vs-parent integration, metal IR drop
and tap contact resistance preservation, multi-island ports (both simplified and
`extresist reference on`), capacitance conservation, n-well and isolated p-well
(`dnwell`) preservation, diodes, poly resistors, contacted, uncontacted, and
mixed taps, equidistant-tap determinism, multi-tile shared source/bulk
deduplication, rejected-candidate fallback, and `extresist point` byte-identity
and binding across islands. Ledare sets `extresist idealsub on` in
`ledare/toolbox/extraction/extract.rs` (see "Extraction omits lateral resistance
through the global p-substrate, attaching each body to its nearest reachable
tap" in [decisions/signoff.md][signoff]).

## Runtime files

Magic finds its Tcl scripts in `$CAD_ROOT/magic/tcl` and its runtime files in
`$CAD_ROOT/magic/sys`, and Tcl its script library in `$TCL_LIBRARY`. The
`magic_binary` rule in [`defs.bzl`](defs.bzl) places both directories in the
launcher's runfiles, and the launcher sets the variables. The paths compiled
into the binaries name nothing that can exist (`/nonexistent/...`), so a Magic
on the host is never used by accident.

`sys` has what Magic reads when it starts: `minimum.tech`, the technology it
loads before the PDK's, with the display styles, colour maps, glyphs and fonts
that `minimum.tech` asks for. Magic's example technologies (scmos, nmos) and its
PostScript prologue are left out, and so is the `.magicrc` that a Magic install
puts there, which binds keys for the GUI. A PDK's `.magicrc` is given with
`-rcfile`.

[signoff]: ../../docs/internal/decisions/signoff.md
