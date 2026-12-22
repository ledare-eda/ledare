<!--
SPDX-FileCopyrightText: Lumiary AB
SPDX-License-Identifier: Apache-2.0
-->

# Proposal: MOSFETs in parallel, told apart by the cell's record of its fingers

Status: implemented (proposed 2026-12-22, from a downstream comparator's
report). Reviewed three times by Astra xhigh, at `f454504d5` (ten findings),
`3c491ae02` (two) and `762184a76` (one, on which callers of recognition lack the
PDK), all taken in. Merged in #596. Built across these pull requests:

- **#599 (step 1):** the words.
- **#601 (step 2):** the shared code.
- **#606 (step 3):** the record in the cells, with the size invariant's test.
- **#613 (step 4):** recognition by the record, the lowering's copy of it, and
  the fixtures (`ledare/tests/parallel_mosfets_test`).
- **Step 5's pull request:** the symmetry test, and tests that hold the drawing
  step's readers to the record. No existing block's symmetry report changed.

Where step 5's build differs from the text below:

- **The drawn mirror bank** of the acceptance is a fixture of its own, `mirror`,
  M1 and M2 of two and four fingers in one row and M3 of six in the next. `bank`
  draws M3 between the other two in one row, so its drains aren't wired alike.
  The cases of worse wiring, a MOSFET outside the group, one element, dummies,
  imbalance and missing evidence are tests over cells and netlists that they
  build (`ledare/signoff/symmetry/parallel_mosfets_tests.rs`).
- **In parallel, outside the group,** means on the gate, the source and the
  drain of a member. A MOSFET on an element's two nets with another gate, as a
  latch's beside its precharge device, stays a load, or existing groups would go
  unchecked.
- **A dummy** in parallel with a device that the schematic has alone on its nets
  is known by the cells alone. Without them its card is the device's, as before.
- **A missing owner in the pairs' resistances** fails the check on every net
  whose resistances an intent asks for, also where every comparison on it would
  turn out to be its own mirror image.
- **Parallel passives keep their joined names in the pairs' resistances,** as
  their reports would change.
- **The coupling-placement diagnostic,** which the text doesn't name, names
  terminals by their owners too, and leaves out a card without one.

## What

Two MOSFETs of one polarity on the same gate, source and drain work through
layout, sign-off and post-layout simulation, whatever their sizes and cells:

1. **A cell records each finger that its rows draw, with its device,** as it
   records each resistor's strip and each capacitor's top plate.
2. **Finger recognition takes a finger's device from the record** and holds the
   record to the drawing. Without a record it reads the nets, as today.
3. **The symmetry test knows whose each extracted transistor is.** It gives each
   its own device's current, compares a matched group that has a MOSFET in
   parallel with another, and compares the wiring of parallel halves with each
   other.

Every finger is recorded, not only those of parallel devices. The user decided
this on 2026-12-22, accepting that the cells of every layout with transistors
change, with new golden hashes and reruns of what reads them.

## Why

An agent wrote a precharge transistor as two halves, `MPEYP` and `MPEYN`, so
that each could stand on its side of a mirrored frame. The schematic built, the
layout drew and LVS passed. The post-layout plan then failed:

```text
a gradient can't place the fingers of preamp_7040ab2bf902_extracted: ...
  channel at (47.97, 15.01)-(48.25, 17.01) um (gate eb, between early and vdd)
  is MPEYN or MPEYP, which are on the same nets: the fingers of parallel devices
  can't be told apart (LVS merges those of one cell and length)
```

- **It comes late.** LVS merges parallel devices, and the drawing step leaves
  out a channel that it can't assign. The first reader that refuses runs after
  the expensive work.
- **It names the wrong cause.** The spec measures under no gradient. The places
  of the fingers are found for every extracted block, and Monte Carlo units and
  terminal readings use them too.
- **There isn't always another way to write it.** Two alike can be one device
  with more fingers. Two of different widths, lengths or cells can't, nor can
  two that an intent names apart.
