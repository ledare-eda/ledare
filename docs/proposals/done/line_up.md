<!--
SPDX-FileCopyrightText: Lumiary AB
SPDX-License-Identifier: Apache-2.0
-->

# Proposal: `line_up` places a row of cells across by its pins

Status: implemented. Step 1, the placement, is in PR #381, and step 2, the
words, in PR #384. Proposed on 2026-12-08, from a feature request of the
downstream SAR ADC project and a discussion with the user, whose decisions are
recorded in [The user's decisions](#the-users-decisions). Its questions of
symmetry and of the rows that span a frame were answered by reading the code;
nothing was run for them. The block fixtures' track between the rows widens
their gap on gf180mcuD alone, where the drawing places the rows again; on
sky130A the rows stand as placed, as `placing`'s do.

## What

A new statement, `line_up(a, b)`, in stick diagrams (`.stk`) and procedural
layouts (`.stk.star`). It moves row of cells `b` across so that the middle of
its pins on a net stands at the middle of row `a`'s pins on the same net. It is
`meet` without the touching: the move is the same, and the rule that the pins
join is gone.

```python
upper = cells("upper", "XSH XDAC")
lower = cells("lower", "XDRV")
line_up(contact_set("upper", "bot11"), contact_set("lower", "bot11"))
place_rows([upper, lower])
```

- **It moves rows of cells only.** Each row is placed as today, its middle on
  the frame's axis; `line_up` then moves `b`'s row, as `meet` does
  (rows/instances.rs, `met`).
- **It joins nothing.** The rows stack by the rules between their shapes, as any
  two rows do, and the wire that the diagram or script writes on the net joins
  the pins, now short.
- **It names no coordinate.** The row follows the pins. When a child's layout
  moves its pins, the parent's row moves with them.
- **No word changes meaning.** `contact_set`, `left` and `right` are accepted by
  one more statement. Only the sentence that a row of cells stands with its
  middle on the axis gains "unless a `meet` or a `line_up` moves it".

## Why

The downstream converter places its DAC driver's row (513 x 41 um) under its
capacitor array (926 x 469 um). The array's bottom plates leave by trunks at the
right end of its bottom edge, x 883 to 922 um of 926. Every row of cells is
centred on the axis, so the driver stands under the array's middle, and the most
significant bit's m4 track is 607 um long where 39 um would do. That plate is
112 pF and its driver 5 to 7 ohm, and the extra track adds 4.6 ohm at 12 um
wide, as much as the driver.

Nothing moves a row across today, except where its pins touch another row's:

- **`meet`** needs neighbouring rows, their gap pinned at 0, pins on one layer
  and metal that touches. A driver's output and a plate's trunk are not drawn to
  touch.
- **Frames side by side** take rows of cells, but stand beside each other, never
  one under a corner of the other.
- **`left_of`, `above` and `most_gap`** order the routing's items. Rows of cells
  are rigid by the time the lowering solves.

The report found no workaround that keeps the children's layouts. A filler cell
in the narrow row needs a block whose only purpose is its width, and drawing the
driver's row in another order still leaves the centred row's track some 200 um
long.

## Scope

In scope: rows of cells in one frame, in stick diagrams and procedural layouts,
in the rows' placement and the drawing program's placing again.

Out of scope:

- **Passive rows and rows of transistors.** Their places across come from their
  own rules and symmetry, and nothing has asked to move them.
- **Rows of two frames.** Frames side by side are placed against each other by
  their gaps and `align`; a row of one frame lined up with a row of another
  frame would be a statement about the frames, not the rows.
- **Lining up by an edge** (`b`'s right end at `a`'s), for rows that share no
  net. See [Left for later](#left-for-later).

## Where the code stands

- **The move.** `met` (rows/instances.rs) places each row that meets move, once
  the rows that its meets read stand, by the one `dx` that puts the middle of
  each of `b`'s pins at the middle of one of `a`'s, pairs taken left to right,
  each pair on one layer; then it recomputes the row's bound (`bounded`). It
  refuses where twice that `dx` is an odd number of grid steps, so the middles
  stand half a step apart. Its refusals are listed in
  [routing.md, "A meet places its `b` row, ..."](../../internal/decisions/routing.md#native-rows-and-frames).
- **The touching.** Everything after the move is about touching: `met_no_cuts`
  carries a pin's refused cuts to the pins it meets; `neighbours`
  (rows/native.rs) refuses rows that aren't neighbours, in either order, or
  whose gap isn't pinned; the stacking keeps no space between a meet's pins'
  metal; the drawing step's `met` (draw/applied.rs) checks, on `Expanded.meets`,
  that the pins touch, with no notch or neck. The authored words ask more than
  `neighbours`: `a`'s row above `b`'s, and the gap pinned at 0.
- **The words.** Stick reads `meet` in frontend/read.rs, resolves it in
  frontend/resolve.rs, holds it as `StatementKind::Meet` (frontend/variant.rs),
  matches it in frontend/evaluate.rs and expansion/statements.rs, checks it in
  frontend/checks.rs (`meet`: rows of cells, one net, a half for a mirrored `b`,
  neighbours in one frame, the pinned gap, one meet per set), writes
  `Declarations.meets` in expansion/declarations.rs and `Expanded.meets` for the
  drawing step's check; frontend/print.rs prints it. The procedural host reads
  it in procedural/cells.rs and checks the pinned gap in procedural/rows.rs.
- **The copies of the declarations.** Two paths build a `Declarations` of their
  own and copy `meets` field by field: the normalizer `declared`
  (rows/from_message.rs) and the lowering's placing again (draw/lowering.rs),
  which rebuilds the declarations with the gaps as solved. A third converts them
  into the placement's inputs, handing the meets to single-frame and multi-frame
  placement apart (rows/messages.rs).
- **Python.** rows/native.py and rows/from_message.py still carry
  `Declarations.meets` for their tests. The placement that blocks build with is
  Rust (rows/from_message.rs).

## The design

### The statement

In a stick diagram, among the layout's `statements`:

```
line_up(a: ContactSet, b: ContactSet) -> Statement
```

In a procedural layout, a call before `place_rows`, with no keywords:

| Word | By position | By keyword |
| -- | -- | -- |
| `line_up` | two `contact_set`s, `a` of the row that stands and `b` of the row that moves |  |

`a` stands and `b` moves. Either may be above the other, and other rows may
stand between them.

### What it checks

| Check | `meet` | `line_up` |
| -- | -- | -- |
| Both sets of rows of cells, each set existing | yes | yes |
| One net in both sets | yes | yes |
| `b` a half where its row is mirrored, moving with its image | yes | yes |
| A lone cell on its own axis not moved off it | yes | yes |
| Both rows in one frame | yes | yes |
| Two statements that move one row agree | yes | yes, across both words |
| No cycle of rows placing each other | yes | yes, across both words |
| `a`'s row right above `b`'s, nothing between | yes | no |
| Their gap pinned at 0 by `exact_gap` | yes | no |
| Each set in one statement | yes | no |
| Equal numbers of pins, spaced alike, each pair on one layer | yes | no |
| Pins touch, no notch or neck, cuts carried across | yes | no |

`line_up` asks for no join and no exception from the rules. Where its two rows
are neighbours and their gap is pinned at 0, two of their cells may still stand
edge to edge where both state `abut` and the seam holds, as any two rows of
cells do (layout.md, "Rows of cells"); the moved row is placed and stacked by
the ordinary rules.

### What it moves

`line_up` moves what `meet` moves today, and nothing finer:

| `b`'s row | `b` names | What moves |
| -- | -- | -- |
| No axis: `cells("X1 X2")` | the row, `contact_set(row, net)` | the whole row, by `dx` |
| Mirrored: `cells("XP \| XN", mirrored = ["XP"])` | a half, `contact_set(left(row), net)` or `right(row)` | that half by `dx` and the other by `-dx`, so the halves spread apart or close up as images and the row stays on the axis |
| Mirrored, named whole | refused | it would leave the axis |
| A lone cell with an axis of its own | refused unless `dx` is 0 | its axis stays on the frame's |

A row's cells stand side by side as one; no statement moves one cell of a row,
or one half without its image. A set is all of its row's or half's pins on its
net; `inner` and `outer` aren't taken. Where a lone cell on its own axis is to
stand under another row's pins, the other row is lined up with it instead: with
`meet` only where the lone cell's row is above, as `meet`'s `a` is the upper
row; with `line_up` in either order.

### Where it moves the row

A set's middle is halfway between the middle of its leftmost pin and the middle
of its rightmost pin, pins on every layer counted; one pin's middle is its own.
`b`'s row moves by the `dx` that puts `b`'s middle at `a`'s. Pins' middles, not
their edges, are what `meet` lines up, so where `meet` could pair two sets,
their pins' middles at one offset from each other, both words ask for the same
`dx`, whatever the pins' widths.

`meet` needs pairs, because pins touch one to one. `line_up` doesn't: a plate's
trunk drawn as two pins and a driver's output drawn as one should still line up.

The two middles may stand a fraction of a grid step apart: a set's middle is a
quarter of a sum of four edges. Where `dx` isn't a whole number of grid steps,
it is rounded towards zero to one. `meet` refuses where its pins' middles stand
half a step apart, because they must coincide; a fraction of a step costs
`line_up` nothing.

### With `meet`

Both words move rows of cells by pins, so the rows' placement places them in one
order, each row once every row that its statements read stands:

- A row moved by a `meet` and a `line_up` by different amounts is refused,
  naming both statements, as two meets that disagree are today.
- A cycle of rows placing each other, through either word, is refused.
- A row may be lined up and then meet another, or the other way round.

### What stays `meet`'s

`meet` stays a word of its own, and its docs describe it as a `line_up` whose
pins touch: the same move, with its pins paired one to one, and the join made by
touching instead of by a wire. What it adds is what `line_up` can't state:

- **The join.** A meet's pins are joined where they stand, and no wire of the
  routing joins them. A `line_up` joins nothing: the diagram's or script's own
  wire joins its pins.
- **The stacking's exception.** The rows stack with no space between a meet's
  pins' metal. `line_up` with `exact_gap(a, b, 0)` neither asks for nor promises
  touching: where the two rows' cells abut and their seams hold, exported metal
  may meet by the ordinary rules of abutment; where they don't, the stacking
  keeps the rules' spaces between the rows' shapes, and the pins stay apart.
  Pins whose metal touches at a seam that holds are joined by the abutment; pins
  left apart need a wire written to join them.
- **The checks of the join.** Pins paired one to one, each pair on one layer,
  the cuts that one pin refuses carried to the pin it touches, and the drawing
  step's check that they touch, with no notch or neck.

### Under left-to-right symmetry

A whole row moved off the axis is no longer its own image about the frame's
axis. `line_up` adds no rule for that: what holds a moved row's pins today, for
a `meet`, holds them for a `line_up` too.

- **In a diagram,** a `mirror_x` takes `nets`, `columns` and `within`, and no
  `about` (a two-contact `about` is `half_turn`'s): it mirrors about the frame's
  axis, or a mirrored row's `|`. The front end pairs a row of cells' sets by
  nets alone, as it knows no child's pins. The expansion pairs each pin with the
  pin at its mirror place as the rows place it, and lists a pin with none there
  in `Expanded.unpaired`: listed, never refused, and printed by the build's
  expand step (stick_expand.rs; stick_format.md, "The symmetry statements and
  their listed points"). A listed pin also keeps a statement whose
  correspondence comes out empty from being refused. So a whole row lined up off
  the axis under a `mirror_x` draws, its pins that then have no image listed.
- **In a script,** `correspondence` and `image` take their centre from `about`,
  two terminals, which move with their row, or leave x free. `correspondence`
  checks at the call that `about`'s two terminals, and each pair of terminals,
  stand at mirror places about that centre as the rows place them, and refuses a
  pair that doesn't (procedural/correspondences.rs, `check_images`). `image`
  checks what it attaches and writes a correspondence into the graph, which the
  lowering holds (procedural/things.rs; routing/lowering/passes/graph_rows.rs):
  a pair that the rows' places contradict is found there, not at the call.
- **The schematic's pairs are safe already.** They need a mirrored row, whose
  whole move is refused, or a lone cell on its own axis, whose move off it is
  refused, so the symmetry test and left-to-right fill never meet a moved pair.

### Rows that span the frame

A tap row in a frame without transistors spans the frame's rows of cells, "each
tap a substrate tie" (rows/native.rs, `place`). Its ends are the leftmost and
rightmost edges of those rows' boxes, as the rows stand after `met` has moved
them, and not centred on the axis, as a frame of passive rows' taps are. So a
tap row follows a row lined up off the axis, and covers it. In a frame with
transistors, tap rows span the transistors' rows, and a row of cells may stand
wider than them, moved or not, as today.

Passive rows and rows of transistors stay centred on the axis. The frame's box
covers every row where it stands, so a row lined up past the others widens the
frame, as its author asked.

### The declarations

A new message beside `Meet` in declarations.proto, sharing its `PinSet`:

```proto
message LineUp {
  PinSet a = 1;
  PinSet b = 2;
  // The place that wrote it; unset for nowhere.
  optional string source = 3;
}
```

and `repeated LineUp line_ups` on `Declarations`. The checks of a meet's join,
the stacking's exception, the cuts carried across and the drawing step's touch
check on `Expanded.meets`, stay as they are and never see a `line_up`;
`Expanded` gains nothing. The paths that rebuild declarations copy `line_ups`
beside `meets`, or a lowering's placing again would drop them and draw the row
back on the axis: `declared` (rows/from_message.rs) and the lowering's placing
again (draw/lowering.rs). The conversion into placement's inputs
(rows/messages.rs) hands them to single-frame and multi-frame placement alike.

## Steps

Each step is a PR that leaves the tree working and records its decisions in
`docs/internal/decisions/` as it lands.

1. **The placement.** `LineUp` and `Declarations.line_ups`; rows/instances.rs
   places meets and line-ups in one order, its move and refusals as above; the
   paths of [The declarations](#the-declarations) carry `line_ups`, and
   multi-frame placement takes them as single-frame placement does. Tests in
   rows/instances_tests.rs: a narrow row lined up under the end of a wide one;
   `b` above `a`; a row between them; one pin against two; pins of unlike widths
   whose middles `meet` would pair, which both words move alike; middles a
   fraction of a grid step apart; a mirrored row's half with its image; a lone
   cell on its own axis refused; a `meet` and a `line_up` that agree, that
   disagree, and that form a cycle. In rows/native_tests.rs: a tap row in a
   frame of rows of cells spanning a row lined up past the others; a `line_up`
   within one frame of a multi-frame layout, and one across two frames refused.

2. **The words.** Stick: read.rs, resolve.rs, `StatementKind::LineUp` and every
   exhaustive match of statements (evaluate.rs, expansion/statements.rs),
   checks.rs, the expansion's declarations, print.rs. The procedural host:
   procedural/cells.rs and rows.rs. Fixtures:

   - `procedural_comparisons_test` gains a case of a diagram and a script that
     each state a `line_up`, their declarations compared with the new field's
     sources normalized, as the existing fields' are. Its expectation is its
     own: both its expansions have an empty `Expanded.meets`, which catches a
     `line_up` written as a meet by mistake, and the meet case keeps asking for
     a nonempty one. That test stops at the expansion and draws nothing.
   - A block fixture in `ledare/tests/stick_block_test` and one in
     `ledare/tests/script_layout_test`: two rows of cells of unlike widths, the
     narrow one lined up under the wide one's end, with a track between them
     whose room makes the lowering widen their gap, so that the lowering's
     placing again places the rows. Each is drawn on both PDKs and passes
     `finish`, DRC and LVS.

   Public docs and decisions as
   [below](#what-it-changes-of-the-docs-and-decisions). This proposal then moves
   to `docs/proposals/done`.

The downstream probe then states its `line_up`; that is its change, not a step
of this proposal.

## Acceptance

- Each block fixture draws and passes `finish`, DRC and LVS on both PDKs, and in
  its drawn cell, after the lowering's placing again, its lined-up sets' middles
  stand within a grid step of each other.
- The diagram fixture and the script fixture draw the same cell, and
  `procedural_comparisons_test` finds their declarations equal.
- Every existing `meet` fixture, `cells_dac` and the DAC comparator among them,
  draws the same cell as before.
- Each refusal of steps 1 and 2 names the statement's source and says what to
  write instead.

## What it changes of the docs and decisions

| Where | Change |
| -- | -- |
| [layout.md, Rows of cells](../../layout.md#rows-of-cells) | "the row's middle on the axis" gains "unless a `meet` or a `line_up` moves it"; the sentence on a meet's move gains `line_up`'s |
| [stick_format.md, Rows of cells](../../stick_format.md#rows-of-cells) | `line_up` among the statements that speak of rows of cells, with its signature and checks; `meet` described as a `line_up` whose pins touch, its own rules unchanged |
| [stick_format.md, Other statements](../../stick_format.md#other-statements) | A row of the statements' table |
| [stick_format.md, Each statement's checks](../../stick_format.md#each-statements-checks) | A `line_up` bullet: what reading, `resolve`, the declarations and the placement check of it; the drawing step checks nothing. `meet`'s bullet says its rows stand in one frame, not "a layout of one frame", as `checks.rs` allows a meet within one frame of several |
| [stick_format.md, Each variant checks](../../stick_format.md#each-variant-checks) | `line_up` beside `meet` under "Rows of cells' and fill statements"; `meet`'s "the layout of one frame" becomes its rows in one frame, as above |
| [stick_format.md, The symmetry statements and their listed points](../../stick_format.md#the-symmetry-statements-and-their-listed-points) | A row lined up off the axis under a `mirror_x` has its pins that then have no image listed, as a meet-moved row's are |
| [procedural_layouts.md, Rows of cells](../../procedural_layouts.md#rows-of-cells) | A row of the words' table and a bullet beside `meet`'s, which is described as a `line_up` whose pins touch |
| [routing.md, Native rows and frames](../../internal/decisions/routing.md#native-rows-and-frames) | A new entry beside the meet's: "A `line_up` places its `b` row across by the middles of two sets of pins, and joins nothing; ...", with its reasons and the alternatives below |
| [routing.md, Stick diagrams](../../internal/decisions/routing.md#stick-diagrams): "A row of cells has two statements of its own, ..." | Three: `line_up` beside `meet` and `pass_through` |
| [routing.md, Procedural layouts](../../internal/decisions/routing.md#procedural-layouts): "A script places its rows once, by the rows' crate, ..." | The request carries the line-ups that `line_up` stated before `place_rows`, beside the meets |

## Risks

- **A row lined up off a diagram's symmetry.** Under a `mirror_x`, a whole row
  lined up off the axis draws, its pins that then have no image listed and not
  refused. The author sees the listing in the expand step's output; the proposal
  relies on it, as `meet` does today.
- **A declarations copy that drops `line_ups`.** The row would be lined up when
  first placed and centred again by the lowering's placing again. The block
  fixtures force a placing again to catch it.
- **A stale intent.** `line_up` follows its pins, so a child that moves its pin
  to the far end moves the parent's row too, maybe past the array's edge. The
  author sees it in the layout view; nothing refuses it.
- **Two words for one move.** An author may reach for `meet` where `line_up` is
  meant, or the reverse. Each refusal of `meet` that `line_up` would accept
  (rows not neighbours, gap not pinned) says so.

## Not chosen

- **`meet` folded into `line_up`,** as `line_up(a, b, touch = True)` or as
  `line_up` with `exact_gap(a, b, 0)`. A flag would switch every rule of the
  word: pairing against sets' middles, refusing half a grid step against
  rounding it, neighbours and a pinned gap, the stacking's exception, the cuts
  carried across and the drawing step's check. One word would then hold two
  words' rules. Inferring touching from a pinned gap of 0 would make the join
  depend on a statement written for another reason, and give no place to refuse
  pins that were meant to touch and don't.
- **`meet(a, b, touch = False)`.** "Meet" promises that the pins touch, and
  every one of its rules would need "unless `touch = False`". A flag on `Meet`
  would also reach every reader of `Declarations.meets`, which would each have
  to skip the new kind.
- **An offset in nanometres.** It puts a coordinate in a format that has none,
  and goes stale when a child's layout changes.
- **The row's place across as a variable of the lowering's solve,** held by
  `left_of` or `most_gap` between two rows' pins. Rows of cells are rigid before
  the lowering runs; making their places variables changes the placement's whole
  order for what one move does.
- **Pairing pins as `meet` does.** It refuses a trunk drawn as two pins against
  an output drawn as one, which `line_up` has no reason to.
- **A set's middle as the middle of its span,** from the leftmost pin's left
  edge to the rightmost pin's right edge. Pins of unlike widths would then move
  a row otherwise than `meet` moves it for the same pins, and a `meet` and a
  `line_up` on one row could disagree where both mean the same place.
- **Refusing a fraction of a grid step.** `meet` must, as its pins coincide;
  `line_up`'s pins are joined by a wire, which a fraction of a step doesn't
  change.
- **Refusing a whole row moved under a diagram's `mirror_x`, at the statement.**
  The front end knows no child's pins, so it can't tell a move of 0 from
  another, and would refuse a `meet` or `line_up` whose pins already stand in
  place, as a `meet` that a seam needs may. A refusal of the resolved move would
  need the placement to report each row's move to the expansion, for a case that
  the expansion's listing already reports. A script's `correspondence` checks
  its pairs at the call, and an `image`'s are held by the lowering.
- **A filler cell** in the narrow row, the report's only workaround: a block
  whose only purpose is its width.

## Left for later

- **Lining up by an edge,** `b`'s left or right end at `a`'s, for rows that
  share no net.
- **Two nets,** `a`'s pins of one net and `b`'s of another. No case needs it
  yet; with one net, `line_up` shortens the wire that joins them.

## The user's decisions

The downstream project's agent filed the request: "A row of cells can't be
placed off the axis: a parent can't stand a small child under the corner of a
large one, so its wires run hundreds of micrometres further". The user, on
2026-12-08:

1. **The word is `line_up`:** "I like `line_up`." `stand_at` and `align_pins`
   were the alternatives; "align" already means levelling frames top to bottom
   (`place_rows(align = ...)`, `align_axes`).
2. **A proposal first,** rather than the docs or the code changed now.
3. **`meet` stays its own word** ("Re meet: Fair."), for the reasons in
   [What stays `meet`'s](#what-stays-meets), rather than becoming
   `line_up(..., touch = True)` or `line_up` with `exact_gap(a, b, 0)`.
4. **The open questions answered before the PR:** left-to-right symmetry and the
   rows that span the frame, now in the design, from reading the code.
5. **Reviewed by Sol xhigh** until approved, the user to be asked before rounds
   of corner cases. Its first round showed the first draft's static refusal
   under `mirror_x` refusing valid layouts; the draft now keeps today's listing
   instead (see [Not chosen](#not-chosen)).
