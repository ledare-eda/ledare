<!--
SPDX-FileCopyrightText: Lumiary AB
SPDX-License-Identifier: Apache-2.0
-->

# Ledare design decisions: the layout library

What a layout is, resistors, capacitors and diodes, hierarchy and pins, GDS, and
golden tests. The rows' placement is in [rows.md](rows.md), the routing on
placed terminals and its clients in [routing.md](routing.md), and DRC, LVS and
extraction in [signoff.md](signoff.md).

For a layout library change, also scan [The layout library](#the-layout-library)
for applicable entries, including when a more specific topic applies.
[Before changing Ledare](../../../AGENTS.md#before-changing-ledare) explains how
to select entries and follow references.

## The layout library

**The layout's geometric core moves to Rust in stages, from the rows' placement,
each piece behind an in-process Python extension that every Python caller of it
calls, so that no logic is in both languages; the routing's lowering moved
whole, as a program on messages, written beside its Python and switched to once
the two agreed on every request.** In Python, a block's author can read and step
through the code that draws the block, and speed is no reason yet. The stages
remain functions of plain data, and the rows' checks return structured problems,
which the crate says in words for Python to raise. The rows' placement moves
first, as the Stick front end builds a diagram's graph on the placed rows and
the stick view draws their plan, both in Rust (proposals/done/rows_in_rust.md).
With it move what it reads and others read too: `tech`, the spacing,
`primitives`, `mos` and `passives`, the tap distance, and the rows' gaps and
facing (`rows:placed`), which the lowering, sign-off and `Layout` then call
through the extension. Each step turns its Python module into calls of the
extension, with its functions and types as they are, so that Python's tests test
the Rust and the layout goldens gate the step against the Python it replaces; no
step moves a layout.

The rows' placement has moved, with all that it reads: the rules, the spacing,
geometry's algorithms over many rectangles, the devices' drawing, the tap
distance, `rows:placed` and each of the placement's stages, which `Layout`
placed through one call on messages until step 17, as the drawing program does
now (draw/draw_rows.rs; rows.md, "The rows' placement is a package of its own,
..."): its stages' tests move into the crate beside it, and its Python keeps
only the calls that callers outside the crate need. Then its inputs moved, so
that a program that places rows calls no Python
(proposals/done/procedural_layouts.md, step 2a): the request's derivation from a
layout's module and statements and the rows' pairs' check (the crate
`rows_inputs`, which rows/inputs.py calls), and the rows' problems' words
(`rows::messages::rendered`, which `DeclarationError` calls). Then
`Layout.state`'s check of statements against the layout (step 2b), so that a
procedural layout's host refuses a statement at its call in the check's words:
layout.py's `_state_problem` and the helpers that only it called, and
techniques.py's `cleared_rows`, in the crate `statements` (`state_problem` and
`cleared_rows`, state.rs), which `Layout.state` and `Snapshot.state` called
through `_core` until step 17, on what the check reads of the layout as data,
the circuit's package and module, the rules, the rows' names, frames and kinds,
and on the circuit's symmetry, `circuit::symmetry::partial`'s. Now the crate
`techniques`' `uncleared_rows`, which `finish` runs, calls
`statements::cleared_rows`, and the drawing program and the host validate
statements through `statements::stating` and its variants
(`stating_but_images`).

Then `geometry`'s values, `Rect` and `Transform`, and `cell`'s `Shape` and `Pin`
(proposals/done/layout_in_rust.md, step 2): they are the extension's types,
whose logic is the crate `geometry`'s alone ("A value type's data may be in both
languages, ..."). Then `Instance`, a cell placed in another, the extension's
object: its name, cell and transform its Rust's, each exactly of its type, a
str, cell.py's `Cell` and a `Transform`, made and set so, each refused otherwise
with a TypeError that names its type, so that a walk of placed blocks reads them
without a call of Python's; its moves calling its parent's `_check_open` and the
transform's own `moved` and constructor, as the Python did, so that they refuse
in the same order and words; an object of its own, compared and hashed by its
identity, that can't be subclassed, pickled, copied shallowly or weakly
referenced; deep-copied as `copy.deepcopy` copied its fields, the copy standing
for it in the memo before they are copied, so that `Layout._fork`'s copy held
one copy of each instance whichever of its cell and a list of it the copy
reaches first; found by the collector through its cells (`__traverse__`); and
read by `layout_state` by its fields. Then `Cell`, whose geometry is the
extension's, `CellBase`, of which cell.py's `Cell` is made: its name, whether it
is finished, and its shapes, instances and pins, each a list of its own kind
(`Shapes`, `Instances`, `Pins`) that holds the extension's objects themselves,
so that an item is the same object whenever it is read, and was through
`Layout._fork`'s copy; the cell holds each list as it held a list, given as it
is, live, so that a name for it sees the cell's changes, and set anew by
assigning a list or a tuple, read into a new one, or a list of the kind, shared;
each list has of a list's operations those that the layout's code uses, refusing
in a list's words, lacks the rest, and is iterated as a list is, live, by
position; the cell's records stay its Python's, in its `__dict__`, while `add`,
`place`, `pin`, `freeze` and `bbox` are the Rust's. The stubs type the lists as
what they are, so that a parameter that takes one is a `Collection` where it
iterates and a `Sequence` or the list's kind where it indexes, and `+=` of one,
which PyO3's stub can't give back, is `extend`. *Rejected:* a Rust `Cell` that
holds Python's lists (exact, and cheap only because Rust owns none of the
geometry, which the library, the flattening and the GDS would then read through
Python); read-only tuples with explicit mutators (the cleanest end, but each of
the ~270 sites that change a cell's lists moves first, against step 2's
"Python's API as it is"). Then the library's encoding, the crate `cell_library`
of the package `model/`, which depends on no directory below it (its
`dependencies_test`): a cell's message is its drawing, `Geometry`'s fields 1 to
3 (shapes, placements, pins), which the crate writes from the Rust's data as
protobuf's serializer writes proto3, and its records, every field after them,
which cell.py's `_records` writes deterministically and the crate appends, the
whole the message that protobuf writes deterministically of both, as it writes a
message's fields in their numbers' order, so long as every drawn field is
numbered before every record, which cell_test.py holds to cell.proto; its
fingerprint hashes a canonical form that the crate makes of that message, its
records read as the bytes that Python wrote, never written again; and
`Cell.cells`, `fingerprint` and `library` walk the cells in Rust, a library's
sources merged once per cell that it reaches. The drawing program writes the
records in Rust (step 6), by buffa (`cell_records`), as protobuf writes them
deterministically, which a test holds on every record kind, of every cells file
and of seeded records; it writes a child's cells back as read (`Tree::bytes`),
never decoded and written again, but for a cell where the library's merge
changes a shape's source, which it writes again with the merged sources, its
records by `cell_records`, as the Python's library writes it. The merge gives
each shape the highest source among the shapes alike to it but for their
sources, in every object of the cell's name that the library reaches, the cell's
own included: two copies of a cell below two parents alike, or two shapes alike
in one cell, one GENERATED and one BLOCK, are both written BLOCK. And `_records`
stays the writer of what Python draws, the extension's scaffold, until step 17.
*Rejected:* the extension's records written by buffa too (a second writer of the
cells that Python draws, while the scaffold lasts); that merged cell written
back as read (its sources wouldn't be the library's) or refused (a block whose
children draw one cell along two paths would reach it). Then its decoding:
`from_library` reads a library's drawing in Rust as protobuf reads it
(`cell_library::read_library`), and makes each cell once, by cell.py's `Cell`,
in the Python's order and words, its drawing in Rust and its records by
cell.py's `_read_records`, of its geometry as protobuf parsed it; a cell's
placements' names found by their hash (`cell_library::Names`), not by
`Cell.place`'s reading of every instance before. The crate reads the wire
itself, as it writes it, so that the records stay what protobuf alone reads; it
accepts what protobuf accepts, skipping an unknown field, one of another wire
type and a group, as the Python, which read the parsed message, never refused
one; and its walk keeps a stack of its own, so that a library deeper than
Python's recursion, which the Python refused (RecursionError), is read.
*Rejected:* buffa's generated `Library` (it would read every record a second
time, which cell.py reads, and its reading of what protobuf skips would have to
be held to protobuf's); refusing a message that doesn't encode back to its
bytes, as `exact_message` refuses the dummies' and the turned devices' (the
Python never refused one, and a library parsed from a newer schema's bytes keeps
unknown fields); the records parsed again from their bytes (a second parse
refuses or recurses where the caller's had not). Then its flattening:
`Cell.flat` and `Cell.walk` are the extension's iterators, on the crate
`cell_flat`'s walk, which keeps a stack of its own and reads each list when the
Python's loop read it; a level's transform is composed once, in 128 bits, from
geometry's linear part of a transform, with the box of its cell's coordinates
that hold 64 bits at every level up its path, so that a shape is placed once,
however deep, and refused exactly where the Python's move of it, level by level,
passed 64 bits. A frame holds its instance's name alone, and a shape's path is
made when its frame gives its first shape, one path held at a time, so that a
walk's paths are its output's, however deep; the frame that the walk left last
is held until the frame below reads its next instance, as the Python's loop held
the instance that it had walked; and a step asked for from within a step is the
ValueError of a generator already executing. An instance's name and transform
are read as the walk enters it, where the Python read them again for each shape
below it; cells that place each other raise when the walk meets one again, where
the Python's recursion went on to the interpreter's depth. *Rejected:* the
Python's generators over the Rust's lists (each shape passed up through a
generator for each level and moved at each); a list made whole at the call (the
generator's laziness lost: the items before an error, and a list's changes as
the walk goes). Then a cell as GDS (step 2): the crate `cell_gds`, beside
`gds/`, which knows nothing of Ledare's cells, writes the file of a cell's
`Library` message (`Cell.library`), which gds.py gives it through `_core`, as
gdstk wrote it, to the byte, every drawn shape as a rectangle ("Drawn shapes are
written to GDS as rectangles, without merging"), and the cells drawn elsewhere,
read on `gds/` ("Cells drawn elsewhere are read and written on gds/, ..."). Then
the cells' message read with no Python (step 2's children's cells): the crate
`cell_tree` of `model/` makes a library's bytes into its cells as `from_library`
makes them, in its order and words, its records' refusals `Cell._read_records`',
and gives `Cell.walk`'s and `Cell.flat`'s items of them, on `cell_flat`'s walk,
and names.py's `flat_name`; what reads a drawn cell without drawing it reads it
so, sign-off's checks and step 6's program, which links it in draw/, and its
tests, its comparison with cell.py through a test-only extension that links it
alone. Its message is buffa's generated `Library`, each record typed, as
Ledare's Rust reads protobuf, while `from_library` keeps the library's own
reader, `cell_library::read_library`: that reader leaves the records as
protobuf's bytes for `_read_records`, as a Python `Cell` holds them while Python
draws (the drawing's children, golden tests, sign-off's Python), and the tree,
which no Python reads, needs them typed. A test reads every cells file of
model/testdata/ through both and gets the same cells, names, shapes, placements
and pins. buffa reads the tree's library, and `cell_gds::read` the one that
`cell_gds` writes, to protobuf's depth, with no bound of its own on unknown
fields or elements, which protobuf has none of, and differs in three things that
no writer of protobuf writes: it refuses a field of a number that the schema
knows in another wire type, which protobuf keeps as unknown, and a varint of ten
bytes whose last holds bits past 64, which protobuf drops, and it reads a tag of
more than five bytes, which protobuf refuses; the comparison holds every other
outcome to protobuf's and cell.py's, on seeded changes to the files' bytes, and
those three to exactly the messages that hold one. DecodeError comparisons
ignore protobuf 35's new backend-specific diagnostic suffixes: native decoding
keeps its existing generic error, while cell errors are compared in full.
*Rejected:* the library's own reader extended to the records (a second hand
decoder of every record, which buffa's generated code is); the tree as the
extension's `Cell`s (Python objects, which a program with no Python can't hold);
a filter that drops the two that buffa refuses before it reads (a schema-aware
reading of the wire, the second decoder again, for what only a corrupted file
holds); child_cells.py's lookup by a Python generator's identity, now (a key
that no Rust program has: it moves with step 6's program, which takes the same
`--child` arguments and finds a child's library by its module). Then the
children's cells (`child_cells`), two of one source the same child where
Python's protobuf holds their libraries equal, by a key that equal libraries
share: upb compares a double by its bits and stably sorts a message's unknown
fields by tag (protobuf 37.0 fixed upb's earlier merge-sort bug that copied over
the second half, so `library_key.rs` uses a plain stable sort with no
unknown-group departure). *Rejected:* buffa's messages' `==`, which kept each
copy of a library that holds a NaN, compared with each before it (a NaN is
unequal to itself). Then the tree's nets (`Nets`), as cell.py's `Nets` names
them: a placed block's port by the net that its instance joins it to, through
its module's netlist, its other nets by their path, the last visited of a path
naming it, as the Python's dict kept it, and a cell whose module the circuit
hasn't, or has no netlist, not visited below; each path found by a hash of its
instances' names, made as the visit goes, so that the visit makes no path's
text, and of any depth, where the Python's recursion raised; the walk's
placements (`placed`), each cell's transforms composed by `Transform.then`, as a
caller composed them; a cell drawn elsewhere (`external`); and a record's
rectangle as `Rect.of` made it (`rect`), as the making checked every one.
*Rejected:* the paths' text as the keys, as the Python held them (their lengths
add up as the square of a chain's depth). Then what `finish` runs (step 3), each
check a crate of the package `finish/`, which only the directories below it in
the proposal's order, the package's root and tests may depend on (its `users`),
and which depends on none of them (`dependencies_test`), and its Python a call
through the extension that takes exactly the types that the Python states,
refusing any other with a TypeError that names its type, never a reading of it
that the Python's would not have been, and that asks what the Python asked of a
caller's own value, a collection's `in` or a callable's truth and call, by those
operations, in the Python's order: first the pins' (`pinning`), then the
connection checks (the crate `connectivity`, `check`, `well_nets` and
`floating`), whose short names the first pair of its nets' shapes that it joins,
the conductors before the cuts, each layer's candidates in the shapes' order,
where the Python's index gave them in a set's, which stated none, so that the
port changes which pair a short can name. Each check reads the rules of the
descriptor that its `Tech` was made from, as `Tech` reads every rule in Rust,
where the Python read `tech.rules` as it ran: nothing changes them after. Then
its facing gaps and widths (`notch_sites`, `narrow`, `unspaced`, `notch_sites`
asking `among` by `in` and `unspaced` asking `least` as the Python did, of
exactly a list or a tuple of shapes, read whole before any question, which a
generator's reading could interleave with, and giving a question and a result
equal strs, not the shapes' own objects, as a str's identity is no one's to
keep, as the statements' check reads them). Then of devices/, a crate each
there, the circuit as drawn, its cells' dummies added and its turned capacitors
swapped (`dummies`), which takes circuit_pb2's messages exactly, each only as
protobuf's serializer writes it: one whose bytes don't decode and encode back to
themselves is refused, the devices turned a quarter (`turned`), whose swap
`dummies` uses, and the passives' strips and plates (`passive_shapes`), which
take exactly a list or a tuple of shapes, read whole, and the rules' message as
`dummies` takes its own, and the fingers of a finished cell (the crate
`fingers`' `recognised`), whose shapes and cells it reads by `Cell.flat` and
`Cell.walk`, Ledare's own code, as the Python did, and whose n-wells' edges near
a channel it orders and bounds by their squared distances in ints, as
`math.hypot` ordered them at those distances. Then of finish/, the techniques'
checks (the crate `techniques`), first the rows' dummies, butted taps and marks,
which call a row's own `repr`, Ledare's code, only where a problem names the
row, as the Python's f-string did, and only on a value already held to be
exactly a `Transistors` whose fields that `repr` reads are their types, so that
the declarations' port keeps its words; then the stated metal, rows kept clear,
nets kept apart and wires drawn wide, which call a statement's own `str` so,
call the statements' crate, the rows' crate's own nets and the devices' crate's
vias rather than copying them, and read only the shapes near each where the
Python compared every pair; then the same metal over matched gates, the dummy
switches and the guard rings, which read them so too, by the crate `meeting`'s
sweep through the crate's `index::near` wrapper, compare names as Python's strs,
valid Unicode or not, and give back the very objects that the Python gave. Then
the fill's exclusion (the crate `fill_exclusion`, `unexcluded`, `over_reserved`,
`bridges`, `crowded` and `reaching_fill`, and until
proposals/done/fill_under_parents.md's step 3 `open_over_blocks`), given what it
reads of the cell, its blocks and the rules as plain data, and naming what the
Python named, in its order: what reads a block's statement (`FillExclusion`,
`written_problem`) or the cell (`bottom_plates`, through passive_shapes.py, and
`stated_areas`, through `Cell.flat`) stays Python, until the port reaches what
it reads. Then the forward-biased junctions' marks, guard rings and tap
distances (the crate `latchup`), which orders its sets of rectangles
deterministically by `(y0, x0, y1, x1)` (lower left corner first, then upper
right), and in `near_taps` judges a diffusion run whose rectangles' midpoints
fall on both sides of an n-well edge as both polarities, each side's rectangles
against its own region's taps, whatever their order (signoff.md, "A run of
diffusion on both sides of an n-well's edge ..."). Then the intervening rows
(the crate `intervening_rows`), of the cell's flat shapes and the descriptor's
figures, which the Python reads from its message as it did, its regions,
boundaries, separations and words the Python's to the bit: a boundary's
midpoints Python's floats, compared with ints exactly, a separation the portable
`hypot` (`//third_party/cpython:portable_hypot`, CPython 3.12's algorithm kept
for cross-platform bit-exactness across Linux and macOS, which sign-off and the
gradients share), and `named`, the caller's callable, asked of each channel that
a problem names, when the Python asked it, and held to give exactly a str. Then
the subcells' flatten, its parts of plain data in the crate `flatten` of the
package `subcells/`, after rows/ in the proposal's order: the subcells' order
and each instance's place among them, so that moving one reads no other; the
names of the cell's instances, by which a subcell's blocks are placed again
without reading every instance before them; and the plan of the dummies, of
their keys, under the next free name, each key protobuf's writing of the dummy's
MOSFET with its fingers cleared, made once a dummy in subcells.py (`_key`), the
Python's own comparison; the extension applies them to the cell's own lists
(`SubcellsFlattening`), its shapes moved, its instances placed again and each
subcell's instance removed, an occurrence a move, at the end, or, before a
subcell that holds the cell's own list of instances reads it, every one taken so
far, as each `list.remove` left it to the reading after; and the records,
cell.py's dataclasses, subcells.py moves itself until they are Rust's, each list
read once and extended, an addition made whole first, so that a flatten that
raises leaves the cell as the Python's did. *Rejected:* the extension moving the
records too, driving `dataclasses.replace` on cell.py's records (scaffolding
that the records' own move would rewrite, against the proposal's Decided 6,
which keeps a binding to what is needed); the key read off the MOSFET's bytes in
Rust (protobuf's pure-Python backend keeps a noncanonical tag of the fingers'
field as an unknown field, which clearing leaves and a wire filter would strip).
Then G13's finishing (step 4), the room first (the crate `relaxed_room`): what
stops an addition, with its words (`blocker`), how far a shape can stop one
(`reach`), the drawn space between two nets (`drawn_space`) and a MIM
capacitor's bottom plate as its decks grow it (`near_plate`, `plate_breaks`),
which the passes, Python until each moves, call through `_core`, on a `Room`
read once and on `_Near`, the crate's index, which keeps the Python shapes that
it is given and gives them back, so that a pass that keys them by identity reads
the same; the small helpers that the passes share with the crate stay Python
with them, until the last moves. Then the width pass (the crate
`relaxed_widths`: `widen_lines`, `full_width_room`, `room_findings`), whose
lines are the crate `joined`'s `Shape`, which compares, hashes and orders as
Python's `Shape` and `_shape_key` did, the copy that mirrored_test.py held, so
that the pass adds no copy of either; its candidates are drawn lines alone, so
no two tie in that order, and a line comes back by its place among those given,
which the module maps to its own, the strips added to the cell by the module.
Then the pads' readings (the crate `relaxed_fill`): the landings at a cut, what
stops a pad and the same-net fill, which the pads' rounds, Python still, call;
the fill is relaxed strips, which a drawn shape that `_shape_key` ties comes
before, where Python's set gave the tie in its hash's order; a cell's reading of
its landings (`Landings`) is a callable dataclass, which the crate reads as
data, once, and which reads only the shapes of the cut's net on the layers that
it names, as a cell reads its landings at each cut: the one exception to a
binding's validating each element that it is given, a reading that names no
landing layer at a cut reads, and so refuses, no shape. Then the end pads'
rounds, their finishing on the finished geometry and the relaxed enclosures'
check (the crate `relaxed_pads`), which read a `Landings`, or one of the
module's two readings, as data, and call any other reading back, as a test
passes its own. Then the end caps and the finished cell's spaces (the crate
`relaxed_caps`), on the rounds' mirror groups, whose spaces' check reads a
placed shape by its place and the object that it is, which Python's `id` named;
with that, the relaxed rules are Rust, and relaxed_rules.py's Python kept its
API, its records and words, the canonical order of what is drawn (`_shape_key`,
`_in_order`) and the wrappers, until deletion E-3 removed it, its test and its
bindings, once its tests' cases were the crates'. Then `Layout`'s own state, in
`draw/` (the crate `draw_state`, `_core.DrawState`), which `Layout` held until
step 17 deleted it and the binding, first the statements stated, in their order,
each once, as layout.py's list and its `in` kept them. Each was the object that
Python stated, which reading it back gave, as the state's check read statements
by identity too, filed under a key of its values where each was an exact str,
int or bool or a tuple of them. A statement was compared, by `is` then `==`,
with the stated that Python's `in` compared, short of those of another key,
which no `==` could find equal; a keyed one's search ended at the first of its
key. No Python code ran under the state's lock, and a transaction's copy copied
the statements deeply, as `deepcopy` copied the list. A statement that Rust made
was made anew of the crate `statements`' `Written`, an object of its class whose
fields were set without running its code. `Layout._stated` read them, and its
assignment, a list kept whole, set them. With them, what the layout states of
itself (the edges at which it abuts, where its pins stand, the fingers drawn of
each device) and what its routing lowerings brought (their count, why they kept
vias at one cut, the vias and the orders found, the cuts that the named vias
drew, the wires to the edges and those that meet, the reserved pads), each read
back as a value of its own, and the layout's identity, a number of its state's,
its copy's its own, which `apply` compared by value. The drawing program holds
the statements, what the layout states of itself and what its lowering brought
as data of its own, with no identity of Python's ("The drawing program draws
into the cells file's message, ..."). Then, as the model holds: `Layout`'s
spacing (the clearances), which called the core through the extension until step
17, as spacing.py still does. The routing's lowering moved otherwise, once
proposals/done/lowering.md's step 11 had made it a pure function of a request
message (proposals/done/lowering_in_rust.md): whole, as a program that reads a
request and writes its result, which is the way that Ledare lowers; its Rust was
written beside the Python, held to it by a comparison of every model and result
over every request that the blocks and Ledare's tests make, and switched to once
they agreed, in three MRs (proposals/done/lowering_in_rust.md, Decided 02): the
helpers that it shares with Python's other callers first, the statements'
checks, `fingers`, `cut_connections`, `margins`, `cornered` and `straight_runs`,
each a crate of its own, which those callers call through `_core` and the
program links; then the callers to the program; then the Python's deletion. Its
entry is one function of a few coarse requests, with one caller, and its modules
pass internal values (constraints, footprints) among themselves, which a
boundary between ported and unported stages would have converted across the
extension, each stage a change to `_core` and a run of the suite; beside the
Python, its duplication lasted the port alone, and the comparison held the whole
function on every request, not a sample of a shared piece's inputs. Python's
other value types cross the extension as they are, their data is in both
languages, and a method of theirs is in both only as "A value type's data may be
in both languages, ..." allows; geometry's algorithms over many rectangles
(`regions`, `union_area`, `encloses`, ...) move with the first piece that reads
them. A block states its layout in a stick diagram or a procedural layout
(blocks.md, "A block's layout is its stick diagram or its procedural layout, one
of them: ..."), and the build's programs draw and finish it in Rust. A block's
drawn and filled layouts are written to GDS in Rust: a cell's file by the crate
`cell_gds` (step 2), which gds.py calls through `_core` for what Python still
draws, and the filled layout by the fill's program
(ledare/toolbox/fill/fill_main.rs, moved from ledare/layout/fill in step 3.6 of
proposals/done/pdk_packages.md) on `gds/`. The external tools that the fill and
LVS need are run by Rust programs on the crate `eda` (ledare/layout/eda.rs): the
PDKs' fill generators, KLayout's and Magic's, by the fill's program, which the
layout's fill action and a sweep run; and batch Magic, its extraction for LVS
and netgen's comparison by LVS's program (toolbox/lvs/lvs_main.rs, of the crate
`lvs`, step 11a), which `LedareLvs` runs and which toolbox/lvs/lvs_check.py runs
as a process for a sweep (verified.py's `extract_verified`) and the tests; and
the extraction with parasitics, its flattened layout and Magic's runs, by the
extraction's program (toolbox/extraction/extract_main.rs, of the crate
`extraction`'s steps, step 11; the toolbox's since
proposals/done/pdk_packages.md's step 3), which `LedareExtract` runs and which
layout/extraction_check.py runs as a process for a sweep and the tests. The
extension includes type stubs for its public types. *Rejected:* porting only the
rows' placement, with the rules and geometry it shares written again in Rust
(two implementations of shared rules, which tests of a sample of inputs don't
hold together); the core ported beside Python and switched whole at the end, the
lowering aside (each piece would be in both languages for the whole port); the
lowering in stages behind the extension (above); a subprocess for each geometry
call (repeats setup on a fine-grained API); moving before the model stabilizes
(requires porting it twice); staying in Python for good (enumeration and a
solver need the speed, and Rust's types show what Python's don't, such as which
stage changes data that other stages read).

**The drawing program draws into the cells file's message, buffa's generated
`Geometry`, with step 5's state beside it, and gives a crate that reads the cell
what it reads, converted at the call, as sign-off's checks are given the cell
tree's (`cell_tree::rect`).** The program (proposals/done/layout_in_rust.md,
step 6) holds what the Python's `Layout` held: the statements stated, what the
layout states of itself and the rows as placed (`draw_state`'s `Statements`,
`Own` and `Rows`), whose objects are its own (`draw_rows::Object`): a statement
as the statements' crate holds it, the rows by the declarations that they were
placed of, and a message as its bytes, which it reads decoded. The cell is the
message that the step writes, so that writing it is encoding it, its records
written by `cell_records` (step 2), and no model of a cell stands between what
is drawn and what is written: the rows' shapes go into it as the placement gave
them, each `GENERATED`, as `Layout._draw_native` added them. Each run draws
afresh, so no write is staged. When `finish` refuses a layout, `draw` skips the
normal layout outputs, the finished cell and its GDS, which it writes once
`finish` succeeds, each in turn until one fails to write; a tool may request
diagnostic files of a refusal (the failure's record, `--failure`, and what the
lowering chose and drew, `--choices` and `--drawn`), and `--checked` can also
write the drawing's state where `finish` stopped, its geometry among it. A
shape's rect is inline in its message (buffa's `Inline`), so a shape allocates
nothing of its own. On the blocks' 55 layouts whose rows it places, the program,
optimized as the build's tools are, reads its inputs, places the rows and writes
its state in 1.7 s in all, where the Python placed them in 2.0 s and its
processes took 13.3 s; on the largest, the buck stage on sky130A, 22,519 shapes,
in 0.19 s at a peak of 35 MB, where the Python's process took 0.43 s and 93 MB.
*Rejected:* an owned model of a cell in model/ (a second form of what the cells
file defines, held to the message by a conversion each way, which every reader
of the cell would read); a cell generic over the extension's `CellBase` and the
message (a trait that every reader of a cell's lists goes through, kept for the
extension's sake, which step 8 deletes with the Python drivers).

**A layout's reference netlist, the SPICE that LVS reads, is written by an
action of its own, of the circuit as the drawing drew it, so that one writer of
SPICE writes it, whichever program drew the layout.** The drawing step writes
the circuit as drawn (`<block>_<pdk>_drawn_circuit.binpb`, `dummies.drawn`: the
schematic's package with each cell's dummies and the capacitors that it turns a
quarter), and `LedareReferenceNetlist` (ledare/toolbox/lvs/reference_netlist.rs)
writes it as `layout_lvs`'s first action by the deck compiler's writer of SPICE,
the `subcircuits` of the crate `sim_compile`, as `reference_netlist.netlist`
(ledare/layout/reference_netlist.py, `testonly`) writes it in a test's or a
tool's process, through that crate's extension
(ledare/toolbox/ngspice/compile/subcircuits.py). The SPICE stays at the same
path and label (`<block>_<pdk>.spice`), byte for byte, so that LVS and every
reader of it read what they read (proposals/done/layout_in_rust.md, step 6d-4a).
*Rejected:* the drawing program writing SPICE itself (a second writer of SPICE,
each of whose rules the deck compiler's would hold, which the simulations'
netlister shares); the program running Python's writer (the Python dependency
that the program exists to drop).

**A ported piece's Python holds its Rust value and keeps its API: the Rust value
holds what the PDK's descriptor decides, a layout's own option goes with each
call that reads it, a message of the descriptor comes back by its index, and an
error is the caller's Python class, which the extension raises.** `Tech`
(tech.py) holds a `tech::Tech`, made from the descriptor's bytes, and calls it
for every rule. The rows' figures that a layout keeps at the least
(`least_rows`) stay tech.py's attribute, which its callers change in place and
`with_least_rows` copies, and go with `relaxed_space` and `drawn_space`, as the
rows' request gives `least_rows` beside the rules
(proposals/done/rows_in_rust.md, "The messages"), which the crate `rows_inputs`
derives of the layout's statements, as rows/inputs.py's `with_least_rows` adds
what they keep to a copy of tech.py's (its `least_rows`). Where tech.py returned
a `Layer`, `Cut` or `CurrentLimits`, the Rust returns its index, and tech.py the
descriptor's own message. `TechError` stays tech.py's: the extension takes it
when made and raises it with the Rust's words, as figures.py raises its caller's
error with the words of `figures::required`. Python keeps what the Rust gave
only where a call through the extension measured slower than Python's own lookup
did (`has`, `is_cut`, `is_conductor`, `layer`, `cut`, `wide_space`), by its
arguments, never an error. The spacing (spacing.py) reads the rules of the
`Tech` that it is given, through `tech._core`. The devices' drawing
(devices/primitives.py, mos.py and passives.py) reads them so too, with its
`least_rows`, and the caller's errors, `MosError` and `PassivesError`, go with
each call that may raise them. Python's values cross as they are: a `Rect` is
the extension's own, whose Rust value it reads without a call of Python's (any
other object by its four ints), and of a `Shape` it reads the layer, rectangle
and net; it reads a row's `Group`, its MOSFET and the schematic's devices'
fields by their attributes, once each, and returns ints, indices, strs and
tuples of them, of which the wrapper makes Python's values, such as the devices'
own dataclasses, a dummy's MOSFET among them. The statements' checks
(statements.py) read a statement's dataclass so, by `isinstance` against
statements.py's own classes, each field's value as a block gave it: an exact
str, int or bool by its value, and any other as the Python object, which the
crate reads through Python's own operations only where the check reads it (the
crate `statements`' `Value` and `Object`), so that its own check and its text
give the Python's words and exceptions on any value; the checks of one statement
against others compare them by Python's `==`, and read the typed records of the
statements that pass their own checks (proposals/done/lowering_in_rust.md,
Exactness). The statements' check is the one implementation
(`statements::stating` and its variants, by which the drawing program and a
procedural layout's host validate statements), and its semantics are the
crate's, on plain values: the statements' classes are final, so that
`Layout.state` took a statement of one of statements.py's classes itself, its
strs `str` itself, in its fields and their items, which `_core` refused else
with a TypeError that said what it was, as the Python's semantics of a subclass,
its `isinstance` and `type(...) is` and a str subclass's own equality and hash,
are no longer anyone's to keep (Python's statement checks, used where a
statement's message is decoded, statements_messages.py's `statement_of_message`,
still read a subclass's statement as its class's, as statements_test holds). It
reads the statements, those stated before and those of the call, through a trait
(`statements::Given`) that gave, of Python's objects, each one's kind, its
values as written, its text, by its own `format`, and their comparisons by `is`,
`==` and `in`, a tuple apart from a list and two sets of one value alike, until
step 17 deleted `Layout`, and gives of the typed records, the drawing program's
and a procedural layout's host's, the records' (`statements::Typed`). Every
check of one statement against the others of the call reads their typed records,
each where the check first reads their values, so that a call whose later
statement fails its own check is refused in that statement's words when its turn
comes; except for the check that reads no values of another statement, which
reads one that its own check would refuse by its kind, as the Python did:
another statement of matched devices' least enclosures beside one of every
matched device. A piece with caches holds them in its Rust value: the tap
distance's `Distances` (rows/taps/taps.py) holds a `taps::Distances`, which
keeps each region's paths as it finds them; its drawing gives back the `Rect`s
that it was given. A value's data may be in both languages, and its own methods
only as "A value type's data may be in both languages, ..." allows
(`Group.regions`, which the rows' planning reads); every other step is in Rust
alone. Where Python iterated a set, the wrapper gives its order (a row's widths,
which say the first too narrow for its contacts). The answers are Python's, as
decisions/rows.md's "The placement computes as another language can, ..." asks,
but where Python's float rounded: geometry's `encloses` and the tap distance's
regions compare doubled midpoints as ints where Python compared float midpoints,
the same for every edge within 2^52 nm of the origin, and spacing's messages
write lengths in um as Python does at any length. The devices' crate is built
with overflow checks: arithmetic past 64 bits, which Python's ints would hold
and no layout reaches, panics rather than wraps, which Python raises as
`PanicException`, a `BaseException`, not an `Exception`; the divisions (`floor`,
`ceil`), the arrays of cuts (`primitives::cuts`), the tap rows (`mos::tap_row`)
and a row's gates (`mos::mos_row`), the stacks of vias and their rows (`via`,
`row_regions`) and the pads' growth (`enclose_rects`, `at_least`) refuse it
instead, as the rules refuse a length past 64 bits, Python's `OverflowError`.
`Rect`'s methods check their own, as rustc compiles a small method into the
crate that calls it, with that crate's flags, where it wrapped. The rows'
declarations (rows/declarations.py) hold a `Declarations` of `_placement`, made
with their classes and their errors, as `Tech` is made with `TechError`: it
reads a declaration by its attributes, an argument that a check may find of the
wrong type as its value, with its repr where it is none of Python's plain
values, and the circuit's MOSFETs as their messages' bytes, and raises
`DeclarationError` or `RowsError` with the crate's words. A planned row comes
back as each planned group's device, fingers, turning and matching, of which
native.py makes `mos.Group`s with the caller's own MOSFETs, in its own `MosRow`,
Python's dataclass, whose data the crate's marked struct holds. The words of a
well space are the crate `taps`'s (`describe_space`), which the rows' check and
sign-off's tap-distance check write in Rust. On the rows of the blocks' layouts
a placement takes 0.81 of its time before, 1.08 at worst (the voltage divider's
0.4 ms), though a call that read little of many rows cost more than Python's did
(the stacking's wells, 27 µs against 20). The assembly, of rows or of frames, is
the crate's too (rows/native.rs's `place` and `place_frames`), on messages
(rows/placement.proto), so that a placement crosses once and the stages' values
never leave the crate: native.py's `declared` has the extension write the
declarations as Python gave them into a `PlaceRequest` (`Requests`, made with
the declarations' classes: a declaration by its attributes, an argument, a gap
or an alignment that a check may refuse as its value, an item that is no
declaration by the name that it has), with the gaps that a lowering found;
rows/inputs.py has the crate `rows_inputs` fill in the rest of a layout's
(`_placement.request`): the descriptor, the layout's module and what its
statements give, the matched devices, the groups and the nets, each crossing as
its message's bytes, the statements as statements_messages.py writes them;
`_placement.place` takes its bytes and returns a `PlaceResult`'s, whose `Placed`
`placed` reads into a `NativeRows` of Python's values that keeps the
declarations given, each row's found by its name, and the message, or whose
`Problems` it raises, in the crate's words with the declarations placed
(`DeclarationError.invalid_native`), or as the class that the failure names. A
stage is called alone only where a caller outside the crate needs it: Python
still calls declarations' checks and patterns (`declarations.py`), placement
(`native.py`), and `rows_inputs`'s request, pairs check, placed rows, least
rows, matched groups and modules (`inputs.py`, whose placed rows the diagram
drawer reads) through `_placement`, while sign-off's `signoff_cells` draws again
what a cell records in Rust (`signoff/cells/sources.rs`), so `rows/redrawing.py`
is gone (its unused `_placement` bindings wait for the extension's follow-up
cleanup), and the stages' tests are the crate's, in Rust beside it, but those of
the Python API from end to end (`native_test.py`). A ring's shapes come back by
their index among the rows', and a frame's as the rows' that it draws, so that
`NativeRows` holds each shape once, as `techniques` finds a ring's by its
identity. The crate keeps the least placement's measures of the rows that it
measured before, by a digest of what they read, as native.py did, as a lowering
and its snapshots place the same rows again. Over the 96 placements of the
blocks' layouts, first and again, `Layout`'s placement took 0.77 of its time
before, 1.5 at worst (the authored double tail's 12 ms on gf180mcuD), its Rust
0.78 of it and reading the result into Python's values the rest. *Rejected:*
`least_rows` in the Rust value (a layout's option among the PDK's rules, which a
snapshot's copy would have to make again, and its callers change the set in
place, which the Rust wouldn't see); the descriptor's messages converted to
values of the extension's (its callers read their fields as protobuf messages);
an exception class of the extension's (a second class for one error, which every
`except TechError` would have to name); a `Tech` of the spacing's own (a second
copy of the rules, 55 µs to make); rectangles given as a flat list of ints that
the wrapper builds (Python reads the same attributes, slower than the extension
does, and makes a list at each call); the devices' dataclasses made by the
extension (it would import the modules that call it); `MosError` and
`PassivesError` raised by the wrapper from an error of the extension's (a `try`
in every wrapper, for what a class given with the call does); the rows' stages
reading `_core`'s `Tech` (a Rust value would cross between the extensions);
their rules made at each call (55 µs, as often as a row is moved); each row's
Rust value kept by its Python row (a row is a mutable dataclass, and no stage
reads all of it); an edge's row given back as a copy (native.py would find it
nowhere); the assembly crossing the extension at each stage, as step 11 left it
(each row converted at each crossing, where the message crosses once); the
request's circuit a `Package`, as the proposal sketched it (the placement reads
one module's devices, where a package holds every module that a block of blocks
places); `NativeRows` a lazy view of the message (the lowering, the checks and
the tests read its fields as Python's values, and replace them); the request
built by Python field by field (the extension already reads Python's
declarations, as given, for their checks); a stage's wrappers kept for their
tests once no other caller reads them (Python whose only callers are tests, and
the crate's behaviour tested through PyO3, apart from the crate).

**A value type's data may be in both languages, but its logic only where a test
holds the Rust's copy to Python's: a method of the Rust's type, listed and
tested, which the build checks, and nothing inline, which review checks.**
Python's own value types (`Group`, the devices' other dataclasses, the rows'
records, the statements, `Cornered`, `Facing`) have Rust structs of the same
data, which the extension reads Python's values into, each marked where it is
defined by a doc line among its attributes that names the Python type
("Mirrored: `ledare.layout.rows.facing.Facing`."), as is a type whose methods
are the Rust's alone, as listed below; so do the crates' own structs of the data
of the extension's `Shape` and `Pin` (the spacing's, the devices' and the
statements'), as a function of Python's on them may have a copy there. A method
of theirs that the Rust needs, or a function on them, is a method of the marked
struct, in the file that defines it, never a free function or arithmetic written
inline on its fields, and is listed in core_extension.rs's `mirrored!` (the
macro is the crate `mirrored`'s), the one registry since the rows' placement's
went with the last of the Python that its copies mirrored
(proposals/cpython_shaped_helpers.md, step 5). It is listed by its path, its
crate's and module's, and its trait's for a trait's
(`devices::mos::Group::region`, `cornered::Cornered::Ord::cmp`), with the Python
that it copies. mirrored_test.py calls each listed copy through `_core`'s
`_testing_copies` and `_testing_call`, apart from the API, and holds it to
Python's: on every pair of rectangles with corners in 0..3, which is every order
of their edges, ties too, and at the ends of 64 bits and at random large values,
where the answer is arithmetic. Where Python's int goes past what the Rust
holds, the copy says so, by None or a panic (`Facing::need` past 64 bits), and
the test holds it to that; where Python raises, by the error's words
(`Group::region`'s, `Gap::at_least`'s) or a KeyError's key. A method whose
Python went while the Rust kept it, as `Group::flip`, `MosRow::bulk` and
`Facing::faces` did in deletion E, `Obstacle::clears` with its type's Python in
deletion F, and the rows' placement's eleven in cpython_shaped_helpers.md's step
5, is the Rust's alone: listed apart (mirrored_test.py's `RUST_ONLY`), as the
build checks every method of a marked type, with no copy to hold it to, and
tested in its crate on the cases that its copy had. Those eleven are tested on
the cases that mirrored_test.py made, made again in their tests
(devices_tests.rs's and native_tests.rs's `mirrored_cases`), each answer held to
an oracle that states what the Python did, and a few dozen of the Python's own
answers, recorded before it went (ledare/layout/record_mirrored_cases.py), held
as anchors: `Row::extent`, `Drawing::bbox`, `Contact::obstacle`,
`TapDistance::moved` and `describe`, whose recorded answers are its oracle, as
it writes Python's formats, `Ring::moved`, and the declarations' names and
`Taps::on`, whose Python was no method but `Taps`' defaults, which stay as data,
and an expression that only the test wrote.

`Rect`, `Transform`, `Shape` and `Pin` are no copies: they are the extension's
types, `_core`'s `Rect` and `Transform` holding `geometry::Rect` and
`geometry::Transform`, whose methods are their one implementation, and its
`Shape` and `Pin` holding Python's strs and their `Rect`, which geometry.py and
cell.py give under their names (proposals/done/layout_in_rust.md, step 2). Their
Python is the frozen dataclasses' that they replace: made by their fields,
positional or by name, with their defaults, which their signatures give
(`inspect.signature`); frozen; equal and hashed by the fields that the
dataclasses compared, their hash Python's of the fields' tuple (the crate
`python_hash`, which geometry_test.py and cell_test.py hold to `hash`), so that
a set of them iterates in the order that it did; a `Rect` ordered by its edges;
written by `repr` as before; copied as made again of their fields
(`__reduce__`), each copy a new value, as a dataclass's was; matched by their
fields (`__match_args__`); and of their modules (`__module__`). Their contract
is narrower than a dataclass's, as no caller needed more:

- An edge, an offset and a rotation are ints: an int itself, held as given, or
  what `__index__` gives, a bool's or numpy's int, held as the plain int; a
  float is refused, NaN too (TypeError), and a mirror is a bool. An edge or an
  offset past 64 bits, which a dataclass held, is refused where a value would
  hold it, made or computed (OverflowError), as no layout reaches; a scalar
  answer is exact at any size, Python's int, as before: a length, an area, a
  point, a facing's extent, a squared distance past 128 bits (the gaps' squares
  summed by Python's ints); and `Transform.point` takes any point of 128 bits,
  as one that it put past 64 goes back. An answer within 64 bits, as every
  layout's is, is made as an i64's int, as fast as before.
- A `Shape`'s or `Pin`'s str is a str, None refused (TypeError), never taken for
  the default `""` or, by `replace`, for a field kept; a subclass's str is held
  as its exact str, so that a value holds nothing that could refer back to it,
  as these types aren't the collector's.
- `dataclasses.replace` and the dataclasses' reflection take no type of theirs:
  `Shape.replace` and `Pin.replace` take its place, which its callers call. They
  can't be subclassed or weakly referenced, and assigning a field raises
  `AttributeError`, not `FrozenInstanceError`.
- A pickle of theirs is of one build, for the processes of a run, as the sweep's
  workers are: made again by the class's name of its fields, it isn't read
  across a change of the types, as a dataclass's of the build before isn't.
  Nothing keeps one: a search of the repository finds pickles only between a
  sweep's processes, which pass messages, and in tests that pickle other types
  in memory, and no build action writes one.
- `_core` imports cell.proto's module by its name, for `Rect.proto`, which its
  library carries (`pyo3_module`'s `py_deps`).

A `Rect` holds its edges twice, the Rust's ints and the Python ints that it was
given, which its attributes give without a call, as a slot's are read, as
Python's layout code reads edges in its loops. A function of Python's whose
answer the Rust has too calls it, as `Instance.move` does (`Transform.moved`).
The rows' extension, `_placement`, which doesn't link `_core`, reads a `Rect` by
its attributes and gives back ints, of which the rows' Python makes `_core`'s
`Rect`s, so that Python has one `Rect`. Drawing every block's layout, its Python
with the lowering's results given, takes 0.68 of the time that it took with the
dataclasses (35.3 s to 23.9 s over the 59 layouts of the blocks; no block
slower), and the layout's tests 0.95.

The test entry point quiets the panic hook on its calling thread for the call
alone, including unwinding, while PyO3 still raises the panic for the test to
check. Other calls and threads retain the previous hook's diagnostics. Expected
overflows otherwise flood Bazel's log and the XML report made from it.
*Rejected:* a process-wide silent hook or discarding stderr for the whole test
(hide diagnostics outside the calls whose answers the test checks).

The test reads every Rust source of the repository's own that the extension
`_core` builds from, whatever its package (a rule gives it them), the rows'
crate's among them, without its comments and with its string and char literals
emptied, `->` an arrow in generics, and the build fails on:

- a listed copy that answers otherwise than Python's, on the test's cases;
- a listed copy that the test has no cases for;
- a method of a marked type that isn't listed, of its own impl or a trait's, for
  the type or a reference to it, with generics or a `where` clause, or of a
  trait that it derives that orders it, as Python's ordered dataclass
  (`PartialOrd`, `Ord`), however its attributes and doc lines stand; but those
  that make a value of its data alone (`devices::Shape::new`); each
  implementation by its own path, a trait's by the trait
  (`cornered::Cornered::Ord::cmp`), and one for a reference to the type, or of a
  trait with arguments, by both as written
  (`spacing::Obstacle::<&Obstacle as Compute>::compute`), which no path of
  `mirrored!` names, so that it fails rather than hide behind another of its
  name;
- an impl for a marked type's name, or a reference to one, in a file other than
  the one that marks it, though another type of that name be meant (the devices'
  and the spacing's `Shape`s), which is why the extension's own types are named
  for Python in its Rust (`PyShape`, `PyPin`);
- a `macro_rules!` that writes an impl for a marked type's name.

Review must catch what a scan of the sources can't:

- logic on a value type's data outside its methods: a free function, or
  arithmetic written inline on its fields;
- a Rust type that copies a Python value type's data without the mark;
- an impl that a macro writes of a type that it names by a variable, or that a
  procedural macro, a derive of another trait than those above or a build script
  writes;
- a type that the extensions don't build from, and an impl hidden from the
  scan's reading of the source, as one named through a type alias.

Every other piece of logic is in Rust alone, its Python a call. *Rejected:*
copies kept alike by review alone (they drift, and no test of a sample of
callers' answers would show it); copies tested where they are written, each by
its own test (nothing would catch a copy that has none); a list of the types and
packages in the test (a new one would be out until listed); a method's type by
its name alone (two crates' `Shape`s, of which one could hold an untested copy);
a scanner that parses Rust fully (a source heuristic, with its gaps listed, does
what is needed, as the rule forbids what it misses). For `Rect`, `Transform`,
`Shape` and `Pin`: the four mirrored, as they were (their logic in both
languages, and each method held by the test, where no caller gained by it); a
`Rect` of each extension's own (two Python types of one value, which
`isinstance` and equality would tell apart); `_placement` reading `_core`'s
`Rect` through a C API that `_core` exports (a capsule: unsafe code, for a
crossing that the rows' messages make rare); PyO3's own hash
(`#[pyclass(hash)]`, which would reorder the sets that a drawing iterates);
`__dataclass_fields__` on the types, so that `dataclasses.replace` takes them (a
dataclass's private machinery, faked); a `Rect`'s edges held as Python's ints
alone (each method would read them through Python) or as the Rust's alone (each
read of an edge a call, which made an int); a copy that is the value itself (it
would share what a dataclass's copy made anew); a reader of the dataclasses'
pickles (nothing keeps one); a length or a point past 64 bits a panic, as the
Rust's copies made it (the dataclasses' answers were exact, and sign-off reads
`Rect.area`); the collector's traversal of a value's strs (to hold a str
subclass as given, which no caller needs).

**Sharding a mirrored parity test preserves its declared visit inventory and
each unit's generator order, with units named by method, case family and outer
rectangle range.** The large generators, the obstacles' and the facings',
construct the selected outer slice directly, retaining every inner rectangle and
family option. Whole methods leave arithmetic and overflow work uneven;
filtering a full generator in each shard repeats skipped construction. Named
unittest methods let `sharded_unittest.main(by_test=True)` deal the units and
retain selection and failure diagnostics. The structural tests remain separate
tests, each run once across the shards. Counts per path, disjoint outer ranges,
bounded comparisons with the original loops and sentinel/boundary probes hold
the partition to the unpartitioned inventory. *Rejected:* whole-method shards
and generator-prefix skipping (above); reducing a case family as part of
sharding (changes the inventory rather than partitioning it).

**The Rust programs behave as Rust programs: they don't reproduce CPython's
startup checks, text-I/O environment, surrogate escapes, pathlib normalization
or Unicode 15.0.0 tables.** They are native Rust binaries, no longer stand-ins
for CPython scripts, and carrying CPython 3.12 shims (`PYTHONUTF8`,
`PYTHONINTMAXSTRDIGITS`, `PYTHONIOENCODING`, `PYTHONCOERCECLOCALE`,
`PYTHONUNBUFFERED`, locale codeset checks, `TextIOWrapper`/`BufferedWriter`
buffering, surrogate-escape error formatting, `pathlib` normalization, and
frozen Unicode 15.0.0 character tables) is brittle to keep and couples unrelated
packages to `ledare/layout/compat`. The programs parse their arguments with
`lexopt` and write their own usage and error lines, rather than porting
CPython's `argparse`. *Rejected:* keeping CPython 3.12's startup, text-I/O, and
Unicode 15.0.0 shims in Rust (retains brittle interpreter quirks for native
binaries that no longer stand in for Python scripts, and breaks whenever a
dependency updates Unicode); chasing later CPython releases' tables and startup
checks (unending churn for behavior no block build depends on).

- **Sign-off reading-test programs** (`ledare/signoff/reading_tests`,
  `ledare/signoff/answers_tests`; steps 19c-1, 19d-1, 19d-2, 19d-3a, 19d-4):
  read and write UTF-8 directly on Rust's standard streams and ignore CPython's
  startup and text-I/O environment variables; parse arguments with the sign-off
  programs' parser (`ledare/signoff/command`, below) as strict `--option=value`
  of `reading_tests/command.rs`'s tables (keeping `@<rlocation>` argument files
  expanded in `program::command_line` and `-h`/`--help` refused with usage and
  exit 2, without prefix abbreviations, `--flag value`, `--`, chained short
  flags, Unicode `-١` negative-number matching, or `COLUMNS`/terminal-width
  wrapping); locate runfiles with `@rules_rust//rust/runfiles` (plus a small
  `mkdtemp` helper in `report_files.rs` using `TEST_TMPDIR` then
  `std::env::temp_dir()`); open paths as given by `OsStr` without `pathlib`
  normalization, format non-UTF-8 paths and arguments with lossy U+FFFD (and
  `{:?}` quoting where embedded newlines could split a diagnostic), and report
  I/O errors in Rust's `<path>: <error>` wording under Python's matching
  `OSError` subclass name.
- **Sign-off judge, table, and DRC crates** (`report_files`, `argument_files`,
  `table`, `drc/klayout_report`, `drc/adapt`, `drc/adapter`, `program/files`;
  steps 19d-2, 19d-3a): locate runfiles with `@rules_rust//rust/runfiles` and
  create temporary directories with `report_files.rs`'s `mkdtemp` helper; open
  paths as given by `OsStr` without `pathlib` normalization (using
  `Path::file_name()` in `drc/adapter`), format non-UTF-8 paths and arguments
  with lossy U+FFFD (and `{:?}` quoting where embedded newlines could split a
  diagnostic), and report I/O errors in Rust's `<path>: <error>` wording under
  Python's matching `OSError` subclass name.
- **Sign-off action programs and EDA wrapper** (`program`, `pool_program`,
  `matching_report`, `symmetry_report`, `high_voltage_wells_report`, and
  `ledare/layout/eda.rs` serving LVS, fill, and extraction; step 19d-3b): retire
  `ledare/signoff:python_os_rust` and `programs.py::raised`'s `_os_error`
  branch, open paths as given by `OsStr` without `pathlib` normalization, report
  I/O errors in Rust's `<path>: <error>` wording under Python's matching
  `OSError` subclass name without `[Errno N]`, and format non-UTF-8 paths in
  diagnostics with lossy U+FFFD and `{:?}` quoting rather than CPython's
  `\udcXX`, `path_repr`, or `UnicodeEncodeError` wording.
- **Sign-off natural ordering and digit scanning** (`ledare/signoff:items_rust`
  and its callers in `matching`, `symmetry`, `cells`, `tap_contacts`,
  `speed_critical_fanout`, `layout_reading`, `program`, `pool_program`, `table`,
  and `reading_tests/checks`, plus `matching_rules.py` and `mirror_rules.py`;
  step 19d-4): split and scan ASCII digits (`0`–`9`) directly with no
  4,300-digit cap, dropping `signoff_items`'s dependency on
  `//ledare:python_digits_rust` and deleting `Digits`, `Unicode`, `Ascii`,
  `NotAnInt`, `DEFAULT_MAX_DIGITS`, `LEAST_MAX_DIGITS`, and `UNICODE_VERSION`.
- **External SPICE and net-name digit parsing**
  (`ledare/circuit/magic_netlist.rs`, the grammar of Magic's netlist, which was
  `external_spice.{rs,py}` until step 6 of proposals/done/pdk_packages.md,
  `ledare/circuit/net_names.rs`, and `ledare/layout/names.py`; step 19d-5):
  accept ASCII digits (`0`–`9`) only (`re.ASCII` in Python), deleting
  `//ledare:python_digits_rust` and `unicode_digits.*`.
- **A float in a tool's or an argument's text** (`ledare/listing.rs`,
  `toolbox/lvs/lvs.rs`, `toolbox/extraction/readers.rs`,
  `signoff/measure/symmetry_plan.rs` and `signoff/pool_program.rs`;
  proposals/cpython_shaped_helpers.md, step 1): read by Rust's
  `str::parse::<f64>`, with no space around it or underscore in it, which none
  of their inputs holds (Magic's words, split at their spaces, and listing.bzl's
  `"%s"` of a number that it checked), and refused as "<text> isn't a number",
  the text quoted, deleting `//ledare:python_float_rust`, CPython's `float()`
  grammar, and pool_program.rs's copy of it. Rust's parse bounds the exponent
  that a number states at 2^16, so it reads `1` and 655,360 noughts of
  `e-655360` as infinity, and `0.`, 655,359 noughts and `1e655360` as 0.0, where
  CPython read 1.0 of both; no input holds a word of a double's digits and more
  (extract_tests.rs, `digits_past_the_exponent_s_bound_are_rusts`).
- **Sign-off passive units and cell-check crates** (`passive_units`,
  `contact_coverage`, `guard_rings`, `matched_cuts`, `redundant_cuts`,
  `resistor_routing`, `source_taps`, `u_shaped_diffusion`, and their callers in
  `cells` and `matching`; step 19d-6a): hold cell, module, device, layer, net,
  and reason names as UTF-8 `String`/`&str` rather than `surrogatepass`
  `Vec<u8>`, refusing non-UTF-8 Python strings (such as lone surrogates) at the
  `passive_units_extension` PyO3 boundary with `UnicodeEncodeError`.
- **Sign-off listings, rules, judges, table, and IPC** (`ledare/listing.rs`,
  `matching_rules`, `catalogue`, `report_files`, `answers_reading`,
  `pool_reading`, `layout_reading`, `matching_reading`, `guidelines`,
  `diode_bias_reading`, `electromigration_reading`,
  `high_voltage_wells_reading`, `hot_carriers_reading`, `poly_currents_reading`,
  `resistor_currents_reading`, `voltages_reading`, `voltages_words`, `table`,
  `reading_tests`, `answers_tests`, `listing_arguments.proto`,
  `shortfalls.proto`, `arguments.py`, `sweep/sweep.py`, and `view/signoff`; step
  19d-6b): delete `//ledare:python_str_rust` (`Bytes`, `code_points`, `repr`,
  `text`) and hold all sign-off names, items, reasons, arguments, and
  diagnostics as UTF-8 `String`/`&str`, refusing non-UTF-8 wire bytes on
  protobuf decode and lone surrogates in `arguments.py` with
  `UnicodeEncodeError`.
- **`finish`'s refusal and the drawing's diagnostics**
  (`ledare/layout/draw/finish_order.rs`, `finishing.rs`, `draw.rs` and
  `placed.proto`; proposals/cpython_shaped_helpers.md, step 2): the problems,
  the layout's name, the rows' description and the refusal are UTF-8 `String`s,
  and `Placed.refusal` and `Checked.problems` are `string`, as the drawing
  program, their one writer, holds them, rather than the `surrogatepass` bytes
  of Python's str that `_core.finish` passed through before it went.
- **`reading`'s command line** (`ledare/signoff/reading_tests/command.rs`; step
  19e): read by the sign-off programs' parser (`ledare/signoff/command`, the
  crate `signoff_command`, on `@crates//:lexopt`), which every sign-off program
  shares: a subcommand, then each option strictly as `--option=value`, or a flag
  of no value, refusing `--option value`, prefix abbreviations, `--`, short
  options, chained `-hh` and argparse's negative numbers; a path kept as the
  system gives it (`OsStr`), a text refused where it isn't UTF-8, each value of
  a repeated option checked; every declared name ASCII, so that a name in bytes
  that aren't UTF-8, which `lexopt` reads lossily, matches none; options that go
  together, or of which one is given, and an option given only with ones that go
  together (`within`), shown so in the usage and held to it; and its refusals in
  two lines, the usage, one line of the command's, and `<prog>: error: <why>`,
  exit 2, a refused token quoted with `{:?}` of its bytes lossily. `reading`
  reads in the tests' programs' style: `-h`/`--help` refused, a stored option's
  last value kept, its words as its own parser gave them.
- **`answers_reading`'s command line** (`ledare/signoff/answers_tests`; step
  19e): read by the sign-off programs' parser in the tests' programs' style, as
  `reading`'s, its words as its own parser gave them.
- **`drc_adapt`'s command line** (`ledare/toolbox/drc/adapt.rs`; step 19e): read
  by the sign-off programs' parser, of no subcommand and no help, each option
  once, its paths as `OsStr`, and `--run-files` and `--files` together
  (`[--run-files=<dir> --files=<dir>]`).
- **`signoff`'s command line** (`ledare/toolbox/signoff/program/main.rs`; step
  19e): read by the sign-off programs' parser, of `report`, `circuit` and
  `cells`, each option once, its paths as `OsStr` and the PDK's name UTF-8 and
  not empty, `report` and `circuit` given one of `--pdk` and `--descriptor`
  (`(--pdk=<name> | --descriptor=<path>)`); `-h`/`--help` alone prints each
  command's usage on stdout and exits 0.
- **`lvs_program`'s command line** (`ledare/toolbox/lvs/lvs_main.rs`; step 19e):
  read by the sign-off programs' parser, of `report` and `extract`, no help,
  each option once, its paths as `OsStr`, given `--config=<lvs_config.binpb>`
  (non-empty) and one of `--pdk-manifest` (non-empty) and `--descriptor` with
  `--pdk-root`
  (`(--pdk-manifest=PDK_MANIFEST | --descriptor=DESCRIPTOR) [--pdk-root=PDK_ROOT] --config=CONFIG`,
  refusing `--descriptor` without `--pdk-root` or `--pdk-root` with
  `--pdk-manifest`).
- **The pool programs' command lines** (`voltages_report`, `diode_bias_report`,
  `electromigration_report`, `high_voltage_wells_report`, `hot_carriers_report`,
  `poly_currents_report`, `narrow_poly_report`, `resistor_currents_report` and
  `preferred_resistor_currents_report`, through
  `ledare/signoff/pool_program.rs`'s `arguments`; step 19e): read by the
  sign-off programs' parser of a table that each program's `Takes` gives
  (`parse_table`): `report`, then each stored option once, the fills' options
  (`--unrecorded`, `--unrecorded-error`) appended, as a sweep's run gives
  several, and `--in-process` a flag that may be given again; its paths as
  `OsStr`, `--block` and `--pdk` UTF-8 and not empty, no help; `--pool-part` and
  `--channels-part` `given` or `deferred`, a fill's number (`--unrecorded`,
  `--unrecorded-error`'s `<fill>:<path>`) ASCII digits, each value checked, and,
  refused after the parse in the same two lines, `--pool` with
  `--pool-part=deferred`, `--channels` with `--channels-part=deferred`, and an
  `--unrecorded-error` of a fill that no `--unrecorded` names.
- **`matching_report`'s command line**
  (`ledare/signoff/matching/matching_report.rs`; step 19e): read by the sign-off
  programs' parser, of `report`, no help, each stored option once, `--tested`,
  `--tested-index` and `--child-evidence` appended (given once for each tested
  cell, index or child's evidence), `--tested-index`, `--child-evidence` and
  `--evidence` only with `--self-index`, and none with `--tested`, its paths as
  `OsStr`, every `--tested`, `--tested-index` and `--child-evidence` value a
  path, the PDK's name UTF-8 and not empty, and `--origins` optional.
- **`symmetry_report`'s command line**
  (`ledare/signoff/symmetry/symmetry_report.rs`; step 19e): read by the sign-off
  programs' parser, of `report`, no help, each stored option once, its paths as
  `OsStr`, the PDK's name UTF-8 and not empty, and `--calibration` and `--asked`
  together, as the usage shows (`[--calibration=CALIBRATION --asked=ASKED]`).
  Its planner's flag, `--plan`, went with the Python planner that asked it (step
  8 of proposals/done/measurement_api.md).
- **`stick_steps` and `stick_expand`** (`ledare/layout/stick/stick_steps.rs`,
  `ledare/layout/stick/expansion/stick_expand.rs`; step 19c-3): ignore CPython's
  startup, text-I/O, and locale environment variables, write UTF-8 directly
  without exit-120 shutdown buffering, use `Path`/`PathBuf` as given and open
  files by `OsStr` without `pathlib` normalization, format non-UTF-8 paths and
  arguments with lossy U+FFFD (and Rust `{:?}` quoting for file errors) in
  messages only while refusing non-UTF-8 data arguments (`--block`, `--variant`,
  `--pdk`, `--pdks`) as not UTF-8, parse `--subcell-depth` as a signed ASCII
  `i64` (refusing out-of-range values), report UTF-8 decode failures in Rust's
  `Utf8Error` wording, and sort `called_parts` entries by `OsStr`
  (`file_name()`).
- **`draw` and shared `stick_layout` arguments**
  (`ledare/layout/stick/stick_arguments.rs`,
  `ledare/layout/draw/draw_arguments.rs`, `ledare/layout/draw`,
  `ledare/layout/model/child_cells.rs`, `ledare/layout/stick/stick_failures.rs`;
  steps 19c-4a, 19c-4b): parse arguments on `@crates//:lexopt` strictly as
  `--flag=value` (no space-separated values, `--`, short options, abbreviations,
  or `-h`/`--help`), using native Rust refusal wording (not `argparse`'s) with
  lossy U+FFFD for non-UTF-8 bytes; validate every occurrence of
  `--subcell-depth` as a signed ASCII `i64` and every occurrence of the data
  flags (`--block`, `--variant`, `--pdk`, `--pdks`) as UTF-8 as parsed (so a
  later valid value cannot mask an earlier invalid one and `draw --read` never
  writes lossy `Read.block`/`Read.pdk`/`Read.variant`); retain every value per
  flag so `draw_arguments` validates every occurrence of `LIMITS` and refuses
  duplicates without rescanning raw `argv`; open and write paths directly by
  `OsStr` without `pathlib` normalization, sort directory entries by `OsStr`,
  format non-UTF-8 paths with lossy U+FFFD in diagnostic messages only while
  refusing non-UTF-8 `--child-cells` targets and non-UTF-8 source basenames when
  serializing `--read` (`Read.source`) as not UTF-8, report UTF-8 decode
  failures in Rust's `Utf8Error` wording, and use
  `char::is_alphanumeric() || '_'`, ASCII digits (returning `None` on `u64`
  overflow in `failure_words::source_line` without a 4300-digit cap), and
  `file_format::is_identifier` instead of frozen Unicode 15.0.0 tables (deleting
  `compat/python_text` and `python_words.rs`).
- **`exceptions_extract`** (`ledare/exceptions/cli.rs`; step 19e-L1): parses
  arguments on `@crates//:lexopt` strictly as `--flag=value`, keeping
  `@<argfile>` expansion and `-h`/`--help` printing usage and exiting 0, while
  refusing `-h=x`, `--help=x`, `-hx`, `-hh`, `--flag value`, `--`, and the
  negative-number heuristic with two-line `usage:` /
  `exceptions_extract: error:` stderr and exit 2; keeps filesystem paths
  (`@<argfile>`, `--file`, and the path fields of `--out-check`,
  `--out-guidelines`, and `--out-opt-out`) as raw `OsStr`/`PathBuf`, checks
  UTF-8 on data fields, and quotes missing or unreadable argument-file paths
  with `{:?}`.
- **`block_golden`** (`ledare/layout/golden/block_golden.rs`,
  `ledare/layout/golden/golden.rs`; step 19e-L2): parses arguments on
  `@crates//:lexopt` strictly as `--flag=value` plus bare `--update`, keeping
  `@<rlocation>` argument-file expansion and `-h`/`--help` printing usage and
  exiting 0, while refusing `-h=x`, `--help=x`, `-hx`, `-hh`, `--update=1`,
  `--flag value`, prefix abbreviations, `--`, non-UTF-8 data flags, and unknown
  or missing flags with two-line `usage:` / `block_golden: error:` stderr and
  exit 2; keeps filesystem path flags (`--entries`, `--written`, `--dump`) and
  resolved `@` argument files as raw `OsStr`/`PathBuf`, validates UTF-8 on every
  occurrence of data flags and `@<rlocation>` / argument-file contents, and
  quotes unexpected arguments with `{:?}`.
- **`extract_program`** (`ledare/toolbox/extraction/extract_main.rs`; step
  19e-L3): parses arguments on `@crates//:lexopt` strictly as `--flag=value`,
  keeping filesystem path flags (`--gds`, `--cells`, `--dummies`, `--circuit`,
  `--pdk-manifest`, `--descriptor`, `--pdk-root`, `--config`, `--magicrc`,
  `--magic`, `--out`, `--extraction`, `--workdir`) as raw `OsString` bytes,
  while refusing `-h`/`--help` (all forms), `--flag value`, prefix
  abbreviations, `--`, short options, unexpected positionals, missing required
  flags, missing or combined `--config`/`--magicrc`, and missing or combined
  `--pdk-manifest`/`--descriptor` and `--pdk-root` with two-line `usage:` /
  `extract_program: error:` stderr and exit 2, quoting unexpected arguments with
  `{:?}`.
- **`lower`** (`ledare/layout/routing/lowering/program/lower.rs`; step 19e-L4):
  parses arguments on `@crates//:lexopt` strictly as `--flag=value`, keeping
  `-h`/`--help` printing help and exiting 0, bare `-` for stdin/stdout, and `--`
  ending option parsing before positional paths beginning with `-`, while
  refusing `-h=x`, `--help=x`, `-hx`, `-hh`, `--flag value`, prefix
  abbreviations, the negative-number heuristic, unknown options, extra or
  missing positionals, and invalid or non-UTF-8 limit values (checked on every
  occurrence, with the last valid repeat winning) with two-line `usage:` /
  `lower: error:` stderr (lossy U+FFFD inside `{:?}`) and exit 2; keeps
  `<request>`, `<result>`, `--trace`, and `BUILD_WORKING_DIRECTORY` as raw
  `OsString`/`PathBuf` bytes.

**Ledare writes floats and names as literals of its own, which no toolchain's
version changes: a float as the shortest digits that read back, with Python's
switch points and exponent spelling (`1e-05`, `1e+16`, `100.0`), and a name in
single quotes, with a backslash escape for `\`, for `'`, and for the ASCII
controls and DEL (`\n`, `\r`, `\t`, and `\xNN` for the rest), every other
character as it is.** These are the words of Ledare's messages, refusals,
goldens and expectations, and the float's also of a deck's numbers and of the
text that the shared format writes, as the spec reports' `float` and `double`
fields. A writer of a format of its own keeps its format's rule: the parameters
view writes `2` for `2.0`, and the benches' and specs' printer writes its own
literals. The reason is consistency across versions: Ledare's words must not
change when a toolchain does. So neither follows Rust's `{:?}` or
`escape_debug`, whose output and tables Rust doesn't promise to keep, nor a
Unicode table of one release. The float's format is the nearest of the shortest
decimals that read back as the value, a tie to the even digit, laid out as
Python's `repr` laid it out, from `0.0001` to below `1e16` positionally, with a
point and a digit after it, and else with an exponent of at least two digits and
its sign (`-0.0`, `inf`, `-inf` and `nan` as they are): the spelling that every
word, golden, textproto and deck had, so that nothing changes, a deck's spelling
least, whose change would simulate every pool again. The quoting is Python's
`repr` of a str without Python's Unicode 15.0.0 table of what is printable, and
without its switch to double quotes around a name with a single quote. It is a
Python literal of the same str for every Unicode scalar value, which is all that
valid UTF-8 text holds, as the callers that read a KeyError's key back with
`ast.literal_eval` need (signoff/programs.py's `raised`, of a sign-off program's
error, and layout/drawers/diagram_drawer.py's `_raised`, of the drawing
program's); a str with a lone surrogate is no such text, which Rust's strings
can't hold and whose encoding raises Python's `UnicodeEncodeError`. The formats
that are read back (benches and specs, the reports' text) have writers of their
own. The crate `ledare_literals` (ledare/literals.rs) writes them, `float` and
`quoted` (proposals/cpython_shaped_helpers.md, Decided 1 and 2, steps 4a and
4b), and its extension, `ledare._literals`, gives the Python whose words a Rust
copy is held to (the statements' text, the circuit library's words) the same
quoting and `spelled`, a value as a message writes it, which `_core`'s held
value calls too (ledare/literals.py), so that each rule is written once. A new
message or refusal of Ledare's that writes a float or quotes a name uses them,
as does a file that writes them through the shared format, never Rust's `{:?}`
or `{}` of a float or a name, nor Python's `repr` of a str where Rust writes the
same words. *Rejected:* for the float, Rust's `{:?}` or `{}` with a point kept
(its output isn't promised across Rust's versions, and a switch would change
once every word, golden, textproto and deck whose float it spells differently,
as `1e-05` and `100.0`), and `{:e}` (the same, and `1e-5` for `1e-05`); for the
name, Python's `repr` kept (it pins Unicode 15.0.0's printable table, which
breaks when either Python or Unicode upgrades), Rust's `{:?}` (its tables change
with Rust's versions, and it quotes in double quotes), and quotes with nothing
escaped (a newline in a name would split a message's line, and a quote in it
would end the name early).

**Ledare draws layouts itself, and layouts are data.** A layout is a cell of
rectangles on named layers, each with the net it belongs to, in integer
nanometers (`ledare/layout/cell.proto`); the drawing steps build cells with the
drawing program (`ledare/layout/draw/`), and the framework writes them to GDS
(the crate `cell_gds`). Primitives (contacts, vias, transistor rows, taps) are
drawn from rules in the PDK's descriptor. A parent is given the cells of the
blocks that it places as data too, as their own layouts drew them ("A placed
block's cell is the one that its own layout drew, ..."). Ledare used glayout (on
gdsfactory 7.7) at first. Its transistors couldn't share diffusion, every device
had its own tie ring and wires across its row, and its PDK rules disagree with
the signoff decks (GF180MCU's top metal and MIM option); its routing joined
ports named by strings, so mistakes only showed in DRC and LVS; and it pinned
numpy 1.24 and KLayout 0.29, with 56 more packages. On the StrongARM on
GF180MCU, the first layout drawn with rows decided in 0.75 ns post-layout where
glayout's took 0.93 ns (0.82 ns now that its outputs cross on four tracks, to
have the same parasitics). *Rejected:* gdsfactory 9 or kfactory (global PDK
state, a fast-moving API, and layouts that are objects, not data); BAG3 (YAML,
per-PDK plugins, heavy); Layout21 and Substrate (Rust, without a Python API for
block code); staying with glayout and working around it.

**Generating a layout needs no PDK files.** The rules layouts are drawn with are
in the PDK's descriptor; PDK files are only read by DRC and LVS. The layout
action depends only on the descriptor, which keeps it small and cacheable. That
the descriptor's rules agree with the pinned PDK is what DRC checks.

**A finished cell draws G13's wider metal lines and cut end pads by default
wherever its own geometry has room.** GF180MCU 5.3 item 2 recommends 10 % to 20
% more than the least line width where density is not limited; Ledare reads its
low end, the increase rounded up to the grid, from the descriptor's
`relaxed_line_width_percent`, which a PDK without such a figure leaves unset.
The pass widens any metal line narrower than that relaxed figure (from the
layer's least width up to, but excluding, the relaxed width) up to the relaxed
figure so `min_width` behaves monotonically (for example, requesting `450 nm` on
gf180mcuD m5 widens to `485 nm` just like `440 nm`, rather than staying narrower
than `440 nm`). The pass adds metal without moving a route, pin or child. It
keeps the cell's box and abutment margins, other nets' pins and cuts, the drawn
space between nets ("The layout draws two nets' metal at Ledare's relaxed space
..."), the spaces of wide metal and of capacitors' bottom plates, and of a
bottom plate as its decks grow it, from every addition of the plate's layer, the
plate's own net's too (below), the distances that the block's spacing statements
keep, as their check measures them, and the gates that a `same_metal` statement,
or a matched group that asks for no unrelated conductors, keeps other nets'
metal off, but a group, the layout's own or a placed block's, that the layout's
own `allow_unrelated_conductors` names whole, as its lowering keeps nothing of
its routing off that group either; a `same_metal` member stays kept off, waived
or not, and a notch fill still covers no transistor's gate, waived or not
(`_over_gate`), a guard of the fill's own apart from the keep-off. What G13 adds
is the layout's own drawing's metal, as it runs before the subcells are
flattened, so the layout's own waivers are the ones it reads, and a subcell's or
a placed block's, which cover their own drawings alone (signoff.md, "A drawing's
waiver of a matched group's keep-off covers that drawing's conductors alone,
..."), never free its metal. It measures a space as DRC does, corner to corner.
Free edges receive equal shares where possible; a mirrored pair, and a matched
group of private lines, receive identical additions or none. The lines are
decided in rounds, in each of which two lines that want the same room both move
on to their next choice, so that neither the order of drawing nor a mirror of
the cell changes what is added. At a DFM.2 pair with too little room for the
full figure, the largest grid step that fits still improves the line. When a
whole line cannot widen, a stretch of at least 1 µm may widen between already
wide metal or a line end, without a new width step, notch or rule finding. The
pass records why it leaves each line below the figure, which G13's check reads
(signoff.md, "G13's check reads the finished cell apart from the width pass,
..."). Each of G13's passes reads what is drawn in a canonical order, by layer,
rectangle and net, and of the shapes or pins that stop an addition names the
first by net, then layer, then the check that it fails, so that neither the
order of drawing nor a mirror of the cell changes what it records of why, which
the cell's golden hash holds. GDS writes G13's strips and pads as rectangles
like every other shape ("Drawn shapes are written to GDS as rectangles, without
merging"). A cut at the end of a line at most twice the cut's width gets a pad
wider than the line by the cut's end enclosure on each side, if it fits, on the
conductors that the descriptor names for the cut (`end_pad_layers`), those that
the DMF.5 deck reads: poly at a contact, not Metal1, and both metals at a via. A
poly pad keeps PL.5a's space from COMP. Mirrored cuts get both pads or neither,
and a group closed under both mirrors, four at a rectangle's corners, all or
none, its fill its own image under each; a group that isn't closed, as three of
the four, gets none. Cuts are mirror images, for the pads and the end caps, only
where the block states its symmetry: a module that states no symmetric or
mirrored pairs pairs none of them, as two of its cuts may stand mirrored about
the cell's centre line by coincidence, and pairing them withholds pads that have
room; on gf180mcuD the current DAC's cuts without a pad went from 97 to 26 so
and its relaxed enclosures from 22 to 7, and the power switch's from 8 to 6, its
enclosures OK. The lines keep their pairing. The pads are decided as the lines
are, in rounds, two that want the same room both going without, so that the
order of the cuts and a mirror of the cell change nothing. Each child finishes
independently before its parent. A block may state `no_widening`, `no_end_pads`
or `no_notch_fill`, scoped by nets and layers, with a reason, where its circuit
needs the least drawing; two of one kind may not cover the same line, and a
paired net's covers its mirror image too. `no_end_pads` also releases the room
that the lowering keeps for the pads at its vias' cuts, which G13 draws in; with
`at`, the routing's vias that it names, it covers only the cuts that they drew,
which the cell records (`Cell.named_cuts`), so that G13 pads every other end of
its nets (routing.md, "The lowering keeps the room of the end pad ..."). Where a
MIM capacitor states how far its decks grow its bottom plate (`plate_reach_nm`,
pdks_and_tools.md, "A MIM capacitor whose decks read its bottom plate grown
..."), G13 keeps MIMTM.1's space, 1.2 µm on gf180mcuD, between the plate as its
decks grow it and every other Metal4, whatever its net. The guarantee is one
verification of each pass's finished geometry, the widening's strips and each
reading of the pads with their fills, against all the metal drawn before it
(`relaxed_room::plate_breaks`): within each reach, each top plate grown by the
reach (`spacing::deck_plates`, which the lowering's proof reads too), the plate
is the metal that touches it there, transitively, drawn before or added, so that
an addition grows it through another or through metal drawn before; the rest of
each shape is other metal, which keeps the space from the plate. Each region of
the plate owes the fewest additions on any path from the plate to it, so that
what metal drawn before reaches owes nothing to G13, and two sets as small are
told apart by their additions' layers and rectangles, never by the order in
which the pass holds them, so that the same geometry withholds the same
additions whatever their order (`_grow`, a least fixed point); two additions of
one layer and rectangle, one metal that withholding either leaves standing, go
without together. Every addition that a pair that doesn't keep the space owes
itself to, the piece's and those that grew the region, goes without, with its
unit or the pads tied to it, as a mirror pair and a matched group go alike, as
two pads that want the same room both do, and the pass reads again until none
breaks it, as withholding an addition that bridged metal to the plate can leave
that metal beside it, and a region that two additions reach owes one of them: a
pad that grows the plate through a line drawn before, which an earlier pass's
strip stands 1.18 µm from, goes without, though the pair's two shapes were drawn
before it. A pair that owes no addition is the geometry's before G13, which the
deck finds whatever G13 draws, and no metal drawn before is ever withheld. Metal
that touches the plate is of its metal there, and a piece whose gap to the plate
is all metal is of one piece with it, as the deck reads edges that face each
other across no metal: a run from a long leg's foot meets the plate that the leg
hangs from through the leg, and a strip on one side of a leg meets the strip on
its other side through it (`_gap_filled`). A piece that faces the plate across
open space keeps the space from it: a long leg widened toward another 1.21 µm
off would stand 1.18 µm from the other's run, a via's pad wider than its stub
faces the leg above beside the stub, and a mirrored pair of pads, the one
growing the plate past a leg's end, stood 1.16 µm apart, which one reading
judged together. The same reading judges each addition as it is proposed, a
filter that leaves the verification little to withhold (`near_plate`): against
the plate as grown by what earlier rounds added, by the other proposal's strips
in a round's conflict check, and by the other pad or fill of two that a reading
keeps (`CONTESTED_PAD`), with the metal drawn near the plate
(`Room.plate_metal`), so that the conflict check, which reads its proposals
alone, reads it too. It reads only the reaches whose bounds, with their parts,
which hold every region of the plate there, an addition stands nearer than the
space to, as no pair at another reach can break it, found among plates kept by
layer with those bounds across x (`DeckPlates`), and of the metal drawn near the
plate the shapes of its layer over the reach grown by the space (`PlateMetal`,
`geometry::Intervals`), each in its order; a reach whose growing fails refuses
where it comes, read or not, as before. Reading every plate and every such shape
for each addition cost a downstream capacitor array of sixteen leaves, some
1,000 plates, two fifths of its drawing step's own time; that step, its lowering
answered from a capture, takes 13.7 s where it took 24.0, its drawing byte for
byte the same (relaxed_room_tests.rs holds `near_plate` to a copy of the reading
of every plate, over generated plates and at the edges, and counts the reaches
and shapes it reads). Making the step's five rooms, each reading every shape
against every top plate of a capacitor and every reach grown by its space, by
its layer's name, cost it about 1.5 s by samples, where they take 0.1 s now:
`room_of` reads a shape against only the top plates and its layer's grown
reaches across it, kept with their ends across x (`geometry::Intervals`), each
held to an overlap exactly, in the shapes' order, after growing every reach, the
first that fails refusing, as before (finishing_relaxed_tests.rs holds it to a
copy of the reading of every shape, over generated shapes and at the edges, and
counts the plates and reaches it reads). That check comes after every other, a
fill's too, so that what else stops an addition keeps its words. A pad, fill or
strip so withheld says why ("the MIM plate's space"), so that DMF.5's or G13's
finding stands, explained, rather than a DRC error: the end pads that G13 read
at a via of two cuts side by side 1.275 µm below a leg's foot, each read again
with the other's pad, stood 1.14 µm from the decks' plate, of the plate's own
net (MIMTM.1 ×4 on Commit 41121506a's turned units, plate_end_pad_test).
Similarly, on every metal layer whose descriptor holds a stub of wide metal to
the wide metal's space (`Layer.wide_stubs`: `HALO` on sky130A's m1 to m4,
`WHOLE` on gf180mcuD's m5), G13 keeps that space for every strip, pad and notch
fill against pre-existing wide pieces, additions attached to wide pieces and
other nets or disconnected same-net pieces alike. All wide-metal rule semantics
stay in `spacing` (`WideZone`, `wide_zones`, `wide_piece_reports`,
`wide_region`) so G13 stays PDK-agnostic: `room_of` stores the pass's
pre-existing shapes on layers with `wide_stubs != Region` in `Room::wide_metal`,
lazily indexed across x when `near_wide_stub` first asks (after `near_plate`, so
every existing blocker keeps its words); and each pass verifies its finished
geometry with `wide_stub_breaks` (calling `spacing::wide_piece_reports`,
ignoring pre-existing violations and attributing every owner of each violating
edge together with the union of all minimum-addition bridge paths via a
per-piece 0-1 BFS, mirroring `plate_breaks`), withholding offending units or
`tied_pads` with "the wide metal's space" (`WIDE_STUB_SPACE`, and
`FILL_WIDE_STUB_SPACE` for notch fills). That prevents G13's corner enclosure
pads on tight-pitch MIM capacitors (e.g. 34.5 µm and 34.6 µm on gf180mcuD, where
a 30 nm pad overhang shrank the 625 nm gap to bot's widened m5 strip to 595 nm,
under 600 nm MT.2b) from tripping `finish`'s `"wide_stubs"` refusal. *Rejected:*
moving existing routes to make room (changes ports and matching), widening a
child from its parent's room (makes its cell context dependent), a fixed extra
grid step as the full G13 figure (does not read the PDK's 10 %), pads on all
cuts (adds metal outside DMF.5's end-landing case), the lines too paired only
about a stated symmetry (the current DAC's lines below the figure went from 12
to 20, each current mirror's from 1 to 3), deciding lines one at a time in the
order drawn (another order, or a mirror of the cell, widens differently), naming
the first shape that stops an addition in the order drawn (a line between two
nets' metal named either by the order in which they were drawn, so that a
refactor changed the golden hash with no shape moved) or in the canonical order
(a mirror of the cell names the other), judging pads one cut at a time (the
first of two that want the same room takes it, by the order of the cuts; on the
gf180mcuD blocks most such pairs were one net's, which the same-net fill now
draws together), and measuring spaces along x or y alone (blocks room at
diagonal corners that DRC passes), and keeping a waived group of the layout's
own off G13's metal (stricter than its lowering and than a placed block's waived
group, so a block's waived pair kept G13 from widening its own line beside the
pair over their gates: the folded cascode's sinks, whose columns of x and out
now widen over them, 8.67 to 9.05 % of each one's gate area), holding only the
drawn bottom plate from other nets' metal (a pad of the plate's own net below a
short leg stands past it and within the decks' plate's space), and trusting the
lowering's room for an end pad to hold the plate's space (G13 alone knows the
pads that it draws; a room that misses one, or that nothing holds from the
plate, would draw a DRC error).

**G13 fills with a net's metal the notch that an end pad would leave beside more
of the net, where the fill keeps the rules, and draws the pad with it.**
GF180MCU 3.3 allows no notch under the least space, and the KLayout deck's space
checks (Mn.2a, MT.2a, PL.3a) measure one net's shapes as two nets', so a pad
nearer than the space to more of its net, where the net's metal doesn't cover
the room between them, is a violation. Commit f64649eed left such pads out: on
f310fc47, 1,016 cut ends of the gf180mcuD blocks' cells, and 244 more whose pads
wanted the same room as another's. The pass (`relaxed_fill::notch_fill`) now
fills the room between the two shapes over the run along which they face each
other, as the lowering fills two routed shapes' gap (routing.md, "The lowering
fills the gap between two shapes of one net ..."), nearest notches first, and
once more for a notch that a fill leaves. It fills only between metal that the
layer already joins, so that it joins nothing there that only other layers join,
as the lowering doesn't. The fill keeps what a pad keeps, other nets' spaces,
pins, cuts and gates and the abutment margins, joins no capacitor's bottom
plate, which would put other cuts on it (MIMTM.10 on gf180mcuD), and stands over
no transistor's gate, whose cover a matched group needs alike and a parent can't
tell of a child's. A notch at a corner, or over a run under the least width,
where a fill would trade it for a width violation, or beside metal that only
other layers join to the pad's, keeps the pad out. Two pads of one net that
would leave a notch between them are filled together, each two that a fill can
close then each cluster at once, so that one fill closes what two would; the
rounds stay independent of order and mirroring. A mirrored pair's fill is its
own mirror image or neither pad is drawn, and the pads of a matched group's own
nets are filled alike, moved or mirrored, by every member with nets of its own,
or not at all, every group judged on what the others left, together, until none
withholds more, so that their order changes nothing. A block declines it with
`no_notch_fill`, which keeps out the pads that need a fill and draws the rest.
The pass records why each pad stays out, which the sign-off names. On the
gf180mcuD blocks' cells, 488 of the 1,016 take a pad with a fill, 317 a pad
without one, as the net's metal already covered the room, and 202 of the 244 a
pad, 138 with a fill; the fill is 410 rectangles, 40 µm². sky130A's descriptor
names no end pads, so nothing is filled there. A pad that the finished drawing
leaves in a notch, a gap or a corner meeting of its net's metal that `finish`
refuses (the crate `connectivity`'s `notch_sites`) goes without, its fill with
it, with every pad that mirroring or a matched group ties to it and theirs in
turn, so that each mirror pair and group stays padded alike (the crate
`relaxed_pads`' `withdrawn_notches`): the rounds judge each pad among what is
drawn so far, and a later reading that reads an end again, on the line that the
pads widened, withdraws its pad where the new line takes none, though the pads
judged beside it found the room between them and more of their net covered by it
and took no fill. An inverter with a well tap between its rows on gf180mcuD drew
such a pad 205 nm from the contact's relaxed enclosure, under m1's 230, which
`finish` refused; none of the layouts that the golden tests draw has one. Last,
an end that the pass left without a pad keeps its outcome only where the
finished drawing still reads it, by the reading that judged it (the crate
`relaxed_pads`' `still_ends`): a later reading reads again only the ends that it
finds, so a pad drawn after an end was judged, which covers it or makes its line
no narrow line's end, as a via2's pad does a via3's end on m3 at the same place,
left an outcome of an end that the finished cell doesn't have, which the DRC
test now refuses (signoff.md, "G13's check reads the finished cell ...").
*Rejected:* keeping a withdrawn pad drawn, which the later readings read (it
added shapes to the cells of 15 golden files, and the inverter's then failed
DRC); withdrawing only a pad that faces its net's metal across a gap (a corner
can meet that metal under the space where no edges face, which `finish` refuses
too); withdrawing a pad's own mirror images and matched pads but not theirs in
turn (the diagonal one of four mirrored pads, or the third net of two groups
that share one, would stay padded, unlike its partners); judging each end once
(a pad whose line its neighbour's pad widens would keep the narrower pad, short
of what DMF.5 reads on the wider line); taking a withdrawn pad out of what the
later readings read (the pads of its own reading had read it already, and a fill
that it shares with a partner would face the gap alone); leaving the pads out
(their DMF.5 findings stay open); an L-shaped fill at a corner notch (more
shapes, and a width that one rectangle's run guarantees); filling each cluster
of pads at once alone (one notch in it that no fill closes would keep out every
pad of the cluster); filling toward another net's metal (a short); filling
between pieces that only other layers join (joins on the layer what the routing
joins elsewhere: on the double tail it made another via1 one of a matched
device's first vias, which failed their matched cuts, and the low-offset OTA's
inn and inp took different resistances); filling over gates and leaving matched
coverage to the matching check (a parent doesn't see its children's groups, and
its fill over a child's pair failed the pair's same metal in a test of
Ledare's); keeping each end's latest outcome whatever the finished drawing reads
(12 outcomes of the gf180mcuD layouts' own passes at 2888db4ad, the inverter's
one carried up into the buffer too, stood for ends that their finished cells pad
or don't have).

**G13 lengthens a gate's end cap and grows a cut's metal past its least
enclosure where the finished cell has room, as it widens lines.** GF180MCU 5.3
item 3 asks for 10 % to 20 % more metal past a contact or via where interconnect
is not limited; DMF.6 asks for a longer end cap than PL.4's least (Y2 > Y1) and
gives no figure. Ledare reads the low end of 5.3 item 3, and for the end cap the
low end of 5.3 item 2's range, as for the other relaxed dimensions, each
increase rounded up to the grid, from the descriptor's
`relaxed_enclosure_percent` and `relaxed_end_cap_percent`, with their sources:
on gf180mcuD, m1 past a contact from 5 to 10 nm on its sides and from 60 to 70
nm at its ends, a via's metal from 10 to 15 nm and from 60 to 70 nm (m1 past
via1 from 0 nm on its sides stays there), and an end cap from 0.22 to 0.245 µm.
sky130A leaves both unset. Neither moves a route, pin or child.

On each conductor that encloses a cut of the cell's, or of a placed block or
subcell where the cell's own unscoped metal overlaps that cut on that conductor
(distinct from end pads, which judge a foreign cut's end wherever the cell's own
unscoped metal draws its far station or bridges foreign metal to create an end
that the foreign geometry alone lacked; routing.md, "G13 finishes metal ..."), a
cut whose landing falls short of the figure takes a pad, the cut grown by the
ends' figure on the pair of opposite sides that needs the less growth and by the
sides' on the other, as wide as the landing within the ends' figure of the cut,
on the grid. The pads are decided by the end pads' rounds, mirroring and
same-net fill, a matched group's alike, with or without a fill, or not at all,
and before the end pads, so that the DMF.5 pass reads each landing as relaxed,
as the deck does; drawn after them, they widened lines beside the end pads into
landings that the pass had not recorded. No pad stands over a pin of its net on
the layer: that is where a parent lands, and the electromigration mesh refused
the narrow overlap of a child's pad with its parent's stub there.

Each of the cell's own gates whose end stands at the least past its diffusion,
read along its channel, as a long channel's poly is wider than tall, with no
more of its net's poly at it, takes a strip of poly to the figure, last, after
every pad that its poly must keep clear of. The strip keeps the cell's box and
abutment margins, other nets' poly, cuts and pins, PL.5a's space from COMP, no
notch or narrow corner with its net's poly, and keeps off the other implant,
which may not touch a gate's poly near it (NP.12, PP.12,
`MosRules.implant_gate_poly_nm`): the deck found those on the blocks before the
pass kept them. Two strips that want the same room both go without, mirrored
gates take theirs as mirrored pads are, both or neither, a closed group of four
all or none and one that isn't closed none, and a matched group's fingers all or
none, the groups judged on what the others left until none withholds more, so
that neither order nor a mirror of the cell changes what is drawn.

G13's check finds each cut and each end cap that the finished cell leaves short
with room for the figure, apart from the pairing and matching, as it finds lines
(signoff.md, "G13's check reads the finished cell apart from the width pass,
..."). A block states `least_enclosures` or `least_end_caps`, scoped by nets
(and layers, for enclosures), with a reason, where its circuit needs the least.
On the gf180mcuD blocks' cells, G13 draws 566 end caps, 28.4 µm² of poly, and
its enclosure pads and their fills add 297 µm² of metal; 8 of 1,503 end pads
lose their room to them, each with its blocker; no cell's box moves. *Rejected:*
drawing the rows' end caps longer (moves the heads and every route that reaches
them, which G13's pass doesn't); a figure of Ledare's own for DMF.6 (the PDK's
5.3 item 2 range is the nearest it gives); a pad over the whole landing (copies
a wide landing: 38,940 µm² of metal in a first count); pads over the net's pins
(a parent's stub meets them at a narrow corner); the enclosures after the end
pads (the deck's landings and the pass's records differ); pairing a cap or pad
with the first of its mirror images (three gates at three corners of a rectangle
paired one way as drawn and the other mirrored); withholding every group of more
than two (the mirror bank's four-fold groups lost 48 end caps and 32 end pads
that all-or-none draws); and a gate's direction from its poly's shape (a long
channel's caps went undrawn and unchecked).

**Under a MOSFET marker's band, G13's passes read each shape by the view under
the markers that cover it, hold a gate's end cap against its own diffusion
merged, as the deck reads it, and keep inside and outside the band by the
marker's figures (step 3 of proposals/done/mosfet_classes.md).** `relaxed_room`,
`relaxed_fill`, `relaxed_pads` and `relaxed_caps` read a shape by the view under
the markers whose bands cover it (`relaxed_room::markers_covering`), and two
shapes each by its own view, at the larger figure. A gate's end-cap strip under
a band is held to the edge of its gate's merged diffusion that the gate crosses
by the end cap's rule (PL.4), as far as that edge runs straight. It is held to
the rest of that diffusion's boundary, a step's shoulder among it, and to every
other diffusion and tap, by the view's poly space, as field poly is. Measured by
itself against its own diffusion's pieces at the thick-oxide view's drawn 0.33
um, no strip under a band could be drawn, though the deck reads a cap as its
gate's continuation. A strip under no band is checked as before. Against a shape
under a neighbouring band a strip keeps the larger of the two views' poly space,
and the marker's space to poly from the band's edge. Inside a band no pass grows
a shape within the marker's enclosure of its edge, and outside one none within
the marker's space to its layer, so a core cap that G13 lengthens keeps at least
0.24 um from a Dualgate band (a candidate that would violate that clearance is
declined, along with its whole mirror group when mirrored). The band reserves
the cap's growth beyond PL.4's least (rows.md, "A marker's band reaches past
each of its run's contributors ..."). *Rejected:* the strip against the raw
diffusion pieces (a wider finger's cap at a step would be refused for the narrow
piece beneath it, which the deck, on the merged shapes, passes); one view under
the union of two shapes' markers (it can ask less than one shape's own view).

**The layout draws two nets' metal at Ledare's relaxed space, beyond the PDK's
least, by default on a PDK that gives the figure, and at the least only where a
block states `allow_min_space`, as where a via's second cut fits only there.**
GF180MCU 5.3 item 2 recommends 10 % to 20 % more than the least space, and DFM.2
asks a least-width pair not to stand at the least; DFM.7 and DFM.8 ask poly
"slightly bigger than minimum" from COMP, and DFM.11 the wider gate further from
a step, without figures. Ledare reads the low end of 5.3 item 2's range for
each, from the descriptor's `relaxed_space_percent`,
`relaxed_poly_to_diffusion_percent` and `relaxed_step_percent`
(pdks_and_tools.md, "A descriptor holds the PDK's figures ..."): on gf180mcuD m1
230 to 255 nm, m2 to m5 280 to 310 nm, poly to COMP 100 to 110 nm, a step's
wider-gate region 440 to 485 nm. Every drawer asks two things apart: where it
places a shape, the drawn space (`Tech.drawn_space`); whether two shapes may
stand where they do, the PDK's least (`Tech.space`), which the separation
proof's legality, the shorts check, Ledare's other checks and the decks keep.
The rows draw their metal, heads and steps at the drawn figures, a column's
pitch (`column_pitch`), the abutment margins and side by side placement at the
drawn space, and the lowering asks it between every two nets' shapes, in its
orders and its proof, as it asks a spacing statement's, and between the rooms of
G13's end pads at its vias' cuts and other nets' shapes (routing.md, "The
lowering keeps the room of the end pad ..."); G13's finishing pass grows lines
and pads only up to it. It is set while the cell is drawn, so G13's decision not
to move metal after routing holds; the cell grows where it must. This is
stricter than the PDK's text ("where interconnect is not limited", "if there is
a space"): the opt-out's reason is the PDK's own exception. A block states
`allow_min_space(nets, layers=..., why=...)` where the solve can't make room,
which the lowering's error names; on `poly` or `diff`, stated before the rows,
it keeps the rows' DFM.7 and DFM.8 or DFM.11 figure at the least for the whole
block, as the rows' figures are not a net's: a known limitation, as a block
can't keep one row's; the sign-off rates each such statement Not followed with
its cells and reason. A via whose second cut fits only at the least space keeps
one cut unless the block states `allow_min_space` for its net, as the lowering's
solve keeps the relaxed space (the lowering before step 3 of
proposals/done/lowering.md stood it there without a statement, its recovery's
last step before one cut): a single cut that fails opens the net, and the PDK
asks the relaxed space only where there is room; the sign-off lists each such
pair under the statement's reason, as it does every pair that `allow_min_space`
covers. G13's check of the finished cell finds every pair of two nets' metal
nearer than the relaxed space, the cell's own, its own against a child's and two
children's (but not two of one child's, which the child's check finds), measured
as DRC measures a space, which a statement must explain or the block's DRC test
fails, and the sign-off names under "Relaxed metal space". sky130A gives no
figure, and draws as before. 5.3 item 6's long parallel runs are held by the
extracted coupling (`layout().coupling`), not a length: the relaxed spaces leave
a run at least only where a block opts out (`allow_min_space`), which the
sign-off rates Not followed. *Rejected:* writing the relaxed figures into the
descriptor's least spaces (not the PDK's figure; the legality checks read it, so
an opted out pair or a second cut couldn't stand at the PDK's least; and it
applies to every block alike, with no per-net opt-out); the relaxed space as a
hard constraint of the lowering alone (the rows' own m1 and every other drawer,
G13's pass among them, stayed at the least, and on m1 the routed escapes
couldn't keep it from the rows'); the proof at the least with the orders at the
relaxed space (a pair that no order relates is proven at the least and drawn
there, where a picture's completion would otherwise order it); and moving metal
after routing to make room (G13's decision); drawing a via that the recovery
turned at the least space turned first, as it last drew it (on the folded
cascode it changed the recovery's path, which kept 58 more connections at one
cut, the cell 4.22 um shorter for their missing pads, in 1316 solves rather than
266).

**The relaxed figures are of the view's figures; nothing else of them changes
(proposals/done/mosfet_classes.md, "A class's rules are a view").**
`Tech::drawn_space`, `Tech::relaxed_space` and the other relaxed figures add the
descriptor's percentage to the least of the `Tech` that they are asked of, a
MOSFET class's view among them. So gf180mcuD's thick-oxide rows draw their poly
0.33 um from diffusion where core rows draw 0.11, and `allow_min_space` keeps
the view's least, 0.30. The percentages, the figures that they relax and the
opt-outs stay as above. No marker may change a metal's figure, so every view's
relaxed metal spaces are the base's. *Rejected:* relaxing the base figure under
a marker (a thick-oxide row would draw its poly 0.11 um from diffusion, below
the view's least).

**Every shape has a net, and layouts are checked by net as they are made.**
`finish` checks that shapes connect as their nets say (shapes on one layer that
touch, cuts joining the layers they overlap), and reports shorts by the two
nets' names and where they touch, opens by the net's pieces, a piece that
reaches no device's terminal and no pin as floating (signoff.md, "No conductor
floats"), and a gap under a conductor's space between two shapes of one net,
which nothing drawn fills, and a neck under its least width, by the two shapes
(the crate `connectivity`'s `notch_sites`). It takes milliseconds and points at
the code that drew the shape; DRC and LVS, which decide, report Magic's and
netgen's view a minute later. An n-well carries the net of the taps in it, which
`finish` gives it as its check of shorts through a well ties them (the crate
`connectivity`'s `well_nets`), named as the cell names it, a placed block's
other nets by their path; it joins nothing, reaches no label of the GDS, which
labels metal alone, nor the extraction, and a check that reads a well's net
reads it there, never again from the taps (signoff.md, "A well on a net above
the PDK's voltage, ..."). An n-well that no tap ties carries no net, whatever
net its drawing gave it, so that no net stands in for a missing tap. A cell's
`finish` gives its own n-wells their nets, its subcells' among them, and a
placed block's carry the net of the taps that the block's own layout draws, as
its cell is data that no parent changes: `finish` refuses a cell whose taps
alone tie a placed block's n-well, which would reach the checks on no net. The
gap is one that DRC's space rule finds whatever the nets: a notch where the
layer joins the two shapes elsewhere, a space where it doesn't; the routing's
lowering fills it between shapes that its proof takes as one conductor
(routing.md, "The lowering fills the gap between two shapes of one net ..."), so
that what it names is what no fill closed. It reads the edges that face each
other along x or y, at the layer's least space, which every PDK's space rule
holds; and where one net's merged metal on a routing conductor meets itself
corner to corner nearer than the space outside it or the least width inside it,
a corner gap, a neck between two concave corners or a corner that it touches at
a point, which both PDKs' decks measure alike, by a space and a width check with
a euclidean metric on the merged layer, on every routing conductor
(`corner_check_test` holds Ledare's cases to them, rule by rule and layer by
layer). It finds those as the decks' engine finds them, which a test holds it
to: the crate `cornered`, the geometry of KLayout's width and space checks of a
flat region of the net's merged metal, with the options that the decks give,
computed exactly ("The corner check is the decks' checks' geometry in exact
integer arithmetic, ...", below), the one implementation that `finish` and the
lowering share (proposals/done/lowering_in_rust.md, Decided 11).
cornered_rust_test holds it to KLayout's answers on cases chosen by what they
tell apart (testdata/cornered.txtpb), but on those that it names, where
KLayout's arithmetic parts from the exact, and cornered_answers_test computes
them again through the pinned `klayout` package, at the version that runs DRC,
so that an upgrade that changes an answer fails until the file is written again.
Its cost is a fraction of a percent of drawing the largest layouts (commit
6dd282493). And on a layer whose decks hold a stub of wide metal to the wide
metal's space, as the descriptor says (`Layer.wide_stubs`), it names a stub of a
piece of one net's metal that holds wide metal whose metal so held stands nearer
another shape of the layer than that space, by the euclidean distance of the
deck's separation, with the plate and the other shape, on the cell's metal and
its blocks' flattened (`spacing::wide_stubs`). It reads the piece as the decks
do, its shapes merged: its wide region is the merged metal's opening, the metal
that a square of the wide width reaches inside it, however it is drawn in pieces
(sky130A's own.drc:45 to 53), and the held metal is the merged metal's edges,
but the wide region's own: on sky130A's m1 to m4 those within the space of the
wide region, its halo, as the deck clips the attached features' edges (m1.3a,
m2.3a, m3.3c, m4.5a, "features attached to or extending from huge_metN for a
distance of up to" 0.28 or 0.4 um, the DRC package's
third_party/drc/sky130A/sections/huge_metal.drc, the halo grown square, as the
deck sizes an orthogonal core), so that a stub's tip past the halo keeps the
layer's space alone, measured from other metal's edges outside the PDK's own
halo, its strict opening's, as the deck measures them (huge_metal.drc:23 to 27:
metal exactly 3.000 um wide, which the strict opening drops, has none); on
gf180mcuD's MetalTop all of them (MT.2b, as the package's own deck codes it,
third_party/drc/gf180mcuD/sections/metal.drc). spacing_tests.rs holds the cases
to what DRC found of each: a plate drawn whole, in two and in five pieces, a
stub's tip past the halo, a side held within it, and an island at the halo's
corner, clean with its bottom edge inside the PDK's halo and found 10 nm past
it. `spacing::wide_pieces` is the reading that the lowering's proof shares: what
the routing's lowering draws keeps it on gf180mcuD's m5 and refuses it on
sky130A (routing.md, "An order keeps a shape's wide-metal space ..."), so the
check names a stub that other metal makes, of a cell or of direct drawing. The
wide metal's space otherwise, of a wide shape itself and where the decks space
the opened wide region alone (gf180mcuD's M1.2b to M4.2b, where a stub keeps the
layer's space), stays DRC's. *Rejected:* only LVS; KLayout's LayoutToNetlist (it
reports clusters of shapes rather than which nets meet, and needs a KLayout
layout); a well keeping a net that its drawing gave it where no tap ties it (the
net would stand in for the missing tap, which the high-voltage wells' check
reports); a parent recording the nets of its blocks' wells that its own taps tie
(a record of its own, for a layout that no block draws: a block's tap rows tie
its wells); every wide metal's space (a DRC of Ledare's own, where the decks'
measures differ by PDK; the stub is the lowering's hole, and the descriptor says
how the decks hold a stub); a stub held whole on every layer that holds wide
metal (on gf180mcuD's lower metals it would refuse what DRC passes, and on
sky130A a stub's metal past its halo, as a 1 um stub's end 0.395 um from an
island, which m3.3c doesn't find); the halo grown from a shape wide both ways (a
plate drawn in pieces, a 4 um m3 plate and a flush 0.5 um strip, is wide whole,
and the stub beyond the strip, 0.395 um from an island, fails m3.3c, which it
missed); a stub's rectangle clipped at the halo (it measures from a face that no
metal has: a 1 um stub reaching 0.45 um past a 4 um plate, 0.31 um from an
island beyond its tip, which DRC passes, stood 0.36 um from the clip); other
metal's whole rectangle (an island at the halo's corner, its bottom edge within
the PDK's halo, which the deck leaves to the wide region's own rule, stood 0.39
um from a stub's held edge, where DRC finds nothing); corner gaps and necks
judged by pairs of shapes (a third shape can move a concave corner of two
without widening their junction, which no pair shows, routing.md, "The lowering
fills the gap between two shapes of one net ..."); KLayout's checks called at
run time in `finish`, beside the crate in the lowering (two implementations of
one rule, which a lowering in WebAssembly can't share).

**The corner check is the decks' checks' geometry in exact integer arithmetic,
held to KLayout's answers but not to its arithmetic: where KLayout's doubles, or
its rounding of a crossing to the grid, part from the exact geometry, the crate
`cornered` gives the exact answer, and its test names each recorded case where
that differs from KLayout's.** The crate is written from what the width and
space checks find (its doc): parallel edges with the metal on opposite sides,
their partial edges within the distance, the merge of each polygon for the width
and of each rectangle with its neighbours for the space, and shielding, by an
edge that crosses both sides that join a pair's partial edges. Each decision is
exact: two edges meet where gap² + offset² < d²; a partial edge's end, a
coordinate plus or minus the root of a whole number, never a half, rounds to the
nearest coordinate by an integer square root; and a shield's crossings of the
sides are compared through products of integers, never computed. The reason is
the licence: KLayout is GPL-2.0-or-later, and a translation of its source,
linked into `_core`, `draw`, `lower` and the fill, would bind every binary that
Ledare distributes ("Code that translates another project's code keeps its
notice", ../decisions.md). The differences are of arithmetic alone, of three
kinds. KLayout's doubles cancel along edges of millimetres, where a stretch's
term d² − |q|² vanishes against the edge's square: they find pairs at the
distance and past it, and lose stretches under it, from about 2^28 nm; and its
tolerance drops a partial edge shorter than 1e-10 of its edge. Where an edge
meets one side at its end and crosses the other within half a nm of it, KLayout
rounds the crossing onto the end, reads the one point that the sides share, and
by the order of its scan leaves the pair unshielded, which the exact geometry
shields. And where a rectangle's box grown by the space passes KLayout's 32-bit
coordinates, within the space of -2^31 or of 2^31 - 1, its space check misses
the rectangle's corners, short edges with no shield among them, which the crate
finds, as the copy did: corners 5 nm apart at x = -2^31 under a space of 6,
found once both move 6 nm right; the lowering's proofs refuse such a box
(routing.md, "The lowering's requests and its results, ..."). Of the 50 recorded
cases, 6 are of the first two kinds (`EXACT`, cornered_tests.rs), and a probe of
the crate against the one that copied KLayout, on two million seeded random sets
within KLayout's coordinates, found differences of those kinds alone, KLayout's
own answers on each the copy's: 2 in 700 000 sets at both PDKs' routing layers'
widths and spaces on their 5 nm grid, each a shield rounded so (commit db0c5dae0
gives its counts). Where the two part, DRC, which runs KLayout, still decides
what the decks find: a corner that only KLayout's rounding finds is DRC's to
name, as every corner was before `finish` read them; and one that only the crate
finds, along edges of millimetres, under KLayout's tolerance or within the space
of its 32-bit limits, `finish` names, which DRC would pass. No layout's drawing
nor block's sign-off changed. *Rejected:* keeping the translation, under the GPL
(it would bind every binary that Ledare distributes); a clean-room rewrite of
KLayout's exact bits, its scan's order and its rounding of a crossing (only its
source tells them, so that the rewrite would follow the code that it set out to
leave, for differences that the probe found in 2 of 700 000 sets at the PDKs'
grids).

**Every piece of a finished cell's merged routing metal holds its layer's least
area, which `finish` checks once its connectivity holds, as an early check of
what the decks judge.** The decks measure a layer's metal merged, whatever drew
it (gf180mcuD's M1.3, sky130A's met1.6 and li.6, and their like on the metals
above), and a piece under the least passed `finish`, the lowering and LVS, to
fail at sign-off alone: a row's source or drain contact that no wire, rail or
strap takes keeps the pad of its contacts, which the rows draw without the least
area, as the routing runs on from it (devices/mos.rs's `strap_stack`): one
contact's, under the least at the rows' usual enclosure, on fingers narrower
than hold two (one mcon's on sky130A), 0.83 um on gf180mcuD and 0.63 um on
sky130A, as drawing the series pair of untaken_series.stk every 10 nm found,
0.0936 um^2 of m1 against 0.1444 and 0.0754 against 0.083; a NAND's inner node,
a comparator's tail banks and a split slow PMOS downstream each took a track of
their own to pass.

The check (the crate `areas`, finishing_checks.rs's `areas`) is not the judge:
the decks are, and it refuses no layout that they pass; where it can't see the
metal that they measure, it passes and leaves them to judge. It reads each
routing conductor (`Tech::conductors`: sky130A's li and m1 to m5, gf180mcuD's m1
to m5) whose descriptor gives a least, over the cell's own shapes and its placed
cells' at any depth, flattened, as the decks see them. It merges a layer as the
decks do: shapes that share area or a stretch of edge (`geometry::regions`, a
sweep) and shapes that meet at a corner alone, a point that is a corner of both,
each joined to the first shape with that corner (a hash of the corners); each
piece's area is its union's (`union_area`, a sweep), n log n of a layer's shapes
(200,000 shapes on two layers took 1.0 s in a test's unoptimized build; 16,000
coincident rectangles 0.05 s, where comparing each pair at a corner took 4.5 s),
and it refuses a piece under the least, the least itself passing. It runs after
connectivity, only where no check before it found a problem, so that the shapes
that share area or edge are one net's; but connectivity joins no two shapes at a
corner alone, nor does the corner check compare two nets, so two nets' shapes
that meet so pass both, and the decks merge them into one piece, a short at that
point, which their other rules find (two pinned 0.25 by 0.3 um rectangles of
gf180mcuD's m1 on two nets, 0.15 um^2 merged, no M1.3 there, which the deck
finds by M1.1 and M1.2a): such a piece is not measured, and the check names each
pair of nets that meet so, as connectivity names each pair of a short, which
`finish` refuses in its place (areas_tests.rs,
`shapes_that_meet_at_a_corner_alone_are_one_piece` and
`a_chain_of_corners_names_each_pair_of_nets_that_meets`). It lives here rather
than in connectivity, which joins shapes by their edges alone, as the extraction
and LVS read them, for every check after it: the corner is a fact of the decks'
merging, which only this check and the corner check read.

What it can't see it doesn't measure, and the decks judge: a piece that holds a
pin of a placed cell drawn elsewhere (`ExternalGds`), as the walk holds such a
cell's pins in place of its metal (finishing_cells.rs), so that a piece of the
parent's metal and such a pin is passed whatever the cell's metal there, though
the decks may find it under the least (a turned child's 0.3 by 0.3 um pin and
the parent's metal beside it, 0.135 um^2 merged, pass `finish` where the deck
reports M1.3: draw_layout_finish_test.rs,
`a_piece_that_holds_a_pin_of_a_cell_drawn_elsewhere_is_left_to_the_decks`); and
sky130A's li inside `areaid.ce`, which the decks exempt from li.6. That one it
measures anyway: the check reads no marker, and the descriptor names no layer of
it (rules_steps: "The die-ring, areaid.ce, areaid.zr and UHVI contexts are
outside Ledare's drawing"), so every li is held to li.6. No Ledare layout draws
the marker, but a cell drawn elsewhere may, and a parent's li under such a
cell's `areaid.ce` is then refused where the decks pass it (the review's case: a
0.2 by 0.2 um piece of li under a placed GDS's marker, which DRC passed and
`finish` refused). Ledare has no such cell yet; reading the markers of cells
drawn elsewhere is to be settled when a generator first places one.

A piece that holds a row's source or drain contact on its own layer, of its net,
is said at the row's line, after the code that declares it, as the rows' errors
are, with the contact's name, its net, its box, its area and the least, and how
to take it, by a diagram's wire or a script's routing (a contact's window found
through a spatial index, on the piece's layer alone, so that sky130A's li under
an m1 window is no contact's: `a_piece_finds_a_window_on_its_own_layer_alone`);
another by its layer, net, box, shapes and areas. The rows draw such a pad at
the least area where the routing's graph takes none of its net's contacts
(rows.md, "A row draws the pad of a source's or drain's contact that nothing
takes ..."), so the check is the backstop of what they don't draw, a direct
drawing's and a Python layout's. A subcell's own drawing is measured on the nets
within its cut alone: one that crosses the cut is a port that the cell placing
it may join, with metal of its own on any layer, and that cell measures it
merged, the subcell flattened into it.

Its first run, over Ledare's layouts, blocks and framework tests, found no block
under it, and these fixtures that DRC never ran on: draw_subcells_test's stub
block's m4 pin, 0.28 by 0.28 um, now 0.28 by 0.52; a subcell's m1 pad there on a
net that crosses its cut; script_fixtures.py's `framed`, whose open drains and
sources, 0.56 um wide on gf180mcuD, kept pads of one contact, then 1 um wide,
which the rows' pads that nothing takes returned to 0.56 um; and the sign-off
fixtures that the test-only `finish_placed` finishes, whose rows stand unrouted,
their drains left as pins on pads of one contact (matched_cuts_fixtures.py's
pairs, the conformance suite's matched pair): as the rows' matrix passes `m1`'s
least area on a contact, which only routing meets (rows.md, "A matrix of rows is
checked with each PDK's signoff DRC, ..."), the check passes a piece of the
rows' own shapes alone that holds a row's source's or drain's contact where the
drawing's rows stand unrouted (`Drawing.unrouted`, which only `finish_placed`
sets), and measures any other, one that a fixture's own metal joins among them.
*Rejected:* diffusion, taps, poly and the implants too (the rows and the devices
draw them whole, by no routing, and the rows' matrix holds them to each PDK's
decks: rows.md, "A matrix of rows is checked with each PDK's signoff DRC, ...");
a piece's area as the sum of its shapes' (overlaps would count twice); shapes
joined at their edges alone, as connectivity joins them (a corner piece of two
nets was refused as two small pieces that the decks measure as one, and its
short went unsaid); every pair of shapes at a corner joined (quadratic in a pile
of coincident rectangles, for no group that the first alone doesn't make); the
check moved into connectivity (every check after it reads connectivity's joins
by edge); a piece that holds a cell's pin drawn elsewhere measured as its pins
stand (it would refuse layouts that the decks pass, the cell's metal there
unseen); a subcell's pieces that hold one of its pins exempt, as an open's are
(the cell that places it may join a port's metal anywhere, its pin on another
layer); the check before connectivity (an open's pieces, or a short's, would be
measured as they stand, beside the words that say what is wrong with them); a
check of the rows' pads alone (a lowering's run meets the area by its own
measure, but a direct drawing, a block's pin and a subcell's metal by none).

**Layers have Ledare's names, the same on every PDK.** `m1` is the first metal
everywhere, `li` SKY130's local interconnect, `contact` the cut from diffusion
and poly to the first conductor above it. The descriptor maps them to GDS layers
and gives their rules (`LayoutRules` in `pdk.proto`), with the signoff deck's
rule names in comments, so one implementation of each primitive draws every PDK.
A test runs the primitives through each PDK's DRC and LVS over a range of sizes.
*Rejected:* the PDKs' own layer names (block code would differ per PDK);
glayout's convention of calling SKY130's `li` "met1", which shifts every metal
by one.

**A conductor is a layer that a cut joins from above, or a metal that one joins
from below, and the conductors make one chain, which `Tech::new` checks.**
`Tech::conductors` lists them bottom up, each joined by its cuts to the next one
up, whatever order the descriptor lists its cuts in. So `m1` is one where only
`via1` joins it, as on a descriptor of the routing's layers alone (decisions/
routing.md, "A native row's bound stands for the row's own layers."). Diffusion,
taps, poly, a MIM capacitor's top plate and a resistor's head, which aren't
metals, aren't conductors: a via from one draws no pad on it, as the layer's
device draws it; `Tech::wires` adds the plate. A via draws its pads on
conductors alone, and `Tech::stack` and `Tech::cut_between` find its cuts from
its lower layer up. Among other readers, `finish`'s width, notch, spacing and
clearance checks, the rings and the matched cuts' sign-off read the conductors,
the lowering, the rows and the devices step from a conductor to the next one up
to find the cut between them, and the routing reads the layers between two
metals from `LayoutRules.metals`. So `Tech::new` refuses a descriptor on which
any of them would go wrong without an error: a cut that joins from below a layer
that is no conductor, diffusion, tap, poly, capacitor's top plate or resistor's
head; two cuts that join one layer from below, a plate among them; a metal that
no cut joins; cuts that don't make the conductors one chain, as where they leave
two conductors that no cut joins up to, or loop; and metals that aren't
conductors one after another in its order. A via stack finds its cuts by its
lower layer alone, so two cuts from one layer are refused even where each
capacitor names its own (`plate_cut`), as two capacitor classes on one plate
layer with cuts up to different metals: a via from that plate would take
whichever cut is listed first. No shipped PDK has either. *Rejected:* the layers
that cuts join from above alone (a metal that only a cut from below reaches, as
`m1` without `mcon` or `contact`, lost its pads and its checks without an
error); every layer that cuts join but diffusion, taps and poly (the MIM top
plate, which its capacitor draws, would be a routing conductor); the conductors
in the order in which the cuts first name them (pdk.proto lists the cuts bottom
up, but that doesn't order two cuts up to one conductor: `capm_via` listed
before `via3` would put `m4` below `m3`); a refusal where each via is drawn (the
primitives and several of the lowering's passes filter a via's layers, each of
which would need the same check).

**The drawers are a package of their own, ledare/layout/drawers/, after stick/
and procedural/, whose steps they run, and depend on no target of draw/.**
`DiagramLayout` and `ScriptLayout`, which draw a block's layout in a tool's or a
test's process, with `DrawnLayout`, `drawn_by_program`, `read_drawn`,
`run_drawing`, the edited steps and rows_parity, live there; the steps that they
run, diagram.py's and script_layout.py's, stay in stick/ and procedural/. A
drawer takes the drawing program and Stick's programs by their paths from its
caller (`Programs`, a reference's `draw=`), so it needs no target of draw/.
stick/cases, a package of tests, draws through the drawers almost everywhere
(its fixtures' `drawn`, `edited` and golden entries, `case_drawing.layout`), and
the directories' rule 4 (proposals/done/layout_in_rust.md, "Its rules") lets it
run the drawing program but take no other target of draw/; in their own package
after stick/ and procedural/, every user takes the drawers, stick/cases among
them, with rule 4 as it is. *Rejected:* the drawers in draw/, as the proposal's
table first had them, their users in stick/ moved there first (about 25 of
stick/cases' tests, its golden fixtures among them, against rule 4's
"stick/cases stays"); widening rule 4 so that stick/cases may take draw/'s
drawers (what stick/cases may take of draw/ is the program, as a process,
alone).

## Techniques

**Layout techniques are to be stated, not drawn, each with a rule, a check and
something that rewards it.** The layout vocabulary, above all Stick's, grows so
that a block can state most of the techniques that designers use: mirror
symmetry, common centroid, interdigitation, dummies, crossing styles, pin
placement, guard rings. A block offers its alternatives as choices in its
parameters, and a sweep compares them after layout. An agent, perhaps with a
solver, can then explore a block's sizes and techniques together (see
[concepts.md](../../concepts.md#where-layout-is-going-techniques-stated-not-drawn)).
Each technique comes with a way to state it; the library's rule that draws it; a
check, made from the drawn cell, that the layout does it; and something that
rewards it: a model in simulation, or until there is one, intent in the
schematic that asks for it, as matched groups' levels ask for dummies
(proposals/done/matching.md). A search keeps only what something rewards: on
GF180MCU, the low-offset OTA's Monte Carlo passes a plain pair as well as its
quads, since it has none of the gradients that the quads cancel
(`blocks/ota/README.md`, finding 10), which its spec has measured since
gradients became conditions (see "Gradients across a block are conditions of its
spec"). A technique may come in with fewer of the four, for blocks to choose by
hand; a search chooses it only once it has all four. Intent stays in the
schematic and techniques in the layout; mirrored pairs deliberately constrain
the physical relationship too, as "Mirrored pairs keep their structural intent"
explains. Shapes stay available for what the vocabulary can't say. What the
direction still needs (a group of rows above the row, techniques chosen by name,
checks from cheap to expensive with a scorecard, and models of what techniques
buy) is listed in
[layout_coverage.md](../layout_coverage.md#what-the-direction-still-needs), each
to be proposed on its own. *Rejected:* inferring constraints from the netlist
and leaving placement and routing to an algorithm (ALIGN's and MAGICAL's way,
and the automatic placement that the rows engine rejected: the technique is then
the algorithm's, and a designer's constraints mean something only relative to
its other choices, as overrides mean only relative to an engine that re-solves
around them); a designer's procedure as code (BAG's way, rejected for sizing in
"Optimizers live outside generators": each generator's placing and routing code
is a technique of its own, which another block can't choose and which nothing
but the spec checks); shapes as the space that agents explore (too large to
search, and nothing checks what a shape is for); techniques that nothing rewards
(a search drops them).

## Resistors, capacitors and diodes

**Resistors and MIM capacitors are drawn from rules in the PDK's descriptor.**
`ledare/layout/devices/passives.py` draws the schematic's PDK resistors and
capacitors at their sizes from the descriptor's `ResistorLayout` and
`CapacitorLayout`. A resistor is a strip: the body between two heads with
contacts, and markers around parts of it, each a layer grown by an amount past a
part (SKY130's RPM, PSDM and NPC around the whole strip, GF180MCU's RES_MK and
SAB around the body and its PPLUS around the heads of its 1 kOhm a square poly
and around the whole strip of its unsalicided p+ poly), widened to its layer's
minimum width and area; a MIM capacitor is a top plate over a bottom plate, both
reached from the metal above. The rules are those of the PDKs' own generators
(Magic's), with DRC and LVS of several sizes of each class on both PDKs as the
check. The body is a layer of its own, `resistor`, on poly's GDS layer but not a
conductor, so that the connectivity check doesn't join the ends; the cut from a
MIM capacitor's top plate is `capm_via`, on the via's GDS layer, so that it
joins the plate and not the bottom plate under it. *Rejected:* glayout's (it has
no poly resistor, and its GF180MCU MIM capacitor is option A's, which Magic
doesn't see on gf180mcuD); the PDKs' generators (Tcl in Magic and Python in
KLayout, not data, and SKY130's draws RPM too narrow for its own DRC); recipes
in code per PDK (the rules would be in Python rather than the descriptor, and
every new PDK would need code).

**Resistors are drawn in rows with a substrate tap.** Resistors placed together
are matched ones, so they are drawn side by side at the descriptor's strip
space. Markers that touch or overlap merge; otherwise they merge only across a
gap narrower than their layer's minimum space. Without merging, GF180MCU's
strips 0.4 to 1.2 um apart would fail PP.2, SB.2 or HRES.1. On SKY130, 0.48 um
between strips keeps NPC separate, meeting npc.5's maximum enclosure and npc.2's
space, while RPM and PSDM merge. Each multiplier is a strip, and a device's
strips are joined at their ends, so it has one shape per terminal. The body
terminal is the substrate under the resistors, which Magic names `VSUBS` unless
a tap ties it to a net, so a p-tap below (`tap = "down"`) or above
(`tap = "up"`) the heads ties it to the resistors' body net, with its implant
joined to theirs (the gap between them is narrower than the implant's space).
`tap` is required in `passives::resistors` and every row front end (`"down"` or
`"up"`, no default, as `contacts` on `capacitors` and `legs` on
`capacitor_units` are); drawing `"up"` inverts `flipped` on upright units before
building the `"down"` geometry and reflects every shape, terminal (preserving
its `matched` flag) and sized cut across `y = 0`, so `"up"` is the exact
top-to-bottom mirror image of `"down"` while keeping `flipped`/`turned` terminal
orientations in the placed cell (`a` at top unflipped, `b` at top flipped, `a`
at left turned 90 and at right turned 270). The body net is then the
substrate's, so `finish` checks that the substrate, and each n-well, has taps of
one net (taps on two nets short them, which LVS reports only as netlists that
don't match); resistors over an n-well, with its net as their body, aren't
drawn. *Rejected:* a resistor at a time, placed by the block (every block would
have to know the spaces at which markers merge); a tap ring (more area for
nothing LVS or extraction needs); taps along the sides (the tap's implant would
meet GF180MCU's salicide block, which HRES.10 allows to overlap the implant by
exactly 0.1 um); defaulting `tap` to `"down"` (leaves tap orientation implicit,
unlike `sd`, `contacts` and `legs`); swapping terminals `a` and `b` on upright
units under `tap = "up"` instead of inverting `flipped` before reflecting (would
make `turned` mean opposite physical orientations on `"down"` and `"up"` rows);
refusing a body that isn't the block's ground port (rows' taps, and those of
blocks placed together, short the substrate just the same, so the check is the
cell's, on its flattened shapes).

**A row's units turned a quarter keep m1's drawn space between the pads of two
nets that meet end to end.** Turned a quarter, a unit's heads stand at its ends,
and the row places it at the strips' space from its neighbour's heads. A head's
pad on m1 grows past the head to hold a via, and two side by side on a matched
head (`matched_heads`, as a row of resistors draws its heads), so on gf180mcuD's
ppolyf_u_1k at 1 um the facing pads of two nets overlapped by 0.26 um and
shorted (fd_ota's sense strips in `RCa1 | RCb1`, turned 90 and 270, m1a against
m1b). The drawing moves such a unit right until its pads, grown, keep m1's drawn
space from every pad of another net placed before it (`Tech::drawn_space`: the
relaxed space where the PDK has one and the layout doesn't keep m1 at the least,
255 nm on gf180mcuD rather than its least, 230 nm, so that no relaxed space
finding of G13's stands between them), by whole pairs of grid steps, so that a
mirrored row's axis, its strips' middle, stays on grid. Pads of one net still
meet, as a series pair's ends do, and a row without a turned unit is drawn as
before. `devices_tests.rs` draws two such units of two nets, held to the drawn
space, and of one. *Rejected:* growing a turned unit's pads across its strip (it
would change every matched head already drawn turned, sky130A's sense strips
among them); refusing such a row (a diagram has no other way to lay a mirrored
pair of two nets end to end); leaving it to finish (it names the short, but no
diagram can move the units apart).

**A cell records each MIM capacitor and resistor that it turns a quarter; LVS's
reference swaps a turned MIM capacitor's width and length, as Magic reads them,
LVS compares the MIM capacitors' sizes itself, and the extraction that
post-layout simulation reads gives each its own back.** Magic extracts a MIM
capacitor's width as its extent along x, so a capacitor turned a quarter, by a
row's `turned`, extracts with its width and its length swapped; its area and
perimeter, and so its capacitance, are the same, but a model may read the two
apart, as sky130A's MIM model's series resistance reads its length over its
width. Magic reads a resistor's width and length along its strip, whatever its
turn: every class of both PDKs, turned a quarter and a half, extracts at its own
and matches LVS's properties (turned_passives_test.py). The layout records the
devices that it turns a quarter in its own frame, each by its name, its angle
and its mirror, once for each angle and mirror that its units stand at, and of a
capacitor the top plates of its units that stand at it, in the cell
(`Cell.turned`, cell.proto's `Geometry.turned`), which its fingerprint holds,
resistors too, for the subcells that compose the record
(proposals/done/stick_hierarchy.md): a subcell's own drawing records each MIM
capacitor and resistor that it draws, whatever its turn, which the flatten
composes with the subcell's placement, so that the block's cell records those
that stand turned a quarter in it ("A layout flattens each subcell of its stick
diagram as `finish`'s last step, ..."). A capacitor that isn't square whose
units are turned unalike is a `LayoutError`, as LVS compares one width and
length for all of them; a square one's units, and a resistor's, extract alike
whatever their turn. So:

- LVS compares each cell in its own frame, a placed cell on its own, so the
  reference that it compares a cell with (dummies.py's `netlist`) swaps the
  width and the length of each MIM capacitor that the cell itself turns a
  quarter (the crate `turned`'s `swap`, by `by_module`), whatever the placements
  above it turn it. No simulation reads that netlist.
- netgen's setups take the MIM cells for black boxes, on both PDKs ("... are
  black boxes" in its report), so its verdict says nothing of their sizes. LVS
  compares them itself (toolbox/lvs/lvs.rs's `unlike`), capacitor by capacitor:
  in each subcircuit of the reference, the MIM capacitors by class, the nets of
  their terminals a and b, and their width and length, counted by their `m`, as
  the reference states them and as Magic extracted the cell of its name, whose
  nets the cell's labels name as the schematic's (gds.py). A difference fails
  the properties and is listed (`LvsReport.unlike_sizes`), and so is a
  subcircuit with MIM capacitors whose cell Magic didn't extract, which the
  comparison can't account for.
- The extraction that post-layout simulation reads is flat, in the top cell's
  frame, where a capacitor's unit stands turned a quarter if its own cell's turn
  and the placements above it, composed, turn it an odd number of quarters (a
  mirror swaps nothing): the crate `turned`'s `standing` gives each such unit's
  top plate there, from each cell's plates and its record's. The extraction
  finds each extracted capacitor's plate by the device that Magic wrote its card
  for: Magic's netlist names a card by no identity of the device's, and numbers
  its cards in no order that follows them, but each device stands at a corner of
  its plate in both of the cell's files, the .res.ext file giving there the
  nodes that its card is on and the .ext file the width and length that Magic
  read, which its card writes (extraction/readers.rs's `plate_points`). A card
  is the device on its nodes of its width and length; two that share both are
  cards that differ in nothing but their names, either of which stands for
  either plate. The extraction swaps the width and length of those on a plate
  that stands turned back to the schematic's (`intended`), so that the model
  reads each capacitor as its schematic states it, and refuses a capacitor that
  it finds no plate of where one stands turned, as it then can't tell which.

turned.py's `by_module` is the crate `turned`'s (devices/turned.rs), which
turned.py calls through `_core`; the crate `dummies` swaps by its `swap`, and
the extraction calls its `standing` and `intended`. `_core`'s bindings of the
four take exactly the types that they state (core_extension.rs): the cells',
circuit's and PDK's messages, a set or frozenset of names, the extraction's
`Spice` of `Card`s and strs, and exact dicts, lists and tuples of ints of 64
bits; `standing`, `swap` and `intended` each message only as protobuf's
serializer writes it, as `dummies` takes its own, and `by_module`, which every
drawing calls, reads each cell's name and turned records through the message, as
its Python did, so that it never serializes the shapes, and so reads a library
that the others refuse as the Python did. Where Python's ints would grow past 64
bits, a plate placed there is an OverflowError, and a cell that places itself,
where Python's recursion ended, is a RecursionError at once; a hierarchy of any
depth else is walked, on a stack of the walk's own. A quarter's count is
Python's floor division and modulo of a turn's degrees, so a turn of -90 is 270,
and a turn of 45 is none.

*Rejected:* refusing a quarter turn of a capacitor that isn't square, as
`Layout`'s own `Devices.orient`, since deleted, did (a row of capacitors turned
a quarter, and a cell holding one turned, are drawings that blocks ask for);
trusting netgen's verdict (it compares no MIM capacitor's size: it matched
`capped`, in ledare/tests/stick_block_test, whose child's capacitor the flat
extraction read 8 by 5 against the schematic's 5 by 8); swapping the schematic's
capacitor for simulation too (pre-layout simulation would then simulate another
capacitor than the schematic states); keeping the swap in the flat extraction
(sky130A's series resistance would read another capacitor); recording only
`Layout`'s own turns (a cell read back from its library, as the sweep and the
checks read it, would lose them); finding a turned capacitor in the flat
extraction by its nets and the size that Magic read (a turned 5 by 8 capacitor
and an upright 8 by 5 one on the same nets both read 8 by 5, and both would be
swapped); pairing the cards on the same nodes with their devices by their order
(Magic orders neither by the other, so a turned 5 by 8 capacitor and an upright
6 by 9 one could take each other's plates); comparing a subcircuit's sizes as a
whole (two capacitors on other nets that exchange their sizes would match);
refusing a square capacitor's units turned unalike (they extract alike, and a
square array may turn some).

MIM capacitors are drawn with their width along x. The bottom plate's cuts are
beside the top plate, on the left or right, and both terminals are on the metal
above the bottom plate (`m4` on SKY130, `m5` on GF180MCU), as in the PDKs'
generators. GF180MCU's CAP_MK covers the top plate only: Magic drops the Via4s
inside CAP_MK over Metal4, which would leave the bottom plate unconnected (the
PDK's KLayout generator draws it over the whole bottom plate). A multiplier's
top plates share one bottom plate.

**A cell records each strip and each top plate that it draws, with its device
and where it stands; a placement carries the record into its placer's frame.**
An extracted passive is a card a unit, and devices of one cell, size and nets
are cards that differ in nothing but their names: a post-layout reader that keys
them so has a pool and no way to tell whose card is whose
(proposals/done/parallel_passives.md), and a check that finds a strip's or a
plate's device by its ends' nets can't tell them apart either. The rows know
each unit's device as they draw it, so the passive drawing records each
resistor's strip, its body between its heads, and each MIM capacitor's top
plate, with its device's name (devices/passives.rs's `Unit`); every move of the
rows moves it as it moves the drawing's shapes, the placement's result carries
it (placement.proto's `Placed.passives`), and `finish` writes it in the cell
(cell.proto's `Geometry.passives`), in the cell's frame. Each flatten moves a
subcell's record into its placer's frame, whatever the placement's turn and
mirror, so that a block's cell holds its own drawing's and its subcells'
(finishing_records.rs's `units_moved`; subcells.py). A block that a cell places
keeps its own record, as it keeps its fingers. Every Rust reader of a `Tree`
carries the records, and the turned plates (`Geometry.turned`), into the top
cell's frame by one walk of the placed cells, the model's
(model/placed_passives.rs's `Walk`); the Python reader of a Python cell,
passive_units.py's `placed`, composes its own placements, as its docstring says
why. The walk is one traversal of the tree (model/cell_tree.rs's
`Tree::standing`, which `Tree::placed` also reads, stopping at its first
overflow): each cell that `Tree::walk` enters, in its order, with where it
stands in the top, its placement composed with the one above it as the traversal
enters it, and the traversal goes on past a composition that passes 64 bits. The
walk keeps, for as long as its reader holds it, the placements, those drawn
elsewhere left out and listed apart, each with its path, its serial in the
traversal and whether its cell records any unit, and where each entered cell
stands, by its serial and by its path, the last of a path's, those drawn
elsewhere among them. Where any placement passed 64 bits, every lookup of where
one stands is refused the overflow, and a reader that looks none up is refused
nothing. A lookup gives where the placement itself stands (`Walk::transform`)
or, for a reader that keys placements by their paths as cell.py's
`Cell.placements` does, where its path's last placement stands
(`Walk::at_path`); which a reader looks up, and for which placements, is its own
rule, stated with it below. The record is no shape: the GDS and every check's
geometry are as they were; the canonical cell sorts it by its bytes, and a
golden's hash of what a drawing records holds it. Python's `Drawing` carries
none, so a cell that Python builds by hand from the devices' drawings
(sign-off's fixtures) records no unit, as a cell drawn before the record records
none. A post-layout reader gives an extracted passive's card its device by the
unit that holds the card's point, and a card that no unit holds no device by its
place (spec/dut/places/places.rs's `place_cards`, compile.proto's `Pool.placed`;
proposals/done/names_and_terminals.md, "Whose card a passive's is"). The units
and the lookup are the model's (model/placed_passives.rs's `Drawn`): the walk's
units, each moved by its own placement, looked up for every placement, one whose
cell records nothing too, each device by its block's path, `X1/R1`, written by
the references' crate; and a point's unit is the one of the whole drawing that
holds it, as a rectangle holds its own lower left corner, of a device that the
caller allows, and a point of no unit, of two whatever their devices, or of one
of a device that the caller doesn't allow is kept apart from a missing point,
with the units that it names (`Drawn::holding`), which the annotation collapses
to no device. The lookup of the rectangles that hold a point is its own
(model/rect_index.rs's `PointLookup`), which the places of extracted transistors
share over the recognised fingers (spec/dut/places/places.rs's `extracted`). It
reads the index of rectangles that finger recognition reads, so that it visits a
few of its nodes, not every unit. The symmetry check reads and binds the same
walk's units, and its drops give the cards of passives in parallel their devices
by the same lookup (signoff.md, "The symmetry check reads the cells that its
extraction was extracted from, ..."). The sign-off's units of a cell's passives
(signoff/passive_units.rs), which the matching test and the routing over
resistors read, give each strip and plate recognised in a placed cell the device
that the cell records at its rectangle, each placed cell's record and turned
plates moved to where its path's last placement stands, looked up for every
placement, each device by its name in the cell's module, and hold the record to
the drawing; a cell that records none is read by its units' nets (signoff.md, "A
group of resistors or of capacitors is measured by the same rules, ..."). The
matched cuts (signoff/cells/matched.rs) read the same record, in the placements
and of the strips that their own rule names (signoff.md, "The matched cuts hold
each matched device's contacts, ..."), moved as the units' are, looked up only
for a placement whose record they read. The electromigration check's turned
plates and quarter-turned cells (signoff/electromigration/check.rs's `Flat`),
which the matching test's same wiring reads too, are those of the units' rule:
each placement's path's last, looked up for every placement, once the check has
refused the cells drawn elsewhere that the walk lists (`Walk::externals`), whose
shapes it doesn't know.

*Rejected:* a walk of each reader's own (the drawn units, the sign-off's units,
the matched cuts and the electromigration check each had one, which composed the
placements each its own way and at its own time, and moved the records apart); a
walk that composes in a second traversal of the tree at its first lookup (two
walks of one hierarchy, and a second notion of where a placed cell stands);
finding a unit's device at `finish` from the terminal pads that the rows name by
device, as the turned record finds a capacitor unit's (a resistor's pad spans
all of its device's strips' heads, and matched heads widen it, so that what the
drawing knows would be inferred from where pads reach); recording a unit by its
index among the drawing's shapes (the rows merge, sort and add shapes after the
drawing); recording a placed block's units in its placer's cell (a block's cell
is drawn once and placed by any parent, so its record is its own, as its fingers
are).

**A cell records each finger that its rows draw, with its device and where its
channel stands, whether or not another device is parallel to it; a placement
carries the record into its placer's frame.** Two MOSFETs of one polarity on the
same gate, source and drain, of one size and class, differ in nothing that the
drawing's shapes say, LVS merges the two, and their extracted cards are alike,
so without the record a check or a post-layout reader that needs a finger's
device has no way to tell whose a finger is. The rows know each finger's device
as they draw it, as a row draws each channel within its group, so `mos_row`
records each channel, the diffusion where a gate crosses it, with its group's
device (devices.rs's `Unit`, mos.rs's `Row::channels`), as the passive rows
record their strips and plates (above). Every move of the rows moves it as it
moves the rows' shapes: a row's shift, a mirrored row's halves, a turnover,
frames side by side and a second placement (building.rs's `shifted` and
`turned`, native/merged.rs); the placement's result carries it
(placement.proto's `Placed.finger_units`, as `Placed.fingers` counts the fingers
already), and `finish` writes it in the cell (cell.proto's `Geometry.fingers`),
in the cell's frame. Each flatten moves a subcell's record into its placer's
frame, whatever the placement's turn and mirror, in Rust and in Python
(finishing_records.rs's `units_moved`; subcells.py), and cell.py keeps it
through a read and a write. A block that a cell places keeps its own record, as
it keeps its dummies. The entries are those of the strips' and plates' record, a
device by its name in the cell's module and a rectangle (cell.proto's
`DeviceRect`, named for what both hold, as a channel is no passive's unit), in a
field of their own. The record is no shape: the GDS, the circuit, LVS and the
lowering's choices are as they were; the canonical cell sorts it by its bytes,
and a golden's hash of what a drawing records holds it. Python's drawing of a
row carries none, so a cell that Python builds by hand from rows records no
finger, as a cell drawn before the record records none.

A dummy's finger is recorded with the empty name, as a size record names a
dummy's cut (cell.proto's `SizedCut`): a dummy group's (`Group.dummy`), whether
the row made it at an end (`dummies = n`) or was given it. Dummies get their
names at `finish` and a flatten joins or renames them (`Geometry.dummies`), so a
name in the record would have to follow both, where the empty name says that the
finger is one of the cell's dummies, which their nets, size, implant and class
tell apart. A transistor of the schematic that a row draws is a device, by its
name, a dummy switch's dummy among them, which the schematic has.

**Its readers.** Sign-off and the readers after layout find every finger of a
finished cell by the record and hold it to the shapes (signoff.md, "A cell's
transistor fingers are recognised from its shapes, ..."), and so do the rows, of
a block that they place, for its matched gates. The drawing's own readers of its
channels, before the cell is finished, take each finger's device as the rows
gave it (`fingers::channels`): the latch-up marks, the dummy switches, a
statement's gates, G13's keep-off and the shapes' provenance. The lowering's do
too, from the placed rows' message, which carries the fingers of the layout's
own rows and of its subcells, where they are placed (rows/placed.proto's
`Rows.fingers`), in both of its requests. They don't hold it to the shapes
again, as every layout's sign-off does, and they read by nets only the shapes of
a drawing that has no record, as a test builds them.

A row draws each channel exactly as wide as its device's finger and as long as
its gate, in whole nanometres: the planning copies both from the schematic's
MOSFET (`finger_width_nm`, `length_nm`; planning.rs's `group`), `mos_row` draws
them as they are, and no move changes a rectangle's sides but to turn it.
framework_tests/private's `drawn_fingers_test` holds it, and the record to the
drawing, over every block's layout and Ledare's fixtures of subcells mirrored,
turned and flattened, of procedural layouts and of flared, butted and stepped
rows with dummies: each channel, a `diff` shape of no net, has exactly one entry
at its rectangle and nothing else has one, each entry's gate and diffusion are
on its device's nets, it is its device's finger width across its gate by its
length along it, each device has its fingers times its multiplier entries, and
at coordinates written in the test, through a mirror and a turn, the record
names the device that stands there.

*Rejected:* more entries of `Geometry.passives` (its readers ask whether a cell
records any strip or plate at all, as the sign-off's units and the matched cuts
do, which a transistor's entry would answer wrongly); recording only the fingers
of devices in parallel (cells of other layouts would stay as they were, at the
cost of a second rule for when a record is complete); a dummy's finger by the
name that `finish` gives it (a flatten renames it, and the rows don't know it);
finding a finger's device at `finish` by its nets, or by counting along each
row's pattern (the first doesn't tell devices in parallel apart, nor the second
where a pattern can't be counted, and it repeats the rows' planning); recording
a finger by its index among the rows' shapes (the rows merge, sort and add
shapes after the drawing); recording each finger's class (the markers over it
say it, and a recorded class would have to be held to them all the same);
keeping the message's name `PassiveUnit` for both records (it would say of a
channel what it isn't).

**A MIM capacitor's top plate carries the PDK's length marker, where it has one:
GF180MCU's MIM_L_MK, a strip 0.1 µm deep inside the plate along its edge at the
start of its length, across its width, as the PDK's own MIM generators draw
it.** MIMTM.12 asks for MIM_L_MK "to mark MIM capacitor's length", for LVS, and
gives no figure; the manual's option-B figure draws it along one whole edge of
FuseTop, and both of the PDK's generators (pymacros/cells/draw_cap_mim.py and
klayout_api_cells/draw_cap_mim.py) draw `Box(0, 0, w, 0.1)` on a plate `w` wide
along x and `l` long along y, Ledare's axes. `CapacitorLayout.length_marker`
names the layer and the depth, which `passives` draws on each top plate, a
multiplier's and a unit's alike, so that it turns and mirrors with its plate.
Inside the plate, it costs no area: the layouts that it moved gained a shape a
plate and kept their bounding boxes. The PDK's KLayout LVS deck takes FuseTop
for a capacitor only where it meets CAP_MK and MIM_L_MK, and compares it by its
area and perimeter (mimcap_derivations.lvs, custom_classes.lvs), which
`foundry_lvs_test_gf180mcuD` holds on a capacitor that Ledare draws, its `mim`
fixture, with the marker and without it (signoff.md, "The devices that Ledare
draws are held to each PDK's rules of device recognition ..."); Magic reads the
layer into none of its own (`templayer nolayer CAP_LENGTH`), so Ledare's own LVS
is as it was. The package's own deck checks MIMTM.12: a top plate with no whole
edge on the marker. *Rejected:* the strip along a side of the plate's length
(the manual's words can be read so, but the generators, on the same axes, draw
it across the width, and the pinned LVS deck can't tell the two apart); the
marker over the whole plate (the package's reading allows it, but it says
nothing of which side is the length); a check of Ledare's that reads the circuit
for the length's side (no deck of the pinned PDK reads the side, and
`passives_test` holds that Ledare draws it there).

**A MIM top plate must not straddle the layers its descriptor names, whatever
their net: their shapes are disjoint from it, or enclose it.**
`CapacitorLayout.no_straddle` names sky130A's nwell, diff, tap, poly, li, m1 and
m2. This is capm.10 by the decks' reading one metal up, accepted by the user on
2026-11-02: `libs.tech/klayout/drc/sky130A.lydrc` codes
`capm.and(X).edges.not(capm.edges)`. No edge of X may lie under capm; coincident
edges and abutment are allowed, with no margin. A shape wholly inside the plate
violates the rule. This is the decks' reading, including met2 below the met3
bottom plate, not SkyWater's N/A figure. GF180MCU's option-B manual has no
counterpart; its MIMTM.10 concerns vias from below, so its list stays empty.

The crate `spacing`'s `plate_obstacles` projects each top plate onto those
layers as keep-outs, without drawing metal or joining nets. Only the projections
apply on every net: a bottom plate's `space_nm` keeps unrelated metal away, and
its own net may join it. The authored lowering proves separation or enclosure of
the whole plate. `finish` checks explicit drawing and placed children. PDKs
without restricted layers skip this added work. *Rejected:* treating X wholly
inside capm as allowed (inverts the deck's rule); a capm.10 spacing margin (the
edge expression permits abutment); a fix in rc_lowpass alone (other routes could
run under plates); detours chosen by the authored lowering (its topology is the
author's).

**MIM capacitors keep the foundry's fill out from under them.** GF180MCU's
DCF.1a asks for diffusion (the dummy COMP of fill) in every gap of 20 µm or more
between COMP, except under NDMY; the pinned deck checks the cell's extent less a
10 µm border (dummy_comp.rb), so it finds such a gap in a cell without diffusion
that is 40 µm or more across. A capacitor has no diffusion under it, so one of
40 × 40 µm, alone in a cell, failed DRC. `LayoutRules.fill_exclusion` names the
layer that keeps fill out (NDMY; SKY130 has none), and `passives.capacitor`
covers the bottom plate with it, and `passives.capacitor_unit` a unit's (G16),
so that the capacitor's surroundings are the same wherever it is placed, and
`finish` checks that it does (see "A block states where the foundry's fill is
kept out, ..."). NDMY shapes must be 20 µm apart or merged (DE.4), the layer's
space, which a row of cells keeps between blocks. Where the descriptor caps the
area of one merged fill exclusion (`LayoutRules.fill_exclusion_limit`, the
rule's name and its limit in nm², as `SharedPlateLimit` is: gf180mcuD's DE.3,
15,000 µm²; SKY130 has none), `finish` takes every shape of `fill_exclusion` in
the finished cell where it stands — the units' own, the statements' boxes, and
placed blocks' and subcells' at any depth — merges them as `shared_plates`
merges bottom plates (shapes that overlap, abut or meet at a corner alone,
matching GF180MCU's pinned `dummy_exclude.rb` as held by
`third_party/drc/gf180mcuD/deck_test.py::test_de3_corner_touching`), and refuses
each piece whose union area (holes excluded) exceeds the limit
(`layout/finish/fill_exclusion.rs`, `oversized`, step `fill_exclusion_limit`),
skipping the hierarchy walk where nothing draws `fill_exclusion`. Each refusal
names the piece's layer and box, its merged area against the limit and rule, the
drawing's own statements whose boxes are in the piece (and the cell's own where
unstated shapes of the cell's own reach beyond them), and each placed cell's
shapes by its path; a cell drawn elsewhere has no shapes to read, so its
exclusion is left to DRC at sign-off. The rows' placement
(`rows/native/fill.rs`, `check_fill_exclusion_limit`) also refuses an
`exclude_fill` group early at initial placement (skipped during lowering's gap
replay) whenever a sound lower bound on its merged fill exclusion already
exceeds the limit — naming the statement via `FillGroup.source` — before
lowering runs: for blocks-only groups, any bridge cluster formed by
`placed::cell_rules::bridges` (unioned with connected fill-exclusion shapes)
within a maximal contiguous run of non-transistor rows joined only by pinned
gaps (including every single row of cells, whose cells' relative x-positions
never change in lowering); and for groups naming passive rows (or legacy passive
devices), the bounding box of their contributors within each maximal contiguous
run of non-transistor rows whose consecutive gaps are either pinned or outside
every `Rows.beyond` bound (unioned with connected fill-exclusion shapes of
contributing cells), since lowering cannot shrink those gaps via gap trading
(`row_gaps::floor`) and never shrinks non-transistor rows. Cross-row cell merges
across free gaps, spans across tradable `Rows.beyond` or transistor-intervening
gaps, gaps widened past the limit by lowering, and ungrouped exclusions remain
`finish`'s job. *Rejected:* leaving out the deck's dummy rules, as the density
rules are (a chip's fill would then put dummy diffusion under capacitors,
depending on what is around them); NDMY only over capacitors large enough to
fail alone (in a block, a smaller one can be part of an empty 20 µm square);
leaving DE.3 to DRC alone (too late once a layout or a parent's bridging
statement has grown past 15,000 µm², and DRC reports no statement names or cell
paths); leaving guaranteed DE.3 violations to `finish` alone (after a row of
cells' `exclude_fill` pulls its cells closer, lowering either wastes solver time
or fails with a misleading pin-alignment conflict before `finish` runs);
refusing DE.3 at `exclude_fill`'s call before placement (Stick's front end and
procedural `--plan` lack drawn cells/PDK data, and blocks-only statements draw
no bridge where cells remain ≥ `space` apart); falling back to unwaived spacing
in `waiver_holds` when a bridge would exceed DE.3 (silently turns `exclude_fill`
into a no-op instead of refusing an impossible merge); special-casing
`exclude_fill` provenance in lowering's conflict formatter (many other placement
factors — cell widths, `abut`, metal/cut rules — shift rows' pins alike, and
early DE.3 refusal already catches the impossible-merge case); stating the limit
only on `Layer` without its rule name (loses the rule name in refusals and
breaks symmetry with `SharedPlateLimit`).

**A layout's merged bottom plates hold no more top plate than its PDK's rule
allows, which `finish` measures as the PDK's deck does.** Where the descriptor
caps the top plate over one merged bottom plate (`CapacitorLayout.shared_plate`,
the rule's name and its limit in nm²: gf180mcuD's MIMTM.11, at MIMTM.8b's 10,000
µm² of FuseTop on one merged Metal4), `finish` takes the bottom plate's metal of
the whole layout, the cell's own shapes and its placed cells' at any depth where
they stand, merges it, and refuses each piece whose top plate passes the limit
(layout/finish/shared_plates.rs, the step `shared_plates`, which runs where a
descriptor states a limit). The refusal names the piece's layer and box, its top
plate's area, the limit with its rule, and each instance's coverage of the
piece, the cell's own too, which may overlap another's, so that a reader finds
the blocks and capacitors that the piece joins; where one instance's coverage
alone passes the limit, it asks for that top plate smaller or its bottom plate
split, as keeping plates apart can't help. It measures as the PDK's mim_b.rb
does: Metal4, drawn and dummy (46/0 and 46/4), merged; each polygon of it that
touches FuseTop; and of each, FuseTop merged and cut to the polygon
(`fusetop.and(polygon).area`), refused past 10,000 µm² (`> 10_000`), the limit
itself allowed, as the deck's own fixture of MIMTM.11 holds. A probe of the deck
through the DRC package's runner, on GDS written for it, flat and in placed
cells (ten cases, a scratch script's on main `06d6f9063`, 2026-12-02), found
MIMTM.11 on two 6,000 µm² top plates whose Metal4 overlapped, abutted, met at a
corner alone, as KLayout merges a layer, or was joined by a strap of drawn or
dummy Metal4; and none where it stood 1.2 µm apart, at 10,000 µm² exactly, where
45 µm of each 60 µm wide FuseTop stood over the joined Metal4 (9,000 µm² of
12,000), or where two FuseTops overlapped by half (9,000 µm² merged). So
`finish` joins shapes that overlap, abut or meet at a corner, counts each top
plate's part over a piece alone, and counts overlapping top plates once, and
shared_plates_tests.rs holds each of those cases. A layout's fill, drawn after
`finish`, joins no piece and adds none to one: the generator keeps its squares
its space from every drawn metal (on GF180MCU's Metal4 1.2 µm) and out of every
MIM capacitor (the fill exclusion over its bottom plate, "MIM capacitors keep
the foundry's fill out from under them."), and the extraction refuses a square
that touches a conductor, so the drawn metal's pieces are the deck's. Its cost:
it first scans the cell's own shapes and the shape lists of each placed tree's
cells, untransformed, for the top plate's layer, which a parent of resistors
alone pays too; where that scan finds no top plate, it skips the transformed
walk of the placed hierarchy and the measure. Else it walks the hierarchy once,
keeping the plates' two layers, sorts the bottom plate's shapes and pairs those
whose spans meet across x; a review's probe measured 16,384 isolated plates at
about 0.25 s. SKY130's rules cap no merged bottom plate (its capm.12 caps each
top plate alone, and capm.2b spaces two plates apart), so sky130A's descriptor
states no limit and nothing is measured there. passives_check_test's
`test_a_parents_metal_joins_placed_bottom_plates_within_their_cap` joins two
placed capacitors' plates on m4 through both blocks, from pins inside them; from
pins at their edges, outside them; and from those pins across a wide resistor's
block between them, through its interior beyond its fill's ring, at the height
that the parent states for its pin of vss, which the test holds: of 75 µm
capacitors, 11,250 µm² on one plate, `finish` refuses each join, where main drew
the last two and DRC failed them on MIMTM.11; of 70 µm capacitors, 9,800 µm², it
draws each, and the layout passes DRC and LVS; on sky130A the join of two 25 µm
capacitors, 1,250 µm², past the 900 µm² that capm.12 allows one top plate, draws
and passes both. *Rejected:* the hold that this replaced, a parent's metal on
the plate's layer, within a block that draws a capacitor beyond its fill's ring,
only on the block's own shapes and pins (`fill_exclusion::over_reserved`'s
`plates`, proposals/done/fill_under_parents.md's steps 2 and 3): it refused
joins within the limit, as `two_rc`, `rc_and_r` and `crossed`, whose tracks ran
on m5 on gf180mcuD for it, and passed joins past it through pins at a block's
edge, within the ring, or across another block between two, which only DRC then
found; the lowering's reservation of the plate's metal restored (it held every
parent's metal off the plates whatever they held together, and a reservation
can't see the plates that a join reaches); leaving the cap to DRC alone (a
layout that `finish` drew failed sign-off, its report marking the merged Metal4
without the blocks that it joins); a figure of Ledare's for the limit (the
descriptor holds the rule's own); the measure on every PDK's capacitors (SKY130
has no such rule).

**Blocks with passives put their pins on columns over the cell's height.** A
diagram's pin column reaches from the cell's bottom edge to its top,
`column(net, to = ["top", "bottom"], pin = True)`, as the passives fixture's
`diode.stk` draws its terminals', and the diagram joins each terminal to it. A
capacitor's metals are those a parent's wires use (`m3` and `m4` on SKY130, `m4`
and `m5` on GF180MCU), so a parent that joins the pins across a block with a
capacitor must pass beside its plates, keeping the plates' space. *Rejected:*
pins only beside the capacitor, where those metals are free (a parent could
reach them only there, and the rule would be the block's alone).

**Capacitor arrays place their units one at a time.** A row of capacitor units
draws one of a capacitor's multipliers on a bottom plate of its own at each
place of its pattern (`passives.capacitor_unit`; docs/layout.md, "Rows of
capacitor units"), where a row of a capacitor draws them side by side on one: a
common-centroid array spreads each capacitor's units over the array, among other
capacitors' units. Each unit counts as one of the device's multipliers, which
`finish` checks, and LVS merges the parallel units into the schematic's `m`. A
wire on a bottom plate must be as wide as the via pads on it: a wider pad is a
notch in the plate, which GF180MCU's MIMTM.1 and SKY130's capm.11 measure as
other metal near the plate (a check with a narrower wire failed both).
*Rejected:* neighbouring units of a capacitor on a shared bottom plate (they
would differ from the others in their surroundings, and in a common-centroid
array few units of a capacitor are neighbours); a device per unit in the
schematic (the schematic would follow the layout, and simulate more devices).

**Blocks without transistors tie their substrate with a tap.** Magic names the
substrate of a cell without taps after a point in it (e.g. `w_n337_240#`), a
node inside the extracted subcircuit, which floats. In the capacitor array, the
top plate's capacitance to the substrate then reached the bottom plates through
it: the LSB was 2.4 % heavier than its share, the DNL 0.08 to 0.10 LSB instead
of 0.005, and the gain looked like 1. A tap row on a ground port that no
transistor has as its bulk is a substrate tie, a p-tap (rows.md, "Taps are
rows."), which names the substrate after its net, and the array has a ground
port for it, `vss`, which no device of the schematic uses; LVS matches it as a
pin. *Rejected:* leaving the substrate floating; tying it to ground in
testbenches (it is a node inside the subcircuit).

**A block states where the foundry's fill is kept out, by the passive rows (and
placed blocks) whose area is fill-sensitive, with why; `finish` draws the PDK's
fill exclusions over their bounding box as drawn, refuses any statement area
overlapping or touching another statement's or an unnamed placed block's
exclusion, and holds them, with the diffusion fill's over every MIM's bottom
plate, to those places alone (G16).** `exclude_fill(row, ..., why = ...)`, a
diagram's or a script's statement, names passive rows and rows of cells, each
row once over the layout's calls; the messages carry passive row names beside
placed-block members (`FillGroup.rows`, `FillExclusion.rows`, and the drawing's
record, replay, expansion text, and layout view). A capacitor's rows of units
may stand in several statements — so an array past GF180MCU's DE.3 area limit
can split its exclusions while keeping DE.4's 20 µm between groups — or some in
none, each unit keeping its own exclusion; a statement that names any passive
row draws one bounding box over its named passive rows' drawn bounds (the shapes
owned by those rows) and any named placed blocks' stated areas, so members near
each other whose exclusions DE.4 would merge are stated together. A passive row
that no statement names is covered as before, as a rail between two rows of a
capacitor is. A block that a parent places is filled on its own and states its
own areas ("A block carries its own fill, ..."); a parent names blocks alone
only to merge their areas where the PDK asks areas nearer each other than its
exclusion's space to merge (DE.4's 20 µm), as the DAC comparator's arrays on
gf180mcuD: the statement draws the bounding box of each cluster of their areas,
an area or a cluster joining another where its box stands nearer the other's
than the space, transitively (`fill_exclusion::bridges`), as two boxes, or a box
and an area, so near would break the rule between them, over the gaps between
them and the strips between their areas and their edges, no wider than their
fill's least ring, the least of every filled layer's, as no block leaves a layer
open, where their own fill doesn't stand, and nothing where no two are that
near; `finish` refuses one that reaches further
(`fill_exclusion::reaching_fill`). Not one box over every member: one far from
the others would stretch it over what stands between, another block's exclusion
among it, which the box then stands too near (Sol's review of Commit 25a95b335:
areas at 0 to 5, 10 to 15 and 75 to 80 um, another block's NDMY at 40 to 45 um 5
um above them). `finish` refuses any statement whose drawn area (box or bridge)
overlaps or touches an exclusion that another statement states — including the
units' exclusions of a passive row that another statement names — or one that a
placed block or flattened subcell states which the statement doesn't name,
naming both and composing each shape's recorded `Shape.scope` with its placement
path (`fill_exclusion::overlapping`); it reads the areas as drawn, so it holds
regardless of row order, a row of placed blocks between two passive rows, or
frames side by side, whose rows' placement refuses a statement whose members
stand in two frames before it draws ("Frames side by side keep each
`exclude_fill`'s members in one frame, ..."). Where another statement's passive
row stands between a statement's first and last named passive rows in one
frame's stack, the host (and Stick's front end) refuses it early at the
statement before drawing; mixed placed-block and passive spans (whose box may
clear an intervening row horizontally) and statements of placed blocks alone
(which draw bridges that may leave an intervening row untouched) are left to
`finish` to judge from the drawn areas. `finish` also checks the exclusion's
space on every shape of it that the cell and the blocks that it places draw, its
placed blocks', the statements' boxes and its own devices', so that no break of
DE.4 among them is drawn without a refusal, before the block's DRC, its
backstop, would find it: merged and netless as the decks read the layer, they
keep the space, measured as the deck measures it, Euclidean, notches within one
piece included: two shapes facing across a gap under the space that the layer
doesn't cover (`Rect::facing_gap`) and corners under it (the crate `cornered`),
`finish`'s own notch checks of a net, read on the layer
(`fill_exclusion::crowded`), naming the statement whose box is one of the two or
the instance whose marker it is. It doesn't read a block drawn elsewhere, an
external GDS, whose shapes `Cell.flat` doesn't give: its markers are left to the
block's DRC at sign-off, which runs DE.4 on the written GDS, the external cell's
geometry in it. Such a block states no area, so no statement draws a box over
it, and the rows' placement refuses one, so it waives no space beside it. The
placement waives the space only where it shows that the layer keeps it, else
keeping the whole space (routing.md, "At a seam between two cells, ..."). A
statement whose box would stand near an unstated MIM capacitor's exclusion names
that row too, as layout/fill's fixture of a MIM capacitor 1.2 um over a resistor
(testdata/capacitor_over.txtpb; stated in fill_exclusion_test.py's
`test_passive_rows`) states both rows. The descriptor names the layers:
`fill_exclusion`, NDMY, the dummy COMP's exclusion, and
`stated_fill_exclusions`, the others that cover the stated areas alone: on
GF180MCU PMNDMY, 152/5, "Dummy Poly & Metal Exclude Mark"
(06_Drawn_layer10.csv), which drm_13.rst's items c and e use for dummy poly2 and
dummy metal; on SKY130 SkyWater's waffle drops of diffusion, poly and every
metal (cfom 22:24, cp1m 33:24, cmm1 to cmm5's), which x.15a's exception allows
in the die and its Magic fill style reads as obstructions. A stated area gets
them all, as section 13's tables ask NDMY in "critical High frequency/RF circuit
areas" and PMNDMY in "critical analog/RF areas", and 7.7's note 2 asks the
customer to "mark out areas of circuit which are sensitive to parasitic
capacitance"; a MIM's bottom plate gets NDMY alone, as DM.8 keeps dummy metal 6
µm from its FuseTop and DPF.11 dummy poly2 29.7 µm from NDMY. No SkyWater rule
asks for an exclusion, so drawing the waffle drops is Ledare's reading, which
the descriptor's words name on the sign-off's Spec line
(`stated_fill_exclusions_reading`). Nothing is stated by default, not every
matched group's devices: DE.1 asks for the exclusions "only if necessary (for
example for certain critical RF circuit area where RF coupling is critical)", as
dummy COMP around devices "maintains the better Ioff performance", and 10.8 for
"minimal use of NDMY layer in active transistor areas"; a statement's reason is
that necessity. `finish` checks the cell's own shapes, whoever drew them: NDMY
covers every bottom plate and stated area, the others every stated area, and
none anything else, so that a marker drawn with `add` fails; a placed block was
checked when it finished. It is Ledare's check, as it reads the statement: the
DRC package found no rule that asks for NDMY over a MIM (its own_rules.md, "MIM
fill exclusion reading"). A statement is the layout's, as `single_cuts` and
`abut` are, not the schematic's: no simulation, extraction or LVS reads the
markers (Magic reads PMNDMY and, with the repository's patch, the waffle drops
as fill blocks, which it extracts nothing from), so it doesn't enter the
module's name, and a variant's layout states its own. The block's own fill keeps
out of the areas, so it meets DCF.11a and DPF.18. The cost is shapes alone,
inside each cell's box. *Rejected:* a schematic intent (no circuit changes, yet
every user's module name would; and a large area without diffusion is a fact of
the layout); rectangles, as `exclude_fill` took before (an area that a sweep's
sizes move away from its devices, which says nothing of what is sensitive);
every matched group by default (DE.1 and 10.8); transistors by name (10.8; a
block that needs it states the block that holds them) and nets (a net's metal
spans the cell); a member of a drawing without the rest (its heads and markers
are the drawing's); PMNDMY over a MIM (DM.8 and DPF.11 keep that fill off
already, and DE.1 asks for none not needed); a parent's exclusion over its
blocks' whole boxes, as the DAC comparator stated before its blocks carried fill
(it covers their own fill, against DCF.11a and DPF.18); no exclusion on SKY130
(its fill style's own blocks, datatype 98, are a tool's convention, which the
PDK's KLayout density deck counts as metal); a check action with a sign-off line
(the check reads nothing but the cell and its statements, and fails as the rows'
techniques do); holding fill statements apart by their rows' order alone (a row
of cells between two passive rows, and frames side by side, have areas that the
order doesn't show, and blocks' bridges may leave a row between them untouched);
splitting a capacitor's exclusion inside `finish` (the 20 µm between pieces
changes placement and routing, which are already done by then); the space
between the pieces that don't merge alone, of the placed blocks' markers and the
boxes (it missed a notch within one piece, as the deck fixture's U whose mouth
is 19.995 um, and a box near the cell's own MIM's NDMY, Sol's re-check of commit
25a95b335); the deck's own DE.4, run on the drawn layer (a KLayout run in every
`finish`, where `finish`'s notch checks measure as it does); an external block's
NDMY read from its GDS in `finish` (gdstk reads a file, so a temporary one in
every generator's `finish`, and its polygons need cutting into rectangles, for
blocks that none of today's places; DRC at sign-off reads it already).

**Frames side by side keep each `exclude_fill`'s members in one frame, and the
other frames' fill exclusions their space from the boxes that its statement
draws there: a box over one row's cells moves with that row, and a group's areas
in two rows or more are a band across, which they keep their space from whatever
the rows' heights.** Cells side by side in a row, and rows of one frame stacked,
waive the space between two markers of one group where the box that the
statement then draws keeps its space from every other marker ("A block states
where the foundry's fill is kept out, ..."; routing.md, "At a seam between two
cells, ..."). Across frames, what box a statement draws turns on the gaps
between the frames and the heights of their rows, which a lowering moves: a gap
that its routing widens parts a box that the placement drew, a row that it moves
up beside another's forms or grows one that the placement never saw, and a
statement that names a passive row draws one box over all its members, whatever
stands between (draw/finishing_checks.rs, `excluded_areas`). The placement, its
replay where the lowering put the frames, and the lowering's solve each read the
frames' pairs (rows/facing.rs, `facing`), and `finish` draws the box; rules that
hold whatever the gaps and heights keep the four agreed:

- **A statement's members stand in one frame.** The rows' placement refuses one
  whose rows of cells' instances or passive rows stand in two frames or more
  (rows/native/frames.rs, `one_frame_each`), for a script and a diagram alike,
  before it places a row: no box joins two frames, and one statement for each
  frame draws what one over both would where they don't join.
- **A box over one row's cells moves with that row.** A row's cells stand at one
  place among each other wherever the row moves, so the box that a group's
  statement draws over its areas in one row is a shape of the frame, owned by
  the row (`held_bridges`; placed.proto's `Frame.bridges`), which the other
  frames' fill exclusions keep their space from as from any of its shapes.
- **A group's areas in two rows or more are a band.** The box over them grows up
  and down as the lowering moves their rows apart, and its clusters may part,
  but a frame's rows stand at one place across, so the other frames' fill
  exclusions keep the fill exclusion's space across from the span of every area
  of the group in the frame, whatever their heights (`facing_bands`, pairs kept
  apart across alone, `Facing::across`), which every box drawn there lies
  within.

This is the decision taken once and carried: no group bridges across frames, as
frames already keep passive rows' fill exclusions apart whatever `exclude_fill`
names them, and the stacking waives no group across a row of cells, whose gaps a
lowering moves (routing.md, "A passive row keeps what it keeps from a neighbour
from every row below and above it ..."). On gf180mcuD a band keeps another
frame's NDMY 20 µm from its span across, at any height (DE.4); sky130A has no
fill exclusion. One test fixture held statements' members in two frames:
capacitor_units_test's fill_exclusion_rows_test, two statements each of a
passive row of each frame, whose boxes crossed the gap, which `finish` refused
for their overlap and the rows' placement now refuses at the script's
`place_rows`, before it places a row. No layout or other fixture holds one, or
one group's cells in two rows of a frame beside another frame: frames side by
side placed no row of cells before step 7 of proposals/done/frame_fill.md, and
its fixtures state no `exclude_fill`. What it doesn't hold: the box over a
statement's passive rows in one frame, which frames side by side didn't hold
before step 7 either, `finish` measures. *Rejected:* the cells' waiver across
frames with its check of the box, run where the placement stands a frame (step 7
as first built: the review of #302 found a frame's grouped markers 14 µm from
another's whose box came 1 µm from a third frame's marker, which `finish`
refuses), and with a fall back to the whole space (its re-review: placed again
where it stood, a pinned gap read the waiver and asked 14 µm, and the lowering
held the box that a narrower gap drew, which a widened one had parted, while
nothing held one that a moved row formed); the waiver decided by the placement
and carried, a group decided to bridge kept within the bridging distance and its
box clear of the others (a bridged group would cap the gap that the routing
widens, and its box, whose edges move with every frame of its areas, has no form
among the lowering's pairs, each of one frame's shape and another's); the areas
that a box spans carried, its members and bounds derived from the solve's
offsets in one model for the lowering and the replay (a disjunction over every
member and side of every box in the solve, for a case that no layout has); a
group's statement in two frames of cells alone, its areas kept apart across the
frames (a group's shapes held the fill exclusion's space across frames, but a
statement that names a passive row draws one box over them all, which the third
review found covering a middle frame's exclusion, and a statement for each frame
draws the same); a box over two rows held by the row of its area furthest right
(it grows as the lowering raises another of its rows, which the third review
found 10.3 µm from another frame's marker once the lowering raised a row 10 µm);
a box over two rows whose top and bottom follow its lowest and highest areas'
rows (its clusters part as the rows move apart, so the replay, which reads them
again where the rows stand, holds less than the lowering held, which a pinned
gap refuses).

**A diode is drawn as the PDK's own generators draw it, with what each LVS takes
it by: its diffusion under the class's marker, and a tap of the other implant
beside it, on the net of the substrate or the well.** `passives.diode` draws the
diffusion at the device's width and length, the junction's area, exactly under
the marker (GF180MCU's DIODE_MK, SKY130's areaid.diode), which Magic and the
PDK's KLayout LVS both take a diode by, so that each extracts the circuit's
class at its area; the contacts and the metal up to `m1`, the diffusion's
terminal; and the tap below, its rail the other terminal, at the generators'
space (GF's PCells' 0.48 µm, SKY130's diff/tap.3), the two implants meeting
halfway, as SKY130's n/psd.7 keeps each 0.13 µm from the other's diffusion.
Where a PDK's KLayout LVS takes the anode from more, the descriptor says so
(`DiodeLayout`): GF180MCU's N+ diode and its tap in LVPWELL, its p-well, which
its deck takes the anode from (diode_extraction.lvs), as its truth table's
N+/LVPWELL row asks, though its PCell draws LVPWELL only in a deep n-well (the
DRC package's upstream finding gf180-nd2ps-pcell-without-lvpwell); SKY130's N+
diode in a ring of tap, as its Magic generator draws it, its deck taking the
anode from the ring's hole (sky130.lvs), the ring contacted on its lower side
alone, so that a wire leaves the diffusion upward. `foundry_lvs_test` holds each
class to both LVS, and to neither without its marker. *Rejected:* the marker
over the tap too, as GF's N+ PCell draws it (Magic's area is the marked
diffusion's, so a marker past it measures nothing more, and SKY130's marks the
diffusion alone); a ring on every PDK (GF's deck needs none, and its PCells draw
a strip); a diode drawn without the marker, as antenna.rst's AntennaDiode, which
neither LVS extracts and so no circuit could name. A row of a diode draws this
drawing among native rows (routing.md, "A row of a diode is drawn as
`passives::diode` draws one, ...").

## Hierarchy and pins

**A layout is a cell per module: flat, except for the blocks it instantiates.**
A layout is one cell named after its schematic module, `inverter_<hash>`, which
is also the name of the LVS reference subcircuit, so a layout can't be checked
against the wrong schematic. Everything a layout generator draws is in it; the
blocks it places, in a row of cells or by a fixture's `Cell.place`, are
references to their cells. The GDS hierarchy is then the circuit's: netgen pairs
each cell with the subcircuit of the same name and compares it on its own, then
the cells above it with it as a black box, so an error is reported in the block
it is in, and a block used many times is drawn once. Magic's DRC (`drc listall`)
lists the errors inside subcells too. Tests check on both PDKs that LVS of two
instances of a cell matches, and fails for a wrong connection between them, and
that DRC finds an error inside a cell that is used twice. A subcell of the
block's stick diagram is no module, and no cell of the GDS: its placer flattens
it (see "A layout flattens each subcell of its stick diagram as `finish`'s last
step, ..."). *Rejected:* flattening everything (LVS errors would no longer say
which block they are in, and an array's cell would be repeated); cells for
primitives (they aren't modules, so their names wouldn't pair them with
subcircuits).

**A layout holds each subcell of its stick diagram placed through `finish`'s
checks, transparent, and checks the block as one; a subcell's own drawing is
checked as a cut of the block.** The placer's drawing (`draw --subcells`,
`--subcell-cells`) places the cell that a subcell's drawing drew, marked a
subcell (`Cell.subcell`), where its row of cells puts it, and again where a
lowering widens the rows. Every reader of the cell takes it by the rule that the
rows' placement reads (routing.md, "A row of cells places the schematic's
instances ..."): its shapes are on the block's nets, under the block's names,
the blocks that it places stand at their own paths, and its pins are claims on
its placer, no block's pins (draw/finishing_cells.rs). `finish` counts the
devices and instances that its part owns as drawn and placed, as its own drawing
drew and checked them, and refuses an instance that the cell places too. The
checks that read shapes wherever they stand see through the cut: shorts, opens,
floating pieces and notches, strict, as nothing joins the block's nets after it;
the fill's checks of placed blocks, a shape over a block's fill on a layer that
no parent routes on, the blocks' overlaps, and an area that reaches a block's
fill, on the cell assembled with its subcells, their shapes and the blocks that
they place at the composed transforms; the areas of `exclude_fill`, which takes
a subcell as a member, its areas those of the blocks that it places; the dummy
switches; the intervening rows' channels; the taps near a marked diffusion;
plates, abutment's crowding, and the metal that `spaced`, `same_metal` and
cleared rows read. The checks of the cell's own native rows stay local, as they
leave out a passive row: dummies, shared diffusion, butting, latch-up marks and
rings, and the rows that the intervening rows' check names
(draw/finishing_techniques.rs's `row_of`). The subcell's own drawing checks its
rows. G13's finishing widens and pads the cell's own metal, by the geometry
assembled with the subcell, and pads an end of a subcell's or placed block's cut
only where the cell's own unscoped metal draws that end (routing.md, "G13
finishes metal ..."), by none of its statements at a subcell's cut, which the
subcell's own answer for. A subcell's own drawing (`draw --part`) is of the
block's whole circuit, masked by its part, and its cell is named
`<block>/<def>`. Its ports are the part's, the nets that cross its cut; it draws
and places what the part owns alone, and refuses a device or an instance that it
doesn't. Its lowering's request carries only the part's ports, with the block's
netlist and intents whole for the pairs' checks. Of a port's net in pieces, it
finds no open where each piece overlaps a pin of that net on its own layer
(`connectivity.check`'s `exports`), as its placer joins them; shorts and
floating pieces stay checked. No layout's file holds a subcell's own drawing or
its cell, which is marked a subcell as its drawing makes it (`Cell.subcell`,
`Geometry.subcell` in its Library): the drawing program refuses to write either
(draw/finishing_files.rs), `gds.write` a subcell's cell, alone or placed, and a
golden drawing a cell that places one, which no finished cell does, as `finish`
flattens it last (next entry). The build writes them as intermediate files
alone, a subcell's drawing step its cells' Library and its Drawing
(draw/finishing_files.rs, into its level's `cells` and `drawings` directories;
routing.md, "A diagram's subcells are drawn by chains of their own, ..."), of
which its placer's steps read the cells and the `_stick` group shows both: never
a GDS, a netlist or a circuit. **A subcell is never exported as a block:** no
target gives its cells to another block or outside its placer's layout target
(no `name_<pdk>_gds`, no LedareCellsInfo), and nothing checks or golden-tests it
apart, as its placer's flattened cell is what its checks, golden and parents
read; a part of a block that others are to place is a block of its own, a child.
*Rejected:* a subcell skipped by the fill's checks (the blocks that it places
would hide from the checks that their own fill needs); its native rows checked
again by the placer (its own drawing checked them, and the placer's rows don't
hold its devices); a subcell's drawing held to the block's edges and its opens
(its pins stand at no edge, and its placer joins its pieces); the block's ports
as a subcell's lowering's exports (a net inside the block that crosses the cut
is one that the subcell pins); the root's opens relaxed alike (nothing joins
them after it).

**A layout flattens each subcell of its stick diagram as `finish`'s last step,
after its checks and before `freeze`, so that its block is one cell; each record
that the flatten moves carries the drawing that made it, its scope, and every
reader of a statement or a record of a drawing takes it by that scope, never by
where it stands or how it is named.** Once the checks pass with the subcell
placed (the previous entry), the flatten (layout/subcells.py) moves its shapes
into the cell where it stood them, each marked with its scope (`Shape.scope`:
the subcell's path, or its path and that of a subcell that it flattened in turn;
"" for the cell's own), and the blocks that it places; their nets and paths are
already the block's. Its pins, image top to bottom and abutting edges, claims on
its placer, are dropped. Its dummies are the cell's: each joins the cell's dummy
of the same key, its fingers added, as one drawing's rows gather theirs
(rows/native/transistor_rows.rs, `gathered`), at any depth, as each level
flattens the one below; one of a key that the cell has none of is renamed after
the cell's own against the whole module. The key is the dummy's MOSFET but its
fingers (subcells.py, `_key`, protobuf's writing of it): its four nets, its cell
(the model), its class, its polarity, its finger's width and length, and its
multiplier, which the rows' `gathered` doesn't compare as they make every dummy
of multiplier 1. So the cell reports one dummy a key, which the fingers'
recognition (fingers.rs) needs to tell their fingers apart, and which the
matching test, the tap distance, the tap contacts, LVS's reference and the
extraction's names read alike; the five-bit current DAC's specimen of a script's
array of subcells, each slice's row with its end dummies, drew six on vss of one
size, whose fingers the recognition couldn't tell apart, so that none of those
checks could measure it. The recognition of a cell that records no finger tells
the dummies of one set of nets apart by size, and candidates that remain of two
polarities, dummies or devices, by the implant that covers the channel whole,
the other overlapping none of it (fingers.rs, `polarity`): an NMOS's channel is
under `nplus`, a PMOS's under `pplus`, as both PDKs' descriptors name them; a
sliver or a part of one, as a tap's implant reaching over a channel's edge, says
nothing. So an NMOS and a PMOS dummy of one size on the same nets, `vss` all
four, which stay two, rightly, as their keys differ, are each found, and the tap
distance and the tap contacts measure such a cell. The polarity only narrows
candidates of two: a channel of one candidate is that one's under either
implant, which DRC and LVS judge, and one under neither implant or both,
parallel devices of one polarity, size and nets, which LVS merges, and dummies
none of which is the channel's size, which the polarity would otherwise take it
for, stay refused. A cell that records its fingers gives a dummy's no name, and
its recognition finds the dummy by those and by its class's markers too
(signoff.md, "A cell's transistor fingers are recognised from its shapes, ...").
*Rejected:* the n-well that a finger stands in or out of (a parent may draw a
block's well, so that the block's own drawing would read its PMOS as an NMOS,
and a channel out of every well drawn says nothing; the implant is drawn by the
drawing that draws the channel, and says each polarity where it is drawn). Its
records of geometry, G13's findings and outcomes and the end pads' outcomes,
move where it stood them, an outcome marked with its scope and with its line's
direction, one outcome an end, a cut's on a metal along a direction: the cell's,
where its finishing judged the end again where its metal lands on the subcell's
cut. Its statements of matched enclosures, the block's parameters', which each
drawing states, are the cell's once. The rest of what it recorded and stated
stays in its frame, a scope (`Geometry.subcells`: its path, where it stood, its
box): its transistor rows, tap rows and guard rings, its statements of the rows'
least figures and gaps alike, and its statements of single cuts, end pads, least
widths and unrelated conductors, with the cuts that its statements' vias drew
and that its routing's vias drew alone, under their own names, and the cuts that
its rows drew alone by their size (`sized_cuts`, signoff.md, "The redundant cuts
hold every connection to two cuts ..."); and the scopes that it holds compose
with it, so that each level flattens the one below. A statement covers what its
own drawing drew alone: the cell's covers the cell's shapes of the scope "", a
subcell's its own, so that a via's name means nothing across scopes and no name
is made up. The cell's finishing, which pads an end of a subcell's or placed
block's cut only where the cell's own unscoped metal draws that end (routing.md,
"G13 finishes metal ..."), covers none of the subcell's cuts by its statements,
in its end pads, its fills and its findings alike (`relaxed_pads::covers`), by
the scope that each shape of a subcell carries through it as its flatten will
mark it, explains at a block's cut only the landing that its own metal draws
alone, and says apart, member by member, a subcell's pad that its mirror image
or its fill's partner, the cell's own, keeps out; its check of spaces leaves the
pairs within a subcell to the subcell's drawing, which judged them by its own
statements, as it leaves a block's. A cut is one drawing's: `finish` refuses one
that two drawings draw at one place on one layer, the cell's and a subcell's or
two subcells', before G13's finishing reads the cuts. The checks read each scope
as a cell of its own: the guard rings and the well bias its rings, named
`<path>/<ring>`; the source taps its rows drawn again in its frame from its own
shapes, as the cell's from the cell's own, a finger's run of diffusion its own
drawing's in its cell (`fingers`), and the taps of its scope, the nearest tap
the whole cell's; the redundant cuts and the end pads each cut by its scope's
statements and named cuts, the sign-off report giving each stated cut, each end
at it among the assembled metal and each end's outcome its drawing and
direction, a padless one only where the assembled metal still reads its end,
drawn by no drawing outside the one that judged it, a block that a subcell
placed within the subcell's, as its scope records (`SubcellScope.instances`), so
that a DMF.5 marker is explained only with evidence of each end at its cut
(signoff.md, "G13's check reads the finished cell ..."); the stated tables its
statements by its path, and a least-width line by the statements of each drawing
that drew it, stated only where each states it, the report giving each drawing's
unstated line too, a placed block's in its parent's frame as well, so that a
DFM.2 marker is waived only where each drawing whose line meets it states one
there; and matching its allowance, reported with its path, as covering what it
drew alone. The cell's lowering reads the cell's own statements alone, and keeps
its routing off a subcell's matched gates whatever the subcell allows. A subcell
turned a quarter is flattened as any other: its shapes, its records' places and
directions, and its scope's frame turn with it, so each check reads it where its
placement puts it, as it reads a turned child block (`cut_turned`). Its MIM
capacitors and resistors do too: a subcell's own drawing records each that it
draws, whatever its turn, once for each turn and mirror that its units stand at,
with the top plates of a capacitor's units at each (`Cell.turned`), and the
flatten composes each record with the subcell's placement, its plates where it
stood them, keeping every one in a placer that is a subcell itself, whose own
placer composes it again, and in the block's cell those that stand turned a
quarter, which LVS's reference and the extraction read ("A cell records each MIM
capacitor and resistor that it turns a quarter, ..."; `cut_turned_passives`, a
capacitor turned 90 in a subcell turned 270 standing upright); and it unites the
plates of the records of one device, turn and mirror, the placer's own and each
subcell's, as a capacitor drawn in part stands in several drawings (routing.md,
"A subcell's part is a cut of its block's circuit, ...", its bullet "A capacitor
drawn in part"). So an upright unit of a subcell placed a quarter turned stands
a quarter turned in the block's record, two quarters make a half, and of a
square capacitor in four tiles at the four turns the block records the plates at
a quarter and three quarters, each turn's once. What the subcells drew of each
device is the cell's (the drawing's `drawn`, draw/draw_state.rs), which the
golden tests hash with the cells: a device whole, all of it, and a MIM capacitor
that a subcell draws in part, the units that its part counts, which `finish`
held the subcell's record of its plates to.

`finish` counts a MIM capacitor's units by the top plates among each drawing's
own shapes, never by its rows' patterns or its plan (draw/finishing_units.rs): a
plate of a capacitor layout's layer, of a net, over one bottom plate's net, by
its layers, its plates' nets in order and its width and length in its
capacitor's own frame, its sides swapped where the drawing's rows turn it a
quarter, as the recognition of the passives' units finds one once it has undone
the turn that the cell records (signoff/passive_units.rs), so that a capacitor 5
µm by 8 µm and one 8 µm by 5 µm on one net are two; the capacitors that a plate
can't tell apart so counted together and held to their counts' sum. Each
distinct plate counts once, by its layer and rectangle, taken by the first pool
that it matches under any of the PDK's pairs of plate and bottom layers and by
no pair that matches none, so a copy of a plate stands for no missing one and a
route under a plate claims nothing; a rectangle that two pools match, and a
counted plate that overlaps or touches along an edge another plate or any other
shape on its layer, matched or not, one plate that two shapes would count twice
or that a bridge between two plates makes of another size, as the recognition
reads each rectangle as a plate, are refused. The recognition reads a plate
under every pair of layers that the PDK declares and refuses a pair under which
it is no capacitor's, so `finish` and the recognition agree only where a PDK
declares one bottom layer for each plate layer, as both shipped PDKs do. A
subcell's own drawing holds each such set to its part's count, none for a set
that its part doesn't name, so a plate of a capacitor outside its part is
refused where it is drawn, not by its placer a level late, and writes its count
of each in its cell (`Geometry.units`), its own shapes' and those that its
callees' cells record; a placer reads each subcell's record, which names a set
of capacitors that a plate can't tell apart whole, once, of a count more than
none, holds it to the subcell's part's count, refusing a difference by the
placement's name, and only then adds it to its own; and the block holds its sum
to the multipliers. The drawing's tally of what it drew (the golden drawing's
`devices`) takes each capacitor's count from those plates, a set of several
dealt by their counts in the checked plan, never from its rows' patterns or its
subcells' parts, so a tally that disagrees with the shapes reaches no golden. So
a drawing with a plate left out of its shapes is refused at its own `finish`,
whatever its pattern and its plan say, and a subcell whose record is other than
its part where it is placed, as a placer is given a subcell's part and its cells
and nothing else ("A child's layout never depends on its parent."). A block's
cell records none, as nothing places it as a subcell, so that no reader of a
block's cells reruns for the record. *Rejected:* crediting a subcell with its
part's count, as `finish` credited it with a whole device (a subcell that draws
other than its plan would pass wherever the plan sums right); counting a
drawing's units by its rows' patterns (a plate left out of the shapes would pass
wherever the pattern is right); a placer counting its subcells' cells' plates
itself (each level would count every plate below it again, where the record is
the count that the subcell's own `finish` held); the turned record keeping a
device once, at its first turn (a subcell's units of a square capacitor at two
turns would all stand at the first once placed); and a subcell's record keeping
only quarter turns (a placement may yet turn an upright plate a quarter, which a
record that left it out couldn't say). *Rejected:* the placement kept to the GDS
writer (some fifteen readers of the cells, each silent where it missed one); the
subcell inlined at `finish`'s start (an ownership filter in each check, G13
finishing the subcell's metal, cuts and gates again, and its records overwritten
by the cell's); its statements merged into the cell's (each would cover the
other's cuts on its nets, its allowance would be reported for the cell's
routing, and a via's name would mean two vias); ownership inferred from geometry
or names, a scope's box or a name made up for a cut (a parent's strap or tap
within the box, a name spelled like a made-up one, or a line both drew, would
take the other drawing's statement); its rows' records merged into the cell's
(they would be drawn again in the wrong frame, and the source taps would find
its fingers in the cell's rows); a cut that two drawings draw kept with both
owners (one physical cut, which `_relax`'s records, the end pads' outcomes, the
redundant cuts' count of a via's cuts and the DMF.5 reader each key by where it
stands: each would have to resolve two owners by geometry, and the two drawings'
outcomes of one end could disagree); each subcell's dummies kept as its own,
renamed, as they were (dummies alike on the same nets, which nothing tells
apart, as the record names none, and LVS merges anyway); the recognition taking
a finger of identical dummies as any of them (it would count each dummy's
fingers wrong, and the dummies' check of counts would need a rule of its own for
them).

**Blocks' layouts are made from the parameters their schematic was made from.**
A block remembers the generator and parameters that made it (`Block.origin`, not
part of the circuit and its hash) and the blocks placed in it
(`Block.instance`). A layout places the cell that X1's own layout drew from
those parameters (see "A placed block's cell is the one that its own layout
drew, ..."), so the sizes of the blocks inside a block are written once, in the
schematic, as the sizes of devices are. Which layout draws a child is its
target's, the one whose tests check the cell: a block with more than one layout,
or one at other parameters, is a variant. So a parent with a layout names only
children with layouts, whose cells their own tests check; its parameters fail to
build, naming a child without one and both fixes (blocks.md, "A block is its
schematic, bench and spec, ..."). *Rejected:* passing the parameters to the
layout again (written twice, and computed parameters computed twice); a registry
from schematic to layout generators (filled by importing, and one layout per
block); the child's layout generator passed to the parent's layout, as it was
(the parent's code would import the child's layout, which a child drawn by a
chain of build actions, as a stick diagram, has none of, and the parent would
draw the child again; see the next entry).

**A placed block's cell is the one that its own layout drew, given to the parent
as data, never drawn in the parent's process.** A parent's layout is given the
cells of the blocks that it places (the drawing program's `--child-cells`, and
in a drawer's process a `ChildCells` of ledare/layout/child_cells.py): each
child's Library, with the schematic generator and the parameters that its layout
drew it from, by which a test's fixture finds an instance's cell to place by
`Cell.place` (`ChildCells.cell`); where none is given at the instance's
parameters, it fails, naming the instance, the block and the fix. A row of cells
(routing.md, "A row of cells places the schematic's instances ...") finds each
instance's cell by its module's name instead, the Library's `top` (the crate
`child_cells`' `Children::of_module`), as the rows' placement finds it in its
request: a stick diagram's parent, whose draw step reads its schematic from the
circuit, has no generator and no parameters to find a cell by, and the module
names the cell, as it names the subcircuit that LVS pairs it with; its
children's cells are given by their module alone (`ChildCell.of_library`), a
`--child-cells` each, with the child's target, which an error names, and its
blocks are its circuit's, each instance's its module's closure at any depth
(`Block.of_package`), by which the layout reads the nets of a placed cell and of
the cells placed in it (draw/draw_inputs.rs). Only the modules that the rows of
cells place are looked up and checked, by the layout and by the rows' placement
alike (rows/messages.rs, `cells_of`): two different Libraries of one are refused
when a row places it, naming both sources in the layout, as a layout holds one
cell of a name ("A module has one layout within a hierarchy."), and a Library of
a module that no row places, once or twice, is never looked up nor held to
another: the drawing decodes every Library given where it reads it, and checks
it there for a subcell's cell alone (below), the lookup and the check of two
waiting for a row to place the module. So the request that the layout sends, of
the Libraries of the modules that its rows place, and `place_rows`', of every
child's, place the rows byte for byte alike, as the draw step's check of the two
needs; no block's layout is a Python parent since the last was ported to a
diagram (proposals/done/stick_hierarchy.md, step 9). A parent's layout code
imports no child's layout module. The build gives a parent's layout action the
cells that its children's own layout actions drew (`--child-cells`), and a
diagram's parent's rows' step and drawing (routing.md, "A block's stick diagram
is drawn by a chain of build actions, ..."): a block's `name_<pdk>_gds`, which
is what its package gives others of its layout and fails to build for a block
that no other may use, returns its cells too (`LedareCellsInfo`); its
`name_cells`, which every block has, gathers them on each of its processes, none
without a layout; and the parent's `name` depends on its children's
`name_cells`, so that its LedareBlockInfo gives them, by the child's field
(`children`, `cells`), to its layout action and its variants'. A dependency
between targets builds nothing: only an action that reads the cells builds the
child's layout. In a parent's own checks, every cell of another block's code is
one that a block's own tests check, of a module at a child's parameters, whose
`name_<pdk>_gds` those tests check: the children test holds the schematic's
modules to the children's parameters (schematics.md, "A parent names its
children's targets, ..."), and the matching test fails for a cell placed that no
block's own test checks (signoff.md, "A cell placed that another block's code
made ..."). Only tools and tests need cells that no target draws: a sweep of the
parent varies a child's fields, and a test draws a block at other sizes
(`buffer_layout_test`). They are no block code, so they draw the children first,
in their process, with the children's own layout generators, and give the parent
their cells as data, as the build does (`child_cells.drawn`): a sweep and a
golden test that draws a layout in its process (`layout_golden_test`) are given
the layouts of the children that the block's target declares, by their fields,
and theirs in turn (`--child-layout`), and draw each block that a layout places
with its child's target's layout, at the parameters that the schematic gave it:
a child drawn from its stick diagram by the framework's steps, run in the tool's
process, as its own actions run them (routing.md, "A tool that draws a diagram
block at parameters that no target declares runs the same steps in its process,
..."). Which layout draws a child is its target's, so they don't take any layout
of a block that the parent depends on: two such layouts lay out one schematic
generator where a block has a variant with another layout, as the low-offset OTA
is the OTA's; where two children's targets do, the child whose field holds the
block's parameters draws it. A parent's matching action reads which cells
blocks' own tests check as data too: the tested indices of its children's
targets, at any depth, which name the cells that their layout actions drew,
which its layout action placed, by their fingerprints (signoff.md, "A matching
report knows which cells blocks' own tests check from a tested index of each
target, ..."), never drawing a child again. So a child's lowering solves once,
in its own action, however many ancestors place it; drawn in each ancestor's
matching action, as it was at first, a diagram child's solve ran once more for
each. On 2026-11-18, it cut the DAC comparator's layout action from 3.9 s to 0.6
s on gf180mcuD, and 1.4 s to 0.3 s on sky130A, as the action no longer drew the
StrongARM's cell, its lowering's solves included, nor the arrays'; and its
cells, GDS, Drawing and netlists stayed byte for byte the same. *Rejected:* the
parent's process drawing each child with the child's layout generator, as it did
(every layout action of a parent drew its children again, their routing's solves
included, and a grandparent its children's children too, once per ancestor; and
a child drawn by a chain of build actions, as a stick diagram is, or a parent
whose layout runs sandboxed with nothing but Ledare, has no generator to call);
reading the child's GDS (its shapes have no nets, which every shape of Ledare's
cells has); depending on the children's `name_<pdk>_layout` targets (private to
their packages, and a block that no other may use would give its layout all the
same); depending on the children's `name_<pdk>_gds` targets directly (a child
without a layout, or without one of the parent's processes, has none, and
Bazel's "no such target" came before the parameters' reason, so every block has
a `name_cells` that gathers them, empty without a layout); carrying a block's
cells in its own LedareBlockInfo (its `name` would depend on its own layout,
which depends on its `name`); for a row of cells, finding a cell by the
generator and the parameters, as `ChildCells.cell` does (a diagram parent's
blocks have none); refusing two Libraries of one module when they are given,
rather than when a row of cells looks one up (a parent's children given at two
sets of parameters that make one module, as buffer_layout_test gives a second
stage at the first's widths with a well tap, would be refused before its layout
ran, where `finish`'s check of the hierarchy refuses the cells that it placed,
as that test pins; and `place_rows`, given every child's, would refuse what the
layout, given those that its rows place, places).

A child's Library that holds a subcell's cell is refused where it is read
(`children_of`, the drawing program's and its Python reference's alike): a
child's own layout flattens its subcells, so that only a corrupted file holds
one, and the layout would take the cell for a subcell of its own (the finish's
flattening, draw/finishing_cells.rs), naming its nets as its placer's.
*Rejected:* refusing only a flagged top (a flagged cell within would be left to
the rows and the drawing).

**A layout generator caches a cell by its parameters and the `Pdk` object that
drew it, not the PDK's name, so that a copy of a descriptor is a PDK of its
own.** `pdk.load` gives one object a name, so a process draws a block's cell
once per PDK. A test or a probe that copies a descriptor with another figure, as
Ledare's fixtures draw sky130A at 15 um (rows.md, "A fixture of Ledare's whose
subject isn't the tap distance draws sky130A at Magic's 15 um, ..."), draws with
the copy's rules, and a tool that draws a parent with it draws the children that
it places with it (`child_cells.drawn`). Keyed by the name, a parent drawn with
a copy placed the cells that an earlier draw with the descriptor had cached,
either way round: commit 4f51b3de7's test of the buffer at 6 um passed a stage
that the rows refuse there, which drawn by itself failed. The key is the
object's identity, as a `Pdk` compares and hashes by its descriptor, a message,
which hashes not at all; the entry keeps the `Pdk`, so that its identity isn't
another's. It costs a draw per copy alone: no action makes one, and the Miller
OTA's passive-corner sweep makes one a run. Schematic generators still cache by
the name, so a copy must leave what a circuit reads as it is: the grid and the
device, resistor and capacitor classes, their sizes, models and nominal supply.
A copy that changes the sign-off answers, as Ledare's fixtures' tap distance, or
the simulation's sections, as the passive-corner sweep's, leaves them; one that
changes them gets the descriptor's circuits under the copy's name. *Rejected:*
the name (a copy shared the descriptor's cells); the descriptor's serialized
bytes (equal copies would share, but every look up of a child would serialize
the descriptor, where identity is what `pdk.load` already gives); a `Pdk` that
compares and hashes by identity (every comparison of two PDKs would change for
the cache's sake).

**A module has one layout within a hierarchy.** A GDS has one cell per name, so
two different cells of one module can't both be in it. A block may offer
layout-only parameters, and independent hierarchies may choose different layouts
of the same circuit. `finish` checks its whole hierarchy with `Cell.cells`,
whose fingerprints include descendants, and reports a name conflict as a
`LayoutError` before checking connections. Equal cells (including parameters
written differently, such as `um: 0.84` and `nm: 840`, that make the same
circuit and layout) are one cell in the library; the parent's equal direct
children share a cell object too. Equal means the same shapes, placements, pins
and dummies, and the same of what a parent reads of a placed cell: the edges
where it abuts, and its fill's setting, whether it is drawn top to bottom
(`Cell.fingerprint`). Two cells that differ only there would otherwise be one,
the first placed, and the parent would fill, reserve or abut by its settings for
both. The other records that a parent reads of a placed cell (the cut checks',
the rows' and the sign-off's statements, and its shapes' provenance) are a known
gap, left out for now: they name the routing's vias, whose names a lowering's
renaming changes, so a finished cell's records would hash differently under
renaming until the vias' names are resolved to their cuts before hashing.
Finishing a parent changes only its own placements, leaving frozen child cells
and the layout generators' caches alone.

This replaces the process-wide `_block_cells` registry: sweep workers can check
several variants, and a previous layout, successful or failed, must not
constrain a later independent hierarchy. Tests check both PDKs, independent
variants with their generator caches retained, direct and nested conflicts at
`finish`, and a valid hierarchy after a failed one. *Rejected:* keeping a
process-wide registry (the result depends on which variant ran first); clearing
it per top-level call (nested calls and cached cells still need a hierarchy
check); a worker process per variant (unnecessary isolation, a spawned process's
start for every variant, and no help to callers outside sweeps); naming cells
after their layout as well (they would no longer pair with subcircuits by name).

**Cells drawn elsewhere are cells too, but no generator places one yet.** A cell
in `cell.proto` is either geometry or `ExternalGds`: a GDS file's contents, the
cell in it, named after the module so that LVS pairs it with its subcircuit, and
its pins, which are all a parent needs to connect to it. It is for blocks drawn
by hand or by another tool, as a module of cards is for extracted netlists, held
to the strict grammar that the netlister writes by (netlists_and_simulation.md).
The GDS writer writes such a cell as it holds, with its subcells, and refuses
names that clash with other cells ("Cells drawn elsewhere are read and written
on gds/, ..."); `finish` checks a parent's connections to its pins. Block code
can't read files, so a block can't provide its GDS yet (see "More for blocks of
blocks" under Deferred, below). *Rejected:* reading a GDS into geometry (its
shapes have no nets, which every shape of Ledare's cells has); leaving it out of
the format until a block needs one (it is small and tested, and the format's
readers already handle both kinds).

**Pins are the ports of a block's cell, on its edges' reach.** A pin is a
rectangle of a port's net on a conductor; the cell's pins are what a block
placing it connects to, by net (`Instance.pins("y")`), without knowing how it is
drawn inside. A stick diagram's pin is the thing, or the piece of it, that its
`pin` makes one, of either direction, on any metal: a horizontal `m2` wire (the
current mirror's `iout`, the mirror bank's `outa` and `outb`), a wire or column
that its `to` runs on to an edge, or the whole of a column with `pin = True`,
such as a strap from the bottom edge to the top (layout.md, "Pins"; routing.md,
"A column's `pin` says which of its metal is the pin: ..."). A stick diagram's
parent joins its row of cells' pins with its own routing: a wire on a pin's
layer continuing it from outside the cell, or a via that lands on it from a
metal of `m1` to `m5` over the cell, whose pad the pin holds (routing.md, "A
wire or a strap lands on a row of cells' pins as on a passive row's ..." and "A
block whose pins a parent lands on draws its pin columns a via's pad wide,
..."). (The rows engine put every port's pin on an `m3` column over the cell's
height.) `finish` checks that every pin is on its net's metal: its net's shapes
on its layer cover it, one or several, as a stick diagram's tap rail exported to
both edges is one pin over its pieces to the edges and the rows' rail between
(routing.md, "A tap rail's `pin = True` with both edges in its `to` is one pin
..."). *Rejected:* pins at points (a parent's wire must then go to that point,
around whatever is in the way); a general router for blocks of blocks (not
needed by side-by-side blocks, and hard to keep predictable); a pin within one
shape (a pin over a rail and the wires that take it on would need a shape drawn
again over them, metal that merges with theirs).

**Blocks side by side are as close as the rules between their shapes allow.** A
row of cells places them from left to right, their bottoms level, each as near
the blocks before it as the PDK's spacing rules between their shapes allow (on
one layer, and between layers, such as n-well to diffusion;
`spacing::clearance`), where a stick diagram's parent places its children
(routing.md, "A row of cells places the schematic's instances as the cells that
their blocks' own layouts drew, ..."), as `Layout.side_by_side` placed them
until no parent in Python placed blocks and it was deleted
(proposals/done/stick_hierarchy.md, step 9). Placed so, until its port (step 7),
the buffer's inverters, whose `vss` rails reach their cells' sides at one
height, stood as close as those rails' `m1` spacing allowed (0.14 µm on SKY130,
0.255 µm on GF180MCU), where its glayout layout had a fixed 4 µm gap; in its row
of cells, which keeps between two cells' shapes the largest space that any rule
asks between their layers (routing.md, "At a seam between two cells, ..."), they
stand 0.28 and 0.30 µm apart (blocks/buffer/README.md). The space between two
shapes on one layer is the layer's, or more next to wide metal (`wide_width_nm`
and `wide_space_nm` of a `Layer`: SKY130's met1.3b, met2.3b, met3.3d and
met4.5b, GF180MCU's M1.2b to M4.2b and MT.2b), or a capacitor's `space_nm` next
to its bottom plate, the plate merged as the DRC decks measure it: every shape
of a piece of metal that holds a shape under a top plate keeps it, a strip that
joins the plate beyond the top plate's edge too (routing.md, "At a seam between
two cells, ..."). *Rejected:* a gap chosen by the block (a guess, wider than the
rules need on one PDK and maybe too narrow on another); cells that abut and
share their wells (their rows would have to be drawn to fit together, which a
cell that states `abut` does: "A cell states that it abuts its neighbours,
..."); keep-outs around capacitors carried in the cell's data (a new kind of
shape, where the rules already say it from the shapes).

**Where a parent joins a port belongs to the layout's physical interface, not
the schematic.** Schematic `Port.edge` (`edge = ...` in `.schi`/`.schi.star`,
field 4 / `"edge"` now reserved on `ledare.Port`, and `Circuit.edges` /
`PortEdge`, field 3 / `"edges"` now reserved on `ledare.lowering.Circuit`) is
retired. Edge reach and mating side are layout guarantees declared in the
layout's `interface(...)` (`reaches(...)`, `continuable(...)`) rather than
schematic port metadata, so a schematic stays pure circuit topology and intent
while layouts express physical access and abutment contracts directly.
*Rejected:* keeping `Port.edge` on schematic ports alongside physical-interface
guarantees (duplicates side declarations across schematic and layout and forces
unrelated schematic hashes to depend on floorplan edge choices).

**`finish` checks authored interface guarantees and abutment margins from the
drawn cell.** The legacy `finish` checks `unreached` and `misplaced` (and
`Fact::Block` in `finish_order.rs`) and `pinning::misplaced` are retired along
with schematic `Port.edge` and `EdgePin`/`pins_at`. Authored physical interfaces
check `reaches(...)`, `continuable(...)`, and `line_at(...)` in exact quarter-nm
directly on the finished cell geometry, and abutment checks verify edge margins
against offered mating ends (on checked blocks) or routed meeting wires.
(`pinning::unreached` remains an internal test helper for lowering test cases.)

## Composition

**A child's layout never depends on its parent: its pins and landmarks are fixed
and stated, and the parent adapts locally.** Blocks compose as a designer
composes them by hand. A block's layout puts its pins where its own layout's
choices put them before any parent exists; where the parent that it is drawn for
needs conductors or landmarks at given places, the block's parameters use
ordinary length fields and formulas passed to `line_at(...)` (as StrongARM's
`input_offset` does for the DAC under it; legacy `ledare.EdgePin`, `pins_at`,
`PinPosition`, and `strongarm.proto` tag 13 / `pins` are retired and reserved).
An arrangement for another consumer is a variant of the block, which states the
parameters that the consumer needs in its `parameters` (decisions.md, "A block
at other sizes, or for another use, is a variant of it"), made only when a real
consumer needs one, and in another package only if the block exposes them
(schematics.md, "A variant states its parameters as what differs from its
block's, ..."). The lowering holds each `line_at(...)` via a `BoundLine`
constraint in the block's own solve (available in both top-level and private
subcell drawings), and post-lowering verification checks each `line_at(...)` in
exact quarter-nm on the drawn cell. The parent places the children, the cells
that their own layouts drew, which it is given as data ("A placed block's cell
is the one that its own layout drew, ..."), moving and mirroring them, so that
their pins meet, by abutment where they line up, or draws a short route of its
own where they don't; it solves only its own routing, with the children fixed,
as the DAC and the comparator compose (blocks/dac_comparator). *Rejected:*
solving across the hierarchy, the parent choosing where a child's pins go and
the child laid out for it (a cell would no longer be drawn once from its own
parameters, its own tests wouldn't check the cell that a parent places, and a
solve over a whole hierarchy grows with it); a special `ledare.EdgePin`
parameter type coupled to schematic `Port.edge` (replaced by ordinary length
parameters and `line_at(...)`); a place for every port of every block (most
blocks have one consumer, whose parent can place them as they are).

**A cell states that it abuts its neighbours, and then keeps a margin from those
edges.** Two cells placed edge to edge keep the rules' spacing across the edge
only if each keeps a margin from it, but for the shapes that are to meet the
neighbour's. So `abut(...)`, a diagram's or a script's statement, the sides
named (none is refused: a side keeps its margins only where the routing places
that edge, so a default of all four would refuse shapes at edges that no arrow
reaches), states that the cell abuts its neighbours there: every shape keeps its
margin from those edges (the crate `margins`), half its layer's spacing, or, for
a shape that needs more space around it (wide metal, a MIM capacitor's bottom
plate: the crate `spacing`'s `obstacles_of`), what it needs less the half that a
neighbour's narrow shape keeps. Exempt are the wires that the routing ends at
that edge and exports (a wire exported as a port's pin, a strap) or that take a
rail on to it, and offered mating ends on checked physical interfaces, whose
extent along the edge an allowed shape covers: a wire at the edge that is no pin
meets nothing. The lowering keeps the margins where it places the edges that its
boundaries reach, and `finish` checks them from the drawn cell
(draw/finishing_techniques.rs's `abutment`), and records the sides in the cell
(`Geometry.abutting`), so that a parent that places it reads from the child's
library, as it reads its pins, which edges it may place a neighbour against,
rather than from the child's generator, which a cell drawn from a stick diagram
doesn't have. A cell's `abut` is its author's promise of that edge, as this
entry defines it: its shapes keep their margins from the edge but the metal that
it exports there, so that the rows' placement stands two cells that both abut at
facing edges edge to edge where the metal that each exports there touches the
other's, only of one parent net, and every other two of their shapes stand the
seam's space apart, but two both within their edges, which their margins hold
unless either asks more than its layer's ordinary space, keeping no rule between
their touching metal, side by side and, across a gap pinned at 0, one above the
other (routing.md, "Two cells of a row of cells stand edge to edge where both
abut there, ..."); where two cells' exported metal meets at the seam, it must be
of one parent net and aligned, which the rows' placement checks before it abuts
them and `finish`'s checks of shorts, opens and notches hold of the composed
cell. Rules between two layers are left to DRC: half of each layer's own spacing
covers an n-well against diffusion on both PDKs. The rule holds only for cells
that state it: measured on every block's default layout (31 on the two PDKs; the
table is in commit f9dbcd439's description), every one has shapes within the
margins of all four edges, and keeping them everywhere would make the cells a
median 11 % larger, up to 187 % where GF180MCU's NDMY keeps 10 um from each
edge, put four past their specs' area limits and change every golden, for
parents that place cells by the clearance between their actual shapes, as a row
of cells does, and gain nothing from it. *Rejected:* enforcing it everywhere
(above); half the layer's spacing for every shape (wide metal facing a
neighbour's narrow shape, or a bottom plate, would be too near it); a boundary
stored in each cell, wider than its shapes (a parent would place by a box that
nothing drew, and a side without a rail or a pin would have nothing to meet);
margins from the rows' own placement (the edge is where the routing ends, which
only the lowering knows); exempting markers whose shapes merge with a
neighbour's, such as NDMY (no cell that abuts draws one yet).

**Supplies compose by rails and straps, by a convention of each PDK.** A cell's
supplies reach its neighbours as its signals do, at its edges, so that a parent
joins them without routing over the cell: a tap row's `m1` rail, drawn on to the
cell's left and right edges, continues into the rail of a neighbour that abuts
it at the same height, and a strap, an `m3` column from the cell's bottom edge
to its top, exported whole as one pin, lets a parent's horizontal grid land on
it at any height, with a via.

|  | Rails | Straps | A parent's grid |
| -- | -- | -- | -- |
| Layer | `m1`, horizontal, a tap row's rail | `m3`, vertical, from edge to edge | `m4`, horizontal, landing on straps with `via3` |
| sky130A | 0.32 um tall, the tap's rail | 0.30 um wide, at a pitch of 0.60 um | 0.30 um wide, clear of the MIM capacitors' plates, `m3` and `m4` |
| gf180mcuD | 0.38 um tall | 0.28 um wide, at a pitch of 0.56 um | 0.28 um wide, clear of the plates, `m4` and `m5` |

Abutting neighbours' rails meet at the same height, which the parent's placement
gives them; a strap's place along the edge, like a pin's, is stated where a
parent's grid must line up with it. The parent's grid uses `m4` over a child,
clear of the capacitors' plates ("Pins are the ports of a block's cell, on its
edges' reach"). A stick diagram takes a rail on to the edge with its `to` and
exports it with its `pin`, and a strap by a column beside it with `pin = True`
([stick_format.md, Edges and pins](../../stick_format.md#edges-and-pins)).
*Rejected:* supplies as signal pins over the cell's height (a parent's wire then
runs over the cell, and every block's supply columns cost a column each); a ring
around each cell (a parent can abut two rings only by doubling them, and a
picture doesn't draw one); straps on `m2` or `m4` (`m2` carries the pictures'
tracks across every column, and `m4` is the parent's).

**A block carries its own fill, its PDK's generator's, and marks over its box
that keep a parent's fill and a chip's off it; a parent routes over a block on
`m1` to `m5`, where the block's fill gives way to its metal.** The generator is
the fill tool's configuration (`FillConfig` in
`ledare/toolbox/fill/config.proto`, authored as `<pdk>_fill.txtpb`, compiled to
binary, and exposed through `PdkInfo.fill.config`; GF180MCU's KLayout scripts or
SkyWater's Magic fill style as Ledare runs it, with generator file paths
relative to `PDK_ROOT` and empty, absolute, or `..` paths refused), while the
fill policy (`layers`, `marks`, `mirrored`, `reading`) stays in the descriptor
(`Verification.fill`, whose generator fields step 4.3b of
proposals/done/pdk_packages.md removed, `KlayoutFill` and `MagicFill` the fill
configuration's own messages since). The fill tool fills the block's cell in an
action after the layout's (ledare/toolbox/fill/fill.rs, mirrored.rs for a
mirrored block), so that its extraction, its specs and its checks include its
fill, which proposals/done/signoff.md had left to the chip, and a chip's fill
can't come between its wires once delivered. While the generator runs, a ring
inside the box keeps the block's fill as far from whatever stands outside as the
generator keeps its fill from anything a block draws (`FillLayer.edge_nm`: on
GF180MCU 4 µm for dummy COMP, DCF.6b; 29.7 µm for dummy poly2, DPF.11; 6 µm for
dummy metal, DM.8; on SKY130 5 nm, which the style grows by its pass's space),
so that the block needs nothing of its neighbours. Once filled, the box gets the
PDK's marks (`Fill.marks`): SkyWater's seven waffle drops, which x.15a allows in
the die; GF180MCU's `Metal1_BLK` to `MetalT_BLK` and `PR_bndry`, its EDA marks,
and `COMP_BLK` 22:5 and `Poly2_BLK` 30:5 for its diffusion and poly fill, which
its manual doesn't define and which a parent's fill strips from its blocks, and
an integrator's from the top. A parent fills its blocks first, bottom up, then
its own area around them, and each placement of a block then gives way to the
metal that its placers draw over it, in a fill cell of its own where it does ("A
placed block's fill gives way to the metal that its placers draw over it, ..."
and "What the fill writes is one hierarchy of fill cells, ..."), so a parent
routes over a block on the metals that blocks route on (`LayoutRules.metals`,
`m1` to `m5` on both PDKs) and states nothing for it: its drawing is the
statement, and its sign-off table lists the squares that each placement gave up
("A layout's fill action writes what it removed of each placement's fill, ...").
A parent's shape over a block's fill on another layer that the PDK fills, its
diffusion, its poly, and sky130A's li, beyond the ring and the block's own
shapes and pins, and two blocks whose boxes overlap, are errors of the parent's
`finish` naming both (`fill_exclusion::over_reserved`, given the metals that it
doesn't hold); on `m1` to `m5` a short with the block's own shapes is the
connection check's, and a space to them DRC's, and the lowering keeps the
routing its space from a cell's own shapes there (routing.md, "A row of cells'
cells' own shapes on `m1` to `m5` are objects of their layer and their net,
..."), as proposals/done/fill_under_parents.md's step 2 brought in. No metal is
held off a block's MIM capacitors either: where a PDK's rules cap the top plate
over one merged bottom plate, `finish` measures every join of capacitors' bottom
plates, through a block or around it, as the PDK's deck measures it ("A layout's
merged bottom plates hold no more top plate than its PDK's rule allows, ..."),
so the passives fixture's `two_rc`, `rc_and_r` and `crossed` run their ports'
tracks over `rc` on m4 on both PDKs. Every block has its fill on every layer
that the PDK fills, in its own GDS and in every placement, and its marks over
its box, but the marks that a parent's fill strips (`FillMark.stripped`,
GF180MCU's `COMP_BLK` and `Poly2_BLK`), which only the top's fill cell keeps;
and it states nothing for its parents. Step 3 took away the statement, a stick
diagram's or a procedural layout's, by which a block left a layer open, with no
squares and no mark there, and the rule that a block leaves open only what every
block that it places leaves open too (`fill_exclusion::open_over_blocks`); the
inverter, which left `m3` and `m4` open for the buffer, gained its marks there.
Where a block declares mirror images, its fill is mirrored across the axis (over
the symmetric band), and across the middle row too where the layout asks for it
(`Fill.mirrored`, `Cell.top_to_bottom`; below): a stick diagram of one frame
with a `mirror_y` without `within`, or a script that states `mirrored_fill`,
which its expansion or its host says (`Expanded.top_to_bottom`) and the drawing
program sets on the cell (draw/applied.rs), so that a block marks its cell alike
whichever draws it. A cell of a layout of several frames lists a strip for each
frame instead, and its fill is mirrored strip by strip, each about its own
frame's axes ("A cell of a layout of several frames lists its frames' strips,
..." below), as the drawing program writes them of what each frame's rows and
statements ask ("The drawing program writes a layout of several frames' strips,
..." below). The generator fills the part that is mirrored with the images of
the rest standing beside it, which may add exclusion but never hide a boundary
that a rule measures from either side (`FillLayer.boundaries`: on GF180MCU the
Nwell, DNWELL, LVPWELL and Dualgate boundaries, DCF.6a to DCF.6d and DPF.6a to
DPF.6d; on SKY130 the style's guard bands around an n-well and a thick-oxide
region): where an image's union with the shapes, or with another image, takes
such a boundary inside it, around which the generator keeps nothing, the fill
blocks the part of that boundary's ring that the generator misses, so a drawing
that is its own image there fills as before
(ledare/toolbox/fill/fill_generators_test.rs,
toolbox/fill/fill_pattern_test.rs). The sky130A fill is the style's coarser
passes, each metal's kept from the metals beside it (`MagicFill` in
`FillConfig`): with every pass its squares filled gaps between wires and moved
the StrongARM's outputs by 28 % and its threshold scan. The PDK's tools are
patched where they misread the marks (pdks_and_tools.md, "Ledare patches a PDK's
fill generator and Magic's reading of its marks, ..."). The program fills as
fill.py, which it replaced, filled, to the byte, and refuses by name what
fill.py read through gdstk and no layout that Ledare draws holds (fill.rs's
opening): a drawn GDS of another unit than 1 nm, a path, an array that gdstk
wrote otherwise, a polygon that gdstk dropped or cut, a placement magnified,
turned otherwise than by 0, 90, 180 or 270 degrees, as Ledare's writer turns one
(gdstk takes another multiple of 90 degrees in radians), or of a fractional
pitch, a cell that places itself, a descriptor whose numbers take the fill past
64 bits (a fill layer's edge that takes a block's box past them, a space whose
negation, which halves into a mirrored fill's gap from the axis and the row, is
past them, or a boundary's measures that take its ring past them), a mirrored
block's boundary shape that isn't rectilinear, whose ring the regions of
rectangles don't take; in a group of a boundary's parts joined at edges or
corners that reaches across the axis or the middle row, a shape that isn't a
rectangle reaching past it, where a polygon of gdstk's union could keep to one
side of it (mirrored.rs's `unsure_about` gives the argument, from Clipper's
contours, that no other shape can), such as two rectangles that meet exactly on
the line, whose refusal says to draw one rectangle across it or two that overlap
past it; a shape whose box ends exactly on a mirrored block's axis or middle
row, where gdstk's builds would image it otherwise, its arm64 wheel fusing what
its Linux wheel computes apart (mirrored.rs's `imaged`, whose argument bounds
every other box's floats within a quarter of a nm); and, as that bound holds
only so far, a layout placed more than 128 deep, or an array placement more than
2^31 units from its first, past which the fill doesn't bound the floating point
by which its mirrored fill chooses the images. *Rejected:* gdstk's readings of
those ported (its paths' outlines, its fracturing, its offsets and its polygons
of a union, for shapes that neither the drawing nor the generators write, and
for the last Clipper's own sweep built into the fill, a C++ build to reproduce
cuts that no layout makes); a refusal that a sample of masks bore out (shapes
touching at a corner, which let through a union that gdstk cut along an edge);
refusing a mirrored block whose well crosses its axis or its middle row without
being its own image there (a block's wells needn't be symmetric, and the PDK's
deck doesn't check DCF.6 or DPF.6, so the refusal would be the only guard);
every boundary's ring blocked, not only what the generator misses (on SKY130 the
style grows a block by its pass's space, 500 nm for diffusion, more than its
guard bands, so a mirrored block's diffusion fill would have lost squares beside
every well whose boundary no image hides); and, each measured in
proposals/done/block_fill.md, leaving the chip's generator no room with an exact
check and a second pass of Ledare's own (off the generator's lattice on
GF180MCU, against DCF.1c, DCF.2a, DCF.3, DPF.1 and DM.10; room across the edge
stayed in 29 of 30 layouts, which a block's own fill can't take); squares across
the edge accepted (a chip's fill in the block, out of its results); pocket marks
only where a chip square could land (one generator's lattice; they cost 78 % of
the blocks' own metal and poly fill); SkyWater's `.be` blockages and `prBndry`
(metblk.1, metblk.2, metblk.6); NDMY and PMNDMY over the whole block (DCF.11a,
DPF.18, DE.1, DE.3); the marks stripped before Ledare's tools, Magic unpatched
(an integrator's stock LVS fails); rings as wide as the generator's space from
metal alone (a neighbour's MIM capacitor or stated area beside the edge, against
DM.8; the wider rings cost the GF blocks 23 % to 38 % of their m3 to m5 fill, a
margin on the blocks that draw such areas 14.7 µm a side where a resistor's
RES_MK keeps dummy poly2 19.7 µm off); a parent's shape over a block's metal
fill refused, a parent routing over a block only on the layers that the block
leaves open (the block had to foresee its parents, leaving a layer open for good
and for every parent, the statement cascading down a hierarchy:
proposals/done/fill_under_parents.md, "Why"); that statement kept beside the
rule that a block's fill gives way (nothing would need it, and the cascade and
the lowering's two readings of a cell would stay:
proposals/done/fill_under_parents.md, "Not chosen"); fill mirrored across the
middle row for every mirrored block (it cost the DAC comparator all its own fill
on gf180mcuD, and the sky130A blocks 20 % to 100 % of their metal fill by
layer); a diagram's cell left unmarked (the mirror bank drawn from its diagram
filled m4 unlike under and over its output crossing, and failed sky130A's
symmetry check, C(outa,vss)/C(outb,vss) 1.047/1.132 fF against a limit of 0.021
on the difference, where marked it reads 1.038/1.038 at no cost in area); the
mark derived in Python from the diagram's text (the expansion reads the symmetry
statements, and the rule would be in two languages).

**A placed block's fill gives way to the metal that its placers draw over it: it
is the fill that the block has in its placer's own layout, less the squares that
the generator leaves out when it sees that metal.** For the placement of a block
at the end of a way down from the layout's top cell, the fill action
(ledare/toolbox/fill/pruned.rs) takes the shapes on the metals that blocks route
on (`LayoutRules.metals`, `m1` to `m5` on both PDKs) that every cell along the
way draws within the block's box, brought into its frame, and gives the
generator, of each metal, the union of those shapes within the box as rectangles
of its runs. Where there are none, the block's fill stays whole. Else, for each
level of the way, from the block's placer up to the top, it runs the generator
on the block's cell with that level's shapes and those of every level below it
beside the cell, as a mirrored block's images are given, and keeps the squares
that are in the fill so far and in the generator's: the fill that the block has
in its placer's own layout, then in its placer's placer's, and so on. So a
square that one level leaves out can't return at the next, where the generator,
with more in view, may place squares that it left out before, as SkyWater's
style placed 14 and 42 squares that the blocks' own fill hadn't in the probe of
proposals/done/fill_under_parents.md. The generator applies its own distances,
on the layers that it reads, so the rule needs no figure of the descriptor's;
the shapes are cut to the box, and what stands outside the box is the ring's
business, as before. A pruning run fills the frame of the block's own run, as a
frame of the generator's fixes its lattice (GF180MCU's `fill_all.rb` takes it
from the top cell's box): the frame is taken from the cell and the block's own
images alone, and the placers' metal and its images, which a mirrored block's
images of a part can take past it, are cut to it (`Run::generated`). The frame
reaches `MARGIN_NM`, 40 µm, past all that the block's own run holds, its box
among it, so what the cut loses stands farther from every square, each inside
the box, than any distance that the generators keep from metal (3 µm at most,
sky130A's); and the runner of a pruning run has the box of its block's own run
(toolbox/fill/fill_tests.rs). The same bound, the widest keepout being
GF180MCU's dummy poly2's 29.7 µm from NDMY (DPF.11), lets a strip's part's run
take only the images, rings and squares beside it that stand within `MARGIN_NM`
of its share, and refuse only the boundaries that do ("A cell of a layout of
several frames lists its frames' strips, ..." below), so a generator with a
wider keepout would need `MARGIN_NM` widened for all of these. A block mirrored
strip by strip keeps each strip run's frame so too: each part's run fills the
box and its images about the strip's lines, `MARGIN_NM` past them (mirrored.rs's
`framed`), which hold every shape, square and image that it gives the generator,
so that the squares beside it, fewer in a pruning run where a square gave way,
never move the frame; a pruning run goes through the same parts, and keeps a
part's squares in pairs (toolbox/fill/pruned_tests.rs,
toolbox/fill/fill_generators_test.rs). Where the frame widened with a part's
image, the review of step 1 found GF180MCU's scripts give a mirrored block other
dummy diffusion, which the fill refused; that specimen now fills
(toolbox/fill/fill_generators_test.rs). Each shape is first its own region
(ledare/toolbox/fill/region_rects.rs's `Shapes::add`): of a rectilinear shape,
what its own vertical edges wind other than zero, each cut to the box's ys, one
left of the box moved to its left side, one right of it left out, the nonzero
rule by which KLayout and Magic read a boundary, so that a boundary traced twice
is solid metal, a contour wound the other way inside one, as a keyhole draws a
hole, leaves the hole open, and the loops of a boundary that crosses itself each
count, whichever way each turns; of a shape with an edge aslant, its own box cut
to the block's, which covers more than the shape, so that the generator keeps
its squares no nearer it; no existing layout draws one on `m1` to `m5` (none of
the 18,533 shapes on them in the 221 layouts' drawn GDS when this came in). Of
each metal, what any shape's region that the levels down to the block's placer
give covers is covered, each region counted once, as the generators take the
union of their shapes, so that no shape cancels another's metal: a boundary of
two squares wound against each other, of no area in all, beside a square of its
own over one of them, is both squares either way round, as through the fill on
both PDKs (ledare/toolbox/fill/fill_generators_test.rs), where summing every
shape's winding had cancelled the square. A shape's region and the union are
each given as runs carried up while they stay the same (`Shapes::union`): at
each y, the maximal runs along x that are covered, each a rectangle from the y
where that run, with the same ends, begins to the y where it ends or changes,
sorted. They depend on what is covered alone, not on how the placers drew it,
which way their shapes turn or where they overlap: the view that a placement's
key holds, which placements with the same metal over them share, each a
rectangle of 4 vertices, with no rounding, no sliver and no limit of a GDS
boundary's 199 vertices; disjoint wires give a rectangle each, however their
ends stagger. A shape's region lies within the stretch of x that its rectangles
span, after the cut to the box, so the shapes fall into clusters whose stretches
meet or overlap, apart from each other by columns that nothing covers, and a
sweep in y does each shape's own region and each cluster's union: a segment tree
over its edges' columns keeps each column's winding, as additions to a range
with the least and the most winding of each node, and at each y the runs are
recomputed only about the columns whose winding changes there and the runs that
touch them, the old and the new runs matched in one pass along x. A cluster's
windings are counts of rectangles, never below zero, so its tree finds its runs
in the order of the runs times the log of its columns, and its sweep's work is
of the order of its edges and of the runs that each y's changes meet, each times
the log of its edges; a shape's own winding may change sign, where its tree can
descend to each of its columns, so its own sweep's work is of the order of its
edges squared at most, each times the log of its edges, of 199 vertices, as
where two combs cross and each tooth of one closes the other's runs and each gap
opens them again. Each shape's own region is kept as its rectangles until the
union, so what the sweep holds is of the order of those rectangles and of the
union's: a shape that crosses itself can give of the order of its edges squared,
552 of two crossed combs of 193 vertices, and metal crossed many ways gives a
rectangle for each piece between its crossings. A y at which many runs change,
as where two banks of wires meet, costs those runs once. On an optimized build,
each shape's region and the union together took: two banks of 32,000 wires half
a pitch apart that meet at one row, 48 ms; 2,000 wires of staggered starts, 0.8
ms; 2,000 combs of 194 vertices with a staircase side, 58 ms; 20,000 of them
apart, 1.34 million rectangles, 583 ms with the process's peak at 205 MiB, the
shapes as given among it; 20,000 over each other, 585 ms at 295 MiB; the
review's 19,999 combs of 198 vertices with a rectangle across them, one cluster,
916 ms at 431 MiB; its 20,000 wide combs staggered in x and y, 973 ms; its
10,000 columns each wound both ways twice with 10,000 strips across, which had
made the tree descend to every column while every shape's winding was summed, 11
ms; and 20,000 staircases of 199 vertices over each other, 464 ms
(toolbox/fill/region_rects_tests.rs's `bench_region_rects`). The review measured
two that go past those figures: 12,000 shapes of two crossed combs each, under a
rectangle across them all, peaked at 963 MiB, and 10,000 columns across 2,000
strips, whose union holds a rectangle for each piece between them, at 616 MiB.
No layout that Ledare draws holds a shape that crosses itself, and no parent
draws millions of crossings over one block; a fill action past its memory fails
and writes no fill. *Rejected:* passing each shape's region into the union
without keeping it, which only such inputs would need. The generators read the
rectangles as the region that they cover, as KLayout's regions and Magic's tile
planes merge what touches on a layer: a parent's U of `m3` over a block gives
the fill that the U drawn in the block as one polygon gives, on both PDKs
(ledare/toolbox/fill/fill_generators_test.rs). A pruning run takes the same
input as the block's own run, its blocks' fill and marks in it, with the shapes
beside it, and the generator runs once for each block and each distinct view of
the metal over it, whatever the placements that share it. Only the fill that the
extraction reads as a conductor is pruned (`FillLayer.extracted_as`: the
metals', and on sky130A `li`'s and poly's); where the generator with the metal
in view gives other fill on another fill layer, the dummy diffusion or
GF180MCU's dummy poly2, the fill action refuses the layout, naming the block,
the layer and the placement (`pruned::kept_whole`): GF180MCU's dummy poly2
stands on its dummy COMP (DPF.1), and its generator keeps the two from a
boundary by different distances, so taking them square by square could leave one
without the other, and held whole they stay in the pairs that the block's own
layout has. GF180MCU's script keeps its dummy poly2 2 µm from metal1 and metal2
(DPF.12, DPF.13), so a parent's `m1` or `m2` near a block's dummy poly2 is
refused; no existing layout draws one there. A mirrored block's placers' metal
is given as its own shapes are, with its images (mirrored.rs), decided on the
region, so that how it is cut into rectangles changes nothing: each part of a
metal's union, its rectangles joined where one's top meets another's bottom
along a stretch, not at a corner alone (`region_rects::parts`), as a boundary's
parts join, is imaged as a whole across the axis where its box reaches right of
it, and across the middle row where the block mirrors across it and the part
reaches above it, and the union and its images go to the generator as their
union's rectangles. The tests are the Python fill's, which image the block's own
shapes (`right_of_axis`, `above_row`): its largest x in µm, the float 0.001
times its x in nm, past 0; and its largest y in µm, the float 0.001 times its y
in nm, times 2000, past twice the middle row's height in nm, in floating point.
A shape of the block's own that isn't placed gets the same floats, of its
database unit of 1 nm, so a placer's part and a block's shape that end alike are
imaged alike. A top exactly on the middle row is above it where the float rounds
up: a part whose top stands exactly on a middle row at 175 nm gives 0.001 × 175
× 2000 = 350.00000000000006, past 350, and is imaged across the row, as a shape
of the block's own there is. In the band that both halves share, and across the
middle row where the block mirrors across it, a square goes with its image, so a
parent that crosses one half takes fill from both; beyond the band, of an
off-centre block, its squares go singly across the axis, each still with its
image across the middle row where the block mirrors across it. The marks stay
whole over the box on every layer, so that a parent's fill and a chip's keep off
it, and the room beside a parent's wire that the removed squares leave stays
empty. Every existing layout's flat polygons stayed the same when the rule came
in (proposals/done/fill_under_parents.md, step 1): no parent draws metal near a
square of its blocks today. *Rejected:* removing the squares within a distance
of the descriptor's from the shapes (it gave the same squares in the probe, but
needs the generator's distances and layers as new figures, which could drift
from it); each placer's polygon clipped to the box with its crossing points
rounded, cut into pieces where it passed a boundary's 199 vertices, and imaged
piece by piece (the review of step 1 found a point that depended on the
polygon's winding, a concave polygon whose two windings gave two keys, slivers
of 84 nm² that the rounded pieces added, a comb clipped to a box of 1 nm whose
rounded contour held 260 vertices, and a mirrored shape whose piece left of the
axis lost its image where the cut fell on it); a rectangle for each polygon's
cell, unmerged (two drawings of one region would give two keys); the union's
maximal horizontal strips, each row cut at every rectangle's y (the review found
2,000 wires with staggered starts gave 2,001,000 rectangles, as each start cut
every run into another row) and a polygon's cells found by testing each cell of
its grid against every edge (2,000 staircases of 192 vertices, each one cell in
the box, took 3.8 s); each polygon's slabs, by the even-odd rule, then their
union (a boundary traced twice, which KLayout and Magic read as solid metal, was
left out, keeping 113 squares over it on GF180MCU and 150 on SKY130 in the
review's specimen, and 2,000 combs whose staircase cut every tooth at each step
made 2.39 million rectangles before their union made 144,000 of them); old and
new runs matched run by run, each against every other (two banks of 32,000 wires
meeting at one row took 233 ms); every shape's winding summed in one sweep, each
turned anticlockwise (a boundary whose loops wind against each other cancelled
another shape's metal, and windings of both signs made the tree descend to every
column, 1.58 s for 20,000 shapes); the frame taken from the placers' metal and
its images too (a part's image widened it, and GF180MCU's scripts gave other
dummy diffusion); the generator's fill with the shapes in view alone (on sky130A
it holds squares that the block was never qualified with); each level's own
shapes alone in view, rather than its and those below (a square that the level
below left out could return; no real generator was found to give back, with more
metal in view, a square of the block's own that it left out with less, in 1,266
pairs of a middle and a top wire tried on both PDKs, so the fill's tests hold
the intersection at each level with a fake generator that does); holes in the
marks where squares were removed (a chip's fill could land inside the block, out
of its results); pruning the dummy diffusion and dummy poly2 square by square (a
dummy poly2 could lose its dummy COMP, against DPF.1); pruning inside the
block's shared cell (every placement would lose the squares that any one
placement's parent removes); the shapes of the parent's whole hierarchy beside
the way (no other block's shape stands inside the box, as boxes don't overlap).

**What the fill writes is one hierarchy of fill cells: no drawn cell but the
top's places a fill cell, and the top's fill cell places every placement's.**
Two placements of one cell can have different fill, so a cell's fill can't stay
inside the cell's structure, which every placement shares. While the generator
runs, the library is as before: each cell's own fill and its marks in
`<cell>_fill`, placed inside the cell's structure, bottom up, so that a parent's
run sees its blocks' fill and marks. What the fill writes is made after every
run (fill.rs): the drawn cells, none but the top's placing a fill cell; then the
fill cells, bottom up, the top's last. The top's fill cell holds the top's own
squares and marks, and places, for each placement of a block below the top at
any depth, at that placement's place and turn, the cell that holds the
placement's squares and the block's marks and places nothing: `<cell>_fill`
where the fill is whole, else a pruned one beside it ("A pruned fill cell is
named after the squares that it holds, ..."). The marks that are stripped come
off every fill cell but the top's, as before. Only the fill cells that a
placement takes are written, so the GDS keeps its one top cell, also where every
placement of a cell is pruned. A layout that places no block is written as
before, to the byte: its top places its one fill cell. Every layout that places
a block changed bytes when this came in, with the same flat polygons, and so did
the first line of its extracted netlist, the GDS's hash; the rest of the 74
netlists stayed the same. *Rejected:* a cell's fill reference left in its
structure unless a placement of it is pruned (fewer files would change at first,
but a filled GDS would have two forms of hierarchy, and which one would depend
on what a parent draws); a copy of a block's drawn cell for each pruned
placement (it would duplicate drawn cells, which LVS and the extraction's names
read); fill cells that place their blocks' fill cells, level by level (a fill
cell of a placer would then depend on what its own placers draw).

**A pruned fill cell is named after the squares that it holds: the block's cell,
`_pruned_`, 12 hex digits of the SHA-256 of its squares, and `_fill`.** The
digits are of the squares' keys in their order, each its layer, its datatype,
its count of points and its points, as big-endian integers
(`pruned::pruned_name`), so the name is the same in every build of the same
layout, whatever else changes in it, and every placement whose fill is the same
takes the same cell. It ends in `_fill`, so the extraction, which tells a fill
cell by it (`stated_exclusions`), fill_cells.py's `SUFFIX`, and the tests that
read a block's fill cell still read it; two fills of one cell that took one name
would be refused. *Rejected:* a number for each pruned fill of a cell, in the
order of the placements (every name after it would change where one placement's
pruning does); the placement's path in the name (long, and two placements with
the same fill couldn't share a cell); another suffix (every reader that tells a
fill cell by `_fill` would change).

**A layout's fill action writes what it removed of each placement's fill, by
fill layer, as a protobuf beside the GDS, `<layout>_fill_removed.binpb`.** For
each placement of a block below the top cell, at any depth, by its way down from
the top, each step by its instance's name and, of a placement of an array, by
its column and row (`PathStep`, so that two members of one array differ), it
gives the block's cell, the fill cell that the placement takes and how many
polygons of each fill layer it holds fewer than the block's own fill
(ledare/layout/fill/fill_removed.proto). The fill action counts them, as it
knows each square; the extraction's header can't, as it counts the floating
nodes that it takes out, a count of nodes and not of polygons, and can't tell a
placement's. The file is binary, as programs read it: the layout rule gives it
as its output group `fill_removed`, not among its default files, and as
`LedareLayoutInfo.fill_removed`, which the sign-off's report action reads alone
of the checks: the program copies each placement that gave something up into the
report (`SignoffReport.removed_fill`), each step of its path by its name and an
array member's as `name[column,row]`, the steps joined by `/`, and the sign-off
table prints them as a line of their own (signoff.md, "A parent's sign-off lists
each placement of a block whose fill gave way to its metal, ..."). A sweep,
which reads none, gives the fill's program no `--removed`. *Rejected:* a line of
the extracted netlist's header (it counts nodes, and the extraction doesn't know
a placement's squares); text (only programs read it, and its printing is the
sign-off's); counts of the whole layout alone (a parent's results say which
placements gave way); the instance's name alone (an array's members, and the
blocks below each, would share a path).

**`Cell.top_to_bottom` asks for fill mirrored across the drawn box's middle row
(without checking the drawing), and a separate action (`LedareFillMirrored`)
counts the top cell's own squares against axis-only mirroring.** The flag is of
a layout of one frame; a layout of several frames lists its strips instead, and
the count compares its strips' mirrors top to bottom dropped ("A cell of a
layout of several frames lists its frames' strips, ..." below). Given a drawn
box `(x0, y0, x1, y1)` and `half = min(-x0, x1)`, mirrored fill (mirrored.rs)
mirrors left to right over the symmetric band `[-half, +half]` and uses the
generator's own beyond it; with `Cell.top_to_bottom` set (by a one-frame stick
diagram's `mirror_y` without `within`, or a script's `mirrored_fill()`), fill
inside `[-half, +half]` is mirrored across both x = 0 and `y = (y0 + y1) / 2`
(so invariant there under `mirror_x`, `mirror_y` and a half turn about
`(0, (y0 + y1) / 2)`), while fill beyond the band is mirrored across
`y = (y0 + y1) / 2` alone (for example, on `sky130A`'s `mirror_bank`, the 240
`m4` squares inside `[-33.37, +33.37]` µm have all four images while the 14
`poly` and 8 `diff` squares beyond `+33.37` µm are mirrored across the middle
row alone). Nothing checks the drawn geometry against the flag: it exists for
the mirror bank's half-turn output crossing (without it, `mirror_bank` fails
`sky130A` symmetry at 4.0× the limit, `C(outa,vss)`/`C(outb,vss)` 1.049/1.135 fF
against 0.021 fF, and `C(ibias,outa)`/`C(ibias,outb)` at 1.14×; with it, every
pair passes, worst 0.25×). The flag's effect on a given layout is to be measured
rather than assumed — on the two half-turn capacitor fixtures on `sky130A`, it
goes each way: on `pair_centroid` it cuts `C(bn,vss)`/`C(bp,vss)` asymmetry 60×
(from `0.0646×` to `0.0011×` the limit, 100 squares against 116 across the axis
alone), whereas on `pair_imaged` it slightly widens it (from `0.0547×` to
`0.0580×` the limit, 72 squares against 64), so `pair_centroid` calls
`mirrored_fill()` and `pair_imaged` does not. Where a flagged drawing is neither
top-to-bottom nor half-turn symmetric, mirroring still cannot put fill on metal
— the generator sees real shapes, their images and `hidden_rings` together — but
phantom keep-outs and the midline band can drop squares (from 18 metal squares
to 0 on `ota` on `sky130A` in the 2026-12-03 experiment). Separately from
whether the drawing is symmetric, `mirrored.rs`'s `unsure` defines when the fill
action refuses a measured boundary (`FillLayer.boundaries`) across the middle
row (naming `mirror_y` without `within` and `mirrored_fill()` in its middle-row
refusal, apart from the unchanged axis refusal). Tested cases on both PDKs
(`fill_generators_test.rs::middle_row_boundary_crossings_allowed_and_refused`,
`a_compound_boundary`): a single rectangle across the middle row, even unevenly
(fills); two overlapping rectangles each extending past the middle row (fills);
an L-shape starting 0.5 nm below a 70.0025 µm middle row (70.002 to 90 µm:
fills, because `unsure` tests `group.y0 + 1` — every positive-area polygon of
the group has top at least 1 nm past `group.y0` and is therefore already above
the middle row, `mirrored.rs`); an L-shape staying strictly below a 70 µm middle
row (fills); two mirrored rectangles meeting at a 70 µm middle row (refused); a
non-rectangular L-shape spanning 60 to 90 µm across a 70 µm middle row
(refused); and two joined rectangles crossing the middle row where the lower
ends below it (refused). To expose lost fill without risking the filled GDS and
without letting a comparison failure block downstream checks, a separate action
`LedareFillMirrored` (`fill_mirrored_program`, ledare/layout/layout.bzl) writes
`<layout>_fill_mirrored.binpb` (fill_mirrored.proto, `fill_mirrored` output
group, consumed only by `LedareSignoff`), leaving `LedareFill`'s declared
inputs, command line, outputs and `ActionKey` identical to `main`. Because
`Cell.top_to_bottom` lives in runtime `cells.binpb` (not analysis attributes),
the action is declared for every layout and staged with both GDS files and the
shared tool runfiles (~2,471 input entries, ~95 MiB, mostly shared KLayout/Magic
tools), which cannot be shrunk at analysis time; for unflagged top cells it
reads only the descriptor, `cells.binpb` and `circuit.binpb` via `plans()` and
writes a 0-byte `FillMirrored` without reading either GDS or spawning a
generator (costing one short Rust process only when sign-off runs). For flagged
top cells, it reads the top cell's own fill counts directly from `<top>_fill` in
the filled GDS (excluding placed children's fill) and runs one axis-only
generator pass for the top cell (filling placed child blocks bottom up first
only when the flagged top cell places children). Because `<block>_<pdk>_drc`
reads `SignoffReport` in its runfiles, a fatal failure in `LedareFillMirrored`
would block DRC; therefore `RunError` in `fill.rs` explicitly distinguishes
downgradeable comparison-run outcomes from fatal faults: only when the
comparison's generator started and exited with a non-zero exit code
(`eda::RunFailure::Tool` with `code.is_some()`), genuinely wrote no output GDS
(`Path::try_exists` returning `Ok(false)`), or wrote an invalid fill GDS, or the
axis-only mirrored fill refused the layout, does `LedareFillMirrored` exit 0,
writing the top cell's actual counts beside a fixed, deterministic
`FillMirrored.comparison_error` sentence (no paths, timestamps, PIDs or log
text, so repeated runs produce byte-identical records and reports) while
printing the tool's logs to stderr before workdir cleanup (and reporting any
workdir removal error on stderr without changing the exit status). All other
faults — a missing or unexecutable tool binary, a tool ended by a signal
(`code.is_none()`, such as `SIGTERM`), an output lookup or read I/O error
(`try_exists` / `read`), missing runfiles or descriptor, unreadable or corrupt
`cells.binpb`/`circuit.binpb`/GDS, missing `<top>_fill`, unreadable or invalid
Magic tech file, or scratch/output I/O errors — stay fatal (exiting non-zero)
and can therefore still block a flagged layout's `LedareSignoff` and DRC test
through its report (while leaving the filled GDS untouched), as each indicates a
broken build, interrupted run, or unreadable file. *Rejected:* running the
axis-only pass inside `LedareFill` (a measurement failure could prevent writing
a valid GDS and block extraction, DRC and LVS); making comparison-run failures
fatal in `LedareFillMirrored` (a comparison generator failure would block
`LedareSignoff` and therefore `<block>_<pdk>_drc`, violating the rule that a
comparison failure must not block a check); swallowing setup, missing-tool,
signalled-tool, unreadable-output, tech-file or I/O faults into
`comparison_error` (masks broken builds, interrupted runs, and unreadable files
instead of failing loudly); copying temp-log paths or log excerpts into
`comparison_error` (makes `FillMirrored` and `SignoffReport` non-deterministic
across runs and points at deleted temp files); splitting DRC off `SignoffReport`
into a second sign-off report without `fill_mirrored` (duplicates wiring and
alters DRC's inputs when making comparison failures non-blocking protects every
consumer); a geometric check refusing a flagged cell whose drawing isn't its own
`mirror_y` reflection (would refuse the mirror bank — 62/44 unreflected crossing
shapes and 4/6 unreflected pins — plus `py_test` fixtures and `mim_l_mk`
markers); deriving the flag from drawn geometry (neither exact `mirror_y` nor
global half turn holds of the mirror bank's crossing shapes, where 0/62
`gf180mcuD` and 18/44 `sky130A` match global half turn); renaming
`Cell.top_to_bottom` as the script's word was (churns every proto and test once
the docs, `.stkexp` text and sign-off line state what the flag does, and no
author writes it).

**A cell of a layout of several frames lists its frames' strips (`Cell.strips`),
and the fill mirrors each strip about its own frame's axes, inside the bands
that it spans about them, beside the squares placed before it.** The record
(cell.proto's `FillStrip`) gives each strip its frame's name and its span across
the drawn box, left to right, each over the box's full height, and its axes
where its fill is mirrored: left to right about `axis_x`, its frame's placed
offset, and top to bottom about `twice_axis_y` / 2, given twice so that an axis
halfway between two grid points, as a midpoint of two pins' windows may be, is
exact, and every image of a square on the grid stays on it. A cell with neither
the flag nor strips fills as before, to the byte; `plans` refuses one with both,
naming the flag and the list, whether or not its fill is mirrored, and a strip
of no width, an axis left to right outside its strip, a strip that doesn't start
where the one before it ends, and two strips of one frame; the run refuses
strips that don't start at the box's left edge and end at its right, an axis
height outside the box's height, which the box alone tells, and an axis, either
way, twice which isn't a multiple of the PDK's grid (`Pdk.grid_nm`): one neither
on the grid nor halfway between two of its points, about which each image of a
square on the grid would stand off it, as twice the axis less a coordinate on
the grid is off it. Both generators wrote squares 1 nm off the 5 nm grid about
an axis height of 20000.5 nm (`spanning`). An axis halfway is accepted either
way, as 15 nm on a grid of 10 nm; on a grid of an odd step, as both PDKs' 5 nm,
a whole-nm axis left to right is so on the grid alone. The gate is the flag's,
the PDK's `Fill.mirrored` and `pairs(module) or mirrored(module)`: an ungated
cell's plan keeps its strips, which are refused alike, the box's checks among
them, and its fill is the generator's own. A strip's band left to right is
`[x - h, x + h]`, `h` the nearer of its edges, and its band top to bottom
`[a - v, a + v]`, `v` the nearer of the box's top and bottom, each of whole nm.
Its mirrored parts (mirrored.rs's `Banded::parts`), inside both bands, inside
the band left to right beyond the other, and the other way round, are each
filled as a layout of one frame's band is: one generator run over the part's
share left of the axis and below the row, then mirrored. The strips are filled
left to right, each strip's parts in that order, each run beside the images of
the cell's shapes, every square placed so far and their images, chosen as a
layout of one frame chooses them but by exact tests of the integers (a box that
reaches past the line), as no Python fill chose them before. A last run fills
what no part mirrors, the parts blocked, beside every mirrored square. Every
square keeps inside its strip and half the generator's space (`gap`) from a
seam, as from an axis, in every run: at a band's end that is a strip's edge, or
whose image is one, the run keeps that edge's inset, the box's ring at the box
and the gap at a seam; at an end inside the strip, the earlier part's squares
beside it keep the space. The last run blocks each seam at least the PDK's grid
(`Pdk.grid_nm`) on each side: sky130A's fill layers state no space, as its style
keeps its pass's space from every block, so the gap's block had no width, and
Magic, which reads the runner on its 5 nm grid, snaps a narrower one away; Magic
kept squares across seams so. No square overlaps a block, and every square
across a seam would overlap this one (toolbox/fill/fill_generators_test.rs, on
strips 6.65 µm wide). The boundaries that the images hide are found from the
cell's whole regions, before anything is cut to a strip, and blocked per part
about its strip's lines (`hidden_rings_across`); the refusal of a boundary
across a line that the fill can't be sure of (`unsure_about`) holds of each
part's lines, as the fill images each shape by its own box and the rings by the
regions' parts, for the groups, of the whole region, that can reach that part's
fill: a rectangle of the group, or its image by a flip that the part takes,
within `MARGIN_NM` of the part's share (`reaches`), the group's box first, as a
quick rejection of a group far from it, as each part's run checks it
(`strip_part`). A well far from a strip, across the extension of its axis
height, is no refusal of it, nor is one whose image about the strip's axis lands
in the strip's part that is mirrored top to bottom alone, which never takes that
image (both refused the fill on both PDKs while the strip checked every group
against itself and all its flips); their rings and images lie beyond what the
parts' runs are given. A part's run fills the box and its images about the
strip's lines, `MARGIN_NM` past them (`framed`), a frame that its pruning runs
keep; of the images of the cell's shapes, the rings that they hide, and the
squares placed before it and their images, it is given only those that meet its
share grown by `MARGIN_NM`; it places the whole drawn cell still, and the
placers' metal cut to its frame. Those cuts and the refusals' reach rest on the
bound that `MARGIN_NM` states, on which a pruning run's frame rests too ("A
placed block's fill gives way to the metal that its placers draw over it, ..."):
no generator keeps its fill farther than that from anything that it reads, the
widest keepout being GF180MCU's dummy poly2's 29.7 µm from NDMY (DPF.11), so
what stands farther from every square can't change the fill, and a run's input
of images grows with its neighbourhood, not with the cell; a generator with a
wider keepout needs `MARGIN_NM` widened, for all of these. A part whose region
is empty on every fill layer runs no generator; one narrower than a square runs
it and gets none there; the last run keeps out of every mirrored part. The count
runs where a strip of the top cell is mirrored top to bottom
(`Plan::top_to_bottom`): it compares the top cell's own squares as drawn against
a complete fill with every one of its strips' mirrors top to bottom dropped and
their mirrors left to right kept (`Plan::left_to_right`), its placed children's
plans as they are, and names the frames (`FillMirrored.frames`; signoff.md, "A
layout whose top cell's fill is mirrored across its drawn box's middle row
..."). The drawing program writes the list ("The drawing program writes a layout
of several frames' strips, ..." below); step 1 of proposals/done/frame_fill.md,
before it did, kept every block's and fixture's filled GDS the same when the
fill came to read the list (toolbox/fill/mirrored_tests.rs, fill_tests.rs,
pruned_tests.rs, fill_generators_test.rs and fill_pattern_test.rs hold it on
synthetic cells). *Rejected:* one record for every layout, a layout of one frame
as a single strip and the flag reserved (it would change nothing that the fill
writes, but every record and test that reads the flag would move); the Python
fill's float tests of a box's end in strips (they reproduce a tool that never
filled one); images of every shape and square, whichever side of a line it
stands (a square kept from a shape on its own side of the line keeps its image
from it too, as the generators measure spaces along the axes, so they would cost
the generator's time alone, and the rings would need every part imaged, unlike a
layout of one frame's); a part's frame taken from what stands beside it, as a
layout of one frame's is (the images of earlier squares about a strip's lines
reach past the box, and a pruning run, beside fewer squares, would move the
lattice); every shape and square beside every run (each of the `3n + 1` runs
would read the whole cell's images); a seam left open in the last run where
neither neighbour is mirrored (one rule for every square is the proposal's, at
half a space each side); a seam blocked by the descriptor's half space alone
(sky130A's layers state none, and Magic kept squares across seams); the last run
cut into a run for each strip (`n` runs where one serves, as the block gives the
same guarantee); a strip's refusal of every group across its lines in the whole
cell (a stepped well 150 µm right of a mirrored strip, across its axis height's
extension, refused the fill on both PDKs), or of every group that the strip or
any of its flips brings near it (a well whose image about the strip's axis only
its part mirrored top to bottom alone holds, which never takes that image,
refused it too), or of every group whose box reaches the part (a well in a U
upside down, its arms 70 µm either side of a mirrored part and its cap 70 µm
above it, refused the fill on both PDKs though none of its rectangles nor their
images came near); axes accepted whose coordinate, given twice, isn't a multiple
of the grid (their squares' images land off it, where an axis halfway between
two grid points keeps them on it); strips clipped to the box where they miss it
(a box that the drawing and the fill read otherwise would fill silently wrong).

**The drawing program writes a layout of several frames' strips, mirrored or
not, once what the lowering drew is applied, of the rows as they finally stand:
each seam in the gap between two envelopes, where a frame mirrored left to right
keeps its strip as wide on each side of its axis, else at the gap's middle; each
strip mirrored where its frame's rows mirror a pair or its statements ask, top
to bottom about the one height that the layout establishes for it.**
draw/strips.rs cuts the box across in the gaps between neighbouring frames'
envelopes (placed.proto's `Frame.envelope`), the first strip from the box's left
edge and the last to its right, so that a frame's end columns and the tracks
that reach past its rows are mirrored with it (draw_rows/strip_edges.rs). A
frame mirrored left to right about `a` needs its strip's two edges at `2a`
together, so that the fill mirrors all of it: its left edge `L`, the box's or
the seam before, needs the seam after it at `2a - L`, the box's right edge needs
the last frame's seam at `2a` less it, and a frame between two seams needs the
first where the next gap can mirror it. A seam is the gap's middle, rounded down
to the grid, clamped into what its two neighbours' needs allow and then into the
gap, so that a need the gap can't meet is met as nearly as it allows; where the
neighbours' needs conflict, the gap's middle clamped into the gap, favouring
neither. One pass left to right settles them, a seam reading the settled seam on
its left and of its right only envelopes and the box, which nothing moves. The
box is the finished cell's, as the GDS holds it and the fill reads it: `finish`
draws past the box that the lowering left, as GF180MCU's NDMY over a stated
area's members stood 60 nm left of a frame of capacitor units and the fill
refused the strips, so the files' writing stands the strips again in the
finished box, its edges and the needs they set (draw/finishing_files.rs's
`spanned_strips`), lest the box's margin leave its own unmirrored sliver. A
strip is mirrored left to right about its frame's placed `offset`, as Stick's
`mirror_x` takes its axis, where the frame's rows mirror a pair of the
schematic's, two different devices, about it (rows_inputs's
`frames_mirroring_pairs`, of the rows that the pairs check holds: rows with a
`|` of transistors, resistors, cells or capacitor units, and subcells with an
axis that own a pair), or where its statements include a `mirror_x` without
`within` (`FrameFill.left_to_right`), which states its wiring mirrored though it
may hold no pair (the user's decision 7); two rows that a statement makes each
other's images top to bottom picture their pair about no line across, and count
for none. It is mirrored top to bottom where a statement asks
(`FrameFill.top_to_bottom`: a diagram's `mirror_y` without `within`, a script's
`frame(..., mirrored_fill = True)`), about the height that the statement's
sources give as finally placed and lowered: its correspondence's centre, the
midpoint of its `about` pins' windows as the rows stand (placed.proto's
`Rows.pins`), or, where its centre is free across the lines, the height about
which the lowering drew each of its pairs (`Drawn.points`), a pair with a
boundary at the top or bottom edge aside, as the lowering sets aside only a
boundary's coordinate across its side (graph_rows.rs's `across`), so that a
boundary at the left or right edge, held about the centre in height as any node
is, gives it (frame_fill_test's edge_axis.stk.star); each of its own pairs of
rows of a capacitor, of capacitor units or of resistors, the midpoint of their
netted shapes (`Rows.owners`), as the placement holds such a pair mirror images
as drawn; each rail that it makes its own image, its window's centre; and each
row of cells that it names as relying on its subcell's own axis (a `mirror_y`'s
`axis`, a script frame's `axis`; `AxisHeight.cells`), the height that the
subcell's cell records, moved by its placement in the drawing ("A subcell whose
layout is its own image top to bottom records the height about which, ...").
Each height is held twice over, as `FillStrip.twice_axis_y` is. The sources must
give one height exactly, and every such statement of a frame the same one: each
source's coordinates stand on the grid, so a difference is at least half a grid
step, which would mirror the fill about a line off the wiring's; the drawing
refuses the frame at the statement's place, naming each source and its height, a
statement with no source, saying what to draw, and two statements about two
heights, naming both (the user's decision 6). Where the statement pairs nodes,
Stick's expansion refuses image rows of unequal heights about a tie early
(`check_image_heights`, ledare/tests/frame_fill_test's sources_disagree.stk),
and the lowering holds its correspondence's reflection, the tie's own pins among
its pairs, and the gaps that it keeps images equal, so other sources that would
disagree are refused there first, as contradictory geometry; and every whole
frame's `mirror_y` of one frame has the same lines and so the same rails and
images, its correspondences held about one centre. The drawing's refusals of
disagreeing sources and of two heights are kept for what the lowering lets
through, a frame whose statement pairs no node and whose gaps nothing holds
equal, which a `c1, tie, c2` frame would be if its terminals were joined from
beyond it alone, which no fixture could route on both PDKs; draw/strips_tests.rs
holds them. A frame with no source is refused as drawn (frame_fill_test's
no_source.stk). A layout of one frame writes none and keeps
`Cell.top_to_bottom`, to the byte; nor does a subcell's own drawing, whose cell
its block flattens. The PDK's `Fill.mirrored` and the module's mirror images
still gate the fill (toolbox/fill/fill.rs), as the record says what a layout
states, not what a PDK fills. *Rejected:* strips of the envelopes alone (end
columns and tracks past the rows would lose their mirror); each seam at its
gap's middle alone (a mirrored frame's strip is lopsided where its other edge
stands farther out, and the part beyond its band is filled unmirrored: the
Miller OTA's `core` on gf180mcuD, its box edge 12315 nm left of its axis and its
gap's middle 11770 nm right, moved C(inn,vss) and C(inp,vss) from 0.45 to 0.66
of their limit apart); seams iterated to a fixed point, or solved over every gap
at once (one pass that looks a gap ahead meets every need that the gaps allow
but that of a free seam before two frames mirrored in a row, which no layout
has); the middle of a frame's rows as its axis height where nothing establishes
one (usually right, but unchecked, and a wrong axis fails the symmetry test with
no hint why); a tolerance of a grid step between sources (a capacitor pair 2.5
nm off its tie would mirror its fill about neither); every frame of a module
with pairs mirrored about its own axis (a frame with no pair and no statement,
as a bias frame, would only lose squares); a frame's left-right mirror from the
module's pairs alone, as a layout of one frame's (a pair in another frame would
mirror every frame); the expansion reading the axis heights (it knows neither
where the lowering places the rows again nor where a free centre lands); the
strips cut from the box that `finish` reads, after it draws (the axes and the
envelopes are the placed rows' and the lowering's, which the drawing holds
before it, and only the box's edges move, so the files' writing stands the same
strips again in the finished box).

**A subcell whose layout is its own image top to bottom records the height about
which, which a frame of its placer may rely on as a fourth source of its axis
height, naming the row of cells that places it; the height is established in the
subcell and moved by its placement, never guessed.** A subcell's layout of one
frame whose `mirror_y` without `within` gives one height by the sources that a
frame among several reads (its correspondence's centre, its rows of a
capacitor's or resistors' images, a rail on its axis, a subcell that it relies
on in turn), or a script of one frame whose `mirrored_fill(axis = ...)` names
one or whose `mirrored_fill()` pairs passive rows with single-frame `mirror_y`
`images` (`procedural/recorder.rs::top_to_bottom_axes`, which includes only
`!across` `images` — never `half_turn` — alongside any explicit `axis` so both
are checked; proposals/done/frame_fill.md, step 9), has the expansion or the
host write the statement and its sources (`Expanded.top_to_bottom_axes`, of a
layout of one frame alone, which the expansion's text leaves out, as nothing of
a block's own drawing reads them), and its own drawing writes the height, twice
over, in its own coordinates (`Geometry.twice_axis_y`), refuses at the
statement's place before writing a height where its sources actively disagree on
distinct heights (`Unsettled.disagree`), or, where they give no source, records
the words of the refusal that a frame among several would get
(`axis_unsettled`), which a frame relying on it quotes (draw/strips.rs's
`own_axis`). A block's cell records neither. A parent frame's statement that
relies on it says so, naming the row of cells (a diagram's
`mirror_y(..., axis = row)`, a script's `frame(..., axis = row)`), in keeping
with the user's decision 6, and the drawing reads the subcell's cell where its
row places it (draw_rows/row_cells.rs's `OwnAxis`): the height moved by the
placement, turned 180 or mirrored about x the other way up, a source beside the
frame's others, which must agree with them, as they agree with each other.
Refused, at the statement: a quarter turn, which lays the subcell's axis across,
where no height can stand on it (by the front end and the script's host where
they see the turn, and by the drawing where it places the cell); a subcell whose
own layout declares no top-to-bottom axis (a wrapper without its own whole-frame
`mirror_y` or `mirrored_fill(axis = ...)`, refused at Stick's front end in
`frontend/checks/symmetries.rs::axis_cells` and at the procedural host in
`procedural/frames.rs::check` before drawing); a subcell whose cell records no
height, quoting why; a row that places no subcell alone; and, by the front end,
`axis` on a statement with `within`, which asks nothing of the fill, in a
block's own layout of one frame, whose fill reads no source, on a row of another
frame, and on a row that the statement's lines don't make their own image, the
middle band of an odd number, as the subcell's axis then stands off the frame's
(frontend/checks/symmetries.rs's `axis_cells`). *Rejected,* of the four options
drawn for the user (the user's decision 15): the parent pairing the subcell's
pins (a subcell's pins say nothing of its insides, which its fill covers);
cutting the subcell in two about a rail (a cut the circuit doesn't ask for, to
carry a height); and leaving the strip unmirrored (the case that the proposal
fixes). Also rejected: the parent taking a subcell's recorded height unasked, as
it takes a rail on its axis (which subcell holds the frame's axis is the
author's to say, as a script names its rail); the subcell's box's middle, as its
own fill's mirror stands (a guess, which an asymmetric box moves off its
wiring).

**Physical block interfaces separate the deterministic public contract
(`PhysicalInterface`), private drawing provenance (`DrawingBindings`), and
inspection/judgment output (`InterfaceReport`) in
`ledare/layout/physical_interface.proto`, with canonical vertical-slab
orthogonal regions and Rust-owned validation in
`//ledare/layout/model:physical_interface_rust`.** `PhysicalInterface` is a
public build product carrying `format_version`, `semantics_version`,
`InterfaceIdentity` (canonical repository-qualified `target_label`, `pdk`,
`pdk_rules_digest`, `circuit_digest`, `top_cell`, `cell_fingerprint`,
`declarations_digest`, sorted direct `child_interfaces` digests, and `unchecked`
plus `ExternalGdsIdentity` for external GDS projections), `outline`, schematic
`port_groups`, authored `landmarks` in quarter-nm coordinates, `ports` with
canonical-slab `InterfacePin` regions (`straight_orientation`, optional
`DesignatedConductor`, direct `origins`), `guarantees`, and `requirements` —
with zero source spans, zero local filesystem paths, zero diagnostic prose, zero
report evidence, and zero protobuf map fields. `InterfaceReport` binds to its
exact emitted candidate and schematic bindings through `candidate_digest` (the
SHA-256 hex digest of the full deterministic `PhysicalInterface`) and
`bindings_digest` (the SHA-256 hex digest of the canonical `SchematicBindings`
when supplied, empty otherwise), so mutating any candidate field or swapping
occurrence bindings after emission invalidates the report. `CanonicalRegion`
represents arbitrary orthogonal unions as disjoint sorted vertical slabs with
strictly disjoint merged y-intervals and coalesced adjacent identical slabs so
subdivision-equivalent regions are byte-identical across all 8 orthogonal
transforms. `canonical_public_bytes` normalizes regions and excludes only target
identity (`identity.target_label`) while keeping `declarations_digest` (computed
over canonical `SchematicBindings` and region-normalized authored declarations
excluding `identity`, defaulting `0` versions to current versions, with
domain-separated fallback hashing for invalid-region or undecodable authored
inputs so equivalent region subdivisions keep identical `declarations_digest`
and `interface_digest`), ordering, origins, policy, guarantees, requirements,
and child interface digests significant; Python `child_cells.py` delegates
canonical public comparison, digests, validation, and `ExternalGds` projection
to Rust through `//ledare/layout/model:physical_interface_extension` rather than
reimplementing protobuf field comparison in Python. `validate_structure`
enforces multi-pin connection policy rules on checked interfaces: rejecting
ports whose pins are all marked `optional_pin`, duplicate pin keys within a
requirement, optional pins named in a `ConnectRequirement`, mixing
`WholeForward` and explicit `Connect` requirements on the same port, locally
declared multi-pin ports missing a `ConnectRequirement` or leaving any active
pin uncovered, and redundant choices across expanded `all_of` singletons and
`any_of` choice sets (while permitting overlapping non-redundant choices such as
`any_of [a, b]` with `any_of [b, c]`, single-pin defaults, and unchecked
projections with multi-pin ports). `validate_pdk_descriptor` decodes
`--pdk-descriptor` as `ledare.Pdk`, verifies `pdk.name` against the expected
PDK, and returns its canonical SHA-256 digest (`pdk_rules_digest`).
`project_external_gds` reads `ExternalGds.pins` through `cell_box::pins`,
preserves every declared pin rectangle, layer, net, and GDS digest, marks
`identity.unchecked = true` and `report.checked = false`, and both
`validate_child_interface` and `validate_for_publication` unconditionally refuse
any `ExternalGds` cell body or `identity.external_gds` marker — even if
`identity.unchecked` is cleared. Report messages use `InterfaceCheckEntry` /
`InterfaceCheckEntryKind` / `InterfaceCheckStatus` to avoid colliding with
`ledare/pdk/list.proto`'s `ledare.CheckEntry` in Python's shared
`package ledare` descriptor pool. *Rejected:* embedding source spans or check
reports in `PhysicalInterface` (breaks cache stability on comment edits and
couples consumption to diagnostics); storing raw authored rectangles without
slab canonicalization or hashing unnormalized regions into `declarations_digest`
(fails subdivision invariance); duplicating interface comparison logic in Python
(`child_cells.py` and Rust `child_cells.rs` would drift); trusting
`identity.unchecked == false` alone without independently refusing `ExternalGds`
bodies and markers; letting post-emission candidate or binding edits bypass
`InterfaceReport` validation by omitting `candidate_digest` or
`bindings_digest`.

**Schematic instance bindings (`SchematicBindings`) drive field-keyed placement
and interface resolution, producer-generated `ExpectedInterfaceIdentity` files
bind every consumed child interface, and every Stick and Procedural
`block_layout` enforces checked physical interface publication while keeping
unchecked projections strictly for `ExternalGds`.** `script_circuit` (and
in-process `diagram.variant_files`) writes deterministic `SchematicBindings`
(`module`, port `no_connect`/group bindings, `port_group_order`, and
instance-to-`child_field`/open-pin bindings) alongside `circuit` and `images` so
comment and whitespace edits in `.schi` and `.schi.star` leave `bindings.binpb`
byte-identical. Placement and drawing tools (`place_rows`, `script_layout`,
`draw`, and Python `child_cells.drawn`) retain `SchematicBindings` and
field-keyed child bindings (`--child-binding`), resolving every placed instance
through `bindings.instances -> child_field -> Children::of_field` (and
`Block.child_fields` before deduplication in Python, returning `None` rather
than substituting another target whenever `Block.child_fields` names an absent
declared field) rather than falling back to unqualified module matching, and
rejecting missing or mismatched fields, mismatched `target_label`s on swapped
`(interface, expectation)` pairs, and competing policies on identical geometry.
Both Rust `child_cells::Children` and Python `child_cells.ChildCells` share
parsed cell geometry across byte-identical libraries while preserving distinct
`(field, target_label, PhysicalInterface, ExpectedInterfaceIdentity)` bindings,
unconditionally requiring a producer-supplied `ExpectedInterfaceIdentity`
whenever a `PhysicalInterface` is attached (never self-deriving expectations),
and validating checked interface contents and the active PDK descriptor's
`pdk_rules_digest` on both qualified field lookups and unqualified module
lookups (`of_module`). Python drawers (`DiagramLayout` and `ScriptLayout`)
include binding and contract identity (field, target label, library bytes,
`PhysicalInterface`, and `ExpectedInterfaceIdentity`) in `children_digest` and
run pre-cache `validate_child_bindings` against the active PDK descriptor before
returning any cached cell. `_BlockCellsInfo`, `LedareCellsInfo`,
`LedareLayoutInfo`, and `_children_of` key children by canonical
repository-qualified `Label` (so cross-repository blocks never collide) and
require `cells`, `physical_interfaces`, and `interface_identities` PDK dicts to
carry identical keys with non-`None` published `File` values for every laid-out
block and variant (empty dicts for layoutless blocks).

Every Stick `.stk` and Procedural `.stk.star` layout authors an explicit
`interface(...)` declaration; legacy inline Stick `pin =`/`pins =`,
`pass_through(...)`, `align_axes(...)`, standalone `abut(...)`, Procedural
imperative `export(...)` / standalone `abut(...)`, and the transitional
`checked_interface` / `physical_interface = None` fallback path are retired
(`interface_declarations` remains solely as a test override). Every
`block_layout` passes `--authored-interface-out` to `draw`, runs
`LedarePhysicalInterfaceEmit` (`--checked`), and gates publication through
`LedarePhysicalInterfaceValidate` (passing `--derive-outline` to both `emit` and
`validate` on `layout_edit` test fixtures whose post-draw edit grows the
bounding box). Checked `emit` always decodes and checks `--pdk-descriptor`
(`validate_pdk_descriptor`), verifies `Package.top == Library.top`
(`bindings:top_cell`) and unique circuit instance names
(`circuit:duplicate_instance:<name>`), derives or cross-checks `outline` against
`cell_box::bbox(&tree)`, `ports` and `port_groups` against the resolved
`Package` and `SchematicBindings`, exact 1-to-1 `SchematicBindings.instances`
coverage against both `top_module`'s netlist instances and cell `0`'s placed
non-subcell instances (recursing only into `subcell == true` geometry cells),
embedded child cell names and bottom-up subtree fingerprints
(`cell_fingerprint::fingerprints`) against validated child expectations,
explicit authored `format_version` and `semantics_version` values (defaulting
`0` to current versions and rejecting unsupported non-zero versions), and the
current PDK descriptor digest (`pdk_rules_digest`) against both the candidate
and every consumed child interface. At the Bazel action graph level,
`block_layout` statically depends on the published `physical_interface` and
`interface_identity` outputs of every declared child in `children = {...}` (just
as it depends on every declared child's `circuit` and `cells`), preserving the
separation of `LedarePhysicalInterfaceValidate` and incremental build caching
without ever consuming unvalidated candidates or reports; every declared child
must therefore publish a valid `physical_interface`, while at runtime only child
bindings whose `field` is consumed by placed occurrences are validated and
recorded in `identity.child_interfaces` (valid unused children are excluded from
`identity.child_interfaces`). All authored decode, version, declaration, region,
boundary, embedded-subtree, or contract errors route into `InterfaceReport`
(`passed = false`) while still writing inspectable `interface_candidate` and
`interface_report` outputs cleanly. `LedarePhysicalInterfaceValidate`
unconditionally requires `report.checked && report.passed`,
`!candidate.identity.unchecked`, `!candidate.identity.external_gds`, a
`Geometry` top cell, matching `report.candidate_digest`, matching
`report.bindings_digest`, matching
`SchematicBindings.module == tree.library().top`, exact 1-to-1
`SchematicBindings.instances` match against cell `0`'s placed non-subcell
instances, validated PDK descriptor identity and matching `pdk_rules_digest`,
matching `cell_fingerprint`, valid producer-supplied `ExpectedInterfaceIdentity`
expectations on every consumed child, and matching embedded child cell names and
subtree fingerprints, publishing BOTH `<name>_<pdk>_physical_interface.binpb`
and its sibling producer expectation `<name>_<pdk>_interface_identity.binpb`.
Every checked pin carries a non-empty canonical `CanonicalRegion` consumed
directly across placement, lowering, finishing, and authoring without silent
bounding-box fallback, and Stick symmetry resolution shares one exact-region
`SymmetryPinTable` (`ledare/layout/stick/expansion/symmetry/pins.rs`). Unchecked
projections remain solely for `ExternalGds` (which `validate_for_publication`
and `validate_child_interface` unconditionally refuse) and synthetic unit-test /
in-process size-variant redrawing of mutated child subtrees. Neither `emit`,
`validate`, nor in-process child loaders ever self-derive child expectations
from a supplied child interface.

Neither layout actions nor `physical_interface_tool` depend on any child's
matching judgment, bench, simulation, LVS, extraction, or sign-off targets.
*Rejected:* keeping the `physical_interface = None` fallback or transitional
`checked_interface` attribute once all blocks migrated (duplicates placement,
drawing, and test paths and allows unchecked layouts to linger); publishing
unchecked `PhysicalInterface` files from `LedarePhysicalInterfaceValidate`
(creates a loophole where failed or `ExternalGds` artifacts pass the publication
gate); self-deriving `ExpectedInterfaceIdentity` inside the validator (defeats
tamper detection); silently trusting authored `ports`, `port_groups`, or
`outline` during checked emission; aborting `emit` on malformed authored regions
before writing `interface_report` (blocks inspection of invalid declarations);
discarding `SchematicBindings` in placement tools and falling back to
module-only child lookup; keying `_BlockCellsInfo` by repository-less `block`
strings; passing `physical_interface` as an input to `layout_view`; putting
`physical_interface` in `layout_gds`'s `_validation` output group.

**Drawing provenance is emitted by `draw` as a private `DrawingBindings` sidecar
before any shape unioning, shares its device-terminal predicate with
connectivity through `DeviceTerminalMatcher`, preserves exact nonrectangular pin
regions and collision-free pin keys, and merges flattened subcell provenance
outside `draw` in `LedareMergeDrawingBindings` so ancestor `draw` actions never
read subcell `DrawingBindings`.** Both stick diagrams and procedural `.stk.star`
layouts draw cells through `//ledare/layout/draw:draw`, so accumulating
provenance in `draw_rows::provenance::DrawingProvenance` on `Drawing` covers
both authoring paths identically without altering drawn cells, GDS, layout
goldens, LVS, extraction, matching, or sign-off reports. Every lowered wire
segment, via cut (`tech.is_cut`), via pad, lowering notch fill, forwarded child
pin (`pass_pin`), post-lowering finishing strip/end pad/notch fill/gate end cap
(`finishing_relaxed/`), and native row shape records its exact `shape_index`
(and `pin_index` for `ForwardedCopy`) before any unioning, keeping overlapping
contributions at identical coordinates distinct across `run_contributions`,
`layer_ownership`, and `pin_backings`. Device and row terminal attribution
(`terminal_pieces` and `CONTRIBUTION_TERMINAL`) uses
`connectivity::DeviceTerminalMatcher`, extracted directly from
`connectivity::floating` (`diff`, `tap`, `poly` overlapping netless `diff`
channels, resistor heads touching bodies, and capacitor top/bottom plates
overlapping their counterpart plates) while strictly excluding the pin-overlap
fallback so pin-covered routing metal is never misclassified as a device
terminal. Unrecorded native non-terminal conductors that tightly enclose
unrecorded native cuts of the same `(net, scope)` under `Tech` enclosure/width/
area rules (such as MIM capacitor top/bottom contact pads and device contact
landing pads, excluding tap rails, guard rings, and multi-pad bridging straps)
are classified as `CONTRIBUTION_VIA_PAD` with `is_via_pad = true` and a shared
non-empty `via_name` (`native:<scope_or_owner>:<cut_layers>`). Column
declaration spans are carried on `ColumnIndex.{start,end}` (with origin-based
fallback to column boundary/segment origins) so column `SourceHandle` locations
match their exact declarations. When `pass_pin` forwards a drawn pin of a
checked schematic child, every child pin whose exact intersection
(`Region::intersect_rect`) with the drawn pin in child-local coordinates is
non-empty emits a deterministic `ForwardedCopy` carrying both its transformed
exact canonical `CanonicalRegion` (`ForwardedCopy.region`) and tight bounding
box (`ForwardedCopy.rect`), sorted canonically by `(child_pin_key, rect)`
independent of child pin declaration order, with child-local extraction points
computed inside the exact clipped region via `Region::interior_point` (never in
an empty notch of an L/U shape) and transformed via `transform_extraction_point`
to preserve 1 nm parity under rotation and reflection. Shared
`physical_interface::drawing_bindings::build_pin_backings` records exact
canonical `PinBacking.region` and `PinBacking.layer`, matches overlapping shapes
and contributions against the exact region via `Region::overlaps_interior_rect`
(so shapes in an empty notch are never attributed to that pin), keys forwarded
extraction points by full origin identity
`(pin_index, instance, child_port, child_pin_key)`, merges only slices sharing
an explicit non-empty `parent_pin_key`, and allocates pin keys collision-free in
two passes (authored `child_pin_key`s first, disambiguated via
`{instance}:{child_pin_key}` or `pin_{order}:{child_pin_key}` when needed;
unnamed slices second as `""` when sole on a port or collision-free
`pin_{order}` / `pin_{order}_{k}` so an authored pin named `pin_1` never
collides with an unnamed pin). To preserve the subcell caching invariant
([routing.md](routing.md), "A diagram's subcells are drawn by chains of their
own, ..."), no `draw` action (subcell or block) reads any subcell's
`drawing_bindings.binpb` (no `--subcell-bindings` or `--callee-bindings` flags):
each subcell `draw` writes its own `drawing_bindings.binpb` into its level's
`bindings` directory (which no ancestor `LedareSubcellsLevel*` or `LedareLayout`
action reads), and `finishing_records.rs::flatten_one` records pure
geometry-only `FlattenedSubcell` metadata (`instance`, `subcell_name`,
transform, `shape_offset`, `shape_count`, sorted `block_instances`) while
`pass_pin` emits placeholder `ForwardedCopy` entries for forwarded subcell pins.
In `layout.bzl`, block `draw` writes `local_drawing_bindings.binpb` and a
lightweight post-draw action `LedareMergeDrawingBindings` runs
`physical_interface_tool merge-bindings` taking
`[cells, local_drawing_bindings]` plus every level's `bindings` directory in
level order (`level_1` .. `level_depth`) to produce
`<stem>_drawing_bindings.binpb` via shared
`physical_interface::drawing_bindings::merge_drawing_bindings`. Merging resolves
`flattened_subcells` recursively bottom-up: transforming rectangles and
extraction points by the subcell `Transform`, shifting every `shape_index` by
`shape_offset` (verified `< shape_count`), rewriting every `scope` with the same
`scoped` rule used for `Shape.scope`, namespacing local IDs (`contribution_id`,
`run_id`, `piece_id`, `owner_id`, `via_name`) by subcell path, rotating handle
orientations on quarter turns, composing `PlacedInstanceBinding` transforms via
`child_tf.checked_then(&subcell_tf)`, expanding caller `ForwardedCopy`
placeholders against the subcell's `forwarded_copies` first (so direct schematic
child `(instance, child_port, child_pin_key)` origins survive flattening through
arbitrarily many private subcells) and otherwise against the originating pin's
`PinBacking`s (restricted by `child_pin_index` so overlapping subcell metal
never multiplies pins, and preserving exact clipped regions and transformed
interior extraction points without overwriting independently routed parent
pins), rebuilding final `pin_backings`, clearing `flattened_subcells`, and
validating against the drawn cell tree. Editing a subcell's `why` note or
comment (which shifts `SourceHandle` locations without changing `cells.binpb` or
`part.binpb`) therefore reruns neither ancestor `LedareSubcellsLevel*` nor
`LedareLayout` CP-SAT solves. For checked layouts with `interface_declarations`,
`LedarePhysicalInterfaceEmit` additionally takes `--bound-drawing-bindings` to
bind authored pin regions and names onto `DrawingBindings.pin_backings` in
post-draw processing (preserving drawn cell pins and electrical extraction
semantics, and keeping `draw` and `LedareMergeDrawingBindings` uncoupled from
`interface_declarations`). `block_layout` exposes `drawing_bindings` on
`LedareLayoutInfo` and `OutputGroupInfo(drawing_bindings)` and passes
`--drawing-bindings` to `LedarePhysicalInterfaceEmit` (for a test fixture with
`layout_edit`, whose edit mutates shapes and pins after `draw`, the pre-edit
bindings remain under `<stem>_unedited_drawing_bindings.binpb` in the `edit`
output group while `LedareLayoutInfo.drawing_bindings` is `None` and
`--drawing-bindings` is omitted), where
`physical_interface::validate_drawing_bindings` rejects any unmerged
`flattened_subcells` and verifies every `shape_index`, `pin_index`,
`(layer, net, rect, scope)`, `ForwardedCopy` rect and strict canonical `region`
containment and uniqueness, `PinBacking` `(port, pin_key)` uniqueness, strict
canonical `region`, extraction-point containment inside `region`,
`contribution_id`, and non-subcell `PlacedInstanceBinding` against the drawn
cell tree while keeping `LedarePhysicalInterfaceValidate` and
`PhysicalInterface` completely isolated from drawing provenance. *Rejected:*
recovering run or via ownership by post-hoc geometric unioning or
reverse-engineering GDS/cells (loses distinct overlapping contributions and
authored local handles); reusing `floating`'s pin-overlap fallback for
`TerminalPiece` classification (mislabels pinned routing metal as device
terminals); first-hit child pin attribution in declaration order, collapsing
multi-pin ports into one unnamed `PinBacking`, or colliding authored pin keys
such as `pin_1` with unnamed pin keys (makes attribution order-dependent or
silently merges distinct pins); approximating nonrectangular L/U pins by their
bounding boxes (places extraction points in empty notches and attributes notch
shapes to the pin); recomputing integer midpoints in parent coordinates after
rotation (shifts odd-span extraction points by 1 nm); passing subcell
`drawing_bindings.binpb` into ancestor `draw` actions via `--callee-bindings` or
`--subcell-bindings` (breaks subcell caching so comment/span edits inside a
subcell invalidate ancestor CP-SAT draw solves); passing `drawing_bindings` into
`LedarePhysicalInterfaceValidate` or copying handles/spans into
`PhysicalInterface` (couples public interface publication and caching to private
drawing provenance).

**The external wiring gate evaluates private-subcell via landings in stratified
passes, checks every flattened `PrivatePin` for single-component connected
support unconditionally, preserves per-choice witnesses and accurate
disconnected-branch counterexamples strictly inside `InterfaceReport`, and
separates `row` and `device` diagnostic handle namespaces in
`DrawingBindings.source_handles`.** Compositional external wiring
(`ledare/layout/model/external_wiring.rs` and its pieces in `external_wiring/`)
builds one per-net external graph from pre-finishing parent metal, terminals,
cuts, and exact placed child-pin regions (excluding direct child interiors,
forwarded pin copies, and finishing additions):

- **Stratified private-pin via landing evaluation and verified-only
  connectivity.** First-pass via resolution admits ordinary single-pin landings,
  same-layer wire+pin composite landings, pure parent-wire landings, and
  intermediate pass-through stack layers, while deferring remaining
  child-overlapping vias without adding cut-to-pin edges. The second pass
  iterates to a fixed point: each iteration computes baseline external
  components while excluding every cut and pad of all still-deferred via stacks,
  admits a flattened `PrivatePin` as a composite landing surface iff one single
  verified baseline component wholly backs its canonical region on that layer
  via `(child_pins[c] ∪ parent_metal[c])` (sharing the same single-component
  coverage predicate as unconditional `PrivatePin` validation, allowing genuine
  cross-layer bridges such as independent M1-to-M2 vias joined on M2 as well as
  single-component unions that incidentally overlap unselected child pins from
  other components, while continuing to reject landings on any invalid
  `PrivatePin` lacking single-component support), and attaches each qualifying
  composite via only to cuts whose own rectangle physically overlaps a child pin
  belonging to that qualifying component's surface so unselected child pins are
  never falsely bridged. Failed deferred via stacks have all incident edges
  stripped from the net graph so rejected via landings stay excluded from
  verified components used by policy coverage, `can_leave_open` derivation,
  internal-net checks, `PrivatePin` validation, and witness path reconstruction,
  and report normalized scoped `via_landing` keys without duplicate scope
  prefixes.
- **Unconditional `PrivatePin` connected-support check.** Every flattened
  `PrivatePin` in `DrawingBindings.private_pins` is validated after net-graph
  construction regardless of whether any via landing was deferred on that pin.
  Both private-pin validation and deferred composite landing evaluation share
  one per-component same-layer support check (`ComponentLayerSupport`): a target
  region passes whenever any single verified external component `c` wholly
  covers it via `(child_pins[c] ∪ parent_metal[c])` (uniformly covering pure
  parent/subcell metal, pure child pins in one component, and mixed child+parent
  unions, without treating incidental overlap with unselected child pins or
  unrelated parent metal as a required supporting operand). Only uncovered pins
  fail, diagnosing `export_union` vs `export_gap` strictly from components that
  contribute non-redundant area inside the target region (and applying the same
  single-component coverage and uncovered-area principle to public exports):
  spans drawing distinct area from multiple disconnected components fail as
  `export_union`, while single-component or empty same-layer shortfalls fail as
  `export_gap`, strictly excluding finishing strips, forwarded copies, failed
  deferred vias, and — whenever any placed checked child pin participates — via
  pads.
- **Per-choice witness identity in `InterfaceReport` kept out of
  `PhysicalInterface`.** Every internal choice (each expanded `any_of` /
  `all_of` child requirement and each parent `TerminalPiece`) keeps its own
  `InterfaceCheckEntry` carrying `required_declaration` alongside the net-level
  summary on both exported nets (`external_wiring:coverage:<net>:<idx>`) and
  internal nets (`external_wiring:internal_choice:<net>:<idx>`), preserving
  independent `SATISFIED_LOCALLY` / `COVERED_BY_REQUIREMENT` / `VIOLATED`
  results and witness paths without adding any report fields or spans to
  `PhysicalInterface`. When one export on a net is invalid (such as an invalid
  optional export), that invalid export is excluded from supplying valid
  coverage (and any public choice referencing an invalid pin is excluded from
  covering internal requirements), while remaining valid exports and choices on
  the same net still run policy coverage and emit their per-choice coverage
  witnesses. On failing internal nets, the checker selects a genuine
  multi-endpoint main connected component (requiring at least two distinct
  logical endpoints whenever a connected child pin is present), marks choices
  reached by that component `SATISFIED_LOCALLY`, and reports only deduplicated,
  deterministically sorted disconnected branches in
  `Counterexample.unfed_branches`.
- **Separate `row` vs `device` diagnostic handle namespaces and explicit
  fallback ownership.** `DrawingProvenance::record_row_declaration_handles`
  records declared row names under `kind = "row"` and schematic device names
  under `kind = "device"`, preserving both kinds and their rewritten `scope`
  across `merge_flattened_subcell` in private `DrawingBindings.source_handles`
  (never in `PhysicalInterface`). `TerminalPiece.fallback_owner` (likewise
  private in `DrawingBindings`) distinguishes generic unowned native-rows
  fallback ownership from an explicit user-declared row literally named
  `"rows"`, so `LocationLookup` resolves explicit row owners against scoped
  `"row"` handles (even when named `"rows"` or nested in subcell scopes) while
  routing unowned fallback terminals directly to scoped `"device"` handles,
  preventing collisions both between row names and schematic device names (such
  as an NMOS row named `"MP"` beside a PMOS device `"MP"`) and between an
  explicit `"rows"` row and generic fallback ownership.

*Rejected:* evaluating composite private-pin via landings in one pass over
tentative cut edges or leaving rejected via edges in the post-check graph
(allows an unverified straddling via to bootstrap its own private-pin support or
supply downstream coverage, `SATISFIED_LOCALLY`, and witness paths); checking
`PrivatePin` support only when a via is deferred (lets unbridged private unions
pass whenever parent vias land inside a single child pin or only same-layer
wires attach) or requiring every incidentally overlapping child pin or parent
wire to belong to the private pin's component (falsely rejects a wholly
supported union or deferred landing clipped against an unselected child pin or
unrelated wire); abandoning policy coverage for an entire net whenever one
optional export is invalid (drops valid per-choice coverage witnesses for
remaining exports on that net); emitting only a net-level summary entry on
passing nets or listing every choice member as unfed on a failing internal net
(drops per-choice auditability for overlapping `any_of` requirements and falsely
blames connected branches or duplicates shared pins); storing row names and
schematic device names under one shared `kind = "device"` namespace or
identifying generic native-rows fallback by string-comparing `owner == "rows"`
(deduplication drops colliding row declarations and mispoints explicit `"rows"`
terminals to fallback containers).

## GDS and rendering

**Pins are pin-layer rectangles with labels, inside the metal.** Magic only
makes ports from labels on pin shapes (SKY130's `met1.pin`, GF180MCU's
`metal2.label` layer). A pin is drawn on the pin layer over its rectangle, which
is on a shape of its net, with the label at its centre, so it adds no metal that
could violate rules: on GF180MCU, Magic reads the pin layer as metal and
KLayout's deck doesn't.

**GDS files are written in 1 nm units, and a coordinate past the 32 bits that
GDS holds is refused.** GF180MCU's KLayout DRC deck requires 1 nm (rule `DBU`),
though both PDKs' manufacturing grid is 5 nm. Shapes stay on the PDK's grid,
which `finish` checks for the cell's shapes, pins and placements: the GF180MCU
deck's off-grid rules check it too, but SKY130's Magic deck doesn't (Magic
rounds what it reads to its grid). At 1 nm a coordinate holds about ±2.1 mm, and
a cell with one past that, a shape's, a pin's, a label's or a placement's, has
no file: `cell_gds` raises an OverflowError that names the cell, what stands
there and the coordinate, in `gds.write` and `gds.library` alike, which no block
or fixture meets. *Rejected:* leaving out the deck's `DBU` rule (it is a
requirement of the PDK); rescaling the GDS for DRC (DRC would check a different
file than the one that is used); writing the coordinate's low 32 bits, as gdstk
did (a file of wrong geometry, which the gds crate's check and the tools
accept).

**Drawn shapes are written to GDS as rectangles, without merging.** Every shape
of a Ledare cell — including G13's relaxed strips, end pads and notch fills — is
serialized as a 4-corner GDS `BOUNDARY` rectangle in cell order. Conductor
checks, LVS, extraction and fill already merge touching and overlapping shapes
per layer (and must do so across cell hierarchy and for non-G13 shapes and
external GDS anyway; angular checks such as `acute_arcs.drc` inspect raw
polygons and are unaffected by Manhattan rectangles). *Rejected:* unioning every
`(layer, net)` that received a `relaxed_strip` into multi-vertex,
keyhole-slitted polygons fractured at 199 vertices (the former `outlines` crate,
~975 lines, whose only caller was `cell_gds`; it existed only because GF180MCU's
`metal_margin.drc` originally read unmerged `metal.data` instead of
`metal.merged.data`, made GDS output depend inconsistently on whether G13
happened to widen one segment of a net, and produced large hollow/slit polygons
that tripped bounding-box GDS readers); merging only co-extensive side strips
into their host lines (another representation-specific pass with no demonstrated
consumer need).

**Cells drawn elsewhere are read and written on gds/, holding what gdstk held of
them where it read the format as the format means, the format where it misread
it, and what no file should hold is refused.** Blocks will supply GDS of their
own (proposals/done/layout_in_rust.md, Decided 10), so `cell_gds` reads each
one's GDS with the crate `gds` and writes its structure, with the cells that it
places, before Ledare's cells, after gds.py's checks in its words: a GDS named
otherwise than its cell, a file without the cell, a cell that it places named
like another. What each holds is what gdstk 0.9.62 held, reading the file at 1
µm and writing it at 1 nm, as its source computes it (cell_gds_externals.rs):

- a coordinate, a width or an extension of
  `raw * (metres / 1e-6) * (1e-6 / 1e-9)` nm rounded half away from zero, which
  at 1 nm is the raw number;
- a box a polygon on its box type, a node nothing; a label without its font, its
  path type or its width; a transform without its absolute bits, its angle
  turned into radians and back;
- a path's type 0, 1 or 2 as it is and any other 4, with its extensions; its
  points but each a step shorter than a database unit from the last kept, in
  gdstk's floats, which its writer dropped;
- an array one where its vectors lie along the placed cell's axes as gdstk
  judged them, each normalized and its dot with an axis within 1e-12 of ±1, one
  of no length along both, its points rounded each; otherwise each of its
  placements a reference, its position rounded;
- an element's properties one for each attribute, its last value, in the reverse
  of the file's order; no ELFLAGS, PLEX nor STRCLASS.

gds_test.py holds seeded files of every kind of element, at six units and at
units of 56 bits of fraction at random, to gdstk's by what each cell holds: on
each layer, the region of its polygons of each list of properties; its paths,
labels and placements, with their properties. Where gdstk misread the format,
the format is followed, each a test of gds_test.py's:

- a path without WIDTH is of width 0, where gdstk gave it the width of the path
  before it, as an absolute width;
- an array's vectors are its file's points',
  `((x2 - x)/columns, (y2 - y)/columns)` and `((x3 - x)/rows, (y3 - y)/rows)`,
  where gdstk, the array unturned and unreflected, took a column end of y2 = 0
  and a row end of x3 = 0 as along the axes whatever the origin,
  `((x2 - x)/columns, 0)` and `(0, (y3 - y)/rows)`: of 2 by 2 from (10, 20) to
  (100, 0) and (0, 100), the last placement at (50, 50), where gdstk put it at
  (55, 60);
- of a file's cells that collide with others, the first met is named, walking
  the cell's references depth first in the file's order, where gdstk named the
  first in its hash map's order.

Where gdstk kept what no file should hold, wrote what isn't there, or crashed,
the file is refused, each in words of its own that gds_test.py holds:

- a string with a NUL inside, a property's value among them, whose bytes gdstk
  kept, by gds/'s reading, which names the structure and the property; and any
  other file that gds/ refuses;
- a reference to a cell that the file lacks, which gdstk wrote, dangling, in
  gds.py's words, "refers to a missing cell";
- a cell that places itself, on which gdstk crashed;
- a coordinate past 32 bits at 1 nm, of which gdstk wrote the low 32, an
  OverflowError as for Ledare's cells;
- a polygon of fewer than 3 vertices, which gdstk dropped, and in `write`'s file
  one of more than 199, which gdstk cut into pieces (see "Cutting a cell drawn
  elsewhere's polygons" under Deferred);
- a path's width of -2^31, whose magnitude 32 bits don't hold, which gdstk
  negated;
- an array of no column or row, by which gdstk divided; and the placements of
  arrays written each as a reference past 64 MiB of the file, some 2 million,
  where gdstk wrote any count;
- a unit that isn't a length.

*Rejected:* gdstk's bytes (the proposal's gate compares a GDS by content, and
gdstk's records' order, its arrays written as references and a path's records
that hold what their absence would are no content); gdstk's misreadings (a file
read otherwise than the format means, which no other tool reads so); gdstk's
hash map's order for a collision's name (its hash, probing and resizing kept for
an error's tie-break, which no block meets); each structure's records copied as
the file had them (what gdstk dropped kept, and other units unscaled); gdstk
kept for these cells (a Python callback in every GDS that Rust writes, and the
reading that blocks' GDS will need left in Python); refusing these cells (a
recorded feature).

**GDS's records are framed, and its reals converted, by the gdsii crate, from
crates.io, which only ledare/layout/gds's module `stream` names, so that another
crate can take its place there; the format's grammar, and the records' writing,
are Ledare's.** The format's subtleties are to be someone else's work
(proposals/done/layout_in_rust.md, Decided 10): gdsii reads each record's length
and header, checks that its payload fits its data type, and converts the 8-byte
reals, base 16 with a 56-bit fraction, to and from `f64`. Its event parser and
writer, which step 0a used, lose what the format allows, as commit 7fd019eeb
found: FORMAT, MASK and ENDMASKS dropped, FONTS's and REFLIBS's fields of 44
bytes cut to their text, LIBDIRSIZE, SRFNAME and LIBSECUR refused, reals through
`f64`. So Ledare reads the records with gdsii's record iterator, past a record
type that it doesn't know reading the header itself and starting it again, holds
each record's data type and length and the records' order and count itself
(records.rs), and writes each record as a header and its payload, which no API
of gdsii's writes as it was read. On step 0a's trial (commit b55ff0491), gdsii
0.3.0 and gds21 0.2.0 each read every block's GDS as gdstk drew it and as the
PDK's fill filled it and wrote each back as the same bytes. gdsii is maintained,
has a seventh of gds21's dependencies and was the faster; gds21 has had no
release since a pre-release of January 2023. It is in a crate repository of its
own, `@gds_crates`, as resvg is, so that its crates' features change nothing
that the solver kernel, the lowering or Stick link ("Rust crates come from
crates.io through crate_universe, ..." in pdks_and_tools.md), pinned exactly;
`//framework_tests/private:gds_round_trip_test` holds every block's files to the
same bytes, which an upgrade or another crate must keep. A polygon of more than
8,190 points is written as several XY records, as gdstk and KLayout write it.
*Rejected:* gds21 (equal on the test, but unmaintained and many times the
dependencies); `laykit`, `gdsdk`, `vcad-gdsii` and `gdsr` (younger still, and
`gdsr` says that it isn't for production) and `gds` (of 2016); gdsii's event
parser and writer (above); `@crates` (the union of features, as for starlark);
the framing and the reals Ledare's own too (proposals/done/layout_in_rust.md,
"Not chosen": the reals' encoding is where a writer of one's own goes wrong).

**A GDS file is read into Ledare's own values, `gds::Library`, which hold each
structure once and every record that the format has, and `gds::check` names what
in a file the tools that read one would refuse.** The library header's optional
records are kept as their bytes, as REFLIBS and FONTS have fields of a fixed
width; a real, of the units, MAG or ANGLE, as its eight bytes, with its `f64`
for drawing; a layer, datatype, text type, box type or node type as the unsigned
number that its two bytes hold, as KLayout and gdstk read 40000; a transform's
STRANS as its bits; a structure's STRCLASS; and which of an element's optional
records were there. A string is its text without the NULs that pad it, written
with one NUL where its length is odd, and a polygon's points are written in XY
records of 8,190 points: a file whose writer does both, as gdstk and KLayout do,
is written as the same bytes but what follows its ENDLIB, which
`//framework_tests/private:gds_round_trip_test` holds on every block's GDS;
another isn't. A reader takes the hierarchy as the file has it, each structure
once and a reference by its structure's name (`Library::indices`), as the GDS
view draws through it. Reading refuses a file that breaks the grammar, naming
the record and its offset: a record type that the format hasn't, a data type or
a payload's length that its type hasn't (FONTS is four fields of 44 bytes), a
record out of its place or repeated where it comes once, MASKs after an
archive's FORMAT, 0, or none after a filtered file's, 1, or another FORMAT, and
a label, a reference, a box or a node of another count of points, and a string
that isn't text or holds a NUL before its padding; writing refuses a value that
it would write as what reading refuses. The check, a program too (`gds_check`),
refuses a reference to a structure that the file hasn't, a structure that places
itself directly or through others, two structures of one name or one without, a
boundary not closed or of fewer than four points, a box not closed, a path of
fewer than two points, a path type that the format hasn't (KLayout reads one as
0), units, magnifications and arrays' counts that aren't positive, a property's
attribute past 1 to 127, its value past 126 characters or two of one attribute,
and a label past 512 characters. It accepts a polygon past one XY record, which
gdstk writes for Ledare and KLayout reads, layers past 255 and names of any
length, so that a GDS that a block supplies isn't refused for what newer tools
read. *Rejected:* the crate's own types in the API (another crate couldn't take
its place without a change to every reader); the reals as `f64` (the largest
normalized real became unwritable, and another lost its last bit, commit
7fd019eeb's review); layers as signed numbers (40000 read as -25536); strings
borrowed from the file's bytes (every reader would carry their lifetime, to save
little on files of a few MB); an array's pitches in place of its points (inexact
where the count doesn't divide them, and the file wouldn't be written back as it
was).

**Layouts are rendered to PNG by KLayout's view, with the PDK's layer
properties.** Looking at a layout is how to see why it is large or where a wire
runs, and coding agents can read images but can't run a GUI. The pip `klayout`
package's `LayoutView` renders without Qt or a display, and the PDKs' `.lyp`
files give the colours and patterns designers know from KLayout. The
descriptor's pin layers are shown even where the `.lyp` hides them, as
GF180MCU's does, so a change of the pins is visible too, and the marks that a
block's own fill draws over its whole box (`Fill.marks`) are hidden, as they
would cover the layout. Every other display property stays as the PDK supplies
it. The PDK's manifest names the file (`layer_properties`, from `ledare_pdk`'s
attribute of that name; decisions/pdks_and_tools.md), and the tool resolves it
through the manifest; the PDK's KLayout files are otherwise left out of its
targets, so of them the tool's runfiles get only the `.lyp`. The tool,
ledare/view/layout/render.py, stands beside the GDS view that is held to its
images (the next entry). Each block gets a `<block>_<pdk>_render` genrule,
tagged manual: it is cheap, but nothing checks it, and building every block's
images in `//...` would be waste. *Rejected:* drawing polygons with matplotlib
or gdstk's SVG output (own colour scheme, and SVG is not an image agents can
read); the KLayout we build from source (it is limited to `strmrun`, without the
layout view, libpng or Python); a test that writes the image to its outputs (a
render is not a check, and tests are for checks).

**A GDS file is shown by Ledare's unified layout viewer (`layout_view` +
`gds_render.mjs`), used by `<block>_<pdk>_view`, `<block>_<pdk>_gds_view`, and
the standalone `//ledare/view/layout:gds_view` CLI.** Interactive viewers live
together under top-level `ledare/view/` (as leaf consumers of domain protos,
sharing `ledare/view/common` for Declarative Shadow DOM fragments, shared
Prettier-formatted `chrome.css`, `serde_json` inline-script serialization, and
shared browser ES modules under `ledare/view/common/js/`). Every GDS view shares
one `esbuild`-bundled inline IIFE (`ledare/view/layout/js/*.mjs`, importing the
KLayout-accurate Canvas 2D renderer `ledare/view/layout/gds/gds_render.mjs`),
fed by the GDS/KLayout foundation crate
(`ledare/view/layout/gds:gds_view_library`, which reads GDS files through
`ledare/layout/gds` alone). Each block's `<block>_<pdk>_gds_view`, tagged manual
as the render is, runs the viewer in Mask-only mode (`--mask-only`) on the
block's filled GDS together with its `cells` and `circuit` metadata, hiding
Logical/Proportional controls, legend, and empty tabs while keeping **Devices**,
**Nets**, and **Ports** highlighting (including nets routed inside placed child
blocks; **Ports** lists declared port groups and ungrouped ports in schematic
declaration order, outlines split pins without collapsing them, and flags
missing finished pin geometry, leaving **Nets** unchanged and reserving any
top-level `Interface` projection for physical-interface work).
`bazel run //ledare/view/layout:gds_view` invokes the same unified viewer in
Mask-only mode on any bare GDS file, hiding the tab bar and inspector as well
when no metadata is supplied. The full layout view
([routing_view.md](../../proposals/done/routing_view.md)), `<block>_<pdk>_view`,
adds Logical and Proportional modes over the same Mask renderer. Every
standalone page holds its style, data, bundled script, and Alpine (once, after
the fragment) inline and loads nothing, so it opens from `bazel-bin` and shows
in a T3 Code reply. With `--fragment` it writes the view alone, one element for
another page to embed, without Alpine. The fragment names nothing globally: its
static `.css` (`chrome.css` + `layout_view.css`) and markup live inside an open
Declarative Shadow DOM (`<template shadowrootmode="open">`, with a `.shell` flex
container inside the shadow root so host resets such as `div { display: block }`
cannot collapse the stage) so viewer styles never leak out and host resets never
leak in while `:root` theme CSS variables inherit across the shadow boundary;
dynamic `innerHTML` embeds in light DOM re-insert the fragment's `<script>`
child to execute it and upgrade the shadow template (`common/js/shadow.mjs`),
while embeds inside an outer Shadow Root (where HTML5 sets
`document.currentScript` to `null`) either pass distinct `--id`s or invoke the
script bound to the exact host (`new Function(script.textContent).call(host)`);
its root id is `--id`'s or the file's name and a hash of its data and height;
its script finds that root from where it stands and defines no global; and it
sets nothing on the host's `html` or `body`. Its bar ends with the title, as the
schematic view's does: the pointer's coordinates stand before it while the
pointer is over the drawing, in room of one width whatever they hold (longer
ones reach out of it, taking none), so that the bar is laid out the same either
way and the drawing never moves; the mode's name isn't repeated there, as the
mode's buttons say it (the user, 2026-11-26). The bar keeps to one row: a title
that would not fit beside the mode and zoom controls, and would wrap onto a row
of its own, is hidden, and the coordinates' room with it where that would wrap
too. The script measures the bar's parts as they are with both shown and hides
by a class on the host (`.title-overflow`, `.meta-overflow`), at every resize;
the inspector names the layout and its PDK all the same, and the stage has the
row (the user, 2026-12-21: at a phone's width the title took a row of its own).
*Rejected:* cutting the title short with an ellipsis (a part of a name, beside
controls that then crowd it); the coordinates' room kept on a row of its own
when the title is gone (an empty row while the pointer is elsewhere, which is
always on a phone). A view of the mask alone, which holds its layout's size
there while idle, keeps its bar as it was. Canvas 2D drawing, zoom/pan/fit,
coordinate readout, and mode switching run in plain script so headless PNG
rendering (`render_png.mjs`) and hosts without Alpine (or inside an `x-ignore`
ancestor — walking across outer Shadow Roots too — honored consistently
regardless of Alpine load order) still work; the sidebar tabs (**Layers**,
**Devices**, **Nets**, **Ports** when circuit data is present, **Iface** where
the block has a physical interface or placed children with rows to list, and
**Stmts**), 2-column inspector, compact swatch tooltip, and bidirectional
`ledare:select` cross-probing (scoped by `data-probe-group`, which Bazel rules
set to `<block>@<pdk>` — e.g. `//blocks/ota:ota@sky130A` — so same-named targets
in different packages never collide, matching `schematic_view`) are an Alpine
component mounted once from `<template class="chrome">` when Alpine is present,
with every reactive property declared on the component so an enclosing host
Alpine component shares none.

**The layout and schematic viewers share Safari's trackpad pinch handler.** The
handler uses successive GestureEvent scale values to zoom about the pointer. A
touch contact keeps the existing two-finger touch handler in control, and an
active GestureEvent consumes any companion synthetic Ctrl-wheel event. Gestures
on viewer controls are prevented from zooming the browser page. *Rejected:*
relying on wheel events alone, which leaves Safari's trackpad gestures without a
zoom input.

**Block layout and Mask-only GDS pages fill the browser viewport through the
same page stylesheet as the schematic view.** The standalone block pages use the
space available for the canvas and inspector, with a 480 px minimum so short
windows can scroll. Inline T3 Code viewers stay in document flow for content
height measurement, and layout fragments retain their configured heights. An
explicit `--height` gives a fixed size. *Rejected:* applying the viewport rule
inside the fragment, where it would resize the layout tab and the Mask-only
views embedded in verification tables.

- **The data:** each structure once, with its placements, arrays included, which
  the script draws through (proposals/done/layout_in_rust.md, Decided 14).
  Geometry is in database units, and each layer's properties are values, never
  pixels.
- **Decided in Rust:** what the script would otherwise decide, so the script
  only draws what the data says. That covers each structure's bounds and the
  layers in it or below, which the script culls by, each placement's matrix,
  exact for quarter turns, a path's mitred outline, a label's anchor, and each
  layer's look. A structure's bounds are its convex hull's, which takes its
  children's hulls through their placements, so that turns through many levels
  don't grow them, nor the fit. A path of absolute width, which no magnification
  scales, is its spine and its outline's offsets, which the script outlines at
  the magnification that it is drawn at; its reach is a margin of the bounds, in
  units that no magnification scales.
- **Its encoding:** `serde_json` via `view_common::json::to_script_json`
  (escaping `<`, U+2028, and U+2029 so embedded JSON can never terminate
  `<script>`, and sanitizing non-finite geometry floats to `0` via
  `view_common::json::finite`), writing compact JSON in an element of the page
  that only the page's own script reads (`ledare/view/layout/gds/json.rs`,
  `ledare/view/layout/json.rs`). It is no file format of Ledare's (AGENTS.md,
  "Conventions"). *Rejected:* protobuf JSON (heavyweight schema overhead for
  internal canvas draw-list tuples); hand-written JSON formatters (error-prone
  escaping and duplication).
- **The script:** it draws on a canvas at the screen's pixel density, again at
  each pan and zoom (Decided 13). How an edge, a line, a fill and a label look
  is a style, which the data names (`--style`) and the script reads in one
  place. Its one style now is KLayout's, held to KLayout's render (below): edges
  on whole pixels, a layer's stipple a bit to a CSS pixel at any pixel density,
  a fraction too, so that it keeps its size at every zoom, and its frame of its
  width in CSS pixels. The stipple's phase starts at the fitted layout's origin
  on the screen, tracks pans 1:1 with the shapes, stays still during zooms so
  patterns don't swim as the origin moves, and returns to the fitted origin
  whenever the view returns to Fit (whether by `Fit`, zooming out to the fit
  floor, or resizing into fit). Pinch (trackpad, touch, or `Ctrl`/`⌘` + wheel,
  anchored in one combined transform at the final scale) and the `−` / `Fit` /
  `+` buttons zoom between the fit scale (`−` and `Fit` disabled at fit) and a
  finite upper cap (`+` disabled at the cap) bounded by both `MAX_SCROLL` CSS
  pixels of scroll range and a per-DBU pixel limit so coordinates stay finite
  and scroll gain stays 1:1 with CSS pixels. Panning stays strictly within the
  layout's fitted bounds and plain wheel/trackpad scrolling delegates natively
  to a transparent `overflow: auto` overlay with `overscroll-behavior: auto` and
  `direction: ltr` sized to the zoomed extent (collapsed to zero when fitted),
  so `scrollLeft` stays non-negative even in RTL hosts, trackpad inertia stops
  at an edge, and a fresh scroll gesture starting at an edge chains natively to
  the host page on both axes. Each layer entry shows an SVG swatch of its own
  KLayout stipple, frame (with width-scaled dashes) and X-fill (drawn with the
  frame's width and dash style when the frame is non-zero, dimmed with a
  diagonal slash when hidden, with no separate checkbox), with a
  `:focus-visible` ring on the focused swatch in both wide and compact widths.
  Below 860 px the right sidebar collapses into a compact horizontal swatch bar
  above the canvas (with 1 px dividers for `.lyp` groups) whose instant floating
  tooltip shows the hovered or keyboard-focused layer name and hidden/empty
  state without shifting the canvas (mouse clicks prevent focus so tooltips
  never stick open, and pointer entry onto the diagram keeps keyboard focus
  intact). Hovering or keyboard-focusing a visible layer in the list gently dims
  the other layers and draws that layer and its labels on top at full
  brightness. A layer's fill is one path, filled by the nonzero rule, each
  polygon wound as a rectangle is on the screen, so that two shapes that overlap
  never cancel. A solid frame strokes that path, its edges moved onto the line's
  middle; a frame a pixel wide strokes its straight outlines a hair over a pixel
  wide and its turned ones apart, at a pixel, as the canvas draws a line exactly
  a pixel wide as a hairline, whose corners it leaves a quarter short and which
  puts a pixel's ink in each column of a turned edge, as KLayout does. A frame
  in a line style draws each edge alone: a straight edge's dashes as rectangles,
  a turned edge stroked as thick as KLayout's line across its major axis, its
  dashes stretched to their places along that axis. It visits only the members
  of an array that the canvas shows, solving each row's range from the canvas's
  edges, and draws an array whose members are under two pixels across as one
  box. The data's and the script's walks of the hierarchy keep stacks of their
  own, so that no depth overflows either's. *Rejected:* a stipple anchored to
  the canvas, as KLayout's is (shapes slid over a still pattern as the view
  panned).
- **The look:** the PDK's `.lyp`, as the render's. Each block's target passes
  `PdkInfo.layer_properties_file` directly via `--layer-properties`, the file
  that the render reads; standalone invocations can pass any `.lyp` with
  `--layer-properties`. Each entry draws the layers that its source selects, in
  the `.lyp`'s order, the last on top, as KLayout draws them, so that a layer
  that two entries select, as gf180mcuD's two `IND_MK` entries select `151/5`,
  draws twice. A source selects by layer and datatype, each a number, a range or
  `*`, in the first layout (`@1` or `@*`); one of another layout (`@2` and on)
  or a layer's name alone selects nothing; and the reader refuses KLayout's
  other selectors (hierarchy levels, transformations, properties), which the
  view wouldn't apply. Groups are read as KLayout writes them, each member a
  `<group-members>` of its own, and a member's source within its group's: a part
  that it leaves `*`, the group's, as KLayout resolves it (`10/*` in a group of
  `*/5` is `10/5`). Each entry takes its name, its group, its fill and frame
  colours brightened as KLayout does, its stipple, its line style and width,
  whether it is crossed, which a turned rectangle is through its own corners,
  and whether it shows. A transparent entry's fill and frame are drawn apart and
  ORed into the view, each channel's bits, within the pixels that it drew alone,
  a pixel that it covers in part by that part, as KLayout combines them
  (`#8040c0` over `#c08040` drew `#c0c0c0` in its `LayoutView`), which no canvas
  compositing does. A layer that no entry selects is coloured by its number and
  starts hidden, as KLayout draws none once it has loaded a `.lyp`. Without a
  `.lyp`, every layer shows, coloured by its number. As the render does, each
  block's target also reads its PDK's descriptor (`--pdk-descriptor`): the
  entries that name a pin layer alone start shown, and then those that name a
  mark of its fill, which covers the block's box, hidden, so that a fill mark
  wins; a layer that no entry selects stays hidden.
- **KLayout's own patterns:** a `.lyp` names its own as `C<n>`, of order n + 1,
  and KLayout's as `I<n>`, which no file holds. The reader holds the few that
  the PDKs name: `I0` solid and `I1` hollow, as KLayout's documentation says,
  and `I3`, `I5`, `I9` and the dotted line `I1`, read from what KLayout's
  `LayoutView` draws (ledare/view/layout/gds/lyp.rs). KLayout's brightness and
  its transparency were measured the same way. A line style's pixel is as wide
  as the frame, as KLayout draws a wide frame's style.
- **Tests:** Rust tests hold the data, the JSON and the fragment's isolation.
  Rust tests also read both PDKs' `.lyp` files, every entry, and find every
  pattern that one names. Node tests hold the script on pages that `gds_view`
  wrote, in a jsdom document with a canvas that records its calls: what each
  shown layer draws and where, a reflected, magnified, turned array's members
  among them, overlaps filled by the winding at each pixel's centre, the zoom,
  the pan, the fit, the pointer's readout while it drags, a change of the pixel
  density, a chain of 6,500 placements, an array of 56 million members, two
  views in one page, a stipple's size on the screen at two zooms, a hidden layer
  drawn only once shown, and the `.lyp`'s names and groups.
- **Held to KLayout's render:** a Node test
  (ledare/view/layout/gds_view_klayout_test.mjs) draws three small files, on
  each PDK's `.lyp` and descriptor and on a `.lyp` of the test's own, with the
  script on a canvas that draws pixels (pdks_and_tools.md, "JavaScript is
  formatted ..."), and compares them with the PNG that
  ledare/view/layout/render.py writes of each, as a build action, at the same
  window and size (its `--bare` draws no grid, its `--layer-properties` takes
  another `.lyp`). The files hold rectangles in stipples on several layers, a
  transparent layer over others, a frame in a line style, a turned rectangle, a
  crossed one and a label. The window puts the layout's origin a whole period of
  every stipple from the image's bottom left, where KLayout anchors its
  stipples, so that the two fall alike. The test found, and the style now
  copies, what KLayout does that no document says: it offsets each `.lyp`
  entry's stipple a pixel down for its place in the `.lyp`'s list, groups
  counted (its `stipple-offset`, on by default); it draws each edge a row above
  where it falls and fills each pixel whose bottom left corner the shape holds;
  it draws a line w pixels wide on an edge's pixel e from e − ⌊(w − 1)/2⌋ to e +
  ⌈(w − 1)/2⌉, centred on the line a pixel wide, its odd pixel after it; and it
  anchors a line style's dashes to the screen, each pixel at its place along its
  edge's major axis: its column x plus ⌊(w − 1)/2⌋ along an edge no steeper than
  45°, else its row's height above the bottom, H − 1 − y, plus ⌈(w − 1)/2⌉, the
  style's characters w pixels each, a style that starts with a gap too (each
  measured at widths 1 to 5, on straight edges and edges turned by 30°, and as
  the view pans). Outside a band of 3.5 pixels about each edge that isn't
  straight, which the canvas antialiases and KLayout doesn't, and the label's
  glyphs, no pixel differs by more than 8 in a channel (1 at most, measured).
  Each band is held apart: its light within 35% of KLayout's; its light place by
  place along the edge within half of it, which a dash out of place breaks; and
  its light's mean distance from the edge's line within half a pixel of
  KLayout's, which an edge moved sideways breaks (within 7%, 0.22 and 0.22
  pixels on edges a pixel wide; 28%, 0.37 and 0.25 pixels on two-pixel dotted
  edges at 60°, where KLayout leaves out some dots, which the view doesn't copy;
  an edge moved a pixel sideways, 0.73 pixels or more). The label's text, which
  each draws in its own font, the canvas in the host's, is compared apart: its
  colour, and its anchor to the pixel. A wrong colour, a missing stipple, a
  stipple's wrong offset, a transparent layer under the layer that it overlaps,
  a solid or wider frame, a turned frame or two of its edges left out, a turned
  edge moved a pixel or two sideways, and a label missing, moved by 5 pixels or
  recoloured each fail it.

On a block's layout, the view draws as KLayout's render does, as far as the
comparison's files tell, though its stipples at another phase, the origin's. A
magnification or angle marked absolute is composed like any other, and a round
path end is drawn square. *Rejected:* see proposals/done/layout_in_rust.md, "Not
chosen": every shape flat; inline SVG; an enlarged image. Also rejected:
maintaining a second separate HTML/JS UI shell for bare GDS files beside the
unified layout viewer (duplicated zoom/scroll/layer chrome and diverged UX,
whereas progressive Mask-only mode serves both bare GDS files and blocks with
zero duplication); KLayout's built-in stipples copied from its source (it is
GPL, and the four that the PDKs name were read from its drawing); the PDK's fill
marks left to the `.lyp` (gf180mcuD's shows its blockages and its boundary,
which cover each block's box); a comparison of the label's pixels (the host may
have no font, and none is KLayout's); a comparison blind to stipples' phase (a
stipple a pixel off is as wrong as a wrong colour, and the window makes the
phases meet).

**The layout view draws the GDS file's text labels only where it lists no nets,
a bare GDS file's view, and in Mask it says nothing while nothing is pointed
at.** The user's decisions of 2026-11-26, on the Miller OTA's Mask view. The
labels are drawn at a fixed size on the screen, each at its place in the file,
so neighbouring pins' lay over each other and the shapes ("vssoutvdd" at the
cell's edges), and a view that lists the nets names them in its Nets tab and
shows where each is by selecting it. Not every label is a pin's: Ledare writes
its internal nets' names too, which the Nets tab also lists, and an imported
cell may hold other text, which such a view then doesn't show. A bare GDS file's
view has no other names and draws them all, so its comparison with KLayout
stands (`gds_view_klayout_test`). A layer that holds labels alone is empty where
they aren't drawn, struck out in the layers' list as any layer that shows
nothing. While idle, the inspector in Mask holds the title and the counts of
what Mask's tabs list, devices and nets, and no hint: the hint of column
headers, tracks and row badges, and the counts of frames, columns and tracks,
are of what Logical and Proportional draw. *Rejected:* the labels kept, smaller
or spread apart (more to read over a drawing that the tabs already name); a
switch for them in the layers' list (a choice more for what selecting shows
better); Logical's hint in Mask, or one of its own (it only repeated what the
tabs offer).

**The layout view calls a free item's nearest limit on a side a hard limit only
where the thing that it is ordered against can't move before the lowering places
the item, and order only where the lowering still places both, by one meaning
across and up and down: across, a contact, a pin or a row's end is a hard limit
and a column order only; up and down, a row's edge that bounds a gap is a hard
limit only where the layout pins that gap, and order only where it can still
widen (`auto`, `at_least`), as a neighbouring track is, and a row's outward
edge, which bounds no gap, is a hard limit where the lowering can't move the row
and order only where it can.** The user's decision of 2026-11-26, after reading
the view on a real block: the view called every row's edge a "hard wall", though
the lowering chooses the gaps between rows unless the layout pins them
([lowering.md](../../lowering.md), the table of choices, "A gap between native
rows"), so that a track's limit at a row moved as a neighbouring track's does,
and the view drew the two differently. A gap's mode is the rows' own statement,
`Rows.stated`, which the view's `--rows` holds and which the view reads as the
lowering does (row_places.rs's `gaps_taken`): the k-th pair of neighbouring rows
of one frame has `stated[k]`, and rows that state no gaps pin each where they
stand. A pinned gap is given at the distance that the rows' placement stands it,
from the lower row's envelope's top to the upper's bottom, as the lowering pins
and reports it (`GapTaken`), with the stated distance beside it where placement
widened it ("pinned at 160 nm (stated 0 nm)"). Which rows the lowering can move
is what its solve reads (row_places.rs's `free_rows`, `frames_free` and
`stated_gaps` and `frame_rows`): no row of a layout of one row; of more, every
row but the bottom one, or where frames stand side by side the first frame's
bottom row, which stays where the rows are placed, and what holds another row to
that one holds it in place too: within a frame, gaps that are all pinned, and
between frames the alignment, which keeps each frame's aligned row level with
the first frame's, so that a row of another frame stays where every gap is
pinned from it to its frame's aligned row and from the first frame's aligned row
to the row that stays. A row whose gaps or whose frames' alignment the view
can't read is order only, never a guessed hard limit. A procedural layout's lane
of points that no wire joins, which no track entity stands for, is named by its
node, a via, which the view marks and its arrow reaches. The legend keeps its
size: "hard limit" (the hatched line) and "order only" (the amber dashed
emphasis) replace "hard wall" and "coupled free", with no new entry or line
style. An order-only limit is marked by its colour, the amber, beside a focus in
white ("The layout view marks what is focused in one colour in every mode, ...",
below); a row that is one is marked as a track is, the row whose shapes and
header take the amber. Whether the limit is a row, a column or a track is the
inspector's sentence, which says "nearest", as the view shows only the nearest
limit on each side, not every order: "must stay below row `input`, whose gap to
row `pair` can still widen (auto)". A selected row says in one sentence what its
gaps above and below are, pinned or able to widen. The plain-text summary lists
each row's gaps and each track's nearest limits in the same words. *Rejected:*
two legend entries for a hard limit, one across and one up and down; a ●/◐/○
symbol for a track's freedom up and down; a line style for a row's edge apart
from a wire's (each a thing more to learn in a legend that is tight, where the
sentence says what the limit is); a row's edge a hard limit wherever no track
lies between (the old rule, which the gaps that the lowering widens contradict);
an outermost row's outward edge order only whatever the rows (the bottom row,
and any row of one row, never moves); every row of a frame but the first movable
(the alignment ties each frame's aligned row to the first frame's, so a free
offset isn't a row that can move); a pinned gap given at its stated distance
(placement may stand it wider, and the lowering pins it as placed).

**The layout view marks what is focused in one colour in every mode, an outline
of its shapes over the dimmed rest: gold (`#facc15`) for a net, a device, a
statement or a host's set, and white for a routing item (a track, a column, a
row, a via), whose order-only limits are amber.** The user's decision of
2026-11-26, from renders of the Miller OTA: Logical and Proportional drew a
focused net at full opacity in its layers' own colours, with only its labels
white, which read less plainly than Mask's gold outline ("the mask view's
highlight is visually more obvious"). Now a net reads alike in the three modes:
everything of one selection takes its colour, by the one function that decides
it (js/labels.mjs, `focusColor`): its shapes, vias, leaders and labels, docked
or not, a device's or a statement's box and its name's tag, and the box that
Mask draws for a focus without polygons; a statement marks the vias and rail
labels on its nets and devices as it marks their shapes (`entityRelation`,
`netInFocus`). The rest stays dimmed (`G.HOVER_DIM`): a layout is full of
saturated layer colours, so colour alone doesn't make a selection stand out, as
it does among the schematic view's white lines ("The schematic view marks by
colour, never dimming the rest, ...", schematics.md). A focused routing item
stays white, as Mask drew it already: its order-only limits are amber
(`#fde68a`), which beside gold can't be told apart at a glance. The legend keeps
its entries and line styles; it names neither focus colour. *Rejected:* gold for
every focus, its order-only limits in another colour (the legend's "order only"
is the amber, "The layout view calls a free item's nearest limit ...", above); a
gold wash over the focus's shapes (it tints the layers' colours, which say what
each shape is); the focus at full opacity without an outline, as Logical drew it
(the user found it hard to see); no dimming, as in the schematic view (the user
kept it in the layout view on 2026-11-26).

**The layout view labels every frame's rows in the right margin, and, as it
labels columns, only the rows in the viewport, the focus, its mate and its
order-only limits; a row of a frame left of the rightmost is led to from its own
frame's right edge.** The user's decision of 2026-11-26, from renders of the
Miller OTA: the core's row labels stood inside the drawing, over the rows, while
the compensation's stood in the margin, which the user reads as where row labels
belong. The leader says which frame a row is in: from its frame's edge across
the frames to its right, where the margin is docked too, dotted over a dark halo
so that it reads over their layers, and solid in the focus's colour when the row
is selected. A label is kept where its row's box meets the viewport, before the
margin spreads what it keeps, packing them up from the viewport's bottom; the
margin used to spread every row's label and then hide by where each landed, so
that a row out of view could keep a label pushed into view and one in view lose
its own. At the fitted zoom the labels may crowd and overflow: a block with that
many rows is read zoomed in, where only the rows in view are labelled. A
one-frame block draws as before. *Rejected:* each frame's labels beside it, with
room made between the frames for them (the drawing would stand its frames apart
further than the layout does, and the user named the margin first, as the
simpler, which the renders bore out); every row's label inside the drawing (over
the rows, as the core's were); hiding labels by their spread places (above).

**No name and no label of Logical or Proportional stands over the drawing at
rest but a subcell's own: every frame's tracks are named in the left margin, as
its rows are in the right.** The user's decision of 2026-12-23, from the
top-to-bottom FD OTA at a chat's width: the tracks of every frame but the first
were named on their wires, 5 px apart, the gaps between frames were written
between them, and both ran into each other. The left margin spreads the names of
all the tracks as it did the first frame's, and what has no room runs out of the
view at the bottom until it is zoomed in. A dotted leader goes from the name to
the track's own frame, or to its wire where that starts left of it or in the
leftmost frame, without the halo of the rows' leaders, as dozens would hide the
frames that they cross. Lit, it goes to the wire and stays dotted, as it lies
along the wire and would read as more of it. A gap between two frames is in the
Stmts tab, which shows it on the drawing when it is chosen, and the box around a
row and its own tracks has no caption, as the row's name stands beside it. A
subcell keeps its name, by which it is hovered. *Rejected:* a name left out
where it has no room and gap labels moved to another line, from a mock (names
over the drawing still).

**The layout view draws where a free item may stand, as far as its nearest
limits say, with no edge that means nothing: free in one direction, a strip from
one limit to the other as wide as the item, capped at each limit; free in both,
one rectangle whose four edges are its four limits, outlined; fixed in a
direction, nothing for it, the inspector saying what fixes it.** The user's
decision of 2026-11-26, from a mock, after a selected via: each direction drew a
band of its own, one dimension its range and the other a pad (24 logical units
or 650 nm either side of a node, 8 or 200 nm past a track), so that a via free
up and down only had a grey box whose width meant nothing, and a via free both
ways two boxes that crossed. Now each item has one region (scene/overlays.rs,
`range_region`), its other extent the item's own: a via's box, a column's
height, a track's length, which a strip never drawn narrower than a via's glyph
keeps visible. The region is the box of the nearest limits as the lowering
orders against them, where the item's point may stand: a necessary bound, as a
wire's width, its space, its end pads and orders that tie the two directions can
leave the item less room. A row's limit is its bound, the object `row.<name>`
that the lowering orders a track's wire against (its active rectangle), and its
envelope only where the rows give the row no bound; a row's end, a contact and a
pin are the objects that the rows give them, a track its placed line, a node its
lowered point and the cell its edge. So an item stands within its region as the
lowering placed it, in Proportional and in Mask, which
framework_tests/private/layout_view_regions_test.py holds on every block's view.
So does it in Logical, whose placement holds every order ("The Logical placement
across is solved exactly, ..." and "Logical holds every order up and down, ...",
below). The wider span across to the hard limits beyond an order-only neighbour
is drawn over the region's own extent up and down. A hard limit's line spans the
region's other range where the item is free both ways, the edge that it bounds,
and otherwise the length that it had. An arrow stands where it stood, and across
a strip's narrow dimension it is kept on the screen by the viewport while the
item is, not by the strip's width. A fixed direction already said what fixes it
("Across: stands on …", "Up/down: on …", "At the cell's … edge"), so the
inspector is unchanged. *Rejected:* a band per direction with its pad (the
user's question, what the left and right edges mean); the pad kept only for the
strip (an edge that means nothing, however thin); a rectangle in Logical alone
(Proportional and Mask draw the same overlay); the region called an outer bound
with its item outside it (an outer bound can't exclude where the item stands); a
row's limit at its envelope (it reaches past what the lowering orders against,
and stood items outside their own regions).

**Hovering or pinning an item of a diagram's `left_to_right` or `top_to_bottom`
draws the whole list as one thin line along its direction with a tick at each
item, in the amber of "order only" over a dark edge: no name, no number and no
arrow, so that a hover never shows more labels than without the list.** The
user's decision of 2026-12-23, from mocks beside a prototype that put a numbered
name at each item and an arrow between each two: its labels were overwhelming,
and an arrow's head on one side of a list read as if it meant more than the
order. The line stands beside the items and its ticks reach to them, longer
where an item stands in another column; the hovered item's tick is white,
thicker, and passes the line. The list's other items light as an order-only
limit does (`EntityItem.listed`), but for a mirror mate, which stays blue, and
no header of theirs is kept on the screen for it. They are drawn over the
leaders of rows and tracks that cross them. Where the nearest limit is the
item's neighbour in the list, or the track or column that holds the neighbour,
the line stands for it and its arrow and label go; Mask, which shows no single
via, draws no line, keeps the arrow and lights what it points at. The inspector
says it in words, "2 of 5 in `top_to_bottom(...)`", with the item picked out.
The line takes the side and the distance where it hides the least, vias most,
then columns or tracks that it would run along or its ticks cross, a lit one
above all (js/draw_lists.mjs, `hides`), and off the names that stand docked at
the canvas's edge, and the labels that stay are placed clear of it, of its ticks
and of the list's items. An item in several lists draws a line for each, side by
side. The expansion records the lists beside the graph
(`Expanded.ordered_lists`), as the graph's orders are of two items each and
leave out what others give. An item is where the graph or the rows hold it: a
via; the pin where it lands on a cell's pin, or the junction where a column
joins a track on one metal, which have a small diamond of their own for it and
are hovered nowhere else; a column, a wire or a track around its nodes, hovered
by its column's or its track's header, with its tick at its middle or, where the
line passes it, across it; and contacts, each with a tick and an outline, whose
list is hovered by its column. The legend has an entry, "list", for which its
entries' gap went from 9 to 8 px, so that it stays one row at 728 px. A list
that nobody wrote, what `rows` and `columns` imply and what the solver chose,
stays a nearest limit, as it is a partial order; and so do a script's orders,
which its expansion doesn't record as lists. *Rejected:* numbers without names
at the ticks (each has to be looked up); a band behind the items (it covers the
wiring that they join); the items lit alone (it reads as any other highlight);
the line on the items themselves (it covers their column).

**The Logical placement across is solved exactly within its model: every order
of the view's inputs, every mirror relation, every fixed place's side and the
fixed places' order hold in it, or the view's summary names inputs that can't
hold together in the model, and nothing else is reported; so every free item
stands within its region.** It follows from the user's decision of 2026-11-26
that the region is where the item may stand (above), which the Logical placement
broke, and from three reviews of the fix. The model (logical/order.rs): each
order puts `a` left of `b` by a gap of at least 0, at its Logical gap (a
routing's order by its kind, a slot's ends at 0, a row's contacts in the order
in which they stand at the contact pitch and a transistor row's stacked contacts
at one x, a row's ends beyond its contacts, a passive row's width, the frames
apart); a place that the layout fixes stands on the side of the axis where it
stands (on the axis within 1 nm of it) and left of every fixed place whose
estimate stands more than 2 nm right of its own, ties included; a mirror pair
stands mirrored and apart, and a place that is its own mirror image on the axis;
any other place stands on the axis or off it by at least its least distance, and
no distance from the axis has an upper bound. A row's contact on the axis is its
own mirror image, and one off it pairs only with another contact off it. A pair
mirrored about another correspondence's centre than the view's axis is two free
places to the placement (no one axis mirrors it); the inspector and the
highlighting still read it as a pair. The solve: the places that the inputs hold
on the axis first, those in one cycle of gap-0 orders with a place on the axis,
each place's mate counting as its negation; then the other places' sides as a
2-SAT (a fixed place's and its mate's side known, a free place's or a free
pair's a variable, an order a clause), by unit propagation and each variable
tried at its estimate's side, the other where that fails, which finds sides
exactly when they exist and otherwise names the orders on the two implication
chains that contradict; then the distances, a pair's two places one distance, as
difference constraints and an order across the axis as a lower bound on a sum,
by a longest-path solve whose positive cycles are cycles in every choice of
sides, each named by its orders and the mirrorings in it. A place that may stand
on the axis but isn't held there can always stand off it, so the 2-SAT loses no
placement. What the inputs leave open, the estimate's order of the places
outward and a pitch between neighbouring columns, follows each half's own
topological order of the hard constraints, ties as the estimate's order on that
half; the two halves are solved apart and each place takes the larger of its two
distances, which keeps every constraint, as both lower bounds and sums hold for
the larger. So the solve moves a place only in a view whose inputs the halves
solved apart broke (commit 0f4a26b77's description counts the views, and what
each broke). A final check of the result reports anything of the model that
doesn't hold and isn't named. Tests: a seeded property test checks 20,000
instances drawn from placements (places on the axis, pairs, fixed and free
places, ties and zeros, orders of gap 0 and more, on one side and across), which
must place with no conflict and keep the model, and 5,000 random ones against a
search of every whole-number placement, where a conflict is reported only where
the search finds none; framework_tests/private/layout_view_regions_test.py holds
the regions, the pairs, the contacts (from the drawing's own rectangles and the
summary's count) and no conflict on every block's view. Left as they are: a free
pair that no order puts on a side takes its estimate's side, which can be the
other side than the lowering's; a slot's column may stand on the slot's end, as
the slot's order has gap 0; frames' boxes, drawn around their rows and columns,
may overlap where a frame's place isn't ordered against its neighbour's (as on
the Miller OTA). *Rejected:* the halves solved apart and ordered by the estimate
alone (it lost orders the estimate reversed and moved places past their limits);
one order for both halves (it moved places that no constraint asked to, where
the halves took ties differently); sides by a count of the estimate, and a
greedy repair of sides (they left pairs unmirrored, or called a satisfiable
input contradictory); every free place forced off the axis (it called a place
that gap-0 orders hold on the axis contradictory); the fixed places' order
between neighbours only (it lost relations across ties); a fixed pair on one
side taken as two places (it dropped a mirror relation unreported); the order of
the places chosen before the contacts' and the frames' orders constrain it (it
reversed a row's contacts); an order of a cycle dropped silently (a place drawn
where its inputs say it can't stand, unexplained); the solver's own adjacencies
reported as conflicts (a report must be a contradiction of the inputs).

**In Logical, the rows of a diagram's frame that has tracks or columns stand in
the order in which they are placed, each below the last track above it or above
a row over it.** A track is above a row here where an order, an escape or a
piece of a column puts it there. The rows come from the top down (placed.proto's
`Rows` and `Frame`), and a diagram's expansion orders a track against its
nearest row on each side alone, so a row under another row has no track of its
own above it. The view took such a row for one with no track above it and stood
it at the top of its frame, in 8 of the 59 views of the blocks, the Miller OTA's
among them. framework_tests/private/layout_view_regions_test.py holds the rows'
order on every block's view. *Rejected:* sorting a diagram's rows by their
placed heights and the tracks among them by their lowered ones (Logical shows
what the text and the rows give, before the lowering chooses).

**A script's Logical view stacks each frame apart, its rows by their placed
heights, and stands a lane by the rows that it is ordered against or escapes
to.** A script has no index of its frames' tracks, so the view finds its lanes
from the graph and gives each to one frame: that of most of the rows that it is
ordered against or escapes to, or else the one whose rows it runs over. A row's
own lane, one that escapes to the row and that no order holds against it, stands
next to the row, on the side that it escapes to, as far as the orders let it.
Any other lane stands, as far as its orders with other lanes let it, right below
the lowest row above it, or where no row is above it, right above the topmost
row below it. It went to the top of its frame there, where it read as standing
outside a rail that nothing orders it against (the double tail's `clkb`, which
the lowering stands under `vdd_top`). A lane that no row bounds stands at the
top, or by the lowest lane above it. Two lanes of one frame that an order
relates keep it, through a row or a lane of another frame too. What no order
says of two lanes of a frame, the view chooses frame by frame, each frame's
choice with those before it, so that all of the stacks can hold the orders
between the frames together ("Logical holds every order up and down, ...",
below). Between two rows, where no order says, a row's own lanes stand next to
it and the others outside them, as the box drawn around a row and its lanes
takes in what stands between. *Rejected:* one stack for all frames (rows of two
frames that stand side by side would be drawn one over the other); a lane in
each frame that it crosses (it is one line, at one height).

**Logical holds every order up and down, between two frames too: the graph's
orders, the order in which a column's pieces join its lines, and the one height
of a straight run that lands on two frames; or the view's summary names inputs
that contradict each other. No two runs of different lines lie on each other,
and what no order parts stays together.** The user's decision of 2026-12-23.
Each frame was stacked from the bottom on its own, which broke 66 of these
constraints, in 6 of the blocks' 63 views, those of the FD OTA's two diagrams
and of the Miller OTA: a column passed a line of another frame and turned back
to it, and a wire ran up a frame to reach a pin beside it. The frames that these
constraints relate are now placed together (logical/heights.rs). Every
constraint is a least difference of two heights: a line stands above the next of
its own frame by at least the gap that the frame's stack gives, and a thing
above one of another frame by what two tracks of one channel keep. So a line can
stand between two lines of another frame, whose gap grows for it, which moving
whole frames can't do. A longest path finds the least total height that holds
them all, or else a cycle, which is a contradiction of the inputs: the summary
names it, and the view leaves out one of its orders. A pin is read at its own
place in its row and not as the row, since a row of cells is as high as many
tracks and can have a track of another frame beside it. An order between two
things of one row is neither held, counted nor reported, as the row's own
drawing places both.

Some of what is asked holds only while no cycle runs through it, and gives way
in this order: at the least total height, that each gap of a frame stays as its
own stack has it, so that a line stays by the lines that it belongs with; then
that two runs which would lie on each other stand apart, as they stand or else
the other way round; that heights which `align_lines` promises are equal, and
the middles of two things on one run, which still meet; the heights within a
row; and the gaps between a row and its own tracks and between cells that abut.
Two runs of different frames that pass each other across, wires or a tap row's
rail, and would stand nearer than they are drawn high have no order between them
and so could read as one wire of two nets; they are found once the places across
are known, and where nothing else parts them the frames take more height. What
room is left goes half above a line and half under it, which crowds no frame
against an end.

Frames that nothing relates stay as each one's own stack stands them, from the
bottom, and so do those of a related group whose constraints all hold there
already: 57 of the 63 views kept every coordinate. The frames' names stand
together under the drawing and within its width, on as many lines as they need,
as a frame can end beside the middle of another, where its name would lie over
the wiring. Tests: random orders, where a conflict is reported exactly where
they make a cycle; framework_tests/private/layout_view_regions_test.py holds on
every block's view that the view counts no order that it doesn't hold, and from
the page's own places that each column's joins keep their order and that no two
nets' wires lie on each other. Left as they are: a frame's own track that lands
on a pin of the same frame may stand off it, as the frame's stack draws its
tracks beside its rows; and a free track's nearest limits are still those of its
own frame. *Rejected:* each frame moved whole, as centred on the tallest (it
can't stand a line between two of another frame); each line at its lowest place
(the room would all lie at the top); each line midway between its lowest and its
highest place with no gap held (it parted tracks from their rows where nothing
needed it); the lowered heights as they are (Logical shows what the inputs give,
before the lowering chooses).

**A host page drives the layout view's focus through
`root._layoutView.focus(spec)`, embedding the layout fragment as the
verification view does rather than adding a findings panel inside `layout_view`
or linking its scene as a library.** Sign-off views embed
`<block>_<pdk>_gds_view`'s fragment beside a findings list and highlight each
finding on the finished layout through one JS method, `focus(spec)`
(`focus(null)` to clear), keeping Mask mode's existing fade (`HOVER_DIM`), gold
outline (`#facc15`) and blue mirror-mate grammar (`#93c5fd`). A focus spec may
combine top-level `nets`, top-level `devices` and instances, a Ledare `layer`
name (filtering the nets' shapes to that layer, or highlighting the layer alone
when no nets or devices are given; when given with devices alone it reports in
`missing.layer` while keeping the devices shown, since device `maskPolys` carry
only body layers such as `diff`/ `poly` rather than cuts or routing metals),
top-cell `boxes` in nm, `cellBoxes` in a cell's own nm frame (transformed to
every placement of that cell), `points` in top-cell nm, and `reveal: true`.
Explicit `boxes` and `points` draw directly in the canvas with a dark halo under
the gold stroke, so that markers read over gold net outlines without a new
colour: the rails' leaders' technique and dark (`draw_rails.mjs`, 3 px at 0.8),
drawn wider and more opaque (5 px at 0.92), as a marker sits on gold and a
leader on the dimmed layout; coordinates outside the layout extent (plus margin)
are rejected into `missing.boxes`/`missing.points` rather than zooming to an
empty corner, and malformed specs throw a `TypeError` naming the key before
mutating state. Only top-level devices, instances and nets are addressable — a
child cell's own devices and nets are not; a placed block's device by the path
of its instances, as an item names it, `"X1/M3"`, lights up `X1`'s footprint and
reports `"X1/M3"` in `missing.devices`, while a child net goes to
`missing.nets`. Non-null `focus(spec)` switches immediately to Mask when a mask
exists (because boxes, points, `cellBoxes` and finished child-cell geometry live
in Mask's physical nm coordinates), clears the previous pin on an empty match
(so the canvas never dims to nothing or leaves a stale finding lit), and frames
explicit `points`/ `boxes`/`cellBoxes` alone on `reveal: true` (keeping nets and
devices lit as context without widening the zoom back out to the full block). A
host set focus behaves as a pinned selection: hover previews on top, clicking an
item in the side lists (or a header/via in Logical/Proportional; canvas clicks
do nothing in Mask) replaces it, and Escape / Unpin clears it; `focus` never
emits `ledare:select`, and when user interaction ends a host set focus, `root`
dispatches `ledare:focus` (`detail: null`) without broadcasting a null
`ledare:select` that would clear sibling views in the probe group. The one other
thing that the view offers a host is its embedded form,
`root._layoutView.configure({hideTitle, slimInspector})`, each a boolean that an
omitted key leaves as it is, both off unless a host asks, so that the standalone
page, the tab view's and the verification view's embeddings are as they were:
`hideTitle` hides the title badge, for a page that names the block and the
process itself; `slimInspector` gives the inspector its content's height, two
lines at least (a device's or a net's name and description, so that hovering or
pinning one shows both and leaves the canvas as it is), up to the cap that it
had, so that the canvas has the rest; holds that height while a hover or a
layer's keyboard focus changes what it says, so that a hover alone doesn't
change the canvas's size (the hold lets go when the pointer leaves, also after
an Escape or a resize made meanwhile); and frames a `reveal` again where pinning
changed the height. It refuses, before changing anything, what isn't a plain
object (an array, a Map), a key that it doesn't know and a value that isn't a
boolean (a `TypeError`), and answers the two settings. *Rejected for the slim
form:* a single line's height (hovering a device cut its description off, and
every pin of one resized the canvas). The sign-off view asks for both (the
user's decision of 2026-11-28: more of the tab's height for the canvas). To
support layer filtering and `cellBoxes` without bloating the page or flattening
nested fan-out, the scene JSON adds `topCell`, `layerIndices` (Ledare layer
names to palette indices) and top-level `instances` tuples
(`[path, cell, x, y, rotation, mirror]`), while nested cells and bare GDS arrays
fall back to a reachability-pruned, bounded walk of `mask.structures` that sets
`shown.truncated = true` if capped. *Rejected:* a sign-off findings panel built
inside `layout_view` (the layout view would have to read the sign-off table's
data and wait for every sign-off report before it could build, coupling layout
inspection to sign-off); linking `layout_view`'s scene builder as a Rust library
inside the sign-off page (the scene and GDS JSON would be built twice and could
drift from the block's layout fragment); staying in Logical mode on `focus`
(physical nm boxes, points and finished child geometry cannot be placed there);
keeping the old pin on an empty match (a findings click whose target isn't in
the scene would silently keep the previous finding highlighted); framing the
whole net alongside a point on `reveal` (on supply or wide nets such as `vss` on
`li`, the net's extent forced the view almost back to Fit and hid the point);
broadcasting `ledare:select` when clearing a host focus (a host finding isn't a
probe-group selection, so clearing it must not unpin sibling schematic and
verification views); introducing a third highlight colour for points (violates
the single gold/blue visual language; the existing dark halo solves contrast
over gold); flattening nested placements into JSON `instances` (fan-out grows
multiplicatively and requires an arbitrary depth cap, whereas the GDS hierarchy
already stores them); addressing child cells' internal devices and nets now
(instance-footprint fallback plus `cellBoxes` covers child-cell findings without
expanding the mask scene schema); a host page's stylesheet hiding the badge and
shrinking the inspector (it would reach into the view's shadow root, and the
view couldn't hold its canvas still under a hover, nor frame a reveal again when
the inspector's height changes).

**The layout view's controls are reached by Tab: its host is no tab stop, its
keys are its shell's, and a list or a row of tabs is one stop with the arrows
within.** The fragment's host element carries no `tabindex`, so that Tab goes
into the view wherever it is, standalone or embedded (the sign-off view's tab,
the tab view, the verification view); what the host's `tabindex="-1"` was for,
taking the focus on a click on the canvas so that the view's own keys (Escape, 0
to 3) are its own, is the inner shell's now, and the view owns a key event while
the focus is on anything inside it, a layer's checkbox too, which is no text
field. The order is the page's reading order: the modes and the zoom, the
sidebar's tabs (one stop, Left and Right, Home and End, switching as they move),
the open list (one stop, the arrows, Home and End over its rows; Enter or Space
pins a row, Space toggles a layer, and Left/Right collapse and expand a focused
port-group row while keeping `.pg-toggle` out of Tab order), then the
inspector's controls where something is pinned; the sidebar comes before the
inspector in the markup for that, with the grid placing them as before. While a
layer's checkbox has the keyboard's focus the inspector describes that layer, as
it did, and keeps what is pinned unpinnable there (Unpin, and a pinned device's
nets), so that Tab from the list reaches them; a pointer's hover is as before.
Escape clears a pin as it did. Where a key of the view's own removes or disables
the control that has the focus (a mode's digit rebuilding the layers' list, Fit
disabling its own button, an unpin removing Unpin), the focus goes to what takes
its place: the open list's current row, another zoom control, the open tab, the
shell; never to the page. The canvas is no tab stop at Fit, where it offers the
keyboard nothing that the controls don't; zoomed in, its scroller is one, as a
browser makes any scrolling box, and shows its focus. Every control shows its
focus, in both themes; nothing changes for a pointer, nor a pixel at rest (the
user's decision of 2026-11-28: the embedded view's controls were out of Tab's
reach). *Rejected:* the host a tab stop itself (a stop with nothing to do,
before the view's first control); every row of a list a tab stop (hundreds of
devices or nets); the keys' focus kept on the host (Tab then skips the whole
view, as it did).

**A switch of the layout view's mode is a dissolve within the physical frame, a
morph to and from Logical, or at once, and which it is follows from the two
modes' frames alone.** One table in `camera.mjs` says of each mode which frame
its scene stands in and how the scene is drawn. Logical stands in the Logical
frame. Proportional, Mask and Interface stand in the physical nanometre frame:
where a view has Proportional or Mask, Interface takes their extent (which holds
the interface's own geometry too) and their margins. The routing scene, which
Logical and Proportional draw, can be drawn anywhere between the two frames.
Mask's scene and Interface's are drawn at rest alone. The mode bar reads
Logical, Proportional, Mask, Interface: the order of their keys (`1` to `4`),
with the three modes that share a camera side by side (the user, 2026-12-21).

Among Proportional, Mask and Interface a switch keeps the scale and the position
exactly, fitted or zoomed. The three zoom to one limit, a hundred device pixels
to a database unit within the scroll range (`maxPhysicalScale`), so the mode
that a switch arrives in holds any zoom of the one it left. Logical zooms to 64
times its fit, and a morph's limit passes from the one to the other with its
`modeT`. The mode it arrives in is at rest at once, and the picture of what the
view left dissolves out over it in 160 ms, the same for each of the six pairs.
Should the camera move before the dissolve ends, the picture, taken at the old
camera, is left out.

Between Logical and any of the three the view runs one morph of 450 ms: the
routing scene is drawn between its two ends, with the same easing and camera
whichever mode stands at the physical end. A scene that is drawn at rest alone
dissolves over it as a picture, out of the morph's first three tenths on the way
to Logical and into its last three tenths on the way back, during which the
eased scene moves a tenth of its way at most. The picture that arrives is the
scene drawn at the camera the morph ends at, so the morph's last frame is the
mode at rest.

A switch that interrupts another takes what the canvas shows, where that is more
than the routing scene alone, as the picture that leaves: nothing flashes when
the modes are clicked through quickly. A switch is at once, with no frame
between, where its caller asks for that (a render to PNG, a host's focus), where
the reader prefers reduced motion, where the view has no Proportional and so no
routing scene in both frames to morph through, and to or from an Interface that
frames itself alone, in a view with neither Proportional nor Mask (the user,
2026-12-21: Mask and Logical switched at once while Interface and Logical
morphed, and layers faded between some modes and snapped between others).
*Rejected:* a frame of Interface's own in a view that has the others (the view
jumped at every switch); morphing the interface's geometry or the mask's (they
are given in nanometres alone, with no Logical place to go to); a switch at once
among the physical modes (layers appeared and vanished with nothing to say that
the camera had stayed); a rule written for each pair of modes (Mask's was
written apart from Interface's, and the two differed); a limit of 64 times the
fit for Proportional and Interface beside Mask's own (a switch out of Mask
clamped a deeper zoom).

**Between Logical and Proportional a placed child's geometry is drawn where it
stands between its two ends, never in one end's coordinates under the other's
camera.** A child's outline, landmarks, mating ends and continued routes are
given at both ends and interpolated. Its pin's polygon, pads and cuts are given
in nanometres alone: they are carried by the map that takes the pin's physical
bounds onto its box as it stands between the Logical box and those bounds. What
one end alone draws (Logical's square at an attachment, its `detail` badge;
Proportional's pads and its box around a detail) fades into the other's. A pin's
label, which the focus that lights the pin shows, is anchored where its anchor
stands, at an offset between the ones it is placed at, clear of its neighbours,
at the morph's two ends; the two placements are laid out once for a morph, under
the morph's focus, through a context that measures and draws nothing. A
selection's outlines and a host focus's markers, given in one frame alone and
tied to no pin, are drawn at that frame's end only. A pin's target under the
pointer is its polygon as it is drawn at that step, so a cavity or a notch of
the pin is no part of the target between the ends either. *Rejected:* choosing
an end's coordinates by which end the morph is nearer (halfway there the
physical polygons were drawn at twice their size, and the labels gathered at the
Logical anchors' place under a nearly physical camera, then jumped); placing the
labels anew in every frame (they hop a row as neighbours pass); the pin's box as
its target between the ends (a click in the cavity of a U selected the pin).

**The pointer's target in the layout view is chosen in an order that does not
depend on what the scene drew last, and the hovered target holds a little beyond
its edge.** Of the targets under the pointer the one hit is one that the pointer
hovers before one that a click alone reaches ("In Logical and Proportional the
pointer hovers nothing of what a placed child draws across the diagram ...",
below), then has the higher priority (a marker over the pin it sits on, a pin
over a line through it), then is the nearer, then is a marker on its own pin's
metal under the pointer (a mating seam is the attachment of both pins that meet
at it, and has a target for each), then is the smaller pin, then the pin on the
later layer, then the one already hovered, then has the earlier key. The hovered
target is hit three CSS pixels beyond its edge. A click pins what the pointer
shows hovered (the user, 2026-12-21: the hover over a seam, and over pins that
cross on two layers, changed at every pixel), and a click-only target where it
shows nothing. *Rejected:* the first target in the scene's list among equals
(the focused pin is drawn last, so the hover changed the order that chose it);
holding the hovered target against any other of its priority (a small pin inside
a large one could not be reached).

**In Logical and Proportional the pointer hovers nothing of what a placed child
draws across the diagram, which a click pins, and a child's pins are named by
the focus alone.** A hover dims the whole scene about what it lights. A child's
pins, their mating ends and seams, its landmarks' lines, its abutting edges and
its continued routes cover most of the child, so a pointer on its way across one
changed the hover at every pin and line, and the canvas dimmed and cleared with
it (the user, 2026-12-21). The same holds for the block's own rows, columns and
tracks, which are hovered at their headers and not across the diagram. Those
targets of a child are marked `clickOnly` (js/draw_children.mjs): `hitTest`
passes them over for the pointer's hover and hits them for a click
(js/draw_scene.mjs). A click pins what the pointer hovers at its place, and
where the pointer hovers nothing, the click-only target under it; over one the
cursor is the hand that a hover target shows. The child's name in its corner,
its `line_at` ticks and its `detail` badges are small marks that the pointer
reaches on purpose, and are hovered as the block's vias, free ends and edge pins
are. The name is hit where it is drawn, and a child too small to draw it keeps
its corner for a click.

At rest no pin of a child is labelled: the child shows its name in its corner,
and a violated pin that nothing feeds keeps its mark. A comparator's two buffers
held seven boxed labels each, over the pins and the wires that land on them. A
pin is labelled where the focus lights it: the pins of a child, a child's port
or a pin that is hovered in a list or pinned; every child pin on a net, or on
the net of a port of the block's, whether the port forwards the pin or reaches
it by the block's wires (a comparator's `vdd` is the block's own column, and
forwards no pin); and the pin that a hovered via lands on, which holds an
attachment of the via's net at the via's place. A pin, or a child's port, names
its own pins alone, though its net is lit with it. The labels are placed clear
of one another and of the attachments, as before. A pin under a hovered via
keeps its own colours and its label the plain one, as the via's focus is white
and the pin is not the focus ("The layout view marks what is focused in one
colour ...", above). A switch between Logical and Proportional lays the labels
out under its focus, so none appears on the way without one. Interface mode
labels every pin at rest: its scene is the block's own boundary, drawn to be
read ("In Interface mode the pointer hovers labels alone ...", below).
*Rejected:* a hover on a child's pin that lights the pin without dimming the
scene (a focus reads alike wherever it comes from, and the lists dim the scene
for the same pin); a delay before the hover (the sweep is slower than any delay
that still feels direct); the labels dimmed at rest (they covered the metal that
they name); the labels of every pin of a child whose one pin is focused (the
others crowd the one asked for).

**In Interface mode the pointer hovers labels alone, and a label stands where it
stands at rest whatever is focused.** The hover targets are the labels: a pin's
name, a landmark's badge, an abutting edge's `abut`, and a `line_at` tick with
its callout. A pin's metal, its mating ends and seams, a landmark's line and an
abutting edge's line are `clickOnly`, as a placed child's are in Logical and
Proportional: the pointer passes over them, a click pins what they belong to,
and the cursor over them is the hand. A label's target is the box its pill is
drawn in, and is hit before the metal under it.

The pins' labels are placed from what the scene holds: each label's text and
anchor, whether its pin is violated (those are placed first), and the attachment
markers, taken in the stack's order and at the size they have when focused. The
focus is no input, so a hover changes a label's colours and its opacity and
nothing of its box. Under a focus every other label stays, at 45 % opacity, and
the focused ones are drawn after them; an abutting edge's label stays at 40 %. A
focused pin whose label found no free place is named at its anchor, over the
others. The user, 2026-12-21: the hover changed at every wire on the pointer's
way, and hovering `vss.left` of a `miller_ota` moved its label onto `vdd.left`'s
place and `vdd.left`'s off it. *Rejected:* placing a focused pin's label first
(the cause of the swap: the order of placement decides which of two labels keeps
its anchor); hiding the unfocused labels of a block with more than twelve pins
(they left and came back with every hover, and a hidden label cannot be
hovered).

**A focus dims the layout view's scene only where the scene lights something for
it, and an item chosen in a mode that does not show it is shown in the nearest
mode along the bar that does.** Interface draws the block's own interface: its
pins, mating ends, landmarks and abutting edges. A device, a statement, a net
without a port, or a placed child's port or pin has nothing there, and hovering
it leaves the scene as it is; so does a selection with nothing to light in
Logical, Proportional or Mask.

One rule says what each mode shows. Interface shows what its scene lights.
Logical and Proportional show a device, a net, a port, a routing item, a
statement with a target, and a selection with geometry in their frame. Mask
shows a net, a port, a device with shapes in the mask, and a selection of the
block's own with geometry there. A statement, a routing item, and a placed
child's boundary, ports and pins belong to the routing scene: Mask lights the
nets and devices of one that is hovered or carried into it by a switch of mode,
and of a placed child no more than its parent's net.

Choosing an item from the sidebar, by its row or by a net's chip in the
inspector, in a mode that does not show it switches to the nearest mode along
the bar that does; of two equally near, to the one in the frame the view stands
in, where the camera stays, then to the one on the left. From Interface a device
or an internal net goes one step to Mask, and a statement or a placed child's
port two steps to Proportional, both at the camera the view had. From Mask a
statement goes to Proportional. From Logical an item given in nanometres alone
(a landmark, a port's pins where the port has no net) goes to Proportional, by
the morph. An item no mode shows (a diagnostic without geometry) stays where it
is, with its details in the inspector (the user, 2026-12-21: a device chosen in
Interface went all the way to Logical, past Mask beside it). A host's
`focus(spec)` given in Interface goes by what Interface draws too: a device, a
`cellBoxes` entry, an internal net, or a net or a layer alone on a layer where
Interface draws no pin takes the focus to Mask, as every focus goes from
Logical; a port's net with a pin, and boxes and points in nanometres, stay; a
name that the layout has no net or layer of stays, missing in every mode; and a
caller that names the mode itself (`preserveMode`, as a render to PNG with
`--mode` passes) keeps it. *Rejected:* a fixed order that starts at Logical (the
nearest mode keeps the camera wherever a physical mode shows the item); asking
the question in Interface mode alone (a statement chosen in Mask, or a landmark
chosen in Logical, lit nothing).

The Iface tab has no row for the contract itself: the canvas's `CONTRACT` badge
and the idle inspector state it where it is not a pass, and the row selected
nothing (the user, 2026-12-21).

**The layout view marks what fails and what is not checked, and says nothing of
a pass.** The view is for looking at a layout, and the sign-off view is where
its checks are listed with what passed. The canvas's `CONTRACT` badge and the
idle inspector's `status` tag are shown for a failure and for a missing check.
In the Iface tab a landmark's, an abutting edge's and a guarantee's row has no
badge where it passes, and an internal net check has a row where it is violated,
open to the parent, or holds a counterexample; where none has, the section has
no heading. A declaration-only interface's card and banner state the verdict
whatever it is, as they are all that such a view shows.

A port's rows leave out what the port's own row says. A feed policy row has its
status badge where the status is not its port's, and where it fails. The
`implicit_sole` row of a one-pin port is left out unless it fails, names unfed
branches, or has a status of its own. A port states its count of pins where it
is folded. A port with one required pin that has no name of its own, no policy
row listed, no unfed branches, and no `MUST BRIDGE` is one row without a
chevron: the port's, with the pin's layer as its badge and beside its name what
the pin's row would say. That row is marked as pinned where the pin is pinned
too, and a click on it then unpins. A pin that fails under a port that does not
keeps its own row. The rows left out stay selections: a host can select them,
and the inspector shows them. This holds for a block's own ports and for a
placed child's (the user, 2026-12-21: a `miller_ota`'s `ibias` said `FWD` on its
port and again on `one of core, second`, and `sole pin` under every one-pin
port). *Rejected:* dropping a failing row's badge under a failing port (of two
policies the badge says which fails).

**The layout view's lists are a tree beside the stage, a strip of top-level rows
above it where the view is narrow, and a drawer under the tabs at a phone's
width.** In the Ports and Iface tabs a port is the parent of its pins and feed
policies, a port group of its ports, a placed child of its ports, landmarks and
routes; a port with one plain pin is a leaf ("The layout view marks what fails
...", above). Beside the stage each row is indented by its depth, a guide line
runs down each ancestor's column through its chevron, a parent carries the
chevron before its row and a leaf keeps the chevron's column. Below 860 px the
list is a strip beside the tabs, and holds the top-level rows alone, without
chevrons: a row's pins, policies and attachments are in the inspector once it is
selected. Below 560 px six tabs leave a strip no room: the tabs take the
sidebar's width, and their contents are a row under them, shut at first so that
the stage has the room, opened by a tab and shut by the open tab. The Interface
tab is named `Iface`, as Statements is `Stmts`; the mode's button keeps
`Interface` (the user, 2026-12-21). *Rejected:* nested rows splayed along the
strip, each parent with a chevron pointing down at rows that stand beside it;
the drawer open at first (a third of a phone's bar and stage to a list that may
not be wanted).

**The layout view's legend shows the entries that the view's scenes hold.** Each
entry names what it explains; the script shows it where the scene has it (a
column header's freedom, a via and its cut dots, the limits, order and symmetry
that a focused item's overlays draw, the block's attachments onto its placed
children's pins on shown layers; an interface's abutting edges, landmarks, and
of its pins on shown layers their mating ends, optional access, incidental edge
metal and violations, and a private subcell cut's attachments) and hides the
rest. The routing scene's entries and the Interface scene's lie in one cell, the
mode's own seen, so the row is as tall as the taller of the two in every mode
and a switch of mode leaves the stage its size. A view whose scenes hold none
has no legend row (the user, 2026-12-21). A swatch is centred on its label: a
line's swatch is the line alone, a border on a box without height. An
attachment's swatch is the canvas's white box on a chip of the canvas's black,
with a grey rim, so that it reads on the legend's ground in a light theme and in
a dark one. Its sizes are even: a chip of 16 by 12 px with a 1 px rim, 2 px of
black around the white box and 1 px of white around its fill, so that each is
centred on whole pixels and the white is as wide on all four sides (the user,
2026-12-21: at 11 px high the white's lower edge was drawn twice as thick as its
upper). *Rejected:* a row sized to the mode's own entries (the stage, and with
it the fitted scale, would change at a switch among the modes that share a
camera); a line as the top border of a taller box (the box was centred and the
line stood above the label's mid-height); a bare white outline for the
attachment (nothing to see on a light ground).

**An attachment's cuts are the ones that land on its pin's layer, and each is
shown with its own layer.** The scene takes a parent's cut for a placed child
pin's attachment where the cut joins the pin's layer: by the cuts of the PDK's
descriptor, or by Ledare's layer names in a view built without one. Where the
checker reports the attachment, its count of the cuts stands, and a same-layer
join that it reports has none. Each cut rectangle carries its layer's name
(`cutLayers`), and the view draws the cut while that layer is shown. A cut that
names no layer, in a scene written without them, goes by the cut shapes at its
place. *Rejected:* every cut of the net that overlaps the pin (a stacked via's
`via1` cut under an `m3` pin was an attachment on it, and its `via2` cut at the
same place made the report's one cut two); finding a named cut's layer from the
cut shapes at its place (a stacked via has cuts of several layers there, and the
cut stayed while any of them was shown).

**Interface mode draws what a block offers its parent, and none of the block's
own wiring onto its children.** The attachments recorded on a block's own pins
are the block's: a via or a wire of its own that lands on the pin of a child
which the block's pin forwards, or the seam at which two children's pins meet.
Logical and Proportional draw them on the placed children, where the wire that
lands there and the child's outline are drawn too, and the legend names them
there. The block's pin lists them in its inspector, each with the child pin it
lands on. Interface draws attachments for a private subcell's cut alone: the cut
is a placed boundary, and its attachments are its parent's onto it (the user,
2026-12-21: a white box on a block's `vss` pin, with neither the wire nor the
child that explain it, read as an unexplained blockage). *Rejected:* drawing
them where the pin is selected (the selection's picture would hold a mark that
attaches nothing drawn).

**The names of landmarks whose lines end at one place are set apart across their
lines.** A landmark's badge stands at its line's end. Where it would lie on a
badge placed before it (two names for one line, as a comparator's `left_mid` and
`right_mid`), it keeps its place along the line and moves across it, a
horizontal line's badge up or down and a vertical line's left or right, to the
nearest place that clears the badges before it, the later side of two equally
near; a leader joins it to its line's end. The badges are placed in the
landmarks' own order, which a focus does not change, so a badge stays where it
is under the pointer. Every badge lies inside the canvas and is hit where it is
drawn. The lines are drawn before the badges, so that no line crosses another
landmark's name (the user, 2026-12-21). *Rejected:* the pins' label repulsion
(it moves a label along either axis, off the line that it names); spreading the
badges about the line's end (a pair's first badge would stand elsewhere than a
lone landmark's).

**A port's row marks the port that its parent must bridge, and says nothing of
one that may be left open.** `can_leave_open` holds for nearly every port, whose
branches are joined inside the block. A checked block's port for which it is
false has the badge `MUST BRIDGE`, and the badge's tip says that the parent must
join the port's branches and cannot leave the port open. An unchecked interface
states nothing of its ports' branches, and a private subcell's cut is not marked
either: its scene gives `can_leave_open` false for every port. The inspector
states `can_leave_open`, or `must bridge`, for the selected port. *Rejected:*
`OPEN-OK` on every port that may be left open (the user, 2026-12-21: noise on
every row, and cryptic).

**The layout view draws metal from the stack's bottom to its top, whichever of a
block and its children the metal is, and whatever the order of the ports.** A
layer's place is its index in the view's layers, which are in the stack's order;
a layer that the palette does not hold stands above them, in the order of the
usual names (`diff`, `tap`, `poly`, `li`, `m1` to `m6`, `capm`). Interface draws
its pins in that order. Logical and Proportional draw a placed child's pin metal
among the block's own shapes, layer by layer: the children's pins on a layer,
then the block's shapes on it, then the next layer's. The marks on the pins
(attachments, mating ends, labels, detail badges), the vias and the rails are
drawn over all the metal. Under a focus, the pins that it leaves are drawn in
full among the shapes under the veil, which dims them alike, and the pins that
it lights among the lit shapes over it, each in the stack's order. The pointer's
target does not depend on the order drawn (the user, 2026-12-21: an `m1` rail
lay over the `m3` pins of ports declared before its own and under the one
declared after, and a child's `m1` pin over the block's `m4` wires). *Rejected:*
pins in their ports' order; all of a child's pins after all of the block's
shapes.

**Multiple block view fragments are composed into one tabbed page by
`//ledare/view/tabs:tab_view`, whose tab buttons and semantic `role="tabpanel"`
wrappers sit in an open Declarative Shadow DOM while each child fragment stays
in light DOM through its own named `<slot name="panel-<i>">`; every block view
target exposes its view alone in its `fragment` output group, with full layout
views (`name_<pdk>_view`) keeping `layout_view`'s 640 px default height and
Mask-only GDS views (`name_<pdk>_gds_view`) keeping 480 px for verification-view
rows.** Putting both tab buttons (`id="tab-<i>"`, `aria-controls="panel-<i>"`)
and `role="tabpanel"` wrappers (`id="panel-<i>"`, `aria-labelledby="tab-<i>"`,
`tabindex="0"`) inside the same Shadow Root keeps WAI-ARIA tab-panel linkage in
one ID scope and gives static panels a keyboard tab stop, while projecting each
child fragment from light DOM preserves native Declarative Shadow DOM parsing,
Alpine mounting, and `ledare:select` cross-probing across tabs. For dynamic
`innerHTML` and outer-Shadow-Root embedding (where browsers leave parsed
`<template shadowrootmode>` templates inert and set `document.currentScript` to
`null`), `activateEmbeddedViews` (`ledare/view/common/js/shadow.mjs`) upgrades
and mounts nested Ledare views in document order with explicit host binding —
including `parameters-view`, `signoff-view` (and its embedded `.layout-embed`
layout view), and `.schematic-views` fixture placers inside `verification_view`.
Cross-probing tags each `ledare:select` detail with a non-enumerable
`Symbol.for` per-instance origin (`ledare/view/common/js/probe.mjs`) while
keeping string `detail.source` (`root.id`), so repeated copies of the same
fragment with the same `id` still cross-probe each other without breaking
fixture lookup or JSON serialization. The CLI accepts repeated
`--tab=<title>=<fragment.html>` inputs and supplies Alpine once after the
fragment via `view_common::html::page_with_alpine` (or omits it with
`--fragment`); every block and variant also exposes a manual per-process
`<name>_<pdk>_info_view` target that composes its available view fragments
through this CLI (blocks.md, "Every block and variant declares a manual tabbed
info view per process ..."). *Rejected:* placing child fragments inside the tab
view's Shadow Root (HTML5 sets `document.currentScript` to `null` inside shadow
trees and breaks static `<script>` discovery); relying on
`detail.source !== root.id` alone for self-event filtering (repeated GDS or
schematic fragments share an identical `root.id` and drop each other's events);
forcing 480 px onto full `name_<pdk>_view` fragments (the toolbar, legend,
inspector, and compact sidebar strip leave under 300 px for the canvas, whereas
640 px matches the inline layout view while keeping `name_<pdk>_gds_view` at 480
px so verification views stay compact and cached).

**A standalone tabbed page gives the active schematic or layout drawing the
viewport space below its tab bar.** The page stylesheet sizes a panel containing
a single drawing whose height can adapt. The page has a 480 px minimum so short
windows can scroll to the inspector. An explicit `--height` marks the drawing as
fixed. In T3 Code, the sizing rule is disabled by the same theme marker as for
the standalone drawing pages. *Rejected:* applying viewport sizing in the tab
fragment, where it could take over a page embedding the tabs, or fixing the
viewport for every tab, where it would move report scrolling away from the
document.

## Golden tests

**A golden writer emits the SPDX notice supplied by its Bazel declaration.** The
`golden_spdx` label is optional on a block or variant that sets `layout_golden`,
and on `layout_golden_test` (setting `golden_spdx` without `layout_golden` is
refused at load time). This repository supplies notices from the same license
policy that HawkEye checks. A downstream project can supply its own copyright
holder and license or omit the label to write an unsigned golden. *Rejected:*
choosing the notice from the destination path, since another project can use the
same directory names with different licensing.

**Golden hashes pin the blocks' layouts.** So that a change meant to draw the
same, such as a refactoring, a deletion of code that no layout uses, or a port,
can show that it does, golden tests draw their entries (every block's layout
from its parameters, which its layout action draws and its golden test reads,
the size variants of some blocks' layouts (framework_tests/private/golden) and
the stick cases' layouts: see the next three decisions for what they pin, and
what they don't) and put each in a canonical form (`Drawing` in `golden.proto`:
the cells, sorted by name, each whole, with every field of its geometry, so that
a field added to `Geometry` later is hashed with no change to the drawing
program's `canonical` (draw/finishing_files.rs), its shapes sorted by layer,
net, rectangle and whether G13 added them (`relaxed_strip`, which G13 checks and
`stated_metal` read to tell G13 additions from drawn shapes) and without what
drew them (`source`, checking metadata, which the checks read to attribute what
they find and GDS hasn't), its placements by name, its pins, also those of a
cell drawn elsewhere, by net, layer and rectangle, and the other repeated fields
whose order means nothing, which `canonical` names (the records and statements
that the fill, the checks and the sign-off read, such as its tap rows and G13
outcomes), by their bytes; what was drawn of each device; the bounding box; and
`describe()`). A textproto golden file in the test's package has an entry per
line: the SHA-256 of the Drawing without its description, the numbers of shapes,
pins and cells, the bounding box in um, and the SHA-256 of the description; or
the error of an entry that can't be drawn. Supplementary hashes separate the
pins, shapes and other drawing data, preserving the complete hash: each keeps
cell names and hierarchy, placement transforms affect both pins and shapes,
external GDS bytes affect shapes and its declared pins affect pins. The other
hash retains bounding boxes, device counts, dummies and the geometry's other
fields, so a pin-only change can be identified without overlooking other
changes. Adding these hashes to an older baseline reports added metadata
separately from a changed complete drawing hash. The description is hashed apart
so that a change that rewords it changes only the description's hashes, and the
others still show that nothing drawn changed; only an entry that `finish` fails
would show another error, as `finish` puts the description below what is wrong,
and none of the pinned errors is one of those. A cell's name is part of its
Drawing, as it is of the GDS, and placements name the cells they place; a
block's cells are named after the hash of their schematic's circuit
(`ota_7694ef19bb9d`, as the drawing's errors name them too), so a change to a
block's schematic, or to the circuit format, that draws the same shapes changes
every entry of the block and of the blocks that place it, each as "the drawing
differs, its facts don't", and its diff shows the schematic's change beside
them. Nothing in a Drawing depends on the order in which it was drawn or on
`PYTHONHASHSEED`, and nothing in it is a float; but the description prints
columns' positions in um with Python's `%g`, which a port has to reproduce to
match its hashes. What is hashed is the bytes that Python's protobuf writes for
the Drawing with `deterministic=True`: each message's fields in the order of
their numbers, a scalar that is 0 or empty left out and a message field written
whenever it is set, even if empty. `golden.proto` says so where a port will read
it, as protobuf doesn't promise those bytes across languages: a port writes them
whatever its own protobuf library does. An error is pinned word for word, as its
type's name and its message, with the numbers that some messages print with `%g`
(such as how far the nearest tap row is): a port has to give the same errors,
and a change that rewords one shows it as another error, both texts in the
golden file's diff for its reviewer to read. But not its places in source files,
which an edit above them moves: a Python file's line, and a schematic file's
(`.schi`, `.schi.star`) line and column, with the file's line and the carets
that its front end prints under them, are dropped, the file's name, the messages
and their values kept, so that a refused variant's `require` stays one entry
however its `.schi` file's lines move (block_golden.py, `failed`); the front
ends' own fixtures pin the rendering with its places. *Rejected:* the places
pinned too (an edit of a `.schi` file that moved its lines changed the golden of
a block's size variants). A size variant's error is pinned without the listing
of the rows that ends a placement's error, a line `Rows:` or
`Rows of frame(...):` after a blank line and the rows to the end
(block_golden.py, `without_listing`): every refused variant of a diagram on a
PDK repeats it, so a change of its wording moved each with every hash the same.
A blank line elsewhere, as between a script's `fail`'s paragraphs and its call,
keeps what follows it, and an error of a target's own parameters keeps its
listing. *Rejected:* the listing pinned (30 entries of nine goldens moved at
Commit 6e86266a7 with every hash the same); cutting at the first blank line (an
error of paragraphs would lose all but its first). A failing test names each
entry that changed and how (which facts did, or that the drawing or only the
description differs, or how the error changed, on one line with its line breaks
as `\n`, from where the errors first differ if that is past the 160 characters
shown), and writes the golden file it would write into its outputs, with every
error as its entry pins it, not shortened. The summary, also when updating,
names the entries that drew before and now fail, so accepting new errors doesn't
hide lost coverage; `--dump` writes each entry's Drawing with a shape, pin or
placement per line, so that a diff of two runs shows each one that changed
whole, with its layer and net. The crate `golden`'s tests (golden_tests.rs),
draw_finishing's of the canonical form (finishing_tests.rs),
`block_golden_test`, `golden:block_golden_test` and `golden:golden_update_test`
test the machinery itself, so that a mistake in it doesn't first show when the
golden files are needed. *Rejected:* hashing GDS bytes (they follow the order in
which shapes were added, which a refactor may change without changing the
layout, and say nothing of the fingers drawn or the rows' description); a cell's
shapes, placements, pins and dummies alone, as the Drawing had them (a change to
what the fill, the checks or the sign-off read of a cell, such as whether a
stick diagram's cell is drawn top to bottom, passed every golden, and so would
one to a field added later); sorting every repeated field of `Geometry`, also
one added later (a field whose order means something would hide a change of its
order, where one kept in its order at worst shows a refactor's reordering);
checking in GDS files (binary diffs that say nothing, of megabytes); the
drawings themselves as golden files (hundreds of thousands of lines to review,
where a hash with facts says which layouts changed and `--dump` how); hashing
only the shapes (a change to the fingers drawn or to the rows' description would
pass); one hash of the drawing and its description (rewording the description
would change the hash of every entry with rows, and the update would accept any
shape that the same change moved); pinning only an error's type (a picture that
fails for another reason, another net shorted or another rule broken, would
pass); hashing an error's message apart, as the description is (the diff would
show that an error changed, not what it says now; the description is hashed as
every entry with rows has one, of many lines, where errors are few); the orders
that a layout's lowerings took (`Layout.lowered_choices`), hashed apart as the
routing pictures' completed orders were until they went with the pictures
(proposals/done/routing_pictures.md): the cell's geometry, which the drawing's
hash pins, holds what the orders produce, so a hash of them would change every
golden that a refactor of the solve's ties churns for no geometry that the hash
doesn't pin already, and the stick cases' `orders_test` holds the orders that
the lowering takes, through `lowered_choices`; listing those orders in the
golden file (the StrongARM took 85 on gf180mcuD, and about as many at each of
its size variants, so their golden file, of 30 entries, would grow by thousands
of lines); showing only an error's first line (`Layout.finish` puts only the
cell's name there); leaving cells' names out of the Drawing, so that a
schematic's change that draws the same shapes changes no hash (the placements
would have to name their cells otherwise, and the GDS, which has the names,
would differ all the same); dumping a Drawing as `text_format` prints it, a
field per line (a diff shows the number that changed, such as `y0: 3765`,
without its shape's layer or net).

**A block's golden test is opt-in via `layout_golden`, and pins the block's own
parameters.** Setting `layout_golden = "<path>"` on `ledare_block` or
`ledare_variant` creates `<name>_layout_golden` in its package: its layout on
every PDK of its parameters, with the cells of the blocks it places, an entry
per PDK, so that a reviewer reads its diff. `<path>` is the label of a file of
the package that exists, whose name has none of a glob's `*`, `?` and `[`, which
the test reads and `--update` writes: a new golden is an empty file first
(`touch` it, then `bazel run :<name>_layout_golden -- --update`), which the
golden's parser reads as one with no entries (ledare/layout/golden/golden.rs),
as a label of a missing file fails the test's build (the user's decision of
2026-12-02, proposals/done/symbolic_block_macros.md, "Goldens");
`layout_golden_test` takes its file so too. Leaving `layout_golden` unset
(`None`) omits `<name>_layout_golden` (and refuses `golden_spdx`). Within
Ledare, pinning layouts across `blocks/` and framework tests is essential to
verify that engine refactors, ports and lowering changes preserve geometry
(`//framework_tests/private:blocks_layout_goldens_test` enforces that every
layout target in the block packages aggregated by `//blocks:lvs_tests` sets
`layout_golden`). For downstream projects that author blocks on top of Ledare,
mandatory goldens mostly add ceremony, merge conflicts and churn on normal
parameter/layout edits and Ledare upgrades when `finish`, DRC, LVS, matching,
sign-off and post-layout specs already enforce the block's engineering
contracts; opt-in `layout_golden` lets downstream teams pin specific frozen or
refactored blocks without paying the cost everywhere. Every use of a block is to
depend on a declared target with the whole suite, the spec before and after
layout, DRC, LVS, matching and symmetry (proposed in Commit d2ebd35f8), so a
size that no target declares needn't draw, and what a layout draws at such sizes
says nothing about the block. It is Ledare's to know (the next decision). A
layout that a block keeps beside its own, the StrongARM's four tracks, is a
variant's, which its parameters choose (blocks.md, "A block is its schematic,
bench and spec, ..."), whose golden is a variant's; one of another kind, the
double tail's procedural layout, is a block's of its own, whose golden is that
block's (blocks.md, "The double tail's procedural layout is a block of its own,
..."). When enabled, the test still recognises each layout's fingers
(signoff.md, "Every pinned layout golden test recognises its layouts' fingers").
*Rejected:* mandatory layout goldens on every `ledare_block` and
`ledare_variant` (high ceremony and merge conflicts for downstream block
authors); implicit opt-in by checking whether `<name>_layout_golden.txtpb`
exists via `glob` (deleting or mistyping a golden file would silently disable
the test); finding the file that `layout_golden` names with `glob`, and giving
the test none where it was missing, as the macros did until
symbolic_block_macros.md's step 8 (a symbolic macro can't call `glob`, and the
test said only when it ran that its file didn't exist yet); removing
`layout_golden` from `ledare_block` and `ledare_variant` altogether (loses the
fast path that reads the layout action's pre-drawn `Drawing` without redrawing,
and removes opt-in pinning for frozen blocks); qualifying a block over a grid of
its parameters, as a pcell is (the whole suite at every point, for sizes that
nothing uses, or a grid that claims what only its points show); keeping size
variants in the blocks' goldens, as they were (up to 86 entries a block, which
no reviewer reads, which pin no claim about the block, and whose cost took up to
16 shards).

**A golden test reads what it pins from the block's target, and a block's own
reads what its layout actions drew.** A block's golden test, which
`ledare_block` makes, and a variant's, which `ledare_variant` makes in any
package (blocks.md, "A variant is made from its block's target, ..."), draw
nothing: the block's layout action on each process (`name_<pdk>_layout`) writes
the golden test's Drawing of the layout beside its GDS, its cells and its
circuit (draw/finishing_files.rs), as only a layout being drawn knows what it
drew of each device and its rows' description, and a rule, `<test>_arguments`,
writes the test's arguments from the layouts' LedareLayoutInfo, each of the
block's, on its processes in order: the Drawing, which gives the process's
entry, and the cells and the circuit, in which the test recognises the fingers,
with each PDK's descriptor, whose MOSFET classes the fingers are held to
(`--pdk-descriptor`). So the test takes a second however long the layout takes
to draw, depends on none of the block's code and on nothing else of a PDK, and a
change that draws the same cells leaves it cached; a layout that can't be drawn
fails its action, and the test fails to build rather than pinning the error
(specs.md, "Area, power and delay"). The other golden tests draw in their
process what no layout action draws: `layout_golden_test`'s rule reads the
block's layout generator and its built parameters on each process from the
LedareBlockInfo of its `name`, so that the tests of size variants in
`framework_tests` need nothing but the target, a variant's where its parameters
choose another technique of the layout (the StrongARM's four tracks); of a block
drawn from its stick diagram or its procedural layout, the rule writes the
reference to it, `stick:` or `script:`, which the test draws it by
(references.py), as the double tail's procedural layout's. Each test gets
`@<its path in the runfiles>`, as the checks of a layout do, and `bazel run`
adds `--update` after it: a block's own, the Rust program
//ledare/layout/golden:block_golden (block_golden.rs), which reads what the
layout actions wrote, hashes, writes and words them through the crate `golden`
(golden.rs), as golden.py did, and takes the golden tests' flags
(block_golden.py's `parser`), so that golden_update runs it as any golden test;
the others, a py_test of ledare/layout/block_golden.py, which makes the size
variants of the block's parameters, which are Python messages, draws each in its
process through the drawing program, as the layout's drawer runs it
(`Drawer.draw`), recognises each layout's fingers, and hands what it drew, each
entry's Drawing or the error that kept it from being drawn, to that program
(`--entries`, golden/drawn_entries.proto), which compares, writes, dumps and
words them as for a block's own (proposals/done/layout_in_rust.md, step 12c).
The error's words are block_golden.py's (`failed`), which the Python makes of
the Python error. What is chosen when BUILD files load stays there: the test's
name, size, shards and tag, the golden file, which a glob finds, and the
processes, whose PDKs' descriptors a test that draws depends on, and which must
be the block's. A block's own golden test has a macro of its own
(`_block_golden_test`, which `ledare_block` and `ledare_variant` call), and
`layout_golden_test` makes the others, as they read different things: the
block's own the files of layout actions that only the macros that make them
name, and needs neither the block's code nor a PDK; the others the target's
layout generator and parameters, with the code and the PDKs that draw them. One
rule, `_golden_arguments`, writes both's arguments, in two modes, so that a
test's arguments are still written in one place. golden.rs reads a golden file
in the forms that its `text` writes alone, those that golden.py, which wrote the
files first, wrote: each value as `text` spells it, each field in its order,
where it may be absent, as older golden files left the description's and the
parts' hashes out, and whitespace and comments as Python's reader takes them, as
framework_tests' golden files, formatted across lines, hold them; it refuses
another form by name, and one that Python refuses too in Python's words, and
compares two entries as Python's protobuf does, a float by its bits, so that
-0.0 isn't 0.0. block_golden.rs reads the layout action's three files as every
Rust reader of the build's files does (pdks_and_tools.md), its two refusals
named. *Rejected:* golden.rs reading every form that Python's text format reads
(a port of protobuf's lenient reader, whose numbers and escapes a review found
read otherwise, for forms that no golden file holds and none writes); a block's
own golden test left a py_test until every golden test could move (it only
reads, and every block runs it); a block's own golden test drawing the layout
again, as it did (half a minute for the folded cascode, after its layout action
had drawn it); one macro for every golden test, as there was while every golden
test drew (a block's own would take its layouts' targets, which a package's
other goldens have none of, and depend on what it doesn't read); the arguments
in the test's `args`, which the macro formats from what the block's BUILD file
states, as they were (a variant's golden would have to name its block's layout
generator and files, which only the block's BUILD file states); the processes
from the provider alone (a test's dependencies are chosen when BUILD files
load); a golden test given another layout generator or a library's parameters
than its target's, for a layout that a block kept beside its own, as there was
(such a layout is a variant's now, with every check).

**The stick-diagram and procedural layouts' size variants are Ledare's tests, of
three changes.** What a layout draws at sizes that no block declares is a cheap
check that a change to Ledare draws what it drew, at many sizes, and a map of
how far a diagram draws beyond its block's sizes. So `framework_tests` pins, as
hashes, the variants of the diagram layouts and of the double tail's procedural
layout (`<layout>_size_variants_golden`, `layout_golden_test`'s `changes`). A
variant changes one `MosfetSize` field (in nested messages and repeated fields
too, not in maps), named in the entry, in one of three ways. One more finger, as
wide as the others, grows the device by a finger and changes its count's parity.
Twice the fingers, each half as wide, halves the fingers' width, which lowers
the row, and doubles the device's contacts at the same total width. Twice the
length doubles the gates' pitch, which moves every contact: the other two vary
the fingers only, so without it every variant would keep the pitch, and a
diagram whose columns line up with its contacts only at one pitch would go
unseen.

They are the three of the six changes that the blocks' goldens used to vary that
together caught everything that differed there. Of the seven layouts' 372
variants, 52 failed in six ways:

- a device that is its own mirror image with an odd number of fingers, which its
  two places can't split (one more finger only);
- a second contact of the StrongARM's `M1.d`, which its picture labels once
  (both changes of the fingers, and twice the multiplier);
- the mirror bank's other than four reference fingers, which it refuses (the
  same three);
- the double tail picture's `vdd_top` landing, for which the rail left no room
  before its dummy switches (twice the fingers, widths 3/2 and 2/3 as wide);
- its two stages' ground straps without a proven separation, at the authored
  construction's sizes then (twice the fingers and twice the multiplier);
- the OTA picture's columns, under which doubled lengths of the pair or the load
  no longer line up contacts (twice the length only).

And three of the authored construction's routes that depend on the sizes took
their other sides: the `m1` extension to a supply's landing (twice the fingers,
and either width), the feedback's branches from the axis side (all but the
widths), and the ground joints off the axis (twice the fingers and twice the
multiplier). Twice the fingers catches seven of these nine, one more finger adds
the odd count and twice the length the OTA's columns. What is lost is fingers of
an odd number of 5 nm grid steps, which only widths 2/3 as wide give, and which
changed nothing that the goldens showed; widths 3/2 as wide and twice the
multiplier caught nothing that the three don't.

The set's layouts are the OTA's and `ota_fast`'s, the low-offset OTA's, the
Miller OTA's, the mirror bank's, the preamplifier's and the resistor
preamplifier's, the StrongARM's diagram and its four tracks, the double tail's
diagram and its procedural layout, the block `double_tail_procedural`'s, at its
sizes, and the current DAC's; the procedural layout's DRC and LVS at the
variants that take its routes' other sides are framework tests too. The mirror
bank refuses both changes of the fingers, and twice the length draws it, its
shield included; so does the current DAC, of its units and its switches. The
current mirror and the inverter are sized by `Length`s and numbers, so the
changes have nothing to vary, and a test of size variants of parameters without
`MosfetSize` fields fails, as it would pin nothing; the mirror's declared
variants pin its other sizes. The voltage divider's diagram, and its procedural
layout, are of resistors only, sized by a `Length` and numbers too. The folded
cascode's picture had none: it refused other finger counts than its parameter
file's (proposals/done/routing_pictures.md, gap 20), which left twice the
length, and of that, a probe found the input pair's, the sinks' and the mirror's
contacts moved past the picture's orders, and the tail's bias devices' drawn, in
about 10 s, as each draw of it took (gap 21). *Rejected:* all six changes (twice
the entries, for nothing more that the goldens showed); two changes, one more
finger and twice the fingers (eight of the nine, every variant at the gates'
pitch) or one more finger and widths 2/3 as wide (six); varying `Length` and
number fields too (a width, a spacing, a resistor's length and a ratio look
alike to a test that doesn't know the block); combinations of changes (their
number grows as a power of the changes', and each does what its parts do);
random sizes (an entry's name wouldn't say what was changed).

**Stick-diagram fixtures pin their finished drawings through the shared golden
format.** The capacitor, crossing, dummy, frame, landing, resistor and width
families have baselines by PDK and case; frame cases also name their derived or
pinned gaps. They use the same constructions as the fixtures' physical checks
and fail if a drawing is lost, rather than accepting an error as its new
baseline. Their `layout_golden` tags let `golden_update` find them. *Rejected:*
pinning only selected gaps and orders (unasserted parts of a fixture could
change unnoticed).

**One tool updates every golden file, finding the tests by their tag.** After a
change meant to draw something else, `bazel run //ledare/layout:golden_update`,
an alias of the Rust program //ledare/layout/golden:golden_update
(golden_update.rs), finds the tests under `//...` tagged `layout_golden` with
`bazel query`, builds them at once, and runs each with
`bazel run <test> -- --update`, which writes its golden file into the source
tree through `BUILD_WORKSPACE_DIRECTORY`; the change is committed with its
golden files, so that its diff shows which layouts changed. That tree is the
main repository's, so a golden test of another module's repository, whose golden
file isn't there, is given its repository (`--repository`), and its `--update`
refuses, status 2, before it draws or writes anything, rather than write the
main repository's file at the golden's path
(//ledare/tests/other_repository_test). A new block's test, which `ledare_block`
makes and tags, or a framework test of size variants, which `layout_golden_test`
tags, is found without a list to edit, once its golden file exists, empty where
it is new (the opt-in's decision above). Running bazel inside `bazel run` works,
as `bazel run` runs its binary once the command is done and Bazel's lock is
free, and only `bazel run` gives a test the source tree to write into.
`bazel run` refuses a sharded test, and an update needs every entry, so the tool
runs each with `--test_sharding_strategy=disabled`. Target patterns after `--`
narrow it to the tests under them (a pattern after `-` takes away, in order, as
Bazel reads patterns), and the other arguments that start with `-`, such as
`--local_resources=cpu=4`, are options that go to the inner `bazel build` and
`bazel run`; `$BAZEL` names the bazel to run, such as bazelisk. A golden file
that can't be parsed, such as one that a merge of two changes to what is drawn
left conflicts in, fails its test, which says so, and `--update` writes it anew,
as the merged golden file is what the merged code draws. The build goes on past
a test that fails to build (`--keep_going`), as a block's own golden test does
when its layout action can't draw the layout: the tool updates every test that
built, then names each that didn't with the failed actions that the build's
events (`--build_event_json_file`) give as its causes, and the last line of what
each printed (a layout action's error), and fails. *Rejected:* stopping at a
build that fails, as the tool did while golden tests drew their layouts and
pinned one that can't be drawn by its error (one block's layout that can't be
drawn would keep every other golden file from being written); a script outside
Bazel (one more way of running things, which would query and run the tests
through Bazel all the same); a list of the golden tests kept by hand (a new
block's test would be missed until someone noticed); updating from `bazel test`,
or from one test of every file (a test can't write into the source tree); a
merge driver for golden files (each clone would have to set it up, and what it
merged would still have to be checked against what the merged code draws); the
tool's label moved with its program to `golden/` (every golden file's header
names the command, so each would change, and every golden test rerun).

**Budget a golden test by its entries, and one that draws by the time its layout
takes to draw.** A block's golden, matching and spec checks read the layout that
its layout action drew, so they take a second or so whatever the draw takes,
which is the layout action's, without a timeout (the folded cascode's picture
derived its gaps in 19 lowerings, about 10 s on a quiet machine, and its checks
took about a second after it, where they took half a minute each drawing it
again). So the block's `size` (`ledare_block`; a variant states its own) is
small, unless a check that reads it takes longer than small's minute allows
(netlists_and_simulation.md, "A test's size is the least whose timeout holds
four times its time at a low load, ..."). The tests that draw in their process:
a test of many size variants, which sets its own size, by that rule, and shards
(`layout_golden_test`'s `size` and `shard_count`), which Bazel spreads its
entries over before they are drawn. The metric solver keeps its budget, 20 of
CP-SAT's deterministic units ("Budget the metric solve's work in CP-SAT's
deterministic time and its conflicts, ..." in routing.md). *Rejected:*
increasing every block's timeout or weakening the solver's bound to accommodate
a larger regression suite; a setting of their own for the golden and the
matching tests (each block's checks that read its layout take as long); stating
the gaps that the lowering derives, to draw in fewer lowerings (`auto` is the
normal form; decisions.md, "Routing is authored on placed terminals, ...").

**draw_test holds each run of the drawing program to its expectation in a golden
file, which its comparison with the Python's drawing step recorded until that
step went.** Each run of the program that draw_test makes (draw/draw_runs.py) is
recorded (draw/draw_expected.py, expectation.proto) and held, after its test, to
its expectation in draw_test_expected.txtpb, named after the test and its place
among the test's runs (proposals/done/layout_in_rust.md, Follow-ups, "draw_test,
as recorded expectations"). While the Python's step stood, each run was compared
with it case by case and recorded so, and its comparison went with it, the file
unchanged but for its comparison's own tests; each case's assertions hold the
program alone, in its words. Where a case changes what the lowering's program
returned, it changes a result that that program returned live: the program's
lowering's program is a stand-in that its runfiles give it (draw_runs.py's
`stand_in`), which replays a case's changed run by its request's bytes and hands
any other request to the lowering's program itself, keeping each request and its
run, never a stored run of another's; a changed run that no request of the
program's consumed fails the case, as its change would reach nothing unseen. The
case's live run that it changes is its setting up, which bypasses the recorder
on purpose: the case's change is the run that it holds, as the Python's first
run was no expectation either. A case's rows' file is placed by the build's rows
step itself (rows/inputs.py's `placed_rows`). An expectation holds the run's
exit status; each stream whole where it is at most 512 bytes, else its SHA-256,
size and last line, where a refusal's own words stand; what it read; a
traceback's class, input and words; the drawing's state, its SHA-256 beside its
statements, devices drawn, rows, cell, lowerings and checks; the SHA-256 of each
request that it handed the lowering's program; and each file that it wrote: a
small text whole, the Drawing's devices, box and description, and the cells as
their SHA-256 beside each cell's shapes by layer, pins and placements (each by
its name, cell and transform), so that a failure says where they differ; a file
that doesn't decode keeps its SHA-256 beside why. Each SHA-256 is of the bytes
exactly as the program wrote or sent them, the drawing's state's among them,
never of a message parsed and written again, so that a change of any byte fails,
one within a path, a field written twice or one unknown among them; the
program's output is the same from one run to the next, as an update under
`bazel run` and a run under `bazel test` hold alike. Only a run's words are
normalized: the test's temporary directory and the directories that `tempfile`
made right in it, its runfiles, and the lines of draw_test.py that they name are
written as placeholders, no other part of a path, so that an expectation holds
from one run to the next and over an edit of the test elsewhere. The test takes
the golden tests' flags and is tagged `layout_golden`, so `golden_update`
rewrites it ("One tool updates every golden file, ..."); its `--update` writes
only once every test ran and passed, so that each expectation is what the test's
assertions held of the program. The test never writes into the source tree: a
difference fails it with the commands that rewrite the file, and it writes the
file that `--update` would write into its outputs. *Rejected:* the SHA-256 alone
of every output (a failure would say only "differs"); hashing the binary outputs
with the run's paths normalized (a change within a path would pass; Sol's review
of commit bfb6dec16); the text form of every output (the cells would make a
golden file of tens of MB); recording the command line (it is the test's input);
recording only once the Python drawing goes (the expectations would have nothing
to agree with when they were written); replaying the Python's stored runs of the
lowering, or a run recorded beside the golden file, once the Python drawing went
(a case's change would hold to a result that no program returned any more);
extending the shared stand-in, routing/lowering's lower_proxy, with a result's
edit (its users rewrite requests, and draw_test's stand-in replays, renames and
keeps flags of its own).

## Deferred

- **More for blocks of blocks.** Placement helpers for arrays; placing cells
  drawn elsewhere (`ExternalGds`), whose GDS the framework would read for the
  block. Simulating a parent with its blocks' extracted netlists is deferred in
  netlists_and_simulation.md, and extracting large hierarchies cell by cell in
  signoff.md.

- **Cutting a cell drawn elsewhere's polygons.** `write` refuses a cell drawn
  elsewhere with a polygon of more than 199 vertices, which gdstk cut into
  pieces ("Cells drawn elsewhere are read and written on gds/, ..."): none of
  the tests' has one, and no block supplies GDS yet. When one does, fracture
  such a polygon as gdstk did.

- **Pinning the layout test cases.** No golden test draws the layouts of the
  layout package's tests: what `rows_check_test`, `layout_test`,
  `hierarchy_test`, `check_test`, `passives_test`, `passives_check_test` and
  `primitives_test` draw. Moving them where a golden test can draw them would
  pin them too, so that a change meant to draw the same needn't compare them by
  hand.
