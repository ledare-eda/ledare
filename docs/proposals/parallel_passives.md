<!--
SPDX-FileCopyrightText: Lumiary AB
SPDX-License-Identifier: Apache-2.0
-->

# Proposal: a large capacitor drawn in tiles, and passives in parallel taken as one

Status: proposed on 2026-12-04, based on `main` at `4835ead63`. Revised after
Sol xhigh's reviews of `28844bb77` (round 1), `40c490b19` (round 2) and
`9cd2547af` (round 3). No production code has been changed.
[Where the code stands](#where-the-code-stands) is read from the code, in part
by three read-only audits and the reviews, whose claims were checked against the
source; nothing was built or run for it ([Risks](#risks), "What reading can't
show").

## What

A schematic keeps one capacitor per bit of a large array, whatever its layout
does, and the checks take passives that really are in parallel as one device.
Five steps:

1. **Post-layout simulation deals the units of passives in parallel.** Extracted
   passives of one cell and one size on the same nets are dealt to the schematic
   devices on those nets, each as many as its multiplier, where today any two
   candidates are refused.
2. **Unit recognition pools capacitors in parallel.** The matching test's
   reading of plates takes capacitors of one size on the same nets as one pool,
   as it takes dummies today, and tells those of other sizes apart by size.
   Resistors in parallel stay as they are.
3. **A matched group with a capacitor in parallel with another is listed as not
   checked by the matching test,** as the symmetry test lists it today, in words
   that say how to write it. Neither test measures it.
4. **A fill exclusion names rows, so a capacitor may stand in several,** and
   `finish` refuses a merged exclusion larger than the PDK allows, and one that
   joins two statements, before DRC does.
5. **A subcell draws some of a capacitor's units.** The call tree checks that
   the units drawn across the block's layout and its subcells are as many as the
   multiplier. Step 5b lets a paired capacitor be drawn so where every tile
   pictures the pair about its own axis.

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
  ([layout_library.md](../internal/decisions/layout_library.md#resistors-capacitors-and-diodes),
  "Capacitor arrays place their units one at a time.";
  [rows.md](../internal/decisions/rows.md#rows), "A row of capacitor units draws
  one unit of a capacitor of the schematic at each place of its pattern, ..."),
  and the subcells' own rule is that moving a cut changes neither the netlist
  nor a device's name
  ([routing.md](../internal/decisions/routing.md#stick-diagrams), "A subcell's
  part is a cut of its block's circuit, ...").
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
  one pair of nets ([Where the code stands](#post-layout-units)).
- **The rules to measure a bit exist already.** With one capacitor a bit, the
  matching test's common centroid, dispersion and dummies and the symmetry
  test's coupling per unit measure each bit over the whole array, which is what
  the intent asks. Measured piece by piece they would measure a naming: each
  piece is one row, whose centroid is nowhere near the array's.

## Scope

In scope: the post-layout mapping of extracted passives to schematic devices;
the matching test's recognition of a capacitor's units and its report of a group
that it can't measure; `exclude_fill` in scripts and diagrams, the rows'
placement and `finish`'s checks of it, and the descriptor's figure for the
largest exclusion; a subcell's part, the call tree's checks, the placement's
count of capacitor units, the centroid guard, `finish`'s counts and the flatten;
and the docs and decisions that state them.

Out of scope, each with its reason under [Not chosen](#not-chosen) or
[Left for later](#left-for-later):

- Resistors in parallel in the sign-off checks, which stay as they are.
- Measuring a matched group with a member in parallel with another passive.
- Refusing such a group where the circuit is validated.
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
  refuses a netlist outside of (`ledare/layout/extraction/extract.rs`). The
  sizes are the schematic's, restored for a plate turned a quarter
  (`ledare/layout/devices/turned.rs`). LVS reads a length as ngspice reads the
  parameter, times the netlist's unit of length, rounded to whole nm
  (`ledare/signoff/lvs/lvs.rs`, `nm`).
- **A sample is tied to a unit by its device's path and its index**
  (`ledare/sim/compile/mismatch.rs`, `unit`: `"DUT/X1/C1#3:..."`). Before layout
  a device of multiplier m is one instance whose value is its units' sum over
  the square root of m; after layout each extracted card takes one unit's draw.
  The decision already ranks a passive's units by the netlist's order, "as the
  netlist gives no place of them", since "a device's units are alike and in
  parallel, so their order matters to their own values only"
  ([netlists_and_simulation.md](../internal/decisions/netlists_and_simulation.md#the-simulator),
  "Mismatch is dealt by device: ...").
- **Tied-end dummies are refused today.** Two capacitors or resistors of a cell
  that varies, with both ends on one net, are two candidates of each card,
  though the matching test pools them.
- **The other readers of the same match take devices in parallel as one.** The
  names check (`ledare/circuit/net_names.rs`, `check`) tests presence by key.
  The symmetry test's `extracted_terminals` names them `A+B`, by the same key,
  on the block's flat nets: whatever their sizes, and a device of the block's
  own with a child's (`CA+XX1.CB`). The voltage, hot carrier and resistor
  current checks read the schematic alone.

### The matching test's units

`ledare/signoff/passive_units.rs` gives each strip and plate of a placed cell
its device by the nets of its ends (`Devices::matched`), and refuses a unit with
more than one candidate unless they are dummies, both ends on one net, which are
told apart by size and pooled where of one size (`pools`), "as which of them a
unit is matters to nothing" (`ledare/signoff/passive_units.py`). A unit with one
candidate is that device's whatever its size, which the unit devices rule then
measures. The count of a pool's units against its multipliers' sum is there
already (`miscounted`).

- **The recognition is the cell's, not a group's.** It runs in the matching test
  where any group is checked and the circuit has passives
  (`ledare/signoff/matching/report.rs`), and in the routing over resistors'
  check where the PDK states its limits and the circuit has resistors of their
  classes (`ledare/signoff/cells/matched.rs`, `resistor_routing`). Either fails
  whole on two passives in parallel, in a group or not.
- **What a plate shows.** Its class by its layers, its top and bottom plates'
  nets, in order, and its size: everything that tells two capacitors apart but
  their names.
- **The same wiring rule reads the electromigration check's inlets, not these
  units** (`ledare/signoff/matching/wiring.rs`;
  `ledare/signoff/electromigration/entering.rs`), built for the whole cell. They
  pair plates with the capacitors of the cell at their path by the nets as the
  block joins them, in order, whatever the size: each capacitor on a pair of
  nets has an inlet at every plate on them, its share the plate's area. So a
  member's inlets stand at the plates of anything of its cell in parallel with
  it, of another size too, and of a capacitor on other nets of its module that
  the block joins to its own. The shares themselves are right for capacitors of
  two sizes of one class, whose currents go by area.
- **The sign-off table reads a group's members from its name**, split at `/`
  (`ledare/signoff/table/matching.rs`, `members_of`), and exceptions name items
  by it. The matching report lists the groups of the cells that the block
  places, at their paths; the symmetry report lists the block's own.

**Resistors in parallel are harder, in four readers.** Each is as it is today
and none is changed here:

- **A strip shows less than a plate.** Its two heads' nets, which end is which
  only by a device's own naming, and its size; neither its body net nor which of
  two classes of one body and head layer it is. gf180mcuD's `ppolyf_u` and
  `ppolyf_u_1k` are such classes: the second alone has an `hres` marker over its
  strip, which the recognition doesn't read. The current direction rule reads
  which side a resistor's terminal a is on from the one device found.
- **The inlets give each resistor on a pair of nets an equal share at every
  strip on them,** and the electromigration and poly current checks hold wires
  by those shares. Resistors of two sizes, or of two classes, in parallel draw
  unlike currents and are given like ones a strip. The inlets are built before
  any current is known, and for the matching test too, which reads no current.
- **The symmetry test's drops sum the currents of an `A+B`** by the terminal
  label of its first device, and give each of its cards an equal share
  (`ledare/signoff/symmetry/compare.rs`, `extracted_terminals`;
  `ledare/signoff/symmetry/groups.rs`, `potentials`). Two resistors with their
  ends swapped then sum opposing currents, and two of two sizes are given the
  wrong shares.
- **The matched cuts' reader finds a resistor's strips by its cell's path,
  layers and end nets** (`ledare/signoff/cells/matched.rs`, `resistor_heads`),
  so the strips of anything in parallel with it are its. It reads the devices
  that the schematic's intents enclose, on a net whose resistance matters among
  them (`ledare/circuit/intents.rs`), and runs in the sign-off program apart
  from the matching report.
- **A finding of the routing over resistors is one device's:** the exceptions
  file reads its item as a device, and the table holds a finding's devices to
  its item (`ledare/exceptions/items.rs`; `ledare/signoff/table/signoff.rs`).

### The symmetry test

`extracted_terminals` names devices in parallel on the flat nets `A+B`, and
`compare_groups` reports one of the block's own groups with such a member as not
compared, which the sign-off table rates Unsupported
([signoff.md](../internal/decisions/signoff.md#the-sign-off-table), "A line of
the sign-off table is rated ..."). A capacitor carries no current at a DC state,
so an `A+B` of capacitors injects none into a net that a group's drops read. The
circuit's validation holds a group's members to one cell, width and length
(`ledare/circuit/validate.rs`, `check_group` and `unit`;
`ledare/circuit/validate.py` for a schematic built in Python, which circuit
parity holds to the same answers).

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
  ([layout_library.md](../internal/decisions/layout_library.md#resistors-capacitors-and-diodes),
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
  ([layout_library.md](../internal/decisions/layout_library.md#resistors-capacitors-and-diodes),
  "MIM capacitors keep the foundry's fill out from under them."), and "every
  unit of a capacitor in one `exclude_fill` row by row, as two statements"
  ([routing.md](../internal/decisions/routing.md#procedural-layouts), "A row of
  capacitor units is a script's word, ..."). The 12-bit array's MSB is 111.7 pF.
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
  statements do" ([routing.md](../internal/decisions/routing.md#stick-diagrams),
  "A group in several rows across a derived gap is declared symmetric top to
  bottom."). A row of cells stands in a layout of one frame: frames side by side
  refuse it (`ledare/layout/rows/native.rs`).
- **A pair in a subcell.** A subcell that draws both members of a pair in a
  mirrored row of units carries that axis at its x = 0, stands alone in its row
  of cells, where the placement stands its x = 0 on the row's axis
  (`ledare/layout/rows/instances.rs`), and its own rows' check holds the row's
  images to the schematic's pairs. Its parent credits it with every pair of
  which it owns both members, by ownership (`ledare/layout/rows/inputs.rs`), and
  asks nothing more of a device once any row pictures it. A drawing's own rows
  may picture a pair top to bottom too, by `images`, which is about another
  axis; inside a subcell that is refused
  ([capacitor_pairs.md](done/capacitor_pairs.md)).
- **After the flatten the block is one cell on the block's nets**
  ([layout_library.md](../internal/decisions/layout_library.md#hierarchy-and-pins),
  "A layout flattens each subcell of its stick diagram as `finish`'s last step,
  ..."), so the matching test's recognition, the electromigration check, LVS and
  the post-layout mapping read one capacitor a bit, as from a layout without
  subcells, once the counts and the records of turned plates are right.

## The design

### Passives in parallel are one pool (steps 1 and 2)

The two steps read different evidence in different scopes, so each has its own
key. Both pool what their evidence can't tell apart and what nothing downstream
needs told apart. Step 1 is of resistors and capacitors. Step 2 is of capacitors
alone: [resistors in parallel](#the-matching-tests-units) are read by four
sign-off readers that each need a device's own strips, and stay refused by the
recognition as today ([Left for later](#left-for-later)).

|  | Step 1, `places.py` | Step 2, `passive_units.rs` |
| -- | -- | -- |
| Scope | The flat netlist: the block's nets, children's devices by their paths | Each placed cell: its module's nets |
| Evidence | A card's cell, nets in order, width and length | A plate's class by its layers, its plates' nets, its size |
| A capacitor's key | Cell, top and bottom plates' nets in order, size | Its class's layers, top and bottom plates' nets in order, size |
| A resistor's key | Cell, its two ends either way round, body net, size | None: as today |

A pool is the schematic devices of one key. Its first device by name stands for
it, and its units are as many as its members' multipliers together, as for
dummies today. A device alone on its key is a pool of one, so there is one path.

| Case | Step 1 | Step 2 |
| -- | -- | -- |
| Two capacitors of one size, the same plates' nets | One pool, dealt | One pool |
| Two capacitors of two sizes on the same nets | Each its own | Each its own, by size |
| Two capacitors back to back | Two devices, by the cards' order | Two devices, by the plates' nets |
| Two resistors of one size and body net, on the same nets either way round | One pool, dealt | Refused, as today |
| Two resistors of one size on two body nets, or of two cells | Two devices, by the body net or the cell | Refused, as today |
| Tied-end dummies of one size, of either kind | One pool, dealt (refused today) | One pool, as today |
| A child's capacitor whose two ports its parent joins | On the flat nets, tied-end: pooled with the others of its size on that net | In its own cell, on its module's two nets, as today |
| Two children's capacitors on the same nets of their parent | One pool, dealt | Each in its own cell, no pool |

- **Step 1, `places.py`.** Each card of a cell that varies, as today, has its
  candidates from `names.matched` narrowed to those of its width and length and,
  for a capacitor, of its ends in the card's order. The width is the class's
  parameter's, or its fixed width where the class states none, and both are read
  as LVS reads them, in whole nm. A pool's cards must be as many as its
  multipliers' sum, one error for the pool otherwise, and they are dealt in the
  netlist's order to its devices by name, each as many as its multiplier.
  Refused, each a `PlacesError` that names the card: one without its class's
  width or length, and one of no candidate's size, naming the sizes. A card with
  an `m` is the extraction's to refuse, as today, and a card that
  `names.matched` leaves out the names check's. The mapping runs for nominal
  tests as today, so its refusals are theirs too.
- **What dealing keeps.** Each schematic device's indices, 0 to its multiplier
  less one, are each dealt to exactly one card of its pool, so the pool's cards
  take the same set of draws as its devices had before layout. That is all the
  mapping can keep, and all that one device's units keep today. The pool's
  response is the same to first order where its cards stand on one node; in an
  extracted netlist they stand on different nodes of the nets' resistor
  networks, as a single device's units do, so which card takes which draw moves
  the response by what the wiring between them does. The step tests the
  identities, not a simulated total.
- **Step 2, `passive_units.rs`.** A plate's candidates are the capacitors on its
  plates' nets, in order, of the class that its layers are. One candidate is its
  device whatever its size, as today, so that a unit of the wrong size still
  reaches the unit devices rule. Several are narrowed to those of its size, as a
  dummy's are today, and they are its pool. A strip is read as today.
- **Why capacitors alone are safe to pool.** Each of a capacitor's readers
  already takes those in parallel right or doesn't read them: the inlets share
  by area, a capacitor injects no current into the symmetry test's drops, and
  neither the matched cuts nor the routing over resistors reads a plate.
- **What doesn't change.** `names.matched`, the names check, the extraction, and
  every reader of a resistor.

### A group with a member in parallel isn't measured (step 3)

A capacitor that is a member is in parallel where another capacitor, at any path
in the block, has its two ends on the member's two nets as the block joins them,
either way round, whatever its size. That is at least each reader's reach:

| Reader | Pairs a member with |
| -- | -- |
| The recognition | Capacitors of its module on its module's plates' nets, in order; among several, those of its size |
| The same wiring rule's inlets | Capacitors of its cell at its path on its nets as the block joins them, in order |
| The symmetry test's `A+B` | Devices at any path, of its cell, on its flat nets either way round |

Any narrower rule would hand one of them a member that it reads together with a
device that isn't it. So the rule holds a capacitor of the block's own in
parallel with a child's, and two of a child's on nets that the block joins.

- **The matching test** lists such a group as not checked, measuring none of its
  rules, as it lists a group of instances, and the sign-off table rates its line
  Unsupported. Its report lists the groups of the cells that the block places
  too, so a child's group that the block's nets put in parallel is not checked
  in the block's report and checked in the child's own.

  ```text
  CA/CB (precise): not checked, CA and CB are in parallel, on the same nets,
  which the drawn cell shows as one capacitor: write one capacitor with their
  multipliers' sum for its rules to be measured
  ```

  The advice is given where the two are of one size and the same way round,
  which one capacitor can stand for. Otherwise the line says only what is in
  parallel with what.

- **The symmetry test** keeps its check of the flat netlist's `A+B` as it is, of
  the block's own groups, in the same words.

- **A group of resistors with a member in parallel** fails the matching test
  whole where the recognition runs, and is not compared by the symmetry test, as
  today.

- **Steps 2 and 3 land together.** Step 2 alone would hand a group with pooled
  members to rules that find one member with every unit and the others with
  none.

- **Why not where the circuit is validated.** A group of two capacitors in
  parallel can be a block's own way to say that two halves are drawn alike, in a
  block without a layout or beside a `symmetric` pair of the two; rewriting them
  as one device drops the pair. The refusal would also be two validators', the
  Rust one and the Python one, held to one answer. The checks already have words
  for what they can't measure in what the block has.

### A fill exclusion names rows (step 4)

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

### A subcell draws some of a capacitor's units (step 5a)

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
  ([signoff.md](../internal/decisions/signoff.md#the-matching-test), "A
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

- **Every drawing's guard counts what stands in its rows:** a row of units'
  places, as today; a row of cells' subcells' subtree counts; and a whole
  capacitor's row's units. So where a drawing's subtree holds every unit of a
  group, in a block or a subcell that places tiles, a gap between its rows that
  the lowering derives is refused where the members stand on its two sides in
  unequal shares, as between two rows of units today.
- **A subcell whose subtree holds some of a group's units and not all of them
  pins every gap between its rows,** and is of one frame. Its own guard can't
  judge a gap: it moves the subcell's rows and every row beyond the subcell in
  its placer, which the subcell doesn't see, and the placer sees the subcell as
  one count. A pinned gap moves nothing. So a tile is pinned, and so is a
  subcell that places tiles of one member where another's stand outside it. This
  is the rule that rows of units in unequal shares meet already. It is refused
  where the subcell's `place_rows` draws, which has the schematic's groups, the
  part and the gaps as stated; the plan's run stops before the gaps are built.
- **A subcell whose subtree holds none of a group's units** is as today.

### A paired capacitor in tiles (step 5b)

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

## Steps

Each is a merge request or two and leaves `bazel test //...` green. The
downstream project stays on its pinned Ledare until all have landed, so no step
keeps a path open for it meanwhile.

The steps are numbered as under [What](#what).

- **Step 0: the docs say the limits.** [layout.md](../layout.md#fill-exclusion)
  and [procedural_layouts.md](../procedural_layouts.md#rows-of-capacitor-units)
  say that one `exclude_fill` draws one shape over its rows, at most DE.3's area
  on gf180mcuD; [layout_coverage.md](../layout_coverage.md) says that passives
  in parallel on the same nets fail the matching test and post-layout
  simulation. Docs only; each later step rewrites its part.

- **Step 1: post-layout units.** `places.py`, its tests, the decision and
  [simulations.md](../simulations.md). Independent. Gate:
  [Acceptance](#acceptance), step 1; every existing block's post-layout decks
  byte-identical.

- **Steps 2 and 3, one merge request: pools of capacitors in the recognition,
  and the group that isn't measured.** `passive_units.rs` and its Python, the
  matching report's and the symmetry report's words, the sign-off table,
  [intents.md](../intents.md) and [layout_coverage.md](../layout_coverage.md).
  Gate: [Acceptance](#acceptance), steps 2 and 3; every existing block's
  matching and symmetry report unchanged.

- **Step 4: fill exclusions by row.**

  - **4a. The descriptor's figure and `finish`'s refusal of the largest.** It
    reads the shapes as drawn, so it is independent of 4b.
  - **4b. Rows in the statement's messages,** the placement, the drawing and
    `excluded_areas`; `finish`'s refusal of a statement that holds another's;
    the diagram's form, which names rows already.

  Gate: [Acceptance](#acceptance), step 4; every existing layout's GDS and cell
  library byte-identical. The messages that gain a field change.

- **Step 5: units in subcells.**

  - **5a. Counts,** the cut, the call tree, the placement, the guard, `finish`
    and the flatten.
  - **5b. A pair in tiles.**

  Gate: [Acceptance](#acceptance), step 5; every existing layout's GDS
  byte-identical, as none draws a capacitor in part. The cells that gain a
  record change.

## Acceptance

Step 1, in `ledare/layout/places_test.py` and beside
`framework_tests/private/mismatch_units_test.py`:

- Every case of the table under
  [the design](#passives-in-parallel-are-one-pool-steps-1-and-2), with the
  result that its column gives.
- Two capacitors of multipliers 3 and 1 in one pool, their four cards in an
  order that interleaves them: each device's indices are each dealt to one card,
  and the deck names the same set of draws as before layout.
- A pool with too few or too many cards is one error that names the pool.
- A card without a size and one of no candidate's size, each refused by its
  name; a card that no device's key matches, left to the names check as today; a
  cell that doesn't vary, left out as today.
- A nominal test of a block with two capacitors in parallel builds and runs.

Step 2:

- **The recognition, called itself,** gives every case of the table its result,
  and a plate of the wrong size with one candidate its device, as today. The
  tests that pin today's refusal of capacitors in parallel change; those of
  resistors stay.
- **Through the matching test,** a block with a checked group and, apart from
  it, two capacitors in parallel passes, its electromigration report as today.
  The same with two resistors in parallel fails as today.

Step 3:

- The smallest reproduction of `cdac-matching-parallel-passives`
  (`precise_match(["CA", "CB"])`, both from `top` to `b`): not checked by the
  matching test and not compared by the symmetry test, with the advice; the
  table's lines Unsupported; both tests pass.
- A group of `CA` and `CC` where a larger `CB` is in parallel with `CA`: the
  same, without the advice, though the recognition tells `CB`'s plates from
  `CA`'s. The same wiring rule measures nothing of it.
- The same with `CB` back to back with `CA`.
- A group of the block's `CA` and `CC` where a child's capacitor stands on
  `CA`'s nets: not checked and not compared.
- A child's group of two capacitors on its own two pairs of nets, which the
  block joins into one: not checked in the block's matching report, and checked
  in the child's own. The block's symmetry report lists no child's group.
- A group none of whose members is in parallel, in a block that has two other
  capacitors in parallel: measured and compared as today.

Step 4, on gf180mcuD:

- **The largest exclusion,** on a fixture PDK with a small limit: a piece of
  exactly the limit passes and one grid step more is refused; two shapes that
  share an edge are one piece, and two that overlap count their union once; a
  piece with a hole counts no hole; a statement's box that bridges two placed
  cells, one inside another, is one piece with them, and the refusal names the
  statement and the cells' paths. Two shapes that meet at a corner are held as
  the pinned deck holds them, which a deck test states.
- **Rows:** an array of one capacitor a bit, 8 bits of the smallest unit, in one
  layout with its rows in several statements, draws through DRC, DE.3 and DE.4
  among it, and LVS; its matching test measures the group with each bit one
  member. A capacitor in two statements keeps 20 µm between the two groups'
  rows.
- **Refused, each naming both:** a statement over the first and third rows where
  another names the second, at the statement; a statement of passive rows above
  and below a row of placed blocks that state exclusions of their own, which it
  doesn't name; two statements in frames side by side whose boxes overlap.
- **Accepted:** a statement over two rows of a capacitor either side of a rail,
  and a statement of a block and a passive row, one box, each as today; a
  statement of two rows of placed blocks far enough apart that it draws no
  bridge between them, with another statement's row between them.
- **A diagram and a script** that state the same rows draw the same exclusions.

Step 5, the same array drawn in tiles:

- Through DRC, LVS, the matching test, the symmetry test, which compares the
  group, and the spec after layout with its Monte Carlo samples, each with one
  capacitor a bit.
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
  for its free gap; a group of a whole capacitor's row and tiles, counted.
- **A waiver** of the group in a tile, refused; in a subcell that holds the
  whole group through its callees, refused; in the block's own layout, accepted,
  with a tile's conductors named as what no waiver covers.
- 5b: a pair in two mirrored tiles in a column, through the symmetry test, and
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
| [netlists_and_simulation.md](../internal/decisions/netlists_and_simulation.md#the-simulator), "Mismatch is dealt by device: ..." | A passive's units are ranked in the netlist among those of its pool, of its size and, of a capacitor, its ends' order; what dealing keeps is the set of draws; "ranking a resistor's or capacitor's units by place" stays rejected | 1 |
| [signoff.md](../internal/decisions/signoff.md#net-names), "Extraction checks the labels against the schematic." | Stands: devices in parallel on the same nets are one | 1 |
| [signoff.md](../internal/decisions/signoff.md#the-matching-test), "A group of resistors or of capacitors is measured by the same rules, ..." | The recognition pools capacitors in parallel of one size, not dummies alone; resistors in parallel stay refused, and why; "the drawing code's account of what it drew" stays rejected | 2 |
| [signoff.md](../internal/decisions/signoff.md#the-matching-test), "A layout's matched groups are measured by a check per block and PDK, ..." | A group with a capacitor in parallel with another is listed as not checked, beside groups of instances | 3 |
| [signoff.md](../internal/decisions/signoff.md#the-symmetry-test), "The symmetry test compares the members of matched groups, ..." | Stands; says what in parallel is of a capacitor, and gives the advice | 3 |
| [signoff.md](../internal/decisions/signoff.md#the-sign-off-table), "A line of the sign-off table is rated ..." | Of the matching test too, such a group is Unsupported | 3 |
| [layout_library.md](../internal/decisions/layout_library.md#resistors-capacitors-and-diodes), "MIM capacitors keep the foundry's fill out from under them." | "Splitting the NDMY of a capacitor larger than DE.3 allows" is no longer rejected: a block has one; the descriptor states the limit and `finish` holds it | 4 |
| [layout_library.md](../internal/decisions/layout_library.md#resistors-capacitors-and-diodes), "A block states where the foundry's fill is kept out, ..." | A statement names passive rows; a capacitor's rows may be in several; a statement's area holds no exclusion that another states or that a block it doesn't name states | 4 |
| [routing.md](../internal/decisions/routing.md#procedural-layouts), "A row of capacitor units is a script's word, ..." | "Every unit of a capacitor in one `exclude_fill` row by row, as two statements" is no longer rejected | 4 |
| [routing.md](../internal/decisions/routing.md#stick-diagrams), "A subcell's part is a cut of its block's circuit, ..." | A part counts the units that its subtree draws of a capacitor in rows of units; such a capacitor drawn in part is outside the cut too | 5a |
| [layout_library.md](../internal/decisions/layout_library.md#hierarchy-and-pins), "A layout flattens each subcell of its stick diagram as `finish`'s last step, ..." | A cell records the plates that `finish` counted of each capacitor, and a placer credits a subcell with that, held to its part; the record of turned plates holds a device once for each turn and mirror | 5a |
| [rows.md](../internal/decisions/rows.md#rows), "A row of capacitor units draws one unit of a capacitor of the schematic at each place of its pattern, ..." | A drawing's rows hold as many units as its own count; a quarter-turn parity holds across the tree | 5a |
| [routing.md](../internal/decisions/routing.md#stick-diagrams), "A group in several rows across a derived gap is declared symmetric top to bottom." | A row of cells and a whole capacitor's row count their units; a subcell that holds some of a group's units and not all pins its gaps | 5a |
| [signoff.md](../internal/decisions/signoff.md#the-matching-test), "A drawing's waiver of a matched group's keep-off covers that drawing's conductors alone: ..." | Stands; a group of which a subcell draws a member in part is several layouts' | 5a |
| [routing.md](../internal/decisions/routing.md#native-rows-and-frames), "A row of cells places the schematic's instances as the cells that their ..." | A subcell is credited with the pairs that its part pictures about its axis, and every drawing that draws units of a pair's member pictures it so | 5b |

## Risks

- **What reading can't show.** The lists under
  [Where the code stands](#where-the-code-stands) come from reading. A reader
  that they miss changes a step's size, not the design. Step 5a's list is the
  longest and the likeliest to be short.
- **Step 5a's misses are silent.** A net that crosses no cut, a count credited
  from a plan or a pattern and a guard that skips a group each pass without a
  word. Each has a refusal in [Acceptance](#acceptance), the count's with a
  plate left out of the shapes, so that the fixture, not the reading, shows it
  closed.
- **Step 3 is quieter than today.** A block whose matching test fails whole
  today passes with a line rated Unsupported. The line and the report's words
  are what say it ([Open questions](#open-questions), 1).
- **Step 4 refuses what draws today.** A statement whose box runs over another's
  area, or over a block's that it doesn't name, draws today. Reading finds none
  in the repository's blocks: the capacitor array has one statement over its
  rows, and the DAC's comparator one over both arrays. The step's gate shows it.
- **An exact size.** Step 1 tells candidates apart by width and length in nm,
  which rests on the extraction writing the schematic's size, as LVS's
  comparison of capacitors does today. A PDK whose extraction rounds would
  refuse, loudly.
- **Pinned gaps in tiles.** A tile whose routing needs more room than its pinned
  gaps give fails its lowering, where a free gap would widen. Rows of units in
  unequal shares meet that today.
- **The limits past these.** A tiled array of thousands of units meets the
  matching report's memory, the electromigration mesh, and the lowering's
  message sizes, each reported downstream and none this proposal's. On gf180mcuD
  an exclusion more than 80 µm on both sides near transistors also asks for a
  substrate tie between them (DCF.11b), in a parent; and a bit's wiring on the
  plates' metal meets MIMTM.11 past 400 of the smallest units.

## Open questions

1. **Whether a group that isn't measured passes.** As designed it is rated
   Unsupported and the tests pass, as for a group of instances. The alternative
   is that the matching and symmetry tests fail on it until the block's
   exceptions file accepts it, which says that the shape is the block's choice
   and not a gap of Ledare's, and needs an item that names a group without a
   rule. Leaning: Unsupported, so that the two tests and the two kinds of group
   that they can't measure read alike.
2. **Where the largest exclusion is stated.** On `LayoutRules`, with its rule's
   name, as `SharedPlateLimit`; or on the layer, beside its least area. Leaning:
   `LayoutRules`, as the refusal names the rule.
3. **Units for every post-layout test.** `_annotated` asks for the units of a
   test that deals no mismatch. Unchanged here; with step 1 it no longer
   refuses.

## Not chosen

- **Reading each plate's device from the drawing's record**, as
  `cdac-matching-parallel-passives` asks. The check would trust the code that it
  checks, which the matching decision rejects; and a piece's own centroid is a
  fact about names, not about silicon.
- **Measuring a group with a member in parallel.** It needs the pool as one
  member through the matching report, the same wiring rule's inlets, the
  symmetry test's drops and coupling, and the table's places, and each reader
  taught the size, order and path that the others tell devices apart by, for a
  schematic shape that the decisions reject and that step 5 leaves no reason
  for.
- **Refusing such a group where the circuit is validated.** It refuses circuits
  that state something
  ([above](#a-group-with-a-member-in-parallel-isnt-measured-step-3)), in two
  validators.
- **In parallel as the group's own module has it.** A device of the block's and
  a child's on the same flat nets are one to the symmetry test, and two devices
  of a child on nets that the block joins are one to the inlets.
- **Refusing only a group whose members are in one pool.** A member in parallel
  with a capacitor of another size is told apart by the recognition and by
  nothing else: the same wiring rule would measure the other's plates as the
  member's.
- **Pooling resistors in the recognition too.** It would let blocks with
  resistors in parallel finish on the figures of four readers that give a
  resistor another's strips or current ([above](#the-matching-tests-units)).
  Refusing in each where it can't tell was tried in review and isn't a line's
  work in any: the inlets are built before a current is known and for a check
  that reads none, the drops need each member's own terminals, the matched cuts
  run apart from the matching report and of devices that no group holds, and a
  finding of a pool isn't one device's item.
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
- **Step 4 alone.** One layout of a 12-bit array is one lowering, which the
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
- **Keeping only quarter turns in a subcell's record.** A placement may turn an
  upright plate a quarter, which a record that left it out couldn't say.

## Left for later

- **Resistors in parallel in the sign-off checks.** Today a block with two in
  parallel passes its electromigration, poly current and symmetry checks on
  shares that are right only where the two are alike and the same way round, and
  fails its matching test whole where the recognition runs. It takes each
  reader's own identity of a strip: the recognition's by size, class and the
  `hres` marker; the inlets' and the drops' by a member's own terminals and
  size; the matched cuts' by the same; and an item of the routing over resistors
  that names a pool. A proposal of its own, which this one's reading is the
  start of.
- **A pair whose members stand in two tiles, and tiles in a grid about one
  axis.** Two subcells are two solves, and nothing holds a point of one against
  one of the other. It would take a subcell placed as another's mirror image
  under a renaming of its devices and nets, a proposal of its own. Rows paired
  top to bottom across tiles are the same.
- **Rules for a matched group of instances.** The leaf construction's bits are
  groups of instances, which the matching and symmetry tests list as not
  compared. A proposal of its own.
- **One identity of a capacitor in parallel for every reader.** The names' key
  with a size and a capacitor's order, so that the symmetry test and the inlets
  name capacitors of two sizes apart. It would let a group with a member in
  parallel with a capacitor of another size be measured.
- **A part that states its free gaps,** each with the units beyond it, so that a
  placer's guard could judge a subcell's gap where it must not be pinned.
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
2. **A matched group of passives in parallel isn't measured.** That a tiled
   array inside one module then has no path but leaf blocks until step 5 lands
   "seems ok". The proposal first refused such a group where the circuit is
   validated; round 1 of the review moved it to the checks' reports, which the
   user hasn't ruled on ([Open questions](#open-questions), 1).
3. **The downstream project isn't bumped until every step has landed.**
4. **A proposal, with step 5b in it;** the pair in two tiles, groups of
   instances and MOSFETs in parallel are left for later.
