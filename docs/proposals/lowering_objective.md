# Proposal: the lowering decides once, by an objective that trades within bounds

Status: decided by the user on 2026-11-20 ([Decided](#decided)), but for two
questions of the objective, which stay open until step 6 measures them
([Open questions](#open-questions)). Steps 1 to 4 are built ([Steps](#steps)):
step 1 by 010cff90c, step 2 by ccd2bffc9, step 3 by !936 and step 4 by !946,
whose drawing request checks and draws the decided point, which moved no block's
layout and two of Ledare's fixtures among equal optima, its costliest decide
pass the folded cascode's, 50.5 units. Of Part 1, the first request whose decide
pass leaves every row where it stands still assembles its draw pass again on
those rows, which checks and draws the point as a drawing request's does, rather
than drawing from the decide pass's own model, whose rows stand free. Steps 5 to
8 remain, and questions 4 and 5 with them. Written on 2026-11-20 from a study of
the lowering's code at c5894ed1b and from measurements on the 45 block layouts
that lower, which [the appendix](#appendix-the-measurements) gives with their
commands, and revised after !914's review: the decide pass's one complete solve
in place of a settled second stage, the guard rings investigated, and the probes
published. It follows [lowering.md](lowering.md), whose steps made the lowering
one pure solve with open choices, and it answers what that proposal left: the
solve is run in stages whose models differ, and its objective was never
examined.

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
  [decisions/routing.md](../decisions/routing.md#routing-statements), "A pad's
  side is stated by `side`, ...", records the limit. A first repair, the decide
  pass's sides carried into the draw pass, broke six of Ledare's own invariant
  tests and was dropped.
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
[decisions/routing.md](../decisions/routing.md#routing-on-placed-terminals),
"The lowering's input, the IR and the statements, and its definition of
optimality are a stable contract ...", rejects; the rows' placement, which stays
the caller's; and the lockfile of lowering.md's step 7.

## Decided

The user's decisions of 2026-11-20, each as this proposal recommended it. The
numbers are the questions', of which 4 and 5 stay [open](#open-questions); what
each rejects is under [Not chosen](#not-chosen).

1. **The decide pass decides everything in its one solve, and the drawing
   request draws that solve's point** ([Part 1](#part-1-one-decision)). It is
   the only way found in which each choice is made once, on one model. It takes
   45 % more solver work over the 45 layouts, 49.6 units on the costliest
   against a budget of 110, and in 40 of them it draws today's cell.
2. **Where the decide pass's model and the draw pass's differ, the drawing holds
   the decide pass's bounds.** It needs no new modelling, and lengthens three
   layouts' wires by what their draw passes gained, 13.1 µm of the folded
   cascode's 2.1 mm. Bounds exact for each option come later, and only if step 6
   shows gaps that they would narrow.
3. **The sides' ties are broken after the gaps':** the key's kinds are a room,
   an order, a gap, a side, where the contract's key now says a room, a side, an
   order. After the orders and the gaps, a side's tie leaves them the points
   that they were broken over, so today's rooms, orders and gaps stay as they
   are.

Questions 4 and 5, of the objective's levels, are open.

06. **The coordinates' ties stay as they are,** each as low as it can be, in the
    graph's order. The low-offset OTA's columns aren't theirs to place, and no
    other case is known of the rule costing a block.
07. **Crossed via stacks are the end pads' room's to hold, released by
    `no_end_pads`, and no term of the objective.** A cross that G13 can't pad is
    the guideline's matter, which the lowering holds by default and a block
    releases with a reason, as !801 has the pads' room.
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
!914 showed a transient `x >= 10` give x = 10 before it and x = 0 after. It runs
today after the draw pass's last solve, for the proof, and it stays after the
last solve. The single-cut pass's stage between its two solves holds the rows
alone, and drops nothing.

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
[decisions/routing.md](../decisions/routing.md#routing-on-placed-terminals)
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

What stays is an opening in the model, which no layout uses. A layout that
decided a wire through it would be refused at the drawing request, which proves
against the shapes as placed again, as today's draw pass does: no wrong drawing
either way. Closing it needs:

- **In the lowering:** `placing::moving` to take a shape's top from another row
  than its bottom. `Rows.edges` says that already, a shape's bottom and top each
  by a row and a distance above it, and the lowering reads it today for the
  rules between frames alone (row_places.rs).
- **In the rows' crate:** `placed_rings` to give each conductor piece its edges,
  its top by the row above. Today it gives a piece its owner alone, and fills
  `edges` for a ring's taps and the implants. No field is added to placed.proto.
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

The lengths' and the line ends' rows are questions 4 and 5, open until step 6
measures them; the others are decided.

| Level | Stands for | What becomes of it |
| -- | -- | -- |
| Connections by one cut | the redundant cuts' rule, a count that sign-off holds | kept, first, strict |
| Line ends at the rooms | G13's end pads: a room across its line makes two ends that each ask a pad | open: measured and, where the padless ends don't rise, dropped: since !801 a room keeps its pads' room as a constraint, and the level costs the current DAC 7.7 µm of height (14 %) and the folded cascode 5.4 µm (5.8 %) |
| The rows' span | the cell's area, by its height alone | open: the cell's box, its height and its width |
| The wire length | resistance and capacitance, and compactness | kept; open: traded against the box at a bounded rate |
| The bounded edges' reach | the cell's box, where a boundary reaches an edge | part of the box |
| Choices not preferred | taste among equals | kept |
| The graph's order | a unique answer | kept |

### What is missing

- **The cell's width.** The voltage divider on sky130A, without the `two_y` that
  its diagram states, draws a box of 4,010 by 24,135 nm where the stated one is
  3,610 by 24,290: 155 nm less wire and 155 nm less height for 400 nm more
  width, 10.4 % more area. The box's half-perimeter prefers the stated one by
  245 nm.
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
  !801's entry lists among its later stages, not the objective's: the room of a
  via reads the via stacked on it, and `no_end_pads` releases it.

### Bounded trades

This is question 4, open until step 6 measures it on every layout. The counts
stay strictly ordered: a connection by one cut is a rule, not a cost. The
lengths would become one level, in nm:

```
K × (the box's height + the box's width) + the wire length
```

K says how many nm of wire a nm of the cell's edge is worth. Strict order is K
at infinity. The span's term and the wire length at the decide pass's point,
with the span and the wire one level at K (the span's term is the top row's
offset, which the span that a drawing reports passes by the rows' own heights):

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
folded cascode 170 nm to save 1.5 µm, which K = 100 refuses. K = 100 is
recommended: it is near the ratio of a cell's width to a wire's, at which a nm
of height and K nm of wire cost the same area. At K = 100 every layout measured
as it stands today keeps its span and its wire, to the nm, so the change is felt
only where strict order was unreasonable. K = 10 is not so quiet: the folded
cascode takes 1.07 µm of height for 16.1 µm less wire, and the low-offset OTA 10
nm for 330 nm.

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
   of the piece after it; every golden byte for byte.
6. **The objective, measured.** No code but the probe's: every layout's decide
   pass re-solved with the box, K and no line ends, each alone and together, and
   the padless ends and DMF.5 findings counted with and without the line ends.
   *Acceptance:* a table by layout in the MR, from which the user decides
   questions 4 and 5.
7. **The objective, changed,** as questions 4 and 5 are then decided, in one MR
   for the contract and one a block. Each block is requalified against its
   unchanged spec, and drops the statement that it no longer needs, as the
   mirror bank's contact orders and the voltage divider's `two_y`. *Acceptance:*
   every block's suite passes; each MR says what moved of the area and the
   figures.
8. **Crossed stacks,** in the end pads' room, released by `no_end_pads`.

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
[decisions/routing.md](../decisions/routing.md#routing-on-placed-terminals),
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

## Risks

- **Step 2 lengthens three layouts' wires.** The folded cascode's 13.1 µm is 0.6
  % of its wire; its requalification says whether it matters.
- **The objective's steps move goldens,** and each block that moves is
  requalified. The box's width and the line ends move layouts that K = 100 alone
  leaves; step 6 measures before any moves, and step 7 changes the contract
  once.
- **K is a judgement.** K = 100 moves none of the six layouts measured as they
  stand; whether it does elsewhere is step 6's to count.
- **A derivation may still read a statement** somewhere that this study didn't
  find. The fixtures' tests, which caught the first repair, catch it.
- **The complete solve takes more work,** 45 % more over the 45 layouts and 63 %
  more on the folded cascode. The budget is 2.2 times the costliest, down from
  3.6, so a larger block meets it sooner, and then states gaps.
- **Five layouts move at step 4 that the probe names;** a fixture may be a
  sixth. The step's acceptance is that each still draws.
- **A layout may yet decide a wire through a ring's opening.** It is refused at
  the drawing request, as it is today, until step 5.
- **Size variants.** A sweep's variants take their choices again, and a bounded
  trade may move more of them than strict order does; step 6 counts them.

## What it changes of the decisions

No entry is edited by this proposal; each step edits those that it changes.

- [decisions/routing.md, Routing on placed terminals](../decisions/routing.md#routing-on-placed-terminals):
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
    3); the levels, K and the box, as questions 4 and 5 are decided (step 7).
- [Native rows and frames](../decisions/routing.md#native-rows-and-frames), "A
  gap between native rows is pinned, or at least a value, ...": what an `auto`
  gap is and the rejected weighted sum, with what changed, if question 4 is
  decided so (step 7).
- [The lowering](../decisions/routing.md#the-lowering): "Budget the metric
  solve's work ...", the most that a layout takes (step 4); "A clearance proof
  is sought only where a pass draws ...", which request proves (step 4).
- [Routing statements](../decisions/routing.md#routing-statements): "A pad's
  side is stated by `side`, ...", whose paragraph on sides that don't reproduce
  goes, and whose report is the decide pass's (step 3); "The lowering keeps the
  room of the end pad ...", the line ends and the crossed stacks (steps 7, 8).
- [decisions/rows.md](../decisions/rows.md): that the placed rows give a ring's
  conductor pieces their edges (step 5).
- [lowering.md](../lowering.md), "The lowering's choices and their statements":
  the objective, and a side's default.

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

Two, of the objective's levels, each the user's to decide once step 6 has
measured it. The others are [decided](#decided).

4. **One level of lengths at K, the box with its width?** It waits for step 6's
   table of every layout's decide pass with the box, with K and with both.
   *Recommended,* at K = 100.
5. **The line ends dropped?** It waits for step 6's count of the padless ends
   and the DMF.5 findings with and without them. *Recommended* if it counts no
   more padless ends without them.

## Appendix: the measurements

**The probes** are published, never to be merged, on the branch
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
