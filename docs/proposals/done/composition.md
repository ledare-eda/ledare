<!--
SPDX-FileCopyrightText: Lumiary AB
SPDX-License-Identifier: Apache-2.0
-->

# Proposal: composition, stacks and passives beside each other in pictures

Status: agreed and built: steps 1 (commit 36f4d983c), 2 (commit 64b0fff25), 3
(commit f3db4c8a9), 4 (commit edfb989bf), 5 (commit 5817c7c83), 6 (commit
1fa1ad132), 7 (commit 1104ded4f), 8 (commit 955e74c2f) and 9 (commit 6e86266a7).
The user agreed to this design and to the decisions in section 6 (commit
589360fe7). Each MR that builds a step records its decisions in decisions/ then,
and edits this text where it departs from it. This is gap 15 of
[routing_pictures.md](routing_pictures.md) ("Blocks beside blocks"), and
replaces that proposal's "Composition (paper)".

When this was agreed, three blocks were still laid out by the rows engine
(`Layout.rows`): `miller_ota`, `current_dac` and `resistor_preamp`. All three
draw from pictures since steps 7, 8 and 2, so the rows engine's routing could be
deleted, as step 9 did (routing_pictures.md, "Next"): the current DAC's needed
nothing new, and the resistor-load preamplifier's loads, above its rows, are a
row of resistors (step 1). The Miller OTA places stacks of rows side by side,
with its compensation's resistor and capacitor beside them; a picture draws one
stack of native rows, its passive rows among them (rows of resistors since step
1, a capacitor's since step 4), or since step 5 frames of them side by side, the
gaps between frames derived since step 6. In short: frames, stacks of rows that
may hold passive rows, stand side by side, the gaps between them derived as gap
19 derives the rows'; one picture draws them all; the routing IR doesn't change.

## 1. Placement

### Frames and passive rows

A frame is what `Layout.place_rows` places today: rows from the top down,
mirrored about one axis at x = 0 where a row has a `|`, its gaps `auto` unless
stated. The block code sketched:

```python
core = frame("core", tap("vdd", name="top"), row("M5 M8 | M8 M5", name="tail", sd="up"), ...)
second = frame("second", tap("vdd", name="well2"), row("M7", name="source_0", sd="up"), ...)
compensation = frame(
    "compensation",
    capacitors("CC", name="cc", contacts="left"),
    resistors("RZ", name="rz", flipped=True),
)
native = layout.place_frames(
    core, second, compensation, gaps=[at_least(length_nm(p.stage_gap)), auto], align="top"
)
```

The names are the implementation's to settle: `frame` would clash with
`ledare/layout/frames.py`, the rows engine's check of its compositions, until
step 9 deleted it, as `capacitor` did with the rows engine's passive, so step 4
named a capacitor's row `capacitors`, as `resistors` names a row of resistors
(one capacitor a row, its `contacts` stated, decisions/routing.md, "A row of a
capacitor is drawn as `Layout.capacitor` draws one, ..."). Step 5 kept `frame`
and `place_frames`: unlike `capacitor`, no name that `layout.py` exports
clashes, and the rows engine's frames were the same idea, which step 9 deleted
(decisions/routing.md, "Frames of rows stand side by side, ..."). `align` has no
default. `place_rows(*rows)` stays, the placement of one frame. Row names are
unique across the frames, as the picture names its rows by them.

A **passive row** is drawn by `passives.resistors` or `passives.capacitor`, as
`Layout.resistors` and `Layout.capacitor` draw them: matched resistors side by
side where their markers merge, with their substrate tap below them, whose rail
is their body terminal, or one capacitor. A resistor row's terminals' `m1` is
grown to hold a via's pad either way, as a tap's rail does, which the heads' own
doesn't (decisions/routing.md, "A row of resistors' terminals hold a via's pad
either way"). Native placement centres it on the frame's axis; a mirrored
resistor row (`R1 | R2`) is one drawing whose halves are mirror images about the
axis, each resistor turned so that the nets at mirrored terminals are mirror
images, which `_check_pairs` checks against the schematic's `Symmetric` and
`Mirrored` pairs as it checks a transistor row's. Outside wells, as an NMOS row
is, a resistor row ends a well's run, and the rows' rules about wells and taps
see it so. It stacks among the frame's rows by the rules between their shapes
and the drawing's own clearance, its gaps `auto` like any other; its terminals
are the frame's pins, its bound an object with its own layers, as a row's are
(`NativeRows`).

*Why:* the passives must move with the rows when a lowering places the rows
again (gap 19); `Layout._widened` refuses to place the rows again once anything
else is drawn, passives that block code places with `Devices.place` among them,
and their place would be coordinates in block code. A passive row is the
frame's, so it moves with it, and its place is placement's rule. *Rejected:*
passives as frames of their own only (the preamplifier's loads stand on the
transistors' axis, and the schematic pairs them, `Symmetric(("R1", "R2"))`); the
rows engine's `PassiveStack`, with its straight joins and side accesses (routing
statements in placement, which a picture draws instead); placing a passive
pair's halves apart by a stated distance (matched resistors stand where their
markers merge, decisions/layout_library.md, "Resistors are drawn in rows with a
substrate tap").

### Frames side by side

`place_frames` places each frame natively, aligns them at their top rows' tops,
their bottom rows' bottoms or a named row's rail in each (`align`, decision 3),
and puts each as near the one before as the rules between their shapes allow
(`spacing.clearance`, as `Layout.side_by_side` and the rows engine's packing
use), or the stated least. A gap between two frames is `auto` (normally, and
what no gaps given mean), `at_least(n)`, or a number of nm, pinned, as
`place_rows` takes a gap between rows. Each frame's vertical gaps stay its own,
and the alignment holds as they widen.

The lowering widens the free gaps between frames as it widens rows' gaps: where
its constraints can't hold, it finds the least gaps at which they hold, the
pinned held, the span the least first, then the width, the aligned rows kept
where they are (the top rows for `align="top"`), each frame's rows, their order
and x within it kept. Between rows, a gap wider than placed keeps every rule
that keeps rows apart; between frames, it needn't: which shapes face each other
across the gap changes as a frame's rows widen (a rule between the second
stage's lower rows and the resistor's layers holds only once they face each
other), so the layout places the frames again with those gaps as least values,
each as far from the one before as the rules between their shapes at their new
heights ask, and the lowering solves again there. So, as for rows, the gaps
where the routing first fits needn't be the least at which it would.

*Why:* what stands in a gap, the columns that join the frames, is drawn, and the
room that it needs is the lowering's to find, as a channel's tracks between rows
are (decisions/routing.md, "A gap between native rows is pinned, or at least a
value, ..."). The Miller OTA's `stage_gap`, 5 µm for the input pair's well edge,
is `at_least(5000)`, a least that something other than the routing sets.
*Rejected:* corridor lanes that placement reserves, as the rows engine's
`Corridor` does (it counts lanes before the routing and sizes them by a rule of
its own, where the picture states what stands in the gap); gaps as numbers by
default (an author would find by trial what the lowering derives); a vertical
offset between frames that the lowering chooses (the frames' relation is
placement's, stated by `align`, as rows' x is); alignment by the frames' drawn
extents, routing included, as `Beside` aligns them (the routing comes after
placement); keeping the frames at the solved gaps without placing them again
(the rules between them at their new heights would be unchecked).

Placed so on gf180mcuD, the Miller OTA's core and second stage (as `BESIDE_CORE`
folds them) need 1.4 µm between them by the rules (1.27 µm on sky130A), and the
second stage and the compensation none; today's frames, their routing included,
stand 5 µm and 2.26 µm apart, the corridors' lanes in between (measured by a
probe, not committed).

### Symmetry within and across frames

