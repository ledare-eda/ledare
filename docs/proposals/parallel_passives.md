<!--
SPDX-FileCopyrightText: Lumiary AB
SPDX-License-Identifier: Apache-2.0
-->

# Proposal: a large capacitor drawn in tiles, and passives in parallel taken as one

Status: proposed on 2026-12-04, based on `main` at `4835ead63`. Revised after
Sol xhigh's review of `28844bb77` (round 1). No production code has been
changed. [Where the code stands](#where-the-code-stands) is read from the code,
in part by three read-only audits and the review, whose claims were checked
against the source; nothing was built or run for it ([Risks](#risks), "What
reading can't show").

## What

A schematic keeps one capacitor per bit of a large array, whatever its layout
does, and the checks take passives that really are in parallel as one device.
Five steps:

1. **Post-layout simulation deals the units of passives in parallel.** Extracted
   passives of one cell and one size on the same nets are dealt to the schematic
   devices on those nets, each as many as its multiplier, where today any two
   candidates are refused.
2. **Unit recognition pools passives in parallel.** The matching test's reading
   of strips and plates takes passives of one size on the same nets as one pool,
   as it takes dummies today, and tells those of other sizes apart by size.
3. **A matched group with a member in parallel with another passive is listed as
   not checked by the matching test,** as the symmetry test lists it today, in
   words that say how to write it. Neither test measures it.
4. **A fill exclusion names rows, so a capacitor may stand in several,** and
   `finish` refuses a merged exclusion larger than the PDK allows before DRC
   does.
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
the matching test's recognition of passive units and its report of a group that
it can't measure; `exclude_fill` in scripts and diagrams, the rows' placement
and `finish`'s checks of it, and the descriptor's figure for the largest
exclusion; a subcell's part, the call tree's checks, the placement's count of
capacitor units, the centroid guard, `finish`'s counts and the flatten; and the
docs and decisions that state them.

Out of scope, each with its reason under [Not chosen](#not-chosen) or
[Left for later](#left-for-later):

- Measuring a matched group with a member in parallel with another passive.
- Refusing such a group where the circuit is validated.
- A pair whose members stand in two tiles, or tiles in a grid about one axis.
- Rules for a matched group of instances.
- MOSFETs in parallel on the same nets.
- A subcell that draws some of a resistor's strips or of a MOSFET's fingers.
- Mapping extracted passives by where they stand.

## Where the code stands

### Post-layout units

`ledare/layout/places.py`, `units()`, pairs each extracted passive with the
schematic's candidates through `names.matched`, by `names.Device.key`
(`ledare/layout/names.py`): the cell, the two ends' nets either way round, and a
resistor's body net. It raises a `PlacesError` where a device has more than one
candidate ("which a Monte Carlo sample can't tell apart"). It is reached by
every post-layout test of an extracted block whose cells vary, as the fixture's
annotation asks for the units whatever the test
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
- **The extracted netlist carries each passive's width and length**
  (`ledare/circuit/external_spice.py`'s vocabulary reads them by the class's
  parameter names), restored to the schematic's for a plate turned a quarter
  (`ledare/layout/devices/turned.rs`). LVS's reader is the capacitors' alone,
  and counts a card as many times as its `m`; `units()` reads no `m`.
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
  so whatever their sizes; the voltage, hot carrier and resistor current checks
  read the schematic alone.

### The matching test's units

`ledare/signoff/passive_units.rs` gives each strip and plate of a placed cell
its device by the nets of its ends (`Devices::matched`), and refuses a unit with
more than one candidate unless they are dummies, both ends on one net, which are
told apart by size and pooled where of one size (`pools`), "as which of them a
unit is matters to nothing" (`ledare/signoff/passive_units.py`). The count of a
pool's units against its multipliers' sum is there already (`miscounted`).

- **The recognition is the cell's, not a group's.** A block with two passives in
  parallel that are in no matched group fails its matching test whole.
- **What the shapes show.** A plate shows its top and bottom plates' nets, in
  order, and its size. A strip shows its two heads' nets, which end is which
  only by a device's own naming, and its size; it shows neither its body net nor
  which of two classes of one body and head layer it is. gf180mcuD's `ppolyf_u`
  and `ppolyf_u_1k` are such classes: the second alone has an `hres` marker over
  its strip, which the recognition doesn't read.
- **A resistor's key is its ends either way round** (`either_way`), and the
  current direction rule reads which side its terminal a is on (`a_side`) from
  the one device found; a dummy has none.
- **Its only readers are the matching test and the routing over resistors**
  (`ledare/signoff/cells/matched.rs`), which reads a unit's device's body net.
- **The same wiring rule reads the electromigration check's inlets, not these
  units** (`ledare/signoff/matching/wiring.rs`;
  `ledare/signoff/electromigration/entering.rs`). They pair plates and strips
  with devices by the cell's path and the nets alone, whatever the size: each
  capacitor on a pair of nets has an inlet at every plate on them, its share the
  plate's area, and each resistor one at every strip, its share one over their
  number. So a member's inlets stand at the plates of anything in parallel with
  it, of another size too; and resistors of two sizes in parallel are given
  equal currents a strip, which is the check's own limit today.
- **The sign-off table reads a group's members from its name**, split at `/`
  (`ledare/signoff/table/matching.rs`, `members_of`), and exceptions name items
  by it.

### The symmetry test

`extracted_terminals` (`ledare/signoff/symmetry/compare.rs`) names devices in
parallel `A+B`, and `compare_groups` (`ledare/signoff/symmetry/groups.rs`)
reports a group with such a member as not compared, which the sign-off table
rates Unsupported
([signoff.md](../internal/decisions/signoff.md#the-sign-off-table), "A line of
the sign-off table is rated ..."). On a net that a compared group's drops read,
it sums the currents of an `A+B` that is no member and gives each of its cards
an equal share (`potentials`), so branches of two sizes are given the wrong
currents, a limit of today's. The circuit's validation holds a group's members
to one cell, width and length (`ledare/circuit/validate.rs`, `check_group` and
`unit`; `ledare/schematic/validate.py` for a schematic built in Python, which
circuit parity holds to the same answers).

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
  member and every block's area. A box covers whatever stands between its rows.
- **`finish` holds the exclusion's space on every shape of the layer in the
  finished cell,** its placed blocks' among them, merged as the deck reads the
  layer
  ([layout_library.md](../internal/decisions/layout_library.md#resistors-capacitors-and-diodes),
  "A block states where the foundry's fill is kept out, ..."), but names only
  its own drawing's statements. A cell drawn elsewhere has no shapes to read.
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
  a group whose every member it owns. Both front ends share it.
- **A part lists device names, without counts**
  (`ledare/layout/model/part.proto`), and a subcell's lists hold its callees'
  too (`ledare/layout/procedural/plan.rs`, `parts_of`;
  `ledare/layout/stick/frontend/parts.rs`). A net crosses a subcell's cut where
  a device that it doesn't own has it (`Circuit::outside`). A capacitor drawn in
  part would be owned, so a net that only the units of one capacitor in two
  subcells join would be found to cross no cut.
- **The placement holds one drawing's units to the whole multiplier**
  (`ledare/layout/rows/native.rs`, `units_counted`), and holds a capacitor that
  isn't square to one quarter-turn parity across that drawing's rows only.
- **`finish` credits a subcell with the whole device, twice over.** Its count of
  a device adds the schematic's whole count where any placed subcell's part
  names it (`ledare/layout/draw/finishing.rs`, `owned` and `fingers`), and the
  flatten's records add each owned device's whole count once for each subcell
  whose part names it (`ledare/layout/draw/finishing_records.rs`).
- **A cell records each device that it turns a quarter once**
  (`ledare/layout/cell.proto`, `TurnedDevice`: its turn, its mirror, and a
  capacitor's turned plates), and the flatten appends each subcell's records,
  composed with its placement (`ledare/layout/subcells.py`).
- **The centroid guard reads each row's places of each member**
  (`ledare/layout/rows/centroids.rs`). The host gives it a row of transistors'
  and a row of capacitor units' and nothing of a row of cells
  (`ledare/layout/procedural/centroids.rs`), and it skips a group of which a
  member has no place in the drawing. So neither a gap between tiles nor one
  inside a tile is held by anything before the matching test, where the decision
  holds the check "at every size that the statements do"
  ([routing.md](../internal/decisions/routing.md#stick-diagrams), "A group in
  several rows across a derived gap is declared symmetric top to bottom.").
- **A pair in a subcell.** A subcell that draws both members of a pair in a
  mirrored row of units carries that axis at its x = 0, stands alone in its row
  of cells, and its own rows' check holds the row's images to the schematic's
  pairs. Its parent credits it with every pair of which it owns both members, by
  ownership (`ledare/layout/rows/inputs.rs`), and asks nothing more of a device
  once any row pictures it. Pairing two rows top to bottom inside a subcell is
  refused ([capacitor_pairs.md](done/capacitor_pairs.md)).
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
needs told apart.

|  | Step 1, `places.py` | Step 2, `passive_units.rs` |
| -- | -- | -- |
| Scope | The flat netlist: the block's nets, children's devices by their paths | Each placed cell: its module's nets |
| Evidence | A card's cell, nets in order, width and length | A plate's or a strip's class by its layers, its ends' nets, its size |
| A capacitor's key | Cell, top and bottom plates' nets in order, size | Top and bottom plates' nets in order, size |
| A resistor's key | Cell, its two ends either way round, body net, size | Its two heads' nets either way round, size |

A pool is the schematic devices of one key. Its first device by name stands for
it, and its units are as many as its members' multipliers together, as for
dummies today. A device alone on its key is a pool of one, so there is one path.

| Case | Step 1 | Step 2 |
| -- | -- | -- |
| Two capacitors of one size, the same plates' nets | One pool, dealt | One pool |
| Two of two sizes on the same nets | Each its own | Each its own, by size |
| Two capacitors back to back | Two devices, by the cards' order | Two devices, by the plates' nets |
| Two resistors of one size and body net, their ends swapped | One pool, dealt | One pool, its units without a terminal a's side, as a dummy's |
| Two resistors of one size on two body nets | Two devices, by the body net | Refused: a strip doesn't show its body net |
| `ppolyf_u` and `ppolyf_u_1k`, of one size on the same nets | Two devices, by the cell | Refused: the recognition doesn't read the marker that differs |
| Tied-end dummies of one size | One pool, dealt (refused today) | One pool, as today |
| A child's capacitor whose two ports its parent joins | On the flat nets, tied-end: pooled with the others of its size on that net | In its own cell, on its module's two nets, as today |
| Two children's capacitors on the same nets of their parent | One pool, dealt | Each in its own cell, no pool |

- **Step 1, `places.py`.** Each card's candidates from `names.matched` are
  narrowed to those of its width and length and, for a capacitor, of its ends in
  the card's order. The width is the class's parameter's, or its fixed width
  where the class states none, and both are read in the netlist's unit of
  length. A pool's cards must be as many as its multipliers' sum, one error for
  the pool otherwise, and they are dealt in the netlist's order to its devices
  by name, each as many as its multiplier. Refused, each a `PlacesError` that
  names the card: one without its class's width or length; one of no candidate's
  size, naming the sizes; one whose `m` isn't 1, as a unit is one card and one
  draw. A card that `names.matched` leaves out stays the names check's. The
  mapping runs for nominal tests as today, so its refusals are theirs too.
- **What dealing keeps.** Each schematic device's indices, 0 to its multiplier
  less one, are each dealt to exactly one card of its pool, so the pool's cards
  take the same set of draws as its devices had before layout. That is all the
  mapping can keep, and all that one device's units keep today. The pool's
  response is the same to first order where its cards stand on one node; in an
  extracted netlist they stand on different nodes of the nets' resistor
  networks, as a single device's units do, so which card takes which draw moves
  the response by what the wiring between them does. The step tests the
  identities, not a simulated total.
- **Step 2, `passive_units.rs`.** A unit with several candidates takes those of
  its size, as a dummy's does today, and is the pool's. It stays an error where
  those candidates are of two body nets or two cells, which its shapes don't
  show as the recognition reads them. `Passive` gains its cell and body net to
  find that. The crate gives each pool's members beside the units, so that a
  finding of the routing over resistors names them all.
- **What doesn't change.** `names.matched`, the names check and the extraction.

### A group with a member in parallel isn't measured (step 3)

A member is in parallel where another resistor or capacitor of its module, of
its kind, has its two ends on the member's two nets, either way round, whatever
its size or cell. That is the widest of the three readers' reach: the same
wiring rule's inlets pair by nets alone, the symmetry test's `A+B` by cell and
nets, the recognition by nets and size. Any narrower rule would hand one of them
a member that it reads together with a device that isn't it.

- **The matching test** lists such a group as not checked, measuring none of its
  rules, as it lists a group of instances, and the sign-off table rates its line
  Unsupported:

  ```text
  CA/CB (precise): not checked, CA and CB are in parallel, on the same nets,
  which the drawn cell shows as one capacitor: write one capacitor with their
  multipliers' sum for its rules to be measured
  ```

- **The symmetry test** keeps reporting it not compared, in the same words.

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
- **No statement's box crosses another's row.** A statement is refused, naming
  both, where a passive row that another statement names stands between its
  first and last rows: its box would cover that row and join the two. A row that
  no statement names is covered as today, as two rows of a capacitor cover the
  rail between them.
- **What a statement draws** is as today: of placed blocks alone, their areas
  bridged where nearer than the space; of anything else, one box. A diagram's
  row of cells that places a subcell gives no member, as today.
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
| Own | The units that the drawing's own rows draw | The placement's request | `units_counted`: its rows draw exactly these |
| Subtree | Its own and its callees' subtrees' | `Part.units`, a device and its count | The cut's ports; the call tree; the block's centroid guard; its placer's `finish` |
| Drawn | The plates that `finish` counts in the drawn cell | The cell's records | `finish`: the drawing's own drawn are its own count, and with each placed subcell's subtree count they are its subtree count; the block's are the multiplier |

`Part.devices` keeps naming every device that the subtree draws, in whole or in
part, so its readers that ask only whether a subcell has a device read as today:
whether it stands alone, and which pairs it has a member of. A device without an
entry in `units` is whole. A diagram's parts have none. The readers that took a
name for the whole device change:

- **The cut's ports.** A capacitor whose subtree count is less than its
  multiplier is outside the cut too, so both of its nets cross it.
- **The call tree** sums each capacitor's own counts over the block's layout and
  every subcell, and refuses a sum other than its multiplier, naming each
  drawing's count. It holds a capacitor that isn't square to one quarter-turn
  parity across them, each subcell's turn composed with its placements': a
  quarter and three quarters agree, a quarter and none don't.
- **`finish`** adds each placed subcell's subtree count where it added the whole
  count, in its own count and in the flatten's records.
- **A waiver.** A subcell waives a group only where its subtree draws every unit
  of every member. A group in tiles is the block's own layout's to waive, as a
  group that several layouts draw is today, so a tile's own conductors over its
  units are no waiver's
  ([signoff.md](../internal/decisions/signoff.md#the-matching-test), "A
  drawing's waiver of a matched group's keep-off covers that drawing's
  conductors alone: ...").
- **The record of turned plates.** `Geometry.turned` holds a device once for
  each turn and mirror that its units stand at, where today it holds it once.
  The flatten unites the plates of entries of one device, turn and mirror, and
  keeps the others apart, so a square capacitor's units keep their own turns.
  Its readers take a device's entries together: the flat extraction's
  (`ledare/layout/devices/turned.rs`), the recognition's
  (`ledare/signoff/passive_units.py`) and the layout view's iterate them
  already; LVS's reference and the dummies' reader are to check in the step.

**The centroid guard** holds the tiles as it holds rows:

- **In the block,** a row of cells gives the guard its subcells' subtree counts
  as its places, so a gap between two rows of tiles that the lowering derives is
  refused where the members stand on its two sides in unequal shares, as between
  two rows of units today.
- **In a subcell** that draws a matched group's capacitor in part, every gap
  between its rows is pinned, and a free one is refused at its `place_rows`,
  naming the gap. A tile's own guard can't judge a gap: it moves the tile's rows
  and every row beyond the tile in the block, which the tile doesn't see. A
  pinned gap moves nothing. This is the rule that rows of units in unequal
  shares meet already.

### A paired capacitor in tiles (step 5b)

A pair may be drawn in part where every drawing that draws units of either
member pictures the pair about its own axis.

- **A part states the pairs that it pictures.** A subcell pictures a pair where
  its own rows' check held every unit that it draws of one member to a unit of
  the other as its image, about its axis at x = 0; or where each of its callees
  that draws units of either does, standing alone in its row, turned no quarter,
  and its own rows draw units of neither. The cut rule that a subcell that draws
  a pair has an axis reads so of one that draws units of a member.
- **The parent asks it of every contribution.** For each pair, its own rows that
  draw units of a member picture it, as today, and so does each subcell that it
  places whose subtree draws units of either. One that doesn't is refused,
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

- **Steps 2 and 3, one merge request: pools in the recognition, and the group
  that isn't measured.** `passive_units.rs` and its Python, the routing over
  resistors' findings, the matching report's and the symmetry report's words,
  the sign-off table, [intents.md](../intents.md) and
  [layout_coverage.md](../layout_coverage.md). Gate: [Acceptance](#acceptance),
  steps 2 and 3; every existing matching and symmetry report unchanged.

- **Step 4: fill exclusions by row.**

  - **4a. The descriptor's figure and `finish`'s refusal.** It reads the shapes
    as drawn, so it is independent of 4b.
  - **4b. Rows in the statement's messages,** the placement, the drawing and
    `excluded_areas`; the diagram's form, which names rows already.

  Gate: [Acceptance](#acceptance), step 4; every existing layout's GDS and cell
  library byte-identical. The messages that gain a field change.

- **Step 5: units in subcells.**

  - **5a. Counts,** the cut, the call tree, the placement, the guard, `finish`
    and the flatten.
  - **5b. A pair in tiles.**

  Gate: [Acceptance](#acceptance), step 5; every existing layout's GDS and cell
  library byte-identical, as none draws a capacitor in part.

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
- A card without a size, one of no candidate's size, and one whose `m` is 2,
  each refused by its name; a card that no device's key matches, left to the
  names check as today.
- A nominal test of a block with two capacitors in parallel builds and runs.

Step 2: a block with two capacitors in parallel in no group passes its matching
test; so does one with two resistors in parallel with their ends swapped. Two
resistors of one size on two body nets, and gf180mcuD's `ppolyf_u` beside
`ppolyf_u_1k` of one size on the same nets, are refused, each in words that say
what the shapes don't show. The three tests that pin today's refusal change
(`passive_units_tests.rs`, `passive_units_test.py`, `matching/report_tests.rs`).

Step 3, each through the matching test, the symmetry test and the sign-off
table:

- The smallest reproduction of `cdac-matching-parallel-passives`
  (`precise_match(["CA", "CB"])`, both from `top` to `b`): not checked and not
  compared, in the words above; the table's lines Unsupported; both tests pass.
- A group of `CA` and `CC` where a larger `CB` is in parallel with `CA`: the
  same, though the recognition tells `CB`'s plates from `CA`'s. The same wiring
  rule and the drops measure nothing of it.
- The same with `CB` back to back with `CA`.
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
- **Refused:** a statement over the first and third rows where another names the
  second, naming both.
- **A diagram and a script** that state the same rows draw the same exclusions.
- **A statement of a block and a passive row** draws one box, as today.

Step 5, the same array drawn in tiles:

- Through DRC, LVS, the matching test, the symmetry test, which compares the
  group, and the spec after layout with its Monte Carlo samples, each with one
  capacitor a bit.
- **Nested:** a capacitor of four units, one drawn by the block's own layout,
  one by a subcell, one by that subcell's callee and one by a sibling, draws
  through LVS. A net that only that capacitor's units in the subcell and its
  callee join is a port of the callee and none of the subcell.
- **Refused by the plan,** each naming the drawings: units that sum to other
  than the multiplier; a net that a capacitor's units in two subcells join and
  that a subcell doesn't pin; a capacitor that isn't square, turned a quarter in
  one tile and not in another; a capacitor in a row of its own and in units
  elsewhere.
- **Refused by `finish`:** a subcell's cell whose plates of a capacitor are
  other than its part's count, handed to `finish` past the plan.
- **Turned:** a capacitor that isn't square, a quarter in one tile and three
  quarters in another, through LVS and an extraction that writes the schematic's
  width and length; a square one at four turns, each plate recorded at its own.
- **The guard:** two rows of tiles with a member in unequal shares across a free
  gap, refused, naming the group and the gap, and accepted with the gap pinned;
  a free gap inside a tile, refused at the tile.
- **A waiver** of the group in a tile, refused; in the block's own layout,
  accepted, with a tile's conductors named as what no waiver covers.
- 5b: a pair in two mirrored tiles in a column, through the symmetry test; a
  second tile that draws as many units of each member in a row without an axis,
  and one whose mirrored row gives a member itself as its image, each refused
  naming the second tile.

Each new target states its size and timeout beside it.

## What it changes of the decisions

Each entry is rewritten by the step that changes it, not by this proposal.

| Entry | Change | Step |
| -- | -- | -- |
| [netlists_and_simulation.md](../internal/decisions/netlists_and_simulation.md#the-simulator), "Mismatch is dealt by device: ..." | A passive's units are ranked in the netlist among those of its pool, of its size and, of a capacitor, its ends' order; what dealing keeps is the set of draws; "ranking a resistor's or capacitor's units by place" stays rejected | 1 |
| [signoff.md](../internal/decisions/signoff.md#net-names), "Extraction checks the labels against the schematic." | Stands: devices in parallel on the same nets are one | 1 |
| [signoff.md](../internal/decisions/signoff.md#the-matching-test), "A group of resistors or of capacitors is measured by the same rules, ..." | The recognition pools passives in parallel of one size, not dummies alone, and says what it refuses for want of evidence; "the drawing code's account of what it drew" stays rejected | 2 |
| [signoff.md](../internal/decisions/signoff.md#the-matching-test), "A layout's matched groups are measured by a check per block and PDK, ..." | A group with a member in parallel with another passive is listed as not checked, beside groups of instances | 3 |
| [signoff.md](../internal/decisions/signoff.md#the-symmetry-test), "The symmetry test compares the members of matched groups, ..." | Says what in parallel is: of a passive, another of its kind on its two nets, whatever its size | 3 |
| [signoff.md](../internal/decisions/signoff.md#the-sign-off-table), "A line of the sign-off table is rated ..." | Of the matching test too, such a group is Unsupported | 3 |
| [layout_library.md](../internal/decisions/layout_library.md#resistors-capacitors-and-diodes), "MIM capacitors keep the foundry's fill out from under them." | "Splitting the NDMY of a capacitor larger than DE.3 allows" is no longer rejected: a block has one; the descriptor states the limit and `finish` holds it | 4 |
| [layout_library.md](../internal/decisions/layout_library.md#resistors-capacitors-and-diodes), "A block states where the foundry's fill is kept out, ..." | A statement names passive rows; a capacitor's rows may be in several; no statement's box crosses another's row | 4 |
| [routing.md](../internal/decisions/routing.md#procedural-layouts), "A row of capacitor units is a script's word, ..." | "Every unit of a capacitor in one `exclude_fill` row by row, as two statements" is no longer rejected | 4 |
| [routing.md](../internal/decisions/routing.md#stick-diagrams), "A subcell's part is a cut of its block's circuit, ..." | A part counts the units that its subtree draws of a capacitor in rows of units; such a capacitor drawn in part is outside the cut too | 5a |
| [layout_library.md](../internal/decisions/layout_library.md#hierarchy-and-pins), "A layout flattens each subcell of its stick diagram as `finish`'s last step, ..." | The flatten credits each subcell's count, and unites the records of turned plates by device, turn and mirror | 5a |
| [rows.md](../internal/decisions/rows.md#rows), "A row of capacitor units draws one unit of a capacitor of the schematic at each place of its pattern, ..." | A drawing's rows hold as many units as its own count; a quarter-turn parity holds across the tree | 5a |
| [routing.md](../internal/decisions/routing.md#stick-diagrams), "A group in several rows across a derived gap is declared symmetric top to bottom." | A row of cells counts its subcells' units; a subcell that draws a group's capacitor in part pins its gaps | 5a |
| [signoff.md](../internal/decisions/signoff.md#the-matching-test), "A drawing's waiver of a matched group's keep-off covers that drawing's conductors alone: ..." | Stands; a group of which a subcell draws a member in part is several layouts' | 5a |
| [routing.md](../internal/decisions/routing.md#native-rows-and-frames), "A row of cells places the schematic's instances as the cells that their ..." | A subcell is credited with the pairs that its part pictures, and every drawing that draws units of a pair's member pictures it | 5b |

## Risks

- **What reading can't show.** The lists under
  [Where the code stands](#where-the-code-stands) come from reading. A reader
  that they miss changes a step's size, not the design. Step 5a's list is the
  longest and the likeliest to be short.
- **Step 5a's misses are silent.** A net that crosses no cut, a count credited
  twice and a guard that skips a group each pass without a word. Each has a
  refusal in [Acceptance](#acceptance), the count's handed to `finish` past the
  plan, so that the fixture, not the reading, shows it closed.
- **Step 3 is quieter than today.** A block whose matching test fails whole
  today passes with a line rated Unsupported. The line and the report's words
  are what say it ([Open questions](#open-questions), 1).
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
  taught the size and order that the others tell devices apart by, for a
  schematic shape that the decisions reject and that step 5 leaves no reason
  for.
- **Refusing such a group where the circuit is validated.** It refuses circuits
  that state something
  ([above](#a-group-with-a-member-in-parallel-isnt-measured-step-3)), in two
  validators.
- **Refusing only a group whose members are in one pool.** A member in parallel
  with a device of another size is told apart by the recognition and by nothing
  else: the same wiring rule would measure the other's plates as the member's.
- **Dealing by cell and nets alone**, the downstream patch. Wrong for two sizes
  on one pair of nets, and for two capacitors back to back.
- **Mapping extracted passives by where they stand.** The extraction has their
  points, but writing them changes every extracted netlist, which the decision
  rejects, and units of one size in parallel are interchangeable.
- **Splitting a capacitor's exclusion inside `finish`.** The 20 µm between the
  pieces changes the placement and the routing, which are done by then.
- **Step 4 alone.** One layout of a 12-bit array is one lowering, which the
  downstream block measured at 228 s for 8 bits against 23 s in tiles.
- **A child block a tile.** It changes the schematic's hierarchy to suit the
  layout, and joins the tiles' capacitors in parallel across instances.
- **Leaving the gaps between tiles to the matching test.** The decision holds
  the guard at every size that the statements do, not at the one drawn.
- **One record of turned plates a device.** A square capacitor's units in tiles
  turned unalike have no one turn to record.

## Left for later

- **A pair whose members stand in two tiles, and tiles in a grid about one
  axis.** Two subcells are two solves, and nothing holds a point of one against
  one of the other. It would take a subcell placed as another's mirror image
  under a renaming of its devices and nets, a proposal of its own. Rows paired
  top to bottom across tiles are the same.
- **Rules for a matched group of instances.** The leaf construction's bits are
  groups of instances, which the matching and symmetry tests list as not
  compared. A proposal of its own.
- **One identity of a passive in parallel for every reader.** The names' key
  with a size and a capacitor's order, so that the symmetry test names devices
  of two sizes apart and gives each its own current, and the electromigration
  check's inlets give resistors of two sizes their own strips. It would let a
  group with a member in parallel with a device of another size be measured.
- **Telling `ppolyf_u` from `ppolyf_u_1k` by the marker,** in the recognition,
  when a block has both on one pair of nets.
- **A part that states its free gaps,** each with the units beyond it, so that
  the block's guard could judge a tile's gap where a tile must not pin it.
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
