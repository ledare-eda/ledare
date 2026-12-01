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
proposal plans their end.

The figures are of main `cf8f193c2` and, for what `_core` keeps, of MR 10's
local branch (`t3/17-mr10-delete-layout`, `b1cc30a9b`), which deletes the Python
`Layout`, routing/lowered.py and the `_core` bindings that only they called.
**What this proposal says of `_core` is after MR 10.**

## What

Five helpers, each named for what it reproduces:

| Helper | Where | What it reproduces |
| -- | -- | -- |
| The mirrored value types' check | ledare/layout/compat/mirrored.rs, `mirrored!` in core_extension.rs and rows/placement_extension.rs, mirrored_test.py and `core_extension_rust_sources` | that each Rust copy of a Python value type's method answers as the Python does |
| `python_hash` | third_party/cpython/python_hash.rs: `MODULUS`, `int`, `bool`, `tuple` | CPython's hashes, for `_core`'s value types' `__hash__` |
| `python_format`'s float repr and printable table | ledare/python_format_float.rs (`float_repr`), ledare/python_printable.rs (for `repr` of a str) | `repr(float)` and `repr(str)`, as the words that Ledare writes |
| `python_float` | ledare/python_float.rs | `float(text)`: its spaces, underscores, `inf`/`nan` words and refusal |
| `python_str`'s layout side | the `surrogatepass` strings of core_extension.rs, draw/placed.proto, draw/finish_order.rs and subcells/flatten.rs | a Python str as `encode("utf-8", "surrogatepass")` writes it, lone surrogates and all |

Sign-off's own `python_str` uses are layout_in_rust's 19d-6, not this
proposal's. So are 19e's remaining argument parsers. Out of its scope too: the
rest of `python_format`, the "g", ".Ng", "f" and "%" formats and Python's
correctly rounded division, and signoff/table/python_round.rs, Python's `round`
of a float to a place, which write the figures of sign-off's tables and
messages. Whether a later change renames them for what they are is a question
apart from this proposal.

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

## Where the code stands

### What crosses `_core` after MR 10