- **The next refusal is close behind.** With the fingers told apart, a matched
  group with a parallel member still fails the symmetry test, which compares no
  such group. The block must list it in its exceptions file, though nothing is
  wrong with the block.

## Where the code stands

- **Recognition.** `fingers.rs` finds a channel's device by its gate net, its
  two diffusion nets and the implant over it, and of dummies by size. The rule
  is written twice, in `finger` and in `CellLookup::recognise`.
- **The drawing step** reads fingers in many places, and each treats a parallel
  device in its own way:
  - The latch-up marks and the areas that routing keeps off leave it out without
    a word (`latchup.rs`, `finishing_relaxed.rs`).
  - An explicit `same_metal` over it is refused, as its gates are missing
    (`keep_off.rs`), and so is a placed block whose matched group holds it
    (`rows/matched.rs`, which calls `finger` itself).
  - The provenance of the rows' shapes works around it by counting along each
    row's pattern (`finishing_records.rs`).
- **Passives.** The rows give each unit its device (`passives::Unit`), the
  placement carries it (`Placed.passives`) and the cell holds it
  (`Geometry.passives`). `placed_passives.rs` moves the units into the top
  cell's frame and finds the one that holds a point. `passive_units.rs`'s
  `Record` holds the record to the drawing.
- **The symmetry test.** `allocation.rs`'s `owners` gives each card of passives
  in parallel its device by its point. MOSFETs' cards in parallel stay pooled:
  - Each takes an equal share of the pool's current. That is wrong where the
    devices differ: `mosfets_and_diodes_keep_prior_allocation` pins 2 mA each
    for devices of 1 mA and 3 mA. The error reaches the drops of any group on
    the net, one without a parallel member too.
  - The pairs' comparison of resistances (`compare.rs`) joins their names, so
    the paths from each half to a device on the axis fall into one group, its
    own image, which is skipped. An imbalance between the halves goes unseen,
    even where `parasitic_symmetry` asks for it.
- **The extraction** gives every transistor a point of its channel
  (`Extraction.points`), and no typed size. It pairs cards with points by their
  model and Magic's four nodes. Cards that share all of those are paired in
  order, which is harmless for two alike and may swap two unlike.