Within a frame, symmetry is as now: a row's `|`, passive rows' too, and the
picture's declarations. A declaration's new `frame="core"` confines it to that
frame's columns, those between the neighbouring frames' spans, so that the other
frames' elements aren't reported as having no image, and takes its centre from
that frame's rows. A gap's columns are both neighbours': its lanes, having no
image, are reported, which is what they are. *Rejected:* `columns=(first, last)`
by header names (a header names a column by one capital, 26 at most: the
gf180mcuD picture below uses 24, and the folded cascode all 26).

Across frames, two frames that are mirror images of each other about a third's
axis are declared on the placement
(`place_frames(..., mirrored=("left", "right"))`): it places the second as the
first's reflection, the two gaps equal, kept equal when the lowering widens
them; `_check_pairs` checks the schematic's pairs across them; and the picture's
`mirror_x` over both pairs their routing. It waits for a block that needs it
(decision 6). *Rejected:* a declaration in the picture alone (placement wouldn't
place the frames as mirror images, and the lowering moves frames only apart).

## 2. The notation

One picture draws every frame of a cell, side by side on its lines:

- **Each frame's rows stand in columns of their own.** The frames' spans, each
  from its rows' leftmost bracket to their rightmost, don't overlap and stand
  left to right as placed; each frame's rows stand top to bottom as placed. A
  label outside every span is refused.
- **A line may hold rows of several frames, and the margin is positional**: one
  field per frame, separated by commas, in the frames' order, trailing empty
  fields left out. A field names the row that its frame starts on that line; an
  empty field is a frame that starts none there, its row going on or the line a
  channel line of it. So `top, well2, cc` starts a row in each of three frames,
  `, source_0` one in the second only, and `substrate, driver_0` one in each of
  the first two while the third's row goes on. A bracket pair in the columns of
  its frame's row on the line above, with an empty field, continues that row;
  with a name, it starts another, as consecutive tap rows do today. Where the
  first frame starts no row, its field may name the line, as a channel line is
  named today; a line's elements are named by its first non-empty field. As
  built (step 5), a pair of brackets in the columns of a frame's rows so far is
  that frame's, so that a line whose first frame starts no row doesn't give the
  second frame's pair to the first. Rows of different frames on one line say
  nothing about their heights: rows aligned at one height, or not.
- **Lines relate frames only through what crosses between them.** What a gap
  holds is runs, as a channel's: lanes are columns, arms are runs from a frame's
  track or rail to them. Facing items are ordered as anywhere else, so the gap's
  runs are ordered against both frames' runs and against each frame's rows on
  their lines, and the picture states which frame's arm is above the other's.
- **A label names its own frame's rows.** On a channel line, `↓` is the row
  above and `↑` the row below in the frame whose columns the label stands in.
- **A rail is its own row's.** Its `─` are those within its row's brackets and
  those that go on from them beyond a bracket, to landings or an edge's arrow;
  another frame may draw `m1` on that line, which pictures.md's "the line holds
  no other m1" now says of one frame. As built (step 5), every `─` in its
  frame's columns is the rail, as a one-frame picture's line is, the first
  frame's columns reaching to the picture's left and the last's to its right,
  and in a gap those that go on from its bracket; two rows' rails that meet are
  refused.
- **A passive row's labels are its devices' terminals**, by the schematic's
  names: `R1.a`, `R1.b`, `CC.a`, `CC.b`. A resistor row's last line is its tap's
  rail, its body. A via touching such a label lands on the terminal, anywhere
  within its metal (m1 at a resistor's head; on a capacitor, the metal above its
  bottom plate, `m4` on SKY130 and `m5` on GF180MCU), as a landing on a rail
  does; a run touching it starts at the terminal on that metal. As step 4 built
  it, a via lands on a capacitor's terminal from that metal up only, its pads
  below standing on the plate, and never on terminal b, whose metal is only as
  wide as its cuts' enclosure, narrower than a via's pad; so a via lands on
  terminal a on SKY130 only, as GF180MCU's `m5` is the top metal, and a picture
  reaches a capacitor by runs on its terminals' metal, as the Miller OTA's below
  does, a picture per PDK. No arrow: nothing escapes. A label of a terminal at a
  resistor's top stands on its row's first line, of one at its bottom on a line
  below it and above the rail's; a capacitor's terminals span its plate's
  height, so their labels stand on any of its row's lines.