`_core` (//ledare/layout:core_extension) keeps 22 exported classes and 154
`#[pyfunction]`s after MR 10, down from 17,676 lines to 14,675:

- **The classes:** `Rect`, `Transform`, `Shape` and `Pin`; the cell's
  `CellBase`, `Flat`, `Walk`, `SubcellsFlattening` and `Instance`, with its
  three lists (`Shapes`, `Instances`, `Pins`) and their iterators; `Tech` and
  `Region`; and the relaxed rules', the joins' and the taps' records
  (`RelaxedRoom`, `RelaxedNear`, `RelaxedLandings`, `Joined`, `TapDistances`).
- **The functions:** the finishing checks (connectivity, fill, the relaxed
  rules, the techniques, latch-up, pinning), the devices (`resistors`,
  `capacitor`, `diode`, `dummies_drawn`), the turned passives, the statements'
  problems, the taps and `gds_file`.

What calls them after MR 10:

- **The Python cell model:** cell.py, geometry.py and tech.py, which 84 Python
  files other than `*_test.py` ones import directly, as recounted at deletion F:
  41 in ledare/layout (cell.py and tech.py among them, and the tests' fixtures
  there), 36 in ledare/signoff, two each in ledare/spec/dut, framework_tests and
  blocks (bench_calls.py), and ledare/sweep/sweep.py. 16 such files import
  `_core` itself.
- **The finishing modules:** connectivity.py, techniques.py and spacing.py. Only
  tests, golden/cornered_answers.py (connectivity.py's `Cornered`) and
  routing/pins.py (techniques.py's) still import them; relaxed_rules.py,
  latchup.py and pinning.py are gone.

So the Python values that cross are the cell's: its `Rect`s, `Transform`s,
`Shape`s and `Pin`s, the cell itself (`CellBase`), and the strs of their nets,
layers and names. The rows' extension, `_placement`, carries the rows' records
the same way.

### The mirrored value types' check

- **Who uses it:** `_core`'s `mirrored!` lists 28 Rust copies of Python methods,
  and `_placement`'s lists 11. Among them are `mos.Group.regions`, rows'
  `Facing.need` and `AtLeast(nm)`. mirrored_test.py holds each copy to the
  Python method, exhaustively over the coordinates' orders, and at 64 bits' ends
  and random values. It also reads every Rust source that the two extensions
  build from, and fails the build on a marked type's unlisted method
  (decisions/layout_library.md, "A value type's data may be in both languages,
  ...").
- **What crosses:** the Python value types whose methods have copies (the
  devices', the rows' records, the statements'). Spacing's `Obstacle` went with
  deletion F, its `clears` now the Rust's alone (`RUST_ONLY`).
- **For it to go:** each registry goes after its own last mirrored method goes.
  `_core`'s goes as the Python methods that its 28 copies mirror go, with their
  callers; `_placement`'s as the devices', the native rows' and the
  declarations' Python methods that its 11 mirror go (`Row.extent`,
  `Drawing.bbox`, `NativeContact.obstacle`, `Resistors.names`, ...), which
  porting the cell model doesn't end. As a registry empties, the decision's
  mirrored-method provisions are revised for it, and its value-type contract is
  kept while those types remain; mirrored_test.py, `core_extension_rust_sources`
  and the rows' sources rule go with the last of them. After MR 10 many of
  `_core`'s copies' callers are tests and the finishing modules that tests keep
  (above), so many can go as those tests move to Rust.
- **Outputs:** none. It's a test.

### `python_hash`

- **Who uses it:** core_extension.rs alone, for the `__hash__` of `Rect`,
  `Transform`, `Shape` and `Pin` (`tuple` of the fields, `bool`, `int`, under
  `MODULUS`). A set of them then iterates in the order that a dataclass's set
  did. The cell's lists, `Shapes`, `Instances` and `Pins`, are unhashable: their
  `__hash__` raises `TypeError`.
- **What crosses:** the value types, into Python sets and dicts.
- **The contract:** the decision makes their hash Python's of the fields' tuple,
  and geometry_test.py and cell_test.py hold it to `hash`
  (decisions/layout_library.md, "A value type's data may be in both languages,
  ..."). So the exact hash is part of the Python value types' contract, not only
  an order that an output might read.
- **For it to go:** the value types stop crossing, as Python reads cells as
  messages (`Library`, cell.proto) or not at all, and the contract goes with
  them. A change of the hash before that changes the contract: it needs the
  lead's approval, the decision and the exact-hash tests revised in the same
  step, the Python that iterates sets or dicts of them made order-free first, as
  19a did for `set_order`, and every generated output byte-identical.
- **Outputs:** none, where that gate holds.

### `python_format`'s float repr and printable table

- **Who uses them:**
  - `float_repr`: 13 Rust files call it outside tests, counting no `*_tests.rs`
    file and not diffusion_probe.rs, the probe that extraction_fingers_test.py
    runs. They are the spec's text format (spec/text_format.rs, a textproto's
    `float` and `double` fields), its limits and its runner's readback; the
    parameters' values and validation (params/values.rs, validate.rs) and the
    rows' stated parameters; the golden code; the drawing's failure words and
    lowering; the extraction's divided device parameters (extract.rs);
    symmetry's calibration, LVS and the answers' reading. Beside them are the
    probe, two Rust tests (golden_tests.rs, readback_tests.rs), the
    `_python_format` test binding with python_format_test.py, and the
    implementation, python_format_float.rs, with python_format.rs's re-export:
    20 files in all.
  - `repr` of a str, with the printable table: 110 Rust files. It quotes a name
    in Ledare's words, in errors and refusals, across the circuit, the drawing
    and sign-off. `_placement.repr` gives it to Python, on a Python str.
- **What crosses:** `_placement.repr`'s str, into the rows' extension. Else
  nothing: they reproduce words that the Python wrote, which the tests, the
  goldens and draw_test's expectations now hold.
- **For them to go:** a decision that Ledare's words are its own, for each
  format apart: the float's (Open question 1) and the str's (Open question 2).
  Then:
  - **The float:** one of Rust's formats, for instance `{}` with a point kept,
    or `{:e}`. A textproto's doubles need a format that reads back exactly,
    which Rust's `{}` does.
  - **The str:** a quoting of Ledare's own, for instance `{:?}`, which escapes
    by Rust's rules and not Unicode 15.0.0's table, or plain single quotes.
- **Outputs:** a rename keeps every byte. A switch changes only the spellings
  that differ between the two formats, a float such as `1e-05` or `100.0` and a
  name whose quoting differs, wherever they stand: the goldens' and
  expectations' texts, refusals in tests, sign-off's messages, and any textproto
  with a `float` or `double` field that Ledare writes. A switch is one MR per
  format, re-recorded and gated, shown by a diff that changes only those
  spellings.

### `python_float`

- **Who uses it:** listing.rs (the tests' judges read an argument's value),
  signoff/lvs/lvs.rs (Magic's values) and extraction/readers.rs (the extraction
  tools' values). 19d-5 made its digits ASCII. pool_program.rs holds a narrower
  copy of its own, `python_float`, of the temperature in a check's error that no
  limits cover: it reads ASCII digits, points and a leading minus alone, which
  its caller (`uncovered_celsius`) finds. limits.py's pattern `-?[\d.]+` also
  takes the other Unicode decimal digits, such as `١`, as Python's `\d` does, so
  the two agree on the ASCII subset alone: there the caller finds the same text,
  and the copy agrees with `float`, as `float` refuses what it refuses ("." and
  "1.2.3"). It goes with this helper, or takes the crate's with the next MR that
  reruns the pool's reports (layout_in_rust's follow-up, 16i-1).
- **What crosses:** nothing. It reads text that tools and arguments write, as
  Python's `float()` read it.
- **For it to go:** Rust's `str::parse::<f64>`, with each caller's inputs
  checked for what the helper takes that Rust's parse doesn't: the spaces around
  a number (it trims ASCII whitespace and `\x0b`, and reads Unicode spaces as
  spaces, where Rust's parse trims nothing), underscores between digits, and a
  long mantissa with a large exponent (it folds the digits and the point's place
  into one exponent before any bound, where Rust's parse bounds an explicit
  exponent at 2^16). `infinity` in any case goes through Rust's parse already.
  Each input kept keeps its acceptance and its float's bits, and any change of
  what is accepted is documented apart from the refusal's words, which become
  Ledare's own for "could not convert string to float: <repr>".
- **Outputs:** the refusal's words, which tests hold, and nothing else for the
  numbers that Magic, the extractors and the judges' arguments write. The gate
  is all sign-off and extraction outputs byte-identical.

### `python_str`'s layout side

- **Who uses it:**
  - core_extension.rs, at 5 `surrogatepass` codec calls after MR 10: the names,
    layers and words that Python's strs give `_core`, read as `surrogatepass`
    UTF-8, so that two strs are equal where Python's are, or as UTF-32 for a
    str's code points.
  - draw/finish_order.rs: its `Text`, the bytes of Python's text, lone
    surrogates and all, which `_core.finish` passes through it on main.
  - draw/placed.proto: `bytes refusal` and `Checked`'s problems, "the bytes of
    Python's str (`surrogatepass`)", as finish_order reads them.
  - subcells/flatten.rs: names ordered by their code points, as `surrogatepass`
    writes them, which `SubcellsFlattening` gives it of Python's names and
    scopes.
- **What crosses:** Python strs, into `_core`: through `_core.finish` into
  finish_order.rs, until MR 10 removes that binding, and through
  `SubcellsFlattening` into flatten.rs, while it takes Python's names and
  scopes. placed.proto's two fields are the drawing program's alone: draw.rs
  writes them from `String`s.
- **For it to go, in three parts:**
  - **placed.proto's diagnostic fields** can become `string` now: the same wire
    format and the same bytes, as draw.rs writes them from `String`s. Their
    generated Python changes from bytes to a str for two consumers:
    draw/draw_expected.py, which writes the refusal into the expectation's
    `bytes refusal` through `normalized`, which takes bytes, and draw_test.py,
    which searches `placed.refusal` with a bytes literal. The expectation's
    field stays `bytes`, so the summary's bytes and its SHA-256 stay identical,
    unless the expectation's schema changes too.
  - **finish_order.rs's `Text`** becomes UTF-8 after MR 10 removes
    `_core.finish`, its Python caller.
  - **flatten.rs's byte inputs** stay while `SubcellsFlattening` accepts
    Python's names and scopes, and go with that binding and core_extension.rs's
    codec calls, as the cell model stops crossing (above).
- **Outputs:** none for any name that is valid UTF-8, which every name in a
  proto is.

## Steps

Each is an MR of its own. 2's second part waits for MR 10, 3 for the cell
model's port or the lead's approval, 4 for its questions, and 6 for the rest.

1. **`python_float` goes.** Rust's parse, Ledare's refusal and the inputs
   checked. Gate: sign-off's and the extraction's outputs byte-identical, and
   the refusal tests' words re-recorded.
2. **`python_str` leaves placed.proto now, and finish_order.rs after MR 10.**
   First the diagnostic fields become `string`, draw_expected.py and
   draw_test.py reading strs, the expectation's field and bytes unchanged. Then,
   once MR 10 has removed `_core.finish`, finish_order.rs's `Text` becomes
   UTF-8. flatten.rs keeps its byte inputs while `SubcellsFlattening` takes
   Python's names and scopes. Gate: every layout's outputs and draw_test's
   expectations byte-identical.
3. **`python_hash` stays while the Python value types' contract does,** and goes
   with the cell model's port. If the lead approves a change of that contract
   earlier, this step revises the decision and the exact-hash tests
   (geometry_test.py, cell_test.py), makes the Python that iterates sets or
   dicts of the types order-free first, and holds every generated output
   byte-identical.
4. **The float repr and the str repr, by Open questions 1 and 2.** Either a
   crate is renamed as Ledare's format and stays, or its format switches in an
   MR of its own, its outputs re-recorded and shown changed only in the
   spellings that differ.
5. **Each registry goes after its own last mirrored method:** `_core`'s as its
   Python methods' callers move to Rust or go, `_placement`'s as the devices',
   the native rows' and the declarations' do. As each empties, the decision's
   mirrored-method provisions are revised for it, its value-type contract kept
   while those types remain; mirrored_test.py and the sources' rules go with the
   last of them.
6. **`compat/` goes after its last users,** `python_hash` and `mirrored`, the
   extensions' glue moved beside them. This proposal moves to `proposals/done`.

flatten.rs's and core_extension.rs's `python_str` end only when Python stops
holding `_core`'s values, and step 3 then too, unless the lead approves an
earlier change of the value types' contract. That's the cell model's port, which
is the sign-off's, the spec's and the sweep's Python reading cells as messages,
a proposal of its own, as layout_in_rust's "What stays Python" says. The
registries end apart from it, each with its own last mirrored method (step 5):
their copies mirror methods of spacing, the devices, the rows and the
statements' records (the relaxed rules' went with relaxed_rules.py), none of the
cell model's, so each ends as those methods' callers move to Rust or go. This
proposal does what it can before the port, and names what waits on it.

## Open questions

1. **Does Ledare spell a float as Python's `repr` does?** Kept, `float_repr` is
   Ledare's format of a float, the shortest that reads back, written anew to
   CPython's rules (third_party/licenses/README.md, "Not translations"), renamed
   for what it is; dropped, every golden, message and textproto with a float
   whose spelling differs changes once. My pick: keep it, renamed.
2. **Does Ledare quote a name as Python's `repr` does?** Kept, the quoting pins
   Unicode 15.0.0's printable table, which is written anew too; dropped, every
   message with a name whose quoting differs changes once. My pick: a quoting of
   Ledare's own, so that no Unicode table is pinned.
3. **The cell model's port:** which proposal takes sign-off's, the spec's and
   the sweep's Python reading of cells, and so ends flatten.rs's and
   core_extension.rs's `python_str`, and step 3 where the lead approves no
   earlier change of the value types' contract. It's the largest of this
   proposal's dependencies. [measurement_api.md](done/measurement_api.md)'s step
   7 takes one share of it: sign-off's planners and readings' actions become
   Rust there. Of the 36 Python files of ledare/signoff that import the cell
   model, 8 are in the closure of the five programs that the sign-off pools run,
   and step 7 ends the import in 4 of those 8 (its audit, "Sign-off's
   measuring", gives the command that counts them and lists the files). The rest
   is unassigned: the 32 others, which are sign-off's fixtures' generators, its
   checks' launchers and what of the readings' Python the sweep and the tests
   still read; the blocks' under-test descriptions (ledare/spec/dut); the sweep;
   and the cell model itself.
