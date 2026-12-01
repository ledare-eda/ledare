<!--
SPDX-FileCopyrightText: Lumiary AB
SPDX-License-Identifier: Apache-2.0
-->

# Coding agent instructions

## Licensing

Do not copy, adapt, transcribe, or otherwise incorporate external code anywhere
outside `third_party/`. Preserve upstream attribution and license terms when
adding code there.

When adding non-code files, prefer formats and suffixes that support SPDX
headers. See [the SPDX policy](tools/lint/spdx_policy.bzl) for supported
suffixes.

## Before changing Ledare

Read [docs/concepts.md](docs/concepts.md) and
[docs/decisions.md](docs/decisions.md), the ideas and the decisions that every
change must respect. Then find the change in the table below, and read its guide
and its area decisions. Of an area file in [docs/decisions/](docs/decisions),
read:

- the sections that the file's opening says every change there reads, and the
  section for your change (the table names some): for a block, "All blocks" and
  the block's own section in blocks.md;
- any other entry whose title governs your change: every entry opens with its
  decision in bold, so `grep -n '^\*\*' <file>` lists them;
- the entries that the ones you read cite.

| Kind of change | Guide | Area decisions |
| -- | -- | -- |
| Add a block, change its parameters or requirements, or declare a variant | [writing_a_block.md](docs/writing_a_block.md) | [blocks.md](docs/decisions/blocks.md), [specs.md](docs/decisions/specs.md) |
| Draw or edit a schematic | [schematic_format.md](docs/schematic_format.md) for a `.schi` file, [schematic_symbols.md](docs/schematic_symbols.md) for geometry conventions and block symbols | [schematics.md](docs/decisions/schematics.md), and for a `.schi` file [Drawn schematics' files](docs/decisions/schematics.md#drawn-schematics-files) and [blocks.md, All blocks](docs/decisions/blocks.md#all-blocks) for the BUILD's `schematic` |
| Write or edit a schematic script | [schematic_scripts.md](docs/schematic_scripts.md) | [schematics.md, Scripts](docs/decisions/schematics.md#scripts), [blocks.md, All blocks](docs/decisions/blocks.md#all-blocks) for the BUILD's `schematic` |
| Declare symmetry, matching or coupling intent | [intents.md](docs/intents.md) | [schematics.md, Intents](docs/decisions/schematics.md#intents) and [Symmetry and matching](docs/decisions/schematics.md#symmetry-and-matching), [Verification](docs/decisions/verification.md) for its checks |
| Write a bench or spec | [bench_format.md](docs/bench_format.md), and [simulations.md](docs/simulations.md) for how its simulations run | [specs.md](docs/decisions/specs.md), [Netlists and simulation](docs/decisions/netlists_and_simulation.md) |
| Write a measurement type | [measurement_types.md](docs/measurement_types.md) | [specs.md, Measurement types](docs/decisions/specs.md#measurement-types), [Benches](docs/decisions/specs.md#benches) |
| Change how simulations are declared, planned, merged or cached: a spec check's pool, or a sign-off check's own measurements and pool | [simulations.md](docs/simulations.md) | [Netlists and simulation, Running bench measurements in Bazel](docs/decisions/netlists_and_simulation.md#running-bench-measurements-in-bazel), [specs.md, The runner](docs/decisions/specs.md#the-runner) |
| Place passives or child blocks, or change cells and pins | [layout.md](docs/layout.md) | [Layout library](docs/decisions/layout_library.md) |
| Place native rows or frames | [layout.md, Rows](docs/layout.md#rows) | [Routing, Native rows and frames](docs/decisions/routing.md#native-rows-and-frames) |
| Write or edit a stick diagram, cut one into subcells, or draw a block from one | [stick_format.md](docs/stick_format.md), [layout.md, Drawing a block from its stick diagram](docs/layout.md#drawing-a-block-from-its-stick-diagram) and [Subcells](docs/layout.md#subcells) | [Routing, Stick diagrams](docs/decisions/routing.md#stick-diagrams), [blocks.md, All blocks](docs/decisions/blocks.md#all-blocks) for the BUILD's `layout` and `subcell_depth` |
| Write or edit a procedural layout, or draw a block from one | [procedural_layouts.md](docs/procedural_layouts.md) | [Routing, Procedural layouts](docs/decisions/routing.md#procedural-layouts), [blocks.md, All blocks](docs/decisions/blocks.md#all-blocks) for the BUILD's `layout` |
| Change the lowering, or how the drawing program lowers routing | [lowering.md](docs/lowering.md) | [Routing, Routing on placed terminals](docs/decisions/routing.md#routing-on-placed-terminals) and [The lowering](docs/decisions/routing.md#the-lowering) |
| Change the rows' placement: row and tap declarations, fingers, taps, dummies | [layout.md, Rows](docs/layout.md#rows) | [Rows' placement](docs/decisions/rows.md) |
| Change DRC, LVS, extraction or matching checks | [layout.md, Checks](docs/layout.md#checks) | [Verification](docs/decisions/verification.md) |
| Explore parameters with a sweep | [sweeps.md](docs/sweeps.md) | [specs.md, Sweeps](docs/decisions/specs.md#sweeps) |
| Change what the sign-off or qualification tables or the blocks' areas say, or the tool that renders them | [Rendering the tables](docs/writing_a_block.md#rendering-the-tables), [Sign-off tables](docs/writing_a_block.md#sign-off-tables), [Qualification tables](docs/writing_a_block.md#qualification-tables) | [verification.md, The sign-off table](docs/decisions/verification.md#the-sign-off-table), [specs.md, Qualification tables](docs/decisions/specs.md#qualification-tables) |
| Change PDK descriptors or EDA tooling | [layout.md, Adding a PDK](docs/layout.md#adding-a-pdk) | [PDKs and tools](docs/decisions/pdks_and_tools.md) |
| Anything else (the netlister, the circuit format or parser, the build macros, golden tests, ...) | The guide that covers it | The files that [decisions.md](docs/decisions.md)'s table names for it |

## Before changing the DRC package

Read [third_party/drc/README.md](third_party/drc/README.md), what the package
runs and how, and
[third_party/drc/docs/decisions.md](third_party/drc/docs/decisions.md), the
decisions that every change to its decks, runners, reports or configuration must
respect. How Ledare uses the package is Ledare's change: see the table's row for
DRC, LVS, extraction or matching checks.

## Recording decisions

Every agent reads concepts.md and decisions.md before every change, and of an
area file what governs its change, so keep them short and each decision
findable:

- Record a design decision in its area's file in `docs/decisions/`, in the
  section for its topic, with the reason and the rejected alternatives. Open it
  with the decision as one bold sentence, so that its title alone tells a reader
  whether it governs their change. A decision is a choice that later changes
  must respect, not an account of what a change did.
- A decision that every change in an area must respect goes in a section that
  the file's opening names for every change to read.
- Add a decision to decisions.md only if a change anywhere in Ledare could go
  wrong without it, and then in a few lines that link to the full entry. One
  that matters only within one area or for one block never goes there.
- When a decision replaces or changes an earlier one, edit or remove the earlier
  entry (git keeps its history) rather than adding one that contradicts it.
- Not every change needs an entry. A test's size or a timeout is explained in a
  comment beside it in the BUILD file. That a block adopted a technique goes in
  its README and on the proposal's status page, and measurements, qualification
  results and sweep tables in the block's README or the MR description; a
  decision cites them in a sentence.
- concepts.md explains ideas. Don't add status to it, such as which blocks use a
  technique.

## Bazel

- Use the pinned Bazel version from `.bazelversion` (via bazelisk).
- Use finite timeouts so a stalled build cannot run indefinitely, and have them
  stop Bazel with SIGINT, as Ctrl-C does:
  `timeout -k 60 -s INT 3600 bazel test ...`. `timeout`'s default, SIGTERM, can
  crash the Bazel server. To resume a stopped build or test, run the same
  command again; the cache keeps what finished. A stopped sweep starts over.
- A simulation pool's actions, and a spec check's report actions, have no
  deadline of their own, so that timeout is what stops one that hangs; Bazel's
  progress lines list the longest-running actions with their time. Give it
  longer than the longest action, which a stopped run starts again from nothing:
  the low-offset OTA's extracted DC sweeps take over 900 s.
- Trust Bazel's cache; do not force cached tests to rerun.
- Keep comments and docstrings current. Editing one reruns the Python actions
  and tests that carry its file, but no solver action, unless the file is the
  solver kernel's (ledare/sim/solver, session.proto): a solver action's key
  holds the request's bytes, the copy of the models and the kernel, and an edit
  that changes neither a request nor a copy's bytes leaves them alone. A test
  that simulates in its own process reruns as any test does.
- `bazel test //...` builds, type checks (ty) and tests everything.

## Rendering the tables

Each block's and variant's sign-off table, its qualification table, and the
blocks' measured areas are rendered from build outputs, and are in no file of
the source tree: `bazel run //blocks:tables -- --output=<dir>` writes them all
into a new directory, at each block's package (`//blocks/<block>/...` after `--`
for some; Ledare's fixtures with
`bazel run //ledare/tables:render -- //ledare/... --output=<dir>`). Run it when
you judge it useful, for instance at the commit before your change and after it,
to say in the MR description what the change moved of a block's sign-off,
figures or area; it isn't a step of every change. See
[Rendering the tables](docs/writing_a_block.md#rendering-the-tables).

## Exploring a block's parameters

Use the block's sweep binary rather than editing its parameter files one variant
at a time: `bazel run //blocks/<block>:<block>_sweep -- scratch/<sweep>.txtpb`
checks many variants at once, through layout, DRC, LVS and post-layout
simulation, with the spec's own tests and conditions. See
[docs/sweeps.md](docs/sweeps.md). Don't edit a block's sources while a sweep of
it runs: it reads some of them as it goes, so some later variants would run the
edited code.

## When a layout fails

Fix the shorts and opens that `finish` names before running DRC and LVS; see
[When a layout fails](docs/layout.md#when-a-layout-fails).

## Looking at a layout

Look at a block's layout when working on it:
`bazel build //blocks/<block>:<block>_<pdk>_render` (tagged `manual`, so build
it by name) writes `bazel-bin/blocks/<block>/<block>_<pdk>.png`; read it as an
image. To zoom in, see "Looking at a layout" in
[docs/writing_a_block.md](docs/writing_a_block.md).

## Looking at a schematic

Show a drawn block's schematic, to the user or to yourself:
`bazel build //blocks/<block>:<block>_<pdk>_schematic_view` (tagged `manual`)
writes `bazel-bin/blocks/<block>/<block>_<pdk>_schematic_view.html`, a page of
the drawing to point at, select in and zoom, beside its intents and their
reasons. See
[schematic_format.md, The interactive view](docs/schematic_format.md#the-interactive-view).

## Looking at a block's parameters

Show a block's or variant's effective parameters and requirements as an
interactive page, to the user or to yourself:
`bazel build //blocks/<block>:<block>_<pdk>_parameters_view` (tagged `manual`)
writes `bazel-bin/blocks/<block>/<block>_<pdk>_parameters_view.html`, one page
per PDK showing `ledare.MosfetSize`, `ledare.Lifetime`, `ledare.EdgePin`,
`ledare.SingleCuts`, `ledare.NoMatchedEnclosures`, `ledare.Ratio`,
`ledare.MatchGroup.Level`, `ledare.Quantity`, recursive child blocks, per-field
provenance, inline fold drawers with `.proto` docstrings, variant diffs, and
canonical merged `.txtpb` sources (plus its composable fragment in the
`fragment` output group). It runs no simulation or layout action and works on
every block with a schematic file or spec and every variant. See
[Looking at parameters and requirements](docs/writing_a_block.md#looking-at-parameters-and-requirements).

## Looking at a block's sign-off

Show a block's or variant's sign-off table as an interactive page, to the user
or to yourself: `bazel build //blocks/<block>:<block>_<pdk>_signoff_view`
(tagged `manual`) writes
`bazel-bin/blocks/<block>/<block>_<pdk>_signoff_view.html`, one page per PDK
rendered from `<block>_<pdk>_signoff_data.binpb` (and, where the block has a
layout, `<block>_<pdk>_gds_view`'s fragment) with two tabs: **Lines** (table and
attention-first orders, per-line details and items, and what passing checks left
out) and **On the layout** (the block's Mask layout view beside the placed
sign-off items: shortfalls open first, any findings that have no place directly
underneath, and the rest in a closed "The rest" disclosure below (folding like
entries within a group into one, which opens in place to its places where it has
several), picking an item to highlight its places). See
[Sign-off tables](docs/writing_a_block.md#sign-off-tables).

## Where a test goes

A test of a block (its rules, its bench, a layout that it keeps) goes in the
block's package. A test of Ledare goes in `ledare`, with a fixture of Ledare's
own that copies no block, or, where it needs a real block as a specimen
(explain, edit invariance, what the lowering completes on a block), in
`framework_tests/private` (see `framework_tests/README.md`). `ledare` never
depends on `blocks`, nor `blocks` on `framework_tests`; visibility enforces it.
The one narrow exception is `framework_tests/public_api/`. It sits outside
`//ledare:users` and `measurement.bzl`'s `_FRAMEWORK` to verify declaring and
running a measurement type through the public API alone. `//ledare/...` doesn't
run the framework tests: after a change to Ledare, run
`bazel test //framework_tests/...` too.

## Scratch code

Throwaway code for exploring (probing a simulation, rendering a layout, one-off
sweeps) goes in `scratch/` at the top of the repository, which git ignores. Tag
its targets so that `bazel test //...` skips them and ty doesn't check them:

```starlark
py_binary(
    name = "probe",
    srcs = ["probe.py"],
    tags = ["manual", "no-typecheck"],
    deps = ["//blocks/ota"],
)
```

A block is used as `//blocks/<block>`. A block that is unfinished (`unfinished`
or `unsimulated` in its `BUILD.bazel`, or no `spec`) can't be used by other
targets, but scratch code can use its library,
`//blocks/<block>:<block>_library`.

Run the probe with `bazel run //scratch:probe -- ...`. Before committing, move
anything worth keeping out of `scratch/` and drop the tags.

Don't edit Python sources used by a running measurement or probe. Its runfiles
may link to the working tree, so processes it starts later can read the edited
sources. This applies to binaries run through `bazel run` and directly from
`bazel-bin`, not only to sweeps. A binary runs from `bazel-bin` only if built
with `--build_runfile_links`, as `.bazelrc` builds no runfiles trees.

## Linting and formatting

- `bazel build --config=lint //...` runs Ruff, Buildifier, Clippy, rustfmt,
  ESLint, and the license metadata, third-party SPDX notice, textproto header
  and local Markdown link checks. Run just the Markdown links and anchors check
  with `bazel build //tools/lint:markdown_links`.
- `bazel run //:format.check` checks formatting; `bazel run //:format` fixes it.
  The check's last line says whether it passed, as its exit status does. Append
  `-- path/to/file ...` to limit either to some files. JavaScript and JSON are
  formatted by Prettier, in its default style. Stick diagrams, `.stk` files, are
  formatted by Stick's own formatter, and checked in their blocks' variants as
  [stick_format.md, Reading and checking](docs/stick_format.md#reading-and-checking)
  says. Benches and specs as data, `.bench` and `.spec` files, are formatted by
  their format's own, `spec_fmt`, not Ruff's, and a block's format test holds
  them to their canonical text
  ([bench_format.md, Formatting](docs/bench_format.md#formatting)).

## Conventions

- Python: every function is annotated; ty runs with warnings as errors.
- File formats are protobuf: textproto (`.txtpb`) where humans read or write
  them, binary (`.binpb`) otherwise. Don't add JSON or YAML formats. A .proto
  file lives in the package of the code that owns the format, not in a shared
  proto directory.
- Block code (schematic and layout generators, benches, specs) has no side
  effects: no file or network I/O, no subprocesses, no environment variables, no
  unseeded randomness. Simulation goes through the simulator the framework
  provides.
