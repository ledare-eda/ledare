# Ledare design decisions: the rows engine

The automatic rows engine (`Layout.rows`): rows of transistors from Python
items, the plans that hold its decisions, its routing (mirrored channels
and columns, crossings, pins), groups and composition of stacks, and its
coupling techniques. Its placement (finger splitting, shared diffusion,
taps, wells and dummies) is shared with `Layout.place_rows`; its routing
is what authored routing ([authored_routing.md](authored_routing.md)) is
to replace.

Entries that name `RowsPlan` (and `ledare.RowsPlan.Group.Columns`) or
`Layout.plan_rows` predate their replacement by `Plan` and `Stack`
(`ledare.Stack.Group.Columns`), `Layout.plan` and `Layout.stack`.
Mentions of layout.md mean the usage guide, [../layout.md](../layout.md).

The decisions that every change must respect are in
[../decisions.md](../decisions.md); this file has the rest for its area,
and the full entries that some of those summarise. Entries refer to each
other by title; a title that isn't in this file is in another file of
this directory or in ../decisions.md. A new entry records a choice that
later changes must respect, with the reason and the rejected
alternatives; see "Recording decisions" in AGENTS.md.

## Rows and pictures

**Transistors are drawn in rows, from a picture.** A picture lists rows of
schematic devices and taps from the top down, with `|` for the axis of a
symmetric layout (see layout.md). From it, Ledare splits fingers between a
device's places, turns each group to share diffusion with its neighbours,
turns each row to put its nets' terminals in as few channels as possible
(trying every combination), and routes by net: `m1` straps to `m2` tracks
in the channels between rows (ordered so that straps from the rows above
and below don't meet), `m3` columns joining a net's channels and taps, and
a full-height column for every port, which is its pin. Where a channel's
straps would cross each other's tracks however they are ordered, it turns
the rows the next best way, up to 256 ways. Sizes come from the schematic.
A picture is short, reviewable and easy to change, and says what designers
decide (order, matching, symmetry); the rest is mechanical. (Blocks now
write the same rows as Python items; see "Blocks write their rows in
Python" below.)
*Rejected:* automatic placement (ALIGN-style: unpredictable, and large);
placing each device in code (glayout-style: long, and fragile when sizes
change); tracks over the transistors (denser, but gates can't reach them);
giving up at the best way of turning the rows (a fifth of random pictures
of two or three rows did, and all of them routed turned another way);
turning rows in the picture (one more thing to write, which only the
routing needs).

**Blocks write their rows in Python, as items that state a partial plan,
which the generator completes.** A block gives `Layout.rows` its rows
from the top down as items: a row string, `"M5 M6 | M6 M5"`, is a row of
transistors, device names from left to right and `|` the axis;
`tap("vdd")` is a row of taps; and `row("M5 M6 | M6 M5", sd="down")` is a
row of transistors with options, here its turning. The user's reason:
nesting, names and options are plain Python, so that anyone who knows
Python, every engineer and every agent, reads them without docs; only the
row string has a syntax of its own, the device names and the axis.
Groups, rows side by side and what attaches to them (the groups
proposal, !46, whose first step this is) become Python calls and
keywords, `group("pair", ring="vss", rows=(...))`, rather than more
syntax; a technique's name is a Python function that returns rows. The
items are a partial plan: the plan's own statements, `Taps` and
`Transistors`, with a row's turning open (`Transistors.sd` None) where a
row string leaves it, and the twins, the crossings, the columns' order
and the channels' tracks open. `generating.complete` completes it,
keeping what it states: the search tries only the ways of turning the
open rows, which are the ways of turning every row, in their order, less
those that turn a stated row otherwise, so that stating the generator's
own turning changes nothing (`generating_test` checks it on the tests'
pictures and 100 random ones on each PDK), and the 12 rows that it can
turn count the open ones; the rest is decided for those turnings as
before. `Layout.plan_rows(*items)` returns the completed plan,
`Layout.rows(*items)` draws it, and `Layout.rows(plan)` draws a complete
plan alone (its overloads say so to the type checker, and at run time a
plan among items is an error after the call's line); validation refuses
a plan with a turning open, naming the row and its line, and `to_proto`
refuses to store one, as a stored plan is complete. So a block that
wants a row turned otherwise states it and gets the columns and the
tracks decided for it, which `with_row` on a completed plan leaves stale
(proposals/done/rows_scaffolding.md's "Completing a partial plan"; the preamplifier's
tail row turned up, as layout.md writes it, completes and draws on
GF180MCU, which `ic/framework_tests/preamp_plan_test` checks). A turning
stays optional, as the reason that the picture had for leaving it out
holds for most rows: it is one more thing to write, which only the routing
needs.
CLAUDE.md (a link to AGENTS.md) still says that transistors are drawn
"from a picture of rows (`Layout.rows`)" and to "fix the picture": it is
the coding agents' instructions, which are the user's to change, as the
1c entry left its note on the description; "from rows written in Python
(`Layout.rows`)" and "fix the rows or the code that drew the shape"
would say it.

A picture is a partial plan whose turnings are all open: `generate`
completes a picture's rows, for the tests, whose corpora (the rows golden
test's pictures, the stages' inline ones, the layout package's tests')
stay pictures, read by `rows/testing.py`, which blocks can't import. Each
block's picture moved to items row for row, and so did the known-failure
test's block. Every golden hash is unchanged. A scratch probe recorded
every drawing and error that `drawing.draw` made in the layout package's
tests and the golden tests on `main` and on this change, sources taken
out: each of the 4,039 that `main` made (3,099 drawings and 940 errors,
in 24 tests) came out the same with the change, before its messages were
reworded (below), and only the new tests made more.

Messages name rows as blocks write them, as no block can write a picture
any more: a tap row as `tap("vss")` (``the nearest `tap("vss")` row``,
``no `tap("vdd")` row reaches``, `tap("vdd") is a well's tap`, and in a
channel's name in validation's messages and `describe`'s comments,
`channels[1] (below tap("vdd"))`), and a device's places as "in the
rows" where they were "in the picture"; a pair check says "the rows
mirror" where it said "the picture mirrors". That moves 38 golden error
entries and no drawn one: 28 blocks' entries that a device's fingers
can't be split evenly between its places; nine of the rows golden
test's, whose pictures still write `tap vss`; and the preamplifier's
`input width*3/2`, which also named the picture's line (`line 4: the
nearest tap vss row is 21.11 um away`) and named `preamp_layout.py:28`
after it, so lines added above a row string in a block's file can move that
block's golden errors. Printing statements as items write them, the rest
of the groups proposal's step 1, was left to a change of its own, as it
moves plan_test's listings and about 40 of validating_test's expected
messages, and the pins change (!49) changes plan.py too. That change is
built now (see "Statements list as the items that make them" below).

A row string has no call of its own to take a line from. Its source is
its line in the call that holds it: the call's position, which Python
3.12 keeps for every instruction (PEP 657) unless it runs with `-X
no_debug_ranges` or `PYTHONNODEBUGRANGES`, finds the call in its file's
syntax tree, read through `linecache` as a traceback reads lines and
parsed once per file's text, and the string's argument there gives the
line. The file is read, and the call found, at every call of
`Layout.rows` and `plan_rows` with items, not only when a message names
a row, as a statement's source is a plain string, which every stage
formats into its messages and which the plan's statements carry. It is
the framework that reads the file, as a traceback would, not block
code, which still does no I/O (its purity test checks the block's own
code); and what it reads is the block's own source, which the block's
targets carry. The call is found by where it ends, as Python moves a
method call's start to the method's name when that is on a later line
(`plan_test` checks a call written so). A string in a tuple or list
written out after `*` has its own line too; of the others, those before
the first `*` of anything else are counted from the front and those
after the last from the end. A string that a helper returns behind such
a `*`, one written between two of them, one in code without a file, and
any where the file can't be read, no longer holds the call as it ran (a
string that differs, or more items than the call's arguments show, as
from a `functools.partial`) or Python keeps no positions, is named by
the call's line and its place among the items, counted from 0
(`ota_layout.py:24, item 3`, the fourth). So a golden error that names
a row string's line depends on the block's file being readable and on
the positions: without them, the preamplifier's rows-engine layout's
would have named `preamp_layout.py:25, item 2`. Bazel runs the tests
with both. The bytecode alone wouldn't give the line, as Python folds a
tuple of strings into one constant at one line. A string that isn't a
row fails at once, after its line: a second `|`, sides of different
lengths, no names, several lines (a picture given whole), `tap ...` or
`#`. So does
a turning given to `row(..., sd=...)` that is none of "up", "down" and
None, which the generator would otherwise take for down. `row(...)`
raises a `PlanError`; within `Layout.rows` and `plan_rows`, it is a
`LayoutError` that names the block, as is every error of the rows
there.
*Rejected:* the picture text (a string with a syntax of its own: in a
line, nothing shows which words are keywords and which are names, or
which belong together, as the groups proposal's first version's
`group pair_well: ring tail, cross_coupled_quad M1 M2` showed; every
technique would add a keyword and a rule, a language for every engineer
and agent to learn, with a parser to keep and to port, and no editor or
type checker that knows it); S-expressions (`(group pair (ring vss)
(rows (tap tail) "M1 M2 | M1 M2"))`: nesting without Python's keywords,
so names and options are told apart by position; still a language to
learn and a parser to keep and port, and its errors are the parser's,
not Python's with their lines); a builder object (`b.tap("vdd")`,
`b.row("M3 | M4")`, `with b.group("pair", ring="vss"):`: rows as calls
on an object that keeps state, rather than values, so a helper can't
return rows for a block to put among its own, nesting is a `with`
block's indentation rather than data that a function can take and
return, and a mistake in the order of calls shows only when the builder
is finished); the picture beside the items for blocks (two ways to write
the same rows, to learn and to keep, and two kinds of message for one
mistake); a call for every row, never a bare string (the commonest item
would cost a call each, and a bare string's line is found anyway); a
row's options in its string (`"M1 M2 | M1 M2 sd=up"`: the picture's
keywords again); partial rows as types of their own (two sets of row
types to keep in step; an open `sd` costs one `None`, which validation
refuses in a plan to draw); a bare string's line from the bytecode
(above); reading the block's file only when a message names a row
string, as the groups proposal had it (a statement's source would have
to become a value that is formatted late, in every statement and every
message of the rows); keeping the picture's words in messages where
golden files pin them (`tap vss`, "in the picture": a block's author
would meet two forms of one row, one of which `rows_of` refuses, and the
golden files pin errors to show such changes, not to prevent them).

**A picture's axis mirrors the schematic's pairs.** The pairs and the `|` of
a rows picture say the same thing twice, so `Layout.rows` checks that they
agree, before it draws: a picture with an axis mirrors each symmetric or
mirrored pair that it draws, and puts no paired device on the axis or
mirrors it to another. Every pair of different transistors that it mirrors
must be declared: as symmetric pairs if they are a symmetry of the circuit
(below), and otherwise as mirrored pairs, as for an OTA's current mirror
load, which the layout mirrors to match it, but whose diode is on one side;
either way, their parasitics are then checked, as far as the circuit
allows. Without the check, a symmetric circuit drawn with an axis but
without pairs in its schematic passed its symmetry test without comparing
anything, and so did the OTA, whose pairs it couldn't declare. A picture
without an axis isn't checked: a common centroid row (`M1 M2 M2 M1`) is
symmetric another way. But its nets are routed as they come, so their
parasitics aren't mirror images: the preamplifier's input pair, drawn as a
common-centroid quad without an axis (`M1 M2 M2 M1` over `M2 M1 M1 M2`),
had 18 parasitics that differed from their mirror images' on GF180MCU,
resistances by up to 22 % and capacitances by up to a factor of 2.9. Drawn
as a cross-coupled quad with an axis (`M1 M2 | M1 M2` over
`M2 M1 | M2 M1`), it is common-centroid and mirror symmetric, and passes
the symmetry test. *Rejected:* filling in the right half of the picture
from the pairs (the picture is a drawing of the layout, to be read);
allowing undeclared mirroring where it is no symmetry, as the first version
did (nothing was compared for such pictures).

**The picture's pairs are completed into a symmetry.** The picture draws only
transistors, so a symmetry often needs more pairs than it shows: a
differential pair's load resistors, capacitors or blocks are drawn elsewhere.
Tried with only the picture's pairs, and every other part its own mirror
image, a resistor-loaded pair was no symmetry, so its missing declaration
went unnoticed. `symmetry.complete` searches for a symmetry that has one of
the picture's pairs that aren't declared symmetric (each in turn, mirrored
ones too) and the declared ones. The picture's other pairs may be pairs or
their own mirror images (a current mirror's, mirrored only to match it,
doesn't hide a symmetric pair beside it), and so may mirrored pairs drawn
elsewhere; every other device it draws, on the axis or in a row without
one, is its own mirror image; and a part drawn elsewhere may be its own
mirror image or that of another of its kind and size. Each step gives a
mirror image to the part with the fewest left, by the nets' mirror images
so far, trying each in turn, and which way round its ends are; a part with
one left gets it without a guess. `mirror` checks declared pairs with the
same search, so a part on the axis that joins the two sides, such as an
equalising switch, no longer depends on its name for which way round its
ends are taken. The error names the first symmetry's pairs to declare, also
those drawn elsewhere, and a mirrored pair among them is to be declared
symmetric instead: validation finds a mirrored pair's symmetry with
resistors, capacitors and blocks (below), but takes other transistors for
their own mirror images, so a differential pair declared mirrored, whose
cascodes the picture mirrors, is left to the picture. The pairs that are
in no symmetry, and not mirrored, are to be declared mirrored. The search
gives up after 1000 tries (162 parts take 0.1 s), and then takes the pair
for no symmetry. *Rejected:* finding every symmetry of a schematic without a
picture (a circuit has many that nobody draws as mirror images:
interchangeable bias branches, identical buffers); asking only about the
picture's pairs (above); pairing parts one after another in name order,
guessing which way round each one's ends are (it missed symmetries that a
later part decided).

**A device's fingers and multipliers are fingers of one row.** A picture
splits fingers × multiplier fingers between a device's places, and the
fingers of a place share diffusion, as do neighbouring places on the same
net: a multiplier is a parallel device to LVS and to simulation alike, so
nothing requires it to have diffusion of its own.

**Taps are rows of the picture.** `tap vss` is a row of substrate taps for
the NMOS rows whose bulk is `vss`; `tap vdd` of well taps for the PMOS
rows. Rows check that every transistor row has a tap of its bulk within the
PDK's latch-up distance (in its well, for PMOS), and implants and wells
follow from the rows. Tap rows span the cell, so they also shield rows from
each other. A well is drawn over each run of rows in one, and joins their
bulks, so rows check that the rows in a well share a bulk net, as must the
rows outside wells, which share the substrate. *Rejected:* a tie ring per
device or row (glayout's; area, and the rings' wires were most of the
StrongARM's wiring); starting a new well where the bulk net changes (wells
on different nets need their space between them, as a row outside wells
gives them).

**Rows only draw core devices.** Thick-oxide devices need markers (GF180's
Dualgate, SKY130's hvi) and their own rules; they can be added to
`LayoutRules` when a block needs them.

**The rows engine is a package with a module per stage.**
`ic/ledare/layout/rows` lays rows out in stages that pass plain data on, in
two parts that meet at a plan (`plan`, the format, which every module may
import; see "The rows engine is split into a generator and a library"
below). The generator's stages are `picture` (a picture's lines) and
`generating` (the plan of a picture's rows: the ways to turn them, the
twins among the nets without an image, and its other choices, made with the
library's routing steps). The library's draw a plan: `mirroring` (devices'
and nets' images, and the segments of nets the router routes), `planning`
(the plan's rows bottom up, turned as it says, and the nets without an
image), `building` (each row's shapes in its own coordinates), `routing`
(where straps go, the columns' x and each channel's tracks, in the plan's
orders), `stacking` (the rows' y, implants and wells) and `wiring` (the
routing's shapes once the rows are placed); `drawing` runs them (`draw`).
It was one module of 1700 lines, grown by special cases whose conventions
were only implicit; now each module's docstring says what it relies on and
guarantees (coordinates, channels' numbering, what a segment's part means,
what the mirror map promises the router, what stacking assumes of a row's
shapes), so that a change to one stage needs only that module and what it
names. The boundaries follow the data, and each module imports only those
of earlier stages, the library's none of the generator's: the routing's
dimensions are a module of their own (`dimensions`, whose `Dimensions` are
named as `mos.Dimensions` are), as drawing a mirrored row needs how far its
straps keep from the axis; `wiring` is apart from `routing`, which has no y
and whose steps the generator runs for each of up to 256 ways of turning
the rows, while wiring draws once, after stacking; the channels' tracks
(`channels`) and the crossings of mirrored nets (`crossing`, the most
intricate geometry, with its own decision below) are modules of their own;
the nets without an image are found from the planned rows, in `planning`,
and the twins among them are the generator's choice, which leaves
`mirroring` needing only a plan's rows; whether a row is in a well is
`planning`'s, as its well check, the tap checks and stacking all need it;
the checks that the generator runs on a picture before routing (the
bulks and taps, and the ports) are `validating`'s, beside that of a
channel's straps; the rules of a plan's rows that `draw` checks before
routing, the bulks, taps and ports among them, are `checking`'s, which
`validating` runs first and native placement runs too (see "The rows'
placement is a library of its own" below); and the check of the taps'
distances once the rows are placed, against the PDK's latch-up distance,
is `taps`', beside the tap rows that reach a row (`reaching`), which both
use (none of these is planning); and `__init__` holds only the
documentation and the public API (`generate`, `draw`, `parse`,
`picture_rows`, `images`, `DrawnRows`, `Line`, `Row`, `RowsPlan`,
`RowsError`). Names used across modules have no underscore; tests may use
the modules. It is a Bazel package of its own,
`//ic/ledare/layout/rows`, so that it has its own targets and tests, and
its dependencies are explicit: it draws with the layout package's `cells`
(cells, geometry, the PDK's rules, primitives and `mos`'s rows of
transistors and taps), which don't depend on it, and `layout`, and the
tests that use the engine itself, depend on it. Each module's tests are
beside it, in `<module>_test`, with the fixtures they share (PDKs,
schematics, pictures, and the generator's steps for a given way of turning
the rows, with `draw`'s routing of their plan) in the test-only `testing`;
`rows_test` tests `generate` and `draw` end to end, as `Layout.rows` runs
them, and `golden_test` pins what they draw of `testing`'s pictures (see
"The rows engine's golden test" below). When it was split out of the
module, the package drew exactly what the module did: every block's layout,
and every picture that the layout tests draw (`rows_test`,
`rows_check_test`, `layout_test`, `hierarchy_test` and `check_test`), drawn
on both PDKs before and after, gave the same shapes, pins, descriptions and
errors, and the blocks the same GDS. Of those, the golden tests that came
later pin the blocks' layouts and the pictures in `testing`, not the
pictures that those tests draw inline.
*Rejected:* one module (to change one stage meant reading the rest to find
what it relied on); the package's modules in the layout package's `cells`
library, as `rows.py` was (what the engine needs would be hidden among what
the cells need, and its tests would be the layout package's); the tests of
every stage in one `rows_test`, as they were (a stage's tests would be
apart from its module, among a thousand lines of others'); flat
`rows_*.py` modules beside `layout.py` and `mos.py` (nothing would set the
engine's internals apart from the layout package's modules, or say what the
engine's public API is); a class per stage (the stages are functions of
plain data, and objects would add state to follow without hiding any);
running the stages in `__init__` (the functions it imports would be
attributes of the package, and one named as its module, such as
`dimensions`, would hide the module); routing and wiring in one module, as
they were in the old one (the plan that is retried and the drawing that
isn't would be mixed); the crossing's geometry with the mirror maps (it
needs the routing's dimensions and the channel's tracks, which the maps
don't); the tap checks in `planning` (it would need the PDK's rules and the
drawn rows for them alone).

**The rows' placement is a library of its own, which the routing depends
on.** `//ic/ledare/layout/rows:placement` holds what native rows
(`Layout.place_rows`), routing pictures, authored routing, `techniques`,
`pinning` and `abutment` need: the plan's format (`plan`), the rows' own
rules (`checking`), `mirroring`, `planning`, `building`, `stacking`,
`taps`, `dimensions` and `native`. `:rows` holds the automatic routing
and the generator, with the package's API (`__init__`), and depends on
`:placement`, never the reverse. ty checks each target in Bazel's
sandbox, with only its dependencies' sources, so a module of
`:placement`, `techniques`, `pinning` or `abutment` that imported one of
`:rows` fails to type check. The pictures and the routing package depend
on `Layout` too, which draws with the rows engine until its routing is
deleted, so `rows:boundary_test` reads their imports instead. The reason
is the deletion: once the last block that the rows engine routes is
ported, `:rows` is deleted whole, and placement, and what it draws, stay
as they are. A placement module that imports nothing of the routing
stays whole, with what only the routing uses, which the deletion removes:
`mirroring`'s segments (`seg`, `mates`, `split_nets`, `crossing_nets`),
`planning.lost_nets` and `sides`, all of `Dimensions` but the clearance
from the axis that `building` keeps, and the plan's routing statements.
`shield_map` and `spacing_pairs` (in `mirroring`), and `dimensions` as
`techniques` uses it, are on the placement side only because `techniques`'
checks of rows-engine plans (`misplaced`, `uncleared`, `unshielded`,
`unspaced`) use them; those checks, and `pinning.unplanned`, go with the
routing. *Rejected:* deleting the routing first and fixing what breaks
(the fixes would be mixed into the largest change, and what placement
needs would be found by trial); one library, with the boundary kept by
convention (nothing would stop a placement, pictures or native module from
importing a routing module, and only the deletion would find it); the
placement modules in a package of their own (every import of them would
change, for nothing more enforced); the checks of rows-engine plans in a
routing-side target (they share `bands` and `_crossed` with the checks of
native rows beside them, which `finish` runs alike, so `techniques` and
`pinning` would be split, and those helpers shared across targets, for
code that the deletion removes).

**A row's dummies are a statement of its plan: fingers at its outer ends,
tied to its bulk, which the layout reports for LVS and the checks.** The
matching test's dummies rule asks that every finger of a moderate or
precise group have a gate beside it on both sides, and the only dummies
were the mirror bank's MD, a schematic device that the picture named at
its rows' ends, with a parameter that only the layout needs, its gate a
net that the rows routed and that steered their turning.
proposals/done/matching.md's step 6 makes dummies at a row's ends a plan option,
on which proposals/groups.md's step 8 (rows of dummies around an array)
builds. A plan's `Transistors(..., dummies=n)` (plan.proto's `uint32
dummies = 4`, 0 for none) puts n dummy fingers at each outer end of the
row's diffusion, each half's outer end in a mirrored row, so that the
halves stay mirror images; a block writes it as `row("M4 M4 | M4 M4",
dummies=1)`, and an edit as `plan.with_row(k, dummies=1)`; `row`,
`with_row` and `to_proto` refuse at once, with their line, dummies that
aren't a whole number from 0, and validation a plan that has them, with
the row's line (stage 1). The generator keeps a row's dummies and never
adds any: choosing them from a group's level would change every block
drawn from such rows, a decision of its own, with measurements across
blocks. Zero is what every row meant before, which the library's contract
fixes, and proto3 leaves it out, so a plan without dummies is stored in
the bytes it was, and every golden hash held, the blocks' and the rows
engine's; the rows engine's golden test pins six of its pictures with one
and two dummies at each end of every row on both PDKs, 24 new entries.

The library's rule, as the field draws dummies: a dummy is a finger of the
end finger's width and length, so that the end gate has a poly neighbour
of its own length and its diffusion runs on, sharing the end finger's
outer region; its sources and drains are on that region's net, so that it
conducts nothing; and its gate is on the row's bulk, so that it is off.
The region it shares with the end finger is sized as between any two
neighbouring groups on different gates, since their gates are on different
nets and their heads apart: the row's pitch, as between a group's own
gates, where the heads allow it, and longer where a head reaches past the
gates it joins (a head is a contact and its enclosure, 330 nm long on
sky130A, against a single 150 nm gate). So the dummy is at the row's pitch
on gf180mcuD and on sky130A for gates of 300 nm and more, the mirror
bank's 8 µm units among them, but at sky130A's 150 nm, where a head
reaches 90 nm past a single gate, it is 300 nm from an end group of two
fingers or more and 390 nm from one of a single finger, against the row's
280 nm (two dummies, whose head spans both, are 280 and 300 nm from them);
`drawing_test` pins those. Its own regions get no terminal: a strap on
`m1` across the tops of their pads joins them to the shared region's.
Where a row ends on its bulk, as the mirror bank's units' sources do,
every terminal of the dummy is on the bulk, and its head is tied where it
is, on `m1` round the row's end below the diffusion to its outermost
region: the dummy needs nothing routed and adds no terminal to the row.
Where a row ends on another net (an input pair's tail, a load's output)
the dummy's gate is a terminal on the bulk, routed as a gate is, to the
bulk's rail if it faces a tap row of it and to the bulk's track otherwise,
which counts when the rows are turned; the dummy loads the net with its
junctions and its gate's overlap. A row with dummies prefers to end on its
bulk: of the flips that share diffusion as often, counting the axis as
shared wherever the net there is its own image (and so its image's), the
one with the most outer ends on the bulk. Without that the mirror bank's
rows ended on their outputs' drains, as the flips' old preference for a
source at the axis put the units' sources there, and every dummy's gate
was routed. So a row may end on its bulk only because it has dummies, and
its terminals then differ from what they are without them (the mirror
bank's top row ends on `outd` without dummies and on `vss` with them).
Rows without dummies keep the old preference, so nothing they draw moved.

The layout reports the dummies, as the schematic doesn't have them: the
rows give them (`DrawnRows.dummies`, those of one size on one set of nets
as one MOSFET with their fingers added up), `finish` names them `dummy1`,
`dummy2`, ..., skipping the module's devices' and instances' names, and
the cell keeps them (`Cell.dummies`, cell.proto's `repeated Device dummies
= 4` in `Geometry`), so that a placed block's dummies come with its cell,
from a cache too. LVS compares the layout with the circuit as drawn: the
schematic's netlist with each cell's dummies added to its module's
subcircuit (`dummies.netlist`), which `ledare_block`'s layout writes from
the cell, beside the cell as data (`<block>_<pdk>_cells.binpb`). LVS then
checks the dummies as it checks every device, by their connections and
sizes, in the netlist that Magic extracts, which stays as extracted; it
needs nothing of the PDKs' netgen setups; and post-layout simulation has
the dummies from extraction, as what they are, devices that stay off and
load the nets they share. The extraction's names check takes an extracted
device on a reported dummy's nets as that dummy, through the instances'
connections in a placed block, and reports a dummy that isn't extracted
and a device that is "no schematic device or dummy". The fingers'
recognition takes a channel on a reported dummy's nets as a dummy finger
(`Finger.dummy`), dummies on one set of nets told apart by their size,
and checks each dummy's count as it checks a device's; the matching
test's dummies rule counts their gates as neighbours, its diffusion
lengths their diffusion, and compactness lets them into an array as it
does the schematic's. The places of a block's fingers for simulations
under a gradient (`places.py`) leave dummies out: the schematic has none
to shift before layout, and after it the device in a dummy's channel
must be that dummy, on its nets, and stays as it is, off. `finish`
checks them from the drawn cell (`techniques.undummied`): each row of
transistors has as many at each outer end of its band as its plan
states, none where it states none: the outermost fingers, their gates on
the row's bulk, their diffusion of one net, the innermost sharing it with
the next finger in, which is the end device's, with its gate and its
source and drain. `rows_check_test`'s new cases, rows that end on their
bulk, rows that end on other nets, and rows of one finger that end on
the bulk at one end and on a drain at the other, mirrored and not, with
one and two dummies at each end, pass DRC, LVS and the names check on
both PDKs, and the mirrored ones the symmetry test.

Dummies at a row's ends don't reach every diffusion end that the rule
finds: at an axis where the halves' nets differ (the StrongARM's NMOS
latch, the low-offset OTA's load on GF180MCU, a quad of a finger a
place), and beside a neighbour of another width (the double tail's pair
beside its tail, the StrongARM's PMOS latch on GF180MCU). Those stay
listed in `known_mismatches`. And no block but the mirror bank chooses
them yet: with a dummy at each end of every row (a scratch probe on the
blocks' parameters), the current mirror's row, which ends on `vss`, meets
the dummies rule and brings its diffusion lengths from 68 to 30 % apart
on SKY130 (−5.8 % to −1.5 % of the ratio, by proposals/done/matching.md's
measure), but its cell is 31 % larger, past its area limit of a quarter
more; the OTAs', the Miller OTA's, the preamplifier's, the comparators'
and the folded cascode's rows end on tails, drains and bias nets, so
their dummies' gates are routed, which turns rows otherwise in all of
them but the low-offset OTA and the folded cascode, and the cells are
3.3 to 51 % larger (the Miller OTA's 3.3 % on sky130A and 3.4 % on
gf180mcuD, the others' 8 % or more). Each is a trade-off for a sweep
after layout, which the blocks' `known_mismatches` now say.
*Rejected:* a dummy whose head is off its gate's centre, on the side
away from the end finger, or above the diffusion, so that the region it
shares is always the row's pitch (off-centre, it gains 20 nm beside an
end group of two fingers or more on sky130A at 150 nm, and leaves 300 nm
beside one of a single finger, whose own head reaches towards the dummy;
above the diffusion, it sits among the sources' and drains' straps, a
geometry that no row has had through DRC; and the difference is that
between any two groups on different gates in the same rows); a dummy's
gate on its own sources' and drains' net, so that every dummy is tied
where it is (on another net than the bulk its gate
would load that net with its channel's capacitance to the bulk, and the
matching test, as practitioners, takes a dummy to be off by its gate on
the bulk); a dummy's outer region on the bulk, as the field ties a dummy
that stands apart (beside a region on another net, it would be an off
transistor from that net to the bulk, leaking, more so when hot, and a
terminal of the bulk on the row's other side); its outer region left
without contacts (a net of one terminal, which LVS and the names check
flag, and a node that charges); every dummy's gate routed, as MD's was
(the dummies would steer the turning where they need not: the mirror
bank's rows turned by MD's gates are what its layout now states as its
rows' turning, and the in-place ties give the same results); dummies
shorter than the end finger (less area, 1 µm dummies making the mirror
bank's array 20 % narrower, but a gate pitch and a diffusion's stress
that differ from the row's, its end units' outer fingers having 2.0
rather than 9.0 µm of diffusion beyond their gates; a later option, as
the field draws dummies like the devices beside them); naming a dummy
by the device beside it (two ends of
different devices on one set of nets would be two names for parallel
devices); the dummies in the schematic, as MD (a part and a parameter
that only the layout needs, simulated before layout); netgen told to
ignore them (its setups are the PDKs', for every block; ignoring devices
whose terminals are all on one net would leave out those at a row that
ends on another net, and hide a device drawn there by mistake); removing
them from the extracted netlist before LVS (LVS would no longer compare
what Magic extracted, and post-layout simulation would need its own
netlist); marking them in the GDS (neither Magic nor netgen reads such a
mark, and the cell's data is where Ledare keeps what a layout drew);
reporting them only in `Layout.drawn` (a placed block comes from a
cache as a cell, and a parent's LVS needs its children's dummies).

## Routing about the axis

**Symmetric rows mirror nets, and nets that cross the axis cross above the
rows.** In a row with `|`, each half is drawn from its own transistors and
the right one is mirrored, and each net is routed as its image is, so
mirror images get the same parasitics: their tracks share an index, their
columns are at x and -x. A net with terminals on both sides whose image is
another net (a latch's cross-coupled outputs) is routed on each side
separately, to a column on that side, and the two columns are joined in
the channel above the rows, where the two nets cross (see below): apart
from nets with no image (below), that is the only place whose shapes aren't
mirror images. (A net on both sides whose image is on one side only, its
other terminals being in a row that isn't mirrored, has nothing to cross:
one track joins its two columns.) Straps and columns of mirror images keep
far enough from the axis for their tracks to share an index, and so do
tracks lengthened for the minimum area of `m2`, and vias that straps
share are at their middle rounded towards the axis. The first version
routed each net across both halves; the StrongARM on GF180MCU then had a
systematic offset of 8 mV at a common mode of 0.8 of the supply, and
decided wrongly with 5 mV inputs; with this, it measured 0 (to within the
measurement's ±1 mV) at 0.5 and 2 mV at 0.8, and with its outputs' crossing
below, 0 at both. Above the rows is where the generator still crosses
every pair; a plan may name another channel (see "A pair crosses the axis
in the channel that its plan names").

**Nets that cross the axis cross on four `m2` tracks, between two that are
mirror images.** Two nets that swap sides can't be mirror images of each
other where they cross the axis: the axis is its own image, so both would
have to cross it at the same places on the same layers. Crossing once, on
two tracks at different distances from the rail of the tap row below, gave
the StrongARM's outputs up to 16 % different capacitances to vdd and to
vss. So each pair crosses on four tracks of its own: one net runs on the
lowest from its left column to just short of the axis, steps up to the
second track there and runs on it across the axis to its right column; the
other does the same turned half a turn, from its right column on the
highest track, down to the third just right of the axis and across it to
its left column. Each also runs on the other's tracks from its columns
towards the axis, ending clear of the other's step, so that each side's
column meets the tracks its mirror image's does. Neither passes the other
(each crosses the axis on a track of its own), so it is all `m2`. The four
tracks turned half a turn, with the nets swapped, are their own image, and
the lowest and highest, next to whatever is below and above the crossing,
are mirror images, apart by `m2`'s spacing at the axis; only the middle two
and the steps aren't, and they are a track further from what is below and
above. Columns of nets that cross keep 0.89 µm (GF180MCU) and 0.675 µm
(SKY130) from the axis, for the tracks that end short of the other net's
step to reach them. The outputs' capacitances then differ by at most 0.50
(GF180MCU, to vss) and 0.36 (SKY130, to vdd) of the symmetry test's
tolerance, and in `rows_check_test`'s cases (a latch, a latch below its
resets, so that the clock's track is just below the crossing, a
cross-coupled quad, and two quads sharing their loads, with three pairs
crossing) by at most 0.51 (GF180MCU, between the clock and an output in
the latch below its resets). In the preamplifier's rows-engine layout
(`ic/blocks/preamp`, drawn from a picture since), a cross-coupled quad
whose inputs and outputs both crossed above its top tap row, they differed
by at most 0.58 (GF180MCU), in the inputs' capacitances to vdd: the
inputs' crossing was the lower one, next to the tap row's rail. Several
pairs cross one above the other, each on four tracks of its own, so that
each net's two tracks are as near its image's as can be (see
"A net that crosses the axis has one pin", next). That was rejected while
the crossings passed under each other on `m1`, when the pairs' couplings
to each other differed by up to 0.83 of the tolerance; on four `m2`
tracks, each pair's lowest and highest tracks are mirror images, so pairs
next to each other couple as mirror images (in the two quads, with three
pairs, within the 0.51 above). The cost is the four
tracks per pair: 1.0 fF (GF180MCU) and 0.7 fF (SKY130) more capacitance on
each of the StrongARM's outputs, almost all of it between them, and
decisions 7 to 10 % (GF180MCU) and 4 to 7 % (SKY130) slower post-layout,
than with one crossing; in the preamplifier, with the sizes it first had,
1.5 % (GF180MCU) and 3 % (SKY130) of the post-layout bandwidth.
*Rejected:* one crossing (above); a crossing on two tracks that twists at
the axis, each net on the lower track on one side and on the upper one on
the other, which leaves one net to pass under the other on `m1` between
vias either side of the axis (`m1`, nearer the substrate, has twice the
capacitance per area of `m2` on GF180MCU: the outputs differed by 0.11 fF
to vss, 6.1 times the tolerance, whichever track the `m1` ran along, and
by 0.09 fF, 4.3 times, on SKY130); two such crossings joined in parallel,
the second the first turned half a turn with the nets swapped, so that
each net passes under the other once (how they crossed at first: the
StrongARM passed, but the lowest and highest tracks each had one net's
`m2` across the axis, so that a net just below the crossing coupled more to
one than to the other, 1.2 times the tolerance on SKY130 for the clock in
the latch below its resets and for the loads' gates in the quads; it cost
1.2 fF on SKY130's outputs, and decisions up to 14 % slower; and its
variants were worse: the second crossing the first's mirror image rather
than turned, 1.1 to 1.9 times the tolerance, or only near the axis, 0.65
of the resistance's tolerance for as much capacitance); `m3` for one net's
crossing (ports' columns run through the channel, such as the StrongARM's
clock on the axis on GF180MCU and its inputs' 0.58 µm from it on SKY130);
a spare track between the crossing and the tracks below it instead (it
only weakens the coupling to what is below the crossing, for a track too);
several pairs' crossings nested, each pair's outer tracks as far below and
above the middle of them all as its inner ones, so that turning them all
half a turn turns each pair's crossing into itself (how they crossed while
both columns of a port that crosses were pins; with one pin, an outer
pair's nets join their columns six tracks apart, and in
`rows_check_test`'s quads their resistances differed by 2.35 ohms on
GF180MCU, more than the tolerance); three tracks (both nets would cross
the axis on the middle one); eight tracks per pair in a common-centroid
order, which would cancel what is below and above to first order (what
remains is already well within the tolerance).

**A net that crosses the axis has one pin.** A port whose net crosses its
image has a column on each side of the axis, joined by the crossing above
the rows. Both columns were pins over the whole height of the cell, but a
parent needs only one: `connect`'s `m4` wire reaches a full-height column
at any height, and the second only added capacitance, an `m3` column over
the whole cell beside those of the other nets that cross, near the axis.
So only one column is the pin, over the whole height: the left one of the
net whose name comes first, and the right one of its image, so that the
pins are mirror images. The other spans the channels it joins and the
crossing. It is still placed among the ports' columns, as if it spanned
the cell: placed after them, by its shorter extent, it moved the
preamplifier's columns on SKY130 so that a channel needed another track,
which put its upper quad row 15.35 µm from its tap, past the 15 µm
latch-up distance.

Each output of the preamplifier on GF180MCU had 10.5 fF of wiring
(extracted with each kind of wiring cut off at its vias, as a node of its
own), against 4.8 fF in a plain pair (`M1 | M2`): 5.2 fF on its two
columns, 1.0 fF on the crossing's tracks (0.42 fF of it to the other
output), 1.0 fF on its other tracks and 3.3 fF on its straps and in the
rows. The second pin was 1.45 fF of it: with one pin, 9.1 fF, and the
worst post-layout bandwidth was 404 MHz rather than 398 (a plain pair's:
413). On SKY130, with the sizes the preamplifier first had there, 12.3 fF
rather than 13.4 fF, and 700 MHz rather than 677 (a plain pair's: 821):
there the quad's own wiring costs most, as each side of each channel has
tracks of both outputs, 2.4 fF between them. The StrongARM's outputs have
5.3 fF rather than 6.4 fF (GF180MCU) and 6.6 fF rather than 8.0 fF
(SKY130), 2.0 and 2.1 fF of it between them rather than 2.9 and 3.3.

With one pin, the path from a side's terminals to the pin, or to the other
side's terminals, passes through the crossing, which isn't a mirror image:
one net joins its columns on the lower two of the pair's four tracks and
the other on the upper two, so their resistances differ by the `m3`
between, at least four track pitches: on GF180MCU 0.78 to 0.79 ohms, 0.46
of the tolerance in the preamplifier and 0.36 in the StrongARM, and on
SKY130 0.26 to 0.30 ohms, 0.13 of the tolerance in the preamplifier (with
the sizes it first had there) and 0.03 in the StrongARM. With two pins,
Magic's extraction made a net's pins one node, which hid the difference.
That is why pairs no longer nest (see the previous entry).

*Rejected:* both pins (above); pins only over the columns' own extent, not
the cell's (each output of the preamplifier 8.0 fF on GF180MCU, and
410 MHz, and 716 MHz on SKY130; but `connect` needs a height where all the
pins it joins are, which only full-height pins guarantee, and only the
block's author or its parent knows where it will be joined; since !49 the
schematic says where, and a plan may make a pin reach only that edge, see
"A port's pins reach over the cell's height, or from what they join to one
edge"); the crossing in the channel nearest the rows that use its nets,
rather than above the rows, as the engine's rule (between the quad's rows,
it pushed the upper row past the latch-up distance from its tap, 21.85 µm
on GF180MCU, and 18.6 µm on SKY130 with only the inputs' crossing there;
between the quad and the loads, the outputs' crossing next to their own
tracks coupled them more, 1.6 fF rather than 0.9 fF between the outputs,
for the same bandwidth; just below the top tap row, 9.1 fF as above it:
with one full-height pin per net, the crossing's channel changes only how
far the other column reaches; a plan may now name the channel, which a
block chooses and a sweep measures: see "A pair crosses the axis in the
channel that its plan names"); the other side's column as the pin (9.4 fF
rather than 9.1 on GF180MCU, 12.2 rather than 12.3 on SKY130: neither is
better on both).

**Nets whose terminals mirror to more than one net are routed as they
come.** A current-mirror load with the diode on one side, such as a
five-transistor OTA's `M3 | M4`, has the same gate net on both sides (`x`)
but different drain nets (`x` and `out`), so `x` would mirror to both `x`
and `out`. Such a net has no image, nor have the nets it would mirror to:
the transistors are still drawn half by half and mirrored, but those nets'
straps go where their terminals are, and `describe()` lists them as "not
mirrored"; their columns and tracks are placed so that the nets with
images keep the same around them on both sides, where they can (see the
next two entries). The rest of the picture keeps its symmetry, and the
pair is still checked to be of one size. *Rejected:* refusing such
pictures, as the first version did (the right half was the left one's
shapes with each net replaced by its image, which can't map one net to
two): an OTA's load then had to be a centred row, `M3 M4`, outside the
picture's symmetry.

**Two nets without an image that the picture mirrors only to each other are
twins, whose columns and tracks are mirror images.** In the OTA, the load's
drains map `x` and `out` to each other, and its gates map `x` to itself:
nothing else. Such lost nets are twins (`generating.twin_nets`). The router
places their columns as it does mirror images', at x and -x, on the sides
of their terminals, both over the places that either joins, or over the
whole cell if either is a port, as `out` is: `x`'s column runs over the
whole height, as `out`'s pin does. It makes their tracks in each channel
mirror images of each other too, on one index: each reaches as far as the
other's image, short of the other by the space of "m2" where both reach the
axis, and where only one has terminals in a channel, the other has a track
there from its column. The lost nets of a larger group (a net that would
mirror to two others, and those two) have no twin, and their columns go
where their terminals are.

Placed where their terminals are, the OTA's twins' columns broke the
symmetry of what the nets with images have beside them: `out`'s, a
full-height pin, ran a column pitch outside `inn`'s column, with nothing
beside `inp`'s, so `inn` had 7 % less capacitance to vss than `inp`, 5.4
(GF180MCU) and 5.6 (SKY130) times the symmetry test's tolerance, and a
quarter to a third less to vdd. With twins, the OTA's 70 parasitics match
within 0.004 (GF180MCU) and 0.001 (SKY130) of the tolerance, and
`rows_check_test`'s case of its picture (`mirror_load`), which differed by
11 and 16 times the tolerance, within 0.02. Twins' tracks matter where only
one twin has terminals in a channel: in a telescopic OTA
(`rows_check_test`'s `cascode`), the load's gates, on `x`, are alone in
their channel, and `x`'s track from them to its column ran under `inp`'s
column, with nothing under `inn`'s, until `out` had a track there too:
`inn`'s and `inp`'s capacitances to the cascodes' gates differed by 0.64
(GF180MCU) and 1.02 (SKY130) times the tolerance, and now by 0.02 and
0.001. The cost, on the OTA: `x` has 1.06 fF (GF180MCU) and 1.34 fF
(SKY130) more capacitance, 12 % and 10 %, nearly all from its column over
the whole height, `out` 0.23 and 0.33 fF more, from its track reaching the
axis, and `inp` 0.32 and 0.37 fF more, as much as `inn` has. Post-layout,
at tt and 27 °C, its unity-gain frequency is 0.98 % (GF180MCU) and 1.59 %
(SKY130) below the schematic's, against 0.90 % and 1.49 % before, and its
phase margin 0.64° and 0.75° lower, against 0.55° and 0.66°; the worst
cases over the spec's conditions fall by 0.010 and 0.015 MHz and by 0.1°.

Twins whose tracks in a channel overlap, as when each has a terminal on
the other's side, can't share an index, and the lost nets of a larger group
have no twin; their tracks are the next entry's.

*Rejected:* taking every lost net for its own image, with a column on the
axis or a pair either side (symmetric by construction, and the OTA passes,
within 0.64 and 0.78 of the tolerance; but each of `x`'s and `out`'s tracks
then runs to both sides, so they no longer share one, the cell is 1.2 and
0.9 µm taller, and the unity-gain frequency at tt is 1.49 % and 2.27 %
below the schematic's); twins' columns at x and -x over their own places
(`x`'s only in the load's channels, so that below them `out`'s pin was
still alone beside `inn`'s: 4.8 and 4.9 times the tolerance); keeping lost
nets' columns away from those of nets with images (two column pitches away,
`inn`'s and `inp`'s capacitances to vss still differed by 5.1 times the
tolerance on both PDKs, and at six pitches, 3.4 and 3.8 µm, by 4.0 and
3.2 times: a full-height column's field reaches far); pairing the nets of a
larger group (which two pair is arbitrary); taking the nets of a larger
group for their own images, with columns either side of the axis (in
`rows_check_test`'s case of one, where x's two drains mirror to y's and
z's, the nets with images differed by up to 1.24 times the tolerance on
GF180MCU and 0.92 on SKY130, against 0.60 and 0.70 with columns where their
terminals are: each of the three nets then has a track across the axis, and
mirrored drains' straps reach different ones; the next entry gives lost
nets' tracks across the axis too, but keeps them beyond the others' tracks,
and `no_twins_n` differs by 0.05 and 0.08); mirroring twins' columns but
not their tracks (the OTA passes, within 0.018 and 0.036 of the tolerance,
and its output has 0.23 and 0.33 fF less, but the telescopic OTA fails on
SKY130, and in an OTA with a second stage below it, whose gate only the
output's track reaches, the inputs differed by up to 0.26 of the tolerance,
against 0.000 with `x`'s track there); giving a twin a track only in a
channel where it has none and the other has one (as good as the rule
chosen, within 0.04 of the tolerance, in every picture measured, and the
OTA's output has the 0.23 and 0.33 fF less, but twins' tracks in a channel
where both have one are then mirror images only as far as their terminals
happen to be, and whether a column of a net with an image passes over the
difference depends on the picture).

**Lost nets' tracks that can't be mirror images of others' are their own,
and keep to one side of the others where the straps let them.** Twins'
tracks in a channel can't share an index where they would overlap, as when
each has a terminal on the other's side, and a lost net without a twin has
no track to share one with. Where their terminals put them, such a track
ran beside one of a mirrored pair's tracks and not the other's. In
`rows_check_test`'s `crossed_gates`, an OTA whose `x` and `out` also drive
the gates of a mirrored pair between the input pair and the tail, crossed,
`out`'s track ran above `inn`'s and not `inp`'s, and `x`'s below `inp`'s
and not `inn`'s: their capacitances to vss differed by 1.41 times the
tolerance on SKY130 (0.54 on GF180MCU, which passes). In `above_no_twins`,
an OTA above `no_twins`' row, `x`'s column over the whole height moves the
columns beside it outwards, and a lost net's track ended beside `a`'s and
nowhere near `b`'s: 1.04 times the tolerance on GF180MCU, and `p`'s and
`q`'s 2.75 times on SKY130.

So each such track reaches across its reach and its mirror image
(overlapping twins', across both's), and is its own image. Its straps
still end at different heights where their images' don't, so where its
straps in the channel (both twins' together, for overlapping twins) all
come from one row, it gets a tier (`generating`)
that keeps it to one side of the tracks of nets with images: overlapping
twins' next to that row, so that the step between their straps' ends is
clear of the others' tracks; a lost net's without a twin beyond the
others, away from that row, so that its straps pass the others' tracks and
run beside the straps of that row's nets with images their whole length,
alike on both sides. Where a lost net's track without a twin gets a tier,
the tracks and straps of nets with images then have the same beside them
on both sides by construction, wherever its terminals are, and the sides
differ only in where its straps end. That is what buys the margin over
the tiers alone (see *Rejected*).

The straps come first, and the tiers order only what they leave free. Each
index takes, of the tracks whose straps let them go on it, those of the
lowest rank: the lowest tier of the track and of the tracks that the
straps put above it, directly or through others, then its own tier. So the
tracks on one index are of one tier, and a track is below one of a lower
tier only where the straps put it below a track of that tier or lower. In
`above_no_twins`, between the tail and the row below it, `t`'s straps from
above meet `u`'s and `y`'s from below, so those lost nets' tracks are
below `t`'s; `z`'s straps meet none from above, and its track is above
`t`'s. In 162 pictures, which make 147 distinct layouts on each PDK
(`rows_check_test`'s 35, 71 like those below, and 56 written in review to
break the change), no track is below
one of a lower tier unless the straps put it below that very one, and no
channel has more tracks than with the first version's order (see
*Rejected*). Tracks of different tiers don't share an index even where
they don't overlap, so that a tier's tracks stay beyond the others'. That
costs tracks: letting the other tracks that the straps let go on an index
fill it after the lowest rank's would save 5 tracks in 5 of the 147
layouts on SKY130, and 23 in 22 on GF180MCU, among them `crossed_gates`'
extra one and one each in `gap_n` and `gap_p`. But a track is then below
one of a lower tier that the straps don't put there in 3 and 24 of them,
and the margins shrink. On GF180MCU, `crossed_gates` differs by 0.54 of
the tolerance, as it did before, rather than 0.20, other crossed pairs by
0.42 to 0.63 rather than about 0.08 to 0.26, and `above_no_twins` and
other OTAs above a row of lost nets by up to 0.87 rather than 0.47; an OTA
below a row of PMOS lost nets fails, by 1.15 times rather than 0.24 (0.77
rather than 0.11 with its nets internal). On SKY130, two crossed OTAs
differ by 0.34 rather than 0.16, and the worst of the 6 layouts that
change by 0.35 rather than 0.27. `gap_n` and `gap_p` stay within 0.001.

In units of the tolerance, SKY130's figure first and GF180MCU's second,
here and below: `crossed_gates` now differs by 0.08 and 0.20; `no_twins_n`
by 0.08 and 0.05 (0.70 and 0.60 before); `no_twins_p` by 0.50 and 0.52, as
before, in a capacitance to the substrate or the n-well (between nets
alone, by 0.43 and 0.40, against 0.32 and 0.32 before);
`above_no_twins` by 0.38 and 0.47, in `c`'s and `e`'s capacitances to `t`:
their columns, over the whole height, pass the OTA's twins' tracks where
those leave the space of "m2" at the axis (with `c` and `e` internal, so
that their columns stay in their row, 0.12 and 0.06, against 4.10 and 3.28
before); and `gap_n` and `gap_p`, a mirrored row in which a lost net drains
the devices either side of `p`'s on one side, and two others those either
side of `q`'s on the other, by 0.000 (2.01 and 1.98, and 1.89 and 1.75,
before). Of 61 pictures of these kinds (crossed pairs of several sizes and
places, OTAs above and below rows of lost nets of either polarity, their
nets ports or not), 14 of the 122 layouts on both PDKs failed, up to 2.75
times the tolerance, and none of them do now; the worst of them, 0.97
(0.97 before too), is a crossed pair beside another mirrored pair, whose
straps run beside the twins', which end a track apart, and of those 122
only two are worse by more than 0.02, each from 0.06 to 0.08. That holds
for those pictures. Of the 56 written in review, none that passed fails
now, but some that failed already fail by more: `no_twins`' row below a
mirrored PMOS pair of three fingers, from 6.6 to 11.0 times on GF180MCU
(now in the pair's gates' capacitances to `y`), and a lost row above a
centred row whose gate is a lost net, from 12.7 to 15.1 times on SKY130. No
block's layout changes: the OTA's twins don't overlap, and it has no other
lost nets. In `rows_check_test`, `no_twins` changes, and `unalike` on
GF180MCU, where its twins overlap.

That isn't every picture. Lost nets' columns without a twin still go where
their terminals are, and nothing keeps them from standing beside one net
of a mirrored pair's columns and not the other's: with a mirrored pair
`N7 | N8` at the ends of `no_twins`' row, `x`'s column ran beside `m`'s
and not `o`'s, which made their capacitances to `x` differ by 24.8 times
the tolerance on GF180MCU (29.3 before). A lost net's track whose straps
in a channel come from both rows gets no tier, and still goes among the
others. And `no_twins`' row on top of a latch, its lost nets' tracks in
the channel where the latch's nets cross, differs by 1.08 times on SKY130
(6.99 before). `layout.md` lists this as a limit.

The cost is the tracks across the axis, and the tiers' order: `no_twins`
is 31 % and 32 % taller (`no_twins_p` 30 % on SKY130), and 7 % and 3 to
5 % wider, since a lost net's track reaches as far as its column's mirror
image, beyond the rows where the column is outside them; its `x`, `y` and
`z` have 80 to 108 % and 95 to 112 % more capacitance (1.1 to 2.4 fF and
0.97 to 2.0 fF), and its nets with images 0.15 to 0.22 fF and 0.09 to
0.19 fF more; `above_no_twins` is 9 % and 3 % taller, and its lost nets
have 54 to 58 % and 5 to 62 % more; `crossed_gates` is as large on SKY130,
but on GF180MCU one track, 0.61 µm (3.5 %), taller: the overlapping twins'
tier puts `inp`'s and `inn`'s tracks above theirs in the channel between
the input pair and the crossed pair, on a third index, where before they
shared `out`'s; its `x` and `out` are within 0.33 fF (6 %) of what they
had.

*Rejected:* tracks across their reach and its image, but on the indices
where they come (overlapping twins' pass but for the step at their straps'
ends, up to 0.63 of the tolerance on GF180MCU beside the inputs' tracks,
against 0.08 with the tiers; but 10 of the 122 layouts fail, up to 2.05
times, among them `no_twins_n` and `no_twins_p` on GF180MCU, by 1.20 and
1.19 times (0.85 and 0.82 on SKY130), where mirrored drains' straps run
beside lost nets' straps that end at different heights); tracks beyond the
others, but only as far as their terminals reach (cheaper, `no_twins` 10 %
and 11 % taller rather than 31 % and 32 %, and its lost nets 4 to 8 % and
6 to 11 % more capacitance rather than 80 to 112 %; but where a lost net's
terminals on one side reach past a pair's track and its images' on the
other don't, its track covers one of the pair's tracks and not the
other's. `gap_n` fails by 3.5 times the tolerance on SKY130 and 4.3 on
GF180MCU, and `gap_p` by 3.7 and 4.5, worse than before; of 24 pictures
of that kind, of several sizes and some with their nets ports, 20 and 23
fail, by up to 16.5 and 21.4 times, and the tracks across the axis pass
them all. `above_no_twins` fails by 1.73 on GF180MCU, where `t`'s straps
hold `u`'s track below `t`'s, over 1.98 µm of `p`'s 3.18 µm and none of
`q`'s (0.78 on SKY130), and so do OTAs above and below a row of PMOS lost
nets, its nets internal, by 1.21 and 1.12: 3 of the 122 layouts fail, all
on GF180MCU, none with the tracks across the axis); lost nets' tracks
without a twin next to the row of their straps, as twins' are (9 of the
122 fail, up to 1.29 times, on GF180MCU); overlapping twins' tracks beyond
the others, as lost nets' without a twin are (`crossed_gates` differs by
0.40 and 0.53 of the tolerance rather than 0.08 and 0.20); taking, of the
tracks that the straps let go on the next index, those of the lowest tier,
as the first version did (a track that the straps hold back then lets
tracks of other tiers take the indices below it, and of ready tracks of
one tier the one furthest left goes first, so in `above_no_twins` `z`'s
track was below `t`'s with nothing holding it there, and so were tracks in
9 and 10 of the 147 layouts; its figures were about the same, 0.37 and
0.47 in `above_no_twins`, and 0.04 and 0.06 with `c` and `e` internal,
against 0.12 and 0.06, but which tiers it kept apart depended on which
tracks the straps let go first, which nothing stated); ranking a track by
its own tier before the lowest tier that waits for it, by the lowest tier
of only the tracks that the straps put directly above it, or by the lowest
tier of the tracks that wait for it, leaving out its own (no case of
`rows_check_test` changes, but each can put a track below one of a lower
tier that the straps don't put it below; `channels_test` has a channel of
each, and checks the rule on random channels with tiers); routing
overlapping twins apart on each side and crossing them above the rows, as
nets that cross the axis are (the load's gates are `x` on both sides, so
`x`'s left side would still have no image, and it costs four more tracks);
drawing the shorter of two twins' mirrored straps on as far as the other's
(not tried: it must stop short of straps from the other row, which the
channel's order doesn't know).

**Mirror images' columns are on the side of both's terminals off the
axis, and each side of a split net has its column on its side.** The
router puts a pair of mirror images' columns at x and -x, the one whose
terminals off the axis (its own and its image's mirrored, as twins' are)
are mostly right of it on the right. Terminals in rows that aren't
mirrored have no image, and a centred row's gates on the axis are on
neither side, as for `split_nets`. At first the median of the first one's
own terminals decided: a net with a drain right of the axis and the gates
of two centred rows went left, and its image right, so that both their
tracks above the pair crossed the axis to their columns, overlapped, and
couldn't share an index. And a side of a net routed on each side apart
whose image is on one side only, so that it has no column to be the
mirror image of, took the nearest free x to its terminals, across the
axis if a column was in the way. The rows engine's unit tests found both
when it was split into modules. Neither changed any block's layout or any
picture that the layout tests draw. Of 600 random pictures per PDK, two
to four rows of NMOS transistors mirrored or centred on random nets, each
routed its first 16 ways, 165 (GF180MCU) and 156 (SKY130) of about 5000
ways put a side's column across the axis; routed the first way that
routes, as `draw` does, the sides changed in 7 pictures on each PDK, and
the split nets' columns in 13 and 12.
*Rejected:* the middle of both's terminals for the column's distance from
the axis too, as twins have it (it moved columns in 50 and 55 of the 600
pictures, and outwards: the outermost columns 6.4 and 5.8 µm further out,
added over them); each one's own terminals off the axis (as good on random
pictures, but which of the two decides then depends on their names
wherever their terminals disagree; with both's, only where those off the
axis are as many on each side).

**A column whose image has none keeps to the side of both's terminals.** A
net whose image has no column (the image is in one place, and the net in
more, or a port) is placed by its own terminals, but kept on the side of
both's terminals off the axis where those are all on one side, and at
least `routing.axis` from it, as mirror images' columns are. Placed by its own terminals alone, it
went across the axis where a column was in the way or a centred row's gate
pulled it there, and its track then reached past its image's, so the two
couldn't share an index. Random pictures found it. It changes no block's
layout or picture of the layout tests; of the 600 random pictures above,
routed the first way that routes, it changes 35 (GF180MCU) and 17
(SKY130), with 14 and 9 fewer tracks, and the outermost columns 4.6 and
3.8 µm further out, added over them; in their first 16 ways, 46 and 29
fewer of the 199 and 271 pairs of mirror images' tracks are on two
indices.
*Rejected:* keeping it on its side, but not as far from the axis as mirror
images' columns (5 and 2 more tracks, and on GF180MCU 3 more pairs of
mirror images' tracks on two indices).

**Mirror images whose tracks would overlap are ordered as two tracks.** A
channel's mirror images share a track index unless their tracks overlap
(as when an unmirrored terminal on the axis is one's), and then each is
ordered as any other track is. `assign_tracks` used to keep such a pair
as one until it was next to be put on an index of its own, so a pair
whose two tracks had to be one below and one above a third was never
next, and the channel was an error though the three had an order: in 14
(GF180MCU) and 19 (SKY130) of the random pictures' 5000 ways, so that 2
and 4 of them were turned a costlier way. Splitting the pair before
ordering removes those errors and the special case; it changes the
indices in 34 and 32 pictures, with 17 and 15 fewer tracks in all than
splitting a pair only when the channel can't be ordered otherwise. An
error names only the tracks whose straps cross each other's (that would
have to be above themselves), not those that only have to be above them,
which it named too.
*Rejected:* splitting a pair only when no track is ready to be put on an
index (it changes only the pictures that were errors, but keeps the
special case, and gives the channels more tracks).

**A pair crosses the axis in the channel that its plan names.** Every pair
of nets that cross the axis crossed in the channel above the top row
("Symmetric rows mirror nets, and nets that cross the axis cross above the
rows"), which suits nets in the upper rows, as the preamplifier's outputs
are, and costs nets in the lower rows a column on each side up past every
row above them. It is one of the reasons that the StrongARM and the double
tail gave for drawing plain pairs rather than the cross-coupled quads that
their designers wanted (!33/3, !36/1); the sweep below measures how much
of the quads' cost it was. Letting a plan name the channel is the groups
proposal's step 2 (!46), which !56 builds. So a plan states each
crossing's channel, `Crossing(..., channel=k)`, numbered from the top as a
plan numbers channels (plan.proto's `uint32 channel = 5`), and a block's
items place it: `crossing("inp")` between two rows is a `CrossingPlace`, a
partial plan's row (`PartialRow`) but no row, which `generating.complete`
makes the plan's `Crossing` of the pair that `inp` is in, in the channel
where the item stands (after k rows, channel k), with the rising net,
style and pins that the item gives, or the generator's; a completed plan's
crossing moves with `plan.crossing(net, channel=k)`. The channel defaults
to 0, where every crossing was, which the library's contract fixes, so
that a plan that names no channel draws what it drew, and one whose
crossings are all in channel 0 is stored in the bytes it was, as proto3
leaves a zero out: every golden hash held, the blocks' and the rows
engine's. A plan lists its crossings from the lowest up across channels,
as a channel's crossings stand one above the other in the plan's order: a
crossing in a lower channel (a higher number) before any in a higher one.
Validation refuses a channel that the plan doesn't have and crossings out
of that order (stage 2). The edit `crossing(net, channel=)` keeps the
order by sorting the crossings by channel, each keeping its place among
those of its channel, as it names one crossing and not its place among the
others; `crossings_from_bottom`, which names every crossing's place,
refuses at once, with its line, an order that names a crossing before one
of a lower channel, as that is wrong whatever the schematic ("Edits check
at once what they can without the schematic"), rather than sort it into an
order other than the one it names. Of two places in one channel the higher
one's pair crosses above; the generator puts the pairs that no item places
in channel 0, in the order of their names, below any that an item puts
there, and refuses, after the place's line and before it tries any
turning, a place whose net crosses nothing, a second place for one pair
and a rising net outside the pair. A place in channel 0 is an item written
above the top row, and the items read from the top down, so it stands
above what the generator adds to that channel; and the pairs that no item
places keep the tracks next to the top row that they have without it, so
placing one pair in channel 0 moves no other pair's crossing up. A place
left among a plan's rows, which only code that ty doesn't check can leave
there, is the rows stage's one problem, as every other rule would count it
as a row, and `to_proto` refuses it.

The library's rule: each pair on four tracks of its own above its
channel's other tracks, as above the rows, with each side's column
joining it there (`routing.crossed`), so that a pair that crosses next to
its nets has columns as long as its places need. In a channel between two
rows, the straps of the row above, and those of the row below to the rail
of a tap row above, pass the crossing on `m1`, under its `m2`, to their
tracks or rails below it. Away from the axis a strap passes one net on
both middle tracks and its image passes the other at the same heights,
which are mirror images; within the steps, about half a micron either
side of the axis, a strap passes the rising net on the second track and
the falling one on the third, as its image does, which agree only to
first order. `rows_check_test`'s new cases, the quad's inputs crossing
between its rows (by an item, and with its outputs between the quad and
its loads, by an edit), both its pairs there, and its inputs below its
tail, whose straps to the ground's rail pass the crossing at the axis,
pass DRC, LVS and the symmetry test on both PDKs, their mirror images'
parasitics within 0.37 of the tolerance on SKY130 and 0.61 on GF180MCU.
The 0.61 is the coupling of the loads' gates, whose column is on the
axis, to the outputs crossing above the rows, as the StrongARM's clock's
to its outputs (its finding 10), not a strap; the parasitics that the
passing straps touch differ by at most 0.22 on SKY130 and 0.38 on
GF180MCU, both the inputs' coupling to the tail's net in the case whose
inputs cross below the tail (0.10 and 0.17 where they cross between the
quad's rows).

`finish` checks from the drawn cell that each pair crosses where its plan
says (`techniques.misplaced`, the first check of
`ic/ledare/layout/techniques.py`, to which the groups proposal's later
steps add theirs): the cell's bands of diffusion and taps, one per row of
the plan, bound each channel, and each net of a pair has `m2` across the
axis, x = 0, between the bands that bound its crossing's channel. It reads
the cell's shapes, not the routing's data, so that it holds whoever chose
the channel, and takes milliseconds, so it runs on every cell with rows.
`plans_test` draws its random plans with crossings in random channels
(half of them above the rows), and it finds nothing; `techniques_test`
finds a crossing drawn above the rows against a plan that puts it between
a quad's rows, and a pair without its `m2` across the axis. Such plans
may also put a row out of its tap's reach, as a crossing's four tracks
between a row and its tap move them apart, which the taps' distance check
reports once the rows are stacked. `rows:golden_test` pins what the
library draws for crossings outside channel 0, which no picture can
place: `testing`'s quad with its inputs' crossing placed in each of its
seven channels, and both its pairs between its rows in either order, on
each PDK, so that a change to where a crossing's tracks or its sides'
columns are drawn shows in the hashes, where the checks above find only a
crossing in the wrong channel. The blocks' golden tests drew their
parameter files, which stated the plain pairs (`input_pair: PLAIN`), so
the blocks' quads were pinned only by their layout tests, which checked
their crossings' channels, until the quads went with the blocks'
rows-engine layouts.

The StrongARM and the double tail offered their input pairs as
cross-coupled quads (`input_pair: CROSS_COUPLED_QUAD`), crossing above
the rows, between the quad's rows or below them (`quad_crossings`), each
block naming the places in its own terms and turning them into items,
until their rows-engine layouts were removed.
A sweep after layout compared them with the plain pairs (their READMEs,
"Plain pair or quad"). On GF180MCU the double tail's quad,
crossing next to it rather than above the latch, decides in 698 rather
than 730 ps, as `fn`'s, `fp`'s and the inputs' columns no longer run up
through the latch stage, and kicks back 308 rather than 347 µV; but its
kickback follows which columns the inputs' columns and pins end up
beside, not how near the quad they cross, as scratch layouts crossing
elsewhere next to the quad kicked back 298 to 359 µV. The plain pair
decides in 628 ps and kicks back 181 µV in 0.46 of the area,
as the quad's rows, its twelve crossing tracks wherever they are, `fn`
and `fp` side by side on all four of theirs and the inputs' pins beside
the outputs' columns cost more than its crossings' place saves. On
SKY130 the quad fails the spec at the slow corners at 0.9 of the supply
wherever its pairs cross: its `fn` and `fp`, 13 to 15 fF of wiring
rather than 5.4 fF, aren't precharged within the reset phase, and
decisions there are wrong. Between the quad's rows, the crossings move
its rows 8.23 µm apart on GF180MCU (6.71 µm on SKY130), past the 5 µm
that the matching test's compactness allows a precise pair; below the
quad they keep it compact, as fast. The StrongARM's quad (on SKY130: its
pair's six multipliers on GF180MCU can't be split between four places)
decides in 405 ps crossing next to it, within its 500 ps limit at every
condition, where above the rows it takes 588 ps, too slow at one of its
20 conditions, as the inputs' and internal nodes' columns no longer run
up beside the outputs (4.2 rather than 6.6 fF of wiring on each); the
plain pair takes 386 ps in half the area. No block adopts the
quad: what it buys, offset under process gradients, no model had, and
the assumed-gradient measure (proposals/done/gradient.md, built in parallel)
was to measure it; the choice is to be made with both sides measured, so
the parameter files left the options unset. That measure has since
been built, the comparators' specs measure their gradients with it, and
their parameter files stated the plain pairs ("The comparators keep their
plain input pairs", in blocks.md) until the fields went with the blocks'
rows-engine layouts.
*Rejected:* a validation rule refusing straps that pass a crossing near
the axis, as the groups proposal had it (what the straps touch differs by
at most 0.22 of the tolerance on SKY130 and 0.38 on GF180MCU, and it would
refuse a crossing between a quad's rows wherever a terminal of the row
above is near the axis, as the innermost gates are; the symmetry test
decides, as it does for a column on the axis); a place in channel 0
crossing below the generator's crossings there (an item written above the
rows would cross nearer them than pairs that no item places, and move
those up by its four tracks); a check that nothing else of a pair crosses
the axis outside its channel (a split net's side whose terminal is on the
axis, in a row that isn't mirrored, has a track across it, as
`plans_test`'s random pictures draw); the generator choosing the channel
(above the rows stays its choice: which channel is better is the spec's to
say after layout, as the comparators show, and a search over channels
belongs to a solver that measures); a block parameter holding a channel's
number (its meaning changes with the rows above it; a block names its
places, as `BELOW_QUAD`); a crossing's place stored in the plan (a channel
is a relation that a number states, which validation checks; a place among
rows is a partial plan's, as an open turning is); the crossings by channel
in a map rather than one list (a channel's crossings stand in the plan's
order, which a map would have to state again).

**Two-track crossings were introduced as an explicit, unused option, measured
before adoption.** `RowsPlan.Crossing.Style.TWO_TRACKS = 2`
(`"two_tracks"`) gives each net one straight `m2` track of its own above
the channel's other tracks, the rising net lower. Four tracks remain
the default and keep their enum value and geometry. Mixed styles stack
by their actual track counts, and the two-track pair's columns need
`Dimensions.axis` from the axis rather than room for the four-track
steps (`Dimensions.twist`). The generator, validation and drawing use
the same column placement, including the groups' keep-outs. The check
from the drawn cell reads each net's highest `m2` across the axis in
its channel and the horizontal metal at those heights and one track
outside them: four tracks have both nets on all four heights, two
tracks each net only on its own axis track. It reads no router track
counts. Random plans mix styles, channels, rising nets, pin choices and
clear groups; DRC, LVS and extraction check a two-track latch and a
mixed-style quad with its columns clear on both PDKs. Sixteen new
golden entries pin the option, without changing an existing entry.

The StrongARM offered the option by a parameter of the plan's enum,
`outputs_crossing`, until the parameter went with the block's rows-engine
layout, as did the sweeps that compared it. Its README's "Two-track
crossing experiment" records what the option bought and the asymmetries
it introduced. The gf180mcuD sweep passes every existing
spec before and after layout: the worst decision falls from 695.3 to
653.2 ps, the area from 257.09 to 240.66 µm², and the greatest energy
from 1.508 to 1.468 pJ. Two of 120 parasitics fail the unchanged
symmetry tolerance, both capacitances from the outputs to a supply;
none of the resistance comparisons fail. A decision-based scratch
probe without mismatch, resolving to ±12.5 µV over five corners, three
temperatures and two common modes, finds less systematic offset with
two tracks, although its clock coupling differs by more, 10.89 rather
than 6.07 aF. At tt, 27 °C and a common mode of 0.8 of the supply,
its +237.5 µV becomes -1362.5 µV with only the clock couplings made
equal in the extracted netlist, +1612.5 µV with only the supply
couplings equal, and -12.5 µV with both equal. The supply-load imbalance
partly cancels the clock's effect. Those edited extracts diagnose the
mechanism; they are not physical layouts or new signoff results.

On sky130A both styles also pass the existing specs, but two tracks
take 388.8 rather than 385.6 ps and 0.4108 rather than 0.4034 pJ, for
150.28 rather than 154.83 µm². Its two symmetry failures are again
output capacitances to the supplies. The outputs' closer pin columns
displace the clock from the axis to two columns at ±3.15 µm; its
wiring grows from 4.067 to 6.938 fF and a channel gains a track, while
the outputs' mutual capacitance grows from 1.368 to 1.425 fF despite
the shorter crossing. This is a choice of geometry whose consequences
depend on the circuit and the PDK, not a universally faster default.

No schematic intent or universal symmetry grade is added. A
`SymmetryPair` says which parts form a circuit symmetry and determines
the net correspondence; a separate `NetSymmetry` with a generic
`STRICT` or `RELAXED` tolerance would describe a different concept
without establishing an electrical budget. Matching's levels select
physical checks, while the extraction already measures the parasitics
here and the circuit decides their effect (proposals/coupling.md,
"Not a level"). The current tolerances remain a useful regression
check, not a claim that every difference within one percentage has the
same cost. Intentional acceptance should be scoped to actual
comparisons, keep all others checked, and leave behavioral budgets in
the spec. The experiment initially left its representation open; !83's
explicit intents and "StrongARM accepts unequal output-to-supply
capacitances through its electrical contract" in blocks.md now resolve it and
adopt two tracks on GF180. The one-layout-per-hierarchy part of
proposals/done/rows_scaffolding.md's step 4 is now built separately (see
"A module has one layout within a hierarchy").
*Rejected:* restoring the old packing of crossing tracks with the
channel's other tracks (would compare packing and crossing geometry
together, and leave their order to the columns); changing the default
crossing (would move every existing layout before its block chose it);
loosening the symmetry tolerance globally, or automatically when the
plan selects two tracks (would let the technique change its own
requirement); a new pair of universal electrical grades inferred from
this circuit's passing spec (the measured cancellation contradicts
ranking its imbalances by a common percentage); marking the entire
StrongARM symmetry test manual (would stop checking the other
comparisons); treating its Monte Carlo mean alone as the systematic
offset (30 samples leave random sampling error, and the current
statistic covers only nominal conditions at half-supply).

## Plans

**The rows' decisions are a plan, stored as a proto.** The rows engine
makes every decision beyond its rules in private: which way each row is
turned, which nets without an image are twins, which pair of crossing nets
crosses lower and which net of a pair rises, the order in which columns
are placed, and each channel's track order. Each time a block needed one
of them otherwise (twins for the OTA, the four-track crossing for the
StrongARM, one pin per crossing net for the preamplifier), it took a
change to the engine that every other block then had to keep passing. So
the decisions become data, a plan (`RowsPlan`, in `rows/plan.py`, stored
as `rows/plan.proto`), which the engine is to be split around: a
generator, today's heuristics, that makes a plan from a picture; a block's
layout generator, which may edit a generated plan or write its own; and a
library that draws any plan that validates, by rules that change only for
DRC, a new PDK or a bug. The format came first, in step 1a, before the
split, which is step 1b (see "The rows engine is split into a generator
and a library" below).
A plan states relations, not positions: each row of transistors, its
devices from left to right and which way it is turned (`sd`); the twins,
any two nets without an image; the crossings from the lowest up, each
with its rising net, its style and its pins; the segments whose columns
are placed, in placing order; and each channel's tracks from the bottom
up, cut into bands whose tracks don't share indices with other bands'.
Probes ran the engine over six layout generators (the OTA's, the
StrongARM's as it was before its PMOS shared one row, the
preamplifier's, the current mirror's and the inverter's, and a scratch
prototype of a SKY130 resistor-load preamplifier, which isn't in the
repository) at their parameters and at sweep-style changes of sizes, on
both PDKs where they lay out. The turning, the twins, the
crossings and the columns' placing order were the same at every size in
75 of the 76 size variants (the 76th, the prototype with a replica, has
`M6` and `M7` in its bottom row and is turned another way), and on both
PDKs in 38 of 38 comparisons, where the columns' order from left to right
changed with sizes in 29 of the 76, their x in column pitches in 38 and
the flips in 27; so fingers per place, flips, the columns' x and track
indices are the library's. Track orders hold less well, as they follow
the straps, which move with sizes: each channel's order, in bands, was the
same at every size in 66 of the 76 and on both PDKs in 36 of the 38, and
the base's orders, applied at the other sizes, were valid in 451 of 459
channels and drew what the engine draws in 449. An order that holds at
every size often exists where the engine's, chosen at one size, doesn't
(in the StrongARM's channel below `M9 | M10`, the engine puts `vdd`'s
track below `M1.d`'s, which two of the sizes forbid, and the other order
is valid at all 12 sizes on both PDKs), so a plan written by hand has to
choose its orders to hold. An order in bands, each track packed on the
lowest index above the bands below and above the earlier tracks it
overlaps or whose straps meet its own, gave the engine's tracks in all
10,562 channels probed; without bands, 65 of the 9,734 channels of
pictures broke the rule that tracks of different tiers never share an
index.
*Rejected:* a plan without a proto (a solver's plans are to be stored,
and a sweep's report should say what was drawn); a checked-in textproto
per block as the way blocks write plans (what varies with parameters
needs code, and block code can't read files); overrides that the engine
re-solves around, engine versions per block, and hints on `rows()` (each
means something only relative to the engine's other choices, which then
can't change); track orders without bands (they miss tiers), with literal
indices (they change with the extents at every size), or with a tier on
each track (numbers that suggest an order the straps can overrule);
columns by their order from left to right or their x in pitches, and
flips (they change with sizes).

**A plan numbers its rows and channels from the top.** A plan lists rows
and channels from the top, as a picture lists rows, and its messages name
a channel by that index and its rows (`channels[3] (below "M1 | M2")`).
The engine computes from the bottom, but converts to the plan's index
before reporting routing errors as `channels[N]: ...`, so an author can
use that index in a plan edit. The conversion changes only diagnostics;
the golden errors are updated while all drawing hashes stay the same.
*Rejected:* rows and channels numbered from the bottom, as the engine
numbers them (the plan's indices would match the engine's messages, but
not the order in which a picture and the plan's listing give the rows);
retaining bottom-based indices only in routing errors (an author following
the error would edit a different channel).

**A plan's Python types are frozen dataclasses beside its proto, kept in
step by tests.** The statements are frozen dataclasses (`Taps`,
`Transistors`, `Twins`, `Crossing`, `Channel` and `RowsPlan`, and `Port`
since !49) and a `NamedTuple`, `Seg`, with `Literal` choices, as
`cell.py`'s `Shape` and `Pin` are beside cell.proto, rather than the
generated messages: the engine keys dicts and sets by segment, and a
plan is shared by the generator's result, an edited copy and what was
drawn, which needs values that hash and don't change, where messages are
mutable and unhashable; `Taps | Transistors` narrows with `isinstance`,
where both fields of a `oneof` read, with defaults; a mirrored row is
`right` set, not a repeated field that happens not to be empty;
`Transistors(("M1",), ("M2",), sd="up")` is less than half as long as its
message; and where a statement was written, its `source`, stays out of
equality and out of the proto. The cost is two definitions to keep in
step: `to_proto` and `from_proto` convert all but sources without loss,
and `plan_test` checks that its plans set every field and enum value of
the proto and every field and `Literal` value of the Python types, and
survive the round trip, so that a field or value added to only one of them
fails. The round trip passes a change of meaning that `to_proto` and
`from_proto` make alike, such as a row's halves swapped in both, so
`plan_test` also pins each test plan's message as text, checked by hand
against plan.proto. Text names fields and enum values, and the binary form
names them by number, so `plan_test` pins every field's and value's number
too: swapping `SD_UP`'s and `SD_DOWN`'s would turn every row of every
binary plan the other way, and pass the rest. It pins what plan.proto
reserves too, none yet: a removed field's or value's name and number,
reserved so that protoc refuses a later field or value that takes them,
which would read old plans' values as its own. Removing one fails the
pinned numbers, with a message that says to reserve it. Choices that a
producer might make otherwise (`sd`, `style`, `pins`, and `reach` since
!49) are required keywords, and the proto's enums have invalid zero
values, so that a plan states each choice, and draws the same if a default
changes. For the same reason, `from_proto` refuses what it can't read
whole: an enum value that plan.py doesn't know, which a proto3 message
keeps as a number, as proto3 enums are open, and a field that plan.proto
doesn't have, which a binary message keeps as an unknown field (text
refuses it when parsed). A plan read without either would draw something
its writer didn't plan. This applies at every composition level: `Beside`,
its child wrappers, body regions and tap coverage records are checked as
well as each stack and its local choices. Binary mutation tests cover each
wrapper, including nested compositions. `to_proto` refuses a mirrored row
with an empty right side, which the message can't hold, and a choice outside
its `Literal`, which only code that ty doesn't check can make.
*Rejected:* the generated messages as the working types (above); defaults
for `sd`, `style` and `pins` (a plan written in code would leave the
choice to the default, which a later change could move); the round trip
as the only check of the stored form (above); a hex dump of one plan's
binary form as the check of the numbers (it covers only the fields that
plan sets, and a failure names no field); reading an unknown enum value
as unspecified, or dropping unknown fields, as proto3 readers do (the
plan would draw without a choice that it states).

**Plans are written in code with strings of labels, and blocks choose
with the plan's own enums.** Wherever an edit or a helper takes several
segments, a string is labels separated by spaces (`segs("inn out(L)")`),
a label being a net's name with its part in parentheses unless it is the
whole net, and a sequence is of `Seg`s: `with_columns` takes `str |
Sequence[Seg]`. A `Seg` is a tuple of two strings, so a `Sequence[Seg |
str]` would accept a bare `Seg("outn", "L")` and read it as the labels
`outn` and `L`; `Sequence[Seg]` doesn't. A channel's bands are in one
string, separated by "/": `tracks("tail out x / vdd")`, `with_tracks(2,
"tail out x / vdd")`. The schematics' net names have no "/" (letters and
digits, and `MP.d` for an unlabelled net), as labels rely on their having
no spaces or parentheses. With a band per argument, `tracks("tail", "out",
"x")` would type-check as three bands of one track each, which validates
wherever the split keeps images and twins together, and draws a taller
channel without a message. A label that names no segment is a
`PlanError`, from `segs`, `tracks`, `Seg.parse` and the edits that read
labels, and so is an empty band in a string of bands (`"a /"`), which is
surely a slip; a `Channel` with an empty band can still be made directly,
and validation decides about it. A block that offers one of the plan's
choices as a parameter, such as how its outputs cross, declares it with
the plan's enum (`ledare.RowsPlan.Crossing.Style`, from plan.proto), so
that a sweep names the choice as a stored plan does; `style_from_proto`,
`pins_from_proto` and `reach_from_proto` give the plan's choice for the
parameter's value, an int at run time, and refuse the unspecified value
and one that plan.py doesn't know. So a block neither hard-codes enum
numbers nor keeps a table of them.
*Rejected:* a band per argument of `tracks` (above); `Sequence[Seg | str]`
for several segments (above); a block's own enum of the plan's choices,
or ints read through a table in its code (another list of the choices to
keep in step with plan.proto, under other names in its sweeps).

**A statement's source is the line of code that made it, found on the
stack.** Each statement (a row, a pair of twins, a crossing, a channel, and
the plan itself) has a `source`: the file and line of the call that made it
("ota_layout.py:31"), from the first frame whose module isn't in the rows
package, so that a helper such as `tracks` names its caller's line. Finding
it costs about 0.9 µs of the 1.3 µs that making a row takes (Python 3.12).
The generator gives rows their picture lines (`generating.picture_rows`),
and `from_proto` gives no statement one. A source stays out of equality and
out of the proto. An edit puts its line on the statements it changes and on
the plan it returns, so that a problem of the plan as a whole (a channel
too few, a crossing missing) names where the plan was last edited. `source`
is keyword-only, declared once on a private base class (`_Statement`) whose
`__post_init__` sets it, so that an argument too many isn't taken for a
source: `Twins("a", "b", "c")` is a `TypeError`, not twins written at "c".
A `Seg` is a tuple, with no room for a field outside equality, so messages
name a column by its index and segment (`columns[4] t`).
*Rejected:* statements named only by their content, without a source
line (the line is cheap and says where to change the plan); `source` as
each statement's last positional field (an argument too many would be
taken for it); sources in the proto (a stored plan would change whenever
the code that made it moved, and the generator's rows have their
picture's lines whichever language made the plan).

**Edits check at once what they can without the schematic.** The edits
(`with_row`, `with_twins`, `crossing`, `crossings_from_bottom`,
`with_columns`, `with_tracks`) return a new plan with their line on what
they change and on the plan, and re-solve nothing. They fail at once,
naming their line and call, for what is wrong whatever the schematic:
what the plan doesn't have (a row or channel past the last, a tap row to
turn, a net that crosses nothing), a net in two crossings, which names no
one pair, a crossing named twice or left out of a new order, a segment
listed twice, and a pair of twins that isn't two names, pairs a net with
itself or shares a net with another pair; and they fail, as `segs` and
`tracks` do, for a label that names no segment and for an empty band in a
string of bands. Such a slip is found where it is made, and the error
names the call that made it; validation, when the plan is drawn, would
name the statement instead, and a column, which has no source, only by
its index. The rest needs the schematic, which the plan doesn't hold, and
is validation's, as is anything about a plan made directly: `segs`,
`tracks` and `Seg.parse` check only that their labels read, and the
statements' constructors check nothing, so `tracks("a a")` and
`Seg("a b")` are left to validation, as they are in a stored plan. A
statement changed with `dataclasses.replace` rather than an edit is
checked only by validation, and keeps the source of the one it was made
from.
*Rejected:* leaving to validation what an edit can check without the
schematic (above); checking duplicates in `segs` and `tracks` too (`segs`
doesn't know what its segments are for, and a plan made directly is
validated whole, as a stored one is).

**`describe` lists a plan as the code that makes it.** `describe` gives
the plan as code, a statement per line, and `plan_test` evaluates each
test plan's listing back to the plan, so that a plan written by hand can
start from a generated one's. Where a label can't name a segment
(`Seg("a b")`) or a band is empty, the listing has the `Seg(...)` or
`Channel(...)` that makes it, and the rows' names in its comments are
string literals, so that this holds whatever the names. It isn't the
description that `Layout.describe()` shows: that lists the rows as drawn,
each channel's tracks index by index, and stays as it is while the golden
hashes pin it. Here and in the rows package, a plan is a `RowsPlan`, what
`Layout.describe()` shows is the rows' description, and the rows that the
stage `planning` gives (`planning.plan`) are planned rows, not a plan.
layout.md, writing_a_block.md, layout.py and golden.proto called the
description the rows' plan while it was the only plan there was, and call
it the rows' description since step 1c made plans usable by blocks, whose
authors meet both. The note on writing a layout in CLAUDE.md (a link to
AGENTS.md) still calls it the plan: it is the coding agents' instructions,
which are the user's to change, not those of the agents that wrote 1c,
and the change, "plan" to "description", is left to the user.
*Rejected:* `describe` as a listing for messages only (an emitter costs
one test, and a plan written by hand can start from it); another name for
the format, so that the description could keep "plan" (the proto's
message is `RowsPlan`, and the design's three producers each make a
plan); renaming the description in those docs before 1c (until then,
their readers met only the description: `Layout.rows` returned
`DrawnRows` from 1b, and its `plan` was left out of those docs).

**Validation's problems are plain data, which `PlanError` renders.** The
validator (`validating.validate`, from step 1c) returns `Problem`s, a
statement's path, what is wrong and
what would be valid, plain data that a validator in another language could
return too. `PlanError.invalid` renders each on a line, as "{source}:
{statement}: {wrong}; {valid}", without the source if the statement has
none and without "; {valid}" if `valid` is empty, then an empty line, a
line `Plan:` and the plan's listing. A path names a statement (`rows[2]`,
or "" for the plan); one that names none, such as a path into a statement
(`rows[2].sd`), is printed as it is, without a source, so a problem of part
of a statement has the statement's path and says in `wrong` which part is
wrong. Native placement's error (`PlanError.invalid_native`) lists its
rows after a line `Rows:` instead, as `place_rows` takes them, numbers its
problems' paths among them, and names a problem of them all
`place_rows(...)`'s: a plan holds no passive rows, so its numbers would
skip the rows of resistors and capacitors. In `place_frames`, a frame's
rows are numbered within it, as its `frame(...)` lists them
(`frames[1].rows[2]`), after a line `Rows of frame('core', ...):`, and a
problem of them all is the frame's (`frames[1]`), named
`frame('core', ...)`, so that a path finds the row in the call as written:
numbered across all the frames, a row would be found by counting the
frames before its own, and `place_rows(...)` and `Rows:` named no frame.
`RowsError` moved from `picture` to `plan`, so that the format, whose
`PlanError` is a `RowsError`, imports no other module of the package:
`picture` is to be the generator's input, which a stored plan doesn't
depend on.
*Rejected:* validators that format their own messages (each, in whatever
language, would need the statements' sources and the plan's listing);
keeping `RowsError` in `picture`, with `plan` importing it (the format
would import the generator's input); for native placement, a plan that
holds its passive rows (a plan's proto can't hold them).

**The rows engine is split into a generator and a library, which meet at a
plan.** The generator (`rows/generating.py`, `generate`) makes a plan of a
picture by the engine's heuristics: of the ways to turn the transistor
rows, those that join nets in the fewest places first, the first of up to
256 whose channels' straps can all be ordered (`orientations`,
`first_way`); as twins, the lost nets that the rows map only to each other
(`twin_nets`); the crossings in the order of their names, the first name
rising, on four tracks with one pin each; the columns in the engine's
placing order, one of each pair of mirror images or twins listed; and each
channel's tracks in its order (`order_tracks`). The library draws a plan
(`drawing.draw`), by rules that make no choice of the plan's: `planning`
turns each row as its `sd` says, `routing.resolve` places the columns in
the plan's order and packs each channel's tracks in the plan's order
(`channels.pack_tracks`), the pins are the sides that the crossings pin
(`routing.pins`), and the crossings are the plan's, in its order
(`crossing.twists`). `Layout.rows(picture)` is `draw(generate(picture))`
and returns what it drew (`DrawnRows`, which layout.py re-exports): the
bounding box it returned before, the columns' x, the tracks' y by the
plan's channels, the plan and the description, so that a block can draw
beside the rows from where they are rather than by reading pins back out of
the cell. Until step 1c a block could read a plan but neither name its
type nor draw one, and layout.md left out `DrawnRows.plan`; `DrawnRows`
had its `plan` from 1b all the same, so that the type that `Layout.rows`
returns didn't change in 1c, and so that the tests check what was drawn
against the plan it was drawn from. The generator runs the library's steps on the picture's rows
(`routing.segments`, `place_columns`, `channel_extents`), which carry their
lines as sources (`picture_rows`), so it decides from the geometry that is
drawn and raises a picture's errors itself, in their order and with their
text: those checks of a plan's rules are in `validating.py` (the bulks
and taps, the ports, and whether a channel's straps can be ordered at all,
which still names the channel by the engine's numbering from the bottom),
and `draw` ran the first two before it routed, with a picture's text,
until step 1c validated every plan there instead (see "A plan is
validated before anything is drawn" below). Only the taps'
distances, which need the rows stacked, are `draw`'s alone
(`taps.check_distances`), and its error starts with the row's source, a
picture's `line 4`, as before. The stages take plain data, so that one
could be ported without calling back: a segment's mirror image is a mapping
(`mirroring.mates`, which pairs twins too), the segments that are their own
images a set, and `wiring.wires` takes the nets split at the axis instead
of a bound method. `channels.Channel`, the tracks on their indices, is now
`PackedChannel`, so that the package has one `Channel`, the plan's.

A channel's order is its tracks by the index that the engine's ranks and
rounds gave them, then from the left, cut into bands where the rank changes
from one index to the next (the tracks on one index are of one rank). The
library puts each listed track on the lowest index above the bands below,
above the tracks listed before it that it overlaps or whose straps from
below meet its straps from above, and a mirror image or twin in its mate's
band, which its track doesn't overlap, on its mate's index. That gives
every track the index that the engine gave it, by construction: a track the
engine put above its band's first index wasn't taken on the index below
because a track that the straps put below it was taken there, or one before
it, from the left, that it overlaps; either is listed before it, and
nothing listed before it on its own index overlaps it or must be below it.
`channels_test` checks it against a copy of the engine's `assign_tracks` on
600 random channels with random tiers on each PDK, and a probe on the
golden test's pictures compared the 6,664 channels that the generator
orders in every way it tries, 1,308 of them in more than one band and 533
whose straps can't be ordered (with the same error), and 10,000 random
channels: none differed. Every golden hash is unchanged, the rows engine's
852 entries and the blocks' with their size variants, descriptions and
errors included; and the layouts that the golden tests don't pin, drawn
before and after, are the same: the 114 calls of `Layout.rows` in
`layout_test`, `hierarchy_test`, `check_test` and `rows_check_test` (whose
37 cases on each PDK are the same finished cells too), and the 67 pictures
that `rows_test` and `drawing_test` draw.

A picture's rows are now built and routed twice, once at the end of the
generator's search and again by `draw`, which makes the rows engine about
1.5 times as slow. Of the rows golden test's pictures, all but its 16
faulty ones (836), the best of five runs each, a picture takes 4.6 ms
rather than 3.0 ms (`generate` 1.8 ms of it). In the layout generators of
the OTA, the StrongARM (as it was before its PMOS shared one row) and the
preamplifier, `Layout.rows` takes 6.9 to 12.5 ms at their parameters
rather than 4.4 to 8.4 ms, 2.6 to 4.8 ms more per layout, and as much in
their golden tests' size variants; the whole rows golden test takes about
1.3 s more.
*Rejected:* handing the routes of the generator's last way to `draw`, as
the proposal allowed if the cost mattered (a few milliseconds per layout,
against the seconds that its DRC, LVS and extraction take, don't; and it
would be a second way of drawing a picture, which only the golden gate
would check draws what `draw` draws); the plan's own numbering, from the
top, in the engine's channel messages (the golden tests pin them; a later
change may turn them, with its golden files); `pack_tracks` refusing an
order that the straps cross (the generator never makes one, and validation
refuses it, naming the plan's statement); keeping `images` on the
picture's lines for `Layout._check_pairs` beside one on a plan's rows (two
maps of one thing: the check takes the picture's rows, with their lines as
sources, as a plan's check takes its rows from step 1c); `draw` without the
checks of the taps and the ports until plans are validated (it would draw a
plan without a tap or with a port off the rows, where the routing assumes
neither).

**Blocks draw plans: a picture's, edited, or their own.** From step 1c,
`Layout.plan_rows(picture)` gives the generator's plan of a picture for
the block's schematic and PDK, once it has checked the picture's mirrored
pairs as `rows` does, and draws nothing; `Layout.rows` takes a picture or
a plan, and draws one set of rows per cell. A plan's ports are those on
its rows' transistors and taps, as a picture's are. Block code may import
only `ic.ledare.layout.layout` of the layout packages, so it re-exports
what a block needs to write or read a plan: `RowsPlan`, `Taps`,
`Transistors`, `Twins`, `Crossing`, `Channel`, `Seg`, `segs`, `tracks`,
`PlanError` (which an edit raises at once), `style_from_proto` and
`pins_from_proto`, and also the choices' types (`Sd`, `Style`, `Pins`), a
segment's side (`Part`) and `Row`, so that a block's helpers can name what
they take and return; since !49, `Port`, `Reach` and `reach_from_proto`
too. A plan's mirrored pairs are checked as a picture's are
(`_check_pairs`, on its rows), but once it is drawn, as drawing
validates it first, so that the check reads the images only of rows that
validation has passed (as many devices on each side of the axis, each
mirrored to one), and before anything is added to the cell, so that a plan
refused leaves the cell as it was. Each of its problems starts with the
row's source and statement where a picture's starts with its line, and
says "the plan mirrors" where a picture's says "the picture mirrors". A
plan whose pairs are wrong costs a drawing before that is found, and a row
of it too far from its tap is reported before its pairs. layout.md's
section on plans states the library's rules as the contract that every
plan relies on, with an edited plan (the preamplifier's crossings the
other way up) and one written in full (the inverter's).
*Rejected:* checking a plan's pairs before validating it (`images` would
have to refuse what validation refuses, with other words, in another
order); blocks importing `ic.ledare.layout.rows` (they would reach the
generator's and the library's stages, which aren't theirs to call); only
the names that the design listed for blocks (a helper that returns a row
or a choice couldn't name its type). (A block's items have taken the
picture's place since; see "Blocks write their rows in Python".)

**Statements list as the items that make them, with constructors for what
the items can't hold.** This finishes the groups proposal's step 1
("1, rest"): a tap row's `repr` is `tap("vdd")`, a transistor row's
`row("M3 | M4", sd="up")`, and an open turning's `row("M3 | M4")`.
`RowsPlan.describe` lists those forms, and messages that name a statement
use them too, so that an author sees the form that a block writes. A
listing still evaluates back to its plan, partial and invalid plans
included. A row lists as `row(...)` only when the row parser gives back
its two sides exactly and its turning is one the item accepts; otherwise
it lists as `Transistors(...)`. So empty rows, unequal sides, names with
spaces or syntax in them, and invalid turnings can be shown without
changing or refusing them. A crossing's place likewise falls back to
`CrossingPlace(...)` when its style or pins are choices that
`crossing(...)` refuses. Sources stay out of listings and equality, as
before. `plan_test` evaluates statements and whole plans across open,
stated and invalid turnings, names that the row syntax can't hold, and
crossing places with invalid choices; the expected diagnostics change
with them. No proto or drawing changes: `Layout.describe()` is the rows'
description, whose golden hashes stay as they were.
*Rejected:* constructors for every row (messages would show another form
than the one blocks write); a bare string for an open turning (evaluating
it gives a string, not a `Transistors`); compact row text without parsing
it back (a name with a space becomes two devices, and a name of `|`
becomes an axis); a second grammar to decide what can be listed (it could
disagree with the item's parser); refusing invalid statements while
listing them (the listing is part of the error that must show them).

**A plan is validated before anything is drawn, in four stages, the first
with problems reported.** `draw` validates every plan
(`validating.validate`) and draws it only if it is valid, so that a plan
that a block edits or writes is drawn by the library's rules or refused
with messages that name its statements. Validation has four stages: the
rows (their number against the channels', each row's devices and turning,
the fingers and mirror images, the taps and bulks, then the ports); the
twins and crossings; the columns; and the channels (what each lists, its
bands, and its order against the straps). Each stage's checks assume the
rules of those before it: the twins and crossings need the nets' images
and which nets are split, which need rows that can be planned and built;
whether a segment needs a column needs its mirror image and twin; a
channel's tracks need the columns placed. So a stage runs only if those
before it found nothing, and the problems of the first stage that has any
are reported, a line each. Within a stage, a few checks wait in the same
way for others whose rules they assume, and the stage's other checks are
reported together. In the rows, the taps and bulks are checked only once
every row names devices, a mirrored row as many on each side, all core
MOSFETs of the schematic, a row's of one polarity. Then the tap rows' nets
are checked first; once those are right, the well taps' wells and each
row's bulk net; once those are, the bodies' nets (a well's rows on one,
the rows outside wells on the substrate's); once those agree, the taps'
reach, which looks for a tap row of each body's net; and once the taps are
as they must be, the ports, as a port that is only a bulk net without its
tap row is the missing tap. In the channels, a channel's bands are checked
only once it lists exactly its tracks, as a track that isn't listed is in
no band, and its order against the straps only once its bands are right,
as the order is of the units that the bands make; each channel is checked
whatever the others' problems. Each message says what is wrong and what
would be valid, in the plan's words (a statement as code, a channel by its
index from the top and the rows beside it, the x of straps that meet), so
that a block's author can fix it without the engine's code. The rules are
the design's (proposals/done/rows_scaffolding.md), and three it didn't list: mirror
images have as many fingers per place (`planning` refuses a picture
otherwise); a row's `sd` and a crossing's `style` and `pins` are within
their `Literal`s, which only code that ty doesn't check can break, and
which `draw` would read as "down" and as no pins; and a channel lists no
segment twice and no empty band. A twin that would have a track only from
its column, where its twin has terminals, may be listed whether it gets
one or not, as that depends on the sizes, and is skipped where it gets
none. A valid plan draws: `draw` raises nothing for it but a row too far
from its tap, which shows only once the rows are stacked. To check the
later stages, validation runs the library's steps on the plan (planning
and building the rows, finding the segments, placing the columns and
taking the tracks' extents, as `routing.place` does), checking the plan
between them, and `draw` continues from what it found
(`validating.checked`, then `routing.routed`): it no longer calls
`routing.resolve`, which only the tests' routing (`testing.Picture`)
calls. Validation runs `place`'s first steps itself (the segments, then
the twins and the mates), checking the twins and crossings after the
segments and the columns after the mates, then `place`'s last step,
`routing.place_segments` (the pins, the columns and the tracks' extents),
which `place` ends with too; and `plans_test` checks that validation's
steps give what `place` gives, for every plan that it draws. So validating
costs `draw` only the checks: over the 784 pictures of the rows golden
test's kinds that draw, the best of five runs each, `draw` takes 2.97 ms
per picture rather than 2.80 ms, and `generate` and `draw` together 5.29
ms rather than 5.11 ms (`validate` alone, which builds and routes the rows
as far as the columns, 1.62 ms). A picture's errors are still the
generator's, with their text, and every golden hash is unchanged; `draw`
no longer checks a plan's taps and ports with a picture's text, which says
neither which statement is wrong nor what would be valid. The plans that
the generator makes validate: `generating_test` checks it on the tests'
pictures and 200 random ones per PDK, and the golden test draws 400 more
per PDK, which `draw` would otherwise refuse.
*Rejected:* checking only what `draw` would fail on (mirror images in two
bands, or a track listed after one whose straps it must be below, draw
without an error, asymmetric or with straps that short); every stage's
problems at once (a later stage's checks would have to allow for every
earlier problem, and their messages would mostly follow from it); stopping
at the first problem (one fix per run); every check of a stage at once
(the bands of a channel that doesn't list its tracks, the order of one
whose pair is split between bands, and the taps' reach of a row whose
body's rows differ in bulk net would mostly report what the earlier
problem causes); validating in a pass of its own before `draw` (the rows
would be built and routed once more per plan); `routing.place` taking
validation's checks as callbacks, so that its steps had one copy (the
library's steps would no longer be plain functions of data, and `place`
would carry the validator's state): validation repeats `place`'s first
four lines instead, and shares its last step; a picture's text for a
plan's taps and ports (above).

**A plan owns explicit placement nodes; the first migration has one stack.**
`Plan(placement=Stack(...))` replaces `RowsPlan`. `stack(name, rows=...)`
reads row items; `Layout.plan` completes a `Stack` or `Plan`, and
`Layout.rows` draws a completed plan or completes a stack. The stack owns
its local turnings, twins, crossings, ports, columns and channels. Existing
blocks, protobuf enum references, queries, edits and tests migrate together.
The local geometry algorithms and their golden cells stay unchanged. The old
reader and `RowsPlan` format are removed. This provides
one production model to extend with independent stacks rather than making
composition an alternative execution path. Partial routing is rejected;
completion validates a completed plan without overwriting authored choices.
*Rejected:* compatibility adapters and parallel old/new plan formats (no
compatibility requirement, and two paths would need ongoing reconciliation);
implementing side-by-side row parts on a global axis first (the intended unit
is a stack with its own frame, including a one-row stack); introducing GDS
hierarchy or schematic modules to represent placement groups.

**Simple blocks need not spell out their placement graph.** Variadic
`layout.rows(*items)` completes and draws one stack named `core`.
`layout.stack(*items, name="core")` completes the same local choices without
drawing, returning a `Stack` for its existing port, crossing and row editors;
`layout.rows(core)` draws the edited choices. Both use the ordinary `Plan`
completion and drawing path, and preserve the items' source locations.
The standalone `stack(name, rows=...)` constructor leaves choices open;
`layout.plan(stack_or_plan)` returns a completed `Plan`. Plan-local IDs and
their allocation history belong to that plan: edit an existing plan with
`with_placement`, rather than extracting its stack to start a fresh plan.
This keeps basic block code as concise as before while allowing an explicit
graph where ownership and composition matter.
*Rejected:* requiring an explicit stack wrapper and plan replacement in every
block (boilerplate unrelated to its layout choices); forwarding every stack
editor onto `Plan` (duplicates the local API and becomes ambiguous with
multiple stacks); restoring `RowsPlan` or a second execution path.

**References are objects selected within a stack, not global names.**
Rows and taps have optional labels. `core.row("load")`, `core.tap("well_top")`
and `core.group("pair")` return specific types; a missing or wrong-kind label
fails with the receiver and available choices. Labels are unique through
serial annotations in a stack. The ordered `rows` tuple remains the authored
tree. Editors take current row/group objects and reject equal-looking foreign
or stale references. `row.terminal(device, pin, segment=...)` anchors all
places of that device in the selected row/segment; net and physical access
resolution wait for the composition evaluator. Constructors register nothing.
*Rejected:* unresolved dotted paths, dynamic attributes and a hidden active
plan; `rows["load"]` (overloads an existing ordered heterogeneous tuple);
index-based public row edits (insertion changes what an index selects).
Local track/channel indices remain in this migration, to be replaced by
row-relative references in the composition API where they cross boundaries.

**Logical IDs survive immutable edits and storage, without mutable handles.**
Each placement node has an in-memory lineage token. Constructors create one;
immutable replacement keeps it, so replacing a row is a new version of that
row, not a second occurrence. Repeating a lineage in one placement is rejected.
`Plan` assigns IDs in declaration order, and `with_placement` preserves IDs
of retained nodes and allocates fresh IDs above the stored high-water mark.
Serialization writes only plan-local numeric IDs, never tokens or addresses.
Loading validates positive unique IDs and the next unused ID and reconstructs
owned objects. Editors require the exact object in the current graph; keeping
an ID does not retarget a caller's old reference. Independent plans can reuse
immutable fragments without a global ownership registry. `describe()` recreates
choices with fresh IDs; protobuf preserves edit history. Source metadata is
not stored. Completed plans are the persisted format in this slice.
*Rejected:* IDs derived from names or positions (renaming/insertion breaks
identity); process-global counters or memory addresses (nondeterministic
storage); name/value equality as ownership (accepts foreign or stale nodes);
mutating handles in place (couples independent variants); preserving deleted
node IDs for reuse (stale references could name a different node).

## Pins

**A port's pins reach over the cell's height, or from what they join to
one edge, as the plan states.** Every port's pin was a column over the
whole height of the cell, so that a parent's `connect` could join it at
any height; "A net that crosses the axis has one pin" rejected pins over
their columns' own extent because nothing said where a parent joins. The
stress-test blocks measured what a pin over the whole cell costs: the
StrongARM's outputs' pins below the rows that use them are 19 % of each
output's wiring (!33/2), the fast OTA's output pin 28 % of its own
(!38/2), the double tail's pins pass the other stage, where they carry
its outputs' swing to its inputs (!36/3), and the folded cascode's output
and its twin run 53 µm below their terminals, beside the inputs (!40/4).
So a plan states how far each port's pins reach: `Port(net, reach=...)`
in `RowsPlan.ports`, each port of the rows once, `"full"` over the cell's
height, `"top"` from the lowest place that its column joins up to the
cell's top edge, `"bottom"` from the highest down to its bottom. The
generator states `"full"` for every port, so every plan that it makes
draws what it drew before: the golden hashes, the rows engine's 852
entries and the blocks' with their size variants, are unchanged. A
pinned column's extent, which the columns placed after it keep a pitch
from, is its places and on to its edge, so that a later column may take
its x beyond them; a port's twin's column reaches as the port's pin does,
as twins' columns are mirror images. Mirror images that are both ports
(`inp` and `inn`, `outp` and `outn`) must reach alike, and so must twins
that are both ports, which validation checks: in a symmetric layout each
net is routed as its mirror image is, and its pins are part of that. A
pin is drawn from its column's end as wired (its lowest or highest `m3`,
the pad of a via where that passes the column's end) to the edge. The
generator's order of the columns still ranks every port as spanning every
row, so that a plan whose reaches a block edits places its columns in the
generator's order. A `Port` is a statement of its own, as twins and
crossings are, not a choice on a column or a crossing: ports that cross
nothing need it too, and a plan lists the ports, which the schematic
names, not the columns of each, which the routing finds. Like every choice
of the plan it is required, so that a stored plan draws the same if the
generator's choice changes; plan.proto's field is `ports = 6`, and
`Reach`'s zero value chooses nothing. The rows' description names the edge
that a column reaches if it reaches only one (`column outn(L) at x = -0.89
um, reaching the top edge`), so that an edited reach shows in
`describe()`, in `finish`'s errors and in the golden files' description
hashes; a column over the cell's height is described as before, so the
generator's plans keep their descriptions.
*Rejected:* pins over their columns' own extent, reaching no edge (a
parent can't reach such a pin without passing over the cell, and blocks
side by side may have no height where their pins all are, which `connect`
needs; pins that reach one edge overlap near it); a stub at the edge
only (the column runs from its places to the edge already, and the stub
would add nothing to it); the reach on the crossing, as its `pins` are
(ports that cross nothing need it too); a default for ports that a plan
leaves out (the plan would draw otherwise if the default changed);
ranking a column in the generator's order by its reach (a block that
edits a reach would then have columns in an order that the generator
doesn't make); left and right edges (rows' pins are vertical columns,
which `connect`'s horizontal wires join; where along the cell a column
stands is the columns' order, not their reach); mirror images that reach
differently (a plan could then make a symmetric pair's pins asymmetric
by editing one of the two, which only the symmetry test after extraction
would catch; a schematic that declares different edges on two images
still gets pins that keep both, over the cell's height).

**The rows refuse a port joined at the left or right edge.** A schematic
may declare that a parent joins a port at the cell's left or right edge,
which a picture's arrow or authored routing's boundary reaches; the
rows' pins are columns, which reach the top and bottom only. So
completing or drawing rows (a stack's, or each of a composition's) whose
port the schematic joins at the left or right raises an error that
names the port and says that the rows reach the top and bottom only.
*Rejected:* drawing the generator's `"full"` columns and leaving `finish`
to find the pin short (the error would come from the drawn cell, not
the cause); horizontal pins in the rows (no block needs them, and a
picture draws them).

## Groups and composition

**Groups of rows come before own extent, for the keep-out.** The groups
proposal ordered its steps 3 (groups that share) and 4 (own extent)
before step 10 (keep-outs, a group whose columns are clear), as step
10's check takes the group's nets from the plans that a `Layout` drew,
which step 4 was to keep, and as its case of a ringed group needs rings,
which need own extent. But of step 4 the keep-out needs only those
plans, and its own case, a precise pair kept clear, is a group that
shares; while own extent's measure finds little in the merged blocks
(every well is on `vdd`, and all of the folded cascode's `tail`, the one
signal net with a well, is worth 0.28° of phase margin), the keep-out's
finds something in nearly every precise group: other nets' metal over
the gates of 15 of the blocks' 16 precise groups and PDKs (!55), and all
4 of the Miller OTA's (!58), which "the rows can't keep columns off
gates yet" was the commonest reason for in the blocks' `known_mismatches`.
So !69 builds step 3, of step 4 the plans that a `Layout` drew
(`Layout.plans`, which `finish` and a block's tests check the cell
against), and step 10 but for its ringed case. Step 10's check from the cell,
`techniques.uncleared`, joins those of `ic/ledare/layout/techniques.py`,
which step 2 began (!56). Own extent (spans, regions, taps, implants and
wells per extent, the own-well rule and the folded cascode's own well)
comes later, with step 5. *Rejected:* the
proposal's order (the keep-out would wait on a design that its own case
doesn't use, while its findings are in nearly every precise group);
step 10 with the ringed case built ahead of rings (step 9 is gated on a
measure of substrate coupling, which nothing has, and a ring needs own
extent); a keep-out without groups, on a row (below).

**A plan's rows may be groups, and the cell's rows are theirs in their
places.** A group (`Group`, written `group(name="pair", rows=(...))`) is
a statement among a plan's rows, which holds rows of its own, groups
among them, as the groups proposal designs it (plan.proto's `Group
group = 3` in `Row`'s `oneof`, with `name = 1`, `rows = 2`, `extent = 3`
and `columns = 5`; 4 and 6 are the design's ring and claim, which come
with their steps). Its extent is `"shared"`, the only one until own
extent: the rows around it and its own are drawn as if it weren't a
group. The cell's rows (`RowsPlan.cell_rows`, `plan.cell_of`) are the
plan's rows with each group's in their places, and every stage takes
them: the generator, validation, the library's stages, `Layout`'s ports
and pairs and the checks from the cell; so channels, crossings' channels
and `with_row` count the cell's rows, a plan whose rows are put in a
group keeps its channels, and a plan without groups is the same plan,
stored in the same bytes and drawn the same: every golden hash held, the
blocks' and the rows engine's. A group's rows are items, read as a
call's (`rows_of`): a row string's source is its line in the `rows=`
tuple, as among a call's arguments. `group` refuses at once a name that
isn't letters, digits and `_`, a choice that isn't one, and rows that
aren't a tuple, with `rows=("M1 | M2",)` suggested for a string, where a
tuple of one row's comma was forgotten; validation refuses those too,
and a name that another group has and a group without a row of
transistors. The edits `group_rows` (the cell's rows `first` to `last`,
neighbours in one list of the plan, in a new group) and `with_group`
change groups, and `group`, `row_of` and `row_name` read them. A problem
names a statement by its path into the plan (`rows[2].rows[1]`), adding
the cell's row where it differs (`(the cell's row 3)`); a group by its
name (`group(name="pair", ...)`); and a channel by the cell's rows and
the group it is in. `describe` lists a group over several lines, its
rows inside it, and its listing gives the plan back. `DrawnRows.groups`
has each group's region, its rows across the cell, and the rows'
description a line per group at its end, only for plans that have
groups. The shared-group oracle, which `plans_test` runs on `testing`'s
pictures and 40 random ones on each PDK: a run of rows, and a run of
those inside it, put in groups, draws the same shapes, pins, columns and
tracks, the description differing only by the groups' lines.
*Rejected:* groups as spans over flat rows (the groups proposal's
reasons: every composition shifts the spans, spans overlap in part, and
neither a listing nor the items could show a group's rows inside it);
paths numbered by the cell's rows only (a group's own statement has no
row of the cell, and the items nest); naming a row as "row 1 of group
pair" (a path reads back into the plan, and the cell's row is what
channels count); a group's description line among the rows' (the
oracle's description would then differ by more than the group's lines);
`group_rows` and `with_group` taking the extent and columns as required
keywords, as the plan's choices are (an edit, as `with_row`, changes
what it names, and `group_rows`' defaults are `group`'s).

**A group whose columns are clear keeps other nets' columns beside its
rows.** A group states `columns="clear"` (plan.proto's
`Group.Columns.CLEAR`; `columns_from_proto` for a block parameter): only
the columns of its own nets, its devices' terminals and bulks and its
tap rows' nets, cross its span, its rows in y and in x the extent of
their diffusion, dummies included. The library's rule 5
(`routing.keep_outs`, `place_columns`): a clear group's span is taken
for the columns of nets that aren't its own wherever their extents meet
its rows, whatever their pins' reach, so that each stands at the nearest
x beside it, in steps of a column pitch from where it would be, its
`m3` clear of the span; mirror images and twins at x and -x, both clear,
and a net that is its own image on the axis or, where the span takes
it, as a pair either side, as where another column takes it. The
generator places its columns so, and a block states the group in its
items, so that the channels are listed for the columns where they are:
an edit that makes a group of a completed plan clear moves columns, and
may give a twin a track from its column or take one, which validation
names in the channels (in `plans_test`, 7 of 284 plans of its pictures
and random ones so edited, where 61 had another net's column over the
group's span without it). The check from the cell, `techniques.uncleared`,
which `finish` runs on the plans that the layout drew: no `m3` of a net
that isn't the group's own crosses its span, the one that rule 5 keeps
clear, read from the shapes: in y the bands of the group's rows (of the
cell's diffusion and taps), and in x the extent of every `diff` shape in
those bands, its devices' channels, sources and drains and the dummies'.
It reads the cell, so it holds whoever drew it, and a block's own column
across a clear group, or over its end regions beside the gates, is
refused too. It checks what `clear` states; "no unrelated metal", the
matching test's rule at precise, is the intent beside it, and asks more, as it
counts the metal of every net that isn't the member's own terminals',
the other members' too: in a quad kept clear each input's column still
crosses the other device's gates (16.5 % of each member's gate area in
`matching_test`'s quad on sky130A, clear or not), where a plain pair
kept clear has none (the tail's gate's column, over 1.25 % of each
member's there, moves beside it). Nothing bounds a column's x but other
columns, as the rails span the cell, so the search always finds room
within its reach of 10000 pitches: none of today's plans lacks it.
Validation names a column that it doesn't, by the column that places it,
the group, its line and its span (`validating_test` narrows the reach to
show it), so that a later bound (own extent's rails) has its message.
`rows_check_test`'s cases pass DRC, LVS and the symmetry test on both
PDKs: a precise pair kept clear in a group inside one that shares, whose
loads' gates' column, which would be on the axis between its halves, the
library moves beside it; the quad kept clear; and the StrongARM's pair
kept clear, whose clock's column, on the axis over the tail, and
supply's pins stand beside it on gf180mcuD (on sky130A, at its earlier
sizes, they are beside it already). *Rejected:* a keep-out on a row
(proposals/done/matching.md's step 7, `Transistors(..., clear=)`):
one keep-out is enough, and a group is where the other techniques of a
matched group attach (a pattern, dummies around, a ring), as a quad of
two rows is one group, not two rows each kept clear apart; the span of
the gates alone, between the outermost gates (it would have cost less
width where a column crossed only an end region, as the 0.72 µm that
`matching_test`'s plain pair takes on gf180mcuD with nothing over its
gates, but metal over a member's source and drain couples to it too,
and keeping metal off the whole device is the practice that the term
names); the check taking the box around the group's devices' fingers,
recognised as fingers.py recognises them (it leaves out the end regions
beyond the outermost gates and the dummies, which the span holds, so
that a column over them, a block's own or a later rule's, would pass);
the check counting every layer (the keep-out moves columns, which are
`m3`; the other layers' metal over a gate is the matching
test's to count); the check taking the span from the routing's data (it
would check the library against itself); refusing a clear group whose
columns can't be kept off rather than placing them beside it (beside is
what it states); letting a block list the nets to keep off, or those
that may cross (aggressors and sensitive nets are intent of their own,
for another proposal, and the group's own nets are what its devices
say); moving a kept-off column to the nearer side only (a mirrored pair
and a net that is its own image keep their symmetry about the axis, as
everywhere else).

**Composition is planned as explicit demands and bounded evaluation.**
[groups.md](../proposals/groups.md) is the maintained proposal, incorporating
the separate review draft. Independent stacks will have local frames and
routing, with module-wide finger allocation and independent geometry checks.
Accesses, routes, pin and passive attachments declare demands before packing.
A deterministic default records its choices; unsupported or conflicting
choices fail for an author or offline optimizer to change. There is no
circuit-specific rescue search inside layout generation. This migration does
not implement those physical mechanisms.
*Rejected:* one global axis, implicit same-net conductor selection, and
freezing child geometry before parent connections are known. A finite set of
composable techniques is the goal; useful concrete techniques can precede
further generalization once their shared requirements are known.

**A shared well is binding; start with a rectangular band.**
The planned `well` declaration requires its members to occupy one legal
connected well. The first construction coordinates contiguous PMOS/tap runs
of adjacent sibling stacks before they are packed: use the largest enclosed
run height, keep shorter runs compact at the band's bottom, and place foreign
rows outside its complete boundary. Local implants, rails and tap coverage
remain explicit. A shared well alone neither removes taps nor proves service.
Unequal inverters and Miller must establish legality, edit behavior and area
on both PDKs before adoption. This is a planned technique, not physical
support in the single-stack migration.
*Rejected:* opportunistically merging independently drawn wells (a declaration
could silently change meaning); enlarging rectangles over foreign diffusion;
satisfying extra alignments through unspecified iteration. Connected local
rectangles with a declared joining strip remain a later valid alternative,
requiring checks for overlap, neck width, notches and complete-boundary
clearance. Their rejection for the first implementation is a scope choice,
not a claim that only rectangular bands can be supported.

**Compose independent row stacks as translations of local frames.** `Beside`
holds stacks or nested compositions left-to-right, aligned at their bottom or
top bounding-box edge. Finger allocation counts every occurrence in the
module before local completion; local drawings carry that allocation without
resizing or cloning the schematic devices. A generic `Plan` retains the
placement's concrete type, so ordinary row helpers still return `DrawnRows`;
composition returns a `DrawnComposition` with typed current-stack selection.
The first frame retains its origin. Packing uses the existing shape-clearance
rules, extracted into a shared module, and reserves exported columns and their
twins before extending their reach to the composition envelope.
*Rejected:* a common axis or equal row counts (would discard the point of
composition); allocating a full device independently in every stack (silently
multiplies schematic fingers); creating schematic child cells for physical
frames (changes electrical hierarchy); coordinate placement as the block-facing
composition API; automatic route discovery in this placement slice.

**Own-region membership and tap service are binding completed-plan records.**
For compositions, each contiguous local PMOS/tap run owns a rectangular well;
substrate rows/taps have a local service region but still share the substrate
bulk net. Completion writes typed `BodyRegion` and `TapCoverage` references.
Authored memberships must match the supported local topology; authored service
can select its eligible taps. Whole-plan immutable edits rewrite references by
logical identity and retain their IDs; stale external objects still fail.
The one-stack helpers keep their existing implicit local body rules. Shared
bands, cross-stack tap service and arbitrary well polygons are subsequent
constructions, not consequences of equal bulk net names.
*Rejected:* inferred sharing by overlap or net; a candidate well declaration
that can be ignored; distinct substrate service records interpreted as isolation;
rerunning default completion over explicit but invalid body/tap choices.

**Frame metadata supplies attribution candidates, not proof of geometry.**
Composition's finish check recognises fingers from actual shapes and schematic
nets, requires unique complete row coverage, checks row order and reflection
about each translated axis, and retains the schematic device correspondence.
Tap projection, contacts, distances and connected local well membership are
checked from the actual cell, as are the existing crossing, dummy and clear-column
techniques in each local frame. Expected well/substrate membership comes from
the binding body-region declarations, revalidated against the schematic, rather
than the generated row-kind metadata. A paired mutation of wells and row kinds
must still fail. Existing module-wide extraction and electrical
matching checks are unchanged. Mutation regressions cover wrong transforms,
overlapping row attribution, missing shapes and added well bridges. Both PDKs
exercise unequal/nested frames, a folded schematic pair, crossings and dummies
through DRC/LVS and extracted-name checks.
*Rejected:* global horizontal-band inference for the whole module; checking only
the shapes returned by the generator; trusting generated row kinds to decide
whether actual diffusion belongs in a well; assigning invented device identities to
ambiguous parallel transistors; weakening electrical equality to permit local
geometric reflection. Small fixtures use explicit existing metal operations
until the separate bounded-access/connection slice is implemented.

**Declared connections use compact terminal/rail exits and ordered corridor
lanes.** An access binds an exact stack, row occurrence, terminal or tap,
expected net and exit side. A terminal extends its existing m2 track; a tap
uses `rail_side`, an m1 extension with an outside via1/m2 landing at the
rail's y. The full via footprint, including intermediate-pad minimum area,
contributes to a fixed intrinsic envelope. Track extents and reflected mate
stubs are demanded before channel ordering/validation; rail pads before row
stacking. Root pins keep their reach to the final cell envelope,
while internal nets retain only local routing and compact exits.
*Rejected:* adding tall internal columns as access points; finding whichever
same-net metal is convenient after drawing; recursive "outside all exits"
bounds; extending tap diffusion to provide routing metal; an adjacent-channel
rail technique in this first slice (side exits suffice for the concrete
fixtures and need no synthetic channel). Other rail techniques can be added
when a concrete attachment needs them.

**Connection completion fills finite choices without geometric rescue.**
Endpoints and sides are authored. Missing corridors use the unique adjacent
join, missing lanes follow declaration order; explicit lane/channel choices
are binding. One m2-arm/m3-trunk tree connects several endpoints across one
gap. Nested children expose their boundary leaf stacks; hidden interior
accesses require explicit intermediate routes. The first slice defers a
child-export/path abstraction and passive/instance attachment demands. A
complete declared plan must connect every shared net and use every access.
Plans with no connection declarations retain the existing explicit-metal
workflow. Positive, fanout, nested and reflected-mate fixtures pass physical
checks on both PDKs; an opposing-arm fixture demonstrates default failure
and a legal authored lane reorder.
*Rejected:* endpoint search, iterative widening or circuit-specific routing
repairs; silently mixing omitted shared-net demands with declared routing;
implicit transit through intervening stacks; a general passive router before
its attachment requirements have a concrete production case.

**Connection certificates are checked against actual shapes.** Stored
landing origins, segments, mate rectangles and track-y maps cannot certify
themselves. Resolve the declarations afresh at the independently attributed
row positions, then check conductor-union and cut coverage, lane capacity,
root reach and spacing in the actual cell. Preserve same-net notch spacing
and non-joinable capacitor-plate obstacles. Flattened, net-resolved instance
shapes count as obstacles, but cannot certify a parent route; opaque external
GDS exposes only its pins to this check. Explicit route arms/vias remain
required even when another same-net path supplies global connectivity.
Root reach is checked even without declared routes and uses the final cell
bounds, including geometry added after composition. Shared internal exports
are not schematic ports and do not require root pins.
*Rejected:* trusting a cached generator shape list, accepting a different
surviving same-net stub, or using global connectivity alone to prove a
particular declared route; skipping root reach for imperative wiring or
checking it only against the earlier composition bounds.

**Passive attachment demands belong to the placement graph.** A `PassiveStack`
is a physical composition leaf made from existing intrinsic resistor/capacitor
drawings. Device order is top-to-bottom. An optional straight join between
adjacent devices aligns the selected terminal centres in x and connects on the
higher terminal metal. Without a join, intrinsic device centres align.
Resistor flips, capacitor contact sides, joins and access sides are binding
stored choices with typed references and retained plan-local IDs.
The local drawing measures terminal via stacks, side arms, body returns and
clearances before vertical packing; the enclosing `Beside` sees that complete
footprint before spacing frames or extending root pins. Passive side exits
descend to m2 outside the intrinsic geometry, including capacitor plate
clearance, and reuse the existing ordered m2/m3 corridor tree. This avoids
putting high-metal via stacks into already packed transistor channels.
*Rejected:* a Miller-specific compensation helper; placing passives after
packing and reaching whichever internal column survived; coordinate offsets
as the attachment contract; a second general router; implicit detours when a
straight join or side exit conflicts. The first slice requires transistor
columns for root pins; passive-only module pins, arbitrary device rotations,
hidden-child exports and instance attachments remain separate extensions.

**Passive geometry and connections are checked in the finished module.**
Re-resolve passive geometry from the schematic, native drawing rules and
declarations. Check actual conductor/cut coverage for each intrinsic device,
join and side access, and include all passive shapes in route obstacles.
Generated local bindings cannot move a landing or excuse a missing cut or
body contact. A resistor's reconstructed substrate contact belongs to its
passive frame, so transistor-row attribution excludes only that declared
extent; extra tap geometry still fails. Resistor bodies and NMOS bodies share
the same substrate net. Root pin reach includes the passive envelope.
Both left/right attachments, capacitor resizing and actual-shape mutations
are regression cases. Finished-plan revalidation carries schematic port-edge
intent; same-net spacing distinguishes a filled facing gap in a T/L-shaped
conductor union from a real unfilled notch.
Contact/via cuts can coincide exactly, but cannot partly overlap or abut like
metal: their union would violate the cut dimensions. A resized Miller repair
exposed that distinction through DRC; the actual-shape checker now rejects it
before DRC. All six newly failing Miller perturbations have explicit existing-API
repairs through DRC/LVS, with no repair search or size-specific dispatch in the
generator. Both MIM terminals still cannot share a straight side exit; that
bounded construction limitation is documented and checked on both PDKs.
*Rejected:* trusting passive placement metadata or global connectivity alone;
assigning a resistor contact to a transistor tap row; treating separate
passive frames as substrate isolation; requiring the whole bounding rectangle
of an L-shaped conductor to be filled to prove its two arms are joined.

**Compositions can declare a minimum physical separation.** `Beside.min_gap`
is a nonnegative integer distance in nanometers between adjacent child
envelopes. Packing takes the maximum of this requirement, physical clearance
and corridor capacity; it does not add the gap to the other requirements.
Nesting scopes the requirement to selected siblings. The finished-cell checker
checks the separation of their leaf frames. The Miller trial needs deliberate
separation between the core and the second-stage well to retain the input
pair's well-edge matching; minimum DRC spacing alone does not express that
intent. Zero preserves existing packing.
Frame bounds are reconstructed from the declarations, then extended by the
actual attributed wells, diffusion, taps and passive bodies/plates. Stored
bounds alone cannot prove separation or corridor capacity. Mutation checks
cover forged smaller bounds and expanded or abutting body geometry, including
compositions without declared routes. Parent metal routing does not enlarge a
device frame's intrinsic envelope.
*Rejected:* absolute child coordinates; a Miller-specific well-offset rule;
reserving unused routing lanes to create physical space; automatically
searching for a gap that passes a matching metric; trusting generated frame
bounds when actual well or passive geometry extends into the declared gap.

## Coupling techniques

**The coupling proposal passes plan constraints separately from row
items.** In [proposals/coupling.md](../proposals/coupling.md), shields and
spacing are proposed through a keyword-only `constraints=` sequence on
`Layout.rows` and `Layout.plan_rows`. Rows, taps and crossing places stay
positional items: their order says where something is drawn, whereas
shielding and spacing constrain named nets across the whole plan. The
keyword keeps that difference visible in Python, as the proposed proto
already does with separate `shields` and `spacings` fields beside
`rows`. Completion uses the constraints before deciding routing; edits
to a completed plan still leave its other decisions alone. This changes
the proposal only; the API additions remain unbuilt.
*Rejected:* shields and spacing among positional items (their position
would have no meaning in a sequence whose other positions name rows or
channels); adding them only after completion (the routing would already
have been decided without them).

**Column shields are stack-local routing requirements checked from metal.**
`Shield(net, by=...)` is stored in `Stack.shields`, independently of ordered
rows and columns. The immutable `shield` editor retains row references and
Plan IDs. State shields before completion so the generator orders tracks for
the resulting columns; authored completed plans retain their explicit orders
and validate against the same library rules. Completion and drawing reserve
each victim and its two flanks together, including routing images and twins.
Only equal-net columns at exactly one x can share metal, and keep-outs apply
to victims and shields alike. Unchosen shields leave existing shapes unchanged.

Layout checks supply/ground roles after image/twin expansion, both before and
after completion, so a mapped signal net cannot become a shield. The rows
library checks that each victim has a column and a matching tap rail inside
its extent. Wiring follows the actual victim metal, including pin reach,
merges overlapping shared shields and joins every crossed tap rail through
an `m1`–`m3` via stack. It adds no channel tracks. `finish` independently reads
the cell's victim strips, continuous shield metal a pitch away, and local
via1/m2/via2 paths to each rail; connectivity checks the complete nets. Unit
corruptions remove shield metal or one rail's via even where another rail
keeps the shield connected globally. Physical cases cover axis, mirrored and
shared shields on both PDKs through DRC/LVS and extracted mirror comparisons.

Independent stacks retain their own shield requirements after composition.
Packing reserves exported columns' flanks through the composition envelope,
and drawing extends both together. Frame checks attribute victim columns by
their local bounds but check their entire actual reach, so another stack's
same-net column is not implicitly shielded. Bounded-access completion,
drawing and independent connection checks include the shield columns and via
footprints in their intrinsic envelopes. Unequal-height and nested fixtures,
both alignments, same-net victims in separate frames, and declared exits cover
this integration; removing only an exported shield extension must fail even
when the local shield and rail connections survive.

The mirror bank chose `ibias_shield` through its parameters after comparing
both settings with sweeps, while the rows engine drew it (its picture, which
replaced that layout, states the shield). A full GF180MCU sweep checked all
electrical specs; focused sweeps compared coupling, nominal output steps and
area on both PDKs, and the block's tests checked all specs on the adopted
layouts.
GF180MCU reduces output-to-bias coupling from 11.05026
to 8.14833 fF (`outd` 6.26036 to 3.37388 fF), the worst nominal step kick
from 7.115 to 5.422 mV and `outa`'s 1 % settling from 77.75 to 60.55 ns,
in the same 68.98 × 31.41 µm cell. SKY130 reduces total coupling from
19.28045 to 16.32657 fF (`outd` 9.56077 to 6.62093 fF), the worst nominal
kick from 6.185 to 5.258 mV and `outa`'s 1 % settling from 123.15 to
111.95 ns in the same 66.74 × 26.845 µm cell. Grounded flanks add unequal gate-metal
coverage: 7 % of M0, 4.81 % of M4 and 2.62 % of M1/M2/M3 on GF180MCU.
SKY130 covers 8.88 %, 6.22 % and 3.56 %, respectively.
This introduced a `same metal` geometric shortfall there; the deliberate
tradeoff was listed in `known_mismatches` and the README, alongside SKY130's
existing shortfall. (The bank's picture, its layout now, stands its columns
beside the rows, and its `same metal` shortfall is the middle rows'
collectors'.) Electrical tests do not model metal-induced stress.
The coupling and transient limits retain their unshielded regression
baselines. The bank's golden shapes change, while its schematic identity
and all other blocks' unchosen layouts stay the same.

*Rejected:* putting shields among positional row items or on a global axis
(routing belongs to Stack); deriving shields automatically from `Sensitive`
(step 4 remains gated); adding only after completion (track ordering must be
able to use the constrained geometry); joining shields to channel tracks
(adds unrelated tracks and vias); trusting router column coordinates or
net labels alone to certify a shield (misses missing metal or rail vias);
checking only the authored shield net's role (its image may be a signal);
checking shields only in the original frame bounds (misses exported reach);
applying one stack's declarations to every same-net column in the module
(composition retains independent routing scopes);
waiving metal-coverage shortfalls implicitly because electrical tests pass;
changing numerical limits during the comparison (would confound the retained
regression baseline).

**Column spacing's evidence gate is met by a transient/matching trade-off.**
The mirror bank's comparison (`ic/blocks/mirror_bank/column_spacing.py`,
removed with the bank's rows-engine layout; git keeps it) used the unchanged
schematic, sizes and picture through the ordinary sweep, DRC, LVS,
extraction, matching and declared spec protocol. On GF180MCU, ten
pitches between `outd` and `ibias` reduce the nominal worst kick from 7.115 to
5.800 mV and 1 % recovery from 77.75 to 64.75 ns at unchanged area, preserving
`same metal` at 0.875 % against its 1 % limit. The production shield does better
electrically, 5.422 mV and 60.55 ns, but raises that geometric difference to
4.375 %. Moving the existing ground columns has the same matching shortfall.
The existing clear group changes no shapes. All 720 column orders reduce to
28 physical cells; their GF180MCU nominal sweeps give a smaller transient
improvement, with the fastest ordinary order retained as `best_order`.
Spacing has lower wiring loading than the shields too. This meets coupling
proposal step 3's evidence gate for an explicit choice alongside the built
shield, without changing any requirement,
limit, exception or default. Step 2's adopted shielding and its recorded
metal-coverage exception remain as they are. Steps 4 and 5 remain gated;
step 6 still needs an application's sampling budget.

The retained tool instruments the existing placer with bounded exclusion
bands rather than copying its algorithm, and reuses the ordinary bank's
build and selected specs. Its tests compare baseline/clear shapes, actual
column distances, the coverage trade-off and restoration of the placer.
It is outside the pure block sources; the shield control uses the production
API, while spacing remains experimental. The future statement, storage,
validation and independent shape check remain step 3's implementation work.

*Rejected:* ranking solely by coupling or settling (ignores a newly failed
matching requirement); inferring a numerical mismatch penalty from metal
coverage or Monte Carlo differences (the model does not represent that
effect); changing the shield adoption or its recorded exception in this study;
claiming spacing always helps (larger spacings can worsen coverage); using this explicit
choice as evidence for automatic routing; changing production defaults as
part of establishing the gate.

**Column spacing is a stack-local lower bound, checked from actual metal.**
Coupling proposal step 3 implements `Spacing(a, b, pitches=k)` and
`Stack.spacing(...)`, stored independently in `Stack.spacings` and its proto.
Canonical nonempty net sets make equivalent edits idempotent; overlapping
bounds combine by maximum. Disjoint sets and a positive uint32 pitch count
are checked at construction, and completion requires every effective net to
have a column. The immutable edit preserves row identities and Plan IDs.
Completion retains the statements while choosing tracks around their column
positions; completed plans retain and validate their authored orders.

Every pair across the sets is constrained along with its simultaneous routing
image or twin pair. Independently closing each set would impose extra pairs
that the author did not request. The existing finite column search applies
these bounds where extents overlap, including pin reach, within the same
reservation of ordinary columns, shields and clear groups. Multiple bounds
use the strongest distance. A shield cannot also be required more than its
one pitch from its victim. Unchosen spacing changes no cells or golden hashes.

`finish` independently measures the actual `m3` gap, at least
`k * column_pitch - column_width` where y overlaps. This equals the stated
centre separation at the library's ordinary column width and also catches
widened columns and landing metal. Tiled extensions stay attributed to a local
frame when they join its column; each rectangle is checked at its own y so
separate extents do not acquire a constraint. Translated frame checks retain
stack scope when nets are shared, with both alignments and unequal heights.
Unit corruptions shift, add or widen metal, including only an exported tile;
physical cases cover axis/mirror columns, sets, twins, crossings, shields and
clear groups through both PDKs' DRC/LVS and extracted mirror checks.

The bank replay stated spacing through this API instead of injecting
exclusion bands. Its ten-pitch replays reproduced the GF180MCU and SKY130
measurements, including the passing GF180MCU metal-coverage bound. The ordinary
bank kept its adopted shielding, parameters, limits and recorded exceptions.
Automatic routing, track rules and an application sampling budget keep their
separate evidence gates.

*Rejected:* treating the two net sets as independent mirror closures (adds
unrequested pairs); summing bounds (they are minimum distances); assigning
spacing by global net name across frames; checking router or pin coordinates
instead of metal (misses added, shifted or widened shapes); using a bounding
box across rectangles at different heights (invents overlap); keeping the
experimental exclusion-band router as the implementation; changing a block's
production choice or matching contract as part of offering the technique.

**Spacing attributes export metal through complete physical connections.**
Independent review exposed asymmetric widening and remote `m3` landings
that preserve root pins and pass DRC/LVS while violating the declared gap.
Attribution starts with actual `m3` overlapping the local frame and follows
all same-net conductor and cut shapes. Same-layer contact joins conductors;
cross-layer overlap needs a cut connecting those layers in the PDK. Paths
may leave the frame's x projection and return, so the traversal keeps them
intact. Only reached `m3` overlapping that projection enters the comparison,
at each rectangle's own y extent. Another stack's columns outside the
projection stay excluded even when the nets are joined.

Regressions widen exported tiles on one side and add via-connected landings
through direct paths or outside detours, on both PDKs with top and bottom
alignment and unchanged root pins. Valid originals and shared-net scopes
pass; removing the remote via is a negative control for attribution.

*Rejected:* equal-centre grouping (misses asymmetric widening); following
only continuous `m3` (misses via-connected landings); clipping intermediate
paths (loses re-entering connections); joining cross-layer overlap without
a cut or using net labels alone (includes disconnected metal); measuring
all reached `m3` throughout the module (spreads a stack's constraint);
measuring a component's bounding box (invents metal and y overlap).

**Coupling classifications guide deterministic column-order completion.**
Coupling proposal step 4 reads the existing local `Sensitive` and `Aggressor`
classifications, including bias/clock role defaults, only while completing
open row stacks. A segment and its mirror image or twin are one placement
unit. Sensitive units come first, unclassified units next, aggressors last;
either member's sensitivity takes precedence over aggression. Within a class,
retain the existing kind (paired first), reach (longest first, with ports
ranking as spanning every row) and segment-name order. Thus classifications
and input collection order cannot split a pair or make tie-breaking unstable.
Compositions pass the module's classifications to each local stack; nets with
no column there have no effect. Child-module classifications remain local.

The result uses the existing `Stack.columns` and Plan storage. Completed and
authored plans are validated without reapplying the heuristic; `with_columns`
remains the explicit override. The fixed drawing rules and nearest-legal-x
placer stay unchanged. Ordering is a best-effort first attempt, with no
physical-neighbour, minimum-separation or performance guarantee. Explicit
shields and spacing retain those physical contracts. The ordinary checks
still judge generated and authored layouts alike.

This supersedes the original proposal's automatic supply-neighbour/separation
policy and its coupling-benefit/scorecard gate. The framework prioritizes
expressible design choices and predictable manual control over optimizing its
default. Checks cover priority, both-role precedence, whole mirror/twin units,
role defaults, nested composition, deterministic completion, serialization and
manual overrides. A cheap coupling estimator is dropped because it has no
immediate consumer; extraction and behavioral benches already evaluate layouts.

The StrongARM plain pair explicitly retains its characterized column and
selected channel-track orders through the existing Plan editors. The new
default changes clock/load cancellation enough to fail its retained GF180
numerical-refinement cases. Authored choices preserve its nominal geometry
on both PDKs and both crossing styles, with unchanged contracts and limits;
the generator remains available for unchosen alternatives and other blocks.
The double-tail plain pair likewise retained its characterized column and
input-channel orders, preserving the nominal layouts behind the proposal's
measurements, until its rows-engine layout was removed. Quads continue to
use completion defaults. These are concrete manual choices, not block
exceptions in the framework.

*Rejected:* simulation-driven or score-based selection inside completion
(unneeded for a deterministic starting order); silently adding shields or
extra spacing (those are authored techniques with costs); treating priority
as a physical guarantee (the existing placer chooses x from terminals and
available space); reading classifications again when drawing a completed plan
(would undermine stored/manual choices); requiring a new motivating coupling
case or improved electrical performance to accept this completion policy;
adding an estimator or a new plan format without a consumer.

## Tests

**A matrix of rows is checked with each PDK's signoff DRC and with LVS.**
`rows_check_test_<pdk>` lays out pictures of rows (finger counts, widths
and lengths from the minimum up, interdigitated and mirrored rows, taps on
every side, latches, cross-coupled quads whose gates and drains cross the
axis, current-mirror loads whose diode is on one side, alone, with
cascodes, with a second stage, driving a mirrored pair's gates crossed and
above a row of lost nets without a twin, the blocks' own pictures, the
StrongARM's as it was before its PMOS shared one row), via
stacks and a chain of blocks, and runs DRC and LVS on each;
writing it found eleven rules the first rows broke. Cases with symmetric
or mirrored pairs are also extracted and compared with their mirror images,
as blocks' symmetry tests do, unless a case says why its layout gives them
different parasitics on purpose (`asymmetric`, as for mirrored halves
drawn unalike): the first crossing of nets over the axis that passed
the StrongARM's test failed it in other pictures (see "Nets that cross the
axis"), a current-mirror load's picture failed it as the OTA did, and a
telescopic OTA's did on SKY130 until twins' tracks were mirror images too
(see "Two nets without an image"). On SKY130 it also checks the nitride
poly cut's spacing, which Magic's deck doesn't. Where
the PDKs' rules can't be expressed in `LayoutRules`, rows are conservative:
wells keep the spacing of wells on different nets (GF180MCU allows 0.6 µm
for one net, 1.4 µm otherwise), NMOS rows' substrate taps must not be
across a well (SKY130's latch-up rule measures around wells), and a well
tap row needs a PMOS row in its well (a well of taps alone is too narrow).

**The rows engine's golden test pins `testing`'s pictures and random
ones.** `rows:golden_test` pins, on each PDK, the nine pictures of
`testing.py` (`INVERTER` to `STUCK`) with their ports and without; the 8
that can't be laid out, from `rows_test`'s tests of errors, now
`testing.faulty`; and 400 random pictures from fixed seeds: 300 of two to
four rows, the first 100 of them those that `routing_test` checks, and 100
of up to six rows between two tap rows. Of the 300, 43 (GF180MCU) and 40
(SKY130) route only turned another way than the cheapest, and of the 100,
23 and 18 do; about half have nets without an image, a quarter twins and
half nets routed on each side of the axis apart. That is 852 entries, 21 of
them errors. Since !56 it also pins `testing`'s quad with its inputs'
crossing placed in each of its seven channels, and both its pairs between
its rows in either order, on each PDK: 18 entries more (see "A pair crosses
the axis in the channel that its plan names"). Since proposals/done/matching.md's
step 6 it also pins six of the pictures (`INVERTER`, `PAIR`, `MIRROR`,
`QUAD`, `MIRROR_LOAD` and `TURNED`) with one and with two dummies at each
end of every row, and the dummies that the rows report with them, which
LVS, the names check and the fingers take, on each PDK: 24 entries more
(see "A row's dummies are a statement of its plan"). The shared fixtures
also include `LATCH_IN_A_ROW` from `rows_test` and `rows_check_test`,
`TAPS_BETWEEN` from `rows_check_test` (two fingers per transistor), and
`INVERTER_BELOW_TAP` from `layout_test`: twelve more entries, with and
without ports on each PDK. Their existing tests use the shared pictures,
so a change to these arrangements reaches the golden checks too. Adding
these representative cases first keeps the change local while covering
tap arrangements and crossings absent from the original corpus.
*Rejected:* copying their pictures into the golden test (the functional
tests could drift from what it pins); moving all layout fixtures at once
(a larger refactor than these gaps require).

The golden test doesn't pin the other pictures that the stages' tests draw
inline, such as `routing_test`'s `THREE_LOST` below another row;
nor all the cells that the layout package's tests draw with `Layout`:
the other cases of `layout/rows_check_test.py`, among them the corner cases
of nets without an image and of crossings, and the layouts of
`layout_test`, `hierarchy_test` and `check_test`. The shared pictures cover
the arrangements above, but not every size or surrounding shape those
tests draw, or `check_test`'s `_TRANSISTORS` with taps between several
transistor rows. Nor are the resistors, capacitors and via stacks
that `passives_test`, `passives_check_test`, `primitives_test` and
`hierarchy_test` draw outside the blocks pinned: resistors and capacitors
are pinned only as the CDAC, the RC lowpass and the voltage divider draw
them. All of these are guarded only by their own tests' assertions, and
those of `rows_check_test` and `passives_check_test` by DRC and LVS too; a
change meant to draw the same compares what they draw before and after, as
the split of the rows engine into a package did. Pinning them needs the
inline pictures moved into `testing`, and the layout package's cases
(blocks laid out with `Layout`, beside the code that checks them) moved
where a golden test can draw them; that is left to a change of its own (see
"Pinning the remaining layout test cases" under Deferred in layout_library.md). An entry is known by its name, not by what it is drawn from: a
change to `testing`'s pictures, transistors or ports, or to the numbers
that Python's `random` gives for a seed (another Python version may give
others from all its methods but `random()`), changes entries just as a
change to the engine would, so such a change is made and its golden file
updated on its own, not with one to the engine.
*Rejected:* the blocks' hashes only (their layouts have no nets without an
image but the OTA's twins, none turned another way by its sizes, and none
that can't be routed however it is turned); random pictures only (NMOS rows
above a tap row or between two: no wells, nothing but rows); a hash of each
entry's picture, transistors and ports beside its other hashes (it would
tell a change of an entry's input from one of the engine, but such a
change is code, which its diff shows, and a port can't make the random
pictures without Python's `random`, so it gets its inputs from this test
all the same).

**Plans that the generator doesn't make are drawn at random in the
tests.** The golden test and `generating_test` draw only generated plans,
so the library's rules had run only on the generator's choices: its
columns' order, its twins and crossings and its track orders. `plans_test`
plans each of the tests' pictures that can be laid out and 40 random
pictures of `routing_test`'s kind per PDK, in each of the first four ways
of turning their rows, those of them that route (the design asked for
every way that routes, but a picture of n rows of transistors has 2^n
ways, and four keep the test to about 12 s), through `testing.Picture`
(whose `plan`, as `generating.plan_way` now does, takes twins and
crossings other than the generator's, and gives the generator's columns
and tracks for them), and changes each plan at random within the rules:
the columns permuted and the other of a pair listed; the crossings
reordered and the other net of a pair rising; the lost nets paired as
twins otherwise; and each channel's tracks in an order at random that
keeps the straps apart, cut into bands at random that keep a pair that
shares an index together, the pair's second track anywhere after its
first, and twins that may be listed where they get no track listed or not.
Each of the 988 plans validates and draws by the library's rules: mirror
images' and twins' columns at x and -x, on the side of their terminals off
the axis, a segment that is its own image on the axis or as a pair either
side of it, each side of a split net on its side, mirror images' and
twins' tracks on one index where they don't overlap, every net connected
and only to itself, the pins over the cell's height, and `DrawnRows`
agreeing with the shapes; and validation's copy of `routing.place`'s
steps, which `draw` routes from, gives what `place` gives. 948 of them
draw otherwise than the generator's plan of their way. Then the
generator's plan of each picture's first way that routes (91 pictures'
plans) is changed 12 times at random, once each time, in a way that may
break a rule (a statement dropped, added, moved, turned or doubled, a port
added): of those 1,092 plans, 868 are PlanErrors with validation's
problems, 221 validate and draw by the rules, and 3 are rows too far from
their tap, as when a row is drawn twice; none raises anything else. With
the check of a channel's order against its straps removed, the drawings
short; with the check that a channel lists its tracks removed, `draw`
raises KeyErrors; with a pair's tracks put on one index only where they
are listed next to each other, pairs listed apart are drawn on different
indices; each fails the test.
*Rejected:* only plans picked by hand (they test the cases thought of); a
search for plans that break the library (a second engine, and slower
tests, for what random changes already find).

## Deferred

* **Denser layouts.** Rows put every port on its own column, and every
  channel between rows has a track per net in it. Tracks over the
  transistors and shared columns for supplies would make cells smaller and
  their nets lighter. Pins only where a parent needs them came with !49
  (see "A port's pins reach over the cell's height, or from what they
  join to one edge"): the StrongARM's outputs on SKY130 had about 4.8 fF
  of wiring each, as much as their 5 fF load, a fifth of it on the pins'
  columns below the rows that use them, so it met its 0.5 ns limit
  post-layout only with a larger input pair and latch than its schematic
  needs (see its README).
