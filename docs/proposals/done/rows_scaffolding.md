<!--
SPDX-FileCopyrightText: Lumiary AB
SPDX-License-Identifier: Apache-2.0
-->

# Proposal: a plan format for the rows engine, with three producers and one compiler

The API examples in this earlier proposal predate the explicit `Plan` and
`Stack` migration; commit 6e86266a7 deleted that API and the rows engine, and
[groups.md](../groups.md) has the composition design that it implemented.

**Status: complete.** All numbered steps (1–6) are implemented, with the SKY130
resistor-load preamplifier in commit 34828c7b3 completing step 6 (see
[Step 6 as built](#step-6-as-built)). Partial-plan completion is also
implemented. The remaining tooling and directions under [Later](#later) are
deferred work outside the completed scope.

Step 1 is merged: 1a, the plan format (commit a47703430); 1b, the split (commit
d424bbe74); and 1c, which makes plans usable by blocks (commit c711b84be), with
what it changed of this design in [Step 1c as built](#step-1c-as-built). Steps 3
and 5, pins on both sides of a crossing and a block that chooses them, are
commit 2a727628a (branch `t3code/pins`), with a choice that this design didn't
have, how far each port's pins reach, the intent it keeps and a check of both
from the drawn cell: see [Pins as built](#pins-as-built). It follows decisions
agreed on 2026-10-15, and the answers to four of its open questions agreed for
step 1 (see [Open questions](#open-questions)). Implementation decisions were
recorded in [decisions/rows.md](../../internal/decisions/rows.md), most of which
commit 6e86266a7 deleted with the rows engine, and in the as-built sections
below. The code it describes as today's is `main` before step 1a, with commit
a260efb2c (`t3code/rows-tier-rank`, which changes how `channels.assign_tracks`
ranks tiered tracks) and the golden hashes (commit ca115fbd8,
`t3code/layout-golden`) merged, on which the work is based.

Step 2's `TWO_TRACKS` option is now built, with mixed-style and between-row
cases through DRC, LVS and extraction on both PDKs, and a check of each style
from the drawn cell. Of step 4, the StrongARM offered `outputs_crossing`, and
its README's "Two-track crossing experiment" records the sweep and
systematic-offset measurements. Step 4 was built: the GF180 parameter file
adopted two tracks, while SKY130 kept four, until the StrongARM's rows-engine
layout was removed and the parameter with it; its picture crosses on three
levels. The block uses commit 19655312d's explicit electrical intents, extended
with named capacitance exceptions, to retain all resistance and other
capacitance equalities while allowing unequal output-to-supply capacitances,
with its ordinary Spec limits unchanged (see
[Intentional asymmetry as built](#intentional-asymmetry-as-built)). Step 4's
hierarchy scope is built too: `finish` checks one layout per module within its
hierarchy, so independent variants can choose different layouts in one process.
No universal symmetry levels or new schematic intent are needed: named
capacitance exceptions extend commit 19655312d's `ParasiticSymmetry`.
Partial-plan completion, originally deferred under "Later", is also built (see
[Partial-plan completion as built](#partial-plan-completion-as-built)).

## Summary

A block that draws transistors in rows gives `Layout.rows` a picture, and the
rows engine makes every other decision in private: which way each row is turned,
the order in which columns are placed, each channel's track order, how nets
cross the axis and which columns are pins. When one of those decisions is wrong
for a block, the author can only redraw the picture or change the engine, which
every other block then has to keep passing.

This proposal makes the decisions data: a **plan** (`RowsPlan`), with a protobuf
form, `ledare/layout/rows/plan.proto`. The engine splits in two:

- a **generator**: today's heuristics, which turn a picture into a plan;
- a **library**, the compiler: it draws any plan that validates, from the
  schematic and the PDK's rules.

A plan has three producers: the generator, the quick default that likely works,
though not necessarily well; a block's layout generator, which edits a generated
plan or writes a complete one; and later a solver. The library draws a plan the
same way whoever wrote it. Its rules (flips and diffusion sharing, column
packing, track packing and extents, crossing shapes, stacking, wiring, pins) are
the contract for every producer: they change only for DRC, a new PDK or a bug,
and a better heuristic comes as a new choice in the plan's vocabulary.

A block draws its rows in one of three ways, all with the same type:

1. a picture, as now: `layout.rows(picture)` is `draw(generate(picture))`;
2. a generated plan with edits: `layout.plan_rows(picture)`, some decisions
   changed as data, then `layout.rows(plan)`. Nothing that wasn't edited is
   solved again, and an edit that names something the plan doesn't have fails at
   once;
3. a complete plan written by hand: `layout.rows(RowsPlan(...))`.

`Layout.rows` returns what it drew (`DrawnRows`): the bounding box, the x of
each segment's columns, the tracks' heights, the plan as drawn and its
description. A block that draws resistors or capacitors around its rows reads
where the columns are, instead of reading pins back out of the cell.

Blocks choose between alternatives through their parameters, so that a sweep
compares them after layout (size, DRC, LVS, symmetry, every spec measurement)
without new machinery. The library's first new choices are a two-track crossing,
each net crossing on one track as before commit 5b31c8137 but placed where
today's crossings are (not packed with the channel's other tracks as before
commit 5b31c8137; [The first options](#the-first-options) says why), and pins on
both sides of a net that crosses the axis, as before commit b2553ac84. Each
comes first as an option that nothing uses, so that nothing drawn changes, and
then a block chooses it.

The first step changes nothing that is drawn: `draw(generate(picture))`
reproduces today's output exactly, gated by golden hashes of every block, size
variants, the tests' pictures and random pictures (commit ca115fbd8, branch
`t3code/layout-golden`, merged after commit a260efb2c). Probes of the engine
with commit a260efb2c found what the plan needs for that, and that it is
generic:

- A channel's tracks are an order from the bottom up, cut into **bands** where
  Commit a260efb2c's ranks change. Packed by the library (each track on the
  lowest index above every track of the bands below and every earlier track it
  overlaps or whose straps meet its, a mirror image or twin that doesn't overlap
  its mate sharing its index), the order reproduces `assign_tracks` in all
  10,562 channels the probes ordered. Without bands it misses, in 65 of the
  9,734 channels of pictures, commit a260efb2c's rule that tracks of different
  tiers never share an index.
- The plan's decisions are relations: the turning, the twins, the crossings and
  the order in which columns are placed. They were the same at every size in 75
  of 76 size variants of six blocks (the 76th has another picture), and on both
  PDKs in 38 of 38 comparisons. Positions changed: columns' order from left to
  right in 29 of the 76, their x in column pitches from the axis in 38, the
  flips in 27.

The ejection tooling of this proposal's first version (`:<block>_eject`,
`--diff`, a builder that records source lines) is deferred, and so is a port of
the engine to Rust (recorded in decisions/layout_library.md). [Later](#later)
says what would bring each back. The emitter comes in step 1:
`RowsPlan.describe` lists a plan as the code that makes it, and its listing,
evaluated with the plan's types in scope, gives the plan back.

## Background

### The engine today

`Layout.rows(picture)` checks the picture's mirrored pairs against the schematic
(`Layout._check_pairs`) and calls `rows.draw`, which runs these stages in one
private function, `drawing._draw`:

1. `picture.parse` reads the lines.
2. `mirroring.mirror_map` maps each mirrored device and net to its image.
3. `planning.plan` makes the rows, bottom up, and turns finger groups to share
   diffusion. `lost_nets` finds the nets without an image and `twin_nets` the
   twins among them. `orientations` lists the ways to turn the rows, those that
   join nets in the fewest places first.
4. `building.build_mos` draws each row in its own coordinates; the tap rows are
   checked (`taps.check_taps`), and every port must be on the rows.
5. `drawing._first_routed` tries the ways in order, up to 256. For each,
   `routing.routed` turns the rows (setting `MosRow.up`), and decides the
   straps' ends, the nets split at the axis and those that cross
   (`mirroring.split_nets`, `crossing_nets`), the columns that span the cell as
   pins (`_full`: a port's, but of a net that crosses its image only one side's,
   `mirroring.pin_side`), the columns' x (`_columns`), each channel's tracks
   (`_intervals`, `_tiers`, `_twin_tracks`, `_lost_tracks`,
   `channels.assign_tracks`) and the crossings above the rows
   (`crossing.twists`). The first way whose channels can all be ordered is
   drawn.
6. `stacking.stack` gives each row its y, and `drawing._widen_taps` widens the
   tap rows across the cell.
7. The rows' shapes are placed, the channels' tracks between them
   (`_place_channels`), and `wiring.wires` draws the straps, tracks, crossings
   and columns.
8. `stacking.implants_and_wells` draws the implants and wells, as wide as the
   placed rows, the widened taps included; so it comes after the taps are
   widened.
9. `drawing` draws the ports' pins and the full-height columns of ports' twins
   (`_full_height`), checks the taps' distances and writes the description.

The stages pass plain data, but all of it stays inside `_draw`. `Routes` never
leaves it, `routed` sets `MosRow.up` on the planned rows as a side effect, and
the tests reach the intermediate state through `testing.py`, which repeats the
first half of `_draw`. `Layout.rows` returns only a bounding box; a block sees
the engine's decisions only in the description that `layout.describe()` and
`LayoutError` print.

### When the engine's choice was wrong

Four times this autumn a block needed a decision that the engine didn't make:

| Block | What the engine decided | What it took |
| -- | -- | -- |
| OTA | `out`'s full-height pin column one pitch outside `inn`'s, with nothing beside `inp`'s: 5.4 times the symmetry test's tolerance (GF180MCU) | twins, in the engine (commit c78f5df37): a framework MR, two reviews, a new concept |
| StrongARM | the latch's outputs crossed once, each on a track of its own: up to 16 % different capacitances to vdd and vss | the four-track crossing, in the engine (commit 5b31c8137) |
| Preamplifier | each crossing net on two full-height pin columns: the second was 1.45 fF of each output's 10.5 fF of wiring on GF180MCU, and 1.5 % of its bandwidth | one pin per crossing net, in the engine (commit b2553ac84), which changed every layout with a crossing port |
| Pictures with twins and lost nets | lost nets' tracks beside one net of a mirrored pair only: up to 2.75 times the tolerance (`above_no_twins`, SKY130) | lost nets' tracks made their own mirror images and kept to one side by tiers (commit 80e4ef190), then ranked (commit a260efb2c); a lost net's column beside one net of a pair still fails, by 24.8 times (GF180MCU) |

A fifth case was the SKY130 preamplifier's resistor loads, which a picture can't
hold. The scratch prototype drew the transistors as rows and the resistors above
them, finding the output columns by reading the pins back out of the finished
cell because `rows` did not report their positions. [Step 6](#step-6-as-built)
now uses `DrawnRows` for the production block.

Each time, the author needed one decision, for one block, to be measured there
before it became everyone's default. What it took was a change to the engine,
which every other block then had to keep passing.

## Goals and non-goals

Goals:

- **One format.** Every decision the engine makes beyond its rules is data, of
  one type, whoever made it: the generator, a block, a solver. A plan can be
  stored, as a proto.
- **One compiler.** The library draws any valid plan. Its rules are a documented
  contract that changes only for DRC, a new PDK or a bug.
- **Visible.** A block gets back the plan it drew and where it drew the columns
  and tracks.
- **Local.** A block that needs another decision makes it in its own
  `*_layout.py`. Other blocks don't change.
- **Checked.** A plan is validated before anything is drawn, and each problem
  names the statement, what is wrong and what would be valid.
- **Comparable.** A block chooses between alternatives through its parameters,
  and a sweep compares them.
- **No change by default.** Step 1 draws every layout exactly as today.

Non-goals:

- **Re-solving around edits.** Drawing a plan never re-decides what it states
  (see [Rejected](#rejected)).
- **Hints in the picture or on `rows()`.** Each would be another keyword,
  meaningful only relative to the engine's other choices.
- **A general router or placer.** The plan keeps the engine's structure: rows,
  channels of `m2` tracks, `m3` columns.
- **Now:** the ejection tooling, a solver, a port to Rust (see [Later](#later)).

## The plan

### What the engine decides, and what the library computes

A decision belongs in the plan if the engine makes it by a heuristic that
another producer might make otherwise:

| Decision | Code today (with commit a260efb2c) | In the plan |
| -- | -- | -- |
| rows, the order of their devices, the axis | the picture (`picture.parse`) | `rows` |
| which way each row is turned | `planning.orientations`, and the first way that routes (`drawing._first_routed`), stored by `routing.routed` setting `MosRow.up` | `Transistors.sd` |
| which nets without an image are twins | `planning.twin_nets`: two that the rows map only to each other | `twins` |
| which pair of crossing nets crosses lower, and which net of a pair rises, which also decides which column of each net is its pin | `crossing.twists`: pairs in name order, the first name rises; `routing._full` and `mirroring.pin_side`: the left column of the net whose name comes first, the right one of its image, which is the rising net's left and the falling net's right | the order of `crossings`, `Crossing.rising` |
| whether a crossing port has one pin or two | one (`_full`) | `Crossing.pins` |
| the order in which columns are placed, and which of a pair is listed | `routing._columns`' sort by `(mate(s) == s, -reach(s), s)`, where a port reaches every row | `columns` |
| each channel's track order | `routing._tiers`, and `channels.assign_tracks`' ranks and rounds | `channels`: bands of tracks, bottom up |

Everything else is the library's, computed by rule when the plan is drawn:

- the images of devices and nets (`mirror_map`), the nets without one
  (`lost_nets`), the nets split at the axis and those that cross (`split_nets`,
  `crossing_nets`): all follow from the rows, their turning and the schematic;
- the flips that share diffusion (`planning._flips`) and each row's shapes
  (`building`);
- which segments get columns (those in more than one place, each side of a split
  net, ports, and the twin of a net that has one), how far each spans (the
  cell's height for pins and ports' twins), and where: a column and its mirror
  image's or twin's at x and -x, a segment that is its own image on the axis or
  as a pair either side, others near their terminals, each at the nearest free x
  in column-pitch steps (`_search`);
- the tracks' extents (`_intervals`, `_twin_tracks`, `_lost_tracks`) and their
  packing onto indices, from the plan's order (see below);
- the crossings' shapes, above the channel's other tracks; stacking, wiring, the
  taps' width, pins and the tap checks.

What the plan leaves out is as deliberate:

- **No lengths, x or indices.** Fingers per place come from the schematic, as
  now; positions come from the rules.
- **No flips.** They change with the parity of finger counts (27 of 76 size
  variants), and so does which neighbours share diffusion.
- **No list of split nets, places or column kinds.** They follow from the rows
  and their turning; validation checks that the plan names exactly the segments
  they give.
- **No pins per column.** Ports' columns are pins by rule; a crossing states
  only which of the rule's choices it takes.

### Relations, not positions

The plan states relations: which way a row is turned, which nets are twins,
which pair crosses lower, which column is placed before which. The library turns
them into positions at each size and on each PDK. A probe ran the engine with
Commit a260efb2c over six blocks' layout generators: the OTA, the StrongARM, the
preamplifier, the current mirror, the inverter and the scratch prototype of the
SKY130 resistor-load preamplifier, at their parameters and at sweep-style
changes (input, load, bias and tail fingers, widths, multipliers and
`tail_ratio`; the StrongARM's latch, reset and tail), on both PDKs where they
lay out (the preamplifier's parameters put a row too far from its tap on
SKY130). That is 87 layouts, 76 of them variants of a base:

| As the plan states it | Changed across sizes (of 76) | Equal across PDKs (of 38) |
| -- | -- | -- |
| turning, twins, crossings, columns in placing order | 1 | 38 |
| each channel's track order, in bands | 10 | 36 |
| columns' order from left to right | 29 | 27 |
| columns' x in column pitches from the axis | 38 | 0 |
| flips | 27 |  |

The one change in the first row is the resistor-load preamplifier with a
replica, whose picture has `M6` and `M7` in its bottom row and is turned another
way. From the same statements, the library places the StrongARM's input columns
outside its outputs' on GF180MCU and inside them on SKY130, with its clock on
the axis on GF180MCU and as a pair either side on SKY130.

Track orders hold less well, because they follow the straps, which move with
sizes. Applied at the other sizes, the base's orders were valid in 451 of 459
channels and drew what the engine draws in 449. In the StrongARM's channel below
`M9 | M10`, the base's order puts `vdd`'s track below `M1.d`'s, which
`latch_n.fingers: 2` and `reset.fingers: 2` forbid; the other order, `M1.d`'s
below `vdd`'s, is valid at all 12 sizes on both PDKs. So an order chosen to hold
at every size often exists where the generator's, chosen at one size, doesn't
hold; a plan written by hand has to choose it so.

### Tracks: an order in bands

Commit a260efb2c's `assign_tracks` fills one index after another. Each takes, of
the tracks whose straps let them go on it, those of the lowest rank (the lowest
tier of the track and of those the straps put above it, then its own tier), from
the left as they fit. So the tracks on one index are of one tier, and tracks of
different tiers never share an index, even where they don't overlap. A bare
order, packed by overlap alone, can't know that: in `rows_check_test`'s
`crossed_gates` on GF180MCU, `inn`'s and `inp`'s tracks would go on the index of
the overlapping twins' tracks below them, `out`'s, rather than on a third.

A probe (on commit a260efb2c's branch) recorded every channel that
`assign_tracks` ordered, in every way of turning tried, read each back as an
order (by index, then from the left) and packed it again:

| Channels | Ordered | Packed by overlap alone | Packed in bands |
| -- | -- | -- | -- |
| blocks, at their parameters (9 layouts) | 94 | 94 | 94 |
| `rows_check_test` (35 cases per PDK) | 894 | 892 | 894 |
| the lost-net pictures that commit 80e4ef190 and commit a260efb2c were measured on (71 per PDK) | 1,268 | 1,242 | 1,268 |
| the rows engine's test pictures (8, with and without ports) | 176 | 176 | 176 |
| random pictures, `routing_test`'s kind (600 per PDK) | 7,302 | 7,265 | 7,302 |
| random channels, `channels_test`'s kind, with random tiers (600 per PDK) | 828 | 509 | 828 |

Three ways of saying where a new index must start reproduced all 10,562:

- **bands**, cut wherever the rank changes from one index to the next;
- **a tier on each track**, with a track also above every earlier track of
  another tier: on one index all tracks have one rank, and two neighbouring runs
  of indices of different ranks always differ in their tracks' own tier (every
  one of the 10,562 channels bore that out);
- **a "next index" marker**, placed only where packing by overlap would put a
  track lower: 65 markers in the 9,734 channels of pictures.

1b found that bands reproduce `assign_tracks` by construction: a track that
`assign_tracks` put above its band's first index wasn't taken on the index below
because a track that the straps put below it was taken there, or one before it,
from the left, that it overlaps, and either is listed before it. It compared
them in the 6,664 channels that the generator orders in the golden test's
pictures, in every way it tries, and in 10,000 random channels: none differed.

The plan uses bands. A band says what it means (these tracks stay together,
above those), and the library's rule needs no numbers. Tier numbers would
suggest an order between tiers that the straps can overrule (a tier-2 track
below a tier-0 one, where the straps put it there). And markers placed only
where packing by overlap falls short depend on the tracks' extents, which change
with every size, where bands depend only on the tiers (where a lost net's straps
come from) and on which straps meet.

In none of the 10,562 channels did straps that meet belong to tracks that don't
overlap, so an order that respects the straps, packed by overlap, keeps them
apart. The library packs by the straps too, so that they stay apart on a PDK
where two straps could meet without their tracks overlapping.

## Step 1: the split, which changes nothing that is drawn

Step 1 is three MRs (see [Steps](#steps)). After it, the rows package is a plan
format, a generator, a validator and a library, and `Layout` draws pictures,
edited plans and plans written by hand.

### Modules

| Module | Part | Responsibility | From |
| -- | -- | -- | -- |
| `plan.proto`, `plan.py` | format | the plan: Python types, conversion to and from the proto (and of its enums, for blocks' parameters), edits, `describe`; the rows' errors, `RowsError`, `Problem` and `PlanError` | new; `RowsError` from `picture` |
| `picture.py` | generator | `parse`, `Line` | as today |
| `generating.py` | generator | `generate`: the search over ways of turning, twins, the crossings' order, the columns' order, the track orders; a picture's errors, as today | `drawing._draw`'s first half and `_first_routed`; `planning.orientations`, `_places`, `twin_nets`; `crossing.twists`' name order; `routing._columns`' sort; `routing._tiers`; `channels.assign_tracks`' ranks and rounds |
| `validating.py` | validator | `validate`, which returns `Problem`s, and `checked`, which `draw` continues from (1c); the checks of some of its rules that the generator runs on a picture, raising today's text (`check_taps`, `check_ports` and `check_straps`, the first two of which `draw` ran too until 1c's `validate`) | `drawing._check_ports`; `taps.check_taps`' checks without distances (`_bulks`, and that a tap row reaches each row); `channels._on_cycles`' message; new rules |
| `mirroring.py` | library | `mirror_map` and `images` from the plan's rows; `split_nets`, `crossing_nets`, `seg`, `mates` | as today; `images` from `picture`, refusing a mirrored row whose halves differ in length rather than dropping names, and giving each device's first row by its index; `Seg` to `plan.py`, and `label` is `str(seg)`; `mates` a mapping, of the segments it is given; `pin_side` goes, as pins follow the crossing |
| `planning.py` | library | `plan` (the rows, with flips and `up` from `sd`), `lost_nets`, `sides`, `in_well` | as today, less the generator's |
| `routing.py` | library | `resolve`: ends, segments and places, pins (from the crossings), columns in the plan's order, track extents (from 1c `place`, giving `Placed`, whose last step, `place_segments`, validation runs too), each channel packed, the crossings placed (from 1c `routed`); `Routes` | `routing.routed`, less its decisions |
| `channels.py` | library | `pack_tracks`, which returns a `PackedChannel`; `units`, `must_be_below` and `cycles`, which the generator and the validator use too, and (1c) `listed_units`, a plan's bands as units, which `pack_tracks` and the validator share | `assign_tracks`' units, strap constraints and `_on_cycles`; `Channel` renamed `PackedChannel` (its tracks on indices), so that the package has one `Channel`, the plan's |
| `crossing.py` | library | `twists` from the plan's crossings; `twist_shapes` | as today, less the name order |
| `taps.py` | library | the taps' distances (`check_distances`), which `draw` checks once the rows are stacked, and the tap rows that reach a row (`reaching`), which `validating.check_taps` uses too | `check_taps` with distances; its other checks to `validating.py` |
| `wiring.py` | library | `wires`, given the nets split at the axis | as today, but taking `split: Collection[str]` instead of the function `seg` |
| `building.py`, `dimensions.py`, `stacking.py` | library | as today |  |
| `drawing.py` | library | `draw(plan) -> DrawnRows`: validate, build, resolve (from 1c, `validating.checked`, which builds the rows and runs `place`'s steps, then `routing.routed`), stack, wire, pins, describe | `drawing._draw`'s second half |
| `testing.py` | tests | the generator's steps for a given way (`generating.plan_way`) and the library's `resolve` (whose steps `draw` runs from 1c as validation's and `routed`), no longer a copy of `_draw`; as before, without the picture's checks of taps and ports, as some stages' tests route rows without taps |  |

`plan.py` is the package's first module: every other imports it, and it imports
none of them. So the format doesn't depend on the generator or the validator,
and `RowsError` moves there from `picture.py`, a mechanical change of imports.

`picture.parse` stays the generator's input. After it, every stage works on the
plan's rows, which carry where they were written (`source`): for a picture,
`"line 4"`. The generator runs the library's steps on the picture, so it raises
a picture's errors itself, in today's order and with today's text, before there
is a plan to validate. Validation checks the taps and bulk nets as
`check_taps(distances=False)` does today (each row's transistors share a bulk
net, so do the rows of a well and the rows outside wells, and a tap row of its
bulk reaches each row), before anything is drawn. Only the taps' distances,
which need the rows stacked, are checked when the plan is drawn; that message
starts with the row's source, so for a picture it reads `line 4: ...` as today.

### `plan.proto`

The format is proto3 in package `ledare`, as the framework's protos are, with
its types nested in `RowsPlan` so that their names don't meet `cell.proto`'s
(`Placement`, `Rect`). Enums' zero values are invalid: a stored plan states
every choice, so that it draws the same if a default changes. A binary plan
names each field and enum value by its number alone, so a number never changes,
and a removed one's is reserved rather than reused; `plan_test` pins them.

```proto
// A plan of transistors in rows (ledare/layout/rows): every decision
// that their layout depends on beyond the rows library's rules. The rows
// engine's generator makes one from a picture, a block's layout generator
// may edit one or write its own, and a solver may; the library draws any
// plan that validates, the same whoever made it. Layout generators work
// with the Python types of plan.py, which convert to and from this message
// without loss; this message is how a plan is stored.
//
// Rows, and the channels between them, are listed from the top down, as a
// picture lists rows. Fingers per place, flips, the x of columns, track
// indices and every shape are the library's, from the schematic and the
// PDK's rules.
syntax = "proto3";

package ledare;

message RowsPlan {
  // From the top down.
  repeated Row rows = 1;
  // Pairs of nets without an image whose columns and tracks the library
  // places as each other's mirror images.
  repeated Twins twins = 2;
  // The pairs of nets that cross the axis, from the lowest crossing up.
  repeated Crossing crossings = 3;
  // The segments whose columns the library places, in the order it places
  // them. Each places its own column and, if its mirror image or twin has
  // one, that one at the mirrored x. The listed segment's terminals (for
  // twins, the two's together) decide where the search for its x starts
  // and, for a pair that isn't a split net's sides, which side of the axis
  // it goes on; so which of a pair is listed is part of the plan, and
  // listing the other may place the pair elsewhere.
  repeated Segment columns = 4;
  // One more than the rows, from the top down: channel k is above row k,
  // and the last is below the bottom row. Crossings are in channel 0.
  repeated Channel channels = 5;

  message Row {
    oneof kind {
      // A row of taps on this net: substrate taps if it is the bulk of NMOS
      // rows, well taps if it is the bulk of PMOS rows.
      string tap = 1;
      Transistors transistors = 2;
    }
  }

  message Transistors {
    // Schematic MOSFETs from left to right: the whole row, or the left half
    // of a mirrored one. A device's fingers (fingers x multiplier) are split
    // evenly between all its places in the plan.
    repeated string left = 1;
    // A mirrored row's right half, from left to right, as many as `left`;
    // devices at mirrored places are mirror images, of one size, or one
    // device on the axis. Empty if the row isn't mirrored.
    repeated string right = 2;
    Sd sd = 3;
  }

  enum Sd {
    SD_UNSPECIFIED = 0;
    // Sources and drains up, gates down.
    SD_UP = 1;
    // Sources and drains down, gates up.
    SD_DOWN = 2;
  }

  // A net, or the part of one that the library routes on its own.
  message Segment {
    string net = 1;
    Part part = 2;
  }

  enum Part {
    PART_UNSPECIFIED = 0;
    // A net that isn't split at the axis.
    WHOLE = 1;
    // The terminals of a split net left of the axis, with their tracks and
    // column.
    LEFT = 2;
    RIGHT = 3;
    // The track that joins the two sides of a split net whose image isn't
    // split.
    ACROSS = 4;
  }

  message Twins {
    string first = 1;
    string second = 2;
  }

  // Two split nets that are each other's image cross the axis in channel 0,
  // above its other tracks.
  message Crossing {
    // The net that crosses the axis lower: on four tracks, the one that
    // steps up from the lowest track just left of the axis.
    string rising = 1;
    // Its image.
    string falling = 2;
    Style style = 3;
    Pins pins = 4;

    enum Style {
      STYLE_UNSPECIFIED = 0;
      // Four tracks of the pair's own (see decisions/routing.md): each net crosses
      // the axis on a middle track, and the lowest and highest tracks are
      // mirror images.
      FOUR_TRACKS = 1;
    }

    enum Pins {
      PINS_UNSPECIFIED = 0;
      // If the nets are ports, one pin each, mirror images: the rising
      // net's left column and the falling net's right one, over the cell's
      // height. The other columns span what they join. The pins follow
      // `rising`: a plan in which the other net rises has its pins on the
      // other columns.
      ONE = 1;
    }
  }

  // A channel's tracks from the bottom up. The library puts each listed
  // segment on the lowest index that is above every track of the bands
  // below, above every track listed before it that it overlaps, and above
  // every track listed before it whose straps from below meet its straps
  // from above.
  //
  // A segment and its mirror image or twin must be listed in one band if
  // their tracks don't overlap; listing them in one band is valid whether
  // or not they do, which depends on the sizes. If they don't overlap,
  // they share an index and count as listed where the first of them is:
  // they go on the lowest index above what either must be above of the
  // tracks listed before the first, and every track listed after the
  // first, even one listed between the two, goes above both if it
  // overlaps either or either's straps from below meet its straps from
  // above.
  message Channel {
    repeated Band bands = 1;
  }

  // Tracks that may share indices with each other but not with other
  // bands' tracks. Bands are numbered from 0, the lowest, in messages.
  message Band {
    repeated Segment tracks = 1;
  }
}
```

MR 2 adds `Style.TWO_TRACKS` (see [The first options](#the-first-options)); MR 3
(commit 2a727628a) added `Pins.BOTH`, and `Port`, how far each port's pins
reach, in `RowsPlan.ports` (see [Pins as built](#pins-as-built)).

### The Python types (`plan.py`)

Layout generators, the generator and the library work with frozen dataclasses.
`to_proto` and `from_proto` convert everything but a statement's `source`
(below) without loss. The proto can't hold a mirrored row with an empty right
side, as an empty `right` reads as a row that isn't mirrored, so `to_proto`
refuses `right=()` with a `PlanError`; every other plan, valid or not, goes to
the proto and back unchanged, an empty `left` included, which validation refuses
with a better message than a conversion could. `from_proto` refuses only what it
can't read whole: an unspecified or unknown enum value and a row without a kind,
which have no Python form, and a field that plan.proto doesn't have, which a
binary message from a later plan.proto keeps as an unknown field and the plan
would lose. Choices are `Literal`s, which ty checks; `to_proto` refuses one
outside its `Literal`, which only code that ty doesn't check can make. A choice
that a producer might make otherwise is a required keyword (`sd`, `style`,
`pins`), so that a plan written in code states it, as a stored plan does, and
draws the same whatever the generator chooses.

```python
Part = Literal["", "L", "R", "X"]  # whole, left, right, across
Sd = Literal["up", "down"]  # sources and drains up or down
Style = Literal["four_tracks"]  # MR 2 adds "two_tracks"
Pins = Literal["one", "both"]  # "both" from MR 3 (commit 2a727628a)
Reach = Literal["full", "top", "bottom"]  # MR 3 (commit 2a727628a), with Port


class Seg(NamedTuple):
    """A net, or the part of one that the library routes on its own:
    "" the whole net, "L" and "R" the sides of a net split at the axis, "X"
    the track that joins the sides of a split net whose image isn't."""

    net: str
    part: Part = ""

    @staticmethod
    def parse(label: str) -> Seg: ...  # "outn(L)" -> Seg("outn", "L")

    def __str__(self) -> str: ...  # its label, "outn(L)"
    def __repr__(self) -> str: ...  # 'Seg("outn", "L")'


# Where a statement was written (see below): "" until __post_init__ sets
# it from the caller, None for none.
Source = str | None


# Each statement's __repr__ prints it as a block writes it, Taps("vdd"),
# and a Channel's as `tracks` reads it, tracks("tail out x / vdd").
@dataclass(frozen=True)
class Taps:
    net: str
    source: Source = field(default="", compare=False, kw_only=True)


@dataclass(frozen=True)
class Transistors:
    left: tuple[str, ...]
    right: tuple[str, ...] | None = None  # None: not mirrored
    sd: Sd = field(kw_only=True)
    source: Source = field(default="", compare=False, kw_only=True)


Row = Taps | Transistors


@dataclass(frozen=True)
class Twins:
    first: str
    second: str
    source: Source = field(default="", compare=False, kw_only=True)


@dataclass(frozen=True)
class Crossing:
    rising: str
    falling: str
    style: Style = field(kw_only=True)
    pins: Pins = field(kw_only=True)
    source: Source = field(default="", compare=False, kw_only=True)


@dataclass(frozen=True)
class Channel:
    bands: tuple[tuple[Seg, ...], ...] = ()  # bottom up
    source: Source = field(default="", compare=False, kw_only=True)


@dataclass(frozen=True, kw_only=True)
class RowsPlan:
    rows: tuple[Row, ...]  # top down
    twins: tuple[Twins, ...]
    crossings: tuple[Crossing, ...]  # bottom up
    columns: tuple[Seg, ...]  # in placing order
    channels: tuple[Channel, ...]  # top down, len(rows) + 1
    source: Source = field(default="", compare=False, kw_only=True)

    # Row `row` (from the top) turned: a PlanError for a tap row or a row
    # past the last.
    def with_row(self, row: int, *, sd: Sd) -> RowsPlan: ...

    # Every pair of twins, each as two names: with_twins("out x").
    def with_twins(self, *pairs: str) -> RowsPlan: ...

    def crossing(
        self,
        net: str,
        *,
        rising: str | None = None,
        style: Style | None = None,
        pins: Pins | None = None,
    ) -> RowsPlan: ...  # the pair that `net` is in, changed

    # Every pair, each named by one of its nets, from the lowest up.
    def crossings_from_bottom(self, *nets: str) -> RowsPlan: ...

    # A new placing order for the columns.
    def with_columns(self, columns: str | Sequence[Seg]) -> RowsPlan: ...

    # A new order for channel `channel` (from the top): a string as
    # `tracks` reads it, or a Channel.
    def with_tracks(self, channel: int, tracks: str | Channel) -> RowsPlan: ...

    # The plan as the code that makes it; also its __repr__.
    def describe(self) -> str: ...


def segs(labels: str) -> tuple[Seg, ...]: ...  # segs("inn out(L)")


# A channel's bands from the bottom up, separated by "/":
# tracks("tail out x / vdd") is two bands, tracks() a channel without tracks.
def tracks(bands: str = "") -> Channel: ...


def to_proto(plan: RowsPlan) -> plan_pb2.RowsPlan: ...
def from_proto(message: plan_pb2.RowsPlan) -> RowsPlan: ...


# A block parameter's enum (an int at run time) as the plan's choice.
def style_from_proto(value: int) -> Style: ...
def pins_from_proto(value: int) -> Pins: ...
```

`Seg` replaces `mirroring.Seg`, today `tuple[str, str]`. As a `NamedTuple` it is
still a tuple, so it hashes, sorts and unpacks as the engine's segments do now,
and the engine's tuple literals become `Seg(...)`, a mechanical change.
`RowsPlan`'s fields are keyword-only, so that `twins` and `columns`, both
tuples, can't be swapped by position, and so is every statement's `source`, so
that an argument too many isn't taken for one. (plan.py declares `source` once,
on a private base class of the statements, whose `__post_init__` sets it.)

Wherever an edit or a helper takes several segments, a string is labels
separated by spaces, as `segs` reads them, and a sequence is of `Seg`s:
`plan.with_columns("inn out ibias vdd vss tail")`. A bare `Seg` is a tuple of
two strings, so a parameter of `Sequence[Seg | str]` would accept
`Seg("outn", "L")` and read it as the labels `outn` and `L`; `Sequence[Seg]`
doesn't. A channel's bands are in one string, separated by `/`, which the
schematics' net names don't contain (letters and digits, and `MP.d` for an
unlabelled net), as `segs` relies on their having no spaces:
`plan.with_tracks(2, "tail out x / vdd")`. With a band per argument,
`tracks("tail", "out", "x")` would type-check as three bands of one track each,
which validates wherever the split keeps images and twins together, and draws a
taller channel without a message. A label that names no segment (`out(Q)`,
`b()`) is a `PlanError`, from `segs`, `tracks`, `Seg.parse` and the edits that
read labels, and so is an empty band in `tracks` (`"a /"`, `"a / / b"`), which
is surely a slip; a `Channel` with an empty band can still be made directly, and
validation decides about it. `crossings_from_bottom` names every pair once; a
pair left out or named twice is a `PlanError`, as a partial order would leave
the others' places undefined. `style_from_proto` and `pins_from_proto` raise
`PlanError` for the unspecified value and for a value that the plan's Python
doesn't have, so that a block doesn't hard-code enum numbers or keep its own
table.

Rows, twins, crossings, channels and the plan itself have a `source`, which
doesn't take part in equality and isn't stored in the proto: where the statement
was written in code, for messages. Only statements written in block code get a
file and line. `__post_init__` replaces the default, `""`, with the line of the
first caller whose module (the frame's `f_globals["__name__"]`) isn't in the
rows package (`inspect.currentframe()`, about 0.9 us per statement), e.g.
`"preamp_layout.py:31"`. That skips plan.py's helpers, such as `tracks`, and the
`__init__` that `dataclasses` generates, whose file is `<string>` but whose
globals are plan.py's (Python 3.12). It names the line of the constructor call,
which in a helper function of the block is the helper's line. The generator sets
each row's `source` to its picture line (`"line 4"`) and every other
statement's, and the plan's, to `None`; `from_proto` sets every `source` to
`None`. So a message about a generated or loaded statement names no line in the
generator or in the code that loaded it. An edit sets the edit's line on the
statements it changes and on the plan it returns, so that a problem of the plan
as a whole (a channel too few, a crossing missing) names where it was built or
last edited. Columns have none: a `Seg` is a tuple, with no room for a field
outside equality, so messages name a column by its index and segment
(`columns[4] t`), and `with_columns` leaves no line on them.

Every edit returns a new plan. If it names something the plan doesn't have (a
net that crosses nothing, a channel or row past the last, a tap row to turn), it
raises `PlanError` at once, naming the edit by its line, its method and its
arguments, and saying what the plan has. An edit changes only the statements it
names; whether the result is a valid plan, the validator decides when it is
drawn. `with_twins` can check at once only that each pair is two different names
and that no name is in two pairs, as the plan doesn't hold the schematic's nets;
validation checks the rest. In the same way, `with_columns` and `with_tracks`
check at once that no segment is listed twice, but not that the segments are the
rows', which needs the schematic; and `crossing` and `crossings_from_bottom`
refuse a net in two crossings, which names no one pair. A statement changed with
`dataclasses.replace` rather than an edit is checked only by validation, and
keeps the `source` of the one it was made from, as `replace` copies every field
it isn't given. What a statement means can reach further: under `pins="one"` the
pins follow `rising`, so `plan.crossing("outn", rising="outp")` also moves the
pins from `outn(L)` and `outp(R)` to `outp(L)` and `outn(R)`, where a parent
connects; and `plan.with_row(1, sd="down")` can make the columns and track
orders stale (see [Later](#later)).

`describe` is the emitter: it lists the plan as the code that makes it, a
statement per line, each as its `__repr__` prints it, the columns as
`segs(...)`, each channel as `tracks(...)` with a comment naming its index and
the rows it is between, each row with its index. Evaluated with the plan's types
in scope, the listing gives the plan back (but for sources), which `plan_test`
checks for every test plan, invalid ones included: a segment that a label can't
name is printed as `Seg(...)`, and a channel with an empty band as
`Channel(...)`. It ends a failed validation's `PlanError`, so that the message
shows the whole plan that failed, and a plan written by hand can start from a
generated plan's listing. For the OTA's plan above:

```python
RowsPlan(
    rows=(
        Taps("vdd"),  # rows[0]
        Transistors(("M3",), ("M4",), sd="up"),  # rows[1]
        Transistors(("M1",), ("M2",), sd="up"),  # rows[2]
        Transistors(("M5", "M6"), ("M6", "M5"), sd="down"),  # rows[3]
        Taps("vss"),  # rows[4]
    ),
    twins=(
        Twins("out", "x"),
    ),
    crossings=(),
    columns=segs("inn out ibias vdd vss tail"),
    channels=(
        tracks(),  # channels[0], above tap("vdd")
        tracks("x out"),  # channels[1], between tap("vdd") and "M3 | M4"
        tracks("tail x out"),  # channels[2], between "M3 | M4" and "M1 | M2"
        tracks("inp ibias inn"),  # channels[3], between "M1 | M2" and "M5 M6 | M6 M5"
        tracks("tail ibias"),  # channels[4], between "M5 M6 | M6 M5" and tap("vss")
        tracks(),  # channels[5], below tap("vss")
    ),
)
```

The rest of the ejection tooling stays deferred (see [Later](#later)).
`layout.describe()`, today's description, which step 1 keeps as it is (the
golden gate hashes it), is not a plan either: it lists each channel's tracks
index by index, from the top, and labels a crossing's four tracks
`outn(X) outp(X)`, where a plan's `X` is only the track that joins the sides of
a split net whose image isn't split.

The rows' errors are in `plan.py` too, which every other module imports, so that
none imports a later stage for them:

```python
class RowsError(ValueError):
    """The rows can't be laid out as drawn or planned."""  # from picture.py


@dataclass(frozen=True)
class Problem:
    """What is wrong with one statement of a plan."""

    # The statement: "rows[2]", "twins[0]", "crossings[1]", "columns[5]",
    # "channels[3]"; "" for the plan as a whole. Any other path, such as
    # one into a statement ("rows[2].sd"), names no statement and is
    # printed as it is, without a source; so a problem of part of a
    # statement has the statement's path, and says in `wrong` which part.
    path: str
    wrong: str  # what is wrong
    valid: str  # what would be valid; "" if there is nothing to add


class PlanError(RowsError):
    """A plan that can't be made, converted or drawn. From validation
    (`invalid`): each problem on a line, as "{source}: {statement}:
    {wrong}; {valid}", without "{source}: " if the statement has none and
    without "; {valid}" if `valid` is ""; then an empty line, a line
    "Plan:", and the plan as `describe` lists it. From an edit, a helper
    or a conversion: the call's line, the call, what is wrong, and what
    the plan has or what would be valid."""

    def __init__(self, message: str, problems: Sequence[Problem] = ()): ...

    problems: tuple[Problem, ...]  # validation's; () for an edit's

    # The error of `plan`, which has `problems`: what `draw` raises.
    @classmethod
    def invalid(cls, plan: RowsPlan, problems: Sequence[Problem]) -> PlanError: ...
```

The validator returns `Problem`s, a path into the plan and two strings, which a
validator in another language could return as well. Python (`PlanError.invalid`)
renders them, a line each, then the plan's listing after a line `Plan:`: the
statement at `path` as the call that makes it (each type's `__repr__` prints it
as a block writes it, `Transistors(("M5", "M0"), ("M0", "M5"), sd="down")`), a
column or a channel by its path and what it names (`columns[4] t`,
`channels[3] (below "M1 | M2")`), the plan as a whole as `RowsPlan(...)`, each
after its `source` if it has one. Sources stay on the Python side: a generated
plan's rows are the picture's lines in order, so `parse` gives their sources
whichever language generates the plan, and the proto needs no field for them.
The `valid` strings are for block code, so where they name a statement to add
they spell it as plan.py writes it,
`add Crossing("outn", "outp", style="four_tracks", pins="one")` and not with the
proto's `FOUR_TRACKS`; a validator in another language returns the same strings,
as it returns the rest of the text.

### Why dataclasses, and not the generated messages

The generated messages (`plan_pb2.RowsPlan`) could be the working types. They
are typed for ty through their stubs, and compare by value. But:

- **Equality and hashing.** Messages are mutable and unhashable. The engine keys
  dicts and sets by segment everywhere (`dict[Seg, ...]`); frozen dataclasses
  and a `NamedTuple` hash, and a plan can be shared by the generator's result,
  an edited copy and `DrawnRows.plan` without copies or aliasing.
- **Typing.** A row's kind is a `oneof`, which the stubs can't narrow: both
  fields always read, with defaults. `Taps | Transistors` is a union that ty
  narrows with `isinstance` or `match`. Choices are enums of ints in the stubs,
  and `Literal`s here. A mirrored row is `right` set, not "a repeated field that
  happens to be non-empty".
- **Writing plans by hand.** A row is `Transistors(("M1",), ("M2",), sd="up")`,
  against
  `RowsPlan.Row(transistors=RowsPlan.Transistors( left=["M1"], right=["M2"], sd=RowsPlan.SD_UP))`;
  and a message field can't be assigned, only copied into.
- **Provenance.** A `source` that doesn't take part in equality has no place in
  a message.

The cost is two definitions to keep in step, and `plan_test` checks both
directions. It walks the proto's descriptor and checks that test plans set every
field and every enum value; it walks `dataclasses.fields` of each plan type and
`Seg._fields`, and checks that test plans set each (but `source`) to a value
other than its default; it checks that every value of each `Literal`
(`typing.get_args`) appears in a test plan; and every test plan converts both
ways. So a field or a value added to one and not the other fails: one only in
the proto can't be set by a test plan, and one only in Python, set by a test
plan, doesn't survive the round trip. `cell.py` already works this way: frozen
`Shape` and `Pin`, and `Cell.proto()`.

### Generator, validator, compiler

```python
# generating.py
def generate(
    tech: Tech,
    picture: str,
    devices: Mapping[str, circuit_pb2.Mosfet],
    ports: Sequence[str],
) -> RowsPlan:
    """The rows engine's plan of `picture`: its rows, turned the first of
    `orientations` (up to 256) whose channels' tracks can be ordered; as
    twins, lost nets that the rows map only to each other; the crossings
    in name order, the first name rising, one pin each, on four tracks;
    the columns in today's placing order; and each channel's tracks in
    Commit a260efb2c's order, cut into bands where the ranks change."""

# validating.py
def validate(
    tech: Tech,
    plan: RowsPlan,
    devices: Mapping[str, circuit_pb2.Mosfet],
    ports: Sequence[str],
) -> list[Problem]:
    """Every problem of `plan` with these devices and ports on this PDK, by
    stage: the rows, then the twins and crossings, then the columns, then
    the channels; a stage runs only if those before it have none."""

# drawing.py
def draw(
    tech: Tech,
    plan: RowsPlan,
    devices: Mapping[str, circuit_pb2.Mosfet],
    ports: Sequence[str],
) -> DrawnRows:
    """Draws `plan`. Raises PlanError if it doesn't validate, and
    RowsError, after the row's source, if a row is too far from its tap,
    which shows only once the rows are stacked."""
```

Validation needs `tech` because which side of the axis a terminal is on, and
whose straps meet in a channel, follow from the rows as built. So `validate` is
the first half of what `draw` does: it builds the rows, finds the segments,
places the columns and takes the tracks' extents, checking each stage before the
next. `draw` validates in the same pass and continues from it (packing,
crossings, stacking, wiring), so that validating costs it only the checks.

That still costs a picture something. `Layout.rows(picture)` builds and resolves
the way it draws twice, at the end of `generate`'s search and again in `draw`,
where today's `_draw` routes it once; `plan_rows` followed by `rows(plan)` does
the same. That is one more building and routing of the rows per picture, a part
of the 2 to 21 ms that a block's layout generator takes today
(decisions/layout_library.md), and as much more for each picture of the golden
gate and the random tests. 1b measures it; if it matters, `rows(picture)` can
hand the routes of `generate`'s last way to `draw` rather than resolve them
again, an internal shortcut that the golden gate checks draws the same. Measured
in 1b (best of five runs each): the rows engine is about 1.5 times as slow, 4.6
ms rather than 3.0 ms per picture over the rows golden test's 836 pictures (all
but its 16 faulty ones) (`generate` 1.8 ms of it), and `Layout.rows` 6.9 to 12.5
ms rather than 4.4 to 8.4 ms at the OTA's, StrongARM's and preamplifier's
parameters, 2.6 to 4.8 ms more per layout. Against the seconds that a layout's
DRC, LVS and extraction take, that doesn't matter, so 1b leaves the shortcut
out.

The generator and the library share the library's steps, so that the generator
decides from the geometry the library will draw:

```python
# routing.py
# The straps' ends, the split nets, each segment's places and terminals,
# and each channel's straps from below and above.
def segments(rows, built, image, rails) -> Segments: ...

# _columns, taking the order instead of sorting. `mates` is each
# segment's mirror image or twin, `centred` the segments that are their own
# image in a symmetric layout; `ports` say which segments need columns
# (`wanted_columns`), and the rows' count is the segments'.
def place_columns(
    tech, segments, order, ports, full, mates, twins, centred, routing
) -> dict[Seg, list[int]]: ...

# A channel's track extents: _intervals' (which the generator's tiers
# need, `Extents.own`), and those after _twin_tracks and _lost_tracks
# (`Extents.tracks`).
def channel_extents(
    tech, channel, segments, columns, mates, lost, twins, routing
) -> Extents: ...

def resolve(tech, rows, built, plan, image, ports, lost, routing) -> Routes: ...

# channels.py
def pack_tracks(
    bands, intervals, lower, upper, mates, routing
) -> PackedChannel: ...

# wiring.py
def wires(
    tech, placed, ends, split, channels, columns, routing, rails, twins
) -> list[Shape]: ...

# generating.py
# assign_tracks' ranks and rounds; the result read by index, then from the
# left, and cut into bands where the rank changes. Raises today's
# error, naming `channel` by the engine's numbering, if the straps can't
# be ordered (validating.check_straps); `pack_tracks` raises nothing, as a
# valid plan's order keeps the straps apart.
def order_tracks(
    channel, intervals, lower, upper, mates, routing, tiers
) -> tuple[tuple[Seg, ...], ...]: ...
```

The stages take plain data, so that a stage could be ported without calling back
into Python. Today three functions cross stage boundaries, and each becomes the
data it closes over, computed once in `resolve`: `mate` (`mirroring.mates`)
becomes `mates: Mapping[Seg, Seg]` (a segment not in it is its own image;
computed over every segment, the `X` tracks included); `centred` becomes
`centred: Collection[Seg]` (a frozenset); and `wiring.wires`' `seg`, which
`drawing` passes as `routes.seg`, a bound method over `Routes.split`, becomes
`split: Collection[str]` (`Routes.split`, a frozenset), with which `wires` calls
`mirroring.seg` itself. (`stacking`'s `pick` and `edge` are a private helper's
arguments within one stage, and stay.)

`assign_tracks` is gone: `pack_tracks(order_tracks(...))` is it, which
`channels_test` checks on its random channels with random tiers before it goes.
`MosRow.up` comes from `sd` when `planning.plan` makes the rows, and `routing`
no longer sets it. `Routes` is the result of `resolve`, and stays inside `draw`.

### `DrawnRows`

```python
@dataclass(frozen=True)
class DrawnRows:
    """The rows as drawn: what `Layout.rows` returns. Lengths in nm, in
    the rows' coordinates (the axis at x = 0)."""

    plan: RowsPlan  # the plan drawn: generated, edited or written
    bbox: Rect  # the extent of the rows' shapes: what Layout.rows returned
    # The x of each segment's "m3" columns' centres, from the left.
    columns: Mapping[Seg, tuple[int, ...]]
    # The segments whose columns span the cell's height: ports' pins (of a
    # port that crosses its image, the pinned side's) and ports' twins.
    # The others span only the channels and rails they join.
    full: frozenset[Seg]
    # The y of each segment's track's centre, by channel (from the top, as
    # in the plan) and segment: the tracks of the plan's channels' bands
    # only. A crossing's tracks, of any style, carry no one segment (each
    # of the four-track crossing's carries both nets, and each side of a
    # net meets two), and are left out; their y are in `channels`.
    tracks: Mapping[tuple[int, Seg], int]
    # By channel, from the top as in the plan: the y of its track indices,
    # bottom up, the crossings' too.
    channels: tuple[tuple[int, ...], ...]
    description: str  # what layout.describe() shows, as today
    shapes: tuple[Shape, ...]
    pins: tuple[Pin, ...]
    fingers: Mapping[str, int]  # drawn per device

    def column(self, net: str, part: Part = "") -> tuple[int, ...]:
        """`columns[Seg(net, part)]`. A KeyError if it has none; for a
        net split at the axis named whole, the KeyError says to name
        `net(L)` or `net(R)`."""
```

It replaces `drawing.Rows`, whose fields it keeps. The SKY130 resistor-load
preamplifier's `_pin_x`, which reads pins back out of the cell, becomes
`drawn.column("outn", "L")`, and a block that draws above the rows can tell from
`full` which columns reach the top.

### The Layout API

```python
class Layout:
    def plan_rows(self, picture: str) -> RowsPlan:
        """The rows engine's plan of `picture` for this schematic and PDK,
        to edit and draw with `rows`. Checks the picture's mirrored pairs
        first, as `rows` does."""

    def rows(self, picture: str | RowsPlan) -> DrawnRows:
        """Draws the schematic's transistors in rows, from a picture, as
        the rows engine plans it, or from a plan; returns what it drew. A
        cell has one."""
```

`rows` checks a picture's mirrored pairs against the schematic before it plans
and draws it, as today (`_check_pairs`, from 1b on the picture's rows,
`generating.picture_rows`, made from lines that `parse` has checked, with the
lines as their sources), so that a picture's errors keep their order and text. A
plan it draws first: `draw` validates it before anything else, so that the pair
check, which comes next, reads `images` only of rows that validation has checked
(as many devices on each side of the axis, each mirrored to one device). Then,
before it adds anything to the cell, `rows` checks the plan's pairs with
messages for a plan: each starts with the row's `source` and statement where a
picture's starts with `line {n}`, and says "the plan mirrors" where a picture's
says "the picture mirrors". `images` refuses a row whose halves differ in
length, with a `RowsError` after the row's source, rather than drop names. So a
plan whose pairs are wrong is drawn before that is found, which costs time only
for a plan with an error, and a row too far from its tap is reported before the
pairs. Its errors are `LayoutError`s, as now, with the block's name.

Block code may import only `ledare.layout.layout` of the layout packages (the
purity lint's `ALLOWED_MODULES`), not `ledare.layout.rows`. So `layout.py`
re-exports what a block needs to write or read a plan, as it re-exports `Cell`,
`Pin` and `Rect`: `DrawnRows` from 1b, and from 1c `RowsPlan`, `Taps`,
`Transistors`, `Twins`, `Crossing`, `Channel`, `Seg`, `segs`, `tracks`,
`PlanError`, `style_from_proto` and `pins_from_proto`. `Channel` is the plan's;
the library's packed channel is `channels.PackedChannel`, which blocks never
see. A block doesn't import `plan_pb2`: its parameter's enum is an `int` at run
time, which `style_from_proto` turns into the plan's `Literal`.

**(a) A picture**, as today. Two callers use the result, and read `.bbox`:
`rows_check_test`'s `_vias`, and `layout_test`'s
`test_rows_return_their_bbox_and_describe_themselves`, which compares it with
the cell's bbox.

```python
layout.rows(
    """
    tap vdd
    M3 | M4
    M1 M2 | M1 M2
    M2 M1 | M2 M1
    M5 M0 | M0 M5
    tap vss
    """
)
```

**(b) A generated plan, edited.** The preamplifier's inputs cross below its
outputs, next to the tap row's rail, which gives them its largest mismatch (0.58
of the tolerance, to vdd, on GF180MCU). To try the outputs there instead:

```python
plan = layout.plan_rows(PICTURE)
plan = plan.crossings_from_bottom("outn", "inn")
layout.rows(plan)
```

Nothing else is re-decided: the columns and track orders are the generator's for
this picture at these sizes, and the crossings are above channel 0's tracks
either way, so the edited plan is valid. With a name the plan doesn't have:

```text
preamp_layout.py:41: crossings_from_bottom("out", "inn"): out crosses
nothing; the plan's crossings are inn/inp and outn/outp
```

The edit is named by its method and arguments: the caller's frame gives its file
and line, but not the name of the variable it was called on.

**(c) A complete plan written by hand**, the inverter's, which draws what its
picture draws:

```python
layout.rows(
    RowsPlan(
        rows=(
            Taps("vdd"),
            Transistors(("MP",), sd="up"),
            Transistors(("MN",), sd="down"),
            Taps("vss"),
        ),
        twins=(),
        crossings=(),
        columns=segs("a vdd vss y"),
        channels=(
            tracks(),  # above vdd's taps
            tracks("y"),  # MP's drain
            tracks("a"),  # the gates
            tracks("y"),  # MN's drain
            tracks(),  # below vss's taps
        ),
    )
)
```

A plan of a symmetric picture, the OTA's as the generator makes it (the same on
both PDKs and at every size probed), each channel's tracks on one index from the
left:

```python
RowsPlan(
    rows=(
        Taps("vdd"),
        Transistors(("M3",), ("M4",), sd="up"),
        Transistors(("M1",), ("M2",), sd="up"),
        Transistors(("M5", "M6"), ("M6", "M5"), sd="down"),
        Taps("vss"),
    ),
    twins=(Twins("out", "x"),),
    crossings=(),
    # inp's and x's with them, from inn's and out's terminals
    columns=segs("inn out ibias vdd vss tail"),
    channels=(
        tracks(),
        tracks("x out"),
        tracks("tail x out"),
        tracks("inp ibias inn"),
        tracks("tail ibias"),
        tracks(),
    ),
)
```

### Validation

Validation runs when a plan is drawn, before anything else, and reports every
problem of the first stage that has any: the rows; then the twins and crossings;
then the columns; then the channels. Each message names the statement and, if it
has a `source`, where it was written; says what is wrong and what would be
valid; and the error ends with the plan as `RowsPlan.describe` lists it. A
picture's errors come from the generator, with today's text (see
[Modules](#modules)), and the plans it makes validate (`generating_test` checks
it), so these messages are for plans edited or written in code. A sweep variant
whose plan fails shows the message as its layout error.

| Stage | Rule | Example |
| -- | -- | -- |
| rows | `len(rows) + 1` channels | `inverter_layout.py:24: RowsPlan(...): 5 channels for 5 rows; a plan has one above each row and one below the last, 6` |
| rows | at least one row of transistors | `RowsPlan(...): no row has transistors; list the schematic's MOSFETs in rows` |
| rows | a transistor row names at least one device, and a mirrored row as many on each side | `ota_layout.py:31: Transistors((), sd="up"): the row names no transistors; name at least one, or leave the row out` |
| rows | every name is a core MOSFET of the schematic, and a row's are all NMOS or all PMOS | `preamp_layout.py:30: Transistors(("M1", "M3"), sd="up"): M1 is NMOS and M3 PMOS; a row's transistors are all NMOS or all PMOS, so give them rows of their own` |
| rows | a device's fingers split evenly between its places | `preamp_layout.py:31: Transistors(("M5", "M0"), ("M0", "M5"), sd="down"): M5 has 3 fingers, which can't be split evenly between its 2 places in the plan; as its own image in a mirrored row, it has an even number of places there, so give it an even number of fingers, or a third place in a row without an axis` |
| rows | mirrored devices are of one size and mirrored to one device | `ota_layout.py:30: Transistors(("M1",), ("M2",), sd="up"): M1 and M2 are mirror images but differ in size (2 and 4 fingers); mirrored places hold devices of one size, or one device on the axis` (a picture: `M1 and M2 are mirror images but differ in size`, as today) |
| rows | a tap row is the bulk of NMOS or PMOS rows, and a well's taps have a PMOS row in their well | `Taps("vcc"): vcc is the bulk of no transistor in the rows; theirs are vdd (PMOS) and vss (NMOS)` |
| rows | a row's transistors share a bulk net | `preamp_layout.py:28: Transistors(("M3", "M4"), sd="up"): M3's bulk is vdd and M4's is x; a row's transistors share a bulk net, so give M4 a row of its own` (a picture: `line 3: the transistors of a row must share a bulk net, not vdd, x`, as today) |
| rows | the rows of a well share a bulk net, with its taps, and so do the rows outside wells, which are all on the substrate | `ota_layout.py:29: Transistors(("M3",), ("M4",), sd="up"): the rows in a well share a bulk net, and this row's is x where the others' in its well are vdd; put a row that isn't in a well between them` |
| rows | a tap row of each transistor row's bulk reaches it: for an NMOS row, one outside wells with no well between them; for a PMOS row, one in its well | `ota_layout.py:31: Transistors(("M5", "M6"), ("M6", "M5"), sd="down"): no Taps("vss") row reaches these NMOS transistors' bulk without crossing a well; add Taps("vss") with no row in a well between it and this row` |
| rows | every port is on a transistor or tap of the rows; checked only once the bulks and taps are as they must be, as today, since a port that is only a bulk net without its tap row is the missing tap. Through `Layout`, which passes only the ports on the rows' devices and taps, it can't fail once they are; `draw` called directly can | `RowsPlan(...): port ibias is not on any transistor or tap in the rows; a port must be a source, drain or gate of the rows' transistors, or a tap row's net` (a picture: `port ibias is not on any transistor or tap in the rows`, as today) |
| twins | each is two nets without an image, each in one pair | `ota_layout.py:34: Twins("x", "inp"): inp has an image, inn, so it can't be a twin; the nets without an image here are out and x` |
| crossings | each pair is two split nets, each other's image | `strongarm_layout.py:40: Crossing("outn", "inp", style="four_tracks", pins="one"): inp isn't outn's image; outn's image is outp` |
| crossings | every pair of split images crosses once | `RowsPlan(...): outn and outp have terminals on both sides of the axis, so they cross it, but no crossing names them; add Crossing("outn", "outp", style="four_tracks", pins="one")` |
| columns | each names a segment of the rows, split nets by side | `columns[0] inn: inn is split at the axis (it has terminals on both sides); name inn(L) and inn(R)` |
| columns | each segment that needs a column is placed once, by itself or its image or twin (which of them is listed is a choice; see `plan.proto`) | `RowsPlan(...): outn(R) is in the channels below "M9 \| M10" and below "M3 \| M4" but has no column, nor has its image outp(L); add one of them to the columns` |
| columns | no column for a segment that needs none | `columns[4] t: t is in one place (the channel below "M1 \| M2") and isn't a port, so it has no column; leave it out` (the tests' `PAIR`, with `t` added to its columns) |
| channels | each lists exactly the segments with tracks in it | `channels[3] (below "M1 \| M2"): inp has straps here but isn't listed; this channel's tracks are ibias, inn, inp` |
| channels | a segment and its image or twin whose tracks don't overlap are in one band (see `plan.proto`) | `channels[2] (below "M3 \| M4"): out and x are twins whose tracks don't overlap here, so they must share an index, but out is in bands[0] and x in bands[1]; list them in one band` |
| channels | the order respects the straps, an image or twin that shares its mate's index counting where the first of the two is listed | `strongarm_layout.py:52: channels[3] (below "M9 \| M10"): M1.d's strap from "M3 \| M4" below, at x = -0.82 um, meets vdd's from "M9 \| M10" above, at x = -0.70 um, so M1.d's track must be below vdd's; list M1.d before vdd` |
| channels | the straps can be ordered at all | `channels[3] (below "M9 \| M10"): the straps of x and tail cross each other's tracks whichever way they are ordered; turn "M9 \| M10" or "M3 \| M4" the other way, or reorder the rows` |

A twin whose track in a channel comes only from its column (its twin has
terminals there, it has none) gets one only where the image of its twin's track
reaches its column, which depends on the sizes; it may be listed where it gets
none, and its entry is then skipped.

The library accepts any two nets without an image as twins; the generator pairs
those that the rows map only to each other. So a plan may pair two nets of a
larger group, which the generator doesn't (the rows engine's decisions, deleted
with it in commit 6e86266a7: "which two pair is arbitrary"), and measure it.

### Tests

- **The golden gate** (commit ca115fbd8, `t3code/layout-golden`): hashes of the
  shapes and pins of every block on every PDK in its parameters, of size
  variants, of every picture the layout tests draw and of random pictures, with
  their descriptions and errors. Each MR of step 1 shows them unchanged.
- **`plan_test`**: plans with every field and enum value round-trip through the
  proto and its text format, and so do invalid ones, such as a row with an empty
  `left`; each test plan's message is pinned as text, and every field's and enum
  value's number, by which the binary form names them; `from_proto` refuses
  unspecified and unknown values of every enum field the descriptor has, unknown
  fields in every message type, and rows without a kind, and `to_proto`
  `right=()`; the walks of the descriptor, the dataclasses and the `Literal`s
  above; `style_from_proto` and `pins_from_proto` for every value, the
  unspecified one and an unknown one; `segs`, `tracks` (its bands) and
  `Seg.parse`; `describe`'s listing of the test plans, and each one's listing
  evaluated back to the plan; `source`: a statement built in the test, directly
  or through `tracks`, gets the test's line, an edit the edit's, and
  `from_proto` leaves none (that `generate` leaves none but the rows' picture
  lines is `generating_test`'s, which has the PDKs); each edit, and each edit's
  error; `PlanError.invalid`'s rendering of a problem at every kind of path.
- **`generating_test`**: the plans of `testing`'s pictures (the inverter's
  above, `MIRROR_LOAD`'s, the OTA's load and pair over a tail split across the
  axis, and the quad's; `TURNED` on a later way, `STUCK` an error; the OTA's
  plan above is a probe's, as the rows package has no OTA); from 1c,
  `validate(generate(p))` is empty for every test and random picture;
  `draw(from_proto(to_proto(generate(p))))` draws what `draw(generate(p))`
  draws, the same shapes, pins and description, and a row too far from its tap
  is the same error but for its line, which a stored plan doesn't have (so it
  can't equal the golden, which pins the line).
- **`channels_test`**: `pack_tracks(order_tracks(...))` equals `assign_tracks`
  on its random channels with random tiers, in the MR that removes
  `assign_tracks` (a copy of which `channels_test` keeps); then `pack_tracks`'
  rules directly: bands, overlap, straps, images and twins sharing an index, a
  track listed between an image and its mate that overlaps the later one or
  whose straps from above meet the later one's from below (above both), a twin
  without a track.
- **`validating_test`**: a plan for each rule, with the whole message.
- **`plans_test`** (1c): plans that validate but that the generator doesn't
  make, drawn and checked against the library's rules. 1c hands such plans to
  blocks, and `place_columns`, `_twin_tracks` and `_lost_tracks` have only run
  on the generator's choices; the golden gate and `generating_test` draw only
  generated plans, and `channels_test` checks only the packing. From the test
  pictures and random pictures (`routing_test`'s kind), the plan of each way of
  turning that routes, not only the first (through `testing`, which runs the
  generator's steps for a given way), mutated at random: the columns' placing
  order permuted, the other segment of a pair listed, the crossings reordered
  and the other net of a pair rising, the lost nets paired as twins otherwise,
  and each channel's tracks in another order that respects the straps, cut into
  other bands that keep together a segment and its image or twin whose tracks
  don't overlap. Each plan that validates is drawn, and its drawing keeps
  `routing_test`'s column rules (mirror images' and twins' columns at x and -x,
  on the side of their terminals, each side of a split net on its side),
  connects each net and only it (`connectivity.check`, as `rows_test` checks the
  test pictures), passes the tap checks, and agrees with its `DrawnRows`. For
  each that doesn't validate, `validate` returns problems and `draw` raises
  `PlanError`, never another exception.
- **`drawing_test`**: `DrawnRows.columns` of the segments in `full` that are
  ports' are the pins' centres (of a port that crosses its image, the pinned
  side's only), `tracks` the centres of the `m2` tracks of the plan's segments
  (a crossing's are not in it), `bbox` today's.
- **`layout_test`**: `rows(picture)` and `rows(plan_rows(picture))` give one
  cell; the inverter's plan above gives its picture's cell; a plan that mirrors
  an undeclared pair fails with a plan's wording (the row's `source`, "the plan
  mirrors"); a plan whose mirrored row has halves of different lengths fails
  validation's rule, not the pair check.

### Step 1c as built

Step 1c (commit c711b84be) is as above, but for these, each recorded in
decisions/rows.md until commit 6e86266a7 deleted them with the rows engine
("Blocks draw plans", "A plan is validated before anything is drawn", "Plans
that the generator doesn't make are drawn at random in the tests"):

- **Three more rules.** Mirror images have as many fingers per place, which
  `planning` refuses for a picture but the table above left out; a row's `sd`
  and a crossing's `style` and `pins` are within their `Literal`s (only code
  that ty doesn't check can break them, and `draw` would read them as "down" and
  as no pins); a channel lists no segment twice and no empty band.
- **Order within a stage.** Validation reports the problems of the first stage
  that has any, as above, but not all of them: a few checks wait within their
  stage for others whose rules they assume. In the rows, the taps and bulks are
  checked only once every row names devices, a mirrored row as many on each
  side, all core MOSFETs of the schematic, a row's of one polarity; then the tap
  rows' nets; once those are right, the well taps' wells and each row's bulk
  net; once those are, the bodies' nets; once those agree, the taps' reach; and
  once the taps are as they must be, the ports. In the channels, a channel's
  bands are checked only once it lists exactly its tracks (a track that isn't
  listed is in no band), and its order against the straps only once its bands
  are right (the order is of the units that the bands make); each channel is
  checked whatever the others' problems.
- **Two messages worded otherwise**, in the table above: a tap row is to be
  added "with no row in a well between it and this row" (a well tap row is a
  well too, not only a PMOS row), and straps that can't be ordered name both
  rows beside the channel to turn.
- **How `draw` continues from validation.** `validating.checked` gives the rows
  planned, built and routed as far as `routing.place` routes them (`Placed`: the
  segments, twins, mates, pins, columns and tracks' extents), checking the plan
  between the steps, and `draw` packs the tracks from there (`routing.routed`).
  So `draw` runs validation's steps, not `resolve`, which is
  `routed(place(...))` and which only the tests' routing (`testing.Picture`)
  calls. Validation runs `place`'s first steps itself (the segments, then the
  twins and mates) and its last, `routing.place_segments` (the pins, the columns
  and the tracks' extents), which `place` ends with too, and `plans_test` checks
  that validation's steps give what `place` gives. `channels.listed_units` makes
  a plan's bands units for `pack_tracks` and the validator alike. Validating
  costs `draw` 0.17 ms of its 2.97 ms per picture.
- **More names for blocks.** layout.py also re-exports the choices' types (`Sd`,
  `Style`, `Pins`), a segment's side (`Part`) and `Row`, so that a block's
  helpers can name what they take and return.
- **The tests' twins and crossings.** `generating.plan_way`, and
  `testing.Picture.plan`, take twins and crossings other than the generator's
  and give the generator's columns and tracks for them, so that `plans_test` can
  pair lost nets otherwise; `testing.Picture.placed` gives a plan's tracks'
  extents, for its random track orders. `plans_test` also changes generated
  plans in ways that may break a rule: each must be a `PlanError`, a valid
  drawing, or a row too far from its tap, never another exception.
- **The ways that `plans_test` plans.** Rather than the plan of each way of
  turning that routes, it tries the first four ways of each picture and plans
  those of them that route: a picture of n rows of transistors has 2^n ways, and
  four keep the test to about 12 s.
- **Smaller.** `Layout.rows` refuses a second set of rows with "rows draws one
  set of rows per cell, at the origin; put every row in one picture or plan" (no
  golden file pins it); plan.py's `pictured` and `channel_name` are public, for
  the validator's messages; CLAUDE.md's note on writing a layout still calls the
  rows' description the plan, as it is the coding agents' instructions, which
  are the user's to change (layout.md, writing_a_block.md, layout.py and
  golden.proto call it the description).

## The first options

The library's vocabulary grows by choices that a block makes. Each comes in two
MRs: the choice, which nothing uses, with the golden hashes unchanged; then a
block that chooses it, through its parameters. The generator keeps its choices,
so a new choice reaches only the blocks that choose it. Making one the
generator's default would change every block drawn from a picture with that
feature, and their golden hashes, which is what fixing each case in the engine
did (see [Rejected](#rejected)); if measurements across blocks ever argue for
it, that is a decision of its own, recorded in decisions/rows.md with them.

**The two-track crossing.** `Style.TWO_TRACKS` (`"two_tracks"`): each net of the
pair crosses the axis on one `m2` track of its own, from its left column to its
right one. That is how the engine crossed before commit 5b31c8137, but not
where: then each net's crossing track (its `(net, "X")` segment) was packed with
channel 0's other tracks by their left ends, so which net went lower, and what
was beside them, followed the columns' x. `TWO_TRACKS` places them as today's
crossings are placed, above channel 0's other tracks and the pairs one above the
other, the rising net's track below the falling net's; the columns of the pair
keep `Dimensions.axis` from the axis, as other mirror images' do, rather than
`Dimensions.twist`.

The two tracks are at different distances from what is below, so the pair isn't
a mirror image there: before commit 5b31c8137, the StrongARM's outputs had up to
16 % different capacitances to vdd and vss. It saves two tracks per pair: the
four-track crossing costs each StrongARM output 1.0 fF (GF180MCU) and 0.7 fF
(SKY130) more than the crossing before commit 5b31c8137, and makes its decisions
7 to 10 % and 4 to 7 % slower. Those figures are of the old placement; MR 2's
cases and step 4's sweep measure the new one. `rows_check_test` gets a latch
with it, its symmetry recorded as `asymmetric` with the reason.

A block can choose it within its declared electrical contract. With unrestricted
`ParasiticSymmetry()` the StrongARM fails two output-to-supply capacitance
comparisons, as the original sweep records. Structural `Symmetric` pairs no
longer imply electrical equality: commit 19655312d separates those requirements.
Step 4 now refines the StrongARM's electrical contract and records its choice
below, leaving the ordinary symmetry test in `bazel test //...`;
`known_asymmetries` remains for layouts to fix.

The decisions of 2026-10-15 named the crossing that the engine drew before
commit 5b31c8137. `TWO_TRACKS` keeps its shape, one track per net, and changes
where the tracks go, for three reasons:

- **A plan states what the old placement left to the columns' x.** Which net
  crosses lower is `rising`, and which pair is lower is the order of
  `crossings`. No plan can state "whichever the packing puts lower". Listing the
  nets' `(net, "X")` tracks in channel 0's bands would state it, but twice, in
  the bands and in `rising`, which validation would then have to keep in
  agreement.
- **A sweep compares one thing.** `FOUR_TRACKS` against `TWO_TRACKS` compares
  the crossings' shapes, with channel 0's other tracks packed as they are. With
  the old placement, it would also compare another packing of channel 0.
- **The library keeps one place for crossings.** `crossing.twists` puts them
  above channel 0's other tracks; the old placement would need `pack_tracks` to
  take crossing tracks as well, and rules for a plan with pairs crossing in both
  places.

What it gives up: before commit 5b31c8137 a crossing net's track could share an
index with channel 0's other tracks, where `TWO_TRACKS` always takes two indices
above them, so channel 0 may be up to two pitches taller. If a block's
measurements ask for the old placement, it can come as a choice of its own,
written as the `(net, "X")` tracks in channel 0's bands.

**Pins on both sides.** `Pins.BOTH` (`"both"`): both columns of each net of the
pair span the cell's height and are pins, as before commit b2553ac84. Measured
before commit b2553ac84, when the pairs' crossings were nested rather than one
above the other: on the preamplifier on GF180MCU, the second pin was 1.45 fF of
each output's 10.5 fF of wiring, and the bandwidth 398 MHz rather than 404. But
a parent can reach the net on either side, and each side reaches a pin of its
own without passing through the crossing, whose `m3` makes the two nets'
resistances to one pin differ by 0.78 ohms on GF180MCU (0.46 of the tolerance in
the preamplifier). change 3's cases and step 5's sweep measure it again with
today's crossings; `rows_check_test` gets a quad with it.

Pins on the other side, the rising net's right column and the falling net's
left, which "A net that crosses the axis has one pin" (the rows engine's
decision, deleted with it in commit 6e86266a7) measured as a near-tie (9.4 fF
rather than 9.1 on GF180MCU, 12.2 rather than 12.3 on SKY130), would be a third
`Pins` value, when a block needs it.

In the vocabulary:

```python
plan = layout.plan_rows(PICTURE)
plan = plan.crossing("outn", style="two_tracks")  # or pins="both"
layout.rows(plan)
```

A block offers the choice in its parameters with the plan's enum, so that a
sweep names it as the plan does. For the StrongARM:

```proto
import "ledare/layout/rows/plan.proto";

message StrongArmParameters {
  ...
  // How the latch's outputs cross; unset: as the rows engine plans it.
  ledare.RowsPlan.Crossing.Style outputs_crossing = 9;
}
```

```python
from ledare.layout.layout import Layout, layout, style_from_proto


@layout(schematic=strongarm)
def strongarm_layout(p: StrongArmParameters, layout: Layout) -> None:
    plan = layout.plan_rows(PICTURE)
    if p.HasField("outputs_crossing"):
        plan = plan.crossing("outn", style=style_from_proto(p.outputs_crossing))
    layout.rows(plan)
```

```textproto
variants { name: "four" }
variants { name: "two" parameters: "outputs_crossing: TWO_TRACKS" }
```

The sweep's table then compares the two in size, DRC, LVS, symmetry and every
measurement of the spec. A parameter like this changes the layout and not the
circuit, which decisions/layout_library.md's "A module has one layout" didn't
allow for. A module's name is its circuit's hash, so both crossings make cells
of one name, and a GDS has one cell per name: two instances of one circuit with
different crossings in one parent must stay an error. Before the
hierarchy-scoped check, `Layout.instance` checked that across the whole process:
its `_block_cells` retained every block cell the process had placed, by PDK and
module name. A sweep's workers check several variants each, one after another,
so a worker could refuse a variant because an earlier variant had chosen another
layout of the same circuit. Tests that laid out independent parents had the same
problem.

Step 4's hierarchy check is built. `Layout.instance` reads the child's layout
from its generator's cache, and `finish` checks the whole hierarchy with
`Cell.cells`, reporting different cells of one name as a `LayoutError` before
checking connections. Equal direct children share a cell object without changing
frozen descendants or generator caches. Independent hierarchies can choose
different layouts in one process; conflicting layouts within one hierarchy,
including nested blocks, still fail. sweep.py and sweeps.md now describe worker
reuse: only `--jobs=1` gives each variant its own process. This closes
Deferred's "options for a block's layout that don't change its circuit" in
decisions.md. The intentional-asymmetry part of step 4 is recorded below.
*Rejected:* a worker process per variant (`max_tasks_per_child=1` raises
`ValueError` with the fork context that sweep.py uses, so it needs spawn or a
pool per variant, and tests would still fail); cells named after their layout as
well, which "A module has one layout" rejects, as they would no longer pair with
subcircuits by name in LVS.

### Intentional asymmetry as built

The StrongARM uses the named capacitance exceptions added to commit 19655312d's
`ParasiticSymmetry`: `exclude_capacitances=(("outp", "vdd"), ("outp", "vss"))`.
This removes exactly the outputs' two equality comparisons to `vdd` and `vss`;
every other capacitance and resistance comparison, including coupling to new
nets, remains. Exclusions refine one declaration only; another requirement can
restore a comparison, and the matched groups' independent requirements still
apply. Structural pairs and geometric matching are unchanged. The contract is
the same for both crossing styles and both PDKs. A small block test checks these
exceptions, and framework tests cover the exclusion API's validation,
canonicalization and composition. The earlier inclusion-list audit and
extraction-domain guard are no longer needed.

The ordinary Spec retains its decision, delay, energy, Monte Carlo, gradient and
systematic-offset checks, including the provisional ±1.5 mV threshold endpoint
and 125 µV half-width guards. Both styles on both PDKs pass those checks, DRC,
LVS and the retained mirror comparisons. Numerical refinement keeps explicit
cases for both styles. The README preserves raw capacitance differences,
cancellation diagnostics and the limits of the input-history coverage; these
regression guards are not an ADC allocation.

GF180 adopts `TWO_TRACKS`: 6.4 % less area, 6.1 % faster worst decisions, lower
energy and a smaller worst systematic-offset bracket. SKY130 keeps
`FOUR_TRACKS`: two tracks save only 2.9 % area and worsen delay, energy and the
offset bracket. The rows engine's default remains four tracks. The StrongARM's
README and decisions/blocks.md record the evidence and rationale. Named
exceptions extend the existing intent API; no fitted capacitance budget, global
tolerance relaxation or disabled symmetry test is introduced.

### Pins as built

Commit 2a727628a is steps 3 and 5 of the table below, changed: `Pins.BOTH` as
designed, and a second choice, how far each port's pins reach, which the
stress-test blocks asked for (layout_coverage.md, "Pins": seven findings, among
them the StrongARM's commit 09d0bf6fe, the fast OTA's commit 519cf51f0 and the
double tail's commit 7d00ab13a; and the folded cascode's commit e3aa89cb5 and
commit e3aa89cb5, which layout_coverage.md doesn't count yet), with the intent
that it must keep. It is the first technique with all four things that
concepts.md asks of one ("Where layout is going"):

- **The statement.** `Port(net, reach=...)` in a new field of the plan,
  `RowsPlan.ports`, each port of the rows once: `"full"`, over the cell's
  height, as the engine has always drawn every pin; `"top"`, from the lowest
  place that the column joins up to the cell's top edge; `"bottom"`, from the
  highest down to its bottom. The generator states `"full"` for every port, so
  every generated plan draws as before, and every golden hash was unchanged.
  `Crossing.pins="both"` makes both columns of each net of a pair pins, each
  reaching as its port's `Port` says. Edits: `plan.port("outp", reach="top")`,
  and `crossing(..., pins="both")` as designed; `reach_from_proto` for a block's
  parameter.
- **The intent.** Where a parent joins a port is the schematic's, on the port:
  `out("outp", edge="top")` (`Port.edge` in circuit.proto). A port without an
  edge may be joined anywhere along the cell's height. Validation refuses a
  reach that doesn't keep the edge, naming both: a pin that reaches only the top
  keeps only `edge="top"`, `"bottom"` only `edge="bottom"`, and `"full"` any.
  decisions/layout_library.md says why the schematic ("Where a parent joins a
  port is the schematic's").
- **The rule.** A pin's column spans its places and on to its edge, so columns
  placed after it may take its x beyond its places (above its inputs' pins
  reaching the bottom, the StrongARM's internal nodes' columns took the inputs'
  x, and on SKY130 the tail's and the supplies' columns, placed after them,
  followed them inwards, so that the cell became 18 % narrower); a twin's column
  reaches as its twin port's pin does, as their columns are mirror images, and
  mirror images or twins that are both ports must reach alike. The generator's
  order of the columns still ranks every port as spanning every row, so that a
  plan whose reaches are edited places its columns in the generator's order.
- **The check.** `finish` checks, from the drawn cell, that each port with an
  edge has a pin that reaches it, whoever drew the pin, and that the rows' pins
  are what their plan states (`ledare/layout/pinning.py`): over the rows'
  height, or reaching their edge and ending exactly where the column's last cut
  to the metal below has its pad (a twin's cuts, on the mirrored column, count
  too), and on the sides that each crossing pins. `plans_test` draws its random
  plans with random reaches and pins, and checks each with it; `pinning_test`
  breaks each rule.
- **What rewards it.** The extraction: a pin beyond the places its column joins
  is wiring capacitance that the post-layout spec sees. The StrongARM offers the
  choices in its parameters, and a sweep compared them (its README, "Pins"); the
  edges it declares bound them.

`rows_check_test` checks, with DRC, LVS and the symmetry test, a quad whose
inputs reach the bottom and whose outputs the top with pins on both sides, a
latch with pins on both sides, a five-transistor OTA whose output and its twin
reach the top, and a chain of two inverters whose pins reach their edges, joined
by `connect` where they overlap.

The preamplifier, which step 5 named, doesn't choose yet. The StrongARM does:
finding commit 09d0bf6fe measured on its outputs what a pin over the whole cell
costs, and its README says where a SAR ADC joins its ports (the DAC its inputs
below it, the SAR logic its outputs and clock above). The preamplifier can offer
the same parameters when a block that places it says where it joins them.

## Steps

Each MR records any decision that it makes in decisions/.

| MR | What | Changes what is drawn |
| -- | -- | -- |
| (merged) | commit a260efb2c: tiered tracks ranked | as commit a260efb2c says |
| (merged, commit ca115fbd8) | `t3code/layout-golden`: golden hashes | no |
| 1a (merged, commit a47703430) | `plan.proto`, `plan.py`: types, conversion (with `style_from_proto` and `pins_from_proto`), `describe` (the emitter), edits; `RowsError` moved there, `Problem`, `PlanError`; `plan_test`. Nothing uses them | no |
| 1b (merged, commit d424bbe74) | the split: `generating.py`; `planning`, `routing`, `channels`, `crossing`, `wiring` and `drawing` on the plan, their stages on plain data; `channels.Channel` renamed `PackedChannel`; `validating.py` with the checks that the generator raises on a picture (bulks and taps, ports, the cycles message), with today's text; `draw(plan) -> DrawnRows`; `Layout.rows(picture)` returns `DrawnRows`, which `layout.py` re-exports, and `_vias` and `layout_test`'s bbox test read `.bbox`; `testing.py` on the stages; `assign_tracks` replaced by `order_tracks` and `pack_tracks` | no (the golden gate) |
| 1c (merged, commit c711b84be) | `validate`, every rule as `Problem`s; `Layout.plan_rows`, `Layout.rows(plan)`, with the plan's pair check; `layout.py` re-exports the plan's types and helpers for block code; layout.md's section on plans, with the library's rules as the contract; `validating_test`, `plans_test` (see [Step 1c as built](#step-1c-as-built)) | no (the golden gate) |
| Built | 2. `Style.TWO_TRACKS`, unused by parameter files; `rows_check_test` cases and a style check from the cell | no existing layout changes |
| 3 (commit 2a727628a) | `Pins.BOTH`, and `Port`'s reach, unused; ports' `edge` in the schematic, which validation keeps a reach to; `pinning`'s checks in `finish`; `rows_check_test` cases (see [Pins as built](#pins-as-built)) | no (the golden gate) |
| 4 (built) | The StrongARM's `outputs_crossing` parameter and sweeps; the one-layout-per-hierarchy check; explicit electrical intents accepting unequal output-to-supply capacitances while retaining other checks. GF180 adopts `TWO_TRACKS`, SKY130 keeps `FOUR_TRACKS` (see [Intentional asymmetry as built](#intentional-asymmetry-as-built)) | the StrongARM on GF180 |
| 5 (commit 2a727628a) | the StrongARM, rather than the preamplifier, declares its ports' edges and chooses its pins' reach and its outputs' pins in its parameters, and a sweep compares them; its README and decisions/blocks.md record what it measured | the StrongARM, which adopts what the sweep favours |
| 6 (built) | the SKY130 resistor-load preamplifier on `DrawnRows`, with its schematic and extracted spec checks passing (see [Step 6 as built](#step-6-as-built)) | a new block |

Step 1 is 1a to 1c: plans become usable in 1c, which is why validation comes
with them. Each option is added unused (2, 3), then chosen by a block (4, 5):
`TWO_TRACKS` by the StrongARM, whose outputs it was measured on, and `BOTH`,
with the pins' reach, by the StrongARM too (see
[Pins as built](#pins-as-built)). 2 and 3 can go in either order after 1c, and
each of 4 and 5 after its option.

## Step 6 as built

[`resistor_preamp`](../../../blocks/resistor_preamp) implements the SKY130
resistor-load circuit. An input-pair replica biases its tail at the low input
common mode; two longer parallel strips per load reduce hot-corner resistor
mismatch. It retains the existing preamp's SKY130 gain, bandwidth, load,
common-mode, current-ratio, offset, and recovery limits. Both schematic and
extracted checks pass all 45 PVT conditions and 50 mismatch samples at each of
15 corner/temperature conditions. The README records the measured margins,
provisional current/area budgets, and model-coverage limits.

Its layout places and routes the resistor arrays from `DrawnRows.bbox`,
`column`, and `reach`. Supply columns stand outside the reported bounds; `vdd`
needs no reserved column in the rows plan for this block. The input quad uses a
clear-column group, the tail occupies two rows, and output columns reach upwards
and continue to the complete cell's top edge. A parent connection test checks
that each extended output is one continuous pin. DRC, LVS, electrical symmetry,
and MOS gradients pass. The measured input quad metal-overlap shortfall remains
explicit; resistor matching rules and resistor spatial-gradient simulation
remain unsupported.

Step 6 adds no rows-engine rule or API. This completes the numbered steps; the
tooling and directions under "Later" remain deferred.

## Partial-plan completion as built

The original "Later" item is implemented by the groups proposal's first step
(commit 94bea01b8). Blocks write Python row items, with a row's turning open or
stated by `row(..., sd="up")` or `sd="down"`. `Layout.plan_rows(*items)` returns
the completed plan, and `Layout.rows(*items)` draws it; `generating.complete`
keeps stated turnings and decides the remaining choices, including columns and
track orders. This is how a block turns a row and gets routing for that turning.
Editing a completed plan with `with_row` still changes only that statement: it
does not complete the plan again. layout.md's "Completing a partial plan" and
decisions/rows.md's "Blocks write their rows in Python" described it, until
commit 6e86266a7 deleted them with the rows engine.

## Later

**The ejection tooling** of this proposal's first version, but for its emitter,
which step 1 has (`describe`): `:<block>_eject` to replace a block's picture
with a plan's listing, `--diff` to show what the generator would decide instead,
and a builder that records each statement's line. Step 1 has less: a listing to
copy into a block by hand; plans written in code carry their lines (`source`);
and edits are short. What would bring the tooling back: blocks that write most
of a plan by hand, where a target that writes a `*_layout.py`'s plan beats
writing it from `describe`'s listing; a solver's stored plan to adopt into a
block; or blocks whose plans drift from the generator's without anyone noticing,
which `--diff` in a sweep column would show.

**Rust.** Decided and deferred; see decisions/layout_library.md, "The layout
engine stays in Python until its model holds". The engine is designed in Python
now. Its geometric core (`tech`, `geometry`, `primitives`, `mos`, the rows
engine, `connectivity`, with `cell`'s `Shape` and `Pin`, which they return)
moves to Rust behind PyO3 when the plan model has held through three or four new
blocks without its concepts changing, or when enumerating and scoring plans
starts, or when the engine's bugs keep being of the kind types catch, by a
mechanical port gated by the golden hashes, with the Python engine as the
reference. Step 1 keeps the stages functions of plain data (no closures between
them: `mate`, `centred` and `wires`' `seg` become the data they close over), the
plan's proto free of anything that only Python has, and the validator's results
plain data (`Problem`: a path into the plan and two strings, which Python
renders with the statement and its `source`), so that the port stays mechanical.

**Directions**, not designed now:

- a scorecard of each layout's measures: size, tracks, the symmetry test's worst
  ratio, each net's wiring capacitance;
- enumerating a picture's plan alternatives (turnings, crossing orders and
  styles, column orders) and keeping their Pareto front on the scorecard;
- weights for the scorecard from the spec's sensitivities to each net's
  parasitics;
- a model of process gradients, so that matching can be measured, not only
  symmetry;
- a solver that writes plans, stored as protos;
- intent declared in the schematic, as `Symmetric` and `Mirrored` in `intents=`
  and, from commit 2a727628a, the edges where a parent joins ports already are
  (which nets must be short, which must stay apart), which doesn't depend on the
  engine.

**Stress-test blocks** are being built with the engine frozen: a folded-cascode
OTA, a double-tail comparator, a mirror bank, and OTA and StrongARM variants.
What their layouts need decides which options come after the first two.

**Groups of rows.** [groups.md](../groups.md) proposes a unit above the row, a
group of rows to which guard rings, wells as wide as their rows, dummies and
named patterns attach, starting with rows written in Python as a partial plan,
which the generator completes (the completion of partial plans above).

## Rejected

**Overrides with a re-solve** (`plan.column("out", x=...)`, the engine
re-deciding everything else around what is pinned). Each override would only
make sense relative to the engine's other decisions around it, and the engine
would have to keep its behaviour fixed around every override that any block
uses: versioning by another name. Overrides that state relations ("`out` at the
image of `x`") become a constraint language that the engine has to solve
forever. Edits here change data, and nothing is re-solved.

**Engine versions per block** (`layout.rows(picture, engine=3)`). Every version
stays as long as a block uses it, and every DRC fix and new PDK has to reach
each one. The tests multiply by versions, and each version is still a black box.

**A fixed set of hints on `rows()`** (`pins=`, `track_order=`, `crossing=`).
Each is a new keyword, meaningful only relative to the engine's other choices.
They don't compose, and the set grows by one per case: four this autumn.

**Generated messages as the working types.** See
[Why dataclasses](#why-dataclasses-and-not-the-generated-messages).

**A plan without a proto.** A solver's output will be stored and cached, and a
sweep's report should say what was drawn; every file format is a proto.

**A checked-in textproto per block, as the way blocks write plans.** What varies
with parameters (the resistor-load preamplifier's picture and turning with its
replica; track orders with finger counts) would need whole plans chosen by code,
and code already is the block. Block code can't read files. The proto is how a
plan is stored, not how a block writes one.

**A track order without bands.** It misses commit a260efb2c's rule in 65 of
9,734 channels of pictures. Tiers on tracks and markers only where needed
reproduce as well; see [Tracks](#tracks-an-order-in-bands) for why bands.

**Literal track indices.** They state what the packing computes, change with
sizes wherever the extents do, and a hand-written index can't say "above
whatever is below it".

**Columns as a left-to-right order, or in pitches from the axis or their
terminals.** The order from left to right is what the packing puts out, not what
it takes in: it changed in 29 of 76 size variants and differed between the PDKs
in 11 of 38 comparisons. Pitches from the axis changed in 38 of 76 and differed
in 38 of 38.

**Flips in the plan.** They change with the parity of finger counts and with
widths (27 of 76): the StrongARM's `M7` and `M5`, neighbours left of the axis,
share `outn` on SKY130 only.

**The ejection tooling now.** It was the first version's way for a block to take
over decisions: an emitter, an eject target, `--diff`, a builder. Edits as data
and plans written in code do it with less, and the tooling waits for a block
that needs it.

**`TWO_TRACKS` placed as before commit 5b31c8137**, its tracks packed with
channel 0's others by their left ends. Which net crosses lower would follow the
columns' x, not the plan; stated in channel 0's bands instead, it would be
stated twice, there and in `rising`; and a sweep against `FOUR_TRACKS` would
compare two packings of channel 0 as well as two crossings. See
[The first options](#the-first-options).

**Layers owned by a block, others live** (the first version's placement, routing
and tracks, each owned or left to the engine). A live layer is re-solved around
owned ones, which is the override problem again. A plan here is complete, and a
block that wants the generator's choice for part of it edits a generated plan.

**Fixing each case in the engine, as this autumn.** Every fix changed every
block's layout, and each took a framework MR.

## Open questions

- **The library's rules as a contract.** The golden hashes catch any change; a
  change that moves a plan written by hand must then be a DRC fix, a new PDK or
  a bug, recorded in decisions/rows.md. Is that enough, or should stored plans
  (a solver's) join the golden set as textprotos when there are some?
- **Columns for nets outside the rows:** step 6 places the resistor-load
  preamplifier's `vdd` columns outside `DrawnRows.bbox` and its loads, so this
  block needs no plan reservation. A future block that needs such a column
  inside the rows may still motivate one.
- **Shared diffusion stated on a row** (`joins=`). With 4 bias fingers, the
  OTA's bias halves share `vss` at the axis, not `ibias`, which contradicts
  `ota_layout`'s docstring. Is stating it worth its validation?

### Answered for step 1

Agreed for steps 1a to 1c, and kept in 1c, which makes plans usable by blocks.

- **`describe` as an emitter: yes, in 1a.** Its listing, evaluated with the
  plan's types in scope, gives the plan back, and `plan_test` checks that for
  every test plan. The rest of the ejection tooling stays deferred.
- **`source` from the caller's frame: accepted** in framework code. It is cheap
  (about 0.9 us per statement) and stays out of equality and the proto; plan.py
  is the only module of the framework that looks at the stack.
- **Twins of any two nets without an image: the library accepts them.** The
  generator pairs those that the rows mirror only to each other; a plan may pair
  others, and measure them.
- **Channels numbered from the top: the plan's.** The plan numbers rows and
  channels from the top, as a picture lists them, and its messages name a
  channel by that index and its rows (`channels[3] (below "M9 | M10")`). The
  engine computes from the bottom but converts to the plan's index in routing
  errors (`channels[N]: ...`), so the same index names the same channel in a
  message and an edit. Only the golden errors changed when this was fixed; the
  drawing hashes held.
