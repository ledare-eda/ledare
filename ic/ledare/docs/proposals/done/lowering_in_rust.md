# Proposal: the lowering in Rust

Status: done. The layouts' and every other caller's lowerings run the Rust
program, the Python lowering is deleted (10c), and the decisions and the guides
say so (step 11). The two changes that it deferred until after the swap
("Deferred until after the swap", below) are no step of it; they are step 12 of
[lowering.md](../lowering.md). It started once step 11 of
[lowering.md](../lowering.md) and [rows_in_rust.md](rows_in_rust.md) were done;
steps 2 and 3 below, and some leaf algorithms of steps 5 to 8, started before
([Starting early](#starting-early)). The MRs of lowering.md's step 11 are named
here as its plan numbers them: 11.1 the completion's rule a field of the
request, 11.2 a crossing as a record and each conflict term's axis, 11.3
graph.proto, 11.4 statements.proto, 11.5 lowering.proto's requests and decision,
11.6a the failures as records with one formatter per kind, 11.6c the results and
failures as messages, 11.7 the binary, `lower`, and 11.8 the curated corpus and
the full recording. That step is complete: the requests, the results and the
failures are messages, `lower` is the program, and the recorder of the full
recording (`//ic/framework_tests:lowering_requests_record`) is in; the curated
corpus (`routing/lowering/corpus/`) was in until 10c-B.

The routing's lowering (`ic/ledare/layout/routing/lowering/`) moved to Rust
whole, as a program that reads a request and writes its result, the messages
that lowering.md's step 11 defines (lowering.proto). The program is the way that
Ledare lowers. The Rust was written beside the Python, which stayed the
reference until the two agreed on every request that Ledare's blocks and tests
made; then the swap's MRs switched the callers to the Rust and deleted the
Python (Decided 02). CP-SAT stays the solver, called through the same C++
(cpsat.h), over cpsat_c.h's C ABI. No layout moved.

## Decided

01. The port started after lowering.md's step 11 and the rows' port.
02. The whole lowering was ported beside the Python one and compared with it;
    once they agreed, the swap switched the callers to the Rust and deleted the
    Python (step 10): 10a the helpers to `_core`, 10b the callers to the
    program, 10c the deletion. Three, not one: 10a isolates `finish`'s corners,
    which every block's `finish` runs on, so that a moved result would show
    alone; each MR's review stays small; and each runs the full suite. Only the
    steps that change Python (steps 2 and 10a to 10c) run the full suite.
03. A helper from outside the lowering's package may be copied if it is trivial;
    any other has one implementation, in Rust, which Python's other callers call
    through PyO3, as in the rows' port. They switched in step 10a, and the
    Python lowering called them there until 10c.
04. The lowering is to run in WebAssembly, which is why it moved to Rust. That,
    and the work on OR-Tools, C++ and Bazel that it needs, is deferred: the port
    runs natively, and the Rust calls cpsat.h's C++ as the Python did.
05. The Python lowering's failures became data that the Rust reproduces, in step
    11's MRs 11.6a and 11.6c: a conflict's rows with their terms and sources,
    the points, the gaps, the lacks, and so on, their text rendered from those
    fields by one formatter per kind of failure, with no text changing. A
    conflict row's `reason` stays a text field, which the Rust composes where it
    makes the same constraint; a text composed outside the lowering
    (statements.py's problems, the realization's) rides in a `detail` field.
06. The Rust has unit tests of its own, each module's in Rust beside it, written
    with the port, which also compared the two implementations.
07. The small suite holds the program's paths with reasoned assertions on small,
    readable inputs: the tests that draw through `Layout`, the program's own
    tests and the Rust's unit tests. They run in `//...`, whose callers run the
    program. The full comparison with the Python ran during the port and was
    deleted with it; it was no test of `//...`.
08. The program, a request in and its result out, is the primary way to lower.
    Ledare's Python reaches the lowering through that contract.
09. Step 11's MR 11.8 checked in a small curated corpus, `corpus/*.binpb` in the
    lowering's package: about 20 entries of requests from Ledare's fixtures,
    under 1 MB, one per path of the program, each kind of failure among them,
    whose test ran the Python library and the Python binary on each in about 15
    s. The full recording, every block's requests and those of the lowering's
    tests, failing ones included, is made on demand, by
    `//ic/framework_tests:lowering_requests_record`, run with `bazel run` and
    `--output=<dir>`, outside the source tree: neither checked in nor a test.
    The curated corpus wasn't the small suite: its requests were recordings of
    tests whose reasoning lives in their source. The corpus and its test of the
    Python library against the Python binary were deleted in 10c; no expected
    results were checked in beside the recordings
    (decisions/authored_routing.md, "The lowering's recording holds each request
    whole, ...").
10. The lowering's refusals, about 90 raise sites of `LayoutError`, stay text,
    which the Rust writes word for word, with a coarse kind where the result
    needs one (a malformed request or a fault: 11.6c's `refused`).
11. `cornered` has one implementation, the crate `cornered`, for `finish` and
    the lowering alike: KLayout's width and space checks of a flat region,
    copied with KLayout's own doubles where it computes in doubles, so that it
    flags what the decks flag, held to KLayout's recorded answers by two tests.
    cornered_rust_test holds the crate to testdata/cornered.txtpb, a few dozen
    cases chosen by what they tell apart, which cornered_update writes through
    KLayout (cornered_answers.py's `klayout_cornered`); cornered_answers_test
    recomputes them through KLayout, so that an upgrade that changes an answer
    fails until the file is written again, and holds `finish`'s `cornered` to
    KLayout on them and on KLayout's own refusals. `finish` calls the crate
    since step 10a, where decisions.md's "by the decks' own engine" became "as
    the decks' engine finds it, which a test holds it to". As decided for
    helpers (03), and as a lowering in WebAssembly can't carry KLayout; two
    implementations of one rule, `finish` keeping KLayout, weren't chosen.
12. Lowering.md's step 6, reporting and pinning each open choice's value, comes
    after the swap, written once in Rust; never during the port, when it would
    be written twice. Step 7's lockfile likewise.
13. The lowering runs as a subprocess of the program ("The program"). Step 10's
    measurement showed that the subprocess serves. An extension of the program's
    crate, `_lowering`, remains the fallback if that cost grows too large.

## Why

- **A lowering that runs in a browser,** for Stick's view and an editor, as
  rows_in_rust.md's "Why" says of the rows. Rust compiles to WebAssembly, and
  the Stick front end that would call it there is Rust already.
- **Steps that users compose.** Ledare's users should be able to build their own
  flows from key steps that are programs with protobuf input and output, rather
  than one library. After lowering.md's steps 9 to 11 the lowering is such a
  step: a pure function of a complete request (decisions/authored_routing.md,
  "The lowering is a pure function from data to data, ...").
- **Rust's own clients.** Stick's expansion builds the graph in Rust
  (graph.proto's crate, MR 11.3), and can then lower in the same process.

Speed wasn't the reason. The port's comparison measured it, as a by-product.

## The program

**Why the lowering is a program.** Its request is complete: the graph, the
statements by the graph's names, the placed geometry and the native rows as
data, the PDK's descriptor and the schematic. Nothing else reaches it. It has
two entry points: the lowering itself, a first request (`passes.first`) and,
where that one decides the gaps between the rows and its caller places them
there, a drawing request (`passes.drawing`); and the room, of a failed lowering
(`passes.room_of`) or of a request (`passes.needed_room`). MR 11.7's binary,
`lower`, public, run with `bazel run` and described in routing.md's "Lowering a
request", takes any of them (`LoweringRequest`, a oneof) and writes a `Result`
(a oneof of a drawing, a decision, a failure, a room or none). Its exit status
is numbered as the solver kernel's (sim/solver/main.rs): 0 where it wrote a
result, a failure among them; 1 where the request is malformed, its bytes don't
decode, its kind is unset or its conversion refuses it, one that breaks the
messages' own rules among them though the library would refuse it in its own
words, as a graph that repeats a spacing's name; 2 where its command line is
wrong; 3 where an entry raised what is none of the lowering's failures, a bug's
exception, or where its result holds what no message may, a conflict's factor of
more than 4,300 digits, and it wrote no result; and 4 where its own I/O failed.
The Rust program, `lower`, keeps these statuses: a fault that the lowering
recognises, the solver's or its own (`Fault`), is a result with the fault's
kind, exit 0, and a panic is a bug, exit 3, as an unexpected exception is the
Python's. It reads and writes its files, a result whole or not at all, `-`
naming stdin or stdout, so that a caller can pipe. It decodes with buffa, which
is Ledare's Rust's protobuf runtime (decisions/pdks_and_tools.md, "Ledare's Rust
reads and writes protobuf with buffa, ..."); step 11's messages and the rows'
placed.proto have buffa crates.

**How Ledare's own flow calls it.** Two ways were considered for the same code:

- **A subprocess of the program.** Every layout runs the very program that users
  run. The lowering stays out of every extension, so a change to it reruns only
  what lowers. A crash in CP-SAT (an OR-Tools CHECK aborts its process) is
  reported by the caller, rather than ending the layout's process without a
  word. One request per process also kept CP-SAT's work independent of what the
  process solved before, which a patch of OR-Tools' now keeps in any process
  (third_party/ortools/README.md, "A solve's work and the solves before it on
  its thread"). Each call costs a process: its start, the request through a
  pipe, its decoding, the rules built from the descriptor (`tech::Tech::new`),
  and the result back.
- **A PyO3 function of bytes.** No process; the same crate in the caller's
  process. It can't be `_core`: `_core` isn't built in OR-Tools' configuration
  (third_party/ortools/native.bzl), and the programs of a block's checks, which
  draw nothing, carry `_core` for the rules but may carry neither the lowering
  nor CP-SAT (the `no_dependency_test`s of ledare.bzl and signoff/heavy.bzl,
  which forbid the lowering's program). So it would be an extension of its own,
  `_lowering`, built in OR-Tools' configuration, and a change to the lowering
  would rerun what the subprocess reruns.

Decided: the subprocess (Decided, 13). Step 10's measurement checked that it
served, from the recorder's counts and the comparison's runs: how many lowerings
`bazel test //...` and the 59 layouts make, and how large their requests are;
per call, the process's start and exit, the request's encoding in Python and
decoding in Rust, the rules built from the descriptor, and the result's way
back; against the lowering's own time. It serves where those costs come to a few
per cent of the lowering's time over `//...`, and no test comes near its size's
timeout; where it doesn't, the swap stops and asks, with `_lowering` the
fallback. Small lowerings are where a process costs most: on main the tests that
lower build about 11,600 of the metric's models, against 226 for the 59 layouts,
most of them in the pictures' tests (`choices_alone_test`, `derived_gaps_test`).
Step 10b's measurement found that it serves: over the full recording's 2,262
requests, the 91 of the 51 layouts that lower and the 2,171 of the lowering's
and the pictures' tests, all that isn't the Rust's lowering, the process, the
request's encoding and decoding, the rules and the result's way back, took 24 s
against the lowering's own 683 s, 3.5 %; the tests of those packages, run with
the program in place of the library in their process, took 717 s against the
library's 923 s, none more than a second slower.

**The convention on subprocesses.** Block code runs no subprocess (AGENTS.md,
"Conventions"; decisions/blocks.md, "Strict scope, enforced by the build") so
that Bazel orchestrates, caches, parallelizes and distributes the work,
simulations above all; the purity test reads block code alone. The lowering is
Ledare's code, a deterministic function of its request, run hermetically from
the runfiles, so the rule doesn't reach it. The swap's records say so where the
rule is stated (decisions/blocks.md, "Strict scope, enforced by the build"), so
that a reader doesn't take the lowering's process for a breach.

**What a flow around it needs,** a note, not part of this port: a request, which
routing/lowered.py's `request_of` builds from a `Layout`'s snapshot, in Python;
the rows placed again between a decision and its drawing, the rows' `place` on
placed.proto (rows_in_rust.md, "The messages"); and a result applied to a cell
(`Layout.apply`). The rows' placement and the pictures' expansion are the
neighbouring steps that could become programs later.

## What moves

The lowering's package has 29 non-test files of Python, about 17,500 lines: 26
modules of the library (about 17,150 lines, about 12,250 of them code, the rest
docstrings, comments and blank lines), its `__init__.py` and two fixtures. By
the stages of a lowering, which are the port's steps 5 to 8:

| Stage | Modules | Lines (code) |
| -- | -- | -- |
| The model and the metric | placing, rows, request, results, graph_order, constraints, metric | about 3,240 (2,030) |
| Reading and assembly | reading, graph_rows, graph_footprints, via_rows, via_choices, spacings, widths | about 4,320 (3,310) |
| Discovery, orders and proofs | row_places, least_gaps, keep_off, array_rule, open_orders, proofs, sides | about 5,450 (3,950) |
| Realization and the passes | cuts, cut_room, realization, assembly, passes | about 4,140 (2,980) |

In the rows' port, each Rust module came to 1.2 to 1.7 times its Python's lines,
1.4 overall (planning.py's 698 lines became 1,187, stacking.py's 799 became
983), so expect about 24,000 lines of Rust here with its doc comments, besides
its unit tests and the helpers below.

The solver's C++ stays: cpsat.h and cpsat.cc (1,141 lines), with cpsat_c.h's C
ABI over them for Rust. Its nanobind binding (cpsat_binding.cc, `_cpsat.pyi`)
was deleted at the swap, with nanobind, which nothing else used.

What stays in Python: routing/lowered.py, the caller's side; the request's and
the result's dataclasses and their conversions to the messages (MRs 11.5 and
11.6c), the face of the contract that `Layout`, the pictures and the tests read
(`ConstraintError`, `Room`, `Unanchored`, `Unproven`, `Lack`, `Discovery`,
`Object`, `Rows`, ...); and the formatters of 11.6a, one per kind of failure,
which render a failure's text from its fields. The Rust writes no text that the
formatter renders.

Before the swap the package's tests were 30 files, about 9,900 lines. Seventeen,
about 3,700 lines, tested its modules or its imports directly (constraints_test,
conflict_test, metric_test, metric_corpus_test, cpsat_test, cut_room_test,
cluster_gaps_test, keep_off_test, ...): their cases became Rust tests in the
step that ported the module, and they were deleted at the swap. The others draw
through `Layout` and stay, reading the result; those that also reach internals
(own_net_test, segments_test, site_bounds_test, ...) were rewritten to read the
result, or lost those assertions to a Rust test. Outside the package, nine tests
reached internals (ota_picture_test, proof_soundness_test, orders_test,
contacts_test, expansion_test, room_test, same_metal_test, shapes_before_test,
native_access_test); the swap rewrote or removed those assertions.

## Helpers outside the package

Every import of the library from outside its package (`git grep` of
origin/main):

| Helper | From | Python lines | What it becomes |
| -- | -- | -- | -- |
| `Tech` | tech.py | 383 | Rust already: `tech::Tech`, from the request's descriptor |
| `Rect`, `covered`, `union_area`, `regions_by` | geometry.py | 283 | Rust already: `geometry::Rect`, whose every method that the lowering calls is listed, and the crate's algorithms; `regions_by`'s 15 lines of grouping a copy |
| `layer_space`, `capacitor_spaces`, `plate_obstacles` | spacing.py | 100 | Rust already: the crate `spacing` |
| `primitives` (a via's pads, cuts, enclosures) | devices/primitives.py | 164 | Rust already: the crate `devices` |
| `Gap`, `AtLeast`, `Align`, `Reach`, `Stepped`, `adjacent`, `aligned`, `free`; `Edges`, `Facing`, `facing` | rows/placed.py, rows/facing.py | 155, 297 | Rust in the rows' port, its step 12 |
| `Shape`, `Pin`, `Edge`, `NamedCut`, `CellError` | cell.py |  | Messages already (cell.proto); a marked struct of `Shape` with its `source` |
| `Graph` and its records, `SpatialOrder` | routing/graph.py, orders.py | 265, 74 | Messages in step 11 (MR 11.3) |
| `Stated` and its 18 kinds | statements.py | about 350 | Messages in step 11 (MR 11.4) |
| The statements' checks: `stated_problem`, `spacing_problem`, `width_problem`, `least_spacing`, `block_same_metal_problem`, `generated_problem`, the routed problems, `single_nets`, `single_vias`, `unequal_shares`, `unshielded_columns` and their helpers | statements.py | about 800 | Canonical Rust, a crate `statements`; layout.py, techniques.py, routing/authoring.py, the pictures' statements.py and expansion.py call it through `_core` since step 10a, as the Python lowering did until 10c. The extension holds a statement's values as Python gave them for its own check and its text, and reads typed records after it. Ported, beside the Python, on records that mirror `Stated`, decoded from statements.proto's messages (`from_message`) with statements_messages.py's refusals and then `stated_problem`'s; `unequal_shares` writes its shares with step 2's `.3g` (`format_general`) |
| `gates`, `mosfets`, `COVERING`, `EQUAL_METAL` | statements.py | about 35 | In the crate `statements`, ported; `gates` reads fingers.py's `channels` (next row) |
| `channels`, `_finger`, `_beside`, which `gates` reads | fingers.py | about 130 | Canonical Rust, the crate `fingers`, ported; fingers.py's own recognition, latchup.py and techniques.py call it through `_core` since step 10a. intervening_rows.py's own `channels` is another function |
| `cornered` | connectivity.py | 50, KLayout's checks | Canonical Rust, new, `finish`'s and the lowering's (Decided 11); `finish` calls it through `_core` since step 10a. Written: the crate `cornered`, held to KLayout's recorded answers |
| `facing_gap` | connectivity.py | 25 | A copy: a listed method of `geometry::Rect`, which narrows the common extent to 64 bits; the proof's `_unfilled` reads a copy of the lowering's own, placing.rs's `facing_gap`, which keeps it exact, as Python's int |
| `connections`, `pieces` | cut_connections.py | 96 | Canonical Rust; the redundant and matched cuts' checks call it through `_core` since step 10a, as the Python lowering did until 10c. Ported: the crate `cut_connections`, with its `Index` |
| `margins`; `reach` | abutment.py | about 30; 5 | `margins` canonical Rust, a crate of its own; `reach` a listed method of `Rect`. Ported: the crate `margins`, with the rows' figures at the least passed as `LeastRows`, which Python's `Tech` carries; abutment.py calls it through `_core` since step 10a |
| `transformed_side` | routing/transforms.py | 33 | A copy |
| `LayoutError` | errors.py | 8 | The failure's kind |
| `circuit_pb2`, `pdk_pb2`, `Pdk` |  |  | Messages, with buffa crates already |
| NumPy, SciPy's `ndimage` |  |  | Plain vectors; the array rule's closing and labels written in Rust, about 100 lines |
| `Fraction` |  |  | Arbitrary precision: num-bigint and num-rational 0.4 from crates.io, with num-integer's and num-traits' traits, which the crate `certificates` reads; num-rational's newest release takes num-bigint 0.4, not 0.5 |

So the port added about 1,000 lines of Python's helpers as Rust, besides the
lowering, and `cornered`, which has no Python of its own to port: it reads
KLayout's width and space checks with a euclidean metric on the merged metal,
which the Rust writes and two tests hold to KLayout's answers on cases chosen by
what they tell apart, recorded from KLayout by a script (Decided 11).

The other way round, Python outside the package reads the lowering's own
helpers: the pictures' expansion reads `straight_runs` (82 lines), which became
canonical Rust beside the graph's crate, the crate `straight_runs`, called
through `_core` since step 10a; proof_soundness_test read
`array_rule.unspaced_arrays`, and native_access_test `cut_room.ranges`, each
assertion moved into a Rust test or rewritten to read the result.

## Side by side

The Rust stands in the lowering's package, as the rows' crates do; during the
port it stood beside the Python. The stages above each have crates, so that a
stage's MR rebuilds its crate and those above it. The crate `cpsat` wraps the C
ABI, and `lower` is a `rust_binary`. Whatever links `cpsat` builds in OR-Tools'
own configuration, through native.bzl's transition, a rule beside `native_test`
for a binary. Nothing of `_core` linked the new helpers until the swap, and
after step 2 the port edited no crate that `_core` linked: the lowering calls
only methods of `Rect` that `geometry::Rect` already holds and lists, step 2's
full run took the two copies that the helpers added to it (`facing_gap`,
`reach`), and the new helpers are crates of their own, which `_core` links since
step 10a. So during the port only the Rust's unit tests and the comparison
depended on the new crates; `bazel test //...` reran those alone.

Each module's unit tests are Rust, in a `_tests.rs` beside it as the rows'
crates have them, on one thread. They ran in every MR of the port with the
comparison. A Python test that tested a module directly gave its cases to the
module's Rust tests.

During the port, the lowering's crates were outside mirrored_test's scan, as
they copied the Python whole and the comparison held them to it; since the swap
the scan reads them, so that a copy of a value type's method in them fails the
build (decisions/layout_library.md, "A value type's data may be in both
languages, ...").

During the port, the Python lowering was the reference and changed only by
fixes. A fix to code already ported to Rust was made in Rust in the same MR, and
the comparison, whose Python side was then recomputed, showed both. Changes in
behaviour waited for the swap, so that each would be written once.

**Deferred until after the swap,** each to be written once, in Rust: a stated
order that the decide pass's differences rule out, and a decision's offsets by
row and by frame. They are step 12 of [lowering.md](../lowering.md).

## Comparing

**The requests.** The comparison read a full recording that MR 11.8's recorder
writes on demand, outside the source tree
(`//ic/framework_tests:lowering_requests_record`, run with `bazel run` and
`--output=<dir>`): every request that drawing the 59 block layouts makes, the
first, the drawing, the rooms and the needed rooms, one entry per layout; and
every request that the lowering's tests make, one entry per test, failing ones
included. So the failure paths were covered as the tests took them before the
Python white-box tests were deleted. It read the curated corpus too, which 11.8
checked in.

**The trace.** Comparing results alone would say nothing until the Rust was
whole. So each run of either lowering also wrote a trace, a stream of messages
(trace.proto), one event each:

- `assembled`: each pass's footprints (owner, layer, net, each edge's variable
  and offset) and its constraints' rows as assembled, before the discovery;
- `discovered`: what the discovery found (the vias' groups, the orders'
  candidates, the arrays' selection, the crossings);
- `model`: each `IntegerMetric` built: its variables in order, its rows (terms,
  bounds, reason, names, unit, source, axes, edges), the grid, the choices and
  the determined variables; and, apart from them, the work that it carries in
  from the metric before it, its bits, which `Constraints.settle` sets on the
  metric that settling its choices makes (`self.metric.work = old.work`), as the
  solve's budget spans them, 0 for every other metric, whether or not anything
  calls it, so that each side writes the event as the metric is built, with
  nothing held back until a later call;
- `solve`, `minimum`, `anchored`: each call's arguments, and its result or its
  failure. A failure with a conflict holds the conflict's fields, and the
  Python's its text too, which the failures' formatter renders from them; the
  Rust writes the fields alone, as it writes no text that the formatter renders,
  so the comparison filled each such failure's empty message of the Rust's with
  what the formatter renders of its own fields, and held each of the Python's to
  what its fields render, a fault of the comparison where it wasn't;
- `native`: each call of cpsat.h: the entry, a SHA-256 of each array's bytes,
  the budget's bits; the outcome, the level, the optima, a SHA-256 of the point,
  the rows, the work's bits, the conflicts and the solves;
- `drawn`: the realization's shapes by owner.

This was what steps 9 to 11 hashed, before and after each MR, to show that no
solve and no error moved (lowering.md, step 9's status), as messages rather than
hashes of Python's types and reprs, so that two languages wrote the same events
and a difference printed as text. Each step's Rust compared as far as it got:
past what it had ported it stopped, exit 3 with the trace so far (during the
port only), and the trace compared as a prefix. A pass was checked as soon as
its constraints were assembled, before any of its models was solved.

**The metric replayed.** The Python traces held every model and every call on
it, so the Rust metric was checked on its own before any pass was ported: it
built each `model` event's metric, set the work that the event carried in,
replayed its calls in order, and had to give each result and each `native` event
that the Python gave, the conflicts and their certificates among them. The work
is the only state that a metric takes from outside its constructor's fields: it
starts at 0 but where `settle` carries it, the count of its solves at 0, and its
cache of clearances (`_bounds`) empty, which the calls in order fill again as
the Python's did, a call that the cache answers making no `native` event.

**Where it ran.** The comparison was a program, run by name with `bazel run` on
a recording's directory, not a test, as the recording is outside the source
tree. For each request it ran the Python library, with a test-only hook that
patched it at import as steps 9 to 11's hashing did, so that the library's
sources stayed as they were, and `lower` with `--trace`; it compared the two,
event by event and then their results, and said how far each request got. It
kept the Python's traces and results beside the recording, with a digest of the
library's sources, and computed them again only where the digest differed: the
library changed only for fixes during the port, so the Python normally ran once
a recording. Each port MR ran the comparison, with the Rust's unit tests.
Drawing the 59 layouts took about 1,100 s of CPU, most of it the lowering's: the
Python paid its part once, and the Rust its own in each MR. Where the comparison
or step 10 measured the Rust's time, it built the Rust with `-c opt`, as Bazel's
default build doesn't optimise: on cut_room_test.py's mirror cases, at a load of
about 35 on 32 cores, the Python took 35 s of CPU, the Rust of the default build
12 to 17 s, and with `-c opt` 1.1 to 1.4 s.

**A process for each request.** The Python lowered each request in a process of
its own, as the Rust program does. CP-SAT's deterministic time, the work, which
the metric sums and holds to its budget (Exactness, "The work"), could differ in
its last bits with what the same process solved before, until a patch of
OR-Tools' (third_party/ortools/README.md, "A solve's work and the solves before
it on its thread"): a comparison that lowered request after request in one
process gave, on the full recording at 7c, one native event's work a unit in the
last place below what the Python gave of that request alone, which the Rust gave
too (supplies_test's abutting cell), and with the patch no work of the
recording's calls moves with what its thread solved before. The comparison kept
a process for each request, as the program does. So a pool of worker processes
made the Python's runs, each started anew (`spawn`) and lowering one request
before it exits, `--jobs` requests at a time on each side, 8 unless stated
otherwise, and the comparison printed its verdicts in the recording's order. The
workers held BLAS and OpenMP to one thread (ic/ledare/threads.py), as each loads
numpy anew, which took 3 s of CPU a process without and 0.2 s with. The cache's
key read how the runs were made, so that runs made in one process weren't read
as theirs. The comparison of the full recording, its Python's runs made again,
took about 5 minutes at 8 jobs, where the Python's runs alone took about 18 in
one process.

**The small suite,** for good, holds each program path with a readable input and
assertions that say what its result must hold and why: a decision's fields, a
conflict's rows, a room's gaps or a proof's lack. The tests that draw through
`Layout` stay, reading the result; since the swap they run the Rust through
lowered.py. The program's own tests and the Rust's unit tests hold its contract
and the paths that no small layout reaches. Step 9 audited the paths named by
corpus.py, including those its comment left to other tests, against these tests
and filled the gaps. The recordings aren't this suite: their source tests hold
the reasoning, and the curated corpus and its Python library-to-binary
comparison were deleted at the swap. The blocks' goldens still hold their
drawings.

## Exactness

- **No layout moves.** A step whose Rust differs stops, and finds why; no Python
  result is changed to let the Rust pass.

- **First in Python, where the Rust can't compute as the Python does** (step 2):

  - `array_rule._cut_distance` is `(dx * dx + dy * dy) ** 0.5`, libm's `pow`, in
    six comparisons with a whole space; each becomes a comparison of squares in
    integers. The distances that a reason prints (array_rule.py:405, the
    corners' at proofs.py:484, a float from KLayout's points) are rounded by
    Python's `round`, half to even, of a float; each is stated as an integer
    rule.
  - Python's sets iterate in an order that `PYTHONHASHSEED` sets for strs, and
    that CPython's table sets for ints and tuples of them, which the Rust can't
    reproduce. Tracing every iteration of the request's mappings and sets, while
    planning step 11, found no such order reaching a tie-break; the port needs
    more, the order of a model's rows and of a reason's words too. The library
    names sets on about 250 lines. Each iteration that reaches a model, a result
    or a reason is given a stated order.
  - `round(EQUAL_METAL * 10_000)`, a float, becomes an int constant.

- **In the Rust, as the Python computes:**

  - Python's `//` and `%` floor, Rust's `/` and `%` truncate: about 80 lines of
    the library divide by `//`, on coordinates that can be negative, and the
    ceiling idiom `-(-a // b)`. The crate `exact`'s `floor_div` and `floor_mod`,
    tested at every sign.
  - Python's `min` and `max` return the first of equal keys; Rust's `max_by_key`
    returns the last (graph_rows.py:329's `max(below, key=...)` ties two shapes
    that differ only in layer or y0). Sorts are stable, as Python's.
  - Python's dicts keep their order of insertion; Rust's `HashMap` and `HashSet`
    iterate in an order random per process. Where an iteration reaches output,
    an insertion-ordered map (`exact::Ordered`) or a `BTreeMap`.
  - Python's ints are unbounded, and a request's coordinates are any int64,
    which decoding takes. Arithmetic on them (sums, differences, doublings,
    midpoints, mirror images) runs in i128, which holds every such value of
    64-bit coordinates; products that can pass that, as of two spans (an area)
    or a squared distance, run in u128 or wider (cut_room's 256-bit pair of
    halves), and arbitrary precision where the Python uses `Fraction`:
    metric.py's certificate of a conflict's sum and its elimination within the
    box, up to 4,096 inequalities; what the Constraints give back, a path's
    length, a bound, a coordinate, is i128 too. A value narrows to i64 only
    where a 64-bit type takes it, and one derived from the request that passes
    it there is refused, in both programs, as the request's failure, a
    restriction of the input (decisions/authored_routing.md, "The lowering's
    requests and its results ... are messages ..."): a difference where the
    Constraints hold it, past the pinned variables' values and rounded to the
    grid (`add`), before they hold or drop it; a bound or a coefficient where a
    row of the solve is made (constraints.py's `kept_row`, the crate
    `constraints`' `row`), and again where the Constraints take rows
    (`transient`, its reflections, sums and choices); an access's bound where
    its record holds it, as its message does; and a width, a length or a
    rectangle before the rules' `_core` takes it (the wide metal's space, a row
    of cuts' count, a run's area's rectangles, a via's cuts' regions, a rail
    window's middle), or computes it past 64 bits (a metal's drawn space, its
    least spacing relaxed by the descriptor's percent, `_relaxed_held`). Each in
    words of the Python's that name the relation and the value. The solver's
    arrays and a message's fields take nothing past 64 bits then, nor geometry's
    64-bit `Rect`: a footprint's shape at the solve's coordinates
    (`Footprint::shape`) is refused, in both programs, where the shape takes it,
    at its first edge past them (step 8b), as 7b refused the shapes that the
    single-cut pass moves with its rows past them; before, the Rust faulted
    there where the Python's int went on to fail at its message or at the proof.
    The crates build with overflow checks (`-Coverflow-checks=on`), so that an
    overflow past those types faults rather than wraps. cpsat.h's own checks (a
    row that the box could overflow; an optimum compared in 128 bits) are
    shared. Rejected: i64 with overflow checks, which faults on decodable
    geometry where the Python's int goes on, as near either end of 64 bits. The
    elimination's `Fraction`s are whole throughout, as it only multiplies and
    adds whole coefficients and bounds, so the crate `certificates` computes it
    in `BigInt`, and the null space, which divides, in `BigRational`. No fixed
    width would do: a certificate's factors grow with the rows' count however
    small their coefficients, as a chain of 83 rows, each x at least 3 times the
    last, needs 3^81, past 2^127.
  - The decks' 32 bits: where the proof reads a net's merged metal as the decks
    do (proofs.py's `_cornered`), both programs refuse a layer's least width or
    space past the 32 bits in which KLayout takes a distance, and a rectangle
    grown by the larger of them, and by a nm at least, past the 32 bits in which
    it takes a coordinate, where KLayout's checks answer wrongly, raise or don't
    return. The refusal stays after the swap, where the crate `cornered` answers
    in 64 bits, as its reason is the decks' and GDSII's 32 bits
    (decisions/authored_routing.md, "The lowering's requests and its results ...
    are messages ...").
  - The arrays' raster: the closing's raster (array_rule.py's `_closing`, the
    crate `raster`) has as many squares as the arrays' reach against the grid
    that the cuts share asks, whatever their count; both programs refuse one
    past 10^9 squares before it is built (`_squares_held`), where NumPy raised a
    bare ValueError or would exhaust memory and the Rust's count overflowed,
    about 233 times the most that the full recording asks for
    (decisions/authored_routing.md, "The lowering's requests and its results ...
    are messages ..."); and then one that would grow its cuts by half a reach
    below 0, where NumPy raised a bare ValueError (a raster of fewer than no
    squares) or RuntimeError (a filter of no size) and the Rust panicked, as a
    reach that cancels the cuts' size where the cells that find cuts within it
    would be 0 nm across (`_within`), where both divided by zero. The reach's
    half is Python's floor division in both, as one below 0 may be odd. A raster
    that the reach doesn't size, which would drop the limit, waits for the swap.
  - A via's pads: `_core.via` computes them from the stack's figures, which a
    descriptor may give past what its sums hold; both programs refuse a via
    whose pads it could compute past the 64 bits of their area, by one bound
    that covers each of its sums rather than a copy of them, before it computes
    them (graph_footprints.py's `_pads_held`), where it panicked. The bound also
    refuses some figures that gave a result before, as a cut space of 2^62 nm at
    a via whose cuts fill a region.
  - Rectangles: Python's `Rect` refuses an empty one when it is made, a
    `ValueError`, and `geometry::Rect::new` checks nothing, as its callers'
    rectangles are Python's, already checked. So the program's decoding of a
    request checks each of its rectangles (`Rect::checked`), and where the
    lowering makes one that the Python's could refuse, the Rust makes it by
    `Rect::checked` and panics in the Python's words, as cut_room's cuts of a
    size of 0, which no PDK's cut has.
  - The statements' `unshielded_columns` on another net's column between a
    shielded column and its shield whose net's name or layer's holds a space,
    which a circuit's validation refuses of a net: the Python split its own
    description of the stretch by spaces and raised a bare `ValueError`, where
    the crate `statements` worded the problem as for any other net, and so drew,
    a program result that differed. Before the swap both refuse it, a
    `LayoutError`, in the same words, where the Python split (statements.py's
    `_with_a_space`), which the lowering reads in its drawing's check of shields
    (cuts.py's `_Shields`); the stretches are told apart as the Rust told them,
    by their kind and names, not their words.
  - A statement's values as a block gives them: since step 10a, Python's callers
    of the statements' checks call the crate `statements`, whose fields Python's
    dataclasses may hold of any type (`times=2.5`, `True`, a set, a coverage
    outside its set, a gap of one row, a cyclic list). The crate holds each
    value but an exact str, an exact int within 64 bits and a bool as the Python
    object (`Object`), which it reads through Python only where the Python's
    check read it, in its order: its repr, format, truth, iteration, length,
    `count`, `isinstance(x, tuple)` and comparison with a word, a Python
    exception raised by one raising as itself; and a refusal's text is the
    statement's own `str`. The cross-checks (`block_width_problem`,
    `spaced_from_shield`) compare statements, fields and nets by Python's `==`
    and `in`, through the binding, reading only the kinds that they read. The
    typed records are made of what the check read, each field read once, in
    Python's order. statements_messages_test held `_core` to the Python's former
    checks, kept as a test's oracle until 10c-B (statements_oracle.py), on about
    600,000 statements of every kind, their acceptance, words and exceptions,
    and their only differences were the recorded restrictions: a statement that
    passes the Python's check but that no record holds is refused by its own
    check after the Python's, in words of its own, as no message holds it: a
    spacing's `times` or a width's `nm` past the 64 bits that a statement's
    message holds, an order's `layers` that aren't names (or, not iterable, the
    TypeError of iterating them, as the Python's message of the statement raised
    it), a word of a set that equals the word by Python's `==` but is no str of
    it, and a str that doesn't encode to UTF-8 where a name is asked
    (decisions/authored_routing.md, "The lowering's requests and its results ...
    are messages ..."). A value that contradicts its field's annotation, or a
    value of a subclass of a built-in type that overrides its methods or depends
    on object identity, is read as the crate reads it, and its result may differ
    from the old Python's (the same entry): as a str subclass's own methods,
    which the crate calls where the Python's own check called them but where
    another statement's check reads its typed record doesn't; a `__class__` that
    an object claims, which `isinstance` reads and the crate's type checks
    don't; and the cross-checks' typing of the other statements of a call,
    below. Where the crate hands a Python operation a value that came from
    Python, it hands the caller's own object, an exact str's too, as the
    Python's check did. A statement that the Python's check passed and that no
    record holds still passes, as an `Alike` whose gap's `len` is 2 and whose
    iteration gives other than two names: the checks of others don't read it,
    and its message is refused as the Python's was. One known difference stays:
    `Layout.state` checks each statement against the others of its call
    (`block_width_problem`, `spaced_from_shield`), which read only the
    statements whose own checks pass, as only those type. So where a later
    statement of the call fails its own check, the call is refused in that
    statement's own words when its turn comes, where the Python reported an
    earlier statement's conflict with it:
    `state(widened("a", 600), widened("a", -1))` is refused as
    `width("a", -1): -1: a width is a whole number of nm, more than 0`, where
    the Python said that a is already -0.001 um wide. Both refuse; being exact
    would mean typing a statement that its own check refuses. Typing them runs
    each one's own check, which calls truth, iteration and, in a refusal's
    words, repr and format of a statement's values where the Python's
    cross-check didn't, and a cross-check's refusal writes the statements by
    their typed records' text: what differs of that is of the values that the
    general restriction above names.
  - `cut_room.places` refuses a shape, a cut or bounds off the grid with a
    `LayoutError`, which cuts.py's `contact_cuts` reaches where a shape that a
    cut lands on, another cut near it or the cut's size stands off the grid,
    and, since step 8a, cuts at a pitch, their size and the space between them,
    that isn't positive, where it would place them (`stacked`); the Rust returns
    each in the same words (`cut_room::Refused`). A result holds it as a refusal
    of the request (lowering.proto's `Refused`, of kind REQUEST), as the
    Python's, and any other `ValueError` is a bug's, no result: MR 11.7's binary
    exits 3.
  - A conflict whose text can't be written: its factors' excess past a float's
    range in um, which the text's head says (`_um`, an `OverflowError`), or a
    factor of more than 4,300 digits, which no message holds (the decoding
    refuses more) and its row's line writes (`str()`, a `ValueError` past
    CPython's limit). The Python failed as it wrote the text, when its
    `ConstraintError` was made, with a bare exception; the Rust, whose failures
    write no text, went on: it failed as it encoded a factor past the digits
    (`encoding::factor_text`, exit 3), but wrote an excess past a float's range,
    and where the lowering catches the error and goes on, as a room's search
    does, it went on where the Python stopped, a program result that differed,
    as the code reads. Before the swap both refuse such a conflict where its
    error is made, in the same words, the excess first, as the text reads it
    (metric.py's `Conflict.unwritable`, the crate `metric`'s `Error::of`), so
    that no error holds one: an `Unwritable` (metric.py's class, the crate
    `metric`'s `Error::Unwritable`), a refusal that ends the lowering there, as
    the bare exception did. Every handler that goes on from a refusal raises it
    again, as it raises a work limit again: the room's search (`lowest_room`,
    `_frames_room`, the crate `least_gaps`' `unsolved`) and the room's builds
    (`_discovery_crossings`, whose single-cut pass solves, and `_build` and
    `_single_room`, which don't; the crate `passes`' `room_failed`). The entries
    give it as the `LayoutError` in its words (passes.py's `_refusing`, the
    crate `passes`' `failed`), the result's `Refused` of kind REQUEST, exit 0,
    where the Python exited 3; a failed lowering's room that its refusal leaves
    unfound, the caller's, is said after the conflict, as for any failure of the
    room's request. No request of the full recording reaches it, nor any built
    for it: the cases are the conflicts' own, on each side of both bounds
    (conflict_test.py, conflicts_tests.rs, metric_tests.rs), and a chain of 72
    relations whose conflict says an excess of 10^315 nm, which the room's
    search meets, of rows stacked and of frames side by side (room_of_test.py,
    least_gaps_tests.rs), with the builds and the entries (room_of_test.py,
    lower_test.py, passes_tests.rs).
  - NumPy and SciPy: metric.py's arrays are the boundary's alone.
    array_rule.py's closing is a raster: `ndimage.minimum_filter1d` with zeros
    beyond the edge along each axis, and `ndimage.label`'s clusters,
    four-connected, numbered in the order that a C-order scan meets them, which
    `of` reads. The Rust numbers them alike: the crate `raster`, with
    `_narrow`'s scan of a cluster and the opening that keeps its cores.
  - The work: CP-SAT's deterministic time is a double, which the metric sums in
    the order of its solves and subtracts from its budget of 110 units, which a
    `Constraints` carries on to its next metric (`settle`). The same additions
    in the same order give the same bits, so the order of the solves is part of
    the result, not only of the trace.
  - Strings: Python orders strs by code point and Rust by UTF-8's bytes, the
    same order; the metric's columns are its variables sorted.
  - A length that a refusal says in um, `f"{nm / 1000:g}"`, of a value that two
    64-bit edges span, as a rail's height, passes 64 bits: the crate `exact`'s
    `true_divide_wide` divides it as Python divides ints, the float nearest the
    exact quotient.
  - A descriptor whose grid isn't positive: `Tech` checks none. A grid of 0
    divided by zero in both programs at the first rule that snapped or stepped
    by it, a bare ZeroDivisionError in the Python and a panic in the Rust, at a
    point that differed by request (a width's grid steps, the Constraints'
    rounding to the grid, a wire's width in whole grid steps), and one below 0
    grew a run's length for ever in graph_rows' `least_length`, or drew. Since
    step 8b both programs refuse it, as the rules' error in the same words,
    where the lowering builds its rules from the descriptor (`_rules`), before
    any event, a restriction of the input (decisions/authored_routing.md, "The
    lowering's requests and its results ... are messages ...").
  - The command line: `lower`'s contract is its documented forms
    (`lower [--trace=<dir>] <request> <result>`, `-` for stdin or stdout, and
    `-h`), which the Rust reads as lower.py's argparse does, a path as the
    system's bytes, UTF-8 or not. Beyond them it may read otherwise, a known
    difference that goes with lower.py at the swap: an empty file named `-1`
    given as the request, which argparse takes as a path, as it looks like a
    negative number (exit 1, the request of no kind), the Rust refuses as an
    option that it doesn't know (exit 2); and `--unknown -h`, which argparse
    answers with its help (exit 0), the Rust refuses (2).

- **Seeded cases.** A Python test that draws its cases from a seed comes over
  with the same seed and the same cases: the testonly crate `py_random` holds
  CPython's Mersenne Twister and its `getrandbits`, `randrange`, `randint` and
  `random`, held to numbers that CPython 3.12 drew, and a crate's tests read it
  rather than a generator of their own. During the port such a test also
  asserted the counts that the Python gave on the cases, which pinned them to
  the Python's. Keeping those counts after the Python's deletion would freeze
  its answers, so 10c-B removed them: a seeded test keeps its seed and its
  cases, and checks each case's result against a reference that the result's
  definition gives, written to read as obviously right (a mask's labels, a
  cluster's narrow parts and cores, a filter by every window, a fit by its
  geometry), or against a property that the result must have (a mirror image's
  places, a closing that holds what it closes), and asserts of the population
  only what is derived beside the assertion, as that the cases reach each
  outcome that the test reads.

- **Words.** A model's reasons and units are output, as a conflict quotes them,
  and the refusals' words too, which stay text (Decided, 10), and a failure's
  `detail`, which the statements' checks, canonical Rust after the port,
  compose. The Rust writes them as Python does, through `python_format`, and a
  statement's text as its class's `__str__` writes it. Where a text names a
  failure's class, as a room that couldn't be found names the failure that
  finding it raised (metric.py's `Unfound`) and a golden's error entry does
  (golden.py), the Rust writes the name that the Python's `type(error).__name__`
  gives: `LayoutError`, `UnspecifiedGeometry` or `Fault`, by the kind of the
  failure's message (lowering.proto's `Refused`), and the record's class for the
  others. The formats that the lowering's library and the canonical helpers
  write (statements.py's checks, cut_connections.py, abutment.py's `margins`,
  `cornered` and `straight_runs`, which write none but statements.py's):

  - `:g`, six significant digits, which `format_g` writes: a length in um,
    `nm / 1000` (placing.py's and statements.py's `um`, statements.py:838,
    graph_rows.py:664, proofs.py:257, 258 and 865 to 870); an area in um²,
    `area / 1e6`, a float division (keep_off.py:724 to 727 and 1177); a
    percentage, `EQUAL_METAL * 100` (keep_off.py:1152, statements.py:1068); and
    the budget and the work limit (metric.py:753 and 761);
  - `.3g`, three significant digits, which `python_format` lacks: a share of a
    gate's area in per cent (keep_off.py:1157, statements.py:1065 and 1067).
    Step 2 adds a `g` format of a given precision, with tests of its ties and
    its exponents against Python's;
  - `.3f`, its zeros and point stripped (metric.py:514, a conflict's lengths),
    which `format_fixed` writes;
  - `!r` of strs, and of tuples and lists of strs and ints (statements.py's
    problems, widths.py:115, spacings.py:184, keep_off.py:326, proofs.py:166,
    passes.py:296, array_rule.py:631), which `repr` and its composition write;
    no float's repr or `str`, and no `%` format;
  - Python's `round` of a float distance, half to even (array_rule.py:405,
    proofs.py:484), which step 2 replaces by an integer rule.

  statements.py's `unequal_shares` compares shares, float quotients, by their
  spread against `EQUAL_METAL + 1e-12`; the Rust computes them by the same IEEE
  operations in the same order.

- **The solver.** The same cpsat.cc, compiled in the same configuration. The
  Python linked it into an extension and the Rust into an executable; the
  comparison's `native` events showed that each call gave the same point and
  work. The Rust reaches it through one trait of three calls (`minimize`,
  `solve`, `narrow`), so that another backend could stand in later.

## Steps

Each step was an MR, or a few. Steps 2 and 10a to 10c changed Python and ran the
full suite; each other ran the Rust's unit tests and the comparison, and nothing
else of `//...` reran.

01. **This proposal,** and the records that it changes first:
    decisions/layout_library.md's "The layout's geometric core moves to Rust in
    stages, ...", which rejects a core ported beside Python and switched whole,
    says why the lowering is ported so (Not chosen, below), and that its entry
    is a program on messages; rows_in_rust.md's open question on the rest of the
    core, which put the lowering behind the same extension, points here; and
    lowering.md links here.

02. **Exact arithmetic and stated orders, in Python,** as Exactness lists; the
    two copies on `geometry::Rect` that the helpers need, listed and tested; and
    in `python_format`, which `_core` links through `tech` and `geometry`, the
    formats that the lowering and the canonical helpers write that it lacks
    (Exactness, "Words"), with Rust tests that hold them to Python's: so that
    the port edits no crate of `_core`'s after it. No golden moves, and every
    solve's model and every error's message and room, hashed before and after as
    in steps 9 to 11, are the same, also with another `PYTHONHASHSEED`, a
    difference naming a set of strs that reaches a model. About 100 to 300
    lines.

    Status: done. The arrays' rule compares cuts' distances as squares
    (`Rect.squared_distance`, whose Rust copy is listed). The distances that an
    array's reason and a `Corner` give round by `placing.rounded_root`, with a
    copy in the crate `placing`. Each integer form is exact. It equals the float
    form that it replaces for every distance and space below 2^25 nm; past that,
    where no layout reaches, the float's can differ, and placing_test shows a
    case of each beside the bound. The same metal's tolerance is an int,
    `EQUAL_METAL_PARTS`, in statements.py and in the crate `statements`. Each
    set whose order reached a model or a result has a stated order: the frames'
    room's alignment rows, in the rows' order (least_gaps.py), and the vias that
    the arrays' rule holds apart from cuts drawn before, by their pairs' vias
    sorted (`Clusters.before`). Those that reach nothing today are stated too: a
    component's nets, a crossing's kinds of pads and a via's landed layers,
    sorted. Of the helpers, which the survey found order-safe on their callers,
    `given_layers` sorts a set that a block gives, and `unshielded_columns`,
    `gates` and `fingers.channels` take sequences, so that ty refuses a set.
    `geometry::Rect` gains `facing_gap` and `reach`, listed copies held to
    connectivity.py's and abutment.py's, and `python_format` gains Python's
    `.{precision}g` (`format_general`), to 100 digits. Every solve's model and
    every room and error is the same, record for record, at `PYTHONHASHSEED` 0
    and 1, hashed on main and with the change on a main of the same Python.

03. **CP-SAT from Rust.** A C ABI over cpsat.h (`Minimize`, `Solve`, `Narrow`,
    the spans as pointers and lengths, the result in buffers that a call frees),
    the crate `cpsat` safe over it, and the rule that builds a Rust binary in
    OR-Tools' configuration. Its Rust tests solve metric_corpus.binpb as
    recorded (its verdicts, optima and conflicts) and cpsat_test.py's cases.
    `_cpsat.so` was unchanged in this step, so nothing else reran. About 150
    lines of C++, 400 of Rust, 60 of Starlark. Status: done. cpsat_c.h and
    cpsat_c.cc, whose calls catch every exception of their C++, and answer that
    it raised, allocating nothing, so that none unwinds into Rust; the crate
    `cpsat` (cpsat.rs); and its 33 tests (cpsat_tests.rs), which `native_test`
    runs in OR-Tools' configuration, among them every call on
    metric_corpus.binpb held to what the Python binding gave, the work to its
    bits (metric_expectations.txtpb, which metric_expectations_update writes),
    and each call's C++ made to raise std::bad_alloc by a test allocator
    (cpsat_c_testing.cc). Lint's own configuration builds OR-Tools' C++ as
    C++17, which it doesn't build in, and a test's clippy check reads what it
    links, so `native_clippy` (third_party/ortools/native.bzl) checks such a
    test in OR-Tools' configuration for `--config=lint`, as every later crate of
    the lowering's that links the solver will be checked. The rule for a binary
    comes with the first, `lower`, in step 4.

04. **The comparison:** trace.proto; the Python's hook, test-only; `lower` in
    Rust, which then decoded a request and stopped (exit 3); the comparison's
    program and the replay's runner, on MR 11.8's curated corpus and on a full
    recording that 11.8's recorder wrote. It compared empty prefixes, and showed
    the comparison failing where one event of a Python trace was changed by
    hand. About 1,000 lines of Python, 300 of Rust. Status: trace.proto and the
    Python's hook (tracing.py, which patched the library at import, its sources
    unchanged) were added, with a runner that wrote the traces of the requests
    that drawing the picture fixtures made (trace_fixtures), written before
    11.8's recording, which records the requests of every layout and of the
    lowering's and the pictures' tests
    (`//ic/framework_tests:lowering_requests_record`); tracing_test held the
    hook to every kind of event and every request. The metric's replay
    (`replay`, a binary in OR-Tools' configuration, run with `bazel run` on
    traces) built each `model` event as the crate `metric`'s metric and compared
    each call's result and native calls with the Python's. The Rust `lower` was
    added too, `:lower_rust` until the swap (lower.rs, in OR-Tools'
    configuration): lower.py's command line, exit statuses and atomic write,
    `--trace=<dir>` beside them; it decoded a request, refused a malformed one
    in lower.py's words, began its trace and stopped,
    `lower: <entry> not yet ported`, exit 3. So was the comparison (compare.py,
    `bazel run` on a recording's directory), which lowered each request both
    ways, the Python through lower.py's `lowered` within the hook's recording,
    and said of each whether it was the same (a bug's both ways among them, each
    Rust trace the Python's up to it), malformed both ways in the same words,
    not yet (the Rust saying that alone, and each of its traces so far the start
    of the Python's of its place) or different; it kept the Python's runs beside
    the recording, each with a digest of its request, in a directory by the key
    of the library's runfiles, which a run held under a lock as long as it ran,
    removing another key's that no run held. compare_test ran it on the curated
    corpus and changed a trace's event and a result by hand. On the full
    recording of 51 layouts and 346 tests, 2,262 requests, every one was not yet
    (1,566 first requests, 577 drawings, 96 rooms and 23 needed rooms), none
    malformed or different; the Python's run took about 18 minutes and its cache
    1.4 GB, which a second run read in seconds. The hook and comparison were
    deleted in 10c; the Rust metric's replay remains.

05. **The model and the metric,** about 3,240 lines of Python: placing, rows,
    request, results, graph_order, constraints (the differences, Bellman-Ford's
    predecessors, the positive cycles and their periods) and metric (the levels,
    the narrowing, the certificate, the box's elimination, the anchoring). It
    compared every model of the recording by replay. Its Rust tests take
    constraints_test's, conflict_test's and metric_test's cases, and
    metric_cases.txtpb. Two MRs, the metric then the constraints. Status: the
    metric is in, the crate `metric`: `IntegerMetric`, its arrays, its calls
    (`minimum` and its cache, `anchored`, `solve`), its conflict and its
    failures as data, the solver a parameter (`Native`, `Traced`, or a test's),
    its tests metric_test's and conflict_test's cases of a metric's own rows,
    and metric_cases.txtpb's. A conflict's text, which its fields render, waits
    for the failures' formatter. The constraints are in too, the crate
    `constraints`: `Constraints`, its differences, rows, choices and transient
    rows, its checks, paths and solves, and `settle`'s carried work, on the
    crates `differences` and `metric`; it reads nothing of placing.py, rows.py
    or graph_order.py. A probe, not kept, found it giving the Python's edges,
    rows, values and failures on 2,989 seeded sequences of its calls. Placing
    and the rows' records are in too, the crates `placing` (footprints, a wire's
    width, the solve's extent) and `lowered_rows` (rows.py's records and what
    they say of their pins, gaps and frames, through the placement's crate
    `placed`). Their shapes are the crate `shapes`, cell.py's `Shape` with its
    source, which compares and hashes without it, as the Python's does. The
    requests are in too: the crate `request` (request.py's `Circuit`, `Placed`,
    `Request` and `Drawing`, the descriptor, the module and the graph their
    messages) and the crate `results`, the decision (results.py's `Decision`,
    `Clusters`, `CutChoice`, `Crossing` and `Discovery`, with via_choices.py's
    `way` and `every_way`), decoded from lowering.proto's `Request`, `Drawing`
    and `Decision` by the crate `messages` (messages.py's, rows_messages.py's
    rows and graph_messages.py's refusals), each refusal the Python's words and
    the first that it meets; and graph_order, the crate `graph_order`. The
    decoders' own tests write each kind of refusal's words; another holds the
    decoding to the Python's on the same messages, which the build writes: the
    hand-written drawing request and rows, as written and as each edit of
    message_edits.py, the table of messages_test and rows_messages_test, leaves
    them. A probe, not kept, found the first request's decoding giving what the
    Python gives on every picture fixture's first request on both PDKs. The
    room's request, the conflict, the room and what a drawing drew are in too:
    `request::RoomRequest`, the room's and the drawing's records in `results`,
    and their decoding in `messages`, held alike to the Python's, the
    hand-written room's request, room and drawing's result edited; `Conflict`,
    its rows and `Held` are the crate `conflicts`, which `metric` re-exports, so
    that the decoding links no OR-Tools. The failures are in too, the crate
    `failures` (each of lowering.proto's `Failure`s by its fields), decoded by
    `messages`' `error_of_message`, held alike, the hand-written failure edited
    into each kind. A failure raised again renders its text, so the decoding
    refuses, the Python's as the Rust's, a conflict whose text can't be written:
    its factors' excess past a float's range in um, or a choice's binary whose
    option the text numbers without the option's number (metric.py's
    `option_number`); a room's conflict too, where a text describes it. The
    encoders are in too, the module `encoding` of `messages`: a decision, a
    conflict, a room, what a drawing drew and a failure as their messages, each
    the bytes that messages.py writes of the same value, held to them on every
    message of the tables that the decoding takes; a conflict's factor of more
    than 4,300 digits is refused before it is written, in the Python's words,
    the program's exit 3 in both. The failures' formatter comes next.

06. **Reading and assembly,** about 4,320 lines: reading, graph_rows,
    graph_footprints, via_rows, via_choices, spacings and widths, with what of
    cuts, open_orders and proofs the assembly calls, and what of row_places,
    proofs, open_orders and least_gaps the reading and the passes' preamble call
    (row_places' `anchored`, `shape_frames` and `free_rows`, proofs' `checked`,
    open_orders' `stated_orders` and least_gaps' `stated_alike`), each in the
    crate of its module, which step 7 completes; and the helpers that they read,
    the statements' checks, `cut_connections`, `margins` and the copies, about
    900 lines of Python. It compared each pass's `assembled` event, and the
    metric's events before it. Three MRs, each reporting the comparison's counts
    over the full recording: 6a, the passes' preamble and the reading; 6b,
    via_rows, via_choices and the rest of graph_rows (the lanes and the
    accesses' bounds); and 6c, graph_footprints' `assembled`, with what of cuts,
    open_orders and proofs it calls, whose mark is the first `assembled` event
    equal everywhere. Status: spacings and widths are in, the crates `spacings`
    and `widths`, on graph.proto's messages, the request's few fields that they
    read their arguments. 6a is in too: the crates `passes`, `reading` and
    `graph_rows` (its runs, tracks and joined vias, and the `Track` that the
    widths read), and `proofs`, `row_places`, `open_orders` and `least_gaps`
    with what the reading and the preamble call. A first request, a failed
    lowering's room and the room that a request needs run their preamble and
    their first pass's reading in the Python's order, and stop where the
    assembly begins; a drawing request stops at its start, as its preamble
    places the pins and objects again with the rows (`moved_again`, step 7).
    `lower` writes the failure that it meets on the way as its result, in the
    Python's words, and no room where the Python's room entries catch a refusal
    of the reading. A spacing's `times` whose distance passes 64 bits, which
    stopped both at `least_spacing`'s snap to the grid (the Python's
    `Tech.snap_up`, whose `_core` takes it as an i64, raising a bare
    OverflowError, the bug exit), is refused, as decided, in the Python
    explicitly before its snap (spacings.py's `spaces_asked`), a LayoutError in
    its own words, at the first spacing and metal where `times × space` passes
    `(2^63 − 1) // grid × grid`, the most that the snap holds; the Rust refuses
    it by the same condition before `least_spacing`, in the same words. Tests on
    sky130A and gf180mcuD pin both sides of that boundary and a `times` of 2^62
    in both programs. The reading's other bare exception on a decodable request
    is refused alike in both: the frames' first frame of no row where the solve
    decides the frames (row_places.py's `_frames_free`, a `max()` of nothing, a
    ValueError). And the reading restricts its input anew, in both programs: it
    refuses a rail taller than 2^63 − 1 nm that a segment continues (proofs.py's
    `_continuing`), which raised nothing before: the Python's int carried the
    rail's height on as the segment's width, a length that no wire's width, nor
    any message, holds (decisions/authored_routing.md, "The lowering's requests
    and its results ... are messages ..."). On the full recording, of the 46
    first requests that the Python refuses before any event, the 44 that the
    reading or the preamble refuses are the same, and the 2 that the assembly
    refuses, graph_orders' (`_orders`) and `unstacked`'s (`_joins`), are not
    yet, 6c's. 6b is in too, before 6c, whose assembly calls it: the crates
    `via_choices` and `via_rows`, the rest of `graph_rows` (the accesses' bounds
    in their lanes, the correspondences, the orders' differences, the anchors,
    the unstacked landings, the cell's edges, the runs' least lengths and the
    reaching ends' pulls), proofs' `proven` and `separated`, sides' `NearPair`
    (the crate `sides`, which step 7 completes), and the routing IR's own small
    methods that the crates read (the crate `routing_ir`: graph.py's
    `horizontal`, orders.py's `axis`, `edges` and `labelled`, transforms.py's
    `transformed_side`), copied as Decided 03 allows. The crates that state
    relations, through the crate `constraints`, build in OR-Tools'
    configuration, and so the reading and the passes, which read them. Nothing
    but their tests calls them yet, so the full recording's counts are 6a's.
    Their tests' answers are the Python's, from a probe, not kept, which held
    them to the Python's on 971,964 calls recorded from the curated corpus' and
    the full recording's lowerings, every one alike, and on 19,397 seeded cases,
    alike but for 273 of `reach` whose Python raised a bare KeyError of a
    reaching end that ends no segment, which the reading refuses first, where
    the Rust panics. A difference's distance and a row's terms stay exact until
    a Constraints or a row of the solve takes them, whose 64 bits refuse, in
    both programs, a value derived from the request that passes them there
    (Exactness): the Constraints take each distance, total and bound exact and
    check it where they would hold it (`add`, `reflected`, `summed`, `one_of`,
    `transient`), the rows are made by a check of theirs (constraints.py's
    `kept_row`, the crate `constraints`' `row`), and the differences' paths and
    the Constraints' bounds and coordinates are i128. The access's bound is
    checked where its record holds it, and 6b's widths, lengths and rectangles
    that the rules' `_core` takes (the wide metal's space in an access's lane
    and in an order, a row of cuts' count, a run's area's rectangles) before it
    takes them, each a refusal in the Python's words where the Python raised a
    bare OverflowError; past_64_bits_test and the crates' tests hold each on
    both sides of its boundary, and the cases where the Rust had narrowed sooner
    than the Python: two orders of fixed objects at either end of 64 bits, one
    held whatever the coordinates, which the Python dropped, and a near pair's
    side relaxed past 64 bits, whose row the Python dropped. The trace writes a
    value that the Constraints give back past 64 bits, as an anchored path's
    length, and a footprint's edge past them, in decimal (trace.proto's
    `Term.wide`, `Expression.wide`), so that a recording under the hook raises
    what the lowering raises without it; and every crate of the package, its
    libraries', binaries' and tests', builds with overflow checks, through the
    package's own Rust rules (rust.bzl), which its BUILD.bazel loads in place of
    rules_rust's. Three requests that raised a bare exception in 6b's code are
    refused, in the Python explicitly and in the Rust alike, in the same words,
    where the cell's edges read them (graph_rows.py's `edges` and
    `_frames_edge`): a frame of no row where frames stand side by side (an
    IndexError), a frame none of whose shapes is drawn before the routing where
    the cell abuts, and a request's extent of the shapes drawn before the
    routing with no shape where it abuts (each a `max()` of nothing, a
    ValueError). 6c is in too, which meets step 6's mark: graph_footprints'
    `assembled` (the crate `graph_footprints`), with cuts' `matched_vias` (the
    crate `cuts`, which step 8 completes), open_orders' `held_orders`, proofs'
    `native_joints`, the routing IR's equality of two orders (`same_order`, in
    `routing_ir`), and the trace's `assembled` event (the crate `traces`). A
    first request, a failed lowering's room and the room that a request needs
    run their first pass's assembly too, and stop after its event, where the
    discovery begins (step 7); `lower` writes each event to the trace as it
    happens. On the full recording, the 2 first requests that the assembly
    refuses are the same, and every request that reaches it has its first
    `assembled` event equal: of its 2,262 requests, 46 are the same, 0 differ, 0
    are malformed, and of the 2,216 not yet, the 1,639 first requests and rooms
    each have their first event the same, and the 577 drawing requests stop at
    their start. The assembly's test holds the Rust's to what the Python's gives
    on the same edits, which assembled_cases.py, testonly, writes in the build,
    as message_cases.py writes the decoding's; the other tests' answers are the
    Python's, from a probe, not kept. Another, not kept, held the Rust
    `assembled` to the Python's on every one of its 4,639 calls recorded from
    the curated corpus' and the full recording's lowerings, by the SHA-256 of a
    text of all that it gives and sets in its reading. Three things that raised
    a bare exception on a decodable request, or would pass 64 bits where the
    rules' `_core` takes them, are refused in both programs, in the same words:
    an access from a pin of the routing whose landing names no node (proofs.py's
    `native_joints`, a KeyError), in the words of the accesses' bounds, which
    meet it after; a via's regions past 64 bits, which a width's arrays may
    give, before the rules' `via` takes them (graph_footprints.py's
    `_regions_held`); and a rail window's middle past 64 bits, before
    `snap_down` takes it (`_window`).

07. **Discovery, orders and proofs,** about 5,450 lines: row_places, least_gaps,
    keep_off, array_rule, open_orders, proofs and sides, with `cornered` and its
    recorded answers from KLayout; of row_places, proofs, open_orders and
    least_gaps, what step 6 didn't bring (`anchored`, `shape_frames`,
    `free_rows`, `checked`, `stated_orders` and `stated_alike` came with 6a, and
    proofs' `proven` and `separated` and sides' `NearPair` with 6b, in their
    modules' crates). It compared each `discovered` event and every model and
    solve of the single-cut and decide passes; `finish` calls the Rust
    `cornered` since step 10a (Decided 11). It brings three things of step 8's
    modules too. realization.py's fills (`filled` and its helpers) come with it,
    as the decide pass reads the single-cut pass's drawing with its fills. The
    rooms (least_gaps' and passes.py's `room_of` and `needed_room` with their
    builds) come with it too, as they need nothing else of step 8. And each
    module's checks that only the drawing calls (array_rule's `check_clusters`
    and the test-only `unspaced_arrays`, keep_off's `check_kept_off`, proofs'
    `check_single_cuts`) come with their modules, held by unit tests and
    recorded calls, so that step 7 completes its seven modules. Four MRs, each
    with its mark on the full recording:

    - 7a, the single-cut pass's discovery and solve, of stacks and frames:
      row_places' `discovered` and `rows_in_solve`, least_gaps' `held_alike`,
      the rest of open_orders, proofs' `held`, `holding`, `one_conductor` and
      `facing`, keep_off's empty path, the passes' discovery and solve without
      choices, and the trace's `discovered` event. Every request without the
      keep-off has its single-cut pass's `discovered` event and its solves
      equal, and stops at the fills; those that fail before them are the same;
    - 7b, the single-cut pass's fills and proof, and the rooms: the single-cut
      pass is equal whole, the decide pass's `assembled` event too, and every
      room without the keep-off is the same;
    - 7c, the decide pass and its decision, and the draw pass up to its cuts:
      array_rule, the rest of sides and row_places, and the passes' decision and
      drawing request. Every decision without the keep-off is the same, and
      every request that draws is equal up to its cuts;
    - 7d, the keep-off, keep_off whole. Its requests reach as far as the others:
      only the requests that draw are not yet, each equal up to its cuts.

    Status: 7a is in: row_places' relations of the rows in the discovery problem
    and in the solve, of a stack and of frames side by side (`discovered`,
    `rows_in_solve` and what joins the solve after the discovery), least_gaps'
    `held_alike`, open_orders whole, proofs' `held`, `holding`, `one_conductor`
    and `facing`, keep_off's matched groups that ask for no unrelated
    conductors, the crossings that it takes and its path where nothing asks for
    it (the crate `keep_off`), and assembly.py's `lower` through a pass's
    discovery and its solve without choices (the crate `assembly`: `_discovery`,
    `_orders_opened` but the arrays' selection, `_bounds_by_option`, `_decide`
    and `_solved`); and the trace's `discovered` event, with a solver that
    writes each metric's events as they happen (`traces::Recorder`), which the
    metric tells of each metric built and each of its calls. A first request and
    the room that a request needs run their single-cut pass to its solve,
    settled, and stop at its fills; a failed lowering's room builds the
    single-cut pass's constraints twice and stops at `reported`. Refused in both
    programs, in the same words, where the Python raised a bare exception on a
    decodable request: the frames' alignment that can't be read (rows.py's
    `Rows.aligned`, which 7b's `_frames_room` reads too: a frame of no row, a
    KeyError; one of which a named alignment names no row, an IndexError; a
    named row of another frame, a StopIteration); two statements of one row's
    latch-up limit, the later of fewer steps, which share a choice
    (`_stepped_limits`, an IndexError); the distance by which frames may stand
    nearer than placed past 64 bits, before `facing` takes it (`_frames_apart`,
    an OverflowError); a frame's shape that `facing` can't read, checked before
    it as it reads them (one owned by another frame's row, a StopIteration; one
    of no row and no edges, an AssertionError; one empty between its edges where
    the rows stand, a ValueError), and frames whose shapes `facing` would
    compute past 64 bits, where its `_core` panicked (pyo3's PanicException,
    which lower.py then took for a malformed request's exit, and now takes for a
    bug's, exit 3): each shape's edges where its rows stand, as `facing` reads
    them, exactly, and its sums across by a bound from the two frames' extremes
    that covers each of them, as stating them exactly would copy `facing`'s
    pairs (`_readable`, `_within_reach`); and a shape drawn before the routing
    wider than 2^63 − 1 nm, before the rules take its width
    (`_order_candidates`, an OverflowError). On the full recording, of its 2,262
    requests, 73 are the same, 0 differ, 0 are malformed, and 2,189 are not yet:
    each first request, room and needed room that asks for no keep-off stops at
    its single-cut pass's fills, or at `reported`, every event before them the
    same; the 83 that ask for the keep-off stop at it, and the 577 drawing
    requests at their start. A probe, not kept, held the Rust single-cut pass to
    the Python's on the 1,798 calls of it recorded from the curated corpus' and
    the full recording's lowerings, by the SHA-256 of a text of its Constraints,
    its solve and its orders, or of its builds or its failure: 1,723 the same,
    and 75 the keep-off's, not yet.

    7b is in too: realization.py's fills (`filled` and its helpers: the native
    joins and notches, the pads joined on a run, the native ends, and the gaps
    between two shapes that the proof takes as one conductor), the crate
    `realization`, which step 8 completes; proofs' `lacks`, with `_cornered` on
    the crate `cornered`, `_unfilled` and `_check_separation`, and
    `check_single_cuts` with `_targets`; assembly.py's realization of a pass
    that draws nothing (`_moved_with_rows`, `_filled_and_proven` and Dried's
    `FirstPass`); the passes' `_choices_of` and the decide pass as far as its
    assembly; and the rooms whole, least_gaps.py's `reported`, `lowest_room` and
    the frames' room, and passes.py's `room_of` and `needed_room` with their
    builds, each of which carries what its accesses' bounds read, owned
    (graph_rows' `OwnedLanes`), as a room makes them again with the rows free. A
    first request runs its single-cut pass to what it would draw and the choices
    that it finds, and its decide pass to its `assembled` event, and stops at
    the arrays' selection (7c); a failed lowering's room and the room that a
    request needs run whole. Refused in both programs, in the same words: each
    width that the fills and the proof give the rules past the 64 bits in which
    they take it (`_pad_joins`, `_facing_pairs`, `_native_end`, `_unfilled`,
    `_check_separation`, with placing's `wide_space`, graph_rows' moved); a
    shape, a pin or an object that the single-cut pass moves with its row past
    64 bits (`_moved_with_rows`), a new restriction of the input; a net's metal
    past the decks' 32 bits, as Exactness says (`_cornered`); a room's gap past
    the 64 bits in which its message holds it (`_gap_held`); and an access's
    window that its bar no longer covers where the single-cut pass moves the
    rows (`_native_joins`, a `max()` of nothing, a ValueError). A fix: the
    frames' room reads an empty `stated`, which the decoding takes, as every gap
    pinned (`_frames_held`, `_frames_gaps`), as the passes and `lowest_room`
    read it, where the Python raised a bare ValueError; no recorded request
    reaches it. The proof reads how far two shapes face each other by a copy of
    connectivity.py's `facing_gap` of the lowering's own (placing.rs's), whose
    common extent across the gap stays exact, as Python's int, where
    `geometry::Rect::facing_gap` narrows it to 64 bits and panics past them: a
    wire and the metal of its net 100 nm beside it, facing along more than 2^63
    nm, reach the decks' 32-bit refusal in both programs, and a room finds none.
    On the full recording, of its 2,262 requests, 185 are the same, 0 differ, 0
    are malformed, and 2,077 are not yet: each first request that asks for no
    keep-off stops after its decide pass's `assembled` event, every event before
    it the same (1,439); 104 of the 119 rooms are the same, and the 15 others
    ask for the keep-off; 8 more first requests are the same, the refusals of
    single cuts that the single-cut pass's drawing reads; and the drawing
    requests stop at their start.

    7c is in too: array_rule whole, the new crate `array_rule` (the decide
    pass's selection, `selected` with `_array_rule` and `_arrays_near`, on the
    crate `raster`; `check_clusters`, which the drawing calls, and the test-only
    `unspaced_arrays`, held by unit tests); sides whole (the crate `sides`:
    `near_sides`, the pads that a room brings near other shapes, and
    `side_choice`); row_places' decision's gaps (`gaps_at`, `frame_gaps_at`),
    `moves` and the drawing request's pins and objects moved again with the rows
    (`moved_again`, `_moved`, `_strays`); assembly's `_near_pairs`,
    `_chosen_pads` and `_decided`, and the draw pass's sides; and passes.py's
    `_lower_cut_choices`, `_lower_decided`, `_draw_pass` and `_decision`, and
    `drawing`'s preamble. A first request runs its decide pass to its decision,
    or, where it leaves every row where it stands, its draw pass, and a drawing
    request its draw pass, each through its fills and its proof, Unproven where
    the proof lacks a separation, and stops at its cuts (`contact_cuts`, step
    8). Refused in both programs, in the same words: a shape's width that the
    pads' sides give the rules' wide metal past the 64 bits in which they take
    it (`_near_pair`, a bare OverflowError before); a decision's gap past the 64
    bits in which its message holds it (`gaps_at`, `frame_gaps_at`), as a room's
    is; a pin or an object that the drawing request moves again with its row
    past 64 bits (`_moved`), a new restriction of the input, as 7b's
    `_moved_with_rows` is; a pass's selection's gap a grid step past a cut
    layer's arrays' reach past the 64 bits in which its message holds it, where
    the discovery holds it, once the orders that read it are stated, whose
    differences the Constraints refuse first (`gaps_held`; before, the trace's
    message raised a bare ValueError as it took it, and the Rust overflowed);
    and a member of a drawing request's decision's choices that names no via of
    the graph (`_members_checked`, a bare KeyError before). The arrays' rule
    computes its sums of the descriptor's reach, size, space and grid exactly,
    as the Python's int, so that both programs meet the same refusal. On the
    full recording, of its 2,262 requests, 805 are the same, 0 differ, 0 are
    malformed, and 1,457 are not yet. The same are 552 decisions, 149 failures,
    68 more than 7b's (65 first requests', the draw pass's Unproven among them,
    and 3 drawing requests' conflicts), and the 104 rooms. Every drawing request
    that asks for no keep-off (552) and every first request that draws (822: 88
    whose decide pass draws, as nothing is open, and 734 whose draw pass does)
    stops at its cuts, every event before them the same; the 83 that ask for the
    keep-off stop at it. One of those first requests, supplies_test's abutting
    cell, differed while the comparison lowered every request's Python in one
    process ("A process for each request").

    7d is in too: keep_off whole, the crate `keep_off`. It covers the gates that
    the statements of the same metal and the matched groups that ask for no
    unrelated conductors hold the routing's metal off (`kept_off`), the choices
    that keep each shape off them, propagated in rounds as the Python propagates
    them (`_propagated`, with the conflicts that it explains), the crossings of
    a group's gates that its share of MP.10's 1 % lets the routing make, with
    their budgets, and equal coverage's places and shares. With them comes
    `check_kept_off`, which the drawing calls (step 8), held by unit tests and
    recorded calls. The areas are exact, as the Python's int (`BigInt`). A
    request that asks for the keep-off now runs as far as one that doesn't: a
    first request to its decision, or its draw pass to its cuts; a drawing
    request to its cuts; and its rooms whole.

    Refused in both programs, in the same words, where the Python raised a bare
    exception on a decodable request, each exactly where it raised:

    - a crossing's place, between two points where its edges meet a gate's,
      narrower than the grid (`_places_stated`, a ZeroDivisionError);
    - a row's constant off the grid (`_relative`, an AssertionError), in words
      that name what the request has off the grid: the edges of a group's gates
      that the routing crosses, whose share of MP.10's 1 % is then off it
      (`_budgets`), or a row pinned off it under a crossing whose place nothing
      bounds (`_crossing_stated`);
    - each member's gates less than a grid square in all (`_shares_held`,
      `gcd(0, 0)`, a ZeroDivisionError);
    - an area under a gate past the 128 bits in which the rules' `_core`
      measures it (`union_area`'s OverflowError, `_union_held`), in the
      discovery (`_intent_gates`, `_covered_equally`) and in the drawing's check
      before `statements.unequal_shares` measures the shares, in its order,
      which the Python measures by the gate's halves where the gate's own area
      passes them.

    Each took no result away: it replaces a bare exception, so a request that
    met it gave none; where a room's search catches a refusal and goes on
    (`except LayoutError`), both programs go on alike. Two values pass 64 bits
    only where a message takes them, and are refused there, never sooner: a
    crossing's band, which the lowering holds exact (results' `Band`, and
    trace.proto's `Crossing` in decimal past 64 bits), refused where a decision
    holds it (`passes._decision`) and where a failure does (messages.py's
    `failure_of`), where the result's message raised a bare ValueError before,
    while a first request's draw pass takes its decide pass's crossings
    unrefused; and a conflict's bound, a difference of a choice's option in grid
    steps, less one, past them only at their least, on grids of 4 nm or less,
    refused where the failure holds it, so that a room's search, which reads
    only a failed lowering's crossings, reads them as before. The drawing's
    check takes gate areas of any size, as the Python's int: the crate
    `statements` computes the shares exactly (`shares`, `covered_area`, the
    quotient of two ints as Python divides them), as nothing on the wire holds
    them to 64 bits.

    Bare exceptions that no decodable request reaches stay as they were: two
    statements of one name (the graph's decoding refuses it first); `_bands`'
    assertion (a gate's bottom and top move with one row by construction);
    `_Rounds.explained`'s `next` (the round's cached closure rules the option
    out again); and `_shares_held`'s share of a member of no area (the member's
    covered area is 0 too, and both members of none are refused first).

    On the full recording, of its 2,262 requests, 851 are the same, 0 differ, 0
    are malformed, and 1,411 are not yet. The same are 574 decisions, 22 more
    than 7c's, 158 failures, 9 more (first requests' conflicts of the keep-off's
    choices), and all 119 rooms and needed rooms, 15 more. Every drawing request
    (574) and every first request that draws (837, 15 of them asking for the
    keep-off) stops at its cuts, every event before them the same. None of the
    recording's requests reaches the refusals above, and every one's verdict is
    the same with them as without. Lowering the recording made 1,411 calls of
    `check_kept_off`: 17 with gates, which the Rust gives the same, and 1,394
    without, which hold nothing.

08. **Realization and the passes,** about 4,140 lines: cuts, cut_room,
    realization, assembly and passes, but what step 7 brings of them (the fills
    and the rooms). It compared whole traces and every result, the failures
    among them; `lower` stops nowhere. Two or three MRs; cut_room_test's random
    mirrored cases come over to Rust.

    Of those lines, what step 7 and the early start didn't bring is about 1,000:
    cuts.py's `contact_cuts` with its helpers, realization.py's `drawn_graph`
    with its checks, and what of assembly.py and passes.py reads them. cut_room
    is whole already, cut_room_test's random mirrored cases among its tests
    ("Starting early"), and so are the drawing's checks that step 7 brought with
    their modules (`check_clusters`, `check_kept_off`, `check_single_cuts`) and
    via_choices' `drew`. On the full recording, every one of the 1,411 requests
    that are not yet at 7d calls `contact_cuts` and draws: 4 of them fill a
    via's cuts there, 1 drops two vias' that clash, 14 have a via whose first
    cut is a matched device's, which `around` holds to the PDK's figure (all on
    gf180mcuD), and 15 state shields. Two MRs, each with its mark on the full
    recording:

    - 8a, the drawing but a matched via's metal: `contact_cuts`' fill of each
      via's first cut as many as fit (`_contact`, `_fitting_cuts` on cut_room's
      `places`, `_halfway`, `_clashing`, `_cuts_drawn`, `_drawing`), the shields
      that the whole drawing keeps (`_Shields`, through the crate `statements`'
      `unshielded_columns`, and `_shrink`), the drawing's check of its arrays,
      `drawn_graph` with its checks (`_check_exports`, `_at_edges`,
      `_check_open`, `_check_drawable` and the keep-off's), the trace's `drawn`
      event, and the passes' drawings with their check of single cuts (`_drew`).
      A drawing one of whose vias' first cut is a matched device's, which a
      figure of `around` encloses, stops at its cuts. Every request but those 14
      is the same. With it, the request-level cases that need a drawing: the
      review's request of 7d (two matched gates of 2^32 × 2^31 nm under equal
      coverage, no routing, which draws) and 7d's refusals where a request
      reaches them now. 7c's mutation of the chosen pads (`Pads.choose`), which
      the drawing's fills read, is equivalent in the passes that draw: each
      choice holds one option there, whose pads the assembly already put at each
      node as the first option's;
    - 8b, a matched via's metal: its cuts on its one cut's line (`_on_line`),
      the metal that encloses them by the figure where it keeps every other
      net's space (`_matched_metal`, `_enclosing`, `_keeps_space`, `_space`),
      two nets' such metal apart (`_apart`), and its joins to its net's metal
      (`_unjoined`, `_joined`, `_bridges`, `_beside`). No request is not yet,
      and `lower` stops nowhere. With it, as decided during 8a: a footprint's
      shape refused, in both programs, where the 64-bit `Rect` takes the solve's
      coordinates (`Footprint::shape`, Exactness), a restriction of the input
      that the lowering.proto entry records; and two bare exceptions of step 6's
      modules that 8a found, each refused where the Python raises: a cut of no
      size (`primitives.via`, through graph_footprints' `_via_pads`) and a cut
      space below 0 (`via_rows.two_cuts`), where the Rust panics.

    Status: 8a is in: cuts.py's `contact_cuts` but a matched via's metal (the
    crate `cuts`: `_contact`, `_fitting_cuts` on cut_room's `places`,
    `_halfway`, `_clashing`, `_cuts_drawn`, `_drawing`, and the shields that the
    whole drawing keeps, `_Shields` through the crate `statements`'
    `unshielded_columns`, with `_shrink`); realization.py's `drawn_graph` with
    its checks (`_check_exports`, `_at_edges`, `_check_open`, `_check_drawable`
    and the keep-off's), in the crate `realization`; the trace's `drawn` event;
    assembly.py's realization of a pass that draws, its cuts, the drawing's
    check of its arrays and what it draws; and the passes' drawings, a first
    request's, its decide pass's where nothing is open, its draw pass's and a
    drawing request's, with their check of single cuts (`_drew`). A drawing one
    of whose contacts' vias' first cut is a matched device's, a figure of
    `around`, stops there, as `_on_line` would put its cuts on its one cut's
    line (8b). Refused in both programs, in the same words, where the Python
    raised a bare exception or never returned on a decodable request: cuts at a
    pitch, their size and the space between them, that isn't positive, where
    cut_room would place them, as `_centred` divided a range by a pitch of 0, a
    bare ZeroDivisionError, `_outward` and `_paired` took a place that the cuts
    that they took left free, again and again, as a cut at such a pitch rules
    out no place, its own included, and `contact_cuts` grew the shapes that a
    cut lands on by a pitch below 0 to an empty rectangle, a bare ValueError:
    "cuts 0.15 um wide and -1 um apart, whose pitch, -0.85 um, isn't positive,
    stand on each other where the lowering places as many as fit"
    (`cut_room.stacked`), each where its condition is met, before it divides,
    loops or grows, so that none takes a result away; a request whose cuts'
    pitch is below 0 but whose vias' rooms hold no place still draws. `_halfway`
    snaps each bound by the rules' `_core`, as an i64, which no request passes:
    each one cut stands on its via's point, the middle of the via's pads, which
    the proof holds within the decks' 32 bits before the cuts are filled
    (`_cornered`, of every routed conductor of a named net, and the reading
    names each via's), so each bound is within 2^31 nm and half the space, and a
    nm, of 0. On the full recording, of its 2,262 requests, 2,248 are the same,
    0 differ, 0 are malformed, and 14 are not yet, each with a via whose first
    cut is a matched device's, all on gf180mcuD: 9 drawing requests and 5 first
    requests. The same are 1,397 more than 7d's: 565 drawing requests and 832
    first requests that draw, each to its result, every event the same, and none
    fails after its cuts, where the drawing checks what it draws.
    decided_cases.py's requests, which the passes' tests hold the Rust to, reach
    what the recording doesn't: a drawing's exports and its cell refused, the
    review's matched gates of 2^63 nm^2 under equal coverage of 7d, which draw,
    a gate of nearly the whole plane whose area under m1 the drawn wire takes
    past the 128 bits in which the rules measure it, refused in the drawing's
    check (7d's A) and one 100 um^2 short, which draws, the cuts' pitch of 0,
    below 0, where the Python never returned, and above, two vias in parallel,
    the first request-level fills of a via's cuts, a shielded net's m3 drawn
    before the routing at the right end of 64 bits, wider than them, and with no
    routing, each drawn, and a pin exported alone, drawn, and in a finished
    cell, refused; and contact_cuts' own cases, from the Python's answers, of
    the paths that the recording takes in 5 requests or none: the fills, the
    vias that share their shapes or clash, the shields that the cuts keep or
    lose, and the refusals. 7d's D, B and F stay held by 7d's unit cases: the
    requests tried for D, a row pinned off the grid, and for F, a band past 64
    bits, meet the Constraints' conflicts or refusals first, and no request was
    tried for B. The shields' check that the cuts keep (the crate `statements`'
    `unshielded_columns`) computes what the Python's int does on any shapes
    drawn before the routing, as no routing need hold a shielded net's metal
    within the decks' 32 bits: a column's middle, a strip's width and height, a
    gap beside it and the room for a wire, exact past 64 bits.

    Status: 8b is in: a matched via's metal in the crate `cuts`, its cuts on its
    one cut's line (`_on_line`), the metal that encloses them by the figure
    where it keeps every other net's space as the proof holds it
    (`_matched_metal`, `_enclosing`, `_keeps_space`, `_space`, with the
    lowering's spacings), two nets' such metal apart (`_apart`), its joins to
    its net's metal and the vias that a join would leave narrow or beside a gap
    (`_joined`, `_bridges`, `_unjoined`, `_beside`), and the drawing with them;
    the port's stop at a matched device's first cut is gone (the swap removes
    the program's line for an entry not ported, step 10). A footprint's shape is
    refused, in both programs, at its first edge past 64 bits, of its left,
    bottom, right and top, where the shape takes it (`Footprint.shape`), as the
    lowering.proto entry records: on the requests measured, a via's pad at a pin
    85 nm past 64 bits, which the Python refused at the proof past 32 bits
    (`_cornered`) and where the Rust faulted, it takes no result away but
    refuses sooner, in its own words; a footprint of no net, which the proof
    doesn't read, is a keep-off's gate, a shape only where its rows stand as the
    request places them. Refused in both programs, in the same words, where the
    Python raised a bare exception on a decodable descriptor, each under exactly
    the condition of the call that raised: in `_via_pads`, before each
    `primitives.via` (`_pads_drawable`, which follows the rules' `via` cut by
    cut), a cut of no size or less, a region that its pads' inset leaves nothing
    of, a pitch of 0 where the region holds a cut, the array's too, and a pad
    that an enclosure below 0, the rules' or a matched device's figure, empties;
    in `two_cuts`, two cuts' region that a space or an inset below 0 leaves
    empty; in `matched_vias`, the square within a matched head that a cut of no
    size or a figure below 0 leaves no room; and in `_space`, another net's
    shape drawn before the routing whose narrower side passes the 64 bits in
    which the rules take a width. `_cut_count`'s pitch of 0 in `two_cuts`, and
    the matched metal's empty rectangles in `_on_line` and `_enclosing`, can't
    be reached, as the pads' check of the same region and figure refuses first.
    On the full recording, of its 2,262 requests, 2,262 are the same, 0 differ,
    0 are malformed and 0 are not yet. decided_cases.py's requests add each
    refusal on both sides of its boundary, and the shape's: a pad 85 nm past 64
    bits, at them and 5 nm past them, two pads past them, the first named, and
    one past them on the left; contact_cuts' own cases add the matched via near
    another net's metal, two nets' metal apart, its joins and a narrow one, the
    space of a shape past 64 bits, and two matched vias of which the shields
    shrink one. The pads' check reads in turn each rule that the rules' `via`
    reads before a pad, so that the rules' error comes first where it would, as
    a conductor of no least width before a later pad that an enclosure below 0
    empties. And a descriptor whose grid isn't positive is refused, in both
    programs and the same words, as the rules' error where the lowering builds
    its rules from it, before any event, a restriction of the input that the
    lowering.proto entry records, as it takes away what a grid below 0 drew and
    the words of other refusals; rejected, a refusal at each of the 26 or more
    first divisions by the grid and at `least_length`'s loop, where a grid below
    0 never returned. A bounded probe of the descriptor's figures after it found
    more bare exceptions on decodable requests, each now refused in both
    programs in the same words, where the Python raised: a metal's drawn space
    that the rules would compute past 64 bits (`_relaxed_held`); a closing that
    would grow its cuts by half a reach below 0 (`_closing`), where the Rust,
    whose halving of the reach truncated, drew at a reach of 1 nm below 0, now
    Python's floor division in both; and a reach that cancels the cuts' size
    (`_within`).

09. **The paths held by reasoned tests,** done: audit each path that MR 11.8's
    curated corpus names, those its comment leaves to other tests and `lower`'s
    own contract. Fill each gap with a small readable construction whose public
    result is asserted in terms of its rules, so that it stays at the swap.
    requests_test.py's `PathsTest` holds decisions, the two requests, the
    arrays' selection, reversed completion and rooms through the program;
    lower_tests.rs reads its wire's geometry instead of a digest and holds its
    panic exit. Existing `Layout` tests and Rust unit tests hold the other
    paths. No expected results of recorded requests, nor an update command.

10. **The swap,** three MRs, each running the full suite, with a stage that
    ports tests before the last (Decided 02). No golden moves in any.

    - **10a, the helpers to `_core`:** the PyO3 bindings of the crates
      `statements`, `fingers`, `cut_connections`, `margins` and `cornered`, as
      the rows' port bound its crates (Decided 03), and `straight_runs` moved to
      a crate of its own beside the graph's messages, for the pictures'
      expansion; `finish` calls the crate `cornered` in place of KLayout
      (Decided 11). The Python versions were deleted: their tests then held the
      Rust through `_core`, and the Python lowering called them there until 10c.
      The records that this makes untrue change with it: decisions.md's `finish`
      corners entry, the entries on the core's port and PyO3's extensions, and
      the guides where they name a helper's Python module.

    - **10b, the callers to the program.** First the measurement of "The
      program", whose numbers the MR gives, and which checks that the subprocess
      serves (Decided, 13), the swap stopping to ask where it doesn't; and the
      full comparison once more on the branch, every request to its end, which
      found no request "not yet": the Rust lowered every entry. Before it, each
      known difference that the Exactness bullet records is fixed, or shown to
      give the same program result as the Python's, its exit status and its
      failure (`Footprint::shape` is settled in step 8b; the shields' check of a
      name with a space and a conflict whose text can't be written are refused
      in both programs, as Exactness says; the command line beyond its
      documented forms goes with lower.py). Then:

      - lowered.py encodes each request, runs `:lower` as a subprocess and
        decodes its result, raising a failure's class as MR 11.6c's `raised()`
        does;
      - `lower`'s line `lower: <entry> not yet ported` and its exit 3 for it
        were removed, with the comparison's handling of them, and `:lower_rust`
        became `:lower`;
      - the `no_dependency_test`s forbid what then carries the lowering in a
        program's runfiles, in place of `cpsat_extension`: the program. The test
        reads the files of a program's runfiles, not what is linked into them,
        so it can't see a crate linked into `_core`; and no crate of the
        lowering's is, the helpers that `_core` links being no drawing;
      - the conventions' records say that the lowering runs as a program.

      Done. The Python program was `:lower_python` until 10c. A test of what the
      lowering promises that observed the Python's internals as a layout drew
      reads the program's results instead, at the caller's side
      (`lowered.first`, `drawing`, `room_of`, `needed_room`, `result_of`), or
      loses what only the internals show to the crates' tests; the Python's own
      white-box tests, and the hook's test and tool, which observed the Python
      as a layout drew, lowered in their process (in_process.py) until 10c. The
      recorder records at lowered.py's call to the program too.

      Refusals at the program's boundary, whose class is unchanged, a
      `LayoutError`, and whose words are the messages': a request that the
      messages can't carry is refused before the lowering reads it, where the
      Python library refused it in its own words (lowered_test.py holds each).
      The program refuses as malformed a graph that repeats a name where the
      lowering asks for unique ones (routing.md, "Lowering a request"), in the
      words
      `request.graph: graph.<field>: the name '<name>' repeats, where the lowering asks for unique names`,
      where the library said:

      - of the nodes' and segments' names together (`nodes and segments`),
        `graph objects need unique, nonempty names without a $ prefix`;
      - of the correspondences', `correspondences need unique names`;
      - of the native accesses', `native accesses need unique names`;
      - of the spacings',
        `spacing 'apart': spacings need unique, nonempty names without a $ prefix`;
      - of the widths',
        `width 'wide': widths need unique, nonempty names without a $ prefix`;
      - of the same metals',
        `same_metal 'off': statements of the same metal need unique, nonempty names without a $ prefix`.

      And the caller's side refuses, as it encodes the request, a graph's record
      that holds a word that its message's enum doesn't hold, in the message's
      words, where the library said:

      - a same metal's coverage "half", whose field is typed `str`:
        `coverage 'half': not one of none, equal`, where it said
        `same_metal off: same_metal("R0", "R1", coverage="half"): coverage='half': say "none", ...`;
      - a segment's direction "diagonal":
        `segment direction 'diagonal': not one of right, left, up, down`, where
        it said `link.rise: unknown direction diagonal`;
      - a boundary's side "middle":
        `boundary side 'middle': not one of top, bottom, left, right`, where it
        said `e: unknown side middle`;
      - an order's direction "right_to_left":
        `order direction 'right_to_left': not one of left_to_right, bottom_to_top, top_to_bottom`,
        where it said `orders[0]: unsupported direction`;
      - a native access's side "sideways":
        `access side 'sideways': not one of up, down`, where it said
        `acc: access needs a native pin, via and vertical side`;
      - a correspondence's transform "twist":
        `transform 'twist': not one of mirror_x, mirror_y, half_turn`, where it
        said `c: correspondence needs pairs and a supported transform`.

      Three such values that the library drew, a pin's `native_area="maybe"`, a
      correspondence's free axis "z" and an object's role "wall", which
      contradict their fields' annotations, and a pin shape's source that is
      none of cell.proto's, typed int, are refused alike, restrictions of the
      input (decisions/authored_routing.md, "The lowering's requests and its
      results ... are messages ..."); so is a correspondence's pair or about, or
      a via's landing, of other than two names,
      `pair ('a', 'b', 'x'): not two names`, where the library raised a bare
      ValueError of a pair (`too many values to unpack (expected 2)`) and said
      `c: about must name two native pins` of an about and
      `a_lift: a landing stands on a track between two of its vias, at no pin or junction`
      of a landing.

      And the caller's side refuses, as it encodes a request, a first request, a
      drawing request or a room's, a str that doesn't encode to UTF-8, a lone
      surrogate, in any of its values but the statements', which their own check
      holds, `<field>: 'x\ud800', which isn't UTF-8`, where the library, by the
      kind of field that a layout's request holds:

      - of a graph's name, a node's or a segment's, raised a bare
        UnicodeEncodeError, or refused what the name joins in its own words
        (`native_a: a_lift is not an endpoint on m1; declare a Via for a layer change`);
      - of a name that a graph's record refers to, a pin's source, an order's
        items, an export's net, a same metal's members, a spacing's or a width's
        nets, refused it in its own words, as `a: unknown terminal R0.a\ud800`
        or `spacing apart: name a net, or nets, on each side`;
      - of a graph's layer, a segment's, a junction's or a width's, and of a
        pin's layer or net, refused it in its own words, as
        `width wide: layers='m\ud800': name a metal, or metals, from m2 up`;
      - of an object's space's layer, refused it in its own words;
      - of a graph's label, a spacing's or a width's, of a pin's or an object's
        key, and of an object's layer, net or row, drew.

      A value whose Python type contradicts its field's annotation, in the
      graph's records, the pins or the objects, fails where the request is
      encoded, as protobuf's type check raises it, a None in a str field taken
      as empty: 10a's rule, that such a value is read as the code reads it and
      its result may differ, widened to the request (the same entry).

      And the caller's side refuses, as it encodes a request, a first request, a
      drawing request or a room's, any whole number past the 64 bits in which
      its message holds it, but a conflict's factors, which it holds in decimal,
      in words that name the field and its bound,
      `<field>: <value>, past the 64 bits in which its message holds it` (or
      below them), where the library, of the probe's values a step past them:

      - of a segment's width below them, said
        `link.rise: -9.22337e+15 um wide, under m3's least width, 0.28 um`, and
        past them raised a bare OverflowError;
      - of a spacing's times, said
        `spacing apart: times=9223372036854775808 times m2's least spacing, 0.28 um, is past the 64 bits of a layout's lengths`
        past them and
        `spacing apart: times=-9223372036854775809: a whole number of times each layer's least spacing, at least 2 (once is the rule's own)`
        below;
      - of a width's nm, said
        `width wide: 9.22337e+15 um is an odd number of gf180mcuD's 5 nm grid steps, which a wire centred on its points can't be`
        past them and
        `width wide: -9223372036854775809: a width is a whole number of nm, more than 0`
        below;
      - of a pin's rectangle's edge below them, said
        `m1 (link) of native_a: its left edge at -9223372036854775815 nm, past the 64 bits in which a shape holds its rectangle`,
        and past them drew;
      - of an object's space below them, said
        `far: a space of its own is on a layer that it stands for, in nonnegative nm (positive only on metals), not -9223372036854775809 on m1`,
        and past them drew;
      - of an object's rectangle and a pin's position, drew;
      - of a placed shape's rectangle, which `Layout.add` takes, raised a bare
        OverflowError.

      The drawings that this takes away are a restriction of the input, beside
      the statements' 64 bits (the same entry). An empty name, or one with a `$`
      prefix, which the conversion takes, the lowering still refuses in its own
      words. The conversion's other refusals are of what the caller's side
      doesn't make: its rows, pins, objects and shapes come from its snapshot,
      and its statements are checked as they are stated; none of the full
      recording's requests is malformed. Block code meets none of the encoding's
      refusals: ty holds what it gives Design to its annotations, Design checks
      a same metal's coverage, and the pictures write their own words.

    - **Porting the tests, before 10c:** first a triage of the white-box cases
      of the Python tests that go in 10c, into tests of what the lowering
      promises, which are ported as tests of the Rust, each with its reason
      written in, and tests of internal mechanics, which are dropped, each with
      its reason. It covers too what only statements_oracle.py checks: the
      statements' restrictions' words, the acceptance of odd values and the
      exceptions' classes become reasoned tests of the crate `statements`
      through `_core`, as for the lowering's white-box tests.

    - **10c, the deletion:**

      - the Python lowering's algorithms were deleted, with its white-box tests,
        the hook, in_process.py, the comparison, MR 11.7's Python binary
        (`:lower_python`), 11.8's curated corpus and its test of that binary
        (lowering_corpus_test), `_cpsat`, its stub and tests, nanobind, and the
        lowering's NumPy and SciPy; the tests elsewhere that reach internals
        read results or go;
      - message_cases.py, which wrote in the build what the Python's decoding
        said of each edited message, its genrule, and the comparison that held
        the Rust's decoding to it (message_cases_tests.rs) were deleted with the
        Python decoders that they called, and nothing of them was frozen; so
        were assembled_cases.py, which wrote in the build what the Python's
        assembly gave on the cases of the assembly's tests, its genrule, and the
        test that held the Rust's assembly to it (graph_footprints_tests.rs's
        `each_assembly_is_the_pythons`, with assembled_testing.rs's text). The
        decoders' own tests (messages_tests.rs), each kind of refusal and each
        edit that the decoding takes with the Python's words written in the
        test, stay, as do the assembly's tests of its refusals past 64 bits.
        Freezing either comparison's output into a checked-in file was rejected:
        a large golden with no use once the Python is gone;
      - statements_oracle.py, the Python's former statements' checks kept as a
        test's oracle in 10a, was deleted, with the comparisons against it
        (statements_test's, statements_messages_test's and layout_test's), as
        port machinery like the lowering's comparisons: kept for good, it would
        leave the checks' logic in two languages, each change to a check made in
        both;
      - the recorder (`//ic/framework_tests:lowering_requests_record`) stays,
        cut down: it records at lowered.py's call to the program, as it does
        since 10b, and no longer at the library's entries, without `--curated`
        or `--compare`;
      - metric_expectations_update is ported to Rust, so that
        metric_expectations.txtpb can still be written again when OR-Tools
        moves. Done: metric_expectations_update.rs, a binary in OR-Tools'
        configuration, calls the crate `cpsat` as the Python called the binding
        and writes the file that the Python wrote, but for its header.

      The plan estimated about 16,000 lines of the library, the binding's 280
      and the white-box tests' 3,700 deleted, parts of about 20 other tests
      rewritten, and about 500 lines added.

      It came to about 38,000 lines deleted, with the comparisons, the generated
      sets and the tests' white-box parts, so it is four MRs: 10c-A,
      metric_expectations_update in Rust; 10c-B, the comparisons; 10c-C1, the
      tests that reach the library's internals read results; and 10c-C2, the
      library. 10c-A is done (above), and 10c-B: message_cases.py,
      assembled_cases.py, decided_cases.py and room_cases.py, with their
      genrules and the four Rust tests that read them (message_cases_tests.rs,
      `each_assembly_is_the_pythons`,
      `each_decided_or_drawn_case_is_the_pythons` and
      `the_rooms_of_room_of_test_and_of_pictures_are_the_pythons`), of which the
      porting stage left the last two to 10c; compare.py and its test;
      statements_oracle.py and the comparisons against it, each test that made
      one keeping its own assertions; the curated corpus, corpus.py and
      lowering_corpus_test; the recorder's `--curated` and `--compare`, and its
      recording at the library's entries; and the counts that the seeded tests
      asserted of the Python (Exactness, "Seeded cases"). `native_test`'s `data`
      and `env`, which only the generated sets used, went with them. 10c-C1 is
      done: the tests that reached the library's internals read results through
      `Layout` and routing/lowered.py, or lose those assertions to the crates'
      tests, each removed case held by a test that reaches its path or dropped
      with the triage's reason. And 10c-C2 is done, which completes 10c: the
      library's 22 modules, metric.py's solver, the Python program (`lower.py`,
      `:lower_python`) and its test, the hook (tracing.py), its test and its
      tool, in_process.py, `_cpsat` with its binding, stub and tests, nanobind
      and `native_extension`, the white-box test files and the lowering's NumPy
      and SciPy. What stays in Python is the face of the contract: the requests'
      and the results' records (request.py, results.py, rows.py, failures.py,
      metric.py's errors and their formatters) and their messages (messages.py,
      rows_messages.py), cut loose of the library, `in_64_bits`, `way` and
      `every_way` moved into results.py and `straight_runs` into
      routing/runs.py.

11. **The decisions and the guides.** decisions/authored_routing.md: "The metric
    solve runs CP-SAT, ...", whose arrays the Rust hands over and whose
    constraint generation is no longer Python's, and "The lowering is a pure
    function from data to data, ...", a program; layout_library.md's entries on
    the core's port, where the Rust `Rect` as Python's one type was deferred
    until the lowering moved; pdks_and_tools.md's on PyO3's extensions and
    OR-Tools' configuration; routing.md and layout.md where they name the
    lowering's modules or its corpus, and its "Lowering a request", which then
    describes the Rust `lower`. The proposal moves to `done/`.

    Status: done. authored_routing.md's two entries say that the crate `metric`
    hands the solver its arrays through the crate `cpsat` and that the lowering
    is a program, whose error values the caller raises as exceptions, and its
    entries on the messages and the failures name neither a second
    implementation nor the comparison; layout_library.md's entry on the core's
    port says that the lowering moved, and its entry on a value type's data
    leaves the Rust `Rect` as Python's one type open, as its deferral's reason
    went with the lowering; pdks_and_tools.md's entry on OR-Tools' configuration
    names the Rust that builds in it, and its entry on PyO3's extensions drops
    CP-SAT's binding; rows.md's account of the extensions, routing.md's
    "Lowering a request", lowering.md's account of the package and
    framework_feedback.md's room solvers name the crates, not the deleted
    Python; third_party/ortools/README.md says why `lp_primal_tolerance` stays
    at its default; and the two deferred changes are lowering.md's step 12.

Steps 2 and 3 don't depend on each other; step 4 needs MR 11.8; steps 5 to 8
come in order after 3 and 4; 9 after 8; 10 after 9.

## Starting early

What reads neither step 11's messages nor what MRs 11.2 and 11.6a change of
metric.py (the conflict rows' axes and edges, the failures as data):

- **Step 3,** the C ABI and the crate `cpsat`, held to metric_corpus.binpb,
  which already existed, started before step 11 was done.
- **Step 2,** in Python. It reads no message, but edits array_rule.py, proofs.py
  and keep_off.py, as step 11's MRs do (11.2 keep_off.py, 11.6a the failures'
  raise sites), so it comes after 11.2 and 11.6a, during the rest of step 11 and
  the rows' port.
- **Leaf algorithms of steps 5 to 8,** each with its Rust unit tests from the
  Python's, compared end to end once step 4 existed: cut_room (451 lines of
  code, on `Rect` alone); the array rule's closing and labels; constraints'
  difference algorithms (`_longest`, `_positive_cycle`, `_period`, `_Tied`);
  metric's exact algebra (`_certificate`, `_null_space`, `_in_the_box`,
  `_proves`), whose rows are terms and bounds; and the helpers `cornered`, with
  its recorded answers, `cut_connections` and `margins`. Status: the differences
  (the crate `differences`, !540), cut_room (`cut_room`, !542), the array rule's
  raster (`raster`, !545: the closing, SciPy's filters and labels, `_narrow` and
  the cores' opening, but not `_cut_distance` or its callers, which step 2
  changes), metric's exact algebra (`certificates`: `_certificate` with
  `_null_space`, `_whole` and `_proves`, and `_in_the_box` with `_eliminated`,
  taking the box's half-width from its caller, as the crate `cpsat` builds only
  in OR-Tools' configuration), the helpers `cut_connections` and `margins`,
  `fingers` and the statements' checks (crates of those names, beside their
  Python in ic/ledare/layout) are ported, and `cornered` written (Decided 11),
  with two crates of the lowering's package, private to it, which its later
  crates read: `exact`, Python's `//`, `%`, `math.gcd` and dicts' order, and
  `py_random`, testonly, CPython's generator for a Python test's seeded cases.
  The helpers read neither: they divide only by positive constants, by
  `div_euclid`, and `cornered` as KLayout's `div_exact` rounds. Probes, not
  kept, found cut_room's Rust giving the Python's results on each of 128,651
  cases, seeded random ones and 42 calls recorded from native_access_test.py's
  lowerings, and the raster's giving NumPy's and SciPy's on 20,300 seeded masks
  and 5,060 seeded closings, of grids of 1 to 110 nm, and `cornered` giving
  KLayout's and Python's on 3,246,176 cases and their 8,669,139 meetings,
  distances to the bit: every two rectangles on a 0..6 grid at each width and
  space of 1, 2, 3 and 5, every three on a 0..4 grid, seeded ones of up to 70
  rectangles, some reflected to negative coordinates, and seeded edges
  millimetres long within a unit of the rule, where KLayout's doubles cancel;
  and the helpers' the Python's on 20,400 seeded cases and 4,734 calls recorded
  from the runs of redundant_cuts_test.py, native_access_test.py and
  supplies_test.py, and the statements' checks and `fingers` the Python's on
  40,200 seeded cases and 113 calls recorded from the runs of
  statements_messages_test.py and the pictures' shield and same metal tests, and
  the algebra's the Python's on 100,414 seeded cases and 24 calls recorded from
  the runs of 28 of the lowering's, the routing's and the pictures' test files.
  What cut_room found that this plan didn't foresee is in Exactness (the bounds'
  headroom, rectangles, its refusal and seeded cases) and Comparing (an
  optimised build), and what the algebra found in Exactness (the elimination's
  whole numbers) and the table above (the crates' versions).

Not earlier: the request's and results' types are 11.5's and 11.6c's messages,
the metric `Row`'s fields 11.2's, the statements' checks read 11.4's statements,
and row_places and least_gaps read `rows:placed`, which the rows' step 12 moves
to Rust.

## Open questions

1. **What the small suite compares against after the swap, settled:** reasoned
   assertions per path, on inputs and outputs that a reader can reason about.
   Rejected: (a) expected results of the curated recordings, written by an
   update command, because neither those requests nor their results make a diff
   that a reader can explain; a digest says only that something changed.
   Checked-in expected outputs of small, reasoned inputs would be acceptable.
   Option (b), properties alone (it decodes or passes its own checks), is
   replaced by assertions of what defines each path and why, so that a failure
   can be judged a bug or an intended change.
2. **WebAssembly, later.** (a) OR-Tools compiled to wasm, with abseil and
   protobuf's C++, on one worker and so without threads; its deterministic work
   must count as natively, or a solve near a limit ends otherwise. A first test
   would solve metric_corpus.binpb's recorded models through the wrapper in
   wasm. (b) A pure-Rust exact solver: every optimum is unique under the
   tie-breaks, so the points would match, but the work-limit and budget outcomes
   wouldn't, a change to the contract's limits. That is decided later. The port
   keeps either open: the solver behind one trait, and no I/O, thread or clock
   in the lowering's crates; crate_universe's platforms (Linux on x86-64 alone
   today) would gain wasm's.

## Not chosen

- **Stage by stage in production behind `_core`, as the rows' port does.** The
  rows' pieces have fine-grained callers in `Layout`, the checks and the
  lowering, so each moved once and every caller called it. The lowering has one
  caller and four coarse entries; its 26 modules pass internal values
  (`Constraints`, `Expr`, `Footprint`) among themselves, which each boundary
  between moved and unmoved stages would convert across an extension; and each
  step would change `_core` and rerun the suite. Beside the Python, the
  duplication lasted the port and the swap ended it; the comparison held the
  whole function on every request, and the trace each model as soon as the Rust
  built it.
- **The lowering in `_core`:** `_core` isn't built in OR-Tools' configuration,
  and the checks' programs, which carry `_core`, may not carry the lowering
  ("The program").
- **A pure-Rust solver natively:** its work, and so its limits' outcomes, would
  differ; the C++ gives the same answers and work.
- **Steps 9 to 11's hashes as the trace:** their encoding is Python's, its
  types' names and reprs; messages compared across languages and printed the
  first difference.
- **The trace in the library's Python:** an edit of it would rerun every test
  that lowered. The hook patched at import, as steps 9 to 11's hashing did.
- **The full comparison as a test of `//...`:** it ran the lowering of every
  block and test twice; the small suite, the goldens and the Rust's unit tests
  hold the contract since the swap.
- **The Python white-box tests pointed at the Rust:** they test internals that
  only the Rust has after the swap; their cases become its unit tests.
