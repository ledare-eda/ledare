<!--
SPDX-FileCopyrightText: Lumiary AB
SPDX-License-Identifier: Apache-2.0
-->

# Proposal: a large capacitor drawn in tiles, and passives in parallel taken as one

Status: proposed on 2026-12-04, based on `main` at `4835ead63`. No production
code has been changed. [Where the code stands](#where-the-code-stands) is read
from the code, in part by three read-only audits whose main claims were checked
against the source; nothing was built or run for it ([Risks](#risks), "What
reading can't show").

## What

A schematic keeps one capacitor per bit of a large array, whatever its layout
does, and the checks take passives that really are in parallel as one device.
Five steps:

1. **Post-layout simulation deals the units of passives in parallel.** Extracted
   passives of one cell and one size on the same two nets are dealt to the
   schematic devices on those nets, each as many as its multiplier, where today
   any two candidates are refused.
2. **Unit recognition pools passives in parallel.** The matching test's reading
   of strips and plates takes passives of one cell, body net, size and end order
   on the same two nets as one pool, as it takes dummies today, and tells those
   of other sizes apart by size.
3. **A matched group that names passives in parallel with each other, or part of
   a pool, is refused where the circuit is validated,** saying to write one
   device with a multiplier.
4. **A fill exclusion names rows, so a capacitor may stand in several,** and
   `finish` refuses a merged exclusion larger than the PDK allows before DRC
   does.
5. **A subcell draws some of a capacitor's units.** The call tree checks that
   the units drawn across the block's layout and its subcells are as many as the
   multiplier. Step 5b lets a paired capacitor be drawn so where every tile
   draws both members about its own axis.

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
the matching test's recognition of passive units; the circuit's validation of
matched groups; `exclude_fill` in scripts and diagrams, the rows' placement and
`finish`'s checks of it, and the descriptor's figure for the largest exclusion;
a subcell's part, the call tree's checks, the placement's count of capacitor
units, `finish`'s counts and the flatten; and the docs and decisions that state
them.

Out of scope, each with its reason under [Not chosen](#not-chosen) or
[Left for later](#left-for-later):

- Measuring a matched group whose members are in parallel with each other.
- A pair whose members stand in two tiles, or tiles in a grid about one axis.
- Rules for a matched group of instances.
- MOSFETs in parallel on the same nets.
- A subcell that draws some of a resistor's strips or of a MOSFET's fingers.
- Mapping extracted passives by where they stand.

## Where the code stands

### Post-layout units

`ledare/layout/places.py`, `units()`, pairs each extracted passive with the
schematic's candidates by `names.Device.key` (`ledare/layout/names.py`), which
is the cell and the two ends' nets, either way round, and raises a `PlacesError`
where a device has more than one candidate ("which a Monte Carlo sample can't
tell apart"). It is reached by every post-layout test, as the fixture's
annotation asks for the units whatever the test
(`ledare/spec/measurements/framework/protocol.py`, `_annotated`).

- **The key has no size.** Both PDKs use one MIM cell for every size, and their
  resistor cells take any length, so two capacitors of two sizes on one pair of
  nets are candidates of each other. The extracted netlist carries each
  passive's width and length (`ledare/circuit/external_spice.py`'s vocabulary
  reads them), restored to the schematic's for a plate turned a quarter
  (`ledare/layout/devices/turned.rs`), so candidates can be told apart by size.
- **A sample is tied to a unit by its device's path and its index**
  (`ledare/sim/compile/mismatch.rs`, `unit`: `"DUT/X1/C1#3:..."`). Before layout
  a device of multiplier m is one instance whose value is its units' sum over
  the square root of m; after layout each extracted card takes one unit's draw.
  The decision already ranks a passive's units by the netlist's order, "as the
  netlist gives no place of them", since "a device's units are alike and in
  parallel, so their order matters to their own values only"
  ([netlists_and_simulation.md](../internal/decisions/netlists_and_simulation.md#the-simulator),
  "Mismatch is dealt by device: ..."). Dealing the units of one pair of nets
  across the devices on it keeps the set of draws on the pair, so the pair's
  total is the same before and after layout to first order, exactly as a single
  device's is; which device a unit is named after changes, which the flat
  circuit can't see. That holds for units of one size only: a draw's effect goes
  with the plate's area.
- **Nothing else reads the mapping.** The names check
  (`ledare/circuit/net_names.rs`, `check`) and the symmetry test's
  `extracted_terminals` take devices in parallel as one already; the voltage,
  hot carrier and resistor current checks read the schematic alone.
- **To check in step 1:** two dummy capacitors or resistors of one size with
  both ends on one net look refused here too, as two candidates, though the
  matching test pools them. Read, not run.

### The matching test's units

`ledare/signoff/passive_units.rs` gives each strip and plate of a placed cell
its device by the nets of its ends (`Devices::matched`), and refuses a unit with
more than one candidate unless they are dummies, both ends on one net, which are
told apart by size and pooled where of one size (`pools`), "as which of them a
unit is matters to nothing" (`ledare/signoff/passive_units.py`). The count of a
pool's units against its multipliers' sum is there already (`miscounted`).

- **The recognition is the cell's, not a group's.** A block with two passives in
  parallel that are in no matched group fails its matching test whole.
- **A device as the recognition reads it has no cell and no body net**
  (`Passive`: its ends, its size, its multiplier). gf180mcuD's `ppolyf_u` and
  `ppolyf_u_1k` draw the same body and head layers, so two of them on the same
  nets and of one size can't be told apart by their shapes.
- **A resistor's key is its ends either way round** (`either_way`), and the
  current direction rule reads which side its terminal a is on (`a_side`) from
  the one device found, so two resistors in parallel declared with their ends
  swapped would be read as one direction.
- **Its only readers are the matching test and the routing over resistors**
  (`ledare/signoff/cells/matched.rs`). The electromigration and poly checks read
  the shapes directly and pair plates with devices by nets, summing multipliers
  (`ledare/signoff/electromigration/entering.rs`).
- **The same wiring rule reads those inlets, one for each schematic device in
  parallel on a plate** (`ledare/signoff/matching/wiring.rs`), so a group
  measured with pooled members would count each plate once for each device. This
  is why [step 3](#the-design) refuses such a group and no step measures one.
- **The sign-off table reads a group's members from its name**, split at `/`
  (`ledare/signoff/table/matching.rs`, `members_of`), and exceptions name items
  by it.

### The symmetry test

`extracted_terminals` (`ledare/signoff/symmetry/compare.rs`) names devices in
parallel `A+B`, and `compare_groups` (`ledare/signoff/symmetry/groups.rs`)
reports a group with such a member as not compared, which the sign-off table
rates Unsupported
([signoff.md](../internal/decisions/signoff.md#the-sign-off-table), "A line of
the sign-off table is rated ..."). The circuit's validation holds a group's
members to one cell, width and length (`ledare/circuit/validate.rs`,
`check_group` and `unit`).

### A fill exclusion takes a capacitor whole

- **A script's statement.** `exclude_fill` names rows, each once over the
  script's calls, but the host turns them into device names, and refuses a
  statement that names a row of a capacitor's units and not every other row that
  holds one: "the capacitor is one member, whole"
  (`ledare/layout/procedural/rows.rs`, `ledare/layout/procedural/cells.rs`).
- **The messages carry members, not rows:** `FillGroup.instances`
  (`ledare/layout/rows/declarations.proto`) and `FillExclusion.members`
  (`ledare/layout/stick/expansion/expansion.proto`).
- **The placement finds a row's group by its devices**
  (`ledare/layout/rows/native.rs`, `fill_groups`: the first group that holds any
  device of the row). Were a capacitor in two groups, every row of it would be
  taken for the first group's, and the rows would keep no exclusion's space
  between the two, silently.
- **The drawing refuses a member in two statements**
  (`ledare/layout/draw/applied.rs`), and `finish` collects every passive row
  that holds a member into one box (`ledare/layout/draw/finishing_checks.rs`,
  `excluded_areas`). Its checks of the shapes themselves read plain rectangles
  (`ledare/layout/finish/fill_exclusion.rs`) and take several areas over one
  capacitor's plates as they are.
- **DE.3 is a comment.** `pdks/gf180mcuD/gf180mcuD.txtpb` states DE.4's 20 µm as
  the layer's space and DE.3's 15000 µm² in a comment only; the deck checks the
  merged NDMY. The descriptor has the shape of such a figure already,
  `SharedPlateLimit`, a rule's name and an area (`ledare/pdk/pdk.proto`).
- **Two decisions rejected the split for want of a block that needed it:**
  "splitting the NDMY of a capacitor larger than DE.3 allows (more code for
  capacitors of 30 pF and more, which no block has)"
  ([layout_library.md](../internal/decisions/layout_library.md#resistors-capacitors-and-diodes),
  "MIM capacitors keep the foundry's fill out from under them."), and "every
  unit of a capacitor in one `exclude_fill` row by row, as two statements"
  ([routing.md](../internal/decisions/routing.md#procedural-layouts), "A row of
  capacitor units is a script's word, ..."). The 12-bit array's MSB is 111.7 pF.
- **MIMTM.11 is not the next limit for rows of units.** It caps the top plate
  over one piece of bottom plate's metal at 10,000 µm², and each unit of a row
  of units has a bottom plate of its own (`ledare/layout/devices/passives.rs`).

### A subcell owns a device whole

- **The call tree.** `ledare/layout/model/cuts.rs` gives each device one owner,
  refuses a second drawing of it, and refuses a pair of the schematic's whose
  members have two owners, "as no statement holds a point of one solve against
  one of another". Both front ends share it.
- **A part lists device names, without counts**
  (`ledare/layout/model/part.proto`). A net crosses a subcell's cut where a
  device that it doesn't own has it (`ledare/layout/procedural/plan.rs`,
  `Circuit::outside`; `ledare/layout/stick/frontend/parts.rs`). A capacitor
  drawn in part would be owned, so a net that only the units of one capacitor in
  two subcells join would be found to cross no cut.
- **The placement holds one drawing's units to the whole multiplier**
  (`ledare/layout/rows/native.rs`, `units_counted`), and holds a capacitor that
  isn't square to one turn across that drawing's rows only.
- **`finish` credits a subcell with the whole device:** it adds each owned
  device's full count once for each subcell whose part names it
  (`ledare/layout/draw/finishing_records.rs`).
- **The flatten appends each subcell's record of turned plates**
  (`ledare/layout/subcells.py`), where `Geometry.turned` holds each device once
  (`ledare/layout/cell.proto`).
- **The centroid guard skips a group where any member has no unit in the
  drawing** (`ledare/layout/rows/centroids.rs`), and a row of cells gives it no
  places, so the gaps between tiles are held by nothing before the matching
  test.
- **A pair in a subcell.** A subcell that draws both members of a pair in a
  mirrored row of units carries that axis at its x = 0, stands alone in its row
  of cells, and is credited with the pair by its parent's check
  (`ledare/layout/rows/inputs.rs`, which keeps the first row that pictures a
  pair). Pairing two rows top to bottom inside a subcell is refused
  ([capacitor_pairs.md](done/capacitor_pairs.md)).
- **After the flatten the block is one cell on the block's nets**
  ([layout_library.md](../internal/decisions/layout_library.md#hierarchy-and-pins),
  "A layout flattens each subcell of its stick diagram as `finish`'s last step,
  ..."), so the matching test's recognition, the electromigration check, LVS and
  the post-layout mapping read one capacitor a bit, as from a layout without
  subcells.

## The design

### Passives in parallel are one pool (steps 1 and 2)

A pool is the passives of one module, of one cell, one body net, one width and
length, with their two ends on the same two nets in the same order. A capacitor
has no body net, and its ends are its top and bottom plates', which the shapes
tell apart. The pool's first device by name stands for it, and its units are as
many as its members' multipliers together, as for dummies today.

- **Step 1, `places.py`.** Each extracted passive's candidates are narrowed to
  those of its width and length, read from its card by the descriptor's
  parameter names and length unit, as LVS reads them
  (`ledare/signoff/lvs/lvs.rs`). None left is a `PlacesError` that names the
  extracted size and the candidates'. What remains is a pool: its cards must be
  as many as its multipliers' sum, one error for the pool otherwise, and they
  are dealt in the netlist's order to its devices by name, each as many as its
  multiplier. A device alone on its nets is a pool of one, so there is one path.
  The paths of a block's children's devices are pooled the same, as the flat
  netlist names them on the parent's nets.
- **Step 2, `passive_units.rs`.** `Passive` gains its cell and body net. A unit
  with several candidates takes those of its size, as a dummy's does today, and
  is the pool's if they are one pool. It stays an error where the candidates of
  its size are of two cells or two body nets, which the shapes can't tell apart,
  or are resistors with their ends the other way round, which the current
  direction rule would misread. The crate gives each pool's members beside the
  units, so that a finding of the routing over resistors names them all.
- **What doesn't change.** `names.matched`, the names check and the extraction;
  the symmetry test, whose `A+B` devices already carry every member's current.

### A matched group takes whole devices (step 3)

`check_group` refuses a group of resistors or capacitors where two of its
members are in one pool, and where a member is in a pool with a device that the
group leaves out:

```text
match group CA/CB: CA and CB are in parallel, from top to b, and of one size:
they are one capacitor, which a group can't match against itself; write one
capacitor with their multipliers' sum
```

The first is no intent: the ratio of two devices in parallel can't be observed.
The second can't be measured: neither the shapes nor the extracted netlist tell
the member's units from the other's. Both are schematics that follow a layout,
and after step 5 no layout asks for them. With it, no group reaches the matching
test or the symmetry test with a pooled member, so neither changes how it
measures a group.

### A fill exclusion names rows (step 4)

- **The statement.** `exclude_fill(row, ..., why = ...)` reads as today, each
  row named once over the script's calls. The rule that a statement names every
  row of a capacitor goes: a capacitor's rows may be in several statements, or
  some in none, each unit keeping its own exclusion as today.
- **The messages** carry the passive rows' names beside the members
  (`FillGroup.rows`, `FillExclusion.rows`); blocks and subcells stay members.
  The placement finds a passive row's group by its name, the drawing refuses a
  row in two statements where it refused a member, and `excluded_areas` unions
  the rows that a statement names.
- **The space between groups** is the exclusion's own, 20 µm on gf180mcuD, which
  the stacking keeps already between passive rows of two statements.
- **The largest exclusion.** The descriptor states it,
  `LayoutRules.fill_exclusion_limit`, a rule's name and an area in nm² as
  `SharedPlateLimit` is (gf180mcuD: DE.3, 15000 µm²; sky130A none). `finish`
  merges the fill exclusion's shapes of the whole cell, its placed blocks' and
  subcells' among them, as the deck does, and refuses each piece past it, naming
  the statements whose areas it merges and its area.

### A subcell draws some of a capacitor's units (step 5a)

Only a capacitor drawn by rows of capacitor units is drawn in part. Each place
of such a row is one unit with a bottom plate of its own, so nothing of the
device is shared between two drawings but its nets. Every other device stays
whole, in a script and in a diagram, which has no rows of units.

- **A part counts.** `Part` gains each such capacitor's units in the drawing
  beside `devices`.
- **Its cut.** A capacitor of which a subcell draws fewer units than its
  multiplier counts as outside it too, so both of its nets cross the cut.
- **The call tree** sums a capacitor's units over the block's own layout and its
  subcells and refuses a sum other than its multiplier, naming each drawing's
  count; and holds a capacitor that isn't square to one turn across them, each
  subcell's turn composed with its placement's.
- **The placement** holds a drawing's rows to its part's count.
- **`finish`** adds each subcell's count, and refuses a block whose own count
  and its subcells' are not the multiplier together.
- **The flatten** merges the records of turned plates by device.
- **The centroid guard** stays a drawing's own in step 5a, so the gaps between
  tiles are the matching test's to find ([Open questions](#open-questions), 3).

### A paired capacitor in tiles (step 5b)

A pair may be drawn in part where every drawing that draws units of one member
draws as many of the other, each a subcell that carries its axis. So each tile
is a mirrored row of units, alone in its row of cells, and the tiles stand in a
column on the block's axis. The ownership rule in `cuts.rs` becomes that; the
parent's check keeps every row that pictures a pair, not the first; and the rule
that a capacitor's units have units of one capacitor as their images holds
across the tiles. Tiles side by side about one axis, and rows paired top to
bottom across tiles, stay refused ([Left for later](#left-for-later)).

## Steps

Each is a merge request or two and leaves `bazel test //...` green. The
downstream project stays on its pinned Ledare until all have landed, so no step
keeps a path open for it meanwhile.

0. **The docs say the limits.** [layout.md](../layout.md#fill-exclusion) and
   [procedural_layouts.md](../procedural_layouts.md#rows-of-capacitor-units) say
   that one `exclude_fill` draws one shape over its rows, at most DE.3's area on
   gf180mcuD; [layout_coverage.md](../layout_coverage.md) says that passives in
   parallel on the same nets fail the matching test and post-layout simulation.
   Docs only; each later step rewrites its part.

1. **Post-layout units.** `places.py`, its tests, the decision and
   [simulations.md](../simulations.md). Independent. Gate:
   [Acceptance](#acceptance), step 1; every existing block's post-layout decks
   byte-identical.

2. **Pools in the recognition.** `passive_units.rs` and its Python, the routing
   over resistors' findings. Lands with or after step 3. Gate:
   [Acceptance](#acceptance), step 2; every existing matching report unchanged.

3. **The refusal.** `validate.rs`, its messages, [intents.md](../intents.md).
   Gate: [Acceptance](#acceptance), step 3; no block of the repository is
   refused.

4. **Fill exclusions by row.**

   - **4a. The descriptor's figure and `finish`'s refusal.** Independent of 4b.
   - **4b. Rows in the statement's messages,** the placement, the drawing and
     `excluded_areas`; the diagram's form, which names rows already.

   Gate: [Acceptance](#acceptance), step 4; every existing layout's outputs
   byte-identical.

5. **Units in subcells.**

   - **5a. Counts,** the cut, the call tree, the placement, `finish` and the
     flatten.
   - **5b. A pair in tiles.**

   Gate: [Acceptance](#acceptance), step 5; every existing layout's outputs
   byte-identical, as none draws a capacitor in part.

## Acceptance

Step 1, in `ledare/layout/places_test.py` and beside
`framework_tests/private/mismatch_units_test.py`:

- Two capacitors of one size on one pair of nets, in one module and across two
  instances of a child, each take as many units as their multiplier.
- Two of two sizes on one pair of nets each take their own.
- A pool with too few or too many extracted units is one error that names the
  pool, and a card of no candidate's size names the sizes.
- Two resistors with their ends the other way round, and two on other body nets.
- The same sample before and after layout: the total on the pair of nets within
  what the layout itself moves it, as for one device.

Step 2: a block with two capacitors in parallel in no group passes its matching
test; the unit of two cells that draw alike, and the resistors with their ends
swapped, are refused as today, in words that say which; the three tests that pin
today's refusal change (`passive_units_tests.rs`, `passive_units_test.py`,
`matching/report_tests.rs`).

Step 3: the smallest reproduction of `cdac-matching-parallel-passives`
(`precise_match(["CA", "CB"])`, both from `top` to `b`) is refused in the words
above; so is a group of `CA` and `CC` where `CB`, of their size, is in parallel
with `CA`.

Step 4, on gf180mcuD:

- A fixture PDK with a small limit: `finish` refuses a merged exclusion past it,
  naming its statements, also where it merges across a placed block.
- An array of one capacitor a bit, 8 bits of the smallest unit, in one layout
  with its rows in several statements, draws through DRC, DE.3 and DE.4 among
  it, and LVS; its matching test measures the group with each bit one member.
- A capacitor in two statements keeps 20 µm between the two groups' rows.

Step 5, the same array drawn in tiles:

- Through DRC, LVS, the matching test, the symmetry test, which compares the
  group, and the spec after layout with its Monte Carlo samples, each with one
  capacitor a bit.
- Refused, each in words that name the drawings: units that sum to other than
  the multiplier; a net that only one capacitor's units in two subcells join and
  that the subcell doesn't pin; a capacitor that isn't square, turned in one
  tile and not in another.
- 5b: a pair of capacitors in two mirrored tiles in a column, through the
  symmetry test; one member in a tile without the other, refused.

Each new target states its size and timeout beside it.

## What it changes of the decisions

Each entry is rewritten by the step that changes it, not by this proposal.

| Entry | Change | Step |
| -- | -- | -- |
| [netlists_and_simulation.md](../internal/decisions/netlists_and_simulation.md#the-simulator), "Mismatch is dealt by device: ..." | A passive's units are ranked in the netlist among those of its pool, of its size; "ranking a resistor's or capacitor's units by place" stays rejected | 1 |
| [signoff.md](../internal/decisions/signoff.md#net-names), "Extraction checks the labels against the schematic." | Stands: devices in parallel on the same nets are one | 1 |
| [signoff.md](../internal/decisions/signoff.md#the-matching-test), "A group of resistors or of capacitors is measured by the same rules, ..." | The recognition pools passives in parallel of one cell, body net, size and end order, not dummies alone; "the drawing code's account of what it drew" stays rejected | 2 |
| [signoff.md](../internal/decisions/signoff.md#the-symmetry-test), "The symmetry test compares the members of matched groups, ..." | A group whose members are in parallel is a group of MOSFETs; of passives it is refused where the circuit is validated | 3 |
| [signoff.md](../internal/decisions/signoff.md#the-sign-off-table), "A line of the sign-off table is rated ..." | The same, of what is Unsupported | 3 |
| [layout_library.md](../internal/decisions/layout_library.md#resistors-capacitors-and-diodes), "MIM capacitors keep the foundry's fill out from under them." | "Splitting the NDMY of a capacitor larger than DE.3 allows" is no longer rejected: a block has one; the descriptor states the limit and `finish` holds it | 4 |
| [layout_library.md](../internal/decisions/layout_library.md#resistors-capacitors-and-diodes), "A block states where the foundry's fill is kept out, ..." | A statement names passive rows; a capacitor's rows may be in several | 4 |
| [routing.md](../internal/decisions/routing.md#procedural-layouts), "A row of capacitor units is a script's word, ..." | "Every unit of a capacitor in one `exclude_fill` row by row, as two statements" is no longer rejected | 4 |
| [routing.md](../internal/decisions/routing.md#stick-diagrams), "A subcell's part is a cut of its block's circuit, ..." | A part counts the units that it draws of a capacitor in rows of units; such a capacitor drawn in part is outside the cut too | 5a |
| [layout_library.md](../internal/decisions/layout_library.md#hierarchy-and-pins), "A layout flattens each subcell of its stick diagram as `finish`'s last step, ..." | The flatten merges the records of turned plates by device | 5a |
| [rows.md](../internal/decisions/rows.md#rows), "A row of capacitor units draws one unit of a capacitor of the schematic at each place of its pattern, ..." | A drawing's rows hold as many units as its part's count | 5a |

## Risks

- **What reading can't show.** The lists under
  [Where the code stands](#where-the-code-stands) come from reading. A reader
  that they miss changes a step's size, not the design. Step 5a's list is the
  longest and the likeliest to be short.
- **Step 5a's misses are silent.** A net that crosses no cut, a count credited
  twice and a guard that skips a group each pass without a word. Each has a
  refusal in [Acceptance](#acceptance) so that the fixture, not the reading,
  shows it closed.
- **Step 3 refuses a circuit that validates today.** A block without a layout
  that matches two passives in parallel passes its checks today and stops
  passing. None of the repository's does; a project that has one writes one
  device.
- **An exact size.** Step 1 tells candidates apart by width and length in nm,
  which rests on the extraction writing the schematic's size, as LVS's
  comparison does today. A PDK whose extraction rounds would refuse, loudly.
- **The limits past these.** A tiled array of thousands of units meets the
  matching report's memory, the electromigration mesh, and the lowering's
  message sizes, each reported downstream and none this proposal's. On gf180mcuD
  an exclusion more than 80 µm on both sides near transistors also asks for a
  substrate tie between them (DCF.11b), in a parent.

## Open questions

1. **A capacitor's ends in step 1.** `names.Device.key` takes a capacitor's ends
   either way round and LVS keeps them in order. Leaning: narrow by order where
   the card gives it, so that two capacitors back to back stay two devices.
2. **Where step 3 refuses.** The circuit's validation reaches every block, with
   or without a layout. The alternative is the matching and symmetry tests,
   which reach only laid-out blocks and leave a schematic that no layout can
   draw. Leaning: validation.
3. **The centroid guard across tiles.** Left to the matching test in step 5a.
   Summing the subcells' places into the block's guard would find a gap that
   moves a centroid before sign-off does; the array that asks for tiles is where
   it matters most. A step 5c if the fixture shows the need.
4. **Where the largest exclusion is stated.** On `LayoutRules`, with its rule's
   name, as `SharedPlateLimit`; or on the layer, beside its least area. Leaning:
   `LayoutRules`, as the refusal names the rule.
5. **Units for every post-layout test.** `_annotated` asks for the units of a
   test that deals no mismatch. Unchanged here; with step 1 it no longer
   refuses.

## Not chosen

- **Reading each plate's device from the drawing's record**, as
  `cdac-matching-parallel-passives` asks. The check would trust the code that it
  checks, which the matching decision rejects; and a piece's own centroid is a
  fact about names, not about silicon.
- **Measuring a group with pooled members.** It needs the pool's members as one
  member through the matching report, the same wiring rule's inlets, the
  symmetry test's drops and coupling, and the table's places, about a dozen
  files, for a schematic shape that the decisions reject and that step 5 leaves
  no reason for.
- **Dealing by cell and nets alone**, the downstream patch. Wrong for two sizes
  on one pair of nets.
- **Mapping extracted passives by where they stand.** The extraction has their
  points, but writing them changes every extracted netlist, which the decision
  rejects, and units of one size in parallel are interchangeable.
- **Splitting a capacitor's exclusion inside `finish`.** The 20 µm between the
  pieces changes the placement and the routing, which are done by then.
- **Step 4 alone.** One layout of a 12-bit array is one lowering, which the
  downstream block measured at 228 s for 8 bits against 23 s in tiles.
- **A child block a tile.** It changes the schematic's hierarchy to suit the
  layout, and joins the tiles' capacitors in parallel across instances.

## Left for later

- **A pair whose members stand in two tiles, and tiles in a grid about one
  axis.** Two subcells are two solves, and nothing holds a point of one against
  one of the other. It would take a subcell placed as another's mirror image
  under a renaming of its devices and nets, a proposal of its own. Rows paired
  top to bottom across tiles are the same.
- **Rules for a matched group of instances.** The leaf construction's bits are
  groups of instances, which the matching and symmetry tests list as not
  compared. A proposal of its own.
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
   tiled array inside one module then has no path but leaf blocks until step 5
   lands "seems ok".
3. **The downstream project isn't bumped until every step has landed.**
4. **A proposal, with step 5b in it;** the pair in two tiles, groups of
   instances and MOSFETs in parallel are left for later.
