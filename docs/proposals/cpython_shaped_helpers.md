<!--
SPDX-FileCopyrightText: Lumiary AB
SPDX-License-Identifier: Apache-2.0
-->

# Proposal: the CPython-shaped helpers retired

Status: proposed on 2026-11-29, for what
[layout_in_rust.md](done/layout_in_rust.md)'s step 19 leaves: the Rust that
reproduces CPython's behaviour, not because Ledare chose that behaviour, but
because a Python value crosses into Rust or a Python program once wrote the same
words. layout_in_rust's step 19 retired the helpers whose last reason went with
its own steps (`python_text`, `python_words`, `python_os`, `python_runfiles`,
`python_digits`, `set_order`; `python_hypot` kept as `portable_hypot`). The rest
outlive it, as their reasons are Python's that layout_in_rust doesn't port. This
proposal plans their end. The lead decided its open questions on 2026-12-01
([Decided](#decided)): steps 1, 2, 4a and 4b, and step 5's for `_placement`'s
registry, are under way, and step 3, step 5's for `_core`'s registry, and step 6
wait on the cell model's port
([What waits](#what-waits-on-the-cell-models-port)), with which this proposal
stays open.

The figures are of main `407f2a37b` (2026-12-01), after MR 10, which deleted the
Python `Layout`, routing/lowered.py and the `_core` bindings that only they
called, deletions E and F, which deleted the bindings that nothing called and
the Python that F-1 ported, and [measurement_api.md](done/measurement_api.md),
whose step 7 made sign-off's planners and readings Rust.

## What

Five helpers, each named for what it reproduces:

| Helper | Where | What it reproduces |
| -- | -- | -- |
| The mirrored value types' check | ledare/layout/compat/mirrored.rs, `mirrored!` in core_extension.rs and rows/placement_extension.rs, mirrored_test.py and `core_extension_rust_sources` | that each Rust copy of a Python value type's method answers as the Python does |
| `python_hash` | third_party/cpython/python_hash.rs: `MODULUS`, `int`, `bool`, `tuple` | CPython's hashes, for `_core`'s value types' `__hash__` |
| `python_format`'s float repr and printable table | ledare/python_format_float.rs (`float_repr`), ledare/python_printable.rs (for `repr` of a str) | `repr(float)` and `repr(str)`, as the words that Ledare writes |
| `python_float` | ledare/python_float.rs, and pool_program.rs's own narrower copy | `float(text)`: its spaces, underscores, `inf`/`nan` words and refusal |
| `python_str`'s layout side | the `surrogatepass` strings of core_extension.rs, draw/placed.proto, draw/finish_order.rs and subcells/flatten.rs | a Python str as `encode("utf-8", "surrogatepass")` writes it, lone surrogates and all |

Sign-off's own `python_str` uses went with layout_in_rust's 19d-6, and its
argument parsers with 19e. Out of this proposal's scope: the rest of
`python_format`, the "g", ".Ng", "f" and "%" formats and Python's correctly
rounded division, signoff/table/python_round.rs, Python's `round` of a float to
a place, which write the figures of sign-off's tables and messages, and
electromigration/check.rs's `python_float`, which writes a current that isn't
finite as an f-string does. Whether a later change renames them for what they
are is a question apart from this proposal.

## Why

Each pins a behaviour that nothing in Rust would choose: a hash whose only
reader is a Python set's order, a number syntax with underscores and Unicode
spaces, a Unicode 15.0.0 table that breaks when either side upgrades. Most need
a test that holds them to the interpreter, and `python_hash` is a translation of
CPython's source under the PSF licence, with its notice
(third_party/licenses/README.md); the others are written anew. And each is a
reason that a Rust value must match a Python one, which keeps the two languages'
types tied together after the code that tied them has gone.

layout_in_rust needn't wait for them. Its goal is the layout's production code
in Rust, and these live on in sign-off's, the spec's and the sweep's Python,
which read cells, and in Ledare's words, which tests and goldens hold.

## Decided

The lead's decisions of 2026-12-01, on what were this proposal's open questions.
The first two decide what Ledare's words are, which
[layout_library.md](../internal/decisions/layout_library.md#the-layout-library)
records ("Ledare writes floats and names as literals of its own, ...") and
[decisions.md](../internal/decisions.md) summarizes.

1. **Ledare spells a float as today, in a format that is Ledare's own: the
   shortest digits that read back, with Python's switch points and exponent
   spelling (`1e-05`, `1e+16`, `100.0`).** `float_repr` stays, renamed for what
   it is, no longer a Python helper (step 4a); every byte that it writes stays.
   The reason is consistency across versions: Ledare's words must not change
   when a toolchain does. So the format isn't Rust's `{:?}`, whose output Rust
   doesn't promise to keep. *Rejected:* Rust's `{:?}` or `{}` with a point kept
   (its spelling isn't promised across Rust's versions, and a switch would
   change once every golden, message, textproto and deck with a float whose
   spelling differs, `1e-05` and `100.0` among them, the decks' simulating every
   pool again); `{:e}` (the same, and `1e-5` for `1e-05`).
2. **Ledare quotes a name in a quoting of its own, which pins no Unicode table:
   single quotes; a backslash escape for `\`, for `'`, and for the ASCII
   controls and DEL (`\n`, `\r`, `\t`, and `\xNN` for the rest); every other
   character as it is.** The reason is the float's: the quoting must not depend
   on any Unicode table, neither the pinned Unicode 15.0.0 table that
   python_printable.rs holds for Python's `repr`, nor Rust's `{:?}` and
   `escape_debug`, whose tables change with Rust's versions. Two callers read a
   quoted name back, a KeyError's key by Python's `ast.literal_eval`:
   signoff/programs.py's `raised`, of a sign-off program's error, and
   layout/drawers/diagram_drawer.py's `_raised`, of the drawing program's. The
   rule is a Python literal of the same str for every Unicode scalar value,
   alone, between others or twice, which `ast.literal_eval` was held to over
   every code point but the surrogates, so they read it back as before. The
   other quoted names, of the 115 Rust files that quote one outside tests, are
   in messages and refusals, and the formats that are read back (benches and
   specs, the reports' text, the generated modules) have writers of their own.
   Step 4b switches to it, and re-records what it changes: the spellings of
   names with a quote, a backslash, or a character that Python's table counted
   unprintable. *Rejected:* Python's `repr` kept (it pins Unicode 15.0.0's
   printable table, written anew, which breaks when either Python or the table
   upgrades); Rust's `{:?}` (its tables change with Rust, and it quotes in
   double quotes); quotes with nothing escaped (a newline in a name would split
   a message's line, and a quote in it would end it early).
3. **The cell model's port: not now.** Steps 3 (`python_hash`), 5 for a registry
   whose last mirrored method waits on the cell model, and 6 wait, and this
   proposal stays open with them. No proposal takes sign-off's, the spec's and
   the sweep's Python reading of cells yet.

## Where the code stands

### What crosses `_core`

`_core` (//ledare/layout:core_extension) keeps 17 classes and 40
`#[pyfunction]`s in 7,835 lines, down from MR 10's 22 classes, 154 functions and
14,675 lines, as deletions E and F deleted the bindings that nothing or only
tests called:

- **The classes:** `Rect`, `Transform`, `Shape` and `Pin`; the cell's
  `CellBase`, `Flat`, `Walk`, `SubcellsFlattening` and `Instance`, with its
  three lists (`Shapes`, `Instances`, `Pins`) and their iterators; `Tech`; and
  `TapDistances`. `Region` and the relaxed rules' and the joins' records went.
- **The functions:** the connectivity checks; the tech's rules (`clearance`,
  `cuts`, `enclose`, `via`, `regions`, ...); the devices (`resistors`,
  `capacitor`, `diode`, `mosfets`, `dummies_drawn`, ...); the turned passives;
  the statements' classes and problems; the names (`indexed_names`, ...); the
  taps; `cells_from_library`; `gds_file`; and mirrored_test.py's
  `_testing_copies` and `_testing_call`.

What calls them:

- **The Python cell model:** cell.py, geometry.py and tech.py, which 78 Python
  files other than `*_test.py` ones import directly, counting the files under
  ledare, blocks, framework_tests and tools whose imports name
  `ledare.layout.cell`, `.geometry` or `.tech`: 40 in ledare/layout (cell.py
  among them, and the tests' fixtures there), 31 in ledare/signoff (its
  fixtures' generators, its checks' launchers and what of the readings' Python
  the sweep and the tests read), two each in ledare/spec/dut, framework_tests
  and blocks (bench_calls.py), and ledare/sweep/sweep.py. 20 such files import
  `_core` itself.
- **The finishing modules:** connectivity.py, techniques.py and spacing.py. Only
  tests, golden/cornered_answers.py (connectivity.py's `Cornered`) and
  routing/pins.py (techniques.py's) still import them.

So the Python values that cross are the cell's: its `Rect`s, `Transform`s,
`Shape`s and `Pin`s, the cell itself (`CellBase`), and the strs of their nets,
layers and names. The rows' extension, `_placement`, carries the rows' records
the same way.

### The mirrored value types' check

- **Who uses it:** `_core`'s `mirrored!` lists 28 Rust copies of Python methods,
  and `_placement`'s lists 11. Among them are `mos.Group.regions`, rows'
  `Facing.need`, `AtLeast(nm)`, `Cornered`'s order and the statements' words.
  mirrored_test.py holds each copy to the Python method, exhaustively over the
  coordinates' orders, and at 64 bits' ends and random values. It also reads
  every Rust source that the two extensions build from, and fails the build on a
  marked type's unlisted method (decisions/layout_library.md, "A value type's
  data may be in both languages, ..."). Four methods are the Rust's alone
  (`RUST_ONLY`), spacing's `Obstacle::clears` among them.
- **What crosses:** the Python value types whose methods have copies (the
  devices', the rows' records, the statements').
- **For it to go:** each registry goes after its own last mirrored method goes.
  `_core`'s goes as the Python methods that its 28 copies mirror go, with their
  callers; `_placement`'s as the devices', the native rows' and the
  declarations' Python methods that its 11 mirror go (`Row.extent`,
  `Drawing.bbox`, `NativeContact.obstacle`, `Resistors.names`, ...). As a
  registry empties, the decision's mirrored-method provisions are revised for
  it, and its value-type contract is kept while those types remain; the rows'
  sources rule goes with `_placement`'s registry, and mirrored_test.py and
  `core_extension_rust_sources` with `_core`'s, the last.
- **What each waits on:** of `_placement`'s 11, the Python of 10 has callers in
  tests and testonly helpers alone, as `TapDistance`, `NativeRing` and
  `NativeContact` are built only by native.py's `_view`, which only tests reach.
  The eleventh, `Drawing.bbox`, one line, the bounding box of a drawing's
  shapes, is called by two of sign-off's fixtures, hazard_fixtures.py's
  `_repaired` and electromigration_fixtures.py's `_protection`, which can take
  the box of the shapes themselves: so `_placement`'s registry needn't wait on
  the cell model's port, and goes now (step 5). Of `_core`'s 28, the Python of
  25 has callers in tests alone, and `Cornered`'s order and `Ordered.__str__`
  are called by testonly helpers (golden/cornered_answers.py and
  routing/derived_gaps.py); but `AtLeast(nm)`'s check runs whenever Python
  decodes a drawing's rows (routing/lowering/rows_messages.py's
  `gap_of_message`), which diagram_drawer.py's `read_drawn` does for every stick
  diagram that the sweep, the spec's under-test description (spec/dut/block.py),
  block_golden.py and drawer_lines.py read as Python's cells, and at import
  (`auto = AtLeast(0)`). So `_core`'s registry waits on the cell model's port.
- **Outputs:** none. It's a test.

### `python_hash`

- **Who uses it:** core_extension.rs alone, for the `__hash__` of `Rect`,
  `Transform`, `Shape` and `Pin` (`tuple` of the fields, `bool`, `int`, under
  `MODULUS`). A set of them then iterates in the order that a dataclass's set
  did. The cell's lists, `Shapes`, `Instances` and `Pins`, are unhashable: their
  `__hash__` raises `TypeError`. Its source moved to third_party/cpython, its
  test staying in ledare/layout/compat.
- **What crosses:** the value types, into Python sets and dicts.
- **The contract:** the decision makes their hash Python's of the fields' tuple,
  and geometry_test.py and cell_test.py hold it to `hash`
  (decisions/layout_library.md, "A value type's data may be in both languages,
  ..."). So the exact hash is part of the Python value types' contract, not only
  an order that an output might read.
- **For it to go:** the value types stop crossing, as Python reads cells as
  messages (`Library`, cell.proto) or not at all, and the contract goes with
  them: the cell model's port (Decided 3).
- **Outputs:** none.

### `python_format`'s float repr and printable table

- **Who uses them:**
  - `float_repr`: 19 Rust files call it outside tests, counting no `*_tests.rs`
    file, not diffusion_probe.rs, the probe that extraction_fingers_test.py
    runs, and not the crate's own files. They are the spec's text format
    (spec/text_format.rs, a textproto's `float` and `double` fields), its limits
    and its runner's readback; the deck compiler (sim/compile's adapt.rs,
    deck.rs, gradient.rs, spice_writer.rs and stress.rs), whose decks write
    every number in it; the parameters' values and validation (params/values.rs,
    validate.rs) and the rows' stated parameters; the estimates
    (pdk/estimates.rs); the golden code; the drawing's failure words and
    lowering; the extraction's divided device parameters (extract.rs);
    symmetry's calibration, LVS and the answers' reading. Beside them are the
    probe, three Rust tests (golden_tests.rs, readback_tests.rs,
    leaves_tests.rs), the `_python_format` test binding with
    python_format_test.py, and the implementation, python_format_float.rs, with
    python_format.rs's re-export.
  - `repr` of a str, with the printable table: 126 Rust files, 115 of them
    outside tests. It quotes a name in Ledare's words, in errors and refusals,
    across the circuit, the deck compiler, the drawing, the spec's runner and
    sign-off. `_placement.repr` gives it to Python, on a Python str, for
    placement_extension_test.py alone, which holds it to Python's `repr` over
    every character.
- **What crosses:** `_placement.repr`'s str, into the rows' extension. Else
  nothing: they write the words that the tests, the goldens and draw_test's
  expectations hold.
- **For them to go:** decided (Decided 1 and 2). The float's format stays and is
  renamed as Ledare's own; the str's switches to Ledare's quoting, with the
  printable table, `_placement.repr` and its test.
- **Outputs:** the rename keeps every byte. The switch changes only the
  spellings of names that the two quotings write differently, a name with a
  single quote, a backslash or a character that Python's table counts
  unprintable, wherever they stand: refusals in tests, sign-off's messages, the
  goldens' and expectations' texts where they hold one. It changes one order
  too: the rows' dummies are gathered in the order of their keys' text
  (rows/building.rs's `gathered`, as Python's `sorted(found, key=str)` was), so
  that a net with a quote, as `it's`, which Python's repr put first in double
  quotes, now sorts by its name; no current block's net names change, nor its
  output. It is an MR of its own, re-recorded and gated, shown by a diff that
  changes only those spellings and that order.

### `python_float`

- **Who uses it:** listing.rs (the tests' judges read the value of an
  `--estimate-figure` and a `--transient-figure`'s peak and duty),
  signoff/lvs/lvs.rs (Magic's values), toolbox/extraction/readers.rs (the
  extraction tools' values) and signoff/measure/symmetry_plan.rs (the symmetry
  planner's `--estimate-override` values, since measurement_api's step 7). 19d-5
  made its digits ASCII. pool_program.rs holds a narrower copy of its own,
  `python_float`, of the temperature in a check's error that no limits cover: it
  reads ASCII digits, points and a leading minus alone, which its caller
  (`uncovered_celsius`) finds, and agrees with `float` there, as `float` refuses
  what it refuses ("." and "1.2.3"). It goes with this helper (layout_in_rust's
  follow-up, 16i-1).
- **What crosses:** nothing. It reads text that tools and arguments write, as
  Python's `float()` read it.
- **For it to go:** Rust's `str::parse::<f64>`, with each caller's inputs
  checked for what the helper takes that Rust's parse doesn't: the spaces around
  a number (it trims ASCII whitespace and `\x0b`, and reads Unicode spaces as
  spaces, where Rust's parse trims nothing), underscores between digits, and a
  long mantissa with a large exponent (it folds the digits and the point's place
  into one exponent before any bound, where Rust's parse bounds an explicit
  exponent at 2^16). `infinity` in any case goes through Rust's parse already.
  The judges' and the planner's values are what listing.bzl writes of a number
  that it checked (`"%s" % value` of a Starlark int or float), and Magic's are
  the words of its lines, split at their spaces, so none has a space or an
  underscore. Each input kept keeps its acceptance and its float's bits, and any
  change of what is accepted is documented apart from the refusal's words, which
  become Ledare's own for "could not convert string to float: <repr>".
- **Outputs:** the refusal's words, which tests hold, and nothing else for the
  numbers that Magic, the extractors and the judges' arguments write. The gate
  is all sign-off and extraction outputs byte-identical.

### `python_str`'s layout side

- **Who uses it:**
  - core_extension.rs, at 3 `surrogatepass` codec calls: `text_bytes`, the names
    that Python's strs give `SubcellsFlattening`, read as `surrogatepass` UTF-8,
    so that two strs are equal where Python's are; and `name_key` and `unkeyed`,
    a str's code points as UTF-32, so that a name keys and sorts as the str
    does.
  - draw/finish_order.rs: its `Text`, the bytes of Python's text, lone
    surrogates and all. MR 10 removed `_core.finish`, its Python caller: the
    drawing program's finishing.rs is its one caller, which passes it `String`s'
    bytes and reads the refusal back lossily.
  - draw/placed.proto: `bytes refusal` and `Checked`'s problems, "the bytes of
    Python's str (`surrogatepass`)", as finish_order reads them. draw.rs writes
    them from `String`s.
  - subcells/flatten.rs: names ordered by their code points, as `surrogatepass`
    writes them, which `SubcellsFlattening` gives it of Python's names and
    scopes, for subcells.py's `flatten`, which sign-off's fixtures call.
- **What crosses:** Python strs, into `_core`, through `SubcellsFlattening` into
  flatten.rs, while it takes Python's names and scopes, and through the cell's
  names. placed.proto's two fields and finish_order's `Text` are the drawing
  program's alone.
- **For it to go, in three parts:**
  - **placed.proto's diagnostic fields** can become `string`: the same wire
    format and the same bytes, as draw.rs writes them from `String`s. Their
    generated Python changes from bytes to a str for two consumers:
    draw/draw_expected.py, which writes the refusal into the expectation's
    `bytes refusal` through `normalized`, which takes bytes, and draw_test.py,
    which searches `placed.refusal` with a bytes literal. The expectation's
    field stays `bytes`, so the summary's bytes and its SHA-256 stay identical,
    unless the expectation's schema changes too.
  - **finish_order.rs's `Text`** becomes UTF-8, as its Python caller is gone.
  - **flatten.rs's byte inputs** stay while `SubcellsFlattening` accepts
    Python's names and scopes, and go with that binding and core_extension.rs's
    codec calls, as the cell model stops crossing (Decided 3).
- **Outputs:** none for any name that is valid UTF-8, which every name in a
  proto is.

## Steps

Each is an MR of its own. 3, 5 where it waits, and 6 wait on the cell model's
port.

1. **`python_float` goes,** pool_program.rs's copy with it. Rust's parse,
   Ledare's refusal and the inputs checked. Gate: sign-off's and the
   extraction's outputs byte-identical, and the refusal tests' words
   re-recorded.
2. **`python_str` leaves placed.proto and finish_order.rs.** The diagnostic
   fields become `string`, draw_expected.py and draw_test.py reading strs, the
   expectation's field and bytes unchanged; finish_order.rs's `Text` becomes
   UTF-8. flatten.rs keeps its byte inputs while `SubcellsFlattening` takes
   Python's names and scopes. Gate: every layout's outputs and draw_test's
   expectations byte-identical.
3. **`python_hash` stays while the Python value types' contract does,** and goes
   with the cell model's port (Decided 3). It waits.
4. **The float repr and the str repr, by Decided 1 and 2:**
   - **4a.** The float's format renamed as Ledare's, out of `python_format`;
     every byte stays. Done: the crate `ledare_literals` (ledare/literals.rs,
     `//ledare:literals_rust`), its `float` in the place of `float_repr`, which
     its 19 callers outside tests, the probe, the tests and the `_python_format`
     binding call; python_format_test.py holds it to Python's `repr`, which
     spells a float alike.
   - **4b.** The str's quoting switched to Ledare's, the printable table,
     `_placement.repr` and its test deleted; its outputs re-recorded and shown
     changed only in the spellings that differ, and in the order of the rows'
     dummies of a net with a quote, which their keys' text decides (above); no
     current block's output changes. Done: `ledare_literals::quoted` in the
     place of `python_format::repr` in the 126 files that called it,
     python_printable.rs, `_placement.repr` and `test_repr_is_pythons` deleted,
     their cases ported to literals_tests.rs; the Python's words take the
     crate's quoting through the extension `ledare._literals` (literals.py),
     whose `spelled` `_core`'s held value calls too.
5. **Each registry goes after its own last mirrored method:** `_core`'s as its
   Python methods' callers move to Rust or go, `_placement`'s as the devices',
   the native rows' and the declarations' do. As each empties, the decision's
   mirrored-method provisions are revised for it, its value-type contract kept
   while those types remain; each registry's sources rule goes with it, and
   mirrored_test.py with the last of them. `_placement`'s needn't wait and goes
   now: sign-off's two fixtures take a drawing's box of its shapes, and the
   Python of its 11 copies goes, nine methods and properties, as the other two
   mirror `Taps`' defaults, which stay as data, and an expression that only the
   test writes; each test case that held a copy ported to its Rust's tests, and
   the rows' sources rule with the registry. `_core`'s waits on `AtLeast(nm)`,
   which the Python that decodes a drawing's rows checks, for the drawings that
   Python reads as cells (above). Done for `_placement`'s: its `mirrored!`,
   `_testing_copies` and `_testing_call` and the rows' sources rule are gone,
   and so are nine Python methods and properties (`Row.extent`, `Drawing.bbox`,
   `NativeContact.obstacle`, `TapDistance.moved` and `.describe`,
   `NativeRing.moved`, and the names of Resistors, Instances and
   CapacitorUnits). Their callers in sign-off's fixtures and the layout's tests
   now take a drawing's box of its shapes and a contact's obstacle by its name,
   and the tests have helpers for a tap distance's words and moves. The 54,837
   cases that held the 11 copies are made again in devices_tests.rs's and
   native_tests.rs's `mirrored_cases`, each answer held to an oracle of what the
   Python did, which agreed with the Python's answers, recorded before it went
   (ledare/layout/record_mirrored_cases.py), on every case; a few dozen of those
   answers stay as anchors, and `TapDistance.describe`'s 60 as its oracle.
   `Instances`' refusal of its `mirrored` or `turned` names its instances by the
   crate's names. The copies join `RUST_ONLY`, as `_core`'s scan reads their
   crates.
6. **`compat/` goes after its last users,** `python_hash` and `mirrored`, the
   extensions' glue moved beside them. This proposal moves to `proposals/done`.
   It waits.

## What waits on the cell model's port

flatten.rs's and core_extension.rs's `python_str` end only when Python stops
holding `_core`'s values, and step 3 then too: that's the cell model's port,
which is the sign-off's, the spec's and the sweep's Python reading cells as
messages, a proposal of its own, as layout_in_rust's "What stays Python" says,
which the lead put off (Decided 3). The registries end apart from it, each with
its own last mirrored method (step 5): their copies mirror methods of the
devices, the rows and the statements' records, none of the cell model's, so each
ends as those methods' callers move to Rust or go. `_placement`'s ends now.
`_core`'s waits on the port all the same: the last caller of its `AtLeast(nm)`
outside tests is the Python that decodes a drawing's rows into Python's cells,
for the sweep and the spec's under-test description, which the port ends.

What is left of the port, after measurement_api's step 7 made sign-off's
planners and readings' actions Rust and
[done/block_under_test_in_rust.md](done/block_under_test_in_rust.md)'s steps 1–3
moved the blocks' under-test descriptions (`ledare/spec/dut`) to the shared Rust
binary `//ledare/spec/dut:block_under_test` (deleting `dut.py`, `places.py`, and
`block.py`'s builders): the 31 Python files of ledare/signoff that import the
cell model, which are sign-off's fixtures' generators, its checks' launchers and
what of the readings' Python the sweep and the tests still read; the sweep; and
the cell model itself.

[done/block_under_test_in_rust.md](done/block_under_test_in_rust.md) (done) took
the blocks' under-test descriptions, which are a sweep's variants' too since the
sweep's own checking in process went (done/bazel_sweeps.md, step 3), and left
the rest. On 2026-12-07 the user reopened Decided 3 for the block under test; it
stands for the rest.