*Why one picture:* the Miller OTA's arms from the core and from the second stage
overlap in the gaps (between lanes L and E, the core's ground arm runs under the
second stage's `y` arm), and only a picture with both stacks' lines can order
them; its lanes stay out of both frames because the rows on their lines face
them. *Why a positional margin:* the formatter and the edit tools read only the
text, and with names left to right alone, one name and two bracket pairs that
both continue the columns above wouldn't say which row starts. *Rejected:* one
row per line, the frames' rows interleaved (rows that alignment puts at one
height couldn't share a line, so a run between their rails couldn't be drawn
straight, and a lane between them would state an order that can't hold, which
the Miller's top taps need); a row's name inline before its bracket (it would
stand in the gap and block its runs and the rails drawn beyond a bracket);
several pictures side by side, composed as `stack` composes them (the gap's runs
would belong to neither, and an inserted line would have to be inserted in
each); frames joined by named connectors, each frame's picture ending its arms
at an edge (the rows engine's accesses and routes again: the gap's orders
wouldn't be drawn); passive labels by net with a kind of their own (`n1.r`), as
transistors' are (a bundle exists because fingers repeat; a passive device has
one shape per terminal, and the divider's joints join two terminals of one net
that such a bundle would make one label).

## 3. Both blocks on paper

Three probes, not committed, checked what today's code can check of the pictures
below:

- **Each frame that holds transistors lowers alone.** The Miller OTA's core and
  second stage on gf180mcuD and its sky130A stack, each with its arms to the
  other frames ended at its edge with arrows, parse, expand and lower on native
  rows, their gaps derived, in 2 to 6 s.
- **The whole pictures read**, with today's reader, its rows read per frame with
  a positional margin as section 2 says and the passive labels stood in by gate
  labels: their runs, crossings, joints, ends, arrows and labels hold. (Rails
  are read per line, as today.) It found two vias touching in the first draft,
  both now apart.
- **Unchecked:** what passive rows and several frames mean to the expansion and
  the lowering, which no code does yet.

### The Miller OTA on gf180mcuD: three frames

```text
                       S       D       N         I   T     Y     A     X     U   R         P       V       W     B   L   E               F           H           O       Q                           J   K   M                        C
                       ↑       ↑       ↑                         ↑                         ↑       ↑       ↑                             ↑           ↑           ↑       ↑
                       ║@vss↕  ║@vdd↕  ║@inn                     ║@ibias               @inp║  @vdd↕║  @vss↕║                             ║@vss↕      ║@ibias     ║@out↕  ║@vdd↕
t3                     ║       ║       •━━━━━━━━━━━━━━━━━━━━━━◦  ║  ┏━━━━━━━━━━━━━━━━━━━━━━•       ║       ║                             ║           ║           ║       ║
                       ║       ║       ║                         ║  ┃                      ║       ║       ║                             ║           ║           ║       ║
t2                     ║       ║       ║         •━━━━━━━━━━━━━━━║━━┛  ◦━━━━━━━━━•         ║       ║       ║                             ║           ║           ║       ║
                       ║       ║       ║         ║               ║               ║         ║       ║       ║                             ║           ║           ║       ║
t1                     ║       ║       ║         •━━━━━━━━━◦  ┏━━║━━━━━━━━━━━━━━━•         ║       ║       ║                             ║           ║           ║       ║
                       ║       ║       ║         ║            ┃  ║               ║         ║       ║       ║                             ║           ║           ║       ║
t0                     ║       ║       •━━━━━━━━━║━━━━━━━━━━━━┛  ║  ◦━━━━━━━━━━━━║━━━━━━━━━•       ║       ║                             ║           ║           ║       ║
top, well2, cc         ║   [───•───────║─────────║───────────────║── vdd ────────║─────────║───────•──•]━━━║━━━━━━━━━━━━━━━━━•─[─────────║───────────║───────────║───────•────── vdd ──────────]                   [                                       ]
                       ║       ║       ║tail.sd↑━║━━━◆━━━━━━━━━━━║━━━━━━━━━━━◆━━━║━tail.sd↑║       ║       ║                    out.sd↑ ━║━━━━━━━━━━━║━━━━━━━━━━━◆━━━━━━━║━ out.sd↑                                [                                       ]
, source_0             ║       ║       ║         ║   ║           • ibias.sd↑ ║   ║         ║       ║       ║                   [         ║           ║           ║       ║     vdd.sd↑         ]                   [                                       ]
tail                   ║     [ ║       ║         ║   ║ vdd.sd↑   ║           ║   ║         ║       ║ ]     ║     •━━━━━━━━━━━━━━━━━━━━━━━║━━━━━━━━━━━• ibias.g↓  ║       ║                               •━━━━━━•┄┄[┄CC.b                                  ]
                       ║       ║       ║         ║   ║           ║           ║   ║         ║       ║       ║     ║                       ║           ║           ║       ║                               ║         [                                       ]
                       ║       ║       ║         ║   ║  ibias.g↓ •━━━━━━━━━━━║━━━║━━━━━━━━━║━━━━━━━║━━━━━━━║━━━━━•                       ║  ibias.g↑ •           ║       ║                               ║         [                                       ]
, source_1             ║       ║inn.g↑ •  inp.g↑ •   ║                       ║   • inn.g↑  • inp.g↑║       ║                   [         ║                       ║       ║     vdd.sd↓         ]         ║         [                                       ]
input                  ║   [   ║                     ║                       ║                     ║   ]   ║                    out.sd↓ ━║━━━━━━━━━━━━━━━━━━━━━━━◆━━━━━━━║━ out.sd↓                      ║         [                 CC.a                  ]
, well_bottom          ║       ║         y.sd↓ ━━━━━━║━━━━━•━━━━━━━━━━━━━━━━━║━y.sd↓               ║       ║                   [─────────║───────────────────────║───────•────── vdd ──────────]         ║                            ┆
, , rz                 ║       ║         x.sd↓ ━━━━━━║━━━━━║━━━━━━━━━━━•━━━━━║━x.sd↓               ║       ║                             ║                       ║       ║                               ║                     [  RZ.b•      ]
, substrate2           ║       ║         tail.sd↓━━━━◆━━━━━║━━━━━━━━━━━║━━━━━◆━━━━━tail.sd↓        ║       ║                   [─────────•───────────────────────║───────║────── vss ──────────]         ║                     [             ]
well                   ║   [───•───────────────────────────║───────────║──────────── vdd ──────────•───]   ║                    out.sd↑ ━║━━━━━━━━━━━━━━━━━━━━━━━◆━━━━━━━║━ out.sd↑ •━━━━━━━━━━━━━━━━━━━━•                     [             ]
substrate, driver_0    •───[───║───────────────────────────║───────────║──────────── vss ──────────║───]───•                           [ ║                       ║       ║  vss.sd↑    ]             •━━━━━━━━━━━━━━━━━━━━━━•──[──RZ.a       ]
                       ║       ║         y.sd↑ ━━━━━━━━━━━━•━━━━━━━━━━━║━y.sd↑ •━━━━━━━━━━━━━━━━━━━║━━━━━━━║━━━━━━━━━•                 [ ║          y.g          ║       ║             ]             ║       •━━━━━━━━━━━━━━━━━[•─── vss ────]
                       ║       ║         x.sd↑ ━━━━━━━━━━━━━━━━━━━━━━━━•━x.sd↑                     ║       ║         ║                   ║           │           ║       ║                           ║       ║
load                   ║       ║   [ vss.sd↑                           ║                       ]   ║       ║         •━━━━━━━━━━━━━━━━━━━║━━━━━━━━━━━•━━━━━━━━━━━║━━━━━━━║━━━━━━━━━━━━━━━━━━━━━━━━━━━•       ║
, ground2              ║       ║                            x.g↓ •━━━━━•                           ║       ║             •━━━━━[•────────•───────────────────────║───────║────── vss ─────────•]━━━━━━━━━━━━━•
                       ║       ║                                                                   ║       ║             ║               ║                       ║       ║
ground                 •───[───║──────────────────────────────────────────────────── vss ──────────║───]───•━━━━━━━━━━━━━•               ║                       ║       ║
                       ║       ║                                                                   ║       ║                             ║                       ║       ║
                       ↓       ↓                                                                   ↓       ↓                             ↓                       ↓       ↓
```

Symmetry: `mirror_x(inn="inp", N="P", I="R", T="U", D="V", S="W", frame="core")`
and
`half_turn(inn="inp", N="P", I="R", center="A", within=("t3", "t0"), frame="core")`;
`clear("input")` and `clear("load")`. The three frames are aligned at their
tops, the core and the second stage `at_least(5000)` apart, the compensation
`auto`.

What it draws differently from today, and why:

- **The frames align at their rows, not their routing.** The core's top tap is
  level with the second stage's, the inputs' crossing above both, where `Beside`
  aligned the frames' drawn tops, the crossing included. So `vdd` joins the two
  top rails by one `m2` run between landings, where the rows engine ran two arms
  to a lane.
- **The lanes are columns that the lowering places**, three in each gap, each as
  long as the arms that it joins, in the order drawn (B, L, E and J, K, M, as
  the rows engine's lanes), and the gaps the least that they need, the first at
  least 5 µm.
- **The frames are smaller.** Drawn alone, their arms ended at their edges, the
  core is 18.1 × 29.2 µm and the second stage 19.6 × 27.4 µm, against the rows
  engine's frames of 19.6 × 31.8 and 20.3 × 29.4 µm, routing included, as
  pictures are smaller than the rows engine's layouts elsewhere
  (routing_pictures.md, "What the rows engine draws that a picture can't").
- **The M7 rows' gates** face each other at x = 0; each has an access, a line
  apart on H, where the rows engine collected both on one track (one track for
  both would draw two vias at one x, which `expand` refuses).
- **The second stage's `vdd` lands beyond its rail's end**, as its outermost
  `vdd` strap stands at the end; a landing at the end failed (the lowering found
  no room between the strap and the end).
- **The compensation** is centred on its frame's axis, the resistor under the
  capacitor's plate; its join is a via on `RZ.b` and an `m5` run into `CC.a`,
  and its accesses are runs from `CC.b`, `RZ.a` and the resistor's rail to vias
  outside the frame, as `PassiveStack` and its side accesses draw them.

### The Miller OTA on sky130A: a stack and the compensation

```text
             S         O           D     N         T       I     Y     A     X     R       U         P     V           Q         W     L                         C
             ↑         ↑           ↑     ↑                             ↑                             ↑     ↑           ↑         ↑
             ║@vss↕    ║           ║     ║@inn                         ║@ibias                   @inp║     ║           ║    @vss↕║
t3           ║         ║           ║     •━━━━━━━━━━━━━━━━━━━━━━━━━━◦  ║  ┏━━━━━━━━━━━━━━━━━━━━━━━━━━•     ║           ║         ║
             ║         ║@out↕      ║     ║                             ║  ┃                          ║     ║      @out↕║         ║
t2           ║         ║           ║     ║                 •━━━━━━━━━━━║━━┛  ◦━━━━━•                 ║     ║           ║         ║
             ║         ║      @vdd↕║     ║                 ║           ║           ║                 ║     ║@vdd↕      ║         ║
t1           ║         ║           ║     ║                 •━━━━━◦  ┏━━║━━━━━━━━━━━•                 ║     ║           ║         ║
             ║         ║           ║     ║                 ║        ┃  ║           ║                 ║     ║           ║         ║
t0           ║         ║           ║     •━━━━━━━━━━━━━━━━━║━━━━━━━━┛  ║  ◦━━━━━━━━║━━━━━━━━━━━━━━━━━•     ║           ║         ║
top          ║ [───────║───────────•─────║─────────────────║───────────║───────────║──────── vdd ────║─────•───────────║───────] ║
             ║         •━• out.sd↑━║━━━━━║━━━━━━━━━━━━━━━━━║━━━━━━━━━━━║━━━━━━━━━━━║━━━━━━━━━━━━━━━━━║━━━━━║━out.sd↑ •━•         ║
source       ║ [       ║           ║     ║ vdd.sd↑         ║           ║           ║                 ║     ║           ║       ] ║
, cc         ║         ║           ║     ║                 ║           • ibias.g↓  ║                 ║     ║           ║         ║           [                                       ]
             ║         ║           •━━━━━║━• vdd.sd↑━━━━━━━║━━━━━━━━━━━║━━━━━━━━━━━║━━━━━━━vdd.sd↑ •━║━━━━━•           ║         ║           [                                       ]
             ║         ║           ║     ║tail.sd↑━◆━━━━━━━║━━━━━━━━━━━║━━━━━━━━━━━║━━━━━━━◆━tail.sd↑║     ║           ║         ║           [                                       ]
             ║         ║           ║     ║         ║       ║  ibias.sd↑•           ║       ║         ║     ║           ║         ║           [                                       ]
tail         ║         ║         [ ║     ║         ║       ║           ║           ║       ║         ║     ║ ]         ║         ║           [                                       ]
             ║         ║           ║     ║         ║       ║  ibias.g↓ •           ║       ║         ║     ║           ║         ║           [                                       ]
             ║         ║           ║     • inn.g↑  ║       • inp.g↑         inn.g↑ •       ║  inp.g↑ •     ║           ║         ║           [                                       ]
input        ║         ║   [       ║               ║                                       ║               ║       ]   ║         ║           [                                       ]
             ║         ║           ║       y.sd↓ ━━║━━━━━━━━━━━━━•━━━━━━━━━━━━━━━━━━━━━━━━━║━━ y.sd↓       ║           ║         ║           [                                       ]
             ║         ║           ║       x.sd↓ ━━║━━━━━━━━━━━━━║━━━━━━━━━━━•━━━━━━━━━━━━━║━━ x.sd↓       ║           ║         ║           [                                       ]
             ║         ║           ║      tail.sd↓━◆━━━━━━━━━━━━━║━━━━━━━━━━━║━━━━━━━━━━━━━◆━tail.sd↓      ║           ║         ║           [                                       ]
well         ║ [───────║───────────•─────────────────────────────║───────────║──────────────── vdd ────────•───────────║───────] ║           [                                       ]
             ║         ║           ║                             ║           ║                             ║           •┅┅┅┅┅┅┅┅┅┅┅┅┅┅┅┅┅┅┅┅┅[┅CC.b                                  ]
             ║         ║           ║                             ║           ║                             ║           ║         ║           [                                       ]
substrate    •─[───────║───────────║─────────────────────────────║───────────║──────────────── vss ────────║───────────║───────]─•           [                                       ]
             ║         ║           ║       y.sd↑ ━━━━━━━━━━━━━━━━•━━━━━━━━━━━║━━━━━━━━━━━━━━━━ y.sd↑       ║           ║         ║           [                                       ]
             ║         ║           ║       x.sd↑ ━━━━━━━━━━━━━━━━║━━━━━━━━━━━•━━━━━━━━━━━━━━━━ x.sd↑       ║           ║         ║           [                                       ]
load         ║         ║           ║ [ vss.sd↑                   ║           ║                           ] ║           ║         ║           [                 CC.a                  ]
             ║         ║           ║                             ║x.g↓ •━━━━━•                             ║           ║         ║                               ┇
, rz         ║         ║           ║                             •┅┅┅┅┅┅┅┅┅┅┅┅┅┅┅┅┅┅┅┅┅┅┅┅┅┅┅┅┅┅┅┅┅┅┅┅┅┅┅┅┅┅┅┅┅┅┅┅┅┅┅┅┅┅┅┅┅┅┅┅┅┅┅┅┅┅┅┅┅┓                   [ RZ.b•     ]
             ║         ║           ║                             ║                                         ║           ║         ║     ┇                   [           ]
             ║         ║           ║                             •━━━━━• y.g↑                              ║           ║         ║     ┇                   [           ]
driver       ║         ║           ║ [ vss.sd↓                                                           ] ║           ║         ║     ┇                   [           ]
             ║         •━━━━━━━━━━━║━━━━━• out.sd↓━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━out.sd↓ •━━━━━║━━━━━━━━━━━•         ║     ┗┅┅┅┅┅┅┅┅┅┅┅┅┅┅┅┅┅┅┅[┅┅•RZ.a    ]
ground       •─[───────║───────────║────────────────────────────────────────────────────────── vss ────────║───────────║───────]─•┅┅┅┅┅┅┅┅┅┅┅┅┅┅┅┅┅┅┅┅┅┅┅┅┅[•── vss ───]
             ║         ║           ║                                                                       ║           ║         ║
             ↓         ↓           ↓                                                                       ↓           ↓         ↓
```

Symmetry:
`mirror_x(inn="inp", N="P", I="R", T="U", D="V", S="W", O="Q", frame="core")`
and
`half_turn(inn="inp", N="P", I="R", center="A", within=("t3", "t0"), frame="core")`;
`clear("input")` and `clear("load")`. The same core with the second stage split
across the axis (`M7 | M7` above the tail, `M6 | M6` below the mirror), as
`OWN_ROWS` draws it on sky130A today, and the compensation as a frame beside it,
aligned at the bottom, `at_least` a distance from the rows that keeps the
capacitor's plate from the inputs' wiring, which `compensation_extra_gap` adds
today. Its wires are on `m4`, the metal above the capacitor's bottom plate:
`out` over the tap rows between the pair and the mirror, `y` down a lane to the
level between the mirror's and the driver's gates and across to Y, `vss` along
the ground rail's line, both bottom rails being level.

What it draws differently:

- **The resistor stands under the capacitor's middle**, centred on the frame's
  axis, where today it stands under its right edge; `y`'s wire is shorter (the
  README measures 18.4 µm less with it under the left edge).
- **`compensation_extra_gap` becomes a least gap** (section 6, decision 7), as
  the lowering derives the room that the lane needs and an addition to a derived
  room can't be stated.
- **The core is smaller**: drawn alone, 16.1 × 30.7 µm against 17.1 × 31.7 µm.
  The gf180mcuD core's column order doesn't fit on sky130A: the tail's, `y`'s
  and `x`'s columns between the inner gates' columns need five `m3` pitches,
  3.15 µm, where the gates are 3.12 µm apart. So the tail's columns stand
  outside the inner inputs' here, as the rows engine's do: a picture per PDK, as
  gap 11 decided.
- **The tail's `vdd` sources** are collected on a track fed out to the straps at
  either end, as the rows engine's `vdd` track is; landing the straps on the
  track inside its contacts kept them within the driver's span, which the
  lowering refused.

**Built** (commit 1104ded4f, `blocks/miller_ota/miller_ota_layout.py`, its
README's "Layout"), both pictures as drawn above but where they didn't lower or
measure so:

- **M8's drain joins its gates in its row** (`ibias.sd+g`), and `ibias`'s column
  on the axis lands on the tail's gates' access only: on gf180mcuD the proof
  lacked the gates' access's via, below the row, apart from the drain's access's
  escape, above it at the same x, both `ibias`, and `draw` can't order an
  escape, which the picture doesn't place (framework_feedback.md, "`draw` can't
  order an access's escape"). sky130A's picture joins them the same way, as one
  for both.
- **The mirror's gates join M3's drains in its row** (`x.sd+g`), so `x`'s column
  ends at the mirror's `x` track above the row, and doesn't cross it to an
  access of its gates below: on sky130A the lowering stood it over one of M3's
  gates, 7.62 % of its gate area under `m3` against M4's 0.375 %, which the
  matching test's same metal refuses. On sky130A `y`'s column, which crosses the
  mirror's row to the driver's gates below, stands on the core's axis, its own
  image, held there over the mirror's middle contact, the members' gates alike
  either side; no other column crosses the mirror's row.
- **sky130A's bottom rails stand level by aligning the frames at them**
  (`align=("ground", "rz")`, decision 3): aligned at their rows' bottoms, the
  resistor's rail stood 50 nm higher than the core's ground rail, as the
  resistor's row's envelope holds its tap's implant, and `vss`'s run between
  landings beyond their brackets, which stand at their rails' middles, couldn't
  land on both. A step between the two lines needs 0.63 µm between its runs,
  which the expansion orders a spacing apart; a track below both would cost a
  track's height.
- **On sky130A `y` leaves the axis between the well tap and the substrate tap**,
  below `out`, for a lane that passes the capacitor's lines as well as the
  resistor's, and so stands left of the capacitor: drawn as above, the lane
  passed the resistor's lines only, and with a short resistor under a taller
  driver row (`sky130A_1pf`'s original sizing and its short strip control) the
  proof found nothing that kept `y`'s run from the capacitor's terminals.
- **`stage_gap` is 5.86 µm**, between the frames' envelopes, where the rows
  engine's 5 µm stood between the frames' boxes, wells included: the wells reach
  0.43 µm past the rows on each side, so the wells stand 5 µm apart, as before.
  The routing alone needs less.
- **sky130A's compensation is at least 5 µm from the core**
  (`compensation_gap`), the restated spacing sweep's least that passes the
  symmetry test: `inn`'s and `inp`'s couplings to `out` are 0.3495 and 0.3655 fF
  at the 1.87 µm that the routing needs (limit 0.0137 fF apart), 0.3422 and
  0.3576 fF at 3 µm, and 0.3393 and 0.3468 fF at 5 µm.
- The cells are 63.23 × 30.31 µm (1916 µm²) on gf180mcuD and 40.32 × 30.76 µm
  (1240 µm²) on sky130A, 12.0 % and 14.1 % smaller than the rows engine's (2177
  and 1443 µm²).

### The resistor-load preamplifier: a passive row above the rows

```text
         V       B       H       G       E       F       Z       J       I       M       K       C       W
         ↑       ↑               ↑                       ↑                       ↑               ↑       ↑
         ║@vdd↕  ║@ibias↕        ║@outn                  ║@vss↕             @outp║        @ibias↕║  @vdd↕║
loads    •───────╫───────────────╫─────────────[───R1.a  ║ R2.a────]─────────────╫───────────────╫───────•     # R1 | R2
         ║       ║               ║             [         ║         ]             ║               ║       ║
         ║       ║               •─────────────[───R1.b  ║ R2.b────]─────────────•               ║       ║
         ║       ║               ║             [──── vss •─────────]             ║               ║       ║
         ║       ║               ║                       ║                       ║               ║       ║
o3       ║       ║       •━━━━━━━║━━━━━━━━━━━━━━━━━━━━◦  ║  ┏━━━━━━━━━━━━━━━━━━━━║━━━━━━━•       ║       ║
         ║       ║       ║       ║                       ║  ┃                    ║       ║       ║       ║
o2       ║       ║       ║       •━━━━━━━━━━━━━━━━━━━━━━━║━━┛  ◦━━━━━━━━━━━━━━━━━•       ║       ║       ║
         ║       ║       ║       ║                       ║                       ║       ║       ║       ║
o1       ║       ║       ║       •━━━━━━━━━━━━━━━━━◦  ┏━━║━━━━━━━━━━━━━━━━━━━━━━━•       ║       ║       ║
         ║       ║       ║       ║                    ┃  ║                       ║       ║       ║       ║
o0       ║       ║       •━━━━━━━║━━━━━━━━━━━━━━━━━━━━┛  ║  ◦━━━━━━━━━━━━━━━━━━━━║━━━━━━━•       ║       ║
         ║       ║       ║       ║                       ║                       ║       ║       ║       ║
i3       ║       ║       ║       ║       •━━━━━━━━━━━━◦  ║  ┏━━━━━━━━━━━━•       ║       ║       ║       ║
         ║       ║       ║       ║       ║               ║  ┃            ║       ║       ║       ║       ║
i2       ║       ║       ║       ║       ║       •━━━━━━━║━━┛  ◦━•       ║       ║       ║       ║       ║
         ║       ║       ║       ║       ║       ║@inn   ║   @inp║       ║       ║       ║       ║       ║
i1       ║       ║       ║       ║       ║       •━◦  ┏━━║━━━━━━━•       ║       ║       ║       ║       ║
         ║       ║       ║       ║       ║       ║    ┃  ║       ║       ║       ║       ║       ║       ║
i0       ║       ║       ║       ║       •━━━━━━━║━━━━┛  ║  ◦━━━━║━━━━━━━•       ║       ║       ║       ║
         ⋮       ⋮       ⋮       ⋮       ⋮       ⋮       ⋮       ⋮       ⋮       ⋮       ⋮       ⋮       ⋮
```

The loads, `R1 | R2`, a mirrored passive row at the top of the one frame; then
the outputs' crossing (o3 to o0) and the inputs' (i3 to i0) on four tracks each,
as today; then (`⋮`) the top tap, the quad, the replica, the reference and the
tails, which existing notation draws as the preamplifier's picture draws its
quad and tail (collecting the quad's drains per side wants gap 20, else the
picture draws the parameter file's finger counts, as the folded cascode's does).

What it draws differently:

- **The loads are one drawing, centred on the axis**: 3.2 µm wide, their heads
  at ±0.16 to ±0.96 µm, one tap for both, as matched resistors are drawn, where
  today two drawings stand 3.0 µm apart over the output columns. So the output
  pins rise beside the loads, joined to their lower heads by `m1` runs, rather
  than through them.
- **`vss`'s strap** rises on the axis between the loads to their tap, and
  `vdd`'s straps outside join their upper heads by `m1` runs, as today.

**Built** (commit 64b0fff25, `blocks/resistor_preamp/resistor_preamp_layout.py`,
its README's "Layout"), as drawn above but where the drawing lowered or measured
otherwise:

- **Every input's and output's column stands beside the quad**, so that only
  `vss`'s and the tail's metal stands over it (`clear`): on sky130A an `m3`
  column on a contact covers the edges of the gates beside it, 0.8 % of a
  member's gate area for each of its rows that the column crosses, against the
  precise level's 1 %. On each side an input's column stands between the
  outputs' (H, E, G, F from the edge in), and the tail's track between their
  tracks above each quad row: drawn side by side, the outputs coupled 3.51 fF to
  each other, against the rows engine's 2.36, and the bandwidth after layout
  fell to 775.4 MHz.
- **`vss`'s straps stand over the quad**, landing on every tap's rail and fed on
  `m2` from vias at the loads' rail's ends, and **`ibias`'s pin is a column on
  the axis** from the replica's drains to the bottom edge, rather than `vss` on
  the axis and `ibias`'s straps each side: a column fewer each side beside the
  quad.
- **The loads' upper terminals join each other** as well as `vdd`'s straps,
  which nothing else joins.
- **The inputs' and `ibias`'s pins reach the bottom edge** and the outputs' the
  top, the edges that the schematic declares (`edge=`), where the SAR ADC's
  capacitor array and comparator stand; the supplies' are straps over the cell's
  height.

### What the paper drawings showed

- The frames' own routing needs nothing new: each lowers alone today.
- Rows aligned at one height must share a line, for a straight run between them;
  that decided several rows per line, and the positional margin.
- The gaps hold runs, as a channel does: the Miller's corridors draw as lanes,
  arms and orders, which read as glyphs; whether they lower as drawn is
  unchecked.
- Passive terminals draw as labels, landings and runs from them (the
  `PassiveStack` join a via and a run, its side accesses runs); that they mean
  that is unchecked.
- One picture's column order can't serve both PDKs here (gap 11 again), and
  where `draw` failed, its error named the cause each time.

## 4. What the code needs

**Placement** (`//ledare/layout/rows:placement`):

- passive rows in `native.place`: drawn by `passives.resistors` and
  `passives.capacitor` (in `:cells`), centred on the axis, a mirrored resistor
  row one drawing; their terminals `NativeContact`s of a kind of their own,
  their windows the terminals' shapes; a resistor row's tap its `rail`; their
  bound `row.<name>` with its own layers.
- `stacking.native_offsets` stacking passive rows among the others, by their
  shapes and their drawing's clearance; `checking` and `Layout._check_pairs`
  checking passive rows and their pairs.
- frames: `NativeRows` for several frames, each row's frame, each frame's x
  offset, the frames' gaps stated and free (`AtLeast`) and their alignment; the
  packing by `spacing.clearance` (`:cells`), as `side_by_side` does. Built in
  step 5: `native.place_frames`, `NativeFrame`, `NativeRow.frame`,
  `NativeRows.adjacent`, the packing with a passive row's clearance and n+ and
  p+ apart besides; and the free gaps in step 6: `NativeRows.frame_gaps` as
  stated, `frames_free`, and `place_frames`'s `apart`, the least gaps between
  frames placed again.

**Lowering** (`lowering.py`, with `metric.py` and `layout.py`):

- what moves with a row moves in x with its frame: `_anchored`, `_row_of`,
  `_moved` and `_moving` give pins and objects a frame's x offset
  (`$frame.<name>`) beside the row's y offset (`$row.<name>`), pinned in the
  solve, as now.
- `_room` and `_lowest_room` free the frames' x offsets too (each gap at least
  as placed, the pinned held, the first frame kept), tie aligned rows' offsets,
  and minimise the span, then the width, then each row's height and each frame's
  x; `Room` (`metric.py`) reports frames' gaps beside `RowGap`;
  `Layout._widened` (`layout.py`) places the frames again, at least those gaps
  apart, by the rules at their new heights. Built in step 5 (`_frames_room`,
  `FrameGap`), the aligned rows kept rather than tied, and each row as near its
  aligned row as it can be; in step 6, the gaps between frames freed but the
  pinned, and `_widened`, as `draw`'s and `lower`'s loops call it, placing the
  frames again with the room's gaps between them as least values. Tying the
  aligned rows waits for a layout of frames that states a side edge's pin
  (decisions/routing.md, "A lowering that can't hold on native rows says what
  room between them it needs").
- an object's own space: a passive row's bound keeps other metal of its plate's
  layer its drawing's clearance (a capacitor's `space_nm`), which isn't a rule
  between layers, as `spacing.obstacles_of` gives `side_by_side`. Built in step
  4: `NativeRows.object_spaces`, which `lower` and `room` take beside
  `object_layers` and orders keep, and the proof keeps the space from the plate
  itself, by `obstacles_of`, whatever the other metal's net.

**Expansion and parsing** (`picture.py`, `expansion.py`):

- several rows per line and the positional margin; a rail per row, its `─`
  within or beyond its brackets; `Picture.band_of(line)` becoming the row at a
  line and column, and `_band_for`, `_check_rows` and `_orders` (a line's
  obstacles are all its rows) working per frame. Built in step 5, with
  `Picture.frames` and `rail_rows`.
- passive labels: pins (`Design.pin`), landings on them (`Design.via(at=...)`),
  wires from them; a resistor row's rail.
- `frame=` on declarations: `_correspond`, `_ports`, `_within`, and `_about`,
  which takes a declaration's centre from the first bundle of any row whose
  renamed mate exists, and must take it from the frame's. Built in step 7, with
  `_twice_x`, `_twice_y` and `_free_y` the frame's too, and `_gaps_together` per
  frame; `_within` stays the lines'.
- the formatter and the edit tools: the margin's fields; moves and inserts are
  as now, a column of a gap being any column.

**Reused:** the passive drawings, `spacing.clearance`, native placement per
frame, the room machinery of gap 19, and the routing IR: pins on placed
terminals and wires between them, as the divider uses it, and vias at pins, as a
picture's landing on a rail is. **Not reused**, and deleted with the rows
engine: `composition.py`, `attaching.py`, `connecting.py`, `accessing.py`, and
plan.py's `Beside`, `PassiveStack`, `Access`, `Corridor` and `Route`. **Out of
the routing IR:** frames, their gaps and alignment, and passive drawings, which
are placement's, as rows and their gaps are.

## 5. MR plan

Each step keeps every golden it doesn't mean to change, and runs
`bazel test //...`. Where a step changes a recorded decision, it edits that
entry, as AGENTS.md says.

1. **Resistor rows in one frame**: placement, the passive labels, `Layout` and
   the docs. It extends decisions/routing.md, "Expose native rows before
   authored routing, with explicit spacing" (`place_rows` takes rows and taps).
   *Evidence:* Ledare's fixtures in `ledare` (a resistor pair above transistor
   rows, a resistor chain), with DRC and LVS on both PDKs; no golden changes.
   **Built** (commit 36f4d983c): `resistors(...)` rows in `place_rows`, the
   fixtures in `ledare/layout/routing/pictures/resistor_cases.py` (those two,
   and a turned pair of two strips each between a PMOS and an NMOS row), checked
   by `:resistors_check_test_<pdk>`.
2. **The resistor-load preamplifier's picture** (sky130A). *Evidence:* its
   golden and render, DRC, LVS, the symmetry and matching tests, and its spec
   after layout, the README's table measured again; its `known_mismatches`
   checked. **Built** (commit 64b0fff25): its README gives the evidence. The
   input pair meets its precise matching, which the rows engine's columns over
   it fell short of, and `known_mismatches` is empty; the cell is 6.7 % larger,
   wider and shorter, and its bandwidth after layout 0.7 % lower.
3. **The divider's picture**, its authored construction kept beside it
   (decisions/blocks.md, "The voltage divider's layout is its picture, ...").
   *Evidence:* goldens, its spec after layout on both PDKs. Any time after step
   1\. **Built** (commit f3db4c8a9): its README gives the evidence. A picture
   names each unit, so the divider has a picture of each chain that its targets
   declare, 2 + 1 and 2 + 2, and refuses another, which the user accepted;
   lifting it waits for a picture-editing tool (framework_feedback.md, "A
   picture can't be edited structurally, ..."), as a notation that named no unit
   (commit 0799d6898) was declined. Its pins are `m3`, which a parent's
   `connect` joins, `vin`'s and `vss`'s straps beside the row, which widen the
   cell by 0.92 µm on gf180mcuD and 0.66 µm on sky130A; the vias between the
   chain and those pins move the 2 + 1 ratio after layout by +0.0570 % on
   gf180mcuD and +0.0464 % on sky130A, against the authored construction's
   +0.0041 % and +0.0011 %, within the 0.1 % limit.
4. **Capacitor rows**, with the lowering's object's own space (a capacitor's
   plate). *Evidence:* fixtures of a capacitor over a resistor, with DRC and LVS
   on both PDKs; no golden changes. **Built** (commit edfb989bf):
   `capacitors("CC", name="cc", contacts="left")` rows in `place_rows`, one
   capacitor each, its contacts' side stated, its top plates centred on the
   axis, ending a well as a row of resistors does; the fixtures in
   `ledare/layout/routing/pictures/capacitor_cases.py` (a capacitor over a
   resistor, joined as the Miller OTA's below, and one between a PMOS row in its
   well and an NMOS row), a picture per PDK, checked by
   `:capacitors_check_test_<pdk>`. A via lands on a capacitor's terminal from
   above only, so pictures reach its terminals by runs on their metal.
5. **Frames side by side, the gaps between them pinned**, and the lowering's
   error giving the room between frames too. It changes decisions.md, "Routing
   is authored on placed terminals, ..." (every row's x is kept within its
   frame, which moves), and decisions/routing.md's "A gap between native rows is
   pinned, or at least a value, ..." (a flat-stack contract), "A lowering that
   can't hold on native rows says what room between them it needs" (the bottom
   row kept; with top alignment, the top rows) and "A picture's elements are
   named after its own names for columns and lines" (the positional margin); and
   pictures.md's rail rule. *Evidence:* fixtures of two stacks and a passive
   frame, with DRC and LVS on both PDKs; every one-frame golden unchanged.
   **Built** (commit 5817c7c83): `frame("core", *rows, gaps=...)` and
   `Layout.place_frames(*frames, gaps=[...], align="top")`, `align` stated, each
   gap between frames pinned, `auto` and `at_least` refused there until step 6;
   the lowering's `$frame.<name>`, every row's x within its frame, and its room
   keeping each frame's aligned row, reporting the frames' gaps; one picture of
   the frames, the margin a field per frame, each row's rail its own, a label
   naming its frame's rows, `draw` relating what stands in two frames' columns
   left to right only, the move tool keeping a column in its frame's columns,
   and no symmetry declarations until `frame=` (step 7). The fixtures in
   `ledare/layout/routing/pictures/frame_cases.py` (a two-stage amplifier's
   stages and compensation, a capacitor and a resistor, aligned at their tops,
   and at their bottoms with the resistor over the capacitor), a picture per
   PDK, are checked by `:frames_check_test_<pdk>`; decisions/routing.md, "Frames
   of rows stand side by side, ..." and "One picture draws frames side by side,
   ...".
