<!--
SPDX-FileCopyrightText: Lumiary AB
SPDX-License-Identifier: Apache-2.0
-->

# Proposal: the lowering decides once, by an objective that trades within bounds

Status: decided by the user on 2026-11-20 and, for questions 4 and 5, on
2026-11-21 ([Decided](#decided)). Steps 1 to 4 are built ([Steps](#steps)): step
1 by 010cff90c, step 2 by ccd2bffc9, step 3 by commit 17da50180 and step 4 by
commit cf0522df1, whose drawing request checks and draws the decided point,
which moved no block's layout and two of Ledare's fixtures among equal optima,
its costliest decide pass the folded cascode's, 50.5 units. Of Part 1, the first
request whose decide pass leaves every row where it stands still assembles its
draw pass again on those rows, which checks and draws the point as a drawing
request's does, rather than drawing from the decide pass's own model, whose rows
stand free. Step 6 has measured the objective's variants on every block layout
([Step 6: the objective, measured](#step-6-the-objective-measured)): at K = 100
the box moves 8 of the 45 layouts, each to a smaller or nearly equal cell, and
without the line ends the padless ends and DMF.5's findings double, so the line
ends stay. Step 7 is built by commit 7bfca6948: the decide pass's lengths are
one level at K = 100, the line ends kept before it, which moves the 8 layouts
that step 6 measured, the buffer, which places the inverter's cell, and the
procedural voltage divider on gf180mcuD, which step 6 didn't draw. Step 5 is
built by Commit 21094c6fa: a ring's conductor pieces reach the next row in the
decide pass's model, which holds clear of the column the via that on gf180mcuD
it stood in the opening, and every golden draws byte for byte. Step 8 is built
by commit f6c15779c ([Step 8 in detail](#step-8-in-detail)): the end pads' room
holds two vias stacked at one point to one axis, which removes the 36 crossed
stacks of the gf180mcuD layouts, moving 15 of them, each to a cell as small or
smaller. Every step is built. Written on 2026-11-20 from a study of the
lowering's code at c5894ed1b and from measurements on the 45 block layouts that
lower, which [the appendix](#appendix-the-measurements) gives with their
commands, and revised after commit 83b775444: the decide pass's one complete
solve in place of a settled second stage, the guard rings investigated, and the
probes published. It follows [lowering.md](lowering.md), whose steps made the
lowering one pure solve with open choices, and it answers what that proposal
left: the solve is run in stages whose models differ, and its objective was
never examined.

## The premises

The user's, which every decision here keeps:

1. **Determinism and overridability come first.** The objective is geometric and
   will never coincide with every block's electrical goals, so the statements
   that a designer writes are part of the design, not a repair. Every choice
   that the lowering makes can be stated, and stating it draws the same cell
   ("pinned equals derived").
2. **Within that, the rules are to be reasonable geometrically.** The objective
   is strictly lexicographic, and spends without limit on one term before it
   reads the next.
3. **Solving in stages has caused subtle faults,** where what a stage called
   optimal wasn't. This is the more important half.

## Why

- **Pinned doesn't equal derived for a pad's side.** The folded cascode, drawn
  from its stick diagram, draws another cell when six of the sides that its
  drawing reports are stated back. `derived_gaps_test` excepts them
  (`UNREPRODUCED_SIDES`), and
  [decisions/routing.md](../../internal/decisions/routing.md#routing-statements),
  "A pad's side is stated by `side`, ...", records the limit. A first repair,
  the decide pass's sides carried into the draw pass, broke six of Ledare's own
  invariant tests and was dropped.
- **The cause is not the sides.** The draw pass is described as "the lowering
  with every choice stated on the rows pinned". It isn't: it assembles its
  constraints again, and reads some of them otherwise than the decide pass did.
  In 3 of the 45 layouts it draws a shorter wire than the decide pass proved
  least, by 60 nm, 75 nm and 13.1 µm. The folded cascode is the third, and its
  six sides are the only ones of the 83 that the 45 layouts report at which the
  drawing stands on another side than the decide pass's point did
  ([What the passes disagree on](#what-the-passes-disagree-on)). So the orders
  and the gaps that the decide pass took were the best of another problem than
  the one drawn.
- **The objective spends without bound.** The mirror bank on sky130A, without
  the contact orders that its port stated to work around it, takes 32.8 µm more
  wire to stand 5 nm lower, and its crossing columns stand 7.7 µm from where the
  port had to state them. Any exchange rate from one to a thousand nm of wire
  for a nm of height draws the layout that the port had to state
  ([Bounded trades](#bounded-trades)).
- **Two things count in no level:** the cell's width, and a via's orientation
  against the via stacked on it. The voltage divider's cell came 400 nm wider,
  10 % in area, for 155 nm of wire, until its diagram stated its cuts.
- **A third that the ports read so is the objective's doing.** The low-offset
  OTA's `x` and `out` columns stand at ±4.62 µm, where its picture had them at
  ±0.515 µm, because the picture's place costs 220 nm of height and 2.4 µm of
  wire. No level is missing there: the place is the block's to state.
- **One level may no longer earn its cost.** The line ends were a proxy for the
  end pads' room, which the lowering now keeps as a constraint. The level still
  costs the current DAC 7.7 µm of height on gf180mcuD, 14 %.

## Scope

Two parts, the first the more important:

1. **One decision.** What solves the lowering runs, which of them choose again
   what an earlier one chose, and how each choice comes to be made, and held, in
   one solve on one model.
2. **The objective.** What each level stands for, what is missing, and whether
   its strict order gives way to a bounded trade.

Out of scope: topology, layers and detours, which stay above the lowering; a
lowering that models specs, which
[decisions/routing.md](../../internal/decisions/routing.md#routing-on-placed-terminals),
"The lowering's input, the IR and the statements, and its definition of
optimality are a stable contract ...", rejects; the rows' placement, which stays
the caller's; and the lockfile of lowering.md's step 7.

## Decided

The user's decisions of 2026-11-20, and of 2026-11-21 for questions 4 and 5,
each as this proposal recommended it. The numbers are the questions'; what each
rejects is under [Not chosen](#not-chosen).

01. **The decide pass decides everything in its one solve, and the drawing
    request draws that solve's point** ([Part 1](#part-1-one-decision)). It is
    the only way found in which each choice is made once, on one model. It takes
    45 % more solver work over the 45 layouts, 49.6 units on the costliest
    against a budget of 110, and in 40 of them it draws today's cell.
02. **Where the decide pass's model and the draw pass's differ, the drawing
    holds the decide pass's bounds.** It needs no new modelling, and lengthens
    three layouts' wires by what their draw passes gained, 13.1 µm of the folded
    cascode's 2.1 mm. Bounds exact for each option come later, and only if step
    6 shows gaps that they would narrow.
03. **The sides' ties are broken after the gaps':** the key's kinds are a room,
    an order, a gap, a side, where the contract's key now says a room, a side,
    an order. After the orders and the gaps, a side's tie leaves them the points
    that they were broken over, so today's rooms, orders and gaps stay as they
    are.
04. **The lengths are one level at a fixed K = 100: K × (the box's height + its
    width) + the wire length,** in place of the rows' span's levels before the
    wire length (decided on 2026-11-21, [Bounded trades](#bounded-trades)). It
    is better than what it replaces: the trade is bounded both ways, the cell's
    width counts, and measured on every block layout
    ([Step 6](#step-6-the-objective-measured)) it moves 8 of the 45, each to a
    cell of less area but the mirror bank's on sky130A, 0.3 % more, loses no
    layout and none of the 111 size variants that draw today, and draws the
    stated cells of the mirror bank, the voltage divider and the resistor preamp
    without the statements that their ports wrote against strict order. The
    user's caveat: an objective without a semi-arbitrary number would be nicer,
    but may be inevitable; none is sought now, and K is revisited only if it
    proves a problem.
05. **The line ends stay a level, after the single cuts and before the lengths**
    (decided on 2026-11-21, [The ends](#the-ends)). They were to be dropped only
    if no more ends were left padless without them, and step 6 counts twice as
    many: on the 23 layouts on gf180mcuD, the padless ends go from 421 to 844
    and DMF.5's findings from 396 to 828. The end pads' room that the lowering
    keeps since commit f52b666f5 doesn't hold what the level holds. What the
    level costs, 4.0 % of the 45 layouts' area and 14 % of the current DAC's on
    gf180mcuD, is what the pads that DMF.5 asks for cost; a block that would
    rather have the area states its rooms or `no_end_pads`.
06. **The coordinates' ties stay as they are,** each as low as it can be, in the
    graph's order. The low-offset OTA's columns aren't theirs to place, and no
    other case is known of the rule costing a block.
07. **Crossed via stacks are the end pads' room's to hold, released by
    `no_end_pads`, and no term of the objective.** A cross that G13 can't pad is
    the guideline's matter, which the lowering holds by default and a block
    releases with a reason, as commit f52b666f5 has the pads' room.
08. **The single-cut pass keeps its two solves.** They choose nothing that a
    later pass reads, and the early conflict and the room read them.
09. **Steps 1 to 4 are built now, and steps 6 and 7 once step 5 of
    stick_blocks.md is done.** Every port meets the staged solves, and no port
    should chase an objective that moves.
10. **The rings' pieces join the model after step 4, by one change in the rows'
    crate, which its thread agrees first.** No layout needs it, as the three
    with rings draw their decided points as they are
    ([The rows placed again](#the-rows-placed-again)).

## What the code does today

### The solves of one layout

A layout's lowering is a first request and, where its solve moves the rows, a
drawing request (`passes::first`, `passes::drawing`). Each pass assembles its
constraints from the request (`assembly::lower`), then solves. A solve is one
call of the native solver that runs its levels in turn, each a CP-SAT solve from
the point before it with the levels before it held at their optima, and then its
ties, each as low as it can be, a run of up to 24 binaries one solve (cpsat.cc).

|  | Solve | Its model | Minimises, in order | Breaks the ties of | Gives the next |
| -- | -- | -- | -- | -- | -- |
| 1 | Single-cut pass, first solve (`Constraints::decide`) | every via one cut; the rows' offsets free, each gap at least its least, no statement of a gap, a room or a side | the rows' span, the wire length, the bounded edges | the open orders, the rows from the bottom up | the rows held where it put them |
| 2 | Single-cut pass, second solve (`Constraints::solve`) | the same, the rows fixed | the wire length, the bounded edges | every coordinate | what it would draw, of which `room_targets` reads how many cuts each via has, and no coordinate; a conflict ends the request with its room |
| 3 | Decide pass (`Constraints::decide`) | each choice of cuts every way, its pads and rooms bounded by all its options; the rows free; the statements' bounds after the discovery | the connections by one cut, the line ends, the rows' span (frames: height, then width), the wire length, the bounded edges, the choices not preferred | the rooms, the orders, the gaps from the bottom up; not the pads' sides, the latch-up steps, the places by matched gates, the frames' sides or any coordinate | the decision: each room, order and gap, the arrays' selection and the crossings |
|  | The rows placed again | the caller's, `Snapshot.widened` |  |  | the rows and every shape drawn before the routing where the placement puts them, which isn't a rigid move |
| 4 | Draw pass (`Constraints::solve`) | assembled again on the rows as placed, pinned; each choice at its one option; the decided orders stated | the wire length, the bounded edges | the pads' sides, left, right, below, above; then the edges, the pulls and each node's x and y | the drawing; then the choices settled, the fills and the cuts realised, and the separations proved |
| 5 | A room (`room_of`, `needed_room`), only on a failure or a request | every via one cut, the rows free | the span, then each row | the rows | a diagnostic, which no drawing reads |

Where the decide pass leaves every row where it stands, the draw pass runs in
the first request, on the same rows, and assembles again all the same. Before
each solve a pass derives part of its model by proofs on its own differences:
the orders' candidates, the arrays' selection and what crosses a matched band in
the discovery problem, which no statement of a choice changes; and, after the
statements' bounds have joined, the pads that a room brings near another shape
(`sides::near_sides`) and each landing's bound by native metal in its lane
(`graph_rows::access_bounds`).

On the 45 layouts the decide pass takes 89 % of the work, the single-cut pass 7
% and the draw pass 4 %; the current DAC's passes on gf180mcuD run 59, 29 and 51
CP-SAT solves, the folded cascode's 153, 34 and 159.

### Where a later solve chooses again

Each is a place where pinned may not equal derived, or where a stage's optimum
is not the drawing's.

|  | What | Chosen or assumed in | Chosen again in | Seen |
| -- | -- | -- | -- | -- |
| R1 | A pad's side of a shape that its room brings it near | the decide pass, by binaries that no tie breaks and no decision keeps | the draw pass, which reports it; a statement holds it in both | 6 of 83 reported sides stand otherwise than at the decide pass's point: the folded cascode's |
| R2 | The wire length and the bounded edges, among whose optima the decide pass breaks its ties | the decide pass | the draw pass, on its own model | shorter in the drawing in 3 of 45 layouts |
| R3 | Which pads have a side to choose | each pass's own proofs | each pass | 2,191 open pairs in the decide passes, 83 in the draw passes; the folded cascode's decide pass holds 1,351 side binaries, and 1,319 with its gaps pinned |
| R4 | A bound that a pass reads for a choice's option | the decide pass, as a row of the option, or at the bound of all options | the draw pass, at the one option, by its own proofs | a landing's bound 75 nm and 15 nm looser in the drawing; a completed order's distance 280 nm looser |
| R5 | A coordinate that the levels leave free | nowhere: the decide pass's point leaves it where CP-SAT did | the draw pass's ties | 276 of 6,673 nodes, in 21 layouts, stand elsewhere than at the decide pass's point, by up to 35 µm |
| R6 | A binary that no tie breaks: a latch-up step, a place by a matched gate, a side between frames' shapes | the decide pass's point | the rows' placement by its own rule; the draw pass | 8 binaries of latch-up steps, 376 of frames' sides and the keep-off's places, over the 45 |
| R7 | The shapes drawn before the routing | the decide pass, each moving rigidly with its row | the rows' placement | in every layout the implants and wells are drawn again; in the buck stage and the low-offset OTA the guard rings' pieces and contacts too |
| R8 | That the drawing can be proved | nowhere: the decide pass proves nothing | the draw pass | a decision whose drawing lacks a proof fails at the second request |

Two things that look like risks are not. The single-cut pass's two solves choose
nothing that a later pass reads: `room_targets` takes the vias whose connections
may be by one cut from the IR's connectivity, the rows' pieces and the count of
each via's cuts. And the arrays' selection, the crossings and the pairs ruled
out are carried in the decision, not found again.

Of the four kinds of choice that a block can state, three are derived and held
in the same solve: a room, an order and a gap are tie-broken by the decide pass,
and their statements bound the decide pass after its discovery. Only the side is
derived by one solve and held in another. But R2 and R4 reach all four: the
solve that derives them is not the one that draws.

### What the passes disagree on

The probe held the decide pass's model at its own decision and at each node
where the drawing stands, and asked the solver which rows can't all hold:

- **Inverter x3, sky130A:**
  `t_y_nmos.y/nmos.y.sd.2: access below native m1 (a)`. The decide pass's row
  for the room that it takes bounds the landing 75 nm lower than the drawing
  stands it.
- **Current DAC, gf180mcuD:**
  `t_ibias_r4.ibias/r4.ibias.gate.0: access below native m1 (xa)`, the same
  bound, 15 nm.
- **Folded cascode, gf180mcuD:**
  `order completed: ...quad2.inn.gate.1.via below inp_pin@t_inn_inp_quad2 ..., keeping the room of ...'s end pad on m2`.
  The decide pass keeps the pin 420 nm above the room's top; the drawing 140.
  Its tracks `fc0`, `fc3` and `t_f2_f1` stand 190 nm lower in the drawing, and
  there `ibias`'s diode vias' pads clear `fc3`'s wires from above, which the
  decide pass's point couldn't: it stood them beside the wires' ends. Those are
  the six sides.

So the six sides don't reproduce because the draw pass's model is looser, not
because of where the sides' ties are broken. A stated `above` is held in the
decide pass, on a model where `above` costs more than it does in the drawing,
and the decide pass then takes other orders. Pinning the gaps doesn't close the
difference: with them pinned, the three layouts' decide passes prove the same
least wire length as with them derived, and their draw passes beat it by the
same amounts.

This also explains why carrying the decide pass's sides into the draw pass
failed: the draw pass was held to sides that are the best of the decide pass's
model while it optimised its own.

## Part 1: one decision

**A choice is made in one solve, on one model, and everything after that solve
draws its point.**

### The decide pass decides everything

Its one solve breaks every tie, in one order, on the model that it has:

1. **Its own ties, as today:** the rooms, the orders, the gaps.
2. **Then the sides',** left, right, below, above, each pair in the graph's
   order. The decision entry's analysis holds: after the orders and the gaps, a
   side's tie leaves them the points that they were broken over.
3. **Then the coordinates',** in the graph's order, the cell's edges, the pulls
   and each node's x and y, and the rest by name, as the draw pass breaks them
   today.
4. **The binaries that place a coordinate break no tie, as today:** a latch-up
   step and a frames' side follow from the rows, and a place by a matched gate
   from the coordinates. Tied before the coordinates, they give the same
   coordinates in each of the 45 layouts.

Its decision is then the drawing's point: each node's place, each room, order,
side and gap.

**Nothing is settled before the point is final.** `Constraints::settle` drops
every transient row: the rows of the cuts' options, the open orders' rows, equal
coverage's rows with its places' variables, and the gates' budgets. Coordinates
solved after it could break a statement that the decision met: the review of
Commit 83b775444 showed a transient `x >= 10` give x = 10 before it and x = 0
after. It runs today after the draw pass's last solve, for the proof, and it
stays after the last solve. The single-cut pass's stage between its two solves
holds the rows alone, and drops nothing.

Measured on the 45 layouts, each decide pass re-solved so from its recorded
model ([CP-SAT's work](#cp-sats-work)):

- **Every one fits a build's limits,** the 10 units a solve among them. The work
  is 135.0 units against 93.2 today: 32.9 on the current DAC on gf180mcuD, and
  49.6 on the folded cascode, none of whose solves takes 3.2.
- **In 40, every node stands where today's drawing has it.** The five that move
  are the three whose models differ and the Miller OTA's two, among equal
  optima, as the first repair moved them.
- **In all 45, the point meets every row of the draw pass's model** on the rows
  as placed again.

### A reduced model, not taken

The coordinates could instead be solved on the model reduced by the decision.
The reduction that keeps what the decision met holds each tied binary, a room's,
an order's and a side's, and each row's offset at its decided value, and drops
no row: a chosen option's rows, a chosen order's row, equal coverage's rows with
its places' binaries and distances, and the gates' budgets stay until the
coordinates are final, and the binaries that place a coordinate stay free.
`settle` is not that reduction.

Measured so, the values held by rows added to the model, it gives the complete
solve's point in each of the 45 layouts, for no less work: 35.7 units for its
coordinates, where the complete solve takes 32.7 more than the sides' ties
alone. So one solve is taken, which needs no reduction. Should a later change
take the reduced model for headroom, its acceptance is a test that holds its
final point to the complete solve's, on every fixture and every block layout.

### The drawing request draws the decided point

It assembles the constraints on the rows as placed again, every choice at its
decided option, and checks the decided point against every row in exact
integers. It then settles the choices, realises the fills and the cuts and
proves the separations, as today. It minimises nothing and breaks no tie. A row
that the point breaks is a fault that names the row: the model missed something
that placing the rows again changed, which is then mended in the model, never
solved around.

The rows of a statement that hold variables of the lowering's own, as equal
coverage's places, are checked with every node held and those variables free,
which the nodes determine: a question of whether they can hold, not a choice.
The probe asked it of each of the 45 layouts' decided points, in the draw pass's
model as it is today, and every row held.

Where the first request leaves every row where it stands, it draws its own
point, and nothing is assembled twice.

### One derivation

For the check to hold, and for a statement to change nothing, what a pass reads
before its solve is read once, in the discovery problem, as the orders'
candidates are today:

- **A landing's bound by native metal** is the option's row as the decide pass
  read it.
- **A completed order's distance** is the one that the decide pass held it by.
- **The pads that a room brings near** are found with every via's pads at all
  its rooms, whether a statement gives its room or not, and before the bounds
  that gap statements give. A stated room then bars options in the solve alone,
  and a via whose room is stated keeps its sides' choices. This is the second
  reason that the first repair failed.

Where the two models differ today, the drawing holds the decide pass's bounds
([Decided](#decided), 2). That needs no new modelling, and lengthens three
layouts' wires by what their draw passes gained, 13.1 µm of the folded cascode's
2.1 mm. Bounds exact for each option would keep today's wires and might narrow
gaps, at the cost of rows by option for the orders' distances, which
[decisions/routing.md](../../internal/decisions/routing.md#routing-on-placed-terminals)
bounded by all rooms on purpose, so that pinning a room frees no order; they
wait for step 6 to show a gap that they would narrow.

### The rows placed again

What the placement draws otherwise than by moving it with its row, over the 38
layouts whose rows move, and how the decide pass's model holds each:

| What | Seen | In the model |
| -- | -- | -- |
| Implants and wells | every layout | on no layer that the routing keeps a space from; between frames, read at the farther row's place |
| A guard ring's column on a conductor | the buck stage, the low-offset OTA on sky130A | a piece a row, each owned by its row and moving with it (`Rows.owners`); where the rows part, the model leaves open what the placement fills between a piece's top and the next piece's bottom |
| A ring's contacts | the same | each owned by the row whose piece it stands on; the placement draws more in that opening |
| A row's own shapes, a tap's rail and contacts |  | rigid |
| The latch-up distance, which the placement checks again |  | each step of its limit, more than the rules ask |
| What the placement refuses |  | a failure after the decision, as today |

**The rings, investigated.** What the model lacks of each ring as it is placed
again, and how near the routing stands it:

| Layout | Ring metal that the model lacks | Contacts that it lacks | The nearest routed shape of another net on the layer |
| -- | -- | -- | -- |
| Buck stage, gf180mcuD | 8 parts on m1, up to 8.4 µm tall | 504 | 1,525 nm |
| Buck stage, sky130A | 2 parts on li and 2 on m1, 1.3 µm tall | 136 contact, 102 mcon | 930 nm |
| Low-offset OTA, sky130A | 12 parts on li and 12 on m1, up to 1.7 µm tall | 412 contact, 194 mcon | 200 nm |

No layout routes on li, or draws a cut on a ring's cut layers. In each of the
three, the decide pass's complete point is today's drawing, node for node, and
meets every row of the draw pass's model. So their decided points are drawn and
proved as their drawings are today, and the rings change nothing of the first
four steps.

What stayed was an opening in the model, which no layout used. A layout that
decided a wire through it was refused at the drawing request, which proves
against the shapes as placed again: no wrong drawing either way. Step 5 closed
it (commit 21094c6fa), as follows:

- **In the lowering:** `placing::moving` to take a shape's top from another row
  than its bottom. `Rows.edges` says that already, a shape's bottom and top each
  by a row and a distance above it, and the lowering reads it today for the
  rules between frames alone (row_places.rs). Built: `RowsHeld.shape_tops`, and
  the single-cut pass moves such a top with its row too.
- **In the rows' crate:** `placed_rings` to give each conductor piece its edges,
  its top by the row above. It gave a piece its owner alone, and filled `edges`
  for a ring's taps and the implants. No field is added to placed.proto. Built:
  the seams and the stacking read a shape's owner before its edges, so they read
  the piece as before.
- **For the contacts:** nothing, until a layout draws a cut on a ring's cut
  layer.

**That one change to what `placed_rings` writes is in the rows' crate, where the
thread "Hierarchical Stick" works.** Only [step 5](#steps) asks it, after the
rest, and it is to be agreed with that thread first.

This keeps the rows' placement the caller's. The entries that rejected its code
in the program, the rows moved as data and a joint placement and routing solver
stand.

### The invariant

Today's is "pinned equals derived, except `UNREPRODUCED_SIDES`". In its place:

- **Decided is drawn.** Every point and every reported value of a drawing is the
  first request's solve's. The program checks it on every drawing.
- **Stating changes nothing.** Any of the choices that a drawing reports, its
  rooms, orders, sides and gaps, stated by their statements, any of them or all,
  gives the same decision. No list excepts any.

The second follows from three properties, each of which a test can hold: the
model is derived without the statements of choices; the ties are complete and in
one fixed order; and each optimum is one that its bound proves. A point that is
the best of a set, by a complete order, stays the best of any part of the set
that holds it.

### How it is tested

- **`derived_gaps_test`, and the picture fixtures' `derived_gaps`,
  `choices_alone` and `shapes_before` tests,** as they are, with
  `UNREPRODUCED_SIDES` gone.
- **Each reported choice stated alone,** on the fixtures, as the sides study's
  probe did for sides: a room, an order, a side, a gap, each by itself.
- **The decision's levels against the drawing's,** on every block layout: the
  wire length and the bounded edges at the decide pass's point are the
  drawing's. Today it would list three layouts; it is built first
  ([step 1](#steps)), as a list that may neither grow nor go stale.
- **The drawing request's check,** in the program, on every layout.
- **Every layout that draws today draws,** each block's and each fixture's: the
  acceptance of the step that makes the decision the point.
- **`proof_soundness_test`,** unchanged: it perturbs the completion's rule, and
  holds whatever the objective prefers.

## Part 2: the objective

### What each level stands for

Each row is decided, from step 6's measurements: the line ends' by question 5
and the lengths' by question 4.

| Level | Stands for | What becomes of it |
| -- | -- | -- |
| Connections by one cut | the redundant cuts' rule, a count that sign-off holds | kept, first, strict |
| Line ends at the rooms | G13's end pads: a room across its line makes two ends that each ask a pad | kept, after the single cuts, strict (question 5): it costs the current DAC 7.7 µm of height (14 %) and the folded cascode 5.4 µm (5.8 %), 4.0 % of the 45 layouts' area, and without it the padless ends and DMF.5's findings double ([The ends](#the-ends)) |
| The rows' span | the cell's area, by its height alone | the cell's box, its height and its width, in the lengths' level (question 4) |
| The wire length | resistance and capacitance, and compactness | kept, in one level with the box at K = 100 (question 4) |
| The bounded edges' reach | the cell's box, where a boundary reaches an edge | part of the box |
| Choices not preferred | taste among equals | kept |
| The graph's order | a unique answer | kept |

### What is missing

- **The cell's width.** The voltage divider on sky130A, without the `two_y` that
  its diagram states, draws a box of 4,010 by 24,135 nm where the stated one is
  3,610 by 24,290: 155 nm less wire and 155 nm less height for 400 nm more
  width, 10.4 % more area. The box's half-perimeter prefers the stated one by
  245 nm. With the box at K = 10, 100 or 1,000, the diagram without `two_y`
  draws the stated cell, node for node
  ([Step 6](#step-6-the-objective-measured)).
- **Not a free column's place.** The ports read the low-offset OTA's `x` and
  `out` columns, at ±4.62 µm without the single cuts that its diagram states, as
  placed by no level. They are placed by two: held at the picture's ±0.515 µm,
  the decide pass's least span is 220 nm more and its wire 2.4 µm longer, and in
  the draw pass no tie can move them nearer the axis at the least wire length. A
  bounded trade doesn't change that, as the place costs both. Where a block's
  matching wants the inner place, the block states it, by an order against the
  pair's inner contacts, as the mirror bank's port stated its columns'.
- **A via's orientation against the via stacked on it.** A two-cut via1 one way
  under a via2 the other makes a cross on m2 that G13 can't pad, 16 on the
  current DAC and 12 on the buck stage. This is the end pads' room's to hold, as
  Commit f52b666f5's entry lists among its later stages, not the objective's:
  the room of a via reads the via stacked on it, and `no_end_pads` releases it.

### Bounded trades

This is question 4, decided on 2026-11-21 at K = 100 ([Decided](#decided), 4)
from step 6's measurements on every layout
([Step 6](#step-6-the-objective-measured)). The counts stay strictly ordered: a
connection by one cut is a rule, not a cost. The lengths become one level, in
nm:

```
K × (the box's height + the box's width) + the wire length
```

K says how many nm of wire a nm of the cell's edge is worth. Strict order is K
at infinity. The study measured the span alone at K, before the box with its
width, which step 6 measured. The span's term and the wire length at the decide
pass's point, with the span and the wire one level at K (the span's term is the
top row's offset, which the span that a drawing reports passes by the rows' own
heights):

| Layout | Strict order | Traded |
| -- | -- | -- |
| Mirror bank, sky130A, without its stated contact orders | span 20,140 nm, wire 1,094,360 nm, the crossing columns 7.7 µm from where the port stated them | K = 1 to 1,000: span 20,145, wire 1,061,535: 5 nm for 32.8 µm, the levels of the layout that the port stated |
| Mirror bank, gf180mcuD, the same | span 28,080, wire 1,177,310 | K = 1 to 1,000: the same as strict order |
| Mirror bank, both PDKs, as stated today |  | K = 1 to 100: the same as strict order |
| Current DAC, gf180mcuD | span 54,340, wire 1,643,445 | K = 10, 100: the same as strict order |
| Folded cascode, gf180mcuD | span 92,865, wire 2,098,780 | K = 100: the same as strict order; K = 10: span 93,935, wire 2,082,670 |
| Low-offset OTA, sky130A | span 38,615, wire 1,258,445 | K = 100: the same as strict order; K = 10: span 38,625, wire 1,258,115 |

The trade is bounded both ways. A tolerance on the span is not: with 250 nm of
slack the current DAC takes 185 nm of height to save 60 nm of wire, and the
folded cascode 170 nm to save 1.5 µm, which K = 100 refuses. K = 100 is chosen:
it is near the ratio of a cell's width to a wire's, at which a nm of height and
K nm of wire cost the same area. With the span alone at K = 100, every layout
measured as it stands today keeps its span and its wire, to the nm. With the
box's width too, 8 of the 45 layouts move, each by a trade of the box that
strict order couldn't see, and all but one to less area
([Step 6](#step-6-the-objective-measured)). K = 10 is not so quiet: the folded
cascode takes 900 nm of height for 14.6 µm less wire, and five layouts more
move.

A weighted sum of height and wire length was rejected once, in "A gap between
native rows is pinned, or at least a value, ...": "a unit to choose, and a gap
that fits could grow". Both lengths are nm, so K is a number, not a unit; it is
stated once, in the contract; and a gap grows only where each nm buys K of wire.
The statements keep their meaning: `at_least` and a pinned gap bound the solve
as before, and an `auto` gap is as narrow as is worth it, rather than as narrow
as it goes. The proofs hold under any objective, as `proof_soundness_test` holds
them.

### The coordinates that ties place

In 21 of the 45 layouts the draw pass stands nodes elsewhere than the decide
pass's point had them, 276 nodes in all, at the same wire length: their places
are the ties', each coordinate as low as it can be. Nothing measured shows that
rule costing a block: the one case that the ports gave is the levels' doing
(above). The rule stays ([Decided](#decided), 6). Part 1 makes those ties the
decide pass's own, so that what they place is part of the decision.

### CP-SAT's work

In CP-SAT's deterministic units, the decide pass re-solved from its recorded
model. A build allows 110 units a metric, and a solve 10 units and 100,000
conflicts:

| Decide pass | Today | Sides tied | Every tie, one solve | K = 100 | No line ends |
| -- | -- | -- | -- | -- | -- |
| Current DAC, gf180mcuD | 28.9 | 30.4 | 32.9 | 32.5 | 27.3 |
| Folded cascode, gf180mcuD | 30.4 | 34.9 | 49.6 | 31.3 | 28.4 |
| Low-offset OTA, sky130A | 1.6 | 1.7 | 2.4 | 2.3 |  |
| Mirror bank, gf180mcuD | 3.5 | 4.8 | 5.7 | 4.4 |  |
| Mirror bank, sky130A | 1.6 | 1.7 | 2.1 | 2.2 |  |
| The 45 layouts, in all | 93.2 | 102.3 | 135.0 |  |  |

Every tie in one solve is the ordering of [Part 1](#part-1-one-decision); K and
the line ends are measured apart from it, on today's ties.

- **Each of the 45 complete solves fits a build's limits,** solved at them.
- **No solve comes near its own limit.** Of the current DAC's 670 solves none
  takes 2 units, and of the folded cascode's 1,087 none takes 3.2; the most
  conflicts in one are 18 and 45.
- **The levels are the larger solves.** The folded cascode's six take 3.1, 2.6,
  1.7, 1.0, 1.0 and 1.1 units, the current DAC's 1.9, 1.1, 0.8, 0.7, 1.4 and
  1.4. The 28 and 23 solves of today's ties take 20.0 and 21.6 units between
  them.
- **The budget keeps its rule,** about twice the most that a layout takes: 110
  is 2.2 times the folded cascode's 49.6, where it is 3.6 times today's 30.4.

Stating gaps is what cuts work: with its gaps pinned the current DAC's decide
pass takes 2.2 units as it is today, and the folded cascode's 7.2.

## Steps

Each is a merge request. Part 1 comes first ([Decided](#decided), 9): it moves
few goldens, and the objective's changes, which may move many, are then
requalified once on a lowering that draws what it decides.

1. **The measure as a test.** Every drawing reports the decide pass's wire
   length and bounded edges beside its own, and tests hold the two alike on
   Ledare's fixtures and on the blocks' layouts, but for a list of those that
   differ ([Step 1 in detail](#step-1-in-detail)). *Acceptance:* every golden
   byte for byte; the blocks' list is the three.
2. **One derivation.** The draw pass holds a landing's bound and a completed
   order's distance as the decide pass read them. *Acceptance:* step 1's lists
   are empty; the MR names the layouts that move, by the probe three, and
   requalifies the folded cascode, the current DAC and the buffer's inverter x3;
   whether the six sides now reproduce is reported.
3. **The sides decided once.** The near pairs are found in the discovery
   problem, from all rooms; the decide pass breaks their ties after the gaps';
   the decision carries them, and the draw pass chooses none. The branch
   `t3/lowering-sides-reproduce` holds the first half. *Acceptance:*
   `UNREPRODUCED_SIDES` is deleted; the fixtures' six tests that the first
   repair broke pass; the goldens that move are listed, each among equal optima
   or explained; the current DAC's decide pass stays under 35 units.
4. **The decision is the point.** The decide pass's solve breaks the
   coordinates' ties too, nothing settled before its point is final; the
   decision carries the points; the drawing request checks and draws.
   *Acceptance:* every block layout and every fixture that draws today draws,
   the check passing on each, the buck stage's and the low-offset OTA's among
   them; the goldens that move are named, by the probe the Miller OTA's two,
   among equal optima, which is requalified; no drawing request calls the solver
   but for a proof; every decide pass fits a build's limits, the budget at least
   twice the costliest.
5. **The rings' pieces in the model,** a hardening that no layout waits for:
   `placing::moving` reads a shape's top by its row in `Rows.edges`, and
   `placed_rings` fills it for a ring's conductor pieces, the one change in the
   rows' crate, agreed with its thread first. *Acceptance:* a fixture whose wire
   the lowering decides through a ring's opening before the change is held clear
   of the piece after it; every golden byte for byte. Built by commit 21094c6fa:
   rings_opening_test's via beyond a ringed NMOS's right column, which on
   gf180mcuD the decide pass stood above the bottom tap's piece and below the
   row's, so that the drawing request refused the two sides, now stands 255 nm
   right of the column (m1's space 230 nm); on sky130A it stood 140 nm clear
   before and does now. No golden moved, Ledare's nor the buck stage's and the
   low-offset OTA's.
6. **The objective, measured.** No code but the probe's: every layout's decide
   pass re-solved with the box, K and no line ends, each alone and together, and
   the padless ends and DMF.5 findings counted with and without the line ends.
   *Acceptance:* a table by layout in the MR, from which the user decides
   questions 4 and 5. Measured ([Step 6](#step-6-the-objective-measured)), the
   box and K together rather than each alone, and both decided from it.
7. **The objective, changed,** as questions 4 and 5 decided it: the lengths one
   level at K = 100, the line ends kept. One MR for the contract and one a
   block. Each block is requalified against its unchanged spec, and drops the
   statement that it no longer needs, as the voltage divider's `two_y` and the
   resistor preamp's four `left_of`s, unless the solve needs it as a hint. The
   mirror bank's contact orders stay, as hints for the solve, by the user's
   decision of 2026-11-22, based on the mirror-bank order-removal experiment:
   without them its decide passes take 19.7 units of work against 10.6 for the
   same cell (decisions/routing.md, "A statement that the lowering would meet
   unstated may stay, ..."). *Acceptance:* every block's suite passes; each MR
   says what moved of the area and the figures.
8. **Crossed stacks,** in the end pads' room, released by `no_end_pads`
   ([Step 8 in detail](#step-8-in-detail)). *Acceptance:* a fixture of Ledare's
   draws the cross with the room released and none with it kept; `no_end_pads`
   releases it; every block layout with a stack is requalified against its
   unchanged spec, its area and its G13 counts in the MR.

### Step 1 in detail

For an implementer who hasn't read the study. The step changes nothing that the
lowering draws: the lowering reports one more value, and tests hold it. It is a
change to the lowering, so AGENTS.md's table gives what to read first; of
decisions/routing.md's entries, "The lowering's requests and its results, ...
are messages ..." governs the new fields.

**What it measures.** A layout's first request runs a decide pass, whose solve
chooses the vias' rooms, the orders and the gaps between the rows
(`assembly::decide`, which ends at the point that `Constraints::decide` gives).
Among that solve's levels are the wire length and the reach of the cell's
bounded edges, as
[decisions/routing.md](../../internal/decisions/routing.md#routing-on-placed-terminals),
"The lowering's objective is lexicographic: ...", defines them. A draw pass then
solves the coordinates again, in a drawing request on the rows as the caller
placed them again or, where no row moves, in the same request, and the drawing
reports those two levels at what it drew (`Drawn.objective`). The two passes are
meant to agree, as the draw pass is to draw what the decide pass decided. In
three block layouts they don't
([What the passes disagree on](#what-the-passes-disagree-on)), which this step
makes a list that a test holds, before steps 2 to 4 change what is drawn.

**What to build.**

- **The decide pass's two levels at its point,** in nm: the wire length and the
  bounded edges' reach, evaluated as a drawing's are (`assembly::at_point` on
  `Constraints.objective` and `Constraints.extent`, held to their message's 64
  bits as `assembly::held_nm` holds a drawing's). `assembly::Decided` holds
  them, and the decision carries them: `Decision` in results.rs and results.py,
  lowering.proto's `Decision`, and both conversions.
- **Every drawing whose decide pass solved reports them beside its own,** in a
  field of `Drawn` of their own, unset where nothing was open and the decide
  pass drew: a drawing request's from its decision, and a first request's that
  draws from its own decide pass (`passes::lower_decided`). The caller's side
  gives them on `DrawnGraph`, as it gives `objective`.
- **Tests of the lowering's own, in its package:** that a decision and a drawing
  report them (passes_tests), and that the messages carry them both ways, in
  Rust and in Python.
- **A test on Ledare's picture fixtures, in the pictures' package,** on the
  draws that its `derived_gaps_test` makes: each drawing's two levels are its
  decide pass's, but for a list in the test of the fixtures that differ, each
  with its two differences in nm.
- **The same on the blocks' layouts, in framework_tests,** on the draws that
  `derived_gaps_test` makes there. How a test reads the values of a drawn layout
  is the step's to choose: `DiagramLayout.drawn` gives a diagram's drawn graph,
  and `Layout.lowered_choices` shows how a layout keeps a lowering's report.
- **Each list is strict both ways,** as `UNREPRODUCED_SIDES` is: a listed layout
  that agrees fails, as an unlisted one that differs does, so that a list
  neither grows nor goes stale unseen. Step 2 empties them.
- **The guide and the entry:** lowering.md's "Lowering a request" gains the
  value, and so does what "The lowering is a pure function from data to data,
  ..." lists of a decision. No decision changes.

**Acceptance.**

- **Every golden file is the same,** byte for byte.
- **The blocks' list is the probe's of c5894ed1b,** or the MR explains each
  difference. The drawing's wire length less the decide pass's: the current DAC
  on gf180mcuD, −60 nm; the buffer's inverter x3 on sky130A, −75 nm; the folded
  cascode on gf180mcuD, −13,145 nm. The bounded edges agree in each.
- **The fixtures' list is what the test finds,** which the MR gives: the study
  measured no fixture.
- **`bazel test //ledare/layout/...` and `bazel test //framework_tests/...`
  pass.**

### Step 8 in detail

Decided by question 7: a crossed stack is the end pads' room's to hold, by
default, released by `no_end_pads`, and no term of the objective.

**What the room holds.** Two vias of one net that the IR stands at one point,
the one's top the other's bottom: two vias at one pin or junction, or a landing
on the track of the other alone (`Via.on`, both its ends that via), which stands
at that via's point; a chain of such landings, each on the one below, stands at
its first via's point, and a landing on a track of several vias, which stands
wherever the solve sets it, at a point of its own, which a landing on its track
alone shares. Where either keeps the room of its end pads on that metal (the
metals of the room: above the PDK's first, named by the descriptor for the
end-pad guideline at a cut of the via's stack, not released by `no_end_pads`,
and neither the track's metal of a landing nor the metal of the pin or the rail
that a via stands at), and each is a choice of the solve at its cut next to the
metal, the solve may not take the lower's two cuts along x with the upper's
along y, nor y with x: their pads would cross on the metal, where G13 pads the
ends of neither line, for a same-net corner neck or for the room that two of its
pads want. One cut either side stays an option, and two vias of one choice,
mirror images or a crossing's, take their cuts alike already. It is a rule on
the IR and the options alone, rows of the decide pass's solve, as native metal
bars a pick of several choices' options (`OptionRows.barred`), which the drawing
holds as any row; no level of the objective changes. Where the statements give a
stack crossed (`two_cuts` along x and along y), the lowering refuses it, naming
the `no_end_pads` that would release it, as a relation that keeps a room names
it.

**Where.** On gf180mcuD alone, whose descriptor names the metals of via1 to via4
for DMF.5's end pads; sky130A's names none, so no room is kept there and nothing
that it draws changes. Every stack found is on m2: an access's via1 at a gate's
or a contact's head, two cuts along its escape, y, under the via2 of a column
that lands on the access's track of one contact, two cuts along the track, x, as
the line ends' level keeps each along its own line ([The ends](#the-ends)).

**What `no_end_pads` releases.** The room of each via of the stack that keeps
one on the metal: by its net and the metal, or naming the via (`at`), with its
mirror images, as the room's release already asks. A landing keeps no room on
its track's metal, so at the stacks found the access's via1 is the one to name;
a statement of the landing alone leaves the via1's room holding the stack.

**The probe,** on main at 5968a7e91, every block layout drawn as its layout
action draws it (`scratch/crossed/` on the branch
`t3/lowering-objective-step8-probes` at 7920226d7, never to be merged, whose
README gives the commands): of the cells, each cluster of two cuts or more in
one row or column whose box overlaps another of the net's on the next cut layer,
the one along x and the other along y; and of the diagrams' layouts drawn in the
process as `derived_gaps_test` draws them, each such pair by its vias, the ways
that the lowering took and whether the IR stands them at one point. gf180mcuD
has 58 such crosses, sky130A 27. Of gf180mcuD's, 36 are stacks that the IR
stands at one point, whose 94 cut ends G13 leaves padless at the cross, the
study's 16 on the current DAC and 12 on the buck stage among them:

| Layout on gf180mcuD | Stacks crossed | Their ends padless |
| -- | -: | -: |
| current DAC | 8 | 16, same-net corner necks |
| Miller OTA | 5 | 14 |
| double tail | 4 | 16, wanting one room |
| low-offset OTA | 4 | 8, necks |
| buck stage | 3 | 12, wanting one room |
| power switch | 2 | 8, wanting one room |
| folded cascode | 2 | 8, wanting one room |
| current mirror, each of its six variants | 1 | 2, necks |
| OTA, and the fast OTA | 1 | 0 |

The other 22 crosses aren't stacks, and step 8 leaves them: the folded cascode's
16 and the mirror bank's 6 are an access's via1 across a collector's track of
several contacts that a column lands on beside it, which the solve stands from 5
nm to 510 nm off the via1, or at it, as two of the folded cascode's; on the
mirror bank 2 of them on m3, a landing's via2 under a column's via3 5 nm and 55
nm off. There the track's own line crosses the via1's pad, whatever the via2
does: the line ends' level reads an access's landing's line by its escape, on
m1, where no room is kept. The DAC comparator's 2 are its Python layout's, drawn
directly (`along={"via1": "x", "via2": "y"}`), no lowering's. sky130A's 27 stay
as they are.

**Acceptance.**

- **A fixture of Ledare's,** in the lowering's package (end_rooms_test.py,
  `stacked`): an m1-m2 via at an m1 pin taller than it is wide, and an m2-m3 via
  landing on its track of one via. With its room released it draws the cross, y
  under x, as every stack was drawn before; kept, the two stand along one axis,
  with no connection more by one cut. A statement of the landing's alone doesn't
  release it, one of the net on m2 does; statements that give the cross are
  refused, naming `no_end_pads('link', layers='m2', at='vl', ...)`; on sky130A
  it draws the cross as before.
- **The blocks that move,** by the probe the ten whose gf180mcuD layouts have a
  stack: the current DAC, the Miller OTA, the double tail, the low-offset OTA,
  the buck stage, the power switch, the folded cascode, the current mirror in
  its six variants, the OTA and the fast OTA; no sky130A layout. Each is
  requalified against its unchanged spec: DRC with G13's rating, LVS, the
  symmetry test, and its post-layout specs where its cell changes; its golden
  and framework_tests' goldens updated; its area and its G13 counts before and
  after in the MR. A block that grows more than a few percent stops the step for
  the user, who chose G13 over height before (the StrongARM's).

**What it moved,** built: exactly the 15 gf180mcuD layouts with stacks, every
other block layout byte for byte, and of Ledare's stick cases on gf180mcuD the
landings' `near`, the frames' `mirrored`, the crossings' `latch` and
`latch_below_resets` and the resistors' `between`, each as small or smaller. No
block grew: an access's via1 at a stack, its two cuts along x, has a pad 0.50 um
tall where along y it was 1.02 um, as on the current DAC, so the rows stand
nearer. Every crossed stack is gone: by the cells' count the gf180mcuD layouts'
crosses go from 61 to 25, the 22 that aren't stacks, of which the cells count
the folded cascode's 16 as 17, and the DAC comparator's 2, which its Python
draws; their padless ends from 528 to 474. Each block passes its suite against
its unchanged spec, its `drc` with G13's rating, `lvs`, the symmetry test and
its post-layout specs.

| Layout on gf180mcuD | Box, um | Area | Padless ends | DMF.5 findings |
| -- | -- | -: | -: | -: |
| current DAC | 80.105 x 55.02 to 51.55 | −6.31 % | 16 to 8 | 0 to 8 |
| current mirror | 9.94 x 4.94 to 4.57 | −7.49 % | 2 to 0 | 0 to 0 |
| its other five variants | 0.27 to 0.385 um lower | −5.70 to −7.49 % | 2 to 0 each | 0 |
| power switch | 21.36 x 19.51 to 18.48 | −5.28 % | 14 to 8 | 14 to 8 |
| buck stage | 80.16 x 59.475 to 57.99 | −2.50 % | 12 to 0 | 12 to 0 |
| double tail | 15.31 x 17.98 to 17.54 | −2.45 % | 30 to 18 | 28 to 16 |
| Miller OTA | 70.01 x 35.05 to 34.31 | −2.11 % | 30 to 28 | 28 to 28 |
| low-offset OTA | 28.11 x 37.755 to 37.385 | −0.98 % | 18 to 18 | 14 to 22 |
| folded cascode | 40.74 x 93.975 | 0 | 89 to 87 | 92 to 84 |
| OTA, and the fast OTA | 31.46 x 11.23, 21.62 x 11.485 | 0 | 8 to 8 each | 8 to 8 each |

Two blocks' DMF.5 findings rise, though their padless ends don't: the deck read
no end at a cross, where G13 left the cut ends padless all the same. The current
DAC's "Route end pads" goes from OK to Not OK, 8 ends left without a pad for
metal spacing, where G13 widens xc's m2 track 30 nm toward the room on one side
alone, past the room's growth of 15 nm, which commit f52b666f5 measured and
rejected growing further. The low-offset OTA's 8 are two via2s of one net on m3
that its nearer rows stand 515 nm apart, whose pads want one room, as the rooms
of one net don't keep apart. Both are the room's gaps of their own, not the
stacks' (decisions/routing.md, "The lowering keeps the room of the end pad ...",
its later stages).

**The review (commit f6c15779c).** The first reading of a stack's point followed
one landing down, and gave a landing on a track of several vias none, so a chain
of three landings, `v1` at a pin, `v2` on its track and `v3` on `v2`'s, took
`v2` along y under `v3` along x with no statement, and G13 refused all four of
their m3 pads; and a stack on a collector's landing went unheld. The point now
follows a chain to its first via, and a collector's landing has its own, each
case a fixture of end_rooms_test.py that is refused without `no_end_pads` and
released by it. No block layout has either: on both PDKs every layout draws as
it did with the first reading, so the table above stands. The review measured
the low-offset OTA's 8 as the objective's trade-off, not a fault: its stacks
held along y leave no end padless and its cell 37.755 um tall as before, for 3.7
um more wire, at the same connections by one cut and line ends, so the objective
takes x, which nothing tells of the conflict of the two rooms of one net there,
which the solve doesn't model.

**The current DAC, the user's decision of 2026-11-22.** Its "Route end pads" Not
OK is accepted, with a follow-up: whether the sign-off should be adjusted or
fixed. Settled: the OK that it rated before hid nothing, as G13 had padded the
16 via1 ends at the crosses through the pads of the via2s stacked on them, which
the pass's outcomes there, kept from its first reading, didn't say; the rating
reads the deck's findings alone, and a padless end of the pass's that the deck
doesn't find fails the DRC test (decisions/verification.md, "G13's check reads
the finished cell ...").

## Step 6: the objective, measured

Every block layout drawn again under each variant of the objective, at
8f6af9b67, whose code is step 4's merge, cf0522df1. The probe changes the
objective of a decide pass's solve in a build of the lowering's program (the
appendix's [probes](#appendix-the-measurements)), and the layout is then drawn
as today: the drawing request checks and draws the decided point, `finish` draws
the end pads, and the gf180mcuD guideline deck counts DMF.5's findings. So each
figure is a drawn cell's, not a solve's. The probe's program without a variant
gives main's 92 results byte for byte.

- **The variants:** the box and K,
  `K × (the box's width + its height) + the wire length` in place of the rows'
  span's levels, at K = 10, 100 and 1,000; no line ends; and both, at each K.
  The box is the cell's edges as the lowering holds them where a boundary
  reaches one: at or beyond every node's pads, by their option, and every shape
  drawn before the routing. The box and K are measured together, not each alone
  as step 6 asked: question 4 proposes them as one level, and the box in strict
  order, or K over the rows' span alone, would each be another objective, which
  no question asks for; so the tables don't part their effects.
- **The layouts:** the study's 45, and five copies of diagrams without what
  their ports stated against strict order: the mirror bank's contact orders on
  each PDK, the voltage divider's `two_y`, the low-offset OTA's single cuts and
  the resistor preamp's four `left_of`s. The
  [appendix](#step-6s-table-by-layout) gives each layout's figures.
- **Not measured:** Ledare's fixtures, which the probe doesn't draw; the
  buffer's own cell and the procedural double tail; and the bounds exact for
  each option of [Decided](#decided), 2, which no measurement here asked for.

### What moves

Over the 45 layouts:

|  | Today | K = 10 | K = 100 | K = 1,000 | No line ends | Both, K = 10 | Both, K = 100 | Both, K = 1,000 |
| -- | -- | -- | -- | -- | -- | -- | -- | -- |
| Layouts that draw | 45 | 45 | 45 | 45 | 45 | 44: the folded cascode fails | 45 | 45 |
| Layouts whose drawing moves |  | 13 | 8 | 9 | 22 | 31 of 44 | 28 | 29 |
| Area, µm² | 36,160 | 36,139 | 36,096 | 36,095 | 34,699 |  | 34,615 | 34,612 |
| Wire length, mm | 17.167 | 17.142 | 17.166 | 17.171 | 16.925 |  | 16.910 | 16.931 |
| Line ends at the decided points | 27 | 27 | 27 | 27 | 676 |  | 697 | 697 |
| Padless ends, gf180mcuD | 421 | 420 | 422 | 422 | 844 |  | 876 | 874 |
| DMF.5's findings | 396 | 394 | 396 | 396 | 828 |  | 860 | 858 |
| Decide passes' work, units | 137.7 | 162.9 | 163.6 | 137.8 | 134.6 |  | 179.2 | 145.8 |
| The costliest | 50.5 | 57.2 | 51.8 | 52.8 | 48.3 |  | 55.1 | 51.4 |

**At K = 100, 8 layouts move,** each by a trade of the box that strict order
couldn't see, as it read the rows' span and not the cell's width, nor its height
beyond the rows. In width, height and wire, nm, and area:

- **the resistor preamp,** −1,200, +200, −3,400, −6.3 %;
- **the inverter on gf180mcuD,** −335, +70, −555, −7.9 %;
- **the double tail on sky130A,** −430, +200, +410, −2.8 %;
- **the StrongARM with four tracks on gf180mcuD,** 0, −540, +3,620, −2.5 %;
- **the current DAC on sky130A,** −1,000, +400, −1,800, −0.1 %;
- **the OTA and the fast OTA on sky130A,** −30 in width, their wires the same;
- **the mirror bank on sky130A,** −400, +180, +600, +0.3 %, the one that grows.

**The sensitivity.** K = 1,000 moves the same 8 and the StrongARM on sky130A (10
nm of height for 1.5 µm of wire), and gives the mirror bank on sky130A 3.8 µm
more wire than K = 100. K = 10 moves the same 8 and five more, each taking
height for wire: the folded cascode 900 nm for 14.6 µm, the StrongARM on sky130A
230 nm for 5.7 µm, the preamp 110 nm for 3.0 µm, and on sky130A the low-offset
OTA 10 nm for 330 nm and the StrongARM with four tracks 10 nm for 480 nm.

### The cases that the study named

- **The mirror bank without its contact orders draws the stated cell** at K =
  10, 100 and 1,000, node for node, on both PDKs. It doesn't keep today's
  levels, as the study expected with the span alone: with the box's width, the
  stated cell on sky130A moves too, 400 nm narrower and 180 nm taller for 600 nm
  more wire, and the free copy with it. The contact orders could go, but they
  stay, as hints for the solve, by the user's decision of 2026-11-22: without
  them its decide passes take 19.7 units of work against 10.6, and
  `mirror_bank_stick_test` 177 s alone against 88.6 in the order-removal
  experiment.
- **The voltage divider without `two_y` draws the stated cell,** 3,610 by 24,290
  nm, at every K, node for node: its 10.4 % growth stops, and `two_y` can go.
- **The resistor preamp's steps stand by the axis unstated at K = 10 and 100,**
  at ±140 and ±170 nm, node for node with the stated cell, which K moves too. At
  K = 1,000 they stand at ±3.26 and ±3.29 µm again, as without K: their place is
  260 nm of the span against 47.5 µm of the wire level, which breaks even near K
  = 180. So at K = 100 stick_column_places.md's `most_gap` is unnecessary for
  them, and its four `left_of`s can go, with that margin.
- **The current DAC's span isn't traded for its wire at any K:** on gf180mcuD
  every K draws today's cell. Its 7.7 µm of height are the line ends': without
  them it is 7,685 nm lower with 63.0 µm less wire, 14.2 % of its area, at 100
  line ends, which leave 84 ends padless where today 16 are, and 75 DMF.5
  findings where today none are. On sky130A, K trades 1 µm of its width for 400
  nm of height and 1.8 µm of wire.
- **The low-offset OTA without its single cuts** keeps its columns at ±4.62 µm
  at every K, as the study found, as their place costs both lengths; at K = 10
  it takes 10 nm of height for 330 nm of wire, as the stated cell does.

### The ends

On the 23 layouts on gf180mcuD, whose PDK asks for end pads: the line ends at
the decided point, the ends that `finish` leaves padless (but those that a
statement excepts, 16 in each variant), and DMF.5's findings on the GDS:

| Layout | Today | K = 100 | No line ends | Both, K = 100 |
| -- | -- | -- | -- | -- |
| Voltage divider, gf180mcuD | 0; 0; 0 | 0; 0; 0 | 1; 1; 0 | 2; 4; 3 |
| Voltage divider, units 2:2, gf180mcuD | 0; 0; 0 | 0; 0; 0 | 1; 1; 0 | 2; 4; 3 |
| Inverter, gf180mcuD | 2; 10; 10 | 2; 11; 10 | 6; 16; 16 | 6; 16; 16 |
| Inverter x3, gf180mcuD | 2; 8; 8 | 2; 8; 8 | 6; 15; 15 | 6; 15; 15 |
| Current mirror, gf180mcuD | 0; 2; 0 | 0; 2; 0 | 3; 0; 0 | 3; 0; 0 |
| Current mirror, length 0.9, gf180mcuD | 0; 2; 0 | 0; 2; 0 | 3; 0; 0 | 3; 0; 0 |
| Current mirror, length 1.1, gf180mcuD | 0; 2; 0 | 0; 2; 0 | 3; 0; 0 | 3; 0; 0 |
| Current mirror, ratio 1, gf180mcuD | 0; 2; 0 | 0; 2; 0 | 3; 0; 0 | 3; 0; 0 |
| Current mirror, width 3.6, gf180mcuD | 0; 2; 0 | 0; 2; 0 | 3; 4; 4 | 3; 4; 4 |
| Current mirror, width 4.4, gf180mcuD | 0; 2; 0 | 0; 2; 0 | 3; 4; 4 | 3; 4; 4 |
| Power switch, gf180mcuD | 0; 14; 14 | 0; 14; 14 | 33; 60; 60 | 33; 60; 60 |
| Preamp, gf180mcuD | 0; 10; 10 | 0; 10; 10 | 0; 10; 10 | 0; 10; 10 |
| OTA, gf180mcuD | 0; 8; 8 | 0; 8; 8 | 13; 2; 2 | 13; 2; 2 |
| OTA, fast, gf180mcuD | 0; 8; 8 | 0; 8; 8 | 14; 6; 6 | 14; 6; 6 |
| Low-offset OTA, gf180mcuD | 4; 18; 14 | 4; 18; 14 | 11; 24; 24 | 11; 24; 24 |
| Double tail, gf180mcuD | 2; 30; 28 | 2; 30; 28 | 17; 34; 32 | 21; 42; 40 |
| StrongARM, gf180mcuD | 3; 22; 26 | 3; 22; 26 | 13; 16; 20 | 13; 16; 20 |
| StrongARM, four tracks, gf180mcuD | 3; 24; 28 | 3; 24; 28 | 13; 18; 22 | 13; 18; 22 |
| Mirror bank, gf180mcuD | 0; 110; 110 | 0; 110; 110 | 68; 88; 88 | 68; 90; 90 |
| Miller OTA, gf180mcuD | 2; 30; 28 | 2; 30; 28 | 50; 74; 70 | 50; 74; 70 |
| Current DAC, gf180mcuD | 0; 16; 0 | 0; 16; 0 | 100; 84; 75 | 115; 98; 89 |
| Buck stage, gf180mcuD | 0; 12; 12 | 0; 12; 12 | 134; 236; 236 | 134; 236; 236 |
| Folded cascode, gf180mcuD | 9; 89; 92 | 9; 89; 92 | 178; 151; 144 | 178; 153; 146 |
| All | 27; 421; 396 | 27; 422; 396 | 676; 844; 828 | 697; 876; 860 |

At K = 100 nothing changes but one padless end of the inverter's, with no DMF.5
finding more. Without the line ends, both counts double. Nine layouts have fewer
padless ends, four of the six current mirrors, the OTA and its fast variant, the
two StrongARMs and the mirror bank, and the rest more: the buck stage 12 to 236,
the current DAC 16 to 84, the power switch 14 to 60, the folded cascode 89 to
151 and the Miller OTA 30 to 74. By G13's reasons, the ends that it can't pad
for "metal or cut spacing" go from 43 to 355, and for a "same-net corner neck"
from 92 to 258.

### The work

Each decide pass's CP-SAT work, in units, the ten costliest today:

| Layout | Today | K = 10 | K = 100 | K = 1,000 | No line ends | Both, K = 100 |
| -- | -- | -- | -- | -- | -- | -- |
| Folded cascode, gf180mcuD | 50.5 | 57.2 | 51.8 | 52.8 | 48.3 | 55.1 |
| Current DAC, gf180mcuD | 32.8 | 32.1 | 28.5 | 24.6 | 32.8 | 41.8 |
| Current DAC, sky130A | 10.8 | 13.9 | 11.1 | 9.6 | 10.8 | 11.1 |
| Buck stage, sky130A | 8.7 | 10.2 | 10.2 | 11.4 | 8.7 | 10.2 |
| Mirror bank, gf180mcuD | 5.7 | 5.5 | 10.5 | 5.3 | 5.3 | 10.5 |
| Resistor preamp, sky130A | 4.7 | 5.9 | 9.0 | 5.1 | 4.7 | 9.0 |
| Miller OTA, gf180mcuD | 4.1 | 12.0 | 5.2 | 4.9 | 3.8 | 4.9 |
| Buck stage, gf180mcuD | 2.4 | 2.8 | 2.7 | 2.9 | 2.5 | 2.9 |
| Low-offset OTA, sky130A | 2.4 | 3.4 | 6.1 | 3.5 | 2.4 | 6.1 |
| Miller OTA, sky130A | 2.1 | 2.1 | 3.1 | 1.9 | 2.1 | 3.1 |
| The 45 | 137.7 | 162.9 | 163.6 | 137.8 | 134.6 | 179.2 |

- **Every decide pass at K = 100 fits a build's limits,** the costliest the
  folded cascode's, 51.8 units against the budget's 110, 2.1 times. The 45 take
  19 % more than today, and some twice: the mirror bank on gf180mcuD 5.7 to
  10.5, the resistor preamp 4.7 to 9.0, the low-offset OTA on sky130A 2.4 to
  6.1.
- **No solve at K = 100 nears the 10 units a solve.** Re-solved at lower limits
  a solve, the current DAC's on gf180mcuD all fit 3 units, as today, and the
  folded cascode's 5, its largest the single cuts' level, as today.
- **Without the line ends the lengths' level grows hard.** With both at K = 100
  the folded cascode's lengths' solve takes more than 5 units, and the current
  DAC's bounded edges' more than 5, with 767 conflicts. With both at K = 10 the
  folded cascode's lengths' solve takes 13.2 units, past the limit, and its
  layout fails to draw.

### The size variants

The 225 size variants that framework_tests pins of eleven layouts
(`<block>_size_variants_golden`, but the procedural double tail's), drawn under
each variant. Today 111 draw, as their goldens pin. "Moved" counts those that
draw another box, wire length or count of padless ends, and "to more area" those
of them whose cell grows at all, by more than 0.1 % in brackets:

|  | Draw | Lost | Moved | Moved to more area |
| -- | -- | -- | -- | -- |
| Today | 111 |  |  |  |
| K = 10 | 111 | 0 | 72 | 36 (22) |
| K = 100 | 111 | 0 | 43 | 7 (2) |
| K = 1,000 | 111 | 0 | 49 | 2 (2) |
| No line ends | 111 | 0 | 43 | 0 |
| Both, K = 100 | 110 | 1 | 74 | 7 (2) |

- **At K = 100 none is lost,** and seven grow. Two grow by more than 0.1 %, the
  mirror bank's and the current DAC's on sky130A at twice the unit's length, 0.6
  % and 0.5 %, by the trade that their blocks' own cells make. Five of the
  StrongARM's with four tracks on sky130A take 10 nm of height for wire, 0.06 to
  0.08 % each. K = 10 grows 36, of which 22 by more than 0.1 %, each of those
  taking height for wire, as the StrongARM's on sky130A, 1 to 2 % each.
- **Without the line ends too, one is lost:** the current DAC on gf180mcuD at
  twice the unit's length, whose bounded edges' solve takes 14.8 units, past a
  solve's 10. Without the line ends alone none is, and the padless ends of the
  variants on gf180mcuD go from 926 to 1,121.

### What would be requalified

- **At K = 100:** the current DAC, the double tail, the mirror bank, the OTA and
  its fast variant, each on sky130A; the inverter on gf180mcuD, with the buffer,
  which places its cell; the resistor preamp; and the StrongARM with four tracks
  on gf180mcuD; and at least 43 size variants, in the goldens of ten of the
  eleven layouts, all but the low-offset OTA's. Of the stated workarounds, the
  mirror bank's contact orders, the voltage divider's `two_y` and the resistor
  preamp's four `left_of`s draw the same cell without them, and go; the
  low-offset OTA's single cuts stay.
- **At K = 10:** those, and the folded cascode, the preamp, the StrongARM on
  sky130A, the low-offset OTA on sky130A and the StrongARM with four tracks on
  sky130A. **At K = 1,000:** those of K = 100, and the StrongARM on sky130A.
- **Without the line ends:** 22 layouts, every one on gf180mcuD but the preamp,
  the voltage dividers' among them for their cuts alone; with K = 100 too, 28.

## Risks

- **Step 2 lengthens three layouts' wires.** The folded cascode's 13.1 µm is 0.6
  % of its wire; its requalification says whether it matters.
- **The objective's steps move goldens,** and each block that moves is
  requalified. The box at K = 100 moves 8 of the 45 layouts, of seven blocks,
  and the buffer, which places the inverter's cell
  ([Step 6](#step-6-the-objective-measured)). Step 7 changes the contract once.
- **K is a judgement,** and its margin is finite. K = 100 and K = 1,000 differ
  in two layouts, and K = 10 moves five more. The resistor preamp's steps stand
  by the axis at K = 100 unstated, but leave it above about 180 nm of wire a nm,
  as at K = 1,000: a block whose place hangs on K states it. The user's caveat
  stands: K is revisited only if it proves a problem.
- **The box costs work.** At K = 100 the 45 decide passes take 19 % more, 163.6
  units against 137.7, and some layouts twice today's, the costliest still the
  folded cascode's, 51.8 against 110.
- **A derivation may still read a statement** somewhere that this study didn't
  find. The fixtures' tests, which caught the first repair, catch it.
- **The complete solve takes more work,** 45 % more over the 45 layouts and 63 %
  more on the folded cascode. The budget is 2.2 times the costliest, down from
  3.6, so a larger block meets it sooner, and then states gaps.
- **Five layouts move at step 4 that the probe names;** a fixture may be a
  sixth. The step's acceptance is that each still draws.
- **A layout may yet decide a wire through a ring's opening.** It was refused at
  the drawing request until step 5, which closed the opening.
- **Size variants.** A sweep's variants take their choices again, and a bounded
  trade may move more of them than strict order does. At K = 100 none of the 111
  that draw today is lost and 43 move
  ([Step 6](#step-6-the-objective-measured)).

## What it changes of the decisions

No entry is edited by this proposal; each step edits those that it changes.

- [decisions/routing.md, Routing on placed terminals](../../internal/decisions/routing.md#routing-on-placed-terminals):
  - "The lowering decides every open choice inside one solve, ...": one model
    too; the coordinates' ties are that solve's, and nothing is settled before
    its point is final (step 4).
  - "The lowering is a pure function from data to data, ...": the drawing
    request checks and draws the decision's point; "the draw pass is the
    lowering with every choice stated on the rows pinned" goes; the decision's
    fields (steps 1, 3, 4).
  - "The lowering's input, the IR and the statements, and its definition of
    optimality are a stable contract ...": the discovery problem holds the
    landings' bounds, the orders' distances and the near pairs; the invariant
    without an exception (steps 2, 3).
  - "The lowering's objective is lexicographic: ...": the key's order of kinds,
    a room, an order, a gap, a side, and the paragraph on the sides' ties (step
    3); the lengths' level, K and the box, and the line ends kept before it
    (step 7).
- [Native rows and frames](../../internal/decisions/routing.md#native-rows-and-frames),
  "A gap between native rows is pinned, or at least a value, ...": what an
  `auto` gap is and the rejected weighted sum, with what question 4 changed
  (step 7).
- [The lowering](../../internal/decisions/routing.md#the-lowering): "Budget the
  metric solve's work ...", the most that a layout takes (step 4); "A clearance
  proof is sought only where a pass draws ...", which request proves (step 4).
- [Routing statements](../../internal/decisions/routing.md#routing-statements):
  "A pad's side is stated by `side`, ...", whose paragraph on sides that don't
  reproduce goes, and whose report is the decide pass's (step 3); "The lowering
  keeps the room of the end pad ...", the line ends and the crossed stacks
  (steps 7, 8).
- [decisions/rows.md](../../internal/decisions/rows.md): that the placed rows
  give a ring's conductor pieces their edges (step 5).
- [lowering.md](../../lowering.md), "The lowering's choices and their
  statements": the objective, and a side's default.

## Not chosen

- **A stated side held in the draw pass only.** It reproduces the folded
  cascode, and the decide pass no longer widens the rows for a stated side: a
  weaker override, against the first premise.
- **The decide pass's sides held by a draw pass that still optimises,** the
  first repair: two models, one held to the other's optimum.
- **The sides' ties after the wire length alone,** the draw pass as it is: it
  closes one cause and leaves the models apart.
- **The choices settled before the coordinates are solved.**
  `Constraints::settle` drops the transient rows, equal coverage's and the
  gates' budgets among them, so the coordinates could then break a statement
  that the decision met.
- **The model reduced by the decision, no row dropped, for the coordinates:**
  the same point in each of the 45 layouts, for no less work
  ([A reduced model, not taken](#a-reduced-model-not-taken)).
- **The other binaries tied before the coordinates,** a latch-up step's, a
  frames' side's, a place's by a matched gate: the same coordinates in each of
  the 45 layouts, for 2 % more work, and a change to what the contract says
  decides them.
- **New fields in placed.proto for a ring's pieces:** `Rows.edges` says what the
  lowering would read.
- **The decide pass's constraints carried in the decision:** tens of thousands
  of rows a layout, where the point and the choices say the same.
- **The rows' placement in the program, the rows moved as data, a joint
  placement and routing solver:** rejected before, and nothing here needs them.
- **A tolerance on the span,** or on any level: unbounded the other way, as the
  current DAC shows.
- **K = 10:** five layouts more take height for wire, the folded cascode 900 nm
  for 14.6 µm, and without the line ends its lengths' solve passes a solve's
  limit and it fails to draw ([Step 6](#step-6-the-objective-measured)).
- **K = 1,000:** nearer strict order, and the resistor preamp's steps leave the
  axis again, as its place is worth about 180 nm of wire a nm of span.
- **The line ends dropped,** question 5's alternative: on the 23 layouts on
  gf180mcuD the padless ends go from 421 to 844 and DMF.5's findings from 396 to
  828, and with the box at K = 100 too, to 876 and 860; the size variants'
  padless ends on gf180mcuD go from 926 to 1,121, and with K = 100 too one
  variant fails its work limit. G13 leaves the new ends padless for want of
  room: by its reasons, 355 ends for metal or cut spacing where today 43 are,
  and 258 for a same-net corner neck where today 92 are. Why the end pads' room
  doesn't hold what the level holds, step 6 didn't study; the level stays until
  a constraint holds it. It would save 4.0 % of the 45 layouts' area, 14.2 % of
  the current DAC's on gf180mcuD, and up to 15 % of the mirror bank's and the
  current mirrors' ([The ends](#the-ends)).
- **An objective without a number,** which the user would prefer: none was found
  that bounds the trade both ways, and none is sought now; K is revisited only
  if it proves a problem.
- **Goals by block,** a target for the area or the wire: the lowering would
  model specs.
- **The wire length before the span:** K at 0, and every gap grows for any wire.
- **Strict order kept, and more statements:** three ports stated a workaround in
  two weeks, and each was found by a failed check.
- **Carrying a side only where the layout would otherwise be infeasible:** no
  clear statement of when.
- **The decide pass's bounds exact for each option, now:** rows by option for
  the orders' distances, which were bounded by all rooms so that pinning a room
  frees no order, before anything shows a gap that they would narrow.
- **The sides' ties between the rooms' and the orders',** as the contract's key
  has its kinds: a side's tie before the orders' and the gaps' leaves them other
  points to be broken over, and today's rooms, orders and gaps could move.
- **Another rule for the coordinates that ties place,** as toward a frame's axis
  or toward the median of a wire's terminals: no case is known of the present
  rule costing a block.
- **A term of the objective for crossed stacks:** a pad that G13 can't draw is
  the guideline's matter, a constraint by default that a statement releases.
- **The single-cut pass without its solves:** 7 % of the work, for an early
  conflict and a room that would have to be found otherwise.
- **The objective's steps before the stick ports are done:** each port would
  chase an objective that moves.
- **The rings' pieces in the model before step 4:** no layout needs it, and it
  asks a change of the rows' crate.

## Open questions

None: each is [decided](#decided), 4 and 5 on 2026-11-21.

## Appendix: the measurements

**Step 6's probes** are published, never to be merged, on the branch
`t3/lowering-objective-step6-probes` at
096f078079a42e53a867e1b39e54a2658060781d: main at 8f6af9b67 with
`scratch/lowering_step6/` added, each target tagged `manual`. Its README gives
every command of [Step 6](#step-6-the-objective-measured) with its inputs. They
change no merged code: `objective_probe.patch` is applied to a clean tree to
build the variants' program, which `LEDARE_PROBE_OBJECTIVE` steers, and the tree
is reverted; `record.py` draws each layout with it and keeps what each drawing
reports, `dmf5.py` runs the guideline deck, `compare.py` compares two
recordings' drawings, and `limits.sh` re-solves a decide pass at lower limits a
solve.

**The study's probes** are published, never to be merged, on the branch
`t3/proposal-lowering-objective-probes` at
44df68012e61a694dcc46dfe40eb373e35986e13: main at c5894ed1b, the commit studied,
with `scratch/lowering_study/` added, each target tagged `manual`. Its README
gives every command below with its inputs; a fresh checkout of the branch reran
the census of two layouts, the narrowing of inverter x3's and both drivers. They
change nothing of the lowering:

- `record.py` draws each of its 49 layouts in its process, as
  `derived_gaps_test` does, and keeps each request, its result and its trace
  (`lower --trace`). Four are copies of a diagram without what its port stated.
- `analyze.py` reads a recording: the decide pass's solve, its point and its
  side binaries from the trace, the drawing from the result.
- `variants.py` rewrites a recorded model and solve as traces; its header states
  each variant's transformation.
- `resolve.rs` builds each trace's model as the metric (the crate `metric`,
  private to the lowering, hence `--check_visibility=false`) and solves it, at a
  build's limits unless its flags raise them; `--narrow` names rows that can't
  all hold.

```sh
git fetch origin t3/proposal-lowering-objective-probes
git checkout 44df68012e61a694dcc46dfe40eb373e35986e13
B="timeout -k 60 -s INT 3600 bazel --max_idle_secs=300 --host_jvm_args=-Xmx3g"
F="--check_visibility=false --jobs=8 --local_resources=cpu=8 --local_resources=memory=8192"
O=scratch/lowering_study/out
mkdir -p $O
$B build $F //scratch/lowering_study:resolve
$B run $F --build_runfile_links --script_path=$O/run_record.sh //scratch/lowering_study:record
$B run $F --script_path=$O/run_variants.sh //scratch/lowering_study:variants
R=bazel-bin/scratch/lowering_study/resolve
V="bash $O/run_variants.sh"

# The census.
bash $O/run_record.sh --output=$O/rec
$B run $F //scratch/lowering_study:analyze -- $O/rec > $O/analysis.txt
python3 scratch/lowering_study/table.py $O/analysis.txt

# The rows of the decide pass's model that the drawing breaks.
for L in inverter_x3_sky130A current_dac_gf180mcuD folded_cascode_gf180mcuD; do
  $V drawn $O/rec/$L $O/var/$L
  $R --narrow --budget=2000 --work-limit=500 $O/var/$L/drawn.binpb
done

# Gaps pinned.
bash $O/run_record.sh --output=$O/recpin --pin --only=inverter_x3_sky130A \
  --only=current_dac_gf180mcuD --only=folded_cascode_gf180mcuD
$B run $F //scratch/lowering_study:analyze -- $O/recpin

# Slacks and weights: <layout> <slacks, nm> <weights>.
scratch/lowering_study/sweep.sh mirror_bank_free_sky130A 0,5,10,25,50,100,250,500,1000 1000,100,20,5,1
scratch/lowering_study/sweep.sh mirror_bank_free_gf180mcuD 0,5,10,25,50,100,250,500,1000 1000,100,20,5,1
scratch/lowering_study/sweep.sh mirror_bank_sky130A 0,5,10,25,50,100,250,500,1000 100,20,5,1
scratch/lowering_study/sweep.sh mirror_bank_gf180mcuD 0,5,10,25,50,100,250,500,1000 100,20,5,1
scratch/lowering_study/sweep.sh current_dac_gf180mcuD 25,250 100,10
scratch/lowering_study/sweep.sh folded_cascode_gf180mcuD 25,250 100,10
scratch/lowering_study/sweep.sh ota_low_offset_sky130A 25,250 100,10 base weight_100 weight_10 slack_25 slack_250
scratch/lowering_study/sweep.sh ota_low_offset_free_sky130A 25,250 100,10 base weight_100 weight_10 slack_25 slack_250

# Every tie in one solve, the reduced model, the decided point in the draw
# pass's model, each at a build's limits; each level's work on the two
# costliest; the decided point against the drawing.
for L in $(ls $O/rec | grep -v -E '_free_|\.stk$'); do
  P=; case $L in current_dac_gf180mcuD|folded_cascode_gf180mcuD) P=--prefixes;; esac
  echo "=== $L"; scratch/lowering_study/complete.sh $L $P
done > $O/complete.log
python3 scratch/lowering_study/census.py $O/complete.log
$B run $F //scratch/lowering_study:analyze -- $O/rec --against=$O/cmp
for W in 3 2.5 2; do $R --budget=3000 --work-limit=$W $O/cmp/current_dac_gf180mcuD/complete.binpb; done
for W in 5 4 3.2; do $R --budget=3000 --work-limit=$W $O/cmp/folded_cascode_gf180mcuD/complete.binpb; done

# The guard rings.
$B run $F //scratch/lowering_study:analyze -- $O/rec --rings

# The low-offset OTA's columns.
L=ota_low_offset_free_sky130A
$V toward $O/rec/$L $O/tow/$L --node='X@x1'
for f in $O/tow/$L/*.binpb; do $R --budget=3000 --work-limit=1000 $f; done
$V shown $O/rec/$L $O/tow/$L --show='^(X|O)@(x1|out1|x_low|out_low)\.x$'
$V write $O/rec/$L $O/hold/$L --slack= --weight= --hold='X@x1.x>=-103'
for n in base held; do $R --budget=3000 --work-limit=1000 $O/hold/$L/$n.binpb; done
$V report $O/rec/$L $O/hold/$L --show='^(X|O)@(x1|out1)\.x$'
```

**The transformations** behind the causal diagnosis and the candidates, each of
the decide pass's recorded model and solve, which is the first request's second
pass's solve with levels:

- **The drawing in the decide pass's model** (`variants drawn`): a row for each
  of its choices' binaries, but the sides', and each row's and frame's offset
  that holds it at the recorded solve's value, and a row for each node that
  holds its x and y where the last request's result drew it. `resolve --narrow`
  then gives rows of the model that can't hold with them.
- **Every tie in one solve** (`complete`): the solve's ties, then each near
  pair's side binaries but its first, last first, then the coordinates in the
  order of the decide pass's `assembled` event (`Constraints.ties`), then the
  rest by name.
- **The reduced model** (`reduced`): a row for each binary of a room, an order
  and a side and each row's and frame's offset that holds it at the value that
  the solve with the sides tied gave it; no row dropped; the same ties as
  `complete`.
- **The decided point in the draw pass's model** (`indraw`): the last request's
  last solve's model, with a row for each node's x and y that holds it at
  `complete`'s value; the variables of the lowering's own stay free.
- **Slack, weight, no line ends:** as [Bounded trades](#bounded-trades) and the
  tables below name them: a row that holds the span's term at most its recorded
  least plus the slack, the wire length then before the span; the span's term
  times K and the wire length one level; the level of the line ends left out.

**The layouts.** The 41 of `derived_gaps_test`'s list but the procedural double
tail's two, with the buck stage's two and the voltage divider's four: 45. Of
them 38 make a drawing request; the inverter's, inverter x3's on gf180mcuD and
the voltage divider's draw in their first.

**The decide pass against the drawing,** over the 45:

|  |  |
| -- | -- |
| Work, single-cut, decide and draw passes | 7.6, 93.2 and 3.9 units |
| Wire length in the drawing less the decide pass's | 0 in 42; −60 nm (current DAC, gf180mcuD), −75 nm (inverter x3, sky130A), −13,145 nm (folded cascode) |
| Bounded edges, the same | 0 in 45 |
| Nodes elsewhere than at the decide pass's point | 276 of 6,673, in 21 layouts; the most 35.4 µm (low-offset OTA, sky130A) |
| Near pairs with a side to choose, decide passes | 2,191, of 6,247 side binaries |
| Sides that the drawings report | 83, in 9 layouts |
| ... the same side at the decide pass's point, by its binary | 74 |
| ... the same side holds there, its binary another | 3 (current DAC, sky130A) |
| ... another side there | 6 (folded cascode): `UNREPRODUCED_SIDES`' six |
| Shapes drawn before the routing that aren't a rigid move, 38 layouts | nplus 99, pplus 102, nwell 16; and in the buck stage and the low-offset OTA on sky130A, contact 384, mcon 54, m1 22, li 14, tap 10 |

**Gaps pinned.** Inverter x3 on sky130A, the current DAC on gf180mcuD and the
folded cascode, each drawn again with its derived gaps pinned (`record --pin`):
the same cell, in one request; the decide pass's least wire length the same as
derived, and the drawing's shorter by the same; side binaries 23 to 21, 861 to
861, 1,351 to 1,319; decide pass's work 0.035 to 0.023, 28.9 to 2.2, 30.4 to 7.2
units.

**The work of more ties and other levels,** the decide pass re-solved at raised
limits (`--budget=3000 --work-limit=1000`), in units and CP-SAT solves; as
recorded, it gives the recorded work to the digit:

| Variant | Current DAC, gf180mcuD | Folded cascode, gf180mcuD | Mirror bank, gf180mcuD | Mirror bank, sky130A |
| -- | -- | -- | -- | -- |
| As recorded | 28.916, 29 | 30.399, 34 | 3.499, 14 | 1.566, 9 |
| Sides tied after the gaps | 30.437, 50 | 34.901, 60 | 4.847, 26 | 1.711, 11 |
| Every tie in one solve (`complete`) | 32.896, 670 | 49.634, 1,087 | 5.706, 456 | 2.069, 69 |
| The same, the other binaries tied before the coordinates | 33.189, 676 | 51.601, 1,113 | 6.030, 462 | 2.365, 74 |
| The reduced model's coordinates (`reduced`) | 2.755, 626 | 15.332, 1,033 | 1.077, 432 | 0.532, 63 |
| The most conflicts in a solve of `complete` | 18 | 45 | 9 | 8 |
| Span and wire one level, K = 100 | 32.454 | 31.302 | 4.436 | 2.154 |
| The same, K = 10 | 29.111 | 39.450 |  |  |
| Wire before span, span within 25 nm | 30.829 | 29.380 | 3.620 | 1.590 |
| The same, within 250 nm | 32.431 | 34.436 | 3.645 | 1.637 |
| No line ends | 27.254 | 28.355 |  |  |

The first version of this proposal gave 42.8 and 112.4 units for every tie in
one solve. Those were `rest` and `sides_rest`, which tie the coordinates by
name, the solve's order for what no tie names, where the contract's is the
graph's: 42.657 and 42.781 units on the current DAC, and 112.358 and 105.601 on
the folded cascode.

**Every tie in one solve,** over the 45 (`complete.sh`, `census.py`):

|  |  |
| -- | -- |
| Work as recorded, with the sides tied, complete | 93.2, 102.3 and 135.0 units |
| ... the same with the other binaries tied before the coordinates | 138.3 |
| ... the reduced model's coordinates | 35.7 |
| `complete` at a build's limits | optimal in 45; so are `sides`, the other binaries tied and `reduced` |
| `complete`'s point against `reduced`'s, every variable but the binaries | the same in 45 |
| ... against the other binaries tied before the coordinates | the same in 45 |
| `complete`'s point, each node held so, in the draw pass's model | every row holds in 45 |
| `complete`'s point against the drawing, node by node | the same in 40 |
| ... current DAC, gf180mcuD | 20 of 263 nodes, by 15 nm |
| ... folded cascode | 128 of 623, by up to 625 nm |
| ... inverter x3, sky130A | 3 of 38, by 75 nm |
| ... Miller OTA, gf180mcuD | 4 of 311: `y_link`'s column by 6,050 nm, `out_cc`'s by 50 |
| ... Miller OTA, sky130A | 4 of 244: the tail's column, by 200 nm |

**A solve's own limit.** Each level's work is its prefix's less the prefix
before's (`--prefixes`): the current DAC's 1.944, 1.113, 0.839, 0.670, 1.393 and
1.380 units, 7.339 of the recorded 28.916; the folded cascode's 3.076, 2.610,
1.664, 0.976, 0.986 and 1.063, 10.375 of 30.399. `complete` at a lower limit a
solve is optimal for the current DAC at 3, 2.5 and 2 units, and for the folded
cascode at 5, 4 and 3.2.

**The guard rings** (`analyze --rings`): each first-request shape on a conductor
or a cut moved with the row that owns it by what the decision moved the row,
against the shapes as placed again. The parts that no modelled shape of their
layer and net covers:

| Layout | Layer | Parts | The tallest, nm | The routing's shapes on the layer | The nearest of another net, nm | Of the ring's net |
| -- | -- | -- | -- | -- | -- | -- |
| Buck stage, gf180mcuD | m1 | 8 | 8,405 | 399 | 1,525 | 740 |
|  | contact | 504 | 220 | none |  |  |
| Buck stage, sky130A | li | 2 | 1,265 | none |  |  |
|  | m1 | 2 | 1,265 | 840 | 930 | 560 |
|  | contact, mcon | 136, 102 | 170 | none |  |  |
| Low-offset OTA, sky130A | li | 12 | 1,660 | none |  |  |
|  | m1 | 12 | 1,660 | 160 | 200 | 95 |
|  | contact, mcon | 412, 194 | 170 | none |  |  |

The rings' taps, which no row owns, the model holds where they stood, on a layer
that the routing keeps no space from.

**What the candidates give,** at the decide pass's point, in nm, the span its
term in the solve:

| Layout | Variant | Span | Wire |
| -- | -- | -- | -- |
| Mirror bank, sky130A, no contact orders | strict | 20,140 | 1,094,360 |
|  | slack 5 to 1,000; K = 1, 5, 20, 100, 1,000 | 20,145 | 1,061,535 |
| Mirror bank, gf180mcuD, no contact orders | every variant | 28,080 | 1,177,310 |
| Current DAC, gf180mcuD | strict; slack 25; K = 10, 100 | 54,340 | 1,643,445 |
|  | slack 250 | 54,525 | 1,643,385 |
|  | no line ends (100 line ends) | 46,655 | 1,580,435 |
| Folded cascode, gf180mcuD | strict; slack 25; K = 100 (9 line ends) | 92,865 | 2,098,780 |
|  | no line ends (178 line ends) | 87,460 | 2,018,850 |
|  | slack 250 | 93,035 | 2,097,240 |
|  | K = 10 | 93,935 | 2,082,670 |
| Low-offset OTA, sky130A | strict; K = 100 | 38,615 | 1,258,445 |
|  | slack 25, 250; K = 10 | 38,625 | 1,258,115 |
| Low-offset OTA, sky130A, no single cuts | strict; K = 100 | 38,675 | 1,259,705 |
|  | slack 25, 250; K = 10 | 38,685 | 1,259,375 |
|  | `X@x1` held at −515 nm or nearer the axis | 38,895 | 1,262,145 |
|  | `X@x1` held at −4,500 nm or nearer | 38,755 | 1,261,705 |

**The ports' workarounds, removed in a copy of each diagram** (`record`'s
`_free` layouts). The drawings, in nm, the span as they report it:

| Layout | As stated | Without |
| -- | -- | -- |
| Mirror bank, sky130A: two `left_of` of contact sets | span 20,465, wire 1,061,535; `outa_left`, `outb_right` at ∓16,045, `outb_left`, `outa_right` at ∓17,075 | span 20,460, wire 1,094,360; at −8,335, +8,335, −24,785, +24,785 |
| Mirror bank, gf180mcuD, the same | span 28,580, wire 1,177,310 | the same span, wire and columns |
| Voltage divider, sky130A: `"two_y"` | box 3,610 by 24,290, wire 28,285 | box 4,010 by 24,135, wire 28,130 |
| Low-offset OTA, sky130A: one cut at `X` and `O` on the pair's tracks | `X`, `O` at ∓5,925; span 39,125 | `X`, `O` at ∓4,620; span 39,185 |

**The low-offset OTA's columns.** In the draw pass's model of the layout without
its single cuts, with `X@x1`'s x as high as it can be the first tie
(`variants toward`), the wire length is the same and `X@x1` stays at −4,620 nm:
no tie moves it. In the decide pass's model, with `X@x1` held at −515 nm or
nearer the axis (`variants write --hold`), it stands at −515 nm, the least span
220 nm more and the wire 2,440 nm longer.

### Step 6's table by layout

Each layout's cell today, its box and its wire length in nm and the line ends at
its decided point, and each variant's change of the box's width, its height and
the wire length, in nm, with the area's; "=" where the drawing is the same, "=
box and wire" where only its cuts differ:

| Layout | Today: W × H | Wire | Line ends | K = 100 | K = 10 | K = 1,000 | No line ends | Both, K = 100 |
| -- | -- | -- | -- | -- | -- | -- | -- | -- |
| Voltage divider, gf180mcuD | 5,750 × 8,850 | 15,605 | 0 | = | = | = | = box and wire | −220, +100, +100 (−2.8 %) |
| Voltage divider, sky130A | 3,610 × 24,290 | 28,285 | 0 | = | = | = | = | = |
| Voltage divider, units 2:2, gf180mcuD | 7,150 × 8,850 | 17,005 | 0 | = | = | = | = box and wire | −220, +100, +100 (−2.0 %) |
| Voltage divider, units 2:2, sky130A | 4,440 × 19,290 | 23,935 | 0 | = | = | = | = | = |
| Inverter, gf180mcuD | 3,845 × 7,440 | 18,915 | 2 | −335, +70, −555 (−7.9 %) | −335, +70, −555 (−7.9 %) | −335, +70, −555 (−7.9 %) | −425, 0, −1,610 (−11.1 %) | −425, 0, −1,610 (−11.1 %) |
| Inverter, sky130A | 2,720 × 6,800 | 15,995 | 0 | = | = | = | = | = |
| Inverter x3, gf180mcuD | 3,510 × 14,480 | 25,220 | 2 | = | = | = | −90, 0, −975 (−2.6 %) | −90, 0, −975 (−2.6 %) |
| Inverter x3, sky130A | 2,615 × 11,930 | 30,410 | 0 | = | = | = | = | = |
| Current mirror, gf180mcuD | 9,940 × 4,940 | 19,430 | 0 | = | = | = | 0, −740, −2,775 (−15.0 %) | 0, −740, −2,775 (−15.0 %) |
| Current mirror, sky130A | 8,180 × 3,585 | 13,430 | 0 | = | = | = | = | = |
| Current mirror, length 0.9, gf180mcuD | 9,340 × 4,940 | 19,030 | 0 | = | = | = | 0, −740, −2,775 (−15.0 %) | 0, −740, −2,775 (−15.0 %) |
| Current mirror, length 0.9, sky130A | 7,580 × 3,585 | 13,030 | 0 | = | = | = | = | = |
| Current mirror, length 1.1, gf180mcuD | 10,540 × 4,940 | 19,830 | 0 | = | = | = | 0, −740, −2,775 (−15.0 %) | 0, −740, −2,775 (−15.0 %) |
| Current mirror, length 1.1, sky130A | 8,780 × 3,585 | 13,830 | 0 | = | = | = | = | = |
| Current mirror, ratio 1, gf180mcuD | 6,900 × 4,940 | 16,180 | 0 | = | = | = | +200, −740, −2,035 (−12.5 %) | +200, −740, −2,035 (−12.5 %) |
| Current mirror, ratio 1, sky130A | 8,595 × 4,305 | 24,790 | 0 | = | = | = | = | = |
| Current mirror, width 3.6, gf180mcuD | 9,940 × 4,740 | 18,530 | 0 | = | = | = | 0, −640, −2,590 (−13.5 %) | 0, −640, −2,590 (−13.5 %) |
| Current mirror, width 3.6, sky130A | 8,180 × 3,315 | 13,650 | 0 | = | = | = | = | = |
| Current mirror, width 4.4, gf180mcuD | 9,940 × 5,140 | 20,330 | 0 | = | = | = | 0, −755, −2,790 (−14.7 %) | 0, −755, −2,790 (−14.7 %) |
| Current mirror, width 4.4, sky130A | 8,180 × 3,715 | 14,190 | 0 | = | = | = | = | = |
| Power switch, gf180mcuD | 21,360 × 19,510 | 183,350 | 0 | = | = | = | 0, −1,030, −3,060 (−5.3 %) | 0, −1,030, −3,060 (−5.3 %) |
| Power switch, sky130A | 28,210 × 17,835 | 301,205 | 0 | = | = | = | = | = |
| Preamp, gf180mcuD | 22,500 × 26,815 | 350,305 | 0 | = | 0, +110, −2,970 (+0.4 %) | = | = | = |
| OTA, gf180mcuD | 31,460 × 11,455 | 102,750 | 0 | = | = | = | 0, −225, −985 (−2.0 %) | 0, −225, −985 (−2.0 %) |
| OTA, sky130A | 28,000 × 9,910 | 88,935 | 0 | −30, 0, 0 (−0.1 %) | −30, 0, 0 (−0.1 %) | −30, 0, 0 (−0.1 %) | = | −30, 0, 0 (−0.1 %) |
| OTA, fast, gf180mcuD | 21,620 × 11,485 | 56,520 | 0 | = | = | = | 0, −470, −1,945 (−4.1 %) | 0, −470, −1,945 (−4.1 %) |
| OTA, fast, sky130A | 16,240 × 9,120 | 40,375 | 0 | −30, 0, 0 (−0.2 %) | −30, 0, 0 (−0.2 %) | −30, 0, 0 (−0.2 %) | = | −30, 0, 0 (−0.2 %) |
| Low-offset OTA, gf180mcuD | 28,110 × 37,925 | 507,685 | 4 | = | = | = | 0, −540, −4,415 (−1.4 %) | 0, −540, −4,415 (−1.4 %) |
| Low-offset OTA, sky130A | 86,650 × 39,430 | 1,258,445 | 0 | = | 0, +10, −330 (+0.0 %) | = | = | = |
| Double tail, gf180mcuD | 15,310 × 17,980 | 252,560 | 2 | = | = | = | 0, −440, −4,300 (−2.4 %) | −470, −220, −4,300 (−4.3 %) |
| Double tail, sky130A | 10,820 × 16,365 | 201,040 | 0 | −430, +200, +410 (−2.8 %) | −400, +200, 0 (−2.5 %) | −430, +200, +410 (−2.8 %) | = | −430, +200, +410 (−2.8 %) |
| StrongARM, gf180mcuD | 15,000 × 20,935 | 267,855 | 3 | = | = | = | −140, −235, −1,250 (−2.0 %) | −140, −235, −1,250 (−2.0 %) |
| StrongARM, sky130A | 11,160 × 14,325 | 174,290 | 0 | = | 0, +230, −5,680 (+1.6 %) | 0, −10, +1,540 (−0.1 %) | = | = |
| StrongARM, four tracks, gf180mcuD | 15,000 × 21,615 | 276,585 | 3 | 0, −540, +3,620 (−2.5 %) | 0, −540, +3,620 (−2.5 %) | 0, −540, +3,620 (−2.5 %) | −140, −235, −1,250 (−2.0 %) | −140, −775, +2,370 (−4.5 %) |
| StrongARM, four tracks, sky130A | 11,160 × 15,075 | 180,750 | 0 | = | 0, +10, −480 (+0.1 %) | = | = | = |
| Mirror bank, gf180mcuD | 73,955 × 28,760 | 1,177,310 | 0 | = | = | = | −965, −4,000, −44,380 (−15.0 %) | −1,095, −4,000, −42,300 (−15.2 %) |
| Mirror bank, sky130A | 70,505 × 20,875 | 1,061,535 | 0 | −400, +180, +600 (+0.3 %) | −400, +180, +600 (+0.3 %) | −415, +180, +4,380 (+0.3 %) | = | −400, +180, +600 (+0.3 %) |
| Miller OTA, gf180mcuD | 70,010 × 35,050 | 645,640 | 2 | = | = | = | 0, −860, −14,875 (−2.5 %) | 0, −860, −14,875 (−2.5 %) |
| Miller OTA, sky130A | 41,670 × 31,410 | 469,270 | 0 | = | = | = | = | = |
| Current DAC, gf180mcuD | 80,105 × 55,020 | 1,643,445 | 0 | = | = | = | −190, −7,685, −63,010 (−14.2 %) | −1,400, −7,125, −64,545 (−14.5 %) |
| Current DAC, sky130A | 76,525 × 33,995 | 1,402,240 | 0 | −1,000, +400, −1,800 (−0.1 %) | −1,000, +400, −1,800 (−0.1 %) | −1,000, +400, −1,800 (−0.1 %) | = | −1,000, +400, −1,800 (−0.1 %) |
| Buck stage, gf180mcuD | 80,160 × 59,475 | 2,118,695 | 0 | = | = | = | 0, −1,485, −4,295 (−2.5 %) | 0, −1,485, −4,295 (−2.5 %) |
| Buck stage, sky130A | 127,935 × 24,100 | 1,396,045 | 0 | = | = | = | = | = |
| Resistor preamp, sky130A | 17,780 × 43,475 | 530,215 | 0 | −1,200, +200, −3,400 (−6.3 %) | −1,200, +200, −3,400 (−6.3 %) | −1,200, +200, −3,400 (−6.3 %) | = | −1,200, +200, −3,400 (−6.3 %) |
| Folded cascode, gf180mcuD | 40,740 × 93,975 | 2,098,410 | 9 | = | 0, +900, −14,570 (+1.0 %) | = | 0, −5,380, −79,930 (−5.7 %) | 0, −5,320, −95,290 (−5.7 %) |
| Mirror bank without its contact orders, gf180mcuD | 73,955 × 28,760 | 1,177,310 | 0 | = | = | = | −965, −4,000, −44,380 (−15.0 %) | −1,095, −4,000, −42,300 (−15.2 %) |
| Mirror bank without its contact orders, sky130A | 70,505 × 20,870 | 1,094,360 | 0 | −400, +185, −32,225 (+0.3 %) | −400, +185, −32,225 (+0.3 %) | −415, +185, −28,445 (+0.3 %) | = | −400, +185, −32,225 (+0.3 %) |
| Voltage divider without `two_y`, sky130A | 4,010 × 24,135 | 28,130 | 0 | −400, +155, +155 (−9.4 %) | −400, +155, +155 (−9.4 %) | −400, +155, +155 (−9.4 %) | = | −400, +155, +155 (−9.4 %) |
| Low-offset OTA without its single cuts, sky130A | 86,650 × 39,490 | 1,259,705 | 0 | = | 0, +10, −330 (+0.0 %) | = | = | = |
| Resistor preamp without its four `left_of`s, sky130A | 17,780 × 43,215 | 577,695 | 0 | −1,200, +460, −50,880 (−5.8 %) | −1,200, +460, −50,880 (−5.8 %) | −1,200, +200, −3,400 (−6.3 %) | = | −1,200, +460, −50,880 (−5.8 %) |
