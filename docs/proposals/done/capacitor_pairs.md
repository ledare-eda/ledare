<!--
SPDX-FileCopyrightText: Lumiary AB
SPDX-License-Identifier: Apache-2.0
-->

# Proposal: a symmetric pair of capacitors, drawn as mirror images

Status: implemented (proposed 2026-12-02, from a downstream project's feature
request whose comparator's charge pump holds its two bodies' voltages on a
symmetric pair of MIM capacitors that no layout of Ledare's could draw; reviewed
with that project until both sides agreed, with the user deciding its open
points under [The user's decisions](#the-users-decisions)). Built across these
pull requests:

- **#52:** the proposal.
- **#56 (step 1a):** Stick's `exclude_fill` takes passive rows (rows of
  resistors and of a capacitor) alongside rows of cells
  (`ledare/layout/stick/frontend/`, `ledare/layout/stick/expansion/`,
  `docs/stick_format.md`, `docs/layout.md`,
  `docs/internal/decisions/routing.md`).
- **#63:** a stacking fix uncovered during step 1a: `beyond_passives` in
  `ledare/layout/rows/stacking.rs` keeps a passive row's rules from the rows
  beyond a thin neighbour (fixing bare `[c1, tie, c2]`, which had stood bottom
  plates 0.38 µm apart on gf180mcuD and 0.32 µm on sky130A, breaking MIMTM.1,
  capm.2a, capm.2b, m3.3cd, and DE.4).
- **#59 (step 1b):** a frame's `mirror_y`, or its `half_turn` without `about`,
  pictures two capacitor rows as a pair (`DeclaredFrame.images`), checked by the
  pairs check (with evidence-based plate checking and the transistor rows'
  allowance keyed to rows with an axis of their own) and the placement's mirror
  check on netted shapes.
- **#71 and #72 (step 2):** a row of capacitor units takes an axis (`|`,
  `CapacitorUnits.right`, #71), and a procedural layout states top-to-bottom row
  images with `images` on `frame` or single-frame `place_rows` (#72).
- **#83:** the lowering gets a passive row's bound beyond its neighbour itself.
  Where no such bound raises a row with no gap stated, `least_apart` gives the
  zero-gap leasts and no bound, as before. Where one does, the rows as placed
  hold every neighbours-only least and every bound, and the lowering's floors
  (the leasts with the stated and pinned gaps) leave one bound at least unmet,
  it gives the neighbours-only leasts and every bound that those leasts alone
  don't hold (`Rows.beyond`), one that the floors hold among them, as the
  lowering's discovery holds the leasts alone; otherwise the frame keeps each
  gap as placed, as before. Each bound that the floors leave unmet and that has
  two rows or more between its two rows gets an objective level
  (`Objective.rows_between`) keeping those interior rows together, so the
  passive rows' own gaps take the slack (`beside`, with one row between, gets no
  level). Without a symmetry statement the slack stands in the bound's two edge
  gaps, divided as the later objective levels decide: a choice made in the
  implementation's review, in place of forcing the slack into one gap, and
  reported to the user. Before #83, a symmetry statement (or `alike`) that tied
  another gap to the gap that the stacking's fold had widened duplicated the
  widening (bottom plates 2.02 µm on gf180mcuD and 2.08 µm on sky130A across a
  tie; `ndmy` 36.53 µm in `one_frame`).
- **#82:** narrows `top_to_bottom` to a request that the mirrored fill also be
  mirrored across the drawn box's middle row, with no geometric check against
  the drawing: the fill is mirrored across both the axis (`x = 0`) and the
  middle row inside the band about the axis that both sides of the box share,
  and across the middle row alone beyond it, keeping its names and behaviour
  unchanged; adds an ungraded `Note` line in the sign-off table ("Fill mirrored
  across the middle", outside the Rules heading's tally), counted by a separate
  action (`LedareFillMirrored`) for the top cell's own fill
  ([layout_library.md](../../internal/decisions/layout_library.md#resistors-capacitors-and-diodes),
  [signoff.md](../../internal/decisions/signoff.md#the-sign-off-table)); and, on
  measuring the flag's effect on each layout (chosen in implementation and
  reported to the user), restores `top_to_bottom()` on `pair_centroid` and
  leaves `pair_imaged` unflagged.

What differed from the design:

- A `half_turn` with any written `about` writes no row images, as the text can't
  say that it turns about the frame's axis (#59).
- The plates are held by evidence of which plate is which: for a pair declared
  symmetric, by the symmetric pairs' map (`symmetry::mirror`), every net's
  image; for a pair declared only mirrored, by the map with the mirrored pairs
  (`symmetry::partial`) where it has an image, else by a net that both
  capacitors share, else not at all; and for a capacitor that is its own image,
  by the symmetric pairs' map and, where the schematic has mirrored pairs, by
  that mirrored evidence too ([rows.md](../../internal/decisions/rows.md#rows)).
  The advice to declare a pictured pair states that it checks neither the plates
  nor validation (#59).
- A subcell's layout pictures no top-to-bottom pair of two different capacitor
  rows: a subcell of one frame carries an axis at x = 0 to its parent only where
  a row with a `|` or a callee with an axis gives it one, and the parent's pairs
  check credits that axis with every pair that the part owns. Both Stick's front
  end (`subcell_capacitor_pairs`) and a script's `images` (`images_in`)
  therefore refuse pairing two different capacitor rows inside a subcell, while
  still allowing a row paired with itself ([Left for later](#left-for-later))
  (#59, #71, #72).
- The acceptance's two frames "without the rail" was wrong to assume two frames'
  axes align on their own: aligning frames at the rails on their axes stands
  both axes at one height whatever the frames' heights, whereas aligned at their
  tops or bottoms two axes stand at one height only where each stands as far
  from the aligned edge. Measured once on gf180mcuD aligned at their tops (#59),
  the capacitors' axis stood 1.76 µm from the transistors' frame's and the
  symmetry test refused its gate and drain wires' coupling, 0.176 against 0.205
  fF; it is no fixture, and [layout.md](../../layout.md#frames-side-by-side)
  states the limit (#59).
- `images` on `frame` and single-frame `place_rows` takes 2-tuples `(a, b)` for
  `"mirror_y"` or 3-tuples `(a, b, kind)` for `"mirror_y"` / `"half_turn"`,
  holding each pair as mirror images about their own midline without placing
  rows, holding gaps equal, or stating wire or fill symmetry (#72).
- `units.rs` refuses a mirrored row of units both when its span puts the axis
  between grid points (`span % (2 * grid) != 0`) and when a unit's drawn width
  across the row puts its plate middle between grid points
  (`width % (2 * grid) != 0`), before running the mirror check on netted shapes
  (#71).
- Building the Stick fixtures also noted an unrelated lowering limit: two rows
  of transistors whose sources one rail takes from both sides are refused, as no
  proof separates the two straps at one x; the fixtures give each row a rail of
  its own (#59).

Measured on `main`:

- **`ledare/layout/stick/cases/capacitor_fill_exclusion_test.py`** (unpaired
  passive rows through DRC and LVS on both PDKs): neighbouring capacitor rows
  with and without `exclude_fill`; bare `[c1, tie, c2]` with no gap stated
  (without `exclude_fill`, `ndmy` 20 µm apart on gf180mcuD and bottom plates 1.2
  µm apart on sky130A; under one `exclude_fill(c1, c2)`, bottom plates 1.2 µm
  apart on both PDKs with the stated box over both rows and the rail);
  explicitly spaced `[c1, tie, c2]`; a MIM capacitor over a resistor (excluding
  the resistor alone refused at `finish` on gf180mcuD; naming both passes on
  both PDKs); and the lowering-bound regression cases.
- **`ledare/tests/capacitor_pairs_test`** (with the expansion's
  `capacitor_pair_*` fixtures confirming the centre, paired strap joins, and
  equal tie gaps): `beside` (`c1`, `tie`, `c2` under one `exclude_fill` beside
  the transistors' frame, aligned at their ties, no gap stated) passes DRC, LVS,
  the symmetry test, `minimal_match` (top plates within 20 µm), and `axes_test`
  on both PDKs, its bottom plates 1.2 µm apart, 0.41 µm either side of the tie
  on gf180mcuD and 0.44 µm on sky130A. `one_frame` (`c1`, `M1`, `tie`, `M2`,
  `c2` under one `mirror_y`, no gap stated) passes DRC, LVS, and the symmetry
  test on both PDKs; on gf180mcuD, `axes_test` checks its spacing (`ndmy` 20.00
  µm apart, equal outer gaps — 4.485 µm from each transistor rail in
  `routing.md` — the transistors' rows 0.90 µm from their rails and 1.355 µm
  from the tie as the routing alone stands them, and `Objective.rows_between`
  holding the interior span). `refusals_test` holds the unpaired-order and
  wrong-side refusals.
- **`ledare/tests/capacitor_units_test`**: six drawn fixtures across two scripts
  (`pair_units.stk.star`: `pair_single`, `pair_double`, `pair_centroid`;
  `imaged_units.stk.star`: `pair_imaged_single`, `pair_imaged`,
  `pair_half_turn`), plus `pair_symmetry_test`, `imaged_symmetry_test`,
  `pair_refusals_test`, `imaged_refusals_test`, and `tie_gaps_test`, pass DRC,
  LVS, matching (including common centroid on `pair_centroid` and
  `pair_imaged`), symmetry (3, 6, 18 and 3, 6, 6 comparisons respectively with 0
  mismatches and no waivers on both PDKs), `tie_gaps_test` (bottom plates 1.2 µm
  apart, 0.41 µm either side of the tie on gf180mcuD and 0.44 µm on sky130A
  across all four two-row fixtures), and layout goldens on both PDKs.

One-off measurements (not kept as tests): on a throwaway copy of `beside`
without `exclude_fill` measured during #59 and carried in
[layout.md](../../layout.md#frames-side-by-side), sky130A's symmetry test
refused the outputs' coupling to `vss` (3.774 against 3.907 fF); on gf180mcuD,
#59 measured the top plates 40.8 µm apart under the pre-#83 doubled bound, which
#83 updated to 21.2 µm (DE.4's 20 µm plus both 0.6 µm bottom-plate enclosures),
still past the 20 µm proximity. What is marked *reported* is that project's own
run, not repeated here.

## What

A schematic that pairs two capacitors, `symmetric("C1", "C2")`, becomes
drawable, in two steps:

- **Step 1: a symmetry statement pictures two capacitor rows.** Two rows of a
  capacitor, or of capacitor units, that a `mirror_y` or a `half_turn` of their
  frame makes each other's images picture their capacitors as a pair, which the
  rows' pairs check accepts and the placement holds to be mirror images as
  drawn. With it, Stick's `exclude_fill` takes passive rows, without which two
  rows of a capacitor can't stand within the matching's proximity on gf180mcuD.
- **Step 2: a row of capacitor units takes an axis.**
  `capacitor_units("caps", "C1 | C2", legs = "down")` pictures a pair about the
  row's own axis, as a row of resistors does, and a script gets a statement that
  says that one row is another's image, so that step 1's rule reaches rows of
  units.

```python
frame(
    rows = [
        c1 := capacitors("C1", contacts = "right"),
        tie := rail("vss"),
        c2 := capacitors("C2", contacts = "right"),
    ],
    symmetry = [mirror_y(nets = schematic())],
)
exclude_fill(c1, c2, why = "the body capacitors, one exclusion over both")
```

## Why

- **The shape is everywhere in analog layout.** A differential circuit with one
  capacitor on each of two mirror-image nets: a differential sampler's sampling
  capacitors, a differential stage's loads, a fully differential amplifier's
  compensation, the storage capacitors of an offset-cancelled pair.
- **The schematic requires the pair and the layout refuses it.** With the
  transistors' pairs declared, leaving the capacitors' pair out, or writing it
  `mirrored`, is refused as no symmetry of the circuit ("C1 makes vbp the mirror
  image of vbp, whose mirror image is already vbn"; reported). And every row
  that draws a capacitor of a pair is refused by the rows' placement, "a row of
  a capacitor has no axis, so it mirrors no pair", with or without a `mirror_y`
  over its frame (reported; [The pairs check](#the-pairs-check) is why). So such
  a circuit has one valid schematic and no layout.
- **Transistors in the same place are accepted.** A block mirrored about a
  horizontal axis draws each half's transistors in rows without an axis, which
  the check leaves alone where no row has one. The capacitors beside them have
  no such way, and no way of their own.
- **What the downstream block did meanwhile shows the cost.** It moved the two
  capacitors into a block of their own that declares no pair. The pair is then
  no pair to the block that draws it, the comparator is one level less symmetric
  than its circuit, and the two came out 21.2 µm apart, past the 20 µm that the
  lowest matching level asks, so the block dropped the proximity requirement
  (reported; [Fill exclusions between rows](#fill-exclusions-between-rows) is
  why).

## Scope

In scope: the rows' pairs check and placement, the declarations that reach them,
Stick's `exclude_fill`, a row of capacitor units' pattern, a script's statement
for row images, and the docs and decisions that state them.

Out of scope, each with its reason under [Not chosen](#not-chosen) or
[Left for later](#left-for-later):

- `capacitors("C1 | C2")`, a row of a capacitor with an axis.
- `capacitor_units` as a word of Stick's.
- Rows of a diode and of resistors under a top-to-bottom statement.
- One axis across frames side by side.
- Holding rows of transistors without an axis to a statement's images.

## Where the code stands

*Historical: as written on 2026-12-02 before implementation; see the Status
above and the linked decisions for what exists on `main`.*

### The pairs check

`check_pairs_among` (ledare/layout/rows/inputs.rs) compares what the rows mirror
with the schematic's symmetric and mirrored pairs
([rows.md](../../internal/decisions/rows.md#rows), "A row's axis mirrors the
schematic's pairs."):

- **`pictured`**, each device that a row shows as one of a pair, is filled from
  rows of transistors with an axis (`mirroring::images`), rows of resistors
  (`resistor_images`) and rows of cells (`instance_images`). A row of a
  capacitor, of capacitor units and of a diode adds nothing.
- **`drawn`**, each device that the check holds to the schematic's pairs, takes
  a passive row's devices always, and a row of transistors' only where
  `pictured` isn't empty. That is how "rows of transistors without an axis
  aren't checked where no row has one" is written, and the rows are every
  frame's together.
- Each drawn device that the schematic pairs and no row pictures is refused. A
  capacitor's row has the message above.

A row of a capacitor can't be given an axis: `capacitor_words` refuses a `|` and
`one_capacitor` a second name (rows/declarations.rs). A row of units refuses a
`|` too (`unit_places`).

The check runs in the rows' placement (`checked_pairs` in rows/placing.rs, and a
script's host's `pairs_refusal` in procedural/rows.rs) with the declarations and
the circuit alone. Neither `DeclaredFrame` nor `PlaceRequest` carries anything
of a symmetry statement, which is why a `mirror_y` changes nothing of the
refusal.

### What a statement knows before the rows are placed

The stick front end judges each symmetry statement on the text
([routing.md](../../internal/decisions/routing.md#stick-diagrams), "`resolve`
judges a diagram's symmetry, its orders and its shields on the text alone,
..."). Under `mirror_y` and `half_turn` the bands between the statement's
`first` and `last` pair off in reverse order
([stick_format.md](../../stick_format.md#symmetry)), which `line_images`
(stick/frontend/symmetry.rs) computes and `Judged.lines` holds
(stick/frontend/variant.rs), before `stick_declarations` writes the rows'
declarations. So which rows a statement makes each other's images is known, from
the text alone, where the declarations are written.

The front end also makes a point of each row's own contacts by net, a
capacitor's row's among them, and maps one row's set to the image row's set of
the partner net; the expansion then pairs the joins that land on them where the
rows place them, at one x under `mirror_y`
([routing.md](../../internal/decisions/routing.md#stick-diagrams), "A contact's
image under a symmetry statement is the partner net's contact at its mirror
place as the rows place them, ..."). A row's own contacts pair with nothing; the
joins on them do. So a statement over two capacitor rows should hold their wires
as images today, were the rows placed. This is from reading, and
[Acceptance](#acceptance) has a fixture show it.

### How the capacitors are drawn

- **A row of a capacitor** (`capacitor_row` in rows/native.rs, by
  `passives::capacitor`) draws its multipliers' top plates on one bottom plate,
  whose cuts stand on the `contacts` side, the row centred on the axis by its
  top plates. `contacts = "left"` is the exact mirror image across x of
  `"right"`. Top to bottom the drawing is its own mirror image in every
  conductor and cut; only gf180mcuD's `mim_l_mk`, a strip 100 nm deep along the
  plate's edge at y = 0, a marker with no net, isn't
  ([routing.md](../../internal/decisions/routing.md#native-rows-and-frames), "A
  row of a capacitor is drawn as `passives.capacitor` draws one, ...": "A half
  turn isn't the same geometry as the other side's drawing, its mirror image, as
  gf180mcuD's `MIM_L_MK` marker then stands at the top"). So two rows that state
  the same `contacts` side are one drawing at two heights, images top to bottom
  but for the marker, and the exact image is the other side with a half turn.
- **A row of capacitor units** (rows/units.rs) draws each unit on a bottom plate
  of its own, grown alike on every side, with a leg centred under it on the
  row's `legs` side, every place at one pitch and the row centred on the axis by
  its places. A unit is its own mirror image across x but for the marker of one
  turned a quarter. The leg's middle is snapped down to the grid
  (`tech.snap_down`), so a unit whose plate's middle is off the grid has its leg
  shifted the same way at every place.
- **A row of resistors with an axis** isn't drawn by mirroring: its strips are
  drawn left to right, the row is centred on their middle, and `check_mirrored`
  (rows/native.rs) then refuses a row whose strips, heads, contacts and
  terminals aren't their own mirror image about x = 0. Which nets stand at
  mirrored places is checked apart from it, with the circuit's symmetry
  (`turned` in rows/inputs.rs).
- **A row of a diode and a row of resistors** draw their tap's rail on one side,
  so two identical rows aren't each other's images top to bottom.

### A capacitor's ends in the circuit's symmetry

A PDK capacitor's `a` and `b` are ends that a mirror image may take either way
round, as a resistor's are (`ends: Some(("a", "b"))` in
ledare/circuit/devices.rs;
[schematics.md](../../internal/decisions/schematics.md#symmetry-and-matching)).
A MIM capacitor drawn isn't: `a` is its top plate and `b` its bottom plate. A
resistor's row answers this with `flipped`. A capacitor has no drawing that
swaps its plates, so a pair that the circuit's symmetry takes plate for plate
the other way round can't be drawn as mirror images.

### Fill exclusions between rows

On gf180mcuD a MIM capacitor's bottom plate carries the fill exclusion NDMY, and
DE.4 asks two exclusions to stand 20 µm apart or merge
([layout_library.md](../../internal/decisions/layout_library.md#resistors-capacitors-and-diodes),
"A block states where the foundry's fill is kept out, ..."):

- The stacking keeps the exclusion's space between the exclusions of two passive
  rows, neighbours or not, unless one `exclude_fill` names both and no row of
  cells stands between them (`passive_gap` in rows/stacking.rs, by
  `Declarations.fill_groups`). Two rows of a capacitor without one stand with
  their bottom plates 20 µm apart, and their top plates, each 0.6 µm inside its
  bottom plate, 21.2 µm apart, which is the reported figure. (The 0.6 µm is
  arithmetic, `plate_reach_nm`'s 1.06 µm less the 0.46 µm leg that rows.md
  records, not read in the descriptor.)
- The stacking keeps a passive row's rules from the rows beyond its neighbour
  too (`beyond_passives` in rows/stacking.rs). Two capacitor rows with a rail
  between them and no `exclude_fill` stand their exclusions the exclusion's
  space apart, as neighbours do. Before, it spaced neighbours only, they stood
  the rail's height apart, and `finish` refused the layout.
- With one `exclude_fill` the stated area is the members' bounding box, one box
  a statement, which covers both rows and what stands between them, with NDMY
  and PMNDMY. The decision cites GF180MCU's 10.8, "minimal use of NDMY layer in
  active transistor areas", against stating one over transistors.
- A script's `exclude_fill` takes passive rows and rows of cells
  (procedural/rows.rs writes their devices and instances into one `FillGroup`).
  Before step 1a, Stick's took rows of cells alone,
  `exclude_fill(*rows: Ref<Cells>, why: Text)`, its expansion writing a group's
  instances and no devices (`fill_groups` in stick/expansion/declarations.rs);
  step 1a made it take passive rows too, as the status at the top says.

So, before step 1a, a stick diagram couldn't draw two rows of a capacitor within
20 µm of each other on gf180mcuD, whatever else it stated.

### What the symmetry test reads

The parasitic symmetry test (ledare/signoff/symmetry) compares the extracted
netlist's capacitances and resistances through the schematic's net map alone. It
reads no axis, no row and no statement. So a declared pair's nets are compared
however the layout draws them, and what the rows' check adds is that the layout
is drawn to pass, and refused early where it isn't.

The fill is mirrored about x = 0 where the schematic declares pairs, and across
the cell's middle row too only where a `mirror_y` without `within` stands in a
layout of one frame (`Cell.top_to_bottom`).

## The design

*Historical: the proposal as written on 2026-12-02; see the Status above and the
linked decisions for what landed.*

### A statement pictures two rows

The declarations say which rows a statement makes each other's images, which
`stick_declarations` writes from `Judged.lines`:

```proto
message DeclaredFrame {
  ...
  // The pairs of its rows that a symmetry statement of the frame turns top
  // to bottom onto each other (Stick's `mirror_y` and `half_turn`), each
  // two once, by their places in `rows`.
  repeated RowImage images = 5;
}

message RowImage {
  uint32 a = 1;
  uint32 b = 2;
  // Mirrored across x about the frame's axis as well: a `half_turn`'s.
  bool across = 3;
}
```

- Only bands that are rows of a capacitor or of capacitor units are written; the
  other bands' pairs stay the front end's and the expansion's.
- A `half_turn` writes its pairs only where it turns about the frame's axis. A
  capacitor's row is centred on that axis by its top plates, so one whose
  `about` turns about another point makes no two capacitor rows images.
- A `mirror_x` writes none: every band is its own image under it.
- The pairs follow the statement's band order, so the rows' order states the
  pair: two capacitor rows are images only where they stand at mirrored places
  between the statement's `first` and `last`.

Nothing later in the pipeline changes: the expansion and the lowering read the
statements as today.

### The pairs check

Two rows that the frame pairs picture their capacitors as images:

- **Rows of a capacitor:** the one's capacitor is the other's image.
- **Rows of capacitor units:** the capacitor at each place is the image of the
  one at the same place of the image row, or at the mirrored place where the
  pair is `across`. Every unit of a capacitor has units of one capacitor as its
  images, in every row that draws it, or the rows are refused, naming the two. A
  capacitor whose units' images are its own is its own image.
- **A row that a statement pairs with itself**, the middle band of an odd
  number, shows its capacitor as its own image, which is refused where the
  schematic pairs it, as a device on a row's axis is.

These enter `pictured` as a mirrored row's pairs do, so the check's other halves
apply unchanged: a pictured pair that the schematic doesn't declare is to be
declared, and a device pictured as another's image than the schematic's is
refused.

A paired capacitor that nothing pictures is refused as today, with a message
that names what to write: a `mirror_y` or a `half_turn` of the frame whose band
order pairs its row with the row that draws its pair.

**A capacitor's plates aren't interchangeable.** For each pictured pair, the
image of `a`'s net is the other's `a`'s net, and `b`'s likewise, by the
circuit's symmetry (`symmetry::partial`, as the resistors' `turned` reads it). A
pair that the symmetry takes the other way round is refused, with no turn to
suggest.

### The placement's mirror check

The placement refuses two rows that the frame pairs and that aren't mirror
images as drawn, as `check_mirrored` refuses a row of resistors' halves: the
netted shapes of the one, its conductors and cuts by layer and box, turned top
to bottom about the middle of their box, and across x about the axis where the
pair is `across`, are the other's.

- **Netted shapes, not markers** (decided). Two rows of a capacitor that state
  the same `contacts` side are images under `mirror_y` although gf180mcuD's
  marker stands at y = 0 of both. No flipped drawing is needed.
- **Under `mirror_y`** the image keeps x: the same `contacts` side passes, and
  so does the other side with a half turn, the exact image. The other side
  alone, or a turn alone, is refused.
- **Under a `half_turn`** it is the other way round: the other `contacts` side
  passes, and the same side is refused.
- **Rows of units** have their legs on opposite sides under either statement,
  which the same check sees, with their places, turns and sizes.

The check compares shapes, as the resistors' does, and leaves the nets to the
pairs check.

### The transistor rows keep their allowance

Were the capacitors' pair simply added to `pictured`, every paired transistor in
a row without an axis would be refused, "M1 is in no row with an axis", in every
frame of the layout: the allowance is written as "`pictured` is empty". A block
mirrored about a horizontal axis draws exactly such rows.

So the allowance is keyed to rows with an axis of their own, as its decision
words it: a pair that a statement pictures doesn't switch the transistor rows'
check on.

### Stick's `exclude_fill` takes passive rows

```
exclude_fill(*rows: Ref<Cells | Resistors | Capacitors>, why: Text) -> Statement
```

A passive row's members are its devices, as a script's statement and the
decision have them. The expansion writes them into the statement's `FillGroup`,
which the stacking reads, and into the drawing's fill exclusions, which `finish`
draws and checks. Each row is named once, in one statement, as a row of cells
is. A statement may name rows of cells and passive rows together, as a script's
may.

### Several frames

A pair in a frame of a layout of several frames is accepted, with a limit that
the docs state (decided). A statement speaks of its own frame, so the pair is
its frame's image and no more:

- Nothing but the alignment of the frames' rails puts that frame's axis at the
  height of another frame's
  ([composition.md](composition.md#symmetry-within-and-across-frames), decision
  6: symmetry across frames waits for a block that needs it).
- The fill is mirrored top to bottom in a layout of one frame only.
- The wires between the frames are judged by the parasitic symmetry test alone.

The downstream block's plan fits within it: its transistors' frame mirrors about
a `vss` rail on its axis, its capacitors' frame about a substrate tie between
the two, and the frames are aligned at those rails, so both axes stand at one
height.

### A row of capacitor units with an axis

```python
capacitor_units("caps", "C1 | C2", legs = "down")            # one unit each
capacitor_units("caps", "C1 C1 | C2 C2", legs = "down")      # multiplier 2
capacitor_units("upper", "C1 C2 | C1 C2", legs = "up")       # common centroid
capacitor_units("lower", "C2 C1 | C2 C1", legs = "down")     # and symmetric
capacitor_units("caps", "CD C1 - | - C2 CD", legs = "down")  # dummies, a gap
```

- **Places mirror across the axis**, the first of the left half with the last of
  the right, as a row of resistors' do. Halves of different lengths are refused.
  The row is centred by its places already, so its `|` stands on the frame's
  axis.
- **A capacitor has one image**, by the rule of
  [The pairs check](#the-pairs-check), across every row that draws it. An empty
  place mirrors an empty place.
- **A pair's units are turned a quarter both or neither**, as a mirrored row of
  resistors' are.
- **The row is checked as drawn**, by the mirror check about x = 0. A unit whose
  plate's middle is off the grid has every leg snapped the same way and fails
  it; the row is refused, saying so, as a row of resistors whose axis is off the
  grid is ([Open questions](#open-questions), 2).
- **It pictures its pairs** to the pairs check as a mirrored row of resistors
  does, and a script's host takes it as a row with an axis (as
  procedural/plan.rs takes a row of resistors').

A row without a `|` is as today, so no existing layout changes.

The two forms combine: `"C1 C2"` over `"C2 C1"` with legs up and down, under a
top-to-bottom statement, is symmetric about the horizontal axis and common
centroid; with a `|` in each it is symmetric both ways.

### A script's statement for row images

A script has no word that says that one row is another's image.
`frame(name, rows, gaps = ...)` takes only gaps, `image` and `correspondence`
pair things made after the rows are placed, and `top_to_bottom()` is a layout of
one frame's. Since `capacitor_units` is a script's word alone, step 1's rule
reaches rows of units only once a script can write the declarations' `images`.
Its shape is [Open questions](#open-questions), 1.

## Steps

Each is a merge request or two and leaves `bazel test //...` green.

0. **The docs say the limit.** Until step 1b lands,
   [stick_format.md](../../stick_format.md#passive-rows),
   [layout.md](../../layout.md#rows-of-resistors-and-of-a-capacitor) and
   [layout_coverage.md](../../layout_coverage.md)'s "Mirror symmetry about an
   axis" say that a schematic that pairs two capacitors has no layout. Docs
   only.
1. **Step 1.**
   - **1a. Stick's `exclude_fill` takes passive rows.** The front end's type and
     checks, the expansion's groups and fill exclusions, the format's docs.
     Independent of 1b. Gate: a diagram of two rows of a capacitor under one
     `exclude_fill` draws them within the proximity distance on gf180mcuD,
     through DRC; every existing layout's outputs are byte-identical.
   - **1b. Row images, the pairs check and the mirror check.** The declarations'
     field and `stick_declarations`' writing of it; the pairs check's pictured
     pairs, the plates' nets and the transistor rows' allowance keyed to rows
     with an axis; the placement's mirror check; the messages; the decisions and
     docs. Gate: [Acceptance](#acceptance)'s cases for step 1; every existing
     layout's outputs byte-identical, as no existing layout pairs a capacitor.
2. **Step 2: the `|` on a row of capacitor units, and a script's statement for
   row images.** The pattern, the declarations and their Python mirror, the
   mirror check about x = 0, the pairs check's unit images, the host's axis;
   then the script's statement. Gate: [Acceptance](#acceptance)'s cases for step
   2; the capacitor array's layouts byte-identical.

## Acceptance

Step 1, on a fixture of two MOSFETs and two MIM capacitors on their drains,
`symmetric("M1", "M2")` and `symmetric("C1", "C2")`:

- **Two frames, the downstream block's shape, draw:** the capacitors' frame
  (`c1`, `tie`, `c2`) beside a frame of the transistors (`row("M1")`, `rail`,
  `row("M2")`), each under its own `mirror_y`, aligned at the two rails on their
  axes, through DRC, LVS and the symmetry test on both PDKs. (Without the rail
  the capacitors' frame has nothing on its axis to align on, so its axis needn't
  stand at the other's height; see the Status.)
- **One frame draws:** `c1`, `row("M1")`, `rail`, `row("M2")`, `c2` under one
  `mirror_y`, with the capacitors' exclusions at least 20 µm apart on gf180mcuD,
  which the stacking keeps where the rows between them are lower than that.
- **The transistor rows stay accepted** beside the pictured pair, in the same
  frame and in another.
- **An order that doesn't pair the rows is refused:** `row("M1")`, `rail`,
  `row("M2")`, `c1`, `c2` under a `mirror_y` without `within` pairs M1's row
  with `c2`, so nothing makes `c1` the image of `c2`, and the message names the
  statement to write.
- **The fill:** in the capacitors' frame on gf180mcuD, with the rail and no
  `exclude_fill` the stacking stands the two exclusions 20 µm apart; with one
  `exclude_fill` over both rows, with or without the rail, the top plates stand
  within 20 µm, the fill-exclusion rules pass, and a `minimal_match` with its
  proximity requirement passes. Built, and what shows which:
  - **Tested, unpaired capacitors:** step 1a's `capacitor_fill_exclusion_test`
    draws two rows of a capacitor with and without the rail, with and without
    one `exclude_fill`, through DRC and LVS on both PDKs, and holds their
    spacing in each case.
  - **Tested, the pair under its `exclude_fill`:** step 1b's two-frame fixture,
    with the rail, holds the `minimal_match` with its proximity, the symmetry
    test and the two frames' axes at one height, on both PDKs.
  - **Measured once, the pair without its `exclude_fill`:** drawn from a
    temporary copy of that fixture and not kept as a test; the figures are in
    the Status.
  - **Not a fixture:** two frames without the rail, which have nothing to align
    the capacitors' frame's axis on.
- **The mirror check:** under `mirror_y` the placement refuses the other
  `contacts` side and a turn alone, and accepts the other side with a half turn;
  under a `half_turn` about the frame's axis it accepts the other side and
  refuses the same.
- **The plates:** a pair whose symmetry takes one's top plate for the other's
  bottom plate is refused.
- **The wires:** the expansion's correspondence pairs the joins on the two
  capacitors' contacts, and the two gaps to the rail come out equal.
- **`capacitor_schematics_pairs_are_mirrored`** (draw_passive_rows_test.rs),
  which requires today's refusal, keeps it for a pair that nothing pictures.

Step 2:

- `"C1 | C2"` and `"C1 C1 | C2 C2"` draw through DRC and LVS on both PDKs, and
  the pairs check takes the pair as pictured.
- `"C1 C2 | C1 C2"` over `"C2 C1 | C2 C1"` draws, and its matching test finds a
  common centroid.
- Refused, each with its reason: halves of different lengths; a capacitor whose
  units mirror onto two capacitors; a pair turned a quarter on one side; a unit
  whose leg can't stand on the axis's grid.
- A script states two rows of units as images, and step 1's cases hold of them
  with legs on opposite sides.

## What it changes of the decisions

Each entry is rewritten by the step that changes it, not by this proposal.

| Entry | Change | Step |
| -- | -- | -- |
| [rows.md](../../internal/decisions/rows.md#rows), "A row's axis mirrors the schematic's pairs." | A paired capacitor in a row without an axis is accepted where a top-to-bottom statement of its frame makes its row the image of its pair's row, and the two are mirror images as drawn; "as a row of a capacitor always is" goes. The allowance for rows of transistors is said of rows with an axis of their own. Its rejected alternative stands: the condition is a statement over both rows, not another row's axis | 1b |
| The same entry | A row of capacitor units with an axis pictures its pairs | 2 |
| [rows.md](../../internal/decisions/rows.md#rows), "A row of capacitor units draws one unit of a capacitor of the schematic at each place of its pattern, ..." | Its pattern takes an axis, the places mirrored across it; "several names in a row of a capacitor's pattern" stays rejected | 2 |
| [routing.md](../../internal/decisions/routing.md#native-rows-and-frames), "A row of a capacitor is drawn as `passives.capacitor` draws one, ..." | Stands, "several capacitors in a row" rejected as before. Adds that two rows of the same side are images top to bottom in their netted shapes | 1b |
| [routing.md](../../internal/decisions/routing.md#stick-diagrams), "Everything in a stick diagram is written out, ...; a symmetry is a statement, ..." | Adds that a top-to-bottom statement's pairs of capacitor rows reach the rows' placement, which holds them | 1b |
| [layout_library.md](../../internal/decisions/layout_library.md#resistors-capacitors-and-diodes), "A block states where the foundry's fill is kept out, ..." | Stands; a diagram's statement names passive rows as a script's does | 1a |
| [routing.md](../../internal/decisions/routing.md#procedural-layouts), "A row of capacitor units is a script's word, `capacitor_units`, which no diagram writes yet; ..." | Stands; records the mirrored-row (`\|`) and `images` fixtures | 2 |
| [routing.md](../../internal/decisions/routing.md#procedural-layouts), "A procedural layout states that two capacitor rows are each other's images with `images` on `frame` or single-frame `place_rows`, ..." | New entry: `images` keyword syntax, validation, subcell guard, and per-pair midline scope (leaving row placement, `alike`, wire symmetry and `top_to_bottom()` to the script) | 2 |

## Risks

- **What reading can't show.** That the expansion pairs the joins on a capacitor
  row's contacts, and that one stated box merges two exclusions across a rail,
  are read from docs and decisions (step 1a's fixture has since drawn the
  second, and the stacking now keeps two exclusions across a rail apart without
  one). The fixtures decide them, and a miss changes a step's size, not the
  design.
- **Fill in a layout of several frames.** The fill isn't mirrored top to bottom
  there, and sky130A states no fill exclusion over a MIM capacitor, so the two
  capacitors' fill may differ and the symmetry test may find it. Step 1b's
  two-frame fixture decided it: under one `exclude_fill` over the pair the
  symmetry test passes on both PDKs, which is tested; without the statement,
  measured once, sky130A's test refuses the two outputs' coupling to vss, 3.774
  against 3.907 fF, and on gf180mcuD the fill makes no difference to the
  extraction but the top plates stand 21.2 µm apart, past the match's proximity.
  So a pair in a frame among several states its `exclude_fill`, as the docs say.
- **Step 2 lands without a block that asks for it.** Its fixtures show that it
  draws and checks, not that it routes well.
- **A statement written for the capacitors holds the frame's other points too**,
  or lists them. A diagram that had no statement gains listed points.

## Open questions

1. **A script's statement for row images (settled 2026-12-03, as built in
   #72).** Implemented as `images = [...]` on
   `frame(name, rows, gaps = ..., images = ...)` and single-frame
   `place_rows(rows, gaps = ..., align = ..., images = ...)`, with 2-tuples
   `("upper", "lower")` for `"mirror_y"` and 3-tuples `("upper", "lower", kind)`
   for `"mirror_y"` or `"half_turn"`, writing `DeclaredFrame.images` directly
   and saying nothing about wires; recorded in
   [routing.md](../../internal/decisions/routing.md#procedural-layouts) ("A
   procedural layout states that two capacitor rows are each other's images with
   `images` on `frame` or single-frame `place_rows`, ...").
2. **A unit's leg off the axis's grid (settled 2026-12-03, as built in #71).**
   Implemented as refusing the row naming the unit width and grid rather than
   snapping the right half's legs the other way; recorded in
   [rows.md](../../internal/decisions/rows.md#rows) ("A row of capacitor units
   draws one unit of a capacitor of the schematic at each place of its pattern,
   ...").
3. **A statement whose `nets` don't map the capacitors' nets (no rule of its own
   on `main`, matching the leaning).** `Expansion::images`
   (`ledare/layout/stick/expansion/declarations.rs`) writes
   `DeclaredFrame.images` from `Judged.lines` whatever `statement.nets` says,
   and the two rows still have to pass the placement's mirror check, the
   schematic's pairs check, and the plates' check. For the wiring, nets not
   named in `nets` are their own partners. The front end lists the ordinary
   points that it compares and that no statement gives an image, refuses a free
   end without an image, and refuses a statement that compares points and pairs
   none (`ledare/layout/stick/frontend/symmetry.rs`). Where the expansion pairs
   no drawn node of a statement, it refuses the statement unless something else
   of it shows: no pair in the text, a point that is its own image, a request
   for the fill to be mirrored across the middle row, or a cell's pin that it
   lists as unmatched (`ledare/layout/stick/expansion/symmetry.rs`); that list
   of unmatched pins is for rows of cells alone. No separate decision entry
   records a rule for it.

## Not chosen

- **`capacitors("C1 | C2")`.** It reopens two recorded rejections (several
  capacitors in a row; several names in a row of a capacitor's pattern). A
  capacitor's drawing isn't its own image across x, as its cuts stand on one
  side, so the right half would be drawn mirrored, which no row is today. About
  fifteen places take a row of a capacitor for one capacitor, `finish`'s count
  of its plates among them. Units have none of it.
- **Accepting two alike rows without a statement.** They would be images about
  their own midline, which nothing ties to the frame's other pairs' axis.
- **Adding the pair to `pictured` and no more.** It refuses the transistor rows
  beside it ([above](#the-transistor-rows-keep-their-allowance)).
- **The same statement picturing rows of transistors.** It would close the
  allowance that rows.md records as having cost 18 parasitics, and it changes
  what every existing block under `mirror_y` is held to. Not this proposal.
- **The exact image, marker and all.** It would have a pair write the other
  `contacts` side and a half turn for no difference in any conductor.
- **Rows of capacitor units for the downstream block's pair.** Argued first from
  the 1.2 µm between units, which is the pitch within a row; between rows the
  same fill rule holds for either kind.

## Left for later

- **`capacitor_units` as a word of Stick's**, when a diagram's block asks for an
  array or a pair about a vertical axis (recorded in
  [routing.md](../../internal/decisions/routing.md#procedural-layouts), "A row
  of capacitor units is a script's word, `capacitor_units`, which no diagram
  writes yet; ..."). Done: [frame_fill.md](frame_fill.md)'s step 3 made it a
  word of Stick's for `fd_ota`'s layout drawn left to right.
- **Rows of a diode and of resistors under a top-to-bottom statement.** They
  draw their tap's rail on one side, so they need a drawing with the tap on the
  other side or the tap left out of the comparison; left out of scope here (the
  downstream project has no resistor or diode).
- **One axis across frames**, as
  [composition.md](composition.md#symmetry-within-and-across-frames) (decision
  6\) and [routing.md](../../internal/decisions/routing.md#stick-diagrams)
  ("Everything in a stick diagram is written out, ...") leave for a block that
  needs it.
- **A pair among transistor rows with the matching's proximity.** GF180MCU's
  10.8 asks for minimal use of NDMY in active transistor areas, and DE.4 keeps
  separate exclusions 20 µm apart
  ([layout_library.md](../../internal/decisions/layout_library.md#resistors-capacitors-and-diodes),
  "A block states where the foundry's fill is kept out, ..."), so one
  `exclude_fill` over both capacitors shouldn't cover the active rows between,
  and such a pair stands in a frame of its own or at least 20 µm apart. The
  downstream project's first stage has three optional pairs of this kind, all
  off today.
- **A pair of capacitor rows pictured by a statement inside a subcell.** A
  subcell of one frame carries one axis across at its x = 0 only where a row
  with a `|` or a callee with an axis gives it one, and its parent's pairs check
  credits that axis with every pair that the part owns; both Stick's front end
  (`subcell_capacitor_pairs`) and a script's `images` (`images_in`) therefore
  refuse pairing two different capacitor rows inside a subcell (while allowing a
  row paired with itself) until a cut carries each pair's axis (recorded in
  [rows.md](../../internal/decisions/rows.md#rows), "A row's axis mirrors the
  schematic's pairs.", and
  [routing.md](../../internal/decisions/routing.md#procedural-layouts), "A
  procedural layout states that two capacitor rows are each other's images with
  `images` on `frame` or single-frame `place_rows`, ...").
- **The 5 nm implant-seam asymmetry in a stack mirrored top to bottom.** Where
  two rows' implant edges are grid-aligned and an odd number of grid steps
  apart, `boundary` in `ledare/layout/rows/stacking.rs` snaps each seam 2.5 nm
  low, leaving mirrored seams 5 nm off each other's reflection. Fixed since: the
  n+ implant takes the half step
  ([rows.md](../../internal/decisions/rows.md#rows), "Where two neighbouring
  rows' implants meet half a grid step off the grid, the n+ implant takes the
  half step.").
- **Rows of cells, and a new well, folding a bound beyond a neighbour into one
  gap.** `faced` (rows of cells in a stack of three rows or more, where
  `least_apart` keeps every gap as placed) and the stacking's new-well rule
  (which can stay in the zero-gap least) still fold their bound into one gap, so
  a widened gap tied to another would pay it twice; recorded in
  [routing.md](../../internal/decisions/routing.md#the-lowering) ("Where a row
  of cells keeps the rules from a row beyond its neighbour, each gap's least is
  the gap as placed.") and
  [framework_feedback.md](../framework_feedback.md#functionality-gaps).

## The user's decisions

Of 2026-12-02:

1. **Both forms.** "I'm kind of inclined to just do both while we're at it." The
   pair about a vertical axis is a row of units', not `capacitors("A | B")`.
2. **The mirror check compares netted shapes**, so two rows of the same side are
   images whatever the marker.
3. **Stick's `exclude_fill` for passive rows is part of step 1.**
4. **A pair in a frame of a layout of several frames is accepted**, with the
   limit stated in the docs.

Of 2026-12-03:

5. **Open question 1 settled as built (#72).** A script states row images with
   the keyword `images` on `frame` and on a `place_rows` of one frame (chosen by
   the implementer following the proposal's leaning; confirmed by the user).
6. **Open question 2 settled as built (#71).** A row of capacitor units whose
   units can't mirror on the grid is refused, not snapped (likewise).
7. **Where a passive bound's slack goes (#83).** A bound's slack under the
   lowering goes beside the passive rows whose bound it is, not between the rows
   in between.
8. **`top_to_bottom` narrowed and reported (#82).** `top_to_bottom` keeps its
   names, its claim is narrowed to a request for mirrored fill with no geometric
   check, and a sign-off line shows the fill's squares with and without it.
9. **Implant seam 5 nm asymmetry.** Recorded in
   [framework_feedback.md](../framework_feedback.md#functionality-gaps), not
   fixed.