6. **The free gaps between frames** (`at_least`, `auto`), placed again by the
   rules at their new heights. It changes the gap entry above again. *Evidence:*
   the fixtures' gaps derived and pinned by their tests; every one-frame golden
   unchanged. **Built** (commit 1fa1ad132): `place_frames` takes `auto` and
   `at_least(n)` between frames as `place_rows` takes them between rows, every
   gap `auto` where none are given; the room frees them, each at least as
   placed, the pinned held; and `Layout._widened`, from `draw`'s and `lower`'s
   loops, places the frames again with the room's gaps as least values, each
   frame as far from the one before as they or the rules at the new heights ask,
   and the lowering solves again there. `frame_cases.py`'s TOP draws its gaps
   `auto`, BOTTOM `at_least(2500)` between the stages and `at_least(1000)`
   before the compensation, and a third case, WIDE, draws TOP's picture on a
   block whose resistor, twelve strips in parallel, is wider than its capacitor:
   its second stage's lower rows, widened, face the resistor, which the rules
   keep 650 nm from them on gf180mcuD, where the room found 0, and 960 nm on
   sky130A, where it found 900 (section 1's example). The derived gaps between
   frames are TOP's 2260 and 1725 nm on gf180mcuD, 1620 and 1550 on sky130A;
   BOTTOM's 2500 and 1655, 2500 and 2180; WIDE's 2260 and 650, 1620 and 960. The
   aligned rows stay kept rather than tied, as no layout of frames states a side
   edge's pin; and `draw` refuses a matched group whose members stand in unequal
   shares on both sides of a gap between frames that the lowering may move,
   deriving it, or as the rules set a pinned one again at new heights
   (decisions/routing.md, "A gap between native rows is pinned, ..." and "A
   group in several rows across a derived gap is declared symmetric top to
   bottom").
7. **The Miller OTA's pictures**, one per PDK as above, with the fields of the
   alternatives that decision 7 drops removed from its proto. *Evidence:*
   goldens, renders, DRC, LVS, the symmetry and matching tests and the whole
   spec after layout on both PDKs, with sky130A's passive corners and the
   overlap check (`sky130_passive_sweep`, `sky130_overlap_sensitivity`); README
   tables measured again. **Built** (commit 1104ded4f): its README gives the
   evidence. A symmetry declaration on a picture of frames holds one frame,
   which `frame="core"` names (decisions/routing.md, "On a picture of frames
   side by side, a symmetry declaration holds one frame, ..."), which
   frame_cases.py's PAIRS, two pairs side by side each mirrored about its own
   axis, checks on both PDKs. The pictures depart from section 3's where it says
   ("**Built**" there). The proto drops `second_stage`, `source_rows`,
   `driver_rows`, `source_bottom_tap`, `frame_alignment`, `pair_columns` and
   `load_columns`, and `compensation_extra_gap` for `compensation_gap`, the
   least gap between the compensation and the rows beside it; the composition
   sweeps go, and `miller_ota_routing_test` keeps the rows engine's composed
   plan as its own, until step 9.
8. **`current_dac`'s picture**, independent of the rest. *Evidence:* as 7.
   **Done** (commit 955e74c2f): its README gives the evidence.
9. **Deleting the rows engine's routing**: `//ledare/layout/rows:rows` and
   `:boundary_test`; `//ledare/layout:frames` and `:connections`, whose
   `frames.check` and `connections.check` check its compositions in `finish`,
   with their tests and cases (`composition_test`, `composition_check_test`,
   `connection_test`, `attachment_test`, `composition_cases`,
   `connection_cases`), keeping `connections.joined` and `covered`, which
   `Layout.connect` uses; `Layout.rows`, `stack`, `plan`, `DrawnRows` and
   `DrawnComposition`; plan.py's routing statements; the tests that draw with
   the rows engine as a fixture, ported to native rows or deleted with it; and
   decisions/rows.md's entries on its routing. layout.md's "Plans" goes, but
   first its "Pins and the edges a parent joins" and "Stated pin positions" move
   out of it, as pictures.md, writing_a_block.md and layout_coverage.md link to
   them and pictures use them, and the links to `layout.md#plans` (concepts.md,
   layout_coverage.md) are repointed. *Evidence:* `bazel test //...` and every
   block's golden unchanged. **Built** (commit 6e86266a7): every block's golden
   is unchanged, and the picture layouts' size variants' change only in their
   errors' wording (a device's places "in the rows", where there is no plan).
   `Layout.connect`'s `joined` and `covered` moved to `geometry`. Beyond the
   step's list, what of the placement only the engine used went too: plan.proto
   and every plan statement but the rows' declarations (`row`, `tap`) and native
   placement's errors, so that plan.py keeps 400 of its 3,900 lines;
   `dimensions`, but for the clearance from the axis that a mirrored row's
   halves keep (`building.axis_clearance`); `mirroring`'s segments,
   `planning.lost_nets` and `checking`'s check of ports; and the checks of plans
   that `finish` ran (`techniques.misplaced`, `uncleared`, `unshielded`,
   `unspaced`, and `pinning.unplanned`). The engine's own tests, and
   `shields_test`, `spacings_test`, `preamp_plan_test` and
   `miller_ota_routing_test`, went with it. The tests that drew with it as a
   fixture draw native rows, routed from pictures where they need a finished
   cell (`ledare/layout/inverter_case.py`), and so do Ledare's test blocks
   (`layout_size_test`, `known_failure_test`, `variant_test`), whose golden
   files changed. `rows_check_test` checks its matrix of rows with DRC,
   unrouted, and via stacks and wires between blocks with DRC and LVS; dummies
   tied where they are keep LVS on rows of their own
   (`routing/pictures/dummy_cases.py`; decisions/rows.md, "A matrix of rows is
   checked with each PDK's signoff DRC, unrouted, ..."). decisions/rows.md keeps
   the placement's entries; "Nets that cross the axis cross on four `m2` tracks,
   ..." moved to decisions/routing.md, as pictures draw that crossing.
   layout.md's pin sections are its "Pins".

## 6. Decisions

The user agreed to these on commit 589360fe7.

1. **Frames are built**, and the Miller OTA keeps its composition on gf180mcuD.
   One stack (`OWN_ROWS`) would still put the compensation beside the stack, as
   `_compensation` does and the sky130A drawing shows, so it needs frames with
   gaps stated too and saves at most step 6; keeping the compensation as a
   passive row of the stack would put it above or below the core, a taller
   layout that nobody has measured. Under the rows engine, one stack is 34.6 %
   larger than the composition (2929.65 against 2177.25 µm²), figures that
   pictures would shrink both; and other blocks (a comparator with its
   preamplifier, two-stage amplifiers) will place stacks side by side.
   *Rejected:* one stack on both PDKs.
2. **Several frames' rows may share a line**, the margin positional. Rows of
   different frames on one line say nothing about their heights; sharing lets
   rows that do stand at one height (the aligned top taps) be joined by a
   straight run, and keeps the picture compact where they don't
   (`substrate, driver_0`). *Rejected:* one row per line.
3. **Frames align at their top or bottom rows, or at a named row's rail in
   each** (`align=("ground", "rz")`), the rails' middles level, so that two
   rails stand at one height and join straight. The blocks need all three: the
   gf180mcuD frames at the top, and on sky130A the core's ground rail and the
   compensation's resistor's tap's, which aligned at their rows' bottoms stood
   50 nm apart, as a resistor row's envelope holds its tap's implant (step 7,
   which built it, commit 1104ded4f). *Rejected:* the ground rail drawn taller
   to meet the resistor's (`rail_widths`), a number for one PDK's implant.
4. **The preamplifier's loads stand together on the axis**, one passive row, as
   matched resistors are drawn: their matching asks for them next to each other
   (concepts.md, "Symmetry and matching"), and its spec after layout decides
   whether the outputs' longer wiring costs bandwidth. *Rejected:* apart over
   the output columns, as today, which section 1's rejections rule out (a pair's
   halves apart by a stated distance, and passives as frames of their own);
   drawing it would reopen them.
5. **One Miller layout per PDK**: gf180mcuD's three frames, sky130A's stack and
   compensation; `ROW_ENDS` and the composition sweeps' baselines dropped, their
   results staying in the README. Few variants, and a picture is per PDK here
   anyway. *Rejected:* a picture for every `second_stage` on both PDKs.
6. **Symmetry across frames waits for a block that needs it**, designed as
   section 1 says. *Rejected:* building it now, untried.
7. **Each port draws one layout, and drops the block's other layout
   alternatives**, whose fields it removes (decisions/blocks.md, "A parameter
   that no layout of the block draws is deleted from its proto"), so that a
   sweep or a parameter file that names one fails to parse rather than drawing
   the same picture for each variant. Few variants: each alternative kept is
   another picture to draw, test and keep, and the sweeps' comparisons stay in
   the READMEs. *Rejected:* a picture for each alternative that the rows engine
   draws. So:
   - the Miller OTA drops `second_stage`, as decision 5; `source_rows`,
     `driver_rows`, `source_bottom_tap` and `frame_alignment`, each picture
     drawing gf180mcuD's file's values (2, 1, true, top); and `ANY` of
     `pair_columns` and `load_columns`, which `miller_ota_layout_test.py` draws,
     as the pictures state `clear`. It keeps `stage_gap`, the least gap between
     the core and the second stage, and replaces `compensation_extra_gap`, an
     addition to the lane's room, by a least gap between the compensation and
     the rows beside it, the core's on sky130A and the second stage's on
     gf180mcuD, in a field of its own, so that the old one's meaning doesn't
     change unseen; the sweeps that vary it (`sky130A_spacing`, 0 to 7 µm, and
     `sky130A_1pf`, 0 or 5 µm) are restated in it.
   - the resistor-load preamplifier drops `outputs_reach`, drawing `TOP`, where
     the schematic joins the outputs, so concepts.md's example of a choice that
     a block offers in its parameters ("as the resistor-load preamplifier does
     for how far its outputs' pins reach") changes, to one that a picture block
     keeps, the StrongARM's stated pin places (`pins`); and `replica_bias` and
     `tail_rows`, which the bias sweep's `replica_bias: false` and
     `tail_rows: 1` varied, its picture drawing the selected circuit's rows, the
     replica and the tail in two, the comparison staying in the README.
   - `current_dac` drops `placement`, `dummies`, `turning` and `clear_columns`,
     which its layout sweeps varied (`GROUPED`, `0`, `SOURCES_TO_TAPS` and
     `OPEN`, `false`), its picture drawing the parameter files' choices (common
     centroid, a dummy at each end, pairs facing, columns clear), the sweeps'
     results staying in its README.

Dummies are left as they are: the preamplifier's rows keep theirs, which native
placement draws, and no row gains any.

## Blocks of blocks

A block that places other blocks and routes between them would be another kind
of frame, an instance, whose terminals are its cell's pins and whose bound is
its cell's: the lowering already takes pin windows and obstacles as shapes, and
lands a via on a pin. routing_pictures.md sketched it on the buffer, two
inverters joined on `m4` (the order of the inverter's pins illustrative):

```text
              X1                          X2
          ( vss a  y vdd )           ( vss a  y vdd )
          (  ║  ║  ║  ║  )           (  ║  ║  ║  ║  )
vdd    ┅┅┅┅┅┅┅┅┅┅┅┅┅┅┅•┅┅┅┅┅┅┅┅┅┅┅┅┅┅┅┅┅┅┅┅┅┅┅┅┅┅•┅┅┅┅ @vdd
          (  ║  ║  ║  ║  )           (  ║  ║  •┅┅┅┅┅┅┅┅┅ @y
          (  ║  ║  •┅┅┅┅┅┅┅┅┅┅┅┅┅┅┅┅┅┅┅┅┅┅┅•  ║  ║  )
     @a ┅┅┅┅┅┅┅┅•  ║  ║  )           (  ║  ║  ║  ║  )
vss    ┅┅┅┅┅┅•┅┅┅┅┅┅┅┅┅┅┅┅┅┅┅┅┅┅┅┅┅┅┅┅┅┅•┅┅┅┅┅┅┅┅┅┅┅┅┅ @vss
```

An instance is a box named above its first line, its pins labelled by the
child's port names in the order of its pin columns (which only the child's
layout knows, so explain would print it), and the parent's wiring runs over the
boxes. Nothing here needs it: blocks of blocks compose by placement (layout.md,
"Cells that abut their neighbours"), and the buffer's `connect` draws what this
picture says; a picture pays off where `connect` can't route, such as a net on
two tracks or a balanced crossing. With frames, a box is a frame's row, and
several stand on one line.
