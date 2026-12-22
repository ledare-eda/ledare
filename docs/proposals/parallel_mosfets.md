<!--
SPDX-FileCopyrightText: Lumiary AB
SPDX-License-Identifier: Apache-2.0
-->

# Proposal: MOSFETs in parallel, told apart by the cell's record of its fingers

Status: proposed 2026-12-22, from a downstream comparator's report. Not
reviewed. Nothing here is built.

## What

Two MOSFETs of one polarity on the same gate, source and drain work through
layout, sign-off and post-layout simulation, whatever their sizes and cells:

1. **A cell records each finger that its rows draw, with its device,** as it
   records each resistor's strip and each capacitor's top plate.
2. **Finger recognition takes a finger's device from the record** and holds the
   record to the drawing. Without a record it reads the nets, as today.
3. **The symmetry test compares a matched group that has a MOSFET in parallel
   with another,** and gives each extracted transistor its own device's current.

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

- **It comes late.** The drawing step reads fingers with `channels_at`, which
  leaves out a channel that it can't assign. LVS merges parallel devices. The
  first reader that refuses runs after the expensive work.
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
- **Quiet omissions.** `channels_at` feeds the latch-up marks, the dummy
  switches, the statements over matched gates, the areas that routing keeps off
  and the gates of placed blocks. Each reads a parallel device as one with no
  fingers. A matched member in parallel so loses its keep-off areas without a
  word.
- **A workaround in the drawing step.** `record_native_shapes_provenance`
  (`ledare/layout/draw/finishing_records.rs`) fills in the channels that
  `channels_at` leaves out by counting along each row's pattern.
- **Passives.** The rows give each unit its device (`passives::Unit`), the
  placement carries it (`Placed.passives`) and the cell holds it
  (`Geometry.passives`). `placed_passives.rs` moves the units into the top
  cell's frame and finds the one that holds a point. `passive_units.rs`'s
  `Record` holds the record to the drawing.
- **The symmetry test.** `allocation.rs`'s `owners` gives each card of passives
  in parallel its device by its point. MOSFETs' cards in parallel stay pooled,
  and each takes an equal share of the pool's current. That is wrong where the
  devices differ: `mosfets_and_diodes_keep_prior_allocation` pins 2 mA each for
  devices of 1 mA and 3 mA. The error reaches the drops of any matched group on
  the net, one without a parallel member too.
- **The extraction** gives every transistor a point of its channel
  (`Extraction.points`), and no typed size.

