<!--
SPDX-FileCopyrightText: Lumiary AB
SPDX-License-Identifier: Apache-2.0
-->

# Ledare design decisions: routing

The routing IR and its clients: routing on placed terminals, its principles;
native row placement (`place_rows`, of rows or of frames of rows side by side);
the lowering; the statements that the routing IR carries; and its clients, stick
diagrams, a stored text of a block's rows, its children's rows of cells among
them, and routing, which its front end reads and checks and the framework's
build actions draw, a block's default layout wherever a diagram can state it,
and procedural layouts, Starlark scripts that build the same IR by a program,
which a Rust host evaluates and the same drawing step draws. See
[lowering.md](../../lowering.md), [layout.md, Rows](../../layout.md#rows),
[stick_format.md](../../stick_format.md) and
[procedural_layouts.md](../../procedural_layouts.md) for their use, and
[proposals/done/routing.md](../../proposals/done/routing.md),
[proposals/done/routing_pictures.md](../../proposals/done/routing_pictures.md),
[proposals/done/stick_blocks.md](../../proposals/done/stick_blocks.md) and
[proposals/done/procedural_layouts.md](../../proposals/done/procedural_layouts.md)
for which blocks use them and what remains.

For a change to the routing IR, its implementation or its clients, also scan
[Routing on placed terminals](#routing-on-placed-terminals) for decisions about
the contract.
[Before changing Ledare](../../../AGENTS.md#before-changing-ledare) explains how
to select entries and follow references.

## Routing on placed terminals

**Routing is authored on placed terminals, and automatic routing is to be
rebuilt on top of it.** The rows engine routed automatically, tuned by editing
its plan, but its routing was often inefficient, and neither fixes nor more ways
to tune the early router made it good; it was deleted once no block drew with it
(commit 6e86266a7). The routing IR instead records a chosen construction: a
procedural layout's script and a stick diagram's expansion name its terminals,
segments, vias and correspondences, not coordinates, and state their topology,
layers and local spatial orders explicitly ("A layout in code is a procedural
layout, ..."). Block code writes no Python of it: a script's host checks each
value at its word, and a stick diagram is text, which Stick's expansion compiles
into the IR (proposals/done/procedural_layouts.md, step 8). Lowering sizes and
places that construction on already placed geometry (`place_rows` for
transistors) by the PDK's rules, and checks its modelled clearances: it never
chooses a detour, a layer or a topology. Placement reserves no routing space
beyond its explicit gaps, and lowering widens only the gaps that the layout
states, between rows or between frames, as `auto` (normally) or `at_least(n)`,
to the room that its constraints need, every row's order and its x within its
frame kept, a frame moving across as a whole, which a pinned gap between frames,
set again by the rules at the rows' new heights, may let move nearer ("A gap
between native rows is pinned, or at least a value, ..."); a construction fails
where no gaps fit it, or only gaps that the layout pins, saying what room it
needs, for its author to change the routing or the gaps. Reflecting a
construction is a geometric constraint, not a claim that its parasitics match.
Intents may help select what to route (a script's `matched_nets`), optionally,
without making physical choices. Higher-level helpers, including ones that take
hints from intents, and a quick automatic default are to be built on this IR;
stick diagrams, which expand into it, are the first (blocks.md, "A block's
default layout is a stick diagram wherever a diagram can state it, ..."). Blocks
adopted it one at a time, each qualified against its unchanged spec, and kept
their rows-engine layouts until then. *Rejected:* further tuning of the
automatic router; topology search inside lowering; a joint placement and routing
solver before a concrete need; adopting blocks without their own qualification.

**G13 finishes metal after the routing on placed terminals and direct drawing
have joined the same cell.** It measures the complete local geometry, including
a direct via's landing on a child's rail, so that one default applies to all
three ways of drawing and the room measure sees the final obstacles. Each shape
that Ledare draws is marked as generated (`Shape.source`); the pass pads every
generated cut of the cell, the routing's vias and the rows' and the passives'
contacts and taps alike, and a child's cut that the cell's own metal lands on,
where the descriptor names the cut's conductor for an end pad
(layout_library.md, "A finished cell draws G13's wider metal lines and cut end
pads by default ..."), where a statement of the cell's explains only the landing
that the cell's own metal draws, on its conductor and along its line, at any
cut, the cell's own via on a child's rail as a child's cut: a line that a child
draws, which the cell may still pad where the child had no room, carries the
child's drawing, and no statement of the cell's explains it; and fills the notch
that a pad would leave beside more of its net, routed, drawn directly or a
child's alike (layout_library.md, "G13 fills with a net's metal the notch ..."),
as the lowering fills the gap of two shapes of one conductor ("The lowering
fills the gap between two shapes of one net ..."). A cut whose source is the
block's (`Shape.source`'s `BLOCK`) is the block's own, whose DMF.5 finding the
block answers. *Rejected:* widening picture columns alone (misses other clients'
and direct routes); reconstructing which drawing made a cut from a flattened GDS
(loses it); the cell's statements covering every end at a child's cut that its
metal lands on (a parent landing on m2 gave the child's m1 end a reason by its
statement of m1, an end that it never drew); and the cell leaving the child's
ends there unread (the dac comparator pads the capacitor array's m4 ends, which
the array had no room for at its boundary).

**Extract the routing-construction core on placed terminals first.**
`layout/routing` owns graph values, spatial orders, transforms, metric
constraints and geometry lowering. Explicit metal layers, topology and
obstacle-side choices stay above lowering, but for the discrete choices that the
IR marks open ("The IR fixes what is discrete; ...") and the coordinates that
statements bound, as the side of a matched device's gate that a shape stands on
where a statement of the same metal keeps the routing off the gates, and where
along a row of them a shape crosses where it covers them alike, which the metric
solve chooses as it chooses a coordinate ("A statement of the same metal over a
matched group's gates, ...", and "... by equal coverage, ..."); bounded metric
solving assigns coordinates, and clearance proofs use the original constraints,
with each such choice's option that the solve's point stands in
(`Constraints::settle`), rather than an optimizer's selected solution. Names
remain inspectable while layout Python uses typed object references. The
production dependency graph excludes experiments, blocks, baseline-generation
workflows and private row reconstruction. *Rejected:* promoting the whole
research package; requiring source round-trip or automatic routing before
integration; using an already routed rows result as a public placement API.
Native placement through rows and block-default changes are later steps, with
separate qualification.

**Preserve physical meaning while extracting the core.** Pre-extraction resistor
specimens pin bends, branches, doglegs and explicit layer transitions on both
PDKs using the existing golden format and update workflow. Transferred tests
exercise native access bounds, straight-run normalization, partial
correspondence, ambiguous orders, contradictory constraints and typed reference
ownership. DRC/LVS check the finished specimens. The constructor exporter uses
supported module paths, without promising to recover arbitrary original Python.
*Rejected:* making geometric reflection an electrical-matching claim; changing
solver objectives during a package extraction; treating unchanged bounding boxes
as equivalent geometry.

**The routing IR states no coordinate; typed objects place what is given.** A
coordinate that a block's parameters or its native geometry give comes from a
typed object, not from a number in the graph: a boundary that ends a port's
exported wire at the edge where the schematic joins the port stands where the
parameters state its pin (`pins_at`, by port and edge), and a wire that
continues a terminal starts at the terminal's end (`continues=True`). The
lowering derives both, in the block's own solve. *Rejected:* a general fixed
coordinate in the IR (`Design.fix`, which this replaced: an escape hatch from
typed objects to numbers that a picture or an agent could place anything with,
against "Routing is authored on placed terminals": layout names typed objects,
not coordinates).

**Two items of the graph are held at most a distance apart, across x or across
y, by the IR's own relation, a distance, by their points; it keeps nothing
apart.** graph.proto's `Distance`, graph.py's, holds `first` and `second`, each
a via, a junction or a pin, whose point it holds, `<node>.x`, or `<node>.y`
where `across_y` is set, a pin's where the graph's segments meet it, which its
window holds within its terminal in every pass, on both axes, or a segment whose
two ends share the coordinate that it holds, a vertical one's x or a horizontal
one's y, at most `most` nm apart. Unset, `across_y` is x, so that every graph
that left it out reads as before, a bool rather than an enum, whose zero would
be UNSPECIFIED, which the graph refuses, as `Within.points` is. In the solve it
is two differences, each point's coordinate at most `most` past the other's,
`most` rounded down to the grid, so that the points, which stand on it, stand
within the bound (graph_rows.rs, `distance_differences`), its reasons saying
"left of" across x and "below" across y. It depends on no width and no room for
a via's cuts, so every pass states it alike, the discovery problem and the
single-cut pass too, after the withins and before the orders, as a within by its
points is stated (graph_footprints.rs, `distances`): the orders' completion, the
keep-off, the arrays' selection and the decide pass's model read it with no code
of their own, and the drawing request checks the decided point against it as
against every row of its model. It keeps nothing apart, so the separation proof
takes from it only what its differences prove: a bound on a distance proves no
two shapes apart by itself, and may close a path of differences that does. A
bound that the free drawing meets draws the same cell, as the best of a set is
the best of any part of it that holds it; one that contradicts another relation,
a window or an order, is the solve's conflict, its rows naming the two items and
the distance as their source, by its label in their reasons; one that leaves two
shapes no relation that keeps them apart, as two columns held nearer than their
metal's space, fails as `Unproven`, naming the pair, the distance among the rows
that rule out each relation, as a within that leaves a pair no relation does ("A
column written within a band's ends is held there by the IR's own relation,
..."). That one stays `Unproven` until the model holds the two items' shapes
apart exactly: requiring an object-level order of them, which can be stricter
than the shapes' legality, could make a legal layout a false conflict
(proposals/done/stick_column_places.md, step 9). The conversions refuse a name
that two distances share ("The routing graph's message (graph.proto, ..."); the
reading (proofs.rs, `distances_checked`) an empty name, its rows' source, a
bound under 0, one item twice, which states nothing, and an item that is a
segment the other way, whose two points span the coordinate that it holds, a
horizontal one across x and a vertical one across y, a boundary, at the cell's
edge, or no item of the graph's. Its first client is Stick's `most_gap`
(proposals/done/stick_column_places.md, step 4): the resistor preamp's two pairs
of steps, held by it at 340 and 280 nm, or both at 600, draw the cell that its
four `left_of`s against unrelated contacts draw, every track and column in its
place, and at 335 nm the outputs' is the solve's conflict. A pin is an item
because a Stick column may have no via, junction or vertical piece, only a
station that is a child's pin, as a strap that stops on the pin through a
bracketed column and goes on (commit 75e00fd90): its point is the column's x,
free within the pin's window, which its terminal and what lands on it give.

Across y the bound holds heights, which the IR's frames' rows give and the
lowering chooses within them: a join on a track, whose order the written order
binds and whose height is the lowering's ("A diagram's orders narrow the
lowering's choices and never keep a layout legal, ..."), held near a via on a
rail of another frame. Its client is a comparator's charge pump mirrored top to
bottom, whose net `pcg` joins a logic frame's track to a column between the
halves' gates: for the two gates' resistances to match, the join must stand near
the axis, where the objective stood it 5.3 µm below, beside the net's other
joins, and the block's symmetry test failed by 3.1 Ω against about 3.0, which
its diagram held only by an `above` against an unrelated via 4 µm below the
axis. Stick states it between two labelled joins ("`most_gap(a, b, length)` of
two labelled joins holds their points at most a length apart up and down, ...").
A pin's point's y is held as its x is, by its window, within its terminal less
what lands on it, from its row's offset (graph_footprints.rs, `window`), and
across a rail that a via lands on with its cuts across, at the rail's middle, so
a pin is an item across y as across x. Across y the points of two rows, or of
two frames, are held through the rows' offsets, which are the one solve's
variables where the layout lets their gaps widen, and the frames' too ("Frames
side by side are placed in the one solve, ..."): a bound between two frames'
things is one more relation of their heights, with no code of its own. Where it
needs a gap wider, the decide pass widens a free gap to it, and a pinned gap's
room says how wide, as the room's solve takes the failed lowering's rows, the
distance's among them ("A lowering that can't hold on native rows says what room
between them it needs"); where only a narrower gap than the rows stand at would
meet it, as two rows pinned further apart than the bound lets their things
stand, the room, whose gaps are at least as placed, gives none, and its
conflict, what can't hold whatever the gaps, names the distance and the gap's
floor.

*Rejected:* a least or an exact bound beside the most (no client needs one; a
field when a block does, as `least_gap` and `exact_gap` between columns would
be; across y an exact one would state a height, a coordinate, which the IR never
takes, "The routing IR states no coordinate; ...", and a least one keeps two
things apart, which an order, a `spacing` or `least_spaces` say); an enum for
the axis, `X` and `Y` (its zero would be UNSPECIFIED, which the graph refuses,
and a graph that left it out would no longer read); a distance of both axes at
once, a Euclidean or a box bound (no client: the pump's join needs its height
alone, and a column its x alone); the items' shapes, as a within's other form
holds them (the bound would depend on their widths, and a designer means centre
lines); a pin by its terminal's extent (the terminal is where the rows place it,
and the column stands where the segments meet it, its point); two nodes, as the
probe held (a column's run piece is a segment, which the expansion names, and
its two ends share its x); a bound off the grid refused (a client doesn't know
the PDK's grid, and rounded down it holds the points within it).

**The routing IR denotes the set of layouts that have what it states, and the
lowering returns the best of that set by its objective, or proves it empty and
says what room would fill it; a solve that reaches its work limits does
neither.** A graph (routing/graph.py) states straight conductors, their layers
and connectivity, relative orders, correspondences and the techniques'
statements, and no coordinate ("The routing IR states no coordinate; ..."). It
denotes the layouts that have all of these under the PDK's rules and the block's
statements. With every open choice at full auto, the lowering returns the best
of them by its objective, the contract's ("The lowering's objective is
lexicographic: ..."), its ties broken in the graph's order ("The metric solve
breaks its ties in the graph's order"); or it proves that there is none, by a
conflict among its constraints and, on native rows, the room between the rows at
which there would be one ("An infeasible lowering reports a conflict, ...", "A
lowering that can't hold on native rows says what room between them it needs").
A solve that reaches its work limits ("The lowering decides every open choice
inside one solve, ...") proves nothing of the set: it fails, saying to state
some of the choices, and gives no conflict and no room. A choice at heuristic
auto restricts the set, as `cut_choices("heuristic")` narrows each group's rooms
to one cut's and two along one axis (its rule, "The lowering's objective is
lexicographic: ...") and leaves out some legal layouts, a narrowing rather than
a choice's value: the lowering then returns the best of the restricted set, and
a conflict proves only that set empty, a restriction that the layout lifts by
setting the choice to full auto (proposals/done/lowering.md, "Open choices"). So
a change to the lowering keeps returning the same set's best, and a change to
the IR, or to what expands into it, changes the set. *Rejected:* the IR as a
recipe, the layout whatever the lowering's steps reach (it depends on their
path: a branch that only free gaps opened made the double tail on gf180mcuD draw
otherwise at its derived gaps pinned than derived, proposals/done/lowering.md,
"Why"); any member of the set rather than the best (which one would follow the
solver's version and its enumeration); the whole set's best always, no choice
restricted (exact disjunctions between vias could make a solve too large, which
a stand-in avoids, at a cost in area that its mode states).

**The separation proof holds whatever the solve prefers: every layout that it
lets the solve reach finishes, under any objective and any tie-break, and no
fill or join that the lowering draws is narrower than its layer's least width; a
standing test lowers the blocks' diagram and procedural layouts and their size
variants with the solve's preferences perturbed, and requires each that draws
under the order completion's rule to draw and finish so too, and none to draw
metal that narrow.** The objective and the graph's order pick one point of the
set that the IR denotes (above). The proof's separations hold at every point of
it, and with them the fills and the completion's candidates keep the drawing at
the chosen point to the PDK's rules; a hole in them shows only where the chosen
point stands in the set, which today's preferences may never choose. Of two
shapes that it takes as one conductor, the proof proves nothing over the set: it
checks the gap between them at the point that the solve chose, and lacks one
there that no fill closes ("The lowering fills the gap between two shapes of one
net ..."). That check filters what is drawn; it is no proof. The proof reads the
chosen point to pick the side on which it proves two other shapes apart too, but
the bound that it proves there holds at every point, where this check holds at
the chosen one alone: what it lets through finishes wherever the solve stands,
but its refusal may still end a lowering under another objective, which is what
this test finds. It checks there, as alike, where a net's merged metal meets
itself corner to corner nearer than the space or the least width, as the decks'
own engine finds it. The proof once held no routed shape apart from its net's
metal drawn before the routing, a hole that no block's layout showed until a
probe that offered the completion every relation of every pair drew a Miller OTA
size variant that `finish` refused ("The lowering fills the gap between two
shapes of one net ..."). So framework_tests's `<layout>_proof_soundness_test`, a
target for each diagram or procedural layout, a block's or a variant's, sharded
as its size variants' golden test is, draws the layout on each of its PDKs, and
each size variant that the golden tests draw, with the completion's rule
replaced: a request names its rule, the IR's or the IR's reversed
(`Request.completion`, `open_orders::offered`), which the drawing program fills
with the IR's (draw/lowering_request.rs), so that the lowering reads its request
alone, and which the test rewrites on each request's way to the lowering, by a
stand-in for `lower` in the runfiles (routing/lowering/lower_stand_in.py). The
completion's rule offers every relation, none preferred ("Every layout completes
its orders in the lowering's solve, ..."), so the perturbation is its
tie-break's order reversed: a rule whose `offered` returns the rule's relations
of each pair in reverse, so that every choice's tie takes them the other way
round, left to right before by line, of each the later of the two in the graph's
order left of or above the earlier first, deterministic as the rule is. A layout
that fails so, and draws under the rule, fails the test, which compares nothing
with a golden file, as the perturbation moves layouts. A change to the proof,
the fills or the completion keeps the test passing; where it fails, the change
closes the hole that it names. It asks more than soundness: that the perturbed
layout draws, its passes neither lacking a separation (`Unproven`) nor finding
no solution, as well as that `finish` accepts it, so that a block's layout
doesn't rest on today's preferences to draw at all; its message tells `finish`'s
refusal, a hole in the proof, the fills or the completion, from the passes', a
layout that draws only by today's preferences. It checks what `finish` checks,
and the width of the metal that each lowering draws, which `finish` doesn't
read: no shape narrower along x or y than its layer's least width where the
union of its net's metal on the layer holds it in no band as wide
(`connectivity.narrow`), as two shapes hold a fill between them, a perturbed
layout with such metal failing whatever the rule draws; the space between the
metal that each lowering draws and another net's, which `finish` doesn't read
either: no shape nearer another net's metal than the layout draws two nets'
metal apart, on each routing conductor, sky130A's li among them, the least, the
wide metal's, or on a metal the relaxed space where no `least_spaces` statement
covers the two (`connectivity.unspaced`, layout_library.md, "The layout draws
two nets' metal at Ledare's relaxed space, ..."), alike; and the cuts that each
lowering draws, with those drawn before it, where the PDK's decks would read
them in an array under its space that those drawn before alone don't make so,
read as the decks read them, not as the lowering's stricter rule does
(`array_rule::unspaced_arrays`, "Where the lowering's cuts make a cluster ..."),
alike. `finish` names where one net's merged metal meets itself corner to corner
as the decks find it (the crate `connectivity`'s `notch_sites`), which the test
reads with the rest of `finish`. Not the rest of DRC: a hole that DRC alone
would see, as the wide metal's space between one net's shapes, it misses.
*Rejected:* the golden tests alone (they pin what today's preferences draw, not
what the proof allows); DRC on every size variant (minutes a variant, and it
finds what the drawing breaks, not that the proof let it); a parameter of
`lower` or `draw` that sets the rule (a public option that only a test passes);
an environment variable (block code reads none); perturbing the objective's
terms (they are lexicographic, and a reordering would test other objectives, not
the proof).

**The IR fixes what is discrete; the lowering chooses what is continuous, and
the discrete choices that the IR marks open.** Topology, layers, connectivity
and the orders that it states are the IR's, which the lowering never changes
("Routing is authored on placed terminals, ..."). Coordinates, gaps and the
sizes of the shapes that the rules ask for are the lowering's, within what the
layout states: a gap pinned or at least a value ("A gap between native rows is
pinned, ..."), a stated width, which it draws exactly ("A width is a statement
on nets, ..."). A discrete choice is the lowering's only where the IR leaves it
open, explicitly, as a kind of open choice with its modes
(proposals/done/lowering.md, "Open choices"), which the layout can state
exactly. Where a shape stands under a statement of the same metal, on a side of
a matched device's gate or where it crosses a row of gates that it covers alike,
is a coordinate, which the statement bounds and the solve places, choosing among
the places that it allows by binaries ("A statement of the same metal over a
matched group's gates, ...", "A statement of the same metal by equal coverage,
..."), the pattern for the open choices' in the solve. What the lowering
realizes from the solved coordinates, and which can't break a constraint, is the
lowering's too: fills inside a gap of one net and cuts that fill a pad of a
fixed size; and G13 draws end pads in the room that the solve reserved ("The
lowering keeps the room of the end pad ..."). Whether cuts of different vias
form an array is no choice but a rule of the set ("Where the lowering's cuts
make a cluster ..."), which the solve holds as it holds a space. *Rejected:* the
IR fixing every discrete choice, a via's cuts and every order among them (an
author would state what the rules decide, and choosing well across a block's
variants would need a sweep tool; a layout may still state any choice); the
lowering choosing topology or layers (automatic routing, to be built on top of
the IR: "Routing is authored on placed terminals, ..."); open choices decided
above the lowering, as `draw` completed orders before step 3 of
proposals/done/lowering.md (it decided by failing and lowering again).

**The lowering decides every open choice inside one solve, never by failing and
solving again around it, so that its result is a function of its inputs, never
of its search history.** The metric solve has integer and binary variables
already (`Constraints::one_of`), with which it decides the same metal's choices
as it decides a coordinate; every other open choice joins them, each rule
entering the solve as a linear constraint, as a disjunction, or as a realization
after it from which nothing feeds back (proposals/done/lowering.md, "The rules
in one solve"). The solve runs to an optimum that its bound proves, its ties
broken in the graph's order, the open choices' variables among them, and its
result is checked in exact integers. It is one solve on one model: the decide
pass's breaks the rooms', the orders', the gaps' and the sides' ties and then
every coordinate's, nothing settled or reduced before its point is final, and
the drawing draws that point, solving nothing ("The lowering is a pure function
...", proposals/done/lowering_objective.md, Decided, 1), so that no later solve
chooses again what it chose. Its limits count work, never time: CP-SAT's
deterministic time and conflicts, a solve's and a metric's, on one worker at a
pinned commit ("The metric solve runs CP-SAT, ..." and "Budget the metric
solve's work in CP-SAT's deterministic time and its conflicts, ..."), so that
every machine gets the same answer or the same failure; a solve that reaches
them fails, saying to state some of the choices, as a stick diagram's
`<block>_stick_pin` states the rooms and the gaps that a free solve chose ("A
block's `<block>_stick_pin` states back into its diagram ..."), a failure that,
unlike a conflict, proves nothing of the set and gives no room, and that nothing
recovers from. The frames' gaps and the arrays' rule are in the one solve too
("Frames side by side are placed in the one solve, ...", "Where the lowering's
cuts make a cluster ..."), since step 5 of proposals/done/lowering.md removed
the last two loops that decided by failing and solving again there, `lower`'s
placing again of frames side by side at the room of a failed solve and
`_lower_clustered`'s solves again at the gaps that a cluster asked. A change
adds no loop that decides so. *Rejected:* deciding by failing and solving again
(what it draws can depend on its path, as above, and it takes most of the time:
the folded cascode's second cuts' search, run again in every lowering that
`draw` repeats, is 229 of its 301 s, proposals/done/lowering.md, "Profile"); a
time limit on a build's solve (whether it finishes would depend on the machine's
speed and load); no limit (a solve that a block's open choices made too large
would run until Bazel's timeout stopped it, saying nothing of which choices to
state).

**The lowering is a pure function from data to data, a program, and its caller,
the drawing program, applies the result to its drawing: it reads a request of
plain values and writes its result, plain values too; where its solve decides
the gaps between native rows, it returns that decision, the caller places the
rows there, and a second request draws.** The request is what
proposals/done/lowering.md lists ("A program on a general IR"): the graph; the
statements, by the graph's names; the placed geometry and the native rows as
data; and the rules, the PDK's descriptor, from which the lowering builds its
`Tech`, and the schematic's nets in their order, its ports' edges and the
devices and intents that the statements read. The result is the drawing, with
what `finish` checks and the open choices' values; or the conflict, its rows
naming the graph's objects and their statements as fields; or the work limit.
The room that a conflict needs is a request of its own, the failed one with the
orders and the crossings that its failure found, which builds again, without a
solve, the constraints that the room reads. The conflict and the work limit are
the program's error values, which hold plain values, and at the boundary a
failure's message holds them as data, by their fields, from which the caller
reads them as records of the class that the lowering names (`Failure`, "A
lowering's failure holds as records ..."), and records them, from which a drawer
in a tool's process raises `DrawingRefused`, the failure rebuilt as an exception
of that class in its `lowering` (drawers/diagram_drawer.py,
`messages.error_of_message`): the `ConstraintError` that the lowering raises
holds its conflict and what the room's request reads, and the caller asks for
the room by that request, at once where the request lets gaps widen, to choose
how to report the conflict, else where its words need it (draw/lowering.rs's
`failed`, `passes::room_of`): the solve's own errors hold no room either, so an
error without one is no state of the lowering's alone. So the input is a stated
list, which the program reads and every client builds alike. The rows'
placement, about 9,700 lines, stays the caller's: where the decide pass decides
gaps, the lowering returns its decision with what its passes found that the
drawing reads, so that nothing is solved twice (each choice's options and the
one taken, the gaps, the orders, the arrays' selection, the crossings, the vias
that may keep one cut and those that statements name), the decide pass's wire
length and bounded edges' reach at its point, which the drawing reports beside
its own, and the bounds that the decide pass read before its solve, at the
options that it took, which the drawing holds as read (`DecidedBounds`): each
access's landing's by native metal in its lane, with the offsets of the row and
the frame that its obstacle moves with there, and each via's rooms of its end
pads; the sides that its solve took of the pads that their rooms bring near
other shapes, which the drawing holds as statements of them would, choosing none
(`SideDecided`); and its point, each coordinate of its solve by its variable's
name, but the rows' and the frames' offsets and the rows' span's, which the
offsets and the gaps give, and the binaries and the solve's own variables, which
the coordinates determine (`Decision.point`); the caller places the rows at
those gaps (draw/lowering.rs's `again`, by the rows' crate), and asks for the
drawing, a second request that holds the first whole, the decision and the rows
as placed. Its draw pass assembles the constraints on the rows as placed, each
choice at its decided option, the decided orders stated and those bounds and
sides held, and draws the decided point: it checks the point against every row
in exact integers, each choice's binary 1 where the coordinates hold its option,
each variable of equal coverage's places what the coordinates make it, and each
of the keep-off's crossings of a matched gate's edge, which each pass numbers as
it makes them and so no decision carries, at its edge, or where its choice takes
it, where its budget asks of the range that its option leaves it, the option
that holds the least deep by the budgets' weights; where several alternatives
hold, a choice's options or a placing's two places, by a complete search: an
option dropped that an earlier one of its group holds every row as well as, the
groups that no row joins searched apart, and each group's options tried depth
first, a branch pruned where a row can't hold whatever the rest take
(`Constraints::held`). Past 2^20 options tried (`MOST_TRIALS`), a limit of the
check's, the drawing is refused, in words that say that it proves nothing of the
point, where a search that stopped at a bound and called the point broken would
claim that the models differ when they don't (commit cf0522df1: thirteen choices
of two options each, whose valid point is past 4,096 combinations); and then it
realizes the fills and the cuts and proves the separations, as before; it
minimizes nothing, breaks no tie and calls the solver for nothing but a proof. A
row that the point breaks, and a coordinate of its model that the point lacks,
is a `Fault` that names it: the decide pass's model missed what placing the rows
again changed, which is mended in the model, never solved around. Where the
decide pass leaves every row where it stands, the first request's draw pass
draws its point so, on the same rows. Decided is drawn: every point and every
reported value of a drawing is the decide pass's, and the drawing reports that
pass's point of each node beside its own (`Drawn.decided_points`), which the
tests hold node by node on Ledare's fixtures and the blocks' layouts
(proposals/done/lowering_objective.md, "The invariant"). The draw pass holds
those bounds as the decide pass read them, each landing's moved by as much as
its obstacle's row and frame moved, rather than reading them again, so that its
model holds no row that the decide pass's model didn't, but what placing the
rows again draws ("The lowering's input, the IR and the statements, ..."). The
transaction is the caller's: it builds the requests from a snapshot of its
drawing (draw/lowering.rs's `snapshot`) and applies only a result that drew
(draw/applied.rs's `applied`), the first request's where it draws; where it
decides, `again` computes the rows' new placement for the drawing request, apart
from the drawing, and `applied::placed_again` installs it once that request has
drawn; a lowering that fails ends the drawing's run before anything of it is
applied, and a trial is a run of its own, with nothing to undo. Names are the
clients' keys: the lowering reports in its result each open choice's value, by
the graph's names of what it is about, its objective's levels at what it drew,
two of them at its decide pass's point too, and the CP-SAT work of its passes,
and reads nothing from a name's spelling; and it states none of them back into a
layout file: the lowering reports, its clients state, each pinning a choice by
the statement that lowering.md gives for its kind, in its own form, a block's
author in its diagram or its script, Stick's search in a diagram's text, and a
block's `<block>_stick_pin` in its diagram's, which supersedes
proposals/done/lowering.md's step 7, the lockfile (its step 6). Protobuf
messages are the boundary (the proposal's step 11). The program reads the PDK's
descriptor, the schematic's module and the graph as their messages, and decodes
the rest into records of its own, refusing what they can't hold (the crate
`messages`), so that its code reads typed values, not the wire's form; the
Python that reads the messages, the drawers', the tools' and the tests', keeps
frozen dataclasses (results.py), as a message's class isn't hashable and the
code tells the IR's kinds apart by their types; an order that the solve's
tie-breaks read, the graph's or the netlist's, a message keeps in a repeated
field. The program on the messages (`lower`, lower.rs) is the lowering's
interface for every caller, the drawing program among them, which runs it as a
process of its own on each request, the request on its stdin and the result on
its stdout (draw/lowering.rs's `run`): a drawing runs the very program that
users run, no extension carries the lowering, so that a change to it reruns only
what lowers, and an abort of the solver's is the caller's error rather than the
end of its process (proposals/done/lowering_in_rust.md, Decided 13). It reads
any of the four requests and writes the entry's result or failure, which the
caller says in its words and records of the class that the lowering raised
(`failed`, draw_failure.proto's `lowering`), and a drawer raises as
`DrawingRefused`, the failure rebuilt of that class in its `lowering`
(`messages.error_of_message`); a request that the messages can't carry is
malformed, which the caller refuses in the conversion's words; and a bug's panic
writes no result, which the caller reports as a `ProgramError` (lowering.md,
"Lowering a request"). A process costs its start, the request's encoding and
decoding, the rules built from the descriptor and the result's way back: over
the full recording's 2,262 requests, 24 s against the lowering's own 683 s
(proposals/done/lowering_in_rust.md, step 10b). A change adds nothing that the
lowering writes outside its result, or reads of its caller but the request: the
program (`lower`, whose entries are the crate `passes`' `first`, `drawing`,
`room_of` and `needed_room`) reads no Python of its caller's, and builds its
`Tech` from the request's PDK descriptor, not the caller's, whose own options
(`Tech.least_rows`) are the rows' placement's; the caller's side, which builds
the requests from its snapshot (draw/lowering_request.rs's `first`, its rows by
`request_rows`), places the rows between them (`again`), runs the program on
each (`run`), applies what it drew (draw/applied.rs) and asks for the room's
request where its failure's words need it (`failed`), is the drawing program's
(draw/lowering.rs's `lowered`). *Rejected:* the program's crate in the caller's
process, a PyO3 extension of its own (`_lowering`, built in OR-Tools'
configuration as an extension of its own, as `_core` isn't built in it and the
checks' programs, which carry `_core`, may not carry the lowering: a crash of
the solver's would end the layout's process, and the process's cost, a few per
cent of the lowering's time, didn't call for it; it is the fallback were that
cost to grow); drawing into the `Layout` with an undo for each trial, as before
step 2 (what a trial leaves behind makes the drawing depend on the trials before
it, and derived gaps would then draw otherwise than stated, "A gap between
native rows is pinned, ..."); a copy of the `Layout` for each trial (a cell
copied a trial, the result still read from a mutable object); the failed
lowering's constraints in a list that the loops pass for it to fill (an output
parameter); the caller's objects as the input, as step 2 left them (a snapshot
holds identities, the layout's `Tech` and the rows' declarations, which no other
program can read, and the input is whatever the code reaches, not a stated
list); the rows' placement in the lowering, their declarations in the request
(one request, but the placement's code in the program and an input shaped by the
declarations); the rows moved as data between the passes (not exact: a ring's
columns gain contacts as the rows part, and the latch-up check and the
placement's refusals wouldn't run); the messages as the code's types (above);
the conflict and the work limit as result values on the Python caller's side
(each raise and catch would change, for what the boundary's message holds); the
caller's error a subclass (a type that `located`, `noted`, `whatever_the_gaps`
and each catch would keep, for a slot that the solve's own errors leave empty
too); a command that prints the statements that pin a lowering's choices (a
client of the report with one client's syntax, Python's, where each client
states in its own form what it pins, and a designer reads the values), one that
edits a block's Python layout file (it would rewrite source, find the call of
the lowering that made each value among a layout's several, and keep up with
pictures that are being removed), and a writer of Stick's text in the lowering
(each of a join's cuts, `left_of`, `above` and `exact_gap` new edits of the
text, agreed across a diagram's variants: Stick's, which reads the same report
through the expansion's provenance, and which proposals/done/stick_blocks.md
deferred until a block needed a pin, its step 6 reporting each choice and
writing none, the user's decision of 2026-11-22, its Decided, 9, a pin that
Stick's `<block>_stick_pin` now writes from that report, outside the lowering,
"A block's `<block>_stick_pin` states back into its diagram ..."); the draw pass
reading again what the decide pass read before its solve (on the rows as placed,
its proofs, with the decided orders stated, proved more native metal clear of a
landing, and its choices, one option each, read a via's rooms with the routing
that its wires lead to at that option alone, smaller than at every option, so
that it drew a shorter wire than the decide pass had proved least in four block
layouts and seven of Ledare's picture fixtures, by 60 nm to 13.1 µm, the
landings' bounds the current DAC's on gf180mcuD, inverter x3's and the
procedural double tail's on sky130A and the fixtures', the rooms the folded
cascode's, and the folded cascode's six sides that didn't reproduce were its
own: proposals/done/lowering_objective.md, "What the passes disagree on", step
2); reading them again by the same code from the decide pass's inputs (its rows
are pinned, which proves more, and a room read in each pass is two derivations
that a change to one would part); the draw pass solving its own model again, its
ties after the wire length (two solves of one problem agree only where every
coordinate ties completely, as "The lowering's objective is lexicographic: ..."
shows of the differences, so that a decide pass's optimum could be another
problem's than the one drawn: step 4 of proposals/done/lowering_objective.md
ended it); the coordinates solved on the decide pass's model reduced by its
decision, each tied binary and each row's offset held (the same point in each of
the 45 layouts that the proposal measured, for no less work, and a reduction
that keeps what the decision met may drop no row); the choices settled before
the coordinates' ties (`Constraints::settle` drops the rows of the cuts'
options, the open orders' rows, equal coverage's rows with its places' variables
and the gates' budgets, so that the coordinates could break a statement that the
decision met: a transient `x >= 10` gave x = 10 before it and x = 0 after); and
the decision carrying the decide pass's constraints (tens of thousands of rows a
layout, where the point and the choices say the same).

**The routing graph's message (graph.proto, beside graph.py in the IR's library)
holds each of graph.py's and orders.py's records field for field, in their
order, and its conversion (graph_messages.py) refuses on the way back what the
records can't hold or the lowering would read wrongly.** A node is a oneof of
its four kinds, as the code tells them apart by their classes; each tuple is a
repeated field in its order, which the solve's tie-breaks read ("The lowering is
a pure function from data to data, ..."); each `Literal` is an enum whose zero
is UNSPECIFIED; a pin's native area, `bool | "auto"`, is an enum of its three
values; a via's `at` is an optional string and its `on` a message, each unset
where the record holds None; an access's bound holds its obstacle as
cell.proto's `Shape`; and a label, outside its record's equality, is a field
like any other. The way back refuses, naming the field, an unset oneof or
required message, an enum UNSPECIFIED or of a value that the file doesn't know,
and a name repeated where the lowering asks for unique ones: the nodes' and
segments' together, and each of the correspondences', accesses', spacings',
widths', same metals', withins' and distances'. So a client in either language,
Python's records through graph_messages.py or Rust through buffa, builds the
graph that the lowering reads, with no value that only one side holds; the
conversions' tests take hand-built graphs of every field, a hand-written
textproto to the same bytes in both languages, and every Stick case's graph
(stick/cases' messages_test); every block's too while layouts of Python's
lowered (framework_tests/graph_messages_test.py, which went with the last
picture, proposals/done/stick_blocks.md, step 7), as a diagram's block's graph
reaches the lowering through these messages in its build actions. *Rejected:*
the graph in lowering.proto (the IR is its clients', which build it without the
lowering); a node's kind as a field of one message for all (each kind's fields
apart, and an unset kind not refused); an unset enum read as its default (a
hand-written message that leaves a direction out would draw something);
`native_area` as an optional bool and a flag for "auto" (two fields for one
value).

**A layout's statements' message (statements.proto, beside statements.py) is a
oneof of `Stated`'s nineteen kinds, in its order, each field for field, and
reuses the messages that a block's parameters and a cell already hold with the
same fields; its conversion (statements_messages.py) refuses on the way back
what the statements' check refuses, in its words.** The kinds that
parameters.proto's `SingleCuts` and `NoMatchedEnclosures` and cell.proto's
`RelaxationStatement` and `AllowUnrelatedConductors` hold are those messages,
the six relaxations told apart by their field of the oneof, as the cell records
them; each tuple is a repeated field in its order; each word of a fixed set is
an enum whose zero is UNSPECIFIED: a same metal's coverage, an order's relation,
which a side's reuses, two cuts' axis and the cut choices' mode; a side's shape,
which may be None, is an optional field; and `Statements` holds a layout's in
the order stated. The way back refuses an unset kind, and an enum UNSPECIFIED or
of a value that the file doesn't know, naming the field, and a statement that
`stated_problem` refuses, with its words, so that a message holds no statement
that the API wouldn't take. So a client in either language, Python's records
through statements_messages.py or Rust through buffa, states what the lowering
reads; the conversions' tests take every kind, a hand-written textproto to the
same bytes in both languages, and every Stick case's statements; every block's
too while layouts of Python's lowered
(framework_tests/statements_messages_test.py, which went with the last picture,
proposals/done/stick_blocks.md, step 7). *Rejected:* messages of their own for
the kinds that the parameters and the cell hold (two messages for one
statement); the statements in lowering.proto (every client states them, not the
lowering alone); a package of their own (one message for one statement, in the
package of the code that owns it); the relaxations as one message with a kind
(the oneof's field says it, as the cell's records do).

**The lowering's requests and its results, a decision, a drawing, a room or a
failure, are messages (lowering.proto, in the lowering's package), each record
field for field, a mapping its entries in its order and a set its members
sorted; they carry the statements', the graph's and the rows' own messages and
copies of the PDK's descriptor and the schematic's module, and their conversions
(the crate `messages`, and messages.py of the results) refuse on the way back
what the records can't hold.** `Request`, `Drawing` and `Decision`, with what a
decision holds (`Clusters`, `CutChoice`, `Crossing`, `Discovery`), are each a
message of the same fields; so are the room's request (`RoomRequest`), a
conflict with its rows (`Conflict`, `ConflictRow`), a room (`Room`), what a
request drew (`Drawn`), with its objective's levels (`Objective`), as a decision
too the CP-SAT work of its passes (`Work`, by pass and by the native solver's
call), and each open choice's value that it took (`Choices`: each room of the
vias' cuts by its choice's name, each order as `order` states it, each side that
the solve chose of a via's pads on a layer of an item's shape by the via, the
layer, the item and, of several shapes drawn before the routing, the shape's
place, as `side` states it, each gap between rows and between frames by their
names, each with its statement), and a failure that a request raised
(`Failure`), each failure by the fields that the lowering holds of it ("A
lowering's failure holds as records ..."), raised again of the class that the
lowering raised; a `ConstraintError`'s room and what names its routing objects
are its caller's, which no message holds. A drawing gives the way of each via's
cuts and the orders that it took in its choices' values alone, which every
reader reads (`Choices.ways`, the rooms' ways by via, and `Choices.orders`): no
other field holds them, and `Drawn`'s fields 12 and 13, which did, are reserved,
their names too, so that no reader takes them for another field's. A mapping is
a repeated field of keyed entries, as the rows' are: the solve reads no
mapping's order, but the lowering's errors name the first stale pin or bad
object by it. A drawing's rooms are keyed by their choices' names, which a
decision's choices hold apart, and its sides by their via, layer, item and
shape's place, which a statement of a side names once; its gaps' names and its
orders key nothing, as a room's gaps' don't, since the rows' names and the
statements may come twice in a request that decodes. A room holds the vias that
its choice drew, a via that two of a drawing request's choices name in the
later's, which the drawing draws it by, so that each via's room is stated back
as it was drawn. A room says whether the first request's statements give it,
naming each of its vias (`two_cuts`, `single_cuts`' `at`; `RoomTaken.stated`),
apart from its mode, which counts its options: a drawing request's decision may
offer a choice one option with no statement, which a client that pins the report
pins as any other. A set is sorted by a key that lowering.proto states, so that
a message is the same bytes from run to run. None is a message or an optional
field left unset, told apart from an empty one: a request's objects, None or
none, a pass's selection or candidates, None or empty, and a room's gaps, None
or none. A port's edge is circuit.proto's `Port.Edge`; a way of a via's cuts is
an enum whose `ONE_CUT` is None; each shape carries its source, which its
equality leaves out. A conflict's row holds the axis and the edge of each term's
variable (`Row.axes`, `Row.edges`), which the record makes from its terms where
they are read, so that a reader, as the room, reads them rather than the
variables' names. A conflict's factors are integers in decimal, as trace.proto's
are, as a certificate's can pass 64 bits. A decision gives the offsets of the
rows and of the frames whose offsets its solve decides in two fields, the rows'
by the row's name (`row_offsets`) and the frames' across by the frame's
(`frame_offsets`), so that it names the client's rows and frames, not the
lowering's variables (`$row.<row>`, `$frame.<frame>`), and a row and a frame of
one name each keep their own. The way back refuses, naming the field, a message
that a record requires left unset, an enum UNSPECIFIED or unknown, a key or a
member that comes twice, a rectangle unset or empty and a shape's source that
cell.proto doesn't know; and, after the field that holds it, what the
statements', the graph's and the rows' conversions refuse; and what the lowering
would read wrongly or fail on, which the records could hold: a chosen option
outside its choice's every way or a way that its options leave out, a choice
with no option or none chosen, a pair of the arrays' rule without its layer's
gaps, native rows whose names or gaps' lists don't hold together, a drawing
request's rows that aren't its first request's or whose decision gives an offset
of a row or a frame that they don't hold, a conflict's factors that aren't one
for each row or a factor that isn't an integer in decimal, a row's axes or edges
that its terms don't give, a drawing's kept statement or order of another kind,
a failure of no kind, a conflict's failure of neither its kind nor a conflict, a
conflict whose text can't be written where a failure's or a room's text
describes it (its factors' excess past a float's range in um, or a choice's
binary that it numbers without its option's number), and an unanchored point
that its name doesn't give. Each refusal comes where the lowering's reading
would fail, and no sooner, but for two: a choice's binary's option is read as
the lowering writes it (`$choice.<name>.<n>`), ASCII digits alone, so a sign, a
space, an underscore or another script's digit that `int()` would read is
refused, which lets a decoder in another language read it as the Python does;
and a drawing request's decision's offset of a row or a frame that its rows
don't hold, which the drawing, reading each of its rows' and frames' offsets by
its name, would pass over without a word, though it is no decision of those
rows', is refused where the drawing request is decoded, as the decision alone
names no rows to hold it to. And the lowering's reading refuses a segment that
continues a rail more than 2^63 − 1 nm across (the crate `proofs`'
`continuing`), whose size across the Python's int took as the segment's width:
no wire's width, nor any message, carries a length past 64 bits. Likewise a
value derived from the request that passes a 64-bit type where that type takes
it is refused as the request's failure at that point: a difference, a bound or a
coefficient where the Constraints or a row of the solve would hold it (the crate
`constraints`' `add`, `row`, ...), a coefficient's final sum by variable too,
before anything holds or drops it, an access's bound where its record holds it,
and a width, a length or a rectangle before the rules' crates (`tech`,
`devices`) take it. More restrictions of the input hold at one point: a
statement that passes the Python's check but that no statement's message holds,
refused by its own check (statements.rs's), after the Python's, in its own
words, as no message can carry it to the lowering
(proposals/done/lowering_in_rust.md, Exactness): a spacing's `times` or a
width's `nm` past 64 bits, and, of each request that the caller's side encodes,
a first request, a drawing request or a room's, any whole number that its
message holds past those 64 bits, but a conflict's factors, which it holds in
decimal, refused where it is encoded, before the message is set, a LayoutError
that names the field and its bound (graph_messages.py's `held`), which takes
away what the Python lowering drew of a pin's rectangle, an object's rectangle
or space and a pin's position past them, gives words where it raised a bare
OverflowError of a segment's width or a placed shape's rectangle, and changes
those of its refusals of the others (step 10b lists them); an order's `layers`
that aren't names, or, not iterable, the TypeError of iterating them, as the
Python's message of the statement raised it; a word of a set (a same metal's
coverage, a via's `along`, the cuts' mode, an order's relation) that equals the
word, as Python's `==` finds it, but is no str of it; and a str that doesn't
encode to UTF-8 (a lone surrogate), a value of no type that the statements'
checks take, refused where the Python took it for a name and written by its
repr, and in any value but the statements' of a request that the caller's side
encodes, where it is encoded, before the message is set, a LayoutError that
names the field (graph_messages.py's `held`), which takes away what the Python
lowering drew of such a str as a label, as a pin's or an object's key, or as an
object's layer, net or row, and changes the words of what it refused otherwise
or raised as a bare UnicodeEncodeError (step 10b lists them by kind); in the
statements' checks, a value that contradicts its field's annotation, or a value
of a subclass of a built-in type that overrides its methods or depends on object
identity, is read as the crate reads it, and its result may differ from the old
Python's; in the request's records too, the graph's, the pins' and the objects',
a value whose Python type contradicts its field's annotation fails where the
request is encoded, as protobuf's type check raises it, a None in a str field
taken as empty, which block code can't reach, as it writes scripts, whose host
checks each value at its word, and diagrams, which Stick's expansion compiles in
Rust; and in a graph's record or a request's object built by hand, a value whose
word contradicts its field's annotation is refused where the caller's side
encodes the request, in the message's words (graph_messages.py's `Unheld`, a
ValueError), which takes away what the Python lowering drew of a pin's
`native_area="maybe"`, a correspondence's free axis "z" and an object's role
"wall", and refuses a pair or a landing of other than two names, which it
refused in other words or raised a bare ValueError of, and which block code
can't reach, as a script's host refuses such a word at its call and Stick's
expansion writes its own in Rust; a shape's source that is none of cell.proto's
`Shape.Source`, refused alike as the request is encoded, in the message's words,
a restriction of its own, as the field is typed int, which the rule of the
annotations doesn't cover, and which takes away what the Python lowering drew of
a pin of such a source; a via whose pads `devices::primitives::via` could
compute past the 64 bits of their area, refused before it computes them (the
crate `graph_footprints`' `pads_held`), by one bound from its stack's largest
figures and its cuts' regions that covers every sum that it computes, which also
takes away descriptors that gave a result before, as a cut space of 2^62 nm at a
via whose cuts fill a region (a conflict before) or an array space of 2^63 − 1
nm (a decision before); a descriptor whose grid isn't positive, refused as the
rules' error where the lowering builds its rules from the descriptor, before
anything reads them (the crate `passes`' `rules`), as no PDK has such a grid and
no length snaps to one of 0, which takes away the drawings that a grid below 0
happened to give, as vias-stated's drawing request's at 5 nm below 0, its cuts
and wires on no grid, and the words of the refusals that a request whose grid is
0 or below met first for other reasons; an edge off the grid of a gate that the
routing may cross, of a group that asks for no unrelated conductors or under a
statement of equal coverage (the crate `keep_off`'s `on_grid`), refused where
the crossing is made, in words that name the group or the statement, the shape,
the gate and the edge, as no layout that `finish` passes has a shape off the
grid, nor does the PDK make a device of a size off it, while the routing crosses
an edge at a coordinate of the solve's, on the grid: the keep-off's crossing's
depth, from the edge, of which one that the routing doesn't make stands at the
edge, which off the grid it can't, so the member's row would count a depth that
nothing covers, and a lowering fail where a layout exists (a gate 501 nm wide at
x = 1 nm on a 5 nm grid, which a column can cross 2 nm deep within its 1 %); and
equal coverage's place, between the points where the shape's edges meet the
gates', which an edge off the grid puts off it, where the rows round the places'
widths, their starts and the areas at their ends to the grid, which can miss the
best place (beside a gate 401 nm wide at x = 1 nm, a column 200 nm wide stood at
x = 0.505 um, though at 0.5 um it covers 0.5 % of the gate) or admit one that
the drawing's check refuses after the solve; equal coverage's shape crosses an
edge along the axis on which the solve places it where one of its places, whole
grid steps from its frame or row as the pinned values give them, within the
range that the differences leave it, stands it across the edge, so neither one
that it only touches at its places, nor one beyond its reach, nor one across
that axis, as a column's gates' bottom and top, which the keep-off's column
across a band crosses at no depth either; this takes away no block's drawing,
but the drawings of requests whose rows' count fit all the same (such a gate at
x = 0), the conflicts of those whose count didn't, or whose crossing's range
held no point, and the words of the refusal of those whose edge's length times
its place stood off the grid, which named those edges, and under equal coverage
the drawings and the conflicts that the rounded rows gave, the drawing's
refusals of the places that they admitted, and the words of the refusal of a
place narrower than the grid that such an edge made; the check comes as the
crossing is made, before its range is stated, and under equal coverage once the
crossing's range is found, before its places are stated, so before the
construction's later failures, a crossing's depth past 64 bits, and a place
narrower than the grid or a row pinned off it under a crossing that nothing
bounds, among them, whose words such a request no longer meets; rejected: such
an edge held exactly (a variable of the solve's for each, the depth of its
partial first grid step, as a crossing's area is convex in its place on the grid
and no one row of the place holds it, for gates that no block draws) and the
edges rounded (inward, the conflict; outward, a crossing that the routing
doesn't make covers less than nothing, which lets another pass the 1 %, for the
drawing's check to refuse after the solve), and for equal coverage, its places
taken at the grid steps within them, exact where the shape's extent and its
overlap across the axis stand on the grid (a rule of its own beside the
keep-off's, for gates that no block draws), and its rounded rows kept (the best
place missed, or a place admitted for the drawing's check to refuse); a shape
drawn before the routing, a pin or an object that the single-cut pass moves with
its row past 64 bits (the crate `assembly`'s `moved_with_rows`), and a pin or an
object that a drawing request moves again with its row past them (the crate
`row_places`' `moved`), each refused where it moves it, as no shape holds such a
rectangle; a footprint whose edge, at the solve's coordinates, passes 64 bits
(the crate `placing`'s `Footprint::shape`), refused where the shape takes it, at
its first such edge of its left, bottom, right and top, for the same reason, and
as neither GDSII nor the decks could take the drawing: no request measured gives
a result that this takes away, but it changes the words of the requests that the
proof refused past 32 bits (the proof's check of the merged metal, below) to its
own, as it refuses them sooner, and a footprint of no net, which the proof
doesn't read, is a keep-off's gate, taken as a shape only where its rows are
pinned where the request places them, as its own 64-bit rectangle; rejected:
shapes kept exact through the realization, a wide shape through the fills, the
proof and the cuts, refused at every `_core` call and at the drawn message, and
leaving it to the port's swap, which needs it settled first; and, where the
proof reads a net's merged metal as the decks do (the crate `proofs`, by the
crate `cornered`), a layer's least width or space past the 32 bits in which
KLayout takes a distance, or a rectangle grown by the larger of them, and by a
nm at least, past the 32 bits in which it takes a coordinate. KLayout, which the
DRC decks run, and GDSII take 32 bits, so a layout past them can't be written or
checked; and within a check's reach of them KLayout's checks answer wrongly,
raise or don't return (a space check reaches by its space, a width check by up
to its width), which is why the boundary includes the rules' reach. It stays
after the port's swap, where the crate `cornered` answers in 64 bits. And the
arrays' rule's closing (the crate `raster`'s `closing`), a raster whose squares
follow the arrays' reach against the grid that the cuts share, not their count,
holds at most 10^9 of them (`MOST_SQUARES`), refused past them before the raster
is built (`held`); a negative half-reach is refused before its dimensions are
counted, as negative dimensions count no raster squares. The limit bounds memory
and square counts: about 233 times the most that the full recording's requests
ask for, 2,072 by 2,072 squares of 5 nm where the soundness test reads a
drawing's cuts (the lowering's own reading asks for 1,226 by 684 at the most).
And a drawing's objective's level past the 64 bits in which its message holds
it, its wire length, its bounded edges' reach or its rows' span, each exact
until then, is refused where the drawing reports it (the crate `assembly`'s
`held_nm`), after its realization, so that it changes the words of no request
that the realization refuses; and so a gap between rows or between frames that
it reports, after its check of single cuts, in the words of a decision's refusal
of its gaps (the crate `row_places`' `gaps_taken`), and the statement that it
reports of a gap between rows where the first request states none, the gap
pinned where the first request stands its rows, which refuses a drawing whose
own gap fits where the first request stood those rows past 64 bits apart; no
block's layout comes near either. A drawing request's gap between two rows takes
the statement of its first request's gap between the same two rows, and is
refused where its first request doesn't stand them neighbours in a frame, as
rows placed again in other frames than the first request's would, whose gap no
statement of the layout's gives. So a program in another language, Rust through
buffa, reads and writes the requests and the results with no value that only one
side holds; the conversions' tests take a hand-written drawing request to the
same bytes in both languages while Python's encoded the requests, every Stick
case's first request while Python's decoded them, and every block's while
layouts of Python's lowered (framework_tests/lowering_messages_test.py, which
went with the last picture, proposals/done/stick_blocks.md, step 7); now the
hand-written requests through the crate `messages` (values/messages_tests.rs),
every Stick case's statements (stick/cases' messages_test), and drawings of
every field, a failed lowering's room, and rooms, conflicts and failures of
every kind (results_messages_test). The restrictions above that a request's
encoding makes, of a whole number past 64 bits, a str that doesn't encode to
UTF-8, a word or a Python type that contradicts its field's annotation and a
shape's source that cell.proto doesn't know, were the Python caller's side's,
whose encoding of the requests (messages.py's) is gone: the drawing program
encodes them in Rust (draw/lowering_request.rs). *Rejected:* proto maps (their
order isn't defined, and the errors read it); a set in the order that Python
iterates it (a hash's order, so bytes that differ from run to run); an empty
message read as None (none of the objects, or an empty selection, would come
back as None); an edge enum of the lowering's own (the port's edge is the
schematic's, which circuit.proto holds); the offsets by the lowering's
variables, which the drawing request read back by building each row's and
frame's key (a message of the lowering's names, which a reader in another
language would build as the lowering does); one field of the rows' and the
frames' offsets by name (a row and a frame may share a name, as
request_testing's `frames_rows`' do, and each would take the other's offset); an
offset of a row or a frame that the rows don't hold taken, as a chosen option of
no choice is (the drawing would pass over part of its decision without a word);
an option read with `int()`'s grammar (Unicode's decimal digits, its whitespace,
signs and underscores, which a Rust decoder would have to copy, for names that
the lowering never writes); the rail's height past 64 bits, and a shape moved
with its row past them, as known differences, the Rust panicking where the
Python went on (a request that decodes would fail in one program alone); the 32
bits of the decks' coordinates alone, without the checks' reach (KLayout answers
wrongly or never within it); the width as an i128 through the graph's crates
(graph.proto's width is 64 bits, and every crate that reads a segment would
carry the wider one for a rail that no layout has); such a value carried in 128
bits through the Constraints and the metric (the solver takes 64 bits, so it
could only fault there or be dropped as a constant), and a fault in both (a
bug's exit on a request that decodes); an exact condition for a via's pads (it
would copy `devices::primitives::via`'s sums, which change with it); a grid that
isn't positive refused at each first division by it and at `least_length`'s
loop, where one below 0 grew a run's length for ever (exact, but at 26 or more
sites in each program, across the port's steps 4 to 8); a raster whose size
doesn't depend on the reach (it removes the limit but changes the closing's
algorithm, better done in the Rust after the swap); no limit on the raster (a
reach large against the grid fails without a result where the request decodes,
an unplanned error on accepted input); the ways of the vias' cuts by via and the
orders taken as fields of their own beside the choices' values (two records of
one value, which their readers could take apart, as a via's way that its room's
contradicts); and a room's mode of one way read as a statement's (a drawing
request's decision of one option, which no statement gives, would go unpinned,
and stated back draw another way).

**No recording of the lowering's requests is kept, and none is checked in.**
Step 17 of layout_in_rust.md held the routing's cases that moved to Rust byte
for byte to recordings of their Python tests' requests, made on demand outside
the source tree at the caller's side's call of the program (routing/lowered.py's
`result_of`): each case's entry the requests that its lowerings made, in their
order, each a whole `LoweringRequest`, a drawing request holding its first
request again and a room's request its failed one. Once every case had moved, it
deleted the recorders, the recording's format and the parity gates that read
them. The drawing program hands the lowering its own requests, which no recorder
reads, and the program's paths are held by reasoned tests on small, readable
inputs, which say what each result must hold and why
(proposals/done/lowering_in_rust.md, Decided 07). *Rejected:* a curated corpus
of recordings checked in, which held the Python library to its binary during the
port and went with them (its requests are recordings of tests whose reasoning
lives in their source, and neither they nor their results make a diff that a
reader can explain); a recorder kept after the port (nothing checked in would
read what it recorded); the results checked in beside the requests (a golden
file of every result, which each change that moves one would update).

**A lowering's failure holds as records what its passes composed as words, and
`failures.py` renders them; the texts that the failure carries from where they
were made stay text.** As records:

- a constraint error's kind, the constraint's reason where it has no conflict,
  its lead and a client's notes;
- what the proof lacks between two shapes (`Corner`, `Unfilled`, `Unseparated`),
  and how many more pairs lack one; and where the first pair's objects are a
  pair whose every relation the differences ruled out before the solve, that
  pair, each relation with the rows that rule it out, a conflict of its own
  (`Unproven.ruled_out`), which failures.py says in place of the advice to add
  an order, each conflict's own `describe` led by its relation, after "no order
  can keep them apart: every relation contradicts the differences:" where each
  relation names the lacking shapes' layer alone (or, of shapes on two layers,
  every layer), and else after "no relation keeps them apart on all the layers
  that it names together: each contradicts the differences there:", with the
  advice to state an order of the shapes' layer alone, which they don't rule out
  ("Every layout completes its orders in the lowering's solve, ...");
- why a room's gaps couldn't be determined or the room found;
- a work limit's pass, the level or the query whose solve met a solve's limit,
  the limit that it met at its value, and what each kind of the metric's calls
  of CP-SAT spent (lowering.proto's `WorkLimit`, `Pass` and `Spent`; "Budget the
  metric solve's work in CP-SAT's deterministic time and its conflicts, ..."),
  and, where the pass's solve or its proof met it, what the pass left its solve
  to choose (`OpenChoices`).

A conflict's description and a room's are their own `describe`, of their fields.
A client names the graph's things in a failure's words by a `locate` of its own,
and adds notes after them, of the same class with the same records, which the
lowering's message then refuses as the client's (`messages.failure_of`), as
Stick's `located` places every failure that names the graph's things ("What
fails in a diagram is reported at the diagram's places, ..."). So these words
are the caller's side's: the drawing program writes them of the records
(draw/failure_words.rs), and failures.py of a failure decoded in Python, while
the lowering's program writes the records and none of their words
([proposals/done/lowering_in_rust.md](../../proposals/done/lowering_in_rust.md),
"What moves"). A failure's message (lowering.proto's `Failure`) holds these
records, by their fields, and what stays text with its kind, so that the failure
raised again from it, of the class that the lowering raised, renders the same
words.

What stays text, and why:

- **A conflict row's reason.** It is composed where its constraint is made, in
  hundreds of places, and a port composes it where it makes the same constraint.
- **The lowering's refusals of a request.** Each keeps its raise's text, among
  them the texts that the statements' checks (the crate `statements`) and the
  realization compose and the lowering passes through. No caller parses them,
  and the tests that reach them hold their words. A width naming a layer on a
  descriptor with no metals is a request refusal at the layers' check, and a row
  whose summed coefficient can't be held in 64 bits one where the row is made;
  each, as every refusal, ends a room's builds and searches too ("A room's
  search and its builds go on only past a conflict of the constraints, ..."). A
  drawing request's chosen order of other than two items is one where the draw
  pass reports it as a two-item statement; room queries never report chosen
  statements. Internal invariants name the missing value or bound in the
  lowering's own terms; a decoded request that can violate one is refused there
  instead. An exception class in a panic cannot make that failure a result, and
  calling a request's error a bug loses its refusal at the process boundary.
- **A conflict's `stopped`.** It is one of three constant phrases, set where the
  narrowing stops: the budget's, the work limit's and the conflict limit's.
- **The faults' texts.** They are composed at their raises, of values that the
  failure doesn't keep, and a reader needs no more of them than whether they are
  a fault, not the request's, which their class says: a fault of the solver's or
  of the lowering's own is a `Fault`, as an objective's term of a variable that
  the metric doesn't hold ("What of the native rows' names and frames the solve
  can't hold ..."), a refusal of the request a `LayoutError`, and a failure's
  message gives which (`Refused`'s kind).

A work limit is a record because what it holds is what its readers act on: a
designer states the choices of the pass whose calls spent the work, a tool
raises the limit that it met, and Stick's draw report tells the budget from a
solve's limit. Its limit is the oneof of the three, each in the type in which
`Limits` holds it, as a solve's conflict limit, a whole number to 2^63 - 1, is
none that a double holds, and its words name the limit that it met, of the
three, at its value. `out_of_budget`, which the limit gives, stays beside it for
the readers that tell the two apart by it, and the way back refuses one that the
limit gainsays; the limit picks the class that the failure is raised again of,
an `OutOfBudget` for the budget. A metric's trace holds a work limit by its
kind, its message empty as a conflict's is, its calls' work in the native calls'
events.

Where the pass's solve (`decide`'s and the solve's calls) or its proof met the
limit, the pass names what it left its solve to choose, so that a designer, or
Stick's view, which points at elements, can tell which choices made the solve
too large: counted from what the pass holds, with no search of its own, as
`assembly` wraps the metric's failure there (`Error::Limited`). It holds the
choices of vias' cuts that the solve keeps more than one option of, by name, and
how many the heuristic mode narrowed; the pairs whose order the solve chooses,
but those that a stated order holds at its side, each by its two items and how
many relations it had, in the graph's order of the items that name it, and
grouped by the IR's kinds of their items, a node by its kind, a segment, or an
object by its role in its row, never a client's syntax, a group of two kinds
unordered, which a message names once, the most pairs first; the gaps between
rows and between frames that the solve widens; and the solve's own choices by
what each chooses, which the caller of `Constraints::one_of`, or of rows of the
solve's own that hold a choice, names (`Chooses`, `row_choices`): the pads'
sides; the frame clearances, the sides on which two frames' shapes stand apart
and a pinned gap's larger of the stated gap and the rules'; the places by a
matched group's gates, a side of a gate kept off or, under equal coverage, a
place over the gates; and the latch-up steps, one for each choice of a step,
which several rows may share. These keep the solve's binaries as the others do.
The proof's names what the pass left before `settle` dropped its choices. Every
name is the graph's, so that a client maps them to its own elements through its
index, and a client groups the pairs by its own statements through its
provenance. The words (`failures.left_open`) say each kind's count, the three
largest groups of pairs by their kinds and the others' together, after what to
state to shrink the solve (`failures.shrinks`: a via's cuts and a gap, the
heuristic mode, subcells and an order, by the pass; "Budget the metric solve's
work in CP-SAT's deterministic time and its conflicts, ..."); the record holds
every pair. A limit that something other than a pass's solve or proof met, as a
room's search of its gaps, names none, which the pass's choices don't size.

*Rejected:* each refusal a template of a table (some 700 lines to give structure
to text that no caller parses); the words composed where the failures are
raised, as before (a port would have to find each composition and reproduce it
in place); a work limit's words composed by the lowering beside its record (two
renderings of the limit's value and the calls' work, in two languages, which
could disagree), or alone, longer (a reader would parse the work out of them);
its limit one double (it can't tell a solve's work limit from its conflict
limit, nor hold a conflict limit past 2^53), or the whole `Limits` with which of
the three it met (a copy of the result's `limits`, which the failure raised
again names already, `limits_of`); what a pass left open counted alone, without
its rooms' and its pairs' names (a client could point at no element), or as
words alone (a reader would parse them); its pairs grouped by a client's syntax,
its tracks, straps and rails (the IR's record would hold one client's names,
which another's statements don't make); counted where the failure is read, after
`settle` (a proof's would name none of the solve's own choices); a search of
which choices to state (it would spend more work where the work ran out).

**The lowering's input, the IR and the statements, and its definition of
optimality are a stable contract with the blocks, which changes only by a
decision.** Of the layouts that the IR and a block's statements allow, the
lowering draws the best by its objective ("The lowering's objective is
lexicographic: ..."), and it models no spec: a block states what its specs need,
by the statements that lowering.md lists for every kind of open choice ("The
lowering's choices and their statements"), with each kind's default and the
statement that pins it. The contract is complete in that every discrete choice
can be stated exactly: a via's room for its cuts and its axis, an order, a pad's
side, by `side` ("A pad's side is stated by `side`, ..."), a gap's mode; a via's
group follows from the IR by a fixed rule, which a statement of its room takes
it out of ("A via's group follows from the IR by a fixed rule, ..."). Which
choices are open is the IR's, and pinning a choice keeps the rest: a statement
that gives a whole choice the value that the solve chose keeps every group and
every other choice as they were, so that the solve takes the same values for
them and draws the same cell, with any of them pinned or all
(proposals/done/lowering.md, "The lockfile", the invariant). A whole choice is a
group's room, stated for every via of the group that no other statement names,
by `two_cuts` along the axis that the solve chose, or by `single_cuts` at all of
them where it chose one cut's room; an order, by `order`; a pad's side that the
solve chose, by `side`, of the via's pads on the layer and the item's shape; or
a gap, pinned at the value that the solve gave it. The orders that a client
leaves open are found with every via's pads, and every bound before the solve,
read from all its rooms, whether a statement gives its room or not, so that
pinning a room frees no two shapes of an order that they took with it open; and
without the orders that statements give, each held at its stated side among
them, its other relation barred from the solve, where the pair's relation names
the layers that it names, else stated on its own after them, as an order of no
pair of the client's is, and in the decide pass as one of a pair whose every
relation the differences rule out, each relation keeping the two apart on every
layer that they share, where a statement may name fewer: the solve holds it as
the drawing does, and the first request fails on it, naming it among the
constraints that can't all hold, only where it can't hold (`held_open`), so that
pinning an order proves no pair apart that the solve takes an order for open.
They are found in the discovery problem, which the arrays' rule's selection
reads too ("Where the lowering's cuts make a cluster ..."), and which no
statement of a choice changes: the relations that the IR, the placement and the
PDK give before the solve, the graph's own orders among them but those that
`order` statements give; each via's pads bounded by all its rooms, whatever
statements give them; each gap between two rows, of a stack or of a frame, at
least the least that placement gives it with no statement, the gap at which
`place_rows` places the two rows with every gap `auto` (the rules between the
rows' own shapes and a well's space from the last well below, which the PDK
gives), each transistor row within its taps' latch-up distance as every step of
its limit holds it, measured at the rows placed with every gap at that least
(decisions/rows.md, "As a lowering spreads the rows, ..."), and the gaps that
the diagram's symmetry statements hold equal; the frames' heights free, each
frame's aligned row level with the first frame's, and every two frames'
envelopes at least 0 apart, the rules between their shapes, the solve's choices,
bounding no difference there; and the arrays' gaps between the vias that the
selection holds, which is the selection's result, so that it reads the problem
without them. The bounds that statements give, a gap's stated least or its
pinned value, the larger bound of a pinned gap between frames, a room's, an
order's and a side's, join the solve only after the discovery, as each
transistor row's step of its latch-up limit does, a choice of the solve's: so
pinning any gap at its solved value, or stating `at_least` at it, a room as the
solve chose it, an order as it took it or a side as it chose it, leaves the
problem identical, and with it the orders' candidates and the arrays' selection.
The minima that the PDK gives, placement's with no statement, are the problem's;
the bounds that statements give, the solve's alone. Whether a shape crosses a
matched gate under a statement of equal coverage, the solve placing it along the
gates, or keeps off it (`kept_off`) is read in the discovery problem too,
without the arrays' gaps, as the arrays' selection reads it, before the bounds
that gap statements give, so that no statement changes it: a crossing that only
pinned gaps prove is kept off, as the discovery's gaps, at least the PDK's
minima, leave its overlap with the gates open. No block has one, as the folded
cascode, the one block with equal coverage, has free gaps; before step 5's code
MR of proposals/done/lowering.md, `same_metal_test`'s columns, whose ends stood
at pins at absolute places over rows whose every gap was pinned, crossed so, and
since then they run between pins of the rows, which move with them. In step 5's
code, each gap of `frame_cases.py`'s TOP, WIDE and LEVEL, between rows and
between frames, on both PDKs, and of the capacitors fixtures' stacks, pinned
alone at its derived value, draws the same cell by the same orders, and with
every gap stated, pinned or at least its value, each picture fixture draws the
same cell, its orders' candidates and its arrays' selection the same
(`choices_alone_test`, `derived_gaps_test`); in its probe, which found the
orders with the pinned gaps held, two gaps of each of the three took other
orders, and with every gap stated four of the frames fixtures drew other cells.
Ledare's cases on Stick are held so now: stick/cases' `derived_gaps_test` draws
each whose rows leave a gap to the lowering again with what it derived stated,
and its `choices_alone_test` some of them with each whole choice stated alone. A
first form of the one solve stated an order as a relation before the open orders
were found: of the 603 orders that Ledare's frames and crossings fixtures took
(but two_quads), 325, each stated alone, drew another cell, the crossings latch
on sky130A 70 nm lower without two orders that the stated one proved needless.
Statements that change the problem are outside the guarantee: `single_cuts`
naming part of a group, which takes those vias out of it, so that the rest
choose apart by the group rule ("A via's group follows from the IR by a fixed
rule, ..."); `cut_choices("heuristic")`, which narrows each group's rooms (the
heuristic's rule, "The lowering's objective is lexicographic: ..."), a narrowing
rather than a value; and the waiver of a group's keep-off
(`allow_unrelated_conductors`), which drops a constraint. The lowering's decide
pass so takes each choice's every room, those that a statement or the mode
leaves out barred from its solve alone (`every_way`). The draw pass reads none
of the bounds again that the decide pass read before its solve, a landing's by
native metal in its lane and a via's rooms of its end pads, which bound the
orders' distances: its choices keep one option each, as statements of their
rooms would, and its proofs read the rows pinned with the decided orders stated,
so that it would read some looser; it holds the decide pass's, at the options
that it took ("The lowering is a pure function ..."), so that a drawing frees
nothing that its decision held, as pinning a room frees no order. The pads that
a room brings near another shape, with the sides that each may take, are found
in the discovery problem too, with every via's pads at all its rooms, whatever
statements give them, before the bounds that statements give, which bar a side
in the solve alone; the decide pass breaks their ties after the gaps', and the
draw pass holds the sides that it took, choosing none ("A pad's side is stated
by `side`, ..."). A first form of the one solve bounded a stated room's pads by
that room alone: the folded cascode then drew 3748.5 rather than 3752.8 µm² with
its rooms stated as its solve chose them, without 50 of the 94 orders that its
solve took; one that bounded the pads by all rooms but read a run's least length
from the stated room took fewer orders at five of Ledare's frames fixtures.
Where several choices' pads meet, a bound reads the pads that their options
draw, never one option's or a baseline's, as no way's pads need hold another's,
where minimum area pads one cut's (gf180mcuD's unlanded m2 pad is 520 by 280 nm
at one cut, 380 by 800 at two along y): a cell's edge or a pin's window, a max
or a min of the pads, by each choice's pads alone under each of its options, a
row each that holds where it is taken; a run's two ends, whose least length the
pads at both set together, an access's envelope, whose lane is the union of its
pads', and a rail's pin that centres the vias that land on it, by each
combination of the options of the choices that meet there, a joint option whose
rows hold where each takes its option (`site_picks`, `joint_rows`). Before the
solve, a cell's edge, a pin's window and a run's length hold as far as the least
that any way reaches, read by the groups that the vias form without statements,
each group's vias at one way alike (`free_groups`): an edge or a window, a max
or a min of the pads, by each group alone, the groups being independent; a run's
ends and a rail's pin, which couple them, by each combination of the groups'
ways (`free_picks`). So a group that `single_cuts` names whole, a choice a via
in the solve, reads as it does open: what the lowering reads before the solve
doesn't depend on statements, which bar options in the solve alone. An envelope
reads the ways that statements keep: its unstated vias are one group whichever
of them a statement names, the group rule joining them over a stated one
(`coupled_groups`), and each stated one keeps one way, so that other choices
meet there only through the vias at the access's pin. Under today's construction
an access reads at most 27 combinations and a run's ends 81; past 81 the
lowering refuses the site, naming each choice's vias, or before the solve each
group's, and the ways that it reads, with the remedy: statements of rooms where
they keep fewer ways, else fewer vias' pads there. A form that read the other
choices at their one cut bounded a cell's edge 260 nm past two such pads at y
where they reach 190, and one that read a run between a group's vias, stated at
one cut, from their first option held it 5 nm long where minimum area needs 140;
one that read every combination at every site grew as 3 to the power of the
choices, twelve vias of an envelope stated at one cut 531,441 at each access,
and one that read an edge's least by each combination of the groups' ways
refused five groups at a node, whose least is each group's. The coordinates are
the solve's to derive under the objective, bounded by statements (`spacing`,
`width`, `least_spaces`, `at_least`, `same_metal`, ...) and never stated as
values: where a shape stands beside a matched group's gates under a statement of
the same metal is such a coordinate, which the statement and the keep-off bound.
A gap between rows is a relative dimension of the placement, not a coordinate,
so a pinned gap states a dimension as `width(nets, nm)` states a wire's; a
lockfile holds no dimension, either (proposals/done/lowering.md, "Not chosen").
Four rules restrict the set, written down so, which no statement changes: the
vias of a group choose alike; between frames side by side, an implant's edge
that meets its neighbour's halfway between two rows stands, for the rule between
the frames' shapes, at the farther row's place ("Frames side by side are placed
in the one solve, ..."); and where cuts of different vias can form a cluster
that the PDK's decks would read as an array with a space under the array's,
which the cluster rule selects in the discovery problem, so that no statement
changes which vias it holds, two of its vias that each keep the array's space
among their own cuts stand at least that space apart, one array at its space,
which the decks accept, and any other two a grid step past the reach, which the
decks read apart, as the lowering never repacks separate vias' cuts into one
array ("Where the lowering's cuts make a cluster ..."); and a transistor row's
latch-up distance is read at the rows placed with every gap at its least, the
tap rows that hold it at each step of its limit those that hold it there, so
that no statement changes them, though a pinned gap may stand such a tap row
further from the row than the other, and each step's space from an n-well asked
of every piece of n-type diffusion within the rule's reach there, more than the
rules ask where the rows stand further apart (decisions/rows.md, "As a lowering
spreads the rows, ..."). An intent that the block states is input too, which the
lowering honours: a matched group that asks for no unrelated conductors has
other nets' routing kept off its members' gates. Where a change to the
lowering's choices hurts a block, the block states the choice that it needs, and
the block is edited; the lowering doesn't change for one block, and a change to
the contract is a decision here, which lists the blocks whose layouts it moves.
The objective is a proxy for what a block cares about, as a choice that barely
moves the area can matter electrically (proposals/done/lowering.md, "Open
choices"), so any change in how the lowering chooses hurts some block, and the
refactor of proposals/done/lowering.md began because it was unclear which side
owned that: in its step 3, the StrongARM's matched gates on gf180mcuD, the
mirror bank's coupling on sky130A, the buffer's join at a second stage 4.3 times
the first and the power switch's least-width cuts regressed, each through a
choice that ignored what the block needed, and its probe mended each with a
statement of the block's or with the intent that the block states. Today's code
follows the contract but for the realization's cuts beyond a room of two, which
it draws none of ("The lowering's objective is lexicographic: ..." says why),
the orders' completion's statements until step 10's later MRs of
proposals/done/lowering.md: no client states a pair's relations or the one that
it prefers, as the entries that state them say ("Every layout completes its
orders in the lowering's solve, ..."). The decision's orders, and so a drawing's
(`Routed.choices`' orders), report every statement that the decide pass holds on
its own, one of a pair whose every relation the differences rule out among them.
A lowering that drew where the decide pass left such a statement out still
draws: its drawing held the statement at its decision, so that the drawing's
point solves the decide pass's problem with the statement held, and its cell
moves only where holding the statement moves the solve's optimum. None of the 59
block layouts moved, their orders among them; two vias on gf180mcuD stated p
below q on m2 and p left of q on m3, whose pins' squares leave the pair's
relations on every layer no room, draw, each statement holding on its layer and
their drawing's orders reporting the two (passes_tests'
`a_statement_on_fewer_layers_than_a_pairs_ruled_out_...`). *Rejected:* a
lowering that models specs (coupling, matching and joins aren't linear geometry,
and each term would move every block that it doesn't help); an objective that
changes with each block's needs (each change would move every other block, and
no block could rely on what it states); a restriction of the set for the solve's
cost that the contract doesn't write down; each of a row's holds, by either tap
row alone or by both together, an option of the solve's (no bound would be the
discovery's where either tap row could hold a row alone, as their reaches span
no two rows in common; held at the least placement, none of the 59 layouts that
proposals/done/lowering.md profiles refuses); the decide pass dropping a stated
order whose pair's every relation its differences rule out, as those relations
drop (where the statement can't hold, the first request decided and the drawing
request failed on it, a request later, as on sky130A room_test.py's two tap rows
did; where it can, as on fewer layers than the relations, the solve placed the
rows without a statement that the drawing holds, and the drawing's orders left
it out); holding it only where its own differences are ruled out (the solve
would place the rows without a statement that it can hold, which the drawing
then holds where they stand or fails on); holding it in the solve but leaving it
out of the decision's orders (a drawing's orders would leave out a statement
that its solve held, where they report every other one held on its own, and
`derived_gaps` pins them as the solve took them); the single-cut pass stating it
too (a pass that decides nothing holds by nothing every stated order whose pair
it leaves open, and the decide pass holds it in the same request).

**The lowering's objective is lexicographic: the fewest connections by one cut,
then the fewest line ends at the vias' rooms, then, where a passive row's bound
beyond its neighbour is given, the rows between its two rows as near each other
as they stand, the outermost bound's first, then the least lengths, K = 100
times the cell's box's height and width with the wire length, then the least
reach of the cell's bounded edges, then the fewest choices other than their
preferred options, then the graph's order.** Each term counts only among the
optima of those before it, and each is defined here, not by the code that
computes it:

- *Connections by one cut.* The connections that the vias' rooms make by one
  cut, counted. A connection is two pieces, one on each layer either side of a
  cut layer, joined by the cuts between them. A piece is one net's conductor on
  one layer: a connected component, by net and layer, of the IR's conductors and
  of each placed object's own conductors as that object places them (a native
  row's, a placed child's, a shape drawn before the routing), joined where the
  IR joins them: the wires that meet at a point, a via's pads at its point, an
  access's escape from its pin to its landing, a via's pad on the track that it
  lands on, and a pin to the placed object's conductor that its window binds it
  to. A placed object's metal moves rigidly with it, so that what touches within
  it touches wherever the solve places it; what touches only as the solve places
  objects, the pads of separate vias, separately placed objects that come to
  touch, and the realization's fills and cuts, joins no pieces here, as each
  only adds joins in the drawn layout, which the check below allows. A
  connection is by one cut where one via joins it and that via's room is one
  cut's; those that a via makes whose room a statement gives (`single_cuts`),
  which the block accepts, don't count. What the lowering chooses, and a block
  states, is a via's room for its cuts, one for the via across its stack: one
  cut's, or two side by side along x or along y, its pads sized to hold them at
  each layer of its stack where no other via joins the same two pieces. The cuts
  drawn are a realization after the solve, as many as fit in the shapes that its
  pads and the existing metal leave (`contact_cuts`), and count for nothing
  here, so that the objective depends on no realization, as no realization is a
  choice; the redundant cuts' check still reads the drawn layout (signoff.md,
  "The redundant cuts hold every connection to two cuts ..."). The lowering
  checks its result one way: every connection that the drawn layout makes by one
  cut, among those that hold a cut that this lowering draws, matched to its via
  by the cut's owner and its cut layer, is one that its solve counted, but those
  at vias whose one cut's room a statement gives (`single_cuts`), which the
  block accepts; where one isn't, it refuses the result as its own fault, never
  drawing another optimum (`check_single_cuts`). A connection that it counted
  and that the drawing joins by more, by the realization's cuts or by shapes of
  one net that come to touch, is allowed, as cuts beyond a via's room are at any
  via. Connections that the snapshot already holds, as a cut that the layout
  draws directly, are the sign-off's redundant cuts check's alone. Today's
  realization draws no cut beyond a room of two: filling around those rooms too
  added 605 via1 cuts at five of the 59 layouts and took none away, DRC, LVS and
  the symmetry tests holding, but it gave some of the current DAC's matched vias
  more cuts than their partners, so that the end pads, which a matched group's
  cuts take alike or not at all (layout library, "A finished cell draws G13's
  wider metal lines ..."), left 26 of its cuts on gf180mcuD without the pad that
  DMF.5 asks for, where none went without. When it comes, the fill must keep the
  arrays' rule's selection, which reads each via's cuts before the solve ("Where
  the lowering's cuts make a cluster ..."): a via that it fills to a block of
  two by two cuts or more could join a cluster that the rule doesn't hold, which
  the drawn cuts' check refuses; or the rule must read each via at its pads'
  capacity.
- *Line ends.* Where the PDK asks for end pads at a via's cuts (its end-pad
  guideline's layers, `Tech::end_pad_layers`), the cuts of a room of two that
  stand across the line that the via lands on, counted: two cuts across a narrow
  line make it a short line that ends at each cut, each end one that the
  guideline asks a pad for, which the two pads' own corner and the shapes beside
  the line rarely leave room for, where two along it continue it and end it at
  most once. The line's direction is the IR's, by the first via of the via's
  group in the graph's order and its lowest cut, the first of these that
  applies: an access's landing, along its escape, so along y; a via at a pin
  whose window is on the cut's layers, along the window's longer side, along x
  where it is square; a via on a track, along the track; along the wires that
  meet the via on the cut's lower layer, where there are some and they all run
  one way; the same on its upper layer; else the lower layer's usual direction,
  along x for the second, fourth and every even metal of the PDK's metal stack
  (`Tech.metals`, counted from its first, bottom up), along y for the first,
  third and every odd one, and for a layer that isn't in it. A room of one cut,
  or of two along the line, counts nothing, and a group counts each of its vias'
  cuts. On a PDK that asks for no end pads at a via's cuts, no room counts. The
  heuristic mode (`cut_choices("heuristic")`) narrows each group's rooms to one
  cut's and two along one axis, by this rule alone: the line's direction where
  the PDK asks for end pads at its cuts, else the axis that its vias' wires all
  run along (*Choices other than their preferred options*), else x; a narrowing
  of the set, which pins no choice.
- *The rows between a passive row's bound.* Where the rows' placement gives a
  passive row's bound beyond its neighbour (placed.proto's `Rows.beyond`) that
  the gaps' floors don't hold, the offset of the row below each such bound's
  upper row less that of the row above its lower row, where two rows or more
  stand between, a level each, the outermost bound's first; the single-cut pass
  keeps them after the rows' span. The bound's slack so stands in the passive
  rows' own gaps, beyond what the rows between need ("A passive row's bound
  beyond its neighbour is the lowering's, ..."). Without such a bound there is
  none, and every other solve is as it was. The drawing reports each where it
  drew (`Objective.rows_between`).
- *The lengths.* In nm, one level:
  `K × (the box's height + its width) + the wire length`, K = 100, which says
  how many nm of wire a nm of the cell's edge is worth, stated here and once in
  the code (constraints.rs's `LENGTHS_K`). The box is the cell's edges as the
  lowering holds them (`$box.<side>`, graph_rows.rs's `edges`): at or beyond
  every node's pads, by each option of its vias' rooms, and every shape drawn
  before the routing, of any layer, wells included, each moving with its native
  row or frame as the edges that a boundary reaches move ("Frames side by side
  are placed in the one solve, ..."), and at or beyond each edge that a boundary
  reaches, with no margin of its own where the cell abuts, as those edges hold
  it. Every pass but the single-cut pass builds it: a decide pass's solve pulls
  it in, and the drawing request checks the decided point's box against its rows
  on the rows as placed again, as it checks every coordinate, a box that a row
  breaks the lowering's fault, so that the box that a drawing reports is one
  that holds what it drew. A gap between rows grows only where each nm of it
  buys K nm of wire, and a cell takes a nm of width or height only for K of
  wire, either way: what the solve once read as the rows' span, the rows' height
  alone, misses the cell's width and its height past the rows. With frames side
  by side, the frames' floor, which only the frames' span held from below,
  stands at least at the box's bottom. The single-cut pass, which chooses
  nothing that a later pass reads ("The lowering's input, the IR and the
  statements, ..."), keeps the rows' span before the wire length, as its rows
  give the rooms' targets: the height from the bottom of the lowest native row
  to the top of the highest, for one stack the top row's offset, and with frames
  side by side their height and then their width.
- *The wire length.* In nm, the sum of: each segment's length, the distance
  between its ends along it, but for a segment that ends at a boundary, whose
  length the cell's edge sets, or at a reaching end, whose length its
  counterparts set; for each side of the cell that a boundary reaches, that
  edge's coordinate signed outward (the top's and the right's as they are, the
  bottom's and the left's negated); and for each pair of points that a
  correspondence pairs where either is a reaching end, once a pair and a
  correspondence, their distance along the reaching end's segment, the first's
  where both are. No width, pad or fill counts.
- *The cell's bounded edges.* For each side that a boundary reaches, its edge's
  coordinate signed outward, summed: how far those edges stand out, not the
  cell's area, which breaks a tie of the wire length towards the smaller cell
  (as a via's escape against its pin where the pin's minimum area sets the
  edge). Without a boundary the term is empty.
- *Choices other than their preferred options.* Each open choice counts 1 where
  it takes another option than its preferred one, a choice and its images under
  the graph's correspondences counting once: a group of vias choosing together
  where its room isn't two cuts along the axis that its vias' wires run along,
  where they all run along one (where they run along both or none, no room
  counts); and an order that the completion takes between two objects for which
  a client states the relation that it prefers, where the order takes another, a
  preference holding for its pair's images, each by its sense under the
  transform ("Every layout completes its orders in the lowering's solve, ...").
  A stick diagram or a script prefers no relation, so its orders count nothing
  here, and the graph's order alone takes among the relations that the terms
  before find equally good. Today's code differs until step 10's later MRs: no
  client states a preferred relation.
- *The graph's order.* What the terms before leave open is broken in turn, each
  as low as it can be, by a key that names only the IR's objects and the
  layout's placement, never a name's spelling or the order in which code makes
  shapes, so that renaming or relabelling leaves the layout as it is. The key
  covers the solve's variables alone: what the lowering realizes after the solve
  (fills, cuts beyond a via's room, notch fills) is a function of the solved
  geometry, which no order of making shapes changes ("The lowering fills the gap
  between two shapes of one net ..."), and takes no part in it. A graph object's
  place is its place in the graph's lists, its nodes and then its segments, each
  in the order in which the design adds them. A native object comes after every
  graph object, as the placement is the input below the routing that the graph's
  order ranks: its native row's place among the layout's rows from the top, then
  its role, in this order: the row's bound, its rail, a box of one net's metal,
  a contact's support; then its rectangle in its row's own frame, by x0, y0, x1
  and y1, and, for two of one rectangle, its net's place in the schematic's
  nets; an object that no native row holds comes after the rows', by its role
  (another role after these), its rectangle in the layout's frame and its net's
  place. A routing shape is its owner and its role, a node's pads by layer (a
  via's from the bottom of its stack up; a pin's, a junction's or a boundary's
  on its layer), then a segment's wire. A shape drawn before the routing is
  keyed by its holder, the smallest native object that stands for its layer and
  whose rectangle contains it, by area, the first by the native objects' key
  among those as small; then by its own layer, in the PDK's order of layers, its
  rectangle in its holder's frame (its row's, else the layout's), by x0, y0, x1
  and y1, and its net's place in the schematic's nets, a shape or an object of
  no net after every net's. A shape that no such object holds comes after every
  held one, by its layer, its rectangle in the layout's frame and its net's
  place. Two shapes alike in all of these are one shape, keyed once. First the
  open choices, by kind (a via's room, an order; a later kind after these, as
  its decision states), then by members: a group's vias by place; an order's two
  items by place, a native object among them by its key. Each takes the first
  option of its kind's list that the terms before allow: a via's room, two cuts
  along x, along y, one cut; an order, the relation that its client prefers
  where it states one, then by line before left to right, by line the earlier of
  the two items in the graph's order above the later first, left to right the
  earlier left of the later first. Then the gaps: with frames side by side,
  those between the frames from left to right, then each frame's rows' gaps,
  frame by frame from the left, each frame's from the bottom up; without frames,
  the rows' gaps from the bottom up. Then the pads' sides, by members, a pad's
  via, its pad's layer, then the shape that it keeps apart from, each taking the
  first of left, right, below and above that the terms and the ties before allow
  of the sides that the decide pass's discovery problem leaves it ("A pad's side
  is stated by `side`, ..."): the decide pass breaks them, and its decision
  carries them, which the draw pass holds, breaking none. After the orders' and
  the gaps', a side's tie leaves them the points that they were broken over, so
  that the rooms, the orders and the gaps that a layout derived, stated, take
  the same sides again, and a side stated as the solve took it changes none of
  them; before them, a stated room or a pinned gap could state or prove a side
  that the derived layout's solve left open, and that side's tie would leave the
  solve another set of points to break the orders' and the gaps' over, so that
  the rooms, the orders and the gaps that a layout derived, stated, could draw
  another layout ("A gap between native rows is pinned, ...";
  proposals/done/lowering_objective.md, Decided, 3). Then the cell's bounded
  edges, bottom, left, right, top; then the reaching ends' pulls, by their
  correspondence's place in the graph and their pair's place in it; then each
  node's x and then its y, by place ("The metric solve breaks its ties in the
  graph's order"); then the rest by name. The decide pass breaks them all, the
  coordinates' after the sides', in its one solve, so that its point is final
  and is the drawing's, which draws it, breaking none
  (proposals/done/lowering_objective.md, "The decide pass decides everything").
  A variable that the others fix, as a pad's edge that its via's point and room
  fix, isn't broken; the binaries that place a coordinate, as a latch-up step's,
  the same metal's among the regions that a statement allows, equal coverage's
  places and those of the choices of sides between frames' shapes, break no tie,
  the coordinates deciding them: tied before the coordinates, they gave the same
  coordinates in each of the 45 layouts that the proposal measured, for 2 % more
  work.

A drawing reports each level as this defines it, evaluated at what it drew
(`Drawn.objective`, proposals/done/lowering.md, step 6), not taken from a
solve's optima, so that every drawing has it, a first request's that draws among
them: the rooms' levels by one definition, of which the solve's terms are too
(`via_rows::option_levels`), each room counted, where the solve leaves out as a
constant a choice that one option alone holds, by a statement or by the
geometry, a room that a statement gives against its wires' axis and its line as
unstated, which no statement changes, and the choices not preferred once a group
that the vias form without statements, whether a statement of single cuts splits
it into choices of their own or not, so that a drawing with its rooms stated as
the solve took them reports the same levels, but the connections by one cut that
a statement of single cuts names, which the block accepts (passes_tests'
`reports`); the lengths' terms, the box's height and width, unset where the
request has no box, and the wire length, each at the drawn point, which the
drawing request checks, as it checks every coordinate; and the bounded edges'
reach at the drawn point.

A pass whose problem holds differences alone, no sum and no boundary's extent,
is solved exactly, without the metric (`Constraints::solve`,
`differences::optimum`): the wire length's least over differences, or the
lengths' where a decide pass draws its own point as nothing is open, is a linear
program whose dual is a least-cost flow, which the primal-dual method finds in
integers, a phase for each distance that the flow's paths take, each a search
and blocking flows along the edges of no slack; every point at the least holds
the differences that the flow carries tight, and every point that holds them
tight is at the least (complementary slackness), so the points at the least are
a system of differences again, whose least point, by its longest paths from the
origin, has every coordinate as low as it can be at once: the point that the
graph's order's ties, each as low as it can be in turn, give in that order or
any. It is exact in 128 bits past the metric's box, as the differences' paths
are, and calls no solver. A coordinate stands at the least where a path leads to
it from the origin along the differences and the reverses of those that the
least holds tight: one that the objective alone holds there stands where the
metric's solve stands it, as a wire's length stands a column written left of a
row, of transistors or of cells, which its order against the row and its wires
bound from the right alone, against the row (the expansion's
cells_outside_ends.stk), so that the two solves agree; one that no such path
reaches is `Unanchored`, as the metric's solve leaves it at its box's edge. The
two solves of one problem agree where its coordinates tie completely, each in
turn as low as it can be: both give the least, coordinate by coordinate, of the
wire length's optima (constraints_tests'
`where_every_coordinate_ties_both_solves_take_the_least_of_the_optima`). A
decide pass's solve breaks the ties of its rooms, orders, gaps and sides first,
and then each coordinate's, as low as it can be in the graph's order, which
among a system of differences is the least of its optima: on a 5 nm grid, with q
from 0 to 50 and p at most q - 5, the least q - p holds from (-5, 0) to (45,
50), and the decide pass takes (-5, 0), which the drawing draws, as a stub's
free end, which only its wire's length places, stands the grid from its via, at
the least of its optima, in passes_tests'
`a_point_that_only_the_wire_length_places_draws_at_the_decide_passs_point`.
Before step 4 of
[lowering_objective.md](../../proposals/done/lowering_objective.md#steps) the
decide pass broke no coordinate's tie and could keep (45, 50), which its
drawing, solving its differences again, didn't draw: the decide pass's point is
the drawing's since that step. Such a problem is the current mirrors' draw pass
but on sky130A's ratio1, whose boundary gives it an extent, and the authored
voltage dividers' decide pass, which draws, as nothing is open: those 15 of the
59 block layouts draw what the metric's solve of the same problem draws, byte
for byte, their wires 150 to 2720 nm shorter than at the differences' least
point, their cells' boxes the same, and their checks hold. Its terms are wires'
lengths, each bounded by its wire's own difference, and the box's height and
width K times, each bounded by the pads and the shapes that the box holds, so
that its least always exists; one that didn't would be the lowering's fault
(`Fault`). *Rejected:* the differences' least point, each coordinate at its
least, which minimizes an objective of no negative coefficient alone, where a
wire's length has -1 at its start, so that a via free in its window stood at the
edge farthest from its partner (passes_tests' program_wiring wire, two vias at
800 nm windows joined on m2, 2000 nm long where its least is 1460); the metric's
solve, exact within its box alone, which would answer a request whose
coordinates pass the box, which the decks' 32 bits or 64 bits refuse in its own
words, with a conflict with the box, and calls CP-SAT where integers suffice;
the metric's solve where every coordinate stands within half its box, the
differences' least point beyond (two solves of one problem, the second not at
the objective's least); a unit of flow a search (successive shortest paths),
whose searches each read the whole system, one a wire: 29 s for 16,000 wires
that each join a fixed terminal to a window, where the metric's solve takes 2.5
s and the phases 0.12 s; reading the objective only where the differences alone
anchor every coordinate, which called such a column `Unanchored`, and a run's
end at a port alone that its run's shortening places, so that whether a diagram
lowered turned on whether anything in it reached the cell's edge, which makes
the solve the metric's.

The single cuts come before the lengths, as every connection is to have two
cuts, and step 3's probe found the rooms chosen on rows placed outside the solve
keeping single cuts that only wider rows hold (the current DAC's 4 on gf180mcuD,
the folded cascode's 18 to 49). They count by the rooms, as the solve doesn't
model the realization: counted on the drawn layout, the objective depended on
how many cuts `contact_cuts` fit, and in step 3's code, with the line ends, a
neighbour's room moved the mirror bank's vss track 0.24 µm on gf180mcuD, which
left a landing's fill no places, one cut where the single-cut pass's drawing had
17, and the final check refused the result. The line ends come right after them,
as the end pads are a rule of the PDKs' guidelines (GF180MCU's DMF.5) for every
layout's quality, as two cuts at every connection are, never a block's spec. On
the 58 layouts of step 3's measurements that drew (the mirror bank's aside),
which the amendment MR's description gives layout by layout, 800 cuts went
without an end pad with the term there, against 928 without it and 732 with the
loops before step 3; after the rows' span 888, as the span had already taken the
room that rooms along their lines need, and after the wire length 942, as the
wire length decides almost every via's axis. Its cost is area, inside every
block's limit: on gf180mcuD the current DAC 4750 rather than 3772 µm², of its
5072, the current mirrors about 12 % larger, the double tails 9 to 16 %, the
StrongARMs and the power switch about 6 %. They stay before the lengths, though
the lowering keeps the end pads' rooms since commit f52b666f5 ("The lowering
keeps the room of the end pad ..."), as that room doesn't hold what the level
holds: on the 23 layouts on gf180mcuD, the level left out, the ends that
`finish` leaves padless go from 421 to 844 and DMF.5's findings from 396 to 828
(proposals/done/lowering_objective.md, "The ends", the user's decision of
2026-11-21); the level costs 4.0 % of the 45 layouts' area, and 14 % of the
current DAC's on gf180mcuD, which is what the pads that DMF.5 asks for cost, and
a block that would rather have the area states its rooms or `no_end_pads`. The
preferred options come after the cell, so that they decide only among layouts
that the other terms find equally good: with the orders in the solve, step 3's
probe drew the same cells and the same cuts on all 57 layouts that drew whether
the picture's drawing, which the term then counted for orders, stood there or
before the wire length, where `draw` in effect put it before step 3, keeping an
order by line unless the rows would have to widen; only the orders differed (of
the 408 that `draw` added then, 78 took the other relation with the drawing
after the cell, 54 with it before the wire length). One room a via, across its
stack: the lowering before step 3 chose a via's axis at each layer of its stack,
and in the 59 layouts' lowerings that drew, 54 of the 142 vias whose stacks it
chose at more than one layer took different axes at them, in 25 layouts, where
step 3's probe chose one a via and kept no connection by one cut beyond what
statements name on any of the 59.

The lengths are one level, a bounded trade, where the rows' span stood before
the wire length, the user's decision of 2026-11-21 on step 6's measurements
(proposals/done/lowering_objective.md, "Bounded trades" and "Step 6: the
objective, measured"). Strict order spent without bound on the span before it
read the wire: the mirror bank on sky130A, without the contact orders that its
port stated against it, took 32.8 µm more wire to stand 5 nm lower; and it saw
neither the cell's width nor its height past the rows: the voltage divider on
sky130A, without the `two_y` that its diagram states, came 400 nm wider, 10 % in
area, for 155 nm of wire. K = 100 is near the ratio of a cell's width to a
wire's, at which a nm of the cell's edge and K nm of wire cost the same area. On
the 45 block layouts that lower it moved 8, each by a trade that strict order
couldn't see, all to less area but the mirror bank's on sky130A, 0.3 % more: the
resistor preamp 1.2 µm narrower and 200 nm taller for 3.4 µm less wire, 6.3 %
less area, the inverter on gf180mcuD 7.9 % less; it lost none of them, nor any
of the 111 size variants that drew, and the mirror bank, the voltage divider and
the resistor preamp drew their stated cells without the statements that their
ports had written against strict order. The decide passes took 19 % more work,
the costliest the folded cascode's, 51.8 units, under half the budget ("Budget
the metric solve's work ..."). Its MR drew the same: the layouts of the resistor
preamp, the inverter on gf180mcuD and the buffer that places it, the double
tail, the current DAC, the mirror bank, the OTA and the fast OTA, each on
sky130A, and the StrongARM with four tracks on gf180mcuD moved, and the
procedural voltage divider on gf180mcuD, which step 6 didn't draw, 30 nm
narrower, each requalified against its unchanged spec, with 52 entries of 20 of
Ledare's fixtures' goldens and 43 of the 111 size variants that draw, none lost.
Two lengths in nm make K a number, not a unit, which is why the weighted sum
that "A gap between native rows is pinned, ..." once rejected is taken now, and
a gap grows only where each nm buys K of wire; the statements keep their
meaning, `at_least` and a pinned gap bounding the solve as before, and the
proofs hold under any objective, as `proof_soundness_test` holds them. The
user's caveat: an objective without a semi-arbitrary number would be nicer, but
may be inevitable; none is sought, and K is revisited only if it proves a
problem. A block whose layout hangs on K states the choice: the resistor
preamp's steps stand by the axis at K = 100 unstated, but leave it above about
180, as at 1,000. *Rejected:* strict order, the rows' span before the wire
length, with more statements (three ports stated a workaround in two weeks, each
found by a failed check); a tolerance on the span, or on any level (unbounded
the other way: with 250 nm of slack the current DAC takes 185 nm of height to
save 60 nm of wire); K = 10 (five layouts more take height for wire, the folded
cascode 900 nm for 14.6 µm); K = 1,000 (nearer strict order, and the resistor
preamp's steps leave the axis); the box in strict order, or K over the rows'
span alone (each another objective, neither of which counts the cell's width
against its wire); the wire length before the span (K at 0: every gap grows for
any wire); goals by block, a target for the area or the wire (the lowering would
model specs); the single-cut pass on the lengths too (it chooses nothing that a
later pass reads, and step 6 measured the decide pass's objective alone).

*Rejected*, of the levels' order and their terms: statements of each block's
rooms for its end pads (a rule of every layout's buried in hundreds of
statements: the buck stage alone named 130 vias, the power switch 26); the line
ends after the rows' span or the wire length (888 and 942 cuts without an end
pad, against 800); the room of the pads on the drawn layout, the relaxed pads
that stand nearer than the rules' space to other shapes, counted with the line
ends or instead (it bought 4 end pads on top of the line ends, and alone 4 of
the 196 by which the one solve fell short of the loops before it); the fill as a
room that the solve chooses and counts (a large model of `contact_cuts`: as many
cuts as fit, a matched via's cuts on its line across narrow shapes, two vias'
fills that clash, matched metal too near another net, none of it linear); the
fill's room held where the single-cut pass's drawing filled (the set would
depend on an intermediate drawing); the single cuts counted on the drawn layout,
the realization's cuts with them (the objective would depend on a realization
that the solve doesn't model, as the mirror bank's above); the preferred options
before the wire length (a level of its own, for the same cells); the rows' span
before the single cuts (a second cut that a little more room holds would stay
out); a term defined by the code that computes it, or on a drawing before the
result (two implementations could draw otherwise, each following its own code or
pass); a room for each layer of a stack (a statement would need its layers, and
the solve a choice for each, for a difference that kept no single cut).

**Block code imports no routing package.** The purity boundary (blocks.md,
"Strict scope, enforced by the build") admits none of the layout's modules, as a
block's layout is never Python, and so refuses `ledare.layout.routing` and every
package below it: the routing's construction API, `Design`, went for procedural
layouts, scripts that no purity check needs to read
(proposals/done/procedural_layouts.md, step 8), a diagram is data, and no
block's code lowers, as the drawing step does. The routing pictures, the last
front end that the boundary admitted, went with their package
(proposals/done/stick_blocks.md, step 7). *Rejected:* allowing all layout
internals; keeping `ledare.layout.routing` admitted, with its `lower`, for a
block's Python (no block calls it, and a construction in code is a script).

## Native rows and frames

**Expose native rows before authored routing, with explicit spacing.**
`place_rows` takes the named `row`s and `tap`s that a layout declares, and
passive rows, of resistors and of a capacitor (`resistors` and `capacitors`,
below), top to bottom, with stated transistor orientations. It shared device
building, native row validation, implant/well construction and the spacing
calculation with the rows engine (`Layout.rows`, deleted in commit 6e86266a7),
and never completed a routing plan. Public results resolve the original
declaration objects and expose real terminal windows, supporting metal, active
regions, envelopes and named bindings. The drawing program's state owns
finger/dummy registration (draw/draw_rows.rs) and preserves schematic pair
checks, tap reach, dummy placement and normal finish checks. A row of resistors
is a passive row, the drawing that the device library makes of matched resistors
(`passives.resistors`), placed among the rows, as a row of a capacitor is the
drawing that it makes of a capacitor ("A row of a capacitor is drawn as
`passives.capacitor` draws one, ..."): the passives must move with the rows when
a lowering's caller places them again ("A gap between native rows is pinned, or
at least a value, ..."), which placing them again refuses once anything else is
drawn before the routing (draw/lowering.rs's `again`), and their place would
otherwise be coordinates in block code; as the rows', it is placement's rule. It
is `resistors("R1 | R2", name="loads", tap="down", flipped=(...))`, a row string
of the schematic's resistors, each named once, `|` a mirrored row's axis, `tap`
(`"down"` or `"up"`, required, no default) stating which side of the strips
carries the substrate tap, and the resistors turned over by name, as
`passives.resistors` takes them: one form, which the voltage divider's alternate
turns need. Its terminals are the rows' contacts of a kind of their own
(`"terminal"`), their windows the terminals' metal, and its tap's rail its
`rail`; its resistors' strips are `NativeRows.strips`. The rows engine took
none, and its proto held none. Rows so placed are one frame, about one axis;
frames of them stand side by side through `place_rows` given frames ("Frames of
rows stand side by side, ..."). *Rejected:* drawing automatic routes merely to
recover placement; allowing groups, stacks or completed plans while ignoring
their routing directives; duplicating MOS/tap geometry in the routing package;
registering devices from block code via private Layout fields; passives as
frames of their own only (the resistor-load preamplifier's loads stand on its
transistors' axis, as its schematic pairs them); the rows engine's
`PassiveStack`, whose straight joins and side accesses were routing statements
in placement, which a picture draws instead; `flipped=True` for every resistor
of a row (a second form, and a chain turns every other one); a field of
`row(...)` or `tap(...)` (they were the rows engine's plan statements too, whose
proto round trip every field had to keep: a reason that lapsed with the engine,
commit 6e86266a7, so that such a field may be reconsidered).

**A row of resistors is centred on the axis, a mirrored one's halves mirror
images, and stacks among the rows by the rules between their shapes and its
drawing's clearance.** Native placement puts the middle of its strips at x = 0,
as rows are centred on the axis; a mirrored one's exactly, which it refuses
where the grid keeps the middle off a grid point, and it checks that the halves'
strips, heads, contacts and terminals are mirror images, so that `check_pairs`
(rows/inputs.py) checks the schematic's pairs against it as against a row of
transistors (and how each pair is turned, "A mirrored row of resistors, or two
rows of resistors paired top to bottom, turns each pair by its nets."). It
stacks by the rules between its shapes and the other row's, every layer that has
one, the other row's implant and well among them, as far as they reach past its
diffusion; and the other row's shapes, those included, keep the drawing's
clearance from its bounding box (`passives.Drawing.clearance`, its markers'
largest space): the descriptors give no rules between the markers and other
layers, which the clearance stands for. Two rows of resistors keep the larger
clearance between their boxes, as the rows engine's passive stacks did. It draws
its own implants and markers, so the rows' runs of one implant and of one well
end at it, their implants and wells reaching past their diffusion by their own
enclosures there, which the clearance keeps from it; wells either side of it
keep the space of wells. Its bound (`row.<name>`) is the box of its conductors
and cuts, with their layers, as a row's is its diffusion with its own layers,
and what the routing draws outside it is ordered against the bound, above it and
below it alike, its terminals' `m1` near its top, where a tap row's rail stands
for the whole row. *Rejected:* the rows' implants across it, meeting its implant
halfway (its implant is the resistors' own: GF180MCU's heads' `pplus` and
sky130A's strips', which another row's implant can't overlap or meet); spaces
between its markers and other layers stated in the descriptors (rules that no
other drawing needs, where the clearance holds: `resistor_cases.py`'s fixtures
pass DRC on both PDKs with a row of resistors above an NMOS row, between a PMOS
row in its well and an NMOS row, two strips to a resistor, turned over, and
alone); placing a pair's halves apart by a stated distance (matched resistors
stand at the descriptor's strip space, merging each marker where its layer's
minimum space requires it, layout_library.md, "Resistors are drawn in rows with
a substrate tap").

**A passive row is outside wells, so it ends a run of rows in a well, for the
rows' rules about wells and taps as where they are drawn.** A row of resistors'
body is the substrate, which its own tap ties, as an NMOS row's is, and
`stacking` ends a well's run at it. So the rows' own rules (`checking`) and the
latch-up distances (`taps`) see it as a row outside wells between the rows
either side of it: a well's taps reach only the rows in their well, which it
ends, a well with its taps needs a PMOS row in it, the rows in two wells it
parts may have other bulks, and a substrate tap reaches NMOS rows across it.
Before, those rules saw only the rows of transistors and taps, as next to each
other across it, and took a well tap beyond it for one that reached a PMOS row:
`tap("vdd")`, the resistors, then the PMOS row, was placed with the PMOS row's
well apart from its taps', floating, which only LVS would find, and its latch-up
distance unchecked. A row of a capacitor is outside wells too, and ends a run of
rows in a well alike: it draws no well, and the rows' wells and implants end at
it as at a row of resistors (`stacking`), reaching past their diffusion by their
own enclosures, which may stand within its box ("A row of a capacitor, or of its
units, keeps its plate's space ..."), so a PMOS row either side of it needs a
well tap row on its own side. *Rejected:* refusing a row of resistors between
rows in a well (two wells either side of it, each with its taps, are a layout
that it draws right); drawing one well across it (resistors over an n-well, with
its net as their body, aren't drawn, layout_library.md, "Resistors are drawn in
rows with a substrate tap"; under a capacitor, the well would join the wells
either side into one, which the stacking would have to draw past its clearance,
its taps reaching rows across a plate that may be tens of µm tall, and the
bottom plate's capacitance to the substrate would return to the well's net).

**A mirrored row of resistors, or two rows of resistors paired top to bottom,
turns each pair by its nets.** A resistor's two ends are either way round in the
circuit's symmetry (`symmetry.py`), so which end of each of a pair stands at the
top, `flipped` says, and `place_rows` checks it against the nets: of a pair that
the schematic declares symmetric or mirrored, the two resistors' terminals at
mirrored places are on nets that are each other's mirror images, where they have
one (`symmetry.partial`: under a symmetry every net, with mirrored pairs those
that the pairs map, a net that they leave without one standing anywhere). In a
mirrored row (`|`), the tops and the bottoms (or a quarter-turned pair's left
end and its image's right end) are checked across x. In two rows paired top to
bottom (`DeclaredFrame.images`), each pair's body nets must also be mirror
images, upright units' top of the upper row is checked against bottom of the
lower (and vice versa), and quarter-turned units are checked left to left under
`mirror_y` and left to right under `half_turn`. Its error says which one to turn
over or turn the other way. *Rejected:* both of a pair turned alike, by the
letters a and b, as the first build had it (a pair whose schematic writes one
the other way round passed with vdd facing an output, and the right drawing was
refused); comparing the drawing's shapes (a turned resistor's shapes are the
same, its nets aren't).

**A row of resistors' terminals hold a via's pad either way.** Native placement
draws each terminal's `m1` at least as large as a via's pad on it, the cut and
its end enclosure, both ways, about its middle, as a tap's rail is, so that a
via lands on it anywhere within it, its pad within the terminal's window. The
heads' own `m1` is 230 nm across on both PDKs (sky130A's heads' width,
gf180mcuD's height), and a via's pad at least 260 nm: no via could land on a
head. *Rejected:* drawing it so in `passives.resistors` (every layout that draws
resistors would change); a via's pad that overhangs its window (the lowering
holds a pin's pads within its window, as a rail's, and the proof would need the
overhang apart from what faces it); a via that a short `m1` escape joins to the
head, as the rows engine's side accesses had (a picture's via that touches a
terminal lands on it).

**A row of a capacitor is drawn as `passives.capacitor` draws one, the side of
its bottom plate's cuts stated, turned as its `turned` states, its top plates
centred on the axis.** It is `capacitors("cc", "CC", contacts = "left")` in a
procedural layout (or `cc := capacitors("CC", contacts = "left")` in Stick,
`Capacitors` in `rows/native.py`): a row string that names one of the
schematic's MIM capacitors, which `passives.capacitor` draws, each multiplier a
top plate on one bottom plate, the bottom plate's cuts, terminal b, on the
`contacts` side of the top plates. The row states that side as a row of
transistors states `sd`, with no default: native placement takes orientations
stated ("Expose native rows before authored routing, with explicit spacing"),
and neither side is the natural one, as the side that terminal b leaves from is
the routing's choice. `contacts` states that side as drawn, before any turn. Its
`turned`, `capacitors("cc", "CC", contacts = "left", turned = {"CC": 90})`,
turns the drawing counterclockwise about its origin, 90, 180 or 270, before the
row centres it, so the side of the cuts turns with it: `contacts = "left"`
stands them below the top plates turned 90, at their right turned 180, and above
them turned 270 (capacitor_rows_test.py). A half turn isn't the same geometry as
the other side's drawing, its mirror image, as gf180mcuD's `MIM_L_MK` marker
then stands at the top (passives_test.py's rotation test). Two rows of the same
side are images top to bottom in their netted shapes, their conductors and cuts,
every one of which the drawing has as its own image top to bottom, the marker,
which has no net, aside: so two rows of a capacitor that a symmetry statement of
their frame makes each other's images (rows.md, "A row's axis mirrors the
schematic's pairs.") are held by the placement to be mirror images as drawn by
their netted shapes, by layer and box, the one's turned top to bottom about the
middle of their box, and across x about the axis under a `half_turn`, as the
other's (native.rs's `check_images`, which refuses after the rows' sources and
says on which layers they differ, as `check_mirrored` holds a row of resistors'
halves): under `mirror_y` one side, or the other with a half turn, the exact
image; under a `half_turn` the other side; rows of capacitor units with their
legs on opposite sides, their places, sizes and turns alike; and rows of
resistors without a `|` whose `tap` sides are opposite (`"down"` with `"up"`),
where the paired row's strips, contacts and pads are drawn as the required image
of its partner (`passives::resistors_as_image` and `resistor_image_partners`)
while keeping its own terminal names, nets and `Sized` cut ownership so
off-midpoint contact arrays (such as 1,005 nm wide `gf180mcuD` resistors turned
90/270 under `half_turn`) mirror onto the PDK's grid, checked by their netted
shapes together with their resistor `body` layer and same resistor cell, with
counts, sizes, multipliers and turns matching (the user's decision of
2026-12-02, proposals/done/capacitor_pairs.md, "The placement's mirror check",
and proposals/frame_fill.md, step 8, where the exact image, marker and all, was
rejected: a pair would write the other side and a half turn for no difference in
any conductor). The nets are the rows' pairs' check's. A quarter turn stands the
cuts above or below and the marker on a vertical edge, and swaps the width and
the length that Magic reads, which the cell records and LVS and the extraction
answer (layout_library.md, "A cell records each MIM capacitor and resistor that
it turns a quarter, ..."). Stick's `capacitors` and a procedural layout's take
`turned` as `rows/declarations.rs` defines it, which each front end checks with
the rows' crate (`check_turned_capacitors`): `turned_rc_drawn`
(ledare/tests/turned_passives_test), drawn by a diagram, and `turned_rc_script`,
by a script, each hold a row turned 90 through DRC, LVS and post-layout
simulation on both PDKs. The middle of its top plates' span stands at x = 0, on
the grid, as a row of resistors centres its strips: the top plates are where its
capacitance is, and the bottom plate reaches past them on its contacts' side.
Its terminals are the rows' contacts of the terminal kind,
`{row}.{device}.{a or b}`, their windows its metal above the bottom plate as
drawn (`m4` on SKY130, `m5` on GF180MCU), a over the top plates and b over the
cuts; it has no rail. It stacks among the rows by the rules between its shapes
and theirs, as a row of resistors does ("A row of resistors is centred on the
axis, ..."), its drawing's clearance the space that the capacitor rules ask
between its bottom plate and other metal (`space_nm`: MIMTM.1, capm.11), which
the next entry keeps on the plate's layer. `NativeRows.plates` gives each
capacitor's top plates, which `finish` counts. *Rejected:* `capacitor(...)`,
proposals/done/composition.md's sketch, which `layout.py` exported as the rows
engine's passive (`passive_stack`) until step 9 deleted it, where `capacitors`,
the devices that the row draws, reads as `resistors` does; several capacitors in
a row (no drawing of capacitors side by side is a matched one:
`passives.capacitor` draws one, and arrays place their units one by one,
layout_library.md, "Capacitor arrays place their units one at a time"); a
default side, as `Layout`'s own `capacitor`, since deleted, had; centring its
box (its capacitance would stand off the axis by half the cuts' reach);
`flipped` (a half turn drawn as a flip would say one thing and draw another);
`contacts` stating the side as turned (a row's `sd` states its side as drawn
too, and a turn would then change what `contacts` means); and Stick's `turned`
read and dropped before the placement, as its expansion dropped it (a written
option whose effect disappears is worse than a refusal); growing terminal b's
metal to hold any via's pad, as a row of resistors' heads are (it would reach
towards the top plate's, which the cuts' space keeps apart, and a via lands on a
capacitor's terminal from above only, "A passive row's terminals are landed on
from their own metal up, ..."; so no via lands on terminal b, which `expand`
refuses, and a picture runs from it on its metal).

**A row of a capacitor, or of its units, keeps its plate's space from the rows
above and below it and from the frames beside it on its bottom plate's layer
alone, and their shapes on the layers that its top plates must not straddle off
the plates; their other layers keep the rules between them.** Stacking keeps the
drawing's clearance from its box by the other row's shapes on that layer
(`stacking::drawings_clear`), and frames side by side keep it from its envelope
by the other frames' shapes on that layer (`facing::facing_passives`), both
reading the layer from the shapes that the row draws (`facing::held_layer`), as
the lowering keeps it from the row's bound (next entry). Stacking keeps those
shapes on the no-straddle layers below or above each top plate, meeting it at
most (`stacking::plates_clear`, sky130A's capm.10), as the plate's projection
keeps them in a seam and between frames (the crate `spacing`'s
`plate_obstacles`). A row of transistors or a tap stands by the rules alone, its
well and implant reaching past its diffusion by their enclosures, which may
stand within the capacitor's box. The decks hold no other rule between a MIM
capacitor's layers and the rows': on sky130A capm.8 keeps `via2` 0.14 um from
the top plate, which `m3`'s enclosure of `via2` holds once `m3` keeps the
plate's space, and gf180mcuD's NDMY keeps DE.4's space from another as the rules
keep it; every layout that moved, stacked or beside another frame, passes DRC
and LVS. A resistor's clearance, its markers' largest space, stands for rules
that the descriptors don't give between the markers and other layers, so every
shape keeps it, above, below and beside, as before. *Rejected:* the clearance
kept from its box on every layer, as `Layout`'s own `Devices.clearance`, since
deleted, asked of other devices and as stacking and the frames first kept it
(rows stood 1.2 to 1.4 um from a capacitor where no rule asks it); the plate's
space kept from the drawn bottom plate alone, as the crate `spacing`'s
`obstacles_of` keeps it (a unit's leg is of the plate as gf180mcuD's decks grow
it, which the box holds); the capacitor's layer carried with each row through
facing.py's frames and the lowering's messages (the shapes that the row owns
name it already, as stacking reads them).

**A row of a capacitor's bound keeps other metal of its bottom plate's layer the
plate's space, and the proof keeps unrelated metal that far from the plate.**
The capacitor rules' space between the bottom plate and other metal of its
layer, 1.2 µm on both PDKs, is no rule between layers: an order against the
row's bound, which stands for its layers ("A native row's bound stands for the
row's own layers"), kept a column or a via's pad on that layer the layer's own
space from it, a quarter of what the plate asks on sky130A's `m3`. So
`NativeRows.object_spaces` gives the bound a space of its own on the plate's
layer, which its record that `lower` (and `room`) takes holds as it holds its
layers (`Object.spaces`, `objects_of`), and the drawing program's request passes
(draw/lowering_request.rs): an order keeps an item's shapes on that layer at
least that far from the bound. The proof keeps it too, from the plate drawn
before the routing, as the crate `spacing`'s `obstacles_of` gives it to the
clearance, for another net; its own net's metal, which may join the plate
(layout_library.md, "Capacitor arrays place their units one at a time"), keeps
the plate's space from it too unless the proof takes the two as one conductor
("The lowering fills the gap between two shapes of one net ..."), as sky130A's
capm.2b_a holds every met3 that doesn't touch the plate 1.2 um from it, whatever
its net ("A cell's shape keeps from the routing of its own net what the decks
ask whatever the nets, ..."), and as no pin of the routing is on the plate's
layer: a via at terminal b down onto the plate is refused. Where the capacitor
states how far its decks' plate reaches, the proof holds the plate so grown from
every routed shape of its layer, its own net's too ("The proof holds a MIM
capacitor's bottom plate as its decks grow it ..."). A lowering given no spaces
fails where the proof lacks the space, to another net's metal or, on sky130A, a
column of the plate's own net that the routing doesn't join to it on its layer
(lowering_cases' `stick_passives`); `capacitor_terminals_test` checks both.
*Rejected:* inferring the bound's space in the lowering from the shapes inside
it (objects are names for bounds, as the entry on a row's layers says of its
layers); the spaces as part of `object_layers`' values (every reader of a row's
layers would change); a space between two layers in the descriptors (the plate's
space is more than its layer's own, for the plate alone); the bound grown by the
space, or a keep-out object around it (it would keep every layer, and the
terminals' own runs, that far, or stand for nothing that is drawn, its growth
depending on each item's layer's space).

**A capacitor row's bound also stands for the layers its top plate must not
straddle, with no spacing margin on those projections.**
`NativeRows.object_layers` includes those layers, and `object_spaces` gives them
zero: an order may put a shape against the bound, without adding its layer's
spacing to a projection. Positive spaces still keep at least their layer's rule.
The proof checks the top plates themselves, requiring disjoint shapes or proven
enclosure of the whole plate, on the capacitor's own nets too. A wire wholly
inside a plate is refused. This is sky130A.lydrc's
`capm.and(X).edges.not(capm.edges)` reading one metal up, accepted by the user
on 2026-11-02; see layout_library.md, "A MIM top plate must not straddle the
layers its descriptor names ...". *Rejected:* allowing a wire inside a plate
(the inverse rule); treating the projection as metal that needs the layer's
space (the deck permits abutment); silently detouring an authored wire (its path
is stated).

**A row of a diode is drawn as `passives::diode` draws one, a diode a row, its
tap's rail the row's rail, the diode's terminal in the substrate or the well, so
that a stick diagram and a script draw diodes.** It is Stick's
`diodes("D1", body := rail("vss"))`, a script's `diodes("guard", "D1")` and
declarations.proto's `Diodes`, which the rows' crate draws by `passives::diode`
(layout_library.md, "A diode is drawn as the PDK's own generators draw it,
..."), as a row of resistors draws `passives::resistors`: the diffusion's middle
on the axis, as a capacitor's top plates are, and the diffusion's terminal grown
to hold a via's pad either way, as a resistor's head is ("A row of resistors'
terminals hold a via's pad either way"). The tap's rail is the row's rail, as a
row of resistors' body is, the diode's anode in the substrate or a P+ diode's
cathode in its n-well (`passives::diode_body`, by its class's junction), so a
diagram writes it as a resistor row's `body`, held to that terminal's net, and
the diode's other terminal is the row's one contact, `<row>.<diode>.<a or c>`.
It stacks among the rows as a row of resistors does, every other row's shape
keeping its drawing's clearance, its markers' space and, of a P+ diode, its
well's ("A row of resistors is centred on the axis, ..."), and ends a run of
rows in a well ("A passive row is outside wells, ..."); the statements' checks
read it as a passive row of its own kind (`RowKind::Diodes`), which `clear`
refuses as it refuses the others. No block's layout draws a diode outside a row:
`Layout.diode` went with `Layout`'s drawing API
([proposals/done/layout_in_rust.md](../../proposals/done/layout_in_rust.md),
Decided 5 and step 1), a test's fixture whose check reads a diode's shapes
writes the device library's drawing into its cell (Decided 5), as the
conformance suite's repaired antenna fixture does (`passives.diode`), and the
fixtures that drew one by `Layout.diode` are diagrams (the repo owner's choice
of 2026-11-24): ledare/tests/passives_fixture's `diode`, `diode.stk`, and the
rows of ledare/signoff/hazard_fixtures.py's well bias, `testdata/well_bias.stk`.
Ledare's case family `diodes` (ledare/layout/stick/cases) holds a row of an N+
diode alone, one of a P+ diode above it and one below an NMOS row and its tap,
through DRC, LVS and the extraction's names, areas and perimeters on both PDKs,
and `//ledare/tests/script_layout_test:diode_row` draws a script's row of a
diode through the build's actions, DRC and LVS. *Rejected,* by the repo owner: a
test-only cell fixture, Python of the tests' own that writes a diode's shapes,
as Decided 5 allows where neither a diagram nor a script can state them (each
fixture would copy the drawing that `passives::diode` holds through DRC and both
LVS, apart from it); a diode imported as a GDS (a cell that Ledare didn't draw,
whose shapes no check of a cell's own drawing reads and whose drawing moves
apart from the PDK's rules in the descriptor). Also rejected: several diodes in
a row (no drawing of diodes side by side exists, and DRC and both LVS hold
`passives::diode`'s of one, sky130A's in its own ring of tap; a row of each is
what a block needs today, and a matched pair would need its own drawing and
recognition); a row with no `body`, its tap's rail named apart (the rail is a
terminal of the diode's, which a diagram must join, as a resistor row's body
is); `turned` (the drawing's tap stands below its diffusion, which every row's
stacking reads, and no fixture turns a diode).

**A passive row keeps what it keeps from a neighbour from every row below and
above it where no row of cells stands between them, so that a thin row between
two rows leaves them no nearer than the rules between their own shapes; two
passive rows of one `exclude_fill`, neighbours or not, keep no fill exclusion's
space where no row of cells stands between them.** The stacking placed a passive
row by its neighbours alone (`stacking::passive_gap`: the rules between their
shapes, a MIM capacitor's top plates off the layers that they must not straddle,
and each drawing's clearance), so a row that shares no layer and no rule with
the rows either side of it left them as near each other as its height: a stick
diagram's frame of two rows of a capacitor about a substrate tie on its axis,
`c1`, `tie`, `c2`, as proposals/done/capacitor_pairs.md draws a pair, stood
their bottom plates 0.38 µm apart on gf180mcuD and 0.32 µm on sky130A, under the
1.2 µm that MIMTM.1, and sky130A's capm.2a, capm.2b and m3.3cd, ask between
bottom plates; on gf180mcuD their NDMY stood as near, which `finish` refused
(DE.4's 20 µm) unless one `exclude_fill` named both. Only gaps stated around the
tie, `least_gap(c1, tie, 500)` and `least_gap(tie, c2, 500)`, drew it, which no
author should need to know. So a row keeps `passive_gap` from each row below its
neighbour where it or that row is a passive row and no row of cells stands from
one to the other (`stacking::beyond_passives`), as a row keeps a row of cells'
rules from every row below from which one may leave it nearer than its neighbour
(`faced`; "A row of cells stacks by the rules between its cells' shapes ..."):
the fill exclusion's space waived where one `exclude_fill` names both rows, by
each row's group (native.rs's `fill_groups`), which the stacking compares by
pair, where it compared two neighbours across their gap before. Across a row of
cells, `faced` keeps the rules between the two rows' shapes that face, the
seam's table's DE.4 among them, and waives no passive row's group: two rows of a
capacitor of one `exclude_fill` across a thin row of cells stand their NDMY 20
µm apart on gf180mcuD. Not done: a waiver there is a waiver of a row of cells'
seam, whose cells' own fill markers the statement's box would then cover, which
the cells' waiver checks against every marker that the placement knows
(`instances::waiver_holds`) and the stacking one above the other doesn't foresee
("At a seam between two cells, ..."); it would change what `faced` reads for
every row of cells, and no layout asks for it. The latch-up's measure of the
rows with every gap at its least places them by this rule too, the groups with
it (native.rs's `least_measured`), which stood two neighbouring capacitor rows
of one group 20 µm apart before, where the placement stands them as near as the
plates' space allows. The bare `c1`, `tie`, `c2` draws through DRC and LVS on
both PDKs, its NDMY 20 µm apart on gf180mcuD, and under one `exclude_fill` its
bottom plates 1.2 µm apart on both, no gap stated
(stick/cases/capacitor_fill_exclusion_test.py; rows/stacking_tests.rs and
rows/units_tests.rs hold rows of a capacitor, of units and of resistors across a
tie). Two rows of transistors or taps across a passive row keep their
neighbours' rules alone, as before: the passive row's own gaps hold them apart.
A row of resistors keeps its clearance from every shape of the row beside it, so
another passive row beyond that row stands further from it than the clearance,
and the bound raises nothing there. Of the repository's layouts, the bound
raised a row in one alone, draw/finishing_intervening_rows_test.rs's stated
area, two capacitors 82 by 41 µm across a tie, a test of the tie that `finish`
asks for, which drew their bottom plates 0.38 µm apart, against MIMTM.1, which
that test doesn't check; its statement reaches `finish` alone, not the rows'
groups, so they now stand NDMY's 20 µm apart, as its two capacitors as
neighbours do. Every block's and other fixture's layout stands as before, its
golden and its lowering's input with it. The lowering keeps such a bound itself,
between the two rows' offsets, not each gap as placed ("A passive row's bound
beyond its neighbour is the lowering's, ..."). *Rejected:* the fill exclusion's
space alone between rows that aren't neighbours (the 0.38 µm broke the plates'
own rules, on sky130A too, which draws no NDMY); a row of cells' rule beyond a
passive row's neighbour (`cells_gap`, by the shapes that face: the passive row's
neighbours stack by each layer's highest and lowest edges whatever their place
across, and two rules would place it otherwise across a thin row than beside
one); every two rows across a passive row, two rows of transistors among them
(the passive row's gaps hold them as far apart as their own rules ask in every
layout drawn, and none asked for it); leaving it to `finish` and DRC (`finish`
reads gf180mcuD's NDMY alone, and sky130A drew the plates 0.32 µm apart, which
only DRC found); the author's stated gaps (above).

**A row of cells places the schematic's instances as the cells that their
blocks' own layouts drew, or a subcell of the layout's stick diagram as the cell
that its own drawing drew, transparent, each mirrored and turned as the row
states, side by side at the clearance between their shapes and centred on the
axis; its cells' pins are its contacts, its bound stands for the layers below
the routing's metals, and its cells' shapes are the instances', none the
rows'.** It is declarations.proto's `Instances`, Stick's `cells` and the rows'
tests' `instances("X1 X2", name="stages", mirrored=..., turned=...)`, which the
crates call a row of instances, as their `CellRow` is a row of transistors or
taps already. The request carries the children's cells, each the Library that a
child's own layout drew, found by its `top`, the module that an instance names
(`PlaceRequest.cells`), and the modules below the layout's (`modules`), which
the rows' step takes from the circuit's package and `--cells`; the placement
never draws a child again (layout_library.md, "A placed block's cell is the one
that its own layout drew, ..."). rows/instances.rs places the row: each cell
mirrored left to right where `mirrored` names it, then turned counterclockwise
by `turned`'s 90, 180 or 270 degrees, which cell.proto's placement writes as a
mirror about x with a further half turn (`Transform`, geometry.rs, which is
geometry.py's own, through `_core`); the cells from left to right, their boxes'
bottoms level, each as near the cells before it as `spacing::clearance` allows,
as `Layout.side_by_side` placed blocks (layout_library.md, "Blocks side by side
are as close as the rules between their shapes allow."), each pair of their
shapes across the seam the largest space that any rule asks between their layers
("At a seam between two cells, each pair of their shapes keeps the largest space
..."), and, on a cut layer whose PDK holds an array's cuts further apart
(GF180MCU's V\*.2b, `Cut.array_space_nm`), where the cuts that would join across
the seam at that place make a cluster that the PDK reads as an array
(`array_cuts` squared cuts or more, `array_extent_nm` across both ways), with
its cuts more than the reach at which the PDK's decks join two cuts into one
cluster (`array_reach_nm`) from the cells' before it, by a grid step, corner to
corner too, snapped to the grid, every cut layer checked again at each place
that this moves the cell to, until none asks for more
(`stacking::clear_of_arrays`: a move widens the clusters that it doesn't part,
as a 15 nm move that a via3 array asks for widens a 16-cut via2 cluster from
1.81 um to 1.825, an array then, whose cuts face 375 nm apart); a cluster
counted and spanned as it stands, without the decks' closing that holds a
cluster with narrow parts an array only in its cores, so that a one-cut-wide L
of 16 cuts, which has no core, is kept the reach too, more than the decks ask:
DRC-safe and simple before exact, as over-spacing is safe and under-spacing
isn't; and the row's box's middle on the axis, as a row of resistors' strips'
is; a mirrored row's halves, and a lone cell with an axis of its own, stand
about the axis as the next entry but one says, and a meet moves a row across ("A
meet places its `b` row, ..."). It stacks among the rows by the rules between
its cells' shapes and the other rows' where they stand across, the seam's spaces
among them ("A row of cells stacks by the rules between its cells' shapes and
the other rows' where they face, ..."), with no clearance of its own, and is
outside wells ("A passive row is outside wells, ..."). Each pin of its cells is
a contact, `<row>.<instance>.<port>`, `.<k>` after it where a port has several,
on the layout's net that the instance joins the port to, its window the pin's
metal: a rail where it spans its cell from its left edge to its right in the
cell's own coordinates, as a tap row's rail drawn to both edges does, and so
from bottom to top after a quarter turn, else a terminal. The row reads every
cell's own shapes on the metals that blocks route on, `m1` to `m5`, and on each
cut that joins only those (`instances::object_layers`), the same set in every
cell, one for its row's bound and its objects, as a parent routes over a block
there and the block's fill gives way ("A row of cells' cells' own shapes on `m1`
to `m5` are objects of their layer and their net, ..."). The bound,
`row.<name>`, is the box of the row's cells and stands for each other conductor
and cut, none of the routing's metals ("A native row's bound stands for the
row's own layers"); each cell's shapes on the routing's metals and their cuts,
at every depth, are objects of their layer and their net,
`metal.<row>.<instance>.<k>`, the layout's net or a net within the cell by its
path ("X1/n", "X1/X3/n"), a metal's with the space that other shapes on its
layer keep from it as its own (`Object.spaces`: its layer's drawn space, a wide
metal's by the wide-metal rule at its width, or where it is of a piece of wide
metal, a MIM capacitor's bottom plate's), so that an order over the row keeps
its space from them, and a wide wire of the parent's its wide metal's ("An order
keeps a shape's wide-metal space from what it faces on its layer, ..."), and,
where less, what the routing of its own net keeps (`Object.net_spaces`, "A
cell's shape keeps from the routing of its own net what the decks ask whatever
the nets, ..."); the bound stands too for each conductor and cut on the GDS
layer of one that its cells draw below the routing's metals, and keeps, on each
cut of the routing that it stands for, the largest seam's space between such a
layer and that one, less that layer's inset from the edge (`Object.spaces`,
rows/instances.rs's `bound_spaces`; "An order keeps a shape's wide-metal space
from what it faces on its layer, ..."). A rail pin's contact says whether it
stands upright, after a quarter turn (`Contact.upright`), and each pin's contact
which cuts no via may draw on its metal or on the routing's metal of its layer
joined to it (`Contact.no_cuts`, "A via joined to a cell's pin on the pin's
layer draws no cut that the pin refuses, ..."). An object reads wide metal as
DRC-safe and simple before exact: a piece of a cell's metal on a layer with a
wide-metal rule, its shapes that touch or overlap, corner to corner too, is wide
where its box spans the descriptor's `wide_width_nm` or more both ways
(`stacking::wide_metal`), the least width that the sign-off decks hold wide, on
sky130A from 3.000 um, inclusive, as the DRC package's own deck holds the
manual's HugeM (third_party/drc/sky130A/sections/magic_metal.drc), so that a
stub of a wide plate is wide metal, as gf180mcuD's MT.2b holds it; an L of
narrow wires whose box spans that much is wide too, more than the decks ask,
never less; and each shape of a MIM capacitor's bottom plate metal in a cell
that draws the top plate keeps the capacitor's space, a strip beside the plate
too. `spacing` sizes each rectangle by its own width, as before, for its other
callers. None of the cells' shapes is among the rows' (`Rows.shapes`) or owned
by the row: they are the instances', which the drawing step places from the
row's placements (`PlacedRow.placements`, cell.proto's `Placement`, where the
rows stand), each found among the layout's children by its module's name
(layout_library.md, "A placed block's cell is the one that its own layout drew,
..."), and moved with the rows that a lowering places again. The lowering's own
rows hold them all the same (draw/lowering_request.rs's `request_rows`, from the
cells' shapes), each among their shapes and owned by its row, so that a pass
that moves the rows, the single-cut pass's or the decision's, moves a cell's
metal with its pins, which a native access on a pin, whose window is that metal,
needs. Not placed yet, each refused where a row states it: a row of cells in
frames side by side, whose facing reads the rows' shapes, and a meet there; a
row of cells or a passive row between a guard ring's tap rows, an outer ring's
of a ring around a ring among them, after the row's own source (rows.md, under
"What a ring surrounds"). A meet that a declarations' message holds reaches the
placement's request beside the rows in the drawing program too
(draw/draw_rows.rs), so that it places a diagram's rows as `place_rows` does,
byte for byte, and again with the rows that a lowering moves. Two cells stand
edge to edge where both abut there ("Two cells of a row of cells stand edge to
edge where both abut there, ..."). A row of cells places a subcell of the
layout's own stick diagram too, alone in its row (stick_format.md, "Subcells").
The request carries each subcell, sorted by name, with its part, the cut of the
circuit that the front end found, and the Library that its own drawing drew
(`PlaceRequest.subcells`). The rows' step reads them from `stick_declarations`'
directory and from the subcells' drawings' (`place_rows --subcells`,
`--subcell-cells`), and the drawing program from what it is given
(`draw --subcells`, `--subcell-cells`). The two send one request, byte for byte,
where they list the children's cells in one order; in another, the request's
bytes differ but the rows' don't, as the placement finds each child's cells by
its top and the seams and indices follow the placed rows, and the rows' bytes
are what the drawing step holds to `place_rows`' (the drawing program's
draw_rows.rs), so neither canonicalizes the order. A subcell with an axis of its
own, or one that draws a member of a pair of the schematic's, stands alone in
its row, refused among other cells before the placement, by the rows' crate
(`instances::Subcell::alone`): the row's centring would move its own axis off
the row's, or decide silently its place against the block's axis, on which the
pair's symmetry rests, where its pair's other member another cut draws. Any
other stands among a row's cells as a child block's cell does, as a script's
array of subcells does (procedural_layouts.md, "Subcells"); a diagram's front
end still places a subcell alone in its row, whatever it draws. One that draws
both members of a pair has an axis, as the cut rules hold it, so "draws no
member of a pair" adds the subcell that draws one member alone, which the cut
rules refuse too, a pair split between two cuts: the rows' crate holds it of the
parts that it is given, whichever front end found them. *Rejected:* the rule
kept for every subcell (an array of a script's subcells, a DAC's bits, side by
side, would need a row each); lifted for a subcell that draws no pair, both
members (one member's place against the block's axis, on which its pair's
symmetry rests, would be the centring's). The placement places a subcell as an
instance of its part's name, whose cell is its Library's top, named as no module
is, its ports each joined to the layout's net of its name, and reads its cell as
transparent: each net of its shapes is the layout's own, unprefixed; a block
that it places stands at its own path, `X1/n`, as it would were the layout to
place it, through a module of the part's instances joined as the circuit joins
them; and its pins are of the nets that cross its cut alone
(`messages::subcells_of`, `instances::own`). It stands on its own axis, its x =
0, where its part has one, its rows' real one, as a block's cell does where its
module declares pairs. Turned a quarter, it stands as a child block's cell does:
its pins, its bound by layer and its abutting edges turn with it, a rail pin
that the turn stands upright is crossed by a wire on a track and continued by a
column, as a turned cell's is ("A wire or a strap on a cell's rail pin's own
layer continues the rail from its ends, ..."), and its axis, which then lies
across, leaves it standing by its box's middle, its row with no axis, so that a
`mirror_x` lists those of its pins that have no image, as it lists a turned
cell's; the flatten turns its records with it (layout_library.md, "A layout
flattens each subcell ..."). But one that owns both members of a pair that the
schematic declares, symmetric or mirrored (`Subcell::paired`), is refused a
quarter turn for good, by its own reason (`PAIRED_TURN`), as the turn would lay
the axis that it mirrors the pair about across its row's
(proposals/done/stick_hierarchy.md, "Symmetry across a cut"). One that draws a
MIM capacitor or a resistor stands turned too, the flatten composing each one's
own turn with the subcell's, which LVS's reference and the extraction read
(layout_library.md, "A layout flattens each subcell ..."). A name that would
mean two things is refused: a subcell named as an instance or another subcell,
its cell named as a module or a block's cells, and a part that owns an instance
that the circuit lacks. The pairs' check reads it as transparent too
(`rows_inputs::check_pairs_among`): its row draws what its part owns, each pair
of it mirrored where its part has an axis, and a part without one that owns a
device of a pair is refused, whatever its own rows' check found of rows without
an axis, which checks no common centroid row. A pair that a subcell draws in
part, some units of a member (proposals/done/parallel_passives.md, step 3b), it
is credited with where its part states that it pictures the pair about its axis
(`Part.pictured`, the plan's): its own rows that draw units of a member are
mirrored rows of units, which its own rows' check holds to the pair, and each
callee that draws units of either pictures it, alone in its row of cells and
turned no quarter, one of the two at least. A subcell's credit joins the
drawing's own images last, so that a member that the drawing's own rows picture
is held to the schematic's pair as they picture it, whatever a tile pictures: a
row `C1 C3 | C2 C4` beside tiles of C1 and C2 and of C3 and C4 is refused. Once
a subcell that a drawing places draws units of a pair's member, every
contribution in the drawing pictures the pair about the one axis at the
drawing's x = 0, each refused naming it: each such subcell, by its part; each
row of capacitor units that draws units of a member, mirrored; and no such row
that `images` pictures top to bottom, about an axis across the frame, the
refusal naming the subcell too. Where no subcell draws units of a member, any
one row that pictures the pair answers for all, as before. The call tree holds
that each drawing that draws units of one member draws as many of the other
("The rules that hold a call tree of subcells together are one crate's, ..."),
and the rows' refusal in a subcell's run names the subcell, as one function
draws several tiles (`tile(g)`) whose source lines don't tell them apart.
*Rejected:* crediting a subcell that draws a pair in part, as one that draws it
whole, by owning both members (a placer would trust a tile's own rows' check,
which reads nothing of the placer's other contributions, and the plan's
statement is one record that every placer reads); `images` beside a tile (the
rows' axis across the frame and a tile's at the drawing's x = 0 are two axes,
whose evidence adds up to no one picture of the pair); a pair whose members
stand in two tiles, and tiles in a grid about one axis (two subcells are two
solves, and nothing holds a point of one against one of the other: the
proposal's "Left for later"). A subcell's own rows are placed of the block's
whole circuit and checked against its whole symmetry, its part being a cut of
it, not a circuit, but not of the block's stated pins (`place_rows --part`). Its
drawing holds the subcell's cell where the rows put it through `finish`'s
checks, and flattens it last (layout_library.md, "A layout holds each subcell of
its stick diagram placed through `finish`'s checks, ...", and "A layout flattens
each subcell of its stick diagram as `finish`'s last step, ..."). *Rejected:*
the placements in placed.proto's `Row` (the lowering never looks inside a cell,
and its input holds nothing that only the placement's caller reads:
proposals/done/rows_in_rust.md, "Not chosen"); a subcell's nets named after it,
`<def>/<net>`, as a block's private nets are (they are the block's own, which
its wires join outside the subcell); a circuit of the subcell's own in the
request (a part is a cut, never a circuit, and the instance and module that the
placement makes of it are the request's alone); a subcell's axis by a module's
pairs (it has no module; its part says whether its rows have a real axis); the
cells' shapes among the rows', as a passive row's are (a cell is drawn once, in
its own cell, which the parent places; the drawing step would draw them again in
the parent's); a bound that stands for every layer, as an object of no layers
does (a parent's wire couldn't pass over a block on the routing's metals, as the
buffer's joins pass over the inverters' `m3` and `m4`), and a bound of no layers
as empty `layers` (every layer to the lowering, a keep-out of the whole row) or
as no bound (an order that names the row would name nothing); a cut read as an
object only where a cell named it (a cut between two metals that a cell read as
objects would be in neither its bound nor its objects); a box of each net's
metal on the routing's metals, as a passive row's `metal.<row>.<net>` (an
L-shaped wire's box would keep the routing off where nothing is drawn); only the
arrays' space between two cells' cuts (a cluster at the ordinary space within
the reach of another cell's array joins it, and its cuts are then held to the
arrays' space, at which no cell drew them); the array rule in
`spacing::clearance` (`Layout.side_by_side`, until the proposal's step 9 deleted
it, would have moved the blocks that parents in Python placed); an object's wide
metal by the merged metal in `spacing` (its other callers' layouts, Python's
`Layout.side_by_side` goldens among them then, would have moved) or by the
merged metal's own width (a reading of its own, which could fall short of the
decks'), or by each cell's widest shape (wide metal of several rectangles would
read as narrow); the arrays' reach wherever two cells' cuts face (two facing
pairs of cuts, which can't make an array, would stand 385 nm apart where 310 nm
holds); one check at the ordinary place (the move that it asks for can make an
array on another layer, its cuts then under the arrays' space); the decks'
closing modelled (a reading of the cores of its own, which could fall short of
the decks' wherever it read them otherwise, for a few nanometres on clusters
that cells rarely draw); finding a cell by its generator and parameters, as
`Layout.instance` did (a diagram's chain has neither, and the module names the
cell); a pin's net as the child's own port (the routing joins the layout's
nets); `turned` as a proto map (its entries' order is no message's, where a
mapping is a repeated field of entries in its order, as placed.proto keeps
them).

**A row of cells records the matched groups of the blocks that it places, each
MOSFET member with its gates, and every channel that its cells draw, by
provenance, each by the cell that holds it, for the lowering that routes over
them.** The lowering finds a matched device's gates among the shapes drawn
before the routing by its gate's and its diffusion's nets
(`fingers::channels_at`), against the request's own module, so a child's groups
were never in view, and a child's finger whose three nets the parent joins to
one of its own MOSFET's terminals would be taken for that MOSFET. The rows' step
already reads each placed cell and its module at every depth, and names its
nets. So it gives placed.proto's `Rows.matched_groups` and
`Rows.placed_channels` (rows/matched.rs, read as `instances::own` flattens each
cell), which the lowering's request carries (draw/lowering_request.rs's
`request_rows`, rows_messages.rs). It reads the block that a row places and
every block inside it, and the blocks that a subcell's cell places, at their own
paths, never the subcell's own drawing, whose devices are the layout's and whose
gates the block's lowering finds among its own shapes already. A group is
recorded where its block's module states it, asks for no unrelated conductors or
for equal metal coverage, and has two MOSFET members or more, as the lowering
holds a leaf's (`intent_groups`); groups are module-local, so none spans a
child's boundary. Its name is the matching test's, "XC:M1/M2", and its members
are all of it by their paths, as a waiver names a group whole. Each MOSFET
member gives:

- its terminals' nets in the layout's names, as the matching test measures a
  placed group (`Nets`): a parent only joins a child's nets, so a conductor
  unrelated to a member may become related there, never the reverse;
- the cell that holds it: "XC" for "XC/X3/M1", and the subcell's block by its
  own path;
- its row, whose frame `Rows.rows` gives;
- its fingers' channels where the rows put them, every transform composed.

The channels are recognised in the block's own cell, among the shapes that its
own drawing drew, in its own nets, against its own module's MOSFETs and its
cell's dummies, as fingers.py recognises a placed cell's (`fingers::finger`): no
name of the layout's enters, so no finger is taken for another block's. A member
whose channels number other than its fingers times its multiplier is refused,
naming the group, the member and the cell: the matching test would fail on it
too, and the lowering couldn't hold what isn't found. The placed channels are
every diffusion shape of no net that a cell's blocks draw, recorded by the
drawing that drew them before any device is recognised, so a dummy's and the
fingers of parallel devices that can't be told apart are among them, which
`channels_at` drops and which could still match a parent's MOSFET by their nets.
Both stand where the rows stand and move with their row when the rows are placed
again at a decision's gaps. *Rejected:*

- the child's cell recording its own gates at its `finish`, in a field of
  `Geometry` (it moves the records golden of every block with a moderate or
  precise group, duplicates what the rows' step reads, and a cell drawn
  elsewhere couldn't give it);
- the lowering recognising a child's fingers itself, with the child's module in
  the request (the lowering looks inside no cell, and the request would carry
  whole modules that the rows read already);
- recognising a child's fingers in the layout's names (the misidentification
  above);
- the layout's own gates as those outside every placed block's box (it infers
  provenance where the placing step can record it);
- each request shape's drawing as a field of `ledare.Shape` (every request
  changes, and the shape keys the lowering's owners and objects, for what only a
  placed block's channels need);
- records of a subcell's gates (each gate would have two sources, and nothing
  new would be held);
- the placed channels as recognition gives them (it drops what could still be
  misread);
- one record per gate (a waiver names a group whole, its passive members too).

**At a seam between two cells, each pair of their shapes keeps the largest space
that any rule asks between their layers, whatever their widths, nets, overlaps
or merging, but a MIM capacitor's bottom plate's space, which the plate's own
metal alone keeps, and none between two fill markers of cells that one
`exclude_fill` groups, each within its cell's stated areas.** A row of cells
places a cell past the cells before it (rows/instances.rs) where, besides
`spacing::clearance`, every shape of it stands from every shape of theirs that
it faces, nearer vertically than that space, the space between their two layers
(rows/seams.rs, `seams::space`): as the decks read layers, by GDS layer, so that
gf180mcuD's diff and tap are one layer, COMP, and a resistor's body is poly; of
the descriptor's figures, a layer's least space, its wide metal's whatever the
metal's width, the relaxed space at which the layout draws metal, a cut's and
its arrays' space, a rule's space between two layers either way, and a MIM
capacitor's top plate's space from another and from its plate's cuts; and the
spaces that the decks ask beyond those, each entry citing its rules, which each
PDK's descriptor states (`LayoutRules.seam_spaces`;
decisions/pdks_and_tools.md). A MIM capacitor's bottom plate's space from other
metal of its layer is the one rule read by the shapes, not their layers alone: a
shape of a piece of metal that holds a shape under a top plate keeps it, the
plate merged as the decks measure it, read as `spacing::capacitor_spaces` reads
a plate (`stacking::bottom_plates`), and no other metal of the layer, though its
cell draws a capacitor; a row of cells' bound keeps it so from the routing too
(`instances::bound_spaces`). Held of every m3 shape of a cell that draws a top
plate, it parted the DAC comparator's arrays' two top-plate columns on sky130A,
which its meet puts 0.97 um apart, by 1.2 um, where KLayout holds capm.2b_a from
the plate itself. Two cells that one `exclude_fill` groups, a diagram's
statement that the rows' declarations carry (`Declarations.fill_groups`, rows of
cells' instances and passive rows' devices), keep no space between two fill
markers on one layer, the PDK's fill exclusion and its stated fill exclusions
(gf180mcuD's NDMY and PMNDMY, sky130A's waffle drops), each within the areas
that its cell states, the shapes of the PDK's first stated fill exclusion, as
draw/finishing_checks.rs's `stated_areas` reads a placed block's, side by side
and one above the other (`instances::fill_tags`, `beside_cells`,
`Cells::fills`): An `exclude_fill` of placed blocks alone draws the PDK's fill
exclusions over the box of each cluster of its members' stated areas, an area or
a cluster joining another whose box stands nearer than the fill exclusion's
space (layout_library.md, "A block states where the foundry's fill is kept out,
..."), so that two such markers nearer than the space have their areas nearer
too, of one cluster, and the statement draws its box, which covers both; a
statement that also names passive devices draws one bounding box over all of its
blocks' stated areas and its passive rows' drawn bounds. `finish` checks the
fill exclusion's space on every shape of it that the cell and its blocks draw,
merged, notches included, so that a break of DE.4 among them is refused before
its DRC; a block drawn elsewhere, an external GDS, is left to DRC at sign-off
(`fill_exclusion::crowded`; layout_library.md, "A block states where the
foundry's fill is kept out, ..."). The placement waives the space only where it
shows the layer keeps it, never nearer, though sometimes further than it need:
side by side, a cell's markers keep the space from that box over the cells
before it (`instances::bridges`), but its group's own, and a cell of a group
waives the space only where the box that its group then forms or grows, an area
joining a cluster near its box as the statement joins it, stands the space from
every other shape of the fill exclusion that the placement knows: those among
the cells of no group, of another, or beyond its cell's areas, and every other
group's box; one that touches or overlaps it counts as nearer, as a merge alone
doesn't show the merged outline free of notches, which the placement doesn't
measure. Else it keeps the whole space (`instances::waiver_holds`; Sol's cases:
an ungrouped marker over [0, 5] x [50, 55] um and a group's over [6, 11] x \[0,
5\] and [25, 30] x [0, 55], whose box would stand 1 um from the first; and one
group's box over [0, 5] x [0, 55] and [5, 27] x [0, 5] and another's over \[28,
33\] x [75, 80] and [47, 52] x [25, 75], 1 um apart). In a mirrored row, whose
two cells at mirrored places are images of each other but may be of different
groups, a cell stands as far as either half asks: each check of a right cell
runs again with every cell taking its image's group, which is the left half's
check reflected (`instances::mirrored`; Sol's case: a pair 6 um wide under NDMY
5 um wide on each side, the right pair alone a group, which the waiver would
stand 1 um apart, and so its images, of no group). Every cell that it places is
wholly in its request, as it refuses a cell drawn elsewhere. One above the
other, the placement doesn't foresee the box, and stacked rows rely on `finish`.
A cell of no group, or of another, and a marker beyond its cell's stated areas,
as a MIM capacitor's own NDMY over its bottom plate, which no statement's box
need cover, keep the whole space; DE.4's 20 um held the DAC comparator's arrays'
NDMY apart on gf180mcuD, where `exclude_fill(arrays)` merges it. A rule that
measures a shape within a layer, as a gate within poly, a poly contact within
its contact or an unsalicided poly within its salicide block, is held between
that layer and the other, as a shape within a layer stands at least as far from
another as the layer does; a rule of a cell's derived shape that grows past its
layers, as sky130A's bottom plate sized from the top plate, by the layers that
the cell's own rules make enclose it; and a rule whose shapes only one marker
makes, where the marker reaches past them, as a poly resistor's poly, which is
resistor poly wherever it touches poly.res or RES_MK, where either side draws
the marker (`SeamSpace.when`); else always. A marker that makes a shape of its
own rules of what it touches, as poly.res makes resistor poly of all the poly
that it touches and gf180mcuD's RES_MK, SAB and RESISTOR make resistor poly of
implanted poly, keeps from the other cell's shapes of that layer the space that
its rules ask of what it makes (poly.res 0.48 um from poly, RES_MK and SAB 0.6
um, RESISTOR 0.4 um), so that it touches none of them and no cell's shape is
ever its neighbour's marked shape; the scoping by `when` then holds for the
cells' own shapes. This assumes that a parent draws no marker over its children:
it draws wires. A rule whose requirement within a cell tightens where another
layer stands near holds that layer from the other cell's shapes at the distance
that tightens it: gf180mcuD's PP.5d II, a P+ implant within 0.43 um of an n-well
extending 0.16 um past its COMP, holds nwell 0.43 um from pplus; NP.11 and
PP.11, no butted implant within 0.43 um of an n-well edge, and NP.3c, whose 0.16
um space selects PCOMP outside an n-well within 0.43 um of it
(third_party/drc/gf180mcuD/sections/implants.drc), hold by nwell's 0.43 um from
COMP; NP.5d and PP.3c measure within a cell's own well, which nwell's space
keeps from another's; sky130A has none that reaches across a seam. The via
arrays' reach is the cuts' fixed point on top ("A row of cells places the
schematic's instances ..."). An over-spaced pair is safe; cells that must stand
tight against each other state it, edge to edge (`abut`: "Two cells of a row of
cells stand edge to edge where both abut there, ..."). The rules held, audited
from both decks' rule ledgers (third_party/drc/sky130A/rules.txtpb,
third_party/drc/gf180mcuD/rules.txtpb) and the decks themselves for the figures
that the manuals give as N/A, each at its figure, and held so by seams_tests.rs:
on sky130A, nwell.2a, difftap.3, .7, .9, .11, poly.2, .4, .5, .6, .9, rpm.2, .6,
.7, varac.4, .6, n/psd.2, .7, npc.2, .4, licon.2, .2b, .2c, .2d, .5b, .9, .10,
.11, .13, .14, ct.2, li.3, capm.2a, .2b, .2b_a, .5, .8, .11, m1.2, .3a, .3b,
via.2, m2.2, .3a, .3b, via2.2, m3.2, .3c, .3d, via3.2, m4.2, .5a, .5b, m5.2,
via4.2, and of the manual's assumptions FOMCDSP, NWMCDSP, RPMCDSP, P1G, P1MCDSP,
NPCMCDSP, PSDMCDSP, NSDMCDSP, LICM1SLCDSP, LI1MCDSP, CTM1CDSP, MM1CDSP, VIMCDSP,
CAPMCDSP, MM2CDSP, VIM2CDSP, MM3CDSP, VIM3CDSP, MM4CDSP, VIM4CDSP, MM5CDSP,
PFDSE, PFTSE, NPNWLU, NWPTS, DPTS and PNPTS; on gf180mcuD, at its LV figures
(the descriptor draws no Dualgate), NW.2a, NW.2b, DF.3a, DF.16, DF.17, PL.3a,
PL.5a, PL.5b, NP.2, NP.3a, NP.3c, NP.4a, NP.4b, NP.7, PP.2, PP.3a, PP.3c, PP.4a,
PP.4b, PP.7, SB.2, SB.3, SB.4, SB.5a, SB.5b, SB.14a, SB.14b, SB.15a, SB.15b,
CO.2a, CO.2b, CO.7, CO.8, Mn.2a, Mn.2b, Vn.2a, Vn.2b, MT.2a, MT.2b, PRES.2, .3,
.4, .7, .9b, LRES.2, .3, .4, .7, .9b, HRES.1, .3, .5, .6, .8, .12b (RES_MK 20 um
from RES_MK, whatever its size, as the pinned deck reads a large one by its area
and edge length alone), PP.5d, NP.11, PP.11, MIMTM.1, .5, .6, .9, DE.4 and
LPW.2b. Set aside, of the ledgers' spacing entries: those of a layer that the
descriptor doesn't draw, which no layout of Ledare's has (deep nwell, sky130A's
hvi, uhvi and vhvi and their devices, hvtp, hvtr, lvtn, ncm, tunm, hvntm, pwbm,
pwde, nsm, the areaid markers, pads, redistribution and polyimide, fuses, vpp
capacitors, photodiodes, blockages, fill and mask layers; gf180mcuD's DNWELL,
Dualgate's MV figures, LDMOS, MVSD and MVPSD, NAT, ESD, OTP, YMTP, SRAM, EEPROM,
Schottky and BJT markers, fuses, guard ring markers, pads, fill and slots);
those that set no least space between two shapes (maxima, a minimum and maximum,
centres, enclosures and extensions, notches, latch-up tap distances, extraction
distances, merging notes); a relaxation within named cells or areas (sky130A's
licon.11a to .11d, li.3a, the core figures), which the rule it relaxes holds;
another back end's figure (sky130A's assumptions for TNV, S8TM and TLM, past its
configured via2 and m3); and one that neither a deck nor the manual gives a
figure (sky130A's x.20, of pins). What no table of pairs holds, and the checks
that catch it: DCF.8b and DCF.11b, a row of dummy COMP or a tie between a large
RES_MK or NDMY and transistor channels, which another cell's transistors beside
the marker can need, and the notches that a parent's wires bridging two cells'
shapes make, the block's DRC of the composed cell; gf180mcuD's LU.3 and LU.4,
whose most distant tap shortens from 50 um to 30 and to 15 um as an n-well comes
within 2 and 1 um of NCOMP outside it, which another cell's well or a pair
within it can do to cells clean alone, Ledare's own flat tap-distance check of
the finished cell (`tap_distance`; signoff.md, "The tap distance is the furthest
point's, ..."), not DRC; and gf180mcuD's density, which a window of several
cells sets, the whole die's physical verification, as the block's DRC runs the
PDK's deck without it (third_party/drc/gf180mcuD/decks.txtpb,
`decks=all,-density`). A seam floor for LU.3 and LU.4, nwell 2 um from COMP,
wouldn't hold them: a pair within another cell, an n-well 0.8 um from NCOMP,
still enters a device's 50 um window. *Rejected:* fixing each seam case as a
review found it (five rounds: arrays, wide metal at a threshold and at a stub, a
MIM bottom plate's strip, a poly contact beside another cell's implant), which
`spacing`'s readings per shape miss: its wide metal by each rectangle's width,
its capacitor space only from what overlaps the top plate, and no rule between
an implant and a contact; the extras as the descriptor's `rules` (every other
reader of them, the lowering, the rows' stacking and then `Layout.side_by_side`
among them, would keep them, and their layouts and goldens would move); the
decks' derived layers read exactly (a reading of its own per rule, which could
fall short where it read one otherwise); a marker's rules always (poly 0.48 um
from poly at every seam on sky130A, 0.6 um on gf180mcuD); a MIM capacitor's
bottom plate's space for every shape of its layer where either side draws a top
plate (above: the DAC comparator's arrays); a fill marker's space between every
two cells (the DAC comparator's arrays, 20 um apart on gf180mcuD, where
`exclude_fill(arrays)` merges their NDMY over the gap); none between every two
markers of a group's cells (the statement draws no box where its members' stated
areas stand 20 um apart or more, and covers only their box: two cells' own MIM
NDMY facing across 1 um, their stated areas further back, would have been placed
so and failed DE.4, commit 25a95b335); the waiver wherever a group's markers are
covered, whatever the box that it then draws stands near (Sol's first case
above, Sol's re-check of commit 25a95b335); a box held from the cells' markers
alone (Sol's second case); a marker that touches the box taken as merged and so
clear (the merged outline can hold a notch); a mirrored row's waiver read from
its right half's groups alone (its images, of other groups, would stand as near
unmerged, Sol's mirrored case); the rows' placement reading `exclude_fill` from
the drawing (it places the rows before the drawing states it, and the build's
rows step reads only the declarations).

**A mirrored row of cells' halves are mirror images about the axis, each two
cells at mirrored places one cell, one of them mirrored and each turned the
other's way; a lone cell whose module declares pairs stands with its own x = 0
on the axis, unless it is turned a quarter.** rows/instances.rs places a
mirrored row's right half from the axis out: each cell first where the one
before it ends, or at the axis, then as near the cells placed before it as the
rules allow, as cells side by side stand (`spacing::clearance`, and an array's
reach between their cuts), then as near the axis as the rules between it and its
image allow, half of their clearance each, snapped up to the grid; and then
against the cells before it and its own image together, as the finished row has
them, further where their cuts would only then join into an array, a whole move,
again until no cut layer asks for more: four cells of a column of four via2
cuts, two a half, would each see 8 or 12 cuts as they were placed, and the
finished row a 4 by 4 array whose seams stood under gf180mcuD's arrays' space
(commit f7532956b). Its image, the left half's cell at the mirrored place, is
the same cell placed by its own orientation at the mirrored place. The row
states both orientations, and the placement holds them to mirror images: of the
two, one in `mirrored`, and the left turned by 360 degrees less the right's
turn, as a mirror image turns the other way; it refuses a pair of other cells,
both or neither mirrored, or turns that aren't each the other's ("XP and XN
stand at mirrored places, but neither is mirrored: ..."). So the rows' pairs'
check reads it as it reads a row of resistors (rows.md, "A row's axis mirrors
the schematic's pairs."). A row without `|` of one cell whose module declares
pairs, symmetric or mirrored, has its axis at its x = 0, where the fill takes a
block's axis to be (fill/mirrored.rs mirrors a block's fill about it); it stands
with that x = 0 on the frame's axis, not its box's middle, which differs where
the cell has a column or a frame on one side, so that its own symmetry holds
about its parent's axis. Turned a quarter, its axis lies across, and it is
centred as any other cell; a request that doesn't give its module is refused, as
its pairs can't be read. *Rejected:* the image drawn as the right cell's shapes
mirrored, whatever the row states (the row writes what the drawing step places,
and which of a pair is mirrored is the diagram's to state, as a row of
resistors' `flipped` is); refusing halves that aren't mirror images only in the
pairs' check (it reads the schematic's pairs, which the DAC comparator's arrays
are, but a wrong half is wrong whatever the pairs); halves at a stated distance
from the axis (the rules give it, as for resistors); a lone cell's axis found
from its shapes (a cell symmetric about another x, as one with a column on a
side, would stand off its own axis, which only its module's pairs state); a cell
with an axis in a row of several standing on it (a row has one axis, and a cell
on it between two halves is an open question of
proposals/done/stick_hierarchy.md).

**A meet places its `b` row, or that row's half with its image, across so that
the middles of its pins on its net stand at those of its `a` row's, and joins
them by touching across a pinned gap, its exception from the rules its pins'
conductors' metal alone, each pin's shapes and its net's metal merged with them
on its layer; the placement refuses a meet that can't be met, or that it can't
prove legal.** `Declarations.meets` holds a stick diagram's
`meet(contact_set(comparator, "topp"), contact_set(left(arrays), "topp"))`
(proposals/done/stick_hierarchy.md, "The DAC comparator"), each set the pins of
a row of cells, or of a mirrored row's half, on one of the layout's nets.
rows/instances.rs's `met` places each row that meets move once the rows that its
meets read stand, by the one move that puts each of `b`'s pins, left to right,
with its middle across at the middle of `a`'s, as the DAC comparator's Python
placed its arrays under the comparator's inputs, pins at one place paired by
their layers whatever order their cells record them in; a row without an axis
moves whole, and a mirrored row's half moves with its image the other way, so
that the two meets of its halves, as the DAC comparator's, must move them as
mirror images. It refuses, after the meet's source and its code: a row that is
no row of cells of the frame, a meet of a row with itself, two nets (touching
would short them), a half of a row without an axis, a mirrored row whole as `b`
(it would leave the axis), a lone cell standing on its own axis moved off it
(the axis holds the cell's symmetry about its parent's, so the meet moves the
other row), meets that place rows each by another, sets of no pins or of unlike
numbers, pins on two layers (touching joins one layer's metal), pins spaced
unlike, middles an odd number of grid steps apart, two meets that move one row
or half differently, a mirrored row's halves moved other than as mirror images,
and halves moved nearer than their boxes or the rules between their shapes
allow, as the Python refused arrays that overlapped; then rows that aren't
neighbours, a gap between them that the layout doesn't pin, which a lowering
could widen, and, once the rows are stacked, pins that don't touch, as where a
pin doesn't reach its cell's edge or the rules between the rows' other shapes
keep them apart, and the pins' metal that doesn't join the other row's, read
merged on each layer alone, as the decks merge a layer's metal
(`instances::seam`): on each layer of the meet's pins the two rows' metal of
them joins, pins that no metal backs joining nothing, and leaves no gap under
the layer's space between them that nothing of either fills, a notch, corner to
corner too, the space the most of each shape's own and the seam's table's for
the layer, nor crosses the seam in a neck, over a stretch of edge shared, merged
along its line, shorter than the layer's least width (gf180mcuD: an m3 bar of
each row, offset so that they share 100 nm, its pins those 100 nm, under M3.1's
280), which the drawing step checks again on the drawn cell, on the meet's net's
merged metal there, every shape of it, those that cross the seam among them, so
that a pad that ends at the seam within a wider route adds no neck of its own
(draw/applied.rs, `necks`); metal of two layers keeps no space between them, and
a rectangle that another of its row's covers adds nothing; and metal that the
meet joins, every cell of its two rows where it stands, merged across the seam,
that asks more than a piece of one of its cells' within it
(`stacking::joined_more`: wide metal of narrow pieces, a MIM capacitor's bottom
plate of metal that isn't one, a layer that the seam's table holds further with
the cells' layers together), which that cell kept from its other metal only by
its own pieces (gf180mcuD: two m5 plates 11 um across and 5.5 tall join along
their long edges into wide metal, and a stub of one would stand 510 nm from its
cell's pad, under MT.2b's 600). The author asks for the join, so the placement
refuses it rather than fall back. The stacking keeps no space between the meet's
pins' metal ("A row of cells stacks by the rules between its cells' shapes and
the other rows' where they face, ..."), every shape of each pin's conductor on
its layer: a shape that the pin overlaps, and every shape of its net there
merged with one (`instances::pin_metal`), as the strips that a cell's own
lowering draws beside a line that it widens under gf180mcuD's G13, outside the
pin (the CDAC's top-plate column, 280 nm wide as its pin, to 310), which as
other metal would keep the relaxed 310 nm from the comparator's input pin of
their own net, the rows 310 nm apart and the pins not touching. Every other
shape of the two rows keeps its space, so that
`exact_gap(comparator, arrays, 0)` can hold, and the meet's own check reads the
same metal, so that a pin's conductor that stops short of the seam, as a bar on
its stem under the other row's wider metal, is refused there for its notch. A
meet has no Python of its own: only a diagram states one, and the drawing
program sends a message's meets to the placement's request beside its rows, as
`place_rows` does, so that the drawing step places a diagram's rows as the
build's step does, and again with the rows that a lowering moves. *Rejected:*
`aligned` (Stick joins only what is written, and the pins join by touching:
proposals/done/stick_hierarchy.md, "The DAC comparator"); a meet that moves `a`
too, or both rows towards each other (one row stands first, which the meet
names); the pins' edges aligned rather than their middles (an input pin and an
array's column of other widths stand centred, as the Python placed them); a move
rounded to the grid (a mirrored row's two meets could round apart, the pins off
each other's middles); the gap implied by a meet (the diagram states each gap,
`exact_gap`, which the refusal asks for); a meet checked only once drawn (the
drawing step checks the drawn pins too, but the placement refuses before a
solve, with the meet's source); the exception for the metal within a pin's
window alone, the rest of its shapes and of its conductor keeping their space (a
line that its cell widened beside its pin under G13 parted the DAC comparator's
rows on gf180mcuD, 310 nm apart); the CDAC drawing its pin as wide as its
widened line (every child whose lowering widens a pin's line, or draws its net's
metal on it, would have to, and the pin is what the child states, before its
lowering widens it); the exception for every shape that a pin overlaps with no
check of its notch (a bar on a pin's stem that stops short of the seam, facing
wider metal of the other row, would leave a notch under the space: the review of
Commit f7532956b found one of 200 nm against gf180mcuD's 280); each pair of
rectangles taken alone (it refused a legal meet whose m2 and m3 pins joined but
stood 50 nm apart across the layers, and a rectangle within a pin that another
covers, stopping short of the seam: the re-check of commit f7532956b); a piece
of the merged metal joined, or a space apart, alone (a column that joins, a bar
beside it stopping short of the seam, leaves a notch within one piece); a
closing of the merged metal by a square of the space (a square slips past a
diagonal gap, which the decks' Euclidean checks find).

**A row of cells stacks by the rules between its cells' shapes and the other
rows' where they face, each pair at least the seam's largest space between their
layers, against every row below from which a row of cells may leave it nearer
than its neighbour, with no space between the metal of the pins that a meet
joins.** Rows of transistors and taps and passive rows stack by each layer's
highest and lowest edges whatever their place across ("A row of resistors is
centred on the axis, ..."): safe, and near for rows of one outline, but a cell's
metal near its top at one side would keep the whole row above apart, and the DAC
comparator's arrays, whose top plates' columns reach their top edges, couldn't
stand at the comparator's bottom edge, where its Python placed them, unchecked
(proposals/done/stick_hierarchy.md, "What the code does today"). So where a row
of cells is either of two rows or stands between them, the stacking
(`stacking::cells_gap`, `faced`) places the upper as near as
`spacing::clearance_above` allows, the vertical twin of the clearance that
stands cells side by side, from each such row below it, not its neighbour's
alone, as a thin row of cells leaves the rows either side of it as near each
other as its height (three gf180mcuD rows of cells 440 nm tall, m5 in one place
in the first and the third, would have left those 440 nm apart against the 600
nm that m5 keeps across a seam, MT.2b's):

- shapes of the two rows nearer each other across than a rule's space keep it
  upwards;
- each pair of their shapes that face keeps the largest space that any rule asks
  between their layers, the seam's table that cells side by side keep ("At a
  seam between two cells, each pair of their shapes keeps the largest space
  ..."), the layers present those that either row draws, a row of transistors'
  or taps' implant and well among them (`seams::clearance_above`): a split MIM
  bottom plate's strip at a row's top keeps sky130A's capm.2b, 1.2 µm, from the
  next row's metal3, a poly contact keeps licon.9's 0.11 µm from a tap row's p+
  implant below it, and a wide plate's stub MT.2b's 0.6 µm, either way;
- a row of transistors' or taps' implant and well among them as `edged` draws
  them, across every row of transistors and taps of the frame, which is wider
  than a narrow row's own at the end of a wider run, and kept out of the cells'
  boxes, as no rule spaces n+ from p+ and the row of cells is outside wells;
- cuts that face across the seam on a layer whose PDK holds an array's cuts
  further apart keep more than the array's reach, whether or not they would join
  into an array (`stacking::clear_of_arrays`, ungated, as cells side by side
  take it gated), every cut layer checked again where each move puts the row, on
  the grid, until none asks for more: a lowering may widen the seam, and a wider
  seam widens a cluster that it doesn't part, which can make an array of one
  that a gate passed (R2a's re-check: a 15 nm move widened a 16-cut via2 cluster
  from 1.81 to 1.825 µm, an array then); parted past the reach, no widening
  joins them;
- a passive row's drawing keeps its clearance from its box as before; and a gap
  below 0 is none, as the rows' envelopes, a row of cells' its cells' boxes,
  mustn't overlap.

The metal of a meet's pins in the two rows, each pin's conductor on its layer,
keeps no space from the other row's on its layer, as one conductor, and the
rules between two layers from the other row's on the other (`Cells::joined`:
touching joins one layer's metal alone), so that the rows stand edge to edge
where only those face; every other shape keeps its space, and the meet's check
refuses the joined metal where it doesn't join ("A meet places its `b` row,
..."). The lowering widens the gaps and keeps each at least its least, which in
a stack where a row keeps the rules from one beyond its neighbour is the gap as
placed (the next entry): wider, the rules still hold, and the cuts across a seam
only part. A row below that stands further beneath the row than any of these
reaches is read for none of them (`stacking::Window`): its highest shape and its
envelope's top below the row's lowest by at least the most that any of them asks
between two of the frame's layers (the seam's space between every two of them,
which holds every space that `spacing::clearance_above` reads, a bottom plate's
space, each drawing's clearance and the cuts' arrays' reach) ask it no higher,
and the row only moves up from there. So a stack of rows of cells costs the rows
near each row rather than every pair of rows, shape by shape: a capacitor array
stacked as sixteen rows of cells, a tile of two rows of units each, by a
parent's pinned gaps, compared all 120 pairs of those rows, which took over two
minutes. Every row stands where reading every row below puts it, and a stack is
refused where that refuses it, wherever the rows' coordinates and the PDK's
figures that the stacking reads are within the placement's reach ("The placement
moves no row or frame further than 2^53 nm ..."), as every layout's and every
PDK's are, so that no sum of either reading passes 64 bits: the window reads
every row where a row's coordinate or a drawing's clearance passes the reach, or
where a rule of the frame's layers that reading a row could fail on fails; and
it reads a row that it would pass over where the sums that reading it makes
could pass the reach (rows/stacking_tests.rs compares generated stacks both
ways); every golden is as before. Past the reach in a PDK's own figures, which
the window doesn't check, either reading may panic where the other doesn't, as
the window reads the rows' shapes before the stacking reaches them. Two rows
that the stacking reads cost the shapes at their seam, not every pair of their
shapes: the rules' clearance (`spacing::apart`, which `clearance_above` reads
for two rows and `clearance` and `clearance_joined` for two cells side by side)
reads an obstacle only where it stands within the largest space that any pair of
the two sides asks of the other side's nearest, as one further asks for no move,
and of those only two within that space of each other across, whose candidates
an index of the second side's near obstacles' ends across gives
(`geometry::Intervals`, as the seam's table reads its sides, `seams::apart`:
every such obstacle and perhaps others, each pair then read as it was); a top
plate's projection, which holds a shape under its edge wherever the shape lies,
reads every near shape of its layer. Each move is the one that reading every
pair asks for, and each refusal that reading's, as every layer's rules are read
before any pair is (spacing_tests.rs holds the search to a copy of the reading
of every pair over generated sides on both PDKs, at a space exactly and a nm
nearer, on ends that run backwards and across 64 bits, and counts the pairs read
between two arrays). A downstream capacitor array of sixteen leaves of some
15,700 shapes each, four to a row of cells, read some two billion pairs for each
two rows that it stacked: evaluating its script took 72 s, all of it there, and
4 s with the search, its drawing byte for byte the same. *Rejected:* each
layer's extremes for a row of cells too (the DAC comparator's arrays could never
meet its inputs); the clearance between every two rows (it would move the
goldens of rows of transistors that no row of cells stands beside); the
neighbour alone (above); a row's own width for its implant and well (a child's
well facing only the wider row's part of the drawn well came within gf180mcuD's
1.4 µm well space: commit f7532956b); a meet's net counted as one conductor
throughout (the net's other metal, nearer than the space, would notch: DRC
measures space between shapes, not nets, as layout_library.md's "Blocks side by
side are as close as the rules between their shapes allow." says); one pass over
the cut layers (a move that parts one layer's cuts may leave another's joined
under its array's space); the array gate across rows, as cells side by side keep
it (above: no bound of the lowering's could say "this near, or past the reach");
the neighbour alone across a gap that a statement pins (a pin holds the gap in
the lowering, not the rules from a row beyond the neighbour, which a thin row
leaves as near as its height); a fixed count of rows below (a tall stated gap or
a thin row moves the rows that can ask anything, which only their distance
says). Two rows of cells stand edge to edge, across a gap pinned at 0, where
every two of their cells that face abut ("Two cells of a row of cells stand edge
to edge where both abut there, ...").

**Two cells of a row of cells stand edge to edge where both abut there, after
their placements, and the seam between the two holds; two rows of cells, across
a gap pinned at 0, where every two of their cells that face so abut, each pair
on its own; a cell's `abut` is its author's promise, as layout_library.md
defines it.** A cell records the edges at which it abuts its neighbours
(`Geometry.abutting`, in its own frame: layout_library.md, "A cell states that
it abuts its neighbours, ..."), which the rows' placement reads with its cell
(rows/instances.rs) and takes where the cell's placement puts them, mirrored
about x then turned, as cell.proto places its points (`Side::placed`): so a cell
turned by 180 faces its neighbour on its left with its own right edge, and one
turned a quarter with its own top.

- The seam holds, checked of each two cells that face on their own, never of a
  row's cells pooled, on each layer (`stacking::seam_holds`): (a) every shape of
  either cell that reaches the facing edge, within the stretch of it that the
  two share, which is the metal that it exports there, as every other keeps its
  margin from it, touches a shape of the other's; (b) any two shapes of the two
  cells that touch are of the same of the parent's nets, read through the
  instances' connections, the netless wells and implants alike, and stand edge
  for edge along the seam within the stretch that the two cells share, aligned,
  as layout_library.md's promise asks of the metal exported there; (c) any two
  that don't touch keep the space between their layers that the seam's table
  asks, measured as they stand, along the edge and to the shapes behind it, but
  two of one piece of metal and two that the cells' margins hold. Each cell's
  shapes of a layer that touch or overlap make its pieces, as the decks merge
  them, and pieces that touch at the seam make one, through any number of others
  of either cell, which keeps no space within it. A shape exported at an edge is
  exempt from its margin only because it is to meet the neighbour's: one that
  meets nothing would face the neighbour's ordinary shapes, which keep only half
  a space from the edge, and a rail that meets the other's in part, which keeps
  no margin, keeps the whole space of the table, not half, from the other's
  metal of another piece. Where (a), (b) or (c) fails, the two keep the seam's
  table, as two that don't abut do: a join that overlaps in part would step at
  the seam, a notch or a corner under the layer's width or space, which `finish`
  refuses (gf180mcuD: the buffer's stages at 1.05 times the first's widths,
  whose vdd rails would meet 210 nm apart corner to corner, under m1's 230 nm
  least width). The buffer's two inverters, the second three times as wide and
  taller, its supply rail above the first's, stand by the rules; two of one
  size, whose ground and supply rails meet, edge to edge on both PDKs.
- Two shapes both within their edges are held by each cell's margins
  (layout_library.md, "A cell states that it abuts its neighbours, ...": every
  shape but the metal exported at the edge keeps half its layer's space from it,
  and one that needs more, wide metal or a MIM capacitor's bottom plate, what it
  needs less the half that a narrow neighbour keeps, which `finish` checks of
  each cell as it is drawn, draw/finishing_techniques.rs's `abutment`): their
  sum meets the layer's ordinary space, which the seam's table, the most of any
  rule whatever the shapes' widths, would ask more of, and so defeat `abut` for
  cells drawn to their margins (sky130A's inverters' m3 straps, each 150 nm
  within its edge, stand 300 nm apart, m3.2's space for narrow metal, under the
  table's 400, m3.3c's for wide). But a margin is sized by its rectangle alone,
  so two of which either asks more than its layer's ordinary space keep the
  table's (`stacking::asking_more`): a shape of a piece of wide metal, a narrow
  stub of it too (gf180mcuD: a stub of a wide m5 plate and a narrow pad, each
  255 nm within its edge, stand 510 nm apart, under MT.2b's 600); a MIM
  capacitor's bottom plate, every shape of the piece of its metal that holds a
  shape under the top plate, not other metal of the layer in its cell
  (`stacking::bottom_plates`); and a shape on a layer that the table holds
  further from itself than its least for every shape, as sky130A's contacts' 510
  nm, which licon.2c asks of slotted ones, or a resistor's marked poly where
  either cell draws the marker. Such a shape keeps the table's space from the
  other cell's shapes on every layer, its own and any other, as the table holds
  them; two of which neither asks more are left to the margins on one layer or
  two, and the rules between two layers to DRC, as layout_library.md leaves
  them. Cuts that an array would hold further keep the arrays' check below,
  which counts every cut of both. This is a known conservatism of the seam, not
  of the margins: the seam holds such a pair to the table, where margins sized
  by their pieces might have held it, and the margins stay as layout_library.md
  sizes them.
- Side by side, two neighbouring cells, the right edge of one and the left of
  the next, stand edge to edge, with no clearance between their boxes, where
  both are edges at which their cells abut and their metal there matches
  (`instances::abutted`); so do a mirrored row's first two cells, each with its
  image at the axis, by the cell's own edge there, which its image mirrors, and
  each of its later cells with the one before it, the seam of their images on
  the left checked too, on the left half's instances' own nets, which may join a
  port otherwise; and a meet that moves a mirrored row's halves holds them so
  where they then stand (`instances::halves_clear`), edge to edge at the axis
  where they abut there, a move of 0 among them.
- One above the other, two rows of cells stand with the upper's box's bottom on
  the lower's top (`stacking::native_offsets_abutting`) where every two cells of
  theirs that face stand flush with their rows' facing edges, each at an edge at
  which its cell abuts, and the lower cells' metal at their tops matches the
  upper's at their bottoms: two cells face where their boxes come nearer across
  than the largest space that any rule asks between a layer of each row
  (`seams::reach`), or than the reach that cuts keep across a seam between rows
  (`stacking::cuts_reach`, 405 nm for gf180mcuD's vias); a cell of either row
  that faces the other and doesn't abut, or doesn't stand flush with its row's
  edge, keeps both rows to the rules. And only across a gap that a statement
  pins at 0 (`exact_gap(lower, upper, 0)`, a meet's gap), whose least is then as
  placed (`Rows.least`): the lowering's decision holds a pinned gap as placed
  both ways, and its drawing places the rows again at the decision's gaps, the
  abutting one among them as pinned, so that the seam stays closed in the
  drawing as a free gap beside it widens; the single-cut pass frees every
  statement, the pin among them, but draws nothing. A free gap, which a lowering
  may widen, would leave two abutting cells nearer than the rules ask and no
  longer edge to edge, which no promise of theirs holds.
- Everything else keeps the rules: the shapes of every other cell, image and
  row, which the abutting cell faces where it then stands, as far from it as the
  rules between their shapes and the seam's table ask, with the cuts' fixed
  point; no cluster of cuts that every cut of the row of cells, or of the upper
  row and every row below it, would make across the seam, the abutting cells'
  own among them, may be an array (`array_clearance`, `stacking::array_pass`
  gated), as an array that a third cell's cuts complete through two abutting
  cells is no promise of theirs (gf180mcuD: via2 in 1, 2 and 1 columns through
  three cells, 380 nm and, where two abut, 330 nm apart, make a 4 by 4 array
  whose cuts stand under its 360 nm, though either pair alone holds 12 cuts;
  four rows of four via2 cuts each, edge to edge, 340 nm apart, make one that
  each two neighbouring rows' eight cuts don't); and no metal that joins across
  the seams of every cell that stands so far, side by side and up, may ask more
  than a cell held its own piece of it to (`stacking::joined_more`): a piece of
  several cells' wide by its box where a cell's piece within it is narrow, a MIM
  capacitor's bottom plate where a cell's isn't one, or metal of a layer that
  the seam's table holds further with the cells' layers together than with a
  cell's own, beyond the layer's ordinary space or past another rule's
  (gf180mcuD's poly, 400 nm from a cell that draws `hres`, joined to one that
  draws `res_mk`, 600 together), as that cell kept only its own pieces' spaces
  from its other metal, and its margins by its own shapes (gf180mcuD: three m5
  plates, each 3.5 um across, join 10.5 um across, wide, where each two join 7
  um, narrow, and a stub of the third would stand 510 nm from the next cell's
  pad, under MT.2b's 600). Where those ask for more, the cell or the row stands
  as it would where it didn't abut, by the rules from its neighbour too, and the
  placement refuses nothing new.
- A backstop over the final geometry: once the rows stand, the placement merges
  the metal of every row of cells' cells across every seam that stands closed,
  abutting or met, and refuses the placement where a merged piece asks more than
  a piece of one of its cells' within it (`native::joined`), at the source of
  the first meet whose pins' metal is of the piece, and otherwise naming the
  cells, which abut where their merged metal needs more space (gf180mcuD: three
  rows of m5 plates 11 um across and 3.5 tall, which two meets join, each two
  plates 7 um tall, narrow, all three 10.5, wide, which no meet's own check
  sees). A meet's own check, too, refuses only a piece that its pins' metal is
  of, not one that another meet of its rows joins. The gates above fall back
  wherever an abutment's join would ask more, so the backstop never refuses an
  abutment that they placed; it holds every path, present or to come, to the
  same rule.

A cell's `abut` is its author's promise as layout_library.md's entry defines it:
every shape of the cell keeps its margin from the abutting edge (the crate
`margins`, half its layer's space, or what a shape that needs more asks), but
the metal that it exports there, the wires that the routing ends at the edge and
exports, the rails taken on to it and the pins of ports that the schematic joins
there, which `finish` checks of the drawn cell. The placement trusts a Library's
`abutting`, which `finish` checked for every cell that Ledare draws; a cell
drawn elsewhere is its supplier's promise. Two abutting cells keep no rule
between them: their margins keep the rest of their shapes apart, and their
exempt metal meets the other's, aligned edge for edge, as the placement holds
it; and `finish`'s check of shorts and opens refuses two nets that meet at a
seam and a net that a rail was to join but doesn't, as of two StrongARMs
reflected so that their input pins align, of different nets, which the
placement's matching already keeps apart. Two inverters of the inverter's
diagram, whose `abut("left", "right")` the cells record, of one size, stand edge
to edge in a row of cells, their ground and supply rails meeting on their nets
and nothing of two nets touching; the buffer's own two, of two heights, by the
rules; and the same two of one size apart by the rules with their edges cleared
(framework_tests/private/buffer_cells_abut_test.py). *Rejected:* the seam's
table between abutting cells' touching metal (it would part every two cells that
state `abut`, which is what the statement is for); matching the edges' metal
pooled across a row, or by its existence alone (one cell's match would excuse
its neighbour's, and two shapes that each meet one of their own net may still
touch one of another's: left a and b at 0 to 1 and 1.4 to 2.4 um, right a and b
at 0 to 0.3 and 0.7 to 2.0, would short a to b); each rectangle alone in (c) (a
cell's shape that overlaps its own rail is of the rail's metal, which joins the
other's); a join that overlaps in part, DRC checking its notch (`finish` refuses
the notch first, as it did the buffer's stages at 1.05 times the first's widths
on gf180mcuD once the buffer placed them as a row of cells); exempting only
pieces that touch directly (a's L1 meets b's R1, whose piece meets a's L2, which
meets b's R2: all one piece of metal, though L1 and R2, 200 nm apart, meet
neither each other nor each other's pieces); the seam's table between two shapes
both within their edges whatever they are (above); leaving every such pair to
the margins (a margin sized by its rectangle keeps a stub of a wide plate only
its layer's half); judging joined metal a pair of cells at a time (three plates
join into wide metal that no two of them make); a MIM capacitor's bottom plate
as every shape of its layer in a cell that draws a top plate (two wide m4
plates, one in a cell with an unrelated capacitor, would stand apart
needlessly); gates on each path alone, with no check of the final geometry (a
meet's join, which no gate of the abutments' sees, made wide metal of two narrow
plates); abutting whatever the metal at the edges (a rail that ends at the seam
against the neighbour's ordinary shapes, which keep half a space from the edge,
would stand under the rules' space from them, and a rail of one net against
another's would short them: two units, one turned by 180, would have met ground
to supply); abutting only copies of one cell (the promise is of each cell's
edge, which any cell that abuts there keeps by its own margins, and `finish` and
DRC check the metal that meets); abutting where one of the two states it (the
other's shapes keep no margin there); rows edge to edge across a free gap
(above); the seam's table alone to find the cells that face (gf180mcuD's via2,
360 nm in the table, keep 405 nm across a seam between rows, so a cell 370 nm
across, which doesn't abut, would face the other row's cuts unchecked); waiving
the arrays' check between two abutting cells (above); refusing two abutting
cells that other cells' rules push apart (they stand by the rules instead, as
cells that don't abut do).

**Where a row of cells keeps the rules from a row beyond its neighbour, each
gap's least is the gap as placed.** A bound between two rows that aren't
neighbours, which a row of cells among three rows or more keeps ("A row of cells
stacks by the rules between its cells' shapes and the other rows' where they
face, ..."), bounds a sum of gaps, which no least of one gap holds. So
`Rows.least`, which the lowering keeps of each gap in its discovery and in every
pass after it, the single-cut pass, which frees the statements, among them
(row_places.rs's `gap_rows`), is then each gap as the placement put it
(`stacking::least_apart`), where every bound held: a lowering that widens the
gaps and never narrows one below its least keeps every sum at least as placed,
more than the rules ask where the rows could trade one gap for another, never
less. Elsewhere it is as placement places the rows with no gap stated, as
before, and no golden moves; a passive row's bound is the lowering's own ("A
passive row's bound beyond its neighbour is the lowering's, ..."). *Rejected:*
for a passive row, each gap as placed wherever one stands among three rows or
more, as for a row of cells (`beyond_neighbours`: the least of every such layout
would change where no bound binds, and with it what the lowering draws, and a
row of cells' bounds are read by the shapes that face, which the arrays' reach
moves again, where a passive row's are its neighbours' rules); the bound folded
into the least of the gap below the upper row, where the stacking, placing each
row as low as it can, widens it (three gf180mcuD rows of cells 440 nm tall, m5
in one place in the first and the third, the middle stated 160 nm above the
first and the third on it, its gap pinned at 0 by a meet: the folded least asked
160 nm of the pinned gap, which the discovery held against the pin, though the
rows as placed stood legal, and with no statement each gap held at its least can
trade with the others where only their sum held the bound: the re-check of
commit f7532956b); a row of cells' bound as one of the lowering's between its
two rows' places, as a passive row's is (a row of cells' bound is read by the
shapes that face where the rows stand, and the arrays' reach between cuts moves
it again at each place, which no one least between two offsets holds).

The gaps as placed cost what a passive row's did before it became the
lowering's: the stacking folds a bound into the gap below the upper row, and a
statement that holds that gap and another equal (`alike`, a symmetry
statement's) holds the other at the whole fold too, so the bound is paid twice.
A row of cells' bound, and the new-well rule of the stacking ("a new well, apart
from the last one below", which a row in a well keeps from the last well below
its neighbour and folds into its own gap, in the leasts too), fold so. No layout
meets it today: of the 252 layouts that the repository draws, none states gaps
alike across a fold but the capacitor fixtures, whose bound is a passive row's
(a survey of each layout's first placement and its `alike` sets, December 2026;
subcells' own drawings, an action of their own, not surveyed). It waits for a
layout that does (proposals/framework_feedback.md, "Rows of cells, and a new
well, fold a bound beyond a neighbour into one gap, as passive rows did.").

**A passive row's bound beyond its neighbour is the lowering's, a least between
the two rows' offsets, each gap between them at least its own least, and the
rows between them as near each other as they stand, so that the passive rows'
own gaps take what the bound asks beyond what the rows between need.** The
stacking folds a passive row's bound beyond its neighbour
(`stacking::beyond_passives`) into the gap below the upper row, as it places
each row as low as it can; kept as placed, each gap's least held the fold, and a
statement that holds two gaps equal held the other at the fold too, so the bound
was paid twice, the rows drawn further apart than any rule's minimum asked:
proposals/done/capacitor_pairs.md's `c1`, `tie`, `c2` under a `mirror_y`, one
`exclude_fill` over both, stood its bottom plates 2.02 µm apart on gf180mcuD
(0.82 µm either side of the tie) and 2.08 µm on sky130A, where MIMTM.1's minimum
is 1.2 µm; its one-frame shape, C1 over M1 over a tie over M2 over C2, stood its
NDMY 36.53 µm apart, where DE.4's minimum is 20, 12.75 µm from each transistor
rail. So where a passive row's bound raises a row as the rows stand with no gap
stated, `stacking::least_apart` gives each gap's least as the rows' neighbours
alone place them and each bound that those leasts don't hold whole
(`stacking::passive_bounds`, `Bound`), placed.proto's `Rows.beyond`, each row
`upper`'s offset at least `least` above row `lower`'s. The lowering keeps each
as a difference of the two offsets beside the leasts, in its discovery and its
room (row_places.rs's `gap_rows`, least_gaps.rs's `gaps_held`), and floors each
free gap between a bound's two rows at its least and its stated least after the
discovery, not as placed (`Rows::floors`, `Rows::bounded`, `row_gaps::floor`),
every other gap as placed, as before.

Each pass takes the floors that it holds. The discovery, the single-cut pass
among its uses, holds each gap at its least alone, no statement's length, so it
is given every bound that the leasts don't hold, whether or not a stated gap
holds it too: a pass that reasoned about rows nearer than a rule allows could
decide something on a false premise. The decide pass and the draw pass hold each
free gap at its floor, its least and its stated least, and each pinned one as
placed, so a bound that those floors hold is kept whatever they do with the gaps
and has no level of the preference below (`Rows::needed`). Where the floors hold
every bound of a frame, none is given and each gap's least is as placed, as
where the lowering kept each gap so, which every pass holds; `one_frame` with
the gap below its lower rail stated at least 15 µm, whose discovery, given the
leasts as the neighbours place the rows and no bound, put C1 and C2 15.82 µm
apart under the bound's 26.2 µm (stacking_tests.rs's
`bounds_that_the_stated_gaps_hold_are_given_only_beside_one_that_they_dont`;
row_places_tests.rs's
`a_bound_that_the_floors_hold_has_no_level_and_overlapping_ones_keep_their_slack_at_their_edges`).

The rows as placed are a point of every floor and bound that the lowering takes
of them where the bound changes them, the gaps between its two rows in its frame
and the bound itself, as they were where it kept each gap as placed: what the
placement accepted, the lowering admits, and a request with a bound whose rows
as placed don't hold those is refused, a fault of Ledare's
(`Rows::held_as_placed`). Every other gap, of the bound's frame or of another,
is held as it is where no bound is given: a free one may stand under its least
as placed, which the lowering widens, as two PMOS rows across a tie in a frame
beside the capacitors' frame, the gap below the tie stated 5.5 µm and the one
above it at least 0.5 µm, whose least with the wells' space folded is 705 nm
(capacitor_fill_exclusion_test.py's
`test_a_well_beside_a_frame_of_capacitors_draws_as_on_main`). A least as the
neighbours alone place the rows drops every bound that the stacking keeps beyond
a neighbour, not a passive row's alone: the new-well rule ("a new well, apart
from the last one below"), which a row in a well keeps from the last well below
a row out of one, folds into the gap above that row, and where a gap stated
wider below holds the wells' space as placed, the gap above may stand nearer
than the fold, as a pin holds it: two PMOS rows across a tie between two
capacitors, the gap below the tie at least 5.5 µm and the one above it pinned at
0.5 µm, drew through DRC and LVS where each gap was as placed, and a least of
the gap above with the fold, 705 nm, held against the pin. So where any gap as
placed stands nearer than its least, or a bound isn't held as placed,
`least_apart` gives each gap as placed and no bound, as before, and the doubling
stays for such a layout (stick/cases' `capacitor_fill_exclusion_test.py`,
`test_wells_beyond_a_tie_between_capacitors_draw_with_a_gap_pinned`;
stacking_tests.rs's
`the_rows_as_placed_hold_every_floor_and_bound_that_the_lowering_takes`). A row
of cells' bounds (`faced`) never stand in a passive row's span, as the stacking
keeps none across a row of cells and `least_apart` keeps each gap as placed
wherever a row of cells stands among three rows or more. *Rejected:* the
new-well rule as a bound of its own beside the passive row's (exact, but a
field's kinds for one fold that no layout meets with a passive row's).

The solve takes, where a bound is given, levels of its objective of their own
before the lengths, and after the rows' span in the single-cut pass: of each
bound that the floors don't hold (`Rows::needed`) whose two rows have two or
more between them, the offset of the row below its upper row less that of the
row above its lower row, one level each, the outermost bound's first, of those
as far apart the one whose upper row stands higher (row_places.rs's `between`,
assembly.rs's `decide`; "The lowering's objective is lexicographic: ..."). The
bound is the passive rows' rule, so their own gaps, the bound's edge gaps, take
what it asks beyond what the rows between need, which the routing sets; without
the levels, the lengths and then the rows' ties, each row as low as it can stand
from the bottom up, decide where the slack goes, and in the one-frame shape they
put the mirrored slack between the rows between. Under a statement that holds
the passive rows' gaps equal the slack splits evenly between them; with none, it
stands in the bound's two edge gaps, divided as the later levels decide, the
lengths and then the rows' ties: the one-frame shape with no statement put all
of it below C1, where the stacking folds it, and an unmirrored PMOS variant, as
the review of the first draft measured it, 11.835 µm below one capacitor and 45
nm above the other, as the wire it saved asked. Where bounds overlap, the
outermost's level holds its interior first, so that its slack stands in its own
edge gaps, an inner or a later bound's in its own as near its rows as the first
leaves it; a bound that the floors hold has no level, as its level could only
move another's slack, the first draft's case: of two bounds of four rows each,
one held by a stated gap, its level let the rows' ties move the other's slack
into that one's interior (row_places_tests.rs's
`a_passive_rows_bound_is_the_lowerings_and_its_slack_stands_beside_the_passive_rows`,
`a_bound_that_the_floors_hold_has_no_level_and_overlapping_ones_keep_their_slack_at_their_edges`).
The drawing reports each level's value where it drew, in their order
(lowering.proto's `Objective.rows_between`), of a drawing request's first
request's bounds, as its own rows, placed again at the decision's gaps, hold
every one.

Stick's check of the gaps that a symmetry statement keeps images of a pinned one
(expansion/symmetry.rs's `check_pinned`), and the script host's of the gaps that
`alike` holds alike with a pinned one (procedural/holds.rs's `pinned_problem`),
compare a free gap between a bound's two rows by its least width after the
discovery, not as placed, as the placement may have widened it to hold the bound
and the lowering holds the bound with every gap between: the one-frame shape
with the gap below its lower rail pinned at 4.5 µm, which they refused, telling
the author to state 8.25 µm, draws both outer gaps at 4.5 µm, the transistors'
gaps holding the 20 µm, through DRC and LVS (capacitor_fill_exclusion_test.py's
`test_a_pinned_gaps_image_holds_the_capacitors_bound_with_the_rows_between`; the
expansion's `capacitor_pair_pinned_wide` fixture). And they refuse a bound whose
gaps the layout holds every one at a width, pinned or the image of a pinned one,
too near together for it, naming the bound, as no gap between may widen to hold
it (`capacitor_pair_pinned_short`: the tie's gaps pinned at 0.3 µm under the
frame's `mirror_y`).

`c1`, `tie`, `c2` now stands its bottom plates 1.2 µm apart, 0.41 µm either side
of the tie on gf180mcuD and 0.44 µm on sky130A, in a frame of its own
(`ledare/tests/capacitor_pairs_test`'s `beside`) and in the rows of units that a
script pairs by `images` or by `alike` alone (`capacitor_units_test`'s
`pair_imaged_single`, `pair_imaged`, `pair_half_turn` and `pair_centroid`); the
one-frame shape (`one_frame`) its NDMY 20.00 µm apart on gf180mcuD, 4.485 µm
from each transistor rail, the transistors' rows 0.9 and 1.355 µm from their
rails and the tie, as the routing alone stands them; with no symmetry statement
(a probe of the same frame with the schematic's pairs left out), 8.97 µm below
C1 and none above C2, NDMY 20.00 µm apart, where the gaps as placed stood them
23.78 µm apart. Those six fixtures' goldens moved, through DRC, LVS, the
symmetry test and the matching on both PDKs. Every other layout's golden stands
as before. Where the placement gives no bound, every gap's least is as before
and the lowering's input and output are as before, byte for byte (the RC
lowpass, the Miller OTA, the capacitor array and the `quartered` cells' rows,
compared on both PDKs); where it gives one, the request carries it and the
leasts as the neighbours place the rows, even where the drawing comes out the
same: stick/cases' `capacitor_fill_exclusion_test.py`'s capacitors across a rail
draw byte for byte as before from requests that differ. Computing the floors
reads each gap once (`Rows::floors`), and a bound's span sums them by prefix
sums, so a layout with no bound pays one pass over its gaps.

The rows of cells and the new-well rule fold a bound beyond a neighbour into one
gap as a passive row's did, and a statement that holds that gap and another
equal would pay it twice; no layout meets it today ("Where a row of cells keeps
the rules from a row beyond its neighbour, ..."), and it waits. *Rejected:*
splitting the bound at placement where the frame's row images pair two rows (the
placement knows the rows that a statement pictures, not the gaps that `alike`
alone holds equal, as `pair_centroid`'s; and the floors as placed kept the
passive rows' gaps where the placement put them as the routing widened the rows
between: the one-frame shape would stand its NDMY 23.78 µm apart); the floor
lifted for every free gap (it would move every layout whose placement widens a
gap past its least and its statement, which no bound asks); the slack left to
the rows' ties after the lengths (it put 5.84 µm between M1 and the tie and
between the tie and M2 in the one-frame shape, the paired transistors 9 µm
further apart, its capacitors' outer gaps at none); the levels after the lengths
(the lengths trade the slack for wire first); a term of the lengths' level
weighing the rows between (it would change the level's sum for every layout,
which says what a nm of the box is worth in wire alone); one level summing every
bound's interior (overlapping bounds then charge an edge gap of one that is
another's interior alike, and the rows' ties choose); a level placing the slack
in one passive gap where no statement holds them equal (the wire that it saves
is the lengths' to weigh, and either gap stands beside a passive row).

**Frames of rows stand side by side, each placed as one frame's rows, aligned at
their top or bottom rows or at named rows' rails, each as near the frames before
it as the rules allow, but at least the gap stated from the one before.**
`place_rows` given frames (a script's
`place_rows([...], gaps = [...], align = ...)`, a diagram's frames;
rows/native.rs's `place_frames`) takes `frame(name, rows, gaps = [...])`, rows
as it takes them alone, and places each frame as it places rows, about an axis
of its own; rows' names are unique across the frames, as a diagram names them.
`align`, `"top"`, `"bottom"` or a row of each frame, left to right, has no
default: native placement takes what it places stated ("Expose native rows
before authored routing, with explicit spacing"), and none is the natural one
(the Miller OTA's frames aligned at their tops on gf180mcuD,
proposals/done/composition.md's decision 3, and at its three bottom rails since
Commit 18d176680, each frame then as tall as its own routing needs; at its
ground rail and its resistor's tap's on sky130A). Named rows, each a tap row or
a resistor row with its tap, stand with their rails' middles level, so that a
run along one line joins them: aligned at their bottoms, a resistor's rail
stands above a tap row's (150 nm on gf180mcuD, 50 on sky130A), as its envelope
holds its tap's implant. The first frame stands where `place_rows` would put its
rows, its axis at x = 0 and its bottom row's diffusion from y = 0, from which
stated pins count. Each frame stands as near the frames before it as the rules
between their shapes allow: by `spacing.clearance`, as a row of cells places
blocks, implants and wells among them; by a passive row's drawing's clearance
from its envelope, as the rows above and below it keep it: a resistor's by every
shape of the other frame ("A row of resistors is centred on the axis, ..."), a
capacitor's by its shapes on the capacitor's bottom plate's layer alone ("A row
of a capacitor, or of its units, keeps its plate's space ..."); and with n+ and
p+ implants apart, which no rule spaces but which mustn't overlap, as a frame
starts at the one before's envelope, which leaves the rows' implants out, where
`Layout.side_by_side` started a block at the box of those before it (defensive:
it sets no frame's place in `frame_cases.py`'s frames or in the Miller OTA's,
the only block of the 59 with frames, on either PDK, facing.rs's `IMPLANTS`).
These rules between the frames' shapes are what the one solve keeps between the
frames at the heights that it gives them ("Frames side by side are placed in the
one solve, ..."). But it stands at least the stated gap from the one before,
between their envelopes, the boxes of their rows', which is stated as a gap
between rows is: `auto` (normally, and where none are stated), `at_least(n)`,
which a lowering widens, or a number of nm, pinned ("A gap between native rows
is pinned, or at least a value, ..."). `finish` finds each frame's rows among
its own shapes, as their diffusion's bands overlap across frames, and a `clear`
keeps rows of one frame clear. `frame_cases.py`'s three cases, three frames
each, aligned at their tops and at their bottoms, and PAIRS pass DRC and LVS on
both PDKs, at the gaps that the lowering derives and at the pinned ones that
proposals/done/composition.md's step 5 stated. A frame may hold rows of cells,
and so subcells, placed as one frame's rows are, about its own axis
(proposals/frame_fill.md, step 7): the frames' facing reads a row of cells'
cells' shapes, every one at every depth on the layout's nets, as the row's own
stacking and `beside_cells` read them (`stacking::Cells`), each owned by its row
of cells, so that it moves with the row, and keeps them by the rules that the
rows' placement keeps already, with no rule of the frames' own (the user's
decision 14: "so we don't have duplicate implementation"): where a frame's cells
face another frame's, what cells side by side keep (`beside_cells`), and where
they face another frame's rows, what a row of cells stacked with other rows
keeps (`stacking::cells_gap`), beside `spacing.clearance`'s rules between any
two shapes: the seam's table between their layers, the layers present those that
the two shapes' rows draw, a row of cells' its cells' (as the stacking reads a
row of cells and a row, and `beside_cells` the cells before a cell and the
cell), a MIM capacitor's bottom plate's space by its piece, two cuts of a layer
whose PDK holds its arrays further apart past the arrays' reach, and a row of
transistors' or taps' implant and well out of the row of cells' box. Both the
placement and the lowering read them, so they are pairs of shapes, each with its
space, as the facing's are (`placed::cell_rules`, which rows/seams.rs,
rows/stacking.rs and rows/instances.rs call too): the arrays' reach ungated, as
across rows, whose gaps a lowering widens, as it widens a gap between frames,
which widens a cluster that the gate passed into an array. An `exclude_fill`'s
members stand in one frame, which the placement holds, and the boxes that its
statement draws there keep the other frames' fill exclusions their space: one
over a row's cells is a shape of the frame, owned by the row (rows/native.rs,
`held_bridges`), and a group's areas in two rows or more are a band across,
which the other frames' fill exclusions keep their space from whatever the rows'
heights (rows/facing.rs, `facing_bands`), as what box a statement draws turns on
gaps and heights that a lowering moves (layout_library.md, "Frames side by side
keep each `exclude_fill`'s members in one frame, ..."). The placement keeps the
cells' shapes beside the rows' own (`Placement.cell_shapes`, each with its
marker's group), none of which the drawing step draws, as it places the cells,
and writes each frame's rows of cells, its markers' groups and the boxes that it
holds (placed.proto's `Frame.cells`, `fill_markers`, `bridges`), so that the
lowering keeps what the placement and its replay keep; the lowering's request
adds the cells' shapes to their frame's shapes (draw/lowering_request.rs). A
frame of rows of cells aligns at a tap row that it holds, a substrate tie
spanning its cells, or at its top or bottom, a row of cells having no rail of
its own. A meet joins two rows of one frame, placed with that frame's rows; one
whose rows stand in two frames is refused, as are cells abutting across frames,
which nothing states: each frame stands as far from the ones before it as the
rules between their shapes ask, and an instance is placed once across the
frames. *Rejected:* another name than proposals/done/composition.md's `frame`
for the declaration, which its section 1 left open: `stack`, `column` and
`group` were the rows engine's or are a picture's already, and `frame` clashed
with no name that `layout.py` exported, as `capacitor` did in step 4, only with
the rows engine's `frames.py`, whose frames were the same idea, stacks side by
side, and which step 9 deleted; one frame through `place_frames` (it is
`place_rows`); a default alignment; the gaps between frames as the rows engine's
`Corridor` lanes, counted before the routing (the picture states what stands in
a gap); alignment by the frames' drawn extents, routing included, as `Beside`
aligned them (the routing comes after placement); named rows aligned at their
envelopes (a resistor row's holds the implant, not the rail) or rows without a
rail (nothing to join), or the names in any order (each names one frame's row,
left to right, as the gaps do); a rail drawn taller to meet another's middle
(`rail_widths`, a number for one PDK's implant); frames apart by their
envelopes' clearance alone (they would stand apart by their widest rows' wells
wherever any of their rows face); refusing a frame that holds a row of cells, as
before step 7 of proposals/frame_fill.md (a large layout of frames side by side
couldn't be cut into subcells, each frame lowered apart with its own fill); a
row of cells' cells' boxes in place of their shapes (a cell's empty margin would
hold the frames apart); a spacing rule of the frames' own for cells' shapes (a
second implementation of what the placement keeps between cells and rows);
`spacing.clearance`'s rules alone between a cell's shape and another frame's
(they read a wide metal by each rectangle's width and miss what the decks ask
beyond the descriptor's figures, which the seam's table holds); `beside_cells`
and the stacking called as they stand, for a frame's clearance (they give how
far, not which pairs, and the lowering, which holds each pair apart at the
heights that it solves, depends on the facing's crate alone); a row of cells'
shapes merged per layer before they are measured to cost (the user's decision
14); the cells' waiver of two markers of one group across frames, with or
without its check of the box, and a box over two rows held by one of them
(layout_library.md, "Frames side by side keep each `exclude_fill`'s members in
one frame, ..."); every layer of the two frames present in the seam's table (on
gf180mcuD a resistor's marker in another row 100 um away held a pair of poly
shapes 600 nm apart rather than 300 nm, which a pinned gap would inherit).

**A gap between native rows is pinned, or at least a value, which the lowering
widens to the room that the routing needs, holding it equal to its images under
the diagram's symmetry, which Stick's expansion states alike; normally `auto`.**
A gap list specifies, between adjacent rows top to bottom, `auto`
(`at_least(0)`) or `at_least(n)`, which the lowering widens where its
constraints need room, or a number of nm, pinned (the rows that far apart, or as
far as the PDK's clearances ask, which the routing can't change). Omitted, every
gap is `auto`, the normal form: a block states a gap only where something other
than its routing sets it, as a least (`at_least`) where that is a least, else
pinned, with the reason beside it. The gaps that the layout lets widen are
variables of the lowering's one solve, each at least as placed (but a free gap
between a passive row's bound's two rows at least its least and its stated
least, the bound itself held: "A passive row's bound beyond its neighbour is the
lowering's, ..."), the pinned held as placed, each nm of them weighed in the
objective's lengths, K times the cell's box's height and width with the wire
length ("The lowering's objective is lexicographic: ..."): its decide pass
solves them with the vias' rooms and the orders, and its draw pass lowers once
on the rows placed again there, every row's order and x kept, every choice as
decided; applying its result places them so in the drawing (draw/applied.rs).
The lowering's caller, the drawing program, places them again between two
requests (draw/lowering.rs's `again`), and installs them once the second has
drawn (`applied::placed_again`): the first returns the decide pass's decision,
and the drawing request draws on the rows as placed ("The lowering is a pure
function from data to data, ..."). Pinned rows take the same way: the gaps, the
rooms and the orders that a layout derived, stated, draw the same layout, as
`derived_gaps_test` holds Ledare's Stick cases and, in framework_tests, the
blocks' layouts to (each drawn again with what it derived stated: the gaps
pinned, `two_cuts` and `single_cuts` at the rooms, `order` at the orders that
the solve took). Where the constraints can't hold at any gaps that the layout
lets widen, the error's room says which pinned gap needs room ("A lowering that
can't hold on native rows says what room between them it needs"). Gaps that the
picture's declarations keep each other's images (a `mirror_y` or `half_turn`
that pairs points, the expansion's `gaps::together`) are held equal in the solve
and in its errors' rooms, so that the rows stand as their images do: Stick's
expansion states each set of them (`alike`, "Gaps held equal are a statement by
the rows' names, ..."), which the lowering reads. Without them it holds the
points that the correspondences pair, but a row that no pair's place fixes
stands where its tie-break puts it, each row as low as it can be, so its gaps
can be one side's: the current DAC's array on GF180MCU, with ground's landings
two cuts, came to 745 against 625 nm and 995 against 1115 nm either side of its
middle, its tap rows off their images and its sources' rows not; and where a
matched group's rows are so free, its centroids move apart, though the check
passes it as its gaps are images ("A group in several rows across a derived gap
...": `image_gaps_test.py`'s, 642.5 nm apart on GF180MCU). Before it first
lowered, the pictures' `draw` placed each set equal, until the pictures went
(proposals/done/stick_blocks.md, step 7h): the rules or an author's `at_least`
could place images apart, and where the routing fit there no room would have
evened them. Each gap of a set that the layout lets widen stands as wide as the
widest of the set, or, where the layout pins one, as the pinned one is placed,
which then holds the others: the room holds them so, so that where one needs
more no room fits, and the error notes which gaps it holds to a pinned one, to
let both widen. Stick's expansion refuses a set whose pinned gaps are placed at
different widths (`check_pinned`), and a gap that the layout lets widen which
the rules or the author's `at_least` place wider than its pinned image, as
neither can stand as its images do. No declaration pairs gaps between frames, as
`expand` refuses symmetry across frames. An `auto` gap is as narrow as is worth
it, not as narrow as it goes: of the gaps at which the routing holds with the
fewest connections by one cut and line ends, those of the least lengths, so that
a gap grows only where each nm of it buys K nm of wire, as the solve proves
them. A construction fails where no gaps fit, or only gaps that the layout pins,
saying what can't hold whatever the gaps or which pinned gap needs room. A
number stays pinned, as it was, so that a sweep's variant of gaps that don't fit
fails, saying what room it needs, rather than drawing as another under its name.
Nothing drawn before the routing is left behind: the drawing program refuses to
place the rows again then (`again`), and the lowering refuses the rows as they
stood before they were placed again (`draw --lowered-rows` writes them as drawn,
and `draw --lowered` their placement in the drawing's state). Tap rails span
native diffusion. Where frames of rows stand side by side (`place_rows` given
frames), each frame's gaps between its rows are its own, stated so, and the gaps
between the frames are stated alike, every one `auto` where none are stated; the
one solve decides those that the layout lets widen, with the frames' offsets
across, and every frame is placed again where the solve put it, as the rows are
("Frames side by side are placed in the one solve, ..."). The current mirror and
its framework specimen's M3 collector validate the public boundary on both PDKs,
and the mirror bank's rows with a dummy at each end; `frame_cases.py`'s frames,
whose rows' gaps and the gaps between which widen, on both PDKs. A gap between
native rows or between frames that the layout lets widen is a variable of the
one solve, a continuous choice of the lowering's ("The IR fixes what is
discrete; ...", "The lowering decides every open choice inside one solve, ...").
So the rows' offsets, which this entry and the room entry once rejected as
variables of the solve, are its variables for the gaps that the layout lets
widen, and the frames' offsets across. What of that rejection still holds is
below: a proof of separation over gaps that aren't fixed. The decide pass finds
the orders that a client leaves open, and the vias that the arrays' rule holds,
in the discovery problem, each gap at least the least that placement gives it
with no statement, and holds the gaps' stated bounds, the pinned at their
places, only after them ("The lowering's input, the IR and the statements,
..."). *Rejected:* numbers as lower bounds, which
proposals/done/routing_pictures.md's gap 19 first proposed; numbers as the
normal form (an author would find by trial what the lowering derives); using
automatic routing track counts to silently reserve space; a proof of separation
over gaps that aren't fixed, which would hold at every gap above the bound
rather than at the one drawn; a weighted sum of height and wire length with a
unit to choose (both are nm, so K is a number, stated once in the contract, and
a gap that fits grows only where each nm buys K of wire, which is the trade that
the lengths' level makes, the user's decision of 2026-11-21, "The lowering's
objective is lexicographic: ..."); widening before turning (taller where a turn
costs nothing); keeping `draw`'s orders across a new placement (the layout would
depend on the gaps tried: kept as added, they would take 17 % off the folded
cascode's draw and 25 % off the Miller OTA's on GF180MCU, but on
`frame_cases.py`'s BOTTOM at 2000 and 2500 nm between its frames, on GF180MCU,
two orders kept from nearer rows move vss's m3 column and its vias 100 nm from
where its gaps stated draw them); the error's room for widening (above); trying
gaps by trial (a lowering a try, and no least); narrowing once after a draw that
widened the rows (a second draw isn't worth up to 1080 nm on 8 of the 57
layouts, which no block's area needs); choosing orientations by topology search;
adding a joint placement/routing solver before a concrete need (rows' order, x
and fingers stay placement's); gaps between frames pinned only, as
proposals/done/composition.md's step 5 had them (the Miller OTA's `stage_gap` is
a least, and its author would find the rest by trial); a gap widened by its own
room alone where its images' room is wider (the rows unlike their images,
above); each of a set widened to the widest that a room which holds them apart
gives any of them, as commit 8b019113c drew them: taller than the room that
holds them equal needs, the current DAC 52.82 µm against 52.58 µm, and the
widest can exceed a latch-up distance that the room held, so that placing the
rows again refuses where it found a fit; for a set with a pinned gap, the check
of mirrored rows summing the members' shares over its free gaps alone (it would
refuse a group whose rows draw as their images where the free gap is held, and
leave a free gap unlike its image where it passes the group).

**Frames side by side are placed in the one solve: each frame's rows' gaps and
the gaps between the frames are its variables; each two shapes of two frames
that placement's rules keep apart stand apart across or up and down, a choice of
the solve's; a gap between frames is at least its stated least and at least the
required gap that those rules give at the solve's heights, and a pinned one the
larger of the stated gap and the required gap; and the frames' height and width
count as the cell's box's, in the objective's lengths.** The solve's variables
are each row's offset and each frame's offset across (`$row.<name>`,
`$frame.<name>`), which what stands on a row or in a frame moves with, as every
shape that the IR places there does. The first frame's bottom row stands where
placement puts it, and the first frame at x = 0, as placing the frames again
keeps them; each frame's aligned row (`NativeRows.aligned`: its top row, its
bottom row, or the row whose rail `align` names) stands level with the first
frame's as placed, so that placing the frames again at the gaps that the solve
gives puts every row and every frame where the solve put it. Each frame's gaps
between its rows are as a stack's ("A gap between native rows is pinned, ..."):
at least as placed, those that the layout pins as placed, each transistor row
within its taps' latch-up distance, images equal.

Two shapes, `a` of an earlier frame and `b` of a later one, each where the
solve's offsets put it, face each other where neither stands above the other by
their space `s`: `b.y0 < a.y1 + s` and `a.y0 < b.y1 + s`, both vertical
separations failing; at `s` = 0, where their y-ranges overlap. Their space is
the rules' (the crate `spacing`'s `obstacles_of`): between two layers the PDK's
space between them, and on one layer the larger of that and each shape's own
space, its layer's drawn space, a wide metal's or a capacitor's bottom plate's;
a passive row's drawing's clearance between its envelope and the other frame's
shapes, a resistor's every one, a capacitor's those on its bottom plate's layer,
as the rows above and below it keep it ("Frames of rows stand side by side,
..."); and 0 for an n+ and a p+ implant, and for a MIM capacitor's top plate's
projection and metal of its layer, which keep apart by not overlapping, the
projection kept too where the metal encloses it whole. The required gap at frame
`k`'s left edge is the least gap between its envelope and frame `k − 1`'s at
which every two facing shapes of frame `k` and of any earlier frame, each
earlier frame at its solved place, stand their space apart across,
`b.x0 ≥ a.x1 + s`, 0 where none face; every earlier frame, not only the one
before, as a well can reach past the next. The solve's coordinates and the gaps
are on the grid, and each distance rounds up to it, as placement snaps a frame's
offset up. A gap between frames that the layout lets widen, `auto` or
`at_least(n)`, holds two inequalities: at least the stated least between the
frames' envelopes, and at least the required gap; not at least as placed, which
is the rules' at the heights as first placed. A pinned gap between frames keeps
its meaning, as `place_frames` places it: the larger of the stated gap and the
required gap, which the solve holds by a choice, the stated gap or a pair of
facing shapes that asks more and then sets it.

The rules between two frames' shapes are placement's ("Frames of rows stand side
by side, ..."), between every two frames, the later right of the earlier, as
placement keeps each frame from every frame before it. Each two shapes that they
keep apart, one of each frame, stand apart across, the later frame right of the
earlier by what the pair asks, or up and down, the later's shape above the
earlier's by the space or below it, or a top plate's projection enclosed by the
metal: a choice of the solve's, which the differences before the solve narrow,
an option that they rule out dropped and a pair left one option a linear row, so
that the solve chooses only for the pairs that the frames' heights can bring
face to face. Each shape's edges are expressions of a row's solved offset and
its fixed geometry, which placement fixes about the offset: a shape that a row
owns moves with it; a well's bottom is its run's lowest row's diffusion's bottom
less the well's reach, and its top its run's highest row's diffusion's top plus
the reach; an implant's edge that doesn't meet the other implant's, at its row's
fixed place, at the end of its run the end row's diffusion's edge less or plus
how far the implant reaches past it (the implant's enclosure of the diffusion,
and for transistors as far along the gates' poly as the other implant keeps off
it); and an implant's edge that meets the other implant's halfway between two
rows is read at the farther row's place: a lower edge at the row below's
diffusion's top plus how far that row's implant reaches above it, an upper edge
at the row above's diffusion's bottom less how far its implant reaches below it,
a rule of the set, written down so ("The lowering's input, the IR and the
statements, ..."), which holds wherever the halfway edge stands between the two
reaches and keeps the choices' options differences of two offsets. No edge reads
a constant of a first placement, which a derived gap pinned would change: the
reaches are the PDK's figures on the grid, and the same edges give the required
gap. Placing the frames again at the solved offsets draws each halfway edge
between the two reaches, within the edges read, so their own clearances ask no
more than the solve held, and every row and frame stands where the solve put it.
In step 5's code of proposals/done/lowering.md, which pairs only the shapes
within reach of each other across, the frames fixtures had up to 58 such pairs
in a pass, of which the differences left at most 55 choices of two options and 3
of three, and the Miller OTA one on gf180mcuD, a choice of three, and none on
sky130A. The n+ and p+ rule, which no rule spaces, set no frame's place in
`frame_cases.py`'s frames or in the Miller OTA's, the only block of the 59 with
frames, on either PDK; that measures nothing of an implant's spacing to its own
kind. A frame's rows of cells' cells' shapes are among the pairs, every one at
every depth (proposals/frame_fill.md, step 7), which the step measured on the
DAC comparator's cells in frames side by side, unrouted, before merging any per
layer: the StrongARM beside the CDAC's two arrays, 1305 and 5760 shapes on
gf180mcuD, 1256 and 4442 on sky130A, gave 30 pairs, of which 18 choices of two
options, and 3, none a choice, the cells' rules adding 10 and 3 to those of the
rules between any two shapes; and the two arrays in two frames facing each
other, 2880 shapes each on gf180mcuD and 2221 on sky130A, 5309 pairs, of which
4668 choices of two options, and 577, of which 520, the cells' rules adding 450
on gf180mcuD and none on sky130A. Each drawing lowered in seconds, so the count
is no cost, and no shapes are merged per layer (the user's decision 14).

Across frames side by side, two shapes that placement places, each of a frame's
rows, are a choice of sides of this rule, never an order. A clearance candidate,
two shapes that the rules keep apart and the differences prove apart on no side,
of which one at least is the routing's, is the order completion's, which offers
every relation that keeps the two apart and reads no frame ("Every layout
completes its orders in the lowering's solve, ..."). No pair is both, as the
completion relates the routing's shapes with each other and with native ones,
never two native ones, and this rule reads the rows' shapes alone; and every
clearance candidate is one of them but two shapes that the proof takes as one
conductor (one object's, those that meet at a point of the graph, and one net's
that a native terminal or a rail joins). A diagram's or a script's graph on
frames states its orders, as on one frame. One layout routes its frames side by
side together: what stands in a gap between two frames, the lanes that join
them, faces both frames' things, and the text relates two frames only through
what crosses between them, so that what stands in one frame faces nothing in the
other by its written order, as the frames' heights are the solve's
(stick_format.md, "The layout and its frames"); where the proof needs two such
apart, the completion relates them as any two objects. Rows that alignment puts
at one height have their rails level, so that a run between them is straight
("Frames of rows stand side by side, ..."). *Rejected:* several layouts side by
side, composed, or joined by named connectors (the gap's routing would belong to
neither, and its orders would be stated by neither).

The frames' height and width count as the cell's box's, which holds every shape
that they draw, in the objective's lengths ("The lowering's objective is
lexicographic: ..."), after the fewest single cuts and the line ends, so that
the frames widen for a second cut, or a room along its line, as a stack's rows
do; the single-cut pass reads their span, their height and then their width,
before the wire length, and a decide pass holds the frames' floor, which only
that span held from below, at least at the box's bottom; the ties are the key's,
the gaps between frames from left to right and then each frame's rows' gaps from
the bottom up, and the binaries of the choices of sides break none, the
coordinates deciding them. A request of one frame alone is refused where a pass
optimizes the span ("What of the native rows' names and frames the solve can't
hold is refused where it moves the rows, ..."). A gap pinned at the value that
the solve gave it draws the same cell by the same orders, the gaps' stated
bounds held only after the discovery ("The lowering's input, the IR and the
statements, ..."). In step 5's code, the Miller OTA on gf180mcuD takes its 39
line ends to none, 1.56 µm taller, 2443 rather than 2334 µm², within its 3500,
every expectation met, its route end pads 26 rather than 67; on sky130A it draws
the same cell without the two gaps that the block stated for its second cuts;
the frames fixtures keep no connection by one cut where main kept up to 9; and
the 59 layouts take 6.5 % less CPU, 642.5 rather than 687.4 s: the matched
groups' keep-off, read in the discovery problem, rules out more of its sides
before the solve, which takes the StrongARMs, the DAC comparator and the double
tail on sky130A to about half their time; the Miller OTA takes 3.6 s less on
gf180mcuD, which main lowered three times, and 3.1 s more on sky130A, which main
lowered twice, each time with the rows where they stood, as one solve of its
rows' and frames' places with the rooms costs more than two of the rooms alone.
*Rejected:* placing the frames outside the solve, again at the room of a failed
solve, as before step 5 (it decided by failing and solving again, and drew what
that reached first: on `frame_cases.py`'s LEVEL on gf180mcuD, a gap pinned alone
at its derived 2020 nm put two others 45 nm wider); a free gap between frames at
least as placed (the rules at the heights as first placed, which the solve
leaves); a pinned gap between frames exactly as stated (it would fail where the
rules ask more, as `frame_cases.py`'s BOTTOM at gaps of 0 has them ask, which
`place_frames` places at the larger), or kept at least as first placed (BOTTOM's
stages at (0, 0), the second stage's middle gap 4 µm wider, stood 2260 nm apart
derived and 860 nm stated, and a gap pinned at its derived value would draw
otherwise); keeping each frame's aligned row where it stands, as the room does
(placing the frames again would put the rows elsewhere than the solve put them);
the shapes of neighbouring frames alone (placement keeps each frame from every
frame before it, and a well can reach past the next); an implant's halfway edge
read exactly (a sum of two offsets, which the choices' differences don't take,
for a rule that set no place), or where it stood at the first placement,
relative to the farther row (a constant that a derived gap pinned would change,
which breaks the pins' guarantee); a choice of sides of this rule for a routing
item against another frame's shapes, in place of the order completion (the
completion relates them by every relation that keeps them apart, as it relates
two objects within a frame, so that one rule completes every pair of which the
routing holds a shape); the rules between the frames' shapes as constraints of
the error's room (which shapes they hold between depends on the heights that it
solves for).

**What of the native rows' names and frames the solve can't hold is refused
where it moves the rows, never sooner: two rows or two frames of one name, and a
frame whose rows don't stand together, where it moves them; a frame's list whose
first or last row isn't its top or bottom one, where the cell's top or bottom
edge moves with that row and the solve can move it apart from the frame's own;
rows of two frames where no frames stand, where a pass optimizes the rows' span
or a room's solve frees them as one stack; and a frame alone, where a pass
optimizes the span.** The solve moves each row by its offset's variable, which
the row's name names (`$row.<name>`), and each frame across by its own
(`$frame.<name>`), so two of one name are one variable, which can't stand in two
places, the gap between them a relation of it to itself: refused where the rows
are read for a solve that moves them, its gaps free (row_places.rs's
`free_rows`), in words that name the name. The rows stand frame by frame
(placed.proto's `Rows.rows`): the solve moves each frame's rows as a stack, its
span from the frame's top row to its bottom one, but its gaps, which `least` and
`stated` list, pair only neighbours of one frame (`Rows::adjacent`), so a
frame's rows that another frame's row stands between leave a row that no gap
ties to the rest of its frame, which the solve moves as far as its box and a
room's solve can't place: refused where the rows are read for a solve that moves
them (`free_rows`), in words that name the frame, its two rows apart and the row
between. Each frame's rows stand together in any order of the frames, as every
reading of a frame's rows takes them by the rows' frames (`Row.frame`). A
frame's list (`Frame.rows`) names its rows from the top down, of which the
lowering reads the first and the last alone, as the rows that the cell's top and
bottom edges hold the frame's shapes from (graph_rows.rs's `frames_edge`); a
side edge holds them from the frame's offset across and reads no row of the
list, so an empty list is refused for a top or bottom edge alone, which every
pass but the single-cut one has, its cell's box's ("The lowering's objective is
lexicographic: ...", the lengths). A first or last that isn't the frame's top or
bottom row by the rows' frames gives the edge a row that the solve may move
apart from the frame's own: with frames aligned at their tops, a list that
begins with the first frame's bottom row, which stays where it stands, holds the
edge where the frame's shapes stood while its top row rises, so that a frame
whose shapes can't stand under a fixed edge, which conflicts with its own list,
decides with them past the edge. It is refused where the solve can move the two
apart (`listed_end`), in words that name the frame, the row listed and the
frame's own, and taken where the solve holds them to one displacement wherever
it moves them, which holds the edge where the frame's own row would: two rows
that it pins, as a pass that moves no row, a drawing's, pins them all, and two
rows that the alignment holds level (`Rows::aligned`). A gap pinned between them
ties them only after the discovery, which the single-cut pass and a room free.
Where no frames stand, the span is one stack's, its top row's offset with every
row but the bottom one moved, each two neighbours a gap; but the gaps pair only
neighbours of one frame's name, so rows of two leave rows that the span moves
and no relation ties to the bottom one. A frame alone's width is its offset
across, which stays where it stands and which only a relation between two frames
names. Each would give the objective a term that no relation names, so each is
refused where a pass optimizes the span (row_places.rs's `span_held`, from
assembly.rs's `decide`), the request's failure, in words that name the rows and
their frames, or the frame. A room's solve where no frames stand frees the rows
as one stack too, each two neighbours a gap with its statement, so of rows of
two frames its gaps would take one pair's statement for another's and leave
pairs out, or, where `stated` lists none, which pins each gap as a list of each
pinned does, report a gap between two frames' rows that no statement of the
layout's gives: refused there (least_gaps.rs's `lowest_room`), in the same words
(`Rows::one_stack`). Placement gives none of them: its rows' names are unique,
one frame's rows are of no frame, `""`, `place_frames` places two frames or
more, each frame's rows together, and each frame's list is its rows'. A request
that decodes may hold them all (the rows' names may come twice: "The lowering's
requests and its results, ..."), and the lowering reads them where it moves no
row: a drawing request draws rows of one name, of two frames, or of a frame
whose rows stand apart, where they stand, and holds the cell's edges where the
frames' shapes stand whichever rows a list names; and a room's build, which
reads the span through the order completion but never optimizes it, takes a
frame alone, whose room is its stack's gap, in its frame. Rows of one frame, of
any name, where no frames stand, are one stack, as rows of `""` are, and are
taken, a drawing reporting their gaps in that name (`GapTaken.frame`). An
objective's term of a variable that the metric doesn't hold, which a request
that the reading missed could still give, is the lowering's own fault, which
names the variable (metric.rs's `objective_of`): a failure of the request's
result, not a panic of the program. *Rejected:* refusing them where the request
is decoded (sooner than its reading fails: a drawing that moves no row draws
rows of two frames, and a room of a frame alone holds); refusing rows of two
frames or a frame alone where the span is built (a room's completion builds it
and never optimizes it); refusing every frame's name but `""` where no frames
stand (rows of one name read as one stack); reading rows of two frames, where
none stand, as stacks apart (no placement gives them, and nothing would place
one beside another); holding a frame alone, its width a constant left out of the
objective (no placement gives one: its rows are a stack, given with no frames);
a panic for an objective's term of no variable (a missed case would end the
caller's lowering with a bug rather than fail its request); refusing a frame's
rows apart only where a pass optimizes the span (a room's solve frees them too
and can't place the row that no gap ties, its room undetermined); each frame's
rows required in the frames' order (every reading takes a frame's rows by the
rows' frames, which the order changes nothing of); a frame's top and bottom rows
read from the rows' frames in place of its list (the request says two things of
one frame, and nothing says which it means); a list refused where any of it
disagrees with the rows' frames, or wherever it is read (the lowering reads its
first and last alone, and an edge built on rows that don't move holds the
frame's shapes where they stand); a list refused wherever its first or last row
isn't the frame's own (rows that the alignment holds level hold the edge alike,
and the request decides as with the frame's own list); a pinned gap counted as a
tie (the single-cut pass and a room free it); an empty list refused for every
edge (a side edge reads no row of it); a room's solve of rows of two frames
refused only where `stated` lists gaps (two requests of one meaning would answer
apart); and a room's solve reading rows of two frames as one stack, the gap
between the frames pinned as one that the layout states none of (a gap that no
statement of the layout's gives, of rows that every pass that moves them
refuses).

**A tap row states its optional rail height on `tap(..., rail_width=nm)`, a
choice of native placement.** A supply rail that the rows' sources strap to
carries their current. Its requested height is a physical implementation choice,
taken from the block's PDK-specific parameters; omitted, placement derives the
least from the PDK's rules. Placement keeps the rail's via-pad, matching and
grid requirements and the space its Metal1 needs, including wide-metal space. A
larger matching enclosure may enlarge the requested height. Rows placed again at
wider gaps keep their declared heights, and the lowering takes each rail as
drawn: a landing's pads within it, an array across its height, and a wire that
continues it as tall. The legacy `rail_widths` mapping remains accepted for a
tap without its own height; stating both is an error. *Rejected:* the lowering
widening the rail (it cannot move the rows that stand beside it); routing
`width` sizing rails (native placement draws them first); a required absolute
height (the PDK supplies the default); an absolute constant shared across PDKs
to stand for current capacity (their limits and via capacities differ). Keeping
the height off `tap` served the removed rows engine's plan-proto round trip, a
constraint that no longer applies.

**A row's description reports its checked tap distances at the final
placement.** Each transistor row retains its furthest diffusion point, distance,
limit and holding tap names from its native frame's placement check. Widening
gaps places and checks it again; translating a frame translates the point and
preserves the distance and rule. Describing starts no new distance solve.
*Rejected:* keeping measurements from the initial placement (widened gaps could
make them stale); solving again merely to print them.

## The lowering

**Budget the metric solve's work in CP-SAT's deterministic time and its
conflicts, never in time, as a guard against a solve that runs away, not as a
target, each limit set from measurement with stated headroom: 50 deterministic
units for each level of a solve and each query, 10 for each solve of a
conflict's narrowing, a fifth of the work limit, which a tool's raises with it,
100,000 conflicts for each search of one, and 200 units for a metric's solves in
all, always a build's; only a tool that a designer runs, or a test, gives
others, as the drawing program's own flags, which it passes on as the lowering
program's, never a field of a request nor a build's line, and each result names
its limits; Bazel's timeouts stop a hang in a build or a test, and in a tool,
which no Bazel timeout bounds, the tool's deadline on the drawing program.** The
units are CP-SAT's own count of its work, the same on every machine, at every
load and whatever the thread solved before (a patch of OR-Tools' keeps the last,
third_party/ortools/README.md), so a solve that reaches a limit does so
everywhere, and its error says to state some of the lowering's open choices
("The lowering decides every open choice inside one solve, ..."). Of the 11,155
solves that lowering step 3 exported, the most that one took was 1.574 units,
6.4 times below its limit; at OR-Tools 0ea2bb6cf, a solve of the 59 layouts
takes 1,881 conflicts at most, the double tail's on gf180mcuD, 53 times below
the limit, and a test's 6,240, in 3.1 units, 16 times below: metric_test's
minimum of a folded cascode tie-break that HiGHS 1.8.0 called infeasible; and
the folded cascode's whole layout, every lowering's metrics, took 72.1 units. In
step 1's ten layouts, drawn afresh, the most that a metric's solves took in all
was 3.6 units, the folded cascode's, 5.5 times below the budget. The conflict
limit is a deterministic backstop, as CP-SAT's deterministic time can
misaccount: without presolve, its search tried a free column's values from the
box's bottom one conflict at a time, and counted about 5e-7 units a conflict
(third_party/ortools/README.md); presolve solves that model at once, and the
conflict limit stopped such a search in about 11 s of CPU. A `Constraints`
carries its metric's work on to the next one (`settle`), with what each kind of
its calls spent. A limit is no target for a block's lowering to fit: it is set
at about twice the most that every block's layout measured, and a block whose
solve needs more states some of its choices, as the error says. When the vias'
rooms, the rows' gaps and the orders joined one solve (step 3 of
proposals/done/lowering.md), the most that a metric's solves took in all, on the
59 layouts, was the current DAC's decide pass on gf180mcuD, 44.2 units, 22.9 on
sky130A, and under 7 everywhere else, at the OR-Tools of then; the most that one
solve took was 1.23 units, a run of 24 binary ties ("The metric solve breaks its
ties in the graph's order"). With the pads' line ends and the connections
counted by the rooms, the current DAC's decide pass on gf180mcuD took 53.2
units, 22.0 on sky130A, and every other layout's lowering under 6 in all: the
basis on which the budget was set, 110 units, 2.07 times that most; the 20
before fit no decide pass of the current DAC's, which with each binary tie a
solve of its own took 291.5 units. At OR-Tools 0ea2bb6cf, measured per pass
(`Work`), the most is the current DAC's decide pass on gf180mcuD, drawn from its
stick diagram since commit 00f832203: 13.5 units before the rooms of the end
pads, and 28.9 with them ("The lowering keeps the room of the end pad ..."), 3.8
times below the budget (its picture's layout before the port, 17.8 and 36.4);
the folded cascode's 2.6 and 9.3, the mirror bank's 2.0 and 3.5, every other
layout's under 1.2. With every coordinate's tie in the decide pass's one solve
and the draw pass drawing its point (proposals/done/lowering_objective.md, step
4), the most is the folded cascode's decide pass, 50.5 units, 2.2 times below
the budget, where it took 35.2 before, and the current DAC's on gf180mcuD 32.8,
where it took 30.3; the 45 layouts' decide passes take 137.7 units in all, where
they took 105.2, and their draw passes none, as they solve nothing and prove
each side by the differences; every solve stays under its 10, as each layout
draws at a build's limits. With the lengths one level, the cell's box K times
with the wire length (proposals/done/lowering_objective.md, step 7), the most is
still the folded cascode's decide pass, 51.8 units, 2.1 times below the budget;
the 45 layouts' decide passes take 163.6 units in all, 19 % more, and some twice
what they took: the mirror bank's on gf180mcuD 10.5 where it took 5.7, the
resistor preamp's 9.0 where 4.7, the low-offset OTA's on sky130A 6.1 where 2.4.
What doubles it is the completion: a room at the bound of its via's rooms for
its cuts comes near more shapes than the via's pads at one cut, and each such
pair is a candidate whose relations are binaries of the solve, with the option
rows of the rooms' edges. Every limit's failure propagates (`metric.WorkLimit`):
nothing recovers from it by drawing other geometry, as the second cuts' recovery
did before step 3, and the layout states choices where it says so. The 60
CPU-second and 300 wall-second budgets that these replace counted time, which
depended on the machine and its load: a parallel run of the repository exhausted
a 30-second wall limit, and then a 30 CPU-second one, on nominal geometry. A
golden test of many size variants selects a larger Bazel test size and shards
(`layout_golden_test`'s `size` and `shard_count`, as `framework_tests`' do); the
blocks' goldens, of their parameters only, are small.

The work limit rose from 10 to 50 and the budget from 110 to 200 (2026-12-05),
with the conflict limit kept at 100,000 and each solve of a conflict's narrowing
kept at 10 units, so that a moderate one-frame block isn't on a cliff edge. A
downstream sampler of 29 transistors, one frame of eight rows, about 45 tracks
and 16 columns, met the work limit of 10 in its decide pass's level of the
cell's extent, and a small edit of its diagram moved it from failing to drawing:
its lowering rerun with no statements at the Ledare it was pinned to then
(80355afd2), at raised limits, finished that level in 21.8 units and its decide
pass in 42.38 in all (42.68 with its single-cut pass), with no conflict in the
level, which is the solver's headroom alone, as the drawing then failed a fill
layer's clearance (`ndmy`) after the lowering. Four more blocks of that project
state choices only because they met the work limit. Large flat solves are no
intended use (their iteration time is poor). Their remedies are stated choices,
subcells and pinned choices, not the limits, so the limits are the smallest
values that give a moderate block ample headroom. They keep a failing build's
time to fail tolerable, and a designer who accepts a slow build gets one.
Measured with each CP-SAT call's units and conflicts logged (at main fbcbaa972),
the repository's 273 block layouts that drew, of the 280 asked for (the other
seven fail by design, as fixtures of failures), took at most 4.21 units in one
logged call (the current DAC's decide pass on gf180mcuD), 52.3 in a pass's
metric solves in all (the folded cascode's decide pass) and 247 conflicts in a
call. Of the moderate downstream blocks drawn at that main without the
statements that they state for the limit, the most was 6.8 units in a call, in
the SAR logic's control's own decide pass (48.5 in all, without
`cut_choices("heuristic")`), and the most in a pass's solves in all 82.5, in the
decide pass of the control's subcell `hold` (3.3 at most in a call); the
sampler's decide pass took 2.8 and 21.1. The comparator's preamp without its
`single_cuts` and `cut_choices("heuristic")` took 109.6 units in its first level
and 217.4 in its decide pass, a flat solve of 9,277 columns and 54,350 rows,
which the limits are not raised to admit. 50 is 2.3 times the sampler's hard
level, whose need moves by more than twice between neighbouring diagrams, 7.4
times the control's and 12 times the repository's most. 200 is 2.4 times the
control's subcell's 82.5 and 3.8 times the repository's 52.3. The current DAC's
diagram with every track freed, whose decide pass met a work limit of 10 at 18.7
units of its solve of the lengths, solves within these and stops at a proof. The
conflict limit stays: no logged layout solve took more than 636 conflicts (a
level of the preamp's `logic` subcell, drawn at raised limits), where the
narrowing probes below reached 100,000, and the hard levels are CP-SAT's
presolve and linear relaxation, not search, at about none a unit, while the
searches of the probes below took about 1,800 to 8,800 a unit. Five rows that
can't hold, in the narrowing's form, in four constructions, each stopped at a
work limit of 10, after 30,816 to 87,549 conflicts; at a work limit of 40, three
of the four stopped at the conflict limit, at 16 to 22 units, and the fourth at
the work limit, at 40 units and 70,912 conflicts. So in those three the conflict
limit, not the work limit, bounded the search, and raising it with the work
limit would let such a search run longer for no solve that needs it. A
narrowing's solves keep 10 units (metric.rs's `NARROW_WORK_LIMIT`, a field of
the limits, `narrow`, that each trace's model records, or the work limit where
that is less, and the budget left where that is less still), as the conflict
limit can't bound every such search: the narrowing's search that descends a
decision level a value (third_party/ortools/README.md) takes no conflict past
its first 12,925 and took 3.8 GB at 10 units, about 0.9 GB a unit past its
descent's start, so that at 50 it would take about 40 GB, a projection, as four
reconstructions of such rows stayed under 280 MB. That is a build's: a tool that
asks for another work limit asks for a narrowing's in the same proportion, a
fifth of it (`Limits::narrow_of`, which `lower` sets from its `--work-limit`),
so that `stick_pin`'s 1000 gives each of its narrowing's solves 200 units: the
work limit times the ratio, taken first, so that the largest work limit gives a
finite fifth, and one whose fifth rounds to nothing gives the least positive
double, as a narrowing's limit is positive (Sol's review of #301: multiplied
first, 1e308 gave infinity, which left the narrowing the work limit, and 5e-324
gave 0, which the native narrowing refuses). At 10 whatever was asked,
`fd_ota`'s three frames stopped at the same 199,510 rows at a build's limits and
at `stick_pin`'s (proposals/frame_fill.md, step 5), where a designer had raised
the limits to learn more. A designer who raises them accepts a longer search,
and its memory, which the projection above puts at up to about 0.9 GB a unit of
a search that descends without conflicts; a build's stays at 10. A narrowing
that a solve's limit stops returns the rows that it has so far, saying that it
stopped, as it did at 10, and the solve's infeasibility stands. A trace whose
limits don't hold the narrowing's, written before it, replays its narrowings at
its own work limit, as they ran, so that a tool's trace at raised limits replays
exactly, and one that holds it replays at it. A level that meets the work limit
takes about 15 s of wall-clock time at 0.3 s a unit, as the sampler's hard level
took on a lightly loaded machine, and about 2 minutes at a load of 40 on 18
cores, where the preamp's first level took 2.5 s a unit. A metric that spends
the budget takes about 1 minute at the first rate and about 9 at the second,
where 110 took about 5. The contradictions measured failed well within that: the
mirror bank's same metal kept off its gates at its proof in 5.7 s of the
lowering's CPU, at the limits of then, 10, 100,000 and 110, and the lowering's
test cases that narrow a conflict in seconds each.

The limits are one value, `Limits` (metric.rs), which the program `lower` takes
from its flags, `--work-limit`, `--conflict-limit`, `--budget` and `--workers`,
a build's where they are left out, and hands its entries (the crate `passes`),
whose solver, the request's (traces.rs's `Recorder`), gives it to each metric as
it is built, of every pass and of the room, and each metric each of its calls of
CP-SAT (cpsat.h's `SolveLimits`). A build always solves at a build's limits (50
units, 100,000 conflicts, 200 budget, 1 worker), and the build enforces it:
nothing that block code can import gives the program a flag. One route gives
them: the drawing program takes the four as flags of its own
(draw/draw_arguments.rs's `LIMITS`), which it passes on to each request's run,
the room's among them, as draw_test holds, for a drawer in a tool's or a test's
process (`DiagramLayout.drawn`'s and the test edits' `limits`,
drawers/diagram_drawer.py's `limit_words`) and for the stick harness, which
draws by the program (framework_tests' stick_layouts.py), so that a tool that
draws a block draws it at its limits; it refuses a value that the lowering
wouldn't take and a flag given twice, in its own words, before it reads a file,
and its failure's record names the limits that the request that failed was
solved at (draw_failure.proto's `limits`). No build gives them: no line that
layout.bzl gives the program, a block's own drawing's or a subcell's of any
level, of a diagram's or a script's, names one, which the drawer-lines tests
hold of the layouts whose lines they read (ledare/layout/drawer_lines.py); the
lines are layout.bzl's alone, which block code doesn't write. Adding the
program's flags only when the harness moved onto the program was rejected: a
second change of the drawing program, which every layout action runs, so a
second rerun of every layout for the same four flags. The Python runner that
gave the lowering's program flags, routing/tool_limits.py, a target that
framework_tests alone could see, went when the harness moved onto the program,
its one tool, and `routing/lowered.py` and its tests went with Python `Layout`
in step 17. The tools that raise them are the search for a better track order
("The search for a better track order proposes, ..."), for its freed draws
alone, as a freed lowering may need more work and benefits from parallel
branching solves (`stick_search --limits` and `--workers`, handed to
`stick_draw_report`, through the harness's `stick_layouts.draw`), whose report
records them (`DrawReport.limits`), and a block's `<block>_stick_pin`, for its
free draw alone ("A block's `<block>_stick_pin` states back into its diagram
..."). A tool that a designer runs, `bazel run`'s, is under no Bazel timeout, so
stick_draw_report, whose draws stick_search's are, gives the drawing program a
deadline of an hour of wall-clock time (`stick_layouts.draw`'s and
`run_drawing`'s `deadline`), far past any variant's drawing, and stops it there
with the processes that it started, the lowering's among them, the report's
DEADLINE, as `<block>_stick_pin` does each run of it, through
`DiagramLayout.drawn`'s `deadline`, an hour unless its `--deadline` gives
another; a test gives none, as Bazel's timeouts bound it. Every result names its
limits (lowering.proto's `Result.limits`), which the drawing program's failure
records carry (`LoweringRefusal.limits` in `draw/lowering.rs` and
`DrawFailure.limits` in `draw_failure.proto`, surfaced on
`DrawingRefused.limits` in `drawers/diagram_drawer.py`), and so does every
metric's trace (trace.proto's `Model.limits`), which the replay builds it again
at, so that a tool's solve is never taken for a build's. A failure names the
limit that it met at its value: a solve's work limit, a solve's conflict limit
where one of the searches of the stopped level or query reached it and that call
stopped short of its deterministic-time cap (the work limit, or what is left of
the budget where that is less; `cpsat.cc`'s `Limit` and `Stopped`), the
conflicts that a call reports being worker 0's count across its searches and
those that a solve reports the most of its levels', or the budget, each the
shortest decimal that reads back as it (50 and 200 at a build's). A solve's work
limit applies to each level of the solve and each query separately: CP-SAT's
native solve (`cpsat.cc`'s `Solve`) runs the objective's levels in one call,
each limited to the work limit, its `solved.work` adding up the work that each
level reports, so that a stopped solve's total is the earlier levels' work and
the stopped level's, which reached the limit (a parallel level may pass it a
little), and what that level needs to finish is unknown. A conflict limit isn't
a level's alone: CP-SAT applies `max_number_of_conflicts` to each internal
search of a level or query, and a level may run several and report their
conflicts together (`cpsat.cc`'s `Stopped`), so that the conflict limit's words
name the level or query whose solve met it, as the work limit's do, and say that
CP-SAT applies the limit to each search of a solve separately, and that what the
one that stopped would need is unknown. The words say so: "reached its work
limit, 10 of CP-SAT's deterministic units, which applies to each level of a
solve and to each query separately, so that what the one that stopped there
would need to finish is unknown", and what the calls spent follows as added up,
"(in all, its 1 solve spent 12.15 of them)". The budget is a total across a
metric's solves, which may run out with the work added up exactly at it, or, of
a parallel solve, a little past it, as CP-SAT checks a portfolio's limits at its
workers' synchronization points, so that its words say that the solve "exhausted
its total budget of 200 of CP-SAT's deterministic units", which holds either
way, not that it exceeded it, and what the calls spent follows as it did. A
downstream block's decide pass said "its 1 solve spent 12.15 of them" of a limit
of 10, which its user read as a little over it, and so as a diagram to tip with
details; at the pin, with the limit raised by hand to 11, 12, 14 and 17, the
words said 13.5, 14.5, 16.5 and 19.5 (the earlier levels' 2.5 and the limit each
time), and the level finished at 22.

The advice of a solve's limit and of the budget comes first, in the order below,
and the counts of what the pass left open after it. Measured on that block's
decide pass alone, which spent 21.1 units with nothing stated:
`cut_choices("heuristic")` 15.0; each via's `cuts` stated as a drawing that drew
chose them 8.3; each gap between rows stated as chosen 10.1; both 2.9, each
drawing the same cell. So the words name the vias' cuts and the gaps, as a
drawing chose them, then the heuristic mode where a room isn't in it, and
subcells for a large layout ("Lowering boundary and limits" of lowering.md), and
an order between two items last, where an order or a pad's side is open, each
where it applies: neither an order nor a gap between frames was measured
(pinning a frame's gap may add a clearance choice, `row_places.rs`), so the
words don't quantify them. The single-cut pass models every via with room for
one cut, frees every gap, stated or not (`stated_gaps`' `dry`), and opens no
choice among ambiguous orders (`open_orders`' `choose`), so that it has no cut,
gap or ambiguous order to pin: its advice is subcells alone, its counts staying;
it may still build its matched groups' keep-off choices, which a group's waiver
skips, and the words don't advise waiving an intent. Words that name a statement
of Stick, the `<block>_<pdk>_choices` target that holds what a drawing chose, or
the block's `<block>_stick_pin`, which writes those statements, are the located
notes' of a stick diagram (a script's drawings write no such record), where the
pass, not the single-cut pass, left a via's cuts or a gap open, before the lists
of pairs and rooms and whether or not the failure names anything placed, as the
pass that left a gap open alone names no item; they say a gap's statement needs
its bands or frames labelled, as an unlabelled band has none and an unlabelled
frame's stands with a placeholder (`draw/choices.rs`); the lowering's own words
serve procedural layouts too, and say nothing of either. It names too what spent
the work, so that a designer knows which choices to state and a tool which limit
to raise: the pass whose metric met it, the level or the query whose solve met a
solve's limit, and the calls of CP-SAT of the metric's chain
(`Constraints::settle` carries it from one metric to the next), by their kind,
solves, clearance queries, points within half the box and conflicts' narrowings,
each with how many called it and the units that they took, the stopped call's
among them (lowering.proto's `WorkLimit`, `Pass` and `Spent`; "A lowering's
failure holds as records ..."); and, where the pass's solve or its proof met it,
what the pass left its solve to choose, by the graph's names (`OpenChoices`),
which says which choices to state. The metric adds up its calls' work by kind as
it adds up its work (the crate `work`), and the entry names the pass, which the
metric doesn't know: a room's request's builds and solves are the room's,
whichever pass they make again. A limit below a build's is a limit as well, a
quicker answer that proves less, as a limit is a guard: a tool may ask for one,
and its result says so. A flag's value that isn't valid (a work limit or budget
that isn't a positive, finite double, a conflict limit that isn't a whole number
from 1 to 2^63 - 1, or a worker count that isn't a whole number from 1 to 2^31 -
1\) is a wrong command line, exit 2.

*Rejected:* budgets of CPU or wall-clock time (above); keeping 10 and 110 (a
moderate block's solve sat on their edge, and whether it drew turned on edits
that had nothing to do with its correctness); ten times every limit, 100,
1,000,000 and 1,100 (a work limit of 100 nearly admits the preamp's flat solve
of 109.6 units, an unintended use whose answer is stated choices, and a failing
build would take ten times as long to fail, for headroom no moderate block
measured needs); a conflict limit raised with the work limit (the hard levels
take no conflicts, and only a search that runs away would use them); a
narrowing's solves at the work limit of 50 (a search that descends without
conflicts could take tens of gibibytes, where a narrowing stopped at 10 still
returns its rows so far); a narrowing's 10 whatever a tool asks, as before (a
raised limit raised everything but the narrowing, which then said no more); a
flag of the narrowing's own (a fifth limit that every tool and the drawing
program would pass on, for one that follows the work limit's meaning); a budget
of 11 times the work limit, 550 (a failing build could take about 25 minutes at
a load of 40 to fail, where the most that a block's metric measured is 82.5); a
limit set as a target, at the most that a layout needs (the next layout to need
more would fail where nothing runs away); no limit (a solve that a block's open
choices made too large would run until Bazel's timeout stopped it, saying
nothing of which choices to state); deterministic time alone (it missed the
climb above, which ran for as long as it was let, and any other that it misses
would too); a field of the request for the limits (a build's request is the
caller's side's, built from a layout's snapshot on every path, so any path that
builds one could raise them, and nothing in the build would show it); a
parameter of limits on the caller's side's functions, `apply_lowering`'s among
them (block code can import them, so that no build raising a limit would rest on
a convention); a purity rule that refuses the call (a lint of names, where
visibility is the build's own judgement); an environment variable or another
setting of the process (a build would take it from wherever it ran, which the
build can't see, and the result wouldn't name it); refusing a limit below a
build's (a guard set lower still guards, and a tool's quicker answer names its
limits); words that quote the constants (a tool's raised limit would be
misnamed, and a solve that met its conflict limit would be said to have met its
work limit); a failure that names the limit alone (a budget that a proof's
hundreds of clearance queries spent reads as one that the solve spent, whose
choices a designer would state in vain); the calls' work in a trace alone (a
build writes none, and the failure is what a designer and a tool read); the work
by call rather than by kind (a proof's hundreds of queries, where a count and a
sum say which kind spent it); the total beside the limit with no word of the
levels (the words of a total over a limit read as a little over it); one wording
for both limits (a conflict limit holds each search, not each level, which a
level may run several of); the stopped level's own work and the earlier levels'
carried in the record (the native solve returns the total alone, so that it is a
change of `cpsat.h`'s result, the crate's and the proto's for words that the
limit's meaning already makes); the advice in the order of the counts, the
orders first (the list invited a dozen builds of trial of orders, which the
measurement didn't cover, before the cuts and gaps, which it did); the same
advice for every pass (the single-cut pass has no cut, gap or ambiguous order to
pin); the budget said to be exceeded (the work added up may stand exactly at it
where it runs out).

**The metric solve runs CP-SAT, OR-Tools' solver, at a pinned commit of its
main, behind a native boundary: C++ builds each model from arrays that the
lowering's Rust hands over, and runs a solve's levels, and a conflict's
narrowing, in one call each, on one worker in builds (and optionally several
workers in designer tools for `Solve`'s lead objectives and binary tie runs with
open binaries), with presolve but without its dual reductions, with
`use_objective_lb_search` on single-worker solves and a prepended
`objective_lb_search_max_lp` worker in multi-worker portfolios, each after the
first from the point before it, over a box that every drawing lies in; an
optimum counts only where its bound proves it exactly, and every point is
checked in exact integers.** Every solve and clearance query of `IntegerMetric`,
and the narrowing of a conflict, go to it (the crate `cpsat`, over cpsat_c.h's C
ABI), from the lowering's Rust. HiGHS, which it replaced, gave wrong answers
that Ledare kept adding rules around: 1.8 to 1.10's presolve called feasible
rows infeasible, 1.12 to 1.15.1's called worse points optimal, and 1.11.0, the
pin, given an exactly feasible start, could stop at the root calling the start
optimal, 7.8 % worse than the optimum (lowering step 3), which no option fixed.
On the 11,155 metric solves that step 3 exported from the ten layouts that step
1 profiled, CP-SAT gives every verdict and optimum that HiGHS recorded, the
three faults' true optima, and the same point and work in every run; it took
96.9 s of CPU on the solves with binaries, where HiGHS took 315.4 s, its worst
98.8 s, and 20.5 s on those without, where HiGHS took 15.6 s. On every integer
solve of main's 59 block layouts (17,885), its verdicts and optima were HiGHS's,
so no golden moved. The boundary is native as CP-SAT's Python API, measured
while the lowering was Python, built the models row by row, at about 1 µs a
nonzero: 209.8 and 88.5 s on the same solves. The crate `metric` hands over the
rows in compressed sparse rows, their bounds, the objectives, the ties and the
columns that others determine, through the crate `cpsat` and cpsat_c.h's C ABI,
whose calls catch every exception of the C++, so that none unwinds into Rust;
C++ builds each `CpModelProto`, runs the levels, each objective's optimum then
held and each tie at its least but where the rows settle it (cpsat.cc's
`Settled`, "The metric solve breaks its ties in the graph's order"), and returns
the point, the optima and the work. Every solve and every clearance query ranges
over one box: each variable without bounds of its own, all but the binaries,
stands within ±2^31 grid units, 2.1 m at 1 nm. So every point that a solve
returns lies in the box, and with it every drawing, which is such a point: a
minimum over the feasible points in the box is no more than any drawing holds,
and a clearance proved over the box holds for every drawing, even where the box
binds a variable that isn't a coordinate, as the drawn point is in the box too.
A minimum is the box's, with no verdict of unbounded, and it bounds every
drawing because every drawing lies in the box, whatever its sign: a clearance
that it proves holds, and one that it doesn't fails, which an order then has to
hold. It needn't be near the box's edge: where the box binds a variable through
another, the minimum is anywhere, as x - t = 50000 with y = 75000 t gives x's at
21,367, where y reaches the edge, a bound all the same. In the exported solves,
the four clearances that HiGHS called unbounded have minima near the edge,
-2,147,482,469 grid units, which fail them. A solve whose result, a tie or a
variable of an objective, lies beyond half the box is a fault of the model,
`Unanchored`, naming the variables, as no coordinate of a layout comes near it
(they are under 10^7 grid units); where the other variables of a solve that
breaks only some ties stand is no result, and CP-SAT leaves those that nothing
holds at the box's edge. An optimum counts only where CP-SAT's integer bound
equals it exactly, with no gap allowed, compared in 128-bit integers, as 2^56
and 2^56 + 1 are one double. Infeasible raises `ConstraintError` for the first
solve, whose conflict the narrowing finds, and is the solver's fault
(`LayoutError`, naming the level) for every solve after it, whose rows the point
before met, and for a clearance query; a solve from a point can't end above it.
Presolve is on, the path on which CP-SAT is mostly run: without it, CP-SAT
stalls on trivially feasible models that a narrowing's trials can be,
`x0 - x1 >= 118` and `x0 + x1 = 0` among five free columns, trying `x0`'s values
one conflict at a time while its deterministic time hardly advances (77,674
conflicts in 10 s, 0.042 units; 9.15 too: third_party/ortools/README.md), which
presolve's affine relations solve at once. Its dual reductions are off
(`keep_all_feasible_solutions_in_presolve`): their rounds ran to CP-SAT's cap of
1,000 on first solves, narrowing free columns from the box a step at a time, and
#5552's wrong optimum was theirs. So the exported solves took 96.9 and 20.5 s,
against 103.6 and 32.6 s with dual reductions and 72.3 and 17.5 s without
presolve, a cost small against the layouts' own time (step 1's ten drew alike),
and the most that one took was 1.574 deterministic units and 216 conflicts. The
pin is a commit of main after 9.15 that holds the fixes of those answers
(google/or-tools#5552, #5293 and #5564), of others in cuts and the LP, and of
level-zero propagation that crept across the box until it ran out of memory;
//third_party/ortools patches it, a test of its own holds the issues'
reproducers and the creep's, and it moves to v10.0's tag once there is one
(pdks_and_tools.md, "OR-Tools' CP-SAT is built from source by Bazel, ..."). The
solver's faults are caught by the exact check of every point, in C++ and again
in the crate `metric`, and by `cpsat_rust_test`, which solves 64 of the exported
solves, a few of each layout's and kind's and the three faults, as recorded.
Single-worker solves keep `use_objective_lb_search(true)`: turning it off left
single-worker CP-SAT in linear scan
(`MinimizeIntegerVariableWithLinearScanAndLazyEncoding`), which stepped down a
wide ±2^31 box domain one unit per feasible solution with zero conflicts and
negligible deterministic time, hanging >1,000 s on
`ledare/layout/stick/expansion/fixtures/order_row_track_far.stk` (16 s with it
on). Multi-worker solves (`--workers=<n>`, tool-only, through the drawing
program's flags) leave `use_objective_lb_search` off on the base parameters and
prepend `objective_lb_search_max_lp` via `extra_subsolvers`, so worker 0 still
runs the exact objective-LB strategy to guard against linear-scan box-stepping
while the remaining portfolio workers (`default_lp`, `core`, `no_lp`, `max_lp`)
run without level-0 objective shaving (which otherwise stalls freed-order big-M
solves: with all 4 workers forcing `use_objective_lb_search(true)`,
`current_dac` on sky130A `--free=*` timed out past 240 s, whereas the hybrid
portfolio finishes in 39.1 s wall / 139.3 work). Multiple CP-SAT workers apply
only to `Solve`'s lead objectives and binary tie runs that have open binaries
and a non-empty objective, while `Minimize`, `Narrow` (CP-SAT disables
`sufficient_assumptions_for_infeasibility` above 1 worker) and coordinate ties
always run on 1 worker; on freed-order (`--free=*`) solves this gives 1.5×–4.2×
wall-clock speedups with byte-identical drawn geometry (the lexicographic
tie-breaks uniquely pin the point, though wall-clock race order can vary
deterministic work reported; in multi-worker mode `max_deterministic_time` is a
soft portfolio limit checked at worker synchronization points, so a parallel
solve can slightly overshoot its work or remaining budget and an already-proven
optimum is accepted before checking the budget for the next level; stop reasons
are carried explicitly in `cpsat::Outcome` (`kWorkLimit`, `kBudget`,
`kConflictLimit`) by comparing elapsed deterministic time against `limit.work`
rather than inspecting the cumulative conflict counter, because OR-Tools applies
`max_number_of_conflicts` per internal search (so in a multi-worker portfolio
other subsolvers can keep running until deterministic time expires even after
worker 0 reaches the cap, making `--work-limit`/`--budget` the effective
multi-worker stop); and `replay` ignores portfolio search counters and `solve`'s
full-vector point hash for `workers > 1` traces while verifying every proven
optimum, every tied variable, and witness feasibility and half-box anchoring on
untied variables), while checked-in block builds stay at 1 worker (measured
0.92×–1.04×, keeps single-worker solves bit-identical to `main`, and keeps Bazel
`LedareLayout` actions single-core without `resource_set` scheduling). CP-SAT
turns on random permutations where it finds itself in a unit test and the
parameters leave them unset, so they are set off, and its handler of SIGINT is
off, so that a timeout stops the process. *Rejected:* HiGHS at any version (each
has the faults above); two solvers, HiGHS, or OR-Tools' GLOP, for linear
programs and CP-SAT for the rest (two sets of faults and code paths, where the
narrowing needs no duals: "An infeasible lowering reports a conflict, ...");
CP-SAT through its Python API (above); a released 9.15 (#5552 and #5293 are
wrong optima, and #5564's wrong INFEASIBLE comes from the linear and at-most-one
presolve, the structure of the open choices' solves); presolve off, as at first,
for the speed above and as all three of 9.15's wrong answers were in presolve
(the stall above, and a clock that doesn't count it, on a path that CP-SAT is
less often run on); presolve with its dual reductions (their rounds above; the
corpus's solves took longer in all with them); turning `use_objective_lb_search`
off on 1 worker (hangs `order_row_track_far` >1,000 s in linear scan across the
±2^31 box); forcing `use_objective_lb_search(true)` on every worker of a
multi-worker portfolio (stalls freed-order big-M solves such as `current_dac`
sky130A past 240 s); multi-worker builds without a Bazel `resource_set` or on
`Minimize`/`Narrow`/coordinate ties (no gain on checked-in blocks, breaks
conflict-core assumptions in `Narrow`, adds thread-pool overhead on small
LP-like solves); `interleave_search=true` for deterministic multi-worker work
(measured 0.49×–1.03×, slower everywhere with ~2× RSS and 1.5×–4× work);
silently multiplying `max_deterministic_time` by `workers` (the CLI value is
CP-SAT's own limit); `exploit_integer_lp_solution` off, rather than the patch of
the fault that it had (lp_solution_assumptions.patch: the fault fixed where it
is, rather than a feature turned off); a solver in Rust (its work, and so the
limits' outcomes, would differ: proposals/done/lowering_in_rust.md, "Not
chosen"); the solver's own choice among optima as a result (the tie-breaks make
every coordinate's value unique, whatever path the solver takes).

**The metric solve breaks its ties in the graph's order.** Among the objective's
optima (wire length, then the cell's extent), `IntegerMetric::solve` minimises
each coordinate in turn, and the point it ends at depends on that order; a
problem of differences alone is solved without it, at the point that these ties
give in any order ("The lowering's objective is lexicographic: ..."). The
lowering gives the graph's (`Constraints.ties`): first the solve's own
variables, the cell's edges by side (bottom, left, right, top) and the pulls of
reaching ends by their correspondence's place in the graph and their pair's
place in it (`reach`), where they came when names were the order ("A wire's free
end, `end()`, needs an image under a symmetry statement, ..." was drawn so),
though no layout depends on it today; then the coordinates, in the order in
which the design adds its objects. Names were the order, so renaming an object
could move geometry where the objective ties: relabelling the StrongARM's column
G as Q moved its outputs' crossing steps from 1.495 to 0.28 µm off the axis on
GF180MCU. The StrongARM's stick test relabels its diagram so that the names of
every object of its graph sort the other way round, and requires the same cells,
both crossings, on gf180mcuD (framework_tests/private/strongarm_stick_test.py,
`test_relabelled_diagram_draws_the_same`): it fails with ties by name, and with
a graph whose order follows the names. The other blocks' stick tests relabel
theirs too, and the double tail's procedural layout's host's graph is lowered
with every name's order reversed (`routing/renaming.py`). No picture block's
default layout moved; six of the double tail's size variants did, and two of
them left a notch that a fill now closes ("The lowering fills the notch between
a pad and the native metal that its run leaves"). A tie-break is solved only
where the rows leave it open, so that every coordinate is what solving it would
give: `cpsat.cc`'s `Settled` runs exact 128-bit integer domain propagation
across every row (original rows, locked lead optima, reflections, and big-M rows
once their binaries fix) alongside the groups that others determine, starting
from each column's own bounds or the box; both term visits and column-adjacency
scans are charged against a deterministic propagation step budget
(`1024 * (rows + nonzeros + 1)`) so propagation work across the solve stays
O(rows + nonzeros) even on high-degree columns, wide rows, or creeping
nearly-parallel bounds, falling back to CP-SAT tie solves if the budget runs
out. A column whose bounds meet is fixed at that unique value (eliminating it
from later models), and a tie already at its proven lower bound isn't solved.
This replaces an earlier equality-and-difference-graph `Settled` (commit
2d555d169) that built its difference graph once before binary ties ran and
ignored 3-term big-M rows even after their binaries fixed: on the decide pass at
`kTieRun = 24`, it cuts `folded_cascode` on gf180mcuD from 1,040 coordinate tie
solves to 130 (24.2 s to 12.0 s, 52.3 to 19.7 deterministic units),
`current_dac` on gf180mcuD from 632 to 0 (12.4 s to 5.6 s, 33.5 to 9.9 units),
and `mirror_bank` on gf180mcuD from 437 to 8 (3.5 s to 1.9 s, 10.6 to 5.5
units), with bit-for-bit identical layouts. A run of binary ties, as many as 24
in a row (cpsat.cc's `kTieRun`), is one solve, each weighted by twice the
weights of those after it: of two points of 0s and 1s, the one less at the run's
first column where they differ is less by these weights, so it gives what
solving each in turn gives. The current DAC's decide pass on gf180mcuD broke 250
binary ties, the vias' rooms', the pads' sides' and the orders', each a solve of
its own, 284 of its 291.5 units; in runs, it takes 44.2 units, and every golden
draws the same. An equality fixes only a variable whose coefficients in it don't
add up to 0: the wire length has a node between two collinear segments at 0, and
counting it there left the node where the solver's last point stood, the
solver's choice among optima (below). *Rejected:* name order (above); a stated
preference among the optima, such as an output's step nearest the axis, which
says what a designer wants but is a choice per feature, and may come later; the
solver's own choice among optima, which depends on its version and its
enumeration order; one lexicographic solve of the coordinates (weights that
order a thousand variables of the box's range would lose the integrality checks,
as binaries' runs of 24 don't, and HiGHS's lexicographic objectives solve each
in turn too, without settling what the rows fix or checking each point exactly),
or skipping a tie-break where the point merely seems least, either of which
could break a tie otherwise.

**A two-cut region and a matched terminal's window enclose the cuts after
snapping, before adding the pads' inset or the matched enclosure.** A region
about the origin (`placing::Region::about`) splits a span `w` at `-(w // 2)` and
`w - w // 2`, as `geometry::Rect::centered` does. Drawing the cuts
(`primitives::cuts`) then snaps their low edges down to the grid and keeps their
span. The two-cut region (`via_rows::two_cuts`) holds that snapped cut bound
plus the pad's inset each side; a matched terminal's window (`within_two`) holds
the same bound plus its required enclosure. For 3 nm cuts and space on a 3 nm
grid, two cuts along x have ideal bound [-4, 5], drawn as [-6, 3]; the window
must include that negative reach. A request's descriptor may give an odd cut
size or grid step. *Rejected:* growing only the ideal centred bound (it
under-encloses the snapped cuts); flooring the negated span at the low edge (an
odd dimension gains a nanometer but still need not hold a whole grid step's
displacement); requiring even descriptor lengths (an extra restriction on valid
requests).

**The lowering fills the gap between two shapes of one net that its proof takes
as one conductor, routed or drawn before the routing, where they face each other
nearer than their layer's space and the net's metal leaves the gap open, never
narrower across it than the layer's least width; the proof lacks such a gap that
no fill closes, and holds those of one net that it doesn't take as one the
layer's space apart, a routed cut each cut drawn before the routing; `finish`
names a gap that nothing fills.** The proof holds apart the shapes that it
doesn't take as one conductor, of one net as of two, a routed shape and one
drawn before the routing (a native row's metal, a placed child's, an earlier
lowering's) as two routed shapes, and takes as one those of one object, those
that meet at a point of the graph and, of one net, those that a native terminal
or a rail joins (`one_conductor`). Of the metal drawn before the routing it
reads one notion of the same conductor, a piece of merged metal: a terminal's
metal with what of its net on its layer touches it in turn
(`proofs::pin_pieces`). Two shapes on a layer that each meet a pin of a native
terminal on it, or a via at one, whose window holds each end within the
terminal's metal, are one conductor where the two pins are of one piece, as two
columns that stand on one cell's pin are, or on two pins that a bar of their net
joins; and an object of a net that keeps a space of its own is one conductor
with a route that joins a pin of the piece that a shape at its rectangle is of,
or an access's landing from one (`proofs::object_joints`), as a via that lands
on a cell's pin is with the pin's metal, and not with an object of its net on
another piece. *Rejected:* the terminal's source as the conductor of two columns
on its pin, beside the piece for an object (two notions of one conductor, which
disagreed where a bar joins two pins). A shape drawn before the routing meets
the graph at its joints (`native_joints`): the pins whose terminals, of its net
on its layer, lie on its native piece, the shapes drawn before of its net and
layer that touch it, joined in turn, as `finish`'s connectivity reads them; one
hop, the joints of each of the routing's own footprints on its layer that stands
at one of those pins, at it or at an access's landing from it; and the landing
of every access from a pin of its net on its layer. The first two are
connections that the graph states on the shape's layer; the last isn't: an
access's landing pad and escape are joined to every piece of their net on the
landing's layer, not only to the piece that holds the access's pin, so a fill
there may join on that layer pieces that the graph joins only through another
layer. It is one net, never a short, and it is what the fill between an access's
pad and other native metal of its net (`native_notches`) already joins. The hop
reads no fill: a fill joins what both its shapes join, so one beside the piece
would carry to it the joints of the shape that it stands beside, a second hop,
and the proof would take as one with the piece a shape at that shape's far end,
which the fills, reading the joints without it, leave unfilled beside the piece.
The rule reads no coordinate, so the lowering finds the joints once, before the
solve (`graph_footprints::assembled`), and the order completion's candidates
(`order_candidates`), the sides of a via's pads by its rooms (`near_sides`), the
fills and the proof all read them; the candidates and the sides relate a routed
shape and its net's metal that the proof doesn't take as one as they relate two
nets' shapes. A shape on a cut layer has no joints, as no pin is on one
(`native_joints` holds it so), and a routed cut keeps the cut layer's space from
every cut drawn before the routing, of its net too: two cuts nearer than the
space, or overlapping, break the PDK's rules whatever their nets, and the solve,
which no proof relates to the other's place, may stand it anywhere among them. A
MIM capacitor's bottom plate keeps its own space from other nets, and from its
own net's metal that the proof doesn't take as one with it where the decks
measure the plate as drawn, as sky130A's capm.2b_a does ("A row of a capacitor's
bound keeps other metal of its bottom plate's layer the plate's space, ...", "A
cell's shape keeps from the routing of its own net what the decks ask whatever
the nets, ...").

The proof proves nothing of the metal that two shapes of one conductor leave
between them, which a fill between two pads side by side on one run alone missed
on the folded cascode's `ibias`, two pads either side of the axis over a less
tall one between them (commit 2d555d169). So two such shapes on a conductor,
routed or one of them drawn before the routing, that face each other along x or
y across a gap under the space, or the wide metal's, get the gap filled within
their common extent across it (`joined_gaps`), the nearest pairs first, unless
the net's metal, routed or drawn before, covers it already, or that extent is
under the layer's least width, where a fill would trade the notch for a width
violation; the native fills (below, and "A native row's bound stands for the
row's own layers") take their own cases first, each held to the width alike, and
the matched vias' joins too ("A matched device's first vias, ..."). A fill's
edges are its two shapes', a shape drawn before the routing's where it stands,
it joins what they join, and the proof holds it apart from what it doesn't take
as one with it, so that the solve makes room for it: a lack of its proof names
the routing's objects whose shapes it joins (`Footprint.of`), as a native fill's
names its pad's. A fill isn't paired with other shapes in turn, so it may leave
a gap of its own, which the proof lacks (below). Two shapes that the proof
doesn't take as one aren't filled: it holds them the layer's space apart, so
they stand no nearer, and a fill would join on the layer what the routing joins
elsewhere, a connection that the construction doesn't state, as a fill beside an
access's landing alone may (above). Two via pads side by side on one straight
run are such shapes, as the lowering joins the pads at a run's points to the run
(graph_footprints.rs's `joins`): their gap is filled where the run's wire is
less tall than they are, and a wire as tall covers it. A fill, as every
realization after the solve, is a function of the solved geometry alone, never
of the order in which code makes shapes or of a name, so it takes no part in the
tie-break ("The lowering's objective is lexicographic: ..."): `joined_gaps`,
among pairs as near, and `native_ends`, of two nested candidates, each order
their candidates by the fill's own rectangle, its lowest x0, then y0, x1 and y1,
before they choose or leave out any, which is the same fill wherever it is the
same rectangle, as they once took the earlier in a list of footprints, the
owners' names, and the one taken first. The Python lowering's cache of the
footprints as drawn held each footprint that it kept: keyed by identity alone, a
fill or a cut made and dropped left its shape to the next made where it stood,
and a Miller OTA size variant drew otherwise as the lowering's code was split
into functions.

A gap that no fill closes, too narrow to fill or beside a fill, the proof lacks
(`proofs::unfilled`): of two shapes that it takes as one conductor on a
conductor, which face each other along x or y across a gap under the space, or
the wide metal's, a gap that the net's metal, the fills among it, doesn't cover
is a lack of the two, a fill's naming its objects, so that an order can part
them a space apart, and `Unproven` names it before `finish` could. It checks the
point that the solve chose, a filter of what is drawn rather than a proof over
every point ("The separation proof holds whatever the solve prefers, ..."): it
refuses what wouldn't finish wherever the solve stands, and the soundness test
finds a layout that then draws only by today's preferences. A gap beside a fill
faces it within the fill's gap, so where the least width is at least the space,
as on every metal of both PDKs but gf180mcuD's `m5`, it is too narrow to fill.
No layout that the blocks, their size variants or Ledare's fixtures draw had a
fill too narrow or such a gap, under the completion's rule or the soundness
test's perturbation (measured in commit 6a25e75a4); `native_access_cases`' strap
beside a landing is one. So does it lack where a net's merged metal on a
conductor, its routed shapes, the fills among them and its metal drawn before
the routing, meets itself corner to corner, at a corner of a routed shape,
nearer than the space outside it or the least width inside it: a corner gap, a
neck between two concave corners, or a corner that it touches at a point, which
both PDKs' decks find by a space and a width check with a euclidean metric on
the merged layer, on every routing conductor (`corner_check_test`, on
corner_cases.py's shapes). It reads them as the decks' engine finds them, which
a test holds it to (the crate `cornered`: layout_library.md, "Every shape has a
net, ..."), the edge pairs of KLayout's checks whose projections on each other
don't overlap, the facing ones being the gaps above; the lack names the two
shapes whose corners meet there, a fill's its objects. It judges the merged
metal, not two shapes: a third shape can move a concave corner of two without
widening their junction, which each pair's own geometry holds. No fill closes
such a meeting: it would stand beyond the shapes, where nothing of the solve's
keeps room. No layout of the blocks, their size variants or Ledare's fixtures
draws one (commit 6dd282493); the two pairs of one conductor corner to corner
that commit 6a25e75a4 found, the buck stage's on sky130A and the `widths wide`
fixture's on gf180mcuD, have the net's metal between their corners. What the
lowering doesn't see, native metal and direct drawing, `finish` names
(layout_library.md, "Every shape has a net, ...").

Holding a routed shape apart from its net's metal drawn before the routing only
where their nets differed let the solve reach a gap that `finish` refuses, a
corner nearer than the space and a routed cut beside a cut of its net ("The
separation proof holds whatever the solve prefers, ..."); and of the 4,975 pairs
of a routed shape and its net's metal drawn before nearer than the layer's space
in the 55 block layouts that lowered so, the rule takes every one as one but two
pairs of the Miller OTA's, its run and its via's pad on the driver's gate metal,
which the graph joins through `m2` and its completion now holds apart (its
README, "The pictures"), where the weaker rules below leave such pairs in more
of the 55. *Rejected:* every pair of pads on one run rather than neighbours only
(two shapes that face each other needn't be on one run); a fill of its own
between two pads side by side on one run, before `joined_gaps`, as the lowering
drew one first (it filled their gap where the wire covers it too, a shape more
of the same metal); filling shapes that the proof doesn't take as one (above); a
routed shape and its net's metal drawn before filled where they face and never
held apart, as before (the overlaps and corners nearer than the space stay,
which no fill closes, and a fill joins on the layer what the routing joins
elsewhere, a loop that the construction doesn't state); a choice of the solve's
for each such pair, touching or a space apart (a binary for each of thousands of
pairs, for joins that the IR doesn't state); a weaker rule of one conductor, on
the same pairs, which leaves near pairs not one, each a lack, in more of the 55
block layouts: the shapes that hold a pin's terminal alone, 43 of them; with an
access's landing as its pin, 27; the native piece in place of the shape, with
the continued rails and the pads that a rail holds, 17; and with any footprint
at an access's landing, 7, where one hop leaves 1, the Miller OTA's; an access's
landing joined to the piece that holds its pin alone, which no fill then joins
to another piece on the layer (on gf180mcuD the mirror bank stands 0.73 µm
taller and fails its picture's check of symmetric gaps, the folded cascode
stands 0.635 µm taller and its pictures relabelled or renamed no longer draw,
and the fill between an access's pad and other native metal of its net that
`native_access_cases` draw is `Unproven`); pieces joined across layers by the
cuts drawn before the routing (it takes as one what the graph joins on another
layer only: a via at a capacitor's terminal b, on the metal above the plate,
with the plate below it); raising where a fill would be too narrow, as a native
notch's did (a dry pass, whose geometry no layout stands at, may stand the two
so, and a raise there ends the lowering, where a lack ends only the pass that
draws); the check in the lowering in place of `finish`'s (native metal and
direct drawing, which it doesn't see, would escape it); leaving the notch to DRC
(its author learns of it a DRC run later, and a block states single cuts for it,
as the folded cascode did `f1`'s and `f2`'s); leaving a gap that no fill closes
to `finish`, as before (the solve reached it with the proof's consent, and
`finish` names the gap, not the objects that an order would part); holding two
shapes that the proof takes as one a space apart or across each other by the
least width at every point, a guarantee that reads no chosen point (the
constraints can't hold it of some pairs in layouts that draw and pass DRC, the
buck stage's and the low-offset OTA's on sky130A among them, measured in commit
6a25e75a4, so it would refuse them); a choice of the solve's between the two for
each such pair (a binary for each, as above); widening a fill too narrow where
it is clear (the widened part stands beyond both of its shapes, where nothing of
the solve's keeps room, so that a lack of its proof names objects that no order
between them may give it room); filling a fill's own gap in turn (where the
width is at least the space, such a fill is narrower than the width itself, and
only its union with the fills beside it is as wide, which the fills don't read);
a fill of a corner gap or a neck (it would stand beyond the shapes, as a widened
fill would); corner gaps and necks judged by pairs of shapes, each pair's
corners or its junction, with what stands at them (a third shape over a concave
corner of two left the merged metal's junction 80.6 nm wide on sky130A's `m1`,
which both decks refuse and no pair showed, and two corners touching at a point
were none: corner_cases' NECK_MOVED and CORNER_TOUCH); the merged metal's
boundary and edge pairs in Ledare's own geometry, not KLayout's checks copied
and held to its answers (the decks' engine decides where its edges face, at a
point and at an angle, which an implementation of its own would follow only as
far as its cases did).

**The lowering fills the notch between a pad and the native metal that its run
leaves.** A run that leaves a native pin and lifts just past the end of the
metal that holds the pin, such as the double tail's M1 extension from a narrow
rail to its vdd landing, leaves a slot between the via's pad and that metal on
the pin's net, which the separation proof doesn't cover: it proves different
pieces apart, not one net's polygon free of notches. Where the gap along the run
is under the layer's spacing, the lowering fills it within the two's common
transverse extent, unless a same-net shape covers it already, as it fills an
access's pad against its native bar and two shapes that the proof takes as one
("The lowering fills the gap between two shapes of one net ..."). The fill joins
the pad and the pins that the native metal holds, which it touches, so the proof
doesn't check it against the straps that land on those pins: it isn't proven
apart from the rail's other straps, where `finish`'s check of one net's gaps and
DRC are the backstop (draw/lowering_cases' segments_tests.rs's
`the_fill_joins_the_straps_on_its_native_metal` pins the join). The proof checks
it against everything else. Graph-order ties put that landing 85 nm past the
rail on two GF180MCU size variants (`latch_p fingers*2`, `tail2 fingers*2`), two
M1.2a violations each; the fill adds two shapes to each and changes no box, and
`//framework_tests/private:double_tail_procedural_variants_check_test_gf180mcuD`
runs DRC on both. *Rejected:* an order keeping the landing beyond the rail, in
the block: an order against a placed object keeps the graph's largest space
(m3's), which widened two SKY130 variants by 0.26 µm, and every block would have
to state it; joining nothing but the pad (the fill then lacks a proof against
the rail's other straps of its net, which the rail joins); filling gaps of other
nets (never: a fill joins one net's metal only).

**A run meets its minimum area with the pads at its ends.** The lowering kept a
straight run's ends far enough apart for its wire alone to meet its layer's
minimum area, though the vias' pads at its ends are one conductor with the wire:
a column's via beside the access that it lands on (a picture's `•━•`) stood 0.24
µm off the contact on gf180mcuD where 0.14 µm meets the area
(proposals/done/routing_pictures.md, gap 9). The ends are now at least as far
apart as the union of the wire and the pads at its ends needs, found on the grid
and checked at every length up to the wire's own, at which the wire alone
suffices; the pads of vias between the ends, and wires that leave them, are left
out, which errs only long. Pads that stop within a spacing of each other are
filled between where the wire leaves their gap open ("The lowering fills the gap
between two shapes of one net ..."). *Rejected:* one pad over both vias, sized
to the area and centred between them, as the rows engine drew, or the run's
metal extended past its ends where it is short (their edges would follow the
run's length, which the solve chooses, and need orders of their own against what
faces the pads); pads sized to the area at every run's ends (larger wherever the
run is long).

**A joint of two rows' joins on one via is drawn as one region, which its turn
owns, and the proof takes its members as one conductor by the graph's mark
alone.** A joint is one row's join reaching another row's via along the track on
the escapes' metal, where the two stand too far apart across for one via over
both and too near for a via each (proposals/shared_via_any_offset.md, step 2).
Its turn is a junction marked `joint` (graph.proto's `Junction.joint`), and the
reading (proofs.rs, `joints_checked`) refuses a mark of any other pattern, in
its words: the turn ends two segments of its layer, at which no via stands, a
vertical escape from a native pin, a row's contact or gate strap, the way that
its native escape leaves it (`Contact.up`), and a horizontal piece to a via from
that layer, which stands at no node and on no track and ends one other segment
of that layer, an escape from another native pin the other way. The lowering
adds one footprint, the region, owned by the turn (graph_footprints.rs,
`joint_regions`): along the track from the reaching escape's outer edge to the
far edge of the via's pad on that layer, and across it from the pad's edge on
the reaching escape's side to the escape's end; its edges are the escape's and
the pad's own expressions, which follow the solve. The two escapes' runs, the
piece's run, the via's pads on that layer and the region share one name among
their joins (`Joint::token`), so the separation proof takes them as one
conductor (`one_conductor`), and nothing else is joined by it. Taken as one,
they are read as any one conductor's shapes are: the fills close a gap between
two of them narrower than the layer's space that the net's metal leaves open,
the proof lacks one that no fill closes, and `finish` names one that nothing
fills ("The lowering fills the gap between two shapes of one net that its proof
takes as one conductor, ..."). The region spans what lies between the reaching
escape, the piece and the pad on the escape's side of the pad, where a notch of
the escape and the pad opens without it, narrower than a fill: 5 by 255 nm on
gf180mcuD and 50 by 150 nm on sky130A with the via's two cuts one above the
other, as review found by drawing a case without it. A piece wider than the
escape stands past it across the track, as its edges there are the pad's and the
escape's. The piece's run takes no least length for its layer's area
(`run_footprints`): the joint's metal holds the other escape's run, sized for
the area by its own pads, or native metal that meets it, and only grows with the
piece. An unmarked turn keeps its drawing, as every new rule reads the mark.

The construction was chosen by prototypes of the three that the proposal named,
on gates_offset.stk with a column beside both joins, 60 placements each:
gf180mcuD at 90, 250 and 490 nm unmarked, 490 and 720 nm both marked, and 490
and 600 nm with either strap alone marked; sky130A at 90, 250 and 390 nm,
unmarked and both marked; each with the via kept over the upper join and the
lower, the reaching strap on either side. The turn's graph on the lowering
before joints drew 15. The region drew all 60, each with one via node of two
cuts over the keeping join, metal 1 from it to both straps, and on gf180mcuD
where either strap was marked the matched enclosure of 120 nm on m1 and m2 (the
kept via is the marked device's first via through the joint); DRC was clean on
the six that it checked. Built, it drew all 4,440 placements of a sweep of every
5 nm grid point on both PDKs, from 5 nm to a space past what two vias need (to
960 nm with both straps marked on gf180mcuD, 540 nm on sky130A), every marking
and every placement of the four, the column beside both joins, each so, its
region the rectangle that the drawn escape's and pad's edges give, its metal 1
with no gap or notch under the layer's space among the joint's members and its
metal 2 unbroken from the kept via to the column (2026-12-06, the ignored
`sweep` of draw/lowering_cases' joints_tests.rs, which fails on any case that
fails). The tests hold it on sampled placements of every marking, from 5 nm to a
grid point past what two vias need, and on stated cuts, a crossing escape, a
widened via beside a neighbouring wire and a reflected fixture
(joints_tests.rs), the wire's column held beside both joins: each drawn case's
region is the rectangle that the drawn escape's and pad's edges give, its net's
metal 1 leaves no gap or notch under the layer's space among the joint's
members, which a case drawn without its region fails and DRC holds of a sample,
as it fails one without its region, and its metal 2 runs unbroken from the kept
via to the column, which a case drawn without its run fails where the two vias'
pads stand apart; and a fixture block signs it off (framework_tests/private,
`gates_reached`). The user decided on 2026-12-06 for this construction, and for
the region as prototyped: sized as above, and owned by the turn, so that the
orders and their completion read it. Owned by the piece, a segment, 8 of 60 were
refused at G13's relaxed space against the other row's vss or bias metal, as the
extents that the completion reads leave out footprints owned by a segment; a
region as tall as the whole pad drew too, but pushed the track off the other
row's metal.

The mark is a field of the junction, as the turn owns the region and names it in
failures, the reading finds the whole pattern from it, a correspondence's image
of a marked junction is a marked junction, and it adds no record or name to the
graph. A script writes a joint with `reach` ("A script writes a joint with one
word, `reach`, ..."). *Rejected:* the turn's members taken as one conductor with
no region, the fills left to close the notches: it drew 49 of 60, and the eleven
that it refused, all on gf180mcuD, were notches between the kept via's m1 pad
and the reaching row's own strap metal of 120 to 210 nm common extent, under
m1's least width of 230 nm, corners 192 nm apart, and notches against a fill,
which only the fills closing the joint's polygon would draw, a change to the
fill pass and its proof for every net that, bounded to the joint, is the region;
and without the region the rule takes real notches as joined. The via's pad
drawn out along the track to the reaching escape, which lands as an access on
the via: it drew 60 of 60 only after four changes, two of them around how a
via's pads are modelled (straight runs chained the two escapes through the via;
a via's footprints are replaced by its chosen option's pads after the cut
choice, so a drawn-out pad of the via's isn't drawn; owned by the escape or by
the via, the order completion didn't keep it G13's relaxed space from the other
row's metal), and its access is mis-proved rather than refused: the lane's proof
(`access_lane`, `lane_metal`, `lane_bounds`) takes the landing's pads where the
via stands, not the drawn-out part in the reaching pin's lane. It would change
what an access is in the graph, the lowering and scripts, for one gain, no new
node for the symmetry pass. A mark by a segment's name, as the prototype found
its joints (`.jog`): a name is no part of the graph's meaning. The mark on the
piece (`Segment.joint`): the region is the turn's. A record
`Reach { turn, via }`: it names the via that the piece's end gives, and adds a
kind of record, its names and its checks to the graph. Every two shapes of one
net that the graph joins through others taken as one conductor: it would let
real notches through. The region trimmed to the notch alone, a second shape
where a notch would form, for less metal across the track: another net's escape
between the two joins meets the piece whatever the region, and the user chose
the region as prototyped.

**An infeasible lowering reports a conflict: constraints that can't all hold,
each of them needed.** Listing every row of the solve, as it did, is useless for
diagnosis. Each constraint carries its reason and the names of the routing
objects that the reason names, so that `draw` can say where a diagram draws each
(`via.N.high (L10C47)`), and the report gives what each states in um and the sum
that shows the contradiction. A constraint that lowering adds needs both, as a
report would otherwise name it without saying where to look. The difference
solve's conflict is the cycle that Bellman-Ford's predecessors lead to, which a
simple positive cycle makes irreducible at no cost. The predecessors are those
that all its passes, one per variable, would leave, as `draw` turns the orders
that a conflict names and another cycle could draw another layout: the check
stops once its passes repeat, with a period of up to 32 passes, where the rest
would change no predecessor (`differences::positive_cycle`). A period whose
passes repeat but some margin of which changes its sign by the last pass is
taken only once none does, and isn't tried again, nor its multiples, before the
pass at which the first does, which the margins' growth gives: a fault in that
pass could only mistime the trying. With periods of up to 4, the check ran every
pass of the folded cascode's contradictions whose period is longer, over a third
of its draw (commit 2227d3f1e). A difference added to differences already
checked, as the completion states its orders one at a time, is checked by the
longest path back across it, which the paths kept between the tied classes give,
or a search of them that keeps nothing, and the kept paths then grow by it
(`Constraints::still_checked`, `Tied::grow`). One that could close such a cycle,
or that makes a tie, an edge back by as much as one held, drops the check and
the classes, which are found again, on all of the differences, where next asked,
so that the conflict is the cycle that the whole check finds. The searches back,
the paths' growth and each path kept looked at for each edge added take, between
two buildings of the classes, at most a bound of the classes' count of
relaxations, past which the check and the classes are found again where next
asked, as after every difference before, so that no run of additions costs much
more than finding them again does; and where the paths kept hold more entries
than that bound, an edge added drops them, found again as asked, rather than
growing them all. Queries that add no edge, as the sides' after the solve, keep
every path that they ask. *Rejected:* the check and the classes' paths found
again after every difference added (on the 8-bit `blocks/cdac`, the decide
pass's completion took 25 to 37 s so, as the machine's load varied, and takes 3
to 7 s with the paths kept; its peak memory is 1.22 GB either way, commit
6064cf04d). The metric solve's comes from a deletion filter (drop rows, a chunk
at a time, keeping each drop where the rest still can't hold), from the smallest
group of rows sharing variables that can't hold, then the rows that CP-SAT's
assumptions single out of it (a core: each row enforced by a literal that the
solve assumes), all in one call of the native solver ("The metric solve runs
CP-SAT, ..."), its solves in integers, which also catch a contradiction on the
grid alone (a free centre between two points an odd number of grid steps apart).
Every solve of the narrowing is so guarded, its own form, in which its first
solve finds the core, so that each of its solves takes the same path. Only the
first solve's rows can be in a conflict: the fixed rows of the solves after it
(the wire length, the extent, the tie-breaks) are the solver's own, and an
infeasible verdict there stays its fault. The origin is left out at 0, and an
equality's two differences of one reason are one unit, kept or dropped together:
a half kept alone and shown as the equality would state more than the conflict
needs, and could make another row unneeded. The search shares the solve's budget
and reports the rows narrowed so far where it runs out, and a conflict's sum is
found and checked in exact integers, so that the report doesn't rest on the
solver. Without binaries and without a sum, the rows hold over the rationals, as
rows that can't hold in integers, each of them needed, and can't in rationals
either, are an irreducible set of a linear system, whose rows add up to nothing
in one way only, but for its scale, which `certificates::certificate` finds; but
they may hold only beyond the box that every coordinate stands in, as x >= 2^31
\+ 1 grid units does. So an exact elimination of their variables one at a time,
with the box's bounds (`certificates::in_the_box`, Fourier-Motzkin, each
inequality counting the rows that it adds up), tells whether they could hold off
the grid within the box, which the report then says, or adds the box's bounds
that their sum needs to them, which the report lists as rows. Where eliminating
a variable would build more than 4,096 inequalities, which it counts before it
builds them, it gives up, and the report claims neither: five equalities near
the box's top, which could hold off the grid within it, took half a minute and
hundreds of MiB to tell so, outside the solve's budget. *Rejected:* taking a
conflict without a sum for the grid's, as before (x >= 2^31 + 1 has none, and
can't hold off the grid in the box either); an exact simplex (more code, for
conflicts of a few rows); a linear program's IIS, the relaxation's (a grid
contradiction has none, and it needn't be irreducible in integers), from HiGHS,
or from the duals of an elastic relaxation, as before (each a linear solver
beside CP-SAT, which has no duals); a deletion filter one row at a time over the
whole solve (a solve per row, of thousands); the duals' floating multipliers as
the sum (rounding could print a sum that doesn't hold); one line per order list
(`crossing_tracks bottom_to_top([...])`) rather than per adjacent pair (which
pair contradicts is the point); a period of up to 4 (above); up to 32, each
tried in every pass (on the mirror bank, whose slow cycle a fast one overtakes
late, its checks took eleven times as long, nearly a third of its draw); each
pass only over the edges whose start moved since they were last relaxed (the
passes stay as many, and in most of the checks that ran all of them on the
folded cascode's draw, 79 % of the variables or more moved in every pass).

**A conflict's narrowing drops a drawing's frames, then its items, whole, where
the rest still can't hold, before it drops rows; and a narrowing that stops says
its rows by them, the frames and the items that it kept, each needed where its
level ended, else those that most of its rows are of, in place of its first
rows.** `fd_ota`'s left-to-right draft (proposals/frame_fill.md, step 5) failed
with three of its frames as "these 199510 of its 203830 can't all hold, but not
all of them may be needed", then the first 30 rows in their order, all of the
first frame's first column's via pads, which bore on nothing, and 5,250 lines of
places; at `stick_pin`'s raised limits it said the same, as the narrowing's
solves kept 10 units. A bisection by hand found the two frames whose rows can't
hold together, and the expansion's words then said why. So the drawing program
gives each first request its drawing's parts (lowering.proto's `Parts`,
draw/drawing_parts.rs): a diagram's frames where it has several, and its items,
the track or the column that holds a node, as a work limit's open pairs are
grouped, and a segment that one of them holds at both ends, a placed row's
object's band (`Origin.row`), with its offset `$row.<band>`, or the entry that
makes a name, by its text range, a segment whose ends no one holder holds among
them, so that a strap's piece to a column of a frame is the strap's, of no
frame, not that column's (Sol's review of #301, where rows of a strap between
frames were counted in the right frame's column, and a trial of that frame
dropped them); a frame's members are its items' and its offset `$frame.<name>`.
A script has items alone, as its words' calls stand anywhere in its text and its
frames' index holds no tracks or columns. A row of the solve is of each part
that lists a routing object that it names or the point of one of its variables
(`conflicts::Members::of_row`); one of no part of a level is never dropped at
that level. The native narrowing (cpsat.h's `Narrow`, one call, "The metric
solve runs CP-SAT, ...") runs a deletion filter over each level's parts in turn,
as over rows, dropping a part's rows where the rest still can't hold; a solve
that its limits stop counts as holding, the part kept, and the filter goes on,
as a trial of a part's rows whole is a solve of much of the model whose next may
end; within 32 trials a level, each a candidate set of parts counted before its
rows are found, one of no rows too, as each scans every row kept and builds a
model of the rows where they are any, work that CP-SAT's deterministic time
doesn't count (Sol's re-review of #301: counted only where they held rows,
candidates of no rows went unbounded), and within half of the budget that it
starts with, for every level together, past either of which a level keeps the
parts not yet dropped, and past the half every level after it too, so that the
other half is left for the rows' narrowing, however many trials stop (Sol's
review of #301: a filter that went on past every stopped trial could reach the
budget with every frame kept and nothing left for the rows). Its trials solve
the rows plainly, as they ask for no core: each row enforced by a literal that
the solve assumes, as the rows' trials are, keeps presolve from reducing the
model, and on `fd_ota`'s three frames every such trial stopped at its 10 units,
until the budget ran out after 9 minutes with the three frames kept, where plain
trials narrowed it to 8 rows, `vss_ir`'s landing on `ground_i` and `ground_o`
taken on to `vss_or`, in 7 minutes 53 seconds, and, with the trials bounded as
above, to 8 rows between the same two frames' rails in 5 minutes 31 seconds at a
load near 12, against 2 minutes 34 at a load near 1 for the narrowing that
stopped at its first solve. Then the rows' narrowing runs as before on the rows
that the parts kept. It records whether each level's solves all ended, and so
whether each kept part is needed with the others, and the conflict names the
kept parts (`Conflict.parts`). With no parts the narrowing is as it was, which
metric_corpus.binpb's conflicts hold; the parts are the request's, which no
result holds, and no lowering that draws narrows a conflict, so only a
conflict's words and records change. A stopped conflict with more rows than its
words show (30) says, after its head, the frames that its rows are of, with how
many each holds, each needed with the others where the frames' level ended; the
items that the narrowing found, each needed with the others, where the items'
level ended, else the 12 that most of its rows are of and how many more; the
rows of no item; and the places of the items that it names alone, or, where none
has a place, as the rows of frames' offsets and pads alone, the same without
them. Where no trial ran, as where the metric's budget ran out before the
narrowing began, which then keeps no level, or a request gave no parts, it says
them by the drawing's parts all the same, claiming none needed (Sol's review of
#301, where both fell back to the first 30 rows). *Rejected:* the first rows in
their order, as before (their order is the solve's, and says nothing of the
contradiction); the lowering's own names as the parts, as the graph's objects (a
frame and a diagram's track or column are the drawing's, which the lowering's
request doesn't hold, and thousands of objects narrow little better than rows);
a narrowing by parts in Rust over calls of their own (a narrowing is one call of
the native solver, whose work and trace are one); a stopped trial of parts
ending the narrowing, as a stopped trial of rows does (it would end at the first
hard trial, which a filter over a few frames meets at once); pairs of frames as
the parts (the deletion filter over the frames keeps the pair that can't hold,
in a few solves); frames for a script (above); the parts' trials guarded as the
rows' are (above); a filter of parts with no bounds of its own but the budget
(above); a failing build as quick to fail as before, the narrowing stopped at
its first solve that stops (it said nothing that bore on the contradiction, and
the budget bounds the time either way).

**A lowering that can't hold on native rows says what room between them it
needs.** Where its conflict relates coordinates across the rows, the error ends
with the least gaps at which the constraints hold, each row's order and x kept
(`ConstraintError.room`), as `place_rows` takes them, so that stating them
places the rows there: what the author tried by hand (proposals/
routing_pictures.md, gap 19). The lowering states what moves with a row from the
row's offset, `$row.<name>`, which the solve pins where the row is placed, so
that it solves what it did; the room is the same relations with the offsets
free, the bottom row's kept. One solve finds every room (least_gaps.rs's
`lowest_room`): rows where no frames stand are one frame of no name, aligned at
its bottom row, its span its top row's offset, as the solve takes it
(`row_places::rows_in_solve`). Where frames of rows stand side by side, what
moves with a row moves across with its frame, from the frame's offset,
`$frame.<name>`, pinned alike; the room frees each frame's rows but its aligned
row (`NativeRows.aligned`: its top or bottom row, or the row that `align`
names), which stays where it is, so that the alignment holds, and each frame but
the first across, each gap between frames at least as placed, as placement made
it the least that the rules allow, or that the layout stated; a conflict across
x then gives a room too. Where the layout lets some gaps widen, the room holds
those that it pins, between frames as between rows. Its least gaps are the
frames' span the least, then their width, then each row as near its aligned row
as it can be, then each frame as far left; it reports the gaps between frames
beside each frame's rows', as `place_frames` and the frames take them, saying of
each pinned one that needs room that it is pinned. The one solve ties the
aligned rows to the first frame's bottom row, as placing the frames again does
("Frames side by side are placed in the one solve, ..."); the room, a
diagnostic, keeps them where they stand, the choice of
proposals/done/composition.md's steps 5 and 6: the gaps are the same wherever
the rows stand across them, and across x the room and placement both keep the
first frame at x = 0, so the room differs only where something stands fixed at y
= 0, such as a side edge's stated pin, where it can give a room that misleads,
never other geometry, as the solve, not the room, places the frames. No layout
of frames states such a pin (the Miller OTA's states none). The rules between
rows enter as the gaps as placed, at least, as native placement made them the
least that the rules allow and wider keeps every rule that keeps rows apart; and
as the latch-up distance of each transistor row from the tap rows that hold it,
as every step of its limit holds it, measured at the rows placed with every gap
at its least (decisions/rows.md, "As a lowering spreads the rows, ..."): the one
that holds it alone, or the two either side together, the one rule that keeps
rows together; a step that the space to an n-well raises the limit to is the
solve's choice, not the room's, so the layout may need more. Of the gaps that
hold, the rows' span is the least, then each row from the bottom up. An access's
bound by native metal in its lane holds unless the relations prove the landing
clear with the rows free, as a proof that holds where the rows are placed may
not hold further apart. The room is the least for the relations that this
lowering states before its choices, with every via at one cut's room, as the
single-cut pass states them; where frames stand side by side, with the orders
that the failed lowering stated, those that the client leaves one relation,
which the discovery problem finds whatever the gaps and whatever their
statements, so that wider rows need them as much. It holds none of the solve's
choices, a via's second cut, an order's side or a pad's: the layout may need
more than the room, and its error drawn there then says what more. The room is a
request of its own, the failed one with the orders that it stated and the
crossings that its discovery found, run only when the error's message or room is
asked for: it builds those relations again without a solve, as the single-cut
pass makes them before its solve, on frames side by side with those orders on
the rows as placed, and solves them; a failure in finding it, a fault or a
refusal of the request, is said after the conflict, which it doesn't hide ("A
room's search and its builds go on only past a conflict of the constraints,
..."), and a work limit met finding it takes the conflict's place, the message's
words the limit's, located as the same limit raised where the room is found at
once is. Where no gaps would do, the error gives some of the constraints that
can't hold whatever the gaps, the same freed; on rows whose gaps may widen, it
leads with those, as the conflict where the rows stand, at the rules' least, is
moot. The gaps that the layout lets widen, between native rows, between frames
and between a frame's rows, are variables of the one solve ("A gap between
native rows is pinned, ...", "Frames side by side are placed in the one solve,
..."), so on frames, as on rows, the room says what pinned gaps need room.
*Rejected:* the conflict's own sum (other constraints may need more: the
preamplifier's quad, 0.055 um short by its conflict, needed 0.105 um); the first
turned orders' room by line (it counts orders that a later pass turned, which
hold so: 100 to 370 nm too much on the StrongARM); trying gaps by trial (a
lowering a try, and no least); variables for the offsets of rows whose gaps are
pinned (they would add variables and change no layout); room for a lacking proof
(an order comes first, and its conflict then says the room); the failed
lowering's constraints on its error, as before (`made`: a mutable object, of a
pass that went on to solve them, where its build stopped before the solve makes
the same, as a comparison over the tests that raise the error showed); a solve
of its own for rows where no frames stand, kept beside the frames' so that one
frame's rooms stayed as they were (a fix in one missed the other; as one frame,
aligned at its bottom row, they take the same least gaps).

The room holds the orders that the layout states (`order`) as the passes hold
them: out of its discovery, as the single-cut pass holds them, which reads none
of them, and after it each as the draw pass holds it after the completion
(`held_as_drawn`): by the completion's relation of its pair where that relation
is the same order, its pair, side and layers alike, as `held_orders` finds it,
which keeps a wire's own shapes apart and not its ends' pads; else the stated
order on its own. The room finds the completion's relations by building the
single-cut pass's constraints on through its completion (`Opened.held`), and
builds them again, stopped before the completion, with those orders, so that it
holds none of the completion's choices. The constraints that the room of frames
side by side builds again on the rows as placed, and a failed lowering's room's
(`passes::room_of`), state them among the graph's orders, as the draw pass does
(`built`). A stated order that holds the routing between two rows is as much the
room's as the graph's own order there, and the draw pass's proof is the one that
counts. *Rejected:* a room without them, as every room's single-cut pass built
it once every lowering completed, raising `Built` before the completion that
would state them (where the graph's order gave the least gaps, the same order
stated said that no gaps would do: draw/lowering_cases' room_of_tests.rs's
`the_room_holds_the_orders_that_the_layout_states`); each stated order on its
own (one that the completion holds by its own relation would keep a wire's ends'
pads apart too, which the drawing doesn't: the room said that no gaps would do
where gaps that draw exist, room_of_tests.rs's
`the_room_holds_a_stated_order_as_the_draw_pass_holds_it`); none for an order
that the completion holds by nothing, as the single-cut pass holds by nothing
every one whose pair it leaves open, of several relations or of none that its
differences leave, which the draw pass holds all the same (on sky130A,
room_test.py's two tap rows' room then offered gaps at which the lowering failed
on such an order, and that lowering's room could name no constraint); the room's
single-cut pass not completing, which states them before its discovery (the
discovery reads the differences, the footprints that they hold across a band and
the options that they rule out, `kept_off`, so the room's could differ from the
failed pass's, which holds out the orders that statements give, "The lowering's
input, the IR and the statements, ...").

A room's solve breaks the ties of the rows' offsets alone, leaving the other
variables anywhere in the box that the solver's coordinates stand in ("The
metric solve runs CP-SAT, ..."), so its least gaps can be the box's: with a
row's offset less t at 50,000 grid units and y = 75000 t, the least offset is
where y reaches the box's edge, 21,367, and a drawing at those gaps finds y
`Unanchored`. So a room counts only where a point with every variable within
half the box holds its values, the offsets and what its objectives sum
(`IntegerMetric::anchored`, one feasibility solve a room). A room of differences
alone needs one too, as a variable that its gaps don't move can stand beyond
half the box all the same: their least values, all at once, are the witness
where every variable stands within it, and the metric is asked only otherwise.
The witness is an existence test: it shows that some point within half the box
holds the room's values, not that a drawing at those gaps, whose objectives and
tie-breaks choose its point, chooses one. With y = 75000 t apart from the rows,
t at 0 is a witness, while a drawing's tie-breaks take y as low as it goes, to
the box's edge, and it is `Unanchored` at any gaps. Where no point is a witness,
or the room's own solve is unanchored, the room can't be determined: the error
says why and gives no gaps (`Room.undetermined`), saying neither that some gaps
would do nor that none would, as no widening would be sound. *Rejected:* solving
the room again within half the box (half the box is a diagnostic's bound, not
the model's, and its least would rest on that bound as the first rested on the
box); an unanchored room's solve said as "wouldn't let them all hold", as before
(it says nothing of whether some gaps would).

**A room's search and its builds go on only past a conflict of the constraints,
the one failure that more room could cure, and past what the room's own solve
answers, gaps that it can't determine and an access's lane that native metal
blocks with the rows free; any other failure ends the room's request with it, in
its words and at its kind, a refusal of the request among them.** A build of the
room's constraints that meets a conflict (`passes::room_failed`,
`crossings_failed`) goes on: the single-cut pass's first build, through its
completion, to the stated orders each on its own (`held_orders`); the build with
the failed lowering's orders on frames side by side, to the single-cut pass's
constraints; the crossings' discovery, to the crossings found before the
conflict; any other build, to no room. The crossings' discovery of the room that
a request needs (`needed_room`) completes the graph's open orders in its
single-cut pass, as the first request's does: the pass solves and realizes its
points, and uncompleted it stands them where no lowering of the request draws,
where its realization could meet a failure that the first request never meets, a
shape past 64 bits, or its solve a work limit (passes_tests'
`the_room_that_a_request_needs_completes_its_orders_as_the_first_request_does`:
the pass's `discovered` event is the first request's, its candidates holding the
pair of a via and an obstacle that, unordered, it would stand the via's pad
under). Neither its single-cut pass nor its builds prove anything ("A clearance
proof is sought only where ..."), so no check of a drawing ends it. The room's
solve (the crate `least_gaps`) answers a conflict with a room of none that says
what can't hold whatever the gaps, gaps that the box decides or nothing anchors
with a room that says it can't determine them, native metal that obstructs an
access's lane with the rows free with a room of none, as no gaps prove the lane
clear, and relations that contradict each other freed, as they didn't pinned,
with no room. Every other failure is the room's request's result: a refusal of
the request (a value past 64 bits as the room frees or solves the relations, an
access's bound that can't be made, a statement or a graph that a build refuses,
a conflict whose text can't be written), a fault of the solver's or of the
lowering's own, geometry that a build leaves undetermined or unanchored, a work
limit, the rules' failure or a cell's. More room cures none of them, and a room
found past one, or none, says nothing of it: a room that a build's fallback
found, or no room where the room's solve met a value that it couldn't hold,
would leave the caller saying the conflict alone. The caller says the room's
failure after the conflict, as it says any but a work limit, which it raises
(`ConstraintError.room`): the conflict is the failed request's answer, which no
failure of the room's request changes. So a refusal is one class in each crate,
the request's (`metric::Error::Refused`, the crates' `Layout`), whatever value
it refuses, and a handler names what it goes on past, never what it raises.
*Rejected:* each handler raising again one more class beside the work limit for
each refusal that it mustn't go on past (`Unwritable`, which a conflict whose
text can't be written, a width that names a layer on a descriptor with no metals
and a row's summed coefficient past 64 bits each had to join, while every other
refusal gave no room: a new refusal would go on unless its author remembered the
class); the room's refusal raised out of the caller's error in place of its
conflict (it would hide the failed request's own answer, and raise from its
text); the crossings' discovery uncompleted, going on past what only it meets
(no failure says whether the first request meets it too, and the pass solved at
points that no lowering of the request draws).

**A clearance proof is sought only where a pass draws and its chosen coordinates
keep the shapes apart, and holds by the differences' longest path, else by the
exact minimum of the last solve's metric, which a point that an earlier minimum
of that metric stood at refutes without a solve.** The pass that draws proves
what it draws: the draw pass, and the decide pass where it draws, nothing being
open. The draw pass calls the solver for its proof alone: it draws the decide
pass's point, which it checks against its rows in exact integers, and builds the
metric of its relations, unsolved, as a solve would leave it, for the proof's
minima ("The lowering is a pure function from data to data, ..."). The
single-cut pass draws nothing and proves nothing
(`assembly::filled_and_proven`): it finds the vias whose connections may be by
one cut from the cuts of its rooms as it would draw them, and reads no verdict
of a proof, as the pass that draws proves its own drawing: a proof there would
decide nothing, and only its failures would reach a result, of geometry that no
request draws. It keeps its fills, and holds each shape that it gives to the 64
bits of a shape's rectangle (`first_pass`), refused at the first that passes
them. So only the pass that draws meets a failure of a drawing. One that the
request's own values make, a layer's least width or space past the decks' 32
bits, a shape drawn before the routing past them, or one too wide for the rules'
64 bits of a net that has no routing on its layer, it meets on its own drawing,
after the single-cut pass and the decide pass, or in the drawing request where
the decide pass moves the rows, unless the decide pass fails first. One that
only the single-cut pass's own points and work would make, a work limit or the
budget run out in a minimum, a fault of the solver's, the decks' 32 bits at a
routed shape where that pass would stand it, no lowering meets, and the request
gives what its later passes give. The room that a request needs (`needed_room`)
proves nothing: its builds draw nothing, and nor does the single-cut pass that
it solves for the crossings. A proof through the metric solver rests on its
optimum, and only the solver's point is checked exactly, which bounds the true
minimum from above, not below: a wrong optimum would claim clearance that the
drawn shapes lack, and only DRC would catch it. A sound proof holds at every
feasible point, the chosen one among them, so `check_separation` asks for one
only on the sides of the other shape on which a shape stands the space apart at
the chosen coordinates (`separated`): no proof can claim a clearance that the
drawn shapes lack, and a large layout's lowering asks far fewer, most pairs
being apart on one side alone. The proofs that decide an access lane's envelope
come before the solve, from exact difference paths, and don't rest on the
solver. A side is proven first by the longest path of the differences, which
asks no solver; where that falls short, by the least that the solve's metric,
its choices settled into differences, gives the side's difference over the box
(`Constraints::bound`, `proofs::proven`). The metric keeps the point of each
minimum that it solves, which meets every row and lies in the box
(`IntegerMetric::least_found`), so that point bounds every later minimum from
above, and a side whose need a kept point falls short of is refuted without a
solve (`Constraints::proves`): the solver is asked only where no kept point
refutes. Every verdict is the exact minimum's, so the proof proves the same
pairs, and only its work changes, which spends the pass's budget ("Budget the
metric solve's work in CP-SAT's deterministic time and its conflicts, ..."): on
the folded cascode's stick diagram drawn with its tracks freed, on gf180mcuD,
the single-cut pass's proof made 517 minimizations in 107.0 units, the last
stopped by the budget, and with the kept points 31, in 6.2 of the pass's 11.3
units, 982 sides refuted by a point, the proof 8.5 of the pass's 26.2 s elapsed;
on the 59 block layouts, every minimization that a proof made was the single-cut
pass's, 144 in 0.86 units, and with the kept points 55, in 0.28 of the passes'
7.27 units over their 51 first requests, the proofs about 10 of the passes' 31 s
elapsed, most of it outside the solver, in the pairs' checks. Proving nothing,
the single-cut pass takes 5.1 units and 18.1 s elapsed there, and 7.0 units and
21 s on the layouts; no proof of the 59 layouts' asks the metric, the passes
that draw proving every side by the differences. *Rejected:* the single-cut
pass's proof kept for its failures (they are of a drawing that no request draws:
the pass that draws meets those that the request's values make, and the rest
would end requests whose drawings may hold, at 6.2 of the pass's 11.3 units, and
a third of its elapsed time, on the freed folded cascode); its refusals kept
without its separations, the decks' 32 bits and the rules' 64-bit width (the
same refusal a pass sooner where the request's values make it, but at a routed
shape a refusal of where the single-cut pass would stand it, which no drawing
holds); asking every side, and raising a `LayoutError` where one was proven but
the chosen coordinates kept the shapes the space apart on none, as it did (as
safe, at the cost of proofs sought on sides that can't hold); solving every
proof again without presolve (a second solve for each of them); trusting the
solver; a lower bound before the minimum, from a relaxation whose dual
certificate is checked in integers (it needs a solver of linear programs, a
second set of faults: "The metric solve runs CP-SAT, ..."), or from the longest
paths through the differences and the two-variable rows, a mirror image's (it
saves only the minima that prove a side, 31 of the layouts' 144 and 6 of the
folded cascode's 517, where the points refute most of the rest); the minima kept
across a settle (its rows differ, so a point of the metric before may break a
settled option).

**Every layout completes its orders in the lowering's solve, by the IR's rule,
of which no client states anything: every relation that keeps two objects apart,
none preferred.** A layout's drawing lowers its graph once, a diagram's drawing
step and a script's alike, and each completes alike, no client giving a rule or
saying whether to complete: the lowering completes in the passes that decide,
the first request's single-cut and decide passes, and its draw pass draws the
orders that they took, while the discovery of a matched band's crossings and the
constraints built again without a solve (`built`), which the room of frames side
by side and a failed lowering's room (`passes::room_of`) read, complete none.
The room's single-cut pass is completing, as the first request's is: it builds
its constraints on through its completion, to find the orders by which its solve
would hold the orders that the layout states, and builds them again, stopped
before the completion (`Built`), with each stated as the draw pass holds it ("A
lowering that can't hold on native rows says ..."). Two drawn objects that no
order relates, whose shapes are on layers that the rules keep apart and that the
differences prove apart on none of their four sides, are an order's candidates
(`order_candidates`, a structure pass before the solve, a choice via's pad at
one cut about its point). A shape drawn before the routing that no placed object
holds is no candidate's (`graph_order::UNHELD`): an order names objects, so none
can keep such a shape apart, and its pair's lack stays the proof's. That name,
"existing geometry", is the lowering's own, and it refuses a graph whose node or
segment, or an object, is named so: the owners of shapes, of lacks and of the
cuts that an array holds apart are names, one namespace with it, so an item
named so would be taken for shapes that no object holds. *Rejected:* an owner
that isn't a name (`str | None`), which every footprint, lack and holder set
would carry, for a name that no client needs. The IR's rule completes each with
every relation that keeps the two apart: either one left of the other, or either
one below the other (proposals/done/lowering.md, "A program on a general IR").
The differences before the solve drop those that they rule out; a pair left one,
or one that holds wherever the coordinates stand, gets that order, stated; one
left several is a choice of the solve's, a disjunction of its orders
(`open_orders::open_orders`); one left none stays the proof's, which refuses a
drawn layout that stands its two shapes nearer than their space (`Unproven`).
Such a pair, and a forced one whose relation is ruled out, is reported, not
dropped: each pass that completes reports it in its discovery's candidates
(`Candidates.ruled_out`), by its two objects as the candidates read them, with
its relations, which a decision's discovery carries to a drawing request. Where
the proof then lacks the pair, its Unproven carries it in place of asking for an
order (`Unproven.ruled_out`, `Lack.ruled_out`), each relation with the rows that
rule it out: its first difference that the differences rule out, and then the
longest path of differences back, which add up to 0 >= their excess as a
conflict's rows do (`open_orders::ruling`). The draw pass reads the pairs that
the decide pass ruled out. The rows are found for the first lack's pair alone,
which the Unproven says, once the proof lacks it: the lowering's entry builds
the first request's decide pass again to its completion, which finds that pair's
rows where it rules the pair out, as it found them before (`How.explain`,
`passes::explained`), its trace and work apart, whichever pass's proof lacks the
pair; a completion that doesn't rule it out is a fault of the lowering's, or,
where a drawing request's decision reported the pair, a refusal of the request,
whose decision isn't its first request's. The rows rule out each relation on all
the layers that it names together, so the Unproven says what they prove: that no
order can keep the two apart where each relation names the lacking shapes' layer
alone, or, of shapes on two layers, every layer, as any order that would keep
those shapes apart holds at least as much; and otherwise that no relation keeps
them apart on all its layers together, an order of the shapes' layer alone,
which holds less, not ruled out, which it says to state (failures.py's
`unproven`): two single-cut vias of m1 to m3, whose m2 pads the proof lacks
apart, have relations of m1, m2 and m3, which their m1 and m3 pads rule out, and
draw once the order of them on m2 alone is stated. The Unproven's pair is
refused where its text can't be written, as a conflict's is where its error is
made (`metric::Error::of`), so that the program writes no failure that its
reader refuses. The lowering doesn't fail at the completion: the proof reads
each pair of the two objects' shapes on its own, and every row of the solve
where the differences are only some of them, so it may hold apart what no order
can, as a column held on a mirror's axis between two boxes of one object, which
no order of the two keeps apart, as an order keeps the column from the object's
whole box. *Rejected:* dropping the pair silently (the proof then asks for an
order that no order can follow: on the Miller OTA's stick diagram, a strap that
crossed its own net's via stack without joining it was reported as a segment
against the strap's via, two steps from the cause, with the advice to add an
order); saying that no order can keep the two apart of every such pair (an order
of fewer layers may, as the two vias' on m2 do); refusing the request where the
completion rules a pair out (the proof may still hold it apart); a path for
every relation ruled out (most pairs keep a relation); the rows of every pair
reported, found where the completion rules it out (only the Unproven of a proof
that lacks the pair reads them, and the proof holds most such pairs apart: an
array's neighbours are each one, as no order keeps their boxes apart, and each
path searched every difference, so that one lowering of the capacitor array's
256 units on gf180mcuD spent nearly all of its 228 s draw finding paths, where
each of eight subcells of 32 units lowered in 0.6 s); keeping those rows but
caching the paths (the discovery and the decision would still carry rows that no
reader takes); finding the rows in the differences of the pass whose proof lacks
the pair (the draw pass holds the rows where the decide pass placed them and
each via at its chosen cuts, so its rows say that no order keeps the two apart
where the rows stand, not wherever they may, and fold a pad's extent into the
order's row). A choice's tie takes by line first, then left to right, by line
the earlier of the two in the graph's order above the later first, left to right
the earlier left of the later first ("The lowering's objective is lexicographic:
..."). That sense followed the routing pictures' drawings, from which the blocks
were drawn when it was chosen, more often than its opposite, as their expansion
added its objects kind by kind, each kind in reading order: of the IR's rule's
672 choices in the decide passes of the 55 block layouts that lowered, the
earlier of the two stood above the later in 372 of the 559 that the picture drew
on different lines, and left of it in 242 of the 449 drawn in different columns,
so that the tie's first relation went against the drawing in 187 by line and 207
across, where the opposite senses would in 372 and 242. Each choice is held
alike with its images under the graph's correspondences, relation by relation,
each by its sense under the transform: a mirror about x reverses an order left
to right, one about y an order by line, a half turn both. A client narrows the
rule with statements, by the objects' names: an order
(`order(first, second, relation)`, lowering.md, "The lowering's choices and
their statements"), which the solve holds at that side, the open orders found
without it ("The lowering's input, the IR and the statements, ..."); and of a
pair, the relations that the completion may take and the one that the client
prefers, which the objective counts the solve for not taking. A relation that a
client prefers for a pair it prefers for the pair's images too, each by its
sense under the transform; statements whose preferences so disagree, as a pair
(a, b) and its image (c, d) under a mirror about x that each prefer their first
object left, are refused, naming the pairs; and a pair and its images, one
choice, count once ("The lowering's objective is lexicographic: ..."). So the
objective is the same whichever of them an implementation takes for the choice,
and a preference that the solve can't follow with its images is an error, not
one silently lost. A client states nothing of the completion: what its text
binds it states already as orders, as a diagram's written order is ("The
expansion states the written order as the graph's orders of the things' own
runs, ..."), and an author who means a relation that the text leaves open states
it (`left_of`, `above`, a script's `order`). Its orders narrow the solve's
choices ("A diagram's orders narrow the lowering's choices and never keep a
layout legal; ..."), and a pair that it doesn't order gets the completion's
relations where the proof lacks it apart. So the lowering reads no line, column
or frame of a client's text, no client is held to another's rule, and none
states a relation for each pair of its objects. The orders that a client states
are never chosen. A pair that the proof still lacks apart after the solve is an
error (`Unproven`), never another solve; the decide pass built again to its
completion to find a ruled-out pair's rows explains that error and solves
nothing. The layout reports the orders that the solve took, the stated ones
among them (lowering.proto's `Drawn.orders`, `Drawn.choices`' orders), which the
block's framework test pins and its golden entry counts and hashes. A client's
text isn't to scale, so it can't tell which of its objects end up close; the
differences can. An order keeps apart the two shapes' layer, and for a cut the
metals whose pads enclose it, but for the layer of a segment that joins the two,
two vias that end it, a column's or a track's, whose pads on it are one
conductor; shapes on two layers get an order on every layer (`completing`). The
lowering reads which vias are so joined of the graph (`graph_rows::joined`), not
of a client's text: two vias that end one segment, on its layer, and a landing,
whose pad on its track's layer is the track's metal wherever along the track it
stands, as the proof takes it (`graph_footprints::joins`), with every via of the
track's run and every other landing on the track, on that layer. These pairs
aren't a client's runs: they take in the vias that a collector's bus joins, of
which no run names both ends, and join a landing to more than its neighbours
along its track, which the graph doesn't order, as where each landing stands is
the solve's. Yet on the 59 block layouts, drawn from pictures then, and in
Ledare's and the framework's tests, every candidate took the options that the
pictures' runs gave it. What a completed order holds, of a straight run and of a
wire's ends, is the next entry's. A row's own objects, its bound, its rail, its
contacts' supports, its metal and the straps that the layout draws on it, are
completed as any others, across frames side by side and within a frame. The
double tail on SKY130, drawn from its picture then, needed a choice: once a
run's pads could overlap, the proof needed its N column apart from the clkb
riser K, and N below K needs 0.125 µm more height than the rows' gaps leave,
where N right of K fits.

A probe on commit d4f8a1ae0's lowering completed so on the 55 of the 59 block
layouts that lowered, all drawn from pictures, the expansion's orders kept
(commit 8ec576c81's description gives its tables): against the pictures' rule's
369 order choices and 88 of CP-SAT's deterministic units of work in the decide
passes, the most in one layout 45 of its budget of 110, the IR's rule took 682
choices and 78 units, the most 41, and drew all 55, ten of them moved and none
larger, the folded cascode on gf180mcuD 1.1 % smaller and the others within 0.1
% of their area; of the 1,126 pairs that the pictures related, 32 stood opposite
to the drawing, against 8 under the pictures' rule; and 18 of the 115 size
variants that drew completed a relation otherwise than their block's layout,
against none. Authored routing's completing so moved, of the 59, the authored
double tail on SKY130 alone, 0.19 µm taller (171.0 to 173.0 µm²) by two orders
that it completed, the precharge row's `vdd` metal and supply below `clk_hub` on
m1, its sign-off's and qualification's verdicts the same; on GF180MCU it drew
the same cell, and the authored voltage dividers have no candidates.

Today's code differs until step 10's later MRs of proposals/done/lowering.md: no
client states a pair's relations or the one that it prefers.

*Rejected:* a client stating that no pair it names not has a relation, a
statement that its lowering completes nothing, as this entry had it before (its
orders would have to keep its layout legal, where a stick diagram's only narrow
the solve's choices; and completing moved the authored double tail on SKY130
alone, its verdicts the same); that statement as a field of the graph, which
`Routing.graph()` would set and a bare `Graph` default (a mode of the IR's that
each client and each test that builds a graph by hand would choose, for what no
client needs); an order against a shape that no object holds, naming the shape
(the IR names no shape drawn before the routing, and naming each would add an
object that no client states); the vias that a client's runs join, as the
pictures' expansion gave the lowering (a member of a client's that the lowering
read); every two vias on one straight run (one conductor, but it left m2 out of
an order of two collector vias of `shared_tracks_test`'s fixture that no segment
joins, which the picture's runs kept apart on m2); a segment's two vias alone
(two landings on one track, or a landing and a via of its run, whose cuts the
proof lacks apart, would get an order that keeps the track's layer apart, which
the pictures' runs kept out between neighbours: no layout or test has such a
lack, but nothing in the proof excludes one, as it joins only the landings' pads
on the track's layer, not their cuts); a landing's neighbours along its track
alone (the graph doesn't order the landings along a track); the joins a field of
the graph that each client fills (each would compute what its segments and
tracks imply); one client's rule as the IR's, as the pictures' (each item
ordered against the next on its line and against the nearest that faces it
above), which would hold every client to it, a stick diagram whose written order
binds less among them (proposals/done/lowering.md, "A program on a general IR");
such a rule as a client's statements, each pair that it relates with the
relations that it draws and the one that it prefers (they hold every pair that
it relates, as the candidates are found only in the discovery problem, a number
that grows as the square of its objects; nor had the pictures' rule a compact
form without the picture's shape: it related nothing by line across frames side
by side, though an object outside the frames related by line to objects in both,
so its relations by line weren't one order of lines, as ranks of each object on
each axis would give); a sketch in the IR, each object's interval of x ranks and
of y ranks in its client's grid, from which the completion took its options by
the client's rule (it would make that rule the IR's); an arrangement that a
client prefers, ranks of each object on each axis, linear in its objects, from
which the objective prefers the relations that it draws, binding nothing (the
nearest that the probe could run, every relation of every candidate pair with
those that the picture drew preferred, took about the work of the IR's rule
alone, moved eight layouts where it moved ten, and completed a relation
otherwise than the block's layout in 5 size variants, all the StrongARM's, where
the IR's rule did in 18: fewer, not none; a client may state one later, where it
is shown to draw meaningfully better); the tie's sense taken from where a client
draws the two, by line the one drawn above first and across the one drawn left
(each object's lines and columns carried in the IR as a tie-break, a new field
for a client's soft preference: not chosen for now, and it may come where it is
shown to matter, as the graph's order went against the pictures' drawings in a
third of the ties by line and nearly half across, above); the graph's order made
a client's reading order across its kinds, line by line (no one order follows
both the lines and the columns of two objects drawn one above and right of the
other, 235 of the 435 choices drawn on different lines and columns, and it would
reorder every coordinate's tie-break, which moves layouts that draw today); each
pair's preference counted for itself, a choice weighing as many as its pairs (a
pair and its image whose preferences oppose would pull against each other, the
term preferring neither); one pair's preference taken for its images unsaid
(which one would be the implementation's pick, and a disagreeing statement would
be dropped silently); the client adding the orders that the proof lacked,
lowering again, and turning those that took part in a conflict to left to right,
as the pictures' `draw` did before step 3 of proposals/done/lowering.md (its
result followed its search, a discrete choice decided above the lowering: "The
IR fixes what is discrete; ..."); the axis on which the lowering's point keeps
the two apart (the point of a lowering that lacks a proof needn't keep them
apart either way); a larger gap between the rows (0.125 µm more height on SKY130
where N beside K costs none); a client ordering every pair that it draws
diagonally apart (most never come close, and one such order conflicted with the
bank's symmetry and made it infeasible); making the author write these orders (a
text that isn't to scale can't show them; an order states one where a block's
specs need it); an order on every layer (it also keeps apart the objects' other
pads and their pads on different layers, which the proof didn't ask for: with
layered orders, on the StrongARM with its input fingers doubled on GF180MCU, one
such order cost 100 nm in a stack that had 20 nm of room left); on every layer
the two objects share (two vias' m3 pads, which the proof finds apart, would
still be kept apart).

**A completed order holds the shapes that the proof lacked an order for: of a
straight run of several segments, the run, named along it by its end that faces
the other object; of a wire, its own shapes, not its ends' pads.** The
candidates and the proof read a straight run as one footprint, which its first
segment owns (`run_footprints`), but an order's differences read the segment
that it names, and an order of a wire every shape of it, its ends' pads too
(`extents`). So an order that named a run's first segment held that segment
alone, where the proof needed the run apart: a probe that widened the
completion's options found the Miller OTA on gf180mcuD refused (`Unproven`), x's
bus left of y's via, as its first segment was, though the bus ran on past the
via. And an order of a wire held its end vias' pads apart from the other object
too, which the proof hadn't asked for. The completion so takes the run's
relations, each of which keeps the whole run apart from the other object; an
order along the run names its last segment where the run is before the other
object, as runs run right or up (`straight_runs`), and its first otherwise,
which faces the other already (`facing_end`); across the run, any segment spans
the run's width. A choice is held alike with its images under the graph's
correspondences by the run, whichever end its relations name, as a reflection
along a run's axis reverses its segments, the image of its first the image run's
last; and only where a whole run's image is a whole run, each of its segments
the image of one of the other's and each of the other's the image of one of its
(`order_terms`). A completed order keeps its items' own shapes apart
(`SpatialOrder.own`); the proof checks a wire's ends' pads on their own,
refusing a drawing where a pair lacks a separation (`Unproven`). A pair whose
every relation the differences rule out is reported by the run's first segment,
as the proof names the run's footprint, though a relation along the run names
its last, so that the proof's lack of the run finds the pair. An `order` that
pins a completed one is held by it in the draw pass too (`held_orders`), so that
pinning it draws the same cell, and a pair's relation, chosen or not, is found
by any of its relations' names (`holding_orders`). On gf180mcuD, the StrongARM's
clkb feed from K runs under the clock's gate vias, and its first segment is left
of them, which the solve took as it cost nothing and held nothing of the run;
the run below them, which held its first segment's ends, clkb's gate via among
them, below them too, grew the four tracks' cell to 322.0 µm², past the 321.25
µm² that its use allows. With both rules it draws 316.3 µm², and of the 59 block
layouts nine moved, five smaller and none larger. *Rejected:* an object for the
run's union (no client names it, so `order` couldn't state it, and a layout's
completed orders would name it); an order of the run that names its first
segment whichever end faces the other object (it holds that segment alone, where
the proof reads the run); every order keeping its items' own shapes alone, the
ones that a client states too (an order that it states keeps every shape of its
items apart, lowering.md, "Orders, withins and correspondences"); matching a
choice to its image by its first relation's names (a mirror takes a run's end to
the image run's other end, which the image's choice may not name, so that the
two weren't held alike); holding a run's choice alike with the choice of a run
that holds the image of any of its segments (where a correspondence maps a run
only in part, its ends unmatched, the two may keep apart from their objects by
different relations, and holding them alike could leave the solve none); a
larger area for the four tracks (the limit is the use's).

**A native row's bound stands for the row's own layers.** An object's record
that `lower` takes (`Object.layers`) gives some placed objects layers, and an
order keeps an item's shapes from such an object as from shapes on those layers:
by the rules' space between the two layers, else by a grid, so that the item
stays on its side. An object without layers stands for every layer, and keeps
every shape the graph's largest space from it. `NativeRows.object_layers` gives
each row's bound the layers that its shapes conduct on or join (not its wells
and implants), plus a capacitor's restricted layers ("A capacitor row's bound
also stands for its no-straddle layers"), and diagrams and scripts pass them: on
every layer, a column beside a row kept `m3`'s space from diffusion that `m3`
never meets, which made pictures infeasible and cost channels height
(proposals/done/routing_pictures.md, gap 5, and commit e5e1a9955 measure it).
Where a row's spacing kept two routes apart by accident, the proof asks for
orders, which the lowering completes in its solve and a client may state; and
the lowering fills a notch between an access's pad and other native metal of its
net across its lane, as it fills the one between a pad and its own bar, but
where a fill would be narrower than the layer's least width, which the proof
lacks ("The lowering fills the gap between two shapes of one net ..."). Rails,
contacts' supports and per-net boxes still stand for every layer. An object that
stands for no layer at all says so (`Object.no_layers`), as an empty `layers` is
every layer: it faces nothing, so that an order keeps nothing from it. A row of
cells' bound stands for the conductors and cuts below the routing's metals ("A
row of cells places the schematic's instances ..."), so it is such an object
only on a descriptor that has none, whose conductors and cuts are the routing's
metals and the cuts between them alone: neither sky130A nor gf180mcuD, but a
legal descriptor, on which the cells' shapes there, objects of their own, still
keep routes from them. Until proposals/done/fill_under_parents.md's step 3 a
bound also stood for no layer where every cell left every layer open, which no
cell does now. An object holds a shape drawn before the routing
(`Holders::holder`) only where it stands for the shape's layer, and one of no
layer holds none, though a row's bound comes first among objects of one
rectangle and a cell's `m2` object may lie on its `m3` plate: completion orders
against a shape's holder, and an order against an object that faces nothing on
the shape's layer would separate nothing. The lowering finds the holders of the
shapes drawn before the routing through the objects kept by the layer that each
stands for, those of every layer apart, with their rectangles' ends across
(`graph_order::Holders`, `geometry::Intervals`), which give a shape its
candidates, the objects of its layer that reach across its own ends and perhaps
others, which may be all of them, each then held to the shape's rectangle
exactly; and the objects are kept so when the first shape asks, so that a reader
with no shape to ask of, as the array rule's where no cut is drawn before the
routing, reads none. A layout that places blocks has an object for each of their
shapes on the routing's metals and a shape drawn before the routing for each of
their shapes, and a lowering finds every shape's holder several times, so
reading every object for each shape cost several times their product: a
downstream capacitor array of sixteen leaves, some 250,000 shapes, spent 99 % of
its first request there and most of its drawing request, some eight minutes of
its drawing step's ten, and its two requests take 46 s with the holders, its
drawing byte for byte the same (graph_order_tests.rs holds the holders to a copy
of the reading of every object, over generated objects and shapes and at the
edges, and counts the objects that a shape reads). *Rejected:* an order against
a row that leaves the shapes off its layers free (a picture's columns moved over
its rows, no longer where it draws them, the authored double tails lacked
proofs, and solves slowed); the layers as part of `objects`' values (every
reader of a row's bound would change); inferring a row's layers in the lowering
from the shapes inside its bound (objects are names for bounds, and the proof
reads the shapes); for the notch, what "The lowering fills the notch between a
pad and the native metal that its run leaves" rejects; removing `no_layers` once
neither shipped PDK made it (a metal-only descriptor still does, where an empty
`layers` would keep the whole row out of the routing, and a saved request that
sets it would change meaning silently).

**An order keeps a shape's wide-metal space from what it faces on its layer, an
object that stands for that layer too, and an object its own space.** An order
keeps each pair of its items' shapes the larger of the rules' space and the wide
metal's (the layer's `wide_space_nm` from its `wide_width_nm`, inclusive, at the
shape's width) of each shape of a layer of its own that faces the other on that
layer, where the order separates them: a shape of that layer, or an object that
stands for it (`Object.layers`), alone, as a child's metal on `m1` to `m5` does
("A row of cells places the schematic's instances ..."), or among others, as a
row's bound does. An object keeps its own space (`Object.spaces`): a child's
metal its own, by its piece, its drawn space, a wide piece's wide space, a stub
of a wide plate too, and a bottom plate's space (`stacking::own_spaces`), and of
its own net what the decks ask whatever the nets (`Object.net_spaces`, "A cell's
shape keeps from the routing of its own net what the decks ask whatever the
nets, ..."); and a row of cells' bound, by the layer of the routing's shape that
faces it, on each cut of the routing that it stands for, the largest, over the
layers below the routing's metals that its cells draw, of the seam's space
between that layer and the routing's, the largest that any rule asks between the
two whatever widths, nets or merging, with the layers that the row's cells draw
(`seams::space`, "At a seam between two cells, each pair of their shapes keeps
the largest space ..."), less how far within the bound the cells' shapes on that
layer come nearest an edge (rows/instances.rs, `bound_spaces`), where that is
more than the least that an order keeps a shape of the routing's layer from a
bound that stands for it, the layer's least space (`spacing::layer_space`), not
its drawn space, as a bound has no layer of its own and so no relaxed space
holds against it: on gf180mcuD 0.4 um of via4 and 0.5 from a top plate's cuts,
which share via4's GDS layer: the seam's table holds MIMTM.5, 0.4 um between the
top plate and a Via4 on the bottom plate's Metal4, and MIMTM.9, 0.5 um among the
Via4s on the top plate, as spaces from any via4, which is conservative. The
bound stands for no metal of the routing, as the row reads every cell's own
shapes on `m1` to `m5` ("A row of cells' cells' own shapes on `m1` to `m5` are
objects of their layer and their net, ..."): until then it kept, on a metal that
its cells filled, the seam's spaces and what each of the cells' shapes there
asked by its piece, less its inset, so that a route outside the bound kept from
a wide plate what it asks where only a narrow stub of it reaches the edge too,
as gf180mcuD's MT.2b holds the stub, and from a MIM capacitor's bottom plate the
capacitor's space, which the cells' objects of their own keep now. A bound
stands too for each conductor and cut on the GDS layer of a layer below the
routing's metals that its cells draw, which the decks can't tell from it, so
that a parent's via3 doesn't pass over a sky130A cell that draws its top plate's
cuts (rows/instances.rs's `Drawn::layers`); and a cell's shape on `m1` to `m5`
or a cut between them, an object of that layer, stands too for each layer of the
routing on its GDS layer and each that the seam asks more of than the rules
between the two, each with the seam's space there as its own
(`instances::Open::also`, under which an order keeps the layer's own space from
an object that stands for it), so that a parent's route on such a layer neither
passes over the shape nor stands nearer it than the decks ask. Until
proposals/done/fill_under_parents.md's step 3 a cell could leave its top plate,
`capm`, and its cuts, `capm_via`, open, whose objects stood for m3, via2 and
via3 on sky130A at the decks' spaces; a top plate is no object now, and the
proof measures the routing against it (`Object.crosses`, below), which steers
nothing, while the bound stands for via3 where the plate's cuts share its GDS
layer. The order completion orders these without an order of the graph's, and
the separation proof measures them, so that a missed or ruled-out order is
refused, never drawn. It makes a candidate of each of the routing's shapes
against each object that keeps a space of its own on the shape's layer, at that
space from the object's rectangle, where the differences prove it on none of its
sides, with the relations that the completion offers between the shape's item
and the object on that layer, but of an object that the proof takes the shape as
one conductor with, by the pins of the one piece of merged metal that a shape at
the object's rectangle is of and their accesses' landings
(`proofs::object_joints`; the piece is the proof's one notion of a conductor,
"The lowering fills the gap between two shapes of one net that its proof takes
as one conductor, ..."), as a via that lands on a cell's pin is with the pin's
metal on a routing metal, through a bar of its net too, and not an object of the
net on another piece; an object of the route's own net that it doesn't join
keeps its space as another's does. And it pairs each of the routing's shapes
with a shape drawn before it on another layer of the same GDS layer, where the
object that holds that shape stands for the routing's layer too, at the larger
of the two layers' own spaces, as two shapes of one layer (open_orders.rs's
`order_candidates`): no rule between via3 and the plate's layer, or between via3
and `capm_via` by name, asks anything of the two shapes, which the completion's
pairs of shapes alone would leave unordered, the via over the bound or the cut.
Where the differences rule out every order of such a pair, as of a via pinned
within 0.2 um of a cell's `capm_via`, the completion leaves it unordered, and
the separation proof refuses the drawing, naming the pair: it measures each of
the routing's shapes where the solve put it at each space of its own that an
object declares on the shape's layer, from the object's rectangle, but of an
object that it takes the shape as one conductor with, and of a shape that
overlaps a row's bound, whose inside the cells' own shapes answer; each against
each cell's shape of a row of cells, a shape drawn before the routing that the
row owns (the lowering's rows own a placed cell's shapes), as drawn, at the
seam's space between their two layers that the bound gives (`Object.crosses`: of
a layer that its cells draw and one of the routing, where the seam asks more
than the rules, as a top plate asks via3 0.4 um on sky130A), but a routing metal
that merges, as drawn, with metal of its net and layer that overlaps the cell's
shape, the metal that encloses it, as a landing's pad on a bottom plate's metal
is under its top plate, which capm.11's 0.5 um, of unrelated m3, doesn't ask; so
that a landing on a cell's pin or a wire between two cells passes where it keeps
what the decks ask of the cells' shapes, and a cut that straddles the bound's
edge, lands too near a cell's top plate, or an island of m3 near it, is refused;
and each at the two layers' own spaces from a shape drawn before it on another
layer of its GDS layer, held by an object that stands for the shape's layer
(`proofs::declared`). The drawing checks the same again on its final geometry,
the cuts that it fills at a via's first cut after the solve and its proof among
it (`cuts::contact_cuts`), which look a shape drawn before up by its layer's
name: a via4 filled 0.1 um from a gf180mcuD cell's `capm_via`, whose one cut the
solve stood 0.78 um away, is refused, as the proof refuses (assembly.rs's
`declared_checked`). The promise is the refusal of what will be drawn, not a
clearance that the solve always finds. Where a child's plate is enclosed, as the
decks hold it, a via's pads keep more from the plate's metal than its cut asks
of the plate, and the bound's spaces between layers bind on the cuts that the
bound stands for. A cut of the routing takes nothing here from the cells' cuts
of its own layer: the proof keeps the two the cut's space, and the arrays' rule
the arrays' (gf180mcuD's V\*.2b, 0.36 um on via1 to via4, or past the decks'
reach, 0.4), as both read a placed cell's shapes among those drawn before the
routing (passes_tests.rs's `cell_spaces`); the seam's space of via4 against
itself on gf180mcuD, 0.5 um by the top plate's cuts on its GDS layer, would hold
every ordinary via4 that far. A via's cut on a cell's pin, inside the bound, no
order keeps from the cell's shapes: the pin refuses it ("A via joined to a
cell's pin on the pin's layer draws no cut that the pin refuses, ..."). The
proof measures a placed cell's shapes among those drawn before the routing, by
the rules' spaces between their layers, and refuses what they don't hold, but
steers nothing: so the orders against a row of cells' objects keep the routing
from them, and without these, a parent's wide wire beside a child's narrow
shape, or a narrow wire beside a child's wide shape at its bound's edge on a
layer that the child fills, would keep only the layer's space, less than the
wide metal asks. The threshold is the descriptor's `wide_width_nm`, inclusive,
the least width that the sign-off decks hold wide: on sky130A 3.000 um, where
the DRC package's own deck counts HugeM and a 3.000 um m3 plate 350 nm from
narrow m3 fails its m3.3d, as the manual's "min. W and L, 3 um" says, past the
PDK's own decks' 3.005. Wide is judged by the merged metal of one net where the
decks judge it so, as they hold a stub of wide metal to the wide metal's space
(`Layer.wide_stubs`), and by the rectangle elsewhere. Where they hold it whole
(gf180mcuD's m5, MT.2b), an order reads each of the routing's shapes at the
widest static width of its piece of metal as the graph joins it, a segment with
the nodes at its ends on its layer, a via with the point that it stands at
(`Via.at`, as a stub that ends at a junction ends at the via there)
(`placing::PieceWidths`, read before the solve, in every pass, the completion's
candidates and a pad's sides among them, and so in a drawing request's model,
`Constraints::check`), so that a stub of a 12 um m5 plate keeps 0.6 um where
alone it would keep 0.51 (graph_rows_relations_tests.rs's
`an_order_keeps_a_stub_of_a_wide_plate_at_the_plates_space_where_the_decks_read_pieces`),
and the proof proves it. Where they hold a stub's metal within a halo of the
space around the wide region (sky130A's m1.3a, m2.3a, m3.3c and m4.5a), no order
keeps it, as today's orders read each footprint as one rectangle, which the halo
cuts, and holding the halo's stretch of it alone would ask orders of the halo
itself, which a later change could model but this doesn't; the proof measures
the held metal as drawn, as `finish` does (`spacing::wide_pieces`,
`spacing::wide_stubs`, the one reading that both share), and refuses it, naming
the stub and the other shape: a routed stub of a 4 um m3 plate, 0.4 um long,
0.395 um from a cell's narrow m3 at its bound, which the bound by pieces admits,
is refused, and drawn at 0.4 (passes_tests.rs's
`a_stub_of_routed_huge_metal_keeps_the_wide_space_within_its_halo`). The proof
reads the routing's metal merged with the shapes drawn before it, so that a
merge that the graph doesn't say, a route's stub on a cell's wide plate or two
of a net's shapes that happen to touch, is refused too, and so are two shapes
drawn before the routing that it makes a stub and other metal, as a routed plate
makes a cell's narrow stub of its net wide near another net's metal: what they
were before it is their cells', what it makes of them its own (passes_tests.rs's
`a_routed_plate_that_makes_a_stub_drawn_before_wide_keeps_its_space`); and
`finish` refuses what other metal makes, a cell's or direct drawing's
(layout_library.md, "Every shape has a net, ..."; layout_test.py's
`WideStubsTest`). No drawing of Ledare's or a block's moved with it. The
completion and the proof read an object, or a shape drawn before the routing,
against the routing's shapes of the layers that it asks of alone, which the
routing's shapes by layer give (`proofs::ByLayer`): an object those of the
layers that it keeps a space on, its spaces read once for each layer
(`Object::space_on`) and it made a shape once for each, a cell's shape those
that its bound's `crosses` give its layer, and a shape drawn before those of its
GDS layer that its holder stands for; each pair that is read is asked what it
was, in the order in which reading every object or shape against every routing
shape asked it, so that each answer and refusal is that reading's; a routing
shape is placed once, the first time that a pair asks or else for the wide
metal, and the rules' space by which the proof pairs shapes is asked once of
each two layers (`proofs::facing`) (proofs_declared_tests.rs and
open_orders_tests.rs hold the readings to copies of reading every pair, over
generated objects and shapes, with failures, and count the pairs read). A layout
that places blocks has an object and a shape drawn before the routing for each
of their shapes, few of which ask anything of most routing shapes: a downstream
capacitor array of sixteen leaves, some 250,000 shapes, spent most of its
drawing request's 23 s reading those pairs, and making the words of a width's
refusal for each pair that the proof held apart (`placing::wide_space_of` makes
them only where it refuses); it takes 8.3 s, its first request 20 s where it
took 23, both answers byte for byte the same. *Rejected:* an index of the
objects by place, as the holders' (`graph_order::Holders`), which would read
only the near (the proof asks `one` and `apart` of every pair of a layer, far or
near, and either may answer, record or refuse); every shape of a wide piece at
the piece's width on every layer, before the solve and in the proof (sky130A's
decks hold a stub's metal within the halo alone, and the widths fixture WIDE on
sky130A, whose switch's m1 source straps join its 3.1 um rail, could no longer
be drawn: each strap was asked 0.28 um from the drains' and the gate's m1 beside
it along its length); a piece by the net, every shape of a net on the layer at
its widest (it holds metal that the graph doesn't join wide, which the decks
don't); a footprint split at the halo, before the solve (where the wide shape
will stand, and so where the halo ends, depends on the solve, which today's
orders, of whole rectangles, can't say; a symbolic halo is left to a later
change); the PDK's own decks' 3.005 um on sky130A (the sign-off deck is the DRC
package's, which holds 3.000 wide); the wide space from an object of every layer
(it stands for no metal of any width, and its rows' shapes, which the proof
measures, are the metal there); a bound's space from its rectangle's width (a
bound is a name for what it holds, no metal); each shape's space by its own
width (a narrow stub of a wide plate at the edge would ask the layer's space,
where MT.2b holds the stub as wide, which its piece is); the seam's table's
space of the routing's own metal whatever the cells' metal's width, which the
bound kept until the DAC comparator's diagram (a cell's narrow pin or tap at its
edge asked the wide metal's space, m3's 0.4 um and m1's and m2's 0.28 on
sky130A, so that the via that joins the arrays' `vss` pins to the comparator's
ground rail, at the rail's middle 0.40 um above the arrays where the meet pins
them, stood 10 to 150 nm short of the bound, as near as the Python placed it and
DRC passed, where the decks hold a wide metal's space of wide metal alone, and
an abutting cell's margin reads wide metal by pieces too,
`stacking::asking_more`; two cells apart across a seam, side by side or stacked,
still keep the seam's table's space whatever their widths, `seams::clearance`);
a cutoff at the layer's drawn space (a relaxed drawn space past the least, as
gf180mcuD's m5 at 510 nm over its least 460, would drop a space between the two,
which no order keeps from a layerless bound: a 12 um plate 100 nm within asks
500); the table's space whatever the metal's place (a wide shape deep inside a
cell would keep the routing off at every edge); a space for each side of the
bound (`Object` holds one space for each layer, and the nearest edge's is the
most that any side asks); the bound's spaces for the orders by each pair of a
cell's layer and the routing's (the space by the routing's layer holds what an
order keeps from the bound's edge, the largest over the cells' layers
over-spacing a route by what a layer further in would allow, which is safe; the
pairs themselves, the bound's `crosses`, serve the proof, which measures the
cells' own shapes); the lowering's orders reading the seam's table for a row of
cells' objects (the lowering never looks inside a cell, so it knows no inset,
and it would take the rows crate for a dependency); the seam's space of a cut
against itself (an ordinary gf180mcuD via4 would keep a top plate's cuts' 0.5
um, and the cells' cuts the proof and the arrays' rule hold); the child's shapes
as the orders' items (they are the instances', drawn once in the child's cell:
"A row of cells places ..." rejects them among the rows').

**The proof holds a MIM capacitor's bottom plate as its decks grow it from every
routed shape of the plate's layer and every room of an end pad on it, whatever
its net, and a cut on its plate cut's GDS layer the top plate's contact space;
so a via that lands on the plate, or a pad too near a short leg, is steered off
or refused, never drawn.** Where a capacitor states a reach (`plate_reach_nm`,
pdks_and_tools.md, "A MIM capacitor whose decks read its bottom plate grown
..."), the decks' plate is each top plate grown by it, within the piece of metal
of the bottom plate's layer that overlaps the top plate, drawn before the
routing, the plate and its legs (`spacing::deck_plates`); and the proof holds
each routed shape of that layer the capacitor's space from each part of it, of
the plate's own net too, one conductor with it or not (proofs.rs's
`deck_plates_lacked`), but a segment of the plate's net that runs on from a part
out of the reach, within the part's width, from no further in than the part, as
a run from a leg's foot does (`spacing::continues`), which is held out of the
plate's other reaches alone: its edges meet the plate only across the reach's
side. Never a via's pad: its cut would then stand within the reach. Nor a room
of an end pad ("The lowering keeps the room of the end pad ..."), which the
proof holds as it holds a pad, so that the pad that G13 draws in it keeps the
plate's space where no order against a bound holds the room; the proof held a
room from other nets' shapes alone before (proofs_tests.rs,
`an_end_pads_room_keeps_the_grown_plates_space_...`). The order completion
offers the same pairs, each part held by the object that holds its shape, a
via's pad's even where the proof takes it as one conductor with the plate, a
segment's only where it doesn't, as a segment that continues a leg would be
ordered off what it continues, and a room's always. So a gf180mcuD leg with its
pad 1.2 µm past its foot is refused 0.44 µm long and drawn 0.46 µm long, as the
deck fails the one and passes the other (routing/lowering/cases/
plate_reach_tests.rs, draw/lowering_cases/plate_reach_check_tests.rs). A cut of
the routing keeps the capacitor's contact space from a top plate drawn before it
where the cut is on the plate cut's GDS layer (`spacing::shapes_space`, of
`plate_cut_space`, the rule that a seam reads too, "An order keeps a shape's
wide-metal space ..."): gf180mcuD's MIMTM.5, 0.4 µm between FuseTop and a Via4
on the bottom plate, which no rule between via4 and `capm` by name gives; and
the cuts that the drawing fills keep it too, and stay out of every reach
(cuts.rs's `plates_kept_off`). No routed cut stands where MIMTM.2 asks 0.4 µm of
Metal4 around a Via4 within the decks' plate: a via's pad stands the capacitor's
space from the drawn plate, which encloses the top plate by the rules' 0.6 µm,
so 1.8 µm from FuseTop, past the reach's 1.06, which plate_reach_tests.rs's
`routed_metal_stands_out_of_the_reach` pins of the figures; so the proof holds
no enclosure for it. Without these, a via that landed on a gf180mcuD plate that
was its terminal stood its cut 0.33 µm from FuseTop and its pad 0.05 µm past the
plate's side: MIMTM.1, .2 and .5. sky130A states no reach, and its via on its
plate is drawn where an object that holds the plate lets the order completion
keep its cuts 0.4 µm from the top plate, its capacitor's contact space, which is
Ledare's drawn figure, past capm.5's 0.14 that its decks ask; where no object
holds it, nothing steers the via, which is refused. *Rejected:* the rule in
`layer_space` (every order, a row's clearance and a pin's refusals read it: a
bound that stands for `capm` kept a via3 0.4 µm where its own spaces asked 0.2,
and a row of cells' pins stopped refusing cuts that the seam's table holds them
from); a space from the drawn plate alone, of the plate's own net (a leg shorter
than the reach passes it and the deck fails it); every routed shape of the
plate's net out of the reach (a run from a leg's foot within it, which the deck
passes, would be refused); an enclosure check of MIMTM.2 (no routed cut reaches
where it holds); the contact space by the deck's least on sky130A (the
descriptor states none apart from the figure that its cells draw by, which the
seam holds too).

**A via joined to a cell's pin on the pin's layer draws no cut that the pin
refuses, which the placement names where a shape of the row's cells stands too
near the pin's metal or the PDK refuses the cut on a MIM capacitor's bottom
plate.** The rows' placement names, of each cell's pin, the cuts that no via of
the routing may draw on its metal or on the routing's metal of its layer joined
to it, each with why (placed.proto's `Contact.no_cuts`, rows/instances.rs's
`no_cuts`): each cut of the routing that a shape of the row's cells stands
nearer the pin's metal than the seam's space between their layers, both ways
(`seams::space`), where the rules' spaces between the two
(`spacing::layer_space`), by which the proof keeps the routing from the shapes
drawn before it, ask less, as a via there draws its cut within the pin's metal,
inside the bound, where no order keeps it from the cell's shapes: on sky130A,
via2 within 0.14 um of a MIM top plate (capm.8) and via3 within 0.4 (the
capacitor's space from its top plate to its plate's cuts, which share via3's GDS
layer), and on gf180mcuD via4 within 0.4 of the top plate or 0.5 of its cuts,
the seam's spaces for MIMTM.5 and MIMTM.9 (0.4 um between the top plate and a
Via4 on the bottom plate's Metal4, 0.5 among the Via4s on the top plate), which
hold any via4 so, conservatively; and each cut that the PDK's decks refuse on a
MIM capacitor's bottom plate metal, which the PDK's descriptor states
(`CapacitorLayout.forbidden_bottom_cuts`), where the pin is on the plate's layer
and its piece of the row's metal there touches the top plate: gf180mcuD's via3,
as its deck reads the bottom plate as the Metal4 that interacts with FuseTop and
flags Via3 on it outside FuseTop (MIMTM.10,
third_party/drc/gf180mcuD/sections/metal.drc), the manual reaching the plate
through Via4 alone. The lowering refuses, in its reading's checks, a via that
draws such a cut where it joins the pin's metal on the pin's layer, at the pin
or on the routing's metal of that layer joined to it through the segments of
that layer, the vias at their ends and at junctions of that layer, the landings
on its tracks and the accesses' landings, from node to node
(`proofs::no_cuts_checked`), in the words of the via, the cut, the pin and the
contact's why: at the route's source, before any solve, and a stack through the
pin's layer draws each cut between its ends. A pin that a meet joins to another,
their metal touching on one layer, refuses what the other refuses, in turn
across the meets (rows/instances.rs's `met_no_cuts`), as the decks merge the
two: an m4 pin met to a gf180mcuD bottom plate's is the plate. And the drawing
refuses a cut that a contact refuses where it stands on metal of the contact's
layer that the drawing, not the graph, joins to the contact's metal, as the
decks merge it: through the metal drawn before the routing, the rows' and the
cells' shapes where the rows stand, another pin's or a contact's that the graph
leaves out, a fill's, or two wires' of its net that touch, every contact's metal
among the drawing's, and every refusing contact checked, in the graph or not
(`proofs::no_cuts_drawn`). The refusal is conservative: it holds on all of the
routing's metal joined to the pin on its layer, however far from what asks it,
so that a sky130A top plate's pin of m4 over the plate refuses via3 on every
wire of m4 that takes it on, and a parent goes up first or the child draws the
pin as a strip clear of the plate. So a parent reaches a gf180mcuD bottom plate
from above, by via4, and goes down to m3 only from m4 that isn't joined to the
plate on m4, as through m5; and a child that a parent lands on draws its pins
clear of what a via there would break, as it draws them a pad wide ("A block
whose pins a parent lands on draws its pin columns a via's pad wide, ...").
*Rejected:* MIMTM.10 as a space (no distance holds it: a parent's wire joined to
the plate on m4 is the plate to the deck however far it runs, beside the child
too, and a via3 on m4 of the plate's net that isn't joined to it on m4 is fine);
the refusal at the via at the pin alone (a wire of the routing may run on along
the pin, within it, and end at a via there as near the plate); a landing window
narrowed for each cut (one window holds every cut of a via, a rectangle, and the
pin's metal clear of a plate need be no rectangle); the proof measuring the
seam's spaces between the routing and the shapes drawn before it (it steers
nothing, and every block's lowering would be measured against the seam's
spaces); the refusal by the graph's joins alone (a meet's pins, or two touching
wires of the net that the graph doesn't join, merge on the plate's layer all the
same).

**A row of cells' cells' own shapes on `m1` to `m5` are objects of their layer
and their net, with their spaces, whether or not a cell has fill there; the
lowering holds none of the routing's metal off a cell's fill, which gives way
under the parent's metal.** A parent routes over a block on the metals that
blocks route on (`LayoutRules.metals`, `m1` to `m5` on both PDKs), where the
block's fill gives way to its metal in the parent's layout (layout_library.md,
"A placed block's fill gives way to the metal that its placers draw over it,
..."), and `finish` no longer refuses a parent's shape there (decisions.md, "A
block carries its own fill, and a parent routes over a block on `m1` to `m5`,
..."); a join of MIM capacitors' bottom plates there it measures against the
PDK's cap on a merged plate, as it measures any (layout_library.md, "A layout's
merged bottom plates hold no more top plate than its PDK's rule allows, ...").
So the lowering reads every cell as it read a cell on a layer that the cell left
open (proposals/done/fill_under_parents.md, step 2): the rows read every cell's
own shapes on `m1` to `m5` and the cuts between them (rows/instances.rs's
`object_layers`, which until step 3 added what a cell stated open); a row's
bound stands for none of them ("A row of cells places the schematic's instances
..."); each of a cell's shapes there is an object of its layer and its net with
its space (`Object.spaces`), standing too for the routing's layers that the
decks can't tell from its own or ask more of (`Open::also`, "An order keeps a
shape's wide-metal space ..."), and keeping less of its own net ("A cell's shape
keeps from the routing of its own net what the decks ask whatever the nets,
..."); a row's own tracks take no order against the row's bound ("A wire or a
strap lands on a row of cells' pins ..."); and a placed block's matched gates
are held as a leaf's ("The lowering keeps other nets' routing off a placed
block's matched gates, ..."). What held the routing off a cell's fill is gone:
the cells' layers on the bound (`Object.cells`' layers, `RowCell.layers`), the
proof's refusal over a cell's fill region (`proofs::reserved`, `By::Reserved`
and `Unseparated.cell`), its candidates of the order completion and the
drawing's check of it, the keep-off's exemption of a footprint over a filled
cell (`Gate.filled`), and the expansion's refusal of a column that goes on from
a short pin over a cell. The bound still gives its cells, each its instance and
its box, a subcell's own box among them, which the layout view draws and the
lowering doesn't read (`Object.cells`). On a layer that the PDK fills other than
the metals, the diffusion and the poly, and sky130A's li, which the routing
doesn't draw, the bound stands for the layer as before, and `finish` refuses a
parent's shape over a block's fill there (`fill_exclusion::over_reserved`). A
cell's MIM top plate, below the routing's metals, holds the routing off it
through the proof's measure of the cells' shapes (`Object.crosses`), which
steers nothing, as it did over a cell that left the plate's metals open; where
its cuts share a routing cut's GDS layer, as sky130A's `capm_via` and via3, the
bound stands for that cut and keeps its space. Measured on the probe that read
every cell so (main `0a247d4fe`, the branch `t3/measure-open-cell-lowering`'s
scratch/open_cells/RESULTS.md): the buffer and the DAC comparator drew byte for
byte the same on both PDKs, the record of the lowering's choices aside, as their
orders against a row's bound became orders against the cells' own shapes; the
DAC comparator's lowering on gf180mcuD read 3,938 objects, 3,911 of its cells'
metal, and took 0.66 s where it took 0.19, on sky130A 0.24 s where 0.16; and 13
of the 107 fixture layouts that place rows of cells moved, as a row's bound no
longer stood for `m1` to `m5`, all passing DRC and LVS, and one was refused for
want of a space of one net's (the next entry). As built, no block's drawn layout
moved either, and 21 drawings of the fixtures did, each passing DRC and LVS
(proposals/done/fill_under_parents.md, Open questions 2, says which);
`placing`'s track between its rows of cells no longer widens their gap on
sky130A, where the cells' own `m2` leaves it room (placing_widened_test).
*Rejected:* the cells' shapes read only on the layers that the parent's routing
draws and those that constrain them through an alias or a space across layers,
the bound standing for the rest (Open questions 1's second reading: 819 objects
on the DAC comparator rather than 3,938, 0.28 s, and the same layouts, but a
reading that depends on the routing, kept as the fallback should a real block's
lowering grow too slow); the reservation kept where a cell has fill (a parent
couldn't cross a block's interior, for which the fill's pruning was built); a
row's own track kept on its side of the row's bound, the diagram stating the
track that crosses (a statement by the parent, which the user decided against,
proposals/done/fill_under_parents.md, "The user's decisions" and Open questions
2, the measurement finding no such order of the buffer's or the DAC comparator's
tracks, and the fixtures' moves accepted); `Object.cells` removed (the layout
view draws a row of cells' cells from it).

**A cell's shape keeps from the routing of its own net what the decks ask
whatever the nets: its layer's least space, the wide metal's, and a MIM
capacitor's bottom plate's on both PDKs; not Ledare's relaxed space, which the
layout keeps between two nets' metal alone.** An object of a cell's shape on
`m1` to `m5` keeps, from the routing's shapes of its own net that the proof
doesn't take as one conductor with it, the space that its layer's least and the
wide metal's ask, by the rectangle's own width and by its piece, and, of every
shape of a MIM capacitor's bottom plate's piece, the plate's space
(`CapacitorLayout.space_nm`; rows/stacking.rs's `own_net_spaces`,
`bottom_plates`). The rows give it where it is less than the object's own space
(placed.proto's `Object.net_spaces`), and the orders, the order completion and
the proof read it of a shape of the object's net (`Object::space_from`). The
decks check metal space whatever the nets: gf180mcuD's M\*.2a is
`metal.space(0.28)` and its M\*.2b the separation of wide metal, 0.3 um, from
other metal (the PDK's klayout/drc/rule_decks/metal.rb), and the lowering keeps
two of its own shapes of one net at the least and the wide metal's
(`proofs::check_separation`; `spacings::Asked::between` keeps Ledare's relaxed
space between two nets alone). They hold a bottom plate from every shape of its
metal that doesn't touch it, whatever its net: sky130A's capm.2b_a is
`(m3.not_interacting(m3_bot_plate)).separation(m3_bot_plate, 1.2)` of the plate
as drawn, the met3 under capm sized 0.14 (sky130A_mr.drc), and gf180mcuD's
MIMTM.1 holds Metal4 1.2 um from the plate as the decks grow it
(`CapacitorLayout.plate_reach_nm`), which the drawn plate's space holds within
it. A shape of the plate's net that touches the plate is of the plate to the
decks, and the proof takes it as one conductor with it. So the proof also holds
a bottom plate drawn before the routing at its space from a shape of its own net
that it doesn't take as one with it, where the decks measure the plate as drawn
(`proofs::lacks`, saying "whatever the net"); where they grow it,
`deck_plates_lacked` holds the grown plate from every shape, as before. The
relaxed space, 0.31 um on gf180mcuD's m2, is two nets' (layout_library.md, "The
layout draws two nets' metal at Ledare's relaxed space, ..."), which G13's check
holds between two nets alone; an object kept its own space from every net, which
on `m1` to `m5` held it from a wire of its own net: `stick_block_test:placing`
on gf180mcuD, whose m2 wire continuing the cells' rail of `s` across the seam
stands 0.28 um from the cells' own m2 stub of `s`, passing DRC as drawn, was
refused once the cells' m2 shapes were objects
(proposals/done/fill_under_parents.md, step 2's measurement). Without the
plate's space of its own net, `passives_fixture`'s `two_rc`, whose track of
`vss`, the bottom plates' net, may complete over its cells, was refused within
the plate's reach on gf180mcuD; and on sky130A the review of step 2 drew a
parent's m3 wire of `vss` 0.77 um from a placed capacitor's bottom plate of
`vss`, joined to it through m4 and m5, which broke capm.2b_a and which the
lowering now refuses, as it did while the row's bound held every net off the
cell (passives_check_test's
`test_a_wire_keeps_a_placed_bottom_plates_space_of_its_own_net`). The space is
measured from the plate's metal as drawn, the whole of the plate's piece, its
contacts' extensions included, as the rows read a plate (`bottom_plates`):
stricter than capm.2b_a, which measures from the met3 under capm grown by 0.14
um, and so refuses a wire that the deck passes, as the review of step 2 found a
parent's m3 of `vss` 1.135 um beside a placed capacitor's right contact, 1.685
um from what the deck measures. Main refused that wire too, its row's bound
holding every net 1.2 um from the cell's box. The descriptor does give capm.3's
enclosure (m3 around capm, 140 nm), by which the rows could size the deck's
region, but measuring from it is left for a later change: the measure stays
conservative, and no layout that main drew is refused by it. Sky130A's drawn
space is its least, so it gives no other space but a wide piece's. The decks'
other rules of a cell's capacitor whatever the net stay held as before step 2:
its top plate's no-straddle by the plate's projection onto the layers that it
may not straddle, a shape drawn before the routing that the routing may only
enclose (`spacing::plate_obstacles`, capm.10 on m1 and m2, which
passives_check_test's `test_a_wire_doesnt_straddle_a_placed_top_plate` holds),
its spaces from m3 and via2 by the cells' crosses (capm.11, capm.8), its cuts'
GDS layer by the bound (via3 on sky130A, via4 on gf180mcuD), and the cuts on a
bottom plate's metal by the pins' `no_cuts` (MIMTM.10). *Rejected:* no space
between shapes of one net (the decks check one); the object's own space whatever
the net (it refused a drawing that the decks pass and that the lowering draws
between its own shapes of one net); the least alone of one net (both PDKs' decks
hold a bottom plate from their own net's metal that doesn't touch it); the
bottom plate's space of one net on gf180mcuD alone, of the plates that the decks
grow (sky130A's capm.2b_a holds the drawn plate from every net, which the
review's specimen broke); the drawn plate's space of one net in the proof on
gf180mcuD too (MIMTM.1 measures the grown plate, which `deck_plates_lacked`
holds already).

**A wire that continues a rail continues a tap row's rail or a row of cells'
rail pin, along it, as wide as the rail is across, lying across or upright as
the placement says.** A segment marked `continues` starts at a pin of a rail
(`Rows::rails`): a tap row's (`Row.rail`), or a contact of a row of cells of
kind `RAIL`, a cell's pin that spans its cell edge to edge in the cell's own
coordinates ("A row of cells places the schematic's instances ..."), as the DAC
comparator takes its comparator's rail on to its own edges on m1
(proposals/done/stick_hierarchy.md, "A child's rail goes on at its own width"),
which a stick diagram writes as a wire on the rail pin's own layer ("A wire or a
strap on a cell's rail pin's own layer continues the rail from its ends, ..."),
or where a wire that continues one ends. A tap row's rail lies across, left to
right; a cell's rail pin stands upright, bottom to top, where its contact says
so (`Contact.upright`), which the placement sets where it turns the cell a
quarter, and else lies across, whatever its metal's shape. The wire runs along
it, left or right, or down or up, as wide as the rail is across its length, and
starts at its middle across, half the wire's width within the rail's end on its
side, or, on a rail shorter than it is across, within its other end, so that the
wire's start stays on the rail (`proofs::continuing`, `graph_rows::anchors`); a
rail under half as long as it is across is refused, as the start would pass it.
The rail and the wire are one rectangle out to the edge; what touches the rail
joins the wire through it, and a via at a pin of the rail, or where the wire
ends, has its pad as the rail's metal (`proofs::holding`). Across an upright
rail the pin's window centres the vias that land on it in x, as across a rail
that lies across in y (`window`), and a via's arrays are held within the rail
both ways, across it and along it, so that their pads fit the pin's window on a
short rail too (`widths::arrays`). A pin of a rail is the rail's metal, its
layer, net and rectangle the contact's, or it is refused before anything reads
it as the rail. It is refused as a tap row's rail's continuation is, across the
rail "up or down" where it stands upright. *Rejected:* the way from the rail's
metal, taller than wide standing upright (a square rail turned a quarter would
lie across, and a rail that spans a narrow cell, taller than it is long, would
stand upright); the cell's transform in the lowering's rows (the lowering never
looks inside a cell: "A row of cells places ..." rejects the placements in
placed.proto's `Row`; the placement, which turns the cell, knows the rail's way,
as it knows that it spans the cell); a contact kind of its own for an upright
rail (every reader of a contact's kind would change, for one flag of a rail's);
the wire's start always within the rail's end on its side (on a rail shorter
than it is across, the wire's start would pass the rail's other end); the
expansion drawing a cell's rail on as a wire of the pin's width from its end,
unmarked (the proof would keep the wire a space from the pin, which joins it,
and nothing would anchor it at the end: "A tap row's rail taken on beyond its
row is a wire that continues it, ..." rejects the same for a tap row's rail).

**The lowering takes the net of a graph's component from its terminals, or,
where it has none, from its exports.** A component of the graph's links that
reaches terminals takes their net, which must be one and named; one that reaches
none takes the net of the exports on it, an export being on the nodes of its
segments and parts and on a pin that it names, which must be one and named too;
a component with neither is refused, as metal of no net (`proofs::nets`). So a
stick diagram's column that a subcell passes through from edge to edge, its pin,
which nothing joins ([stick_format.md](../../stick_format.md), "Drawing"),
lowers on its port's net, which the proofs, the joins of one net and the drawing
read as every node's (`Checked::nets`), and a parent joins it as it joins any
pin. An export of another net than its component's terminals' isn't taken: the
exports' check refuses it (`realization::check_exports`). *Rejected:* a terminal
that the expansion emits for the column (a terminal is placed geometry, which a
column that passes through has none of; and each client of the IR would need its
own, where the export already names the net); every export's net among the
terminals' nets (an export of the wrong net would then be refused as two nets on
one component, rather than by the exports' own check, which names the export).

## Routing statements

**Export a native terminal as a port without a wire.** A script's `export`
accepts a terminal as well as a segment (graph `Export.segment`); the port's pin
is then the terminal's placed window, which already carries the net. Lowering
accepts such a terminal without an incident segment or via, constraining its
point to its window; an unexported terminal without one is still an error. The
divider's input has nothing to connect inside the cell. *Rejected:* a stub wire
whose only purpose is to carry the pin; pinning the terminal with `Layout.pin`
outside the routing graph, which would leave the graph without the complete port
interface.

**An export's `parts` are pins of one rail and segments that continue it, each
from a pin of the rail or from the end of another member, or segments of the
export's segment's straight run in turn, which with the export's segment make
one pin, the rectangle that their shapes cover; the lowering refuses any other
parts as it reads the graph, before any solve, and checks the drawn union
again.** A graph `Export` names its first member in `segment` and the others in
`parts`. A pin of a rail, a tap row's or a row of cells' (`Rows::rails`), is all
of the rail's metal, and a segment that continues it runs on its own layer along
its middle line, as wide as it is across, from its end or from the end of the
one before ("A wire that continues a rail continues a tap row's rail or a row of
cells' rail pin, ..."), so such members, one pin of the rail among them, each on
the export's net and none twice, with no `run` (which would take in a straight
run that the parts don't name), cover one rectangle wherever the solve puts the
rail and its pieces, with no relation of their own. Segments of one straight run
in turn, none between and none a rail's, are one width on one line, each from
the end of the one before (`straight_runs`), so they too cover one rectangle
wherever the solve puts the run, as a `run` export's segments do, and a pin
between columns landed among a set is so the run from its first via to its last,
a pad long as a whole (`pin_lengths`), where separate exports of its pieces were
two rectangles of one port, which a parent's `Instance.pin` refuses and a
parent's rows read as two pins. The reading refuses any other members
(reading.rs's `check_parts`), in every pass, the single-cut pass's too, which
draws nothing and so meets no check of the drawing's; the drawing checks each
member's net and draws the box of their shapes, refused where they don't cover
it on one layer (realization.rs's `one_rectangle`), which the form keeps from
happening. Every member is the export's: a pin among the parts needs no wire of
its own, as one that an export names first doesn't ("Export a native terminal as
a port without a wire"), and where the schematic puts the port at an edge and
the parameters state its place along it (`pins_at`), each member segment's
boundary at that edge is held there, whatever the first member, as a continued
rail's piece stands at the pin's middle across: the rows that `assembled`, the
one assembly of every pass, states of any export's boundary, no others. A native
access still lands on a terminal that one shape of its net covers, its bar,
which its fill between the pad and the bar needs (graph_rows.rs's `access_lane`,
realization.rs's `native_joins`): a native row draws each terminal on one bar,
and an access lands on no export's pin. *Rejected:* any members, their union
held rectangular in the solve (rows of their own for a rectangle that the rail's
relations already hold, for the one form that uses it); any members checked only
on the drawn shapes (a lowering would solve before the refusal, and pieces free
to stand apart could make no rectangle where a common height would have); an
access on a covered window of several shapes (no access lands on one, and its
fill would need the bar that holds the pad).

**A boundary ends a wire at the cell's edge, which the lowering finds.** A graph
`Boundary` (a script's `boundary(name, layer =, side =)`) ends one segment,
which runs to it toward its side. Lowering adds one variable per side used
(`$top`, `$bottom`, `$left`, `$right`): at or beyond every node's pads and the
bounding box of everything drawn so far, wells included, by one difference
constraint each, and equal to the end of each boundary's pad on that side. The
objective pulls each edge in (+`$top`, -`$bottom`, ...), to the extreme of the
rest, or as far as the wire's minimum area needs where its via is the outermost
shape. The wire to a boundary isn't in the length objective: its length trades
one for one with the escape of the via it leaves from, so it would leave the
via's place to the tie-break. Boundaries make the lowering use the metric solve,
as a reflection does: the difference solve takes each coordinate at its least,
which the bottom and left edges, and the bends and vias on the way to them,
don't have. So the first boundary, like the first reflection, places the whole
graph by wire length, and may move wires of other nets that the difference solve
placed at their least (BESIDE's straps and riser in the pictures' edges test
moved by about 1.5 to 2 µm). Among the objective's optima, the metric solve then
pulls in each edge that a boundary reaches as far as it goes: on sky130A, a
via's escape tied with the bottom edge over 345 nm while the pin's minimum area
set it, and the per-variable tie-break took the larger cell. A correspondence
pairs a boundary only with a boundary on the side its transform mirrors to, and
doesn't reflect them across it, which would make the cell symmetric about it.
The wire to the edge is in the graph, so the separation proof covers all of it,
and a missing order fails the lowering. `finish` refuses a cell that something
drawn after the lowering extends past such a wire. *Rejected:* extending pins
after lowering (the StrongARM picture's `_reach_edges`, which its arrows
replaced: clearance by an argument in a docstring, and at first two pins per
net); an edge fixed from the cell drawn so far (routing may extend beyond it);
the pin's length in the objective; reflecting edges; the bottom and left edges
at their greatest values in the difference solve, which would keep other wires
where they were (it takes the larger cell on a tie, and the vias and bends on
the way need it too).

**An image frees any axis that it reflects.** A script's `image` takes `free`,
the axes on which the pairs reflect about a centre where they stand, the same
for all of them, rather than about `about`'s pins (`Correspondence.free`), as a
stick diagram's symmetry statement over tracks alone frees y. A `mirror_y` or
`half_turn` takes its centre across its lines from `about`'s contacts, or from
those of the sets that it pairs (stick_format.md, "Symmetry"); one whose lines
hold no row's line, such as the half turn of a crossing's tracks, which no
contacts are centred on, gets `Correspondence(free=("y",))`: the lowering
reflects its pairs about a centre that is a variable of its own, the same for
all of them, and contacts place only its centre across the columns ("A symmetry
statement's correspondence takes its centre from two contacts ..."). Before, the
centre was taken from two contacts of a paired net in one row, and the
reflection centred on that row's line. An axis that the transform keeps is
refused, as the pairs have no centre on it. *Rejected:* y alone (a client's
lines are why it frees y, not the lowering, whose reflection about a free centre
is the same on x); accepting an axis that the transform keeps, as the lowering
does, which holds the pairs alike on it (a `free` that frees nothing); requiring
`about` to give the centre of a statement over tracks alone (no contacts are
there); a free centre for every statement without `about` (one over a row's
lines may mean that row's contacts); a transform that reflects x and leaves y
alone (a correspondence that no block needs but this, where the half turn says
what is drawn).

**A client labels its orders, spacings and widths by a field, `label`, which the
lowering's reasons quote; without one, the lowering names them `order <name>`,
`spacing <name>` and `width <name>`.** A picture labelled its orders
`order.<a>.<b>` and its spacings and widths as their statements are written. The
lowering reads no prefix of a name for it, as it did (`order.`, `spacing(`,
`width(`), nor a reason's first word for the routing object that a keep-off
choice names, which it carries as a field. A label is how its client writes the
item, not what it states, so it takes no part in the item's equality or hash:
the lowering matches orders by equality, a graph's against the layout's
statements, and a labelled order once went unmatched, which changed the orders
that the lowering reported. A record's repr prints a label only where it is set
(orders.py's `without_empty_label`). Each row of a graph's order carries the
order's name as its source, a field, as a correspondence's rows carry its name,
so that a client finds the order of a conflict by its name, not from a reason's
words: a procedural layout's drawing shows the place of an order that its script
leaves unlabelled ("What fails in a diagram is reported at the diagram's places,
..."). *Rejected:* a field of its own for each kind (an order's `said`, a
spacing's and a width's `statement`: three names for one thing); a label in a
client's words (no block needs one, and its reasons name its objects by their
names); the label in the equality, each site that matches items setting it aside
(every site would have to, and a new one would forget).

**An order may name the layers it separates, and keeps every layer without
them.** An order with `layers` separates two items' shapes only on the same one
of those layers, and against layerless objects; without layers it separates
every shape. The separation check still covers every shape pair, so a narrower
order can't hide a clearance, and an item with no shape on the order's layers is
refused. A client names an order's layers where its two items face: a script's
orders where it gives them (`layers`), a diagram's `left_of` and `above` where
they are written, else every layer that both have metal on (stick_format.md,
"Stating a choice"), and the orders of a diagram's written order on each layer
where the two things' metal overlaps ("The expansion states the written order as
the graph's orders of the things' own runs, ..."); an order against a rail keeps
every layer, and one against a row the row's own ("A native row's bound stands
for the row's own layers"). Two vias that one column joins need no order on the
column's layer: the column's wire puts one below the other and joins their pads
on its layer, which an order kept a pad and its spacing apart, so that the
four-track crossing's middle tracks were 0.66 µm apart on GF180MCU where `m2`'s
pitch is 0.56 µm. The proof still covers their other shapes, and an order that
the lowering completes between them leaves out the column's layer, as one
between two vias that a track joins leaves out the track's, where their pads may
overlap ("A run meets its minimum area with the pads at its ends"). Orders on
every layer cost area (5.3 % of the StrongARM's box on SKY130) and state four
times the rows. Layered orders don't always solve faster: the SKY130 bank
lowered 14 % faster, but the StrongARM, which completed one more order and so,
one completion per lowering, lowered once more, took about 12 % longer.
*Rejected:* inferring the layers inside the lowering, which would change every
block's proofs; a client's setting for orders on every layer; two vias that face
on one layer facing on every metal they share, which is sound and saves the
StrongARM a completion, but keeps apart pads that the proof finds apart anyway
(its box gains fall from 2.3 and 5.3 % to 0.6 and 1.3 %, and the SKY130 bank's
to none); for two vias that one column joins, an order on their other layers
(where the vias face on them, the orders of the tracks that they join already
keep those apart, and the completion adds one where nothing does).

**Gaps held equal are a statement by the rows' names, `alike(gaps, why = ...)`,
which any client may state and the sign-off table lists; Stick's expansion gives
it of a diagram's symmetry statements.** Each gap is named by the row above it
and the row below it, two adjacent rows of one frame, and a statement holds two
gaps or more, each once, for a reason (`Alike`, refused otherwise by
`stated_problem` and the statements' check). The lowering reads each statement
once, into the gaps' places among its rows (`least_gaps::stated_alike`), in the
order stated, and holds each set equal in its solve and in its errors' rooms, a
gap that the layout pins holding the others as wide ("A gap between native rows
is pinned, or at least a value, ..."). Stick's expansion states one for each set
of gaps that a diagram's symmetry statements keep each other's images, frame by
frame in `gaps::together`'s order, for the reason that they do (`alike`), so a
diagram's gaps held equal are its statements as an author's would be, among its
statements (`Expanded.statements`), which its caller states, of a statement
whose correspondence pairs nodes, as a statement compares points, not rows; and
it refuses pinned images that the rows place at different widths
(`check_pinned`), comparing widths as placed, not the lengths stated. `finish`
records each with its gaps' widths as drawn, measured between the rows'
envelopes as the rows finally stand in the cell, not the statement's or the
solve's value (cell.proto's `gaps_alike`), and the sign-off table lists them in
Rules beside Symmetry, on a line of their own, "Gaps held equal" (signoff.md, "A
layout's gaps held equal have a line of the sign-off table, ..."). *Rejected:*
the gaps by their places among the rows, as an argument of the lowering's
(`alike`), as before (an argument that no request names, and an index that a
placement's other rows shift); the statement by the picture's declaration (the
lowering can't read a declaration, and no other client has one); a statement
that only `draw` makes, which the sign-off leaves out (another client may hold
gaps equal as well, and what the lowering held should be read where its result
is).

**A spacing keeps two sets of nets a whole number of each layer's least spacing
apart, which the IR carries and the lowering keeps.** A picture states orders,
not distances, and the rows engine's `Stack.spacing` counted pitches, which the
lowering doesn't keep. `spacing(a, b, times = k)` (and the graph's `Spacing`,
which a client writes) asks that, on each metal from `m2` up, every shape of a
net of one set stay at least k times that layer's least spacing from every shape
of a net of the other, edge to edge. The factor is the unit of routers'
non-default rules ("double spacing"): it means the same on every PDK and layer,
so one picture's text serves both PDKs, and it maps one to one onto the
separation proof, which works in gaps. It covers every routed shape from `m2`
up, tracks as well as columns, on one layer at a time, and not the rows' own
metal, which the lowering can't move. The IR holds it as a statement on nets:
every order between their items keeps the distance where they face on a layer,
and the proof asks it of every pair of their shapes on a layer, so that a
layout's lowering completes an order for two that no order relates, which keeps
it too; a conflict's order lines name it. As `shield` does, it names what it
keeps apart and not its images. The lowering keeps each spacing of the IR for
`finish`, which checks the drawn cell, so that the graph's (`Spacing`) is
checked as a statement's is, as pictures' are, on native rows or not. A net
isn't spaced from its own shield, which stands within room for another wire of
it: a spacing contradicts that once it asks for the room (from 3 times the least
spacing where a layer's wires are as wide as its spacing) and short of it only
narrows it, so stating both is contradictory or close to redundant. *Rejected:*
`apart`, the audit's name (the field and the rows engine said spacing); nm (one
picture serves PDKs whose rules differ, and each layer's spacing differs);
pitches (the picture's wires and pads aren't on a grid, so a distance between
centres would depend on drawn widths); room for n more wires (coarse, about
three spacings for one, and no double spacing); columns only (a picture draws
either direction on any layer, so an aggressor drawn sideways would dodge it: on
the StrongARM's picture, the clock's tracks, not its column, were nearest the
outputs on gf180mcuD); a least distance on the orders that the expansion writes
(it misses the pairs that no order names, which the proof finds, and another
client would have no statement); a distance per layer (nothing yet separates
layers); images added implicitly, as `Stack.spacing` added them (a picture's
`shield` names one net, and the correspondences carry the geometry across).
*Deferred:* one set against every other net, as a clock's non-default rule is,
and factors that aren't whole numbers.

**Where the lowering's cuts, with those drawn before the routing, make a cluster
that the PDK's decks would read as an array, with a space under the array's,
each two of its vias whose cuts can stand within the decks' reach, and each of
its vias and each group of the cuts drawn before that can stand so, keep the
array's space apart if both keep it among their own cuts, else a grid step past
the reach, a rule of the set that the one solve holds, its vias selected in the
discovery problem; the lowering never merges them into one array.** GF180MCU's
decks grow each via by 0.20 um, merge them and shrink them back, and hold a
cluster of 16 or more to V\*.2b's 0.36 um; the lowering kept two vias' cuts
apart by V\*.2a's 0.26 um alone, so a wide column's two landings on neighbouring
tap rows, each a 6 x 6 array at 0.36 um, stood 0.30 um apart, and the deck found
V2.2b between them (buck_stage's W, reproduced on the widths fixture's
NEIGHBOURS case), as four landings of 2 x 2 cuts in a square would be, which
make an array only together (SQUARE). How the decks read a cluster is the drawn
cuts' check's (`array_rule::cluster_gaps`), which reads each cut layer's cuts,
those that the lowering draws and those drawn before it, as the two decks that
Ledare runs read them together, from the descriptor (`Cut.array_reach_nm`,
`array_extent_nm`): the clusters that the decks' growing, merging and shrinking
makes, computed as that closing on the cuts' shared grid (`raster::closed`),
which joins cuts that face each other at most the reach apart, and diagonal
neighbours where other cuts' grown squares fill between them, as a stagger's
rows, but not those whose grown squares meet only at a corner, as a
checkerboard's, which both decks pass (their runs on cluster_cases.py's groups,
which cluster_gaps_check_test repeats); a cluster of `array_cuts` squared cuts
or more, at least the extent across both ways, an array, from the DRC package's
1.82 um, narrow parts kept, where the PDK's deck reads from 1.86 um and drops a
cluster with a part narrower than that, and the package's deck holds only such a
cluster's 4 x 4 cores; and every cut at most the reach from an array's, either
way, held to the array's space corner to corner, as the package's deck holds a
diagonal neighbour that the PDK's projection misses. The lowering keeps apart
all the same the cuts of a cluster's narrow parts, which neither deck reads as
an array, whether the cluster holds no 4 x 4 core or holds one beside them
(cluster_cases' THIN and CORED, MISSES): an allowance, stricter than both decks.
Where the vias stand is the solve's, so the rule selects its pairs before the
solve, in the discovery problem without the arrays' gaps, which are its result
("The lowering's input, the IR and the statements, ..."), so that pinning a
choice never changes which vias it holds. Its vertices are, on each cut layer
whose array the descriptor describes (`Cut.array_reach_nm`), each via's cuts
there, as its stated width's region or its rooms make them, a single cut read at
every room, grown to two along either axis; and each group of the cuts drawn
before the routing there, a child's, a passive row's, an earlier lowering's,
those of one row's and one frame's that stand at most the reach apart either
way, transitively, as the decks join them (`groups`), at its place, moving with
them, a vertex as a via is, but that the rule holds no two groups apart, as the
lowering places neither, and that a group is an array only where its own cuts
make one as the decks count them (`read`), not by its rows and columns, as a
via's grid is: four cuts on a diagonal stand in four rows and four columns. Two
vias can stand within the reach where no difference of the problem proves the
boxes of their cuts more than the reach apart on one side, a grid step past it
(`b.x0 ≥ a.x1 + reach + grid`, or the like on another side), as the decks join
two cuts that stand at most the reach apart across x and across y. The rule
holds apart, at their gap, each two vias of these: a via whose own cuts are an
array, `array_cuts` by `array_cuts` or more, and every via that can stand within
the reach of it; and two vias whose cuts a width makes a block of two by two or
more and which can stand within the reach of each other, where the blocks that
can, transitively, make a component of `array_cuts` squared cuts or more, the
extent across left unread, which is conservative: the component says whether its
pairs are held, and only its pairs that can stand within the reach are, never
two that it joins through others. A via of one row or column of cuts, a room's
or one cut, joins no component, and an array that only such vias would make
together, a field or a stagger of single cuts, is outside the rule's input: no
layout draws one, and the final check refuses one, naming its vias, for the
block to part them by its routing. Each two vias that the rule holds keep their
gap, the array's space where both keep it among their own cuts, else a grid step
past the reach, by the room that the solve takes for each, which the orders and
the separation proof keep, a gap that needs an order the graph doesn't give
failing the proof for `draw` to complete it; the selection holds in the decide
and the draw passes. A via that the rule holds apart from a group of cuts drawn
before keeps its gap from every cut drawn before on that layer that the group's
placed objects hold, "existing geometry" for those that none does
(`Clusters.before`): the objects keep their names across the passes, where the
rows placed again between a decide pass and its draw pass move the cuts, so the
rule names the objects, not the cuts, an allowance stricter than the decks where
an object holds other cuts that make no array with the via. The proof, the order
completion's candidates and a via's larger ways keep that gap from the cuts, and
an order between the via and such an object keeps it from the object's extent,
as they keep two vias' gap. After the solve, the drawn cuts' check reads every
cut on those layers, the lowering's and those drawn before it, as the decks read
them (the closing above), and refuses, as the lowering's fault, naming the vias
and the groups of those drawn before, a cluster that the decks would read as an
array under its space in which two vias' cuts, or a via's and a group's, stand
nearer than the gap that the rule asks of them, the array's space corner to
corner, or within the reach across both axes where the gap is past it; it never
solves again: in step 5's code no layout has one. The cuts drawn before count in
the rule as in the check, as the decks read them with the lowering's: a via kept
from an array drawn before by its pads' space alone stands within the decks'
reach under the array's space, as the lowering's case of one would
(routing/lowering/cases/no_rows.rs's `arrays_before`), 0.35 um from the array
where the decks ask 0.36 um (commit f1211b3e2 measures how near the layouts'
cuts stand to those drawn before). The soundness test reads each lowering's cuts
as the two decks read them together, narrow parts and cores as they do
(`unspaced_arrays`, `Cut.array_narrow_nm`), not as the rule's stricter reading,
which would call cuts that both decks pass an error ("The separation proof holds
whatever the solve prefers, ..."). The rule holds 3 pairs of vias on the buck
stage on gf180mcuD and none on the Miller OTA, the folded cascode or the power
switch, nor on sky130A, whose descriptor describes no array: the discovery
problem holds the graph's own orders, a diagram's among them, which prove most
pairs farther apart than the reach. The rule moves no cell: the buck stage, the
folded cascode and the power switch draw as on main, and the widths fixtures,
NEIGHBOURS and SQUARE among them, which main solved again, and the Miller OTA's
cell moves by its frames alone. Step 5's probe, which selected in the single-cut
pass before the graph's orders, held 470, 139, 84 and 3 pairs. Before step 5,
the lowering solved again with the gaps that the drawn cuts asked, until none
asked more, which only the widths fixtures NEIGHBOURS and SQUARE on gf180mcuD
did, once each. Whether cuts of different vias form an array is no open choice
but the rule of the set that this entry's title states, which the contract
writes down ("The lowering's input, the IR and the statements, ..."): two vias
that each keep the array's space among their own cuts may stand at that space,
one array at its space, which the decks accept, so the rule doesn't prevent an
array; it never repacks separate vias' cuts into one, and parts any other two
past the reach. No statement changes it, as no block has needed separate vias
repacked into one array, and a choice there would add a disjunction for every
pair of nearby vias. A lowering without such a cluster solved once before step
5; when this was built, the reading took 0.02 s on gf180mcuD's folded cascode,
whose lowering then took 176 s. The descriptor gives no reach for contacts, as
the lowering draws none and the rows keep their contacts apart by their own
figure (rows.md, "A tap row draws as many rows of contacts as it states, ...").
No golden of a block or a size variant moved; the widths golden gained the two
cases. *Rejected:* respacing the vias' cuts into one array (a via's cuts would
depend on neighbours that the solve places after it draws them, and arrays of
fewer than 4 x 4 would lose cuts to keep a space that alone they don't need);
the array's space between any two vias that could count an array both ways
(pairs alone missed four small vias that make one together, and held a 4 x 3
array and a cut, which no deck selects, a pitch apart); a cut and the array's
space as the reach, Ledare's conservative figure, as the rows' for contacts
(joined cuts 0.40 to 0.62 um apart, which no deck joins); clusters of the cuts
at most the reach apart either way (joined the crossings fixture's latches'
chains of two cuts' vias, which meet only at corners and which both decks pass,
and drew them 0.52 to 0.62 um wider); clusters of facing cuts alone (missed a
stagger, which the PDK's deck reads as an array); the PDK's selector alone
(drops the clusters with narrow parts, whose 4 x 4 cores the package's deck
holds); solving again with the gaps that the drawn cuts ask, as before step 5 (a
loop that decides by failing, whose result follows its search); every via of a
layer selected by the vias that can stand within reach of each other,
transitively, a component's cuts counted (a first form of step 5's probe: the
folded cascode on gf180mcuD could then not hold, its single-cut via2s on one
column held at the array's space); an exact disjunction for each pair (whether a
cluster is an array is its count's, no pair's); a selection read with the rooms
and gaps that statements give (a pin would change which vias the rule holds);
the cuts drawn before the routing counted in the final check alone, asking
nothing (the solve may stand a via within the reach of an array drawn before,
under its space, which the decks flag and the check passed, as above); each cut
drawn before a vertex of its own (an array drawn before would be a field of
single cuts, which the rule leaves out); all those on a layer one vertex (a via
near two of them in a row would be held as if near an array); the rule naming
the cuts drawn before by their rectangles (a draw pass whose rows the decide
pass placed again finds them elsewhere); the cut's space from every cut drawn
before raised to the array's (stricter than the decks where no array stands, and
the proof would ask it of every such pair, most of which only a chain of
differences proves apart, the more by the larger gap).

**A width is a statement on nets, `width(nets, nm)`, which the lowering draws
exactly, with arrays of cuts where wide wires meet; `layers=` limits it to the
metals that it names.** A designer sizes a path that carries current, so a
layout states a width of nets beside its other techniques (the graph's `Width`),
rather than of a layer for every net: their routed wires from `m2` up are that
wide, `m1`'s, in the contacts' lanes, their least. The width is an exact nm,
from the block's parameters, and the lowering never chooses one; a via that no
stated width meets has no array, as before widths, so a width changes no other
via (a contact's via is the next entry's). A net's images under the layout's
symmetry are stated as wide, and `finish` checks the drawn cell. How the
lowering draws it is lowering.md's ("Wire widths").

With `layers` (decided on commit c6f0367c9; the pads by the user's decision of
2026-10-30, on commit 2b321a94c), `width(nets, nm, layers = [...])` sizes the
nets' wires on those metals, each from `m2` up, and leaves their other metals at
their least, a via's pad there included, which stays one cut's, as do the cuts
beside it: the Miller OTA's `out` on gf180mcuD carries the second stage's 0.377
mA on its `m2` drain tracks and `m3` strap, whose landings need 0.9 µm both ways
for 2 x 2 cuts of `via2`, but runs onto the capacitor's bottom-plate terminal on
`m5`, within the plate's 0.44 µm window, which a whole-net width would widen
past, as the lowering refuses. One statement still sizes a net, on the layers
that it names. A layer that it names may hold a net's vias' pads alone, as a
landing's `m2` below a column on `m3`: the lowering sizes such a pad as the
array that the sized wires meeting it hold, as it does without `layers=`, and
leaves one that no sized wire meets one cut's. So a column that carries nothing
stands at its least on a metal that the width leaves out, while the net's sized
column keeps its landing's arrays: the power switch's W, which joins the tap
rows beyond its rows' gates, stands on `m4` at its least under
`width(["vdd", "vvdd"], 1500, layers = ["m2", "m3"])`, which until then refused
`m2`, where `vdd` has only pads, so that W was 1.5 µm wide for no current and
its cells 23 and 20 µm² larger on sky130A and gf180mcuD (commit 2b321a94c's
description and the switch's README give the figures; blocks.md, "Where one
construction draws a block on both PDKs, its tap rows go on both, ..."). `m1`, a
cut, a layer that isn't the PDK's metal, an empty collection, which would read
as the default, and an image stated on other layers are refused, naming the
statement, its nets and the layer, not ignored. As a layer on which one lowering
draws no segment of a net may be another lowering's, `finish`, not the front
end, refuses a named layer on which the cell has no metal of a net, neither a
wire nor a pad, and a net with no wire on any named layer, whose pads no sized
wire meets, which the width sizes nothing of. It names nets and layers, no place
in the routing, so no edit of the routing changes what it sizes.

A wire that carries less than its width is for is drawn on a layer that the
width leaves out, where the routing can stand it there: the Miller OTA's lane to
CC is `m4`, which saved more on gf180mcuD than a width per region would have. A
width per region, weighed on commit b69545f62, isn't built: with arrays over the
overlap of a wide column and a narrower track, which it would need there, it
would save a further 11 µm² on that block alone, and nothing on the other blocks
that state a width (commit b69545f62's description gives the figures block by
block, measured in scratch code on the drawn cells with each wire's current from
the electromigration check). A width per column would save the power switch
about 7 µm² of sky130A's cell beyond what this saves, W at its least on `m3`,
estimated from the 0.22 µm of the cell's height that its landings' pads on `m3`
set where W is on `m4` (commit 2b321a94c's description). Neither pays for its
code, as no block would gain from them but by those 11 µm² on one and about 7
µm² on another.

A segment's own width (`Segment.width`), a Stick column's or strap's, sizes that
wire alone, so that one strap may be wider than its net's tracks; on a metal
that a net's `width` sizes, the two agree, as the lowering refuses a segment
whose own width differs (widths.rs). *Rejected:* a width per layer, in `parse`
or `draw`, which the audit proposed (gap 10: it widens every net's wires on the
layer, costing every channel room and coupling for nets that carry nothing); a
mark per run in the text (a cell has no room for a number, columns aren't to
scale, and an image would need it twice); a multiple of the least width (`m3`'s
least is twice `m2`'s on sky130A, and a current needs an absolute width); a
width derived from a current and the PDK's electromigration limits (the lowering
would choose a size that is the block's to state; the electromigration test
holds the stated width to the limits instead, signoff.md, "A layout's wires and
cuts are held to the PDK's electromigration limits ..."); "at least" a width
(the lowering would choose); arrays wherever a via's pads have room, without a
stated width (every layout would change, and the routing wouldn't say it; a
via's second cut, which the lowering makes room for, is the next entry's); for
`layers=`, a width over a region of the layout (its edges would cut runs, and
moving a column across one would change what it sizes, which the edit tools,
which don't read statements, can't refuse); a width within a frame (the Miller
OTA's lane stands in a gap between frames, and its feed crosses the second
stage's edge); a width per column or row, and arrays over the overlap of a wide
column and a narrower track, for a further 11 µm² less on one block (a
statement's scopes, several statements per net, `finish` checking the sized
wires rather than the net, and their tests, about 600 to 900 lines), and for
about 7 µm² of the power switch's; a named layer refused where a net has only
pads there, as until commit 2b321a94c (the power switch's W 1.5 µm wide for no
current, 23 and 20 µm² of its cells); `finish` refusing nothing that the front
end takes (a layer mistyped, `m5` for `m4`, would be ignored); no width on such
a net, its current split over several least-width columns spread along its
tracks (no framework change and no taller channels, but where the lowering puts
each column, and so each one-cut landing's share, is the solve's tie-break, so
the margins would be fragile); a via's pad on a layer that the width leaves out
as wide as the wires either side of it (the net would widen where it is stated
to stay narrow).

**The lowering makes room for a second cut at every via that would make a
connection by one, but on the nets that the block states keep single cuts and at
the vias that it names, and keeps one cut only where its solve finds no room;
and it draws as many cuts as fit where a via's shapes hold more, within the pin
that holds the via where one does, placed by the redundant cuts' check's rule
and by no order of the graph's, the vias that a correspondence pairs as many as
each of them keeps.** The redundant cuts hold every connection to two cuts
(signoff.md, "The redundant cuts hold every connection to two cuts ..."), and
the lowering makes room for the second by default, so that a single via is a
choice that a block states (`single_cuts`, lowering.md, "Single cuts"), never
what the routing left. Its single-cut pass solves the graph first with every via
at one cut's room, proving nothing of what it would draw ("A clearance proof is
sought only where ..."), which finds the vias whose cut a connection has alone
(`cut_connections.connections`, as the check reads one), but on the nets stated
whole and at the vias that a statement names (`at`, `stated_vias`): it refuses a
name of its graph's that isn't a via, a via that isn't on the statement's nets,
and one whose mirror image among those vias, by the groups of "A via's group
follows from the IR by a fixed rule, ...", isn't named too, and records the cuts
that the named vias draw, by their owner, for the check (`Cell.named_cuts`),
`finish` refusing a name that no lowering that drew found. The single-cut pass
reads the discovery problem's bounds ("The lowering's input, the IR and the
statements, ..."), every gap at least the least that placement gives it with no
statement, with the rules between frames' shapes, and no statement of a gap: so
which vias are choices is the IR's and the statements' that change the problem
(`single_cuts`), never a gap statement's, as the pins' guarantee asks. Each such
via is then a choice of the one solve, with its group: room for two cuts side by
side along x, along y, or one cut's (`via_choices::cut_choices`), each option's
pads sized for it at every cut of the via's stack that a connection has alone
(`via_rows::two_cuts`), so that the solve keeps each option's pads apart from
everything as it keeps any pad, and takes the fewest connections by one cut
first ("The lowering's objective is lexicographic: ..."). An option whose pads a
native pin's window or the native metal in an access's lane can't hold is out
before the solve, and a choice whose every option is out is an error naming what
rules each out, never a room without its bounds. A via of two cuts that lands on
a rail stands at the rail's middle across it, as its one cut's pad, which filled
the rail, did, so that images that no correspondence pairs stand alike.
`cut_choices("heuristic")` narrows each group by the heuristic's rule ("The
lowering's objective is lexicographic: ...", the line ends);
`two_cuts(at, along=...)` states a room. The connections by one cut that the
solve counted must be the drawn layout's (`check_single_cuts`). The cuts drawn
where a via's shapes hold more stand within the shapes of its net that its one
cut lands on, and at a pin whose metal holds the via, a passive row's or a
cell's terminal or a row of cells' rail pin (`Rows::within`), within that pin's
window as the rows moved it alone, every cut and its enclosure by the pin's
layer, where that layer is one of the first cut's conductors, the via's bottom
or the metal right above the cut, the other conductor as at any via
(`cuts::pin_windows`): a child's metal of the net beside its pin is the child's,
and the solve held the via's pad within the pin (stick_format.md, "Rows of
cells"); where two don't fit there, the solved cut stays. A stacked via whose
pin stands above its first cut's conductors fills that cut freely. `placing`'s
gf180mcuD g landings drew two cuts on the child's own m3 beside its pin, none
over it, where its m4 track ran on past the pin, until the fill kept within it
(commit a9eb436f8). *Rejected:* the fill on the net's whole metal at a pin
(above); the pin's window only for a cell's pins (a passive row's terminal holds
the via's pad as a cell's pin does, and its metal is its window already); the
window on the via's bottom whatever the pin's layer (an m1 to m3 via at an m3
terminal lost the via1 cuts that its m1 and m2 held, and a pin above the cut
read the enclosure below it: the re-check of commit a9eb436f8).

**The lowering keeps the room of the end pad that the PDK's guideline asks at
each of its vias' cuts, on the metals above the PDK's first, unless the block
states `no_end_pads`, and draws none: G13 draws the pad; and the room holds a
via stacked on its via at one point to the same axis there.** Safe and
guideline-following by default, with an option to preserve area (the user's
words, 2026-11-19). Where the descriptor names a metal of a via's stack for the
end-pad guideline (`end_pad_layers`, DMF.5 on gf180mcuD), each pad that the
lowering draws there has a room, the box of the pad and of every pad that G13
can ask at the via's cuts, by G13's own reading of the guideline, one definition
in Rust that G13 calls (the crate `end_pads`, through the finish's
`relaxed_fill`) and the room calls (`via_rows::end_room`): the end of a line at
most twice the cut's width, its span 500 nm past the cut on one side alone,
through the cut's centre, its pad that span across the line and the cut along
it, each grown by the cut's end enclosure (`Tech::end_pad_reach`). The room
reads it on the via's pads, the wires that the IR says leave the via, from its
point on as the lowering draws them (half their width past it), as drawn and as
G13 widens a least-wide one, and, at the far station of a side where a wire
leaves, every metal that the routing the wire leads to may stand there wherever
the solve sets it (`Leaving.far`, `open`; `graph_footprints::reached`): each
subset of the spans about the line of the pads of the vias along its line, in
every way and option of their cuts, and of the wires at its points, and, where a
wire turns off the line or native metal (a pin's, a rail's, a track's) stands
there, a span from the line as far as the reading pads, twice the cut's width
from the lower of the cut's centre and the narrowest drawn wire's edge, as every
metal through the cut's centre at the station holds the line and with it that
edge, the lowering drawing a wire past its ends by half its width. So a run's
end is one, and the far cut of two along a pad that no wire leaves, which G13
reads as a line of its own; a run through a via, or a wide one, none; and a
run's end whose wire turns off 630 nm on, which G13 pads as far as the turn's
span reaches, its room on gf180mcuD's m2 reaching 0.455 um from the line on the
turn's side rather than the run's 0.23 um: before the room read the far station,
a wall of another net 0.54 um from such a line held its room and took G13's pad.
Metal of the net's that no wire of the via leads to, a loop of its routing back
to a station or a shape drawn before the routing, isn't read; nor are two vias
of one line nearer than their cuts' space. The room is that box grown on every
side by what G13's width pass, which runs before it reads the pads, widens each
edge of a least-wide line, half the relaxed width's increase rounded up to the
grid (`Tech::end_room_growth`: 15 nm on m2 to m4, 25 nm on m5), so that a line
of another net that it widens toward the pad leaves the pad its space: without
it, the current DAC's diagram kept 25 of its 27 pads at via2 blocked, each by a
neighbouring column widened 15 nm into the pad's space. It is known before the
solve, from the IR and each option's pads, once every via's pads are known. The
decide pass reads it, and its decision carries each via's at the option that the
solve took, which the draw pass holds rather than reading it again
(`DecidedBounds.rooms`), as its choices, one option each, would read the routing
that a wire leads to at that option alone: so read, the folded cascode's room on
m2 at the via of `inp_pin@t_inn_inp_quad2` reached 230 nm below its point where
every option's reached 325 nm or more, and an order kept a wire 95 nm nearer
than the decide pass's model held it (proposals/done/lowering_objective.md, step
2). A room is a footprint of the via's own, of its net and joins, which the
solve keeps apart from other nets' shapes and rooms as it keeps any pad, at the
drawn space, a spacing's distance, or the least where `least_spaces` covers the
two: in the orders' differences, the completion's candidates, a choice via's at
the bound of its options' rooms, so that an order keeps whichever the solve
takes, the keep-off of matched gates and of the same metal, as routing metal,
the cell's edges where a boundary reaches them, the room less its growth, so
that the pad stays inside the box, and the proof, so that a room that no
relation can keep fails, saying so; and from a MIM capacitor's bottom plate as
its decks grow it, of its own net too, at the capacitor's space ("The proof
holds a MIM capacitor's bottom plate as its decks grow it ..."). Where no
boundary reaches a side, the cell's box that G13 reads holds the room less its
growth (the drawing's reserved pads, draw/applied.rs's `reserved_pads`): the
lowering reserved it as it reserves its pads, and G13's pad then grows the box
no further than the room, where without it G13 left the pads of a lone run's
ends out for the cell's boundary. An order against a placed object keeps a room
off the object's box, whose nets it doesn't know, as it keeps a pad. But from a
shape drawn before the routing that no placed object holds, which no order names
("Every layout completes its orders in the lowering's solve, ..."), a room is
kept only as far as the solve happens to stand the two apart: a lack there would
refuse a layout over a pad that G13 merely leaves out, which no statement but
`no_end_pads` could answer. Not from a part of a MIM capacitor's bottom plate as
its decks grow it, held or not: the proof holds the room the capacitor's space
from it, of its own net too, and refuses a room that no order keeps there ("The
proof holds a MIM capacitor's bottom plate as its decks grow it ..."), as G13's
pad in it would break MIMTM.1, not merely be left out. A shield and the net that
it shields keep none from each other (`Asked::room_kept`): `shield` holds the
shield's columns as near the net's as the rules let, which a room would push
apart. No fill, cut or drawing reads a room; the drawing reports it
(`Drawn.end_rooms`). A choice via's rooms are its options', with edges of the
solve's own where they differ (`$room.<via>.<layer>.<edge>`), as its pads' are
(`via_rows::choice_footprints`): no variable or kind of constraint of its own.

The room holds the via stacked on its via to its own axis
(proposals/done/lowering_objective.md, question 7 and step 8). The IR stands two
vias at one point (`graph_footprints::stack_point`) where both stand at one pin
or junction, or where one lands on the track of the other alone (`Via.on`, both
its ends that via, `Track.run` None); a chain of such landings, each on the one
below, stands at its first via's point; and a landing on a track of several
vias, which stands wherever the solve sets it between the track's ends, has a
point of its own, which a landing on its track alone shares. Of two such vias of
one net, the one's top the other's bottom, where either keeps its room on that
metal and each is a choice of the solve at its cut next to it, the solve takes
no pick of the lower's two cuts along x with the upper's along y, nor y with x
(`graph_footprints::crossed_stacks`, rows of barred picks, `OptionRows.barred`,
as native metal bars a pick): their pads would cross on the metal, where G13
pads the ends of neither line, for a same-net corner neck or the room that two
of its pads want. One cut either side stays an option, and two vias of one
choice take their cuts alike already. A cross that the statements give is
refused, naming the `no_end_pads` that would release it, every via's that keeps
a room there (`graph_rows::releasing`); `no_end_pads` releases it as it releases
the rooms, a landing keeping none on its track's metal, so that a statement of
the landing's alone leaves its via's room holding it. No level of the objective
reads it. Commit f6c15779c found the first reading, a landing's point one link
down and none on a track of several vias, missed a chain of three landings,
whose four m3 ends G13 then left padless, and a stack on a collector's landing;
no block layout has either, so the reading moved none. Measured on main at
5968a7e91 (commit f6c15779c): the gf180mcuD layouts drew 36 such stacks crossed,
all on m2, each an access's via1 two cuts along its escape under the via2 of a
column that lands on the access's track of one contact, along the track, as the
line ends' level keeps each, 94 of their cut ends padless; held, the 15 layouts
that had them draw none, each cell as small or smaller, to 7.5 % less (the
current mirror's), the gf180mcuD layouts' padless ends from 528 to 474, the 15's
DMF.5 findings from 204 to 182, and no other layout moved. Where the stacks now
stand along one axis, G13 still leaves some of their ends padless for other
reasons, which the deck reads: the current DAC's 8 on m2, where G13 widens xc's
track 30 nm toward the room on one side alone, past the room's growth of 15 nm
(below), its "Route end pads" from OK to Not OK, its DMF.5 findings from 0 to 8,
which the user accepted on 2026-11-22; at its crosses before, G13 had padded the
16 via1 ends through the pads of the via2s stacked on them, which the pass's
outcomes there, kept from its first reading, didn't say, so the OK hid nothing
(signoff.md, "G13's check reads the finished cell ..."); the low-offset OTA's 8
on m3, its findings from 14 to 22, an objective's trade-off (the later stages);
others on m1, which keeps no room.

`no_end_pads(nets, layers, why)`, which G13 reads, releases the room of its nets
on its metals, a paired net's covering its image, as the statements' check
holds; with `at`, the routing's vias that it names, by their names, as
`single_cuts` names them, it releases theirs alone, and G13 leaves out only the
pads at the cuts that those vias drew, which the lowering records
(`Cell.named_cuts`), and so does the sign-off's count of the cuts that it
excepts, the cell keeping `at` through its library (`RelaxationStatement.at`): a
name that isn't a via is refused, a via named without its mirror images too, and
a mirror group whose vias the statements, those without `at` among them, release
on unalike metals (`via_choices::end_pad_vias`), as G13 pads mirror images alike
or not at all and would spread the one's release to the other's pads; `finish`
refuses a name that no lowering found; the renaming tools rename them with
`single_cuts`' and `two_cuts`' (`routing/renaming.py`). A relation that keeps a
room says so and names the statement that would release it, its via included
(`graph_rows::end_room_words`), as the relaxed space's words name
`least_spaces`. A stick diagram states it by nets and layers, or names its vias
by the labels of the joins that make them ("A stick diagram's `no_end_pads`
names the vias that it releases by the labels of joins, ..."). m1 keeps none: a
uniform drawn space on m1 failed 22 of the 30 gf180mcuD layouts, as the routed
escapes can't keep it from the native rows' m1, and every pad that the probe
found left out stood on m2 or above. On a PDK whose descriptor names no metal
for end pads, as sky130A's, no room is kept, and nothing that it draws changes:
no sky130A golden moved.

Measured on gf180mcuD's 30 layouts (commit f52b666f5, 2026-11-20): the cut ends
left without the pad that G13 asks went from 690 to 450, DMF.5's findings from
797 to 574, 16 ends released by statements at their vias where G13 asks a pad;
the current DAC's, drawn from its stick diagram, from 60 to 16 and 44 to 0, its
sign-off's "Route end pads" from Not OK to OK, its 16 the pass's outcomes at the
crossed via stacks below, of ends that the via2s' pads there padded; the cells
0.1 % to 13.8 % larger, the StrongARM's four tracks' past its limit, which its
requirements raise; no connection took one cut for a room, every layout's
connections by one cut 0. Reading the metal at G13's far stations made the
rooms, and with them the cells, larger than the run's own reading did, by up to
6.6 % (the preamplifier's; the StrongARM's 3.5 and 3.7 %, the low-offset OTA's
3.8 %), the counts of padless ends and findings as they were but the double
tail's, two fewer of each, and the Miller OTA's, two more ends and six more
findings. The mirror bank keeps 20 of its 111 ends padless that rooms would pad,
at ibias's via2 between its vss shields, which stand nearer than a room keeps.
Four layouts state `no_end_pads` at the vias where no room fits, or where
another guideline or a check wins over the pad: the StrongARM's two (the m3
lines between its inputs' pins, which the parameters stand 1.18 um apart; and
the ends of M1's and M10's drain collectors over the tail's collector, whose
second cuts need their rooms with the pair at the least from its tap row, its
sources within 0.39 um of it), the folded cascode (its two collectors' facing
ends) and the low-offset OTA (x's and out's m3 columns between its pair's gates;
and the six ends of the collectors stacked over its upper pair row, whose rooms
stood its pair's rows past the 5 um that its matching allows, the user's
decision that matching wins there). Later stages, each of its own: an access's
via1 across a collector's track of several contacts, whose own line crosses the
via1's pad on m2 wherever the via2 of a column that lands beside it stands (the
folded cascode's 16 crosses and the mirror bank's 4 on m2 that the crossed
stacks' probe found, no stacks; the mirror bank's other 2, on m3, are a
landing's via2 under a column's via3 that the solve stands 5 nm and 55 nm off
it), as the line ends' level reads an access's landing's line by its escape, on
m1; the conflict of two rooms of one net, which the solve doesn't model: the
low-offset OTA's stacks at its inputs' gates, along x, stand two via2s of a net
515 nm apart on m3, whose four pads each want the room between them, so G13
draws none of the 8; held along y, its stacks leave none padless, its cell
37,755 nm tall as before rather than 37,385, for 3.7 um more wire, at the same
connections by one cut and line ends, so the objective rightly takes x where
nothing tells it of the conflict (commit f6c15779c measured it); and room for
G13's relaxed widths and enclosures themselves, beyond what the end pads need.
The user's follow-up of 2026-11-22 to the current DAC's "Route end pads" Not OK,
whether to adjust or fix the sign-off's rating of a cross's ends, is settled:
the rating reads the deck's findings alone, and the pass's padless ends that the
deck doesn't find fail the DRC test (signoff.md, "G13's check reads the finished
cell ..."). *Rejected:* an opt-in technique (the guideline would hold only where
a block asks for it, where the PDK asks for it everywhere); a term of the
objective alone (the rows' span ranked before it, so the solve took the room
whenever it shortened the rows, as the stick diagrams' ports showed, and the
lengths' level, which replaced it, trades the room for K nm of wire a nm); a
second lowering after G13 measured the pads (decides by failing and solving
again, "The lowering decides every open choice inside one solve, ..."); G13
moving metal to make room (layout_library.md, "A finished cell draws G13's ...":
no route, pin or child moves after routing); a uniform drawn space on the
end-pad metals (it keeps room at every edge of every shape, and on m1 it failed
22 of the 30 layouts); a spacing per diagram (a statement for what the PDK asks
by default, which every diagram would repeat); the room grown by the whole of
the width's increase, 30 nm, as G13 may widen a line on one side alone (the
folded cascode's m3 columns and the preamp's could keep no room then);
`no_end_pads` by nets and layers alone (the folded cascode's two facing ends
released 114, its DMF.5 findings rising from 110 to 174); for the crossed
stacks, a term of the objective (a pad that G13 can't draw is the guideline's
matter, which a constraint holds by default and a statement releases, the user's
decision of 2026-11-20), the two vias of a stack in one group (they would take
one cut alike too, where the cross alone asks them apart), and a bar of any two
vias whose pads the drawing may overlap (where they stand is the solve's, so the
bar would rest on a drawing; the IR's stacks are the crosses that the study
counted).

**A pad's side is stated by `side`, which holds a via's pads on a layer apart
from a shape of an item's, on its side, by the space that the solve's choice of
that side keeps, in place of the choice; it names an item's shape drawn before
the routing by its place among the item's, row by row and then by their
rectangles, and holds a routed item's every shape; the decide pass's solve
chooses the side, of those that its discovery problem leaves the pad, its tie
after the gaps', its decision carries it and the draw pass holds it, choosing
none; a drawing reports only the sides that the solve chose among two or more,
each by its via, its layer, its item and that place.** A room of two cuts makes
a via's pad larger, and where it brings the pad near a shape that no relation
proves it apart from, the decide pass's solve chooses the side of the shape that
the pad stands on (sides.rs's `NearPair`), with the rooms, the orders and the
gaps, its tie after theirs ("The lowering's objective is lexicographic: ...",
the graph's order), and its decision carries it (`SideDecided`), which the draw
pass holds as it holds a statement of the side: a discrete choice that the
contract lets a block state ("The lowering's input, the IR and the statements,
..."). `side(via, other, relation, layer = ..., shape = ...)` names the via, the
pads' layer, the item that owns the shape, a node or a segment of the graph's, a
straight run of several segments by its first, which owns the run's one
footprint, a native object for the shapes drawn before the routing that it
holds, or "existing geometry" for those that none holds, the shape, and the
side, the via `relation` the item.

The pads near are found in the decide pass's discovery problem, as the orders'
candidates are, with every via's pads at all its rooms, whatever statements give
them, before the bounds that statements give, of gaps and of sides, and before
the choices' rows, a stated room's among them, each with the sides that the
differences there leave it, a binary each (`sides::opened`); a statement bars
options in the solve alone: a stated room its room's other ways, its via keeping
its pads' choices of sides, and a stated side the binaries of the pairs of its
key, which it holds in place of the choice. So the solve has the same choices of
sides whatever is stated, and a choice stated as it took it changes no side. The
draw pass finds its pads near again, on the rows as placed and with every stated
and decided side held, only to refuse, as a fault of the lowering's model, one
that its chosen way brings near a shape that no side holds it apart from: the
decide pass's discovery problem holds every row of the draw pass's model, a
guard ring's pieces among them as placing the rows again draws them, each from
its row's bottom to the next row's, its top moving with that row (`Rows.edges`,
placing.rs's `moving`). A piece moved rigidly with its own row left open between
its top and the next piece what the placement fills, where a via beside the
ring's column, as the lowering spread the ring's rows, stood its pads, and the
drawing request refused the decision (stick/cases/rings_opening_test.py;
proposals/done/lowering_objective.md, step 5).

The choice is a shape's, not an item's: an object, or the existing geometry, can
hold several shapes on a layer, and a pad between two of them stands above one
and below the other, two choices whose sides no statement of the item holds. So
`shape` names one of the shapes drawn before the routing that the item holds on
the layer and on the layers that the rules keep a space from it, by its place
among them, from 0, row by row: by the native row that draws each
(`Rows.owners`), the request's rows in their order, frame by frame and each
frame's from the top, and then the shapes that no row draws; and among one
row's, or among those that none draws, by their rectangles' left edges, then
their bottom and right edges and their layers, and shapes alike in all of those
in the order in which the request lists them (assembly.rs's `held_shapes`). No
offsets of the rows and the frames change that order, so that the first request,
the drawing request with its rows placed again, the builds of a room and a
layout that states the side back with its gaps pinned give each shape one place,
which the report gives and the statement reads. A row's own shapes, its
devices', taps' and rails', move as one, up with the row and across with its
frame. What the rows' placement draws again as it moves the rows apart and gives
a row is a guard ring's (rows/native.rs's `placed_rings`): on each conductor
layer, one piece of each of its columns for each row that it passes, at the
column's left and right edges and from the row's bottom (in its bottom tap row,
the ring's), whose top alone stretches to the next row's bottom, which the order
leaves out, and which the placement lists in the same order wherever the rows
stand; and its contacts, whose count grows with the columns, on the contact and
mcon layers, which no via's pads keep a space from: a via joins metals, as the
lowering refuses another, its pads stand on them and on the cuts between them,
and neither PDK keeps a space between those and another layer. The shapes that
no row draws stand where the request places them, but for the wells, the
implants and a guard ring's taps, which the placement draws again, on layers
that no via's pads keep a space from either. It may be left out where the item
holds one shape there; it is refused where the item holds several and it is left
out, or past the last. A routed item's shapes on a layer, a node's or a run's
footprint or a via's cuts, are the solve's, which no order before the solve
names: a side holds the pads apart from each of them, and a place of one is
refused.

The lowering of the graph that holds the via holds each of the via's pads on the
layer apart from the shape, or each of the routed item's, on that side, by the
space that the choice keeps between the two (`sides::gap`: the rules' space, a
wide metal's by the shape's width, a statement of spacing's, the arrays' gap),
whether or not the via's room brings a pad near, as a statement holds what it
says, so that no pass is left a side of those pads to choose. It holds it after
the discovery, as every bound that a statement of a choice gives: in the decide
and the draw passes, which choose the rooms, and in the builds that find the
room that a failure needs and that a request needs (`room_of`, `needed_room`),
so that the room that they give holds the side too, and not in the single-cut
pass, whose drawing gives the choices (`via_choices::room_targets`), nor in the
discovery's drawing, which no statement of a choice changes. It refuses, in the
statement's words, a via that is another node than a via, a side of the same
via, layer, item and shape stated otherwise, an item that is no node, segment or
native object of the routing nor "existing geometry", a segment of a straight
run of several but its first, a place of a routed item's shape, a via with no
pad on the layer, an item with no shape there nor on a layer that the rules keep
a space from it, and a shape's place left out or past the last as above; a
contradiction is the solve's conflict, whose row names the statement as its
reason. A block states it before the lowering that draws the via, as it states
the via's room, and `finish` refuses one whose via no lowering's graph held.

A drawing reports a side (`SideTaken`) only where the decide pass's solve chose
it among two sides or more that the discovery problem left a pad of its key,
each key once, the via, the layer, the item and, of several shapes drawn before
the routing that the item holds there, the shape's place, with the first side of
the four that every pad of the via on the layer stands on of the key's shapes at
the decide pass's point, so that the statement holds what the solve decided,
which the drawing holds. A key's several pads are a via's two cuts on a cut
layer, where a pass holds its room at one way, and a routed item's several
shapes another via's cuts, or its shapes on the layers that the rules keep a
space from the pads': two cuts stand a cut's space apart, less than a shape's
width and two spaces, so that no shape stands between them, and two cuts in a
line stand on one side of one shape, and of two cuts in a line, in common; where
an item's shapes on several layers would leave no side in common, the report
gives the side that the solve held of the key's first pad and shape. Stated back
with the rooms, the orders and the gaps, every reported side by `side` draws the
same cell on each of the 70 cases of Ledare's picture fixtures, two PDKs each,
and on each block layout that framework_tests' derived_gaps_test draws, and no
side is reported again; the reported keys are those of every case's open sides,
none left out, nor two of one key at odds. The decide pass's discovery problem,
its rows free and its orders open, leaves more pads two sides or more than the
draw pass's model, on the rows as placed with the decided orders stated, did:
the fixtures report 1,831 sides in 48 of the cases where the draw pass reported
62 in 16, and the 45 block layouts that lower 1,531 in 25 where it reported 77
in 9, each a choice of the decide pass's solve, at the same levels of the
objective in every case and layout.

Pinned equals derived for the sides since step 3 of
proposals/done/lowering_objective.md. Before it, the decide pass chose a side
with the rooms, the orders and the gaps and didn't keep it, the draw pass chose
again and reported its own, and a stated side held in both, so that pinning the
draw pass's could change the decide pass's decision: the folded cascode's six
`above` sides of `ibias`'s diode vias over the `fc3` track drew another cell
pinned, each alone, which framework_tests' derived_gaps_test excepted
(`UNREPRODUCED_SIDES`) until the draw pass held the bounds that the decide pass
read ("The lowering is a pure function ..."), and the block held those pads
above the track's wires by two orders (decisions/blocks.md, "The folded cascode
draws from its stick diagram, ..."). A first repair carried the decide pass's
sides into a draw pass that still chose the rest, and broke six of the picture
fixtures' tests, the derived gaps', the choices stated alone' and the shapes
listed in reverse': the draw pass optimised a model looser than the decide
pass's, which step 2 of the proposal mended, and the decide pass found its pads
near after the statements' bounds, a stated room's options among them, so that a
via whose room was stated had no side to choose there and its draw pass chose
freely, where the same via open was held to the decide pass's side. With the
pads near found in the discovery problem, and the ties after the gaps', the
fixtures move among equal optima alone: 19 cases of the frames', the landings'
and the widths' fixtures, as the first repair moved them, each at the levels of
the objective that it had.

*Rejected:* the side chosen in the draw pass alone, its tie before the
coordinates' (the decide pass chose one too, which it didn't keep, so that a
stated side could change its decision, above); the decide pass's sides carried
into a draw pass that chooses the others (two models, one held to the other's
optimum: the first repair); the pads near found after the statements' bounds, in
either pass (a stated room or a pinned gap proves a side, so that pinning a
choice leaves a pad no side to choose that it had open); the sides' ties before
the orders' and the gaps' (a stated room or a pinned gap could prove a side that
the open solve left open, and the side's tie leave the solve other points to
break theirs over: "The lowering's objective is lexicographic: ..."); a stated
side held in the draw pass alone (a weaker statement, which the decide pass, and
so the rows' gaps, wouldn't hold); a side reported where the draw pass's model
leaves a pad two sides or more, as it was (a second derivation of which pads
choose, the draw pass's own proofs, where the decision is the decide pass's); a
side keyed by its via, layer and item alone (a pad between two shapes of one
item, above one and below the other, has no side of the item to report, and the
choice could not be stated); a shape named by its rectangle (an edit of the
placement, a gap or a device's size, moves it, and the statement then names no
shape, where a place survives every edit that keeps the shapes' order); a row's
shapes ordered by their top edges too (a guard ring's piece, which the placement
draws again from its row's bottom to the next row's, stretches past another of
its row's that shares its left, bottom and right edges); the item's shapes
ordered by their rectangles alone, in each pass (a row's shape passes one that
no row draws as the rows move apart: of two shapes of the existing geometry at x
= 3000, the upper row's from y = 1500 and one that no row draws from 2200, vp's
pads stated below the first and above the second, the first request moved the
row up 1410 nm, the first shape with it to 2910, and the drawing request read
the two places swapped and contradicted); the request's order of its shapes
alone (the caller's, which nothing holds as the rows are placed again: a guard
ring's columns draw more contacts further apart, which would move every later
shape's place); the first request's rectangles, carried to the drawing request
(a layout that states the side back with its gaps pinned places its first
request's rows where the drawing stood them, so that the same shape would take
another place there); a place among a routed item's shapes (the solve places
them, so no order before it names them, and a node's or a run's is one
footprint, a via's cuts on one side of a shape in common); stating a side by
`order(via, other, relation, layers=[layer])` (an order holds all of the two
objects' shapes on its layers, a segment's end pins among them, by its own
distance: of the 31 fixture cases and the 25 layouts whose drawings take sides,
every taken side so stated failed 16 cases and 7 layouts, a via's pads on a cut
layer standing on different sides of another via's cuts, and moved one cell, a
frame's contents 60 nm in x; the chosen sides alone so stated failed 2 cases and
moved 2); reading an `order` that names a near pair's via, item and layer as
that pair's side (the same order would mean different things by whether the
solve finds the pad near); reporting every side that the draw pass takes (992 of
the 1121 that the fixtures take are the differences', which need no statement,
and stated they contradicted); and sides that no statement pins (the contract
has every discrete choice stated).

**A crossing's second cuts and the lifts it overlaps at both ends of mirrored
segments take their rooms together.** Vias that lift at opposite ends of two
mirrored segments need not be mirror images themselves. Their pads overlap the
segments' end pads: a room taken at one end alone could change the two nets'
metal areas differently. `coupled_groups` joins the crossing's two vias and, as
a separate group by bottom and top layer, the lifts at all four ends, found from
their attachments and the segments' correspondence; coordinates keep only their
stated correspondences. The double tail's construction without its stated single
cuts checks the complete output areas on both PDKs, alongside the paired pads
and cuts, and the resistor preamplifier still passes sign-off. *Rejected:*
grouping only geometric mirror images, or just the crossing's two vias (neither
keeps their overlap with the end pads alike); excluding the crossing pads from
the area comparison (it hides unequal metal).

After the solve, a via of one cut is as many cuts between its layers as fit
within the shapes that its one cut lands on, where the solve put them: an
access's landing within the rows' metal, which it must land on, with the via's
pad and escape, and the segment that it joins; any other within its pads and the
wires that meet them; each cut the layer's space from every cut drawn before the
lowering and every one cut that it drew (`cuts::contact_cuts`), as a stated
net's single cuts are where its shapes hold more, at no area: a statement gives
a via one cut's room, what is chosen, and these cuts are its realization. Where
two don't fit, the one cut stays where it was. The places follow the rule by
which `cut_room::fits` reads room for a second cut
(`routing/lowering/rules/cut_room.rs`): the more of the largest array that fits
in one pair of shapes, centred, half a grid step towards the via's one cut where
the slack is odd, and cuts placed from that cut outward; and where neither holds
two, the two free places furthest apart. Mirror images of the shapes give mirror
images of the cuts, but for a via whose shapes are their own mirror image where
no two such cuts fit, which takes cuts that aren't, up to a pitch from their
images (commit 8995a488c gives the figures). The vias that the graph's
correspondences pair, transitively, as for their rooms
(`via_choices::mirror_groups`), keep one count: after the fill, and after each
later step that may leave one fewer (the matched metal, the joins and the
shields below), each that keeps more than another of its group loses its
furthest cuts from its one cut, those as far alike, until none does
(`cuts::thinned_together`). So images whose cuts were images lose images, and
where one keeps its one cut, so do the others, as each would that kept one
alone, never a failure; a room of two that the solve chose is neither thinned
nor counted. Thinned alone, two images with unlike neighbours would keep unlike
counts, which only the symmetry test would find; no layout had such a pair, and
none moved. Contacts' vias of one net whose cuts land on one shape below and one
above, two accesses on one head under one track, share it, each filling its side
of the line halfway between their one cuts; two vias whose cuts would still come
within the space keep their one cut. An access's landing keeps the layer's space
from native metal of its net that it overlaps across its lane by less than the
layer's least width, as from another net's (`unjoinable`): no fill could join
the two there. What making room cost each block, and the vias left at one cut
and why, is in commit 725557e22. *Rejected:* "a second cut fits", one cut where
the shapes hold one, as commit 8995a488c drew it (the routing's least-width
crossings, almost every routing via, stayed single with no complaint: the reason
for two by default); the pads grown into free space, nothing moved (the same
single vias wherever the neighbours leave no free space); three rules for the
axis, one per layout, the smallest that adds no matching shortfall, as the
measurement before this change chose (a choice per layout, not per via, and
mirror images that no correspondence pairs went unlike, six layouts' symmetry
tests failing); the axis from the wires alone (on the inverter it reached past
the cell, a third larger); a cap, two cuts, or no fill past two (SKY130's x.18
and GF180MCU's notes ask for redundant cuts, and more need no area); filling a
via's first cut only where it is its connection's only cut (it would leave
single cuts where a connection already has others, which a designer may prefer
for fewer cuts, but the check reads a connection, not a via); the room of a
shared head taken in the graph's order, as commit 8995a488c first drew it (which
via takes it would follow the order in which the design adds its objects, so
moving one access past another would move cuts between them); a via's two cuts'
pads left free across a rail that its one cut's pad filled (two tap rows'
landings that no correspondence pairs stood alike rather than as each other's
images, and the rows that the room derives off theirs, on the mirror bank on
gf180mcuD); the cuts as regions of the via before the first solve (where a via
stands, and what stands beside it, are the solve's); of images' counts, thinning
until the kept cuts are images, or drawing one image's cuts at the others (a via
whose shapes are their own image takes cuts that aren't, above, so such images
would lose cuts that they keep alike today), and a crossing's or an envelope's
vias thinned together too (they choose their rooms together, but aren't images
of each other).

**A via's group follows from the IR by a fixed rule, its members choosing their
cuts' room alike: mirror images that a correspondence pairs, a crossing's two
vias, the lifts at a crossing's ends by their layers, and an access's landing
with the vias on its track; a statement of a via's room takes it out of its
group.** No statement configures a group, and none comes from a drawing. Four
relations of the IR's put vias in one: the vias that a correspondence pairs,
which a diagram's symmetry statements state ("A point that is its own image is
held on the axis", among the stick diagrams' entries); a crossing's two vias, at
opposite ends of mirrored segments; the lifts on their shared metal at the
crossing's four ends, a group for each pair of a lift's bottom and top layers,
apart from the crossing's two vias ("A crossing's second cuts and the lifts it
overlaps ..."); and an access's landing with the vias on its collector's track,
its envelope, which the native metal in the access's lane bounds as one box of
their pads, so that each room of theirs bounds them as drawn, once for the
group. Those that share a via are then one group, transitively. A statement of a
via's room, `single_cuts(nets, at=...)`'s one cut's or
`two_cuts(at, along=...)`'s two along an axis, makes it no choice: groups form
over the vias that no statement names, so a stated via leaves every group and
joins none. Mirror images take their rooms alike, so a statement names a via's
mirror images with it, as `single_cuts` already requires; a statement of two
cuts names, along one axis, every via of a group that no other statement names,
and is refused where it names only some, or names them along two axes;
`single_cuts` may name a crossing's or an envelope's member alone, the others
choosing together. The power switch's least width variant on sky130A, whose
tracks' first vias have no room for a second cut, gives every via of each track
one cut's room unstated; with those two stated single, it draws 118 via1 cuts on
vvdd, 58 vias two cuts along y, as each via choosing alone draws. Each via
choosing alone cost 1.6 times the CPU, 1,380 against 850 s on step 1's ten
layouts and the power switch's two (the buck stage on sky130A 509 against 93 s),
for the same cuts on all twelve. The lowering before step 3 of
proposals/done/lowering.md also joined the vias that stood at each other's
images in its drawing with every via at one cut's room, about x = 0 or about a
correspondence's centre, and held those that no correspondence paired to
mirrored places too, a restriction of the set that the IR doesn't state; the
groups from the IR alone drew the same cuts on all 59 layouts and the same cells
on all but one, for about 1 % more CPU (the contract MR's description gives the
figures). A block whose symmetry needs a pair that its IR doesn't state states
it in the IR, as its diagram's symmetry statements. *Rejected:* the drawing's
images as a rule of the set (it would rest on an intermediate drawing, which an
implementation needn't make, for about 1 % of the CPU); each via its own choice,
the envelope bounded by every member's rooms (1.6 times the cost); members
sharing one axis, each keeping one cut's room where it has none (a rule of two
levels, where a statement does it); a statement that configures groups (the rule
suffices, and a block that needs a via apart states its room); a group that no
statement can split (one via without room would keep its group single,
unstated).

**A matched device's first vias, every via whose lowest metal the routing joins
to the device's strap, head or terminal on its layer, are drawn as the PDK asks
for a matched device's cuts before the solve: their pads enclose the cut by the
figure on every side, the cuts that they fill too, with the metal around them
where it keeps its layer's space (commit 5e67809eb).** The user decided on
2026-10-31 that a matched device's first via1s are every via1 on the Metal1 that
joins its contacts (signoff.md, "The matched cuts hold each matched device's
contacts ..."), since a via past a strap's end carries the device's current as
one on it does. GF180MCU's Vn.3iii and Vn.4iii, 0.12 um of Metal1 and Metal2
around a Via1, are drawn where the PDK gives them (`Tech.matched_enclosure`),
from the pins that the rows mark as a matched device's metal
(`NativeRows.matched`):

- the vias are found in the graph before the solve, with no second lowering
  (`joined_vias`): from those pins along the graph's segments on their layer,
  the accesses' escapes, the vias at a pin or on a track and the pins of one
  native metal, every via whose bottom is that layer, an access's landing on the
  strap or past its end, a via on the routing's metal that leaves it, and one on
  a tap row's rail that the routing joins to it, which the rows draw tall enough
  for the pad (rows.md, "A matched device's contacts are enclosed ...");
- their pads on both layers are the cut and the figure each side, 0.50 um square
  on gf180mcuD (`primitives.via`'s `around`), and the orders and the proof keep
  them apart as any pad;
- a via whose cuts make an array, where wires of a stated width meet it, holds
  as many cuts as another via there: its region is wider by twice the figure's
  excess over the layers' own enclosure, along the wires and across a track, so
  that its pads reach past the wire by the excess, and the width's check counts
  them as pads (`techniques::stated_metal`'s `array_pad`), as it counts a pad no
  bigger than its cuts and the figure for every via1, the cell not saying which
  via is a matched device's; across a tap row's rail, whose metal holds the
  pads, it is at most as tall as the rail, which the rows draw as much taller on
  a matched net (rows.md): the Miller OTA's rail vias keep their two rows of
  cuts, which its current needs;
- the cuts that it fills keep the figure from each conductor's shapes: narrower
  across than the cut and the figure each side, a track or the strap, they stand
  on the one cut's line (`on_line`), and the metal that encloses them by the
  figure is drawn on each layer, the least rectangle around them and the one
  cut's pad, where it keeps from every other net's shape, drawn before the
  lowering or by it, the space that the separation proof holds between their
  nets' shapes there: the layer's, the wide metal's, a spacing's distance or the
  drawn space where no `least_spaces` statement covers the two (`cuts::space`,
  `spacings::asked`), the largest; where it doesn't, the cuts furthest from the
  one cut go, as many as stand as far, so that mirror images stay mirror images,
  until it does or one is left, which stays, and the vias that a correspondence
  pairs with it keep no more ("The lowering makes room for a second cut ...");
  two nets' such metal nearer than that space keep their one cut each; metal of
  its net nearer than the space, or the wide metal's, is joined to it across
  their common extent where the net's metal doesn't cover that gap already
  (`joined`), a notch that the proof doesn't cover, and where a join would be
  narrower than the layer's least width, or would leave a gap beside metal of
  the net that nothing joins, the via keeps its one cut (`unjoined`), as where
  its metal comes too near another net's;
- the whole drawing, every via's cuts, its metal and the joins, keeps the
  layout's shields as the shapes kept them, adding no problem to what their
  check finds without it (`cuts::Shields`), every shape of a shield's net taken
  as landed, as the drawing is never its landing: a shield's check reads, beside
  a shielded column from `m3` up, the other nets' columns on the neighbouring
  metals, an `m2` column under an `m3` one among them, which it finds from the
  rectangles of one centre and the cuts that they hold, so that additions that
  each keep the shields alone, as two vias' metal and the joins between them,
  may make a column together; where it adds one, the vias without whose
  additions the check finds less, or all where none is, lose their furthest
  cuts, as none comes first, and again until it adds none;
- a via at a matched resistor's terminal stands within the terminal's metal by
  the figure, which encloses it there, so its pad below stays one cut's, and the
  orders between two such vias stay as they were: the rows draw the terminal
  wide enough for two, and mark it matched, which the lowering reads
  (`NativeContact.matched`).

Held so, every gf180mcuD layout draws, none of its first via1s short; what it
cost each is proposals/done/signoff.md's step 8c. *Rejected:* the narrow
reading, the landings that the solve stands on the strap or head alone, found
after the solve and drawn by a lowering again (it held 634 first via1s, and left
410 that the broad reading holds short, which its check passed: a via moved off
a strap passed at less area, and the current mirror held none); the landings
from a matched strap or head alone, the routing's metal and the rails left out
(60 vias on tap rails that the routing joins to matched devices' sources stay
short, and the check would need a carve-out for them that the PDK doesn't make);
an array fitted within its wire by the figure (the folded cascode's `vss` vias
kept one cut of two, and MB1's and MB2's drops on `vss` came 293 uV apart, past
the symmetry test's 257 uV); the pads at Metal1's and Metal2's own enclosure,
the fill alone at the figure (a single cut flush with a 0.46 um strap's side or
a track's has 0.10 um and 10 nm); a first via's cuts filled at the layers' own
enclosures (they would fall short of the figure, which the check holds every one
of them to); the metal around the filled cuts before the solve (where the via
lands along its strap and how far its track runs are the solve's); that metal
held to its layer's space alone (it stands past the via's pad and its track by
the figure's excess over the track's half width, where the proof held them a
spacing's distance or the drawn space from another net's metal, so it may stand
nearer that metal than the proof holds, which `finish`'s check of the spacings
or G13's of the drawn space refuses: cuts_tests.rs's
`the_entrys_added_contact_metal_keeps_the_proofs_drawn_space`); that metal
proven in the solve, as the pads are (the cuts that fill a via follow from the
shapes where the solve stands them, so the solve would hold room for every
extent that the metal might take); the shields left to `finish` (their check
reads the cell, and the metal, drawn after the proof, would widen a track
beneath a shield into its gap, which `finish` refuses: the case
`matched_metal_keeps_out_of_a_shield_s_gap` in `draw/lowering_cases/`); each
via's metal checked alone against the shields (two vias' metal and the joins
between them made a column together that neither made alone: the same case). No
layout of the blocks, their size variants or Ledare's fixtures draws such metal
that near another net's (commit 23787fd22).

**A statement of the same metal over a matched group's gates,
`same_metal(devices, coverage = "none")`, keeps all metal off them: the lowering
holds it as choices of its metric solve, where each shape that could cover a
gate stands, and refuses with the conflict where none holds.** A diagram or a
script fixes topology, and the solve places a free column or track by wire
length and the graph's tie-breaks, so without it the metal over a matched
device's gates is wherever it falls: in the earlier routing pictures, the folded
cascode's tracks from MB6's and MB2's drains covered 14 % of MB2's gate area and
none of MB1's, and the StrongARM's clock 5.4 % of each of its pair's on sky130A.
No layout states the clearance that keeps the metal off a matched group's gates,
which the lowering derives, so the constraint that keeps it off is the solve's,
which a named technique states (decided by the user, 2026-10-31; concepts.md,
"Where layout is going"): the intent is the matching level's same metal
(`EqualMetalCoverage`, the moderate preset's and the precise one's), the
statement this, the check `finish` and the matching test; no simulation rewards
it, as extraction gives the metal's capacitance, but neither PDK's models give
what metal over a gate does to its channel's stress and hydrogen passivation.

- **What it names.** The members of one of the schematic's matched groups, in
  any order, as the matching test names a group, which asks for the same metal;
  the statements' check, which `draw` runs, refuses another set of devices, but
  a subcell's part of a group that other drawings draw too (below), a member
  that isn't a MOSFET, and a group that doesn't ask for it, as a technique
  serves an intent of the schematic's. `coverage` is how it holds: `"none"`,
  nothing over any member's gate, or `"equal"`, the same share of each member's
  gates under each conductor ("A statement of the same metal by equal coverage,
  ...").
- **A block's own devices, wherever its diagrams draw them.** A stick diagram's
  block's own layout may name devices that its subcells draw, at any depth, as
  `allow_unrelated_conductors` may: a subcell's devices are the block's, on its
  nets, and its shapes reach the block's lowering among those drawn before the
  routing, owned by its row of cells, so the lowering finds their channels and
  holds the statement as over its own rows'. A subcell names only devices of its
  own rows, so a group that another diagram draws, a callee among them, is the
  block's own layout's to state (`parts::unrowed_same_metal`; stick_format.md,
  "Same metal"). A subcell may state a group that it draws whole, and the block
  state it too: each holds its own drawing's routing.
- **A group split across subcells: the block states it whole at `"none"`, and
  each subcell may state its part.** Where some members of a group are drawn by
  a subcell and the rest by other drawings, the block's own layout's or other
  subcells', a subcell may state `same_metal` over every member that its own
  rows draw, and only those, at `"none"`, where the block's own layout states
  the whole group at `"none"`. The subcell's statement keeps its own routing off
  the members' gates, as its lowering's keep-off holds any `"none"`, member by
  member, and its `finish` checks them; the block's statement holds the block's
  routing and its `finish` checks the whole group's coverage, every drawing's
  metal, as above. Groups are module-local, so only a subcell's cut can split
  one, never a child block. One check of the members, which its caller says is a
  cut's or not, never inferred from them
  (`statements::matched_statement_problem`, `block_same_metal_problem`), serves
  the statements' check, a script's statement and the lowering, whose request
  says that it draws a cut (`Circuit.cut`, set where the snapshot is a subcell's
  own drawing); a leaf's or a block's own layout's statement of part of a group
  is refused there too. Which group a statement means is one resolution, which
  every check makes (`cuts::same_metal_group`): a group of exactly its members
  that asks for the same metal, at either coverage, whatever larger group holds
  them too; else, of a cut's `"none"`, every larger group that asks for it, even
  beside an exact group that doesn't; groups compared as sets of members, never
  by their order. The call tree narrows those to the groups of which the subcell
  names every member that it draws and others draw the rest, and holds the
  statement where the block states any of them whole (`cuts::part_refused`).
  That the block states the group whole, and that the part is every member that
  the subcell draws, are the call tree's to check: Stick's front end at the
  subcell's statement (`cuts::same_metal_refused`), a script's subcell's run the
  second after it, and, as that run never sees the block's own layout's
  statements, the block's `finish`, from the subcell's cell's record of its
  partial statement (`Geometry.partial_same_metal`, kept through the flatten
  with its drawing's path). A statement names one device at least, so that a
  subcell may name the one member that it draws. Without a statement, a
  subcell's lowering holds the members that it draws of a group that asks for no
  unrelated conductors, as its module is the block's whole one: the group's
  MOSFETs are counted in the module, not among the drawn shapes, and a member
  that it doesn't draw has no gates, so no budget row and nothing for the
  drawing's check to refuse. *Rejected:* a subcell's `"equal"` over its part
  (the members' shares compared across separate solves can't be held by either
  solve; the block states equal coverage of the group whole); the block's
  `"none"` derived into each subcell that draws a member, as a hidden statement
  of the def (a def's constraints are read in its text, so the subcell writes
  its part there); the cut inferred from the statement's members, or from the
  request's ports (a leaf's partial statement would pass for a cut's).
- **A placed block's group, by its members' paths.** A parent states the same
  metal of a group of a block that it places, at any depth, by its members'
  paths from its own cell, `same_metal(["X1/M1", "X1/M2"], ...)`, the matching
  test's group "X1:M1/M2", as it waives one's keep-off; a child's own statement
  binds no placer, as it is a technique of the child's drawing (the user's
  decision 2 of 2026-11-22). A statement names one group whole, of the layout's
  own devices by their names or of one placed block's by their paths, never
  both, as groups are module-local. The statements' check holds the paths to one
  group of a block that the schematic places that asks for the same metal, of
  those that the rows of cells record (two MOSFET members or more), each a
  MOSFET, by the lowering's own check of a statement's members
  (`statements::matched_statement_problem`), over the groups of every block that
  the schematic places (`circuit::intents::placed_groups`), and the front end to
  one placed by a row of cells of the stating diagram or of one of its callees
  (`Checker::placed_group`, `parts::unplaced_paths`); the expansion writes the
  paths as written. `finish` finds the members' gates where the rows' records
  put them (`Rows.matched_groups`, "A row of cells records the matched groups of
  the blocks that it places, ..."), or, of a block that a test places by
  `Cell.place`, which no row records, in the block's own cell, by the records'
  rule (placed_gates.py), and G13 keeps off them as off the layout's own, and
  off every group, the layout's own or a placed block's, that asks for no
  unrelated conductors, of other nets than each member's own, but one that the
  layout's own waiver names whole, as its lowering keeps nothing of its own
  routing off that group either (layout_library.md, "A finished cell draws G13's
  wider metal lines ..."). A member whose gates neither a record nor its cell
  gives, as a block drawn elsewhere, `finish` refuses, as nothing would measure
  the metal over it. *Rejected:* inheriting a child's own statement (it would
  need a record of the child's statements, moving the records golden of every
  block that states one, and no placer could opt out); every placed group that
  asks for the same metal held by default at `"equal"` (it would change every
  parent's solve, and refuse drawings that no one asked to hold); a member named
  by the child's own name in the parent's statement (two placed blocks of one
  module would share it).
- **What metal counts.** What the matching test's same metal reads, so that a
  statement held is one that it passes: every conductor that it reads over a
  gate (`li`, the metals and a MIM capacitor's top plate,
  `statements::COVERING`, which a test holds to `matching.METALS`), of any net,
  the members' own included, over each member's channels, as the fingers'
  recognition finds them (the crate `fingers`' `channels`). Held, each member
  has 0 % on every layer, which passes the same metal, no unrelated conductors
  and no MIM above alike. **It is the finished group's coverage, the union of
  every drawing's metal over its gates**, the subcells' and the placed blocks'
  with the layout's own, not the statement's drawing's routing alone, as the
  matching test measures the group on the finished cell: a subcell's metal over
  a gate that the block's routing never crosses fails `"none"`, and `finish`
  refuses it. Waivers are another matter: a drawing's
  `allow_unrelated_conductors` covers its own drawing alone ("Waivers of a
  matched group across a cut", under the subcells' entry).
- **Each gate recognised in the drawing that drew it.** `finish`'s check and
  G13's keep-off, for this statement and for a group that asks for no unrelated
  conductors, find the gates of the layout's own drawings, the cell's and each
  subcell's at any depth (draw/finishing_techniques.rs's `drawings`: a placed
  subcell's cell's shapes by their scope, `Shape.scope`), each drawing's fingers
  among its own shapes alone (the crate `techniques`' `drawn_gates`), never
  among a placed block's, whose fingers are its own module's and whose nets meet
  the cell's only through its ports. So G13 widens no line over a subcell's
  matched gates that it keeps off as its own, and `finish` counts a member's
  fingers that a subcell draws.
- **The front end** checks that each member is in a row of transistors that the
  statement may name: of any diagram of the call tree, the subcells' at any
  depth, where the block's own layout states it, and of its own diagram where a
  subcell does; a derived source resolved alone holds the same rule, its
  callees' parts giving the other diagrams' devices
  (`parts::unrowed_same_metal`, `unrowed_same_metal_derived`). A diagram shows
  no gate, nor where along a row a column crosses it, so it can't show a covered
  gate; explain lists what it draws within those rows' brackets, which the
  lowering keeps off.
- **The lowering** finds the members' channels among the shapes drawn before it,
  each moving with its row and frame, and for each shape that it draws on a
  conductor that counts and that its differences don't already keep off them,
  adds a choice, a disjunction of options, each differences: a shape that the
  differences hold across a row's gates in y, a column over the row, stands
  beside them or between two where it fits; one held across them in x, a track
  along the row, below or above them; any other on one side of each gate. The
  metric solve holds a choice by a binary for each option, its rows relaxed by
  twice the drawing's extent and 0.1 mm where it is 0, their sum at least 1
  (`Constraints::one_of`). The binaries break no tie: the coordinates, each
  minimised in the graph's order, decide them, so the point is the one that the
  tie-breaks give, whatever the solver's path. Then each choice is the first
  option that the point stands in, as differences (`Constraints::settle`), so
  that the clearance proofs ask about the point's sides, as before; the solve
  keeps its budget. A fill that the lowering draws after the solve, at the
  chosen coordinates, over a gate is refused, as is a shape drawn before the
  routing that stands over one: where it moves with the gate, a conflict of the
  solve's at once, a row that none holds, naming the shape, the gate and the
  statement; else where the drawing stands the rows. `finish` checks the drawn
  cell, the placed blocks' metal included
  (`techniques::matched_gates::covered_gates`), by the same predicate
  (`statements::counts_over_gate`). This is the one side of an obstacle that the
  lowering chooses, as it chooses a coordinate: no run crosses another row or
  changes its layer or its order.
- **Its conflicts.** Before the solve, an option that the differences rule out
  is left out, and a choice left one option takes it, whose differences rule out
  others', in rounds, as a unit propagates in a satisfiability solver. A choice
  left none is the conflict: its options' rows, numbered (`(option 2)`), and for
  each the path of differences that rules it out, through the options that the
  choices before it took, one that relates nothing across the rows first
  (`across_rows`), which no gap between them changes. So the StrongARM's clock
  column on sky130A, which fits between none of its pair's gates and which the
  picture holds between the internal node's column and the axis, gives a
  conflict of 9 lines at once. A contradiction that the differences alone don't
  show, as one through a mirror image's sum, even of a single choice, is the
  solve's to narrow, as before, which costs it much of its budget (commit
  3bfb2c465's description gives the figures). Each choice is stated with the
  options that the others leave it as the rows stand, and replayed whole
  (`Constraints::freed`) for the room between the rows, where they move.

*Rejected:* a distance (a picture states none, and one picture serves both PDKs:
an `m3` column fits between two gates over the 0.52 µm of a contact on gf180mcuD
and over no 0.28 µm of sky130A's); the side stated by the picture's author, as
orders against the gates, which the lowering held to before (the side that fits
differs by PDK, between two gates on gf180mcuD and beyond the last on sky130A,
so no stated side serves one picture on both, and the picture shows no gate to
order against); a raw constraint of the solver's, as a hook (it says nothing
that a check could verify, nor that an agent could explore as a technique); a
preference among the optima (rejected for one feature in "The metric solve
breaks its ties in the graph's order", and it wouldn't hold the coverage that
the matching test reads); the side of each gate that a first solve's point is
nearer (the solver's choice, and a point that covers the gate keeps it off
neither way); each choice taken as it is found, the options that it leaves
deciding the next's (the StrongARM's clock column was taken right of each of its
pair's gates in turn, and the conflict named sides that the lowering had taken
as given); every option of every choice, unpropagated (the solver narrowed the
StrongARM's conflict to 446 lines before its budget ran out); only other nets'
metal, or a mode of its own for it (the intent is the same metal, which counts
the members' own, and no listing would go: the StrongARM's pair's collectors
cover 23.3 % of each member's gates on gf180mcuD, which the statement moves off
for 5.7 % of the cell's area, where the pair passes the same metal and no
unrelated metal without it). Across a cut: a statement that covers its own
drawing's routing alone, as a waiver does (a subcell's metal over a gate that
the block's routing never crosses would pass `"none"`, which the matching test
fails); the gates found among the cell's shapes flattened whole, or outside
every placed block's box (a placed block's finger whose nets map through its
ports onto a cell's transistor's would pass for it, and its place would stand
for the provenance that the drawing records); a record of each subcell's gates
(each gate would have two sources, and it holds nothing that the drawing's
shapes don't).

**A statement of the same metal by equal coverage,
`same_metal(devices, coverage = "equal")`, has the solve place the metal that
crosses the members' gates so that each member's share under each conductor is
within the matching test's 1 % of the others'; the lowering adds no metal.**
Where a layout's metal must cross a matched group's rows, keeping it off can't
hold (the folded cascode's supplies' straps fit between none of M0's gates: its
README, Matching). The matching test's same metal, which holds GF180MCU's MP.5
(identical surroundings) for a group from moderate up, asks only that the shares
match, layer by layer. What counts is what counts for `"none"`: every conductor
that the test reads, of any net, the members' own included, as the union over
each gate.

- **The lowering** takes, for each band of the members' gates (one row's, of one
  extent in y), each shape that could cover them and whose extent is fixed: one
  of a fixed width whose overlap with the gates in y the differences fix, the
  discovery problem's, which no statement changes ("The lowering's input, the IR
  and the statements, ..."), a column across the row or one that ends at a point
  in it, it places along x, from the gates' frame; one of a fixed height whose
  overlap with each gate in x they fix, a track along the row, along y, from
  their row. Its area over a member's gates is then linear in where it stands
  between the points where an edge of it meets an edge of a gate: which of those
  places it stands in is a binary each, of which one holds, and how far into it
  a variable from 0 to the place's width there and 0 elsewhere, in which where
  it stands and the area are linear (the multiple-choice form of a piecewise
  linear function, whose linear relaxation is the hull of its graph); a place's
  rows weigh its binary by its width and its start, which are as large as the
  drawing's extent where the differences leave the shape a side open. A row for
  each pair of members and conductor holds their shares within 1 % of each
  other, each member's area times the other's gate area, over the gate areas'
  greatest common divisor: integers, so the solve holds it exactly. What stands
  over the gates before the routing is a constant of the row, as the pass places
  the rows, and over a placed block's gates only what moves with them, the
  drawing measuring the rest where the rows stand ("The lowering keeps other
  nets' routing off a placed block's matched gates, ..."); any other shape is
  kept off them, as for `"none"`. A place stands on the grid, between the points
  where the shape's edges meet the gates', so the lowering refuses a gate's edge
  off the grid that one of the shape's places on the grid stands it across,
  along the axis on which the solve places it, as the keep-off refuses one that
  the routing may cross, a restriction of the request ("The lowering's requests
  and its results, ..."). The rows count the places in whole grid steps and the
  areas in grid squares, rounded down where a shape's own extent, or its overlap
  across the axis, stands off the grid, which no gate's edge that it crosses
  decides; the check after the solve measures the shares exactly.
- **What stays out.** The rows and their variables are transient
  (`Constraints::transient`): the variables break no tie, the tie-breaks fix
  them once they have fixed the shape's coordinate, which determines them
  (`IntegerMetric`'s `determined`), `settle` drops them, and the room between
  the rows leaves them out, so a refusal of the shares that more room would lift
  reports the room that the rest needs. The solve counts each shape's area
  alone, so two shapes on one conductor that overlap over a gate count twice; a
  check after the solve measures the union, as the test does, and refuses where
  the shares part.
- **The solver.** HiGHS 1.8 called some of these rows' tie-breaks infeasible
  though the point before met them, which CP-SAT solves, as metric_test's cases
  hold ("The metric solve runs CP-SAT, ...").
- **`expand`** checks the members as for `"none"`, and explain lists what
  crosses their rows; **`finish`** checks the drawn cell's shares
  (`techniques::matched_gates::unequal_metal`).
- **Its conflicts** are the solve's to narrow: the shares' rows and the places
  that the differences leave each shape, each row whole, its binaries as terms
  (`metric.BINARY`).

*Rejected:* metal that the lowering adds over the less covered member, of its
own net or floating, as practitioners match coverage with dummy metal (it
couples the gates to the dummy's net, or a floating piece to its neighbours,
which extraction then reads as a net of its own, and takes room that the chip's
fill would use and the picture doesn't show: the lowering moves metal and never
adds it, so a picture that wants dummy metal draws it); a shield over every
member, which practitioners lay to cover a group alike (it evens one of the
seven conductors that the test reads); each finger covered alike (stricter than
the test, which reads a member's share); the shares as a preference among the
optima (it holds no tolerance; "The metric solve breaks its ties in the graph's
order"); the shares checked after the solve and the solve tried again with other
places (a search, which the lowering doesn't do: "A statement of the same metal
over a matched group's gates, ..."); the places' rows relaxed by a large number
with a variable for each member's area, and the incremental form, a variable for
each place filled before the next begins (HiGHS 1.8 failed on both, as on this
one; neither was tried on 1.11.0, which solves this one, so what stands against
the first is that the large number weakens its relaxation, and nothing measured
against the second); the solver's feasibility tolerances tightened (it found the
point in one draw and lost another); the places settled from the first solve's
point before the tie-breaks (where the point stands among the optima is the
solver's path, and the tie-breaks would no longer decide it).

**The lowering keeps other nets' routing off the gates of a matched group that
asks for no unrelated conductors, within MP.10's 1 % of each member's gate area,
shared by all of the member's intruders; a block waives it for a group by a
statement with its reason.** A precise group asks for no unrelated conductors,
GF180MCU's MP.10 (signoff.md, "A precise group asks for no unrelated conductors,
..."), an intent that the schematic states and the lowering honours as its input
("The lowering's input, the IR and the statements, ..."). Each routed shape on a
conductor that MP.10 counts as the matching test reads it, a metal
(`statements::COVERING`, which a test holds to `matching.METALS`), or diffusion,
a tap or poly of a net (`UNDER_COVERING`, held to its `UNDER_METALS`), of a net
that isn't one of a member's terminals, is kept off the member's gates as a
statement of the same metal keeps its metal ("A statement of the same metal over
a matched group's gates, ..."): one that the differences hold across a band of
gates, a column over its row or a track along it, stands beside them, between
two where it fits, or across a gate's edge by a depth that the solve places
(`$crossing.N`); any other on one side of each gate. All of a member's crossings
together cover at most 1 % of its gate area, less what other nets' conductors
drawn before the routing cover already where the pass places the rows (of a
placed block's gates, only what moves with them), in one row of the solve a
member, as MP.10 counts a member's whole area under every intruder (`kept_off`),
and the drawn cell is checked against it where the drawing stands it, the union
of every shape over the gates (`check_held`). One predicate selects what counts,
here, at the drawing and in `finish`'s check of the same metal
(`statements::counts_over_gate`). The members' gates are the layout's own and,
of the blocks that its rows of cells place, the rows' records ("The lowering
keeps other nets' routing off a placed block's matched gates, ..."). A
crossing's depth stands on the grid, from the edge, so the lowering refuses an
edge off the grid that the routing may cross, a restriction of the request ("The
lowering's requests and its results, ..."). Where no place fits, the lowering's
conflict names the group and the shape. A block whose group can't be kept so
states `allow_unrelated_conductors(devices, why = ...)`, a statement of the
layout's (lowering.md, "The lowering's choices and their statements") and of a
stick diagram's (stick_format.md, "Other statements"): it names one matched
group by all its members, is refused unless they are a group whose intent asks
for no unrelated conductors, and needs its reason. Its only effect is on the
keep-off: the matching test still measures the group, the sign-off table lists
the waiver's reason with the group, as it lists `single_cuts`' reasons, and the
block's known violation records the shortfall. The folded cascode states it for
M1/M2, M3/M4 and M9/M10, whose quad's vss trunk crosses the input pair's band
and fits between none of its gates (its BUILD.bazel's `_QUAD_METAL`); the
StrongARM's matched gates on sky130A meet the rule with the keep-off, and their
known violation is gone. When the keep-off came, ten of the double tail's size
variants drawn from its picture, and twelve of its authored construction's,
recorded its error, a clock column whose x its gate fixes crossing the input
pair by more than the rule: they broke MP.10 unseen before, as size variants get
no sign-off (framework_tests/private/BUILD.bazel). *Rejected:* each crossing its
own 1 % (a member's crossings could add up past the rule); a statement per block
that keeps the metal off (the intent states it already); the waiver per shape or
per variant (the reason is the group's, and a variant's sizes state nothing);
the keep-off as a check after the solve alone (the solve places the shapes, so
only it can keep them off); a spec-aware term (the lowering models no spec).

**The lowering keeps other nets' routing off a placed block's matched gates, as
it keeps it off a leaf's: from the rows' records of the block's groups, held by
default within what of MP.10's 1 % the block's own drawing leaves, none where
that drawing already falls short, and waived, or stated the same metal of, by a
statement that names the group whole by its members' paths.** A parent's
lowering saw only its own module's groups, so a child's precise pair under the
parent's straps surfaced only in the matching test, and it took a child's finger
whose three nets the parent joins to one of its own MOSFET's terminals for that
MOSFET. The rows record each placed block's groups and the channels that its
cells draw ("A row of cells records the matched groups of the blocks that it
places, ..."), which the lowering reads (keep_off.rs; matched gates design, MR
C):

- **Its own and the records.** The layout's own gates are recognised among the
  shapes drawn before the routing less the placed channels
  (`Rows.placed_channels`), each a diffusion shape of no net at a recorded
  rectangle, by the identity that the placing step recorded; a layout that
  places no block has none, so no leaf changes. A placed block's gates are its
  record's, where the rows put them, moving with the record's row and that row's
  frame; its group is named as the matching test names it, "no unrelated
  conductors over XC:M1/M2".
- **The share before the routing** of a record's member is measured as the
  matching test measures it: the union, over its channels, of the conductors of
  the predicate above, metal and a net's diffusion, taps and poly, of nets other
  than its own in the layout's names (`MatchedMember.nets`), the channel's own
  diffusion, of no net, aside, counted only where it moves with the gates
  (below). A parent only joins a child's nets, so it is at most the child's own.
- **The budget is the group's.** Where every member is at 1 % or under before
  the routing, each member's crossings may cover 1 % less its own share, as a
  leaf's; where any member is over, no member's may cover anything (`zero`). So
  the parent never makes a child's shortfall its own (signoff.md, "A placed
  block's groups are measured in the parent, ..."): a child at 2 % on M1 and 0 %
  on M2 is left so, where a budget per member would let M2 take 0.5 % and charge
  the group's shortfall to the parent. The drawing holds each member so where
  the rows stand (`check_held`): within 1 %, or within what shapes that move
  with its gates covered before the routing where that is more, of a group that
  passed; and within its inherited union, the child's own metal, of one that
  fell short, so that an unchanged shortfall passes and a worsened one is
  refused, where an absolute 1 % would refuse the child left as it was. A
  layout's own groups keep their budget per member. Crossings are summed per
  member, at least their union.
- **Every layer.** The record's gates are held as a leaf's, on every layer, as
  the routing may stand over a placed block on `m1` to `m5`, whose fill gives
  way to it ("A row of cells' cells' own shapes on `m1` to `m5` are objects of
  their layer and their net, ..."). A parent's pad on a child's pin, over a held
  gate, of a net unrelated to the member, is counted twice, in the share before
  the routing, as the pin's metal, and as a crossing, though it covers no more
  than the pin: conservative, as the solve counts each shape alone, and the
  drawing measures the union. A conflict over a placed block's gate names the
  bound of the row of cells that its record names (`MatchedMember.row`). Before
  step 2 of proposals/done/fill_under_parents.md a footprint on a layer that the
  child filled needed no keep-off over a gate within the child's fill region
  (`Gate.filled`), as the reservation held it off there; with the reservation
  gone, that exemption went too.
- **Each drawing's waiver covers its own routing.** A waiver names the group
  whole by its members' paths, `allow_unrelated_conductors(["XC/M1", "XC/M2"])`,
  as a leaf's names its members, and lifts only this drawing's keep-off; a
  child's own waiver lifts only the child's ("Waivers of a matched group across
  a cut"). `same_metal` by paths takes the record's gates; it measures the
  finished group's whole coverage, every drawing's metal, the child's among it,
  so the child's own metal over a gate is a conflict under `"none"` at once and
  counts in `"equal"`'s shares. A statement's members are one group, the
  layout's own by their names or one placed block's by their paths, never both,
  which one function checks for the lowering and the statements' check
  (`statements::matched_statement_problem`).
- **Metal drawn before the routing, invariant and movable.** A shape drawn
  before the routing moves with its row and frame, and a guard ring's piece's
  top with the next row (`shape_tops`). Its overlap with a gate is invariant
  where both move with the same row and the same frame and its top stands by its
  own row, or both are fixed (`Moves::invariant`, by the variables, as every
  pass names them, so that the decide and the draw passes hold the same rows); a
  record's gate and its child's metal always are. Over a record's gates only
  invariant overlaps count in the share before the routing and in equal
  coverage's fixed area (`Gate::counts_before`): a parent's shape that the solve
  may move off them doesn't count, and one that a move brings over them the
  drawing checks where the rows stand, under `"none"` (`check_kept_off`), under
  equal coverage by the union, and for no unrelated conductors by `check_held`.
  Over the layout's own gates everything that stands there where the pass places
  the rows counts, as it did before the records reached the keep-off, so that no
  leaf's solve changes: counted only where it moves with the gate, a fixed shape
  over 0.5 % of a gate in a row let a crossing take a whole 1 % more, which the
  drawing's check then refused (commit 15936ee68). Under `"none"` an invariant
  overlap is a conflict at once, a row of the solve's that none holds, naming
  the shape, the gate, the statement and, over a record's gate, the row of
  cells' bound, which a client places, as equal coverage's shares that nothing
  can bring together are; a refusal carries no places.
- **Places.** A conflict over a placed block's gates says where it stands, "in
  XC of row.cells", and names the row of cells' bound, and of a statement by
  paths the statement, every row of its, its choices', its budget's and equal
  coverage's shares' and places' among them, which the expansion's provenance
  places (`Expanded.provenance`), so that a diagram's error gives their lines.
  The drawing's refusals, of a movable overlap and of `check_held`, are
  `LayoutError`s, which carry no places.

Measured: the DAC comparator, the buffer and the parent fixtures of the resistor
preamplifier and the voltage divider draw byte for byte, their goldens unmoved
and none refused: no parent's routing stands over its records' gates, of XC's
three groups and the preamplifier's pair, and the buffer and the divider record
none; each lowering took as long within a few tenths of a second (matched gates,
MR C's description). *Rejected:*

- a remaining budget per member for a placed group that already falls short (it
  lets the parent's routing worsen a child's failure, which the matching test
  then charges to the parent);
- an absolute 1 % at the drawing for every placed group (it refuses a child at 2
  % and 0 % that the parent left as it was), or the invariant union alone (it
  misses what moved over the gates);
- recognising the layout's own gates outside every placed block's box (it infers
  provenance where the placing step records it);
- refusing every overlap with metal drawn before the routing in the first
  request (an overlap between shapes of different rows or frames can vanish
  where a gap widens, and one can appear);
- the overlaps' invariance by the rows that a pass pins (the decide pass frees
  rows that the draw pass pins, so their solves would differ);
- the invariant-only share over the layout's own gates too (a shape that no row
  owns over a gate in a row would leave the solve a budget that the drawing's
  check refuses, and leaves' solves would change);
- a child's waiver or `same_metal` binding its placer (the child's reason
  explains its own drawing, not the parent's wire; the parent states its own);
- landing the default hold before a parent can waive it by path (a hold that no
  parent can lift; B, C and D land in one train).

## Stick diagrams

A stick diagram, `<block>.stk`, states a block's rows and routing in the Stick
format ([stick_format.md](../../stick_format.md)), which Stick's front end, the
Rust crate `stick_frontend` (`ledare/layout/stick/frontend/`), reads, evaluates
and checks in each variant of its block, its formulas through the crate
`formulas` (`ledare/file_format/formulas/`), and Stick's expansion
(`ledare/layout/stick/expansion/`) compiles into the rows' declarations and the
statements that the rows draw by, and, on the placed rows, into the routing IR
and the layout's statements: its geometry, its wires, columns, rails, straps and
pins, its orders, its symmetry statements' correspondences, and its other
statements and cuts. A leaf block's BUILD names its diagram as its layout
(`layout = "<block>.stk"`), and the framework draws it in build actions
(ledare/layout/layout.bzl's, the last of them the drawing program, `draw`;
layout.md, "Drawing a block from its stick diagram"). The blocks' port is
[proposals/done/stick_blocks.md](../../proposals/done/stick_blocks.md), and how
the front end was built is
[proposals/done/stick.md](../../proposals/done/stick.md). A change to a block's
drawing reads the entries for the constructs it edits. A change to the format,
front end, expansion or build actions also reads the entries governing the
stages it changes. When the guide's contract changes, update the governing
decision too.

**A stick diagram is a stored text of a block's rows and routing, a client of
the routing IR distinct from it, which its expansion compiles into the IR.** A
routing picture, the drawing of the routing in a block's Python from which the
blocks were drawn before, was a good abstraction, which agents edited well, but
an analog designer who isn't its author can hardly review one: swapping two
columns and their mirror images in the folded cascode is 60 to 80 lines of its
picture and 4 of its stick diagram. A viewer, and later an editor, need a
document that they can read and write without parsing a drawing. One diagram
covers every variant and PDK of its block, by formulas over the parameters and
the PDK's name and `when` on entries that come and go: one covered the voltage
divider's four pictures on both PDKs. Against it, from the paper prototype: a
diagram is four to five times as long as the picture. *Rejected:* the IR as the
stored form (it is the lowering's general input from every client,
proposals/done/lowering.md, "A program on a general IR"); a proto of the
document's own (the crate's types are the document's model, which the parser,
the formatter and the view share, and the formatter writes back as text).

**Agents and people edit a stick diagram's text; the routing view is needed to
review it, and an editor isn't.** A diagram's geometry and symmetry can't be
reviewed in its text, which the view answers
([routing view proposal](../../proposals/done/routing_view.md)). The view is to
draw a `Document` with its switches and values, so that a variant that fails a
check still draws, its diagnostics at their places. An editor will be a proposal
of its own.

**A stick diagram is written in Python's expression syntax with none of Python's
meaning: Ruff's parser reads it, and the front end, in Rust, types and checks
it; Python never runs it.** Ruff's crates (`ruff_python_parser`,
`ruff_python_ast`, `ruff_text_size`) parse Python's expressions exactly, with
exact ranges, so each diagnostic stands at its place; they are pre-1.0 and
versioned with Ruff, so the version is pinned exactly and an upgrade is an MR of
its own. Ruff's syntax tree stays inside `read`, and the crate `formulas`'
reading of each formula that `read` gives it: the front end's own types, and the
crate's formulas, are what every other function takes. The front end is Rust so
that the view, and later an editor in a browser, use the same code. A diagram
writes rows as text, which rows.md's "A block writes its rows in its stick
diagram or its procedural layout, ..." rejects for a notation of its own; a
diagram's syntax is Python's, which every engineer and agent reads, its parser
Ruff's, and its front end the type checker that knows it. *Rejected:* a parser
of the project's own (one more to keep, where Ruff's parses Python's expressions
exactly, with exact ranges); Python code that builds the diagram (it would be a
program, which a view or an editor can't write back; a procedural layout is the
program that writes the IR); a syntax of its own (a language to learn, rows.md).
Beyond expressions and `=`, its one statement is a subcell's `def`, whose names
are read by Python's function scope ("A subcell is a top-level `def name():` of
its block's diagram, ...").

**Each thing is defined in one place and labelled there: `n := word(...)` labels
it, `=` binds formulas only, no position takes a thing as a value, and no
argument decides a word's result kind.** A diagram has three sublanguages:
formulas compute values, references name things, and definitions make things,
statements and joins. So a signature says which a position takes, and an editor
offers only what a position allows. Every row, rail, track and column is
labelled, and a wire, a via, a join on contacts or gate straps or a frame where
a statement names it, so a statement or a report names what it means, by a name
that an edit elsewhere doesn't move, never by its count in a list. Keywords that
mustn't be written together are one keyword: `pin` takes an edge, `True` or two
things; `row` is for transistors, `resistors`, `capacitors` and
`capacitor_units` for passive rows, and `cells` for the schematic's instances;
one `cuts` takes `"one"`, `"two_x"` or `"two_y"`; `least_gap` and `exact_gap`
are two words. *Rejected:* `pin_between` beside `pin`, and
`gap(a, b, least=, exactly=)` (exactly one of two keywords, which a signature
can't say); `row` for passive rows, with `turned` and no `sd` (the schematic
would decide which keywords it takes); `cuts = 1` or `2` with `along =` exactly
where it is 2 (two keywords that constrain each other); labels as values (a
thing could stand in two places).

**`turned` turns a row's units counterclockwise, by a dict of each name's angle,
90, 180 or 270, or a list whose names each turn a half, in a diagram, a script
and Python alike: a row of resistors' half turns stand a unit upside down and
its quarter turns lay it across, and a row of a capacitor turns its capacitor.**
It is one word with one meaning for every row kind, so that a row of cells
([proposals/done/stick_hierarchy.md](../../proposals/done/stick_hierarchy.md))
takes the word and the evaluated type of a row of resistors (`variant::Turned`,
each name and its angle, in the order written, each once). A list stays valid,
`["R1"]` meaning `{"R1": 180}`, so that every diagram keeps its meaning, and the
formatter keeps a list a list. A dict's keys are string literals, each once, as
`nets`' are, and its values formulas; a list names each unit once too, and a
name written twice is refused, never merged, so that what is declared is what is
written. A row of resistors' quarter turn,
`resistors("R1 | R2", body, tap = "down", turned = {"R1": 90, "R2": 270})` in a
diagram, its script's
`resistors("loads", "R1 | R2", tap = "down", turned = ...)` and Python's
`resistors(..., tap="down", turned={"R1": 90, "R2": 270})`, lays each named unit
across, its box, its ends at its left and its right (turned 90, terminal a at
its left), and so the row's height and its clearance, `passives.resistors`
drawing each unit in its own frame and turning it; a unit is turned or flipped,
not both; a mirrored row's pair is both turned a quarter or neither, and the
nets' check of a pair compares a turned pair's left end with its image's right
end (rows/inputs.rs). A row of a capacitor's `turned`,
`capacitors("CC", contacts = "left", turned = {"CC": 90})`, turns its capacitor
("A row of a capacitor is drawn as `passives.capacitor` draws one, ..."). A
diagram's and a script's turns reach the rows' declaration as Python's do, the
expansion writing a row of resistors' half turns as its `flipped` and its
quarter turns as its `turned`, and a strap or a wire lands on a turned unit's
terminal where the placed row has it, at an end of a unit that lies across. Each
front end checks the angles at their places and the row's turns whole at its
`turned`, in the rows' crate's words (`resistors_turns`,
`check_turned_resistors`, `check_turned_capacitors`): a name that isn't the
row's, and a mirrored row's pair turned a quarter unalike. A capacitor's units
that a row turns all turn alike, so a diagram can't turn a capacitor's units
unalike, which `finish` refuses of one that isn't square drawn otherwise. A half
turn is its declaration's `flipped`, unchanged: a resistor's half turn is the
same geometry as its flip top to bottom only because its strip is symmetric left
to right, and for a cell, whose shapes needn't be, the two differ, which is why
the word names the turn. The angles are the rows' crate's (`check_turn`), which
a procedural script's words call too, so that both formats read the word alike.
*Rejected:* a second keyword for quarter turns, or `rotated` beside `turned`
(two words for one transform, which a reader would have to combine); a list that
means a flip, top to bottom (it is a turn only for a unit symmetric left to
right); refusing a list (every diagram would change for no new meaning);
clockwise angles (GDS's rotations are counterclockwise); a map sorted by name
(the declaration's `flipped` keeps the order written, so that no golden moves);
merging a name written twice in a list into one (it would change what a list
declared before, which named it in `flipped` twice, and hide a slip); refusing a
diagram's quarter turns of resistors and a capacitor's `turned` once the rows
draw them (a diagram would say less than the Python it replaces, and a block
ported to a diagram would lose a drawing it had).

**A row of cells is a word of its own,
`cells(pattern, mirrored = [...], turned = {...}, above = [...], below = [...])`,
which names the schematic's instances, each in one row of cells, and has tracks
of its own; its contacts are its instances' pins, named by the parent's nets
that the schematic's connections give, and the front end checks it against the
schematic alone.** It writes the rows' declaration `Instances` ("A row of cells
places the schematic's instances as the cells that their blocks' own layouts
drew, ..."), whose name is the crates', as their `CellRow` is a row of
transistors or of taps; only Stick's word is `cells`
(proposals/done/stick_hierarchy.md, "The words"). It shares `turned` with a row
of resistors, in its forms and its evaluated type ("`turned` turns a row's units
counterclockwise, ..."), and takes quarter turns, as a row of resistors and a
row of a capacitor do; `mirrored` lists the instances mirrored before they are
turned, each the row's own and once, as the rows' crate checks
(`instances_mirrored`, `instances_turned`). `contacts(row, net)`, `contact_set`,
the halves and their parts take a row of cells as a row of transistors: a pin is
named by the net that the parent joins it to, whatever its port, as a diagram
names every other contact, so that `contacts(stages, "mid")` is one stage's
output and the next's input; `left` and `right` take a row of transistors or of
cells, and no passive row, as before. A row of cells has no gate straps, and a
rail joins none, as a rail's joins are a row of transistors' contacts on m1,
where no cell's pins need be. Unlike a passive row, it has tracks of its own,
which lie over it as a row of transistors' do, as the buffer's lie over its
stages, and a track in `rows` names it as it names a row of transistors. The
front end reads the schematic's instances and their connections, which `Facts`
holds, and not the children's cells: a join on a net that no pin of the net can
reach is refused where the cells are, by the rows' placement or the expansion,
at the diagram's place (the user's choice for Phase 1, deferring the proposal's
front end that knows each cell's pins). So a landing on a cell's pin gives its
net metal on the route's own layer for certain and maybe on each layer below it,
as the expansion lands a route on a pin by a via up from the pin, never down: a
`width`'s checks, that a net and a partner have metal from m2 up, are settled by
the route's layers, as before, and a `spacing` whose lists share a layer only
maybe isn't refused, the pin's layer deciding whether they share one, which the
lowering, counting each via stack's metal, refuses where the drawn metal shares
none. An expansion that lands a route on a pin above it must check widths on the
placed pins' layers, which no stage after the front end checks today.
*Rejected:* `row` for a row of cells (the schematic would decide which keywords
it takes, "Each thing is defined in one place ..."); a pin named by its instance
and port, `"X1.y"` (a diagram joins nets, and the parent's net is what two pins
of one share); the children's pins in the front end now (the cells as inputs to
the front end's three programs and the editor's targets, for refusals that the
placement and the expansion make anyway); a row of cells without tracks of its
own, as a passive row (the buffer's tracks lie over its cells, where their pins
are); `gate` on its pins (a cell has none of a transistor's gate straps); a
cell's pin read as on m1, as a row's contact is (a `spacing` would be held or
refused on layers that its net may not have).

**A row of cells has two statements of its own, and `exclude_fill` takes rows of
cells, of resistors and of a capacitor: `meet(a, b)` joins two whole sets of
pins of one net by touching, `a`'s row right above `b`'s and the two pinned
together by `exact_gap(a_row, b_row, 0)`, written beside it;
`pass_through(row, ...)` makes the rows' cells' pins the pins of each port that
the diagram pins nowhere; and `exclude_fill(row, ..., why = ...)` keeps the fill
out of the rows' cells and passive devices; the front end checks them against
the schematic alone.** They are what writing the DAC comparator as a diagram
asked for (proposals/done/stick_hierarchy.md, "The DAC comparator"): its arrays'
top plates join the comparator's inputs with no wire, and a diagram joins only
where a join is written, so the join is a statement, which also places the
arrays, as Python's `_place_under` did. A meet takes whole sets,
`contact_set(of, net)`, of a row of cells or a half of one, as its pins meet pin
for pin; its `a` is the row above and its `b` the row below, neighbours in one
frame's `rows` with no track or band between, their own tracks aside, as two
pins touch only where their rows abut; `b` is a half where its row has an axis,
never the whole row, as the rows' placement moves a mirrored row's half with its
image; and a set meets one other, as the placement moves a row's cells to one
place. A meet joins two rows of one frame, of a layout of one frame or of
several, and the front end, a script's host and the rows' placement refuse one
whose rows stand in two frames: frames side by side stand as far apart as the
rules between their shapes ask, their rows of cells' cells' among them ("Frames
of rows stand side by side, ..."), so that no cell abuts another frame's. The
rows' placement places each frame's meets with its rows. The rows' gap is
written, `exact_gap(a_row, b_row, 0)`, as a diagram writes everything out, and
the front end refuses a meet without it, saying what to write: the rows'
placement places a meet only where that gap is pinned at 0, and refuses one
whose gap isn't before it looks at the pins. The rows' declarations write each
meet as the layout's `Meet` (declarations.proto's `Declarations.meets`), its
sets their rows' labels, halves and nets, its source the line where it starts,
which the rows' placement places. On the placed rows, the expansion writes the
contacts of each port that a `pass_through` passes (`Expanded.passed`), each
meet's two sets of contacts (`meets`) and each `exclude_fill`'s instances and
passive devices (`fill_exclusions`), which the rows' declarations carry too
(`Declarations.fill_groups`), so that the rows' placement keeps no fill marker's
space between two cells of one, each within its cell's stated areas ("At a seam
between two cells, ..."), nor between the fill exclusions of two passive rows of
one, neighbours or not where no row of cells stands between them; the contacts
by their names in the rows, which it doesn't take apart; and the drawing step,
once the graph is lowered, where the rows stand then, placed again, draws a copy
of each passed contact's metal on its port's net and pins it, as it pins a
placed block's pin, checks that each pin of a meet's set touches one of the
other's on its layer, on the meet's net, refused at the meet's place where it
doesn't, and states each exclusion, which `finish` holds. A `pass_through`
passes each port that no wire's, column's or rail's `pin` pins and that a cell
of its rows joins, which `resolve` lists in the `Variant` for the expansion; a
port that the diagram pins keeps its own pin, as the DAC comparator's `vdd` and
`vss` do while the statement passes everything else of its comparator and
arrays, the bottom plates whatever their number. Of a port that the schematic
places at an edge, where a parent joins it, the drawing step pins the passed
pins that reach that edge of the cell drawn so far, where one does, and those
alone (ledare/layout/draw/applied.rs's `cells`): the DAC comparator's `topp` at
its arrays' top plates' columns, which reach its bottom edge, as its Python
pinned them, and not at the comparator's input that each meets inside the cell,
which made a second pin of the port, so that the matching check measured the
arrays' wiring to their top plates' pin to both and found it unlike the arrays'
own cell's, 49 % apart, a shortfall of the parent's. A `pass_through` that
passes no port is refused, and a row is passed through, and excluded from the
fill, once. *Rejected:* parts of a set in a meet (two sets meet whole; a part's
count is the placement's, which a meet moves); a meet of either order (the
placement moves `b`'s cells under `a`'s, and the statement reads as it acts); a
meet that implies its rows' gap, or one left to the placement's refusal (the gap
would be said by a statement that doesn't name it, and a missing gap would
surface only at the placement, after the front end has passed the diagram); a
whole mirrored row as `b` (the placement moves only a half with its image); a
meet within one of several frames (the placement refuses it, so the front end
would pass what can't be placed); refusing a port that is pinned and passed
through (the DAC's rows join `vdd` and `vss`, which its wires pin, and a diagram
can't list the ports that it passes where their number follows a parameter); the
expansion finding the ports passed (the front end reads the pins and the
schematic's ports already, and refuses a statement that passes none); naming a
fill exclusion's instances or passive devices (a diagram names rows, and each
instance or passive device stands in its row); a passed pin or a meet's set
named by its instance and port (the expansion never takes a contact's name
apart, and the rows' contacts are the pins as placed); a meet held by the rows'
placement alone (a lowering that places the rows again moves them, and the drawn
cell is what touches); every pin of a port passed, where the port has pins at
its edge too (a pin inside the cell is no place where a parent joins the port,
as the schematic says, and it changes what the checks measure to the port's
pins); of a meet's two pins, one passed (which of the two is a parent's to join
depends on the port's edge, which the schematic states); a keyword that names
the pins to pass (the schematic's edge says it already).

**Picking one of a cell's several pins of a net, or passing some of a port's
pins through, is a script's.** A diagram names one of a set's contacts only as a
part of a half's ("A diagram names some of a set's contacts or gate straps by
their distance from the frame's axis, ..."), so not in a row without an axis: a
lone cell's or a subcell's pins of one net, which the folded cascode's cut
specimen met, or one contact of a row of transistors with no `|`, as the power
switch's column O. And `pass_through` passes a port's pins all, or all those at
its edge. A script takes a pin by its place in `contacts(row, net)`'s list or by
its name, and exports each that it passes (procedural_layouts.md, "Rows of
cells"), and no diagram parent needs either while the SAR ADC's top level, the
block that would, is a script's (the user's decision of 2026-11-23,
proposals/done/expressivity_gaps.md, decision 4). *Rejected:* a part counted
from an end, for a row of cells or a row with no `|` (one word that would close
most of these, which no diagram needs yet); a list of pins in `pass_through`,
which "A row of cells has three statements of its own, ..." rejects as a keyword
that names the pins to pass. It waits for the first diagram parent that needs
one pin of several.

**A symmetry statement's `nets = schematic()` pairs the nets that the
schematic's pairs make each other's images, of the statement's frame; it is
written, never a default.** A diagram has no loop, and a pair for each bottom
plate of the DAC comparator's arrays follows their `bits`, so its `mirror_x`
can't list its nets (proposals/done/stick_hierarchy.md, "A symmetry statement
may take its nets from the schematic"). `resolve` reads `Facts`' images and
keeps each pair of which either net is a net of the frame: of a device of its
rows, a row of cells' instances' connections among them, or of its rails, wires,
columns or straps; each pair once, the lesser net first, so the `Variant` holds
what a written dict would and the checks and the expansion read it as one. A net
that the schematic's pairs give no other image is its own partner, as without
`nets`, and a `schematic()` that gives its frame no pair is refused, as it would
say nothing. `nets` is the dict or `schematic()`, one keyword of two forms.
*Rejected:* `schematic()` as the default (the mirror bank's `mirror_y()`, in a
block that declares a pair, would change its meaning); a pair only where both
nets are the frame's (a net whose image stands in another frame would be its own
partner, and its points would pair with themselves rather than be listed); every
pair of the schematic (a statement speaks of its frame); a dict and
`schematic()` together (one keyword takes one value).

**A passive row's terminals are landed on from their own metal up, anywhere
within it; a capacitor's from over its bottom plate alone, and its terminal b by
no via.** A wire or a strap that joins a resistor's terminal (stick_format.md,
"Passive rows") lands on it anywhere within the terminal's metal, as a landing
on a rail does (a `Via` at the pin, the pad held by the pin's window), or starts
on that metal (a wire from a pin of the terminal), each with a pin of its own;
nothing escapes from a terminal, so it has no escape. Rows strap to tap rows'
rails only, not to a row of resistors' own rail, which is their body. A
capacitor's terminals are its metal above its bottom plate (`m4` on SKY130, `m5`
on GF180MCU), which spans the plate's height, and its row has no rail. The plate
is under them, so a via that lands on one lands from the terminal's metal up
only: its pad below would stand on the plate, shorting terminal a to b or
joining b's plate. Terminal b's metal over the plate's cuts is only as wide as
their enclosure, narrower than a via's pad from it up on both PDKs, which the
lowering refuses by the window; so a via lands on terminal a only, and on SKY130
only, GF180MCU's `m5` being the top metal. A diagram so reaches a capacitor's
terminals by straps on their metal, out of the row to vias beyond the plate's
space ("A row of a capacitor's bound keeps other metal of its bottom plate's
layer the plate's space, ..."), and as that metal differs by PDK, it writes
their layer by PDK. A row of capacitor units' pads are reached so, by straps
over the top plates; its feet, the ends of its legs on the bottom plates' metal,
are left by a stub on that metal to a via beyond the row's bound, which an order
holds there and a wire of a track in the channel on the row's legs' side takes,
the one wire of the row's own frame that takes a passive row's terminals ("A row
of capacitor units is a script's word, ..."). *Rejected:* a via from below that
lands beside a capacitor's plate, as the rows engine's side accesses reached a
terminal (the terminals stand over the plate, and a strap out of the row says
where the via stands).

**A wire or a strap lands on a row of cells' pins as on a passive row's
terminals, a via up from each pin's metal at the pin or the route on the pin's
own layer, never a via down, with no escape; and a row of cells' own track is
ordered against the bands beyond the row, not against the row itself, so that it
may complete over the row.** A join on a row of cells takes every pin of its net
that the rows place, terminals and rails alike (`Contact.kind` `TERMINAL` and
`RAIL`), as a diagram names a pin by its net whatever its kind; each is a pin of
the graph's on the rows' contact, and the route lands on it by a via up to its
layer whose `at` is the pin, which the lowering holds within the pin's metal,
or, on the pin's own layer, stops on it, as on a passive row's terminal
(stick_format.md, "Rows of cells"). A pin above the route's layer is refused at
the join, which keeps the front end's reading of a landing, the route's layer
for certain and those below it maybe, true ("A row of cells is a word of its
own, ..."). A track in a row of cells' `above` or `below` is ordered against the
nearest band beyond the row on each side, as a row of transistors' own track is,
and not against the row's bound: it may complete over the row, as a parent's
metal may stand over a block on `m1` to `m5`, where the cells' shapes are
objects of their own and the blocks' fill gives way to it ("A row of cells'
cells' own shapes on `m1` to `m5` are objects of their layer and their net,
..."), the lowering's solve choosing where, as the buffer's tracks on m4 pass
over its stages. A run that lands on one of the row's pins joins it as before.
Until step 2 of proposals/done/fill_under_parents.md, it was ordered against the
row's bound too, above it from `above` and below it from `below`, on a layer
that a cell of the row filled, but where a straight run of it landed on a pin of
the row's on its own layer, so that the lowering kept the track off the metal
that a child reserved; the user decided that a row's own track takes no such
order (that proposal's Open questions 2), as a statement of the track that
crosses would be the parent's, which they decided against, and the measurement
found none of the blocks' tracks so ordered: `passives_fixture`'s `two_rc` and
`stick_block_test`'s `placing` among the fixtures were. A straight run of a row
of cells' own track that lands on a pin of the row of cells beyond its row on
its own layer, on the pin itself or by a via at it whose bottom is its layer
(`Via.at`), takes no order against that row's bound, as the pin, the child's own
metal, holds it there, as a track of a row of cells' `above` may land on the row
of cells above it, as a track of a row of cells' `above` may on the row of cells
above it, as the pin holds it within that row, though it keeps its orders
against the straps on that row's line, which stand beside its pins at their
height. A row of transistors' own track and a track in `rows` keep their orders
against a row of cells that they land on so, as they reach a row's contacts by
escapes outside its bound and the rows of cells' own tracks are the ones that
lie over cells. Each order is of each straight run of the track's wires, as the
lowering finds them ("A wire or a strap on a cell's rail pin's own layer
continues the rail from its ends, ..."), as each run stands where its rail does;
so are the orders between two tracks and those against the straps on a band's
line. *Rejected:* a via down to a pin above the route (a net's and its partner's
widths would have metal on the pins' layers, which no stage after the front end
checks); an escape and an access, as a transistor's contact takes (a cell's pin
is metal that holds the via, as a terminal is, and has no fixed window); a
join's pins of one kind, its terminals alone (a rail pin is a pin of the net,
and a diagram names pins by net); the order against the row's own bound kept on
a layer that a cell fills (the diagram would have to say which track crosses, a
statement by the parent, which the user decided against); the first piece of a
wire alone in its orders (a continued rail parts a wire into runs, each where
its rail stands, and the others would be ordered by nothing).

**A column on its run's own layer stands on a row of cells' pin, its station the
pin itself where the pin is on that layer, and the lowering holds it within the
pin across; from the pin it may go on over the cell.** A column in brackets with
a row of cells' set may be on the run's layer, which `resolve` allows on a row
of cells' pins alone, whose layers it doesn't know: of the pins in its brackets,
the one that a part in its `over` names, or the only one, its station is a pin
of the graph's on the contact, named as the station is, which the run stops on
as on any pin of its own layer, and where the pin is below, the via at it, up to
the column's layer (stick_format.md, "Rows of cells"). The DAC comparator joins
its arrays' `vss` pins, columns on m2 from edge to edge, to its ground so, a
via1 joining each column to the ground rail continued on m1
(proposals/done/stick_hierarchy.md, "The DAC comparator"). The lowering holds a
pin's window shrunk by the square of each segment's end at it, so the column's
end, and the straight column across, stands within the pin, and a column wider
than the pin is a conflict that names the pin's window and both widths. From the
pin the column may go on over the cell, as a parent's metal may stand over a
block on `m1` to `m5`, kept its space from the cell's own shapes ("A row of
cells' cells' own shapes on `m1` to `m5` are objects of their layer and their
net, ..."). Until step 2 of proposals/done/fill_under_parents.md, on a layer
that a cell of the row filled, the expansion refused at the column one that went
on from the pin toward an edge of the row's bound that the pin didn't reach, as
`finish` refused a parent's metal over the cell's fill but on the cell's own
metal; the refusal went with it. Two columns on one pin each have their station
there, joined by the pin's metal, and take no order between them where they meet
only there, the proof taking them as one conductor by the pin's piece of merged
metal ("The lowering fills the gap between two shapes of one net that its proof
takes as one conductor, ..."), while over a pin below them a via rises to one
column alone and a second is refused. A pin stands for its contact in the
centre's search under the station's name, so that a statement that pairs two
such columns takes its centre from their pins. *Rejected:* m4 straps on the
arrays' pins under m5 columns (on sky130A m4 is the CDAC's own channel metal,
where `finish` refuses a parent's, and m5's 1.6 um width puts its via 2.4 um
above the arrays, which pinned rows can't give); a keyword that asks for the
join (a column on a pin's own layer over the pin touches it, which means nothing
else); a within of the pin's object to hold the column (the pin's window holds
its end, and the column is straight); a column standing between two pins of its
brackets (the run's metal between them would stand where no part of the text
says, the lowering's choice for nothing).

**A wire or a strap on a cell's rail pin's own layer continues the rail from its
ends, each piece on either side of it marked `continues`, as far as the route's
end, the next rail pin that it takes, or a pin on its own layer that it doesn't
continue; a rail pin that stands upright is crossed by a wire and continued so
by a column.** A pin that spans its cell edge to edge, a contact of kind `RAIL`,
lying across (`Contact.upright` unset), that a route takes on its own layer with
no column rising from it, is the rail that the lowering continues ("A wire that
continues a rail continues a tap row's rail or a row of cells' rail pin, ..."):
the expansion makes a pin at each end of it that a piece needs, its source the
rail's contact, `<route>/<contact>.left_end` and `.right_end`, and no pin of its
own, which nothing would meet; each piece left of the rail runs leftward from
its left end, or from the end of the piece before that continues it, each right
of it rightward from its right end, through the columns and the vias between, as
a tap row's rail is taken on to the columns beyond its ends (`joins.rs`), and a
piece between two rail pins continues the left one up to a pin at the right
one's left end, as two stages side by side join their rails on m1. A pin on the
route's own layer that it doesn't continue, a terminal's or an upright rail
pin's, ends a continuation: the lowering takes a pin at the start of a piece
that continues a rail for that rail, so the pieces beyond it, up to the next
rail pin, are plain, at the route's own width. The expansion finds the route's
straight runs by the lowering's own rule, the crate `straight_runs`'s, on its
pieces as the lowering sizes them, a continued piece as wide as its rail is
across: so the rail parts the route into two runs, and a continuation's end at a
pin that it doesn't continue parts it again, where the route goes on at its own
width. `pin = True` exports each run whole, the orders take each, and a column
landed in brackets among the route's sets between two nodes that two runs hold
is refused at the column, as the lowering finds a landing's run by its two nodes
(`Via.on`). A route that takes a rail pin alone, with nothing beyond it, is
refused, as one that takes a terminal alone is. A rail pin that a quarter turn
stands upright (`Contact.upright` set) is crossed by a wire on a track, which
joins it at a pin where it passes, and continued by a column, as the lowering
continues an upright rail up or down alone: a column on its own layer that
stands on it ("A column on its run's own layer stands on a row of cells' pin,
..."), at one station alone and with no run's piece there, continues it from its
ends, as a route continues one that lies across, up from a pin at its top end,
`<column>/<contact>.top_end`, and down from one at its bottom end,
`.bottom_end`, the station's pin becoming the first of them, each piece above or
below it marked, through the column's joins, as far as its end, the next such
rail pin, a piece between two continuing the lower one up to a pin at the upper
one's bottom end, or a pin on its layer that it stands on and doesn't continue;
`pin = True` exports each straight run, as the lowering finds them with a
continued piece as wide as the rail; a column that stands on the rail alone,
with nothing above or below it, is refused, and so is one with a `width` of its
own, as a strap of its own width is that continues a rail. The column is made
before the runs that make its stations, so the expansion continues the rail once
they are made, on the column's pieces in place (`upright.rs`). Each of its runs
stands where its rail does, the lowering anchoring it at the rail's middle, so
the written orders and the withins take each run against what overlaps it in
height, and a `left_of` statement takes each run, while a `most_gap` of such a
column is refused at the statement, as it has no one centre line to hold ("The
expansion states the written order as the graph's orders of the things' own
runs, ..."), and the frame's index lists both of a rail's end pins among the
column's nodes, top to bottom. Nothing lands among a column's nodes by `Via.on`,
so no landing is refused across its runs. *Rejected:* a keyword that asks for
the continuation (a route on a rail pin's own layer means nothing else, and a
plain piece from the pin is the unmarked wire that the lowering's entry
rejects); a piece through the rail, across the cell (the rail is the cell's
metal, which the parent doesn't draw again, and the lowering continues a rail
from its ends); a piece between two rail pins continuing each from its own end
to a point between (two continuations would meet at a point that neither rail
holds, its place the lowering's choice for nothing); refusing two rail pins on
one route (two stages side by side join their rails so); a continuation through
a terminal on its layer, its pieces marked beyond it (the lowering refuses a
continued piece that starts at a pin of no rail, and one across an upright
rail); a landing narrowed to one of the runs that a rail parts (which one, the
text doesn't say); runs found by the pieces' shared ends alone (a continuation's
end parts a run where its width changes, which the lowering's runs hold and the
expansion's wouldn't, so a landing, a pin or an order would name a run that the
lowering doesn't have); continuing an upright rail pin that a wire crosses too,
at the column's station (the station is one node, the wire's stop and the
column's, which the continuation moves to the rail's end, off the wire's track);
a pin of the rail's own at the station besides the end pins (nothing would meet
it, which the lowering refuses as a terminal's pin); the continuation made with
the column's segments, before its stations (only the run that makes a station
knows that it is a rail pin on the column's own metal); the column's first piece
standing for all of it in its orders, as for a straight column (its runs stand
at their rails' middles, so another column may stand left of one run and within
another's width, or a run may stand beyond the order that the first passes).

**A tap row's rail taken on beyond its row is a wire that continues it, to each
column that it reaches beyond its end and to the cell's edge that its `to`
names.** A rail's metal 1 runs on from its end to a column that it lists beyond
the end (stick_format.md, "Rails"), and to the cell's edge on a side in its `to`
("Edges and pins"). The expansion draws each such piece as an `m1` wire marked
to continue the rail (a segment marked `continues`), from a pin of the rail, or
from the landing where the piece before it ends, and to a boundary at the edge:
the lowering puts the pin at the rail's end, in its middle, and draws the wire
as tall as the rail, so that the rail and the wire are one rectangle out to the
edge, which meets an abutting neighbour's rail at the same height ("A wire that
continues a rail continues a tap row's rail or a row of cells' rail pin, ...").
A rail's `pin` exports those wires with the rail, or without a `to` the rail
itself ("A tap rail's `pin = True` with both edges in its `to` is one pin ...").
The lowering doesn't ask a continuing wire to keep apart from what else touches
that terminal, a strap's foot or a landing, which the terminal joins to it with
no gap between them, and where the cell abuts its neighbours it may reach the
edge, as an exported wire may. Only the mark makes a wire continue a rail, and
the lowering accepts it only on a rail, along it. *Rejected:* inferring it from
a wire's width equal to its terminal's (any wire of that width would then skip
the proof and be exempt at an abutting edge); the mark on any terminal (a gate's
contact taken to an edge would then skip the proof and be exempt there); a
method of its own, `Design.extend(...)`, rather than the mark on the IR's wire
(as safe, once the mark is checked, but another shape of API than the one
reviewed); extending the native rail when placing the rows (where the edge is,
only the lowering knows); a wire of `m1`'s least width at the rail's middle (a
notch either side of it, and rails of abutting cells that meet only along it);
starting the wire at the outermost strap's or landing's pin (that pin's window
couldn't hold the rail-tall wire's end: on gf180mcuD the pair's outer source is
nearer the rail's end than half the rail's height); a pin window of its own
beyond the rail's end (the proof would still keep the wire a spacing from the
outer strap, which the rail joins to it).

**A tap rail's `pin = True` with both edges in its `to` is one pin from the
cell's left edge to its right, at the rail's height and as wide as it is across,
of kind `RAIL` to a parent's rows; with one edge, its piece to that edge.** The
expansion exports the rail's piece at its left edge with the rest as its parts
(graph `Export.parts`): its other pieces beyond either end and its pin at its
left end, which is all of the rail's metal; the lowering draws the rectangle
that their shapes cover as the pin ("An export's `parts` are pins of one rail
and segments that continue it, ..."), and `finish` holds a pin to its net's
metal on its layer, which may be several shapes (layout_library.md, "Pins are
the ports of a block's cell, ..."). A parent's rows read a pin that spans its
cell edge to edge as a rail ("A row of cells places the schematic's instances
..."), whose wire on its layer the lowering continues at its width ("A wire or a
strap on a cell's rail pin's own layer continues the rail from its ends, ..."):
so a parent continues a child's supply at the rail's width with no statement, as
the DAC comparator's diagram continues the StrongARM's
(proposals/done/stick_hierarchy.md, "The DAC comparator"), where the parent's m1
ran at m1's least width over the rail when its pins were the two pieces. A rail
to one edge keeps its piece's pin, which spans no cell and is no rail.
*Rejected:* the split export, a pin for each piece to an edge (no pin spans the
cell, so a parent's rows read two terminals, and its continuation runs at its
own width, 140 nm on sky130A against the Python parent's 320 to 500 nm rails); a
form in the diagram per block that asks for one pin (`pin = True` to both edges
means nothing else, and each block that a parent places would have to write it);
a segment drawn over the rail from end to end, whose run would be the pin (the
rail is the rows' metal, which the routing doesn't draw again).

**Everything in a stick diagram is written out, with no shorthand for a mirrored
half or a crossing; a symmetry is a statement, which `resolve` checks, and a
point that it leaves without an image is listed, not refused.** A diagram writes
a symmetric layout whole, both sides of its axis, as a reader still needs both
sides to follow what crosses or stands on the axis (the crossings, the columns
on it, twins such as the folded cascode's `x` and `out`). Its symmetry
statements (`mirror_x`, `mirror_y`, `half_turn`) pair what is written: each
point whose image is written alike becomes a correspondence for the lowering,
and a point that is its own image is held on the axis ("A point that is its own
image is held on the axis"). A diagram's length isn't a cost to cut in itself:
what matters is that an agent can write and edit it, which is the tools' work
(`stick_edit`, and the search for a better track order). A top-to-bottom
statement's pairs of rows of a capacitor, of capacitor units or of resistors
reach the rows' placement too: each two that a `mirror_y`, or a `half_turn`
about the frame's axis, makes each other's images by its band order
(`Judged.lines`, carrying an outward-facing resistor row's `body` rail into
`within` and ordering a resistor row's `body` band above its strips when
`tap = "up"` and below when `tap = "down"`) are a row image of the frame's
declarations (`DeclaredFrame.images`), which the placement holds to be mirror
images as drawn and the rows' pairs' check takes as pictured pairs (rows.md, "A
row's axis mirrors the schematic's pairs."), so one statement says what the
routing and the rows hold; `frontend/symmetry.rs`'s `resistor_images` refuses a
resistor row paired with itself, with its own body rail, with a row of the same
`tap` side (noting the shifted `body` rail and naming which row's `tap` to flip
for inward or outward taps), with a row carrying `|`, or with a row of another
kind; a `half_turn` with a written `about`, which turns about two contacts'
midpoint that the text can't place on the axis about which a passive row is
centred, writes none, nor does a `mirror_x`, and the expansion and the lowering
read the statement as before. A statement speaks of its frame, so a pair in a
frame among several is its frame's image and no more: nothing but the frames'
rails' alignment puts its axis at another frame's height, and the wires between
the frames are the symmetry test's to judge (the user's decision of 2026-12-02,
proposals/done/capacitor_pairs.md, "Several frames"). Its frame's fill follows
it (proposals/frame_fill.md): in a layout of several frames, each frame's strip
of the drawn box is mirrored about its own frame's axes (layout_library.md, "The
drawing program writes a layout of several frames' strips, ..."), so a pair
pictured about its frame's vertical axis (across a row's `|` or in a subcell
with a vertical axis) gets its frame's fill mirrored left to right — whereas a
top-to-bottom pair of resistor or capacitor rows alone establishes only the
frame's horizontal axis height under a whole-frame `mirror_y`; a `mirror_x`
without `within` asks for its frame's fill mirrored so though the frame holds no
pair of devices, as it states the frame's wiring mirrored; and a `mirror_y`
without `within` asks for it mirrored top to bottom about the height that its
correspondence, its own rows of a capacitor, of capacitor units or of resistors'
images and a rail that it makes its own image establish, which the expansion
carries to the drawing by name (`Expanded.frame_fills`), and which the drawing
refuses where none does or they disagree. `resolve` refuses a free end without
an image, as it has no place of its own, and lists the other points that no
statement gives one in its `Variant`, which `stick_check` prints. It lists as
well each free end that the statements pair only with free ends, which places
neither, so that its length is the lowering's choice, not the diagram's (the
current lowering draws it toward its image: a stub where the image lies behind
it, and out toward it, as a crossing's ends that a `half_turn` pairs reach
toward one another up to the opposing vias, where it lies ahead). A block's test
in `framework_tests` pins each diagram's list, merged across its variants, in a
file of its own, `framework_tests/private/stick/<block>_unpaired.commented.txt`,
so that a new asymmetry fails a test and one block's port changes one file. A
statement that compares points but pairs none, which would hold nothing, is
refused at its place, with why: by `resolve` where the text gives none of its
points an image, as a `half_turn` over a lone track whose joins all reach the
row on one side has none (a half turn turns up into down); and by the expansion
where the front end pairs its points but the rows place no point of the partner
net at a mirror place, so that its correspondence comes out empty, as a
`half_turn` that swaps two nets over two channels whose contacts, as placed,
mirror onto the same net's (the front end compares sets by net, without places),
unless something else of it shows: a cell's pin without an image that it lists
(`Expanded.unpaired`), from its sets or from a `pass_through`, a point that is
its own image, or a `mirror_y` without `within`, which asks for its frame's fill
mirrored top to bottom, in a layout of one frame (`Cell.top_to_bottom`) or of
several (its frame's strip): in any frame, as such a statement speaks of its
whole frame (one with `within` beside one that marks the fill marks nothing
itself, and is refused); in a layout of several frames the drawing then refuses
the frame where nothing establishes its axis height. A statement that compares
no point, as a variant's `when` may leave it, is accepted. So, alike, a column
that does nothing: one that no wire, rail or strap lists (`over` only places a
column, and a pin of a row of cells joins one through the wire or strap that
lists it) is drawn only from edge to edge, and only with a `pin`, as a net that
the cell passes through, whose net its export names ("The lowering takes the net
of a graph's component from its terminals, or, where it has none, from its
exports"); without one it is floating metal, and the front end refuses it at its
place, in each variant where it holds, naming what would join it, a pin where
its net is a port of the cell (a subcell's pin of a net that crosses no cut is
refused), or dropping it. *Rejected:* leaving that column to the lowering, which
refused it only by its graph's points, without the text's place (its "exactly
one named net"), after the expansion; making it a pin by default (a column that
the author forgot to list would become a pin that no parent asked for); a
mirrored half generated from the other by a statement, which saves lines but not
reading (above), and makes a diagram no easier to write than tools that edit it
whole; listing a statement that pairs none rather than refusing it (it was
listed only while the low-offset OTA had two such `half_turn`s; a statement that
holds nothing tells a reader of a symmetry that the drawing doesn't keep, and
the expansion, which skipped an empty correspondence in silence, left one that
the front end pairs unlisted, as the low-offset OTA's and the mirror bank's
net-swapped `half_turn`s); the expansion refusing every empty correspondence
(the cells' pins without an image that a statement lists already show it, as the
expansion lists them rather than refusing them, and a whole frame's `mirror_y`
marks its frame's fill); the exemption of a whole frame's `mirror_y` kept to a
layout of one frame (it left a frame among several no way to ask for its own
fill, which the cell's one flag couldn't give it); a frame's axis height guessed
as the middle of its rows where nothing establishes it (usually right, but
unchecked, and a wrong axis fails the symmetry test with no hint why); refusing
a point without an image (it is the construction's, not an intent's shortfall,
which the symmetry test judges); refusing a free end that no statement places
(all eight blocks' diagrams that write `end()` have such ends: 38 in the survey
of every variant that each block builds, 36 in the variants that framework_tests
pins, the double tail's two further `clk` ends standing only where its `plain`
holds; the OTA's and the Miller OTA's inputs, the ibias stubs, and the crossings
of the StrongARM, the double tail, the folded cascode and both preamplifiers; a
refusal would rewrite every block, and what it would demand, a place in the
text, isn't missing: the lowering lengthens or shortens such an end, and the
crossings' lengths balance their parasitics, so the listing marks it for a
reader without calling it negligible); making a `half_turn` pair across
directions (a point's image keeps its metal's directions mirrored, which every
statement reads alike; a statement that keeps up and down is `mirror_x`).

**`resolve` judges a diagram's symmetry, its orders and its shields on the text
alone, without distances, and leaves what needs them to the lowering and
`finish`.** The front end knows no distance, shape or gate. A point is a line
and a place on it, where the written order puts it: a column, a net's contacts
or gate straps in a row or a half, a rail's end, an edge, or a free end. A free
end's image is found through its wire's image, the partner net's wire on the
image track; whether the free end's mirror place is free on its track needs
distances, so it isn't judged. A column's metal runs from the highest line that
joins it to the lowest, and on to an edge in `to`, and at each landing through
the layers from what it lands on to its own. Orders, shields and `clear` are
judged where the text binds them: two columns of one frame whose metal on one
layer overlaps in height, every two tracks of a frame, a row's own among them,
both with wires on one layer, which the text alone binds ("A diagram's orders
narrow the lowering's choices and never keep a layout legal, ..."), a shield's
metal where its side of the column is so bound, and a wire's stretch that it
certainly runs; other pairs are the lowering's and `finish`'s. stick_format.md,
"Symmetry" and "Each variant checks", states the rules. *Rejected:* judging with
the rows' widths (`resolve`'s facts hold none; a column between two bands' ends
that only the widths order is the expansion's to refuse on the placed rows, "The
expansion takes the front end's judgements of the text from the `Variant`,
..."); refusing what it can't judge (a diagram that draws would fail).

**A point that is its own image is held on the axis.** The expansion pairs each
point with the point at its image; a point on a statement's axis (at its centre,
for a half turn), whose net is its own image, is paired with itself, a
correspondence that the lowering keeps as for any pair (`2 a` about the centre),
so it stands on the axis: a via on a gate strap that lies across the axis, or a
join with a column that the statement pairs with itself (stick_format.md,
"Symmetry"). A free end isn't, as only another image holds an end ("A wire's
free end, `end()`, needs an image under a symmetry statement, ..."). Without it,
a point on the axis whose wires are as long on either side, as the StrongARM's
clock column's via on a track between its mirrored gates, stands where the
metric solve's tie-break puts it, which the rows' gaps move (its README, "The
rows' gaps"). A point on the axis is held on the grid's points only: where the
axis falls between them, as about two contacts an odd number of grid steps
apart, the reflection has no solution on the grid, which the lowering refuses,
naming the point, rather than standing it half a step off as before. A point on
the axis that lands on contacts that the rows put off it fails as contradictory,
the correspondence naming the point "its own image", and the conflict says where
the axis stands, which it reaches only through a chain of rows (stick_format.md,
"The symmetry statements and their listed points"). *Rejected:* leaving such
points to the tie-break (above); a pull toward the axis in the objective, as a
free end has toward its image (among the objective's optima the tie-break still
decides); a statement per point that it stands on the axis (the symmetry
statement already says so); the front end refusing such a point before the
lowering (whether a via's pad in its contact's window keeps it off the axis
depends on the rules, which the front end doesn't have, as for contacts too near
for a via each).

**`mirror_y` takes `columns = {a: b}` to pair two distinct columns at one x;
columns not written stay their own images.** In a top-to-bottom stage (`fd_ota`
and downstream blocks), each half has its own columns on its own mirror-image
nets above and below the horizontal axis (`op_c` on `op` above, `on_c` on `on`
below, and edge pins `fp` and `fn`). Previously `mirror_y` accepted no
`columns`, so a column paired with its partner only by accident when bracketed
on a single contact (`[contacts(...), op_c]`, where the contact's via becomes
the column's station), while a column beside or between contacts was listed
unpaired and left free to drift across x in the lowering, breaking capacitance
symmetry. With `mirror_y(columns = {a: b})` (right after `nets`, matching
`mirror_x` and `half_turn`), `{a: b}` pairs two distinct columns of the
statement's frame at one x, mirrored in y, inside the statement's existing
`Transform::MIRROR_Y` correspondence (requiring no lowering change, while
automatically sharing via `mirror_groups`, `contact_cuts`, `order_terms`, and
joining step 2's existing `AxisHeight.correspondence` source for top-to-bottom
fill). Columns not named in `columns` stay their own images
(`s.column(c).unwrap_or(c)`): unlike `mirror_x` and `half_turn`, `mirror_y`
preserves x, so a vertical trunk spanning the axis is naturally its own image. A
self-pair `{c: c}` on `mirror_y` is refused at `resolve`, as unwritten columns
are already their own images and `mirror_y` has no vertical axis to pin `c` to.
A column paired in `mirror_y`'s `columns` neither falls back to `end_image` nor
pairs with `end()`, while unlisted columns keep `end_image`'s fallback.
`checks.rs` checks that every column in `symmetry.columns` belongs to the
statement's frame, enables `over_parts` for `mirror_y`, and checks only
effective `mirror_y` pairs (pairs that actually match at least one point pair,
including matched top/bottom column boundaries) against the bound partial order
(excluding two single-station columns landing only on one row of cells) and
effective `left_of` statements (whose items are guaranteed to emit orderable
metal on a selected layer, leaving flush cell-pin stations and columns that a
continued upright cell rail pin may split into separate runs to the expansion),
both directly and transitively across `mirror_y` statements in a frame.
`expansion/symmetry.rs` emits matched top/bottom column boundary nodes in
`Correspondence.pairs` for explicit, distinct pairs of `mirror_y(columns = ...)`
(lowering already skips y across top/bottom edges while equating x; leaving
`mirror_x`, `half_turn`, and unlisted `mirror_y` columns unchanged), falls back
to any taken native pin `(pin, pin)` when a track-only `mirror_y` (`free = [Y]`)
has no `|` row to supply `Correspondence.about`, and anchors a free-`y`
`mirror_y(..., about = track)`'s centre to the named track's single drawn height
component (grouped by horizontal segments, `Via.at`/`Via.on`, same-source pins
on `track` or continued horizontal rails, zero-distance `y` constraints from
`most_gap(..., ..., 0)`, and `mirror_x` pairs) when that track has no matched
point, refusing when the track draws no wire or several separate horizontal runs
that Stick does not hold at one height. `expansion/orders.rs`'s
`check_x_equalities` runs after `correspond()` over the emitted x-equality
classes of single-`x` nodes and vertical runs (uniting vertical continuations of
one placed rail pin while keeping different rails' classes apart), refusing
emitted `LEFT_TO_RIGHT` cycles and placed band-end conflicts without falsely
refusing ineffective column pairs or absent-metal `left_of` statements. When a
`mirror_y` leaves an unlisted column point unpaired despite a matching unpaired
column of the partner net at the image line (matching layers, mirrored
directions, `pin_end`, and validated by recomputing images under the proposed
`columns` mapping — individually and jointly when multiple pairs are suggested —
against free-end image preservation, bound order, transitive and multi-class
order checks against the frame's effective `mirror_y` equalities,
`widths_alike`, `unordered_alike`, `over_parts`, via `cuts`, `part_cuts`,
`heads_alike`, `no_end_pads`, and `strap_widths_alike`), `Unpaired.hint`
(printed by `stick_check`, and appended to `pairs_none` when all compared points
are such columns) suggests `columns = {a: b}`. Procedural layouts (`.stk.star`)
need nothing, as `image(..., kind = "mirror_y")` and
`correspondence(..., kind = "mirror_y")` already emit the same
`Transform::MIRROR_Y` correspondence (proposals/frame_fill.md, step 10).
*Rejected:* keeping the status quo with one `most_gap(a, b, 0)` per pair (cost
five to seven statements in downstream blocks, does not mirror y or join via
mirror groups and open-order symmetries, and leaves every column point listed
unpaired); documenting the bracket form (`[contacts(...), col]`) alone (works
only on a single contact, fails beside or between contacts or on rails and
straps, and still leaves the column point listed unpaired); requiring every
column under `mirror_y` to be listed in `columns` like `mirror_x` (breaks every
existing `mirror_y` diagram and forces spanning supply trunks to write
`{vss: vss}`); accepting `{c: c}` on `mirror_y` as a no-op (redundant with the
unwritten default and a trap for authors expecting `mirror_x(columns = {c: c})`
to pin `c` to x = 0); keeping distinct `mirror_y(columns = {a: b})` pairs exempt
from `unordered_alike` (lets the partner column's bound order silently defeat
`unordered` on equal-width image bands) or refusing differing band sides in
`resolve` (`resolve` knows no band widths and would reject valid unequal-width
bands, which `ends_as_placed` accepts).

**A wire's free end, `end()`, needs an image under a symmetry statement, which
holds it; the rest of its length is the lowering's.** `end()` as a wire's first
or last join ends the wire at nothing (stick_format.md, "Free ends"). It needs
an image under one of its frame's symmetry statements, a join with a column that
the statement doesn't pair or another free end of the partner net, or `resolve`
refuses it, in a frame with no symmetry statement too; the correspondence holds
it there. The intent is the schematic's `ParasiticSymmetry`: an end lets a net
run on another net's track as far as that net's image does, so that each side's
column meets the tracks its mirror image's does, as the crossing on four tracks
does with its stubs ("Nets that cross the axis cross on four `m2` tracks, ...").
Without free ends that crossing couldn't be drawn: every wire would end at
something, since a free end has no position and the lowering shortens it to its
column, and commit 38da53a99's "four-track" variants of the StrongARM joined the
outer tracks by columns instead. The lowering draws each end as near its
counterparts as the orders allow (`Junction(reaching=True)` in the IR, whose
wire isn't in the length objective, and a term for its distance to each
counterpart along its wire), so that the order between the end and what faces it
sets where it ends: where the image lies behind the end, back toward its wire's
last join, a stub; where it lies ahead, out toward it. A free end's image is
found through its wire's image (stick_format.md, "Symmetry"). With the
correspondence alone, the length objective shortened the StrongARM's outer stubs
by moving their images, the steps, away from the axis, past the trunks to 0.61
µm from the gates' columns on gf180mcuD (drawn without the middle tracks' stubs,
which only the half turn holds), and the facing order never bound; with the
pull, the steps and the stubs end with the rows engine's gaps, on both PDKs. An
end whose only images are other ends (the middle tracks' stubs, which a half
turn pairs) is held too: the two approach each other until an order stops them,
and the end is listed, as nothing in the diagram places it ("Everything in a
stick diagram is written out, ..."). Nothing else holds an end: no statement
bounds its length, or places it against a clearance rather than at an image (the
user's decision of 2026-11-23, proposals/done/expressivity_gaps.md, decision 2).
A crossing's run between two columns is bounded through them, by `most_gap` of
its columns ("`most_gap(a, b, length)` holds two columns' centre lines at most a
length apart, ..."), and a run to a free end is not. The cost is bounded where
it was found: in the folded cascode's cut specimen, whose subcell solves its
crossing alone, the input crossing's runs grew from 7.05 to 11.86 µm and its
free ends shrank from 4.33 to 1.74 µm, so `bp` couples 0.703 and 0.576 fF to
`inp` and `inn`, which `folded_cascode_cut_test` holds within 0.135 fF; and the
double tail's crossing, whose ends no `mirror_x` of one track places, as their
mirror places stand inside the other output's run, passes its symmetry check. A
statement waits for a block whose symmetry check fails on an end that nothing
places. *Rejected:* a gap statement that names an `end()` (an end against a
clearance needs a least distance from the end to a shape, which the IR's
distances don't state); an end that reaches its neighbour, without an image
(where it ends would be whatever comes next on its track, which the text doesn't
place, and nothing would tie it to the intent: the symmetry check couldn't see
an end that mirrors nothing); implicit image completion, the expansion adding
the stubs that a column's image needs (the diagram would no longer show all its
metal); naming the rows engine's construct (`crossing(outp, outn)`: its geometry
would be hidden from the text, the view and the edit tools, and the format would
have a second vocabulary for what wires can say); the correspondence without the
pull (above); the end's wire in the length objective (for two ends that are each
other's images, the pull and their wires' lengths cancel; the geometry then
matches only because the metric solve's tie-break minimizes the pull's variables
first, before any coordinate: "The metric solve breaks its ties in the graph's
order"); refusing an end whose only image is an end (the middle tracks' stubs
have none other).

**Nets that cross the axis cross on four `m2` tracks, between two that are
mirror images.** Two nets that swap sides can't be mirror images of each other
where they cross the axis: the axis is its own image, so both would have to
cross it at the same places on the same layers. Crossing once, on two tracks at
different distances from the rail of the tap row below, gave the StrongARM's
outputs up to 16 % different capacitances to vdd and to vss. So each pair
crosses on four tracks of its own, as the rows engine drew it, with wires that
end free ("A wire's free end, `end()`, needs an image under a symmetry
statement, ..."): one net runs on the lowest from its left column to just short
of the axis, steps up to the second track there and runs on it across the axis
to its right column; the other does the same turned half a turn, from its right
column on the highest track, down to the third just right of the axis and across
it to its left column. Each also runs on the other's tracks from its columns
towards the axis, ending clear of the other's step, so that each side's column
meets the tracks its mirror image's does. Neither passes the other (each crosses
the axis on a track of its own), so it is all `m2`. The four tracks turned half
a turn, with the nets swapped, are their own image, and the lowest and highest,
next to whatever is below and above the crossing, are mirror images, apart by
`m2`'s spacing at the axis; only the middle two and the steps aren't, and they
are a track further from what is below and above. So what stands just below the
crossing stands below its lowest track, and what stands just above, above its
highest. A frame's written order keeps its tracks' wires apart, not their joins'
pads, so a via below whose pad rises past its own track may stand beside the
lowest track, that track's wires ending short of it and the steps moved out with
them, leaving the via facing a middle track that one net alone crosses on. The
lengths' level does that where it saves height
(proposals/done/lowering_objective.md, step 7): Ledare's Stick crossings on
sky130A differed by up to 3.4 times the symmetry test's tolerance, the latch
below its resets beside the clock's via stack, the quads' outputs' crossing
beside the inputs' pin vias. So a diagram states
`above(lowest, via, layers = ["m2"])` for each via just below a crossing, and
`above(via, highest, layers = ["m2"])` for each just above it, as the crossings'
cases do: on `m2` alone, since on every layer it would hold the vias' `m3` pads
apart too, which never face each other across x (the quad 210 nm taller). In the
latch, whose clock via faces no wire in the crossing's columns, the order stated
the other way round fails too, at 1.86 times the tolerance. In the rows engine's
drawings, whose columns of nets that cross kept 0.89 µm (GF180MCU) and 0.675 µm
(SKY130) from the axis, the StrongARM's outputs' capacitances differed by at
most 0.50 (GF180MCU, to vss) and 0.36 (SKY130, to vdd) of the symmetry test's
tolerance, and in the engine's drawings of rows_check_test's cases (a latch, a
latch below its resets, so that the clock's track is just below the crossing, a
cross-coupled quad, and two quads sharing their loads, with three pairs
crossing), which Ledare's crossings cases now draw from diagrams
(`ledare/layout/stick/cases`), by at most 0.51 (GF180MCU, between the clock and
an output in the latch below its resets). In the preamplifier's rows-engine
layout (`blocks/preamp`, drawn otherwise since), a cross-coupled quad whose
inputs and outputs both crossed above its top tap row, they differed by at most
0.58 (GF180MCU), in the inputs' capacitances to vdd: the inputs' crossing was
the lower one, next to the tap row's rail. Several pairs cross one above the
other, each on four tracks of its own, so that each net's two tracks are as near
its image's as can be. That was rejected while the crossings passed under each
other on `m1`, when the pairs' couplings to each other differed by up to 0.83 of
the tolerance; on four `m2` tracks, each pair's lowest and highest tracks are
mirror images, so pairs next to each other couple as mirror images (in the two
quads, with three pairs, within the 0.51 above). The cost is the four tracks per
pair: 1.0 fF (GF180MCU) and 0.7 fF (SKY130) more capacitance on each of the
StrongARM's outputs, almost all of it between them, and decisions 7 to 10 %
(GF180MCU) and 4 to 7 % (SKY130) slower post-layout, than with one crossing; in
the preamplifier, with the sizes it first had, 1.5 % (GF180MCU) and 3 % (SKY130)
of the post-layout bandwidth. *Rejected:* one crossing (above); a crossing on
two tracks that twists at the axis, each net on the lower track on one side and
on the upper one on the other, which leaves one net to pass under the other on
`m1` between vias either side of the axis (`m1`, nearer the substrate, has twice
the capacitance per area of `m2` on GF180MCU: the outputs differed by 0.11 fF to
vss, 6.1 times the tolerance, whichever track the `m1` ran along, and by 0.09
fF, 4.3 times, on SKY130); two such crossings joined in parallel, the second the
first turned half a turn with the nets swapped, so that each net passes under
the other once (how they crossed at first: the StrongARM passed, but the lowest
and highest tracks each had one net's `m2` across the axis, so that a net just
below the crossing coupled more to one than to the other, 1.2 times the
tolerance on SKY130 for the clock in the latch below its resets and for the
loads' gates in the quads; it cost 1.2 fF on SKY130's outputs, and decisions up
to 14 % slower; and its variants were worse: the second crossing the first's
mirror image rather than turned, 1.1 to 1.9 times the tolerance, or only near
the axis, 0.65 of the resistance's tolerance for as much capacitance); `m3` for
one net's crossing (ports' columns run through the channel, such as the
StrongARM's clock on the axis on GF180MCU and its inputs' 0.58 µm from it on
SKY130); a spare track between the crossing and the tracks below it instead (it
only weakens the coupling to what is below the crossing, for a track too);
several pairs' crossings nested, each pair's outer tracks as far below and above
the middle of them all as its inner ones, so that turning them all half a turn
turns each pair's crossing into itself (how they crossed while both columns of a
port that crosses were pins; with one pin, an outer pair's nets join their
columns six tracks apart, and in the quads their resistances differed by 2.35
ohms on GF180MCU, more than the tolerance); three tracks (both nets would cross
the axis on the middle one); eight tracks per pair in a common-centroid order,
which would cancel what is below and above to first order (what remains is
already well within the tolerance).

**No statement holds two tracks at mirror heights where what leaves them leaves
both the same way.** A `half_turn` pairs points whose metal leaves them in the
turned directions (stick_format.md, "Symmetry"), so it pairs no point of two
tracks where their metal leaves both the same way, as at a column's end or a
row's contact that escapes toward one row, and holds nothing where every point
of theirs is such; a column that lands mid-run, its metal leaving both ways,
still pairs, as the low-offset OTA's `[x1, out1]` does (its README). The mirror
bank's output crossing is such a pair: on both its `m4` tracks the outer column
runs down and the inner one up, and the lowering stands them 307.5 nm either
side of the middle channel's centre on sky130A, and 595 nm above and 645 nm
below it on gf180mcuD (its README, "The layout drawn"). So is the low-offset
OTA's channel whose two tracks' contacts escape to one row, which its half turn
leaves out (its README). Both blocks pass their symmetry checks (the user's
decision of 2026-11-23, proposals/done/expressivity_gaps.md, R6 and R54).
*Rejected:* a statement of two tracks' heights by name (it would pair what the
rule of directions exists to refuse, a point with one whose metal leaves it
another way); loosening that rule (every other pairing relies on it). It waits
for a block whose symmetry check fails for want of it.

**A group in several rows across a derived gap is declared symmetric top to
bottom.** Where a matched group's rules place its members across y (common
centroid, dispersion) and they stand in several rows in unequal shares of their
places, a gap between those rows that the lowering derives moves their centroids
apart, unless a symmetry statement that turns the rows top to bottom
(`mirror_y`, `half_turn`) and pairs points keeps it the image of a gap that
moves them back: the mirror bank's middle rows' statement alone let 3.6 µm units
on GF180MCU put its middle pair 35 nm off the array's middle, which only the
matching test at that size found. The expansion refuses it, naming the group,
its rows and the gaps (stick_format.md, "The symmetry statements and their
listed points"): it sums the members' shares below each gap and its images under
each statement, which must be equal, taking a statement that pairs points to
keep the gaps within its lines images, as the mirror bank's full one does, which
the lowering holds equal, a pinned one among them holding the others as wide as
it is placed ("A gap between native rows is pinned, ..."). Where frames stand
side by side, a gap between a frame's rows moves its rows away from its aligned
row against every other frame's (those below it where its aligned row stands
above it, else those above it), and a gap between frames moves the frames right
of it across where the lowering derives it, or any gap that moves it, as the
rules set a pinned one again at the frames' new heights (a gap between frames
before it, or between the rows of a frame up to the one after it), so the
expansion refuses a group whose members stand on its two sides in unequal
shares, naming those gaps, which no statement pairs (symmetry across frames
waits for a block that needs it, proposals/done/composition.md, decision 6). The
check is one implementation (rows/centroids.rs, `placed::centroids`), which the
expansion and the procedural layouts' host each feed and word: the host after a
script's run, the gaps that its `alike` statements hold equal moving together,
as the images that a diagram's statements keep, each refusal at the first
member's row. A row counts what stands in it
(proposals/done/parallel_passives.md, step 3a): a row of transistors its
pattern's places, a row of capacitor units its units, a row of a capacitor its
units, and a row of cells, of a script or a diagram, each subcell's subtree's
units of each capacitor, its part's count or every unit of one that it draws
whole, and fingers of each MOSFET that it draws, fingers times multiplier, as a
MOSFET stands whole in one drawing and the guard reads each member's share of
its own count; so where a drawing's subtree holds every unit of a group, a block
or a subcell that places tiles, a gap between its rows of tiles that the
lowering derives is refused where the members stand on its two sides in unequal
shares, as between two rows of units. A subcell whose subtree holds some of a
group's units and not all, a group of capacitors or of MOSFETs, states every gap
between its rows and places one frame, refused at a script's `place_rows` or a
diagram's expansion, naming the group, its count and the free gaps, the two
front ends finding such a group by one calculation of the shared guard's
(`placed::centroids::partial`) and each wording it at its own place: its own
guard can't judge such a gap, which moves its rows and every row beyond it in
its placer, which it doesn't see, and its placer sees it as one count; a pinned
gap moves nothing. So a tile is pinned, and so is a subcell that places tiles of
one member where another's stand outside it, as rows of units in unequal shares
are pinned already; one whose subtree holds none of a group's units is as
before. So `current_dac_bits`, whose slices each draw one source of its sources'
precise group, pins each slice's gaps, and its block's gap from the reference
row to the slices, at the widths that its lowering solved, its drawing
unchanged. A group of resistors is left unguarded, across subcells as in one
drawing: no row of resistors is counted, by the host's guard or Stick's, so a
group of resistors in rows on two sides of a derived gap passes in one drawing
today, and a guard of resistors across subcells would come with one of resistor
rows. Stick's expansion counts a diagram's rows as the host counts a script's,
from what it is given: a row of cells' subcell's part, which the diagram's
resolution carries with a subcell's own part (`Variant.callees`,
`Variant.part`), and each device's fingers or units from the circuit
(`Facts.units`), so the two front ends keep one guard. *Rejected:* measuring the
centroids in each draw (the matching test does at the block's own sizes; the
check holds at every size that the statements do); leaving the gaps between
tiles to the matching test (the check holds at every size that the statements
do, not at the one drawn); pinning only the subcells that draw a capacitor in
part (a subcell that holds all of one member through its callees has a gap that
moves that member against the others outside it); a part that states its free
gaps, each with the units beyond it, for its placer's guard to judge (a gap in a
subcell moves more than its own rows, as its row of cells stands its cells by
their finished boxes, so its review found it sound only for a subcell alone in
its row of cells, turned no quarter, drawn within its outer rows, unable to move
across x and of one frame, which spares no existing layout, and it refuses more
elsewhere; left for later); guarding capacitor groups alone (a group of MOSFETs
split across subcells would pass unguarded, as `current_dac_bits`' sources did,
where one drawing's rows of transistors hold the same group); requiring a
statement of every group in several rows (members in equal shares, ABBA over
BAAB, keep their centroids together whatever the gaps); exempting a pinned gap
between frames (the rules set it again where the frames' heights change, and a
group whose MN2 such a gap moves 1.4 µm towards MN1 passed); taking any
statement over the group's rows (one that pairs nothing, or about another
middle, or over rows unlike their images, holds nothing).

**A `Document` is only of a text that reads: reading refuses dangling names,
wrong kinds, formulas that don't type and unused names.** Every function after
`read` takes a checked tree. An editor defines a formula at its first use and
removes it with its last, and offers only references of the kinds that a
position allows; whether deleting a thing that others name refuses or removes
the references too is the editor's question. A note is a `why`, which stays with
its entry through the formatter, and a blank one is refused, as the statements'
check refuses it. *Rejected:* a `Document` that holds any text that parses, with
dangling names and wrong kinds for later checks (every function would handle
broken trees, for an editor that need not make them). A diagram's and a
subcell's notes are their docstrings ("A subcell is a top-level `def name():` of
its block's diagram, ...").

**Stick diagrams, drawn schematics, benches and specs keep leading `#` lines as
a file comment in the document model.** A file comment has a stable place above
the first statement, so both the formatter and a model editor can save file-wide
text such as a license notice. The model stores the text after an optional
separator space. Canonical printing supplies that space on nonempty lines, keeps
the lines in order without wrapping, trims indentation before the marker and
trailing horizontal whitespace, and writes one blank line after the comment. A
bare `#` preserves an intentional separator. Stick's derived sources omit the
file comment so that a comment edit leaves their text unchanged. *Rejected:*
general inline and standalone comments after the first statement starts, which
would need to be attached to model nodes to preserve their placement through
edits.

**A subcell is a top-level `def name():` of its block's diagram, of no
arguments, whose body is its docstring, its formulas, then `return layout(...)`,
called exactly once as a row of cells' pattern, `cells(name())`, and read by
Python's function scope; the file's and a subcell's notes are their
docstrings.** The user's decisions 05 and 18 to 23 of 2026-11-21
([proposals/done/stick_hierarchy.md](../../proposals/done/stick_hierarchy.md),
"The user's decisions"), whose rules
[stick_format.md, Subcells](../../stick_format.md#subcells) states. One file
keeps a block's layout one document, which an editor edits without BUILD files,
which are Starlark rather than data and can't be edited in every case; and `def`
is Python's own way to write a scope, which every reader knows.

- **Scopes are Python's.** A subcell's formulas and labels are its own, and its
  names, its `when`s' included, name its own formulas first, else the file's
  top-level ones, wherever the file binds them; a top-level formula that it
  names reads the top's names alone. So the reader resolves each name by its
  binding (`read`; `Subcell.globals` lists the top-level formulas that a subcell
  reads, transitively, in the file's order), and the evaluator by its scope
  (`formulas::Evaluator::enter`), and each variant's switches are per scope
  (`Switches::subcell`). A name may shadow one of the top's, as Python allows;
  within one scope a formula and a label may not share a name, and a formula is
  used below its binding, as at the top. A subcell's name shares the top's
  namespace, and a call is looked up as a name is: in a subcell that binds the
  name itself, a formula or a label of its own, the call names that, no subcell,
  and is refused at it, as the subcell's derived source, which prints its own
  formulas at its top, refuses it too, so that the whole file's reader and the
  derived source's never disagree on what a call names.
- **The call is a subcell's one place:** a row of cells' whole pattern, its
  `mirrored` and `turned` naming the subcell, which stands alone in its row.
  Each subcell is called once, from the block's own `layout(...)` or another
  def's; one called twice, or never, a call of no `def`, and a cycle are
  refused, so the calls are a tree, whose levels the block's `subcell_depth`
  bounds ("A subcell's part is a cut of its block's circuit, ...").
- **Each variant checks a subcell against its part,** a cut of the block's
  circuit, and the call tree whole ("A subcell's part is a cut of its block's
  circuit, ..."). A row of cells that calls one places no instance: its contacts
  are the subcell's pins by net, those that it makes and the ports that its
  `pass_through` passes, in `resolve` and in the build that judges a merge
  alike.
- **Drawn where a directory is given:** `stick_declarations`, a block's first
  Stick action, refuses a diagram with a subcell at each `def` where it is given
  no directory for its subcells; the build gives it one and draws each subcell
  by a chain of its own ("A diagram's subcells are drawn by chains of their own,
  ..."), and a tool that draws in its process gives it one too and draws them
  alike ("A tool that draws a diagram block at parameters that no target
  declares runs the same steps in its process, ..."). The refusal stands there,
  and not in the front end, so that `stick_check`, the formatter, the track
  edits and the front end's own fixtures read and check a diagram with subcells
  whole.
- **The printer** prints the file comment, the file's note, the formulas, the
  subcells with two blank lines around each, then the layout. It prints a note
  as `"""..."""` where that reads back as itself, else by the prose rule of a
  `why` ("A long `why` is printed as a wrapped `"""` block where that is
  lossless, ..."). **A track edit names its scope** (`stick_edit --subcell=`)
  and rewrites references within it alone.

*Rejected:* separate files with `ledare_subcell` targets that the block lists
(an editor of a block's layout would edit BUILD files; and Bazel needn't know
the subcells before it reads the file, as `map_directory` expands their chains
at execution time); separate files named by `subcell("x.stk")`, listed or
globbed in the BUILD (a file to create and list per cut, each repeating the
formulas that it uses); labelled sections with local labels,
`comp := subcell(...)` (Python's `:=` binds in the enclosing scope, so local
labels would read against Python), or with one namespace (every label in the
file would collide); nested defs (Python lets an inner function read its
parent's locals, which a subcell, solved alone, can't); a schematic of a
subcell's own (moving a cut would change the netlist, the device names, the
simulations and the spec); the file's order as the subcells' order (the calls
say it, and defs come in any order, as Python's functions do); a local name that
may not shadow a top-level one (Python allows it, and resolving by binding keeps
each name one thing in its scope); `#` comments as notes (`print` couldn't keep
them in place). A def in another file, `load("x.stk", "name")`, is a later
extension.

**A subcell's part is a cut of its block's circuit, found in each variant from
what the subcell draws, whose crossing nets are exactly its pins; one front end
checks the call tree whole, and writes each subcell's chain's inputs from its
derived source.** The user's decision 21 of 2026-11-21: a subcell has no
schematic of its own, so moving a cut changes neither the netlist, nor a
device's name, nor the simulations or the spec
([proposals/done/stick_hierarchy.md](../../proposals/done/stick_hierarchy.md),
"What a subcell is drawn and checked against"); the rules are
[stick_format.md, Subcells](../../stick_format.md#subcells). A procedural
layout's subcell has the same part, of the same message, its cut read from its
declarations rather than its metal ("A script's subcell is a call of a top-level
function that a row of cells places, ...", under Procedural layouts).

- **The part** (`stick_frontend::Part`, model/part.proto) is found from the
  whole call tree's drawings in the variant, each subcell's after those that it
  calls: it owns the devices in its subcell's rows and the instances in its rows
  of cells, and what its callees own, and its ports are each net that something
  that it owns joins, a device, an instance, its own metal (a rail, a wire, a
  column, a strap) or a callee's pin, where something on the other side joins it
  too: a device or an instance that it doesn't own, the metal of the block's own
  layout or of a subcell outside its cut, or a port of the block. Both sides'
  metal counts: a subcell's tap rail of `vss` is a piece of `vss` that its
  parent must join, and a block's tap rail of a net that the subcell's devices
  alone join is a piece that the subcell must give it a pin to join. A callee's
  pins stand for all that it joins, as a net inside it alone crosses no cut of
  its caller's either. A part has a real axis where its layout is one frame with
  a row whose pattern has a `|`, on which the rows' placement aligns its rows,
  or with a row of cells that calls a subcell whose part has one, not turned a
  quarter, which the row stands on its own axis: a callee's axis is its
  caller's, composed level by level, and a placer of a pair has one only so,
  since `check_pairs` counts a subcell's pairs only about its part's axis.
- **Its level** is its depth in the call tree, 1 where the block's own layout
  calls it, which the variant's levels and the file's agree on, as each subcell
  is called once. The block bounds it, `ledare_block(subcell_depth = ...)`, as
  Bazel declares each level's template at analysis, before the file is read:
  `stick_declarations --subcell-depth` refuses each call whose subcell would
  stand deeper, at the call, naming the depth that the block needs
  (`stick_frontend::beyond`, the crate `cuts`' `Calls::beyond`), from the file's
  calls in every variant alike, so that one variant's `when` neither hides nor
  shows the refusal. `stick_check`, which knows no block, checks any depth.
- **A subcell is resolved against the block's whole circuit with its part's
  ports as the ports** (`Facts::of_part`): its `pass_through` passes those, and
  its pins stand at no edge of the block's. A subcell pins, or passes through,
  each port and no other net, so its pins are its part's ports, which its
  callers' rows of cells take as their contacts. A derived source takes its
  boundary from its part, which the file's front end found from both sides of
  the cut, as the derived source alone can't.
- **A part names nothing of the drawings outside its cut, but which nets cross
  it.** The part is an input of each of the subcell's steps, its rows, its
  expansion and its drawing (layout.bzl's `_diagram_subcell`), so a parent's
  thing named in it, by its label or its track's, would draw the subcell again
  on an edit of the parent's alone, whose source, declarations and statements
  are byte for byte as they were (stick_declarations_test.rs's rename of the
  block's track and its added line, which leave every subcell's outputs so).
  Which nets cross the cut, the part's ports, are the parent's to change: its
  metal on a net that reaches the cut makes a port, which the subcell then pins,
  so such an edit draws the subcell again, as it changes the subcell's pins.
  Where the subcell's expansion refuses its join on a node that the rows draw
  without a contact, a port of the part, it says that metal outside its cut made
  the port and that the join of that metal at the cut finds no contact either
  (rows.md, "A join on the net of a region drawn without a contact is refused
  where it is resolved, ..."), without naming it. *Rejected:* the parent's first
  such thing by name, which step 4a carried (`Part.places`): a rename of the
  parent's redrew the subcell, and the first thing named a column of the
  parent's where the wire that joins the cut was another; every such thing by
  name (the same redraw); the file's line, or the line of the parent's derived
  source (an edit elsewhere moves it, the same redraw); the parent's side adding
  its metal to the subcell's failure (the subcell's chain fails before any step
  of the parent's after its front end, and the build reports only the failing
  step's words).
- **The tree's checks** (`parts::check_tree`, the crate `cuts`' rules over the
  front end's summary of the tree: "The rules that hold a call tree of subcells
  together are one crate's, ..."), in each variant: in a diagram with subcells,
  each device and instance of the block's circuit drawn by exactly one diagram,
  but a capacitor that rows of capacitor units alone draw, which may stand in
  part in several, its units in all its multiplier (the next bullet, "A
  capacitor drawn in part"), one that none draws refused at the block's layout
  (proposals/done/stick_hierarchy.md, "What a subcell is drawn and checked
  against"), as a subcell's drawing counts only what it owns; a diagram without
  subcells leaves the device that it doesn't draw to `finish`, as before. Each
  crossing net pinned or passed through, and no other pinned, at every level, a
  callee's pins being its caller's to join; no pair split between two diagrams,
  a subcell and its callee among them, which the rows' `check_pairs`, reading
  one diagram's rows, doesn't see, but a pair whose members rows of units alone
  draw, which stands in tiles, each diagram that draws units of a member drawing
  as many of the other and picturing the pair about its axis (the next bullet);
  a real axis in a subcell that draws a pair, itself or through its callees, as
  `check_pairs` returns early without one, which the rows' placement reads from
  its part where its placer places it (`check_pairs_among`,
  `instances::Subcell`); no `pins_at`; in any diagram's row, no quarter turn of
  a subcell that draws a pair of the schematic's, itself or through its callees,
  as its part owns what they own, for good, by its own reason, as the turn would
  lay the axis that it mirrors the pair about across its row's, about which the
  block's pairs and its fill are mirrored (proposals/done/stick_hierarchy.md,
  "Symmetry across a cut"; the rows refuse it too, `PAIRED_TURN`), keyed to the
  pair, not to the axis, which a subcell of `"M0 | M0"` has with no pair; no
  subcell named after a device or an instance of the block's circuit, as the row
  that calls it places it as an instance of its name, which the placement, the
  drawing and the flatten would take for the circuit's; no name of a subcell's
  own that its globals read, which its derived source would bind twice. **A
  subcell whose call a `when` drops is neither evaluated nor checked in that
  variant**, nor are the subcells that it calls, their `require`s among it, nor
  is a track edit's merge of their tracks judged there (`judge_merge`), though
  the file reads and types whole.
- **A capacitor drawn in part.** A capacitor that rows of capacitor units draw
  may stand in several drawings of the call tree, each some of its units
  (proposals/done/parallel_passives.md, step 3a), as each unit is a top plate on
  a bottom plate of its own, so that nothing of it is shared between two
  drawings but its nets; every other device stays whole, in a script and in a
  diagram alike. A part names such a capacitor among its devices, as its readers
  that ask only whether a subcell has a device read it, and counts the units
  that its subtree draws of it, its own rows' and its callees' parts', where
  they are fewer than its multiplier (`Part.units`); one that it names without a
  count it draws whole. Stick's front end counts a diagram's parts as the host's
  plan counts a script's, each occupied place of a row of units one unit, and
  names the pairs that each pictures alike (frontend/parts.rs, `subtree_units`
  and `pictured`; proposals/frame_fill.md, step 6, the user's decision 12
  there), which procedural_comparisons_test holds byte for byte to the script of
  the same tiles; the summary that it gives the crate `cuts` carries each
  diagram's rows of units, their count, turn and place, and the block's
  capacitors. The capacitor is outside the cut too, as the rest of it stands
  outside, so both of its nets cross the cut and a subcell that doesn't export
  one is refused when it runs; a net that it and a device of the subcell's alone
  join crosses the cut of a callee that draws some of its units, and not the
  subcell's own where its subtree draws every unit. The tree's checks hold, of
  each capacitor drawn in part, by several drawings or by a subcell alone short
  of its multiplier: its units, every drawing's count together, equal to its
  multiplier, refused at the block's layout, naming each drawing's count, as no
  drawing's rows see another's; of one that isn't square, every drawing's units
  turned a quarter in the block's frame, or none, each drawing's rows' turn
  composed with the rows of cells' turns that place it, a quarter and three
  quarters agreeing and a quarter and none not, refused at the later drawing's
  row, as LVS compares one width and one length for all of its units; and none
  drawn by a row of its own (`capacitors`) in one drawing and in units in
  another, as such a row draws it whole. A capacitor that one drawing alone
  draws so, every unit or more, is that drawing's rows' placement's to count, as
  before. Each drawing's rows hold the units that its own count, the plan's,
  gives them (rows.md, "A row of capacitor units draws one unit of a capacitor
  ..."), and `finish` counts what each drawing drew by its plates, a subcell's
  held to its part where it is placed (layout_library.md, "A layout flattens
  each subcell of its stick diagram as `finish`'s last step, ..."). A pair whose
  members rows of units alone draw, in several drawings, stands in tiles (the
  proposal's step 3b): each drawing that draws units of one member draws as many
  of the other, refused at its row otherwise, naming both counts, as the rows
  hold each drawing to picture the pair about its axis ("A row of cells places
  the schematic's instances as the cells that their ..."); any other pair, one
  of a member that a drawing draws by a row of its own or places as an instance
  among them, stays in one drawing, refused as split otherwise. *Rejected:*
  crediting a subcell with its part's count, or with its rows' patterns' (a
  subcell that draws other than its plan would pass wherever the plan sums
  right, and one with a plate left out of its shapes wherever its pattern is
  right); a part that lists a capacitor drawn in part as a device that it owns
  whole (a net that only the units of one capacitor in two subcells join would
  cross no cut, silently); a capacitor a tile in the schematic, a device per
  tile (the schematic would follow the layout, and the decisions that reject a
  device per unit reject it); the sum checked by each drawing's rows' placement
  (no drawing's rows see another's count).
- **Waivers of a matched group across a cut.** A group that several diagrams
  draw is the block's own layout's to waive (`allow_unrelated_conductors`), as
  matching measures it on the block's cell; a subcell waives only a group that
  its own rows draw whole, every unit of every member, not one that it owns
  through a callee, nor one of which another drawing draws some units of a
  member, and its waiver covers its own drawing alone, which the step that
  flattens it must keep to the geometry that the subcell owns. A placed block
  draws its groups whole, so a subcell may waive, or state the same metal of, a
  group of a block that its rows of cells place, or its callees', by the
  members' paths (`parts::unplaced_paths`), which the flatten keeps in its scope
  (`SubcellScope`) unchanged: a subcell is transparent, and the block stands at
  its own path in the cell. `same_metal` follows the same rule of who states a
  group whole, and holds the finished group, every drawing's metal; but a
  subcell may also state its part of a group that other drawings draw too, every
  member that its rows draw, at `"none"`, where the block's own layout states
  the group whole at `"none"` ([Routing statements](#routing-statements), "A
  statement of the same metal over a matched group's gates, ...", its bullet "A
  group split across subcells"). The block's parameters'
  `no_matched_enclosures`, which no diagram states (rows/place_rows.rs), are the
  block's, and cover its whole assembled drawing, its subcells' among it
  (proposals/done/stick_hierarchy.md, "What a subcell is drawn and checked
  against").
- **A scope's chain reads its derived source** (`stick_frontend::derived`): the
  scope printed apart, without notes, the top-level formulas that it reads
  first, transitively in the file's order, then its own, then its layout; the
  block's own layout's keeps its calls, which `read_derived` takes as subcells
  defined apart, as a subcell's keeps its own.
  `stick_declarations --subcells=<dir> --source=<dir>` reads each derived source
  again, resolves it (`resolve_derived`), a subcell's given its callees' parts,
  and writes each subcell of the call tree's `level_<k>/<def>/` at its level
  (`source.stk`, `declarations.binpb`, `rows_statements.binpb`, `part.binpb`, an
  empty `call.<callee>` per callee, which stands at the level below), the tree
  whole, each callee a level below its caller, before it writes anything, and
  the block's own declarations from its derived source. So a def's bytes are its
  derived source's coordinates and labels, which an edit elsewhere, a note's
  among them, doesn't change; its sources and diagnostics name the def and a
  line of it, `compensation:4`; the file's own lines are `stick_check`'s and the
  whole-file diagnostics'. `stick_expand` and `stick_check` read a derived
  source given a subcell's part (`--part`), with its callees' parts, a
  `--callee` each, exactly those that its part names, or the block's directory
  of level 1's (`--subcells`, a missing directory one of no subcells, as the
  build gives none for an empty level). A subcell's derived source that draws
  another part's devices, its callees' among them, calls other subcells, or pins
  other nets than its part's ports, is refused.

A block with pairs cut across its axis draws and passes sign-off with no
mechanism of its own (`cut_paired`, both PDKs, DRC, LVS, the symmetry and
matching tests): each subcell's statement holds its pins at the cut as images,
the block's holds its wires between them, and the flatten leaves the symmetry
test the block's pins alone. Subcells turned a quarter draw and pass sign-off
alike (`cut_turned`, both PDKs): its checks read each where its placement puts
it, its rings and taps in its scope's turned frame, and a matched group that
stands in a turned subcell and an upright one falls short of gate direction.

*Rejected:* a part as a circuit of its own, a `Package` with ports (the user's
decision 21; a writer of its own, and a netlist that moving a cut would change);
ports from the devices' and instances' nets alone, or from the subcell's side
alone (a subcell's own rail of a net that its devices don't touch would be an
unpinned piece of it, and a block's rail of a net that the subcell's devices
alone join would have no pin to join); a pin of a subcell on a net that crosses
no cut (no parent joins it); leaving a device that no diagram draws to `finish`
in a diagram with subcells (the proposal asks the front end, and a subcell's
drawing counts only what it owns); a subcell named after an instance, its
placement's name the instance's (two placements of one key); per-subcell outputs
in the file's coordinates (the declarations serialize each row's line, and the
placement hashes them, so a line inserted above a def would rerun its chain); a
paired subcell turned a quarter standing by its box's middle, as a lone cell of
a block with pairs does (its axis would lie across the block's, about which the
block's fill and its pairs are mirrored); renaming a shadowed name when printing
a derived source (the derived source would name things that the author didn't
write); one `--subcell=<def>|<part>` per callee in place of the directory for
the block's own steps (the build learns the subcells only from the front end's
output, at execution, and a call that a `when` drops has no part; a subcell's
steps, which a template expands from the front end's files, take a `--callee`
each, as the template knows them by then); a subcell's level and the depth check
per variant (a `when` would hide a deep call in one variant and refuse it in
another, though the block's one depth bounds them all); a caller's parts read
from the front end's whole directory by its own part's callees (a step that is
given a directory reads whatever the sandbox puts there, and names files it
can't see named); a part that owns its own rows' devices alone, its callees'
left to their parts (a placer's rows place the callee's cell, which the
synthetic instance's module must own, and `finish`'s counts and the block's pair
check read what each placed part owns, at every level); a placer's waiver of a
group that its callee draws (the callee is another solve, whose geometry the
waiver's drawing didn't see); part.proto in the expansion's package (the front
end finds the part, and `stick_check`, a front end's tool, reads it, where the
expansion's targets are invisible to the front end; it is model/part.proto,
before every reader); merging a subcell's waiver into the block's by device
names (it would excuse the parent's geometry over the subcell's gates, which the
subcell never saw).

**The rules that hold a call tree of subcells together are one crate's, `cuts`
(ledare/layout/model/cuts.rs), over a neutral summary of each cut that each
front end fills, with the ports as it found them and each item at its place; the
rules read no front end's syntax tree.** Stick's front end fills the summary
from a diagram's parse (frontend/parts.rs, `summary`), and a procedural layout's
host fills it from its plan of the script's cuts (procedural/plan.rs), so that
the two share one implementation (Phase 3 of
[proposals/done/stick_hierarchy.md](../../proposals/done/stick_hierarchy.md) as
near-IR, the user's decision of 2026-11-22). The plan runs each cut's function
only up to its rows, so it knows no cut's exports, `pins_at` or waivers: the
crate's rules come in two parts, those that the plan holds
(`Tree::check_planned`), and each cut's exports and statements, which a
subcell's own run holds once its function has run whole, against the planned
tree (`Tree::check_ran`); the two are `Tree::check`'s rules, which Stick holds
at once, in its order. Each speaks the words of the front end that asks
(`Words`): a diagram's `pass_through` and diagrams, a script's `export` and
layouts, `layout()` the block's own. There are two summaries: the call tree
whatever the variant (`Calls`), each call at its place, of which the crate gives
the levels and the calls beyond the block's depth; and the tree in one variant
(`Tree`): the circuit's devices, what each is and its pairs, whether the layout
is cut at all, and each layout's drawing, the devices of its own rows, the
instances of its rows of cells and its calls, each at its row and a call with
its turn, and each subcell's cut, its ports, each with what joins it on the
other side, its pins and pass-throughs, whether it has a real axis, and its
`pins_at` and waivers. What a subcell owns through its callees the crate derives
(`Tree::owns`). Each refusal stands at the place of what it is about, which the
items carry as the front end's own kind of place, so that a diagram's
diagnostics keep their spans, and with them the goldens and the failure places
that read them. The ports stay each front end's to find, as each reads a cut by
its own rule: Stick from the metal on either side of it ("A subcell's part is a
cut of its block's circuit, ..."), a script from its declarations, as a parent's
metal exists only after the subcell's cell does. A rule of one front end's alone
stays with it, as the names that a subcell's derived source would bind twice,
Stick's (`bound_twice`). That a layout's same metal names its own rows of
transistors' devices alone, the block's own layout any that its call tree draws,
and which group a statement means, a subcell's part of one among them
(`same_metal_group`, which the statements' check and the lowering make too,
through statements.rs), is the crate's too (`same_metal_refused`), each front
end giving its own reading of its rows: Stick's of a diagram's variant
(frontend/parts.rs, `unrowed_in`), which it holds of every diagram, whatever
else is refused, and the host of a subcell's planned cut, once its function has
run, in a script's words. That a statement naming a placed block's group by its
members' paths names a block that its layout places, its own rows of cells or
the subcells that they place at any level, reads each front end's instances, so
each holds it, worded alike: Stick's `unplaced_paths`, which it runs on a
derived source alone too, and the host's `stating::unplaced`, over its rows of
cells and its subcells' parts, in each run, a subcell's naming the subcell.
*Rejected:* a second copy of the rules in the host (the user's point against
duplicated complex rules: two copies drift); the rules over Stick's `Variant` or
`Document` (the host may depend on neither Stick's front end nor its expansion);
the crate finding the ports (each front end reads its cut otherwise); a
refusal's place looked up in a front end's tree (a script's host has no Stick
tree, and the summary carries each place); the pairs given per cut (a pair split
between two cuts is neither's); the plan checking the whole tree with each cut's
pins empty (each port would be refused as unpinned); a cut's exports checked in
the host's own code (a second copy of a rule, worded apart, which the crate
holds); Stick's words in a script's refusals (`pass_through`, which a script
hasn't).

**A diagram's formulas are typed once, from its block's parameters' descriptors
and PDKs, without any variant's values, and a test of `== None` narrows a
`T?`.** The front end takes the block's descriptor set and the full name of its
parameters message, and reads `LEGACY_REQUIRED` and `[default = ...]` from the
raw `FileDescriptorProto`, as buffa's reflection answers otherwise
(pdks_and_tools.md, "Ledare's Rust reads and writes protobuf with buffa, ...").
Where a test of `== None` or `!= None` says that a parameter or a formula's name
isn't `None`, it is its `T` on the right of an `and` that holds the test, the
right of an `or` that fails it, and the chosen side of an `if`, through `not`. A
message that may be unset is read whole only in that test, `p().spare != None`,
a `Bool`, and its fields only where a test says that it is set, as
`p().spare != None and p().spare.fingers > 1`; a test of a message that is
always set is refused. In a diagram nothing else narrows, not a switch's name
nor an entry's `when`. The crate `formulas` narrows a position's formula by what
its caller says holds there, too (`Holds`): Stick's front end says nothing, and
a drawn schematic's front end says what an entry's `when` holds (schematics.md,
"A schematic's parts that some variants lack are entries with a `when`, ..."). A
field with no reading (`double`, `ledare.Ratio`, a repeated field other than the
pins) is refused until a diagram needs one. *Rejected:* no narrowing, as the
format first had (three of the seven examples don't type without it, as the buck
stage's `p().rail_width == None or p().rail_width > 0`); a schema of the front
end's own (the real descriptors type the parameters as Python reads them); the
fields of a message that may be unset read only where it is marked
`LEGACY_REQUIRED`, as the format had until step 6 of
proposals/done/schematic_format.md (the double tail's dummy switches are such a
message, which its schematic reads where it is set); those fields read as their
defaults where it is unset, as Python reads them (a formula would read a ratio
of 0/0 where nothing is stated, and no test would say that it is set).

**A choice by the PDK or an enum may be a table, which names every value that
its key can take, with no default; a `Bool` stays `if`/`else`.**
`{"gf180mcuD": "m2", "sky130A": "m1"}[pdk()]` is refused, once a PDK is added to
the block, until it gives the PDK its value, where an `else` takes every value
that its condition doesn't test, one added later too; `pdk()` is of the block's
own PDKs. *Rejected:* `pdk()` read only through tables (not until an `else` over
PDKs is seen to hide one); tables in place of `if`/`else` (a table over a `Bool`
writes the same choice backwards).

**A formula evaluates in a variant as Python would evaluate it, but a table only
at the value that its key chooses, on 64-bit integers, and only where its entry
exists.** An unset scalar or enum reads its default, an unset `T?` reads `None`,
and an unset message marked `LEGACY_REQUIRED` reads as one with no field set, as
Python reads them. `and`, `or` and `if` evaluate only what they need, so
`x != None and x > 0` never compares `None`. A table evaluates only the value
that its key chooses, where Python's dict evaluates every value. `//` and `%`
round as Python's do. Named formulas are evaluated in every variant, as Python
evaluates a module's bindings, so a switch's failure is always reported; a
formula in an entry that doesn't exist, by its own `when` or an enclosing
entry's, isn't evaluated there, and can't fail where it means nothing. A result
beyond 64 bits, `//` or `%` by zero, a length that isn't a whole number of nm,
isn't finite or is beyond 64 bits, an enum's number that it doesn't name, and a
`require` that fails are each a diagnostic at the formula's place, in that
variant. `switches` can't fail: a switch that fails is unknown, and its failure
`evaluate`'s diagnostic. *Rejected:* evaluating the formulas of entries that
don't exist (`p().a // p().n` under `when = p().n != 0` would fail in the
variants that don't draw it); integers without bound (a length beyond 64 bits of
nm is a mistake, which a diagnostic names where it is written, rather than a
value carried to the lowering).

**A frame takes `when`, as an entry does: a frame that doesn't exist in a
variant takes every entry of its lists with it, and the frames that exist stand
side by side in their written order.** The Miller OTA draws three frames on
gf180mcuD, the core, the second stage in a well of its own and the compensation,
and two on sky130A, the core with the second stage in its rows and the
compensation, each construction qualified on its PDK (blocks/miller_ota/
README.md, "The pictures"); so one diagram of both needs a frame that some
variants lack, and a frame whose rows differ by PDK, an alternative of its
label, as any thing's (`core := frame(..., when = gf180)` beside
`core := frame(..., when = not gf180)`). The front end gives a frame that
doesn't exist no `Id`, nor any entry of its lists, so the `Variant`'s frames,
which the rows' declarations and the expansion read, are those that exist,
indexed among themselves, and neither changes; two frames are neighbours, for a
gap statement, where no frame between them exists; and a statement or a strap
that names a frame, or a thing of one, that doesn't exist is refused at its
place, as a reference to any entry that doesn't exist is. *Rejected:* one
construction for both PDKs (it redraws a qualified layout: sky130A's second
stage in the core's rows keeps every diffusion within the PDK's 6 µm of a tap,
and gf180mcuD's in a frame of its own keeps its well 5 µm from the pair's, so
either redraw moves the matching, symmetry and post-layout margins that the
block qualified at, sky130A's tightest of them, the gain at the output's low
end, 0.55 dB to spare after layout); a frame that every variant keeps, its
entries all under `when` where it isn't wanted (it stays a frame of the variant,
between its neighbours for the gap statements and the placement, though the text
means it absent); two diagrams of one block (a block has one diagram, which
`stick_edit` and the search check in every variant at once).

**`left_end` and `right_end` take `when`, as a column does: one that doesn't
exist takes no part in the variant's order, and each band that exists is named
in exactly one of each kind that exists.** A band's end may stand at another
place among the columns on each PDK, as the crossings' quad needs (its rows'
sizes differ, and with them which columns stand beside the rows), which one
diagram writes as two entries, each under its `when`, where it needed one
diagram per PDK. The checks are the variant's: the count refuses two ends of a
kind that both exist and a band whose every end of a kind the variant drops
(nothing would place it), whose message says that the `when` dropped it;
neighbours are judged among the entries that exist; and `unordered` frees a
column against whichever of the band's ends exist. An end's `when` is any
switch, as an entry's is; what "A column's `unordered` names the bands that
`columns` orders it on neither side, ..." rejects is a switch that computes a
side from the sizes, the placement's arithmetic copied into the diagram, not a
`when` on an end: the text still shows each variant's order, entry by entry.
*Rejected:* a diagram per PDK (two files that drift, which the quad had); a band
with no end in a variant taken as unordered against every column (silent where
an end was dropped by mistake: `unordered` is the explicit word); an end's place
chosen by a formula (`columns` is a literal list, whose entries come and go with
`when`).

**A rail takes a row's gate straps among its joins as it takes its contacts,
each strapped on m1 to it.** sky130A's Miller OTA ties its input pair's dummies'
gates to the well tap above them so, as its picture's rail straps did (`vdd.g↑`
in the pair's band). *Rejected:* a strap between the rail and the gate straps (a
strap one above the other joins contacts and gate straps of rows, and one that
lists a rail runs beside it, at its height); columns and a track to the gates,
as gf180mcuD's diagram writes them (another construction than sky130A's picture,
which a port would have to qualify).

**A stick diagram states each technique and choice as a statement, with the
meaning of the layout's statement of its name, which `resolve` checks on the
text, the lowering holds and `finish` checks on the drawn cell; the schematic's
intents stay the schematic's.** A layout could draw a shielded column or rows
kept clear without saying so, but then nothing checked it, an edit could undo it
unseen, and an agent couldn't see or change the intent (concepts.md, "Where
layout is going"). So a diagram states its techniques, `shield(net, by = ...)`,
`clear(...)`, `spacing`, `width`, `same_metal` and the others, and its choices,
`cuts`, `single_cuts`, `left_of`, `above` and the gaps, each with the meaning of
the layout's statement of its name, which the drawing program states
(stick_format.md, "Other statements" and "Stating a choice", define each). A
diagram neither states nor weakens an intent: its symmetry statements pair the
construction's points, and the matching test, the symmetry test and the spec's
extracted checks hold the intents on the drawn cell whatever it says. `resolve`
checks what the diagram, the schematic and the variant's values establish, as
the statements' check refuses what a layout states; the lowering states each
statement on the layout, as the drawing program does, puts it into the IR and
refuses what needs the placed rows or the PDK's figures; `finish` and sign-off
check the drawn cell, from its shapes and its placed blocks'
(`statements::unshielded_columns`, `techniques::stated_metal::uncleared_rows`,
...), so that a statement holds whoever drew the cell: a layout that draws pins
over the cell's height after its routing can't state clear the rows that its
routing keeps clear. stick_format.md, "Intents, and where each statement is
checked", assigns each check. Where `resolve` is stricter than the statements'
check it says so there: two identical `least_spaces` are refused, which that
check lets pass.

The techniques keep the rows engine's meanings where it had them (a supply or
ground as the shield, a row's own nets its devices' terminals and bulks and its
taps' nets, the span its diffusion), and depart where the routing differs. The
rows engine's columns were all on `m3`, which it shielded; a diagram's may be on
any layer, so a shielded column is one on `m3` or above, and the aggressors that
a shield keeps off include other nets' columns on the neighbouring layers: one
right over the shielded column is as much its neighbour as one beside it. The
shield is the nearest metal, as the lowering keeps no pitch, and `finish` bounds
its gap to less than room for another wire of the layer. It may reach a rail
through a strap or a row's straps, or be the pin, rather than a via stack on
every rail in its extent. A `shield` names one net, not its image too, which the
symmetry test compares. `clear` covers every conductor that cuts join, as the
routing may stand any over the rows. Of a row's pattern, `resolve` checks the
devices and their kinds; what the rows' placement refuses of a declaration, a
pattern's axis, marks and halves, a row's dummies, a row of resistors' units, a
row of capacitors' one capacitor and a rail's `contact_rows` and `width`,
`resolve` refuses with the rows' crate, in its words, as `place_rows` refuses
them, and reads a pattern with it: Stick parses no pattern of its own.
*Rejected:* comments (unchecked); deriving the techniques from the routing (a
supply's column that happens to stand beside a net isn't a shield, and the
statement is the intent that edits must keep); checking a statement in the front
end alone (it knows no distance or shape, and what a block draws after the
routing, or a layout drawn otherwise, would go unchecked) or only in `finish`
(it names rectangles, not the text's places, so `stick_check` couldn't name it);
the rows engine's `Shield` and `Group` themselves (they were a plan's
statements, with its images and its pitch); a shield of the column's layer alone
(an aggressor one layer up could stand right over the column); a diagram's
symmetry statements as intents (sign-off would hold what the construction pairs
rather than what the circuit needs); Stick's own parsing of a pattern (it split
at Rust's whitespace, not Python's, and left the marks and the halves to a
placement that a diagram doesn't reach yet).

**A block whose pins a parent lands on draws its pin columns a via's pad wide,
by `column(..., width = ...)`: the greater of the layer's least width and the
widest pad, measured across the pin, of a via that lands on it; the lowering
holds each exported pin piece that is a pad wide a pad long, with no statement
of the child's.** The lowering holds a via's pad on a terminal's layer within
the terminal, and a parent's via on a child's pin is no exception. A pad's width
across the pin is its cut and the enclosure on the two sides along the pin, with
the cut's end enclosure along it. On sky130A m3's least width is 300 nm; the
buffer and inverter_x3 land on the inverter's m3 pins from m4, by via3, whose
pad on m3 is 320 nm across, and a via2 from m2 below has a pad of 330 nm on m3,
so the inverter states its pin columns 330 nm wide there
(proposals/done/stick_hierarchy.md, "The pad on a pin"). On gf180mcuD a via2 or
via3 pad on m3, a 260 nm cut and 10 nm each side, is 280 nm across, m3's least
width, and fits exactly, its 60 nm end enclosures along the pin; the column
states nothing there. The width is a length, a formula, so a PDK table writes
it. The front end refuses one under the layer's least width, and one that isn't
a multiple of twice the PDK's grid, as the lowering refuses a `width`
statement's: a wire centred on its points is drawn a whole even number of grid
steps wide, and another width would be drawn wider than the room that the
lowering keeps for its end pads. It refuses two columns that a symmetry
statement pairs and that are drawn at different widths, each its `width`, else
that of a `width` statement that sizes its net on its layer, else its layer's
least. The expansion gives the width to the column's segments as
`Segment.width`. A net's `width` statement on the column's layer must agree with
it: the lowering refuses a segment whose own width differs from its net's
(widths.rs); the statement also lets the lowering stand vias in arrays, which
the column's `width` doesn't change. A strap's `width`
(`strap(..., width = ...)`) is the same choice for a strap's pieces, by the same
checks on the layer that its pieces stand on, so that a supply strap is wider
than its net's tracks without a `width` statement that would widen every wire of
the net on that layer; paired straps, found by their points' images, are as wide
as each other; a diode, whose m1 stands on its row's windows, takes none, nor
does a strap on a terminal alone, which draws no piece. The lowering's cases
space columns at the widest pad so (draw/lowering_cases' segment_cases.rs's
`column_pitch` and `column_width`), and native placement a row of resistors'
terminals ("A row of resistors' terminals hold a via's pad either way"). A
quarter turn lays a child's pin column across its layer's direction, and a pad
on a layer runs as the layer does (`primitives::default_horizontal`): on sky130A
a via3's pad on m3 is 380 nm along m3, taller than a turned 330 nm pin. So the
lowering lays a via's pads on a pin's layer along the pin where they fit only
so, each of its ways alike, one cut and two along either axis, as the solve
chooses among them: where that way's pad on the pin's layer, as its layer runs,
is wider or taller than the pin and the pad turned a quarter isn't
(graph_footprints.rs, `fits_pin`, its spans in 128 bits, as a pin's edges within
64 bits may span past them), and `pads_drawable` reads the way that it chose;
else as its layer runs, so that no pad that fits its pin today turns, and the
pin's width across, which the column states, holds it either way. So a gf180mcuD
m3 pin 380 nm wide and 800 nm tall holds a via3's one cut as m3 runs and its two
cuts along y turned, 380 by 800 where m3's way is 280 by 900. `quartered`,
Ledare's fixture of children turned a quarter, lands so on sky130A. The child
writes no length: the lowering holds each exported pin piece, a column's or a
wire's, the export's segment or with `run` its straight run, at least as long
along it as the pad on its layer of a via of one cut from the conductor next
above, wherever the piece is wide enough to hold that pad across, laid along it,
and as long as the pad is wide where the piece is as wide as the pad is long,
which it then holds either way round (graph_footprints.rs, `pin_length`,
`pin_lengths`). The length is the PDK's figure, as the pad is, which the
lowering reads; the expansion and `stick_check` read none of it. It is one
difference between the piece's two ends along it, the pad's length less the
piece's width, as the wire stands half its width past each end, stated in every
pass, the discovery problem's, the single-cut pass's, the decide pass's and the
drawing request's, whose check holds it as any row: a row of the model, with no
level and no tie. Each piece's own width says whether it applies, so two pins
that a symmetry statement pairs are held alike. An export with `parts`, a rail's
pin and its continuations, is held whole, as the one rectangle that it draws:
its outer ends along the rail, each the far edge of the last member segment that
goes that way, or the rail's own end, which moves with the rail's row and frame,
at least the pad's length apart wherever the rail is a pad wide across
(`rail_pin_length`), as commit 0a1bfd2bd found a gf180mcuD m2 rail 285 nm long,
continued 5 nm, drawn a pin 290 nm long that no parent's via2 lands on. A pin of
the rows alone, a terminal or a rail that no segment continues, takes none, as
the lowering draws none of it. Where the piece lacks length, its join or the
cell's edge moves a nm for each nm: on gf180mcuD, where m2's least width is a
via2 pad's width across, the input pins' m2 stubs of the OTA, the fast OTA and
the double tail, 285 nm from the cell's edge to their joins, grew 95 nm, to 380
nm; no column's pin piece moved, nor anything on sky130A, where no pin at its
layer's least width holds a pad across (proposals/done/stick_column_places.md,
step 6). On sky130A Ledare's fixture `drawn` took its `g` pin column across the
cell, beyond the row, as its piece below its gate's track was 335 nm, shorter
than a via3's pad; at its 330 nm the rule holds that piece 380 nm long, so the
fixture writes it `pin = "bottom"`, within the row's ends as on gf180mcuD, which
leaves its cell 0.63 um narrower and as tall: the parents that place it unturned
narrower with it, and those that turn it a quarter shorter. *Rejected:* a length
that the diagram states (each child's tables gain a figure of the PDK's via
rules, which the lowering knows, and a lack shows only in the parent's lowering,
as a conflict); every exported pin piece held a pad long, whatever its width (it
asks 1.18 um of every sky130A m4 pin for a via4 whose pad a 300 nm pin can't
hold across, and moves the input stubs of the three blocks on both PDKs and a
fixture's m4 pins, where no parent's via could land on them); a parent's pad
that overhangs the child's pin, which the lowering proves apart from what faces
it (the entry on resistors' terminals rejects it for the same proof; Python's
`Layout.connect`, until stick_hierarchy.md's step 9 deleted it, landed such a
pad on the inverter's pin: the buffer's middle node's via on the first
inverter's output pin stood 0.195 µm above the pad of the via that the pin
starts at, both 15 nm wider than the pin, a notch between them that failed
met3.2; the overhang would also stand over the child's own fill, which the
child's fill gives way to on `m1` to `m5` (proposals/done/fill_under_parents.md,
step 2), where `over_reserved` refused it before); every `pin` column at least a
pad wide, as Python's are (it would move the sky130A goldens of ten blocks and
two framework diagrams that no parent lands on); the `width` statement on the
pins' nets (it sizes all of a net's metal on a layer, and is the lowering's
technique, where this is a pin's drawn width); a pad always along its pin's
longer side (resistors' heads and other pins that hold today's pads would turn
theirs, and their blocks' goldens move); a child's pin drawn a pad's length
across too (a column then is wider than a parent needs while upright, and every
turned child's column a parameter of its turn).

**A column's `pin` says which of its metal is the pin: all of it, end to end,
the piece from an edge to its nearest join, or the piece between two joins;
nothing else decides it.** `pin = True` on a column exports its whole straight
run of its layer, up and down through the joins on it to where it ends either
way (stick_format.md, "Edges and pins"), through an export of a straight run (an
`Export` with `run`), whose pin is the run's shape as the lowering draws it: a
column from the cell's bottom edge to its top, from a join to one edge, or one
that reaches no edge. `pin = "top"` or `"bottom"` exports the piece from that
edge to the nearest join, and `pin = [a, b]` the piece between two joins. The
text says where the pin ends, by the column's joins and its `to`, and nothing
else decides it; `finish` checks the pin as any other, on its net and reaching
the edge that the schematic names. A whole column's pin that joins one line and
runs on to no edge has no height, and is refused. *Rejected:* exporting the
whole column for every port on one, which the audit's gap 1 proposed (it changed
existing layouts' pins, and the crossing cases' latch then failed its symmetry
check on sky130A); a port at each end of the column (two ports read as two
pins); a form of its own for a column that reaches one edge (two forms for one
rule); a whole pin only on a column that reaches an edge (an exception to the
rule, and any other port's wire may stand away from the edges too); a pin's
reach stated apart from the column, as the rows engine's `Port(reach=...)` (the
text would no longer show which metal is the pin).

**A strap's `pin` makes it, or its piece between two columns, a pin, as a wire's
does; a strap on one terminal alone is the terminal's own metal as its pin, with
no via, segment or pad, only where that metal holds the pad of a via from the
metal above, and on a cell's pin is refused.** Step 12 of
[proposals/done/stick_hierarchy.md](../../proposals/done/stick_hierarchy.md): a
block's pin, and most often a subcell's, is a device's terminal, which Stick
couldn't state (the current mirror's `iin` and the OTA's `ibias` drew a column
and a wire to it). `pin = True` exports each straight run of a strap side by
side, as a wire's, and each piece of a strap one above the other or of a diode;
`pin = [a, b]` the piece between two of its columns, two that differ. Where the
columns land among the sets in its brackets (`Via.on`), the pin, a wire's as a
strap's, is the run's own pieces between the stops that they land between, which
hold both landings wherever the lowering stands them, one pin, the rectangle
that the pieces of one straight run cover (`Export.parts`, a straight run's
segments in turn), as a parent takes a port's pin: one rectangle, which
`Instance.pin` refuses two of; not a segment of its own over the run: the
separation proof would hold such a segment apart from the pads at the run's
stops, as shapes of one net that the routing doesn't join on that layer, which
two resistor terminals one unit apart leave no room for on sky130A, under a
strap's run as under a wire's that lists them from a neighbouring frame. That
refusal of same-net shapes that overlap but that the routing doesn't join is the
proof's known, conservative limit, which this leaves as it is. Its ends are the
symmetry statements' pin ends, as a wire's are, a whole row's set at an end
being the half's at that end. A strap's pin reaches no edge: on a port that a
parent joins at an edge, another pin must reach it.

- **The lone terminal's own metal is a parent's landing only where it holds a
  via's pad,** as the pin columns above are drawn a pad wide, checked by
  geometry, not by the kind of device: the expansion takes the terminal's metal
  as the rows placed it, and the pad of a via from that metal up to the next,
  the cut and the metal's enclosure of it on two sides and its end enclosure on
  the other two, by the PDK's descriptor (`PdkLayers::pads`), and refuses the
  strap unless the metal holds the pad either way round, pointing at a strap on
  a layer above to a column, a real piece, or a pin column. Every resistor's
  terminals hold one ("A row of resistors' terminals hold a via's pad either
  way"), and so do a MIM capacitor's top terminal and gf180mcuD's bottom one;
  sky130A's bottom terminal, a 330 nm strip of m4 against a via4's 1,180 nm pad,
  holds none, nor does a transistor's contact or gate strap window, 140 nm on
  sky130A's m1 against via1's 260 nm.
- **A cell's pin alone** would export the child's rectangle with no metal of the
  parent's, which `finish` checks a pin against: it is refused, pointing at
  `pass_through`, by which a child's pin is the block's.
- **No segment:** the expansion exports the terminal's pin node and draws
  nothing else, and its layer is the terminal's. The lowering takes an export of
  a terminal already (`check_exports` admits "a selected segment or pin", and
  `at_edges` draws the terminal's shape as the pin): the expansion's lowered
  test lowers one on both PDKs, its pin the terminal as the rows placed it,
  where the same pin unexported is refused as one that nothing meets, and
  `strap_pins_drawn_test` draws each kept form through `finish` on both.

*Rejected:* a via up to the strap's layer and a pad-sized piece there (metal and
a via that join nothing, on a layer that the terminal's own doesn't need, each a
DRC and an extraction to keep, and a segment that ends at nothing); the lone
form on every terminal (a transistor's window holds no pad, and a cell's pin no
parent metal); the rule by the kind of device (sky130A's MIM bottom terminal is
a passive's that holds no pad: the numbers are the PDK's); `pin` on a wire on
one terminal alone (a wire is a track's, which the terminal alone doesn't need);
a pin at an edge on a strap (a strap runs on to none); a span of its own over
the run between landed columns (refused, as above); splitting the run at the
landings (it would fix their places among the sets' contacts, which brackets
leave to the lowering); the separation proof taking what meets a run, or every
chain of shapes of one net on a layer, as one conductor (the lowering's fix of
the span: on `t3/lowering-joined-run-conductor`, it moved 16 drawings that drew
already, a latch's capacitances out of their mirror images among them, and the
chain the double tail's into two holes of m4 under m4.7's least area).

**A stick diagram states cuts in the forms of today's statements, and its single
cuts with no reason of their own: the block's exceptions file gives the
reason.** `cuts = "one"`, `"two_x"` or `"two_y"` on a join, or on a wire, rail
or strap of its joins with columns, and a strap's of its landings on rails,
`head_cuts = "one"` on a `gate` join, of the heads that it lands on (rows.md, "A
head keeps one cut where a statement names it by its pin, ..."),
`single_cuts(nets)` and `cut_choices`, each under a formula where it is some
variants'. A strap's landing on a rail states its own as a join with a column
does, `via(rail, cuts = )` among the strap's joins, labelled only where
`no_end_pads`' `at` names it, the bare rail without `cuts`; the expansion names
the landing's via (run.rs, `rail_landing`) by that join, and the front end
compares its `cuts` with its image's at the rail's other end, as a column's. A
block on Stick has no `single_cuts` in its parameters, where a block on a
procedural layout states them there (blocks.md, "A block's parameters state the
nets whose connections keep single cuts, ..."), and its layout's actions refuse
parameters that state any, which its port edits: its exceptions file lists each
net and cut layer that keeps single cuts, with its count and a reason, in
`guideline_decline` entries of `redundant_cuts`, which the sign-off reads, so
the reason is written once. The expansion gives the statement a fixed reason,
which says that, and the sign-off table of a block drawn from a diagram, or of
one that places such a block at any depth, gives each stated item's reason from
the block's entry for it, which it reads in the block's exceptions file as
extracted for the check (`name_exceptions_extract`), as the sign-off test does,
where `--diagram` tells it to (ledare/signoff/table/signoff.rs), a flag that
reaches the table and the sign-off view's manual data action
(`name_<pdk>_signoff_data`) alone, so that an edit of a reason reruns no check's
action (signoff.md, "The sign-off table ..."). A variant that the diagram's
author didn't foresee, which needs another via at one cut, needs the diagram
edited, or gets what the solve leaves. *Rejected:* a reason on each statement
(written twice, beside the exceptions file's); `cuts(1, nets=)` (its `1` is its
only value); for a strap's landing on a rail, a word of its own,
`landing(rail, cuts = )` (a strap's joins read `via(rail)` as the rail already,
and `via` is the word for a join's own via), the strap's or the rail's `cuts`
alone (neither tells the landing from a column's via, and a block may state one
room at a landing and another at the strap's column via, as the voltage
divider's gf180mcuD diagram states `two_x` at its body landing while its
column's via chooses), and a rail's `cuts` reaching the straps that land on it
(it says what the rail joins, and a landing is the strap's join); the table
matching the expansion's fixed reason (a string kept in step between Rust and
Python); the exceptions file's reasons written into the layout (an edit of a
reason would rerun the layout's actions).

**A stick diagram's `no_end_pads` names the vias that it releases by the labels
of joins, `at = [a, b]`, as a procedural layout's
`no_end_pads(at = [...], why = ...)` names the routing's vias; a join is
labelled where a statement names it, and a join and its image are named alike.**
`no_end_pads(layers = [...], at = [...], why = ...)` releases the rooms of the
end pads (and G13's pads) at the vias that the joins that it names make, the
vias that their `cuts` would name: a `via(column)` join's on its column, a
strap's landing's on its rail, `via(rail)`, and a join on contacts or gate
straps, or a part of one (`inner`, `outer`), at each of them, a column's station
among them where the column rises from one. The expansion writes the statement
with the vias' names in the graph (written.rs, `no_end_pads_at`), so the
lowering and G13 read it as any layout's, and refuses a join that makes no via.
Its nets are its joins', so it takes no `nets`. A label on such a join,
`x := contacts(...)`, on a part's outermost word, is of a kind of its own,
`Join`, which only `at` names, and a landing's label, a `via`'s, which `left_of`
and `above` refuse as its end holds it; a rail's `contacts` and `gate` make no
via, and take none. Of the symmetry statements, `resolve` holds each named
join's image named on the same layers, a join's layers those of every statement
that names it together, as G13 reads them, a part's the image set's part of the
same words and counts, as it holds their `cuts` ("A diagram names some of a
set's contacts or gate straps by their distance from ..."), a strap's joins on a
row's or a passive's terminals too, so that a diagram that G13 would pad unalike
is refused at its place, before the lowering's mirror groups refuse it on the
graph ("The lowering keeps the room of the end pad ..."); and two statements may
not cover one join, or a join and its net, on one layer. So the StrongARM's
diagram releases the ends of M1's and M10's drain collectors, the outer and
inner parts of each half's set, the folded cascode's the facing ends of f1's and
f2's collectors, and the low-offset OTA's the six collector ends over its upper
pair row, where a release of the nets on the layer released every other end too:
the folded cascode's DMF.5 findings rose from 110 to 174 so (commit f52b666f5).
`stick_pictures_test` held each diagram's `at` to its picture's, stack by stack,
until each block's port. *Rejected:* a keyword on a join, `end_pads = False`, as
`cuts` is written on its join (the release carries its metals and its reason,
which a keyword would repeat at each join and its image, where `cuts` takes no
reason and names one via's room; one statement states them once and names its
joins, as `left_of` names its things); the vias by the expansion's names as
strings (they come from the rows' names of contacts, counted, which an edit or
another finger count moves, "The expansion names what it makes of the graph and
the statements from the diagram's labels, ..."); `at` beside `nets` (a join's
net is its own, and two that disagreed would be a second way to say one thing);
a release of a wire, by its label (it releases the vias of every join of the
wire, the middle of a collector too, which no layout's `at` names); and a
landing that stays unlabelled (a release at a strap's landing would have no
form).

**A diagram's orders narrow the lowering's choices and never keep a layout
legal; a frame's tracks keep their written order strictly, top to bottom; the
lowering prefers no written order where it doesn't bind, and keeping a layout
the same across edits isn't a goal.** The lowering keeps every two things apart
that the PDK's rules require apart, with no order written
(proposals/done/lowering.md, "The orders' completion"), so a diagram with fewer
orders still draws correctly, and a layout that fails with fewer shows a bug of
the lowering's, not a binding that the diagram lacks, unless the diagram asks
more than the lowering can complete within reasonable work ("A diagram that the
lowering fails on, ..."). Where a relation matters, the diagram states it:
`left_of`, `above`, a gap.

The order of a frame's lines, `rows` with each row's `above` and `below` in
place, binds every two of its tracks on each layer where both have wires, and
every track against the bands, a track of a row's `above` or `below` against
those beyond its row on each side; two runs that are to share a place in the
order are one track (stick_format.md, "What the order binds"). A track is a
place in that order, not a height: its wires stand side by side, each below
every wire of the tracks above it and above every wire of those below on their
common layers, and the lowering chooses their heights, as it never held a
picture's runs on one line at one height either. Holding a track's wires at one
height would need a relation of the IR's that isn't asked for now. The front end
judges it from the text alone. Binding only the pairs whose wires pass each
other left the lowering more than it could complete: a probe on `1d8c2fc0b` that
bound every two tracks, with the tracks' orders against the straps on their
bands' lines, lowered the folded cascode at 3708.2 µm² in 39.5 units and 136 s,
where it ran out of budget (its picture's is 3739.7 µm²), and the current DAC at
4368.0 µm² on gf180mcuD and 2629.0 µm² on sky130A, in 22.9 and 15.7 units, where
both reached the work limit; the mirror bank, the buck stage and the voltage
divider kept their areas, and the StrongARM's four variants grew by 1.0 to 3.4
%. Where the strict order costs area, the designer writes the tracks in a better
order or merges them: writing the StrongARM's one pair that the lowering would
stand the other way round, `t_M1_d_M10_d` and `t_outp_outn_latch`, as one track
gave three of its variants the best areas that any form reached, but cost
sky130A's two-track variant 0.6 %, so an order is chosen against every variant.
A search that the designer runs proposes such an order or merge for one channel
at a time, lowering every declared variant on each PDK, and shows the text's
diff with each variant's area and lowering time; the designer accepts it into
the diagram's text, or doesn't (proposals/done/stick_blocks.md, step 6b). It is
never part of a build, and no lockfile records its result: the diagram's text is
the only record, which a reviewer reads. The user's decision (2026-11-15).

*Rejected:* only the pairs whose wires pass each other, as before (above); only
the pairs that the lowering couldn't prove apart (the binding would rest on the
lowering's proof, not on the text); each two tracks never reversed but free to
stand side by side, the completion offering "above" or beside but never "below"
(it needs a statement of the pairs' relations that the IR hasn't got, and though
it reached the best areas, the folded cascode at 3690.2 µm² and the StrongARM at
+0.7 to +1.6 %, the folded cascode took 69.4 units, 759 open choices and 280 s
against 39.5 units); the written order preferred where it doesn't bind, as a tie
or as the contract's preference term (none is preferred for any layout either,
"Every layout completes its orders in the lowering's solve, ...", and it changed
nothing: the folded cascode still ran out of budget), or as a level of the
objective before the wire length (against "The lowering's objective is
lexicographic: ...", and it lowered the current DAC at 2.2 to 2.8 times the
work); a chain of `above` statements between neighbouring tracks (an `above`
holds the vias' pads too: the folded cascode at 4047.5 µm², 8 % more); a block's
opt-in to the strict order (one convention for every diagram, which a reader
reads alike); a layout's sameness across edits as an objective (the lowering
would weigh a past layout that no diagram states).

**A diagram that the lowering fails on, unproven or at its solve's work limit or
budget, is diagnosed first: a fault of the lowering's is fixed in the lowering;
a request beyond what the lowering can reasonably do gets more from the diagram
than its layout strictly needs; and where diagrams need that often, Stick's
conventions change so that they give it by default.** A diagram binds fewer
orders than a picture's drawing did, and the lowering completes the rest ("A
diagram's orders narrow the lowering's choices and never keep a layout legal,
..."), which costs it work: in proposals/done/lowering.md's step 10, the IR's
rule took 682 order choices where the pictures' own took 369, and pictures
seldom met the lowering's limits. A failure is the lowering's fault where it has
a bug, or does work that a better rule or model would avoid; that is fixed in
the lowering, even where the diagram could get around it, and raising a work
limit or a budget is a change to the lowering like any other, which its MR
justifies for every block, not for one diagram ("The lowering decides every open
choice inside one solve, ..."). Where instead the lowering does what it
reasonably can and the diagram leaves it more than it can complete within
reasonable work, the diagram states what makes the request feasible, an order or
a choice, its MR saying why. Working around the lowering isn't to be a diagram's
routine: where diagrams need such additions often, the format's conventions
change instead, for instance what the written order binds (stick_format.md,
"What the order binds"), so that a diagram gives the lowering by default what a
picture's drawing gave it, as the strict order of a frame's tracks did, which
emptied the harness's list ("A diagram's orders narrow the lowering's choices
and never keep a layout legal, ..."). A diagram that fails stays in Stick's
harness's list, with its reason, until its fix lands
(proposals/done/stick_blocks.md, "The harness"). The user's decision
(2026-11-15). *Rejected:* every failure fixed in the lowering, a diagram never
stating more than its designer intends (some requests are beyond what any
lowering can complete within reasonable work); every failure worked around in
its diagram (the lowering's faults would stay, and the additions would become a
diagram's routine, each holding for one version of the lowering).

**A statement that the lowering would meet unstated may stay, to speed its
solve, and its `why` says so.** The objective may come to place unstated what a
statement places, so that the drawn cell is the same without it, while the
statement still narrows the solve's search. The mirror bank's two contact
orders, `left_of(outa_left, inner(contact_set(left(r3), "vss")))` and its
mirror, hold the crossing's columns beside their own contacts, which the
lowering has done unstated since its lengths became one level
(proposals/done/lowering_objective.md, step 7). Without them the cell is byte
for byte the same on both PDKs, but the decide passes take 19.7 units of work
against 10.6, and `mirror_bank_stick_test` takes 177 s alone against 88.6 in an
order-removal experiment. A solve can be too slow even where it completes, and a
statement that hints is one way that a diagram gives the solver what it needs.
Such a statement means and is checked as any other, so its `why` says that it is
a hint and what it saves, measured. A reader then doesn't take it for an intent,
and an edit that would drop it measures the solve first. Unlike the case of a
diagram that the lowering fails on ("A diagram that the lowering fails on,
..."), the lowering draws this diagram either way. The user's decision
(2026-11-22). *Rejected:* dropping every statement that the objective makes
redundant, whatever the solve costs without it (the bank's solve would take
twice the work for the same cell).

**The expansion states the written order as the graph's orders of the things'
own runs, every bound pair whole, labelled by the statement that would state it;
a run's stops take none.** It reads the pairs that `resolve` judges bound
(`Variant.bound`, "The expansion takes the front end's judgements of the text
from the `Variant`, ..."): of two columns, on each layer where their metal
overlaps, a piece of each where both run on it, or a join on it against the
other's piece where its run reaches the join's height, a column's run reaching
from its highest join or edge in its frame to its lowest, whatever joins of
another frame stand between, and of a column that a continued upright rail parts
into runs, each run, reaching from its own highest node to its lowest, against
those of the other's that overlap it in height, as each stands where its rail
does ("A wire or a strap on a cell's rail pin's own layer continues the rail
from its ends, ..."); of a column outside a band's ends, but one unordered
against the band, its piece against the row's bound, or a tap's rail for metal
on m1, as a picture's `_obstacle_for` did; of every two tracks of a frame, on
each layer where both have wires, the first piece of each wire there, or its one
stop, every pair; and each track against the nearest band above and below it, as
the rows keep their order, a track in `rows` against its neighbours there and
one of a row's `above` or `below`, which may lie over its row, against the
nearest band beyond the row on each side, and against each strap between things
side by side on that band's line, which stands at the band's height, in the same
order. A bound order keeps the two items' own shapes apart (`SpatialOrder.own`),
as a completed order does, a run being straight, its pieces of one place across
it; a join's pads are named where its layer alone is bound. A run's stops stand
in the written order by its pieces, each of positive length in its direction, so
a wire's columns against its contacts take no order, two joins on one run's or
rail's metal none on its layer, as two vias that one column joins take none ("An
order may name the layers it separates, ..."), and two columns whose runs meet
at one line alone, where a path of a run's pieces leads from the first's join to
the second's, through any stops between, as a trunk and its landing, none at
all: an order of their runs kept the layer's space between them, more than the
contacts that they land among left (the StrongARM's on gf180mcuD). Two that are
only both on a run's or rail's metal there, as two landings among the sets in a
wire's brackets, no path of pieces orders, so their order is stated. A `left_of`
or an `above` orders, on each of its layers, every join of each thing with metal
on the layer, an interior one's too, and its piece there nearest the other, with
its pads; where it names the same items as a bound order, its own keeps, with
its label and provenance, as it holds the pads too. A `left_of` between a column
and contacts orders the column against each contact's support, on no layer,
without its pads ("A diagram names some of a set's contacts by their distance
from the frame's axis, ..."). A column within a band's ends has no order against
them ("A column written within a band's ends is held there by the IR's own
relation, ..."). *Rejected:* leaving out the pairs that two others seem to imply
(an order that nothing emitted, a column's run in two frames, was taken as the
implication, and the lowering drew the pair reversed, commit 80b3df320); of two
tracks, only neighbours on each layer, the orders through a track between them
standing for the pair's (the clearance that a pair needs is the lowering's to
judge from the rules and the statements, and can exceed what those orders keep:
under a `spacing` of a net, a probe drew the upper track 220 nm lower on
gf180mcuD with neighbours alone, 4425 nm against 4645 nm, and left a
completion's candidate open; stated whole, the folded cascode's orders are 4,178
where neighbours alone were 726); the items' pads in the bound orders (a pad
held a space from what it doesn't face); a client rule of the completion's
(proposals/done/lowering.md, "The orders' completion").

**A diagram names some of a set's contacts or gate straps by their distance from
the frame's axis, never by a count from the left: `inner(set, n)` and
`outer(set, n)` of a half's set, nested; `over` and `left_of` take such a part,
and `about` too, and a wire takes one as a join, with `cuts`, beside its
complement, as a wire takes a set whole; an order against a contact is against
its support, on every layer.** A part is the `n` contacts of a half's set
nearest the axis, the rows' `|`, or farthest from it, as the rows place them,
all but the `|n|` at the other end where `n` is negative, `n` a formula
(stick_format.md, "Halves"). A column `over` a part stands on its middle
contact, or between its middle two, as a collector's spine; the wire writes the
column in brackets with joins that take every contact that `over` names, the
whole set or the parts that hold them, which the expansion checks on the placed
rows, and `resolve` on the text where `over` names the whole set and the run
joins some of its parts outside the brackets. `left_of` between a column and a
set or a part states one `SpatialOrder`, `LEFT_TO_RIGHT`, for each contact,
labelled by the statement: the column's run's piece at the set's row, each run
that reaches the row of a column that a continued rail parts, or its join where
it has no piece, or where it has neither in its frame's lines, as a column
between two frames joined only in the other, its piece or each of its joins in
any frame, without their pads (`own`), against the contact's support
(`native.<contact>`, `Role::SUPPORT`), which the expansion selects by its row,
role, net and rectangle, the contact's region, never by its name's spelling
("The expansion names what it makes of the graph and the statements from the
diagram's labels, ..."). The order names no layer, as an m3 column and an m1
contact share none, and the support is an obstacle on every layer. Under a
statement that turns about the axis, a part's image is the image set's part of
the same word and count, which `resolve` checks of paired columns' `over`; under
a `half_turn` about two sets, which may turn off the axis, the expansion checks
on the placed rows that their contacts stand at mirror places. A part with fewer
contacts as placed than it takes is the expansion's to refuse, at its place. A
`left_of` against contacts needs no image check: the correspondence carries one
column's order to its images, and contradictory orders are the solve's conflict.
A wire's join on a part, `inner(contacts(left(r), net, cuts = "one"))` or
`outer(gate(...), n)`, takes the part's contacts or gate straps, whose vias its
`cuts` names alone, as the vias of a join are keyed by the join's place; so a
diagram states the single cut at a contact in the middle of a set, as the
StrongARM's at the middle two of clkb's four gate straps and the folded
cascode's at single contacts of sink1's, pcas's and quad2's sets. A wire still
takes a set whole, so its parts of one set cover it exactly once, which
`resolve` judges on the text: one join whole, or `inner(S, n)` beside its
complement `outer(S, -n)`, each whole or parted so in turn, `n` as the variant
evaluates it; nothing else is certain at every finger count. The parts are one
point of the symmetry statements, the set's; under a statement that turns about
the axis, or `mirror_y`, a part's join and its image's state the same `cuts`,
part for part, which `resolve` checks, and under a `half_turn` about two sets,
which may turn off the axis, the expansion pairs their contacts by their places
alone. A contact on the axis, in both halves of its row, that a wire takes in
both halves' joins with no column between is taken once, the second join sharing
the first's via, and is still each half's, so a column `over` either half, or a
part of it, counts it. Only a wire takes a part: a rail and a strap take a set
whole, which none of the diagrams needs otherwise. The mirror bank's port failed
sky130A's symmetry check: the lowering, which ranks the rows' span above wire
length, stood the output crossing's four m3 columns a contact pitch, 8.28 µm,
from their own contacts, beside `vss`'s, to save 5 nm of row height, where the
picture stood them beside their own; a probe that added the two orders that
`left_of(outa_left, inner(contact_set(left(r3), "vss")))` and its mirror state
now held all four within 515 nm of their contacts, the symmetry statements'
correspondences carrying the bound to the other two, and orders on both sides of
each column pushed them outward and failed gf180mcuD. Drawn with those two
orders, the port passes the symmetry check on both PDKs
(proposals/done/stick_blocks.md, step 4). *Rejected:* a `beside` or `near`
statement (the IR stated no distance then; it holds one now, "Two items of the
graph are held at most a distance apart, across x or across y, by the IR's own
relation, ...", which a diagram states between two columns by `most_gap`,
"`most_gap(a, b, length)` holds two columns' centre lines at most a length
apart, ...", and against a contact, proposals/done/stick_column_places.md's kin,
when a block needs it); reordering the lowering's objective, wire length before
the rows' span (it is global, and a preference rather than a statement of the
diagram's, against "The lowering's objective is lexicographic: ..."); a column
per contact, or brackets around one contact (the partner column, the mirror
image, overlaps it, as both would stand on one contact's place); indexing from
the left, `contact(set, 2)` (it breaks as a finger count changes, and a
contact's mirror image is named by another index); naming a contact by its
device and finger (fingers share diffusion, so one contact is two devices' or
two fingers'); a part of a whole row's set (its contacts stand on both sides of
the axis, so nearest and farthest are two contacts each); `layers` on a
`left_of` against contacts (the support stands for every layer); `above` against
contacts (the rows place them); a wire that takes a part alone, leaving the rest
of its set to another wire or to none (a wire would no longer run from the first
to the last contact of what its text names, and a set's contacts left unjoined
would be found only on the placed rows); the complement judged on the placed
rows, as `inner(S)` beside `outer(S)` where a half holds two (the text would
hold in some variants and not others, and the diagnostic would wait for the
expansion); `cuts` taking a part, `cuts = {inner(1): "one"}` (a second form of
the same choice, beside a join's own `cuts`); an `over` whose contacts its
brackets don't hold left to the lowering, or its middle taken of those the
brackets hold (the column would stand elsewhere than the text says, silently).

**A column written within a band's ends is held there by the IR's own relation,
not by an approximation.** stick_format.md's "Row ends" binds a column written
after a band's `left_end` and before its `right_end`, whose height reaches the
band, to stand within its width, which no order holds: an order keeps two things
apart, never one within another. The IR holds it by a relation of its own, a
within (graph.proto's `Within`, graph.py's): a via or a segment of the graph,
its `item`, held across x within an object of the placement, its `object`,
between the object's left and right edges, and at an `end`, `LEFT` or `RIGHT`,
flush with that edge ("A strap's landing at its rail's end is held there by the
IR's own relation, ..."). It holds the item's own shapes, on its `layers` where
it names them: a via's own pads and cuts about its point, never what else stands
at its node, as the square of a wire's end that meets it, and a segment's wire
without its ends' pads, so that the pads at a segment's ends may stand past the
object where its wire may not. With `points` set, it holds the item's points
instead, not its shapes: a via's point, and a segment's two ends' points, the
points that it joins, its axis, each between the object's edges, so that its
wire and its pads may stand past them by up to half their width, and whether it
holds depends on no width, the PDK's or a block's: a vertical segment's two
points share its x, so it holds the segment's x, and a horizontal one's both
stand within, so its whole axis does. Its item may then be a junction too, whose
point it holds as a via's: the expansion holds a column's join at a band where
the column has no run piece there, which is a junction where the strap that
joins it is on the column's own layer (commit 2b61a28cf). The edges are the
object's as the rows place it, which moves with its row and frame, never the
metal drawn there. Of each variable at which the held shapes' left edges stand,
the outermost stands at or right of the object's left edge, and of their right
edges, at or left of its right edge; the shapes' edges are exact, off the grid
too, and only each difference's constant is rounded, up to the grid for an
edge's bound, inward at an end (graph_rows.rs, `within_differences`); a held
point's bound is rounded so too, so that the point, which stands on the grid,
stands inside an edge off it (`within_point_differences`). The lowering states
it in the one solve, in every pass's assembly and so in the discovery problem,
as it states the graph's orders, each difference naming the item and the object,
its source the within's name: so the orders' completion, the keep-off, the
arrays' selection, the room and pinned equals derived read it with no code of
their own, and no statement changes it ("The lowering's input, the IR and the
statements, ..."). A within by its points depends on no room for a via's cuts,
so every pass states it alike, the discovery problem too, before any form of the
shapes': each held point at or right of the object's left edge and at or left of
its right edge. A via's pads, and with them where an end holds its point, depend
on its room for its cuts, which the passes learn in turn, so each pass states a
within of the item's shapes in the form that holds every layout that a later
pass's does (graph_footprints.rs, `withins`): a segment's wire, which no room
changes, exactly in every pass; a via in the single-cut pass, which draws every
via at one cut before it knows which take two, by its point alone, within the
object, as every room's pads and cuts stand about the point, their outermost
edges either side of it, where one cut's pads would be no bound of the final
ones (one cut's may be wider along x, gf180mcuD's unlanded m2 pad 520 nm at one
cut and 380 at two along y) and an end's place would be one cut's; a via whose
cuts the pass chooses, by each option's pads exactly, which hold where it takes
that option, and by the least that any of its options asks, which holds
whichever it takes, the discovery problem's, of every room whatever statements
give it (`every_way`); and a via whose pads the pass draws as they stay, the
draw pass's or one that takes no choice, exactly. The room of a failed lowering
reads the single-cut pass's constraints, where a via's within holds its point. A
within keeps nothing apart, so the separation proof takes from it only what its
differences prove. The graph's conversion refuses an end UNSPECIFIED or unknown
and a name that two withins share ("The routing graph's message (graph.proto,
..."); the reading, a within whose name, its rows' source, is empty, as a
correspondence's empty name is refused (a `$` is allowed, as the name is no
variable of the solve's), one by its points at an end, `LEFT` or `RIGHT`, which
no client needs and where a point flush with an edge would put half the item
past it, which no format asks, so that it is left undefined until a client needs
one, one by its points on `layers`, as a point has none and the within holds no
shape whose layer they would choose, each of these two at the within's label, as
graph_messages.py's way there refuses them in the same words before a Python
client's request is set, one whose item is no via or segment of the graph, or by
its points no via, junction or segment, as a pin's or a junction's shapes are
what stands at it and a boundary has none, and no client holds a pin's point,
which stands on its terminal, or a boundary's, at the cell's edge, and one whose
object is none of the placement's; the assembly, a within of the item's shapes
whose item has no shape on its layers. A via by its points with no end is no
refusal: its form is the one that the single-cut pass states of a via's shapes,
which costs nothing more to allow. A within that contradicts another relation,
an order of its item beyond its object or an object narrower than its item, is
no refusal but the solve's conflict, whose rows name the item and the object and
the within as their source, as whether it contradicts depends on the rectangles,
the pads, the spaces and the grid; one that leaves a pair of shapes no relation
that keeps them apart, as a column held within a row whose metal of another net
it must cross, fails as `Unproven`, naming the pair. The expansion states one
for every such column, of each band whose height it reaches but one that its
`unordered` names, which takes none, as it takes no order either ("A column's
`unordered` names the bands that `columns` orders it on neither side of, ...")
(`Bound::End`, `Against::Within`; orders.rs, `within`): its run's piece, or
where it has none, its join at the band, a via or a junction (and none for a
column on a row of cells' pin alone, which the pin's terminal holds within the
row), within the object that an order against the band would name, the row's
bound, or its tap's rail for metal on m1, at neither end and by its points, as
"Row ends" places the column's centre line within the band's width, its wire
free to stand past an end by up to half its width; labelled
`left_end(r), c, right_end(r)`, as `columns` writes the column between the
band's ends, and named by its label and its item, as a strap's landing's within
is. One function says how a column is held (orders.rs, `column_within`). A rail
is never taken on to a column within its ends, which lands at a pin of the rail,
so no within meets the rail's metal taken on. *Rejected:* orders against the
outermost contacts' supports of each band, which the IR's orders can state, but
which are stricter than the width that the format says; an object of zero width
at each end of each row, which the rows' placement would give, exact within a
grid, but which changes the rows' output and needs the lowering to take it for
no obstacle; stick_format.md's rule loosened, so that a diagram would no longer
mean what it shows; a direction of `SpatialOrder` (what reads an order reads it
as a separation: the graph's orders as given to the completion, the stated
orders that a pass holds, their sameness, the orders that the solve took and the
arrays' rule's restating of them); the item's every shape, its ends' pads too
(stricter than its wire, and unlike what an order of its own shapes keeps apart,
at a cost in area by a band's end; a column is held by its centre line alone, as
"Row ends" places it, above); an axis, y too (no client holds a thing within
another across y, and a graph's message is never stored, so a field costs its
builders alone when one does); a client's word for it, before a block needs one;
one form for every pass, of each pass's pads (the single-cut pass, at one cut's
room, had no point where only two cuts along x meet both ends of a band, and
failed the request, which a later pass would have drawn); the node's extent, as
an order of a via's own shapes reads it (it holds the square of a wire's end
that meets the via, which is the wire's: a 500 nm wire's in a 400 nm band where
the via's own 320 nm m2 pad fits); a choice's footprints, its pads' edges
rounded out to the grid, by which the separation proof bounds them (a pad whose
offsets stand off the grid fits nowhere in a band that its exact edges fit).
*Rejected for the points' form:* an enum of what the within holds (its zero
would be UNSPECIFIED, which the graph refuses, where every message that leaves
the field unset holds the item's shapes); a message of its own (every reader of
a within would read two); a client that widens the object by half the item's
width (the object is the rows', which the client doesn't place, and the width is
the PDK's or a block's, which the mode is to depend on none of); `LEFT` and
`RIGHT` defined now (no client needs them, and a point flush with an edge would
put half the item past the end, which no format asks). *Rejected for a
junction:* a junction held by its shapes (it has none of its own, only the vias'
and the wires' ends' that stand at it, which are theirs to hold); the strap's
segment held by its points in its place (its other end may lie beyond the band,
which would hold that end within it too); no within where the join is a junction
(the column would lose the format's guarantee there). *Rejected for a column:*
its wire within the band, by the item's shapes (stricter than the width that a
designer reads in the format: the Miller OTA's `vdd_right`, written between the
load's and the tail's right ends, which stand 0.5 µm apart on gf180mcuD, has a
0.9 µm `vdd` wire by its `width`, which no place there holds; and on sky130A an
m3 column on a row's outermost contact stands 25 nm past the row's bound, its
wire's half width, 150 nm, more than the 125 nm from the contact's centre to the
bound's edge, so that no column on a band's end contact could be written within
its ends).

**A column's `unordered` names the bands that `columns` orders it on neither
side of, both of each band's ends, and frees it of nothing else: the `Variant`
binds no pair of the column and such a band, so that the expansion states no
order and no within for it, and its refusal of ends that the rows place the
other way leaves it out.** `columns` binds a column's side of every band whose
height it reaches, and those sides follow from the rows' widths, which a diagram
doesn't know: the Miller OTA drew 3 of its 24 size variants, 8 of the others
refused for a column between two ends that a wider row placed the other way, and
the double tail's clk risers, on gate vias 0.115 µm outside the input row's end
on sky130A, could be written neither within, its centre line held inside, nor
outside, its wire held clear by its half width, so its diagram defined each
twice under `when`, an m2 jog between
([proposals/done/stick_column_places.md](../../proposals/done/stick_column_places.md),
gaps 2 and 3). Freed against the bands that they only pass, the Miller OTA's
probe drew 11 of the 24, and the risers stand on their vias. `resolve` leaves
the pairs out of `Variant.bound` (checks.rs, `bound`), which the expansion's
orders, its withins and its refusal of ends placed the other way read
(orders.rs, `orders` and `ends_as_placed`), so none of them changes. The column
keeps its place in the list against the other columns and the other bands' ends,
and so its lane among a band's columns: two columns whose metal overlaps in
height keep their order, which `shield`'s judgement and the track merges' read,
so that a column within one band and beside a narrower one keeps its neighbours
at every size. Once a pair is released, the order among a frame's places is
partial, and every other judgement of the text that compares a column's place
with a band's end reads it so (order.rs): the order of a wire's or a strap's
joins against `columns`, and the stretch that a wire or a strap certainly runs,
which `clear` and the track merges read. A place is involved where it is a
column that is unordered against a band, or an end of a band that a column is
unordered against. Every comparison with an involved place at either end reads
the bound order alone, the transitive closure of the bound relations, the
`Variant`'s bound pairs of two columns whose metal overlaps in height and of a
column and a band, each band's left end before its right, the frames and the
cell's edges, never a place in the list, directly or through a chain, so that
two columns that share no metal, or a column and a band that it doesn't reach,
take no relation from the list; a comparison of two uninvolved places reads
their places in `columns`, as before the word, so that a diagram without
`unordered` is judged as it was. A comparison that mixed the two, a band's end
before a column by the list and the column before another by the columns' order,
let a released order back into the track merges (commit 0cf8e6545's third
review). The judgements are of two kinds, and an order that the text doesn't
give goes opposite ways in them. A conflict check refuses what can't hold, and
only where the order proves the conflict, so that an unknown order accepts: the
track merges, whose wires must not overlap, the order of a wire's or a strap's
joins against `columns`, its brackets among them, and two rails' ends against a
strap's order. A column in brackets with the contacts of a band that it is
unordered against and of a narrower one may so be written outside the narrower's
ends, and a column that doesn't reach a band that another column is unordered
against loses the list's refusals against that band: permissive, as the
lowering, which keeps every two things apart that the rules ask, and `finish`
hold what such a check leaves open. A safety check refuses what might break what
nothing later holds, and accepts only where the order proves it safe, so that an
unknown order refuses, saying what would prove it: `clear`, whose rows the
lowering doesn't keep other nets out of, and which `finish` holds only over a
row's diffusion (`techniques::stated_metal::uncleared_rows`), not over its own
tracks. What `clear` proves, per cleared row: of a column of another net, or a
wire or a strap of another net on the row's lines, where a place that it
compares is involved, a column's or a band's end of its joins' or the row's
ends, and of every column and wire wherever it stands, involved or not, that the
bound relations prove it disjoint from the row, its rightmost possible extent
left of the row's left end or its leftmost right of its right end, every link of
the proof a bound relation, the links between columns included, which are the
pairs whose metal overlaps in height (`Bound::Columns`), never two columns'
places in the list; else it refuses, naming the column whose `unordered` leaves
the order unknown, a partial overlap and a band whose end one entry names with
the row's too, or, for a column or a wire that nothing involves, what of it the
bound relations don't place: a column's place, a wire's joins, or its free end,
by its images. A wire's extent there is its joins' and its free ends': a free
end stands at T(image), a symmetry statement's transform of the image that it
gives the end, a column of the image track that the statement doesn't pair, the
wire's own other end or the partner wire's. The order knows places as written,
so it proves where T(image) stands against the row only where T maps the row's
bounds onto themselves across x: under `mirror_y`, which keeps x, the image
column itself must be proven outside the row, on the side of the wire's joins;
under `mirror_x`, or a `half_turn` about the frame's own axis that pairs the row
with itself, which mirror x about the axis, about which the row's ends are each
other's images, the image column must be proven outside the row on the opposite
side. Anything else proves nothing: a `half_turn` about two sets, which may turn
off the axis, one that pairs the row with another row, whose width may differ,
and an image that is another free end. A free end is proven clear by any
supported statement that proves it, and refused, naming each image and its
statement, where none does: the expansion writes every existing statement's
correspondence, the free end's pair with its image among its pairs, or refuses
the diagram (its `correspond`), and the lowering holds every pair of every
correspondence as a hard constraint in every pass, refusing a layout that can't
meet it (`graph_rows::correspondences`), so the free end stands at each
statement's transform of its image at once, and one supported statement's proof
places it. The image column is a place that the proof compares whatever the
statement's lines cover, so that it involves the judgement where it is involved.
A column, wire or strap on another line's height entirely is no concern of it,
as before. Wires and columns take that proof wherever they stand, involved or
not: the list's place of a column, or of a set between its band's ends, proves
nothing of where it stands unless `columns` binds it against the row, so it
reads no list for either. A strap side by side keeps the list's reading where
nothing is involved, as none of another net stands on a cleared row's lines:
each row and rail there names its nets as the `clear`'s own, a passive row is
refused, and a strap stands on the line of its own net's first rail, contacts or
gate straps. A strap that joins contacts or gate straps one above the other
stands on no line, but runs across every line between its bands, so one of
another net whose bands lie on either side of a cleared row crosses the row's
lines; it takes the bound order's proof against each such row, its sets proven
clear of the row's ends, or it is refused (`clear_strap_vertical.stk`), its sets
all on one side of the row, as one proven left of it and one proven right span
it across x. A strap side by side whose joins lie in two frames or more, past
the cleared rows' frame, stands at the height of its lines in the other frames,
which nothing relates to that frame's lines (stick_format.md, "The layout and
its frames"): one that joins no line of the cleared frame is refused, as it may
run over the cleared rows, unless the bound relations stand its whole run beside
each of them, as a column bound right of the row and a rail of the next frame
do, whatever its height; one that joins a line of it stands at that line's
height, outside the cleared lines, as a strap on one of them would be of an
allowed net (`clear_strap_frames.stk`, `clear_strap_frames_beside.stk`,
`clear_strap_frames_unbound.stk`). What a check says stands within a row for
certain it says by the bound relations alone too, so that a column or a wire
that `columns` binds to nothing, written within the row's ends, is refused as
unproven, not as within (`clear_wire_inside_listed.stk`). A wire with a free end
also has the free end proven, by its images: the lowering stands the end at its
image whatever the list says of it, and the free end's side proves nothing of
its joins', so its joins and its free ends are proven on one side of the row
together, or it is refused. No block's diagram is refused by it. Ledare's own
fixtures that the list let pass are refused: `clears.stk`'s `beside` column and
its wire, and `clear_shared_ends.stk`'s wire (`clear_wire_unbound.stk`,
`clear_free_end_plain_*.stk`). *Rejected:* the list's reading for a wire or a
column that nothing involves, refusing only what stands within a row for certain
(`wire("bias", a, b)` on a row's below-track, `a` and `b` written before the
row's left end and running only to the bottom, passes it, though `columns` binds
neither against the row, so that both may stand within its span; and a set of a
band whose end one entry names with the row's may be the wider); reading a free
end by the list, each where the list stands its image, refused within the row or
across it from a join (an image column that `columns` doesn't bind may stand
within the row, and a join whose side the shared ends leave unknown may too, so
it accepts what the lowering may draw inside the row). Nor does it prove
anything of the drawn cell, which `finish` checks only over the rows' diffusion.
A wire's or a strap's extent keeps each of its joins' bounds, so that two that
the order compares to no side are both kept: two stretches overlap where a bound
of each forces it, and one stands wholly left of another where every pair of
their bounds does. It names bands of its frame whose height it reaches,
`resolve` refusing one of another frame and one that it doesn't reach, which
would say nothing, and no rail that it joins, one that lists it or that a strap
joins to it, as its side of that rail's end is how the two join, by a landing
within the rail's ends or by the rail's metal taken on beyond one, which the
expansion reads from `columns` itself (stations.rs, `beyond`). Two checks keep
the text saying no less than the lowering holds, and the lowering holds a row of
cells' filled layers itself:

- **`clear`** refuses a column of a net that isn't the cleared rows' own,
  unordered against one of their rows: the lowering holds no `clear`, the
  written orders keep other nets out, and freed so on sky130A the Miller OTA's
  `out` and `vdd` columns moved over the rows that it clears, for 6.4 µm of
  wire, and `finish` refused the cell.
- **Symmetry:** two columns that a `mirror_x` or a `half_turn` makes each
  other's images, or one that is its own, are unordered against each other's
  bands' images, which `resolve` refuses otherwise, as the correspondence would
  carry the bound one's order to its image: under `mirror_x` each band is its
  own image, under a `half_turn` and `mirror_y` the bands pair off in reverse
  order, a row of cells with its image row of cells, and a band beyond the
  statement's lines isn't compared. Under `mirror_y`, two distinct columns
  paired by `columns` follow the same rule for every image band that the partner
  column reaches (guarding against demanding `unordered` on a band the partner
  doesn't reach, where it carries no order); a single unlisted column that is
  its own image still asks nothing, as its correspondence equates its points
  across x and leaves the bands' widths apart, so that one column may stand
  within a wide band and beside its narrow image, ordered against the one and
  unordered against the other.
- **A row of cells:** no check of the text's. A column unordered against a row
  of cells may stand over the cells, as a track does, on any of `m1` to `m5`,
  kept its space from the cells' own shapes there ("A row of cells' cells' own
  shapes on `m1` to `m5` are objects of their layer and their net, ..."); one
  that stands on one of the row's pins on its own layer the pin holds. Before
  step 2 of proposals/done/fill_under_parents.md, the lowering kept such a
  column off what of a cell's box its fill reached, on a layer that the cell
  filled, and before that the expansion refused it at its place (step 1 of
  proposals/done/stick_column_places.md).

A column that nothing places once it is unordered isn't refused: it stands where
the objective puts it, and where the objective is indifferent, where a tie does,
which stick_format.md's rule of thumb says what to do about, as the text can't
tell where the objective is indifferent and a draw can. The user's decisions
(2026-11-21, proposals/done/stick_column_places.md, "Decided"). *Rejected:*
group brackets in `columns`, `[left_end(tail), vdd_left, inn_left]`, the entries
standing among each other as a wire's joins do (positional, and no new word, but
one group frees all its columns against all its ends alike, and no list of
groups says what the Miller OTA's sky130A core needs: `out`'s column outside the
input row, `vdd`'s unordered against it and the inputs' within it, all three
unordered against the source row, which two of its regained size variants need);
`unordered` of one of a band's ends alone (a within with an open edge in the IR,
for a side that a column left of the axis never meets, as the rows stand centred
on it); "outside" meaning the column's centre line at or beyond the end, as
"within" holds its centre line (it would close the half width unstated, but
could move every block's columns that stand beside a row, and wouldn't serve a
size that swaps two ends); a side computed from the sizes, a switch whose
formula repeats the rows' placement's arithmetic to say where a row's end falls
(the diagram would keep a copy of the placement, per PDK, which drifts from it),
which is no rejection of a `when` as such: an entry, a row's end too, may stand
under any switch, one that names a variant or one of its sizes; the expansion
choosing each side from the placed rows where a column's joins place it (the
text would no longer mean what it shows); a column bound only against the bands
that it joins, by default (a supply column would be free to stand over the rows
that it passes, and `clear` rests on those orders); a refusal of an unordered
column that no join places (it wouldn't catch the resistor preamp's tail
columns, which moved within their contacts' range on a tie, and one wide enough
to would refuse the Miller OTA's `vdd` and `out` columns, which didn't move); a
space of a row of cells' bound of its own on each layer that it stands for, to
keep such a column off the cells (commit 316b242b0: the completion can find each
of the four relations between a column that `over` fixes and the bound
contradicted, and leave the pair without one, and the proof of the objects' own
spaces passes over a shape on a bound of no net, so the lowering returns the
column across the reserved interior and `finish` refuses it); a refusal of such
a column in the front end or the expansion, as step 1 built in the expansion
until the lowering held the cells' filled layers (the front end doesn't read
which layers a child fills, and the expansion reads no ring, and refused a
column that the solve can stand beside the row).

**`most_gap(a, b, length)` holds two columns' centre lines at most a length
apart, by the graph's distance of what stands for each, its run's piece or its
join; `stick_check` refuses a bound that two columns of different nets on one
layer plainly can't meet.** The first premise of
proposals/done/stick_column_places.md asks that an override exist where the
lowering's objective doesn't place a column where the design wants it: the
resistor preamp's steps stood 3.3 µm from the axis unstated, and its four
`left_of`s against unrelated contacts held them only by its quad's contact
pitch, where its probe held each pair of steps at most 340 and 280 nm apart, or
both at 600 nm up to 6 µm, and drew the cell that the orders draw, every track
and column in its place. The expansion states one distance for each statement
(orders.rs, `distances`): of each column, its run's first piece, a vertical
segment whose x is its centre line's, as the run is straight (one that a
continued upright rail parts into runs, each at its rail's middle, has no one
centre line, and is refused at the statement), or where it has no run its join,
a via or a junction, or else the row of cells' pin that it stands on, whose
point the distance holds within its terminal; named and labelled by the
statement's text, which the lowering's reasons quote. It takes no image: a
correspondence that pairs both columns carries the bound to their images, as it
carries a `left_of` against contacts. `resolve` refuses a column named twice,
two columns of two frames, and a length under 0; a length of `None` removes it
in a variant, as a gap statement's. Of two columns of different nets on one
layer that each draw a vertical run there, their height spanning more than one
line or an edge, and whose runs overlap in height, a bound under the layer's
least space, the PDK's, and half of each one's width is refused at its place:
the lowering reads a bound that leaves two shapes no order that keeps them apart
as `Unproven`, not as a conflict that names the statement, so the text says so
where the figures plainly settle it; the PDK's least is no more than the space
that the lowering keeps, so the refusal is never wrong. A column that only lands
at one line draws no run, only its via's pads, which the front end doesn't know,
so a bound on it is the lowering's to judge, as is a bound between the two
figures, or one that other shapes contest, which is the solve's conflict, naming
the label: Ledare's stand-in, two m2 columns 200 nm wide on sky130A, both landed
on one m3 track, held at the preamp's 340 nm, passes the check and is refused
so, as their landings stand their pads 630 nm apart, where the preamp's steps
land on staggered tracks and meet it. A column that stands on a row of cells'
pin alone, with no run, is held by the pin's point, which the IR's distance
takes (commit e6d56db4b), within the pin's terminal: as near as the pin lets it
stand, and a bound nearer than that is the solve's to refuse, naming the label.
Two labelled joins it holds up and down ("`most_gap(a, b, length)` of two
labelled joins holds their points at most a length apart up and down, ..."). In
its order against a column on its layer, where nothing else of either faces the
other, the pin's terminal stands for it, the whole of its support's rectangle
(`native.<pin>`), which the order keeps the other's metal clear of, not the
pin's point, whose footprint is its landing alone and could leave a run within a
long terminal beside it; `most_gap` keeps the point. Two columns on one pin take
no order, its metal joining them, nor do a strap's stops, which its pieces
order, judged by the pin's node before its terminal stands for it; two columns
on two pins alone take none either, the cell placing their terminals, but are
refused where the cell places them the other way across x than the written
order; terminals that overlap across x take no order, as two pins on one layer
that do stand one above the other, where their straps have room, or are one
piece of metal (`cells_twin_columns_turned.stk`). The cell's stagger doesn't
promise the parent's space in y: two pins' gap on m3 may meet the PDK's least,
280 nm on gf180mcuD, where the parent asks 310, and the expansion leaves any
further separation to the lowering's order completion, which keeps the space
that the parent asks between the two nets' shapes (spacings.rs, `what`). The two
pins are on one layer always: a pin stands in a column's chain only as its flush
station, a cell's pin of the column's own metal (run.rs, `flush_station`), and
the two-pin case takes pins only of columns on the layer that the order is on. A
column on a pin of another layer lands on it by a via, which stands for it at
the row, so such a pair takes the joins' case, its order of the via against the
other's terminal emitted. *Rejected:* ordering such pins' points across x (it
asks a space between landings that the cell keeps apart in y already, and
refuses X7 turned by 270 degrees on sky130A, whose straps fit). Such a column
takes no within of its own row, which its terminal, a cell's, holds within the
row's ends, as a within holds no pin. *Rejected:* `near(a, b, length)` (it reads
well, and stands outside the gap statements' family, where `most_gap` says its
sense beside `least_gap` and `exact_gap`); a word for the axis,
`near_axis(column, length)` (a column that a statement pairs with itself is on
the axis already); `least_gap` and `exact_gap` between two columns (the same
relation with the other bound, for when a block needs one); a distance of every
piece of each column (a straight column's pieces share its x, so one stands for
all, and more rows of the model would say nothing more); the refusal by Ledare's
drawn space or the vias' pads (the front end knows no pad, and the drawn space
differs from the PDK's on gf180mcuD, where a refusal by it could refuse what
draws); no check of the text, the lowering's `Unproven` alone (it names the two
shapes and not the statement, after the solve).

**`most_gap(a, b, length)` of two labelled joins holds their points at most a
length apart up and down, by the graph's distance across y of what stands for
each join; its kinds say its axis, two columns across x and two joins across
y.** A join's height is the lowering's: a track is a place in its frame's order,
its wires each at the height that the lowering chooses ("A diagram's orders
narrow the lowering's choices and never keep a layout legal, ..."), and the
objective stands a wire where its net's other joins pull it. The comparator's
charge pump, mirrored top to bottom, joins `pcg` from a logic frame's track to a
column between its halves' gates, and the two gates' resistances match only
where the join stands near the axis: the objective stood it 5.3 µm below, beside
the net's other joins, and the block's symmetry test failed by 3.1 Ω, about 0.29
Ω a µm of the column, against about 3.0. The block held it by
`above(pcg_ca, done_m3)`, an order against an unrelated via that stands 4 µm
below the axis, where it means a loose bound against a via on the rail on the
axis, `most_gap(pcg_ca, axis_via, 4000)`, a rail of the frame beside it. The
expansion states one distance for each statement (orders.rs, `distances`),
`across_y` set, of what stands for each join, its station, the node where its
column meets its line (`join_item`): a via, a junction where the column is on
the line's own metal, or the row of cells' pin that the column stands on on its
own metal, whose point's y the pin's window holds from its row's offset, as the
IR's distance takes it; named and labelled by the statement's text, as across x.
A join is a labelled `via`, as `above` takes one, `j := via(column)` in a wire's
list, a rail's or a strap's; `resolve` refuses a label that is a strap's landing
on a rail in the variant, which the rail's end holds, as `left_of` and `above`
do, and the reading refuses any kind but a column and a via, saying what to
write of a track, a wire, a rail and a join on contacts or gate straps: a track
has no one height, each of its wires taking its own; a wire and a rail are
bounded by a labelled join on them, the point that the design means; a join on a
set stands at each of its contacts. Any other band, or a frame, it refuses by
its kind alone, as a position that takes no such kind does, as nothing of one is
a point. `resolve` refuses one join twice, a column and a join, two joins of one
column on one line, a wire's track, a rail or the line that a strap stands on,
which stand at one point, the column's join there, and a length under 0; a
length of `None` removes the statement, as across x. The text settles which
joins are one point: the expansion's station is the column and the line
(stations.rs), which the front end's index lands each via on
(`Index::landings`), a strap's on its first rail's line or the row of its first
contacts or gate straps, so a rail's join of a column beyond the rail's end and
a strap's join of it on the rail's line are refused there, as two wires' joins
on one track are; the expansion holds the same refusal, so that the graph never
holds an item at a distance from itself. The expansion refuses what the text
doesn't settle, at the statement: a join where its column continues a cell's
rail pin that stands upright (upright.rs), whose station becomes the pin at each
end of the rail that the column runs on from, so that no point of its own stands
for the join, as a column that such a rail parts is refused across x. It checks
no figure: the front end knows no pad, and a join draws no run, so a bound that
shapes contest is the lowering's to judge, the solve's conflict naming the
label. Ledare's fixtures hold it on both PDKs
(draw/lowering_cases/most_gap_joins.rs): a join that its pair's contacts stand
5115 nm above a ground rail's via on gf180mcuD, 4865 on sky130A, held within
3500 and 2500 nm, stands within them, the least that the row between lets it
stand being 2490 and 1660 nm, and at 200 nm the bound is the solve's conflict; a
bound that the free drawing meets draws the same cell; a join and the next
frame's rail, 1680 and 1760 nm apart free, held within 500 nm; and under
`mirror_y` the joins' images too. Where only a wider gap between the join's rows
meets the bound, the free gap widens, to 5370 and 5045 nm, and the pinned one's
room is 5095 and 4885 nm, the least, at which it draws and a grid step short of
which it fails, the free one wider by the objective's later levels; where only a
narrower gap would, the lowering fails whatever the gaps, naming the statement
and the gap's floor.

Two joins of two frames are bounded, unlike two columns: `above` orders joins of
two frames, and the client's anchor is a rail of the frame beside the join's.
The frames' rows' offsets are the one solve's variables ("Frames side by side
are placed in the one solve, ..."), so the bound is one more relation of the two
frames' heights, which the IR's distance states with no code of its own
(stick_format.md, "The layout and its frames", lists it among what relates
them). As across x, it takes no image: a correspondence that pairs both joins
carries the bound to their images, as `mirror_y` and `half_turn` stand images at
mirror heights and `mirror_x` at equal ones; and a join and its image under
`mirror_y` or `half_turn` stand twice their height from the axis apart, so
`most_gap(j, image, 2 * n)` holds each within `n` nm of the axis, with no word
of its own. It pairs nothing, so it holds no two tracks at mirror heights ("No
statement holds two tracks at mirror heights where what leaves them leaves both
the same way."). Where the joins stand on things whose heights the rows give,
the bound holds the gaps between the rows, which the IR's distance says ("Two
items of the graph are held at most a distance apart, across x or across y,
...").

*Rejected:* `least_gap` and `exact_gap` of joins or tracks (an exact one would
state a height, a coordinate, which the lowering never takes, "The routing IR
states no coordinate; ...", and a least one has no client and keeps two things
apart, which `above`, `spacing` and `least_spaces` say already); a track as an
item (it has no one height, its wires each taking their own); a wire as an item
(its height is the one where its join stands, which a label on the join names as
the point that the design means, and one item of each kind keeps the word's two
forms apart); a rail by its name (a second spelling of a via on it, and a rail
item of the IR's whose point would be its row's, not where anything joins it); a
keyword for the axis, `most_gap(a, b, n, along = "y")`, as a script writes it
("A script's `most_gap` takes its axis by `along`, ...": a script's via has an x
and a y, where a diagram's column has one x and no one height, and a join is a
point, so the kinds say it, and a keyword would let a diagram write a column up
and down, which has none); a column and a join (no client: across x a join
stands on its column, whose run the bound would hold, and up and down a column
has no one height); two joins of one frame only, as two columns are (the
client's anchor is the next frame's, and `above` takes joins of two frames);
another word, `near_height` (a second word for the bound, whose sense `most_gap`
already says beside the gap words).

**A strap's landing at its rail's end is held there by the IR's own relation,
not by an approximation.** stick_format.md's "Straps" lands a strap between
things side by side on the end of each rail that it lists, on the side where its
other joins stand. The expansion lands it by a via at a pin of the rail, whose
window holds the via's pad within the rail, anywhere along it; a within at an
end holds it at the end ("A column written within a band's ends is held there by
the IR's own relation, ..."): the via within the rail's object
(`native.<row>.rail`), at `LEFT` or `RIGHT`, on the rail's layer, its pad there
flush with the rail's end. Flush: the via's point is held equal to the object's
edge less its held pads' outermost offset, rounded inward to the grid, as two
differences with one reason, in place of that edge's bound, so that the pad's
edge stands at the end, or less than a grid step inside it where the pad's
offset leaves the end off the grid, where an equality to the end itself would
leave the solve no point. That offset is its room's, so where the solve chooses
the via's cuts, the end holds each option's pad where it takes that option, the
discovery problem the range of the options' points, and the single-cut pass the
point within the rail alone ("A column written within a band's ends is held
there by the IR's own relation, ..."). The within names the rail's layer:
unnamed, the outermost of the via's pads on every layer would stand at the end,
a wider m2 pad, and the m1 pad that lands on the rail inside it. The end is the
rail's object's as the rows place it, never the drawn metal: a rail that the
diagram takes on past that end, as the Miller OTA's `ground` runs on m1 to
`vss_right` from the end where its strap to `ground2` lands, keeps that end,
from which the wire that continues it starts (graph_rows.rs, `anchors`), and the
landing's pad and that wire's metal, of one net, are one conductor; the within
needs no continuation, nor a continuation a within, so the landing and the wire
never both continue the rail from one point. The expansion states it for every
such landing (run.rs, `rail_end`), named and labelled, as an order is, by that
end in the diagram's words and the via, `right_end(ground)/<via>`; without it,
the landing could stand anywhere along the rail, and `finish`, DRC and LVS would
be no different, as an order narrows the lowering's choices and never keeps a
layout legal ("A diagram's orders narrow the lowering's choices and never keep a
layout legal, ..."). It narrows the solve, but not the orders' completion: a
scratch probe that held each landing at its rail's end took the current DAC's
open order choices on gf180mcuD from 538 to 186, before a frame's tracks kept
their written order strictly, which took them to 167 alone; the within leaves
them at 167, and at 183 on sky130A, as the passes that find the completion's
candidates hold a landing's via by its point within the rail, the single-cut
pass, or by the least that any of its rooms asks, the discovery problem
(graph_footprints.rs, `withins`), neither at the end. No block's area moved with
it, and only the Miller OTA's cell. The end is the one on the side where the
strap's other joins stand, counted among its joins one after another, an empty
bracket as none (`Strap::landing_end`), which the front end's checks and points
and the expansion all read, so that none of them can take another end; a rail
with joins on both sides, or with none, has no such side, and the front end
refuses it at its place until the format defines one, rather than holding it at
an end that the format doesn't give, as the symmetry points' convention of its
left end would. One end of a rail takes one strap: two straps that landed on it
would put their vias, each flush with the end on m1, and so their cuts, in one
place, which no diagram needs; so the front end refuses the second at its place,
as the text alone decides it, where each strap stands in a variant and which end
it lands on (stick_format.md, "Each variant checks", "Drawing"), until a diagram
needs it, which then lists the joins of both in one strap. *Rejected for the
second strap:* the refusal in the expansion (it needs no placed rows, and
`stick_check` would pass a diagram that the expansion always refuses); the
second landing held at the end too (the lowering would have to draw two vias of
one net with their cuts at one place, which no diagram asks and no test of the
lowering's holds). *Rejected:* the rail's m1 taken on past its end to the
landing, as a column beyond the rail's end lands ("A landing's pad on a rail is
the rail's metal, ...": it changes the drawn cell, and the strap would land
beyond the rail, against the format's text); orders of the landing's via against
what stands near it, a row's bound or the rail's straps (stricter than the end
that the format says, as for a column within a band's ends); `anchors`' hold of
a segment that continues a rail (it holds only a segment on the rail's own
layer, m1, and a probe that held a strap's pin there failed the Miller OTA,
whose `ground` continues on m1 from that end already); the via's point at the
end (its pad would overhang the rail, against the pin's window and the format's
text); the landing beyond every other join of the rail (stricter than the end
that the format says); within a distance of the end (a number in the IR that no
client gives); the end exact, off the grid too (no point of the solve, which
stands on the grid, meets an end that a pad's offset leaves off it);
stick_format.md's rule loosened.

**A strap that lands on a rail's end, where the rail's metal 1 is taken on
beyond that end to a column that the strap doesn't list, is refused by the front
end only where the text establishes that nothing can part what of one net it
leaves unjoined there, and elsewhere drawn, the drawing's words of a failure
that names a shape of each side saying what to write.** The rail's metal taken
on beyond the end where a strap lands runs on the strap's line toward its other
joins. The landing's pad and that metal are one conductor ("A strap's landing at
its rail's end is held there by the IR's own relation, ..."), but that metal and
the strap's other landings, and the column's landing and the strap's metal, are
shapes of one net that the routing doesn't join on their layers, which the
lowering's proof holds apart as it holds two nets ("The lowering fills the gap
between two shapes of one net that its proof takes as one conductor, ...").
`fd_ota`'s left-to-right draft met it (proposals/frame_fill.md, step 5): two
frames' bottom rails joined by `strap("vss", ground_b, ground_o, layer = "m2")`,
`ground_o` taken on to `vss_ol`, on m2, in the gap. Of two frames the drawing
said that `ground_o/left_end-vss_ol` and the strap's landing on `ground_b`
lacked a separation that no order could give, naming both shapes but not why
they met or what to write; of three frames or more it showed only as a conflict
whose narrowing stopped at its work limit. The front end refuses it at the strap
where three things hold, which the text alone gives: the column's metal is the
strap's layer or above it, so that its landing has metal on the strap's layer on
the strap's line, which the strap's metal would meet, unjoined, wherever it
stood between the strap's landings; the strap lands on another rail too, past
whose end the landing must then stand, so that the rail's metal 1, taken on as
tall as the rail ("A tap row's rail taken on beyond its row is a wire that
continues it, ..."), runs through that rail's end; and the rail is of its PDK's
height, one row of contacts and no `width` of its own, whose pins stand at one
height, so that nothing on its line stands above or below another (sky130A's
pins of such a rail stand 85 nm above its row's offset, the least and the most
alike). A minimal form, two frames' rails so joined on m2 and the right one
taken on to a column on m2, failed in the lowering so on both PDKs, "no order
can keep them apart", when the refusal was set aside. Elsewhere the lowering may
part them: Sol's review of #301 drew two frames 10 µm apart whose rails a strap
on m3 joins, the right one taken on to a column on m2, below the strap, which
main lowered and the first form of this refusal refused; it is the stick case
`landings_strap_over`, through DRC and LVS on both PDKs. So there the expansion
records the strap's landing over the rail taken on (`Expanded.run_on`): the
rail's side, its metal taken on beyond that end, by its pieces' prefix, and the
columns' landings, by their stations' names, and the strap's, its own pieces and
landings and each other rail's that it lands on, by prefixes, and the stations
of the columns that it joins on its line, by name, and what to write; and the
drawing says it after a failure that names a shape of each side, an unproven
separation where one of its pairs is of the two sides, one each, or a conflict
whose rows name both, as it says the expansion's words of two rows' joins kept
apart ("Two rows' contacts, or two rows' gate straps, that face each other on
one wire share one via, ..."). Sol's re-review of #301 lowered one rail `g`
taken on to `v` on m2, a strap on m3 from `g` to another column `u` on m2, and
`most_gap(u, v, 400)`: the proof lacked `v@g` apart from `u`'s station on the
strap, `u@strap.vss.u-g`, which the strap's prefix doesn't begin, so the words
were missing, where the stations by name now find it (at 500 nm it lowers). The
words, of the refusal and the failure alike, move the join rather than add it: a
column that both the rail and the strap list joins two lines of two frames,
whose heights the text doesn't relate, which the expansion refuses until an
`above` orders the two joins; with the column listed by the strap alone, the
minimal form lowered on sky130A, where it failed as `fd_ota`'s draft did. No
block's diagram has such a strap, and the blocks' layouts are unchanged.
*Rejected:* the routing joining them, the strap landing on each column that it
passes over or the rail's metal joined on m1 to the strap's other landing (a
join that the text doesn't write, against "Everything in a stick diagram is
written out, ...", and a diagram that draws today would draw another cell); the
refusal wherever the rail is taken on under the strap, as this decision first
had it (it refused the reviewer's diagram, which draws); the refusal by the
layers alone, without the other rail and the rail's own height (a strap on one
rail, or a rail tall enough to stand a landing beside the strap's metal, may be
parted); the refusal in the expansion (`stick_check` would pass it); words from
the proof's lack alone, as the drawing gave them (the proof sees two shapes, not
a strap's landing and a rail taken on past it, which only the text holds); the
decide pass keeping the two apart (it does, as the orders' completion relates
them as two nets: where it fails, the contradiction is the geometry's, not a
missing order).

**A landing's pad on a rail is the rail's metal, so a column lands anywhere
along a rail, and on the metal that takes the rail on beyond its row, ordered
against none of its straps.** A via at a pin of a tap row's rail has its pad on
the rail's layer held within the rail by the pin's window, and a via where a
wire that continues the rail ends has its pad within that wire, which is the
rail taken on. Such a pad adds no metal outside the rail, so the lowering's
proof asks it no space on that layer from what else of its net touches the rail.
A column that a rail lists so lands anywhere along it, between the row's straps
to the rail or over one, without an order against them, where `columns` places
it (stick_format.md, "Rails"); one beyond the rail's end lands on the rail's
`m1` taken on to it ("A tap row's rail taken on beyond its row is a wire that
continues it, ..."), each piece after the first from the via where the one
before it ends. Such a landing joins its tap row, so neither it nor what ends at
it is ordered against that row. As that `m1` starts half the rail's height
within the rail's end, a landing beyond the end stands within the rail by that,
less a grid step, at most. *Rejected:* ordering a landing against the straps on
either side of it, as the audit proposed (the diagram would have to place the
straps, whose contacts the rows place, and each order would keep a landing a
spacing from a strap that the rail joins it to); exempting any two shapes of one
net from the proof (they can still make a notch, which DRC counts); the lowering
choosing the straps that a landing stands between (a disjunction, which it
doesn't choose); extending the native rail when placing the rows, or a pin
window beyond the rail's end (as for the rail taken on: "A tap row's rail taken
on beyond its row is a wire that continues it, ...").

**A column in brackets with a wire's contacts lands on the wire where it stands,
at or between the first and the last of them, its pad the wire's metal.** A
column that a wire lists in brackets with a set of contacts (stick_format.md,
"Where the joins stand") is a via from the wire's layer to its column's: in the
graph a `Via` `on` two of the wire's vias, which the lowering orders along the
wire's run. The lowering keeps it on the wire's line, at or between the x of
those first and last contacts; its pad on the wire's layer joins the wire's run,
so the proof asks it no space from the wire's contacts, vias and escapes, and
the text orders it against none of them: its x is its column's. The contacts'
number and places change with the process and the sizes, so the text can't say
between which two a column lands, and the column's own orders do
(proposals/done/routing_pictures.md, gap 7). Its cut may stand on the cuts of
the wire's vias, as both gf180mcuD and sky130A stack vias, in every m1-to-m3 via
that Ledare draws too; where a process's rules keep a landing's cut a space from
a cut of another layer on its wire, the lowering refuses the landing, naming it
and the rule, as it would stand in one gap between contacts, which nothing says
(as for a landing on a rail between straps, above). *Rejected:* placing the
landing by the text, between two contacts that it names (the audit's proposal:
one text would mean another gap on each process and size); a landing counted
from a set's end (the count changes with the sizes, which places it by the text
again); orders against the contacts' vias either side (no rule asks for them on
these processes, and each would keep the landing a spacing from metal that the
wire joins it to); where a process doesn't stack vias, the lowering keeping the
landing in the gap where a first solve placed it (a disjunction that the
lowering chooses, which no process needs: one that doesn't stack vias would fail
every m1-to-m3 via anyway).

**A column in brackets is held against the joins written before and after its
brackets, on the stops as the rows place them, in every run: it lands among the
stops in its brackets that stand right of every stop written before them and
left of every one written after, and where none does, the later of two joins
that the rows place against the text is refused, naming the column.**
stick_format.md's rule ("Where the joins stand") holds a column in brackets
against what is written before and after them, as a column outside brackets is
held. The run holds the latter by its groups: each group of stops between two
columns written outside brackets stands right of the one before, or the later
group's first join is refused, naming the columns between them. A column in
brackets starts no group, so the stops written before and after its brackets, up
to the next column outside brackets, stand in one group with those in them, as
placed, and its landing (`Via.on`) spanned the first and the last stop in its
brackets, which the rows may place on either side of a stop written outside
them: `placed_order`'s rows with
`wire("tail", [contacts(tail, "tail"), a], contacts(pair, "tail"))` landed `a`
on the via of `pair.tail.sd.5`, with `pair.tail.sd.4` left of it, and nothing
refused it. Each such column is judged on its group's stops, each by the middle
of its contact's window across, as the groups are (expansion/brackets.rs,
`stand`): it may land on the stops in its brackets that stand strictly right of
every stop written before the brackets and strictly left of every one written
after, its landing narrowed to the leftmost and the rightmost of them; a column
over a set (`over`) stands on its middle contact or between its middle two, each
of which must stand there. The stops are the run's physical ones: a via that a
facing join shares (facing.rs), or that a join reaches along the track
(reach.rs), is one stop, standing at the join that keeps it, so a column can't
land on a via that it shares with a join outside its brackets, which it must
stand beside; and every written occurrence of a stop counts, so a contact on the
frame's axis, which both halves' joins take and the run keeps once (`twice`),
holds the column on both sides that its joins are written on. Reach takes no
join that stands in brackets with a column (reach.rs), so a reached via never
joins a bracketed join to an outside one; a facing via does, as one via is all
that stands on two overlapping windows, and the column then can't land on it. A
reaching join of the rule's second pass keeps a stop of its own on the wire's
metal, a junction at its place across (reach.rs), and the check still places it
at the kept via: the rule takes no pair with another stop between its two joins
or at either's place, so no stop in a column's brackets stands between the two
places, and either gives the column the same stops to land among, as
expansion/margin_tests.rs holds of a column in brackets beside a pair of the
margin. Where no stop in its brackets does, the later join is refused at its
place, naming the column: one written after the brackets that the rows place at
or left of one written before them, or of every stop in them; the brackets'
join, where every stop in them stands at or left of one written before; or the
join after them, where the stops in them stand on both sides of the place left
and none in it. A stop whose join is already refused, as two facing feet are of
which the column stands in brackets with one alone (expansion/feet.rs), counts
on neither side. Turning the rule on for every run moved no drawn layout in the
repository: the goldens, Stick's suites, //ledare/tests, //blocks and the
framework tests, 5785 tests, passed unchanged, no block's DRC or LVS ran again,
and every block's expansion stayed byte for byte the same (step 3's review,
rounds 4 and 5). A diagram whose column in brackets can't stand where the text
puts it, which drew it on the wrong side before, is now refused. The expansion's
fixtures `bracket_order_refused` and `bracket_order_landed` hold the rule on a
row of transistors' contacts, `bracket_axis_refused` on a contact on the axis,
expand_tests.rs on two gate straps that share a via, and units_feet_cases_test
on rows of capacitor units' feet. *Rejected:* the rule for a run that takes feet
alone, as first written (it would leave ordinary contacts silently misplaced,
against the text); refusing a column in brackets wherever a stop written outside
them stands between the first and the last stop in them (refuses texts that the
rows can hold, the column landing on a stop clear of it); orders in the graph
between the landing and the stops outside (the lowering would refuse what the
rows can't hold in a proof's words, at no join, and `Via.on` can't hold a
landing strictly between two stops); a landing narrowed to the place between two
stops written outside the brackets where no stop in them stands (the landing's
two nodes would be those stops, which it may stand on, against the text).

**The expansion names what it makes of the graph and the statements from the
diagram's labels, never from a count, lists the graph in the diagram's order,
and keeps each name's provenance beside the graph, in a message of its own; the
IR carries none.** It is the rule by which it names the rows' declarations'
rings and frames ("Stick's expansion writes a variant's rows' declarations as
Python's API writes them, ..."), whose names it uses: a frame's name is its
declaration's. A labelled thing is named by its label; a wire without one by its
track and its net, and where the track holds two of the net's wires by its first
join too; a via by its column and what the column joins; a strap by its net and
its ends; what a set of contacts makes of one contact by its wire and the rows'
name of the contact; a correspondence by its statement's text as `print` writes
it, without its `when`, which says only where it exists, after its frame's name
where the layout has several, as two statements of one word over the same lines
may differ only in their columns and `about`; and a statement that the graph
holds, a `left_of` or an `above` among them, by its text as `print` writes it,
which is also the label that the lowering's reasons quote. A name that two
things would share is refused, as a fault of the rule. The rows' contacts, rails
and objects keep the rows' names, the request's pins and objects, which the
expansion selects by row, kind, net and order, never by their spelling, as the
lowering reads none (proposals/done/lowering.md, "Names are the clients' keys"),
but a contact's support, the object named after its contact, `native.<contact>`,
as the rows' crate names it and the lowering reads it (`Contact::obstacle`): two
of a cell's pins of one port may stand at one place on two metals, on one net
(`<row>.<instance>.<port>.0` and `.1`), and their supports differ in their names
alone. The graph lists its nodes and segments in the order of the text, as the
solve breaks its ties in the graph's order ("The metric solve breaks its ties in
the graph's order"). The provenance gives each name its entry's text range and
what it is in the diagram's words, which the diagnostics at the diagram's places
and the reports in its names read (proposals/done/stick_blocks.md, steps 3 and
6). It traces every object of the placed rows that the lowering may name, a
band's bound, a tap's rail, a contact's support and a row's metal, whatever
names it, at its band's definition, each found by its row and its role
(`Object.row`, `Object.role`) and recorded with its row (`Origin.row`), so that
a report places the objects that the lowering's order completion names, which no
order of the expansion's does (the preamplifier's ground tap's rail,
`native.vss.rail`), and `expanded_text::problems` tells a rows' object, which
the graph need not name, from a stray. A procedural layout's script writes the
same message (proposals/done/procedural_layouts.md, "The output's contract
(3a)"), each place with its callers (`Origin.callers`), the text ranges of the
calls of the script's own functions through which the word's call was made, the
innermost first, which a diagram's places, having no functions, leave empty.
*Rejected:* a picture's fall-back to a count (`N+3`, `.2`, a collector's
`bus0`), which an edit elsewhere moves, so that a statement or a report can't
name its thing for good; the provenance in graph.proto (the IR keeps no client's
syntax, proposals/done/lowering.md, "A program on a general IR"); a contact's
support by its row, net and rectangle (each of two pins of one port at one place
on two metals would match both supports, and be refused); a rows' object traced
only where an order or a within of the expansion's names it, as it was until
proposals/done/stick_blocks.md's 6c (a conflict that the completion's orders
made named the ground tap's rail with no place), or at the statement that names
it, a support at its set's call (two places for one object, which what names it
chose); the rows' objects' provenance in a field of its own (a reader would read
two lists for one lookup).

**The expansion takes the front end's judgements of the text from the `Variant`,
the images of the symmetry statements' points and the pairs that the written
order binds, and judges again only what needs the placed rows.** `resolve`
already pairs the points of a diagram and judges which orders its text binds,
without distances ("`resolve` judges a diagram's symmetry, its orders and its
shields on the text alone, ..."); the `Variant` carries what it finds
(proposals/done/stick_blocks.md, step 2), and the expansion refines it on the
placed rows: two sets of contacts that are images into their contacts' pairs,
each contact with the one at its mirror place as the rows place them ("A
contact's image under a symmetry statement is the partner net's contact at its
mirror place, ..."), a statement's sets that may give its centre into the two
contacts of its `about`, and an order between two things into the graph's orders
between their nodes and segments. Of each symmetry statement it reads `Judged`:
its points' images, its lines' images, from which it finds the gaps that it
keeps each other's images, whether its centre is free across its lines, and the
sets that may give its centre. What it judges itself needs the rows: which
contact of a set stands at the mirror place of which of its image's, which two
rows' contacts or gate straps face each other on a wire and share its via ("Two
rows' contacts, or two rows' gate straps, that face each other on one wire share
one via, ..."), a column between two bands' ends that the rows' widths order
against its text, and a matched group whose centroids the derived gaps could
move apart ("A group in several rows across a derived gap is declared symmetric
top to bottom"). Where the `Variant` lacks a judgement that the expansion needs,
the front end gains it, which the expansion then reads, as the dependency runs
that way alone ("Stick's expansion depends on its front end, never the reverse,
..."). *Rejected:* the expansion judging the text again (two implementations of
one rule, which could disagree on a diagram); the expansion reading the
`Document` (it reads a `Variant` alone, "The front end's results are typed by
stage, ...").

**Two rows' contacts, or two rows' gate straps, that face each other on one wire
share one via, the upper one's, which the expansion finds on the placed rows;
two rows' gate straps, or two rows' contacts but those of a resistance-critical
net or of a matched group's device, too near across for a via each, or a space
past it, share one too, at one of the two, which the other reaches along the
track; a contact and a gate strap never share one.** Two face each other where
one via can stand on both and no column of the wire is written between their
joins, the upper escaping down to the wire and the lower up. Contacts shared so
since step 2a (proposals/done/stick_blocks.md); gate straps since the inverter's
port, whose picture strapped both rows' gates on m1 to one via between the rows.
Without it a diagram can't say that: a wire listing both rows' `gate` joins runs
from one via to the other at one place across, which the lowering finds
contradictory, and an m1 `strap` of the two gate straps is a shape that it holds
apart from the other's escape to the via, so the inverter's diagram took a track
for each row's gates, which made gf180mcuD's cells 0.295 um taller. Whether two
face each other is a fact of the placed rows, so the expansion judges it
(above); the front end's checks of which rows a wire may name hold for `gate`
joins as for `contacts`, and the shared via is one node, so the two joins are
one point of the symmetry statements, as two facing contacts are. One wire so
collects both rows' contacts, as the rows engine collected the two quads' lower
quad's `t` and the tail's: they are both rows' together, left to right as each
PDK places them, so the order of the two joins in the text means nothing (it
writes the upper row first: stick_format.md, "Where the joins stand"), and a
mirror image that swaps them says the same; the expansion makes the upper row's
first either way, as the graph's order breaks the lowering's ties. In the IR a
collector takes a side per contact of a set that its client orders, as the IR
knows no positions. *Rejected:* a word or a keyword that asks for the shared via
(facing joins share one already, for contacts, and a word would make two texts
of one construction); a collector of two sets in the IR
(`collect(..., facing=...)`), which can't order their contacts without
positions; sharing between a contact and a gate strap of one net (a diode's,
which a `strap` joins on the row's own metal, and which the rows place side by
side rather than one above the other); the front end judging it (it knows no
placement, "The expansion takes the front end's judgements of the text from the
`Variant`, ...").

One via stands on both only where their windows overlap across by an escape's
width at least: each escape holds the via at its contact's place across
(lowering.md's "up alignment"), and the lowering keeps that place within the
window shrunk by the escape's end, half the layer's least width each side, as
`placing::wide` rounds it to twice the grid (expansion/facing.rs). Two whose
windows overlap by less, as any overlap once took as facing, gave a shared via
that the lowering found contradictory ("contradictory geometry constraints: ...
up alignment ... down alignment"), so taking them as apart moves no layout that
drew. Two that don't face each other take a via each, which stand on the wire at
one height and so, centre to centre across, at least the cuts' size and space
apart, and the pads on the escapes' layer at least half of each via's own least
pad and the layer's space apart, as two shapes of one net that the routing
doesn't join on it (the proof's rule, above: "lack a proven separation, as
shapes of one net ..."). A via's least pad is a matched device's where its own
join's contact is marked as one's metal (placed.proto's `Contact.matched`) and
the descriptor gives a figure of that layer around the via's cut
(`signoff.matched_cuts`, which `PdkLayers` reads as `Tech::matched_enclosure`
does, held equal by frontend's `pdk_layers_test`): the cut and the figure on
every side, as the lowering draws a matched device's first via ("A matched
device's first vias, ..."). Elsewhere it is the narrower side of the
descriptor's least pad. So under a wire on m2, gf180mcuD's two vias need 520 nm
where neither join is marked, from the via1 cuts' 260 + 260 nm, 730 nm where
both are, 260 + 2 × 120 nm pads and m1's 230 nm, and (500 + 260) / 2 + 230 = 610
nm where one is; sky130A's need 400 nm either way, 150 + 2 × 55 + 140 nm, as its
figure is of li around mcon, below m1. The bound holds of two pads that the
proof keeps a space apart, and it keeps every two that the expansion judges so:
of the cases in which the proof takes two shapes of one net as one conductor
(passes/proofs.rs, `one_conductor`), one object's, shapes that meet at a point
of the graph, what touches a native terminal and a wire that continues it, two
that meet pins of one piece of native metal, and a via's pad that a rail holds,
none holds of two such vias' pads on the escapes' metal. Each is its own join's
via on the track at its escape's end, never at a pin, which only the wire joins,
on its own metal, and a pair one of whose vias a third join shares isn't judged
(below). So no pair keeps the descriptor's least pad for want of knowing that
its pads are apart; one keeps it where its join's contact isn't marked or the
descriptor gives no figure. The matched figure was counted from 2026-12-06:
before it the bound was the larger of the cuts' size and space and the narrower
side of the least pad and the metal's space, 520 nm on gf180mcuD for any two,
from the via1 cuts (the pads' figure was 490 nm), and a scan of
`gates_offset.stk` from 0 to 1000 nm in 10 nm steps, by both straps marked,
either alone, neither and `no_matched_enclosures` statements that clear one or
both, found the lowering refusing every sample that the figures now refuse (520
to 720 nm with both marked, 520 to 600 nm with either alone), so it moved no
layout that drew; the figures refuse nothing new on sky130A or where neither
join is marked. Where the farthest apart that the two points can stand is under
the larger, no drawing exists: the band is where both hold, too little overlap
for one via and too little room for two, and windows that overlap partly but
stand far enough apart take a via each (expand_tests.rs,
`gate_straps_that_overlap_by_an_escape_share_one_via`: 225 nm of overlap, a via
each), but for a pair within the hand-off that the rule's second pass takes
(below). The expansion refuses a pair in the band that the rule below doesn't
take at both joins, with how far apart the vias can stand, what two vias need
and why, how far the windows overlap against the escape's width, and the remedy:
each row's contacts or gate straps on a track of its own, the net's two wires
joined by its column, which the inverter wrote before facing gate straps shared
a via. That refusal is a subset of what the lowering refuses, as the bounds are
the descriptor's least figures, which the lowering's pads never undercut:
gf180mcuD's via1 needs 0.52 um, and a downstream inverter's 2-finger NMOS over
its 4-finger PMOS put the two gate straps' windows, each one escape wide, 0.49
um apart, which the lowering refused with eight pairs that lacked a separation
and no word of the cause; natively placed, straps 90 nm apart with 140 nm of
overlap failed as a contradiction and are refused now (lowering_cases'
`gates_offset.stk`).

In the band, two rows' gate straps, and two rows' contacts, that the rule takes
share one via anyway (proposals/shared_via_any_offset.md, steps 3 and 4;
expansion/reach.rs). It stays at one of the two joins, which keeps its escape
and its access; the other's escape ends at a turn, a junction marked as a
joint's, `<wire>/<contact>.turn`, from which a piece, `<wire>/<contact>.piece`,
runs along the track on the escapes' metal to the kept via, and it has no
access: the graph that a script's `reach` writes and the lowering draws as one
region ("A joint of two rows' joins on one via is drawn as one region, ...").
The candidates are found after the aligned sharing, among the joins that share
no via: two of one group of the wire, of one kind and on one layer, the upper
escaping down and the lower up, in the band. So a join that shares an aligned
via is no candidate, and a third join near it takes a via of its own, neither
refused nor recorded, as a pair one of whose vias a third join shares (below). A
pair of candidates reaches where all of these hold, each for its reason. They
are gate straps, or contacts of which neither is excepted (reach.rs,
`excepted`): a contact is excepted where its net is one that the block states
resistance-critical, as the user decided on 2026-12-06 (the proposal's
"Decided", 2), or where a MOSFET of its row with a source or drain on its net is
a member of a matched group, which is the proposal's reading of that decision
and not part of it: a contact's piece carries its row's current through metal as
narrow as an escape, which the other row's contact doesn't, and whether that
matters to such a net or group is a design judgement that the tool shouldn't
make unseen. It goes by those intents, which the block's facts carry to the
expansion (frontend/facts.rs, `Facts.resistance_critical`, `Facts.groups`), and
not by `Contact.matched`, which follows the enclosure: a `no_matched_enclosures`
statement clears that and says nothing of a piece, and a device whose other end
is on a resistance-critical net sets it on a contact of a net that is neither.
The placed rows don't record which device a contact is of, and a head merges
several devices' metal, so every MOSFET of the contact's row with a source or
drain on its net is read: a row that holds a matched group's member beside a
device of none, on one net, keeps the contacts of that net on this rule, which
errs towards the refusal. Each is the other's only candidate, as which pair of
several would reach is a choice that nothing in the text makes. The wire is one
metal above the escapes and each window is one escape wide, so that each via has
one place across, which is what step 2 qualified (a wider window or a taller
stack is the proposal's "Open"). No other stop of the wire stands between the
two across or at either's place, as a contact of the wire's net between two gate
straps, or a gate strap between two contacts, has a via and a pad of its own
where the piece would run. The wire keeps two stops once the two are one, as a
wire of the two alone would lose its run, which its `pin = True` exports and a
`width` of its net on its layer sizes. No column stands in brackets with either,
as where a column in brackets stands with one via for two isn't said. Their
`cuts` agree, of every written join that takes either terminal, and the shared
via takes the one stated, as an aligned one does. And every symmetry statement
that maps either join maps the two to the two joins of one reach, the keeping
one's to the keeping one's, as a statement that mapped a keeping join to a
reaching one would ask for the via at two places across: where that fails of any
reach, every reach that the statements link to it keeps the refusal (reach.rs,
`unlike`), judged once every run is made, and only where no run is refused, as
any refusal stops the expansion before its statements. Every other pair in the
band keeps the refusal, which a candidate not taken has whichever condition
fails, so no pair is drawn otherwise than before but one that reaches. Which
join keeps the via follows from the wire's stops in order as they stand before
the reaching pairs share theirs, once aligned joins share their vias, a
column's, an end's and an edge's among them (run.rs, `seats`): of the two, the
wire's first or last stop keeps it, so that the run spans what the text lists,
and a pin at an edge runs from the edge to the kept via; where neither is, the
upper one, as an aligned via is the upper one's. An order holds the wire's next
stop beyond the reaching join beyond its turn, where that stop is no edge of the
cell, as the run's pieces hold the stops that it passes and nothing else holds a
column beside both joins, as the step 2 cases held it by hand. For the symmetry
statements the two joins are one point, the via that they share, which the via
that a join's label names is too, and the turn pairs with its image's turn, at
its reaching join's place across and the wire's height. Another net's escape on
the escapes' metal from a band on one side of the wire's track to a track on its
other side, whose window stands within the two joins' windows across, meets the
piece, as it would meet a `strap` there, and the expansion refuses it at the
reaching join and at the escape's, naming the piece and saying what to write:
order the tracks so that the other net's track is on its own row's side, or give
each row's gate straps, or contacts, a track of their own. A contact's access
names the vias of every contact that the wire takes as its envelope, whose cuts
the lowering chooses together; the kept via is among them, and a reaching
contact has no access, so nothing more is asked of contacts. The figures that
part the band from a via each are the descriptor's least, which no drawing
undercuts, so every pair that the first pass takes is one that drew neither way
before, and in steps 3 and 4 no layout that drew moved: no block's expansion
golden or layout golden changed (2026-12-06, `//framework_tests/...`). Step 5's
second pass, below, takes pairs that drew. Measured: step 2's sweep drew every 5
nm grid point to a space past the figures ("A joint of two rows' joins on one
via is drawn as one region, ..."); on real rows lowering_cases'
reaching_tests.rs draws, through the expansion, the downstream latch's wire with
its column before both joins and the upper join the outer one and the lower, a
column on each side, an edge's pin, a lower strap reaching the nearer of two
upper ones and an upper strap reaching beside a third of its own row, neither of
whose pairs with the third is refused or recorded, stated cuts, the grid points
on each side of what two vias need (one stack 5 nm under it; at step 3, from it
on a via each and the pair recorded, two stacks at 730 nm both marked on
gf180mcuD, 400 nm on sky130A and 530 nm unmarked on gf180mcuD, where 520 and 525
nm failed in the lowering, which step 5's second pass takes since), a reaching
strap alone marked with the matched enclosure on m1 and m2, two reaches that a
`mirror_x` and a `mirror_y` pair, each held to the joint's checks, and the pairs
that a `half_turn` about their own middle, a `mirror_x` of a strap on the axis
and a `mirror_y` whose upper joins keep refuse; the expansion's reach_tests.rs
holds the rest of the rule on moved straps; and `gates_reached_diagram` in
framework_tests/private, step 2's fixture written as a diagram, signs off by
finish, DRC, LVS and matching on both PDKs, its six variants under the figures
reaching and sky130A's two marked ones, whose straps stand 450 and 580 nm apart,
past 400 nm, taking a via each. Of contacts (step 4, 2026-12-07):
lowering_cases' joints_tests.rs draws the joint of two rows' drains, each graph
as the expansion emits it, at sampled offsets across the band with every
marking, the via kept over either row and the reaching drain on either side, on
both PDKs, held to the joint's checks, and its ignored sweep, run with
`JOINT_SWEEP_JOINS=contacts`, drew all 4,440 placements of every 5 nm grid point
to a space past the figures; reaching_contacts_tests.rs draws through the
expansion two rows' drains with the outer one keeping the via and with a column
on each side, a `mirror_x` of two reaches, one stack at 5 nm and 5 nm under the
figure, and a via each from the figure itself, which two drains draw at 520 nm
on gf180mcuD, where gate straps fail, and refuses as before a drain of a matched
group's device, one whose mark a `no_matched_enclosures` statement clears, and
two of a resistance-critical net; the expansion's reach_tests.rs holds the rest
on moved drains; and the fixture `drains_reached` in framework_tests/private,
whose two NMOS sink a use's 100 uA through one shared via, signs off by finish,
DRC, LVS, matching and the electromigration check on both PDKs, which qualified
the joint of contacts before the rule was on. The reaching drain's whole
extracted path to the wire's pin is 0.13 and 0.14 Ω longer than with a via of
its own on gf180mcuD, 1.9 and 2.1%, and 0.24 and 0.41 Ω on sky130A, 0.6 and
1.1%, across placements whose kept via and m2 run differ too, where the keeping
drain's path, which no piece joins, measures 6.97 to 9.26 Ω on gf180mcuD. The
metal that the reach adds, from the reaching escape's edge to the kept via's
nearest cut along the track, is at most 255 nm, 1.1 squares of the escape's
width. The shared via carries 0.28 of gf180mcuD's via1 limit at 125 °C and 0.48
of Ledare's estimate of sky130A's, derated to 125 °C (the proposal's "What was
measured", "Two rows' drains on a piece"). No block's expansion golden or layout
golden changed (2026-12-07, `//framework_tests/...`), as a block that draws has
no pair in the band, which the expansion refused before. *Rejected:* the
exception by `Contact.matched` (it follows the enclosure, as above); recording
each contact's devices in the placed rows (a change of the rows' message and of
the devices' terminals, for the pairs of a row that holds a matched group's
member beside a device of none on one net); a word or a keyword that asks for
the piece (the offset that it answers isn't in the text, a word would be written
on one PDK and not the other, and facing joins share a via already); the
lowering choosing between one via and two (it takes a graph and places it, and a
second lowering where the first failed costs its time and may fail for another
cause); one via for every two rows' joins however far apart (a long piece blocks
the escapes' metal across the track and moves layouts that draw, the folded
cascode's among them); the via always at the upper join (where the lower is the
wire's last stop, the run would end short of it, and the pin with it); reaching
only by the bound before step 1 (matched straps 520 to 720 nm apart on gf180mcuD
would still fail); the margin past the figures in this step (it takes pairs that
draw: step 5); the image condition judged by expanding again without the pairs
that fail it (each such pair is refused either way, as a candidate that the rule
doesn't take keeps the refusal).

A space past what two vias need, the rule takes pairs in a second pass
(proposals/shared_via_any_offset.md, step 5, as the user decided on 2026-12-06,
its "Decided", 1): the hand-off is what two vias need and the escapes' metal's
least space more, under a wire on m2 960 nm on gf180mcuD with both joins marked,
840 nm with one and 750 nm with neither, and 540 nm on sky130A (facing.rs,
`hand_off`), as the figures alone leave pairs that the lowering can't draw with
two vias, on what no figure of the vias gives: gf180mcuD's unmarked straps 520
and 525 nm apart, its one marked strap's from 610 to 640 nm where the marked
one's matched pad faces the other row's strap, and sky130A's one marked strap's
at 400 and 410 nm, either way (lowering_cases' reaching_margin_tests.rs, each
drawn before the step and after it). The second pass finds candidates among the
joins that the first leaves sharing no via, by the same conditions, too near for
the hand-off, as in one pass with the hand-off a join could have a second
candidate past what two vias need and a pair that the first takes would be
refused; a candidate pair too near for a via each that the first doesn't take
the second doesn't either, as each of its joins has as many candidates or more
and the other conditions are the same. Of its pairs, the expansion holds the
run's stops across as with a via each: the reaching join's stop on the wire's
metal is a junction, `<wire>/<contact>.stop`, which a `Distance` of 0 holds at
the turn's place across, and no order holds the stop beyond, as an order of the
turn's keeps the next stop the turn's shapes' space beyond it, 0.31 um on
gf180mcuD, which the piece to the reaching join's via doesn't: a column beside
the pair that the rows' end pressed against it draws with two vias and failed
with the order, and stands where it did with the junction. The run's height
across is the lowering's, as any wire's, and one stack for two can move it, and
with it the wire's and its columns' exported shapes: between rows whose two
escapes' lengths add up to the same at any height, the solve's choice among
equal heights changed with the graph (measured in review: sky130A's pin at the
left edge at 450 nm from y 2100 to 2465 nm; `pin = True` with the lower strap
right of the upper one down by 430 nm on gf180mcuD at 600 nm and by 250 nm on
sky130A at 450 nm; a column's pin at the bottom edge, which ends at the wire's
track, from y 3085 to 2655 nm on gf180mcuD at 600 nm). The user decided on
2026-12-07 to accept that move, for a pair on any wire, whatever it or its
columns export: the rules are to stay as simple as they can, layouts that change
are acceptable now, as are API breaks, and what matters is that drawing blocks
gets no harder and that layouts don't fail for reasons that the author can't
foresee. So a pair of the second pass draws on one via wherever the conditions
take it, and its pins stand where the lowering puts the track. The shared via is
drawn as the keeping join's own would be, so that join is the one whose via the
two would draw otherwise (reach.rs, `kept`): the one whose contact is a matched
device's metal where the other's isn't, where the descriptor's figure widens the
via on the escapes' metal or the wire's, as gf180mcuD's 120 nm of m1 and of m2
does, which would otherwise widen a pad beside metal that the narrower one
cleared, such as another net's via on the same track or an escape whose place
its contact holds; the one whose own `cuts` the other's don't state; the one
that a `no_end_pads`' `at` names by its label where no statement or another
names the other. Where they ask for both, a via each, and where none asks, the
first pass's rule. A wire of the two joins alone keeps a via each, by the first
pass's condition, as its run would go. And a pair whose images under a symmetry
statement don't reach the same way, or whose piece another net's escape across
the track meets, keeps a via each, which the expansion makes by running again
without it, refusing nothing (expand.rs, `expand_freeing`): its record is
today's, and the lowering judges the two vias. So of the margin's failures it
leaves its marked strap nearer the column with a `no_end_pads` naming the other,
at 610 and 640 nm on gf180mcuD, refused on m1 at 0.19 and 0.22 um under m1's
0.23 um (reaching_margin_tests.rs). No block's expansion golden or layout golden
changed (2026-12-07, `//framework_tests/...` and the blocks' 31 layout golden
tests), as no block of this repository has two rows' joins on one wire within a
hand-off of each other: the nearest that the expansion records, the folded
cascode's on gf180mcuD, stand 3745 nm apart. Measured on real rows
(reaching_margin_tests.rs): one stack at the last 5 nm grid point under each
hand-off and two from it on, of gate straps by each marking on gf180mcuD and on
sky130A, and of unexcepted drains, unmarked on both PDKs and on gf180mcuD the
keeping one's device marked and both, by sources on a net stated
resistance-critical; the pairs that failed with two vias, refused on m1 before
the step and drawn on one stack after it, a wire with `pin = True` among them;
each pin form, the wire's `pin = True`, its pin at the left edge and
`pin = [c, d]`, and a column's `pin = True` to the top edge and its pin at the
bottom edge, with either strap on the right, on both PDKs, one stack, and each
pin the rectangle that the routing as solved gives it, its layer and all four
coordinates, as the lowering drew the run and placed its nodes; the margin swept
every 10 nm from what two vias need to the last grid point under the hand-off,
by each marking, either strap on the right, of six forms of the wire and its
column with no pin, the wire's three and the column's two, 1,104 pairs on
gf180mcuD and 672 on sky130A, every one drawn on one stack and held to the
joint's checks (2026-12-07, by the ignored tests of reaching_margin_tests.rs,
712 s and 548 s), and a sample of it in the suite; the column against the rows'
end; a marked strap keeping its via beside another net's wire on the same track;
a strap that a statement names keeping its own; a `mirror_x` of two pairs of the
margin, both taken, and one whose image isn't, which keeps a via each and draws;
and the expansion's margin_tests.rs holds the rest on moved straps and drains.
*Rejected:* one pass with the hand-off (above); a via each wherever taking would
change the kept via, its mark's enclosure, its `cuts` or what a statement names
(on the latch's wire, every gf180mcuD placement of one marked strap that failed
with two vias had the marked strap reach by the stops, and would have kept
failing); the first pass's order beyond the turn (above); holding the run's
height as two vias would have it (the expansion doesn't know it, as the
lowering's solve chooses it among others); a via each on a wire that exports a
pin, or whose column does (built in review and undone by the user's decision of
2026-12-07: a rule to remember for a move that is acceptable, which left the
pinned wires' failures at 520 nm standing); reckoning the strap's metal as the
lowering does, in place of the space (a second derivation of the lowering's
geometry, the proposal's "Decided", 1); the margin's refusals, a symmetry
statement's or a crossing escape's, of pairs that draw with a via each.

Beyond those bounds what the lowering draws decides, which the escapes' least
figures don't give: under a wire on m3, gf180mcuD's matched gate straps' stacks
have m2 pads of a matched device's too, 500 nm with m2's space of 280 nm, which
need 780 nm, and 750 nm apart they fail where unmatched ones draw
(`gates_offset_m3.stk`); and a strap's via faces the other row's strap metal
across a gap that nothing fills short of a space past the figures, as
gf180mcuD's unmatched straps did at 520 nm, its upper strap alone marked from
610 to 640 nm, and sky130A's one marked strap at 400 and 410 nm, which the
second pass now takes where its rule does (above), and which a wire of the two
joins alone, as the scan's was, still fails on. So the expansion records each
pair that takes a via each (`Expanded.apart`): the upper join's via and escape,
the lower's, the layers below the wire's metal where they stand apart (the
escapes' metal, each cut up to the wire's and each metal between), and the
words. The refusal and the record are of two joins that each take a via of their
own, as their remedy is a track for each row, once the reaching pairs share
theirs: a pair that reaches is neither refused nor recorded, nor is either of
its joins with a third. A pair one of whose vias a third join shares is neither
refused nor recorded: the shared via serves both rows, so a track for each row
leaves the row of the join that takes its own with two landings as near on its
track, and whether those draw there the expansion can't tell. They fail alike
where the two are too near of their own: gf180mcuD's MG1 over MG0 on MG1's via
and MG2 1820 nm beside MG0 in its row on its own, under an m3 wire 2000 nm wide,
fail in the lowering on the two vias' via2 arrays
(`gates_shared_and_apart_wide.stk`), and with each row's gate straps on an m3
track of its own fail alike on MG2's and MG0's
(`gates_shared_and_apart_split.stk`), where the same joins at the net's own
width draw. They draw where the shared via carried what the other row's join
asks: sky130A's MG1 with `cuts = "two_x"` over MG0, and MG2 1840 nm beside it,
under one m5 wire, fail on the shared via's m4 pad against MG2's via
(`gates_shared_two_cuts.stk`), and with each row on an m5 track of its own draw,
MG1's two cuts on its own track (`gates_shared_two_cuts_split.stk`); and a split
that moves one row's track to another layer may draw too, as gf180mcuD's two
contacts of one row on m2 with the other row's on m3 did in review. So the
expansion says the two rows' remedy of no such pair, right of some and wrong of
others, and the lowering says its own words alone. *Rejected* for such a pair:
judging it by the vias that its two joins use, and saying the two rows' remedy
of it (tried: the note then advised a split that left the same failure); a note
of its own naming the row's two landings (wrong where the shared via's footprint
is the other row's, as on sky130A above; and where it is right, a row's two
joins too near for a wide wire's vias fail so on a wire of that row alone, which
is no matter of two rows' joins on one wire). A lowering's failure says a
record's words after its own (failure_words.rs and diagram.py's `located`,
alike), each record once in the expansion's order however many of its shapes'
pairs lack, where the proof lacks a separation between one shape of each join on
those layers: two shapes of one join are joined, and on the wire's own metal the
two vias' pads are the wire's. A separation is the first pair's where its
lacking is one (`Unproven.lacking`), and each pair listed after it that the
proof marks so (lowering.proto's `Lack.unseparated`, which `proofs::lacked` sets
from each pair's lacking where it makes the pair, so that the solve's proof and
the drawing's check of its final geometry mark it alike), never a corner's width
or an unfilled gap. The listed pairs count because a block's second wire in the
band is listed behind its first: the downstream latch's `op` and `on` wires both
failed, and `gates_offset_twice.stk` holds a note for each of its two. The
lowering's own words don't change; the field only marks what it had already
found. Every such pair is recorded, however far apart: no figure of the
descriptor bounds the pads that the lowering may choose, arrays of cuts and
stated cuts among them, so a nearer bound could miss a pair that fails. Each
record carries its rendered words, one message for each pair of a wire's two
rows' joins that take a via each (m by n of a wire's m upper and n lower joins;
18 in folded_cascode's gf180mcuD variant): rendering them where a failure
matches would write the words, and the figures that the expansion judges by, in
both formatters again. Contacts follow the same rule, as `shared_too_near.stk`
showed the same defect (its lowering's refusal named the two vias and no
remedy), and their fix is the same code. The refusal is the expansion's, so it
comes before anything that the lowering would find of the same diagram, as each
of the expansion's refusals does: `shared_too_near_mirrored.stk` as first
written, whose wire took such a pair and whose mirror the lowering found
contradictory, now says the pair first and the mirror once the pair has a track
each, so the fixture keeps the pair's contacts off its wire to hold the mirror's
contradiction. *Rejected:* a threshold of the expansion's own past the
descriptor's bounds (it would guess at the lowering's pads and refuse what may
draw); taking the two escapes, the vias or the pads as one conductor in the
proof (above, on `t3/lowering-joined-run-conductor`); the lowering's generic
words alone (they name the shapes, not the two joins or what to write); saying
the note of the first pair alone (a second wire's pair, listed after it, would
get no remedy); a word in the diagram that asks for two tracks (the remedy is a
diagram of two tracks already).

**A contact's image under a symmetry statement is the partner net's contact at
its mirror place as the rows place them, on its layer, its window the same
across x under `mirror_y` and mirrored about the statement's centre under
`mirror_x` and `half_turn`; one with none there has no image, which the
statement doesn't hold.** It is the principle of stick_format.md's "Symmetry",
"A point has an image when, at its mirror place, there is a point of the partner
net, on the same layers", taken to the contacts of a set, whose places the front
end, which knows no distance, can't see: it pairs the sets by their rows or
halves and nets, and the expansion pairs their contacts on the placed rows
(placed.proto's `Contact.shape`), about the frame's axis, the rows' `|`, or a
written `about`'s midpoint. A row of cells' pins are such contacts, a child's
pins of a net (proposals/done/stick_hierarchy.md, "Symmetry over cells"), whose
layers the front end doesn't know either: it compares a join on them on the
route's layer alone, so the expansion compares the placed layers too, and two
joins on m4 whose pins stand at each other's mirror places on m2 and on m3,
whose vias differ, aren't images; and under `mirror_x`, which keeps each line's
height, the heights too, as a quarter-turned cell stands two pins mirrored
across x at two heights. A strap between rows lands on the pins as a wire does
and is paired so, its layer compared as a wire's is. A pin of a set that a
statement compares that has no image as placed is listed with the statement
(`Expanded.unpaired`), not refused, as the front end lists a point without an
image; so is a pin that `pass_through` passes, in a row that a statement
compares, that no other pin is the image of, as the proposal lists the DAC
comparator's one `clk` pin wherever it stands, on the axis too. The build's
expand step prints the list in `stick_check`'s words, which Bazel shows as the
action's output; `stick_check`, which places no rows, can't, and the front end
stays free of the expansion. It needs nothing of the lowering's. *Rejected:*
pairing by order, the leftmost contact of one set with the rightmost of the
other under `mirror_x` and `half_turn`, and in their order under `mirror_y` (it
pairs contacts that stand apart where a row's pattern repeats rather than
mirrors, as the Miller OTA's `M3 M4 | M3 M4`, or image rows place a device on
opposite sides, as the mirror bank's `r3` and `r2` under `mirror_y()`, which the
lowering finds contradictory); refusing two sets whose numbers of contacts
differ as placed (some of their contacts still stand at mirror places, which the
statement holds); a parameter on a statement that leaves out sets of contacts
(new syntax for what the contacts' places already say); refusing such a diagram
(it turns away a correct symmetric layout, as the mirror bank's, whose other
points the statement holds); pairing by the patterns' places in the front end (a
pattern's place isn't a contact's, as fingers split and share diffusion, which
only the rows' placement knows); pairing a cell's pins by their windows alone (a
via from m2 and one from m3 at mirror places would be held as images, which they
aren't), or by their x alone under `mirror_x` (a turned cell's pins at two
heights would be); dropping a pin without an image from the report (a child's
asymmetry would go unseen); the build printing the front end's points too (a
block's list, the Miller OTA's 27 points, printed whenever its declarations
rerun, where `stick_check` and the framework's golden show them); the cells'
pins' layers in the front end (the children's cells as inputs to it, which the
user's choice for Phase 1 defers: "A row of cells is a word of its own, ...").

**A symmetry statement's correspondence takes its centre from two contacts that
the graph holds as pins: a written `about`'s, which binds; else of the first set
and its image that the front end lists for it that hold a contact and its image
as placed; a statement that needs its centre across the columns alone, a
`mirror_x` or one free across its lines, may take them from a half of its
frame's rows and the other half, or from two pins of a lone cell.** The lowering
reads `about` from its graph's pins, the contacts of the sets that the statement
names. A written `about` on a `half_turn` is its sets' first contacts, or its
parts' (stick_format.md, "Halves"), refused at its place where the graph doesn't
take one, and no other centre is searched: a centre that the text states, about
a point off the rows' middle, isn't replaced by one that the expansion finds,
which a probe showed lowering at x = 0 where `about` asked for x = -1020 nm.
Else the front end lists each set and its image among the statement's points,
two before one that is its own image, contacts before gate straps
(`Judged::centres`), and where its points hold none and only the centre across
the columns is needed, each set of a left half and the right half's of the
partner net, whose rows' placement mirrors them about the frame's axis, a set
anywhere in its frame: the StrongARM's half turn of four tracks and the folded
cascode's three of channels hold no set; and each set of a row of cells of one
instance, a lone cell, and the same row's of the partner net, or the set itself
where the net is its own partner, two pins of the cell that may stand at each
other's mirror places, which the expansion takes where they do, as the rows'
placement stands a lone cell with its own axis, or its box's middle, on the
frame's (proposals/done/stick_hierarchy.md, "Symmetry over cells"). Each pair is
judged on the placed layers too, and under `mirror_x` on the heights. A
statement that pairs nodes and has none is refused at its place. A statement
speaks of its frame, which it is written in (stick_format.md, "Symmetry"): it
compares that frame's points alone, so that the other frames' aren't listed as
having no image, and takes its centre from that frame's rows; the lowering keeps
each correspondence about its contacts, which move across with their frame
(`$frame.<name>`), so each frame is mirrored about its own axis, as Ledare's
frames fixtures' PAIRS, two pairs side by side sharing their inputs, draws on
both PDKs and passes DRC and LVS. The gaps that a statement keeps each other's
images are its frame's rows'. *Rejected:* a pin added for the centre alone (the
lowering refuses a pin that nothing meets); a written `about` that falls back to
another centre (above); refusing a turn over tracks alone (the four would be); a
set of a row of transistors or of resistors without halves as its own image
across the columns (its contacts needn't stand about the axis, where a lone cell
is stood on it and the expansion takes only two pins that stand at mirror
places); a row of several cells without `|` taken as a lone cell (its instances'
pins needn't stand about the axis); the axis's x from the placed rows (the IR
states no coordinate, "The routing IR states no coordinate; typed objects place
what is given"); a statement over the whole layout of several frames (symmetry
across frames, which waits for a block that needs it, designed as placement's,
proposals/done/composition.md, decision 6).

**The front end's results are typed by stage: `read` gives a `Document`,
`switches` and `evaluate` a variant's `Switches` and `Values`, and `resolve` a
`Variant`, only of a variant that passes every check, which the lowering
reads.** A `Variant` holds the entries that exist, with ids, each reference to
the one definition that exists, each value typed with the keywords' defaults
applied, each via's effective `cuts`, the statements but `require`, and the
unpaired points. A `Diagnostic` is a place, a message and the variants that it
holds in, merged across them, none for one of reading. `stick_check` checks a
diagram in every declared variant of its block and prints each diagnostic with
its variants, then the unpaired points.

**A block's stick diagram is drawn by a chain of build actions, a step each: the
front end's declarations, the rows placed, the expansion on them, and the
drawing, the lowering with the finish; each is cached by what it reads, so Bazel
solves each declared variant once and an edit reruns only the steps whose inputs
it changes (the repo owner's direction: "layouts become actions that emit the
layout as data"; proposals/done/stick_blocks.md, step 3).** `block_layout`
(ledare/layout/layout.bzl) makes the four actions of a diagram's block on a
process: the rows' step a run of `place_rows`
(ledare/layout/rows/place_rows.rs), a program of Rust's that runs no Python
(proposals/done/procedural_layouts.md, step 2c); the drawing a run of the
drawing program, `draw` (ledare/layout/draw), a program of Rust's too, which
takes stick_layout.py's `draw` step's command line and writes its files byte for
byte as that step wrote them, as draw_test's expectations hold it, which its
comparison with that step recorded until the Python drawing went
(proposals/done/layout_in_rust.md, steps 7 and 8); and each other a run of
`stick_steps` (ledare/layout/stick/stick_steps.rs), a program of Rust's too,
which runs Stick's front end and expansion on stick_layout's command line as
diagram.py's functions ran them (proposals/done/layout_in_rust.md, step 8c):

1. `declarations` runs `stick_declarations` on the diagram and the variant's
   built files (its parameters in binary, its circuit from its schematic, its
   nets' images, the PDK's descriptor), and writes the rows' declarations and
   the statements that the rows draw by;
2. `rows` places the rows from them through the rows' crate, as the drawing
   program places them again (draw/draw_rows.rs), with the inputs that the rows'
   inputs' crate derives from the schematic's intents and the statements
   (`rows_inputs::request`), and a parent's children's cells, a `--cells` for
   each child, which its rows of cells place; refuses what the drawing refuses
   of the parameters, in its words, and writes the rows as the expansion reads
   them; it doesn't read the diagram, so an edit that declares the same rows
   places none again, nor any Python, so an edit of the layout's Python places
   none again either;
3. `expand` runs `stick_expand` on those rows, and writes the `Expanded`, in
   binary and as text;
4. `draw`, the drawing program, does what stick_layout.py's `draw` step did: it
   places the rows again (draw/draw_rows.rs) in the variant's circuit, a
   parent's of its circuit's blocks, each instance's its module's at any depth,
   given its children's cells (`--child-cells`, each with the child's target,
   which its errors name), whose rows of cells place each cell as an instance of
   the layout's cell; fails where they differ from step 2's; states the
   expansion's edges, pins and statements, lowers the graph once, running the
   lowering's program, which it finds in its runfiles (draw/lowering.rs), copies
   the expansion's fill-mirroring flag onto the cell where the expansion says so
   (`Expanded.top_to_bottom`), writes a layout of several frames' strips
   (`Cell.strips`, draw/strips.rs: "Everything in a stick diagram is written
   out, ..."), and finishes the layout, a run that draws afresh and writes
   nothing of a layout that a step refuses; then it writes what every layout
   action writes (draw/finishing_files.rs): the cells, the Drawing, the circuit
   as drawn, of which an action of its own writes LVS's netlist
   (layout_library.md, "A layout's reference netlist ..."), the circuit and the
   drawn GDS, which the fill action fills; and what its lowering chose, in the
   diagram's names, `name_<pdk>_choices.txtpb`, which no step reads ("Each
   drawing of a diagram writes what its lowering chose, ...").

**A diagram's subcells are drawn by chains of their own, one `map_directory`
template per level of the block's `subcell_depth`, each subcell's steps on its
own files alone, and the block's steps read their parts and cells, never the
rest of what the front end wrote of them; a script's by the same templates, the
host's plan and runs in place of the front end and of each subcell's rows and
expansion** (proposals/done/stick_hierarchy.md, "The build" and Phase 3; the
map_directory spike of 2026-11-21, which built and measured the shape on Bazel
9.3.3). The front end, step 1, is given three outputs beside its own
(`stick_steps declarations --subcells --parts --source`): the directory of each
subcell of the variant's call tree, `level_<k>/<def>/` at its level, with its
derived source, its rows' declarations and statements, its part and a
`call.<callee>` per callee ("A subcell's part is a cut of its block's circuit,
..."); level 1's parts alone, at the same paths, which the declarations' step
copies apart (`diagram.called_parts`); and the directory of the block's own
layout's derived source, whose declarations and statements are steps 2 to 4's
("A step of a diagram's build names the diagram's file only at its own lines,
..."). Each level, from `subcell_depth` down to 1, deepest first, is a template
(`_subcells_level`) that Bazel calls at execution, once the front end's
directory is written and, but at the deepest, once the level below has drawn its
`cells`, which it takes as a second input directory; it chains, for each subcell
of its level, its rows (`place_rows --part`), its expansion and its drawing
(`stick_steps expand --part`, the drawing program's `draw --part`), each an
action on the subcell's own files, the variant's, the children's cells and its
callees' files: its drawing, of the block's whole circuit masked by its part,
places its callees' cells and flattens them as the block flattens level 1's, and
writes its cells and its Drawing alone (draw/finishing_files.rs), and what its
lowering chose, at `<def>/` of the level's `cells`, `drawings` and `choices`,
the last a directory of its own, which no step reads, so that what a subcell
chose is no input of the block's. A subcell's callees stand at the level below,
each named by its marker, as the template sees file names and not their
contents: the template gives each step that reads one a `--callee` of it, its
part to all three and its cells, the level below's `<callee>/cells.binpb`, to
the rows and the drawing, never the expansion, which the placed rows serve. The
front end writes the tree whole, each callee a level below its caller and none
below the deepest, so a callee that the level below lacks fails the template, a
fault of Ledare's. The block's steps 2 to 4 then read its derived source, the
parts' directory (`--subcells`) and level 1's cells (`--subcell-cells`), its
drawing every subcell's, at every level, as each level's template takes the
whole of the level below's cells, so that every subcell's chain runs, as an
expanded action runs only where an output that is asked for needs it. So an edit
of one subcell reruns the front end, that subcell's chain, and each step of each
placer up to the block that reads its part or its cells, where they change: a
placer's rows and its drawing read its callees' cells, so they run again where
those change, even where the rows come out the same bytes and the parts are the
same, and its expansion, which reads its callees' parts and the placed rows
alone, only where those change, as no step of a placer reads its callees'
derived sources, declarations or Drawings; a placer's drawing that draws the
same cells again reruns nothing above it; an edit of its note reruns the front
end alone, whose outputs it leaves the same bytes; and the other subcells'
chains stay cached, siblings at its level among them (measured on `cut_nested`,
2026-11-22, MR of stick_hierarchy.md's N). A diagram without subcells has empty
levels, which expand to no action, and whose directories a consumer's sandbox
lacks, which each step reads as none (`diagram.subcells`, `place_rows`' and
`stick_expand`'s); its derived source, its own layout with the formulas that it
reads, is the diagram itself but for its note, as the front end refuses a
formula that nothing reads, so its steps read the same bytes as before and its
drawing draws the same cells. A level's three steps share the template's
mnemonic, `LedareSubcellsLevel<k>`, and run without the default shell's
environment, as the block's own steps do, each being a program of Rust's run
directly: so an `--action_env` change reaches neither the block's steps nor its
subcells' levels; each step is named in its progress message. Each output's name
is its def's and its step's, unique within the level, as two actions that
declare one output crash Bazel's server. *Rejected:* three templates per level,
one per step (each a barrier on the whole level's directory between steps, which
the spike found needless: steps declared in one template's output directories
chain); the block's steps reading the front end's whole directory (an edit of
any subcell's text would rerun the block's drawing, a CP-SAT solve, though its
cells were the same bytes); the parts copied by an action of the template's per
subcell (an action and a program for what the front end's step holds already);
the parts as a directory of the front end's own (a flag of `stick_declarations`,
in the files that Stick's ports edit, for a copy that its wrapper makes).

A procedural layout's subcells ("A script's subcell is a call of a top-level
function that a row of cells places, ...") are drawn by this shape too, as the
host writes what Stick's chain writes (`_script_actions`,
ledare/layout/layout.bzl). The host's plan is step 1's analogue, an action of
its own (`script_layout --plan --parts`, `LedareScriptPlan`), at the block's
`subcell_depth`, which `ledare_block` takes beside a script as beside a diagram
and the `script:` reference carries ("A tool that draws a diagram block at
parameters that no target declares runs the same steps in its process, ..."): it
writes each subcell's part and calls at its level, as the front end writes them,
and level 1's parts apart, as the declarations' step copies a diagram's, the
plan's own files at the same paths (`Plan::parts`), no subcell's source,
declarations or statements, which each subcell's run writes. Each level is the
diagram's template (`_subcell_levels`, `_subcells_level`), told by its chain's
`script` which steps to chain for each subcell (`_script_subcell`): the host's
run of its function, given its part and its callees' parts and cells
(`script_layout --part --callee`), which writes what a diagram's subcell's rows
and expansion write, and the drawing program in its script mode, given the same
(`draw --script --part --callee`), which writes the subcell's cells and Drawing,
and no choices, which are a diagram's names. The block's host run and drawing
then read the plan's level 1 parts and level 1's cells (`--subcells`,
`--subcell-cells`), as a diagram's steps 2 to 4 do. Every script plans, as every
diagram's front end writes its directories, since what a script places is known
only once it runs: a script without subcells plans none, in milliseconds, and
its levels expand to no action. The plan reads no child's cells, as the front
end doesn't, since it stops each function at its `place_rows`. Unlike a
diagram's steps, which read their own derived sources, every step reads the
script itself, a direct input, as a subcell's function may read any of its top
level's values: an edit of the script, a comment's included, reruns the plan,
every host run and every drawing, each subcell's among them, even where what
each reads of the steps before it comes out the same bytes, as Bazel reruns an
action whose own inputs change; outputs of the same bytes spare only the actions
that read them and not the script, the block's checks after its drawing. A
subcell's part alone can't key its host run, the script left out, as its routing
can change where its cut doesn't; and each drawing reads the script for the
places of its diagnostics. So the parts' copy apart keeps only the plan's other
files out of the block's inputs, as a diagram's does. The parameters' single
cuts that name vias (`at`) are stated in the drawing of each via alone: an entry
is a subcell's via where it holds a `/`, its path all of it before the last,
`upper/vss_landing` or `outer/pair/xn_foot`, the path that the sign-off shows it
at, as a script's names hold no `/`, and the block's own where it holds none, by
its name; each run states its own entries by their names there (plan.rs,
`drawn_statements`), so that a drawing's finish checks its own vias, and two
cuts may name their vias alike, as each cut names its own things; an entry whose
path names no subcell that the variant draws is refused, at no place of the
script's, as a stale parameter, rather than read as a via of another drawing's;
a statement of nets whole is stated in every drawing, as each holds its own cuts
of them. *Rejected:* the path read as the longest of the variant's subcells'
paths that an entry begins with, names free to hold `/` (a via of `outer` named
`pair/xn_foot` and `pair`'s `xn_foot` would be one entry); a field of
`SingleCuts` for the drawing (a second form beside the path that the sign-off
and the path statements already write, for names that two test fixtures alone
held). A script whose drawing fails names its subcell by its function, as a
diagram's names its `def`. `//ledare/tests/script_layout_test`'s `drawn_cut`, a
subcell mirrored, `drawn_turned`, one turned a half, `quarter`, one of no pair
turned 90, `drawn_nested` (at `subcell_depth = 2`), its variant
`drawn_nested_flat`, whose parameters draw its pair in its own layout, so that
its plan writes nothing and its levels expand to no action, and `cut_across`, a
cut across its pairs' axis, its mirrored subcells' pins joined by the block's
routes and their images, which its symmetry test compares, are drawn so on both
PDKs, through DRC, LVS, sign-off and the symmetry test, and each
`_goldens_alike_test` holds its build's drawing to `ScriptLayout`'s. *Rejected:*
templates and actions of the script's own per level (a second copy of the
levels' wiring and their callees' resolution, where only each subcell's steps
differ); the plan folded into the block's host run (the levels' templates need
its directory before the block's run, which needs their cells); the plan given
the children's cells (it places no rows, so a child's edit would rerun it for
nothing); planning only a block that states `subcell_depth` (a script with one
level of subcells states none, whose block's run, given no subcells' cells,
would fail); the parts' copy made by a wrapper or an action of its own around
the host (a process and a program for files that the plan holds already).

**A step of a diagram's build names the diagram's file only at its own lines:
the block's own layout's derived source is named as the diagram where it is the
diagram itself, byte for byte, and `layout` where it isn't, as a subcell's is
named by its def, so that no diagnostic cites a line of the file that holds
another statement** (proposals/done/stick_hierarchy.md, "The build": the cached
steps' diagnostics are their scope's, and nothing remaps them). A diagram
without subcells or a note, in the formatter's canonical text, which
`format.check` holds every `.stk` file to, is its own derived source, as the
front end refuses a formula that nothing reads, so its steps read the bytes that
they read before and name the file at its own lines, `drawn.stk:13`; one that
the formatter would change, a leading blank line being enough, isn't, and its
steps name `layout`. A diagram with subcells isn't: its derived source leaves
out its defs and its note, which stand above its layout, so its steps name the
derived source and a line of it, `layout:15:49`, and the expansion and the
drawing quote the line, as a subcell's steps name it, `ringed:12`. The front end
decides, before it declares the block's own layout, so that what it refuses of
the derived text is named so too (`root_name`, expansion/stick_declarations.rs):
the derived source against the file's text, the name `layout` a format's word,
which no subcell may take as its name. It writes the derived source under that
name into the directory `--source`, which the build declares, so that
`stick_check` and `stick_expand`, which name a derived source by its file, name
it so, standalone too. It refuses a `--source` or `--subcells` that holds
anything else before it writes anything: a rerun of the diagram under a note,
whose derived source is `layout`, would leave the earlier run's file of the
diagram's name beside it, which a step after could read as this run's, as a
subcell's directory that its layout no longer calls would be. The build's steps
after take the directory and read its one file (`diagram.derived_source`), and
the rows' step, which reads no diagram, is given the diagram's own path to name
in its refusals' first line, beside the declarations' sources (`layout:15`),
which it doesn't quote, as it doesn't quote a subcell's; of a subcell's rows it
names the subcell by its def, "its stick diagram's subcell ringed", never the
diagram's file, whose lines its sources aren't, as the drawing step names it. A
gap statement's place in the declarations (`StatedGap.source`) is a line of the
same derived source as its rows' are. *Rejected:* the file's own lines, by a map
that the front end writes beside the derived source or locations carried in its
declarations and `Expanded` (whatever step reads them reruns where any line
above the block's layout moves, and every def stands above it, a note's edit
among them, so an edit of a subcell, or of a note, would rerun the block's
expansion and its drawing, a CP-SAT solve; the same reason as S1's for
per-subcell outputs in their own coordinates, "A subcell's part is a cut of its
block's circuit, ..."); the diagram's name always (a step of a block with
subcells cited the file at a line inside a def, `cut.stk:15` for its layout's
line 95); a name of its own always (a diagram without subcells would name a file
in bazel-bin in each of its diagnostics, and its declarations, which name their
file, would change bytes); a name of its own only where the diagram has a `def`
(a note, or a text that the formatter would change, moves the lines too, which
comparing the bytes finds exactly); the name chosen by the declarations' step
after the front end's run, by its output (a refusal of the derived text comes
before any output, and named the file at a line of the derived source's, as the
block's own layout of two frames that nothing aligns, under a note); the derived
source written to a file that the caller names (`stick_expand` and `stick_check`
name a derived source by its file, so `--source=out/cut.stk` had them cite
`cut.stk` at a line of the derived source's); replacing what an earlier run left
in the directories (they are the caller's, and given the diagram's own,
`--source=.`, removing the earlier run's file of the diagram's name would remove
the diagram).

When a diagram matches its derived source apart from an SPDX notice, the
declaration step gives the downstream steps the original file with its notice.
They cite the diagram by filename at the original source lines.

Each step's outputs are build outputs, which `name_<pdk>_stick` shows, so a
step's result is inspected by building a target; the block's checks, golden,
tables and parents read the layout's outputs unchanged. No block code runs in
any step: the parameters are decoded by the descriptor set of the protos of the
block's code (blocks.md, "A block's layout is its stick diagram or its
procedural layout, one of them: ..."), and the schematic is the circuit that
`name_<pdk>_schematic_circuit` wrote. The lowering and the finish share an
action, as the lowering's request is built from the drawing's snapshot and,
between its first request and its drawing request, the caller places the rows
again where the solve put them (draw/lowering.rs's `again`): an action of its
own would rebuild the layout to replay what it drew, for no input that the
finish reads apart from it. An edit of the diagram reruns the front end and each
later step whose inputs change; the diagram's places are in the declarations
(each row's `source`) and the expansion's provenance, so an edit that moves
lines reruns the steps after them, the lowering among them. A parent's
children's cells, each the Library that the child's own layout action drew
(layout_library.md, "A placed block's cell is the one that its own layout drew,
..."), go to the rows' step and the drawing alone, which place them: the placed
rows carry each cell's pins as contacts, its own shapes on `m1` to `m5` and the
cuts between them as objects of their layers and nets, and its row's bound by
the layers below those metals, none of them ("A row of cells' cells' own shapes
on `m1` to `m5` are objects of their layer and their net, ..."). The expansion
reads the pins for the joins and the bound for the orders that keep other bands'
tracks and columns off the row (stick/expansion/orders.rs), on the layers that
the bound stands for, and the lowering keeps the routing its space from the
cells' own shapes; the front end checks a row of cells against the schematic
alone, its instances and their connections (stick_format.md, "Rows of cells").
So an edit that changes a child's cells alone reruns its parent's rows' step and
drawing, and its expansion only where the rows that it places differ, the
expansion's other inputs being the same bytes; an edit that changes more of the
child, as its width, which the parent's merged parameters and circuit hold,
reruns the parent's front end too. A join that a cell can't take is refused
after the front end: by the rows' placement or the expansion, at the diagram's
place; or, for a via's pad that doesn't fit within its pin, by the lowering, at
the diagram's place too unless a statement requires two cuts whose pad the pin
can't hold, which is refused as geometry that it can't draw (stick_format.md,
"Rows of cells"; proposals/done/stick_hierarchy.md, "Risks"). *Rejected:* the
steps in the process that draws the layout, block code calling them (blocks.md,
"A block's layout is its stick diagram or its procedural layout, ..."): a
parent, a sweep and a test drew the child there, and a lowering, a CP-SAT solve,
ran once per ancestor; one action for all four (no step's result to inspect, and
a diagram edit that declares the same rows would place them again); an action
for each of Stick's programs alone, the steps in Python run from a shell (the
drawing is Python's, and one program of Ledare's holds what the steps share, the
variant's flags and the words that say which step of which block fails; the
declarations' and the expansion's steps need no Python, and may run their
programs as the rows' step runs `place_rows`, which nothing has asked yet); the
rows' step in Python, as it was until proposals/done/procedural_layouts.md's
step 2c (a Python process, whose start costs more than the placement, and an
edit of any Python that it imported placed every diagram's rows again); the
lowering in an action of its own, its results replayed by the finish (above);
the places stripped from what the lowering reads, so that an edit of comments
reruns no solve (a second form of the declarations and the `Expanded` to keep,
and the rows' errors on widening would lose their lines); the children's cells
given to the front end and the expansion too, so that the front end knows each
cell's pins, layers and edges and refuses a join that can't reach before any
solve (deferred past the stick hierarchy's Phase 1, not refused: a cell input to
`stick_declarations`, `stick_check`, `stick_expand` and the editor's targets,
and the front end's facts grown by each module's pins, box and edges, in the
files that Stick's ports edit, for an error that the placement and the expansion
give at the diagram's place a step later).

**Stick's front end and expansion are programs, protobuf in and out, which the
actions' steps run, not an extension of Python's.** `stick_declarations` and
`stick_expand` are the programs that the harness, the draw report and the search
already run (done/lowering_in_rust.md, Decided, 8 and 13, for the lowering's
alike), and an action runs a program as a step that users can compose; a process
costs little beside a lowering. Ledare's rules give the actions and the tools
their paths; nothing finds them in the runfiles by a place of its own. The
expansion's package lets `//ledare/layout/stick` see it, whose aliases give its
program to Ledare's rules ("Stick's expansion depends on its front end, never
the reverse, ..."). *Rejected:* a PyO3 extension called in the action's process
(a second interface to keep in step, and the drawing is the only step that needs
the process's `Layout`).

**A tool that draws a diagram block at parameters that no target declares runs
the same steps in its process, given a reference to the block's diagram that the
build writes, never one found; a script block alike.** The sweep, the spec
runner, a standalone golden test, framework_tests' size variants and the layouts
of a parent's children that a tool draws first (layout_library.md, "A placed
block's cell is the one that its own layout drew, ...") get a block's layout as
a reference, a diagram's or a script's, never Python's, which no layout is: a
diagram's, `stick:` and its schematic generator, label, diagram, descriptor set,
PDKs, Stick's programs, the drawing program and the block's `subcell_depth`, or
a procedural layout's, `script:` and its schematic generator, label, script,
descriptor set, PDKs, the host's program, the drawing program and the block's
`subcell_depth`, each file by its path as the tool finds it
(`_drawer_reference`, ledare/ledare.bzl, which fails at analysis for a block
with neither), with the files in its inputs or runfiles.
ledare/layout/references.py refuses any other reference, naming the two, and
gives each as what draws (`child_cells.Drawer`): for a diagram, `DiagramLayout`,
which writes the variant's files from the schematic and the parameters, as the
block's targets write them, and runs the steps, Stick's programs as processes,
as the actions run them, the drawings among them the drawing program's, a
process too, on the command lines that the build's actions give it, the rows
that each is given placed in the process through the rows' extension, by the
build's rows step itself, the crate that place_rows runs too (`placed_rows`,
`rows_step`), on the same inputs, no Python `Layout` made, its refusal raised
from its parts as the Python's `place` raised it, each of its kind, never from
its words: a DiagramError at the stage `placement` of the rows themselves, a
LayoutError, or a ValueError's own class; held to place_rows' byte for byte
(drawers/rows_parity.py) and to the rows that the build wrote (the fixtures'
drawer_rows_build_test) (`drawn_by_program`; `drawer_lines` holds a fixture's
lines and cells to the build's), so that what it draws is the program's, as the
build's is: the cell that it gives (`DiagramLayout.__call__`) and the drawing
read back from what the program wrote (`draw`, `drawn`, a `DrawnLayout`: the
rows that it drew on, in the lowering's own types, held whole to what the
program's last request to place them again places (`--placed-again`), or else to
those that the steps placed, the placement's whole result where the drawer
placed the rows, and the rules that they were placed by, of the PDK and the
statements' least spaces, none of it a Python `Layout`'s); where the program
fails, the drawer raises from the record that it writes of the failure, each
part apart (`--failure`, ledare/layout/draw_failure.proto; `run_drawing`), never
from its words: a refusal as its own LayoutError, `DrawingRefused`, in the same
words, whatever class the Python raised it of, a ConstraintError or an Unproven
among them, with what the words of the lowering's own refusal were made from,
which the record holds apart: the lowering's failure, of plain values, as its
result is raised again, the limits that the request that failed was solved at,
and of a conflict between native rows the room that its words asked for, as its
request found it, or the work limit that finding it met as they asked, which
they say in the conflict's place, the failure still the conflict, as the
Python's ConstraintError was (none of another refusal), so that a tool or a test
reads the room and the conflict as it read the Python's ConstraintError; with
every failure the program's step that failed, and of a refusal before the files,
`finish`'s among them, that the Python raised as another class than LayoutError
itself, a ValueError or a subclass, that class, so that the stick harness gives
each refusal the stage and the kind that it gave the Python's (framework_tests'
stick_layouts.py, stick_draw_report.py's `failure_kind`) without running the
program again, the class's name before the words, as the harness wrote the
Python's error; where `finish` refuses, what the lowering drew and chose, and
where the choices can't be said, what it drew, written for a caller that asks
for the record before the refusal, as no build line does; and an error that the
Python's step didn't catch as that error's class, an OSError's of its errno and
path; its subcells' first, level by level from the depth that the reference
gives down to 1, each subcell drawn on its own files and the parts and cells of
the subcells that it calls, the level below, then the block's own, given level
1's parts and cells, from its own layout's derived source; its front end refuses
a call deeper than that depth at the call, naming the depth that the block
needs, as the build's does, and a tree that isn't whole, a callee that the level
below lacks, is refused before anything is drawn, a fault of Ledare's, as the
build's template refuses it; for a script, `ScriptLayout`
(ledare/layout/drawers/script_drawer.py), which writes them alike and runs the
two steps, the host and the drawing program as processes ("A block's procedural
layout is drawn by two build actions, ..."), its subcells' first, the host's
plan at the depth that the reference gives and then each level's host runs and
drawings, as the build's do. A child that is a diagram or a script is drawn so
too (`--child-layout`), and a diagram or a script that places blocks is given
their cells, drawn first so (`child_cells.drawn`), which the drawing program is
given (`--child-cells`) and its rows of cells find by their modules, as the
build's draw step is given those that its children's layout actions drew
(`--child-cells`), so that the two draw one cell, and a script's host is given
them too (`--cells`); `DiagramLayout` and `ScriptLayout` refuse a parent without
them, naming `children`, on every call, their caches keyed by them too. A
declared child that no instance is drawn from, but whose generator made a placed
block, is drawn at its field's parameters and given by its module, as the build
gives every declared child's cells, so that a row of cells refuses a module's
two different cells in a tool's process as the build's does. The draw step makes
the schematic's block from the circuit (`Block.of_package`), the tool's process
has it from the generator; either places the instances' blocks, which a row of
cells flattens. No check draws one: a parent's matching action reads the cells
that its children's actions drew (layout_library.md, "A placed block's cell is
the one that its own layout drew, ..."), so a diagram's or a script's lowering
solves once per declared variant, in its own drawing action, never once per
ancestor. The checks' programs, which draw nothing, carry none of it (blocks.md,
"A block's layout code is apart from its other code, ...").
`//framework_tests/private:stick_chain_test` holds the actions' steps to the
harness's declarations and `golden/stick_expansions/` on the seven example
diagrams' 20 variants, and each fixture's golden tests drawn in a test's
process, Stick's and the procedural layouts'
(`//ledare/tests/script_layout_test`), hold its cells to those that its actions
drew. A tool or a test that reads what a script's host writes at parameters that
no target declares, or what its lowering drew, takes it from `ScriptLayout`:
`written`, the host's run alone, its outputs read as their messages, and
`drawn`, the drawing program's drawing read back with the host's `Expanded`
(`DrawnLayout`), as the double tail's procedural layout test reads it, and the
double tail's inspection too, which reads the lowering's `Drawn` and the rows
that it drew on (blocks.md, "The double tail's procedural layout is a block of
its own, ..."). *Rejected:* a file of the diagram's arguments found by the
layout's generator in the runfiles (a name built from a module, and a
repository's name written into Ledare's Python); a refusal's stage told by
running the program again to stop before `finish` (`--lowered`; Sol's review of
Commit 40db0c9a9: it lowered twice, and placed a refusal of the choices, which
`finish` comes before, at `finish`); the drawer's rows placed by running
place_rows as a process, its failure recorded for the drawer (each of the 55
sites that build a drawer's programs by hand, not from a reference, would need
its path); a refusal's kind read from its words (the opening of the rows' own,
which rows_placing writes); the drawer deriving the program's request to place
the rows again for itself (a copy of draw's); the tools refusing a diagram block
(a sweep is how a block's sizes are explored); each tool writing the variant's
files and running the host itself (three copies of `ScriptLayout`'s steps, as
the parity, renaming and derived gaps tests had them); a tool wrapping the
drawing step's `apply_lowering` to keep what it drew (a private name of
diagram.py's that each such tool would patch alike); a tool's process drawing a
diagram parent on `Block.of_package` of the variant's circuit, as the draw step
does (the generator's block places the same blocks, and keeps their origins);
and the children's cells written to files and read back as `--child-cells` (a
copy of `child_cells.drawn`'s cells through bytes, which hold the same
Libraries).

**A test that changes what one of a drawing's steps hands the next edits the
drawing program's data between the drawers' steps, by a testonly library, never
by an input of the program's.** The tests that pinned a layout's derived gaps in
the Python drawing's placement, and stated its lowering's choices on its
`Layout`, pin the gaps in the rows' declarations before the rows are placed and
put the choices before the `Expanded`'s statements (drawers/diagram_edits.py and
drawers/script_edits.py, `TestEdits`, `drawn_with_test_edits`, which run a
drawer's steps for a layout without subcells, a script's rows placed again from
the host's declarations), and read what the lowering drew and chose from
`--drawn`; derived_gaps_test's 41 layouts drew their four drawings each the
cells that the Python drew (proposals/done/layout_in_rust.md, "The tests of the
Python drawing's own state"). Bazel's testonly keeps every block's build from
the library, and the program reads the edited files as it reads the build's, so
nothing that the build runs changes. The statements are the graph's, as a
lowering's choices pinned are: one that the rows read too, as a net's single
cuts, changes the rows that the program places past the `Expanded`'s pins, which
the lowering refuses. A test that needs what no input of the program carries,
metal of another net past the lowering, which no diagram can draw over a row
kept clear, runs the program's own steps in its process on a layout's drawing
line, that metal the one thing set by hand between them (framework_tests'
stated_techniques_test), as the program refuses rows edited in its `--rows` and
the `Expanded` holds no shapes. *Rejected:* an input of the drawing program's
that gives pinned gaps and statements (a test's input in the program that every
block's build runs, whose binary would change and rerun every drawing); a hook
in the drawers' own steps (code that no block's build uses in the drawers that
they all run, which testonly can't keep from them); the pins written into a
derived diagram (Stick states no order or side, nor a gap between bands without
labels, diagram_choices.py says, now draw/choices.rs's `reported`).

**What fails in a diagram is reported at the diagram's places: the front end's
diagnostics and the expansion's refusals as their programs render them, the
rows' errors by the diagram's line, and each failure of the lowering's whose
records name the graph's things, a conflict, an unproven separation, unanchored
coordinates, values that the box decides and a work limit's or a budget's open
choices, with each thing of the diagram's in it named by its place, through the
expansion's provenance and its index; what fails in a script alike, each place
with its callers.** A step's error names the block, the stage and each place,
its line and carets under it (`DiagramError`); a failure's names keep their
graph names, each followed by its place,
`t_d.d/m1.d.sd.1.via (conflict.stk:13:40)`, as a name says which of a set's
contacts is meant, which a place can't, and after its notes each place's line
with what it is in the diagram's words (`located`): of a conflict, its rows'
routing objects, the rows' objects that only the completion names among them; of
an unproven separation, each lack's two owners, listed after its words where it
lacks more than one, and a ruled-out pair's rows; of unanchored coordinates and
of values that the box decides, each variable by its point, the lowering's own
variables of a row, a frame and a free centre (`$row.tail`, `$frame.first`,
`$centre.<name>`) by what the expansion records of them, `Origin.row`,
`FrameIndex.name` and the correspondence; and of a work limit, its words, which
count what its pass left open, then each pair whose order it left open, grouped
by the diagram's tracks and columns that hold its two items, as the index gives
them, the most pairs first, and each choice of vias' cuts by its group's first
via, which the words say stands for the vias that choose with it, as the record
holds no more of it (`OpenChoices.rooms`), and listing them would change the
lowering's record. Each name is looked up whole, never split by its spelling ("A
report of a lowering in the diagram's names reads the expansion's index, ...").
A name in a statement that a reason quotes keeps its words,
`no_end_pads(..., at='v')`, as the statement takes it as written, and is placed
in the list after. The located failure is of the lowering's class, with its
records and the limits that it names, each class holding a client's notes, and
of those whose words name the graph's things a client's `locate`, as a conflict
does, which the lowering's message refuses (`messages.failure_of`), so that what
reads a failure's records reads them alike and nothing sends a client's words as
the lowering's. A subcell's own drawing names its def's derived source,
`ringed:25:17`, as its steps do ("A step of a diagram's build names the
diagram's file only at its own lines: ..."). A script's errors are the host's,
rendered as the schematic's host renders them (`ScriptError` in a tool's
process), and a failure of its lowering's is located by the same `located`,
which shows after each of its places the calls of the script's own functions
that made it, the innermost first, `called here`, as the host shows its own
errors' (`Origin.callers`); a diagram's places, without callers, show as before.
An order's rows carry its name as their source (graph_rows.rs's `graph_orders`),
by which `located` shows the place of an order that its client leaves
unlabelled, as a script does, as `Design` did, with its callers; a diagram
labels each order by its text, which the rows' reasons quote, and shows no place
of it, as before. The action that fails prints it with the block, its process
and the step, and nothing that reads the layout builds. The harness's draw
locates as the drawing step does, and the draw report draws from the derived
source that the build's declarations step writes, so that a report's message is
the build's error's, of a copy under a note or of noncanonical text too, at
`layout`'s lines, and the report holds its places as records, each name with its
text range, line, column and what it is (`Outcome.places`), for a reader that
points at the text; its kind and its limit it reads from the lowering's own
failure. The room that a conflict needs is said by the diagram's gap statements
(proposals/done/stick_blocks.md, 6d), in place of `Layout.place_rows`' and
`place_frames`' gaps: each gap that must widen that an `exact_gap` pins, at that
statement's line with carets under it, which the rows' declarations carry
(`StatedGap.source`), the call quoted whole on one line where it is wrapped,
with the least that the room finds and where it stands placed, to raise it or
remove it; then, by their rows' or frames' names, those that the lowering widens
itself: a `least_gap`'s, with its statement's place, and those that no statement
states. `located` reads the declarations that its caller gives it, the build's
drawing step, a tool's process, the harness and the cases (`draw`'s `declared`),
and gives the room's words to the conflict (`ConstraintError.located`'s
`room_words`), so the lowering's records are as they were; a work limit's notes
of a diagram (not a script), where its pass, not the single-cut pass, left a
via's cuts or a gap open, begin with where what a drawing chose is
(`<block>_<pdk>_choices`, with the statement that states a via's cuts as chosen
where a room is open and a gap's where a gap between rows or frames is, and the
block's `<block>_stick_pin`, which writes those statements into the diagram from
a drawing at raised limits, "A block's `<block>_stick_pin` states back into its
diagram ..."), before its lists of pairs and rooms, so that the advice precedes
them (`_choices_note`); a room that gives no gaps, widens none, or widens none
that a statement pins, as of rows that a test declares, keeps its own words,
`Room.describe`'s. *Rejected:* the conflict rewritten in the diagram's words
alone (a place can't tell a set's members apart); a work limit's pairs listed by
the IR's kinds alone, as its words count them (a designer states an order of the
diagram's things, which its tracks and columns hold); each room listed with the
vias of its group (the lowering's record would change, which step 6 doesn't);
the located failure a class of the client's, or its text set without its records
(a reader of the kind or the limit would read the client's class, or a record
whose text isn't its own); a name inside a quoted statement placed too (the
statement's words would no longer read as written); the room's gaps read back
from the placed rows (they hold no statement's place, and a gap's place in them
would rerun the expansion where a line moves); each gap statement rewritten from
its two bands and its length (a formula's length, or `when`, would read
otherwise than written); a `least_gap` named to raise or remove, as an
`exact_gap` is (the lowering widens past its at least already, so changing it
cures nothing).

**A net that the schematic hasn't is refused in one wording,
`<module> has no net '<net>'`, `statements::net_problem`'s, at whichever step
finds it first: Stick's front end at each net that a diagram names; the
procedural host at the net of a script's `contacts`, `gate`, `contact_set`,
`export` and `matched_nets`; the statements' checks at a width's, a spacing's,
single cuts', a relaxation's and a shield's nets; the rows' placement at a tap
row's; and the drawing at a shape's.** One fault reads one way, whichever front
end wrote it and whichever step stops it, so a diagram's typo reads as a
script's, and words met at one step are the next step's. Stick's front end said
`"sx" is no net of the schematic`, the statements' checks
`sx is not a net of blk` and, of a relaxation, `unknown nets sx`, a script's
`contacts` that the row's contacts of it `are none`, its `matched_nets` that it
has `no distinct schematic counterpart`, and its `shield` passed the checks to
be refused by the drawing as having no column, where the rows and the drawing
said `blk has no net 'sx'`. The words name the module that the step reads, the
block's, a subcell's the block's whole module, as the rows read it, and quote
the net as Ledare quotes a literal, so no net, `''`, reads as written. Stick's
front end holds the block's module in its facts (`Facts.module`, in place of its
nets) and refuses through `Facts::net_problem`, which calls `net_problem`; its
crate depends on the statements' crate, which comes before `stick/` in the
layout's order and which the rows' crate, which the front end used already,
depends on, and it names no type of statements.proto. The procedural host
refuses the net of five words at the call, each by `statements::net_problem`
(the first four through `Inputs::net_problem`): `contacts`, `gate` and
`contact_set` before the row's contacts or the cells' pins of it, `export`
before whether it is a port, as a pin's net is its wire's, and `matched_nets`
before its counterpart; its statements reach the statements' checks, which it
runs at the call; a script's rail, which `rail()` returns unchecked, reaches the
rows' check at `place_rows()`, where Stick's front end refuses a rail's net as
it resolves it; and its shapes reach the drawing's check. A shield's net and its
shield are each checked so before whether the shield is a supply or a ground, as
Stick's front end checks both; whether the net has a column the drawing finds of
a net that exists. Stick's expansion refuses none, as a diagram's nets were the
front end's. A statement that names several such nets is refused once, each net
in these words, joined by `; ` in the order given (`statements::nets_problem`):
a width's, a spacing's, single cuts' and a relaxation's nets sorted, a shield's
net before its shield. A block's module's name is its schematic's base name and
a hash of the module's content (`canonical::module_hash`, of a script's
schematic and a drawn one alike), and `stick_check`, which checks every variant
at once, merges a diagnostic of one place and one message across the variants:
variants of one schematic content share the module's name and one diagnostic,
and variants whose schematics differ, their sizes among them, get one each; the
build's steps check one variant each. A refusal of another fault keeps its
words, of a net that the schematic has: a row's contacts or gate straps on it
that are none, a row of cells' set of no pin of it, an export of it that is no
port, a shield of it that has no column, a shield that is no supply or ground, a
net that is its own image under the schematic's pairs; and a `width` or
`single_cuts` that names no net, a via joined to no terminal, the lowering's net
"of the graph, its pins or what is drawn before it", a port that the schematic
hasn't, and the nets of a drawn schematic's intents, which the schematic's own
checks read. Python's `MatchedNets`, the routing inspection's, still finds such
a net no distinct counterpart: it is no front end's, and Python reaches
`net_problem` through no binding. Tests: the statements'
`a_net_is_the_blocks_or_none`,
`a_statements_nets_are_each_refused_in_a_nets_words` and
`a_shield_and_the_net_that_it_shields_are_the_schematics`, and the statements'
checks' tests, in statements/, draw/ (draw_layout_rules_test,
draw_stated_techniques_test and draw_test's golden file) and the procedural
fixtures' `spacing_unknown_net`; the procedural fixtures `shield_unknown_net`,
`shield_by_unknown_net`, `contacts_unknown_net`, `gate_unknown_net`,
`cells_contact_set_unknown_net`, `export_unknown_net` and
`matched_nets_unknown_net`, and matched_tests'
`a_net_that_the_schematic_hasnt_is_refused_before_its_counterpart_is_sought`, a
net of the module's that is its own image keeping its words; draw/'s
`ShieldNetScriptTest`, a script's shield of no net and by none, refused at the
call on both PDKs, and of a net without a column, refused by the drawing as
before; the front end's check fixtures' `schematic.stk`, a column's and a
spacing's net; draw/'s `DiagramDrawerTest`, a diagram's rail on both PDKs. Every
`block_layout` output was the same, byte for byte. *Rejected:* each step its own
words (one fault read three ways, by the front end and the step that found it,
and Stick's named no module); the format string copied into the front end (two
copies to keep alike, where the crate was in its dependencies already); the
module's name in the front end's facts beside its nets, or `net_problem` of a
set of nets (two tests of one net to keep alike, or a signature of two callers
changed for a third); a statement's first such net alone (a designer would fix
one typo to meet the next); a script's word's own words for such a net, that its
contacts are none or that it has no counterpart (true of it, but not why, and a
diagram's same word is refused as the schematic's lacking it).

**Stick's expansion depends on its front end, never the reverse, and Bazel's
visibility enforces it.** The front end reads, evaluates and checks a diagram
alone, which `stick_fmt` (in `//:format`) and `stick_check` need without any
placement or IR; the expansion compiles its `Variant` into the rows'
declarations and the routing IR on the placed rows. The expansion's package is
visible only to the packages downstream of it, which its package group names one
by one, its own, `//framework_tests/private` and `//scratch`, with the front
end's negated; the step that adds a user of the expansion adds its package
there, as the framework's actions
([proposals/done/stick_blocks.md](../../proposals/done/stick_blocks.md), step 3)
added `//ledare/layout/stick`, that package alone, whose aliases give the
expansion's program to Ledare's rules. No package that the front end depends on,
as the rows', can see the expansion, so visibility, which checks direct
dependencies only, refuses every path from the front end, direct or not. That
keeps the expansion's code out of the front end. The front end does use the
rows' crate (`//ledare/layout/rows:rows_rust`), for its patterns' parsers and
`text::Value`, and names no type of graph.proto or statements.proto, which only
the expansion writes. The `Expanded`'s text, with what an expansion must never
give (`problems`), is a crate of its own beside the expansion, `expanded_text`,
which reads the message alone: the expansion's program and tests link it, and
the procedural layouts' host, which writes an `Expanded` too, sees that crate
and the message's, each visible to its package by the target's own `visibility`,
and none of the expansion's code. *Rejected:* one crate with modules (nothing
would stop the checks from reaching the IR); visibility to Ledare's users but
the front end (the rows' package, which the front end uses, would see the
expansion, and a path through it would pass); a test of transitive dependencies
(not needed while visibility refuses every path); the host linking
`stick_expansion` for its text (it would carry the front end, Ruff's parser
among it, into a layout script's program).

**The front end reads each variant as the build writes it: its merged parameters
in binary, decoded by the descriptors of the block's protos as the build
compiled them, its circuit from its schematic, and its nets' images under the
schematic's pairs, which the schematic's finish computes.** A diagram's block's
descriptors are `name_parameters_descriptors` and its message's full name the
head of its built parameters; a tool that draws it in its process writes the
variant's files as the block's targets write them (diagram.py, `variant_files`).
blocks.md, "A block's parameters are written in binary too, and its circuit from
its schematic alone, ...", gives the files and why each is written so.
`stick_check` reads the PDK's descriptor whole
(`//pdks/<pdk>:<pdk>_descriptor_binpb`) for its layers, as the layout's readers
do; an extraction of the layers can come with the framework's action that runs
the front end (pdks_and_tools.md, "A program reads the part of a PDK's file that
it needs, ..."). *Rejected:* parsing the parameters' textprotos in the front end
(decoding is the caller's, and the build merges the files already).

**There is one canonical text, which `print` writes; the formatter of
`//:format` reads a file's shape alone, without its block's schema, and prints a
table's keys alphabetically.** `format(text)` reads words, keywords, positions,
literals and labels, resolving no name and typing no formula, and `stick_fmt`
runs it on every `.stk` file in `//:format` and `//:format.check`; a file whose
shape doesn't read fails both and is left as it is. `print(read(t))` is `t` for
every canonical text `t`, and `read(print(d))` is `d` but for text ranges, so a
bare `via(c)` reads as the column, as which it prints. *Rejected:* an enum key's
values in its descriptor's order (the formatter knows no descriptor);
`//:format` reading each block's schema (it would need each block's descriptor
set, which the build writes).

**A long `why` is printed as a wrapped `"""` block where that is lossless, by
the prose rule of benches and specs, as the user decided on 2026-11-19, so that
the formats agree.** A `why` and a note, the file's or a subcell's docstring,
are Stick's free text; every other string, a net, a pattern, a layer, a PDK, a
mode or a table's key, stays a `"..."` string, and a triple-quoted one is
refused there in words. A note that fits on its line is printed `"""..."""`
there, as a docstring is written, where that reads back as itself. The rule,
when a block is written and how it reads, with its reasons and rejected
alternatives, is [specs.md](specs.md#the-format-of-benches-and-specs)'s "A long
prose string is printed as a `"""` block, ...". Its code, how a block reads,
`wrap_safe` and a block's lines, is one crate, `prose_blocks`
(`ledare/file_format/prose/`), which Stick's front end and `spec_format` depend
on and which depends on neither, nor on their parser. So `print(read(t))` is
still `t` and `read(print(d))` is `d` but for ranges; Stick has no reader's
guard that a block's longer text could pass. A block moves the text ranges after
it, which the expansion's index of the graph's origins holds; the layouts it
draws are the same bytes. *Rejected:* a `why` on one line however long, as Stick
had (specs.md's reason); a copy of the rule in Stick's front end (two to keep in
step); either format's crate depending on the other's (each stands alone, and
shares only the rule).

**A track edit is one operation on the text, which keeps its track in its list,
and an edit of a track that has another as its image is refused: its caller
makes it with its image's edit as one sequence, which is checked whole.** The
edits, a move, a merge and a split (stick_format.md, "Editing tracks"), are what
the search of proposals/done/stick_blocks.md, step 6b, proposes, and what an
editor will offer where its user drags a track, so each is exact: it changes
what its caller names and nothing else, refuses with a diagnostic at a place,
and gives a document that prints as the canonical text. A track's list, a
channel or a row's `above` or `below`, bounds it, as across a band, or between a
row's own tracks and a channel, a track changes which rows its wires may reach
or what may lie over a row, a technique's choice and not the order's. What the
text alone shows, `apply` checks: the tracks, their list, and the references to
them, each rewritten where it keeps its meaning and refused where it can't. What
needs a variant, `edit` checks in each that the document passes in: a merge's
wires, on the variant that `resolve` builds before its checks, and the result,
which passes every check there and leaves no point without an image that the
document gave one. The checks of the text see every alternative under `when` of
each label that they read, and every frame, and refuse where any could change,
as they don't know which a variant takes; and a point is known by what makes it
in the given text, which each edit carries through its re-reading, never by its
words alone, as a merge's points of the lower track read as the upper's. A false
refusal costs a caller a proposal, where a false acceptance would leave a layout
without what its text stated. A track's image is a variant's, by which tracks
exist and pair, `within` and `about`, and an image's edit isn't the edit's to
derive: a merge's image keeps the label of its own upper track, and a split's
needs a second free label. So the caller, which reads the images in each
`Variant`, composes the two, and a sequence is checked whole, its steps between
unresolved. *Rejected:* an edit that makes itself and its image as one (it would
take the image from one variant's pairing, or refuse where variants differ, and
a split would need a second label anyway); each step of a sequence resolved (a
symmetric pair of edits passes through an asymmetric text, which `resolve`
refuses where a free end loses its image); a move across a band or between lists
(above).

**A merge's wires stand in the order that its caller gives, refused where the
written order stands two of them the other way round or has two on one layer
pass each other; the edit chooses no order itself.** The written order places a
wire by its columns and edges, and its contacts and gate straps only within
their band's ends, on their side of the columns written around them, so of a
wire of each track it orders two whose stretches that they certainly run, as
`clear` reads a wire, lie one wholly left of the other, and it finds two on one
layer passing each other where those stretches overlap (`Index::passing`): they
can't share a place in the order, as a track's wires stand side by side. Where
the stretches touch, or one has none, as of a set of contacts alone, only the
placed rows place the two, which the front end doesn't know, so the caller's
order stands; the lowering keeps them apart as any two things, and the search
lowers each proposal. Of the StrongARM's and the folded cascode's merges that
are known to pack better, the text orders every wire
(`//framework_tests/private:stick_edits_test`). *Rejected:* an order that the
edit chooses where the text doesn't decide (a rule of its own that the caller
couldn't see, or the contacts' places, which need the placed rows); passing
judged on the document alone (a wire's layer and `to` may be formulas, and its
columns come and go by `when`); a merge refused where its wires may pass, by the
places that they may reach (it would refuse the folded cascode's, whose `bp`
wires' contacts may reach the tail's wire).

**A report of a lowering in the diagram's names reads the expansion's index,
which gives each frame's tracks, wires and columns with the graph's nodes that
each made, and its declared name and its definition's range, never a name's
spelling; and it holds what the lowering returns, its failure's kind as the
lowering's own `Failure` gives it, and its objective's levels and its CP-SAT
work as the lowering reports them.** A graph's names follow the diagram's labels
("The expansion names what it makes of the graph ..."), but a reader that split
them to find a track would hold a second copy of the naming rule, which a change
to it would break silently; the expansion knows which nodes each thing made, so
it lists them (`Expanded.frames`), as it keeps each name's provenance beside the
graph. A frame's entry gives its name as the declarations declare it
(`FrameIndex.name`), its label, else its top labelled band's, "" for the
layout's one frame, beside its label, so that a frame in a gap or a variable
(`$frame.first`) is placed at its definition (`FrameIndex.start`, `end`) and a
frame's own label is told from its band's. The draw report
(`//framework_tests/private:stick_draw_report`, proposals/done/stick_blocks.md,
steps 6 and 6b) holds a lowering's outcome by the kind of the lowering's own
`Failure` (lowering.proto), and the objective's levels and the CP-SAT work,
field for field, as the lowering reports them (proposals/done/lowering.md, step
6; lowering.proto's `Drawn.objective`, `Drawn.work`): the work in all, and each
discovery pass's by the pass that found it (`Found.pass`), its readers
unchanged, as the report had their fields before the lowering filled them.
*Rejected:* the graph's names split by their spelling, as a scratch probe did;
reading the lowering's internals for its work and its levels, as a probe's
patches of its modules did (they hold for one version of its code, and the
lowering reports them itself); each discovery pass's work by its place among the
passes (the discovery leaves out a pass that found nothing, the work none); a
report's own failure kinds (two vocabularies for one outcome); a frame found by
its label alone (a frame without one is declared by its top labelled band's,
which names that band in a statement, not the frame).

**Each drawing of a diagram writes what its lowering chose, in the diagram's
names, beside its cell, and writes nothing back into the diagram: each of the
lowering's records of its choices as it is, each name in it at its place, and,
of a room and of a gap, the statement that would state it; a subcell's into its
level's own directory, which no step reads.** (proposals/done/stick_blocks.md,
6e, and its "Decided", 9.) The drawing program gives it (`--choices`)
(`ledare.stick.DiagramChoices`, ledare/layout/stick/choices.proto): of the
drawing's one lowering (draw/choices.rs, `reported`), its rooms, orders, sides,
gaps and frames' gaps, each the lowering's own record (lowering.proto's
`RoomTaken`, ...), with its names placed by the expansion's provenance and index
at the file that the drawing read, its derived source ("A step of a diagram's
build names the diagram's file only at its own lines, ..."), a subcell's under
its def's name. A room is named by its choice, its group's first via, which
stands for the vias that choose with it, as a work limit's record names it, and
gives each via at its join with the room's `cuts` written on it
(`gate(m1, "g", cuts = "two_y")`, a column's label in a wire's list as
`via(g_col, cuts = "two_x")`); a gap between bands gives the `exact_gap` of
their labels at its nm, "" where a band has none; a gap between frames gives
theirs, `<label>` in the stead of a frame's that has none, which is placed at
its definition for the designer to label there; an order and a side give their
items' places and no statement, as Stick states neither. The block's drawing
writes its own, `name_<pdk>_choices.txtpb`, and each subcell's drawing its own
in its level's template's `choices` directory, `<def>/choices.txtpb`, a name of
each def's; `name_<pdk>_choices` gathers them. A tool's process gives the same
of each drawing, level by level (`DrawnLayout.choices`), and the draw report
holds its draw's, by the same function (`DrawReport.choices`). *Rejected:*
fields of the report's own for each value (a second vocabulary for what the
lowering reports, which a test could compare only through a translation); the
subcells' choices in their level's `cells` (the block's drawing reads that
directory whole, so a record that changed where the cells didn't would rerun its
solve), or beside their Drawings (the target would gather those too); a drawing
that writes the statements back into the diagram, or offers statements of orders
and sides (the user's decision of 2026-11-22: a writer of pins, and Stick's
statements of orders and sides, wait for a block that needs them; the writer is
a tool of its own that the designer runs, "A block's `<block>_stick_pin` states
back into its diagram ...", and orders and sides still have none); a frame's gap
stated by its declared name, its top labelled band's label (a statement takes
that label for the band, and `resolve` refuses it); a room stated by a statement
of the layout's naming its vias (`two_cuts(at = ...)`, which a diagram doesn't
write: its `cuts` is written on the join).

**The expansion's freeing is the search's own mode: `stick_expand --free=`
leaves out the orders between each two freed tracks that the written order
binds, keeping every other; no build, nor the harness's draw, nor the
framework's entry passes it; and a freed expansion and its draw report say what
was freed, so that neither is taken for a build's.** The search for a better
track order (proposals/done/stick_blocks.md, step 6b) has the lowering choose
the order of a channel's tracks, or of all, and writes what it chose back as
edits of the text, which it then lowers strictly, as a build does; the freed
lowering proposes, never draws a block. The expansion knows which of the graph's
orders state two tracks' written order (`Bound::Tracks`), so it leaves them out
itself (`Free`, `expand_freeing`), and records it (`Expanded.freed`), which the
draw report copies (`DrawReport.freed`); the tracks' orders against the bands,
the straps and the columns, and the diagram's own `left_of` and `above`, stay. A
label that no track of the variant has is refused. *Rejected:* the caller
dropping the graph's orders by their labels, as a scratch probe did (it would
parse the names, and drop a diagram's own `above` between two tracks with them);
a statement of the format that frees tracks (an order per diagram is the text's,
and a freed order is no layout that a block may draw: "A diagram's orders narrow
the lowering's choices and never keep a layout legal, ..."); a build's option to
free (the layout would depend on the lowering's choice, which no text records).

**The search for a better track order proposes, the designer accepts: it runs
only when the designer asks, never in a build; it proposes one text for every
declared variant, edits that `stick_frontend::edit` accepts in each, never an
order under `when`; it judges each candidate in every variant, better everywhere
or a trade-off, the counted variants every variant or one PDK's (`--for`), every
other still to pass; its freed draws may run at limits that the designer raises
(`--limits`), every strict draw, the proposal's among them, at the build's; and
it writes the diagram only with `--apply`, of a proposal that every variant's
strict draw passed, and only where the diagram is still the text that it read,
with no lockfile.** `docs/internal/layout.md`, "Searching for a better track
order", says how it runs. A block has one diagram, so an order chosen for one
variant is drawn in all: a candidate from one variant's freed solve is judged in
each, as its text would be built, and one that fails in any is refused, however
much it gains elsewhere. Optimizing for one PDK is a mode of its own, the
simpler case, where only that PDK's variants count and the table shows the
others' changes; without it, the search combines the candidates better
everywhere, and lists the trade-offs with each variant's change, a heuristic
over the candidates tried, which the report says, not an optimum across the
variants. `--allow-loss` admits a loss within its bound where the counted
variants' changes, each in per cent of the variant's own strict area, gain in
the mean, so that a small variant weighs as a large one; a combination grows
only where it betters that mean against the diagram's draws, whose areas rank
every proposal. The search draws a copy of the text that it read, refuses an
output that holds the diagram, writes nothing under it through a link (each file
of its work created exclusively, each output written whole there and renamed
onto its name, each draw's report and the text report renamed onto theirs), and
makes the text report only of a run that wrote its outputs, so that nothing but
`--apply` writes it. The proposal is pruned of each edit whose removal makes no
counted variant worse, so the designer reviews as few edits as its gain needs.
The diagram's text is the only record of what the search found; the designer
accepts it into the text, or doesn't (the user's decisions of 2026-11-15). A
freed lowering leaves the lowering more to choose than a strict one, so it may
meet a limit that no build's draw meets: the search is the tool that may raise
them ("Budget the metric solve's work in CP-SAT's deterministic time and its
conflicts, ..."), as only the designer runs it, for its freed draws alone, one
value for all of them, the build's where `--limits` is left out. A freed draw
only proposes; the proposal is the text, which a build lowers at the build's
limits, so every strict draw, of the diagram, of a candidate, of a combination
and of the proposal, is at them, and a proposal that lowers only at raised
limits is refused as any that fails. Each draw's report records the limits that
it was lowered at (`DrawReport.limits`), and the search's report those of its
freed draws, so that neither is taken for a build's; a freed draw that meets a
limit says which, a solve's work or conflict limit or the budget, at its value,
as the lowering's record of the failure holds it (lowering.proto's `WorkLimit`,
which the draw report copies, `Outcome.limit_met`), never read from its words,
needing raised limits at the build's and higher ones at `--limits`. On the
folded cascode a work limit of 1000, with 10,000,000 conflicts and a budget of
11,000, lets its three freed solves that meet the build's limits finish, its two
ten-track channels and every track, which its MR measures. *Rejected:* an order
per PDK or per variant under `when` (two diagrams' worth of orders in one, which
no designer chose); judging a candidate in the variant whose solve proposed it
alone (the text serves every variant); summing areas across variants (the larger
PDK's cells would outweigh the smaller's); strict draws at raised limits too (a
proposal that lowers only there can't be built); limits per freed draw, a
channel's and every track's apart (a limit is a guard, not a target: a solve
that finishes within it is the same under any higher one, so one value that the
hardest freed solve needs costs the others nothing, as the folded cascode's
channels reached at a work limit of 100 what they reach at 1000); raised limits
by default (a search would wait on the freed solves' longest run where nothing
needs it, as the StrongARM's freed solves all finish within the build's); a
search that writes the diagram by default, or in a build (the layout would
follow the lowering's choices, not a text that a designer read); a lockfile of
the search's result (proposals/done/lowering.md, "Without a lockfile").

**A block's `<block>_stick_pin` states back into its diagram the rooms of vias'
cuts and the gaps that a free lowering of one variant chose, under a switch that
the designer names and owns, as pins that a run knows by their form alone; it
runs only when the designer asks, and writes the diagram only where the pinned
text draws the same cell at the build's limits and the file is still the text
that it read, with no record but the text.** A diagram near a build's work
limits tips between drawing and failing on small edits: a downstream sampler's
author spent many rounds stating choices by trial. Stating whole choices at the
values that the solve chose draws the same cell ("The lowering's input, the IR
and the statements, and its definition of optimality are a stable contract ...")
and leaves the solve less to search: on that sampler, with no statements, the
decide pass took 21.1 of CP-SAT's units free, 8.3 with every via's `cuts` stated
as chosen, 10.1 with every gap between rows stated, and 2.9 with both, all
drawing one cell. The owner's decision (2026-12-05). A pin is a join's
`cuts = "<way>" if <switch> else None`, `<way>` one that a run writes, `"two_x"`
or `"two_y"`, or a statement `exact_gap(a, b, <nm>, when = <switch>)`, the
switch `pinned` unless `--when` names another; anything else that names the
switch is the designer's, a `cuts = "one"` under it among it, a single cut that
the block accepts, which no run writes or takes out, nor one on a part of a set
(`inner`, `outer`), which no run pins. A run (ledare/layout/stick/pin/pin.py,
stick_pin.rs) takes the pins under its switch out of the document, so that a run
again starts from the free problem; draws the rest, with anchors of its own that
read each name that only the pins read (`require(<switch> or True, ...)`,
`exact_gap(a, b, None)`), as a formula or a frame's label that nothing reads is
refused, in the block's own variant on a PDK at raised limits, `--limits`, by
default the track search's 1000, 10,000,000 and 11,000; writes as pins the rooms
that took two cuts' room and that no statement gives, on every join of each, and
the gaps between bands or frames that no `least_gap` or `exact_gap` of the
diagram's names, into the document without its pins or its anchors, the
designer's, every formula and label of it kept in its place, through Stick's
front end's document, printed canonically, mapping the drawing's places through
the scope's derived source where they are of one ("A step of a diagram's build
names the diagram's file only at its own lines, ..."); draws the pinned text at
the build's limits; and writes the file where that cell is the same, byte for
byte. It reads the file's bytes once, which both of its steps on the text read,
and writes only where the file still holds them, through the file's directory,
opened once, whose descriptor every read, the new file, its removal and the
rename go through (`pin.Source`): where the file's path still names that
directory beneath the workspace, it writes a new file beside it whole, flushed
and closed, finds the source again, which must still name that directory, and
reads its bytes again, and renames the new file onto it, so that a save
meanwhile, line ends' alone too, is never overwritten unread, nor the file left
half written, nor a new file made or left outside the workspace where the
directory moves, as the track search's `--apply` writes only the text that it
read; a save or a move in the instant between those checks and what they guard
is still not seen, and a second run at once may race the first, which nothing
serializes. Each run of Stick's front end, its expansion and the drawing
program, of either drawing, of each subcell's and of each declared child's, and
of the run's own steps on the text, `stick_pin strip` and `stick_pin pin`, is
stopped at a deadline of wall-clock time, an hour unless `--deadline` gives
another, as no Bazel timeout bounds a tool that `bazel run` runs ("Budget the
metric solve's work ..."). A room is pinned whole or not at all, as a statement
of two cuts that names some of a group's vias is refused ("A via's group follows
from the IR by a fixed rule, ..."), and a join's `cuts` names every via that it
makes, so a run leaves open, and lists with why, a join that writes its own
`cuts`, one that the report writes no join for (a part of a set), one whose
vias' rooms chose different ways, one that makes a via that no room is of, and
every room of such a join's vias. The switch binds `True` at the top of the file
where nothing binds it; a run that writes no pin drops that binding, its own,
where only the earlier pins read it, as a formula that nothing reads is refused,
and leaves the file as it is where they alone read anything else, the designer's
formula of the switch, which a later run would bind `True`, its pins then
holding in every variant, a formula that it reads, or a frame's label; the
designer may change its formula to keep the pins to some variants, and a second
set of pins is a run with another switch, to which the first's pins are joins
with their own `cuts` and gaps that the diagram states, so that it pins only
what the first left open. A run refuses a switch that is false in the variant
that it draws, as its pins wouldn't hold in their own drawing, and draws that
variant alone: another variant where the switch holds takes the same pins, which
may fail there with a conflict at a pinned line or draw a little worse, which is
accepted. A diagram's subcells are pinned in their own scopes, each by its own
lowering's choices, read in its own expansion (`DrawnLayout.expansions`); the
work that a run reports is the block's own lowering's, as a subcell's drawing
writes none (`--drawn`). A pinned gap that a later parameter or rule leaves
wider than the rows need wastes the area until a run again, which the guide
says. Rooms of one cut's room are left to the designer, as that pin would state
a single cut, a shortfall that the block accepts only with its exceptions entry
("The redundant cuts hold every connection to two cuts: ...", signoff.md), an
opt-out that is made in the open, as two reviews agreed. *Rejected:* a lockfile
(proposals/done/lowering.md, step 7, which this supersedes: too heavyweight in
its workflow and its implementation for a niche problem, the owner's decision of
2026-12-05; a large single solve isn't an intended use, and this tool, subcells
and hand-stated constraints are its remedies); pins marked by a coded `why` (a
`why` is a note without meaning, and a join takes no `why`); drawing every
variant and pinning what they agree on (over-engineered for a niche problem);
pinning orders and pads' sides (Stick can't name most of their items: of the
sampler's 257 open orders, 32 were between items that a statement can name, and
naming the rest needs new references for wire pieces, per-contact vias and rows'
own shapes, about 366 statements and 128 labels on a 91-line diagram, where the
rooms and the gaps take most of the work); a check in each build that solves a
pinned gap again (the accepted limitation above); a run that finds its switch in
the text (it is told, so that a designer's own switch is never taken for the
run's); taking out with the pins the formulas and labels that only they read
(they are the designer's: a formula of the switch dropped so made a later run
bind it `True`, its pins then holding in every variant); the report's join texts
spliced into the file by their byte ranges (the places are of a derived source
where the diagram has a note or subcells, and an edit of the document keeps the
text canonical and turns a pinned bare column back into its name).

**Stick's expansion writes a variant's rows' declarations as Python's API writes
them, each made and checked by the rows' crate's own parsers and checks, and
names what a diagram doesn't from its labels, never from a count: a ring by its
top rail's label, a frame without a label by its top labelled band's.**
`stick_expansion::declarations` (`ledare/layout/stick/expansion/`) writes the
message `ledare.rows.Declarations` from a `Variant`, the rows from the top down,
tracks left out, each row of transistors and of taps with its source, the
diagram's file and line (`mirror_bank.stk:12`). A layout of one frame is
`place_rows`'s: one frame of no name, with no alignment.

- A ring has no name in a diagram, where the bottom rail's `ring` names the top
  rail, which therefore always has a label.
- A frame has a label only where a statement names it. One without takes its top
  labelled band's label, which no other frame's name can be: a label labels one
  thing in a variant, a band stands in one frame, and the placement and the
  lowering name frames apart from rows (`$frame.<name>`, `$row.<name>`), so a
  frame named as its band is no row's. A frame with neither, or named as one
  before it, is refused at its place.
- A frame's gaps are stated only where a gap statement states one of them, the
  others `auto`, as `place_rows` reads omitted gaps.
- The frames stand level as `align` says, or as `align_axes(...)` says, or else
  at the rails that the layout's straps join across them, directly or through
  each other, a row of resistors' or diode's body by its row's name: one group
  of one rail of each frame, as `place_frames`'s `align` is one tuple. Straps
  that join separate groups, or a group of more or fewer rails than one of each
  frame, are refused, as a constraint that the diagram didn't write or one that
  the placement can't hold.
- A row of resistors' body takes none of a tap row's options, which its row of
  Python's states none of either: `resolve` refuses `contact_rows`, `width` and
  `ring` on it, and the expansion refuses them rather than drop them.
- A frame's rows of a capacitor, of capacitor units or of resistors that a
  symmetry statement of it makes each other's images, by its band order, are its
  row images (`DeclaredFrame.images`), each two once, by their places among its
  rows ("Everything in a stick diagram is written out, ...").
- A rail is a tap row, whichever its net: a rail of a ground port that no
  transistor of its frame's rows has as its bulk is declared as any other, and
  the rows' crate takes it as a substrate tie or refuses it (rows.md, "Taps are
  rows. ..."), so a substrate tap that a block's Python drew beside its rows
  after the routing (`Layout.substrate_tap`) is a rail of its diagram, as the
  power switch's `vss_tie`: the drawing step draws nothing that the expansion's
  IR and statements don't hold (proposals/done/stick_blocks.md, Decided, 7).

For each diagram written from its block's picture, the declarations were its
block's Python's but for what framework_tests' `stick_declarations_test` pinned
with its reasons, comparing the whole messages, until the last picture's port.
They are the expansion's, not the front end's ("Stick's expansion depends on its
front end, never the reverse, ..."). *Rejected:* a check of its own in the
expansion of what the rows' crate checks (a diagram's declaration and Python's
would agree only by care, not by construction); a ring named by its bottom rail
(which may have no label); a frame without a label refused (a diagram may not
label it where no statement names it); one named by its place among the frames
(`frame1`, a count, which a label may equal, and which moves when a frame is
added before it); a body's tap options carried to the placement (the rows'
placement draws a row of resistors' tap itself, and Python's `resistors(...)`
states none); a substrate tap as a statement of the diagram's that the drawing
step draws after the lowering, a field of `Expanded` (rows.md, "Taps are rows.
...", gives why).

**Frames side by side align at their horizontal (`mirror_y`) axes through one
single-row anchor per frame: Stick's `align_axes(*items)` and procedural
scripts' widened `place_rows(..., align = (...))`.** In Stick diagrams,
`align_axes(*items)` in `layout(statements = [...])` takes two or more `Frame`
and `Rail` references (including resistor/diode body rails, with `when` and
`why`). Each `Frame` resolves to its whole-frame `mirror_y` (without `within`)'s
single-row placement-time axis anchor: a self-image tap rail, a single-subcell
`cells` row (`mirror_y(..., axis = row)`, reading `Geometry.twice_axis_y`
through its placement transform, refusing unset axes and quarter turns), or a
self-image passive row (`DeclaredFrame.images` with `a == b`, reading its netted
bounding box `y0 + y1`). A frame whose only placement-time axis source is a pair
of passive rows (`a != b`) or a correspondence (free or pin-anchored) is refused
with the remedy to add a rail on the axis or wrap the frame in a subcell. When
`align_axes` covers every frame, expansion emits `Declarations.align` as a row
tuple (refusing a redundant `layout(align = ...)`) and reuses
`placed::Align::Named`. When it covers a subset, expansion combines it with
`layout(align = "top" | "bottom")` or inter-frame rail straps into a rooted
spanning tree of `n - 1` single-row links (`Declarations.align_links` ->
`placed::Align::Links`), deduplicating identical rail links and refusing cycles
on different rows or unreached frames. `place_frames_linked` resolves every link
in topological order from frame `0`, checks `2 * grid` parity
(`(twice_ref - twice_own) % (2 * grid) == 0`, keeping the existing rail-parity
error wording when all named rows are rails), and computes all vertical frame
offsets before the left-to-right horizontal facing loop; `place_again` preserves
both `align_links` and each frame's `images`. Lowering (`row_places`,
`least_gaps`, `apart_in_solve`), `centroids`, and the logical view read
`placed::align_links` in topological order so every alignment constraint stays a
2-variable difference equality and widening a gap inside an intermediate frame
carries its linked subtree without artificially pinning intermediate rows.
Procedural scripts widen only the existing per-frame row-name tuple
`place_rows(..., align = (...))` so each string entry remains strictly a row
name (never colliding with a rail named `"top"` or `"bottom"`). *Rejected:* a
`layout(align = "axis")` shorthand in Stick (second spelling beside
`align_axes`); a two-row `MIDPOINT(upper, lower)` anchor with 3-/4-variable
`Constraints::summed` alignment constraints (widens the constraint solver and
room/centroid machinery for a narrow case cleanly solved by an axis rail or
subcell); `align = "axis"` or `align_axes = [...]` in procedural scripts;
restricting `AlignLink` to `reference < frame` (forbids valid non-monotone
strap+axis trees like `bias -- right -- left`).

## Procedural layouts

A procedural layout, `<block>.stk.star`, is a Starlark script that declares a
block's rows with Stick's words, its rows of cells, which place its children and
its subcells, the parts of its layout that its own functions draw apart, among
them, places them once, reads the placed rows and the PDK's rules, and states
its routing as the IR, which a Rust host, the crate `procedural_layout` and its
program `script_layout` (`ledare/layout/procedural/`), evaluates in each variant
of the block, and the same drawing step as a stick diagram's lowers. A block's
BUILD names it as its layout (`layout = "<block>.stk.star"`; blocks.md, "A
block's layout is its stick diagram or its procedural layout, one of them:
..."). Its guide is [procedural_layouts.md](../../procedural_layouts.md), and
how it was built and what remains is
[proposals/done/procedural_layouts.md](../../proposals/done/procedural_layouts.md),
and of its children, subcells and frames, near-IR, Phase 3 of
[proposals/done/stick_hierarchy.md](../../proposals/done/stick_hierarchy.md).
For a script edit, read the entries governing the constructs you edit. For a
change to the format, host or build actions, read the entries governing the
stages you change and the applicable
[routing IR decisions](#routing-on-placed-terminals). The final entries cover
adoption, schematic intent assistance through `matched_nets` and inspection.

**A layout in code is a procedural layout: a Starlark script,
`<block>.stk.star`, which a Rust host evaluates in a build action, data in and
data out, writing the rows' declarations and Stick's `Expanded` for the drawing
step to lower; the script never lowers or reads a lowered result.** A stick
diagram states a block's rows, its children's rows of cells among them, and
routing as data, and a procedural layout builds the same IR by a program, as
routes that the sizes choose between, its children's rows of cells and its
subcells among them too (proposals/done/stick_hierarchy.md, Phase 3: the escape
hatch has a diagram's reach). What neither states no block draws: Python's
direct drawing on `Layout`, children placed by `Cell.place` and joined by the
parent's own wires and vias, and passives drawn by `Layout`'s own `resistors`
and `capacitor`, was a block's layout of Python's until step 1 of
proposals/done/layout_in_rust.md deleted it, and only `Cell.place` and the
shapes and pins that `add` and `pin` write stay, for Ledare's tests; no Starlark
dialect is planned for it (proposals/done/procedural_layouts.md, the user's
decisions 1 and 6). A script states the layout's statements by Stick's words,
which the host checks at the call, in code of its own, as the front end's checks
are the front end's (below), and `procedural_comparisons_test` holds the two
formats' statements to the same bytes. Stick is to say most blocks and not grow
without bound to say the rest, some layouts can be said only by a program, and
the user's direction is to keep Python only as a block API surface where it is
needed. A construction needs of a language its loops, conditionals, functions
and integer arithmetic on the PDK's figures and the placed windows, which
Starlark has; the host gives a script no file, clock or environment, so it is
pure by construction, with the schematic scripts' dialect and bounds
(schematics.md, "A schematic in code is a script, ..."). Its name says its
dialect, as a schematic script's, `<block>.schi.star`, says its own: the two
dialects' words don't mix, so a reader, an editor or an agent tells from the
name which host runs a file, and the build refuses a bare `.star` with that
reason; the double extension pairs it with `.stk` by what it writes, the layout
IR that a diagram's expansion writes, though the script is no diagram, and keeps
`.star` last, which editors, GitLab and Buildifier know (the user's decision of
2026-11-20). The lowering, a CP-SAT solve, runs in the drawing's action, after
the script (the user's decision 3). The host shares with the schematic's host
what every host is (`procedural_host`, ledare/procedural/), and with Stick the
IR, the rows' crate and the `Expanded`'s message and its text's writer, never
the front end's or the expansion's code ("Stick's expansion depends on its front
end, never the reverse, ..."). *Rejected:* `Design` kept as a front end beside
scripts (two front ends of one IR to keep alike, the user's decision 5); two
scripts, or one of two entry points, the rows apart (the user's decision 2, and
the placement costs milliseconds); the script calling the lowering or reading
its result (the user's decision 3); a message of the script's own for its output
(the drawing step reads an `Expanded` already, the user's decision 13); a
generated Python module, as a schematic script's (no Python imports a layout's
construction: a tool draws a script from its reference, as a diagram);
`<block>_layout.star`, the first name, the dialect told by the BUILD's word
alone (a file read alone doesn't say which host runs it); a single extension of
its own, `.pstk` (editors, GitLab and Buildifier don't know it).

**A script's program is a function of no parameters, `def layout():`, which the
host calls once the script's top level has run; the top level holds functions
and values, which only the reading words read.** The program is the module's own
`def layout():`, a statement of its top level, which the host checks in the
script's text before the top level runs: it refuses a script without `layout`,
one that binds the name otherwise (a value, a lambda, a function that another
makes, a `def` within an `if`, a second binding) and a `def` of parameters, at
the binding, and, once it has run, one that returns a value, each saying what to
write. It refuses every word that declares, states or routes where it runs at
the top level, at its call, naming `layout()`, before its arguments bind
(`procedural_host::program_words`), so that a call there of wrong arguments
reports the program's form, not their arity: while the top level runs, each such
word's name is the module's own, bound to a guard that refuses it, and once it
has run, to the word itself, so that the program calls each word that it names
in its call's own frame and the bound on the calls' depth holds as the guide
says for those calls (Starlark's evaluator gives no way to call a word from
another in one frame). A value that the top level takes of such a word, as
`r = row`, a default argument or a comprehension there, keeps the guard: called
in the program it forwards to the word, two frames deeper, so a chain of calls
meets the bound two calls sooner, and it isn't equal to the word (`r == row` is
False). The names stay the module's after the rebinding, among `Module::names`,
which is why an unbound name's suggestion may be a word's: a lookup of the
script's own functions, as the `cells` of a subcell makes, tells them from the
host's words by the value that the top level's own `def` bound, not by the name
alone ("A script's subcell is a call of a top-level function ..."). `p()`,
`value_in`, `pdk()`, `rules()` and `matched_nets` work at the top level. It
finds the function by its name whatever its visibility, as a subcell's,
`_compensation`, is found by the name that the plan read from its value.
Subcells
([procedural_layouts.md, Subcells](../../procedural_layouts.md#subcells)) need
each cut as a function that the host can call alone, and one form for every
script is easier to learn than two. The shared host (`procedural_host`,
`evaluate_calling`) calls the function named, so that a subcell's is called
alike, and holds whether the top level runs, which a word reads at its call: the
words' places are the stack's, which can't tell a helper that the top level
called from one that `layout()` did. The top level and the program share one
bound of steps. A schematic script keeps its flat top level, as nothing calls a
part of one alone. *Rejected:* a flat top level for leaf scripts beside
functions for scripts with subcells (two forms); a flat top level evaluated
selectively for a subcell (the top-level values that a subcell reads would be
lost).

**Where a script and a stick diagram say the same thing they share words and
write the same IR; where they don't, a script's words are the IR's things,
`segment` and `terminal` for `Design`'s `wire` and `pin`, and `export` of a
cell's pin for `pass_through`; so a script reaches whatever a diagram reaches,
without a diagram's conveniences.** This is near-IR, the user's choice for Phase
3 of proposals/done/stick_hierarchy.md (2026-11-22): the escape hatch is to be
feature-complete, and may trade ease for power ("In this escape hatch we can
tolerate syntactic overhead"), and a survey of the blocks found none that needs
a loop over Stick's tracks and columns, which only Stick's words in a script
would give. The rows' words, `row`, `rail`, `resistors`, `capacitors`, `cells`,
`least_gap` and `exact_gap`, the rows of cells' statements, `meet` of two
`contact_set`s, of a row or of its half, `left(row)` or `right(row)`, and
`exclude_fill`, the statements' words and the orders, `left_of` and `above`, are
Stick's, a row's name first, as Starlark can't see the name of the variable that
holds a value; each row's declaration, a row of cells' `Instances` and a meet's
`Meet` among them, is made and checked by the rows' crate's own parsers and
checks, as Stick's expansion makes a diagram's
(`//ledare/layout/stick:procedural_comparisons_test` holds the two to the same
declarations and statements, and of rows of cells to the same pins passed
through, meets, fill's exclusions and graph). A cell's pin is a terminal, of
`terminal(..., source = "<row>.<instance>.<port>")` or `contacts(row, net)`,
which `land` lands on by a via up from its metal, as a diagram's join does, and
the other routing words take as any terminal; the lowering holds a via's pad and
a wire's end within it, as for a diagram. `export` of one passes it through as
the block's pin of its net's port, writing the `Expanded`'s `passed` as
`pass_through` does, its exports of one port one entry, and a cell's rail pin is
continued by `segment(..., continues = True)` on its own layer, one way from
each point, each end of it a terminal of its own, as each end of a diagram's
rail is a node of its own, the host refusing a second continuation from one
point at its call, as the lowering would refuse it; each piece is a pin of its
own, as a diagram's wire pins each, the rail being its child's metal, which no
pin of the block's covers, and `export`'s `parts`, the graph's `Export.parts`,
make one pin of a tap row's rail and its pieces alone: a script exports each pin
that it means, where a diagram's `pass_through` passes every port that its rows'
cells join and nothing pins, which a script's `contacts` and a loop say. The
routing's words make the IR's things one a call: Stick's `wire` is a track's run
with its joins and its `pin` a pin of a net, which a shared vocabulary can't let
mean otherwise, so a script's straight segment is `segment` and its node at a
placed source `terminal` (proposals/done/procedural_layouts.md, the user's
decision 15); `image` makes one side from the other, writing the
`Correspondence` and the copies, where a diagram writes both sides and states
which are images. What a diagram's expansion writes of the graph's topology that
no Stick word of a script's says, a script writes by the IR's own fields
(proposals/done/stick_hierarchy.md, Phase 3: a script has a diagram's reach):
`correspondence` writes a `Correspondence` of nodes that the script made, as the
expansion writes a symmetry statement's of the nodes that its joins made, a node
and itself among its pairs, and the rows of cells' pins that it lists as having
no image, `Expanded.unpaired`; `via`'s `on` is `Via.on` between two vias;
`access`'s `landing` and `envelope` are a `NativeAccess` onto a via made before
and its lane; and `place_rows` takes frames, declarations.proto's
`DeclaredFrame`s with the `Declarations`' `gaps` and `align`, as the front end
writes a diagram's, and each frame's name and place, the frames' index without
the tracks and columns that are a diagram's alone. `procedural_comparisons_test`
holds each to the expansion's own fixture that writes it, item by item.
*Rejected:* Stick's tracks and joins in a script (a block that wants them writes
a diagram, and the expansion compiles them); Stick's words in a script from one
table of signatures for both formats, labelled by the script's variables, Phase
3 as first written (the front end's middle refactored, in files that Stick's
ports edited, for no block that needed it; the SAR ADC's top level, with a bus
per bit, may, and is to bring it); `Design`'s `pin` and `wire`; an order word of
its own, `order(name, direction, items)` (`above` of the items reversed says
`Design`'s "bottom_to_top"); `pass_through` in a script (a statement of the
ports that the diagram leaves unpinned, which a script's exports state one by
one; the user let it go, proposals/done/stick_hierarchy.md, Phase 3); a
correspondence as an `image` that copies nothing, or a handle with `counterpart`
(an image's things are its copies' originals, and a script that names its pairs
has each counterpart in hand); a landing's two vias given to `land` (its bottom
is its track's metal, which two vias of two metals each don't say); a word that
finds a correspondence's unpaired pins by the pins' places (the script states
what it compares, as it states its pairs); a `place_frames` beside `place_rows`
(the rows are placed once, by one call, where the placement's errors stand).

**A script's `most_gap` takes its axis by `along`, `"x"` where it is left out
and `"y"` up and down, as a script's via or junction has both an x and a y.**
`most_gap(a, b, length, along = "y")` is the graph's distance across y
(`Distance.across_y`), as a diagram's `most_gap` of two labelled joins is
("`most_gap(a, b, length)` of two labelled joins holds their points at most a
length apart up and down, ..."), of a via, a junction, a terminal or a segment
that runs left or right, whose two ends share a y; a segment that runs up or
down, a boundary and anything else are refused at the call, as a segment across
is along x, in the words of its axis. Its name and label are its text,
`most_gap("<a>", "<b>", <length>, along = "y")`, so that no distance along x of
the same two things writes the same text; along x the text is as before, so
every script that leaves `along` out writes the graph that it wrote. A diagram
needs no keyword, as its kinds say the axis: a column has one x and no one
height, and a join is a point that the bound holds up and down; a script's
things are the IR's, each with both. `along` is Ledare's word for the axis of
two things: the layout's `two_cuts`, `statements.py`'s
`two_cuts(at, along = ...)`, names two cuts' axis by it, and the script names an
axis `"x"` or `"y"`, as `free` and `cuts`' `"two_x"` and `"two_y"` do; `along`
is read before a length of `None` states nothing, so that a misspelt axis fails
in every variant. *Rejected:* `across = "y"` (the IR's field says across, but
the script calls a segment that runs left or right "across", so `across = "y"`
would read as its opposite); `axis = "y"` (a word that names what it holds, not
how, where `along` says the distance's direction, as two cuts' does); a bool,
`across_y = True`, as the IR holds it (the script names an axis by `"x"` and
`"y"`); the axis from the things' kinds, as a diagram reads it (a via or a
junction stands for neither); a second word, `most_gap_y` (one relation, two
words to keep alike).

**A script's subcell is a call of a top-level function that a row of cells
places, `cells("row", name)` of a function of no parameters, or
`cells("row", subcell(name, ...))` with plain values, each call a cut of its own
named after its function and its arguments; the function is known by the value
that the top level's own `def` bound; its cut is read from its declarations, not
from its metal; and the host draws a script with subcells in three modes, its
plan, each subcell's run and the block's, each writing what Stick's chain writes
of a diagram's.** Phase 3 of
[proposals/done/stick_hierarchy.md](../../proposals/done/stick_hierarchy.md) as
near-IR: the user's form (a), one form for every script, each subcell another
top-level function, and the reading of the cut from the declarations, which the
user didn't overrule (2026-11-22); calls with arguments, the arrays that the
user's decision 06 gives a script, built "for completeness" (the user's decision
of 2026-11-23); the guide is
[procedural_layouts.md, Subcells](../../procedural_layouts.md#subcells).

- **The form.** A call of no arguments is named after its function, which its
  row places as its one instance, and any function that no `cells` or `subcell`
  call is given is a helper. A diagram's `def` is read from its text, but a
  script's function is a value: the host knows a subcell's function by its
  identity, the values that the top level's own `def`s bound, each the one
  binding of its name, which the run takes once the top level has run
  (`procedural_host::function_of`), as each word that the program alone may call
  stays bound in the module under its name. A lambda, a function defined within
  another, one whose name the top level binds otherwise too, a word of the
  host's or of Starlark's and `layout` are refused at the call, and so is a
  function of parameters that `cells` is given itself, which `subcell` binds.
- **Calls with arguments.** `subcell(fn, *args, **kwargs)` binds `fn` to plain
  values, None, a bool, an int within a signed 64 bits, a finite float, a str,
  or a list or a tuple of those that holds no list or tuple, each keyword a name
  as Starlark reads one, checked at its call, each with Starlark's binding of
  the arguments to the function's parameters (`procedural_host::bind`), and
  gives a value that a row of cells places; the call's part records the function
  and the arguments (part.proto's `function` and `arguments`), with which the
  subcell's own run calls it again (`procedural_host::evaluate_call`). What the
  limits leave out is refused at `subcell`, naming the argument, as good as
  support where no block needs it: a float that isn't finite (NaN equals not
  even itself, so no call of it is one), a nested list, a keyword that is no
  name. The arguments are written in one form, so that two calls that bind the
  same values to the same parameters are one: by position those that bind the
  parameters from the first on as long as each is given a value other than its
  default's (the `def`'s defaults, as a script writes each,
  `procedural_host::defaults`), then by name, sorted, the other parameters
  given, then those of `**kwargs` in the call's order, which is the call's as
  the function sees it; its run leaves out what the form leaves out, which
  Starlark defaults again. An argument is its default's value only where the two
  are written alike and that text is the value exactly, of an immutable scalar,
  None, a bool, an int, a str or a float written without an exponent, or a tuple
  of those (`Plain::is_its_text`): Starlark gives the default's text alone, so a
  float written with an exponent, which the text rounds, and a list, which the
  default would alias, are kept, as leaving either out would change what the
  function sees. A call is placed once, one placed twice refused at the second,
  naming the first's line, and no function places a call of itself, directly or
  through others, whatever its arguments, so the plan's walk from `layout()`
  down ends. Its cut's name is the function's, then its arguments in
  parentheses, `slice(1)`, `slice(2,side=left)`, each value as a script writes
  it, but a str bare where it is a name other than those of other values and
  else `~` and its characters, each but a letter, a digit and `_` as `~` and its
  bytes in hex, and a float's point a `p`: one call's alone, deterministic,
  readable in a diagnostic, with no `/`, which a subcell's path keeps for its
  levels, no `.`, which a cell's pins' names keep (`row.instance.port`), no `|`,
  which the build's `--callee` keeps, and no `%`, space or quote, so that it
  names the build's tree directories (`level_<k>/slice(1)/`) as it is; and with
  a `(`, so never a function's name. It names no GDS cell: a subcell's cell is
  flattened into its block's, which alone a GDS holds. A call of no arguments,
  `cells("row", name)`, writes no `function` or `arguments`, so its part, a
  diagram's too, is as before, byte for byte.
- **Rows of several cells.** A row of cells' pattern may be a list of its cells,
  left to right, each an instance's name, a subcell or a call,
  `cells("bits", [subcell(bit, i) for i in range(n)])`, so that an array's
  subcells stand side by side and a subcell beside the schematic's instances,
  and `"|"` the axis of a row of the schematic's instances; `mirrored` and
  `turned` name its cells, and `contact_set`, `left`, `right` and the pins hold
  per cell. A subcell there has no axis of its own and draws no member of a
  pair, as the rows' crate holds the subcells that it places ("A row of cells
  places the schematic's instances as the cells that their ...", under Native
  rows and frames): the plan refuses one that does at its row, the crate `cuts`'
  rule (`Tree::among_refused`), with the parts that it has found, before
  anything is drawn, and composes into its placer's axis only a subcell that
  stands alone in its row. A subcell stands in no row with an axis, which
  `cells` refuses: the rows' placement holds a mirrored row's halves to be each
  other's images, each two cells at mirrored places one cell, and each call is a
  cut and a cell of its own, placed once. *Rejected:* distinct cuts without axes
  on either side of a row's axis (the rows' crate would place two different
  cells as each other's images, an axis that mirrors nothing, for no block that
  needs it; `mirrored` mirrors a subcell's cell in a row without one).
- **The cut.** A subcell owns its rows' devices, its rows of cells' instances
  and its callees' parts; its ports are the nets of its own devices, instances
  and rails, and of its callees' ports, that a device or an instance that it
  doesn't own, or a rail of a cut outside it, has too, or that are the block's
  ports, each with that reason; its exports are exactly its ports. A script
  runs, and the metal of a subcell's placer exists only once the subcell's cell
  does, so a cut read as Stick reads a diagram's, from the metal on either side
  of it, would ask for the placer drawn before its subcell and after it; the
  declarations are known before anything is drawn. A rail counts on either side,
  as a diagram's metal does: a subcell's tap rail of `vss` is a piece of `vss`
  that its placer joins, and a block's rail of a net that the subcell's devices
  alone join is one that the subcell's pin must give it. The part is Stick's
  message (part.proto), which `procedural_comparisons_test` holds to a diagram's
  of the same subcell, byte for byte (`subcells_tail`).
- **The modes** (script_layout.rs). The plan (`--plan`) runs, from `layout()`
  down the calls, each cut's function only up to its `place_rows`, which records
  the rows that it takes and stops it, and writes each subcell's part and calls
  at its level, as `stick_declarations --subcells` writes a diagram's
  (`level_<k>/<subcell>/part.binpb`, `call.<callee>`), refusing a subcell placed
  twice, by one that it places, or deeper than the block's `subcell_depth`, from
  the calls that the variant's run makes, and the crate `cuts`' rules that it
  can hold (`Tree::check_planned`). A subcell's run (`--part`, a `--callee`
  each) and the block's (`--subcells`, `--subcell-cells`) then write what a leaf
  writes, given the parts and the cells of the subcells that their rows of cells
  place, as Stick's rows step is (`PlaceRequest.subcells`), so that every step
  after the host is the diagram's: the rows' placement of a subcell's cell, the
  drawing masked by the part, the flatten. A subcell's run plans the tree again,
  in milliseconds, holds the part that it is given to the planned one, and once
  its function has run whole holds its exports and statements to the crate's
  rules against the planned tree (`Tree::check_ran`), whose other cuts'
  ownership the checks of a waiver and of a same metal read, and holds its
  statements by paths to the blocks that it places, its callees' among them
  (`stating::unplaced`).
- **The build** draws a script's subcells level by level, as a diagram's, at the
  block's `subcell_depth`, the plan an action of its own and each level the
  diagram's template, which chains each subcell's host run and drawing ("A
  diagram's subcells are drawn by chains of their own, ..."); a tool draws them
  in its process alike, `ScriptLayout(..., subcell_depth = ...)`, the depth that
  the `script:` reference gives, as `DiagramLayout` draws a diagram's
  (script_drawer.py, `drawn_by_program`).

*Rejected:* the cut read from the metal, as Stick reads a diagram's (above); the
ports from the devices' and instances' nets alone (as for a diagram: a subcell's
own rail of a net that its devices don't touch would be an unpinned piece of
it); a subcell known by its name in the module (a host word's name stays bound
there, so `cells("r", row)` would name the word); a word needed for every
subcell, as `subcell(name)` (a row of cells' pattern is where a diagram's call
stands, and a function of no parameters is placed so; `subcell` binds arguments,
which a pattern can't); arguments of any value, a dict or a handle (a run's
values live on its heap, and the plan and each subcell's run are processes
apart, which a part carries plain values between); a call named by its arguments
as written (`f(1)` and `f(i = 1)` would be two cuts drawing the same devices,
refused only as a device drawn twice), by a hash of them (unreadable in a
diagnostic and in a single cuts' path), with a `.` between them, `slice.1` (a
cell's pin, `row.slice.1.g0`, would read as another instance's), or with its
strs quoted (a quote in a directory's name); a call's identity by its arguments
without its defaults (`f()` and `f(i = 0)` of `def f(i = 0):` would be two cuts
of the same devices); a call's `**kwargs` sorted by name (the function would see
another order than the call gave); nested lists, NaN and keywords that are no
names supported (a cycle's check, a float's identity apart from its equality and
an escape of a keyword, for no block that needs them); an argument left out
where its text equals its default's, whatever its value (a rounded float, or a
list aliased to the default, would reach the function in its place); a function
that places calls of itself with other arguments (a recursion whose end only its
values give, where the plan walks a tree that it can bound); the plan reading
the `cells` calls from the script's text (a script's calls follow from its
values and sizes, which only a run gives); a subcell's run given its part alone,
its exports and waivers checked against the part (a part holds no other cut's
ownership, which a waiver's refusal names); a subcell's function run once, for
its plan and its drawing (its callees' cells, which its rows place, are drawn
between).

**A thing of a script's is a handle, its name a string given first; a record is
a dict; and the graph's order is the order of the calls.** A word gives a handle
of its thing, which hashes and compares by it, so a misspelt variable fails as a
name that nothing binds, a composite's parts are its attributes, and a word
checks the kind that it takes. The IR is keyed by names, which statements and
tests read, so each thing that the graph names takes a name, any string of one
character or more that doesn't begin with `$`, the lowering's own, and holds no
`/`, which separates a subcell's path from its via's name where the block's
parameters name it (`upper/vss_landing`, "A diagram's subcells are drawn by
chains of their own, ..."), as it separates an instance's path from its device's
in a path statement (`XC/M1`), and a composite names its parts after its own
(`<collector>.via<i>`, `<image>.<thing>`): counts, which a diagram's naming
refuses as its things are written, but a collector's contacts follow from the
sizes. The solve breaks its ties in the graph's order ("The metric solve breaks
its ties in the graph's order"), so each thing is written at its call, a
composite's parts as `Design` made them and an image's copies in the order of
its things' contents; but a terminal at a cell's pin with the first thing
written that meets it, a via at it, a segment that ends at it, an image about
it, as Stick's expansion writes a cell's pin at the join that takes it, so that
one that `export` alone names, passing it through, is no node of the graph,
which the lowering would refuse unmet. The checks after the run refuse one that
neither meets nor passes through. *Rejected:* things by their names, as a
schematic's nets (a misspelt name would be a second thing until the lowering
refused it unmet); `struct`, or a record word of the host's (a second way to
group values, which the schematic's dialect has not, where a dict does it); a
cell's pin written at its word's call, as another terminal (one that `export`
passes through would be a node that nothing meets, which the lowering refuses).

**A script places its rows once, by the rows' crate, on the request that
`rows_inputs` derives, and each statement is checked at its call by the
statements' own check, `statements::state_problem`, but for the images' checks,
which run after the script, all at the script's places.** One implementation of
each (proposals/done/lowering_in_rust.md, Decided, 3), so that the drawing step,
which places the rows again and states the same statements, refuses nothing that
the host passed. The request carries the children's cells and the modules that
the circuit's instances name, as Stick's rows step's does (rows/place_rows.rs),
and the meets and the fill's groups that `meet` and `exclude_fill` stated before
`place_rows`, which takes them all, as they place the rows: a meet's rows next
to each other in its list, `a`'s above, their gap pinned at 0 by an `exact_gap`
that it takes, refused at the meet as a gap is at its word; an instance in two
rows of cells, an instance that the schematic lacks, a half of a row without an
axis and a set of no pin of its net at their calls, as Stick's front end refuses
them at a diagram's places. The placement writes each cell's pins among the
rows' pins, `<row>.<instance>.<port>`, which `place_rows`' value gives the
script. The parameters' statements, their single cuts and matched devices' least
enclosures, found by their types, are stated first, a call for each field, so
that a refusal names its field; the images' checks wait for the run's end, as a
script may state a net's image after the net. *Rejected:* the host's own
derivation of the request, beside Python's (two to keep alike); a statement
checked alone at its call, the layout's refusals left to the drawing (an unknown
net would fail at no place of the script's); the rows placed where a word first
reads them (the call is where the placement's errors stand and what a reader
looks for); a meet or an `exclude_fill` as a value that `place_rows` takes, as a
gap is (each is a statement of Stick's, which a script states by its call, as it
states `least_spaces` of the rows' figures before them).

**A script's block states its single cuts in its parameters, with their reasons,
which the host states before the script draws; two cuts' orientation and a pad's
side are the script's to state.** A single cut is an exception that the block's
sign-off lists with its reason, and the ports keep their variants' exceptions as
they are, apart from a change of policy (the user's decision 9), so a script has
no `single_cuts` and no `cuts = "one"`; the lowering's contract asks that every
choice can be stated, so `cuts = "two_x"` or `"two_y"` and `side` are words.
*Rejected:* single cuts in the script, as a diagram states them (a change of
policy beside the port of a language).

**A script's `collect` makes a via of its own at each terminal, so two rows'
facing contacts that one collector takes stand a via's pitch apart across, or
the lowering refuses them, as no order can part them.** A collector's parts are
one per terminal, `<name>.via<i>`, `.escape<i>` and `.access<i>`
(procedural/routing.rs, `collect`): each escape holds its via at its contact's
place across (lowering.md's "up alignment"), and a bus runs to the right from
each via to the next, of positive length. Two facing contacts at one place
across, the upper row's escaping down and the lower's up, so ask for a bus of
positive length between two vias at one x, which the lowering finds
contradictory, and two nearer than a via's pitch for two vias that its proof
can't keep apart. The rows fix both places, so an order between the vias can't
help, and the conflict would name an order that the script never stated. The
limit is this construction's: one row's contacts stand apart by the rows'
placement, and facing contacts whose windows overlap are collected where their
places stand a via's pitch apart. A diagram's wire shares the upper row's via
instead ("Two rows' contacts, or two rows' gate straps, that face each other on
one wire share one via, ..."), as the expansion judges facing on the placed
rows; a script lands them on one via by `access(..., landing = ...)`, the upper
one's access first, as the diagram's wire does (procedural/fixtures/
facing.stk.star). *Rejected:* `collect` sharing one via between facing terminals
(its parts would no longer be its terminals', `<name>.via<i>` for terminal `i`,
which statements and tests name); refusing two terminals whose windows overlap
across, as the pictures' `expand` refused a picture's (it would refuse
collections that the lowering draws, where the places stand apart); orders
between such vias, added for the script (above).

**A script writes a joint with one word, `reach`, which writes its turn, marked,
its escape and its piece, refused at its call where its terminals don't make a
joint.** `reach(name, terminal, landing = via, side =)` (procedural/routing.rs)
writes `<name>.turn`, a junction marked as a joint's, `<name>.escape` from the
terminal on its metal to the turn, leaving it on `side`, and `<name>.piece` from
the turn along the track to `landing`, towards the other terminal as the rows
place the two, which is the one graph that the lowering takes as a joint ("A
joint of two rows' joins on one via is drawn as one region, ..."). It is a
composite, as `access` is, named as `access` names its parts, so that a script
that writes a diagram's graph names them as the diagram's expansion names an
access's, after the wire's join. Its call refuses what would make no joint
(procedural/landings.rs, `check_reach`): a landing that is no via from the
terminal's metal, or one at a node or on a track; one that no access lands on,
or more than one, or a reach already; two terminals that don't face each other
as two that share a landing do, but wherever across their windows stand; windows
whose middles stand at one x, where the piece has no way to run and the two
share the via by `access(..., landing = ...)`; and an escape, the reach's or the
access's, that leaves its contact another way than the rows place its native
escape (placed.proto's `Contact.up`), as the joint's reading refuses it later.
An access onto a via that a reach lands on is refused, as the joint takes the
keeping access and the reach alone; so is an image of a reach without that
access (images.rs), whose copy would be a turn and a piece to a via that no
escape keeps. A correspondence makes no things, so it pairs a reach's nodes as
the words made them and leaves no joint incomplete. *Rejected:*
`junction(name, layer =, joint = True)` beside `segment`: three calls, which
only the lowering would check, the piece's way the script's to know; an `access`
whose landing stands beside its pin, the word of the via's pad drawn out to the
reaching escape, which the construction that the user chose doesn't take.

**A row of capacitor units is a script's word, `capacitor_units`, and a
diagram's, whose feet a wire of a track in the row's channel takes; a script's
`exclude_fill` names its passive rows (so a capacitor's rows may stand in
several statements or some in none), and each stub from a unit's foot ends at a
via that one order holds beyond the row's bound, the two next to each other in
it, by the graph's rule, which the host holds a script's graph to and the
expansion its own, a via, an access or a collector on a foot refused.** An
array's rows are computed, how many there are, what each holds and how many
tracks each channel has following from its bits, which a diagram's text of fixed
rows can't say (the user's decision 3 of proposals/done/expressivity_gaps.md,
under stick_hierarchy.md's decision 06 that arrays and buses are a script's);
the rows' declaration is the format's, and a diagram writes fixed rows of units
with the same word, its trigger, the first block with a fixed array of units
drawn from a diagram, met by `fd_ota`'s layout drawn left to right, its
compensation pair one row of units with an axis in a frame among several
(proposals/frame_fill.md, "Stick's `capacitor_units`", and the user's decision 4
there: a missing word is a reason to make a diagram say the case, not to make
the layout a script). A diagram's row,
`capacitor_units(pattern, *, legs, turned = ...)`, takes the script's pattern
unchanged, by the rows' crate's `unit_places`, `legs` written, as a row's `sd`
is, and `turned` as a passive row's; `contacts(units, net)` names its pads, the
units' terminals a, or its feet, b, a net being the one or the other in a row,
which each variant refuses otherwise at the row, as the two are joined apart and
may stand at one x; `left`, `right`, `inner` and `outer` name its halves and
their parts as a row of transistors', and `exclude_fill` takes it. Its pads are
joined by straps on the metal above the plates, as any passive row's terminals
are; its feet by a wire of a track in `rows` in the channel on the row's `legs`
side, with only tracks between, the one wire of a passive row's own frame that
takes the row's terminals, on the metal above the plates or one whose via's
stack takes theirs (frontend/checks.rs, `feet_track`). The expansion leaves each
foot by a stub on the plates' metal to a via onto the wire's layer, the run's
stop there, and writes an order of two items, the row's bound and the via, the
via below the bound where the legs leave down and above it where they leave up,
with their pads, on every layer, beside the channel's ordinary order, which
holds the track by its first piece without its pads (expansion/feet.rs), as a
script states `above(bound(row), track)` of each piece; it holds a via on a
track farther out in the channel too. Against each row whose feet the wire
takes, every other via on that wire's metal whose stack takes the plates' metal,
a column's where it joins the wire among them and the other row's foot's where
the wire takes two rows' feet staggered, takes such an order on that metal
alone, where no order with its pads holds it across from the row, which no order
that Stick writes does yet, so the rule is conservative (a column's order
against a row's end is of its piece alone, and `left_of` names no band): on
SKY130 an `m3` column's via there has its pad on the plates' metal, which
neither the track's order nor the column's against the row's end, each of a
piece without its pads, holds, so the lowering found no separation between it
and the bound, as a script holds it by its order of the piece that ends at the
via. A via whose stack doesn't reach the plates' metal takes none: such an order
of every layer on an `m5` column's via of two cuts one over the other, on
SKY130, left no room for it at `two_bit`'s pinned channel, 195 nm short. Two
rows' feet that one wire takes across their channel, facing each other, their
windows overlapping across, share one via where nothing written stands between
them, both in the same brackets that hold a column or neither in such brackets
and no column written between them (brackets of feet alone read as the feet
without them), each with its stub, its order and its point, as two vias there
would stand too near across for a via each and too far off for the piece between
them that a run asks. Two that a column parts take a via each: a column written
between them, or one in brackets with one and not the other, as a bracketed
column lands among its brackets' sets (`Via.on`) and so stands between that foot
and one outside the brackets; the run refuses the later one's join where the
rows place it at or left of the earlier, as facing feet stand, naming the column
where its brackets part them (expansion/feet.rs, `bracket_with_column`), never
merging them onto one side of the column. A column in brackets with feet is held
against the feet written outside its brackets ("A column in brackets is held
against the joins written before and after its brackets, ..."). Each variant
refuses, at its place, a wire that takes feet from a track elsewhere, on the
row's other side, beyond another band or in another frame, and a strap, a rail
or a column's `over` that takes them. A subcell's rows of units are drawn,
joined and ordered as the block's own are, and may draw some of a capacitor's
units, its part counting its share ("A subcell's part is a cut of its block's
circuit, ...", its bullet "A capacitor drawn in part"; proposals/frame_fill.md,
step 6). A `mirror_y`, or a `half_turn` without `about`, pairs two rows of units
whose legs leave opposite ways as row images (`DeclaredFrame.images`,
expansion/declarations.rs), refusing one that it makes its own image, two whose
legs leave one way and a row of units paired with a row of another kind
(frontend/symmetry.rs, `unit_images`), and, in a subcell, any two rows of units
that it makes images, as it refuses two rows of a capacitor there, a subcell's
cut carrying one axis, across (`subcell_capacitor_pairs`), as a script's
subcell's `images` is refused; a `half_turn` with `about` pairs points alone;
the row keeps its axis (`CapacitorUnits.right`), which the rows' pairs' check
credits, and which gives a subcell of one frame its axis, as a row of
transistors' `|` does; and Stick's centroid guard counts each occupied place of
a row of units, as the host's guard does, not a capacitor's whole multiplier,
and a row of cells by its subcell's part's count of a capacitor that it draws in
part (`Part::holds`). procedural_comparisons_test holds diagrams of
`pair_single` and `two_bit` to their scripts, their rows, what their graphs'
metal joins, the pairs that their correspondences make of the units' terminals
and the clearance that each foot's order holds, the generated names normalized,
and the derived gap that each refuses. `exclude_fill` names rows of cells and
passive rows, each declared before it and named at most once across the script's
calls; the messages carry passive row names beside placed-block members
(`FillGroup.rows` and `FillExclusion.rows`), so a capacitor's rows of units may
stand in several statements (keeping DE.4's 20 µm between groups, e.g. to stay
under DE.3's area limit) or some in none (each unit keeping its own exclusion).
Where a statement's named passive rows span another statement's passive row in
one frame's stack, the host refuses it early at the statement before drawing
(leaving mixed block+passive spans to `finish`). The rows' placement finds each
passive row's group by row name (`Declarations.fill_groups` → `FillGroup.rows`,
falling back to legacy passive device names in `FillGroup.instances` for
consistency with drawing replay), keeps no fill exclusion's space between two
passive rows of one `exclude_fill`, neighbours or not where no row of cells
stands between them (stacking.rs's `passive_gap`), as it keeps none between two
cells of one, and extends a stated passive row's fill exclusion to its full
drawn bounding box (including a `legs = "down"` stub) in both `passive_gap` and
`cells_gap` (`extend_stated_passive_fill`) when spacing it from another
statement or an unstated capacitor row so that DE.4's full space holds between
the drawn boxes even across a row of cells (frames side by side remain spaced by
their rows' drawn shapes in `facing::clearance`, not by statement boxes, so
`finish` refuses side-by-side statement boxes nearer than DE.4 until the frame
gap is widened). Without `exclude_fill` merging them, gf180mcuD's NDMY holds two
rows of units 20 µm apart. The centroid guard counts a unit row's places of each
capacitor, whatever their turn (procedural/centroids.rs), so an array whose
members stand in two rows in unequal shares pins the channel between them, as
the two-bit fixture does. A stub from a foot (`<row>.<capacitor>.b.<k>`) ends at
a via, or at a point where a via stands whose stack takes the bottom plates'
metal, at an end or within it, that one order holds beyond the row's bound on
the legs' side (routing/unit_feet.rs, the crate `unit_feet`, on the graph's
messages, which the host reads of the graph that a script's things write, each
foot by its terminal's source and metal, its refusals in their words and their
things' order, and the expansion of its own graph, where a refusal is a fault of
Ledare's; procedural/feet.rs): an order that names the row's bound and, next to
it, the via or a segment that ends at the via or at the point that it stands at,
that orders their shapes with their pads (no `own`), from the top down, the via
below the bound where the legs leave down and above it where they leave up, on
every layer or on the bottom plates'; refused after the run, at the stub, saying
which it misses: no order, a reversed one, one across, one of other layers
alone, an `own` one, one with things between the bound and the via; and a stub
that ends where no via stands whose stack takes the plates' metal. The two stand
next to each other as the lowering holds apart only an order's neighbours, each
two by the space of the metal that both stand on
(routing/lowering/passes/graph_rows.rs): a shield between them, on other metal,
holds nothing on the plates', nor do two orders that reach the via through a
third thing. A via at a foot, and an access or a collector that escapes from
one, are refused at their calls: a pad on the foot stands within the plate's
space, as the proposal's first probe's did. The lowering takes a pad and the
plate that its stub joins as one conductor, and its last proof keeps no space
between a route's shape and a netless bound that the shape overlaps
(routing/lowering/passes/proofs.rs), so the order is what holds the pad; the
probe on a placed row (draw/lowering_cases/capacitor_units_tests.rs) found that
the lowering completed that order itself where none or one of the tracks' metal
alone held it, on those graphs alone, as it completes any object's space, and
refused one pinned too near. Fixtures: //ledare/tests/capacitor_units_test's two
bits of an array, its units 5 um by 8 um turned a quarter, its 8-bit array split
across four `exclude_fill` statements (`eight_bit` and `eight_bit_test`) and
row-named fill-exclusion suite (`fill_exclusion_rows_test`), its mirrored-row
(`|`) pair fixtures in `pair_units.stk.star` (`pair_single`, `pair_double`,
`pair_centroid`, with `pair_symmetry_test`: 3, 6 and 18 comparisons per PDK),
and its `images` pair fixtures in `imaged_units.stk.star` (`pair_imaged_single`,
`pair_imaged`, `pair_half_turn`, with `imaged_symmetry_test`: 3, 6 and 6
comparisons per PDK), through DRC, LVS, matching, symmetry (zero mismatches, no
waivers) and layout goldens on both PDKs, beside the turned rows unalike,
`pair_refusals_test` and `imaged_refusals_test`; and its diagrams,
`diagram_pair_single`, `diagram_two_bit`, its channel pinned, and
`diagram_pair_imaged`, two rows of one unit whose legs leave opposite ways under
a `mirror_y`, and `diagram_facing_feet`, two rows' facing feet on one wire,
through DRC, LVS, matching and symmetry on both PDKs, `diagram_tall_join`, an
`m5` column's via of two cuts at the pinned channel, and `diagram_bracket_both`
and `diagram_bracket_staggered`, an `m5` column in brackets with both facing
feet, which share a via, and with one of two staggered feet, which take a via
each, on sky130A; units_feet_cases_test (//ledare/layout/stick) holds a table of
diagrams that it writes to their outcomes: two feet written in either order,
placed aligned or staggered either way, with the column between them, in
brackets with either or both, or absent, and four feet of a pair's net, taken
whole or by halves; and //ledare/tests/paired_tiles_test's `diagram_paired` and
`diagram_paired_through`, a symmetric pair in two tiles, each a subcell of one
unit of each member in a mirrored row of units, standing on the block's axis or
placed by a subcell that does, through DRC, LVS and the symmetry test, which
compares the pair's parasitics, on both PDKs (the schematic asks for no matched
group, so their matching reports hold none), which procedural_comparisons_test
holds to the script of the same tiles. *Rejected:* sharing a via whenever no
column stands between the feet's groups (a column in brackets with one foot
lands among its sets, so a shared via would put it on one side of the other
foot, against the text); a diagram's word before a block needed a fixed array of
units drawn from a diagram (the words are Stick's front end's and expansion's);
the feet joined by straps, as other passive rows' terminals are (a strap stands
at its terminals' height, within the row's bound, where the plates' space keeps
metal off, and a foot needs its via beyond the bound, which a track in the
channel gives); the host's check reading a script's `Recorder` alone (the
expansion writes what a script writes by hand, so the rule holds both, on what
both write); a selector of a unit's terminal, for a row where one net is the
pads' and the feet's (no block needs one, and a later step can add it); the
stub's check in the lowering, its proof holding a pad off its own plate (the
lowering takes the two as one conductor, and a request names no foot); an access
or a collector from a foot (its via is the lowering's to place, at no thing that
an order names before the run); an order that reaches the via through other
things (above), and the chain of its neighbours checked pair by pair and metal
by metal to hold the plate's space (the neighbours are simpler, and no fixture
needs a chain).

**A procedural layout states that two passive rows are each other's images with
`images` on `frame` or single-frame `place_rows`, writing `DeclaredFrame.images`
as Stick's expansion writes it, and saying nothing about row positions, gaps, a
frame-wide axis, or wires.** `frame(name, rows, gaps = ..., images = ...)` and
single-frame `place_rows(rows, gaps = ..., align = ..., images = ...)` take
`images`, a list of 2-tuples `(a, b)` for `"mirror_y"` (`across = false`) or
3-tuples `(a, b, kind)` with `kind` one of `"mirror_y"` (`across = false`) and
`"half_turn"` (`across = true`; `across = true` is a `half_turn`'s alone), each
normalized upper-first (`a <= b`) by the rows' places in the frame
(procedural/frames.rs, `images_in`, and procedural/rows.rs;
proposals/done/capacitor_pairs.md, step 2, open question 1; and
proposals/frame_fill.md, step 8). The host checks every entry at the call (in
both plan and draw modes): `images` on `place_rows` of frames is refused (each
frame states its own); bad shape, non-string values or an unknown kind
(`"mirror_x"` included: a row of units or of resistors uses `|` for a vertical
axis) is refused; an unknown row name, rows of different kinds, or rows that
aren't rows of a capacitor, of capacitor units or of resistors are refused; for
resistor rows, self-pairing (`upper == lower`), a row with `|`, and two rows
with the same `tap` side (naming which row's `tap` to flip for inward or outward
taps) are refused; a duplicate pair or a row paired with two different rows is
refused; and pairing two different capacitor or resistor rows inside a subcell
(`subcell && upper != lower`) is refused, matching Stick's
`subcell_capacitor_pairs` (rows.md, "A row's axis mirrors the schematic's
pairs."). Each pair is held as two rows that are images of each other as drawn,
about their own midline: `images` carries only what the rows' placement and
pairs check read (`DeclaredFrame.images`), places no row, holds no gap equal,
and states nothing of a frame-wide axis, wires, or cell fill. Where rows either
side of a rail must stand at equal distances the script states `alike`, its
wires' symmetry with `image` or `correspondence`, and top-to-bottom cell fill
with `top_to_bottom()`, or of a frame among several with
`frame(..., top_to_bottom = True, axis = ...)` ("A frame among several states
its own fill mirrored top to bottom, ..." below). Fixtures:
//ledare/tests/capacitor_units_test's `imaged_units.stk.star`
(`pair_imaged_single`, `pair_imaged` and `pair_half_turn`), through DRC, LVS,
matching, symmetry (`imaged_symmetry_test`: 3, 6 and 6 comparisons on each PDK
with zero mismatches and no waivers) and layout goldens on both PDKs, and
`imaged_refusals_test`; and //ledare/tests/resistor_images_test's flat resistor
pair fixtures (`mirror_y_inward`, `mirror_y_outward`, `mirror_y_quarter`,
`half_turn_pairs`, `framed_images`, `framed_images_script`, `framed_rail`) on
both PDKs and `half_turn_odd_width` (`gf180mcuD`, 1,005 nm wide). *Rejected:* a
separate top-level word such as `row_images(...)` (would have to stand before
`place_rows` while naming rows of one frame, duplicating the frame's own
boundary); a helper constructor word `row_image(a, b, ...)` (adds a word where
plain tuples already state `alike` and `correspondence` pairs); a separate
`half_turns = [...]` keyword alongside `images` (splits one frame field across
two keywords and lets the two contradict each other).

**A frame among several states its own fill mirrored top to bottom,
`frame(..., top_to_bottom = True, axis = ...)`, naming what establishes its axis
height, a rail of the frame, a `mirror_y` correspondence or a row of cells whose
subcell is its own image top to bottom, or else taking its `images`;
`top_to_bottom()` stays of a layout of one frame, and takes `axis` alike, so
that a subcell's script states the height that its cell records.** A script's
correspondence belongs to no frame (graph.proto's `Correspondence` has none),
and its wiring may cross a seam, so the host can't tell which statement speaks
of which frame, as Stick's expansion tells a diagram's; the frame names its
source, as a script names its pins (proposals/frame_fill.md, "A frame's axis
height"). `axis` names a row of the frame that is a rail, a tap row, checked at
the call, or a correspondence, which the routing makes after `place_rows` and
the checks after the run hold to a `mirror_y` that the script made
(procedural/frames.rs, `axis_in` and `check`), or a row of cells of the frame
that places one subcell alone, not turned a quarter, which lays the subcell's
axis across, checked at the call too (`axis_row`), whose cell records its height
(layout_library.md, "A subcell whose layout is its own image top to bottom
records the height about which, ..."). A script of one frame's
`top_to_bottom(axis = ...)` names the same three, held to the rows once the
script has run, which the host writes as `Expanded.top_to_bottom_axes`; without
`axis` it states no height, and so its subcell's cell records none, which a
frame that relies on it is refused for. Without `axis` the frame's `images` give
the height, each pair's midpoint, which the drawing holds to agree. The host
writes it as Stick's expansion writes a diagram's (`Expanded.frame_fills`), and
the drawing reads the sources where the rows finally stand and the lowering drew
(layout_library.md, "The drawing program writes a layout of several frames'
strips, ..."). Refused at the call: `top_to_bottom = True` with neither `axis`
nor `images`, `axis` without it, an `axis` that names a row of the frame that is
no rail, and either keyword of the wrong type; after the run, an `axis` that
names no `mirror_y` that the script made. `top_to_bottom()` of frames side by
side stays refused, its words naming the frame's keyword. Nothing of a script's
states a frame's strip mirrored left to right, as a diagram's `mirror_x` does: a
script states no frame's symmetry, and a pair that its rows mirror about the
frame's axis asks it. *Rejected:* guessing a script frame's height from its rows
(the user's decision 6); taking the first `mirror_y` correspondence whose pins
stand in the frame (a script's wiring may cross a seam, and a pin's frame says
nothing of which frame a statement speaks of); `top_to_bottom()` given a frame's
name (a second place that speaks of a frame, apart from its declaration); a
frame's `top_to_bottom` without a source where it holds a rail on its axis
(which rail is the axis is the author's to say).

**A block's procedural layout is drawn by two build actions, for each drawing
after the host's plan, the block's own and each subcell's: the host's,
`LedareScriptLayout` of the block's, which writes what Stick's first three steps
write of a diagram, and the drawing, `LedareLayout` of the block's, the drawing
program in its script mode, which states the `Expanded`'s statements in one
call, as the statements' check takes them.** `block_layout` makes them
(`_script_actions`, ledare/layout/layout.bzl) where the block's LedareBlockInfo
has a `layout_script`, and `name_<pdk>_layout_script` shows the host's outputs:
the rows' declarations, the statements that they draw by, the rows placed and
the `Expanded`, and their text. The drawing, the drawing program's
`draw --script=` in place of `--diagram=`, draws as stick_layout.py's script
mode did, which drew by the Python drawing's `draw` until both went: it places
the rows again in the variant's circuit and fails where they differ from the
host's, a fault of Ledare's, as one Rust places both; states the host's rows'
statements, the parameters' among them, in one call, where for a diagram it
refuses the parameters' single cuts and states their least enclosures itself;
holds the parameters' stated pins to the script's `pins_at`; states the
`Expanded`'s statements in one call, as for a diagram, so that statements that
are each other's images, a net's relaxation and its image's stated by two calls
of the script's, pass together, as the host checked them; lowers the graph once,
finishes, and writes what a diagram's drawing writes. The host's action reruns
on every edit of the script, a comment's included, and places the rows again in
milliseconds; the drawing reads the script too, for the places of its
diagnostics, a conflict's lines, so it reruns on every edit, through that input,
even where the host's outputs come out the same bytes; an edit that draws the
same cells reruns nothing that reads them alone, the checks after it. Neither
reads the nets' images or pdk.proto's descriptors, which only Stick's front end
reads. A parent's two are given its children's cells, each child's Library as
its own layout action drew it, the host's a `--cells` each, as Stick's rows
step, and the drawing's a `--child-cells` each, as a diagram's drawing, which
places them among the circuit's blocks and draws what the `Expanded` says of
rows of cells, the pins passed through, the meets' check and the fill's
exclusions (draw/applied.rs, `cells`), as for a diagram: the host writes what
Stick's chain writes, so no step after it is the script's own
(proposals/done/stick_hierarchy.md, Phase 3). The two are given the subcells of
a script that places them too, level 1's parts and cells, which the host's plan,
an action before them, and each level's template draw first, and
`name_<pdk>_layout_script` shows the plan's and each level's directories beside
the block's own outputs ("A diagram's subcells are drawn by chains of their own,
..."). *Rejected:* a rows step of its own, as a diagram's (the host places in
milliseconds; Stick's rows step is apart as a diagram's declarations are a
program of their own); a drawing step of the script's own (the drawing is the
framework's Python, `Layout`, the lowering's caller and the finish, one for a
diagram and a script); the `Expanded`'s statements stated one by one, as the
script's calls state them (a net's relaxation stated before its image's would
fail alone, where the host, which checks images after the run, passed both).

**Adopt routing on placed terminals one complete block at a time.** The
interleaved current mirror owns its native-row/M1/M2 construction and uses it by
default, drawn from its stick diagram. Its framework specimens
(`framework_tests/private/current_mirror_case.py`) draw the block's own layout
from its parameters, and an M3 collector as the block's diagram changed in
memory, over its schematic and placement; the block's layout stays one
construction, its M2 one, without test-only options. Routing and its tests in
`ledare` don't depend on `blocks` (blocks.md, "Tests of Ledare that need real
blocks are in framework_tests"). The two matching exceptions concern end dummies
and unequal diffusion lengths. Geometry goldens, physical parameter tests and
full-spec sweeps establish the documented discrete qualification points. Larger
or odd-finger cases remain useful boundary probes, not implicitly qualified
variants. *Rejected:* adopting all experimental blocks together; weakening
limits to pass a new default; claiming that DRC/LVS alone qualifies every
accepted parameter combination; fixtures in `ledare` that copy the block's
schematic, sizing, picture and placement (commit aa2864437), as a copy drifts
from the block; test-only options in the block's layout (`layer=`, `dummies=`).

**Keep terminal-specific topology in the block construction.** Odd finger groups
can expose multiple native gate bars. The mirror's diagram joins every bar and
reference drain with M1 through its diode connection (`sd+g`), which the
expansion does for any row, merging coincident x positions and connecting the
resulting points in physical order. Its collector's channel is `auto`, which the
lowering derives, 670 nm on GF180MCU and 470 nm on SKY130, the rows' order and x
kept; its area and parasitic measurements are recorded in the block's
qualification. *Rejected:* relying on the nominal row's single gate/drain
contact; adding new routing or topology-inference machinery for this block; the
2 µm channel, pinned, that the first adoption reserved to be inspectable before
the lowering derived gaps (26 and 31 % of the cell's height, which the routing
didn't use).

**Keep intent assistance optional and bound to the authoring context.**
`MatchedNets` validates full flat circuit symmetry and directly scoped parasitic
requirements, including additive capacitance exclusions, for the inspection, and
a script's `matched_nets` as it does. The query validates as it is made; device
matching alone cannot manufacture a net pair. A script selects each net's
contacts itself, by the pair's names (`MatchedNets.terminals`, which selected
one atomic bundle of both through `Layout.native_rows`, went with `Design`,
proposals/done/procedural_layouts.md, step 8). Layers, escape sides, topology,
orders and physical frames remain explicit. *Rejected:* querying intents
implicitly during lowering; selecting the first of several contacts; accepting
another schematic merely because net strings match; silently extending partial
correspondence or descending through hierarchy.

**Inspect exact geometric unions with explicit scope and candidate provenance.**
The optional `routing:inspection` library accepts named lowering results and a
native-geometry snapshot, with an explicit reflection/half-turn frame, layer
list and radius. It compares rectangle unions and clipped surroundings without
changing geometry. Unmapped neighbors are reported, and unsupported hierarchy or
partial intent selection raises an error. The report uses a package-owned proto;
normalized runs retain every contributing segment name as candidate provenance,
not exact per-segment attribution. Native row shapes use geometric owner names.
*Rejected:* summing overlapping rectangles; choosing a physical frame from
circuit symmetry; presenting equal geometry as matching/signoff; calling the
viewing radius a coupling cutoff; requiring a persistent routing schema or
Python source round-trip to provide useful inspection.

**Separate assistance integration from further block adoption.** A complete
native-row specimen checks inspection and DRC/LVS on both PDKs, its graph in
textproto, the one that `Design` wrote alike with its terminals selected
explicitly and by intent (proposals/done/procedural_layouts.md, step 7); a
script's selection by intent is the host's fixture `matched_nets_terminals`.
Existing block defaults and geometry goldens stay unchanged. The bank and
comparator need independent parameter, matching and electrical qualification
before changing defaults; the archived comparator's selected measurements are
not full qualification. *Rejected:* promoting the archived private row
reconstruction with these optional helpers, or bundling unqualified whole-block
migrations into a diagnostic facility.
