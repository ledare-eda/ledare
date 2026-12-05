<!--
SPDX-FileCopyrightText: Lumiary AB
SPDX-License-Identifier: Apache-2.0
-->

# Proposal: the lowering as one pure solve, with open choices

Status: done, with step 7 superseded. Every step is built but step 7, the
lockfile, which the user deferred on 2026-11-22, as no block needs it: stating
choices in the layout file has been enough (decisions/routing.md, "The lowering
decides every open choice inside one solve, ..."), and step 4 was merged into
step 3. The owner rejected the lockfile on 2026-12-05 as too heavyweight, in its
workflow and its implementation, for a niche problem: a stick diagram's
`<block>_stick_pin` writes the rooms of vias' cuts and the gaps that a free
solve chose into the diagram itself, under a switch (decisions/routing.md, "A
block's `<block>_stick_pin` states back into its diagram ..."). Steps 1 to 3 and
5 are done, step 3 with step 4's gaps and step 5's orders, under its contract
("The lowering's input, the IR and the statements, and its definition of
optimality are a stable contract ...", "The lowering's objective is
lexicographic: ..."), and step 8 ("The files"), before step 6: the lowering's
code in a package of its own, its long functions broken up; and step 9 ("The
request as a value"): the lowering reads requests of plain values, apart from
its caller's code. The concepts of "What the IR means", "The line between the IR
and the lowering", "One solve" and "A pure function" below are decisions in
[decisions/routing.md](../../internal/decisions/routing.md) ("The routing IR
denotes the set of layouts that have what it states, ...", "The IR fixes what is
discrete; ...", "The lowering decides every open choice inside one solve, ...",
"The lowering is a pure function from data to data, ..."), and the
[profile](#profile) orders the steps after it. Step 2 made the lowering pure, as
"A pure function" below says, its loops unchanged and no layout moved. Decided
here too: the solve's limits on its work, not its time, a build's always and a
tool's only by the program's flags ("Without a lockfile"), a lockfile only if a
block needs it (step 7), and each kind's default, the solve's choice under the
contract's objective ("Open choices"). The rest is decided as each step records
it in decisions/routing.md. Steps 9 to 11 were done before step 6: the
lowering's input and result as protobuf messages, so that it could run as a
program of its own, on an IR that its clients expand into alike ("A program on a
general IR"). After step 11 the lowering moved to Rust as that program
([lowering_in_rust.md](lowering_in_rust.md)), and step 6 comes after that swap,
written once in Rust (lowering_in_rust.md's Decided, 12). Step 12, the changes
that the port deferred, is done. Step 6, reporting with no command, is done: the
lowering reports each open choice's value, by the graph's names, and its clients
state what they pin: the objective's levels and the CP-SAT work, a work limit
that names what spent it and what its pass left open, the pairs whose every
relation the differences rule out, the values of the rooms, the orders and the
gaps, read from the report alone, and the pads' sides that the solve chose,
which a statement of its own pins (`side`).

The lowering (`ledare/layout/routing/lowering/`) binds a routing graph, the IR
that pictures and authored routing expand into, to placed geometry. This
proposal gives it a stated scope: what the IR means, what the lowering may
decide, and how it decides it, so that each later change to it follows one rule
rather than adding a mechanism of its own. It doesn't seek the one right
boundary between the IR and the lowering; the design space is large and many
choices in it are matters of taste. It seeks a consistent one.

## Why

- **Size.** lowering.py had 835 lines in its first commit (eb214f6c9) and has
  6,218 at 47a37d13d. `_lower` alone is 1,311 lines, and ten functions are over
  100\. The metric solve beside it (metric.py, 1,440 lines, its longest function
  123\) is in better shape.
- **Time.** The folded cascode's README records about 10 s to draw it, 19
  lowerings, before the redundant cuts and the same-metal statements were built
  (2abe8b80d); at af2db936c a fresh drawing of it takes 301 s on a quiet
  machine. A scratch probe in G13's measurement put the metric solve's stage at
  3.3 s at most. The [profile](#profile) finds most of the time in the loops
  that each run the whole lowering again, not in the solver:
  - for a picture, `draw`'s attempts (pictures/expansion.py), up to 40 passes,
    which add orders that the separation proof lacks, turn added orders that
    take part in a conflict, and place the rows again wider and draw from
    scratch there; it calls `lower` with `widen=False`, so `lower`'s own
    widenings don't run under it;
  - for authored routing in Python, `lower`'s widenings instead, up to 8
    (`_WIDENINGS`), which place the rows again at the room that a conflict asks;
  - inside each lowering, under either, `_lower_doubled`'s passes, which solve
    first without the second cuts that it forces, then with them, then with the
    vias turned, then the fallback, and `_lower_clustered`'s re-solves, for the
    gaps that cut arrays ask.
- **Path dependence.** Those loops decide by failing and solving again, so what
  they draw can depend on the path they took, not only on what they were given.
  Building G13's relaxed spaces met one case: a branch that only free gaps open
  (`_second_cut_room`) made the double tail on gf180mcuD draw differently at its
  derived gaps pinned than at the same gaps derived, which the derived-gaps test
  (`framework_tests/derived_gaps_test.py`) holds equal.
- **Scope.** The decision "Routing is authored on placed terminals, and
  automatic routing is to be rebuilt on top of it" gives the lowering sizing and
  placing by the rules, never a detour, a layer or a topology. It now also
  completes orders, chooses each via's cuts and their axis, decides which cuts
  form arrays, translates the techniques (same metal, equal coverage, spacings,
  widths) inline, and finishes shapes for the rules (filling contacts with cuts,
  notch fills, pads for minimum area). Doing many things isn't wrong in itself:
  what the lowering doesn't decide, a block's author must, and choosing well
  across many variants would need a sweep tool. What is missing is a rule for
  how it decides.

## Profile

What each loop costs, measured before any step moves one: at af2db936c, on an
AMD Ryzen 9 7950X (16 cores, 32 threads, 61 GiB), in a quiet window. The only
other work on the machine was another agent's, in its own worktree, which was to
run light ngspice probes; samples of the load every 10 s over the seven longest
runs below showed no ngspice, a 1-minute load average of 0.8 to 1.5, and no
other process above a tenth of a CPU but in brief blips. Each drawing's wall
time is its CPU time within 0.1 %.

Each layout was drawn fresh by its `<block>_<pdk>_profile` target, one at a time
and without cProfile, in one process on one thread. Wall and CPU time are of the
drawing alone (`LayoutGenerator.draw`: the schematic, the child layouts, the
lowering and `finish`), not of imports. Temporary instrumentation, not
committed, timed the lowering's functions and HiGHS's `run`, and read HiGHS's
node and simplex iteration counts after each solve; it added 1.0 s to the folded
cascode's 300.3 s. To choose the layouts, every block's and variant's layout, 59
over both PDKs, was drawn so once, six at a time and with costlier
instrumentation. The slowest seven, in order, were the folded cascode on
gf180mcuD (359 s in that pass), the buck stage on gf180mcuD (44 s) and on
sky130A (21 s), the current DAC on gf180mcuD (20 s), the Miller OTA on gf180mcuD
(13 s), the low-offset OTA on sky130A (12 s) and the current DAC on sky130A (11
s); the others took under 10 s. The tables add the StrongARM and the double tail
on gf180mcuD (7 s and 5 s in that pass), to compare, and the double tail's
authored construction on sky130A, the one layout whose `lower` widens the rows
itself.

The drawings, in seconds (CPU but for wall), and HiGHS's counts:

| Layout | Wall | CPU | In `lower` | In `finish` | In HiGHS | Solves | Nodes | Iterations | Largest solve |
| -- | -: | -: | -: | -: | -: | -: | -: | -: | -- |
| Folded cascode, gf180mcuD | 301.3 | 301.2 | 285.5 | 3.2 | 69.4 (23 %) | 7,896 | 6,183 | 100,376 | 1,189.2 ms: 1, 33, 5,715 × 1,412 |
| Buck stage, gf180mcuD | 32.0 | 32.0 | 12.6 | 17.7 | 0.6 (2 %) | 1,038 | 0 | 0 | 3.0 ms: 0, 0, 3,757 × 999 |
| Buck stage, sky130A | 12.1 | 12.1 | 8.8 | 0.3 | 0.6 (5 %) | 658 | 0 | 0 | 5.8 ms: 0, 0, 7,665 × 2,037 |
| Current DAC, gf180mcuD | 14.3 | 14.3 | 9.3 | 1.7 | 2.5 (17 %) | 836 | 184 | 2,960 | 31.5 ms: 0, 0, 1,951 × 348 |
| Miller OTA, gf180mcuD | 8.9 | 8.9 | 5.7 | 1.2 | 1.3 (14 %) | 648 | 390 | 301 | 11.3 ms: 1, 3, 2,588 × 627 |
| Low-offset OTA, sky130A | 9.8 | 9.8 | 2.5 | 0.1 | 0.3 (3 %) | 274 | 128 | 378 | 7.7 ms: 1, 0, 1,556 × 490 |
| Current DAC, sky130A | 7.4 | 7.4 | 6.1 | 0.1 | 1.0 (13 %) | 350 | 96 | 1,713 | 11.5 ms: 1, 54, 2,324 × 528 |
| StrongARM, gf180mcuD | 4.8 | 4.8 | 3.9 | 0.3 | 1.0 (20 %) | 559 | 287 | 4,477 | 5.0 ms: 1, 0, 1,847 × 343 |
| Double tail, gf180mcuD | 3.7 | 3.7 | 3.2 | 0.2 | 0.9 (25 %) | 734 | 609 | 9,685 | 3.0 ms: 1, 422, 1,046 × 299 |
| Double tail, authored, sky130A | 2.5 | 2.5 | 2.5 | 0.0 | 0.8 (32 %) | 448 | 181 | 2,693 | 2.9 ms: 1, 0, 1,083 × 343 |

- **In `lower`**: every call of `lower`, the lowerings that fail among them.
  **In `finish`**: `Layout.finish`, three quarters of whose 17.7 s on the buck
  stage on gf180mcuD are G13's end pads at cuts (`relaxed_rules.end_pads`), by
  cProfile.
- **In HiGHS**: in HiGHS's `run`, over every solve: the metric solves and their
  tie-breaks, the clearance queries, the rooms and the narrowing of conflicts.
  The rest of the CPU is Python's, building HiGHS's models among it (0.04 to 1.8
  s).
- **Solves**: calls of `run`. **Nodes** and **iterations**: HiGHS's
  `mip_node_count` and `simplex_iteration_count` after each, summed. **Largest
  solve**: the one that took the most CPU, with its nodes, iterations, rows and
  columns.

The loops, by count, and CPU seconds:

| Layout | `draw`: placements; lowerings (orders, conflicts) | `draw`'s repeats | Rows placed again | `lower`'s widenings | Second cuts: first passes on; attempts (failed, most) | Second cuts' cost | Arrays' re-solves |
| -- | -- | -: | -: | -- | -- | -: | -: |
| Folded cascode, gf180mcuD | 9; 60 (8, 51) | 286.1 | 1.5 | – | 11; 367 (366, 112) | 229.1 | 0 |
| Buck stage, gf180mcuD | 4; 11 (3, 7) | 10.1 | 0.4 | – | 2; 3 (2, 2) | 4.2 | 0 |
| Buck stage, sky130A | 2; 2 (0, 1) | 1.8 | 1.4 | – | 1; 4 (3, 4) | 4.6 | 0 |
| Current DAC, gf180mcuD | 7; 39 (6, 32) | 10.7 | 1.2 | – | 2; 7 (6, 4) | 2.3 | 0 |
| Miller OTA, gf180mcuD | 5; 9 (4, 4) | 5.9 | 1.1 | – | 2; 9 (8, 6) | 2.4 | 0 |
| Low-offset OTA, sky130A | 3; 5 (2, 2) | 6.2 | 4.5 | – | 2; 6 (5, 3) | 1.2 | 0 |
| Current DAC, sky130A | 3; 5 (2, 2) | 4.1 | 0.5 | – | 2; 21 (20, 11) | 4.2 | 0 |
| StrongARM, gf180mcuD | 5; 23 (4, 18) | 3.2 | 0.1 | – | 2; 11 (10, 7) | 1.5 | 0 |
| Double tail, gf180mcuD | 3; 11 (2, 8) | 2.6 | 0.0 | – | 5; 11 (10, 3) | 2.3 | 0 |
| Double tail, authored, sky130A | – | – | – | 4: 1.5 | 3; 9 (8, 3) | 1.9 | 0 |

- **`draw`**: its placements, the rows as first placed and as each widening
  placed them, and its lowerings on them, of which those that lacked a proof,
  each a pass of added orders, and those whose constraints conflicted, after
  which `draw` turns orders, lowers again for a second cut's conflict, or widens
  the rows. **`draw`'s repeats**: its CPU beyond the lowering that it returns,
  which is what the loop adds to one lowering on the final rows: the placements
  before the last, the lowerings that failed and the rooms found for widening;
  among them **rows placed again**, `Layout._widened`.
- **`lower`'s widenings**: its loop's iterations, outside `draw`, and their CPU
  beyond the iteration that returns.
- **Second cuts** (`_lower_doubled`): the first passes, which solve without the
  second cuts that it forces, that go on to the attempts (the others fail, and
  their lowering with them), and the attempts, each a solve with the second cuts
  (`_lower_clustered`), of which those that failed and the most in one lowering.
  **Second cuts' cost**: the first passes that go on, the attempts that failed
  and the rooms that its recovery finds (`_second_cut_room`). It is part of
  `draw`'s repeats, and of the lowering that `draw` returns.
- **Arrays' re-solves**: `_lower_clustered`'s solves again for the gaps that its
  cuts' clusters ask: none in any of the 59 layouts.

The loops took the time, not the solver. `draw`'s repeats were 95 % of the
folded cascode's drawing and 15 to 75 % of the other pictures'. HiGHS took 2 to
32 % of the CPU; the rest was Python, spread over the lowering's constraints,
its separation proof and its check of the differences' cycles, no function over
9 % of cProfile's own time on the folded cascode. None of those solves branched:
of the 17,885 solves of the 55 layouts that route, none took more than one node,
which says nothing of a solve with the loops' choices inside it (below). The
largest, four of 1.1 to 1.2 s, found the rooms by which `draw` widened the
folded cascode's rows, the rows' offsets free; its median solve took 4.9 ms.

By kind:

- **Via cuts and their axis** cost the most: 229 s of the folded cascode's 301
  s, where the second cuts' search runs again whole in every lowering that
  `draw` repeats (in its last placement, six lowerings ran 23 to 33 attempts
  each and failed with a conflict, after each of which `draw` lowered again),
  and 1.2 to 4.6 s on the others, 12 to 77 % of their drawing.
- **Gaps**: placing the rows again costs 1.5 s or less but on the low-offset
  OTA, 4.5 s of its 9.8 s (taps.py's distances take most of placing its rows, by
  cProfile). The placements before the last cost up to 7.7 s, and 124 s on the
  folded cascode, but that counts the other loops too, which a drawing on rows
  placed right at once still runs.
- **Orders**: the passes of added orders cost up to 5.2 s, and 34 s on the
  folded cascode, where `draw` completes them again from scratch on each
  placement; a conflict that the first pass finds costs little (0.2 to 0.5 s
  each on the folded cascode).
- **Arrays**: no re-solve for them occurred in the 59 layouts measured, so no
  repeated cost was measured there; pictures/widths_test.py's cases of two
  landings' arrays and of four small landings exercise that re-solve
  (`_Clustered`, `_lower_clustered`).

So by payoff, after purity, the via cuts come first, then the gaps, then the
other kinds, the orders last; the [steps](#steps) follow that order. What a
solve with a kind's choices costs in place of its loop is not measured: these
figures are what the loops cost today, not what moving them saves, and a solve
with the choices' binaries may branch where none does now.

## What the IR means

A `Graph` (routing/graph.py) states straight conductors, their layers and
connectivity, relative orders, correspondences and the techniques' statements,
and no coordinate ("The routing IR states no coordinate; typed objects place
what is given"). It denotes the set of layouts that have all of these. With
every open choice at full auto, the lowering returns the best member of that set
under the PDK's rules and the block's statements, by its objective, or proves
that the set is empty and says what room between the rows would make it
non-empty. A solve that reaches its work limits
([Without a lockfile](#without-a-lockfile)) does neither: it proves nothing of
the set, and says to state some choices. A choice at heuristic auto restricts
the set (`cut_choices("heuristic")` narrows each group's rooms to one cut's and
two along one axis, by the rule of decisions/routing.md, "The lowering's
objective is lexicographic: ...", and excludes some legal layouts, a narrowing
rather than a value), so then the lowering returns the best member of the
restricted set, and a conflict proves only that set empty, not the whole: the
restriction is the layout's to lift, by setting that choice to full auto.

## The line between the IR and the lowering

The IR fixes what is discrete; the lowering chooses what is continuous, and the
discrete choices that the IR marks open:

- **Discrete, the IR's:** topology, layers, connectivity, orders.
- **Continuous, the lowering's:** coordinates, widths, gaps.
- **Open discrete choices:** a discrete choice that the IR leaves open,
  explicitly, which the lowering decides and a layout can state exactly: a via's
  room for its cuts and its axis, one for the via across its stack, an order, a
  pad's side, a gap's mode; a via's group follows from the IR by a fixed rule,
  which a statement of its room takes it out of. Where a shape stands under a
  statement of the same metal, on a side of a matched device's gate or where it
  crosses a row of gates that it covers alike, is a coordinate, which the
  statement bounds and the solve places by binaries, the pattern for the open
  choices' in the solve. Coordinates are never stated as values ("Not chosen":
  dimensions in a lockfile).

What the lowering realizes deterministically from solved coordinates, and which
can't break a constraint, stays the lowering's too: fills inside a gap of one
net, end pads in room that the solve reserved, cuts that fill a pad of fixed
size.

## One solve

Every open choice is decided inside one solve, the metric solve's, which has
integer and binary variables already (`CHOICE`, `BINARY`). Nothing is decided by
solving, failing and solving again around it. So the lowering's result is a
function of its inputs, never of its search history.

## A pure function

The lowering takes data and returns data, without mutable object parameters:

- **Inputs:** the IR, a snapshot of the placed geometry, the PDK's rules, the
  block's statements and the open choices' settings.
- **Result:** the shapes, the value chosen for each open choice, the rows'
  placement and what `Layout.finish` needs; or, where the set is proven empty,
  the conflict and the room; or, where the solve reached its work limits, that
  failure, which says to state some choices.

The caller applies the result to the `Layout`. Before step 2,
`lower(layout, ...)` drew into the `Layout`, placed its rows again
(`Layout._widened`), recorded what it drew for `Layout.state` and
`Layout.finish` (`_drew`), restored the rows when it failed
(`Layout._restoring_rows`), and filled `made` as an output parameter. Now
`lower`, since step 9 the lowering's caller's side (routing/lowered.py), reads a
snapshot (`Layout.snapshot`), builds the lowering's requests from it, places the
rows again on it between them (`Snapshot.widened`), and returns what they drew
(`DrawnGraph.routed`), which `Layout.apply` draws; a failed lowering's error
carries what the room's request reads of it, from which the room builds its
constraints again. A pure lowering needs no undo: a trial's result is discarded.
Caches that depend on the PDK alone (`Tech`'s cached properties, as
`Tech.conductors`) can stay.

## A program on a general IR

The lowering is pure, but before step 9 its input was objects of its caller's
process: it read a snapshot (`Snapshot`) that held the PDK's rules as a `Tech`,
the schematic and the native rows. Since step 9 it reads a request of plain
values, which its caller (routing/lowered.py) builds from the snapshot. Its
order completion's rule is its own (`open_orders.COMPLETION`, over the graph's
joins), which no caller passes but to reverse it, as the soundness test does
(`Request.completion`), and the gaps that the picture's declarations hold equal
are its request's statements (`Alike`). Steps 9 to 11 make the lowering's input
and result protobuf messages, so that it could run as a program of its own on a
request. They also make its input an IR that its clients expand into alike:
authored routing in Python, the pictures, and stick diagrams
([stick.md](stick.md)), a stored form of a block's rows, tracks and columns that
a stick view reads.

General means general across these clients, not a router's input. Each of them
draws its wires on tracks on placed terminals, most often between and over
native rows; authored routing also lands on placed passives' terminals without
native rows (the voltage divider's). The IR keeps what they share: placed
terminals, a landing on a track between two of its nodes (`Via.on`: a picture's
`◆` on a collector, a document's column in brackets with a set of contacts), a
rail's continuation, a free end, an item held within an object's x-extent or at
one of its ends (`Within`: a document's column within a band's ends, a strap's
landing at its rail's end, decisions/routing.md, "A column written within a
band's ends is held there by the IR's own relation, ..."), the techniques'
statements. It keeps no client's syntax: a picture's lines and columns, a
document's brackets, an expansion's names. And its rules are the least
constrained that any of its clients needs: an IR whose rule were one client's
would hold every client to it. A client that means more states it. A picture is
fed a picture, and what its drawing restricts is the picture's statements, not
the IR's rule.

The request:

- **The graph,** as today: nodes, segments, the orders that bind, the withins,
  correspondences and the techniques' statements.
- **The statements,** as messages keyed by the graph's names: the vias' cuts and
  the cut mode, orders, least spaces, unrelated conductors, spacings, widths,
  shields and the same metal; gaps held equal, by the rows' names (`alike`); and
  those of the orders' completion, below.
- **The placed geometry:** the shapes drawn so far, their extent, the matched
  passives' terminals, the edges that abut, the pins' places and whether the
  cell is finished; and the native rows as data, where there are any:
  - each row's place, envelope and frame, a passive row's clearance, and the
    frames' alignment;
  - which devices it encloses as matched, and which of its contacts are matched;
  - its objects as typed records (its bound, rail, contacts' supports and metal,
    by row, role and net, with their layers and own spaces), in place of names
    that the lowering parsed: graph_order.py's key read `row.`, `metal.`,
    `native.` and `.rail` (step 10 made them records, `Object`);
  - the shapes that it owns and the edges anchored to it;
  - each gap's mode, and its stated bound kept apart from the placement's least;
  - the reaches and the latch-up limit's steps, measured at the least placement.
- **The rules:** the PDK's descriptor (`pdk_pb2`), from which the program builds
  its `Tech`; and of the schematic, the nets in their order, the ports' edges,
  and the devices and intents that the statements read.

Step 9's request holds every field of the snapshot and the rows that the
lowering reads (request.py, rows.py); this list was written before it.

**The orders' completion.** Where the separation proof lacks an order between
two objects, the IR's rule completes it with every relation that keeps them
apart: either one left of the other, or either one below the other. On two
shapes of one layer it keeps apart that layer, and for a cut the metals that
enclose it but a run's that joins the two (`_completing`); on two layers, every
layer. A client narrows that with statements, by the objects' names:

- an order, as today, which the solve holds;
- of a pair, the relations that the completion may take, and the one that the
  client prefers, which the objective's term of the choices counts the solve for
  not taking. A pair with no relation stays the proof's, which refuses a drawing
  that stands its two shapes nearer than their space (`Unproven`), as does a
  pair of a shape drawn before the routing that no object holds, which no order
  can name.

No client states a rule of its own: every lowering completes by the IR's, a
picture's and authored routing's alike (decisions/routing.md, "Every layout
completes its orders in the lowering's solve, ..."). In the IR:

- A picture states nothing of the completion, which the IR's rule completes,
  preferring no relation. What its drawing binds it states already, as orders: a
  row's against the nearest item beyond its brackets, and those of its
  expansion. An author who means a relation that the picture leaves open states
  an `order`.
- Authored routing in Python states nothing of the completion either: its orders
  narrow the solve's choices, as a stick diagram's do, and a pair that it
  doesn't order gets the completion's relations where the proof lacks it apart.
  With every lowering completing so, of the 59 block layouts only the authored
  double tail on SKY130 moved, 0.19 µm taller, its verdicts the same.
- A stick diagram states its written order, as the one relation where it binds,
  and prefers none where it doesn't.

So the lowering reads no line, column or frame, no client is held to another's
rule, and no client states a relation per pair of its objects, which today's
rule, stated so, would: a number that grows as the square of a picture's
objects. The pictures' layouts move where the IR's rule completes otherwise.

A probe on commit d4f8a1ae0's lowering (0a8227050) widened the pictures'
completion in the solve, on the 55 of the 59 block layouts that lower; commit
8ec576c81's description gives its tables. Commit d4f8a1ae0 fixed the defect that
an earlier probe found: the candidates and the proof read a straight run of
several segments as one footprint, but an order that the completion took along
the run, named by its first segment, held that segment alone. It also narrowed a
completed order to its items' own shapes, not a wire's end pads. Against today's
rule, 369 order choices and 88 of CP-SAT's deterministic units of work in the
decide passes, the most in one layout 45 of its budget of 110, the IR's rule
alone, every relation of every candidate pair and none preferred, took 682
choices and 78 units, the most 41, and drew all 55. Ten moved, none larger: the
folded cascode on gf180mcuD 1.1 % smaller, the others within 0.1 % of their
area. On the ten, DRC, LVS and the matching test pass, each one's extracted
capacitance moved by about 0.5 % at most in total, and the difference between
each differential pair's halves by about 0.05 fF at most; their post-layout
specs didn't run. Of the 1,126 pairs that the pictures relate, 32 stood opposite
to the drawing, against 8 under today's rule; 29 of the 32 took the reversed
relation, and the 8 are pairs drawn on different lines that the solve stood side
by side. The probe kept the expansion's orders, which a picture states in the IR
too, so it covers pictures, not a client that binds less, as a stick diagram. It
also found a hole in the separation proof, which step 10 closes first.

The result:

- the drawing, as today but without objects: the shapes, the pins, the wires at
  the cell's edges, what `Layout.finish` checks, the open choices' values (step
  6 reports every one's), the objective's levels at what it drew and the CP-SAT
  work of its passes;
- or the conflict, its rows carrying the graph's names and the statements that
  they come from as fields, where `draw` parses their text today;
- or the work limit.

The room is a solve of its own, which the error solves when it is read: since
step 9 a request of its own (`passes.room_of`).

**The rows placed again** were the one input that wasn't data before step 9.
Between its decide pass and its draw pass, the lowering placed the rows again at
the solved gaps (`Snapshot.widened`), which runs the rows' placement, its
planning, stacking, implants and wells, taps and rings: about 9,700 lines. Since
step 9 the program places no rows. Where the solve decides gaps, it returns its
decision and what its first passes found, so that nothing is solved twice: the
option that it took of each choice (`Decided`), with each choice's options; the
gaps, the orders, the arrays' selection and the crossings; and the vias that the
single-cut pass found may keep one cut, and those that statements name, which
the single connections' final check reads after the drawing. The caller
(routing/lowered.py) places the rows there, as `Layout` does, and asks for the
drawing: a second request that holds the first whole, the decision and the rows
as placed, and solves the draw pass alone. So a lowering solves what it solved
before, the single-cut, decide and draw passes once each; the requests split it
where it placed the rows again, between the decide pass and the draw pass. The
single-cut pass's constraints, which only the room of a failed drawing reads,
are built again for the room's request, without a solve (`_single_room`). The
draw pass already is the lowering with every choice stated, on the rows pinned.
So the pins' guarantee holds across the two requests as it holds across the
passes.

The caller keeps what makes a lowering a transaction, outside the program: it
holds the snapshot that it lowered on, places the rows again on it, not in the
layout, and applies the drawing with the rows and the statements staged only
once both requests succeed, refused as `Layout.apply` refuses a result where the
layout has changed since the snapshot. A drawing that fails leaves the layout as
it was, as `draw`'s does today.

**Names are the clients' keys.** The program reports each choice by the graph's
names of what it is about, and reads nothing from a name's spelling. A client
keeps its names across edits: a document binds every row, rail, track and
column, and a picture's names hold where they name its named columns and lines,
not where they count ("Open questions").

**The messages are the boundary,** and the code keeps its frozen dataclasses. A
message's Python class can't replace them: it isn't hashable, and the code tells
the IR's kinds apart by their types. Where the solve's tie-breaks read an order,
the graph's or the netlist's, the messages keep it in repeated fields.

## Open choices

Each kind of open choice is a setting that the layout file can state. Of these
modes, each kind offers those that make sense for it:

| Mode | Meaning |
| -- | -- |
| full auto | exact: integer variables in the solve |
| heuristic auto | a deterministic linear rule or stand-in, in the same solve |
| bounds | a range of a continuous value, as a gap's `at_least(n)` |
| exact value | the layout states the choice |

Bounds are for continuous values only. A discrete choice is at full auto, at
heuristic auto or stated; a bound on one (two cuts at least) would leave a
discrete decision to the solve that no lockfile entry records, so where such a
restriction is wanted it is a value or a kind of its own.

Each kind's default is the solve's choice under the contract's objective, among
the options of a rule that the contract states, as an order's relations are
those that keep its two items apart (the IR's rule, "A program on a general
IR"). Row gaps are the pattern already: `auto`, `at_least(n)` or a number. A
small block leaves its choices at their defaults; a slow one states some;
searching again is setting them back to auto. lowering.md lists every kind, its
default and the statements that pin it, with those to come ("The lowering's
choices and their statements").

The solve's objective (area and wire length) is a proxy for what a block cares
about, not its specs: a choice that barely moves the area can matter
electrically, an order beside a sensitive node or a via on a matched path. So
every kind can be stated exactly in the layout file, and the defaults rest on
judgement, not on the objective alone.

## The rules in one solve

A PDK rule enters the solve in one of three forms:

1. **A linear constraint:** most spaces, enclosures and widths, as today.
2. **A disjunction:** "these cuts form an array, or they keep the array's
   space". Exactly, as a choice's binaries; or conservatively, as a linear
   stand-in that holds either way (spacing vias as if clustered), at a small
   cost in area. Which, per rule, the contract states: for arrays, the stand-in,
   a rule of the set's rather than a choice (decisions/routing.md, "Where the
   lowering's cuts make a cluster ...").
3. **A realization after the solve:** shapes that follow from the solved
   coordinates and can't break a constraint, as above. This is still one solve:
   nothing feeds back.

## Without a lockfile

The solve runs to completion within its limits, an optimum that its bound
proves, with its ties broken deterministically: the graph's order, as today
("The metric solve breaks its ties in the graph's order"), extended to the open
choices' variables. Complete tie-breaking makes the answer unique as
mathematics; that every machine gets it is the invariant to hold, not something
a solver's settings guarantee alone. The lowering keeps checking the solve's
result in exact integer arithmetic, as today, and running CP-SAT on one worker
at a pinned commit, with limits on its work rather than its time, removes the
causes of difference that are known (a time limit's stop, threads' timing); any
that remain are to be caught by the goldens. The limits are CP-SAT's
deterministic time and conflicts, a solve's and a metric's ("Budget the metric
solve's work in CP-SAT's deterministic time and its conflicts, ..."): a solve
that reaches them fails, saying to state some choices, or to keep a lockfile
where the block has one; Bazel's timeouts still stop a hang. A block whose solve
is too slow states some choices or keeps a lockfile. A build always solves at
these limits; a tool that a designer runs, as the search for a better track
order, may give others as the program's flags, never in its request, and every
result names the limits that it was solved at; the limits are one value, from
the program's flags down to each solve.

## The lockfile

A block variant may keep a lockfile of its open choices' values, on each PDK,
which builds read and an explicit search writes. It is built only if a block
needs it: steps 1 to 6 come first and are measured, and step 7, the lockfile,
only if stating choices in the layout file isn't enough for some block.

- **Opt-in, per block variant.** A variant's lockfile isn't inherited by another
  variant or by the block. Most blocks need none. A variant opts in by an
  attribute of its target in the BUILD file that names the lockfile: Bazel must
  know an action's inputs before it runs it, and only the action reads the
  layout file.
- **Discrete choices only.** It holds the values of the discrete choices that
  the layout leaves open at full auto: the vias' rooms for their cuts and their
  axis, orders and pads' sides. Never a dimension: no coordinate, width or gap,
  which the solve derives from them; nor where a shape stands beside matched
  gates under the same metal, a coordinate's; nor arrays, a rule of the set's
  (decisions/routing.md, "The lowering's input, the IR and the statements,
  ..."). So a lockfile survives changes that only move dimensions, a parameter
  or a PDK's rule, while it stays feasible. With every open discrete choice
  given, the solve's integer variables are the grid's coordinates and the
  binaries that place a coordinate among the regions that a statement allows, as
  the same metal's places beside or between gates. Where its constraints are
  differences between coordinates with whole bounds, the LP relaxation has
  integral optimal vertices, so it solves as an LP would. Some are not: a
  reflection's sums (`Constraints.reflected`, `reflected_about`) and equal
  coverage's can leave the relaxation fractional (`x = y` with `x + y = 1` has
  only a fractional solution), and then integer optimization remains. How fast a
  locked block lowers is to be measured.
- **Precedence.** A value that the layout file states wins over the lockfile's;
  the lockfile's wins over the default. An entry is in effect only for a choice
  that the layout leaves at full auto; an entry for a choice that the layout now
  states, or sets to heuristic auto, is ineligible, and a lockfile that holds
  one doesn't work.
- **The search.** A command searches the open choices at full auto and writes
  the lockfile; only it may have a timeout. A search that a time limit stops
  isn't reproducible across machines, which is why builds read its result rather
  than run it.
- **Still works.** A lockfile works where it is feasible, no entry names what
  the IR no longer has, every entry is eligible (its choice at full auto in the
  layout), and it has an entry for every discrete choice that the layout leaves
  at full auto. A heuristic choice is its rule's and a value is the layout's, so
  neither has an entry.
- **Update.** An update drops the entries that name nothing and those no longer
  eligible, keeps the rest where they are feasible together, and searches the
  newly open choices with the kept ones fixed. Where the kept ones conflict, it
  releases a least conflicting set of them, chosen deterministically, and
  searches those again. A design so keeps its choices across edits that don't
  concern them.
- **Stale.** A build fails on a lockfile that doesn't work, saying to update it;
  it never solves the rest at auto unasked.
- **The invariant.** A variant drawn with its lockfile draws the same cell as
  with the entries in effect stated in its layout file as values. Without a
  lockfile, drawing with whole choices pinned at the values that full auto
  chose, any of them or all, draws the same cell: a group's room, stated for
  every via of the group that no other statement names (`two_cuts` along the
  axis chosen, or `single_cuts` at all of them where it chose one cut's room),
  an order or a gap. `single_cuts` naming part of a group, the heuristic mode
  and the waiver of a keep-off change the problem, and pin nothing
  (decisions/routing.md, "The lowering's input, the IR and the statements,
  ..."). This is the derived-gaps test's property, pinned equals derived, for
  every open choice.

## The files

Step 8 gathered the Python lowering into one directory, a `lowering/` package in
`ledare/layout/routing/`, before its port to Rust:

- lowering.py, split by responsibility into modules: the passes and the one
  solve's assembly; the open choices (the vias' rooms, the pads' sides, the
  orders' candidates); the techniques, each a generator of constraints and a
  check (the keep-off, the same metal, the shields, the spacings, the widths);
  the realization from the solved geometry (the fills, the cuts, what it draws);
  the proofs (the separation proof, the graph's checks, the single connections'
  final check); the frames' places and the arrays' rule in the solve; the
  lockfile, if step 7 comes; and the result's types;
- the metric solve and its native boundary: metric.py, and the native solver,
  cpsat.cc and cpsat.h, its binding (cpsat_binding.cc) and its stub
  (`_cpsat.pyi`);
- the constraints, constraints.py;
- the order completion, from pictures/expansion.py (`order_options` and
  `_completing`, which only it uses), with the open choices, its expansion typed
  by a Protocol of the two members that it reads, so that the lowering imports
  nothing of the pictures;
- the rest that is the lowering's alone: where cuts fit (cut_room.py, from
  `ledare/layout/`), and the lowering's fixtures and corpora (cluster_cases.py,
  notch_case.py, the metric's cases and corpus).

The package's Python modules were passes.py and assembly.py, with reading.py,
what a lowering reads of its graph, and graph_footprints.py, the graph's
footprints and relations in its solve; the open choices, via_choices.py,
via_rows.py, sides.py and open_orders.py; the techniques, spacings.py,
widths.py, keep_off.py and array_rule.py; row_places.py and least_gaps.py, the
rows' and frames' places and the room that a failure reports; realization.py and
cuts.py; proofs.py; graph_rows.py, what the IR states as rows of the solve;
graph_order.py, placing.py and results.py.

What stayed outside the package:

- the IR (graph.py, orders.py, transforms.py, in a library of its own,
  `//ledare/layout/routing:ir`), as the lowering's input, and the pictures and
  authored routing that expand into it;
- the connections that cuts make and the pieces that a layer's shapes make
  (`ledare/layout/cut_connections.py`, from cut_room.py): the redundant cuts'
  and the matched cuts' checks read them, as the lowering does, and a check
  mustn't depend on what it checks;
- renaming.py, in `ledare/layout/routing/`: it renames a picture's columns and
  draws it (`relabelled`, `drawn`), so it imports the pictures, and the lowering
  mustn't depend on the pictures, which expand into its input; its users are the
  pictures' and the blocks' tests.

The targets: no module over about 1,500 lines, and no function over about 100.
`assembly.lower` (`_lower` before the package) and every other function over 100
lines was broken up. A split by lines alone would keep the coupling of the loops
that steps 3 and 5 removed, so it comes after step 5, and before steps 6 and 7
(step 8). Step 11 added graph.proto to the IR's library, and lowering.proto, the
program's binary and the requests' corpus to the package. The port to Rust
([lowering_in_rust.md](lowering_in_rust.md)) made each of the package's modules
above a crate of its name, the native solver's binding and stub and the curated
corpus went with the Python, and the package's Python is the face of the
contract: the requests' and the results' records (request.py, rows.py,
results.py, failures.py, metric.py's errors and their formatters) and their
messages (messages.py, rows_messages.py).

## Steps

Each step keeps every golden file byte for byte, or says in its MR which layouts
it moves and why; a step that moves a loop into the solve may draw better than
the loop did, and its goldens move with it.

01. **Record the concepts, and profile.** What the IR means, the line, one solve
    and purity, as decisions in decisions/routing.md, editing the entries that
    they change; and the [profile](#profile) of the slowest layouts, before any
    step moves a loop, which orders the steps after purity by their payoff.

02. **Purity.** `lower` returns its result, and the caller applies it. No layout
    moves.

03. **Cuts, gaps and orders in one solve.** `_lower_doubled`'s passes, `lower`'s
    widening for the gaps between rows and `draw`'s attempts move into the solve
    together, under the contract's objective, with the statements that
    lowering.md marks to come and the pinned-equals-derived tests. They are one
    step as each needs the others: the cuts chosen on rows placed outside the
    solve kept single cuts that only wider rows hold, and a hold of the rows
    while `draw` added and turned its orders around the solve regressed four
    blocks and took most of the step's CPU. The payoff: the second cuts' search
    takes 229 of the folded cascode's 301 s, as it runs again in every lowering
    that `draw` repeats, and placing the rows again 4.5 of the low-offset OTA's
    9.8 s. Status: done. Each lowering is three passes, each one solve: the
    single-cut pass, which finds the vias whose connections may be by one cut
    and proves nothing of what it would draw; the decide pass, which chooses
    their rooms, the gaps that may widen and the orders that a picture leaves
    open, under the objective; and the draw pass, on the rows placed again
    there, whose proof, or the decide pass's where it draws, nothing being open,
    is the lowering's
    ([decisions/routing.md](../../internal/decisions/routing.md), "A clearance
    proof is sought only where ..."). `draw` lowers once, and `_lower_doubled`,
    its recovery, step 3's hold and the widening retry but for frames are gone.
    All 59 layouts draw in 558.5 s of CPU, against main's 632 s, step 1's ten in
    389.5 s against 396 s, the folded cascode in 55 s against 300 s; the decide
    pass's binary ties are broken in runs, which took the current DAC's on
    gf180mcuD from 291.5 to 44.2 units. Its statements are `two_cuts`,
    `cut_choices`, `order` and `allow_unrelated_conductors`, the keep-off's
    waiver. The objective counts the connections by one cut from the IR and the
    vias' rooms, the realization's cuts for nothing, then the pads' line ends
    where the PDK asks for end pads, and the decide pass takes each choice's
    every room, so that the rooms that the solve chose, stated alone, draw the
    same cell by the same orders, which the derived-gaps tests hold every
    fixture and block to: the folded cascode, its 244 rooms stated so, draws in
    47 s of CPU, 81 s open. The current DAC's decide pass on gf180mcuD then
    takes 53.2 units, and the budget is 110 units. The frames' gaps and the
    arrays' rule stayed outside the solve until step 5; and the realization
    draws no cut beyond a room of two
    ([decisions/routing.md](../../internal/decisions/routing.md) says why).

04. **Merged into step 3.**

05. **The frames' gaps and the arrays.** The gaps between frames side by side
    and between a frame's rows stay outside the solve after step 3, where
    `lower` places the frames again at the room that a failure gives, the orders
    that the failed solve stated among its constraints: placing them again can
    stand them further apart than a solved gap, as which shapes face each other
    across the gap depends on the frames' heights. The plan is the pads' way in
    step 3: each pair of shapes in any two frames that can face each other is a
    choice of two sides, apart across or apart up and down, so that the solve
    keeps them apart at whatever heights it gives the frames; only the Miller
    OTA places frames side by side. The arrays' rule moves in too, cuts of
    different vias kept the array's space where the decks would read them as
    one, in place of `_lower_clustered`'s re-solves: it has no mode, as it is no
    choice, and no re-solve for arrays occurred in the 59 layouts profiled, so
    no repeated cost was measured to remove. Status: done
    ([decisions/routing.md](../../internal/decisions/routing.md), "Frames side
    by side are placed in the one solve, ...", "Where the lowering's cuts make a
    cluster ..."). Each two shapes of two frames that the rules keep apart are a
    choice of sides of the solve's, paired only within reach of each other
    across; a pinned gap between frames is the larger of the stated gap and the
    required gap that the rules give at the solve's heights, a free one at least
    its stated least and at least the required gap; an implant's halfway edge is
    read at the farther row's reach; a row's own objects are related left to
    right across frames; and the orders' candidates, the arrays' vias and a
    matched gate's crossing are found in one discovery problem that no gap
    statement changes, which the single-cut pass reads too, a drawn cluster that
    the rule didn't hold refused. `lower`'s placing the frames again and
    `_lower_clustered`'s re-solves are gone. The 59 layouts draw in 642.5 s of
    CPU, against main's 687.4 s, the matched groups' keep-off ruling out more of
    its sides before the solve; the Miller OTA on gf180mcuD keeps no line end
    and stands 1.56 µm taller, 2443 rather than 2334 µm², and on sky130A draws
    the same cell without the two gaps that it stated for its second cuts; the
    frames fixtures keep no connection by one cut. The arrays' rule holds 3
    pairs of vias, on the buck stage on gf180mcuD, and moves no cell. Its
    follow-up, done, measures the taps' reaches with every gap at its least,
    each step of the latch-up limit that a wider space to an n-well reaches a
    choice of the solve's, so that no gap statement changes what the discovery
    reads (decisions/rows.md, "As a lowering spreads the rows, ..."): 18 rows of
    four of the 59 layouts have a step, each to DF.14's 20 µm on gf180mcuD, and
    no cell moves; the preamp states no gap there, its cell the same, and the
    folded cascode keeps the rooms that its open solve chose before, which now
    takes 21 of them the other way in a cell 1.775 µm taller. The 59 layouts
    draw in 647.2 s of CPU, against main's 645.9.

06. **Reporting.** The lowering reports the value of each open choice in its
    result, keyed by the graph's names of what it is about, and states none of
    them back into a layout file: the lowering reports, its clients state. A
    client pins a choice by stating it, by the statement that lowering.md's
    table gives for its kind ("The lowering's choices and their statements"): a
    block's author, a diagram's from the report of Stick's step 6
    (proposals/done/stick_blocks.md, which defers a writer of pins), or a
    lockfile's search, should step 7 come (decisions/routing.md, "The lowering
    is a pure function from data to data, ..."). The values' keys: a via's room
    by its group's name (`CutChoice.name`), with its vias, their nets and their
    cuts, the way taken and whether a statement or the mode narrowed it; an
    order by its two items, its relation and its layers, open or forced, stated
    or not; a pad's side by its via, its pad's layer and the shape that it comes
    near; a gap by its two rows' or frames' names. In these MRs, in order: the
    objective's levels at what a request drew and the CP-SAT work of its passes
    (L); a work limit's failure that names what spent the budget (Fb) and the
    open choices that the solve held (Fc); a pair whose every relation the
    differences rule out, reported with the path that rules it out (Fa); each
    open choice's value, by those keys, in place of `cuts_chosen` and
    `orders_chosen` (V1a, V1b); and the pads' sides (V2). Status: done, each of
    L, Fb, Fc, Fa, V1a, V1b and V2. A drawing reports its objective's levels
    (`Drawn.objective`), each as decisions/routing.md defines it ("The
    lowering's objective is lexicographic: ..."), evaluated at what it drew,
    from the one definition of the rooms' levels that the solve's terms are of
    (`via_rows::option_levels`), the rows' span as a height and a width of their
    envelopes; and a drawing and a decision the CP-SAT work of their passes
    (`Work`), each pass's by the native solver's call, in all the passes' added
    in their order, a drawing request's first request's, which its decision
    carries, before its own, which the recorder that sees every native call adds
    up (traces.rs's `Recorder`). Each discovery pass names the pass that found
    it (`Found.pass`), so that Stick's draw report gives each its work. A
    drawing with its rooms stated as the solve took them reports the same
    levels, but the connections by one cut that a statement of single cuts
    names; where the rows don't move, the levels are the decide pass's optima
    but for the constants that the solve leaves out (passes_tests' `reports`), a
    draw pass of differences alone's among them, which is solved exactly
    (decisions/routing.md, "The lowering's objective is lexicographic: ...").
    And a failure at a limit on the metric's work names what spent it, the pass
    whose metric met it, the limit at its value and each kind of the metric's
    calls of CP-SAT with their calls and units (lowering.proto's `WorkLimit`;
    decisions/routing.md, "Budget the metric solve's work in CP-SAT's
    deterministic time and its conflicts, ..."), and, where the pass's solve or
    its proof met it, what the pass left its solve to choose, by the graph's
    names, its pairs grouped by the IR's kinds of their items (lowering.proto's
    `OpenChoices`; "A lowering's failure holds as records ..."). And the
    lowering reports each pair whose every relation the differences rule out
    before the solve, each relation with the rows that rule it out, in each
    completing pass's discovery and, where the proof then lacks the pair, in its
    Unproven, which says what those rows rule out in place of asking for an
    order (decisions/routing.md, "Every layout completes its orders in the
    lowering's solve, ..."). And a drawing reports the value of each room, order
    and gap that it took (`Drawn.choices`, `Choices`), which the layout keeps,
    one a lowering (`Layout.lowered_choices`), and which every reader reads, as
    no other field holds them (lowering.proto's `Drawn` reserves the fields that
    held each via's way and the orders taken, `cuts_chosen` and
    `orders_chosen`): each choice of the vias' rooms by its name, with the vias
    that it drew, their nets and their cuts, the way taken, the mode, by how
    many ways its options take (every way, the heuristic mode's two, one), its
    group without statements, and whether the first request's statements give
    it, naming its vias, as a drawing request's decision may offer a choice one
    way with none; each order that the solve stated or chose, as `order` states
    it, open where its pair was among the completion's candidates of two or more
    relations, stated where a statement of an order gives it, its side and its
    layers alike; and each gap between rows, by its two rows and their frame,
    and between frames, by its two frames, where the drawing stands them, with
    the first request's statement of the same gap, open where it is at least a
    value. Stated back, by the statements that lowering.md gives for each kind,
    the report draws the same shapes and reports each choice stated
    (requests_test's `StatedBackTest`, passes_tests'
    `a_first_requests_choices_stated_back_...`); a room of one cut, which
    `single_cuts` pins, is then a choice for each of its vias, whose connections
    are the block's, so the cell's records and the objective's count of
    connections by one cut change (lowering.md, "The lowering's choices and
    their statements"). A library function gives a report's statements by
    lowering.md's table (`routing.pins.pinning`): each room that no statement
    gave, a statement of its own, each open order that none gave, each side, and
    each gap pinned at its nm, by its frame; a client states them, the lowering
    none. The derived-gaps tests state a layout's report so, every lowering's
    rooms and open orders and the last's gaps, on the picture fixtures and the
    blocks' layouts, each whole choice alone on some fixtures
    (`choices_alone_test`), and draw the same cells; requests_test's
    `StatedBackTest` states a first request's so, apart from the pictures. And a
    drawing reports each side that its draw pass's solve chose of an item's
    shape for a via's pads on a layer, among two sides or more, by the via, the
    layer, the item and, of an item's several shapes drawn before the routing,
    the shape's place among them, row by row and then by their rectangles' left,
    bottom and right edges, which no offsets of the rows change, each once,
    which a statement of its own pins,
    `side(via, other, relation, layer=..., shape=...)`, holding the via's pads
    on the layer apart from the shape, or a routed item's every shape, by the
    space that the choice keeps, in place of the choice (decisions/routing.md,
    "A pad's side is stated by `side`, ..."): an `order` of the two holds all of
    the two objects' shapes on its layers, and so stated, the sides failed 16 of
    the fixtures' cases and 7 block layouts and moved a cell, where `side` draws
    the same on all.

07. **The lockfile, only if a block needs it,** deferred by the user on
    2026-11-22, as no block does: its format (textproto), the search, the
    update, the check that it still works. Steps 1 to 6 are built and measured
    first; this step comes only if stating choices in the layout file isn't
    enough for some block. Status: superseded, not to be built. When a
    downstream sampler's diagram sat on a build's work limits, the owner
    rejected the lockfile on 2026-12-05 as too heavyweight for a niche problem,
    and chose a tool that writes the pins into the diagram itself: a block's
    `<block>_stick_pin` states the rooms of vias' cuts and the gaps that a free
    solve chose under a switch, and confirms that they draw the same cell
    (decisions/routing.md, "A block's `<block>_stick_pin` states back into its
    diagram ..."). Large single solves aren't an intended use; subcells and
    hand-stated constraints are the other remedies.

08. **The files**, as "The files" says: all of the lowering's code in the
    `lowering/` package, lowering.py split by responsibility, and
    `assembly.lower` and every other function over 100 lines broken up, to no
    module over about 1,500 lines and no function over about 100. It comes after
    step 5 and before steps 6 and 7: steps 3 and 5 removed the loops whose
    coupling a split by lines alone would have kept, and step 6 adds a report
    rather than removing a loop, so its reporting of each open choice is written
    into the package's modules of the open choices rather than into one long
    function. In two MRs: the package, the code moved as it was, its names that
    cross modules public there; then the long functions broken up. Status: done.
    The package was 19 modules from lowering.py, the largest assembly.py at
    1,316 lines, 1,114 of them `assembly.lower`'s. The second MR broke up 15 of
    the 17 functions over 100 lines, `assembly.lower` into a function of each of
    its phases, and split assembly.py three ways, as it came to 2,268 lines: 21
    modules from lowering.py, the largest keep_off.py at 1,422 lines,
    `assembly.lower` at 87. The other two are left at about 100: `metric.solve`,
    103 lines, one call of the native solver and the reading of its outcome, and
    `cut_room.places`, 101, 45 of them its docstring.

09. **The request as a value.** Its contract first: decisions/routing.md, "The
    lowering is a pure function from data to data, ...", says what the request
    holds and that the rows are placed between two requests. The lowering reads
    the request of "A program on a general IR", as frozen dataclasses that
    `Layout` and `draw` build. It reads no `Snapshot`, `Layout` or `Tech` of its
    caller, but for the picture's relations, which step 10 replaces:

    - It builds its `Tech` from the descriptor.
    - The statements' checks that it asked of the snapshot
      (`Snapshot.same_metal_problem` and the like) read the request.
    - Its result holds no snapshot and no rows (`Routed.snapshot`,
      `DrawnGraph.native`), and its error no callable or mutable state
      (`ConstraintError`'s room, `made` and `_locate`).
    - A lowering whose solve decides gaps returns its decision. The caller
      places the rows and asks for the drawing: the two requests, and the
      caller's transaction.
    - The pure functions that it calls of the rows and the techniques come into
      the package or a library that both read: the facing of two frames' rows
      (`native.facing`, which the frames' discovery calls at a bound of its
      own), and the gates of matched devices (`techniques.gates`,
      `fingers.channels`), which the keep-off reads.
    - Its library imports none of layout.py, techniques.py and the rows'
      placement.

    No layout moves, and that is shown, not only argued: the goldens byte for
    byte; every solve's model, hashed on main and after as in step 8, the same;
    and the derived-gaps tests, pinned equal to derived, through the two
    requests.

    Status: done. The lowering's library reads its requests, frozen dataclasses
    of plain values (request.py, its rows rows.py), builds its `Tech` from the
    descriptor, and returns plain values (`Drawn`, `Decision`) or raises errors
    that hold plain values; it imports none of layout.py, techniques.py and the
    rows' placement (`imports_test`), and the shields' check that it reads,
    `unshielded_columns`, is statements.py's. Its caller's side, which builds
    the requests from a snapshot, places the rows between the first and the
    drawing and builds `DrawnGraph` and `Routed`, is routing/lowered.py. No
    layout moved: the goldens stood, and from the room's request on each MR
    hashed every solve's model on main and after, over the 59 layouts and the
    tests, the same, in another order only where a test draws on threads.

10. **The general IR.** A fix of the separation proof comes first, in an MR of
    its own, as the IR's rule draws a layout that `finish` refuses without it.
    The probe found it on a size variant, the Miller OTA on gf180mcuD with its
    driver's fingers doubled: the solve stood y's wire, which runs on below the
    driver into RZ, 25 nm from the driver's own gate metal of net y, which the
    row draws, and `finish` refused the gap as narrower than m1's space. The
    proof skips a routed shape against native metal of its own net
    (`proofs.lacks`), and the only fill between them is an access's pad to its
    native bar (`realization._native_joins`), so nothing in the solve keeps the
    two touching or a space apart; today's options only hide it. The MR:

    - holds a routed shape and native metal of its net a space apart in the
      proof, unless it takes them as one conductor, and fills the notch where it
      does, as between two routed shapes of one net (decisions/routing.md, "The
      lowering fills the gap between two shapes of one net ...");
    - audits, for each check that `finish` and DRC apply to routed metal, what
      in the lowering guarantees it;
    - adds a standing test of soundness, which lowers the blocks and their size
      variants with the solve's preferences perturbed and requires that each
      draws and passes `finish`. Until a picture's completion is the IR's rule,
      the perturbation opens every relation; after it, it reverses or shuffles
      the final tie-break.

    It lands before a picture's completion becomes the IR's rule. The step's
    contract comes next, in decisions/routing.md: the completion's options by
    the IR's rule and the clients' statements, and the objective's term of a
    preferred relation; and that a picture states nothing of the completion.
    Then:

    - A picture's completion becomes the IR's rule: every relation that keeps a
      candidate pair apart, none preferred, the ties taking by line first, in
      the graph's order, and each choice held alike with its images under the
      graph's correspondences, relation by relation, each by its sense under the
      transform. The picture's rule goes, its frames' with it
      (`Expansion.relate`, `_framed_apart`). This moves layouts, as the probe's
      ten moved, so it is an MR of its own, the first after the fix, with the
      goldens that move and their checks: DRC, LVS, the matching test and the
      post-layout specs.
    - The order completion takes its options by the IR's rule, narrowed by the
      statements. The picture's relations leave `lower`'s arguments, and with
      them the pictures' `Expansion` that the order completion reads through a
      Protocol; every lowering completes, authored routing's too. The
      objective's term counts a choice that doesn't take its client's preferred
      relation, its ties taking that relation first. The Protocol's second
      member, the layers of the runs that join two vias (`joined`), which keeps
      a joining run's layer out of the orders between their pads, is derived
      from the graph: the two vias that end one segment, on its layer, and a
      landing, on its track's layer, with every via and every other landing of
      its track.
    - Gaps held equal become a statement by the rows' names, in place of
      `alike`.
    - The rows' objects become typed records.
    - Labels become fields, not prefixes: the `order.` label, the `width(` and
      `spacing(` reasons.
    - A conflict's rows, and an unanchored object's axis, become fields that the
      pictures read where they parse text today.
    - `Correspondence.free` is open to authored routing.
    - What pictures/derived_gaps.py records by patching three private functions
      (the vias' groups, the orders' candidates, the arrays' selection) becomes
      fields of the result.

    The step's later MRs move no layout, shown as in step 9, with the completed
    orders of each picture the same.

    Status: the proof's fix, the contract and the first bullet are done
    (decisions/routing.md, "Every layout completes its orders in the lowering's
    solve, ..."), with G13's end pads checked against the notch rule that
    `finish` reads, and the pads' sides breaking no tie in the decide pass ("The
    lowering's objective is lexicographic: ..."). The IR's rule moved eight of
    the 59 block layouts' cells, none larger, the folded cascode on gf180mcuD
    1.1 % smaller, and took the decide passes from 368 order choices to 686 and
    from 45.8 to 53.6 units of work. The order completion reads which vias are
    one conductor on a layer of the graph (`graph_rows.joined`), no longer of
    the picture's expansion, and it moves no layout. `Correspondence.free` is
    open to authored routing, on any axis that its transform reflects. The rows'
    objects are typed records (`Object`, of each its rectangle, layers, spaces
    of its own, row, role and net), which the caller builds from the placement's
    maps (`objects_of`) and passes as `lower`'s one `objects`, and the graph's
    order reads their row, role and net in place of their names: its keys are
    the parse's but for a box of the m1 of a net whose name holds a dot, which
    the parse keyed by the part after the last dot and the record keys by the
    whole net; no layout moved. Every lowering completes its orders, authored
    routing's too, and none against a shape that no object holds; of the 59
    block layouts, that moved the authored double tail on SKY130 alone, 0.19 µm
    taller. Labels are fields: an order's, a spacing's and a width's `label`,
    which a picture fills and the lowering's reasons quote, else `order <name>`,
    `spacing <name>` and `width <name>`. A conflict's rows carry the
    correspondence that they come from (`Row.source`), and the lowering's error
    of what nothing places its points, each split into a point and an axis
    (`Unanchored.points`), which `draw` reads in place of their text. The
    picture's relations left `lower`'s arguments: the lowering takes the IR's
    rule itself and decides which of its passes complete, as they did, and no
    layout moved. What a lowering's discovery problem found is a field of its
    result (`Discovery`, on `Drawn` and `DrawnGraph`): the groups of vias whose
    cuts its solve chose together, and each pass's orders' candidates and the
    arrays' selection, which pictures/derived_gaps.py reads in place of its
    three patches. Gaps held equal are a statement by the rows' names (`alike`),
    which `draw` states for the picture and the sign-off table lists, in place
    of the lowering's `alike` argument; no layout moved. The room holds the
    orders that the layout states as the draw pass holds them, where every
    room's single-cut pass had left them out once every lowering completed; only
    room messages moved.

11. **The messages and the program.**

    - graph.proto beside graph.py, in the IR's library, and lowering.proto in
      the package: the request, the drawing's request and the room's, and their
      results.
    - The conversions, each tested both ways.
    - A binary that reads a request and writes its result.
    - A small curated corpus of requests from Ledare's fixtures, checked in, one
      per path of the program, as metric_corpus.binpb is the solver's, and a
      test that the binary's results equal the library's on it, through both
      requests and the room, failures included; and a full recording of every
      block's requests and the lowering's tests', made on demand outside the
      source tree, for the port to Rust
      ([lowering_in_rust.md](lowering_in_rust.md)).

    Status: the order completion's rule is a field of the request
    (`Request.completion`), the IR's or the IR's reversed, which the caller's
    side fills and the soundness test reverses there, so that no module global
    of the lowering's is an input. A shape's crossing of a matched band is a
    record of plain values (`Crossing`, its `Band` the statement, the row's and
    the frame's variables and the gates' bottom and top), not a tuple of the
    solve's terms; and a conflict's row gives each term's axis and edge
    (`Row.axes`, `Row.edges`), which the room reads in place of the variables'
    names, so that a row named x or y is no coordinate. The graph is a message
    (graph.proto, with a Rust crate), which graph_messages.py converts both
    ways, tested on every picture fixture's graph and every block's. The
    statements are messages (statements.proto, with a Rust crate), which
    statements_messages.py converts both ways, tested on every kind, every
    picture fixture's statements and every block's. What a failure's passes
    composed as words is records, which `failures.py` renders: a constraint
    error's kind, reason, lead and notes; what the proof lacks between two
    shapes (`Corner`, `Unfilled`, `Unseparated`); and why a room couldn't be
    determined or found. The first request, the drawing request and the decision
    are messages (lowering.proto, with a Rust crate), which messages.py converts
    both ways, tested on a drawing request written by hand, every picture
    fixture's first request and every block's, and the decisions and drawing
    requests that requests_test's solves give. This step kept the decision's
    offsets keyed by the lowering's variables (`$row.<row>`, `$frame.<frame>`),
    as the code held them; step 12 below keys them by row and by frame. The
    room's request, a conflict with its rows, a room and what a drawing drew are
    messages too, the rows' axes and edges among them, which their terms give
    and the way back checks. So is a failure that a request raised (`Failure`):
    those that the lowering holds as records by their fields, and the others by
    their text and kind, a refusal of the request, geometry left undetermined, a
    fault of the solver's or the lowering's (`Fault`), or a cell's or the PDK
    descriptor's error of the request's values; raised again, each is of the
    class that the lowering raised, with the same text. Any other exception is a
    bug's, which no failure holds. The program is `lower` (lower.py before the
    port to Rust, lowering.md's "Lowering a request"), which reads any of the
    four requests (`LoweringRequest`) and writes the entry's result or failure
    (`Result`), its exit statuses numbered as the solver kernel's: 0 for a
    result, a failure among them; 1 for a malformed request, one that the
    messages can't carry among them; 2 for a wrong command line; 3 for a bug, an
    exception that is none of the lowering's failures, with no result; and 4 for
    its own I/O. Before the port, lower_test held it to the library on the
    lowering's own requests, and ran it once as a program. The corpus was
    lowering_corpus.proto's entries, each the requests that one case's lowerings
    made, in their order, as the program reads them. The curated corpus
    (`routing/lowering/corpus/`, 14 entries of 23 requests, 392 KB), of Ledare's
    own tests and fixtures, one for each path of the program that a small
    request reaches without a patch, was checked in, each request's PDK
    descriptor named alone, which a build step filled in from the tree's
    (`:corpus_whole`); lowering_corpus_test lowered each request through the
    program and through the library for the same results, of the kinds that its
    case is there for. The full recording of every layout's requests and the
    lowering's and the pictures' tests', whole, is made on demand by
    `//framework_tests:lowering_requests_record`, outside the source tree, and
    its former `--compare` lowered each request both ways: of 2,262 requests,
    all gave the same results. Step 11 is done. The curated corpus and its test,
    and the recorder's `--curated` and `--compare`, went with the port's
    comparisons ([lowering_in_rust.md](lowering_in_rust.md), step 10c).

12. **The changes that the port to Rust deferred,** each written once, in Rust
    ([lowering_in_rust.md](lowering_in_rust.md), "Deferred until after the
    swap"):

    - **A stated order that the decide pass's differences rule out.** Where
      every relation of a stated order's pair is ruled out by the decide pass's
      differences, the decide pass drops the order, and the lowering fails only
      in the drawing request. Stating it late in the decide pass (`choose=True`)
      would make the first request fail and name the order. It moves only
      lowerings that fail either way, their messages, rooms and failing models,
      and no successful layout's model or cell; room_test's case of two tap rows
      on sky130A shows it.
    - **A decision's offsets by row and by frame.** `Decision.offsets`, and
      lowering.proto's `Offset`, key each row's offset and each frame's across
      by the lowering's variable (`$row.<row>`, `$frame.<frame>`), which the
      drawing request reads back by building the key. Two fields, the rows'
      offsets by row and the frames' by frame, would name the client's objects,
      not the lowering's variables. It changes the decision's code and message,
      and no model or cell.

    Status: done, both. The decide pass holds a stated order whose pair its
    differences leave no relation of on its own, on its own layers, after the
    open orders, as it holds one whose pair they resolve to another side, and as
    the draw pass holds it: the solve holds it where it can hold, as on fewer
    layers than the pair's relations it may, and the first request fails on it,
    naming it among the constraints that can't all hold, only where it can't;
    the single-cut pass, which decides nothing, still holds it by nothing
    (decisions/routing.md, "The lowering's input, the IR and the statements,
    ..."). So where it can't hold, the lowering fails a request sooner:
    room_test's case of two tap rows on sky130A, whose first request fails where
    it decided and its drawing request failed, the error's words the same, as
    they lead with the room's conflict, which no gaps hold, and its room the
    same; on gf180mcuD its first request failed already. Where it can, the
    decision's orders report it, as they report every statement held on its own,
    and so the orders that the drawing reports (`Choices.orders`): a lowering
    that drew still draws, as its drawing is a point of the decide pass's
    problem with the statement held, its cell moving only where the statement
    moves the solve's optimum. None of the 59 block layouts moved, its orders
    among them; passes_tests' two vias on gf180mcuD, p below q on m2 and p left
    of q on m3, draw at the same points as before, the two statements now among
    their orders. A decision gives its offsets in two fields of lowering.proto,
    `row_offsets` by the row's name and `frame_offsets` by the frame's
    (`RowOffset`, `FrameOffset`; field 2 reserved, `Offset` gone), which
    `Decision.row_offsets` and `Decision.frame_offsets` hold in both languages,
    so that a row and a frame of one name, as `frames_rows`', each keep their
    own. The decoding refuses a name that comes twice in either, and the drawing
    request's decoding an offset of a row or a frame that its rows don't hold,
    which the drawing would pass over (decisions/routing.md, "The lowering's
    requests and its results, ... are messages ..."), which moves no model or
    cell. The 59 block layouts' 295 outputs are the same bytes.

Steps 9 to 11 come after step 8, and step 12 after the swap. Step 6, which
reports each open choice's value as a field of their result, by the graph's
names, comes after the lowering's swap to Rust, written there once
([lowering_in_rust.md](lowering_in_rust.md), Decided, 12).

## Open questions

- **A choice's identity across edits.** A lockfile survives an edit only if its
  entries' keys do. Pictures name points by their named columns and lines
  (`via.N.high`), which inserting columns keeps (pictures/naming.py and its
  edit-invariance tests); a name by offset from one, such as `via.N+3.high`,
  changes when a column is inserted between, and choices that relate two
  objects, or that the expansion makes, need keys too. Keys of net, terminal and
  label names and the relation ("clkb's gate access left of outp's via") would
  hold; a choice without such a key is searched again on update. A stick diagram
  binds a name to every row, rail, track and column, and names a via of a column
  by its column and its track, which an edit elsewhere doesn't move. The general
  IR keeps the clients' names as its own ("A program on a general IR").
- **Which orders are open, in a client's terms.** The order completion's
  candidates are the pairs that the separation proof can't relate in the
  discovery problem. So which orders a block leaves open isn't read from its
  picture or its stick diagram. A client reads them from a lowering's report, by
  the graph's names (step 6: `OrderTaken.open`, `Layout.lowered_choices`), and
  pins them by `order` (`routing.pins.pinning`). Open still: naming them in a
  client's own terms where its syntax can't name the graph's objects, as a stick
  diagram's `left_of` and `above`, which name its columns, tracks, wires and
  vias, can't name the rows' bounds, rails and supports.
- **Sweeps.** A sweep's variants have no targets; a base variant's lockfile
  could give each variant a start, its entries kept where they still work there,
  rather than pins. The IR's rule moves a block's choices more with its sizes:
  in the probe, 18 of the 115 size variants that drew, of the 11 blocks that
  have them, completed a relation otherwise than their block's layout, 117 of
  the 10,491 pairs that both completed, among them the double tail's 10 of 21
  and the StrongARM's 5 of 19; under today's rule, none did. Where small edits
  should make small changes, a lockfile pins what an edit would move.
- **Each kind's modes beyond its default.** The contract fixes the defaults
  (lowering.md, "The lowering's choices and their statements"); a mode beyond
  them, as `cut_choices("heuristic")`, comes with the block that needs it.
- **The size of the exact solve.** Where exact disjunctions make the integer
  part too large for a full solve, their kind's default stays heuristic. In a
  lockfile's search, the optimality gap that CP-SAT reports bounds how much more
  a longer search of the same model could gain; it says nothing of what
  replacing a heuristic choice with full auto would gain, which only solving the
  other model shows.

## Not chosen

- **Handing the lowering's choices to blocks' authors by default.** It would
  need a sweep tool to choose well across variants, and makes every block pay
  for what few need. Stating a choice stays possible.
- **A lockfile for every block.** Friction for no gain on most blocks.
- **Dimensions in a lockfile.** They are the solve's to derive, and would tie a
  lockfile to every parameter.
- **A time limit on builds' solves.** It would make builds depend on the
  machine's speed and load; a limit on CP-SAT's deterministic time and conflicts
  is the same on every machine.
- **No limit on builds' solves.** A solve that a block's open choices made too
  large would run until Bazel's timeout stopped it, saying nothing of which
  choices to state.
- **Splitting lowering.py first.** See [The files](#the-files).
- **The rows' placement inside the program,** with the rows' declarations in its
  request. It would take one request rather than two, but it would bring about
  9,700 lines of the rows' placement into the program, and an input shaped by
  the rows' declarations.
- **The rows moved as data between the passes,** each shape with its row or by
  the edges anchored to it. It isn't exact: a ring's columns gain contacts as
  the rows part, and the latch-up check and the placement's refusals wouldn't
  run.
- **The messages as the code's types.** See
  [A program on a general IR](#a-program-on-a-general-ir).
- **A sketch in the IR:** each object's place in the client's grid, an interval
  of x ranks and one of y ranks, from which the completion took its options by
  today's rule for pictures. It would make that rule the IR's, and hold every
  client that gave places to it, a document whose written order a cost may
  override among them. A client's rule is its statements.
- **Today's rule as a picture's statements:** each pair that the picture
  relates, with the relations that it draws and the one that it prefers. They
  hold every pair that it relates, as the completion's candidates are found only
  in the discovery problem: a number that grows as the square of its objects.
  Nor has the rule a compact form without the picture's shape: it relates
  nothing by line across frames side by side, as lines say nothing of heights
  there, though an object outside the frames relates by line to objects in both,
  so its relations by line aren't one order of lines, as ranks of each object on
  each axis would give. Of the rules whose size variants ran, only it completed
  every size variant's relations as its block's layout's ("Sweeps", Open
  questions).
- **An arrangement that a picture prefers:** an interval of ranks of each object
  on each axis, linear in its objects, from which the objective's term of the
  choices prefers the relations that it draws, binding nothing. The probe ran
  the nearest that it could: every relation of every candidate pair, those that
  the picture draws preferred. It took about the work of the IR's rule alone,
  moved eight layouts where that moved ten, and completed a relation otherwise
  than the block's layout in 5 size variants, all the StrongARM's, where the
  IR's rule did in 18: fewer, not none. So it isn't chosen for now; a picture
  could state one later, where it is shown to draw meaningfully better.
- **Sets of contacts in the IR,** such as a stick diagram's
  `contacts(row, net)`, which holds at any finger count. The clients expand them
  on the placed rows, as a picture expands a collector, and the IR keeps one
  node for each terminal, which the lowering reads.
