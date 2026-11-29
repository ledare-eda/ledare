# Proposal: the layout and its checks in Rust

Status: proposed on 2026-11-24; steps 0b and 1 built, and the first MRs of steps
2 and 3. It plans four things together: the port to Rust of the Python that
draws a block's layout, the port of the rest of `ledare/layout` and of
`ledare/signoff`, a directory structure for `ledare/layout`, which each piece
moves into as it is ported, and a view of a GDS file, which is wanted soon and
goes first. The GDS library, the view and Part A, the drawing, are planned step
by step. Parts B and C are planned by their order and their gates, and each is
detailed into its MRs before it starts, as step 7 of
[stick_blocks.md](done/stick_blocks.md) was.

The figures here were measured on 2026-11-24 at `057551313`
([Where the code stands](#where-the-code-stands) says how). Nothing was profiled
and no block was drawn under coverage, so what the drawing runs of each file is
step 1's to measure.

## Decided

01. The goal is that Ledare's production code, what a block's build runs to
    draw, check and qualify it, is no Python, so that Ledare can be distributed
    mainly as a set of binaries. Python stays where it isn't that: tests and
    their fixtures, tools that a person or an agent runs by hand, and
    measurement types, whose API is Python. This proposal takes `ledare/layout`
    and `ledare/signoff`; the other packages are later proposals
    ([What stays Python](#what-stays-python)).
02. Sign-off is in scope, as its checks are the largest readers of the layout's
    Python outside `ledare/layout`.
03. The directory structure of `ledare/layout` is in scope, and is the one in
    [The directory structure](#the-directory-structure).
04. A piece moves to its new directory when it is ported: its Rust is written
    there, and the Python that it replaces is deleted where it stands.
05. Python layout generators are deleted. No block writes one; each of Ledare's
    fixtures that does becomes a diagram or a script, or, where neither can
    state its shapes, Python of the tests' own that writes them directly, with
    gdstk as today, whichever is reasonably concise (step 1), so that `Layout`'s
    own drawing API is deleted and never ported.
06. No Python `Layout` remains when this proposal is done. Its binding to the
    Rust value (step 5) is the port's scaffold, which holds the Rust to Python's
    tests until they have moved, and is deleted with the last of them (step 17).
07. The drawing program runs the lowering's program as a process, as Python
    does. Which of the two it does matters little; running it is the smaller
    change, as the lowering stays the program that its decision says it is.
08. Sign-off's figures are not held to the Python's last bits. The sparse solver
    is a crate's, not one that Ledare writes (the repo owner's choice of
    2026-11-25), and doesn't reproduce SciPy's, which isn't feasible; a
    difference of floating-point rounding is accepted, though it leaves the port
    of those checks less than proven exact ([The method](#the-method), "The
    gates").
09. The render stays as it is: KLayout's view, driven by its Python module,
    which writes the PNG that agents read. It is a tool run by hand, not
    production code (1), its drawing is all KLayout's, and it gives KLayout's
    own look for nothing, where a Rust program would draw the stipples itself
    and be a second drawing to hold to the view's. The view is held to its image
    instead (12).
10. GDS's bytes are read and written by a crate from crates.io, not by code of
    Ledare's own, so that the format's subtleties are someone else's work that
    Ledare inherits. Ledare writes only what sits on it, in `gds/`: a cell's
    shapes to the crate's elements and back, and a check of a file's basic
    validity. It reads as well as writes, though drawing a layout needs only the
    writing, so that Ledare has no GDS library that can only write: the view
    reads a GDS (11), and the repo owner expects that a block will in time be
    able to supply its layout as a GDS, which Ledare must then read, check and
    show. Which crate is step 0a's to try ([Open questions](#open-questions),
    1).
11. A view of a GDS file is this proposal's, and goes first, as it is wanted
    soon and shares the GDS library with the port: a program that reads a GDS
    and writes one page that shows it, zoomed as KLayout zooms
    ([The GDS view](#the-gds-view)). It shows the finished layout, the file that
    goes to the foundry, as a designer expects to see it, whatever made the
    file. It is not the routing view ([routing_view.md](done/routing_view.md)),
    which shows what a stick diagram and its IR mean and is another design. It
    writes a whole page or, asked, a fragment that another page embeds.
12. Tooling for JavaScript comes with the first JavaScript, the view's script,
    in the MR that adds it (step 0c): a formatter in `//:format`, a linter in
    `--config=lint`, as every other language here has, and tests that Bazel runs
    without a display. The tests are why Node comes in: a script that no test
    runs is worth more to avoid than a dependency. So the tools are those that
    rules_lint has for JavaScript, Prettier and ESLint, and the tests run under
    Node, all through rules_js. The tests draw on a canvas that records its
    calls; on one that draws pixels, to hold the view's KLayout style to the
    image that KLayout's own render writes of the same GDS (step 0d); and in a
    browser only if something escapes both.
13. The page draws on a canvas, which its script draws again at each pan and
    zoom, so that outlines and stipples are in screen pixels by construction and
    the count of shapes costs least.
14. The page holds the GDS's hierarchy, each structure once with its references,
    which the script draws through, and not every shape flat: a filled block
    repeats its fill's cells many times, so the page stays near the GDS's size.
15. A sign-off check moves as `finish`'s did: its measuring a crate of plain
    data, the cells' message (cell.proto's Library, which the layout's action
    writes), the circuit's package and the PDK's files, which its Python calls
    through an extension until its action's program is Rust, so that its Python
    tests, which hold far more than any block's report, gate the crate. Each
    program's crates are bound by an extension of that program's own, not
    `_core` and not one for all of sign-off, so that a check's MR reruns its
    program's actions and tests and no other's, and no drawing. A rule that
    programs with different readers share, a measuring program and a test's
    judging or two measuring programs, is a crate with a binding of its own:
    holding.rs's tolerance (the crate `signoff_holding`, which every program
    that holds a value links), hazards.py's hazards, items.py's item. A binding
    is shared by every program that needs its crate, and links no crate that one
    of its readers mustn't load, so that no judge loads a measuring crate
    (verification.md, "No action's program contains a test's judging code") and
    no program the catalogue that it doesn't read; `no_target_test` holds what
    each program links, through any extension.
16. The pool's planning, its benches and the reading of its results stay Python,
    ledare/spec's and ledare/sim's, until their proposal: the lowering of a
    testbench to a deck, the raw plots, the plan's identity and the spec built
    from the block's generator are theirs, and sign-off's benches (the
    electromigration check's terminals, the hot carriers' channels, the symmetry
    calibration) are written against ledare/spec's API as measurement types are.
    A check's Rust reads what the pool gave as data, a file of what it reads,
    which the pool's Python writes (step 16c), its schema sign-off's. A planner
    that needs what the check's measurement will use asks the check's program,
    as a sweep runs it: the symmetry planner's calibration runs the symmetry
    check's program, its matched groups' comparison alone, to find which spreads
    its comparison asks for (16j), so that one comparison, the crate's, decides
    both, the planning still Python. *Rejected:* the comparison in Python beside
    the crate's (two implementations, held alike only by hand); the crate called
    through a binding (Decided 6; 16i-15 deletes them); a test that holds a
    Python copy to the crate.
17. The answers that a check reads, the PDK's filled with Ledare's estimates as
    its program fills them today, are files of the build, which ledare/pdk's
    Python writes (check_estimates.py's `filled`), scoped to their readers as
    the in-process fills are: each holds what its readers read, with the fill's
    record, in its order, that their reports name; an action that reads the
    descriptor itself, or no catalogue, keeps doing so (the voltage check's
    supply figures; the electromigration and voltage actions read no sign-off
    file); and a block's decline or override of an estimate reaches only what
    reads it today, a check's figure its test and the table, a planned
    electromigration column the planner and the pool's checks too
    (pdks_and_tools.md, "A check's figure that the PDK leaves out is filled from
    Ledare's estimate ..."). ledare/pdk's proposal ports the fill.
18. The sweep stays Python for this proposal, ledare/sweep's, a later
    proposal's. Once the checks' and the tests' judging programs are Rust, it
    runs them as processes, on files, as the build runs them, through modes that
    the programs give it: a variant's circuit alone (`measure_circuit` of a
    schematic-only sweep), matching without the build's attestations of the
    children, and the pool checks' shortfalls as `known_violations` keys them
    (shortfalls.py). Each swap gates the modes that it gives. The sign-off table
    moves to Rust by a proposal of its own,
    [signoff_table_in_rust.md](done/signoff_table_in_rust.md) (the repo owner's
    decision of 2026-11-26, ahead of a sign-off view that reads its lines as
    protobuf): a crate that links the judging crates as libraries, as no action
    runs the table, so that the judges' programs give it no mode.

## Why

Every block draws from a stick diagram or a procedural layout, and the pictures'
package is deleted ([stick_blocks.md](done/stick_blocks.md), step 7). The
drawing step is the one step of a block's layout build that still runs Python:
the front end, the rows' placement, the expansion and the lowering are Rust
programs. The standing decision already moves the layout's core to Rust in
stages ([layout_library.md](../decisions/layout_library.md#the-layout-library),
"The layout's geometric core moves to Rust in stages, ..."), and gives the
reasons that still hold: Rust's types show what Python's don't, and enumeration
and a solver need the speed. It kept three things in Python, the block APIs, GDS
writing and the tools' orchestration, when blocks wrote their layouts in Python.
No block does now.

The directory structure belongs with the port because the port touches every
file anyway. Today's tree grew a piece at a time, and its root package is both
the bottom of the dependency order and the top
([What is confusing today](#what-is-confusing-today)).

## Where the code stands

Code lines exclude comments, docstrings and blank lines. Test support
(`*_test.py`, `*_case.py`, `testing.py`, fixtures) counts as tests.

|  | Python, not tests | Python tests | Rust, not tests | Rust tests |
| -- | -- | -- | -- | -- |
| `ledare/layout` | 99 files, 28,300 lines | 190 files, 57,800 lines | 169 files, 114,400 lines | 119 files, 85,600 lines |
| `ledare/signoff` | 83 files, 22,100 lines | 65 files, 30,700 lines | none | none |
| All of `ledare` | 365 files, 73,300 lines | 414 files, 124,500 lines | 356 files, 190,800 lines | 207 files, 119,100 lines |

So this proposal covers about 50,400 of Ledare's 73,300 lines of Python that
isn't a test, and about 88,500 lines of Python tests, which are the larger part
of the work.

**What the drawing reaches.** Bazel's dependency graph of the drawing's programs
(`stick_layout`, `place_rows`, `script_layout`, `stick_declarations`,
`stick_expand`) reaches 60 Python files under `ledare/layout`, 20,800 code
lines. By this proposal's reading of each file, about 7,300 of those lines are
conversions between Python's values and messages, or wrappers of a Rust crate,
which a Rust caller doesn't need; about 13,500 are logic to port. The largest
are layout.py (3,350), relaxed_rules.py (2,060), diagram.py (1,190),
techniques.py (970), cell.py (840) and connectivity.py (520). A dependency is
not a run: the graph says which files the programs can import, not which lines
they execute.

**What is used only by tests.** A match by name finds about 370 lines of
definitions in those 60 files that no file outside the tests names. `Layout`'s
own drawing API (`route`, `wire`, `substrate_tap`, `capacitor`, `resistors`,
`abut`, `place_rows`, `place_frames`) is another matter: no block calls it, but
Ledare's fixtures under `ledare/tests` and sign-off's tests still write layouts
as Python generators, so it is used, by tests alone.

**What reads the layout's Python from outside.** 50 Python files outside
`ledare/layout` that aren't tests import it, 42 of them sign-off's. 45 of the 50
import only nine modules, the cell model: `cell`, `geometry`, `tech`, `fingers`,
`names`, `indexing`, `passive_shapes`, `rows/taps/taps` and `child_cells`, about
3,600 lines together. Five reach into the drawing: signoff/main.py
(`relaxed_rules`), guard_rings.py (`devices.primitives`), source_taps.py
(`devices.mos`, `rows.native`), sweep.py (`dummies`, `gds`) and the double
tail's inspection, which draws in its process. 122 test files outside
`ledare/layout` import it, 94 of them the drawing itself.

**What the Python leans on that Rust has no copy of.** gdstk, for writing GDS
(gds.py, fill.py) and for reading it and its booleans in the extraction;
KLayout's Python module, for the rendered image (render.py); numpy in sign-off's
electromigration, symmetry, voltage and matching checks, and SciPy's sparse LU
in the electromigration mesh.

## The method

Two ways of porting are recorded, and each fits a part of this work.

**Behind the extension, for a piece that Python still calls.** A piece becomes a
crate; its Python module becomes calls of the extension, with its functions and
types as they are; Python's tests then test the Rust, and the layout goldens
gate the step against the Python that it replaces. No logic is in both
languages. The rows' placement moved so
([rows_in_rust.md](done/rows_in_rust.md)), and layout_library.md's "A ported
piece's Python holds its Rust value and keeps its API, ..." says how a value
crosses. Steps 2 to 5 below move so, as sign-off and about 150 files of tests
and fixtures that import `Layout` call those pieces through a fine-grained API
that a program on messages can't replace.

**As a program beside the Python, for a piece with one coarse entry.** The
lowering moved so ([lowering_in_rust.md](done/lowering_in_rust.md)): written
whole beside the Python, compared with it on every request, then switched to,
and the Python deleted. The drawing step is such a piece. Its action reads files
(the declarations, the statements, the expansion, the circuit, the descriptor,
the children's cells, the parameters) and writes files (the cells, the Drawing,
the circuit as drawn, the circuit, the GDS, the choices); LVS's netlist is
written of the circuit as drawn by an action of its own, ledare/sim's
`reference_netlist`, whichever program drew it (step 6d-4a). Steps 6 to 8 move
it so.

**The gates**, for every step:

- No step moves a layout: the golden hashes of every block and fixture are
  unchanged. The one exception is step 1's conversion of a fixture from a Python
  generator to a diagram or a script, which may move that fixture's golden, its
  MR showing that the checks that the fixture exists for still hold; a block's
  golden never moves.
- Before the drawing's swap, the two programs' outputs are the same bytes, file
  by file, for every declared variant of every block on each of its PDKs, every
  subcell, and Ledare's fixtures, the failing ones too, whose error text is
  compared. The GDS is the exception, as another writer need not write gdstk's
  bytes: it is compared by what it holds, each cell's shapes by layer, its
  labels and its references, and DRC, LVS and the extraction give the same
  results on it.
- For sign-off, a check writes the same report, to the byte, for every block and
  fixture: its floats are Python's arithmetic's, written as Python wrote them
  (`python_format`), as `finish`'s checks' were, and a reduction that NumPy made
  is made in its order (the voltage check's integral of a waveform, a pairwise
  sum), held by tests on values that expose rounding. A figure from a sparse
  solve is the exception, with what follows it (matching's dense inverse of the
  solve's result): its check writes the same findings, and the figure within a
  tolerance that the check's MR states with what it measured, compared end to
  end, resistances and verdicts (Decided 8; [Open questions](#open-questions),
  2). The tables are rendered before and after
  ([Rendering the tables](../writing_a_block.md#rendering-the-tables)), and the
  MR shows each line that differs.
- Each crate has unit tests of its own, in Rust beside it, written with the
  port.

**Exactness.** The decisions and the two done proposals already say how to hold
what differs between the languages: a set's order where Python iterated one,
float rounding, integers past 64 bits, and error text word for word
(layout_library.md, "A ported piece's Python holds its Rust value ...";
lowering_in_rust.md, "Exactness"). This port follows them and adds no rule of
its own. Sign-off's linear solves are the one case that it doesn't hold exact
(Decided 8).

**Tests.** A Python test stays while the Python API that it calls exists, and
gates the Rust behind it. When a piece's last Python caller outside its tests is
gone, its tests move: a test of a function of plain data becomes a Rust test in
the crate, and a test that draws through `Layout` becomes a fixture of data, a
diagram or a script with what it expects, drawn by the program, as Stick's front
end's `check_fixtures` are. The wrapper and the tests that only repeat the
crate's are then deleted, as the rows' port deleted the wrappers that only their
tests called.

## The directory structure

### What is confusing today

- **The root package is a catch-all.** It holds 55 Python modules, 16 Rust
  crates, 62 tests and 160 targets in a BUILD file of 2,862 lines, on at least
  six subjects: the cell model, `Layout`, the checks that `finish` runs, the
  extraction and the tools' runners, the goldens, and fixtures.
- **The root is the bottom and the top.** Every other package depends on it for
  cells and rules, and it depends on most of them for `Layout`, so `devices`,
  `rows`, `taps`, `fill`, `stick` and `procedural` each form a cycle of packages
  with it. The targets form none, so Bazel accepts it, and no reader can tell
  which way the layers go.
- **`stick` and `procedural` depend on each other,** as the driver that draws
  both is in `stick`.
- **`rows` and Stick's front end depend on each other,** through part.proto, a
  subcell's part, which is the front end's file and which the rows' placement
  and `Layout` read.
- **`routing/lowering` is flat:** 48 crates and a BUILD file of 3,455 lines.
- **Test data has five names:** `testdata`, `fixtures`, `check_fixtures`,
  `cases` and `*_case.py`.

### The structure

```
ledare/layout/
  layout.bzl  README.md   the build rule and a map of the stages; no code

  gds/          GDS files, on a crate from crates.io: read, written and
                checked; knows nothing of Ledare's cells
  model/        what a layout is: geometry, cells and their library, children's
                cells as data, a subcell's part (part.proto) and the cuts'
                rules, the rules (tech), spacing, the index, a cell as GDS
  devices/      transistors, passives, contacts and vias; fingers, dummies,
                the passives' shapes, turned passives
  statements/   the statements, their checks and their messages; the choices
  rows/         the rows' placement; the tap distance; intervening rows
  subcells/     the flatten

  stick/        the diagram language alone
    frontend/
    expansion/
    search/
  procedural/   the scripts' host alone

  routing/
    graph/      the routing IR
    lowering/   the lowering, in directories by group of passes (below)

  finish/       what `finish` checks and completes: connectivity, pins, the
                techniques, latch-up, the relaxed rules with their joins, end
                pads and corners, the fill's exclusion
  drawers/      `DiagramLayout` and `ScriptLayout`, a block's layout drawn in a
                tool's or a test's process by stick/'s and procedural/'s steps
                and the drawing program, whose path its caller gives it
  draw/         `Layout` and the drawing program, for diagrams and scripts
  fill/
  extraction/   the extraction, its rules and marks, parasitics, floating
                metal, net names, the tools' runners
  golden/       the golden hashes and their update tool

  compat/       the check of mirrored value types and the extension's glue;
                emptied as Python goes (Python's formats, `float` and digits
                stand at //ledare, below it: "Where today's files go")
```

What people and agents look at stands outside it, in `ledare/view/layout/`: the
GDS view, the `.lyp`'s reader and the render, beside Ledare's other views
(layout_library.md, "A GDS file is shown by Ledare's unified layout viewer
..."). The view reads a GDS through `gds/` alone.

### Its rules

1. **A directory depends only on those above it in the list,** but `compat`,
   which a crate at any level may link. Bazel's visibility enforces the order,
   with a package group per directory, as it enforces that Stick's expansion
   depends on its front end and never the reverse (routing.md, "Stick's
   expansion depends on its front end, ...").
2. **The root holds no code:** layout.bzl, which every block's BUILD loads, and
   a README that maps the stages to the directories.
3. **Each directory is a Bazel package,** so the root's BUILD file splits with
   the code.
4. **Test data is `testdata/`,** in the package that reads it. Fixture code that
   several packages share is that package's `testing/`. `stick/cases`, a package
   of tests, and the fixture packages under `ledare/tests` stay. stick/cases'
   tests may run the drawing program as a process, a test-only data dependency
   (`draw_for_tests`), and nothing of the package depends on any other target of
   draw/, through any attribute, a link or a build's tool, which its
   `draw_dependency_test` holds (historically, step 7c-1's `_EXTENSION_LINKS`
   carve-out allowed `draw/` crates linked through the core extension until step
   17 removed those bindings and the carve-out).
5. **A crate stays one file with its tests beside it,** as today. Only the
   directories change.

### Where today's files go

Each file's home is confirmed when it is ported; this is the proposal's reading
of each module's docstring.

| Directory | From the root, unless said |
| -- | -- |
| `gds/` | new: nothing of today's moves here |
| `model/` | geometry, cell (with cell.proto), child_cells, tech, spacing, indexing, errors, abutment, gds; part.proto, from `stick/frontend`, and `cuts/` (step 9); end_pads, cut_connections, margins and cornered (step 9); row_gaps, `adjacent` from `rows/`'s `placed` (step 9) |
| `devices/` | its own files; fingers, dummies, reported_dummies, passive_shapes, turned |
| `statements/` | statements (with statements.proto), state, statements_messages, choices; its Python-visible protos (statements.proto) wait for statements.py's port, as `ledare.layout.statements` is that module until then |
| `rows/` | its own files; `taps/`, intervening_rows |
| `subcells/` | subcells; the flatten |
| `routing/graph/` | graph, graph_messages, orders, transforms, straight_runs, assistance, from `routing/`; the crate `straight_runs` waits in `routing/` for `graph_rust_proto` to be free to move, with graph.py's port (step 9) |
| `finish/` | connectivity, pinning, techniques, latchup, relaxed_rules, joined, placed_gates; fill_exclusion, from `fill/` |
| `drawers/` | new: a block's layout drawn in a tool's or a test's process, `DiagramLayout`, `DrawnLayout`, `drawn_by_program`, `read_drawn` and `run_drawing`, from `stick/`'s diagram, and `ScriptLayout`, from `procedural/`'s script_layout; `stick/`'s and `procedural/`'s edited_steps, and `stick/`'s rows_parity. It stands after `stick/` and `procedural/`, whose steps it runs, and takes no target of `draw/`, whose program its callers give it (layout_library.md, "The drawers are a package of their own, ...") |
| `draw/` | layout, layout_state, generate, references, native_ports; lowered, from `routing/`. diagram.py's and script_layout.py's steps, which `drawers/` runs, stay in `stick/` and `procedural/`, with diagram_choices; their Python drawing went, diagram.py's at its follow-up and script_layout.py's at step 17's piece 2; stick_layout went at 8c |
| `fill/` | its own files; the crate `eda`, from the root, with the next MR that changes the fill (step 9) |
| `extraction/` | extracted, extracted_marks, extraction_rules (with its proto), parasitics, verified, extraction_check, names; places, beside extracted, its move settled at its port; extraction, extract and floating deleted at 11d-2b |
| `golden/` | golden (with golden.proto), golden_update, block_golden, cornered_answers, cornered_update |
| `compat/` | python_hash and mirrored (step 9; python_hypot moved to `//ledare` in 19b, python_text and python_words deleted in 19c-4b); core_extension, rust_sources.bzl |

python_format, with its float's repr and its printable table, Python's `float`
of a str (python_float), with the digit table that python_float reads
(python_digits, unicode_digits), and the portable `hypot` (portable_hypot) stand
at `//ledare`, below every directory: ledare/circuit, ledare/spec and sign-off
read them as well as the layout, and none of them may reach ledare/layout,
ledare/signoff or ledare/spec.

`inspection` (routing/inspection.py, which the double tail's inspection imports)
stays in `routing/` until its own port settles where it goes.

Moving part.proto to `model/` removes the cycle between `rows` and Stick's front
end, and moving the drivers to `draw/` the one between `stick` and `procedural`.
A subcell's part says which devices, instances, subcells and nets a subcell's
cell owns: data about a cell's hierarchy, near children's cells as data. In
`model/` it comes before every reader (`stick/frontend`, `rows/`, `subcells/`),
so that `rows/` reaches no directory after it, and its Python binding has no
name to clash with; in `statements/` its module would clash with statements.py,
which stands at the package root until its port (step 9). The crate `cuts`, the
rules that hold a block's subcell call tree together, a crate of its own with no
dependencies, is in `model/` beside it, for the same reason: its readers, the
statements, Stick's front end and the procedural host, all come before
`subcells/`. So are four crates of finish's checks that the lowering reads too,
end_pads, cut_connections, margins and cornered: the lowering's passes and rules
come before `finish/`, which none of `routing/` may depend on, and sign-off
reads end_pads and cut_connections, so `model/` is visible to it. cornered's
licence is settled: it is written from the checks' geometry, translating none of
KLayout's GPL source (decisions/layout_library.md, "The corner check is the
decks' checks' geometry in exact integer arithmetic, ..."), and it is in
`model/`. And so is the crate `row_gaps`, which rows a gap between rows lies
between (rows/placed.py's `adjacent`), a function of the rows' frames' names
that the statements' checks read (`state`): in `rows/`'s `placed`, it made the
statements depend on the rows, which come after them.

**The lowering's directories**, settled when their moves were taken (step 9),
each a package under the lowering's, in this order (routing/lowering's
directories.bzl):

| Directory | Crates |
| -- | -- |
| `testing/` | the tests' helpers, request_testing.rs and graph_testing.rs, compiled into the tests that name them; py_random |
| `values/` | exact, shapes, routing_ir, work, conflicts, certificates, results, request, lowered_rows, placing, failures, messages |
| `solve/` | cpsat (its C++ too), metric, differences, constraints, traces; the replay and metric_expectations_update tools |
| `rules/` | spacings, raster, cut_room, cuts, via_choices |
| `passes/` | graph_order, graph_rows, graph_footprints, open_orders, keep_off, least_gaps, row_places, sides, via_rows, proofs, reading, widths, array_rule |
| `program/` | realization, assembly, passes, and the binaries `lower` and `array_conformance` |

`widths` and `array_rule`, which the first cut put in `rules/`, read
`graph_rows`, and `array_rule` `proofs` too, so they are passes. The lowering's
own package keeps its formats (its protos), its Python and its Python tests,
above every directory: a directory depends on it for its protos alone.

### What the moves cost

About 2,500 mentions of `ledare/layout` paths in code, BUILD files and comments
need checking, about 1,200 of them outside the directory, and a few hundred in
the docs. Moving a piece when it is ported spreads that over the port's MRs.
What is Rust already and well placed stays: `rows`, Stick's three packages,
`procedural` and `fill`. What is Rust already and moves without a port is the 16
crates of the root, `cuts`, `taps` and the lowering's crates, each a move alone
in an MR that changes no code (step 9).

## The GDS view

A program, `gds_view`, in `ledare/view/layout/`, that reads a GDS file and
writes one HTML page that shows it. It reads the file through `gds/` and nothing
of Ledare's cells, so it shows any GDS: a block's drawn or filled layout, a
PDK's cell, or a layout that Ledare didn't draw.

**What the page does.** It holds the layout's geometry as data and draws it as
vectors on a canvas (Decided 13), so that zooming draws the shapes again, sharp
at any scale, where an image's pixels would grow. As in KLayout, an outline
stays a pixel wide and a stipple keeps its size on the screen at every zoom. A
reader pans by dragging, zooms at the pointer with the wheel, fits the layout to
the frame, shows and hides layers from a list of their names, and reads the
pointer's place in µm and the names of the labels. It edits nothing and measures
nothing; a ruler and a choice of which level of the hierarchy to show are later.

**How it looks.** As the PDK's layer properties say, the `.lyp` file that the
descriptor names (`klayout_layer_properties`): each layer's fill and frame
colours, its stipple, its name and whether it shows, which is the look that
designers know from KLayout. sky130A's file states its own stipples, 55 of them;
gf180mcuD's names three of KLayout's built-in ones, and sky130A's one, which
aren't in the files, so the reader holds the few that the PDKs' files name. A
layer that the file doesn't list gets a colour by its number. Without a `.lyp`
every layer does.

**The look is a style, apart from the data.** The first style is KLayout's:
edges on whole pixels and not smoothed, lines a pixel wide, stipples. A second,
smoother one, with antialiased edges, which would sit better with the rest of
what Ledare draws, is not built now, and nothing built may rule it out:

- the page's data holds the geometry in the layout's units and each layer's
  properties as values, never pixels or a look worked into them;
- how an edge, a line and a fill are drawn is the style's alone, which the
  program names (`--style`) and the script reads in one place, so that a second
  style is an addition and no rewrite;
- the canvas is drawn at the screen's own pixel density, which either style
  needs to look right;
- the render's PNG stays KLayout's, in KLayout's look (Decided 9). A smooth
  image, if one is wanted, is the page's own drawing saved, or a drawing in Rust
  by tiny-skia, which Ledare has already, as the schematics' render makes its
  PNGs with resvg.

**One file, no server.** The page has its style, its script and its data inline
and loads nothing, so it opens from `bazel-bin` in a browser and shows inline in
a T3 Code reply, which takes a page by its path. That frame is as wide as the
reply and at most 2,000 px high, and refuses a height in `vh` or `100%`, so the
page's view has a fixed height in pixels. HTML given inline there is capped at
512,000 characters; whether a page given by its path is too is step 0c's to find
out. The page holds the GDS's hierarchy (Decided 14), which keeps it near the
GDS's size, and step 0c measures the largest block's page against what T3 Code
shows, as no block's shapes were counted for this proposal.

**A page or a fragment.** With `--fragment` the program writes the view alone,
one element with its style, its script and its data, and no `<html>`, `<head>`
or `<body>`, for another page to embed: a report, a page of several layouts side
by side, or a reply's own HTML. The whole page is that fragment in a page's
skeleton, so there is one view and not two. A fragment must stand beside others
and beside its host's own content, so it names nothing globally: its style
applies under its own root element alone, whose id the program derives from the
file or takes (`--id`), its script finds that root from where it stands and
keeps its names to itself, and it sets no style on the host's `html` or `body`.
It takes the host's width and its own fixed height, which `--height` sets.

**How it is run.**
`bazel run //ledare/layout/view:gds_view -- <file.gds> --output=<page.html>`,
with `--layer-properties=<file.lyp>`, for any file; and a target for each block
and PDK, `name_<pdk>_gds_view`, tagged manual as `name_<pdk>_render` is, of the
block's filled GDS with its PDK's `.lyp`.

**What holds it.** The reading of the `.lyp` and the page's data have tests in
Rust, on small GDS files in `testdata/`, as has the fragment: that two of them
in one page share no id. The script is a file of its own beside the program,
which the program puts in the page; it is formatted and linted as Decided 12
says, and kept small, a loop that draws what the data says, with every decision
made in Rust.

The script has tests of its own, which Bazel runs under Node, with no browser
and no display, in `bazel test //...`. They give the script a page's data and a
document and canvas that stand in for the browser's, and hold:

- what it draws: for a small GDS, the shapes of each shown layer, in the layers'
  order, at the places that the zoom and the pan give, and none of a hidden
  layer;
- how it zooms: that the point under the pointer stays under it, that an outline
  stays a pixel wide and a stipple its size, and that a fit shows the whole
  layout;
- what the pointer reads, in µm, at a place of the page;
- that two fragments in one document draw and answer each to its own.

What stands in for the browser (Decided 12): a canvas that records the calls
made on it, a few lines of the tests' own, and a document of a library such as
jsdom for the pointer's events and the layers' list. It holds what is drawn and
where, which is every check above, and nothing of how a browser paints it. Once
the `.lyp`'s look is in, a canvas that draws pixels joins it (step 0d), a
package that implements the canvas for Node with a rasteriser built in, so that
a test compares the script's pixels, in its KLayout style at the render's window
and size, with the PNG that KLayout's render writes of the same GDS: the
reference for the look that the style copies. It brings a native binary from npm
for each platform, and KLayout's rasteriser and the package's need not agree to
the pixel, so the comparison has a tolerance.

**The script's tools.** rules_lint, which Ledare's formatting and linting
already run through, formats JavaScript with Prettier and lints it with ESLint,
and the pinned version, 2.9.0, has both. They and the tests bring what Ledare
has none of today: rules_js, a Node toolchain that Bazel fetches, and an npm
lockfile, pinned as the Python packages and the crates are. The tests run by
Node's own test runner, with no framework. None of this was tried for this
proposal; the first MR of step 0c is where it is.

## Steps

### First: GDS and its view

These depend on no other step, start at once, and run beside Part A.

- **0a. The crate.** One MR tries the candidate crates on the same test and
  takes one ([Open questions](#open-questions), 1): each reads the GDS that
  gdstk wrote of every block and the filled GDS that the PDK's generator wrote,
  and writes it again, and the tools that Ledare runs on a GDS, for DRC, LVS,
  the fill and the extraction, give the same results on what it wrote.
- **0b. `gds/`.** What is Ledare's on the crate: the reading of a file into
  values, its structures with their elements and references, which the check,
  the view and any later reader take; the writing of them; and the validity
  check (the records' order, each reference's structure found and no structure
  inside itself, closed boundaries, the units), a program too. One module names
  the crate, so that another can take its place.
- **0c. The view.** `gds_view`, the `.lyp`'s reader, the page and the targets
  ([The GDS view](#the-gds-view)). Three MRs: JavaScript in the build, rules_js
  with Node and the lockfile, Prettier, ESLint and a first test, on a script
  that draws one rectangle (Decided 12); the page and its fragment, with colours
  by layer number, pan, zoom and the layers' list, and their tests; then the
  `.lyp`'s look. Done when every block's filled GDS shows on both PDKs, inline
  in a T3 Code reply and in a browser, the script's tests run in
  `bazel test //...`, and its guide says how to look at one.
- **0d. The view held to KLayout's render.** A test draws a small GDS with the
  script on a canvas of pixels, in the KLayout style, and compares it with the
  PNG that the render writes of the same file, within a tolerance that the MR
  states with what it measured (Decided 12). It follows 0c and holds up nothing.

### Part A: the drawing

1. **Measure, and delete the generators.** Three parts, in order:

   - **Measure.** Draw every block and fixture under coverage, and record what
     the drawing runs of each of the 60 files. Delete what nothing runs.
   - **The fixtures.** Each fixture of Ledare's that is a Python generator
     becomes a diagram or a script, or, where it draws shapes that neither can
     state, as a fixture that breaks a rule on purpose, Python of the tests' own
     that writes the shapes directly: with gdstk where the check reads a GDS,
     and as the cells' message where it reads cells, whichever is reasonably
     concise (Decided 5). It is test code, `testonly`, and calls no `Layout`. A
     rough match finds about 100 files of fixtures and tests that name a
     generator, schematic generators perhaps among them; this part counts them.
     One MR per package of fixtures.
   - **The deletion.** `LayoutGenerator`, `layout_py_srcs` and the build's path
     for a layout in Python, then `Layout`'s own drawing API (`route`, `wire`,
     `via`, `capacitor`, `resistors`, `substrate_tap`) with the tests of it, and
     the decisions that say a layout may be Python
     ([Decisions to revise](#decisions-to-revise)). Its first part is done:
     `LayoutGenerator`, the `@layout` decorator, `layout_py`, `layout_py_srcs`
     and `layout_deps` and the build's path for a layout in Python are deleted,
     with the tests of that path, and the decisions revised. Its second part is
     done too: `via`, `route`, `wire`, `column`, `substrate_tap`,
     `capacitor_unit` and `diode` are deleted with the tests of them, the
     properties that those held of what stays tested on what stays. Its third
     part closes it: `resistors`, `capacitor` and `Devices` are deleted,
     fill_exclusion_test's mirrored capacitor now the crate `fill_exclusion`'s
     Rust tests, on the shapes that `capacitor` drew. `abut` stays, which the
     drawing step calls, and `add` and `pin`, which only layout_test's tests of
     them call, as !1187 left them.

   Done when no layout is a Python generator and the port's size is a measured
   list of files and functions. Done.

2. **The cell model,** in `model/`: `Cell`, `Shape`, `Pin`, the library's
   reading and flattening, children's cells, and GDS writing, behind the
   extension with Python's API as it is. The 45 files outside that read cells
   don't change. This takes up the question that layout_library.md left open,
   the Rust `Rect` as the one Python type. MRs: geometry's values and `Shape`
   and `Pin`, done: `Rect`, `Transform`, `Shape` and `Pin` are `_core`'s types,
   which geometry.py and cell.py give, and their mirrored copies are gone
   (layout_library.md, "A value type's data may be in both languages, ...");
   `Instance`, done: the extension's object, which cell.py gives, its fields its
   Rust's, each exactly of its type; `Cell`'s geometry, done: the extension's
   `CellBase`, its shapes, instances and pins each a list of its own kind, live
   as the lists were (layout_library.md, step 2); the library's encoding, done:
   the crate `cell_library` in `model/`, a cell's drawing written there and its
   records' bytes appended, its fingerprint and the library's merged sources;
   the library's decoding, done: `from_library`, its cells made of the message
   that the crate reads; the flattening, done: `Cell.flat` and `Cell.walk`, the
   extension's iterators on the crate `cell_flat`; children's cells, done as the
   cell tree with no Python: the crate `cell_tree` in `model/`, a library's
   bytes made into its cells as `from_library` makes them, with `Cell.walk`,
   `Cell.flat`, cell.py's `Nets`, the walk's placements and `flat_name`, which
   sign-off's checks (15) and step 6's program read, while child_cells.py's
   lookup by a Python generator, its arguments and its drawing in one process
   move with step 6; the records written in Rust, done: the crate
   `cell_records`, a cell's records by buffa as protobuf writes them
   deterministically and a child's cells written back as read, but for one where
   the library's merge changes a shape's source, for step 6's program, while
   `_records` writes what Python draws until step 17; a cell as GDS, on `gds/`
   (step 0b), done: the crate `cell_gds` writes the cells' message, its relaxed
   strips' unions the crate `outlines`', and the cells drawn elsewhere, read on
   `gds/` and written as gdstk held them, done.

3. **What `finish` runs,** in `finish/` and `devices/`, a crate each, each a
   function of plain data: connectivity; pinning; the rest of fingers, dummies,
   the passives' shapes and turned passives; latch-up; intervening rows; the
   fill's exclusion; the techniques' checks; the placed gates; the subcells'
   flatten. One MR for each, smallest first. Done: pinning, the crate `pinning`
   in the package `finish/`, whose group of users sets the order's rule and
   whose `dependencies_test` holds its own side, called through the extension
   with exactly the types that its Python states; connectivity's connection
   checks (`check`, `well_nets`, `floating`) and facing gaps (`notch_sites`,
   `narrow`, `unspaced`), the crate `connectivity`; dummies, the crate `dummies`
   in `devices/`, the circuit as drawn, which dummies.py's `drawn` calls with
   circuit_pb2's messages (`by_module` reads the cells, Python's until they
   move); the placed blocks' matched groups, the crate `placed_gates`; the
   fill's exclusion, the crate `fill_exclusion` in `finish/`, whose
   `FillExclusion`, `written_problem`, `bottom_plates` and `stated_areas` stay
   in fill_exclusion.py, as they read what a block states or the cell; the
   forward-biased junctions' checks, the crate `latchup`; turned passives, the
   crate `turned` in `devices/`, all of turned.py; the passives' shapes, the
   crate `passive_shapes` in `devices/`; the rest of fingers, `fingers` itself
   and the n-wells' outline, in the crate `fingers`, where its recognition
   already was, which step 9 moved to `devices/`; intervening rows, the crate
   `intervening_rows`; the techniques' checks, all of techniques.py's: the rows'
   dummies, butted taps and marks, the stated metal (rows kept clear, nets kept
   apart, wires drawn wide), and the same metal, the dummy switches and the
   guard rings, the crate `techniques` in `finish/`; the subcells' flatten, its
   parts of plain data, the crate `flatten` in the new package `subcells/` (the
   order, the instances placed again and the dummies' plan), the records' moves
   staying in subcells.py until the records, step 2's, are Rust's.

4. **The relaxed rules,** in `finish/`: G13's widths and end pads, the largest
   single algorithm, which already calls Rust for its joins, end pads and
   corners. Five MRs: the room, what stops an addition (`_blocker`), `_Near`,
   the reach, the drawn space and a MIM plate's reading, which the passes still
   in Python call through `_core`; then the width pass, and the end caps with
   the spaces' findings, in either order; then the same-net fill and the end
   pads' and enclosures' candidates; then the end pads' rounds, their finishing
   and the enclosures' findings. Done: the room, the crate `relaxed_room`; the
   width pass, the crate `relaxed_widths`; the same-net fill, what stops a pad
   and the landings at a cut, the crate `relaxed_fill`; the end pads' rounds,
   their finishing and the enclosures' findings, the crate `relaxed_pads`; the
   end caps and the spaces' findings, the crate `relaxed_caps`. With that, step
   4 is done: relaxed_rules.py keeps the passes' API, its records and words,
   `_shape_key` and `_in_order`, and wrappers of the crates.

5. **`Layout`'s own state,** in `draw/`: the statements stated, the rows placed,
   the transaction and the snapshot, `apply`, and `finish`'s order of checks, as
   a Rust value that Python's `Layout` holds. Python's tests then test it. The
   binding is a scaffold (Decided 6), so it gives Python no more than the tests
   call. MRs: the state and `state`, in three, the statements (1a), what the
   layout states of itself and what its lowerings brought (1b), and the rows
   placed (1c); the snapshot, `apply` and the transaction; `finish`. 1a is done:
   the crate `draw_state` in `draw/`, whose `Statements` holds the statements
   stated, in their order, each once, as the objects that Python stated with
   keys of their values, and gives each search what Python's `in` compared;
   `_core.DrawState`, which `Layout` holds, and `Layout._stated` a property over
   it. 1b is done: what the layout states of itself and what its lowerings
   brought, and its identity, in `DrawState` too (`draw_state::Own`), `Layout`'s
   fields of them properties over it. 1c: the rows placed, in `_core.DrawRows`,
   which `Layout` holds where it held their fields, so that a copy copies them
   in the order that it did: the rows the caller's `NativeRows`, each message as
   given and as its bytes (`draw_state::Held`), which the drawing program
   decodes. The snapshot, `apply` and the transaction: `Snapshot` stays a Python
   dataclass until 6c ports it with lowered.py, which reads it; what it read of
   the state is the crate's `Origin`, compared as `_Origin` compared it, by
   values rather than a version, which would refuse an `apply` after a
   rolled-back statement; and `apply`'s order of writes is the crate's `apply`,
   each step a write of what a lowering drew, the cell's writes of the cell's
   own values (`CellWrites`, as the drawing program writes its cells file's
   `Geometry`), which Python's `apply` runs in that order. The transaction's
   copy is each state's own deep copy. `finish`'s order of checks is the crate
   `finish_order` in `draw/`: each check with the facts that it runs on, which
   the caller gives when the check is reached, the problems kept in their order,
   connectivity only where none was found, the refusal in `finish`'s words, then
   the records; Python's `finish` runs each step, its own code for it, in that
   order (`_Finishing`).

6. **The drawing program,** in `draw/`: a Rust binary that does what
   `stick_layout draw` does, for a diagram and for a script, a block and a
   subcell, on step 5's value. It calls the rows' crate directly, and runs the
   lowering's program as lowered.py does, a request written and its result read
   (Decided 7). It writes the same files, and a failure in the diagram's names,
   as diagram.py's `located` gives it. Written beside the Python; no caller yet.
   MRs, each gated against the Python on the fixtures: 6a, its command line and
   its inputs, done: the binary `draw` takes `stick_layout draw`'s command line,
   refused as its parser and its `run` refused it (`draw_arguments`), reads each
   input in the Python's order and words (`draw_inputs`), the children's cells
   kept as `ChildCells` kept them and found by their module (model/'s
   `child_cells`), each cell's message kept as the bytes that it was read of
   (`cell_tree`), and `--read` writes what it read, which draw_test.py holds to
   the Python's reading of the same command line; 6b, the rows placed on step
   5's state: 6b-0, done, the rows step's placement a library of rows/ that the
   program calls (`rows_placing`), which reads a declarations message as
   `Layout.place_declarations` read it (rows/from_message.rs, rows.md, "A step
   that reads a declarations message whole reads it as ..."), 6b-1, done, rows
   of transistors and passives, the crate `draw_rows`, its drawing's state
   (`--placed`) held to the Python's field by field, and 6b-2, done, rows of
   cells: each instance that they place, its block's cells or a subcell's,
   placed where the placement put it, and the cell as placed, its shapes named
   as `_flat` names the layout's nets, and its box (`draw_rows::row_cells`); 6c,
   the lowering: 6c-1, done, the request and its result (`draw_lowering`), the
   cell's edges, pins and the expansion's statements stated, each request built
   of step 5's state as lowered.py builds it, byte for byte, handed to the
   lowering's program, found in the program's runfiles, and the rows placed
   again at a first request's decision; and 6c-2, done, `apply` and what
   diagram.py's `draw` does after it before `finish` (`draw_lowering::applied`):
   `Layout.apply`'s twelve steps over step 5's state, the cell's writes the
   program's `CellWrites` for its `Geometry`, and `mark`, and `cells` with
   `met`, the state held to the Python's field by field; 6d, `finish` and the
   files written: 6d-1, done, `finish`'s checks (`draw_finishing`), each
   `_Finishing`'s step over step 5's state in `finish_order`'s order, on the
   drawn cell and the trees of the cells that it places, the checks' logic
   `finish/`'s crates', what each check finds and the refusal in `finish`'s
   words held to the Python's (`--checked`), G13's finishing refused as not
   drawn yet until 6d-2; 6d-2, done, G13's finishing (`relaxed`),
   `Layout._relax` over step 5's state, its passes step 4's crates, its strips,
   pads, fills and caps drawn and its records written as the Python's, held to
   them field by field; 6d-3, done, the records (`records`), each of
   `_Finishing`'s last steps written into the cell as the Python's `_records`
   writes them, the subcells' flatten among them, its moves the crate
   `flatten`'s, held to the Python's field by field (`--checked` runs through
   them); 6d-4, the files that `draw` writes: 6d-4a, done, LVS's netlist written
   by an action of its own of the circuit as drawn, which the drawing step
   writes (layout_library.md, "A layout's reference netlist ..."), 6d-4b, done,
   the program's files (the cells, the Drawing, the circuit as drawn and the
   circuit), 6d-4c, done, what its lowering chose in the diagram's names
   (`--choices`), what the lowering drew and its rows (`--drawn`,
   `--lowered-rows`), and 6d-4d, done, the GDS, first, by the crate `cell_gds`
   of the library's message, as gds.py's `write_library` writes it; 6e, a
   failure in the diagram's names: 6e-1, each failure's text and `located` of
   it, of every failure that needs no room, done (`failure_words`, held to the
   Python on seeded failures of every class and on the build's own diagrams'
   expansions), and 6e-2, done, a conflict's room, its request and its words
   (`failure_words::located_with`), held to the Python on seeded rooms of every
   kind and on each result that a room's request may give; 6f, done, the
   subcells, drawn by 6b-2's rows of cells, 6d-3's flatten and 6d-4's files:
   what of them no build line reaches, measured by the program built with
   coverage over the build's lines, draw_test and the crates' tests, held to the
   Python by draw_test. On nested.stk and nested_turned.stk, through `finish`'s
   state and as the normal command run whole, the build's snapshots among its
   flags: a subcell's cells that the rows refuse, of a dummy of no MOSFET's or
   of nothing drawn; a part that doesn't own a device that its drawing draws;
   the flatten's moves past 64 bits of a turned record, a G13 finding, a G13
   outcome, an end pad and a nested scope, a scope turned by no quarter, and its
   join of dummies past 32 bits; and a fill exclusion naming a subcell. On a
   child block of one rectangle, as the normal command run whole alone, the
   snapshots among its flags too: an instance placed twice, unowned or not
   placed; a paired subcell among other cells; the flatten's instance named
   twice; a subcell placing a child of nothing drawn; and, through a callee's
   cells that place a subcell's cell, the Drawing's placed subcell, which
   refuses after the cells are written. Four decisions hold for it: it draws
   into the cells file's message, buffa's `Geometry` (layout_library.md, "The
   drawing program draws into the cells file's message, ...", 6b-1's); its
   records are buffa's, as protobuf writes them deterministically, and a child's
   cells are written back as read, but for one where the library's merge changes
   a shape's source (step 2's `cell_records`); the cells drawn elsewhere are
   read and written on `gds/`, as gdstk held them (step 2's, done); and it
   writes the drawn circuit as data, a `.binpb`, whose SPICE an action of its
   own writes by ledare/sim's `spice_writer.subcircuits`, so that one writer of
   SPICE remains, which 6d records here and in step 7.

7. **Compare, then swap.** A target per block, tagged manual, that the build
   rule makes, draws with both programs and compares every output. Run over
   `//blocks/...`, `//ledare/...` and `//framework_tests/...` until all agree.
   Then layout.bzl's drawing action, the sweep, and the tools and tests that
   draw in their process (`DiagramLayout`) run the Rust program. Three MRs, as
   the lowering's swap was: the comparison; the build's action; the callers in
   process. 7a, done, the comparison: each layout's
   `<name>_<pdk>_draw_comparison` (ledare.bzl, `_layout_targets`), a test tagged
   manual and `draw_comparison`, so that `bazel test //...` ran none, which ran
   the layout's own drawing lines, the block's and each subcell's, by both, a
   step at a time through the whole command, every file that each writes held
   byte for byte (draw_comparison.py, which 8a deleted): the block's line, which
   the layout rule writes, and each subcell's, which its level's template writes
   beside its drawing (`_written_line`), each word that names an input read
   where the test's runfiles hold it; all 217 agreed, over `//blocks/...`,
   `//ledare/...` and `//framework_tests/...`. Then, done, a child's cells that
   hold a subcell's cell refused where both programs read them, as the Python's
   flatten took a child's flagged top for a subcell of the layout's own, and the
   two handed the lowering different requests (!1353's review;
   layout_library.md, "A placed block's cell is the one that its own layout
   drew, ..."). 7b, done, the build's action: each drawing step of layout.bzl,
   the block's and each subcell's, of a diagram and of a script, runs the
   program on the same command line, and every layout's outputs are the same
   bytes, so that no check after the drawing runs again, the extraction, the
   fill, DRC, LVS and sign-off among them; the program's errors keep the
   Python's words, `stick_layout draw:` among them, while draw_test compares the
   program with the Python (step 8, Follow-ups). 7c-1, done, the drawers' cells:
   `DiagramLayout` and `ScriptLayout` draw the cell that they give (`__call__`)
   by the program, on the command lines that the build's actions give it, the
   rows placed in the process, so that `child_cells`, the sweep, the DUT's block
   and sign-off's fixtures take the program's cells; the program is given by the
   block's reference (`draw=`), as Stick's programs are, so that stick/ and
   procedural/, which the drawers stood in until they moved to drawers/
   (Follow-ups, "The drawers' own package"), carry no direct dependency on
   draw/, which they may not, nor does drawers/ (they reach two of its crates,
   `draw_state` and `finish_order`, only through the core extension,
   ledare/layout's `core_extension`, which the Python `Layout` takes its own
   state and `finish`'s order from since steps 5 and 6; and drawers/ reaches
   fill/, after it in rule 1's list, only through the legacy `Layout`,
   `//ledare/layout:layout`, which takes `fill:fill_exclusion`, until step 17's
   MR 10 deletes layout.py); a fixture's lines and cells are held to the build's
   (ledare/layout/ drawer_lines.py), and every declared layout's cells were,
   once; and the profile went with the Python drawing (step 13). 7c-2a, done,
   the drawers' `draw` and `drawn` by the program, as data: a `DrawnLayout` read
   back from what it wrote, its cell and Library, the golden's Drawing, the
   choices, what the lowering drew in its own types and the rows that it drew
   on, beside the rows placed in the process and the `Expanded`; the tests and
   tools that read a drawing's cell, rows, block or Drawing take it, the goldens
   drawn in a process among them, and those that read the Python drawing's own
   state draw by it by name (`drawn_by_python`), until "The tests of the Python
   drawing's own state" (Follow-ups) moves them. A refusal stays a refusal,
   under the drawer's class, `DrawingRefused`, in the same words, as 7c-1's
   `__call__` raises it: where the Python raised a ConstraintError or an
   Unproven, the goldens drawn in a process name `DrawingRefused`, every word
   after the class the same, and a test that reads the ConstraintError's room
   draws by the Python by name. 7c-2b, the tests of the Python drawing step,
   each run by the program or deleted where draw_test or 7a's comparison holds
   its case, which its MR shows test by test:

   - **Run the program on its files, keeping its words:** cut_diagnostics and
     parent_drawn_steps. stick_chain and power_switch_layout stay as they are
     until step 8: they run the declarations and expansion steps and place the
     rows in the process, which step 8 replaces, and no drawing step; and
     stick_draw_report, with the rest of the stick_layouts harness, drew by the
     Python by name until it moved onto the program (Follow-ups, "The
     stick_layouts harness").
   - **Drawn by the program, reading its cells:** stick/expansion's
     strap_pins_drawn and pass_through_drawn, which read the drawn cell alone,
     move to draw/'s drawers_test, their blocks drawn by the program as a drawer
     draws them (`drawn_by_program`). The rest of stick/expansion's and
     stick/cases' tests that draw, which read what only the Python's drawing
     holds, stay as they are (Follow-ups, "The tests of the Python drawing's own
     state").
   - **What 7c-2a left drawing by the Python by name**, as stick/ and
     procedural/, where they stand, may not depend on draw/: what a drawer does
     around the program, the steps that it runs in the process and their
     refusals at their places, what it reads back of the program's drawing and
     the program's refusals in their words, moves from diagram_test's `DrawTest`
     and its `ReferenceTest`'s four cases of the drawing in a process and from
     script_test's `DrawTest` to draw/'s drawers_test, beside draw_test, which
     may take the program. The drawers themselves went to drawers/, after stick/
     and procedural/, which every package after it may take (Follow-ups, "The
     drawers' own package"). What reads the Python drawing's own state stays
     (Follow-ups): diagram_test's cases of its transaction, of a subcell's own
     drawing (`Layout.part`) and of the lowering's request of it, and the stick
     cases' tap_distance_test, whose comparison reads `Fixture.drawn`.

8. **Delete** the Python drivers (diagram.py's drawing, stick_layout.py,
   script_layout.py, and the part of lowered.py that they call), the conversions
   that only they called, and the comparison. Tests that drew through them move
   as "Tests" above says. The rest of lowered.py, which lowers a `Layout` built
   in Python for the lowering's and routing's tests and tools, goes at step 17
   with that `Layout`. And step 8 kept diagram.py's in-process drawing
   (`drawn_with_subcells`) for the tests that read the Python drawing's own
   state, until "The tests of the Python drawing's own state" (Follow-ups) moved
   them, and it went then ("Done, diagram.py's Python drawing"); the drawers'
   `drawn_by_python` went once its callers had moved, and script_layout.py's
   `drawn_with_subcells` with them, as no test drew a script by it any more.
   Four MRs, 8c in two:

   - **8a, done, the comparison:** 7a's `<name>_<pdk>_draw_comparison` tests,
     their runner and its cases go. The manifest of the layout's own drawing
     lines and of the files that they read stays, named for what it is
     (layout.bzl's `_drawing_lines`, the layout's output groups `drawing_lines`
     and `drawing_lines_files`, ledare/layout/draw/drawing_lines.py), as 7c-1's
     line tests (ledare/layout/drawer_lines.py) hold a drawer's lines to it.
   - **8b, done, stick_layout.py's draw step:** its block, subcell and script
     modes, which no build action runs since 7b, moved to a test-only
     draw/draw_reference.py, which draw_test's comparator (draw_compare.py)
     runs, so that draw_test holds the program to the Python until the Python
     drawing goes (Follow-ups). stick_layout.py keeps the declarations and
     expansion steps, and the command line and failure's words that the
     reference takes, as the program does: its parser, its refusals of any step
     and its banner (`failed`). The parser keeps `draw` as a choice, with its
     flags, until 8c or the follow-up, and `run` refuses it in words of its own:
     draw_test holds the program's usage, which names the three steps and every
     flag, to that parser, and room_test's case of a located limit's words holds
     the banner on a `draw` line, so that one parser serves both and nothing is
     copied. drawer_lines reads a child's cells itself. Every layout's
     declarations and expansion actions ran again, on the same bytes.
   - **8c, stick_layout.py's last two steps:** LedareStickDeclarations and
     LedareStickExpand run Rust, every layout's declarations and expansion
     outputs the same bytes, so that no build step runs stick_layout.py. Two
     MRs:
     - **8c-1, done, the program beside stick_layout:** `stick_steps`
       (ledare/layout/stick), a program of its own, so that a change to it
       reruns the declarations and expansion actions alone, not the drawings: it
       runs Stick's front end and expansion as diagram.py ran them, and refuses
       and fails in stick_layout's words, each refusal, the banner and the usage
       held by its tests. It reads stick_layout's command line through
       `stick_arguments` and fails through `stick_failures`, crates of stick/
       that hold what the drawing program read and failed by in
       draw_arguments.rs and draw_inputs.rs, so that the two programs share them
       and nothing is copied: the drawing program's binary changed, and every
       drawing ran again, on the same bytes. No build step runs it yet.
     - **8c-2, done, the swap:** layout.bzl's two actions and the subcells'
       levels run `stick_steps`, every layout's declarations and expansion the
       same bytes; cut_diagnostics, parent_drawn_steps and stick_chain, which
       ran those two steps in their process, run it, keeping their words;
       stick_layout.py goes, with its program's two dependency tests, as a
       program of Rust's carries no Python; its parser, refusals and banner move
       into draw_reference.py, which draw_test's usage and banner still read,
       its parser keeping all three steps, as the program's usage names them;
       and room_test's case of the banner on a located limit moves to draw_test,
       which holds it alike of a limit met finding the room, as stick/cases may
       not depend on draw/.
   - **8d, done, the drawers without a Python `Layout`:** `drawn_by_program` and
     the edited steps (stick/'s and procedural/'s `drawn_with_test_edits`) make
     no Python `Layout`, so that step 17's tests that draw through
     `DiagramLayout` or `ScriptLayout` need none at run time.
     - **One rows step:** the crate `rows_step` (rows/rows_step.rs) is the
       build's rows step of its inputs as bytes: decoding, the subcells' order
       and their checks, the placement (`rows_placing::placement`), what it
       writes, and a failure's parts. place_rows' main reads its files into it,
       and the rows' extension (`_placement.placed_rows`) gives it a drawer's. A
       diagram's rows, each subcell's and the block's, are placed so in the
       drawer's process; a script's are its host's, placed again so of a test's
       edited declarations.
     - **Refusals by their kind:** a refusal carries its kind in its type
       (rows_placing's `Failed::Unplaced`, `Refused` and `RefusedAs`,
       stated_parameters' `PinsRefused::Value`), which the drawer raises as the
       Python's `place` raised it, never read from its words: the rows' own a
       DiagramError at the stage `placement`, of its subcell; a LayoutError; a
       bare ValueError, as of a pin's place of no whole nm; or the rules'
       TechError. The PDK's rules that make no `Tech` are rows_step's own
       (`Failure::Rules`): place_rows says them as an input that doesn't read,
       as it did, and the drawer raises a TechError's words as the LayoutError
       that the Python's `Layout` raised of its `Tech`.
     - **The rows drawn on, whole:** the drawer holds the rows that the program
       drew on (`--lowered-rows`) to what its last request to place them again
       places, which the program writes for a drawer and no build line asks for
       (`--placed-again`), placed again through the rows' extension; else to
       those that the steps placed. Its rules (`DrawnLayout.tech`) are the PDK's
       with the least spaces that the statements state (`drawn_tech`).
     - **`DrawnLayout.native_rows` went:** its readers read the rows that the
       program drew on, in the lowering's own types (`rows`), the placement's
       whole result (`placed`: its rings, its rows' boxes) and its counts by
       kind (`fingers`, `strips`, `plates`, `diodes`).
     - **Held:** drawers/rows_parity.py runs place_rows on the drawer's own
       inputs and holds the two alike, byte for byte or in place_rows' words, in
       drawers_test and stick/cases' rows_parity_test, on both PDKs; the
       fixtures' build tests hold a drawer's rows to the rows files that the
       build wrote, a subcell's level among them (stick_block_test's and
       subcell_test's drawer_rows_build_test).
     - lowered.py's `ProgramError`, which a drawer raises of the program's
       record, moved to ledare/layout/errors.py.
     - **What ran again:** the refusals' types changed stated_parameters and
       rows_placing, which place_rows, draw, script_layout and stick_steps link,
       and `--placed-again` changed draw, so every action of the drawing chain
       ran once, its 3318 outputs the same bytes: 146 rows steps
       (LedareStickRows), 146 declarations and 146 expansions, 152 subcells'
       levels of depth 1 and 58 of depth 2, 63 scripts' plans and 63 their
       drawings, and 221 layouts (LedareLayout), and no extraction after them.
       The spec runner's 476 block descriptions (LedareBlockUnderTest), whose
       tool carries the changed Python, ran again, their outputs the same bytes,
       as every plan after them (LedareRunnerPlan) was a cache hit.
     - **Rejected:** classifying the refusals by their words (rows_placing's
       opening of the rows' own); the drawer running place_rows as a process
       (each of the 55 sites that build a drawer's programs by hand would need
       its path); and the harness deriving draw's request to place the rows
       again for itself (a copy of draw's, which step 17 forbids).

   What waited for "The tests of the Python drawing's own state" (Follow-ups)
   and step 17 is now gone: diagram.py's Python drawing went in its follow-up
   ("Done, diagram.py's Python drawing"), script_layout.py's went at step 17's
   piece 2, and `layout.py`, `routing/lowered.py`, `//ledare/layout:layout`,
   `//ledare/layout/routing:routing`, and the drawers' deps on them went in step
   17's MR 10. The drawers sit in a package of their own, drawers/, after stick/
   and procedural/, as stick/cases, which may not depend on draw/, draws through
   them (Follow-ups, "The drawers' own package"). Neither diagram.py,
   script_layout.py, nor the drawers carry `layout.py` or `routing/lowered.py`.

9. **Move what is Rust already** and not yet in its directory: the root's
   crates, `cuts`, `taps`, part.proto, and the lowering's crates into their
   directories. One MR per directory, each a move alone. It can run beside any
   step above that doesn't touch the same directory. Done: `cuts` and part.proto
   into `model/`, and `taps` into `rows/`; the crates of finish's checks that
   the lowering reads too, end_pads, cut_connections, margins and cornered, into
   `model/`, and joined into `finish/`; and fingers into `devices/`; each
   crate's name and source as they were. And `adjacent`, from `rows/`'s `placed`
   into model/'s new crate `row_gaps`, its callers reading it there, so that the
   statements need nothing of `rows/`; then the crate `statements`
   (statements.rs and state.rs) into `statements/`, the package's
   `dependencies_test` holding its side of the order, while statements.py,
   statements_messages.py and statements.proto stay at the root until
   statements.py's port; and `outlines` and `cell_gds`, a cell as GDS, into
   `model/`. The crate `eda`, the tools' runners, stays at the root beside
   eda.py, its Python's package (pdks_and_tools.md, "Tools get the runfiles
   environment, ..."). Its readers are three, the fill's, LVS's and the
   extraction's programs, and it moves to `fill/`, the first directory that runs
   a tool, rather than `extraction/`, which comes after `fill/` and which
   `fill/` may not read, with the next MR that changes the fill (Follow-ups,
   "The fill's copies of gdstk's reading"), as the move reruns the three.

   The crate `straight_runs` stays in `routing/`, and with it an open question
   of the order, settled with graph.py's port. graph.proto can't leave
   `routing/` before then: in `routing/graph/` its Python module,
   `ledare.layout.routing.graph_pb2`, which Python across the tree imports,
   blocks' tests among them, would be renamed, and graph.py would hide the
   directory's. And the order puts `stick/` and `procedural/` before `routing/`,
   yet both read the routing IR, through `graph_rust_proto` (five references)
   and `straight_runs` (Stick's expansion/run.rs and the procedural host's
   landings.rs), so that in `routing/graph/` the crate would come after two of
   its readers. The likely answer is the IR's directory before `stick/`, the
   lowering's after the front ends; the port decides it.

   The rules, geometry and spacing (`tech`, `geometry`, `spacing`) are in
   `model/` too, each crate's name and source as they were, and model/ is
   visible to sign-off and Ledare's tests, which the order places below the
   layout and which read them, in place of the grants of single targets
   (end_pads', cut_connections', cell_tree's, meeting's and cell_library's) that
   it gave them; tech.py, geometry.py and spacing.py stay at the root until
   their ports.

   And the helpers that reproduce Python and the mirrored types' registry
   (`python_hypot`, `python_text`, `python_hash`, `mirrored`) are in `compat/`,
   which a crate of any level may link, each crate's name and source as they
   were; the formats and floats that Ledare's other packages read too are
   //ledare's (`python_format`, `python_float`, `python_str`, `python_digits`),
   and `_core` and the format's extension stay at the root, as their moves
   rename the Python modules that they are.

### Part B: the rest of `ledare/layout`

Detailed into its MRs once Part A's step 7 is in. In order:

10. **The fill,** which writes GDS, through `gds/`, and reads the block's
    exclusions, as the drawn GDS holds them. Done, in two:
    - **10a, done: the fill in Rust beside fill.py,** switched nowhere, in
      three. 10a-1: ledare/layout/fill's crate `fill` and `:fill_program`, of
      fill_layout.py's arguments: each block's plan, its marks, the Magic tech
      file's copy, the bottom-up order, the PDKs' generators run by the tools'
      runners in Rust beside eda.py (the crate `eda`; pdks_and_tools.md, "Tools
      get the runfiles environment, ..."), what each wrote read back as gdstk
      read it, and the library written by `gds/` as gdstk wrote it, a mirrored
      block refused. fill_parity.bzl, an aspect, ran it beside each layout's
      fill action and held its GDS to fill.py's bytes. 10a-1b, its review's
      fixes: Python's answer where it gave another, the drawn GDS written as
      gdstk read and wrote it, a cell's box of its labels too, an array's of its
      corners, the cells ordered in one walk, the tools' runfiles and errors
      Python's; and a refusal in its own words where no layout reaches what the
      fill doesn't read as fill.py did: a drawn GDS of another unit than 1 nm,
      with a path or an array that gdstk wrote otherwise, a polygon that gdstk
      dropped or cut, a placement magnified, a fractional pitch, a cell that
      places itself. 10a-2: a mirrored block's images and the rings that they
      would hide as regions of rectangles, the parity holding all 217 layouts
      that draw to fill.py's bytes. One departure: a mirrored block's shape on a
      boundary layer that isn't rectilinear is refused, where gdstk offset it,
      which none of the 217 has.
    - **10b, done: the switch.** The layout's fill action, the sweep, which runs
      it as a process, and the known failure's test run the program; fill.py,
      fill_layout.py and fill_parity.bzl are deleted, and eda.py's runners of
      the fill go with step 11 (Follow-ups, "The comments that name the fill's
      deleted Python"). Gate: every layout's filled GDS the same bytes, so that
      no extraction, DRC, LVS or sign-off reruns. A fill that fails is the
      sweep's refusal in the program's words. fill_test.py and
      fill_pattern_test.py stayed Python, ran the program as the fill action
      does (fill_testing.py) and read its output with gdstk, as an independent
      check, until 11d-3 moved them to Rust: fill_test.py at 11d-3a, and
      fill_pattern_test.py with fill_testing.py at 11d-3b.
11. **The extraction,** which reads the filled GDS through `gds/` and takes its
    booleans of polygons from the crate `geometry`, with its marks, parasitics
    and floating metal, and the runners of the tools, in `extraction/`; and
    LVS's program (ledare/signoff/lvs, with its comparison of the MIM
    capacitors' sizes), whose action runs beside the extraction's, at the same
    time, as today (`LedareLvs` and `LedareExtract`), and which the sweep's
    `extract_verified` runs with it, holding LVS to pass before it uses the
    extracted circuit; and the fill's tests that read its output with gdstk,
    fill_test.py and fill_pattern_test.py, move to Rust, so that gdstk leaves
    the extraction and the fill, their programs and their tests. It stays with
    its other users, which read or write GDS with it: gds.py's library; tests
    that draw or read their fixtures with it, such as extract_program_test.py,
    fill_extraction_test.py, check_test.py, magic_coupling_test.py,
    foundry_lvs_test.py, drc_check_test.py, sweep_test.py and the subcell, stick
    block and known failure tests; the DRC package's fixtures and tests;
    tools/pdk's fill tests; and the layout view's test data. Gate: the extracted
    netlist of every block is the same text, as extraction already writes the
    same netlist in every run, and every block's LVS report and verdict are the
    same, a fixture that mismatches among them. In five:
    - **11a, done: LVS in Rust.** LVS's program (signoff/lvs/lvs_main.rs) and
      its crate `lvs`: Magic's extraction for LVS, its diodes in the netlists'
      units, netgen's comparison, by eda.rs's runners, and the MIM capacitors'
      sizes that mim_sizes.py compared. `LedareLvs` runs it, and a sweep and the
      tests run it as a process (lvs_check.py); lvs.py, mim_sizes.py and
      eda.py's LVS half are deleted. Gate: every layout's LVS report and
      netgen's report the same bytes, 217 of each, and the Python's on a netlist
      that doesn't match, a size that differs, MIM capacitors swapped and a cell
      that Magic didn't extract. netgen's report names no path, so it runs in a
      temporary directory, as before.
    - **11b, done: external SPICE in Rust,** the crate `external_spice` in
      ledare/circuit beside `circuit`: external_spice.py's grammar, its parsing
      of Magic's netlists (`generated`), its vocabulary, `number` and the text
      that it writes. Its probe program and external_spice_parity.py hold it to
      the Python, a text and its mutations parsed by both, with and without
      Magic's made-up names, and its values read by both: a test on fixtures of
      each PDK, and an aspect on every block's extracted netlist
      (layout/external_spice_parity.bzl), whose 217 gave 50,415 cases and 50,396
      values the same. The Python stays for the circuit's callers. LVS reads its
      numbers by the crate, in place of its copy of signoff/symmetry/cards.rs's
      `number`.
    - **11c-0: the net names' crate,** `net_names` in ledare/circuit beside
      `external_spice`, as the names come of an extracted netlist's cards and
      the schematic's Package alone: signoff/symmetry's names.rs, over a `Card`
      trait that the external SPICE crate's cards and the symmetry check's
      readings both implement, with names.py's `dummy_devices` and `check`,
      staged for 11c-1b's caller, the extraction, so that it edits the crate no
      more, and `number`, the external SPICE crate's, in place of cards.rs's
      copy. The symmetry check moves onto it, so that no copy stays. Gate: every
      block's symmetry report the same bytes, 217. A departure that the
      extraction's port inherits: the walk refuses a module `LEVELS` (300) below
      the top in a RecursionError, where Python's recursion went some 1,000
      frames deep, so that a straight chain of 301 modules with no devices,
      whose `check` passed and whose `dummy_devices` was empty in Python, is
      refused by both (Sol's review of !1497).
    - **11c-1: the extraction beside the Python,** a crate and program in
      `extraction/`, in two MRs:
      - **11c-1a: the flattening,** the crate `extraction`'s `flat`: the filled
        GDS read through `gds/` and flattened into its top cell as
        extraction.py's `_flat` wrote it with gdstk, both ways, the same bytes,
        so that Magic reads the same file; gdstk's reading of reals, properties
        and transforms in a crate of its own, `//ledare/layout/gds:gdstk_held`.
        Its points are gdstk's floating point, by gdstk's operations in their
        order, the same bytes by construction: integers composed exactly rounded
        otherwise where a way down's translations summed past what a double
        holds to the unit, a chain of 4,550 placements 1 nm off (Sol's review of
        !1490). Gate: flat_parity.bzl, an aspect, holds every block's flat GDS,
        217 both ways, to `_flat`'s bytes, a failure of either no parity, and
        its test fixtures that turn, reflect, array, magnify, label and fill
        their cells as gdstk reads them. What no layout reaches it refuses in
        its own words: a path, a polygon that gdstk cut, an absolute
        magnification or angle, a real that isn't normalized, a label's
        magnification or angle, composed, past what a GDS real's exponent holds,
        which gdstk wrapped into another byte, a property's value padded with
        two NULs. One departure the other way: where `_flat`'s `_labels_inside`
        recursed past Python's limit, at some 1,000 named levels, the walk
        writes the copy, as its test of 1,200 levels holds. Each polygon is
        placed once at each level of its way down, as gdstk placed it: a chain
        of d levels with a polygon at each takes d(d+1)/2 placements, 1.28 s at
        4,000 levels (the re-check of !1490), which is inherent to replaying
        gdstk's roundings at each level. No block's action runs it; only the
        parity aspect, applied by hand.
      - **11c-1b: the program,** `extract_program` and the crate's `extract`:
        both of Magic's runs (eda.rs's runners), the readers of `.ext` and
        `.res.ext` (`readers`), the diodes in the netlists' units, the floating
        fill (`floating`), the nets' names (`named`, and
        ledare/circuit/net_names.rs's `check`), the turned MIM capacitors (the
        crate `turned`), the stated exclusions and the marks, each step in
        extraction.py's order of operations and of errors. Gate:
        extract_parity.bzl, an aspect, runs the program beside each block's
        extraction action and holds its netlist to the action's, the Python's
        diffusions' words and their mark taken out: 217 the same text, in 34 s.
        Each sum of floats is CPython 3.12's compensated `sum` (Neumaier's), in
        Python's order: a plain sum wrote 0.0107304687f where Python wrote
        0.0107304688f of a floating node's four couplings (Sol's review of
        !1502), which the 217 blocks happen not to reach. Magic's `.ext` and
        `.res.ext` records are read by the kinds that Magic writes, each other
        kind refused by its name, and every field that the extraction reads
        checked: a node's quoted name and its place in whole units, a device's
        class and corners, a MOSFET's four quoted terminals, a MIM capacitor's
        size, one scale record in each file, the same in all. No block's action
        runs the program yet.
    - **11c-2: the diffusions,** the crate's `diffusions`: `_diffusions`,
      `_strips` and `_stretch`, each figure Python's floating point, its sums
      CPython 3.12's compensated `sum`, of the flat layout's booleans, exact by
      slabs of intervals (`regions`; verification.md, "The diffusions' figures
      read the flat layout's booleans exactly, ..."), as the probe found every
      shape rectilinear on whole nm, 316 gates of gf180mcuD's not rectangles.
      The program writes each transistor's nrd, nrs, sa and sb and the
      estimate's mark. Gate: extract_parity.bzl holds every block's netlist
      whole, 217 the same text; diffusion_parity.bzl each transistor's figures
      to `_diffusions`' to the last bit, 3,675 of them, and its fixtures each
      way that a diffusion lies. Every mutation of the figures fails the
      fixtures or the parity: the cut as far as the next gate (`d <= gate`)
      needs one on a branch of the drain that the gate doesn't cross, a fixture
      that Sol's review of !1511 drew. A depth of 0 raises Python's
      ZeroDivisionError, and the probe refuses a GDS of another unit than 1 nm
      as the flat copy does. !1511 refused a transistor whose figures would read
      a boolean of a polygon with a hole, which gdstk links into its outline by
      a cut that a later boolean may split pieces along; 11d-1 reads the hole
      whole instead, the user's decided exception to "Python's answer or a
      refusal" (verification.md, as above).
    - **11d: the switch,** in three MRs:
      - **11d-1, the switch itself:** `LedareExtract` runs the program
        (layout.bzl's `_extract`), and `extract_verified` and the tests run it
        as a process (extraction_check.py, through signoff/programs.py). Gate:
        every block's netlist the same bytes, 217, and the extraction's action
        alone reran; of the executables of the blocks' actions, extract.py's
        alone carried extraction.py or eda.py, and none does after. Magic's
        device records are read by every class that it writes of the PDKs'
        cells, as their tech files' extract sections give them, sky130A's P+
        diode a `subckt` that no block draws and !1502's check refused; a test
        reads both descriptors and both tech files. A piece with a hole is read
        whole, as the slabs read it, where !1511 refused it: the Rust departs
        from Python only where gdstk's link of the hole crossed a gate and
        Python split one channel in two, and the stick case of a dummy switch
        whose diffusions join round its poly's end, which !1511 refused, is
        Python's to the last bit on both PDKs.
      - **11d-2a, the Python's tests moved to Rust, nothing deleted:** what
        extraction.py and floating.py gave of every input that their tests and
        the parities' fixtures fed them, recorded from the live Python
        (record_python_cases.py) into extraction/testdata/python_cases.txtpb, a
        case a line; the crate's python_cases_tests.rs holds the Rust to every
        case, each float to its bits, and python_cases_test replays every case
        through the live Python, so the two agree on each. Of the flat parity's
        fixtures, the two of megabytes of GDS each aren't recorded, and of the
        strips' property test every 32nd call is. The strips' properties, a
        nanometre's move bounded, are ported to Rust beside them;
        extraction_fingers_test runs the crate's diffusions (diffusion_probe's
        `--layout`), and check_test's flat case reads the program's own flat
        copy. Every one of 20 mutations of the ported code fails the crate's
        tests or the fingers test, with no parity.
      - **11d-2b, the Python deleted:** extraction.py, extract.py and
        floating.py; the flat and diffusion parities' aspects, scripts and
        tests, flat_probe, and diffusion_probe's `--flat`, the probe staying for
        the fingers test; the tests of the Python's internals; and
        record_python_cases.py, python_cases.py and python_cases_test, the
        recorded cases, whose header says where and how they were recorded, and
        the crate's tests of them staying. eda.py is cut to its ToolError
        (Follow-ups, "eda.py's ToolError"), its runners in a testonly
        magic_testing.py for the four tests that run Magic themselves, and
        `extracted_cells` is inlined; names.py's `check` stays, uncalled, until
        the next MR that edits names.py anyway (Follow-ups, "names.py's
        `check`"). The marks' Python readers stay until ledare/spec's proposal:
        extracted_marks_rust_test holds them to read back what the Rust writes
        (extraction's `marks_lines`), field for field, with no binding. The
        imports tests' found tests take gds.py's library as gdstk's carrier and
        lvs_check as eda.py's. No action reruns: no block action's executable
        carried the Python after 11d-1.
      - **11d-3, the fill's tests out of gdstk,** in two MRs, each test run as a
        process as the fill action runs it (fill_testing.rs), its fixtures drawn
        and its output read back by the crate `gds`, which the fill reads its
        generators' output with too: the test judges the file the program wrote
        with its own code, not the program's:
        - **11d-3a:** fill_test.py's seven cases, as fill_generators_test.rs,
          and fill_testing.rs; fill_test.py deleted. Each case seeded by a
          mutation of the fill, the Python's verdict and the Rust's the same.
        - **11d-3b:** fill_pattern_test.py's seven cases, as
          fill_pattern_test.rs, which reads sky130A's wafflefill figures from
          the PDK's tech file with its own code, never the fill crate's, and
          runs the spaces' cases on gf180mcuD alone, as the Python did;
          fill_pattern_test.py and fill_testing.py deleted. Each case seeded as
          11d-3a's, the style's copy with one figure changed among them.
12. **The goldens and their update tool,** in `golden/`, each as its readers
    allow:
    - **12a, a block's own golden test,** `<block>_layout_golden`: a Rust
      program, golden/block_golden.rs, on the crate `golden` (golden.rs), as it
      reads what the block's layout actions wrote and draws nothing. Its MRs are
      the crate, 12a-1, then the program and the switch of every block's test,
      12a-2. Gate: every block's golden file the same bytes; on a changed entry
      of each kind, the report's words and the golden file in the test's outputs
      the same; `--update`, `--written` and `--dump` writing the same; and
      golden_update's run over the blocks unchanged. golden.py and
      block_golden.py stay, for the others.
    - **12b, golden_update,** after 12a: a Rust program,
      golden/golden_update.rs, which //ledare/layout:golden_update, an alias
      that every golden file's header names, runs. Gate: its runs over the
      blocks, over a stale golden file, over a test that fails to build beside
      one that builds, and over patterns with one taken away, the same in
      status, words and files as golden_update.py's. Done.
    - **12c, the `cell_drawing` users and the size variants' and drawn goldens**
      (`layout_golden_test`). Since 8d nothing in Python draws them: their
      drawers run the drawing program, and each entry is its Drawing. In MRs:
      - **12c-1, done, the size variants through the Rust runner:**
        block_golden.py's drawing half, which stays Python as the block's code
        is, draws each entry, recognises its fingers and hands what it drew to
        golden/block_golden.rs (`--entries`, golden/drawn_entries.proto), each
        entry's Drawing or its error's words, which golden.py's `failed` still
        makes of the Python error, and the layouts whose fingers aren't the
        schematic's; the program compares, writes, dumps and reports them as for
        a block's own. block_golden.py's reading half (`--drawing`, `--cells`,
        `--circuit`, `Drawn`, `read`) and its tests went, and generate_test
        reads a layout action's Drawing itself. Gate: the 43 size variants'
        golden files and every block's own the same bytes; a golden file that
        the program would write the committed one, byte for byte, error entries
        among them; `--update` rewriting each the same and `--dump` writing the
        same Drawings, in the same words, as golden.py at base; and a seeded
        hash failing in golden.py's words.
      - **12c-2, done:** framework_tests' current_mirror_golden_test and
        stick_layouts_check_test hand their entries to the same runner
        (block_golden.py's `handed_over`), each the Drawing that the program
        wrote of it (`DrawnLayout.drawing`) in place of golden.py's
        `cell_drawing` of its cell, the second with its cells whose fingers
        aren't the schematic's; block_golden.py's `report`, which the second
        alone still called, went with its test. Gate: their golden files the
        same bytes.
      - **The stick cases' fixture goldens, done:** `Fixture.entry` is the
        Drawing that the program wrote of the case (`DrawnLayout.drawing`) in
        place of golden.py's `cell_drawing` of its cell, and fixture_golden_test
        hands each family's entries to the same runner (block_golden.py's
        `handed_over`), sharded as before. Gate: the families' golden files the
        same bytes; `--update` rewriting dummies' and crossings' the same, and
        `--dump` writing the same Drawings, in the same words, as golden.py at
        base; and a seeded hash failing in golden.py's words.
      - **12c-last-a, done, golden.py's callers off it:** block_golden.py holds
        the entry (`Entry`, `drawn`), `failed`, which makes an error's words as
        golden.py's did, and the golden tests' flags (`parser`), and
        framework_tests' current_mirror_golden_test and stick_layouts_check_test
        and the stick cases' fixture goldens take them from it, and their shards
        from tools/python/shard.py. The entry stays a dataclass:
        drawn_entries.proto's record reads an unset Drawing as an empty one.
        block_golden_test's stand-in drawer writes its Drawing of its cell
        itself and holds `failed`'s five cases, which golden_test held;
        generate_test holds a layout action's Drawing to the drawer's own
        (`DrawnLayout.drawing`), byte for byte; subcells_test's cases of
        `cell_drawing` refusing a subcell's cell went, as draw_test and
        diagram_test hold the drawing program's refusal. golden_test's cases of
        the run, the golden file's text, how entries differ and the parts'
        hashes are golden/golden_tests.rs's, each held there or moved there, and
        the rows drawn on their own (`shapes_drawing`) went. golden.py keeps the
        canonical form and the hashes that its 12 cases left hold, its library
        private to its package. Gate: the crate `golden`'s rlib and the programs
        block_golden and golden_update the same bytes, so that no golden test's
        words or files change; every test that the change reaches passing.
      - **12c-last-b, done, golden.py and golden_test deleted:** golden_test's
        12 cases of the canonical form are draw_finishing's tests: of
        `canonical`, in finishing_tests.rs (what is drawn in any order one form,
        sorted; a cell drawn elsewhere's pins, every one; each record whose
        order means nothing, by its bytes, by a record of a field unknown to it;
        a record's own order; every field kept, each as cell.proto's descriptors
        list it, so one that a later version adds too, but what drew a shape),
        and of the Drawing's cells and devices by name, in
        draw_layout_finish_test and draw_subcells_test; and golden_tests.rs
        holds every field of Geometry, by golden.proto's descriptors, changing
        the whole hash and its parts'. The golden file reader's refusals are
        worded by the format ("a golden file doesn't hold ..."), and
        golden_update's hint names block_golden.py's flags. Gate: the `draw`
        program the same bytes; every golden test passing against the committed
        files, none changed.
    - **12d, golden.py out of `ledare/layout`,** done, so that `golden/` can
      hold Python: a module of that name hid the directory, as Python took
      `ledare.layout.golden` to be golden.py. golden.py is golden/golden.py, its
      test golden/golden_test.py, and its `Shard`, which tests shard their draws
      by too, tools/python/shard.py; its readers import it from there and change
      nothing else: the stick cases' fixture_golden_test, fixture_goldens and
      fixture_goldens_test, framework_tests' current_mirror_golden_test and
      stick_layouts_check_test, generate.py and generate_test, block_golden.py
      and block_golden_test, layout_test and subcells_test, and of `Shard` alone
      framework_tests' proof_soundness_test and buck_stage_stick_test. golden.py
      goes when they do: 12c's `cell_drawing` users and `layout_golden_test`'s
      goldens, and the Python drawing that the stick cases' goldens and the
      framework tests draw by.
    - **The cornered answers** (cornered_answers, cornered_update and
      cornered_answers_test), done: in `golden/`, after 12d. cornered_answers
      asks KLayout directly for its cases' meetings, through cornered.proto's
      Python binding, and cornered_update writes them as text into the
      workspace, testdata/cornered.txtpb at the package root. Bazel compiles
      that file to binary (`:cornered_binpb`), which the crate `cornered`'s test
      in model/ reads through the proto's Rust binding. So the proto, its
      bindings and both files stay at the package root, as model/ depends on
      nothing below it, `golden/` among them. corner_cases.py stays with its
      readers, connectivity_test and corner_check_test; cornered_answers reads
      it from there.
13. **The render** moved as it is to `ledare/view/layout/`, beside the GDS view
    that is held to its images: render.py, KLayout's view and
    `<block>_<pdk>_render` stay (Decided 9), with the PNG that agents read and
    an MR description shows, where a page can't go. Done, a move alone; a
    comment of the view's test that names its old path waits (Follow-ups, "The
    comment that names the render's old path"). The profile went with the Python
    drawing, at 7c-1: it was cProfile's, of a drawing that no longer runs in
    Python, and a Rust profile is `perf record` on the drawing program
    (layout.md, "Profiling a layout").

### Part C: sign-off

Each check stays a package of its own in `ledare/signoff` (verification.md,
"Finished-block checks live in `ledare/signoff`, ..."). Its measuring becomes a
crate, which its Python calls through its program's extension until the program
is Rust; then the program swaps, as the drawing's does (Decided 15). The checks
of the drawn cell wait for step 2's library, the cell tree read from the cells'
message in Rust (`flat`, `walk`, a placed block's nets), which all of them read.
The checks of simulations read what the pool gave as data, not the pool (Decided
16). Each step's MRs go smallest first; those that rerun the same actions go in
one train, as the trains are bound by throughput.

Each MR's hand-in bar, for its review's findings:

- **Fixed outright:** a test that can't fail, a regression against the base in
  time, memory or results, and a change of semantics, of values, errors or their
  order.
- **An adversarial worst case that the base shared:** fixed where the fix is
  under about 80 lines, and otherwise recorded in the MR's description as a
  follow-up, with the reviewer's case and that the base shared it.
- **A count test** counts work where the comparisons are made, and holds a
  bound: one that is meant to show excess work fails on the old implementation,
  restored, before hand-in. A pure port may keep the old count, and zero is the
  right count where a case should do no work.

14. **The shared code,** two MRs in one train, as each reruns every sign-off
    report once:

    - **14a. The report's crate.** Done. Rust protos of report.proto, the PDK's
      signoff.proto, model_bins.proto and estimates.proto, with those that they
      import; and four crates, each with a binding of its own, as each rule has
      its own readers (Decided 15):

      - `signoff_hazards`, the catalogue's hazards (hazards.py), found from the
        catalogue's descriptor, which it compiles in, so that a hazard added
        reaches Rust without a list, through `_hazards`; and those that a
        catalogue answers as unchecked, of what the report reads of each hazard,
        its answer's member and its reason, which alone cross from Python, not
        the catalogue's bytes. The sign-off program and the catalogue's judge
        (catalogue.py) both load it, and neither loads the other's crates.
      - `signoff_report`, a report begun with the hazards that the PDK answers
        as unchecked, bound by the sign-off report's extension,
        `ledare.signoff._report`, to which step 15 adds the checks' crates. No
        test's program may link it (`reading_measuring_crates_test`).
      - `signoff_items`, a device's item (items.py), through `_items`, which the
        sign-off program and the pool checks' programs load: the voltage check's
        program, which shares it, links neither the catalogue's crates nor
        `_report`'s (`voltages_signoff_crates_test`), so that a new hazard
        reruns none of its actions.
      - `signoff_holding`, the pool checks' tolerance (holding.py), through
        `_holding`, which the pool programs and their judges loaded then. It
        computes over a quantity's own arithmetic, so that the binding held
        numpy's arrays with Python's operators, to the type and the bit, and
        Rust's checks hold `f64`s; the binding went in 16i-15a, the crate linked
        by the Rust that holds a value.

      Gate: every block's and fixture's sign-off report the same bytes; the
      judging programs' import tests (`reading_measuring_imports_test` and the
      judging libraries') pass, and what each program links (`no_target_test`),
      the tolerance's crate among them (`reading_holding_crates_found_test`) and
      no measuring crate.

    - **14b. The answers as files,** scoped to their readers (Decided 17): an
      action of ledare/pdk's for each set of readers writes the answers as their
      programs fill them, with the fill's record; each check reads its file in
      place of its fill, and what reads the descriptor itself still does. Gate:
      every report the same bytes; and, by the actions' keys, two mutations of a
      block's own exceptions file. A decline or override of a check-only figure
      reruns that check's test and the table alone, the fill's, measuring and
      planning actions cached; one of a planned electromigration column reruns
      the planner and the pool's checks too.

15. **The checks that read the drawn cell alone:** the fourteen of the
    `<block>_<pdk>_signoff_report` action (main.py's), then matching's geometric
    rules and the DRC report's adapter. Each MR moves its checks' measuring into
    crates, one a check, in `ledare/signoff/<check>/`, which main.py calls
    through `_report`, and their Python tests, unchanged, gate them. Each reruns
    every block's and fixture's sign-off report and test, and sign-off's tests,
    and no drawing.

    - **15a. The circuit's checks:** the speed-critical fanout, the MOS
      capacitors, the device sizes and the well bias, which read the circuit,
      the PDK's model bins and what a cell records (its dummies, its guard
      rings), not its shapes; the crate `circuit` gains the intents'
      `speed_critical`. Done: the crates `speed_critical_fanout`,
      `mos_capacitors`, `device_sizes` and `well_bias`, each in its package,
      their modules' Python handing them data, as main.py is Python until 15g:
      the circuit, the answer, the bins and a cell's dummies as their messages'
      bytes, and each cell's guard rings, once a cell, as plain data
      (`well_bias::Cells`), which 15g's program builds from the cells' message;
      the walks name a placement by its parent (`signoff_items::Placements`),
      and the natural order of names is `circuit::names::natural`.
    - **15b. The taps:** the tap distance, the tap contacts and the butted taps,
      which share the fingers, the tap distances and a finger's item. The tie of
      device classes is broken by name, with the test that pins it, as !1217
      broke it. Done: the crates `tap_distance`, `tap_contacts` and
      `butted_taps`, each in its package, their modules' Python handing them the
      fingers, the taps' drawing and a cell's own taps as plain data, and each
      cell's dummies once a cell (cell_tree.py); the tap distance measures a run
      through the measure that its caller gives, its Python's `taps.measure`, so
      that !1217's subprocess test, unchanged, holds the tie in Rust, and a Rust
      program will give the crate `taps`' own.
    - **15c. The U-shaped diffusion, the redundant cuts and the routing over
      resistors,** with passive_units.py, which matching reads too. Done: the
      crates `u_shaped_diffusion`, `redundant_cuts` and `resistor_routing`, each
      in its package, and `passive_units`, with a binding of its own,
      `_passive_units`, which the sign-off program and matching's both load
      (Decided 15); their modules' Python handing them the cells' shapes as
      plain data, each net as the cell's `Nets` name it and the cells'
      statements of single cuts read in Python until the Rust cell tree reads
      them.
    - **15d. The contact coverage and the guard rings.** Done: the crates
      `contact_coverage` and `guard_rings`, each in its package, their modules'
      Python handing them the cells' shapes as plain data, each net as the
      cell's `Nets` name it, and the guard rings the PDK's rules as their values
      or `Tech`'s errors, raised where the Python first read them.
    - **15e. The matched cuts.** Done: the crate `matched_cuts`, of the
      geometry, a finger's lands, the climb to the first vias, a resistor's
      strips and a cut's enclosures, which matched_cuts.py calls with the cell's
      shapes by layer as plain data, each net as the cell's `Nets` name it; the
      Python keeps the circuit's part, the matched devices, their items and
      order, the statements and the findings' words.
    - **15f. The source's taps,** which redraw the rows from what the cell
      records, through the crate `rows`. Done: the crate `source_taps`, of the
      geometry that the check reads, the taps under their implants and wells,
      each source's region and nearest tap, the fingers of each recorded row,
      and whether a row or a tap drawn again is the cell's; the rows and the
      taps drawn again through the rows' crate as its Python calls it, until the
      Rust program calls it.
    - **15g. The program:** main.py's own part (the G13 records, the excepted
      end pads), then `signoff report` a Rust program that reads the cells'
      message, the circuit, the PDK's files and its answers' file and writes the
      same report, with a mode of the circuit alone for the sweep, and main.py
      deleted (Decided 18), its callers, the checks' tests, the conformance
      tests and the sweep, running the program through measuring.py. Gate: every
      block's and fixture's report the same bytes, and a sweep's `signoff`
      column the same, a schematic-only sweep's among them. 15g1, main.py's own
      part, done: the crate `signoff_records`, which reads the cells' message as
      a tree (`cell_tree::Tree`) and records the statements of the rows' least
      figures and of gaps alike, the G13 findings, the least-width lines and the
      end pads, which main.py calls through records.py with the cells' message
      and the PDK's descriptor; the unit tests of the two files moved to its
      Rust tests, the cases that a guideline's reader reads staying in
      excepted_end_pads_test.py, through records.py. Many queries one at a time
      read a tree of boxes packed once (the crate `signoff_boxes`), which the
      source's taps read too. The estimates' records (`record_estimated`) move
      with the program, which reads the fills as the answers' file keeps them.
      15g2, the taps' checks onto the cell tree, done: the crate
      `signoff_cells`, whose `Cells` reads the cells' message, the circuit and
      the rules once, draws the taps and finds the fingers once (the crates
      `taps` and `fingers`), and runs the tap distance, the tap contacts and the
      butted taps on their crates, which main.py calls through `_report.Cells`,
      the fingers that the other checks read among them, so that a `measure`
      finds them once; the three modules keep their Python inputs for their own
      tests until 15j moves them, and the Rust tests hold what those gave as
      made-up fingers. 15g3, the conductors' checks, done: the contact coverage
      and the redundant cuts in `signoff_cells`, on their crates, of the cell's
      shapes by layer and its nets, the coverage's ranking of its items with
      them and the cuts' statements of single cuts walked from the tree; the
      routing over resistors moves with the matched cuts, as both read the
      passives' units. 15g4, the passives' checks, done: the matched cuts, of
      the matched fingers' and resistors' strips' cuts, their judgements for the
      deck, their findings and the stated answers, and the routing over
      resistors, of the passives' units read from the tree, in `signoff_cells`
      (matched.rs), the matched devices' cuts found once for every reader of
      them. A follow-up for 15g6: `Cells` holds the cells' tree until the
      routing over resistors, its last check, about 5 MiB over base on a report
      of 30,000 nets, which the Python cells' removal outweighs. 15g5a, the
      rings' checks, done: the guard rings, of the cell's every shape flat, its
      nets and its bounding box, the rules asked of the descriptor's where the
      Python first asked them; the well bias's second rings, of what each cell
      records; and the U-shaped diffusion, of the top's own COMP and fingers, in
      `signoff_cells` (rings.rs). 15g5b, the source's taps, done: their
      redrawing in `signoff_cells` (sources.rs), each part of the drawing's rows
      and taps drawn again from what its cell records through the rows' crate,
      which it calls itself; no check reads the Python's cells, which main.py
      makes only for what they refuse until the program reads the cells its own
      way. Its parts' walk is a loop, so that a hierarchy deeper than Python's
      recursion, of which `_Rows.of` raised a RecursionError, is measured, as
      layout_library.md walks a hierarchy of any depth; a row's move past 64
      bits, at which the rows' crate panicked, is refused as an OverflowError
      before the crate moves it. 15g6a1, the program's parts, done: what the
      Rust program reads with no Python, each tested in its own package: the
      catalogue's answers read of its bytes by the hazards' descriptors
      (`signoff_hazards::answered`, `field_index`), names' digits by a table of
      Python's Unicode digits (`signoff_items::Unicode`), which a test holds to
      the build's Python at every code point and its version, and each failure
      of the cells' checks in the class and the words that Python raised
      (signoff/cells/python.rs). 15g6a2, the program, done: `signoff`, the Rust
      program of the report action (signoff/program, `//ledare/signoff:report`
      its alias), which reads the cells' message, the circuit and the answers
      file, and the PDK's descriptor and models' bins of its runfiles by the
      PDK's name, and writes the report as main.py wrote it (`signoff report`),
      and a circuit's alone as `measure_circuit` gave it (`signoff circuit`); an
      error that main.py let through ends it with status 1, its Python class and
      words on stderr as the last line of a traceback gives them,
      `<class>: <words>`. The tree read once serves the records and the checks,
      and no Python cells are made, which retires 15g4's 5 MiB. 15g6b, the
      callers, done: measuring.py's `measure` and `measure_circuit` run the
      program as a process on files, each written to the test's TEST_TMPDIR,
      through programs.py's `run`, which raises the program's error as the
      Python class that it names, with its words, for the checks' tests, the
      conformance tests, gaps_alike_test.py and the sweep; the program takes a
      PDK's descriptor and models' bins as files (`--descriptor`, `--bins`), for
      a PDK that a caller makes; and main.py deleted, its dummies' test a Rust
      test of the program's, and the program's own test holding it to what
      main.py gave of each command line and file. The refusals keep main.py's
      order: where the answers' fill, which stays Python until 15j, fails, the
      program reads the cells first (`signoff cells`), so that their refusal
      comes before the fill's.
    - **15h. Matching's geometric rules** (matching_measures.py,
      matching_passives.py), crates bound by matching's own extension,
      `ledare.signoff.matching._matching`, which matching.py calls. The rules'
      names and how a group and a figure are named (matching_rules.py), which
      matching's judge (matching_reading.py) reads too, stay Python until the
      judges move (16i), so that the judge loads no measuring crate. The
      geometry calls matching's wiring, which stays Python until 16g; the seam
      is a round trip, as matching.py makes it today: the crates give the
      groups' members, their sides and the nets to resolve, which
      matching_wiring.py's `same_wiring` reads, and take back the rule and the
      parts that it gives. Gate: every block's matching report the same bytes,
      and the judging import tests, matching's judge's among them, unchanged;
      reruns the matching reports and their tests alone. The cell's reading
      stays Python until 16g too: its `Measured` reads the fingers, the
      passives' units and the nets through the layout's extension, whose values
      matching's own can read only as Python's attributes, and the program reads
      the cell's message only from 16g, when the wiring needs it, so that a
      reading in Rust now would be written twice. The crates take plain data
      instead, handed across once per cell (`Measured.crossed`: each finger's
      fields, the units, the conductors by layer, the diffusion and the
      contacts), which 16g's reading builds in that builder's place. In two MRs:
      the transistors' rules, then the passives', which share the rules that
      read places alone; the second deletes the Python's copy of those, so that
      the cell crosses once and nothing of it is kept in Python, each cell
      carrying what its groups' rules read alone.
    - **15i. The DRC report's adapter,** drc_check.py's reading of the DRC
      package's structured report (its `Report`) with the cells, a program of an
      action of its own, split from the run of the package's decks, which stays
      the package's ([drc/README.md](../../drc/README.md)). The run's native
      KLayout database, which the package names `klayout_drc.lyrdb` and Ledare
      publishes as `drc.lyrdb` for the test and the table, stays its output.
      Gate: every block's adapted report the same bytes; each database checked
      at its own interface, Ledare's `drc.lyrdb` (drc_check.py's) and the
      package's `klayout_drc.lyrdb` (its runner's test), and their findings
      compared on a fixture with violations; and every DRC test's verdict the
      same. The split reruns every block's DRC once, after which an edit of the
      adapter reruns the adapter alone; in a train that reruns DRC anyway.
      15i-0, the package's part, done: `//drc:check`'s `--top` and its rule's
      `top` optional, the GDS's one top cell checked where none is named. 15i,
      the adapter, done: DRC of a layout is two actions, `//drc:check` with no
      top and `drc_adapt`, a Rust program (signoff/drc/adapter.rs), which writes
      the DrcReport as `adapt` did and publishes the run's databases in Ledare's
      names; drc_check.py's `adapt` runs it as a process for a sweep and the
      tests, its Python deleted.
    - **15j. The tests move:** each check's tests of plain data become Rust
      tests in its crate; those that draw, the conformance suite among them,
      fixtures of data, the cells' messages that the tests' Python writes and
      the reports that they must give, run through the program; the bindings and
      the Python checks are deleted, but matching's, whose program swaps in 16g,
      which deletes its bridge. An MR a few packages, smallest first. The first,
      the taps' (the tap distance, the tap contacts and the butted taps), made
      the fixtures' means, which the others reuse (verification.md, "A sign-off
      check's tests read fixtures that a test-only generator of its package
      writes as a build's action, ..."): a package's generator
      (signoff/fixture_files.py, signoff/check_fixtures.bzl), its Rust tests'
      reading of the fixtures (signoff/fixture_reading.rs), and the golden test
      of its checks' part of the reports (signoff/report_goldens.py). The tests
      of the extension's `Cells` stay until the seventh deletes `_report`. The
      second, the circuit's checks' (the speed-critical fanout, the MOS
      capacitors, the device sizes and the well bias), added fixtures of a
      circuit alone and the reports of it, and the PDKs' models' bins and
      descriptors, which the generators write too. The third, the conductors'
      (the routing over resistors, the U-shaped diffusion, the redundant cuts
      and the contact coverage), added each PDK's catalogue filled from Ledare's
      estimates; the rows' test of a ring's taps reads the U-shaped diffusion
      from the program's report. The fourth, the guard rings', reads a cell's
      recorded rings and its nets as its parent names them (fixture_reading.rs's
      `geometry` and `named`); the tests of turned and flattened children read
      the guard rings from the program's report. The fifth, the matched cuts',
      reads their fixtures on each PDK's own descriptor though drawn at
      `fixture_pdk`'s tap distance. The sixth, the source taps', reads each
      source that the program measures (`Cells::sources`, made public for it);
      the tests of turned and flattened children's sources are Rust's, on their
      packages' build outputs. The seventh deleted the sign-off report's
      extension, `_report`, with report.py and records.py: the tests of the
      records read the program's, the end pads' and gaps' tests running it as a
      process through measuring.py, the passed pins' reading the build's report;
      the report's tests are its crate's, and the tests of what the binding took
      went with it. The eighth moved the conformance suite's cases of the
      hazards that the program checks to fixtures: its layouts a library of
      their own that judges nothing (signoff/hazard_fixtures.py), drawn by the
      suite's generator (conformance_fixtures.py), and the suite reading the
      program's reports of them; the cases of the decks still draw their layouts
      and run DRC in the test.

16. **The checks that read simulations.** The pool's planning, its benches and
    the reading of its results stay ledare/spec's and ledare/sim's Python
    (Decided 16); each check's measuring from what the pool gives moves.

    - **16a. The sparse solver, by trial** ([Open questions](#open-questions),
      2): candidate crates, each pure Rust, sparse LU or, as the matrices are
      grounded Laplacians, symmetric positive definite, sparse Cholesky, factor
      and solve the matrices that the electromigration mesh, the symmetry
      check's resistor networks and matching's wiring give on every block,
      recorded once from the Python; each against SciPy's `splu`, by the
      figures' largest difference, its time and its memory. The MR takes one and
      records it, with the rejected, in verification.md's entry on sparse
      factorization. It moves nothing. It took faer's simplicial Cholesky; the
      ports' reviews then found it less accurate than SciPy where networks are
      ill-conditioned, and faer's simplicial LU, its columns in SuperLU's order,
      equilibrated where a pivot rounds to zero, replaced it, at about 1.3 times
      SciPy's time on the largest system, refusing nowhere that SciPy solved.
    - **16b. The planners apart.** The hot carrier, electromigration and
      symmetry programs are each their pool's planner as well as its report's
      program (ledare/spec/simulation.bzl runs their `plan`): each planner
      becomes a Python binary of its own, which the pool's rules run, and the
      report's program another. Gate: each pool's canonical solver requests the
      same bytes, and every report the same.
    - **16c. The readings.** An action of the pool's, its Python, writes for
      each check that reads a pool what it reads, in a message of sign-off's,
      `readings.proto`, which the check reads in place of the pool: the spec's
      declarations that its report records (each DC state and activity by name,
      or why there is none, a hook refused among them); each state's currents
      and voltages at each condition and set of resistances, each activity's
      waveforms over its period, the hot carriers' channels; the
      electromigration check's steering of a state's pairs; and for symmetry,
      the calibrated operating points, the passive units' results and the
      extracted netlist's cards as ledare/circuit's external_spice.py parses
      them, its parse ledare/circuit's until its proposal. Gate: every report
      the same bytes, on the blocks and on fixtures of an empty pool, a refused
      hook and a netlist's naming error.
    - **16d. The voltages and the diode bias,** then **16e. the resistor
      currents, the preferred resistor current and the high-voltage wells,**
      then **16f. the hot carriers:** each check's measuring from the readings a
      crate behind its program's extension, then its `*_main.py` a Rust program,
      one for every block and PDK, which the block's action gives the PDK's
      descriptor and, where it reads it, its sign-off file, so that it carries
      none; a sweep and the tests run it as a process on those files (Decided
      18), through ledare/signoff/programs.py, which raises again what a program
      writes to stderr that it failed with, `<class>: <words>` of exit status 1,
      its class by its traceback's name, one helper for every program; the
      system's errors in Python's classes and words by python_os.rs, which the
      sign-off program shares. Of readings built in process, the program is run
      first without the pool's part, and exits 3 where its check reads the pool
      (signoff/pool_program.py), so that the pool is read where the Python read
      it alone, and a sweep writes a variant's readings once for the checks that
      read the same, and the part apart (`--pool`), which stands for the
      readings' own whole, as readings.py's `_pool_part` read a part of `_pool`;
      the hot carriers' own pool of channels likewise, read after the
      electromigration check's (`--channels-part`, `--channels`), anew each time
      the check reads it, its arrays of their NumPy shapes
      (channels_part.proto). Answers filled in process, every check's, make each
      fill's record where the check asks for it: the program is told each fill
      whose record couldn't be made (`--unrecorded`), and reports what making it
      raised where its check reports it, or names the fill and exits 3, for
      pool_program.py to raise it; from 16d to 16f a sweep made every record
      first, which base never did. A sweep's program is told so
      (`--in-process`), and its error is the check's own, as the Python's
      `measure` gave it, where the action's names a declined column that would
      have covered the use, as pool.py's `main` named it; from 16d to 16f a
      sweep's named it too, which base's never did. A check that reads the cells
      is given their library, as the layout action writes it, which its crate
      reads as a tree (`cell_tree`). A resistor's width, a cell's coordinate in
      um and a MOSFET's squares are ints divided as Python divided them, rounded
      once (python_int.rs), which a double's quotient isn't past 2^53. The
      voltage check's integral of a waveform keeps NumPy's order, which a test
      of waveforms that expose rounding holds: NumPy 1.26.4's on x86-64 with
      AVX-512, as the crate `signoff_numpy` (ledare/signoff/numpy.rs) reproduces
      it, a sum pairwise within the ufunc's buffer of 8192 elements, of two NaNs
      the one that its compiled adds keep, `np.maximum`'s second operand of two
      equal zeros, and `np.max`'s eight lanes, which give a zero's sign and a
      NaN's bits, the same on every CPU; numpy_test.py holds it to NumPy itself
      where NumPy dispatches those kernels, and fails on another version.
      NumPy's error policy the crates take as its default, which warns of an
      invalid operation, `inf - inf`, and goes on: a caller's
      `np.errstate(invalid="raise")`, or warnings made errors, which no test
      sets around the checks, raises nothing in them. pool.py's `main` stays for
      the poly programs. Gate: each report the same bytes.
    - **16g. The electromigration check,** in MRs that one train may carry, each
      gated alone: the mesh and the network, integer geometry, the same bytes,
      the crate `em_network` through electromigration's own extension, the cell
      read in Python until the program's MR, which reads the cells' message:
      until then its callers, measure.py, poly.py and matching's wiring, hold
      Python cells, and the cell crosses once to the crate, as the plain data
      that network.py reads of it, its arrays coming back as NumPy's views of
      the crate's memory; the solve, by 16a's crate, its figures within the
      tolerance that the MR states (Decided 8); its program; then the poly
      currents and narrow poly, which read its network, whose programs swap
      last, pool.py's `main` gone with them. Then matching's wiring, which reads
      the same network, its sparse solve and the dense inverse after it compared
      end to end, resistances and verdicts; then matching's program, which reads
      the block's schematic origins as data where it imports the block's
      generator today, with the mode without the build's attestations of the
      children that the sweep runs, its callers moved to the program and its
      bridge deleted. Gate: every block's matching report the same bytes, and a
      sweep of a block with children through that mode, its `matching` column
      the same. Matching's wiring, done: the crate `matching_measures`'
      wiring.rs, through matching's extension, the cell crossing as network.py's
      `crossed` reads it, every verdict and word as the Python's but the noise
      of a mirrored pair's spread, its members' wiring within 2.2e-10 of the
      Python's. Matching's program, in three MRs: the origins (6a, done), each
      block's `matching_origins` action, so that the report's imports no block's
      code; the cell read in Rust (6b-1, done), the crate `matching_cell`; the
      report and its program (6b-2): first the program,
      signoff/matching/matching_report.rs over the crate `matching_check`
      (report.rs), one for every block and PDK, which the action gives the PDK's
      descriptor and sign-off file, every block's matching report Python's bytes
      (6b-2a); then its callers, the sweep and the tests, running it as a
      process, and the Python's measuring and matching's extension deleted
      (6b-2b, done), a sweep's matching column its Python's bytes; network.py
      and mesh.py are the electromigration package's own since, which only its
      tests carry.
    - **16h. The symmetry check,** its resistor networks from the readings'
      cards, solved by 16a's crate, its calibration from the readings; its
      figures within its MR's tolerance. Its report's program carries no Python
      SPICE parser, which 16c's still does, through check.py, mirror.py and
      ledare/layout's names.py and parasitics.py: a runfiles test of the actual
      report binary forbids ledare/circuit/external_spice.py. In five MRs, each
      in the crate `signoff_symmetry` (ledare/signoff/symmetry): the readings'
      cards, the names and the capacitances; the networks and their solving; the
      pairs' comparison (16h-3a); the groups' comparison and the calibration
      (16h-3b); the program and its callers. 16h-1, done: the cards as
      external_spice.py's `Card` and `number` read them, names.py's matching of
      the extracted devices with the schematic's, its flat walk a loop, and
      parasitics.py's capacitances, exact, with no caller yet. The walk refuses
      a hierarchy 300 levels deep, as the drawing program does, where Python's
      recursion refused one of 495: a band of 301 to 494 levels that Python
      walked, which no circuit nests; and it walks a module that gave no devices
      once. 16h-2, done: the networks of the readings' R cards and mirror.py's
      resistances and potentials, solved by 16a's crate's LU. The MR's
      tolerance, under Decided 8: each figure within 1e-7 of the largest figure
      of its kind in its call, or no farther from the exact figure, by
      fractions, than mirror.py's, where the network is so ill-conditioned that
      mirror.py's own error passes 1e-7 (every block's within 1.1e-10). Each
      refusal is mirror.py's, but where a conductance isn't finite, which the
      grammar never gives; a current that isn't finite leaves NaN in its piece
      of the network, where SciPy left NaN or an infinity by its factor's shape.
      16h-3a, done: mirror.py's `compare`, its flat mirror walked on a stack of
      its own and refused 300 levels deep as the names' walk is, every name,
      count and order mirror.py's, the capacitances exact and the resistances
      within 16h-2's tolerance, no verdict changed on any block's readings.
      16h-3b, done: mirror.py's `compare_groups`, at the readings' calibration,
      its units' spreads looked up by buffa's encoding of the units as Python's
      dicts by their serializations, every group's name, grade, rules,
      comparisons, limits and shortfalls mirror.py's, its sums Python's
      compensated `sum`, the exact figures (capacitances, the calibration's, the
      limits) the same bits and the solved within 16h-2's tolerance, no verdict
      changed on any block's readings (16h's gate, deleted in 16j, which stated
      each check's least margin, of every comparison and of the solved ones).
      16h-4, done: the report a Rust program, symmetry_report.rs, one for every
      block and PDK, which the action gives the PDK's descriptor; check.py's
      report path deleted; a sweep and the tests run the program as a process
      (symmetry_program.py), of readings built in process, the program asking
      their calibration request by request, each occurrence apart, and exiting 3
      with what it asks, so that no simulation starts before the comparison asks
      for it and a simulation's error is raised as itself. The nearest
      comparison of a rule is named by the tie of the electromigration check
      (verification.md, "Of tied places, the first is named"). Of every block's
      217 reports, 179 are base's bytes and 37 differ in solved figures alone,
      within 5e-11 of their unit's largest; mirror_bank on gf180mcuD names M0
      against M4 by the tie, where base's last bits named M2 against M4; no
      verdict changed. The runfiles test of the report's program forbids
      external_spice.py (`report_program_imports_test`).
    - **16i. The judges.** Each check's verdict library (the `*_reading.py`,
      electromigration's report.py, pool_reading.py, catalogue.py,
      guidelines.py, report_files.py) a crate, then reading.py and
      answers_reading.py Rust programs, each the tests' that it is today and
      apart from every action's program (verification.md, "No action's program
      contains a test's judging code"), with the modes that the sweep reads
      (Decided 18): the pool checks' shortfalls, which shortfalls.py counts
      today and which moves here. Gate: every check test's verdict and words the
      same; a sweep's columns and the sign-off tables' lines the same; reruns
      every check's test. Each crate first behind a binding of its own, which
      its Python gives, so that the tests, the sweep and table.py call it as
      they call the Python; the bindings are temporary, and go in 16i-15, when
      the sweep and the tests read the programs' results. The sign-off table
      linked the crates themselves
      ([signoff_table_in_rust.md](done/signoff_table_in_rust.md)), whose last MR
      deleted table.py, so 16i-15 waited on the sweep and the tests alone. The
      electromigration judge's crate and the poly currents reading's each leave
      their marks on a `&mut` report, or give a plain function that does, beside
      what their bindings need, with a test in the crate's package, so that the
      sign-off table's last family MR needs nothing added to them (agreed on
      2026-11-27). Each crate MR's gates: every check test's log and outputs the
      same, the tables the same, a sweep's columns where it reads the crate, and
      a parity probe of base's Python against the binding on every block's and
      fixture's inputs and mutations of them. 16i-1, done: listing.py's reading
      of what a block lists (the crate `listing`), Python's `float` of a str
      (`python_float`) and pool_reading.py's verdicts on an opt-out
      (`pool_reading`), each a judge's, with its binding; a str as its code
      points, `encode("utf-8", "surrogatepass")`, so that every lone surrogate
      crosses whatever the filesystem's encoding; each refusal raised by the
      Python, of the binding's parts, so that its chain is Python's own; and the
      Python reading a report as it did, branch by branch, the crate writing the
      words. 16i-2, done: the high-voltage wells', the resistor currents' and
      the diode bias's verdicts, every str that their bindings take its code
      points. 16i-3, done: the matching verdict (the crate `matching_reading`),
      with matching_rules.py's rules, levels and names copied as the crate
      `matching_rules`, which matching.py's Python keeps until the check's
      program is Rust, a test holding the two alike; the summary wrapped as
      `textwrap.fill` wraps it. 16i-4, done: the hot carrier verdict (the crate
      `hot_carriers_reading`), its marks of the report events in the Python's
      order, which the Python makes on its own message, so that what the message
      refuses leaves it as the Python's did. 16i-5a, done: the voltages' holding
      (`hold`, in the crate `voltages_reading`), the marks of its copy replayed
      so; 16i-5b, done, in two: CPython's list sort (5b-1), by which the
      voltages' summary orders keys that may hold a NaN as Python did, and the
      voltages' words (5b-2), `judge`'s marks replayed as `hold`'s are, a
      finding handed back by its list and place. 16i-6, done: the symmetry
      test's verdict and summary and LVS's words, out of reading.py into the
      crate `layout_reading`. 16i-7, in three: the package guidelines' verdict
      (7a, the crate `guidelines`), its files of declines read in Python; the
      catalogue (7b); and answers_reading.py's verdicts and words (7c). 7a,
      done. 7b, done: catalogue.py's judging (the crate `catalogue`), its
      hazards found from the catalogue's descriptors, as `signoff_hazards` finds
      them. 7c, done: answers_reading.py's verdicts and words (the crate
      `answers_reading`), its reading of the reports and its printing left in
      Python. 16i-8, done: the electromigration verdict, report.py's (the crate
      `electromigration_reading`), which marks a `&mut` report as the Python
      marked its message and records each mark for the binding to replay, so
      that the sign-off table's Rust calls `as_taken`, `judge`, `wires_of`,
      `columns`, `judged_of` and `item` as they are; the reading of what a
      target lists, the report's columns and a wire's judged figures left in
      Python for its callers there. 16i-9, done: the poly checks' verdicts,
      poly_currents_reading.py's (the crate `poly_currents_reading`), of both
      keys, `poly_currents` and `narrow_poly`, marking a `&mut` report so too, a
      net's runs held to the target's own figure and ordered as the action
      orders them, by ties.py's order and, where a ratio is NaN or a run's drop
      is critical, by CPython's list sort (`voltages_reading`'s). 16i-10, done:
      report_files.py's crate (`report_files`), the runfiles, the undeclared
      outputs, and a report written as text by the descriptors of its own
      message, which its caller gives, so that the crate holds none and the
      program of the tests whose verdicts don't read the PDK's sign-off answers
      carries none of signoff.proto's; the text the spec runner's,
      `reports::text_format`. 16i-11a, done: the tests' Rust program,
      reading.py's (the crate `reading_program`, signoff/reading_tests), its
      command line argparse's of all twelve commands, its words and their
      wrapping, its files of arguments read as the sign-off table reads its, by
      the crate that both use (`argument_files`, moved out of the table's
      arguments.rs, the program's own stand-in deleted), and the tests of `lvs`,
      `electromigration`, `poly_currents`, `narrow_poly` and `hot_carriers`
      switched to it, a report read by its known fields as Python's protobuf
      reads it (`report_files::known_fields`), and its stdout as CPython 3.12's.
      16i-11b, done: the tests of `symmetry` and `matching` switched to it,
      judged by `layout_reading`'s and `matching_reading`'s verdicts and their
      marks set on the report by their `apply` functions, in the order that
      reading.py set them, and the names of groups read within Python's limit of
      an int's digits as CPython 3.12 reads `PYTHONINTMAXSTRDIGITS` when it
      starts (`tests_program::int_max_str_digits`), a value that it refuses to
      start of refused. 16i-11c, done: the tests of `voltages`,
      `resistor_currents`, `preferred_resistor_currents`, `high_voltage_wells`
      and `diode_bias` switched to it, the voltage report held by
      `voltages_reading`'s `hold` and its events set on a copy by `apply_held`,
      the others' marks set by their crates' `apply_marks`, so that no block's
      layout check test runs reading.py; known_failure_test's reports_test.py
      and the sweep's count of the symmetry report (`measured_rules`) still call
      it, which 16i-15d and 16i-15b move. 16i-12's drc part: the tests' answers
      program, answers_reading.py's (the crate `answers_program`,
      signoff/answers_tests), of the parser, files and stdout that both programs
      share, a crate that holds no check (`tests_program`,
      signoff/reading_tests), so that an edit of one program's check reruns no
      test of the other's; its `drc` judged by the answers', the catalogue's,
      the guidelines' and KLayout's crates, the PDK's descriptor read by its
      name and its sign-off file by the name that the descriptor gives, each by
      its known fields, as pdk.py and signoff.py read them, KLayout's files
      copied as CPython 3.12's `shutil.copytree` copies them, and the DRC tests
      switched to it; and `signoff`, the sign-off test, of what the target takes
      of Ledare's estimates applied by the answers' crate (`apply_taken`), the
      sign-off tests switched to it. 16i-13: the sweep's counts of the pool
      checks' shortfalls and of the electromigration check's, the tests'
      program's mode (`reading counts`, signoff/reading_tests/counts.rs), a
      parser of its own beside reading.py's, run by the sweep as a process on a
      file of the report, which writes the keys as a `Shortfalls`; the voltages
      held by the voltages' crate, the block's figures for its transients as the
      sweep has them, in a file (`BlockTransientFigures`) that the voltages'
      count alone reads, so that no figure's reason can stop a count's launch;
      signoff/shortfalls.py deleted. A count that fails is a SweepError of the
      program's error, or of the signal or status that stopped it, where the
      Python's exception escaped; each count costs about 5 ms a report. 16i-14a:
      what a block's arguments say it takes of Ledare's estimates, of its own
      figures for its transients and of what its listings and its children's opt
      out of, read by a mode of the tests' program (`reading arguments`,
      signoff/reading_tests/arguments.rs) that the Python that judges nothing
      runs as a process on files, through one helper
      (signoff/reading_tests/arguments.py): the qualification table's declines
      and overrides, the sweep's figures and the children test's opt-outs, so
      that listing.py's binding has no caller left but the readers that 16i-15
      deletes (the choice of 2026-11-27: the callers take the program's mode,
      not a binding of their own). 16i-15, done: the judges' bindings deleted,
      in two parts (planned on 2026-11-27): first, before the sign-off table's
      last MR deletes table.py, which imports reading.py, answers_reading.py and
      every `*_reading.py`, every other caller moved off them; then the
      deletions. 15a, done: holding.py, its binding and its test, which nothing
      else called. 15b, done: the sweep's counts of the symmetry and matching
      reports, `measured_rules` and `shortfalls`, by the tests' program's
      `counts` mode, and of the sign-off report, `falls_short`, by a `counts`
      mode of the answers program's own, so that the reading program carries
      none of the answers' code (not a Python copy held to the crate, Decided
      16). 15c, done: spec/reading.py's listing, the postlayout entries, by the
      `arguments` mode, which gives a check's listed entries, its declines and
      its overrides as it gives the others. 15d, done: the tests that run a
      reader's `main` in process, check_test.py, known_failure_test's
      reports_test.py, electromigration_report_test.py and matching_test.py, run
      the programs as processes. 15e, done: the hazards' tests run the answers
      program as a process, and read what falls short from its `counts` mode and
      what fails from the sign-off test's words. 15f: the tests that call a
      judge's functions move, package by package, to the crate's Rust tests
      where they hold a verdict, or to the program where they hold the test's
      words, each in the package of the code that it covers; the catalogue's,
      done: deck_checks_test.py and `DescriptorTest`'s two of what a PDK leaves
      unanswered, one Rust test of every PDK's whole catalogue on its decks
      (signoff/pdk_catalogues_test.rs), and the two of the schema read the
      hazards from hazards.py, which judges nothing; the matching part's, done:
      matching_test.py and matching_passives_test.py read the matching test's
      verdict of the tests' program, its `matching` and `counts` modes run as
      processes (matching/judged_testing.py); symmetry's mirror_test's, done:
      its summaries, drops and listings judged by the reading program as a
      block's test runs it (processes.py), on the reports that the Python's
      measurement makes, and its test of the listing files' reading the
      program's Rust test (reading_tests/checks_tests.rs); the diode bias's,
      done: diode_bias_test's verdicts and summaries by the reading program's
      `diode_bias` and `voltages`, as a block's tests judge them (processes.py),
      on the reports that the check's and the voltage check's programs wrote;
      the end pads', done: excepted_end_pads_test.py's cells drawn by a fixture
      generator (guidelines/end_pads_fixtures.py), the sign-off program's
      reports of them read by the DMF.5 marker's reader in the crate's Rust test
      (end_pads_fixtures_test.rs), and their records held whole by a golden test
      of records alone; the conformance suite's, done: each fixture's DRC report
      judged by the answers program's DRC test, the rules that it lists under
      the hazard's key the answer's (`attributed`), the falling short of a
      finding by its counts mode, and the voltage fixture held by the tests'
      program, each as a block's test runs it (processes.py), the unit cases of
      the claim itself the catalogue crate's. 15g, done: report_files.py's
      callers in a block's and a framework test read their files without it.
      Then, after table.py is deleted: 15h, done: reading.py, the symmetry
      verdict's binding (`_layout_reading`) and the program's Python
      (`reading_program`), whose dependency tests take the tests' Rust program
      in its place; 15i, done: answers_reading.py, catalogue.py and
      guidelines.py and their bindings, with the Python answers program, after
      their tests' cases that no Rust test held moved to the crates' tests (the
      guidelines' verdict, the decks' names and kinds held to pdk.proto, and the
      guidelines' lower case held to CPython's through a probe of the crate's,
      python_lower_probe.rs); 15j, done: every `*_reading.py`,
      electromigration/report.py and pool_reading.py and their bindings, after
      their tests' cases that no Rust test held moved to the crates' tests (the
      verdicts' words and marks, and of the matching rules' copy,
      matching_rules.rs, its rules, levels met and names held to
      matching_rules.py, which the check's program keeps, through a probe of the
      crate's, matching_rules_probe.rs); 15k, done, last: listing.py and
      report_files.py and theirs, after their tests' cases that no Rust test
      held moved to the crates' tests (the estimates', the transient figures',
      the listings' and the children's reading, and the eight reports' text,
      held to Python's protobuf's of the reports' own schemas). Each MR's gates:
      every check test's verdict and words the same, the tables the same, and of
      15b a sweep's columns.
    - **16j. The tests move,** as 15j's do. The tests of plain data moved into
      each check's crate first. The resistor currents' MR made the means of the
      fixtures of the checks that read the pool, which the others reuse
      (verification.md, "A check that reads the electromigration check's pool
      has fixtures of what its program reads, ..."): a fixture's readings and
      the other files that the check's program reads, and the reports that each
      check's own program writes of them, run as its action runs it
      (fixture_files.py's `PoolFixture`, `pool_report`); the golden test of
      whole reports of a type that `--message` names (report_goldens.py, a field
      of `ReportGolden` for each type); and the Rust tests' reading of them
      (fixture_reading.rs's `pool_report`). It moved the check's tests and the
      conformance suite's resistor cases to them, `resistor_fixture` into the
      suite's generator, the pool program's test comparing the program on a part
      read in process with the program on the readings' file, and deleted
      resistor_currents.py, its binding and the binding's cases, the program's
      own case of a block under test without its top module kept in a test of
      its own; the programs' `REPORTED` became pool_measuring.py's `ERRORS`, as
      their check's own error, a ResistorCurrentsError, was raised by the
      binding alone, which reading the pool never raises. The high-voltage
      wells' MR gave a fixture the cells that its check reads (`Program.cells`),
      and the golden test a type for each hazard's reports
      (`--message=<hazard>=<type>`), so that the conformance suite's holds the
      resistor currents' and the wells' in one file; it moved the check's tests
      and the suite's wells case to them, the drawn cells' wells found as the
      program finds them in the Rust test, the wells' fixture into
      hazard_fixtures.py and the electromigration check's inverter into a
      library of its own that judges nothing (electromigration/inverters.py),
      and deleted high_voltage_wells.py, its binding and the binding's cases,
      `REPORTED` becoming `ERRORS` as the resistor currents' did. The hot
      carriers' MR gave a fixture the check's own answers file and the readings
      of both pools, each pool's part deferred apart (`Program.answers`,
      `Program.parts`); it moved the check's tests to them, the program's tests
      of readings built in process comparing the program with itself on the
      readings' file where a file can hold them, and deleted hot_carriers.py,
      its binding and the binding's cases, `REPORTED` becoming `ERRORS` as the
      others' did. The voltage check's and the diode bias's MR gave a fixture
      the answers file of the voltage figures that both programs read, the
      case's or the PDK's (`Program.answers`); it moved both checks' tests to
      their fixtures, each Python test reading its reports, the diode bias's
      with its verdict, the pool program's and the readings' tests to the
      programs, the suite's voltage case to a fixture drawn from the figures
      that the program reports of it at rest, the binding's constants test to a
      file of Python's that the build writes, and deleted voltages.py,
      diode_bias.py, their bindings and the bindings' cases, `REPORTED` becoming
      `ERRORS` again. The symmetry pairs' MR moved the tests of mirror.py's
      `compare` to the check's program, as a sweep runs it, of the same
      netlists, and deleted `compare` and the types and helpers that it alone
      used. `compare_groups` stayed, the symmetry planner's, with what it used
      of mirror.py, and so did 16h's gate of the groups, which held the crate's
      groups and `symmetric` to mirror.py's, the only check that held the two
      alike, until the planner asked the check's program what the comparison
      uses; its half of the pairs went with `compare`. The symmetry groups'
      first MR moved the tests of `compare_groups` to the check's program, of
      readings built in process with each case's operating point and units,
      every member comparison read of the gate's Rust lines
      (group_comparisons.py), each rule's shortfalls and figures the report's;
      the case of mirror images of other sizes, which reached the comparison
      only past the circuit's refusal, holds the refusal. The symmetry groups'
      second MR made the planner's calibration ask the check's program what the
      comparison uses (Decided 16), of its matched groups' comparison alone, so
      that the pairs' refusals stay the report's, every block's calibration
      plans the bytes that `compare_groups` planned, and deleted
      `compare_groups`, 16h's gate and what of mirror.py only they used, the
      tests' reader of the crate's lines staying (group_lines.rs). The
      electromigration check's first MR moved check.py's tests to fixtures of
      the check's own (electromigration_fixtures.py), its program given its own
      answers of the PDK's limits in place of the pool's programs'
      (`Program.pool_answers`, check.py's `answers`, which `measure_target`
      gives it too), the inverter's currents, its cell without a net's pins and
      Ledare's estimates of gf180mcuD's limits into inverters.py; the steering
      cases to the crate's functions, of the fixtures' circuits and readings
      (electromigration_fixtures_test.rs), a case of `measure_target` run in
      process holding it to the action's reports; and deleted check.py's
      `differential_inputs`, `steering_problem` and `steered_splits` and their
      bindings. Its second moved measure_test.py's cases of cells of its own,
      what enters their regions given, and poly_test.py's metal measured alone,
      into the network crate's tests (measuring_tests.rs), the judge's summary
      of them held there too (electromigration_reading.rs); measure.py stays
      until the cases of drawn cells move. Its third moved them:
      measure_test.py's cases of drawn cells, and entering_test.py's capacitor's
      plates, to the crate's own measuring of a target (check.rs's `measure`,
      check_tests.rs), of drawn fixtures that the check's generator writes, the
      report's DC states and activities in their order held there;
      report_test.py's, simulation_test.py's and the conformance suite's
      measuring to `measure_target`, the program run in process as a sweep runs
      it, on their own readings, simulated in process where they were; and
      deleted measure.py, measure_test.py and the extension's `measure`, the
      binding's reading of a Python `Tech`'s descriptor going with them. Its
      fourth moved figures_test.py's cases of a period's figures and of what a
      net carries over it to the crate's (figures.rs's `over_periods` and
      `period_carried`, figures_tests.rs), and of each PDK's limits to
      measuring.rs's `figure_limits`, of which figures.py held a copy
      (measuring_tests.rs); and deleted figures.py, figures_test.py and the
      extension's `over_periods` and `period_carried`. Its fifth moved
      solving_test.py's cases, and network_test.py's of flows, to the crate's
      own pieces, exits, feeds and solve (measuring.rs's `components`, `exits`,
      `Feeds` and `Solved`, measuring_tests.rs), each cut's and cross-section's
      current read as the check reads it, the LU's references that a test can't
      compute in its time recorded by a script beside them
      (record_lu_references.py); and deleted solving.py, solving_test.py,
      testing.py's references of flows and the extension's `factor`. Its sixth
      moved poly_test.py's cases of the measuring of poly to the crates' tests:
      of cells of its own to the poly crate's (poly_tests.rs), of cells drawn to
      the poly checks' own measuring of a target (poly_currents_tests.rs), on a
      resistor that the electromigration check's generator draws and the
      inverter, and a gate's faces to check.rs's `inlets` (check_tests.rs);
      poly_test.py keeps its binding's cases until poly.py goes. Its seventh
      measured the conformance suite's poly fixture through the poly checks'
      programs, their reports written by the suite's generator
      (conformance_fixtures.py), the fixture's diffusion the drain of an NMOS
      drawn beside it, whose runs are those that poly.py measured of it; moved
      poly_currents_test.py's cases of `held` to the crate's; and deleted
      poly.py, poly_test.py, the `_poly` extension, poly_currents.py's `held`
      and the `_poly_currents` extension. Its eighth (16i-14b's first) moved
      report_test.py's cases of the verdict and its words to the judge's crate
      (electromigration_reading_tests.rs), its shortfalls of the check's
      fixtures' reports; of the arguments that list what a target and each child
      accept to the tests' program (reading_tests/checks_tests.rs); and of a
      child named by its parameters to pool_readings.py's own
      (readings_test.py); report_test.py keeps its binding's cases until
      report.py's binding goes. Its ninth (16i-14b's second) moved
      check_test.py's judging of the fixtures' reports, and of reports of its
      own, to the judge's crate's tests, and simulation_test.py's to the tests'
      program, run as a process on its report; check_test.py keeps what reads
      the fixtures' inputs, their reports and `measure_target`; and deleted
      testing.py's `check`, `check_inverter` and `Placed`, which judged in
      process. Then the tests move off the electromigration check's network
      binding, `_network`, which only tests and the fixtures' generator carry,
      in four MRs: the first moved ties_test.py's cases to the crate's
      (ties_rust_test) and deleted ties.py, a copy of the crate's ties; the
      second moved network_test.py's cases of networks and
      network_golden_test.py's goldens to a test of the crate's own
      (network_cases_rust_test, of cells drawn shape by shape as the check's
      program reads them), its goldens the crate's networks, every field,
      recorded once (record_network_goldens) where network.py's still held;
      network_test.py keeps the binding's arrays, and network_golden_test.py the
      binding's whole networks, until the binding goes; the third moved
      entering_test.py's cases of the inlets and shapes_test.py's to a test of
      the crates' own (entering_cases_rust_test), of the fixtures' cells, five
      more that their generator draws as the Python drew them, and cells drawn
      shape by shape, each refusal in its whole words; and the fourth deleted
      the binding with what of the Python only it served: network.py, mesh.py,
      inlets.py, the extension `_network` and their tests, and
      `:electromigration`'s deps on them, which check.py never imported. The
      network is the crate's alone since, its Python gone rather than left to
      the pool planners' port, as no planner, reading or report carried it: only
      tests, the sweep and the fixtures' generator did, through
      `:electromigration`'s deps. entering_test.py keeps entering.py's own
      cases, and shapes.py's `Flat`, `plates`, `regions` and `Face`, which only
      the deleted modules called, stay with shapes_test.py (Follow-ups).

    Which checks are in 15 and which in 16 is settled: 15 has those that read
    the drawn cell, its circuit and the PDK alone; 16 those that read a pool or
    the extracted netlist.

### Part D: closing

17. **The last Python `Layout` (done).** Every layout draws through the Rust
    drawing program (`draw`) and lowering program (`lower`). Python `Layout`
    (`ledare/layout/layout.py`, `//ledare/layout:layout`), `placed_gates.py`,
    `layout_state.py`, `routing/lowered.py` (`//ledare/layout/routing:routing`,
    `routing/__init__.py`), `routing/graph_texts.py`, `case_drawing.rows`, the
    fourteen `_core` PyO3 bindings that only Python `Layout` called (and four
    crates no longer linked into `core_extension`: `draw_state_rust`,
    `finish_order_rust`, `placed_gates_rust`, `cuts_rust`), the
    `_EXTENSION_LINKS` carve-out in `draw_dependency.bzl`, and the remaining
    Python-`Layout` tests are deleted (Decided 6; step 8). The routing's tests
    that previously lowered a `Layout` built in Python are tests of the lowering
    on requests built in Rust, of the inputs that each Python test gave, the
    rows' declarations among them, each run through the lowering's program as
    lowered.py ran it, or tests through the drawing program where they read the
    drawn cell's checks, along with the five tests in
    `ledare/layout/rows/capacitor_units_check_test.py`
    (`test_a_channel_below_the_row_passes_drc`,
    `test_the_shortest_leg_with_its_pad_at_the_bounds_space_passes_drc`,
    `test_what_the_lowering_makes_of_a_track_that_no_order_holds`,
    `test_a_track_ordered_above_a_legs_down_rows_bound_is_refused`, and
    `test_what_the_lowering_makes_of_an_order_of_the_tracks_metal_alone`), whose
    graphs either place fixed `BLOCK` columns with a single channel order that
    the script host refuses or omit/reverse orders that the script host refuses
    before lowering. Those five moved in 17h, deleted:
    `draw/lowering_cases/capacitor_units.rs`, their row placed from the script's
    declaration, each lowered by the drawing's own lowering and applied, the
    drawn cell written as a GDS by the layout's own writer, reproducing the
    Python's GDS bytes, and checked by the DRC package's program, with a parity
    gate of its own, `:capacitor_units_parity`, and a recorder of its own,
    `rows_capacitor_units_requests_record` (both retired in step 17 piece 2
    after a final 9/9 parity pass; the Rust `:capacitor_units_cases` and
    `:capacitor_units_test` stay). Where each kind lives:

    - a request written by hand, or a layout of no rows:
      routing/lowering/cases/, the lowering's package's `cases_test`, of the
      lowering's own helpers alone; where the Python test applied what the
      lowering drew of a layout of no rows, or finished or checked the cell, its
      request is built there and its test is in draw/lowering_cases/, which
      applies it to a layout of no rows of the drawing's (rows_cases' `bare`);
    - a layout of rows placed from declarations: draw/lowering_cases/, its
      `rows_cases_test`, below the drawing, as no part of the routing may depend
      on it: the rows placed and each request built by the drawing's own code
      (draw_rows' `placed`, draw_lowering's `snapshot_of` and `first`), each run
      through the lowering's cases' runner; where the Python test applied what
      the lowering drew (`apply_lowering`), it is applied by the drawing's own
      `applied`, and where it finished the cell, the cell is finished by
      draw_finishing's `checked`.

    Each MR holds its built requests byte for byte to those that its Python
    tests made at its base, as the recorder records them, by a parity gate per
    package that a reviewer reruns (`:cases_parity` and `:rows_cases_parity`,
    their commands in cases/gate.rs, until L1 deleted them). A recording holds
    the cases whose Python tests its base still had, so a run that passes reads
    one recorded before any of its cases' tests went, or several merged into one
    directory, each entry a file of its own: at 17g, the rows gate's 78 cases
    those of `5d24e49cf`'s recording with `PathsTest`'s, which
    `routing_paths_requests_record` records run at 17g's head, given its base's
    requests_test.py and request_checks.py by their paths, and the lowering's
    gate's 36 those of `ac2eeca8e`'s. Of a later base's alone, such as
    `787f8d263`'s, the gate finds the cases whose tests had gone unrecorded, and
    ends 1. Since 17h, each gate's program also names the tests that it ports,
    whole modules and classes or tests by their ids, and the gate ends 1 where a
    recorded entry of one is no case, so that a case left out of its `cases`
    fails it too. Recorded requests are not checked in in their place: a
    recording of the package's tests, its rules cleared, is about 1.5 million
    lines of text, a MIM row's request alone 15,000, its placed shapes and the
    rows' copies of them, which no reader could review nor regenerate once the
    Python is gone. 16i-17a, done: the requests written by hand
    (assembled_test.py, reading_test.py, past_64_bits_test.py and
    matched_gates_test.py's waiver), and the layouts of no rows
    (arrays_before_test.py and own_net_test.py). 17b, done: the layouts of rows
    placed from declarations (matched_vias_test.py, widths_test.py,
    supply_wires_test.py and rail_continues_test.py). 17c, done: the layouts of
    segment_cases.py's specimens and of pins alone (own_orders_test.py,
    completion_test.py, site_bounds_test.py, and within_test.py but for its test
    of the way there, below). 17d, done: segments_test.py's cases of the
    specimens and of pins alone, but for its two of graph.py's sugar, below. R3,
    done: routing's native_access_test.py's `NativeAccessTest`, its native
    accesses' joins, notches and fills and their collectors on layouts of no
    rows (cases/native_access.rs, a crate of its own with its own parity gate,
    `:native_access_parity`), the recorder recording that module too. R4, done:
    the rest of native_access_test.py, deleted: its contacts' cuts at heads and
    pins (draw/lowering_cases/contact_cuts.rs, applied to layouts of no rows,
    with its own parity gate, `:contact_cuts_parity`) and its native port's
    window (rows/window_test.rs). R5, done: routing's lowered_graphs_test.py,
    deleted: an author's graphs and the specimens' programs with spacings,
    lowered on segment_cases' specimens (draw/lowering_cases/lowered_graphs.rs,
    with its own parity gate, `:lowered_graphs_parity`), and the stated
    spacing's check by `finish` end to end. 17e, done: single_cut_vias_test.py's
    cases of the vias that statements of single cuts name, and
    end_rooms_test.py's of the rooms of the end pads, but for three that go with
    the Python APIs that they test: single_cut_vias_test.py's two of
    `Layout.state`, and end_rooms_test.py's of relaxed_rules.py's `covers`,
    below. R6, done: the lowering draws a graph the same whatever its objects
    and nets are called, each specimen's program and three_vias' mirrored pads
    lowered with their names and renamed, and every request of the cases of rows
    with every name and net renamed (draw/lowering_cases/renaming.rs,
    renaming.py's `reversing` and `renamed_statements` in Rust); renaming.py and
    its tests stay for their users, the stick cases' and framework_tests'
    checks; the solve's tie order, which these don't reach, framework_tests'
    StrongArmNamesTest holds, drawing the StrongARM relabelled through the
    program. 17f, done: requests_test.py's `RequestsTest`, the first request's
    decision built again and drawn beside the drawing's own lowering of it and
    the drawing request's message read, and room_of_test.py's rooms, but for its
    tests of lowered.py's runners and copies, below. 17g, done:
    requests_test.py's `StatedBackTest`, a lowering's report stated back by the
    statements and gaps that pins.py's `pinning` made of it, recorded in
    routing/testdata/pins_cases.txtpb (draw/lowering_cases/stated.rs), and its
    `PathsTest`, the program's paths through its messages alone (paths.rs),
    whose requests a recorder of their own recorded
    (`routing_paths_requests_record`). 17i, done: sides_test.py's
    `LoweredSideTest`, requests written by hand, rows included, their drawing
    requests arranged by hand as the test's `_placed_again` arranged them
    (routing/lowering/cases/sides.rs), its stated-back reports recorded in
    pins_cases.txtpb with 17g's; and its `SideStatementTest`'s refusal at
    `finish` of a side whose via no lowering held
    (draw/lowering_cases/side_statements.rs). 17j, done: plate_reach_test.py, a
    layout of no rows written by hand, its units drawn by the device library's
    `capacitor_unit` into a cell of their own and its blocks built as
    `Netlist.build` builds them (routing/lowering/cases/plate_reach.rs), the
    words of its two refusals the drawing's (plate_reach_words_tests.rs). 17j2,
    done: capacitor_edges_test.py's and notch_test.py's, a capacitor row and a
    resistor row placed from their declarations, the lowering's requests built
    by the drawing's code of the tests' own pins, and the cells finished by
    draw_finishing's `checked`, a child's cell given the drawing as it is given
    a child's (draw/lowering_cases/capacitor_edges.rs and notch.rs). 17j3, done:
    plate_reach_check_test.py, 17j's case laid and requested again and applied
    to a layout of no rows of the drawing's (`bare`), its units' cell placed as
    a child's and the cell finished by `checked`, each cell written as a GDS by
    the layout's writer or the drawing's and checked by `//drc:check`
    (draw/lowering_cases/plate_reach_check.rs and drc_cases.rs), its requests
    recorded by a recorder of their own (`plate_reach_check_requests_record`);
    plate_reach_case.py is deleted. 17j4, done: notch_check_test.py, 17j2's
    specimen finished by the drawing's finish, whose GDS and circuit as drawn
    are the files that it writes (`Placed::checked`), checked by `//drc:check`,
    by the reference netlist's program, `//ledare/sim:reference_netlist`, which
    the test depends on and runs with the flags and descriptor of the layouts'
    `_reference_netlist` action, so that one writer writes every SPICE netlist,
    and by LVS's `lvs_program report` with the flags of the layouts'
    `layout_lvs` action (draw/lowering_cases/notch_check_tests.rs), its requests
    recorded by a recorder of their own (`notch_check_requests_record`);
    notch_case.py is deleted. 17k, done: matched_gates_test.py's `LoweringTest`,
    `MatchingTest`, `BranchTest`, `EqualTest`, `KeepOffTest` and
    `PlacedGatesTest`, and ledare/layout's `matched_pair_case.py`, deleted: the
    matched pair and its `fixture_pdk`/`drawn_cuts_pdk` variants built on
    `rows_cases::declared` and `rows_cases::place_on`
    (draw/lowering_cases/matched_pair.rs), all 17 recorded lowering cases and 3
    constant/predicate checks ported to draw/lowering_cases/matched_gates.rs and
    matched_gates_tests.rs (running `matching_check::report` in-process and
    checking `statements` constants against `matching_measures`, with their own
    17-id parity gate, `:matched_gates_parity`). These Python tests of the
    package stayed, the Python's own, which nothing in Rust holds but where
    said: lowered.py's encoding of its requests, `EncodingTest`'s 17 cases of
    requests_test.py (its hooks, its reuse of a first request's encoding, its
    nesting and its threads), `RecordsTest`, of the records that `request_of`
    carries, `RowsOfTest`'s three, of the rows that `lowered.rows_of` writes
    into a request, and `DrawingMessageTest`, of messages.py's reading of a
    drawing request's message whose alignment and frames' rows name no row;
    single_cut_vias_test.py's `StaleSnapshotTest` and
    `test_stated_after_a_lowering_is_refused`; sides_test.py's
    `test_a_side_is_a_via_an_item_a_relation_and_a_layer`,
    `test_a_side_stated_otherwise_again_is_refused_and_the_same_one_taken` and
    `test_a_side_stated_after_its_lowering_is_refused`, of `Layout.state`;
    capacitor_edges_test.py's
    `test_finish_skips_projection_work_without_restricted_layers`, its mock of
    `Layout._plate_problems`, whose refusal's words Rust holds;
    end_rooms_test.py's
    `test_a_statement_at_vias_covers_the_cuts_that_they_drew`, of
    relaxed_rules.py's adapter to `relaxed_pads::covers`, which lowers nothing
    and whose via matching relaxed_pads_tests.rs holds in Rust
    (`a_statement_covers_the_cells_own_ends_by_net_layer_and_via`);
    room_of_test.py's
    `test_a_room_is_asked_by_the_runner_that_its_lowering_was`,
    `test_the_room_holds_whatever_becomes_of_lowers_arguments` and
    `UnwritableTest`, of lowered.py's runners, its copies of its arguments and
    its texts; rows_messages_test.py's
    `test_the_snapshot_keeps_whether_a_rail_stands_upright`, of
    `lowered.rows_of`; and segments_test.py's
    `test_same_core_and_path_expansion_on_both_pdks` and
    `test_path_exposes_named_segments_and_turns`, of graph.py's sugar on
    `segment_cases`' layouts; and within_test.py's
    `test_the_way_there_refuses_a_within_by_its_points_at_an_end_or_on_layers`,
    of graph_messages.py's `_within_message` alone, which refuses before any
    request reaches the program; the program's half moved. L4 deleted them, but
    end_rooms_test.py's, which reaches neither lowered.py nor `Layout` and goes
    with relaxed_rules.py, with the other users of lowered.py in routing,
    routing/lowering and stick/cases: routing's lowered_test.py, of lowered.py's
    runs of the program, and segment_cases.py, the specimens that these tests
    and it drew in Python, which draw/lowering_cases' segment_cases.rs draws;
    request_checks.py, with stick/cases' requests_test.py, the cases' own
    `RowsOfTest`; and `lowered.rows_of` and the `Layout` that it read in
    rows_messages_test.py and stick/cases' messages_test.py, which read the rows
    from the placement's message. Its MR maps each deleted test to what holds
    its behaviour or says that it goes with lowered.py or `Layout`, which MR 10
    deletes with graph_texts.py, their last user in routing. The recorders of
    the lowering's requests, the parity gates and the recording's format went
    once every case had moved (L1, done), after the capacitor units' recorder
    and gate, which went with script_rows.py (!1682):
    `//framework_tests:lowering_requests_record`, which recorded the requests
    that lowered.py hands the lowering's program, with the lowering's and the
    Stick cases' test libraries that it ran; `routing_paths_requests_record` and
    `stick_paths_requests_record`, which recorded the requests of the base's
    test modules on request_checks.py, which kept a lowering's arguments
    (`Lowering`) and the rows' checks (`RowsOfChecks`) until L4 deleted it, with
    `case_drawing.drawn`, which only the second drew through;
    `plate_reach_check_requests_record` and `notch_check_requests_record`; every
    gate, with gate.rs; and recording.py and the recording's format,
    lowering_corpus.proto. Five gates ran a last time at L1's base, `e2c812379`,
    each against its port's recording: `cases_parity`, `rows_cases_parity`,
    `plate_reach_check_parity`, `notch_check_parity` and
    `capacitor_units_parity`. The other ten, whose Python modules were gone by
    then, last ran at the merges of the MRs that ported them, which L1's MR
    names. The cases' lists of their requests by their Python tests' ids (each
    module's `cases()`), which only the gates read, went after them (L1b), with
    the ids and helpers that only the lists read, but for the rows' and the
    sides' (`rows_cases::cases`, `sides::cases`), which the renaming test lowers
    renamed. The requests of the Python tests that stayed went unrecorded:
    room_of_test.py's three, which lowered its case through lowered.py's runners
    (`lower_with`, `lower`), its first request and its room's request, which
    room_of.rs builds and holds, tested lowered.py itself and went in L4. None
    would record anything else, as the drawing program hands its own
    (decisions/routing.md, "No recording of the lowering's requests is kept,
    ..."); a recording of the program's requests, should one be wanted, is a
    change of its own.

    - **Done in `ledare/layout/stick/cases` (25 lowering cases moved to
      `ledare/layout/draw/lowering_cases:stick_cases_test`):** moved the 25
      direct-lowering tests into Rust (`stick_passives_tests.rs`,
      `stick_frames_rooms_tests.rs`, `stick_room_tests.rs`,
      `stick_shapes_before_tests.rs`, `stick_requests_tests.rs`), calling
      `draw_lowering`'s own production wrappers (`prepared_of`, `state_of`,
      `placed_of`, `snapshot_of`, `request::first`, `place_again_of`,
      `drawing_request_of`, `room_request_of`, `failed_of`, `lowered`) and
      splitting `routing/pins.py` along the language line via committed
      `ledare/layout/routing/testdata/pins_cases.txtpb` (tested on Python by
      `//ledare/layout/routing:pins_cases_test` and stated back on Rust), held
      byte-for-byte to base across all 25 cases / 92 requests by
      `stick_cases_parity`: `passives_test.py` (`CapacitorsTest`, 4:
      `test_without_its_space_the_proof_refuses_unrelated_metal`,
      `test_the_plate_s_space_widens_a_gap`,
      `test_a_via_down_from_terminal_b_is_refused_on_the_plate`,
      `test_an_objects_own_space_is_on_a_metal_that_it_stands_for`);
      `frames_test.py` (`FreeGapsTest`, 2:
      `test_frames_are_placed_again_by_the_rules_at_their_new_heights`,
      `test_a_frames_room_holds_gaps_of_a_frame_equal`); `room_test.py`
      (`RoomTest`, 3: `test_a_conflict_across_x_says_nothing_of_the_rows`,
      `test_where_no_gaps_would_do_the_error_says_so`,
      `test_on_free_gaps_the_error_leads_with_what_no_gaps_fix`);
      `shapes_before_test.py` (5, file deleted along with
      `Fixture.drawn_by_python` in `fixture_goldens.py`:
      `ShapesBefore_crossings_latch_below_resets_gf180mcuD`,
      `ShapesBefore_crossings_latch_below_resets_sky130A`,
      `ShapesBefore_crossings_quad_sky130A`,
      `ShapesBefore_frames_top_gaps_auto_gf180mcuD`, and
      `ShapesBefore_frames_bottom_gaps_at_least_2500_1000_sky130A`, each
      `test_the_shapes_in_reverse_draw_the_same_cell`); and `requests_test.py`
      (11: `RequestsTest`'s
      `test_the_completion_takes_the_rule_that_the_request_names`,
      `test_a_cases_decision_with_completed_orders_draws_its_cell`,
      `test_a_cases_decision_with_the_arrays_selection_draws_its_cell`,
      `test_a_lowerings_discovery_is_what_its_passes_found`,
      `test_a_first_request_that_draws_reports_both_passes`; `StatedBackTest`'s
      `test_a_cases_orders_rooms_and_gaps_stated_back_draw_the_same`,
      `test_a_pads_side_is_reported_by_its_key_and_its_statement_holds_it`,
      `test_a_key_of_two_open_pairs_is_reported_once`,
      `test_a_one_cut_rooms_group_stated_back_is_split_and_its_cuts_accepted`;
      and `PathsTest`'s
      `test_four_small_arrays_report_the_selection_that_parts_them`,
      `test_a_stated_paired_array_order_survives_replay_once_and_keeps_its_gap`).
      As of a merge with step 8d (`DrawnLayout.native_rows` removed, zero
      `DrawnLayout.native_rows` readers remaining anywhere), MR 3a moved
      `passives_test.py` (3/3), `diagram_choices_test.py` (4/4), and
      `orders_test.py`'s 4 non-mocking tests onto the drawing program, MR 3b
      moved `frames_test.py`'s 11 drawing tests onto the drawing program and
      `place_rows` and its 2 `_widened` tests and per-frame `clear`
      recorded-statement test into
      `draw/lowering_cases/stick_frames_rooms_tests.rs`, MR 3c moved
      `Fixture.steps()` off `Layout`/`diagram.place` onto `diagram.placed_rows`
      (adding `Fixture.placed()`), moved `rings_opening_test.py` (2/2) and
      `widths_test.py`'s `placed()` helper off `case_drawing`/`Layout`, replaced
      `orders_test.py`'s 4 `lowered.lower`-mocking tests with program-side
      `lower_stand_in` tests (verifying `Unproven` exits after one `first`
      request, both pinned-gap and free-gap latch conflicts report exact whole
      located refusals after `["first", "room"]`, and the latch's single `first`
      request reports the same nonempty completed-order set as the raw solver
      result across `--drawn`, `--drawn`'s choices, and `--choices`, with
      `draw/lowering_cases/stick_room_tests.rs` also verifying
      `applied::choices` records the raw solver orders onto `drawing.choices`),
      and moved `room_test.py`'s 4 geometry/reach tests plus
      `test_a_work_limit_is_located_where_the_conflict_names_nothing_placed`
      onto `Fixture.placed()`, `Fixture.edited()`, and `lower_stand_in` while
      restoring both pre-routing shape guard tests
      (`nothing_drawn_after_the_rows_is_left_behind` and
      `nothing_drawn_before_the_rows_is_left_behind`) in
      `draw/lowering_cases/stick_room_tests.rs` and removing the 7 remaining
      Python-`Layout`/`lowered.py`-internal tests already covered by `draw_test`
      (dropping `:case_drawing` and direct `//ledare/layout` deps from
      `rings_opening_test`, `widths_test`, `orders_test`, and `room_test`), and
      MR 3d moved `requests_test.py` (`RowsOfTest`) and `messages_test.py`
      fixtures off `case_drawing` / `diagram.place`/`draw` onto
      `stick_declarations`, `diagram.placed_rows`, `rows_inputs.place`, and
      `draw` + `lower_stand_in` (keeping the Python `lowered.rows_of` and
      `messages` functions under test while dropping `:case_drawing` and
      `//ledare/layout` deps from `requests_test` and `messages_test`). What
      remained in `ledare/layout/stick/cases` still reaching Python `Layout` /
      `case_drawing` / `lowered.py` / `diagram.place`/`draw` was:
      `case_drawing.py` with `case_drawing_test.py` and `script_rows.py`
      (retired in step 17 piece 2 below). L1 took `case_drawing`'s `drawn`,
      `Drawing` and `prepared` with
      `framework_tests:stick_paths_requests_record`, and `diagram.place` and
      `draw` went with diagram.py's Python drawing ("Done, diagram.py's Python
      drawing"): `case_drawing.rows`, which `ledare/layout`'s layout_test,
      cell_rows_test and inverter_case call, stays, placing by `_place`, the
      part of `place` that it needs, until MR 10 deletes it with layout.py. L4
      deleted `requests_test.py` and the cases' `RowsOfTest`; `messages_test.py`
      reads each case's rows from the placement's message instead of
      `lowered.rows_of`.
    - **Done in `ledare/signoff` (rows-only, finished, `of_block`, remaining
      fixture generators, deletion of `diagrams.py`, and `subcells`):**
      `ledare/signoff:placed_rows` (`placed_rows.py`, built on the shared
      `//ledare/layout:placed_rows_testing` runner and running
      `stick_declarations`, `place_rows`, `draw --placed` and the test-only
      `//ledare/layout/draw:finish_placed --records` via
      `draw_finishing::row_records`, plus `of_block`, cached `layout` and
      `reference` running `stick_declarations`, `place_rows`, `stick_expand` and
      `draw` without Python `Layout` or `stick:diagram`) moved the row-placement
      calls of the six rows-only fixture generators (`butted_taps`,
      `tap_contacts`, `u_shaped_diffusion`, `electromigration`, `guard_rings`,
      `source_taps`) and `matching_test` off Python `Layout`, moved the
      `diagrams.of_block` fixture generators (`contact_coverage`,
      `device_sizes`, `tap_distance`, `well_bias`, `redundant_cuts_fixtures`'s
      `_inverter`) and `lvs/foundry_lvs_test`'s `_inverter` onto
      `placed_rows.of_block`, moved `electromigration/inverters.py`'s
      `inverter_layout`, `matching_test`'s `routed_layout` and `holder_layout`
      (dropping `child_cells.draw`), `gaps_alike_test`'s `held_cell`, and
      `ledare/sweep/sweep_test.py` onto `placed_rows`, and deleted
      `ledare/signoff/diagrams.py` and `//ledare/signoff:diagrams`. Adding
      finishing mode (`draw_finishing::checked`, with `open_layers` expanded
      through `draw_lowering::applied::open_layers`) and `--connectivity` mode
      (running only Rust `connectivity` checks without modifying the cell) to
      `//ledare/layout/draw:finish_placed` (wrapped by
      `ledare/signoff:finish_placed`) moved the three finished-fixture files
      (`hazard_fixtures.py`, including `repaired_antenna`'s child diode `X2` and
      in-cell diode `D1`, `high_voltage_wells/high_voltage_wells_fixtures.py`'s
      `_finished_untied`, and `matched_cuts/matched_cuts_fixtures.py`) off
      Python `Layout` by editing `ledare.draw.Placed` before finishing, and kept
      `gaps_alike_test`'s `held_pair_cell` connectivity-checked without
      finishing or Python `Layout`; building `hazard_fixtures.py`'s
      `routing_over_resistors`, `electromigration/inverters.py`'s `drawn_chain`,
      `matching_passives_test`'s `_joined`, and `lvs/foundry_lvs_test`'s passive
      fixtures directly on `Cell` dropped every remaining `diagrams` import and
      the unused `//ledare/layout` deps on `conformance_fixtures`, `fixtures`,
      `channels_test` (onto `//ledare/layout:cells`), `poly_currents_test`,
      `matching_program` (onto `//ledare/layout:cells`), `foundry_lvs_test_*`,
      `electromigration:inverters` and `electromigration:testing`; retargeting
      the eight `subcells` importers (`guard_rings_fixtures`,
      `source_taps_fixtures`, `well_bias_fixtures`,
      `guidelines:end_pads_fixtures`, `passive_units_test`, `gaps_alike_test`,
      `matching_test` and `matching_passives_test`) from `//ledare/layout` to
      `//ledare/layout:subcells` cut their paths to `//ledare/layout:layout`;
      and moving `redundant_cuts/redundant_cuts_fixtures.py`'s `_three_vias`
      onto `draw/lowering_cases/segment_cases.rs`'s `three_vias` through the
      test-only `:three_vias_fixture` binary (with `redundant_cuts_fixtures`
      retargeted onto `//ledare/layout:cell_py_pb2` and
      `//ledare/layout:subcells`) dropped the last fixture path from
      `ledare/signoff` to `//ledare/layout:layout`. What remains in
      `ledare/signoff` reaching `//ledare/layout:layout` is solely the
      deliberate positive probe `reading_measuring_imports_found_test` (which
      intentionally depends on `//ledare/layout/routing:routing` to verify
      `no_dependency_test` catches heavy targets).
    - **Done in `ledare/layout` root (first cut):** split `child_cells.py` into
      `:child_cells` (which `:layout` still depends on) and switched
      `:references`, `:block_golden`, `:drawer_lines`, `:child_cells_test` and
      `:generate_test` onto it, moving `child_cells_test.py` and
      `generate_test.py`'s `LayoutError` imports to `errors.py`; dropped
      `statements_messages_test`'s unused `:layout` and
      `//ledare/layout/routing` deps and `statements_test`'s `layout.width`
      cyclic-constructor assertion (line 294's `Widened` check still holds the
      exact words, and `layout.width` goes with `layout.py` at this step);
      converted `latchup_test.py`'s `FinishTest` onto a complete routed
      `testdata/latchup_unringed.stk` drawn through `DiagramLayout` on
      `ring_nmos`, deleting `ring_case.py` and `testdata/latchup_unringed.txtpb`
      (direct deps off `:layout`; transitive `case_drawing` stays until
      `stick/cases/` moves); and converted `extraction_rules_test.py`'s resistor
      fixture to export `a`, `b` and `vss` directly in its script and draw
      through `//ledare/layout/procedural:script_layout` and
      `//ledare/layout/draw` (including `finish`).
    - **Done in `ledare/layout` root (second cut):** rehomed all 19 statement
      constructors (`shield`, `clear`, `alike`, `spacing`, `width`,
      `same_metal`, `single_cuts`, `two_cuts`, `cut_choices`,
      `no_matched_enclosures`, `order`, `side`, `allow_unrelated_conductors`,
      `least_widths`, `no_end_pads`, `no_notch_fill`, `least_end_caps`,
      `least_enclosures`, `least_spaces`) from `layout.py` into `statements.py`
      (keeping re-exports in `layout.py` until deletion, with `statements_test`
      covering all 19 with whole refusal diagnostics and restoring the cyclic
      `width` constructor check on `statements.width`); split `:subcells`
      (`subcells.py`) out of `:layout` (keeping `:subcells` in `:layout`'s
      `deps`) so sign-off targets that flatten subcells carry no Python
      `Layout`; added shared test-only `:placed_rows_testing`
      (`placed_rows_testing.py`, visible to `ledare/signoff`, with
      caller-supplied fixture label and parameter descriptors, running
      `stick_declarations`, `place_rows`, `script_layout`, and `draw`); and
      moved `places_test`, `extraction_devices_test_{gf180mcuD,sky130A}`, and
      `turned_passives_test_{gf180mcuD,sky130A}` completely off Python `Layout`,
      `case_drawing`, and `script_rows` (zero transitive path to
      `//ledare/layout:layout`), drawing every finished passive fixture through
      `script_layout` + `draw`.
    - **Done in `ledare/layout` root (third cut):** added test-only
      `//ledare/layout/draw:check_placed_rows` (`check_placed_rows.rs`, with
      `check_placed_rows_test`) running the unfinished-placement checks
      (off-grid shapes, guard rings, row dummies/butted/sharing marks,
      connectivity shorts, and unlanded `m1` least area) directly over
      `ledare.draw.Placed` and `Declarations` in Rust; added pure `picture`
      generation to `:placed_rows_testing`; and moved `:rows_check_cases`,
      `rows_check_test_{gf180mcuD,sky130A}`, `fingers_test`, and
      `extraction_fingers_test` off Python `Layout`, `case_drawing`,
      `fixture_goldens`, `connectivity`, and `techniques` (zero transitive path
      to `//ledare/layout:layout` on `check_placed_rows`, `rows_check_cases`,
      `rows_check_test_{gf180mcuD,sky130A}`, and `extraction_fingers_test`;
      `fingers_test`'s only remaining transitive path is through
      `//ledare/tests/chain_fixture:testing`).
    - **Done in `ledare/layout` root (`check_test`):** replaced
      `testdata/check_*.stk` and `testdata/check_*.txtpb` (13 files) with 6
      procedural Starlark scripts
      (`testdata/check_{one,stage,mirror,grouped,pair,transistors}.stk.star`,
      drawn through `script_layout` + `draw`, with `_pair_layout(stub_nm=5000)`
      mutating the lowered cell and finishing through
      `//ledare/layout/draw:finish_placed`), drawing all 16/16 fixture cells and
      GDS byte-identically to base across `gf180mcuD` and `sky130A` (routed
      `.stk` could not reproduce them: `check_mirror` and `check_transistors`
      export free-ended stubs that Stick refuses, `check_grouped` exports the
      first `vss` strap rather than the rail, and `stick_expand`'s tighter
      orders shift coordinates/shape counts on all remaining fixtures); dropped
      `:layout`, `graph_texts`, `case_drawing`, and `fixture_goldens` from
      `check_test_{gf180mcuD,sky130A}` (leaving only the external-package
      transitive edge `//ledare/tests/chain_fixture:testing`).
    - **Done in `ledare/layout` root (fifth cut, part a):** moved
      `notch_fill_case` / `notch_fill_check_test_gf180mcuD`,
      `plate_end_pad_case` / `plate_end_pad_test` / `plate_end_pad_check_test`,
      `hierarchy_test`, and `intervening_rows_test`'s `FinishTest` off Python
      `Layout`, `script_rows`, `case_drawing`, and `fixture_goldens` (zero
      transitive path to `//ledare/layout:layout` on all 10 targets):
      `notch_fill_case` and `plate_end_pad_case` build their shapes onto
      `Placed` (with `plate_end_pad` placing its MIM unit via `script_layout` +
      `draw --placed`) and finish through `//ledare/layout/draw:finish_placed`,
      whose GDS both DRC checks run directly; `hierarchy_test` finishes its
      child and parent cells through `finish_placed --child-cells` (dropping
      `:relaxed_rules` too, with
      `//ledare/layout/finish:relaxed_fill_landings_test` holding
      `DrawnLandingsTest`'s cases on `relaxed_fill::landings`, and
      `OwnShapesByDrawingTest` placing a real child via
      `testdata/placed_child.stk`'s `pass_through(x1)` so `scope="X1"` comes
      from production pin copying and flattening), alongside
      `//ledare/layout/draw:finishing_hierarchy_test` holding
      `draw_finishing::cells::flat_by_instance` and production `pass_through`
      pin copying in Rust; and
      `//ledare/layout/draw:finishing_intervening_rows_test` runs
      `intervening_rows_test`'s `FinishTest` cases through `rows_placing` ->
      `draw_rows::placed` -> `draw_finishing::checked` in Rust (dropping the 6
      `testdata/intervening_*.stk` files and shrinking `intervening_rows_test`
      to `size = "small"`).
    - **Done in `ledare/layout` root (fifth cut, part b):** moved
      `passive_rows_test`, `pinning_test`, `abutting_pins_test`'s graph-lowering
      and finishing cases, and `cell_rows_test`'s domain cell-row cases off
      Python `Layout`, `capacitor_case`, `graph_texts`, `case_drawing`,
      `fixture_goldens`, and `stick:diagram`:
      `//ledare/layout/draw:draw_passive_rows_test` holds all 7 passive-row
      cases through `rows_placing`, `draw_rows`, `rows::messages`, and
      `draw_lowering` (deleting `passive_rows_test.py` and the 5
      `testdata/passive_rows_*.stk` files); `pinning_test` draws
      `testdata/pinning_{inverter,stage,stage_unexported}.stk.star` through
      `script_layout`, `draw`, and `finish_placed` (`pinning_inverter` and
      `pinning_stage` byte-identical to `inverter_case` on both PDKs, and
      `pinning_stage_unexported` with the hand-added `y` pin compared on
      `gf180mcuD` alone, deleting `testdata/stage_unexported.txtpb`);
      `//ledare/layout/draw:draw_abutting_pins_test` holds all 11 abutment and
      `pins_at` graph-lowering/finishing cases on binary-encoded kept graphs
      while `abutting_pins_test` keeps `abutment`'s unit tests, draws
      `testdata/abutting_stated.stk` through `stick_declarations` ->
      `place_rows` -> `stick_expand` -> `draw`, and keeps Python
      `Layout.abut()`'s empty-call refusal until Python `Layout` is deleted in
      MR 10 (deleting the 4 rows-only
      `testdata/abutting_{all,bottom,none,top_bottom}.stk` files); and
      `//ledare/layout/draw:draw_cell_rows_test` holds all 7 domain cell-row
      cases (plus duplicate-instance refusal) while `cell_rows_test` keeps the
      two `//ledare/tests/chain_fixture:testing` tests plus the three
      Python-`Layout`-API tests (`test_rows_placed_again_in_a_transaction`,
      `test_an_instance_is_placed_once` on pre-placed `Cell.place`, and
      `test_a_row_from_its_message_places_the_cells_alike`, keeping
      `testdata/cell_rows_{loaded,two}.stk` and deleting the other 5
      `testdata/cell_rows_*.stk` files) until Python `Layout` is deleted in MR
      10\. Zero transitive path to `//ledare/layout:layout` on `pinning_test`,
      `draw_passive_rows_test`, `draw_abutting_pins_test`, and
      `draw_cell_rows_test` (`abutting_pins_test` and `cell_rows_test` keep
      `:layout` only for those MR 10 Python-`Layout`-API tests, plus
      `//ledare/tests/chain_fixture:testing` on `cell_rows_test`).
    - **Done in `ledare/layout` root (sixth cut, part a):** moved
      `same_metal_test`, `stated_orders_test`'s lowering and finishing cases,
      `placed_gates_test`'s fixture setup, and `subcell_gates_test` off Python
      `Layout`, `matched_pair_case`, `segment_cases`, `graph_texts`,
      `case_drawing`, and `fixture_goldens`, and added Rust companions for
      `Instances`-row placed gates: `//ledare/layout/draw:draw_same_metal_test`
      holds both `same_metal` post-routing coverage checks on binary-encoded
      `matched_free.txtpb` (deleting `same_metal_test.py`);
      `//ledare/layout/draw:draw_stated_orders_test` holds the held, misspelled,
      and post-lowering `order` checks through `draw_lowering` and
      `draw_finishing` while `stated_orders_test` keeps `statements.order`'s
      constructor validation with zero `:layout` dependency;
      `//ledare/layout/draw:draw_placed_gates_test` adds Rust companions for
      `Instances`-row matched groups across depths and quarter turns,
      `same_metal` coverage by member paths, and end-to-end G13 keep-off/waiver
      checks while `placed_gates_test` draws its pair through
      `placed_rows_testing` (deleting `testdata/placed_gates_own.stk`) and keeps
      `RecognisedTest`, `RecordedTest`, `CoveredTest`, `PathTest`, and
      `BoundaryTest` plus Python `Layout`'s `Cell.place` tests (`KeptOffTest`,
      `WaivedTest`, kept until Python `Layout` is deleted in MR 10); and
      `//ledare/layout/draw:draw_subcell_gates_test` holds all 14 subcell-gate,
      G13 keep-off/waiver, provenance, steering, and split-group
      partial-statement cases end-to-end through `rows_placing`, `draw_rows`,
      `draw_lowering`, and `draw_finishing` (deleting `subcell_gates_test.py`).
      Zero transitive path to `//ledare/layout:layout` on `stated_orders_test`,
      `draw_same_metal_test`, `draw_stated_orders_test`,
      `draw_placed_gates_test`, and `draw_subcell_gates_test`
      (`placed_gates_test` keeps `:layout` only for those MR 10 `Cell.place`
      tests).
    - **Done in `framework_tests` (`buffer_cells_abut_test`):** moved
      `framework_tests/buffer_cells_abut_test.py` off Python `Layout`,
      `case_drawing`, `rows:placement`, and `stick:diagram` onto
      `placed_rows_testing` (`prepare_stick` -> `stick_expand` -> `draw` for the
      inverter cells, and `run_stick_placed(..., children=...)` for the
      `cells("X1 X2")` stages row), holding every placement transform, box, gap,
      contact, and seam identical to base on both `gf180mcuD` and `sky130A`;
      zero transitive path from `//framework_tests:buffer_cells_abut_test` to
      `//ledare/layout:layout`.
    - **Done on remaining stragglers (first cut):** rehomed
      `parameters_single_cuts`, `parameters_pins_field`,
      `parameters_no_matched_enclosures`, and `_stated_field` from `layout.py`
      into `statements.py` (keeping identical re-exports in `layout.py` until
      deletion, with `statements_test` covering them and their whole-word
      refusals), and moved `_drawings` from `layout.py` into `subcells.py` as
      `drawings` (re-exported identically as `_drawings` in `layout.py`);
      switched `unfinished_sweep_test` onto `//ledare/layout:errors`,
      `script_layout_test:subcells_test` onto `//ledare/layout:statements` and
      `//ledare/layout:subcells`, and
      `framework_tests:stick_draw_report_voltage_divider_test` onto
      `//ledare/layout:statements`; dropped the stale `//ledare/layout` and
      `//ledare/layout/routing` deps from
      `blocks/double_tail:double_tail_procedural_layout_test`; and replaced
      `ledare/spec/dut/block_test.py`'s `_CountingLayout` with a direct-`Cell`
      fake drawer, dropping `//ledare/layout` from both `ledare/spec/dut:block`
      (onto `:child_cells`) and `ledare/spec/dut:block_test` (onto `:cells` and
      `:child_cells`, dropping `:inverter_case` too).
    - **Done on remaining stragglers (second cut):** dropped the stale
      `//ledare/layout` dependency, which imported nothing of layout.py or
      placed_gates.py, from the six blocks' layout tests (inverter, double_tail,
      voltage_divider and its procedural layout's, buffer, resistor_preamp),
      subcell_test's `cut_upright_test`, `cut_turned_test`,
      `cut_diagnostics_test` and `%s_choices_test`, model's `cell_tree_test`,
      ledare/sweep's `sweep` and chain_fixture's `testing`, each onto what it
      imports (`:cells`, `:child_cells`); switched drawers_test's `single_cuts`
      to statements.py, so that it imports layout.py only for 8d's guard that no
      drawer makes a Python `Layout`, which goes with layout.py; and retargeted
      `estimates_imports_test` and `spec_report_imports_test` from
      `//ledare/layout` to the layout's drawers, `stick:diagram` and
      `procedural:script`, which carry layout.py until their Python drawing goes
      and stay after it (since "The drawers' own package", `diagram_drawer` and
      `script_drawer` of `//ledare/layout/drawers`, which take those two with
      them). `cut_upright_test`, `cut_turned_test` and `cell_tree_test` reach
      `//ledare/layout:layout` no more; the others reach it only through those
      drivers (`stick:diagram`, or `references` and `procedural:script`, or
      `procedural:edited_steps`), which their Python drawing's deletion clears
      with no change of theirs, but drawers_test, which keeps its own edge to it
      for 8d's guard until the guard goes with the binding (below). The block
      tests stay as they are: since 8d they read the program's drawing alone
      (`DrawnLayout`).
    - **What goes with the binding** (`_core.DrawState`, which only layout.py,
      layout_state.py and layout_test call), in the MR that deletes layout.py:
      draw_state_test.py, whose 48 cases either the crates' Rust tests hold (the
      search and its taking back, the layout's own values and the rows' in
      draw_state_tests.rs; the keys in draw_rows_tests.rs; an origin's matching
      in apply_tests.rs; `apply`'s order in applied_tests.rs; `finish`'s in
      finish_order_tests.rs) or test the binding and layout.py alone (`remade`,
      the lock, copies, cycles, the refusals by type, `staged`, `_Applying` and
      `_Finishing`), with harvested.proto, its Python binding and
      testdata/harvested.txtpb; drawers_test's guard that no drawer makes a
      Python `Layout`, its import of layout.py and its edge to
      `//ledare/layout`; and draw_state's keyed index, which nothing in Rust but
      the binding calls, as the drawing program states its statements by
      `statements::stating` and applied.rs' `added`, each a list's `contains`:
      `StatementKey`, `Key`, `next`, `truncate`, the counted places, the
      records' keys, draw_rows' `key_of` and `KEYED_DEPTH`, with their tests
      (draw_state_tests.rs' six of the search, draw_rows_tests.rs'
      `a_value_is_keyed_as_pythons_equality_tells_it_apart` and the keys' half
      of `the_statements_are_held_in_their_order_each_with_its_key`). Draw's and
      finish's `users` let the root package go once it links none of their
      crates into its extension and draws in none of its targets
      (`notch_fill_case`, `plate_end_pad_case`, `placed_rows_testing`,
      `rows_check_cases`). A note for item 4, the drawers' own package:
      `estimates_imports_test` and `spec_report_imports_test` hold
      `stick:diagram` and `procedural:script` by their labels, so where block
      code links the drawers' package in their place, the two guards are
      retargeted to it, or they hold labels that block code no longer links.
    - **Done in `ledare/layout` root (sixth cut, part b):** moved
      `stated_techniques_test`'s domain stating, spacing-lowering, and finishing
      cases and `techniques_test`'s `Layout.finish` dummy checks,
      `DummySwitchesTest`, and `MarksTest` off Python `Layout`, `switch_case`,
      `graph_texts`, `case_drawing`, and `fixture_goldens`:
      `//ledare/layout/draw:draw_stated_techniques_test` holds all 29 stating,
      lowering, finishing, and narrow-wire cases through `rows_placing`,
      `draw_rows`, `draw_lowering::state_of`, `draw_lowering::lowered`,
      `draw_lowering::applied::said`, and `draw_finishing::checked` on
      binary-encoded kept graphs (`inverter`, `shielded`, `shielded_strapped`,
      `unrelated_fixed`), while `stated_techniques_test` keeps `statements.*`
      constructor validation and the three Python-`Layout` stateful API checks
      (`Layout.state` atomicity, `Layout.state` before `place_rows` / after
      `finish`, and `Layout.finish` skipping `techniques.uncleared_rows` when no
      clearance is stated, on cleanly finishing routed native-rows fixtures,
      kept until Python `Layout` is deleted in MR 10; deleting the 4
      `testdata/stated_{matched,pair,rows,switch}.stk` files); and
      `//ledare/layout/draw:draw_techniques_test` holds all 16 `DummiesTest`
      finish, `DummySwitchesTest`, and `MarksTest` cases through `rows_placing`,
      `draw_rows`, `rows::declarations::parse_row`, and
      `draw_finishing::checked`, while `techniques_test` keeps its
      `rows/testing` unit tests and PyO3 boundary checks (deleting the 6
      `testdata/techniques_{band,groups,indexed,indexed_frames,marked,switch_apart}.stk`
      files). Zero transitive path to `//ledare/layout:layout` on
      `techniques_test`, `draw_stated_techniques_test`, and
      `draw_techniques_test` (`stated_techniques_test` keeps `:layout` only for
      those three MR 10 Python-`Layout` API tests).
    - **Done in `ledare/layout/fill` (`fill_exclusion_test`):** moved all
      finishing, `exclude_fill`, and `leave_open` cases in
      `ledare/layout/fill/fill_exclusion_test.py` off Python `Layout`,
      `capacitor_case`, `graph_texts`, and `script_rows` onto `script_layout` +
      `draw --placed`, `stick_declarations` -> `place_rows` -> `draw --lowered`
      (on the kept authored graph `testdata/capacitor_over.txtpb`), and
      `//ledare/layout/draw:finish_placed` (validating `fill_exclusions` via
      `draw_lowering::applied::said` without modifying any production library);
      deleted `ledare/layout/capacitor_case.py`; every finished cell and refusal
      matches base byte-for-byte on both `gf180mcuD` and `sky130A`, with zero
      transitive path from `//ledare/layout/fill/...` to
      `//ledare/layout:layout`.
    - **Done in `framework_tests` (`*_proof_soundness_test`) and
      `ledare/layout/routing/lowering` (`lower_stand_in` / `lower_proxy`):**
      added the shared test-only `RUNFILES_DIR` stand-in helper
      `ledare/layout/routing/lowering/lower_stand_in.py` and Rust proxy
      `ledare/layout/routing/lowering/lower_proxy.rs` (tested in
      `lower_proxy_test` — including `SIGPIPE` default-disposition signal
      forwarding — and `lower_stand_in_test`; `draw_compare.py` left untouched;
      placed in `routing/lowering` so `stick/cases`, `framework_tests`, and
      `draw`'s tests can all share one stand-in), and moved
      `framework_tests/proof_soundness_test.py` off `Layout` and `lowered`
      monkey-patching onto `lower_stand_in.wrap_draw` + `lower_stand_in.proxy`
      (rewriting `Request.completion` to `REVERSED`, always checking every
      intercepted request's completion and every recorded `Drawn` pair for
      `connectivity.narrow`, `connectivity.unspaced`, and `read_arrays` even
      when a later step refuses, requiring at least one intercepted request per
      shard outside explicitly listed pre-draw `DiagramError` cases, classifying
      `finish` holes via `DrawingRefused.stage == DrawFailure.FINISH`, and
      counting any `REVERSED` refusal whenever `RULE` draws and finishes
      regardless of `RULE`'s DRC findings). All 23 `*_proof_soundness_test`
      targets (43 shards) pass under real `REVERSED` perturbation, with
      `proof_soundness_unit_test` holding the narrow, unspaced, array,
      unrewritten-completion, bypassed-stand-in, refusal-path,
      zero-interception, stage, and baseline-finding seeds;
      `*_proof_soundness_test` drops its direct `//ledare/layout`,
      `//ledare/layout/routing`, `//ledare/layout/routing:ir`, and
      `//ledare/layout/routing/lowering` deps.
    - **Done in `framework_tests` (MR E: stick tests and harness) and
      `ledare/tests/stick_block_test`:** moved
      `framework_tests/stick_layouts.py` (plus `stick_layouts_test.py`),
      `power_switch_stick_test.py`, `resistor_preamp_stick_test.py`, and
      `ledare/tests/stick_block_test/parent_drawn_steps_test.py`'s `PlacedTest`
      off Python `Layout` and `diagram.place` onto `diagram.placed_rows`
      (`rows_step`), `draw --placed`, `diagram.drawn_tech`, and
      `ledare.layout.errors`; dropped the direct `//ledare/layout` and
      `//ledare/layout/routing` deps from 31 targets in all: all 9 targets in
      `ledare/tests/stick_block_test/BUILD.bazel` and 22 targets in
      `framework_tests/BUILD.bazel` (`current_mirror_case`, `stick_layouts`,
      `stick_draw_report_test`, `decided_points_test`, `mismatch_units_test`,
      `derived_gaps_test`,
      `double_tail_procedural_variants_check_test_{gf180mcuD,sky130A}`, and 14
      of the 15 `*_stick_test` targets (`double_tail_stick_test` already lacked
      them)).
    - **Done in `ledare/layout` root (seventh cut):** moved `subcells_test`'s 27
      end-to-end subcell tests (`SubcellTest`, `FillReachTest`, `DrawnTest`, and
      `DummySwitchAcrossACutTest`) off Python `Layout`, `switch_case`,
      `generate`, `case_drawing`, `script_rows`, and `fixture_goldens` into
      `//ledare/layout/draw:draw_subcells_test` (through `rows_placing`,
      `draw_rows::placed`,
      `draw_lowering::{state_of, snapshot_of, request, applied::{said, placed_again, open_layers}}`,
      `draw_finishing::{checked, checked_pad_passes}`, and `cell_gds::write`),
      deleting `testdata/subcells_mim.stk`; `subcells_test` keeps `FlattenTest`,
      `FlattenedDummiesTest`, `ComparedFlattenTest` (including
      `subcells.drawings`, with `layout._drawings` alias check kept in
      `layout_test`), and pure-`Cell` `gds.write` / `golden.cell_drawing`
      subcell refusals (`SubcellFilesRefusedTest`). Zero transitive path to
      `//ledare/layout:layout` on both `subcells_test` and `draw_subcells_test`.
    - **Done in `ledare/layout/stick/expansion` (MRs E1–E5):** moved
      `strap_span_drawn_test.py` and the `place_again_of` / subcell cases of
      `cells_drawn_test.py`, `meets_test.py`, and `subcells_rows_test.py` into
      `//ledare/layout/draw/lowering_cases:expansion_e1_test` (MR E1, 2/2 parity
      cases / 10 requests), and moved all 122 of `lowered_test.py`'s tests into
      `//ledare/layout/draw/lowering_cases:expansion_e2_test` (MR E2, 36 cases /
      129 requests), `expansion_e3_test` (MR E3, 39 cases: 36 drawer-captured /
      134 requests, 1 direct `NeededRoom` / 4 requests, and 2 request-free cases
      — placement-pairs-nothing and the centroid refusal — both in Rust,
      exposing `draw_finishing::gaps_alike_record`), `expansion_e4_test` (MR E4,
      35 cases: 34 drawer-captured / 84 requests including both `Room` payloads
      on `cells_most_gap_pin_tight` + 1 pure `stick_steps` expand-step stdout
      test, exposing `draw_finishing::over_reserved` over
      `Finishing::assembled()`), and `expansion_e5_test` (MR E5, 12 cases: 9
      strap-pin/width/lone-terminal `LoweredTest` cases and 3
      `SubcellReservedTest` cases, 12/12 parity cases / 34 requests; regenerate
      the E5 baseline at E4's head with
      `//framework_tests:lowering_requests_record --output=scratch/e4_baseline --module=ledare.layout.stick.expansion.lowered_test`
      and run `expansion_e5_parity scratch/e4_baseline`; known limit matching
      the Python test's boundary: the depth-two `nested` case starts from a
      prebuilt `wrap` cell that already places `X5`, so placement and finishing
      of `held` inside `wrap` are not exercised), deleting
      `ledare/layout/stick/expansion/lowered_test.py`, `lowered_test`,
      `lowered_test_lib`, and its wiring in
      `framework_tests/lowering_requests_record.py`.
    - **Done in `ledare/layout` root (eighth cut):** moved `latchup_test`'s
      `FinishTest` and `HierarchyTest` off `case_drawing`, `stick:diagram`, and
      `fixture_goldens` onto `placed_rows_testing` (`stick_declarations` ->
      `place_rows` -> `stick_expand` -> `draw`), giving
      `//ledare/layout:latchup_test` zero transitive path to
      `//ledare/layout:layout`; extracted `layout_test.py`'s 15 domain
      `PairsTest` cases and
      `NativeRowsTest.test_native_rows_keep_schematic_pair_checks` into
      `//ledare/layout:pairs_test` (using `placed_rows_testing` and
      `rows.inputs.check_pairs`, zero transitive path to
      `//ledare/layout:layout`); and ported `layout_test.py`'s `WideStubsTest`
      (all 6 `(PDK, owner)` cases with pinned placement origins and whole
      diagnostic lines plus the sky130A halo case), `FinishTest`'s 18 domain
      cases, `PassivesTest`, and `HierarchyTest`'s 7 domain cases into
      `//ledare/layout/draw:draw_layout_finish_test` (28 Rust tests through
      `rows_placing`, `draw_rows::placed`, `draw_lowering::lowered`, and
      `draw_finishing::checked` — with a documented finish-only placement
      exception for the three `ExternalGds` cases, whose matching GDS bytes are
      written via `cell_gds::write` because `rows_placing` refuses `ExternalGds`
      in `Instances` rows — binary-encoding `testdata/inverter_dummy_gate.txtpb`
      as `inverter_dummy_gate_graph_binpb` and deleting
      `testdata/finish_dummies.stk` and `testdata/inverter_spaced.stk`, with
      zero production crate edits).
    - **Done in `ledare/layout/routing` (`renaming_rust`),
      `ledare/layout/routing/lowering` (`lower_proxy --rename=reversed` /
      `lower_stand_in`), and `ledare/layout/stick/cases`
      (`renaming_proxy_test_{gf180mcuD,sky130A}`):** extracted the pure-proto
      graph and statement renaming helpers (`node_name`, `reversed_names`,
      `reversed_names_avoiding`, `reversing_with`, `reversing_keeping_labels`,
      `reversing`, `renamed_statements` covering `single_cuts`, `two_cuts`,
      `no_end_pads`, `ordered`, and `sided`) into test-only
      `//ledare/layout/routing:renaming_rust` (visibility narrowed to
      `//ledare/layout/draw/lowering_cases:__pkg__` and
      `//ledare/layout/routing/lowering:__pkg__`, tested in `renaming_rust_test`
      and re-exported by `//ledare/layout/draw/lowering_cases:renaming_cases`
      without duplicating the logic), and added `--rename=reversed` to the
      shared `lower_proxy` binary (exposed as `rename="reversed"` on
      `lower_stand_in.proxy`), composable with `--completion=rule|reversed`.
      `--rename=reversed` is scoped strictly to `draw`'s cell, `finish`,
      `--placed`, and `--choices` contract (not the lowering's diagnostic
      trace):
      - **Requests:** deterministically reverses non-reserved routing object
        names in `First`, `Drawing.{first, native_rows}` (leaving round 1's
        `decision` untouched), `Room.request` (leaving
        `conflict`/`orders`/`crossings` untouched), and `NeededRoom`, keeping
        pins, pin anchors, and diagnostic labels intact, avoiding every
        identifier in the request, and leaving names the lowering treats as
        reserved or refuses (`""`, names starting with `'$'`, and
        `"existing geometry"`) untouched so name-refused requests stay refused.
      - **Consumed `Result::Drawn` fields (strictly validated and unmapped):**
        `vias_found`, `orders_found`, `named_cuts`, `to_edges[*].segment`,
        `cuts_kept[*].choice`, and `choices` (`rooms`, `orders`, `sides`
        canonicalized by original names, `gaps` accepting every frame label the
        proto permits including undeclared `row.frame` labels such as
        `"implicit-frame"`, and `frame_gaps`). Alias validation is kind-specific
        (`vias_found`, `named_cuts[*].via`, `choices.rooms[*].vias[*].via`, and
        `choices.sides[*].via` must be graph via aliases; `to_edges[*].segment`
        must be a graph segment alias; `orders_found`, `choices.orders`, and
        `choices.sides[*].other` must be graph-node, segment, or placed-object
        aliases or `"existing geometry"`). Room `choice` and `free` keys are
        validated against each room's / free group's renamed membership or the
        `Drawing` decision's winning choice for each via (the last
        `decision.choices` entry naming that via, supporting custom choice keys
        and overlapping choices with no least-via rule) and mapped bijectively
        through the proxy's own renaming; custom non-alias decision keys must
        stay disjoint from original routing names that generated aliases map
        back into (collisions are refused explicitly naming both keys).
      - **Pass-through fields (no routing names):** `pins`, `meeting`, `kept`
        (verified to carry only `Spaced`, `Widened`, or `SameMetal`),
        `shapes[*].shape`, `end_rooms[*].shape`, `constraints`, `objective`,
        `decided`, and `work`.
      - **Cleared fields (diagnostic trace / owners never read by `draw`):**
        `discovery` (reset to empty `Discovery::default()`), `points`,
        `decided_points`, `runs`, `access_bounds`, `orders`, `shapes[*].owner`,
        and `end_rooms[*].owner`. Every field of `Drawn` and each touched nested
        message is destructured exhaustively so schema additions fail to compile
        until classified.
      - **What `--rename=reversed` does not hold:** the lowering's diagnostic
        trace (`discovery`, `points`, `decided_points`, `runs`, `access_bounds`,
        `orders`, and shape/room owners), the solve's tie order (StrongARM keeps
        its end-to-end drawer relabeling comparison in
        `framework_tests/strongarm_stick_test.py`), and mirrored room
        representatives under `--choices` / `--placed` (where
        `choices.rooms[*].choice`, `choices.rooms[*].free`, and
        `cuts_kept[*].choice` may name a different mirrored representative such
        as `vq` vs `vp`, while keeping identical room memberships, cut ways,
        modes, `stated` flags, free-group partition, and geometry).
      - **Tests:** `lower_proxy_test` (synthetic contract coverage, real 1-round
        and 2-round `First -> Decision -> Drawing`, strict-leak and wrong-kind
        seeds on every consumed field, custom room key, overlapping decision
        choices and losing-key rejection, custom-decision-key alias-collision
        refusal, `implicit-frame` label, `choices.sides` canonicalization,
        reserved/refused name preservation, and absent-ref/pin avoidance),
        `lower_stand_in_test`, and end-to-end real `draw` + real `lower` tests
        across all 10 stick check families on both PDKs
        (`//ledare/layout/stick/cases:renaming_proxy_test_{gf180mcuD,sky130A}`).
    - **Done in `ledare/layout` root (ninth cut):** moved `layout_test.py`'s
      remaining 23 domain cases (`ShapesTest`'s 12 G13 finish-outcome,
      relaxation-scope, order-invariance, least-space, contact-on-m1, and gate
      keep-off / waiver / `same_metal` cases; `AlikeTest`'s 2 pre-row refusal
      and finished `gaps_alike` width cases; `SingleCutsTest`'s 6 pre-/post-row
      head-cut, `taps::Distances::well_space` re-measurement, post-drawing
      refusal, whole-net / `at`-via refusal atomicity, and `stated_parameters`
      end-to-end cases; `NoMatchedEnclosuresTest`'s 2 refusal and whole-group
      cases; and
      `NativeRowsTest.test_native_dummy_check_survives_authored_routing`) into
      `//ledare/layout/draw:draw_layout_rules_test` (23 Rust tests through
      `rows_placing`, `draw_rows::placed`,
      `draw_lowering::{state_of, placed_of, lowered, applied}`,
      `draw_finishing::{checked, kept_off_gates}`, `stated_parameters`,
      `statements`, `rows_inputs`, and `taps`, with a documented finish-only
      rowless exception only for the two statement-free G13 metal/via geometry
      and order-invariance cases, and zero transitive path to
      `//ledare/layout:layout`), fixing `draw/lowering.rs`'s `state` to roll
      back `drawing.statements` when `replaced` refuses a late `single_cuts`
      statement after other drawing (matching `Layout.state`'s rollback), and
      dropping `//ledare/layout/golden`,
      `//ledare/layout/rows:matched_cuts_testing`,
      `//ledare/layout/rows:testing`, `//ledare/layout/rows/taps`, and
      `//ledare/pdk:pdk_py_pb2` from `layout_test`, which now holds only Python
      `Layout` API tests and the pure-Python `StatedFieldTest`
      (`statements.py`'s parameter extraction and constructors) until Python
      `Layout` is deleted in MR 10.
    - **Done in `ledare/layout/routing` (`assistance`, `inspection`,
      `derived_gaps`) and unused `:routing` test deps:** split `assistance.py`
      out of `//ledare/layout/routing` into `//ledare/layout/routing:assistance`
      (importing `LayoutError` from `ledare.layout.errors`), disconnecting
      `//ledare/layout/routing:inspection`, `:inspection_test`,
      `:assistance_test`, and
      `ledare/tests/assisted_pair:{inspection_example, inspection_test}` from
      `:routing` and `layout.py` (and removing the `:inspection` path to them
      from `blocks/double_tail`); deleted `derived_gaps.py`'s dead
      Python-drawing helpers (`lowerings`, `discovered`, `stated`,
      `Drawing.of_layout`) and dropped `:routing`, `//ledare/layout`, and
      `//ledare/layout/rows:placement` from
      `//ledare/layout/routing:derived_gaps`; moved
      `ledare/layout/draw:failure_words_test`'s `ProgramError` import from
      `lowered.py` to `ledare.layout.errors` (the test still reaches both legacy
      targets through `stick:diagram`) and declared the libraries it imports
      from; and dropped the trivial/unused `:routing` (and `:layout`) deps from
      `ledare/layout/stick/cases:{orders_test, distances_met_test, widths_test}`,
      and
      `ledare/layout/routing/lowering:{messages_test, conflict_test, end_rooms_test}`
      (with `conflict_test` and `end_rooms_test` also losing
      `//ledare/layout:layout`).
    - **Done in `ledare/layout/routing` (`renaming` / `renaming_test`),
      `ledare/layout/stick/cases` (`fixture_goldens` and all 10 `*_check_test`
      families), and `framework_tests` (`double_tail_procedural_test`):** moved
      `ledare/layout/routing/renaming.py` off Python `Layout` and
      `routing/lowered.py` onto the drawing program + shared
      `lower_stand_in.proxy(..., rename="reversed")`, verifying non-zero
      interception, bijective strictly order-reversed `n<6+ digits>` routing
      tokens across every intercepted request (without duplicating
      `renaming_rust` in Python), and exact `vias_found` parity across every
      drawn pair (with real `gf180mcuD` lowering — asserting both expected
      stated vias on both runs, including collision avoidance with absent
      statement references and pin names — plus zero-interception,
      unrenamed-request, non-reversed-order, two-round `First` forward-order,
      dropped-`vias_found`, differing-fingerprint, mismatched-request-count,
      mismatched-drawn-count, and two-round `First -> Decision -> Drawing` seed
      tests in `renaming_test`); replaced `Fixture.renaming` with
      `Fixture.fingerprints` in `fixture_goldens.py` across all 10
      `stick/cases/*_check_test.py` families (`capacitors`, `crossings`,
      `diodes`, `dummies`, `dummy_switches`, `frames`, `landings`, `resistors`,
      `rings`, `widths`); moved `framework_tests/double_tail_procedural_test.py`
      onto `ScriptLayout.drawn` + `renaming.fingerprints`; narrowed
      `//ledare/layout/stick:edited_steps` from `//ledare/layout` to
      `//ledare/layout:child_cells`; and dropped direct `//ledare/layout` and
      `//ledare/layout/routing` deps from `renaming`, `renaming_test`,
      `fixture_goldens`, all 20 `stick/cases:*_check_test_{gf180mcuD,sky130A}`
      targets, and `framework_tests:double_tail_procedural_test` (with
      `//ledare/layout/stick/cases:draw_dependency_test` holding the package's
      layering exception).
    - **Done in step 17 piece 2 (Python script-mode drawing and
      `capacitor_units` parity gate):** deleted Python-`Layout` drawing from
      `ledare/layout/procedural/script_layout.py` (`Drawn`, `placed`,
      `drawn_on`, `drawn_all_from`, `drawn_from`), keeping the host-step helpers
      (`ScriptError`, `Outputs`, `Written`, `name_of`, `_hosted`, `evaluated`,
      `planned`) run by `ledare/layout/drawers/script_drawer.py` and
      `script_edits.py`; trimmed direct dead deps (including `//ledare/layout`
      and `//ledare/layout/routing`, switching to `//ledare/layout:child_cells`)
      from `//ledare/layout/procedural:script`,
      `//ledare/layout/drawers:script_drawer`, and
      `//ledare/layout/drawers:script_edits` (leaving `:diagram_drawer` for
      piece 3); and deleted `ledare/layout/stick/cases/script_rows.py`
      (`:script_rows`),
      `framework_tests/rows_capacitor_units_requests_record.py`
      (`:rows_capacitor_units_requests_record`), and
      `ledare/layout/draw/lowering_cases/capacitor_units_parity.rs`
      (`:capacitor_units_parity`) after a final 9/9 byte-for-byte parity pass at
      `e2c812379`. The Rust
      `//ledare/layout/draw/lowering_cases:capacitor_units_cases` and
      `:capacitor_units_test` stay (L1 retired `gate.rs`).
    - **Done in MR 10 (step 17 closed):** deleted Python `Layout`
      (`ledare/layout/layout.py`, `placed_gates.py`, `layout_state.py`,
      `//ledare/layout:layout`), `ledare/layout/routing/lowered.py`
      (`//ledare/layout/routing:routing`, `routing/__init__.py`),
      `routing/graph_texts.py`, `ledare/layout/inverter_case.py`,
      `case_drawing.rows`, orphaned testdata (`cell_rows_loaded.stk`,
      `cell_rows_two.stk`, `inverter_rows.stk`, `stage.txtpb`,
      `draw/harvested.proto`, `draw/testdata/harvested.txtpb`), the
      `_EXTENSION_LINKS` carve-out in `stick/cases/draw_dependency.bzl`, and all
      remaining Python-`Layout` tests (`layout_test.py`,
      `place_declarations_test.py`, `placed_gates_test.py`,
      `draw/draw_state_test.py`, `routing/graph_texts_test.py`,
      `stick/expansion/meets_test.py`, `stick/expansion/subcells_rows_test.py`,
      and the Python-`Layout` methods in `abutting_pins_test.py`,
      `cell_rows_test.py`, `stated_techniques_test.py`, `draw/drawers_test.py`,
      and `stick/diagram_test.py`), moving the two uncovered `StatedFieldTest`
      assertions and `PathTest`'s `statements.by_path` assertions into
      `statements_test.py` and switching `drawers/diagram_drawer_test.py`'s
      `ProgramError` import to `ledare.layout.errors` while dropping
      `//ledare/layout` and `//ledare/layout/routing` from `drawers/BUILD.bazel`
      and `ledare/ledare.bzl` (and switching
      `reading_measuring_imports_found_test` to `//ledare/layout/draw`). Removed
      the fourteen dead `_core` PyO3 bindings (`DrawState`, `DrawRows`,
      `Origin`, `staged`, `apply`, `finish`, `placed_groups`, `pin_problem`,
      `pin_grid_problem`, `routed_spacing_problem`, `routed_width_problem`,
      `same_metal_eligible`, `state_problem`, `cut_mode`) and dropped four
      crates (`draw_state_rust`, `finish_order_rust`, `placed_gates_rust`,
      `cuts_rust`) from `//ledare/layout:core_extension`. Zero Bazel targets in
      the repository name `//ledare/layout:layout` or
      `//ledare/layout/routing:routing`; only the forbidden-string guard tests
      (`dependencies_test.py`, `routing/lowering/directories.bzl`,
      `ledare/lint/purity_test.py`) retain them as literal strings. Docs made
      untrue by the deletion were updated (`AGENTS.md`, `docs/layout.md`,
      `docs/layout_coverage.md`, `docs/lowering.md`, `docs/stick_format.md`,
      `docs/decisions/layout_library.md`, `docs/decisions/routing.md`);
      historical prose and decision entries stay for step 18.

18. **The decisions and the guides**
    ([Decisions to revise](#decisions-to-revise)), and this proposal to
    `proposals/done`.

19. **`compat/` emptied of what this proposal's steps end**: each helper that
    reproduces Python for a reason that this proposal's own steps take away, its
    items below. The rest outlive it, as their reasons are sign-off's, the
    spec's and the sweep's Python and Ledare's words: the mirrored value types'
    check, `python_hash`, `python_format`'s float repr and printable table,
    `python_float` and `python_str`'s layout side, whose end
    [cpython_shaped_helpers.md](cpython_shaped_helpers.md) plans.

    - **Done in `19a` (`set_order` dropped):** removed `python_hash::set_order`
      from `//ledare/layout/finish:latchup_rust` (now ordering rectangles
      deterministically by `(y0, x0, y1, x1)` and checking mixed-midpoint runs
      in `near_taps` as both polarities so their verdict is order-free),
      `//ledare/layout/rows:rows_rust` (now passing sorted unique widths via
      `building::Widths::of`), `ledare.layout.rows._placement.set_order` /
      `SetOrderTest`, and `//ledare/layout/compat:python_hash_rust` (dropping
      `Objects/setobject.c` from its notice and
      `third_party/licenses/README.md`). Kept `MODULUS`, `int`, `bool`, and
      `tuple` in `python_hash_rust` for `core_extension.rs`.

    - **19c-1, done:** dropped CPython startup and text-I/O emulation from
      `//ledare/signoff/reading_tests:tests_program_rust` (`program.rs`'s
      `startup_of`, `stdout_encoding`, `stdout_encoding_of`,
      `int_max_str_digits`, `PYTHONUNBUFFERED` handling, and `Stdout`
      buffering/exit-120 shim; `command.rs`'s `COLUMNS` `python_int` and
      digit-limit shim, now parsed with `str::parse::<usize>()`) and through
      `tests_program::main_with` from `reading` and `answers_reading`; switched
      `checks.rs`'s `symmetry` and `matching` to
      `signoff_items::DEFAULT_MAX_DIGITS` directly; dropped
      `//ledare/layout/compat:python_text_rust` from
      `ledare/signoff/reading_tests/BUILD.bazel` (removing `//ledare/signoff`'s
      last direct dependency on `//ledare/layout/compat:python_text_rust`);
      removed the `Stdout` CPython translation row from
      `third_party/licenses/README.md`; and recorded the native-Rust-programs
      decision in `docs/decisions/layout_library.md` and
      `docs/decisions/verification.md`.

    - **Done in `19b` (`portable_hypot` rehomed):** moved
      `ledare/layout/compat/python_hypot.rs` to `ledare/portable_hypot.rs`
      (`//ledare:portable_hypot_rust`, `crate_name = "portable_hypot"`) beside
      `python_format` and `python_float`, keeping CPython 3.12's algorithm for
      cross-platform bit-exactness across Linux and macOS rather than for Python
      compatibility. Moved `hypot_cpython.{py,txt}` to `ledare/testdata/` so
      `//ledare:portable_hypot_rust_test` directly verifies the 600+ bit-exact
      vectors alongside `//ledare/spec:hypot_cpython_test`, updated all four
      callers (`rows:intervening_rows_rust`,
      `signoff/electromigration:network_rust`,
      `signoff/matching:matching_measures_rust`, `spec:expectations_rust`), and
      added `:portable_hypot_rust` to `//ledare:python_crates_test`.

    - **19c-3, done:** dropped `//ledare/layout/compat:python_text_rust` and all
      CPython startup, text-I/O, `pathlib`, surrogate-escape, and Unicode digit
      shims from `ledare/layout/stick/stick_steps.rs` and `stick_steps_tests.rs`
      (ignoring `PYTHON*` and locale variables, dropping `PYTHONUNBUFFERED` /
      exit-120 shutdown buffering, using `Path`/`PathBuf` as given and opening
      files by `OsStr`, using lossy U+FFFD only in messages while refusing
      non-UTF-8 data arguments `--block`/`--variant`/`--pdk`/`--pdks`, parsing
      `--subcell-depth` as signed ASCII `i64` with overflow refused, using
      Rust's `Utf8Error` wording for decode errors, and sorting `called_parts`
      by `OsStr` `file_name()`); also switched `stick_expand.rs` to `args_os()`
      with `OsStr` file opens and non-UTF-8 data-argument refusal, and deleted
      unused `stick_failures::unflushed`; left shared `stick_arguments.rs` and
      `stick_failures.rs` to 19c-4; extended the native-Rust-programs decision
      entry in `docs/decisions/layout_library.md`.

    - **Done in `19c-2` (rows' `WORD` table dropped):** replaced the 748-range
      CPython 3.12 Unicode 15.0.0 `\w` table in `ledare/layout/rows/text.rs`
      with `char::is_alphanumeric() || '_'`, removed `_placement.words` and
      `placement_extension_test.py`'s `test_words_are_pythons`, updated
      `declarations_tests.rs` and `text_tests.rs`, and updated
      `docs/decisions/rows.md`.

    - **19c-4a, done (`stick_arguments` and `draw_arguments` on `lexopt`):**
      rebuilt `ledare/layout/stick/stick_arguments.rs` on `@crates//:lexopt`
      (strict `--flag=value` only, no `--`, abbreviations, or `-h`/`--help`,
      native Rust error wording matching 19d-1 with lossy U+FFFD in refusals,
      standard signed ASCII `i64` validation on every occurrence of
      `--subcell-depth`, UTF-8 validation on every occurrence of `--block`,
      `--variant`, `--pdk`, and `--pdks` as parsed so later repeats cannot mask
      invalid data and `draw --read` never writes lossy `Read` fields, retaining
      every occurrence per flag via `Arguments::all`), dropped `stick_steps`'s
      duplicate `int_of`, updated `ledare/layout/draw/draw_arguments.rs` to
      validate every occurrence of `LIMITS` and format refusals with lossy
      U+FFFD, dropped `//ledare/layout/compat:python_text_rust` from both parser
      targets, updated `stick_arguments_tests.rs`, `stick_steps_tests.rs`,
      `draw_arguments_tests.rs`, `draw_test.py` (removing
      `test_every_decimal_digit_is_an_ints`) and `draw_test_expected.txtpb`, and
      extended the native-Rust-programs decision in
      `docs/decisions/layout_library.md`.

    - **19c-4b, done (retired remaining `python_text` callers and deleted
      `compat/python_text`):** exposed `file_format::is_identifier` from
      `ledare/file_format` and called it from `draw/choices.rs`; switched
      `model/child_cells.rs`'s `Child::source` to UTF-8 `String`; retired
      `//ledare/layout/compat:python_text_rust` from `stick_failures.rs`,
      `model/child_cells.rs`, `draw.rs`, `draw_inputs.rs`, `draw_rows.rs`,
      `applied.rs`, `lowering.rs`, `choices.rs`, `failure_words.rs`,
      `failure_words_testing.rs`, `check_placed_rows.rs`, and `finish_placed.rs`
      (direct `OsStr` file I/O without `pathlib` normalization, `OsStr`-sorted
      directory entries, lossy U+FFFD in messages only, non-UTF-8 refusal for
      `--child-cells` targets plus non-UTF-8 source basenames when serializing
      `--read` (`Read.source`), Rust `Utf8Error` wording,
      `char::is_alphanumeric() || '_'`, ASCII digits in `choices` and
      `failure_words::source_line` returning `None` on `u64` overflow without a
      4300-digit cap); trimmed `failure_words_test.py`'s three Python
      table-identity tests; updated `draw_test.py` and re-recorded
      `draw_test_expected.txtpb`; deleted
      `ledare/layout/compat/{python_text.rs, python_text_tests.rs, python_words.rs}`
      and dropped `python_words.rs` from `third_party/licenses/README.md`;
      extended the native-Rust-programs decision in
      `docs/decisions/layout_library.md`.

    - **19d, sign-off's own CPython quirks:**

      - **19d-0, done:** added `lexopt` `0.3.2` (`default_features = False`,
        zero dependencies) to `@crates` in `MODULE.bazel`, repinned
        `//third_party/rust` with no changes to other crates, and recorded it in
        `docs/decisions/pdks_and_tools.md`.
      - **19d-1, done:** replaced `ledare/signoff/reading_tests/command.rs`'s
        CPython `argparse.py` port with a `lexopt`-based `--option=value` parser
        (keeping `@<rlocation>` argument files via `program::command_line` and
        `-h`/`--help` refusal with usage and exit 2; dropping prefix
        abbreviations, `--flag value`, `--`, chained short flags, Unicode `-١`
        negative-number matching, and `COLUMNS`/terminal-width wrapping);
        dropped `python_format_rust`, `items_rust`, and `@crates//:libc` from
        `tests_program_rust` and added `@crates//:lexopt`; removed the
        `command.rs` row from `third_party/licenses/README.md`; extended the
        native-Rust-programs decision in `docs/decisions/layout_library.md`.
      - **19d-2, done:** replaced `//ledare/signoff:python_runfiles_rust` with
        `@rules_rust//rust/runfiles` in `report_files.rs` and `program/files.rs`
        (plus a small `mkdtemp` helper in `report_files.rs` using `TEST_TMPDIR`
        then `std::env::temp_dir()`), deleted `python_runfiles.rs`,
        `python_runfiles_tests.rs`, their targets, and their two rows in
        `third_party/licenses/README.md`, and extended
        `docs/decisions/layout_library.md`.
      - **19d-3a, done:** retired `//ledare/signoff:python_os_rust` (`fs_words`,
        `fs_repr`, `pathlib`, `os_error`) from all eight judge, table, and DRC
        targets (`report_files_rust`, `argument_files_rust`,
        `reading_tests:tests_program_rust`,
        `reading_tests:reading_program_rust`,
        `answers_tests:answers_program_rust`, `table:table_rust`,
        `drc:klayout_report_rust`, and `drc:drc_adapt`), replaced
        `drc/adapter`'s `pathlib.Path.name` helper with `Path::file_name()`,
        dropped `PosixPath`/`<DirEntry>` error reprs and `python_format_rust`
        from `answers_program_rust`, dropped `errno`/`strerror`/`filename` from
        the ephemeral `reading_tests/listing_arguments.proto` IPC message,
        switched paths to `Path` as given opened by `OsStr`, formatted messages
        with lossy U+FFFD and Rust `<path>: <io::Error>` wording under
        `<Class>: <words>`, and extended `docs/decisions/layout_library.md`.
        Kept `_os_error` in `programs.py::raised` until 19d-3b because the
        sign-off action programs and `lvs` still emit `[Errno N]`.
      - **19d-3b, done:** retired `//ledare/signoff:python_os_rust` from the
        remaining sign-off action programs (`program`, `pool_program`,
        `matching_report`, `symmetry_report`, unused dep in
        `high_voltage_wells_report`), retired `[Errno N]` wording and CPython's
        `\udcXX` / `path_repr` / `UnicodeEncodeError` path diagnostics from
        `ledare/layout/eda.rs` (serving LVS, fill, and extraction) in favor of
        Rust's `<path>: <io::Error>` under Python's matching `OSError` subclass
        name and lossy U+FFFD with `{:?}` quoting, removed `_os_error` from
        `ledare/signoff/programs.py::raised` (updating `lvs_check_test.py`,
        `measuring_test.py`, and `programs_test.py` to hold whole messages),
        deleted `python_os.rs`, `python_os_tests.rs`, `python_os_rust`, and
        `python_os_rust_test`, and extended `docs/decisions/layout_library.md`.
      - **19d-4, done:** switched `//ledare/signoff:items_rust` and every
        sign-off caller (`matching_rules`, `matching_reading`,
        `matching_measures`, `matching_check`, `layout_reading`, `tap_contacts`,
        `cells`, `speed_critical_fanout`, `program`, `symmetry/groups`, `table`,
        `reading_tests/checks`, `pool_program`, plus `matching_rules.py` and
        `mirror_rules.py` for Python parity) to ASCII digits (`0`–`9`), dropped
        the 4,300-digit cap / `NotAnInt` / `Digits` / `Unicode` / `Ascii` /
        `DEFAULT_MAX_DIGITS` / `LEAST_MAX_DIGITS` / `UNICODE_VERSION`, removed
        `//ledare/signoff:__pkg__` from `//ledare:python_digits_rust`'s
        visibility, and updated `docs/decisions/layout_library.md`.
      - **19d-5, done:** switched `//ledare:python_float_rust`,
        `//ledare/circuit:external_spice_rust` (and `external_spice.py`
        `re.ASCII`), and `//ledare/circuit:net_names_rust` (and `names.py`
        `re.ASCII`) to ASCII digits (`0`–`9`), deleted `python_float::digit`,
        `//ledare:python_digits_rust`, `python_digits.rs`, and
        `unicode_digits.{rs,py,_test.py}`, and extended
        `docs/decisions/layout_library.md`.
      - **19d-6 (approved, split into 19d-6a and 19d-6b):**
        - **19d-6a, done:** switched all eight `Text = Vec<u8>` sign-off crates
          (`passive_units`, `contact_coverage`, `guard_rings`, `matched_cuts`,
          `redundant_cuts`, `resistor_routing`, `source_taps`,
          `u_shaped_diffusion`), `passive_units.py`,
          `passive_units_extension.rs`, and `passive_units_test.py`, and their
          callers in `cells/{cells,matched,rings,sources,python}.rs` and
          `matching/{cell,report_tests}.rs` from `surrogatepass` `Vec<u8>` to
          UTF-8 `String`/`&str`, refusing non-UTF-8 strings at the PyO3 boundary
          with `UnicodeEncodeError`, and updated
          `docs/decisions/layout_library.md`.
        - **19d-6b, done:** retired `//ledare:python_str_rust` (`Bytes`,
          `code_points`, `repr`, `text`) and deleted it outright; switched
          `ledare/listing.rs`, `matching_rules`, `catalogue`, `report_files`,
          all sign-off reading/judge/table crates (`answers_reading`,
          `pool_reading`, `layout_reading`, `matching_reading` dropping
          `UNICODE_ENCODE_ERROR`, `guidelines`, `diode_bias_reading`,
          `electromigration_reading`, `high_voltage_wells_reading`,
          `hot_carriers_reading`, `poly_currents_reading`,
          `resistor_currents_reading`, `voltages_reading`, `voltages_words`,
          `table`, `reading_tests`, `answers_tests`), `view/signoff`, and the
          Python-bridge IPC (`listing_arguments.proto`, `shortfalls.proto`,
          `arguments.py`, `sweep/sweep.py`) to UTF-8 `&str`/`String`, refusing
          non-UTF-8 wire bytes and lone surrogates plainly (keeping the layout
          side's `surrogatepass` uses for
          [cpython_shaped_helpers.md](cpython_shaped_helpers.md)), and updated
          `docs/decisions/layout_library.md`.

    - **19e, remaining `argparse` ports:** move the remaining `argparse` ports
      onto `lexopt`: on the sign-off side `ledare/signoff/program/main.rs`,
      `ledare/signoff/symmetry/symmetry_report.rs`,
      `ledare/signoff/matching/matching_report.rs`,
      `ledare/signoff/pool_program.rs`, `ledare/signoff/drc/adapt.rs`, and
      `ledare/signoff/lvs/lvs_main.rs` (`answers_tests/answers.rs` already
      delegates to `reading_tests/command.rs`, moved in 19d-1); on the layout
      side `ledare/layout/golden/block_golden.rs` (19e-L2),
      `ledare/layout/extraction/extract_main.rs` (19e-L3), and
      `ledare/layout/routing/lowering/program/lower.rs` (19e-L4):

      - **19e-L1, done:** replaced `ledare/exceptions/cli.rs`
        (`exceptions_extract`)'s argparse loop and negative-number heuristic
        with `@crates//:lexopt` (strict `--flag=value`, keeping `@<argfile>`
        expansion and `-h`/`--help` printing usage and exiting 0; keeping
        filesystem paths as raw `OsStr`/`PathBuf`, checking UTF-8 on data
        fields, quoting missing or unreadable argument-file paths with `{:?}`,
        and refusing `-h=x`, `--help=x`, `-hx`, `-hh`, `--flag value`, `--`, and
        missing required flags with two-line `usage:` /
        `exceptions_extract: error:` stderr and exit 2); updated
        `ledare/exceptions/tests.rs` and restructured the native-Rust-programs
        decision in `docs/decisions/layout_library.md` into per-program bullets.
      - **19e-L2, done:** replaced `ledare/layout/golden/block_golden.rs`'s
        CPython 3.12 `argparse` port with `@crates//:lexopt` (strict
        `--flag=value` plus bare `--update`, keeping `@<rlocation>` expansion
        and `-h`/`--help` printing usage and exiting 0; keeping filesystem paths
        `--entries`, `--written`, `--dump`, and resolved `@` files as raw
        `OsStr`/`PathBuf` via `golden::Args` + `joined_os`, validating UTF-8 on
        every occurrence of data flags and `@<rlocation>` / argfile contents,
        and refusing `-h=x`, `--help=x`, `-hx`, `-hh`, `--update=1`,
        `--flag value`, prefix abbreviations, `--`, and unknown or missing flags
        with two-line `usage:` / `block_golden: error:` stderr and exit 2);
        updated `block_golden_tests.rs` and `golden_tests.rs`, and added the
        `block_golden` bullet to `docs/decisions/layout_library.md`.
      - **19e-L3, done:** replaced `ledare/layout/extraction/extract_main.rs`
        (`extract_program`)'s hand-rolled argparse loop with `@crates//:lexopt`
        (strict `--flag=value` only, keeping all eight path flags as raw
        `OsString` bytes and validating UTF-8 on every occurrence of `--pdk`;
        keeping `-h`/`--help` refused with exit 2 along with `--flag value`,
        prefix abbreviations, `--`, short options, positionals, missing required
        flags, and missing/both `--pdk`/`--descriptor` in two-line `usage:` /
        `extract_program: error:` wording); updated `extract_main.rs`'s unit
        tests and added the `extract_program` bullet to
        `docs/decisions/layout_library.md`.
      - **19e-L4, done:** replaced
        `ledare/layout/routing/lowering/program/lower.rs` (`lower`)'s argparse
        loop and negative-number heuristic with `@crates//:lexopt` (strict
        `--flag=value`, keeping `-h`/`--help` -> exit 0, bare `-` for
        stdin/stdout, and `--` before paths beginning with `-`; keeping
        `<request>`, `<result>`, `--trace`, and `BUILD_WORKING_DIRECTORY` as raw
        `OsString`/`PathBuf` bytes; validating UTF-8 and range on every
        occurrence of `--work-limit`, `--conflict-limit`, `--budget`, and
        `--workers` with last valid repeat winning; refusing `-h=x`, `--help=x`,
        `-hx`, `-hh`, `--flag value`, prefix abbreviations, unknown options, and
        extra/missing positionals with two-line `usage:` / `lower: error:`
        stderr using lossy U+FFFD inside `{:?}` and exit 2); dropped
        `//ledare:python_format_rust` from `lower_binary`, updated
        `docs/lowering.md` and `lower_tests.rs` (including process-level
        exit-code and stream checks), and added the `lower` bullet to
        `docs/decisions/layout_library.md`.
      - **19e-S1, done, the sign-off programs' parser:** one parser for every
        sign-off program, `ledare/signoff/command` (the crate
        `signoff_command`), on `lexopt`, of `reading_tests/command.rs`
        generalized: an optional subcommand, stored, appended and flag options,
        each a text (UTF-8) or a path (`OsStr`), and a program's style of its
        help (none, refused or offered) and of a stored option given twice
        (refused or the last kept). `reading` and `answers_reading` read their
        tables with it, their words the same, and `signoff` and `drc_adapt` move
        onto it: strict `--option=value`, each option once, `signoff`'s help
        offered. Gate: the sign-off and DRC-adapt reports of six sampled blocks,
        with their variants, on both PDKs the same bytes at base and head.
      - **19e-S2, done, `lvs_program`:** on the sign-off programs' parser, of
        `report` and `extract`, strict `--option=value`, each option once, no
        help, and one of `--pdk` and `--descriptor`; in one train with the MRs
        that rerun every layout's actions too, as it reruns every block's LVS.
        Gate: the LVS and netgen reports of six sampled blocks, with their
        variants, on both PDKs the same bytes at base and head.
      - **19e-S3a, done, the pool programs:** the nine pool report programs'
        `arguments` on the sign-off programs' parser, of a table that each
        program's `Takes` gives (`signoff_command::parse_table`, which
        `parse_with` delegates to, so that the other programs' tables and words
        are unchanged): each stored option once, the fills' options appended,
        and `--in-process` a flag that may be given again; `--block` and `--pdk`
        not empty, a part's choice `given` or `deferred`, a fill's number ASCII
        digits. Gate: the nine pool reports of six sampled blocks, with their
        variants, on both PDKs the same bytes at base and head.
      - **19e-S3b, done, `matching_report` and `symmetry_report`:** on the
        sign-off programs' parser, of `report`, strict `--option=value`, each
        stored option once, no help, the PDK's name not empty;
        `matching_report`'s `--tested` appended and `--origins` optional,
        `symmetry_report`'s `--calibration` and `--asked` together and `--plan`
        a flag within them (`signoff_command`'s `within`). Gate: the matching
        and symmetry reports of six sampled blocks, with their variants, on both
        PDKs the same bytes at base and head, and, as the symmetry planners
        carry `symmetry_report`, their plans' request files the same bytes and
        every LedareSimulate action a cache hit.

### Follow-ups

What the port found that its gates leave as they are, as each step's outputs are
base's: a change of what a block draws, or a worst case that base shares. Each
is an MR of its own, at the point that it names.

- **A case that tells the lengths' level's weights apart,** with the next MR
  that edits the lowering's lengths' level (solve/constraints.rs's `LENGTHS_K`)
  or the tie's case (draw/lowering_cases/'s
  `a_tie_between_an_escape_and_the_edge_takes_the_smaller_cell`): no test of the
  lowering's, Rust's or Python's, fails with the cell's box weighing 1 nm of
  wire a nm in place of 100 (!1544's review), as the tie's case ties at 1 too. A
  fixture of real placement where a larger box buys a wire saving between 1 and
  100 times its growth tells them apart.

- **A case where the proof alone holds an object's own space,** with the next MR
  that edits the proof's check of it (passes/proofs.rs's `declared`) or the open
  orders' offer of it (open_orders.rs): no test of the lowering's package or of
  the drawing's lowering cases fails with that check's lack dropped, nor did
  segments_test.py at 17d's base (17d's seeds). An object's own space
  (`Object.spaces`, a MIM capacitor row's bound's, `NativeRows.object_spaces`)
  is kept by an order of the object (graph_rows.rs's `own_space`), or offered by
  the open orders from an object of one extent, so the proof lacks it only where
  neither holds it. A fixture of an object whose space neither holds tells them
  apart.

- **block_golden.py's reading half,** at 12c or the first MR that reruns its
  users anyway: its `--drawing`, `--cells` and `--circuit` mode (`Drawn`,
  `read`) and block_golden_test.py's tests of it, which no block's test runs
  after 12a-2. Deleting them reruns every test that carries block_golden.py, 99
  by `bazel query 'tests(rdeps(//..., //ledare/layout:block_golden))'`: the 72
  goldens that `layout_golden_test` makes, framework_tests' 23 proof-soundness
  tests and 2 variant-check tests, generate_test and block_golden_test.

- **The tests of the Python drawing's own state,** at step 8 or before step 17:
  those that 7c-2a left drawing by the Python's step by name
  (`drawn_by_python`), as they read what only it holds, move to the program's
  data, so that the Python's in-process drawing that step 8 keeps for them can
  go:

  - **derived_gaps.py and the tests that patch `Layout.finish`**:
    derived_gaps.py patched `Layout.place_rows`, `place_frames` and `state` and
    read `Layout.lowered_choices`; framework_tests' derived_gaps_test and
    decided_points_test read the program's data, done: their layouts drawn by
    the program, the derived gaps pinned in the rows' declarations and the
    choices stated before the `Expanded`'s statements by the drawers' steps with
    a test's edits between them (stick/ and procedural/'s edited_steps,
    testonly), and the lowering read from `--drawn`, all 41 layouts' four
    drawings the cells that the Python drew; and so do the stick cases' tests,
    done: fixture_goldens' `Fixture.drawn` draws by the program, which
    stick/cases' tests take as a test-only data dependency ("Its rules", 4), and
    its derived_gaps_test, choices_alone_test, distances_met_test (its distances
    added to the `Expanded`'s graph) and tap_distance_test read its data, as the
    check tests' cells and the families' goldens do; shapes_before_test and
    `Fixture.drawn_by_python` moved to `draw/lowering_cases:stick_cases_test` in
    step 17 (along with `room_test`'s three direct-`apply_lowering` conflict
    cases); the stick tests of current_dac, mirror_bank, miller_ota, ota,
    ota_low_offset and resistor_preamp patched `Layout.finish`, added metal of
    another net to the drawn cell and finished it again, done: framework_tests'
    stated_techniques_test runs the drawing program's own steps on each block's
    drawing line in its process, the metal drawn between the lowering and
    `finish`, which refuses each in its check's words, `clear` or `shield`, as
    no input of the program carries metal past the lowering; and
    stick_block_test's drawn_choices_test, which read `Layout.lowered_choices`,
    and script_layout_test's SplitGroupTest, which read the `Layout`'s MOSFETs,
    done: the first holds the choices that the program writes (`--choices`) to
    its lowering's records in what it drew (`--drawn`), its copy with the
    choices written back drawn by the program too, and the second recognises the
    gates in the program's cell by the schematic's MOSFETs (statements.py's
    `mosfets`), all that `Layout._mosfets` read; and framework_tests'
    StrongArmRulesTest, done: it holds the drawing's rules (`DrawnLayout.tech`)
    to its own assertion, diff's rows kept at the PDK's least, and no longer to
    the Python `Layout`'s;
  - **the inspection** (routing/inspection.py's `inspect`, the double tail's
    inspection and its procedural test), done: it reads the lowering's `Drawn`
    and the rows' message that the program writes (`DrawnLayout.lowered`,
    `lowered_rows`), in place of the Python's `DrawnGraph` and `NativeRows`, and
    the two draw by the program; and so does the specimen, a symmetric pair
    (ledare/tests/assisted_pair), whose build's drawn result and lowered rows
    its inspection test and example read, assistance_case.py, which lowered a
    `Layout` built in Python, deleted;
  - **the conflicts' rooms**, done: the program's record of its failure
    (draw_failure.proto) holds, of a refusal that is the lowering's own, what
    its words were made from: the lowering's failure as its result gives one
    (the conflict as the room's request asks of it, led by what no gaps fix, or
    the work limit met finding its room), the limits that the request that
    failed was solved at, and the room that the words asked for, as its request
    found it, none, or why it couldn't be found; none of another refusal. A
    drawer's `DrawingRefused` carries them decoded (`lowering`, `limits`,
    `room`), and the program takes the lowering's limits as flags of its own,
    passed on to each request (`--work-limit`, `--conflict-limit`, `--budget`,
    `--workers`), which a tool or a test gives a drawer (`limits=`) and no
    layout action does, as the drawer-lines tests hold (decisions/routing.md,
    "Budget the metric solve's work ..."). The stick tests of the preamp (two
    cases) and the StrongARM (one) read the room and the conflict from it;
    draw_test holds the record of each result of the room's request; and
    room_test's 12 cases that draw a case read the program's drawing and its
    refusal (`Fixture.edited`, its PDK and limits given). Three of its direct
    `apply_lowering` conflict cases (conflict across x, no gaps that would do,
    and the lead on free gaps) moved to `draw/lowering_cases:stick_cases_test`
    in step 17; its 11 others stay on the Python until step 17 deletes
    `lowered.py`: they lower the case through lowered.py (`lower`,
    `apply_lowering`, the room found once asked, the rows placed again for
    authored routing, a failed lowering leaving the layout, its rows and what
    its room reads as given), stage the Python's drawing step (nothing drawn
    before or after the rows left behind), or patch lowered.py (`room_of`, a
    work limit met finding the room, located where nothing is placed, a room
    that fails otherwise; `drawing`, TwoTapRowsTest's first request failing with
    no drawing asked for), which draw_test holds the program's own room alike
    to, of every result of the room's request.
  - **The stick_layouts harness**, done: framework_tests' stick_layouts.py
    (`draw`), with stick_draw_report, stick_search, stick_layouts_check_test and
    stick_layouts_failures, drew by the Python by name. It places the rows and
    expands them as before, then runs the drawing program once on the build's
    line of the block's own drawing, at the search's limits as the program's own
    flags (the conflicts' rooms above), and builds its `Outcome` from what the
    program wrote: its cell (`DrawnLayout`), what its lowering drew (`--drawn`:
    the objective's levels, the discovery's passes, the CP-SAT work), its
    choices, and of a refusal its record (the lowering's own failure for
    `failure_kind`, `limit_met` and the places, the limits). A refusal is at the
    stage that the record names, the program's step that refused it (`stage`):
    its lowering, `apply`, the expansion's sayings and its choices at
    `lowering`, `finish` at `finish`, any other a fault of Ledare's; and another
    refusal than the lowering's own has the kind that the Python's class gave
    it, and its name before the words, which the record names where it wasn't
    LayoutError (`refusal_class`). The program's one run is the stage
    `lowering`'s time, `finish` within it. A variant that `finish` refuses has
    what its lowering drew and chose, and one whose choices can't be said what
    it drew, which the program writes before it refuses where its caller asks
    for its record, but no cell, as the program writes none of a refused layout,
    so no golden entry, where the Python kept its unfinished cell; none fails
    there. The harness's CPU deadline went with its Python lowering, as the
    program is the build's, bounded by `lower`'s work limits and Bazel's
    timeouts; stick_draw_report gives the program a deadline of its own, an hour
    of wall-clock time, as no Bazel timeout bounds a tool, the report's DEADLINE
    where it is met. routing/tool_limits.py, the Python runner at a tool's
    limits, went with its visibility test, as the harness was its one tool. The
    record's stage, its class and the room's limit changed the program, so every
    layout drew again, the same.
  - **The lowering's and the cases' tests on the Python `Layout`**, which 7c-2b
    left as they are:
    - **The files:** stick/expansion's cells_drawn, strap_span_drawn,
      strap_wide_drawn, meets, subcells_rows and lowered; stick/cases' widths
      and room, and its check tests' renaming cases, ten families' (the frames'
      reversed names among them), which lower a case again with its objects'
      names reversed (`Fixture.renaming`, routing/renaming.py's `fingerprints`);
      and diagram_test's cases of the drawing's transaction, of a subcell's own
      drawing and of its request.
    - **What each reads that only the Python holds:** a ConstraintError's `room`
      and the lowered graph (room, widths); placing the rows again, snapshots
      and requests (meets, subcells_rows, diagram_test's subcells' cases); the
      transaction (cells_drawn, diagram_test's); `lowered.routed`
      (strap_span_drawn, strap_wide_drawn); and lowered.py itself (lowered_test
      and the renaming cases, which lower through it, on rows that the Python
      places again, and so move no earlier than step 17, which deletes it).
    - **Where each goes:** a Rust test in the crate that holds its check, the
      lowering's application, the rows' placement or `finish`, or a fixture of
      the program's data.
    - **What it needs first:** nothing more of the program: the record's fields
      that a test reads of a failure's structure, the lowering's `Failure`, its
      room and its limits, are there since the conflicts' rooms above.
    - **Done:** stick/cases' widths_test, its 18 cases drawn by the program, the
      widths and the rows' gaps edited between the steps (`Fixture.edited`),
      each case's assertions read of what the program wrote (the cell,
      `--drawn`'s shapes and runs, the rows drawn on) or of its refusal.
    - **Done, the renaming cases:** the ten families' renaming cases draw a case
      by the program twice, the second time through `lower_stand_in`'s
      `--rename=reversed` (`Fixture.fingerprints`, routing/renaming.py's
      `fingerprints`), and compare the two cells' fingerprints, every request's
      reversed names and every drawn pair's `vias_found`; none lowers through
      lowered.py.
    - **Done, the expansion's drawings:** what stick/expansion's tests drew by
      the Python's drawing step moved to draw/'s drawers_test, as the package
      may not depend on the program ("Its rules", 4; strap_pins_drawn's and
      pass_through_drawn's way at 7c-2b), their fixtures in `drawn_fixtures`,
      drawn by the program, edited between the steps where a case changes its
      `Expanded` or its declarations (`TestEdits`): cells_drawn's DAC, its meets
      checked on the drawn cell, a crossed one refused at its place, a meet's
      half choosing its pins, and its arrays' exclusion over the gap between
      them; meets' drawn cell; strap_wide_drawn's two straps, whose test goes;
      and strap_span_drawn's pins between landings, with the parents that land
      on them, at the order completion's own rule. NeckTest of cells_drawn,
      `met`'s and `necks`' cases, moved to draw/ applied_tests.rs, a test
      source, so no program's bytes change. cells_drawn's crossed meet refused,
      the last of it on the Python, went with diagram.py's Python drawing (its
      transaction went with diagram_test's, below). Its arrays placed again
      alike, strap_span_drawn's order completion's rule reversed and
      subcells_rows' `finish` of the block
      (`test_the_subcell_is_drawn_as_its_cell_and_placed_again`) moved to Rust
      at step 17 (MR E1, draw/lowering_cases' expansion_e1_tests.rs).
    - **Done, `drawn_by_python`:** diagram_test's cases of a subcell's own
      drawing and of its request moved to draw/'s draw_test
      (`SubcellDrawingTest`), the subcell drawn by the program on a `--part`
      line of the stick fixtures, its first request recorded by draw_compare's
      stand-in for the lowering's program, the block's own refusals that they
      set it beside drawn by the drawer; diagram_test's and script_test's cache
      cases stand a fixed library in for the cells drawn; and framework_tests'
      StrongArmRulesTest holds its own assertion. Then the drawers'
      `drawn_by_python` (`DiagramLayout`'s and `ScriptLayout`'s) went, and
      diagram_test's `test_a_subcells_layout_reads_no_edges` (of the Python
      `Layout`'s own `edges` of a part) went with Python `Layout` in step 17's
      MR 10. shapes_before_test, which drew through `Fixture.drawn_by_python`,
      moved to Rust at step 17 (draw/lowering_cases'
      stick_shapes_before_tests.rs).
    - **Done, the drawing's transaction:** diagram_test's three cases of it (a
      failed lowering, a failure leaving the edges and pins, a failed `finish`)
      and cells_drawn's (a refused meet leaves the layout as given) went. What
      each read of the Python `Layout`'s own state, every field of it as it was
      given, has no counterpart in the program, which draws each run afresh and
      writes none of a refused layout. What the program must hold of the same
      failures, draw_test's `LoweringTest` holds. Two new cases run outside its
      comparison, each request kept by draw_runs' stand-in, so that no
      expectation records them: a refused lowering's first request carries the
      drawing's own `no_end_pads`, and the run writes no file; and the first
      request carries the abutting edges and the parameters' pins' places,
      whole, and `finish`'s refusal of a crowded fill exclusion, in its words
      and, by its record, at its stage, writes no file. And
      `test_a_refusal_of_finish_writes_what_its_lowering_drew_for_a_record`,
      whose runs its expectations record, its requests by their hashes
      (`whole`), holds that a refused `finish` writes no file, and its
      `--failure` run that its record names `finish` and that it writes no cell.
    - **Done, diagram.py's Python drawing:** its drawing step went, `place`,
      `draw`, `chosen`, `mark`, `cells`, `met` and `necks`, with its drawings in
      a process, `drawn`, `drawn_with_subcells` and `Drawn`, and what only they
      used, so diagram.py imports neither layout.py nor routing/lowered.py. Its
      steps stay, with the failures' words (`located`, `placed`) and
      `drawn_before_refusal`. Its last callers moved: diagram_test's LocatedTest
      places its rows by the rows' extension (rows/inputs.py's `placed_rows`),
      as the drawers do; cells_drawn_test went whole, drawers_test's
      `CellsDrawnTest` holding the program to its crossed meet; and
      stick/expansion's meets_test and subcells_rows_test and stick/cases'
      `case_drawing.rows` then went with `layout.py` in step 17's MR 10.
      Comments that named it as their reference name the Python drawing as it
      was, or the program that does its work now.
  - **draw_test, as recorded expectations:** draw_test held the program to
    draw/draw_reference.py, stick_layout.py's draw step, which 8b moved there
    for it, case by case through the whole command, and now to its recorded
    expectations alone.
    - **Done, the expectations recorded:** each run of the program that a
      comparison holds is recorded too, its exit status, its outputs, its
      failure's words and the files that it writes, as an expectation of
      draw_test_expected.txtpb (draw/draw_expected.py), which the test holds the
      program to beside the comparison, rewritten by `--update`, as a golden is
      (layout_library.md, "draw_test records each run of the drawing program
      that its comparison holds as an expectation in a golden file, ...").
    - **Done, the requests:** what draw_test reads of the requests that the
      program hands the lowering's program outside a comparison, as
      `SubcellDrawingTest` reads a subcell's first request, it reads through the
      shared stand-in for that program (//ledare/layout/routing/lowering's
      lower_stand_in.py and lower_proxy.rs), which records each request and
      forwards it to the lowering's program itself, rather than
      draw_compare.py's stand-in, which replays the Python's recorded runs; the
      requests that a comparison sees are its runs' expectations.
    - **Done, draw_test without the Python:** draw_compare.py and
      draw_reference.py went, and generate.py, which only draw_reference.py
      still imported, and the expectations hold the program alone
      (layout_library.md, "draw_test holds each run of the drawing program to
      its expectation in a golden file, ..."). draw/draw_runs.py runs the
      program at each point of its step, and its stand-in for the lowering's
      program replays a case's changed run by its request's bytes and hands any
      other request to the lowering's program itself, keeping each request and
      its run, so that each case that changed a result changes one that the
      lowering's program returned live, never a stored run, and a changed run
      that no request consumed fails its case; a case's rows' file is placed by
      the build's rows step (rows/inputs.py's `placed_rows`), 364 of the 365
      rows' files that the test writes the bytes that the Python placed, and the
      one apart, of a cell near 2^63 that the Python's `Rect` refused to place
      and the rows step places, ends the program in the same OverflowError; a
      subcell level's cells are the program's (`drawn_by_program`), the same
      bytes as the Python drew. Every case moved, none dropped, but for the
      comparison's own tests, of outcomes made by hand
      (`test_a_tracebacks_words_are_compared_of_every_class`,
      `test_a_result_left_unwritten_is_apart`, and
      `test_the_files_are_written_where_the_comparison_puts_them`'s two), whose
      six expectations went with them, and
      `test_a_problems_words_are_carried_as_pythons_bytes`, of the Python's
      `_Finishing` alone, which recorded none: the golden file is the same bytes
      but for those, its header's words, and the one run that the comparison
      left unrecorded and is now held, the 300-level hierarchy's refusal
      (`test_a_hierarchy_of_cells_is_walked_to_the_programs_limit#1`). Each
      assertion that held the program alike of the Python holds it alone, in its
      words: the program's usage literally, a traceback's class and the input
      that it names, and the words of an OSError of a path as Python's `str()`
      writes them. `draw --placed` stays, as `ledare/signoff/placed_rows.py`
      uses it for the rows-only sign-off fixtures and tests.
  - **Done, the drawers' own package:** `DiagramLayout` and `ScriptLayout`, with
    `DrawnLayout`, `drawn_by_program`, `read_drawn` and `run_drawing`, the
    edited steps and rows_parity, moved from stick/ and procedural/ to drawers/,
    which stands after them in rule 1's order and takes no target of draw/, as
    their callers give them the programs (layout_library.md, "The drawers are a
    package of their own, ..."). stick/cases and every other user take them from
    there; rule 4 is unchanged, so stick/cases still takes nothing of draw/ but
    the program. diagram_test's and script_test's cases of the drawers, their
    cache, `run_drawing`, the children's cells given and the references, moved
    into drawers/'s own tests (diagram_drawer_test, script_drawer_test). What
    stays in stick/ and procedural/ is the steps that the drawers run: the
    Python drawing of each went, diagram.py's ("The tests of the Python
    drawing's own state", "Done, diagram.py's Python drawing") and
    script_layout.py's script mode (step 17, piece 2).

  Two fake drawers of tests, `_CapacitorRow` (subcells_test) and
  `_CountingLayout` (spec/dut's block_test), draw their cell with the Python
  `Layout`'s own API, a private method of theirs, their `draw`, which nothing
  calls, typed as `child_cells.Drawer` asks: they go at step 17 with that
  `Layout`.

- **`stick_steps`'s Python-environment checks** — done in step 19c-3 (removed
  `python_text::startup_refusal`, `text_io_refusal`, `reads_utf8`,
  `PYTHONINTMAXSTRDIGITS`, `PYTHONUNBUFFERED`, and the locale's UTF-8 check from
  `ledare/layout/stick/stick_steps.rs` and `stick_steps_tests.rs`).

- **The end pads' room read as G13 reads it,** after step 8, when one program
  draws, so that the layouts that it moves move once. Neither the via rooms nor
  G13's end pads are a step of this port, both being Rust already. The room that
  the lowering keeps for a via's end pad (`passes/via_rows.rs`'s `end_room`)
  reads the line's end once, where G13 reads it up to four times among the pads
  that it drew (ledare/layout/model/end_pads.rs, `finish/`'s `relaxed_pads`), so
  that on gf180mcuD the room can fall short by about 120 nm a side, and G13
  skips the pad with its reason (lowering.md, "A limit of the end pads' rooms").
  The MR first counts, from every block's sign-off report, the end pads that G13
  skips for want of the room, by block and PDK, to say what it costs; then reads
  the room again as G13 does, to where it holds. Its gate: the folded cascode's
  decide pass within CP-SAT's work limit, which the first sketch of it
  (2026-11-23) went past, with 333 orders left open; the goldens of the blocks
  that it moves, ten gf180mcuD blocks then, updated in the MR; and every block's
  DRC as clean as before.

- **The contact arrays past 64 bits** (`devices/primitives.rs`'s `cuts`): its
  arithmetic panics past 64 bits, and it draws a cut at every pitch of a region
  that holds in 64 bits but is very wide, as base did (!1269). With the next MR
  that changes the crate, or alone. Done: its sums and products are exact within
  64 bits and refuse past them, as the rules refuse a length past them
  (`tech::Error::Overflow`, Python's `OverflowError`), where they panicked. A
  very wide region still gets a cut at every pitch, bounded by the devices'
  sizes that a layout declares alone: the most cuts of one layer in any one cell
  that the build draws is 10,171 (buck_stage's contacts on sky130A), and an
  array of a million takes 0.7 s and 0.4 GB through Python, of nine million 6 s
  and 3.2 GB, so that no refusal past a count is needed for what blocks draw.
  Past the memory, a huge array is no refusal but an allocation's failure or the
  process killed for its memory: a tap row from 0 to i64::MAX - 1000 asks for
  about 2^63 nm over a pitch of cuts. The crate's divisions (`floor`, `ceil`)
  refuse past 64 bits too, where they panicked at i64::MIN.

- **The devices' crate's other sums past 64 bits,** which panic as base's did,
  each before what !1461 made refuse, of a layout that no declaration reaches
  (!1461's review): a tap row's fit (`mos.rs`'s `tap_row`, its inner span and
  the columns' width: on gf180mcuD, from i64::MIN to i64::MAX with 4 rows of
  contacts); a stack of vias (`primitives::via`: its squares centred, its
  regions moved and grown, and their widths, for via1's region from i64::MIN to
  i64::MAX, or sky130A's via at x = i64::MAX - 100); a row of cuts' regions
  (`primitives::row_regions`, `cuts * size`:
  `row_regions(tech, "m1", "m2", 2**62)`); and the pads' growth (`enclose` and
  `at_least`, `grown` near i64::MAX). Each function's arithmetic in the crate's
  checked sums, with a test at each edge, in one MR, as their fixes run past the
  arrays' small one. Done: `tap_row` and the strap stack under it
  (`strap_stack`, `at_least_cut`, `around`), a row's gates, pitches and span
  (`mos_row`, `pitches`, `span`, `overhang`; !1481's re-check and !1494's
  review), the guard rings' columns (`tap_column`), `via`, `row_regions`,
  `enclose_rects`, `at_least` and `via_pad` refuse past 64 bits, as the rules
  do, by the crate's checked sums (devices.rs' `plus`, `minus`, `times`,
  `negated` and the rectangles' `width_of`, `grown` and the like), inlined and
  their refusal built off the path of an answer. Built unoptimised, as a test's
  in-process drawing builds them, `cuts` costs 2 % more than main's, `tap_row`,
  `via`, `enclose_rects` and `row_regions` within −2 to +3 %, and `at_least` 2 %
  less, where !1461's helpers made `cuts` 28 % dearer. Against main's crate, on
  100,000 random calls of each over gf180mcuD and sky130A, every answer and
  refusal is main's and each of main's panics a refusal.

- **A drawing too large for memory,** whose sums hold in 64 bits: a checked sum
  refuses only within the last few hundred nm of i64::MAX, and long before that
  a long gate or array exhausts memory, as the drawing draws it whole: under a 4
  GB cap a gate 10 m long (1e10 nm) failed to allocate where one 0.1 m long drew
  (!1481's re-check, through rows/building.rs' `redrawn`), and a ring taller
  than 64 bits whose spans each fit does the same (rows/rings.rs' comment says
  so). A guard is a limit on the lengths that a declaration or a recorded cell
  may state, a rule of its own, which sign-off's redraw
  (signoff/cells/sources.rs, a cell record's `length_nm`) and the rows step's
  `planning::group` would then read. With it, or the next MR that edits
  sources.rs: its `shiftable` and `shifted` as the rows crate's new
  `checked_shifted`, and its comment that the rows crate "doesn't check", which
  !1481 made dated.

- **The matched cuts' shapes read twice** in `signoff_cells`, for their findings
  (`measured`, the shapes that touch each cut's reach) and for their judgements
  (`matched_judgements`, those that overlap it), as base read them (!1277): each
  reads the enclosure layers where both run, the judgements only where cuts were
  found (program.rs's `cuts_found`) and the findings only where the hazard gives
  limits; the cuts' discovery reads its own (`find_matched_cuts`). On the 62
  sign-off actions of the blocks and the framework tests, the program optimized
  and run by hand, best of five: the second reading of the layers' shapes and
  nets costs 47 ms of the actions' 22.1 s, at most 6.1 ms in one (buck_stage's
  on sky130A, of 244 ms), and the two loops of queries and enclosures 30 and 45
  ms, which one query would share only in part. Read once, the layers held by
  `Cells` as its matched cuts are, both enclosures of one query, each of its own
  shapes (the touching ones and the overlapping ones), the judgements' shortcut
  of a net without shapes kept before the cut is grown; with the next MR that
  edits the crate, as an edit of it reruns the report actions of the programs
  that link it, every block's sign-off report and its matching report (through
  `matching_check_rust`).

- **The pins' cover within one layer and net** (layout.py's `pins_on_metal`,
  which `finish` runs): the shapes are grouped by layer and net once, but each
  pin scans every shape of its group, quadratic within one, as base's scan of
  every shape was: 126 ms for 2,000 pins on one layer and net (!1286's
  re-check). The drawing program's `pins_on_metal` scans so too (draw/
  finishing.rs, 6d-1, as Sol's review of !1310 found). A spatial index within
  each group, its candidates given to `rects_cover` in the cell's order, with
  step 3's `finish/` or alone, in both. Done: each group that eight pins or more
  read is indexed once by the crate `relaxed_room`'s `Near`, its rectangles
  alone (`_core.RelaxedNear` in layout.py's `_pins_off_metal`, directly in
  draw/finishing.rs' `pins_off_metal`), its candidates in the cell's order,
  those that overlap the pin kept, so that every answer is the scan's; a group
  that fewer read, and in the program a pin whose rectangle is inverted, is
  scanned. For pins on one layer and net, each over two shapes of its own: the
  Python 203 ms, 5.6 s and 92 s for 2,000, 10,000 and 40,000 pins before, 6, 31
  and 98 ms after; the program, built optimised, 5.1, 91 and 1,164 ms before, 2,
  11 and 45 ms after; and eight shapes 500 µm square with one pin, 2 µs in the
  Python and 0.6 µs in the program, where an index of them took 333 ms.

- **The fingers' runs read against every diffusion of the cell** (fingers.rs's
  `recognised`): the runs' part is done by !1378 (`b1e8bbc68`), which added
  `Bands` to index the flat cell's diffusion for each finger's run instead of
  scanning every diffusion shape (which took 3.9 s for 10,000 fingers and 88 s
  for 40,000 in placed cells of a thousand each, !1319's review). Within one
  cell is done too: `recognised` and `channels_at` index the cell's own polys,
  diffusion regions and (lazily, where two polarities meet) implants by a static
  BVH (`RectIndex`, returning candidates in the cell's order, with strict
  overlap for polys and implants and edge-touch for diffusion regions so
  edge-only polys/implants and corner-only touches prune at subtree bounds),
  sort and index the cell's MOSFETs once by gate and unordered ends
  (`MosfetIndex`), build `dict_of` in one pass, and count each device's and
  dummy's fingers in one pass; on one cell of 2,500, 10,000 and 40,000
  one-finger devices (best of five, where base took 0.163, 3.58 and 105.0 s
  optimized and 1.71, 23.19 and 279.4 s unoptimized), `recognised` now takes
  6.2, 29.0 and 123 ms optimized and 26.9, 113 and 481 ms unoptimized
  (`fastbuild`), and on 8,000 identical edge-only polys ending at x = 0 beside
  8,000 channels starting at x = 0, 6.4 ms optimized (vs 31.3 ms at base) and
  35.3 ms unoptimized (vs 240 ms at base). Across cells' per-sibling module
  rebuild is done too: profiling 2,000 distinct tested siblings on base showed
  96.2 % of `matching_check::report` in `matching_cell::read` rebuilding and
  cloning over all `package.modules` per sibling (`tree_fingers::modules` 46.8 %
  \+ drop 18.5 % + `fingers::recognised` `by_name` 8.4 %, `cell_tree::Nets::new`
  8.4 %, `matching_cell::read`'s own `modules` map ~4.3 %; plus
  `passive_units_of` when any passive exists, and `Flat::of`/`inlets_holding`
  for `same wiring`). `report.rs` now passes its already-built `modules` map
  into `matching_cell::read_with_modules`, `tree_fingers::of_tree_with_modules`
  (cloning MOSFETs only once per distinct non-external module placed in the
  tree), `Nets::with_modules` (with a leaf fast-path and per-visited-cell
  netlist map), `passive_units_with_modules` /
  `passive_units::units_with_modules`, and `Flat::of_with_modules` /
  `inlets_holding_with_modules` / `inlets_of_with_modules`. On 1,000, 3,000 and
  10,000 distinct tested siblings, each a minimal pair (best of five, where base
  at `e4769012e` took 0.650, 12.29 and 153.3 s optimized and 3.37, 36.49 and
  224.2 s unoptimized), `report` now takes 64.3 ms, 276 ms and 1.61 s optimized
  (10.1×, 44.5× and 95.2× faster) and 586 ms, 2.20 s and 16.56 s unoptimized
  (`fastbuild`; 5.7×, 16.6× and 13.5× faster); with an unplaced resistor
  activating `passive_units_with_modules`, 66.4 ms, 301 ms and 1.64 s optimized
  (vs 0.975 and 11.15 s at base for 1,000 and 3,000). Two separate quadratic
  scans remain outside the module lookup: `matching_measures::contact_places`
  (48 % of `measured` instructions by callgrind at 5,000 siblings, scanning all
  of the parent's `measured.diffusion` and `measured.contacts` per finger;
  `dummies`, `compactness`, `metal_over` and `conductors_at` scan linearly
  similarly), and `fingers.rs`'s n-well outline/region scans (`edges(&wells)`,
  `region.lying`, `outline.iter()`), which add 78 ms, 365 ms and 2.87 s
  optimized when 1,000, 3,000 and 10,000 siblings each carry a distinct n-well.

- **The layout's taps.py after the taps' checks' Python** (15j's first MR):
  `measure`, `limit` and `Measured` have no caller but taps_test.py, and its
  docstrings name the deleted signoff/tap_distance/tap_distance.py and
  tap_contacts.py. An edit of it reruns every block's layout, so the next MR
  that edits it, or core_extension.rs' `tap_limit` and `tap_describe_space`,
  removes them with their bindings, the tests of `limit` moving to the crate
  `taps`.

- **The comments that name the sign-off checks' deleted Python** (15j's second
  to sixth MRs): ledare/layout/cell.proto's `GuardRing` names
  signoff/well_bias/well_bias.py and signoff/guard_rings/guard_rings.py, and its
  `tap_rows` signoff/source_taps/source_taps.py; ledare/pdk/pdk.proto's
  `MatchedCuts` signoff/matched_cuts/matched_cuts.py;
  ledare/layout/rows/rings.rs's `recorded` and building.rs's `redrawn`
  signoff/source_taps/source_taps.py; ledare/schematic/intents.py's
  `SpeedCritical` signoff/speed_critical_fanout/speed_critical_fanout.py; and
  ledare/layout/cut_connections.py, model/cut_connections.rs, its tests and
  ledare/layout/model/BUILD.bazel's comment on them
  signoff/redundant_cuts/redundant_cuts.py and its test. An edit of any reruns
  every block's layout, so the next MR that edits it names the crate in their
  place.

- **The comments that name matching's deleted Python** (16g's 6b-2b, which
  deleted matching.py, matching_measures.py, matching_passives.py,
  matching_wiring.py and matching's extension): the crates' docstrings name them
  throughout, matching_check's report.rs and its tests, matching_cell's cell.rs
  and its tests, and matching_measures.rs, wiring.rs and its tests, passives.rs
  and python_numbers.rs; so do matching_report.rs and matching_report.proto,
  matching_origins.py and matching_rules.py, of the Python, ledare/child.py,
  ledare/layout/fingers.py, ledare/signoff/passive_units.py and table.py,
  ledare/pdk/signoff.proto and sky130A_estimates.txtpb,
  signoff/table/matching.rs and its tests, and the electromigration package's
  `__init__.py`. An edit of the crates, the program or the report's schema
  reruns every block's matching report; of matching_origins.py every block's
  origins; of matching_rules.py the matching test's verdict and what carries it;
  of child.py, fingers.py or passive_units.py the actions and tests that carry
  them; of signoff.proto or the estimates every check that reads them; so the
  next MR that edits each names the crate in its place.

- **The comments that name the resistor currents' deleted Python** (16j's
  resistor currents MR): signoff/resistor_currents/resistor_currents.rs's
  docstrings name resistor_currents.py and its extension throughout, as
  resistor_currents_report.rs and resistor_currents_report.proto name
  resistor_currents.py; ledare/pdk/signoff.proto's `ResistorCurrentFigures`,
  signoff/python_int.rs and signoff/poly_currents/poly_currents.py name it too.
  An edit of the crate, the program or its report reruns every block's resistor
  currents' reports, of signoff.proto every check that reads it, of
  python_int.rs every program that links it, and of poly_currents.py the poly
  checks' reports, so the next MR that edits each names the crate in its place.

- **The comments that name the high-voltage wells' deleted Python** (16j's wells
  MR): signoff/high_voltage_wells/high_voltage_wells.rs's docstrings and its
  tests' name high_voltage_wells.py, its `HighVoltageWellsError` and its
  extension throughout, as high_voltage_wells_report.rs names
  high_voltage_wells.py, and signoff/python_int.rs names it too, as do the
  schemas' comments of ledare/pdk/signoff.proto's `HighVoltageWells` and of
  high_voltage_wells_report.proto (!1355's review). An edit of the crate, the
  program or the report's schema reruns every block's high-voltage wells'
  reports, of signoff.proto every check that reads it, and of python_int.rs
  every program that links it, so the next MR that edits each names the crate in
  its place.

- **The comments that name the hot carriers' deleted Python** (16j's hot
  carriers MR): signoff/hot_carriers/hot_carriers.rs's docstrings and its tests'
  name hot_carriers.py, its `HotCarriersError` and its extension throughout, the
  crate's opening pointing to the deleted module's docstring for what the check
  holds, which verification.md's entry on the hot carrier check says meanwhile;
  hot_carriers_report.rs and hot_carriers_report.proto, signoff/python_int.rs,
  signoff/channels.py and hot_carriers_reading.py name it too, as do (!1360's
  review) ledare/pdk/signoff.proto's `HotCarriers`, the PDKs' sign-off and
  estimates files (gf180mcuD_signoff.txtpb, sky130A_signoff.txtpb,
  gf180mcuD_estimates.txtpb, sky130A_estimates.txtpb),
  ledare/schematic/intents.py's `AgingCritical` and the crate's nd.rs. An edit
  of the crate, the program or its report reruns every block's hot carrier
  reports, of python_int.rs every program that links it, of channels.py the
  check's planning, of hot_carriers_reading.py every block's hot carrier test,
  of signoff.proto or a PDK's files every check that reads them, and of
  intents.py every block's actions, so the next MR that edits each names the
  crate in its place.

- **The comments that name the voltage check's and the diode bias's deleted
  Python** (16j's voltages MR): signoff/voltages/voltages.rs, devices.rs,
  series.rs and their tests, voltages_report.rs and voltages_report.proto;
  signoff/diode_bias/diode_bias.rs, its tests, diode_bias_report.rs and
  diode_bias_report.proto; and signoff/numpy.rs, readings.proto,
  electromigration/entering.py, simulation.py and simulation.proto,
  resistor_currents_report.proto, ledare/pdk/pdk.proto and signoff.proto,
  ledare/parameters.proto, ledare/layout/latchup.py,
  ledare/schematic/intents.py, ledare/spec/conditions.py and
  ledare/sim/tolerances.py name voltages.py or diode_bias.py, and so do
  blocks/cdac/requirements/sar_adc.bzl's comment of the lifetimes and
  signoff/pool_program.py's `_unread`, of voltages.py's `pool_of` (!1365's
  review). An edit of each reruns the actions that read it, every block's of the
  protos and of conditions.py, of pool_program.py every block's poly currents'
  and narrow poly's reports and arguments, which their Python programs import,
  and of sar_adc.bzl the analysis of the blocks that load it, so the next MR
  that edits each names the crate in its place.

- **The comments that name check.py's deleted steering, measure.py, figures.py,
  solving.py and poly.py** (16j's first, third, fourth, fifth and seventh
  electromigration MRs): check.rs's `DifferentialInput`, `differential_inputs`,
  `steering_problem` and `steered_splits` name check.py's, which went with their
  bindings, and its `measure`, `measure_entering` and a period's broadcast, and
  measuring.rs's eleven, name measure.py's, which went; figures.rs's twelve and
  measuring.rs's four name figures.py's, measuring.rs's eleven others,
  solve.rs's two and signoff/readings.rs's one solving.py's, and poly.rs's ten,
  poly_currents.rs's two and measuring.rs's one poly.py's and poly_currents.py's
  `held`, which went too; and signoff/electromigration's `__init__.py` still
  lists measure.py, figures.py, solving.py and poly.py among the package's
  modules. An edit of check.rs reruns every block's electromigration report and
  the poly checks'; one of poly.rs or poly_currents.rs, every block's poly
  reports; one of measuring.rs, figures.rs or solve.rs, those and every
  electromigration and matching report besides; one of signoff/readings.rs or of
  the package's `__init__.py`, which every library of the package holds, every
  block's pool readings and simulations and the reports of the checks that read
  the pool; so the next MR that edits each names the crate's own in their place,
  or drops the line.

- **The comments that name the deleted ties.py** (the network's first tests-move
  MR, which deleted it, the crate's `tied`, `ordered`, `TIES` and `NOISE` its
  only copy since): electromigration/measuring.rs's `tied` and `ordered`,
  worst.rs's `TIES` and `NOISE`, and electromigration_reading_tests.rs's
  `NOISE`; matching/wiring.rs's three; poly_currents/poly_currents.rs's two,
  poly_currents_reading.rs's four and its tests' one; and symmetry/groups.rs's
  `TIES`. `ordered`'s comment also names the poly checks as a caller that sorts
  a NaN, where its two callers today, both in measuring.rs, pass only figures
  over their limits, more than 1, none of them NaN, and poly_currents holds its
  own. An edit of each reruns every report of its crate, so the next MR that
  edits it names the crate's own in their place.

- **The crate's `ordered` of a NaN** (electromigration/measuring.rs): given a
  NaN it leaves positions out, `[NaN, 0.9]` ordering as `[]` and `[0.9, NaN]` as
  `[0]`, another answer where it should refuse. No caller reaches it: its two
  callers, both in measuring.rs, order places over their limits, whose key is
  more than 1, which no NaN is. The fix: `ordered` refuses a NaN by name, not
  Python's NaN order, as no caller orders one (`tied` answers a NaN, false, and
  keeps that answer); and ties_test.py's
  `test_a_nan_is_ordered_as_base_ordered_it`, deleted with ties.py in the
  network's first tests-move MR, is ported then as a test of that refusal. An
  edit of measuring.rs reruns every electromigration, poly and matching report,
  so with the next MR that edits it.

- **The rows' redrawing after the source taps' Python** (15j's sixth MR):
  ledare/layout/rows/redrawing.py, and the placement extension's functions that
  it alone calls (`shifted` among them), have no caller but mos_test.py since
  the sign-off program's cells draw the rows again in Rust. An edit of the
  placement extension reruns every block's layout, so the next MR that edits it
  removes them, mos_test's drawing again of a planned row moving to the rows'
  crate's tests.

- **The comments that name symmetry/names.rs** (11c-0): hot_carriers.rs's and
  the sign-off table's voltages.rs's comments on their walks' depth name
  symmetry/names.rs's `LEVELS`, which is ledare/circuit/net_names.rs's since. An
  edit of either reruns every block's hot-carrier check or every table, so the
  next MR that edits each names net_names.rs in its place.

- **The comments that name network_test.py's moved cases** (the network's second
  tests-move MR, which moved them to network_cases_tests.rs):
  measuring_tests.rs's three and network_tests.rs's one. An edit of either
  reruns every report that links the crate, so the next MR that edits each names
  network_cases_tests.rs in their place.

- **shapes.py's `Flat`, `plates`, `regions` and `Face`** (16j's fourth network
  MR, which deleted their only callers, network.py and inlets.py): dead since,
  and held by shapes_test.py, which stays with them. shapes.py is in
  `:entering`, which every block's plans and readings carry: an edit of it
  changes 1,506 runfiles trees and reruns about 1,302 Python actions, each
  block's hot carriers' and electromigration plans and its electromigration
  readings, for some 100 lines. The next MR that edits `:entering` deletes the
  four and shapes_test.py, shapes.py keeping `ElectromigrationError`, which the
  pool's code raises.

- **check_tests.rs's copy of a drawn fixture's reading** (`Fixture` and
  `fixture`, 16j's fourth network MR, which moved the other copy to
  signoff_fixtures' `drawn`, which entering_cases_tests.rs reads):
  check_tests.rs is a source of `check_rust`'s library, so an edit of it reruns
  every block's electromigration, poly and matching reports. The next MR that
  edits it reads `signoff_fixtures::drawn` in place of its own.

- **The comments that name the network's deleted Python** (16j's fourth network
  MR, which deleted network.py, mesh.py, inlets.py and `_network`): 54, 50 in
  the crates (check.rs's 10, check_tests.rs's 1, entering.rs's 1, measuring.rs's
  7, measuring_tests.rs's 3, mesh.rs's 5, network.rs's 9, poly.rs's 1 and
  poly_tests.rs's 2; matching's cell.rs's 4, report.rs's 2 and wiring.rs's 4;
  and poly_currents.rs's 1), and 4 in `:entering` (the package's `__init__.py`'s
  3, which list mesh.py and network.py and the `:network` library, and
  entering.py's docstring's 1, which names inlets.py). Each crate's edit reruns
  its reports, and `:entering`'s every block's plans and readings, so the next
  MR that edits each names the crate's own in their place, or drops the line.
  The tests that link no report name the deleted modules only as where their
  cases came from.

- **Python's `float` of a str, read twice** (16i-1): pool_program.rs's
  `python_float`, of the temperature in a check's error that no limits cover,
  reads digits, points and a leading minus alone, where the crate `python_float`
  reads all of `float`. On every input that its caller gives, the text that
  limits.py's pattern `-?[\d.]+` finds, the two agree, as `float` refuses what
  the narrower one refuses ("." and "1.2.3"); pool_program takes the crate's
  with the next MR that reruns the pool's reports.

- **The rows' result message serialized at each placing again**
  (`Layout._place_again`, about 2.8 ms a draw on buck_stage, !1266): gone with
  step 8, as the program makes the message itself.

- **The rows' placement of a long row of cells** (`rows/instances.rs`'s
  `side_by_side` and `abutted`), which grows as the square of its cells: each
  placement of a cell beside another clones the shapes of every cell before it
  and holds it to them by `beside_cells`, and where the two abut edge to edge,
  by the cut-array pass and `joins_more` too. Rows of the fixtures' `unit` cell
  abutting on both sides, gf180mcuD, the placement timed in an optimized build,
  the earlier cells' shapes cloned as now and borrowed: 21.7 s and 25.9 s of
  2,500 cells, 125.6 s and 102.0 s of 5,000, 555.0 s and 546.5 s of 10,000, so
  that the clone of `others`, which this entry first named, costs nothing that
  shows, and borrowing was dropped. !1292's re-check's 33, 52 and 87 ms at
  2,500, 5,000 and 10,000 cells were the drawing program's own work to the
  lowering once its names were indexed, apart from the placement. The plan: each
  check of a placement reads only the earlier cells within the rules' reach of
  the cell that it places, which changes no result where every check is bounded
  by the largest space, enclosure and array reach that it reads, and
  `joins_more` by the neighbourhood that its joined metal chains through; both
  to prove before it is changed, the chain the harder.

- **The comment that names the render's old path** (13):
  ledare/view/layout/gds_view_klayout_test.mjs names ledare/layout/render.py,
  which step 13 moved beside it. An edit of it reruns the view's comparison
  test, so the next MR that edits that test names render.py in its place.

- **The comments that name the fill's deleted Python** (10b): fill/
  fill_cells.py's docstring and extracted_marks.py's `OWN_FILL` name fill.py,
  and so do core_extension.rs's `fingerprint`, rows/instances.rs's
  `declares_pairs`, fill/fill_exclusion.py's `over_reserved`, and the comments
  of ledare/layout/cell.proto's and stick/expansion/expansion.proto's
  `top_to_bottom`. An edit of fill_cells.py reruns none of the blocks' actions,
  as none carries it since 11d-2b deleted extraction.py, only its tests; of
  extracted_marks.py, every block's block under test, post-layout block under
  test and symmetry readings; of instances.rs, every block's layout; of
  fill_exclusion.py, every block's block under test and post-layout block under
  test; of core_extension.rs, the Python's extension (`_core`), those and every
  block's electromigration plan and readings and hot carriers' plan too, unless
  the rebuilt extension is the same bytes; and of either proto, every action
  that reads it. So the next MR that edits each names fill.rs in its place.
  (eda.py's docstring, which named fill.py as what ran its KLayout and tech-file
  runners, went with them at 11d-2b, and stick/diagram.py's `mark`, which named
  it too, with diagram.py's Python drawing.)

- **eda.py's ToolError** (11d-2b): eda.py holds the class alone, which the
  fill's, LVS's and the extraction's programs write their tools' failures in by
  its name, `ledare.layout.eda.ToolError`, for signoff/programs.py to raise
  again. A move of the class renames what the three programs write, so it reruns
  them and every block's fill, LVS and extraction; so the next MR that changes
  the three programs anyway moves it, with the crate `eda`'s move into `fill/`
  (step 9), to the module of signoff/programs.py's raising, and the programs'
  constant with it.

- **names.py's `check`** (11d-2b): nothing calls it since the extraction's
  program checks the nets' names in Rust (ledare/circuit/net_names.rs), but
  names_test, diodes_check_test and calibration_test. names.py is in the
  runfiles of 232 executables of the blocks' actions, every block's block under
  test, post-layout block under test, and symmetry and electromigration readings
  tools, and of 177 more, the symmetry, electromigration and hot-carrier
  planners, whose actions an edit of it reruns with the same outputs; so the
  next MR that edits names.py anyway deletes `check`, the helpers that only it
  uses, and names_test's cases of it, which net_names_tests.rs holds, and the
  other two tests' calls.

- **The comments that name the extraction's deleted Python** (11d-2b): the
  docstrings of dummies.py (`names.check`), extracted_marks.py
  (`extraction.extract_parasitics`, `extraction._points`, floating.py),
  extracted.py, ledare/circuit/ external_spice.py and ledare/sim/stress.py; the
  comments of ledare/pdk/pdk.proto, estimate_part.proto and
  ledare/spec/spec_report.proto; and those of the extraction's crate and of
  ledare/circuit's Rust (circuit.rs, floating.rs) that say whose Python each
  part follows, "as extraction.py's `_flat`" and the like. An edit of
  extracted_marks.py or extracted.py reruns every spec check's planning and
  reports; of external_spice.py or stress.py every planner that carries them,
  though not the solver's runs (`LedareSimulate`), whose keys are the requests'
  bytes, the models' and the kernel's (ledare/spec/simulation.bzl's `solved`),
  which a comment's edit leaves the same; of either proto every action that
  reads it; and of the crates' sources every block's extraction, as a comment's
  lines move the program's panic locations. The crates' comments stand as
  provenance, whose Python git keeps; the next MR that edits each Python file or
  proto names the Rust in its place.

- **The fill's copies of gdstk's reading** (11c-1a): layout/fill/fill.rs holds
  its own `gdstk_real`, `gdstk_real_of`, `held_properties`, `held_transform` and
  `DATES`, which `//ledare/layout/gds:gdstk_held` holds for the extraction's
  flattening. An edit of fill.rs reruns every block's fill, its output the same
  bytes; so the next MR that changes the fill takes them from the crate, and
  deletes its copies. Its `gdstk_real_of` differs from the crate's `real_of` at
  a real's edges: it saturates an exponent below 16^-64 to 0, where gdstk
  wrapped it, and wraps one above 16^63 as gdstk did, where the crate refuses
  both. So the switch refuses a magnification or an angle that the fill wrote as
  a corrupt real, which no layout's GDS holds, and its test says so. That MR
  moves the crate `eda` into `fill/` too (step 9), which reruns the fill's,
  LVS's and the extraction's programs.

- **The fixture generators' simulator kernel** (!1406, Sol's review): seven of
  the 22 checks' fixture generators, conformance's and those of diode_bias,
  electromigration, high_voltage_wells, hot_carriers, resistor_currents and
  voltages, carry the solver kernel and ngspice in their runfiles, though none
  simulates: the pool checks' read their readings as recorded, and
  electromigration's and conformance's never simulated. A change of the kernel
  or of ngspice reruns them, their outputs the same bytes. Their models are
  done: the six that carried them read the processes' descriptors, and the
  checks' record_readings and recordings tests, which simulate, carry the models
  themselves.

  The kernel is data of `//ledare/sim:kernel_lib`, and ngspice of the kernel and
  of `//ledare/sim:simulator`, which the generators reach through about 36
  libraries, not `//ledare/spec:spec` alone: `//ledare/signoff:pool_readings`,
  `pool_program`, `pool_measuring` and `pool_simulations`;
  `//ledare/spec:preparation`, `bench` and `conditions`;
  `//ledare/sim:session_cache` and `readback`; the checks' programs
  (`diode_bias_program`, `voltages_program`, ...); electromigration's
  `simulation`; symmetry's `operating_point`; `//ledare:block_spec` and
  `//ledare:requirements`. Moving the kernel and ngspice off them, to the
  targets that run the kernel in their process, changes the runfiles of every
  other target that carries them. A query finds 4,355 binaries and tests that
  depend on `kernel_lib`
  (`bazel query 'kind("py_(binary|test)", rdeps(//..., //ledare/sim:kernel_lib))'`),
  but 1,974 of them reach it only by an edge that puts nothing in their
  runfiles, such as a block's edge to its `<block>_requirements_check`. By
  `cquery` of each one's runfiles, in every configuration that it is built in,
  searched for ledare/sim/solver/kernel and tools/ngspice/ngspice, 2,381 carry
  the kernel and ngspice, 523 tests and 1,858 binaries; none carries one without
  the other. Most are a block's or a fixture's own, one of each kind for each
  block and process: the 272 `_children` tests, the 262 `_block_under_test` and
  212 `_postlayout_block_under_test` binaries, and 217 each of the
  electromigration, hot carriers and symmetry plan tools and the
  electromigration and symmetry readings tools, whose actions run for every
  block; and, besides, the 146 sweeps, the 103 `<block>_requirements_check`, 45
  of the 306 spec tests (`<block>_<pdk>`), 38 `_generated_module_test`, 13 of
  the 14 `_layout_test`, the 5 `record_readings` and 200 others, most of them
  Ledare's own tests in ledare/spec, ledare/signoff and framework_tests. The
  report text tests, the post-layout tests, the matching origins tools and the
  sign-off and qualification tables carry neither. Each carrier that doesn't
  simulate reruns once, its outputs the same bytes, so that nothing after it
  reruns. The carriers that `bazel run` alone runs, which no action runs and a
  gate reruns only where a test runs one, need their side read from their code:
  the sweeps, a few of which a test runs (sweep_buffer_test runs the buffer's,
  as `bazel run` does), and the checks' `record_readings`. The gain: an edit of
  the kernel or of ngspice no longer reruns the targets that don't simulate.
  When: as a train of its own, planned, with each kind's side listed by the
  macro that makes it first; or once the generators' libraries stop importing
  `kernel_lib` of themselves, whichever comes first. *Rejected:* kernel-free
  copies of the libraries on the generators' paths (only the generators would
  rerun, but about 36 twins would have to be kept in step with their originals);
  a build setting that drops the kernel's data, set by a transition on the
  generators alone (as contained, but the generators' whole closure, the
  compiled `_core` extension among it, would be built again in a configuration
  of its own).

- **The comments that name holding.py** (16i-15a): the reports' schemas of the
  voltage, diode bias, hot carrier, poly current and resistor current checks
  (their .proto files), signoff/voltages/voltages_tests.rs and
  signoff/pool_measuring.py name holding.py's `tolerance` and `held`, its test
  or its rule; holding.rs is the rule now. An edit of a schema reruns every
  block's reports of its check, of a crate's tests its programs, and of
  pool_measuring.py every pool check's actions, so the next MR that edits each
  names holding.rs in its place. voltages_reading.py's went with it in 15j.

- **The comments that name the tests' deleted Python** (16i-15h to 15j): the
  checks' programs' Python (signoff/diode_bias/diode_bias_program.py,
  signoff/high_voltage_wells/high_voltage_wells_program.py,
  signoff/hot_carriers/hot_carriers_program.py,
  signoff/matching/matching_program.py, signoff/poly_currents'
  narrow_poly_program.py and poly_currents_program.py, and
  signoff/resistor_currents/preferred_resistor_currents_program.py),
  signoff/electromigration's `__init__.py` and at.py,
  signoff/matching/matching_rules.py and ledare/pdk/pdk.proto name
  signoff/reading.py as the tests' program, which the tests' Rust program
  (signoff/reading_tests) is now. Each is carried by its check's actions, and
  pdk.proto by every action that reads a descriptor, so the next MR that edits
  each names the Rust program in its place. Of 15i's (answers_reading.py,
  catalogue.py and guidelines.py): ledare/pdk/signoff.proto and pdk.proto, read
  by every action that reads a sign-off file or a descriptor;
  signoff/hazards.rs, which the sign-off program links; and signoff/hazards.py
  and its binding, hazards_extension.rs, which 510 tests carry. Of 15j's (the
  `*_reading.py`, electromigration/report.py and pool_reading.py): the same
  programs' Python, and signoff/voltages/voltages_program.py and
  signoff/resistor_currents/resistor_currents_program.py, which name each its
  check's `*_reading.py` as the verdict that the program doesn't contain;
  signoff/electromigration's `__init__.py`, at.py and check.py, and
  signoff/poly_currents/poly_currents.py, which name report.py or
  poly_currents_reading.py as the verdict; matching_rules.py, which names
  matching_reading.py as the copy's other reader; signoff/pool_measuring.py and
  ledare/spec/spec.py, which name pool_reading.py's `opt_out_problem`; and the
  reports' schemas, signoff/voltages/voltages_report.proto and
  signoff/table/signoff_table.proto, which name voltages_reading.py's and
  resistor_currents_reading.py's functions, each carried by its check's or the
  table's actions, or spec.py by every spec's.

- **The reading program's `Report:` line** (16i-15d's review): it prints its
  path by Rust's `Path::display()`, which writes U+FFFD for a byte that isn't
  UTF-8, where Python's stdout, under Bazel's coerced UTF-8 locale and its
  surrogateescape, wrote the byte. The next MR that changes tests_program
  anyway, 15h's deletions likely, writes the path's bytes as they are, so that
  the check tests rerun once.

- **The comments that name `DescriptorTest` as the catalogue's test** (16i-15f's
  catalogue MR): catalogue.rs's crate doc and catalogue.py's docstring name
  tech_test.py's `DescriptorTest` as what holds every PDK to `unanswered`;
  ledare/signoff's `pdk_catalogues_test` does. An edit of catalogue.rs reruns
  the 848 tests that carry it, and of catalogue.py 387, so the next MR that
  edits catalogue.rs names the Rust test, and 15i deletes catalogue.py.

- **The comments that name table.py** (the sign-off table's MR 14): ledare/pdk/
  signoff.proto's (lines 171 and 201) and ledare/spec/holds.proto's (line 8),
  which the next MR that edits either rewrites; ledare/spec/reports.py's, in
  16i-15c; resistor_currents_reading.py's and voltages_reading.py's, deleted
  with them in 15j; ledare/pdk/answers_test.py's, rewritten in 16i-15a.

- **pdk.proto's comment that names ledare/layout/tech.rs** (step 9's move of the
  rules into `model/`): its `current` figures' note names the crate's file at
  the package root. An edit of pdk.proto, the descriptors' format, may change
  the code that buffa generates of its comments and rebuild every crate that
  reads a descriptor, so the next MR that edits pdk.proto names
  ledare/layout/model/tech.rs in its place.

- **The comments that name native_access_test.py in cut_room_tests.rs** (R4):
  the lowering's rules/cut_room_tests.rs, in its crate doc (line 5) and in
  `two_gates_cuts_keep_the_space_from_a_via_drawn_before` (line 699), names
  native_access_test.py as the source of its figures, which R4 deleted; its
  heads are contact_cuts_cases' (draw/lowering_cases/contact_cuts.rs). An edit
  of the file rebuilds the rules' crate, so the next MR that edits
  cut_room_tests.rs names contact_cuts_cases in its place.

- **The comment that names lowered_graphs_test.py** (R5): the lowering's
  values/certificates_tests.rs (line 171), of the reflection that frees an axis,
  names lowered_graphs_test.py, which R5 deleted; its cases are
  lowered_graphs_cases' (draw/lowering_cases/lowered_graphs.rs). An edit of
  certificates_tests.rs reruns the values' crate's test, so the next MR that
  edits it names lowered_graphs_cases in its place.

- **golden.proto's comment that names ledare/layout/golden.py** (12d): its
  header names golden.py at the package root, which is golden/golden.py. An edit
  of golden.proto may change the code that buffa generates of its comments and
  rebuild every crate that reads a Drawing, the drawing program among them, so
  the next MR that edits golden.proto names golden/golden.py.

## What stays Python

Not this proposal's, each a later one: `ledare/spec` (47 files, 6,600 lines),
`ledare/circuit` (11, 3,400), `ledare/pdk` (18, 3,300), `ledare/sim` (11,
2,800), `ledare/schematic` (6, 1,400), `ledare/sweep` (2, 1,300), the files at
`ledare`'s top (17, 1,900), and `tables` and `lint`. The blocks' own tests and
`framework_tests` are outside `ledare`; those that draw in their process run the
Rust program from step 7 on, and are otherwise untouched. The Rust that
reproduces CPython for their sake, as their Python holds `_core`'s values or
wrote Ledare's words, is
[cpython_shaped_helpers.md](cpython_shaped_helpers.md)'s.

Python for good, as it isn't production code or is Python by decision (Decided
1): measurement types, whose API is Python; tests, and the fixtures that write
their shapes directly (Decided 5); and the render, with KLayout's Python module
(Decided 9). What is distributed as binaries is the rest. The sweep, a tool too,
is ledare/sweep's, Python for this proposal, and runs the checks' and judges'
programs. The sign-off table (table.py) moved to Rust by
[signoff_table_in_rust.md](done/signoff_table_in_rust.md) (Decided 18).

Of sign-off's code, what reads the pool stays with ledare/spec and ledare/sim
until their proposal (Decided 16): the benches of the electromigration check,
the hot carriers' channels and the symmetry calibration, their planners (step
16b) and the readings' action (step 16c). So do the answers filled with
estimates, ledare/pdk's (Decided 17), and the DRC package, `drc/`, which runs
the decks through KLayout's Python module and is a package of its own.

The Rust drawing reads from those packages only data: the circuit's package, the
PDK's descriptor and the parameters, as files. It needs in Rust what the Python
read of the circuit (its devices, intents and symmetry), of which the crate
`circuit` holds part.

## Decisions to revise

Each in the step that makes it untrue, by editing the entry:

- layout_library.md, "The layout's geometric core moves to Rust in stages, ...":
  that Python retains the block APIs, GDS writing and the tools' orchestration.
  Done for the drawn and filled layouts' GDS and the fill's and LVS's tools
  (10b, 11a); the extraction's flat.gds, which extraction.py writes with gdstk,
  and its tools at 11d.
- layout_library.md, "A value type's data may be in both languages, ...": its
  mirrored-method provisions as each registry's last mirrored method goes, and
  its value-type contract, the exact hash included, only as those types go
  ([cpython_shaped_helpers.md](cpython_shaped_helpers.md), steps 3 and 5; its
  open question was answered at step 2).
- rows.md, "Blocks write their rows in Python.", at step 1: nothing does. Done:
  "A block writes its rows in its stick diagram or its procedural layout, ...".
- decisions.md, "Python for block code, ..." and "Strict scope, ...", and
  concepts.md's "Layout", at step 1: a block's layout is a diagram or a script,
  never Python, and the purity test admits no layout module. Done.
- blocks.md, "A block's layout code is apart from its other code, ...", at step
  1: `layout_py_srcs`. Done.
- routing.md, "A block's stick diagram is drawn by a chain of build actions,
  ...", at step 7: the drawing step's program. Done at 7b, with the subcells'
  and the procedural layouts' entries that name it.
- layout_library.md's entries on the golden tests, at step 12, where they name
  the Python that hashes and updates: a block's own golden test's program at
  12a, done; golden_update's at 12b, done; the others' at 12c.
- verification.md, "The checks that read the electromigration check's pool,
  ...", as its programs move: at 16c, that they read the readings' file; at 16d,
  that a check's command and the sweep no longer call one Python `measure`, as
  the first report's program swaps; and at 16g, its last reference to pool.py's
  `main`.
- verification.md, "Resistances between terminals come from a sparse
  factorization of the net's network.", at 16a: the trial's crate in place of
  SciPy's `splu`.
- verification.md, "The sign-off checks that read the cell or the circuit are
  one action ...", at 15g, where it names main.py; and "Ledare renders every
  block's and variant's sign-off table, ...", where it names table.py's
  in-process verdicts, by signoff_table_in_rust.md's last MR.
- specs.md, "Sweeps run the block's own spec, through layout." and "A sweep has
  two sign-off columns, ...", at 15g and 16i, where the sweep calls the checks
  and counts the shortfalls in its process.
- pdks_and_tools.md, "A check's figure that the PDK leaves out is filled from
  Ledare's estimate ...", at 14b: the answers are files, scoped to their
  readers.

Step 0c adds an entry to layout_library.md, beside the render's, for the GDS
view: what it shows, that it reads the file alone, and that it isn't the routing
view. Step 0c also records JavaScript in pdks_and_tools.md, with its tools.

Three stand. routing.md's "The lowering is a pure function from data to data, a
program, ...": its caller becomes Rust and still runs the program (Decided 7).
verification.md's "Finished-block checks live in `ledare/signoff`, ...": the
extraction stays in `ledare/layout`, in a directory of its own.
layout_library.md's "Layouts are rendered to PNG by KLayout's view, ...": the
render stays (Decided 9).

## Open questions

1. **Which GDS crate** (Decided 10). Answered by step 0a: `gdsii`, which
   [layout_library.md, "GDS and rendering"](../decisions/layout_library.md#gds-and-rendering)
   records with the rejected candidates ("GDS's records are framed, and its
   reals converted, by the gdsii crate, ..."); the trial's measurements are in
   its MR, !1150.

2. **Sign-off's tolerance and its solver** (Decided 8). Which sparse solver from
   crates.io, chosen by trial as the GDS crate was (Open question 1), on the
   matrices of the electromigration mesh, the symmetry check's resistor networks
   and matching's wiring; Ledare writes none of its own. And how near its
   figures must be to the Python's for the port of a check to be accepted. The
   repo owner sets no figure: the agent that ports a check chooses the tolerance
   that makes sense for it, from the differences that it measures between the
   two on every block, and its MR states the tolerance, the largest difference
   found and why that is rounding and no change of the method. A finding that
   changes, a wire that passes where it failed or the reverse, is never within
   tolerance, however small the figure's move. Step 16a answered the first part:
   faer, simplicial, on one thread, its LU with COLAMD and partial pivoting as
   SuperLU's, which
   [verification.md](../decisions/verification.md#the-symmetry-test) records
   with the rejected candidates ("Resistances between terminals come from a
   sparse factorization of the net's network."), with the tolerance that a port
   starts from: 1e-7 of the largest figure of its kind, about 23 times the
   largest difference that the trial measured against SciPy, or no farther from
   the exact figure than base's, where the network is so ill-conditioned that
   base's own error passes 1e-7.

## Not chosen

- **The page's data as every shape flat.** It is simpler to draw, and may be
  many times the GDS's size where a block's fill repeats its cells.
- **`Layout` written whole beside the Python and switched at the end**, as the
  lowering was. Its logic would be in both languages for the whole port, and
  nothing would compare the paths that only tests reach: the lowering had one
  entry and a recording of every request, where `Layout` has an API that about
  150 files of tests and fixtures call piece by piece.
- **The drawing program in stages behind the extension**, as the rows were. It
  has one caller and a boundary of files already, so a comparison of its outputs
  holds all of it at once.
- **One MR up front that only moves files into the new directories.** It gives
  the tree sooner, but moves Python that the port then deletes, and conflicts
  with every open branch.
- **The extraction moved to `ledare/signoff`.** A standing decision keeps it in
  `ledare/layout`, and nothing here needs it moved.
- **Sign-off left in Python**, reading cells through the extension. It would
  keep 22,100 lines of Python and the extension's whole surface for good, which
  the goal rules out.
- **The drawing program linking the lowering's crate.** It would save a process
  for each lowering, and a build in WebAssembly would need it. It changes what
  the lowering's decision says, for no gain that anyone asked for; to take up
  with WebAssembly.
- **Python layout generators kept for Ledare's fixtures.** `Layout`'s drawing
  API would be ported for tests alone, and a Python `Layout` would outlive the
  port.
- **Sign-off's figures held to SciPy's bits.** It would need SciPy's
  factorization reproduced in Rust, order of operations and all, which isn't
  feasible.
- **The render drawn in Rust,** by `gds_view` or a program of its own, with
  tiny-skia. It would take Python out of the render, a tool that no build runs
  unasked, at the cost of drawing KLayout's stipples and line styles again and
  of a second drawing to hold to the page's script.
- **Each sign-off check written whole beside the Python as a program and
  compared on every block,** as the lowering was. The blocks' reports reach
  little of what the checks' tests hold, the conformance suite's layouts that
  break each hazard among them, which reach no block.
- **The sign-off checks' crates in `_core`, or in one extension for all of
  sign-off.** In `_core`, every check's edit would rerun every drawing; in one
  extension, every sign-off program and test, and a judge would load measuring
  crates.
- **One filled catalogue of answers for every check.** It would carry an
  estimate's decline or override to readers that don't read it today, and an
  edit of one check's estimate would rerun every check.
- **The pool's planning ported with sign-off.** The lowering, the raw plots and
  the plan's identity are ledare/spec's and ledare/sim's, another proposal's;
  sign-off's checks need only the figures that the pool gives.
- **check_estimates.py ported into sign-off.** ledare/pdk's reflection over its
  messages would be in two languages.
- **The checks' and judges' Python bindings kept for the sweep.** An extension's
  surface would be kept for a tool, and the sweep's in-process calls would hold
  every check to its Python API.
- **The sign-off table kept in Python, running the judges' programs as
  processes** (Decided 18 until 2026-11-26). The repo owner wants its lines as
  protobuf, for a sign-off view; a Rust table links the crates and needs no mode
  of the programs ([signoff_table_in_rust.md](done/signoff_table_in_rust.md)).
- **One MR for each check of the sign-off report.** Each reruns every block's
  report and test, and the trains are bound by throughput; an MR of a few small
  checks costs one train.
- **A fixture's shapes as a `Library` in textproto, or in a text of their own.**
  Python of the tests' own is no production code and says the same more
  concisely.
- **The GDS view as a proposal of its own.** It is wanted soon and stands on the
  same GDS library, whose crate this proposal chooses and whose reading the
  extraction's port needs too: apart, the two would have to agree on it from
  separate plans.
- **The GDS view and the routing view as one page.** They show different things
  to different ends: the file that goes to the foundry, in the look that a
  designer knows, and what a stick diagram's IR means, whose showing has still
  to be designed. A block that supplies its layout as a GDS has the first and
  not the second.
- **An SVG or a PDF from KLayout.** KLayout's view writes images of pixels
  alone; vectors come from a plugin of a third party's for its GUI, which the
  KLayout that Ledare builds, a batch program without the view, can't load.
- **A page that shows an image and enlarges it.** Its pixels grow with the zoom,
  which is what the view is for avoiding.
- **JavaScript's tools without Node.** Biome formats and lints as one binary,
  fetched by its hash and wired by a little Starlark of Ledare's own; Oxlint
  lints as one too, through a newer rules_lint, whose aspect loads rules_js's
  Starlark all the same. Neither runs a test, and a script that no test runs was
  judged worse than Node in the build; with Node there, rules_lint's own tools
  need no Starlark of Ledare's.
- **The page as inline SVG.** It needs less script, and hides a layer by a
  style, but its stipples grow with the zoom unless the script sets each
  pattern's scale again, and it slows on many shapes.
- **The script's tests in a browser without a display.** It is the page as a
  reader sees it, and the heaviest to bring: a browser of some hundred megabytes
  that the build fetches and must run in its sandbox. For when something escapes
  the canvases that stand in for it.
- **GDS read and written by code of Ledare's own.** What Ledare writes of the
  format is small, but its subtleties, the reals' encoding, the records' lengths
  and padding, the polygons past one record, are where a writer of one's own
  goes wrong late, in a tool that reads the file otherwise than the one tested.