[Parallel passives](done/parallel_passives.md#left-for-later) left MOSFETs for
later, as a finger's device feeds the electromigration check, the tap checks and
Monte Carlo's places. That was written before a cell recorded its units. Those
readers take the name that recognition gives, count fingers by it and split a
device's current over its own fingers, so a right name is all that they need.

## Design

### The record

`Geometry` gains `fingers`, repeated, each a device's name and its channel's
rectangle, the message that `passives` uses. `mos_row` draws each channel within
its group, which knows its device, so it records the two together. Everything
that moves the rows' shapes moves the record, the placement carries it as
`Placed.finger_units` (`Placed.fingers` is a count already), and `finish` writes
it. A flatten moves a subcell's record into its placer's frame. A placed block
keeps its own.

`fingers` is a field of its own, not more entries of `passives`: readers ask
whether a cell records any strip or plate at all, which a transistor's entry
would answer wrongly.

**A dummy's finger is recorded with the empty name,** as `SizedCut` names a
dummy's cut. Dummies get their names at `finish` and are renamed by a flatten,
so a name in the record would have to follow both. The empty name says that the
finger is one of the cell's dummies, and recognition finds which by nets, size
and implant, as today. It also settles a device and a dummy of one polarity on
the same nets, which are refused today.

### Recognition

For each channel of a cell that records any finger:

- The record must have an entry at exactly the channel's rectangle, taken once.
- The named device must be a MOSFET of the cell's module, with the channel's
  gate net and its two diffusion nets, either way round.
- The channel must be of the device's finger width and length, and an implant
  that covers it whole must be of its polarity.
- Every entry must be taken, and every device must have its fingers times its
  multiplier, as today.

Each failure is an error that names the channel, the entry and what differs. No
finger falls back to its nets in a cell that records some, as for passives: the
record says what the drawing code meant and the shapes say what it drew, and the
checks need the two to agree.

A cell that records none, as one that Python builds by hand in a test, is read
by its nets and refuses parallel devices as today. An author's layout can't
reach this, as its transistors all come from rows. A cell of external GDS is
left out, as today.

Two alike that the record swaps can't be seen, as with passives. They are the
same circuit, so only a matching measurement could differ.

The two copies of the rule become one. The readers of `channels_at` in the
drawing step take the rows' record instead, which closes the quiet omissions and
replaces the workaround in the provenance.

### Shared code

The passive code is made general rather than copied:

| Code | Change |
| -- | -- |
| `placed_passives.rs`: `Walk`, `Drawn`, `holding` | Renamed for units of any kind; `Drawn` holds fingers or passives |
| `passive_units.rs`: `Record` | Moved out, with a finger as a third kind |
| `allocation.rs`: `owners` | Takes a member's count of units and the words for a unit |
| `groups.rs`: `Element`, `partial` | Members grouped by the net that they don't share, a MOSFET's drain |
| `places.rs`: `extracted` | Finds a card's finger by `holding`, not by a scan of every finger |

Recognising the shapes stays apart, as a gate over diffusion has little in
common with a strip or a plate. So do the drops: a MOSFET's are held to its
mismatch at its current, a passive's to its share of a voltage. They share the
network's solver and the mean over a member's cards already.

### The symmetry test

- **Current.** A transistor's card takes its owner's current over the owner's
  fingers times its multiplier. The owner comes from the card's point, so no
  size is needed.
- **Drops.** Each member's are of its own cards. Missing evidence leaves the
  drops unchecked, saying why. Evidence that contradicts itself fails the check.
  Both are the passives' rules.
- **Coupling.** Members on the same shared net and drain are one element,
  compared per finger of all of them. A MOSFET outside the group in parallel
  with an element leaves the coupling unchecked, as the capacitance is its too.
- **Exceptions.** A group listed alone for a parallel MOSFET becomes stale and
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

## Steps

Each leaves `bazel test //...` green.

1. **Words.** The prefix and the guides. No drawing changes.
2. **Shared code.** The passive code made general, with no change in behaviour:
   every golden and report stays byte for byte the same.
3. **The record.** The rows, the placement, the flatten and the cell. Shapes
   stay the same, and only the hashes of what a drawing records move.
4. **Recognition.** The record read and held to the drawing, the two copies of
   the rule made one, and the drawing step's readers moved over. A layout that
   matched a parallel member may route differently, as its gates are now kept
   clear. No layout under `blocks/` should.
5. **The symmetry test.** Current, drops and coupling.

The decisions in `signoff.md` and `layout_library.md`, `intents.md`,
`layout.md`, `layout_coverage.md` and the docstring of `fingers.py` change with
the step that changes what they state.

## Acceptance

- **The report's case:** two alike in parallel, each in a row of its own in a
  mirrored frame and declared `symmetric`, pass layout, LVS, sign-off and a
  post-layout spec with a Monte Carlo test, on both PDKs.
- **Unlike devices:** the same for two of different widths, two of different
  lengths and two of different cells.
- **A matched group with a parallel member** has its drops and coupling
  compared, with no exceptions entry. One wired worse on purpose fails.
- **Hierarchy:** parallel devices in a subcell that is mirrored and turned, and
  in a placed block.
- **A device in parallel with a dummy** is recognised.
- **A record that is wrong** in each way under [Recognition](#recognition) fails
  with an error that names the channel.
- **Current:** the pinned 2 mA and 2 mA become 1 mA and 3 mA where the cells and
  the points are given.
- **Speed:** recognising a large array takes no longer than today, within the
  noise of the measurement.

## Risks

- **Exact sizes.** Recognition would hold a device's channel to its width and
  length to the nanometre, which today it does only for dummies. A row that
  draws a finger off its stated size, by a grid step for example, would newly
  fail. Step 4 starts by measuring this over every layout in the repository.
- **More data in each cell.** A large array adds an entry a finger. Its channel,
  gate and diffusion are in the cell already, so it adds a fraction, not a
  multiple.
- **Cells drawn before the record.** Bazel draws them again. A cell kept outside
  the build is read by its nets.
