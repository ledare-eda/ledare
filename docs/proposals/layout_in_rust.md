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
    file. It is not the routing view ([routing_view.md](routing_view.md)), which
    shows what a stick diagram and its IR mean and is another design. It writes
    a whole page or, asked, a fragment that another page embeds.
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
`names`, `indexing`, `passive_shapes`, `taps/taps` and `child_cells`, about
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
LVS's netlist, the circuit, the GDS, the choices). Steps 6 to 8 move it so.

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
- For sign-off, a check that computes in integers writes the same report for
  every block. A check that solves in floating point writes the same findings,
  and each figure within a tolerance that the check's MR states with what it
  measured (Decided 8; [Open questions](#open-questions), 2). The tables are
  rendered before and after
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
                cells as data, the rules (tech), spacing, the index, a cell
                as GDS
  devices/      transistors, passives, contacts and vias; fingers, dummies,
                the passives' shapes, turned passives
  statements/   the statements, their checks and their messages; the choices
  rows/         the rows' placement; the tap distance; intervening rows
  subcells/     a subcell's part (part.proto), the cuts' rules, the flatten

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
  draw/         `Layout` and the drawing program, for diagrams and scripts
  fill/
  extraction/   the extraction, its rules and marks, parasitics, floating
                metal, net names, the tools' runners
  golden/       the golden hashes and their update tool
  view/         what people and agents look at: the GDS view, the render, the
                profile

  compat/       the helpers that reproduce Python (its floats, its formatting)
                and the check of mirrored value types; emptied as Python goes
```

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
   of tests, and the fixture packages under `ledare/tests` stay.
5. **A crate stays one file with its tests beside it,** as today. Only the
   directories change.

### Where today's files go

Each file's home is confirmed when it is ported; this is the proposal's reading
of each module's docstring.

| Directory | From the root, unless said |
| -- | -- |
| `gds/` | new: nothing of today's moves here |
| `model/` | geometry, cell (with cell.proto), child_cells, tech, spacing, indexing, errors, abutment, gds |
| `devices/` | its own files; fingers, dummies, reported_dummies, passive_shapes, turned |
| `statements/` | statements (with statements.proto), state, statements_messages, choices |
| `rows/` | its own files; `taps/`, intervening_rows |
| `subcells/` | `cuts/`; part.proto, from `stick/frontend`; subcells |
| `routing/graph/` | graph, graph_messages, orders, transforms, straight_runs, assistance, from `routing/` |
| `finish/` | connectivity, pinning, techniques, latchup, relaxed_rules, joined, end_pads, cornered, margins, cut_connections, placed_gates; fill_exclusion, from `fill/` |
| `draw/` | layout, layout_state, generate, references, native_ports; diagram, stick_layout and diagram_choices, from `stick/`; script_layout, from `procedural/`; lowered, from `routing/` |
| `extraction/` | extraction, extract, extracted, extracted_marks, extraction_rules (with its proto), parasitics, floating, verified, eda, names |
| `golden/` | golden (with golden.proto), golden_update, block_golden, cornered_answers, cornered_update, corner_cases |
| `view/` | new: the GDS view and the layer properties' reader; render, profile, places; inspection, from `routing/` |
| `compat/` | python_float, python_format, python_printable, mirrored, core_extension, rust_sources.bzl |

Moving part.proto to `subcells/` removes the cycle between `rows` and Stick's
front end, and moving the drivers to `draw/` the one between `stick` and
`procedural`.

**The lowering's directories**, a first cut from its crates' dependency graph,
to settle when its move is taken:

| Directory | Crates |
| -- | -- |
| `values/` | exact, shapes, routing_ir, work, conflicts, certificates, results, request, lowered_rows, placing, failures, messages |
| `solve/` | cpsat, metric, differences, constraints, traces |
| `rules/` | spacings, widths, raster, cut_room, cuts, via_choices, array_rule |
| `passes/` | graph_order, graph_rows, graph_footprints, open_orders, keep_off, least_gaps, row_places, sides, via_rows, proofs, reading |
| `program/` | realization, assembly, passes, the binaries |

### What the moves cost

About 2,500 mentions of `ledare/layout` paths in code, BUILD files and comments
need checking, about 1,200 of them outside the directory, and a few hundred in
the docs. Moving a piece when it is ported spreads that over the port's MRs.
What is Rust already and well placed stays: `rows`, Stick's three packages,
`procedural` and `fill`. What is Rust already and moves without a port is the 16
crates of the root, `cuts`, `taps` and the lowering's crates, each a move alone
in an MR that changes no code (step 9).

## The GDS view

A program, `gds_view`, in `view/`, that reads a GDS file and writes one HTML
page that shows it. It reads the file through `gds/` and nothing of Ledare's
cells, so it shows any GDS: a block's drawn or filled layout, a PDK's cell, or a
layout that Ledare didn't draw.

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
   extension's iterators on the crate `cell_flat`; children's cells; a cell as
   GDS, on `gds/` (step 0b), done: the crate `cell_gds` writes the cells'
   message, its relaxed strips' unions the crate `outlines`', and only the cells
   drawn elsewhere still gdstk's.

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
   and the n-wells' outline, in the crate `fingers`, still at the package's
   root, where its recognition already was; intervening rows, the crate
   `intervening_rows`; of the techniques' checks, the rows' dummies, butted taps
   and marks, the crate `techniques` in `finish/`.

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
   call. MRs: the state and `state`; the snapshot, `apply` and the transaction;
   `finish`.

6. **The drawing program,** in `draw/`: a Rust binary that does what
   `stick_layout draw` does, for a diagram and for a script, a block and a
   subcell, on step 5's value. It calls the rows' crate directly, and runs the
   lowering's program as lowered.py does, a request written and its result read
   (Decided 7). It writes the same files, and a failure in the diagram's names,
   as diagram.py's `located` gives it. Written beside the Python; no caller yet.

7. **Compare, then swap.** A target per block, tagged manual, that the build
   rule makes, draws with both programs and compares every output. Run over
   `//blocks/...`, `//ledare/...` and `//framework_tests/...` until all agree.
   Then layout.bzl's drawing action, the sweep, and the tools and tests that
   draw in their process (`DiagramLayout`) run the Rust program. Three MRs, as
   the lowering's swap was: the comparison; the build's action; the callers in
   process.

8. **Delete** the Python drivers (diagram.py's drawing, stick_layout.py,
   script_layout.py, lowered.py), the conversions that only they called, and the
   comparison. Tests that drew through them move as "Tests" above says.

9. **Move what is Rust already** and not yet in its directory: the root's
   crates, `cuts`, `taps`, part.proto, and the lowering's crates into their
   directories. One MR per directory, each a move alone. It can run beside any
   step above that doesn't touch the same directory.

### Part B: the rest of `ledare/layout`

Detailed into its MRs once Part A's step 7 is in. In order:

10. **The fill,** which writes GDS, through `gds/`, and reads the block's
    exclusions.
11. **The extraction,** which reads the filled GDS through `gds/` and takes its
    booleans of polygons from the crate `geometry`, with its marks, parasitics
    and floating metal, and the runners of the tools, in `extraction/`. Gate:
    the extracted netlist of every block is the same text, as extraction already
    writes the same netlist in every run.
12. **The goldens and their update tool,** in `golden/`, once nothing in Python
    draws.
13. **The profile,** in `view/`, and the render moved there as it is: render.py,
    KLayout's view and `<block>_<pdk>_render` stay (Decided 9), with the PNG
    that agents read and an MR description shows, where a page can't go.

### Part C: sign-off

Detailed into its MRs once step 2 is in, as the checks read the cell model. Each
check stays a package of its own in `ledare/signoff` (verification.md,
"Finished-block checks live in `ledare/signoff`, ..."), and becomes a Rust
program that reads the cells and writes the report that its Python wrote.

14. **The shared code**: the report and its messages, the pool's reading, the
    catalogue and the table.
15. **The checks that read the drawn cell alone**, a check for each MR, smallest
    first: the tap distance and contacts, the butted taps, the contact coverage,
    the redundant and matched cuts, the guard rings, the source's taps, the
    U-shaped diffusion, the well bias, the device sizes, the MOS capacitors, the
    routing over resistors, and the geometric part of matching.
16. **The checks that read simulations**: the electromigration test and those
    that follow it, symmetry, the voltages, and matching's wiring. They wait for
    a way to declare and read simulations from Rust, which is the runner's crate
    in `ledare/spec`, and for a sparse solver from a crate, whose figures are
    held within a tolerance (Decided 8; [Open questions](#open-questions), 2).
    Which checks are in 15 and which in 16 is settled when Part C is detailed.

### Part D: closing

17. **The last Python `Layout`.** The tests that still draw through it move, as
    "Tests" says, and the binding, layout.py and the extension's functions that
    only they called are deleted (Decided 6).
18. **The decisions and the guides**
    ([Decisions to revise](#decisions-to-revise)), and this proposal to
    `proposals/done`.
19. **`compat/` emptied**: the mirrored value types' check, and each helper that
    reproduces Python once no Python value crosses.

## What stays Python

Not this proposal's, each a later one: `ledare/spec` (47 files, 6,600 lines),
`ledare/circuit` (11, 3,400), `ledare/pdk` (18, 3,300), `ledare/sim` (11,
2,800), `ledare/schematic` (6, 1,400), `ledare/sweep` (2, 1,300), the files at
`ledare`'s top (17, 1,900), and `tables` and `lint`. The blocks' own tests and
`framework_tests` are outside `ledare`; those that draw in their process run the
Rust program from step 7 on, and are otherwise untouched.

Python for good, as it isn't production code or is Python by decision (Decided
1): measurement types, whose API is Python; tests, and the fixtures that write
their shapes directly (Decided 5); and the render, with KLayout's Python module
(Decided 9). What is distributed as binaries is the rest.

The Rust drawing reads from those packages only data: the circuit's package, the
PDK's descriptor and the parameters, as files. It needs in Rust what the Python
read of the circuit (its devices, intents and symmetry), of which the crate
`circuit` holds part.

## Decisions to revise

Each in the step that makes it untrue, by editing the entry:

- layout_library.md, "The layout's geometric core moves to Rust in stages, ...":
  that Python retains the block APIs, GDS writing and the tools' orchestration.
- layout_library.md, "A value type's data may be in both languages, ...": the
  entry itself at step 19 (its open question was answered at step 2).
- rows.md, "Blocks write their rows in Python.", at step 1: nothing does. Done:
  "A block writes its rows in its stick diagram or its procedural layout, ...".
- decisions.md, "Python for block code, ..." and "Strict scope, ...", and
  concepts.md's "Layout", at step 1: a block's layout is a diagram or a script,
  never Python, and the purity test admits no layout module. Done.
- blocks.md, "A block's layout code is apart from its other code, ...", at step
  1: `layout_py_srcs`. Done.
- routing.md, "A block's stick diagram is drawn by a chain of build actions,
  ...", at step 7: the drawing step's program.
- layout_library.md's entries on the golden tests, at step 12, where they name
  the Python that hashes and updates.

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
   electromigration mesh's matrices; Ledare writes none of its own. And how near
   its figures must be to the Python's for the port of a check to be accepted.
   The repo owner sets no figure: the agent that ports a check chooses the
   tolerance that makes sense for it, from the differences that it measures
   between the two on every block, and its MR states the tolerance, the largest
   difference found and why that is rounding and no change of the method. A
   finding that changes, a wire that passes where it failed or the reverse, is
   never within tolerance, however small the figure's move.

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
