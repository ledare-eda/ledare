<!--
SPDX-FileCopyrightText: Lumiary AB
SPDX-License-Identifier: Apache-2.0
-->

# Proposal: a large capacitor drawn in tiles, and passives in parallel dealt their units after layout

Status: implemented (proposed 2026-12-04, from a downstream SAR ADC project's
reports, whose 12-bit MIM array had written each bit as several capacitors in
parallel; reviewed by Sol xhigh in six rounds and approved at `2d37a1db3`.
Rounds 1 to 4 each found the sign-off checks' reading of passives in parallel
harder than the last revision had it, and round 4's revision took that part out
([Left for later](#left-for-later)). The user decided its open points under
[The user's decisions](#the-users-decisions)). Built across these pull requests,
each reviewed by Sol xhigh until it approved:

- **#112:** the proposal.
- **#119 (step 0):** the public docs say the limits before the work: one
  `exclude_fill` over a capacitor's rows, DE.3 on gf180mcuD, and which passives
  in parallel the matching test and the post-layout mapping refuse.
- **#124 (step 1):** post-layout simulation deals the units of passives in
  parallel (`ledare/layout/places.py`): it pools the schematic devices that a
  card can't be told apart among, by cell, plate nets in order and size in whole
  nm (a resistor by its ends either way round and its body net), and deals each
  pool's cards in the netlist's order. Its fixture block is two children whose
  capacitors the parent joins in parallel
  (`ledare/tests/parallel_passives_test`).
- **#130 (step 2a):** `LayoutRules.fill_exclusion_limit` (gf180mcuD's DE.3,
  15,000 µm²) and `finish`'s refusal of a merged exclusion larger than it, with
  a deck test of DE.3 on shapes that meet at a corner.
- **#135:** `fill_generators_test` made medium, after #130's train timed it out
  under load.
- **#131 (step 2b):** `exclude_fill` names passive rows, so a capacitor may
  stand in several statements; the placement spaces two statements' rows by the
  boxes that `finish` draws, and `finish` refuses a statement whose area
  overlaps or touches another exclusion that it doesn't name, another
  statement's, a placed block's or a flattened subcell's. Its fixture is an
  8-bit array in several statements (`ledare/tests/capacitor_units_test`,
  `eight_bit`). Frames side by side are spaced by their rows' shapes, a limit
  older than the step, documented there.
- **#138 (step 3a, part 1):** a subcell draws some of a capacitor's units:
  `Part.units`; `Geometry.units`, counted from the top plates among a finished
  cell's shapes and held to the part where the subcell is placed; the cut; the
  call tree's sum and quarter-turn parity; the flatten; the record of turned
  plates; the waiver. Its fixtures are a tiled 8-bit array with a dummy LSB
  through DRC, LVS, the matching and symmetry tests and its spec after layout,
  and `nested` and `turned` (`ledare/tests/tiled_array_test`).
- **#144:** amends the centroid guard to cover groups of MOSFETs split across
  subcells as well as of capacitors, in both front ends, rather than to judge a
  subcell's free gaps precisely (the user's decision 5).
- **#139 (step 3a, part 2):** the centroid guard in both front ends, the
  waiver's drawn cases and the recognition's advice where it refuses two
  capacitors of one cell and size on the same nets.
  `framework_tests/private:current_dac_bits` pins three gaps at the widths that
  its lowering solved, its drawing unchanged.
- **#156:** step 3a's follow-ups from its approving reviews: a tile held to
  every pool of capacitors, one shared calculation of a subcell that holds part
  of a group, and how to solve the DAC's pinned gaps again.
- **#160 (step 3b):** a paired capacitor in tiles, every drawing that draws
  units of a member picturing the pair about its axis
  (`ledare/tests/paired_tiles_test`).
- **This pull request:** this status, and the move to `done/`.

Three fixes from outside the steps righted figures that
[Where the code stands](#passives-in-parallel-in-the-sign-off-checks) originally
recorded as wrong for resistors in parallel: #121 finds each member's own
terminal labels in the symmetry test's drops, #123 tells unlike passives' inlets
apart by their local nets, sizes and markers, and #127 keeps a parallel
neighbour's strips out of a resistor's matched cuts. The sign-off checks'
pooling of passives in parallel in one module is still
[left for later](#left-for-later).

The downstream project can take Ledare at or after #160: a schematic of one
capacitor a bit, a layout in tiles, each tile a subcell with a fill exclusion of
its own. An array past DE.3 lists compactness in its exceptions file, as DE.4
holds its tiles' exclusions at least 20 µm apart ([Risks](#risks)); whether that
space costs the array's matching is its spec's to show, and an analog designer's
to judge.

## What

A schematic keeps one capacitor per bit of a large array, whatever its layout
does, and post-layout simulation takes passives that the circuit has in parallel
as they are. Three steps:

1. **Post-layout simulation deals the units of passives in parallel.** Extracted
   passives of one cell and one size on the same nets are dealt to the schematic
   devices on those nets, each as many as its multiplier, where today any two
   candidates are refused.
2. **A fill exclusion names rows, so a capacitor may stand in several,** and
   `finish` refuses a merged exclusion larger than the PDK allows, and one that
   joins two statements, before DRC does.
3. **A subcell draws some of a capacitor's units.** The call tree checks that
   the units drawn across the block's layout and its subcells are as many as the
   multiplier. Step 3b lets a paired capacitor be drawn so where every tile
   pictures the pair about its own axis.

With steps 2 and 3 no layout has a reason to split a capacitor in the schematic.
A schematic that has two passives in parallel in one module all the same is
refused by the matching test's recognition, as today, in words that now say what
to write.

```python
# The schematic, whatever the layout: one capacitor a bit.
for k in range(bits):
    capacitor("C%d" % k, "mim", a = "top", b = "b%d" % k, multiplier = 1 << k, **unit)
capacitor("CD", "mim", a = "top", b = "bd", **unit)
intents([precise_match(["C%d" % k for k in range(bits)] + ["CD"])])
```

```python
# The layout: a tile is a subcell that draws some units of each capacitor,
# with a fill exclusion of its own.
def tile(k):
    rows = [capacitor_units("r%d" % r, PATTERNS[k][r], legs = "down") for r in range(2)]
    exclude_fill(*["r%d" % r for r in range(2)], why = "the tile's units, one exclusion")
    ...
```

## Why

- **The schematic followed the layout.** A downstream 12-bit MIM array on
  gf180mcuD had to write each bit of 16 units or more as one capacitor a row, in
  parallel on the same two nets (`C7_0`, `C7_2`, ... from `top` to `b7`), for
  two reasons of its layout alone: `exclude_fill` takes a capacitor whole, and
  DE.3 caps the merged exclusion at 15000 µm² (the MSB is some 56,000 µm² of
  plates); and a subcell owns a device whole, so tiles need a device each
  (reports `cdac-exclude-fill-de3-large-array` and
  `cdac-split-mim-postlayout-units`). Two decisions reject exactly this, "a
  device per unit in the schematic (the schematic would follow the layout, and
  simulate more devices)"
  ([layout_library.md](../../internal/decisions/layout_library.md#resistors-capacitors-and-diodes),
  "Capacitor arrays place their units one at a time.";
  [rows.md](../../internal/decisions/rows.md#rows), "A row of capacitor units
  draws one unit of a capacitor of the schematic at each place of its pattern,
  ..."), and the subcells' own rule is that moving a cut changes neither the
  netlist nor a device's name
  ([routing.md](../../internal/decisions/routing.md#stick-diagrams), "A
  subcell's part is a cut of its block's circuit, ...").
- **The split then met three refusals.** Post-layout simulation refuses every
  test of the block, the nominal ones too (`cdac-split-mim-postlayout-units`).
  The matching test fails whole, measuring no rule, so no line of the exceptions
  file can accept a shortfall of it; the symmetry test reports the group "not
  compared" and passes (`cdac-matching-parallel-passives`).
- **Some parallelism is the circuit's own.** The construction the downstream
  block ended up with, a leaf block of whole capacitors placed sixteen times,
  joins the leaves' capacitors in parallel across instances, and its post-layout
  simulation is refused the same way (`cdac-parallel-instances-postlayout`). It
  carries a patch of `places.py`, which is wrong for capacitors of two sizes on
  one pair of nets ([Where the code stands](#post-layout-units)). The matching
  test reads each leaf in its own cell and passes.
- **The rules to measure a bit exist already.** With one capacitor a bit, the
  matching test's common centroid, dispersion and dummies and the symmetry
  test's coupling per unit measure each bit over the whole array, which is what
  the intent asks. Measured piece by piece they would measure a naming: each
  piece is one row, whose centroid is nowhere near the array's.

## Scope

In scope: the post-layout mapping of extracted passives to schematic devices;
`exclude_fill` in scripts and diagrams, the rows' placement and `finish`'s
checks of it, and the descriptor's figure for the largest exclusion; a subcell's
part, the call tree's checks, the placement's count of capacitor units, the
centroid guard, `finish`'s counts and the flatten; the words of the
recognition's refusal; and the docs and decisions that state them.

Out of scope, each with its reason under [Not chosen](#not-chosen) or
[Left for later](#left-for-later):

- Passives in parallel in one module in the sign-off checks, which stay refused
  where they are refused today.
- A pair whose members stand in two tiles, or tiles in a grid about one axis.
- Rules for a matched group of instances.
- MOSFETs in parallel on the same nets.
- A subcell that draws some of a resistor's strips or of a MOSFET's fingers.
- Mapping extracted passives by where they stand.

## Where the code stands

### Post-layout units

`ledare/layout/places.py`, `units()`, pairs each extracted passive of a cell
that varies with the schematic's candidates through `names.matched`, by
`names.Device.key` (`ledare/layout/names.py`): the cell, the two ends' nets
either way round, and a resistor's body net. It raises a `PlacesError` where a
device has more than one candidate ("which a Monte Carlo sample can't tell
apart"). It is reached by every post-layout test of an extracted block, as the
fixture's annotation asks for the units whatever the test
(`ledare/spec/measurements/framework/protocol.py`, `_annotated`).

- **The key has no size, and a capacitor's ends are unordered in it.** Both PDKs
  use one MIM cell for every size, and their resistor cells take any length, so
  two capacitors of two sizes on one pair of nets are candidates of each other.
  So are two capacitors back to back (`a = x, b = y` and `a = y, b = x`), which
  LVS and the plates' nets keep apart: LVS's count of capacitors reads their
  nets in order (`ledare/signoff/lvs/lvs.rs`, `capacitors`).
- **A card that no schematic device's key matches is left out** by
  `names.matched`, which is the names check's to find: the extraction marks the
  netlist, and post-layout fails on the mark.
- **A card is one unit, with its width and length.** The extracted netlist's
  grammar gives a passive its class's width and length parameters and no `m`
  (`ledare/circuit/external_spice.rs`, `vocabulary`), which the extraction
  refuses a netlist outside of (`ledare/toolbox/extraction/extract.rs`). The
  sizes are the schematic's, restored for a plate turned a quarter
  (`ledare/layout/devices/turned.rs`). LVS reads a length as ngspice reads the
  parameter, times the netlist's unit of length, rounded to whole nm
  (`ledare/signoff/lvs/lvs.rs`, `nm`).
- **A sample is tied to a unit by its device's path and its index**
  (`ledare/toolbox/ngspice/compile/mismatch.rs`, `unit`: `"DUT/X1/C1#3:..."`).
  Before layout a device of multiplier m is one instance whose value is its
  units' sum over the square root of m; after layout each extracted card takes
  one unit's draw. The decision already ranks a passive's units by the netlist's
  order, "as the netlist gives no place of them", since "a device's units are
  alike and in parallel, so their order matters to their own values only"
  ([ledare/toolbox/ngspice/docs/decisions.md](../../../ledare/toolbox/ngspice/docs/decisions.md#the-simulator),
  "Mismatch is dealt by device: ...").
- **Tied-end dummies are refused today.** Two capacitors or resistors of a cell
  that varies, with both ends on one net, are two candidates of each card,
  though the matching test pools them.
- **Nothing else reads this mapping.** The names check
  (`ledare/circuit/net_names.rs`, `check`) and the symmetry test's
  `extracted_terminals` read `names.matched` themselves and take devices in
  parallel as one; the voltage, hot carrier and resistor current checks read the
  schematic alone.

### Passives in parallel in the sign-off checks

Matched cuts now isolate distinguishable parallel resistors (by opposite-end
heads, local end nets, `(width, length)`, and distinguishing `BODY`/`STRIP`
markers), check strip counts against `multiplier`, and refuse overlapping bodies
and indistinguishable parallel resistors; passive inlets separate unlike
parallel passives by local nets, dimensions, and distinguishing markers; and
symmetry drops sum each member by its own terminal on the shared net and
attribute each extracted card to its own member and size. The remaining sign-off
readers below (`passive_units`, pooled same-size inlets for `same wiring`,
compactness, and routing over resistors) are not changed here; they are why the
rest of the sign-off checks' reading of passives in parallel is
[left for later](#left-for-later), and what that work starts from.

`ledare/signoff/passive_units.rs` gives each strip and plate of a placed cell
its device by the nets of its ends, in the cell's own module
(`Devices::matched`): a capacitor's by its top and bottom plates' nets in order,
a resistor's by its two ends' either way round. It refuses a unit with more than
one candidate unless they are dummies, both ends on one net, which are told
apart by size and pooled where of one size (`pools`). So it refuses two
capacitors on the same plates' nets the same way round, whatever their sizes,
and two resistors on the same two nets; two capacitors back to back are two
devices to it, and recognised. It runs in the matching test where any group is
checked and the circuit has passives (`ledare/signoff/matching/report.rs`), and
in the routing over resistors' check where the PDK states its limits and the
circuit has resistors of their classes (`ledare/signoff/cells/matched.rs`).
Either fails whole on what it refuses, in a group or not. Passives in parallel
across placed cells, each in its own, are no two candidates to it.

Pooling them there, so that such a block could finish, would rest on every other
reader of a passive taking those in parallel right. They don't:

- **Compactness reads a unit's device against the devices that the group
  allows** (`ledare/signoff/matching/matching_measures.rs`; `related` in
  `report.rs`). A pool's plates all carry its first device's name, so a pool
  that one allowed device is in hides its other members' plates in the group's
  array.
- **The matching test's recognition runs only where a group is checked.** A
  group that it listed as not checked for a member in parallel, were it the only
  one, would switch the recognition off, and its refusals of everything else
  with it.
- **The same wiring rule reads the electromigration check's inlets, not the
  units** (`ledare/signoff/matching/wiring.rs`;
  `ledare/signoff/electromigration/entering.rs`), built for the whole cell
  before any current is known. They pair plates and strips with the devices of
  the cell at their path by the cell's local nets, and tell parallel passives of
  different sizes or classes apart by their dimensions and distinguishing
  markers (resistor body/strip markers and capacitor plate markers), so
  parent-tied child ports and unlike parallel devices do not collide; devices of
  the same cell and size on the same local nets still pool their strips or
  plates (each capacitor sharing by plate area, each resistor one over their
  number). So a member's inlets stand at the plates or strips of another
  same-cell, same-size passive in parallel with it.
- **The electromigration and poly current checks hold wires by those shares.**
  Resistors of different sizes or classes in parallel now get their own strips'
  currents, and capacitors of different sizes get their own plates' currents;
  same-cell, same-size parallel resistors share their strips equally, and
  same-cell, same-size parallel capacitors share their plates by drawn top-plate
  area.
- **The symmetry test's drops sum the currents of an `A+B`** by each member's
  own terminal on the net (`ledare/signoff/symmetry/compare.rs`,
  `extracted_cards`; `ledare/signoff/symmetry/groups.rs`, `potentials`), so
  devices wired with their ends swapped add on the right net instead of
  cancelling, and attribute each extracted card of parallel PDK resistors or
  capacitors to its own schematic device's simulated operating-point current by
  whole-nanometer size (and ordered flat plate nets for capacitors), verifying
  each sub-pool's card count against its members' schematic multipliers and
  refusing unattributable cards, missing parallel passive groups, or unequal
  cards of one device (`ledare/signoff/symmetry/allocation.rs`; MOSFETs and
  diodes unchanged).
- **The matched cuts' reader isolates a resistor's strips within its cell by
  opposite-end heads, local end nets, `(width, length)`, and distinguishing
  `BODY`/`STRIP` markers** (`ledare/signoff/cells/matched.rs`,
  `resistor_heads`), checks the strip count against `multiplier`, and refuses
  overlapping bodies and indistinguishable parallel resistors via `StripError`.
  It reads the devices that the schematic's intents enclose, on a net whose
  resistance matters among them, and runs in the sign-off program apart from the
  matching report.
- **A finding of the routing over resistors is one device's:** the exceptions
  file reads its item as a device, and the table holds a finding's devices to
  its item (`ledare/exceptions/items.rs`; `ledare/signoff/table/signoff.rs`).
- **A strip shows less than a plate:** neither its body net nor which of two
  classes of one body and head layer it is unless markers are checked.
  gf180mcuD's `ppolyf_u` and `ppolyf_u_1k` are such classes, told apart by
  `hres` and `pplus` markers that both matched cuts and electromigration inlets
  now read, while `passive_units` doesn't read them yet.

Of these, the drops' equal allocation across extracted cards of parallel PDK
resistors or capacitors of different sizes was fixed in #170 (attributing each
card to its own schematic member's simulated operating-point current and
checking each sub-pool's card count against schematic multipliers; see
[signoff.md](../../internal/decisions/signoff.md#the-symmetry-test)), while
electromigration inlets separate unlike parallel passives and matched cuts
isolate distinguishable parallel resistors and refuse indistinguishable ones.

The symmetry test names devices in parallel on the flat nets `A+B`, either way
round, and reports one of the block's own groups that asks for an electrical
comparison and has such a member as not compared
(`ledare/signoff/symmetry/groups.rs`). The sign-off table rates the check's line
Unsupported where nothing that applies was compared
([signoff.md](../../internal/decisions/signoff.md#the-sign-off-table), "A line
of the sign-off table is rated ..."; `ledare/signoff/table/symmetry.rs`). Where
another group or a mirrored pair is compared the line can be OK, and still lists
the group that wasn't.

### A fill exclusion takes a capacitor whole

- **A script's statement.** `exclude_fill` names rows, each once over the
  script's calls, but the host turns them into device names, and refuses a
  statement that names a row of a capacitor's units and not every other row that
  holds one: "the capacitor is one member, whole"
  (`ledare/layout/procedural/rows.rs`, `ledare/layout/procedural/cells.rs`).
- **A diagram's statement** names rows too, and its expansion gives their
  devices and instances as members; a row of cells that places a subcell gives
  none (`ledare/layout/stick/expansion/declarations.rs`, `fill_members`).
- **The messages carry members, not rows:** `FillGroup.instances`
  (`ledare/layout/rows/declarations.proto`), `FillExclusion.members`
  (`ledare/layout/stick/expansion/expansion.proto`) and the drawing's record of
  them (`ledare/layout/draw/placed.proto`), which the expansion's text and the
  layout view's statements read.
- **The placement finds a row's group by its devices**
  (`ledare/layout/rows/native.rs`, `fill_groups`: the first group that holds any
  device of the row). Were a capacitor in two groups, every row of it would be
  taken for the first group's, and the rows would keep no exclusion's space
  between the two, silently.
- **The drawing refuses a member in two statements**
  (`ledare/layout/draw/applied.rs`), and `finish` draws a statement's area
  (`ledare/layout/draw/finishing_checks.rs`, `excluded_areas`): of members that
  are all placed blocks, their stated areas bridged where nearer than the
  exclusion's space; of any other, one box over every passive row that holds a
  member and every block's area. A box covers whatever stands between: a row
  between its rows, a row of placed blocks with exclusions of their own, another
  frame's rows beside it.
- **`finish` holds the exclusion's space on every shape of the layer in the
  finished cell,** its placed blocks' among them, merged as the deck reads the
  layer
  ([layout_library.md](../../internal/decisions/layout_library.md#resistors-capacitors-and-diodes),
  "A block states where the foundry's fill is kept out, ..."). Shapes that touch
  are one piece to it, so a box that runs into another statement's area, or into
  a block's that it doesn't name, breaks no space and is refused by nothing. It
  names only its own drawing's statements. A cell drawn elsewhere has no shapes
  to read.
- **DE.3 is a comment.** `pdks/gf180mcuD/gf180mcuD.txtpb` states DE.4's 20 µm as
  the layer's space and DE.3's 15000 µm² in a comment only; the pinned deck
  refuses a merged shape of more than that, and allows exactly it
  (`third_party/drc/gf180mcuD/deck_test.py`). The descriptor has the shape of
  such a figure already, `SharedPlateLimit`, a rule's name and an area
  (`ledare/pdk/pdk.proto`).
- **Two decisions rejected the split for want of a block that needed it:**
  "splitting the NDMY of a capacitor larger than DE.3 allows (more code for
  capacitors of 30 pF and more, which no block has)"
  ([layout_library.md](../../internal/decisions/layout_library.md#resistors-capacitors-and-diodes),
  "MIM capacitors keep the foundry's fill out from under them."), and "every
  unit of a capacitor in one `exclude_fill` row by row, as two statements"
  ([routing.md](../../internal/decisions/routing.md#procedural-layouts), "A row
  of capacitor units is a script's word, ..."). The 12-bit array's MSB is 111.7
  pF.
- **MIMTM.11 holds where bottom plates are joined on their own metal.** It caps
  the top plate over one merged piece of the bottom plate's metal at 10,000 µm²,
  which `finish` measures already (`ledare/layout/finish/shared_plates.rs`).
  Each unit of a row of units has a bottom plate of its own
  (`ledare/layout/devices/passives.rs`), so the limit is met by a bit's wiring,
  not its units: a track on the plates' metal that joins more than 400 of the
  smallest units is refused, and one on another metal isn't.

### A subcell owns a device whole

- **The call tree.** `ledare/layout/model/cuts.rs` gives each device one owner,
  refuses a second drawing of it, refuses a pair of the schematic's whose
  members have two owners, "as no statement holds a point of one solve against
  one of another", and lets a subcell waive (`allow_unrelated_conductors`) only
  a group whose every member its own rows draw: a callee's is another drawing's.
  Both front ends share it.
- **A part lists device names, without counts**
  (`ledare/layout/model/part.proto`), and a subcell's lists hold its callees'
  too (`ledare/layout/procedural/plan.rs`, `parts_of`;
  `ledare/layout/stick/frontend/parts.rs`). A net crosses a subcell's cut where
  a device that it doesn't own has it (`Circuit::outside`). A capacitor drawn in
  part would be owned, so a net that only the units of one capacitor in two
  subcells join would be found to cross no cut.
- **The placement holds one drawing's units to the whole multiplier**
  (`ledare/layout/rows/native.rs`, `units_counted`), and holds a capacitor that
  isn't square to one quarter-turn parity across that drawing's rows only. Its
  tally of a row of units counts the pattern's places, not the plates drawn.
- **`finish` credits a subcell with the whole device, twice over, from its
  part.** Its count of a device adds the schematic's whole count where any
  placed subcell's part names it, keeping one owner a name
  (`ledare/layout/draw/finishing.rs`, `owned` and `fingers`), and the flatten's
  records add each owned device's whole count once for each subcell whose part
  names it (`ledare/layout/draw/finishing_records.rs`).
- **What a placer is given of a subcell** is its part and its cells
  (`ledare/layout/layout.bzl`). The finished drawing's own tally of devices is
  in the drawing's file (`ledare/layout/draw/finishing_files.rs`), which a
  placer isn't given.
- **A cell records the plates that it turns** (`ledare/layout/cell.proto`,
  `TurnedDevice`: a device once, its turn, its mirror, and a capacitor's turned
  plates). A subcell's cell records every passive that its subtree draws,
  whatever its turn, as a placement may yet turn it, and each flatten composes
  the records with the placement (`ledare/layout/draw/finishing_records.rs`;
  `ledare/layout/subcells.py`). Only the block's own cell keeps those alone that
  stand a quarter turned. The flat extraction and the recognition read the
  block's cell and take every plate in its record as turned a quarter
  (`ledare/layout/devices/turned.rs`; `ledare/signoff/passive_units.rs`); the
  readers of a cell's turned devices' names take each once
  (`turned::by_module`).
- **The centroid guard reads each row's places of each member**
  (`ledare/layout/rows/centroids.rs`), once the script has run. The host gives
  it a row of transistors' and a row of capacitor units' and nothing of a row of
  cells or of a whole capacitor (`ledare/layout/procedural/centroids.rs`), and
  it skips a group of which a member has no place in the drawing. So neither a
  gap between tiles nor one inside a tile is held by anything before the
  matching test, where the decision holds the check "at every size that the
  statements do"
  ([routing.md](../../internal/decisions/routing.md#stick-diagrams), "A group in
  several rows across a derived gap is declared symmetric top to bottom."). A
  row of cells stands in a layout of one frame: frames side by side refuse it
  (`ledare/layout/rows/native.rs`).
- **A pair in a subcell.** A subcell that draws both members of a pair in a
  mirrored row of units carries that axis at its x = 0, stands alone in its row
  of cells, where the placement stands its x = 0 on the row's axis
  (`ledare/layout/rows/instances.rs`), and its own rows' check holds the row's
  images to the schematic's pairs. Its parent credits it with every pair of
  which it owns both members, by ownership (`ledare/layout/rows/inputs.rs`), and
  asks nothing more of a device once any row pictures it. A drawing's own rows
  may picture a pair top to bottom too, by `images`, which is about another
  axis; inside a subcell that is refused
  ([capacitor_pairs.md](capacitor_pairs.md)).
- **After the flatten the block is one cell on the block's nets**
  ([layout_library.md](../../internal/decisions/layout_library.md#hierarchy-and-pins),
  "A layout flattens each subcell of its stick diagram as `finish`'s last step,
  ..."), so the matching test's recognition, the electromigration check, LVS and
  the post-layout mapping read one capacitor a bit, as from a layout without
  subcells, once the counts and the records of turned plates are right.

## The design

### Passives in parallel are dealt their units (step 1)

The mapping reads a card: its cell, its nets in order, its width and length. It
pools the schematic devices that a card can't be told apart among, which nothing
after it needs told apart.

|  | Key |
| -- | -- |
| A capacitor | Cell, top and bottom plates' nets in order, size |
| A resistor | Cell, its two ends either way round, body net, size |

The scope is the flat netlist: the block's nets, and children's devices by their
paths. A pool is the schematic devices of one key, and its units are as many as
its members' multipliers together. A device alone on its key is a pool of one,
so there is one path.

| Case | Result |
| -- | -- |
| Two capacitors of one size, the same plates' nets | One pool, dealt |
| Two capacitors of two sizes on the same nets | Each its own |
| Two capacitors back to back | Two devices, by the cards' order |
| Two resistors of one size and body net, on the same nets either way round | One pool, dealt |
| Two resistors of one size on two body nets, or of two cells | Two devices, by the body net or the cell |
| Tied-end dummies of one size, of either kind | One pool, dealt (refused today) |
| A child's capacitor whose two ports its parent joins | Tied-end on the flat nets: pooled with the others of its size on that net |
| Two children's capacitors on the same nets of their parent | One pool, dealt |

- **The mapping.** Each card of a cell that varies, as today, has its candidates
  from `names.matched` narrowed to those of its width and length and, for a
  capacitor, of its ends in the card's order. The width is the class's
  parameter's, or its fixed width where the class states none, and both are read
  as LVS reads them, in whole nm. A pool's cards must be as many as its
  multipliers' sum, one error for the pool otherwise, and they are dealt in the
  netlist's order to its devices by name, each as many as its multiplier. The
  pools are the schematic's, so one with no card at all is found too: the names
  check, whose key has no size or order, doesn't miss it. Refused, each a
  `PlacesError` that names the card: one without its class's width or length,
  and one of no candidate's size, naming the sizes. A card with an `m` is the
  extraction's to refuse, as today, and a card that `names.matched` leaves out
  the names check's. The mapping runs for nominal tests as today, so its
  refusals are theirs too.
- **What dealing keeps.** Each schematic device's indices, 0 to its multiplier
  less one, are each dealt to exactly one card of its pool, so the pool's cards
  take the same set of draws as its devices had before layout. That is all the
  mapping can keep, and all that one device's units keep today. The pool's
  response is the same to first order where its cards stand on one node; in an
  extracted netlist they stand on different nodes of the nets' resistor
  networks, as a single device's units do, so which card takes which draw moves
  the response by what the wiring between them does. The step tests the
  identities, not a simulated total.
- **What doesn't change.** `names.matched`, the names check, the extraction, and
  every sign-off check: none reads this mapping.

### A fill exclusion names rows (step 2)

- **The statement.** `exclude_fill(row, ..., why = ...)` reads as today, each
  row named once over the script's calls. The rule that a statement names every
  row of a capacitor goes: a capacitor's rows may be in several statements, or
  some in none, each unit keeping its own exclusion as today.
- **What a statement draws** is as today: of placed blocks alone, their areas
  bridged where nearer than the space; of anything else, one box. A diagram's
  row of cells that places a subcell gives no member, as today.
- **A statement's area holds what it names.** `finish` refuses a statement whose
  area, a box or a bridge, overlaps or touches an exclusion that another
  statement states, a row's units' that another names among them, or one that a
  placed block states which the statement doesn't name. It names both. It reads
  the areas as drawn, so it holds whatever the rows' order, a row of cells
  between two passive rows, and frames side by side. A passive row that no
  statement names is covered as today, as a rail between two rows of a capacitor
  is.
- **An early word where the rows show it.** A statement that names a passive row
  draws one box from its first row to its last. Where another statement's
  passive row stands between them in one frame's stack, the host says so at the
  statement, before anything is drawn. A statement of placed blocks alone draws
  bridges, which may leave another's row between them untouched, so the host
  says nothing of it and `finish` decides.
- **The messages** carry the passive rows' names beside the members:
  `FillGroup.rows`, `FillExclusion.rows` and the drawing's record, with its
  replay, the expansion's text and the layout view. The placement finds a
  passive row's group by its name, the drawing refuses a row in two statements
  where it refused a member, and `excluded_areas` unions the rows that a
  statement names.
- **The space between groups** is the exclusion's own, 20 µm on gf180mcuD, which
  the stacking keeps already between passive rows of two statements.
- **A capacitor in several exclusions isn't compact.** The matching test's
  compactness holds the widest gap between a group's rows of plates to 5 µm
  (`ledare/signoff/matching/matching_measures.rs`, `GAP_NM`), and the space
  between two exclusions is four times that. So an array past DE.3 falls short
  of compactness at the precise level by the PDK's own rules, as the capacitor
  array of this repository does already for its 8.98 µm channels, and its block
  lists the shortfall in its exceptions file with that reason. The intent stays
  precise and the report measures the whole group; nothing here loosens the
  rule.
- **The largest exclusion.** The descriptor states it,
  `LayoutRules.fill_exclusion_limit`, a rule's name and an area in nm² as
  `SharedPlateLimit` is (gf180mcuD: DE.3, 15000 µm²; sky130A none). `finish`
  takes every shape of the exclusion's layer in the finished cell where it
  stands, the units' own, the statements' boxes and its placed blocks' and
  subcells' at any depth, merges them as it merges the bottom plates' metal for
  the shared plate's limit, and refuses each piece whose area, the union's, is
  more than the limit. It names its own drawing's statements whose boxes are in
  the piece, and a placed cell's shapes by the cell's path. A cell drawn
  elsewhere has no shapes to read, so its exclusion isn't counted, which DRC
  still finds.

### A subcell draws some of a capacitor's units (step 3a)

Only a capacitor drawn by rows of capacitor units is drawn in part. Each place
of such a row is one unit with a bottom plate of its own, so nothing of the
device is shared between two drawings but its nets. Every other device stays
whole, in a script and in a diagram, which has no rows of units. A capacitor
that a row of its own (`capacitors`) draws anywhere in the tree is whole, and
units of it elsewhere are refused.

**Three counts**, of each capacitor in each drawing:

| Count | What | Carried by | Held by |
| -- | -- | -- | -- |
| Own | The units that the drawing's own rows are to draw | The placement's request | `units_counted`: its rows' patterns hold exactly these |
| Subtree | Its own and its callees' subtrees', as planned | `Part.units`, a device and its count | The cut's ports; the call tree; the centroid guard |
| Drawn | The top plates on the capacitor's nets among the finished drawing's shapes | The finished cell's record of them, `Geometry.units`, which a placer is given with the cell | Its own `finish`, and its placer's |

**The drawn count is the evidence, and the plan is what it is held to.** It is
counted from shapes, not from patterns: a drawing's `finish` finds the top
plates among its own shapes, as the recognition finds them, by their layers,
their plates' nets and their size, and holds their number to its own count.
Capacitors that it can't tell apart so are counted together and held to their
counts' sum. For each subcell that it places it reads the count in that
subcell's cell, which that subcell's own `finish` wrote, holds it to the
subcell's part's subtree count, refusing a difference by the placement's name,
and only then adds it. It writes its own sum in its cell, which its placer reads
the same way; the block's is held to the multiplier. So no drawing is credited
by its part or by its patterns, and a subcell with a plate missing is refused
where it is drawn, and one whose record is other than its plan where it is
placed.

`Part.devices` keeps naming every device that the subtree draws, in whole or in
part, so its readers that ask only whether a subcell has a device read as today:
whether it stands alone, and which pairs it has a member of. A device without an
entry in `units` is whole. A diagram's parts have none. The readers that took a
name for the whole device change:

- **The cut's ports.** A capacitor whose subtree count is less than its
  multiplier is outside the cut too, so both of its nets cross it. A subcell
  that doesn't export such a net is refused when it runs, as today.
- **The call tree** sums each capacitor's own counts over the block's layout and
  every subcell, and refuses a sum other than its multiplier, naming each
  drawing's count. It holds a capacitor that isn't square to one quarter-turn
  parity across them, each subcell's turn composed with its placements': a
  quarter and three quarters agree, a quarter and none don't.
- **`finish`** adds each placed subcell's drawn count where it added the whole
  count, in its own count and in the flatten's records, each placement its own.
- **A waiver.** A subcell waives a group only where its own rows draw every unit
  of every member, as its own rows draw every member today. One that holds the
  whole group through its callees doesn't, as today. A group in tiles is the
  block's own layout's to waive, as a group that several layouts draw is today,
  so a tile's own conductors over its units are no waiver's
  ([signoff.md](../../internal/decisions/signoff.md#the-matching-test), "A
  drawing's waiver of a matched group's keep-off covers that drawing's
  conductors alone: ..."). A placed block's group, named by its members' paths,
  is waived as today.
- **The record of turned plates** keeps its two meanings. A subcell's cell holds
  every plate that its subtree draws, with its turn, whatever it is, since a
  placement may yet turn it: an upright plate in a subcell placed a quarter
  turned stands a quarter turned, and two quarters make a half. The block's own
  cell holds the plates that stand a quarter turned and no others. In both, the
  record holds a device once for each turn and mirror that its units stand at,
  where today it holds it once: a drawing's own rows are recorded so, and each
  flatten unites the plates of entries of one device, turn and mirror. The flat
  extraction and the recognition read the block's cell, a plate's presence,
  which is unchanged.

**The centroid guard** holds the tiles as it holds rows. A group here is one
whose rules place its members across y, as the decision has it.

- **Every drawing's guard counts what stands in its rows,** a script's in the
  procedural host and a diagram's in Stick's expansion, which share the check
  (`ledare/layout/rows/centroids.rs`): in both, a row of transistors' places, as
  today, a row of cells' subcells' subtree counts and a whole capacitor's row's
  units; and in the host alone, as a diagram has no rows of capacitor units, a
  row of units' places, as today. A subcell's subtree count is, of a capacitor,
  its units, and of a MOSFET that the subtree draws, its fingers times its
  multiplier. Stick's expansion reads a row of cells' subcell's part, which the
  diagram's resolution carries, and each device's fingers or units from the
  circuit. A MOSFET stands whole in one drawing, and the guard reads each
  member's share of its own count, so a member is never counted in places in one
  row and in fingers in another. So where a drawing's subtree holds every unit
  of a group, in a block or a subcell that places tiles, a gap between its rows
  that the lowering derives is refused where the members stand on its two sides
  in unequal shares, as between two rows of units today.
- **The groups that it covers** are groups of capacitors and of MOSFETs, in one
  drawing or split across subcells; a group of two kinds is refused by the
  intents' validation already. A group of resistors stays unguarded, as on
  `main`, even inside one drawing, as no guard counts a row of resistors: the
  host gives the guard a row of transistors' places and a row of capacitor
  units' and no other row's (`ledare/layout/procedural/centroids.rs`, lines 124
  and 129 at `ad321d8c2`), and Stick's guard, before step 3a, read a diagram's
  rows of transistors alone (`ledare/layout/stick/expansion/symmetry.rs`,
  `check_centroids`, line 1214 at `ad321d8c2`); step 3a adds rows of cells and
  whole capacitors' rows to it, and no row of resistors. A probe on the host's
  fixture circuit shows it: R0 and R1, a group that asks for a common centroid,
  in two rows of resistors across a gap that the lowering derives, are accepted,
  where M1 and M2 in two rows of transistors so are refused. A guard of resistor
  rows is [left for later](#left-for-later).
- **A subcell whose subtree holds some of a group's units and not all of them
  pins every gap between its rows,** and is of one frame, a group of capacitors
  or of MOSFETs alike. Its own guard can't judge a gap: it moves the subcell's
  rows and every row beyond the subcell in its placer, which the subcell doesn't
  see, and the placer sees the subcell as one count. A pinned gap moves nothing.
  So a tile is pinned, and so is a subcell that places tiles of one member where
  another's stand outside it. This is the rule that rows of units in unequal
  shares meet already. It is refused where the subcell's `place_rows` draws,
  which has the schematic's groups, the part and the gaps as stated; the plan's
  run stops before the gaps are built. A diagram's subcell is refused where its
  expansion runs, which has its part and its rows as placed. So
  `current_dac_bits`, whose slices `bit(i)` each draw one source of the sources'
  precise group, M0 to M6, side by side in a row of cells, pins each slice's
  gaps, switches to tap and tap to source; and its block pins its gap from the
  reference row of M0 to the slices, across which the row of cells now counts
  the slices' fingers, the members wholly on its two sides.
- **A subcell whose subtree holds none of a group's units** is as today.

### A paired capacitor in tiles (step 3b)

A pair may be drawn in part where every drawing that draws units of either
member pictures the pair about the vertical axis at its x = 0.

- **A part states the pairs that it pictures about that axis.** A subcell
  pictures a pair where its own rows that draw units of a member are mirrored
  rows of units, whose check held every unit of one member to a unit of the
  other as its image; and each of its callees that draws units of either
  pictures it, standing alone in its row, turned no quarter. It needs one of the
  two at least. The cut rule that a subcell that draws a pair has an axis reads
  so of one that draws units of a member.
- **One axis for every contribution.** A pair that a drawing's rows picture top
  to bottom, by `images`, is pictured about another axis, and that evidence
  doesn't join a tile's. So a drawing that places a subcell that draws units of
  a pair's member, and whose own rows draw units of it too, pictures it by
  mirrored rows; `images` over those rows is refused, naming the row and the
  subcell. A layout that draws the whole pair in its own rows pictures it either
  way, as today.
- **The parent asks it of every contribution.** For each pair, each of its own
  rows that draws units of a member pictures it, and so does each subcell that
  it places whose subtree draws units of either. One that doesn't is refused,
  naming it, where today any one row that pictures the pair answers for all.
- **So each tile is a mirrored row of units,** alone in its row of cells, and
  the tiles stand in a column on the block's axis. The call tree's rule becomes
  that every drawing that draws units of one member draws as many of the other.
  The rules that a subcell with an axis stands alone and is turned no quarter
  stay.

Tiles side by side about one axis, and rows paired top to bottom across tiles,
stay refused ([Left for later](#left-for-later)).

### The refusal says what to write (step 3a)

The recognition's refusal of two capacitors on the same plates' nets the same
way round stays, and its words gain what the schematic's author can do where one
capacitor can stand for the two: they are of one cell and size. Two back to back
are recognised as today, and two of two sizes are refused without the advice.

```text
top plate at (-58, 254.86)-(-53, 259.86) um (from top to b6) is C6_1 or C6_10,
which are on the same nets: the units of parallel capacitors can't be told
apart; they are of one size, so write one capacitor with their multipliers'
sum, which a layout may draw in several subcells and fill exclusions, unless
an intent needs the two apart
```

The docs say the same of a schematic: two capacitors of one cell and size on the
same plates' nets the same way round, or two resistors of one cell, size and
body net on the same two nets, are one device with a multiplier, where no intent
needs the two apart; an intent that named both for no other reason names the
one, or goes.

## Steps

Each is a merge request or two and leaves `bazel test //...` green. The
downstream project stays on its pinned Ledare until all have landed, so no step
keeps a path open for it meanwhile.

- **Step 0: the docs say the limits.**
  [layout.md](../../layout.md#fill-exclusion) and
  [procedural_layouts.md](../../procedural_layouts.md#rows-of-capacitor-units)
  say that one `exclude_fill` draws one shape over its rows, at most DE.3's area
  on gf180mcuD; [layout_coverage.md](../../layout_coverage.md) and
  [intents.md](../../intents.md) say which passives in parallel in one module
  the matching test refuses, two capacitors on the same plates' nets the same
  way round and two resistors on the same two nets, that until step 1
  post-layout simulation refuses those and more, and that two alike are written
  as one device. Docs only; each later step rewrites its part.

- **Step 1: post-layout units.** `places.py`, its tests, the decision and
  [simulations.md](../../simulations.md). Independent. Gate:
  [Acceptance](#acceptance), step 1; every existing block's post-layout decks
  byte-identical.

- **Step 2: fill exclusions by row.**

  - **2a. The descriptor's figure and `finish`'s refusal of the largest.** It
    reads the shapes as drawn, so it is independent of 2b.
  - **2b. Rows in the statement's messages,** the placement, the drawing and
    `excluded_areas`; `finish`'s refusal of a statement that holds another's;
    the diagram's form, which names rows already.

  Gate: [Acceptance](#acceptance), step 2; every existing layout's GDS and cell
  library byte-identical. The messages that gain a field change.

- **Step 3: units in subcells.**

  - **3a. Counts,** the cut, the call tree, the placement, the guard, `finish`
    and the flatten; and the recognition's words, which from here on say what a
    layout can draw.
  - **3b. A pair in tiles.**

  Gate: [Acceptance](#acceptance), step 3; every existing layout's GDS
  byte-identical, as none draws a capacitor in part and `current_dac_bits` pins
  the gaps that the guard refuses free at the widths that its lowering solves
  today. The cells that gain a record change.

## Acceptance

Step 1, in `ledare/layout/places_test.py` and beside
`framework_tests/private/mismatch_units_test.py`:

- Every case of the table under
  [the design](#passives-in-parallel-are-dealt-their-units-step-1), with its
  result.
- Two capacitors of multipliers 3 and 1 in one pool, their four cards in an
  order that interleaves them: each device's indices are each dealt to one card,
  and the deck names the same set of draws as before layout.
- A pool with too few or too many cards is one error that names the pool; so is
  a pool with none where another on the same flat nets, of another size or the
  other way round, has its cards.
- A card without a size and one of no candidate's size, each refused by its
  name; a card that no device's key matches, left to the names check as today; a
  cell that doesn't vary, left out as today.
- A block of two children whose capacitors its nets join in parallel, the
  downstream leaf construction's shape, runs its spec after layout, nominal and
  with Monte Carlo samples; its matching test passes as today.

Step 2, on gf180mcuD:

- **The largest exclusion,** on a fixture PDK with a small limit: a piece of
  exactly the limit passes and one grid step more is refused; two shapes that
  share an edge are one piece, and two that overlap count their union once; a
  piece with a hole counts no hole; a statement's box that bridges two placed
  cells, one inside another, is one piece with them, and the refusal names the
  statement and the cells' paths. Two shapes that meet at a corner are held as
  the pinned deck holds them, which a deck test states.
- **Rows:** an array of one capacitor a bit, 8 bits of the smallest unit, in one
  layout with its rows in several statements, draws through DRC, DE.3 and DE.4
  among it, and LVS. Its matching test measures the group at the precise level,
  each bit one member over every statement's rows, and finds compactness short
  by the 20 µm between the groups, which the fixture's exceptions file lists
  with that reason, and any other rule that its pattern falls short of, so that
  the test passes on what is listed and nothing else. A capacitor in two
  statements keeps 20 µm between the two groups' rows.
- **Refused, each naming both:** a statement over the first and third rows where
  another names the second, at the statement; a statement of passive rows above
  and below a row of placed blocks that state exclusions of their own, which it
  doesn't name; two statements in frames side by side whose boxes overlap.
- **Accepted:** a statement over two rows of a capacitor either side of a rail,
  and a statement of a block and a passive row, one box, each as today; a
  statement of two rows of placed blocks far enough apart that it draws no
  bridge between them, with another statement's row between them.
- **A diagram and a script** that state the same rows draw the same exclusions.

Step 3, the same array drawn in tiles:

- Through DRC, LVS, the matching test, the symmetry test, which compares the
  group, and the spec after layout with its Monte Carlo samples, each with one
  capacitor a bit. The matching test measures the whole group across the tiles,
  and its exceptions file lists compactness for the 20 µm between the tiles'
  exclusions, as in step 2.
- **Nested counts:** a capacitor of four units, one drawn by the block's own
  layout, one by a subcell, one by that subcell's callee and one by a sibling,
  draws through LVS.
- **A net inside a subtree:** a capacitor of two units, one drawn by a subcell
  and one by its callee, and a net that it and another device of the subcell's
  alone join: a port of the callee and none of the subcell.
- **Refused by the plan,** each naming the drawings: units that sum to other
  than the multiplier; a capacitor that isn't square, turned a quarter in one
  tile and not in another; a capacitor in a row of its own and in units
  elsewhere. **Refused when the subcell runs:** a net of a capacitor drawn in
  part that it doesn't export.
- **Refused by `finish`, past the plan and the patterns:** a drawing with one
  plate left out of its shapes while its pattern and its plan agree, at its own
  `finish`; a subcell's cell whose record is other than its part's count, at its
  placement, in a tree whose plan sums to the multiplier; and the same one level
  down, which the subcell that places it refuses.
- **Turned:** a capacitor that isn't square, a quarter in one tile and three
  quarters in another, through LVS and an extraction that writes the schematic's
  width and length; one upright in a subcell that a wrapper places a quarter
  turned, read as turned; one a quarter turned in a subcell that a wrapper
  places a quarter turned, read as not; a square one in four tiles at the four
  turns, whose quarter and three-quarter plates are in the block's record and
  whose upright and half-turned ones are in none.
- **The guard:** two rows of tiles with a member in unequal shares across a free
  gap, refused, naming the group and the gap, and accepted with the gap pinned;
  a free gap inside a tile, refused at the tile; a subcell that places two tiles
  that hold all of one member, with another member's tiles beside it, refused
  for its free gap; a group of a whole capacitor's row and tiles, counted; a
  group of MOSFETs split across subcells, each member in a subcell of its own,
  refused for a subcell's free gap and accepted with it pinned, and the two in
  two rows of cells across a free gap, refused at that gap, their fingers
  counted. `current_dac_bits` pins its three gaps,
  `exact_gap("reference", "bits", ...)` in its layout and
  `exact_gap("switches", "tap", ...)` and `exact_gap("tap", "source", ...)` in
  `bit(i)`, at the widths that its lowering solves today, which differ by PDK
  and are shared by all five slices, and stays in the byte-identical gate on
  both PDKs, which a change of its geometry fails; such a change is shown, with
  its golden and its exceptions, in the step's request.
- **The recognition's refusal** of two capacitors of one size on the same
  plates' nets the same way round gives the advice; of two sizes it doesn't; two
  back to back are recognised, as today.
- **A waiver** of the group in a tile, refused; in a subcell that holds the
  whole group through its callees, refused; in the block's own layout, accepted,
  with a tile's conductors named as what no waiver covers.
- 3b: a pair in two mirrored tiles in a column, through the symmetry test, and
  the same through a subcell that places the two; a second tile that draws as
  many units of each member in a row without an axis, and one whose mirrored row
  gives a member itself as its image, each refused naming the second tile; a
  layout whose own rows picture the pair top to bottom beside a tile that
  pictures it about its axis, refused naming the row.

Each new target states its size and timeout beside it.

## What it changes of the decisions

Each entry is rewritten by the step that changes it, not by this proposal.

| Entry | Change | Step |
| -- | -- | -- |
| [signoff.md](../../internal/decisions/signoff.md#the-matching-test), "A group of resistors or of capacitors is measured by the same rules, ..." | Stands; adds why passives in parallel in one module stay refused, and that the refusal says what to write | 3a |
| [ledare/toolbox/ngspice/docs/decisions.md](../../../ledare/toolbox/ngspice/docs/decisions.md#the-simulator), "Mismatch is dealt by device: ..." | A passive's units are ranked in the netlist among those of its pool, of its size and, of a capacitor, its ends' order; what dealing keeps is the set of draws; "ranking a resistor's or capacitor's units by place" stays rejected | 1 |
| [signoff.md](../../internal/decisions/signoff.md#net-names), "Extraction checks the labels against the schematic." | Stands: devices in parallel on the same nets are one | 1 |
| [layout_library.md](../../internal/decisions/layout_library.md#resistors-capacitors-and-diodes), "MIM capacitors keep the foundry's fill out from under them." | "Splitting the NDMY of a capacitor larger than DE.3 allows" is no longer rejected: a block has one; the descriptor states the limit and `finish` holds it | 2 |
| [layout_library.md](../../internal/decisions/layout_library.md#resistors-capacitors-and-diodes), "A block states where the foundry's fill is kept out, ..." | A statement names passive rows; a capacitor's rows may be in several; a statement's area holds no exclusion that another states or that a block it doesn't name states | 2 |
| [routing.md](../../internal/decisions/routing.md#procedural-layouts), "A row of capacitor units is a script's word, ..." | "Every unit of a capacitor in one `exclude_fill` row by row, as two statements" is no longer rejected | 2 |
| [routing.md](../../internal/decisions/routing.md#stick-diagrams), "A subcell's part is a cut of its block's circuit, ..." | A part counts the units that its subtree draws of a capacitor in rows of units; such a capacitor drawn in part is outside the cut too | 3a |
| [layout_library.md](../../internal/decisions/layout_library.md#hierarchy-and-pins), "A layout flattens each subcell of its stick diagram as `finish`'s last step, ..." | A cell records the plates that `finish` counted of each capacitor, and a placer credits a subcell with that, held to its part; the record of turned plates holds a device once for each turn and mirror | 3a |
| [rows.md](../../internal/decisions/rows.md#rows), "A row of capacitor units draws one unit of a capacitor of the schematic at each place of its pattern, ..." | A drawing's rows hold as many units as its own count; a quarter-turn parity holds across the tree | 3a |
| [routing.md](../../internal/decisions/routing.md#stick-diagrams), "A group in several rows across a derived gap is declared symmetric top to bottom." | In both front ends, the procedural host and Stick's expansion: a row of cells counts its subcells' units of a capacitor and fingers of a MOSFET, and a whole capacitor's row its units; a subcell that holds some of a group's units and not all, a group of capacitors or of MOSFETs, pins its gaps; groups of resistors stay unguarded | 3a |
| [signoff.md](../../internal/decisions/signoff.md#the-matching-test), "A drawing's waiver of a matched group's keep-off covers that drawing's conductors alone: ..." | Stands; a group of which a subcell draws a member in part is several layouts' | 3a |
| [routing.md](../../internal/decisions/routing.md#native-rows-and-frames), "A row of cells places the schematic's instances as the cells that their ..." | A subcell is credited with the pairs that its part pictures about its axis, and every drawing that draws units of a pair's member pictures it so | 3b |

## Risks

- **What reading can't show.** The lists under
  [Where the code stands](#where-the-code-stands) come from reading. A reader
  that they miss changes a step's size, not the design. Step 3a's list is the
  longest and the likeliest to be short.
- **Step 3a's misses are silent.** A net that crosses no cut, a count credited
  from a plan or a pattern and a guard that skips a group each pass without a
  word. Each has a refusal in [Acceptance](#acceptance), the count's with a
  plate left out of the shapes, so that the fixture, not the reading, shows it
  closed.
- **A schematic with passives in parallel in one module still can't finish**
  where the recognition runs. That is today's limit, kept, and the proposal's
  claim is only that no layout asks for such a schematic any longer.
- **Step 2 refuses what draws today.** A statement whose box runs over another's
  area, or over a block's that it doesn't name, draws today. Reading finds none
  in the repository's blocks: the capacitor array has one statement over its
  rows, and the DAC's comparator one over both arrays. The step's gate shows it.
- **An exact size.** Step 1 tells candidates apart by width and length in nm,
  which rests on the extraction writing the schematic's size, as LVS's
  comparison of capacitors does today. A PDK whose extraction rounds would
  refuse, loudly.
- **A large array isn't compact as the matching test measures it.** Each
  exclusion is at most DE.3's area and 20 µm from the next, against
  compactness's 5 µm, so every array past DE.3 lists that shortfall. Whether 20
  µm between tiles costs matching that the array's spec then shows is the
  block's to measure, after layout and with a gradient where its spec has one;
  the proposal makes the layout drawable and says nothing of how well it
  matches.
- **Pinned gaps in tiles.** A tile whose routing needs more room than its pinned
  gaps give fails its lowering, where a free gap would widen. Rows of units in
  unequal shares meet that today. A slice of MOSFETs that holds part of a group
  pins its gaps too, as `current_dac_bits`' slices do.
- **The limits past these.** A tiled array of thousands of units meets the
  matching report's memory, the electromigration mesh, and the lowering's
  message sizes, each reported downstream and none this proposal's. On gf180mcuD
  an exclusion more than 80 µm on both sides near transistors also asks for a
  substrate tie between them (DCF.11b), in a parent; and a bit's wiring on the
  plates' metal meets MIMTM.11 past 400 of the smallest units.

## Open questions

1. **Where the largest exclusion is stated.** On `LayoutRules`, with its rule's
   name, as `SharedPlateLimit`; or on the layer, beside its least area. Leaning:
   `LayoutRules`, as the refusal names the rule.
2. **Units for every post-layout test.** `_annotated` asks for the units of a
   test that deals no mismatch. Unchanged here; with step 1 it no longer
   refuses.

## Not chosen

- **Reading each plate's device from the drawing's record**, as
  `cdac-matching-parallel-passives` asks. The check would trust the code that it
  checks, which the matching decision rejects; and a piece's own centroid is a
  fact about names, not about silicon.
- **Pooling passives in parallel in the recognition, and listing a group with
  such a member as not checked.** Three revisions had it, the last of capacitors
  alone. Each review found another reader that a pooled block would finish on
  with a figure that isn't its own
  ([above](#passives-in-parallel-in-the-sign-off-checks)): the same wiring
  rule's inlets, the strips' shares, the drops' sum, the matched cuts, the
  routing's items, then compactness, the recognition's own gate and the plates'
  shares. Today's refusal is whole and loud, and with steps 2 and 3 no layout
  needs what it refuses.
- **Refusing a matched group of passives in parallel where the circuit is
  validated.** It reaches blocks without a layout, in two validators, the Rust
  one and the Python one, and a group of two capacitors in parallel beside a
  `symmetric` pair of the two states something.
- **Dealing by cell and nets alone**, the downstream patch. Wrong for two sizes
  on one pair of nets, and for two capacitors back to back.
- **Mapping extracted passives by where they stand.** The extraction has their
  points, but writing them changes every extracted netlist, which the decision
  rejects, and units of one size in parallel are interchangeable.
- **Holding fill statements apart by their rows' order alone.** A row of cells
  between two passive rows, and frames side by side, have areas that the order
  doesn't show; and blocks' bridges may leave a row between them untouched.
- **Splitting a capacitor's exclusion inside `finish`.** The 20 µm between the
  pieces changes the placement and the routing, which are done by then.
- **Step 2 alone.** One layout of a 12-bit array is one lowering, which the
  downstream block measured at 228 s for 8 bits against 23 s in tiles.
- **A child block a tile.** It changes the schematic's hierarchy to suit the
  layout, and joins the tiles' capacitors in parallel across instances.
- **Crediting a subcell with its part's count, or with its rows' patterns'.** A
  subcell that draws other than its plan would pass wherever the plan sums
  right, and one with a plate dropped in the drawing wherever its pattern is
  right.
- **Leaving the gaps between tiles to the matching test.** The decision holds
  the guard at every size that the statements do, not at the one drawn.
- **Pinning only the subcells that draw a capacitor in part.** A subcell that
  holds all of one member through its callees has a gap that moves that member
  against the others outside it.
- **A part that states its free gaps, judged by its placer** (precise free
  gaps), the user's first choice after step 3a's part 2 was reviewed. A gap in a
  subcell moves more than its own rows: its row of cells stands its cells by
  their finished boxes, their bottoms level and side by side as the rules
  between their facing shapes allow, so the gap may lift the rows beyond the row
  of cells, carry a neighbour across x, and move the edge that the row aligns. A
  sound version keeps a subcell's gaps free only where it stands alone in its
  row of cells, turned no quarter, draws nothing beyond its outer rows, can't
  move across x and has one frame; any other subcell that holds part of a group
  pins every gap anyway, and it adds refusals of group-free subcells that move a
  split group's cells, which blanket pinning doesn't make. It would spare no
  existing layout: `current_dac_bits` pins the same three gaps either way.
- **Capacitor groups only.** A group of MOSFETs split across subcells would stay
  unguarded, as the DAC's sources across its slices are on `main`, where the
  guard holds the same group in one drawing's rows of transistors.
- **Keeping only quarter turns in a subcell's record.** A placement may turn an
  upright plate a quarter, which a record that left it out couldn't say.

## Left for later

- **Passives in parallel in one module, through the sign-off checks.** It takes
  one identity of a passive in parallel for every reader: the recognition's, by
  size, order and, of a strip, class and distinguishing markers; the inlets' for
  same-size, same-class parallel passives in one module (so `same wiring` tells
  their units apart); compactness's allowed devices; an item of the routing over
  resistors that names a pool; and the recognition run whatever groups are
  checked (matched cuts already isolate parallel resistors by size and
  distinguishing markers, verify strip counts against multiplier, and refuse
  indistinguishable parallel resistors; symmetry drops now attribute each
  extracted card to its own member and size). Then a group with a member in
  parallel can be measured or listed as not checked, which three revisions of
  this proposal tried to say first. A proposal of its own, which this one's
  reading is the start of.
- **A pair whose members stand in two tiles, and tiles in a grid about one
  axis.** Two subcells are two solves, and nothing holds a point of one against
  one of the other. It would take a subcell placed as another's mirror image
  under a renaming of its devices and nets, a proposal of its own. Rows paired
  top to bottom across tiles are the same.
- **Rules for a matched group of instances.** The leaf construction's bits are
  groups of instances, which the matching and symmetry tests list as not
  compared. A proposal of its own.
- **A part that states its free gaps,** each with the units beyond it, so that a
  placer's guard could judge a subcell's gap where it must not be pinned. Its
  review found it sound only for a subcell alone in its row of cells, turned no
  quarter, drawn within its outer rows, unable to move across x and of one frame
  ([Not chosen](#not-chosen)); the general case needs the lowering to report how
  its finished box and a cell's place across x answer each gap, which its one
  solve doesn't. Added later, it would accept some layouts that blanket pinning
  refuses, a tile alone in its row of cells whose gaps move the members alike;
  and, as reviewed, it would refuse some that blanket pinning accepts, where a
  group-free subcell's gap moves a split group's cells, unless that refusal is
  designed out.
- **A guard of resistor rows.** No guard counts a row of resistors today, the
  host's or Stick's, even inside one drawing, so a group of resistors on two
  sides of a gap that the lowering derives passes. Guarding them takes counting
  a resistor row's strips in the shared guard
  (`ledare/layout/rows/centroids.rs`), in both front ends; the rule of a subcell
  that holds part of a group would then read them as it reads the others.
- **MOSFETs in parallel on the same nets.** A finger's device feeds the
  electromigration check's split of its current, the tap checks and the places
  of a Monte Carlo sample, so the passives' reasoning doesn't carry.
- **A resistor's strips or a MOSFET's fingers in part.** A resistor's strips
  stand next to each other in one row, and a MOSFET's fingers share diffusion,
  wells and the rules that read them. The part's counts are written so that
  another kind could use them.
- **Frames side by side that share a capacitor**, which the placement refuses as
  before.

## The user's decisions

Of 2026-12-04:

1. **The fix is the proper one:** the layout rules that forced the split, not
   the checks alone.
2. **A matched group of passives in parallel is refused, not measured.** That a
   tiled array inside one module then has no path but leaf blocks until the
   subcells' step lands "seems ok". As proposed now, it is refused where it is
   today, by the matching test's recognition; that the sign-off checks' pooling
   was taken out after round 4 of the review, the user hasn't ruled on.
3. **The downstream project isn't bumped until every step has landed.**
4. **A proposal, with the pair in tiles in it;** the pair in two tiles, groups
   of instances and MOSFETs in parallel are left for later.
5. **The guard pins every gap of a subcell that holds part of a group, of
   capacitors or of MOSFETs.** After step 3a's part 2 was reviewed, the user
   first chose precise free gaps over blanket pinning or capacitors alone; once
   that design's review showed that a sound version accepts little beyond
   blanket pinning and refuses more, they chose blanket pinning, covering groups
   of MOSFETs split across subcells as well as of capacitors. `current_dac_bits`
   pins three gaps at the widths that its lowering solves today.

Of 2026-12-05:

6. **Sign-off pooling of passives in parallel stays left for later,** as the
   proposal has it; the symmetry test's drops' equal allocation across extracted
   cards of different sizes is fixed on its own.
