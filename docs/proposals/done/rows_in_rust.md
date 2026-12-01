<!--
SPDX-FileCopyrightText: Lumiary AB
SPDX-License-Identifier: Apache-2.0
-->

# Proposal: the rows' placement in Rust

Status: done, steps 1 to 14 ([Steps](#steps)). The rows' placement is the Rust
crate `rows`'s, with all that it reads, behind two PyO3 extensions, and `Layout`
places through one call on messages, `place(PlaceRequest) -> PlaceResult`; the
Stick front end reads a row's pattern and checks a declaration with the same
crate. No layout moved. The decisions are in
[decisions/rows.md](../../internal/decisions/rows.md) ("The rows' placement is a
package of its own, ..." lists the crates and the extensions),
[decisions/layout_library.md](../../internal/decisions/layout_library.md) (the
port's state, and "A value type's data may be in both languages, ...") and
decisions/pdks_and_tools.md (the extensions' build). The rest of the core moves
later ([Open questions](#open-questions)); the lowering moved as
[lowering_in_rust.md](lowering_in_rust.md) records.

Built, MR by MR:

- **Step 1, this proposal** (commit e885ef6a0).
- **Step 2, PyO3 in the build** (commit 3a0bd6b72): rules_rust_pyo3,
  `pyo3_module`, the two extensions, `_core` and `_placement`, with their stubs;
  Clippy on their own Rust followed (commit 45dab1cb5).
- **Step 3, buffa for protos that import others** (commit db1a5e812).
- **Step 4, exact arithmetic** (commit c6df4884b).
- **Step 5, the rules** (commit 8b2f4900b): the crates `tech` and `figures`.
- **Step 6, the spacing and geometry's algorithms** (commit cfcf8d866): the
  crates `spacing`, `geometry` and `joined`.
- **Steps 7 and 8, the devices' drawing and the tap distance** (commit
  fddc54d0e): the crates `devices` and `taps`, and the registry of value types'
  copies.
- **Steps 9 and 10, the declarations, the rows' checks, the mirroring and the
  planning** (commit 38b188ab7), in the crate `rows`.
- **Step 11, building, stacking, rings and the rows' taps** (commit 5699fbadf).
- **Step 12, the assembly and `rows:placed`** (commit 9fcce141f): the crate
  `placed` behind `_core`, the three messages, `place`, and `Layout` placing
  through it.
- **Steps 13 and 14, the placement's inputs beside it, and the decisions and the
  guides** (commit 9fcce141f): rows/inputs.py.

What changed from the plan:

- **Bundled MRs.** Steps 7 and 8, and 9 and 10, were one MR each, and 12 to 14
  one.
- **The value-type registry.** A value type's method copied into Rust is listed
  in its extension's `mirrored!` (the crate `mirrored`) and held to Python's by
  mirrored_test, which reads every Rust source that the extensions build from
  (`rust_sources`), and fails on a method of a marked type that isn't listed
  (layout_library.md, "A value type's data may be in both languages, ..."). Both
  extensions list their own: `_core` its crates', and `_placement` the rows'
  crate's, which `_core` doesn't link.
- **The circuit as a `Module`.** The request holds the layout's module, not a
  `Package`: the placement reads one module's devices.
- **`NativeRows` holds Python's values**, read from `Placed` whole, not a lazy
  view of it: the lowering, the checks and the tests read and replace its
  fields.
- **The extension writes the request** from the declarations as Python gave them
  (`Requests`), as it reads them for their checks, not Python field by field.
- **`place` checks a request's declarations** as Python's constructors check
  them, with their words, as a request may come from a writer other than
  Python's, such as the Stick front end.
- **`rows:placed`'s logic is a crate of its own, `placed`,** which `_core`
  links, as the lowering's Python records may import `_core` but not
  `_placement`, and the rows' crate links too; with it a pin's landing window
  (`vertical_window`).
- **CPython's set order and words.** Where Python's placement iterated a set of
  ints, the crate takes CPython's set order (`text::set_order`), and it writes a
  str as Python's repr does, by tables of the hermetic interpreter's Unicode,
  both held to the interpreter by placement_extension_test (decisions/rows.md,
  "The placement computes as another language can, ...").
- **Overflow checks.** The devices', the rows' and `placed`'s crates are built
  with them: arithmetic past 64 bits panics rather than wraps.
- **The stages' rules are `_placement`'s own,** made from the descriptor and
  kept by the `Tech`'s `_core`, as no Rust value crosses between the extensions.
- **The placement's inputs are a module of their own,** rows/inputs.py, in a
  target of its own (`rows:inputs`), so that the placement's other users don't
  carry the statements and the circuit's symmetry.

The rows' placement (`//ledare/layout/rows:placement`,
[decisions/rows.md](../../internal/decisions/rows.md)) moves to Rust, with
everything that it reads and that other Python reads too: the rules, the
spacing, the devices' drawing, the tap distance, and the rows' gaps and facing.
Each moves behind an in-process Python extension, and its Python module becomes
a wrapper that calls it, with its functions and types as they are, so that no
logic is written twice and Python's tests test the Rust. This begins the port of
the layout's geometric core that
[decisions/layout_library.md](../../internal/decisions/layout_library.md)
decides ("The layout's geometric core moves to Rust in stages, from the rows'
placement, ..."), which this proposal's first step edits. No layout moves.

## Why

- **Stick needs the placed rows in Rust.** A stick diagram's lowering builds the
  graph on the rows as placed ([stick_blocks.md](stick_blocks.md), "On the rows
  as placed"), and the stick view draws each row's plan
  ([routing_view.md](routing_view.md#full-ir--lowering-coverage-v1-target)).
  With the placement in Rust, the front end goes from a diagram to its
  declarations, its placed rows and its graph in one program, and an editor can
  later run the same code in a browser.
- **One implementation of each rule.** The placement shares its rules, its
  spacing, its tap distance and its rows' gaps with the lowering, sign-off and
  `Layout`, which call them often and in small pieces. An extension in the
  process lets them all call the one implementation; a second one in Rust would
  drift from Python's, which no test of a sample of inputs rules out.
- **The placement is already a function of values.** `native.place` and
  `native.place_frames` take values and return a frozen value, and the rows'
  problems are plain data "that checks in another language could return too"
  (decisions/rows.md, "Native placement's problems are plain data, ...").

Speed isn't the reason: the lowering's solve costs a layout's time.

## What moves, and who calls it

Each piece moves to Rust once, and every Python caller calls it there:

| Piece | Python today | Its other callers |
| -- | -- | -- |
| The rules (`Tech`) | tech.py, and what of ledare/pdk/pdk.py and figures.py it reads | `Layout`, the lowering, `finish` and the checks |
| The spacing | spacing.py | the lowering's proofs, orders and sides; abutment.py; `Layout` |
| Geometry's algorithms over many rectangles | geometry.py's `encloses`, `union_area`, `covered`, `within`, `regions`, `Region`, `joined` | the devices' drawing, the tap distance and the rows; the lowering, connectivity, extraction, the fill, latchup.py and the checks |
| The devices' drawing | primitives.py, mos.py, passives.py | the lowering's vias' pads (the crates `devices` and `graph_footprints`); `Layout`'s resistors, capacitors, capacitor units, diodes and substrate taps (`mos.tap_row`); techniques.py's and sign-off's fixtures' `mos.dimensions`; sign-off's `source_taps`, which draws rows and taps again (`mos.tap_row`, `mos.Row`, `mos.Group`) |
| The tap distance | rows/taps/taps.py | sign-off's tap distance, tap contacts, `source_taps` and its main; latchup.py's `near_taps`, in `finish` |
| The rows' gaps, reaches, steps and facing (`rows:placed`) | placed.py, facing.py | the lowering, which moves the rows in its solve (the crates `row_places` and `rows`) |
| The declarations' checks and the rows' patterns | rows/declarations.py, and the constructors in rows/native.py | the declarations' API (`row`, `tap`, `ring`, `frame`, `resistors`, `capacitors`); the Stick crate, which parses patterns itself today (stick/resolve.rs) |
| The placement's stages | rows/checking, mirroring, planning, building, stacking, rings, taps and native, and native_ports.py's `vertical_window`, a pin's landing window | `Layout.place_rows`, `place_frames` and their re-placing; `source_taps` (`building.build_mos`, `shifted`, `turned`, `planning.MosRow`, `rings.Columns`, `stacking.least_gap`); latchup.py, which reads the rows' declarations; fingers_test.py (`planning.plan`) |

So the tap distance stays the module that both the rows and the sign-off check
use (decisions/rows.md, "A row's taps hold it within its devices' tap distance
by the module that the sign-off check holds a finished cell to: ..."), and the
Stick crate reads a row's pattern and checks a declaration with the rows' crate,
not its own code.

What stays in Python, written once:

- `Layout`, connectivity and the checks: the later parts of layout_library.md's
  port. The lowering moved in [lowering_in_rust.md](lowering_in_rust.md).
- The value types, `Rect`, `Transform`, `Shape` and `Pin`, which the extension
  takes and returns as Python's values. Their data is in Rust as well, as the
  Rust's own structs. A method of theirs that the Rust needs (`width`, `union`,
  `overlaps`, `distance`, ...) is copied there only as a method of the Rust's
  type, with a test that holds the copy to Python's; the build fails on a method
  of such a type that isn't listed with the test's cases, and review on logic
  written outside them (layout_library.md, "A value type's data may be in both
  languages, ..."); geometry's algorithms over many rectangles move as the table
  says.
- The rows' pairs' check (`Layout._check_pairs`), which compares the rows'
  mirror images, from the Rust mirroring, with the schematic's symmetry. That
  symmetry is the circuit's (`circuit.symmetry`'s `partial` and `complete`),
  which the circuit's validation, its canonical form and sign-off read too, so
  the check stays beside it, where the request is built. A stick diagram's
  checks read the schematic's images as data that the build writes from
  `symmetry.partial` (`<name>_<pdk>_net_images.binpb`), as they do today.
- The declarations' types, whose constructors call the Rust checks and parser,
  so that an error still stands at the call that wrote the row
  (decisions/rows.md, "A row's declaration records the line of code that made
  it").
- `DeclarationError`, which renders the placement's problems.

## The extension

- **PyO3**, by rules_rust_pyo3 (`pyo3_extension`), at the version of rules_rust
  that the repository pins (0.73.0, PyO3 0.29), built for the hermetic
  interpreter, with type stubs for ty.
- **Split as the Bazel targets are kept apart.** The lowering's Python records
  and conversions may read `rows:placed` but not the placement, so the rules,
  the spacing, the devices' drawing, the tap distance and `rows:placed` are in
  one extension, and the placement's stages in another, which links the first's
  crates. Rust values never cross from one extension to the other: they exchange
  Python's values or messages.
- **Calls stay small where Python's are today:** a rule of `Tech`, a space, a
  row drawn. Python's `Tech` keeps its own caches where a call into the
  extension costs more than it did, as the step that moves it measures.
- **The placement's entry is one function on messages,**
  `place(PlaceRequest) -> PlaceResult`, through the extension, which the Stick
  front end calls in Rust as it is (below).
- The extension is framework code, as `Layout` is: deterministic, with no I/O. A
  layout's action depends on it as on the Python sources that it replaces.

## Stage by stage, in production

Each step moves one piece and turns its Python into calls, in one MR: the module
keeps its public functions and types for its callers, and the tests that call
them, most of the rows' 6,500 lines, test the Rust. Where a moved stage meets
one not yet moved, the stage's values are converted at the extension, whole: a
built row's terminals, top and bottom, active region, kind, rail, rows of
contacts, fingers, dummies and butted taps as well as its shapes, a passive
drawing's terminals, clearance and turning, the stacking's offsets. The
conversion goes when the next stage moves. So no logic is in both languages at
any time, and every layout golden checks each step.

A test that calls or patches a private function of a module that moves (rows/
taps_test.py patches `native.check_distances` and calls `taps._steps`;
fingers_test.py calls `planning.directions` and `planning._added`) moves beside
the Rust, as a Rust test, in the step that moves the module, or calls its public
functions instead.

The pieces move bottom up, each after what it reads: the rules first, as every
other piece reads them.

## The messages

The placement's entry, and what the Stick front end and the lowering's step 11
share, are three messages, each in the package that owns it:

- **The declarations** (`rows/declarations.proto`, `:placement`'s): the frames,
  left to right, each with its rows from the top down and its gaps; the gaps
  between the frames and the alignment. A row is one of:

  - transistors: name, pattern, sd, dummies, butted, source;
  - taps: name, net, rail width, contact rows, width, ring, around, source;
  - resistors: name, pattern, flipped;
  - a capacitor: name, the capacitor, the side of its contacts.

  A gap is `auto`, `at_least` a length, or pinned at a length. `source` is the
  place that wrote the row: today's "ota_layout.py:31", or a stick diagram's.
  The rows' crate parses a pattern, for Python's API and the Stick crate alike.

- **The lowering's rows** (`rows/placed.proto`, in a proto target of its own
  beside `:placed`, which depends on no placement code): what
  routing/lowering/rows.py's `Rows` holds, its `Row`, `Frame`, `Contact` and
  `Object` (MR 10.5's record: its rectangle, layers, spaces, row, role and net);
  the shapes that the rows draw, and the owners and edges of those by their
  index; the pins, each with a shape of its own, as a pin's landing window is
  narrowed from the metal it lands on and need be no drawn shape
  (native_ports.py's `vertical_window`); the anchors; the reaches, steps, least
  gaps, stated gaps, and the frames' gaps and alignment. The lowering's step 11
  (lowering.proto) imports it rather than define the rows again. It holds
  nothing that only the caller needs, as the lowering's input doesn't
  (decisions/routing.md, "The lowering is a pure function from data to data,
  ...").

- **The request and the result** (`rows/placement.proto`):

  ```
  PlaceRequest {
    ledare.Pdk rules;             // the PDK's descriptor, as the lowering's request holds it
    repeated string least_rows;   // the layout's own option, from least_spaces("poly"/"diff")
    Declarations declarations;
    ledare.Package circuit;       // the devices, by name
    repeated string matched;      // as Layout._matched gives them today
    repeated Group current;       // as Layout._current
    repeated string single;       // as Layout._single_nets
    map<string, int64> rail_widths; // the legacy rail heights, by tap row, as place_rows takes them
    Gaps again;                   // where placing again: the gaps found, between each frame's
                                  // rows and between the frames, beside the declarations' own
  }
  PlaceResult { oneof { Placed placed; Problems problems; } }
  Placed {
    ledare.rows.Rows rows;        // the lowering's view
    // and what only the caller reads: each row's active region, its nets, its
    // tap distance and its plan; the rings; the fingers, strips and plates that
    // each device drew; the dummies; the description
  }
  Problems { repeated Problem problems; }  // each with its row's path and source
  ```

  The rules are the typed `ledare.Pdk`, not its bytes, so that a request reads
  as text and its decoding is checked; the request holds everything that the
  result depends on. Placing again sends the same declarations, with their
  stated gaps, and the gaps that a lowering found in `again`, as `_Again` holds
  them apart today (`stated`, `at`, `apart`).

`Layout` gathers the request (the circuit, the intents, the statements), calls
`place`, draws the result's shapes in the cell, and reads the result through
`NativeRows`, which becomes a view of `Placed` that keeps the declarations that
it was given, as `_Again` and latchup.py read them. A row is found by its name,
not by the object that declared it (`NativeRows.row`).

## Exactness

- **No layout moves.** A step whose Rust draws otherwise fails the goldens and
  stops, and its MR says why; no golden is updated to let a port pass.

- **Arithmetic that both languages compute alike, first in Python.** In an MR of
  its own that moves no golden, before the port:

  - lengths and their comparisons in integers where they are whole nm:
    `ceil(sqrt(...))` in native.py becomes `math.isqrt` with a correction, a
    float division a floor or ceiling division, `Fraction` in planning.py a pair
    of integers ordered as the fraction is, with its ties as they are;
  - the tap distance, whose paths are sums of lengths that are no whole nm,
    stays in floats, computed with IEEE operations that round correctly (+, −,
    ×, ÷, √) in an order that the code states: `np.hypot` (libm's) becomes the
    square root of the sum of the squares, no reduction is left to NumPy's order
    of summation, and a selection that NumPy makes without an order of its ties
    (`np.argpartition` in `_paired`) becomes a sort by value, then index. The
    distances it returns and where it found them, and the whole nm that the rows
    take of them (`floor`, rows/taps.py's `_left`), follow from those.

  The port computes each as that form does. If a form moves a golden, the step
  stops.

- **Order.** The port keeps Python's order wherever it shows: a dict's order of
  insertion, the tuples that planning's search compares, sorted iterations.

- **Messages.** The problems and errors that tests pin keep their words.

## Steps

Each step is an MR, or a few, and moves no layout.

01. **This proposal,** and layout_library.md's entry edited to say that the core
    moves in stages, from the rows' placement, behind the extension.
02. **PyO3 in the build:** rules_rust_pyo3, the two extensions with a first
    function each, their stubs, and a test from Python.
03. **buffa for protos that import others.** `buffa_rust_library` builds a crate
    that refers to the crates of the `proto_library`s that it imports
    (`pdk.proto` imports `units.proto`, `cell.proto` `circuit.proto` and
    `parameters.proto`), and no longer refuses an import. Done when `ledare.Pdk`
    and `ledare.Package` read in Rust.
04. **Exact arithmetic,** as above.
05. **The rules.** `Tech` in Rust, from `ledare.Pdk`; Python's `Tech` calls it.
    Done when every golden is unchanged, and the MR gives a layout's and the
    lowering's time before and after.
06. **The spacing and geometry's algorithms.**
07. **The devices' drawing,** in `ledare/layout/devices/`: primitives.py, mos.py
    and passives.py move there, and the Rust crate `devices` stands beside them;
    every drawing that `Layout` and sign-off ask of them calls it.
08. **The tap distance,** the crate `taps` beside rows/taps/taps.py.
09. **The declarations' checks and patterns, the rows' checks and the
    mirroring,** in the crate `rows`. The Stick crate reads patterns and checks
    declarations with it, and its own parsing goes.
10. **The planning.**
11. **Building, stacking, rings and the rows' taps.**
12. **The assembly and `rows:placed`:** one frame and frames side by side,
    passive rows, the rows' metal, objects and bounds, the pins' windows
    (`vertical_window`), the least gaps, reaches, steps, edges and facing, and
    placing again at given gaps; the three messages and `place`; `NativeRows` a
    view of `Placed`.
13. **The placement's inputs beside it,** after MR 10.4: `_matched`, `_current`,
    `_single_nets`, `least_rows` and `_check_pairs` move from layout.py into the
    rows package's Python, which builds the request from the declarations, the
    circuit, the statements and the rules, and checks the rows' pairs against
    the schematic's symmetry there.
14. **The decisions and the guides.** decisions/rows.md's "The rows' placement
    is a package of its own, with a module per stage" says the crates and the
    extension; layout_library.md's entry the port's state;
    decisions/pdks_and_tools.md the extension's build; routing.md's account of
    the rows where it names their modules. The proposal moves to `done/`.

Steps 2 to 4 don't depend on each other. Step 5 comes after 2 and 3, and the
rest in order, each after the one before it, but 8, which needs only 6; 13 after
MR 10.4. (MR 10.5, which 12 waited for, has merged.)

## Open questions

- **The rest of the core:** connectivity, and `Layout`'s wiring and spacing,
  which layout_library.md lists. Each moves later, behind the same extension.
  The lowering moved whole, as a program on messages; its Python and the
  comparison that held the two alike were deleted
  ([lowering_in_rust.md](lowering_in_rust.md)).
- **The value types in Rust for Python:** see
  [layout_library.md](../../internal/decisions/layout_library.md#the-layout-library),
  "A value type's data may be in both languages, ...", for the open question.

## Not chosen

- **A program on messages, run as a subprocess.** It suits the placement, which
  runs a few times in a layout, but the rules, the spacing, the tap distance and
  the rows' gaps are called often and in small pieces, so they would stay in
  Python too, twice (layout_library.md rejects a subprocess for a fine-grained
  API).
- **The pieces that others share kept in both languages, with tests that compare
  them.** The tests would compare a sample of inputs, and a change to one would
  still have to be made to the other.
- **The stages ported beside Python, held to a recorded corpus, and switched at
  the end.** Each stage would be in both languages until the switch, and a
  change to its Python would have to change its Rust too; in production, stage
  by stage, it is in one.
- **One message for the placement and the lowering.** The lowering's input holds
  nothing that only the caller reads; `Placed` holds the lowering's rows and
  adds the caller's.
- **The descriptor as bytes, or named and read from the runfiles.** The first
  hides the rules from a request's text and its checks; the second makes the
  result depend on a file outside the request.
- **The declarations' checks made only when the rows are placed.** An error
  would then stand away from the line that wrote the row.
- **The lowering ported at the same time.** Its refactoring (lowering.md, steps
  10 and 11) came first, and its port followed in
  [lowering_in_rust.md](lowering_in_rust.md), as layout_library.md's entry
  records.