[Parallel passives](parallel_passives.md#left-for-later) left MOSFETs for later,
as a finger's device feeds the electromigration check, the tap checks and Monte
Carlo's places. That was written before a cell recorded its units. Those readers
take the name that recognition gives, count fingers by it and split a device's
current over its own fingers, so a right name is all that they need.

## Design

### The record

`Geometry` gains `fingers`, repeated, each a device's name and its channel's
rectangle, the message that `passives` uses. `mos_row` draws each channel within
its group, which knows its device, so it records the two together. Everything
that moves the rows' shapes moves the record: a row's shift, a mirrored row's
halves, a turnover, a second placement and a flatten. A placed block keeps its
own.

It travels by two paths:

- **To the cell,** by `Placed.finger_units` (`Placed.fingers` is a count
  already), which `finish` writes. Rust's flatten and Python's (`subcells.py`)
  move a subcell's record into its placer's frame, and Python's `Cell` keeps it
  through a read and a write.
- **To the lowering,** by `Rows` (`placed.proto`), beside `placed_channels`. The
  lowering gets its rows in a message of their own, again for the second
  placement, and sees a subcell's shapes before they are flattened. Both
  requests carry the layout's own fingers where the rows stand, and its
  subcells' where they are placed.

`fingers` is a field of its own, not more entries of `passives`: readers ask
whether a cell records any strip or plate at all, which a transistor's entry
would answer wrongly.

**A dummy's finger is recorded with the empty name,** as `SizedCut` names a
dummy's cut. Dummies get their names at `finish` and are renamed by a flatten,
so a name in the record would have to follow both. The empty name says that the
finger is one of the cell's dummies, and recognition finds which by nets, size,
implant and class. It also settles a device and a dummy of one polarity on the
same nets, which are refused today.

### A drawn channel is its device's size

**A row draws each channel exactly as wide as its device's finger and as long as
its gate, in whole nanometres.** The code does this already. `planning.rs`
copies both from the schematic, `mos_row` draws them as they are, and no move
changes a rectangle's sides but to turn it. The proposal makes it a stated
invariant:

- A test of the rows holds it for plain, stepped, flared, butted and mirrored
  rows, and through turnover, second placement, turned subcells and flattening.
- Recognition holds every layout to it from then on. A channel off its size is a
  fault of Ledare's, not of the block's author, and the error says so.

### Recognition

For each channel of a cell that records any finger:

- The record must have an entry at exactly the channel's rectangle, taken once.
- The named device must be a MOSFET of the cell's module, with the channel's
  gate net and its two diffusion nets, either way round.
- The channel must be of the device's finger width and length, under an implant
  of its polarity and under the markers of its class.
- Every entry must be taken, and every device must have its fingers times its
  multiplier, as today.

**The class is read from the markers over the channel,** by the PDK's
`mos_classes`, as `mos_markers.rs` reads it. A frame on GF180MCU may hold core
and thick-oxide rows whose dummies are of one size on `vss`: two dummies that
nothing else tells apart. Recognition so takes the PDK's `mos_classes` from
every caller, and both of its readers of shapes, Rust's (`tree_fingers.rs`) and
Python's (`core_extension.rs`), keep the marker layers that they drop today.

The classes are a required argument, in Rust and in Python, so that a caller
without them doesn't build or type check, rather than reading classes as one.
Sign-off, the block under test and the tests that draw their layouts, the size
variants' golden tests among them, have the PDK already and pass it on. Those
that only read a drawn layout's cells and circuit take the descriptor from here
on:

- **A block's and a variant's own golden test,** from the layout's
  LedareLayoutInfo. It depends on no PDK today, and that decision changes with
  it (layout_library.md, "A golden test reads what it pins from the block's
  target, ..."). An edit of a descriptor then reruns it, about a second each,
  beside the layouts that it draws again already.
- **Blocks' own layout tests** that recognise fingers, as `ota_layout_test` and
  `mirror_bank_layout_test`.

Each failure is an error that names the channel, the entry and what differs. No
finger falls back to its nets in a cell that records some, as for passives: the
record says what the drawing code meant and the shapes say what it drew, and the
checks need the two to agree.

A cell that records none, as one that Python builds by hand in a test, is read
by its nets and refuses parallel devices as today. An author's layout can't
reach this, as its transistors all come from rows. A cell of external GDS is
left out, as today.

**Two alike that the record swaps can't be seen.** The circuit is the same, but
a named terminal's reading, a break, a Monte Carlo unit and a matching
measurement would each be of the wrong half. So tests hold the record itself, at
coordinates known without it ([Acceptance](#acceptance)).

The copies of the rule become one. The drawing step's readers and
`rows/matched.rs` take the record, which closes the omissions, lifts the two
refusals and replaces the provenance's workaround.

### The extraction's points

Cards on the same nodes are paired with points by width and length as well as by
model, so that two unlike devices aren't swapped. Magic's `device` line in the
`.res.ext` file has no `w=` or `l=` of a MOSFET of either PDK, as its line in
the `.ext` file has. It gives twice the length after the gate's name and the
width after the source's and the drain's, which the pairing reads.

### Shared code

The passive code is made general rather than copied:

| Code | Change |
| -- | -- |
| `placed_passives.rs`: `holding` | The lookup of a point among rectangles made a part of its own, which passives' units and recognised fingers both use |
| `passive_units.rs`: `Record` | Moved out, over the kinds that its caller gives; the fingers' is a record of its own |
| `allocation.rs`: `owners` | Takes a member's count of units and the words for a unit |
| `groups.rs`: `Element`, `partial` | Members grouped by the net that they don't share, a MOSFET's drain |
| `places.rs`: `extracted` | Finds a card's finger by the lookup, not by a scan of every finger |

**MOSFETs' lookup is over recognised fingers, not raw records.** Recognised
fingers have been held to the drawing, name their dummies, cover cells that
record nothing, and have an order of their own that `places.rs` relies on. Each
rectangle keeps its finger's index.

Recognising the shapes stays apart, as a gate over diffusion has little in
common with a strip or a plate. So do the drops: a MOSFET's are held to its
mismatch at its current, a passive's to its share of a voltage. They share the
network's solver and the mean over a member's cards already.

### The symmetry test

A transistor's card is owned by the device of the finger that holds its point.
What reads the owner:

- **Current.** A card takes its owner's current over the owner's fingers times
  its multiplier. No size is needed.
- **Dummies.** A card in a dummy's finger carries no current and is no member's,
  even where one schematic device alone is on its nets.
- **Drops.** Each member's are of its own cards.
- **Coupling.** Members on the same shared net and drain are one element,
  compared per finger of all of them. A MOSFET outside the group in parallel
  with an element leaves the coupling unchecked, as the capacitance is its too.
  A group of one element has nothing to compare.
- **Resistances.** The pairs' comparison names each terminal by its owner, so
  the wiring to one parallel half is compared with the wiring to the other. The
  fingers of one device stay one group, as today.

**Evidence is asked for by net, not by group.** Every transistor on a net
supplies current to its solve, so a group's drops need the owner of each
parallel MOSFET on its nets, a member or not, a placed block's too, and for a
group of passives as well. Where a point or the cells are missing, the drops
that need them are unchecked, saying why. Evidence that contradicts itself fails
the check, and so does a parallel MOSFET without any card.

The pairs' resistances have no unchecked outcome, and run without any matched
group. Where a comparison that the block asks for needs an owner that the
evidence doesn't give, the check fails and says what is missing. It never falls
back to joined names, which would skip the comparison and pass. The build always
gives the points and the cells, so only a broken extraction or a hand-made
fixture reaches this.

**The report and the sign-off table** take a coupling of elements for MOSFETs as
they do for passives. Today `symmetry_report.proto` and `table/symmetry.rs` keep
such sides to groups of resistors and capacitors, and refuse any other.

**Exceptions.** A group listed alone for a parallel MOSFET becomes stale and
fails the test, as any stale listing does. The listing is then deleted.

Diodes in parallel stay pooled, as nothing records them. Groups of instances
stay not compared.

### Words

- The block under test's prefix becomes
  `can't match the extracted transistors to the drawn fingers of <module>`.
- The guides say that two alike are best written as one device with more fingers
  unless something needs them apart, and show one device whose fingers two rows
  share, as the mirrored halves of the report need.

## Not chosen

- **Refusing parallel devices before the layout is drawn.** It is cheaper to
  build and fails early, but it keeps the limit, and leaves different sizes and
  cells with no way to be written.
- **Refusing them in the schematic.** It would reach blocks that have no layout,
  which simulate them well.
- **Recording only fingers in parallel.** Existing cells would stay as they are,
  at the cost of a second rule for when a record is complete.
- **Telling them apart by size or cell alone.** It leaves two alike refused, the
  case reported.
- **Telling them apart by their order in the row.** Recognition would repeat the
  rows' planning. The provenance does this now, and gives up on a row that it
  can't count.
- **Taking the record without checking it.** The checks would then trust the
  code that they check.
- **Recording each finger's class.** The markers already say it, and a recorded
  class would have to be held to them all the same. It would spare some tests
  the descriptor, at the cost of a second source for one fact.
- **A survey of today's layouts for channels off their size.** It would say
  nothing of the next layout, which the invariant and its check do.

## Steps

Each leaves `bazel test //...` green.

1. **Words.** The prefix and the guides. No drawing changes.
2. **Shared code.** The lookup, the record's check and the owners made general,
   with no change in behaviour: every golden and report stays byte for byte the
   same.
3. **The record.** The rows, the path to the cell, both flattens and the cell,
   with the size invariant's test. The path to the lowering comes with step 4,
   whose readers are the first to read it. Shapes stay the same, and only the
   hashes of what a drawing records move.
4. **Recognition.** The record read and held to the drawing, the class as a
   required argument with the descriptor given to the tests that lack it, the
   extraction's pairing, the copies of the rule made one, and the drawing step's
   and the lowering's readers moved over. A layout that matched a parallel
   member may route differently, as its gates are now kept clear. No layout
   under `blocks/` should. The tap distance's fixtures add hand-drawn dummies to
   a drawn inverter: those that test a cell without a record clear it, and
   recorded ones are added beside them.
5. **The symmetry test.** Ownership and all that reads it, the report and the
   sign-off table.

Steps 4 and 5 merge together, as a stack. Between them sign-off would accept a
block whose symmetry test still pools its transistors.

The decisions in `signoff.md` and `layout_library.md`, `intents.md`,
`layout.md`, `layout_coverage.md` and the docstring of `fingers.py` change with
the step that changes what they state.

## Acceptance

Each passes layout, LVS, sign-off and a post-layout spec with a Monte Carlo
test:

- **The report's case,** on both PDKs: two alike in parallel, each in a row of
  its own in a mirrored frame, declared `symmetric`.
- **Unlike devices,** each in an ordinary row of its own, as mirror images must
  be alike: two widths and two lengths on both PDKs, and core beside thick oxide
  on GF180MCU, the one PDK whose rows draw both.
- **A mirror bank with a parallel member,** `M1` and `M2` on one drain and `M3`
  on another, of unequal finger counts, with no exceptions entry, through to the
  sign-off table.
- **Hierarchy:** parallel devices in a subcell that is mirrored and turned, and
  in a placed block whose matched group keeps the parent's routing off.

And these hold:

- **The right half.** At channel coordinates written in the test, through a
  mirror, a turn and a flatten, the record names the expected device, and so do
  the extracted card and the Monte Carlo unit there. A passing Monte Carlo test
  wouldn't show a swap.
- **A wrong record** fails in each way under [Recognition](#recognition), a
  device of another class among them, with an error that names the channel.
- **Dummies.** A device in parallel with a dummy is recognised, and the dummy's
  card takes none of its current. Core and thick-oxide dummies of one size on
  `vss` are told apart by both the Rust and the Python reader, and in a layout
  golden test.
- **Unlike cards on the same four nodes** get their own points.
- **Routing** keeps off a parallel matched member's gates, also after the rows
  move, and an explicit `same_metal` over one is drawn.
- **Current:** the pinned 2 mA and 2 mA become 1 mA and 3 mA for `M3` and `M4`,
  which aren't in the measured group. Without their points or cells the group's
  drops are unchecked, and without their cards the check fails.
- **Coupling:** a member wired worse on purpose fails, a parallel MOSFET outside
  the group leaves it unchecked, and a group of one element passes.
- **Resistances:** a large imbalance between two parallel halves fails under
  `parasitic_symmetry`, without a matched group. So does the check where a point
  or the cells are missing, naming what is.
- **Order and mixture:** the same places are found with the record's entries
  reversed, and with a recorded cell beside one that records nothing.
- **Speed:** recognising a large array takes no longer than today, within the
  noise of the measurement.

## Risks

- **Blocks that pass today may fail step 5.** The comparison of parallel halves'
  resistances and the right split of a current are stricter than what they
  replace. No block here has MOSFETs in parallel in one module, but instances of
  a block may be in parallel, and downstream blocks aren't known.
- **More data in each cell.** A large array adds an entry a finger. Its channel,
  gate and diffusion are in the cell already, so it adds a fraction, not a
  multiple.
- **Cells drawn before the record.** Bazel draws them again. A cell kept outside
  the build is read by its nets.
